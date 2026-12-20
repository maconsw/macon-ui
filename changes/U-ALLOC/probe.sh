#!/bin/bash
# U-ALLOC: tệp dò cấp phát và lỗi trang (changes/U-ALLOC.md mục 3.1 (2), 3.2, 4/O4). Vỏ của run.py.
#
#   probe.sh archive <rev> <tệp.tar>         (máy có git) tar của `git archive <rev>`; SHA nằm trong pax header
#   probe.sh prepare <thư mục làm việc> --tree A=main.tar --tree B=main.tar+thử.patch --tree C=c5fa91e.tar
#   probe.sh run <thư mục làm việc> <tên log> [--scenes ...] [--procs 3] [--mode count|dump|mark] [--strace] [--env K=V]
#
# Bản sao, target và log đều nằm trong thư mục làm việc (thư mục thật, không symlink); script không xoá gì.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
case ${1:?archive, prepare hay run} in
    archive)
        rev=${2:?rev}
        out=${3:?tệp ra}
        if [ -e "$out" ] || [ -L "$out" ]; then echo "$out đã có: không ghi đè" >&2; exit 2; fi
        git archive --format=tar -o "$out" "$rev"
        ;;
    prepare)
        work=${2:?thư mục làm việc}
        shift 2
        exec python3 "$here/run.py" prepare --work "$work" --kind probe "$@"
        ;;
    run)
        work=${2:?thư mục làm việc}
        log=${3:?tên log}
        shift 3
        exec python3 "$here/run.py" probe --work "$work" --log "$log" "$@"
        ;;
    *)
        echo "lệnh lạ: $1" >&2
        exit 2
        ;;
esac
