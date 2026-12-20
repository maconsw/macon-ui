"""Test của probe.py (tệp dò: 3.1 (2), 3.2, cổng b0, O4; kit 3.4): bảng khoá, ràng buộc chéo, kế hoạch (@plan) và đủ tập đã
đăng ký, mô hình tham chiếu ngẫu nhiên (>= 300 bộ log mỗi nhánh của cổng b0, của quy tắc 3.2 và của nhánh "thiếu cảnh / sai cấu
hình => từ chối"), đột biến hoá trường (>= 2.000 mỗi chế độ) và đột biến mức khối (>= 2.000), test hồi quy cho các phản ví dụ
CE1-CE5 của QC ualloc-b0 r1, và đường đọc log b0 định dạng v0 (`--v0-log`) so với kết quả của kit `d49c2ce`.

Mô hình tham chiếu tính thẳng từ trung vị mỗi tiến trình đã chọn khi sinh (không đọc log), so ngưỡng bằng nhân chéo số nguyên
(5B > 3A, 20B > 21A), và biết tập cảnh đăng ký (mọi cảnh của SCENE cho A, B; ba tiến trình; cấu hình đăng ký): log thiếu cảnh,
dừng sớm, sai cấu hình hay sai số tiến trình thì kết luận đúng là TỪ CHỐI. probe.py đọc log văn bản do `render` viết theo đúng
định dạng của run.py.
"""

import contextlib
import hashlib
import io
import os
import random
import re
import sys
import tarfile
import tempfile
import unittest

import probe
from kitlog import LogError, digest

sys.stdout.reconfigure(encoding="utf-8")
HERE = os.path.dirname(os.path.abspath(__file__))
KIT = hashlib.sha256(b"kit").hexdigest()
SHA_ALL = {"A": "a" * 40, "B": "b" * 40, "C": "c" * 40}
PATCH_ALL = {"A": "-", "B": "e" * 64, "C": "-"}
# Đăng ký của một kết luận A/B: đúng các nhãn có @reg (nhãn thừa hay thiếu đều bị từ chối).
SHA = {k: SHA_ALL[k] for k in "AB"}
PATCH = {k: PATCH_ALL[k] for k in "AB"}
CONST = {"A": 4, "B": 2, "C": 4}
CONFIG = {"host": "home1", "cpu": "5", "rustc": "rustc_1.96.0", "glibc": "2.35", "thp": "madvise",
          "rustflags": "--cap-lints=warn", "mode": "count", "env": "-"}
SIZES = "UALLOC sizes Primitive=112 TextPrimitive=112 RectPrimitive=88 TextStyle=40 ClipGroup=32 DisplayList=40 Step=16"
RESULT = "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 4 filtered out; finished in 0.52s"
ALL = list(probe.SCENE)


def spread(rng, v):
    """100 số >= 0 có trung vị đúng `v`."""
    out = [v, v] + [max(0, v - rng.randint(0, 20)) for _ in range(49)] + [v + rng.randint(0, 20) for _ in range(49)]
    rng.shuffle(out)
    return out


def run_body(rng, label, test, flt=0, peak=0, mode="count", sizes=SIZES):
    """Các dòng của một lần chạy như run.py ghi (cargo, tệp dò, libtest)."""
    file, name = test.split(":")
    body = ["    Finished `release` profile [optimized] target(s) in 0.14s",
            f"     Running tests/{file}.rs (/w/target/probe-{label}/release/deps/{file}-2d6046fe554cbede)",
            "", "running 1 test", f"test {name} ... "]
    if name == "sizes":
        return body + [sizes, "ok", "", RESULT, ""]
    _file, n, views, drop = probe.SCENE[name]
    body.append(f"UALLOC scene name={name} n={n} warmup=10 frames=100 mode={mode}")
    flts, peaks = spread(rng, flt), spread(rng, peak)
    fixed = n - 1 if name.startswith("flat") else rng.randint(100, 9000)
    for i in range(100):
        t = fixed if name.startswith("flat") or name in probe.PAINT else rng.randint(100, 9000)
        alloc = t + CONST[label] if name in ("flat_paint", "flat1k_paint") else t + rng.randint(0, 2 * t)
        line = (f"UALLOC frame scene={name} i={i} views={views} alloc={alloc} zalloc=0 realloc={rng.randint(10, 40)} "
                f"dealloc={rng.randint(0, 5)} bytes={peaks[i] + rng.randint(1, 5000)} peak={peaks[i]} "
                f"live={rng.randint(-1000, peaks[i])} minflt={flts[i]}")
        if drop:
            line += f" dropflt={rng.randint(0, 900)}"
        body.append(line + f" T={t} L={t + t // 2} G=0")
        if mode == "dump":
            body.append(f"UALLOC hash scene={name} i={i} sha256={hashlib.sha256(f'{name}-{i}'.encode()).hexdigest()} len=123")
    return body + [f"UALLOC end scene={name}", "ok", "", RESULT, ""]


def make(rng, medians, labels=("A", "B"), scenes=ALL, procs=3, mode="count", session=None, t0=10**18, config=None,
         sizes=None):
    """Một log theo kế hoạch: (dòng đầu tới @session, [khối]); khối = [nhãn, test, tiến trình, t, các dòng].
    medians[cảnh][nhãn] = (minflt theo tiến trình, peak theo tiến trình)."""
    cfg = dict(CONFIG, mode=mode, **(config or {}))
    head = ["#U-ALLOC probe v1", f"@kit sha256={KIT}", "@config " + " ".join(f"{k}={cfg[k]}" for k in probe.CONFIG)]
    head += [f"@reg label={label} sha={SHA_ALL[label]} patch={PATCH_ALL[label]}" for label in labels]
    head.append(f"@plan labels={','.join(labels)} scenes={','.join(scenes)} procs={procs} probe_order=v1")
    head.append(f"@session id={session or f'{rng.getrandbits(128):032x}'}")
    blocks, count = [], {}
    for k, (label, test) in enumerate(probe.probe_order(list(labels), list(scenes), procs)):
        count[(label, test)] = p = count.get((label, test), 0) + 1
        name = test.split(":")[1]
        if name == "sizes":
            body = run_body(rng, label, test, sizes=(sizes or {}).get(label, SIZES))
        else:
            flt, peak = medians[name][label]
            body = run_body(rng, label, test, flt[p - 1], peak[p - 1], mode)
        blocks.append([label, test, p, t0 + k, body])
    return head, blocks


def render(head, blocks, stop=None):
    """Văn bản log: đánh số lần chạy theo vị trí, băm từng lần chạy như run.py; stop = (số lần chạy, lý do) hay mặc định."""
    out = list(head)
    for seq, (label, test, proc, t, body) in enumerate(blocks, 1):
        out.append(f"@run seq={seq} label={label} test={test} proc={proc} load=0.12 t={t}")
        out += body
        out.append(f"@end seq={seq} exit=0 load=0.20 sha256={digest(body)}")
    runs, reason = stop or (len(blocks), "done")
    out.append(f"@stop runs={runs} reason={reason}")
    return "\n".join(out) + "\n"


def log_text(rng, medians, **kw):
    return render(*make(rng, medians, **kw))


def flat(rng, a=(791, 3764089), b=(0, 2191033), labels="AB", others=(0, 1000)):
    """Trung vị đơn giản: flat_paint theo a, b; cảnh khác `others` cho mọi nhãn."""
    out = {}
    for scene in ALL:
        out[scene] = {}
        for label in labels:
            v = (a if label != "B" else b) if scene == "flat_paint" else others
            out[scene][label] = ([v[0]] * 3, [v[1]] * 3)
    return out


def med3(xs):
    return sorted(xs)[1]


# --- mô hình tham chiếu -----------------------------------------------------------------------------------------------


def gen(rng, gate_target, rule_target):
    """Trung vị theo tiến trình cho mọi cảnh của A và B, chọn quanh các ngưỡng để chạm nhánh đích (mô hình vẫn tự tính kết luận)."""
    m = {}
    special = rng.sample(ALL, rng.randint(1, 3))
    undefined_by_peak = gate_target == "CHƯA ĐỦ DỮ LIỆU" and rng.random() < 0.25
    for scene in ALL:
        num, den = (3, 5) if scene == "flat_paint" else (21, 20)
        a_flt = [rng.choice([0, 5, 53, 519, 790, 791, 800]) + rng.randint(0, 3) * 10 for _ in range(3)]
        if scene == "flat_paint" and gate_target == "CHƯA ĐỦ DỮ LIỆU" and not undefined_by_peak:
            a_flt = rng.sample([0, 0, rng.choice([0, 5, 791])], 3)
        lim = med3(a_flt) * num // den
        if rule_target == "ĐẠT":
            style = "ok"
        elif rule_target == "CHƯA ĐỦ DỮ LIỆU":
            style = "one" if scene in special else rng.choice(["ok", "ok", "one"])
        else:
            style = "fail" if scene in special else rng.choice(["ok", "one", "fail"])
        if scene == "flat_paint" and gate_target != "DỪNG" and style == "fail":
            style = "one"
        if scene == "flat_paint" and gate_target == "CHƯA ĐỦ DỮ LIỆU" and not undefined_by_peak and med3(a_flt):
            style = "ok"

        def ok():
            return rng.choice([rng.randint(0, lim), lim])

        def over():
            return lim + rng.randint(1, 50)

        b_flt = {"ok": [ok(), ok(), ok()], "one": [ok(), ok(), over()], "fail": [over(), over(), rng.choice([ok(), over()])]}[style]
        rng.shuffle(b_flt)
        a_peak = [rng.choice([3764090, 3764100, 1000, 2000000]) for _ in range(3)]
        if scene == "flat_paint" and undefined_by_peak:
            a_peak = rng.sample([0, 0, 1000], 3)
        plim = med3(a_peak) * 3 // 5
        if scene != "flat_paint":
            b_peak = [rng.randint(0, med3(a_peak) + 100) for _ in range(3)]
        elif gate_target == "DỪNG":
            b_peak = [plim + rng.randint(1, 100), plim + rng.randint(1, 100), rng.randint(0, plim + 100)]
        else:
            b_peak = [rng.choice([rng.randint(0, plim), plim]) for _ in range(3)]
        m[scene] = {"A": (a_flt, a_peak), "B": (b_flt, b_peak)}
    return m


def ref_gate(m):
    over = undefined = False
    for q in (0, 1):
        a, b = med3(m["flat_paint"]["A"][q]), med3(m["flat_paint"]["B"][q])
        over |= 5 * b > 3 * a
        undefined |= a == 0 and b == 0
    return "DỪNG" if over else ("CHƯA ĐỦ DỮ LIỆU" if undefined else "TIẾP TỤC")


def ref_verdict(m):
    fail, every = False, True
    for scene in ALL:
        num, den = (3, 5) if scene == "flat_paint" else (21, 20)
        a, b = med3(m[scene]["A"][0]), m[scene]["B"][0]
        fail |= den * med3(b) > num * a
        every &= all(den * x <= num * a for x in b)
    return "KHÔNG ĐẠT" if fail else ("ĐẠT" if every else "CHƯA ĐỦ DỮ LIỆU")


REFUSE = "TỪ CHỐI"


def outcome(texts, verify=True, v0=False):
    """(cổng, quy tắc 3.2) của probe.py trên các log (đăng ký A, B); LogError ở bước nào thì bước đó là TỪ CHỐI."""
    try:
        logs = probe.check([probe.parse(f"l{k}", t, verify_digest=verify, v0=v0) for k, t in enumerate(texts)],
                           SHA, KIT, CONST, PATCH)
    except LogError:
        return REFUSE, REFUSE
    out = []
    for f in (probe.gate, probe.verdict):
        try:
            out.append(f(logs, "A", "B")[0])
        except LogError:
            out.append(REFUSE)
    return tuple(out)


def split(rng, m, **kw):
    """Một kết luận từ hai log: một log mỗi nhãn (hai phiên)."""
    return [log_text(rng, m, labels=("A",), t0=10**18, **kw), log_text(rng, m, labels=("B",), t0=2 * 10**18, **kw)]


def refusal(rng, m):
    """Một bộ log mà kết luận đúng là TỪ CHỐI (thiếu tập đã đăng ký hay sai cấu hình). Trả (loại, các log)."""
    kind = rng.choice(["thiếu cảnh trong kế hoạch", "dừng sớm", "B thiếu cảnh", "sai cấu hình", "hai tiến trình",
                       "size_of khác", "tiến trình từ hai phiên", "kế hoạch thiếu B", "chế độ dump"])
    if kind == "thiếu cảnh trong kế hoạch":
        drop = rng.choice(ALL)
        return kind, [log_text(rng, m, scenes=[s for s in ALL if s != drop])]
    if kind == "dừng sớm":
        head, blocks = make(rng, m)
        k = rng.randrange(1, len(blocks))
        return kind, [render(head, blocks[:k], (k, rng.choice(["load", "error", "done"])))]
    if kind == "B thiếu cảnh":
        drop = rng.choice(ALL)
        return kind, [log_text(rng, m, labels=("A",)), log_text(rng, m, labels=("B",), scenes=[s for s in ALL if s != drop],
                                                               t0=2 * 10**18)]
    if kind == "sai cấu hình":
        k, v = rng.choice([("env", "MALLOC_TOP_PAD_=67108864"), ("env", "MALLOC_TRIM_THRESHOLD_=1073741824"), ("cpu", "4"),
                           ("rustflags", "-Cdebuginfo=0")])
        return kind, [log_text(rng, m, config={k: v})]
    if kind == "hai tiến trình":
        return kind, [log_text(rng, m, procs=2)]
    if kind == "size_of khác":
        return kind, [log_text(rng, m, sizes={"B": SIZES.replace("Step=16", "Step=24")})]
    if kind == "tiến trình từ hai phiên":
        first = log_text(rng, m, procs=2)
        rest = {s: {x: (v[0][2:], v[1][2:]) for x, v in d.items()} for s, d in m.items()}
        return kind, [first, log_text(rng, rest, procs=1, t0=2 * 10**18)]
    if kind == "kế hoạch thiếu B":
        return kind, [log_text(rng, m, labels=("A",))]
    return kind, [log_text(rng, m, mode=rng.choice(["dump", "mark"]))]


GATES = ["DỪNG", "CHƯA ĐỦ DỮ LIỆU", "TIẾP TỤC"]
RULES = ["KHÔNG ĐẠT", "CHƯA ĐỦ DỮ LIỆU", "ĐẠT"]


class ReferenceModel(unittest.TestCase):
    def test_gate_rule_3_2_and_refusals_match_reference(self):
        rng = random.Random(1220)
        gates = {g: 0 for g in GATES}
        rules = {r: 0 for r in RULES}
        refusals, kinds = 0, {}
        tries = ties = splits = 0
        while min(gates.values()) < 300 or min(rules.values()) < 300 or refusals < 300:
            tries += 1
            self.assertLess(tries, 4000, f"không phủ đủ nhánh: {gates} {rules} từ chối {refusals}")
            gate_target = min(gates, key=gates.get) if min(gates.values()) < 300 else rng.choice(GATES)
            rule_target = min(rules, key=rules.get) if min(rules.values()) < 300 else rng.choice(RULES)
            m = gen(rng, gate_target, rule_target)
            if refusals < 300 and tries % 4 == 0:
                kind, texts = refusal(rng, m)
                self.assertEqual(outcome(texts), (REFUSE, REFUSE), f"lần {tries}: {kind} không bị từ chối")
                refusals += 1
                kinds[kind] = kinds.get(kind, 0) + 1
                continue
            if rng.random() < 0.3:
                texts = split(rng, m)
                splits += 1
            else:
                texts = [log_text(rng, m)]
            g, v = outcome(texts)
            self.assertEqual(g, ref_gate(m), f"lần {tries}: {m['flat_paint']}")
            self.assertEqual(v, ref_verdict(m), f"lần {tries}")
            gates[g] += 1
            rules[v] += 1
            a, b = m["flat_paint"]["A"][0], m["flat_paint"]["B"][0]
            ties += 5 * med3(b) == 3 * med3(a) and med3(a) > 0
        # Biên: trung vị B đúng bằng 0,6 × A (khác 0) ở Flat paint, không vượt ngưỡng.
        self.assertGreaterEqual(ties, 30)
        print(f"\nmô hình tham chiếu (tệp dò, đủ {len(ALL)} cảnh): {tries} bộ log ({splits} bộ hai log); cổng b0 {gates}; "
              f"quy tắc 3.2 {rules}; từ chối {refusals} {kinds}; biên 0,6 đúng {ties}")


# --- đột biến ---------------------------------------------------------------------------------------------------------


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


GATE_RANK = {REFUSE: -1, "DỪNG": 0, "CHƯA ĐỦ DỮ LIỆU": 1, "TIẾP TỤC": 2}
RULE_RANK = {REFUSE: -1, "KHÔNG ĐẠT": 0, "CHƯA ĐỦ DỮ LIỆU": 1, "ĐẠT": 2}


def bases(rng, n=4):
    """Log hợp lệ đủ cảnh với kết luận khác nhau: [(head, blocks, văn bản, cổng, 3.2)]."""
    out = []
    targets = [("TIẾP TỤC", "ĐẠT"), ("DỪNG", "KHÔNG ĐẠT"), ("CHƯA ĐỦ DỮ LIỆU", "CHƯA ĐỦ DỮ LIỆU"), ("TIẾP TỤC", "CHƯA ĐỦ DỮ LIỆU")]
    while len(out) < n:
        m = gen(rng, *targets[len(out) % len(targets)])
        head, blocks = make(rng, m)
        text = render(head, blocks)
        g, v = outcome([text])
        if (g, v) not in [(b[3], b[4]) for b in out] or len(out) >= len(targets):
            out.append((head, blocks, text, g, v))
    return out


def better(g0, v0, g, v):
    return GATE_RANK[g] > GATE_RANK[g0] or RULE_RANK[v] > RULE_RANK[v0]


class Mutations(unittest.TestCase):
    def run_mutations(self, verify, n, seed):
        rng = random.Random(seed)
        base = bases(rng)
        stats = {"từ chối": 0, "không tốt lên": 0, "miễn": 0}
        kinds = {}
        for k in range(n):
            _h, _b, text, g0, v0 = base[k % len(base)]
            mutated, kind, note = mutate(rng, text)
            kinds[kind] = kinds.get(kind, 0) + 1
            g, v = outcome([mutated], verify)
            if (g, v) == (REFUSE, REFUSE):
                stats["từ chối"] += 1
            elif not better(g0, v0, g, v):
                stats["không tốt lên"] += 1
            elif not verify and exempt(note):
                stats["miễn"] += 1
            else:
                self.fail(f"đột biến {kind} làm kết luận tốt lên ({g0}->{g}, {v0}->{v}): {note}")
        return stats, kinds

    def test_field_mutations_with_digest(self):
        stats, kinds = self.run_mutations(True, 2100, 5)
        self.assertEqual(stats["miễn"], 0)
        print(f"\nđột biến trường (tệp dò, kiểm băm): {stats}; loại {kinds}")

    def test_field_mutations_semantic_only(self):
        stats, kinds = self.run_mutations(False, 2100, 6)
        print(f"\nđột biến trường (tệp dò, không kiểm băm): {stats}; loại {kinds}")

    def test_block_mutations(self):
        """Đột biến mức khối (F5 của QC r1): log viết lại đúng định dạng, đánh số lại `seq`, `@stop` hợp lệ và băm từng lần chạy
        tính lại, nên chỉ kế hoạch và tập đã đăng ký bắt được. Luật: từ chối hay kết luận không tốt lên."""
        rng = random.Random(7)
        base = bases(rng)
        stats = {"từ chối": 0, "không tốt lên": 0}
        kinds = {}
        for k in range(2100):
            head, blocks, _text, g0, v0 = base[k % len(base)]
            kind, texts = block_mutation(rng, head, blocks)
            kinds[kind] = kinds.get(kind, 0) + 1
            g, v = outcome(texts)
            if (g, v) == (REFUSE, REFUSE):
                stats["từ chối"] += 1
            elif not better(g0, v0, g, v):
                stats["không tốt lên"] += 1
            else:
                self.fail(f"đột biến khối {kind} làm kết luận tốt lên ({g0}->{g}, {v0}->{v})")
        self.assertGreaterEqual(min(kinds.values()), 150, kinds)
        print(f"\nđột biến khối (tệp dò, kiểm băm): {stats}; loại {kinds}")

    def test_same_session_twice_rejected(self):
        rng = random.Random(2)
        text = log_text(rng, flat(rng), session="ab" * 16)
        self.assertEqual(outcome([text, text]), (REFUSE, REFUSE))
        # Cùng lượt với id phiên viết khác (chữ hoa) vẫn bị từ chối: id sai dạng; đổi id thì thời điểm các lần chạy trùng.
        self.assertEqual(outcome([text, text.replace("ab" * 16, "AB" * 16)]), (REFUSE, REFUSE))
        self.assertEqual(outcome([text, text.replace("ab" * 16, "cd" * 16)]), (REFUSE, REFUSE))


def set_field(line, key, value):
    return re.sub(rf"(^| ){key}=\S+", lambda m: f"{m[1]}{key}={value}", line, count=1)


def block_mutation(rng, head, blocks):
    """Một đột biến mức khối trên (head, blocks) của một log hợp lệ -> (loại, các log)."""
    blocks = [list(b) for b in blocks]
    head = list(head)
    kind = rng.choice(["xoá khối", "nhân đôi khối", "đảo hai khối", "đảo thân cùng nhãn và cảnh", "bỏ một cảnh",
                       "bỏ cảnh khỏi kế hoạch", "cắt ở ranh giới", "đổi cấu hình", "đổi số tiến trình của kế hoạch",
                       "bỏ nhãn khỏi kế hoạch"])
    stop = None
    if kind == "xoá khối":
        del blocks[rng.randrange(len(blocks))]
    elif kind == "nhân đôi khối":
        b = blocks[rng.randrange(len(blocks))]
        blocks.insert(rng.randrange(len(blocks) + 1), list(b))
    elif kind == "đảo hai khối":
        i, j = rng.sample(range(len(blocks)), 2)
        blocks[i], blocks[j] = blocks[j], blocks[i]
    elif kind == "đảo thân cùng nhãn và cảnh":
        # Hai tiến trình của cùng (nhãn, cảnh) đổi thân, giữ dòng @run đúng kế hoạch: log hợp lệ, kết luận không đổi.
        i = rng.choice([i for i, b in enumerate(blocks) if not b[1].endswith(":sizes")])
        j = rng.choice([j for j, b in enumerate(blocks) if j != i and b[:2] == blocks[i][:2]])
        blocks[i][4], blocks[j][4] = blocks[j][4], blocks[i][4]
    elif kind in ("bỏ một cảnh", "bỏ cảnh khỏi kế hoạch"):
        scene = rng.choice(ALL)
        who = rng.choice(["A", "B", None]) if kind == "bỏ một cảnh" else None
        blocks = [b for b in blocks if not (b[1].endswith(":" + scene) and who in (None, b[0]))]
        if kind == "bỏ cảnh khỏi kế hoạch":
            k = next(k for k, l in enumerate(head) if l.startswith("@plan "))
            scenes = re.search(r"scenes=(\S+)", head[k])[1].split(",")
            head[k] = set_field(head[k], "scenes", ",".join(s for s in scenes if s != scene))
    elif kind == "cắt ở ranh giới":
        k = rng.randrange(1, len(blocks))
        blocks = blocks[:k]
        stop = (k, rng.choice(["done", "load", "error"]))
    elif kind == "đổi cấu hình":
        key, value = rng.choice([("env", "MALLOC_TOP_PAD_=67108864"), ("env", "MALLOC_MMAP_THRESHOLD_=131072"), ("cpu", "4"),
                                 ("rustflags", "-Copt-level=1"), ("mode", "dump"), ("mode", "mark")])
        head[2] = set_field(head[2], key, value)
        if key == "mode":
            for b in blocks:
                b[4] = [set_field(l, "mode", value) if l.startswith("UALLOC scene ") else l for l in b[4]]
    elif kind == "đổi số tiến trình của kế hoạch":
        k = next(k for k, l in enumerate(head) if l.startswith("@plan "))
        head[k] = set_field(head[k], "procs", "2")
        order = probe.probe_order(["A", "B"], ALL, 2)
        kept = [b for b in blocks if b[2] <= 2 or b[1].endswith(":sizes")]
        # Giữ đúng thứ tự của kế hoạch mới (khối đã có, sắp theo kế hoạch): log hợp lệ, chỉ đủ-tập bắt được.
        index = {(l, t, p): b for b in kept for l, t, p in [tuple(b[:3])]}
        count, blocks = {}, []
        for label, test in order:
            count[(label, test)] = p = count.get((label, test), 0) + 1
            blocks.append(index[(label, test, p)])
    else:
        drop = rng.choice(["A", "B"])
        head = [l for l in head if not l.startswith(f"@reg label={drop} ")]
        k = next(k for k, l in enumerate(head) if l.startswith("@plan "))
        head[k] = set_field(head[k], "labels", "B" if drop == "A" else "A")
        blocks = [b for b in blocks if b[0] != drop]
    return kind, [render(head, blocks, stop)]


# --- định dạng và ràng buộc -------------------------------------------------------------------------------------------


class Format(unittest.TestCase):
    def setUp(self):
        self.rng = random.Random(9)
        self.m = flat(self.rng)
        self.text = log_text(self.rng, self.m)

    def reject(self, text, verify=False, const=CONST, patch=PATCH, sha=SHA, kit=KIT, v0=False):
        with self.assertRaises(LogError):
            probe.check([probe.parse("x", text, verify_digest=verify, v0=v0)], sha, kit, const, patch)

    def test_valid(self):
        self.assertEqual(len(probe.parse("x", self.text).runs), 2 + 2 * 3 * len(ALL))
        self.assertEqual(outcome([self.text]), ("TIẾP TỤC", "ĐẠT"))

    def test_const_must_be_registered_and_match(self):
        self.reject(self.text, const={"A": 4})
        self.reject(self.text, const={"A": 3, "B": 2})

    def test_sha_patch_kit_mandatory_for_every_label(self):
        # F3 (CE5): thiếu --sha/--kit/--patch hay chỉ cho một nhãn: từ chối; patch của B phải khớp @reg.
        self.reject(self.text, sha={"A": SHA["A"]})
        self.reject(self.text, patch={"A": "-"})
        self.reject(self.text, patch={"A": "-", "B": "-"})
        self.reject(self.text, patch={"A": "-", "B": "f" * 64})
        self.reject(self.text, sha={"A": "d" * 40, "B": SHA["B"]})
        self.reject(self.text, kit="0" * 64)
        for kw in ({"sha": None}, {"patch": None}, {"kit": None}, {"const": None}):
            self.reject(self.text, **kw)

    def test_cli_requires_registration(self):
        path = write_temp(self.text)
        try:
            base = ["gate", path, "--const", "A=4", "--const", "B=2"]
            reg = ["--sha", f"A={SHA['A']}", "--sha", f"B={SHA['B']}", "--patch", "A=-", "--patch", f"B={PATCH['B']}"]
            self.assertEqual(cli(base), 2)  # CE5: không --sha/--kit
            self.assertEqual(cli(base + reg), 2)  # thiếu --kit
            self.assertEqual(cli(base + reg[:4] + ["--kit", KIT]), 2)  # thiếu --patch
            self.assertEqual(cli(base + reg + ["--kit", KIT]), 0)
        finally:
            os.remove(path)

    def test_label_c_cannot_run_scene_file(self):
        head, blocks = make(self.rng, flat(self.rng, labels="C"), labels=("C",), scenes=["flat_paint"])
        blocks.append(["C", "alloc_probe_scenes:keyed_paint", 1, 7, run_body(self.rng, "C", "alloc_probe_scenes:keyed_paint")])
        self.reject(render(head, blocks))

    def test_needs_exactly_three_processes(self):
        logs = probe.check([probe.parse("x", log_text(self.rng, self.m, procs=2))], SHA, KIT, CONST, PATCH)
        with self.assertRaises(LogError):
            probe.gate(logs, "A", "B")
        with self.assertRaises(LogError):
            probe.verdict(logs, "A", "B")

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
        self.reject(self.text.replace(line, line.replace(" live=", " live=-0 x=", 1)))

    def test_cheap_invariants(self):
        # F8: T, L hằng ở cảnh chỉ vẽ lại; alloc >= 1 => bytes >= 1.
        line = next(l for l in self.text.split("\n") if l.startswith("UALLOC frame scene=keyed_paint i=5 "))
        changed = re.sub(r" T=(\d+) L=(\d+)", lambda m: f" T={int(m[1]) - 1} L={m[2]}", line)
        self.reject(self.text.replace(line, changed))
        line = next(l for l in self.text.split("\n") if l.startswith("UALLOC frame scene=list_scroll i=5 "))
        changed = re.sub(r"bytes=\d+ peak=\d+ live=-?\d+", "bytes=0 peak=0 live=0", line)
        self.reject(self.text.replace(line, changed))

    def test_cargo_lines_checked(self):
        # F4: lần chạy đo không được biên dịch lại; dòng Running phải trỏ đúng tệp và target/probe-<nhãn>/.
        self.reject(self.text.replace("running 1 test", "   Compiling macon-ui v0.1.0 (/w/trees/x)\nrunning 1 test", 1))
        self.reject(self.text.replace("/w/target/probe-A/", "/w/target/probe-B/", 1))
        self.reject(self.text.replace("Running tests/alloc_probe_flat.rs", "Running tests/alloc_probe_scenes.rs", 1))
        line = next(l for l in self.text.split("\n") if l.lstrip().startswith("Running "))
        self.reject(self.text.replace(line, line + "\n" + line, 1))
        self.reject(self.text.replace(line + "\n", "", 1))

    def test_registered_config(self):
        # F2 (CE1): kết luận đòi mode=count, env=-, rustflags, cpu đã đăng ký; log tự nhất quán vẫn bị từ chối.
        for config in ({"env": "MALLOC_TOP_PAD_=67108864"}, {"cpu": "4"}, {"rustflags": "-Copt-level=1"}):
            self.assertEqual(outcome([log_text(self.rng, self.m, config=config)]), (REFUSE, REFUSE), config)
        for mode in ("dump", "mark"):
            self.assertEqual(outcome([log_text(self.rng, self.m, mode=mode)]), (REFUSE, REFUSE), mode)

    def test_gate_zero_denominator(self):
        # F2 (CE1): trung vị A = 0 và B = 0 ở Flat paint: CHƯA ĐỦ DỮ LIỆU, không TIẾP TỤC; A = 0 mà B > 0: DỪNG.
        zero = log_text(self.rng, flat(self.rng, a=(0, 3764089), b=(0, 2191033)))
        self.assertEqual(outcome([zero])[0], "CHƯA ĐỦ DỮ LIỆU")
        worse = log_text(self.rng, flat(self.rng, a=(0, 3764089), b=(1, 2191033)))
        self.assertEqual(outcome([worse])[0], "DỪNG")

    def test_different_config_rejected(self):
        other = log_text(random.Random(5), self.m, t0=3 * 10**18).replace("thp=madvise", "thp=always")
        with self.assertRaises(LogError):
            probe.check([probe.parse("x", self.text), probe.parse("y", other)], SHA, KIT, CONST, PATCH)

    def test_plan_and_stop(self):
        # F1: kế hoạch bắt buộc, thứ tự lần chạy đúng kế hoạch, @stop có lý do, chỉ `done` đủ lần chạy mới đọc được.
        head, blocks = make(self.rng, self.m)
        self.reject(render([l for l in head if not l.startswith("@plan ")], blocks))
        for stop in ((len(blocks), "load"), (len(blocks), "error"), (len(blocks), "oops")):
            self.reject(render(head, blocks, stop))
        self.reject(render(head, blocks).replace(" reason=done", ""))
        swapped = blocks[:2] + [blocks[3], blocks[2]] + blocks[4:]
        self.reject(render(head, swapped))  # F7: A B đảo thành B A
        plan = next(l for l in head if l.startswith("@plan "))
        self.reject(render([set_field(l, "probe_order", "v2") if l == plan else l for l in head], blocks))
        self.reject(render([set_field(l, "labels", "B,A") if l == plan else l for l in head], blocks))

    def test_o4(self):
        # F6 (CE4): một dòng kết luận, mã thoát 0 / 1 / 2.
        abc = flat(self.rng, labels="ABC")
        text = log_text(self.rng, abc, procs=1, mode="dump", labels=("A", "B", "C"))
        logs = probe.check([probe.parse("x", text)], SHA_ALL, KIT, CONST, PATCH_ALL)
        result, rows = probe.o4(logs, "A", "B")
        self.assertEqual(result, "GIỐNG HỆT")
        self.assertEqual(rows, {s: (100, 0) for s in ALL})
        self.assertEqual(probe.o4(logs, "A", "C"), ("GIỐNG HỆT", {s: (100, 0) for s in probe.scenes_for("C")}))
        lines = text.split("\n")
        k = max(i for i, l in enumerate(lines) if l.startswith("UALLOC hash scene=keyed_paint i=7 "))  # lần chạy của B
        lines[k] = re.sub(r"sha256=(\w)", lambda m: "sha256=" + ("1" if m[1] == "0" else "0"), lines[k])
        changed = "\n".join(lines)
        logs = probe.check([probe.parse("x", changed, verify_digest=False)], SHA_ALL, KIT, CONST, PATCH_ALL)
        self.assertEqual(probe.o4(logs, "A", "B")[0], "LỆCH")
        self.assertEqual(probe.o4(logs, "A", "B")[1]["keyed_paint"], (100, 1))
        missing = log_text(self.rng, abc, procs=1, mode="dump", labels=("A", "B", "C"), scenes=[s for s in ALL if s != "list_scroll"])
        logs = probe.check([probe.parse("x", missing)], SHA_ALL, KIT, CONST, PATCH_ALL)
        with self.assertRaises(LogError):
            probe.o4(logs, "A", "B")
        reg = ["--kit", KIT, "--const", "A=4", "--const", "B=2", "--const", "C=4"] + sum(
            (["--sha", f"{x}={SHA_ALL[x]}", "--patch", f"{x}={PATCH_ALL[x]}"] for x in "ABC"), [])
        codes = []
        for t in (text, changed, missing):
            path = write_temp(t)
            try:
                out = io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
                with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                    code = probe.main(["o4", path, "--no-digest"] + reg)
                    out.flush()
                    printed = out.buffer.getvalue().decode("utf-8").strip().split("\n")[-1]
                codes.append((code, printed))
            finally:
                os.remove(path)
        self.assertEqual(codes, [(0, "O4: GIỐNG HỆT"), (1, "O4: LỆCH"), (2, "O4: CHƯA ĐỦ DỮ LIỆU")])

    def test_budget_needs_every_scene(self):
        logs = probe.check([probe.parse("x", self.text)], SHA, KIT, CONST, PATCH)
        rows = {(k, s): ok for k, s, ok, _ in probe.budget(logs, "b2", "A", "B")}
        self.assertTrue(rows[("alloc", "flat_paint")])
        self.assertTrue(rows[("peak", "flat_paint")])
        self.assertEqual({s for _, s in rows}, set(ALL))
        short = log_text(self.rng, self.m, scenes=["flat_paint"])
        logs = probe.check([probe.parse("x", short)], SHA, KIT, CONST, PATCH)
        with self.assertRaises(LogError):
            probe.budget(logs, "b2", "A", "B")

    def test_processes_from_two_sessions_rejected(self):
        # F7: ba tiến trình của một (nhãn, cảnh) phải cùng một phiên.
        rest = {s: {x: (v[0][2:], v[1][2:]) for x, v in d.items()} for s, d in self.m.items()}
        texts = [log_text(self.rng, self.m, procs=2), log_text(self.rng, rest, procs=1, t0=2 * 10**18)]
        self.assertEqual(outcome(texts), (REFUSE, REFUSE))

    def test_sizes_required_and_equal(self):
        self.assertEqual(outcome([log_text(self.rng, self.m, sizes={"B": SIZES.replace("Step=16", "Step=24")})]), (REFUSE, REFUSE))


class Regression(unittest.TestCase):
    """Phản ví dụ của QC ualloc-b0 r1 (CE1-CE3), trên log tổng hợp đúng định dạng run.py."""

    def test_ce2_truncated_at_run_boundary(self):
        rng = random.Random(21)
        head, blocks = make(rng, flat(rng))
        first_scene = next(k for k, b in enumerate(blocks) if b[1].startswith(probe.SCENES))
        for reason in ("done", "load", "error"):
            self.assertEqual(outcome([render(head, blocks[:first_scene], (first_scene, reason))]), (REFUSE, REFUSE))
        # Log mà kế hoạch chỉ có cảnh Flat (đúng định dạng, đủ theo kế hoạch của nó) cũng không cho kết luận.
        flat_only = [s for s in ALL if probe.SCENE[s][0] == probe.FLAT]
        self.assertEqual(outcome([log_text(rng, flat(rng), scenes=flat_only)]), (REFUSE, REFUSE))

    def test_ce3_missing_scene_never_passes(self):
        rng = random.Random(22)
        m = flat(rng)
        m["keyed_paint"] = {"A": ([500] * 3, [1000] * 3), "B": ([900] * 3, [1000] * 3)}
        self.assertEqual(outcome([log_text(rng, m)])[1], "KHÔNG ĐẠT")
        without = [s for s in ALL if s != "keyed_paint"]
        self.assertEqual(outcome([log_text(rng, m, scenes=without)]), (REFUSE, REFUSE))
        head, blocks = make(rng, m)
        no_b = [b for b in blocks if not (b[0] == "B" and b[1].endswith(":keyed_paint"))]
        self.assertEqual(outcome([render(head, no_b)]), (REFUSE, REFUSE))
        texts = [log_text(rng, m, labels=("A",)), log_text(rng, m, labels=("B",), scenes=without, t0=2 * 10**18)]
        self.assertEqual(outcome(texts), (REFUSE, REFUSE))
        logs = probe.check([probe.parse("x", texts[1]), probe.parse("y", texts[0])], SHA, KIT, CONST, PATCH)
        with self.assertRaises(LogError):
            probe.budget(logs, "b2", "A", "B")

    def test_ce1_misconfigured_log(self):
        rng = random.Random(23)
        toppad = log_text(rng, flat(rng, a=(0, 3764089), b=(0, 2191033)), config={"env": "MALLOC_TOP_PAD_=67108864"})
        self.assertEqual(outcome([toppad]), (REFUSE, REFUSE))
        dump3 = log_text(rng, flat(rng), mode="dump", procs=3)
        self.assertEqual(outcome([dump3]), (REFUSE, REFUSE))


# --- strace -----------------------------------------------------------------------------------------------------------


def strace_text(frames=100, drop=True, skip=None):
    out = []
    mark = '100 statx(AT_FDCWD, "/UALLOC-MARK/{}/{}", AT_STATX_SYNC_AS_STAT, STATX_ALL, 0x7ff) = -1 ENOENT (No such file or directory)'
    for w in range(10):  # khung khởi động: chỉ số quấn quanh như tệp dò
        f = 2**64 - 10 + w
        out += [mark.format("frame-begin", f), "100 brk(0x5555) = 0x5555", mark.format("frame-end", f)]
    for f in range(frames):
        out.append(mark.format("frame-begin", f))
        if f == 0:
            out += ["100 mmap(NULL, 1835008, PROT_READ|PROT_WRITE, MAP_PRIVATE|MAP_ANONYMOUS, -1, 0) = 0x7f0000000000",
                    "101 mmap(NULL, 4096, PROT_READ, MAP_PRIVATE, -1, 0) = 0x7f0000001000",
                    "100 mremap(0x7f0000000000, 1835008, 3670016, MREMAP_MAYMOVE <unfinished ...>",
                    "100 <... mremap resumed>) = 0x7f0000400000"]
        out.append(mark.format("frame-end", f))
        if drop:
            out.append(mark.format("drop-begin", f))
            out.append("100 madvise(0x7f0000400000, 4456448, MADV_DONTNEED) = 0")
            out.append(mark.format("drop-end", f))
    if skip:
        out = [l for l in out if skip not in l]
    return "\n".join(out) + "\n"


def write_temp(text):
    fd, path = tempfile.mkstemp(suffix="-A-flat_paint.txt")
    with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)
    return path


def cli(argv):
    out = io.TextIOWrapper(io.BytesIO(), encoding="utf-8")
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
        return probe.main(argv)


class Strace(unittest.TestCase):
    def summary(self, text, drop=True):
        path = write_temp(text)
        try:
            return probe.strace_summary(path, drop=drop)
        finally:
            os.remove(path)

    def test_counts_inside_marked_windows(self):
        total, seen, marks = self.summary(strace_text())
        self.assertEqual(marks, {"frame": 100, "drop": 100})
        self.assertEqual(seen, 100)
        self.assertEqual(total, {("frame", "mmap"): [1, 1835008], ("frame", "mremap"): [1, 1835008],
                                 ("drop", "madvise"): [100, 445644800]})

    def test_missing_marks_rejected(self):
        # F9: "0 lời gọi" chỉ ra khi đủ dấu; thiếu một dấu, không dấu nào, hay dấu drop ở cảnh không huỷ: từ chối.
        for text, drop in ((strace_text(skip="drop-end/57\""), True), (strace_text(skip="UALLOC-MARK"), True),
                           (strace_text(frames=99), True), (strace_text(drop=False), True), (strace_text(), False)):
            with self.assertRaises(LogError):
                self.summary(text, drop)
        self.assertEqual(self.summary(strace_text(drop=False), drop=False)[2], {"frame": 100})

    def test_scene_from_file_name(self):
        self.assertEqual(probe.strace_scene("w/strace/b0-mark.log-3-A-flat_paint.txt"), "flat_paint")
        for bad in ("w/strace/b0-mark.log-1-A-sizes.txt", "x.txt"):
            with self.assertRaises(LogError):
                probe.strace_scene(bad)


# --- log b0 định dạng v0 --------------------------------------------------------------------------------------------

B0_TAR = os.path.join(HERE, "b0", "b0-logs.tar.gz")
B0_SHA = {"A": "4b490f398041926e8af92a50a54af5f5a4c3c01f", "B": "4b490f398041926e8af92a50a54af5f5a4c3c01f",
          "C": "c5fa91e7866ef1eb2d1b653bc70e329c4138bfda"}
B0_PATCH = {"A": "-", "B": "87a94d96a8997176e0007e6d78baf1350f8c8f5c0c2f8ebd02421083dbe51195", "C": "-"}
B0_KIT = "46457e7b16dec06614be5d7cd46b32c2b337df015e30b8e50909814464a393e4"


def b0_text(name):
    with tarfile.open(B0_TAR, "r:gz") as tf:
        return tf.extractfile(f"work/{name}").read().decode("utf-8")


def d49c2ce_sections():
    """Đầu ra của kit d49c2ce trên log b0 (`b0/check-d49c2ce.txt`): {lệnh: các dòng}."""
    out, cur = {}, None
    with open(os.path.join(HERE, "b0", "check-d49c2ce.txt"), encoding="utf-8") as f:
        for line in f.read().split("\n"):
            if line.startswith("## probe.py "):
                cur = line[len("## probe.py "):]
                out[cur] = []
            elif line.startswith("#"):
                cur = None
            elif cur is not None and not line.startswith("exit="):
                out[cur].append(line)
    return {k: v[:-1] if v and v[-1] == "" else v for k, v in out.items()}


class V0Logs(unittest.TestCase):
    """Log b0 đã commit (định dạng v0): kit mới từ chối chúng ở chỗ thiếu @plan; `--v0-log` đọc đúng tám tệp đó với kế hoạch
    lấy theo `b0.sh`, và cho cùng kết quả với kit d49c2ce."""

    @classmethod
    def setUpClass(cls):
        cls.count, cls.dump = b0_text("b0-count.log"), b0_text("b0-dump.log")

    def load(self, text, labels="ABC", name="x"):
        reg = {k: v for k, v in B0_SHA.items() if k in labels}
        patch = {k: v for k, v in B0_PATCH.items() if k in labels}
        return probe.check([probe.parse(name, text, v0=True)], reg, B0_KIT, CONST, patch)

    def test_new_kit_rejects_v0_at_missing_plan(self):
        with self.assertRaisesRegex(LogError, "thiếu @plan"):
            probe.parse("b0-count.log", self.count)

    def test_v0_results_equal_kit_d49c2ce(self):
        old = d49c2ce_sections()
        logs = self.load(self.count)
        for command, extra in (("table", {}), ("gate", {}), ("verdict", {}), ("budget --stage b2", {"stage": "b2"}),
                               ("budget --stage b3", {"stage": "b3"})):
            lines, code = probe.report(command.split()[0], logs, **extra)
            self.assertEqual(lines, old[f"{command} work/b0-count.log"], command)
            self.assertEqual(code, 0)
        dump = self.load(self.dump)
        for command, b in (("o4", "B"), ("o4 --b C", "C")):
            lines, code = probe.report("o4", dump, b=b)
            self.assertEqual(lines, old[f"{command} work/b0-dump.log"] + ["O4: GIỐNG HỆT"], command)
            self.assertEqual(code, 0)

    def test_v0_only_for_committed_logs(self):
        # CE2 trên log thật: cắt trước lần chạy alloc_probe_scenes đầu, @stop runs=39: không còn là log đã commit.
        lines = self.count.split("\n")[:-1]
        k = next(i for i, l in enumerate(lines) if l.startswith("@run ") and probe.SCENES in l)
        runs = sum(1 for l in lines[:k] if l.startswith("@run "))
        cut = "\n".join(lines[:k] + [f"@stop runs={runs}"]) + "\n"
        with self.assertRaises(LogError):
            probe.parse("cut", cut, v0=True)
        with self.assertRaises(LogError):
            probe.parse("edited", self.count.replace("load=0.96", "load=0.95", 1), v0=True)

    def test_v0_env_and_mark_logs_give_no_conclusion(self):
        # CE1 trên log thật: b0-env-toppad.log (A = 0, B = 0) không còn ra TIẾP TỤC/ĐẠT.
        for name in ("b0-env-toppad.log", "b0-env-trim.log", "b0-env-all.log", "b0-mark.log"):
            logs = self.load(b0_text(name), labels="AB", name=name)
            for f in (probe.gate, probe.verdict):
                with self.assertRaises(LogError, msg=name):
                    f(logs, "A", "B")


if __name__ == "__main__":
    unittest.main()
