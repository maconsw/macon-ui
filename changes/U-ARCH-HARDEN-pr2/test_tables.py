"""Test của tables.py: python -m unittest discover -s changes/U-ARCH-HARDEN-pr2 -p "test_*.py" (từ gốc repo)."""

import contextlib
import io
import itertools
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

import tables

parse = tables.parse
CONFIG = ("BENCHES", "CASES", "TIMES", "HEAD")


def log_of(bench, rounds, end=None):
    """Log một phần chỉ chạy `bench`; `rounds`: mỗi vòng là dict nhãn -> (hệ số p50, tải)."""
    lines = ["== bắt đầu đo:"]
    for i, runs in enumerate(rounds):
        lines.append(f"== vòng {i} (A1 B1 B2 A2)")
        for label in parse.RUNS:
            scale, load = runs.get(label, (1.0, "0.20"))
            lines.append(f"-- {label} load={load} 0.1 0.1 1/9 9")
            for case in tables.ALL[bench][0]:
                kind, name = case.split(" ")
                if kind == "list":
                    lines.append(f"bench {name} (6004 nodes, one frame per sample): p50 {10 * scale}ms p95 11ms p99 12ms")
                else:
                    lines.append(f"{kind}\t{name}\tp50={10 * scale:.3f} ms\tp95=11.000 ms")
            lines.append(f"-- sau {label} load={load} 0.1 0.1 1/9 9")
    return lines + [end or f"== hết đo: load=0.1 / {len(rounds)} vòng"]


class TablesTest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.dir = Path(folder.name)

    def write(self, name, lines):
        path = self.dir / name
        path.write_bytes(("\n".join(lines) + "\n").encode("utf-8"))
        return str(path)

    def cli(self, *args):
        """Chạy `python tables.py <args>` như bench.sh: (mã thoát, stdout, stderr)."""
        done = subprocess.run([sys.executable, tables.__file__, *args], capture_output=True, encoding="utf-8")
        return done.returncode, done.stdout, done.stderr

    def main(self, *args):
        """`main(args)` trong tiến trình này, với `runs-<bench>.csv` ở thư mục tạm: stdout."""
        out, err = (io.TextIOWrapper(io.BytesIO(), encoding="utf-8") for _ in range(2))
        with mock.patch.object(tables, "HERE", self.dir), contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            tables.main(list(args))
        out.flush()
        return out.buffer.getvalue().decode("utf-8")

    def csv(self, bench, *parts):
        """`parts`: log của lượt 1, lượt 2."""
        args = [x for i, lines in enumerate(parts, 1) for x in (str(i), self.write(f"{i}.log", lines))]
        (self.dir / f"runs-{bench}.csv").write_bytes(self.main("csv", bench, *args).encode("utf-8"))

    def tables(self):
        return self.main("tables")

    def verdicts(self, text):
        return {line.split("|")[1].strip(): line.split("|")[-2].strip() for line in text.splitlines() if line.count("|") == 9}

    def test_each_bench_round_trips_and_reaches_its_own_verdict(self):
        good = [{"B1": (1.01, "0.20"), "B2": (1.01, "0.20")}] * 24
        slow = [{"B1": (1.03, "0.20"), "B2": (1.03, "0.20")}] * 24
        self.csv("paint_state", log_of("paint_state", good), log_of("paint_state", good))
        self.csv("rebuild", log_of("rebuild", slow), log_of("rebuild", slow))
        self.csv("list", log_of("list", good), log_of("list", good[:23]))
        got = self.verdicts(self.tables())
        for bench, want in (("paint_state", "đạt"), ("rebuild", "vượt ngưỡng"), ("list", "chưa đủ dữ liệu để kết luận")):
            for case in tables.ALL[bench][0]:
                self.assertEqual(got[case], want, case)

    def test_a_bench_without_rounds_is_reported_as_not_enough_data(self):
        self.csv("paint_state", log_of("paint_state", [{}]))
        text = self.tables()
        self.assertEqual(text.count("Không có vòng nào: chưa đủ dữ liệu để kết luận."), 2)
        self.assertNotIn("PR 1", text)

    def test_a_rejected_part_counts_no_clean_round(self):
        done = log_of("list", [{}] * 3)[:-1]
        self.csv("list", done + ["== vòng 3 (A1 B1 B2 A2)", "-- chờ tải quá 15 phút: 2.00"])
        with tables.only("list"):
            rounds = parse.read_rounds(str(self.dir / "runs-list.csv"))
        self.assertEqual([r.rejected for r in rounds], [True] * 3)
        self.assertEqual(self.verdicts(self.tables())["list scroll"], "chưa đủ dữ liệu để kết luận")

    def test_clean_rounds_drop_load_and_mode_noise(self):
        rounds = [{}, {"A2": (1.0, "1.00")}, {"B2": (1.04, "0.20")}, {"B1": (1.2, "0.20"), "B2": (1.2, "0.20")}]
        for bench in tables.ORDER:
            path = self.write("x.log", log_of(bench, rounds))
            self.assertEqual(tables.clean_rounds(bench, path), 2, bench)  # vòng 0 và 3: B chậm đều không bị loại

    def test_a_log_of_another_bench_is_an_error(self):
        path = self.write("x.log", log_of("list", [{}]))
        with self.assertRaises(parse.DataError):
            tables.clean_rounds("rebuild", path)
        with self.assertRaises(parse.DataError):
            tables.clean_rounds("khác", path)

    def test_the_clean_command_prints_the_number_of_clean_rounds(self):
        rounds = [{}, {"A2": (1.0, "1.00")}, {}, {}]
        for bench in tables.ORDER:
            self.assertEqual(self.cli("clean", bench, self.write("x.log", log_of(bench, rounds))), (0, "3\n", ""), bench)

    def test_the_csv_command_prints_one_row_per_run(self):
        code, out, err = self.cli("csv", "rebuild", "1", self.write("x.log", log_of("rebuild", [{}] * 2)))
        self.assertEqual((code, err), (0, ""))
        head, *rows = out.splitlines()
        self.assertEqual([c[: -len(" p50")] for c in head.split(",") if c.endswith(" p50")], tables.ALL["rebuild"][0])
        self.assertEqual([r.split(",")[:5] for r in rows], [["1", "0", "0", str(v), run] for v in range(2) for run in parse.RUNS])

    def test_a_bad_command_fails_without_output(self):
        path = self.write("x.log", log_of("list", [{}]))
        for args, message in (
            (("clean", "rebuild", path), "LỖI: "),
            (("clean", "khác", path), "LỖI: bench lạ 'khác'"),
            (("clean", "list"), "Bảng đối chứng"),
            ((), "Bảng đối chứng"),
        ):
            code, out, err = self.cli(*args)
            self.assertEqual((code, out), (1, ""), args)
            self.assertTrue(err.startswith(message), (args, err))

    def test_no_call_changes_the_pr1_parser(self):
        before = {name: getattr(parse, name) for name in CONFIG}
        path = self.write("x.log", log_of("list", [{}]))

        def bad():
            with self.assertRaises(parse.DataError):
                tables.clean_rounds("rebuild", path)

        for name, call in (
            ("clean", lambda: self.main("clean", "list", path)),
            ("csv", lambda: self.csv("list", log_of("list", [{}]))),
            ("tables", self.tables),
            ("lỗi dữ liệu", bad),
        ):
            call()
            self.assertEqual({n: getattr(parse, n) for n in CONFIG}, before, name)
        pr1 = Path(parse.__file__).with_name("runs.csv")
        self.assertTrue(parse.read_rounds(str(pr1)), "bộ phân tích vẫn đọc được dữ liệu ba bench của PR 1")

    def test_results_do_not_depend_on_the_call_order(self):
        paths = {b: self.write(f"{b}.log", log_of(b, [{}] * n)) for n, b in enumerate(tables.ORDER, 1)}
        for order in itertools.permutations(tables.ORDER):
            got = {b: self.main("clean", b, paths[b]) for b in order}
            self.assertEqual(got, {b: f"{n}\n" for n, b in enumerate(tables.ORDER, 1)}, order)


if __name__ == "__main__":
    unittest.main()
