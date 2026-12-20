"""Test của probe.py (tệp dò: 3.1 (2), 3.2, cổng b0, O4; kit 3.4): bảng khoá, ràng buộc chéo, mô hình tham chiếu ngẫu nhiên
(>= 300 bộ log mỗi nhánh của cổng b0 và của quy tắc 3.2) và đột biến hoá trường (>= 2.000 biến đổi mỗi chế độ).

Mô hình tham chiếu tính thẳng từ trung vị mỗi tiến trình đã chọn khi sinh (không đọc log), so ngưỡng bằng nhân chéo số nguyên
(5B > 3A, 20B > 21A); probe.py đọc log văn bản do `probe_log` viết theo đúng định dạng của run.py.
"""

import hashlib
import random
import re
import sys
import unittest

import probe
from kitlog import LogError, digest

sys.stdout.reconfigure(encoding="utf-8")
KIT = hashlib.sha256(b"kit").hexdigest()
SHA = {"A": "a" * 40, "B": "b" * 40, "C": "c" * 40}
CONST = {"A": 4, "B": 2, "C": 4}
AB = {"A": SHA["A"], "B": SHA["B"]}


def frames_with_median(rng, v, scene, label):
    """100 khung có `minflt` trung vị đúng `v` (cùng `peak` trung vị `peak`), các số khác hợp ràng buộc."""
    flt = [v, v] + [max(0, v - rng.randint(0, 20)) for _ in range(49)] + [v + rng.randint(0, 20) for _ in range(49)]
    rng.shuffle(flt)
    return flt


def frame_line(scene, i, minflt, peak, label, rng):
    file, n, views, drop = probe.SCENE[scene]
    t = n - 1 if scene.startswith("flat") else rng.randint(100, 9000)
    leaves = t + t // 2
    alloc = t + CONST[label] if scene in ("flat_paint", "flat1k_paint") else rng.randint(t, 3 * t)
    live = rng.randint(-1000, peak)
    bytes_ = peak + rng.randint(0, 5000)
    line = (f"UALLOC frame scene={scene} i={i} views={views} alloc={alloc} zalloc=0 realloc={rng.randint(10, 40)} "
            f"dealloc={rng.randint(0, 5)} bytes={bytes_} peak={peak} live={live} minflt={minflt}")
    if drop:
        line += f" dropflt={rng.randint(0, 900)}"
    return line + f" T={t} L={leaves} G=0"


def run_lines(rng, scene, label, minflt_median, peak_median, mode="count"):
    body = ["", "running 1 test", f"test {scene} ... ", f"UALLOC scene name={scene} n={probe.SCENE[scene][1]} warmup=10 frames=100 mode={mode}"]
    flt = frames_with_median(rng, minflt_median, scene, label)
    peaks = frames_with_median(rng, peak_median, scene, label)
    for i in range(100):
        body.append(frame_line(scene, i, flt[i], peaks[i], label, rng))
        if mode == "dump":
            h = hashlib.sha256(f"{scene}-{i}".encode()).hexdigest()
            body.append(f"UALLOC hash scene={scene} i={i} sha256={h} len=123")
    body += [f"UALLOC end scene={scene}", "ok", "",
             "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.52s", ""]
    return body


def probe_log(rng, data, session=None, mode="count", t0=10**18):
    """data: [(nhãn, cảnh, trung vị minflt, trung vị peak)] theo thứ tự chạy."""
    labels = sorted({d[0] for d in data})
    out = ["#U-ALLOC probe v1", f"@kit sha256={KIT}",
           f"@config host=home1 cpu=5 rustc=rustc_1.96.0 glibc=2.35 thp=madvise rustflags=--cap-lints=warn mode={mode} env=-"]
    out += [f"@reg label={label} sha={SHA[label]} patch=-" for label in labels]
    out.append(f"@session id={session or f'{rng.getrandbits(128):032x}'}")
    procs = {}
    for seq, (label, scene, flt, peak) in enumerate(data, 1):
        file = probe.SCENE[scene][0]
        procs[(label, scene)] = procs.get((label, scene), 0) + 1
        body = run_lines(rng, scene, label, flt, peak, mode)
        out.append(f"@run seq={seq} label={label} test={file}:{scene} proc={procs[(label, scene)]} load=0.12 t={t0 + seq}")
        out += body
        out.append(f"@end seq={seq} exit=0 load=0.20 sha256={digest(body)}")
    out.append(f"@stop runs={len(data)}")
    return "\n".join(out) + "\n"


def gen(rng, scenes=("flat_paint", "keyed_paint")):
    """Một bộ log: A và B, ba tiến trình mỗi cảnh, trung vị chọn quanh các ngưỡng (kể cả đúng ngưỡng)."""
    medians = {}
    for scene in scenes:
        a_flt = [rng.choice([0, 5, 790, 800, 791]) + rng.randint(0, 3) * 10 for _ in range(3)]
        a_peak = [rng.choice([3764090, 3764100, 1000]) for _ in range(3)]
        ma_f, ma_p = sorted(a_flt)[1], sorted(a_peak)[1]
        limit = (3, 5) if scene == "flat_paint" else (21, 20)
        style = rng.choice(["low", "edge", "over", "mixed", "high"])

        def pick(m, style=style):
            exact = m * limit[0] // limit[1] if (m * limit[0]) % limit[1] == 0 else None
            if style == "low":
                return rng.randint(0, m * limit[0] // limit[1])
            if style == "edge" and exact is not None:
                return exact
            if style == "over":
                return m * limit[0] // limit[1] + rng.randint(1, 50)
            if style == "mixed":
                return rng.choice([0, m * limit[0] // limit[1], m * limit[0] // limit[1] + 7])
            return m + rng.randint(0, 100)

        b_flt = [pick(ma_f) for _ in range(3)]
        b_peak = [pick(ma_p) if rng.random() < 0.7 else rng.randint(0, ma_p) for _ in range(3)]
        medians[scene] = {"A": (a_flt, a_peak), "B": (b_flt, b_peak)}
    data = []
    for scene in scenes:
        for p in range(3):
            for label in ("A", "B") if p % 2 == 0 else ("B", "A"):
                data.append((label, scene, medians[scene][label][0][p], medians[scene][label][1][p]))
    return medians, data


def med3(xs):
    return sorted(xs)[1]


def ref_gate(m):
    a_f, a_p = m["flat_paint"]["A"]
    b_f, b_p = m["flat_paint"]["B"]
    return "DỪNG" if 5 * med3(b_f) > 3 * med3(a_f) or 5 * med3(b_p) > 3 * med3(a_p) else "TIẾP TỤC"


def ref_verdict(m):
    worst_fail = all_ok = False
    all_ok = True
    for scene, d in m.items():
        num, den = (3, 5) if scene == "flat_paint" else (21, 20)
        a, b = med3(d["A"][0]), d["B"][0]
        if den * med3(b) > num * a:
            worst_fail = True
        if any(den * x > num * a for x in b):
            all_ok = False
    return "KHÔNG ĐẠT" if worst_fail else ("ĐẠT" if all_ok else "CHƯA ĐỦ DỮ LIỆU")


def kit(texts, verify=True):
    logs = [probe.parse(f"l{k}", t, verify_digest=verify) for k, t in enumerate(texts)]
    logs = probe.check(logs, AB, KIT, CONST)
    return probe.gate(logs, "A", "B")[0], probe.verdict(logs, "A", "B")[0]


class ReferenceModel(unittest.TestCase):
    def test_gate_and_rule_3_2_match_reference(self):
        rng = random.Random(1220)
        gates = {"DỪNG": 0, "TIẾP TỤC": 0}
        rules = {"ĐẠT": 0, "KHÔNG ĐẠT": 0, "CHƯA ĐỦ DỮ LIỆU": 0}
        tries = ties = 0
        while min(gates.values()) < 300 or min(rules.values()) < 300:
            tries += 1
            self.assertLess(tries, 5000, f"không phủ đủ nhánh: {gates} {rules}")
            medians, data = gen(rng)
            # Chia các lần chạy vào một hay hai log (cùng kết luận nhiều log).
            cut = rng.randrange(1, len(data)) if rng.random() < 0.5 else len(data)
            texts = [probe_log(rng, data[:cut], t0=10**18)] + ([probe_log(rng, data[cut:], t0=2 * 10**18)] if cut < len(data) else [])
            g, v = kit(texts)
            self.assertEqual(g, ref_gate(medians), f"lần {tries}: {medians}")
            self.assertEqual(v, ref_verdict(medians), f"lần {tries}: {medians}")
            gates[g] += 1
            rules[v] += 1
            a_f, b_f = medians["flat_paint"]["A"][0], medians["flat_paint"]["B"][0]
            ties += 5 * med3(b_f) == 3 * med3(a_f) and med3(a_f) > 0
        # Biên: trung vị B đúng bằng 0,6 × A (khác 0) ở Flat paint, không vượt ngưỡng.
        self.assertGreaterEqual(ties, 30)
        print(f"\nmô hình tham chiếu (tệp dò): {tries} bộ log; cổng b0 {gates}; quy tắc 3.2 {rules}; biên 0,6 đúng {ties}")


def mutate(rng, text):
    lines = text.split("\n")[:-1]
    kind = rng.choice(["xoá dòng", "nhân đôi", "đổi nhãn", "đổi SHA", "chèn NaN", "đảo thứ tự", "cắt cụt", "đổi chỗ số đo", "đổi khoá", "đổi số khung"])
    note = None
    if kind == "xoá dòng":
        del lines[rng.randrange(len(lines))]
    elif kind == "nhân đôi":
        i = rng.randrange(len(lines))
        lines.insert(i, lines[i])
    elif kind == "đổi nhãn":
        i = rng.choice([i for i, l in enumerate(lines) if "label=" in l])
        old = re.search(r"label=(\w)", lines[i])[1]
        lines[i] = lines[i].replace(f"label={old}", f"label={rng.choice([x for x in 'ABC' if x != old])}", 1)
    elif kind == "đổi SHA":
        i = rng.choice([i for i, l in enumerate(lines) if "sha=" in l or "sha256=" in l or "id=" in l])
        m = re.search(r"(sha|sha256|id)=([0-9a-f]+)", lines[i])
        val = m[2]
        lines[i] = lines[i][: m.start(2)] + val[:-1] + ("0" if val[-1] != "0" else "1") + lines[i][m.end(2):]
    elif kind == "chèn NaN":
        i = rng.randrange(len(lines))
        nums = list(re.finditer(r"\d+", lines[i]))
        if nums and rng.random() < 0.8:
            m = rng.choice(nums)
            lines[i] = lines[i][: m.start()] + rng.choice(["NaN", "-1", "1e3", "inf"]) + lines[i][m.end():]
        else:
            lines.insert(i, "UALLOC frame scene=flat_paint i=NaN")
    elif kind == "đảo thứ tự":
        i = rng.randrange(len(lines) - 1)
        j = i + 1 if rng.random() < 0.5 else rng.randrange(len(lines))
        lines[i], lines[j] = lines[j], lines[i]
        note = (lines[i], lines[j])
    elif kind == "cắt cụt":
        return text[: rng.randrange(len(text))], kind, None
    elif kind == "đổi chỗ số đo":
        idx = [i for i, l in enumerate(lines) if l.startswith("UALLOC frame")]
        i = rng.choice(idx)
        key = re.search(r"scene=\S+ i=\d+ ", lines[i])[0]
        j = rng.choice([j for j in idx if j != i and key in lines[j]])
        lines[i], lines[j] = lines[j], lines[i]
        note = (lines[i], lines[j])
    elif kind == "đổi khoá":
        i = rng.choice([i for i, l in enumerate(lines) if "=" in l and (l.startswith("@") or l.startswith("UALLOC"))])
        keys = re.findall(r"(\w+)=", lines[i])
        k = rng.choice(keys)
        lines[i] = lines[i].replace(f"{k}=", f"{k}x=" if rng.random() < 0.5 else f"{k.upper()}=" if k.upper() != k else f"{k.lower()}=", 1)
    else:
        i = rng.choice([i for i, l in enumerate(lines) if l.startswith("UALLOC frame")])
        lines[i] = re.sub(r" i=(\d+)", lambda m: f" i={(int(m[1]) + rng.randint(1, 99)) % 100}", lines[i], count=1)
    return "\n".join(lines) + "\n", kind, note


def exempt(note):
    """Miễn khi KHÔNG kiểm băm từng lần chạy: hai dòng khung cùng cảnh và cùng chỉ số đổi chỗ giữa hai lần chạy (đúng dạng,
    đủ khoá; ở flat_paint hằng số alloc - T bắt được nếu khác nhãn, còn cùng nhãn thì chỉ băm bắt được)."""
    if note is None:
        return False
    a, b = note
    ka, kb = re.search(r"^UALLOC frame scene=\S+ i=\d+ ", a), re.search(r"^UALLOC frame scene=\S+ i=\d+ ", b)
    return bool(ka and kb and ka[0] == kb[0])


GATE_RANK = {"DỪNG": 0, "TIẾP TỤC": 1}
RULE_RANK = {"KHÔNG ĐẠT": 0, "CHƯA ĐỦ DỮ LIỆU": 1, "ĐẠT": 2}


class Mutations(unittest.TestCase):
    def run_mutations(self, verify, n, seed):
        rng = random.Random(seed)
        bases = []
        while len(bases) < 4:
            medians, data = gen(rng)
            text = probe_log(rng, data)
            g, v = kit([text], verify)
            if len(bases) < 2 or (g, v) not in [(b[1], b[2]) for b in bases]:
                bases.append((text, g, v))
        stats = {"từ chối": 0, "không tốt lên": 0, "miễn": 0}
        kinds = {}
        for k in range(n):
            text, g0, v0 = bases[k % len(bases)]
            mutated, kind, note = mutate(rng, text)
            kinds[kind] = kinds.get(kind, 0) + 1
            try:
                g, v = kit([mutated], verify)
            except LogError:
                stats["từ chối"] += 1
                continue
            if GATE_RANK[g] <= GATE_RANK[g0] and RULE_RANK[v] <= RULE_RANK[v0]:
                stats["không tốt lên"] += 1
                continue
            if not verify and exempt(note):
                stats["miễn"] += 1
                continue
            self.fail(f"đột biến {kind} làm kết luận tốt lên ({g0}->{g}, {v0}->{v}): {note}")
        return stats, kinds

    def test_field_mutations_with_digest(self):
        stats, kinds = self.run_mutations(True, 2100, 5)
        self.assertEqual(stats["miễn"], 0)
        print(f"\nđột biến (tệp dò, kiểm băm): {stats}; loại {kinds}")

    def test_field_mutations_semantic_only(self):
        stats, kinds = self.run_mutations(False, 2100, 6)
        print(f"\nđột biến (tệp dò, không kiểm băm): {stats}; loại {kinds}")

    def test_same_session_twice_rejected(self):
        rng = random.Random(2)
        _, data = gen(rng)
        text = probe_log(rng, data, session="ab" * 16)
        with self.assertRaises(LogError):
            kit([text, text])
        # Cùng lượt với id phiên viết khác (chữ hoa) vẫn bị từ chối: id sai dạng; đổi id thì thời điểm các lần chạy trùng.
        with self.assertRaises(LogError):
            kit([text, text.replace("ab" * 16, "AB" * 16)])
        with self.assertRaises(LogError):
            kit([text, text.replace("ab" * 16, "cd" * 16)])


class Format(unittest.TestCase):
    def setUp(self):
        self.rng = random.Random(9)
        _, self.data = gen(self.rng)
        self.text = probe_log(self.rng, self.data)

    def reject(self, text, **kw):
        with self.assertRaises(LogError):
            logs = [probe.parse("x", text, verify_digest=kw.get("verify", False))]
            probe.check(logs, AB, KIT, kw.get("const", CONST))

    def test_valid(self):
        self.assertEqual(len(probe.parse("x", self.text).runs), len(self.data))

    def test_const_must_be_registered_and_match(self):
        self.reject(self.text, const={"A": 4})
        self.reject(self.text, const={"A": 3, "B": 2})

    def test_label_c_cannot_run_scene_file(self):
        rng = random.Random(4)
        text = probe_log(rng, [("C", "keyed_paint", 1, 1)])
        self.reject(text)

    def test_needs_exactly_three_processes(self):
        rng = random.Random(4)
        text = probe_log(rng, [(l, "flat_paint", 1, 1) for l in "AB"] * 2)
        logs = probe.check([probe.parse("x", text)], AB, KIT, CONST)
        with self.assertRaises(LogError):
            probe.gate(logs, "A", "B")

    def test_views_and_n_checked(self):
        self.reject(self.text.replace("views=0", "views=1", 1))
        self.reject(self.text.replace("n=10000", "n=1000", 1))
        self.reject(self.text.replace("frames=100", "frames=99", 1))

    def test_cross_constraints(self):
        line = next(l for l in self.text.split("\n") if l.startswith("UALLOC frame"))
        peak = re.search(r"peak=(\d+)", line)[1]
        self.reject(self.text.replace(line, line.replace(f"peak={peak}", "peak=999999999", 1)))  # peak > bytes
        t = re.search(r" T=(\d+)", line)[1]
        self.reject(self.text.replace(line, line.replace(f" T={t}", " T=99999999", 1)))  # T > L

    def test_registered_sha_and_kit(self):
        logs = [probe.parse("x", self.text)]
        with self.assertRaises(LogError):
            probe.check(logs, {"A": "d" * 40}, KIT, CONST)
        with self.assertRaises(LogError):
            probe.check(logs, AB, "0" * 64, CONST)

    def test_different_config_rejected(self):
        rng = random.Random(5)
        other = probe_log(rng, self.data, t0=3 * 10**18).replace("thp=madvise", "thp=always")
        with self.assertRaises(LogError):
            probe.check([probe.parse("x", self.text), probe.parse("y", other)], AB, KIT, CONST)

    def test_o4_hashes(self):
        rng = random.Random(6)
        data = [(l, "flat_paint", 1, 1) for l in "AB"]
        text = probe_log(rng, data, mode="dump")
        logs = probe.check([probe.parse("x", text)], AB, KIT, CONST)
        self.assertEqual(probe.o4(logs, "A", "B"), {"flat_paint": (100, 0)})
        body_line = next(l for l in text.split("\n") if l.startswith("UALLOC hash") and " i=7 " in l)
        lines = text.split("\n")
        k = len(lines) - 1 - lines[::-1].index(body_line)  # dòng của B (lần chạy sau)
        lines[k] = body_line.replace("sha256=", "sha256=0", 1)[:-len("len=123") - 2] + " len=123"
        changed = "\n".join(lines)
        logs = probe.check([probe.parse("x", changed, verify_digest=False)], AB, KIT, CONST)
        self.assertEqual(probe.o4(logs, "A", "B"), {"flat_paint": (100, 1)})

    def test_budget(self):
        rng = random.Random(7)
        data = [(l, "flat_paint", 10, 3764089 if l == "A" else 2000000) for p in range(3) for l in "AB"]
        logs = probe.check([probe.parse("x", probe_log(rng, data))], AB, KIT, CONST)
        rows = {(k, s): ok for k, s, ok, _ in probe.budget(logs, "b2", "A", "B")}
        self.assertTrue(rows[("alloc", "flat_paint")])
        self.assertTrue(rows[("peak", "flat_paint")])

    def test_strace_summary(self):
        import os
        import tempfile
        text = "\n".join([
            '100 statx(AT_FDCWD, "/UALLOC-MARK/frame-begin/0", AT_STATX_SYNC_AS_STAT, STATX_ALL, 0x7ff) = -1 ENOENT (No such file or directory)',
            "100 mmap(NULL, 1835008, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0) = 0x7f0000000000",
            "101 mmap(NULL, 4096, PROT_READ, MAP_PRIVATE, -1, 0) = 0x7f0000001000",
            "100 mremap(0x7f0000000000, 1835008, 3670016, MREMAP_MAYMOVE <unfinished ...>",
            "100 <... mremap resumed>) = 0x7f0000400000",
            '100 statx(AT_FDCWD, "/UALLOC-MARK/frame-end/0", AT_STATX_SYNC_AS_STAT, STATX_ALL, 0x7ff) = -1 ENOENT (No such file or directory)',
            '100 statx(AT_FDCWD, "/UALLOC-MARK/drop-begin/0", AT_STATX_SYNC_AS_STAT, STATX_ALL, 0x7ff) = -1 ENOENT',
            "100 munmap(0x7f0000400000, 3670016) = 0",
            '100 statx(AT_FDCWD, "/UALLOC-MARK/drop-end/0", AT_STATX_SYNC_AS_STAT, STATX_ALL, 0x7ff) = -1 ENOENT',
            '100 statx(AT_FDCWD, "/UALLOC-MARK/frame-begin/18446744073709551615", 0) = -1 ENOENT',
            "100 brk(0x5555) = 0x5555",
            '100 statx(AT_FDCWD, "/UALLOC-MARK/frame-end/18446744073709551615", 0) = -1 ENOENT',
        ]) + "\n"
        fd, path = tempfile.mkstemp()
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(text)
        try:
            total, seen = probe.strace_summary(path)
        finally:
            os.remove(path)
        self.assertEqual(seen, 1)
        self.assertEqual(total, {("frame", "mmap"): [1, 1835008], ("frame", "mremap"): [1, 1835008], ("drop", "munmap"): [1, 3670016]})


if __name__ == "__main__":
    unittest.main()
