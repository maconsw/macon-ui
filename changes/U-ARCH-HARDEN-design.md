# U-ARCH-HARDEN: thiết kế gỡ vòng phụ thuộc giữa các module của macon-ui (bước 1: phân tích + thiết kế)

Trạng thái: **thiết kế, chưa có mã**. Quyết định của chủ dự án (2026-12-15, P1): 0 vòng giữa các module, 0 ngoại lệ kiến
trúc, không dùng `CYCLE_ALLOW`, hướng phụ thuộc một chiều; tách kiểu dữ liệu và interface dùng chung khỏi logic khi cần;
đồng bộ boundary checker với engine; CI đỏ khi có vòng hoặc CODEMAP lệch; giữ nguyên hành vi, API công khai, golden và
hiệu năng; không thêm crate, không viết lại UI. Thứ tự: U-R2 → **U-ARCH-HARDEN** → U-R3 → VirtualList.

Quy ước: `tệp:dòng` là đường dẫn dưới `crates/macon-ui/src/` ở **HEAD = `572eab4`** (nhánh này = `origin/feat/u-r2-classify-in-rebuild`,
PR #38 còn mở) trừ khi ghi khác; mọi dòng đã được đọc hoặc lấy từ bộ quét (Phụ lục A). **[MỞ]** = câu hỏi cho PM/chủ dự
án. "chưa kiểm" = chưa biên dịch/chạy.

## 0. Tóm tắt

- Có **một** thành phần liên thông mạnh (SCC). Ở `origin/main` nó gồm đúng 10 module mà quyết định nêu (app, components,
  dispatch, icons, layouts, paint, runtime, styles, themes, widgets): 41 cạnh, 312 chỗ nhắc. U-R2 kéo thêm `invalidation`
  vào SCC (`runtime -> invalidation`, `app -> invalidation`): 11 module, 46 cạnh, 329 chỗ ở HEAD; 47 cạnh, 338 chỗ ở bản
  U-R2 đã gộp `main` (`9cec4cc`). Các module còn lại (id, callback, capture, keyboard, retained, shortcuts, text_edit,
  testing, hai module test-only) không có vòng.
- Trong 47 cạnh, **33 cạnh đúng hướng** của tầng đích (giữ nguyên) và **14 cạnh phải phá** (83 chỗ ở `9cec4cc`).
- Hướng tách: (1) kiểu mô tả widget (`Canvas`, `TextInput`, `TextArea`, `TabBar`, `ListEntry`, `Placement`...) xuống
  `components` (chúng là payload của `ElementKind`); (2) kiểu state mà runtime giữ (`WidgetState`, `AreaCaret`,
  `PendingScroll`/`ScrollIntent`, khối `CanvasLife`) xuống module mới `widget_state`; (3) trait cổng ra môi trường
  (`UiHost`, `TextMeasure`, `CaretMetrics`) xuống lá mới `host`; (4) kiểu thuộc tính layout và `intersect` xuống lá mới
  `layout_types`; (5) primitive vẽ (`Painter`, `NodeCtx`, `PaintError`, hàm tiện ích) sang module mới `painter` dưới
  `widgets`; (6) định nghĩa `UiCx` vào `runtime` (phương thức ở lại `app`); (7) `FocusIndex` vào `keyboard`, `TextRole`
  vào `themes`, `line_height` vào `layouts`; (8) **một** chỗ đảo phụ thuộc thật: `canvas::paint` nhận `PaintEnv` thay
  cho `PaintInput`.
- 4 module cấp cao mới, đều **riêng tư** (`mod x;`), cùng 3 module con riêng tư mới trong module có sẵn
  (`components::kinds`, `themes::roles`, `runtime::cx`); mọi đường dẫn công khai cũ giữ bằng
  `pub use` từ module riêng tư nên danh sách mục công khai không đổi (cách kiểm ở §4.5).
- Mô phỏng kế hoạch trên đồ thị thật (Phụ lục B): sau khi chuyển, đồ thị **không còn vòng**, 14 tầng.
- Công cụ: `tools/check_boundaries.py` của macon-ui **không có** kiểm tra đồ thị module nào; port kiểm tra vòng của
  engine (cùng bộ quét, cùng thuật toán, cùng câu báo lỗi), **không** có `CYCLE_ALLOW`, thêm bảng tầng tường minh.
  CI hiện đã chạy checker, self-test và `generate_codemap.py --check`: **không cần đổi workflow**.

## 1. Nguồn và cách tái lập

| Bản | Commit | Ghi chú |
|---|---|---|
| HEAD | `572eab4` | nhánh này; = `origin/feat/u-r2-classify-in-rebuild` (PR #38, OPEN lúc viết) |
| main | `origin/main` = `ead03aa` | đã có PR #44 (`58dff86`); mã `src/` giống `67f38c7` |
| gộp thử | `git merge-tree --write-tree origin/main HEAD` = cây `7fce633` | xung đột **chỉ** `app.rs` (dòng 1616–1665 của cây gộp) |
| U-R2 gộp main | `9cec4cc` | commit **cục bộ, chưa đẩy** trong wt `ui-ur2` (gộp `main` ở `b764550` + hai commit u-r2-opt1); wt đó còn sửa dở `runtime.rs` |

Nhánh này tách từ `987e995` (trước PR #40), nên **không có** `tools/generate_codemap.py`, `tools/rust_scan.py`,
`docs/CODEMAP.*`. Đã dùng bản của `origin/main` (git archive ra thư mục nháp ngoài repo, đã xoá):

```
python tools/generate_codemap.py --root <bản main> --check          # khớp (CODEMAP của main đúng mã)
python tools/generate_codemap.py --root <worktree này> --out <nháp>  # CODEMAP của HEAD (không commit)
```

Bộ quét là `rust_scan.module_edges` chế độ thường (như CODEMAP, không tính mã test). Script nhỏ ở Phụ lục A ghi thêm,
cho mỗi cạnh, **mục** được nhắc (đường dẫn tuyệt đối đã phân giải) kèm tệp:dòng. Số cạnh khớp CODEMAP ở cả bốn bản (71 /
72 / 73 / 73). Chế độ bảo thủ của engine (`conservative=True`) cho thêm đúng 12 cạnh `x -> engine` (`crate::engine` là
re-export `macon_engine` ở `lib.rs:30`, không phải module), không thêm cạnh nào giữa các module của crate.

Mục của `9cec4cc` trùng hoàn toàn với cây gộp thử `7fce633` (so bằng script); chỉ số dòng khác ở `app.rs`, `widgets/list.rs`,
`runtime.rs`, `dispatch.rs`. Vì u-r2-opt1 còn sửa `runtime.rs`, **số dòng sẽ trôi**: bước 0 của phần cài đặt chạy lại
Phụ lục A trên `main` sau khi U-R2 vào (§8.3).

## 2. Đồ thị thực

### 2.1 Phụ thuộc giữa module cấp cao (HEAD, `depends_on` của CODEMAP)

| Module | Phụ thuộc |
|---|---|
| `app` | components, dispatch, id, invalidation, keyboard, layouts, paint, runtime, shortcuts, themes, widgets |
| `callback`, `id`, `shortcuts`, `text_edit` | (không) |
| `capture`, `keyboard`, `retained` | id |
| `components` | id, layouts, themes, widgets |
| `dispatch` | app, components, id, keyboard, layouts, runtime, shortcuts, text_edit, themes, widgets (+ paint ở main/`9cec4cc`) |
| `icons` | layouts, themes |
| `invalidation` | components, layouts, runtime, widgets |
| `layouts` | components, id, runtime, themes, widgets |
| `paint` | components, id, layouts, runtime, themes, widgets |
| `runtime` | app, capture, components, id, invalidation, retained, text_edit, themes, widgets |
| `styles` | layouts |
| `testing` | app, id, layouts, runtime, shortcuts, widgets |
| `themes` | components, styles |
| `widgets` | callback, components, icons, id, layouts, paint, runtime, text_edit, themes |
| `invalidation_model`, `retained_model` | (test-only, `#[cfg(test)]` ở `lib.rs:13–14`, `lib.rs:19–20`; không tính) |

### 2.2 SCC và số đếm

| Bản | SCC | Cạnh trong SCC | Chỗ nhắc | Cạnh phải phá (chỗ) |
|---|---|---|---|---|
| main | {app, components, dispatch, icons, layouts, paint, runtime, styles, themes, widgets} | 41 | 312 | 11 (71) |
| HEAD | như trên + `invalidation` | 46 | 329 | 13 (81) |
| `9cec4cc` | như HEAD | 47 | 338 | 14 (83) |

### 2.3 Từng cạnh trong SCC

"Đích" là hướng của cạnh trong tầng đích §4: **giữ** = cạnh đi xuống, không cần đổi; **PHÁ** = cạnh đi lên, phải gỡ
(phân loại ở §3). Bảng sinh bằng Phụ lục A.

| # | Cạnh | Chỗ HEAD / 9cec4cc | Đích | Mục được dùng (tệp:dòng ở HEAD; `*` = đường dẫn trong biểu thức, còn lại là câu `use`) |
|---|---|---|---|---|
| 1 | `app->components` | 1 / 1 | giữ | `Element` app.rs:26 |
| 2 | `app->dispatch` | 50 / 50 | giữ | cả module `dispatch` app.rs:28; `CanvasInput`, `Env`, `FocusIndex`, `InputIndex`, `InputState`, `PendingSizes`, `Routed`, `UiTimers` app.rs:28; hàm: `apply_focus` app.rs:348*; `apply_focus_visible` app.rs:289*, 321*; `area_frames` app.rs:1583*; `commit_hover` app.rs:1444*; `deliver_input` app.rs:1106*; `event_started` app.rs:1145*; `focused_text_input` app.rs:1024*, 1616*; `frame_committed` app.rs:1477*; `host_replaced` app.rs:887*; `ime_to_focused` app.rs:1288*; `key_handled_by_app` app.rs:1240*; `key_pressed` app.rs:1261*; `key_released` app.rs:1276*; `key_target_in_scope` app.rs:650*; `next_transition` app.rs:1063*; `pointer_button` app.rs:1217*; `pointer_left` app.rs:1209*; `pointer_moved` app.rs:1201*; `report_ime_area` app.rs:355*, 1625*; `scroll` app.rs:1205*; `settle_active` app.rs:623*; `settle_capture` app.rs:633*, 644*; `settle_focus` app.rs:632*, 643*; `settle_overlays` app.rs:630*; `settle_tabs` app.rs:627*; `sync_pointer` app.rs:651*; `sync_pointer_position` app.rs:1146*; `sync_text_values` app.rs:1734*; `take_canvas_input` app.rs:1401*; `text_area_of` app.rs:1123*; `text_frames` app.rs:1582*; `text_input` app.rs:1282*; `text_input_event` app.rs:1101*; `text_input_of` app.rs:1114*; `transitions_pending` app.rs:1077*; `window_focus_lost` app.rs:1186* |
| 3 | `app->invalidation` | 5 / 5 | giữ | `EnvChange`, `FRESH`, `Invalidation`, `InvalidationCounts`, `classify_env` app.rs:38 |
| 4 | `app->layouts` | 7 / 7 | giữ | `CheckedLayoutInput`, `LayoutError`, `LayoutInput`, `LayoutTree`, `TextMeasure`, `check_layout_input` app.rs:41; `layout_resolved` app.rs:42 |
| 5 | `app->paint` | 3 / 3 | giữ | `PaintError`, `PaintInput`, `paint_frames` app.rs:44 |
| 6 | `app->runtime` | 6 / 6 | giữ | `EventFlow`, `KeyPress`, `ReconcileError`, `ResolvedTree`, `Ui`, `UiRuntime` app.rs:45 |
| 7 | `app->themes` | 1 / 1 | giữ | `Theme` app.rs:47 |
| 8 | `app->widgets` | 16 / 20 | giữ | `canvas::{ClickStep, NoTimers}` app.rs:48; `scroll`, `scroll::ScrollIntent` app.rs:49; `tabs::TabFrames` app.rs:50; `text_area`, `text_area::{AreaFrame, AreaFrames}` app.rs:51; `text_input`, `text_input::{CachedMeasureCaret, CaretBlink, CaretMetrics, FrameInput, SegmentWidths, TextEvent}` app.rs:53; `text_input::TextFrames` app.rs:54; chỉ ở `9cec4cc`: `list`, `list::RowTexts` app.rs:49, `text_input::CaretStops` app.rs:54, `text_input::single_line` app.rs:55 |
| 9 | `components->layouts` | 5 / 5 | **PHÁ** | `Align`, `Insets`, `Justify`, `LayoutProps`, `Length` components.rs:14 |
| 10 | `components->themes` | 1 / 1 | giữ | `ColorRole` components.rs:15 |
| 11 | `components->widgets` | 8 / 8 | **PHÁ** | `canvas::Canvas` components.rs:16; `list::ListEntry` components.rs:17; `modal::Placement` components.rs:18; `tabs::TabBar` components.rs:19; `text_area::TextArea` components.rs:20; `text_input::TextInput` components.rs:21; `list::LIST_TAG` components.rs:189*; `list::ENTRY_TAG` components.rs:190* |
| 12 | `dispatch->app` | 1 / 1 | **PHÁ** | `UiHost` dispatch.rs:308 |
| 13 | `dispatch->components` | 4 / 4 | giữ | `Element`, `ElementKind`, `KeyCapture`, `TextRole` dispatch.rs:309 |
| 14 | `dispatch->layouts` | 3 / 3 | giữ | `LayoutTree`, `ScrollInfo`, `intersect` dispatch.rs:319 |
| 15 | `dispatch->paint` | 0 / 1 | **PHÁ** | chỉ ở main/`9cec4cc`: `visible` dispatch.rs:665* (của `9cec4cc`) |
| 16 | `dispatch->runtime` | 3 / 3 | giữ | `OverlayEntry`, `UiRuntime`, `resolve_elements` dispatch.rs:320 |
| 17 | `dispatch->themes` | 1 / 1 | giữ | `Theme` dispatch.rs:323 |
| 18 | `dispatch->widgets` | 31 / 31 | giữ | `canvas::{Canvas, CanvasEvent, ClickStep, ClickTimers, CountOn, EventCtx, Life, ime_area_absolute}` dispatch.rs:325; `canvas::translate` dispatch.rs:326; `list`, `list::{Candidate, EntryFacts, ListKey}` dispatch.rs:328; `scroll::ScrollIntent` dispatch.rs:329; `tabs::{TabBar, TabFrame, TabFrames, TabHit, TabResponse, TabTarget}` dispatch.rs:330; `text_area`, `text_area::{AreaFrames, AreaSpec, TextArea}` dispatch.rs:331; `text_input::{CaretMetrics, FrameInput, FrameSpec, TextEvent, TextFrames, TextInput, frame_of}` dispatch.rs:333 |
| 19 | `icons->layouts` | 2 / 2 | **PHÁ** | `MAX_DIMENSION` (hằng), `TextMeasure` (trait) icons.rs:29 |
| 20 | `icons->themes` | 1 / 1 | giữ | `Theme` icons.rs:30 |
| 21 | `invalidation->components` | 4 / 4 | giữ | `Element`, `ElementKind`, `InteractionProps`, `StyleProps` invalidation.rs:195 |
| 22 | `invalidation->layouts` | 1 / 1 | **PHÁ** | `LayoutProps` invalidation.rs:196 |
| 23 | `invalidation->runtime` | 1 / 1 | **PHÁ** | `WidgetState` invalidation.rs:197 |
| 24 | `invalidation->widgets` | 10 / 10 | **PHÁ** | `canvas::Canvas` invalidation.rs:198; `list::{ListEntry, ListHeader, ListItem}` invalidation.rs:199; `modal::Placement` invalidation.rs:200; `tabs::{Tab, TabBar}` invalidation.rs:201; `text_area::TextArea` invalidation.rs:202; `text_input::TextInput` invalidation.rs:203; `text_area::Wrap` invalidation.rs:572* |
| 25 | `layouts->components` | 2 / 2 | giữ | `Element`, `ElementKind` layouts.rs:10 |
| 26 | `layouts->runtime` | 3 / 3 | giữ | `ReconcileError`, `ResolvedTree`, `UiRuntime` layouts.rs:14 |
| 27 | `layouts->themes` | 1 / 1 | giữ | `Theme` layouts.rs:15 |
| 28 | `layouts->widgets` | 1 / 1 | **PHÁ** | `text_input::line_height` (hàm) layouts.rs:1111* |
| 29 | `paint->components` | 5 / 5 | giữ | `BorderRole`, `Element`, `ElementKind`, `StyleProps`, `SurfaceRole` paint.rs:36 |
| 30 | `paint->layouts` | 5 / 5 | giữ | `Insets`, `LayoutNode`, `LayoutTree`, `effective_padding`, `snap_to_pixel` paint.rs:42 |
| 31 | `paint->runtime` | 1 / 1 | giữ | `UiRuntime` paint.rs:43 |
| 32 | `paint->themes` | 2 / 2 | giữ | `ColorRole`, `Theme` paint.rs:44 |
| 33 | `paint->widgets` | 14 / 14 | giữ | `tabs::{TabFrame, TabFrames}` paint.rs:45; `text_area`, `text_area::AreaFrames` paint.rs:46; `text_input`, `text_input::TextFrames` paint.rs:47; module `button, canvas, label, list, modal, panel, scroll, tabs` paint.rs:48 |
| 34 | `runtime->app` | 1 / 1 | **PHÁ** | `UiCx` runtime.rs:25 (dùng trong chữ ký trait `Ui`, runtime.rs:288, 304, 320) |
| 35 | `runtime->components` | 1 / 1 | giữ | `Element` runtime.rs:26 |
| 36 | `runtime->invalidation` | 5 / 5 | giữ | `FRESH`, `Invalidation`, `InvalidationCounts`, `classify`, `classify_state` runtime.rs:30 |
| 37 | `runtime->themes` | 1 / 1 | giữ | `Theme` runtime.rs:32 |
| 38 | `runtime->widgets` | 9 / 9 | **PHÁ** | `scroll::{PendingScroll, ScrollIntent}` runtime.rs:33; `text_area::AreaCaret` runtime.rs:227*, 1159*; `canvas::CanvasLife` runtime.rs:432*, 964*, 969*; `canvas::Life` runtime.rs:950*, 952* |
| 39 | `styles->layouts` | 1 / 1 | **PHÁ** | `intersect` (hàm) styles.rs:14 (dùng ở styles.rs:247) |
| 40 | `themes->components` | 1 / 1 | **PHÁ** | `TextRole` themes.rs:28 |
| 41 | `themes->styles` | 4 / 4 | giữ | `WCAG_AA_NON_TEXT`, `WCAG_AA_NORMAL_TEXT`, `contrast_ratio`, `hex` themes.rs:31 |
| 42 | `widgets->components` | 27 / 27 | giữ | `BorderRole` button.rs:19, modal.rs:77, text_area.rs:70, text_input.rs:78; `Element`, `ElementKind` canvas.rs:105, list.rs:82, modal.rs:77, tabs.rs:60, text_area.rs:70, text_input.rs:78; `KeyCapture` canvas.rs:105, text_area.rs:70, text_input.rs:78; `SurfaceRole` button.rs:19, modal.rs:77, panel.rs:9, text_area.rs:70, text_input.rs:78; `TextRole` list.rs:82, tabs.rs:60; `Tone` button.rs:19 (tất cả dưới `widgets/`) |
| 43 | `widgets->icons` | 2 / 2 | giữ | `Icon` widgets/list.rs:87, widgets/tabs.rs:65 |
| 44 | `widgets->layouts` | 27 / 30 | giữ | `Align`, `Insets`, `Justify` modal.rs:80; `FixedAdvanceMeasure` tabs.rs:68; `LINE_HEIGHT_FACTOR` text_input.rs:87; `LayoutNode` list.rs:89, modal.rs:80, scroll.rs:63, text_area.rs:76, text_input.rs:87; `LayoutTree` list.rs:89, scroll.rs:63; `Length` list.rs:89, modal.rs:80, tabs.rs:68, text_area.rs:76, text_input.rs:87; `TextMeasure` tabs.rs:68, text_input.rs:87; `intersect` list.rs:89, tabs.rs:68, text_area.rs:76, text_input.rs:87; `snap_to_pixel` list.rs:646*, tabs.rs:68, text_area.rs:76, text_input.rs:87 (tất cả dưới `widgets/`; `9cec4cc` thêm list.rs:101) |
| 45 | `widgets->paint` | 40 / 41 | **PHÁ** | `NodeCtx` button.rs:22, canvas.rs:112, label.rs:4, list.rs:90, modal.rs:81, panel.rs:12, tabs.rs:69, text_area.rs:77, text_input.rs:89; `Painter` như `NodeCtx` + scroll.rs:64; `PaintError`, `PaintInput` canvas.rs:112; `corner_radius` button.rs:22, modal.rs:81, panel.rs:12, text_area.rs:77, text_input.rs:89; `focus_ring_box` scroll.rs:64; `has_area` button.rs:22, label.rs:4, list.rs:90, modal.rs:81, tabs.rs:69, text_area.rs:77, text_input.rs:89; `non_negative` button.rs:22; `scale_alpha` button.rs:22, list.rs:90, tabs.rs:69, text_area.rs:77, text_input.rs:89; chỉ ở `9cec4cc`: `visible` list.rs:103 (tất cả dưới `widgets/`) |
| 46 | `widgets->runtime` | 5 / 5 | giữ | `UiRuntime` widgets/canvas.rs:113, scroll.rs:65, text_area.rs:78, text_input.rs:90; `WidgetState` widgets/tabs.rs:70 |
| 47 | `widgets->themes` | 6 / 6 | giữ | `ColorRole` widgets/tabs.rs:71; `Theme` widgets/canvas.rs:114, list.rs:91, scroll.rs:66, tabs.rs:71, text_input.rs:94 |

Không có cạnh nào qua macro (`$crate::` viết sẵn): bộ quét không thấy chỗ nào trong SCC.

### 2.4 Khác biệt U-R2 (HEAD) và `origin/main`

`git diff 987e995 HEAD -- crates/macon-ui/src` (U-R2) đụng `app.rs` (+256), `invalidation.rs` (+101), `invalidation_model.rs`
(mới, 3066 dòng, test-only), `lib.rs` (+2), `paint.rs` (+145), `runtime.rs` (+335), `widgets/text_area.rs` (+12),
`widgets/text_input.rs` (+9). `main` từ `987e995` đụng `app.rs`, `dispatch.rs`, `paint.rs`, `testing/harness.rs`,
`widgets/list.rs` (+4224, U-LIST-MEASURE), `widgets/text_input.rs`. Hệ quả cho đồ thị:

- **Chỉ U-R2**: `app -> invalidation` (app.rs:38) và `runtime -> invalidation` (runtime.rs:30). Ở main `invalidation`
  đã có cạnh đi vào SCC (components/layouts/runtime/widgets) nhưng không ai trong SCC dùng nó, nên nó **đứng ngoài** SCC;
  U-R2 khép vòng (`runtime -> invalidation -> runtime::WidgetState`).
- **Chỉ main**: `dispatch -> paint::visible` và `widgets::list -> paint::visible` (hàm `visible` thành `pub(crate)` ở PR #37;
  ở HEAD nó là `fn visible` riêng tư, paint.rs:416), cùng `app -> widgets::{list::RowTexts, text_input::CaretStops,
  text_input::single_line}`.
- Gộp hai bên (`7fce633`/`9cec4cc`) là hợp: 73 cạnh, SCC 11 module.

### 2.5 Phụ thuộc ẩn qua lời gọi phương thức (bộ quét không thấy)

Bộ quét chỉ thấy **đường dẫn**. Một phương thức khai báo trong `impl` ở module trên mà module dưới gọi qua `.f()` là
phụ thuộc ngược mà không công cụ nào bắt. Đã tìm bằng tên (mã đã che comment/chuỗi/`cfg(test)`, đối chiếu tên phương thức
của các khối `impl` trong `widgets/`, `dispatch.rs`, `paint.rs`, `app.rs`; heuristic theo tên, có thể sót lời gọi qua
trait/closure):

| Gọi ở | Phương thức | Khai báo |
|---|---|---|
| components.rs:600; invalidation.rs:496 | `Canvas::is_focusable` | widgets/canvas.rs:326 |
| invalidation.rs:525 | `TextInput::display_value` | widgets/text_input.rs:177 |
| invalidation.rs:544, 545 | `TextArea::display_value`, `TextArea::rows_for` | widgets/text_area.rs:202, 207 |
| layouts.rs:696 | `TextArea::layout_rows` | widgets/text_area.rs:216 |
| runtime.rs:610 | `CanvasLife::retire` | widgets/canvas.rs (khối 587–895) |
| runtime.rs:1055, 1064 | `ScrollIntent::arbitrate`, `PendingScroll::take_for_frame` | widgets/scroll.rs:123, 84 |

Quy tắc thiết kế: **phương thức mà module thấp hơn gọi đi cùng kiểu của nó** (§4.4). Các hit khác của phép tìm là trùng
tên (`Vec::push`, `f32::floor`, `TextMeasure::measure`, ...), đã loại sau khi đọc dòng.

## 3. Phân loại 14 cạnh phải phá

Loại: (a) kiểu/hằng đặt nhầm chỗ → chuyển xuống; (b) trait/interface → đặt ở lá, cài ở trên; (c) hàm tiện ích → chuyển;
(d) phụ thuộc ngược thật → đảo hoặc chuyển trách nhiệm. Chi phí: số dòng chuyển (ước lượng theo khối đã đọc). Rủi ro:
khả năng đổi hành vi/API hay xung đột.

| # (§2.3) | Cạnh | Mục | Loại | Xử lý | Chi phí | Rủi ro |
|---|---|---|---|---|---|---|
| 39 | styles→layouts | `intersect` (layouts.rs:551) | c | sang `layout_types` | ~25 dòng | thấp |
| 9, 22 | components→layouts, invalidation→layouts | `Length`, `Insets`, `Align`, `Justify`, `LayoutProps` (layouts.rs:127–263; mục "Kiểu layout dùng chung" sẵn có ở layouts.rs:128) | a | sang `layout_types`; `layouts` `pub use` | ~140 dòng; `Insets::horizontal/vertical` (riêng tư, khối impl ở layouts.rs:157) thành `pub(crate)` | thấp |
| 19 | icons→layouts | `MAX_DIMENSION` (layouts.rs:503–507), `TextMeasure` (layouts.rs:20–26) | a, b | hằng sang `layout_types`; trait sang `host` | ~15 dòng | thấp |
| 12 | dispatch→app | `UiHost` (app.rs:57–109) | b | trait cùng `impl UiHost for Context` (app.rs:111–148) và 3 `impl TextMeasure` (app.rs:150–168) sang lá `host`; `CaretMetrics` (widgets/text_input.rs:248–261, kiểu trả về của `UiHost::caret_metrics`, app.rs:106) đi cùng | ~130 dòng | thấp (trait là seam công khai: đường dẫn giữ bằng `pub use`) |
| 40 | themes→components | `TextRole` (components.rs:23–38) | a | sang `themes/roles.rs` (module con riêng tư); `components` `pub use` | ~16 dòng | thấp |
| 28 | layouts→widgets | `line_height` (widgets/text_input.rs:630–634) | c | sang `layouts` cạnh `LINE_HEIGHT_FACTOR` (layouts.rs:18) | 5 dòng | thấp |
| 15, 45 | dispatch→paint, widgets→paint | `Painter`, `NodeCtx`, `PaintError`, `focus_ring_box`, `has_area`, `non_negative`, `corner_radius`, `scale_alpha`, `visible` | a, c | sang module mới `painter` (dưới `widgets`): `PaintError` + `Display`/`Error` (paint.rs:127–152), `PaintPart`/`TracedCommand` (paint.rs:194–209, cần cho trường `cfg(test)` của `Painter`), hàm tiện ích + `focus_ring_width`, `overlaps` (paint.rs:496–562), `NodeCtx` (paint.rs:563–573), `Painter` + impl (paint.rs:574–754), `visible` (paint.rs:415–418) | ~330 dòng | trung bình (khối lớn; `paint.rs` là tệp nóng của U-R3) |
| 45 | widgets→paint | `PaintInput` (canvas.rs:911) | **d** | `canvas::paint` (canvas.rs:907) chỉ đọc `scale_factor`, `theme`, `text_generation`, `focused`, `window_focused` của `PaintInput` (canvas.rs:918–927); `PaintInput` có trường kiểu của widgets (`text_frames`, `area_frames`, paint.rs:71, 73) nên không xuống được. Đảo bằng **tham số**: `PaintEnv` (Copy, 5 trường) trong `painter`, `paint` dựng một lần mỗi lượt vẽ, truyền ở paint.rs:323 | ~30 dòng | thấp; chi phí chạy O(1)/khung |
| 34 | runtime→app | `UiCx` (app.rs:179–190) | **d** | trait `Ui` (runtime.rs:272) nhận `&mut UiCx` trong chữ ký công khai; đường `runtime::Ui` và `app::UiCx` phải giữ. Chuyển **định nghĩa** struct (app.rs:174–199, kèm `Debug`) vào `runtime/cx.rs`; **phương thức** (`impl UiCx<'_>` từ app.rs:201) ở lại `app` (Rust cho phép `impl` cố hữu ở module khác cùng crate). Trường thành `pub(crate)`. Điều kiện: `UiHost` đã ở `host`, `FocusIndex` (dispatch.rs:519–558; trường `focus: &FocusIndex` app.rs:186) đã ở `keyboard` | ~30 dòng + ~40 dòng `FocusIndex` | trung bình: runtime không gọi phương thức nào của `UiCx` (mặc định của `Ui` chỉ `let _ = cx`, runtime.rs:289, 305, 321), nên không thành phụ thuộc ẩn |
| 11, 24 | components→widgets, invalidation→widgets | kiểu mô tả của 6 widget (ở HEAD): `Canvas`, `CanvasEvent`, `CanvasPaint`, `PaintFn` + `impl Canvas` (canvas.rs:119–341; builder `Element::canvas` từ 342 ở lại); `TextInput` + impl (text_input.rs:100–232; `Element::text_input` từ 233 ở lại); `TextArea`, `Wrap`, `DEFAULT_*` + impl (text_area.rs:93–245); `StatusBadge`, `Tab`, `TabBar` + impl mô tả, `DEFAULT_MIN/MAX_WIDTH` (tabs.rs:74–77, 93–266; `TabHit`/`TabTarget`/`TabResponse` từ 268 ở lại); `LIST_TAG`, `ENTRY_TAG` (list.rs:100–103), `ListItem` + impl (list.rs:105–~181), `ListHeader`, `ListEntry` + impl (list.rs:258–295; `ListSection`/`ListView` ở 182–256 ở lại); `Placement` (modal.rs:83–96) | a | sang `components/kinds/<widget>.rs`, mỗi widget `pub use` lại. Đi kèm: khối `impl` mô tả (builder, getter, phương thức thuần mà module dưới gọi, §2.5). Phương thức hành vi ở lại `widgets` trong khối `impl` riêng: `TabBar::close_visible`, `TabBar::strip` (tabs.rs:246, 254, `pub`, dùng `TabStrip`) và `impl<Msg: Clone> TabBar<Msg>` (tabs.rs:328); vị trí khối `impl` không đổi API | ~800 dòng (6 commit) | trung bình: khối lớn, VirtualList sẽ thêm biến thể `ElementKind` (§8) |
| 23 | invalidation→runtime | `WidgetState` (runtime.rs:193–228) | a | sang module mới `widget_state`; `runtime` `pub use`. Không chuyển `classify_state` (invalidation.rs:906): module `invalidation` là "hợp đồng và hàm thuần" (invalidation.rs:3–4), mọi luật phân loại ở một chỗ | ~40 dòng | thấp |
| 38 | runtime→widgets | `AreaCaret` + `RevealKey` (text_area.rs:255–327); `PendingScroll`, `ScrollIntent` + impl (scroll.rs:69–154); khối đời canvas `CacheKey`…`same_bits` gồm `Life`, `Slot`, `Seen`, `ClickChain`, `CountOn`, `ClickStep`, `ClickTimers`, `RetiredTimers`, `NoTimers`, `CanvasLife` (canvas.rs:362–899) | a (+ hàm thuần `arbitrate`, `take_for_frame`, `retire` đi cùng) | sang `widget_state` (`widget_state.rs`, `widget_state/scroll.rs`, `widget_state/canvas.rs`). `canvas::paint` (canvas.rs:907–957, ở lại `widgets`) dùng `CacheKey`, `hit`, `put` → `pub(crate)`; mã của `text_area` dùng trường của `AreaCaret`, `AreaCaret::goal`/`upstream` (riêng tư, text_area.rs:302, 307) và `RevealKey::of` (text_area.rs:269) → `pub(crate)` | ~620 dòng | trung bình: khối canvas lớn; `CanvasLife.farewells` chứa `CanvasEvent` (canvas.rs:570) nên làm **sau** khi `CanvasEvent` đã xuống `components` |

33 cạnh còn lại (bảng §2.3, cột "giữ") đi xuống trong tầng đích: không đổi.

Phương án đã cân nhắc và **không** chọn:
- Tách `runtime` thành mặt tiền + module state (dời `Ui` lên `app`): đổi đường nhập ở ~15 chỗ, đổi tên tệp 1739 dòng đang
  là điểm nóng của u-r2-opt1/U-R3; lợi ích chỉ là không có "struct ở runtime, phương thức ở app".
- Chuyển `classify_state` sang `runtime`: nhỏ hơn nhưng chia luật phân loại ra hai module, trái tài liệu `invalidation`.
- Gộp `dispatch` thành module con của `app`: gỡ được cạnh 12 nhưng giấu hướng phụ thuộc thay vì sửa nó (`UiHost` vẫn là
  seam nằm sai tầng).
- Chuyển `Element`/`ElementKind` lên trên `widgets`: `widgets` dùng `Element`, `ElementKind`, `KeyCapture` ở 27 chỗ (cạnh 42),
  ngược với 8 chỗ của cạnh 11.

## 4. Tầng đích

### 4.1 Module mới

Tất cả khai báo **riêng tư** ở `lib.rs` (`mod x;`), nên không thêm đường dẫn công khai.

| Module | Tệp | Nội dung | Phụ thuộc dự kiến |
|---|---|---|---|
| `host` (mới, lá) | `host.rs` | `UiHost` (+ `impl for Context`), `TextMeasure` (+ `impl for Context`, `dyn UiHost`, `TextSystem`), `CaretMetrics`: cổng ra môi trường (đo chữ, hẹn giờ, vẽ, IME) | chỉ `engine` |
| `layout_types` (mới, lá) | `layout_types.rs` | `Length`, `Insets`, `Align`, `Justify`, `LayoutProps`, `MAX_DIMENSION`, `intersect` | chỉ `engine` |
| `widget_state` (mới) | `widget_state.rs`, `widget_state/scroll.rs`, `widget_state/canvas.rs` | kiểu state mà `UiRuntime` giữ: `WidgetState`, `AreaCaret`, `RevealKey`; `PendingScroll`, `ScrollIntent`; khối đời canvas (`Life`, `CanvasLife`, chuỗi nhấp, `ClickTimers`...) | id, text_edit, components (`CanvasEvent`), themes (`Theme` trong `CacheKey`) |
| `painter` (mới) | `painter.rs` | `Painter`, `NodeCtx`, `PaintError`, `PaintPart`, `TracedCommand` (test), `PaintEnv` (mới), `focus_ring_box`, `has_area`, `non_negative`, `corner_radius`, `scale_alpha`, `visible`, `overlaps`, `focus_ring_width` | components, layouts, layout_types, themes, id |
| `components::kinds` (con, `pub(crate) mod`) | `components/kinds.rs` + `components/kinds/{canvas,list,modal,tabs,text_area,text_input}.rs` | kiểu mô tả của widget (payload của `ElementKind`) | callback, icons, id, layout_types, text_edit, themes |
| `themes::roles` (con, `pub(crate) mod`) | `themes/roles.rs` | `TextRole` | (không) |
| `runtime::cx` (con, `pub(crate) mod`) | `runtime/cx.rs` | định nghĩa `UiCx` + `Debug` | host, keyboard, id, runtime |

**[MỞ-1]** Tên `host`, `layout_types`, `widget_state`, `painter`, `kinds`, `roles`, `cx`: đề xuất; PM/chủ dự án đổi tên
trước khi cài thì chỉ đổi bảng này và §4.2.

### 4.2 Bảng tầng và quy tắc

Module ở tầng k chỉ được phụ thuộc module ở tầng **thấp hơn hẳn** (< k). Cùng tầng không được phụ thuộc nhau.

| Tầng | Module | Được phép phụ thuộc vào | Cạnh dự kiến sau khi cài (mô phỏng, Phụ lục B) |
|---|---|---|---|
| 0 | `id`, `callback`, `text_edit`, `shortcuts`, `host`*, `layout_types`* | chỉ `engine` và crate ngoài | (không) |
| 1 | `keyboard`, `capture`, `retained`, `styles` | tầng 0 | keyboard/capture/retained → id; styles → layout_types |
| 2 | `themes` | 0–1 | styles |
| 3 | `icons` | 0–2 | host, layout_types, themes |
| 4 | `components` | 0–3 | callback, icons, id, layout_types, themes (+ text_edit qua `display_value`) |
| 5 | `widget_state`* | 0–4 | components, id, text_edit, themes |
| 6 | `invalidation` | 0–5 | components, layout_types, widget_state |
| 7 | `runtime` | 0–6 | capture, components, host, id, invalidation, keyboard, retained, text_edit, themes, widget_state |
| 8 | `layouts` | 0–7 | components, host, id, layout_types, runtime, themes |
| 9 | `painter`* | 0–8 | components, id, layout_types, layouts, themes |
| 10 | `widgets` | 0–9 | callback, components, host, icons, id, layout_types, layouts, painter, runtime, text_edit, themes, widget_state |
| 11 | `dispatch`, `paint` | 0–10 (không lẫn nhau) | dispatch: …, widgets, painter, keyboard, shortcuts; paint: …, widgets, painter |
| 12 | `app` | 0–11 | mọi module dưới |
| 13 | `testing` | 0–12 | app, host, id, layouts, runtime, shortcuts (còn `widgets` nếu giữ đường cũ: hợp lệ) |
| — | `invalidation_model`, `retained_model` | ngoài luật: test-only (`#[cfg(test)] mod` ở `lib.rs`), bộ quét bỏ | — |

(* = mới.) Quy tắc mà checker kiểm (§6.2):
1. Không có SCC nào hơn một module (đồ thị bảo thủ như engine).
2. Mọi cạnh `a -> b` giữa module của crate có `tầng(b) < tầng(a)`; vi phạm báo `tệp:dòng` như `check_layers` của engine.
3. Mọi module cấp cao của cây phải có trong bảng (module mới chưa xếp tầng là lỗi); mục trong bảng không còn trong cây là lỗi.
4. Đích không phải module khai báo: chỉ `engine` (re-export `macon_engine`, `lib.rs:30`) được phép, mọi tầng; tên khác là lỗi.
5. Mã test-only không tính (như engine). Không có danh sách ngoại lệ dưới bất kỳ tên nào.

Bảng này có **một** nguồn: hằng `MODULE_LAYERS` trong `tools/check_boundaries.py`. Tài liệu (`widgets/mod.rs`, ghi chú
thay đổi) chỉ trỏ tới nó, không chép lại (tránh lệch).

### 4.3 Giữ đường dẫn công khai cũ

Mọi lần chuyển trong kế hoạch đều **đi xuống** (module cũ ở tầng cao hơn module mới), nên `pub use` ở module cũ là cạnh
đi xuống, hợp lệ:

| Đường dẫn công khai giữ | Re-export đặt ở |
|---|---|
| `layouts::{Length, Insets, Align, Justify, LayoutProps, MAX_DIMENSION, TextMeasure}` | `layouts.rs`: `pub use crate::layout_types::{…}; pub use crate::host::TextMeasure;` |
| `app::{UiHost, UiCx}` | `app.rs`: `pub use crate::host::UiHost; pub use crate::runtime::cx::UiCx;` |
| `widgets::text_input::{CaretMetrics, TextInput}` | `widgets/text_input.rs` |
| `components::TextRole` | `components.rs`: `pub use crate::themes::roles::TextRole;` |
| `paint::PaintError` | `paint.rs`: `pub use crate::painter::PaintError;` |
| `runtime::WidgetState` | `runtime.rs`: `pub use crate::widget_state::WidgetState;` |
| `widgets::text_area::{AreaCaret, TextArea, Wrap, DEFAULT_MAX_BYTES, DEFAULT_MIN_ROWS, DEFAULT_MAX_ROWS}` | `widgets/text_area.rs` |
| `widgets::canvas::{Canvas, CanvasEvent, CanvasPaint}`, `widgets::tabs::{Tab, TabBar, StatusBadge}`, `widgets::list::{ListItem, ListHeader, ListEntry}`, `widgets::modal::Placement` | từng `widgets/<w>.rs` |

Mục `pub(crate)` (ví dụ `intersect`, `PendingScroll`, `Life`, `FocusIndex`, `line_height`): module **thấp hơn** phải nhập từ
chỗ mới; module cao hơn được giữ đường cũ bằng `pub(crate) use` để giảm diff và xung đột, **chỉ khi** đường cũ còn được
dùng (`pub(crate) use` không dùng có thể sinh `unused_imports`, clippy `-D warnings` sẽ đỏ: chưa kiểm). **[MỞ-6]** Dọn
các `pub(crate) use` tạm sau VirtualList hay giữ.

Vì nguồn là module riêng tư, rustdoc hiển thị mục ở đường re-export như cũ (inline); liên kết nội bộ trong doc comment
được phân giải theo module **định nghĩa**, nên liên kết tương đối có thể gãy: `cargo doc -D warnings` bắt, sửa bằng
đường `crate::…` (chỉ sửa comment).

### 4.4 Quy tắc khi chuyển một kiểu

- Chuyển nguyên định nghĩa, derive, `impl` trait, và mọi `impl` cố hữu **mà module thấp hơn gọi** (§2.5) cùng builder/getter
  thuần; phương thức hành vi cần module trên giữ trong một khối `impl` riêng ở chỗ cũ.
- Chỉ nới `private → pub(crate)` khi cần; **không** đổi `pub`, không đổi chữ ký, không đổi thân hàm.
- Không thêm `#[inline]`, không đổi thứ tự trường (bố cục bộ nhớ giữ nguyên).
- Tài liệu (`//!`, `///`) đi theo mục; tài liệu module nhắc "nằm ở X" thì sửa câu đó.

### 4.5 Kiểm API công khai (công cụ thật, đã dò)

Dò home1 (lượt `uarch-probe-1215a`, 2026-12-15): **không có** `cargo public-api`, **không có** `cargo semver-checks`,
chỉ toolchain `1.96.0` stable (không nightly để xuất rustdoc JSON). Vì vậy:

1. **Mỗi commit (cục bộ, rẻ)**: so `docs/CODEMAP.json` trước/sau bằng một script nhỏ (đề xuất
   `tools/api_surface.py`, stdlib, có unittest): tập `(module|widget, tên)` của mọi `api[]` có `vis == "pub"` trong module
   `pub mod` (bỏ qua `kind`, vì `struct` thành `use`), cộng tập `(type, method)` của mọi phương thức `pub` trong `methods[]`
   gộp **toàn crate** (phương thức đổi module khi `impl` đổi tệp). Hai tập phải bằng nhau.
2. **Cuối nhánh (home1)**: `cargo doc --no-deps --locked -p macon-ui` ở A (main trước) và B (đầu nhánh); so danh sách mục
   trong `target/doc/macon_ui/all.html` và tập tệp `*.html` dưới `target/doc/macon_ui/` (bỏ `src/`); khối khai báo
   `<pre class="rust item-decl">` của từng trang so sau khi bỏ liên kết nguồn. Phải giống hệt. Script đề xuất:
   `tools/rustdoc_surface.py` (stdlib `html.parser`).
3. Test tích hợp và ví dụ chỉ dùng API công khai (`tests/*.rs`, `examples/`) biên dịch không sửa: lưới an toàn thứ ba.

**[MỞ-2]** Cài `cargo-public-api` + nightly trên home1 (cần chủ dự án duyệt) thay cho (2), hay chấp nhận (2).

## 5. Kế hoạch từng bước

Điều kiện bắt đầu ở §8.3. Mỗi commit: (i) biên dịch, clippy, doc, test qua gate home1 (§7.1); (ii) chạy
`python tools/generate_codemap.py` và commit `docs/CODEMAP.{md,json}` **trong cùng commit** (CI `--check`); (iii) chạy
`tools/api_surface.py` (bước B0) so với commit trước: không lệch; (iv) in danh sách vòng còn lại (hàm ở B0) và ghi số cạnh
còn phải phá vào thông điệp nộp PM (không vào commit message). Thứ tự: chuyển cơ học trước (B1–B7, B9, B10), đảo phụ
thuộc sau (B8), nối checker cuối (B11). Một SCC duy nhất nên thứ tự đi từ tầng thấp lên.

Xung đột ước lượng với U-R3 (cờ bẩn + lan truyền: dự kiến đụng `runtime.rs`, `invalidation.rs`, `app.rs`, `layouts.rs`,
`paint.rs`; chưa có thiết kế, suy từ U-R2.md "U-R3 mới có cờ bẩn và lan truyền") và VirtualList (thiết kế
`changes/U-VIRTUAL-LIST-design.md` ở main nhắc `components.rs`, `widgets/virtual_list.rs` mới, `runtime.rs`, `layouts.rs`,
`paint.rs`, `dispatch.rs`, `app.rs`, `invalidation.rs`, `themes.rs:676`, `widgets/scroll.rs`, `widgets/list.rs`). Vì
U-ARCH-HARDEN vào trước, "xung đột" chủ yếu là: nhánh mở song song (u-r2-opt1) và số dòng trong thiết kế VirtualList trôi.

| Bước | Commit (tiếng Anh, ≤ 60 ký tự) | Tệp đụng | Cạnh gỡ (§2.3) | Xung đột U-R3 / VL |
|---|---|---|---|---|
| B0 | `Port the module cycle and layer checks from engine` | `tools/check_boundaries.py`, `tools/test_check_boundaries.py`, `tools/api_surface.py` (+ test) | — (hàm + self-test trên cây giả; **chưa** gọi trong `main()`) | không |
| B1 | `Move shared layout types into layout_types` | `lib.rs`, `layout_types.rs` (mới), `layouts.rs`, `styles.rs:14`, `icons.rs:29`, `components.rs:14`, `invalidation.rs:196` | 39, 9, 22, nửa 19 | thấp / thấp (VL trỏ layouts.rs:1385–1408: trôi dòng) |
| B2 | `Move UiHost, TextMeasure and CaretMetrics into host` | `lib.rs`, `host.rs` (mới), `app.rs:57–168`, `layouts.rs:20–26`, `widgets/text_input.rs:248–261`, `dispatch.rs:308`, `icons.rs:29` | 12, nửa còn lại 19 | thấp / thấp |
| B3 | `Move TextRole into themes` | `themes.rs:28`, `themes/roles.rs` (mới), `components.rs:23–38` | 40 | thấp / thấp |
| B4 | `Move line_height next to LINE_HEIGHT_FACTOR` | `layouts.rs:18, 1111`, `widgets/text_input.rs:630–634` | 28 | thấp / thấp |
| B5 | `Move FocusIndex into keyboard` | `keyboard.rs`, `dispatch.rs:519–558, 738, 3610–3640` | — (chuẩn bị B6) | thấp / thấp |
| B6 | `Define UiCx in runtime and keep its methods in app` | `runtime.rs:25` (+ `mod cx;`), `runtime/cx.rs` (mới), `app.rs:174–199` | 34 | trung bình (dòng đầu `runtime.rs`, `app.rs`) / thấp |
| B7 | `Move painting primitives into painter` | `lib.rs`, `painter.rs` (mới), `paint.rs:127–152, 194–209, 415–418, 496–754`, `widgets/{button,canvas,label,list,modal,panel,scroll,tabs,text_area,text_input}.rs` (dòng `use`), `dispatch.rs` (`visible`, chỉ sau khi gộp main) | 15, phần lớn 45 | **cao** với U-R3 nếu U-R3 sửa `Painter` / trung bình VL (5 chỗ `paint.rs`) |
| B8 | `Pass a paint environment to the canvas painter` | `painter.rs`, `paint.rs:323` (+ dựng `PaintEnv`), `widgets/canvas.rs:907–930` | phần còn lại 45 | thấp / thấp |
| B9a–f | `Move <widget> descriptors into components` (6 commit: modal, text_input, text_area, tabs, list, canvas) | `components.rs` (+ `mod kinds;`, dòng 16–21, 189–190), `components/kinds*.rs` (mới), `widgets/<w>.rs`, `invalidation.rs:198–203, 572` | 11, 24 (gỡ hết ở B9f) | thấp / **cao** (VL thêm `ElementKind::VirtualList` và kiểu mô tả: phải theo quy tắc mới, §8) |
| B10a | `Move WidgetState and AreaCaret into widget_state` | `lib.rs`, `widget_state.rs` (mới), `runtime.rs:193–228, 227, 1159`, `widgets/text_area.rs:255–327`, `invalidation.rs:197` | 23, phần `AreaCaret` của 38 | trung bình (runtime.rs) / trung bình (VL thêm state ảo ở runtime) |
| B10b | `Move scroll intents into widget_state` | `widget_state/scroll.rs` (mới), `widgets/scroll.rs:69–154`, `runtime.rs:33` | phần 38 | thấp / trung bình (VL đụng scroll.rs:126–153, 227–262) |
| B10c | `Move canvas life state into widget_state` | `widget_state/canvas.rs` (mới), `widgets/canvas.rs:362–899`, `runtime.rs:432, 950–969` | phần còn lại 38 (hết SCC) | trung bình / thấp |
| B11 | `Fail the boundary check on module cycles and layers` | `tools/check_boundaries.py` (`main()`), test cây thật, `tools/generate_codemap.py` (docstring dòng 25–26 và câu "Cách đọc" nói checker không dùng đồ thị), `tools/rust_scan.py` dòng 3 (chú thích riêng của UI), `widgets/mod.rs` (seam thêm widget), `docs/CODEMAP.*` | — (khoá lại) | không |
| B12 | `Record the U-ARCH-HARDEN results` | `changes/U-ARCH-HARDEN.md` | — | không |

Ghi chú: B7 và B8 có thể gộp nếu reviewer muốn một commit; giữ riêng để B7 là chuyển cơ học thuần (diff kiểm bằng
`git diff --color-moved=plain --color-moved-ws=allow-indentation-change`: mọi dòng đổi ngoài khối "moved" chỉ là `use`,
`mod`, `pub use`, `pub(crate)`). Sau B10c đồ thị phải khớp mô phỏng Phụ lục B; lệch thì dừng, báo PM.

**[MỞ-9]** Một PR (~20 commit) hay ba PR (B0–B6, B7–B9, B10–B12)? Checker chỉ khoá ở B11 nên chia PR không làm CI đỏ;
đề xuất **một PR** để đo hiệu năng một lần trên toàn bộ thay đổi.

## 6. Công cụ

### 6.1 Khác biệt `tools/check_boundaries.py`: macon-ui (giống nhau ở HEAD và main) với engine (`ee325be`)

| Điểm | macon-ui (140 dòng) | engine (402 dòng) |
|---|---|---|
| Đồ thị module | **không có** kiểm tra nào; không nhập `rust_scan` (docstring generate_codemap.py:25–26 nói rõ) | `module_edges` bảo thủ (`rust_scan`), `check_module_cycles` (dòng 160–200), `check_layers` (`LAYER_RULES`, dòng 299–351) |
| Ngoại lệ vòng | không có (grep `CYCLE_ALLOW` trong `tools/` của HEAD, main, `chore/ci-codemap-check`: 0 kết quả) | `CYCLE_ALLOW = []` (dòng 105), có `until`/`reason`, cờ `--no-cycle-allow` (dòng 366–369) |
| Lộ kiểu wgpu/winit trong API | không | `check_public_api` (dòng 239–292); chạy thử trên `src/` của HEAD và `9cec4cc`: 0 lỗi |
| DAG crate | bảng `ALLOWED_CRATE_DEPS` (ui/engine/inspector) + kiểm nguồn `macon-engine` (git ghim `rev`/registry/path) | engine không phụ thuộc `macon-*`, repo chỉ chứa `macon-engine` |
| API OS | `check_os_api(src, allow_platform)`; bỏ comment `//` | như vậy, chỉ cho engine |
| `cargo metadata` | không giới hạn thời gian; không báo sai `--root` | `CARGO_METADATA_TIMEOUT = 120`, bắt `TimeoutExpired`/`OSError` → thoát 2; thiếu crate → thoát 2 |
| Self-test (`tools/test_check_boundaries.py`) | 30 test (CrateDag, EngineSource, OsApi, EndToEnd) | 98 test, gồm ModuleCycles (dòng 182–295), PublicApiLeaks, RealTree (404), LayerRules (410–660), LayersEndToEnd |
| `rust_scan.py` | chép nguyên văn engine `ee325be` (chỉ thêm 2 dòng chú thích đầu tệp; đã `diff`) | gốc |

### 6.2 Thiết kế đồng bộ

- Nhập `rust_scan` như engine; `module_edges(src)` **chép nguyên văn** (bảo thủ); `_sccs` chép nguyên văn;
  `check_module_cycles(src)` chép nguyên văn **bỏ** tham số `allow`/`today` và mọi nhánh ngoại lệ; câu báo lỗi giữ đúng
  định dạng engine: `vòng phụ thuộc giữa module a, b, …: a->b (tệp:dòng); …`. Không có hằng `CYCLE_ALLOW`, không có cờ
  `--no-cycle-allow`.
- `check_module_layers(src, layers=MODULE_LAYERS)`: luật §4.2 (1–5); câu báo theo kiểu `check_layers` của engine:
  `tệp:dòng: module \`a\` (tầng i) import \`crate::b\` (tầng j): chỉ được phụ thuộc tầng thấp hơn`; module thiếu trong bảng:
  `module \`x\` chưa có tầng trong MODULE_LAYERS`.
- Port thêm `check_public_api` (chặn lộ wgpu/winit; UI không phụ thuộc trực tiếp hai crate đó, `crates/macon-ui/Cargo.toml:13`),
  giới hạn thời gian `cargo metadata` và kiểm sai `--root`.
- Đầu tệp ghi "phần đồ thị module chép từ macon-engine `<sha>` `tools/check_boundaries.py`, đồng bộ thủ công" như
  `rust_scan.py`. **[MỞ-3]** Engine: gỡ `CYCLE_ALLOW = []` và cờ của nó cho đối xứng, hoặc dời `_sccs` +
  `check_module_cycles` vào `rust_scan.py` (đã là tệp dùng chung nguyên văn) để hai repo chung một bản: cần PR ở engine,
  ngoài phạm vi WP này.

### 6.3 Self-test (trong `tools/test_check_boundaries.py`, chạy bởi `unittest discover` có sẵn)

- **Cây giả, vòng phải bị bắt** (port `ModuleCycles` của engine, bỏ các test ngoại lệ): vòng 2 và 3 module; qua `use` nhóm,
  đường dẫn trong biểu thức, `pub use`, `super::` từ tệp con, bí danh `use crate::x as y`, tên re-export ở `lib.rs`,
  `$crate::x` trong `macro_rules!`; tệp con thuộc module cấp cao; comment/chuỗi/`#[cfg(test)]` không tạo cạnh, mã sau
  `mod tests` vẫn tính; vòng độc lập thứ hai vẫn báo.
- **Tầng**: cạnh đi lên báo đúng `tệp:dòng`; cùng tầng (dispatch↔paint) là lỗi; module không có tầng là lỗi; mục bảng
  không còn trong cây là lỗi; `crate::engine` hợp lệ; đích lạ là lỗi.
- **Mô hình ngẫu nhiên** (kiểu `tools/test_use_model.py`, seed cố định, không cargo): sinh DAG N module (6–14) theo tầng
  ngẫu nhiên, mỗi cạnh viết bằng một dạng ngẫu nhiên trong các dạng trên, đặt trong tệp gốc hoặc tệp con; oracle 1: không
  báo vòng và không báo tầng. Đột biến mỗi mẫu: thêm **một** cạnh ngược `b -> a` với a đi tới được b (dạng ngẫu nhiên):
  oracle 2: báo đúng **một** SCC bằng tập module trên đường a…b và cạnh ngược có trong chi tiết. Đột biến "vô hại": cùng
  cạnh ngược nhưng trong comment, chuỗi, `#[cfg(test)] mod`, tệp chỉ nạp trong test: oracle 3: không báo.
- **MUTANTS** của chính checker (như `MUTANTS` của `test_use_model.py`): thay một đoạn mã của `check_boundaries.py` (bỏ
  `pub use` khỏi cạnh, so `<=` thay `<` ở tầng, bỏ SCC cuối, bỏ module con); mỗi đột biến phải làm ít nhất một test đỏ.
- **Cây thật** (thêm ở B11): `check_module_cycles` và `check_module_layers` trên `crates/macon-ui/src` trả rỗng; mọi module
  trong `MODULE_LAYERS` có trong cây.
- `api_surface.py`: test trên hai JSON giả (đổi kind không lệch; mất một tên, đổi `pub` thành `pub(crate)`, mất phương thức:
  lệch).

### 6.4 CI

Đã đọc: `.github/workflows/ci.yml` của HEAD dòng 91–102: job `boundaries` chạy `python -m unittest discover -s tools -p
"test_*.py"` (dòng 97), `python tools/check_boundaries.py` (dòng 99), rồi `cargo-deny`. `origin/main` (`ead03aa`, PR #44,
`58dff86`) thêm đúng một bước sau dòng 99: `python tools/generate_codemap.py --check`. PR #44 trạng thái MERGED (`gh pr view 44`).

Việc CI cần đổi: **không**. Kiểm vòng/tầng nằm trong `check_boundaries.py` (đã có bước), test mới được `unittest discover`
nhặt, CODEMAP đã có bước `--check`. Thay đổi workflow **chỉ nếu** PM muốn, cần xin duyệt: **[MỞ-4]** thêm bước so API
công khai (§4.5 (2)) vào CI (cần `cargo doc` trong job boundaries, hiện job này không có Rust toolchain).

### 6.5 Tài liệu cần sửa cùng (B11)

`tools/generate_codemap.py` docstring dòng 25–26 và câu "Cách đọc → Phụ thuộc" ("`tools/check_boundaries.py` của macon-ui
không dùng đồ thị này", in vào `docs/CODEMAP.md`); `tools/rust_scan.py` dòng 3 (chú thích riêng của UI: "chưa có kiểm tra
đồ thị module"); `tools/test_use_model.py` dòng 2 nếu cần; tài liệu `widgets/mod.rs` (điểm nối thêm widget: kiểu mô tả ở
`components::kinds`, state ở `widget_state`, logic ở `widgets`).

## 7. Kiểm chứng

### 7.1 Lưới an toàn hiện có

- Gate mỗi commit (home1, qua `remote-check.sh`, tên lượt duy nhất, `touch` worktree trước): `cargo fmt --check && cargo
  clippy --workspace --all-targets --locked -- -D warnings && RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  --locked && cargo test --workspace --locked -- --skip offscreen_` rồi `python3 tools/check_boundaries.py` và
  `python3 -m unittest discover -s tools -p "test_*.py"`.
- Test (số của CODEMAP sinh lại, `9cec4cc`): 421 `#[test]` trong `src/`, 44 tệp test tích hợp với 937 `#[test]` (gate
  u-r2-merge-remeasure ghi 1400 test, 208 unittest, theo `pm/macon-engine/STATUS.md`, chưa kiểm lại).
- Golden văn bản: 53 tệp dưới `tests/golden/{canvas,icons,list,modal,paint,scroll,skel,tabs,text_area,text_input}` (so
  byte; di chuyển mã không được đổi một byte nào).
- Oracle/fuzz của U-R2: `invalidation_model.rs` (test-only; oracle bit theo khung đầy đủ, fuzz RNG riêng), test
  `tests/invalidation_counts.rs`; mô hình tham chiếu: `retained_model.rs`, `tests/{canvas_model,hit_audit_model,
  key_routing_model,scroll_intent_model,text_area_model,text_input_model}.rs`.
- Ví dụ `examples/*` biên dịch trong `clippy --all-targets`.

### 7.2 "Không đổi hành vi"

1. Toàn bộ test + golden + oracle/fuzz xanh, **không sửa** test tích hợp hay golden nào (test đơn vị trong `src/` chỉ được
   đổi dòng `use` khi mục nó nhập đổi chỗ).
2. Diff cơ học: mỗi commit B1–B7, B9, B10 kiểm bằng `git diff --color-moved` như §5; dòng thân hàm không được đổi.
3. B8 (đảo tham số) là thay đổi logic duy nhất: `PaintEnv` lấy đúng 5 trường từ `PaintInput` ở cùng chỗ; test canvas
   (`tests/canvas*.rs`, `canvas_textgen.rs`) và golden canvas bao.
4. API: §4.5 (1) mỗi commit, (2) cuối nhánh.
5. Đồ thị: sau B11, `check_boundaries.py` xanh; CODEMAP `--check` xanh; bảng §2.3 chạy lại cho 0 cạnh trong SCC.

### 7.3 Đối chứng hiệu năng

Bench (đều `#[ignore]`, `--release`):

| Bench | Tệp:dòng (`9cec4cc`) | Vai trò |
|---|---|---|
| `rebuild_frame_bench` (Flat/Keyed `rebuild_same`, `rebuild_churn`, `paint`) | `tests/bench_rebuild.rs:154` | **chặn** |
| `paint_and_state_lookup_bench` | `tests/bench_rebuild.rs:178` | **chặn** |
| `bench_list_frames` | `tests/bench_list_frames.rs:222` | **chặn** |
| `text_input_bench`, `preedit_redraw_bench` | `tests/bench_text_input.rs:240, 286` | tham khảo |
| `text_area_bench` | `tests/bench_text_area.rs:441` | tham khảo |
| `baseline_tree_bench` | `tests/bench_tree.rs:808` | tham khảo |
| `bench_scroll_trees`, `canvas_12k_primitives`, `layout_1000_nodes`, `bench_list_rows`, `modal_bench`, `scripted_run_cost` | `tests/scroll.rs:2536`, `canvas.rs:983`, `layout.rs:1291`, `list.rs:2667`, `modal.rs:1897`, `headless_scripted.rs:608` | tham khảo |

Cách đo (theo u-r2-merge-remeasure, `STATUS.md` 08:20, và mục "Cách đo lại" của `changes/U-R2.md:468–479`):
- A = `main` ngay trước nhánh (commit ghim), B = commit mã cuối của nhánh. Mỗi bản `git archive` riêng, **target riêng**,
  biên dịch `--no-run` trước. Vì `remote-check.sh` chỉ chép một thư mục và bỏ `.git`, dựng sẵn một thư mục ngoài repo
  (ví dụ dưới `pm/tmp/`) chứa `A/`, `B/` và `run.sh`, rồi chạy `remote-check.sh <thư mục đó> <tên> "bash run.sh"`.
- ABBA ≥ 24 vòng mỗi lượt, **2 lượt sạch**: vòng lẻ A→B, vòng chẵn B→A; trước mỗi vòng chờ tới khi `loadavg` 1 phút
  < 0,30 và ghi `cat /proc/loadavg`; ghim lõi `taskset -c <cùng một lõi>`; `--test-threads=1`; lệnh như U-R2.md:476.
- Chỉ số: p50 (kèm p95) từng vòng; chênh theo cặp trong cùng vòng `(B − A) / A`.
- **Ngưỡng**: trung vị 24 chênh p50 ≤ **+2 %** cho mỗi bench chặn, ở **cả hai** lượt; báo đủ mọi vòng, không bỏ vòng.
  Vượt: không merge, tìm nguyên nhân (thường là phân vùng codegen unit).

Chi phí gián tiếp có thể có: (1) chuyển hàm giữa module đổi cách chia codegen unit (profile release mặc định, workspace
`Cargo.toml` không có `[profile]`: 16 CGU, ThinLTO cục bộ vẫn inline xuyên CGU) nên kỳ vọng ≈ 0 nhưng không bảo đảm;
(2) bench là crate test riêng, gọi qua API công khai: chuyển trong cùng crate không đổi khả năng inline xuyên crate;
(3) `PaintEnv` (B8): dựng một struct Copy 5 trường mỗi lượt vẽ, O(1)/khung; (4) `pub use`, `pub(crate)`: không có chi phí
chạy. **[MỞ-5]** Nếu độ nhiễu của home1 (IQR của chênh theo cặp) > 2 % thì ngưỡng +2 % không phân giải được: PM quyết
(thêm lượt, hay ngưỡng theo khoảng tin cậy).

## 8. Rủi ro, câu hỏi mở, điều kiện bắt đầu

### 8.1 Rủi ro

| Rủi ro | Mức | Giảm thiểu |
|---|---|---|
| Phụ thuộc ẩn qua phương thức không bị checker bắt (§2.5), tái tạo vòng "logic" | trung bình | quy tắc §4.4; chạy lại phép tìm §2.5 ở B11, ghi kết quả vào `changes/U-ARCH-HARDEN.md` |
| `pub(crate)` rộng hơn (trường `UiCx`, `AreaCaret`, `FocusIndex.order`, `Insets::horizontal/vertical`, nội bộ `CanvasLife`) | thấp | chỉ trong crate; không đổi API; reviewer xem từng chỗ |
| Liên kết rustdoc gãy khi mục đổi module định nghĩa | thấp | `cargo doc -D warnings` trong gate |
| Xung đột với u-r2-opt1 (đang sửa `runtime.rs` trong wt `ui-ur2`) | cao nếu chạy song song | chỉ bắt đầu sau khi U-R2 + opt1 vào main (§8.3) |
| VirtualList theo thiết kế hiện tại đặt `VirtualList<Msg>` ở `widgets/virtual_list.rs` và payload `ElementKind::VirtualList` → sẽ tạo lại cạnh `components -> widgets` | cao | checker B11 bắt; sửa thiết kế VL trước khi cài (**[MỞ-7]**) |
| Ngưỡng +2 % không đo được trên máy dùng chung | trung bình | §7.3, **[MỞ-5]** |
| CODEMAP lệch giữa các commit | thấp | sinh lại trong từng commit; CI `--check` |

### 8.2 Câu hỏi mở

- **[MỞ-1]** Tên module mới (§4.1).
- **[MỞ-2]** Công cụ API công khai: cài `cargo-public-api` + nightly trên home1, hay dùng rustdoc HTML stable (§4.5).
- **[MỞ-3]** Engine: gỡ `CYCLE_ALLOW = []`/`--no-cycle-allow`, hoặc dời kiểm vòng vào `rust_scan.py` dùng chung (§6.2).
- **[MỞ-4]** Có thêm bước so API vào CI không (thay đổi workflow, cần duyệt) (§6.4).
- **[MỞ-5]** Xử lý khi nhiễu > ngưỡng +2 % (§7.3).
- **[MỞ-6]** Giữ hay dọn các `pub(crate) use` tạm ở đường cũ (§4.3).
- **[MỞ-7]** Cập nhật `changes/U-VIRTUAL-LIST-design.md` theo quy tắc mới (kiểu mô tả ở `components::kinds`, state ảo ở
  `widget_state`) trước khi cài VirtualList; ai làm, lúc nào.
- **[MỞ-8]** Chấp nhận mẫu "định nghĩa `UiCx` ở `runtime`, phương thức ở `app`" (§3, cạnh 34) thay cho tách `runtime` thành
  mặt tiền.
- **[MỞ-9]** Một PR hay ba PR (§5).
- **[MỞ-10]** Có đưa bảng tầng vào CODEMAP (mục mới, tăng `schema_version`) không; đề xuất: không, checker là nguồn duy nhất.

### 8.3 Điều kiện bắt đầu mã

1. PR #38 (U-R2) đã vào `main`, gồm cả phần gộp `main` (`b764550`) và u-r2-opt1 (wt `ui-ur2`, đang sửa `runtime.rs`).
2. Không có PR mở nào khác đụng 11 module của SCC (U-R3 chưa bắt đầu mã).
3. Bước 0 của người cài: chạy lại Phụ lục A và B trên `main` mới; nếu tập mục của 14 cạnh khác bảng §2.3/§3 (ngoài số
   dòng) thì cập nhật thiết kế và báo PM trước khi viết mã.
4. Ghim commit A cho đo hiệu năng (= `main` lúc tách nhánh).
5. PM trả lời ít nhất [MỞ-1], [MỞ-2], [MỞ-7], [MỞ-8].

### 8.4 Chưa kiểm

- Không bước nào đã được biên dịch hay chạy test (tài liệu thiết kế; không chạy cargo cho phần cài đặt).
- Rustdoc hiển thị mục re-export từ module riêng tư **giống hệt** bản cũ: kỳ vọng theo cách rustdoc inline, chưa kiểm.
- `pub(crate) use` không dùng có sinh `unused_imports` dưới clippy `-D warnings` không: chưa kiểm.
- Phép tìm phụ thuộc ẩn §2.5 là heuristic theo tên: có thể sót lời gọi qua trait, closure hay macro.
- Ranh giới khối tính theo HEAD (`572eab4`); `9cec4cc` và bản U-R2 cuối (sau u-r2-opt1) dời dòng ở `runtime.rs`, `app.rs`,
  `widgets/list.rs`, `dispatch.rs`.
- Cách giải xung đột `app.rs` khi gộp U-R2 với main: chỉ biết qua `STATUS.md` ("giữ cả hai phía", `b764550`) và qua bộ quét
  (mục giống cây gộp thử), chưa đọc từng dòng.
- Hiệu năng sau khi chuyển: chưa đo.
- Số test của gate u-r2-merge-remeasure (1400/208/47) lấy từ `STATUS.md`, chưa chạy lại.

## Phụ lục A: script ghi mục của từng cạnh

Chạy với `tools/rust_scan.py` của `origin/main` (thư mục chứa nó là đối số 2); đầu ra JSON `{"a->b": [[tệp, dòng, đường
dẫn tuyệt đối, "use"|"expr", vis]]}`. Lặp lại đúng vòng của `rust_scan.module_edges` (chế độ thường) nhưng giữ đường dẫn.

```python
import sys, json
sys.path.insert(0, sys.argv[2])
import rust_scan as rs
from pathlib import Path
crate = rs.Crate(Path(sys.argv[1]))          # .../crates/macon-ui/src
out = {}
for rel in sorted(crate.files):
    f = crate.files[rel]
    ctxs = [c for c in rs.file_contexts(crate, f) if not c.test_only]
    if not ctxs: continue
    code = f.code
    spans = rs._inline_mods(code); lines = rs._Lines(code)
    stmts = rs.use_statements(code); paths = rs.paths_in(code, stmts)
    for ctx in ctxs:
        def scope(pos, ctx=ctx):
            return ctx.modpath + [s[2] for s in spans if s[0] < pos < s[1]]
        bindings = {}
        for _ in range(2):
            for p in paths:
                if not p.in_use or p.segments[-1] == "*": continue
                ap = rs._resolve(p.segments, scope(p.pos), bindings)
                if ap is None or not (p.alias or len(ap) <= 1): continue
                name = p.alias or (p.segments[-2] if p.segments[-1] == "self" and len(p.segments) > 1 else p.segments[-1])
                if name not in ("crate", "self", "super", "_"): bindings[name] = ap
        for p in paths:
            sc = scope(p.pos); src = sc[0] if sc else None
            if not rs._source_ok(crate, f, src, False): continue
            ap = rs._resolve(p.segments, sc, bindings)
            for t in rs._targets(p.segments, ap, crate, False):
                if t != src:
                    path = ap if ap[0] in crate.modules else [t] + ap
                    out.setdefault(f"{src}->{t}", set()).add(
                        (f.path.as_posix(), lines.line(p.pos), "::".join(path), "use" if p.in_use else "expr", p.vis))
json.dump({k: sorted(v) for k, v in sorted(out.items())}, sys.stdout, ensure_ascii=False, indent=0)
```

SCC: Tarjan trên khoá `a->b` (như `_sccs` của engine). Bảng §2.3 = các khoá có cả hai đầu trong SCC.

## Phụ lục B: mô phỏng tầng đích

Trên đầu ra Phụ lục A của `9cec4cc` (và cây gộp thử `7fce633`): (1) mỗi chỗ nhắc có đường dẫn khớp bảng chuyển (cột "Mục"
của §3, ví dụ `layouts::Insets → layout_types`, `app::UiCx → runtime`, `widgets::canvas::CanvasLife → widget_state`) được
đổi đích sang module mới; chỗ `widgets -> paint::PaintInput` bị bỏ (B8); (2) thêm cạnh re-export cũ → mới (`layouts →
layout_types, host`; `app → host, runtime`; `widgets → host, components, widget_state, layouts`; `components → themes`;
`runtime → widget_state`; `paint → painter`; `dispatch → keyboard`); (3) thêm phụ thuộc của chính mã được chuyển (`painter →
components, layouts, layout_types, themes, id`; `components → callback, icons, themes, layout_types, id`; `widget_state →
id, text_edit, components, themes`; `runtime → host, keyboard, id` cho `UiCx`; `keyboard → id`). Kết quả: **0 SCC**; tầng
theo đường dài nhất tới lá đúng như cột cuối của §4.2 (testing ở tầng 13). Mô phỏng không biên dịch gì: nó chỉ chứng minh
bảng chuyển đủ để phá mọi vòng **mà bộ quét thấy**.

## 9. Quyết định của PM (2026-12-15)

Theo quyết định của chủ dự án (P1, không ngoại lệ vòng phụ thuộc, không `CYCLE_ALLOW`, thứ tự UI: U-R2 -> U-ARCH-HARDEN -> U-R3 -> VirtualList).

| Câu hỏi | Quyết định |
|---|---|
| MỞ-1 tên module mới | Chấp nhận `host`, `layout_types`, `widget_state`, `painter`, `components::kinds`, `themes::roles`, `runtime::cx` như §4.1. Người cài đổi tên chỉ khi có lý do ghi rõ trong `changes/U-ARCH-HARDEN.md`. |
| MỞ-2 công cụ API | rustdoc HTML stable (`api_surface.py` + `all.html`), **không** cài `cargo-public-api`/nightly trên home1. |
| MỞ-3 `CYCLE_ALLOW` | **Gỡ hoàn toàn** `CYCLE_ALLOW` và cờ `--no-cycle-allow` ở cả macon-ui và engine (không còn lối thoát); kiểm vòng module ở lại trong `check_boundaries.py` của mỗi repo, hai bản phải cùng luật, cùng thông báo lỗi và cùng bộ self-test (mô hình ngẫu nhiên + mutation). Phần engine: PR engine nhỏ riêng, chạy gate home1. |
| MỞ-4 bước so API trong CI | **Không** thêm vào CI (đổi workflow cần chủ dự án duyệt). So API sau từng commit trên home1 và dán kết quả vào `changes/U-ARCH-HARDEN.md`. |
| MỞ-5 nhiễu > +2 % | Chỉ tính các lượt sạch (loadavg < 0,30 trước biên dịch, ghi suốt phần đo, ABBA >= 24 vòng, >= 2 lượt); lượt nhiễu bị loại và chạy lại; **không nới** ngưỡng. |
| MỞ-6 `pub(crate) use` tạm | Dọn ở commit cuối (B12): không để re-export thừa; đường công khai cũ giữ bằng `pub use`. |
| MỞ-7 VirtualList | Trước khi cài VirtualList, sửa `changes/U-VIRTUAL-LIST-design.md` theo quy tắc tầng (kiểu mô tả ở `components::kinds`, state ảo ở `widget_state`); PM giao bước đó sau khi U-ARCH-HARDEN vào `main`. |
| MỞ-8 mẫu `UiCx` | Chấp nhận: kiểu khai báo ở `runtime::cx`, phương thức cài ở `app`. |
| MỞ-9 số PR | **Ba PR tuần tự** (B0-B4 chuyển cơ học các lá; B5-B9 phần còn lại; B10-B12 checker, gỡ `CYCLE_ALLOW`, dọn), mỗi PR vào `main` xanh trước khi mở PR kế. |
| MỞ-10 bảng tầng trong CODEMAP | Không; checker là nguồn duy nhất. |

Điều kiện bắt đầu mã (§8.3): U-R2 (macon-ui #38) và `u-r2-opt1` đã vào `main`; PM đã trả lời MỞ-1, 2, 7, 8 (ở trên).
