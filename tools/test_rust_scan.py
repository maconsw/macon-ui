# Chép từ macon-engine ee325befdd9838109b2936504527e333ba810fcb tools/test_rust_scan.py (nguyên văn, chỉ thêm các dòng chú thích này); đồng bộ thủ công: thay đổi ở một bên phải đưa sang bên kia.
"""Test cho tools/rust_scan.py: bộ quét văn bản Rust dùng chung (cây giả trong thư mục tạm; không cần cargo).

Mỗi dạng đường dẫn có một test riêng: bỏ cách xử lý dạng đó trong `rust_scan` (đột biến) thì test của nó đỏ.
`ScopeModel`: mô hình tham chiếu ngẫu nhiên (seed cố định) cho phạm vi `cfg(test)`, kèm các đột biến phải bị bắt.
"""
import collections
import random
import re
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_scan as rs  # noqa: E402


def write_tree(root, files):
    root = Path(root)
    for rel, content in files.items():
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(content, encoding="utf-8", newline="")
    return root


class Mask(unittest.TestCase):
    def test_same_length_and_newlines_kept(self):
        text = 'let a = "x\ny"; // c\n/* d\n e */ let b = \'{\';\n'
        m = rs.mask(text)
        self.assertEqual(len(m), len(text))
        self.assertEqual(m.count("\n"), text.count("\n"))

    def test_line_block_and_nested_block_comments_are_blanked(self):
        m = rs.mask("a // crate::x\nb /* crate::y /* crate::z */ crate::w */ c\n")
        self.assertNotIn("crate", m)
        self.assertIn("a", m)
        self.assertIn("c", m)

    def test_doc_comments_are_blanked(self):
        self.assertNotIn("crate", rs.mask("/// [`crate::x`]\n//! crate::y\nfn f() {}\n"))

    def test_string_contents_blanked_but_quotes_kept(self):
        m = rs.mask('let s = "crate::x { // not a comment";\nlet t = 1;\n')
        self.assertNotIn("crate", m)
        self.assertIn('""', m.replace(" ", ""))
        self.assertIn("let t = 1;", m)

    def test_escaped_quote_in_string(self):
        m = rs.mask('let s = "a\\"crate::x"; crate::y::f();\n')
        self.assertNotIn("crate::x", m)
        self.assertIn("crate::y", m)

    def test_raw_and_byte_strings(self):
        m = rs.mask('let a = r#"crate::x "quoted" "#; let b = br"crate::y"; let c = b"crate::z"; crate::k::f();\n')
        self.assertNotIn("crate::x", m)
        self.assertNotIn("crate::y", m)
        self.assertNotIn("crate::z", m)
        self.assertIn("crate::k", m)

    def test_char_literals_with_braces_are_blanked_but_lifetimes_kept(self):
        m = rs.mask("fn f<'a>(x: &'a str) -> char { if x.is_empty() { '{' } else { '\\'' } }\n")
        self.assertEqual(m.count("{"), m.count("}"))
        self.assertIn("'a", m)

    def test_identifier_ending_in_r_is_not_raw_string(self):
        m = rs.mask('let bar = 1; let s = "q"; crate::x::f();\n')
        self.assertIn("crate::x", m)


class CfgTest(unittest.TestCase):
    def strip(self, text):
        return rs.strip_cfg_test(rs.mask(text))

    def test_inline_test_module_removed_lines_kept(self):
        text = "#[cfg(test)]\nmod tests {\n    use crate::b::X;\n    fn t() { if true {} }\n}\nuse crate::c::Y;\n"
        out = self.strip(text)
        self.assertNotIn("crate::b", out)
        self.assertIn("crate::c", out)
        self.assertEqual(out.count("\n"), text.count("\n"))

    def test_test_only_use_fn_impl_and_statement_removed(self):
        text = (
            "#[cfg(test)]\nuse crate::a::A;\n"
            "#[cfg(test)]\n#[derive(Debug)]\nfn helper() { crate::b::f(); }\n"
            "#[cfg(test)]\nimpl X { fn g() { crate::c::f(); } }\n"
            "fn prod() {\n    #[cfg(test)]\n    crate::d::note();\n    crate::e::run();\n}\n"
        )
        out = self.strip(text)
        for gone in ("crate::a", "crate::b", "crate::c", "crate::d"):
            self.assertNotIn(gone, out)
        self.assertIn("crate::e", out)

    def test_test_only_struct_field_removed(self):
        out = self.strip("struct S {\n    #[cfg(test)]\n    probe: crate::a::P,\n    real: crate::b::R,\n}\n")
        self.assertNotIn("crate::a", out)
        self.assertIn("crate::b", out)

    def test_other_cfg_forms_are_kept(self):
        out = self.strip("#[cfg(not(test))]\nuse crate::a::A;\n#[cfg(any(test, feature = \"x\"))]\nuse crate::b::B;\n")
        self.assertIn("crate::a", out)
        self.assertIn("crate::b", out)

    def test_test_only_const_static_and_let_with_several_blocks_removed_entirely(self):
        # hồi quy Codex codemap-r1: điểm kết thúc theo loại mục; `}` đầu tiên không kết thúc `const`/`static`/`let`
        text = (
            "#[cfg(test)]\nconst N: usize = if true { 1 } else { crate::a::N };\n"
            "#[cfg(test)]\nstatic S: X = X { v: 1 }.with(crate::b::Y);\n"
            "fn f() {\n    #[cfg(test)]\n    let v = match k { 0 => { 1 } _ => { crate::c::g() } };\n    crate::e::run();\n}\n"
            "#[cfg(test)]\npub(crate) type T = [u8; { 2 }];\nconst M: usize = crate::d::M;\n"
        )
        out = self.strip(text)
        for gone in ("crate::a", "crate::b", "crate::c", "else", "with", "match"):
            self.assertNotIn(gone, out)
        self.assertIn("crate::d", out)
        self.assertIn("crate::e", out)
        self.assertEqual(out.count("\n"), text.count("\n"))

    def test_test_only_if_statement_is_removed_with_every_else_branch(self):
        # hồi quy Codex codemap-r4: `}` của nhánh `if` từng kết thúc phạm vi, nhánh `else` còn lại thành mã production
        cases = (
            "fn f() { #[cfg(test)] if true { } else { crate::a::run(); } crate::k::run(); }\n",
            "fn f() {\n    #[cfg(test)]\n    if a { crate::a::f(); } else if b { crate::b::f(); } else if c { crate::c::f(); }\n"
            "    else { crate::d::f(); }\n    crate::k::run();\n}\n",
            "fn f() { #[cfg(test)] if let Some(x) = y { } else if let Ok(z) = w { crate::a::f(); } else { crate::b::f(); }\n"
            "    crate::k::run(); if c { } else { crate::e::f(); } }\n",
            "fn f() { match k { #[cfg(test)] 0 => if a { 1 } else { crate::a::g() }, _ => crate::k::g() }; }\n",
            "fn f() { #[cfg(test)] let Some(x) = y else { crate::a::f(); return; }; crate::k::run(); }\n",
        )
        for text in cases:
            with self.subTest(text=text):
                out = self.strip(text)
                for gone in ("crate::a", "crate::b", "crate::c", "crate::d", "else"):
                    self.assertNotIn(gone, out[:out.index("crate::k")])
                self.assertIn("crate::k", out)
                self.assertEqual(out.count("\n"), text.count("\n"))

    def test_if_without_else_still_ends_at_its_block(self):
        out = self.strip("fn f() { #[cfg(test)] if a { crate::a::f(); } crate::b::f(); if c { } else { crate::d::f(); } }\n")
        self.assertNotIn("crate::a", out)
        self.assertIn("crate::b", out)
        self.assertIn("crate::d", out)

    def test_block_items_still_end_at_their_block(self):
        out = self.strip("#[cfg(test)]\nfn t() -> [u8; 2] { [0; 2] }\nuse crate::a::A;\n#[cfg(test)]\nstruct P(u8);\nuse crate::b::B;\n")
        self.assertIn("crate::a", out)
        self.assertIn("crate::b", out)

    def test_semicolon_item_never_strips_past_its_enclosing_block(self):
        out = self.strip("fn f() { #[cfg(test)] let x = 1 }\nuse crate::a::A;\n")  # thiếu `;` (mã sai): dừng ở `}`
        self.assertIn("crate::a", out)

    def test_file_level_cfg_test(self):
        self.assertTrue(rs.file_is_cfg_test(rs.mask("//! Doc.\n#![cfg(test)]\nuse crate::a::A;\n")))
        self.assertTrue(rs.file_is_cfg_test(rs.mask("//! Doc.\n#![allow(dead_code)]\n# ! [cfg(test)]\nuse crate::a::A;\n")))
        self.assertFalse(rs.file_is_cfg_test(rs.mask("//! Doc.\n#![forbid(unsafe_code)]\n")))

    def test_inner_cfg_test_inside_inline_module_covers_only_that_block(self):
        # hồi quy Codex codemap-r2 (chặn): thuộc tính của `fixture` không áp cho cả tệp
        text = "mod fixture {\n    //! Khối thử.\n    #![allow(unused)]\n    #![cfg(test)]\n    use crate::a::A;\n}\nuse crate::b::B;\n"
        self.assertFalse(rs.file_is_cfg_test(rs.mask(text)))
        out = self.strip(text)
        self.assertNotIn("crate::a", out)
        self.assertIn("crate::b", out)
        self.assertEqual(out.count("{"), 1)  # giữ ngoặc của khối

    def test_inner_cfg_test_that_is_not_leading_has_no_scope(self):
        # rustc chỉ nhận thuộc tính trong ở đầu tệp/khối; ở chỗ khác: coi là production (không bỏ sót cạnh)
        text = "use crate::a::A;\n#![cfg(test)]\nmod m {\n    use crate::b::B;\n    #![cfg(test)]\n}\n"
        self.assertFalse(rs.file_is_cfg_test(rs.mask(text)))
        out = self.strip(text)
        self.assertIn("crate::a", out)
        self.assertIn("crate::b", out)

    def test_inner_cfg_test_in_fn_body_keeps_the_signature(self):
        # bảo thủ có ghi rõ (đầu rust_scan.py): chỉ bỏ thân khối, chữ ký vẫn được quét
        out = self.strip("fn f() -> crate::a::R {\n    #![cfg(test)]\n    crate::b::g()\n}\nuse crate::c::C;\n")
        self.assertIn("crate::a", out)
        self.assertNotIn("crate::b", out)
        self.assertIn("crate::c", out)

    def test_test_only_field_with_several_type_parameters(self):
        # hồi quy Codex codemap-r2: `,` giữa hai tham số kiểu không kết thúc trường; trường production kế tiếp giữ
        cases = {
            "struct S {\n    #[cfg(test)]\n    probe: Result<(), crate::a::P>,\n    real: crate::b::R,\n}\n": None,
            "struct S {\n    #[cfg(test)] pub(crate) f: Box<dyn Fn(u8, u16) -> crate::a::P>,\n    g: HashMap<u8, crate::b::R>,\n}\n": None,
            "struct T(#[cfg(test)] Result<u8, crate::a::P>, crate::b::R);\n": None,
            "fn f(#[cfg(test)] p: Result<(), Vec<crate::a::P>>, q: crate::b::R) {}\n": None,
            "enum E {\n    V { #[cfg(test)] a: Result<(), crate::a::P>, b: crate::b::R },\n    W(#[cfg(test)] Option<(u8, crate::a::P)>, crate::b::R),\n}\n": None,
            "union U {\n    #[cfg(test)]\n    a: ManuallyDrop<Result<(), crate::a::P>>,\n    b: crate::b::R,\n}\n": None,
        }
        for text in cases:
            with self.subTest(text=text):
                out = self.strip(text)
                self.assertNotIn("crate::a", out)
                self.assertIn("crate::b", out)

    def test_less_than_outside_type_lists_is_a_comparison(self):
        # nhánh `match`, trường của biểu thức struct, cấp biến thể `enum`: `<` không mở tham số kiểu
        cases = (
            "fn f(x: u8) {\n    match x {\n        #[cfg(test)]\n        0 => x < crate::a::L,\n        _ => crate::b::g(),\n    };\n}\n",
            "fn f() {\n    let s = S { #[cfg(test)] a: x < crate::a::L, b: crate::b::f() };\n}\n",
            "enum E {\n    #[cfg(test)]\n    A = 1 << 2,\n    B(crate::b::R),\n}\n",
        )
        for text in cases:
            with self.subTest(text=text):
                out = self.strip(text)
                self.assertIn("crate::b", out)


class UseTree(unittest.TestCase):
    def paths(self, text):
        return [(p.segments, p.alias) for p in rs.paths_in(rs.mask(text))]

    def test_plain_group_nested_alias_glob_and_self(self):
        got = self.paths("use crate::{a, b::c, d::{e as f, *}, g::{self}};")
        self.assertIn((["crate", "a"], None), got)
        self.assertIn((["crate", "b", "c"], None), got)
        self.assertIn((["crate", "d", "e"], "f"), got)
        self.assertIn((["crate", "d", "*"], None), got)
        self.assertIn((["crate", "g", "self"], None), got)

    def test_super_chain_and_self(self):
        got = self.paths("use super::super::x::Y; fn f() { self::z::g(); }")
        self.assertIn((["super", "super", "x", "Y"], None), got)
        self.assertIn((["self", "z", "g"], None), got)

    def test_whitespace_and_newlines_inside_path(self):
        got = self.paths("use crate ::\n    a :: B;")
        self.assertIn((["crate", "a", "B"], None), got)

    def test_self_receiver_and_capital_self_are_not_paths(self):
        self.assertEqual(self.paths("fn f(&self) { self.x(); Self::new(); }"), [])

    def test_pub_crate_visibility_is_not_a_path(self):
        self.assertEqual(self.paths("pub(crate) fn f() {}\npub(super) struct S;\n"), [])

    def test_raw_identifiers_are_normalised_everywhere(self):
        # hồi quy Codex codemap-r3 (chặn): tokenizer dừng ở `#` của `r#Error` nên bỏ mất nhánh `gpu` sau dấu phẩy
        got = self.paths("use crate::{error::r#Error, r#gpu::Gpu as r#ref}; fn f() { crate::r#text::r#type(); }")
        self.assertEqual(got, [
            (["crate", "error", "Error"], None), (["crate", "gpu", "Gpu"], "ref"), (["crate", "text", "type"], None),
        ])

    def test_leading_colons_underscore_alias_metavariables_and_unicode(self):
        got = self.paths("use {::std::fmt, crate::a::X as _}; use $crate::{$t, b::Ảnh};")
        self.assertEqual(got, [
            (["std", "fmt"], None), (["crate", "a", "X"], "_"), (["$crate", "$t"], None), (["$crate", "b", "Ảnh"], None),
        ])

    def test_comments_and_newlines_between_tokens_of_a_group(self):
        got = self.paths("use crate::{\n    a::X, // x\n    /* y */ b /* z */ :: {Y,\n Z},\n};")
        self.assertEqual(got, [(["crate", "a", "X"], None), (["crate", "b", "Y"], None), (["crate", "b", "Z"], None)])

    def test_well_formed_statements_are_read_whole(self):
        for text in ("use a::{b, c::{d, e,},};", "pub(in crate::x) use self::y as _;", "use ::std::{self, *};", "use {a, {b, c}};"):
            with self.subTest(text=text):
                self.assertTrue(all(s.ok for s in rs.use_statements(rs.mask(text))))

    def test_unknown_token_or_broken_group_marks_the_statement_and_keeps_reading(self):
        for text, leaf in (
            ("use crate::{a::X, @ b::Y};", ["crate", "b", "Y"]),
            ("use crate::{a::{X, b::Y};", ["crate", "a", "b", "Y"]),
            ("use crate::a as;", ["crate", "a"]),
            ("use crate::a::X", ["crate", "a", "X"]),
        ):
            with self.subTest(text=text):
                (st,) = rs.use_statements(rs.mask(text))
                self.assertFalse(st.ok)
                self.assertIn(leaf, [segs for segs, _, _ in st.leaves])


def crate(files):
    d = tempfile.TemporaryDirectory()
    root = write_tree(d.name, files)
    return d, rs.Crate(root)


class ModTree(unittest.TestCase):
    def test_file_with_sibling_dir_without_mod_rs(self):
        d, c = crate({
            "lib.rs": "mod dmg;\n", "dmg.rs": "pub(crate) mod merge;\n#[cfg(test)]\nmod tests;\n",
            "dmg/merge.rs": "#[cfg(test)]\nmod tests;\n", "dmg/merge/tests.rs": "", "dmg/tests.rs": "",
        })
        with d:
            self.assertEqual(c.module_of("dmg/merge/tests.rs"), "dmg")
            self.assertEqual(c.file("dmg/merge.rs").modpath, ["dmg", "merge"])
            self.assertEqual(c.file("dmg/merge/tests.rs").modpath, ["dmg", "merge", "tests"])
            self.assertTrue(c.file("dmg/merge/tests.rs").test_only)
            self.assertTrue(c.file("dmg/tests.rs").test_only)
            self.assertFalse(c.file("dmg/merge.rs").test_only)
            self.assertEqual(sorted(c.modules), ["dmg"])

    def test_mod_rs_layout(self):
        d, c = crate({"lib.rs": "pub mod big;\n", "big/mod.rs": "mod part;\n", "big/part.rs": ""})
        with d:
            self.assertEqual(c.file("big/part.rs").modpath, ["big", "part"])
            self.assertEqual(c.modules["big"].root.name, "mod.rs")

    def test_test_only_propagates_to_children(self):
        d, c = crate({"lib.rs": "mod a;\n", "a.rs": "#[cfg(test)]\nmod t;\n", "a/t.rs": "mod deeper;\n", "a/t/deeper.rs": ""})
        with d:
            self.assertTrue(c.file("a/t/deeper.rs").test_only)

    def test_declaration_inside_inline_mod(self):
        d, c = crate({"lib.rs": "mod a;\n", "a.rs": "mod inner {\n    mod leaf;\n}\n", "a/inner/leaf.rs": ""})
        with d:
            self.assertEqual(c.file("a/inner/leaf.rs").modpath, ["a", "inner", "leaf"])

    def test_path_attribute_assigns_file_to_declaring_module(self):
        d, c = crate({
            "lib.rs": "mod a;\nmod shared;\n", "shared.rs": "",
            "a.rs": '#[allow(dead_code)]\n#[path = "shared/impl_a.rs"]\nmod imp;\n', "shared/impl_a.rs": "use crate::b::X;\n",
        })
        with d:
            self.assertEqual(c.module_of("shared/impl_a.rs"), "a")
            self.assertEqual(c.file("shared/impl_a.rs").modpath, ["a", "imp"])

    def test_path_attribute_outside_src(self):
        d, c = crate({"src/lib.rs": "mod a;\n", "src/a.rs": '#[cfg(test)]\n#[path = "../examples/w.rs"]\nmod w;\n', "examples/w.rs": ""})
        with d:
            src = Path(d.name) / "src"
            c = rs.Crate(src)
            f = c.file("../examples/w.rs")
            self.assertEqual(f.modpath, ["a", "w"])
            self.assertTrue(f.test_only)

    def test_path_attribute_on_lib_declaration(self):
        d, c = crate({"lib.rs": '#[path = "impl/core_impl.rs"]\nmod core;\n', "impl/core_impl.rs": "mod sub;\n", "impl/sub.rs": ""})
        with d:
            self.assertEqual(c.module_of("impl/core_impl.rs"), "core")
            self.assertEqual(c.file("impl/sub.rs").modpath, ["core", "sub"])  # tệp nạp bằng #[path] xử lý như mod.rs

    def test_undeclared_files_fall_back_to_directory(self):
        d, c = crate({"a.rs": "", "a/x.rs": ""})
        with d:
            self.assertEqual(c.module_of("a/x.rs"), "a")
            self.assertFalse(c.file("a/x.rs").declared)

    def test_directory_without_root_file_is_not_a_module(self):
        d, c = crate({"lib.rs": "", "shaders/a.rs": ""})
        with d:
            self.assertNotIn("shaders", c.modules)

    def test_inline_modules_in_lib_rs_are_top_level_modules(self):
        # hồi quy Codex codemap-r1: `mod gpu { .. }` nội tuyến ở lib.rs là module cấp cao; tệp con theo thư mục
        d, c = crate({
            "lib.rs": "pub mod gpu {\n    pub mod inner {\n        pub mod deep;\n    }\n}\nfn f() {\n    mod local {}\n}\n",
            "gpu/inner/deep.rs": "",
        })
        with d:
            self.assertIn("gpu", c.modules)
            self.assertNotIn("local", c.modules)  # `mod` trong thân hàm không phải module cấp cao
            self.assertEqual(c.modules["gpu"].visibility, "pub")
            self.assertIsNotNone(c.modules["gpu"].inline)
            self.assertEqual(c.file("gpu/inner/deep.rs").modpath, ["gpu", "inner", "deep"])
            self.assertEqual(c.module_of("gpu/inner/deep.rs"), "gpu")

    def test_file_loaded_twice_keeps_every_context(self):
        # hồi quy Codex codemap-r1: tệp nạp cả dưới `#[cfg(test)] #[path]` lẫn production, theo cả hai thứ tự
        fixture = '#[cfg(test)]\n#[path = "runtime/worker.rs"]\nmod fixture;\n'
        for lib in (fixture + "mod runtime;\n", "mod runtime;\n" + fixture):
            with self.subTest(lib=lib):
                d, c = crate({"lib.rs": lib, "runtime/mod.rs": "mod worker;\n", "runtime/worker.rs": ""})
                with d:
                    f = c.file("runtime/worker.rs")
                    self.assertEqual(sorted((x.modpath, x.test_only) for x in f.contexts), [(["fixture"], True), (["runtime", "worker"], False)])
                    self.assertFalse(f.test_only)
                    self.assertEqual(f.module, "runtime")

    def test_children_are_resolved_per_context(self):
        # nạp bằng `#[path]` (như mod.rs: con cạnh tệp) và bằng `mod worker;` (con trong `worker/`)
        d, c = crate({
            "lib.rs": '#[path = "runtime/worker.rs"]\nmod fixture;\nmod runtime;\n', "runtime/mod.rs": "mod worker;\n",
            "runtime/worker.rs": "mod part;\n", "runtime/part.rs": "", "runtime/worker/part.rs": "",
        })
        with d:
            self.assertEqual([x.modpath for x in c.file("runtime/part.rs").contexts], [["fixture", "part"]])
            self.assertEqual([x.modpath for x in c.file("runtime/worker/part.rs").contexts], [["runtime", "worker", "part"]])

    def test_two_top_level_modules_sharing_one_root_file_both_list_it(self):
        # hồi quy Codex codemap-r2: `#[path = "shared.rs"] mod a;` và `mod b;` cùng tệp gốc: tệp có ở cả hai module
        d, c = crate({"lib.rs": '#[path = "shared.rs"]\nmod a;\n#[cfg(test)]\n#[path = "shared.rs"]\nmod b;\n', "shared.rs": ""})
        with d:
            f = c.file("shared.rs")
            self.assertEqual([m.name for m in c.modules["a"].files], ["shared.rs"])
            self.assertEqual([m.name for m in c.modules["b"].files], ["shared.rs"])
            self.assertEqual((f.class_in("a"), f.class_in("b")), ("production", "test-only"))
            self.assertEqual((c.modules["a"].test_only, c.modules["b"].test_only), (False, True))

    def test_self_including_path_does_not_loop(self):
        d, c = crate({"lib.rs": "mod a;\n", "a.rs": '#[path = "a.rs"]\nmod again;\n'})
        with d:
            self.assertEqual([x.modpath for x in c.file("a.rs").contexts], [["a"]])

    def test_lib_reexports(self):
        d, c = crate({"lib.rs": "mod rt;\npub use rt::{clock, input::Key as K};\npub use error::Error;\npub mod error;\n", "rt.rs": "", "error.rs": ""})
        with d:
            self.assertEqual(c.lib_reexports, {"clock": "rt", "K": "rt", "Error": "error"})


class Edges(unittest.TestCase):
    """Mỗi dạng một test. Đột biến bỏ dạng nào thì test của dạng đó đỏ."""

    def edges(self, files):
        files = {"lib.rs": "".join(f"mod {Path(k).parts[0].removesuffix('.rs')};\n" for k in files if "/" not in k), **files}
        d, c = crate(files)
        with d:
            return {k: [(Path(p).name, line) for p, line in v] for k, v in rs.module_edges(c).items()}

    def test_explicit_crate_path(self):
        self.assertIn(("a", "b"), self.edges({"a.rs": "use crate::b::X;\n", "b.rs": ""}))

    def test_group_import(self):
        e = self.edges({"a.rs": "use crate::{b, c::d::E};\n", "b.rs": "", "c.rs": ""})
        self.assertIn(("a", "b"), e)
        self.assertIn(("a", "c"), e)

    def test_absolute_path_in_expression(self):
        self.assertIn(("a", "b"), self.edges({"a.rs": "fn f() { let _ = crate::b::g(); }\n", "b.rs": ""}))

    def test_super_from_top_level_module_reaches_sibling(self):
        self.assertIn(("a", "b"), self.edges({"a.rs": "use super::b::X;\n", "b.rs": ""}))

    def test_super_super_from_submodule(self):
        e = self.edges({"a.rs": "mod inner;\n", "a/inner.rs": "use super::super::b::X;\n", "b.rs": ""})
        self.assertEqual(e.get(("a", "b")), [("inner.rs", 1)])

    def test_super_inside_inline_mod_stays_in_module(self):
        self.assertEqual(self.edges({"a.rs": "mod probe {\n    use super::X;\n}\npub struct X;\n", "b.rs": ""}), {})

    def test_self_path(self):
        # `self::x` trong mod.rs gốc là module con của chính nó: không có cạnh; trong lib thì không xét
        self.assertEqual(self.edges({"a/mod.rs": "mod x;\nuse self::x::Y;\n", "a/x.rs": "pub struct Y;\n"}), {})

    def test_self_path_through_inline_mod_then_super(self):
        self.assertIn(("a", "b"), self.edges({"a.rs": "mod m {\n    pub use self::super::super::b::X;\n}\n", "b.rs": ""}))

    def test_alias_of_crate_root_then_used(self):
        e = self.edges({"a.rs": "use crate as root;\nfn f() { root::b::g(); }\n", "b.rs": ""})
        self.assertEqual(e.get(("a", "b")), [("a.rs", 2)])

    def test_alias_of_super_root_then_used(self):
        e = self.edges({"a.rs": "use super as up;\nfn f() { up::b::g(); }\n", "b.rs": ""})
        self.assertIn(("a", "b"), e)

    def test_alias_of_module_adds_usage_sites(self):
        e = self.edges({"a.rs": "use crate::b as bb;\n\nfn f() { bb::g(); }\n", "b.rs": ""})
        self.assertEqual(e.get(("a", "b")), [("a.rs", 1), ("a.rs", 3)])

    def test_pub_use_reexport_is_an_edge(self):
        self.assertIn(("a", "b"), self.edges({"a.rs": "pub use crate::b::Thing;\n", "b.rs": ""}))

    def test_name_reexported_at_crate_root_resolves_to_its_module(self):
        files = {"lib.rs": "mod a;\npub mod error;\npub use error::Error;\n", "a.rs": "fn f() -> crate::Error { todo!() }\n", "error.rs": ""}
        d, c = crate(files)
        with d:
            self.assertIn(("a", "error"), rs.module_edges(c))

    def test_path_attribute_file_counts_for_declaring_module(self):
        files = {"lib.rs": "mod a;\nmod b;\nmod shared;\n", "a.rs": '#[path = "shared/x.rs"]\nmod x;\n', "shared/x.rs": "use crate::b::Y;\n", "b.rs": "", "shared.rs": ""}
        d, c = crate(files)
        with d:
            e = rs.module_edges(c)
            self.assertIn(("a", "b"), e)
            self.assertNotIn(("shared", "b"), e)

    def test_glob_use_is_an_edge(self):
        self.assertIn(("a", "b"), self.edges({"a.rs": "use crate::b::*;\n", "b.rs": ""}))

    def test_glob_of_crate_root_via_super_is_not_an_edge(self):
        self.assertEqual(self.edges({"a.rs": "use super::*;\n", "b.rs": ""}), {})

    def test_macro_crate_path_counts(self):
        self.assertIn(("a", "b"), self.edges({"a.rs": "macro_rules! m { () => { $crate::b::f() }; }\n", "b.rs": ""}))

    def test_comments_strings_and_cfg_test_are_ignored(self):
        files = {
            "a.rs": '// crate::b::X\n/* crate::b::Y */\nconst S: &str = "crate::b::Z";\n#[cfg(test)]\nmod tests {\n    use crate::b::W;\n}\n#[cfg(test)]\nuse crate::b::V;\n',
            "b.rs": "",
        }
        self.assertEqual(self.edges(files), {})

    def test_out_of_line_cfg_test_module_file_is_ignored(self):
        files = {"lib.rs": "mod a;\nmod b;\n", "a.rs": "#[cfg(test)]\nmod tests;\n", "a/tests.rs": "use crate::b::X;\n", "b.rs": ""}
        d, c = crate(files)
        with d:
            self.assertEqual(rs.module_edges(c), {})
            self.assertIn(("a", "b"), rs.module_edges(c, include_tests=True))

    def test_reference_to_own_module_and_unknown_names_are_not_edges(self):
        self.assertEqual(self.edges({"a.rs": "use crate::a::X;\nuse crate::nothing::Y;\nuse crate::some_macro;\n"}), {})

    def test_file_loaded_in_test_and_production_yields_production_edge_in_either_order(self):
        # hồi quy Codex codemap-r1 (chặn 1): bản nạp test-only khai báo trước không được che bản production
        fixture = '#[cfg(test)]\n#[path = "runtime/worker.rs"]\nmod fixture;\n'
        for lib in (fixture + "mod runtime;\nmod platform;\n", "mod runtime;\nmod platform;\n" + fixture):
            with self.subTest(lib=lib):
                files = {"lib.rs": lib, "runtime/mod.rs": "mod worker;\n", "runtime/worker.rs": "use crate::platform::Window;\n", "platform.rs": ""}
                d, c = crate(files)
                with d:
                    e = rs.module_edges(c)
                    self.assertEqual({k: [(Path(p).name, n) for p, n in v] for k, v in e.items()}, {("runtime", "platform"): [("worker.rs", 1)]})
                    self.assertIn(("fixture", "platform"), rs.module_edges(c, include_tests=True))

    def test_inline_target_module_in_lib_rs(self):
        # hồi quy Codex codemap-r1 (chặn 2): đích là `mod gpu { }` nội tuyến ở lib.rs, kể cả mod nội tuyến lồng
        files = {
            "lib.rs": "mod runtime;\nmod gpu {\n    pub fn draw() {}\n    pub mod inner {\n        pub fn d() {}\n    }\n}\n",
            "runtime.rs": "fn f() { crate::gpu::draw(); }\nfn g() { crate::gpu::inner::d(); }\n",
        }
        d, c = crate(files)
        with d:
            e = rs.module_edges(c)
            self.assertEqual([(Path(p).name, n) for p, n in e[("runtime", "gpu")]], [("runtime.rs", 1), ("runtime.rs", 2)])

    def test_code_inside_inline_module_in_lib_rs_belongs_to_that_module(self):
        files = {
            "lib.rs": "mod platform;\nmod runtime {\n    mod inner {\n        use crate::platform::W;\n        use super::super::platform::V;\n    }\n}\nuse platform::Z;\n",
            "platform.rs": "",
        }
        d, c = crate(files)
        with d:
            e = rs.module_edges(c)
            self.assertEqual({k: [(Path(p).name, n) for p, n in v] for k, v in e.items()}, {("runtime", "platform"): [("lib.rs", 4), ("lib.rs", 5)]})

    def test_conservative_mode_keeps_names_the_old_scanner_saw(self):
        # chế độ của check_boundaries: tên theo chữ sau `crate::` và module theo đường dẫn tệp không bị bỏ
        files = {
            "lib.rs": "mod runtime;\nmod platform;\npub use platform as gpu;\nmacro_rules! m { () => { mod hidden {} } }\n",
            "runtime.rs": "fn f() { crate::gpu::draw(); crate::hidden::x(); }\n",
            "platform.rs": '#[path = "runtime/shim.rs"]\nmod shim;\n',
            "runtime/shim.rs": "use crate::platform::W;\n",
        }
        d, c = crate(files)
        with d:
            plain = rs.module_edges(c)
            safe = rs.module_edges(c, conservative=True)
            self.assertNotIn(("runtime", "hidden"), plain)
            for edge in (("runtime", "gpu"), ("runtime", "hidden"), ("runtime", "platform")):
                self.assertIn(edge, safe)
            self.assertIn(("shim.rs", 1), [(Path(p).name, n) for p, n in safe[("runtime", "platform")]])
            self.assertTrue(set(plain) <= set(safe))

    def test_sites_are_sorted_and_unique(self):
        e = self.edges({"a.rs": "use crate::b::{X, Y};\nfn f() { crate::b::g(); crate::b::h(); }\n", "b.rs": ""})
        self.assertEqual(e[("a", "b")], [("a.rs", 1), ("a.rs", 2)])


class Items(unittest.TestCase):
    def scan(self, text, test_only=False):
        return rs.scan_file_items(text, file_test_only=test_only)

    def test_top_level_items_with_line_and_visibility(self):
        items, _ = self.scan("pub struct A;\n\npub(crate) fn b() {}\nfn private() {}\npub const fn c() {}\npub unsafe extern \"C\" fn d() {}\n")
        got = [(i.kind, i.name, i.line, i.vis) for i in items]
        self.assertEqual(got, [("struct", "A", 1, "pub"), ("fn", "b", 3, "pub(crate)"), ("fn", "c", 5, "pub"), ("fn", "d", 6, "pub")])

    def test_nested_items_are_not_top_level(self):
        items, _ = self.scan("pub mod m {\n    pub struct Inner;\n}\nfn f() {\n    pub struct Local;\n}\n")
        self.assertEqual([(i.kind, i.name) for i in items], [("mod", "m")])

    def test_pub_use_leaves(self):
        items, _ = self.scan("pub use self::x::{A, b::C as D};\npub(crate) use y::E;\n")
        self.assertEqual([(i.kind, i.name, i.line) for i in items], [("use", "A", 1), ("use", "D", 1), ("use", "E", 2)])

    def test_methods_inherent_and_trait_separately(self):
        text = (
            "impl<T: Clone> Foo<T> {\n    pub fn new() -> Self { todo!() }\n    fn private(&self) {}\n    pub(crate) fn inner(&self) {}\n}\n"
            "impl std::fmt::Display for Foo<u8> {\n    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { Ok(()) }\n}\n"
        )
        _, impls = self.scan(text)
        self.assertEqual(len(impls), 2)
        inh, tr = impls
        self.assertEqual((inh.trait, inh.self_type, inh.line), (None, "Foo", 1))
        self.assertEqual([(m.name, m.line, m.vis) for m in inh.methods], [("new", 2, "pub"), ("private", 3, ""), ("inner", 4, "pub(crate)")])
        self.assertEqual((tr.trait, tr.self_type, tr.line), ("std::fmt::Display", "Foo", 6))
        self.assertEqual([m.name for m in tr.methods], ["fmt"])

    def test_test_only_classes(self):
        text = "pub struct A;\n#[cfg(test)]\npub fn probe() {}\n#[doc(hidden)]\npub fn hidden() {}\nimpl A {\n    #[cfg(test)]\n    pub fn t(&self) {}\n    pub fn p(&self) {}\n}\n"
        items, impls = self.scan(text)
        self.assertEqual({i.name: i.cls for i in items}, {"A": "production", "probe": "test-only", "hidden": "experimental"})
        self.assertEqual({m.name: m.cls for m in impls[0].methods}, {"t": "test-only", "p": "production"})
        items, _ = self.scan("pub struct A;\n", test_only=True)
        self.assertEqual(items[0].cls, "test-only")

    def test_experimental_file_flag(self):
        self.assertTrue(rs.doc_says_experimental(["Gì đó.", "", "Trạng thái: experimental"]))
        self.assertFalse(rs.doc_says_experimental(["# Trạng thái", "Developer Preview"]))

    def test_inner_cfg_test_of_an_impl_body_labels_its_methods(self):
        _, impls = self.scan("impl A {\n    #![cfg(test)]\n    pub fn t(&self) {}\n}\nimpl B {\n    pub fn p(&self) {}\n}\n")
        self.assertEqual([[m.cls for m in im.methods] for im in impls], [["test-only"], ["production"]])


# ---------------------------------------------------------------------------------- mô hình tham chiếu ngẫu nhiên

PROD, TEST, EITHER = "production", "test-only", "either"
_RANK = {TEST: 0, EITHER: 1, PROD: 2}
# (mẫu kiểu, có `,` ở mức 0 của ngoặc nhưng nằm trong `< >`)
_TYPES = (
    ("crate::{t}::X", False), ("Result<(), crate::{t}::X>", True), ("Vec<(u8, crate::{t}::X)>", False),
    ("HashMap<u8, crate::{t}::X>", True), ("Box<dyn Fn(u8, u16) -> crate::{t}::X>", False), ("[crate::{t}::X; 2]", False),
    ("Option<Result<u8, crate::{t}::X>>", True),
)
SEEDS = range(500)
FEATURES = (
    "#![cfg(test)] trong mod nội tuyến", "#![cfg(test)] đầu tệp", "#![cfg(test)] trong thân fn",
    "trường #[cfg(test)] có `,` trong `< >`", "tham số fn #[cfg(test)]", "biến thể `A = 1 << n`", "nhánh match có `<`",
    "const nhiều khối", "câu if #[cfg(test)] có else/else if", "tệp con khai báo trong mod nội tuyến",
    "mod nội tuyến ở lib.rs",
    "tệp dùng chung: ngữ cảnh test và production", "hai module cấp cao cùng tệp gốc",
)


class ScopeGen:
    """Sinh một crate Rust tổng hợp từ ngữ pháp nhỏ có phạm vi `cfg(test)` lồng nhau và GIỮ cây phạm vi của nó: mỗi
    vị trí `crate::tN::..` (mỗi vị trí một đích `tN` riêng) có nhãn biết trước theo phạm vi sinh ra nó (production |
    test-only | either: mã test-only mà bộ quét được phép giữ, ca bảo thủ ghi ở đầu rust_scan.py), và mỗi tệp có danh
    sách ngữ cảnh nạp (module cấp cao, test?) do bộ sinh ghi khi sinh khai báo `mod`. Oracle (`expected`) chỉ duyệt các
    ghi chép đó, không gọi bộ quét.

    Ngữ pháp: `use` và `#[cfg(test)] use`; `mod m { }` nội tuyến (có/không `#[cfg(test)]`, có/không `#![cfg(test)]`
    đầu khối, sau doc hay thuộc tính trong khác); `struct`/tuple struct/`enum` có trường `#[cfg(test)]` kiểu nhiều tham
    số (`Result<(), X>`); `enum` có biến thể `V = 1 << n`; `const` nhiều khối; `fn` có tham số `#[cfg(test)]`, câu lệnh
    `#[cfg(test)]`, câu `#[cfg(test)] if`/`if let` có `else if`/`else` rồi câu production, nhánh `match` và trường
    biểu thức struct có `<` so sánh; `fn`/`impl` có `#![cfg(test)]` trong thân;
    tệp con `mod c;` (cả trong `mod m { }`, cả trong phạm vi test; tệp có/không `#![cfg(test)]` đầu tệp); tệp dùng
    chung nạp bằng `#[path]` từ nhiều chỗ (ngữ cảnh test và production, thứ tự ngẫu nhiên); module cấp cao song song
    `#[path = "x.rs"] mod p0;`/`mod p1;` cùng tệp gốc; module nội tuyến ở `lib.rs` (có/không `cfg(test)`)."""

    MAX_FILES = 10

    def __init__(self, seed):
        self.rng = random.Random(seed)
        self.files = {}  # rel dưới src/ -> văn bản
        self.ctxs = {}  # khoá (rel, hoặc "lib.rs#m" cho mod nội tuyến ở lib.rs) -> [(module cấp cao, test)]
        self.sites = []  # (khoá, đích, nhãn trong tệp)
        self.shared = []
        self.stats = collections.Counter()
        self.n = self.k = 0
        self._lib()

    def uid(self):
        self.k += 1
        return self.k

    def site(self, key, label):
        t = f"t{self.n}"
        self.n += 1
        self.sites.append((key, t, label))
        return t

    @staticmethod
    def lab(test):
        return TEST if test else PROD

    def cfg(self, p):
        return self.rng.random() < p

    def body(self, key, dir, test, depth, top=False):
        """Các mục ở một phạm vi module; `dir`: thư mục của tệp con (None: không sinh `mod c;`), `test`: phạm vi test."""
        kinds = ["use", "use", "cfg_use", "struct", "tuple", "enum", "const", "fn", "fn_inner", "impl_inner"]
        if depth < 3:
            kinds += ["inline", "inline"]
            if dir is not None and len(self.files) < self.MAX_FILES:
                kinds.append("child")
                if top and not key.startswith("lib.rs"):
                    kinds.append("shared")
        return "".join(getattr(self, "_" + self.rng.choice(kinds))(key, dir, test, depth, top) for _ in range(self.rng.randint(1, 4)))

    def _use(self, key, dir, test, depth, top):
        return f"use crate::{self.site(key, self.lab(test))}::X;\n"

    def _cfg_use(self, key, dir, test, depth, top):
        return f"#[cfg(test)]\nuse crate::{self.site(key, TEST)}::X;\n"

    def _inline(self, key, dir, test, depth, top):
        name, outer, inner = f"m{self.uid()}", self.cfg(0.25), self.cfg(0.45)
        lead = ""
        if inner:
            self.stats["#![cfg(test)] trong mod nội tuyến"] += 1
            lead = self.rng.choice(("", "    //! Khối thử.\n", "    #![allow(dead_code)]\n")) + "    #![cfg(test)]\n"
        inside = self.body(key, None if dir is None else dir + [name], test or outer or inner, depth + 1)
        return ("#[cfg(test)]\n" if outer else "") + f"mod {name} {{\n{lead}{inside}}}\n"

    def _ty(self, key, test):
        """(thuộc tính, kiểu) của một trường hay tham số; có `#[cfg(test)]` thì test-only."""
        cfg = self.cfg(0.4)
        ty, angle_comma = self.rng.choice(_TYPES)
        self.stats["trường #[cfg(test)] có `,` trong `< >`"] += cfg and angle_comma
        return ("#[cfg(test)] " if cfg else ""), ty.format(t=self.site(key, self.lab(test or cfg)))

    def _struct(self, key, dir, test, depth, top):
        outer = self.cfg(0.2)
        fields = []
        for i in range(self.rng.randint(1, 3)):
            attr, ty = self._ty(key, test or outer)
            fields.append(f"    {attr}{self.rng.choice(('', 'pub '))}f{i}: {ty}")
        tail = self.rng.choice((",", ""))
        return ("#[cfg(test)]\n" if outer else "") + f"struct S{self.uid()} {{\n" + ",\n".join(fields) + tail + "\n}\n"

    def _tuple(self, key, dir, test, depth, top):
        outer = self.cfg(0.2)
        fields = ["".join(self._ty(key, test or outer)) for _ in range(self.rng.randint(1, 3))]
        return ("#[cfg(test)]\n" if outer else "") + f"struct T{self.uid()}(" + ", ".join(fields) + ");\n"

    def _enum(self, key, dir, test, depth, top):
        outer = self.cfg(0.2)
        variants = []
        for i in range(self.rng.randint(1, 4)):
            vcfg = self.cfg(0.35)
            vt, attr = test or outer or vcfg, "#[cfg(test)] " if vcfg else ""
            form = self.rng.randrange(4)
            if form == 0:
                variants.append(f"    {attr}V{i}(crate::{self.site(key, self.lab(vt))}::X)")
            elif form == 1:
                (a1, t1), (a2, t2) = self._ty(key, vt), self._ty(key, vt)
                variants.append(f"    {attr}V{i} {{ {a1}a: {t1}, {a2}b: {t2} }}")
            elif form == 2:
                (a1, t1), (a2, t2) = self._ty(key, vt), self._ty(key, vt)
                variants.append(f"    {attr}V{i}({a1}{t1}, {a2}{t2})")
            else:
                self.stats["biến thể `A = 1 << n`"] += 1
                variants.append(f"    {attr}V{i} = 1 << {i}")
        return ("#[cfg(test)]\n" if outer else "") + f"enum E{self.uid()} {{\n" + ",\n".join(variants) + ",\n}\n"

    def _const(self, key, dir, test, depth, top):
        cfg = self.cfg(0.4)
        self.stats["const nhiều khối"] += cfg
        t = self.site(key, self.lab(test or cfg))
        return ("#[cfg(test)]\n" if cfg else "") + f"const C{self.uid()}: usize = if true {{ 1 }} else {{ crate::{t}::N }};\n"

    def _stmts(self, key, test):
        out = []
        for _ in range(self.rng.randint(1, 3)):
            form = self.rng.randrange(6)
            if form == 5:
                self.stats["câu if #[cfg(test)] có else/else if"] += 1
                head = self.rng.choice(("if true", "if let Some(_x) = None::<u8>"))
                chain = f"    #[cfg(test)]\n    {head} {{ crate::{self.site(key, TEST)}::f(); }}"
                for _ in range(self.rng.randint(0, 2)):
                    chain += f" else if false {{ crate::{self.site(key, TEST)}::f(); }}"
                chain += f"\n    else {{ crate::{self.site(key, TEST)}::f(); }}\n"
                out.append(chain + f"    crate::{self.site(key, self.lab(test))}::f();\n")
            elif form == 0:
                out.append(f"    crate::{self.site(key, self.lab(test))}::f();\n")
            elif form == 1:
                out.append(f"    #[cfg(test)]\n    crate::{self.site(key, TEST)}::f();\n")
            elif form == 2:
                out.append(f"    #[cfg(test)]\n    let _v = if true {{ 1 }} else {{ crate::{self.site(key, TEST)}::f() }};\n")
            elif form == 3:
                self.stats["nhánh match có `<`"] += 1
                a, b = self.site(key, TEST), self.site(key, self.lab(test))
                out.append(f"    match 0u8 {{\n        #[cfg(test)]\n        0 => x < crate::{a}::L,\n        _ => crate::{b}::g(),\n    }};\n")
            else:
                a, b = self.site(key, TEST), self.site(key, self.lab(test))
                out.append(f"    let _s = S {{ #[cfg(test)] a: x < crate::{a}::L, b: crate::{b}::f() }};\n")
        return "".join(out)

    def _fn(self, key, dir, test, depth, top):
        outer = self.cfg(0.2)
        params = []
        for i in range(self.rng.randint(0, 2)):
            attr, ty = self._ty(key, test or outer)
            self.stats["tham số fn #[cfg(test)]"] += bool(attr)
            params.append(f"{attr}p{i}: {ty}")
        body = self._stmts(key, test or outer)
        return ("#[cfg(test)]\n" if outer else "") + f"fn f{self.uid()}({', '.join(params)}) {{\n{body}}}\n"

    def _fn_inner(self, key, dir, test, depth, top):
        self.stats["#![cfg(test)] trong thân fn"] += 1
        sig = self.site(key, TEST if test else EITHER)  # chữ ký giữ lại (bảo thủ, ghi ở đầu rust_scan.py)
        return f"fn g{self.uid()}() -> crate::{sig}::R {{\n    #![cfg(test)]\n{self._stmts(key, True)}}}\n"

    def _impl_inner(self, key, dir, test, depth, top):
        inner = self.cfg(0.5)
        t = self.site(key, self.lab(test or inner))
        return f"impl S{self.uid()} {{\n" + ("    #![cfg(test)]\n" if inner else "") + f"    fn m() {{ crate::{t}::f(); }}\n}}\n"

    def _file(self, rel, dir, depth):
        """Nội dung một tệp; 15% có `#![cfg(test)]` đầu tệp (cả tệp test-only)."""
        whole = self.cfg(0.15)
        lead = "//! Tệp tổng hợp.\n"
        if whole:
            self.stats["#![cfg(test)] đầu tệp"] += 1
            lead += self.rng.choice(("", "#![allow(dead_code)]\n")) + "#![cfg(test)]\n"
        return lead + self.body(rel, dir, whole, depth, top=True)

    def _child(self, key, dir, test, depth, top):
        name, cfg = f"c{self.uid()}", self.cfg(0.3)
        self.stats["tệp con khai báo trong mod nội tuyến"] += dir[-1].startswith("m")
        rel = "/".join(dir + [name]) + ".rs"
        self.ctxs[rel] = [(m, t or test or cfg) for m, t in self.ctxs[key]]
        self.files[rel] = ""  # giữ chỗ cho MAX_FILES
        self.files[rel] = self._file(rel, dir + [name], depth + 1)
        return ("#[cfg(test)]\n" if cfg else "") + f"mod {name};\n"

    def _shared_file(self, reuse=None):
        if reuse is None and self.shared and self.cfg(0.6):
            reuse = self.rng.choice(self.shared)
        if reuse is not None:
            return reuse
        rel = f"shared{self.uid()}.rs"
        self.ctxs[rel] = []
        self.files[rel] = ""
        self.files[rel] = self._file(rel, None, 1)
        self.shared.append(rel)
        return rel

    def _shared(self, key, dir, test, depth, top):
        cfg, rel = self.cfg(0.4), self._shared_file()
        self.ctxs[rel] += [(m, t or test or cfg) for m, t in self.ctxs[key]]
        up = "../" * key.count("/")  # `#[path]` tính từ thư mục của tệp khai báo
        return ("#[cfg(test)]\n" if cfg else "") + f'#[path = "{up}{rel}"]\nmod x{self.uid()};\n'

    def _lib(self):
        parts = []
        for i in range(self.rng.randint(1, 3)):
            name, cfg = f"s{i}", self.cfg(0.2)
            rel = f"{name}.rs"
            self.ctxs[rel] = [(name, cfg)]
            self.files[rel] = ""
            self.files[rel] = self._file(rel, [name], 0)
            parts.append(("#[cfg(test)]\n" if cfg else "") + f"mod {name};\n")
        for i in range(self.rng.randint(0, 2)):
            self.stats["mod nội tuyến ở lib.rs"] += 1
            name, outer, inner = f"i{i}", self.cfg(0.2), self.cfg(0.3)
            self.ctxs[f"lib.rs#{name}"] = [(name, False)]
            lead = "    #![cfg(test)]\n" if inner else ""
            inside = self.body(f"lib.rs#{name}", [name], outer or inner, 1)
            parts.append(("#[cfg(test)]\n" if outer else "") + f"mod {name} {{\n{lead}{inside}}}\n")
        prev = None
        for i in range(self.rng.randint(0, 2)):
            name, cfg = f"p{i}", self.cfg(0.4)
            rel = self._shared_file(prev if prev and self.cfg(0.5) else None)
            prev = rel
            self.ctxs[rel].append((name, cfg))
            parts.append(("#[cfg(test)]\n" if cfg else "") + f'#[path = "{rel}"]\nmod {name};\n')
        self.rng.shuffle(parts)  # thứ tự khai báo ngẫu nhiên (ngữ cảnh test có thể đứng trước production)
        targets = "".join(f"pub mod t{n} {{}}\n" for n in range(self.n))
        self.files["lib.rs"] = "//! Crate tổng hợp.\n" + "".join(parts) + targets

    def expected(self):
        """{(module, đích): nhãn mạnh nhất} theo cây phạm vi: nhãn vị trí kết hợp với từng ngữ cảnh nạp tệp."""
        best = {}
        for key, t, label in self.sites:
            for module, ctx_test in self.ctxs[key]:
                eff = TEST if ctx_test else label
                if _RANK[eff] > _RANK.get(best.get((module, t)), -1):
                    best[(module, t)] = eff
        return best

    def features(self):
        out = collections.Counter(self.stats)
        for rel in self.shared:
            out["tệp dùng chung: ngữ cảnh test và production"] += {t for _, t in self.ctxs[rel]} == {True, False}
            out["hai module cấp cao cùng tệp gốc"] += len({m for m, _ in self.ctxs[rel] if m.startswith("p")}) >= 2
        return out


def scope_discrepancies(gen, src):
    """Chỗ bộ quét lệch oracle: thiếu cạnh production (thường hoặc bảo thủ), tính cạnh test-only, không thấy vị trí
    (kể cả `include_tests`), hay cạnh tới `tN` không có trong oracle (sai module nguồn)."""
    c = rs.Crate(src)
    exp = gen.expected()
    real = {m for ctxs in gen.ctxs.values() for m, _ in ctxs}
    plain, safe = set(rs.module_edges(c)), set(rs.module_edges(c, conservative=True))
    every = set(rs.module_edges(c, include_tests=True))
    bad = []
    for e, label in sorted(exp.items()):
        if label == PROD and not (e in plain and e in safe):
            bad.append(f"thiếu cạnh production {e}")
        if label == TEST and (e in plain or e in safe):
            bad.append(f"tính cạnh test-only {e}")
        if e not in every:
            bad.append(f"không thấy vị trí {e}")
    for e in sorted(plain | {x for x in safe if x[0] in real}):  # bảo thủ: nguồn theo đường dẫn tệp không phải module
        if re.fullmatch(r"t\d+", e[1]) and exp.get(e) not in (PROD, EITHER):
            bad.append(f"cạnh lạ {e}")
    return bad


def run_samples(seeds, stop_at_first=False):
    failures, stats = [], collections.Counter()
    with tempfile.TemporaryDirectory() as d:
        for seed in seeds:
            gen = ScopeGen(seed)
            stats.update(gen.features())
            bad = scope_discrepancies(gen, write_tree(Path(d) / str(seed), gen.files))
            if bad:
                failures.append((seed, bad[:3]))
                if stop_at_first:
                    break
    return failures, stats


_OLD_FILE_CFG_TEST = re.compile(r"#!\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
_INNER_SPANS = rs._inner_cfg_spans
MUTANTS = {
    "#![cfg(test)] ở bất kỳ đâu áp cả tệp (lỗi r2)": lambda: mock.patch.object(rs, "file_is_cfg_test", lambda m: bool(_OLD_FILE_CFG_TEST.search(m))),
    "bỏ phạm vi #![cfg(test)] đầu khối": lambda: mock.patch.object(rs, "_inner_cfg_spans", lambda m: []),
    "#![cfg(test)] đầu khối kéo tới cuối tệp": lambda: mock.patch.object(rs, "_inner_cfg_spans", lambda m: [(s, len(m)) for s, _ in _INNER_SPANS(m)]),
    "_item_end dừng ở `,` trong `< >` (lỗi r2)": lambda: mock.patch.object(rs, "_in_type_list", lambda text, pos: False),
    "đếm `< >` cả ngoài danh sách kiểu": lambda: mock.patch.object(rs, "_in_type_list", lambda text, pos: True),
    "bỏ ngữ cảnh thứ hai của tệp dùng chung (lỗi r1)": lambda: mock.patch.object(rs.Context, "key", lambda self: ()),
    "bỏ mod nội tuyến": lambda: mock.patch.object(rs, "_inline_mods", lambda masked: []),
    "câu if dừng ở `}` đầu tiên, bỏ sót else (lỗi r4)": lambda: mock.patch.object(rs, "_ELSE", re.compile(r"(?!)")),
    "else kéo cả câu sau (không dừng sau chuỗi if)": lambda: mock.patch.object(rs, "_ELSE", re.compile(r"\s*\S")),
}


class ScopeModel(unittest.TestCase):
    """Bộ quét khớp mô hình tham chiếu trên 500 mẫu seed cố định; mỗi đột biến của luật phạm vi bị mô hình bắt."""

    def test_scanner_matches_the_reference_model_on_fixed_seeds(self):
        failures, stats = run_samples(SEEDS)
        self.assertEqual(failures[:3], [], f"{len(failures)}/{len(SEEDS)} mẫu lệch")
        for feature in FEATURES:  # bộ sinh thật sự phủ từng dạng (không âm thầm teo lại)
            self.assertGreaterEqual(stats[feature], 20, (feature, dict(stats)))

    def test_each_mutant_of_the_scope_rules_is_caught(self):
        for name, patch in MUTANTS.items():
            with self.subTest(mutant=name), patch():
                failures, _ = run_samples(SEEDS, stop_at_first=True)
                self.assertTrue(failures, f"đột biến không bị bắt: {name}")


if __name__ == "__main__":
    unittest.main()
