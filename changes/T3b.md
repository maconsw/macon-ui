# T3b: dùng builder `with_*` của TextStyle

Chỉ đổi tên chỗ gọi trong macon-ui; không đổi API công khai, hành vi, `Cargo.toml`, `Cargo.lock` hay rev engine (vẫn `ca8b31a`).

- `TextStyle::family(..)` -> `with_family(..)`, `TextStyle::wrapped(..)` -> `with_max_width(..)`
  (src: `icons.rs`, `layouts.rs`, `styles.rs`, `themes.rs`, `testing/mod.rs`, `widgets/label.rs`; tests: `engine_contract.rs`, `layout.rs`).
- Không có `#[allow(deprecated)]` nào để gỡ; không có chỗ gọi trong examples, benches hay docs.
- Lưu ý: ở rev `ca8b31a` engine đã có `with_family`/`with_max_width`, nhưng `family()`/`wrapped()` chưa gắn `#[deprecated]`
  (engine ghi sẽ gắn ở bước phá API). Sau khi bump engine sang bản có `#[deprecated]` thì macon-ui không phát sinh cảnh báo.
