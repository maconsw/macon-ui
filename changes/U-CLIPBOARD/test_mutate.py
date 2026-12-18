"""Tự kiểm phần phân loại của mutate.py bằng dữ liệu giả (không chạy cargo; chỉ ghi tệp trong thư mục tạm).

    python3 changes/U-CLIPBOARD/test_mutate.py
"""

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import mutate  # noqa: E402
from mutate import ALIVE, CAUGHT, INFRA, NO_BUILD  # noqa: E402

OK = "test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s\n"
RED = "test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s\n"
BUILT = (0, "    Finished `test` profile [unoptimized] target(s) in 1.00s\n")


DEAD = "error: test failed, to rerun pass `--test clipboard`\n\nCaused by:\n  process didn't exit successfully (signal: 11, SIGSEGV)\n"


def verdict(build, lib=None, clipboard=None):
    """Kết luận của một lượt: bước biên dịch, rồi (mã thoát, log) của từng target (Codex uclip-r4: mỗi target một lệnh)."""
    return mutate.judge_build(build) or mutate.judge_tests({"lib": lib, "clipboard": clipboard})


class Classify(unittest.TestCase):
    def test_every_target_ok_is_alive(self):
        self.assertEqual(verdict(BUILT, (0, OK), (0, OK)), (ALIVE, []))

    def test_a_named_red_test_is_caught(self):
        lib = (101, "test a_down_press ... FAILED\ntest b::c ... ok\n" + RED)
        self.assertEqual(verdict(BUILT, lib, (0, OK)), (CAUGHT, ["a_down_press"]))

    def test_a_red_should_panic_test_is_caught_by_name(self):
        clipboard = (101, "test panics_in_debug - should panic ... FAILED\n" + RED)
        self.assertEqual(verdict(BUILT, (0, OK), clipboard), (CAUGHT, ["panics_in_debug"]))

    def test_red_names_are_unique_and_sorted(self):
        lib = (101, "test z ... FAILED\ntest a ... FAILED\n" + RED)
        clipboard = (101, "test z ... FAILED\n" + RED)
        self.assertEqual(verdict(BUILT, lib, clipboard), (CAUGHT, ["a", "z"]))

    def test_a_named_red_test_with_a_dead_target_is_not_caught(self):
        # Codex uclip-r1: một target đỏ có tên, target kia chết trước khi in tổng kết.
        got, details = verdict(BUILT, (101, "test a_down_press ... FAILED\n" + RED), (101, DEAD))
        self.assertEqual(got, INFRA)
        self.assertIn("clipboard: mã thoát 101, 0 tổng kết", details[0])
        self.assertIn("test đỏ: a_down_press", details)

    def test_two_summaries_of_one_target_with_the_other_target_dead_is_not_caught(self):
        # Codex uclip-r4: hai tổng kết đều của `--lib` (một FAILED có tên), `--test clipboard` chết trước khi in tổng kết:
        # đủ hai dòng `test result:` nếu đếm trên cả log, nhưng một target có hai tổng kết và target kia không có.
        lib = (101, "test a_down_press ... FAILED\n" + RED + OK)
        got, details = verdict(BUILT, lib, (101, DEAD))
        self.assertEqual(got, INFRA)
        self.assertIn("lib: mã thoát 101, 2 tổng kết (FAILED, ok)", details[0])
        self.assertIn("clipboard: mã thoát 101, 0 tổng kết", details[1])

    def test_a_target_with_two_summaries_is_not_caught_even_when_the_other_is_ok(self):
        lib = (101, OK + "test a_down_press ... FAILED\n" + RED)
        got, details = verdict(BUILT, lib, (0, OK))
        self.assertEqual(got, INFRA)
        self.assertIn("lib: mã thoát 101, 2 tổng kết", details[0])

    def test_a_named_red_test_with_exit_zero_is_not_caught(self):
        lib = (0, "test a_down_press ... FAILED\n" + RED)
        self.assertEqual(verdict(BUILT, lib, (0, OK))[0], INFRA)

    def test_a_red_summary_without_a_named_red_test_is_not_caught(self):
        self.assertEqual(verdict(BUILT, (101, RED), (0, OK))[0], INFRA)

    def test_a_build_timeout_is_an_infrastructure_error_not_caught(self):
        got, details = verdict((None, "quá 900 giây"))
        self.assertEqual(got, INFRA)
        self.assertIn("biên dịch", details[0])

    def test_a_test_timeout_is_an_infrastructure_error_not_caught(self):
        got, details = verdict(BUILT, (0, OK), (None, "quá 900 giây"))
        self.assertEqual(got, INFRA)
        self.assertIn("clipboard: quá 900 giây", details[0])

    def test_a_build_error_is_not_built(self):
        log = "error[E0308]: mismatched types\n  --> src/app.rs:1:1\nerror: could not compile `macon-ui`\n"
        self.assertEqual(verdict((101, log)), (NO_BUILD, ["error[E0308]: mismatched types", "error: could not compile `macon-ui`"]))

    def test_a_build_error_without_error_lines_still_reports_the_code(self):
        self.assertEqual(verdict((1, "")), (NO_BUILD, ["biên dịch: mã thoát 1"]))

    def test_one_target_ok_and_another_not_compiled_is_not_caught(self):
        # Ca của Codex uvlist-r1: một target in kết quả, target khác lỗi biên dịch, không test đỏ có tên.
        clipboard = (101, "error[E0425]: cannot find value `x`\nerror: could not compile `macon-ui` (test \"clipboard\")\n")
        got, details = verdict(BUILT, (0, OK), clipboard)
        self.assertEqual(got, INFRA)
        self.assertIn("clipboard: mã thoát 101, 0 tổng kết", details[0])
        self.assertIn("error[E0425]: cannot find value `x`", details)

    def test_a_crashed_test_process_without_a_named_red_test_is_not_caught(self):
        self.assertEqual(verdict(BUILT, (0, OK), (101, "test big ... \n" + DEAD))[0], INFRA)

    def test_a_missing_target_run_is_not_alive(self):
        self.assertEqual(mutate.judge_tests({"lib": (0, OK)})[0], INFRA)

    def test_exit_nonzero_with_an_ok_summary_is_not_alive(self):
        self.assertEqual(verdict(BUILT, (101, OK), (0, OK))[0], INFRA)

    def test_build_failure_wins_over_any_test_output(self):
        # Bước test không chạy khi biên dịch hỏng: kết luận chỉ từ bước biên dịch.
        self.assertEqual(verdict((101, "error: x\n"), (0, OK), (0, OK)), (NO_BUILD, ["error: x"]))

    def test_each_target_runs_alone_and_the_build_covers_all(self):
        self.assertEqual(mutate.TARGETS, {"lib": ["--lib"], "clipboard": ["--test", "clipboard"]})
        for args in mutate.TARGETS.values():
            self.assertTrue(set(args) <= set(mutate.BUILD))
        self.assertEqual(mutate.BUILD[-1], "--no-run")


class Call(unittest.TestCase):
    def test_a_timeout_returns_none_and_the_reason(self):
        code, log = mutate.call([sys.executable, "-c", "import time; time.sleep(10)"], timeout=0.5)
        self.assertIsNone(code)
        self.assertIn("quá", log)

    def test_a_missing_program_returns_none(self):
        code, log = mutate.call(["/khong/co/lenh-nay"])
        self.assertIsNone(code)
        self.assertIn("không chạy được", log)

    def test_output_and_code_are_returned(self):
        code, log = mutate.call([sys.executable, "-c", "import sys; print('a'); sys.exit(3)"])
        self.assertEqual((code, log.strip()), (3, "a"))


class Tally(unittest.TestCase):
    def test_all_caught_exits_zero(self):
        self.assertEqual(mutate.tally([CAUGHT, CAUGHT]), (0, 0, 0))

    def test_alive_and_not_built_are_not_caught(self):
        self.assertEqual(mutate.tally([CAUGHT, ALIVE, NO_BUILD]), (2, 0, 1))

    def test_infrastructure_errors_are_counted_apart_and_fail_the_run(self):
        self.assertEqual(mutate.tally([CAUGHT, INFRA]), (0, 1, 1))

    def test_no_mutant_is_not_a_pass(self):
        self.assertEqual(mutate.tally([])[2], 1)


class WithMutant(unittest.TestCase):
    """Codex uclip-r2: tệp được trả về đúng từng byte (kể cả CRLF), dù lượt chạy xong hay ném lỗi."""

    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = Path(self.dir.name) / "a.rs"
        self.original = "fn a() {\r\n    1\r\n}\r\n".encode("utf-8")
        self.path.write_bytes(self.original)

    def tearDown(self):
        self.dir.cleanup()

    def test_the_mutant_is_written_then_the_crlf_original_comes_back(self):
        seen = mutate.with_mutant({self.path: "fn a() {\n    2\n}\n"}, lambda: self.path.read_bytes())
        self.assertEqual(seen, b"fn a() {\n    2\n}\n")
        self.assertEqual(self.path.read_bytes(), self.original)

    def test_the_original_comes_back_when_the_run_raises(self):
        def boom():
            raise RuntimeError("giữa chừng")

        with self.assertRaises(RuntimeError):
            mutate.with_mutant({self.path: "x\n"}, boom)
        self.assertEqual(self.path.read_bytes(), self.original)


if __name__ == "__main__":
    unittest.main()
