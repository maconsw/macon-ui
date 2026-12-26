#!/usr/bin/env python3
"""In bề mặt API công khai KÈM CHỮ KÝ của một crate từ HTML của rustdoc (chỉ stdlib; đã chạy với rustdoc stable 1.96.0 và 1.101.0).

rustdoc JSON cần nightly nên nguồn là HTML mà `cargo doc --no-deps` đã dựng. Đọc mọi `*.html` dưới thư mục của crate
(`target/doc/macon_ui`; bỏ `src/`, `static.files/`, `search*`, `settings.html`, `help.html`) và in một dòng cho mỗi:
  - `trang`: mỗi tệp HTML, tức mỗi mục công khai ở đường dẫn công khai của nó;
  - `trang | mục | <văn bản>`: mỗi dòng của danh sách mục ở trang module (kể cả "Re-exports") và của `all.html`;
  - `trang | decl | <khai báo>`: khối khai báo (trường `pub`, biến thể, chữ ký hàm, giá trị hằng, toàn bộ trait);
  - `trang | <header>`: header của khối `impl` (kể cả impl của trait, auto trait, blanket) hoặc một biến thể của enum;
  - `trang | <header> | <chữ ký>`: mỗi phương thức, hằng, kiểu liên kết; header trống khi mục thuộc chính trait của trang.
Trang chuyển hướng bị bỏ: rustdoc sinh chúng ở đường dẫn của module RIÊNG TƯ chứa mục được re-export (vd.
`testing/host/struct.FakeHost.html` của `pub use host::FakeHost`), không phải đường dẫn công khai; đích phải có trang.
Dòng được gộp khoảng trắng, sắp xếp, bỏ trùng. Không phụ thuộc thứ tự khối, số khối `impl` cùng header, số dòng mã, liên
kết "Source", neo `§` hay tài liệu; nên chuyển mã giữa các tệp mà giữ API thì hai lượt cho cùng tập dòng.

Giới hạn: so văn bản, nên kiểu hiện bằng tên cuối (hai kiểu trùng tên khác đường dẫn không phân biệt được); không thấy
`macro_rules!` không export và mục `#[doc(hidden)]`.

Dùng:  python tools/rustdoc_surface.py target/doc/macon_ui
Mỗi mục của trang (`<section>` của một khối `impl`, biến thể, phương thức, hằng, kiểu liên kết) phải cho đúng một header hay chữ
ký, và mỗi danh sách của trang module phải đọc được: thiếu hoặc thừa một cái là lỗi, không phải dòng bị bỏ.

In các dòng giữa `API-SURFACE-BEGIN` và `API-SURFACE-END`, rồi `API-SURFACE-SHA256=<băm của các dòng>`. Lưu khối đó và
`diff` với bản trước. Thoát 0; 2 nếu không thấy trang nào hoặc HTML không có cấu trúc đã biết (rustdoc đổi bản: phải xem
lại bộ đọc, không được coi là "không lệch").
"""
import argparse
import hashlib
import re
import sys
from html.parser import HTMLParser
from pathlib import Path

SKIP_DIRS = ("src", "static.files")
SKIP_FILES = ("settings.html", "help.html")
# Trang của một mục (`struct.X.html`...); trang module là `index.html`.
NOT_ITEM_PAGES = ("index.html", "all.html")
# Thẻ không có thẻ đóng: không được đếm vào độ sâu của phần đang bỏ.
_VOID = ("area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr")
_REDIRECT = re.compile(r'<meta http-equiv="refresh" content="0;URL=([^"]+)">')


class FormatError(Exception):
    """HTML không có cấu trúc mà bộ đọc này biết."""


class _Page(HTMLParser):
    """Đọc một trang: `lines` là phần sau tên trang của mỗi dòng (tuple)."""

    def __init__(self, all_items=False):
        super().__init__(convert_charrefs=True)
        self.all_items = all_items  # `all.html`: mục là `<li>`; trang module: `<dt>` trong `<dl class="item-table">`
        self.lines = []
        self.header = ""
        self.capture = None  # (thẻ, loại) đang gom văn bản
        self.text = []
        self.skip = None  # [thẻ, độ sâu] của phần tử đang bỏ
        self.in_table = False
        self.sections = 0  # số tiêu đề mục của rustdoc (`Structs`, `Re-exports`...)
        self.tables = 0  # số danh sách `item-table`
        self.items = []  # `<section>` đang mở: [id, số header/chữ ký đã đọc]

    def handle_starttag(self, tag, attrs):
        classes = (dict(attrs).get("class") or "").split()
        if self.skip:
            if tag == self.skip[0] and tag not in _VOID:
                self.skip[1] += 1
            return
        if self.capture:
            if "anchor" in classes or "rightside" in classes or tag == "summary":
                self.skip = [tag, 1]
            elif tag in ("br", "div"):
                self.text.append(" ")
            return
        if tag == "h2":
            self.header = ""
            self.sections += "section-header" in classes
        elif tag == "dl":
            self.in_table = "item-table" in classes
            self.tables += self.in_table
        elif tag == "section":
            self.items.append([dict(attrs).get("id") or "", 0])
        elif tag == "pre" and "item-decl" in classes:
            self._start(tag, "decl")
        elif tag in ("h3", "h4") and "code-header" in classes:
            if not self.items or self._is_frame(self.items[-1][0]):
                raise FormatError(f"`code-header` ngoài mọi mục ở dòng {self.getpos()[0]}")
            self.items[-1][1] += 1
            self._start(tag, "header" if tag == "h3" else "member")
        elif (tag == "dt" and self.in_table) or (tag == "li" and self.all_items):
            self._start(tag, "item")

    @staticmethod
    def _is_frame(section_id):
        """`<section>` là khung trang (phần chính, thanh bên), không phải một mục."""
        return section_id == "main-content" or section_id.startswith("rustdoc-")

    def _start(self, tag, kind):
        self.capture, self.text = (tag, kind), []

    def handle_endtag(self, tag):
        if self.skip:
            if tag == self.skip[0]:
                self.skip[1] -= 1
                if not self.skip[1]:
                    self.skip = None
            return
        if not self.capture:
            if tag == "section" and self.items:
                name, count = self.items.pop()
                if count != 1 and not self._is_frame(name):
                    raise FormatError(f"mục `{name}` có {count} `code-header`, cần đúng một (dòng {self.getpos()[0]})")
            return
        if tag != self.capture[0]:
            if tag == "div":
                self.text.append(" ")
            return
        kind, self.capture = self.capture[1], None
        text = " ".join("".join(self.text).split())
        if not text:
            raise FormatError(f"khối {kind} rỗng ở dòng {self.getpos()[0]}")
        if kind == "decl":
            self.lines.append(("decl", text))
        elif kind == "item":
            self.lines.append(("mục", text))
        elif kind == "header":
            self.header = text
            self.lines.append((text,))
        else:
            self.lines.append((self.header, text))

    def handle_data(self, data):
        if self.capture and not self.skip:
            self.text.append(data)


def page_lines(name, html):
    """Các dòng của trang `name` (đường dẫn tương đối, dùng `/`)."""
    base = name.rsplit("/", 1)[-1]
    page = _Page(all_items=base == "all.html")
    try:
        page.feed(html)
        page.close()
    except FormatError as e:
        raise FormatError(f"{name}: {e}") from None
    if page.capture or page.skip or page.items:
        raise FormatError(f"{name}: khối chưa đóng")
    decls = sum(line[0] == "decl" for line in page.lines)
    if base not in NOT_ITEM_PAGES and decls != 1:
        raise FormatError(f"{name}: {decls} khối khai báo `item-decl`, cần đúng một")
    if base.startswith(("struct.", "enum.", "union.")) and not {1, 2} <= {len(line) for line in page.lines if line[0] != "decl"}:
        # mọi kiểu có ít nhất impl auto trait và impl blanket (`Any`, `From`...) nên luôn có header và phương thức
        raise FormatError(f"{name}: không thấy header hoặc phương thức `code-header`")
    items = sum(line[0] == "mục" for line in page.lines)
    if base in NOT_ITEM_PAGES and not items and (page.all_items or page.sections):  # module rỗng không có mục nào
        raise FormatError(f"{name}: không thấy danh sách mục")
    if base == "index.html" and page.tables != page.sections:
        raise FormatError(f"{name}: {page.sections} tiêu đề mục nhưng {page.tables} danh sách `item-table`")
    return [name] + [" | ".join((name,) + line) for line in page.lines]


def surface(root):
    """Các dòng (đã sắp, không trùng) của thư mục HTML `root`."""
    root = Path(root)
    out, pages = set(), 0
    for path in sorted(root.rglob("*.html")):
        rel = path.relative_to(root)
        if rel.parts[0] in SKIP_DIRS or rel.name in SKIP_FILES or rel.name.startswith("search"):
            continue
        html = path.read_text(encoding="utf-8")
        if redirect := _REDIRECT.search(html):
            if not (path.parent / redirect.group(1)).is_file():
                raise FormatError(f"{rel.as_posix()}: chuyển hướng tới trang không có: {redirect.group(1)}")
            continue
        pages += 1
        out |= set(page_lines(rel.as_posix(), html))
    if not pages:
        raise FormatError(f"không thấy trang HTML nào dưới {root}")
    return sorted(out)


def main(argv=None):
    ap = argparse.ArgumentParser(description="In API công khai kèm chữ ký từ HTML của rustdoc")
    ap.add_argument("doc_dir", help="thư mục của crate, vd. target/doc/macon_ui")
    args = ap.parse_args(argv)
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", newline="\n")
    try:
        lines = surface(args.doc_dir)
    except (FormatError, OSError) as e:
        print(f"không đọc được API từ {args.doc_dir}: {e}", file=sys.stderr)
        return 2
    print("API-SURFACE-BEGIN")
    print("\n".join(lines))
    print("API-SURFACE-END")
    print("API-SURFACE-SHA256=" + hashlib.sha256("\n".join(lines).encode("utf-8")).hexdigest())
    return 0


if __name__ == "__main__":
    sys.exit(main())
