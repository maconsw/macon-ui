#!/bin/bash
# U-ALLOC: phép đo thời gian ABBA (changes/U-ALLOC.md mục 3.3, dùng ở b5). Vỏ của run.py.
#
#   measure.sh prepare <thư mục làm việc> --tree A=main.tar --tree B=nhánh.tar     (C = c5fa91e: --tree A=c5fa91e.tar)
#   measure.sh run <thư mục làm việc> <tên log> <số lượt> [--cmp main|c5fa91e] [--hours 4]
#   measure.sh calib                                  kiểm thước đo tải_ngoài (rảnh ~0, một tiến trình bận ~1, hai ~2)
#
# Mỗi lượt một log; kết luận: python3 measure.py --sha A=<sha> --sha B=<sha> lượt1.log lượt2.log. Script không xoá gì.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
case ${1:?prepare, run hay calib} in
    prepare)
        work=${2:?thư mục làm việc}
        shift 2
        exec python3 "$here/run.py" prepare --work "$work" --kind timing "$@"
        ;;
    run)
        work=${2:?thư mục làm việc}
        log=${3:?tên log}
        pass=${4:?số lượt}
        shift 4
        exec python3 "$here/run.py" timing --work "$work" --log "$log" --pass "$pass" "$@"
        ;;
    calib)
        exec python3 "$here/run.py" calib
        ;;
    *)
        echo "lệnh lạ: $1" >&2
        exit 2
        ;;
esac
