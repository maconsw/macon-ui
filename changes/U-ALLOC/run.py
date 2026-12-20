"""Chạy phép đo của U-ALLOC trên home1 và viết log cho `probe.py` / `measure.py` (`changes/U-ALLOC.md` mục 3.1 (2), 3.2-3.4).

    python3 run.py prepare --work W --kind probe|timing --tree A=main.tar --tree B=main.tar+trial.patch --tree C=c5fa91e.tar
    python3 run.py probe   --work W --log b0-count.log --scenes all --procs 3 [--mode count|dump|mark] [--env K=V]...
                           (log ghi @plan trước lần chạy đầu và `@stop runs=.. reason=done|load|error`; dừng sớm: mã thoát 3)
    python3 run.py timing  --work W --log pass1.log --pass 1 --cmp main [--hours 4] [--rounds 60]
    python3 run.py calib                              tải_ngoài lúc rảnh, thêm một, thêm hai tiến trình bận (mục 3.3)
    python3 run.py kit-hash                           băm của kit (ghi ở đầu mọi log)

`prepare` giải nén mỗi tar của `git archive` (SHA đọc từ pax header `comment` mà `git archive` ghi) vào một thư mục MỚI tạo
bằng `mkdtemp` dưới `W/trees/`, từ chối symlink, link cứng, thiết bị, đường tuyệt đối và `..`; áp patch (nếu có) bằng
`patch -p1`, rồi kiểm lại không có symlink; chép tệp dò (probe) hay đặt `SAMPLES = 100` cho `bench_list_frames` (timing);
biên dịch trước; ghi `W/trees-<kind>.json` kèm băm kit lúc `prepare` và sha256 từng tệp dò đã chép. `probe`/`timing` từ chối
khi băm kit hiện tại khác băm lúc `prepare`, hay tệp dò trong bản sao khác tệp của kit. Mỗi bản một thư mục target
`W/target/<kind>-<nhãn>`.

Mọi đường ghi nằm trong `W` (thư mục thật, không symlink), kiểm bằng `kitlog.inside`; tệp ghi mới mở bằng `O_EXCL |
O_NOFOLLOW` (không ghi đè). Không có lệnh xoá nào: thư mục cũ do người chạy dọn.
"""

import argparse
import hashlib
import json
import os
import re
import selectors
import shutil
import signal
import socket
import subprocess
import sys
import tarfile
import tempfile
import time
import uuid
from fractions import Fraction

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import kitlog  # noqa: E402
import measure  # noqa: E402
import probe  # noqa: E402
from kitlog import PathError, create_new, inside, real_dir  # noqa: E402

PROBE_FILES = {probe.FLAT: "alloc_probe_flat.rs", probe.SCENES: "alloc_probe_scenes.rs"}
COMMON = ("ualloc_common", "mod.rs")
MEMORY_TRACE = "brk,mmap,munmap,mremap,madvise,mprotect,statx,newfstatat"
BUILD_TIMEOUT = 1800
RUN_TIMEOUT = 900


def log(msg):
    print(msg, file=sys.stderr, flush=True)


# --- prepare ----------------------------------------------------------------------------------------------------------


def extract(tar_path, dest):
    """Giải nén một tar của `git archive` vào `dest` (thư mục mới, rỗng). Trả SHA commit từ pax header."""
    with tarfile.open(tar_path, "r:") as tf:
        sha = tf.pax_headers.get("comment", "")
        if not kitlog.HEX40.fullmatch(sha):
            raise PathError(f"{tar_path}: không có SHA commit trong pax header (không phải tar của git archive?)")
        for m in tf.getmembers():
            parts = m.name.split("/")
            if m.name.startswith("/") or ".." in parts or not m.name:
                raise PathError(f"{tar_path}: đường lạ {m.name!r}")
            if m.issym() or m.islnk():
                raise PathError(f"{tar_path}: có link {m.name!r}")
            if not (m.isdir() or m.isfile()):
                raise PathError(f"{tar_path}: loại tệp lạ {m.name!r}")
            target = inside(dest, m.name.rstrip("/"))
            if m.isdir():
                os.makedirs(target, exist_ok=True)
                continue
            os.makedirs(os.path.dirname(target), exist_ok=True)
            src = tf.extractfile(m)
            with create_new(dest, target, "wb") as out:
                shutil.copyfileobj(src, out)
            os.chmod(target, 0o755 if m.mode & 0o100 else 0o644)
    return sha


def no_links(root):
    for dirpath, dirnames, filenames in os.walk(root):
        for name in dirnames + filenames:
            if os.path.islink(os.path.join(dirpath, name)):
                raise PathError(f"{os.path.join(dirpath, name)}: symlink trong bản sao")


def sha256_file(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def cargo_env(work, kind, label):
    env = dict(os.environ, CARGO_TERM_COLOR="never", CARGO_TARGET_DIR=inside(work, f"target/{kind}-{label}"))
    env.pop("RUSTFLAGS", None)
    if kind == "probe":
        # `forbid(unsafe_code)` của workspace thành cảnh báo trong bản sao này (bộ cấp phát đếm là `unsafe`).
        env["RUSTFLAGS"] = "--cap-lints=warn"
    return env


def tests_for(kind, label):
    if kind == "probe":
        return [probe.FLAT] if label in probe.FLAT_ONLY else [probe.FLAT, probe.SCENES]
    return ["bench_rebuild"] if label in probe.FLAT_ONLY else ["bench_rebuild", "bench_list_frames"]


def probe_files(label):
    """Tệp dò chép vào bản sao của `label`: {đường trong bản sao: đường trong kit}."""
    out = {f"crates/macon-ui/tests/{PROBE_FILES[t]}": os.path.join(HERE, "probe", PROBE_FILES[t]) for t in tests_for("probe", label)}
    out["crates/macon-ui/tests/" + "/".join(COMMON)] = os.path.join(HERE, "probe", *COMMON)
    return out


def prepare(args):
    work = real_dir(args.work)
    for sub in ("trees", "target"):
        path = inside(work, sub)
        if not os.path.exists(path):
            os.mkdir(path)
        real_dir(path)
    manifest = {"kind": args.kind, "kit": kitlog.kit_hash(HERE), "trees": {}}
    for item in args.tree:
        label, _, spec = item.partition("=")
        if not re.fullmatch(r"[A-Z]", label) or label in manifest["trees"]:
            raise SystemExit(f"--tree {item!r}: nhãn phải là một chữ hoa, không lặp")
        tar_path, _, patch = spec.partition("+")
        dest = tempfile.mkdtemp(prefix=f"{args.kind}-{label}-", dir=inside(work, "trees"))
        sha = extract(tar_path, dest)
        patch_sha = "-"
        if patch:
            patch_sha = sha256_file(patch)
            subprocess.run(["patch", "-p1", "--batch", "--forward", "-d", dest, "-i", os.path.abspath(patch)], check=True)
        no_links(dest)
        tests = inside(dest, "crates/macon-ui/tests")
        real_dir(tests)
        if args.kind == "probe":
            for test in tests_for("probe", label):
                with open(os.path.join(HERE, "probe", PROBE_FILES[test]), "rb") as src, create_new(tests, PROBE_FILES[test], "wb") as out:
                    out.write(src.read())
            os.mkdir(inside(tests, COMMON[0]))
            with open(os.path.join(HERE, "probe", *COMMON), "rb") as src, create_new(tests, "/".join(COMMON), "wb") as out:
                out.write(src.read())
        elif "bench_list_frames" in tests_for("timing", label):
            # Như U-VIRTUAL-LIST: 100 mẫu ở mọi bản (nhiều mẫu hơn kéo dài vòng mà không làm vòng sạch hơn).
            path = inside(tests, "bench_list_frames.rs")
            with open(path, encoding="utf-8") as f:
                text = f.read()
            new = text.replace("const SAMPLES: usize = 400;", "const SAMPLES: usize = 100;")
            if new == text:
                raise SystemExit(f"{label}: không thấy 'const SAMPLES: usize = 400;' trong bench_list_frames.rs")
            with open(path, "w", encoding="utf-8", newline="\n") as f:
                f.write(new)
        cmd = ["cargo", "test", "--release", "--locked", "-p", "macon-ui", "--no-run"]
        for test in tests_for(args.kind, label):
            cmd += ["--test", test]
        log(f"biên dịch {label} ({sha[:7]}{' + patch' if patch else ''}): {' '.join(cmd)}")
        subprocess.run(cmd, cwd=dest, env=cargo_env(work, args.kind, label), check=True, timeout=BUILD_TIMEOUT)
        manifest["trees"][label] = {"path": dest, "sha": sha, "patch": patch_sha}
        if args.kind == "probe":
            manifest["trees"][label]["probe_files"] = {rel: sha256_file(inside(dest, rel)) for rel in probe_files(label)}
    with create_new(work, f"trees-{args.kind}.json") as f:
        json.dump(manifest, f, indent=1)
    log(f"đã ghi {inside(work, f'trees-{args.kind}.json')}")


def read_manifest(work, kind):
    """Manifest của `prepare`; từ chối khi kit đổi sau `prepare` hay tệp dò trong bản sao khác tệp của kit hiện tại."""
    with open(inside(work, f"trees-{kind}.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    now = kitlog.kit_hash(HERE)
    if manifest.get("kit") != now:
        raise SystemExit(f"manifest: băm kit lúc prepare {manifest.get('kit')} khác kit hiện tại {now}: chạy lại prepare")
    for label, tree in manifest["trees"].items():
        if not kitlog.HEX40.fullmatch(tree["sha"]):
            raise SystemExit(f"manifest: SHA của {label} sai")
        inside(work, tree["path"])
        no_links(tree["path"])
        if kind == "probe":
            files = probe_files(label)
            if sorted(tree.get("probe_files", {})) != sorted(files):
                raise SystemExit(f"manifest: danh sách tệp dò của {label} khác kit")
            for rel, src in files.items():
                got, want = sha256_file(inside(tree["path"], rel)), sha256_file(src)
                if got != tree["probe_files"][rel] or got != want:
                    raise SystemExit(f"{label}: {rel} trong bản sao khác tệp của kit (bản sao hay kit đổi sau prepare)")
    return manifest["trees"]


# --- máy ------------------------------------------------------------------------------------------------------------


def loadavg():
    with open("/proc/loadavg") as f:
        return f.read().split()[0]


def busy_jiffies():
    """Tổng thời gian bận của mọi CPU (user nice system irq softirq steal) theo jiffies, từ dòng `cpu` của /proc/stat."""
    with open("/proc/stat") as f:
        parts = f.readline().split()
    user, nice, system, _idle, _iowait, irq, softirq, steal = (int(x) for x in parts[1:9])
    return user + nice + system + irq + softirq + steal


def children_cpu():
    import resource  # chỉ có trên Unix; kit chạy đo trên home1 (Linux)

    r = resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime + r.ru_stime


def wait_quiet(limit, max_wait):
    """Chờ loadavg 1 phút < limit; trả False nếu quá max_wait giây."""
    until = time.monotonic() + max_wait
    while Fraction(loadavg()) >= limit:
        if time.monotonic() > until:
            return False
        time.sleep(5)
    return True


def token(text):
    return re.sub(r"[^A-Za-z0-9_.:+-]+", "_", text.strip()).strip("_") or "-"


def machine_config(tree):
    rustc = subprocess.run(["rustc", "--version"], cwd=tree, capture_output=True, text=True, check=True).stdout
    glibc = (os.confstr("CS_GNU_LIBC_VERSION") or "-").split()[-1]
    thp = "-"
    try:
        with open("/sys/kernel/mm/transparent_hugepage/enabled") as f:
            thp = re.search(r"\[(\w+)\]", f.read())[1]
    except (OSError, TypeError):
        pass
    return {"host": token(socket.gethostname()), "rustc": token(rustc), "glibc": token(glibc), "thp": token(thp)}


class Log:
    """Log viết dần (flush mỗi dòng): tiến trình chết giữa chừng thì log thiếu @stop và bị kit từ chối."""

    def __init__(self, work, name, kind):
        if os.sep in name or "/" in name:
            raise PathError(f"{name}: tên log không được có thư mục")
        self.file = create_new(work, name)
        self.line(f"#U-ALLOC {kind} v1")
        self.line(f"@kit sha256={kitlog.kit_hash(HERE)}")

    def line(self, text):
        self.file.write(text + "\n")
        self.file.flush()

    def close(self):
        self.file.close()


def kill_group(proc):
    """SIGKILL cả nhóm tiến trình của `proc` (nhóm riêng nhờ `start_new_session`). Chỉ gọi khi `proc` chưa được thu hồi
    (`wait`), nên số nhóm vẫn là của nó, không thể đã bị tiến trình khác dùng lại."""
    try:
        os.killpg(proc.pid, signal.SIGKILL)
    except ProcessLookupError:
        pass


def run_process(cmd, cwd, env, timeout, on_line, grace=5):
    """Chạy `cmd` trong nhóm tiến trình riêng, chuyển từng dòng ra (đã bỏ '\\r'), trả mã thoát (124: quá giờ).

    Quá giờ hay `on_line` lỗi: giết CẢ nhóm (cargo chạy tệp test như tiến trình con; giết riêng cargo thì con còn giữ đầu ghi
    của pipe và vòng đọc chờ tới khi nó tự hết). Sau đó đọc nốt tới EOF trong tối đa `grace` giây rồi đóng pipe dù còn tiến
    trình (đã tự rời nhóm) giữ nó. Đọc và thu hồi chỉ ở luồng này, nên không giết nhầm nhóm sau khi `proc` đã được thu hồi."""
    proc = subprocess.Popen(cmd, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
    fd = proc.stdout.fileno()
    timed_out, pending = False, b""

    def emit(raw):
        on_line(raw.decode("utf-8", errors="replace").replace("\r", "\\r"))

    try:
        with selectors.DefaultSelector() as sel:
            sel.register(fd, selectors.EVENT_READ)
            deadline = time.monotonic() + timeout
            while True:
                left = deadline - time.monotonic()
                if left <= 0 or not sel.select(left):
                    if timed_out:
                        break  # hết thời gian chờ sau khi giết: pipe còn bị giữ ngoài nhóm, bỏ phần còn lại
                    timed_out = True
                    kill_group(proc)
                    deadline = time.monotonic() + grace
                    continue
                chunk = os.read(fd, 65536)
                if not chunk:
                    break
                *lines, pending = (pending + chunk).split(b"\n")
                for raw in lines:
                    emit(raw)
            if pending:
                emit(pending)
        if not timed_out:
            try:
                proc.wait(max(deadline - time.monotonic(), 0))
            except subprocess.TimeoutExpired:  # đóng stdout mà chưa thoát
                timed_out = True
                kill_group(proc)
    except BaseException:
        kill_group(proc)
        raise
    finally:
        proc.stdout.close()
        proc.wait()
    return 124 if timed_out else proc.returncode


# --- probe ----------------------------------------------------------------------------------------------------------


# Thứ tự lần chạy: một nguồn ở probe.py (parser ép đúng thứ tự này theo @plan).
probe_order = probe.probe_order


def dump_line(line):
    """`UALLOC dump scene=X i=K <Debug>` -> `UALLOC hash scene=X i=K sha256=.. len=..` (O4: băm thay vì cất vài MB mỗi khung)."""
    m = re.match(r"UALLOC dump (scene=\S+ i=\d+) ", line)
    if not m:
        return line
    data = line[m.end():].encode("utf-8")
    return f"UALLOC hash {m[1]} sha256={hashlib.sha256(data).hexdigest()} len={len(data)}"


def run_probe(args):
    work = real_dir(args.work)
    trees = read_manifest(work, "probe")
    labels = sorted(trees) if not args.labels else args.labels.split(",")
    scenes = list(probe.SCENE) if args.scenes == "all" else args.scenes.split(",")
    if len(set(labels)) != len(labels) or any(label not in trees for label in labels):
        raise SystemExit(f"nhãn {labels}: lặp hay không có trong manifest")
    if len(set(scenes)) != len(scenes) or any(s not in probe.SCENE for s in scenes):
        raise SystemExit(f"cảnh {scenes}: lặp hay lạ")
    if args.procs < 1:
        raise SystemExit("--procs phải >= 1")
    order = probe.probe_order(labels, scenes, args.procs)
    extra = {}
    for item in args.env or []:
        k, sep, v = item.partition("=")
        if not sep or not re.fullmatch(r"MALLOC_[A-Z_]+_|GLIBC_TUNABLES", k):
            raise SystemExit(f"--env {item!r}: chỉ nhận biến MALLOC_*_ hay GLIBC_TUNABLES")
        extra[k] = v
    config = machine_config(trees[labels[0]]["path"])
    config.update(cpu=str(args.cpu), rustflags="--cap-lints=warn", mode=args.mode,
                  env=",".join(f"{k}={v}" for k, v in sorted(extra.items())) or "-")
    out = Log(work, args.log, "probe")
    out.line("@config " + " ".join(f"{k}={config[k]}" for k in probe.CONFIG))
    for label in labels:
        out.line(f"@reg label={label} sha={trees[label]['sha']} patch={trees[label]['patch']}")
    out.line(f"@plan labels={','.join(labels)} scenes={','.join(scenes)} procs={args.procs} probe_order={probe.ORDER}")
    out.line(f"@session id={uuid.uuid4().hex}")
    if args.strace:
        strace_dir = inside(work, "strace")
        if not os.path.exists(strace_dir):
            os.mkdir(strace_dir)
        real_dir(strace_dir)
    procs, seq, reason = {}, 0, "done"
    for label, test in order:
        file, name = test.split(":")
        if not wait_quiet(Fraction(1), 1800):
            log("tải không xuống dưới 1,0 sau 30 phút: dừng")
            reason = "load"
            break
        seq += 1
        procs[(label, test)] = procs.get((label, test), 0) + 1
        out.line(f"@run seq={seq} label={label} test={test} proc={procs[(label, test)]} load={loadavg()} t={time.time_ns()}")
        env = cargo_env(work, "probe", label)
        env.update(extra, UALLOC_MODE=args.mode)
        cmd = ["taskset", "-c", str(args.cpu)]
        if args.strace:
            trace = inside(work, f"strace/{args.log}-{seq}-{label}-{name}.txt")
            cmd += ["strace", "-f", "-qq", "-e", f"trace={MEMORY_TRACE}", "-e", "signal=none", "-o", trace]
        cmd += ["cargo", "test", "--release", "--locked", "-p", "macon-ui", "--test", file, "--", "--ignored",
                "--nocapture", "--test-threads=1", "--exact", name]
        body = []

        def keep(line):
            line = dump_line(line)
            body.append(line)
            out.line(line)

        code = run_process(cmd, trees[label]["path"], env, RUN_TIMEOUT, keep)
        out.line(f"@end seq={seq} exit={code} load={loadavg()} sha256={kitlog.digest(body)}")
        log(f"{seq}: {label} {test} thoát {code}")
        if code != 0:
            log("lần chạy lỗi: dừng (log sẽ bị kit từ chối)")
            reason = "error"
            break
    out.line(f"@stop runs={seq} reason={reason}")
    out.close()
    if reason != "done":
        raise SystemExit(3)


# --- timing ---------------------------------------------------------------------------------------------------------


def fmt_load(x):
    """Số thực -> chuỗi 3 chữ số lẻ mà measure.py đọc được: số âm làm tròn về 0 in `0.000`, không in `-0.000`."""
    text = f"{x:.3f}"
    return "0.000" if text == "-0.000" else text


def ext_load(before, after):
    """tải_ngoài = (Δbusy của /proc/stat - ΔCPU của cây tiến trình đo) / Δt (WP-MSAA 7.3), làm tròn 3 chữ số."""
    (t0, b0, c0), (t1, b1, c1) = before, after
    hz = os.sysconf("SC_CLK_TCK")
    return fmt_load(((b1 - b0) / hz - (c1 - c0)) / max(t1 - t0, 1e-9))


def sample():
    return time.monotonic(), busy_jiffies(), children_cpu()


def calibrate(seconds=20):
    """tải_ngoài khi rảnh, thêm một, thêm hai tiến trình bận một lõi (không phải tiến trình đo)."""
    out = []
    for busy in (0, 1, 2):
        spinners = [subprocess.Popen([sys.executable, "-c", "while True: pass"]) for _ in range(busy)]
        try:
            time.sleep(2)
            before = sample()
            time.sleep(seconds)
            out.append(ext_load(before, sample()))
        finally:
            for s in spinners:
                s.terminate()
                s.wait()
    return out


def run_timing(args):
    work = real_dir(args.work)
    trees = read_manifest(work, "timing")
    if sorted(trees) != ["A", "B"]:
        raise SystemExit("timing cần đúng hai bản A, B trong manifest")
    benches = measure.CMP[args.cmp][0]
    config = machine_config(trees["A"]["path"])
    config.update(cpu=str(args.cpu), cmp=args.cmp, samples="100", n="10000")
    out = Log(work, args.log, "timing")
    out.line("@config " + " ".join(f"{k}={config[k]}" for k in measure.CONFIG))
    for label in ("A", "B"):
        out.line(f"@reg label={label} sha={trees[label]['sha']} patch={trees[label]['patch']}")
    out.line(f"@session id={uuid.uuid4().hex}")
    out.line(f"@pass n={args.pass_number}")
    idle, one, two = calibrate()
    out.line(f"@calib idle={idle} one={one} two={two}")
    if "bench_list_frames" in benches:
        for label in ("A", "B"):
            with open(inside(trees[label]["path"], "crates/macon-ui/tests/bench_list_frames.rs"), encoding="utf-8") as f:
                m = re.search(r"^const SAMPLES: usize = (\d+);", f.read(), re.M)
            out.line(f"@samples tree={label} value={m[1] if m else '-'}")
    deadline = time.monotonic() + args.hours * 3600
    took, rounds, reason = 0.0, 0, "rounds"
    for n in range(1, args.rounds + 1):
        out.line(f"@round n={n}")
        complete = True
        for label in measure.ORDER[n % 2]:
            for bench in benches:
                # Còn đủ giờ cho một lần chạy nữa, ước bằng lần trước cộng nghỉ 1,2 lần.
                if time.monotonic() + took * 11 / 5 >= deadline:
                    complete, reason = False, "deadline"
                    break
                if not wait_quiet(Fraction(3, 10), 1800):
                    complete, reason = False, "load"
                    break
                start = time.monotonic()
                out.line(f"@run round={n} label={label} bench={bench} load={loadavg()} t={time.time_ns()}")
                before = sample()
                body = []

                def keep(line):
                    body.append(line)
                    out.line(line)

                cmd = ["taskset", "-c", str(args.cpu), "cargo", "test", "--release", "--locked", "-p", "macon-ui",
                       "--test", bench, "--", "--ignored", "--nocapture", "--test-threads=1",
                       "rebuild_frame_bench" if bench == "bench_rebuild" else "bench_list_frames"]
                code = run_process(cmd, trees[label[0]]["path"], cargo_env(work, "timing", label[0]), RUN_TIMEOUT, keep)
                ext = ext_load(before, sample())
                out.line(f"@end round={n} label={label} bench={bench} exit={code} load={loadavg()} ext={ext} sha256={kitlog.digest(body)}")
                if code != 0:
                    out.line(f"@stop reason=load rounds={rounds}")
                    out.close()
                    raise SystemExit(f"lần chạy lỗi (mã {code}): log sẽ bị kit từ chối")
                took = time.monotonic() - start
                time.sleep(took * 6 / 5)
            if not complete:
                break
        if not complete:
            break
        rounds = n
        # Đếm vòng sạch bằng chính bộ đọc của kit trên log tới đây.
        with open(inside(work, args.log), encoding="utf-8") as f:
            text = f.read()
        p = measure.parse(args.log, text + f"@stop reason=clean rounds={rounds}\n")
        if sum(measure.clean(p, r) for r in p.rounds) >= measure.NEED:
            reason = "clean"
            break
    out.line(f"@stop reason={reason} rounds={rounds}")
    out.close()


def main(argv):
    ap = argparse.ArgumentParser(prog="run.py")
    sub = ap.add_subparsers(dest="command", required=True)
    p = sub.add_parser("prepare")
    p.add_argument("--work", required=True)
    p.add_argument("--kind", choices=["probe", "timing"], required=True)
    p.add_argument("--tree", action="append", required=True)
    p = sub.add_parser("probe")
    p.add_argument("--work", required=True)
    p.add_argument("--log", required=True)
    p.add_argument("--labels")
    p.add_argument("--scenes", default="all")
    p.add_argument("--procs", type=int, default=3)
    p.add_argument("--mode", choices=sorted(probe.MODES), default="count")
    p.add_argument("--strace", action="store_true")
    p.add_argument("--env", action="append")
    p.add_argument("--cpu", type=int, default=5)
    p = sub.add_parser("timing")
    p.add_argument("--work", required=True)
    p.add_argument("--log", required=True)
    p.add_argument("--pass", dest="pass_number", type=int, required=True)
    p.add_argument("--cmp", choices=sorted(measure.CMP), default="main")
    p.add_argument("--hours", type=float, default=4.0)
    p.add_argument("--rounds", type=int, default=200)
    p.add_argument("--cpu", type=int, default=5)
    sub.add_parser("calib")
    sub.add_parser("kit-hash")
    args = ap.parse_args(argv)
    if args.command == "prepare":
        prepare(args)
    elif args.command == "probe":
        if args.strace and args.mode != "mark":
            raise SystemExit("--strace cần --mode mark")
        run_probe(args)
    elif args.command == "timing":
        run_timing(args)
    elif args.command == "calib":
        print("idle={} one={} two={}".format(*calibrate()))
    else:
        print(kitlog.kit_hash(HERE))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
