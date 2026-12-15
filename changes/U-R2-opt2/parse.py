"""Bảng của "Lượt đo cuối (opt2)" (changes/U-R2.md) từ dữ liệu thô từng lần chạy.

    python parse.py tables runs.csv > tables.md
    python parse.py csv 1 a.log b.log 2 c.log d.log 3 e.log > runs.csv

`csv` rút dữ liệu thô từ log của bộ chạy (số lượt, rồi các phần của lượt đó theo thứ tự). Mỗi dòng của `runs.csv` là một
tiến trình `rebuild_frame_bench`: A = mã của 8367f78 (lượt 1, 2) hay bản mã cuối 5c7b991 (lượt 3), B = origin/main 7b10219;
tải 1 phút trước và sau; p50/p95/p99 (ms) của từng tình huống.

Quy tắc đăng ký trước ("Cách đo opt2"): vòng = A1 B1 B2 A2. NHIỄM TẢI: một mẫu tải 1 phút >= 1,0. NHIỄM CHẾ ĐỘ: p50 của
hai lần chạy cùng bản chênh > 3 % (max / min - 1) ở Flat hoặc Keyed rebuild_same. SẠCH: không nhiễm gì. Giá trị của vòng:
A = trung bình A1, A2; B = trung bình B1, B2; chênh = A / B - 1.

Dữ liệu sai cấu trúc là LỖI kèm vị trí (tệp:dòng, vòng), không bảng nào được in: nhãn trùng, thiếu hay sai thứ tự
A1 B1 B2 A2; dòng đóng ("-- sau B1") khác nhãn đang mở; số vòng không liên tiếp; thiếu hay trùng số đo; log dừng trước
dòng "== hết đo". Test: python -m unittest discover -s changes/U-R2-opt2 -p "test_*.py" (từ gốc repo).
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


class DataError(Exception):
    """Dữ liệu sai cấu trúc; thông báo mở đầu bằng vị trí."""


def check_label(at, done, label):
    """`label` phải là lần chạy kế tiếp của vòng đã có các lần chạy `done` (theo thứ tự)."""
    if label not in RUNS:
        raise DataError(f"{at}: nhãn lạ {label}")
    if label in done:
        raise DataError(f"{at}: nhãn trùng {label} (vòng đã có {' '.join(done)})")
    want = RUNS[len(done)]
    if label != want:
        raise DataError(f"{at}: sai thứ tự hoặc thiếu lần chạy: gặp {label}, cần {want}")


def rows_of_log(luot, phan, path):
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    # `done`: nhãn các lần chạy đã mở của vòng `vong`; `row`: lần chạy đang mở (None: không có); `ended`: đã gặp "hết đo".
    rows, vong, done, row, ended = [], None, [], None, False
    for n, line in enumerate(lines, 1):
        at = f"{path}:{n} (vòng {vong})"
        if m := re.match(r"== (?:vòng (\d+)|hết đo: .* / (\d+) vòng)", line):
            if row is not None:
                raise DataError(f"{at}: lần chạy {row['chay']} chưa đóng")
            if vong is not None and len(done) < len(RUNS):
                raise DataError(f"{at}: thiếu lần chạy {RUNS[len(done)]}")
            count = 0 if vong is None else vong + 1
            if ended or int(m.group(1) or m.group(2)) != count:
                raise DataError(f"{at}: {line!r}: số vòng không khớp, đã đọc {count} vòng")
            if m.group(1):
                vong, done = count, []
            else:
                ended = True
        elif m := re.match(r"-- (sau )?(\S+) bench_rebuild load=(\d+\.\d+) ", line):
            label = m.group(2)
            if not m.group(1):
                if row is not None:
                    raise DataError(f"{at}: mở {label} khi {row['chay']} chưa đóng")
                if vong is None or ended:
                    raise DataError(f"{at}: lần chạy {label} nằm ngoài vòng")
                check_label(at, done, label)
                done.append(label)
                row = {"luot": luot, "phan": phan, "vong": vong, "chay": label, "tai_truoc": m.group(3)}
                continue
            if row is None or row["chay"] != label:
                opened = "không lần chạy nào" if row is None else row["chay"]
                raise DataError(f"{at}: đóng {label} nhưng đang mở {opened}")
            row["tai_sau"] = m.group(3)
            if missing := [h for h in HEAD if h not in row]:
                raise DataError(f"{at}: {label} thiếu số đo {', '.join(missing)}")
            rows.append(row)
            row = None
        elif m := re.match(r"(Flat|Keyed)\t(\w+)\tp50=([\d.]+) ms\tp95=([\d.]+) ms\tp99=([\d.]+) ms", line):
            case = f"{m.group(1)} {m.group(2)}"
            if row is None or case not in CASES or f"{case} p50" in row:
                raise DataError(f"{at}: số đo {case} lạ, trùng hoặc nằm ngoài lần chạy")
            for q, v in zip(QUANTILES, m.group(3, 4, 5)):
                row[f"{case} {q}"] = v
    if not ended:
        raise DataError(f"{path}:{len(lines)} (vòng {vong}): log dừng trước dòng hết đo")
    return rows


def write_csv(args):
    rows = []
    luot = phan = 0
    for arg in args:
        if arg.isdigit():
            luot, phan = int(arg), 0
        else:
            rows += rows_of_log(luot, phan, arg)
            phan += 1
    out = csv.DictWriter(sys.stdout, HEAD, lineterminator="\n")
    out.writeheader()
    out.writerows(rows)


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
    rounds, key, runs = [], None, {}
    with open(path, encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        if reader.fieldnames != HEAD:
            raise DataError(f"{path}:1: dòng đầu khác các cột đã định")
        for row in reader:
            now = tuple(int(row[k]) for k in ("luot", "phan", "vong"))
            at = f"{path}:{reader.line_num} (lượt {now[0]}, phần {now[1]}, vòng {now[2]})"
            if None in row or not all(row.values()):
                raise DataError(f"{at}: thừa hoặc thiếu giá trị")
            if not runs:
                # Vòng kế của cùng phần, hoặc vòng 0 của phần kế hay của lượt kế.
                luot, phan, vong = key or (0, 0, 0)
                later = [(luot + 1, 0, 0)] + ([(luot, phan, vong + 1), (luot, phan + 1, 0)] if key else [])
                if now not in later:
                    raise DataError(f"{at}: vòng không liên tiếp (vòng trước: {key})")
                key = now
            elif now != key:
                raise DataError(f"{at}: vòng trước {key} thiếu lần chạy {RUNS[len(runs)]}")
            check_label(at, list(runs), row["chay"])
            runs[row["chay"]] = row
            if len(runs) == len(RUNS):
                rounds.append(Round(key[0], runs))
                runs = {}
    if runs:
        raise DataError(f"{path}:{reader.line_num}: vòng cuối {key} thiếu lần chạy {RUNS[len(runs)]}")
    return rounds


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


def print_set(rounds, lots):
    """Số vòng nhiễm và bảng sáu tình huống của các lượt `lots` (và gộp, nếu có hơn một lượt)."""
    print("| Lượt | Vòng | Nhiễm tải | Nhiễm chế độ | Sạch |")
    print("|---|---:|---:|---:|---:|")
    for luot in lots:
        own = [r for r in rounds if r.luot == luot]
        clean = sum(not (r.load or r.mode) for r in own)
        print(f"| {luot} | {len(own)} | {sum(r.load for r in own)} | {sum(r.mode for r in own)} | {clean} |")
    choices = [
        ("sạch", lambda r: not (r.load or r.mode)),
        ("chỉ bỏ nhiễm tải", lambda r: not r.load),
        ("mọi vòng", lambda r: True),
    ]
    groups = [(str(luot), {luot}) for luot in lots]
    if len(lots) > 1:
        groups.append(("+".join(map(str, lots)), set(lots)))
    for case in CASES:
        kind, name = case.split(" ")
        print(f"\n## {kind} `{name}`\n")
        print(
            "| Lượt | Vòng được tính | Số vòng | Tình huống | A p50 / p95 / p99 (ms) | B p50 / p95 / p99 (ms) | "
            "A so B, p50 / p95 / p99 | vòng > +10 % (p50 / p95 / p99) | dải p50 |"
        )
        print("|---|---|---:|---|---:|---:|---:|---:|---:|")
        for label, group in groups:
            for choice, keep in choices:
                print(line(label, choice, case, [r for r in rounds if r.luot in group and keep(r)]))


def print_tables(path):
    rounds = read_rounds(path)
    print("# U-R2, lượt đo cuối (opt2): đủ bảng")
    print()
    print("Sinh bằng `python parse.py tables runs.csv`; không sửa tay. A = mã của `8367f78`, B = `origin/main` `7b10219`.")
    print('A, B: trung vị qua vòng của giá trị vòng; "A so B": trung vị của chênh theo vòng. Quy tắc lọc: "Cách đo opt2" ở')
    print("`changes/U-R2.md`.")
    print()
    print_set(rounds, (1, 2))
    if any(r.luot == 3 for r in rounds):
        print()
        print("# U-R2, bản mã cuối (lượt 3): đủ bảng")
        print()
        print("A = mã của `5c7b991` (bản mã cuối của nhánh), B = `origin/main` `7b10219`. Cùng cách tính và quy tắc lọc; số vòng")
        print('đăng ký ở "Đo bản mã cuối". Không gộp với lượt 1, 2: khác mã A.')
        print()
        print_set(rounds, (3,))


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stderr.reconfigure(encoding="utf-8")
    try:
        if len(sys.argv) >= 3 and sys.argv[1] == "csv":
            write_csv(sys.argv[2:])
        elif len(sys.argv) == 3 and sys.argv[1] == "tables":
            print_tables(sys.argv[2])
        else:
            sys.exit(__doc__)
    except DataError as e:
        sys.exit(f"LỖI: {e}")


if __name__ == "__main__":
    main()
