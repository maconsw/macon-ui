"""Test của anonymize.py (ualloc-b0-fix2): chỉ chuỗi `/home/<tên>` đổi; băm `@end` của log tệp dò tính lại sau khi kiểm băm gốc;
đổi ngoài dòng `Running` bị từ chối; tar giữ thứ tự và siêu dữ liệu, ra cùng byte mỗi lần; chỉ ghi vào thư mục MỚI. Và bằng chứng
đã commit (`b0/b0-logs.tar.gz`, `b0/b0-console.txt`) không còn tên nhà nào, tám log v0 đúng là tám băm của `probe.V0_LOGS`.
"""

import gzip
import hashlib
import io
import os
import re
import sys
import tarfile
import tempfile
import unittest
from contextlib import redirect_stdout

import anonymize
import probe
from kitlog import LogError, digest

sys.stdout.reconfigure(encoding="utf-8")
HERE = os.path.dirname(os.path.abspath(__file__))
B0 = os.path.join(HERE, "b0")
PRIVATE = "/home/alice/macon-build/run/work"


def probe_log(home=PRIVATE, ualloc_extra=""):
    body = ["    Finished `release` profile [optimized] target(s) in 0.14s",
            f"     Running tests/alloc_probe_flat.rs ({home}/target/probe-A/release/deps/alloc_probe_flat-2d6046fe554cbede)",
            "",
            f"UALLOC sizes Primitive=112{ualloc_extra}",
            "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 5 filtered out; finished in 0.00s"]
    head = ["#U-ALLOC probe v1", "@kit sha256=" + "a" * 64,
            "@config host=h cpu=5 rustc=r glibc=2.35 thp=madvise rustflags=--cap-lints=warn mode=count env=-",
            "@reg label=A sha=" + "1" * 40 + " patch=-", "@session id=" + "b" * 32,
            "@run seq=1 label=A test=alloc_probe_flat:sizes proc=1 load=0.5 t=1"]
    return "\n".join(head + body + [f"@end seq=1 exit=0 load=0.5 sha256={digest(body)}", "@stop runs=1"]) + "\n"


def lines_of(text):
    return text[:-1].split("\n")


class Text(unittest.TestCase):
    def test_only_home_path_changes(self):
        text = f"a {PRIVATE}/x\n/home/USER/y \"/home/\" /homex/alice\n/home/bob\n\"/home/.cargo/config.toml\"\n"
        new, changed, ends = anonymize.anonymize_text(text.encode(), "t")
        self.assertEqual(new.decode(), "a /home/USER/macon-build/run/work/x\n/home/USER/y \"/home/\" /homex/alice\n/home/USER\n"
                                       "\"/home/.cargo/config.toml\"\n")
        self.assertEqual((changed, ends), (2, 0))

    def test_probe_log_end_rehashed(self):
        old = probe_log()
        new, changed, ends = anonymize.anonymize_text(old.encode(), "l")
        new = new.decode()
        self.assertEqual((changed, ends), (1, 1))
        self.assertEqual(new.replace("/home/USER/", "/home/alice/").split("sha256=")[:-1], old.split("sha256=")[:-1])
        a, b = lines_of(old), lines_of(new)
        diff = [i for i in range(len(a)) if a[i] != b[i]]
        self.assertEqual([a[i].split()[0] for i in diff], ["Running", "@end"])
        self.assertEqual(new, probe_log("/home/USER/macon-build/run/work"))
        # Băm @end mới khớp thân mới; `Running` vẫn đúng mẫu của parser (target/probe-A).
        run, end = b.index(next(l for l in b if l.startswith("@run "))), b.index(next(l for l in b if l.startswith("@end ")))
        self.assertTrue(b[end].endswith("sha256=" + digest(b[run + 1:end])))
        self.assertIsNotNone(probe.RUNNING.fullmatch(b[run + 2]))

    def test_rejects_broken_or_unexpected_changes(self):
        good = probe_log()
        cases = {
            "băm gốc hỏng": re.sub(r"sha256=[0-9a-f]{64}\n@stop", "sha256=" + "0" * 64 + "\n@stop", good),
            "đường trong dòng UALLOC": probe_log(ualloc_extra=f" x={PRIVATE}"),
            "đường ở phần đầu": good.replace("@kit", f"@note {PRIVATE}\n@kit", 1),
            "đường ở @run": good.replace("t=1\n", f"t=1 {PRIVATE}\n", 1),
        }
        for name, text in cases.items():
            with self.assertRaises(LogError, msg=name):
                anonymize.anonymize_text(text.encode(), name)
        with self.assertRaises(LogError):
            anonymize.anonymize_text(b"\xff/home/alice\n", "x")


class Files(unittest.TestCase):
    def setUp(self):
        # Thư mục tạm để lại trong thư mục tạm của hệ thống: kit không có lệnh xoá nào.
        self.dir = os.path.realpath(tempfile.mkdtemp(prefix="ualloc-anon-"))

    def make_tar(self, path, members):
        raw = io.BytesIO()
        with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tf:
            for name, data in members:
                info = tarfile.TarInfo(name)
                info.mtime, info.mode = 1797744960, 0o644
                if data is None:
                    info.type, info.mode = tarfile.DIRTYPE, 0o755
                    tf.addfile(info)
                else:
                    info.size = len(data)
                    tf.addfile(info, io.BytesIO(data))
        with open(path, "wb") as f:
            f.write(gzip.compress(raw.getvalue(), mtime=0))

    def test_tar_roundtrip_deterministic_and_new_dir_only(self):
        src = os.path.join(self.dir, "logs.tar.gz")
        members = [("work/b.log", probe_log().encode()), ("work/a.txt", f"x {PRIVATE}\n".encode()), ("work/strace", None),
                   ("work/strace/s.txt", b'statx("/home/alice/.cargo", ...) = 0\n')]
        self.make_tar(src, members)
        txt = os.path.join(self.dir, "console.txt")
        with open(txt, "wb") as f:
            f.write(f"Compiling ({PRIVATE}/trees)\n".encode())
        out1, out2 = os.path.join(self.dir, "o1"), os.path.join(self.dir, "o2")
        with redirect_stdout(io.StringIO()) as report:
            self.assertEqual(anonymize.main([out1, src, txt]), 0)
            self.assertEqual(anonymize.main([out2, src, txt]), 0)
        self.assertIn("logs.tar.gz:work/b.log", report.getvalue())
        with self.assertRaises(FileExistsError):
            anonymize.main([out1, src])
        for name in ("logs.tar.gz", "console.txt"):
            with open(os.path.join(out1, name), "rb") as f1, open(os.path.join(out2, name), "rb") as f2:
                self.assertEqual(f1.read(), f2.read(), name)
        with tarfile.open(src) as a, tarfile.open(os.path.join(out1, "logs.tar.gz")) as b:
            ma, mb = a.getmembers(), b.getmembers()
            self.assertEqual([(m.name, m.type, m.mode, m.mtime, m.uid, m.gid) for m in ma],
                             [(m.name, m.type, m.mode, m.mtime, m.uid, m.gid) for m in mb])
            for m in mb:
                if m.isfile():
                    data = b.extractfile(m).read().decode()
                    self.assertNotIn("alice", data, m.name)
                    self.assertIn("/home/USER/", data, m.name)
        with open(os.path.join(out1, "console.txt"), encoding="utf-8") as f:
            self.assertEqual(f.read(), "Compiling (/home/USER/macon-build/run/work/trees)\n")

    def test_links_rejected(self):
        src = os.path.join(self.dir, "l.tar.gz")
        raw = io.BytesIO()
        with tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as tf:
            info = tarfile.TarInfo("work/link")
            info.type, info.linkname = tarfile.SYMTYPE, "/etc/passwd"
            tf.addfile(info)
        with open(src, "wb") as f:
            f.write(gzip.compress(raw.getvalue(), mtime=0))
        with self.assertRaises(LogError):
            anonymize.main([os.path.join(self.dir, "o"), src])


class CommittedEvidence(unittest.TestCase):
    """Bằng chứng b0 đã commit: không còn tên nhà nào; tám log v0 trong tar đúng là tám băm `V0_LOGS`, băm `@end` khớp."""

    def test_no_home_names_left(self):
        with open(os.path.join(B0, "b0-console.txt"), encoding="utf-8") as f:
            self.assertEqual(anonymize.private_names(f.read()), [])
        with tarfile.open(os.path.join(B0, "b0-logs.tar.gz"), "r:gz") as tf:
            for m in tf.getmembers():
                if m.isfile():
                    self.assertEqual(anonymize.private_names(tf.extractfile(m).read().decode("utf-8")), [], m.name)

    def test_v0_logs_are_the_committed_logs(self):
        found = {}
        with tarfile.open(os.path.join(B0, "b0-logs.tar.gz"), "r:gz") as tf:
            for m in tf.getmembers():
                if m.isfile() and m.name.endswith(".log"):
                    found[hashlib.sha256(tf.extractfile(m).read()).hexdigest()] = m.name
        self.assertEqual(sorted(found), sorted(probe.V0_LOGS))
        for h, (name, *_rest) in probe.V0_LOGS.items():
            self.assertEqual(found[h], f"work/{name}")


if __name__ == "__main__":
    unittest.main()
