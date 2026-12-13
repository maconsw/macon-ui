# U-CANVAS: widget vẽ tuỳ ý (`Canvas`), chỗ cắm `term_view`

Chỉ **cộng thêm** API công khai (mọi mục là `Experimental:`); không có thay đổi phá vỡ, không đổi
`Cargo.toml`/`Cargo.lock`/`deny.toml`/`.github`. Gộp vào `CHANGELOG.md` mục "Unreleased" ở mốc.

WP này dựng trên `main` **trước U6** (PR #21 chưa merge): không dùng mã U6. Phần cần sự kiện tương tác thật (hit-test,
focus, capture, Tab) chưa chạy được; phần đã viết là logic cuối cùng của widget, chỉ thiếu chỗ gọi. Danh sách điểm ghép
ở mục "Điểm ghép sau U6".

## API công khai

- `widgets::canvas::Canvas<Msg>`: `new(painter)`, `on_event`, `focusable`, `ime_cursor_area`, `cursor`, **`paint_key`**.
- `widgets::canvas::CanvasPaint<'a>` (`#[non_exhaustive]`): `rect` (tuyệt đối, đã snap), `scale_factor`, `theme`,
  `focused`, `hovered`, `window_focused`.
- `widgets::canvas::CanvasEvent` (`#[non_exhaustive]`): `PointerMoved`, `PointerButton`, `PointerLeft`, `CaptureLost`,
  `Scroll`, `Key`, `Text`, `ImePreedit`, `ImeEnabled`, `ImeDisabled`, `FocusGained`, `FocusLost`, `WindowFocus`,
  `Resized`. Toạ độ cục bộ.
- `Element::canvas(Canvas) -> Element`: layout mặc định `Fill × Fill`.
- `ElementKind::Canvas { canvas }` (biến thể mới ở cuối; enum đã `#[non_exhaustive]`), tag `"canvas"`.
- `examples/canvas_grid.rs`: lưới 80×24 giả, con trỏ nhấp nháy bằng `paint_key`, phím in ra `stderr`.

## Hợp đồng painter (ADR 0017 QĐ-6.1, H2): painter KHÔNG được gọi mỗi khung

Rustdoc `widgets::canvas` ghi đủ bảng K1–K8, câu "painter không được gọi mỗi khung" và mẫu nhấp nháy con trỏ. Cài đặt:
mỗi canvas giữ **một** mục theo `WidgetId` gồm khoá `(paint_key, rect, scale_factor, theme, focused, hovered, pressed,
window_focused)` và lệnh vẽ của lần painter chạy gần nhất. Khung sau cùng khoá thì dùng lại, không gọi painter.

| Hàng | Điều kiện | Cài đặt |
|---|---|---|
| K1 | canvas mới, hoặc reset (đổi loại tại cùng id) | `paint` bỏ mục của id không còn là canvas trong layout |
| K2 | `paint_key` khác | khoá |
| K3 | `rect` khác | khoá |
| K4 | `scale_factor` khác | khoá |
| K5 | theme khác | khoá |
| K6 | thế hệ chữ khác | **chưa có nguồn**: engine ghim `1f6d193` chưa có `Context::text_generation`; thêm vào khoá khi engine có |
| K7 | `focused`/`hovered`/`pressed` đổi | khoá |
| K8 | đường toàn bộ | bộ nhớ đệm chỉ là tối ưu; test so kết quả với runtime mới (không có bộ nhớ đệm) |

Không kích hoạt (có test): painter/`Callback` mới với cùng `paint_key`, `request_redraw`, `view` dựng lại, thời gian trôi.

### Nơi giữ bộ nhớ đệm, và vì sao đụng `runtime.rs`

Bộ nhớ đệm phải sống qua các lần `view` (mỗi `view` tạo `Element` và closure mới) và `paint` chỉ nhận `&UiRuntime`. ADR
0017 mục 7.2 buộc U-CANVAS giữ cache này ngay từ bản đầu (khi `UiApp` còn paint toàn cây). Chỗ gọn nhất không đổi chữ ký
công khai nào là **một trường `pub(crate)`** trong `UiRuntime`: `canvas: CanvasStore` (`Arc<Mutex<HashMap<WidgetId, Slot>>>`)
và accessor `pub(crate) canvas_store()`. Đây là chỗ **duy nhất** WP đụng `runtime.rs` (7 dòng, chỉ thêm), không đụng
`app.rs`/`dispatch.rs`/`keyboard.rs`. Chi tiết:

- `Arc`: `rebuild` clone runtime để làm giao dịch; clone chỉ sao chép con trỏ chứ không sao chép hàng nghìn primitive. Dùng
  chung giữa bản gốc và bản clone là an toàn vì mục chỉ khớp khi khoá khớp.
- Khoá của `Mutex` không giữ khi gọi painter (mã của app); `PoisonError` được bỏ qua (dữ liệu thuần).
- Sau mỗi `paint`, mục của id không còn là canvas trong layout bị bỏ (K1, và không rò bộ nhớ khi canvas biến mất).
  Canvas bị clip hết khỏi khung vẫn giữ mục (nó vẫn có trong layout).
- Bản gốc của painter được **chuyển** (không clone) vào `ClipGroup`; một bản clone được giữ trong bộ nhớ đệm mỗi khi painter
  chạy, và khung trúng clone bản đó vào danh sách đầu ra. Bỏ clone khi có `Arc<DisplayList>` (U-P1).

## Hợp đồng Invalidation (`invalidation.rs`, H1)

- `kind_facts` có nhánh `ElementKind::Canvas` và destructure **đủ** sáu trường của `Canvas` (không `..`): thêm trường vào
  `Canvas` mà chưa phân loại thì không biên dịch được.
- Hàng mới ở bảng QĐ-2 (rustdoc module và test `kind_rows`):

  | Thay đổi | Bit |
  |---|---|
  | `Canvas.paint_key` | `PAINT` |
  | `Canvas.focusable` (hiệu lực, đã tính mặc định theo `on_event`) | `PAINT` |
  | `Canvas.painter`, `Canvas.on_event` (closure khác), `Canvas.cursor`, `Canvas.ime_cursor_area` | không bit nào |

  `focusable` cho `PAINT` vì vòng focus chỉ có ở widget nhận focus (dư bit chỉ tốn hiệu năng; painter vẫn chạy lại **chỉ**
  theo khoá). `cursor` và vùng IME chỉ dùng khi dispatch báo cho host, không đổi lệnh vẽ.
- `classify_state` **không đổi** và vẫn toàn phần: WP không thêm trường vào `WidgetState` (bộ nhớ canvas nằm ngoài
  `WidgetState`, trong `CanvasStore`). Test `table_covers_every_field` đòi mỗi trường của `Canvas` có ít nhất một hàng;
  `samples()` có thêm canvas nên test "đổi loại là `STRUCTURE`" phủ cả biến thể mới.
- Cho U-R3: setter state phải đánh dấu `PAINT` cho canvas khi `focused`/`hovered`/`pressed` **và** `window_focused` đổi.

## Lệch so với đặc tả và ADR (cần PM xem)

1. **`window_focused` nằm trong khoá bộ nhớ đệm** dù bảng K1–K8 của ADR không có hàng này. Painter nhận `window_focused`
   (đặc tả 4.11), nên nếu khoá bỏ nó thì cửa sổ mất focus mà canvas vẫn dùng hình cũ: thiếu hàng, lỗi đúng-sai. Đề nghị
   thêm hàng "K9: `window_focused` khác" vào ADR (ADR nói thêm hàng phải sửa ADR; WP này không sửa ADR).
2. **K6 chưa cài** (xem bảng): chưa có `text_generation` ở engine ghim.
3. **Không có `Canvas::key_capture(KeyCapture)`**: kiểu `KeyCapture` thuộc U6, chưa có trên `main`; không viết bản tạm.
   Thêm cùng U6 (xem điểm ghép). `focusable` và `cursor` hiện giữ trong `Canvas`; khi U6 có `InteractionProps`, `Element::canvas`
   chuyển chúng sang đó.
4. **`painter_calls`**: ADR muốn bộ đếm trong `UiFrameStats` (chưa có) hoặc `FakeHost` (painter chạy trong `paint`, không
   thấy host). Test dùng bộ đếm trong closure của painter; thêm vào `UiFrameStats` khi nó có.
5. **Gốc luôn được cấp cả cửa sổ**: `Element::canvas(..).width(Fixed(..))` ở **gốc** bị layout bỏ qua (hành vi sẵn có của
   U3); đặt canvas trong một cột/panel khi cần cỡ cố định (test và ví dụ làm vậy).
6. **Canvas không vẽ nền/viền** và bỏ qua `StyleProps` (trừ vòng focus của `paint.rs` áp cho mọi widget đang focus, bo góc 0);
   `disabled` chưa có nghĩa với canvas.
7. **Clip lồng**: kết quả painter có `ClipGroup` riêng thì độ sâu thành 2 (canvas + nội dung); độ sâu vượt `MAX_CLIP_DEPTH`
   trả `PaintError::Clip` như mọi lỗi clip khác (`UiApp` coi là lỗi vẽ và draw danh sách rỗng).

## Điểm ghép sau U6 (chưa chạy được ở bản này)

Đã có và có test, đang `pub(crate)` + `#[allow(dead_code)]` có lý do (gỡ khi dispatch gọi), trong `widgets/canvas.rs`:

- `EventCtx` + `translate(&PlatformEvent, &EventCtx) -> Option<CanvasEvent>`: đổi sang toạ độ cục bộ; `Key`/`TextInput`/`Ime*`/`FocusChanged`
  chỉ khi `ctx.focused`. Dispatch cấp `modifiers` (từ `ModifiersChanged`) và `click_count`.
- `window_focus_events(window_focused, canvas_focused, canvas_captured)`: `CaptureLost` (khi mất focus cửa sổ và canvas giữ capture)
  rồi `WindowFocus`.
- `Canvas::emit(event) -> Option<Msg>` và `Canvas::is_focusable()`.
- `CanvasStore::resized(id, size, scale)`: `Resized` ở lần đầu thấy canvas và mỗi khi cỡ/scale đổi, đúng một lần.
- `CanvasStore::ime_changed(id, area)` / `ime_forget(id)` và `ime_area_absolute(rect, local)`: vùng IME tuyệt đối, chỉ báo
  khi đổi.

Việc U6 (hoặc PR ghép CANVAS lên U6) phải làm:

1. Hit-test: `ElementKind::Canvas` nhận pointer; gọi `translate`; phát `PointerLeft` khi hover rời; phát `FocusGained`/`FocusLost`.
2. Chuỗi focus: canvas có `Canvas::is_focusable()` vào vòng Tab; thêm `Canvas::key_capture(KeyCapture)` và áp `KeyCapture::ALL`
   của terminal (test "Tab tới canvas khi có `KeyCapture::ALL`").
3. Pointer capture: kéo chuột giữ capture cho canvas (toạ độ ngoài canvas vẫn là cục bộ, âm hoặc lớn hơn cỡ); gọi
   `window_focus_events` khi `FocusChanged`; gọi `CaptureLost` khi canvas bị gỡ khỏi cây (`ReconcileReport::capture_cancelled`).
4. Sau mỗi layout: gọi `CanvasStore::resized` cho từng canvas (lấy qua `UiRuntime::canvas_store`) và `emit` kết quả.
5. Khi canvas có focus: tính `ime_area_absolute`, nếu `ime_changed` thì `host.set_ime_cursor_area` (lỗi: `ime_forget`); khi mất focus: `ime_forget`.
6. Con trỏ chuột: `host.set_cursor(canvas.cursor)` khi hover.
7. Test còn thiếu cho tới lúc đó (chạy trên `Harness` sau U6): Tab tới canvas; `Text`/IME chỉ khi focus qua dispatch thật; `CaptureLost`
   qua `FocusChanged(false)` thật; `set_ime_cursor_area` trên `FakeHost` nhận rect tuyệt đối khi có focus và không gọi lại khi không đổi.
8. `FocusChanged` → `window_focused` ở `UiApp` hiện chưa xin khung (U5: "chưa widget nào vẽ khác theo trạng thái đó"); canvas là widget đầu tiên
   vẽ theo `window_focused`, nên khi U6/U-R3 nối thì `FocusChanged` phải xin khung vẽ lại (paint luôn chạy; chỉ cần có `RedrawRequested`).

## Test

- `tests/canvas.rs` (26 test + 1 bench `#[ignore]`): painter nhận đúng rect/scale/theme/cờ; rect snap ở scale 1,5; kết quả nằm trong
  `ClipGroup` đúng rect; clip giao với tổ tiên (painter vẫn nhận rect đầy đủ); rect rỗng và canvas bị clip hết không gọi painter;
  layout mặc định Fill; clip lồng của painter được giữ và quá sâu là lỗi; vòng focus; golden `grid_4x3`; K1 (hai cách), K2, K3, K4, K5,
  K7 (focus, hover, pressed), `window_focused`; painter mới cùng khoá không chạy; hai canvas độc lập; T-C1, T-C2, T-C3 trên `Harness`;
  `Element` với canvas là `Clone + PartialEq + Debug + Send + Sync`.
- `src/widgets/canvas.rs` (11 test đơn vị): toạ độ cục bộ (kể cả ngoài canvas), phím/`Text`/IME chỉ khi focus, `WindowFocus`/`CaptureLost`,
  `focusable` mặc định, `emit`, `Resized` một lần, vùng IME tuyệt đối không báo lại, `retain`, khoá bộ nhớ đệm, giao hình chữ nhật.
- `src/invalidation.rs`: 9 hàng canvas trong bảng, `samples()` có canvas (8 biến thể).
- Golden: chỉ `tests/golden/canvas/grid_4x3.txt` (của WP này). Không audit tương phản trên nội dung canvas (đặc tả: app tự kiểm).

## Số đo (`cargo test -p macon-ui --release --test canvas -- --ignored --nocapture`)

Máy home1 (Xeon E5-2660 v4 2,0 GHz), **máy dùng chung đang tải** (load average khoảng 33 lúc đo), nên số chỉ mang tính tham khảo. p50 của 101 lần,
ba lượt chạy, canvas trả 12.000 primitive (6.000 rect + 6.000 chữ một ký tự), cửa sổ 1000×900:

| Mục | Lượt 1 | Lượt 2 | Lượt 3 |
|---|---|---|---|
| painter một mình (xây 12k primitive) | 684 µs | 703 µs | 838 µs |
| `paint()` cây rỗng (nền gốc) | 0,45 µs | 0,52 µs | 0,48 µs |
| `paint()` khung **trượt** (painter chạy) | 1,47 ms | 1,49 ms | 1,63 ms |
| — phần canvas thêm ngoài painter | 782 µs | 785 µs | 795 µs |
| `paint()` khung **trúng** (dùng lại bộ nhớ đệm) | 735 µs | 746 µs | 741 µs |

Đọc: phần canvas thêm vào `paint()` khoảng 0,74 đến 0,80 ms cho 12k primitive, gần như hoàn toàn là **một lần clone** danh sách (ở khung
trượt: clone để giữ trong bộ nhớ đệm; ở khung trúng: clone từ bộ nhớ đệm ra danh sách đầu ra). `ClipGroup::new` và việc chuyển vào `Painter` không đáng kể.
Khung đứng yên vì thế tốn khoảng 0,74 ms thay vì chạy lại painter (khoảng 0,7 ms cho painter giả này; painter thật của app nặng hơn). Bỏ clone
khi có `Arc<DisplayList>` (U-P1).

Chưa đo: chi phí khi canvas nằm trong cây lớn; bộ nhớ của mục bộ nhớ đệm (một danh sách 12k primitive cho mỗi canvas, chưa tính vào ngân sách bộ nhớ dùng chung của ADR 0017 mục C).

## Gate

Chạy trên home1 (không cargo cục bộ), một chuỗi `&&`: `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked`, `python3 tools/check_boundaries.py --root .`, `cargo test --workspace --locked`:
`REMOTE_EXIT=0`, mọi `test result` là `ok` (lib 230 test, `canvas` 26 test + 1 bench bị bỏ qua). `cargo fmt --all` chạy cục bộ.
