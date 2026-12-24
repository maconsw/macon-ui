# U-GAL1: ảnh xem trước cho trang gallery (`examples/gallery_render`)

Chỉ thêm một ví dụ và phông đi kèm nó; không đổi API của thư viện, không đổi `Cargo.toml`/`Cargo.lock`/`deny.toml`/`.github`.
Ảnh PNG **không** được commit vào repo này: chỉ có mã sinh ảnh.

## Sinh ảnh

```text
cargo run --example gallery_render --locked -- --out gallery-out --ui-rev <git sha>[-dirty] [--check] [--any-adapter]
```

- `--out <dir>`: thư mục ra (phải rỗng hoặc chưa có, để không có ảnh cũ nằm cạnh manifest). Ghi **tất cả hoặc không
  gì**, xem "Công bố" dưới.
- `--check`: vẽ lại toàn bộ bằng bộ vẽ và hệ thống chữ mới, lỗi nếu **tên** adapter khác, có PNG nào khác byte hoặc
  trạng thái đã kiểm khác.
- `--ui-rev` (**bắt buộc**): revision của macon-ui ghi vào manifest, xem quy tắc dưới.
- `--any-adapter`: chấp nhận adapter khác llvmpipe (mặc định từ chối, vì hai bộ vẽ phần mềm khác nhau không hứa cùng pixel).

Giá trị của `--out`/`--ui-rev` là đối số kế tiếp và không được bắt đầu bằng `--`: `--out --check ...` báo thiếu giá trị
thay vì lấy `--check` làm thư mục và bỏ lượt kiểm (thư mục tên như vậy viết `./--check`). Đối số đọc bằng `args_os`:
đường dẫn `--out` không phải Unicode vẫn dùng được, các đối số khác không phải Unicode thì lỗi rõ (không panic).

Không cần cửa sổ hay GPU thật: `OffscreenRenderer` với `prefer_software` (lavapipe trên Linux).

**Công bố.** Không gì được ghi vào `--out` trước khi toàn bộ kết quả xong: ảnh, `--check` (lượt hai ghi vào thư mục
nháp **bên trong** thư mục staging rồi xoá) và `manifest.json` (ghi cuối) đều dựng trong thư mục staging riêng
`.<tên out>.staging-<pid>-<n>` cạnh `--out` (cùng thư mục cha nên cùng hệ thống tệp; tạo bằng `create_dir`, có sẵn thì
lỗi). Xong mới công bố: nếu `--out` đã có (thư mục rỗng), nó **không bị xoá trước** mà được `rename` sang tên riêng
`.<tên out>.replaced-<pid>-<n>` cạnh nó, kiểm lại vẫn rỗng, rồi **một** `rename` staging → `--out`; chỉ khi bước đó
thành công mới xoá thư mục đã dời. Nếu `rename` staging → `--out` lỗi, thư mục đã dời được `rename` trả về `--out`
(chính thư mục cũ, không phải thư mục mới tạo); không trả về được thì lỗi nói rõ nó đang ở đâu. Lỗi ở bất kỳ bước nào
(ghi PNG, thiếu glyph, `--check` khác, ghi manifest, công bố) thì thư mục staging bị xoá và `--out` giữ nguyên như
trước, nên chạy lại được ngay; staging không xoá được thì báo ra stderr (trước đây lỗi này bị bỏ qua). Hai tiến trình
cùng nhắm một `--out`: tiến trình công bố sau thấy `--out` không còn rỗng (kiểm rỗng, thư mục đã dời hoá ra có dữ liệu
thì trả về, hoặc `rename` từ chối) và lỗi, bộ của tiến trình trước còn nguyên. `--out` có dữ liệu thì bị từ chối
**trước** khi vẽ. Tiến trình bị giết giữa chừng có thể để lại thư mục staging (không bao giờ là `--out` dở dang); xoá
tay. Bị giết đúng giữa hai lần `rename` thì `--out` vắng và thư mục rỗng cũ nằm ở tên `.replaced-…`.

**Quy tắc `ui_rev`.** `--ui-rev` là sha đủ 40 ký tự của commit mà **cây được biên dịch** đang ở, thêm hậu tố `-dirty` nếu
cây đó có thay đổi chưa commit (kể cả tệp chưa track), tính **trước khi** chép cây đi biên dịch:

```text
rev=$(git rev-parse HEAD)$(test -z "$(git status --porcelain)" || echo -dirty)
```

Chương trình **không** hỏi git: lúc chạy, `HEAD` có thể đã khác commit đã biên dịch (checkout sang commit khác, sửa chưa
commit), và bản dựng trên home1 (`pm/tools/remote-check.sh`) chép cây **không có** `.git`. Gắn lúc biên dịch cũng không
dùng: phải thêm build script vào crate thư viện `macon-ui` (repo chưa có build script nào; nó sẽ chạy ở mọi bản dựng của
thư viện, kể cả của người dùng crate) mà bản chép trên home1 vẫn không có `.git` để đọc. Bộ ảnh chính thức chỉ dùng
revision không có `-dirty`. `engine_rev` thì gắn lúc biên dịch (`Cargo.lock` được nhúng vào binary).

Test của ví dụ (không cần GPU; `cargo test --workspace` không chạy test của example):
`cargo test --example gallery_render --locked` và `cargo clippy --example gallery_render --profile test --locked -- -D warnings`.
Các vector chuẩn SHA-256 (FIPS 180-4) chạy cả trong một `#[test]`, không chỉ lúc chạy chương trình (repo không có sẵn
SHA-256 nào dùng được mà không thêm phụ thuộc).

## Cách vẽ

- Mỗi cảnh là một cây widget thật chạy trong `UiApp` thật qua `testing::Harness` (không cửa sổ); trạng thái được dựng bằng
  **sự kiện thật** (rê chuột, nhấn nút chính, Tab, con lăn), nên chính `dispatch` đặt hover, nhấn, focus, hàng hoạt động của
  danh sách và độ lệch cuộn. Khung `UiApp` present được vẽ bằng `OffscreenRenderer` của engine.
- **Khẳng định trạng thái trước khi chụp.** Mỗi thao tác của cảnh khai báo trạng thái đích; dựng khung xong, chương trình
  đọc lại trạng thái từ runtime và layout (API công khai: `UiRuntime::hovered/focused/state/scroll_offset/capture`,
  `LayoutNode::scroll`) và **lỗi rõ** nếu thiếu: widget đang hover, tab đang hover (`WidgetState::hover_part`), nút đang
  nhấn và giữ pointer capture, focus, hàng hoạt động của danh sách (`active_item`), độ lệch cuộn đã áp (đích = độ lệch cũ
  − số dòng × `typography.scroll_line_height`, kẹp vào khoảng cuộn; con lăn không làm cuộn thì lỗi), và với
  `scroll-dragging`, thao tác **kéo** thật sự cuộn: giữ nút trên thumb, rê con trỏ −10 dp, khung mới phải có độ lệch (lưu
  và đã áp) = độ lệch đầu + dy / hành trình × `max_offset` (kẹp, phải khác độ lệch đầu), rồi rê về điểm nhấn (vẫn giữ
  nút) nên khung chụp vẫn là thumb đang giữ ở độ lệch đầu, được kiểm lại như trên. Trạng thái **không**
  được khai báo cũng là lỗi (hover khi không có sự kiện con trỏ, focus hay capture không ai yêu cầu). Toạ độ con trỏ lấy
  từ hình học thật: tab hover nhắm tâm `TabBar::strip(...).tab_rect(i)` (cùng hình học mà hit-test và vẽ dùng), không
  còn hằng 24 dp. Các sự thật đã kiểm ghi vào manifest ở `verified_state` (`idle` nếu cảnh không khai báo gì); `--check`
  so cả `verified_state` của hai lượt.
- Kích thước logic 320×180 dp, tỉ lệ 2 → mọi ảnh 640×360 px. Chủ đề `Theme::light()` và `Theme::dark()`; nền khung là
  `colors.background` của chủ đề.
- Cảnh (widget-trạng thái): `button` default/focus/hover/pressed/disabled/tones, `label` roles, `tabs` selected/hover,
  `list` selected/focused, `scroll` scrolled/dragging, `modal` confirm (14 cảnh đầu); thêm sau: `checkbox` states,
  `split` default/dragging, và năm cảnh ở mục "Cảnh ô chữ, bảng, ảnh và dock". Tổng 22 cảnh × 2 chủ đề = 44 ảnh.
- `skipped` của manifest: mục `text_input` cũ (lúc chưa có widget nhập chữ) đã bỏ vì ô nhập có cảnh; nay ghi `canvas` và `virtual_list`.

## Tất định và phông

Chữ chỉ dùng phông trong `examples/gallery_render/fonts/` (không đọc phông hệ thống): Be Vietnam Pro 1.002 (SIL OFL 1.1,
bản sao byte-giống tệp test của engine) cho chữ, và `MaconGallerySymbols.ttf` (tự dựng bằng `synth_symbols_font.py`, giấy
phép của repo, dựng lại ra cùng byte) làm phông dự phòng cho các glyph icon mà Be Vietnam Pro không có (● ○ ◐ ▸ ▾ ✓ ✕ ↓ ⌕).
Cảnh nào vẽ glyph mà cả hai phông đều thiếu thì lần chạy lỗi (đếm `TextStats::glyphs_missing`).

Không có timestamp, thứ tự cố định, adapter phần mềm. Ảnh chỉ được hứa giống byte **trên cùng một bộ vẽ phần mềm**
(cùng lavapipe/LLVM); máy khác bản Mesa có thể khác vài pixel khử răng cưa, nên chốt home1 làm nơi sinh ảnh.

## Manifest (`manifest.json`)

```text
{ "renderer": { engine_rev, ui_rev, backend, adapter, fonts, generated_by },
  "images":   [ { name, widget, state, theme, file, width, height, scale, sha256, verified_state } ],
  "skipped":  [ { widget, reason } ] }
```

`engine_rev` đọc từ `Cargo.lock` lúc biên dịch; `width`/`height` là pixel của PNG (kích thước hiển thị = chia cho `scale`);
`adapter` là tên adapter **thật** mà `OffscreenRenderer::adapter_name` trả (ví dụ `llvmpipe (LLVM 15.0.7, 256 bits)`;
bản LLVM/Mesa ảnh hưởng pixel nên cần ghi). `backend` là loại adapter: `software (wgpu fallback adapter, device type
Cpu)`. Loại này đúng với **mọi** adapter mà lần chạy nhận, kể cả khi có `--any-adapter`: `with_prefer_software(true)` làm
engine xin adapter với `force_fallback_adapter`, và wgpu-core 31.0.1 (`Instance::request_adapter`, `instance.rs`) khi đó
chỉ giữ adapter có `device_type == Cpu`, nên không thể chọn adapter phần cứng. API công khai của engine không trả loại
thiết bị, nên loại được suy ra từ chính cách xin adapter, còn tên thì đọc thật. `--check` đọc tên adapter của **bộ vẽ
thứ hai** và lỗi nếu khác lượt đầu (trước đây lượt hai không đọc adapter của nó). Chỉ so **tên**: engine không cho biết
gì khác về adapter, nên hai adapter hay driver cùng tên không phân biệt được; phần so byte PNG vẫn chạy độc lập. Tên đó
cũng là trường `adapter` đã có trong manifest. Không ghi đường dẫn máy, tên người dùng
hay số đo thời gian (thời gian chỉ in ra stderr).

## Kết quả trên home1

Mã sinh ảnh ở commit `de07468`, engine `d27c7bf`, adapter `llvmpipe (LLVM 15.0.7, 256 bits)`, bản dựng `dev` (không tối
ưu), qua `pm/tools/remote-check.sh`:

- 28 ảnh 640×360, tổng **341 558 byte** PNG (11,8–22,8 KB mỗi ảnh).
- Thời gian vẽ toàn bộ (in ra stderr, không tính biên dịch): **3 073 ms** và **3 022 ms** ở hai tiến trình.
- `--check` (lượt thứ hai trong cùng tiến trình, bộ vẽ và hệ thống chữ mới): 28/28 ảnh giống byte. Hai tiến trình riêng
  (`gallery-out`, `gallery-out2`): `diff -r` không khác gì, kể cả `manifest.json`.
- Chưa đặt ngân sách thời gian hay dung lượng (chưa có cơ sở); trên chỉ là số đo.

### Sau review Codex ui-render-r1

Mã sinh ảnh ở commit `ce7af22` (cây sạch, `--ui-rev ce7af228832573fafec0d75c4a7ef1a5d57c8c33`), cùng engine và adapter:

- Hai tiến trình `--check` (`gallery-out`, `gallery-out2`): mỗi lượt 28/28 ảnh giống byte, cùng adapter và cùng
  `verified_state`; `diff -r` giữa hai thư mục không khác gì. Thời gian vẽ 3 166 ms và 3 424 ms. Không còn thư mục
  staging nào sau khi công bố.
- Chạy lại vào `gallery-out` đã có dữ liệu: lỗi `gallery-out is not empty`, mã 1. Không có `--ui-rev`: lỗi, mã 1.
- **28/28 PNG giống byte bộ trước** (`de07468`): hình không đổi; chỉ `manifest.json` đổi (`ui_rev`, `backend` mới,
  thêm `adapter`, thêm `verified_state`). Như vậy tab hover cũ ở 24 dp và tâm tab 0 từ `TabStrip` cho cùng một ảnh.
- `verified_state`: `idle` cho button default/disabled/tones, label, tabs selected; `focused=button`;
  `hovered=button`; `pressed=button, focused=button`; `hovered=tabs[tab 0]`; `active_item=list[build]` (list selected),
  `focused=list, active_item=list[build]`; `scroll_offset=scroll[80 dp]` (4 dòng × 20 dp),
  `scroll_offset=scroll[80 dp], pressed=scroll`; `focused=cancel` (modal).

### Sau review Codex ui-render-r2

Mã sinh ảnh ở commit `36de581` (cây sạch, `--ui-rev 36de581bcd31c7c333283f537c26f8413795ede4`), cùng engine và adapter:

- Hai tiến trình `--check` (`gallery-out`, `gallery-out2`): mỗi lượt 28/28 ảnh giống byte; `diff -r` không khác gì;
  không còn thư mục staging. Thời gian vẽ 3 564 ms và 3 271 ms.
- **28/28 PNG giống byte bộ đang dùng** (`ce7af22`, so sha256 từng tệp), nên `sha256` trong manifest không đổi. Manifest
  chỉ đổi `ui_rev` và `verified_state` của `scroll-dragging` (hai chủ đề):
  `scroll_offset=scroll[80 dp], pressed=scroll, dragged=scroll[-10 dp to 55.405407 dp]`: kéo thumb lên 10 dp cuộn từ
  80 về 55,4 dp, rồi rê về điểm nhấn cho đúng ảnh cũ.

### Đổi chữ minh họa của cảnh `tabs`

Chữ trong panel của cảnh `tabs` đổi từ `Finished in 2.4 s` thành `Build finished` (chủ dự án không muốn ảnh trên trang
công khai trông như một số đo hiệu năng; chữ chỉ là nội dung minh họa). Không đổi gì khác trong ví dụ. Mã sinh ảnh ở
commit `916608a` (cây sạch, `--ui-rev 916608a1e716d48ea877d9fcc921ec96afb4ab41`), cùng engine và adapter:

- Hai tiến trình `--check`: mỗi lượt 28/28 ảnh giống byte; `diff -r` giữa hai thư mục không khác gì.
- **Chỉ 4 PNG đổi** (cảnh `tabs`, hai chủ đề): `tabs-selected-{light,dark}@2x.png`, `tabs-hover-{light,dark}@2x.png`.
  24 PNG còn lại giống byte bộ trước (so sha256 từng tệp), nên `sha256` của chúng trong manifest không đổi.
- Manifest đổi `ui_rev`, `sha256` của 4 ảnh trên, và `verified_state` của `scroll-dragging` (bộ trước ở `ce7af22`, chưa có
  phần `dragged=...` của r2; xem mục trên).

### Cảnh ô chữ, bảng, ảnh và dock

Năm cảnh mới, xếp sau các cảnh cũ:

- `text_input-states`: ô rỗng có gợi ý, ô có chữ, ô đang focus với toàn bộ chữ được chọn, ô vô hiệu. Vùng chọn do Tab rồi
  `Ctrl+A` thật tạo ra; chương trình đọc lại `WidgetState::edit` và lỗi nếu chữ được chọn khác (`selected_text=...`).
- `text_area-wrapped`: ba đoạn, đoạn giữa xuống dòng mềm ở khoảng trắng; ô đang focus nên thấy con trỏ.
- `table-sorted`: tiêu đề, cột `Size` căn phải và đang sắp giảm dần, một hàng đang chọn, một nút trong mỗi hàng. Sắp **giảm**
  vì phông đi kèm có `▾` (U+25BE) mà không có `▴` (U+25B4).
- `image-fits`: cùng một ảnh với `Contain`, `Cover`, `Fill`, `None`. Ảnh 192×128 px tính bằng mã trong ví dụ (`picture`), không
  thêm tệp ảnh; texture tạo bằng `OffscreenRenderer::create_texture_blocking`. Test của ví dụ không có bộ vẽ nên dùng
  `ImageSource::placeholder` cùng cỡ: chỉ lần chạy có bộ vẽ mới kiểm texture.
- `dock-groups`: ba nhóm tab, một vạch dọc và một vạch ngang.

Hàm dựng của mỗi cảnh nay nhận `&ImageSource` (chỉ `image-fits` dùng).

Mã sinh ảnh ở commit `73167e8`, home1, adapter `llvmpipe (LLVM 20.1.2, 256 bits)` (các lượt ghi ở trên dùng LLVM 15.0.7):

- `--check`: 44/44 ảnh giống byte và cùng `verified_state`; tổng 555 712 byte PNG.
- **34/34 ảnh của các cảnh cũ giống byte** (so sha256 và `verified_state`) với bộ vẽ cùng ngày, cùng adapter từ `8e580d9`, tức
  trước thay đổi này.
- Đã mở xem cả 10 ảnh mới: đủ widget, không chữ nào bị cắt. Bản thử đầu của `dock-groups` đặt nhóm hai tab ở cột phải nên
  tab thứ hai bị cắt; nay nhóm đó chiếm cả hàng trên.
- Giới hạn: `table-sorted`, `image-fits` và `dock-groups` không có sự kiện nào để kiểm nên `verified_state` của chúng là `idle`, và
  `text_area-wrapped` chỉ kiểm focus. Mất hàng đang chọn, dấu sắp hay xuống dòng thì phải xem ảnh mới biết.
- `Canvas` và `VirtualList` không có cảnh riêng; `SKIPPED` ghi lý do.

## Phát hiện (chưa sửa, ngoài phạm vi WP)

- **Chữ cuối hàng của `list` bị cắt với phông thật.** `RowGeometry::compute` (`src/widgets/list.rs`) giữ chỗ cho
  `ListItem::trailing` bằng `tabs::nominal` (đo giả 0,5 em/ký tự; chú thích ở `src/widgets/tabs.rs`: paint chưa có số đo
  chữ thật). Với Be Vietnam Pro, "2m" rộng 1,544 em nhưng chỉ được 1,0 em, nên chữ "m" bị cắt (ảnh thử đầu tiên cho thấy
  "2r"). Cảnh dùng "(12)" (1,914 em, vừa 2,0 em giữ chỗ). Cần paint có số đo chữ thật.
- **Không có phông đơn cách đi kèm**: `TextRole::Mono` sẽ hiện bằng Be Vietnam Pro, nên các cảnh không dùng nó.
- Nhấn nút bằng chuột cũng đưa focus vào nút (hành vi hiện tại của `dispatch`), nên ảnh `button-pressed` có cả vòng focus.
