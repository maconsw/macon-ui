"""Phần chung của kit đo U-ALLOC (`changes/U-ALLOC.md` mục 3.4): định dạng log, đọc số chính xác, kiểm cấu hình, đường ghi an toàn.

Log do `run.py` viết (qua `measure.sh` hay `probe.sh`), một tệp mỗi lượt. Dạng chung:

    #U-ALLOC <kind> v1                     dòng đầu; kind = timing | probe
    @kit sha256=<64 hex>                   băm của kit (kit_hash) lúc chạy
    @config k=v ...                        cấu hình máy và cách chạy (kind quyết định tập khoá)
    @reg label=<nhãn> sha=<40 hex> patch=<64 hex | ->   một dòng mỗi bản đo
    ...                                    dòng riêng của kind (probe: @plan, kế hoạch lần chạy; xem probe.py)
    @run k=v ...                           mở một lần chạy (một tiến trình)
    <dòng in ra của tiến trình>
    @end k=v ... sha256=<64 hex>           đóng lần chạy; sha256 = băm các dòng giữa @run và @end
    @stop k=v ...                          dòng cuối; thiếu nó thì log bị cắt cụt

Mọi số đọc bằng `Fraction` từ chuỗi thập phân (không qua float), so ngưỡng bằng số hữu tỉ chính xác. Dòng `@` lạ, khoá thiếu
hay thừa, giá trị sai dạng: `LogError` (mã thoát 2), không bao giờ thành kết luận.
"""

import hashlib
import os
import re
from fractions import Fraction

HEX40 = re.compile(r"[0-9a-f]{40}")
HEX64 = re.compile(r"[0-9a-f]{64}")
# Số thập phân không âm: chữ số, tuỳ chọn phần lẻ. Không dấu, không mũ, không NaN/inf.
DECIMAL = re.compile(r"(0|[1-9][0-9]*)(\.[0-9]+)?")
INTEGER = re.compile(r"0|[1-9][0-9]*")
SIGNED = re.compile(r"-?(0|[1-9][0-9]*)")
TOKEN = re.compile(r"[A-Za-z0-9_.:/+=,-]+")

# Tệp tạo nên kit: băm của chúng ghi ở đầu mọi log. Log (*.log), tài liệu và bằng chứng trong b0/ (.tar.gz, .patch, .txt)
# không thuộc kit. Băm kit (và băm từng lần chạy ở @end) chỉ chống sửa nhầm hay dùng nhầm kit: ai sửa cũng tính lại được.
KIT_SUFFIXES = (".py", ".sh", ".rs")


class LogError(Exception):
    """Log sai dạng hay không nhất quán: không tính kết luận nào từ nó."""


def decimal(text, what):
    """Chuỗi thập phân không âm -> Fraction chính xác."""
    if not DECIMAL.fullmatch(text):
        raise LogError(f"{what}: {text!r} không phải số thập phân không âm")
    return Fraction(text)


def integer(text, what):
    if not INTEGER.fullmatch(text):
        raise LogError(f"{what}: {text!r} không phải số nguyên không âm")
    return int(text)


def signed(text, what):
    if not SIGNED.fullmatch(text) or text == "-0":
        raise LogError(f"{what}: {text!r} không phải số nguyên")
    return int(text)


def fields(text, keys, what):
    """`k=v k=v ...` với đúng tập khoá `keys` (thứ tự tuỳ), mỗi khoá một lần -> dict chuỗi."""
    out = {}
    for part in text.split(" "):
        if "=" not in part:
            raise LogError(f"{what}: {part!r} không có dạng khoá=giá trị")
        k, v = part.split("=", 1)
        if k in out:
            raise LogError(f"{what}: khoá {k!r} trùng")
        if not v or not TOKEN.fullmatch(v):
            raise LogError(f"{what}: giá trị của {k!r} rỗng hay có ký tự lạ: {v!r}")
        out[k] = v
    if set(out) != set(keys):
        raise LogError(f"{what}: khoá {sorted(out)}, cần {sorted(keys)}")
    return out


def directive(line, name, keys, lineno):
    """Dòng `@name k=v ...` -> dict; sai thì LogError."""
    prefix = f"@{name} "
    if not line.startswith(prefix):
        raise LogError(f"dòng {lineno}: cần @{name}")
    return fields(line[len(prefix):], keys, f"dòng {lineno} @{name}")


def digest(lines):
    """Băm SHA-256 của các dòng (không ký tự xuống dòng) nối bằng '\\n'."""
    h = hashlib.sha256()
    for line in lines:
        h.update(line.encode("utf-8"))
        h.update(b"\n")
    return h.hexdigest()


def split_lines(text):
    """Văn bản log -> danh sách dòng. Log phải kết thúc bằng '\\n' và không có '\\r' (cắt cụt giữa dòng bị bắt ở đây)."""
    if "\r" in text:
        raise LogError("log có ký tự \\r")
    if not text.endswith("\n"):
        raise LogError("log không kết thúc bằng xuống dòng (bị cắt cụt?)")
    return text[:-1].split("\n")


def read_text(path):
    with open(path, "rb") as f:
        data = f.read()
    try:
        return data.decode("utf-8")
    except UnicodeDecodeError as e:
        raise LogError(f"{path}: không phải UTF-8: {e}") from None


def header(lines, kind):
    """Kiểm phần đầu chung; trả (chỉ số dòng kế, kit, config thô, {nhãn: (sha, patch)}). `@config` do người gọi kiểm khoá."""
    if not lines or lines[0] != f"#U-ALLOC {kind} v1":
        raise LogError(f"dòng 1: cần '#U-ALLOC {kind} v1'")
    if len(lines) < 3:
        raise LogError("log thiếu phần đầu")
    kit = directive(lines[1], "kit", ["sha256"], 2)["sha256"]
    if not HEX64.fullmatch(kit):
        raise LogError("dòng 2: băm kit không phải 64 hex")
    if not lines[2].startswith("@config "):
        raise LogError("dòng 3: cần @config")
    config = lines[2][len("@config "):]
    regs = {}
    i = 3
    while i < len(lines) and lines[i].startswith("@reg "):
        r = directive(lines[i], "reg", ["label", "sha", "patch"], i + 1)
        if r["label"] in regs:
            raise LogError(f"dòng {i + 1}: nhãn {r['label']} đăng ký hai lần")
        if not HEX40.fullmatch(r["sha"]):
            raise LogError(f"dòng {i + 1}: SHA không phải 40 hex")
        if r["patch"] != "-" and not HEX64.fullmatch(r["patch"]):
            raise LogError(f"dòng {i + 1}: patch không phải 64 hex hay '-'")
        regs[r["label"]] = (r["sha"], r["patch"])
        i += 1
    if not regs:
        raise LogError("log không đăng ký bản nào (@reg)")
    return i, kit, config, regs


def same_across(logs, what, get):
    """Mọi log của cùng kết luận phải cùng giá trị `get(log)` (đã chuẩn hoá)."""
    values = {get(log) for log in logs}
    if len(values) > 1:
        raise LogError(f"các log khác nhau ở {what}: {sorted(map(str, values))}")


def kit_files(root):
    """Tệp của kit (đường dẫn tương đối, '/'), sắp xếp: *.py, *.sh ở gốc kit và probe/**.rs."""
    out = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = sorted(d for d in dirnames if not d.startswith((".", "__")))
        for name in filenames:
            if name.endswith(KIT_SUFFIXES):
                rel = os.path.relpath(os.path.join(dirpath, name), root).replace(os.sep, "/")
                out.append(rel)
    return sorted(out)


def kit_hash(root):
    """Băm của kit: SHA-256 trên (đường dẫn, nội dung với '\\r\\n' -> '\\n') của mọi tệp kit, theo thứ tự đường dẫn."""
    h = hashlib.sha256()
    for rel in kit_files(root):
        with open(os.path.join(root, rel), "rb") as f:
            data = f.read().replace(b"\r\n", b"\n")
        h.update(rel.encode() + b"\0" + str(len(data)).encode() + b"\0" + data)
    return h.hexdigest()


# --- Đường ghi an toàn -------------------------------------------------------------------------------------------------


class PathError(Exception):
    """Đường ghi không an toàn (symlink, ra ngoài cây)."""


def real_dir(path):
    """Thư mục có thật, không phải symlink (kể cả mọi thành phần cha): trả đường dẫn tuyệt đối đã chuẩn hoá."""
    path = os.path.abspath(path)
    if os.path.realpath(path) != path:
        raise PathError(f"{path}: có symlink trên đường dẫn")
    if not os.path.isdir(path):
        raise PathError(f"{path}: không phải thư mục")
    return path


def inside(root, path):
    """`path` (tuyệt đối hay tương đối với `root`) nằm trong `root` sau khi giải mọi symlink, và không có symlink nào trên
    đường từ `root`. Trả đường dẫn tuyệt đối."""
    root = real_dir(root)
    full = os.path.abspath(os.path.join(root, path))
    if os.path.commonpath([root, full]) != root or full == root:
        raise PathError(f"{path}: ra ngoài {root}")
    # Mọi thành phần đã tồn tại không được là symlink.
    probe = full
    while probe != root:
        if os.path.islink(probe):
            raise PathError(f"{probe}: là symlink")
        probe = os.path.dirname(probe)
    if os.path.realpath(full) != full and os.path.exists(full):
        raise PathError(f"{full}: giải ra đường khác")
    return full


def create_new(root, path, mode="w"):
    """Mở tệp MỚI để ghi trong `root` (không ghi đè, không đi qua symlink)."""
    full = inside(root, path)
    flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL | getattr(os, "O_NOFOLLOW", 0)
    fd = os.open(full, flags, 0o644)
    if "b" in mode:
        return os.fdopen(fd, mode)
    return os.fdopen(fd, mode, encoding="utf-8", newline="\n")
