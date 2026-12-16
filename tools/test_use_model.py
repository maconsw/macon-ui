# Chép từ macon-engine ee325befdd9838109b2936504527e333ba810fcb tools/test_use_model.py (nguyên văn, chỉ thêm các dòng chú thích này); đồng bộ thủ công: thay đổi ở một bên phải đưa sang bên kia.
# `old_module_edges` dưới đây chép từ tools/check_boundaries.py của macon-engine (93c0165), không phải của macon-ui: mô hình này kiểm bộ quét; cổng của repo này được kiểm ở tools/test_check_boundaries.py.
"""Mô hình tham chiếu ngẫu nhiên cho ngữ pháp `use` của `tools/rust_scan.py` (seed cố định; không cần cargo).

`UseGen(seed)` dựng `runtime.rs` gồm vài câu `use` ngẫu nhiên theo ngữ pháp Rust: nhóm lồng nhiều tầng (cả nhóm không
tiền tố `{a, {b, c}}`), `self`, `*`, bí danh `as x`/`as _`, định danh thô `r#x` ở mọi vị trí (tên module, mục, sau dấu
phẩy, bí danh), `::` đầu, comment `/* */` (lồng) và `//`, xuống dòng và khoảng trắng bất kỳ giữa token, `pub`/
`pub(crate)`/`pub(in crate::runtime)`, nhiều câu trên một dòng, `use` trong `fn`, trong `mod { }` (qua
`super::super::`), `$crate` và biến macro `$t` trong `macro_rules!`, tên re-export ở `lib.rs`, tên Unicode. Bộ sinh
giữ TẬP CẠNH BIẾT TRƯỚC: module cấp cao đích. Khoảng 12% mẫu bị làm hỏng (chèn một token lạ hoặc bỏ một `}`); tập
biết trước của chúng là tập của câu chưa hỏng.

Oracle mỗi mẫu:
  1. cạnh của cổng kiến trúc (`module_edges(conservative=True)`) ⊇ tập biết trước;
  2. ⊇ cạnh của bộ quét cũ (`old_module_edges`: `check_boundaries.py` ở origin/main chép nguyên văn) trên cùng cây,
     theo từng (module đích, dòng);
  3. mẫu đúng ngữ pháp: parser chính xác (chế độ thường, dùng cho CODEMAP) cho ĐÚNG tập biết trước, thấy đủ số câu
     và đọc trọn mọi câu (`ok`); mẫu hỏng: ít nhất một câu bị đánh dấu lỗi.
`MUTANTS`: đột biến văn bản của `rust_scan.py` (thay một đoạn mã, nạp lại module); mỗi đột biến phải làm mô hình đỏ.
"""
import collections
import random
import re
import sys
import tempfile
import types
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_scan as rs  # noqa: E402

RS_SOURCE = (Path(__file__).resolve().parent / "rust_scan.py").read_text(encoding="utf-8")

SEEDS = range(2000)
SELF = "runtime"
MODULES = ("gpu", "platform", "headless", "offscreen", "text", "geometry")
REEXPORT = ("Size", "geometry")
LIB = "".join(f"mod {m};\n" for m in (SELF,) + MODULES) + f"pub use {REEXPORT[1]}::{REEXPORT[0]};\n"
ITEMS = ("X", "Gpu", "Error", "inner", "detail", "Z9", "_Hidden", "Ảnh")
KEYWORD_ITEMS = ("type", "match", "fn", "ref")  # chỉ viết được dạng thô `r#type`
ALIASES = ("al", "x2", "r#ref", "Bí")
VIS = ("", "pub ", "pub(crate) ", "pub(super) ", "pub(self) ", "pub(in crate::runtime) ")
SEPS = (" ", "\n", "  ", "\t", " /* c */ ", "/* a /* b */ c */", " // n\n", "\n    ")
JUNK = "@?!%=^~|+.#:"
FEATURES = (
    "r# tên module", "r# mục", "r# sau dấu phẩy", "r# bí danh", "nhóm lồng >= 3 tầng", "nhóm không tiền tố",
    "self trong nhóm", "glob *", "bí danh as x", "as _", "`::` đầu", "comment khối", "comment dòng",
    "xuống dòng giữa token", "pub(..)", "pub(in ..)", "nhiều câu một dòng", "use trong fn", "use trong mod",
    "$crate", "biến macro $t", "super", "re-export ở lib.rs", "tên Unicode", "mẫu hỏng: token lạ", "mẫu hỏng: thiếu }",
)


def _wordy(c):
    return c.isalnum() or c in "_$#"


class UseGen:
    """Một mẫu: `text` (nội dung `runtime.rs`), `edges` (tập biết trước), `count` (số câu `use`), `malformed`."""

    def __init__(self, seed):
        self.rng = random.Random(seed)
        self.feat = collections.Counter()
        self.edges = set()
        self.macro = False
        self.uid = 0
        stmts = [self._stmt() for _ in range(self.rng.randint(1, 4))]
        self.count = len(stmts)
        self.malformed = self.rng.random() < 0.12
        if self.malformed:
            self._break(self.rng.choice(stmts)[1])
        blocks, line = [], []
        for wrap, toks in stmts:
            text = wrap(self._join(toks))
            if line and wrap is _top and self.rng.random() < 0.3:
                self.feat["nhiều câu một dòng"] += 1
                line.append(text)
            else:
                if line:
                    blocks.append(" ".join(line))
                line = [text]
        blocks.append(" ".join(line))
        self.text = "\n".join(blocks) + "\n"

    # ---------------------------------------------------------------------------------------------------- từ vựng
    def _sep(self):
        s = self.rng.choice(SEPS)
        self.feat["comment khối"] += "/*" in s
        self.feat["comment dòng"] += "//" in s
        return s

    def _ws(self):
        return "" if self.rng.random() < 0.55 else self._sep()

    def _join(self, toks):
        out = toks[0]
        for a, b in zip(toks, toks[1:]):
            s = self._sep() if _wordy(a[-1]) and _wordy(b[0]) else self._ws()
            self.feat["xuống dòng giữa token"] += "\n" in s
            out += s + b
        return out

    def _raw(self, name, feature):
        if self.rng.random() < 0.3:
            self.feat[feature] += 1
            return "r#" + name
        return name

    def _item(self):
        if self.rng.random() < 0.15:
            self.feat["r# mục"] += 1
            return "r#" + self.rng.choice(KEYWORD_ITEMS)
        name = self.rng.choice(ITEMS)
        self.feat["tên Unicode"] += not name.isascii()
        return self._raw(name, "r# mục")

    def _alias(self):
        r = self.rng.random()
        if r < 0.12:
            self.feat["as _"] += 1
            return ["as", "_"]
        if r < 0.3:
            self.feat["bí danh as x"] += 1
            a = self.rng.choice(ALIASES)
            self.feat["r# bí danh"] += a.startswith("r#")
            return ["as", a]
        return []

    def _group(self, item, level, allow_self=False):
        """`{ .. }` ở mức lồng `level` (nhóm ngoài cùng là 1)."""
        self.feat["nhóm lồng >= 3 tầng"] += level >= 3
        parts = []
        for i in range(self.rng.randint(1, 4)):
            if allow_self and self.rng.random() < 0.15:
                self.feat["self trong nhóm"] += 1
                toks = ["self"] + self._alias()
            else:
                toks = item()
            if i:
                parts.append(",")
                self.feat["r# sau dấu phẩy"] += toks[0].startswith("r#")
            parts += toks
        if self.rng.random() < 0.3:
            parts.append(",")
        return ["{"] + parts + ["}"]

    # ------------------------------------------------------------------------------------------------------ cây
    def _item_tree(self, depth, level):
        """Cây dưới một module (không thêm cạnh)."""
        r = self.rng.random()
        if depth < 4 and r < 0.25:
            return self._group(lambda: self._item_tree(depth + 1, level + 1), level + 1, allow_self=True)
        if r < 0.33:
            self.feat["glob *"] += 1
            return ["*"]
        if self.macro and r < 0.38:
            self.feat["biến macro $t"] += 1
            return ["$t"]
        if depth < 4 and r < 0.6:
            return [self._item(), "::"] + self._item_tree(depth + 1, level)
        return [self._item()] + self._alias()

    def _crate_tree(self, level):
        """Cây ở gốc crate (sau `crate::`): đầu mỗi nhánh là module đích."""
        r = self.rng.random()
        if level < 4 and r < 0.3:
            if level:
                self.feat["nhóm không tiền tố"] += 1
            return self._group(lambda: self._crate_tree(level + 1), level + 1)
        if r < 0.35:
            self.feat["glob *"] += 1
            return ["*"]
        if self.macro and r < 0.4:
            self.feat["biến macro $t"] += 1
            return ["$t"]
        if r < 0.46:
            self.feat["re-export ở lib.rs"] += 1
            self.edges.add(REEXPORT[1])
            return [REEXPORT[0]] + self._alias()
        if r < 0.5:
            return [self._raw(SELF, "r# tên module"), "::"] + self._item_tree(0, level)
        m = self.rng.choice(MODULES)
        self.edges.add(m)
        name = self._raw(m, "r# tên module")
        if r < 0.62:
            return [name] + self._alias()
        return [name, "::"] + self._item_tree(0, level)

    def _root(self, where, allow_group=True):
        kinds = ["crate", "super", "self", "extern"] + (["group"] if allow_group else [])
        kind = self.rng.choice(kinds)
        if kind == "crate":
            return ["crate", "::"] + self._crate_tree(0)
        if kind == "super":
            self.feat["super"] += 1
            return (["super", "::", "super", "::"] if where == "mod" else ["super", "::"]) + self._crate_tree(0)
        if kind == "self":
            return ["self", "::"] + self._item_tree(0, 0)
        if kind == "extern":
            lead = self.rng.random() < 0.4
            self.feat["`::` đầu"] += lead
            return (["::"] if lead else []) + [self.rng.choice(("std", "core")), "::"] + self._item_tree(0, 0)
        parts = []
        for i in range(self.rng.randint(1, 3)):
            parts += ([","] if i else []) + self._root(where, allow_group=False)
        return ["{"] + parts + ["}"]

    def _stmt(self):
        """(hàm bọc, token của câu) cho một câu `use` ở một chỗ ngẫu nhiên."""
        self.uid += 1
        where = self.rng.choice(("top", "top", "fn", "mod", "macro"))
        self.macro = where == "macro"
        if self.macro:
            self.feat["$crate"] += 1
            body = ["$crate", "::"] + self._crate_tree(0)
        else:
            body = self._root(where)
        vis = self.rng.choice(VIS) if where in ("top", "mod") else ""
        self.feat["pub(..)"] += vis.startswith("pub(")
        self.feat["pub(in ..)"] += "(in " in vis
        toks = ([vis] if vis else []) + ["use"] + body + [";"]
        self.macro = False
        k = self.uid
        if where == "fn":
            self.feat["use trong fn"] += 1
            return (lambda s: f"fn f{k}() {{\n    {s}\n}}"), toks
        if where == "mod":
            self.feat["use trong mod"] += 1
            return (lambda s: f"mod l{k} {{\n    {s}\n}}"), toks
        if where == "macro":
            return (lambda s: f"macro_rules! m{k} {{\n    ($t:ident) => {{ {s} }};\n}}"), toks
        return _top, toks

    def _break(self, toks):
        """Làm hỏng câu: chèn một token lạ sau `use`, hoặc bỏ một `}`."""
        closes = [i for i, t in enumerate(toks) if t == "}"]
        if closes and self.rng.random() < 0.4:
            self.feat["mẫu hỏng: thiếu }"] += 1
            del toks[self.rng.choice(closes)]
            return
        self.feat["mẫu hỏng: token lạ"] += 1
        toks.insert(self.rng.randint(toks.index("use") + 1, len(toks) - 1), self.rng.choice(JUNK))


def _top(s):
    return s


# ---------------------------------------------------------------------------------------------------- bộ quét cũ
# `tools/check_boundaries.py` ở origin/main (93c0165), chép nguyên văn phần đồ thị module.
_OLD_LINE_COMMENT = re.compile(r"//.*")
_OLD_CFG_TEST_MOD = re.compile(r"#\[cfg\(test\)\]\s*(?:pub\s+)?mod\s+\w+\s*\{")
_OLD_CRATE_REF = re.compile(r"\bcrate::(\w+)")
_OLD_CRATE_GROUP = re.compile(r"\bcrate::\{")


def _old_strip_cfg_test(text):
    out, i = [], 0
    while True:
        m = _OLD_CFG_TEST_MOD.search(text, i)
        if not m:
            out.append(text[i:])
            return "".join(out)
        out.append(text[i:m.start()])
        depth, j = 1, m.end()
        while j < len(text) and depth:
            depth += (text[j] == "{") - (text[j] == "}")
            j += 1
        out.append("\n" * text.count("\n", m.start(), j))
        i = j


def _old_source(path):
    text = "\n".join(_OLD_LINE_COMMENT.sub("", line) for line in path.read_text(encoding="utf-8").splitlines())
    return _old_strip_cfg_test(text)


def _old_module_of(path, src):
    first = path.relative_to(src).parts[0]
    return first[:-3] if first.endswith(".rs") else first


def _old_group_heads(text, start):
    heads, depth, token, j = [], 1, "", start
    while j < len(text) and depth:
        c = text[j]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        if depth == 1 and c in ",}" or depth == 0:
            m = re.match(r"\s*(\w+)", token)
            if m:
                heads.append(m.group(1))
            token = ""
        elif depth >= 1 and (depth == 1 or c not in ""):
            if depth == 1:
                token += c
        j += 1
    return heads


def old_module_edges(src):
    src = Path(src)
    edges = {}
    for path in sorted(src.rglob("*.rs")):
        mod = _old_module_of(path, src)
        if mod == "lib":
            continue
        text = _old_source(path)

        def add(target, pos, mod=mod, path=path, text=text):
            if target != mod and target not in ("self", "super"):
                edges.setdefault((mod, target), []).append((path.as_posix(), text.count("\n", 0, pos) + 1))

        for m in _OLD_CRATE_REF.finditer(text):
            add(m.group(1), m.start())
        for m in _OLD_CRATE_GROUP.finditer(text):
            for head in _old_group_heads(text, m.end()):
                add(head, m.start())
    return edges


# ------------------------------------------------------------------------------------------------------ oracle


def _from_self(edges):
    return {b for a, b in edges if a == SELF}


def _sites(edges, only=None):
    return {(b, n) for (a, b), v in edges.items() if a == SELF and (only is None or b in only) for _, n in v}


def use_discrepancies(scan, gen, src):
    """Chỗ bộ quét `scan` (module `rust_scan` hoặc đột biến của nó) lệch oracle trên mẫu `gen` (cây tại `src`)."""
    (src / "runtime.rs").write_text(gen.text, encoding="utf-8", newline="")
    c = scan.Crate(src)
    plain = _from_self(scan.module_edges(c))
    safe_edges = scan.module_edges(c, conservative=True)
    safe = _from_self(safe_edges)
    bad = []
    if not gen.edges <= safe:
        bad.append(f"cổng kiến trúc thiếu cạnh tới {sorted(gen.edges - safe)}")
    lost = _sites(old_module_edges(src), MODULES) - _sites(safe_edges)
    if lost:
        bad.append(f"ít hơn bộ quét cũ: {sorted(lost)}")
    stmts = scan.use_statements(scan.mask(gen.text))
    if gen.malformed:
        if all(s.ok for s in stmts):
            bad.append("câu hỏng không bị đánh dấu lỗi")
    else:
        if plain != gen.edges:
            bad.append(f"parser chính xác: {sorted(plain)} != biết trước {sorted(gen.edges)}")
        if len(stmts) != gen.count:
            bad.append(f"thấy {len(stmts)}/{gen.count} câu use")
        if not all(s.ok for s in stmts):
            bad.append("câu đúng ngữ pháp bị đánh dấu lỗi")
    return bad


def run_samples(scan=rs, seeds=SEEDS, stop_at_first=False):
    failures, stats = [], collections.Counter()
    with tempfile.TemporaryDirectory() as d:
        src = Path(d) / "src"
        src.mkdir()
        (src / "lib.rs").write_text(LIB, encoding="utf-8")
        for m in MODULES:
            (src / f"{m}.rs").write_text("", encoding="utf-8")
        for seed in seeds:
            gen = UseGen(seed)
            stats.update(gen.feat)
            stats["mẫu hỏng"] += gen.malformed
            bad = use_discrepancies(scan, gen, src)
            if bad:
                failures.append((seed, bad[:2], gen.text))
                if stop_at_first:
                    break
    return failures, stats


def mutant(*edits):
    """`rust_scan` với các thay thế văn bản `(cũ, mới)`; mỗi đoạn `cũ` phải có đúng một lần trong mã."""
    src = RS_SOURCE
    for old, new in edits:
        assert src.count(old) == 1, f"đoạn đột biến không còn khớp đúng một lần: {old!r}"
        src = src.replace(old, new)
    mod = types.ModuleType("rust_scan_mutant")
    exec(compile(src, "rust_scan_mutant.py", "exec"), mod.__dict__)
    return mod


_SKIP_GROUP = (
    "            if tok == \",\":\n                self.k += 1\n",
    "            if tok == \",\":\n                self.k += 1\n"
    "                if sum({\"{\": 1, \"}\": -1}.get(t[0], 0) for t in self.toks[:start]) >= 2:  # nhóm lồng\n"
    "                    depth = 1\n"
    "                    while depth and self._peek()[0] not in (None, \";\"):\n"
    "                        depth += {\"{\": 1, \"}\": -1}.get(self._peek()[0], 0)\n"
    "                        self.k += 1\n"
    "                    return\n",
)
MUTANTS = {
    "tokenizer không nhận `r#` (lỗi r3)": [(r"|r#[^\W\d]\w*|", "|")],
    "không chuẩn hoá `r#x` về `x`": [('return name[2:] if name.startswith("r#") else name', "return name")],
    "tokenizer dừng im lặng ở ký tự lạ (lỗi r3)": [(r"|(?P<x>\S))", ")")],
    "bỏ đường bảo thủ (bản cũ + câu lỗi)": [
        ("literal = legacy_refs(code)", "literal = []"), ("for name, pos in malformed_refs(stmts):", "for name, pos in []:"),
    ],
    "bỏ tên module của câu lỗi": [("return [(n, p) for st in stmts if not st.ok for n, p in st.idents]", "return []")],
    "bỏ nhánh sau dấu phẩy ở nhóm lồng": [_SKIP_GROUP],
    "bỏ `::` đầu": [('        if self._peek()[0] == "::":  # `::` đầu\n            self.k += 1\n', "")],
    "thiếu `}` không đánh dấu câu lỗi": [("self.ok = False  # thiếu `}`", "pass")],
    "ngoặc của câu `use` hỏng đóng khối `mod { }`": [("text = _use_brace_free(masked)", "text = masked")],
}


class UseModel(unittest.TestCase):
    """Bộ quét khớp mô hình tham chiếu `use` trên 2.000 mẫu seed cố định; mỗi đột biến bị mô hình bắt."""

    def test_scanner_matches_the_use_model_on_fixed_seeds(self):
        failures, stats = run_samples()
        summary = [(s, b) for s, b, _ in failures]
        self.assertEqual(failures[:2], [], f"{len(failures)}/{len(SEEDS)} mẫu lệch: {summary[:20]}")
        for feature in FEATURES:  # bộ sinh thật sự phủ từng dạng (không âm thầm teo lại)
            self.assertGreaterEqual(stats[feature], 20, (feature, dict(stats)))
        self.assertGreaterEqual(stats["mẫu hỏng"], 150, dict(stats))

    def test_each_mutant_of_the_use_scanner_is_caught(self):
        self.assertGreaterEqual(len(MUTANTS), 5)
        for name, edits in MUTANTS.items():
            with self.subTest(mutant=name):
                failures, _ = run_samples(mutant(*edits), stop_at_first=True)
                self.assertTrue(failures, f"đột biến không bị bắt: {name}")

    def test_the_old_scanner_fixture_sees_the_r3_regression_case(self):
        # mốc: bản cũ thấy `runtime -> gpu` trong nhóm có tên thô (bản r3 bỏ sót); bộ quét mới phải thấy như vậy
        with tempfile.TemporaryDirectory() as d:
            src = Path(d)
            (src / "lib.rs").write_text("mod runtime;\nmod gpu;\nmod error;\n", encoding="utf-8")
            (src / "runtime.rs").write_text("use crate::{error::r#Error, gpu::Gpu};\n", encoding="utf-8")
            for m in ("gpu", "error"):
                (src / f"{m}.rs").write_text("", encoding="utf-8")
            self.assertIn(("runtime", "gpu"), old_module_edges(src))
            self.assertIn(("runtime", "gpu"), rs.module_edges(rs.Crate(src), conservative=True))
            self.assertIn(("runtime", "gpu"), rs.module_edges(rs.Crate(src)))


if __name__ == "__main__":
    unittest.main()
