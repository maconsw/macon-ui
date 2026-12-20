# U-ALLOC: giảm cấp phát mỗi khung khi vẽ lại cây lớn (kế hoạch, bước 0)

Issue macon-ui #56 (nợ để lại của PR #55, U-VIRTUAL-LIST V1). Tài liệu này là **kế hoạch cài đặt**: bước 0 không có mã sản phẩm,
không chạy phép đo nào. Gốc: `origin/main` = `48725cb`. Engine ghim `b77f1d0` (`Cargo.toml:13`), **không đổi** trong WP.

Không đổi `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`, ADR; không thêm phụ thuộc; không thêm mục `pub`
(mọi `pub` mới là câu hỏi cho chủ dự án, mục 7). Quy ước số: "suy ra từ mã" kèm tệp:dòng là số đếm từ mã nguồn, chưa ai chạy;
"chưa đo: cần home1" là số phải đo ở bước b0 hay b5 (mục 6). Số đo đã có thì trích kèm nguồn.

## 0. Tóm tắt

- **`Flat paint` không đi qua đường dựng lại.** Cảnh này là `RedrawRequested` không đánh dấu dựng lại (`tests/bench_rebuild.rs:9`,
  `:121-123`): `redraw` không gọi `view`, `reconcile` hay layout (`app.rs:1788-1813`), chỉ vẽ và `draw`. "Bố cục heap mà lần dựng để
  lại" (#56) là **bối cảnh**; cấp phát mỗi khung của chính cảnh này đều nằm trên **đường vẽ**.
- Một khung `Flat paint` cấp phát **10.003 lần** (suy ra từ mã, mục 1.2), khớp đúng số `ptrace` đã đo ở uvlist-padfix
  (`changes/U-VIRTUAL-LIST.md:313`): 9.999 chuỗi chữ (một `String` cho mỗi `TextPrimitive`) và 4 bộ chứa. Ngoài ra khoảng 36 lần
  `realloc` (suy ra) vì ba `Vec` lớn mọc từ rỗng mỗi khung: bộ gom của `Painter`, `DisplayList` đích, ngăn xếp duyệt.
- **Giả thuyết cho ~790 lỗi trang mỗi khung** (chưa đo: cần home1): hai bộ đệm lệnh vẽ mới mỗi khung, mỗi cái
  16.384 × `size_of::<Primitive>()` ≈ 1,6–2,1 MB, cộng lại 800–1.050 trang 4 KiB. Bản đã đo: đặt cố định ngưỡng `mmap`/`trim` của glibc
  thì lỗi trang gần như hết và p50 từ ~3,5 xuống ~2,5 ms (`changes/U-VIRTUAL-LIST.md:321-322`).
- **Phần của engine**: chuỗi chữ là `pub text: String` của `TextPrimitive` (engine); `DisplayList` không có `with_capacity`;
  `UiHost::draw` nhận danh sách theo giá trị (`host.rs:66`). cosmic-text **không chạy** trong bench này (`FakeHost`, đường vẽ không
  dàn chữ). macon-ui không đổi engine; phần nào cần engine là điều kiện, PR riêng, hỏi chủ dự án.
- **Thiết kế chọn** (mục 2): `Painter` ghi **thẳng** vào `DisplayList` đích (bỏ bộ gom trung gian và lượt chép lại ở `finish`),
  và duyệt cây bằng ngăn xếp **theo độ sâu** (mỗi tầng một iterator con) thay cho ngăn xếp theo bề rộng. Không `pub` mới, không trạng
  thái giữ qua khung, không đổi engine. Số lần `malloc` gần như không đổi (10.003 → 10.001: chuỗi chữ là của engine), nhưng bỏ một
  bộ đệm 1,6–2,1 MB, ngăn xếp 0,4–0,5 MB, khoảng 24 lần `realloc` và một lượt chép 15.000 lệnh.
- **Ngân sách** (mục 3): đếm cấp phát tất định (bộ cấp phát đếm trong một tệp test tích hợp, sản phẩm không đổi) làm cổng; lỗi trang
  mỗi khung ≤ 0,6 lần `main`; ms theo quy tắc vòng sạch + ABBA đăng ký trước, "chưa đủ dữ liệu" không phải đạt.
- **Bất biến** (mục 4): danh sách vẽ giống hệt từng phần tử (oracle là bản chép nguyên `Painter` hai pha và lượt duyệt cũ, chỉ có
  khi `cfg(test)`), 37 golden không đổi, A/B với `main` trên mọi cảnh bench.
- Bước: b0 dò/đo + kit, b1 test đỏ + oracle, b2 `Painter`, b3 duyệt, b4 đột biến, b5 đo; b6 (engine) chỉ khi chủ dự án duyệt.

## 1. Hiện trạng thật

### 1.1 Cảnh đo

`tests/bench_rebuild.rs` (chỉ dùng API công khai, nên chạy được trên `c5fa91e`, `main` và nhánh):

- `Shape::Flat` (`:68-83`): một `Stack` có `N − 1 = 9.999` lá, `i` chẵn là `label(format!("mục {i}"))` (5.000 nhãn), `i` lẻ là
  `button(format!("Nút {i}"), Tick)` (4.999 nút). `Stack` chồng các con lên nhau (`layouts.rs:411`, `:836`), nên mọi lá nằm trong cửa
  sổ 1280 × 800 và đều vẽ.
- Ba loại khung (`:8-11`): `paint` (không dựng lại), `rebuild_same` (`Tick`: `view` trả cây giống hệt), `rebuild_churn` (thêm/bớt bốn
  nhãn ở giữa). Thời gian đo chỉ quanh `app.handle(RedrawRequested)` (`:121-123`); `host.take_draw()` (huỷ danh sách vẽ: 9.999 lần
  `free` chuỗi và một `Vec` lớn) nằm **ngoài** khoảng đo nhưng để lại heap cho khung sau.
- Đường của một khung `paint` (`app.rs:1780-1869`): `begin_frame_bits`; không `rebuild`/`relayout`; `take_virtual_calls`,
  `commit_hover`; `measure_list_rows` (cây không có hàng danh sách: trả ngay, `app.rs:1981-1984`); `compute_text_frames` (không có ô
  nhập); `seal_invalidation`; `paint_tree` → `paint_frames` (`paint.rs:185-194`); `list_or_empty`; `commit_text_frames`;
  `frame_committed`; `host.draw(list)` (`app.rs:1860`, theo giá trị); `settle`.

### 1.2 Cấp phát của một khung `Flat paint` (suy ra từ mã)

Số lệnh vẽ: nền gốc 1 (`paint.rs:227-232`) + mỗi nhãn 1 chữ (`label.rs:18`; nhãn không có nền nên `paint_surface` không phát gì) + mỗi
nút 1 hình (`Secondary`: nền và viền `Outline`, `button.rs:58-63`) và 1 chữ (`button.rs:100-105`) = 1 + 5.000 + 2 × 4.999 = **14.999**.

| # | Nơi | Cái gì | Số lần mỗi khung | Cỡ | Của ai |
|---|---|---|---:|---|---|
| A1 | `label.rs:18`, `button.rs:100-105` → `TextPrimitive::new(origin, text: impl Into<String>, …)` (engine `display_list.rs:305-308`, trường `pub text: String` `:292`, rev `b77f1d0`) | một `String` chép từ `&str` của phần tử | **9.999** `malloc` | 8–11 byte chữ, khối nhỏ nhất của bộ cấp phát | macon-ui gọi; kiểu là của engine |
| A2 | `painter.rs:248` `vec![primitive]` | `Vec<Primitive>` của đoạn clip duy nhất (cả cây cùng clip `None`) | 1 `malloc` + ~12 `realloc` (dung lượng 1 → 4 → … → 16.384) | 16.384 × P | macon-ui |
| A3 | `painter.rs:170`, `:186`, `:248` | `Vec` các đoạn `(Option<Rect>, Vec<Primitive>)` | 1 `malloc` | nhỏ | macon-ui |
| A4 | `painter.rs:323-330` (`finish`) | `DisplayList::new()` rồi 14.999 lần `push`: `Vec` bên trong `DisplayList` (engine `display_list.rs:632-640`, `:726-737`); mỗi lệnh bị **chuyển lần hai**; A2 được giải phóng cuối `finish` | 1 `malloc` + ~12 `realloc` | 16.384 × P | macon-ui gọi; engine không có `with_capacity`/`reserve` (`display_list.rs:715-934`) |
| A5 | `paint.rs:238` `vec![Step::Node(root, …)]`, `:365-367` | ngăn xếp duyệt theo bề rộng: gốc đẩy cả 9.999 con một lúc | 1 `malloc` + ~12 `realloc` | 16.384 × `size_of::<Step>()` (ước 24–32 byte: 0,4–0,5 MB) | macon-ui |
| — | `paint.rs:221` `TabFrames::default()` (`Vec` rỗng, `tabs.rs:929-941`), `PaintInput`, `NodeCtx`, `style_for` (`TextStyle` gồm số và `FontFamily: Copy`, engine `text/font.rs:44-55`), `RectPrimitive` (trường `Arc` là `None`), `spans: Vec::new()` | không cấp phát | 0 | | |

Tổng: **10.003 `malloc`** (A1 + A2 + A3 + A4 + A5). Con số này bằng đúng số `ptrace` của uvlist-padfix ("số lần cấp phát như nhau
(10.003)", `changes/U-VIRTUAL-LIST.md:313`), nên phần còn lại của `redraw` (bit, hover, khung chữ, `settle`) không cấp phát ở cảnh này.
`realloc`: khoảng 36 (suy ra theo luật mọc gấp đôi của `Vec`; chưa đo: cần home1).

P = `size_of::<Primitive>()` (chưa đo: cần home1, b0 in ra). Ước từ trường: `TextPrimitive` = `Point` 8 + `String` 24 + `Color` 16 +
`TextStyle` (~16–24) + `Vec<Span>` 24 ≈ 90–100 byte; `RectPrimitive` (`display_list.rs:137-160`) ≈ 80–90 byte; cộng thẻ: P ≈ 100–130 byte.
Mỗi bộ đệm A2, A4 ≈ 1,6–2,1 MB; hai cái ≈ 3,3–4,3 MB.

Thời gian: uvlist-padfix đếm từng lệnh một khung (`ptrace`): phần `malloc`, `realloc`, `memcpy` của libc là 3,6–4,5 triệu lệnh mỗi khung
(`changes/U-VIRTUAL-LIST.md:313`), khoảng 360–450 lệnh mỗi lá. Phần A1 (9.999 lần `malloc` + chép chuỗi) và phần mọc/chép của A2, A4,
A5 đều nằm trong đó; tỉ lệ giữa chúng chưa đo (b0).

### 1.3 Nguồn của khoảng 790 lỗi trang mỗi khung

Đã đo (uvlist-padfix, `changes/U-VIRTUAL-LIST.md:319-323`): khoảng 790 lỗi trang mỗi khung ở **mọi** bản; đặt cố định ngưỡng `mmap` và
`trim` của glibc thì lỗi trang gần như hết, p50 từ ~3,5 xuống ~2,5 ms (gần 30 % khung là chi phí bộ nhớ); chưa kiểm vì sao bố cục này
chậm hơn bố cục kia, và phần của riêng `paint_frames`.

Giả thuyết (chưa đo: cần home1; phân xử ở b0):

| | Giả thuyết | Ước lượng | Của ai |
|---|---|---|---|
| H1 | A2 và A4 là khối lớn hơn ngưỡng `mmap` (mặc định 128 KiB, glibc nâng động) hay nằm ở đỉnh heap bị `trim` khi giải phóng, nên mỗi khung chạm trang mới | 3,3–4,3 MB ≈ 800–1.050 trang | macon-ui (A2 là bộ gom trung gian); A4 thì engine giữ quyền sở hữu sau `draw` |
| H2 | 9.999 chuỗi nhỏ (khoảng 0,3 MB) nằm ở đỉnh heap; `take_draw` giải phóng cả loạt, đỉnh heap bị `trim`, khung sau mọc lại | ≈ 80 trang | kiểu chuỗi của engine |
| H3 | ngăn xếp A5 | 0,4–0,5 MB ≈ 100–120 trang | macon-ui |

H1 + H3 cho cùng cỡ với con số quan sát; nếu b0 cho thấy H2 chiếm phần lớn thì thiết kế mục 2 không đạt ngân sách lỗi trang, và kế
hoạch dừng ở b0 để báo PM (mục 6, cổng của b0).

Phần của engine và cosmic-text trong bench này: chỉ là **kiểu** (`String` trong `TextPrimitive`, `Vec` trong `DisplayList`), mã chạy là
`push` và hàm dựng (inline). `FakeHost::draw` chỉ cất danh sách (`testing/host.rs:373-376`); không có dàn chữ, không cosmic-text. Ở cửa
sổ thật, bộ vẽ của engine còn cấp phát riêng (dàn chữ, cache glyph): ngoài phạm vi, việc của engine.

### 1.4 Đường dựng lại (`rebuild_same`, `rebuild_churn`)

Kiểm kê bằng đọc mã (suy ra từ mã, chưa đếm; b0 đếm bằng `bench_alloc`), cây `Flat`, khung `rebuild_same` ở trạng thái ổn định, **không
kể** phần vẽ (1.2) và phần `view` của app (9.999 `format!` và `Vec` con là mã của app, không phải macon-ui). N = 10.000 widget.

**`WidgetId` cấp phát mỗi lần chép.** `WidgetId { path: Vec<Segment> }` dẫn xuất `Clone` (`id.rs:51-54`); id con luôn cấp phát `Vec` mới
và chép cả đường (`id.rs:86-91`). Ở cây `Flat` mỗi id là một khối nhỏ.

| Nhóm | Nơi | Cấp phát mỗi khung | Giữ qua khung? |
|---|---|---|---|
| id khi giải cây | `ResolvedTree::resolve` (`app.rs:2123` → `runtime.rs:130-134`, `id.rs:87`) | N − 1 id; `widgets`, `parents` mọc từ rỗng (~14 `realloc` mỗi cái, `runtime.rs:161-168`) | không |
| áp (`apply`) | hai `Preorder` (`runtime.rs:579-580`) | 2 × (1 + 1 `realloc`); bộ đệm `scratch_*`, `order`, bảng `index` được lấy ra rồi trả lại (`runtime.rs:585-607`) | phần lớn **có** |
| phân loại, bit, `Lives`, `ReconcileReport` | `invalidation.rs:906-959`, `runtime.rs:573`, `:732-830`, `app.rs:571-578` | 0 ở cây này | — |
| layout | `layouts.rs:954-972` (`flat`, `stack`, `children`, `items`), `:1005-1262` (12 `Vec` tạm: `own`, `measured`, `nat`, `w`, `h`, `x`, `y`, `rects`, ...), `:1263` `Vec<LayoutNode>` | ~16 `Vec` lớn mới (vài chục `realloc`), N id chép vào `LayoutNode` (`layouts.rs:1317`), bảng băm `WidgetId → usize` với N khoá chép (`layouts.rs:272-276`) | không |
| chỉ mục input | `InputIndex::build` (`dispatch.rs:565`) gọi `resolve_elements` (`runtime.rs:93-97`): **duyệt và dựng id lần hai**; `nodes`, `voids`, `kids`, `ordinals` (`dispatch.rs:568-580`); `focus_order` ~N/2 id (`:719-725`); `by_id` bảng băm N khoá chép (`:733-737`) | ~2,5N id, ~7 bộ chứa | không |
| huỷ khung cũ | `app.rs:2159` (`retired` cũ), `:2163` (`LayoutTree` cũ), `:2164` (cây cũ), cuối `rebuild` (`ResolvedTree`) | ~5,5N lần `free` | — |

Ước tổng: khoảng **5,5N ≈ 55.000 khối id** và khoảng 110 bộ chứa mới mỗi khung `rebuild_same` (gấp hơn năm lần phần vẽ). Mỗi widget sống
giữ khoảng bảy bản chép của cùng đường id (`ResolvedTree`, `LayoutNode`, khoá bảng của `LayoutTree`, `InputNode`, `by_id`, `Node` của
runtime, khoá `index` của runtime). Hướng giảm, **chưa cam kết** (Q7): `InputIndex::build` nhận `ResolvedTree` sẵn có thay vì giải lại
(bỏ N id và ~17 bộ chứa); `WidgetId` giữ đường trong `Arc<[Segment]>` (trường `path` là riêng nên không đổi API công khai, nhưng đổi chi
phí băm và so sánh: cần đo); giữ bộ đệm tạm của layout qua khung. Phần dựng lại không thuộc `Flat paint`, nên không nằm trong ngân sách
mục 3; nó là đầu vào cho giai đoạn 2 sau b5.

### 1.5 Điều đã thử ở U-VIRTUAL-LIST và bài học

- `kind_padding` tách khỏi `kind_layout`: chậm hơn (+1,66 % so B), bỏ. `Lives::of` nhận id của report thay vì chép (`8fc8847`): `Flat
  paint` +2,64 %, `Keyed paint` +4,39 % dù mã máy các hàm vẽ giống hệt; hoàn nguyên (`changes/U-VIRTUAL-LIST.md:325-347`).
- Bản thử H (chỉ giữ `ReconcileReport` sống lâu hơn) đổi `Flat paint` −2,59 % mà không đổi một lệnh vẽ nào.

Bài học cho WP này: **một thay đổi chỉ dời bố cục heap không phải bản sửa**, kể cả khi số ms đẹp. U-ALLOC chỉ nhận thay đổi làm **giảm
việc** đếm được tất định (số lần cấp phát, `realloc`, byte xin, byte sống lớn nhất, số lần chép lệnh), và đo ms để kiểm không hồi quy
theo quy tắc đăng ký trước, không để chọn bản.

## 2. Phương án

| # | Phương án | Bỏ được gì ở `Flat paint` | Giá | Kết luận |
|---|---|---|---|---|
| P1 | Bộ đệm giữ qua khung trong `UiApp` (`clear()` thay vì `Vec` mới) cho bộ gom của `Painter` và ngăn xếp | `realloc` và lỗi trang của A2, A5 sau khung đầu | giữ thường trực ~2 MB mỗi app; vẫn chép mọi lệnh lần hai ở `finish`; ngăn xếp chứa `&Element` (thời gian sống theo cây) nên muốn giữ qua khung phải `unsafe` hay mẹo `collect` tại chỗ không được bảo đảm; `DisplayList` đích (A4) vẫn mới mỗi khung vì host nhận theo giá trị | **loại**: P2 bỏ hẳn A2 thay vì giữ nó, không có trạng thái qua khung |
| P2 | `Painter` ghi thẳng vào `DisplayList` đích; duyệt theo độ sâu | A2, A3 (bộ gom và lượt chép ở `finish`), gần hết A5 | sửa `painter.rs`, `paint.rs` (`pub(crate)`); phải giữ nguyên thứ tự lỗi và luật gộp clip (mục 2.1) | **chọn** |
| P3 | `Arc<str>`/`Cow` cho chuỗi bất biến | 9.999 `malloc` (A1) | đổi kiểu trường `pub text: String` của engine (phá API engine), và muốn không chép thì `ElementKind::Label { text }`, `Button { label }` của macon-ui phải giữ `Arc<str>` (đổi API công khai `components`); hai repo, hai lần phá API | **loại khỏi WP**; câu hỏi Q1 (engine) |
| P4 | Bỏ sao chép khi nhãn không đổi: giữ lệnh vẽ qua khung (engine đã có `SegmentPrimitive` với nội dung `Arc<DisplayList>`, `display_list.rs:433-525`) | A1 cho nút không đổi | đây là U-P1 "cache DisplayList theo subtree" của lộ trình (`pm/macon-engine/plans/MACON-INCREMENTAL-RENDERING.md:34`), cần cờ bẩn của U-R3 (bit hiện chưa dùng để bỏ việc, `changes/U-R2.md:8`); đổi **hình** của danh sách vẽ (thêm segment: 37 golden đổi, bộ vẽ đi đường segment và damage), đụng trần độ sâu `MAX_SEGMENT_DEPTH` với canvas, giữ bộ nhớ theo cỡ cây | **loại**: thuộc U-R3/U-P1 |
| P5 | Bộ cấp phát khung (arena, bump) | về lý thuyết cả A1–A5 | cần crate mới (`Cargo.toml` cấm đổi) hay `allocator_api` (chưa ổn định); kiểu của engine (`String`, `Vec`) dùng bộ cấp phát toàn cục; thư viện không được đặt `#[global_allocator]` hay gọi `mallopt` thay ứng dụng (cả tiến trình, FFI, `unsafe`) | **loại** |
| P6 | Engine thêm `DisplayList::with_capacity`/`reserve` (thêm, không phá) | ~12 `realloc` và lượt chép khi mọc của A4; một khối duy nhất | PR engine + bump rev ở macon-ui (đổi `Cargo.lock`) | **không làm trong WP**; điều kiện b6, câu hỏi Q2, chỉ khi b5 cho thấy A4 còn đáng kể |

### 2.1 Thiết kế chọn: P2

**(a) `Painter` ghi thẳng.** Thay `segments: Vec<(Option<Rect>, Vec<Primitive>)>` (`painter.rs:170`) bằng:

- `out: DisplayList`: danh sách đích (cấp trên cùng);
- nhóm đang mở `run: Option<Run>` với `Run { clip: Option<Rect>, content: DisplayList }` (nội dung chỉ dùng khi clip là `Some` có diện tích);
- `deferred: Option<PaintError>`: lỗi dựng nhóm clip **đầu tiên**, trả ở `finish`.

Luật, chép đúng luật hiện hành của `push` + `finish` (`painter.rs:240-250`, `:323-344`):

1. `push(p)`: nếu có nhóm mở và `run.clip == self.clip` (**cùng** phép `==` trên `Option<Rect>` như `:247`, nên clip có NaN luôn mở
   nhóm mới như hiện nay) thì thêm vào nhóm; không thì đóng nhóm đang mở (bước 3) rồi mở nhóm mới với `self.clip`.
2. Đích của một lệnh: clip `None` → `out.push(p)` ngay; clip `Some(c)` có diện tích (`c.size.width > 0.0 && c.size.height > 0.0`, đúng
   biểu thức `:332`) → `run.content.push(p)`; clip `Some` không diện tích → bỏ lệnh (như `continue` ở `:333`).
3. Đóng nhóm `Some(c)` có diện tích: `ClipGroup::new(ClipShape::Rect(c), content)`; được thì `out.push_clip(group)`; lỗi thì ghi vào
   `deferred` nếu chưa có lỗi nào (lỗi đầu tiên theo thứ tự nhóm, như vòng `for` của `finish` trả lỗi đầu tiên).
4. `clip_group(group)` (canvas) giữ nguyên: `set_clip(None)` rồi `push`, nên nhóm đang mở được đóng trước, đúng thứ tự.
5. `finish()`: đóng nhóm đang mở; có `deferred` thì `Err`, không thì `Ok(out)`.

Thứ tự lỗi giữ nguyên: lỗi trong lúc duyệt (`canvas::paint` trả `NotReconciled` hay `Clip` qua `?`, `paint.rs:303`,
`canvas.rs:169`, `:188`) vẫn thoát ngay và thắng mọi lỗi hoãn, như hiện nay (`finish` khi đó không chạy). Khi duyệt xong mà có lỗi hoãn,
`canvas_life().retain(...)` (`paint.rs:376-378`) vẫn chạy trước, như hiện nay (`paint_into` xong rồi mới `finish`). Vết vẽ
(`cfg(test)`, `painter.rs:241-245`) ghi trước khi định tuyến lệnh, không đổi.

Hệ quả tất định: cùng các lệnh, cùng thứ tự, được `push` vào cùng các `DisplayList` (đích hay nội dung nhóm) như hiện nay, nên `depth` và
`too_deep` (trường riêng của `DisplayList`, `display_list.rs:632-640`) cũng giống. Mỗi lệnh được chuyển một lần thay vì hai.

**(b) Duyệt theo độ sâu.** Thay `Vec<Step>` theo bề rộng (`paint.rs:238`, `:365-367`) bằng ngăn xếp tầng
`Vec<Level { children: std::slice::Iter<'e, Element<Msg>>, backdrop: SurfaceRole, scrollbar: Option<ScrollbarStep> }>`. Gốc là tầng
`slice::from_ref(root)`. Vòng lặp: lấy con kế của tầng trên cùng, vẽ nó như hiện nay (`index` tăng một), rồi đẩy tầng các con của nó
(nền `child_backdrop`, thanh cuộn của nó nếu có); tầng hết con thì bỏ ra và vẽ thanh cuộn của nó. Thứ tự phát giống hệt: hiện nay thanh
cuộn được đẩy **trước** các con nên lấy ra **sau** mọi hậu duệ (`paint.rs:236-237`); nút không khớp tag hay không thấy vẫn duyệt con với
nền của cha và không có thanh cuộn (`:258-259`, `:364-367`). Ngăn xếp dài bằng độ sâu cây (cây `Flat`: 2) thay vì số anh em chờ (9.999).

**(c) Không làm.** Không giữ bộ đệm qua khung, không thêm trường vào `UiApp`, không đổi chữ ký `paint`/`PaintInput`/`UiHost`, không đổi
widget nào (`label.rs`, `button.rs` không đổi).

**Kỳ vọng** (suy ra từ mã; ngân sách đo ở mục 3): `malloc` 10.003 → 10.001 (A1 + `Vec` của `out` + ngăn xếp tầng); `realloc` ~36 → ~12;
byte sống lớn nhất trong khung giảm một bộ đệm 16.384 × P và ngăn xếp 16.384 × `size_of::<Step>()`; lỗi trang giảm khoảng một nửa nếu H1
đúng. Thời gian: không hứa con số; tối đa lấy lại phần lỗi trang và lượt chép của A2 (≤ 30 % khung theo uvlist-padfix), tối thiểu là
không hồi quy.

## 3. Ngân sách đo được

### 3.1 Đếm cấp phát (tất định, không đổi sản phẩm)

Bộ cấp phát đếm đặt trong **một tệp test tích hợp** (mỗi tệp `tests/*.rs` là một crate riêng, nên `#[global_allocator]` của nó không
chạm thư viện hay tệp test khác):

- `struct Counting;` bọc `std::alloc::System`, đếm `alloc`, `alloc_zeroed`, `realloc`, `dealloc`, tổng byte xin, byte đang sống và
  đỉnh byte sống. Bộ đếm là `thread_local!` khởi tạo `const` kiểu `Cell<u64>` (không cấp phát khi truy cập), chỉ đếm khi cờ của luồng bật
  (guard `count(|| app.handle(...))`), nên luồng khác của bộ chạy test không làm lệch số.
- Tệp `tests/alloc_budget.rs` (b1): test **thường** (không `ignore`, chạy cả CI Ubuntu và Windows), cây `Flat` nhỏ (N = 1.000), assert
  theo công thức của N, không theo số tuyệt đối; tệp `tests/bench_alloc.rs` (b0): bench `ignore`, in số của mọi cảnh ở N = 10.000, chỉ
  dùng API công khai nên chạy được trên `main` và `c5fa91e` (A/B).
- Lỗi trang: `minflt` (trường 10) của `/proc/thread-self/stat` trước và sau mỗi khung, chỉ Linux (nơi khác in "không hỗ trợ"); không
  thêm phụ thuộc (`libc` không phải phụ thuộc trực tiếp của crate).

Ngân sách tất định (cổng merge của b2–b3, chốt bằng test; T = số `TextPrimitive` trong danh sách vẽ của khung, đếm từ chính danh sách):

| Khoá | Cảnh | `main` (suy ra) | Ngân sách |
|---|---|---|---|
| `alloc` | `Flat paint`, một khung | T + 4 | ≤ T + 2 |
| `realloc` | `Flat paint`, một khung | ≈ 3 × ⌈log₂ lệnh⌉ | ≤ ⌈log₂(số lệnh)⌉ + 2 |
| `peak` | `Flat paint`, đỉnh byte sống trong khung trừ lúc bắt đầu | chưa đo: cần home1 | ≤ 0,6 × `main` (số tuyệt đối chốt ở b0 trước khi viết mã b2) |
| `alloc`, `peak` | mọi cảnh khác của `bench_alloc` | chưa đo: cần home1 | không lớn hơn `main` |

### 3.2 Lỗi trang

`bench_alloc`, N = 10.000, release, `taskset -c 5`, ba tiến trình mỗi bản, 100 khung đo sau 10 khung khởi động; đại lượng là trung vị
`minflt` mỗi khung của tiến trình. **Đạt** khi cả ba tiến trình của B ≤ 0,6 × trung vị ba tiến trình của A (`main`) ở `Flat paint`, và ở
mọi cảnh khác B ≤ 1,05 × A. **Không đạt** khi trung vị ba tiến trình của B > 0,6 × A ở `Flat paint`. Còn lại: chưa đủ dữ liệu.

### 3.3 Thời gian khung: quy tắc kết luận, đăng ký trước khi đo

Mục này đăng ký **ngay ở bước 0**, trước mọi lần chạy; b0 chỉ được thêm chi tiết cách chạy, không đổi ngưỡng. Kết hợp quy tắc phần 2
của U-VIRTUAL-LIST (`changes/U-VIRTUAL-LIST.md:9-20`) và WP-MSAA 7.3 (`macon-engine/changes/WP-MSAA.md:731-784`):

- **Bản**: A = `main` ở SHA ghi khi đăng ký lượt đo (b5), B = cây cuối của WP. Thêm C = `c5fa91e` **chỉ** cho `Flat paint` để trả lời
  #56. Mỗi bản một bản sao `git archive` vào thư mục mới rỗng, một target, biên dịch trước vòng đầu.
- **Bench**: `rebuild_frame_bench` (`bench_rebuild.rs`), `bench_list_frames`: 9 ca bắt buộc như `REQUIRED` của
  `changes/U-VIRTUAL-LIST/measure.py:21`. Mỗi bench một tiến trình: `taskset -c 5 cargo test --release --locked -p macon-ui --test
  <tệp> -- --ignored --nocapture --test-threads=1 <bench>`.
- **home1 chạy MỘT MÌNH**: PM xác nhận không agent nào khác dùng home1 trong cửa sổ đo; trước mỗi lần chạy chờ loadavg 1 phút < 0,30
  (tối đa 30 phút, quá thì dừng lượt); nghỉ 1,2 lần thời gian chạy.
- **Vòng** = `A1 B1 B2 A2` (ABBA); vòng chẵn đảo thành `B1 A1 A2 B2`, và kit kiểm thứ tự đảo thật sự có trong log (bài học WP-PATH b9).
- **Vòng sạch**: (i) `NOISE = 0,03`: hai lần chạy cùng bản trong vòng chênh p50 ≤ 3 % ở các ca canh (`Flat rebuild_same`,
  `Keyed rebuild_same`, `list scroll`, `list rebuild_labels`, như `WATCH` của `measure.py:20`) và ở `Flat paint`; (ii) `LOAD = 1,0`:
  không mẫu loadavg nào ≥ 1,0 **và** `tải_ngoài` < 1,0, với `tải_ngoài = (Δbusy của /proc/stat − ΔCPU của cây tiến trình bench) / Δt`
  theo WP-MSAA 7.3. Thước đo `tải_ngoài` được kiểm trước khi dùng: máy rảnh ⇒ gần 0; thêm một tiến trình bận một lõi ⇒ khoảng 1; thêm hai
  ⇒ khoảng 2 và vòng bị loại. Không đạt thì không dùng, và vòng sạch chỉ xét (i) cùng loadavg.
- **Giá trị** của bản trong vòng: trung bình hai lần chạy. Chênh của vòng: `mean(B1, B2) / mean(A1, A2) − 1`. Khoảng ≥ 95 % của trung vị
  qua các vòng sạch: thống kê thứ tự như `measure.py` (`interval`).
- **Hai lượt độc lập**, mỗi lượt đo tới khi có ≥ 12 vòng sạch hay hết **4 giờ** (không kể biên dịch); số lượt định trước là hai. Chỉ lượt
  hỏng dữ liệu (kit từ chối log) được chạy lại; mọi lượt đều báo.
- Một lượt **đủ phân giải** cho một ca khi có ≥ 12 vòng sạch và khoảng ≥ 95 % của trung vị nằm trong ±2 điểm quanh trung vị.

Kết luận cho từng ca, xét từ trên xuống:

| Kết luận | Điều kiện |
|---|---|
| **KHÔNG ĐẠT** | cả hai lượt đủ phân giải và cả hai trung vị B so A > +2 %; hoặc cả hai lượt có ≥ 12 vòng sạch và trung vị > +2 % lẫn lớn hơn chênh cùng bản lớn nhất trong lượt |
| **ĐẠT** | cả hai lượt đủ phân giải và cả hai trung vị ≤ +2 % |
| **CHƯA ĐỦ DỮ LIỆU** | mọi trường hợp còn lại; **không** phải đạt |

- Kết luận chung của WP về thời gian là mức xấu nhất trong 9 ca.
- **Mục tiêu của #56** (báo riêng, cùng cách tính): `Flat paint` B so C (`c5fa91e`) ≤ +2 %, ba kết luận như trên. **Cải thiện** `Flat
  paint` B so A chỉ được ghi là "chứng minh" khi cả hai lượt đủ phân giải và cả hai cận trên của khoảng < 0; không thì chỉ báo số.
- Không vòng nào bị bỏ sau khi đo, ngưỡng không nới, không chạy lại để lấy số đẹp hơn, không sửa mã rồi đo lại theo số thấy được (bài
  học uvlist-padfix: chọn bản theo ms là chọn bố cục heap).
- "Chưa đủ dữ liệu" ở thời gian: merge chỉ bằng bằng chứng tất định (3.1, 3.2, mục 4) **và** PM duyệt rõ, ghi nợ đo lại vào issue.

### 3.4 Kit đo: kiểm dữ liệu ngay từ đầu (bài học WP-PATH b9)

WP-PATH b9 cần bốn vòng Codex vì parser nhận log thiếu dữ liệu và ca lỗi vẫn ra ĐẠT, không đối chiếu chéo, không kiểm thứ tự đảo đã
đăng ký, định danh lượt so chuỗi thô, không kiểm SHA/cấu hình/phiên bản kit giữa các log, và `prepare.sh` có `rm -rf`
(`pm/macon-engine/STATUS.md:1205-1222`). Kit của U-ALLOC (`changes/U-ALLOC/`, tái dùng `changes/U-VIRTUAL-LIST/measure.sh`,
`measure.py`, `test_measure.py`, `mutate.py`, `test_mutate.py` làm điểm xuất phát) có ngay ở b0, **trước** lần đo đầu:

1. **Bảng khoá**: mỗi khoá `(lượt, vòng, nhãn, tiến trình, ca, đại lượng)` bắt buộc có đúng một lần; số được đọc kiểu số (không so chuỗi),
   có đơn vị; khoá thiếu, thừa, trùng, không phải số, NaN, âm: log bị từ chối (mã thoát 2), không bao giờ thành kết luận.
2. **Ràng buộc chéo**: p50 ≤ p95 ≤ p99; số mẫu = 100, N = 10.000 như bench in; SHA của mỗi nhãn giống nhau qua mọi log của lượt và khớp SHA
   đăng ký; băm của kit ghi ở đầu log và giống nhau; thứ tự ABBA/BAAB đảo đúng theo số vòng; mỗi lần chạy có tải trước/sau và
   `tải_ngoài`; ở `bench_alloc`: `alloc` = T + hằng số của bản (A: 4, B: 2) ở `Flat paint`, `minflt` là số nguyên không âm.
3. **Mô hình tham chiếu ngẫu nhiên**: một cài đặt độc lập, ngắn của quy tắc 3.3 tính kết luận từ dữ liệu sinh ngẫu nhiên (≥ 300 bộ log
   mỗi nhánh kết luận); parser phải cho cùng kết luận ở mọi bộ.
4. **Đột biến hoá trường**: ≥ 2.000 biến đổi tự động của log hợp lệ (xoá dòng, nhân đôi, đổi nhãn, đổi đơn vị, đổi SHA, chèn NaN, đảo thứ
   tự, cắt cụt). Định luật: parser **từ chối** hoặc kết luận **không bao giờ tốt lên** so với log gốc.
5. Script không có lệnh xoá đệ quy; bản sao `git archive` vào thư mục mới tạo bằng `mktemp -d`; từ chối symlink trong archive.

## 4. Tính bất biến

Kết quả vẽ không đổi **từng phần tử**. Oracle:

- **O1, bản chép cũ** (b1): `Painter` hai pha và `paint_into` theo bề rộng của `main` chép nguyên vào một module con `#[cfg(test)]` của
  `painter.rs`/`paint.rs` (không module cấp cao mới, `check_boundaries.py` không đổi; như `rebuild_by_clone` làm oracle của `rebuild`,
  `app.rs:2181-2241`). So bản mới với bản chép: `DisplayList` bằng `==` **và** `format!("{:?}")` bằng nhau (`Debug` dẫn xuất in cả
  `depth`, `too_deep`, trường riêng mà `==` bỏ qua), `TabFrames` bằng nhau, lỗi bằng nhau (`PaintError: PartialEq`), nhật ký lời gọi
  painter của canvas bằng nhau, tập đời canvas còn giữ sau `retain` bằng nhau, vết `paint_traced` bằng nhau.
- **O2, oracle độc lập**: làm phẳng danh sách vẽ thành dãy `(clip, lệnh lá)` (`iter_flat` của engine) và so với dãy `(clip, lệnh)` của vết
  vẽ đã bỏ lệnh có clip không diện tích; oracle này không chép thuật toán gom nhóm nào.
- **O3, golden**: 37 tệp `tests/golden/**` không đổi (0 tệp dự kiến đổi; một tệp đổi là lỗi, không phải golden mới).
- **O4, A/B với `main`**: `bench_alloc` in băm SHA-256 của `Debug` của danh sách vẽ mỗi khung ở mọi cảnh (`Flat`, `Keyed` × ba loại khung,
  `list` × ba, danh sách ảo); băm của A và B phải giống hệt. Danh sách vẽ giống hệt thì đầu vào của bộ vẽ engine giống hệt, nên không cần
  so ảnh GPU (test `offscreen_` vẫn chạy ở CI như cũ).

`pub` mới: **không có**. Mọi thay đổi là `pub(crate)` hay riêng (`Painter` đã là `pub(crate)`, `painter.rs:166`). `paint::paint`,
`PaintInput`, `UiHost`, `UiApp` giữ chữ ký; kiểm bằng `tools/api_surface.py <CODEMAP.json của main> docs/CODEMAP.json` (diff rỗng) và
`tools/rustdoc_surface.py` hai bản. Nếu sau này cần `pub` (vd. P6 ở engine) thì đó là câu hỏi cho chủ dự án trước khi viết mã.

## 5. Kế hoạch kiểm thử

**Đỏ trước** (b1, trước mọi mã sản phẩm): `tests/alloc_budget.rs` đỏ trên `main` ở assert `alloc ≤ T + 2` (thực tế T + 4) và
`realloc ≤ ⌈log₂ lệnh⌉ + 2`. Unit test luật nhóm của 2.1 viết theo hợp đồng mới cũng đỏ khi chưa có mã (hàm chưa tồn tại thì không biên
dịch: viết với `todo!()` trong thân mới để đỏ ở assert, như pha 2 của U-VIRTUAL-LIST).

**Unit test luật nhóm** (b2): clip `None` liền nhau; `Some(a)` → `Some(b)` → `Some(a)` thành ba nhóm; clip NaN mỗi lệnh một nhóm; clip
không diện tích bỏ lệnh; nhóm canvas giữa nhóm đang mở; nhóm cuối được đóng ở `finish`; hai nhóm lỗi thì lỗi đầu thắng; lỗi duyệt
(`NotReconciled`) sau một nhóm lỗi thì lỗi duyệt thắng; có lỗi hoãn thì `retain` đời canvas vẫn chạy.

**Mô hình ngẫu nhiên** (b1, chạy mọi bước sau): ≥ 500 hạt, cây ngẫu nhiên tới 200 nút (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`
lồng có độ lệch, `Label`, `Button` các sắc thái, `TextInput`, `TextArea`, `List`, `VirtualList`, `Canvas` trả `ClipGroup` lồng tới và quá
`MAX_CLIP_DEPTH`, `Modal`, `TabBar`, focus, hover, vô hiệu, nút cỡ 0), và trong test trong crate tiêm clip của `LayoutNode` (NaN, ∞, không
diện tích, xen kẽ hai clip). So bằng O1 và O2. Bảng ô phủ bắt buộc (như 51 ô của `virtual_list_model`): mỗi luật của 2.1 (a) và (b) có ít
nhất một hạt chạm, test đỏ nếu một ô không được chạm.

**Ngân sách cấp phát**: `tests/alloc_budget.rs` (3.1) xanh từ b3; b2 chỉ yêu cầu `realloc` đạt.

**Đột biến** (b4; `changes/U-ALLOC/mutate.py` từ `changes/U-VIRTUAL-LIST/mutate.py`: biên dịch rồi chạy, bốn kết luận, `LỖI HẠ TẦNG`
không tính). Dự kiến 17, cần ≥ 10 và mọi đột biến bị bắt:

| # | Đột biến | Test dự kiến bắt |
|---|---|---|
| M1 | clip đổi mà không mở nhóm mới | O1, unit A→B→A |
| M2 | so clip theo bit (NaN bằng NaN, gộp nhóm NaN) | unit NaN, O1 |
| M3 | lệnh của clip không diện tích đẩy ra cấp trên | unit, O1, O2 |
| M4 | điều kiện diện tích `>= 0` thay `> 0` | unit, O1 |
| M5 | lỗi nhóm trả ngay, không hoãn | unit thứ tự lỗi, O1 (lỗi khác) |
| M6 | giữ lỗi hoãn cuối thay lỗi đầu | unit hai nhóm lỗi |
| M7 | `finish` không đóng nhóm đang mở | O1, golden |
| M8 | `clip_group` không đóng nhóm đang mở | O1, test canvas |
| M9 | thanh cuộn phát ngay khi thăm nút | O1, golden scroll |
| M10 | duyệt con theo thứ tự ngược | O1, golden |
| M11 | nền của tầng không khôi phục khi bỏ tầng (anh em nhận nền của con trước) | O1, test màu chữ |
| M12 | nút lệch tag vẫn có thanh cuộn | O1 (tiêm lệch tag) |
| M13 | `index` tăng ở bước thanh cuộn | O1, golden |
| M14 | có lỗi hoãn thì bỏ `retain` đời canvas | unit `retain` |
| M15 | `label::paint` chép chuỗi hai lần (`to_owned` rồi `into`) | `alloc_budget` |
| M16 | `Painter` vẫn gom vào bộ đệm trung gian rồi chép | `alloc_budget` (`realloc`, `peak`) |
| M17 | ngăn xếp duyệt đẩy cả anh em (bề rộng) | `alloc_budget` (`peak`) |

Cổng mỗi bước (home1, `remote-check.sh`): `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`cargo doc` với `-D warnings`, `cargo test --workspace --locked -- --skip offscreen_`, `python3 tools/check_boundaries.py`,
`python tools/generate_codemap.py --check`, `python -m unittest discover -s tools -p "test_*.py"`, test của kit.

## 6. Các bước (mỗi bước một PR)

| Bước | Nội dung | Xong khi | Diff (ước) | Ai |
|---|---|---|---|---|
| **b0** dò/đo + kit | (1) Kit `changes/U-ALLOC/` theo 3.4 và test của nó, commit **trước** lần đo đầu. (2) `tests/bench_alloc.rs` (3.1, 4/O4), chỉ API công khai. (3) Dò trên home1, một mình: `size_of::<Primitive>()`, `size_of::<Step>()`; `alloc`/`realloc`/byte/`peak`/`minflt` mọi cảnh trên `main` và `c5fa91e`; đếm `mmap`/`munmap`/`mremap`/`brk` mỗi khung (`strace -c` trên 100 khung); phân lỗi trang theo pha bằng bản vá thử **không commit** (như chẩn đoán uvlist-padfix); biến môi trường glibc (`MALLOC_MMAP_THRESHOLD_`, `MALLOC_TRIM_THRESHOLD_`, `MALLOC_TOP_PAD_`) để phân xử H1/H2/H3. (4) Ghi số tuyệt đối cho ngân sách `peak` (3.1) theo công thức đã đăng ký | kit có test xanh (gồm ≥ 300 log mô hình, ≥ 2.000 đột biến trường); bảng b0 trong tệp này. **Cổng**: H1 + H3 giải thích ≥ 50 % lỗi trang của `Flat paint`; không thì dừng, báo PM, không làm b1 | kit ~800 dòng Python, bench ~200 dòng; sản phẩm 0 | Claude |
| **b1** test đỏ + oracle | `tests/alloc_budget.rs` (đỏ trên `main`, ghi lượt đỏ); module chép `cfg(test)` (O1) và test so sánh, O2, mô hình ngẫu nhiên và ô phủ; unit test luật nhóm với thân `todo!()` | gate xanh trừ các test đỏ đã liệt kê (ghi tên); O1/O2/mô hình xanh trên mã hiện hành | ≤ 700 dòng (≈ 300 là bản chép), sản phẩm 0 dòng ngoài `cfg(test)` | Codex |
| **b2** `Painter` ghi thẳng | 2.1 (a) trong `painter.rs` | O1, O2, golden, unit luật nhóm xanh; `alloc_budget`: `realloc` đạt | ≤ 150 dòng `painter.rs` | Codex |
| **b3** duyệt theo độ sâu | 2.1 (b) trong `paint.rs` | như b2, và `alloc_budget` xanh đủ | ≤ 100 dòng `paint.rs` | Codex |
| **b4** đột biến + tài liệu | `changes/U-ALLOC/mutate.py` (≥ 10, dự kiến 17), chạy trên home1; `//!` của `paint.rs`/`painter.rs` nói bộ gom ghi thẳng; `generate_codemap.py` rồi `--check` | mọi đột biến `BỊ BẮT`, 0 `LỖI HẠ TẦNG` sau chạy lại; CODEMAP khớp | ≤ 350 dòng | Codex soạn, Claude chạy và đọc |
| **b5** đo | 3.1–3.3 trên home1 một mình: `bench_alloc` (A/B/C, băm O4), hai lượt ABBA | bảng kết quả và kết luận theo đúng quy tắc vào tệp này; không đổi ngưỡng | tài liệu + log rút gọn | Claude |
| **b6** (điều kiện) | P6: PR engine `DisplayList::with_capacity` và bump rev ở macon-ui | chỉ mở khi chủ dự án duyệt Q2 **và** b5 cho thấy phần mọc của A4 còn ≥ 10 % thời gian `Flat paint` (theo chẩn đoán b0) | PR riêng hai repo | hỏi trước |

b1–b4 merge theo bằng chứng tất định (O1–O4, ngân sách 3.1); thời gian chỉ đo ở b5 trên cây cuối, như WP-MSAA 7.3.

## 7. Rủi ro, câu hỏi cho chủ dự án, điều không làm

### 7.1 Rủi ro

| | Rủi ro | Giảm |
|---|---|---|
| R1 | Lỗi trang chủ yếu đến từ chuỗi (H2), P2 không đạt 3.2 | cổng của b0: dừng trước khi viết mã |
| R2 | Sai lệch tinh vi khi gộp nhóm (NaN, clip rỗng, thứ tự lỗi) | luật chép từng biểu thức (2.1), O1 + O2 + ô phủ, M1–M14 |
| R3 | ms dời theo bố cục heap dù việc giảm (như uvlist-padfix: cùng mã máy, chênh 2,6 %) | cổng chính là số đếm tất định; ms theo quy tắc đăng ký, không chọn bản |
| R4 | Xung đột với U-R3/U-P1 (`paint.rs`, `painter.rs` là tệp nóng, `changes/U-ARCH-HARDEN-design.md:198`) | U-R3 chưa có mã; P2 giữ nguyên giao diện `Painter` với `widgets` (`rect`, `text`, `clip_group`, `set_clip`) |
| R5 | Bộ cấp phát đếm bị luồng khác làm lệch | đếm theo luồng, chỉ trong guard; test assert theo công thức của N |
| R6 | Đếm khác nhau giữa Ubuntu và Windows (CI) | chỉ assert số cấp phát của mã macon-ui (công thức theo T và số lệnh), không assert byte tuyệt đối ở CI; `peak` tuyệt đối chỉ ở `bench_alloc` trên home1 |

### 7.2 Câu hỏi (kèm khuyến nghị)

- **Q1** Có mở WP engine đổi `TextPrimitive::text` sang kiểu chia sẻ (`Arc<str>`), kèm đổi `ElementKind::Label`/`Button` của macon-ui
  để giữ chuỗi chia sẻ (hai lần phá API công khai)? Đây là cách duy nhất bỏ 9.999 `malloc` mỗi khung mà không cache lệnh vẽ.
  **Khuyến nghị: chưa**; quyết sau b5, khi biết phần còn lại của chuỗi trong thời gian khung; nếu cache lệnh vẽ (U-P1) đến trước thì
  không cần.
- **Q2** Có chấp nhận PR engine thêm `DisplayList::with_capacity` (API thêm, không phá) và bump rev (đổi `Cargo.lock`) ở b6?
  **Khuyến nghị: hoãn**, chỉ khi điều kiện của b6 thoả.
- **Q3** Mục tiêu thời gian của WP: cổng là "không hồi quy 9 ca (≤ +2 %) + ngân sách tất định", còn cải thiện `Flat paint` và mục tiêu
  #56 (so `c5fa91e`) chỉ báo theo quy tắc 3.3? **Khuyến nghị: có**; đặt cải thiện làm cổng thì dễ dẫn tới chọn bản theo bố cục heap.
- **Q4** Giữ bản chép `cfg(test)` (O1) lâu dài như `rebuild_by_clone`? **Khuyến nghị: giữ tới khi U-R3/U-P1 thay `Painter`**, rồi bỏ cùng PR đó.
- **Q5** `tests/alloc_budget.rs` chạy ở CI (test thường, N = 1.000, cả Windows)? **Khuyến nghị: có**: tất định, nhanh, và là chốt
  chống hồi quy cấp phát duy nhất không cần home1.
- **Q6** Cửa sổ home1 một mình: b0 khoảng 2 giờ, b5 tới 2 × 4 giờ đo + biên dịch. **Khuyến nghị**: xếp b5 vào đêm không có phép đo khác.
- **Q7** Đường dựng lại (mục 1.4): làm ở giai đoạn sau của WP này hay WP riêng? **Khuyến nghị**: WP này chỉ cam kết đường vẽ; mục 1.4
  là kiểm kê để lập kế hoạch giai đoạn 2 sau b5.

### 7.3 Điều KHÔNG làm

- Không đổi engine, rev, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`, ADR; không thêm crate.
- Không thêm `pub`; không đổi chữ ký `paint`, `PaintInput`, `UiHost`, `UiApp`, `Element`.
- Không cache lệnh vẽ qua khung, không segment (U-P1), không dùng bit invalidation để bỏ việc (U-R3).
- Không đặt `#[global_allocator]` hay gọi `mallopt` trong thư viện; bộ cấp phát đếm chỉ ở tệp test.
- Không sửa `tests/bench_rebuild.rs`, `bench_list_frames.rs` (để A/B với `main` và `c5fa91e` đo đúng cùng bench); không sửa golden.
- Không nới ngưỡng, không bỏ vòng, không chạy lại để lấy số đẹp, không chọn bản theo ms.
- Không sửa đường dựng lại trong b1–b5 (mục 1.4 chỉ kiểm kê).

## 8. Giao việc

- **Codex** (nhỏ, rõ, có oracle sẵn): b1 (test đỏ theo đặc tả 3.1 và 5, bản chép nguyên, mô hình ngẫu nhiên theo danh sách ô), b2, b3
  (mã theo luật 2.1 từng dòng), soạn `mutate.py` của b4 từ danh sách M1–M17.
- **Claude** (đo nhiều vòng, phán đoán): b0 (kit có kiểm dữ liệu, dò lỗi trang, phân xử H1–H3, cổng dừng), chạy và đọc đột biến b4, b5
  (hai lượt ABBA một mình, kết luận theo quy tắc), review chéo mỗi PR của Codex.

## 9. Điều chưa kiểm ở bước 0

- Mọi số "chưa đo": `size_of::<Primitive>()`, số `realloc`, byte, đỉnh byte sống, phân bổ lỗi trang theo pha, số lời gọi `mmap`/`brk`.
- Hai `realloc` của bộ chứa nhỏ có thể khác ước lượng theo chính sách mọc của `Vec` ở toolchain 1.96.
- Đường dựng lại chỉ được kiểm kê bằng đọc mã (mục 1.4), chưa đếm.
- Cửa sổ thật (bộ vẽ engine, cosmic-text, GPU): ngoài phạm vi, không đo.
