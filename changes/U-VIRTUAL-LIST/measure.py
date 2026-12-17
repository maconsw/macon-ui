"""Đọc log của measure.sh, in các bảng và kết luận theo quy tắc đăng ký ở changes/U-VIRTUAL-LIST.md.

    python measure.py do.log [do2.log ...]   # nhiều log (nhiều lần chạy measure.sh): vòng của các log nối tiếp nhau
    python test_measure.py                   # tự kiểm phần đọc log bằng log giả

Log bị kiểm trước khi tính, từng vòng: lần chạy mở (`-- <nhãn> load=`) và đóng (`-- sau <nhãn> load=`) đúng nhãn, theo đúng
thứ tự của phần (B1 B2, hay A1 B1 B2 A2), không ca đo trùng trong một lần chạy, mỗi lần chạy có cùng tập ca đo và đủ các ca
bắt buộc (REQUIRED), không số đo nào nằm ngoài một lần chạy. Sai thì dừng, báo tệp, dòng, phần và vòng. Chỉ vòng cuối của
mỗi log được phép dở (lần chạy dừng vì hết giờ, chờ tải hay lỗi): nó bị bỏ và được báo.
"""

import math
import re
import sys
from statistics import median

UNITS = {"ns": 1e-6, "µs": 1e-3, "ms": 1.0, "s": 1e3}
BUDGET = {"down n=10000 view=280": 4.0, "down n=10000 view=800": 4.0, "first_frame n=10000 view=280": 5.0, "first_frame n=10000 view=800": 5.0}
WATCH = {"ngân-sách": ["down n=10000 view=280"], "ListView": ["Flat rebuild_same", "Keyed rebuild_same", "list scroll", "list rebuild_labels"]}
# Ca mà mỗi lần chạy phải có, theo quy tắc: phần 1 là các ca có ngưỡng, phần 2 là mọi ca của bảng kết luận.
REQUIRED = {"ngân-sách": set(BUDGET), "ListView": {f"{kind} {case}" for kind in ("Flat", "Keyed") for case in ("paint", "rebuild_same", "rebuild_churn")} | {"list unchanged", "list scroll", "list rebuild_labels"}}
NEED = {"ngân-sách": 8, "ListView": 12}
ORDER = {"ngân-sách": ["B1", "B2"], "ListView": ["A1", "B1", "B2", "A2"]}


class LogError(Exception):
    """Log sai dạng: không tính bảng nào từ nó."""


def read(*paths):
    """{phần: [vòng]}; vòng = {nhãn: {"load": [trước, sau], tình huống: (p50, p95, p99 ms)}}. Vòng dở cuối log bị bỏ và được báo."""
    parts, cases = {}, {}
    for path in paths:
        read_one(path, parts, cases)
    return parts


def read_one(path, parts, cases):
    seen = {}  # phần -> số vòng của log này
    part = round_ = run = label = None
    where = ""

    def fail(msg):
        raise LogError(f"{path}:{lineno}: {where}{msg}")

    def close_round(final):
        """Kiểm vòng đang mở khi gặp vòng mới (final=False) hay hết log (final=True)."""
        if round_ is None:
            return
        if run is None and list(round_) == ORDER[part]:
            parts[part].append(round_)
        elif final:
            print(f"({path}: {part}: bỏ vòng dở {seen[part] - 1})")
        else:
            fail(f"vòng chưa đủ {' '.join(ORDER[part])} (có {' '.join(round_)}{', lần chạy ' + label + ' chưa đóng' if run is not None else ''}) mà vòng mới đã mở")

    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.readlines()
    lineno = 0
    for lineno, line in enumerate(lines, 1):
        if m := re.match(r"== (\S+) vòng (\d+)", line):
            close_round(False)
            part, n = m[1], int(m[2])
            if part not in ORDER:
                fail(f"phần lạ {part!r}")
            if n != seen.get(part, 0):
                fail(f"{part}: vòng {n}, chờ vòng {seen.get(part, 0)}")
            seen[part] = n + 1
            parts.setdefault(part, [])
            round_, run, label, where = {}, None, None, f"{part} vòng {n}: "
        elif m := re.match(r"-- (sau )?(\w+) load=([\d.]+)", line):
            if round_ is None:
                fail(f"lần chạy {m[2]} ngoài mọi vòng")
            if m[1]:
                if run is None or m[2] != label:
                    fail(f"đóng {m[2]} mà lần chạy đang mở là {label or 'không có'}")
                if set(run) - {"load"} != cases.setdefault(part, set(run) - {"load"}):
                    want, got = cases[part], set(run) - {"load"}
                    fail(f"{label}: tập ca đo khác lần chạy đầu: thiếu {sorted(want - got)}, thừa {sorted(got - want)}")
                if missing := REQUIRED[part] - set(run):
                    fail(f"{label}: thiếu ca bắt buộc {sorted(missing)}")
                run["load"].append(float(m[3]))
                run = label = None
            else:
                if run is not None:
                    fail(f"mở {m[2]} khi {label} chưa đóng")
                expected = ORDER[part][len(round_)] if len(round_) < len(ORDER[part]) else None
                if m[2] != expected:
                    fail(f"mở {m[2]}, chờ {expected or 'vòng mới'} (thứ tự {' '.join(ORDER[part])})")
                label = m[2]
                run = round_[label] = {"load": [float(m[3])]}
        elif m := re.search(r"bench (.+?)(?: \(\d+ nodes, one frame per sample\))?: p50 ([\d.]+)(\D+) p95 ([\d.]+)(\D+) p99 ([\d.]+)([^\s\d;]+)", line):
            name = m[1] if " n=" in m[1] else f"list {m[1]}"
            put(run, name, tuple(float(m[i]) * UNITS[m[i + 1].strip()] for i in (2, 4, 6)), fail)
        elif m := re.search(r"(Flat|Keyed)\t(\w+)\tp50=([\d.]+) ms\tp95=([\d.]+) ms", line):
            put(run, f"{m[1]} {m[2]}", (float(m[3]), float(m[4])), fail)
    close_round(True)


def put(run, name, value, fail):
    if run is None:
        fail(f"số đo {name!r} ngoài mọi lần chạy")
    if name in run:
        fail(f"ca đo {name!r} trùng trong một lần chạy")
    run[name] = value


def pairs(round_):
    return [v for v in "AB" if v + "1" in round_]


def state(part, round_):
    if max(x for run in round_.values() for x in run["load"]) >= 1.0:
        return "nhiễm tải"
    for case in WATCH[part]:
        for v in pairs(round_):
            a, b = round_[v + "1"][case][0], round_[v + "2"][case][0]
            if max(a, b) / min(a, b) - 1 > 0.03:
                return "nhiễm chế độ"
    return "sạch"


def value(round_, version, case, q=0):
    return (round_[version + "1"][case][q] + round_[version + "2"][case][q]) / 2


def interval(values):
    """Khoảng ≥ 95 % của trung vị (thống kê thứ tự)."""
    v, n, tail, k = sorted(values), len(values), 0.0, 0
    while k < n // 2 and tail + math.comb(n, k) / 2**n <= 0.025:
        tail += math.comb(n, k) / 2**n
        k += 1
    return (v[k - 1], v[n - k]) if k else (-math.inf, math.inf)


def noise(rounds, case):
    return 100 * median(abs(r[v + "2"][case][0] / r[v + "1"][case][0] - 1) for r in rounds for v in pairs(r))


def main(paths):
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    try:
        parts = read(*paths)
    except LogError as e:
        print(f"log sai: {e}", file=sys.stderr)
        return 2
    for part, rounds in parts.items():
        if not rounds:
            print(f"\n## {part}: 0 vòng, sạch 0 (cần {NEED[part]}): chưa đủ dữ liệu\n")
            continue
        states = [state(part, r) for r in rounds]
        clean = [r for r, s in zip(rounds, states) if s == "sạch"]
        loads = [x for r in rounds for run in r.values() for x in run["load"]]
        print(f"\n## {part}: {len(rounds)} vòng, sạch {len(clean)} (cần {NEED[part]}), " + ", ".join(f"{s} {states.count(s)}" for s in ("nhiễm tải", "nhiễm chế độ")) + f"; tải {min(loads)}–{max(loads)}\n")
        if not clean:
            continue
        cases = [c for c in clean[0]["B1"] if c != "load"]
        enough = len(clean) >= NEED[part]
        if part == "ngân-sách":
            print("| Tình huống | p50 (ms) | p50 nhỏ nhất … lớn nhất | p95 | p99 | Cùng bản (%) | Ngưỡng | Kết luận |\n|---|---:|---:|---:|---:|---:|---:|---|")
            for case in cases:
                p50 = [value(r, "B", case) for r in clean]
                limit = BUDGET.get(case)
                verdict = "" if limit is None else "chưa đủ dữ liệu" if not enough else "đạt" if max(p50) <= limit else "không đạt" if median(p50) > limit else "chưa đủ dữ liệu"
                print(f"| {case} | {median(p50):.3f} | {min(p50):.3f} … {max(p50):.3f} | {median(value(r, 'B', case, 1) for r in clean):.3f} | {median(value(r, 'B', case, 2) for r in clean):.3f} | {noise(clean, case):.2f} | {'' if limit is None else f'{limit:.0f}'} | {verdict} |")
        else:
            print("| Tình huống | A p50 (ms) | B p50 (ms) | B so A (%) | Khoảng ≥ 95 % | Cùng bản (%) | Mọi vòng (%) | Kết luận |\n|---|---:|---:|---:|---:|---:|---:|---|")
            for case in cases:
                change = [100 * (value(r, "B", case) / value(r, "A", case) - 1) for r in clean]
                low, high = interval(change)
                mid = median(change)
                verdict = "chưa đủ dữ liệu" if not enough or mid - low > 2 or high - mid > 2 else "đạt" if mid <= 2 else "không đạt"
                every = median(100 * (value(r, "B", case) / value(r, "A", case) - 1) for r in rounds)
                print(f"| {case} | {median(value(r, 'A', case) for r in clean):.3f} | {median(value(r, 'B', case) for r in clean):.3f} | {mid:+.2f} | {low:+.2f} … {high:+.2f} | {noise(clean, case):.2f} | {every:+.2f} | {verdict} |")


    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
