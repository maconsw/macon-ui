# U-ENGBUMP: nâng engine rev lên `b77f1d0` (WP-GRAD, WP-SHADOW)

Issue macon-ui #47 và canary `engine-compat` (đỏ ở `main` từ khi engine `main` có WP-GRAD: `RectPrimitive` mất `Copy`).
Nâng rev `macon-engine` lên `b77f1d0e69329029afcd4a032f868d235b50ba9b` (merge PR #133 WP-SHADOW-b, cũng là `origin/main` của
engine lúc nâng) và sửa các chỗ vỡ. **`Cargo.toml` (một dòng rev) và `Cargo.lock` đổi theo ngoại lệ PM duyệt cho WP này;
`deny.toml`, `rust-toolchain.toml`, `.github`, feature và dependency khác không đổi.** API công khai của macon-ui không đổi.
Golden không đổi.

## Nâng rev engine

- `Cargo.toml`: `macon-engine` rev `d27c7bf…` → `b77f1d0e69329029afcd4a032f868d235b50ba9b` (40 ký tự, từ
  `git -C macon-engine rev-parse b77f1d0`). 457 commit engine giữa hai rev (`git log d27c7bf..b77f1d0`).
- `Cargo.lock`: dòng nguồn `macon-engine` đổi rev, và mục `macon-engine` thêm cạnh phụ thuộc `web-time` (engine thêm
  `web-time = "1.1"` chỉ cho `wasm32`; gói `web-time 1.1.0` đã có sẵn trong lock qua `winit`, nên không thêm gói nào).
  Cách làm: sửa rev ở `Cargo.toml`, chạy `cargo update -p macon-engine` trên home1. Lệnh đó còn đổi một cạnh **ngoài**
  engine: `arboard` (chỉ Windows) từ `windows-sys 0.52.0` sang `windows-sys 0.61.2` (không thêm/bớt gói; cả hai bản đã có
  trong lock). `arboard 3.7.0` khai `windows-sys = ">=0.52.0, <0.62.0"`, nên `0.52.0` cũ vẫn hợp lệ: dòng đó được trả về như
  cũ, và mọi lệnh cargo của gate chạy với `--locked` (cargo báo lỗi nếu lock cần sửa) đều qua. Kết quả: `git diff
  Cargo.lock` chỉ có 3 dòng thêm, 2 dòng xoá, đều trong mục `macon-engine`.

## Chỗ sửa: `RectPrimitive` không còn `Copy`

Engine `b77f1d0`: `RectPrimitive` là `Clone + PartialEq` (không `Copy`), thêm `paint: Option<Arc<Paint>>`,
`shadow`/`inner_shadow: Option<Arc<BoxShadow>>`. `DisplayList` không có cách lấy lệnh ra theo giá trị (chỉ `iter()` trả
`&Primitive`; có `Drop` riêng nên không tách trường ra được), nên mọi chỗ cần một `RectPrimitive` sở hữu từ `&` phải `clone`.

| Chỗ | Trước | Sau | Ghi chú |
|---|---|---|---|
| `src/widgets/tabs.rs` `paint_icon` | `painter.rect(*r)` | `painter.rect(r.clone())` | Mã sản phẩm duy nhất vỡ. Icon (`Icon::paint_scaled`) chỉ dựng `RectPrimitive::new(..).rounded/bordered`, nên `paint`/`shadow`/`inner_shadow` là `None`: `clone` chép các trường như `Copy` cũ, không cấp phát, không đụng bộ đếm `Arc`. Nếu sau này có `Some`, `clone` là tăng bộ đếm `Arc`, vẫn không cấp phát. Thứ tự lệnh vẽ giữ nguyên (cùng vòng lặp). |
| `tests/canvas.rs` `rect_prims` | `Some(*r)` | `Some(r.clone())` | Hàm phụ của test. |
| `tests/scroll.rs` `rects_in` | `out.push(*r)` | `out.push(r.clone())` | Hàm phụ của test. |
| `tests/tabs.rs` (vạch dưới tab) | `Some(*r)` | `Some(r.clone())` | Test. |
| `tests/engine_contract.rs` `rect_primitive_builders`, `rect_primitive_effective_values_are_clamped` | dùng lại `plain`/`base` sau khi hàm dựng (nhận `self`) đã dời giá trị | `plain.clone()`/`base.clone()` trước hàm dựng | Test hợp đồng ghi "`RectPrimitive` là `Copy`": chú thích đổi thành `Clone`. Thêm assert `paint`, `shadow`, `inner_shadow` là `None` sau `new`/`rounded`/`bordered` (điều macon-ui dựa vào, xem dưới). Các giá trị mong đợi khác không đổi. |

Không chỗ nào khác vỡ: `clippy --all-targets` (lib, test, example, bench) và `cargo build --examples` qua.

## Debug, golden, dump

- Golden (`tests/golden/**`) so bằng `testing::dump_display_list`, định dạng riêng của macon-ui (rect, fill, bán kính, viền;
  không dùng `Debug`). Không golden nào đổi và cả bộ qua với engine mới. Dump không in `paint`/`shadow`/`inner_shadow`;
  macon-ui không gọi `with_paint`/`with_shadow`/`with_inner_shadow` ở đâu, nên các trường đó luôn `None` trong display
  list của macon-ui (assert ở `engine_contract.rs`).
- Test dùng chuỗi `Debug`: `widgets/list.rs` `a_list_that_appears_after_a_rebuild_is_measured_and_drawn` chỉ tìm chuỗi con
  `"hàng"` (phần chữ, định dạng không đổi); `retained_model.rs` so `Debug` của layout giữa hai app cùng engine. Không test nào
  so `Debug` của `Primitive`/`RectPrimitive` với chuỗi cố định. Các test so display list khác dùng `==` (so cấu trúc).
- Hành vi display list: chỗ sửa duy nhất ở mã sản phẩm thay một bản chép bằng `clone` của `derive(Clone)`, cho giá trị bằng
  (`==`) bản gốc. Engine mới còn đổi `DisplayList::push`: kẹp lệnh lồng sâu hơn `MAX_SEGMENT_DEPTH` (64). macon-ui chỉ lồng
  `ClipGroup` (trần `MAX_CLIP_DEPTH` = 16, không đổi), không dùng segment hay viewport, nên phép kẹp không bao giờ xảy ra.

## Kiểm tra

Trên home1 qua `pm/tools/remote-check.sh` (xem báo cáo của WP về lệnh và kết quả):
`cargo fmt --check && cargo clippy --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc
--workspace --no-deps --locked && cargo build --examples --locked && cargo test --workspace --locked && python3
tools/check_boundaries.py --root . && python3 -m unittest discover -s tools -p test_*.py && python3 tools/generate_codemap.py
--check`.

## Chưa làm

- Issue #47 còn mục "đo không suy giảm (rebuild/paint)": WP này không chạy bench. Lập luận: đường nóng duy nhất đổi
  (`paint_icon`) chép đúng các byte như trước (trường `Option<Arc<_>>` là `None`); phần engine đổi (vd. `push` tính độ sâu
  lồng) chưa đo từ phía macon-ui.
