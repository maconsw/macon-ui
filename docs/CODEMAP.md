# CODEMAP: macon-ui

<!-- Sinh tự động bởi `tools/generate_codemap.py` cùng `docs/CODEMAP.json`: KHÔNG sửa tay. Sinh lại: `python tools/generate_codemap.py`; `--check` báo lệch nếu một trong hai tệp lệch mã. -->

Macon UI: API công khai và thư viện component. Ứng dụng chỉ cần `cargo add macon-ui`.

## Số liệu và giới hạn

Số liệu: 25 module cấp cao, 56 tệp nguồn, 10 widget, 7 seam (trait), 427 `#[test]` trong `src/`, 44 tệp test tích hợp (937 `#[test]`, 1 không ghép được), 5 ví dụ, 0 tệp thiếu `//!`.

Giới hạn đã biết của bản đồ (đọc trước khi dựa vào nó):

- quét văn bản, không phải parser Rust: mục, đường dẫn và `impl` do macro sinh không thấy (trừ `$crate::x` viết sẵn);
- `cfg` khác `#[cfg(test)]` không được đánh giá: mục `#[cfg(not(test))]` và mục theo feature đều tính là production;
- `impl` lồng trong hàm hay `mod { }` (kể cả `mod tests { }`) không được liệt kê, trừ `impl` trực tiếp trong thân module nội tuyến cấp cao `mod m { }` ở `lib.rs`; không xét hiển thị của kiểu khi liệt kê phương thức;
- phụ thuộc: `use crate::x::*` tính là cạnh tới `x`; bí danh có hiệu lực cả tệp; đi qua `crate::engine` (re-export của `macon_engine`) không phải cạnh;
- test: chỉ đếm dòng bắt đầu bằng `#[test]` (không `#[tokio::test]`, không `#[test]` viết sau mã cùng dòng); test tích hợp ghép theo import chỉ cho biết có dùng, không phải bao phủ; `tests/<d>/main.rs` đếm mọi `*.rs` dưới `tests/<d>/`;
- widget: chỉ module con TRỰC TIẾP của `widgets`; import qua tên re-export (`macon_ui::widgets::Tabs`) hay bí danh `use macon_ui::widgets as w` không ghép được với widget (vẫn ghép với module `widgets`);
- seam: chỉ `trait` khai báo `pub`/`pub(..)` cấp tệp; nơi cài đặt ghép theo TÊN cuối của trait (trait cùng tên ở crate khác bị tính nhầm), chỉ `impl` cấp tệp; phương thức là `fn` trực tiếp trong thân trait;
- nhãn `planned` không dùng: mã chưa có quy ước TODO/ADR liên kết để suy ra;
- ghi: nguyên tử theo từng tệp, không nguyên tử giữa hai tệp và không có khoá; hai lượt ghi đồng thời vào cùng đích có thể để cặp lệch: chạy một lượt tại một thời điểm; `--check` phát hiện lệch (so hai tệp trên đĩa, không so commit).

Nguồn: cây module của `crates/macon-ui/src` (theo `mod x;` từ `lib.rs`: `foo.rs` cùng thư mục `foo/`, `foo/mod.rs`, tệp nạp bằng `#[path]`), `crates/macon-ui/tests/*.rs` (và `tests/<d>/main.rs`) và `crates/macon-ui/examples/`; không gồm `target/`, mã của engine hay dependency ngoài. Đường dẫn tương đối thư mục crate.

Cách đọc:

- Nhãn: tệp, mục hay phương thức không ghi nhãn là `production`; `test-only` là phạm vi của `cfg(test)`: mục sau `#[cfg(test)]`, thân khối có `#![cfg(test)]` ở đầu khối, cả tệp khi `#![cfg(test)]` ở đầu tệp, và mọi tệp con của module khai báo trong các phạm vi đó; tệp nạp ở nhiều module có mặt ở từng module, nhãn theo ngữ cảnh nạp của module đó; `experimental` là `#[doc(hidden)]` hoặc dòng `//! Trạng thái: experimental` đầu tệp.
- API: mục `pub` cấp tệp gốc của module (module nội bộ: mọi `pub(..)`) và lá `pub use`, kèm dòng (`L12`).
- Phương thức: `impl Type` liệt kê phương thức hiển thị như API; `impl Trait for Type` liệt kê mọi `fn`. Chỉ khối `impl` cấp tệp trong tệp không phải test-only (với module nội tuyến `mod m { }` ở `lib.rs`: khối `impl` trực tiếp trong thân khối).
- Phụ thuộc: cạnh `a -> b` khi mã không phải test của `a` nhắc tới `b` qua `crate::b` (cả trong biểu thức), nhóm `use crate::{..}`, `super::`/`self::`, bí danh `use .. as x`, tên re-export ở `lib.rs`, `$crate::b`, `pub use`. `tools/check_boundaries.py` kiểm đồ thị này không có vòng và mọi cạnh đi xuống theo bảng tầng `MODULE_LAYERS` (cùng bộ quét, chế độ bảo thủ).
- Test đơn vị: số `#[test]` trong mọi tệp của module (kể cả test-only), và của từng tệp (`[n test]`); test tích hợp ghép theo tên tệp hoặc theo import `macon_ui::x`.
- Seam: trait của crate (điểm nối giữa các phần, vd. `UiHost` giữa app và môi trường chạy) kèm `fn` của trait và mọi `impl Trait for Type` cấp tệp. Điểm nối để thêm widget (biến thể `ElementKind` và các nhánh `match`) mô tả ở tài liệu module `widgets`.
- Widget: module con của `widgets`, cùng các trường như module; test tích hợp ghép theo tên widget hoặc import `macon_ui::widgets::x`.

## Dữ liệu máy đọc (`docs/CODEMAP.json`)

Sinh cùng lúc và từ cùng mô hình dữ liệu với tệp này; khoá sắp xếp, LF, không dấu thời gian. `schema_version` 1 (schema của macon-ui, khác bản của macon-engine ở các khoá đánh dấu *):

- gốc: `schema_version` (int), `crate`, `doc` (str), `crate_api`* (list: mục `pub` ở gốc `lib.rs`, như `api[]` của module), `modules` (list), `widgets`* (list), `seams`* (list), `examples`* (list), `missing_docs` (list str), `unmatched_integration_tests` (list `{file, tests}`), `src_tests`* (int: số `#[test]` trong mọi tệp `.rs` dưới `src/`, mỗi tệp một lần, gồm `lib.rs`).
- `modules[]`: `name`, `visibility` (`pub` | `private` | `undeclared`), `doc` (đoạn đầu `//!` của tệp gốc, rỗng nếu thiếu), `root` (tệp gốc), `files[]` `{path, class, doc, declared, tests* (int)}`, `api[]` `{kind, name, path, line, class, vis}`, `methods[]` `{impl (inherent | trait), type, trait (str | null), path, line, class, methods[] {name, line, class, vis}}`, `reexported_at_crate_root` (list str), `depends_on`, `used_by` (list str), `tests` `{unit (int), integration[] {file, tests, match (name | import)}}`.
- `widgets[]`*: `name`, `visibility`, `doc`, `root`, `files[]`, `api[]`, `methods[]`, `tests` (như `modules[]`).
- `seams[]`*: `{name, module (module cấp cao, rỗng nếu ở lib.rs), path, line, class, vis, methods[] {name, line}, implementors[] {type, path, line, class}}`.
- `examples[]`*: `{file, doc, modules (list str), widgets (list str)}`.
- `class`: `production` | `test-only` | `experimental`. Bỏ hay đổi kiểu một khoá thì tăng `schema_version`.

## Mục lục

- [Gốc crate](#gốc-crate-librs): mục `pub` của `lib.rs`
- [Seam](#seam): trait của crate và nơi cài đặt
- [`app`](#app): `pub mod`
- [`callback`](#callback): `pub mod`
- [`capture`](#capture): `pub mod`
- [`components`](#components): `pub mod`
- [`dispatch`](#dispatch): `mod` (nội bộ)
- [`host`](#host): `mod` (nội bộ)
- [`icons`](#icons): `pub mod`
- [`id`](#id): `pub mod`
- [`invalidation`](#invalidation): `pub mod`
- [`invalidation_model`](#invalidation_model): `mod` (nội bộ)
- [`keyboard`](#keyboard): `mod` (nội bộ)
- [`layout_types`](#layout_types): `mod` (nội bộ)
- [`layouts`](#layouts): `pub mod`
- [`paint`](#paint): `pub mod`
- [`painter`](#painter): `mod` (nội bộ)
- [`retained`](#retained): `mod` (nội bộ)
- [`retained_model`](#retained_model): `mod` (nội bộ)
- [`runtime`](#runtime): `pub mod`
- [`shortcuts`](#shortcuts): `pub mod`
- [`styles`](#styles): `pub mod`
- [`testing`](#testing): `pub mod`
- [`text_edit`](#text_edit): `pub mod`
- [`themes`](#themes): `pub mod`
- [`widget_state`](#widget_state): `mod` (nội bộ)
- [`widgets`](#widgets): `pub mod`
- [`widgets::button`](#widgetsbutton): widget, `pub mod`
- [`widgets::canvas`](#widgetscanvas): widget, `pub mod`
- [`widgets::label`](#widgetslabel): widget, `pub mod`
- [`widgets::list`](#widgetslist): widget, `pub mod`
- [`widgets::modal`](#widgetsmodal): widget, `pub mod`
- [`widgets::panel`](#widgetspanel): widget, `pub mod`
- [`widgets::scroll`](#widgetsscroll): widget, `pub mod`
- [`widgets::tabs`](#widgetstabs): widget, `pub mod`
- [`widgets::text_area`](#widgetstext_area): widget, `pub mod`
- [`widgets::text_input`](#widgetstext_input): widget, `pub mod`
- [Ví dụ](#ví-dụ-examples): `examples/`

## Thiếu tài liệu module

Tệp được kiểm: mọi tệp của các module dưới `src/`. Ngoại lệ (không kiểm): tệp tên `tests.rs` (test đơn vị; `//!` là quy ước, không bị lint ép) và tệp ngoài `src/` nạp bằng `#[path]`.

Không thiếu `//!` trong các tệp được kiểm.

## Gốc crate (`lib.rs`)

- API (mục `pub` cấp tệp gốc `src/lib.rs`):
  - mod: `app` L5, `callback` L6, `capture` L7, `components` L8, `icons` L11, `id` L12, `invalidation` L13, `layouts` L18, `paint` L19, `runtime` L24, `shortcuts` L25, `styles` L26, `testing` L27, `text_edit` L28, `themes` L29, `widgets` L31
  - `pub use`: `engine` L34

## Seam

- `CaretMetrics` (`host`, `src/host.rs:31`, `pub`)
  - `fn`: `caret_positions` L37
  - Cài đặt: `Widths` (`src/widgets/text_area/tests.rs:53`) (test-only), `Shifting` (`src/widgets/text_area/tests.rs:445`) (test-only), `MeasureCaret` (`src/widgets/text_input.rs:293`), `CachedMeasureCaret` (`src/widgets/text_input.rs:421`), `Metrics` (`src/widgets/text_input/props.rs:184`) (test-only)
- `ClickTimers` (`widget_state`, `src/widget_state/canvas.rs:166`, `pub(crate)`)
  - `fn`: `cancel` L168, `arm` L170
  - Cài đặt: `HostClickTimers` (`src/dispatch.rs:1651`), `RetiredTimers` (`src/widget_state/canvas.rs:176`), `NoTimers` (`src/widget_state/canvas.rs:189`)
- `RowHost` (`widgets`, `src/widgets/list.rs:514`, `pub(crate)`)
  - `fn`: `caret_stops` L516, `text_width` L518
  - Cài đặt: `HostRows` (`src/app.rs:458`)
- `RowMeasure` (`widgets`, `src/widgets/list.rs:902`, `pub(crate)`)
  - `fn`: `with_stops` L904, `run_width` L913, `head_width` L917
  - Cài đặt: `Measuring` (`src/widgets/list.rs:927`), `Reading` (`src/widgets/list.rs:951`)
- `TextMeasure` (`host`, `src/host.rs:20`, `pub`)
  - `fn`: `measure` L22
  - Cài đặt: `HostMeasure` (`src/app.rs:424`), `Context` (`src/host.rs:133`), `UiHost + '_` (`src/host.rs:141`), `TextSystem` (`src/host.rs:147`), `FixedAdvanceMeasure` (`src/layouts.rs:95`), `FakeHost` (`src/testing/host.rs:218`)
- `Ui` (`runtime`, `src/runtime.rs:312`, `pub`)
  - `fn`: `update` L317, `view` L320, `theme` L323, `on_message` L328, `on_key` L344, `on_platform_event` L360
  - Cài đặt: `App` (`src/app/timer_model.rs:119`) (test-only), `App` (`src/invalidation_model.rs:417`) (test-only), `Flaky` (`src/invalidation_model.rs:1854`) (test-only), `WindowCanvas` (`src/invalidation_model.rs:2326`) (test-only), `Field` (`src/invalidation_model.rs:2404`) (test-only), `FieldCanvas` (`src/invalidation_model.rs:2514`) (test-only), `Note` (`src/invalidation_model.rs:2644`) (test-only), `SpecApp` (`src/retained_model.rs:671`) (test-only), `TestApp` (`src/widgets/tabs/model_tests.rs:240`) (test-only), `Doc` (`src/widgets/text_area/tests.rs:363`) (test-only)
- `UiHost` (`host`, `src/host.rs:45`, `pub`)
  - `fn`: `measure_text` L47, `request_redraw` L49, `request_redraw_after` L51, `set_timer_after` L53, `cancel_timer` L61, `set_redraw_mode` L63, `draw` L65, `set_cursor` L67, `set_ime_cursor_area` L70, `proxy` L72, `exit` L74, `text_generation` L81, `caret_metrics` L89
  - Cài đặt: `RaceHost` (`src/app/timer_model.rs:241`) (test-only), `Context` (`src/host.rs:94`), `FakeHost` (`src/testing/host.rs:224`)

## app

- Hiển thị: `pub mod`
- Trách nhiệm: Cầu nối giữa lớp UI và vòng lặp của engine.
- Tệp:
  - `src/app.rs` [7 test]: (gốc module, mô tả ở trên)
  - `src/app/timer_model.rs` (test-only) [2 test]: Mô hình ngẫu nhiên của hẹn giờ nội bộ (Codex u8b-r9 #1): đóng lớp lỗi "huỷ hẹn nội bộ không được xác nhận rồi `Timer` của nó lọt tới app" bằng **một** mô hình tham chiếu, thay vì từng ví dụ.
- API (mục `pub` cấp tệp gốc `src/app.rs`):
  - struct: `UiApp` L600, `UiFrameStats` L296
  - enum: `UiError` L231
  - fn: `run` L1823
  - `pub use`: `UiCx` L59, `UiHost` L58
- Phương thức (`impl Type`):
  - `UiCx` (`src/app.rs:65`): `request_redraw` L68, `request_redraw_after` L75, `set_timer_after` L81, `cancel_timer` L86, `invalidate` L91, `proxy` L96, `exit` L101, `scale_factor` L106, `viewport` L111, `focused` L119, `event_target` L129, `focus` L150, `focus_next` L172, `focus_prev` L177, `scroll_into_view` L201, `blur` L209, `set_ime_cursor_area` L218
  - `UiApp` (`src/app.rs:691`): `new` L697, `with_draw` L738, `with_focus_escape` L747, `app` L753, `app_mut` L759, `into_app` L788, `runtime` L793, `layout` L798, `click_count` L804, `interactive_ids` L812, `view_count` L824, `frame_stats` L830, `last_error` L866, `settle_error` L874, `handle` L880, `post` L1198
- `impl Trait for Type`:
  - `fmt::Display for UiError` (`src/app.rs:247`): `fmt`
  - `std::error::Error for UiError` (`src/app.rs:262`): `source`
  - `From<ReconcileError> for UiError` (`src/app.rs:273`): `from`
  - `From<LayoutError> for UiError` (`src/app.rs:279`): `from`
  - `From<PaintError> for UiError` (`src/app.rs:285`): `from`
  - `TextMeasure for HostMeasure` (`src/app.rs:424`): `measure`
  - `list::RowHost for HostRows` (`src/app.rs:458`): `caret_stops`, `text_width`
  - `fmt::Debug for UiApp` (`src/app.rs:677`): `fmt`
  - `App for UiApp` (`src/app.rs:1811`): `event`
- Phụ thuộc: `components`, `dispatch`, `host`, `id`, `invalidation`, `layouts`, `paint`, `runtime`, `shortcuts`, `themes`, `widget_state`, `widgets`
- Được dùng bởi: `testing`
- Test đơn vị trong module (`#[test]`): 9
- Test tích hợp (`tests/`):
  - `app.rs` (theo tên; 31 test)
  - `app_headless.rs` (theo tên; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `dispatch.rs` (theo import; 99 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 72 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)

## callback

- Hiển thị: `pub mod`
- Trách nhiệm: Closure có thể nhân bản và so sánh, để cây mô tả [`Element`](crate::components::Element) vẫn `Clone + PartialEq + Debug + Send + Sync` khi widget cần mang theo một hàm (ví dụ `on_change`).
- Tệp: `src/callback.rs`
- API (mục `pub` cấp tệp gốc `src/callback.rs`):
  - struct: `Callback` L15
- Phương thức (`impl Type`):
  - `Callback` (`src/callback.rs:17`): `new` L19, `call` L24
- `impl Trait for Type`:
  - `Clone for Callback` (`src/callback.rs:29`): `clone`
  - `PartialEq for Callback` (`src/callback.rs:35`): `eq`
  - `fmt::Debug for Callback` (`src/callback.rs:41`): `fmt`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `components`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `skel.rs` (theo import; 37 test)

## capture

- Hiển thị: `pub mod`
- Trách nhiệm: Quy tắc pointer capture (experimental): kiểu dữ liệu và hàm thuần; `dispatch` nối vào sự kiện con trỏ.
- Tệp: `src/capture.rs`
- API (mục `pub` cấp tệp gốc `src/capture.rs`):
  - struct: `PointerCapture` L44
  - enum: `CaptureError` L24
- Phương thức (`impl Type`):
  - `PointerCapture` (`src/capture.rs:48`): `new` L50, `owner` L55, `begin` L63, `release` L77, `widgets_removed` L87, `window_focus_lost` L95, `press_while_captured` L101, `pointer_left` L107
- `impl Trait for Type`:
  - `fmt::Display for CaptureError` (`src/capture.rs:32`): `fmt`
  - `std::error::Error for CaptureError` (`src/capture.rs:40`): (không có `fn`)
- Phụ thuộc: `id`
- Được dùng bởi: `runtime`
- Test đơn vị trong module (`#[test]`): 13
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## components

- Hiển thị: `pub mod`
- Trách nhiệm: Component library: Text, Button, Input, Checkbox, ScrollView... Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...). Typed style API, design tokens (màu, typography, spacing, radius). Theme Light/Dark. Bộ icon.
- Tệp:
  - `src/components.rs` [10 test]: (gốc module, mô tả ở trên)
  - `src/components/kinds.rs`: Kiểu mô tả của các widget là dữ liệu của [`ElementKind`](crate::components::ElementKind): struct, builder và phương thức thuần trên mô tả. Đo, vẽ, hit-test và xử lý sự kiện ở `crate::widgets::<tên>`, nơi cũng re-export kiểu mô tả ở đường dẫn công khai của nó.
  - `src/components/kinds/canvas.rs`: [`Canvas`], [`CanvasPaint`], [`CanvasEvent`]: mô tả của canvas, đầu vào của painter và sự kiện tới bộ nhận. [`Canvas`] là dữ liệu của `ElementKind::Canvas`. Đường dẫn công khai là `macon_ui::widgets::canvas::..`; hợp đồng của painter và đường đi của sự kiện ở tài liệu module đó.
  - `src/components/kinds/list.rs`: [`ListEntry`], [`ListItem`], [`ListHeader`]: hàng của danh sách, dữ liệu của `ElementKind::ListEntry`, cùng tên loại của node `list` và của hàng. Đường dẫn công khai là `macon_ui::widgets::list::..`; nhóm (`ListSection`, `ListView`) ở đó.
  - `src/components/kinds/modal.rs`: [`Placement`]: vị trí nội dung của `Modal`, dữ liệu của `ElementKind::Modal`. Đường dẫn công khai là `macon_ui::widgets::modal::Placement`.
  - `src/components/kinds/tabs.rs`: [`TabBar`], [`Tab`], [`StatusBadge`]: mô tả của thanh tab, dữ liệu của `ElementKind::TabBar`. Đường dẫn công khai là `macon_ui::widgets::tabs::..`; hình học, hit-test và phím của `TabBar` cài ở đó.
  - `src/components/kinds/text_area.rs`: [`TextArea`] cùng [`Wrap`] và các giá trị mặc định: mô tả của ô soạn nhiều dòng, dữ liệu của `ElementKind::TextArea`. Đường dẫn công khai là `macon_ui::widgets::text_area::..`.
  - `src/components/kinds/text_input.rs`: [`TextInput`]: mô tả của ô nhập một dòng, dữ liệu của `ElementKind::TextInput`. Đường dẫn công khai là `macon_ui::widgets::text_input::TextInput`.
- API (mục `pub` cấp tệp gốc `src/components.rs`):
  - struct: `Element` L329, `InteractionProps` L315, `KeyCapture` L193, `StyleProps` L79
  - enum: `BorderRole` L49, `ElementKind` L107, `SurfaceRole` L30, `Tone` L62
  - `pub use`: `TextRole` L23
- Phương thức (`impl Type`):
  - `ElementKind` (`src/components.rs:161`): `tag` L163
  - `KeyCapture` (`src/components.rs:208`): `with_tab` L231, `with_escape` L238, `with_arrows` L245, `with_enter` L252, `with_page_keys` L259, `with_home_end` L266, `holds` L273
  - `Element` (`src/components.rs:340`): `new` L342, `label` L362, `button` L367, `panel` L377, `row` L384, `column` L389, `stack` L394, `scroll_view` L410, `with_key` L416, `with_child` L423, `key` L429, `kind` L434, `tag` L439, `children` L444, `width` L450, `height` L457, `fill` L467, `padding` L476, `gap` L484, `align` L491, `justify` L498, `min_size` L505, `max_size` L512, `layout_props` L525, `focusable` L540, `key_capture` L547, `cursor_icon` L555, `interaction_props` L561, `text_role` L601, `color` L608, `surface` L615, `border` L622, `radius` L629, `tone` L636, `wrap` L643, `disabled` L651, `style_props` L664
  - `Canvas` (`src/components/kinds/canvas.rs:155`): `new` L158, `on_event` L173, `focusable` L184, `key_capture` L193, `ime_cursor_area` L201, `cursor` L209, `paint_key` L218
  - `ListItem` (`src/components/kinds/list.rs:37`): `new` L39, `secondary` L54, `leading` L61, `trailing` L68, `selected` L75, `on_activate` L82
  - `ListEntry` (`src/components/kinds/list.rs:118`): `key` L120
  - `StatusBadge` (`src/components/kinds/tabs.rs:34`): `new` L36, `text` L47
  - `Tab` (`src/components/kinds/tabs.rs:70`): `new` L72, `status` L84, `closable` L91
  - `TabBar` (`src/components/kinds/tabs.rs:109`): `new` L111, `selected` L124, `tab_width` L135, `tabs` L142, `selected_key` L148, `selected_index` L156
  - `TextArea` (`src/components/kinds/text_area.rs:49`): `new` L52, `placeholder` L71, `wrap` L82, `rows` L90, `on_submit` L99, `max_bytes` L108, `value` L114
  - `TextInput` (`src/components/kinds/text_input.rs:22`): `new` L26, `placeholder` L46, `on_submit` L58, `on_cancel` L66, `max_len` L74, `value` L80
- `impl Trait for Type`:
  - `PartialEq for PaintFn` (`src/components/kinds/canvas.rs:122`): `eq`
  - `fmt::Debug for PaintFn` (`src/components/kinds/canvas.rs:128`): `fmt`
- Phụ thuộc: `callback`, `icons`, `id`, `layout_types`, `text_edit`, `themes`
- Được dùng bởi: `app`, `dispatch`, `invalidation`, `layouts`, `paint`, `painter`, `runtime`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 10
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 31 test)
  - `app_headless.rs` (theo import; 2 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `dispatch.rs` (theo import; 99 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 1 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 48 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 72 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)

## dispatch

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Chuyển sự kiện input vào cây widget: hit-test, hover/press/click, pointer capture, focus, phím.
- Tệp: `src/dispatch.rs`
- API (mục `pub` cấp tệp gốc `src/dispatch.rs`):
  - struct: `Env` L1098, `InputIndex` L520, `InputNode` L424, `InputState` L919, `PendingSizes` L3048, `Routed` L1115, `UiTimers` L1590
  - enum: `Behavior` L348, `CanvasInput` L1182, `PointerTo` L1197
  - fn: `apply_focus` L1213, `apply_focus_visible` L1228, `area_frames` L3545, `canvas_ime` L3163, `commit_hover` L1875, `deliver_input` L3264, `event_started` L1067, `focused_text_input` L3388, `frame_committed` L2125, `host_replaced` L1034, `ime_to_focused` L2876, `key_handled_by_app` L2663, `key_pressed` L2681, `key_released` L2849, `key_target_in_scope` L2756, `next_transition` L3103, `pointer_button` L1525, `pointer_left` L1516, `pointer_moved` L1502, `report_ime_area` L3215, `scroll` L2266, `settle_active` L2193, `settle_capture` L2099, `settle_focus` L1246, `settle_overlays` L1312, `settle_tabs` L2025, `sync_pointer` L1438, `sync_pointer_position` L1084, `sync_text_values` L3480, `take_canvas_input` L3231, `text_area_of` L3353, `text_frames` L3506, `text_input` L2864, `text_input_event` L3406, `text_input_of` L3334, `transitions_pending` L3195, `window_focus_lost` L2082
  - const: `DOUBLE_CLICK` L336
- Phương thức (`impl Type`):
  - `InputIndex` (`src/dispatch.rs:548`): `build` L551
  - `InputIndex` (`src/dispatch.rs:715`): `list_rows` L737, `parent_slot` L742, `node` L747, `hit` L808, `interactive_ids` L828, `effective_hit_rect` L840
  - `InputState` (`src/dispatch.rs:1058`): `modifiers_changed` L1060
  - `UiTimers` (`src/dispatch.rs:1595`): `cancel` L1598, `cancel_click` L1605, `arm_click` L1612, `take_cancelled` L1617, `take_click` L1622, `clear` L1627, `click_len` L1634 (test-only), `cancelled` L1640 (test-only)
  - `PendingSizes` (`src/dispatch.rs:3053`): `new` L3054
- `impl Trait for Type`:
  - `Default for InputIndex` (`src/dispatch.rs:535`): `default`
  - `Default for InputState` (`src/dispatch.rs:1040`): `default`
  - `ClickTimers for HostClickTimers` (`src/dispatch.rs:1651`): `cancel`, `arm`
- Phụ thuộc: `components`, `host`, `id`, `keyboard`, `layout_types`, `layouts`, `painter`, `runtime`, `shortcuts`, `text_edit`, `themes`, `widget_state`, `widgets`
- Được dùng bởi: `app`
- Test đơn vị trong module (`#[test]`): 8
- Test tích hợp (`tests/`):
  - `dispatch.rs` (theo tên; 99 test)

## host

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Cổng ra môi trường chạy: [`UiHost`] (đo chữ, hẹn giờ, vẽ, con trỏ, IME) cùng hai trait đo chữ nó cần ([`TextMeasure`], [`CaretMetrics`]), và cài đặt cho `Context`, `TextSystem` của engine. Module lá: chỉ phụ thuộc engine.
- Tệp: `src/host.rs`
- API (mục `pub` cấp tệp gốc `src/host.rs`):
  - trait: `CaretMetrics` L31, `TextMeasure` L20, `UiHost` L45
- `impl Trait for Type`:
  - `UiHost for Context` (`src/host.rs:94`): `measure_text`, `request_redraw`, `request_redraw_after`, `set_timer_after`, `cancel_timer`, `set_redraw_mode`, `draw`, `set_cursor`, `set_ime_cursor_area`, `proxy`, `exit`, `text_generation`
  - `TextMeasure for Context` (`src/host.rs:133`): `measure`
  - `TextMeasure for UiHost + '_` (`src/host.rs:141`): `measure`
  - `TextMeasure for TextSystem` (`src/host.rs:147`): `measure`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `app`, `dispatch`, `icons`, `layouts`, `runtime`, `widgets`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## icons

- Hiển thị: `pub mod`
- Trách nhiệm: Bộ icon tạm (experimental): mỗi icon là một ký tự Unicode hoặc vài hình chữ nhật, vẽ vào `DisplayList`.
- Tệp: `src/icons.rs`
- API (mục `pub` cấp tệp gốc `src/icons.rs`): (không có)
- Phương thức (`impl Type`):
  - `Icon` (`src/icons.rs:115`): `glyph` L118, `label` L137, `paint` L158, `paint_scaled` L176
- Phụ thuộc: `host`, `layout_types`, `themes`
- Được dùng bởi: `components`, `widgets`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `icons.rs` (theo tên; 30 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `tabs.rs` (theo import; 57 test)

## id

- Hiển thị: `pub mod`
- Trách nhiệm: Định danh widget ổn định (experimental).
- Tệp: `src/id.rs`
- API (mục `pub` cấp tệp gốc `src/id.rs`):
  - struct: `Key` L11, `WidgetId` L52
  - enum: `Segment` L39
- Phương thức (`impl Type`):
  - `Key` (`src/id.rs:13`): `new` L15, `as_str` L20
  - `WidgetId` (`src/id.rs:56`): `root` L58, `keyed_child` L64, `positional_child` L70, `from_keys` L77, `path` L94, `depth` L99, `is_root` L104, `parent` L109, `is_descendant_of` L117
- `impl Trait for Type`:
  - `From<&str> for Key` (`src/id.rs:25`): `from`
  - `From<String> for Key` (`src/id.rs:31`): `from`
  - `fmt::Display for WidgetId` (`src/id.rs:122`): `fmt`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `app`, `capture`, `components`, `dispatch`, `keyboard`, `layouts`, `paint`, `painter`, `retained`, `runtime`, `testing`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 8
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 31 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `dispatch.rs` (theo import; 99 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 48 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `scroll.rs` (theo import; 72 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)

## invalidation

- Hiển thị: `pub mod`
- Trách nhiệm: Hợp đồng Invalidation của retained UI (experimental; ADR 0017 QĐ-1, QĐ-2, QĐ-3 phần quy tắc, QĐ-6).
- Tệp: `src/invalidation.rs`
- API (mục `pub` cấp tệp gốc `src/invalidation.rs`):
  - struct: `Invalidation` L216, `InvalidationCounts` L307
- Phương thức (`impl Type`):
  - `Invalidation` (`src/invalidation.rs:218`): `union` L233, `contains` L239, `intersects` L245, `is_empty` L251
- `impl Trait for Type`:
  - `BitOr for Invalidation` (`src/invalidation.rs:256`): `bitor`
  - `BitOrAssign for Invalidation` (`src/invalidation.rs:264`): `bitor_assign`
  - `fmt::Debug for Invalidation` (`src/invalidation.rs:270`): `fmt`
- Phụ thuộc: `components`, `layout_types`, `widget_state`
- Được dùng bởi: `app`, `runtime`
- Test đơn vị trong module (`#[test]`): 22
- Test tích hợp (`tests/`):
  - `invalidation_counts.rs` (theo tên; 1 test)

## invalidation_model

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Test của bit invalidation sinh trong dựng lại (U-R2; ADR 0017 QĐ-2, QĐ-5 (A)); chỉ biên dịch khi test.
- Tệp: `src/invalidation_model.rs` (test-only)
- API (mục `pub` cấp tệp gốc `src/invalidation_model.rs`): (không có)
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: (không module nào trong crate)
- Test đơn vị trong module (`#[test]`): 23
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## keyboard

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Máy trạng thái bàn phím của lớp UI: phím đang giữ đi đâu, `TextInput` kế tiếp thuộc lần nhấn nào, và yêu cầu focus đang chờ.
- Tệp: `src/keyboard.rs`
- API (mục `pub` cấp tệp gốc `src/keyboard.rs`):
  - struct: `FocusIndex` L332, `Keyboard` L176, `PendingFocus` L153
  - enum: `KeyDest` L95
- Phương thức (`impl Type`):
  - `PendingFocus` (`src/keyboard.rs:157`): `request` L159, `cancel` L164, `take` L169
  - `Keyboard` (`src/keyboard.rs:185`): `pressed` L201, `route_of` L228, `repeated` L235, `released` L251, `take_text` L268, `expire_text` L273, `frame_committed` L283, `window_focus_lost` L300
  - `FocusIndex` (`src/keyboard.rs:336`): `new` L338, `order` L343 (test-only), `contains` L347, `step` L353, `skip_subtree` L369
- Phụ thuộc: `id`
- Được dùng bởi: `dispatch`, `runtime`
- Test đơn vị trong module (`#[test]`): 16
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## layout_types

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Kiểu thuộc tính layout ([`Length`], [`Insets`], [`Align`], [`Justify`], [`LayoutProps`]), trần kích thước [`MAX_DIMENSION`] và phép giao hình chữ nhật [`intersect`]: module lá, mọi tầng dùng được.
- Tệp: `src/layout_types.rs`
- API (mục `pub` cấp tệp gốc `src/layout_types.rs`):
  - struct: `Insets` L28, `LayoutProps` L109
  - enum: `Align` L77, `Justify` L92, `Length` L16
  - fn: `intersect` L167, `sane` L151
  - const: `MAX_DIMENSION` L147
- Phương thức (`impl Type`):
  - `Insets` (`src/layout_types.rs:39`): `all` L44, `symmetric` L49, `new` L54, `horizontal` L64, `vertical` L69
- `impl Trait for Type`:
  - `Default for LayoutProps` (`src/layout_types.rs:128`): `default`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `components`, `dispatch`, `icons`, `invalidation`, `layouts`, `painter`, `styles`, `widgets`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## layouts

- Hiển thị: `pub mod`
- Trách nhiệm: Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
- Tệp: `src/layouts.rs`
- API (mục `pub` cấp tệp gốc `src/layouts.rs`):
  - struct: `FixedAdvanceMeasure` L39, `LayoutInput` L303, `LayoutNode` L213, `LayoutTree` L262, `ScrollInfo` L135
  - enum: `LayoutError` L326
  - fn: `layout` L862, `snap_to_pixel` L363
  - `pub use`: `Align` L19, `Insets` L19, `Justify` L19, `LayoutProps` L19, `Length` L19, `MAX_DIMENSION` L19, `TextMeasure` L18
- Phương thức (`impl Type`):
  - `FixedAdvanceMeasure` (`src/layouts.rs:43`): `new` L45
  - `LayoutNode` (`src/layouts.rs:239`): `new` L243
  - `LayoutTree` (`src/layouts.rs:267`): `from_nodes` L270, `nodes` L280, `get` L285, `len` L290, `is_empty` L295
  - `LayoutInput` (`src/layouts.rs:312`): `new` L314
- `impl Trait for Type`:
  - `Default for FixedAdvanceMeasure` (`src/layouts.rs:50`): `default`
  - `TextMeasure for FixedAdvanceMeasure` (`src/layouts.rs:95`): `measure`
  - `fmt::Display for LayoutError` (`src/layouts.rs:333`): `fmt`
  - `std::error::Error for LayoutError` (`src/layouts.rs:346`): `source`
  - `From<ReconcileError> for LayoutError` (`src/layouts.rs:355`): `from`
- Phụ thuộc: `components`, `host`, `id`, `layout_types`, `runtime`, `themes`
- Được dùng bởi: `app`, `dispatch`, `paint`, `painter`, `testing`, `widgets`
- Test đơn vị trong module (`#[test]`): 19
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 31 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `dispatch.rs` (theo import; 99 test)
  - `hit_audit_model.rs` (theo import; 1 test)
  - `icons.rs` (theo import; 30 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 48 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `scroll.rs` (theo import; 72 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)

## paint

- Hiển thị: `pub mod`
- Trách nhiệm: Vẽ cây phần tử đã có layout thành [`DisplayList`] của engine (U4: Panel, Label, Button).
- Tệp: `src/paint.rs`
- API (mục `pub` cấp tệp gốc `src/paint.rs`):
  - struct: `PaintInput` L60
  - fn: `paint` L174
  - `pub use`: `PaintError` L55
- Phương thức (`impl Type`):
  - `PaintInput` (`src/paint.rs:87`): `new` L89, `with_focused` L136, `with_window_focused` L143, `with_text_generation` L150
- Phụ thuộc: `components`, `id`, `layouts`, `painter`, `runtime`, `themes`, `widgets`
- Được dùng bởi: `app`
- Test đơn vị trong module (`#[test]`): 2
- Test tích hợp (`tests/`):
  - `paint.rs` (theo tên; 48 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `canvas.rs` (theo import; 53 test)
  - `scroll.rs` (theo import; 72 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)

## painter

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Primitive vẽ dùng chung: bộ gom lệnh [`Painter`], ngữ cảnh của một nút [`NodeCtx`], lỗi [`PaintError`] và các hàm tiện ích (điều kiện thấy được, hộp vòng focus, bo góc, alpha). Mọi hàm vẽ của `widgets` nhận `Painter`; thứ tự vẽ, clip phẳng và lượt duyệt cây ở [`paint`](crate::paint).
- Tệp: `src/painter.rs`
- API (mục `pub` cấp tệp gốc `src/painter.rs`):
  - struct: `NodeCtx` L144, `PaintEnv` L157, `Painter` L166
  - enum: `PaintError` L22, `PaintPart` L51
  - type: `TracedCommand` L62 (test-only)
  - fn: `corner_radius` L126, `focus_ring_box` L87, `focus_ring_width` L77, `has_area` L100, `non_negative` L121, `overlaps` L113, `scale_alpha` L134, `visible` L72
- Phương thức (`impl Type`):
  - `Painter` (`src/painter.rs:180`): `new` L181, `traced` L196 (test-only), `set_owner` L206 (test-only), `set_owner` L211, `set_clip` L214, `snap` L219, `rect` L224, `text` L229, `clip_group` L235, `surface_color` L253, `is_opaque` L266, `border_of` L271, `text_color` L281, `backdrop_over` L287, `text_color_over` L293, `on_color_over` L303, `fade` L315, `finish` L323
- `impl Trait for Type`:
  - `fmt::Display for PaintError` (`src/painter.rs:31`): `fmt`
  - `std::error::Error for PaintError` (`src/painter.rs:45`): (không có `fn`)
- Phụ thuộc: `components`, `id`, `layout_types`, `layouts`, `themes`
- Được dùng bởi: `dispatch`, `paint`, `widgets`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## retained

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Cây giữ lại (retained) nội bộ: arena nút với định danh [`NodeId`] và khoá segment của một đời nút.
- Tệp: `src/retained.rs`
- API (mục `pub` cấp tệp gốc `src/retained.rs`):
  - struct: `Arena` L53, `NodeId` L26
  - enum: `SegmentRole` L187
  - fn: `segment_key` L230, `widget_hash` L208
- Phương thức (`impl Type`):
  - `NodeId` (`src/retained.rs:31`): `index` L34 (test-only), `generation` L40 (test-only)
  - `Arena` (`src/retained.rs:69`): `insert` L74, `remove` L99, `get` L114, `get_mut` L122, `len` L131 (test-only), `slot_count` L137 (test-only), `force_generation` L143 (test-only), `check` L151 (test-only)
- `impl Trait for Type`:
  - `Default for Arena` (`src/retained.rs:59`): `default`
- Phụ thuộc: `id`
- Được dùng bởi: `runtime`
- Test đơn vị trong module (`#[test]`): 10
- Test tích hợp (`tests/`):
  - `retained.rs` (theo tên; 1 test)

## retained_model

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Test của arena nút và đường dựng lại "kiểm trước rồi áp" (chỉ biên dịch khi test).
- Tệp: `src/retained_model.rs` (test-only)
- API (mục `pub` cấp tệp gốc `src/retained_model.rs`): (không có)
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: (không module nào trong crate)
- Test đơn vị trong module (`#[test]`): 11
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## runtime

- Hiển thị: `pub mod`
- Trách nhiệm: Lõi runtime của UI (experimental).
- Tệp:
  - `src/runtime.rs` [38 test]: (gốc module, mô tả ở trên)
  - `src/runtime/cx.rs`: Định nghĩa [`UiCx`]: ngữ cảnh mà trait [`Ui`](crate::runtime::Ui) nhận trong chữ ký, nên kiểu khai báo ở đây; các phương thức của nó cài ở `crate::app` (chúng gọi `dispatch`). `runtime` không gọi phương thức nào của nó.
- API (mục `pub` cấp tệp gốc `src/runtime.rs`):
  - struct: `KeyPress` L283, `ReconcileReport` L369, `ResolvedWidget` L71, `UiRuntime` L440
  - enum: `EventFlow` L273, `ReconcileError` L47
  - trait: `Ui` L312
  - fn: `resolve_ids` L85
  - `pub use`: `WidgetState` L37
- Phương thức (`impl Type`):
  - `KeyPress` (`src/runtime.rs:292`): `new` L294
  - `UiRuntime` (`src/runtime.rs:503`): `new` L505, `reconcile` L516, `len` L1007, `is_empty` L1012, `contains` L1017, `state` L1022, `state_mut` L1027, `capture` L1032, `capture_mut` L1037, `focused` L1067, `hovered` L1072, `scroll_offset` L1121
- `impl Trait for Type`:
  - `fmt::Display for ReconcileError` (`src/runtime.rs:57`): `fmt`
  - `std::error::Error for ReconcileError` (`src/runtime.rs:67`): (không có `fn`)
  - `Iterator for Preorder` (`src/runtime.rs:196`): `next`
  - `fmt::Debug for UiCx` (`src/runtime/cx.rs:35`): `fmt`
- Phụ thuộc: `capture`, `components`, `host`, `id`, `invalidation`, `keyboard`, `retained`, `text_edit`, `themes`, `widget_state`
- Được dùng bởi: `app`, `dispatch`, `layouts`, `paint`, `testing`, `widgets`
- Test đơn vị trong module (`#[test]`): 38
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 31 test)
  - `app_headless.rs` (theo import; 2 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `dispatch.rs` (theo import; 99 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 1 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 48 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 72 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)

## shortcuts

- Hiển thị: `pub mod`
- Trách nhiệm: Phím tắt (experimental): tổ hợp phím [`KeyChord`], cách đọc/ghi chuỗi như `"Ctrl+Shift+T"`, và bảng ràng buộc [`Shortcuts`] từ tổ hợp phím sang thông điệp của ứng dụng.
- Tệp: `src/shortcuts.rs`
- API (mục `pub` cấp tệp gốc `src/shortcuts.rs`):
  - struct: `KeyChord` L120, `Shortcuts` L328
  - enum: `ChordKey` L91, `ChordParseError` L131
- Phương thức (`impl Type`):
  - `KeyChord` (`src/shortcuts.rs:160`): `key` L162, `ctrl` L167, `shift` L172, `alt` L177, `logo` L182, `parse` L202, `matches` L275, `label` L295
  - `Shortcuts` (`src/shortcuts.rs:340`): `new` L342, `bind` L353, `iter` L363, `len` L368, `is_empty` L373
  - `Shortcuts` (`src/shortcuts.rs:378`): `lookup` L380
- `impl Trait for Type`:
  - `Hash for ChordKey` (`src/shortcuts.rs:99`): `hash`
  - `fmt::Display for ChordParseError` (`src/shortcuts.rs:144`): `fmt`
  - `std::error::Error for ChordParseError` (`src/shortcuts.rs:158`): (không có `fn`)
  - `Default for Shortcuts` (`src/shortcuts.rs:332`): `default`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `app`, `dispatch`, `testing`
- Test đơn vị trong module (`#[test]`): 33
- Test tích hợp (`tests/`):
  - `dispatch.rs` (theo import; 99 test)

## styles

- Hiển thị: `pub mod`
- Trách nhiệm: Typed style API, design tokens (màu, typography, spacing, radius).
- Tệp: `src/styles.rs`
- API (mục `pub` cấp tệp gốc `src/styles.rs`):
  - struct: `ContrastIssue` L122
  - fn: `audit_text_contrast` L663, `blend_over` L92, `contrast_ratio` L105, `hex` L24, `relative_luminance` L98
  - const: `WCAG_AA_NON_TEXT` L21, `WCAG_AA_NORMAL_TEXT` L17
- Phương thức (`impl Type`):
  - `ContrastIssue` (`src/styles.rs:139`): `new` L141
- Phụ thuộc: `layout_types`
- Được dùng bởi: `themes`
- Test đơn vị trong module (`#[test]`): 57
- Test tích hợp (`tests/`):
  - `icons.rs` (theo import; 30 test)
  - `list.rs` (theo import; 53 test)
  - `modal.rs` (theo import; 64 test)
  - `paint.rs` (theo import; 48 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_paint.rs` (theo import; 17 test)

## testing

- Hiển thị: `pub mod`
- Trách nhiệm: Công cụ test cho lớp UI (experimental): kết xuất `DisplayList` thành văn bản để so golden, so golden an toàn, [`FakeHost`] là môi trường giả cho [`UiHost`](crate::app::UiHost), và [`Harness`] chạy cả một [`UiApp`](crate::app::UiApp) trên `FakeHost` với thời gian ảo (có sẵn hàm bơm input: `click`, `press`, `type_text`...) và [`audit_targets`] kiểm vùng bấm tối thiểu.
- Tệp:
  - `src/testing/audit.rs`: Kiểm tra cỡ chữ trên `DisplayList` (WCAG: chữ giao diện không nhỏ hơn mức tối thiểu).
  - `src/testing/harness.rs`: [`Harness`]: chạy một [`UiApp`] trên [`FakeHost`] với thời gian ảo, thuần CPU (không font, không GPU).
  - `src/testing/host.rs`: [`FakeHost`]: môi trường giả cho [`UiHost`], dùng thời gian ảo.
  - `src/testing/mod.rs` [6 test]: (gốc module, mô tả ở trên)
  - `src/testing/scripted.rs`: Chạy một [`UiApp`] trên `headless` THẬT của engine với kịch bản input theo thời gian ảo: cùng vòng lặp, `Context`, hẹn giờ và `Proxy` như đường cửa sổ, nhưng không cửa sổ và (với [`UiApp::with_draw`]`(false)`) không GPU. Đo chữ bằng `Context::measure_text` thật nên cần font hệ thống; thiếu font thì chạy trả `Error::Font` (test in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`).
  - `src/testing/targets.rs` [2 test]: [`audit_targets`]: kiểm vùng bấm tối thiểu (WCAG 2.5.8) của các widget nhận click hoặc focus.
- API (mục `pub` cấp tệp gốc `src/testing/mod.rs`):
  - fn: `assert_golden` L160, `dump_display_list` L147
  - `pub use`: `FakeHost` L24, `FiredTimer` L24, `Harness` L23, `HarnessBuilder` L23, `ScriptedRun` L25, `TargetIssue` L26, `TextSizeIssue` L22, `audit_targets` L26, `audit_text_sizes` L22, `click_events` L25, `run_scripted` L25, `run_scripted_app` L25
- Phương thức (`impl Type`):
  - `TextSizeIssue` (`src/testing/audit.rs:20`): `new` L22
  - `Harness` (`src/testing/harness.rs:44`): `new` L50, `builder` L56, `with_focus_escape` L83, `send` L92, `send_before_redraw` L101, `post` L108, `click` L124, `click_at` L140, `press` L160, `key` L177, `type_text` L190, `ime_preedit` L195, `hover` L203, `scroll_at` L209, `window_focus` L217, `focused` L222, `click_count` L227, `interactive_ids` L234, `advance` L249, `render` L300, `presented` L314, `exited` L319, `redraw_count` L324, `view_count` L329, `draw_count` L334, `app` L339, `app_mut` L345, `ui_app` L350, `layout` L362, `rect_of` L367, `host` L372
  - `HarnessBuilder` (`src/testing/harness.rs:421`): `scale` L427, `measure` L434, `caret_metrics` L441, `start` L450
  - `FakeHost` (`src/testing/host.rs:49`): `new` L51, `with_measure` L56, `set_caret_metrics` L84, `now` L95, `advance` L101, `next_deadline` L107, `advance_to` L114, `take_redraw_request` L130, `pending_draw` L138, `take_draw` L145, `end_event` L155, `ime_area` L166, `cursor` L171, `exited` L176, `redraw_mode` L181, `pending_timers` L186
- `impl Trait for Type`:
  - `std::fmt::Debug for Harness` (`src/testing/harness.rs:468`): `fmt`
  - `Default for FakeHost` (`src/testing/host.rs:197`): `default`
  - `std::fmt::Debug for FakeHost` (`src/testing/host.rs:203`): `fmt`
  - `TextMeasure for FakeHost` (`src/testing/host.rs:218`): `measure`
  - `UiHost for FakeHost` (`src/testing/host.rs:224`): `measure_text`, `request_redraw`, `request_redraw_after`, `set_timer_after`, `cancel_timer`, `set_redraw_mode`, `draw`, `set_cursor`, `set_ime_cursor_area`, `proxy`, `exit`, `text_generation`, `caret_metrics`
  - `App for Counting` (`src/testing/scripted.rs:47`): `event`
- Phụ thuộc: `app`, `id`, `layouts`, `runtime`, `shortcuts`, `widgets`
- Được dùng bởi: (không module nào trong crate)
- Test đơn vị trong module (`#[test]`): 8
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 31 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `dispatch.rs` (theo import; 99 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 1 test)
  - `icons.rs` (theo import; 30 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 48 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 72 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)

## text_edit

- Hiển thị: `pub mod`
- Trách nhiệm: Lõi soạn văn bản thuần (U8a): trạng thái, lệnh và phép biến đổi, không phụ thuộc layout, font hay GPU.
- Tệp: `src/text_edit.rs`
- API (mục `pub` cấp tệp gốc `src/text_edit.rs`):
  - struct: `EditOutcome` L131, `Preedit` L37, `TextEditState` L142
  - enum: `EditCommand` L88, `Motion` L70
  - fn: `command_for_key` L542
- Phương thức (`impl Type`):
  - `Preedit` (`src/text_edit.rs:44`): `new` L46
  - `TextEditState` (`src/text_edit.rs:157`): `new` L160, `multiline` L186, `is_multiline` L202, `with_max_bytes` L210, `max_bytes` L218, `with_max_len` L224, `max_len` L232, `text` L237, `caret` L242, `selection` L247, `selected_text` L252, `preedit` L257, `display` L267, `set_text` L292, `apply` L308
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `components`, `dispatch`, `runtime`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 15
- Test tích hợp (`tests/`):
  - `text_edit.rs` (theo tên; 65 test)

## themes

- Hiển thị: `pub mod`
- Trách nhiệm: Theme Light/Dark (experimental): bộ token màu, bo góc, khoảng cách, chữ, chuyển động.
- Tệp:
  - `src/themes.rs` [22 test]: (gốc module, mô tả ở trên)
  - `src/themes/roles.rs`: Vai trò chữ [`TextRole`]: khoá chọn kiểu chữ trong `Typography`. Ở module con này để `themes` không phụ thuộc `components`; đường dẫn công khai là `macon_ui::components::TextRole` (`components` re-export).
- API (mục `pub` cấp tệp gốc `src/themes.rs`):
  - struct: `ColorTokens` L72, `ContrastCheck` L156, `ControlTokens` L449, `MotionTokens` L528, `RadiusTokens` L322, `SpacingTokens` L348, `StateLayers` L49, `Theme` L560, `Typography` L384
  - enum: `ColorRole` L115, `ThemeMode` L39
- Phương thức (`impl Type`):
  - `StateLayers` (`src/themes.rs:58`): `new` L60
  - `ContrastCheck` (`src/themes.rs:167`): `new` L169, `ratio` L174, `passes` L179
  - `ColorTokens` (`src/themes.rs:184`): `text_pairs` L186, `all` L207, `named` L226, `role` L240, `contrast_checks` L273
  - `RadiusTokens` (`src/themes.rs:333`): `new` L335
  - `SpacingTokens` (`src/themes.rs:361`): `new` L376
  - `Typography` (`src/themes.rs:403`): `caption_style` L409, `body_style` L414, `title_style` L419, `headline_style` L424, `mono_style` L429, `style_for` L435
  - `ControlTokens` (`src/themes.rs:477`): `new` L482, `target_sizes` L513
  - `MotionTokens` (`src/themes.rs:539`): `new` L541
  - `Theme` (`src/themes.rs:577`): `light` L579, `dark` L611
- `impl Trait for Type`:
  - `Default for Theme` (`src/themes.rs:695`): `default`
- Phụ thuộc: `styles`
- Được dùng bởi: `app`, `components`, `dispatch`, `icons`, `layouts`, `paint`, `painter`, `runtime`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 22
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 31 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `icons.rs` (theo import; 30 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 48 test)
  - `scroll.rs` (theo import; 72 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)

## widget_state

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: State mà [`UiRuntime`](crate::runtime::UiRuntime) giữ giữa các khung, theo widget hay cho cả cửa sổ: kiểu dữ liệu cùng các luật thuần trên chính dữ liệu đó. `runtime` giữ và ghi qua setter của nó; `widgets` và `dispatch` đọc khi vẽ và xử lý sự kiện. Module này không biết ai dùng nó.
- Tệp:
  - `src/widget_state.rs`: (gốc module, mô tả ở trên)
  - `src/widget_state/canvas.rs` [13 test]: Trạng thái theo **đời** canvas ([`Life`], [`CanvasLife`]): bộ nhớ đệm lệnh vẽ, điều đã báo cho bộ nhận, thông báo mất trạng thái còn chờ giao, cùng chuỗi nhấp dùng chung cho mọi widget ([`ClickChain`]). `runtime` giữ nó và kết thúc đời lúc `reconcile`; hợp đồng của painter (K1–K8) và đường đi của sự kiện ở tài liệu [`widgets::canvas`](crate::widgets::canvas).
  - `src/widget_state/scroll.rs` [1 test]: Yêu cầu cuộn vào tầm nhìn đang chờ ([`PendingScroll`]) và bộ phân xử các nguồn cuộn ([`ScrollIntent::arbitrate`]). Quy tắc và bảng ở mục "Phân xử" của tài liệu [`widgets::scroll`](crate::widgets::scroll), nơi cũng thực hiện yêu cầu.
- API (mục `pub` cấp tệp gốc `src/widget_state.rs`):
  - struct: `AreaCaret` L84, `RevealKey` L52, `WidgetState` L19
  - mod: `canvas` L10, `scroll` L11
- Phương thức (`impl Type`):
  - `RevealKey` (`src/widget_state.rs:59`): `of` L60
  - `AreaCaret` (`src/widget_state.rs:91`): `goal` L93, `upstream` L98, `with_revealed` L103, `with_goal_for_test` L110 (test-only), `with_revealed_for_test` L117 (test-only)
  - `CanvasLife` (`src/widget_state/canvas.rs:240`): `fingerprint` L248 (test-only), `retire` L268, `click_lost` L295, `take_farewells` L303 (test-only), `next_farewell` L309, `farewell` L315, `has_farewells` L320, `take_retired_timers` L325, `click_step` L333, `click_count` L437, `hit` L442, `put` L453, `retain` L458, `size_event` L479, `size_delivered` L493, `ime_reported` L507 (test-only), `ime_changed` L519, `ime_delivered` L524, `forget_host_ime` L530, `ime_forget` L538
  - `PendingScroll` (`src/widget_state/scroll.rs:18`): `take_for_frame` L21, `is_some` L30
  - `ScrollIntent` (`src/widget_state/scroll.rs:60`): `arbitrate` L63
- `impl Trait for Type`:
  - `ClickTimers for RetiredTimers` (`src/widget_state/canvas.rs:176`): `cancel`, `arm`
  - `ClickTimers for NoTimers` (`src/widget_state/canvas.rs:189`): `cancel`, `arm`
  - `Clone for CanvasLife` (`src/widget_state/canvas.rs:227`): `clone`
- Phụ thuộc: `components`, `id`, `text_edit`, `themes`
- Được dùng bởi: `app`, `dispatch`, `invalidation`, `runtime`, `widgets`
- Test đơn vị trong module (`#[test]`): 14
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets

- Hiển thị: `pub mod`
- Trách nhiệm: Các widget cụ thể và "điểm nối" để thêm widget mới ít xung đột nhất khi nhiều WP chạy song song.
- Tệp:
  - `src/widgets/button.rs`: Vẽ `Button`: nền theo sắc thái, lớp trạng thái hover/pressed, chữ căn giữa.
  - `src/widgets/canvas.rs` [7 test]: `Canvas`: widget để app tự vẽ (chỗ cắm của `term_view` ở macon-term).
  - `src/widgets/label.rs`: Vẽ `Label`: một đoạn chữ đặt tại góc vùng nội dung.
  - `src/widgets/list.rs` [37 test]: `ListView`: danh sách có nhóm và mục chọn (U-LIST), dùng cho thanh bên (spec 7.2) và bảng lệnh.
  - `src/widgets/mod.rs`: (gốc module, mô tả ở trên)
  - `src/widgets/modal.rs`: `Modal`: lớp phủ bẫy focus (hộp xác nhận, bảng lệnh). U-OVERLAY.
  - `src/widgets/panel.rs`: Vẽ nền và viền của vùng chứa (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) và của `Label` có nền.
  - `src/widgets/scroll.rs`: `ScrollView` dọc (U7): vẽ thanh cuộn, và hai bước chốt khung của cuộn (ghi độ lệch đã kẹp về runtime, thực hiện yêu cầu "cuộn vào tầm nhìn").
  - `src/widgets/tabs.rs` [4 test]: Thanh tab ([`TabBar`], U-TABS): mô tả, hình học, vẽ và logic sự kiện thuần.
  - `src/widgets/tabs/frame_tests.rs` (test-only) [2 test]: Test thuộc tính ngẫu nhiên của các vùng bấm trong `TabFrame` (Codex tabs-r4, `changes/U-TABS.md` mục "Codex tabs-r4").
  - `src/widgets/tabs/model_tests.rs` (test-only) [1 test]: Test mô hình tham chiếu ngẫu nhiên của thanh tab (Codex tabs-r3, `changes/U-TABS.md` mục "Bảng trạng thái nhấn").
  - `src/widgets/text_area.rs`: `TextArea`: ô soạn văn bản **nhiều dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] ở chế độ nhiều dòng ([`TextEditState::multiline`]) và trên cùng nền với [`TextInput`](crate::widgets::text_input::TextInput).
  - `src/widgets/text_area/tests.rs` (test-only) [10 test]: (test đơn vị)
  - `src/widgets/text_input.rs` [23 test]: `TextInput` (U8b): ô nhập văn bản **một dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] của U8a.
  - `src/widgets/text_input/props.rs` (test-only) [5 test]: Kiểm tra theo thuộc tính của khung đã vẽ (Codex u8b-r6): vòng 7 của cùng khu vực (`TextFrame`, ánh xạ preedit/con trỏ, bảng `CaretStops`) đều là lỗi "trường hợp biên Unicode/preedit", nên lớp lỗi được đóng bằng **một mô hình tham chiếu** chạy trên đầu vào ngẫu nhiên thay vì thêm từng ví dụ.
- API (mục `pub` cấp tệp gốc `src/widgets/mod.rs`):
  - mod: `button` L59, `canvas` L60, `label` L61, `list` L62, `modal` L63, `panel` L64, `scroll` L65, `tabs` L66, `text_area` L67, `text_input` L68
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/canvas.rs:115`): `canvas` L117
  - `ListSection` (`src/widgets/list.rs:139`): `new` L141, `title` L153, `collapsed` L160, `on_toggle` L167
  - `ListView` (`src/widgets/list.rs:179`): `new` L181, `flat` L186, `sections` L191
  - `Element` (`src/widgets/list.rs:196`): `list` L201
  - `Modal` (`src/widgets/modal.rs:98`): `new` L100, `on_dismiss` L113, `placement` L120, `width` L128, `scrim` L135, `initial_focus` L148
  - `Element` (`src/widgets/modal.rs:154`): `modal` L157
  - `TabBar` (`src/widgets/tabs.rs:93`): `close_visible` L100, `strip` L108
  - `Element` (`src/widgets/tabs.rs:121`): `tab_bar` L124
  - `TabBar` (`src/widgets/tabs.rs:182`): `hit_test` L187, `click` L205, `key` L229, `wheel` L255
  - `TabStrip` (`src/widgets/tabs.rs:399`): `compute` L406, `bar` L469, `strip_rect` L474, `tab_width` L479, `scroll` L484, `max_scroll` L489, `overflow` L494, `has_scroll_buttons` L500, `count` L505, `clamp_scroll` L511, `can_scroll_prev` L520, `can_scroll_next` L525, `prev_button` L531, `next_button` L542, `tab_rect` L571, `tab_at` L588, `close_rect` L620, `visible_range` L637, `reveal` L658
  - `Element` (`src/widgets/text_area.rs:96`): `text_area` L100
  - `Element` (`src/widgets/text_input.rs:98`): `text_input` L104
- `impl Trait for Type`:
  - `From<&ListEntry<Msg>> for EntryFacts` (`src/widgets/list.rs:270`): `from`
  - `Hasher for TextHasher` (`src/widgets/list.rs:581`): `write`, `write_u8`, `finish`
  - `RowMeasure for Measuring` (`src/widgets/list.rs:927`): `with_stops`, `run_width`, `head_width`
  - `RowMeasure for Reading` (`src/widgets/list.rs:951`): `with_stops`, `run_width`, `head_width`
  - `CaretMetrics for MeasureCaret` (`src/widgets/text_input.rs:293`): `caret_positions`
  - `CaretMetrics for CachedMeasureCaret` (`src/widgets/text_input.rs:421`): `caret_positions`
  - `Default for CaretBlink` (`src/widgets/text_input.rs:1260`): `default`
- Phụ thuộc: `components`, `host`, `icons`, `id`, `layout_types`, `layouts`, `painter`, `runtime`, `text_edit`, `themes`, `widget_state`
- Được dùng bởi: `app`, `dispatch`, `paint`, `testing`
- Test đơn vị trong module (`#[test]`): 89
- Test tích hợp (`tests/`):
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `canvas.rs` (theo import; 53 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `hit_audit_model.rs` (theo import; 1 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 7 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `tabs.rs` (theo import; 57 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)

## widgets::button

- Hiển thị: `pub mod`
- Trách nhiệm: Vẽ `Button`: nền theo sắc thái, lớp trạng thái hover/pressed, chữ căn giữa.
- Tệp: `src/widgets/button.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/button.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets::canvas

- Hiển thị: `pub mod`
- Trách nhiệm: `Canvas`: widget để app tự vẽ (chỗ cắm của `term_view` ở macon-term).
- Tệp: `src/widgets/canvas.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/canvas.rs`):
  - `pub use`: `Canvas` L113, `CanvasEvent` L113, `CanvasPaint` L113
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/canvas.rs:115`): `canvas` L117
- Test đơn vị trong module (`#[test]`): 7
- Test tích hợp (`tests/`):
  - `canvas.rs` (theo tên; 53 test)
  - `canvas_gate.rs` (theo tên; 3 test)
  - `canvas_modal.rs` (theo tên; 4 test)
  - `canvas_model.rs` (theo tên; 10 test)
  - `canvas_scroll.rs` (theo tên; 2 test)
  - `canvas_textgen.rs` (theo tên; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)

## widgets::label

- Hiển thị: `pub mod`
- Trách nhiệm: Vẽ `Label`: một đoạn chữ đặt tại góc vùng nội dung.
- Tệp: `src/widgets/label.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/label.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets::list

- Hiển thị: `pub mod`
- Trách nhiệm: `ListView`: danh sách có nhóm và mục chọn (U-LIST), dùng cho thanh bên (spec 7.2) và bảng lệnh.
- Tệp: `src/widgets/list.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/list.rs`):
  - struct: `ListSection` L125, `ListView` L175
  - `pub use`: `ListEntry` L110, `ListHeader` L110, `ListItem` L110
- Phương thức (`impl Type`):
  - `ListSection` (`src/widgets/list.rs:139`): `new` L141, `title` L153, `collapsed` L160, `on_toggle` L167
  - `ListView` (`src/widgets/list.rs:179`): `new` L181, `flat` L186, `sections` L191
  - `Element` (`src/widgets/list.rs:196`): `list` L201
- `impl Trait for Type`:
  - `From<&ListEntry<Msg>> for EntryFacts` (`src/widgets/list.rs:270`): `from`
  - `Hasher for TextHasher` (`src/widgets/list.rs:581`): `write`, `write_u8`, `finish`
  - `RowMeasure for Measuring` (`src/widgets/list.rs:927`): `with_stops`, `run_width`, `head_width`
  - `RowMeasure for Reading` (`src/widgets/list.rs:951`): `with_stops`, `run_width`, `head_width`
- Test đơn vị trong module (`#[test]`): 37
- Test tích hợp (`tests/`):
  - `list.rs` (theo tên; 53 test)
  - `list_text_clip.rs` (theo tên; 16 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 48 test)

## widgets::modal

- Hiển thị: `pub mod`
- Trách nhiệm: `Modal`: lớp phủ bẫy focus (hộp xác nhận, bảng lệnh). U-OVERLAY.
- Tệp: `src/widgets/modal.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/modal.rs`):
  - struct: `Modal` L89
  - `pub use`: `Placement` L83
- Phương thức (`impl Type`):
  - `Modal` (`src/widgets/modal.rs:98`): `new` L100, `on_dismiss` L113, `placement` L120, `width` L128, `scrim` L135, `initial_focus` L148
  - `Element` (`src/widgets/modal.rs:154`): `modal` L157
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `modal.rs` (theo tên; 64 test)
  - `modal_key_scope.rs` (theo tên; 16 test)
  - `modal_lifecycle.rs` (theo tên; 16 test)
  - `modal_scroll.rs` (theo tên; 7 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `hit_audit_model.rs` (theo import; 1 test)
  - `list.rs` (theo import; 53 test)
  - `text_area.rs` (theo import; 53 test)
  - `text_input.rs` (theo import; 48 test)
  - `text_input_model.rs` (theo import; 2 test)

## widgets::panel

- Hiển thị: `pub mod`
- Trách nhiệm: Vẽ nền và viền của vùng chứa (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) và của `Label` có nền.
- Tệp: `src/widgets/panel.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/panel.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets::scroll

- Hiển thị: `pub mod`
- Trách nhiệm: `ScrollView` dọc (U7): vẽ thanh cuộn, và hai bước chốt khung của cuộn (ghi độ lệch đã kẹp về runtime, thực hiện yêu cầu "cuộn vào tầm nhìn").
- Tệp: `src/widgets/scroll.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/scroll.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `scroll.rs` (theo tên; 72 test)
  - `scroll_intent_model.rs` (theo tên; 1 test)
  - `scroll_tabs.rs` (theo tên; 4 test)

## widgets::tabs

- Hiển thị: `pub mod`
- Trách nhiệm: Thanh tab ([`TabBar`], U-TABS): mô tả, hình học, vẽ và logic sự kiện thuần.
- Tệp:
  - `src/widgets/tabs.rs` [4 test]: (gốc module, mô tả ở trên)
  - `src/widgets/tabs/frame_tests.rs` (test-only) [2 test]: Test thuộc tính ngẫu nhiên của các vùng bấm trong `TabFrame` (Codex tabs-r4, `changes/U-TABS.md` mục "Codex tabs-r4").
  - `src/widgets/tabs/model_tests.rs` (test-only) [1 test]: Test mô hình tham chiếu ngẫu nhiên của thanh tab (Codex tabs-r3, `changes/U-TABS.md` mục "Bảng trạng thái nhấn").
- API (mục `pub` cấp tệp gốc `src/widgets/tabs.rs`):
  - struct: `TabStrip` L368
  - enum: `TabHit` L132, `TabResponse` L161
  - `pub use`: `StatusBadge` L76, `Tab` L76, `TabBar` L76
- Phương thức (`impl Type`):
  - `TabBar` (`src/widgets/tabs.rs:93`): `close_visible` L100, `strip` L108
  - `Element` (`src/widgets/tabs.rs:121`): `tab_bar` L124
  - `TabBar` (`src/widgets/tabs.rs:182`): `hit_test` L187, `click` L205, `key` L229, `wheel` L255
  - `TabStrip` (`src/widgets/tabs.rs:399`): `compute` L406, `bar` L469, `strip_rect` L474, `tab_width` L479, `scroll` L484, `max_scroll` L489, `overflow` L494, `has_scroll_buttons` L500, `count` L505, `clamp_scroll` L511, `can_scroll_prev` L520, `can_scroll_next` L525, `prev_button` L531, `next_button` L542, `tab_rect` L571, `tab_at` L588, `close_rect` L620, `visible_range` L637, `reveal` L658
- Test đơn vị trong module (`#[test]`): 7
- Test tích hợp (`tests/`):
  - `tabs.rs` (theo tên; 57 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `scroll_tabs.rs` (theo import; 4 test)

## widgets::text_area

- Hiển thị: `pub mod`
- Trách nhiệm: `TextArea`: ô soạn văn bản **nhiều dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] ở chế độ nhiều dòng ([`TextEditState::multiline`]) và trên cùng nền với [`TextInput`](crate::widgets::text_input::TextInput).
- Tệp:
  - `src/widgets/text_area.rs`: (gốc module, mô tả ở trên)
  - `src/widgets/text_area/tests.rs` (test-only) [10 test]: (test đơn vị)
- API (mục `pub` cấp tệp gốc `src/widgets/text_area.rs`):
  - `pub use`: `AreaCaret` L90, `DEFAULT_MAX_BYTES` L88, `DEFAULT_MAX_ROWS` L88, `DEFAULT_MIN_ROWS` L88, `TextArea` L88, `Wrap` L88
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/text_area.rs:96`): `text_area` L100
- Test đơn vị trong module (`#[test]`): 10
- Test tích hợp (`tests/`):
  - `text_area.rs` (theo tên; 53 test)
  - `text_area_model.rs` (theo tên; 1 test)
  - `bench_text_area.rs` (theo import; 2 test)

## widgets::text_input

- Hiển thị: `pub mod`
- Trách nhiệm: `TextInput` (U8b): ô nhập văn bản **một dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] của U8a.
- Tệp:
  - `src/widgets/text_input.rs` [23 test]: (gốc module, mô tả ở trên)
  - `src/widgets/text_input/props.rs` (test-only) [5 test]: Kiểm tra theo thuộc tính của khung đã vẽ (Codex u8b-r6): vòng 7 của cùng khu vực (`TextFrame`, ánh xạ preedit/con trỏ, bảng `CaretStops`) đều là lỗi "trường hợp biên Unicode/preedit", nên lớp lỗi được đóng bằng **một mô hình tham chiếu** chạy trên đầu vào ngẫu nhiên thay vì thêm từng ví dụ.
- API (mục `pub` cấp tệp gốc `src/widgets/text_input.rs`):
  - struct: `MeasureCaret` L291
  - `pub use`: `CaretMetrics` L92, `TextInput` L91
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/text_input.rs:98`): `text_input` L104
- `impl Trait for Type`:
  - `CaretMetrics for MeasureCaret` (`src/widgets/text_input.rs:293`): `caret_positions`
  - `CaretMetrics for CachedMeasureCaret` (`src/widgets/text_input.rs:421`): `caret_positions`
  - `Default for CaretBlink` (`src/widgets/text_input.rs:1260`): `default`
- Test đơn vị trong module (`#[test]`): 28
- Test tích hợp (`tests/`):
  - `text_input.rs` (theo tên; 48 test)
  - `text_input_model.rs` (theo tên; 2 test)
  - `text_input_paint.rs` (theo tên; 17 test)
  - `text_input_stale_frame.rs` (theo tên; 3 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `text_area.rs` (theo import; 53 test)

## Ví dụ (`examples/`)

- `canvas_grid.rs`: Ví dụ `Canvas`: lưới chữ đơn cách 80×24 giả (chỗ cắm của `term_view`), con trỏ nhấp nháy, phím in ra log. Dùng: `app`, `components`, `layouts`, `runtime`, `themes`, `widgets`, `widgets::canvas`
- `focus_demo.rs`: Ví dụ cho U6: focus, focus lock và phím tắt cấp app, trên cửa sổ thật. Dùng: `app`, `components`, `layouts`, `runtime`, `shortcuts`, `themes`
- `form.rs`: Ví dụ cho U8b: biểu mẫu có hai ô nhập văn bản (`TextInput`) và một hộp thoại có ô nhập, trên cửa sổ thật. Dùng: `app`, `components`, `layouts`, `runtime`, `widgets`, `widgets::modal`, `widgets::text_input`
- `gallery_render/main.rs`: Render real macon-ui widgets offscreen to PNG for the gallery's "Preview" frames, plus a `manifest.json`. Dùng: `components`, `icons`, `id`, `layouts`, `runtime`, `testing`, `themes`, `widgets`, `widgets::list`, `widgets::modal`, `widgets::tabs`
- `hello.rs`: Ví dụ tối thiểu cho vòng đời của U5: `view` → layout → present, hẹn giờ và `Harness`, trên cửa sổ thật. Dùng: `app`, `components`, `layouts`, `runtime`, `themes`

## Test tích hợp không ghép được với module hay widget nào

- `engine_contract.rs` (49 test)
