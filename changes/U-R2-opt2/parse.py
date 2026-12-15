"""Bảng của "Lượt đo cuối (opt2)" (changes/U-R2.md) từ dữ liệu thô từng lần chạy.

    python parse.py tables runs.csv > tables.md
    python parse.py csv 1 a.log b.log 2 c.log d.log > runs.csv

`csv` rút dữ liệu thô từ log của bộ chạy (số lượt, rồi các phần của lượt đó theo thứ tự). Mỗi dòng của `runs.csv` là một
tiến trình `rebuild_frame_bench`: A = mã của 8367f78, B = origin/main 7b10219; tải 1 phút trước và sau; p50/p95/p99 (ms)
của từng tình huống.

Quy tắc đăng ký trước ("Cách đo opt2"): vòng = A1 B1 B2 A2. NHIỄM TẢI: một mẫu tải 1 phút >= 1,0. NHIỄM CHẾ ĐỘ: p50 của
hai lần chạy cùng bản chênh > 3 % (max / min - 1) ở Flat hoặc Keyed rebuild_same. SẠCH: không nhiễm gì. Giá trị của vòng:
A = trung bình A1, A2; B = trung bình B1, B2; chênh = A / B - 1.
"""

import csv
import re
import statistics
import sys

RUNS = ["A1", "B1", "B2", "A2"]
BUDGET = ["Flat rebuild_same", "Keyed rebuild_same"]
CASES = BUDGET + ["Flat rebuild_churn", "Keyed rebuild_churn", "Flat paint", "Keyed paint"]
QUANTILES = ["p50", "p95", "p99"]
HEAD = ["luot", "phan", "vong", "chay", "tai_truoc", "tai_sau"] + [f"{c} {q}" for c in CASES for q in QUANTILES]


def rows_of_log(luot, phan, path):
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    rows, vong, row = [], None, None
    for line in lines:
        if m := re.match(r"== vòng (\d+)", line):
            vong = int(m.group(1))
        elif m := re.match(r"-- (sau )?(A1|A2|B1|B2) bench_rebuild load=(\d+\.\d+) ", line):
            if m.group(1):
                row["tai_sau"] = m.group(3)
            else:
                row = {"luot": luot, "phan": phan, "vong": vong, "chay": m.group(2), "tai_truoc": m.group(3)}
                rows.append(row)
        elif m := re.match(r"(Flat|Keyed)\t(\w+)\tp50=([\d.]+) ms\tp95=([\d.]+) ms\tp99=([\d.]+) ms", line):
            for q, v in zip(QUANTILES, m.group(3, 4, 5)):
                row[f"{m.group(1)} {m.group(2)} {q}"] = v
    return rows


def write_csv(args):
    out = csv.DictWriter(sys.stdout, HEAD, lineterminator="\n")
    out.writeheader()
    luot = phan = 0
    for arg in args:
        if arg.isdigit():
            luot, phan = int(arg), 0
        else:
            out.writerows(rows_of_log(luot, phan, arg))
            phan += 1


def spread(a, b):
    return max(a, b) / min(a, b) - 1


class Round:
    """Một vòng đủ bốn lần chạy."""

    def __init__(self, luot, runs):
        self.luot = luot
        self.runs = runs
        self.load = max(float(r[k]) for r in runs.values() for k in ("tai_truoc", "tai_sau")) >= 1.0
        self.mode = any(
            spread(self.ms(v + "1", c, "p50"), self.ms(v + "2", c, "p50")) > 0.03 for c in BUDGET for v in "AB"
        )

    def ms(self, run, case, q):
        return float(self.runs[run][f"{case} {q}"])

    def value(self, version, case, q):
        return (self.ms(version + "1", case, q) + self.ms(version + "2", case, q)) / 2

    def change(self, case, q):
        return (self.value("A", case, q) / self.value("B", case, q) - 1) * 100


def read_rounds(path):
    groups = {}
    with open(path, encoding="utf-8", newline="") as f:
        for row in csv.DictReader(f):
            groups.setdefault((int(row["luot"]), int(row["phan"]), int(row["vong"])), {})[row["chay"]] = row
    for key, runs in groups.items():
        assert sorted(runs) == sorted(RUNS), f"vòng {key} thiếu lần chạy"
    return [Round(key[0], runs) for key, runs in sorted(groups.items())]


def vn(text):
    return text.replace(".", ",").replace("-", "−")


def line(luot, choice, case, rounds):
    med = lambda v, q: statistics.median(r.value(v, case, q) for r in rounds)
    change = {q: [r.change(case, q) for r in rounds] for q in QUANTILES}
    ms = lambda v: " / ".join(f"{med(v, q):.3f}" for q in QUANTILES)
    diff = " / ".join(f"{statistics.median(change[q]):+.1f}" for q in QUANTILES)
    over = " / ".join(str(sum(x > 10 for x in change[q])) for q in QUANTILES)
    span = f"{min(change['p50']):+.1f} … {max(change['p50']):+.1f}"
    kind, name = case.split(" ")
    cells = [luot, choice, str(len(rounds)), f"{kind} `{name}`"]
    return "| " + " | ".join(cells + [vn(ms("A")), vn(ms("B")), vn(diff) + " %", over, vn(span) + " %"]) + " |"


def print_tables(path):
    rounds = read_rounds(path)
    print("# U-R2, lượt đo cuối (opt2): đủ bảng")
    print()
    print("Sinh bằng `python parse.py tables runs.csv`; không sửa tay. A = mã của `8367f78`, B = `origin/main` `7b10219`.")
    print('A, B: trung vị qua vòng của giá trị vòng; "A so B": trung vị của chênh theo vòng. Quy tắc lọc: "Cách đo opt2" ở')
    print("`changes/U-R2.md`.")
    print()
    print("| Lượt | Vòng | Nhiễm tải | Nhiễm chế độ | Sạch |")
    print("|---|---:|---:|---:|---:|")
    for luot in (1, 2):
        own = [r for r in rounds if r.luot == luot]
        clean = sum(not (r.load or r.mode) for r in own)
        print(f"| {luot} | {len(own)} | {sum(r.load for r in own)} | {sum(r.mode for r in own)} | {clean} |")
    choices = [
        ("sạch", lambda r: not (r.load or r.mode)),
        ("chỉ bỏ nhiễm tải", lambda r: not r.load),
        ("mọi vòng", lambda r: True),
    ]
    for case in CASES:
        kind, name = case.split(" ")
        print(f"\n## {kind} `{name}`\n")
        print(
            "| Lượt | Vòng được tính | Số vòng | Tình huống | A p50 / p95 / p99 (ms) | B p50 / p95 / p99 (ms) | "
            "A so B, p50 / p95 / p99 | vòng > +10 % (p50 / p95 / p99) | dải p50 |"
        )
        print("|---|---|---:|---|---:|---:|---:|---:|---:|")
        for label, lots in (("1", {1}), ("2", {2}), ("1+2", {1, 2})):
            for choice, keep in choices:
                print(line(label, choice, case, [r for r in rounds if r.luot in lots and keep(r)]))


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    if len(sys.argv) >= 3 and sys.argv[1] == "csv":
        write_csv(sys.argv[2:])
    elif len(sys.argv) == 3 and sys.argv[1] == "tables":
        print_tables(sys.argv[2])
    else:
        sys.exit(__doc__)


main()
