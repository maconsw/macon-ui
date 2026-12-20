"""Ẩn danh hoá đường dẫn thư mục nhà trong bằng chứng đã commit của U-ALLOC (`changes/U-ALLOC.md` mục 13, ualloc-b0-fix2).

    python3 anonymize.py OUT FILE...

Mỗi FILE (`.tar.gz` hay tệp văn bản UTF-8) được đọc, mọi `/home/<tên>` (tên khác `USER`, không bắt đầu bằng `.`) đổi thành
`/home/USER`, và bản mới ghi
vào `OUT/<tên tệp>`. Thay thế duy nhất là chuỗi đường dẫn đó; byte khác giữ nguyên. `OUT` phải chưa tồn tại (tạo bằng `os.mkdir`),
tệp mở bằng `O_EXCL` (`kitlog.create_new`): không ghi đè, không xoá gì.

Log tệp dò (dòng đầu `#U-ALLOC probe v1`): băm `@end` phủ các dòng của lần chạy, mà dòng `Running tests/<tệp>.rs (<đường>)` của
cargo có đường tuyệt đối, nên băm `@end` được tính lại: trước đó kiểm băm cũ khớp các dòng GỐC (không khớp thì từ chối, không
"sửa" log hỏng); trong thân lần chạy chỉ dòng `Running` được đổi, ngoài thân không dòng nào đổi trừ trường `sha256=` của `@end`.
Băm dòng `UALLOC hash` (chế độ dump) là băm `Debug` của danh sách vẽ, không chứa đường dẫn: dòng đó đổi thì cũng từ chối.

Tar: giữ thứ tự thành viên, tên, chế độ, mtime, uid/gid và định dạng (GNU) của bản gốc, chỉ đổi nội dung và cỡ; gzip ghi mtime 0,
không tên tệp, nên cùng đầu vào cho cùng byte. Chỉ nhận tệp thường và thư mục.

In ra stdout một dòng mỗi tệp (kể cả từng thành viên tar): `tên  sha256 cũ  sha256 mới  số dòng đổi  số @end tính lại`.
"""

import copy
import gzip
import hashlib
import io
import os
import re
import sys
import tarfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from kitlog import LogError, create_new, digest, real_dir, split_lines  # noqa: E402
from probe import RUNNING  # noqa: E402

PUBLIC = "USER"
# Tên nhà không bắt đầu bằng '.': `/home/.cargo/config.toml` (cargo dò thư mục cha) không phải thư mục nhà của ai, giữ nguyên.
HOME = re.compile(r"/home/([A-Za-z0-9_][A-Za-z0-9._-]*)")
END_SHA = re.compile(r"^(@end .* sha256=)([0-9a-f]{64})$")


def scrub(text):
    """Đổi mọi `/home/<tên>` thành `/home/USER`. Trả (văn bản mới, số dòng đổi)."""
    new = HOME.sub(lambda m: "/home/" + PUBLIC, text)
    changed = sum(a != b for a, b in zip(text.split("\n"), new.split("\n")))
    return new, changed


def private_names(text):
    """Các tên nhà còn sót (khác `USER`)."""
    return sorted({m[1] for m in HOME.finditer(text) if m[1] != PUBLIC})


def rehash_probe_log(old_text, new_text, what):
    """Log tệp dò sau `scrub`: kiểm từng thay đổi chỉ nằm ở dòng `Running` trong thân lần chạy, kiểm băm `@end` cũ khớp dòng
    gốc, tính lại băm `@end` trên dòng mới. Trả (văn bản, số @end tính lại)."""
    old, new = split_lines(old_text), split_lines(new_text)
    if len(old) != len(new):
        raise LogError(f"{what}: số dòng đổi")
    out, start, ends = list(new), None, 0
    for i, (a, b) in enumerate(zip(old, new)):
        if a.startswith("@run "):
            if a != b or start is not None:
                raise LogError(f"{what} dòng {i + 1}: @run có đường dẫn hay lần chạy trước chưa đóng")
            start = i + 1
            continue
        if a.startswith("@end "):
            m = END_SHA.match(a)
            if start is None or not m:
                raise LogError(f"{what} dòng {i + 1}: @end lạc chỗ hay sai dạng")
            if digest(old[start:i]) != m[2]:
                raise LogError(f"{what} dòng {i + 1}: băm @end không khớp các dòng gốc: không ẩn danh hoá log hỏng")
            out[i] = m[1] + digest(new[start:i])
            start, ends = None, ends + 1
            if a != b:
                raise LogError(f"{what} dòng {i + 1}: @end có đường dẫn")
            continue
        if a != b and (start is None or not RUNNING.fullmatch(b)):
            raise LogError(f"{what} dòng {i + 1}: đổi ngoài dòng Running của một lần chạy: {a[:120]!r}")
    if start is not None:
        raise LogError(f"{what}: lần chạy cuối không có @end")
    return "\n".join(out) + "\n", ends


def anonymize_text(data, what):
    """Byte UTF-8 -> (byte mới, số dòng đổi, số @end tính lại)."""
    try:
        text = data.decode("utf-8")
    except UnicodeDecodeError as e:
        raise LogError(f"{what}: không phải UTF-8: {e}") from None
    new, changed = scrub(text)
    ends = 0
    if text.startswith("#U-ALLOC probe v1\n"):
        new, ends = rehash_probe_log(text, new, what)
    left = private_names(new)
    if left:
        raise LogError(f"{what}: còn tên nhà {left}")
    return new.encode("utf-8"), changed, ends


def sha(data):
    return hashlib.sha256(data).hexdigest()


def anonymize_tar(data, what, report):
    """Byte `.tar.gz` -> byte `.tar.gz` mới (xem đầu tệp)."""
    raw = io.BytesIO()
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as src, \
            tarfile.open(fileobj=raw, mode="w", format=tarfile.GNU_FORMAT) as dst:
        for m in src.getmembers():
            if m.name.startswith("/") or ".." in m.name.split("/"):
                raise LogError(f"{what}: đường lạ {m.name!r}")
            info = copy.copy(m)
            if m.isdir():
                dst.addfile(info)
                continue
            if not m.isfile():
                raise LogError(f"{what}: {m.name!r} không phải tệp thường hay thư mục")
            old = src.extractfile(m).read()
            new, changed, ends = anonymize_text(old, f"{what}:{m.name}")
            info.size = len(new)
            dst.addfile(info, io.BytesIO(new))
            report.append((f"{what}:{m.name}", sha(old), sha(new), changed, ends))
    out = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=out, mtime=0) as gz:
        gz.write(raw.getvalue())
    return out.getvalue()


def main(argv):
    if len(argv) < 2:
        raise SystemExit("dùng: anonymize.py OUT FILE...")
    out_dir, files = os.path.abspath(argv[0]), argv[1:]
    names = [os.path.basename(f) for f in files]
    if len(set(names)) != len(names):
        raise SystemExit("hai FILE cùng tên tệp")
    os.mkdir(out_dir)  # thư mục MỚI: có rồi thì FileExistsError
    out_dir = real_dir(out_dir)
    report = []
    for path, name in zip(files, names):
        with open(path, "rb") as f:
            data = f.read()
        if name.endswith(".tar.gz"):
            new = anonymize_tar(data, name, report)
            report.append((name, sha(data), sha(new), "-", "-"))
        else:
            new, changed, ends = anonymize_text(data, name)
            report.append((name, sha(data), sha(new), changed, ends))
        with create_new(out_dir, name, "wb") as f:
            f.write(new)
    for row in report:
        print("  ".join(str(x) for x in row))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
