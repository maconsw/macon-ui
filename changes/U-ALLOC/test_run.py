"""Test của run.py và kitlog.py (kit 3.4 mục 5): tar của `git archive` giải nén an toàn (từ chối symlink, link cứng, thiết bị,
đường tuyệt đối, `..`), đường ghi chỉ trong cây làm việc và không qua symlink, không ghi đè, không có lệnh xoá đệ quy trong kit,
và (chỉ Linux có `taskset`) chạy giả end-to-end: `cargo` giả in đúng dòng của tệp dò/bench (kể cả dòng `Running` của cargo), log
viết ra (có @plan, @stop reason) được probe.py / measure.py đọc; dừng sớm thì log bị từ chối; kit hay tệp dò đổi sau `prepare`
thì `probe` từ chối chạy.
"""

import hashlib
import io
import json
import os
import re
import shutil
import sys
import tarfile
import tempfile
import unittest

import kitlog
import measure
import probe
import run
from kitlog import PathError

sys.stdout.reconfigure(encoding="utf-8")
HERE = os.path.dirname(os.path.abspath(__file__))
SHA = "1234567890abcdef1234567890abcdef12345678"


def make_tar(path, members, comment=SHA):
    """members: [(tên, loại, nội dung/đích)]; loại: file, dir, sym, hard, dev."""
    with tarfile.open(path, "w", format=tarfile.PAX_FORMAT, pax_headers={"comment": comment} if comment else {}) as tf:
        for name, kind, data in members:
            info = tarfile.TarInfo(name)
            if kind == "file":
                info.size = len(data)
                tf.addfile(info, io.BytesIO(data))
                continue
            info.type = {"dir": tarfile.DIRTYPE, "sym": tarfile.SYMTYPE, "hard": tarfile.LNKTYPE, "dev": tarfile.CHRTYPE}[kind]
            if kind in ("sym", "hard"):
                info.linkname = data
            tf.addfile(info)


class Tmp(unittest.TestCase):
    # Thư mục tạm (vài KB) để lại trong thư mục tạm của hệ thống: kit không có lệnh xoá nào, kể cả trong test.
    def setUp(self):
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix="ualloc-test-"))


class Extract(Tmp):
    def tree(self):
        dest = os.path.join(self.dir, "t")
        os.mkdir(dest)
        return dest

    def test_good_archive(self):
        tar = os.path.join(self.dir, "a.tar")
        make_tar(tar, [("crates", "dir", None), ("crates/x.rs", "file", b"fn main() {}\n"), ("run.sh", "file", b"#!/bin/sh\n")])
        dest = self.tree()
        self.assertEqual(run.extract(tar, dest), SHA)
        with open(os.path.join(dest, "crates", "x.rs"), "rb") as f:
            self.assertEqual(f.read(), b"fn main() {}\n")

    def test_bad_archives_rejected(self):
        bad = [
            [("link", "sym", "/etc/passwd")],
            [("hard", "hard", "crates/x.rs")],
            [("../escape", "file", b"x")],
            [("/abs", "file", b"x")],
            [("dev", "dev", None)],
            [("a/../../b", "file", b"x")],
        ]
        for k, members in enumerate(bad):
            tar = os.path.join(self.dir, f"bad{k}.tar")
            make_tar(tar, members)
            dest = os.path.join(self.dir, f"t{k}")
            os.mkdir(dest)
            with self.assertRaises(PathError, msg=str(members)):
                run.extract(tar, dest)

    def test_archive_without_commit_rejected(self):
        tar = os.path.join(self.dir, "n.tar")
        make_tar(tar, [("x", "file", b"x")], comment=None)
        with self.assertRaises(PathError):
            run.extract(tar, self.tree())

    def test_file_over_existing_rejected(self):
        tar = os.path.join(self.dir, "d.tar")
        make_tar(tar, [("x", "file", b"1"), ("x", "file", b"2")])
        with self.assertRaises(FileExistsError):
            run.extract(tar, self.tree())


class Paths(Tmp):
    def test_inside_rejects_escape(self):
        for path in ("../x", "/etc/passwd", ".", "a/../../x"):
            with self.assertRaises(PathError, msg=path):
                kitlog.inside(self.dir, path)
        self.assertEqual(kitlog.inside(self.dir, "a/b"), os.path.join(self.dir, "a", "b"))

    def test_create_new_never_overwrites(self):
        with kitlog.create_new(self.dir, "log") as f:
            f.write("x\n")
        with self.assertRaises(FileExistsError):
            kitlog.create_new(self.dir, "log")

    def test_symlinks_rejected(self):
        target = os.path.join(self.dir, "real")
        os.mkdir(target)
        link = os.path.join(self.dir, "link")
        try:
            os.symlink(target, link, target_is_directory=True)
        except (OSError, NotImplementedError):
            self.skipTest("không tạo được symlink trên máy này")
        with self.assertRaises(PathError):
            kitlog.inside(self.dir, "link/x")
        with self.assertRaises(PathError):
            kitlog.real_dir(link)
        with self.assertRaises(PathError):
            kitlog.create_new(self.dir, "link")
        with self.assertRaises(PathError):
            run.no_links(self.dir)


class KitSource(unittest.TestCase):
    def test_no_recursive_delete_in_kit(self):
        bad = re.compile("|".join([r"rm\s+-[a-zA-Z]*[rR]", "rm" + "tree", "remove" + "dirs", r"rm\s+--recursive", "rm" + "dir"]))
        for rel in kitlog.kit_files(HERE):
            with open(os.path.join(HERE, rel), encoding="utf-8") as f:
                for n, line in enumerate(f, 1):
                    self.assertIsNone(bad.search(line), f"{rel}:{n}: {line.strip()}")

    def test_kit_hash_ignores_crlf_and_covers_files(self):
        files = kitlog.kit_files(HERE)
        for need in ("run.py", "probe.py", "measure.py", "kitlog.py", "probe.sh", "measure.sh", "probe/alloc_probe_flat.rs",
                     "probe/alloc_probe_scenes.rs", "probe/ualloc_common/mod.rs"):
            self.assertIn(need, files)
        self.assertRegex(kitlog.kit_hash(HERE), r"^[0-9a-f]{64}$")

    def test_ext_load_never_writes_negative_zero(self):
        # tải_ngoài âm rất nhỏ (Δbusy làm tròn theo jiffies) từng ra `-0.000`, dạng measure.py từ chối: cả lượt ms bị bỏ.
        for x, text in ((-0.0004, "0.000"), (-0.0, "0.000"), (0.0004, "0.000"), (-0.0006, "-0.001"), (1.0494, "1.049")):
            self.assertEqual(run.fmt_load(x), text)
            measure.signed_decimal(run.fmt_load(x), "ext")

    def test_dump_line_hashed(self):
        line = "UALLOC dump scene=flat_paint i=3 DisplayList { primitives: [] }"
        out = run.dump_line(line)
        self.assertRegex(out, r"^UALLOC hash scene=flat_paint i=3 sha256=[0-9a-f]{64} len=30$")
        self.assertEqual(run.dump_line("test x ... ok"), "test x ... ok")

    def test_probe_order_alternates_and_keeps_c_on_flat(self):
        order = run.probe_order(["A", "B", "C"], ["flat_paint", "keyed_paint"], 3)
        self.assertEqual(order[:3], [(x, "alloc_probe_flat:sizes") for x in "ABC"])
        flat = [l for l, t in order if t.endswith(":flat_paint")]
        self.assertEqual(flat, list("ABCCBAABC"))
        keyed = [l for l, t in order if t.endswith(":keyed_paint")]
        self.assertEqual(keyed, list("ABBAAB"))


FAKE_CARGO = r'''#!/usr/bin/env python3
import os, sys
args = sys.argv[1:]
if "--no-run" in args:
    sys.exit(0)
test = args[args.index("--test") + 1]
target = os.environ["CARGO_TARGET_DIR"]
label = target.rsplit("probe-", 1)[-1]
if os.environ.get("FAKE_FAIL") == label:
    sys.exit(101)
if test in ("alloc_probe_flat", "alloc_probe_scenes"):
    print("    Finished `release` profile [optimized] target(s) in 0.14s")
    print(f"     Running tests/{test}.rs ({target}/release/deps/{test}-2d6046fe554cbede)")
print("running 1 test")
print(f"test {args[-1]} ... ", end="", flush=True)
if test in ("alloc_probe_flat", "alloc_probe_scenes"):
    name = args[-1]
    print()
    if name == "sizes":
        print("UALLOC sizes Primitive=112 TextPrimitive=112 RectPrimitive=88 TextStyle=40 ClipGroup=32 DisplayList=40 Step=16")
    else:
        import json
        info = json.loads(os.environ["FAKE_SCENES"])[name]
        mode = os.environ["UALLOC_MODE"]
        print(f"UALLOC scene name={name} n={info[0]} warmup=10 frames=100 mode={mode}")
        for i in range(100):
            if mode == "dump":
                print(f"UALLOC dump scene={name} i={i} DisplayList {{ x: {i % 3} }}")
            drop = " dropflt=5" if info[1] else ""
            alloc = 9999 + json.loads(os.environ["FAKE_CONST"])[label]
            flt, peak = json.loads(os.environ["FAKE_FLT"])[label]
            print(f"UALLOC frame scene={name} i={i} views={info[2]} alloc={alloc} zalloc=0 realloc=38 dealloc=3 bytes=4000000 "
                  f"peak={peak} live=0 minflt={flt}{drop} T=9999 L=14999 G=0")
        print(f"UALLOC end scene={name}")
elif test == "bench_rebuild":
    print("bench_rebuild: N=10000, 100 khung/loại sau 10 khung khởi động (thời gian handle(RedrawRequested))")
    for s in ("Flat", "Keyed"):
        for c in ("paint", "rebuild_same", "rebuild_churn"):
            print(f"{s}\t{c}\tp50=3.500 ms\tp95=3.900 ms")
else:
    for c in ("unchanged", "scroll", "rebuild_labels"):
        print(f"bench {c} (6004 nodes, one frame per sample): p50 1.234567ms p95 1.345671ms p99 1.456781ms")
print("ok")
print("")
print("test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.01s")
'''


@unittest.skipUnless(sys.platform.startswith("linux") and shutil.which("taskset") and shutil.which("patch"), "cần Linux có taskset, patch")
class EndToEnd(Tmp):
    def setUp(self):
        super().setUp()
        self.bin = os.path.join(self.dir, "bin")
        os.mkdir(self.bin)
        for name, text in (("cargo", FAKE_CARGO), ("rustc", "#!/bin/sh\necho 'rustc 1.96.0 (giả)'\n")):
            path = os.path.join(self.bin, name)
            with open(path, "w") as f:
                f.write(text)
            os.chmod(path, 0o755)
        self.env = dict(os.environ)
        os.environ["PATH"] = self.bin + os.pathsep + os.environ["PATH"]
        os.environ["FAKE_SCENES"] = json.dumps({s: [n, d, v] for s, (_f, n, v, d) in probe.SCENE.items()})
        os.environ["FAKE_CONST"] = json.dumps({"A": 4, "B": 2})
        os.environ["FAKE_FLT"] = json.dumps({"A": [791, 3764089], "B": [0, 2191033]})
        self.work = os.path.join(self.dir, "work")
        os.mkdir(self.work)
        self.tar = os.path.join(self.dir, "main.tar")
        bench = b"const SAMPLES: usize = 400;\n"
        make_tar(self.tar, [("crates/macon-ui/tests/bench_list_frames.rs", "file", bench), ("crates/macon-ui/src/painter.rs", "file", b"a\n")])
        self.patch = os.path.join(self.dir, "p.patch")
        with open(self.patch, "w") as f:
            f.write("--- a/crates/macon-ui/src/painter.rs\n+++ b/crates/macon-ui/src/painter.rs\n@@ -1 +1 @@\n-a\n+b\n")
        self.saved = (run.wait_quiet, run.calibrate, run.time.sleep)
        run.wait_quiet = lambda limit, max_wait: True
        run.calibrate = lambda seconds=20: ["0.010", "1.010", "2.010"]
        run.time.sleep = lambda s: None

    def tearDown(self):
        run.wait_quiet, run.calibrate, run.time.sleep = self.saved
        os.environ.clear()
        os.environ.update(self.env)

    def prepare(self):
        run.main(["prepare", "--work", self.work, "--kind", "probe", "--tree", f"A={self.tar}", "--tree", f"B={self.tar}+{self.patch}"])
        with open(self.patch, "rb") as f:
            self.reg = ({"A": SHA, "B": SHA}, kitlog.kit_hash(HERE), {"A": 4, "B": 2}, {"A": "-", "B": hashlib.sha256(f.read()).hexdigest()})
        return run.read_manifest(self.work, "probe")

    def test_probe_session_reads_back(self):
        trees = self.prepare()
        with open(os.path.join(trees["B"]["path"], "crates/macon-ui/src/painter.rs")) as f:
            self.assertEqual(f.read(), "b\n")
        self.assertTrue(os.path.isfile(os.path.join(trees["A"]["path"], "crates/macon-ui/tests/ualloc_common/mod.rs")))
        run.main(["probe", "--work", self.work, "--log", "a.log", "--labels", "A", "--scenes", "flat_paint,list_scroll", "--procs", "3"])
        run.main(["probe", "--work", self.work, "--log", "b.log", "--labels", "B", "--scenes", "flat_paint", "--procs", "3", "--mode", "dump"])
        sha, kit, const, patch = self.reg
        logs = [probe.parse(os.path.join(self.work, "a.log"))]
        probe.check(logs, {"A": SHA}, kit, {"A": 4}, {"A": "-"})
        self.assertEqual(len(logs[0].runs), 1 + 6)
        self.assertEqual((logs[0].plan.labels, logs[0].plan.scenes, logs[0].plan.procs), (["A"], ["flat_paint", "list_scroll"], 3))
        # Đúng theo kế hoạch của nó, nhưng thiếu cảnh và thiếu B: không kết luận nào.
        with self.assertRaises(kitlog.LogError):
            probe.gate(logs, "A", "B")
        dump = probe.parse(os.path.join(self.work, "b.log"))
        self.assertEqual(len(dump.runs[1].hashes), 100)
        # Hai log khác chế độ là hai kết luận khác nhau: gộp thì bị từ chối (cấu hình khác).
        with self.assertRaises(kitlog.LogError):
            probe.check(logs + [dump], sha, kit, const, patch)
        with self.assertRaises(FileExistsError):
            run.main(["probe", "--work", self.work, "--log", "a.log", "--labels", "A", "--scenes", "flat_paint", "--procs", "1"])

    def test_full_probe_session_gives_conclusion(self):
        self.prepare()
        run.main(["probe", "--work", self.work, "--log", "all.log", "--procs", "3"])
        logs = probe.check([probe.parse(os.path.join(self.work, "all.log"))], *self.reg)
        self.assertEqual(len(logs[0].runs), 2 + 2 * 3 * len(probe.SCENE))
        self.assertEqual(probe.gate(logs, "A", "B")[0], "TIẾP TỤC")
        self.assertEqual(probe.verdict(logs, "A", "B")[0], "ĐẠT")

    def test_early_stop_marked_and_rejected(self):
        self.prepare()
        calls = []
        run.wait_quiet = lambda limit, max_wait: calls.append(1) or len(calls) < 4
        with self.assertRaises(SystemExit) as stop:
            run.main(["probe", "--work", self.work, "--log", "load.log", "--procs", "3"])
        self.assertEqual(stop.exception.code, 3)
        with open(os.path.join(self.work, "load.log"), encoding="utf-8") as f:
            self.assertTrue(f.read().endswith("@stop runs=3 reason=load\n"))
        with self.assertRaises(kitlog.LogError):
            probe.parse(os.path.join(self.work, "load.log"))
        run.wait_quiet = lambda limit, max_wait: True
        os.environ["FAKE_FAIL"] = "B"
        with self.assertRaises(SystemExit):
            run.main(["probe", "--work", self.work, "--log", "err.log", "--procs", "3"])
        with open(os.path.join(self.work, "err.log"), encoding="utf-8") as f:
            self.assertTrue(f.read().endswith("@stop runs=2 reason=error\n"))

    def test_probe_refuses_when_kit_or_probe_file_changed(self):
        trees = self.prepare()
        saved = run.kitlog.kit_hash
        run.kitlog.kit_hash = lambda root: "0" * 64
        try:
            with self.assertRaises(SystemExit):
                run.main(["probe", "--work", self.work, "--log", "k.log", "--procs", "1"])
        finally:
            run.kitlog.kit_hash = saved
        with open(os.path.join(trees["B"]["path"], "crates/macon-ui/tests/alloc_probe_flat.rs"), "ab") as f:
            f.write("// sửa sau prepare\n".encode())
        with self.assertRaises(SystemExit):
            run.main(["probe", "--work", self.work, "--log", "f.log", "--procs", "1"])
        self.assertFalse(os.path.exists(os.path.join(self.work, "f.log")))

    def test_timing_pass_reads_back(self):
        run.main(["prepare", "--work", self.work, "--kind", "timing", "--tree", f"A={self.tar}", "--tree", f"B={self.tar}"])
        for p in (1, 2):
            run.main(["timing", "--work", self.work, "--log", f"p{p}.log", "--pass", str(p), "--rounds", "3"])
        passes = measure.load([os.path.join(self.work, f"p{p}.log") for p in (1, 2)], {"A": SHA, "B": SHA}, kitlog.kit_hash(HERE),
                              {"A": "-", "B": "-"})
        self.assertEqual([len(p.rounds) for p in passes], [3, 3])
        out, overall = measure.conclude(passes)
        self.assertEqual(overall, "CHƯA ĐỦ DỮ LIỆU")  # 3 vòng < 12


if __name__ == "__main__":
    unittest.main()
