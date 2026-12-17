"""Tự kiểm phần đọc log của measure.py bằng log giả (không chạy bench).

    python3 changes/U-VIRTUAL-LIST/test_measure.py
"""

import contextlib
import io
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import measure  # noqa: E402
from measure import LogError  # noqa: E402

FLAT = ["paint", "rebuild_same", "rebuild_churn"]
LIST = ["unchanged", "scroll", "rebuild_labels"]


def bench(scale=1.0, skip=(), twice=()):
    """Dòng số đo của một lần chạy phần 2 (rebuild_frame_bench rồi bench_list_frames)."""
    out = []
    for kind in ("Flat", "Keyed"):
        for case in FLAT:
            if f"{kind} {case}" in skip:
                continue
            line = f"{kind}\t{case}\tp50={10 * scale:.3f} ms\tp95={11 * scale:.3f} ms\n"
            out += [line] * (2 if f"{kind} {case}" in twice else 1)
    for case in LIST:
        if f"list {case}" in skip:
            continue
        out.append(f"bench {case} (6004 nodes, one frame per sample): p50 {50 * scale}ms p95 {55 * scale}ms p99 {60 * scale}ms\n")
    return out


def run(label, load=0.2, close=None, **kw):
    return [f"-- {label} load={load} 03:00:00\n", "     Running tests/bench_rebuild.rs\n", *bench(**kw), f"-- sau {close or label} load={load} 03:01:00\n"]


def round_(n, labels=("A1", "B1", "B2", "A2"), **kw):
    lines = [f"== ListView vòng {n}\n"]
    for label in labels:
        lines += run(label, scale=1.01 if label[0] == "B" else 1.0, **kw.get(label, {}))
    return lines


class Logs(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.count = 0

    def write(self, lines):
        self.count += 1
        path = Path(self.dir.name) / f"do{self.count}.log"
        path.write_text("".join(["tiến trình nặng nhất lúc mở:\n", *lines, "== ListView hết đo: x vòng\n"]), encoding="utf-8")
        return str(path)

    def read(self, *paths):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            parts = measure.read(*paths)
        return parts, out.getvalue()

    def rejects(self, lines, *needles):
        path = self.write(lines)
        with self.assertRaises(LogError) as caught:
            self.read(path)
        text = str(caught.exception)
        self.assertIn(path, text)
        for needle in needles:
            self.assertIn(needle, text)
        return text

    def test_a_good_log_reads_every_round(self):
        parts, _ = self.read(self.write(round_(0) + round_(1)))
        rounds = parts["ListView"]
        self.assertEqual(len(rounds), 2)
        self.assertEqual(list(rounds[0]), ["A1", "B1", "B2", "A2"])
        self.assertEqual(rounds[1]["B2"]["load"], [0.2, 0.2])
        self.assertEqual(rounds[0]["A1"]["Flat rebuild_same"], (10.0, 11.0))
        self.assertAlmostEqual(rounds[0]["B1"]["list scroll"][0], 50.5)

    def test_a_close_with_another_label_is_rejected(self):
        # Ca của Codex uvlist-r1: dòng đóng B2 không được gán cho A1 đang mở.
        self.rejects(round_(0, A1={"close": "B2"}), "ListView vòng 0", "đóng B2", "A1")

    def test_a_wrong_order_is_rejected(self):
        self.rejects(round_(0, labels=("A1", "B2", "B1", "A2")), "mở B2, chờ B1")

    def test_a_repeated_label_is_rejected(self):
        self.rejects(round_(0, labels=("A1", "B1", "B1", "A2")), "mở B1, chờ B2")

    def test_an_extra_run_in_a_round_is_rejected(self):
        self.rejects(round_(0, labels=("A1", "B1", "B2", "A2", "A1")), "chờ vòng mới")

    def test_a_duplicated_case_is_rejected(self):
        self.rejects(round_(0, B1={"twice": ["Flat rebuild_same"]}), "vòng 0", "'Flat rebuild_same' trùng")

    def test_a_missing_case_is_rejected(self):
        self.rejects(round_(0) + round_(1, B2={"skip": ["Keyed paint"]}), "vòng 1", "B2", "thiếu ['Keyed paint']")

    def test_a_missing_watched_case_in_the_first_run_is_rejected(self):
        self.rejects(round_(0, A1={"skip": ["list scroll"]}), "A1", "thiếu ca bắt buộc ['list scroll']")

    def test_a_case_missing_from_every_run_is_rejected(self):
        # Codex main: tập ca bắt buộc là của quy tắc, không phải của lần chạy đầu.
        everywhere = {label: {"skip": ["Flat paint"]} for label in ("A1", "B1", "B2", "A2")}
        self.rejects(round_(0, **everywhere), "A1", "thiếu ca bắt buộc ['Flat paint']")

    def test_a_budget_case_missing_from_every_run_is_rejected(self):
        lines = ["== ngân-sách vòng 0\n"]
        for label in ("B1", "B2"):
            lines += [f"-- {label} load=0.2 03:00:00\n"]
            lines += [f"bench {case}: p50 1.0ms p95 1.1ms p99 1.2ms\n" for case in measure.BUDGET if case != "first_frame n=10000 view=800"]
            lines += [f"-- sau {label} load=0.2 03:01:00\n"]
        self.rejects(lines, "B1", "thiếu ca bắt buộc ['first_frame n=10000 view=800']")

    def test_an_open_without_a_close_is_rejected(self):
        lines = round_(0)
        lines.remove("-- sau A1 load=0.2 03:01:00\n")
        self.rejects(lines, "mở B1 khi A1 chưa đóng")

    def test_a_measurement_outside_a_run_is_rejected(self):
        self.rejects(round_(0) + bench()[:1], "ngoài mọi lần chạy")

    def test_a_skipped_round_number_is_rejected(self):
        self.rejects(round_(0) + round_(2), "vòng 2, chờ vòng 1")

    def test_an_unfinished_round_before_another_is_rejected(self):
        lines = round_(0, labels=("A1", "B1")) + round_(1)
        self.rejects(lines, "vòng 0", "vòng chưa đủ")

    def test_the_last_unfinished_round_is_dropped_and_reported(self):
        lines = round_(0) + round_(1, labels=("A1", "B1")) + ["-- hết giờ trước B2 của vòng 1\n"]
        parts, out = self.read(self.write(lines))
        self.assertEqual(len(parts["ListView"]), 1)
        self.assertIn("bỏ vòng dở 1", out)

    def test_a_run_cut_by_an_error_is_dropped(self):
        lines = round_(0) + ["== ListView vòng 1\n", "-- A1 load=0.2 03:00:00\n", *bench()[:2], "LỖI A1 bench_rebuild:rebuild_frame_bench (mã 124)\n"]
        parts, out = self.read(self.write(lines))
        self.assertEqual(len(parts["ListView"]), 1)
        self.assertIn("bỏ vòng dở 1", out)

    def test_several_logs_append_their_rounds(self):
        first = self.write(round_(0) + round_(1, labels=("A1",)))
        second = self.write(round_(0) + round_(1))
        parts, out = self.read(first, second)
        self.assertEqual(len(parts["ListView"]), 3)
        self.assertIn(first, out)

    def test_the_case_set_must_match_across_logs(self):
        first = self.write(round_(0))
        second = self.write(round_(0, A1={"skip": ["Flat paint"]}))
        with self.assertRaises(LogError) as caught:
            self.read(first, second)
        self.assertIn(second, str(caught.exception))

    def test_main_refuses_a_bad_log_with_exit_code_two(self):
        path = self.write(round_(0, A1={"close": "B2"}))
        with contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertEqual(measure.main([path]), 2)
        self.assertIn("log sai", err.getvalue())

    def test_main_reports_a_log_without_a_full_round(self):
        path = self.write(round_(0, labels=("A1",)))
        out = io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
        with contextlib.redirect_stdout(out):
            self.assertEqual(measure.main([path]), 0)
        out.seek(0)
        self.assertIn("## ListView: 0 vòng, sạch 0 (cần 12): chưa đủ dữ liệu", out.read())

    def test_the_error_names_the_line(self):
        lines = round_(0, A1={"close": "B2"})
        line = next(i for i, text in enumerate(lines, 2) if text.startswith("-- sau B2"))
        self.rejects(lines, f":{line}:")


@unittest.skipUnless(sys.platform == "linux", "measure.sh chạy trên Linux")
class Script(unittest.TestCase):
    def test_a_hung_build_stops_the_script(self):
        # `cargo` giả treo ở `--no-run`; `timeout` giả gọi `timeout` thật với hạn một giây thay cho hạn của measure.sh.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for tree in "AB":
                tests = root / tree / "crates/macon-ui/tests"
                tests.mkdir(parents=True)
                (tests / "bench_list_frames.rs").write_text("const SAMPLES: usize = 400;\n")
            (root / "bin").mkdir()
            shims = {"cargo": "sleep 60", "timeout": f'[ "$1" = -k ] && shift 2\nshift\nexec {shutil.which("timeout")} -k 1 1 "$@"'}
            for name, body in shims.items():
                (root / "bin" / name).write_text(f"#!/bin/bash\n{body}\n")
                (root / "bin" / name).chmod(0o755)
            shutil.copy(Path(__file__).with_name("measure.sh"), root)
            env = {**os.environ, "PATH": f"{root / 'bin'}:{os.environ['PATH']}"}
            script = subprocess.Popen(["bash", "measure.sh", "2"], cwd=root, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", start_new_session=True)
            try:
                out, _ = script.communicate(timeout=15)
            except subprocess.TimeoutExpired:
                os.killpg(script.pid, signal.SIGKILL)
                script.communicate()
                self.fail("measure.sh treo theo cargo --no-run")
            self.assertEqual(script.returncode, 1)
            self.assertIn("LỖI biên dịch A (mã 124)", out)


if __name__ == "__main__":
    unittest.main()
