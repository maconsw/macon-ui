"""Test của measure.py (quy tắc thời gian 3.3, kit 3.4): bảng khoá, ràng buộc chéo, mô hình tham chiếu ngẫu nhiên (>= 300 cặp
log mỗi nhánh kết luận) và đột biến hoá trường (>= 2.000 biến đổi). Chạy: python -m unittest discover -s changes/U-ALLOC.

Mô hình tham chiếu (`ref_*`) là một cài đặt độc lập, ngắn của quy tắc 3.3, tính thẳng từ số nguyên đã sinh (không đọc log),
dùng phép so số nguyên chéo thay cho phép chia; measure.py đọc log văn bản do `timing_log` viết theo đúng định dạng của run.py.
"""

import hashlib
import math
import random
import sys
import unittest
from fractions import Fraction

import measure
from kitlog import LogError, digest

sys.stdout.reconfigure(encoding="utf-8")
SHA_A, SHA_B = "a" * 40, "b" * 40
SHA = {"A": SHA_A, "B": SHA_B}
KIT = hashlib.sha256(b"kit").hexdigest()
PATCH = {"A": "-", "B": "-"}
REBUILD = measure.REBUILD_CASES
LISTS = measure.LIST_CASES
ALL = REBUILD + LISTS


def fmt_ms3(us):
    return f"{us // 1000}.{us % 1000:03d}"


def fmt_duration(ns):
    """Như `impl Debug for Duration`."""
    for unit, scale, digits in (("s", 10**9, 9), ("ms", 10**6, 6), ("µs", 10**3, 3)):
        if ns >= scale:
            whole, frac = divmod(ns, scale)
            frac = f"{frac:0{digits}d}".rstrip("0")
            return f"{whole}.{frac}{unit}" if frac else f"{whole}{unit}"
    return f"{ns}ns"


# --- sinh dữ liệu ---------------------------------------------------------------------------------------------------


def gen_values(rng, case, base, ratio, jitter, version):
    """Số của một ca trong một lần chạy: rebuild theo µs (p50, p95), list theo ns (p50, p95, p99) với chữ số cuối khác 0."""
    r = ratio if version == "B" else Fraction(1)
    p50 = base * r * (1 + Fraction(rng.randint(-jitter, jitter), 10000))
    if case in REBUILD:
        p50 = max(1, round(p50))
        return [p50, p50 + rng.randint(0, 300)]
    p50 = max(11, round(p50 * 1000))
    p50 += 1 if p50 % 10 == 0 else 0
    p95 = p50 + rng.randint(0, 300000) // 10 * 10 + rng.randint(1, 9)
    return [p50, p95, p95 + rng.randint(0, 3000) // 10 * 10 + rng.randint(1, 9) if rng.random() < 0.5 else p95]


SCENARIOS = {
    # tên: (tỉ lệ B/A theo ca, nhiễu cùng bản (phần vạn), xác suất một lần chạy bẩn vì tải, số vòng). `target`: ca được
    # chọn chung cho cả hai lượt của một cặp (ca chậm của "fail", ca có độ trải lớn của "wide").
    "pass": lambda rng, target: ({c: Fraction(10000 + rng.randint(-100, 150), 10000) for c in ALL}, 20, 0.004, rng.randint(13, 16)),
    "edge": lambda rng, target: ({c: Fraction(102, 100) for c in ALL}, 0, 0.0, rng.randint(12, 14)),
    "fail": lambda rng, target: ({c: Fraction(105 if c == target else 100, 100) for c in ALL}, 20, 0.004, rng.randint(13, 16)),
    "wide": lambda rng, target: ({c: Fraction(1) for c in ALL}, 20, 0.0, rng.randint(12, 14)),
    "short": lambda rng, target: ({c: Fraction(1) for c in ALL}, 20, 0.02, rng.randint(3, 13)),
    "noisy": lambda rng, target: ({c: Fraction(1) for c in ALL}, 250, 0.03, rng.randint(12, 15)),
}


def gen_pass(rng, scenario, number, target):
    ratios, jitter, dirty, nrounds = SCENARIOS[scenario](rng, target)
    wide = scenario == "wide"
    wide_case = target
    calib_ok = rng.random() < 0.85
    calib = ("0.012", "1.004", "1.997") if calib_ok else ("0.512", "1.004", "1.997")
    # Bội của 50 µs: tỉ lệ 1,02 của "edge" ra số nguyên đúng (ca rebuild), nên trung vị chạm đúng ngưỡng +2 %.
    bases = {c: rng.randint(16, 100) * 50 for c in ALL}
    rounds = []
    for n in range(1, nrounds + 1):
        round_ = {}
        spread = Fraction(rng.choice([-1, 1]) * rng.randint(0, 900), 10000) if wide else Fraction(0)
        for label in ("A1", "A2", "B1", "B2"):
            run = {"load": [], "ext": []}
            for _bench in ("bench_rebuild", "bench_list_frames"):
                bad = rng.random() < dirty
                run["load"] += [f"0.{rng.randint(1, 99):02d}", "1.02" if bad and rng.random() < 0.5 else f"0.{rng.randint(1, 99):02d}"]
                run["ext"].append("1.300" if bad else f"0.{rng.randint(0, 400):03d}")
            for c in ALL:
                ratio = ratios[c] + (spread + Fraction(4, 100) if wide and c == wide_case else 0)
                run[c] = gen_values(rng, c, bases[c], ratio, jitter, label[0])
            round_[label] = run
        rounds.append(round_)
    partial = rng.random() < 0.2
    return {"number": number, "calib": calib, "rounds": rounds, "partial": partial,
            "reason": "deadline" if partial or rng.random() < 0.5 else "clean"}


def run_body(run, bench):
    # Như libtest với --nocapture: `test <tên> ... ` không xuống dòng, dòng in đầu tiên của bench dính sau nó, "ok" ở dòng riêng.
    lines = ["", "running 1 test"]
    if bench == "bench_rebuild":
        out = ["bench_rebuild: N=10000, 100 khung/loại sau 10 khung khởi động (thời gian handle(RedrawRequested))"]
        for c in REBUILD:
            shape, kind = c.split()
            p50, p95 = run[c]
            out.append(f"{shape}\t{kind}\tp50={fmt_ms3(p50)} ms\tp95={fmt_ms3(p95)} ms")
        out[0] = "test rebuild_frame_bench ... " + out[0]
    else:
        out = []
        for c in LISTS:
            p50, p95, p99 = run[c]
            out.append(f"bench {c.split()[1]} (6004 nodes, one frame per sample): p50 {fmt_duration(p50)} p95 {fmt_duration(p95)} p99 {fmt_duration(p99)}")
        out[0] = "test bench_list_frames ... " + out[0]
    lines += out + ["ok", "", "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 1.23s", ""]
    return lines


def timing_log(data, session, t0, order=measure.ORDER):
    out = ["#U-ALLOC timing v1", f"@kit sha256={KIT}",
           "@config host=home1 cpu=5 rustc=rustc_1.96.0_ac68faa20_2026-05-25 glibc=2.35 cmp=main samples=100 n=10000",
           f"@reg label=A sha={SHA_A} patch=-", f"@reg label=B sha={SHA_B} patch=-", f"@session id={session}",
           f"@pass n={data['number']}", "@calib idle={} one={} two={}".format(*data["calib"]),
           "@samples tree=A value=100", "@samples tree=B value=100"]
    t = t0
    for n, round_ in enumerate(data["rounds"], 1):
        out.append(f"@round n={n}")
        for label in order[n % 2]:
            run = round_[label]
            for j, bench in enumerate(("bench_rebuild", "bench_list_frames")):
                t += 1000003
                body = run_body(run, bench)
                out.append(f"@run round={n} label={label} bench={bench} load={run['load'][2 * j]} t={t}")
                out += body
                out.append(f"@end round={n} label={label} bench={bench} exit=0 load={run['load'][2 * j + 1]} ext={run['ext'][j]} sha256={digest(body)}")
    complete = len(data["rounds"])
    if data["partial"]:
        n = complete + 1
        label = measure.ORDER[n % 2][0]
        run = data["rounds"][0]["A1"]
        body = run_body(run, "bench_rebuild")
        out += [f"@round n={n}", f"@run round={n} label={label} bench=bench_rebuild load=0.10 t={t + 7}"] + body
        out.append(f"@end round={n} label={label} bench=bench_rebuild exit=0 load=0.10 ext=0.010 sha256={digest(body)}")
    out.append(f"@stop reason={data['reason']} rounds={complete}")
    return "\n".join(out) + "\n"


# --- mô hình tham chiếu -----------------------------------------------------------------------------------------------

WATCH = ["Flat paint", "Flat rebuild_same", "Keyed rebuild_same", "list scroll", "list rebuild_labels"]


def ref_clean(data, r):
    idle, one, two = (Fraction(x) for x in data["calib"])
    ext_ok = idle * 10 < 3 and abs(one - 1) * 10 <= 3 and abs(two - 2) * 10 <= 3
    if any(Fraction(x) >= 1 for run in r.values() for x in run["load"]):
        return False
    if ext_ok and any(Fraction(x) >= 1 for run in r.values() for x in run["ext"]):
        return False
    for c in WATCH:
        for v in "AB":
            x, y = r[v + "1"][c][0], r[v + "2"][c][0]
            if max(x, y) * 100 > min(x, y) * 103:
                return False
    return True


def ref_bounds(n):
    """Chỉ số k của khoảng thống kê thứ tự: k lớn nhất <= n//2 với P(Bin(n, 1/2) < k) <= 2,5 %."""
    best, cdf = 0, 0
    for k in range(1, n // 2 + 1):
        cdf += math.comb(n, k - 1)
        if cdf * 40 <= 2**n:
            best = k
        else:
            break
    return best


def ref_summary(data, case):
    rounds = [r for r in data["rounds"] if ref_clean(data, r)]
    ch = sorted(Fraction(r["B1"][case][0] + r["B2"][case][0], r["A1"][case][0] + r["A2"][case][0]) - 1 for r in rounds)
    n = len(ch)
    if not n:
        return dict(n=0)
    mid = ch[n // 2] if n % 2 else (ch[n // 2 - 1] + ch[n // 2]) / 2
    k = ref_bounds(n)
    lo, hi = (ch[k - 1], ch[n - k]) if k else (None, None)
    enough = n >= 12 and k > 0 and (mid - lo) * 50 <= 1 and (hi - mid) * 50 <= 1
    same = max(abs(Fraction(r[v + "1"][case][0], r[v + "2"][case][0]) - 1) for r in rounds for v in "AB")
    return dict(n=n, mid=mid, enough=enough, same=same, hi=hi)


def ref_verdict(d1, d2, case):
    s1, s2 = ref_summary(d1, case), ref_summary(d2, case)
    big = lambda s: s["mid"] * 50 > 1  # noqa: E731
    if s1["n"] and s2["n"] and s1["enough"] and s2["enough"]:
        if big(s1) and big(s2):
            return "KHÔNG ĐẠT"
    if s1["n"] >= 12 and s2["n"] >= 12 and big(s1) and big(s2) and s1["mid"] > s1["same"] and s2["mid"] > s2["same"]:
        return "KHÔNG ĐẠT"
    if s1["n"] and s2["n"] and s1["enough"] and s2["enough"] and not big(s1) and not big(s2):
        return "ĐẠT"
    return "CHƯA ĐỦ DỮ LIỆU"


def ref_overall(d1, d2):
    order = ["KHÔNG ĐẠT", "CHƯA ĐỦ DỮ LIỆU", "ĐẠT"]
    return min((ref_verdict(d1, d2, c) for c in ALL), key=order.index)


def kit_verdicts(text1, text2, verify=True):
    p1 = measure.parse("l1", text1, verify_digest=verify)
    p2 = measure.parse("l2", text2, verify_digest=verify)
    out, overall = measure.conclude(measure.check([p1, p2], SHA, KIT, PATCH))
    return {c: v[0] for c, v in out.items()}, overall


def pair(rng, s1, s2):
    target = rng.choice(ALL)
    d1, d2 = gen_pass(rng, s1, 1, target), gen_pass(rng, s2, 2, target)
    return d1, d2, timing_log(d1, f"{rng.getrandbits(128):032x}", 10**18), timing_log(d2, f"{rng.getrandbits(128):032x}", 2 * 10**18)


class ReferenceModel(unittest.TestCase):
    def test_parser_matches_reference_on_random_logs(self):
        rng = random.Random(20261220)
        counts = {"ĐẠT": 0, "KHÔNG ĐẠT": 0, "CHƯA ĐỦ DỮ LIỆU": 0}
        cases_seen = {}
        branches = {"không đạt nhờ vế hai": 0, "trung vị đúng +2 %": 0}
        plans = {"ĐẠT": [("pass", "pass"), ("edge", "edge"), ("pass", "edge")],
                 "KHÔNG ĐẠT": [("fail", "fail"), ("wide", "wide")],
                 "CHƯA ĐỦ DỮ LIỆU": [("short", "pass"), ("noisy", "pass"), ("pass", "fail"), ("short", "short")]}
        tries = 0
        while min(counts.values()) < 300:
            tries += 1
            self.assertLess(tries, 6000, f"không phủ đủ nhánh: {counts}")
            want = min(counts, key=counts.get)
            d1, d2, t1, t2 = pair(rng, *rng.choice(plans[want]))
            per_case, overall = kit_verdicts(t1, t2)
            for c in ALL:
                expected = ref_verdict(d1, d2, c)
                self.assertEqual(per_case[c], expected, f"ca {c}, lần {tries}")
                cases_seen[(c, expected)] = cases_seen.get((c, expected), 0) + 1
                s1, s2 = ref_summary(d1, c), ref_summary(d2, c)
                if expected == "KHÔNG ĐẠT" and not (s1.get("enough") and s2.get("enough")):
                    branches["không đạt nhờ vế hai"] += 1
                if s1.get("enough") and s2.get("enough") and s1["mid"] == Fraction(1, 50) and s2["mid"] == Fraction(1, 50):
                    branches["trung vị đúng +2 %"] += 1
            self.assertEqual(overall, ref_overall(d1, d2))
            counts[overall] += 1
        self.assertGreaterEqual(min(counts.values()), 300, counts)
        # Vế hai của KHÔNG ĐẠT (đủ vòng sạch, không đủ phân giải, trung vị > 2 % và > chênh cùng bản) và biên đúng +2 %
        # (ĐẠT vì "<=") phải được chạm.
        self.assertGreaterEqual(min(branches.values()), 30, branches)
        # Nhánh KHÔNG ĐẠT thứ hai (đủ vòng sạch, không đủ phân giải, trung vị > 2 % và > chênh cùng bản) phải được chạm.
        print(f"\nmô hình tham chiếu (thời gian): {tries} cặp log, theo kết luận chung {counts}; {branches}")


# --- đột biến hoá trường ------------------------------------------------------------------------------------------------

RANK = measure.RANK


def mutate(rng, text):
    """Một biến đổi ngẫu nhiên của một log; trả (văn bản mới, loại, mô tả cho miễn trừ)."""
    lines = text.split("\n")[:-1]
    kind = rng.choice(["xoá dòng", "nhân đôi", "đổi nhãn", "đổi đơn vị", "đổi SHA", "chèn NaN", "đảo thứ tự", "cắt cụt", "đổi chỗ số đo", "đổi khoá"])
    note = None
    if kind == "xoá dòng":
        del lines[rng.randrange(len(lines))]
    elif kind == "nhân đôi":
        i = rng.randrange(len(lines))
        lines.insert(i, lines[i])
    elif kind == "đổi nhãn":
        idx = [i for i, l in enumerate(lines) if "label=" in l]
        i = rng.choice(idx)
        old = lines[i].split("label=")[1].split()[0]
        new = rng.choice([x for x in ("A", "B", "A1", "A2", "B1", "B2", "C") if x != old])
        lines[i] = lines[i].replace(f"label={old}", f"label={new}", 1)
    elif kind == "đổi đơn vị":
        idx = [i for i, l in enumerate(lines) if " ms" in l or "ms " in l or "µs" in l or "ns " in l]
        i = rng.choice(idx)
        units = ["ns", "µs", "ms", "s"]
        old = rng.choice([u for u in units if u in lines[i]])
        new = rng.choice([u for u in units if u != old])
        lines[i] = lines[i].replace(old, new, 1)
        note = ("unit", lines[i])
    elif kind == "đổi SHA":
        idx = [i for i, l in enumerate(lines) if "sha=" in l or "sha256=" in l]
        i = rng.choice(idx)
        key = "sha256=" if "sha256=" in lines[i] else "sha="
        head, tail = lines[i].split(key, 1)
        val = tail.split()[0]
        flipped = val[:-1] + ("0" if val[-1] != "0" else "1")
        lines[i] = head + key + flipped + tail[len(val):]
    elif kind == "chèn NaN":
        i = rng.randrange(len(lines))
        nums = [m for m in __import__("re").finditer(r"\d+(\.\d+)?", lines[i])]
        if nums and rng.random() < 0.8:
            m = rng.choice(nums)
            lines[i] = lines[i][: m.start()] + "NaN" + lines[i][m.end():]
        else:
            lines.insert(i, "p50=NaN ms" if rng.random() < 0.5 else "NaN")
    elif kind == "đảo thứ tự":
        i = rng.randrange(len(lines) - 1)
        j = i + 1 if rng.random() < 0.5 else rng.randrange(len(lines))
        lines[i], lines[j] = lines[j], lines[i]
        note = ("swap", lines[i], lines[j])
    elif kind == "cắt cụt":
        cut = rng.randrange(len(text))
        return text[:cut], kind, None
    elif kind == "đổi chỗ số đo":
        # Hai dòng số đo cùng ca ở hai lần chạy khác nhau: dạng hợp lệ, chỉ băm từng lần chạy bắt được.
        idx = [i for i, l in enumerate(lines) if "p50" in l]
        i = rng.choice(idx)
        case = lines[i].split("p50")[0]
        same = [j for j in idx if j != i and lines[j].split("p50")[0] == case]
        j = rng.choice(same)
        lines[i], lines[j] = lines[j], lines[i]
        note = ("swap", lines[i], lines[j])
    else:
        idx = [i for i, l in enumerate(lines) if l.startswith("@") and "=" in l]
        i = rng.choice(idx)
        head, _, rest = lines[i].partition(" ")
        parts = rest.split(" ")
        k = rng.randrange(len(parts))
        key = parts[k].split("=")[0]
        parts[k] = parts[k].replace(key, key + "x", 1) if rng.random() < 0.5 else parts[k].replace(key, key.upper(), 1)
        lines[i] = head + " " + " ".join(parts)
    return "\n".join(lines) + "\n", kind, note


def exempt(note):
    """Biến đổi được miễn khi KHÔNG kiểm băm từng lần chạy (có lý do): ngoài các trường hợp này, định luật phải giữ.

    - `swap` hai dòng số đo cùng ca ở hai lần chạy khác nhau (vd. Flat paint của A1 và B1): log vẫn đúng dạng và đủ khoá,
      không ràng buộc ngữ nghĩa nào phân biệt được; chỉ băm `sha256` của @end bắt được.
    """
    if note is None:
        return False
    if note[0] == "swap":
        a, b = note[1], note[2]
        return "p50" in a and "p50" in b and a.split("p50")[0] == b.split("p50")[0]
    return False


class Mutations(unittest.TestCase):
    def run_mutations(self, verify, n, seed):
        rng = random.Random(seed)
        bases = []
        for plan in (("pass", "pass"), ("fail", "fail"), ("short", "pass"), ("wide", "wide"), ("edge", "pass")):
            d1, d2, t1, t2 = pair(rng, *plan)
            per_case, overall = kit_verdicts(t1, t2, verify)
            bases.append((t1, t2, per_case))
        stats = {"từ chối": 0, "không tốt lên": 0, "miễn": 0}
        kinds = {}
        for k in range(n):
            t1, t2, base = bases[k % len(bases)]
            which = rng.random() < 0.5
            text, kind, note = mutate(rng, t1 if which else t2)
            kinds[kind] = kinds.get(kind, 0) + 1
            m1, m2 = (text, t2) if which else (t1, text)
            try:
                per_case, _ = kit_verdicts(m1, m2, verify)
            except LogError:
                stats["từ chối"] += 1
                continue
            better = [c for c in ALL if RANK[per_case[c]] > RANK[base[c]]]
            if not better:
                stats["không tốt lên"] += 1
                continue
            if not verify and exempt(note):
                stats["miễn"] += 1
                continue
            self.fail(f"đột biến {kind} làm kết luận tốt lên ở {better}: {note}")
        return stats, kinds

    def test_field_mutations_with_digest(self):
        stats, kinds = self.run_mutations(True, 2100, 7)
        self.assertEqual(stats["miễn"], 0)
        self.assertGreaterEqual(sum(stats.values()), 2000)
        print(f"\nđột biến (thời gian, kiểm băm): {stats}; loại {kinds}")

    def test_field_mutations_semantic_only(self):
        stats, kinds = self.run_mutations(False, 2100, 8)
        self.assertGreaterEqual(sum(stats.values()), 2000)
        print(f"\nđột biến (thời gian, không kiểm băm): {stats}; loại {kinds}")

    def test_same_pass_twice_rejected_after_normalisation(self):
        rng = random.Random(3)
        d1, _, t1, _ = pair(rng, "pass", "pass")
        variants = [
            t1,
            t1.replace("@pass n=1", "@pass n=2"),  # đổi số lượt: id phiên và thời điểm vẫn trùng
            t1.replace("@pass n=1", "@pass n=2").replace(t1.split("@session id=")[1][:32], "f" * 32),  # thời điểm trùng
        ]
        for v in variants:
            with self.assertRaises(LogError, msg=v[:200]):
                kit_verdicts(t1, v)


class Format(unittest.TestCase):
    def setUp(self):
        rng = random.Random(11)
        self.d1, self.d2, self.t1, self.t2 = pair(rng, "pass", "pass")

    def reject(self, t1, t2=None, verify=True):
        with self.assertRaises(LogError):
            kit_verdicts(t1, t2 or self.t2, verify)

    def test_valid_pair_reads(self):
        per_case, overall = kit_verdicts(self.t1, self.t2)
        self.assertEqual(set(per_case), set(ALL))

    def test_duration_debug_form(self):
        self.assertEqual(measure.duration("1", "234567", "ms", "x"), Fraction("1.234567"))
        for whole, frac, unit in (("1", "2345678", "ms"), ("1", "2340", "ms"), ("0", "5", "ms"), ("1000", None, "µs"), ("1", "5", "ns")):
            with self.assertRaises(LogError):
                measure.duration(whole, frac, unit, "x")

    def test_unreversed_even_round_rejected(self):
        # Vòng chẵn phải là B1 A1 A2 B2: log mà mọi vòng đều ABBA (không đảo) bị từ chối, kể cả khi băm khớp.
        abba = {1: measure.ORDER[1], 0: measure.ORDER[1]}
        self.reject(timing_log(self.d1, "1" * 32, 10**18, abba))

    def test_registered_sha_and_kit_must_match(self):
        p = [measure.parse("x", self.t1), measure.parse("y", self.t2)]
        measure.check(p, SHA, KIT, PATCH)
        for sha, kit, patch in (({"A": "c" * 40, "B": SHA_B}, KIT, PATCH), (SHA, "0" * 64, PATCH), ({"A": SHA_A}, KIT, PATCH),
                                (SHA, None, PATCH), (SHA, KIT, None), (SHA, KIT, {"A": "-"}), (SHA, KIT, {"A": "-", "B": "f" * 64})):
            with self.assertRaises(LogError, msg=(sha, kit, patch)):
                measure.check(p, sha, kit, patch)

    def test_cli_requires_kit(self):
        # --kit bắt buộc (QC ualloc-b0 r1 F3): thiếu thì mã thoát 2 trước khi đọc log.
        self.assertEqual(measure.main(["a.log", "b.log", "--sha", f"A={SHA_A}", "--sha", f"B={SHA_B}", "--patch", "A=-",
                                       "--patch", "B=-"]), 2)

    def test_nan_and_negative_rejected(self):
        self.reject(self.t1.replace("load=0.", "load=-0.", 1), verify=False)
        self.reject(self.t1.replace("p50=", "p50=NaN", 1), verify=False)

    def test_truncation_rejected(self):
        for cut in (len(self.t1) // 2, len(self.t1) - 1, len(self.t1) - 30):
            self.reject(self.t1[:cut])

    def test_three_logs_rejected(self):
        with self.assertRaises(LogError):
            measure.load(["a", "b", "c"], SHA, KIT, PATCH)
        p = measure.parse("x", self.t1)
        with self.assertRaises(LogError):
            measure.check([p], SHA, KIT, PATCH)


if __name__ == "__main__":
    unittest.main()
