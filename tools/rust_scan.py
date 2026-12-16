#!/usr/bin/env python3
# Chép từ macon-engine ee325befdd9838109b2936504527e333ba810fcb tools/rust_scan.py (nguyên văn, chỉ thêm các dòng chú thích này); đồng bộ thủ công: thay đổi ở một bên phải đưa sang bên kia.
# Ở macon-ui cả tools/generate_codemap.py (chế độ thường) lẫn tools/check_boundaries.py (kiểm vòng và tầng module, chế độ bảo thủ) dùng bộ quét này; "bộ quét cũ của check_boundaries.py" dưới đây nói về bản của engine.
"""Bộ quét văn bản Rust dùng chung cho `tools/check_boundaries.py` và `tools/generate_codemap.py` (chỉ stdlib).

Không phải parser Rust: quét văn bản đã che comment/chuỗi, theo luật tệp của rustc. Cung cấp:
  - `mask`: thay nội dung comment (`//`, `/* */` lồng nhau, doc comment), chuỗi (thường, byte, raw `r#"..."#`) và
    ký tự (`'{'`) bằng dấu cách; giữ độ dài và xuống dòng nên vị trí và số dòng không đổi. Lifetime `'a` giữ nguyên.
  - `cfg_test_spans` / `strip_cfg_test` / `file_is_cfg_test`: phạm vi của `cfg(test)` theo bảng "Phạm vi `cfg(test)`"
    dưới đây; `strip_cfg_test` xoá (thành khoảng trắng) các phạm vi đó.
  - `use_statements` / `paths_in`: câu `use` theo ngữ pháp Rust (`_UseParser`: nhóm `{}` lồng, `as x`/`as _`, `*`,
    `self`, `::` đầu, `r#tên` chuẩn hoá về `tên`, `$crate`, biến macro `$x`, comment/xuống dòng giữa token) và mọi
    đường dẫn: lá của cây `use` và `a::b` trong biểu thức. Token không nhận ra hay cấu trúc sai không làm dừng im
    lặng: câu bị đánh dấu lỗi (`ok = False`), lá đọc được vẫn giữ, phần còn lại đi đường bảo thủ (xem dưới).
  - `Crate`: cây module dựng từ khai báo `mod x;` bắt đầu ở `lib.rs`: `foo.rs` + thư mục `foo/` (không cần
    `foo/mod.rs`), `foo/mod.rs`, `mod x;` lồng trong `mod m { }`, `#[path = ".."]` (cả ra ngoài `src/`), và
    `mod m { }` nội tuyến ở gốc `lib.rs` (module cấp cao; `mod` lồng bên trong theo thư mục `m/`). Một tệp có thể được
    nạp nhiều lần: mỗi lần là một `Context` (module, test-only) và tệp con được duyệt theo từng ngữ cảnh. Tệp dưới
    `src/` không được khai báo thì quy về module theo thư mục (`declared = False`). Tệp có khai báo `mod` nằm trong một
    phạm vi `cfg(test)` (và mọi tệp con của nó), hay có `#![cfg(test)]` ở đầu tệp, là test-only trong ngữ cảnh đó.
  - `module_edges`: cạnh `a -> b` giữa module cấp cao khi mã (không phải test) của `a` nhắc tới `b` qua: `crate::b`
    (cả trong biểu thức, không cần `use`), nhóm `use crate::{b, c::d}`, `super::`/`super::super::`/`self::` quy về
    module tương ứng (kể cả trong `mod m { }`), bí danh (`use crate as r; r::b::f()`, `use crate::b as x; x::f()`),
    `pub use` re-export, tên re-export ở `lib.rs` (`crate::Error` -> module của `Error`), `$crate::b` viết sẵn trong
    `macro_rules!`, tệp nạp bằng `#[path]` (tính cho module khai báo nó), mã trong `mod b { }` nội tuyến ở `lib.rs`.
    Tệp nạp nhiều lần sinh cạnh cho từng ngữ cảnh production. `use crate::b::*` tính là cạnh tới `b`.
    `conservative=True` (cổng kiến trúc): hợp hai đường độc lập. (1) Parser chính xác ở trên, thêm module theo
    đường dẫn tệp và tên theo chữ sau `crate::`. (2) Đường bản cũ (`legacy_refs`): bộ quét `crate::x` + đầu mục nhóm
    `crate::{..}` của `check_boundaries.py` cũ nguyên văn, cộng biến thể cho khoảng trắng/comment và `r#x`; cộng mọi
    định danh là module trong câu `use` lỗi (`malformed_refs`). Nên đồ thị bảo thủ không bao giờ ít cạnh hơn bộ quét
    cũ; chỉ bớt phần chứng minh được không phải mã production (comment, chuỗi, phạm vi `cfg(test)`). Mô hình tham
    chiếu ngẫu nhiên kiểm điều này: `tools/test_use_model.py`.
  - `scan_file_items`: mục `pub` cấp tệp (kèm dòng, hiển thị) và khối `impl` cấp tệp (`impl Type` và
    `impl Trait for Type` tách riêng) với phương thức, mỗi mục có nhãn `production` | `test-only` | `experimental`.

Phạm vi `cfg(test)` (một thuộc tính chỉ áp cho ĐÚNG phạm vi chứa nó; mọi thứ ngoài các phạm vi dưới đây là
production; không chắc thì coi là production: có thể báo cạnh thừa, không bỏ sót cạnh):

  | Thuộc tính                                     | Phạm vi test-only                                           |
  |------------------------------------------------|-------------------------------------------------------------|
  | `#![cfg(test)]` trong nhóm thuộc tính đầu tệp  | cả tệp, mọi ngữ cảnh nạp tệp (`file_is_cfg_test`)           |
  | `#![cfg(test)]` trong nhóm thuộc tính đầu khối | thân khối đó (`mod x { }`, `fn`, `impl`), từ sau `{` tới `}` |
  | `#![cfg(test)]` ở chỗ khác (rustc báo lỗi)      | không có (production)                                       |
  | `#[cfg(test)]` trước mục, câu lệnh hay trường  | mục/câu/trường đó, cùng các thuộc tính đi kèm               |

  Mô hình tham chiếu ngẫu nhiên kiểm bảng này: `ScopeModel` trong `tools/test_rust_scan.py`.

  Điểm kết thúc của phạm vi `#[cfg(test)]` theo loại: `use`/`type`/`const`/`static`/`let`/`extern crate` tới `;` ở
  mức 0 của mọi ngoặc (biểu thức khởi tạo nhiều khối `{ }` vẫn thuộc mục); mục có khối (`fn`/`impl`/`mod`/`struct`/
  `enum`/`trait`/`union`/`macro_rules!`) tới `}` đưa về mức 0 hoặc `;`; câu/trường khác tới `,` hoặc `;` ở mức 0;
  câu `if` (cả `if let`, nhánh `match` `p => if ..`) gồm mọi `else`/`else if` theo sau (`}` trước `else` không
  kết thúc câu). Trong
  DANH SÁCH KIỂU (trường của `struct`/`union`, tham số `fn`, trường của biến thể `enum`) dấu `,` còn phải ở mức 0 của
  `< >` (`probe: Result<(), X>,`; `->` không đóng `<`); ở chỗ khác `<` là phép so sánh nên không đếm (`0 => a < b,`,
  `V = 1 << 2,`). Không bao giờ vượt ngoặc đóng của khối bao. Mã test-only bảo thủ còn giữ (báo cạnh thừa): chữ ký của
  mục có `#![cfg(test)]` trong thân (vd. kiểu trả về của `fn`). `cfg(not(test))`, `cfg(any(test, ..))` là production.

Giới hạn còn lại: đường dẫn do macro ghép (ngoài `$crate::x` viết sẵn) và mục do macro sinh không thấy; bí danh có
hiệu lực cả tệp (không theo phạm vi khối hay `mod { }`); `#[path]` gắn trên `mod m { }` nội tuyến không đổi thư mục
của tệp con bên trong; `cfg` khác `#[cfg(test)]` (vd. theo feature, `cfg_attr`) không được đánh giá; `impl` lồng trong
hàm hay `mod { }` không được `scan_file_items` liệt kê (`generate_codemap.py` gọi nó trên thân của `mod m { }` nội
tuyến cấp cao ở `lib.rs`, nên `impl` trực tiếp trong thân đó có); `#[test]` trong chuỗi/comment không được đếm (đã
che); mã không biên dịch được (ngoặc lệch, token lạ) chỉ được xử lý bảo thủ ở câu `use` (xem `malformed_refs`).
"""
import bisect
import os
import re
from pathlib import Path

CLASS_PRODUCTION = "production"
CLASS_TEST = "test-only"
CLASS_EXPERIMENTAL = "experimental"

# ---------------------------------------------------------------------------------------------------- che comment/chuỗi

_MASK_TOKEN = re.compile(r"//|/\*|\"|'")
_BLOCK_TOKEN = re.compile(r"/\*|\*/")
_STRING_BODY = re.compile(r'(?:[^"\\]|\\.)*"', re.S)


def _ident_char(c):
    return c.isalnum() or c == "_"


def _blank(s):
    return " " * len(s) if "\n" not in s else re.sub(r"[^\n]", " ", s)


def mask(text):
    """Văn bản cùng độ dài, comment/chuỗi/ký tự thành dấu cách (giữ `\\n`, giữ dấu nháy của chuỗi và ký tự)."""
    out, last, i, n = [], 0, 0, len(text)
    while True:
        m = _MASK_TOKEN.search(text, i)
        if not m:
            break
        s, tok = m.start(), m.group()
        if tok == "//":
            e = text.find("\n", s)
            e = n if e == -1 else e
            out += [text[last:s], _blank(text[s:e])]
            last = i = e
            continue
        if tok == "/*":
            depth, j = 1, s + 2
            while depth:
                b = _BLOCK_TOKEN.search(text, j)
                if not b:
                    j = n
                    break
                depth += 1 if b.group() == "/*" else -1
                j = b.end()
            out += [text[last:s], _blank(text[s:j])]
            last = i = j
            continue
        if tok == '"':
            hashes, k = 0, s - 1
            while k >= 0 and text[k] == "#":
                hashes, k = hashes + 1, k - 1
            raw = False
            if k >= 0 and text[k] == "r":
                p = k - 1
                if p >= 0 and text[p] in "bc":
                    p -= 1
                raw = p < 0 or not _ident_char(text[p])
            if raw:
                e = text.find('"' + "#" * hashes, s + 1)
            else:
                b = _STRING_BODY.match(text, s + 1)
                e = b.end() - 1 if b else -1
            e = n if e == -1 else e  # e: vị trí dấu nháy đóng
        else:  # "'": ký tự hay lifetime/nhãn
            if s + 1 < n and text[s + 1] == "\\":
                e = text.find("'", s + 3)
                e = n if e == -1 else e
            elif s + 2 < n and text[s + 2] == "'":
                e = s + 2
            else:
                i = s + 1
                continue
        out += [text[last:s + 1], _blank(text[s + 1:e])]
        last, i = e, e + 1
    out.append(text[last:])
    return "".join(out)


def read_source(path):
    """Nội dung tệp, xuống dòng chuẩn hoá về LF."""
    return Path(path).read_text(encoding="utf-8").replace("\r\n", "\n")


def doc_block(text):
    """Các dòng `//!` ở đầu tệp (bỏ tiền tố); dừng ở dòng mã đầu tiên hoặc dòng trống sau khối."""
    lines = []
    for line in text.split("\n"):
        s = line.strip()
        if not s or s.startswith("#!"):
            if lines and not s:
                break
            continue
        if s.startswith("//!"):
            lines.append(s[3:].strip())
        else:
            break
    return lines


_EXPERIMENTAL_DOC = re.compile(r"^Trạng thái\s*:\s*experimental\b", re.I)


def doc_says_experimental(lines):
    """Quy ước cờ experimental ở cấp tệp: một dòng `//! Trạng thái: experimental` trong khối `//!` đầu tệp."""
    return any(_EXPERIMENTAL_DOC.match(line.strip()) for line in lines)


# ------------------------------------------------------------------------------------------------------- #[cfg(test)]

_CFG_TEST = re.compile(r"#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
_INNER_CFG_TEST = re.compile(r"#\s*!\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]")
_ATTR_START = re.compile(r"\s*#\s*\[")
_INNER_ATTR_START = re.compile(r"\s*(#)\s*!\s*\[")
_QUALS = r"(?:(?:const|async|unsafe|safe|default|extern(?:\s*\"[^\"]*\")?)\s+)*"
_VIS = r"pub(?:\s*\([^)]*\))?"
_ITEM_HEAD = re.compile(
    r"\s*(?:" + _VIS + r"\s+)?" + _QUALS
    + r"(?:(?P<kind>fn|impl|struct|enum|union|mod|use|trait|type|const|static|let)\b|macro_rules\s*!"
    + r"|(?P<ext>extern\s+crate)\b)"
)
# Mục/câu luôn kết thúc bằng `;` (biểu thức khởi tạo có thể chứa khối `{ }`): `const N = if a { 1 } else { 2 };`.
_SEMI_KINDS = ("use", "type", "const", "static", "let")
_BRACKETS = re.compile(r"->|[()\[\]{};,<>]|(?<![\w$#])if\b")
_ELSE = re.compile(r"\s*else\b")


def _skip_attr(text, k):
    """`text[k] == '['`: vị trí ngay sau `]` khớp."""
    depth = 0
    for m in re.compile(r"[\[\]]").finditer(text, k):
        depth += 1 if m.group() == "[" else -1
        if depth == 0:
            return m.end()
    return len(text)


def _item_end(text, j, item, semi=False, angles=False):
    """Cuối mục/câu/trường bắt đầu tại `j`, theo loại:
      - `semi` (`use`/`type`/`const`/`static`/`let`): `;` ở mức 0 của mọi loại ngoặc (khối `{ }` trong biểu thức
        khởi tạo không kết thúc mục);
      - mục có khối (`fn`/`impl`/`mod`/`struct`/`enum`/`trait`/`union`/`macro_rules!`): `;` ở mức 0 hoặc `}` đưa về
        mức 0;
      - câu/trường khác (không phải mục): như mục có khối, thêm `,` ở mức 0; với `angles` (trường trong danh sách
        kiểu, xem `_in_type_list`) dấu `,` còn phải ở mức 0 của `< >` (chỉ đếm `<`/`>` ở mức 0 của ngoặc; `->` bỏ qua).
    Chuỗi `if`: khi đã gặp `if` ở mức 0 (câu `if`/`if let`, nhánh `match` `p => if ..`), `}` đưa về mức 0 mà ngay
    sau là `else` chưa kết thúc mục: lấy hết mọi `else`/`else if`. (`let .. else { }` là loại `semi`, tới `;`.)
    Gặp ngoặc đóng của khối bao (mức 0) thì dừng trước nó (không lấy), để không xoá mã ngoài mục."""
    depth = angle = 0
    chain = False
    for m in _BRACKETS.finditer(text, j):
        c = m.group()
        if c == "->":
            continue
        if c == "if":
            chain = chain or depth == 0
            continue
        if c in "<>":
            if angles and depth == 0:
                angle = angle + 1 if c == "<" else max(0, angle - 1)
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                return m.start()
            depth -= 1
            if depth == 0 and c == "}" and not semi and not (chain and _ELSE.match(text, m.end())):
                return m.end()
        elif depth == 0 and (c == ";" or (c == "," and not item and not semi and angle == 0)):
            return m.end()
    return len(text)


def _opener(text, pos):
    """Vị trí ngoặc mở `(`/`[`/`{` gần nhất chưa đóng bao `pos` (-1 nếu ở mức ngoài cùng)."""
    depth = 0
    for k in range(pos - 1, -1, -1):
        c = text[k]
        if c in ")]}":
            depth += 1
        elif c in "([{":
            if depth == 0:
                return k
            depth -= 1
    return -1


def _head(text, k):
    """Phần đầu đứng trước ngoặc mở tại `k`: từ sau `;`/`{`/`}` gần nhất tới `k`."""
    return text[max(text.rfind(c, 0, k) for c in ";{}") + 1:k]


_TYPE_LIST_HEAD = re.compile(r"\b(?:struct|union)\b")
_FN_HEAD = re.compile(r"\bfn\b")
_ENUM_HEAD = re.compile(r"\benum\b")


def _in_type_list(text, pos):
    """`pos` nằm trực tiếp trong một danh sách KIỂU: trường của `struct`/`union` (`{ }` hay `( )`), tham số của `fn`
    (`( )` ngay sau phần đầu `fn`), trường của biến thể `enum` (`V { }`/`V( )` trực tiếp trong khối `enum`). Ở đó `<`
    mở tham số kiểu. Thân `fn`, biểu thức, nhánh `match`, cấp biến thể `enum` không phải danh sách kiểu."""
    o = _opener(text, pos)
    if o < 0 or text[o] not in "({":
        return False
    head = _head(text, o)
    if _TYPE_LIST_HEAD.search(head) or (text[o] == "(" and _FN_HEAD.search(head)):
        return True
    g = _opener(text, o)
    return g >= 0 and text[g] == "{" and bool(_ENUM_HEAD.search(_head(text, g)))


def _inner_attrs(text, k):
    """Nhóm thuộc tính trong `#![..]` liên tiếp bắt đầu tại `k` (chỉ cách nhau bởi khoảng trắng): [(đầu, cuối)]."""
    out = []
    while True:
        a = _INNER_ATTR_START.match(text, k)
        if not a:
            return out
        k = _skip_attr(text, a.end() - 1)
        out.append((a.start(1), k))


def _outer_cfg_spans(masked):
    """Phạm vi của mỗi `#[cfg(test)]`: từ thuộc tính tới cuối mục/câu/trường đứng sau (xem `_item_end`)."""
    spans = []
    for m in _CFG_TEST.finditer(masked):
        j = m.end()
        while True:
            a = _ATTR_START.match(masked, j)
            if not a:
                break
            j = _skip_attr(masked, a.end() - 1)
        head = _ITEM_HEAD.match(masked, j)
        semi = bool(head) and (head.group("kind") in _SEMI_KINDS or bool(head.group("ext")))
        angles = not head and _in_type_list(masked, m.start())
        spans.append((m.start(), _item_end(masked, j, bool(head) and head.group("kind") != "let", semi, angles)))
    return spans


def _inner_cfg_spans(masked):
    """Phạm vi của mỗi `#![cfg(test)]` nằm trong nhóm thuộc tính đầu một khối `{`: thân khối (sau `{`, trước `}`).
    `#![cfg(test)]` ở mức ngoài cùng thuộc về tệp (`file_is_cfg_test`); ở chỗ khác thì không có phạm vi."""
    spans = []
    for m in _INNER_CFG_TEST.finditer(masked):
        o = _opener(masked, m.start())
        if o >= 0 and masked[o] == "{" and any(a == m.start() for a, _ in _inner_attrs(masked, o + 1)):
            spans.append((o + 1, _match_brace(masked, o)))
    return spans


def cfg_test_spans(masked):
    """Các khoảng `[đầu, cuối)` test-only của văn bản đã `mask`, theo bảng phạm vi ở đầu tệp (không gồm phạm vi cả tệp
    của `#![cfg(test)]` đầu tệp: xem `file_is_cfg_test`). Sắp theo vị trí, có thể lồng nhau."""
    return sorted(_outer_cfg_spans(masked) + _inner_cfg_spans(masked))


def in_spans(spans, pos):
    """`pos` nằm trong một khoảng `[đầu, cuối)` của `spans`."""
    return any(s <= pos < e for s, e in spans)


def _blank_spans(text, spans):
    out, last = [], 0
    for s, e in spans:
        s = max(s, last)
        if e > s:
            out += [text[last:s], _blank(text[s:e])]
            last = e
    out.append(text[last:])
    return "".join(out)


def strip_cfg_test(text):
    """`text` đã `mask`: mọi phạm vi `cfg_test_spans` thành khoảng trắng (giữ độ dài và xuống dòng)."""
    return _blank_spans(text, cfg_test_spans(text))


def file_is_cfg_test(masked):
    """Cả tệp là test-only: `#![cfg(test)]` nằm trong nhóm thuộc tính trong ở ĐẦU tệp (trước mọi mục). `#![cfg(test)]`
    trong khối `mod x { }` chỉ áp cho khối đó (`cfg_test_spans`)."""
    return any(_INNER_CFG_TEST.fullmatch(masked, a, b) for a, b in _inner_attrs(masked, 0))


# ------------------------------------------------------------------------------------------------------------ đường dẫn


class RPath:
    """Một đường dẫn: `segments` (vd. `["crate", "b", "X"]`), `alias` (`as`), `pos` (vị trí đoạn đầu), `in_use`,
    `vis` (hiển thị của câu `use`, rỗng nếu không có)."""

    __slots__ = ("segments", "alias", "pos", "in_use", "vis")

    def __init__(self, segments, alias, pos, in_use, vis=""):
        self.segments, self.alias, self.pos, self.in_use, self.vis = segments, alias, pos, in_use, vis

    def __repr__(self):
        return f"RPath({'::'.join(self.segments)}{' as ' + self.alias if self.alias else ''} @{self.pos})"


# Từ vựng của đường dẫn (Rust reference, "Identifiers"/"Paths"): định danh bắt đầu bằng chữ (cả Unicode) hoặc `_`;
# định danh thô `r#tên` là CÙNG tên với `tên` (chuẩn hoá bằng `_unraw` trước khi phân giải); `$crate` và biến macro
# `$x` (trong `macro_rules!`) đứng ở vị trí đoạn đường dẫn. Comment/chuỗi đã thành khoảng trắng (`mask`).
_ID = r"(?:r#)?[^\W\d]\w*"
_USE = re.compile(r"(?<![\w$#])(?:(" + _VIS + r")\s+)?use\b(?!\s*<)")
# Token của thân `use`: `id` (định danh, `r#x`, `$crate`, `$x`), `p` (dấu câu của cây `use`), `x` (mọi ký tự khác:
# không nhận ra, câu bị đánh dấu lỗi, KHÔNG dừng im lặng).
_USE_TOKEN = re.compile(
    r"\s*(?:(?P<id>\$crate\b|\$[^\W\d]\w*|r#[^\W\d]\w*|[^\W\d]\w*)|(?P<p>::|[{},*;])|(?P<x>\S))"
)
_EXPR_PATH = re.compile(r"(?<![\w$#])(?<!::)(\$crate\b|" + _ID + r")((?:\s*::\s*" + _ID + r")+)")
_IDENT = re.compile(_ID)


def _unraw(name):
    """`r#tên` -> `tên` (định danh thô là cùng một tên)."""
    return name[2:] if name.startswith("r#") else name


def _norm_vis(v):
    if not v:
        return ""
    v = re.sub(r"\s+", " ", v)
    return re.sub(r"\s*([()])\s*", r"\1", v).rstrip()


def _use_tokens(text, start):
    """Token của thân `use` từ `start` tới `;` đầu tiên (gồm nó) hoặc cuối văn bản: [(chữ, vị trí, loại)], vị trí sau
    token cuối. Định danh đã chuẩn hoá (`r#x` -> `x`)."""
    toks, j = [], start
    while True:
        m = _USE_TOKEN.match(text, j)
        if not m:
            return toks, j
        kind = m.lastgroup
        tok = m.group(kind)
        toks.append((_unraw(tok) if kind == "id" else tok, m.start(kind), kind))
        j = m.end()
        if tok == ";":
            return toks, j


class _UseParser:
    """Phân tích đệ quy cây `use` theo ngữ pháp Rust:

        UseTree := (SimplePath? `::`)? (`*` | `{` (UseTree (`,` UseTree)* `,`?)? `}`) | SimplePath (`as` (IDENT | `_`))?
        SimplePath := `::`? đoạn (`::` đoạn)*

    `leaves`: [(segments, alias, pos)]. `ok = False` khi gặp token không nhận ra hoặc cấu trúc sai (thiếu `}`/`;`, dư
    token, `as` không có tên...): khi đó vẫn lấy hết lá đọc được (bỏ qua token lỗi rồi đọc tiếp, không dừng) và
    người gọi dùng đường bảo thủ (`malformed_refs`)."""

    def __init__(self, toks):
        self.toks, self.k, self.ok, self.leaves = toks, 0, True, []

    def _peek(self):
        return self.toks[self.k] if self.k < len(self.toks) else (None, None, None)

    def tree(self, prefix):
        segs, pos = [], None
        if self._peek()[0] == "::":  # `::` đầu
            self.k += 1
        while True:
            tok, p, kind = self._peek()
            if tok == "{":
                self.k += 1
                self.list(prefix + segs)
                return
            if tok == "*":
                self.leaves.append((prefix + segs + ["*"], None, p if pos is None else pos))
                self.k += 1
                return
            if kind != "id":
                self.ok = False
                break
            segs.append(tok)
            pos = p if pos is None else pos
            self.k += 1
            if self._peek()[0] == "::":
                self.k += 1
                continue
            break
        if not segs:
            return
        alias = None
        if self._peek()[0] == "as":
            self.k += 1
            tok, _, kind = self._peek()
            if kind == "id":
                alias = tok
                self.k += 1
            else:
                self.ok = False
        self.leaves.append((prefix + segs, alias, pos))

    def list(self, prefix):
        """Sau `{`: các cây con cách nhau bởi `,` tới `}`."""
        while True:
            tok = self._peek()[0]
            if tok == "}":
                self.k += 1
                return
            if tok is None or tok == ";":
                self.ok = False  # thiếu `}`
                return
            start = self.k
            self.tree(prefix)
            if self.k == start:  # token không bắt đầu được cây con: bỏ qua nó, đọc tiếp
                self.ok = False
                self.k += 1
                continue
            tok = self._peek()[0]
            if tok == ",":
                self.k += 1
            elif tok != "}":
                self.ok = False

    def parse(self):
        self.tree([])
        while self._peek()[0] not in (None, ";"):  # dư token sau cây: đọc tiếp như cây khác
            self.ok = False
            start = self.k
            self.tree([])
            if self.k == start:
                self.k += 1
        if self._peek()[0] is None:
            self.ok = False  # không có `;`
        return self


class UseStmt:
    """Một câu `use`: `start` (đầu `pub`/`use`), `end` (sau `;`), `leaves`, `ok`, `vis`, `idents` [(tên, vị trí)]
    mọi định danh trong thân (đã chuẩn hoá)."""

    __slots__ = ("start", "end", "leaves", "ok", "vis", "idents")

    def __init__(self, start, end, leaves, ok, vis, idents):
        self.start, self.end, self.leaves, self.ok, self.vis, self.idents = start, end, leaves, ok, vis, idents


def _parse_use(text, start):
    """Câu `use` có thân bắt đầu tại `start`: ([(segments, alias, pos)], vị trí sau `;`, ok)."""
    toks, end = _use_tokens(text, start)
    p = _UseParser(toks).parse()
    return p.leaves, end, p.ok


def use_statements(code):
    """Mọi câu `use` trong `code` (đã `mask`), theo vị trí (`UseStmt`)."""
    out = []
    for m in _USE.finditer(code):
        toks, end = _use_tokens(code, m.end())
        p = _UseParser(toks).parse()
        idents = [(t, pos) for t, pos, kind in toks if kind == "id"]
        out.append(UseStmt(m.start(), end, p.leaves, p.ok, _norm_vis(m.group(1)), idents))
    return out


def paths_in(code, stmts=None):
    """Mọi đường dẫn trong `code` (đã `mask`), theo vị trí: lá của `use` và `a::b` ngoài `use` (bỏ `Self::`). Câu
    `use` lỗi (`ok = False`) không che phần biểu thức: đường dẫn trong nó vẫn được quét như biểu thức."""
    stmts = use_statements(code) if stmts is None else stmts
    out, spans = [], []
    for st in stmts:
        out += [RPath(segs, alias, pos, True, st.vis) for segs, alias, pos in st.leaves]
        if st.ok:
            spans.append((st.start, st.end))
    starts = [s for s, _ in spans]
    for m in _EXPR_PATH.finditer(code):
        k = bisect.bisect_right(starts, m.start()) - 1
        if k >= 0 and m.start() < spans[k][1]:
            continue
        if m.group(1) == "Self":
            continue
        out.append(RPath([_unraw(m.group(1))] + [_unraw(s) for s in _IDENT.findall(m.group(2))], None, m.start(), False))
    out.sort(key=lambda p: p.pos)
    return out


# Đường bảo thủ của cổng kiến trúc (fail-safe theo cấu trúc, không theo ca): bộ quét cũ của `check_boundaries.py`
# (origin/main trước R0-CODEMAP-HARDEN) NGUYÊN VĂN, chạy trên mã đã che comment/chuỗi và bỏ phạm vi `cfg(test)`, cộng
# biến thể chấp nhận khoảng trắng/comment giữa `crate`, `::`, `{` và tên thô `r#x`. Hợp với kết quả parser chính xác
# nên đồ thị bảo thủ luôn ⊇ đồ thị bộ quét cũ, trừ phần chứng minh được là không phải mã production.
_LEGACY_REF = re.compile(r"\bcrate::(\w+)")
_LEGACY_GROUP = re.compile(r"\bcrate::\{")
_CRATE_REF = re.compile(r"\bcrate\s*::\s*(?:r#)?(\w+)")
_CRATE_GROUP = re.compile(r"\bcrate\s*::\s*\{")


def _group_heads(text, start):
    """Bản cũ, nguyên văn (trừ chuẩn hoá `r#`): phần tử đầu của từng mục trong nhóm `{a::x, b::{y, z}}` mở tại `start`
    (ngay sau `{`). Mục bắt đầu bằng `r#x` cho cả `r` (như bản cũ) và `x`."""
    heads, depth, token, j = [], 1, "", start
    while j < len(text) and depth:
        c = text[j]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
        if depth == 1 and c in ",}" or depth == 0:
            m = re.match(r"\s*(\w+)(?:#(\w+))?", token)
            if m:
                heads += [h for h in m.groups() if h]
            token = ""
        elif depth == 1:
            token += c
        j += 1
    return heads


def legacy_refs(code):
    """[(tên, vị trí)] theo chữ, như bộ quét cũ: `crate::x` (cả `$crate::x`, `crate :: x`, `crate::r#x`) và đầu mục
    của nhóm `crate::{..}` ở mức nhóm (vị trí = đầu `crate`, như bản cũ). Tên có thể không phải module."""
    out = set()
    for rx in (_LEGACY_REF, _CRATE_REF):
        out |= {(m.group(1), m.start()) for m in rx.finditer(code)}
    for rx in (_LEGACY_GROUP, _CRATE_GROUP):
        out |= {(h, m.start()) for m in rx.finditer(code) for h in _group_heads(code, m.end())}
    return sorted((n, p) for n, p in out if n not in ("self", "super", "crate"))


def malformed_refs(stmts):
    """[(tên, vị trí)] mọi định danh trong câu `use` lỗi (`ok = False`): người gọi giữ tên là module (hay tên re-export
    ở `lib.rs`), vì không chắc nhánh nào của câu được đọc đúng."""
    return [(n, p) for st in stmts if not st.ok for n, p in st.idents]


class _Lines:
    def __init__(self, text):
        self.nl = [m.start() for m in re.finditer("\n", text)]

    def line(self, pos):
        return bisect.bisect_left(self.nl, pos) + 1


class _Depth:
    """Mức lồng `{}` tại một vị trí (văn bản đã `mask`)."""

    def __init__(self, text):
        self.opens = [m.start() for m in re.finditer(r"\{", text)]
        self.closes = [m.start() for m in re.finditer(r"\}", text)]

    def at(self, pos):
        return bisect.bisect_left(self.opens, pos) - bisect.bisect_left(self.closes, pos)


def _match_brace(text, k):
    """`text[k] == '{'`: vị trí `}` khớp (hoặc cuối văn bản)."""
    depth = 0
    for m in re.compile(r"[{}]").finditer(text, k):
        depth += 1 if m.group() == "{" else -1
        if depth == 0:
            return m.start()
    return len(text)


def attrs_before(text, pos):
    """Khoảng `(đầu, cuối)` của các thuộc tính ngoài `#[...]` đứng ngay trước `pos`, theo thứ tự trong mã."""
    attrs, j = [], pos
    while True:
        k = j - 1
        while k >= 0 and text[k].isspace():
            k -= 1
        if k < 0 or text[k] != "]":
            break
        depth, b = 0, k
        while b >= 0:
            c = text[b]
            if c == "]":
                depth += 1
            elif c == "[":
                depth -= 1
                if depth == 0:
                    break
            b -= 1
        h = b - 1
        while h >= 0 and text[h].isspace():
            h -= 1
        if b < 0 or h < 0 or text[h] != "#":
            break
        attrs.append((h, k + 1))
        j = h
    attrs.reverse()
    return attrs


_A_CFG_TEST = re.compile(r"^#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]$")
_A_DOC_HIDDEN = re.compile(r"^#\s*\[\s*doc\s*\(\s*hidden\s*\)\s*\]$")
_A_PATH = re.compile(r'^#\s*\[\s*path\s*=\s*"([^"]*)"\s*\]$')


def _attr_texts(text, masked, pos):
    """Thuộc tính trước `pos`: vị trí lấy từ bản `masked`, nội dung từ bản gốc (giữ chuỗi trong `#[path = ".."]`)."""
    return [text[a:b] for a, b in attrs_before(masked, pos)]


def classify(attrs, test_only=False, experimental=False):
    if test_only or any(_A_CFG_TEST.match(a) for a in attrs):
        return CLASS_TEST
    if experimental or any(_A_DOC_HIDDEN.match(a) for a in attrs):
        return CLASS_EXPERIMENTAL
    return CLASS_PRODUCTION


_MOD_DECL = re.compile(r"(?<![\w$#])(?:(" + _VIS + r")\s+)?mod\s+([A-Za-z_]\w*)\s*([;{])")


def _use_brace_free(masked):
    """`masked` với `{`/`}` nằm trong câu `use` (có `;`) thành dấu cách: ngoặc của cây `use` không bao giờ mở hay đóng
    khối, nên câu `use` hỏng thiếu `}` không kéo `mod m { }` bao nó tới cuối tệp."""
    out, last = [], 0
    for m in _USE.finditer(masked):
        toks, end = _use_tokens(masked, m.end())
        if m.start() < last or not toks or toks[-1][0] != ";":
            continue
        out += [masked[last:m.start()], re.sub(r"[{}]", " ", masked[m.start():end])]
        last = end
    out.append(masked[last:])
    return "".join(out)


def _inline_mods(masked):
    """`mod m { .. }` nội tuyến: [(vị trí `{`, vị trí `}`, tên, vị trí đầu khai báo)]."""
    spans = []
    text = _use_brace_free(masked)
    for m in _MOD_DECL.finditer(text):
        if m.group(3) == "{":
            spans.append((m.end() - 1, _match_brace(text, m.end() - 1), m.group(2), m.start()))
    return spans


# ---------------------------------------------------------------------------------------------------------- cây module


def _path_stems(rel):
    """Đường dẫn module suy từ vị trí tệp dưới `src/` (`a/b.rs` -> `[a, b]`, `a/mod.rs` -> `[a]`)."""
    stems = [p[:-3] if p.endswith(".rs") else p for p in rel.split("/")]
    if stems and stems[-1] == "mod":
        stems = stems[:-1]
    return stems


class Context:
    """Một lần tệp được nạp vào cây module: `modpath`, `test_only`, `experimental`, `mod_rs` (tệp con của nó nằm
    trong thư mục của tệp, như `mod.rs`), `via`: `decl` (khai báo `mod`), `fallback` (tệp không được khai báo, quy
    theo thư mục) hoặc `path` (ngữ cảnh bảo thủ theo đường dẫn, xem `file_contexts`)."""

    __slots__ = ("modpath", "test_only", "experimental", "mod_rs", "via")

    def __init__(self, modpath, test_only=False, experimental=False, mod_rs=False, via="decl"):
        self.modpath, self.test_only, self.experimental = list(modpath), test_only, experimental
        self.mod_rs, self.via = mod_rs, via

    @property
    def module(self):
        return self.modpath[0] if self.modpath else None

    def key(self):
        return (tuple(self.modpath), self.test_only, self.experimental, self.mod_rs, self.via)

    def __repr__(self):
        return f"Context({'::'.join(self.modpath)}{' test' if self.test_only else ''} {self.via})"


class SourceFile:
    """Một tệp `.rs` của crate: `rel` (tương đối `src/`, dùng `/`, có thể bắt đầu bằng `../`), `contexts` (mọi lần
    tệp được nạp: cùng một tệp có thể được nạp nhiều lần, vd. một lần dưới `#[cfg(test)]` bằng `#[path]` và một lần
    trong production). Các thuộc tính tóm tắt lấy từ ngữ cảnh chính (production, không experimental, khai báo
    trước): `modpath`, `module` (module cấp cao), `experimental`, `mod_rs`; `test_only` chỉ đúng khi MỌI ngữ cảnh
    là test-only; `declared`: có khai báo `mod` dẫn tới."""

    def __init__(self, path, rel, text):
        self.path, self.rel, self.text = path, rel, text
        self.contexts = []
        self.modpath, self.module = [], None
        self.test_only = self.experimental = self.declared = self.mod_rs = False
        self._masked = self._code = self._spans = None

    @staticmethod
    def _primary(contexts):
        return sorted(contexts, key=lambda c: (c.test_only, c.experimental))[0]

    def _settle(self):
        if not self.contexts:
            return
        p = self._primary(self.contexts)
        self.modpath, self.module, self.mod_rs = list(p.modpath), p.module, p.mod_rs
        self.test_only, self.experimental = p.test_only, p.experimental
        self.declared = any(c.via == "decl" for c in self.contexts)

    def class_in(self, module):
        """Nhãn của tệp trong module cấp cao `module` theo các ngữ cảnh nạp thuộc module đó (production nếu có một
        ngữ cảnh production): một tệp nạp ở hai module có thể là production ở module này, test-only ở module kia."""
        ctxs = [c for c in self.contexts if c.module == module] or self.contexts
        if not ctxs:
            return CLASS_PRODUCTION
        p = self._primary(ctxs)
        return CLASS_TEST if p.test_only else CLASS_EXPERIMENTAL if p.experimental else CLASS_PRODUCTION

    @property
    def name(self):
        return self.path.name

    @property
    def masked(self):
        if self._masked is None:
            self._masked = mask(self.text)
        return self._masked

    @property
    def test_spans(self):
        """`cfg_test_spans` của bản đã che."""
        if self._spans is None:
            self._spans = cfg_test_spans(self.masked)
        return self._spans

    def in_test(self, pos):
        """Vị trí `pos` nằm trong một phạm vi `cfg(test)` của tệp (không tính `#![cfg(test)]` cả tệp)."""
        return in_spans(self.test_spans, pos)

    @property
    def code(self):
        """Bản đã che comment/chuỗi và bỏ mọi phạm vi `cfg(test)` (`cfg_test_spans`)."""
        if self._code is None:
            self._code = _blank_spans(self.masked, self.test_spans)
        return self._code


class TopModule:
    """Module cấp cao: `root` (Path tệp gốc), `root_file`, `files` (mọi tệp có một ngữ cảnh nạp thuộc module, theo
    `rel`; tệp nạp ở nhiều module, vd. hai `#[path = "x.rs"] mod a;`/`mod b;`, có mặt ở từng module),
    `visibility` (`pub` | `private` | `undeclared`), `inline` (None, hoặc `(vị trí "{", vị trí "}")` trong `lib.rs`
    với `mod m { .. }` nội tuyến: khi đó `root_file` là `lib.rs` và `text`/`masked` chỉ giữ thân khối)."""

    def __init__(self, name, root_file, visibility, inline=None, test_only=None, experimental=None):
        self.name, self.root_file, self.visibility, self.inline = name, root_file, visibility, inline
        self.root = root_file.path
        self.files = []
        self._test_only, self._experimental = test_only, experimental

    def _region(self, text):
        if self.inline is None:
            return text
        b, c = self.inline
        return _blank(text[:b + 1]) + text[b + 1:c] + _blank(text[c:])

    @property
    def text(self):
        """Văn bản gốc của module (thân khối nếu nội tuyến; phần ngoài thành khoảng trắng, giữ số dòng)."""
        return self._region(self.root_file.text)

    @property
    def masked(self):
        return self._region(self.root_file.masked)

    @property
    def test_only(self):
        return self.root_file.test_only if self._test_only is None else self._test_only

    @property
    def experimental(self):
        return self.root_file.experimental if self._experimental is None else self._experimental


class Crate:
    """Cây module của crate có thư mục nguồn `src` (chứa `lib.rs`; thiếu thì mọi tệp quy theo thư mục)."""

    def __init__(self, src):
        self.src = Path(src)
        self._src_norm = os.path.normpath(str(self.src))
        self.files = {}
        self.modules = {}
        self.lib = None
        lib = self.src / "lib.rs"
        if lib.is_file():
            self.lib = self._load(lib)
            root = Context([], mod_rs=True)
            self.lib.contexts.append(root)
            self._walk(self.lib, root, (self.lib.rel,))
        for f in self.files.values():
            f._settle()
        undeclared = []
        for p in self.src.rglob("*.rs"):
            rel = self._rel(p)
            if rel not in self.files:
                undeclared.append(self._load(p, rel))
        self._fallback(undeclared)
        for rel in sorted(self.files):
            f = self.files[rel]
            for name in sorted({c.module for c in f.contexts if c.module in self.modules}):
                self.modules[name].files.append(f)
        self.lib_reexports, self.lib_pub_reexports = self._lib_reexports()

    def _rel(self, path):
        return os.path.relpath(os.path.normpath(str(path)), self._src_norm).replace(os.sep, "/")

    def _load(self, path, rel=None):
        rel = rel or self._rel(path)
        f = SourceFile(Path(path), rel, read_source(path))
        self.files[rel] = f
        return f

    def file(self, rel):
        return self.files[rel]

    def module_of(self, rel):
        return self.files[rel].module

    def _walk(self, f, ctx, stack):
        """Khai báo `mod` trong tệp `f` nạp theo ngữ cảnh `ctx` (`stack`: các tệp đang nạp, chặn vòng `#[path]`).
        Cùng một tệp có thể được nạp nhiều lần (mỗi lần một `Context`); tệp con được duyệt lại theo từng ngữ cảnh."""
        masked = f.masked
        spans = _inline_mods(masked)
        depth = _Depth(masked)
        for m in _MOD_DECL.finditer(masked):
            name, pos = m.group(2), m.start()
            chain = [s for s in spans if s[0] < pos < s[1]]
            names = [s[2] for s in chain]
            attrs = _attr_texts(f.text, masked, pos)
            outer = [a for s in chain for a in _attr_texts(f.text, masked, s[3])]
            # module cấp cao: khai báo ở gốc `lib.rs`, không nằm trong khối nào (kể cả thân hàm)
            top = f is self.lib and not ctx.modpath and not names and depth.at(pos) == 0
            vis = "pub" if _norm_vis(m.group(1)) == "pub" else "private"
            if m.group(3) == "{":
                if top and name not in self.modules:
                    span = (m.end() - 1, _match_brace(masked, m.end() - 1))
                    self.modules[name] = TopModule(  # thân khối test-only: `#[cfg(test)]` trước hay `#![cfg(test)]` đầu khối
                        name, f, vis, inline=span, test_only=f.in_test(span[0] + 1),
                        experimental=any(_A_DOC_HIDDEN.match(a) for a in attrs),
                    )
                continue
            path_attr = next((pm.group(1) for pm in map(_A_PATH.match, attrs) if pm), None)
            children = f.path.parent if ctx.mod_rs else f.path.parent / f.path.stem
            if path_attr is not None:
                cands = [(f.path.parent if not names else children.joinpath(*names)) / path_attr]
            else:
                d = children.joinpath(*names)
                cands = [d / f"{name}.rs", d / name / "mod.rs"]
            target = next((c for c in cands if c.is_file()), None)
            if target is None:
                continue
            rel = self._rel(target)
            if rel in stack:
                continue  # tệp tự nạp lại chính nó (rustc báo lỗi `circular modules`)
            target = Path(os.path.normpath(str(target)))  # `#[path = "../x.rs"]`: báo `src/x.rs`, không `src/a/../x.rs`
            child = self.files.get(rel) or self._load(target, rel)
            cctx = Context(
                ctx.modpath + names + [name],
                # khai báo nằm trong phạm vi `cfg(test)` của tệp (của chính nó, của `mod m { }` bao nó, ...) hoặc tệp con
                # có `#![cfg(test)]` ở đầu tệp
                test_only=ctx.test_only or f.in_test(pos) or file_is_cfg_test(child.masked),
                experimental=(
                    ctx.experimental or any(_A_DOC_HIDDEN.match(a) for a in attrs + outer)
                    or doc_says_experimental(doc_block(child.text))
                ),
                mod_rs=path_attr is not None or target.name == "mod.rs",
            )
            if any(c.key() == cctx.key() for c in child.contexts):
                continue
            child.contexts.append(cctx)
            if top and name not in self.modules:
                self.modules[name] = TopModule(name, child, vis, test_only=cctx.test_only, experimental=cctx.experimental)
            self._walk(child, cctx, stack + (rel,))

    def _fallback(self, files):
        """Tệp không được khai báo: module theo thư mục (`x.rs`, `x/mod.rs` là gốc; thư mục không có gốc thì không
        thuộc module nào)."""
        files = sorted(files, key=lambda f: f.rel)
        for f in files:
            parts = f.rel.split("/")
            stems = _path_stems(f.rel)
            f.contexts.append(Context(
                stems, test_only=file_is_cfg_test(f.masked), experimental=doc_says_experimental(doc_block(f.text)),
                mod_rs=parts[-1] == "mod.rs", via="fallback",
            ))
            f._settle()
            top = stems[0] if stems else None
            is_root = (len(parts) == 1 and top not in ("lib", "main")) or (len(parts) == 2 and parts[1] == "mod.rs")
            if is_root and top not in self.modules and not (len(parts) == 2 and (self.src / f"{top}.rs").is_file()):
                self.modules[top] = TopModule(top, f, "undeclared")
        for f in files:
            top = f.modpath[0] if f.modpath else None
            f.module = top if top in self.modules else None

    def _lib_reexports(self):
        """Tên đưa vào gốc crate bằng `use` ở `lib.rs` -> module nguồn: (mọi `use`, chỉ `use` có `pub`)."""
        every, public = {}, {}
        if not self.lib:
            return every, public
        code = self.lib.code
        spans = _inline_mods(code)
        for p in paths_in(code):
            if not p.in_use or any(s[0] < p.pos < s[1] for s in spans):  # `use` trong `mod m { }`: không ở gốc crate
                continue
            segs = p.segments[1:] if p.segments[0] in ("crate", "self") else p.segments
            if segs and segs[-1] == "self":
                segs = segs[:-1]
            # `use a::X;` hoặc bí danh của chính module (`use a as b;`, `use a::{self as b}`)
            if not segs or segs[0] not in self.modules or segs[-1] == "*" or (len(segs) < 2 and not p.alias):
                continue
            name = p.alias or segs[-1]
            every[name] = segs[0]
            if p.vis.startswith("pub"):
                public[name] = segs[0]
        return every, public


# ------------------------------------------------------------------------------------------------------- đồ thị module


def _resolve(segs, scope, bindings):
    """Đường dẫn tuyệt đối trong crate (không có `crate`) của `segs` viết ở module `scope`, hoặc None nếu là đường
    dẫn ngoài crate/không quy được."""
    s0 = segs[0]
    if s0 in ("crate", "$crate"):
        out = list(segs[1:])
    elif s0 in ("self", "super"):
        base, i = list(scope), 0
        while i < len(segs) and segs[i] in ("self", "super"):
            if segs[i] == "super":
                if not base:
                    return None
                base.pop()
            i += 1
        out = base + list(segs[i:])
    elif s0 in bindings:
        out = bindings[s0] + list(segs[1:])
    else:
        return None
    if out and out[-1] == "self":
        out = out[:-1]
    return out


def _targets(segs, abs_path, crate, conservative):
    """Module cấp cao mà đường dẫn nhắc tới. Bảo thủ: thêm tên ngay sau `crate::`/`$crate::` theo chữ (như bộ quét
    cũ) và đầu đường dẫn tuyệt đối không quy được về module nào (module do macro sinh, tên ở gốc crate...)."""
    out = set()
    if abs_path:
        head = abs_path[0]
        t = head if head in crate.modules else crate.lib_reexports.get(head)
        if t:
            out.add(t)
        elif conservative and head not in ("*", "self", "super"):
            out.add(head)
    if conservative and segs[0] in ("crate", "$crate") and len(segs) > 1 and segs[1] not in ("*", "self", "super"):
        out.add(segs[1])
    return out


def file_contexts(crate, f, conservative=False):
    """Ngữ cảnh nạp của tệp `f`. Bảo thủ (cổng kiến trúc): thêm ngữ cảnh `path` theo vị trí tệp dưới `src/` (module
    cấp cao = phần đầu đường dẫn, như bộ quét cũ) khi nó khác mọi ngữ cảnh khai báo, vd. `src/runtime/x.rs` chỉ được
    nạp bằng `#[path]` từ module khác. Ngữ cảnh `path` là test-only khi mọi ngữ cảnh khai báo là test-only."""
    ctxs = list(f.contexts)
    if conservative and f is not crate.lib and not f.rel.startswith("../"):
        stems = _path_stems(f.rel)
        if stems and stems[0] not in {c.module for c in ctxs}:
            ctxs.append(Context(stems, f.test_only, f.experimental, f.rel.endswith("/mod.rs"), via="path"))
    return ctxs


def _source_ok(crate, f, module, conservative):
    """Module nguồn có được tính không: module đã biết; bảo thủ thì mọi module của tệp ngoài `lib.rs`."""
    return module is not None and (module in crate.modules or (conservative and f is not crate.lib))


def modules_at(crate, f, code, conservative=False, include_tests=False):
    """Hàm `pos -> {module cấp cao}` cho văn bản `code` (bản đã che) của tệp `f`: theo mọi ngữ cảnh nạp tệp (bỏ
    ngữ cảnh test-only nếu không `include_tests`) và các `mod m { }` nội tuyến bao vị trí (ở `lib.rs` thì module
    là khối nội tuyến cấp cao)."""
    ctxs = [c for c in file_contexts(crate, f, conservative) if include_tests or not c.test_only]
    spans = _inline_mods(code)

    def at(pos):
        names = [s[2] for s in spans if s[0] < pos < s[1]]
        out = set()
        for c in ctxs:
            scope = c.modpath + names
            if scope and _source_ok(crate, f, scope[0], conservative):
                out.add(scope[0])
        return out

    return at


def module_edges(crate, include_tests=False, conservative=False):
    """{(a, b): [(tệp, dòng)]} các cạnh giữa module cấp cao khác nhau (xem đầu tệp). Mặc định bỏ ngữ cảnh test-only
    và phần `#[cfg(test)]`; `include_tests=True` thì tính cả. Tệp nạp nhiều lần sinh cạnh cho TỪNG ngữ cảnh (cạnh
    production nếu có ít nhất một ngữ cảnh production). Mã trong `mod m { }` nội tuyến ở `lib.rs` thuộc module `m`.

    `conservative=True` (dùng cho `tools/check_boundaries.py`): không bao giờ ít cạnh hơn bộ quét cũ: thêm ngữ cảnh
    theo đường dẫn (`file_contexts`), tên theo chữ sau `crate::` và đầu đường dẫn không quy được (`_targets`); khi đó
    đích (và nguồn, với tệp không thuộc module đã biết) có thể không phải module đã khai báo."""
    edges = {}
    for rel in sorted(crate.files):
        f = crate.files[rel]
        ctxs = [c for c in file_contexts(crate, f, conservative) if include_tests or not c.test_only]
        if not ctxs:
            continue
        code = f.masked if include_tests else f.code
        spans = _inline_mods(code)
        lines = _Lines(code)
        stmts = use_statements(code)
        paths = paths_in(code, stmts)
        literal = []  # bảo thủ: (đích theo chữ, vị trí) từ đường bản cũ và câu `use` lỗi
        if conservative:
            literal = legacy_refs(code)
            for name, pos in malformed_refs(stmts):
                t = name if name in crate.modules else crate.lib_reexports.get(name)
                if t:
                    literal.append((t, pos))
        for ctx in ctxs:

            def scope(pos, ctx=ctx):
                return ctx.modpath + [s[2] for s in spans if s[0] < pos < s[1]]

            bindings = {}
            for _ in range(2):  # bí danh có thể dựa trên bí danh khai báo sau trong tệp
                for p in paths:
                    if not p.in_use or p.segments[-1] == "*":
                        continue
                    abs_path = _resolve(p.segments, scope(p.pos), bindings)
                    if abs_path is None or not (p.alias or len(abs_path) <= 1):
                        continue
                    name = p.alias or (p.segments[-2] if p.segments[-1] == "self" and len(p.segments) > 1 else p.segments[-1])
                    if name not in ("crate", "self", "super", "_"):
                        bindings[name] = abs_path
            for p in paths:
                sc = scope(p.pos)
                source = sc[0] if sc else None
                if not _source_ok(crate, f, source, conservative):
                    continue
                for target in _targets(p.segments, _resolve(p.segments, sc, bindings), crate, conservative):
                    if target != source:
                        edges.setdefault((source, target), set()).add((f.path.as_posix(), lines.line(p.pos)))
            for target, pos in literal:
                sc = scope(pos)
                source = sc[0] if sc else None
                if _source_ok(crate, f, source, conservative) and target != source:
                    edges.setdefault((source, target), set()).add((f.path.as_posix(), lines.line(pos)))
    return {k: sorted(v) for k, v in sorted(edges.items())}


# ------------------------------------------------------------------------------------------------- mục pub và impl


class Item:
    __slots__ = ("kind", "name", "line", "vis", "cls")

    def __init__(self, kind, name, line, vis, cls):
        self.kind, self.name, self.line, self.vis, self.cls = kind, name, line, vis, cls

    def __repr__(self):
        return f"Item({self.vis} {self.kind} {self.name} L{self.line} {self.cls})"


class Method(Item):
    __slots__ = ()

    def __init__(self, name, line, vis, cls):
        super().__init__("fn", name, line, vis, cls)


class Impl:
    """Khối `impl` cấp tệp: `trait` (None nếu `impl Type`), `self_type` (tên cuối, bỏ tham số kiểu), `line`, `cls`,
    `methods` (mọi `fn` trực tiếp trong thân, kể cả không `pub`: `vis` rỗng)."""

    __slots__ = ("trait", "self_type", "line", "cls", "methods")

    def __init__(self, trait, self_type, line, cls, methods):
        self.trait, self.self_type, self.line, self.cls, self.methods = trait, self_type, line, cls, methods


_DECL = re.compile(
    r"(?<![\w$#])(?:(?P<vis>" + _VIS + r")\s+)?" + _QUALS
    + r"(?P<kind>fn|struct|enum|union|trait|type|const|static|mod|use)\b(?:\s+(?:mut\s+)?(?P<name>[A-Za-z_]\w*))?"
)
_FN = re.compile(r"(?<![\w$#])(?:(?P<vis>" + _VIS + r")\s+)?" + _QUALS + r"fn\s+(?P<name>[A-Za-z_]\w*)")
_IMPL = re.compile(r"(?<![\w$#])(?:unsafe\s+)?impl\b")


def _skip_angles(h, i):
    """`h[i] == '<'`: vị trí sau `>` khớp (bỏ qua `->`)."""
    depth = 0
    while i < len(h):
        if h.startswith("->", i):
            i += 2
            continue
        if h[i] == "<":
            depth += 1
        elif h[i] == ">":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return len(h)


def _type_name(t):
    t = re.sub(r"^(?:&\s*(?:'\w+\s*)?(?:mut\s+)?|dyn\s+)+", "", t.strip())
    base = t.split("<", 1)[0].strip()
    return base.split("::")[-1] if re.fullmatch(r"[\w:]+", base) else t


def impl_header(header):
    """(trait hoặc None, tên kiểu) từ phần giữa `impl` và `{`."""
    h = " ".join(header.split())
    if h.startswith("<"):
        h = h[_skip_angles(h, 0):].strip()
    h = re.split(r"\bwhere\b", h, maxsplit=1)[0].strip()
    depth, i = 0, 0
    while i < len(h):
        if h.startswith("->", i):
            i += 2
            continue
        c = h[i]
        if c == "<":
            depth += 1
        elif c == ">":
            depth -= 1
        elif (
            depth == 0 and h.startswith("for", i) and (i == 0 or not _ident_char(h[i - 1]))
            and (i + 3 >= len(h) or not _ident_char(h[i + 3])) and not h[i + 3:].lstrip().startswith("<")
        ):
            return h[:i].strip(), _type_name(h[i + 3:])
        i += 1
    return None, _type_name(h)


def scan_file_items(text, file_test_only=False, file_experimental=False, masked=None):
    """(mục, impl) cấp tệp của `text`. Mục: chỉ mục có `pub`/`pub(..)` (kể cả lá `pub use`), theo vị trí."""
    text = text.replace("\r\n", "\n")
    masked = mask(text) if masked is None else masked
    depth, lines = _Depth(masked), _Lines(masked)
    spans = cfg_test_spans(masked)  # `#![cfg(test)]` đầu thân `impl` làm mọi phương thức test-only
    items = []
    for m in _DECL.finditer(masked):
        if not m.group("vis") or depth.at(m.start()) != 0:
            continue
        vis = _norm_vis(m.group("vis"))
        cls = classify(_attr_texts(text, masked, m.start()), file_test_only or in_spans(spans, m.start()), file_experimental)
        if m.group("kind") == "use":
            leaves, _, _ = _parse_use(masked, m.end("kind"))
            for segs, alias, pos in leaves:
                if segs[-1] == "*":
                    name = "::".join(segs)
                elif segs[-1] == "self" and len(segs) > 1:
                    name = alias or segs[-2]
                else:
                    name = alias or segs[-1]
                items.append(Item("use", name, lines.line(pos), vis, cls))
        elif m.group("name"):
            items.append(Item(m.group("kind"), m.group("name"), lines.line(m.start()), vis, cls))
    impls = []
    for m in _IMPL.finditer(masked):
        if depth.at(m.start()) != 0:
            continue
        k = m.start() - 1
        while k >= 0 and masked[k].isspace():
            k -= 1
        if k >= 0 and masked[k] not in "};]{":
            continue  # `impl Trait` trong kiểu (`-> impl X`, `x: impl X`)
        brace = masked.find("{", m.end())
        semi = masked.find(";", m.end())
        if brace == -1 or (semi != -1 and semi < brace):
            continue
        trait, self_type = impl_header(masked[m.end():brace])
        close = _match_brace(masked, brace)
        cls = classify(_attr_texts(text, masked, m.start()), file_test_only or in_spans(spans, m.start()), file_experimental)
        methods = []
        for fm in _FN.finditer(masked, brace + 1, close):
            if depth.at(fm.start()) != 1:
                continue
            mtest = cls == CLASS_TEST or in_spans(spans, fm.start())
            mcls = classify(_attr_texts(text, masked, fm.start()), mtest, cls == CLASS_EXPERIMENTAL)
            methods.append(Method(fm.group("name"), lines.line(fm.start()), _norm_vis(fm.group("vis")), mcls))
        impls.append(Impl(trait, self_type, lines.line(m.start()), cls, methods))
    return items, impls
