# CODEMAP: macon-ui

<!-- Sinh tự động bởi `tools/generate_codemap.py` cùng `docs/CODEMAP.json`: KHÔNG sửa tay. Sinh lại: `python tools/generate_codemap.py`; `--check` báo lệch nếu một trong hai tệp lệch mã. -->

Macon UI: public API and component library. Applications only need `cargo add macon-ui`.

## Số liệu và giới hạn

Số liệu: 27 module cấp cao, 105 tệp nguồn, 25 widget, 9 seam (trait), 568 `#[test]` trong `src/`, 89 tệp test tích hợp (1762 `#[test]`, 0 không ghép được), 13 ví dụ, 0 tệp thiếu `//!`.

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
- [`widgets::rich_text`](#widgetsrich_text): widget, `pub mod`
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

- `CaretMetrics` (`host`, `src/host.rs:35`, `pub`)
  - `fn`: `caret_positions` L42
  - Cài đặt: `MeasureCaret` (`src/layouts/caret.rs:200`), `CachedMeasureCaret` (`src/layouts/caret.rs:377`), `Widths` (`src/widgets/text_area/tests.rs:56`) (test-only), `Shifting` (`src/widgets/text_area/tests.rs:497`) (test-only), `Metrics` (`src/widgets/text_input/props.rs:184`) (test-only)
- `ClickTimers` (`widget_state`, `src/widget_state/canvas.rs:169`, `pub(crate)`)
  - `fn`: `cancel` L171, `arm` L173
  - Cài đặt: `HostClickTimers` (`src/dispatch.rs:2171`), `RetiredTimers` (`src/widget_state/canvas.rs:179`), `NoTimers` (`src/widget_state/canvas.rs:192`)
- `LayoutText` (`layouts`, `src/layouts/rich.rs:22`, `pub(crate)`)
  - `fn`: `caret_stops` L24
  - Cài đặt: `HostText` (`src/app.rs:743`), `PlainText` (`src/layouts/rich.rs:36`)
- `RowHost` (`widgets`, `src/widgets/list.rs:674`, `pub(crate)`)
  - `fn`: `caret_stops` L676, `text_width` L678
  - Cài đặt: `HostText` (`src/app.rs:749`)
- `RowMeasure` (`widgets`, `src/widgets/list.rs:1077`, `pub(crate)`)
  - `fn`: `with_stops` L1079, `run_width` L1088, `head_width` L1092
  - Cài đặt: `Measuring` (`src/widgets/list.rs:1102`), `Reading` (`src/widgets/list.rs:1126`)
- `RowSource` (`widgets`, `src/widgets/list.rs:397`, `pub(crate)`)
  - `fn`: `len` L399, `key` L401, `facts` L403, `position` L405, `first_selected` L407
  - Cài đặt: `Vec` (`src/widgets/list.rs:411`), `VirtualRows` (`src/widgets/virtual_list.rs:840`)
- `TextMeasure` (`host`, `src/host.rs:23`, `pub`)
  - `fn`: `measure` L25
  - Cài đặt: `HostMeasure` (`src/app.rs:703`), `HostText` (`src/app.rs:737`), `Context` (`src/host.rs:293`), `UiHost + '_` (`src/host.rs:301`), `TextSystem` (`src/host.rs:307`), `FixedAdvanceMeasure` (`src/layouts.rs:115`), `PlainText` (`src/layouts/rich.rs:30`), `FakeHost` (`src/testing/host.rs:374`)
- `Ui` (`runtime`, `src/runtime.rs:486`, `pub`)
  - `fn`: `update` L491, `view` L494, `theme` L497, `on_message` L502, `on_key` L519, `on_platform_event` L540
  - Cài đặt: `App` (`src/app/clipboard_model.rs:106`) (test-only), `App` (`src/app/timer_model.rs:120`) (test-only), `App` (`src/invalidation_model.rs:421`) (test-only), `Flaky` (`src/invalidation_model.rs:1870`) (test-only), `WindowCanvas` (`src/invalidation_model.rs:2346`) (test-only), `Field` (`src/invalidation_model.rs:2424`) (test-only), `FieldCanvas` (`src/invalidation_model.rs:2534`) (test-only), `Note` (`src/invalidation_model.rs:2664`) (test-only), `VirtualApp` (`src/invalidation_model.rs:3418`) (test-only), `TableApp` (`src/invalidation_model.rs:3697`) (test-only), `WrapSplit` (`src/invalidation_model.rs:3833`) (test-only), `SpecApp` (`src/retained_model.rs:674`) (test-only), `App` (`src/split_model.rs:78`) (test-only), `TestApp` (`src/widgets/tabs/model_tests.rs:240`) (test-only), `Doc` (`src/widgets/text_area/tests.rs:415`) (test-only)
- `UiHost` (`host`, `src/host.rs:50`, `pub`)
  - `fn`: `measure_text` L52, `request_redraw` L54, `request_redraw_after` L57, `set_timer_after` L59, `cancel_timer` L68, `set_redraw_mode` L70, `draw` L72, `set_cursor` L74, `set_ime_cursor_area` L77, `proxy` L79, `exit` L81, `text_generation` L90, `caret_metrics` L99, `set_clipboard_text` L115, `request_clipboard_text` L135, `set_ime_allowed` L142, `window_command` L148, `system_theme` L153, `load_font` L158, `system_font` L164, `set_generic` L170, `create_texture` L177, `update_texture` L183, `destroy_texture` L193, `max_texture_dimension` L198
  - Cài đặt: `RaceHost` (`src/app/timer_model.rs:242`) (test-only), `Context` (`src/host.rs:213`), `FakeHost` (`src/testing/host.rs:380`)

## app

- Hiển thị: `pub mod`
- Trách nhiệm: The bridge between the UI layer and the engine loop.
- Tệp:
  - `src/app.rs` [9 test]: (gốc module, mô tả ở trên)
  - `src/app/clipboard_model.rs` (test-only) [5 test]: Mô hình tham chiếu ngẫu nhiên của câu trả lời clipboard (uclip-redesign, mục 8 của `changes/U-CLIPBOARD.md`): câu trả lời chỉ được dùng khi tới **ngay sau** sự kiện đã xin; tới sau một sự kiện khác thì bị bỏ, không tới ô, không tới app.
  - `src/app/composition.rs`: Kết thúc phiên soạn của IME khi ô nhập đang soạn bị ngắt giữa chừng (đổi focus, nhấp chuột, ô bị gỡ, ô chuyển sang che chữ; ui#66).
  - `src/app/timer_model.rs` (test-only) [2 test]: Mô hình ngẫu nhiên của hẹn giờ nội bộ (Codex u8b-r9 #1): đóng lớp lỗi "huỷ hẹn nội bộ không được xác nhận rồi `Timer` của nó lọt tới app" bằng **một** mô hình tham chiếu, thay vì từng ví dụ.
- API (mục `pub` cấp tệp gốc `src/app.rs`):
  - struct: `EventScope` L1078, `UiApp` L1174, `UiFrameStats` L546
  - enum: `UiError` L470
  - fn: `run` L3178
  - `pub use`: `UiCx` L80, `UiHost` L79
- Phương thức (`impl Type`):
  - `UiCx` (`src/app.rs:86`): `request_redraw` L89, `request_redraw_after` L96, `set_timer_after` L102, `cancel_timer` L107, `invalidate` L112, `proxy` L117, `exit` L124, `window_command` L132, `system_theme` L141, `load_font` L198, `system_font` L207, `set_generic` L214, `create_texture` L237, `update_texture` L243, `destroy_texture` L259, `max_texture_dimension` L264, `scale_factor` L269, `viewport` L274, `focused` L282, `event_target` L293, `focus` L325, `focus_next` L347, `focus_prev` L352, `scroll_into_view` L381, `scroll_to_end` L394, `blur` L404, `set_ime_cursor_area` L413, `set_clipboard_text` L422, `selected_text` L429, `select_all_text` L436, `request_clipboard_text` L456
  - `UiApp` (`src/app.rs:1288`): `new` L1294, `with_draw` L1344, `with_focus_escape` L1354, `app` L1360, `app_mut` L1366, `into_app` L1405, `runtime` L1410, `layout` L1415, `click_count` L1421, `interactive_ids` L1429, `view_count` L1446, `frame_stats` L1452, `last_error` L1520, `settle_error` L1528, `handle` L1535, `post` L2162
- `impl Trait for Type`:
  - `fmt::Display for UiError` (`src/app.rs:489`): `fmt`
  - `std::error::Error for UiError` (`src/app.rs:505`): `source`
  - `From<ReconcileError> for UiError` (`src/app.rs:517`): `from`
  - `From<LayoutError> for UiError` (`src/app.rs:523`): `from`
  - `From<PaintError> for UiError` (`src/app.rs:529`): `from`
  - `From<VirtualListError> for UiError` (`src/app.rs:535`): `from`
  - `TextMeasure for HostMeasure` (`src/app.rs:703`): `measure`
  - `TextMeasure for HostText` (`src/app.rs:737`): `measure`
  - `LayoutText for HostText` (`src/app.rs:743`): `caret_stops`
  - `list::RowHost for HostText` (`src/app.rs:749`): `caret_stops`, `text_width`
  - `fmt::Debug for UiApp` (`src/app.rs:1274`): `fmt`
  - `App for UiApp` (`src/app.rs:3061`): `event`
- Phụ thuộc: `components`, `dispatch`, `host`, `id`, `invalidation`, `layouts`, `paint`, `runtime`, `shortcuts`, `themes`, `widget_state`, `widgets`
- Được dùng bởi: `testing`
- Test đơn vị trong module (`#[test]`): 16
- Test tích hợp (`tests/`):
  - `app.rs` (theo tên; 32 test)
  - `app_fonts.rs` (theo tên; 5 test)
  - `app_headless.rs` (theo tên; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `canvas.rs` (theo import; 57 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `canvas_textgen.rs` (theo import; 2 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 16 test)
  - `custom_header.rs` (theo import; 9 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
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
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_rows.rs` (theo import; 8 test)

## callback

- Hiển thị: `pub mod`
- Trách nhiệm: A cloneable and comparable closure, so that the [`Element`](crate::components::Element) description tree stays `Clone + PartialEq + Debug + Send + Sync` when a widget needs to carry a function (e.g. `on_change`).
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
- Trách nhiệm: Pointer capture rules (experimental): data types and pure functions; `dispatch` wires them to pointer events.
- Tệp: `src/capture.rs`
- API (mục `pub` cấp tệp gốc `src/capture.rs`):
  - struct: `PointerCapture` L53
  - enum: `CaptureError` L31
- Phương thức (`impl Type`):
  - `PointerCapture` (`src/capture.rs:57`): `new` L59, `owner` L64, `begin` L73, `release` L87, `widgets_removed` L98, `window_focus_lost` L106, `press_while_captured` L113, `released_outside` L119, `pointer_left` L125
- `impl Trait for Type`:
  - `fmt::Display for CaptureError` (`src/capture.rs:39`): `fmt`
  - `std::error::Error for CaptureError` (`src/capture.rs:49`): (không có `fn`)
- Phụ thuộc: `id`
- Được dùng bởi: `runtime`
- Test đơn vị trong module (`#[test]`): 14
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## components

- Hiển thị: `pub mod`
- Trách nhiệm: Component library: Text, Button, Input, Checkbox, ScrollView... High-level layouts built on the engine's layout (Split, Dock, Responsive...). Typed style API, design tokens (color, typography, spacing, radius). Light/Dark theme. Icon set.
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
  - `src/components/kinds/rich_text.rs` [4 test]: [`RichText`], [`TextRun`]: mô tả của chữ nhiều kiểu, dữ liệu của `ElementKind::RichText`. Đường dẫn công khai là `macon_ui::widgets::rich_text::..`; phần vẽ và hợp đồng với app ở đó.
  - `src/components/kinds/slider.rs`: [`Slider`]: mô tả của thanh trượt, dữ liệu của `ElementKind::Slider`. Đường dẫn công khai là `macon_ui::widgets::slider::..`; phần vẽ và hợp đồng với app ở đó. Mọi phép tính trên khoảng và bước ở đây ([`Slider::at`], [`Slider::after`]).
  - `src/components/kinds/split.rs`: [`SplitPane`], [`Pane`], [`SplitSpec`], [`SplitAxis`]: mô tả của `ElementKind::SplitPane` và `ElementKind::Splitter`. Đường dẫn công khai là `macon_ui::widgets::split::..`, nơi có hợp đồng về cỡ, kéo và phím.
  - `src/components/kinds/switch.rs`: [`Switch`]: mô tả của công tắc, dữ liệu của `ElementKind::Switch`. Đường dẫn công khai là `macon_ui::widgets::switch::..`; phần vẽ và hợp đồng với app ở đó.
  - `src/components/kinds/table.rs`: [`Table`], [`TableColumn`], [`TableRow`], [`TableCell`]: mô tả của bảng (U-TABLE). Cây của bảng dựng ở `crate::widgets::table`, hàng vẽ ở `crate::widgets::list`.
  - `src/components/kinds/tabs.rs`: [`TabBar`], [`Tab`], [`StatusBadge`]: mô tả của thanh tab, dữ liệu của `ElementKind::TabBar`. Đường dẫn công khai là `macon_ui::widgets::tabs::..`; hình học, hit-test và phím của `TabBar` cài ở đó.
  - `src/components/kinds/text_area.rs`: [`TextArea`] cùng [`Wrap`] và các giá trị mặc định: mô tả của ô soạn nhiều dòng, dữ liệu của `ElementKind::TextArea`. Đường dẫn công khai là `macon_ui::widgets::text_area::..`.
  - `src/components/kinds/text_input.rs`: [`TextInput`]: mô tả của ô nhập một dòng, dữ liệu của `ElementKind::TextInput`. Đường dẫn công khai là `macon_ui::widgets::text_input::TextInput`.
  - `src/components/kinds/virtual_list.rs` [8 test]: [`VirtualList`], [`VirtualRow`], [`RowHeight`]: mô tả của danh sách ảo (dữ liệu của `ElementKind::VirtualList`), và phép hình học theo chỉ số hàng ([`RowGrid`]). Đường dẫn công khai của ba kiểu đầu là `macon_ui::widgets::virtual_list::..`.
- API (mục `pub` cấp tệp gốc `src/components.rs`):
  - struct: `Element` L407, `InteractionProps` L391, `KeyCapture` L268, `StyleProps` L60
  - enum: `ElementKind` L110, `Tone` L43
  - `pub use`: `BorderRole` L36, `Elevation` L36, `SurfaceRole` L36, `TextRole` L36
- Phương thức (`impl Type`):
  - `ElementKind` (`src/components.rs:220`): `tag` L222
  - `KeyCapture` (`src/components.rs:283`): `with_tab` L306, `with_escape` L313, `with_arrows` L320, `with_enter` L327, `with_page_keys` L334, `with_home_end` L341, `holds` L348
  - `Element` (`src/components.rs:425`): `new` L427, `label` L451, `button` L456, `panel` L466, `row` L473, `column` L478, `stack` L483, `scroll_view` L500, `scroll_row` L526, `with_key` L532, `with_child` L539, `key` L545, `kind` L550, `tag` L555, `children` L560, `width` L571, `height` L578, `fill` L588, `padding` L597, `gap` L605, `align` L612, `justify` L619, `min_size` L626, `max_size` L633, `follow_end` L672, `clip_children` L697, `on_end_change` L710, `layout_props` L728, `focusable` L758, `focus_ring` L773, `key_capture` L780, `cursor_icon` L788, `on_context_menu` L819, `tooltip` L849, `interaction_props` L861, `text_role` L921, `font_weight` L936, `font_style` L945, `color` L952, `surface` L959, `border` L966, `radius` L973, `elevation` L997, `tone` L1004, `wrap` L1011, `disabled` L1024, `style_props` L1057
  - `CanvasPaint` (`src/components/kinds/canvas.rs:39`): `text_size` L72
  - `Canvas` (`src/components/kinds/canvas.rs:215`): `new` L218, `on_event` L237, `focusable` L248, `key_capture` L257, `ime_cursor_area` L265, `cursor` L273, `paint_key` L282
  - `Checkbox` (`src/components/kinds/checkbox.rs:40`): `new` L45, `label` L55, `state` L61
  - `DockTab` (`src/components/kinds/dock.rs:24`): `new` L27, `status` L37, `closable` L44
  - `Dock` (`src/components/kinds/dock.rs:111`): `new` L118, `min_group` L220, `empty` L227
  - `ImageSource` (`src/components/kinds/image.rs:25`): `new` L27, `placeholder` L35, `region` L49, `density` L57
  - `Image` (`src/components/kinds/image.rs:118`): `new` L120, `fit` L131, `sampling` L139, `opacity` L147
  - `Element` (`src/components/kinds/image.rs:153`): `image` L155
  - `ListItem` (`src/components/kinds/list.rs:44`): `new` L46, `secondary` L62, `leading` L69, `trailing` L76, `selected` L83, `on_activate` L90, `on_context_menu` L99
  - `ListHeader` (`src/components/kinds/list.rs:121`): `new` L125, `collapsed` L136, `on_toggle` L143
  - `ListEntry` (`src/components/kinds/list.rs:176`): `key` L178
  - `MenuItem` (`src/components/kinds/menu.rs:21`): `new` L23, `enabled` L35, `selected` L42
  - `ProgressBar` (`src/components/kinds/progress.rs:17`): `new` L21, `value` L30
  - `RadioGroup` (`src/components/kinds/radio.rs:22`): `new` L27, `options` L42, `selected` L48
  - `TextRun` (`src/components/kinds/rich_text.rs:36`): `new` L38, `bold` L46, `weight` L51, `italic` L57, `code` L63, `color` L69
  - `RichText` (`src/components/kinds/rich_text.rs:106`): `new` L110, `selectable` L143, `text` L150
  - `Slider` (`src/components/kinds/slider.rs:25`): `new` L29, `range` L42, `step` L53, `value` L60, `min` L70, `max` L76
  - `Pane` (`src/components/kinds/split.rs:53`): `fixed` L56, `fill` L62, `min` L79
  - `SplitPane` (`src/components/kinds/split.rs:95`): `row` L99, `column` L108, `live` L127
  - `Switch` (`src/components/kinds/switch.rs:14`): `new` L19, `label` L29, `is_on` L35
  - `TableColumn` (`src/components/kinds/table.rs:37`): `fixed` L40, `fill` L46, `min` L63, `align_end` L70, `sort` L79
  - `Table` (`src/components/kinds/table.rs:96`): `new` L102, `header_height` L118, `on_sort` L127
  - `TableCell` (`src/components/kinds/table.rs:140`): `new` L142, `text` L147
  - `TableRow` (`src/components/kinds/table.rs:190`): `new` L192, `widget` L215, `selected` L228, `on_activate` L235, `on_context_menu` L244
  - `StatusBadge` (`src/components/kinds/tabs.rs:33`): `new` L35, `text` L46
  - `Tab` (`src/components/kinds/tabs.rs:69`): `new` L71, `status` L83, `closable` L90
  - `TabBar` (`src/components/kinds/tabs.rs:109`): `new` L111, `selected` L124, `tab_width` L135, `tabs` L142, `selected_key` L148, `selected_index` L156
  - `TextArea` (`src/components/kinds/text_area.rs:52`): `new` L56, `placeholder` L75, `wrap` L86, `rows` L94, `on_submit` L103, `max_bytes` L115, `value` L121
  - `TextInput` (`src/components/kinds/text_input.rs:49`): `new` L53, `placeholder` L74, `on_submit` L86, `on_cancel` L94, `max_len` L103, `masked` L115, `value` L121
  - `VirtualRow` (`src/components/kinds/virtual_list.rs:65`): `content` L74, `key` L82
  - `VirtualList` (`src/components/kinds/virtual_list.rs:127`): `new` L131, `overscan` L150, `first_selected` L158, `index_of` L167
- `impl Trait for Type`:
  - `fmt::Debug for TextMeter` (`src/components/kinds/canvas.rs:87`): `fmt`
  - `PartialEq for PaintFn` (`src/components/kinds/canvas.rs:180`): `eq`
  - `fmt::Debug for PaintFn` (`src/components/kinds/canvas.rs:186`): `fmt`
  - `From<bool> for CheckState` (`src/components/kinds/checkbox.rs:22`): `from`
  - `From<&str> for TextRun` (`src/components/kinds/rich_text.rs:76`): `from`
  - `From<String> for TextRun` (`src/components/kinds/rich_text.rs:83`): `from`
  - `From<String> for TableCell` (`src/components/kinds/table.rs:152`): `from`
  - `From<&str> for TableCell` (`src/components/kinds/table.rs:158`): `from`
  - `std::fmt::Debug for TextInput` (`src/components/kinds/text_input.rs:25`): `fmt`
- Phụ thuộc: `callback`, `dock_model`, `icons`, `id`, `layout_types`, `text_edit`, `themes`
- Được dùng bởi: `app`, `dispatch`, `invalidation`, `layouts`, `paint`, `painter`, `runtime`, `testing`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 25
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `app_fonts.rs` (theo import; 5 test)
  - `app_headless.rs` (theo import; 2 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 57 test)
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
  - `context_menu.rs` (theo import; 16 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 21 test)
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
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `style_tokens.rs` (theo import; 6 test)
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
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)
  - `virtual_rows.rs` (theo import; 8 test)

## dispatch

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Chuyển sự kiện input vào cây widget: hit-test, hover/press/click, pointer capture, focus, phím.
- Tệp:
  - `src/dispatch.rs` [8 test]: (gốc module, mô tả ở trên)
  - `src/dispatch/context_menu.rs`: Menu ngữ cảnh ([`Element::on_context_menu`](crate::components::Element::on_context_menu)): nút phải và phím nào xin menu, phần tử nào nhận, và điểm báo cho app. Quy tắc lan ở mục "Menu ngữ cảnh" của `crate::dispatch`.
  - `src/dispatch/dock.rs`: Kéo thả tab của `dock` (ui#96), và phím tương ứng khi thanh tab đang focus.
  - `src/dispatch/rich_text.rs` [2 test]: Chọn và chép chữ của `RichText` (U-RICH-TEXT). Vùng chọn ở `WidgetState::rich_text`; ở đây chỉ có lần kéo đang giữ ([`RichDrag`]).
  - `src/dispatch/sent.rs` [1 test]: Giá trị `RadioGroup` và `Slider` đã phát mà `view` chưa trả lời (U-FORMS).
  - `src/dispatch/slider.rs`: Kéo và phím của `Slider` (U-FORMS).
  - `src/dispatch/split.rs`: Kéo vạch của `split_pane` (U-SPLIT) và của `dock` (U-DOCK): lần kéo đang giữ, cỡ tạm của các ô, và lúc nào thì báo cho app.
  - `src/dispatch/tooltip.rs`: Chú thích ([`Element::tooltip`](crate::components::Element::tooltip)): phần tử nào, và lúc nào thì hiện. Hợp đồng cho app ở `//!` của [`crate::widgets::tooltip`]; chỗ đặt và phần vẽ cũng ở đó.
- API (mục `pub` cấp tệp gốc `src/dispatch.rs`):
  - struct: `Env` L1451, `InputIndex` L676, `InputNode` L564, `InputState` L1214, `PendingSizes` L3993, `Routed` L1470, `UiTimers` L2070
  - enum: `Behavior` L447, `CanvasInput` L1537, `PointerTo` L1552
  - fn: `apply_focus` L1624, `apply_focus_visible` L1642, `area_frames` L4543, `blinking_text_input` L4349, `canvas_ime` L4108, `commit_hover` L2469, `deliver_input` L4209, `end_changes` L2965, `event_started` L1400, `focused_text_input` L4357, `frame_committed` L2737, `host_replaced` L1351, `ime_to_focused` L3805, `init_text_values` L4464, `is_active_row` L973, `key_handled_by_app` L3550, `key_pressed` L3568, `key_released` L3778, `key_target_in_scope` L3663, `next_transition` L4048, `note_input_method` L1570, `pointer_button` L1989, `pointer_left` L1978, `pointer_moved` L1960, `report_ime_area` L4160, `scroll` L3006, `settle_active` L2920, `settle_capture` L2707, `settle_focus` L1664, `settle_overlays` L1732, `settle_tabs` L2627, `sync_pointer` L1890, `sync_pointer_position` L1418, `sync_text_values` L4453, `take_canvas_input` L4176, `text_area_of` L4306, `text_frames` L4504, `text_input` L3793, `text_input_event` L4375, `text_input_of` L4279, `transitions_pending` L4140, `window_focus_lost` L2693
  - const: `DOUBLE_CLICK` L435
  - mod: `dock` L427, `rich_text` L428, `split` L431, `tooltip` L432
- Phương thức (`impl Type`):
  - `InputIndex` (`src/dispatch.rs:711`): `build` L714
  - `InputIndex` (`src/dispatch.rs:978`): `list_rows` L1004, `parent_slot` L1009, `node` L1014, `hit` L1097, `interactive_ids` L1117, `effective_hit_rect` L1129, `splitter_axis` L1134
  - `InputState` (`src/dispatch.rs:1385`): `view_applied` L1387, `modifiers_changed` L1393
  - `UiTimers` (`src/dispatch.rs:2077`): `cancel` L2080, `cancel_click` L2087, `arm_click` L2094, `take_cancelled` L2099, `take_click` L2104, `take_tab_scroll` L2122, `take_tooltip` L2140, `clear` L2145, `click_len` L2154 (test-only), `cancelled` L2160 (test-only)
  - `PendingSizes` (`src/dispatch.rs:3998`): `new` L3999
  - `Sent` (`src/dispatch/sent.rs:13`): `get` L14, `set` L21, `clear` L28
  - `SliderDrag` (`src/dispatch/slider.rs:37`): `holds` L39
  - `SplitState` (`src/dispatch/split.rs:48`): `holds` L50
  - `Tooltip` (`src/dispatch/tooltip.rs:55`): `focused` L57, `fired` L67
- `impl Trait for Type`:
  - `Default for InputIndex` (`src/dispatch.rs:696`): `default`
  - `Default for InputState` (`src/dispatch.rs:1357`): `default`
  - `ClickTimers for HostClickTimers` (`src/dispatch.rs:2171`): `cancel`, `arm`
- Phụ thuộc: `callback`, `components`, `dock_model`, `host`, `id`, `keyboard`, `layout_types`, `layouts`, `painter`, `runtime`, `shortcuts`, `text_edit`, `themes`, `widget_state`, `widgets`
- Được dùng bởi: `app`
- Test đơn vị trong module (`#[test]`): 11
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
  - `DockTree` (`src/dock_model.rs:207`): `new` L210, `root` L228, `group` L232, `split` L236, `group_of` L242, `insert` L250, `apply` L261, `to_spec` L294, `from_spec` L338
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
  - trait: `CaretMetrics` L35, `TextMeasure` L23, `UiHost` L50
- `impl Trait for Type`:
  - `UiHost for Context` (`src/host.rs:213`): `measure_text`, `request_redraw`, `request_redraw_after`, `set_timer_after`, `cancel_timer`, `set_redraw_mode`, `draw`, `set_cursor`, `set_ime_cursor_area`, `proxy`, `exit`, `text_generation`, `set_clipboard_text`, `request_clipboard_text`, `set_ime_allowed`, `window_command`, `system_theme`, `load_font`, `system_font`, `set_generic`, `create_texture`, `update_texture`, `destroy_texture`, `max_texture_dimension`
  - `TextMeasure for Context` (`src/host.rs:293`): `measure`
  - `TextMeasure for UiHost + '_` (`src/host.rs:301`): `measure`
  - `TextMeasure for TextSystem` (`src/host.rs:307`): `measure`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `app`, `dispatch`, `icons`, `layouts`, `runtime`, `widgets`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## icons

- Hiển thị: `pub mod`
- Trách nhiệm: A temporary icon set (experimental): each icon is a Unicode character or a few rectangles, drawn into `DisplayList`.
- Tệp: `src/icons.rs`
- API (mục `pub` cấp tệp gốc `src/icons.rs`): (không có)
- Phương thức (`impl Type`):
  - `Icon` (`src/icons.rs:117`): `glyph` L120, `label` L139, `paint` L160, `paint_scaled` L179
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
- Trách nhiệm: Stable widget identity (experimental).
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
  - `canvas.rs` (theo import; 57 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 16 test)
  - `custom_header.rs` (theo import; 9 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `menu.rs` (theo import; 21 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `radio.rs` (theo import; 24 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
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
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)
  - `virtual_rows.rs` (theo import; 8 test)

## invalidation

- Hiển thị: `pub mod`
- Trách nhiệm: The Invalidation contract of the retained UI (experimental; ADR 0017 QĐ-1, QĐ-2, the rules part of QĐ-3, and QĐ-6).
- Tệp: `src/invalidation.rs`
- API (mục `pub` cấp tệp gốc `src/invalidation.rs`):
  - struct: `Invalidation` L319, `InvalidationCounts` L410
- Phương thức (`impl Type`):
  - `Invalidation` (`src/invalidation.rs:321`): `union` L336, `contains` L342, `intersects` L348, `is_empty` L354
- `impl Trait for Type`:
  - `BitOr for Invalidation` (`src/invalidation.rs:359`): `bitor`
  - `BitOrAssign for Invalidation` (`src/invalidation.rs:367`): `bitor_assign`
  - `fmt::Debug for Invalidation` (`src/invalidation.rs:373`): `fmt`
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
  - struct: `ColumnSpan` L233, `Insets` L67, `LayoutProps` L149
  - enum: `Align` L116, `Justify` L131, `Length` L17, `SplitAxis` L31
  - fn: `intersect` L215, `sane` L199
  - const: `MAX_DIMENSION` L195
- Phương thức (`impl Type`):
  - `SplitAxis` (`src/layout_types.rs:38`): `along` L40, `extent` L48, `shifted` L56
  - `Insets` (`src/layout_types.rs:78`): `all` L83, `symmetric` L88, `new` L93, `horizontal` L103, `vertical` L108
- `impl Trait for Type`:
  - `Default for LayoutProps` (`src/layout_types.rs:174`): `default`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `components`, `dispatch`, `dock_model`, `icons`, `invalidation`, `layouts`, `painter`, `styles`, `widgets`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## layouts

- Hiển thị: `pub mod`
- Trách nhiệm: High-level layouts built on the engine's layout (Split, Dock, Responsive...).
- Tệp:
  - `src/layouts.rs` [22 test]: (gốc module, mô tả ở trên)
  - `src/layouts/caret.rs`: Đo vị trí con trỏ trên một dòng chữ ([`CaretStops`], [`MeasureCaret`]) và ngắt dòng mềm ([`wrap_lines`]): dùng chung cho ô nhập, ô nhiều dòng, hàng danh sách (`crate::widgets`) và chữ nhiều kiểu ([`rich`](super::rich)).
  - `src/layouts/dock.rs` [2 test]: Hình học của `dock` (U-DOCK): từ cây ô phẳng và tỉ lệ tới chỗ của từng thanh tab, nội dung và vạch.
  - `src/layouts/rich.rs` [8 test]: Dàn chữ nhiều kiểu (`RichText`): đo từng đoạn, ngắt dòng cả đoạn văn như một dòng chữ, tra chỗ của con trỏ và vùng chọn.
  - `src/layouts/split.rs` [6 test]: Hình học thuần của `split_pane` (U-SPLIT): chia một trục cho các ô có cỡ tối thiểu, và dời một vạch.
- API (mục `pub` cấp tệp gốc `src/layouts.rs`):
  - struct: `FixedAdvanceMeasure` L59, `LayoutInput` L405, `LayoutNode` L257, `LayoutTree` L347, `ScrollInfo` L156
  - enum: `LayoutError` L428
  - fn: `layout` L1204, `snap_to_pixel` L465
  - `pub use`: `Align` L33, `Insets` L33, `Justify` L33, `LayoutProps` L33, `Length` L33, `MAX_DIMENSION` L33, `TextMeasure` L32
- Phương thức (`impl Type`):
  - `FixedAdvanceMeasure` (`src/layouts.rs:63`): `new` L65
  - `LayoutNode` (`src/layouts.rs:302`): `new` L306
  - `LayoutTree` (`src/layouts.rs:354`): `from_nodes` L358, `nodes` L377, `get` L382, `len` L392, `is_empty` L397
  - `LayoutInput` (`src/layouts.rs:414`): `new` L416
- `impl Trait for Type`:
  - `Default for FixedAdvanceMeasure` (`src/layouts.rs:70`): `default`
  - `TextMeasure for FixedAdvanceMeasure` (`src/layouts.rs:115`): `measure`
  - `fmt::Display for LayoutError` (`src/layouts.rs:435`): `fmt`
  - `std::error::Error for LayoutError` (`src/layouts.rs:448`): `source`
  - `From<ReconcileError> for LayoutError` (`src/layouts.rs:457`): `from`
  - `CaretMetrics for MeasureCaret` (`src/layouts/caret.rs:200`): `caret_positions`
  - `CaretMetrics for CachedMeasureCaret` (`src/layouts/caret.rs:377`): `caret_positions`
  - `TextMeasure for PlainText` (`src/layouts/rich.rs:30`): `measure`
  - `LayoutText for PlainText` (`src/layouts/rich.rs:36`): `caret_stops`
- Phụ thuộc: `components`, `host`, `id`, `layout_types`, `runtime`, `themes`, `widget_state`
- Được dùng bởi: `app`, `dispatch`, `paint`, `painter`, `testing`, `widgets`
- Test đơn vị trong module (`#[test]`): 38
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 57 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 16 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `examples_narrow.rs` (theo import; 2 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `icons.rs` (theo import; 30 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 21 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `style_tokens.rs` (theo import; 6 test)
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
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)
  - `virtual_rows.rs` (theo import; 8 test)

## paint

- Hiển thị: `pub mod`
- Trách nhiệm: Paints a laid-out element tree into the engine's [`DisplayList`] (U4: Panel, Label, Button).
- Tệp:
  - `src/paint.rs` [2 test]: (gốc module, mô tả ở trên)
  - `src/paint/alloc_oracle.rs` (test-only) [10 test]: Oracle của U-ALLOC (`changes/U-ALLOC.md` mục 4, 5); chỉ biên dịch khi test.
- API (mục `pub` cấp tệp gốc `src/paint.rs`):
  - struct: `PaintInput` L84
  - fn: `paint` L224
  - `pub use`: `PaintError` L79
- Phương thức (`impl Type`):
  - `PaintInput` (`src/paint.rs:117`): `new` L119, `with_focused` L175, `with_window_focused` L182, `with_focus_visible` L189, `with_text_generation` L197
- Phụ thuộc: `components`, `id`, `layouts`, `painter`, `runtime`, `themes`, `widgets`
- Được dùng bởi: `app`
- Test đơn vị trong module (`#[test]`): 12
- Test tích hợp (`tests/`):
  - `paint.rs` (theo tên; 50 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `canvas.rs` (theo import; 57 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `dock.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `rounded_clip.rs` (theo import; 11 test)
  - `scroll.rs` (theo import; 82 test)
  - `skel.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `style_tokens.rs` (theo import; 6 test)
  - `tabs.rs` (theo import; 58 test)
  - `text_input_model.rs` (theo import; 2 test)
  - `text_input_paint.rs` (theo import; 17 test)
  - `text_mask.rs` (theo import; 17 test)

## painter

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Primitive vẽ dùng chung: bộ gom lệnh [`Painter`], ngữ cảnh của một nút [`NodeCtx`], lỗi [`PaintError`] và các hàm tiện ích (điều kiện thấy được, hộp vòng focus, bo góc, alpha). Mọi hàm vẽ của `widgets` nhận `Painter`; thứ tự vẽ, clip phẳng và lượt duyệt cây ở [`paint`](crate::paint).
- Tệp: `src/painter.rs`
- API (mục `pub` cấp tệp gốc `src/painter.rs`):
  - struct: `NodeCtx` L290, `PaintEnv` L305, `Painter` L330
  - enum: `PaintError` L24, `PaintPart` L54
  - type: `Trace` L72 (test-only), `TracedCommand` L67 (test-only)
  - fn: `corner_radius` L249, `focus_ring_box` L210, `focus_ring_width` L200, `has_area` L223, `non_negative` L244, `overlaps` L236, `scale_alpha` L257, `visible` L195
  - mod: `counts` L84 (test-only)
- Phương thức (`impl Type`):
  - `Painter` (`src/painter.rs:356`): `new` L357, `traced` L380 (test-only), `set_owner` L392 (test-only), `set_owner` L397, `set_clip` L400, `round` L405, `set_round` L410, `add_round` L416, `snap` L451, `rect` L456, `frame` L461, `path` L483, `text` L488, `image` L493, `clip_group` L501, `surface_color` L616, `surface_of` L629, `border_role` L639, `border_of` L655, `text_color` L665, `backdrop_over` L671, `text_color_over` L677, `on_color_over` L687, `fade` L699, `finish` L707
- `impl Trait for Type`:
  - `fmt::Display for PaintError` (`src/painter.rs:34`): `fmt`
  - `std::error::Error for PaintError` (`src/painter.rs:48`): (không có `fn`)
- Phụ thuộc: `components`, `id`, `layout_types`, `layouts`, `themes`
- Được dùng bởi: `dispatch`, `paint`, `widgets`
- Test đơn vị trong module (`#[test]`): 8
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## retained

- Hiển thị: `mod` (nội bộ)
- Trách nhiệm: Cây giữ lại (retained) nội bộ: arena nút với định danh [`NodeId`] và khoá segment của một đời nút.
- Tệp: `src/retained.rs`
- API (mục `pub` cấp tệp gốc `src/retained.rs`):
  - struct: `Arena` L53, `NodeId` L26
  - enum: `SegmentRole` L187
  - fn: `segment_key` L227, `widget_hash` L208
- Phương thức (`impl Type`):
  - `NodeId` (`src/retained.rs:31`): `index` L34 (test-only), `generation` L40 (test-only)
  - `Arena` (`src/retained.rs:69`): `insert` L74, `remove` L99, `get` L114, `get_mut` L122, `len` L131 (test-only), `slot_count` L137 (test-only), `force_generation` L143 (test-only), `check` L151 (test-only)
- `impl Trait for Type`:
  - `Default for Arena` (`src/retained.rs:59`): `default`
- Phụ thuộc: `id`
- Được dùng bởi: `runtime`, `widgets`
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
- Trách nhiệm: The UI runtime core (experimental).
- Tệp:
  - `src/runtime.rs` [41 test]: (gốc module, mô tả ở trên)
  - `src/runtime/cx.rs`: Định nghĩa [`UiCx`]: ngữ cảnh mà trait [`Ui`](crate::runtime::Ui) nhận trong chữ ký, nên kiểu khai báo ở đây; các phương thức của nó cài ở `crate::app` (chúng gọi `dispatch`). `runtime` không gọi phương thức nào của nó.
- API (mục `pub` cấp tệp gốc `src/runtime.rs`):
  - struct: `KeyPress` L457, `ReconcileReport` L549, `ResolvedWidget` L83, `UiRuntime` L621
  - enum: `EventFlow` L447, `ReconcileError` L55
  - trait: `Ui` L486
  - fn: `resolve_ids` L98
  - `pub use`: `WidgetState` L45
- Phương thức (`impl Type`):
  - `KeyPress` (`src/runtime.rs:466`): `new` L468
  - `UiRuntime` (`src/runtime.rs:714`): `new` L716, `reconcile` L728, `len` L1360, `is_empty` L1365, `contains` L1370, `state` L1375, `state_mut` L1380, `capture` L1385, `capture_mut` L1390, `focused` L1450, `hovered` L1455, `scroll_offset` L1540
- `impl Trait for Type`:
  - `fmt::Display for ReconcileError` (`src/runtime.rs:65`): `fmt`
  - `std::error::Error for ReconcileError` (`src/runtime.rs:79`): (không có `fn`)
  - `Iterator for Preorder` (`src/runtime.rs:366`): `next`
  - `fmt::Debug for Interrupted` (`src/runtime.rs:694`): `fmt`
  - `fmt::Debug for UiCx` (`src/runtime/cx.rs:41`): `fmt`
- Phụ thuộc: `capture`, `components`, `host`, `id`, `invalidation`, `keyboard`, `retained`, `text_edit`, `themes`, `widget_state`
- Được dùng bởi: `app`, `dispatch`, `layouts`, `paint`, `testing`, `widgets`
- Test đơn vị trong module (`#[test]`): 41
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `app_fonts.rs` (theo import; 5 test)
  - `app_headless.rs` (theo import; 2 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 57 test)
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
  - `context_menu.rs` (theo import; 16 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 21 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `split_table.rs` (theo import; 1 test)
  - `style_tokens.rs` (theo import; 6 test)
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
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)
  - `virtual_rows.rs` (theo import; 8 test)

## shortcuts

- Hiển thị: `pub mod`
- Trách nhiệm: Shortcuts (experimental): the key chord [`KeyChord`], reading/writing strings such as `"Ctrl+Shift+T"`, and the binding table [`Shortcuts`] from key chords to application messages.
- Tệp: `src/shortcuts.rs`
- API (mục `pub` cấp tệp gốc `src/shortcuts.rs`):
  - struct: `KeyChord` L119, `Shortcuts` L330
  - enum: `ChordKey` L90, `ChordParseError` L130
- Phương thức (`impl Type`):
  - `KeyChord` (`src/shortcuts.rs:163`): `key` L165, `ctrl` L170, `shift` L175, `alt` L180, `logo` L185, `parse` L205, `matches` L277, `label` L297
  - `Shortcuts` (`src/shortcuts.rs:342`): `new` L344, `bind` L356, `iter` L366, `len` L371, `is_empty` L376
  - `Shortcuts` (`src/shortcuts.rs:381`): `lookup` L383
- `impl Trait for Type`:
  - `Hash for ChordKey` (`src/shortcuts.rs:98`): `hash`
  - `fmt::Display for ChordParseError` (`src/shortcuts.rs:145`): `fmt`
  - `std::error::Error for ChordParseError` (`src/shortcuts.rs:161`): (không có `fn`)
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
- Trách nhiệm: Typed style API, design tokens (color, typography, spacing, radius).
- Tệp: `src/styles.rs`
- API (mục `pub` cấp tệp gốc `src/styles.rs`):
  - struct: `ContrastIssue` L123
  - fn: `audit_text_contrast` L1012, `blend_over` L92, `contrast_ratio` L105, `hex` L24, `relative_luminance` L98
  - const: `WCAG_AA_NON_TEXT` L21, `WCAG_AA_NORMAL_TEXT` L17
- Phương thức (`impl Type`):
  - `ContrastIssue` (`src/styles.rs:140`): `new` L142
- Phụ thuộc: `layout_types`
- Được dùng bởi: `themes`
- Test đơn vị trong module (`#[test]`): 70
- Test tích hợp (`tests/`):
  - `canvas.rs` (theo import; 57 test)
  - `checkbox.rs` (theo import; 19 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `icons.rs` (theo import; 30 test)
  - `list.rs` (theo import; 53 test)
  - `menu.rs` (theo import; 21 test)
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
- Trách nhiệm: Test tools for the UI layer (experimental): dump a `DisplayList` to text for golden comparison, safe golden comparison, [`FakeHost`] as a fake environment for [`UiHost`](crate::app::UiHost), and [`Harness`], which runs a whole [`UiApp`](crate::app::UiApp) on `FakeHost` with virtual time (with ready-made input injectors: `click`, `press`, `type_text`...) and [`audit_targets`], which checks minimum hit areas.
- Tệp:
  - `src/testing/audit.rs`: Kiểm tra cỡ chữ trên `DisplayList` (WCAG: chữ giao diện không nhỏ hơn mức tối thiểu).
  - `src/testing/harness.rs` [2 test]: [`Harness`]: chạy một [`UiApp`] trên [`FakeHost`] với thời gian ảo, thuần CPU (không font, không GPU).
  - `src/testing/host.rs`: [`FakeHost`]: môi trường giả cho [`UiHost`], dùng thời gian ảo.
  - `src/testing/mod.rs` [9 test]: (gốc module, mô tả ở trên)
  - `src/testing/scripted.rs`: Chạy một [`UiApp`] trên `headless` THẬT của engine với kịch bản input theo thời gian ảo: cùng vòng lặp, `Context`, hẹn giờ và `Proxy` như đường cửa sổ, nhưng không cửa sổ và (với [`UiApp::with_draw`]`(false)`) không GPU. Đo chữ bằng `Context::measure_text` thật nên cần font hệ thống; thiếu font thì chạy trả `Error::Font` (test in `SKIPPED`, trừ khi đặt `MACON_REQUIRE_GPU`).
  - `src/testing/targets.rs` [2 test]: [`audit_targets`]: kiểm vùng bấm tối thiểu (WCAG 2.5.8) của các widget nhận click hoặc focus.
- API (mục `pub` cấp tệp gốc `src/testing/mod.rs`):
  - fn: `assert_golden` L247, `dump_display_list` L234
  - `pub use`: `FakeClipboardWrite` L27, `FakeHost` L27, `FiredTimer` L27, `Harness` L26, `HarnessBuilder` L26, `ScriptedRun` L28, `TargetIssue` L29, `TextSizeIssue` L25, `audit_targets` L29, `audit_text_sizes` L25, `click_events` L28, `run_scripted` L28, `run_scripted_app` L28
- Phương thức (`impl Type`):
  - `TextSizeIssue` (`src/testing/audit.rs:20`): `new` L22
  - `Harness` (`src/testing/harness.rs:50`): `new` L57, `builder` L63, `with_focus_escape` L90, `send` L99, `send_before_redraw` L109, `post` L126, `click` L149, `click_at` L165, `press` L185, `key` L202, `type_text` L215, `ime_preedit` L220, `hover` L228, `scroll_at` L234, `put_clipboard` L242, `set_clipboard_available` L248, `set_clipboard_write` L254, `window_focus` L260, `focused` L265, `click_count` L270, `interactive_ids` L277, `advance` L293, `render` L346, `presented` L360, `exited` L366, `redraw_count` L371, `view_count` L376, `draw_count` L381, `app` L386, `app_mut` L392, `ui_app` L397, `layout` L424, `rect_of` L429, `host` L434
  - `HarnessBuilder` (`src/testing/harness.rs:503`): `scale` L509, `measure` L517, `caret_metrics` L524, `start` L534
  - `FakeHost` (`src/testing/host.rs:115`): `new` L117, `with_measure` L122, `set_caret_metrics` L154, `now` L165, `advance` L171, `next_deadline` L177, `advance_to` L184, `take_redraw_request` L200, `pending_draw` L208, `take_draw` L215, `end_event` L225, `ime_allowed_calls` L239, `ime_area` L244, `cursor` L249, `exited` L254, `set_system_theme` L259, `redraw_mode` L264, `pending_timers` L269, `begin_event` L279, `take_clipboard_answer` L300, `clipboard` L319, `put_clipboard` L324, `set_clipboard_available` L332, `set_clipboard_write` L338
- `impl Trait for Type`:
  - `std::fmt::Debug for Harness` (`src/testing/harness.rs:553`): `fmt`
  - `Default for FakeHost` (`src/testing/host.rs:349`): `default`
  - `std::fmt::Debug for FakeHost` (`src/testing/host.rs:355`): `fmt`
  - `TextMeasure for FakeHost` (`src/testing/host.rs:374`): `measure`
  - `UiHost for FakeHost` (`src/testing/host.rs:380`): `measure_text`, `request_redraw`, `request_redraw_after`, `set_timer_after`, `cancel_timer`, `set_redraw_mode`, `draw`, `set_cursor`, `set_ime_allowed`, `set_ime_cursor_area`, `proxy`, `exit`, `system_theme`, `text_generation`, `load_font`, `set_generic`, `caret_metrics`, `set_clipboard_text`, `request_clipboard_text`
  - `App for Counting` (`src/testing/scripted.rs:47`): `event`
- Phụ thuộc: `app`, `components`, `id`, `layouts`, `runtime`, `shortcuts`, `widgets`
- Được dùng bởi: (không module nào trong crate)
- Test đơn vị trong module (`#[test]`): 13
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `app_fonts.rs` (theo import; 5 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 57 test)
  - `canvas_gate.rs` (theo import; 3 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `canvas_model.rs` (theo import; 10 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 16 test)
  - `custom_header.rs` (theo import; 9 test)
  - `dispatch.rs` (theo import; 99 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `examples_narrow.rs` (theo import; 2 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `headless_scripted.rs` (theo import; 13 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `icons.rs` (theo import; 30 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `key_routing_model.rs` (theo import; 2 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 21 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `radio.rs` (theo import; 24 test)
  - `rebuild_layout.rs` (theo import; 5 test)
  - `retained.rs` (theo import; 1 test)
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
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
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)
  - `virtual_rows.rs` (theo import; 8 test)

## text_edit

- Hiển thị: `pub mod`
- Trách nhiệm: The pure text editing core (U8a): state, commands and transformations, independent of layout, fonts or GPU.
- Tệp:
  - `src/text_edit.rs` [17 test]: (gốc module, mô tả ở trên)
  - `src/text_edit/history.rs`: Lịch sử hoàn tác của [`TextEditState`](super::TextEditState): các bước sửa dạng "thay `removed` tại `start` bằng `inserted`", có trần số bước và số byte (U-TEXT-UNDO).
- API (mục `pub` cấp tệp gốc `src/text_edit.rs`):
  - struct: `EditOutcome` L160, `Preedit` L55, `TextEditState` L187
  - enum: `EditCommand` L106, `Motion` L88
  - fn: `command_for_key` L816
  - `pub use`: `UNDO_GROUP_BYTES` L46, `UNDO_MAX_BYTES` L46, `UNDO_MAX_STEPS` L46
- Phương thức (`impl Type`):
  - `Preedit` (`src/text_edit.rs:62`): `new` L64
  - `TextEditState` (`src/text_edit.rs:261`): `new` L264, `multiline` L288, `is_multiline` L302, `with_max_bytes` L314, `max_bytes` L323, `with_max_len` L330, `with_masked` L346, `is_masked` L355, `max_len` L394, `text` L399, `caret` L404, `selection` L409, `selected_text` L414, `preedit` L419, `display` L430, `set_text` L458, `apply` L475
- `impl Trait for Type`:
  - `PartialEq for TextEditState` (`src/text_edit.rs:213`): `eq`
  - `Eq for TextEditState` (`src/text_edit.rs:239`): (không có `fn`)
  - `std::fmt::Debug for TextEditState` (`src/text_edit.rs:243`): `fmt`
  - `std::fmt::Debug for History` (`src/text_edit/history.rs:98`): `fmt`
- Phụ thuộc: (không module nào trong crate)
- Được dùng bởi: `components`, `dispatch`, `runtime`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 17
- Test tích hợp (`tests/`):
  - `text_edit.rs` (theo tên; 65 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)

## themes

- Hiển thị: `pub mod`
- Trách nhiệm: Light/Dark theme (experimental): tokens for color, corner radius, elevation, spacing, text and motion.
- Tệp:
  - `src/themes.rs` [22 test]: (gốc module, mô tả ở trên)
  - `src/themes/roles.rs`: Vai trò của chữ, nền, viền và bậc nổi: khoá chọn token trong `Theme`. Ở module con này để `themes` không phụ thuộc `components`; đường dẫn công khai là `macon_ui::components::{TextRole, SurfaceRole, BorderRole, Elevation}` (`components` re-export).
- API (mục `pub` cấp tệp gốc `src/themes.rs`):
  - struct: `ColorTokens` L74, `ContrastCheck` L158, `ControlTokens` L566, `ElevationLevel` L361, `ElevationTokens` L411, `MotionTokens` L669, `RadiusTokens` L325, `SpacingTokens` L449, `StateLayers` L51, `Theme` L702, `Typography` L485
  - enum: `ColorRole` L117, `Density` L656, `ThemeMode` L41
- Phương thức (`impl Type`):
  - `StateLayers` (`src/themes.rs:60`): `new` L62
  - `ContrastCheck` (`src/themes.rs:170`): `new` L172, `ratio` L177, `passes` L182
  - `ColorTokens` (`src/themes.rs:187`): `text_pairs` L189, `all` L210, `named` L229, `role` L243, `contrast_checks` L276
  - `RadiusTokens` (`src/themes.rs:340`): `new` L347
  - `ElevationLevel` (`src/themes.rs:372`): `new` L377
  - `ElevationTokens` (`src/themes.rs:420`): `new` L422, `level` L427
  - `SpacingTokens` (`src/themes.rs:462`): `new` L477
  - `Typography` (`src/themes.rs:516`): `caption_style` L524, `body_style` L529, `title_style` L534, `headline_style` L539, `mono_style` L544, `style_for` L552
  - `ControlTokens` (`src/themes.rs:602`): `new` L608, `target_sizes` L641
  - `MotionTokens` (`src/themes.rs:680`): `new` L682
  - `Theme` (`src/themes.rs:721`): `light` L723, `dark` L763, `with_density` L818
- `impl Trait for Type`:
  - `Default for Theme` (`src/themes.rs:910`): `default`
- Phụ thuộc: `styles`
- Được dùng bởi: `app`, `components`, `dispatch`, `icons`, `layouts`, `paint`, `painter`, `runtime`, `widget_state`, `widgets`
- Test đơn vị trong module (`#[test]`): 22
- Test tích hợp (`tests/`):
  - `app.rs` (theo import; 32 test)
  - `app_fonts.rs` (theo import; 5 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_rebuild.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_tree.rs` (theo import; 6 test)
  - `canvas.rs` (theo import; 57 test)
  - `canvas_scroll.rs` (theo import; 2 test)
  - `canvas_text.rs` (theo import; 6 test)
  - `checkbox.rs` (theo import; 19 test)
  - `dock.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `engine_contract.rs` (theo import; 50 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `font_weight.rs` (theo import; 7 test)
  - `icons.rs` (theo import; 30 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `invalidation_counts.rs` (theo import; 1 test)
  - `layout.rs` (theo import; 22 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 21 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
  - `scroll.rs` (theo import; 82 test)
  - `scroll_intent_model.rs` (theo import; 1 test)
  - `scroll_tabs.rs` (theo import; 4 test)
  - `skel.rs` (theo import; 37 test)
  - `slider.rs` (theo import; 37 test)
  - `split.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `style_tokens.rs` (theo import; 6 test)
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
  - `src/widget_state/rich_text.rs` [4 test]: Vùng chọn của một `RichText` chọn được ([`TextSelection`]), giữ ở `WidgetState::rich_text`.
  - `src/widget_state/scroll.rs` [4 test]: Yêu cầu cuộn vào tầm nhìn đang chờ ([`PendingScroll`]) và bộ phân xử các nguồn cuộn ([`ScrollIntent::arbitrate`]). Quy tắc và bảng ở mục "Phân xử" của tài liệu [`widgets::scroll`](crate::widgets::scroll), nơi cũng thực hiện yêu cầu.
  - `src/widget_state/virtual_list.rs`: [`VirtualState`]: phần mà runtime giữ theo **đời** của một node danh sách ảo. Nằm ngoài `WidgetState`: `WidgetState` được so và chép theo từng nút ở mỗi khung, còn phần này chỉ danh sách ảo có.
- API (mục `pub` cấp tệp gốc `src/widget_state.rs`):
  - struct: `AreaCaret` L104, `RevealKey` L71, `WidgetState` L21
  - mod: `canvas` L10, `rich_text` L11, `scroll` L12, `virtual_list` L13
- Phương thức (`impl Type`):
  - `RevealKey` (`src/widget_state.rs:78`): `of` L79
  - `AreaCaret` (`src/widget_state.rs:111`): `goal` L113, `upstream` L118, `with_revealed` L123, `with_goal_for_test` L130 (test-only), `with_revealed_for_test` L137 (test-only)
  - `CanvasLife` (`src/widget_state/canvas.rs:247`): `fingerprint` L255 (test-only), `retire` L275, `click_lost` L302, `next_farewell` L316, `farewell` L322, `has_farewells` L327, `take_retired_timers` L332, `click_step` L340, `click_count` L444, `hit` L449, `put` L460, `retain` L465, `ids` L471 (test-only), `size_event` L492, `size_delivered` L506, `ime_reported` L520 (test-only), `ime_changed` L532, `ime_delivered` L537, `forget_host_ime` L543, `ime_forget` L551
  - `TextSelection` (`src/widget_state/rich_text.rs:17`): `new` L19, `range` L27, `selected` L32, `collapsed` L37, `all` L45, `on_text` L55
  - `PendingScroll` (`src/widget_state/scroll.rs:22`): `take_for_frame` L26, `take_caret` L39, `needs_layout` L53
  - `EndState` (`src/widget_state/scroll.rs:70`): `moved` L73, `settled` L84
  - `ScrollIntent` (`src/widget_state/scroll.rs:142`): `arbitrate` L145
- `impl Trait for Type`:
  - `ClickTimers for RetiredTimers` (`src/widget_state/canvas.rs:179`): `cancel`, `arm`
  - `ClickTimers for NoTimers` (`src/widget_state/canvas.rs:192`): `cancel`, `arm`
  - `Clone for CanvasLife` (`src/widget_state/canvas.rs:234`): `clone`
- Phụ thuộc: `components`, `id`, `text_edit`, `themes`
- Được dùng bởi: `app`, `dispatch`, `invalidation`, `layouts`, `runtime`, `widgets`
- Test đơn vị trong module (`#[test]`): 21
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets

- Hiển thị: `pub mod`
- Trách nhiệm: The concrete widgets and the "attachment points" for adding new widgets with the fewest conflicts when several WPs run in parallel.
- Tệp:
  - `src/widgets/button.rs`: Paints `Button`: background by tone, hover/pressed state layer, centred text.
  - `src/widgets/canvas.rs` [7 test]: `Canvas`: a widget for the app to draw itself (the slot for `term_view` in macon-term).
  - `src/widgets/checkbox.rs`: `Checkbox` (experimental, U-CHECKBOX): a labeled check box.
  - `src/widgets/dock.rs`: `Dock` (experimental, U-DOCK): composable panel frame. A container of nested splits, each pane a group of tabs.
  - `src/widgets/image.rs` [5 test]: The image element (U-IMAGE): places an application texture into the content area on the pixel grid and draws it over a `surface` background.
  - `src/widgets/label.rs`: Paints `Label`: one text run placed at the corner of the content area.
  - `src/widgets/list.rs` [49 test]: `ListView`: a grouped list with selection (U-LIST), used for the sidebar (spec 7.2) and the command palette.
  - `src/widgets/menu.rs`: `Menu`: a list of commands in an anchored overlay. U-POPUP.
  - `src/widgets/mod.rs`: (gốc module, mô tả ở trên)
  - `src/widgets/modal.rs`: `Modal`: focus-trapping overlay (confirmation box, command palette). U-OVERLAY.
  - `src/widgets/panel.rs`: Paints the background and border of containers (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) and of a `Label` with a background.
  - `src/widgets/popup.rs`: `Popup`: overlay anchored to a widget or a point (the basis of menus, pickers). U-POPUP.
  - `src/widgets/progress.rs`: `ProgressBar` (experimental, U-FORMS): determinate progress bar.
  - `src/widgets/radio.rs`: `RadioGroup` (experimental, U-FORMS): exactly-one-choice group.
  - `src/widgets/rich_text.rs`: Text made of styled runs that the user can select and copy (U-RICH-TEXT, experimental): a chat reply, a help page.
  - `src/widgets/scroll.rs`: Vertical `ScrollView` (U7) and horizontal `ScrollRow` (ui#96): scrollbar painting, and the two frame-commit steps of scrolling (writing the clamped offset back to the runtime, performing "scroll into view" requests).
  - `src/widgets/select.rs`: `Select`: a button showing the chosen value, opening a [`Menu`] to change it. U-POPUP.
  - `src/widgets/slider.rs`: `Slider` (experimental, U-FORMS): a slider that picks a number within a range.
  - `src/widgets/split.rs`: `SplitPane` (experimental, U-SPLIT): several columns or rows, with a draggable divider between adjacent panes to resize them.
  - `src/widgets/switch.rs`: `Switch` (experimental, U-FORMS): an on/off switch with a label.
  - `src/widgets/table.rs`: `Table` (experimental, U-TABLE): a multi-column table, with header dividers dragged to resize columns, and virtualized rows.
  - `src/widgets/tabs.rs` [4 test]: Tab bar ([`TabBar`], U-TABS): description, geometry, painting and pure event logic.
  - `src/widgets/tabs/frame_tests.rs` (test-only) [2 test]: Test thuộc tính ngẫu nhiên của các vùng bấm trong `TabFrame` (Codex tabs-r4, `changes/U-TABS.md` mục "Codex tabs-r4").
  - `src/widgets/tabs/model_tests.rs` (test-only) [1 test]: Test mô hình tham chiếu ngẫu nhiên của thanh tab (Codex tabs-r3, `changes/U-TABS.md` mục "Bảng trạng thái nhấn").
  - `src/widgets/text_area.rs`: `TextArea`: a controlled **multi-line** text editor, built on the editing core [`TextEditState`] in multi-line mode ([`TextEditState::multiline`]) and on the same foundation as [`TextInput`](crate::widgets::text_input::TextInput).
  - `src/widgets/text_area/tests.rs` (test-only) [11 test]: (test đơn vị)
  - `src/widgets/text_input.rs` [25 test]: `TextInput` (U8b): **single-line** text input, controlled, built on the U8a editing core [`TextEditState`].
  - `src/widgets/text_input/props.rs` (test-only) [5 test]: Kiểm tra theo thuộc tính của khung đã vẽ (Codex u8b-r6): vòng 7 của cùng khu vực (`TextFrame`, ánh xạ preedit/con trỏ, bảng `CaretStops`) đều là lỗi "trường hợp biên Unicode/preedit", nên lớp lỗi được đóng bằng **một mô hình tham chiếu** chạy trên đầu vào ngẫu nhiên thay vì thêm từng ví dụ.
  - `src/widgets/tooltip.rs`: The tooltip of an element ([`Element::tooltip`](crate::components::Element::tooltip)): short text shown next to it, above everything else.
  - `src/widgets/virtual_list.rs`: `VirtualList`: a list that only builds rows around the viewport, for lists from a few hundred to hundreds of thousands of rows (U-VIRTUAL-LIST). For short lists use [`crate::widgets::list`]: same rows, same keys, same mouse.
- API (mục `pub` cấp tệp gốc `src/widgets/mod.rs`):
  - mod: `button` L108, `canvas` L109, `checkbox` L110, `dock` L111, `image` L112, `label` L113, `list` L114, `menu` L115, `modal` L116, `panel` L117, `popup` L118, `progress` L119, `radio` L120, `rich_text` L121, `scroll` L122, `select` L123, `slider` L124, `split` L125, `switch` L126, `table` L127, `tabs` L128, `text_area` L129, `text_input` L130, `tooltip` L131, `virtual_list` L132
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/canvas.rs:141`): `canvas` L143
  - `Element` (`src/widgets/checkbox.rs:57`): `checkbox` L60
  - `Element` (`src/widgets/dock.rs:108`): `dock` L113
  - `ListSection` (`src/widgets/list.rs:155`): `new` L157, `title` L169, `collapsed` L176, `on_toggle` L183
  - `ListView` (`src/widgets/list.rs:195`): `new` L197, `flat` L202, `sections` L207
  - `Element` (`src/widgets/list.rs:212`): `list` L217
  - `Menu` (`src/widgets/menu.rs:62`): `new` L65, `item` L77, `separator` L84, `match_width` L93
  - `Element` (`src/widgets/menu.rs:99`): `menu` L102
  - `Modal` (`src/widgets/modal.rs:106`): `new` L109, `on_dismiss` L122, `placement` L129, `width` L137, `scrim` L145, `initial_focus` L158
  - `Element` (`src/widgets/modal.rs:164`): `modal` L167
  - `Popup` (`src/widgets/popup.rs:54`): `new` L56, `on_dismiss` L68, `initial_focus` L76, `match_width` L83
  - `Element` (`src/widgets/popup.rs:89`): `popup` L92
  - `Element` (`src/widgets/progress.rs:39`): `progress_bar` L42
  - `Element` (`src/widgets/radio.rs:58`): `radio_group` L61
  - `Element` (`src/widgets/rich_text.rs:88`): `rich_text` L91
  - `Select` (`src/widgets/select.rs:36`): `new` L39, `option` L52, `placeholder` L59, `disabled` L66
  - `Select` (`src/widgets/select.rs:72`): `button` L75, `menu` L85
  - `Element` (`src/widgets/slider.rs:76`): `slider` L79
  - `Element` (`src/widgets/split.rs:191`): `split_pane` L196
  - `Element` (`src/widgets/switch.rs:51`): `switch` L54
  - `Element` (`src/widgets/table.rs:148`): `table` L151
  - `TabBar` (`src/widgets/tabs.rs:97`): `close_visible` L105, `strip` L113
  - `Element` (`src/widgets/tabs.rs:126`): `tab_bar` L129
  - `TabBar` (`src/widgets/tabs.rs:188`): `hit_test` L193, `click` L212, `key` L236, `wheel` L262
  - `TabStrip` (`src/widgets/tabs.rs:406`): `compute` L414, `bar` L477, `strip_rect` L482, `tab_width` L487, `scroll` L492, `max_scroll` L497, `overflow` L502, `has_scroll_buttons` L508, `count` L513, `clamp_scroll` L519, `can_scroll_prev` L528, `can_scroll_next` L533, `prev_button` L539, `next_button` L550, `tab_rect` L579, `tab_at` L597, `close_rect` L630, `visible_range` L647, `reveal` L670
  - `Element` (`src/widgets/text_area.rs:117`): `text_area` L121
  - `Element` (`src/widgets/text_input.rs:176`): `text_input` L182
  - `Element` (`src/widgets/virtual_list.rs:173`): `virtual_list` L178
- `impl Trait for Type`:
  - `From<&ListEntry<Msg>> for EntryFacts` (`src/widgets/list.rs:321`): `from`
  - `RowSource<Msg> for Vec` (`src/widgets/list.rs:411`): `len`, `key`, `facts`, `position`, `first_selected`
  - `Hasher for TextHasher` (`src/widgets/list.rs:744`): `write`, `write_u8`, `finish`
  - `RowMeasure for Measuring` (`src/widgets/list.rs:1102`): `with_stops`, `run_width`, `head_width`
  - `RowMeasure for Reading` (`src/widgets/list.rs:1126`): `with_stops`, `run_width`, `head_width`
  - `std::fmt::Debug for ClipboardRequest` (`src/widgets/text_input.rs:915`): `fmt`
  - `Default for CaretBlink` (`src/widgets/text_input.rs:1105`): `default`
  - `fmt::Display for VirtualListError` (`src/widgets/virtual_list.rs:200`): `fmt`
  - `std::error::Error for VirtualListError` (`src/widgets/virtual_list.rs:214`): (không có `fn`)
  - `RowSource<Msg> for VirtualRows` (`src/widgets/virtual_list.rs:840`): `len`, `key`, `facts`, `position`, `first_selected`
- Phụ thuộc: `components`, `dock_model`, `host`, `icons`, `id`, `layout_types`, `layouts`, `painter`, `retained`, `runtime`, `text_edit`, `themes`, `widget_state`
- Được dùng bởi: `app`, `dispatch`, `paint`, `testing`
- Test đơn vị trong module (`#[test]`): 109
- Test tích hợp (`tests/`):
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `bench_text_input.rs` (theo import; 7 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `canvas.rs` (theo import; 57 test)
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
  - `context_menu.rs` (theo import; 16 test)
  - `dock.rs` (theo import; 31 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `hit_audit_model.rs` (theo import; 2 test)
  - `image.rs` (theo import; 16 test)
  - `image_gpu.rs` (theo import; 11 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `menu.rs` (theo import; 21 test)
  - `modal.rs` (theo import; 64 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `modal_lifecycle.rs` (theo import; 16 test)
  - `modal_scroll.rs` (theo import; 9 test)
  - `paint.rs` (theo import; 50 test)
  - `popup.rs` (theo import; 26 test)
  - `progress.rs` (theo import; 8 test)
  - `radio.rs` (theo import; 24 test)
  - `rich_text.rs` (theo import; 41 test)
  - `rounded_clip.rs` (theo import; 11 test)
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
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)
  - `virtual_rows.rs` (theo import; 8 test)

## widgets::button

- Hiển thị: `pub mod`
- Trách nhiệm: Paints `Button`: background by tone, hover/pressed state layer, centred text.
- Tệp: `src/widgets/button.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/button.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets::canvas

- Hiển thị: `pub mod`
- Trách nhiệm: `Canvas`: a widget for the app to draw itself (the slot for `term_view` in macon-term).
- Tệp: `src/widgets/canvas.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/canvas.rs`):
  - `pub use`: `Canvas` L139, `CanvasEvent` L139, `CanvasPaint` L139
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/canvas.rs:141`): `canvas` L143
- Test đơn vị trong module (`#[test]`): 7
- Test tích hợp (`tests/`):
  - `canvas.rs` (theo tên; 57 test)
  - `canvas_gate.rs` (theo tên; 3 test)
  - `canvas_modal.rs` (theo tên; 4 test)
  - `canvas_model.rs` (theo tên; 10 test)
  - `canvas_scroll.rs` (theo tên; 2 test)
  - `canvas_text.rs` (theo tên; 6 test)
  - `canvas_textgen.rs` (theo tên; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `clipboard.rs` (theo import; 46 test)
  - `context_menu.rs` (theo import; 16 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `rounded_clip.rs` (theo import; 11 test)
  - `split_input.rs` (theo import; 37 test)
  - `text_generation_observe.rs` (theo import; 4 test)
  - `text_input.rs` (theo import; 55 test)
  - `virtual_rows.rs` (theo import; 8 test)

## widgets::checkbox

- Hiển thị: `pub mod`
- Trách nhiệm: `Checkbox` (experimental, U-CHECKBOX): a labeled check box.
- Tệp: `src/widgets/checkbox.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/checkbox.rs`):
  - `pub use`: `CheckState` L55, `Checkbox` L55
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/checkbox.rs:57`): `checkbox` L60
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `checkbox.rs` (theo tên; 19 test)
  - `checkbox_input.rs` (theo tên; 15 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `font_weight.rs` (theo import; 7 test)
  - `table_widgets.rs` (theo import; 13 test)

## widgets::dock

- Hiển thị: `pub mod`
- Trách nhiệm: `Dock` (experimental, U-DOCK): composable panel frame. A container of nested splits, each pane a group of tabs.
- Tệp: `src/widgets/dock.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/dock.rs`):
  - `pub use`: `Dock` L84, `DockAction` L86, `DockError` L86, `DockParts` L84, `DockSide` L86, `DockSpec` L86, `DockTab` L84, `DockTarget` L86, `DockTree` L86, `GroupId` L86, `SplitAxis` L88, `SplitId` L86, `dock_panel_key` L84, `dock_tabs_key` L84
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/dock.rs:108`): `dock` L113
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `dock.rs` (theo tên; 31 test)
  - `dock_drag.rs` (theo tên; 31 test)

## widgets::image

- Hiển thị: `pub mod`
- Trách nhiệm: The image element (U-IMAGE): places an application texture into the content area on the pixel grid and draws it over a `surface` background.
- Tệp: `src/widgets/image.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/image.rs`):
  - `pub use`: `Image` L13, `ImageFit` L13, `ImageSource` L13
- Test đơn vị trong module (`#[test]`): 5
- Test tích hợp (`tests/`):
  - `image.rs` (theo tên; 16 test)
  - `image_gpu.rs` (theo tên; 11 test)
  - `elevation.rs` (theo import; 12 test)

## widgets::label

- Hiển thị: `pub mod`
- Trách nhiệm: Paints `Label`: one text run placed at the corner of the content area.
- Tệp: `src/widgets/label.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/label.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets::list

- Hiển thị: `pub mod`
- Trách nhiệm: `ListView`: a grouped list with selection (U-LIST), used for the sidebar (spec 7.2) and the command palette.
- Tệp: `src/widgets/list.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/list.rs`):
  - struct: `ListSection` L141, `ListView` L191
  - `pub use`: `ListEntry` L125, `ListHeader` L125, `ListItem` L125
- Phương thức (`impl Type`):
  - `ListSection` (`src/widgets/list.rs:155`): `new` L157, `title` L169, `collapsed` L176, `on_toggle` L183
  - `ListView` (`src/widgets/list.rs:195`): `new` L197, `flat` L202, `sections` L207
  - `Element` (`src/widgets/list.rs:212`): `list` L217
- `impl Trait for Type`:
  - `From<&ListEntry<Msg>> for EntryFacts` (`src/widgets/list.rs:321`): `from`
  - `RowSource<Msg> for Vec` (`src/widgets/list.rs:411`): `len`, `key`, `facts`, `position`, `first_selected`
  - `Hasher for TextHasher` (`src/widgets/list.rs:744`): `write`, `write_u8`, `finish`
  - `RowMeasure for Measuring` (`src/widgets/list.rs:1102`): `with_stops`, `run_width`, `head_width`
  - `RowMeasure for Reading` (`src/widgets/list.rs:1126`): `with_stops`, `run_width`, `head_width`
- Test đơn vị trong module (`#[test]`): 49
- Test tích hợp (`tests/`):
  - `list.rs` (theo tên; 53 test)
  - `list_text_clip.rs` (theo tên; 16 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `context_menu.rs` (theo import; 16 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 50 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `text_input.rs` (theo import; 55 test)
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_list.rs` (theo import; 55 test)
  - `virtual_list_model.rs` (theo import; 2 test)

## widgets::menu

- Hiển thị: `pub mod`
- Trách nhiệm: `Menu`: a list of commands in an anchored overlay. U-POPUP.
- Tệp: `src/widgets/menu.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/menu.rs`):
  - struct: `Menu` L54
  - `pub use`: `MenuItem` L49
- Phương thức (`impl Type`):
  - `Menu` (`src/widgets/menu.rs:62`): `new` L65, `item` L77, `separator` L84, `match_width` L93
  - `Element` (`src/widgets/menu.rs:99`): `menu` L102
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `menu.rs` (theo tên; 21 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `context_menu.rs` (theo import; 16 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `rich_text.rs` (theo import; 41 test)

## widgets::modal

- Hiển thị: `pub mod`
- Trách nhiệm: `Modal`: focus-trapping overlay (confirmation box, command palette). U-OVERLAY.
- Tệp: `src/widgets/modal.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/modal.rs`):
  - struct: `Modal` L97
  - `pub use`: `Placement` L91
- Phương thức (`impl Type`):
  - `Modal` (`src/widgets/modal.rs:106`): `new` L109, `on_dismiss` L122, `placement` L129, `width` L137, `scrim` L145, `initial_focus` L158
  - `Element` (`src/widgets/modal.rs:164`): `modal` L167
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `modal.rs` (theo tên; 64 test)
  - `modal_key_scope.rs` (theo tên; 16 test)
  - `modal_lifecycle.rs` (theo tên; 16 test)
  - `modal_scroll.rs` (theo tên; 9 test)
  - `canvas_modal.rs` (theo import; 4 test)
  - `checkbox_input.rs` (theo import; 15 test)
  - `dock_drag.rs` (theo import; 31 test)
  - `elevation.rs` (theo import; 12 test)
  - `focus_visible.rs` (theo import; 32 test)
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
- Trách nhiệm: Paints the background and border of containers (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`) and of a `Label` with a background.
- Tệp: `src/widgets/panel.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/panel.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`): (không có tệp ghép theo tên hay import)

## widgets::popup

- Hiển thị: `pub mod`
- Trách nhiệm: `Popup`: overlay anchored to a widget or a point (the basis of menus, pickers). U-POPUP.
- Tệp: `src/widgets/popup.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/popup.rs`):
  - struct: `Popup` L46
  - `pub use`: `Anchor` L41
- Phương thức (`impl Type`):
  - `Popup` (`src/widgets/popup.rs:54`): `new` L56, `on_dismiss` L68, `initial_focus` L76, `match_width` L83
  - `Element` (`src/widgets/popup.rs:89`): `popup` L92
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `popup.rs` (theo tên; 26 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `context_menu.rs` (theo import; 16 test)
  - `elevation.rs` (theo import; 12 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `menu.rs` (theo import; 21 test)
  - `rich_text.rs` (theo import; 41 test)

## widgets::progress

- Hiển thị: `pub mod`
- Trách nhiệm: `ProgressBar` (experimental, U-FORMS): determinate progress bar.
- Tệp: `src/widgets/progress.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/progress.rs`):
  - `pub use`: `ProgressBar` L37
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/progress.rs:39`): `progress_bar` L42
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `progress.rs` (theo tên; 8 test)

## widgets::radio

- Hiển thị: `pub mod`
- Trách nhiệm: `RadioGroup` (experimental, U-FORMS): exactly-one-choice group.
- Tệp: `src/widgets/radio.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/radio.rs`):
  - `pub use`: `Radio` L56, `RadioGroup` L56, `RadioSpec` L56
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/radio.rs:58`): `radio_group` L61
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `radio.rs` (theo tên; 24 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)

## widgets::rich_text

- Hiển thị: `pub mod`
- Trách nhiệm: Text made of styled runs that the user can select and copy (U-RICH-TEXT, experimental): a chat reply, a help page.
- Tệp: `src/widgets/rich_text.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/rich_text.rs`):
  - `pub use`: `RichText` L86, `TextRun` L86
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/rich_text.rs:88`): `rich_text` L91
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `rich_text.rs` (theo tên; 41 test)
  - `variable_list.rs` (theo import; 38 test)

## widgets::scroll

- Hiển thị: `pub mod`
- Trách nhiệm: Vertical `ScrollView` (U7) and horizontal `ScrollRow` (ui#96): scrollbar painting, and the two frame-commit steps of scrolling (writing the clamped offset back to the runtime, performing "scroll into view" requests).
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
- Trách nhiệm: `Select`: a button showing the chosen value, opening a [`Menu`] to change it. U-POPUP.
- Tệp: `src/widgets/select.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/select.rs`):
  - struct: `Select` L27
- Phương thức (`impl Type`):
  - `Select` (`src/widgets/select.rs:36`): `new` L39, `option` L52, `placeholder` L59, `disabled` L66
  - `Select` (`src/widgets/select.rs:72`): `button` L75, `menu` L85
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `cancelled_touch.rs` (theo import; 9 test)
  - `menu.rs` (theo import; 21 test)

## widgets::slider

- Hiển thị: `pub mod`
- Trách nhiệm: `Slider` (experimental, U-FORMS): a slider that picks a number within a range.
- Tệp: `src/widgets/slider.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/slider.rs`):
  - `pub use`: `Slider` L68
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/slider.rs:76`): `slider` L79
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `slider.rs` (theo tên; 37 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)

## widgets::split

- Hiển thị: `pub mod`
- Trách nhiệm: `SplitPane` (experimental, U-SPLIT): several columns or rows, with a draggable divider between adjacent panes to resize them.
- Tệp: `src/widgets/split.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/split.rs`):
  - `pub use`: `Pane` L126, `SplitAxis` L126, `SplitPane` L126, `SplitSpec` L126, `splitter_key` L126
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/split.rs:191`): `split_pane` L196
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `split.rs` (theo tên; 17 test)
  - `split_input.rs` (theo tên; 37 test)
  - `split_table.rs` (theo tên; 1 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `table_columns.rs` (theo import; 25 test)

## widgets::switch

- Hiển thị: `pub mod`
- Trách nhiệm: `Switch` (experimental, U-FORMS): an on/off switch with a label.
- Tệp: `src/widgets/switch.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/switch.rs`):
  - `pub use`: `Switch` L49
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/switch.rs:51`): `switch` L54
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `switch.rs` (theo tên; 15 test)
  - `cancelled_touch.rs` (theo import; 9 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `font_weight.rs` (theo import; 7 test)

## widgets::table

- Hiển thị: `pub mod`
- Trách nhiệm: `Table` (experimental, U-TABLE): a multi-column table, with header dividers dragged to resize columns, and virtualized rows.
- Tệp: `src/widgets/table.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/table.rs`):
  - fn: `table_rows_id` L124
  - `pub use`: `SortOrder` L108, `Table` L108, `TableCell` L108, `TableColumn` L108, `TableRow` L108
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/table.rs:148`): `table` L151
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `table.rs` (theo tên; 4 test)
  - `table_columns.rs` (theo tên; 25 test)
  - `table_golden.rs` (theo tên; 5 test)
  - `table_widgets.rs` (theo tên; 13 test)
  - `context_menu.rs` (theo import; 16 test)
  - `font_weight.rs` (theo import; 7 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `virtual_rows.rs` (theo import; 8 test)

## widgets::tabs

- Hiển thị: `pub mod`
- Trách nhiệm: Tab bar ([`TabBar`], U-TABS): description, geometry, painting and pure event logic.
- Tệp:
  - `src/widgets/tabs.rs` [4 test]: (gốc module, mô tả ở trên)
  - `src/widgets/tabs/frame_tests.rs` (test-only) [2 test]: Test thuộc tính ngẫu nhiên của các vùng bấm trong `TabFrame` (Codex tabs-r4, `changes/U-TABS.md` mục "Codex tabs-r4").
  - `src/widgets/tabs/model_tests.rs` (test-only) [1 test]: Test mô hình tham chiếu ngẫu nhiên của thanh tab (Codex tabs-r3, `changes/U-TABS.md` mục "Bảng trạng thái nhấn").
- API (mục `pub` cấp tệp gốc `src/widgets/tabs.rs`):
  - struct: `TabStrip` L375
  - enum: `TabHit` L137, `TabResponse` L166
  - `pub use`: `StatusBadge` L80, `Tab` L80, `TabBar` L80
- Phương thức (`impl Type`):
  - `TabBar` (`src/widgets/tabs.rs:97`): `close_visible` L105, `strip` L113
  - `Element` (`src/widgets/tabs.rs:126`): `tab_bar` L129
  - `TabBar` (`src/widgets/tabs.rs:188`): `hit_test` L193, `click` L212, `key` L236, `wheel` L262
  - `TabStrip` (`src/widgets/tabs.rs:406`): `compute` L414, `bar` L477, `strip_rect` L482, `tab_width` L487, `scroll` L492, `max_scroll` L497, `overflow` L502, `has_scroll_buttons` L508, `count` L513, `clamp_scroll` L519, `can_scroll_prev` L528, `can_scroll_next` L533, `prev_button` L539, `next_button` L550, `tab_rect` L579, `tab_at` L597, `close_rect` L630, `visible_range` L647, `reveal` L670
- Test đơn vị trong module (`#[test]`): 7
- Test tích hợp (`tests/`):
  - `tabs.rs` (theo tên; 58 test)
  - `bench_list_frames.rs` (theo import; 2 test)
  - `click_timer_budget.rs` (theo import; 4 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `font_weight.rs` (theo import; 7 test)
  - `list.rs` (theo import; 53 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `modal_key_scope.rs` (theo import; 16 test)
  - `scroll_tabs.rs` (theo import; 4 test)

## widgets::text_area

- Hiển thị: `pub mod`
- Trách nhiệm: `TextArea`: a controlled **multi-line** text editor, built on the editing core [`TextEditState`] in multi-line mode ([`TextEditState::multiline`]) and on the same foundation as [`TextInput`](crate::widgets::text_input::TextInput).
- Tệp:
  - `src/widgets/text_area.rs`: (gốc module, mô tả ở trên)
  - `src/widgets/text_area/tests.rs` (test-only) [11 test]: (test đơn vị)
- API (mục `pub` cấp tệp gốc `src/widgets/text_area.rs`):
  - `pub use`: `AreaCaret` L111, `DEFAULT_MAX_BYTES` L109, `DEFAULT_MAX_ROWS` L109, `DEFAULT_MIN_ROWS` L109, `TextArea` L109, `Wrap` L109
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/text_area.rs:117`): `text_area` L121
- Test đơn vị trong module (`#[test]`): 11
- Test tích hợp (`tests/`):
  - `text_area.rs` (theo tên; 59 test)
  - `text_area_model.rs` (theo tên; 1 test)
  - `bench_text_area.rs` (theo import; 2 test)
  - `clipboard.rs` (theo import; 46 test)
  - `elevation.rs` (theo import; 12 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `font_weight.rs` (theo import; 7 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `virtual_rows.rs` (theo import; 8 test)

## widgets::text_input

- Hiển thị: `pub mod`
- Trách nhiệm: `TextInput` (U8b): **single-line** text input, controlled, built on the U8a editing core [`TextEditState`].
- Tệp:
  - `src/widgets/text_input.rs` [25 test]: (gốc module, mô tả ở trên)
  - `src/widgets/text_input/props.rs` (test-only) [5 test]: Kiểm tra theo thuộc tính của khung đã vẽ (Codex u8b-r6): vòng 7 của cùng khu vực (`TextFrame`, ánh xạ preedit/con trỏ, bảng `CaretStops`) đều là lỗi "trường hợp biên Unicode/preedit", nên lớp lỗi được đóng bằng **một mô hình tham chiếu** chạy trên đầu vào ngẫu nhiên thay vì thêm từng ví dụ.
- API (mục `pub` cấp tệp gốc `src/widgets/text_input.rs`):
  - `pub use`: `CaretMetrics` L165, `MeasureCaret` L166, `TextInput` L164
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/text_input.rs:176`): `text_input` L182
- `impl Trait for Type`:
  - `std::fmt::Debug for ClipboardRequest` (`src/widgets/text_input.rs:915`): `fmt`
  - `Default for CaretBlink` (`src/widgets/text_input.rs:1105`): `default`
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
  - `elevation.rs` (theo import; 12 test)
  - `focus_ring_clip.rs` (theo import; 17 test)
  - `focus_visible.rs` (theo import; 32 test)
  - `font_weight.rs` (theo import; 7 test)
  - `ime_focus.rs` (theo import; 12 test)
  - `list_text_clip.rs` (theo import; 16 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `text_area.rs` (theo import; 59 test)
  - `text_mask.rs` (theo import; 17 test)
  - `text_undo.rs` (theo import; 20 test)
  - `virtual_rows.rs` (theo import; 8 test)

## widgets::tooltip

- Hiển thị: `pub mod`
- Trách nhiệm: The tooltip of an element ([`Element::tooltip`](crate::components::Element::tooltip)): short text shown next to it, above everything else.
- Tệp: `src/widgets/tooltip.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/tooltip.rs`): (không có)
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `tooltip.rs` (theo tên; 15 test)

## widgets::virtual_list

- Hiển thị: `pub mod`
- Trách nhiệm: `VirtualList`: a list that only builds rows around the viewport, for lists from a few hundred to hundreds of thousands of rows (U-VIRTUAL-LIST). For short lists use [`crate::widgets::list`]: same rows, same keys, same mouse.
- Tệp: `src/widgets/virtual_list.rs`
- API (mục `pub` cấp tệp gốc `src/widgets/virtual_list.rs`):
  - enum: `VirtualListError` L186
  - `pub use`: `RowHeight` L171, `VirtualList` L171, `VirtualRow` L171
- Phương thức (`impl Type`):
  - `Element` (`src/widgets/virtual_list.rs:173`): `virtual_list` L178
- `impl Trait for Type`:
  - `fmt::Display for VirtualListError` (`src/widgets/virtual_list.rs:200`): `fmt`
  - `std::error::Error for VirtualListError` (`src/widgets/virtual_list.rs:214`): (không có `fn`)
  - `RowSource<Msg> for VirtualRows` (`src/widgets/virtual_list.rs:840`): `len`, `key`, `facts`, `position`, `first_selected`
- Test đơn vị trong module (`#[test]`): 0
- Test tích hợp (`tests/`):
  - `virtual_list.rs` (theo tên; 55 test)
  - `virtual_list_model.rs` (theo tên; 2 test)
  - `bench_virtual_list.rs` (theo import; 2 test)
  - `context_menu.rs` (theo import; 16 test)
  - `follow_end.rs` (theo import; 25 test)
  - `font_weight.rs` (theo import; 7 test)
  - `paint.rs` (theo import; 50 test)
  - `scroll_row.rs` (theo import; 17 test)
  - `split_input.rs` (theo import; 37 test)
  - `table.rs` (theo import; 4 test)
  - `table_columns.rs` (theo import; 25 test)
  - `table_golden.rs` (theo import; 5 test)
  - `table_widgets.rs` (theo import; 13 test)
  - `variable_list.rs` (theo import; 38 test)
  - `virtual_rows.rs` (theo import; 8 test)

## Ví dụ (`examples/`)

- `canvas_grid.rs`: Ví dụ `Canvas`: lưới chữ đơn cách 80×24 giả (chỗ cắm của `term_view`), con trỏ nhấp nháy, phím in ra log. Dùng: `app`, `components`, `layouts`, `runtime`, `themes`, `widgets`, `widgets::canvas`
- `chat.rs`: Ví dụ cho U-RICH-TEXT: một cuộc trò chuyện mà chữ trong câu trả lời chọn và chép được. Dùng: `app`, `components`, `id`, `layouts`, `runtime`, `widgets`, `widgets::menu`, `widgets::popup`, `widgets::rich_text`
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
