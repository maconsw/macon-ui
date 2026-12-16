import random
import shutil
import subprocess
import sys
import tempfile
import types
import unittest
from pathlib import Path

import check_boundaries as cb

PINNED = "git+https://github.com/maconsw/macon-engine?rev=30d26e0309fb3b3e9d69b68f551d894221f32bac"


def pkg(name, deps=(), manifest="/x/crates/c/Cargo.toml"):
    """deps: tên, hoặc (tên, source)."""
    out = []
    for d in deps:
        n, s = (d, None) if isinstance(d, str) else d
        out.append({"name": n, "source": s})
    return {"name": name, "dependencies": out, "manifest_path": manifest}


class CrateDag(unittest.TestCase):
    def test_ui_repo_clean(self):
        md = {"packages": [pkg("macon-ui", [("macon-engine", PINNED), ("serde", "registry+x")])]}
        self.assertEqual(cb.check_crate_dag(md), [])

    def test_engine_repo_clean(self):
        md = {"packages": [pkg("macon-engine", ["wgpu"])]}
        self.assertEqual(cb.check_crate_dag(md), [])

    def test_engine_must_not_depend_on_ui(self):
        md = {"packages": [pkg("macon-engine", ["macon-ui"]), pkg("macon-ui")]}
        errs = cb.check_crate_dag(md)
        self.assertEqual(len(errs), 1)
        self.assertIn("macon-engine", errs[0])

    def test_engine_must_not_depend_on_ui_even_if_ui_not_in_workspace(self):
        # Repo engine: macon-ui không nằm trong workspace nhưng vẫn bị cấm.
        errs = cb.check_crate_dag({"packages": [pkg("macon-engine", [("macon-ui", PINNED)])]})
        self.assertEqual(len(errs), 1)

    def test_unknown_macon_crate(self):
        errs = cb.check_crate_dag({"packages": [pkg("macon-game")]})
        self.assertEqual(len(errs), 1)

    def test_ui_depends_on_unknown_macon_crate(self):
        errs = cb.check_crate_dag({"packages": [pkg("macon-ui", [("macon-game", PINNED)])]})
        self.assertEqual(len(errs), 1)

    def test_inspector_must_not_depend_on_ui(self):
        md = {"packages": [pkg("macon-ui"), pkg("macon-inspector", ["macon-ui"])]}
        self.assertEqual(len(cb.check_crate_dag(md)), 1)


class EngineSource(unittest.TestCase):
    def errs(self, source, members=("macon-ui",)):
        md = {"packages": [pkg(m, [("macon-engine", source)] if m == "macon-ui" else []) for m in members]}
        return cb.check_crate_dag(md)

    def test_pinned_git_ok(self):
        self.assertEqual(self.errs(PINNED), [])

    def test_pinned_git_dot_git_suffix_ok(self):
        self.assertEqual(self.errs(PINNED.replace("macon-engine?", "macon-engine.git?")), [])

    def test_registry_ok_after_release(self):
        self.assertEqual(self.errs("registry+https://github.com/rust-lang/crates.io-index"), [])

    def test_unpinned_git_rejected(self):
        for s in ("git+https://github.com/maconsw/macon-engine", "git+https://github.com/maconsw/macon-engine?branch=main"):
            self.assertEqual(len(self.errs(s)), 1, s)

    def test_other_repo_rejected(self):
        self.assertEqual(len(self.errs("git+https://github.com/evil/macon-engine?rev=30d26e0")), 1)
        # Tiền tố giống nhưng khác repo.
        self.assertEqual(len(self.errs("git+https://github.com/maconsw/macon-engine-fork?rev=30d26e0")), 1)

    def test_path_rejected_when_engine_not_in_workspace(self):
        errs = self.errs(None)
        self.assertEqual(len(errs), 1)
        self.assertIn("ADR 0009", errs[0])

    def test_path_ok_when_engine_in_workspace(self):
        self.assertEqual(self.errs(None, members=("macon-ui", "macon-engine")), [])


class OsApi(unittest.TestCase):
    def run_check(self, files, allow_platform):
        with tempfile.TemporaryDirectory() as d:
            src = Path(d)
            for rel, content in files.items():
                p = src / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_text(content, encoding="utf-8")
            return cb.check_os_api(src, allow_platform)

    def test_clean(self):
        self.assertEqual(self.run_check({"lib.rs": "pub mod render;", "render.rs": "use crate::geometry::Rect;"}, True), [])

    def test_engine_platform_may_use_os(self):
        self.assertEqual(self.run_check({"platform.rs": "use windows::Win32::Foundation::HWND;"}, True), [])
        self.assertEqual(self.run_check({"platform/win.rs": "use windows_sys::Win32::X;"}, True), [])

    def test_engine_other_module_must_not_use_os(self):
        errs = self.run_check({"render.rs": "let _ = winapi::um::winuser::GetDC;"}, True)
        self.assertEqual(len(errs), 1)
        self.assertIn("platform", errs[0])
        self.assertIn(":1:", errs[0])

    def test_engine_nested_module_must_not_use_os(self):
        self.assertEqual(len(self.run_check({"text/shape.rs": "use objc2::rc::Id;"}, True)), 1)

    def test_ui_crate_must_not_use_os_anywhere(self):
        # Với crate không phải engine, kể cả tệp tên `platform` cũng không được miễn.
        self.assertEqual(len(self.run_check({"platform.rs": "use windows::Win32::Foundation::HWND;"}, False)), 1)
        self.assertEqual(len(self.run_check({"widget.rs": "use jni::JNIEnv;"}, False)), 1)

    def test_raw_handle_and_winit_platform_outside_platform(self):
        for stmt in (
            "use winit::raw_window_handle::HasWindowHandle;",
            "use raw_window_handle::HasWindowHandle;",
            "use winit::platform::windows::WindowExtWindows;",
        ):
            self.assertGreaterEqual(len(self.run_check({"render.rs": stmt}, True)), 1, stmt)
            self.assertEqual(len(self.run_check({"widget.rs": stmt}, False)) >= 1, True, stmt)

    def test_platform_may_use_raw_handle(self):
        self.assertEqual(self.run_check({"platform.rs": "use winit::raw_window_handle::HasWindowHandle;"}, True), [])

    def test_plain_winit_window_type_not_flagged(self):
        self.assertEqual(self.run_check({"render.rs": "use winit::window::Window;"}, True), [])

    def test_line_number_is_reported(self):
        errs = self.run_check({"render.rs": "fn a() {}\n\nuse web_sys::Window;"}, True)
        self.assertIn(":3:", errs[0])

    def test_comment_is_ignored(self):
        self.assertEqual(self.run_check({"render.rs": "// khong dung windows::X o day"}, True), [])

    def test_similar_identifier_not_flagged(self):
        self.assertEqual(self.run_check({"render.rs": "use crate::windows_layout::X; let jnix::y = 1;"}, True), [])

    def test_missing_dir(self):
        self.assertEqual(len(cb.check_os_api("khong-ton-tai")), 1)


def write_tree(root, files):
    root = Path(root)
    for rel, content in files.items():
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(content, encoding="utf-8", newline="")
    return root


def layered_tree():
    """Cây giả sạch có đúng các module của `MODULE_LAYERS`: mỗi module nhắc module đầu của tầng ngay dưới."""
    names = [m for layer in cb.MODULE_LAYERS for m in layer]
    files = {"lib.rs": "".join(f"mod {m};\n" for m in names) + "pub use macon_engine as engine;\n"}
    for i, layer in enumerate(cb.MODULE_LAYERS):
        for m in layer:
            files[f"{m}.rs"] = f"use crate::{cb.MODULE_LAYERS[i - 1][0]}::X;\n" if i else ""
    return files


class EndToEnd(unittest.TestCase):
    """Chạy script thật trên một workspace giả (không cần mạng): `lib.rs` là `ui_src` rồi các `mod` của `layered_tree`;
    `files` thay hay thêm tệp dưới `src/`."""

    def make(self, d, ui_src, engine_dep, files=None):
        d = Path(d)
        tree = layered_tree()
        tree["lib.rs"] = ui_src + tree["lib.rs"]
        write_tree(d / "crates/macon-ui/src", {**tree, **(files or {})})
        (d / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n', encoding="utf-8")
        (d / "crates/macon-ui/Cargo.toml").write_text(
            f'[package]\nname = "macon-ui"\nversion = "0.0.1"\nedition = "2024"\n[dependencies]\n{engine_dep}\n', encoding="utf-8"
        )

    def run_script(self, d):
        script = Path(cb.__file__).resolve()
        return subprocess.run([sys.executable, str(script), "--root", str(d)], capture_output=True, text=True, encoding="utf-8")

    GIT = 'macon-engine = { git = "https://github.com/maconsw/macon-engine", rev = "30d26e0309fb3b3e9d69b68f551d894221f32bac" }'

    def test_clean_exit_0(self):
        with tempfile.TemporaryDirectory() as d:
            self.make(d, "pub fn f() {}\n", self.GIT)
            r = self.run_script(d)
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)

    def test_os_api_in_ui_exit_1(self):
        with tempfile.TemporaryDirectory() as d:
            self.make(d, "use windows::Win32::Foundation::HWND;\n", self.GIT)
            r = self.run_script(d)
            self.assertEqual(r.returncode, 1, r.stdout + r.stderr)
            self.assertIn("lib.rs:1", r.stdout)

    def test_unpinned_git_exit_1(self):
        with tempfile.TemporaryDirectory() as d:
            self.make(d, "", 'macon-engine = { git = "https://github.com/maconsw/macon-engine", branch = "main" }')
            r = self.run_script(d)
            self.assertEqual(r.returncode, 1, r.stdout + r.stderr)

    def test_broken_manifest_exit_2(self):
        with tempfile.TemporaryDirectory() as d:
            (Path(d) / "Cargo.toml").write_text("not toml [", encoding="utf-8")
            self.assertEqual(self.run_script(d).returncode, 2)

    def run_tree(self, files, ui_src=""):
        with tempfile.TemporaryDirectory() as d:
            self.make(d, ui_src, self.GIT, files)
            r = self.run_script(d)
        return r.returncode, r.stdout, r.stderr

    def test_module_cycle_exit_1(self):
        code, out, err = self.run_tree({"callback.rs": "\nuse crate::app::UiApp;\n"})
        self.assertEqual(code, 1, out + err)
        self.assertIn("vòng phụ thuộc giữa module app, callback,", out)
        self.assertIn("callback->app (", out)
        self.assertIn("/callback.rs:2)", out)

    def test_upward_edge_without_a_cycle_exit_1(self):
        # `shortcuts` (tầng 0) không được module nào của cây giả nhắc, nên cạnh đi lên từ nó không khép vòng.
        code, out, err = self.run_tree({"shortcuts.rs": "use crate::themes::Theme;\n"})
        self.assertEqual(code, 1, out + err)
        self.assertNotIn("vòng phụ thuộc", out)
        self.assertIn("/shortcuts.rs:1: module `shortcuts` (tầng 0) import `crate::themes` (tầng 2)", out)

    def test_module_without_a_layer_exit_1(self):
        code, out, err = self.run_tree({"extra.rs": ""}, "mod extra;\n")
        self.assertEqual(code, 1, out + err)
        self.assertIn("module `extra` chưa có tầng trong MODULE_LAYERS", out)

    def test_workspace_without_macon_ui_exit_2(self):
        # Không có crate để kiểm đồ thị thì không được báo OK.
        with tempfile.TemporaryDirectory() as d:
            self.make(d, "", self.GIT)
            manifest = Path(d) / "crates/macon-ui/Cargo.toml"
            manifest.write_text(manifest.read_text(encoding="utf-8").replace('"macon-ui"', '"other"'), encoding="utf-8")
            r = self.run_script(d)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("Không thấy crate `macon-ui`", r.stderr)


class RealTree(unittest.TestCase):
    """Cây thật của repo: không vòng, đúng tầng; và cùng cây đó với một cạnh ngược thì hỏng (kiểm không rỗng)."""

    SRC = Path(cb.__file__).resolve().parent.parent / "crates/macon-ui/src"

    def test_the_real_tree_has_no_cycle_and_respects_the_layers(self):
        self.assertTrue(self.SRC.is_dir(), self.SRC)
        self.assertEqual(cb.check_module_cycles(self.SRC), [])
        self.assertEqual(cb.check_module_layers(self.SRC), [])

    def copy_tree(self, d):
        return Path(shutil.copytree(self.SRC, Path(d) / "src"))

    def append(self, path, line):
        """Thêm `line` vào cuối tệp; trả số dòng của nó."""
        text = path.read_text(encoding="utf-8")
        self.assertTrue(text.endswith("\n"), path)
        path.write_text(text + line + "\n", encoding="utf-8", newline="")
        return text.count("\n") + 1

    def check_back_edge(self, root, table):
        """Thêm cạnh ngược `runtime -> widgets` vào cây sạch `root` rồi kiểm cả hai lỗi của nó; trả lỗi vòng. Không so danh
        sách thành viên của vòng hay số tầng cụ thể: chúng đổi khi cây thật có thêm module hợp lệ. Danh sách chính xác được
        kiểm trên cây cố định (`ModuleCycles`, `fixed_discrepancies`) và mô hình ngẫu nhiên (`graph_discrepancies`)."""
        at = f"{root.as_posix()}/runtime.rs:{self.append(root / 'runtime.rs', 'use crate::widgets::canvas::Canvas;')}"
        tier = {m: i for i, names in enumerate(table) for m in names}
        cycles, layers = cb.check_module_cycles(root), cb.check_module_layers(root, table)
        self.assertEqual(len(cycles), 1, cycles)
        self.assertIn(f"runtime->widgets ({at})", cycles[0])
        self.assertEqual(len(layers), 1, layers)
        up = f"module `runtime` (tầng {tier['runtime']}) import `crate::widgets` (tầng {tier['widgets']})"
        self.assertTrue(layers[0].startswith(f"{at}: {up}"), layers)
        return cycles[0]

    def test_one_upward_edge_in_the_real_tree_is_a_cycle_and_a_layer_error(self):
        with tempfile.TemporaryDirectory() as d:
            self.check_back_edge(self.copy_tree(d), cb.MODULE_LAYERS)

    def test_a_new_module_between_the_two_layers_keeps_the_upward_edge_check_valid(self):
        # `widgets -> between -> runtime` đi xuống nên cây vẫn sạch; cạnh ngược kéo `between` vào vòng và tầng mới dời
        # số tầng của `widgets`, nhưng hai lỗi cần thấy không đổi.
        above = next(i for i, names in enumerate(cb.MODULE_LAYERS) if "runtime" in names) + 1
        table = cb.MODULE_LAYERS[:above] + (("between",),) + cb.MODULE_LAYERS[above:]
        with tempfile.TemporaryDirectory() as d:
            root = self.copy_tree(d)
            self.append(root / "lib.rs", "mod between;")
            self.append(root / "widgets/mod.rs", "use crate::between::Between;")
            write_tree(root, {"between.rs": "use crate::runtime::UiRuntime;\n"})
            self.assertEqual(cb.check_module_cycles(root) + cb.check_module_layers(root, table), [])
            cycle = self.check_back_edge(root, table)
        self.assertIn("between->runtime (", cycle)
        self.assertIn("widgets->between (", cycle)


class ModuleCycles(unittest.TestCase):
    """Chép từ `ModuleCycles` của macon-engine (bỏ các test ngoại lệ: ở đây không có ngoại lệ), thêm các dạng viết khác."""

    def check(self, files):
        with tempfile.TemporaryDirectory() as d:
            return cb.check_module_cycles(write_tree(d, files))

    def test_acyclic_graph_is_clean(self):
        self.assertEqual(self.check({"lib.rs": "", "a.rs": "use crate::b::X;", "b.rs": "use crate::c::Y;", "c.rs": ""}), [])

    def test_two_module_cycle_is_an_error_in_the_engine_format(self):
        with tempfile.TemporaryDirectory() as d:
            root = write_tree(d, {"a.rs": "\nuse crate::b::X;", "b.rs": "use crate::a::Y;"})
            errs = cb.check_module_cycles(root)
            self.assertEqual(
                errs, [f"vòng phụ thuộc giữa module a, b: a->b ({root.as_posix()}/a.rs:2); b->a ({root.as_posix()}/b.rs:1)"]
            )

    def test_three_module_cycle_is_one_error(self):
        errs = self.check({"a.rs": "use crate::b::X;", "b.rs": "use crate::c::X;", "c.rs": "use crate::a::X;"})
        self.assertEqual(len(errs), 1, errs)
        self.assertIn("a, b, c", errs[0])

    def test_grouped_import_counts(self):
        files = {"a.rs": "use crate::{b::X, c::{Y, Z}};", "b.rs": "", "c.rs": "use crate::a::W;"}
        errs = self.check(files)
        self.assertEqual(len(errs), 1, errs)
        self.assertIn("a, c", errs[0])

    def test_path_in_expression_counts(self):
        self.assertEqual(len(self.check({"a.rs": "fn f() { crate::b::g(); }", "b.rs": "use crate::a::X;"})), 1)

    def test_every_spelling_of_an_edge_closes_a_cycle(self):
        lib = "mod a;\nmod b;\npub use b::Shown;\n"
        for name, files in {
            "pub use": {"a.rs": "pub use crate::b::X;"},
            "pub(crate) use": {"a.rs": "pub(crate) use crate::b::X;"},
            "super từ tệp gốc": {"a.rs": "use super::b::X;"},
            "super từ tệp con": {"a.rs": "mod inner;", "a/inner.rs": "use super::super::b::X;"},
            "bí danh": {"a.rs": "use crate::b as y;\nfn f() { y::g(); }"},
            "bí danh của gốc crate": {"a.rs": "use crate as root;\nfn f() { root::b::g(); }"},
            "tên re-export ở lib.rs": {"a.rs": "fn f(_: crate::Shown) {}"},
            "$crate trong macro": {"a.rs": "macro_rules! m { () => { $crate::b::g() }; }"},
        }.items():
            with self.subTest(form=name):
                errs = self.check({"lib.rs": lib, "b.rs": "use crate::a::W;", **files})
                self.assertEqual(len(errs), 1, errs)
                self.assertIn("giữa module a, b:", errs[0])

    def test_submodule_files_belong_to_their_top_level_module(self):
        files = {"text.rs": "", "text/caret.rs": "use crate::index::X;", "index.rs": "use crate::text::Y;"}
        self.assertEqual(len(self.check(files)), 1)

    def test_same_module_reference_is_not_an_edge(self):
        self.assertEqual(self.check({"a.rs": "use crate::a::X;", "a/inner.rs": "use crate::a::Y;"}), [])

    def test_comments_strings_and_cfg_test_modules_are_ignored(self):
        files = {
            "a.rs": "// use crate::b::X;\n/// crate::b::Y\nfn f() -> &'static str { \"crate::b::X\" }\n"
            "#[cfg(test)]\nmod tests {\n    use crate::b::Z;\n    fn t() { if true { } }\n}\n",
            "b.rs": "use crate::a::W;",
        }
        self.assertEqual(self.check(files), [])

    def test_code_after_cfg_test_module_still_counts(self):
        files = {"a.rs": "#[cfg(test)]\nmod tests { fn t() { } }\nuse crate::b::X;", "b.rs": "use crate::a::W;"}
        self.assertEqual(len(self.check(files)), 1)

    def test_independent_cycles_are_reported_separately(self):
        files = {"a.rs": "use crate::b::X;", "b.rs": "use crate::a::Y;", "c.rs": "use crate::d::X;", "d.rs": "use crate::c::Y;"}
        errs = self.check(files)
        self.assertEqual(len(errs), 2, errs)
        self.assertIn("a, b", errs[0])
        self.assertIn("c, d", errs[1])

    def test_missing_src_dir(self):
        self.assertEqual(len(cb.check_module_cycles("/không/có/thư/mục")), 1)

    def test_there_is_no_exception_list(self):
        self.assertEqual([n for n in dir(cb) if "ALLOW" in n], ["ALLOWED_CRATE_DEPS"])


class ModuleLayers(unittest.TestCase):
    LAYERS = (("low", "leaf"), ("mid",), ("left", "right"), ("top",))
    CLEAN = {
        "lib.rs": "mod leaf;\nmod left;\nmod low;\nmod mid;\nmod right;\nmod top;\npub use macon_engine as engine;\n",
        "low.rs": "use crate::engine::geometry::Rect;\n", "leaf.rs": "", "mid.rs": "use crate::low::X;\n",
        "left.rs": "use crate::mid::X;\nuse crate::leaf::Y;\n", "right.rs": "use crate::{low::X, mid::Y};\n",
        "top.rs": "use crate::left::X;\nuse crate::right::Y;\n",
    }

    def check(self, files=None, layers=LAYERS):
        with tempfile.TemporaryDirectory() as d:
            return cb.check_module_layers(write_tree(d, {**self.CLEAN, **(files or {})}), layers)

    def test_downward_edges_and_engine_paths_are_clean(self):
        self.assertEqual(self.check(), [])

    def test_upward_edge_is_reported_at_every_place(self):
        errs = self.check({"mid.rs": "use crate::low::X;\nuse crate::top::T;\nfn f() { crate::top::g(); }\n"})
        self.assertEqual(len(errs), 2, errs)
        tail = "module `mid` (tầng 1) import `crate::top` (tầng 3): chỉ được phụ thuộc tầng thấp hơn"
        self.assertTrue(errs[0].endswith("/mid.rs:2: " + tail), errs)
        self.assertTrue(errs[1].endswith("/mid.rs:3: " + tail), errs)

    def test_edge_inside_one_layer_is_an_error_in_both_directions(self):
        for a, b in (("left", "right"), ("right", "left")):
            with self.subTest(edge=f"{a}->{b}"):
                errs = self.check({f"{a}.rs": f"use crate::{b}::X;\n"})
                self.assertEqual(len(errs), 1, errs)
                self.assertIn(f"module `{a}` (tầng 2) import `crate::{b}` (tầng 2)", errs[0])

    def test_edges_of_child_files_count_for_the_top_level_module(self):
        errs = self.check({"mid.rs": "mod inner;\n", "mid/inner.rs": "\nuse super::super::top::T;\n"})
        self.assertEqual(len(errs), 1, errs)
        self.assertIn("/mid/inner.rs:2: module `mid`", errs[0])

    def test_module_without_a_layer_is_an_error(self):
        errs = self.check({"lib.rs": self.CLEAN["lib.rs"] + "mod extra;\n", "extra.rs": "use crate::top::T;\n"})
        self.assertEqual(errs, ["module `extra` chưa có tầng trong MODULE_LAYERS"])

    def test_test_only_module_needs_no_layer(self):
        lib = self.CLEAN["lib.rs"] + "#[cfg(test)]\nmod model;\n"
        self.assertEqual(self.check({"lib.rs": lib, "model.rs": "use crate::top::T;\n"}), [])

    def test_table_entry_that_left_the_tree_is_an_error(self):
        errs = self.check(layers=self.LAYERS + (("gone",),))
        self.assertEqual(len(errs), 1, errs)
        self.assertIn("mục `gone` của MODULE_LAYERS không còn trong cây", errs[0])

    def test_unknown_crate_root_name_is_an_error(self):
        errs = self.check({"low.rs": "fn f() { crate::gpu::draw(); }\n"})
        self.assertEqual(len(errs), 1, errs)
        self.assertIn("/low.rs:1: module `low` nhắc `crate::gpu`", errs[0])

    def test_name_reexported_by_lib_counts_as_its_module_only(self):
        lib = self.CLEAN["lib.rs"] + "pub use top::Shown;\n"
        self.assertEqual(self.check({"lib.rs": self.CLEAN["lib.rs"] + "pub use low::Shown;\n", "mid.rs": "use crate::Shown;\n"}), [])
        errs = self.check({"lib.rs": lib, "mid.rs": "use crate::Shown;\n"})
        self.assertEqual(len(errs), 1, errs)
        self.assertIn("import `crate::top`", errs[0])

    def test_missing_src_dir(self):
        self.assertEqual(len(cb.check_module_layers("/không/có/thư/mục")), 1)

    def test_default_table_names_each_module_once(self):
        names = [m for layer in cb.MODULE_LAYERS for m in layer]
        self.assertEqual(len(names), len(set(names)))


# ------------------------------------------------------------------------------------------ mô hình ngẫu nhiên

SEEDS = range(120)
# Mỗi dạng là MỘT dòng mã nên mỗi cạnh có đúng một chỗ `tệp:dòng`. `{b}`: module đích, `{k}`: số riêng của đoạn,
# `{up}`: `super::` đủ để về gốc crate từ tệp chứa đoạn. Tên re-export `Re_<b>` khai báo ở `lib.rs` (`GraphGen.files`).
FORMS = {
    "use": "use crate::{b}::X{k};",
    "pub use": "pub use crate::{b}::X{k};",
    "nhóm": "use crate::{{{b}::{{X{k}, Y{k}}}, engine::Z{k}}};",
    "biểu thức": "fn f{k}() {{ crate::{b}::g(); }}",
    "super": "use {up}{b}::X{k};",
    "bí danh": "use crate::{b} as al{k}; fn f{k}() {{ al{k}::g(); }}",
    "re-export ở lib.rs": "fn f{k}(_: crate::Re_{b}) {{}}",
    "$crate": "macro_rules! m{k} {{ () => {{ $crate::{b}::g() }}; }}",
}
HARMLESS = {
    "comment": "// use crate::{b}::X{k};",
    "doc": "/// [`crate::{b}::X{k}`]",
    "comment khối": "/* use crate::{b}::X{k}; */",
    "chuỗi": 'const S{k}: &str = "crate::{b}::X";',
    "cfg(test) mod": "#[cfg(test)] mod t{k} {{ use crate::{b}::X; }}",
    "tệp test": None,  # tệp con `tests.rs` nạp bằng `#[cfg(test)] mod tests;`
}


class GraphGen:
    """Một cây giả: module `m0..`, mỗi module có tệp gốc và tệp con `inner`, xếp vào ít nhất hai tầng; cạnh chỉ đi xuống
    (nên là DAG). `edges` là TẬP CẠNH BIẾT TRƯỚC; `pairs` là mọi cặp (a, b) có đường a -> .. -> b trong nó."""

    def __init__(self, seed):
        self.rng = rng = random.Random(seed)
        self.k = 0
        self.modules = [f"m{i}" for i in range(rng.randint(6, 14))]
        shuffled = rng.sample(self.modules, len(self.modules))
        cuts = sorted(rng.sample(range(1, len(shuffled)), rng.randint(1, min(5, len(shuffled) - 1))))
        self.layers = tuple(tuple(shuffled[i:j]) for i, j in zip([0] + cuts, cuts + [len(shuffled)]))
        self.tier = {m: i for i, names in enumerate(self.layers) for m in names}
        self.lines = {(m, f): [] for m in self.modules for f in ("root", "inner", "tests")}
        self.edges = set()
        self.forms = set()
        density = rng.choice((0.0, 0.05, 0.2, 0.5))
        for a in self.modules:
            for b in self.modules:
                if self.tier[b] < self.tier[a] and rng.random() < density:
                    self.add(a, b)
        if not self.edges:
            self.add(rng.choice(self.layers[-1]), rng.choice(self.layers[rng.randrange(len(self.layers) - 1)]))
        self.pairs = sorted((a, b) for a in self.modules for b in self.reach(a) if b != a)
        assert self.pairs, "bộ sinh: không có cặp (a, b) nào"

    def reach(self, a, reverse=False):
        seen, todo = {a}, [a]
        while todo:
            v = todo.pop()
            for x, y in self.edges:
                x, y = (y, x) if reverse else (x, y)
                if x == v and y not in seen:
                    seen.add(y)
                    todo.append(y)
        return seen

    def line(self, template, b, where):
        self.k += 1
        return template.format(b=b, k=self.k, up="super::" * (1 if where == "root" else 2))

    def add(self, a, b):
        """Viết cạnh `a -> b` bằng một dạng ngẫu nhiên; trả `(tệp, chỉ số dòng trong phần thân)`."""
        form, where = self.rng.choice(sorted(FORMS)), self.rng.choice(("root", "inner"))
        self.forms.add((form, where))
        self.edges.add((a, b))
        self.lines[a, where].append(self.line(FORMS[form], b, where))
        return a, where, len(self.lines[a, where]) - 1

    def add_harmless(self, a, b):
        form = self.rng.choice(sorted(HARMLESS))
        self.forms.add((form, "vô hại"))
        if HARMLESS[form] is None:
            self.lines[a, "tests"].append(self.line(FORMS["use"], b, "tests"))
        else:
            where = self.rng.choice(("root", "inner"))
            self.lines[a, where].append(self.line(HARMLESS[form], b, where))

    HEAD = ["mod inner;", "#[cfg(test)]", "mod tests;", "use crate::engine::geometry::Rect;"]

    def files(self):
        out = {"lib.rs": "".join(f"mod {m};\npub use {m}::Re_{m};\n" for m in self.modules) + "pub use macon_engine as engine;\n"}
        for m in self.modules:
            out[f"{m}.rs"] = "\n".join(self.HEAD + self.lines[m, "root"]) + "\n"
            for f in ("inner", "tests"):
                out[f"{m}/{f}.rs"] = "\n".join(self.lines[m, f]) + "\n"
        return out

    def place(self, at):
        m, where, i = at
        return f"{m}.rs:{i + 1 + len(self.HEAD)}" if where == "root" else f"{m}/{where}.rs:{i + 1}"


def graph_discrepancies(checker, gen):
    """Chỗ `checker` (module `check_boundaries` hoặc đột biến của nó) lệch oracle trên mẫu `gen`."""
    bad = []

    def run():
        with tempfile.TemporaryDirectory() as d:
            root = write_tree(d, gen.files())
            strip = lambda errs: [e.replace(root.as_posix() + "/", "") for e in errs]
            edges = {e for e in checker.module_edges(root) if e[1] in gen.tier}
            return edges, strip(checker.check_module_cycles(root)), strip(checker.check_module_layers(root, gen.layers))

    # Oracle 1: cây DAG theo tầng không có lỗi nào; đồ thị đọc được đúng bằng đồ thị đã viết.
    edges, cycles, layers = run()
    if edges != gen.edges:
        bad.append(f"oracle 1: cạnh thiếu {sorted(gen.edges - edges)}, thừa {sorted(edges - gen.edges)}")
    if cycles or layers:
        bad.append(f"oracle 1: {(cycles + layers)[:2]}")
    a, b = gen.rng.choice(gen.pairs)
    # Oracle 3: cạnh ngược trong phần không phải mã production không đổi gì.
    gen.add_harmless(b, a)
    if run() != (edges, cycles, layers):
        bad.append(f"oracle 3: cạnh ngược vô hại {b}->{a} làm đổi kết quả")
    # Oracle 2: cạnh ngược b -> a khép đúng một SCC = Reach(a) giao CoReach(b) của DAG trước đột biến.
    want = sorted(gen.reach(a) & gen.reach(b, reverse=True))
    at = gen.place(gen.add(b, a))
    _, cycles, layers = run()
    heads = [e.split(": ", 1)[0] for e in cycles]
    if heads != [f"vòng phụ thuộc giữa module {', '.join(want)}"]:
        bad.append(f"oracle 2: SCC {heads}, cần {want}")
    elif f"{b}->{a} ({at})" not in cycles[0]:
        bad.append(f"oracle 2: thiếu {b}->{a} ({at}) trong {cycles[0]}")
    up = f"module `{b}` (tầng {gen.tier[b]}) import `crate::{a}` (tầng {gen.tier[a]})"
    if len(layers) != 1 or not layers[0].startswith(f"{at}: {up}"):
        bad.append(f"oracle 2: tầng {layers}, cần đúng một lỗi {at}: {up}")
    return bad


DIAMOND = {"a.rs": "use crate::x::T;\nuse crate::y::T;\nuse crate::z::T;\n", "x.rs": "use crate::b::T;\n",
           "y.rs": "use crate::b::T;\n", "b.rs": "use crate::a::T;\n", "w.rs": "use crate::b::T;\n", "z.rs": ""}


def fixed_discrepancies(checker):
    """Ca cố định mà mô hình ngẫu nhiên không sinh: hình thoi, hai SCC độc lập, cạnh cùng tầng."""
    bad = []
    with tempfile.TemporaryDirectory() as d:
        heads = [e.split(": ", 1)[0] for e in checker.check_module_cycles(write_tree(d, DIAMOND))]
        if heads != ["vòng phụ thuộc giữa module a, b, x, y"]:
            bad.append(f"hình thoi: {heads}")
    with tempfile.TemporaryDirectory() as d:
        files = {"a.rs": "use crate::b::X;", "b.rs": "use crate::a::Y;", "c.rs": "use crate::d::X;", "d.rs": "use crate::c::Y;"}
        if len(checker.check_module_cycles(write_tree(d, files))) != 2:
            bad.append("hai SCC độc lập")
    with tempfile.TemporaryDirectory() as d:
        root = write_tree(d, {"lib.rs": "mod a;\nmod b;\n", "a.rs": "use crate::b::X;", "b.rs": ""})
        if len(checker.check_module_layers(root, (("a", "b"),))) != 1:
            bad.append("cạnh cùng tầng")
    return bad


CHECKER_SOURCE = Path(cb.__file__).read_text(encoding="utf-8")
_EDGES = "    return rs.module_edges(rs.Crate(src), conservative=True)\n"
_FILTERED = (
    "    edges = rs.module_edges(rs.Crate(src), conservative=True)\n"
    "    kept = {{k: [(p, n) for p, n in v if {keep}] for k, v in edges.items()}}\n"
    "    return {{k: v for k, v in kept.items() if v}}\n"
)
CHECKER_MUTANTS = {
    "bỏ cạnh `pub use`": (_EDGES, _FILTERED.format(keep='"pub use" not in Path(p).read_text(encoding="utf-8").split("\\n")[n - 1]')),
    "bỏ tệp của module con": (_EDGES, _FILTERED.format(keep="Path(p).parent == Path(src)")),
    "tính cả mã test": (_EDGES, _EDGES.replace("conservative=True", "conservative=True, include_tests=True")),
    "cho phép cạnh cùng tầng": ("or tier[b] < tier[a]:", "or tier[b] <= tier[a]:"),
    "đảo chiều tầng": ("or tier[b] < tier[a]:", "or tier[b] > tier[a]:"),
    "bỏ SCC cuối": ("    return sorted(out)\n", "    return sorted(out)[:-1]\n"),
    "chỉ báo SCC đầu": ("    return sorted(out)\n", "    return sorted(out)[:1]\n"),
    "chỉ báo SCC hai module": ("            if len(comp) > 1:\n", "            if len(comp) == 2:\n"),
    "không cập nhật low qua cạnh về nút đang mở": ("                low[v] = min(low[v], index[w])\n", "                pass\n"),
}


def checker_mutant(old, new):
    """`check_boundaries` với đoạn `old` (phải có đúng một lần) thay bằng `new`."""
    assert CHECKER_SOURCE.count(old) == 1, f"đoạn đột biến không còn khớp đúng một lần: {old!r}"
    mod = types.ModuleType("check_boundaries_mutant")
    mod.__file__ = cb.__file__
    exec(compile(CHECKER_SOURCE.replace(old, new), "check_boundaries_mutant.py", "exec"), mod.__dict__)
    return mod


class GraphModel(unittest.TestCase):
    """Hai hàm đồ thị khớp mô hình DAG ngẫu nhiên (seed cố định); mỗi đột biến của checker bị bắt."""

    def test_checker_matches_the_random_dag_model(self):
        forms = set()
        for seed in SEEDS:
            gen = GraphGen(seed)
            self.assertEqual(graph_discrepancies(cb, gen), [], f"seed {seed}")
            forms |= gen.forms
        want = {(f, w) for f in FORMS for w in ("root", "inner")} | {(f, "vô hại") for f in HARMLESS}
        self.assertEqual(want - forms, set())  # bộ sinh thật sự phủ mọi dạng

    def test_fixed_shapes(self):
        self.assertEqual(fixed_discrepancies(cb), [])

    def test_each_mutant_of_the_checker_is_caught(self):
        for name, edit in CHECKER_MUTANTS.items():
            with self.subTest(mutant=name):
                checker = checker_mutant(*edit)
                caught = fixed_discrepancies(checker) or any(graph_discrepancies(checker, GraphGen(seed)) for seed in SEEDS)
                self.assertTrue(caught, f"đột biến không bị bắt: {name}")


if __name__ == "__main__":
    unittest.main()
