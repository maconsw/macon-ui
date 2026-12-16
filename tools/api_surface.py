#!/usr/bin/env python3
"""So TÊN trong API công khai của macon-ui giữa hai bản `docs/CODEMAP.json` (chỉ stdlib, không cần cargo).

Ba loại dòng, chuẩn hoá thành tập (khác một dòng là lệch):
  - `item <module> <tên>`: mục `pub` trong module `pub mod` (`widgets::x` là module riêng) và ở gốc crate (`crate`: mục
    `pub` của `lib.rs`, gồm `pub mod` và `pub use`). Bỏ qua loại mục: kiểu chuyển chỗ và để lại `pub use` ở module cũ thì
    không lệch;
  - `method <kiểu> <tên>`: phương thức `pub` của khối `impl Kiểu`, gộp toàn crate (`impl` đổi tệp thì không lệch), khi
    `Kiểu` có đường dẫn công khai: nó là tên của một `item`, hoặc khối `impl` nằm trong module `pub mod`. Vế sau giữ kiểu do
    macro sinh (`icons::Icon`), thứ CODEMAP không thấy khai báo. Phương thức của kiểu nội bộ ở module riêng tư không tính;
  - `impl <kiểu> <trait>`: khối `impl Trait for Kiểu` mà `Kiểu` là tên của một `item`. Đường dẫn trong tên trait bị bỏ
    (`fmt::Debug` là `Debug`), tham số kiểu thì giữ.
Mục, khối và phương thức test-only không tính.

Giới hạn: kiểu được nhận theo TÊN, nên kiểu nội bộ trùng tên một `item` vẫn tính, còn phương thức của kiểu ở module riêng tư
mà chỉ được re-export bằng tên khác (`pub use a::X as Y`) thì không thấy. CODEMAP không có chữ ký, nên đổi kiểu trả về, tham số, trường, biến thể hay derive mà giữ tên thì KHÔNG lệch.
`tools/rustdoc_surface.py` so chữ ký; tệp này là phép kiểm rẻ chạy cục bộ trước. `macro_rules!` cũng không thấy.

Dùng:  python tools/api_surface.py CŨ.json MỚI.json
Cả hai tệp phải có khoá `crate_api`. Bản của commit cũ hơn khoá đó thì sinh lại từ cây của commit ấy:
`python tools/generate_codemap.py --root <cây cũ> --out <thư mục tạm>/CODEMAP.md`.
Thoát 0 nếu giống nhau, 1 nếu lệch (in dòng `-`/`+`), 2 nếu không đọc được đầu vào.
"""
import argparse
import json
import re
import sys
from pathlib import Path

_PATH_PREFIX = re.compile(r"(?:\b\w+\s*)?::\s*")


def _tested(entry):
    return entry["class"] == "test-only"


def surface(model):
    """Tập dòng của một mô hình CODEMAP (dict đọc từ `docs/CODEMAP.json`)."""
    places = [("crate", {"visibility": "pub", "api": model["crate_api"]})] + [(m["name"], m) for m in model["modules"]]
    if any(m["name"] == "widgets" and m["visibility"] == "pub" for m in model["modules"]):
        places += [(f"widgets::{w['name']}", w) for w in model["widgets"]]
    out, names = set(), set()
    for where, entry in places:
        if entry["visibility"] != "pub":
            continue
        for item in entry["api"]:
            if item["vis"] == "pub" and not _tested(item):
                names.add(item["name"])
                out.add(f"item {where} {item['name']}")
    for module in model["modules"]:  # `methods[]` của widget là một phần của module `widgets`
        for block in module["methods"]:
            if _tested(block):
                continue
            if block["impl"] == "trait":
                if block["type"] in names:
                    out.add(f"impl {block['type']} {_PATH_PREFIX.sub('', block['trait'])}")
                continue
            if block["type"] not in names and module["visibility"] != "pub":
                continue
            out |= {f"method {block['type']} {m['name']}" for m in block["methods"] if m["vis"] == "pub" and not _tested(m)}
    return out


def diff(old, new):
    """Dòng `- x` (mất) rồi `+ x` (thêm), mỗi phần theo thứ tự."""
    return [f"- {x}" for x in sorted(old - new)] + [f"+ {x}" for x in sorted(new - old)]


def main(argv=None):
    ap = argparse.ArgumentParser(description="So tên trong API công khai giữa hai docs/CODEMAP.json")
    ap.add_argument("old")
    ap.add_argument("new")
    args = ap.parse_args(argv)
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    sides = []
    for path in (args.old, args.new):
        try:
            sides.append(surface(json.loads(Path(path).read_text(encoding="utf-8"))))
        except (OSError, ValueError, KeyError, TypeError) as e:
            print(f"không đọc được CODEMAP {path}: {type(e).__name__}: {e}", file=sys.stderr)
            return 2
    lines = diff(*sides)
    if lines:
        print(f"API công khai (tên) lệch {len(lines)} dòng:")
        print("\n".join(lines))
        return 1
    print(f"API công khai (tên): giống nhau, {len(sides[0])} dòng")
    return 0


if __name__ == "__main__":
    sys.exit(main())
