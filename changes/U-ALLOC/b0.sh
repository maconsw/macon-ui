#!/bin/bash
# U-ALLOC b0 trên home1 (changes/U-ALLOC.md hàng b0 của mục 6): dò cấp phát, lỗi trang, cổng dừng, O4, chẩn đoán.
#
#   bash b0.sh <thư mục chạy>
#
# <thư mục chạy> (thư mục thật) chứa: kit/ (git archive của changes/U-ALLOC ở commit kit), trees/main.tar và
# trees/c5fa91e.tar (probe.sh archive), trial/p2a.patch (bản thử Painter ghi thẳng 2.1 (a), KHÔNG commit). Tạo work/ mới;
# không xoá gì. Chạy một mình trên home1: không lệnh nào khác chạy song song.
set -euo pipefail
run=$(cd "${1:?thư mục chạy}" && pwd -P)
kit=$run/kit
work=$run/work
mkdir "$work"
probe() { bash "$kit/probe.sh" run "$work" "$@"; }

echo "== máy lúc mở: $(cut -d' ' -f1-3 /proc/loadavg); nproc $(nproc); THP $(cat /sys/kernel/mm/transparent_hugepage/enabled)"
ps -eo pcpu,etime,comm --sort=-pcpu | sed -n 1,6p
echo "== kit $(python3 "$kit/run.py" kit-hash)"
bash "$kit/probe.sh" prepare "$work" --tree A="$run/trees/main.tar" --tree B="$run/trees/main.tar+$run/trial/p2a.patch" \
    --tree C="$run/trees/c5fa91e.tar"

# (1) Số đếm mọi cảnh, ba tiến trình mỗi bản (cổng b0 và quy tắc 3.2 đọc log này).
probe b0-count.log --procs 3
# (2) O4: băm danh sách vẽ mỗi khung, một tiến trình mỗi bản.
probe b0-dump.log --procs 1 --mode dump
# (3) Chẩn đoán: lời gọi bộ nhớ mỗi khung (strace, dấu quanh khung và lượt huỷ danh sách), Flat paint.
probe b0-mark.log --labels A,B --scenes flat_paint --procs 1 --mode mark --strace
# (4) Chẩn đoán: biến môi trường glibc (mục 6 hàng b0), Flat paint, A và B.
probe b0-env-trim.log --labels A,B --scenes flat_paint --env MALLOC_TRIM_THRESHOLD_=1073741824
probe b0-env-toppad.log --labels A,B --scenes flat_paint --env MALLOC_TOP_PAD_=67108864
probe b0-env-mmap32m.log --labels A,B --scenes flat_paint --env MALLOC_MMAP_THRESHOLD_=33554432
probe b0-env-mmap128k.log --labels A,B --scenes flat_paint --env MALLOC_MMAP_THRESHOLD_=131072
probe b0-env-all.log --labels A,B --scenes flat_paint --env MALLOC_TRIM_THRESHOLD_=1073741824 \
    --env MALLOC_TOP_PAD_=67108864 --env MALLOC_MMAP_THRESHOLD_=33554432
# (5) Kit tự kiểm thước đo tải_ngoài (mục 3.3): rảnh ~0, một tiến trình bận ~1, hai ~2.
python3 "$kit/run.py" calib | tee "$work/calib.txt"
echo "== máy lúc đóng: $(cut -d' ' -f1-3 /proc/loadavg)"
