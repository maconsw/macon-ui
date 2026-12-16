"""Bảng đối chứng hiệu năng của U-ARCH-HARDEN PR 1 (changes/U-ARCH-HARDEN-pr1.md) từ dữ liệu thô từng lần chạy.

    python parse.py csv 1 a.log b.log 2 c.log d.log > runs.csv     # số lượt, rồi log các phần của lượt đó theo thứ tự
    python parse.py tables runs.csv > tables.md
    python parse.py count runs.csv                                 # số vòng sạch của từng bench ở từng lượt

Bản dùng lại của changes/U-R2-opt2/parse.py: cùng vòng A1 B1 B2 A2, cùng quy tắc nhiễm, cùng kiểm lỗi dữ liệu (nhãn trùng,
thiếu, sai thứ tự; dòng đóng khác nhãn đang mở; số vòng không liên tiếp; thiếu hay trùng số đo; log cụt: LỖI kèm vị trí,
không in bảng nào). Khác: mỗi lần chạy gồm ba bench; chênh là B / A - 1 (B = nhánh, A = main).

Phần bị loại (log kết thúc bằng "-- chờ tải quá 30 phút") vẫn vào runs.csv với bi_loai = 1: các vòng đủ bốn lần chạy của nó có
trong bảng "kể cả phần bị loại", không được tính vào số vòng sạch hay kết luận. Vòng dở của nó không có giá trị B / A nên không
được ghi; số lần chạy dở in ra stderr.

Số đọc từ CSV là `Fraction` của đúng chuỗi thập phân đã ghi, và mọi phép tính tới khi so ngưỡng đều là số hữu tỉ: đúng +2 % không
vượt, đúng 3 % không nhiễm (số thực nhị phân cho 10.2 / 10 - 1 > 0.02). Số in ra cũng
được làm tròn trên số hữu tỉ (`show`; đúng giữa hai số thì về số chẵn).
"""

import csv
import math
import re
import statistics
import sys
from fractions import Fraction

RUNS = ["A1", "B1", "B2", "A2"]
# bench -> (tình huống được đo, tình huống quyết định cờ nhiễm chế độ của bench đó)
BENCHES = {
    "rebuild": (
        [f"{s} {n}" for s in ("Flat", "Keyed") for n in ("rebuild_same", "rebuild_churn", "paint")],
        ["Flat rebuild_same", "Keyed rebuild_same"],
    ),
    "paint_state": ([f"{s} {n}" for s in ("Flat", "Keyed") for n in ("paint_fn", "state_lookup")], ["Flat paint_fn", "Keyed paint_fn"]),
    "list": (["list unchanged", "list scroll", "list rebuild_labels"], ["list scroll", "list rebuild_labels"]),
}
CASES = [c for cases, _ in BENCHES.values() for c in cases]
QUANTILES = ["p50", "p95"]
LOADS = ["tai_truoc", "tai_sau"]
TIMES = [f"{c} {q}" for c in CASES for q in QUANTILES]
HEAD = ["luot", "phan", "bi_loai", "vong", "chay"] + LOADS + TIMES
LIMIT = 2  # %
MODE_LIMIT = Fraction(3, 100)  # chênh p50 giữa hai lần chạy cùng bản
PASSES = [1, 2]  # số lượt đã đăng ký
NEED = 24  # vòng sạch mỗi bench ở mỗi lượt
UNITS = {"ns": 1e-6, "µs": 1e-3, "ms": 1.0, "s": 1e3}


class DataError(Exception):
    """Dữ liệu sai cấu trúc; thông báo mở đầu bằng vị trí."""


def check_label(at, done, label):
    if label not in RUNS:
        raise DataError(f"{at}: nhãn lạ {label}")
    if label in done:
        raise DataError(f"{at}: nhãn trùng {label} (vòng đã có {' '.join(done)})")
    if label != RUNS[len(done)]:
        raise DataError(f"{at}: sai thứ tự hoặc thiếu lần chạy: gặp {label}, cần {RUNS[len(done)]}")


def rows_of_log(luot, phan, path):
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    rows, vong, done, row, ended, rejected = [], None, [], None, False, False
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
        elif line.startswith("-- chờ tải quá "):
            if row is not None or ended:
                raise DataError(f"{at}: phần bị loại giữa một lần chạy hoặc sau khi đã hết đo")
            ended = rejected = True
        elif m := re.match(r"-- (sau )?(\S+) load=(\d+\.\d+) ", line):
            label = m.group(2)
            if not m.group(1):
                if row is not None:
                    raise DataError(f"{at}: mở {label} khi {row['chay']} chưa đóng")
                if vong is None or ended:
                    raise DataError(f"{at}: lần chạy {label} nằm ngoài vòng")
                check_label(at, done, label)
                done.append(label)
                row = {"luot": luot, "phan": phan, "bi_loai": 0, "vong": vong, "chay": label, "tai_truoc": m.group(3)}
                continue
            if row is None or row["chay"] != label:
                raise DataError(f"{at}: đóng {label} nhưng đang mở {'không lần chạy nào' if row is None else row['chay']}")
            row["tai_sau"] = m.group(3)
            if missing := [h for h in HEAD if h not in row]:
                raise DataError(f"{at}: {label} thiếu số đo {', '.join(missing)}")
            rows.append(row)
            row = None
        else:
            # libtest in "test <tên> ... " trước dòng đầu tiên mà bench in ra
            if m := re.match(r"(?:test \w+ \.\.\. )?(Flat|Keyed)\t(\w+)\tp50=([\d.]+) ms\tp95=([\d.]+) ms", line):
                case, values = f"{m.group(1)} {m.group(2)}", [float(v) for v in m.group(3, 4)]
            elif m := re.search(r"bench (\w+) \(\d+ nodes, one frame per sample\): p50 ([\d.]+)(\D+) p95 ([\d.]+)(\D+) p99 ", line):
                case = f"list {m.group(1)}"
                values = [float(v) * UNITS[u] for v, u in (m.group(2, 3), m.group(4, 5))]
            else:
                continue
            if row is None or case not in CASES or f"{case} p50" in row:
                raise DataError(f"{at}: số đo {case} lạ, trùng hoặc nằm ngoài lần chạy")
            for q, v in zip(QUANTILES, values):
                row[f"{case} {q}"] = f"{v:.4f}"
    if not ended:
        raise DataError(f"{path}:{len(lines)} (vòng {vong}): log dừng trước dòng hết đo")
    if rejected:
        if len(done) < len(RUNS):
            print(f"{path}: phần bị loại, không ghi vòng dở {vong} ({len(done)} lần chạy: {' '.join(done)})", file=sys.stderr)
            rows = [r for r in rows if r["vong"] != vong]
        rows = [{**r, "bi_loai": 1} for r in rows]
    if not rows:
        raise DataError(f"{path}:{len(lines)}: không có vòng nào đủ bốn lần chạy")
    return rows


def write_csv(args):
    rows, luot, phan = [], 0, 0
    for arg in args:
        if arg.isdigit():
            luot, phan = int(arg), 0
        else:
            rows += rows_of_log(luot, phan, arg)
            phan += 1
    out = csv.DictWriter(sys.stdout, HEAD, lineterminator="\n")
    out.writeheader()
    out.writerows(rows)


def number(at, column, text):
    """Giá trị của một ô CSV: tải hữu hạn, không âm; thời lượng (ms) hữu hạn, dương."""
    if not re.fullmatch(r"[0-9]+(\.[0-9]+)?", text) or column in TIMES and not Fraction(text):
        raise DataError(f"{at}: cột {column} = {text!r}: cần số thập phân {'dương' if column in TIMES else 'không âm'}")
    return Fraction(text)


class Round:
    """Một vòng đủ bốn lần chạy; tải và thời lượng là `Fraction` (xem `number`)."""

    def __init__(self, luot, runs):
        self.luot, self.runs = luot, runs
        self.rejected = runs["A1"]["bi_loai"] != "0"
        self.load = max(r[k] for r in runs.values() for k in LOADS) >= 1
        self.mode = {
            bench: any(max(p) / min(p) - 1 > MODE_LIMIT for c in budget for p in ([self.ms(v + i, c) for i in "12"] for v in "AB"))
            for bench, (_, budget) in BENCHES.items()
        }

    def ms(self, run, case, q="p50"):
        return self.runs[run][f"{case} {q}"]

    def value(self, version, case, q="p50"):
        return (self.ms(version + "1", case, q) + self.ms(version + "2", case, q)) / 2

    def change(self, case, q="p50"):
        return (self.value("B", case, q) / self.value("A", case, q) - 1) * 100

    def noise(self, case):
        """Chênh giữa hai lần chạy CÙNG bản (%), cho A và B: độ phân giải của phép đo, không phụ thuộc mã."""
        return [abs(self.ms(v + "2", case) / self.ms(v + "1", case) - 1) * 100 for v in "AB"]

    def clean(self, bench):
        return not (self.load or self.mode[bench])


def read_rounds(path):
    rounds, key, runs = [], None, {}
    with open(path, encoding="utf-8", newline="") as f:
        reader = csv.DictReader(f)
        if reader.fieldnames != HEAD:
            raise DataError(f"{path}:1: dòng đầu khác các cột đã định")
        for row in reader:
            at = f"{path}:{reader.line_num}"
            if None in row or not all(row.values()):
                raise DataError(f"{at}: thừa hoặc thiếu giá trị")
            for k in ("luot", "phan", "vong"):
                if not re.fullmatch("[0-9]+", row[k]):
                    raise DataError(f"{at}: cột {k} = {row[k]!r}: cần số nguyên không âm")
            now = tuple(int(row[k]) for k in ("luot", "phan", "vong"))
            at += f" (lượt {now[0]}, phần {now[1]}, vòng {now[2]})"
            if not runs:
                luot, phan, vong = key or (0, 0, 0)
                later = [(luot + 1, 0, 0)] + ([(luot, phan, vong + 1), (luot, phan + 1, 0)] if key else [])
                if now not in later:
                    raise DataError(f"{at}: vòng không liên tiếp (vòng trước: {key})")
                key = now
            elif now != key:
                raise DataError(f"{at}: vòng trước {key} thiếu lần chạy {RUNS[len(runs)]}")
            if row["bi_loai"] not in ("0", "1") or runs and row["bi_loai"] != runs["A1"]["bi_loai"]:
                raise DataError(f"{at}: bi_loai = {row['bi_loai']!r} sai hoặc khác trong cùng vòng")
            check_label(at, list(runs), row["chay"])
            runs[row["chay"]] = {**row, **{k: number(at, k, row[k]) for k in LOADS + TIMES}}
            if len(runs) == len(RUNS):
                rounds.append(Round(key[0], runs))
                runs = {}
    if runs:
        raise DataError(f"{path}:{reader.line_num}: vòng cuối {key} thiếu lần chạy {RUNS[len(runs)]}")
    return rounds


def median_interval(values):
    """Khoảng tin cậy ≥ 95 % của trung vị theo thống kê thứ tự (nhị thức); (nan, nan) khi quá ít mẫu."""
    v, n = sorted(values), len(values)
    tail, k = 0.0, 0
    while k < n // 2 and tail + math.comb(n, k) / 2**n <= 0.025:
        tail += math.comb(n, k) / 2**n
        k += 1
    return (v[k - 1], v[n - k]) if k else (math.nan, math.nan)


def resolved(values):
    """Khoảng ≥ 95 % của trung vị không rộng quá ±LIMIT điểm quanh trung vị."""
    low, high = median_interval(values)
    med = statistics.median(values) if values else math.nan
    return med - low <= LIMIT and high - med <= LIMIT


def verdict(kept):
    """`kept`: chênh p50 của các vòng sạch, theo từng lượt trong PASSES."""
    if any(len(k) < NEED for k in kept):
        return "chưa đủ dữ liệu để kết luận"
    if any(statistics.median(k) > LIMIT for k in kept):
        return "vượt ngưỡng"
    return "đạt" if all(resolved(k) for k in kept) else f"không phân giải được {LIMIT:.0f} %"


def vn(text):
    return text.replace(".", ",").replace("-", "−")


def show(x, digits, sign=""):
    """`x` làm tròn đúng tới `digits` chữ số (`float` chỉ để định dạng số đã tròn); số âm tròn về 0 vẫn giữ dấu trừ."""
    return ("-" if x < 0 else sign) + f"{float(round(abs(x), digits)):.{digits}f}"


def line(luot, choice, case, rounds):
    if len(rounds) < 2:
        return f"| {luot} | {choice} | {len(rounds)} | (quá ít vòng) | | | | | |"
    med = lambda version: show(statistics.median(r.value(version, case) for r in rounds), 3)
    change = [r.change(case) for r in rounds]
    quart = statistics.quantiles(change, n=4)
    low, high = median_interval(change)
    noise = statistics.median(x for r in rounds for x in r.noise(case))
    p95 = statistics.median(r.change(case, "p95") for r in rounds)
    cells = [
        f"{med('A')} / {med('B')}", show(statistics.median(change), 2, "+"),
        "(quá ít vòng)" if math.isnan(low) else f"{show(low, 2, '+')} … {show(high, 2, '+')}",
        show(quart[2] - quart[0], 2), show(noise, 2), show(p95, 2, "+"),
    ]
    return f"| {luot} | {choice} | {len(rounds)} | " + " | ".join(vn(c) for c in cells) + " |"


def print_counts(rounds):
    print("| Lượt | Bench | Vòng | Nhiễm tải | Nhiễm chế độ | Sạch |")
    print("|---|---|---:|---:|---:|---:|")
    for luot in sorted({r.luot for r in rounds}):
        for rejected, name in ((False, f"{luot}"), (True, f"{luot} (phần bị loại, không tính)")):
            own = [r for r in rounds if r.luot == luot and r.rejected == rejected]
            for bench in BENCHES if own else ():
                print(f"| {name} | {bench} | {len(own)} | {sum(r.load for r in own)} | {sum(r.mode[bench] for r in own)} | {sum(r.clean(bench) for r in own)} |")


def print_tables(path):
    rounds = read_rounds(path)
    print("# U-ARCH-HARDEN PR 1: đối chứng hiệu năng, đủ bảng")
    print()
    print("Sinh bằng `python parse.py tables runs.csv`; không sửa tay. Quy tắc: `changes/U-ARCH-HARDEN-pr1.md`.")
    print()
    print_counts(rounds)
    print()
    print("## Kết luận theo quy tắc đã đăng ký (vòng sạch của phần hợp lệ, trung vị chênh p50)")
    print()
    print(f"Cần ≥ {NEED} vòng sạch ở mỗi lượt trong {len(PASSES)} lượt; trung vị ≤ +{LIMIT:.0f} %; khoảng ≥ 95 % của trung vị trong ±{LIMIT:.0f} điểm.")
    print()
    print("| Tình huống | " + " | ".join(f"lượt {p}: vòng sạch | lượt {p}: B so A | lượt {p}: phân giải {LIMIT:.0f} %" for p in PASSES) + " | Kết luận |")
    print("|---|" + "---:|---:|---|" * len(PASSES) + "---|")
    for bench, (cases, _) in BENCHES.items():
        for case in cases:
            kept = [[r.change(case) for r in rounds if r.luot == p and not r.rejected and r.clean(bench)] for p in PASSES]
            cells = [
                f"{len(k)} | {vn(show(statistics.median(k), 2, '+')) + ' %' if k else '(không có)'} | {'có' if resolved(k) else 'không'}" for k in kept
            ]
            print(f"| {case} | " + " | ".join(cells) + f" | {verdict(kept)} |")
    for bench, (cases, _) in BENCHES.items():
        choices = [
            ("sạch", lambda r: not r.rejected and r.clean(bench)),
            ("chỉ bỏ nhiễm tải", lambda r: not r.rejected and not r.load),
            ("mọi vòng", lambda r: not r.rejected),
            ("sạch, kể cả phần bị loại", lambda r: r.clean(bench)),
            ("mọi vòng, kể cả phần bị loại", lambda r: True),
        ]
        for case in cases:
            print(f"\n## {case}\n")
            print("| Lượt | Vòng được tính | Số vòng | A / B p50 (ms) | B so A (%) | khoảng 95 % của trung vị | IQR | nhiễu cùng bản | p95 B so A (%) |")
            print("|---|---|---:|---:|---:|---:|---:|---:|---:|")
            for luot in sorted({r.luot for r in rounds}):
                for choice, keep in choices:
                    print(line(luot, choice, case, [r for r in rounds if r.luot == luot and keep(r)]))


def main():
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stderr.reconfigure(encoding="utf-8")
    try:
        if len(sys.argv) >= 4 and sys.argv[1] == "csv":
            write_csv(sys.argv[2:])
        elif len(sys.argv) == 3 and sys.argv[1] == "tables":
            print_tables(sys.argv[2])
        elif len(sys.argv) == 3 and sys.argv[1] == "count":
            print_counts(read_rounds(sys.argv[2]))
        else:
            sys.exit(__doc__)
    except DataError as e:
        sys.exit(f"LỖI: {e}")


if __name__ == "__main__":
    main()
