#!/usr/bin/env python3
"""Kiểm tra ranh giới kiến trúc của Macon (docs/architecture/DEPENDENCY_RULES.md, ADR 0009).

Dùng được ở cả hai repo (`macon-ui` và `macon-engine`); ranh giới giữa hai repo do `deny.toml` và bảng dưới đây giữ.
Hai kiểm tra:
  1. Phụ thuộc giữa các crate `macon-*` đúng bảng cho phép, và `macon-engine` chỉ đến từ nguồn được duyệt:
     git `maconsw/macon-engine` có ghim `rev` (giai đoạn phát triển), registry (sau khi phát hành), hoặc path khi
     chính repo này chứa `macon-engine`.
  2. API riêng của OS chỉ được dùng trong module `platform` của `macon-engine`; mọi crate khác không dùng trực tiếp.

Dùng:  python tools/check_boundaries.py [--root .]
Thoát 0 nếu sạch, 1 nếu có vi phạm, 2 nếu không chạy được `cargo metadata`.
"""
import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

# Crate Macon -> các crate Macon nó được phép phụ thuộc. Đổi bảng này cùng DEPENDENCY_RULES.md.
ALLOWED_CRATE_DEPS = {
    "macon-engine": set(),
    "macon-ui": {"macon-engine"},
    "macon-inspector": {"macon-engine"},
}

ENGINE = "macon-engine"
ENGINE_GIT = "git+https://github.com/maconsw/macon-engine"
ENGINE_REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"
# Chỉ trong crate macon-engine, module này được dùng API OS.
PLATFORM_MODULE = "platform"
# `winit::platform::` là phần mở rộng theo nền tảng của winit; `raw_window_handle::` (kể cả `winit::raw_window_handle::`)
# là handle thô của cửa sổ/display. Kiểu `winit::window::Window` thuần không bị coi là API OS.
OS_PATHS = ("windows", "windows_sys", "winapi", "objc2", "ndk", "jni", "web_sys", "raw_window_handle", "winit::platform")

_OS_USE = re.compile(r"\b(" + "|".join(OS_PATHS) + r")::")
_LINE_COMMENT = re.compile(r"//.*")


def _engine_source_error(source, engine_in_workspace):
    """Trả về thông báo lỗi nếu `source` của dependency `macon-engine` không được duyệt, ngược lại None."""
    if source is None:  # path dependency
        return None if engine_in_workspace else (
            "`macon-engine` phải là git dependency ghim `rev` (ADR 0009), không phải path; "
            "đưa mã engine vào repo này là vi phạm ADR 0009"
        )
    if source == ENGINE_REGISTRY:
        return None
    if source.startswith(ENGINE_GIT):
        rest = source[len(ENGINE_GIT):]
        # Chấp nhận `.git` rồi `?rev=<sha>`; từ chối nhánh/tag/không ghim vì build không tái lập được.
        if re.fullmatch(r"(\.git)?\?rev=[0-9a-f]{7,40}(#[0-9a-f]+)?", rest):
            return None
        return f"git dependency `macon-engine` phải ghim `rev=<commit>` (đang là `{source}`)"
    return f"`macon-engine` đến từ nguồn không được duyệt `{source}` (chỉ github.com/maconsw/macon-engine hoặc crates.io)"


def check_crate_dag(metadata):
    """metadata: kết quả `cargo metadata --no-deps`."""
    errors = []
    members = {p["name"] for p in metadata["packages"]}
    for pkg in metadata["packages"]:
        name = pkg["name"]
        if not name.startswith("macon-"):
            continue
        if name not in ALLOWED_CRATE_DEPS:
            errors.append(f"crate `{name}` chưa có trong bảng cho phép (tools/check_boundaries.py và DEPENDENCY_RULES.md)")
            continue
        for dep in pkg["dependencies"]:
            dname = dep["name"]
            if not dname.startswith("macon-"):
                continue
            if dname not in ALLOWED_CRATE_DEPS:
                errors.append(f"`{name}` phụ thuộc crate Macon không có trong bảng cho phép: `{dname}`")
            elif dname not in ALLOWED_CRATE_DEPS[name]:
                errors.append(f"`{name}` không được phụ thuộc `{dname}`")
            elif dname == ENGINE:
                err = _engine_source_error(dep.get("source"), ENGINE in members)
                if err:
                    errors.append(f"`{name}`: {err}")
    return errors


def check_os_api(src, allow_platform=False):
    """Quét mọi *.rs dưới `src`. Nếu `allow_platform`, module `platform` được dùng API OS."""
    src = Path(src)
    if not src.is_dir():
        return [f"không thấy thư mục {src}"]
    errors = []
    for path in sorted(src.rglob("*.rs")):
        first = path.relative_to(src).parts[0]
        module = first[:-3] if first.endswith(".rs") else first
        if allow_platform and module == PLATFORM_MODULE:
            continue
        text = "\n".join(_LINE_COMMENT.sub("", line) for line in path.read_text(encoding="utf-8").splitlines())
        for m in _OS_USE.finditer(text):
            line = text.count("\n", 0, m.start()) + 1
            where = "ngoài module `platform`" if allow_platform else f"trong crate không phải `{ENGINE}`"
            errors.append(f"{path.as_posix()}:{line}: API OS `{m.group(1)}::` chỉ được dùng trong `{ENGINE}::{PLATFORM_MODULE}`, đang dùng {where}")
    return errors


def check_workspace_os_api(metadata):
    errors = []
    for pkg in metadata["packages"]:
        if pkg["name"].startswith("macon-"):
            src = Path(pkg["manifest_path"]).parent / "src"
            errors += check_os_api(src, allow_platform=pkg["name"] == ENGINE)
    return errors


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=".")
    args = ap.parse_args(argv)
    # Console Windows mặc định cp1252 không in được tiếng Việt.
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=Path(args.root), capture_output=True, text=True, check=False,
    )
    if out.returncode != 0:
        print("cargo metadata thất bại:\n" + out.stderr, file=sys.stderr)
        return 2
    metadata = json.loads(out.stdout)
    errors = check_crate_dag(metadata) + check_workspace_os_api(metadata)
    if errors:
        print("Vi phạm ranh giới kiến trúc:")
        for e in errors:
            print("  - " + e)
        return 1
    print("Ranh giới kiến trúc: OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
