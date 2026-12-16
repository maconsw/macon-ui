"""Bảng đối chứng hiệu năng của U-ARCH-HARDEN PR 2 (changes/U-ARCH-HARDEN-pr2.md).

    python tables.py csv <bench> 1 a.log 2 b.log > runs-<bench>.csv    # số lượt, rồi log các phần của lượt đó
    python tables.py clean <bench> a.log                               # số vòng sạch của một log (bench.sh dùng để dừng)
    python tables.py tables > tables.md                                # đọc runs-<bench>.csv cạnh tệp này

<bench>: paint_state | rebuild | list. Mọi phép tính (cờ nhiễm, số hữu tỉ, kết luận, kiểm lỗi dữ liệu) là của
`changes/U-ARCH-HARDEN-pr1/parse.py`, không chép lại. PR 2 đo từng bench trong vòng riêng, nên mỗi bench có log và CSV riêng:
tệp này chỉ thu các bảng bench của parse.py về đúng một bench trong lúc gọi nó (`only`), rồi trả lại như cũ.
"""

import contextlib
import io
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "U-ARCH-HARDEN-pr1"))
import parse  # noqa: E402

ALL = dict(parse.BENCHES)
ORDER = ["paint_state", "rebuild", "list"]  # thứ tự ưu tiên đã đăng ký


@contextlib.contextmanager
def only(bench):
    """Trong khối `with`, các bảng của `parse` chỉ có `bench`; ra khỏi khối (kể cả khi lỗi) thì trả lại như cũ."""
    if bench not in ALL:
        raise parse.DataError(f"bench lạ {bench!r}: cần một trong {', '.join(ORDER)}")
    saved = {name: getattr(parse, name) for name in ("BENCHES", "CASES", "TIMES", "HEAD")}
    try:
        parse.BENCHES = {bench: ALL[bench]}
        parse.CASES = list(ALL[bench][0])
        parse.TIMES = [f"{c} {q}" for c in parse.CASES for q in parse.QUANTILES]
        parse.HEAD = ["luot", "phan", "bi_loai", "vong", "chay"] + parse.LOADS + parse.TIMES
        yield
    finally:
        for name, value in saved.items():
            setattr(parse, name, value)


def clean_rounds(bench, path):
    with only(bench):
        rows = parse.rows_of_log(1, 0, path)
        groups = [rows[i : i + len(parse.RUNS)] for i in range(0, len(rows), len(parse.RUNS))]
        runs = [{r["chay"]: {**r, "bi_loai": str(r["bi_loai"]), **{k: parse.number(path, k, r[k]) for k in parse.LOADS + parse.TIMES}} for r in g} for g in groups]
        return sum(parse.Round(1, g).clean(bench) for g in runs)


def print_all(folder):
    print("# U-ARCH-HARDEN PR 2: đối chứng hiệu năng, đủ bảng")
    print()
    print("Sinh bằng `python tables.py tables`; không sửa tay. Quy tắc: `changes/U-ARCH-HARDEN-pr2.md`.")
    for bench in ORDER:
        path = Path(folder) / f"runs-{bench}.csv"
        print(f"\n# Bench {bench}\n")
        if not path.exists():
            print("Không có vòng nào: chưa đủ dữ liệu để kết luận.")
            continue
        text = io.StringIO()
        with only(bench), contextlib.redirect_stdout(text):
            parse.print_tables(str(path))
        # bỏ bốn dòng đầu (tên và nguồn của PR 1)
        print("\n".join(text.getvalue().splitlines()[4:]))


def main(args):
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stderr.reconfigure(encoding="utf-8")
    try:
        if len(args) >= 4 and args[0] == "csv":
            with only(args[1]):
                parse.write_csv(args[2:])
        elif len(args) == 3 and args[0] == "clean":
            print(clean_rounds(args[1], args[2]))
        elif args == ["tables"]:
            print_all(HERE)
        else:
            sys.exit(__doc__)
    except parse.DataError as e:
        sys.exit(f"LỖI: {e}")


if __name__ == "__main__":
    main(sys.argv[1:])
