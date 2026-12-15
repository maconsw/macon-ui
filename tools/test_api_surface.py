import contextlib
import copy
import io
import json
import tempfile
import unittest
from pathlib import Path

import api_surface as ap


def item(name, kind="struct", vis="pub", cls="production"):
    return {"kind": kind, "name": name, "path": "src/x.rs", "line": 1, "class": cls, "vis": vis}


def block(type_, methods=(), trait=None, cls="production"):
    return {
        "impl": "trait" if trait else "inherent", "type": type_, "trait": trait, "path": "src/x.rs", "line": 1, "class": cls,
        "methods": [{"name": n, "line": 1, "class": "production", "vis": v} for n, v in methods],
    }


def module(name, api=(), methods=(), visibility="pub"):
    return {"name": name, "visibility": visibility, "api": list(api), "methods": list(methods)}


MODEL = {
    "modules": [
        module("app", [item("UiApp"), item("run", "fn")], [block("UiApp", [("new", "pub"), ("len", "pub"), ("inner", "pub(crate)")])]),
        module("layouts", [item("Length", "enum")], [block("Length", [("fmt", "")], "fmt::Debug")]),
        module("host", [item("Hidden")], [block("Hidden", [("go", "pub")]), block("Hidden", trait="Clone")], "private"),
        module("widgets", [item("list", "mod")], [block("ListItem", [("new", "pub")])]),
    ],
    "widgets": [module("list", [item("ListItem")], [block("ListItem", [("new", "pub")])])],
}


class Surface(unittest.TestCase):
    def setUp(self):
        self.new = copy.deepcopy(MODEL)
        self.app, self.layouts, self.host, self.widgets = self.new["modules"]

    def lines(self):
        return ap.diff(ap.surface(MODEL), ap.surface(self.new))

    def test_the_lines_of_a_model(self):
        self.assertEqual(sorted(ap.surface(MODEL)), [
            "impl Length Debug", "item app UiApp", "item app run", "item layouts Length", "item widgets list",
            "item widgets::list ListItem", "method Hidden go", "method ListItem new", "method UiApp len", "method UiApp new",
        ])

    def test_a_type_moved_down_with_a_reexport_does_not_differ(self):
        self.layouts["api"] = [item("Length", "use")]
        self.host["api"].append(item("Length", "enum"))
        self.host["methods"] += self.layouts["methods"]
        self.host["methods"][-1]["trait"] = "std::fmt::Debug"
        self.layouts["methods"] = []
        self.assertEqual(self.lines(), [])

    def test_an_impl_block_split_in_two_files_does_not_differ(self):
        self.app["methods"] = [block("UiApp", [("new", "pub")])]
        self.host["methods"].append(block("UiApp", [("len", "pub")]))
        self.assertEqual(self.lines(), [])

    def test_a_lost_or_renamed_item_differs(self):
        self.app["api"][1]["name"] = "start"
        self.assertEqual(self.lines(), ["- item app run", "+ item app start"])

    def test_a_lost_widget_item_differs(self):
        self.new["widgets"][0]["api"] = []
        self.assertEqual(self.lines(), ["- item widgets::list ListItem"])

    def test_narrowing_pub_to_pub_crate_differs(self):
        self.app["api"][1]["vis"] = "pub(crate)"
        self.app["methods"][0]["methods"][1]["vis"] = "pub(crate)"
        self.assertEqual(self.lines(), ["- item app run", "- method UiApp len"])

    def test_a_lost_method_differs(self):
        del self.app["methods"][0]["methods"][0]
        self.assertEqual(self.lines(), ["- method UiApp new"])

    def test_a_lost_trait_impl_differs(self):
        self.layouts["methods"] = []
        self.assertEqual(self.lines(), ["- impl Length Debug"])

    def test_a_type_argument_of_the_trait_is_kept_without_its_path(self):
        self.app["methods"].append(block("UiApp", trait="From<crate::layouts::Length>"))
        self.assertEqual(self.lines(), ["+ impl UiApp From<Length>"])

    def test_a_module_that_becomes_private_loses_its_items(self):
        self.layouts["visibility"] = "private"
        self.assertEqual(self.lines(), ["- impl Length Debug", "- item layouts Length"])

    def test_test_only_entries_do_not_count(self):
        self.app["api"].append(item("Probe", cls="test-only"))
        self.app["methods"].append(block("UiApp", [("probe", "pub")], cls="test-only"))
        self.assertEqual(self.lines(), [])

    def test_a_signature_change_is_not_seen(self):
        # Giới hạn đã biết: CODEMAP không có chữ ký nên `len() -> u32` thành `-> u64` cho cùng mô hình; dòng và loại
        # mục là phần duy nhất có thể khác. `test_rustdoc_surface.py` kiểm ca này.
        self.app["methods"][0]["methods"][1]["line"] = 99
        self.assertEqual(self.lines(), [])


class CommandLine(unittest.TestCase):
    def run_main(self, old, new):
        out, err = io.StringIO(), io.StringIO()
        with tempfile.TemporaryDirectory() as d:
            paths = [str(Path(d) / n) for n in ("old.json", "new.json")]
            for path, text in zip(paths, (old, new)):
                Path(path).write_text(text, encoding="utf-8")
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = ap.main(paths)
        return code, out.getvalue(), err.getvalue()

    def test_exit_codes(self):
        same = json.dumps(MODEL)
        other = copy.deepcopy(MODEL)
        other["modules"][0]["api"].pop()
        self.assertEqual(self.run_main(same, same)[0], 0)
        code, out, _ = self.run_main(same, json.dumps(other))
        self.assertEqual(code, 1)
        self.assertIn("- item app run", out)
        for broken in ("{", "{}"):
            code, _, err = self.run_main(same, broken)
            self.assertEqual(code, 2)
            self.assertIn("new.json", err)

    def test_the_committed_code_map_is_readable(self):
        path = Path(ap.__file__).resolve().parent.parent / "docs" / "CODEMAP.json"
        lines = ap.surface(json.loads(path.read_text(encoding="utf-8")))
        for line in ("item app UiHost", "item layouts Length", "method UiApp new", "item widgets::text_input CaretMetrics"):
            self.assertIn(line, lines)


if __name__ == "__main__":
    unittest.main()
