"""Test của `rustdoc_surface.py` trên HTML rustdoc THẬT, cắt nhỏ, ở `tools/testdata/rustdoc_surface/`.

Nguồn: `cargo doc --workspace --no-deps --locked` bằng rustdoc 1.96.0 (ac68faa20 2026-05-25) trên cây của b0482d9 (`base`)
và hai bản đột biến ca k1, k2 của changes/U-ARCH-HARDEN-design.md §4.5. Mỗi mảnh giữ nguyên từng byte, chỉ bỏ bớt mảnh:
  - `k1`: `UiApp::click_count` trả `u64` thay cho `u32`, giữ tên;
  - `k2`: thêm `Hash` vào derive của `TextRole`.
"""
import contextlib
import io
import re
import shutil
import tempfile
import unittest
from pathlib import Path

import rustdoc_surface as rd

DATA = Path(__file__).resolve().parent / "testdata" / "rustdoc_surface"
APP, ROLE = "app/struct.UiApp.html", "components/enum.TextRole.html"
APP_IMPL = "impl<A: Ui> UiApp<A> where A::Msg: Clone + 'static,"


class Fixture(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name) / "macon_ui"
        shutil.copytree(DATA / "base" / "macon_ui", self.root)
        self.base = set(rd.surface(self.root))

    def change(self):
        """(dòng mất, dòng thêm) so với `base`."""
        now = set(rd.surface(self.root))
        return sorted(self.base - now), sorted(now - self.base)

    def edit(self, rel, change):
        path = self.root / rel
        old = path.read_text(encoding="utf-8")
        new = change(old)
        self.assertNotEqual(old, new)
        path.write_text(new, encoding="utf-8", newline="\n")


class RealHtml(Fixture):
    def test_every_kind_of_line_is_read(self):
        for line in (
            "all.html | mục | testing::FakeHost",
            "index.html | mục | pub use macon_engine as engine;",
            "index.html | mục | app",
            APP,
            f"{APP} | {APP_IMPL}",
            f"{APP} | {APP_IMPL} | pub fn click_count(&self) -> u32",
            f"{APP} | impl<A> Send for UiApp<A> where A: Send, <A as Ui>::Msg: Send,",
            f"{ROLE} | decl | #[non_exhaustive] pub enum TextRole {{ Caption, Body, Title, Headline, Mono, }}",
            f"{ROLE} | Caption",
            f"{ROLE} | impl Clone for TextRole | fn clone(&self) -> TextRole",
            f"{ROLE} | impl Copy for TextRole",
            f"{ROLE} | impl<T, U> Into<U> for T where U: From<T>, | fn into(self) -> U",
            "testing/struct.FakeHost.html",
        ):
            self.assertIn(line, self.base)

    def test_source_links_anchors_and_documentation_are_left_out(self):
        text = "\n".join(self.base)
        for word in ("Source", "§", "Returns", "Expand", "1.0.0"):
            self.assertNotIn(word, text)

    def test_k1_a_return_type_changed_under_the_same_name_differs(self):
        shutil.copytree(DATA / "k1" / "macon_ui", self.root, dirs_exist_ok=True)
        self.assertEqual(self.change(), (
            [f"{APP} | {APP_IMPL} | pub fn click_count(&self) -> u32"],
            [f"{APP} | {APP_IMPL} | pub fn click_count(&self) -> u64"],
        ))

    def test_k2_a_new_derive_shows_as_a_trait_impl_and_losing_it_differs_too(self):
        shutil.copytree(DATA / "k2" / "macon_ui", self.root, dirs_exist_ok=True)
        lost, added = self.change()
        self.assertEqual(lost, [])
        self.assertEqual(added, [
            f"{ROLE} | impl Hash for TextRole",
            f"{ROLE} | impl Hash for TextRole | fn hash<__H: Hasher>(&self, state: &mut __H)",
            f"{ROLE} | impl Hash for TextRole | fn hash_slice<H>(data: &[Self], state: &mut H) where H: Hasher, Self: Sized,",
        ])
        self.base = set(rd.surface(self.root))
        shutil.copytree(DATA / "base" / "macon_ui", self.root, dirs_exist_ok=True)
        self.assertEqual(self.change(), (added, []))

    def test_k3_the_same_html_gives_the_same_output(self):
        outs = []
        for _ in range(2):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(rd.main([str(self.root)]), 0)
            outs.append(out.getvalue())
        self.assertEqual(outs[0], outs[1])
        lines = outs[0].splitlines()
        self.assertEqual((lines[0], lines[-2]), ("API-SURFACE-BEGIN", "API-SURFACE-END"))
        self.assertRegex(lines[-1], r"^API-SURFACE-SHA256=[0-9a-f]{64}$")


class Neutral(Fixture):
    """Thay đổi do chuyển mã giữa các tệp: không được lệch."""

    def test_an_impl_block_split_in_two_with_the_same_header(self):
        def split(html):
            start = html.index('<details class="toggle implementors-toggle" open>')
            head = html[start:html.index('<div class="impl-items">') + len('<div class="impl-items">')]
            second = html.rindex('<details class="toggle method-toggle" open>')
            return html[:second] + "</div></details>" + head + html[second:]

        self.edit(APP, split)
        self.assertEqual(self.change(), ([], []))

    def test_the_order_of_impl_blocks(self):
        self.edit(ROLE, _swap_impls)
        self.assertEqual(self.change(), ([], []))

    def test_source_links_and_line_numbers(self):
        self.edit(APP, lambda html: re.sub(r"macon_ui/app\.rs\.html#[\d-]+", "macon_ui/runtime/cx.rs.html#7-9", html))
        self.assertEqual(self.change(), ([], []))

    def test_a_redirect_page_of_a_private_module(self):
        page = (self.root / "testing/host/struct.FakeHost.html").read_text(encoding="utf-8")
        self.assertFalse([line for line in self.base if line.startswith("testing/host/")])
        (self.root / "fakes").mkdir()
        (self.root / "fakes/struct.FakeHost.html").write_text(page.replace("../../../", "../../"), encoding="utf-8")
        self.assertEqual(self.change(), ([], []))

    def test_the_rendered_sources_and_the_search_pages(self):
        (self.root / "src").mkdir()
        for rel in ("src/app.rs.html", "search.html", "settings.html", "help.html"):
            (self.root / rel).write_text("<p>x</p>", encoding="utf-8")
        self.assertEqual(self.change(), ([], []))


def _swap_impls(html):
    """Đổi chỗ khối `impl Clone` và `impl Copy` ở trang `TextRole`."""
    clone = html[html.index("<details", html.index('id="trait-implementations-list"')):html.index('<section id="impl-Copy')]
    copy = html[html.index('<section id="impl-Copy'):html.index("</section>", html.index('<section id="impl-Copy')) + 10]
    return html.replace(clone + copy, copy + clone)


class Strict(Fixture):
    """Thay đổi thật, và HTML lạ: lệch hoặc lỗi, không bao giờ im lặng."""

    def test_a_changed_bound_in_an_impl_header_differs(self):
        self.edit(APP, lambda html: html.replace("'static,</div></h3>", "'static + Send,</div></h3>", 1))
        self.assertTrue(all(self.change()))

    def test_a_removed_item_page_differs(self):
        (self.root / APP).unlink()
        self.assertIn(APP, self.change()[0])

    def test_a_redirect_to_a_missing_page_is_an_error(self):
        (self.root / "testing/struct.FakeHost.html").unlink()
        self.assert_format_error("testing/host/struct.FakeHost.html")

    def test_a_renamed_css_class_is_an_error(self):
        for tag, old, new in (("decl", "rust item-decl", "rust item-declaration"), ("h3", 'h3 class="code-header"', 'h3 class="code-head"'),
                              ("h4", 'h4 class="code-header"', 'h4 class="code-head"')):
            with self.subTest(block=tag):
                shutil.copytree(DATA / "base" / "macon_ui", self.root, dirs_exist_ok=True)
                self.edit(ROLE, lambda html: html.replace(old, new))
                self.assert_format_error(ROLE)

    def test_one_unread_signature_among_many_is_an_error(self):
        h3, h4 = 'h3 class="code-header"', 'h4 class="code-header"'
        for page, tag, after in (
            (APP, h4, 'id="method.click_count"'), (APP, h4, 'id="method.runtime"'), (APP, h3, 'id="impl-Send-for'),
            (ROLE, h4, 'id="method.clone_from"'), (ROLE, h3, 'id="variant.Body"'), (ROLE, h3, 'id="impl-Copy-for'),
        ):
            with self.subTest(after=after):
                shutil.copytree(DATA / "base" / "macon_ui", self.root, dirs_exist_ok=True)

                def rename(html):
                    at = html.index(tag, html.index(after))
                    return html[:at] + tag.replace("code-header", "code-head") + html[at + len(tag):]

                self.edit(page, rename)
                self.assert_format_error(after.split('"')[1])

    def test_a_signature_outside_a_known_item_is_an_error(self):
        self.edit(APP, lambda html: html.replace('<section id="method.runtime" class="method">', '<div id="method.runtime" class="method">')
                  .replace("UiRuntime</a></h4></section>", "UiRuntime</a></h4></div>"))
        self.assert_format_error(APP)

    def test_a_module_page_whose_item_list_is_not_recognised_is_an_error(self):
        for count in (-1, 1):  # mọi danh sách; chỉ danh sách đầu ("Re-exports")
            with self.subTest(count=count):
                shutil.copytree(DATA / "base" / "macon_ui", self.root, dirs_exist_ok=True)
                self.edit("index.html", lambda html: html.replace("item-table", "item-list", count))
                self.assert_format_error("index.html")

    def test_an_empty_folder_is_an_error(self):
        shutil.rmtree(self.root)
        self.root.mkdir()
        self.assert_format_error(self.root.name)

    def assert_format_error(self, word):
        with self.assertRaises(rd.FormatError) as caught:
            rd.surface(self.root)
        self.assertIn(word, str(caught.exception))
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            self.assertEqual(rd.main([str(self.root)]), 2)
        self.assertEqual(out.getvalue(), "")

    def test_a_module_without_items_is_fine(self):
        (self.root / "widgets").mkdir()
        (self.root / "widgets/index.html").write_text("<h1>Module widgets</h1>", encoding="utf-8")
        self.assertEqual(self.change(), ([], ["widgets/index.html"]))


if __name__ == "__main__":
    unittest.main()
