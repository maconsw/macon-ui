"""Đọc log thời gian (ABBA) của U-ALLOC và tính kết luận theo quy tắc đăng ký ở `changes/U-ALLOC.md` mục 3.3.

    python measure.py --kit <64 hex> --sha A=<40 hex> --sha B=<40 hex> --patch A=<64 hex>|- --patch B=<64 hex>|- LƯỢT1.log LƯỢT2.log

Đúng hai log, mỗi log một lượt (`run.py timing`, qua `measure.sh`). Log sai hay không nhất quán: in lý do, mã thoát 2, không
kết luận nào. Phần riêng của log thời gian (sau phần đầu chung của `kitlog.py`):

    @config host=.. cpu=.. rustc=.. glibc=.. cmp=main|c5fa91e samples=100 n=10000
    @session id=<32 hex>
    @pass n=<số lượt>
    @calib idle=<số> one=<số> two=<số>       tải_ngoài đo khi máy rảnh, thêm một, thêm hai tiến trình bận một lõi
    @samples tree=<A|B> value=<SAMPLES của bench_list_frames trong bản sao>   (chỉ cmp=main)
    @round n=<k>                             k = 1, 2, ...; vòng lẻ A1 B1 B2 A2, vòng chẵn B1 A1 A2 B2
    @run round=<k> label=<A1|A2|B1|B2> bench=<bench_rebuild|bench_list_frames> load=<loadavg> t=<ns>
      <dòng in ra của cargo test>
    @end round=<k> label=.. bench=.. exit=0 load=<loadavg> ext=<tải_ngoài> sha256=<băm các dòng>
    @stop reason=<clean|deadline|load|rounds> rounds=<số vòng đủ>   (rounds: chạm --rounds của run.py)

Bảng khoá: (lượt, vòng, nhãn, tiến trình = bench, ca, đại lượng p50/p95[/p99]) có đúng một lần; mọi số đọc bằng `Fraction`
từ chuỗi thập phân. Ràng buộc chéo: p50 <= p95 <= p99; bench_rebuild in N=10000 và 100 khung; bench_list_frames in 6004 node
và SAMPLES=100 ở bản sao; đơn vị của `Duration` phải đúng dạng `Debug` (khoảng phần nguyên, số chữ số lẻ, không số 0 cuối);
SHA, cấu hình, băm kit giống nhau giữa hai log và khớp đăng ký; hai log là hai lượt khác nhau (số lượt, id phiên, thời điểm
từng lần chạy, so sau chuẩn hoá); vòng dở chỉ được ở cuối log khi dừng vì hết giờ/tải, và bị bỏ.
"""

import argparse
import math
import re
import sys
from fractions import Fraction

from kitlog import (
    DECIMAL,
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

NOISE = Fraction(3, 100)
LOAD = Fraction(1)
EXT = Fraction(1)
BOUND = Fraction(2, 100)
NEED = 12
# Thước đo tải_ngoài dùng được khi: rảnh < 0,3; một tiến trình bận trong 1 ± 0,3; hai trong 2 ± 0,3 (chi tiết cách chạy, b0).
CALIB = (Fraction(3, 10), Fraction(3, 10))
REBUILD_CASES = [f"{s} {c}" for s in ("Flat", "Keyed") for c in ("paint", "rebuild_same", "rebuild_churn")]
LIST_CASES = ["list unchanged", "list scroll", "list rebuild_labels"]
CMP = {
    # cmp -> (bench mỗi lần chạy, ca có kết luận, ca canh của vòng sạch)
    "main": (
        ["bench_rebuild", "bench_list_frames"],
        REBUILD_CASES + LIST_CASES,
        ["Flat paint", "Flat rebuild_same", "Keyed rebuild_same", "list scroll", "list rebuild_labels"],
    ),
    "c5fa91e": (["bench_rebuild"], ["Flat paint"], ["Flat paint", "Flat rebuild_same", "Keyed rebuild_same"]),
}
CONFIG = ["host", "cpu", "rustc", "glibc", "cmp", "samples", "n"]
ORDER = {1: ["A1", "B1", "B2", "A2"], 0: ["B1", "A1", "A2", "B2"]}  # theo n % 2
LIST_NODES = 6004
REBUILD_HEADER = re.compile(r"bench_rebuild: N=(\d+), (\d+) khung/loại sau (\d+) khung khởi động \(thời gian handle\(RedrawRequested\)\)")
REBUILD_LINE = re.compile(r"(Flat|Keyed)\t(paint|rebuild_same|rebuild_churn)\tp50=(\d+\.\d{3}) ms\tp95=(\d+\.\d{3}) ms")
DURATION = r"(\d+)(?:\.(\d+))?(ns|µs|ms|s)"
LIST_LINE = re.compile(rf"bench (unchanged|scroll|rebuild_labels) \((\d+) nodes, one frame per sample\): p50 {DURATION} p95 {DURATION} p99 {DURATION}")
LIBTEST = re.compile(r"test (rebuild_frame_bench|bench_list_frames) \.\.\. ")
RESULT_OK = re.compile(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; \d+ filtered out; finished in [\d.]+s")
SIGNED_DECIMAL = re.compile(r"-?(0|[1-9][0-9]*)(\.[0-9]+)?")
# Đơn vị -> (số chữ số lẻ tối đa, phần nguyên nhỏ nhất, lớn nhất, hệ số ra ms) theo `impl Debug for Duration`.
UNITS = {"ns": (0, 0, 999, Fraction(1, 10**6)), "µs": (3, 1, 999, Fraction(1, 1000)), "ms": (6, 1, 999, Fraction(1)), "s": (9, 1, None, Fraction(1000))}


def duration(whole, frac, unit, what):
    """Một `Duration` in bằng `{:?}` -> ms (Fraction). Dạng phải đúng như `Debug` in ra, không thì LogError."""
    digits, low, high, scale = UNITS[unit]
    frac = frac or ""
    if len(frac) > digits or frac.endswith("0") or (whole != "0" and whole.startswith("0")):
        raise LogError(f"{what}: {whole}.{frac}{unit} không phải dạng Debug của Duration")
    if int(whole) < low or (high is not None and int(whole) > high):
        raise LogError(f"{what}: {whole}{unit} ngoài khoảng của đơn vị")
    return Fraction(f"{whole}.{frac}" if frac else whole) * scale


def signed_decimal(text, what):
    if not SIGNED_DECIMAL.fullmatch(text) or text.startswith("-0") and Fraction(text) == 0:
        raise LogError(f"{what}: {text!r} không phải số thập phân")
    return Fraction(text)


class Pass:
    def __init__(self, path, kit, config, regs, session, number, calib, rounds, dropped, starts):
        self.path, self.kit, self.config, self.regs, self.session = path, kit, config, regs, session
        self.number, self.calib, self.rounds, self.dropped, self.starts = number, calib, rounds, dropped, starts

    def ext_valid(self):
        idle, one, two = self.calib
        tol_idle, tol = CALIB
        return idle < tol_idle and abs(one - 1) <= tol and abs(two - 2) <= tol


def parse(path, text=None, verify_digest=True):
    """Một log lượt -> Pass. Sai thì LogError."""
    text = read_text(path) if text is None else text
    lines = split_lines(text)
    i, kit, config_text, regs = header(lines, "timing")
    config = fields(config_text, CONFIG, "dòng 3 @config")
    if config["cmp"] not in CMP:
        raise LogError(f"@config: cmp lạ {config['cmp']!r}")
    if config["samples"] != "100" or config["n"] != "10000":
        raise LogError("@config: cần samples=100 n=10000")
    if sorted(regs) != ["A", "B"]:
        raise LogError(f"@reg: cần đúng hai nhãn A, B; có {sorted(regs)}")
    benches = CMP[config["cmp"]][0]

    def take(name, keys):
        nonlocal i
        if i >= len(lines):
            raise LogError(f"log hết trước @{name}")
        out = directive(lines[i], name, keys, i + 1)
        i += 1
        return out

    session = take("session", ["id"])["id"]
    if not re.fullmatch(r"[0-9a-f]{32}", session):
        raise LogError("@session: id không phải 32 hex")
    number = integer(take("pass", ["n"])["n"], "@pass n")
    c = take("calib", ["idle", "one", "two"])
    calib = tuple(signed_decimal(c[k], f"@calib {k}") for k in ("idle", "one", "two"))
    if "bench_list_frames" in benches:
        for tree in ("A", "B"):
            s = take("samples", ["tree", "value"])
            if s["tree"] != tree or s["value"] != "100":
                raise LogError(f"dòng {i}: cần @samples tree={tree} value=100 (SAMPLES của bench_list_frames)")
    rounds, partial, starts = [], None, set()
    while i < len(lines) and lines[i].startswith("@round "):
        n = integer(directive(lines[i], "round", ["n"], i + 1)["n"], f"dòng {i + 1} n")
        if n != len(rounds) + 1:
            raise LogError(f"dòng {i + 1}: vòng {n}, chờ vòng {len(rounds) + 1}")
        i += 1
        round_ = {}
        expected = [(label, bench) for label in ORDER[n % 2] for bench in benches]
        for label, bench in expected:
            if i >= len(lines) or not lines[i].startswith("@run "):
                break
            r = directive(lines[i], "run", ["round", "label", "bench", "load", "t"], i + 1)
            if (integer(r["round"], "round"), r["label"], r["bench"]) != (n, label, bench):
                raise LogError(f"dòng {i + 1}: lần chạy {r['label']} {r['bench']} vòng {r['round']}, chờ {label} {bench} vòng {n} (thứ tự {' '.join(ORDER[n % 2])})")
            t = integer(r["t"], f"dòng {i + 1} t")
            if t in starts:
                raise LogError(f"dòng {i + 1}: thời điểm bắt đầu trùng")
            starts.add(t)
            start = i + 1
            i = start
            while i < len(lines) and not lines[i].startswith("@"):
                i += 1
            if i >= len(lines) or not lines[i].startswith("@end "):
                raise LogError(f"dòng {start}: lần chạy {label} {bench} vòng {n} không có @end")
            e = directive(lines[i], "end", ["round", "label", "bench", "exit", "load", "ext", "sha256"], i + 1)
            if (e["round"], e["label"], e["bench"]) != (r["round"], r["label"], r["bench"]):
                raise LogError(f"dòng {i + 1}: @end không khớp @run")
            if integer(e["exit"], "exit") != 0:
                raise LogError(f"dòng {i + 1}: lần chạy thoát mã {e['exit']}")
            if not HEX64.fullmatch(e["sha256"]):
                raise LogError(f"dòng {i + 1}: sha256 sai dạng")
            body = lines[start:i]
            if verify_digest and digest(body) != e["sha256"]:
                raise LogError(f"dòng {i + 1}: băm các dòng của lần chạy không khớp (log bị sửa hay cắt)")
            run = round_.setdefault(label, {"load": [], "ext": []})
            run["load"] += [decimal(r["load"], "load"), decimal(e["load"], "load")]
            run["ext"].append(signed_decimal(e["ext"], "ext"))
            read_body(run, bench, body, start + 1)
            i += 1
        if len(round_) == 4 and all(len(run["ext"]) == len(benches) for run in round_.values()):
            want = set(REBUILD_CASES) | (set(LIST_CASES) if "bench_list_frames" in benches else set())
            for label, run in round_.items():
                if set(run) - {"load", "ext"} != want:
                    raise LogError(f"vòng {n} {label}: tập ca đo sai: thiếu {sorted(want - set(run))}")
            rounds.append(round_)
        else:
            partial = n
            break
    stop = take("stop", ["reason", "rounds"])
    if stop["reason"] not in ("clean", "deadline", "load", "rounds"):
        raise LogError(f"@stop: lý do lạ {stop['reason']!r}")
    if integer(stop["rounds"], "@stop rounds") != len(rounds):
        raise LogError(f"@stop báo {stop['rounds']} vòng đủ, log có {len(rounds)}")
    if partial is not None and stop["reason"] == "clean":
        raise LogError(f"vòng {partial} dở mà @stop báo dừng vì đủ vòng sạch")
    if i != len(lines):
        raise LogError(f"dòng {i + 1}: còn dòng sau @stop")
    return Pass(path, kit, config, regs, session, number, calib, rounds, partial, starts)


def read_body(run, bench, body, first):
    results = headers = 0
    for k, line in enumerate(body):
        what = f"dòng {first + k}"
        # libtest in `test <tên> ... ` không xuống dòng, nên dòng in đầu tiên của bench dính sau tiền tố này.
        if m := LIBTEST.match(line):
            line = line[m.end():]
        if "test result:" in line:
            if not RESULT_OK.fullmatch(line):
                raise LogError(f"{what}: kết quả test không phải 'ok. 1 passed'")
            results += 1
        elif line.startswith("bench_rebuild:"):
            m = REBUILD_HEADER.fullmatch(line)
            if bench != "bench_rebuild" or not m or (m[1], m[2], m[3]) != ("10000", "100", "10"):
                raise LogError(f"{what}: dòng đầu bench_rebuild sai: {line[:100]!r}")
            headers += 1
        elif "p50" in line or "p95" in line or "p99" in line:
            if bench == "bench_rebuild" and (m := REBUILD_LINE.fullmatch(line)):
                put(run, f"{m[1]} {m[2]}", [Fraction(m[3]), Fraction(m[4])], what)
            elif bench == "bench_list_frames" and (m := LIST_LINE.fullmatch(line)):
                if int(m[2]) != LIST_NODES:
                    raise LogError(f"{what}: {m[2]} node, cần {LIST_NODES}")
                values = [duration(m[3 + 3 * j], m[4 + 3 * j], m[5 + 3 * j], what) for j in range(3)]
                put(run, f"list {m[1]}", values, what)
            else:
                raise LogError(f"{what}: dòng số đo sai dạng hay sai bench: {line[:100]!r}")
    if results != 1:
        raise LogError(f"{bench}: {results} dòng 'test result', cần 1")
    if bench == "bench_rebuild" and headers != 1:
        raise LogError(f"bench_rebuild: {headers} dòng đầu, cần 1")


def put(run, case, values, what):
    if case in run:
        raise LogError(f"{what}: ca {case!r} trùng trong một lần chạy")
    if any(a > b for a, b in zip(values, values[1:])):
        raise LogError(f"{what}: cần p50 <= p95 <= p99")
    if values[0] <= 0:
        raise LogError(f"{what}: p50 phải dương")
    run[case] = values


def load(paths, sha, kit, patch, verify_digest=True):
    if len(paths) != 2:
        raise LogError(f"quy tắc 3.3 cần đúng hai lượt (hai log), có {len(paths)}")
    return check([parse(p, verify_digest=verify_digest) for p in paths], sha, kit, patch)


def check(passes, sha, kit, patch):
    """Kiểm chéo hai lượt của cùng kết luận: kit, cấu hình, bản đăng ký, SHA và patch đăng ký (bắt buộc), hai lượt khác nhau thật."""
    if len(passes) != 2:
        raise LogError(f"quy tắc 3.3 cần đúng hai lượt, có {len(passes)}")
    if kit is None or sha is None or patch is None:
        raise LogError("cần đủ --kit, --sha và --patch đã đăng ký")
    same_across(passes, "băm kit", lambda g: g.kit)
    same_across(passes, "cấu hình", lambda g: tuple(sorted(g.config.items())))
    same_across(passes, "bản đăng ký", lambda g: tuple(sorted(g.regs.items())))
    if passes[0].kit != kit:
        raise LogError("băm kit khác băm đăng ký")
    for label in ("A", "B"):
        if label not in sha:
            raise LogError(f"thiếu SHA đăng ký của {label} (--sha)")
        if passes[0].regs[label][0] != sha[label]:
            raise LogError(f"SHA của {label} trong log khác SHA đăng ký")
        if label not in patch:
            raise LogError(f"thiếu patch đăng ký của {label} (--patch)")
        if passes[0].regs[label][1] != patch[label]:
            raise LogError(f"patch của {label} trong log khác patch đăng ký")
    a, b = passes
    if a.number == b.number:
        raise LogError(f"hai log cùng lượt số {a.number}")
    if a.session == b.session:
        raise LogError("hai log cùng id phiên (cùng lượt đưa hai lần)")
    if a.starts & b.starts:
        raise LogError("hai log có lần chạy trùng thời điểm bắt đầu (cùng lượt đưa hai lần)")
    return passes


def mean2(run1, run2, case):
    return (run1[case][0] + run2[case][0]) / 2


def clean(p, round_):
    watch = CMP[p.config["cmp"]][2]
    runs = round_.values()
    if any(x >= LOAD for run in runs for x in run["load"]):
        return False
    if p.ext_valid() and any(x >= EXT for run in runs for x in run["ext"]):
        return False
    for case in watch:
        for v in "AB":
            x, y = round_[v + "1"][case][0], round_[v + "2"][case][0]
            if max(x, y) / min(x, y) - 1 > NOISE:
                return False
    return True


def interval(values):
    """Khoảng >= 95 % của trung vị (thống kê thứ tự): (thấp, cao) hay None khi vô hạn."""
    v, n = sorted(values), len(values)
    tail, k = Fraction(0), 0
    while k < n // 2 and tail + Fraction(math.comb(n, k), 2**n) <= Fraction(25, 1000):
        tail += Fraction(math.comb(n, k), 2**n)
        k += 1
    return (v[k - 1], v[n - k]) if k else None


def median(values):
    s, n = sorted(values), len(values)
    return s[n // 2] if n % 2 else (s[n // 2 - 1] + s[n // 2]) / 2


def summary(p, case):
    """Một ca trong một lượt: số vòng sạch, trung vị, khoảng, đủ phân giải, chênh cùng bản lớn nhất."""
    rounds = [r for r in p.rounds if clean(p, r)]
    change = [(r["B1"][case][0] + r["B2"][case][0]) / (r["A1"][case][0] + r["A2"][case][0]) - 1 for r in rounds]
    if not change:
        return {"clean": 0, "mid": None, "ci": None, "enough": False, "same": None}
    mid, ci = median(change), interval(change)
    enough = len(rounds) >= NEED and ci is not None and mid - ci[0] <= BOUND and ci[1] - mid <= BOUND
    same = max(max(abs(r[v + "1"][case][0] / r[v + "2"][case][0] - 1) for v in "AB") for r in rounds)
    return {"clean": len(rounds), "mid": mid, "ci": ci, "enough": enough, "same": same}


def verdict(s1, s2):
    if s1["enough"] and s2["enough"] and s1["mid"] > BOUND and s2["mid"] > BOUND:
        return "KHÔNG ĐẠT"
    if s1["clean"] >= NEED and s2["clean"] >= NEED and all(s["mid"] > BOUND and s["mid"] > s["same"] for s in (s1, s2)):
        return "KHÔNG ĐẠT"
    if s1["enough"] and s2["enough"] and s1["mid"] <= BOUND and s2["mid"] <= BOUND:
        return "ĐẠT"
    return "CHƯA ĐỦ DỮ LIỆU"


RANK = {"KHÔNG ĐẠT": 0, "CHƯA ĐỦ DỮ LIỆU": 1, "ĐẠT": 2}


def conclude(passes):
    """{ca: (kết luận, tóm tắt lượt 1, tóm tắt lượt 2, cải thiện đã chứng minh)} và kết luận chung (xấu nhất)."""
    out = {}
    for case in CMP[passes[0].config["cmp"]][1]:
        s1, s2 = summary(passes[0], case), summary(passes[1], case)
        proven = s1["enough"] and s2["enough"] and s1["ci"][1] < 0 and s2["ci"][1] < 0
        out[case] = (verdict(s1, s2), s1, s2, proven)
    overall = min((v[0] for v in out.values()), key=RANK.get)
    return out, overall


def pct(x):
    return "–" if x is None else f"{float(100 * x):+.2f}"


def main(argv):
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    ap = argparse.ArgumentParser(prog="measure.py")
    ap.add_argument("logs", nargs="+")
    ap.add_argument("--sha", action="append", default=[])
    ap.add_argument("--patch", action="append", default=[])
    ap.add_argument("--kit")
    args = ap.parse_args(argv)
    try:
        if args.kit is None or not HEX64.fullmatch(args.kit):
            raise LogError("--kit <64 hex> bắt buộc")
        sha, patch = {}, {}
        for item in args.sha:
            k, _, v = item.partition("=")
            if k not in ("A", "B") or not HEX40.fullmatch(v) or k in sha:
                raise LogError(f"--sha {item!r}: cần A=<40 hex> hay B=<40 hex>, mỗi nhãn một lần")
            sha[k] = v
        for item in args.patch:
            k, _, v = item.partition("=")
            if k not in ("A", "B") or not (v == "-" or HEX64.fullmatch(v)) or k in patch:
                raise LogError(f"--patch {item!r}: cần A=<64 hex>|- hay B=<64 hex>|-, mỗi nhãn một lần")
            patch[k] = v
        passes = load(args.logs, sha, args.kit, patch)
    except LogError as e:
        print(f"log sai: {e}", file=sys.stderr)
        return 2
    for p in passes:
        note = f", bỏ vòng dở {p.dropped}" if p.dropped else ""
        print(f"lượt {p.number} ({p.path}): {len(p.rounds)} vòng, sạch {sum(clean(p, r) for r in p.rounds)}{note}; tải_ngoài {'dùng' if p.ext_valid() else 'KHÔNG dùng (thước đo không đạt)'}")
    out, overall = conclude(passes)
    print("\n| Ca | Lượt 1: vòng sạch, B so A (%), khoảng | Lượt 2 | Chênh cùng bản lớn nhất (%) | Kết luận |\n|---|---|---|---|---|")
    for case, (v, s1, s2, proven) in out.items():
        cells = [f"{s['clean']}, {pct(s['mid'])}, {'∞' if s['ci'] is None else pct(s['ci'][0]) + ' … ' + pct(s['ci'][1])}" for s in (s1, s2)]
        print(f"| {case} | {cells[0]} | {cells[1]} | {pct(s1['same'])} / {pct(s2['same'])} | {v}{' (cải thiện chứng minh)' if proven else ''} |")
    print(f"\nkết luận chung: {overall}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
