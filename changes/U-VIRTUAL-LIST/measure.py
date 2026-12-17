"""Đọc log của measure.sh, in các bảng và kết luận theo quy tắc đăng ký ở changes/U-VIRTUAL-LIST.md.

    python measure.py do.log
"""

import math
import re
import sys
from statistics import median

UNITS = {"ns": 1e-6, "µs": 1e-3, "ms": 1.0, "s": 1e3}
BUDGET = {"down n=10000 view=280": 4.0, "down n=10000 view=800": 4.0, "first_frame n=10000 view=280": 5.0, "first_frame n=10000 view=800": 5.0}
WATCH = {"ngân-sách": ["down n=10000 view=280"], "ListView": ["Flat rebuild_same", "Keyed rebuild_same", "list scroll", "list rebuild_labels"]}
NEED = {"ngân-sách": 8, "ListView": 12}


def read(path):
    """{phần: [vòng]}; vòng = {nhãn: {"load": [trước, sau], tình huống: (p50, p95, p99 ms)}}. Vòng dở bị bỏ và được báo."""
    parts, run = {}, None
    for line in open(path, encoding="utf-8", errors="replace"):
        if m := re.match(r"== (\S+) vòng (\d+)", line):
            rounds = parts.setdefault(m[1], [])
            assert len(rounds) == int(m[2]), line
            rounds.append({})
        elif m := re.match(r"-- (sau )?(\w+) load=([\d.]+)", line):
            if m[1]:
                run["load"].append(float(m[3]))
                run = None
            else:
                assert run is None and m[2] not in rounds[-1], line
                run = rounds[-1][m[2]] = {"load": [float(m[3])]}
        elif run is None:
            continue
        elif m := re.search(r"bench (.+?)(?: \(\d+ nodes, one frame per sample\))?: p50 ([\d.]+)(\D+) p95 ([\d.]+)(\D+) p99 ([\d.]+)([^\s\d;]+)", line):
            name = m[1] if " n=" in m[1] else f"list {m[1]}"
            run[name] = tuple(float(m[i]) * UNITS[m[i + 1].strip()] for i in (2, 4, 6))
        elif m := re.search(r"(Flat|Keyed)\t(\w+)\tp50=([\d.]+) ms\tp95=([\d.]+) ms", line):
            run[f"{m[1]} {m[2]}"] = (float(m[3]), float(m[4]))
    for name, rounds in parts.items():
        labels = {"ngân-sách": 2, "ListView": 4}[name]
        if rounds and (len(rounds[-1]) < labels or any(len(r["load"]) < 2 for r in rounds[-1].values())):
            print(f"({name}: bỏ vòng dở {len(rounds) - 1})")
            rounds.pop()
    return parts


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


def main(path):
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    for part, rounds in read(path).items():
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


if __name__ == "__main__":
    main(sys.argv[1])
