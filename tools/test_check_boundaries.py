import json
import subprocess
import sys
import tempfile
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


class EndToEnd(unittest.TestCase):
    """Chạy script thật trên một workspace giả (không cần mạng)."""

    def make(self, d, ui_src, engine_dep):
        d = Path(d)
        (d / "crates/macon-ui/src").mkdir(parents=True)
        (d / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = ["crates/*"]\n', encoding="utf-8")
        (d / "crates/macon-ui/Cargo.toml").write_text(
            f'[package]\nname = "macon-ui"\nversion = "0.0.1"\nedition = "2024"\n[dependencies]\n{engine_dep}\n', encoding="utf-8"
        )
        (d / "crates/macon-ui/src/lib.rs").write_text(ui_src, encoding="utf-8")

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


if __name__ == "__main__":
    unittest.main()
