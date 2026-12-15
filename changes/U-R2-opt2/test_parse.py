"""Test của parse.py với dữ liệu giả: python -m unittest discover -s changes/U-R2-opt2 -p "test_*.py" (từ gốc repo)."""

import contextlib
import io
import os
import tempfile
import unittest

import parse

HERE = os.path.dirname(os.path.abspath(__file__))


def log_lines(rounds=2):
    """Log đúng của `rounds` vòng; tải trước/sau của mỗi lần chạy là giá trị riêng của nó (0.00, 0.01, 0.02...)."""
    lines, load = ["== bắt đầu đo:"], 0
    for vong in range(rounds):
        lines.append(f"== vòng {vong} (A1 B1 B2 A2)")
        for run in parse.RUNS:
            lines.append(f"-- {run} bench_rebuild load=0.{load:02} 0.1 0.1 1/9 9")
            for case in parse.CASES:
                kind, name = case.split(" ")
                lines.append(f"{kind}\t{name}\tp50=10.000 ms\tp95=11.000 ms\tp99=12.000 ms")
            lines.append(f"-- sau {run} bench_rebuild load=0.{load + 1:02} 0.1 0.1 1/9 9")
            load += 2
        lines.append(f"## kết quả vòng {vong}: sạch")
    return lines + [f"== hết đo: load=0.1 0.1 0.1 1/9 9; {rounds} vòng sạch / {rounds} vòng"]


def csv_rows(rounds=2):
    """Các ô của một CSV đúng (dòng đầu là tên cột): lượt 1, phần 0."""
    rows = [list(parse.HEAD)]
    for vong in range(rounds):
        for run in parse.RUNS:
            rows.append(["1", "0", str(vong), run, "0.1", "0.2"] + ["10.0"] * (len(parse.HEAD) - 6))
    return rows


class ParseTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = os.path.join(folder.name, "data")

    def write(self, lines):
        with open(self.path, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")

    def rows(self, lines):
        self.write(lines)
        return parse.rows_of_log(1, 0, self.path)

    def rounds(self, rows):
        self.write([",".join(row) for row in rows])
        return parse.read_rounds(self.path)

    def assert_bad(self, read, data, line, *words):
        """`read(data)` báo lỗi ở đúng dòng `line` (từ 1), thông báo có mọi `words`."""
        with self.assertRaises(parse.DataError) as caught:
            read(data)
        message = str(caught.exception)
        self.assertTrue(message.startswith(f"{self.path}:{line}"), message)
        self.assertFalse(message[len(f"{self.path}:{line}")].isdigit(), message)
        for word in words:
            self.assertIn(word, message)

    # Log.

    def at(self, lines, start, nth=0):
        """Chỉ số dòng thứ `nth` bắt đầu bằng `start`."""
        return [i for i, line in enumerate(lines) if line.startswith(start)][nth]

    def test_a_good_log_gives_each_run_its_own_loads(self):
        rows = self.rows(log_lines())
        self.assertEqual([(r["vong"], r["chay"]) for r in rows], [(v, run) for v in (0, 1) for run in parse.RUNS])
        loads = [(r["tai_truoc"], r["tai_sau"]) for r in rows]
        self.assertEqual(loads, [(f"0.{2 * i:02}", f"0.{2 * i + 1:02}") for i in range(8)])

    def test_a_closing_line_of_another_run_is_rejected(self):
        lines = log_lines()
        i = self.at(lines, "-- sau A1", 1)
        lines[i] = lines[i].replace("A1", "B1")
        self.assert_bad(self.rows, lines, i + 1, "vòng 1", "đóng B1", "đang mở A1")

    def test_a_closing_line_right_after_opening_is_rejected(self):
        # Ca của Codex ur2-opt2-r2: "-- sau B1" ngay sau khi mở A1 từng gán tải của B1 cho A1.
        lines = log_lines()
        i = self.at(lines, "-- A1") + 1
        lines.insert(i, "-- sau B1 bench_rebuild load=9.99 0.1 0.1 1/9 9")
        self.assert_bad(self.rows, lines, i + 1, "vòng 0", "đóng B1", "đang mở A1")

    def test_a_closing_line_without_an_open_run_is_rejected(self):
        lines = log_lines()
        i = self.at(lines, "-- sau B2")
        lines.insert(i + 1, lines[i])
        self.assert_bad(self.rows, lines, i + 2, "đóng B2", "không lần chạy nào")

    def test_a_run_that_is_never_closed_is_rejected(self):
        for label, after in (("A1", "-- B1"), ("A2", "== vòng 1")):
            lines = log_lines()
            del lines[self.at(lines, f"-- sau {label}")]
            self.assert_bad(self.rows, lines, self.at(lines, after) + 1, "vòng 0", label, "chưa đóng")

    def block(self, lines, label):
        """Khoảng dòng của lần chạy `label` trong vòng 0."""
        return self.at(lines, f"-- {label}"), self.at(lines, f"-- sau {label}") + 1

    def test_a_duplicate_run_is_rejected(self):
        lines = log_lines()
        start, end = self.block(lines, "B1")
        lines[end:end] = lines[start:end]
        self.assert_bad(self.rows, lines, end + 1, "vòng 0", "nhãn trùng B1")

    def test_a_fifth_run_is_rejected(self):
        lines = log_lines()
        start, end = self.block(lines, "A2")
        lines[end:end] = lines[start:end]
        self.assert_bad(self.rows, lines, end + 1, "vòng 0", "nhãn trùng A2")

    def test_a_missing_run_is_rejected(self):
        for label, after in (("B1", "-- B2"), ("A2", "== vòng 1")):
            lines = log_lines()
            start, end = self.block(lines, label)
            del lines[start:end]
            self.assert_bad(self.rows, lines, self.at(lines, after) + 1, "vòng 0", "thiếu", label)

    def test_runs_out_of_order_are_rejected(self):
        # Đủ bốn nhãn nhưng B2 trước B1.
        lines = log_lines()
        (b1, b2), (_, end) = self.block(lines, "B1"), self.block(lines, "B2")
        lines[b1:end] = lines[b2:end] + lines[b1:b2]
        self.assert_bad(self.rows, lines, b1 + 1, "vòng 0", "sai thứ tự", "gặp B2, cần B1")

    def test_an_unknown_label_is_rejected(self):
        lines = log_lines()
        i = self.at(lines, "-- B2")
        lines[i] = lines[i].replace("B2", "B3")
        self.assert_bad(self.rows, lines, i + 1, "nhãn lạ B3")

    def test_missing_or_repeated_measures_are_rejected(self):
        lines = log_lines()
        i = self.at(lines, "Keyed\trebuild_same")
        self.assert_bad(self.rows, lines[:i] + lines[i + 1 :], self.at(lines, "-- sau A1"), "A1", "Keyed rebuild_same p50")
        self.assert_bad(self.rows, lines[: i + 1] + lines[i:], i + 2, "Keyed rebuild_same", "trùng")

    def test_skipped_or_repeated_rounds_are_rejected(self):
        for number in (0, 2):
            lines = log_lines()
            i = self.at(lines, "== vòng 1")
            lines[i] = f"== vòng {number} (A1 B1 B2 A2)"
            self.assert_bad(self.rows, lines, i + 1, f"vòng {number}", "không khớp")

    def test_a_truncated_log_is_rejected(self):
        lines = log_lines()
        self.assert_bad(self.rows, lines[:-1], len(lines) - 1, "vòng 1", "hết đo")
        lines[-1] = lines[-1].replace("/ 2 vòng", "/ 3 vòng")
        self.assert_bad(self.rows, lines, len(lines), "đã đọc 2 vòng")

    # CSV.

    def test_a_good_csv_gives_complete_rounds(self):
        rounds = self.rounds(csv_rows())
        self.assertEqual([list(r.runs) for r in rounds], [parse.RUNS, parse.RUNS])

    def test_a_duplicate_csv_row_is_rejected(self):
        # Trước đây dòng sau ghi đè dòng trước và tập nhãn vẫn đủ bốn.
        rows = csv_rows()
        rows.insert(3, rows[2])
        self.assert_bad(self.rounds, rows, 4, "vòng 0", "nhãn trùng B1")

    def test_a_duplicate_csv_row_at_the_end_of_a_round_is_rejected(self):
        rows = csv_rows()
        rows.insert(5, rows[4])
        self.assert_bad(self.rounds, rows, 6, "vòng 0", "không liên tiếp")

    def test_a_missing_csv_row_is_rejected(self):
        for run, line, words in ((1, 2, "cần A1"), (2, 3, "cần B1"), (4, 5, "thiếu lần chạy A2")):
            rows = csv_rows()
            del rows[run]
            self.assert_bad(self.rounds, rows, line, words)
        self.assert_bad(self.rounds, csv_rows()[:-1], 8, "thiếu lần chạy A2")

    def test_csv_rows_out_of_order_are_rejected(self):
        rows = csv_rows()
        rows[2], rows[3] = rows[3], rows[2]
        self.assert_bad(self.rounds, rows, 3, "vòng 0", "gặp B2, cần B1")

    def test_missing_csv_rounds_and_values_are_rejected(self):
        rows = csv_rows(3)
        self.assert_bad(self.rounds, rows[:5] + rows[9:], 6, "vòng 2", "không liên tiếp")
        rows = csv_rows()
        rows[3][7] = ""
        self.assert_bad(self.rounds, rows, 4, "thiếu giá trị")

    # Dữ liệu đã commit.

    def test_the_committed_tables_come_from_the_committed_runs(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            parse.print_tables(os.path.join(HERE, "runs.csv"))
        with open(os.path.join(HERE, "tables.md"), encoding="utf-8") as f:
            self.assertEqual(out.getvalue(), f.read())


if __name__ == "__main__":
    unittest.main()
