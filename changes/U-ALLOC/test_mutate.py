"""Tự kiểm mutate.py (không chạy cargo, không sửa tệp nào của repo).

    python3 test_mutate.py
"""

import io
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from contextlib import redirect_stdout
from types import SimpleNamespace
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import kitlog  # noqa: E402
import mutate  # noqa: E402
from mutate import ALIVE, CAUGHT, INFRA, NO_BUILD  # noqa: E402

OK = "test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s\n"
RED = "test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s\n"
BUILT = (0, "    Finished `test` profile [unoptimized] target(s) in 1.00s\n")
N = mutate.TARGETS
HAVE_REPO = os.path.isfile(os.path.join(mutate.REPO, "Cargo.toml"))


def verdict(build, tests=None):
    return mutate.judge_build(build) or mutate.judge_tests(tests)


class Classify(unittest.TestCase):
    def test_every_target_ok_is_alive(self):
        self.assertEqual(verdict(BUILT, (0, OK * N)), (ALIVE, []))

    def test_a_named_red_test_is_caught(self):
        log = OK + "test paint::alloc_oracle::random_trees_paint_like_the_legacy_copy ... FAILED\ntest b ... ok\n" + RED
        self.assertEqual(verdict(BUILT, (101, log + OK * (N - 2))),
                         (CAUGHT, ["paint::alloc_oracle::random_trees_paint_like_the_legacy_copy"]))

    def test_a_red_should_panic_test_is_caught_by_name(self):
        log = "test panics_in_debug - should panic ... FAILED\n" + RED + OK * (N - 1)
        self.assertEqual(verdict(BUILT, (101, log)), (CAUGHT, ["panics_in_debug"]))

    def test_red_names_are_unique_and_sorted(self):
        log = "test z ... FAILED\ntest a ... FAILED\n" + RED + "test z ... FAILED\n" + RED + OK * (N - 2)
        self.assertEqual(verdict(BUILT, (101, log)), (CAUGHT, ["a", "z"]))

    def test_timeouts_are_infrastructure_errors(self):
        got, details = verdict((None, "quá 1800 giây"))
        self.assertEqual(got, INFRA)
        self.assertIn("biên dịch", details[0])
        self.assertEqual(verdict(BUILT, (None, "quá 1200 giây"))[0], INFRA)

    def test_a_build_error_is_not_built(self):
        log = "error[E0308]: mismatched types\n  --> src/paint.rs:1:1\nerror: could not compile `macon-ui`\n"
        self.assertEqual(verdict((101, log)), (NO_BUILD, ["error[E0308]: mismatched types", "error: could not compile `macon-ui`"]))
        self.assertEqual(verdict((1, "")), (NO_BUILD, ["biên dịch: mã thoát 1"]))

    def test_a_missing_or_crashed_target_is_not_caught(self):
        log = OK + "error[E0425]: cannot find value `x`\nerror: could not compile `macon-ui` (test \"paint\")\n"
        got, details = verdict(BUILT, (101, log))
        self.assertEqual(got, INFRA)
        self.assertIn(f"1/{N}", details[0])
        crash = OK + "test big ... \nerror: test failed\n\nCaused by:\n  process didn't exit successfully (signal: 11, SIGSEGV)\n"
        self.assertEqual(verdict(BUILT, (101, crash))[0], INFRA)

    def test_exit_codes_and_target_counts_must_agree_for_alive(self):
        self.assertEqual(verdict(BUILT, (0, OK * (N - 1)))[0], INFRA)
        self.assertEqual(verdict(BUILT, (101, OK * N))[0], INFRA)

    def test_build_failure_wins_over_any_test_output(self):
        self.assertEqual(verdict((101, "error: x\n"), (0, OK * N)), (NO_BUILD, ["error: x"]))

    def test_suite_runs_the_lib_and_every_listed_target_without_offscreen(self):
        self.assertEqual(mutate.TEST_RUN.count("--test"), len(mutate.TEST_TARGETS))
        self.assertIn("--lib", mutate.TEST_RUN)
        self.assertEqual(mutate.TEST_RUN[-3:], ["--", "--skip", "offscreen_"])
        self.assertEqual(mutate.BUILD[-1], "--no-run")


class Tally(unittest.TestCase):
    def test_all_caught_exits_zero(self):
        self.assertEqual(mutate.tally([("M1", CAUGHT), ("M2", CAUGHT)]), (0, 0, 0))

    def test_alive_and_not_built_are_not_caught(self):
        self.assertEqual(mutate.tally([("M1", CAUGHT), ("M2", ALIVE), ("M3", NO_BUILD)]), (2, 0, 1))

    def test_probe_only_mutant_alive_in_tests_is_left_to_the_probe(self):
        self.assertEqual(mutate.tally([("M1", CAUGHT), ("M15", ALIVE)]), (0, 0, 0))
        self.assertEqual(mutate.tally([("M15", INFRA)]), (0, 1, 1))
        self.assertEqual(mutate.tally([("M16", ALIVE)]), (1, 0, 1))

    def test_infrastructure_errors_fail_the_run(self):
        self.assertEqual(mutate.tally([("M1", CAUGHT), ("M2", INFRA)]), (0, 1, 1))

    def test_no_mutant_is_not_a_pass(self):
        self.assertEqual(mutate.tally([])[2], 1)


class Mutants(unittest.TestCase):
    def test_plan_list(self):
        self.assertEqual(list(mutate.MUTANTS), [f"M{i}" for i in range(1, 19)])
        self.assertEqual(mutate.PROBE, ["M15", "M16", "M17", "M18"])
        self.assertLessEqual(mutate.PROBE_ONLY, set(mutate.PROBE))

    @unittest.skipUnless(HAVE_REPO, "cần mã nguồn của repo")
    def test_every_edit_matches_once_and_changes_the_file(self):
        for name, (_, edits) in mutate.MUTANTS.items():
            changes = mutate.edited(edits)
            for file, (old, new) in changes.items():
                self.assertNotEqual(old, new, f"{name} {file}")
                self.assertEqual(old, mutate.read(mutate.REPO, file), f"{name}: bản cũ phải là tệp của repo")

    def test_an_edit_that_does_not_match_once_stops(self):
        with tempfile.TemporaryDirectory() as root:
            os.makedirs(os.path.join(root, mutate.SRC))
            with open(os.path.join(root, mutate.SRC, "x.rs"), "w", encoding="utf-8", newline="\n") as f:
                f.write("a\na\nb\n")
            with self.assertRaises(SystemExit):
                mutate.edited([("x.rs", "a\n", "c\n")], root)
            with self.assertRaises(SystemExit):
                mutate.edited([("x.rs", "z\n", "c\n")], root)
            # Đoạn sau thấy kết quả của đoạn trước trong cùng đột biến; bản cũ vẫn là tệp gốc.
            self.assertEqual(mutate.edited([("x.rs", "b\n", "d\n"), ("x.rs", "d\n", "e\n")], root),
                             {"x.rs": ("a\na\nb\n", "a\na\ne\n")})


@unittest.skipUnless(shutil.which("patch"), "cần lệnh patch")
class Patches(unittest.TestCase):
    @unittest.skipUnless(HAVE_REPO, "cần mã nguồn của repo")
    def test_each_patch_applies_with_p1_and_gives_the_mutant(self):
        with tempfile.TemporaryDirectory() as tmp:
            for name, (_, edits) in mutate.MUTANTS.items():
                changes = mutate.edited(edits)
                root = os.path.join(tmp, name)
                for file, (old, _) in changes.items():
                    os.makedirs(os.path.dirname(os.path.join(root, mutate.SRC, file)), exist_ok=True)
                    mutate.write(root, file, old)
                patch = os.path.join(tmp, f"{name}.patch")
                with open(patch, "w", encoding="utf-8", newline="\n") as f:
                    f.write(mutate.patch_text(changes))
                subprocess.run(["patch", "-p1", "--batch", "--forward", "-d", root, "-i", patch], check=True,
                               capture_output=True)
                for file, (_, new) in changes.items():
                    self.assertEqual(mutate.read(root, file), new, f"{name} {file}")

    def test_write_patches_never_overwrites(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = os.path.realpath(tmp)
            with mock.patch.object(mutate, "patch_text", return_value="--- a/x\n"), \
                    mock.patch.object(mutate, "edited", return_value={}):
                paths = mutate.write_patches(["M1"], out)
                self.assertTrue(os.path.isfile(paths["M1"]))
                with self.assertRaises(FileExistsError):
                    mutate.write_patches(["M1"], out)


def frame(alloc, realloc, peak, t=9999, l=14999):
    return {"alloc": alloc, "realloc": realloc, "peak": peak, "T": t, "L": l}


GOOD = frame(10001, 12, 2_191_033)


def probe_log(frames_by_label, regs):
    runs = []
    for label, frames in frames_by_label.items():
        runs.append(SimpleNamespace(label=label, scene=None, frames={}))
        runs.append(SimpleNamespace(label=label, scene="flat_paint", frames=dict(enumerate(frames))))
    return SimpleNamespace(regs=regs, runs=runs)


SHA = "a" * 40


class Probe(unittest.TestCase):
    def test_budget_b3_keys(self):
        self.assertEqual(mutate.budget_b3([GOOD] * 100), [])
        self.assertEqual(mutate.probe.ceil_log2(14999), 14)
        over = mutate.budget_b3([frame(10002, 12, 1)] * 3)
        self.assertEqual(len(over), 1)
        self.assertIn("alloc 10002 > T + 2 = 10001", over[0])
        self.assertIn("realloc 17 > ⌈log2 L⌉ + 2 = 16", mutate.budget_b3([frame(10001, 17, 1)])[0])
        self.assertEqual(mutate.budget_b3([frame(10001, 16, 2_258_453)]), [])  # biên: 0,6 × 3.764.089 = 2.258.453,4
        self.assertIn("peak", mutate.budget_b3([frame(10001, 16, 2_258_454)])[0])

    def test_peak_is_the_median_over_frames(self):
        frames = [frame(10001, 12, 9_000_000)] + [GOOD] * 2
        self.assertEqual(mutate.budget_b3(frames), [])
        self.assertIn("peak", mutate.budget_b3([frame(10001, 12, 9_000_000)] * 2 + [GOOD])[0])

    def test_verdicts(self):
        regs = {"B": (SHA, "-"), "P": (SHA, "1" * 64), "Q": (SHA, "2" * 64)}
        patches = {k: v[1] for k, v in regs.items()}
        log = probe_log({"B": [GOOD] * 5, "P": [frame(15001, 12, 1)] * 5, "Q": [GOOD] * 5}, regs)
        got = mutate.judge_probe(log, ["B", "P", "Q"], SHA, patches)
        self.assertEqual([(lab, v) for lab, v, _ in got], [("B", ALIVE), ("P", CAUGHT), ("Q", ALIVE)])
        self.assertIn("alloc=15001", got[1][2][0])

    def test_base_over_budget_is_an_infrastructure_error(self):
        regs = {"B": (SHA, "-"), "P": (SHA, "1" * 64)}
        log = probe_log({"B": [frame(10003, 38, 3_764_089)], "P": [frame(20000, 12, 1)]}, regs)
        got = mutate.judge_probe(log, ["B", "P"], SHA, {k: v[1] for k, v in regs.items()})
        self.assertEqual(got[0][1], INFRA)

    def test_registration_must_match(self):
        regs = {"B": (SHA, "-"), "P": (SHA, "1" * 64)}
        log = probe_log({"B": [GOOD], "P": [GOOD]}, regs)
        with self.assertRaises(kitlog.LogError):
            mutate.judge_probe(log, ["B", "P"], "b" * 40, {"B": "-", "P": "1" * 64})
        with self.assertRaises(kitlog.LogError):
            mutate.judge_probe(log, ["B", "P"], SHA, {"B": "-", "P": "3" * 64})
        with self.assertRaises(kitlog.LogError):
            mutate.judge_probe(log, ["B", "Q"], SHA, {"B": "-", "Q": "1" * 64})

    def test_a_label_needs_exactly_one_flat_paint_run(self):
        regs = {"B": (SHA, "-"), "P": (SHA, "1" * 64)}
        log = probe_log({"B": [GOOD], "P": [GOOD]}, regs)
        log.runs = [r for r in log.runs if not (r.label == "P" and r.scene)]
        with self.assertRaises(kitlog.LogError):
            mutate.judge_probe(log, ["B", "P"], SHA, {"B": "-", "P": "1" * 64})


class Trees(unittest.TestCase):
    def setUp(self):
        self.tmp = os.path.realpath(tempfile.mkdtemp(prefix="ualloc-test-mut-"))
        self.repo = os.path.join(self.tmp, "repo")
        src = os.path.join(self.repo, mutate.SRC)
        os.makedirs(src)
        for name, text in (("painter.rs", "p\n"), ("paint.rs", "q\n")):
            with open(os.path.join(src, name), "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
        for junk in (".git/HEAD", "target/debug/x", "changes/__pycache__/y.pyc"):
            os.makedirs(os.path.dirname(os.path.join(self.repo, junk)), exist_ok=True)
            open(os.path.join(self.repo, junk), "w").close()
        self.dest = os.path.join(self.tmp, "dest")
        os.mkdir(self.dest)
        self.patcher = mock.patch.object(mutate, "REPO", self.repo)
        self.patcher.start()

    def tearDown(self):
        self.patcher.stop()

    def test_copy_skips_git_and_target(self):
        root = mutate.copy_tree(self.dest)
        self.assertTrue(root.startswith(self.dest))
        self.assertEqual(mutate.read(root, "painter.rs"), "p\n")
        for junk in (".git", "target", "changes/__pycache__"):
            self.assertFalse(os.path.exists(os.path.join(root, junk)), junk)

    def test_dest_inside_repo_is_refused(self):
        with self.assertRaises(SystemExit):
            mutate.outside_repo(os.path.join(self.repo, "changes"), "--dest")
        self.assertEqual(mutate.outside_repo(self.dest, "--dest"), self.dest)

    def test_tests_edit_only_the_copy_and_restore_it(self):
        mutants = {"M1": ("một", [("painter.rs", "p\n", "P\n")]), "M2": ("hai", [("paint.rs", "q\n", "Q\n")])}
        seen = []

        def suite(root):
            text = mutate.read(root, "painter.rs") + mutate.read(root, "paint.rs")
            seen.append(text)
            self.assertEqual(mutate.read(self.repo, "painter.rs") + mutate.read(self.repo, "paint.rs"), "p\nq\n")
            return (ALIVE, []) if text == "p\nq\n" else (CAUGHT, ["t"])

        with mock.patch.object(mutate, "MUTANTS", mutants), mock.patch.object(mutate, "run_suite", suite), \
                redirect_stdout(io.StringIO()) as out:
            code = mutate.cmd_tests(["M1", "M2"], self.dest)
        self.assertEqual(code, 0, out.getvalue())
        self.assertEqual(seen, ["p\nq\n", "P\nq\n", "p\nQ\n"])
        self.assertIn("M1 | một | BỊ BẮT | 1 | t", out.getvalue())

    def test_a_red_base_stops_before_any_mutant(self):
        mutants = {"M1": ("một", [("painter.rs", "p\n", "P\n")])}
        calls = []

        def suite(root):
            calls.append(root)
            return CAUGHT, ["đỏ sẵn"]

        with mock.patch.object(mutate, "MUTANTS", mutants), mock.patch.object(mutate, "run_suite", suite), \
                redirect_stdout(io.StringIO()):
            self.assertEqual(mutate.cmd_tests(["M1"], self.dest), 1)
        self.assertEqual(len(calls), 1)

    def test_tar_must_be_a_git_archive_of_this_tree(self):
        def make(name, painter, comment=SHA):
            path = os.path.join(self.tmp, name)
            with tarfile.open(path, "w", format=tarfile.PAX_FORMAT, pax_headers={"comment": comment} if comment else {}) as tf:
                for rel, data in ((f"{mutate.SRC}/painter.rs", painter), (f"{mutate.SRC}/paint.rs", b"q\n")):
                    info = tarfile.TarInfo(rel)
                    info.size = len(data)
                    tf.addfile(info, io.BytesIO(data))
            return path

        mutants = {"M1": ("một", [("painter.rs", "p\n", "P\n")])}
        with mock.patch.object(mutate, "MUTANTS", mutants):
            self.assertEqual(mutate.tar_matches_repo(make("good.tar", b"p\n"), ["M1"]), SHA)
            with self.assertRaises(SystemExit):
                mutate.tar_matches_repo(make("other.tar", b"P\n"), ["M1"])
            with self.assertRaises(SystemExit):
                mutate.tar_matches_repo(make("nosha.tar", b"p\n", comment=None), ["M1"])


@unittest.skipUnless(sys.platform.startswith("linux"), "run.run_process dùng nhóm tiến trình: chỉ Linux")
class Call(unittest.TestCase):
    def test_a_timeout_returns_none_and_the_reason(self):
        code, log = mutate.call([sys.executable, "-c", "import time; time.sleep(10)"], ".", 0.5)
        self.assertIsNone(code)
        self.assertIn("quá", log)

    def test_a_missing_program_returns_none(self):
        code, log = mutate.call(["/khong/co/lenh-nay"], ".", 5)
        self.assertIsNone(code)
        self.assertIn("không chạy được", log)

    def test_output_and_code_are_returned(self):
        code, log = mutate.call([sys.executable, "-c", "import sys; print('a'); sys.exit(3)"], ".", 5)
        self.assertEqual((code, log.strip()), (3, "a"))


if __name__ == "__main__":
    unittest.main()
