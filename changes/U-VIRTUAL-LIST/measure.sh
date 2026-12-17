#!/bin/bash
# Phép đo của U-VIRTUAL-LIST (quy tắc: changes/U-VIRTUAL-LIST.md). Chạy trên home1, ở thư mục chứa hai bản sao `git archive`:
# A/ (c5fa91e) và B/ (nhánh), cùng tệp này. Tham số: phần phải chạy (1 hay 2), rồi tuỳ chọn số vòng và số phút tối đa của
# lượt (mặc định theo quy tắc: phần 1 10 vòng hay 40 phút, phần 2 14 vòng hay 80 phút). In log cho measure.py đọc.
set -u -o pipefail
limit=0.30
# Một lần chạy bench dài nhất đã đo là khoảng một phút; quá 15 phút là treo.
bench_timeout=900
# Biên dịch một bản mất khoảng năm phút lúc máy yên; quá 30 phút là treo.
build_timeout=1800
load() { cut -d' ' -f1 /proc/loadavg; }
below() { awk -v l="$(load)" -v m="$1" 'BEGIN { exit !(l < m) }'; }
# Chờ tải 1 phút < 0,30, tối đa 30 phút (quá thì dừng cả lệnh, theo quy tắc). Trả 1 nếu tới hạn của lượt đo trước khi tải xuống.
quiet() {
    local until=$((SECONDS + 1800))
    until below $limit; do
        [ $SECONDS -lt $deadline ] || return 1
        [ $SECONDS -lt $until ] || { echo "-- chờ tải quá 30 phút"; exit 1; }
        sleep 5
    done
}
# once <nhãn> <bản> <tệp:bench>...: một lần chạy, rồi nghỉ 1,2 lần thời gian của nó. Mỗi bench có giới hạn thời gian.
once() {
    local label=$1 tree=$2 from=$SECONDS bench
    shift 2
    echo "-- $label load=$(load) $(date -u +%H:%M:%S)"
    for bench in "$@"; do
        (cd $tree && timeout -k 30 $bench_timeout taskset -c 5 cargo test --release --locked -p macon-ui --test ${bench%%:*} -- --ignored --nocapture --test-threads=1 ${bench##*:} 2>&1) || { echo "LỖI $label $bench (mã $?)"; exit 1; }
    done
    echo "-- sau $label load=$(load) $(date -u +%H:%M:%S)"
    sleep $(((SECONDS - from) * 6 / 5))
}
# part <tên> <số vòng> <số phút> <nhãn:bản>... -- <bench>...
# Trước TỪNG lần chạy: còn đủ thời gian cho một lần chạy nữa (ước bằng lần trước, kể cả nghỉ) thì chạy, không thì dừng lượt
# đo; vòng dở bị measure.py bỏ.
part() {
    local name=$1 rounds=$2 i run took=0 start
    deadline=$((SECONDS + $3 * 60))
    shift 3
    local runs=()
    while [ "$1" != -- ]; do runs+=($1); shift; done
    shift
    for ((i = 0; i < rounds; i++)); do
        echo "== $name vòng $i"
        for run in ${runs[@]}; do
            if [ $((SECONDS + took)) -ge $deadline ] || ! quiet; then
                echo "-- hết giờ trước ${run%%:*} của vòng $i"
                echo "== $name hết đo: $i vòng"
                return
            fi
            start=$SECONDS
            once ${run%%:*} ${run##*:} "$@"
            took=$((SECONDS - start))
        done
    done
    echo "== $name hết đo: $i vòng"
}

# Nhiều mẫu hơn không làm vòng sạch hơn mà kéo dài vòng: như PR 1-3 của U-ARCH-HARDEN, 100 mẫu ở cả hai bản.
sed -i "s/^const SAMPLES: usize = 400;/const SAMPLES: usize = 100;/" {A,B}/crates/macon-ui/tests/bench_list_frames.rs
grep -H "^const SAMPLES" {A,B}/crates/macon-ui/tests/bench_list_frames.rs
for tree in A B; do
    # `pipefail`: mã thoát là của cargo (124: quá giờ), không phải của tail.
    (cd $tree && touch . && timeout -k 30 $build_timeout cargo test --release --locked -p macon-ui --no-run --tests 2>&1 | tail -1) || { echo "LỖI biên dịch $tree (mã $?)"; exit 1; }
done
echo "tiến trình nặng nhất lúc mở:"; ps -eo pcpu,comm --sort=-pcpu | sed -n 2,6p
case ${1:?phần 1 hay 2} in
    1) part ngân-sách ${2:-10} ${3:-40} B1:B B2:B -- bench_virtual_list:bench_virtual_list ;;
    2) part ListView ${2:-14} ${3:-80} A1:A B1:B B2:B A2:A -- bench_rebuild:rebuild_frame_bench bench_list_frames:bench_list_frames ;;
esac
