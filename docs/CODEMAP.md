# CODEMAP: macon-ui

<!-- Sinh tự động bởi `tools/generate_codemap.py` cùng `docs/CODEMAP.json`: KHÔNG sửa tay. Sinh lại: `python tools/generate_codemap.py`; `--check` báo lệch nếu một trong hai tệp lệch mã. -->

Macon UI: API công khai và thư viện component. Ứng dụng chỉ cần `cargo add macon-ui`.

## Số liệu và giới hạn

Số liệu: 27 module cấp cao, 99 tệp nguồn, 24 widget, 8 seam (trait), 536 `#[test]` trong `src/`, 79 tệp test tích hợp (1558 `#[test]`, 0 không ghép được), 12 ví dụ, 0 tệp thiếu `//!`.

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
- [`dock_model`](#dock_model): `mod` (nội bộ)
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
- [`split_model`](#split_model): `mod` (nội bộ)
- [`styles`](#styles): `pub mod`
- [`testing`](#testing): `pub mod`
- [`text_edit`](#text_edit): `pub mod`
- [`themes`](#themes): `pub mod`
- [`widget_state`](#widget_state): `mod` (nội bộ)
- [`widgets`](#widgets): `pub mod`
- [`widgets::button`](#widgetsbutton): widget, `pub mod`
- [`widgets::canvas`](#widgetscanvas): widget, `pub mod`
- [`widgets::checkbox`](#widgetscheckbox): widget, `pub mod`
- [`widgets::dock`](#widgetsdock): widget, `pub mod`
- [`widgets::image`](#widgetsimage): widget, `pub mod`
- [`widgets::label`](#widgetslabel): widget, `pub mod`
- [`widgets::list`](#widgetslist): widget, `pub mod`
- [`widgets::menu`](#widgetsmenu): widget, `pub mod`
- [`widgets::modal`](#widgetsmodal): widget, `pub mod`
- [`widgets::panel`](#widgetspanel): widget, `pub mod`
- [`widgets::popup`](#widgetspopup): widget, `pub mod`
- [`widgets::progress`](#widgetsprogress): widget, `pub mod`
- [`widgets::radio`](#widgetsradio): widget, `pub mod`
- [`widgets::scroll`](#widgetsscroll): widget, `pub mod`
- [`widgets::select`](#widgetsselect): widget, `pub mod`
- [`widgets::slider`](#widgetsslider): widget, `pub mod`
- [`widgets::split`](#widgetssplit): widget, `pub mod`
- [`widgets::switch`](#widgetsswitch): widget, `pub mod`
- [`widgets::table`](#widgetstable): widget, `pub mod`
- [`widgets::tabs`](#widgetstabs): widget, `pub mod`
- [`widgets::text_area`](#widgetstext_area): widget, `pub mod`
- [`widgets::text_input`](#widgetstext_input): widget, `pub mod`
- [`widgets::tooltip`](#widgetstooltip): widget, `pub mod`
- [`widgets::virtual_list`](#widgetsvirtual_list): widget, `pub mod`
- [Ví dụ](#ví-dụ-examples): `examples/`

## Thiếu tài liệu module

Tệp được kiểm: mọi tệp của các module dưới `src/`. Ngoại lệ (không kiểm): tệp tên `tests.rs` (test đơn vị; `//!` là quy ước, không bị lint ép) và tệp ngoài `src/` nạp bằng `#[path]`.

Không thiếu `//!` trong các tệp được kiểm.

## Gốc crate (`lib.rs`)

- API (mục `pub` cấp tệp gốc `src/lib.rs`):
  - mod: `app` L5, `callback` L6, `capture` L7, `components` L8, `icons` L12, `id` L13, `invalidation` L14, `layouts` L19, `paint` L20, `runtime` L25, `shortcuts` L26, `styles` L29, `testing` L30, `text_edit` L31, `themes` L32, `widgets` L34
  - `pub use`: `engine` L37

## Seam

- `CaretMetrics` (`host`, `src/host.rs:34`, `pub`)
  - `fn`: `caret_positions` L40
  - Cài đặt: `Widths` (`src/widgets/text_area/tests.rs:56`) (test-only), `Shifting` (`src/widgets/text_area/tests.rs:497`) (test-only), `MeasureCaret` (`src/widgets/text_input.rs:350`), `CachedMeasureCaret` (`src/widgets/text_input.rs:527`), `Metrics` (`src/widgets/text_input/props.rs:184`) (test-only)
- `ClickTimers` (`widget_state`, `src/widget_state/canvas.rs:169`, `pub(crate)`)
  - `fn`: `cancel` L171, `arm` L173
  - Cài đặt: `HostClickTimers` (`src/dispatch.rs:2016`), `RetiredTimers` (`src/widget_state/canvas.rs:179`), `NoTimers` (`src/widget_state/canvas.rs:192`)
- `RowHost` (`widgets`, `src/widgets/list.rs:648`, `pub(crate)`)
  - `fn`: `caret_stops` L650, `text_width` L652
  - Cài đặt: `HostRows` (`src/app.rs:595`)
- `RowMeasure` (`widgets`, `src/widgets/list.rs:1051`, `pub(crate)`)
  - `fn`: `with_stops` L1053, `run_width` L1062, `head_width` L1066
  - Cài đặt: `Measuring` (`src/widgets/list.rs:1076`), `Reading` (`src/widgets/list.rs:1100`)
- `RowSource` (`widgets`, `src/widgets/list.rs:373`, `pub(crate)`)
  - `fn`: `len` L375, `key` L377, `facts` L379, `position` L381, `first_selected` L383
  - Cài đặt: `Vec` (`src/widgets/list.rs:387`), `VirtualRows` (`src/widgets/virtual_list.rs:396`)
- `TextMeasure` (`host`, `src/host.rs:23`, `pub`)
  - `fn`: `measure` L25
  - Cài đặt: `HostMeasure` (`src/app.rs:561`), `Context` (`src/host.rs:248`), `UiHost + '_` (`src/host.rs:256`), `TextSystem` (`src/host.rs:262`), `FixedAdvanceMeasure` (`src/layouts.rs:108`), `FakeHost` (`src/testing/host.rs:358`)
- `Ui` (`runtime`, `src/runtime.rs:324`, `pub`)
  - `fn`: `update` L329, `view` L332, `theme` L335, `on_message` L340, `on_key` L356, `on_platform_event` L375
  - Cài đặt: `App` (`src/app/clipboard_model.rs:106`) (test-only), `App` (`src/app/timer_model.rs:119`) (test-only), `App` (`src/invalidation_model.rs:421`) (test-only), `Flaky` (`src/invalidation_model.rs:1870`) (test-only), `WindowCanvas` (`src/invalidation_model.rs:2346`) (test-only), `Field` (`src/invalidation_model.rs:2424`) (test-only), `FieldCanvas` (`src/invalidation_model.rs:2534`) (test-only), `Note` (`src/invalidation_model.rs:2664`) (test-only), `VirtualApp` (`src/invalidation_model.rs:3418`) (test-only), `TableApp` (`src/invalidation_model.rs:3697`) (test-only), `WrapSplit` (`src/invalidation_model.rs:3833`) (test-only), `SpecApp` (`src/retained_model.rs:671`) (test-only), `App` (`src/split_model.rs:78`) (test-only), `TestApp` (`src/widgets/tabs/model_tests.rs:240`) (test-only), `Doc` (`src/widgets/text_area/tests.rs:415`) (test-only)
- `UiHost` (`host`, `src/host.rs:48`, `pub`)
  - `fn`: `measure_text` L50, `request_redraw` L52, `request_redraw_after` L54, `set_timer_after` L56, `cancel_timer` L64, `set_redraw_mode` L66, `draw` L68, `set_cursor` L70, `set_ime_cursor_area` L73, `proxy` L75, `exit` L77, `text_generation` L84, `caret_metrics` L92, `set_clipboard_text` L106, `request_clipboard_text` L125, `set_ime_allowed` L131, `window_command` L136, `system_theme` L141, `create_texture` L146, `update_texture` L152, `destroy_texture` L162, `max_texture_dimension` L167
  - Cài đặt: `RaceHost` (`src/app/timer_model.rs:241`) (test-only), `Context` (`src/host.rs:177`), `FakeHost` (`src/testing/host.rs:364`)

## app

- Hiển thị: `pub mod`
- Trách nhiệm: Cầu nối giữa lớp UI và vòng lặp của engine.
- Tệp:
  - `src/app.rs` [9 test]: (gốc module, mô tả ở trên)
  - `src/app/clipboard_model.rs` (test-only) [5 test]: Mô hình tham chiếu ngẫu nhiên của câu trả lời clipboard (uclip-redesign, mục 8 của `changes/U-CLIPBOARD.md`): câu trả lời chỉ được dùng khi tới **ngay sau** sự kiện đã xin; tới sau một sự kiện khác thì bị bỏ, không tới ô, không tới app.
  - `src/app/composition.rs`: Kết thúc phiên soạn của IME khi ô nhập đang soạn bị ngắt giữa chừng (đổi focus, nhấp chuột, ô bị gỡ, ô chuyển sang che chữ; ui#66).
  - `src/app/timer_model.rs` (test-only) [2 test]: Mô hình ngẫu nhiên của hẹn giờ nội bộ (Codex u8b-r9 #1): đóng lớp lỗi "huỷ hẹn nội bộ không được xác nhận rồi `Timer` của nó lọt tới app" bằng **một** mô hình tham chiếu, thay vì từng ví dụ.
- API (mục `pub` cấp tệp gốc `src/app.rs`):
  - struct: `EventScope` L829, `UiApp` L910, `UiFrameStats` L414
  - enum: `UiError` L339
  - fn: `run` L2814
  - `pub use`: `UiCx` L75, `UiHost` L74
- Phương thức (`impl Type`):
  - `UiCx` (`src/app.rs:81`): `request_redraw` L84, `request_redraw_after` L91, `set_timer_after` L97, `cancel_timer` L102, `invalidate` L107, `proxy` L112, `exit` L119, `window_command` L127, `system_theme` L136, `create_texture` L154, `update_texture` L160, `destroy_texture` L174, `max_texture_dimension` L179, `scale_factor` L184, `viewport` L189, `focused` L197, `event_target` L207, `focus` L231, `focus_next` L253, `focus_prev` L258, `scroll_into_view` L285, `blur` L293, `set_ime_cursor_area` L302, `set_clipboard_text` L310, `request_clipboard_text` L325
  - `UiApp` (`src/app.rs:1022`): `new` L1028, `with_draw` L1078, `with_focus_escape` L1087, `app` L1093, `app_mut` L1099, `into_app` L1138, `runtime` L1143, `layout` L1148, `click_count` L1154, `interactive_ids` L1162, `view_count` L1179, `frame_stats` L1185, `last_error` L1246, `settle_error` L1254, `handle` L1261, `post` L1884
- `impl Trait for Type`:
  - `fmt::Display for UiError` (`src/app.rs:357`): `fmt`
  - `std::error::Error for UiError` (`src/app.rs:373`): `source`
  - `From<ReconcileError> for UiError` (`src/app.rs:385`): `from`
  - `From<LayoutError> for UiError` (`src/app.rs:391`): `from`
  - `From<PaintError> for UiError` (`src/app.rs:397`): `from`
  - `From<VirtualListError> for UiError` (`src/app.rs:403`): `from`
  - `TextMeasure for HostMeasure` (`src/app.rs:561`): `measure`
  - `list::RowHost for HostRows` (`src/app.rs:595`): `caret_stops`, `text_width`
  - `fmt::Debug for UiApp` (`src/app.rs:1008`): `fmt`
  - `App for UiApp` (`src/app.rs:2698`): `event`
- Phụ thuộc: `components`, `dispatch`, `host`, `id`, `invalidation`, `layouts`, `paint`, `runtime`, `shortcuts`, `themes`, `widget_state`, `widgets`
- Được dùng bởi: `testing`
- Test đơn vị trong module (`#[test]`): 16
- Test tích hợp (`tests/`):
  - `app.rs` (theo tên; 32 test)
  - `app_headless.rs` (theo tên; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `custom_header.rs` (theo import; 9 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `split_input.rs` (theo import; 37 test)
  - `system_theme.rs` (theo import; 4 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `virtual_list.rs` (theo import; 55 test)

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
- Được dùng bởi: `components`, `dispatch`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `skel.rs` (theo import; 37 test)

## capture

- Hiển thị: `pub mod`
- Trách nhiệm: Quy tắc pointer capture (experimental): kiểu dữ liệu và hàm thuần; `dispatch` nối vào sự kiện con trỏ.
- Tệp: `src/capture.rs`
- API (mục `pub` cấp tệp gốc `src/capture.rs`):
  - struct: `PointerCapture` L51
  - enum: `CaptureError` L29
- Phương thức (`impl Type`):
  - `PointerCapture` (`src/capture.rs:55`): `new` L57, `owner` L62, `begin` L70, `release` L84, `widgets_removed` L94, `window_focus_lost` L102, `press_while_captured` L108, `released_outside` L114, `pointer_left` L120
- `impl Trait for Type`:
  - `fmt::Display for CaptureError` (`src/capture.rs:37`): `fmt`
  - `std::error::Error for CaptureError` (`src/capture.rs:47`): (không có `fn`)
- Phụ thuộc: `id`
- Được dùng bởi: `runtime`
- Test đơn vị trong module (`#[test]`): 14
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## components

- Hiển thị: `pub mod`
- Trách nhiệm: Component library: Text, Button, Input, Checkbox, ScrollView... Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...). Typed style API, design tokens (màu, typography, spacing, radius). Theme Light/Dark. Bộ icon.
- Tệp:
  - `src/components.rs` [11 test]: (gốc module, mô tả ở trên)
  - `src/components/kinds.rs`: Kiểu mô tả của các widget là dữ liệu của [`ElementKind`](crate::components::ElementKind): struct, builder và phương thức thuần trên mô tả. Đo, vẽ, hit-test và xử lý sự kiện ở `crate::widgets::<tên>`, nơi cũng re-export kiểu mô tả ở đường dẫn công khai của nó.
  - `src/components/kinds/canvas.rs`: [`Canvas`], [`CanvasPaint`], [`CanvasEvent`]: mô tả của canvas, đầu vào của painter và sự kiện tới bộ nhận. [`Canvas`] là dữ liệu của `ElementKind::Canvas`. Đường dẫn công khai là `macon_ui::widgets::canvas::..`; hợp đồng của painter và đường đi của sự kiện ở tài liệu module đó.
  - `src/components/kinds/checkbox.rs`: [`Checkbox`], [`CheckState`]: mô tả của ô đánh dấu, dữ liệu của `ElementKind::Checkbox`. Đường dẫn công khai là `macon_ui::widgets::checkbox::..`; phần vẽ và hợp đồng với app ở đó.
  - `src/components/kinds/dock.rs`: [`Dock`], [`DockTab`], [`DockParts`]: mô tả của `ElementKind::Dock`. Đường dẫn công khai là `macon_ui::widgets::dock::..`.
  - `src/components/kinds/image.rs` [2 test]: Kiểu mô tả của phần tử ảnh (`Image`) và cỡ tự nhiên của nó (U-IMAGE). Phép đặt ảnh và hàm vẽ ở [`crate::widgets::image`].
  - `src/components/kinds/list.rs`: [`ListEntry`], [`ListItem`], [`ListHeader`]: hàng của danh sách, dữ liệu của `ElementKind::ListEntry`, cùng tên loại của node `list` và của hàng. Đường dẫn công khai là `macon_ui::widgets::list::..`; nhóm (`ListSection`, `ListView`) ở đó.
  - `src/components/kinds/menu.rs`: [`MenuItem`]: mục của `Menu` và của `Select`, dữ liệu của `ListEntry::Menu`. Đường dẫn công khai là `widgets::menu`.
  - `src/components/kinds/modal.rs`: [`Placement`]: vị trí nội dung của `Modal`, dữ liệu của `ElementKind::Modal`. Đường dẫn công khai là `macon_ui::widgets::modal::Placement`.
  - `src/components/kinds/popup.rs`: [`Anchor`]: neo của `Popup`, dữ liệu của `ElementKind::Popup`. Đường dẫn công khai là `widgets::popup`.
  - `src/components/kinds/progress.rs`: [`ProgressBar`]: mô tả của thanh tiến độ, dữ liệu của `ElementKind::ProgressBar`. Đường dẫn công khai là `macon_ui::widgets::progress::..`; phần vẽ và hợp đồng với app ở đó.
  - `src/components/kinds/radio.rs`: [`RadioGroup`], [`RadioSpec`], [`Radio`]: mô tả của nhóm chọn một, dữ liệu của `ElementKind::RadioGroup` và `ElementKind::Radio`. Đường dẫn công khai là `macon_ui::widgets::radio::..`; phần vẽ và hợp đồng với app ở đó.
  - `src/components/kinds/slider.rs`: [`Slider`]: mô tả của thanh trượt, dữ liệu của `ElementKind::Slider`. Đường dẫn công khai là `macon_ui::widgets::slider::..`; phần vẽ và hợp đồng với app ở đó. Mọi phép tính trên khoảng và bước ở đây ([`Slider::at`], [`Slider::after`]).
  - `src/components/kinds/split.rs`: [`SplitPane`], [`Pane`], [`SplitSpec`], [`SplitAxis`]: mô tả của `ElementKind::SplitPane` và `ElementKind::Splitter`. Đường dẫn công khai là `macon_ui::widgets::split::..`, nơi có hợp đồng về cỡ, kéo và phím.
  - `src/components/kinds/switch.rs`: [`Switch`]: mô tả của công tắc, dữ liệu của `ElementKind::Switch`. Đường dẫn công khai là `macon_ui::widgets::switch::..`; phần vẽ và hợp đồng với app ở đó.
  - `src/components/kinds/table.rs`: [`Table`], [`TableColumn`], [`TableRow`], [`TableCell`]: mô tả của bảng (U-TABLE). Cây của bảng dựng ở `crate::widgets::table`, hàng vẽ ở `crate::widgets::list`.
  - `src/components/kinds/tabs.rs`: [`TabBar`], [`Tab`], [`StatusBadge`]: mô tả của thanh tab, dữ liệu của `ElementKind::TabBar`. Đường dẫn công khai là `macon_ui::widgets::tabs::..`; hình học, hit-test và phím của `TabBar` cài ở đó.
  - `src/components/kinds/text_area.rs`: [`TextArea`] cùng [`Wrap`] và các giá trị mặc định: mô tả của ô soạn nhiều dòng, dữ liệu của `ElementKind::TextArea`. Đường dẫn công khai là `macon_ui::widgets::text_area::..`.
  - `src/components/kinds/text_input.rs`: [`TextInput`]: mô tả của ô nhập một dòng, dữ liệu của `ElementKind::TextInput`. Đường dẫn công khai là `macon_ui::widgets::text_input::TextInput`.
  - `src/components/kinds/virtual_list.rs` [5 test]: [`VirtualList`], [`VirtualRow`], [`RowHeight`]: mô tả của danh sách ảo (dữ liệu của `ElementKind::VirtualList`), và phép hình học theo chỉ số hàng ([`RowGrid`]). Đường dẫn công khai của ba kiểu đầu là `macon_ui::widgets::virtual_list::..`.
- API (mục `pub` cấp tệp gốc `src/components.rs`):
  - struct: `Element` L427, `InteractionProps` L413, `KeyCapture` L291, `StyleProps` L93
  - enum: `BorderRole` L63, `ElementKind` L141, `SurfaceRole` L44, `Tone` L76
  - `pub use`: `TextRole` L37
- Phương thức (`impl Type`):
  - `ElementKind` (`src/components.rs:244`): `tag` L246
  - `KeyCapture` (`src/components.rs:306`): `with_tab` L329, `with_escape` L336, `with_arrows` L343, `with_enter` L350, `with_page_keys` L357, `with_home_end` L364, `holds` L371
  - `Element` (`src/components.rs:443`): `new` L445, `label` L468, `button` L473, `panel` L483, `row` L490, `column` L495, `stack` L500, `scroll_view` L516, `scroll_row` L540, `with_key` L546, `with_child` L553, `key` L559, `kind` L564, `tag` L569, `children` L574, `width` L585, `height` L592, `fill` L602, `padding` L611, `gap` L619, `align` L626, `justify` L633, `min_size` L640, `max_size` L647, `layout_props` L660, `focusable` L675, `key_capture` L682, `cursor_icon` L690, `on_context_menu` L712, `tooltip` L742, `interaction_props` L754, `text_role` L813, `font_weight` L827, `font_style` L835, `color` L842, `surface` L849, `border` L856, `radius` L863, `tone` L870, `wrap` L877, `disabled` L889, `style_props` L922
  - `CanvasPaint` (`src/components/kinds/canvas.rs:39`): `text_size` L69
  - `Canvas` (`src/components/kinds/canvas.rs:210`): `new` L213, `on_event` L228, `focusable` L239, `key_capture` L248, `ime_cursor_area` L256, `cursor` L264, `paint_key` L273
  - `Checkbox` (`src/components/kinds/checkbox.rs:39`): `new` L43, `label` L53, `state` L59
  - `DockTab` (`src/components/kinds/dock.rs:24`): `new` L27, `status` L37, `closable` L44
  - `Dock` (`src/components/kinds/dock.rs:111`): `new` L118, `min_group` L220, `empty` L227
  - `ImageSource` (`src/components/kinds/image.rs:25`): `new` L27, `placeholder` L35, `region` L48, `density` L56
  - `Image` (`src/components/kinds/image.rs:116`): `new` L118, `fit` L129, `sampling` L136, `opacity` L143
  - `Element` (`src/components/kinds/image.rs:149`): `image` L151
  - `ListItem` (`src/components/kinds/list.rs:43`): `new` L45, `secondary` L61, `leading` L68, `trailing` L75, `selected` L82, `on_activate` L89, `on_context_menu` L98
  - `ListHeader` (`src/components/kinds/list.rs:118`): `new` L121, `collapsed` L132, `on_toggle` L139
  - `ListEntry` (`src/components/kinds/list.rs:168`): `key` L170
  - `MenuItem` (`src/components/kinds/menu.rs:21`): `new` L23, `enabled` L35, `selected` L42
  - `ProgressBar` (`src/components/kinds/progress.rs:16`): `new` L20, `value` L29
  - `RadioGroup` (`src/components/kinds/radio.rs:21`): `new` L25, `options` L40, `selected` L46
  - `Slider` (`src/components/kinds/slider.rs:25`): `new` L29, `range` L41, `step` L51, `value` L58, `min` L68, `max` L74
  - `Pane` (`src/components/kinds/split.rs:52`): `fixed` L55, `fill` L61, `min` L77
  - `SplitPane` (`src/components/kinds/split.rs:92`): `row` L95, `column` L104, `live` L123
  - `Switch` (`src/components/kinds/switch.rs:14`): `new` L18, `label` L28, `is_on` L34
  - `TableColumn` (`src/components/kinds/table.rs:37`): `fixed` L40, `fill` L46, `min` L62, `align_end` L69, `sort` L78
  - `Table` (`src/components/kinds/table.rs:95`): `new` L101, `header_height` L117, `on_sort` L125
  - `TableCell` (`src/components/kinds/table.rs:137`): `new` L139, `text` L144
  - `TableRow` (`src/components/kinds/table.rs:185`): `new` L187, `widget` L208, `selected` L221, `on_activate` L228, `on_context_menu` L237
  - `StatusBadge` (`src/components/kinds/tabs.rs:34`): `new` L36, `text` L47
  - `Tab` (`src/components/kinds/tabs.rs:70`): `new` L72, `status` L84, `closable` L91
  - `TabBar` (`src/components/kinds/tabs.rs:109`): `new` L111, `selected` L124, `tab_width` L135, `tabs` L142, `selected_key` L148, `selected_index` L156
  - `TextArea` (`src/components/kinds/text_area.rs:50`): `new` L53, `placeholder` L72, `wrap` L83, `rows` L91, `on_submit` L100, `max_bytes` L111, `value` L117
  - `TextInput` (`src/components/kinds/text_input.rs:48`): `new` L52, `placeholder` L73, `on_submit` L85, `on_cancel` L93, `max_len` L101, `masked` L112, `value` L118
  - `VirtualRow` (`src/components/kinds/virtual_list.rs:51`): `key` L53
  - `VirtualList` (`src/components/kinds/virtual_list.rs:96`): `new` L99, `overscan` L118, `first_selected` L126, `index_of` L135
- `impl Trait for Type`:
  - `fmt::Debug for TextMeter` (`src/components/kinds/canvas.rs:84`): `fmt`
  - `PartialEq for PaintFn` (`src/components/kinds/canvas.rs:177`): `eq`
  - `fmt::Debug for PaintFn` (`src/components/kinds/canvas.rs:183`): `fmt`
  - `From<bool> for CheckState` (`src/components/kinds/checkbox.rs:21`): `from`
  - `From<String> for TableCell` (`src/components/kinds/table.rs:149`): `from`
  - `From<&str> for TableCell` (`src/components/kinds/table.rs:155`): `from`
  - `std::fmt::Debug for TextInput` (`src/components/kinds/text_input.rs:24`): `fmt`
- Phụ thuộc: `callback`, `dock_model`, `icons`, `id`, `layout_types`, `text_edit`, `themes`
- Được dùng bởi: `app`, `dispatch`, `invalidation`, `layouts`, `paint`, `painter`, `runtime`, `testing`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 18
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `app_headless.rs` (theo import; 2 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `switch.rs` (theo import; 15 test)
  - `system_theme.rs` (theo import; 4 test)
  - `table.rs` (theo import; 4 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `table_widgets.rs` (theo import; 13 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## dispatch

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Chuyển sự kiện input vào cây widget: hit-test, hover/press/click, pointer capture, focus, phím.
- Tệp:
  - `src/dispatch.rs` [8 test]: (gốc module, mô tả ở trên)
  - `src/dispatch/context_menu.rs`: Menu ngữ cảnh ([`Element::on_context_menu`](crate::components::Element::on_context_menu)): nút phải và phím nào xin menu, phần tử nào nhận, và điểm báo cho app. Quy tắc lan ở mục "Menu ngữ cảnh" của `crate::dispatch`.
  - `src/dispatch/dock.rs`: Kéo thả tab của `dock` (ui#96), và phím tương ứng khi thanh tab đang focus.
  - `src/dispatch/sent.rs` [1 test]: Giá trị `RadioGroup` và `Slider` đã phát mà `view` chưa trả lời (U-FORMS).
  - `src/dispatch/slider.rs`: Kéo và phím của `Slider` (U-FORMS).
  - `src/dispatch/split.rs`: Kéo vạch của `split_pane` (U-SPLIT) và của `dock` (U-DOCK): lần kéo đang giữ, cỡ tạm của các ô, và lúc nào thì báo cho app.
  - `src/dispatch/tooltip.rs`: Chú thích ([`Element::tooltip`](crate::components::Element::tooltip)): phần tử nào, và lúc nào thì hiện. Hợp đồng cho app ở `//!` của [`crate::widgets::tooltip`]; chỗ đặt và phần vẽ cũng ở đó.
- API (mục `pub` cấp tệp gốc `src/dispatch.rs`):
  - struct: `Env` L1385, `InputIndex` L650, `InputNode` L540, `InputState` L1156, `PendingSizes` L3753, `Routed` L1402, `UiTimers` L1915
  - enum: `Behavior` L427, `CanvasInput` L1469, `PointerTo` L1484
  - fn: `apply_focus` L1500, `apply_focus_visible` L1518, `area_frames` L4282, `blinking_text_input` L4107, `canvas_ime` L3868, `commit_hover` L2307, `deliver_input` L3969, `event_started` L1339, `focused_text_input` L4115, `frame_committed` L2573, `host_replaced` L1291, `ime_to_focused` L3567, `is_active_row` L917, `key_handled_by_app` L3317, `key_pressed` L3335, `key_released` L3540, `key_target_in_scope` L3426, `next_transition` L3808, `pointer_button` L1834, `pointer_left` L1823, `pointer_moved` L1806, `report_ime_area` L3920, `scroll` L2784, `settle_active` L2717, `settle_capture` L2543, `settle_focus` L1540, `settle_overlays` L1608, `settle_tabs` L2464, `sync_pointer` L1736, `sync_pointer_position` L1357, `sync_text_values` L4210, `take_canvas_input` L3936, `text_area_of` L4065, `text_frames` L4243, `text_input` L3555, `text_input_event` L4133, `text_input_of` L4039, `transitions_pending` L3900, `window_focus_lost` L2529
  - const: `DOUBLE_CLICK` L415
  - mod: `dock` L408, `split` L411, `tooltip` L412
- Phương thức (`impl Type`):
  - `InputIndex` (`src/dispatch.rs:681`): `build` L684
  - `InputIndex` (`src/dispatch.rs:922`): `list_rows` L947, `parent_slot` L952, `node` L957, `hit` L1039, `interactive_ids` L1059, `effective_hit_rect` L1071, `splitter_axis` L1076
  - `InputState` (`src/dispatch.rs:1324`): `view_applied` L1326, `modifiers_changed` L1332
  - `UiTimers` (`src/dispatch.rs:1922`): `cancel` L1925, `cancel_click` L1932, `arm_click` L1939, `take_cancelled` L1944, `take_click` L1949, `take_tab_scroll` L1967, `take_tooltip` L1985, `clear` L1990, `click_len` L1999 (test-only), `cancelled` L2005 (test-only)
  - `PendingSizes` (`src/dispatch.rs:3758`): `new` L3759
  - `Sent` (`src/dispatch/sent.rs:13`): `get` L14, `set` L21, `clear` L28
  - `SliderDrag` (`src/dispatch/slider.rs:37`): `holds` L39
  - `SplitState` (`src/dispatch/split.rs:48`): `holds` L50
  - `Tooltip` (`src/dispatch/tooltip.rs:55`): `focused` L57, `fired` L67
- `impl Trait for Type`:
  - `Default for InputIndex` (`src/dispatch.rs:667`): `default`
  - `Default for InputState` (`src/dispatch.rs:1297`): `default`
  - `ClickTimers for HostClickTimers` (`src/dispatch.rs:2016`): `cancel`, `arm`
- Phụ thuộc: `callback`, `components`, `dock_model`, `host`, `id`, `keyboard`, `layout_types`, `layouts`, `painter`, `runtime`, `shortcuts`, `text_edit`, `themes`, `widget_state`, `widgets`
- Được dùng bởi: `app`
- Test đơn vị trong module (`#[test]`): 9
- Test tích hợp (`tests/`):
  - `dispatch.rs` (theo tên; 99 test)

## dock_model

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Mô hình thuần của dock (U-DOCK bước D0): cây khung chia mà mỗi lá là một nhóm tab, sửa bằng lệnh.
- Tệp:
  - `src/dock_model.rs`: (gốc module, mô tả ở trên)
  - `src/dock_model/random_tests.rs` (test-only) [1 test]: Chuỗi thao tác ngẫu nhiên (seed cố định) so với một mô hình tham chiếu viết riêng: cây đệ quy `Ref`, không dùng chung mã sửa cây với `DockTree`. Mỗi nút tham chiếu mang một nhãn; `Ids` kiểm nhãn ↔ id thật không đổi và id mới không trùng id từng có.
  - `src/dock_model/tests.rs` (test-only) [19 test]: (test đơn vị)
- API (mục `pub` cấp tệp gốc `src/dock_model.rs`):
  - struct: `DockGroup` L182, `DockSplit` L188, `DockTree` L199, `GroupId` L26, `SplitId` L37
  - enum: `DockAction` L84, `DockError` L108, `DockNode` L176, `DockSide` L48, `DockSpec` L152, `DockTarget` L62
  - const: `MAX_DEPTH` L18, `MAX_RATIO` L20, `MIN_RATIO` L19
- Phương thức (`impl Type`):
  - `GroupId` (`src/dock_model.rs:28`): `number` L30
  - `SplitId` (`src/dock_model.rs:39`): `number` L41
  - `DockTree` (`src/dock_model.rs:207`): `new` L210, `root` L228, `group` L232, `split` L236, `group_of` L242, `insert` L250, `apply` L261, `to_spec` L294, `from_spec` L337
- `impl Trait for Type`:
  - `fmt::Display for DockError` (`src/dock_model.rs:129`): `fmt`
  - `std::error::Error for DockError` (`src/dock_model.rs:147`): (không có `fn`)
- Phụ thuộc: `id`, `layout_types`
- Được dùng bởi: `components`, `dispatch`, `widgets`
- Test đơn vị trong module (`#[test]`): 20
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## host

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Cổng ra môi trường chạy: [`UiHost`] (đo chữ, hẹn giờ, vẽ, con trỏ, IME, clipboard) cùng hai trait đo chữ nó cần ([`TextMeasure`], [`CaretMetrics`]), và cài đặt cho `Context`, `TextSystem` của engine. Module lá: chỉ phụ thuộc engine.
- Tệp: `src/host.rs`
- API (mục `pub` cấp tệp gốc `src/host.rs`):
  - trait: `CaretMetrics` L34, `TextMeasure` L23, `UiHost` L48
- `impl Trait for Type`:
  - `UiHost for Context` (`src/host.rs:177`): `measure_text`, `request_redraw`, `request_redraw_after`, `set_timer_after`, `cancel_timer`, `set_redraw_mode`, `draw`, `set_cursor`, `set_ime_cursor_area`, `proxy`, `exit`, `text_generation`, `set_clipboard_text`, `request_clipboard_text`, `set_ime_allowed`, `window_command`, `system_theme`, `create_texture`, `update_texture`, `destroy_texture`, `max_texture_dimension`
  - `TextMeasure for Context` (`src/host.rs:248`): `measure`
  - `TextMeasure for UiHost + '_` (`src/host.rs:256`): `measure`
  - `TextMeasure for TextSystem` (`src/host.rs:262`): `measure`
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
  - `tabs.rs` (theo import; 58 test)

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
- Được dùng bởi: `app`, `capture`, `components`, `dispatch`, `dock_model`, `keyboard`, `layouts`, `paint`, `painter`, `retained`, `runtime`, `testing`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 8
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `custom_header.rs` (theo import; 9 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `radio.rs` (theo import; 24 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `table.rs` (theo import; 4 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `table_widgets.rs` (theo import; 13 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## invalidation

- Hiển thị: `pub mod`
- Trách nhiệm: Hợp đồng Invalidation của retained UI (experimental; ADR 0017 QĐ-1, QĐ-2, QĐ-3 phần quy tắc, QĐ-6).
- Tệp: `src/invalidation.rs`
- API (mục `pub` cấp tệp gốc `src/invalidation.rs`):
  - struct: `Invalidation` L282, `InvalidationCounts` L373
- Phương thức (`impl Type`):
  - `Invalidation` (`src/invalidation.rs:284`): `union` L299, `contains` L305, `intersects` L311, `is_empty` L317
- `impl Trait for Type`:
  - `BitOr for Invalidation` (`src/invalidation.rs:322`): `bitor`
  - `BitOrAssign for Invalidation` (`src/invalidation.rs:330`): `bitor_assign`
  - `fmt::Debug for Invalidation` (`src/invalidation.rs:336`): `fmt`
- Phụ thuộc: `components`, `layout_types`, `widget_state`
- Được dùng bởi: `app`, `runtime`
- Test đơn vị trong module (`#[test]`): 24
- Test tích hợp (`tests/`):
  - `invalidation_counts.rs` (theo tên; 1 test)

## invalidation_model

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Test của bit invalidation sinh trong dựng lại (U-R2; ADR 0017 QĐ-2, QĐ-5 (A)); chỉ biên dịch khi test.
- Tệp: `src/invalidation_model.rs` (test-only)
- API (mục `pub` cấp tệp gốc `src/invalidation_model.rs`): (không có)
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: (không module nào trong crate)
- Test đơn vị trong module (`#[test]`): 28
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## keyboard

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Máy trạng thái bàn phím của lớp UI: phím đang giữ đi đâu, `TextInput` kế tiếp thuộc lần nhấn nào, và yêu cầu focus đang chờ.
- Tệp: `src/keyboard.rs`
- API (mục `pub` cấp tệp gốc `src/keyboard.rs`):
  - struct: `FocusIndex` L357, `Keyboard` L179, `PendingFocus` L156
  - enum: `KeyDest` L96
- Phương thức (`impl Type`):
  - `PendingFocus` (`src/keyboard.rs:160`): `request` L162, `cancel` L167, `take` L172
  - `Keyboard` (`src/keyboard.rs:188`): `pressed` L204, `route_of` L233, `mute` L240, `is_muted` L247, `repeated` L254, `released` L270, `has_text` L286, `take_text` L292, `expire_text` L297, `frame_committed` L307, `window_focus_lost` L324
  - `FocusIndex` (`src/keyboard.rs:367`): `new` L369, `with_rows` L380, `with_hidden` L392, `is_hidden` L398, `hidden_capacity` L406 (test-only), `order` L411 (test-only), `contains` L415, `step` L421, `skip_subtree` L442
- Phụ thuộc: `id`
- Được dùng bởi: `dispatch`, `runtime`
- Test đơn vị trong module (`#[test]`): 16
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## layout_types

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Kiểu thuộc tính layout ([`Length`], [`Insets`], [`Align`], [`Justify`], [`LayoutProps`]), trần kích thước [`MAX_DIMENSION`], trục chia [`SplitAxis`] và phép giao hình chữ nhật [`intersect`]: module lá, mọi tầng dùng được.
- Tệp: `src/layout_types.rs`
- API (mục `pub` cấp tệp gốc `src/layout_types.rs`):
  - struct: `ColumnSpan` L223, `Insets` L66, `LayoutProps` L147
  - enum: `Align` L115, `Justify` L130, `Length` L17, `SplitAxis` L30
  - fn: `intersect` L205, `sane` L189
  - const: `MAX_DIMENSION` L185
- Phương thức (`impl Type`):
  - `SplitAxis` (`src/layout_types.rs:37`): `along` L39, `extent` L47, `shifted` L55
  - `Insets` (`src/layout_types.rs:77`): `all` L82, `symmetric` L87, `new` L92, `horizontal` L102, `vertical` L107
- `impl Trait for Type`:
  - `Default for LayoutProps` (`src/layout_types.rs:166`): `default`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `components`, `dispatch`, `dock_model`, `icons`, `invalidation`, `layouts`, `painter`, `styles`, `widgets`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## layouts

- Hiển thị: `pub mod`
- Trách nhiệm: Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
- Tệp:
  - `src/layouts.rs` [22 test]: (gốc module, mô tả ở trên)
  - `src/layouts/dock.rs` [2 test]: Hình học của `dock` (U-DOCK): từ cây ô phẳng và tỉ lệ tới chỗ của từng thanh tab, nội dung và vạch.
  - `src/layouts/split.rs` [6 test]: Hình học thuần của `split_pane` (U-SPLIT): chia một trục cho các ô có cỡ tối thiểu, và dời một vạch.
- API (mục `pub` cấp tệp gốc `src/layouts.rs`):
  - struct: `FixedAdvanceMeasure` L52, `LayoutInput` L373, `LayoutNode` L247, `LayoutTree` L332, `ScrollInfo` L149
  - enum: `LayoutError` L396
  - fn: `layout` L1139, `snap_to_pixel` L433
  - `pub use`: `Align` L29, `Insets` L29, `Justify` L29, `LayoutProps` L29, `Length` L29, `MAX_DIMENSION` L29, `TextMeasure` L28
- Phương thức (`impl Type`):
  - `FixedAdvanceMeasure` (`src/layouts.rs:56`): `new` L58
  - `LayoutNode` (`src/layouts.rs:288`): `new` L292
  - `LayoutTree` (`src/layouts.rs:337`): `from_nodes` L340, `nodes` L350, `get` L355, `len` L360, `is_empty` L365
  - `LayoutInput` (`src/layouts.rs:382`): `new` L384
- `impl Trait for Type`:
  - `Default for FixedAdvanceMeasure` (`src/layouts.rs:63`): `default`
  - `TextMeasure for FixedAdvanceMeasure` (`src/layouts.rs:108`): `measure`
  - `fmt::Display for LayoutError` (`src/layouts.rs:403`): `fmt`
  - `std::error::Error for LayoutError` (`src/layouts.rs:416`): `source`
  - `From<ReconcileError> for LayoutError` (`src/layouts.rs:425`): `from`
- Phụ thuộc: `components`, `host`, `id`, `layout_types`, `runtime`, `themes`
- Được dùng bởi: `app`, `dispatch`, `paint`, `painter`, `testing`, `widgets`
- Test đơn vị trong module (`#[test]`): 30
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `examples_narrow.rs` (theo import; 2 test)
  - `font_weight.rs` (theo import; 7 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `icons.rs` (theo import; 30 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `switch.rs` (theo import; 15 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_widgets.rs` (theo import; 13 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## paint

- Hiển thị: `pub mod`
- Trách nhiệm: Vẽ cây phần tử đã có layout thành [`DisplayList`] của engine (U4: Panel, Label, Button).
- Tệp:
  - `src/paint.rs` [2 test]: (gốc module, mô tả ở trên)
  - `src/paint/alloc_oracle.rs` (test-only) [10 test]: Oracle của U-ALLOC (`changes/U-ALLOC.md` mục 4, 5); chỉ biên dịch khi test.
- API (mục `pub` cấp tệp gốc `src/paint.rs`):
  - struct: `PaintInput` L68
  - fn: `paint` L194
  - `pub use`: `PaintError` L63
- Phương thức (`impl Type`):
  - `PaintInput` (`src/paint.rs:97`): `new` L99, `with_focused` L154, `with_window_focused` L161, `with_text_generation` L168
- Phụ thuộc: `components`, `id`, `layouts`, `painter`, `runtime`, `themes`, `widgets`
- Được dùng bởi: `app`
- Test đơn vị trong module (`#[test]`): 12
- Test tích hợp (`tests/`):
  - `paint.rs` (theo tên; 50 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `dock.rs` (theo import; 31 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `scroll.rs` (theo import; 82 test)
  - `skel.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_mask.rs` (theo import; 17 test)

## painter

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Primitive vẽ dùng chung: bộ gom lệnh [`Painter`], ngữ cảnh của một nút [`NodeCtx`], lỗi [`PaintError`] và các hàm tiện ích (điều kiện thấy được, hộp vòng focus, bo góc, alpha). Mọi hàm vẽ của `widgets` nhận `Painter`; thứ tự vẽ, clip phẳng và lượt duyệt cây ở [`paint`](crate::paint).
- Tệp: `src/painter.rs`
- API (mục `pub` cấp tệp gốc `src/painter.rs`):
  - struct: `NodeCtx` L265, `PaintEnv` L278, `Painter` L288
  - enum: `PaintError` L23, `PaintPart` L52
  - type: `Trace` L70 (test-only), `TracedCommand` L65 (test-only)
  - fn: `corner_radius` L247, `focus_ring_box` L208, `focus_ring_width` L198, `has_area` L221, `non_negative` L242, `overlaps` L234, `scale_alpha` L255, `visible` L193
  - mod: `counts` L82 (test-only)
- Phương thức (`impl Type`):
  - `Painter` (`src/painter.rs:310`): `new` L311, `traced` L332 (test-only), `set_owner` L344 (test-only), `set_owner` L349, `set_clip` L352, `snap` L357, `rect` L362, `path` L367, `text` L372, `image` L377, `clip_group` L383, `surface_color` L442, `border_of` L460, `text_color` L470, `backdrop_over` L476, `text_color_over` L482, `on_color_over` L492, `fade` L504, `finish` L512
- `impl Trait for Type`:
  - `fmt::Display for PaintError` (`src/painter.rs:32`): `fmt`
  - `std::error::Error for PaintError` (`src/painter.rs:46`): (không có `fn`)
- Phụ thuộc: `components`, `id`, `layout_types`, `layouts`, `themes`
- Được dùng bởi: `dispatch`, `paint`, `widgets`
- Test đơn vị trong module (`#[test]`): 6
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## retained

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Cây giữ lại (retained) nội bộ: arena nút với định danh [`NodeId`] và khoá segment của một đời nút.
- Tệp: `src/retained.rs`
- API (mục `pub` cấp tệp gốc `src/retained.rs`):
  - struct: `Arena` L53, `NodeId` L26
  - enum: `SegmentRole` L187
  - fn: `segment_key` L232, `widget_hash` L208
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
  - `src/runtime.rs` [40 test]: (gốc module, mô tả ở trên)
  - `src/runtime/cx.rs`: Định nghĩa [`UiCx`]: ngữ cảnh mà trait [`Ui`](crate::runtime::Ui) nhận trong chữ ký, nên kiểu khai báo ở đây; các phương thức của nó cài ở `crate::app` (chúng gọi `dispatch`). `runtime` không gọi phương thức nào của nó.
- API (mục `pub` cấp tệp gốc `src/runtime.rs`):
  - struct: `KeyPress` L295, `ReconcileReport` L384, `ResolvedWidget` L78, `UiRuntime` L455
  - enum: `EventFlow` L285, `ReconcileError` L50
  - trait: `Ui` L324
  - fn: `resolve_ids` L92
  - `pub use`: `WidgetState` L40
- Phương thức (`impl Type`):
  - `KeyPress` (`src/runtime.rs:304`): `new` L306
  - `UiRuntime` (`src/runtime.rs:535`): `new` L537, `reconcile` L548, `len` L1066, `is_empty` L1071, `contains` L1076, `state` L1081, `state_mut` L1086, `capture` L1091, `capture_mut` L1096, `focused` L1156, `hovered` L1161, `scroll_offset` L1202
- `impl Trait for Type`:
  - `fmt::Display for ReconcileError` (`src/runtime.rs:60`): `fmt`
  - `std::error::Error for ReconcileError` (`src/runtime.rs:74`): (không có `fn`)
  - `Iterator for Preorder` (`src/runtime.rs:208`): `next`
  - `fmt::Debug for Interrupted` (`src/runtime.rs:516`): `fmt`
  - `fmt::Debug for UiCx` (`src/runtime/cx.rs:40`): `fmt`
- Phụ thuộc: `capture`, `components`, `host`, `id`, `invalidation`, `keyboard`, `retained`, `text_edit`, `themes`, `widget_state`
- Được dùng bởi: `app`, `dispatch`, `layouts`, `paint`, `testing`, `widgets`
- Test đơn vị trong module (`#[test]`): 40
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `app_headless.rs` (theo import; 2 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `system_theme.rs` (theo import; 4 test)
  - `table.rs` (theo import; 4 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `table_widgets.rs` (theo import; 13 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## shortcuts

- Hiển thị: `pub mod`
- Trách nhiệm: Phím tắt (experimental): tổ hợp phím [`KeyChord`], cách đọc/ghi chuỗi như `"Ctrl+Shift+T"`, và bảng ràng buộc [`Shortcuts`] từ tổ hợp phím sang thông điệp của ứng dụng.
- Tệp: `src/shortcuts.rs`
- API (mục `pub` cấp tệp gốc `src/shortcuts.rs`):
  - struct: `KeyChord` L120, `Shortcuts` L330
  - enum: `ChordKey` L91, `ChordParseError` L131
- Phương thức (`impl Type`):
  - `KeyChord` (`src/shortcuts.rs:162`): `key` L164, `ctrl` L169, `shift` L174, `alt` L179, `logo` L184, `parse` L204, `matches` L277, `label` L297
  - `Shortcuts` (`src/shortcuts.rs:342`): `new` L344, `bind` L355, `iter` L365, `len` L370, `is_empty` L375
  - `Shortcuts` (`src/shortcuts.rs:380`): `lookup` L382
- `impl Trait for Type`:
  - `Hash for ChordKey` (`src/shortcuts.rs:99`): `hash`
  - `fmt::Display for ChordParseError` (`src/shortcuts.rs:144`): `fmt`
  - `std::error::Error for ChordParseError` (`src/shortcuts.rs:160`): (không có `fn`)
  - `Default for Shortcuts` (`src/shortcuts.rs:334`): `default`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `app`, `dispatch`, `testing`
- Test đơn vị trong module (`#[test]`): 33
- Test tích hợp (`tests/`):
  - `dispatch.rs` (theo import; 99 test)

## split_model

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Mô hình ngẫu nhiên của `split_pane` (U-SPLIT, bước 7); chỉ biên dịch khi test.
- Tệp: `src/split_model.rs` (test-only)
- API (mục `pub` cấp tệp gốc `src/split_model.rs`): (không có)
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: (không module nào trong crate)
- Test đơn vị trong module (`#[test]`): 1
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## styles

- Hiển thị: `pub mod`
- Trách nhiệm: Typed style API, design tokens (màu, typography, spacing, radius).
- Tệp: `src/styles.rs`
- API (mục `pub` cấp tệp gốc `src/styles.rs`):
  - struct: `ContrastIssue` L122
  - fn: `audit_text_contrast` L833, `blend_over` L92, `contrast_ratio` L105, `hex` L24, `relative_luminance` L98
  - const: `WCAG_AA_NON_TEXT` L21, `WCAG_AA_NORMAL_TEXT` L17
- Phương thức (`impl Type`):
  - `ContrastIssue` (`src/styles.rs:139`): `new` L141
- Phụ thuộc: `layout_types`
- Được dùng bởi: `themes`
- Test đơn vị trong module (`#[test]`): 65
- Test tích hợp (`tests/`):
  - `checkbox.rs` (theo import; 19 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `icons.rs` (theo import; 30 test)
  - `list.rs` (theo import; 53 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `paint.rs` (theo import; 50 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `switch.rs` (theo import; 15 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)

## testing

- Hiển thị: `pub mod`
- Trách nhiệm: Công cụ test cho lớp UI (experimental): kết xuất `DisplayList` thành văn bản để so golden, so golden an toàn, [`FakeHost`] là môi trường giả cho [`UiHost`](crate::app::UiHost), và [`Harness`] chạy cả một [`UiApp`](crate::app::UiApp) trên `FakeHost` với thời gian ảo (có sẵn hàm bơm input: `click`, `press`, `type_text`...) và [`audit_targets`] kiểm vùng bấm tối thiểu.
- Tệp:
  - `src/testing/audit.rs`: Kiểm tra cỡ chữ trên `DisplayList` (WCAG: chữ giao diện không nhỏ hơn mức tối thiểu).
  - `src/testing/harness.rs` [2 test]: [`Harness`]: chạy một [`UiApp`] trên [`FakeHost`] với thời gian ảo, thuần CPU (không font, không GPU).
  - `src/testing/host.rs`: [`FakeHost`]: môi trường giả cho [`UiHost`], dùng thời gian ảo.
  - `src/testing/mod.rs` [8 test]: (gốc module, mô tả ở trên)
  - `src/testing/scripted.rs`: Chạy một [`UiApp`] trên `headless` THẬT của engine với kịch bản input theo thời gian ảo: cùng vòng lặp, `Context`, hẹn giờ và `Proxy` như đường cửa sổ, nhưng không cửa sổ và (với [`UiApp::with_draw`]`(false)`) không GPU. Đo chữ bằng `Context::measure_text` thật nên cần font hệ thống; thiếu font thì chạy trả `Error::Font` (test in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`).
  - `src/testing/targets.rs` [2 test]: [`audit_targets`]: kiểm vùng bấm tối thiểu (WCAG 2.5.8) của các widget nhận click hoặc focus.
- API (mục `pub` cấp tệp gốc `src/testing/mod.rs`):
  - fn: `assert_golden` L215, `dump_display_list` L202
  - `pub use`: `FakeClipboardWrite` L26, `FakeHost` L26, `FiredTimer` L26, `Harness` L25, `HarnessBuilder` L25, `ScriptedRun` L27, `TargetIssue` L28, `TextSizeIssue` L24, `audit_targets` L28, `audit_text_sizes` L24, `click_events` L27, `run_scripted` L27, `run_scripted_app` L27
- Phương thức (`impl Type`):
  - `TextSizeIssue` (`src/testing/audit.rs:20`): `new` L22
  - `Harness` (`src/testing/harness.rs:48`): `new` L54, `builder` L60, `with_focus_escape` L87, `send` L96, `send_before_redraw` L105, `post` L121, `click` L143, `click_at` L159, `press` L179, `key` L196, `type_text` L209, `ime_preedit` L214, `hover` L222, `scroll_at` L228, `put_clipboard` L236, `set_clipboard_available` L242, `set_clipboard_write` L248, `window_focus` L254, `focused` L259, `click_count` L264, `interactive_ids` L271, `advance` L286, `render` L337, `presented` L351, `exited` L356, `redraw_count` L361, `view_count` L366, `draw_count` L371, `app` L376, `app_mut` L382, `ui_app` L387, `layout` L414, `rect_of` L419, `host` L424
  - `HarnessBuilder` (`src/testing/harness.rs:493`): `scale` L499, `measure` L506, `caret_metrics` L513, `start` L522
  - `FakeHost` (`src/testing/host.rs:103`): `new` L105, `with_measure` L110, `set_caret_metrics` L141, `now` L152, `advance` L158, `next_deadline` L164, `advance_to` L171, `take_redraw_request` L187, `pending_draw` L195, `take_draw` L202, `end_event` L212, `ime_allowed_calls` L226, `ime_area` L231, `cursor` L236, `exited` L241, `set_system_theme` L246, `redraw_mode` L251, `pending_timers` L256, `begin_event` L265, `take_clipboard_answer` L285, `clipboard` L304, `put_clipboard` L309, `set_clipboard_available` L316, `set_clipboard_write` L322
- `impl Trait for Type`:
  - `std::fmt::Debug for Harness` (`src/testing/harness.rs:541`): `fmt`
  - `Default for FakeHost` (`src/testing/host.rs:333`): `default`
  - `std::fmt::Debug for FakeHost` (`src/testing/host.rs:339`): `fmt`
  - `TextMeasure for FakeHost` (`src/testing/host.rs:358`): `measure`
  - `UiHost for FakeHost` (`src/testing/host.rs:364`): `measure_text`, `request_redraw`, `request_redraw_after`, `set_timer_after`, `cancel_timer`, `set_redraw_mode`, `draw`, `set_cursor`, `set_ime_allowed`, `set_ime_cursor_area`, `proxy`, `exit`, `system_theme`, `text_generation`, `caret_metrics`, `set_clipboard_text`, `request_clipboard_text`
  - `App for Counting` (`src/testing/scripted.rs:47`): `event`
- Phụ thuộc: `app`, `components`, `id`, `layouts`, `runtime`, `shortcuts`, `widgets`
- Được dùng bởi: (không module nào trong crate)
- Test đơn vị trong module (`#[test]`): 12
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `custom_header.rs` (theo import; 9 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `examples_narrow.rs` (theo import; 2 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `icons.rs` (theo import; 30 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `radio.rs` (theo import; 24 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `switch.rs` (theo import; 15 test)
  - `system_theme.rs` (theo import; 4 test)
  - `table.rs` (theo import; 4 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `table_widgets.rs` (theo import; 13 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## text_edit

- Hiển thị: `pub mod`
- Trách nhiệm: Lõi soạn văn bản thuần (U8a): trạng thái, lệnh và phép biến đổi, không phụ thuộc layout, font hay GPU.
- Tệp:
  - `src/text_edit.rs` [17 test]: (gốc module, mô tả ở trên)
  - `src/text_edit/history.rs`: Lịch sử hoàn tác của [`TextEditState`](super::TextEditState): các bước sửa dạng "thay `removed` tại `start` bằng `inserted`", có trần số bước và số byte (U-TEXT-UNDO).
- API (mục `pub` cấp tệp gốc `src/text_edit.rs`):
  - struct: `EditOutcome` L150, `Preedit` L48, `TextEditState` L176
  - enum: `EditCommand` L99, `Motion` L81
  - fn: `command_for_key` L801
  - `pub use`: `UNDO_GROUP_BYTES` L40, `UNDO_MAX_BYTES` L40, `UNDO_MAX_STEPS` L40
- Phương thức (`impl Type`):
  - `Preedit` (`src/text_edit.rs:55`): `new` L57
  - `TextEditState` (`src/text_edit.rs:249`): `new` L252, `multiline` L275, `is_multiline` L289, `with_max_bytes` L301, `max_bytes` L310, `with_max_len` L317, `with_masked` L333, `is_masked` L342, `max_len` L381, `text` L386, `caret` L391, `selection` L396, `selected_text` L401, `preedit` L406, `display` L416, `set_text` L444, `apply` L461
- `impl Trait for Type`:
  - `PartialEq for TextEditState` (`src/text_edit.rs:201`): `eq`
  - `Eq for TextEditState` (`src/text_edit.rs:227`): (không có `fn`)
  - `std::fmt::Debug for TextEditState` (`src/text_edit.rs:231`): `fmt`
  - `std::fmt::Debug for History` (`src/text_edit/history.rs:96`): `fmt`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `components`, `dispatch`, `runtime`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 17
- Test tích hợp (`tests/`):
  - `text_edit.rs` (theo tên; 65 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)

## themes

- Hiển thị: `pub mod`
- Trách nhiệm: Theme Light/Dark (experimental): bộ token màu, bo góc, khoảng cách, chữ, chuyển động.
- Tệp:
  - `src/themes.rs` [22 test]: (gốc module, mô tả ở trên)
  - `src/themes/roles.rs`: Vai trò chữ [`TextRole`]: khoá chọn kiểu chữ trong `Typography`. Ở module con này để `themes` không phụ thuộc `components`; đường dẫn công khai là `macon_ui::components::TextRole` (`components` re-export).
- API (mục `pub` cấp tệp gốc `src/themes.rs`):
  - struct: `ColorTokens` L72, `ContrastCheck` L156, `ControlTokens` L449, `MotionTokens` L532, `RadiusTokens` L322, `SpacingTokens` L348, `StateLayers` L49, `Theme` L564, `Typography` L384
  - enum: `ColorRole` L115, `ThemeMode` L39
- Phương thức (`impl Type`):
  - `StateLayers` (`src/themes.rs:58`): `new` L60
  - `ContrastCheck` (`src/themes.rs:167`): `new` L169, `ratio` L174, `passes` L179
  - `ColorTokens` (`src/themes.rs:184`): `text_pairs` L186, `all` L207, `named` L226, `role` L240, `contrast_checks` L273
  - `RadiusTokens` (`src/themes.rs:333`): `new` L335
  - `SpacingTokens` (`src/themes.rs:361`): `new` L376
  - `Typography` (`src/themes.rs:403`): `caption_style` L409, `body_style` L414, `title_style` L419, `headline_style` L424, `mono_style` L429, `style_for` L435
  - `ControlTokens` (`src/themes.rs:479`): `new` L485, `target_sizes` L517
  - `MotionTokens` (`src/themes.rs:543`): `new` L545
  - `Theme` (`src/themes.rs:581`): `light` L583, `dark` L615
- `impl Trait for Type`:
  - `Default for Theme` (`src/themes.rs:700`): `default`
- Phụ thuộc: `styles`
- Được dùng bởi: `app`, `components`, `dispatch`, `icons`, `layouts`, `paint`, `painter`, `runtime`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 22
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `dock.rs` (theo import; 31 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `font_weight.rs` (theo import; 7 test)
  - `icons.rs` (theo import; 30 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `switch.rs` (theo import; 15 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_mask.rs` (theo import; 17 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## widget_state

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: State mà [`UiRuntime`](crate::runtime::UiRuntime) giữ giữa các khung, theo widget hay cho cả cửa sổ: kiểu dữ liệu cùng các luật thuần trên chính dữ liệu đó. `runtime` giữ và ghi qua setter của nó; `widgets` và `dispatch` đọc khi vẽ và xử lý sự kiện. Module này không biết ai dùng nó.
- Tệp:
  - `src/widget_state.rs`: (gốc module, mô tả ở trên)
  - `src/widget_state/canvas.rs` [13 test]: Trạng thái theo **đời** canvas ([`Life`], [`CanvasLife`]): bộ nhớ đệm lệnh vẽ, điều đã báo cho bộ nhận, thông báo mất trạng thái còn chờ giao, cùng chuỗi nhấp dùng chung cho mọi widget ([`ClickChain`]). `runtime` giữ nó và kết thúc đời lúc `reconcile`; hợp đồng của painter (K1–K8) và đường đi của sự kiện ở tài liệu [`widgets::canvas`](crate::widgets::canvas).
  - `src/widget_state/scroll.rs` [2 test]: Yêu cầu cuộn vào tầm nhìn đang chờ ([`PendingScroll`]) và bộ phân xử các nguồn cuộn ([`ScrollIntent::arbitrate`]). Quy tắc và bảng ở mục "Phân xử" của tài liệu [`widgets::scroll`](crate::widgets::scroll), nơi cũng thực hiện yêu cầu.
  - `src/widget_state/virtual_list.rs`: [`VirtualState`]: phần mà runtime giữ theo **đời** của một node danh sách ảo. Nằm ngoài `WidgetState`: `WidgetState` được so và chép theo từng nút ở mỗi khung, còn phần này chỉ danh sách ảo có.
- API (mục `pub` cấp tệp gốc `src/widget_state.rs`):
  - struct: `AreaCaret` L91, `RevealKey` L59, `WidgetState` L20
  - mod: `canvas` L10, `scroll` L11, `virtual_list` L12
- Phương thức (`impl Type`):
  - `RevealKey` (`src/widget_state.rs:66`): `of` L67
  - `AreaCaret` (`src/widget_state.rs:98`): `goal` L100, `upstream` L105, `with_revealed` L110, `with_goal_for_test` L117 (test-only), `with_revealed_for_test` L124 (test-only)
  - `CanvasLife` (`src/widget_state/canvas.rs:247`): `fingerprint` L255 (test-only), `retire` L275, `click_lost` L302, `next_farewell` L316, `farewell` L322, `has_farewells` L327, `take_retired_timers` L332, `click_step` L340, `click_count` L444, `hit` L449, `put` L460, `retain` L465, `ids` L471 (test-only), `size_event` L492, `size_delivered` L506, `ime_reported` L520 (test-only), `ime_changed` L532, `ime_delivered` L537, `forget_host_ime` L543, `ime_forget` L551
  - `PendingScroll` (`src/widget_state/scroll.rs:22`): `take_for_frame` L26, `take_caret` L39, `needs_layout` L53
  - `ScrollIntent` (`src/widget_state/scroll.rs:85`): `arbitrate` L88
- `impl Trait for Type`:
  - `ClickTimers for RetiredTimers` (`src/widget_state/canvas.rs:179`): `cancel`, `arm`
  - `ClickTimers for NoTimers` (`src/widget_state/canvas.rs:192`): `cancel`, `arm`
  - `Clone for CanvasLife` (`src/widget_state/canvas.rs:234`): `clone`
- Phụ thuộc: `components`, `id`, `text_edit`, `themes`
- Được dùng bởi: `app`, `dispatch`, `invalidation`, `runtime`, `widgets`
- Test đơn vị trong module (`#[test]`): 15
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets

- Hiển thị: `pub mod`
- Trách nhiệm: Các widget cụ thể và "điểm nối" để thêm widget mới ít xung đột nhất khi nhiều WP chạy song song.
- Tệp:
  - `src/widgets/button.rs`: Vẽ `Button`: nền theo sắc thái, lớp trạng thái hover/pressed, chữ căn giữa.
  - `src/widgets/canvas.rs` [7 test]: `Canvas`: widget để app tự vẽ (chỗ cắm của `term_view` ở macon-term).
  - `src/widgets/checkbox.rs`: `Checkbox` (experimental, U-CHECKBOX): ô đánh dấu có nhãn.
  - `src/widgets/dock.rs`: `Dock` (experimental, U-DOCK): khung bảng ghép được. Vùng chứa chia lồng nhau, mỗi ô là một nhóm tab.
  - `src/widgets/image.rs` [5 test]: Phần tử ảnh (U-IMAGE): đặt một texture của ứng dụng vào vùng nội dung theo lưới pixel và vẽ nó trên nền `surface`.
  - `src/widgets/label.rs`: Vẽ `Label`: một đoạn chữ đặt tại góc vùng nội dung.
  - `src/widgets/list.rs` [49 test]: `ListView`: danh sách có nhóm và mục chọn (U-LIST), dùng cho thanh bên (spec 7.2) và bảng lệnh.
  - `src/widgets/menu.rs`: `Menu`: danh sách lệnh trong một lớp phủ neo. U-POPUP.
  - `src/widgets/mod.rs`: (gốc module, mô tả ở trên)
  - `src/widgets/modal.rs`: `Modal`: lớp phủ bẫy focus (hộp xác nhận, bảng lệnh). U-OVERLAY.
  - `src/widgets/panel.rs`: Vẽ nền và viền của vùng chứa (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) và của `Label` có nền.
  - `src/widgets/popup.rs`: `Popup`: lớp phủ neo vào một widget hay một điểm (nền của menu, ô chọn). U-POPUP.
  - `src/widgets/progress.rs`: `ProgressBar` (experimental, U-FORMS): thanh tiến độ xác định.
  - `src/widgets/radio.rs`: `RadioGroup` (experimental, U-FORMS): nhóm chọn đúng một mục.
  - `src/widgets/scroll.rs`: `ScrollView` dọc (U7) và `ScrollRow` ngang (ui#96): vẽ thanh cuộn, và hai bước chốt khung của cuộn (ghi độ lệch đã kẹp về runtime, thực hiện yêu cầu "cuộn vào tầm nhìn").
  - `src/widgets/select.rs`: `Select`: nút hiện giá trị đang chọn, mở một [`Menu`] để đổi. U-POPUP.
  - `src/widgets/slider.rs`: `Slider` (experimental, U-FORMS): thanh trượt chọn một số trong một khoảng.
  - `src/widgets/split.rs`: `SplitPane` (experimental, U-SPLIT): nhiều cột hay hàng, giữa hai ô kề nhau có một vạch kéo để đổi cỡ.
  - `src/widgets/switch.rs`: `Switch` (experimental, U-FORMS): công tắc bật/tắt có nhãn.
  - `src/widgets/table.rs`: `Table` (experimental, U-TABLE): bảng nhiều cột, kéo vạch ở tiêu đề để đổi cỡ cột, hàng ảo hoá.
  - `src/widgets/tabs.rs` [4 test]: Thanh tab ([`TabBar`], U-TABS): mô tả, hình học, vẽ và logic sự kiện thuần.
  - `src/widgets/tabs/frame_tests.rs` (test-only) [2 test]: Test thuộc tính ngẫu nhiên của các vùng bấm trong `TabFrame` (Codex tabs-r4, `changes/U-TABS.md` mục "Codex tabs-r4").
  - `src/widgets/tabs/model_tests.rs` (test-only) [1 test]: Test mô hình tham chiếu ngẫu nhiên của thanh tab (Codex tabs-r3, `changes/U-TABS.md` mục "Bảng trạng thái nhấn").
  - `src/widgets/text_area.rs`: `TextArea`: ô soạn văn bản **nhiều dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] ở chế độ nhiều dòng ([`TextEditState::multiline`]) và trên cùng nền với [`TextInput`](crate::widgets::text_input::TextInput).
  - `src/widgets/text_area/tests.rs` (test-only) [11 test]: (test đơn vị)
  - `src/widgets/text_input.rs` [25 test]: `TextInput` (U8b): ô nhập văn bản **một dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] của U8a.
  - `src/widgets/text_input/props.rs` (test-only) [5 test]: Kiểm tra theo thuộc tính của khung đã vẽ (Codex u8b-r6): vòng 7 của cùng khu vực (`TextFrame`, ánh xạ preedit/con trỏ, bảng `CaretStops`) đều là lỗi "trường hợp biên Unicode/preedit", nên lớp lỗi được đóng bằng **một mô hình tham chiếu** chạy trên đầu vào ngẫu nhiên thay vì thêm từng ví dụ.
  - `src/widgets/tooltip.rs`: Chú thích của một phần tử ([`Element::tooltip`](crate::components::Element::tooltip)): chữ ngắn hiện cạnh nó, trên mọi thứ khác.
  - `src/widgets/virtual_list.rs`: `VirtualList`: danh sách chỉ dựng các hàng quanh vùng nhìn, cho danh sách từ vài trăm tới hàng trăm nghìn hàng (U-VIRTUAL-LIST). Danh sách ngắn thì dùng [`crate::widgets::list`]: cùng hàng, cùng phím, cùng chuột.
- API (mục `pub` cấp tệp gốc `src/widgets/mod.rs`):
  - mod: `button` L89, `canvas` L90, `checkbox` L91, `dock` L92, `image` L93, `label` L94, `list` L95, `menu` L96, `modal` L97, `panel` L98, `popup` L99, `progress` L100, `radio` L101, `scroll` L102, `select` L103, `slider` L104, `split` L105, `switch` L106, `table` L107, `tabs` L108, `text_area` L109, `text_input` L110, `tooltip` L111, `virtual_list` L112
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/canvas.rs:123`): `canvas` L125
  - `Element` (`src/widgets/checkbox.rs:54`): `checkbox` L57
  - `Element` (`src/widgets/dock.rs:98`): `dock` L102
  - `ListSection` (`src/widgets/list.rs:145`): `new` L147, `title` L159, `collapsed` L166, `on_toggle` L173
  - `ListView` (`src/widgets/list.rs:185`): `new` L187, `flat` L192, `sections` L197
  - `Element` (`src/widgets/list.rs:202`): `list` L207
  - `Menu` (`src/widgets/menu.rs:56`): `new` L58, `item` L70, `separator` L77, `match_width` L86
  - `Element` (`src/widgets/menu.rs:92`): `menu` L94
  - `Modal` (`src/widgets/modal.rs:98`): `new` L100, `on_dismiss` L113, `placement` L120, `width` L128, `scrim` L135, `initial_focus` L148
  - `Element` (`src/widgets/modal.rs:154`): `modal` L157
  - `Popup` (`src/widgets/popup.rs:47`): `new` L49, `on_dismiss` L61, `initial_focus` L69, `match_width` L76
  - `Element` (`src/widgets/popup.rs:82`): `popup` L85
  - `Element` (`src/widgets/progress.rs:36`): `progress_bar` L39
  - `Element` (`src/widgets/radio.rs:55`): `radio_group` L58
  - `Select` (`src/widgets/select.rs:33`): `new` L36, `option` L49, `placeholder` L56, `disabled` L63
  - `Select` (`src/widgets/select.rs:69`): `button` L72, `menu` L82
  - `Element` (`src/widgets/slider.rs:72`): `slider` L75
  - `Element` (`src/widgets/split.rs:178`): `split_pane` L182
  - `Element` (`src/widgets/switch.rs:48`): `switch` L51
  - `Element` (`src/widgets/table.rs:137`): `table` L140
  - `TabBar` (`src/widgets/tabs.rs:93`): `close_visible` L100, `strip` L108
  - `Element` (`src/widgets/tabs.rs:121`): `tab_bar` L124
  - `TabBar` (`src/widgets/tabs.rs:182`): `hit_test` L187, `click` L205, `key` L229, `wheel` L255
  - `TabStrip` (`src/widgets/tabs.rs:399`): `compute` L406, `bar` L469, `strip_rect` L474, `tab_width` L479, `scroll` L484, `max_scroll` L489, `overflow` L494, `has_scroll_buttons` L500, `count` L505, `clamp_scroll` L511, `can_scroll_prev` L520, `can_scroll_next` L525, `prev_button` L531, `next_button` L542, `tab_rect` L571, `tab_at` L588, `close_rect` L620, `visible_range` L637, `reveal` L658
  - `Element` (`src/widgets/text_area.rs:102`): `text_area` L106
  - `Element` (`src/widgets/text_input.rs:152`): `text_input` L158
  - `Element` (`src/widgets/virtual_list.rs:102`): `virtual_list` L107
- `impl Trait for Type`:
  - `From<&ListEntry<Msg>> for EntryFacts` (`src/widgets/list.rs:306`): `from`
  - `RowSource<Msg> for Vec` (`src/widgets/list.rs:387`): `len`, `key`, `facts`, `position`, `first_selected`
  - `Hasher for TextHasher` (`src/widgets/list.rs:718`): `write`, `write_u8`, `finish`
  - `RowMeasure for Measuring` (`src/widgets/list.rs:1076`): `with_stops`, `run_width`, `head_width`
  - `RowMeasure for Reading` (`src/widgets/list.rs:1100`): `with_stops`, `run_width`, `head_width`
  - `CaretMetrics for MeasureCaret` (`src/widgets/text_input.rs:350`): `caret_positions`
  - `CaretMetrics for CachedMeasureCaret` (`src/widgets/text_input.rs:527`): `caret_positions`
  - `std::fmt::Debug for ClipboardRequest` (`src/widgets/text_input.rs:1293`): `fmt`
  - `Default for CaretBlink` (`src/widgets/text_input.rs:1483`): `default`
  - `fmt::Display for VirtualListError` (`src/widgets/virtual_list.rs:123`): `fmt`
  - `std::error::Error for VirtualListError` (`src/widgets/virtual_list.rs:133`): (không có `fn`)
  - `RowSource<Msg> for VirtualRows` (`src/widgets/virtual_list.rs:396`): `len`, `key`, `facts`, `position`, `first_selected`
- Phụ thuộc: `components`, `dock_model`, `host`, `icons`, `id`, `layout_types`, `layouts`, `painter`, `runtime`, `text_edit`, `themes`, `widget_state`
- Được dùng bởi: `app`, `dispatch`, `paint`, `testing`
- Test đơn vị trong module (`#[test]`): 109
- Test tích hợp (`tests/`):
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 54 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `font_weight.rs` (theo import; 7 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 10 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 20 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `switch.rs` (theo import; 15 test)
  - `table.rs` (theo import; 4 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `table_widgets.rs` (theo import; 13 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_area_model.rs` (theo import; 1 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_input_stale_frame.rs` (theo import; 3 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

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
  - `pub use`: `Canvas` L121, `CanvasEvent` L121, `CanvasPaint` L121
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/canvas.rs:123`): `canvas` L125
- Test đơn vị trong module (`#[test]`): 7
- Test tích hợp (`tests/`):
  - `canvas.rs` (theo tên; 54 test)
  - `canvas_gate.rs` (theo tên; 3 test)
  - `canvas_modal.rs` (theo tên; 4 test)
  - `canvas_model.rs` (theo tên; 10 test)
  - `canvas_scroll.rs` (theo tên; 2 test)
  - `canvas_text.rs` (theo tên; 6 test)
  - `canvas_textgen.rs` (theo tên; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 13 test)
  - `split_input.rs` (theo import; 37 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)

## widgets::checkbox

- Hiển thị: `pub mod`
- Trách nhiệm: `Checkbox` (experimental, U-CHECKBOX): ô đánh dấu có nhãn.
- Tệp: `src/widgets/checkbox.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/checkbox.rs`):
  - `pub use`: `CheckState` L52, `Checkbox` L52
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/checkbox.rs:54`): `checkbox` L57
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `checkbox.rs` (theo tên; 19 test)
  - `checkbox_input.rs` (theo tên; 15 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `font_weight.rs` (theo import; 7 test)
  - `table_widgets.rs` (theo import; 13 test)

## widgets::dock

- Hiển thị: `pub mod`
- Trách nhiệm: `Dock` (experimental, U-DOCK): khung bảng ghép được. Vùng chứa chia lồng nhau, mỗi ô là một nhóm tab.
- Tệp: `src/widgets/dock.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/dock.rs`):
  - `pub use`: `Dock` L74, `DockAction` L76, `DockError` L76, `DockParts` L74, `DockSide` L76, `DockSpec` L76, `DockTab` L74, `DockTarget` L76, `DockTree` L76, `GroupId` L76, `SplitAxis` L78, `SplitId` L76, `dock_panel_key` L74, `dock_tabs_key` L74
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/dock.rs:98`): `dock` L102
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `dock.rs` (theo tên; 31 test)
  - `dock_drag.rs` (theo tên; 30 test)

## widgets::image

- Hiển thị: `pub mod`
- Trách nhiệm: Phần tử ảnh (U-IMAGE): đặt một texture của ứng dụng vào vùng nội dung theo lưới pixel và vẽ nó trên nền `surface`.
- Tệp: `src/widgets/image.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/image.rs`):
  - `pub use`: `Image` L8, `ImageFit` L8, `ImageSource` L8
- Test đơn vị trong module (`#[test]`): 5
- Test tích hợp (`tests/`):
  - `image.rs` (theo tên; 16 test)
  - `image_gpu.rs` (theo tên; 10 test)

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
  - struct: `ListSection` L131, `ListView` L181
  - `pub use`: `ListEntry` L116, `ListHeader` L116, `ListItem` L116
- Phương thức (`impl Type`):
  - `ListSection` (`src/widgets/list.rs:145`): `new` L147, `title` L159, `collapsed` L166, `on_toggle` L173
  - `ListView` (`src/widgets/list.rs:185`): `new` L187, `flat` L192, `sections` L197
  - `Element` (`src/widgets/list.rs:202`): `list` L207
- `impl Trait for Type`:
  - `From<&ListEntry<Msg>> for EntryFacts` (`src/widgets/list.rs:306`): `from`
  - `RowSource<Msg> for Vec` (`src/widgets/list.rs:387`): `len`, `key`, `facts`, `position`, `first_selected`
  - `Hasher for TextHasher` (`src/widgets/list.rs:718`): `write`, `write_u8`, `finish`
  - `RowMeasure for Measuring` (`src/widgets/list.rs:1076`): `with_stops`, `run_width`, `head_width`
  - `RowMeasure for Reading` (`src/widgets/list.rs:1100`): `with_stops`, `run_width`, `head_width`
- Test đơn vị trong module (`#[test]`): 49
- Test tích hợp (`tests/`):
  - `list.rs` (theo tên; 53 test)
  - `list_text_clip.rs` (theo tên; 16 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `context_menu.rs` (theo import; 13 test)
  - `font_weight.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 50 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `text_input.rs` (theo import; 55 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## widgets::menu

- Hiển thị: `pub mod`
- Trách nhiệm: `Menu`: danh sách lệnh trong một lớp phủ neo. U-POPUP.
- Tệp: `src/widgets/menu.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/menu.rs`):
  - struct: `Menu` L48
  - `pub use`: `MenuItem` L44
- Phương thức (`impl Type`):
  - `Menu` (`src/widgets/menu.rs:56`): `new` L58, `item` L70, `separator` L77, `match_width` L86
  - `Element` (`src/widgets/menu.rs:92`): `menu` L94
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `menu.rs` (theo tên; 20 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `context_menu.rs` (theo import; 13 test)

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
  - `modal_scroll.rs` (theo tên; 9 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `dock_drag.rs` (theo import; 30 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `list.rs` (theo import; 53 test)
  - `popup.rs` (theo import; 26 test)
  - `split_input.rs` (theo import; 37 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_input.rs` (theo import; 55 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `tooltip.rs` (theo import; 15 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## widgets::panel

- Hiển thị: `pub mod`
- Trách nhiệm: Vẽ nền và viền của vùng chứa (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) và của `Label` có nền.
- Tệp: `src/widgets/panel.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/panel.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets::popup

- Hiển thị: `pub mod`
- Trách nhiệm: `Popup`: lớp phủ neo vào một widget hay một điểm (nền của menu, ô chọn). U-POPUP.
- Tệp: `src/widgets/popup.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/popup.rs`):
  - struct: `Popup` L39
  - `pub use`: `Anchor` L35
- Phương thức (`impl Type`):
  - `Popup` (`src/widgets/popup.rs:47`): `new` L49, `on_dismiss` L61, `initial_focus` L69, `match_width` L76
  - `Element` (`src/widgets/popup.rs:82`): `popup` L85
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `popup.rs` (theo tên; 26 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `context_menu.rs` (theo import; 13 test)
  - `menu.rs` (theo import; 20 test)

## widgets::progress

- Hiển thị: `pub mod`
- Trách nhiệm: `ProgressBar` (experimental, U-FORMS): thanh tiến độ xác định.
- Tệp: `src/widgets/progress.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/progress.rs`):
  - `pub use`: `ProgressBar` L34
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/progress.rs:36`): `progress_bar` L39
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `progress.rs` (theo tên; 8 test)

## widgets::radio

- Hiển thị: `pub mod`
- Trách nhiệm: `RadioGroup` (experimental, U-FORMS): nhóm chọn đúng một mục.
- Tệp: `src/widgets/radio.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/radio.rs`):
  - `pub use`: `Radio` L53, `RadioGroup` L53, `RadioSpec` L53
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/radio.rs:55`): `radio_group` L58
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `radio.rs` (theo tên; 24 test)
  - `cancelled_touch.rs` (theo import; 9 test)

## widgets::scroll

- Hiển thị: `pub mod`
- Trách nhiệm: `ScrollView` dọc (U7) và `ScrollRow` ngang (ui#96): vẽ thanh cuộn, và hai bước chốt khung của cuộn (ghi độ lệch đã kẹp về runtime, thực hiện yêu cầu "cuộn vào tầm nhìn").
- Tệp: `src/widgets/scroll.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/scroll.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `scroll.rs` (theo tên; 82 test)
  - `scroll_intent_model.rs` (theo tên; 1 test)
  - `scroll_row.rs` (theo tên; 17 test)
  - `scroll_tabs.rs` (theo tên; 4 test)

## widgets::select

- Hiển thị: `pub mod`
- Trách nhiệm: `Select`: nút hiện giá trị đang chọn, mở một [`Menu`] để đổi. U-POPUP.
- Tệp: `src/widgets/select.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/select.rs`):
  - struct: `Select` L24
- Phương thức (`impl Type`):
  - `Select` (`src/widgets/select.rs:33`): `new` L36, `option` L49, `placeholder` L56, `disabled` L63
  - `Select` (`src/widgets/select.rs:69`): `button` L72, `menu` L82
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `cancelled_touch.rs` (theo import; 9 test)
  - `menu.rs` (theo import; 20 test)

## widgets::slider

- Hiển thị: `pub mod`
- Trách nhiệm: `Slider` (experimental, U-FORMS): thanh trượt chọn một số trong một khoảng.
- Tệp: `src/widgets/slider.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/slider.rs`):
  - `pub use`: `Slider` L64
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/slider.rs:72`): `slider` L75
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `slider.rs` (theo tên; 37 test)
  - `cancelled_touch.rs` (theo import; 9 test)

## widgets::split

- Hiển thị: `pub mod`
- Trách nhiệm: `SplitPane` (experimental, U-SPLIT): nhiều cột hay hàng, giữa hai ô kề nhau có một vạch kéo để đổi cỡ.
- Tệp: `src/widgets/split.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/split.rs`):
  - `pub use`: `Pane` L113, `SplitAxis` L113, `SplitPane` L113, `SplitSpec` L113, `splitter_key` L113
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/split.rs:178`): `split_pane` L182
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `split.rs` (theo tên; 17 test)
  - `split_input.rs` (theo tên; 37 test)
  - `split_table.rs` (theo tên; 1 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `table_columns.rs` (theo import; 25 test)

## widgets::switch

- Hiển thị: `pub mod`
- Trách nhiệm: `Switch` (experimental, U-FORMS): công tắc bật/tắt có nhãn.
- Tệp: `src/widgets/switch.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/switch.rs`):
  - `pub use`: `Switch` L46
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/switch.rs:48`): `switch` L51
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `switch.rs` (theo tên; 15 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `font_weight.rs` (theo import; 7 test)

## widgets::table

- Hiển thị: `pub mod`
- Trách nhiệm: `Table` (experimental, U-TABLE): bảng nhiều cột, kéo vạch ở tiêu đề để đổi cỡ cột, hàng ảo hoá.
- Tệp: `src/widgets/table.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/table.rs`):
  - fn: `table_rows_id` L113
  - `pub use`: `SortOrder` L97, `Table` L97, `TableCell` L97, `TableColumn` L97, `TableRow` L97
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/table.rs:137`): `table` L140
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `table.rs` (theo tên; 4 test)
  - `table_columns.rs` (theo tên; 25 test)
  - `table_golden.rs` (theo tên; 5 test)
  - `table_widgets.rs` (theo tên; 13 test)
  - `context_menu.rs` (theo import; 13 test)
  - `font_weight.rs` (theo import; 7 test)
  - `scroll_row.rs` (theo import; 17 test)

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
  - `tabs.rs` (theo tên; 58 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `font_weight.rs` (theo import; 7 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `scroll_tabs.rs` (theo import; 4 test)

## widgets::text_area

- Hiển thị: `pub mod`
- Trách nhiệm: `TextArea`: ô soạn văn bản **nhiều dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] ở chế độ nhiều dòng ([`TextEditState::multiline`]) và trên cùng nền với [`TextInput`](crate::widgets::text_input::TextInput).
- Tệp:
  - `src/widgets/text_area.rs`: (gốc module, mô tả ở trên)
  - `src/widgets/text_area/tests.rs` (test-only) [11 test]: (test đơn vị)
- API (mục `pub` cấp tệp gốc `src/widgets/text_area.rs`):
  - `pub use`: `AreaCaret` L96, `DEFAULT_MAX_BYTES` L94, `DEFAULT_MAX_ROWS` L94, `DEFAULT_MIN_ROWS` L94, `TextArea` L94, `Wrap` L94
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/text_area.rs:102`): `text_area` L106
- Test đơn vị trong module (`#[test]`): 11
- Test tích hợp (`tests/`):
  - `text_area.rs` (theo tên; 59 test)
  - `text_area_model.rs` (theo tên; 1 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `clipboard.rs` (theo import; 46 test)
  - `font_weight.rs` (theo import; 7 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)

## widgets::text_input

- Hiển thị: `pub mod`
- Trách nhiệm: `TextInput` (U8b): ô nhập văn bản **một dòng**, có điều khiển (controlled), dựng trên lõi soạn thảo [`TextEditState`] của U8a.
- Tệp:
  - `src/widgets/text_input.rs` [25 test]: (gốc module, mô tả ở trên)
  - `src/widgets/text_input/props.rs` (test-only) [5 test]: Kiểm tra theo thuộc tính của khung đã vẽ (Codex u8b-r6): vòng 7 của cùng khu vực (`TextFrame`, ánh xạ preedit/con trỏ, bảng `CaretStops`) đều là lỗi "trường hợp biên Unicode/preedit", nên lớp lỗi được đóng bằng **một mô hình tham chiếu** chạy trên đầu vào ngẫu nhiên thay vì thêm từng ví dụ.
- API (mục `pub` cấp tệp gốc `src/widgets/text_input.rs`):
  - struct: `MeasureCaret` L348
  - `pub use`: `CaretMetrics` L146, `TextInput` L145
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/text_input.rs:152`): `text_input` L158
- `impl Trait for Type`:
  - `CaretMetrics for MeasureCaret` (`src/widgets/text_input.rs:350`): `caret_positions`
  - `CaretMetrics for CachedMeasureCaret` (`src/widgets/text_input.rs:527`): `caret_positions`
  - `std::fmt::Debug for ClipboardRequest` (`src/widgets/text_input.rs:1293`): `fmt`
  - `Default for CaretBlink` (`src/widgets/text_input.rs:1483`): `default`
- Test đơn vị trong module (`#[test]`): 30
- Test tích hợp (`tests/`):
  - `text_input.rs` (theo tên; 55 test)
  - `text_input_model.rs` (theo tên; 2 test)
  - `text_input_paint.rs` (theo tên; 17 test)
  - `text_input_stale_frame.rs` (theo tên; 3 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `clipboard.rs` (theo import; 46 test)
  - `dock.rs` (theo import; 31 test)
  - `font_weight.rs` (theo import; 7 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)

## widgets::tooltip

- Hiển thị: `pub mod`
- Trách nhiệm: Chú thích của một phần tử ([`Element::tooltip`](crate::components::Element::tooltip)): chữ ngắn hiện cạnh nó, trên mọi thứ khác.
- Tệp: `src/widgets/tooltip.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/tooltip.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `tooltip.rs` (theo tên; 15 test)

## widgets::virtual_list

- Hiển thị: `pub mod`
- Trách nhiệm: `VirtualList`: danh sách chỉ dựng các hàng quanh vùng nhìn, cho danh sách từ vài trăm tới hàng trăm nghìn hàng (U-VIRTUAL-LIST). Danh sách ngắn thì dùng [`crate::widgets::list`]: cùng hàng, cùng phím, cùng chuột.
- Tệp: `src/widgets/virtual_list.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/virtual_list.rs`):
  - enum: `VirtualListError` L115
  - `pub use`: `RowHeight` L100, `VirtualList` L100, `VirtualRow` L100
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/virtual_list.rs:102`): `virtual_list` L107
- `impl Trait for Type`:
  - `fmt::Display for VirtualListError` (`src/widgets/virtual_list.rs:123`): `fmt`
  - `std::error::Error for VirtualListError` (`src/widgets/virtual_list.rs:133`): (không có `fn`)
  - `RowSource<Msg> for VirtualRows` (`src/widgets/virtual_list.rs:396`): `len`, `key`, `facts`, `position`, `first_selected`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `virtual_list.rs` (theo tên; 55 test)
  - `virtual_list_model.rs` (theo tên; 2 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `context_menu.rs` (theo import; 13 test)
  - `font_weight.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 50 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `table.rs` (theo import; 4 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `table_widgets.rs` (theo import; 13 test)

## Ví dụ (`examples/`)

- `canvas_grid.rs`: Ví dụ `Canvas`: lưới chữ đơn cách 80×24 giả (chỗ cắm của `term_view`), con trỏ nhấp nháy, phím in ra log. Dùng: `app`, `components`, `layouts`, `runtime`, `themes`, `widgets`, `widgets::canvas`
- `checkbox.rs`: Ví dụ cho U-CHECKBOX: bảng cài đặt bật/tắt, có ô "Tất cả" ba trạng thái và một mục bị vô hiệu theo mục khác. Dùng: `app`, `components`, `layouts`, `runtime`, `widgets`, `widgets::checkbox`
- `custom_header.rs`: Ví dụ thanh tiêu đề tự vẽ (bản xem trước): cửa sổ không khung hệ điều hành, thanh dựng bằng `Row` và `Canvas`. Dùng: `app`, `components`, `layouts`, `runtime`, `themes`, `widgets`, `widgets::canvas`
- `dock.rs`: `Dock`: khung bảng ghép được. Chọn, đóng tab, kéo vạch; nút trong mỗi bảng tách nó ra hoặc đưa nó về mép dưới. Dùng: `app`, `components`, `id`, `layouts`, `runtime`, `widgets`, `widgets::dock`
- `focus_demo.rs`: Ví dụ cho U6: focus, focus lock và phím tắt cấp app, trên cửa sổ thật. Dùng: `app`, `components`, `layouts`, `runtime`, `shortcuts`, `themes`
- `form.rs`: Ví dụ cho U8b và U-FORMS: biểu mẫu có hai ô nhập văn bản (`TextInput`), các widget chọn giá trị và một hộp thoại có ô nhập, trên cửa sổ thật. Dùng: `app`, `components`, `layouts`, `runtime`, `widgets`, `widgets::checkbox`, `widgets::modal`, `widgets::progress`, `widgets::radio`, `widgets::slider`, `widgets::switch`, `widgets::text_input`
- `gallery_render/main.rs`: Render real macon-ui widgets offscreen to PNG for the gallery's "Preview" frames, plus a `manifest.json`. Dùng: `components`, `icons`, `id`, `layouts`, `runtime`, `testing`, `themes`, `widgets`, `widgets::checkbox`, `widgets::dock`, `widgets::image`, `widgets::list`, `widgets::modal`, `widgets::progress`, `widgets::radio`, `widgets::slider`, `widgets::split`, `widgets::switch`, `widgets::table`, `widgets::tabs`, `widgets::text_area`, `widgets::text_input`, `widgets::virtual_list`
- `hello.rs`: Ví dụ tối thiểu cho vòng đời của U5: `view` → layout → present, hẹn giờ và `Harness`, trên cửa sổ thật. Dùng: `app`, `components`, `layouts`, `runtime`, `themes`
- `image.rs`: Ví dụ phần tử ảnh: giải mã ở luồng nền, chỗ giữ sẵn khi đang tải, thông báo khi lỗi, cập nhật và huỷ texture. Dùng: `app`, `components`, `layouts`, `runtime`, `widgets`, `widgets::image`
- `menu.rs`: Ví dụ cho U-POPUP: menu lệnh mở từ một nút hay bằng chuột phải, và một ô chọn màu. Dùng: `app`, `components`, `id`, `layouts`, `runtime`, `widgets`, `widgets::menu`, `widgets::popup`, `widgets::select`
- `split.rs`: `SplitPane`: ba cột kéo được, cột giữa chia tiếp thành hai hàng, và một bảng tự dựng có cột kéo được. Dùng: `app`, `components`, `layouts`, `runtime`, `widgets`, `widgets::split`
- `table.rs`: `Table`: bảng 10.000 tệp với ba cột kéo đổi cỡ và sắp xếp được, chọn dòng, nút mở trong từng hàng và một nút trả cột về cỡ mặc định. Dòng trạng thái dùng chữ bán đậm (`Element::font_weight`). Dùng: `app`, `components`, `id`, `layouts`, `runtime`, `widgets`, `widgets::table`, `widgets::virtual_list`

## Test tích hợp không ghép được với module hay widget nào

Không có.
