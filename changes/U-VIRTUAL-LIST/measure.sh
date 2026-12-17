#!/bin/bash
# Phép đo của U-VIRTUAL-LIST (quy tắc: changes/U-VIRTUAL-LIST.md). Chạy trên home1, ở thư mục chứa hai bản sao `git archive`:
# A/ (c5fa91e) và B/ (nhánh), cùng tệp này. Tham số: phần phải chạy (1 hay 2). In log cho measure.py đọc.
set -u
limit=0.30
load() { cut -d' ' -f1 /proc/loadavg; }
below() { awk -v l="$(load)" -v m="$1" 'BEGIN { exit !(l < m) }'; }
# Chờ tải 1 phút < 0,30, tối đa 30 phút.
quiet() {
    local until=$((SECONDS + 1800))
    until below $limit; do
        [ $SECONDS -lt $until ] || { echo "-- chờ tải quá 30 phút"; exit 1; }
        sleep 5
    done
}
# once <nhãn> <bản> <tệp:bench>...: một lần chạy, rồi nghỉ 1,2 lần thời gian của nó.
once() {
    local label=$1 tree=$2 from=$SECONDS bench
    shift 2
    echo "-- $label load=$(load) $(date -u +%H:%M:%S)"
    for bench in "$@"; do
        (cd $tree && taskset -c 5 cargo test --release --locked -p macon-ui --test ${bench%%:*} -- --ignored --nocapture --test-threads=1 ${bench##*:} 2>&1) || { echo "LỖI $label $bench"; exit 1; }
    done
    echo "-- sau $label load=$(load) $(date -u +%H:%M:%S)"
    sleep $(((SECONDS - from) * 6 / 5))
}
# part <tên> <số vòng> <số phút> <nhãn:bản>... -- <bench>...
part() {
    local name=$1 rounds=$2 until=$((SECONDS + $3 * 60)) runs=() i run
    shift 3
    while [ "$1" != -- ]; do runs+=($1); shift; done
    shift
    for ((i = 0; i < rounds && SECONDS < until; i++)); do
        echo "== $name vòng $i"
        for run in ${runs[@]}; do
            quiet
            once ${run%%:*} ${run##*:} "$@"
        done
    done
    echo "== $name hết đo: $i vòng"
}

# Nhiều mẫu hơn không làm vòng sạch hơn mà kéo dài vòng: như PR 1-3 của U-ARCH-HARDEN, 100 mẫu ở cả hai bản.
sed -i "s/^const SAMPLES: usize = 400;/const SAMPLES: usize = 100;/" {A,B}/crates/macon-ui/tests/bench_list_frames.rs
grep -H "^const SAMPLES" {A,B}/crates/macon-ui/tests/bench_list_frames.rs
for tree in A B; do
    (cd $tree && touch . && cargo test --release --locked -p macon-ui --no-run --tests 2>&1 | tail -1) || exit 1
done
echo "tiến trình nặng nhất lúc mở:"; ps -eo pcpu,comm --sort=-pcpu | sed -n 2,6p
case ${1:?phần 1 hay 2} in
    1) part ngân-sách 10 40 B1:B B2:B -- bench_virtual_list:bench_virtual_list ;;
    2) part ListView 14 80 A1:A B1:B B2:B A2:A -- bench_rebuild:rebuild_frame_bench bench_list_frames:bench_list_frames ;;
esac
