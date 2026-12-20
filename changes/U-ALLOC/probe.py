"""Đọc log tệp dò của U-ALLOC (`changes/U-ALLOC.md` mục 3.1 (2), 3.2, 3.4, 4/O4, hàng b0 của mục 6) và tính kết luận.

    python probe.py table LOG...                                    bảng số mỗi (nhãn, cảnh)
    python probe.py gate --a A --b B --const A=4 --const B=2 LOG...  cổng dừng của b0 (Flat paint, minflt và peak B/A)
    python probe.py verdict --a A --b B --const ... LOG...          quy tắc 3.2 (lỗi trang, mọi cảnh có ở cả A và B)
    python probe.py budget --stage b2|b3 --a A --b B --const ... LOG... ngân sách 3.1 (cột b2, b3)
    python probe.py o4 --a A --b B LOG...                           so băm danh sách vẽ từng khung (log chế độ dump)
    python probe.py strace TỆP [--frames 100]                       lời gọi hệ thống bộ nhớ mỗi khung (log chế độ mark)

Thêm `--sha LABEL=<40 hex>` (lặp lại) để kiểm SHA đăng ký, `--kit <64 hex>` để kiểm băm kit. Log sai: in lý do, mã thoát 2.

Phần riêng của log tệp dò (sau phần đầu chung của `kitlog.py`):

    @config host=.. cpu=.. rustc=.. glibc=.. thp=.. rustflags=.. mode=count|dump|mark env=<VAR=v,...|->
    @session id=<32 hex>
    @run seq=<k> label=<nhãn> test=<tệp>:<test> proc=<p> load=<thập phân> t=<ns>
      UALLOC scene name=<cảnh> n=<số> warmup=10 frames=100 mode=<chế độ>
      UALLOC frame scene=<cảnh> i=<0..99> views= alloc= zalloc= realloc= dealloc= bytes= peak= live= minflt= [dropflt=] T= L= G=
      UALLOC hash scene=<cảnh> i=<khung> sha256=<64 hex> len=<byte>       (chế độ dump: run.py thay dòng `UALLOC dump`)
      UALLOC end scene=<cảnh>
      UALLOC sizes Primitive= TextPrimitive= RectPrimitive= TextStyle= ClipGroup= DisplayList= Step=   (test `sizes`)
      test result: ok. 1 passed; ...
    @end seq=<k> exit=<mã> load=<thập phân> sha256=<băm các dòng của lần chạy>
    @stop runs=<số lần chạy>

Bảng khoá: (nhãn, test, tiến trình, cảnh, khung, đại lượng) có đúng một lần. Ràng buộc chéo: khung 0..99 đủ và liên tiếp,
`n`/`views`/tệp đúng theo cảnh, `zalloc <= alloc`, `0 <= peak`, `live <= peak <= bytes`, `T <= L`, ở `flat_paint` và
`flat1k_paint` `alloc = T + hằng số của bản` (đăng ký bằng `--const`), C (`c5fa91e`) không có cảnh của `alloc_probe_scenes`.
"""

import argparse
import re
import sys
from fractions import Fraction

from kitlog import (
    HEX40,
    HEX64,
    LogError,
    decimal,
    directive,
    digest,
    fields,
    header,
    integer,
    read_text,
    same_across,
    signed,
    split_lines,
)

FRAMES = 100
WARMUP = 10
FLAT, SCENES = "alloc_probe_flat", "alloc_probe_scenes"
# cảnh -> (tệp, n, số lần `view` mỗi khung, có `dropflt`)
SCENE = {
    "flat_paint": (FLAT, 10000, 0, True),
    "flat_rebuild_same": (FLAT, 10000, 1, True),
    "flat_rebuild_churn": (FLAT, 10000, 1, True),
    "flat1k_paint": (FLAT, 1000, 0, True),
    "keyed_paint": (SCENES, 10000, 0, True),
    "keyed_rebuild_same": (SCENES, 10000, 1, True),
    "keyed_rebuild_churn": (SCENES, 10000, 1, True),
    "list_unchanged": (SCENES, 6004, 0, False),
    "list_scroll": (SCENES, 6004, 0, False),
    "list_rebuild_labels": (SCENES, 6004, 1, False),
    "virtual_wheel": (SCENES, 10000, 0, False),
}
TESTS = {f"{f}:{s}" for s, (f, *_rest) in SCENE.items()} | {f"{FLAT}:sizes"}
COUNTS = ["views", "alloc", "zalloc", "realloc", "dealloc", "bytes", "peak", "live", "minflt", "T", "L", "G"]
SIZES = ["Primitive", "TextPrimitive", "RectPrimitive", "TextStyle", "ClipGroup", "DisplayList", "Step"]
CONFIG = ["host", "cpu", "rustc", "glibc", "thp", "rustflags", "mode", "env"]
MODES = {"count", "dump", "mark"}
# Nhãn chỉ chạy `alloc_probe_flat` (C = c5fa91e không có VirtualList).
FLAT_ONLY = {"C"}
RESULT_OK = re.compile(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; \d+ filtered out; finished in [\d.]+s")


class Run:
    def __init__(self, seq, label, test, proc, t):
        self.seq, self.label, self.test, self.proc, self.t = seq, label, test, proc, t
        self.scene = None  # tên cảnh
        self.frames = {}  # khung -> {đại lượng: số}
        self.hashes = {}  # khung -> (sha256, len)
        self.sizes = None


class ProbeLog:
    def __init__(self, path, kit, config, regs, session, runs):
        self.path, self.kit, self.config, self.regs, self.session, self.runs = path, kit, config, regs, session, runs


def parse_frame(rest, what):
    """`scene=.. i=.. views=.. ...` -> (cảnh, khung, {đại lượng: số})."""
    parts = rest.split(" ")
    keys = [p.split("=", 1)[0] for p in parts]
    with_drop = ["scene", "i"] + COUNTS[:9] + ["dropflt"] + COUNTS[9:]
    without = ["scene", "i"] + COUNTS
    if keys not in (with_drop, without):
        raise LogError(f"{what}: thứ tự/tập trường lạ {keys}")
    f = fields(rest, keys, what)
    scene = f.pop("scene")
    frame = integer(f.pop("i"), f"{what} i")
    values = {k: (signed(v, f"{what} {k}") if k == "live" else integer(v, f"{what} {k}")) for k, v in f.items()}
    return scene, frame, values


def parse(path, text=None, verify_digest=True):
    """Một log tệp dò -> ProbeLog. Sai thì LogError (kèm tệp, dòng)."""
    text = read_text(path) if text is None else text
    lines = split_lines(text)
    i, kit, config_text, regs = header(lines, "probe")
    config = fields(config_text, CONFIG, "dòng 3 @config")
    if config["mode"] not in MODES:
        raise LogError(f"@config: chế độ lạ {config['mode']!r}")
    for label in regs:
        if not re.fullmatch(r"[A-Z]", label):
            raise LogError(f"@reg: nhãn {label!r} không phải một chữ hoa")
    if i >= len(lines):
        raise LogError("log thiếu @session")
    session = directive(lines[i], "session", ["id"], i + 1)["id"]
    if not re.fullmatch(r"[0-9a-f]{32}", session):
        raise LogError(f"dòng {i + 1}: id phiên không phải 32 hex")
    i += 1
    runs, procs = [], {}
    while i < len(lines) and lines[i].startswith("@run "):
        r = directive(lines[i], "run", ["seq", "label", "test", "proc", "load", "t"], i + 1)
        seq = integer(r["seq"], f"dòng {i + 1} seq")
        if seq != len(runs) + 1:
            raise LogError(f"dòng {i + 1}: lần chạy {seq}, chờ {len(runs) + 1}")
        if r["label"] not in regs:
            raise LogError(f"dòng {i + 1}: nhãn {r['label']} chưa đăng ký")
        if r["test"] not in TESTS:
            raise LogError(f"dòng {i + 1}: test lạ {r['test']!r}")
        if r["label"] in FLAT_ONLY and not r["test"].startswith(FLAT + ":"):
            raise LogError(f"dòng {i + 1}: nhãn {r['label']} chỉ chạy {FLAT}")
        proc = integer(r["proc"], f"dòng {i + 1} proc")
        key = (r["label"], r["test"])
        if proc != procs.get(key, 0) + 1:
            raise LogError(f"dòng {i + 1}: {key} tiến trình {proc}, chờ {procs.get(key, 0) + 1}")
        procs[key] = proc
        decimal(r["load"], f"dòng {i + 1} load")
        run = Run(seq, r["label"], r["test"], proc, integer(r["t"], f"dòng {i + 1} t"))
        start = i + 1
        i = start
        while i < len(lines) and not lines[i].startswith("@"):
            i += 1
        if i >= len(lines) or not lines[i].startswith("@end "):
            raise LogError(f"dòng {start}: lần chạy {seq} không có @end")
        e = directive(lines[i], "end", ["seq", "exit", "load", "sha256"], i + 1)
        if integer(e["seq"], f"dòng {i + 1} seq") != seq:
            raise LogError(f"dòng {i + 1}: @end của lần chạy {e['seq']}, đang mở {seq}")
        if integer(e["exit"], f"dòng {i + 1} exit") != 0:
            raise LogError(f"dòng {i + 1}: lần chạy {seq} thoát mã {e['exit']}")
        decimal(e["load"], f"dòng {i + 1} load")
        if not HEX64.fullmatch(e["sha256"]):
            raise LogError(f"dòng {i + 1}: sha256 sai dạng")
        body = lines[start:i]
        if verify_digest and digest(body) != e["sha256"]:
            raise LogError(f"dòng {i + 1}: băm các dòng của lần chạy {seq} không khớp (log bị sửa hay cắt)")
        read_body(run, body, start + 1, config["mode"])
        runs.append(run)
        i += 1
    if i >= len(lines):
        raise LogError("log thiếu @stop (bị cắt cụt?)")
    stop = directive(lines[i], "stop", ["runs"], i + 1)
    if integer(stop["runs"], f"dòng {i + 1} runs") != len(runs):
        raise LogError(f"dòng {i + 1}: @stop báo {stop['runs']} lần chạy, log có {len(runs)}")
    if i != len(lines) - 1:
        raise LogError(f"dòng {i + 2}: còn dòng sau @stop")
    if not runs:
        raise LogError("log không có lần chạy nào")
    return ProbeLog(path, kit, config, regs, session, runs)


def read_body(run, body, first, mode):
    """Các dòng của một lần chạy: dòng `UALLOC ...` và dòng kết quả test; dòng khác (cargo) bỏ qua."""
    file, test = run.test.split(":")
    scene_info = SCENE.get(test)
    ended = results = 0
    for k, line in enumerate(body):
        what = f"dòng {first + k}"
        if "test result:" in line:
            if not RESULT_OK.fullmatch(line):
                raise LogError(f"{what}: kết quả test không phải 'ok. 1 passed': {line[:80]!r}")
            results += 1
            continue
        if "UALLOC" not in line:
            continue
        if not line.startswith("UALLOC "):
            raise LogError(f"{what}: 'UALLOC' giữa dòng (dòng bị dính?)")
        kind, _, rest = line[len("UALLOC "):].partition(" ")
        if kind == "sizes":
            if test != "sizes" or run.sizes is not None:
                raise LogError(f"{what}: dòng sizes ngoài test sizes hay lặp")
            f = fields(rest, SIZES, what)
            run.sizes = {k: integer(v, f"{what} {k}") for k, v in f.items()}
        elif kind == "scene":
            f = fields(rest, ["name", "n", "warmup", "frames", "mode"], what)
            if scene_info is None or f["name"] != test or run.scene is not None:
                raise LogError(f"{what}: cảnh {f['name']!r} không phải của test {run.test} hay lặp")
            if integer(f["n"], f"{what} n") != scene_info[1]:
                raise LogError(f"{what}: n = {f['n']}, cảnh {test} cần {scene_info[1]}")
            if integer(f["warmup"], f"{what} warmup") != WARMUP or integer(f["frames"], f"{what} frames") != FRAMES:
                raise LogError(f"{what}: cần warmup={WARMUP} frames={FRAMES}")
            if f["mode"] != mode:
                raise LogError(f"{what}: chế độ {f['mode']} khác @config {mode}")
            run.scene = test
        elif kind == "frame":
            scene, frame, values = parse_frame(rest, what)
            if scene != run.scene or ended:
                raise LogError(f"{what}: khung của cảnh {scene!r} ngoài cảnh đang mở")
            if frame != len(run.frames):
                raise LogError(f"{what}: khung {frame}, chờ {len(run.frames)}")
            if ("dropflt" in values) != scene_info[3]:
                raise LogError(f"{what}: cảnh {scene} {'cần' if scene_info[3] else 'không có'} dropflt")
            check_frame(values, scene_info, what)
            run.frames[frame] = values
        elif kind == "hash":
            f = fields(rest, ["scene", "i", "sha256", "len"], what)
            frame = integer(f["i"], f"{what} i")
            if mode != "dump" or f["scene"] != run.scene or frame in run.hashes or not HEX64.fullmatch(f["sha256"]):
                raise LogError(f"{what}: dòng băm sai chỗ hay sai dạng")
            run.hashes[frame] = (f["sha256"], integer(f["len"], f"{what} len"))
        elif kind == "end":
            f = fields(rest, ["scene"], what)
            if f["scene"] != run.scene or ended:
                raise LogError(f"{what}: kết thúc cảnh {f['scene']!r} sai")
            ended += 1
        else:
            raise LogError(f"{what}: dòng UALLOC lạ {kind!r}")
    if results != 1:
        raise LogError(f"lần chạy {run.seq}: {results} dòng 'test result', cần 1")
    if test == "sizes":
        if run.sizes is None:
            raise LogError(f"lần chạy {run.seq}: test sizes không in kích thước")
        return
    if run.scene is None or not ended:
        raise LogError(f"lần chạy {run.seq}: cảnh {test} không mở hay không đóng")
    if len(run.frames) != FRAMES:
        raise LogError(f"lần chạy {run.seq}: {len(run.frames)} khung, cần {FRAMES}")
    if mode == "dump" and sorted(run.hashes) != list(range(FRAMES)):
        raise LogError(f"lần chạy {run.seq}: chế độ dump cần băm của mọi khung")


def check_frame(v, scene_info, what):
    if v["views"] != scene_info[2]:
        raise LogError(f"{what}: views = {v['views']}, cảnh cần {scene_info[2]}")
    if v["zalloc"] > v["alloc"]:
        raise LogError(f"{what}: zalloc > alloc")
    if not (v["live"] <= v["peak"] <= v["bytes"]) or v["peak"] < 0:
        raise LogError(f"{what}: cần live <= peak <= bytes và peak >= 0")
    if v["T"] > v["L"]:
        raise LogError(f"{what}: T > L")


def load(paths, verify_digest=True, sha=None, kit=None, const=None):
    """Đọc mọi log của một kết luận và kiểm chéo: cùng kit, cùng cấu hình (trừ chế độ: kiểm theo lệnh), cùng bản đăng ký,
    SHA khớp đăng ký, không phiên hay lần chạy nào đưa hai lần, `alloc = T + hằng số` ở Flat paint."""
    if not paths:
        raise LogError("không có log")
    return check([parse(p, verify_digest=verify_digest) for p in paths], sha, kit, const)


def check(logs, sha=None, kit=None, const=None):
    """Kiểm chéo các log đã đọc của cùng một kết luận (xem `load`). Trả lại chính danh sách."""
    if not logs:
        raise LogError("không có log")
    same_across(logs, "băm kit", lambda g: g.kit)
    same_across(logs, "cấu hình", lambda g: tuple(sorted((k, v) for k, v in g.config.items())))
    regs = {}
    for g in logs:
        for label, value in g.regs.items():
            if regs.setdefault(label, value) != value:
                raise LogError(f"{g.path}: nhãn {label} đăng ký khác log trước")
    if kit is not None and logs[0].kit != kit:
        raise LogError(f"băm kit {logs[0].kit} khác băm đăng ký {kit}")
    for label, want in (sha or {}).items():
        if label not in regs or regs[label][0] != want:
            raise LogError(f"SHA của {label} khác SHA đăng ký {want}")
    sessions, starts = set(), set()
    for g in logs:
        if g.session in sessions:
            raise LogError(f"{g.path}: phiên {g.session} đã đưa (cùng lượt hai lần)")
        sessions.add(g.session)
        for r in g.runs:
            if r.t in starts:
                raise LogError(f"{g.path}: lần chạy {r.seq} trùng thời điểm bắt đầu với lần chạy đã đưa")
            starts.add(r.t)
    for g in logs:
        for r in g.runs:
            if r.scene in ("flat_paint", "flat1k_paint"):
                if const is None or r.label not in const:
                    raise LogError(f"chưa đăng ký hằng số alloc - T của {r.label} (--const)")
                for frame, v in r.frames.items():
                    if v["alloc"] != v["T"] + const[r.label]:
                        raise LogError(
                            f"{g.path}: lần chạy {r.seq} khung {frame}: alloc {v['alloc']} != T {v['T']} + {const[r.label]}"
                        )
    return logs


def median(values):
    s = sorted(values)
    n = len(s)
    if not n:
        raise LogError("trung vị của tập rỗng")
    return Fraction(s[n // 2]) if n % 2 else Fraction(s[n // 2 - 1] + s[n // 2], 2)


def per_proc(logs, label, scene, quantity):
    """Trung vị qua 100 khung của mỗi tiến trình (theo thứ tự tiến trình)."""
    out = []
    for g in logs:
        for r in g.runs:
            if r.label == label and r.scene == scene:
                out.append((r.proc, g.session, median(v[quantity] for v in r.frames.values())))
    return [m for _, _, m in sorted(out)]


def three(logs, label, scene, quantity):
    values = per_proc(logs, label, scene, quantity)
    if len(values) != 3:
        raise LogError(f"{label} {scene}: {len(values)} tiến trình, quy tắc cần đúng 3")
    return values


def gate(logs, a, b):
    """Cổng dừng của b0: DỪNG nếu trung vị minflt hay peak (Flat paint) B/A > 0,6. Trả (kết luận, chi tiết)."""
    detail = {}
    stop = False
    for q in ("minflt", "peak"):
        va, vb = three(logs, a, "flat_paint", q), three(logs, b, "flat_paint", q)
        ma, mb = median(va), median(vb)
        over = mb > Fraction(3, 5) * ma
        stop |= over
        detail[q] = (va, vb, ma, mb, over)
    return ("DỪNG" if stop else "TIẾP TỤC"), detail


VERDICTS = ["KHÔNG ĐẠT", "CHƯA ĐỦ DỮ LIỆU", "ĐẠT"]  # xấu -> tốt


def verdict(logs, a, b):
    """Quy tắc 3.2 trên mọi cảnh có ở cả A và B. Trả (kết luận, {cảnh: (ngưỡng, A, B)})."""
    scenes = sorted({r.scene for g in logs for r in g.runs if r.label == a and r.scene}
                    & {r.scene for g in logs for r in g.runs if r.label == b and r.scene})
    if "flat_paint" not in scenes:
        raise LogError("quy tắc 3.2 cần cảnh flat_paint ở cả A và B")
    failed, every = False, True
    rows = {}
    for scene in scenes:
        limit = Fraction(3, 5) if scene == "flat_paint" else Fraction(21, 20)
        va, vb = three(logs, a, scene, "minflt"), three(logs, b, scene, "minflt")
        ma = median(va)
        rows[scene] = (limit, va, vb)
        every &= all(x <= limit * ma for x in vb)
        failed |= median(vb) > limit * ma
    if failed:
        return "KHÔNG ĐẠT", rows
    return ("ĐẠT" if every else "CHƯA ĐỦ DỮ LIỆU"), rows


def ceil_log2(n):
    return (n - 1).bit_length() if n > 1 else 0


def budget(logs, stage, a, b):
    """Ngân sách 3.1 (cột b2 hay b3) của B so A = main. Trả [(khoá, cảnh, đạt, mô tả)]."""
    out = []
    frames_b = [v for g in logs for r in g.runs if r.label == b and r.scene == "flat_paint" for v in r.frames.values()]
    if not frames_b:
        raise LogError("ngân sách cần flat_paint của B")
    ok = all(v["alloc"] <= v["T"] + 2 for v in frames_b)
    out.append(("alloc", "flat_paint", ok, "alloc <= T + 2 ở mọi khung"))
    main_realloc = median(three(logs, a, "flat_paint", "realloc"))
    for v in frames_b:
        grow = ceil_log2(v["L"])
        limit = main_realloc - (grow - 1) if stage == "b2" else Fraction(grow + 2)
        if v["realloc"] > limit:
            out.append(("realloc", "flat_paint", False, f"realloc {v['realloc']} > {limit}"))
            break
    else:
        out.append(("realloc", "flat_paint", True, "realloc(main) - (⌈log2 L⌉ - 1)" if stage == "b2" else "⌈log2 L⌉ + 2"))
    pa, pb = median(three(logs, a, "flat_paint", "peak")), median(three(logs, b, "flat_paint", "peak"))
    out.append(("peak", "flat_paint", pb <= Fraction(3, 5) * pa, f"{pb} <= 0,6 × {pa}"))
    others = sorted({r.scene for g in logs for r in g.runs if r.label == b and r.scene} - {"flat_paint"})
    for scene in others:
        for q in ("alloc", "peak"):
            ma, mb = median(three(logs, a, scene, q)), median(three(logs, b, scene, q))
            out.append((q, scene, mb <= ma, f"{mb} <= {ma}"))
    return out


def o4(logs, a, b):
    """So băm danh sách vẽ: mỗi nhãn phải cùng băm qua mọi tiến trình; trả {cảnh: (số khung, số khung lệch A/B)}."""
    table = {}
    for g in logs:
        if g.config["mode"] != "dump":
            raise LogError(f"{g.path}: O4 cần log chế độ dump")
        for r in g.runs:
            if not r.scene:
                continue
            for frame, h in r.hashes.items():
                seen = table.setdefault((r.label, r.scene), {})
                if seen.setdefault(frame, h) != h:
                    raise LogError(f"{r.label} {r.scene} khung {frame}: băm khác giữa các tiến trình (vẽ không tất định)")
    out = {}
    for (label, scene), frames in table.items():
        if label != a or (b, scene) not in table:
            continue
        other = table[(b, scene)]
        out[scene] = (len(frames), sum(1 for f, h in frames.items() if other.get(f) != h))
    return out


# --- strace ---------------------------------------------------------------------------------------------------------

STRACE = re.compile(r"(\d+) +(?:(\w+)\((.*)|<\.\.\. (\w+) resumed>(.*))$")
MARK = re.compile(r'"/UALLOC-MARK/(frame|drop)-(begin|end)/(\d+)"')
MEMORY = ("brk", "mmap", "munmap", "mremap", "madvise", "mprotect")


def strace_summary(path, frames=FRAMES):
    """Đếm lời gọi bộ nhớ của luồng đặt dấu, trong từng khoảng (frame, drop) của các khung đo 0..frames-1.
    Trả {(khoảng, lời gọi): [số lần, byte]} và số khung thấy được."""
    pending = {}
    window = {}  # tid -> (khoảng, khung) đang mở
    total, seen = {}, set()
    with open(path, encoding="utf-8", errors="replace") as f:
        for raw in f:
            raw = raw.rstrip("\n")
            m = STRACE.match(raw)
            if not m:
                continue
            tid = m[1]
            if m[2]:
                name, rest = m[2], m[3]
                if rest.endswith("<unfinished ...>"):
                    pending[tid] = (name, rest[: -len("<unfinished ...>")])
                    continue
            else:
                name, start = pending.pop(tid, (m[4], ""))
                rest = start + m[5]
            mark = MARK.search(rest) if name in ("statx", "newfstatat", "stat", "lstat") else None
            if mark:
                kind, edge, frame = mark[1], mark[2], int(mark[3])
                if edge == "begin":
                    window[tid] = (kind, frame)
                else:
                    window.pop(tid, None)
                continue
            if name not in MEMORY or tid not in window:
                continue
            kind, frame = window[tid]
            if frame >= frames:
                continue
            seen.add(frame)
            args = [a.strip() for a in rest.split(")")[0].split(",")]
            size = 0
            try:
                if name == "mmap":
                    size = int(args[1])
                elif name in ("munmap", "madvise", "mprotect"):
                    size = int(args[1])
                elif name == "mremap":
                    size = int(args[2]) - int(args[1])
            except (IndexError, ValueError):
                size = 0
            cell = total.setdefault((kind, name), [0, 0])
            cell[0] += 1
            cell[1] += size
    return total, len(seen)


# --- CLI ------------------------------------------------------------------------------------------------------------


def pairs(items, what):
    out = {}
    for item in items or []:
        k, sep, v = item.partition("=")
        if not sep or not k:
            raise LogError(f"{what}: {item!r} cần dạng NHÃN=giá trị")
        out[k] = v
    return out


def show(x):
    x = Fraction(x)
    return str(x.numerator) if x.denominator == 1 else f"{float(x):.1f}"


def main(argv):
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    p = argparse.ArgumentParser(prog="probe.py")
    p.add_argument("command", choices=["table", "gate", "verdict", "budget", "o4", "strace"])
    p.add_argument("logs", nargs="+")
    p.add_argument("--a", default="A")
    p.add_argument("--b", default="B")
    p.add_argument("--const", action="append")
    p.add_argument("--sha", action="append")
    p.add_argument("--kit")
    p.add_argument("--stage", choices=["b2", "b3"], default="b3")
    p.add_argument("--frames", type=int, default=FRAMES)
    p.add_argument("--no-digest", action="store_true", help="bỏ kiểm băm từng lần chạy (chỉ để chẩn đoán)")
    args = p.parse_args(argv)
    try:
        if args.command == "strace":
            for path in args.logs:
                total, seen = strace_summary(path, args.frames)
                print(f"\n## {path}: {seen} khung có lời gọi bộ nhớ trong khoảng đo\n")
                print("| Khoảng | Lời gọi | Số lần | Mỗi khung | Byte mỗi khung |\n|---|---|---:|---:|---:|")
                for (kind, name), (count, size) in sorted(total.items()):
                    print(f"| {kind} | {name} | {count} | {count / args.frames:.2f} | {size / args.frames:.0f} |")
            return 0
        const = {k: integer(v, "--const") for k, v in pairs(args.const, "--const").items()}
        sha = pairs(args.sha, "--sha")
        for k, v in sha.items():
            if not HEX40.fullmatch(v):
                raise LogError(f"--sha {k}: không phải 40 hex")
        logs = load(args.logs, not args.no_digest, sha, args.kit, const)
        if args.command == "table":
            print_table(logs)
        elif args.command == "gate":
            result, detail = gate(logs, args.a, args.b)
            for q, (va, vb, ma, mb, over) in detail.items():
                ratio = "∞" if ma == 0 and mb else ("0" if mb == 0 else f"{float(mb / ma):.3f}")
                print(f"{q}: A {[show(x) for x in va]} trung vị {show(ma)}; B {[show(x) for x in vb]} trung vị {show(mb)}; "
                      f"B/A = {ratio} {'> 0,6' if over else '<= 0,6'}")
            print(f"cổng b0: {result}")
        elif args.command == "verdict":
            result, rows = verdict(logs, args.a, args.b)
            for scene, (limit, va, vb) in rows.items():
                print(f"{scene}: ngưỡng {limit}×; A {[show(x) for x in va]}; B {[show(x) for x in vb]}")
            print(f"quy tắc 3.2: {result}")
        elif args.command == "budget":
            for key, scene, ok, text in budget(logs, args.stage, args.a, args.b):
                print(f"{key} {scene}: {'đạt' if ok else 'KHÔNG ĐẠT'} ({text})")
        elif args.command == "o4":
            for scene, (n, bad) in sorted(o4(logs, args.a, args.b).items()):
                print(f"{scene}: {n} khung, lệch {bad}")
    except LogError as e:
        print(f"log sai: {e}", file=sys.stderr)
        return 2
    return 0


def print_table(logs):
    labels = sorted({r.label for g in logs for r in g.runs})
    for g in logs:
        for r in g.runs:
            if r.sizes:
                print(f"size_of ({r.label}): " + ", ".join(f"{k} {v}" for k, v in r.sizes.items()))
    print("\n| Nhãn | Cảnh | Tiến trình | alloc | realloc | dealloc | byte xin | peak | sống cuối | minflt | minflt huỷ | T | L |")
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for label in labels:
        for scene in SCENE:
            runs = [r for g in logs for r in g.runs if r.label == label and r.scene == scene]
            if not runs:
                continue
            row = []
            for q in ("alloc", "realloc", "dealloc", "bytes", "peak", "live", "minflt", "dropflt", "T", "L"):
                per = [median(v[q] for v in r.frames.values()) for r in runs if q in r.frames[0]]
                if not per:
                    row.append("–")
                    continue
                lo = min(min(v[q] for v in r.frames.values()) for r in runs if q in r.frames[0])
                hi = max(max(v[q] for v in r.frames.values()) for r in runs if q in r.frames[0])
                cell = show(median(per))
                row.append(cell if lo == hi else f"{cell} ({show(lo)}…{show(hi)})")
            print(f"| {label} | {scene} | {len(runs)} | " + " | ".join(row) + " |")


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
