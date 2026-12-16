"""Test của parse.py với dữ liệu giả: python -m unittest discover -s changes/U-ARCH-HARDEN-pr1 -p "test_*.py" (từ gốc repo)."""

import contextlib
import csv
import io
import os
import tempfile
import unittest

import parse


def run_lines(label, scale=1.0, load="0.20", swap=None):
    """Các dòng của một lần chạy; mọi p50 là 10 ms nhân `scale`, riêng tình huống `swap[0]` nhân thêm `swap[1]`."""

    def ms(case):
        return 10.0 * scale * (swap[1] if swap and swap[0] == case else 1.0)

    out = [f"-- {label} load={load} 0.1 0.1 1/9 9"]
    for case in parse.CASES:
        kind, name = case.split(" ")
        if kind == "list":
            out.append(f"test x ... bench {name} (6004 nodes, one frame per sample): p50 {ms(case)}ms p95 {ms(case) * 1000:.1f}µs p99 12ms")
        else:
            first = "test paint_and_state_lookup_bench ... " if case == "Flat paint_fn" else ""  # như log thật của home1
            out.append(f"{first}{kind}\t{name}\tp50={ms(case):.3f} ms\tp95=11.000 ms")
    return out + [f"-- sau {label} load={load} 0.1 0.1 1/9 9"]


def log_lines(rounds):
    """`rounds`: mỗi vòng là dict nhãn -> đối số của `run_lines`."""
    lines = ["== bắt đầu đo:"]
    for i, runs in enumerate(rounds):
        lines.append(f"== vòng {i} (A1 B1 B2 A2)")
        for label in parse.RUNS:
            lines += run_lines(label, **runs.get(label, {}))
    return lines + [f"== hết đo: load=0.1 / {len(rounds)} vòng"]


class ParseTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.log, self.csv = (os.path.join(folder.name, n) for n in ("a.log", "runs.csv"))

    def rows(self, lines):
        with open(self.log, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")
        return parse.rows_of_log(1, 0, self.log)

    def rounds(self, lines):
        self.rows(lines)
        with open(self.csv, "w", encoding="utf-8", newline="") as f, contextlib.redirect_stdout(f):
            parse.write_csv(["1", self.log])
        return parse.read_rounds(self.csv)

    def assert_bad(self, lines, *words):
        with self.assertRaises(parse.DataError) as caught:
            self.rows(lines)
        for word in words:
            self.assertIn(word, str(caught.exception))

    def test_every_measure_is_read_in_milliseconds(self):
        rows = self.rows(log_lines([{}, {}]))
        self.assertEqual([(r["vong"], r["chay"]) for r in rows], [(v, c) for v in (0, 1) for c in parse.RUNS])
        self.assertEqual({rows[0][f"{c} p50"] for c in parse.CASES}, {"10.0000"})
        self.assertEqual(rows[0]["list scroll p95"], "10.0000")  # 10000.0 µs

    def test_the_change_is_b_over_a_of_the_means(self):
        r = self.rounds(log_lines([{"B1": {"scale": 1.01}, "B2": {"scale": 1.03}}]))[0]
        self.assertEqual(r.change("Flat rebuild_same"), 2)  # số hữu tỉ, không có sai số nhị phân
        self.assertTrue(all(r.clean(b) for b in parse.BENCHES))

    def test_a_load_sample_of_one_marks_the_round_for_every_bench(self):
        r = self.rounds(log_lines([{"B2": {"load": "1.00"}}]))[0]
        self.assertFalse(any(r.clean(b) for b in parse.BENCHES))
        self.assertTrue(self.rounds(log_lines([{"B2": {"load": "0.99"}}]))[0].clean("list"))

    def test_two_runs_of_one_version_over_three_percent_apart_mark_only_their_bench(self):
        for bench, (_, budget) in parse.BENCHES.items():
            for case in budget:
                r = self.rounds(log_lines([{"A2": {"swap": (case, 1.031)}}]))[0]
                self.assertEqual({b for b in parse.BENCHES if not r.clean(b)}, {bench}, case)
                self.assertTrue(self.rounds(log_lines([{"A2": {"swap": (case, 1.029)}}]))[0].clean(bench))
        # mức tăng đồng đều ở cả hai lần chạy của một bản không làm vòng nhiễm
        r = self.rounds(log_lines([{"B1": {"scale": 1.5}, "B2": {"scale": 1.5}}]))[0]
        self.assertTrue(all(r.clean(b) for b in parse.BENCHES))
        # mức tăng chỉ ở một lần chạy thì có thể: +4 % ở giá trị của vòng, nhưng B1 và B2 chênh 8 %
        r = self.rounds(log_lines([{"B2": {"scale": 1.08}}]))[0]
        self.assertEqual(r.change("Flat rebuild_same"), 4)
        self.assertFalse(any(r.clean(b) for b in parse.BENCHES))

    def test_exactly_three_percent_apart_does_not_mark_the_round(self):
        for a2, clean in ((1.0299, True), (1.03, True), (1.0301, False)):
            for bench, (_, budget) in parse.BENCHES.items():
                for case in budget:
                    with self.subTest(a2=a2, case=case):
                        r = self.rounds(log_lines([{"A2": {"swap": (case, a2)}}]))[0]
                        self.assertEqual(r.clean(bench), clean)

    def test_broken_logs_are_rejected(self):
        good = log_lines([{}, {}])
        at = lambda start, nth=0: [i for i, l in enumerate(good) if l.startswith(start)][nth]
        self.assert_bad(good[:-1], "hết đo")
        self.assert_bad(good[:at("-- sau A1")] + good[at("-- sau A1") + 1:], "A1", "chưa đóng")
        self.assert_bad([l.replace("-- sau B1", "-- sau B2") for l in good], "đóng B2", "đang mở B1")
        self.assert_bad(good[:at("-- B1")] + good[at("-- sau B1") + 1:], "cần B1")
        self.assert_bad(good[:at("Flat\tpaint\t")] + good[at("Flat\tpaint\t") + 1:], "thiếu số đo Flat paint p50")
        self.assert_bad([x for l in good for x in ([l, l] if l.startswith("Keyed\trebuild_same") else [l])], "trùng")
        self.assert_bad([l.replace("== vòng 1", "== vòng 2") for l in good], "không khớp")

    def test_a_missing_csv_row_is_rejected(self):
        self.rounds(log_lines([{}, {}]))
        with open(self.csv, encoding="utf-8") as f:
            lines = f.read().splitlines()
        with open(self.csv, "w", encoding="utf-8") as f:
            f.write("\n".join(lines[:2] + lines[3:]) + "\n")
        with self.assertRaises(parse.DataError):
            parse.read_rounds(self.csv)

    def test_a_csv_number_that_is_not_usable_is_rejected_with_its_line_and_column(self):
        self.rounds(log_lines([{}]))
        with open(self.csv, encoding="utf-8", newline="") as f:
            good = list(csv.reader(f))
        for column, values in (
            ("tai_truoc", ("nan", "inf", "-0.10", "1.2.3", "x")),  # tải 0 là hợp lệ
            ("tai_sau", ("nan", "-inf", "1e999")),
            ("Flat rebuild_same p50", ("nan", "inf", "0", "0.0000", "-1.0000", "1,5", "1_0", " 10.0")),
            ("list scroll p95", ("nan", "0.0000", "10.0ms")),
            ("vong", ("x", "-1", "0.0")),
        ):
            for value in values:
                with self.subTest(column=column, value=value):
                    rows = [list(r) for r in good]
                    rows[1][parse.HEAD.index(column)] = value  # A1: `max()` giữ `nan` ở phần tử đầu
                    with open(self.csv, "w", encoding="utf-8", newline="") as f:
                        csv.writer(f, lineterminator="\n").writerows(rows)
                    with self.assertRaises(parse.DataError) as caught:
                        parse.read_rounds(self.csv)
                    for word in (f"{self.csv}:2", column, repr(value)):
                        self.assertIn(word, str(caught.exception))
        rows = [list(r) for r in good]
        rows[1][parse.HEAD.index("tai_truoc")] = "0.00"
        with open(self.csv, "w", encoding="utf-8", newline="") as f:
            csv.writer(f, lineterminator="\n").writerows(rows)
        self.assertTrue(parse.read_rounds(self.csv)[0].clean("list"))

    def test_a_number_halfway_between_two_printed_ones_is_rounded_exactly(self):
        # số nhị phân gần nhất của các giá trị này lệch khỏi điểm giữa; số hữu tỉ thì đúng giữa và về số chẵn
        for text, shown in (("16.4475", "16.448"), ("0.9245", "0.924"), ("2.0005", "2.000"), ("1.0015", "1.002")):
            self.assertEqual(parse.show(parse.Fraction(text), 3), shown)
        for value, shown in ((parse.Fraction(-271, 100), "-2.71"), (parse.Fraction(-1, 1000), "-0.00"), (parse.Fraction(0), "+0.00")):
            self.assertEqual(parse.show(value, 2, "+"), shown)

    def test_the_interval_of_the_median(self):
        # n = 24: 2 * P(Bin(24, 1/2) <= 6) = 0,0227 và <= 7 là 0,064, nên khoảng là giá trị thứ 7 và thứ 18
        self.assertEqual(parse.median_interval(range(1, 25)), (7, 18))
        self.assertTrue(all(x != x for x in parse.median_interval([1, 2, 3])))

    def verdict_row(self, passes, case="Flat rebuild_same"):
        """`passes`: vòng của từng lượt, mỗi lượt một phần."""
        args = []
        for i, rounds in enumerate(passes, 1):
            path = f"{self.log}{i}"
            with open(path, "w", encoding="utf-8", newline="\n") as f:
                f.write("\n".join(log_lines(rounds)) + "\n")
            args += [str(i), path]
        with open(self.csv, "w", encoding="utf-8", newline="") as f, contextlib.redirect_stdout(f):
            parse.write_csv(args)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            parse.print_tables(self.csv)
        return next(l for l in out.getvalue().splitlines() if l.startswith(f"| {case} |"))

    def test_the_verdict_follows_the_registered_rules(self):
        b = lambda scale: {"B1": {"scale": scale}, "B2": {"scale": scale}}
        dirty = {**b(1.03), "A1": {"load": "2.00"}}
        short = "chưa đủ dữ liệu để kết luận"
        for passes, word in (
            ([[{}] * 24], short),  # thiếu lượt hai
            ([[{}] * 24, [{}] * 23], short),
            ([[{}] * 24, [{}] * 23 + [dirty]], short),  # vòng nhiễm không được đếm
            ([[b(1.03)] * 23, [b(1.03)] * 23], short),
            ([[{}] * 24, [{}] * 24 + [dirty] * 30], "đạt"),  # và không đổi trung vị
            ([[{}] * 24, [b(1.03)] * 24], "vượt ngưỡng"),
            ([[b(1.0199)] * 24] * 2, "đạt"),
            ([[b(1.02)] * 24] * 2, "đạt"),  # đúng +2 % không vượt: 10,200 / 10,000
            ([[{}] * 24, [b(1.0201)] * 24], "vượt ngưỡng"),
            ([[{}] * 24, [b(0.98)] * 9 + [{}] * 6 + [b(1.02)] * 9], "đạt"),  # khoảng rộng đúng ±2 điểm vẫn phân giải được
            ([[{}] * 24, [b(0.95)] * 9 + [{}] * 6 + [b(1.05)] * 9], "không phân giải được 2 %"),
        ):
            row = self.verdict_row(passes)
            self.assertTrue(row.endswith(f"| {word} |"), (word, row))

    def test_a_rejected_part_is_kept_but_never_counted(self):
        lines = log_lines([{}, {}, {}])
        at = lambda start, nth=0: [i for i, l in enumerate(lines) if l.startswith(start)][nth]
        timeout = "-- chờ tải quá 30 phút: 2.39 2.33 2.75 2/937 1"
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            rounds = self.rounds(lines[:at("-- B2", 2)] + [timeout])  # dừng sau B1 của vòng 2
        self.assertEqual([r.rejected for r in rounds], [True, True])
        self.assertIn("vòng dở 2 (2 lần chạy: A1 B1)", err.getvalue())
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            parse.print_tables(self.csv)
        self.assertIn("| 1 (phần bị loại, không tính) | list | 2 | 0 | 0 | 2 |", out.getvalue())
        self.assertIn("| list scroll | 0 | (không có) | không | 0 | (không có) | không | chưa đủ", out.getvalue())
        with contextlib.redirect_stderr(err):
            self.assertEqual(len(self.rounds(lines[:at("== vòng 2")] + [timeout])), 2)  # hết hạn ngay giữa hai vòng
            self.assert_bad(lines[:at("-- B1")] + [timeout], "không có vòng nào")
        self.assert_bad(lines[:at("-- sau B1")] + [timeout], "giữa một lần chạy")
        self.assert_bad(lines[:at("-- B1", 1)] + [timeout] + lines[at("-- B1", 1):], "nằm ngoài vòng")

    def test_the_committed_tables_come_from_the_committed_runs(self):
        here = os.path.dirname(os.path.abspath(__file__))
        if not os.path.exists(os.path.join(here, "runs.csv")):
            self.skipTest("chưa có số đo")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            parse.print_tables(os.path.join(here, "runs.csv"))
        with open(os.path.join(here, "tables.md"), encoding="utf-8") as f:
            self.assertEqual(out.getvalue(), f.read())


if __name__ == "__main__":
    unittest.main()
