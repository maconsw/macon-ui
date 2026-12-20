"""Đọc log tệp dò của U-ALLOC (`changes/U-ALLOC.md` mục 3.1 (2), 3.2, 3.4, 4/O4, hàng b0 của mục 6) và tính kết luận.

    python probe.py table   REG LOG...                    bảng số mỗi (nhãn, cảnh)
    python probe.py gate    REG LOG...                    cổng dừng của b0 (Flat paint, minflt và peak B/A)
    python probe.py verdict REG LOG...                    quy tắc 3.2 (lỗi trang, mọi cảnh đã đăng ký của A và B)
    python probe.py budget  --stage b2|b3 REG LOG...      ngân sách 3.1 (cột b2, b3)
    python probe.py o4      REG LOG...                    so băm danh sách vẽ từng khung (log chế độ dump)
    python probe.py strace  TỆP... [--frames 100]         lời gọi hệ thống bộ nhớ mỗi khung (tệp strace của chế độ mark)

REG (bắt buộc, mọi lệnh trừ `strace`): `--kit <64 hex>`, `--sha NHÃN=<40 hex>` và `--patch NHÃN=<64 hex>|-` cho MỌI nhãn có
`@reg` trong log, `--const NHÃN=<số>` (hằng số alloc - T ở Flat paint) cho mọi nhãn có cảnh Flat paint; `--a`, `--b` (mặc định
A, B). Log sai hay thiếu: in lý do, mã thoát 2. `o4` in một dòng kết luận `O4: GIỐNG HỆT | LỆCH | CHƯA ĐỦ DỮ LIỆU`, mã thoát
0 / 1 / 2. `--v0-log`: đọc log b0 đã commit (định dạng v0, không có `@plan`; xem `V0_LOGS`).

Phần riêng của log tệp dò (sau phần đầu chung của `kitlog.py`):

    @config host=.. cpu=.. rustc=.. glibc=.. thp=.. rustflags=.. mode=count|dump|mark env=<VAR=v,...|->
    @reg ...                                (kitlog.py; đúng các nhãn của @plan, cùng thứ tự)
    @plan labels=<A,B,..> scenes=<cảnh,..> procs=<số> probe_order=v1
    @session id=<32 hex>
    @run seq=<k> label=<nhãn> test=<tệp>:<test> proc=<p> load=<thập phân> t=<ns>
      ... dòng của cargo: không có `Compiling`; đúng một `Running tests/<tệp>.rs (.../target/probe-<nhãn>/...)`
      UALLOC scene name=<cảnh> n=<số> warmup=10 frames=100 mode=<chế độ>
      UALLOC frame scene=<cảnh> i=<0..99> views= alloc= zalloc= realloc= dealloc= bytes= peak= live= minflt= [dropflt=] T= L= G=
      UALLOC hash scene=<cảnh> i=<khung> sha256=<64 hex> len=<byte>       (chế độ dump: run.py thay dòng `UALLOC dump`)
      UALLOC end scene=<cảnh>
      UALLOC sizes Primitive= TextPrimitive= RectPrimitive= TextStyle= ClipGroup= DisplayList= Step=   (test `sizes`)
      test result: ok. 1 passed; ...
    @end seq=<k> exit=<mã> load=<thập phân> sha256=<băm các dòng của lần chạy>
    @stop runs=<số lần chạy> reason=done|load|error

KẾ HOẠCH ghi trước lần chạy đầu: lần chạy thứ k phải đúng phần tử thứ k của `probe_order(labels, scenes, procs)` (nhãn, test,
tiến trình); log chỉ được đọc khi `reason=done` và số lần chạy bằng độ dài kế hoạch (dừng sớm vì tải hay lỗi: từ chối).

Mọi lệnh kết luận (`gate`, `verdict`, `budget`, `o4`) đòi ĐỦ tập đã đăng ký (`require`): cấu hình đăng ký (`REGISTERED`; chế
độ `count`, riêng `o4` chế độ `dump`); với mỗi nhãn A, B: mọi cảnh của nhãn (`scenes_for`: C chỉ cảnh Flat), mỗi cảnh đúng 3
tiến trình (`o4`: 1) cùng một phiên, có lần chạy `sizes`, và `size_of` giống nhau giữa các nhãn. Thiếu thì LogError: không bao
giờ ĐẠT hay TIẾP TỤC từ dữ liệu thiếu.

Bảng khoá: (nhãn, test, tiến trình, cảnh, khung, đại lượng) có đúng một lần. Ràng buộc chéo: khung 0..99 đủ và liên tiếp,
`n`/`views`/tệp đúng theo cảnh, `zalloc <= alloc`, `alloc >= 1 => bytes >= 1`, `0 <= peak`, `live <= peak <= bytes`, `T <= L`,
T và L hằng qua các khung ở cảnh `*_paint`, ở `flat_paint` và `flat1k_paint` `alloc = T + hằng số của bản` (`--const`), C
(`c5fa91e`) không có cảnh của `alloc_probe_scenes`. Băm `@end` chỉ chống sửa nhầm hay cắt cụt: ai sửa log cũng tính lại được, nó
không phải chữ ký.
"""

import argparse
import hashlib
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
    split_lines,
)

FRAMES = 100
WARMUP = 10
PROCS = 3  # tiến trình mỗi (nhãn, cảnh) của 3.2 và cổng b0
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
# Cảnh chỉ vẽ lại, không dựng lại: T, L của danh sách vẽ không đổi qua các khung.
PAINT = {"flat_paint", "flat1k_paint", "keyed_paint"}
TESTS = {f"{f}:{s}" for s, (f, *_rest) in SCENE.items()} | {f"{FLAT}:sizes"}
COUNTS = ["views", "alloc", "zalloc", "realloc", "dealloc", "bytes", "peak", "live", "minflt", "T", "L", "G"]
SIZES = ["Primitive", "TextPrimitive", "RectPrimitive", "TextStyle", "ClipGroup", "DisplayList", "Step"]
CONFIG = ["host", "cpu", "rustc", "glibc", "thp", "rustflags", "mode", "env"]
MODES = {"count", "dump", "mark"}
# Cấu hình đăng ký cho mọi kết luận (3.1 (2), 3.2): `taskset -c 5`, `RUSTFLAGS=--cap-lints=warn`, không biến môi trường glibc.
REGISTERED = {"cpu": "5", "rustflags": "--cap-lints=warn", "env": "-"}
# Nhãn chỉ chạy `alloc_probe_flat` (C = c5fa91e không có VirtualList).
FLAT_ONLY = {"C"}
ORDER = "v1"  # tên của thuật toán `probe_order` ghi trong @plan
STOP_REASONS = {"done", "load", "error"}
RESULT_OK = re.compile(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; \d+ filtered out; finished in [\d.]+s")
COMPILING = re.compile(r"\s*Compiling\s")
RUNNING = re.compile(r" *Running tests/(\w+)\.rs \((.+)\)")


def _n(name):
    return rf"(?P<{name}>0|[1-9][0-9]*)"


FRAME = re.compile(
    rf"scene=(?P<scene>\S+) i={_n('i')} views={_n('views')} alloc={_n('alloc')} zalloc={_n('zalloc')} "
    rf"realloc={_n('realloc')} dealloc={_n('dealloc')} bytes={_n('bytes')} peak={_n('peak')} "
    rf"live=(?P<live>-?(?:0|[1-9][0-9]*)) minflt={_n('minflt')}(?: dropflt={_n('dropflt')})? "
    rf"T={_n('T')} L={_n('L')} G={_n('G')}"
)

# Log b0 đã commit (`changes/U-ALLOC/b0/b0-logs.tar.gz`, kit `d49c2ce`): định dạng v0, không có @plan và @stop không có
# `reason`. Chỉ đọc được bằng `--v0-log`, và chỉ đúng tám tệp này (sha256 của cả tệp); kế hoạch lấy theo lệnh của `b0.sh`.
# Băm là của log ĐÃ ẨN DANH HOÁ (ualloc-b0-fix2, `anonymize.py`: `/home/<tên>` -> `/home/USER` ở dòng `Running`, băm `@end`
# tính lại); sha256 của log gốc và cách kiểm kết quả không đổi: `changes/U-ALLOC.md` mục 13.
V0_LOGS = {
    "a56f4d33cdb01acd21a6ac664c12ba83c86aa6a37966f370aab8c55a070e69f3": ("b0-count.log", "A,B,C", "all", 3),
    "8207783b0fa32b9ea167ddcac23af0b97659b193485de013a40f2f962ae71d5a": ("b0-dump.log", "A,B,C", "all", 1),
    "76e0d98fc7d399236d6da515070b297ced63837cf8d114763c4f8d7c5e0bafba": ("b0-mark.log", "A,B", "flat_paint", 1),
    "164b20ff5caecf1d50d6eea2cfff8019cdc2d9b15632e3c2cd5075bde0b986b3": ("b0-env-trim.log", "A,B", "flat_paint", 3),
    "7e586eccca830102146f2495d1c012b658894a7c13f5dcf817c849fa49d75904": ("b0-env-toppad.log", "A,B", "flat_paint", 3),
    "0ec7d6abdb5c86c479fa77c1cb1df437fd039aa9862916f5311870742bd1d2e0": ("b0-env-mmap32m.log", "A,B", "flat_paint", 3),
    "9fdcda20985dda18b3580de358431779a7e766aed1cf897dbd60fb264811a8b7": ("b0-env-mmap128k.log", "A,B", "flat_paint", 3),
    "1f047fe91d9013f1972417b4b26470ba8d514ea6ef5513d1595853df6e5fb637": ("b0-env-all.log", "A,B", "flat_paint", 3),
}


def scenes_for(label):
    """Tập cảnh đăng ký của một nhãn: C chỉ cảnh của `alloc_probe_flat`, nhãn khác mọi cảnh."""
    return [s for s, info in SCENE.items() if label not in FLAT_ONLY or info[0] == FLAT]


def probe_order(labels, scenes, procs):
    """Thứ tự lần chạy (`probe_order=v1`): `sizes` mỗi nhãn một lần, rồi mỗi cảnh `procs` vòng, vòng chẵn (đếm từ 1) đảo thứ
    tự nhãn (A B, B A, A B). Nhãn trong FLAT_ONLY bỏ cảnh của `alloc_probe_scenes`. Trả [(nhãn, test)]."""
    order = [(label, f"{FLAT}:sizes") for label in labels]
    for scene in scenes:
        file = SCENE[scene][0]
        usable = [label for label in labels if file == FLAT or label not in FLAT_ONLY]
        for r in range(procs):
            for label in (usable if r % 2 == 0 else usable[::-1]):
                order.append((label, f"{file}:{scene}"))
    return order


class Plan:
    def __init__(self, labels, scenes, procs):
        self.labels, self.scenes, self.procs = labels, scenes, procs
        self.order = probe_order(labels, scenes, procs)


def plan_of(labels, scenes, procs, regs, what):
    labels, scenes = labels.split(","), (list(SCENE) if scenes == "all" else scenes.split(","))
    if len(set(labels)) != len(labels) or labels != list(regs):
        raise LogError(f"{what}: nhãn {labels} phải khác nhau và đúng các nhãn @reg {list(regs)} theo thứ tự")
    if len(set(scenes)) != len(scenes) or any(s not in SCENE for s in scenes):
        raise LogError(f"{what}: cảnh {scenes} lặp hay lạ")
    if procs < 1:
        raise LogError(f"{what}: procs = {procs}")
    return Plan(labels, scenes, procs)


class Run:
    def __init__(self, seq, label, test, proc, t):
        self.seq, self.label, self.test, self.proc, self.t = seq, label, test, proc, t
        self.scene = None  # tên cảnh
        self.frames = {}  # khung -> {đại lượng: số}
        self.hashes = {}  # khung -> (sha256, len)
        self.sizes = None


class ProbeLog:
    def __init__(self, path, kit, config, regs, session, runs, plan, v0):
        self.path, self.kit, self.config, self.regs, self.session, self.runs = path, kit, config, regs, session, runs
        self.plan, self.v0 = plan, v0


def parse_frame(rest, what):
    """`scene=.. i=.. views=.. ...` -> (cảnh, khung, {đại lượng: số}). Đúng thứ tự trường, số nguyên không âm không có số 0
    đứng đầu (riêng `live` có dấu, không nhận `-0`)."""
    m = FRAME.fullmatch(rest)
    if not m:
        raise LogError(f"{what}: dòng khung sai dạng (thứ tự/tập trường hay số)")
    if m["live"] == "-0":
        raise LogError(f"{what}: live = -0")
    values = {k: int(m[k]) for k in COUNTS}
    if m["dropflt"] is not None:
        values["dropflt"] = int(m["dropflt"])
    return m["scene"], int(m["i"]), values


def parse(path, text=None, verify_digest=True, v0=False):
    """Một log tệp dò -> ProbeLog. Sai, thiếu hay dừng sớm thì LogError (kèm tệp, dòng). `v0`: cho phép log b0 đã commit
    (V0_LOGS) không có @plan."""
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
        raise LogError("log thiếu @plan")
    old = None
    if lines[i].startswith("@plan "):
        p = directive(lines[i], "plan", ["labels", "scenes", "procs", "probe_order"], i + 1)
        if p["probe_order"] != ORDER:
            raise LogError(f"dòng {i + 1}: probe_order {p['probe_order']!r}, kit biết {ORDER!r}")
        plan = plan_of(p["labels"], p["scenes"], integer(p["procs"], f"dòng {i + 1} procs"), regs, f"dòng {i + 1} @plan")
        i += 1
    else:
        if not v0:
            raise LogError(f"dòng {i + 1}: thiếu @plan (log định dạng v0 của b0 chỉ đọc được bằng --v0-log)")
        old = V0_LOGS.get(hashlib.sha256(text.encode("utf-8")).hexdigest())
        if old is None:
            raise LogError(f"dòng {i + 1}: thiếu @plan, và log không phải log b0 đã commit (--v0-log chỉ nhận V0_LOGS)")
        plan = plan_of(old[1], old[2], old[3], regs, f"V0_LOGS {old[0]}")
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
        if seq > len(plan.order):
            raise LogError(f"dòng {i + 1}: lần chạy {seq} ngoài kế hoạch ({len(plan.order)} lần chạy)")
        label, test = plan.order[seq - 1]
        proc = integer(r["proc"], f"dòng {i + 1} proc")
        want = procs.get((label, test), 0) + 1
        if (r["label"], r["test"], proc) != (label, test, want):
            raise LogError(f"dòng {i + 1}: lần chạy {seq} là {r['label']} {r['test']} tiến trình {proc}, "
                           f"kế hoạch cần {label} {test} tiến trình {want}")
        procs[(label, test)] = want
        decimal(r["load"], f"dòng {i + 1} load")
        run = Run(seq, label, test, proc, integer(r["t"], f"dòng {i + 1} t"))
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
    if old is None:
        stop = directive(lines[i], "stop", ["runs", "reason"], i + 1)
        if stop["reason"] not in STOP_REASONS:
            raise LogError(f"dòng {i + 1}: lý do dừng lạ {stop['reason']!r}")
    else:
        stop = dict(directive(lines[i], "stop", ["runs"], i + 1), reason="done")
    if integer(stop["runs"], f"dòng {i + 1} runs") != len(runs):
        raise LogError(f"dòng {i + 1}: @stop báo {stop['runs']} lần chạy, log có {len(runs)}")
    if i != len(lines) - 1:
        raise LogError(f"dòng {i + 2}: còn dòng sau @stop")
    if stop["reason"] != "done" or len(runs) != len(plan.order):
        raise LogError(f"dòng {i + 1}: log dừng sớm (reason={stop['reason']}) sau {len(runs)}/{len(plan.order)} lần chạy "
                       f"của kế hoạch: không tính kết luận")
    return ProbeLog(path, kit, config, regs, session, runs, plan, old is not None)


def read_body(run, body, first, mode):
    """Các dòng của một lần chạy: dòng `UALLOC ...`, dòng kết quả test và dòng `Running` của cargo; không được có `Compiling`
    (bản sao bị biên dịch lại sau `prepare`); dòng khác của cargo bỏ qua."""
    file, test = run.test.split(":")
    scene_info = SCENE.get(test)
    ended = results = running = 0
    for k, line in enumerate(body):
        what = f"dòng {first + k}"
        if COMPILING.match(line):
            raise LogError(f"{what}: lần chạy {run.seq} có dòng Compiling (bản sao đổi sau prepare?)")
        if line.lstrip().startswith("Running "):
            m = RUNNING.fullmatch(line)
            if not m or m[1] != file or f"/target/probe-{run.label}/" not in m[2]:
                raise LogError(f"{what}: dòng Running không phải tests/{file}.rs trong target/probe-{run.label}/: {line[:120]!r}")
            running += 1
            continue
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
    if running != 1:
        raise LogError(f"lần chạy {run.seq}: {running} dòng Running, cần 1")
    if test == "sizes":
        if run.sizes is None:
            raise LogError(f"lần chạy {run.seq}: test sizes không in kích thước")
        return
    if run.scene is None or not ended:
        raise LogError(f"lần chạy {run.seq}: cảnh {test} không mở hay không đóng")
    if len(run.frames) != FRAMES:
        raise LogError(f"lần chạy {run.seq}: {len(run.frames)} khung, cần {FRAMES}")
    if test in PAINT and len({(v["T"], v["L"]) for v in run.frames.values()}) != 1:
        raise LogError(f"lần chạy {run.seq}: T, L đổi giữa các khung của cảnh chỉ vẽ lại {test}")
    if mode == "dump" and sorted(run.hashes) != list(range(FRAMES)):
        raise LogError(f"lần chạy {run.seq}: chế độ dump cần băm của mọi khung")


def check_frame(v, scene_info, what):
    if v["views"] != scene_info[2]:
        raise LogError(f"{what}: views = {v['views']}, cảnh cần {scene_info[2]}")
    if v["zalloc"] > v["alloc"]:
        raise LogError(f"{what}: zalloc > alloc")
    if v["alloc"] >= 1 and v["bytes"] < 1:
        raise LogError(f"{what}: alloc >= 1 mà bytes = 0")
    if not (v["live"] <= v["peak"] <= v["bytes"]) or v["peak"] < 0:
        raise LogError(f"{what}: cần live <= peak <= bytes và peak >= 0")
    if v["T"] > v["L"]:
        raise LogError(f"{what}: T > L")


def load(paths, sha, kit, const, patch, verify_digest=True, v0=False):
    """Đọc mọi log của một kết luận và kiểm chéo (`check`)."""
    if not paths:
        raise LogError("không có log")
    return check([parse(p, verify_digest=verify_digest, v0=v0) for p in paths], sha, kit, const, patch)


def check(logs, sha, kit, const, patch):
    """Kiểm chéo các log đã đọc của cùng một kết luận: cùng kit và bằng `kit` đăng ký; cùng cấu hình (chế độ và cấu hình đăng
    ký kiểm theo lệnh, `require`); cùng bản đăng ký, và SHA, patch của MỌI nhãn khớp `sha`, `patch`; không phiên hay lần chạy
    nào đưa hai lần; `alloc = T + hằng số` ở Flat paint. Trả lại chính danh sách."""
    if not logs:
        raise LogError("không có log")
    if kit is None or sha is None or patch is None or const is None:
        raise LogError("cần đủ --kit, --sha, --patch và --const đã đăng ký")
    same_across(logs, "băm kit", lambda g: g.kit)
    same_across(logs, "cấu hình", lambda g: tuple(sorted((k, v) for k, v in g.config.items())))
    regs = {}
    for g in logs:
        for label, value in g.regs.items():
            if regs.setdefault(label, value) != value:
                raise LogError(f"{g.path}: nhãn {label} đăng ký khác log trước")
    if logs[0].kit != kit:
        raise LogError(f"băm kit {logs[0].kit} khác băm đăng ký {kit}")
    for k, given, name in ((0, sha, "SHA"), (1, patch, "patch")):
        for label in sorted(set(regs) | set(given)):
            if label not in given:
                raise LogError(f"thiếu {name} đăng ký của {label} (--{name.lower()})")
            if label not in regs or regs[label][k] != given[label]:
                raise LogError(f"{name} của {label} trong log khác {name} đăng ký {given[label]}")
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
                if r.label not in const:
                    raise LogError(f"chưa đăng ký hằng số alloc - T của {r.label} (--const)")
                for frame, v in r.frames.items():
                    if v["alloc"] != v["T"] + const[r.label]:
                        raise LogError(
                            f"{g.path}: lần chạy {r.seq} khung {frame}: alloc {v['alloc']} != T {v['T']} + {const[r.label]}"
                        )
    return logs


def require(logs, labels, mode, procs):
    """Đủ tập đã đăng ký cho một kết luận (3.4): cấu hình đăng ký và chế độ `mode`; mỗi nhãn trong `labels` có mọi cảnh của
    `scenes_for`, mỗi cảnh đúng `procs` tiến trình cùng một phiên, có lần chạy `sizes`; `size_of` giống nhau giữa các nhãn.
    Thiếu: LogError (CHƯA ĐỦ DỮ LIỆU), không bao giờ thành ĐẠT hay TIẾP TỤC."""
    if len(set(labels)) != len(labels):
        raise LogError(f"nhãn so sánh trùng nhau: {labels}")
    for g in logs:
        if g.config["mode"] != mode:
            raise LogError(f"{g.path}: kết luận này cần mode={mode}, log có mode={g.config['mode']}")
        for k, want in REGISTERED.items():
            if g.config[k] != want:
                raise LogError(f"{g.path}: kết luận cần {k}={want} (cấu hình đăng ký), log có {k}={g.config[k]}")
    sizes = set()
    for label in labels:
        where, have_sizes = {}, False
        for g in logs:
            for r in g.runs:
                if r.label != label:
                    continue
                if r.scene is None:
                    have_sizes = True
                    sizes.add(tuple(sorted(r.sizes.items())))
                else:
                    where.setdefault(r.scene, []).append(g.session)
        missing = [s for s in scenes_for(label) if s not in where]
        if missing:
            raise LogError(f"{label}: thiếu cảnh {missing}; kết luận cần đủ cảnh đã đăng ký (CHƯA ĐỦ DỮ LIỆU)")
        for scene, sessions in where.items():
            if len(sessions) != procs:
                raise LogError(f"{label} {scene}: {len(sessions)} tiến trình, kết luận cần đúng {procs}")
            if len(set(sessions)) != 1:
                raise LogError(f"{label} {scene}: các tiến trình đến từ nhiều phiên")
        if not have_sizes:
            raise LogError(f"{label}: thiếu lần chạy sizes")
    if len(sizes) != 1:
        raise LogError(f"size_of khác nhau giữa các nhãn hay lần chạy: {sorted(sizes)}")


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
    if len(values) != PROCS:
        raise LogError(f"{label} {scene}: {len(values)} tiến trình, quy tắc cần đúng {PROCS}")
    return values


GATES = ["DỪNG", "CHƯA ĐỦ DỮ LIỆU", "TIẾP TỤC"]  # xấu -> tốt


def gate(logs, a, b):
    """Cổng dừng của b0: DỪNG nếu trung vị minflt hay peak (Flat paint) B > 0,6 × A. Trung vị A = 0 mà B = 0 thì tỉ lệ không
    xác định: CHƯA ĐỦ DỮ LIỆU (không TIẾP TỤC). Trả (kết luận, chi tiết)."""
    require(logs, [a, b], "count", PROCS)
    detail = {}
    stop = undefined = False
    for q in ("minflt", "peak"):
        va, vb = three(logs, a, "flat_paint", q), three(logs, b, "flat_paint", q)
        ma, mb = median(va), median(vb)
        over = mb > Fraction(3, 5) * ma
        stop |= over
        undefined |= ma == 0 and mb == 0
        detail[q] = (va, vb, ma, mb, over)
    return ("DỪNG" if stop else "CHƯA ĐỦ DỮ LIỆU" if undefined else "TIẾP TỤC"), detail


VERDICTS = ["KHÔNG ĐẠT", "CHƯA ĐỦ DỮ LIỆU", "ĐẠT"]  # xấu -> tốt


def common_scenes(a, b):
    return [s for s in scenes_for(b) if s in scenes_for(a)]


def verdict(logs, a, b):
    """Quy tắc 3.2 trên mọi cảnh đăng ký của A và B (đủ cảnh, `require`). Trả (kết luận, {cảnh: (ngưỡng, A, B)})."""
    require(logs, [a, b], "count", PROCS)
    failed, every = False, True
    rows = {}
    for scene in common_scenes(a, b):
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
    """Ngân sách 3.1 (cột b2 hay b3) của B so A = main, trên mọi cảnh đăng ký. Trả [(khoá, cảnh, đạt, mô tả)]."""
    require(logs, [a, b], "count", PROCS)
    out = []
    frames_b = [v for g in logs for r in g.runs if r.label == b and r.scene == "flat_paint" for v in r.frames.values()]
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
    for scene in sorted(s for s in common_scenes(a, b) if s != "flat_paint"):
        for q in ("alloc", "peak"):
            ma, mb = median(three(logs, a, scene, q)), median(three(logs, b, scene, q))
            out.append((q, scene, mb <= ma, f"{mb} <= {ma}"))
    return out


def o4(logs, a, b):
    """So băm danh sách vẽ trên mọi cảnh đăng ký chung của A và B (log chế độ dump, một tiến trình mỗi cảnh). Trả (GIỐNG HỆT
    | LỆCH, {cảnh: (số khung, số khung lệch)}). Thiếu cảnh hay khung: LogError (CHƯA ĐỦ DỮ LIỆU)."""
    require(logs, [a, b], "dump", 1)
    table = {}
    for g in logs:
        for r in g.runs:
            if not r.scene:
                continue
            for frame, h in r.hashes.items():
                seen = table.setdefault((r.label, r.scene), {})
                if seen.setdefault(frame, h) != h:
                    raise LogError(f"{r.label} {r.scene} khung {frame}: băm khác giữa các tiến trình (vẽ không tất định)")
    out = {}
    for scene in common_scenes(a, b):
        mine, other = table.get((a, scene), {}), table.get((b, scene), {})
        if sorted(mine) != list(range(FRAMES)) or sorted(other) != list(range(FRAMES)):
            raise LogError(f"O4 {scene}: thiếu băm khung")
        out[scene] = (FRAMES, sum(1 for f, h in mine.items() if other[f] != h))
    return ("GIỐNG HỆT" if all(bad == 0 for _, bad in out.values()) else "LỆCH"), out


# --- strace ---------------------------------------------------------------------------------------------------------

STRACE = re.compile(r"(\d+) +(?:(\w+)\((.*)|<\.\.\. (\w+) resumed>(.*))$")
MARK = re.compile(r'"/UALLOC-MARK/(frame|drop)-(begin|end)/(\d+)"')
MEMORY = ("brk", "mmap", "munmap", "mremap", "madvise", "mprotect")


def strace_summary(path, frames=FRAMES, drop=True):
    """Đếm lời gọi bộ nhớ của luồng đặt dấu, trong từng khoảng (frame, drop) của các khung đo 0..frames-1. Mỗi khoảng đo phải
    có đúng một dấu mở và một dấu đóng, theo cặp (khoảng `drop` chỉ khi cảnh có lượt huỷ, `drop`); thiếu thì LogError, nên
    "0 lời gọi" chỉ ra khi đã thấy đủ dấu. Trả ({(khoảng, lời gọi): [số lần, byte]}, số khung có lời gọi, {khoảng: số khung đủ dấu})."""
    pending = {}
    window = {}  # tid -> (khoảng, khung) đang mở
    total, seen, closed = {}, set(), {}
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
                    if tid in window:
                        raise LogError(f"{path}: dấu {kind}-begin/{frame} khi khoảng {window[tid]} chưa đóng")
                    window[tid] = (kind, frame)
                else:
                    if window.pop(tid, None) != (kind, frame):
                        raise LogError(f"{path}: dấu {kind}-end/{frame} không khớp khoảng đang mở")
                    if frame < frames:
                        key = (kind, frame)
                        closed[key] = closed.get(key, 0) + 1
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
    if window:
        raise LogError(f"{path}: khoảng chưa đóng ở cuối tệp: {sorted(window.values())}")
    kinds = ("frame", "drop") if drop else ("frame",)
    for kind in ("frame", "drop"):
        have = [f for f in range(frames) if closed.get((kind, f))]
        if kind in kinds and (len(have) != frames or any(closed[(kind, f)] != 1 for f in have)):
            raise LogError(f"{path}: khoảng {kind}: {len(have)}/{frames} khung có đúng một cặp dấu")
        if kind not in kinds and have:
            raise LogError(f"{path}: cảnh không có lượt huỷ mà có dấu drop")
    return total, len(seen), {kind: frames for kind in kinds}


def strace_scene(path):
    """Cảnh của một tệp strace do run.py đặt tên `<log>-<seq>-<nhãn>-<cảnh>.txt`."""
    m = re.search(r"-[A-Z]-(\w+)\.txt$", path)
    if not m or m[1] not in SCENE:
        raise LogError(f"{path}: tên tệp không cho biết cảnh đo (cần <log>-<seq>-<nhãn>-<cảnh>.txt của run.py)")
    return m[1]


# --- CLI ------------------------------------------------------------------------------------------------------------


def pairs(items, what):
    out = {}
    for item in items or []:
        k, sep, v = item.partition("=")
        if not sep or not k or k in out:
            raise LogError(f"{what}: {item!r} cần dạng NHÃN=giá trị, mỗi nhãn một lần")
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
    p.add_argument("--patch", action="append")
    p.add_argument("--kit")
    p.add_argument("--stage", choices=["b2", "b3"], default="b3")
    p.add_argument("--frames", type=int, default=FRAMES)
    p.add_argument("--no-digest", action="store_true", help="bỏ kiểm băm từng lần chạy (chỉ để chẩn đoán)")
    p.add_argument("--v0-log", action="store_true", help="đọc log b0 đã commit (định dạng v0, V0_LOGS)")
    args = p.parse_args(argv)
    try:
        if args.command == "strace":
            for path in args.logs:
                scene = strace_scene(path)
                total, seen, marks = strace_summary(path, args.frames, SCENE[scene][3])
                print(f"\n## {path}: {scene}, dấu đủ {marks}; {seen} khung có lời gọi bộ nhớ trong khoảng đo\n")
                print("| Khoảng | Lời gọi | Số lần | Mỗi khung | Byte mỗi khung |\n|---|---|---:|---:|---:|")
                for (kind, name), (count, size) in sorted(total.items()):
                    print(f"| {kind} | {name} | {count} | {count / args.frames:.2f} | {size / args.frames:.0f} |")
            return 0
        if args.kit is None or not HEX64.fullmatch(args.kit):
            raise LogError("--kit <64 hex> bắt buộc")
        const = {k: integer(v, "--const") for k, v in pairs(args.const, "--const").items()}
        sha = pairs(args.sha, "--sha")
        for k, v in sha.items():
            if not HEX40.fullmatch(v):
                raise LogError(f"--sha {k}: không phải 40 hex")
        patch = pairs(args.patch, "--patch")
        for k, v in patch.items():
            if v != "-" and not HEX64.fullmatch(v):
                raise LogError(f"--patch {k}: không phải 64 hex hay '-'")
        logs = load(args.logs, sha, args.kit, const, patch, not args.no_digest, args.v0_log)
        lines, code = report(args.command, logs, args.a, args.b, args.stage)
        print("\n".join(lines))
        return code
    except LogError as e:
        if args.command == "o4":
            print("O4: CHƯA ĐỦ DỮ LIỆU")
        print(f"log sai: {e}", file=sys.stderr)
        return 2


def report(command, logs, a="A", b="B", stage="b3"):
    """Kết luận của một lệnh trên các log đã kiểm (`load`/`check`) -> (các dòng in ra, mã thoát). LogError: người gọi xử lý."""
    out = []
    if command == "table":
        out += table_lines(logs)
    elif command == "gate":
        result, detail = gate(logs, a, b)
        for q, (va, vb, ma, mb, over) in detail.items():
            ratio = ("–" if mb == 0 else "∞") if ma == 0 else ("0" if mb == 0 else f"{float(mb / ma):.3f}")
            out.append(f"{q}: A {[show(x) for x in va]} trung vị {show(ma)}; B {[show(x) for x in vb]} trung vị {show(mb)}; "
                       f"B/A = {ratio} {'> 0,6' if over else '<= 0,6' if ma else '(A = 0)'}")
        out.append(f"cổng b0: {result}")
    elif command == "verdict":
        result, rows = verdict(logs, a, b)
        for scene, (limit, va, vb) in sorted(rows.items()):
            out.append(f"{scene}: ngưỡng {limit}×; A {[show(x) for x in va]}; B {[show(x) for x in vb]}")
        out.append(f"quy tắc 3.2: {result}")
    elif command == "budget":
        for key, scene, ok, text in budget(logs, stage, a, b):
            out.append(f"{key} {scene}: {'đạt' if ok else 'KHÔNG ĐẠT'} ({text})")
    elif command == "o4":
        result, rows = o4(logs, a, b)
        for scene, (n, bad) in sorted(rows.items()):
            out.append(f"{scene}: {n} khung, lệch {bad}")
        out.append(f"O4: {result}")
        return out, (0 if result == "GIỐNG HỆT" else 1)
    else:
        raise LogError(f"lệnh lạ {command!r}")
    return out, 0


def table_lines(logs):
    """Mỗi ô: trung vị của các trung vị theo tiến trình (mỗi tiến trình: trung vị qua 100 khung); trong ngoặc: nhỏ nhất…lớn
    nhất qua mọi khung của mọi tiến trình khi khác nhau."""
    out = []
    labels = sorted({r.label for g in logs for r in g.runs})
    for g in logs:
        for r in g.runs:
            if r.sizes:
                out.append(f"size_of ({r.label}): " + ", ".join(f"{k} {v}" for k, v in r.sizes.items()))
    out += ["", "| Nhãn | Cảnh | Tiến trình | alloc | realloc | dealloc | byte xin | peak | sống cuối | minflt | minflt huỷ | T | L |",
            "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"]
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
            out.append(f"| {label} | {scene} | {len(runs)} | " + " | ".join(row) + " |")
    return out


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
