#!/usr/bin/env python3
# Chép từ macon-engine ee325befdd9838109b2936504527e333ba810fcb tools/generate_codemap.py rồi điều chỉnh cho macon-ui
# (crate `macon-ui`, không nhập `check_boundaries.py`; thêm mục `pub` ở gốc crate, số test theo tệp, mục widget, seam, ví
# dụ, `tests/<d>/main.rs`, số liệu và giới hạn ở đầu bản đồ); đồng bộ thủ công: thay đổi ở một bên phải đưa sang bên kia (phần chung: mô hình
# module, schema, `--check`, `write_pair`).
"""Sinh `docs/CODEMAP.md` và `docs/CODEMAP.json` (bản đồ module của macon-ui) từ mã nguồn; `--check` xác nhận cả hai
tệp TRÊN ĐĨA khớp mã (dùng checkout sạch khi cần xác nhận hai tệp trong commit).

Hai tệp sinh cùng lúc từ CÙNG một mô hình dữ liệu (`build_model`): JSON là mô hình đó (khoá sắp xếp, LF), Markdown là
bản đọc cho người. Nguồn: CHỈ cây module của `crates/macon-ui/src` (theo `mod x;` từ `lib.rs`, kể cả tệp nạp bằng
`#[path]`), `crates/macon-ui/tests/*.rs` (và `tests/<d>/main.rs`) và `crates/macon-ui/examples/`. Không đọc `target/`,
artefact build, mã của engine hay dependency ngoài. Không bịa mô tả: "trách nhiệm" là đoạn đầu của `//!` ở tệp gốc của
module; thiếu thì ghi "(chưa có tài liệu module)".

Bộ quét văn bản Rust nằm ở `tools/rust_scan.py` (chép nguyên văn từ macon-engine). Với mỗi module cấp cao:
  - tệp: `foo.rs` + mọi tệp dưới thư mục `foo/` (có hay không có `foo/mod.rs`), hoặc `foo/mod.rs` + thư mục, hoặc
    `mod foo { }` nội tuyến ở `lib.rs` (tệp gốc là `lib.rs`, API/phương thức/test chỉ lấy từ thân khối); mỗi
    tệp có nhãn `production` | `test-only` (khai báo trong phạm vi `cfg(test)`, kể cả tệp con, hoặc `#![cfg(test)]`
    ở đầu tệp; phạm vi theo bảng ở đầu `tools/rust_scan.py`) | `experimental` (`#[doc(hidden)]` trên khai báo, hoặc
    `//! Trạng thái: experimental` ở đầu tệp) và số `#[test]` của tệp; tệp nạp ở nhiều module có mặt ở từng module,
    nhãn theo ngữ cảnh nạp;
  - API: mục `pub` cấp tệp gốc (module nội bộ: mọi `pub(..)`) kèm tệp:dòng và nhãn; lá `pub use` tính là mục;
  - phương thức: khối `impl Type` (chỉ phương thức hiển thị như trên) và `impl Trait for Type` (mọi `fn`) cấp tệp,
    tách riêng, kèm tệp:dòng, trong các tệp không test-only của module;
  - phụ thuộc / được dùng bởi: `rust_scan.module_edges` chế độ thường (không tính mã test). `tools/check_boundaries.py`
    kiểm vòng và tầng trên cùng bộ quét ở chế độ bảo thủ (không bao giờ ít cạnh hơn);
  - test: số `#[test]` trong mọi tệp của module, và test tích hợp ghép theo TÊN (`x.rs`, `x_*.rs`, lấy module có tên
    dài nhất khớp) hoặc theo IMPORT (`macon_ui::x`, hoặc tên re-export ở lib.rs).
Riêng macon-ui:
  - widget: module con trực tiếp của `widgets` (`widgets::x`, theo ngữ cảnh nạp), cùng các trường như module (tệp, API
    cấp tệp gốc của widget, phương thức, test); test tích hợp ghép theo tên widget (`x.rs`, `x_*.rs`) hoặc theo
    import `macon_ui::widgets::x`;
  - seam: mọi `trait` khai báo `pub`/`pub(..)` cấp tệp trong crate, kèm `fn` trực tiếp trong thân trait và các khối
    `impl Trait for Type` cấp tệp (mọi tệp, kể cả test-only, có nhãn) ghép theo tên cuối của đường dẫn trait;
  - ví dụ: `examples/*.rs` và `examples/<d>/main.rs`, mô tả là đoạn đầu `//!`, cùng module/widget được nhắc qua
    `macon_ui::..`.

Nhãn `planned` KHÔNG được dùng: mã chưa có quy ước TODO/ADR liên kết rõ để suy ra.

Giới hạn: xem `LIMITS` (in ở đầu `docs/CODEMAP.md`) và `tools/rust_scan.py`.

Đầu ra tất định: sắp xếp ổn định, LF, không dấu thời gian, không đường dẫn máy (đường dẫn tương đối thư mục crate).

Dùng:  python tools/generate_codemap.py [--root .] [--out docs/CODEMAP.md]       # ghi .md và .json cùng tên
       python tools/generate_codemap.py --check                                  # so cả hai tệp trên đĩa với bản sinh lại
Thoát 0 nếu ghi xong / khớp, 1 nếu --check lệch, 2 nếu không chạy được (thiếu src, thiếu tệp khi --check, `--out`
trùng đường dẫn JSON, vd. `--out map.json`: kiểm trước khi đọc hay ghi; đích là thư mục hay không ghi được, xem
`write_pair`). Ghi cặp là nguyên tử theo TỪNG tệp (tệp tạm + `os.replace`), KHÔNG nguyên tử giữa hai tệp: lỗi ghi
được khôi phục cố gắng hết sức; tiến trình bị dừng giữa hai lần thay có thể để cặp lệch, khi đó chạy lại
`python tools/generate_codemap.py`, và `--check` phát hiện cặp lệch. Không có khoá bao cả cặp: hai lượt ghi đồng thời
vào cùng đích có thể để cặp lệch (Markdown của lượt này, JSON của lượt kia); chạy một lượt tại một thời điểm.
"""
import argparse
import difflib
import json
import os
import re
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_scan as rs  # noqa: E402

CRATE = "macon-ui"
CRATE_IDENT = "macon_ui"
CRATE_DIR = Path("crates") / CRATE
WIDGETS_MODULE = "widgets"
DEFAULT_OUT = Path("docs") / "CODEMAP.md"
SCHEMA_VERSION = 1
NO_DOC = "(chưa có tài liệu module)"
KIND_ORDER = ("struct", "enum", "union", "trait", "type", "fn", "const", "static", "mod", "use")
CLASSES = (rs.CLASS_PRODUCTION, rs.CLASS_TEST, rs.CLASS_EXPERIMENTAL)
VISIBILITY = ("pub", "private", "undeclared")
VIS_LABEL = {"pub": "`pub mod`", "private": "`mod` (nội bộ)", "undeclared": "không khai báo ở lib.rs"}
WIDGET_VIS_LABEL = {"pub": "`pub mod`", "private": "`mod` (nội bộ)", "undeclared": "không khai báo ở `widgets`"}
MAX_DIFF_LINES = 60
MAX_NAMED_LINES = 30

_TEST_ATTR = re.compile(r"^[ \t]*#\[test\]", re.M)
_TRAIT = re.compile(r"(?<![\w$#])(?:" + rs._VIS + r"\s+)?(?:unsafe\s+)?(?:auto\s+)?trait\s+([A-Za-z_]\w*)")

doc_block = rs.doc_block


def _read(path):
    return rs.read_source(path)


def first_paragraph(lines):
    para = []
    for line in lines:
        if not line:
            if para:
                break
            continue
        para.append(line)
    return " ".join(para)


def _crate_rel(path, crate_dir):
    return os.path.relpath(os.path.normpath(str(path)), os.path.normpath(str(crate_dir))).replace(os.sep, "/")


def _shown(vis, module_vis):
    """Mục/phương thức hiển thị ở API của module: module `pub mod` chỉ `pub`; module nội bộ mọi `pub(..)`."""
    return vis == "pub" if module_vis == "pub" else vis.startswith("pub")


def _crate_tails(masked):
    """Phần sau `macon_ui::` của mọi đường dẫn vào crate trong một tệp ngoài crate (kể cả nhóm `use`, bí danh
    `use macon_ui as m`)."""
    paths = rs.paths_in(masked)
    roots = {CRATE_IDENT}
    roots |= {p.alias for p in paths if p.in_use and p.segments == [CRATE_IDENT] and p.alias}
    return [p.segments[1:] for p in paths if p.segments[0] in roots and len(p.segments) > 1]


def _heads(tails, modules, reexports, widgets):
    """(module, widget) được nhắc qua `macon_ui::x` / `macon_ui::widgets::w` (tên re-export ở lib.rs quy về module)."""
    mods, wids = set(), set()
    for t in tails:
        head = t[0]
        if head in modules:
            mods.add(head)
        elif head in reexports:
            mods.add(reexports[head])
        if head == WIDGETS_MODULE and len(t) > 1 and t[1] in widgets:
            wids.add(t[1])
    return mods, wids


def _by_name(stem, names):
    """Tên dài nhất khớp tệp theo tên (`x` hoặc `x_*`), hoặc None."""
    return next((m for m in sorted(names, key=lambda x: (-len(x), x)) if stem == m or stem.startswith(m + "_")), None)


def _targets(base, prefix):
    """Đích của Cargo dưới `base`: `x.rs` và `d/main.rs` (cùng mọi `*.rs` dưới `d/`): [(rel, tên, [tệp])]."""
    out = []
    if not base.is_dir():
        return out
    for t in base.glob("*.rs"):
        out.append((f"{prefix}/{t.name}", t.stem, [t]))
    for d in base.iterdir():
        if d.is_dir() and (d / "main.rs").is_file():
            rest = sorted((p for p in d.rglob("*.rs") if p.name != "main.rs" or p.parent != d), key=lambda p: p.as_posix())
            out.append((f"{prefix}/{d.name}/main.rs", d.name, [d / "main.rs"] + rest))
    return sorted(out)


def _impls(text, masked, test_only, experimental, rel, module_vis):
    """Khối `impl` cấp tệp của một tệp (hoặc thân `mod m { }` nội tuyến) theo schema `methods[]`."""
    out = []
    for im in rs.scan_file_items(text, test_only, experimental, masked=masked)[1]:
        methods = im.methods if im.trait else [m for m in im.methods if _shown(m.vis, module_vis)]
        if not methods and not im.trait:
            continue
        out.append({
            "impl": "trait" if im.trait else "inherent", "type": im.self_type, "trait": im.trait,
            "path": rel, "line": im.line, "class": im.cls,
            "methods": [{"name": m.name, "line": m.line, "class": m.cls, "vis": m.vis} for m in methods],
        })
    return out


def _class_of(ctxs):
    p = rs.SourceFile._primary(ctxs)
    return rs.CLASS_TEST if p.test_only else rs.CLASS_EXPERIMENTAL if p.experimental else rs.CLASS_PRODUCTION


def _file_entry(f, cls, crate_dir):
    return {
        "path": _crate_rel(f.path, crate_dir), "class": cls, "doc": first_paragraph(doc_block(f.text)),
        "declared": f.declared, "tests": len(_TEST_ATTR.findall(f.masked)),
    }


def _api(text, masked, test_only, experimental, rel, vis):
    items, _ = rs.scan_file_items(text, test_only, experimental, masked=masked)
    api = [
        {"kind": it.kind, "name": it.name, "path": rel, "line": it.line, "class": it.cls, "vis": it.vis}
        for it in items if _shown(it.vis, vis)
    ]
    api.sort(key=lambda a: (KIND_ORDER.index(a["kind"]), a["name"], a["line"]))
    return api


def _sort_impls(impls):
    impls.sort(key=lambda m: (m["impl"] != "inherent", m["path"], m["line"]))
    return impls


def _widget_files(crate):
    """{widget: {rel: [ngữ cảnh]}}: tệp có ngữ cảnh nạp dưới `widgets::<widget>`."""
    out = {}
    for rel in sorted(crate.files):
        for c in crate.files[rel].contexts:
            if len(c.modpath) >= 2 and c.modpath[0] == WIDGETS_MODULE:
                out.setdefault(c.modpath[1], {}).setdefault(rel, []).append(c)
    return out


def _widget_root(crate, by_rel):
    """Tệp gốc của một widget, hoặc None: tệp có ngữ cảnh `widgets::<widget>`, ưu tiên tệp được KHAI BÁO (`mod x;`,
    kể cả `#[path]`) theo thứ tự nạp trong cây khai báo (thứ tự khai báo); chỉ khi không có tệp khai báo mới lấy tệp
    mồ côi quy theo thư mục, theo đường dẫn (`x.rs` trước `x/mod.rs`, như module cấp cao ở `rust_scan.Crate`)."""
    order = {rel: i for i, rel in enumerate(crate.files)}  # thứ tự `_load`: `_walk` theo khai báo, rồi tệp mồ côi
    roots = []
    for rel, ctxs in by_rel.items():
        here = [c for c in ctxs if len(c.modpath) == 2]
        if here:
            decl = any(c.via == "decl" for c in here)
            roots.append(((0, order[rel], "") if decl else (1, 0, rel), rel))
    return crate.files[min(roots)[1]] if roots else None


def _widgets(crate, crate_dir):
    """Mục `widgets[]`: module con trực tiếp của `widgets` (có tệp gốc); `tests.integration` điền sau."""
    top = crate.modules.get(WIDGETS_MODULE)
    if top is None:
        return []
    items, _ = rs.scan_file_items(top.text, top.test_only, top.experimental, masked=top.masked)
    mod_vis = {it.name: it.vis for it in items if it.kind == "mod"}
    out = []
    for name, by_rel in sorted(_widget_files(crate).items()):
        root = _widget_root(crate, by_rel)
        if root is None:
            continue  # chỉ có tệp con, không có tệp gốc (không xảy ra với cây hợp lệ)
        root_ctxs = [c for c in by_rel[root.rel] if len(c.modpath) == 2]
        declared = any(c.via == "decl" for c in root_ctxs)
        vis = "pub" if mod_vis.get(name) == "pub" else "private" if declared else "undeclared"
        api_vis = "pub" if vis == "pub" and top.visibility == "pub" else "private"
        files, unit, impls = [], 0, []
        for rel in sorted(by_rel):
            f = crate.files[rel]
            cls = _class_of(by_rel[rel])
            files.append(_file_entry(f, cls, crate_dir))
            unit += files[-1]["tests"]
            if cls != rs.CLASS_TEST:
                impls += _impls(f.text, f.masked, False, cls == rs.CLASS_EXPERIMENTAL, _crate_rel(f.path, crate_dir), api_vis)
        root_cls = _class_of(root_ctxs)
        root_rel = _crate_rel(root.path, crate_dir)
        out.append({
            "name": name,
            "visibility": vis,
            "doc": first_paragraph(doc_block(root.text)),
            "root": root_rel,
            "files": files,
            "api": _api(root.text, root.masked, root_cls == rs.CLASS_TEST, root_cls == rs.CLASS_EXPERIMENTAL, root_rel, api_vis),
            "methods": _sort_impls(impls),
            "tests": {"unit": unit, "integration": []},
        })
    return out


def _trait_methods(masked, start, lines, depth):
    """`fn` trực tiếp trong thân trait khai báo tại `start` (không có thân `{` thì rỗng)."""
    brace, semi = masked.find("{", start), masked.find(";", start)
    if brace == -1 or (semi != -1 and semi < brace):
        return []
    close = rs._match_brace(masked, brace)
    base = depth.at(brace) + 1
    return [
        {"name": m.group("name"), "line": lines.line(m.start())}
        for m in rs._FN.finditer(masked, brace + 1, close) if depth.at(m.start()) == base
    ]


def _trait_name(trait):
    """Tên cuối của đường dẫn trait, bỏ tham số kiểu và dấu `?`/`!`: `crate::app::UiHost<'a>` -> `UiHost`."""
    t = trait.lstrip("?! ").split("<", 1)[0].strip()
    return t.split("::")[-1].strip()


def _seams(crate, crate_dir):
    """Mục `seams[]`: trait `pub`/`pub(..)` cấp tệp và các `impl Trait for Type` cấp tệp ghép theo tên."""
    traits, impls = [], {}
    for rel in sorted(crate.files):
        f = crate.files[rel]
        if not f.contexts:
            continue
        cls = f.class_in(f.module) if f.module else _class_of(f.contexts)
        items, blocks = rs.scan_file_items(f.text, cls == rs.CLASS_TEST, cls == rs.CLASS_EXPERIMENTAL, masked=f.masked)
        path = _crate_rel(f.path, crate_dir)
        for im in blocks:
            if im.trait:
                impls.setdefault(_trait_name(im.trait), []).append({"type": im.self_type, "path": path, "line": im.line, "class": im.cls})
        decl = [it for it in items if it.kind == "trait"]
        if not decl:
            continue
        lines, depth = rs._Lines(f.masked), rs._Depth(f.masked)
        starts = {lines.line(m.start()): m for m in _TRAIT.finditer(f.masked) if depth.at(m.start()) == 0}
        for it in decl:
            m = starts.get(it.line)
            traits.append({
                "name": it.name, "module": f.module or "", "path": path, "line": it.line, "class": it.cls, "vis": it.vis,
                "methods": _trait_methods(f.masked, m.end(), lines, depth) if m else [],
            })
    for t in traits:
        t["implementors"] = sorted(impls.get(t["name"], []), key=lambda i: (i["path"], i["line"]))
    return sorted(traits, key=lambda t: (t["name"], t["path"], t["line"]))


def build_model(root):
    """Mô hình dữ liệu (dict, đúng schema `docs/CODEMAP.json`) từ cây tại `root` (thư mục chứa `crates/`)."""
    crate_dir = Path(root) / CRATE_DIR
    src = crate_dir / "src"
    if not (src / "lib.rs").is_file():
        raise FileNotFoundError(f"không thấy {CRATE_DIR.as_posix()}/src/lib.rs dưới {root}")
    crate = rs.Crate(src)
    deps = {name: set() for name in crate.modules}
    used = {name: set() for name in crate.modules}
    for a, b in rs.module_edges(crate):
        deps[a].add(b)
        used[b].add(a)
    reexported = {name: set() for name in crate.modules}
    for leaf, name in crate.lib_pub_reexports.items():
        reexported[name].add(leaf)
    widgets = _widgets(crate, crate_dir)
    widget_names = {wd["name"] for wd in widgets}

    # test tích hợp: `tests/*.rs` và `tests/<d>/main.rs` (không vào thư mục khác như tests/golden)
    integration = {name: [] for name in crate.modules}
    widget_integration = {}
    unmatched = []
    for rel, stem, paths in _targets(crate_dir / "tests", "tests"):
        masked = [rs.mask(_read(p)) for p in paths]
        n = sum(len(_TEST_ATTR.findall(m)) for m in masked)
        mods, wids = _heads([t for m in masked for t in _crate_tails(m)], crate.modules, crate.lib_pub_reexports, widget_names)
        by_name = _by_name(stem, crate.modules)
        w_name = _by_name(stem, widget_names)
        if by_name:
            integration[by_name].append({"file": rel, "tests": n, "match": "name"})
        for name in sorted(mods - {by_name}):
            integration[name].append({"file": rel, "tests": n, "match": "import"})
        if w_name:
            widget_integration.setdefault(w_name, []).append({"file": rel, "tests": n, "match": "name"})
        for name in sorted(wids - {w_name}):
            widget_integration.setdefault(name, []).append({"file": rel, "tests": n, "match": "import"})
        if not (by_name or mods or w_name or wids):
            unmatched.append({"file": rel, "tests": n})

    examples = []
    for rel, _, paths in _targets(crate_dir / "examples", "examples"):
        tails = [t for p in paths for t in _crate_tails(rs.mask(_read(p)))]
        mods, wids = _heads(tails, crate.modules, crate.lib_pub_reexports, widget_names)
        examples.append({"file": rel, "doc": first_paragraph(doc_block(_read(paths[0]))), "modules": sorted(mods), "widgets": sorted(wids)})

    modules, missing = [], []
    for name in sorted(crate.modules):
        mod = crate.modules[name]
        files, unit, impls = [], 0, []
        if mod.inline is not None:  # `mod m { .. }` trong lib.rs: tệp gốc là lib.rs, chỉ tính thân khối
            cls = rs.CLASS_TEST if mod.test_only else rs.CLASS_EXPERIMENTAL if mod.experimental else rs.CLASS_PRODUCTION
            n = len(_TEST_ATTR.findall(mod.masked))
            files.append({"path": _crate_rel(mod.root, crate_dir), "class": cls, "doc": first_paragraph(doc_block(mod.text)), "declared": True, "tests": n})
            unit += n
            if not mod.test_only:
                impls += _impls(mod.text, mod.masked, mod.test_only, mod.experimental, _crate_rel(mod.root, crate_dir), mod.visibility)
        for f in mod.files:  # tệp nạp ở nhiều module có mặt ở từng module, nhãn theo ngữ cảnh nạp của module đó
            cls = f.class_in(name)
            entry = _file_entry(f, cls, crate_dir)
            files.append(entry)
            unit += entry["tests"]
            if entry["path"].startswith("src/") and f.name != "tests.rs" and not doc_block(f.text):
                missing.append(entry["path"])
            if cls == rs.CLASS_TEST:
                continue
            impls += _impls(f.text, f.masked, False, cls == rs.CLASS_EXPERIMENTAL, entry["path"], mod.visibility)
        root_rel = _crate_rel(mod.root, crate_dir)
        modules.append({
            "name": name,
            "visibility": mod.visibility,
            "doc": first_paragraph(doc_block(mod.text)),
            "root": root_rel,
            "files": files,
            "api": _api(mod.text, mod.masked, mod.test_only, mod.experimental, root_rel, mod.visibility),
            "methods": _sort_impls(impls),
            "reexported_at_crate_root": sorted(reexported[name]),
            "depends_on": sorted(deps[name]),
            "used_by": sorted(used[name]),
            "tests": {"unit": unit, "integration": sorted(integration[name], key=lambda t: (t["match"] != "name", t["file"]))},
        })
    for wd in widgets:
        wd["tests"]["integration"] = sorted(widget_integration.get(wd["name"], []), key=lambda t: (t["match"] != "name", t["file"]))
    return {
        "schema_version": SCHEMA_VERSION,
        "crate": CRATE,
        "doc": first_paragraph(doc_block(crate.lib.text)) if crate.lib else "",
        "crate_api": _api(crate.lib.text, crate.lib.masked, False, False, _crate_rel(crate.lib.path, crate_dir), "pub"),
        "modules": modules,
        "widgets": widgets,
        "seams": _seams(crate, crate_dir),
        "examples": examples,
        "missing_docs": sorted(set(missing)),
        "unmatched_integration_tests": unmatched,
        # tổng theo TỆP: mỗi tệp dưới `src/` một lần (gồm `lib.rs` với test ở gốc và trong `mod m { }` nội tuyến, tệp
        # mồ côi); không cộng `files[].tests` vì module nội tuyến chung tệp `lib.rs` và tệp nạp ở nhiều module
        "src_tests": sum(len(_TEST_ATTR.findall(f.masked)) for rel, f in crate.files.items() if not rel.startswith("../")),
    }


# ------------------------------------------------------------------------------------------------------------- schema

_STR, _INT, _LIST, _DICT, _BOOL = str, int, list, dict, bool
_SCHEMA = {
    "root": {
        "schema_version": _INT, "crate": _STR, "doc": _STR, "crate_api": _LIST, "modules": _LIST, "widgets": _LIST, "seams": _LIST,
        "examples": _LIST, "missing_docs": _LIST, "unmatched_integration_tests": _LIST, "src_tests": _INT,
    },
    "module": {
        "name": _STR, "visibility": _STR, "doc": _STR, "root": _STR, "files": _LIST, "api": _LIST, "methods": _LIST,
        "reexported_at_crate_root": _LIST, "depends_on": _LIST, "used_by": _LIST, "tests": _DICT,
    },
    "widget": {"name": _STR, "visibility": _STR, "doc": _STR, "root": _STR, "files": _LIST, "api": _LIST, "methods": _LIST, "tests": _DICT},
    "file": {"path": _STR, "class": _STR, "doc": _STR, "declared": _BOOL, "tests": _INT},
    "api": {"kind": _STR, "name": _STR, "path": _STR, "line": _INT, "class": _STR, "vis": _STR},
    "impl": {"impl": _STR, "type": _STR, "trait": (_STR, type(None)), "path": _STR, "line": _INT, "class": _STR, "methods": _LIST},
    "method": {"name": _STR, "line": _INT, "class": _STR, "vis": _STR},
    "tests": {"unit": _INT, "integration": _LIST},
    "integration": {"file": _STR, "tests": _INT, "match": _STR},
    "unmatched": {"file": _STR, "tests": _INT},
    "seam": {"name": _STR, "module": _STR, "path": _STR, "line": _INT, "class": _STR, "vis": _STR, "methods": _LIST, "implementors": _LIST},
    "seam_method": {"name": _STR, "line": _INT},
    "implementor": {"type": _STR, "path": _STR, "line": _INT, "class": _STR},
    "example": {"file": _STR, "doc": _STR, "modules": _LIST, "widgets": _LIST},
}
_ENUMS = {
    ("module", "visibility"): VISIBILITY, ("widget", "visibility"): VISIBILITY, ("impl", "impl"): ("inherent", "trait"),
    ("integration", "match"): ("name", "import"),
}


def _check_obj(obj, kind, where, errors):
    if not isinstance(obj, dict):
        errors.append(f"{where}: phải là object")
        return False
    spec = _SCHEMA[kind]
    for key in sorted(set(spec) - set(obj)):
        errors.append(f"{where}: thiếu khoá `{key}`")
    for key in sorted(set(obj) - set(spec)):
        errors.append(f"{where}: khoá lạ `{key}`")
    for key, typ in spec.items():
        if key not in obj:
            continue
        v = obj[key]
        types = typ if isinstance(typ, tuple) else (typ,)
        if not isinstance(v, types) or (isinstance(v, bool) and bool not in types):
            errors.append(f"{where}.{key}: sai kiểu ({type(v).__name__})")
        elif key == "class" and v not in CLASSES:
            errors.append(f"{where}.class: giá trị lạ `{v}`")
        elif (kind, key) in _ENUMS and v not in _ENUMS[(kind, key)]:
            errors.append(f"{where}.{key}: giá trị lạ `{v}`")
    return True


def _items(obj, key):
    """`obj[key]` nếu là danh sách, ngược lại rỗng: chỉ duyệt trường đã đúng kiểu (sai kiểu đã ghi lỗi ở `_check_obj`)."""
    v = obj.get(key)
    return v if isinstance(v, list) else []


def _str_list(obj, key, where, errors):
    if not all(isinstance(s, str) for s in _items(obj, key)):
        errors.append(f"{where}.{key}: phải là danh sách chuỗi")


def _check_unit(obj, kind, where, errors):
    """Module hoặc widget: tệp, API, phương thức, test."""
    if not _check_obj(obj, kind, where, errors):
        return
    for j, f in enumerate(_items(obj, "files")):
        _check_obj(f, "file", f"{where}.files[{j}]", errors)
    for j, a in enumerate(_items(obj, "api")):
        _check_obj(a, "api", f"{where}.api[{j}]", errors)
    for j, im in enumerate(_items(obj, "methods")):
        if _check_obj(im, "impl", f"{where}.methods[{j}]", errors):
            for k, m in enumerate(_items(im, "methods")):
                _check_obj(m, "method", f"{where}.methods[{j}].methods[{k}]", errors)
    tests = obj.get("tests")
    if isinstance(tests, dict) and _check_obj(tests, "tests", f"{where}.tests", errors):
        for j, t in enumerate(_items(tests, "integration")):
            _check_obj(t, "integration", f"{where}.tests.integration[{j}]", errors)


def schema_errors(data):
    """Danh sách lỗi schema của `docs/CODEMAP.json` (rỗng nếu đúng): khoá bắt buộc, không khoá lạ, kiểu, giá trị liệt kê.
    Không ném ngoại lệ với dữ liệu sai kiểu: trường lồng sai kiểu được ghi lỗi và không duyệt tiếp."""
    errors = []
    if not _check_obj(data, "root", "$", errors):
        return errors
    if data.get("schema_version") != SCHEMA_VERSION:
        errors.append(f"$.schema_version: cần {SCHEMA_VERSION}")
    for i, s in enumerate(_items(data, "missing_docs")):
        if not isinstance(s, str):
            errors.append(f"$.missing_docs[{i}]: phải là chuỗi")
    for i, u in enumerate(_items(data, "unmatched_integration_tests")):
        _check_obj(u, "unmatched", f"$.unmatched_integration_tests[{i}]", errors)
    for i, a in enumerate(_items(data, "crate_api")):
        _check_obj(a, "api", f"$.crate_api[{i}]", errors)
    for i, mod in enumerate(_items(data, "modules")):
        where = f"$.modules[{i}]"
        _check_unit(mod, "module", where, errors)
        if isinstance(mod, dict):
            for key in ("reexported_at_crate_root", "depends_on", "used_by"):
                _str_list(mod, key, where, errors)
    for i, w in enumerate(_items(data, "widgets")):
        _check_unit(w, "widget", f"$.widgets[{i}]", errors)
    for i, s in enumerate(_items(data, "seams")):
        where = f"$.seams[{i}]"
        if _check_obj(s, "seam", where, errors):
            for j, m in enumerate(_items(s, "methods")):
                _check_obj(m, "seam_method", f"{where}.methods[{j}]", errors)
            for j, m in enumerate(_items(s, "implementors")):
                _check_obj(m, "implementor", f"{where}.implementors[{j}]", errors)
    for i, e in enumerate(_items(data, "examples")):
        where = f"$.examples[{i}]"
        if _check_obj(e, "example", where, errors):
            _str_list(e, "modules", where, errors)
            _str_list(e, "widgets", where, errors)
    return errors


# ------------------------------------------------------------------------------------------------------------- render

LIMITS = (
    "quét văn bản, không phải parser Rust: mục, đường dẫn và `impl` do macro sinh không thấy (trừ `$crate::x` viết sẵn);",
    "`cfg` khác `#[cfg(test)]` không được đánh giá: mục `#[cfg(not(test))]` và mục theo feature đều tính là production;",
    "`impl` lồng trong hàm hay `mod { }` (kể cả `mod tests { }`) không được liệt kê, trừ `impl` trực tiếp trong thân "
    "module nội tuyến cấp cao `mod m { }` ở `lib.rs`; không xét hiển thị của kiểu khi liệt kê phương thức;",
    "phụ thuộc: `use crate::x::*` tính là cạnh tới `x`; bí danh có hiệu lực cả tệp; đi qua `crate::engine` (re-export "
    "của `macon_engine`) không phải cạnh;",
    "test: chỉ đếm dòng bắt đầu bằng `#[test]` (không `#[tokio::test]`, không `#[test]` viết sau mã cùng dòng); test "
    "tích hợp ghép theo import chỉ cho biết có dùng, không phải bao phủ; `tests/<d>/main.rs` đếm mọi `*.rs` dưới `tests/<d>/`;",
    "widget: chỉ module con TRỰC TIẾP của `widgets`; import qua tên re-export (`macon_ui::widgets::Tabs`) hay bí danh "
    "`use macon_ui::widgets as w` không ghép được với widget (vẫn ghép với module `widgets`);",
    "seam: chỉ `trait` khai báo `pub`/`pub(..)` cấp tệp; nơi cài đặt ghép theo TÊN cuối của trait (trait cùng tên ở "
    "crate khác bị tính nhầm), chỉ `impl` cấp tệp; phương thức là `fn` trực tiếp trong thân trait;",
    "nhãn `planned` không dùng: mã chưa có quy ước TODO/ADR liên kết để suy ra;",
    "ghi: nguyên tử theo từng tệp, không nguyên tử giữa hai tệp và không có khoá; hai lượt ghi đồng thời vào cùng đích "
    "có thể để cặp lệch: chạy một lượt tại một thời điểm; `--check` phát hiện lệch (so hai tệp trên đĩa, không so commit).",
)

HEADER = """Nguồn: cây module của `crates/macon-ui/src` (theo `mod x;` từ `lib.rs`: `foo.rs` cùng thư mục `foo/`, `foo/mod.rs`, tệp nạp bằng `#[path]`), `crates/macon-ui/tests/*.rs` (và `tests/<d>/main.rs`) và `crates/macon-ui/examples/`; không gồm `target/`, mã của engine hay dependency ngoài. Đường dẫn tương đối thư mục crate.

Cách đọc:

- Nhãn: tệp, mục hay phương thức không ghi nhãn là `production`; `test-only` là phạm vi của `cfg(test)`: mục sau `#[cfg(test)]`, thân khối có `#![cfg(test)]` ở đầu khối, cả tệp khi `#![cfg(test)]` ở đầu tệp, và mọi tệp con của module khai báo trong các phạm vi đó; tệp nạp ở nhiều module có mặt ở từng module, nhãn theo ngữ cảnh nạp của module đó; `experimental` là `#[doc(hidden)]` hoặc dòng `//! Trạng thái: experimental` đầu tệp.
- API: mục `pub` cấp tệp gốc của module (module nội bộ: mọi `pub(..)`) và lá `pub use`, kèm dòng (`L12`).
- Phương thức: `impl Type` liệt kê phương thức hiển thị như API; `impl Trait for Type` liệt kê mọi `fn`. Chỉ khối `impl` cấp tệp trong tệp không phải test-only (với module nội tuyến `mod m { }` ở `lib.rs`: khối `impl` trực tiếp trong thân khối).
- Phụ thuộc: cạnh `a -> b` khi mã không phải test của `a` nhắc tới `b` qua `crate::b` (cả trong biểu thức), nhóm `use crate::{..}`, `super::`/`self::`, bí danh `use .. as x`, tên re-export ở `lib.rs`, `$crate::b`, `pub use`. `tools/check_boundaries.py` kiểm đồ thị này không có vòng và mọi cạnh đi xuống theo bảng tầng `MODULE_LAYERS` (cùng bộ quét, chế độ bảo thủ).
- Test đơn vị: số `#[test]` trong mọi tệp của module (kể cả test-only), và của từng tệp (`[n test]`); test tích hợp ghép theo tên tệp hoặc theo import `macon_ui::x`.
- Seam: trait của crate (điểm nối giữa các phần, vd. `UiHost` giữa app và môi trường chạy) kèm `fn` của trait và mọi `impl Trait for Type` cấp tệp. Điểm nối để thêm widget (biến thể `ElementKind` và các nhánh `match`) mô tả ở tài liệu module `widgets`.
- Widget: module con của `widgets`, cùng các trường như module; test tích hợp ghép theo tên widget hoặc import `macon_ui::widgets::x`."""

SCHEMA_DOC = """Sinh cùng lúc và từ cùng mô hình dữ liệu với tệp này; khoá sắp xếp, LF, không dấu thời gian. `schema_version` 1 (schema của macon-ui, khác bản của macon-engine ở các khoá đánh dấu *):

- gốc: `schema_version` (int), `crate`, `doc` (str), `crate_api`* (list: mục `pub` ở gốc `lib.rs`, như `api[]` của module), `modules` (list), `widgets`* (list), `seams`* (list), `examples`* (list), `missing_docs` (list str), `unmatched_integration_tests` (list `{file, tests}`), `src_tests`* (int: số `#[test]` trong mọi tệp `.rs` dưới `src/`, mỗi tệp một lần, gồm `lib.rs`).
- `modules[]`: `name`, `visibility` (`pub` | `private` | `undeclared`), `doc` (đoạn đầu `//!` của tệp gốc, rỗng nếu thiếu), `root` (tệp gốc), `files[]` `{path, class, doc, declared, tests* (int)}`, `api[]` `{kind, name, path, line, class, vis}`, `methods[]` `{impl (inherent | trait), type, trait (str | null), path, line, class, methods[] {name, line, class, vis}}`, `reexported_at_crate_root` (list str), `depends_on`, `used_by` (list str), `tests` `{unit (int), integration[] {file, tests, match (name | import)}}`.
- `widgets[]`*: `name`, `visibility`, `doc`, `root`, `files[]`, `api[]`, `methods[]`, `tests` (như `modules[]`).
- `seams[]`*: `{name, module (module cấp cao, rỗng nếu ở lib.rs), path, line, class, vis, methods[] {name, line}, implementors[] {type, path, line, class}}`.
- `examples[]`*: `{file, doc, modules (list str), widgets (list str)}`.
- `class`: `production` | `test-only` | `experimental`. Bỏ hay đổi kiểu một khoá thì tăng `schema_version`."""


MISSING_DOCS_SCOPE = (
    "Tệp được kiểm: mọi tệp của các module dưới `src/`. Ngoại lệ (không kiểm): tệp tên `tests.rs` (test đơn vị; "
    "`//!` là quy ước, không bị lint ép) và tệp ngoài `src/` nạp bằng `#[path]`."
)

CRATE_ROOT_TITLE = "Gốc crate (`lib.rs`)"
UNMATCHED_TITLE = "Test tích hợp không ghép được với module hay widget nào"


def _label(cls):
    return "" if cls == rs.CLASS_PRODUCTION else f" ({cls})"


def stats(model):
    """Số liệu tóm tắt (tính từ mô hình, in ở đầu Markdown)."""
    files = {f["path"] for m in model["modules"] for f in m["files"]}
    integ = {t["file"]: t["tests"] for m in model["modules"] + model["widgets"] for t in m["tests"]["integration"]}
    integ.update({t["file"]: t["tests"] for t in model["unmatched_integration_tests"]})
    return {
        "modules": len(model["modules"]), "files": len(files), "widgets": len(model["widgets"]), "seams": len(model["seams"]),
        "unit_tests": model["src_tests"], "integration_files": len(integ), "integration_tests": sum(integ.values()),
        "unmatched": len(model["unmatched_integration_tests"]), "examples": len(model["examples"]),
        "missing_docs": len(model["missing_docs"]),
    }


def render_md(model):
    out = []
    w = out.append
    w(f"# CODEMAP: {model['crate']}")
    w("")
    w(
        "<!-- Sinh tự động bởi `tools/generate_codemap.py` cùng `docs/CODEMAP.json`: KHÔNG sửa tay. Sinh lại: "
        "`python tools/generate_codemap.py`; `--check` báo lệch nếu một trong hai tệp lệch mã. -->"
    )
    w("")
    if model["doc"]:
        w(model["doc"])
        w("")
    w("## Số liệu và giới hạn")
    w("")
    s = stats(model)
    w(
        f"Số liệu: {s['modules']} module cấp cao, {s['files']} tệp nguồn, {s['widgets']} widget, {s['seams']} seam (trait), "
        f"{s['unit_tests']} `#[test]` trong `src/`, {s['integration_files']} tệp test tích hợp ({s['integration_tests']} "
        f"`#[test]`, {s['unmatched']} không ghép được), {s['examples']} ví dụ, {s['missing_docs']} tệp thiếu `//!`."
    )
    w("")
    w("Giới hạn đã biết của bản đồ (đọc trước khi dựa vào nó):")
    w("")
    for line in LIMITS:
        w(f"- {line}")
    w("")
    w(HEADER)
    w("")
    w("## Dữ liệu máy đọc (`docs/CODEMAP.json`)")
    w("")
    w(SCHEMA_DOC)
    w("")
    w("## Mục lục")
    w("")
    w("- [Gốc crate](#gốc-crate-librs): mục `pub` của `lib.rs`")
    w("- [Seam](#seam): trait của crate và nơi cài đặt")
    for mod in model["modules"]:
        w(f"- [`{mod['name']}`](#{mod['name']}): {VIS_LABEL[mod['visibility']]}")
    for wd in model["widgets"]:
        w(f"- [`widgets::{wd['name']}`](#widgets{wd['name']}): widget, {WIDGET_VIS_LABEL[wd['visibility']]}")
    w("- [Ví dụ](#ví-dụ-examples): `examples/`")
    w("")
    w("## Thiếu tài liệu module")
    w("")
    w(MISSING_DOCS_SCOPE)
    w("")
    if model["missing_docs"]:
        w("Các tệp sau chưa có `//!` ở đầu tệp (dev bổ sung):")
        w("")
        for p in model["missing_docs"]:
            w(f"- `{p}`")
    else:
        w("Không thiếu `//!` trong các tệp được kiểm.")
    w("")
    w(f"## {CRATE_ROOT_TITLE}")
    w("")
    _render_api(w, "src/lib.rs", model["crate_api"])
    w("")
    _render_seams(w, model["seams"])
    for mod in model["modules"]:
        _render_unit(w, mod["name"], mod, VIS_LABEL)
    for wd in model["widgets"]:
        _render_unit(w, f"widgets::{wd['name']}", wd, WIDGET_VIS_LABEL)
    w("## Ví dụ (`examples/`)")
    w("")
    if model["examples"]:
        for e in model["examples"]:
            uses = [f"`{m}`" for m in e["modules"]] + [f"`widgets::{x}`" for x in e["widgets"]]
            w(f"- `{e['file'].split('/', 1)[1]}`: {e['doc'] or NO_DOC} Dùng: {', '.join(uses) or '(không nhắc module nào qua `macon_ui::`)'}")
    else:
        w("Không có.")
    w("")
    w(f"## {UNMATCHED_TITLE}")
    w("")
    if model["unmatched_integration_tests"]:
        for t in model["unmatched_integration_tests"]:
            w(f"- `{t['file'].split('/', 1)[1]}` ({t['tests']} test)")
    else:
        w("Không có.")
    w("")
    return "\n".join(out)


def _render_seams(w, seams):
    w("## Seam")
    w("")
    if not seams:
        w("Không có trait `pub`/`pub(..)` cấp tệp.")
        w("")
        return
    for s in seams:
        where = f"`{s['module']}`" if s["module"] else "gốc crate"
        w(f"- `{s['name']}` ({where}, `{s['path']}:{s['line']}`, `{s['vis']}`){_label(s['class'])}")
        names = ", ".join(f"`{m['name']}` L{m['line']}" for m in s["methods"]) or "(không có `fn`)"
        w(f"  - `fn`: {names}")
        impls = ", ".join(f"`{i['type']}` (`{i['path']}:{i['line']}`){_label(i['class'])}" for i in s["implementors"])
        w(f"  - Cài đặt: {impls or '(không có `impl` cấp tệp trong crate)'}")
    w("")


def _render_api(w, path, api):
    """Danh sách mục `pub` của tệp gốc `path`, theo loại."""
    if not api:
        w(f"- API (mục `pub` cấp tệp gốc `{path}`): (không có)")
        return
    w(f"- API (mục `pub` cấp tệp gốc `{path}`):")
    for kind in KIND_ORDER:
        entries = [a for a in api if a["kind"] == kind]
        if entries:
            label = "`pub use`" if kind == "use" else kind
            w(f"  - {label}: " + ", ".join(f"`{a['name']}` L{a['line']}{_label(a['class'])}" for a in entries))


def _render_unit(w, title, mod, vis_label):
    """Một module hay widget."""
    w(f"## {title}")
    w("")
    w(f"- Hiển thị: {vis_label[mod['visibility']]}")
    w(f"- Trách nhiệm: {mod['doc'] or NO_DOC}")
    root = next(f for f in mod["files"] if f["path"] == mod["root"])
    if len(mod["files"]) == 1:
        w(f"- Tệp: `{root['path']}`{_label(root['class'])}")
    else:
        w("- Tệp:")
        for f in mod["files"]:
            if f is root:
                desc = "(gốc module, mô tả ở trên)"
            elif f["path"].endswith("/tests.rs"):
                desc = "(test đơn vị)"
            else:
                desc = f["doc"] or NO_DOC
            undeclared = "" if f["declared"] else " (không có khai báo `mod` dẫn tới)"
            count = f" [{f['tests']} test]" if f["tests"] else ""
            w(f"  - `{f['path']}`{_label(f['class'])}{undeclared}{count}: {desc}")
    _render_api(w, root["path"], mod["api"])
    if mod.get("reexported_at_crate_root"):
        w("- Re-export ở lib.rs: " + ", ".join(f"`{n}`" for n in mod["reexported_at_crate_root"]))
    inherent = [m for m in mod["methods"] if m["impl"] == "inherent"]
    traits = [m for m in mod["methods"] if m["impl"] == "trait"]
    def own(m, im):  # nhãn của phương thức, chỉ ghi khi khác nhãn của khối impl
        return _label(m["class"]) if m["class"] != im["class"] else ""

    if inherent:
        w("- Phương thức (`impl Type`):")
        for im in inherent:
            names = ", ".join(f"`{m['name']}` L{m['line']}{own(m, im)}" for m in im["methods"])
            w(f"  - `{im['type']}` (`{im['path']}:{im['line']}`){_label(im['class'])}: {names}")
    if traits:
        w("- `impl Trait for Type`:")
        for im in traits:
            names = ", ".join(f"`{m['name']}`{own(m, im)}" for m in im["methods"]) or "(không có `fn`)"
            w(f"  - `{im['trait']} for {im['type']}` (`{im['path']}:{im['line']}`){_label(im['class'])}: {names}")
    if "depends_on" in mod:
        w("- Phụ thuộc: " + (", ".join(f"`{d}`" for d in mod["depends_on"]) or "(không module nào trong crate)"))
        w("- Được dùng bởi: " + (", ".join(f"`{d}`" for d in mod["used_by"]) or "(không module nào trong crate)"))
    w(f"- Test đơn vị trong module (`#[test]`): {mod['tests']['unit']}")
    if mod["tests"]["integration"]:
        w("- Test tích hợp (`tests/`):")
        for t in mod["tests"]["integration"]:
            how = "theo tên" if t["match"] == "name" else "theo import"
            w(f"  - `{t['file'].split('/', 1)[1]}` ({how}; {t['tests']} test)")
    else:
        w("- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)")
    w("")


def render_json(model):
    return json.dumps(model, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def render_all(root):
    """(Markdown, JSON) sinh từ cùng một mô hình. Mô hình sai schema là lỗi của script (ValueError)."""
    model = build_model(root)
    errors = schema_errors(model)
    if errors:
        raise ValueError("mô hình CODEMAP sai schema: " + "; ".join(errors[:5]))
    return render_md(model), render_json(model)


def render(root):
    return render_all(root)[0]


# -------------------------------------------------------------------------------------------------------------- check


def _sections(text):
    """{tiêu đề `## ...`: nội dung} (phần trước tiêu đề đầu là '(đầu tệp)')."""
    sec, cur, buf = {}, "(đầu tệp)", []
    for line in text.split("\n"):
        if line.startswith("## "):
            sec[cur] = "\n".join(buf)
            cur, buf = line[3:].strip(), []
        else:
            buf.append(line)
    sec[cur] = "\n".join(buf)
    return sec


def _diff_tail(committed, fresh, label):
    diff = list(difflib.unified_diff(committed.split("\n"), fresh.split("\n"), f"{label} (đã commit)", f"{label} (sinh lại từ mã)", lineterm="", n=0))
    shown = diff[:MAX_DIFF_LINES]
    more = len(diff) - len(shown)
    return shown + ([f"... còn {more} dòng diff nữa"] if more > 0 else [])


def _named_drift(a, b, label):
    lines = []
    for name in sorted(set(a) | set(b)):
        if name not in a:
            lines.append(f"  - mục mới trong mã (thiếu ở {label}): {name}")
        elif name not in b:
            lines.append(f"  - mục không còn trong mã (thừa ở {label}): {name}")
        elif a[name] != b[name]:
            lines.append(f"  - mục lệch: {name}")
    more = len(lines) - MAX_NAMED_LINES
    return lines[:MAX_NAMED_LINES] + ([f"  - ... còn {more} mục lệch nữa"] if more > 0 else [])


def drift_report(committed, fresh, label="docs/CODEMAP.md"):
    """Chuỗi mô tả chỗ lệch của Markdown (rỗng nếu khớp): các mục thêm/bỏ/đổi và đoạn diff đầu."""
    if committed == fresh:
        return ""
    return "\n".join(_named_drift(_sections(committed), _sections(fresh), label) + [""] + _diff_tail(committed, fresh, label))


def _json_parts(data):
    """{tên phần: giá trị}: mỗi module theo `name`, mỗi widget theo `widgets::<name>`, mỗi khoá gốc khác là
    `(khoá gốc) <khoá>`."""
    parts = {f"(khoá gốc) {k}": v for k, v in data.items() if k not in ("modules", "widgets")}
    parts.update({m.get("name"): m for m in data.get("modules", [])})
    parts.update({f"widgets::{m.get('name')}": m for m in data.get("widgets", [])})
    return parts


def json_drift_report(committed, fresh, label="docs/CODEMAP.json"):
    """Như `drift_report` cho JSON: so theo module (`modules[].name`), widget và khoá gốc, rồi đoạn diff đầu."""
    if committed == fresh:
        return ""
    try:
        lines = _named_drift(_json_parts(json.loads(committed)), _json_parts(json.loads(fresh)), label)
    except (ValueError, AttributeError, TypeError) as e:
        lines = [f"  - không đọc được JSON đã commit: {e}"]
    if not lines:
        lines = ["  - khác định dạng (không phải đầu ra của script)"]
    return "\n".join(lines + [""] + _diff_tail(committed, fresh, label))


def _same_path(a, b):
    """Hai đường dẫn cùng trỏ một tệp (so tuyệt đối, chuẩn hoá hoa/thường theo hệ điều hành, theo symlink)."""
    if os.path.normcase(os.path.realpath(a)) == os.path.normcase(os.path.realpath(b)):
        return True
    try:
        return os.path.samefile(a, b)
    except OSError:
        return False


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=".", help="thư mục gốc repo (chứa crates/)")
    ap.add_argument("--out", default=None, help=f"tệp Markdown (mặc định {DEFAULT_OUT.as_posix()} dưới --root); JSON cùng tên đuôi .json")
    ap.add_argument("--check", action="store_true", help="không ghi; so hai tệp TRÊN ĐĨA với bản sinh lại, lệch thì thoát 1 (xác nhận tệp trong commit: dùng checkout sạch)")
    args = ap.parse_args(argv)
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    root = Path(args.root)
    out_md = Path(args.out) if args.out else root / DEFAULT_OUT
    out_json = out_md.with_suffix(".json")
    if _same_path(out_md, out_json):  # vd. `--out map.json`: JSON sẽ ghi đè Markdown
        print(
            f"Không chạy được: --out {out_md.as_posix()} trùng đường dẫn JSON {out_json.as_posix()}; "
            "chọn tệp Markdown (vd. đuôi .md).", file=sys.stderr,
        )
        return 2
    try:
        md, js = render_all(root)
    except FileNotFoundError as e:
        print(f"Không chạy được: {e}", file=sys.stderr)
        return 2
    targets = ((out_md, md, drift_report), (out_json, js, json_drift_report))
    if args.check:
        absent = [p for p, _, _ in targets if not p.is_file()]
        for p in absent:
            print(f"Không thấy {p.as_posix()}: chạy `python tools/generate_codemap.py` rồi commit.", file=sys.stderr)
        if absent:
            return 2
        bad = [(p, report(_read(p), fresh, p.as_posix())) for p, fresh, report in targets]
        bad = [(p, r) for p, r in bad if r]
        if bad:
            print("CODEMAP lệch mã: " + ", ".join(p.as_posix() for p, _ in bad) + " chưa được sinh lại sau khi đổi mã.")
            for p, r in bad:
                print(f"[{p.as_posix()}]")
                print(r)
            print("Sửa: python tools/generate_codemap.py  (rồi commit docs/CODEMAP.md và docs/CODEMAP.json)")
            return 1
        print("CODEMAP: khớp mã (" + ", ".join(p.as_posix() for p, _, _ in targets) + ")")
        return 0
    problem = write_pair([(p, text) for p, text, _ in targets])
    if problem:
        print(f"Không chạy được: {problem}", file=sys.stderr)
        return 2
    for p, _, _ in targets:
        print(f"Đã ghi {p.as_posix()}")
    return 0


def write_pair(outputs):
    """Ghi các cặp `(đường dẫn, nội dung)`: kiểm MỌI đích trước (không phải thư mục, thư mục cha có hoặc tạo được),
    ghi nội dung vào tệp tạm cùng thư mục rồi `os.replace` lần lượt. Nguyên tử theo TỪNG tệp, KHÔNG nguyên tử giữa
    các tệp. Lỗi trước bước thay thì không đích nào đổi; lỗi khi thay (hiếm: vd. đích bị khoá giữa chừng) thì khôi
    phục cố gắng hết sức các đích đã thay từ bản sao; khôi phục cũng lỗi thì thông báo nêu tệp chưa khôi phục được
    (cặp có thể lệch). Tiến trình bị dừng giữa hai lần thay cũng có thể để cặp lệch: chạy lại script (`--check` phát
    hiện lệch). Không có khoá bao cả cặp: hai lượt ghi đồng thời vào cùng đích có thể để cặp lệch (vd. thứ tự thay
    Markdown A, Markdown B, JSON B, JSON A: cả hai lượt trả thành công với Markdown của B và JSON của A); chạy một lượt
    tại một thời điểm, `--check` phát hiện lệch. Tệp tạm được dọn trong mọi trường hợp (cố gắng hết sức). Trả chuỗi lỗi (rỗng nếu xong), không ném
    `OSError`."""
    for p, _ in outputs:
        if p.is_dir():
            return f"đích {p.as_posix()} là thư mục"
        if p.parent.exists() and not p.parent.is_dir():
            return f"thư mục cha của {p.as_posix()} không phải thư mục"
    temps, backups, done = [], {}, []
    try:
        for p, text in outputs:
            p.parent.mkdir(parents=True, exist_ok=True)
            fd, tmp = tempfile.mkstemp(prefix=f".{p.name}.", suffix=".tmp", dir=p.parent)
            temps.append(tmp)
            with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as f:
                f.write(text)
            backups[p] = p.read_bytes() if p.is_file() else None
        for (p, _), tmp in zip(outputs, temps):
            os.replace(tmp, p)
            done.append(p)
    except OSError as e:
        try:
            for p in done:
                if backups[p] is None:
                    p.unlink(missing_ok=True)
                else:
                    p.write_bytes(backups[p])
        except OSError as e2:
            return (
                f"không ghi được cặp đầu ra ({e}) và không khôi phục được {p.as_posix()} ({e2}); cặp có thể lệch: "
                "chạy lại `python tools/generate_codemap.py`"
            )
        return f"không ghi được cặp đầu ra ({e}); " + ("đã khôi phục các tệp đã thay" if done else "không tệp nào bị đổi")
    finally:
        for tmp in temps:
            try:
                os.unlink(tmp)
            except OSError:  # đã thay (không còn) hoặc không xoá được: không che lỗi chính
                pass
    return ""


if __name__ == "__main__":
    sys.exit(main())
