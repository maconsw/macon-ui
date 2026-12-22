# U-ALLOC: giảm cấp phát mỗi khung khi vẽ lại cây lớn (kế hoạch, bước 0)

Issue macon-ui #56 (nợ để lại của PR #55, U-VIRTUAL-LIST V1). Tài liệu này là **kế hoạch cài đặt**: bước 0 không có mã sản phẩm,
tác giả không chạy phép đo nào. Số đo trích ở đây là của QC độc lập r1 trên home1 (`pm/macon-engine/results/qc-ualloc-r1.md`, bảng
"Số đo của QC"; bản sao `git archive` của `48725cb` cộng tệp dò, ngoài repo). Gốc: `origin/main` = `48725cb`. Engine ghim `b77f1d0`
(`Cargo.toml:12`), **không đổi** trong WP.

Không đổi `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`, ADR; không thêm phụ thuộc; không thêm mục `pub`
(mọi `pub` mới là câu hỏi cho chủ dự án, mục 7). Quy ước số: "suy ra từ mã" kèm tệp:dòng là số đếm từ mã nguồn, chưa ai chạy;
"chưa đo: cần home1" là số phải đo ở bước b0 hay b5 (mục 6). Số đo đã có thì trích kèm nguồn.

## 0. Tóm tắt

- **`Flat paint` không đi qua đường dựng lại.** Cảnh này là `RedrawRequested` không đánh dấu dựng lại (`tests/bench_rebuild.rs:9`,
  `:121-123`): `redraw` không gọi `view`, `reconcile` hay layout (`app.rs:1788-1813`), chỉ vẽ và `draw`. "Bố cục heap mà lần dựng để
  lại" (#56) là **bối cảnh**; cấp phát mỗi khung của chính cảnh này đều nằm trên **đường vẽ**.
- Một khung `Flat paint` cấp phát **10.003 lần**: suy ra từ mã (mục 1.2) và nay **đã đo ở `48725cb`** (QC r1, N = 10.000; 1.003 ở
  N = 1.000, tức T + 4), cùng số với `ptrace` của uvlist-padfix ở SHA cũ (A = `c5fa91e`, B = `cc410c5`,
  `changes/U-VIRTUAL-LIST.md:313`): 9.999 chuỗi chữ (một `String` cho mỗi `TextPrimitive`) và 4 bộ chứa. Ngoài ra **38** lần `realloc`
  (QC đo; 28 ở N = 1.000) vì ba `Vec` lớn mọc từ rỗng mỗi khung: bộ gom của `Painter`, `DisplayList` đích, ngăn xếp duyệt.
- **~790 lỗi trang mỗi khung** (QC đo: 791 ở N = 10.000, release): giả thuyết chính là hai bộ đệm lệnh vẽ mới mỗi khung, mỗi cái
  16.384 × `size_of::<Primitive>()` = 16.384 × 112 B = 1,75 MiB ≈ 448 trang 4 KiB. Bằng chứng sơ bộ: bản thử `Painter` ghi thẳng
  (2.1 (a)) của QC, không commit, hạ lỗi trang 791 → **0** và đỉnh byte sống còn **0,58 ×**, toàn bộ test macon-ui xanh (một tiến
  trình, không ABBA, có thể một phần do may về bố cục heap). Đặt cố định ngưỡng `mmap`/`trim` của glibc thì lỗi trang gần như hết và p50
  từ ~3,5 xuống ~2,5 ms (`changes/U-VIRTUAL-LIST.md:321-322`), nhưng phép đo đó khớp với **mọi** giả thuyết "đỉnh heap bị trim" (H1, H2,
  H3, mục 1.3) nên không phân biệt chúng.
- **Phần của engine**: chuỗi chữ là `pub text: String` của `TextPrimitive` (engine); `DisplayList` không có `with_capacity`;
  `UiHost::draw` nhận danh sách theo giá trị (`host.rs:66`). cosmic-text **không chạy** trong bench này (`FakeHost`, đường vẽ không
  dàn chữ). macon-ui không đổi engine; phần nào cần engine là điều kiện, PR riêng, hỏi chủ dự án.
- **Thiết kế chọn** (mục 2): `Painter` ghi **thẳng** vào `DisplayList` đích (bỏ bộ gom trung gian và lượt chép lại ở `finish`),
  và duyệt cây bằng **ngăn xếp tầng** (mỗi tầng một iterator con, dài bằng độ sâu cây) thay cho ngăn xếp hiện nay, vốn cũng duyệt trước
  theo độ sâu nhưng giữ **mọi anh em chờ** (9.999 phần tử ở `Flat`). Không `pub` mới, không trạng thái giữ qua khung, không đổi engine.
  Số lần `malloc` gần như không đổi (10.003 → 10.001: chuỗi chữ là của engine), nhưng bỏ một bộ đệm 1,75 MiB, ngăn xếp 256 KiB, khoảng
  26 lần `realloc` (38 → ~12, ước) và một lượt chép 15.000 lệnh.
- **Ngân sách** (mục 3): cổng CI là bộ đếm `cfg(test)` tất định **bên trong** `Painter`/`paint_into` (lệnh đã chuyển, lần chép lệnh,
  bộ chứa lệnh đã tạo, độ dài và số lần mọc của ngăn xếp duyệt) cùng bất biến danh sách vẽ giống hệt; không cần `unsafe`. Workspace đặt
  `unsafe_code = "forbid"` cho mọi target, nên **không** có bộ cấp phát đếm trong CI. Số cấp phát thật (`alloc`, `realloc`, đỉnh byte)
  và lỗi trang mỗi khung (≤ 0,6 lần `main`) là **tiêu chí nghiệm thu** của b0 và b5, đo trên home1 bằng tệp dò ngoài workspace. ms theo
  quy tắc vòng sạch + ABBA đăng ký trước; "chưa đủ dữ liệu" không phải đạt.
- **Bất biến** (mục 4): danh sách vẽ giống hệt từng phần tử. Oracle O1 là bản chép `paint_into` cũ chạy trên cùng kiểu `Painter` (vết
  `Painter::traced`) rồi áp bản chép `finish` cũ, chỉ có khi `cfg(test)`. 37 golden không đổi; A/B với `main` trên mọi cảnh.
- Bước: b0 dò/đo + kit; b1–b3 **một PR** (b1 bộ đếm + oracle, b2 `Painter`, b3 duyệt); b4 đột biến; b5 đo. b6 (engine) chỉ khi chủ dự
  án duyệt.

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

### 1.2 Cấp phát của một khung `Flat paint` (suy ra từ mã, đối chiếu số đo của QC)

Số lệnh vẽ: nền gốc 1 (`paint.rs:227-232`) + mỗi nhãn 1 chữ (`label.rs:18`; nhãn không có nền nên `paint_surface` không phát gì) + mỗi
nút 1 hình (`Secondary`: nền và viền `Outline`, `button.rs:58-63`) và 1 chữ (`button.rs:100-105`) = 1 + 5.000 + 2 × 4.999 = **14.999**.

| # | Nơi | Cái gì | Số lần mỗi khung | Cỡ | Của ai |
|---|---|---|---:|---|---|
| A1 | `label.rs:18`, `button.rs:100-105` → `TextPrimitive::new(origin, text: impl Into<String>, …)` (engine `display_list.rs:305-308`, trường `pub text: String` `:292`, rev `b77f1d0`) | một `String` chép từ `&str` của phần tử | **9.999** `malloc` | 6–10 byte chữ (QC đo), khối nhỏ nhất của bộ cấp phát | macon-ui gọi; kiểu là của engine |
| A2 | `painter.rs:248` `vec![primitive]` | `Vec<Primitive>` của đoạn clip duy nhất (cả cây cùng clip `None`) | 1 `malloc` + 13 `realloc` (dung lượng 1 → 4 → … → 16.384) | 16.384 × P | macon-ui |
| A3 | `painter.rs:170`, `:186`, `:248` | `Vec` các đoạn `(Option<Rect>, Vec<Primitive>)` | 1 `malloc` | nhỏ | macon-ui |
| A4 | `painter.rs:323-330` (`finish`) | `DisplayList::new()` rồi 14.999 lần `push`: `Vec` bên trong `DisplayList` (engine `display_list.rs:632-640`, `:726-737`); mỗi lệnh bị **chuyển lần hai**; A2 được giải phóng cuối `finish` | 1 `malloc` + 12 `realloc` (4 → … → 16.384) | 16.384 × P | macon-ui gọi; engine không có `with_capacity`/`reserve` (`display_list.rs:715-934`) |
| A5 | `paint.rs:238` `vec![Step::Node(root, …)]`, `:365-367` | ngăn xếp duyệt trước theo độ sâu giữ mọi anh em chờ: gốc đẩy cả 9.999 con một lúc | 1 `malloc` + 13 `realloc` | 16.384 × `size_of::<Step>()` = 16.384 × 16 B = 256 KiB ≈ 64 trang (QC đo `Step` 16 B) | macon-ui |
| — | `paint.rs:221` `TabFrames::default()` (`Vec` rỗng, `tabs.rs:929-941`), `PaintInput`, `NodeCtx`, `style_for` (`TextStyle` gồm số và `FontFamily: Copy`, engine `text/font.rs:44-55`), `RectPrimitive` (trường `Arc` là `None`), `spans: Vec::new()` | không cấp phát | 0 | | |

Tổng: **10.003 `malloc`** (A1 + A2 + A3 + A4 + A5), nay **đã đo ở `48725cb`** (QC r1: `alloc` = 10.003 ở N = 10.000, 1.003 ở
N = 1.000; `dealloc` trong khung = 3, khớp A2, A3, A5). Con số này cũng bằng số `ptrace` của uvlist-padfix ở SHA cũ ("số lần cấp phát
như nhau (10.003)", `changes/U-VIRTUAL-LIST.md:313`), nên phần còn lại của `redraw` (bit, hover, khung chữ, `settle`) không cấp phát ở
cảnh này. `realloc`: 13 + 12 + 13 = **38** (QC đo 38; ở N = 1.000: 10 + 9 + 9 = 28, đo 28).

P = `size_of::<Primitive>()` = **112** B (QC đo; `TextPrimitive` 112 = `Point` 8 + `String` 24 + `Color` 16 + `TextStyle` **40** +
`Vec<Span>` 24; `RectPrimitive` 88). Mỗi bộ đệm A2, A4 = 16.384 × 112 B = 1,75 MiB ≈ 448 trang; hai cái 3,5 MiB.

Byte (QC đo, N = 10.000, theo byte xin): đỉnh byte sống trong khung **3.764.089 B**, nằm ở `finish`, khi A2 (chưa giải phóng) và A4
(đầy) cùng sống với 9.999 chuỗi; A5 đã giải phóng trước `finish` (`paint_into` trả về). Byte sống cuối khung 1.928.889 B (A4 + chuỗi).

Thời gian: uvlist-padfix đếm từng lệnh một khung (`ptrace`): phần `malloc`, `realloc`, `memcpy` của libc là 3,6–4,5 triệu lệnh mỗi khung
(`changes/U-VIRTUAL-LIST.md:313`), khoảng 360–450 lệnh mỗi lá. Phần A1 (9.999 lần `malloc` + chép chuỗi) và phần mọc/chép của A2, A4,
A5 đều nằm trong đó; tỉ lệ giữa chúng chưa đo (b0).

### 1.3 Nguồn của khoảng 790 lỗi trang mỗi khung

Đã đo: uvlist-padfix (`changes/U-VIRTUAL-LIST.md:319-323`) thấy khoảng 790 lỗi trang mỗi khung ở **mọi** bản; đặt cố định ngưỡng `mmap`
và `trim` của glibc thì lỗi trang gần như hết, p50 từ ~3,5 xuống ~2,5 ms (gần 30 % khung là chi phí bộ nhớ). QC r1 đo lại ở `48725cb`:
**791** mỗi khung ở N = 10.000 (53 ở N = 1.000), release. Phép đặt ngưỡng của uvlist-padfix khớp với **mọi** giả thuyết "đỉnh heap bị
`trim` rồi mọc lại" dưới đây, nên **không** phân biệt H1, H2, H3 và không phải bằng chứng riêng cho H1.

Giả thuyết (cỡ theo số đo `size_of` của QC; phân xử ở b0):

| | Giả thuyết | Ước lượng | Của ai |
|---|---|---|---|
| H1 | A2 và A4 là khối lớn hơn ngưỡng `mmap` (mặc định 128 KiB, glibc nâng động) hay nằm ở đỉnh heap bị `trim` khi giải phóng, nên mỗi khung chạm trang mới | 2 × 1,75 MiB ≈ 896 trang | macon-ui (A2 là bộ gom trung gian); A4 thì engine giữ quyền sở hữu sau `draw` |
| H2 | 9.999 chuỗi nhỏ (khối 32 B: khoảng 0,3 MiB) nằm ở đỉnh heap; `take_draw` giải phóng cả loạt, đỉnh heap bị `trim`, khung sau mọc lại | ≈ 78 trang | kiểu chuỗi của engine |
| H3 | ngăn xếp A5 | 256 KiB ≈ 64 trang | macon-ui |

Cộng lại H1 + H2 + H3 ≈ 1.040 trang, nhưng đo được 791: khoảng **250 trang** mỗi khung trong dự đoán không bị chạm lại. Kế hoạch
**chưa giải thích** phần này (có thể một phần chuỗi mọc của A2, A4, A5 tái dùng khối vừa giải phóng, hay đỉnh heap chỉ bị `trim` một
phần); b0 dò bằng `strace -c` (`mmap`/`munmap`/`mremap`/`brk` mỗi khung) và ghi kết quả, không đoán thêm.

Bằng chứng trực tiếp nhất là bản thử của QC: `Painter` ghi thẳng theo 2.1 (a), không commit, chỉ trong bản sao tạm (`qc-ualloc-r1.md`,
bảng số đo, cột "P2(a) thử"): lỗi trang **791 → 0**, đỉnh byte sống 3.764.089 → 2.191.033 B (**0,58 ×**), `alloc` T + 2, `realloc` 38 →
25, toàn bộ test macon-ui xanh (`cargo test --locked -p macon-ui -- --skip offscreen_`). Bỏ A2 mà mất **toàn bộ** 791 trang (nhiều hơn
448 trang của riêng A2) cho thấy bố cục heap của các khối còn lại cũng đổi theo; QC ghi rõ: một tiến trình, không ABBA, không ghim lõi,
`minflt = 0` có thể một phần là may về bố cục heap (bài học uvlist-padfix). Đây là bằng chứng sơ bộ cho b0, không phải phép đo chính thức:
cổng b0 (mục 6) đo lại theo 3.2. Nếu b0 cho thấy H2 chiếm phần lớn (bản ghi thẳng không hạ lỗi trang) thì thiết kế mục 2 không đạt ngân
sách lỗi trang, và kế hoạch dừng ở b0 để báo PM.

Phần của engine và cosmic-text trong bench này: chỉ là **kiểu** (`String` trong `TextPrimitive`, `Vec` trong `DisplayList`), mã chạy là
`push` và hàm dựng (inline). `FakeHost::draw` chỉ cất danh sách (`testing/host.rs:373-376`); không có dàn chữ, không cosmic-text. Ở cửa
sổ thật, bộ vẽ của engine còn cấp phát riêng (dàn chữ, cache glyph): ngoài phạm vi, việc của engine.

### 1.4 Đường dựng lại (`rebuild_same`, `rebuild_churn`)

Kiểm kê bằng đọc mã (suy ra từ mã, chưa đếm; b0 đếm bằng tệp dò 3.1 (2)), cây `Flat`, khung `rebuild_same` ở trạng thái ổn định, **không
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

1. `push(p)`: nếu có nhóm mở và `run.clip == self.clip` (**cùng** phép `==` trên `Option<Rect>` như `:247`; `Rect` dẫn xuất
   `PartialEq`, engine `geometry.rs:22`) thì thêm vào nhóm; không thì đóng nhóm đang mở (bước 3) rồi mở nhóm mới với `self.clip`. Hệ
   quả của `==` thấy được ở đầu ra: hai clip chỉ khác dấu số không (`0.0`/`-0.0`) được gộp một nhóm, mang clip của lệnh đầu. Clip có NaN
   luôn mở nhóm mới như hiện nay, nhưng gộp hay không đều **không** thấy được: NaN ở kích thước thì lệnh bị bỏ (`> 0.0`, `:332`), NaN ở
   gốc thì `ClipGroup::new` lỗi với cùng thông điệp (engine `display_list.rs:400-404`).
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

**(b) Ngăn xếp tầng.** Luồng hiện nay đã là duyệt trước theo độ sâu, nhưng ngăn xếp `Vec<Step>` (`paint.rs:238`, `:365-367`) giữ
**mọi anh em chờ** (đẩy cả các con của một nút một lúc). Thay nó bằng ngăn xếp tầng
`Vec<Level { children: std::slice::Iter<'e, Element<Msg>>, backdrop: SurfaceRole, scrollbar: Option<ScrollbarStep> }>`. Gốc là tầng
`slice::from_ref(root)`. Vòng lặp: lấy con kế của tầng trên cùng, vẽ nó như hiện nay (`index` tăng một), rồi đẩy tầng các con của nó
(nền `child_backdrop`, thanh cuộn của nó nếu có); tầng hết con thì bỏ ra và vẽ thanh cuộn của nó. Thứ tự phát giống hệt: hiện nay thanh
cuộn được đẩy **trước** các con nên lấy ra **sau** mọi hậu duệ (`paint.rs:236-237`); nút không khớp tag hay không thấy vẫn duyệt con với
nền của cha và không có thanh cuộn (`:258-259`, `:364-367`). Ngăn xếp dài bằng độ sâu cây (cây `Flat`: 2) thay vì số anh em chờ (9.999).

**(c) Không làm.** Không giữ bộ đệm qua khung, không thêm trường vào `UiApp`, không đổi chữ ký `paint`/`PaintInput`/`UiHost`, không đổi
widget nào (`label.rs`, `button.rs` không đổi).

**Kỳ vọng** (suy ra từ mã, đối chiếu bản thử (a) của QC; ngân sách ở mục 3): `malloc` 10.003 → 10.001 (A1 + `Vec` của `out` + ngăn
xếp tầng; bản thử (a) đã đo T + 2); `realloc` 38 → 25 sau (a) (đo) → khoảng 12 sau (b) (ước); đỉnh byte sống trong khung chỉ giảm nhờ bỏ
A2: đỉnh của `main` nằm ở `finish` khi A5 đã giải phóng, nên bỏ A5 không hạ đỉnh đó. Sau (a) đỉnh chuyển vào lúc duyệt (`out` + A5 +
chuỗi = 2.191.033 B, 0,58 ×, đo); sau (b) còn khoảng `out` + chuỗi ≈ 0,51 × (ước). Lỗi trang: bản thử (a) cho 791 → 0 (mục 1.3, sơ bộ). Thời gian: không hứa con số; tối đa lấy lại phần lỗi trang và lượt chép của A2 (≤ 30 % khung theo uvlist-padfix), tối thiểu là
không hồi quy.

## 3. Ngân sách đo được

### 3.1 Đếm việc (cổng CI) và đếm cấp phát thật (nghiệm thu trên home1)

Bộ cấp phát đếm (`#[global_allocator]`) **không** đặt được trong repo: `unsafe_code = "forbid"` (`Cargo.toml:16`) áp cho mọi target
qua `[lints] workspace = true` (`crates/macon-ui/Cargo.toml:10-11`), kể cả `tests/*.rs`; `GlobalAlloc` là trait `unsafe`, và `forbid`
không gỡ được bằng `#[allow]`. Repo đã ghi giới hạn này (`tests/bench_tree.rs:27-29`); QC chạy thử thì tệp dò hỏng biên dịch với 9 lỗi
`unsafe_code` (`pm/macon-engine/results/qc-ualloc-r1.md`, F1). Quyết định của PM (không đổi `Cargo.toml` hay lint) chia làm hai tầng:

**(1) Cổng CI: bộ đếm `cfg(test)` trong `Painter`/`paint_into`.** Cùng khuôn với `TRACED` (`painter.rs:64-68`): một `thread_local!`
khởi tạo `const` kiểu `Cell` (tên dự kiến `PAINT_COUNTS`), chỉ có khi `cfg(test)`, tăng ngay tại chỗ làm việc, không cấp phát; test đọc
hiệu trước/sau một lần `paint_frames` như test của `TRACED` (`paint.rs:520-524`). Đếm theo luồng, nên test chạy song song không làm lệch.
Mọi dòng thêm vào `painter.rs`/`paint.rs` nằm dưới `#[cfg(test)]`.

| Khoá | Đếm gì | `main` (suy ra từ mã), `Flat` N = 1.000 | Xanh từ |
|---|---|---|---|
| `moved` | lần một `Primitive` được chuyển vào một `Vec`/`DisplayList` bên trong `Painter` (`push` vào đoạn; `out.push`, `content.push` ở `finish`) | ≈ 2 × 1.499 | b2: bằng đúng số lệnh lá sau làm phẳng một tầng (hàm của O2) |
| `heap_changed` (tới ui63-fix1: `cloned`) | lần `finish` trả danh sách có dấu địa chỉ heap (chuỗi chữ khác rỗng, nội dung nhóm clip và viewport) khác dấu của các lệnh đã nhận. **Không** phải số lần `Primitive::clone`: giới hạn ở mục 16 | 0 | b1 (chốt chống hồi quy) |
| `buffers` | bộ chứa lệnh do `Painter` tạo (`segments`, `Vec` của mỗi đoạn, `out`, `content` của mỗi nhóm) | 3 (1 + 1 + 1) | b2: bằng 1 + số nhóm clip do painter dựng trong danh sách |
| `stack_max` | độ dài lớn nhất của ngăn xếp duyệt | 999 | b3: ≤ độ sâu cây + 1 |
| `stack_growths` | lần `capacity()` của ngăn xếp duyệt đổi (so trước/sau mỗi lần đẩy) | ≈ 9 | b3: ≤ ⌈log₂(độ sâu + 1)⌉ + 1 |

Assert theo công thức đếm từ chính danh sách vẽ và cây, không theo số tuyệt đối; chạy ở cây `Flat` N = 1.000 và ở mọi hạt của mô hình
ngẫu nhiên (mục 5). Giới hạn: bộ đếm chỉ thấy chỗ đã gắn. Một thay đổi dựng thêm bộ đệm mà không gắn đếm thì chỉ phép đo (2) thấy; vì
vậy đột biến M15–M18 chạy cả tệp dò (mục 5). Dung lượng của `out` (`DisplayList`, A4) không đọc được: engine không có `capacity()`
(`display_list.rs:715-934` chỉ có `len`, `is_empty`), nên phần mọc của A4 chỉ đo ở (2).

**(2) Đếm cấp phát thật: tiêu chí nghiệm thu, chỉ trên home1, không phải cổng CI.**

- Tệp dò nằm **ngoài** `crates/`: `changes/U-ALLOC/probe/alloc_probe_flat.rs` (cảnh `Flat`, chỉ API công khai có từ `c5fa91e`) và
  `alloc_probe_scenes.rs` (`Keyed`, `list`, danh sách ảo; chỉ chạy cho A = `main` và B, vì `c5fa91e` không có `VirtualList`:
  `git grep VirtualList c5fa91e -- crates/macon-ui/src` rỗng). Workspace (`members = ["crates/*"]`), CI, clippy và CODEMAP không biên
  dịch hay đếm chúng.
- `changes/U-ALLOC/probe.sh`: `git archive` bản cần đo vào thư mục mới (`mktemp -d`), chép tệp dò vào `crates/macon-ui/tests/` của bản
  sao, rồi `RUSTFLAGS="--cap-lints=warn" taskset -c 5 cargo test --release --locked -p macon-ui --test <tệp> -- --ignored --nocapture
  --test-threads=1`. `--cap-lints=warn` chỉ hạ `forbid` thành cảnh báo trong bản sao đó, không đổi mã máy. Cách này QC đã chạy được trên
  home1 (`qc-ualloc-r1.md`, "Lệnh đã chạy" mục 2: release và debug cùng số, ba vòng giống hệt). A, B, C dùng cùng cờ; bench ms (3.3) biên
  dịch không có cờ này. Nếu cờ không dùng được ở toolchain sau: gói dò riêng có `[workspace]` rỗng trong `changes/U-ALLOC/probe/`
  (không thuộc workspace), hay `ltrace`/`ptrace` như uvlist-padfix.
- Bộ cấp phát đếm: `struct Counting;` bọc `std::alloc::System`, đếm `alloc`, `alloc_zeroed`, `realloc`, `dealloc`, tổng byte xin, byte
  đang sống và đỉnh byte sống. Bộ đếm là `thread_local!` khởi tạo `const` kiểu `Cell<u64>` (không cấp phát khi truy cập), chỉ đếm khi cờ
  của luồng bật (guard `count(|| app.handle(...))`).
- Lỗi trang: `minflt` (trường 10) của `/proc/thread-self/stat` trước và sau mỗi khung; không thêm phụ thuộc.
- Băm O4: tệp dò ghi `Debug` của danh sách vẽ mỗi khung ra tệp; kit băm SHA-256 bằng `hashlib` của Python (không thêm crate).

**Ngoại lệ `unsafe` của tệp dò.** Chính sách, không phải lỗ hổng của lint (PM xin chủ dự án xác nhận, Codex ualloc-b0 r1 CHẶN 1).
Phạm vi: **chỉ** `changes/U-ALLOC/probe/*.rs` (và `probe/ualloc_common/mod.rs`), **chỉ** qua `run.py prepare/probe`, **chỉ** trong
bản sao `git archive` giải nén vào thư mục mới `W/trees/probe-<nhãn>-*` ngoài workspace, với target riêng `W/target/probe-<nhãn>`.
`RUSTFLAGS=--cap-lints=warn` chỉ đặt ở lần dựng đó (`run.py cargo_env`, `kind == "probe"`); lượt ms (`kind == "timing"`) bỏ
`RUSTFLAGS`. Không target cargo nào của workspace biên dịch tệp dò: `members = ["crates/*"]`, không `Cargo.toml`, `[[test]]`,
`[[example]]`, `[[bench]]`, `[[bin]]`, `build.rs` hay `path =` nào trỏ tới `changes/`; CI không chạy kit hay tệp dò; `cargo build`,
`clippy`, `test`, `doc` của repo vẫn chịu `forbid(unsafe_code)` đầy đủ. Cách kiểm: `test_run.ProbeIsolation` (mọi `Cargo.toml` của
repo không nhắc `changes/` hay `cap-lints`, `members` đúng `["crates/*"]`, `unsafe_code = "forbid"` còn nguyên, không
`.cargo/config` hay workflow `.github/` nào đặt `cap-lints` hay nhắc `changes/U-ALLOC`, `cargo_env` chỉ hạ lint cho `probe`, không
có `Cargo.toml` trong `probe/`). Mở rộng ngoại lệ (tệp khác, target của workspace, CI) cần quyết định mới; Q5 (7.2) là đường thay thế.

Ngân sách nghiệm thu (đo bằng tệp dò ở commit b2, b3 của PR và ở b5; T = số `TextPrimitive` trong danh sách vẽ của khung, L = số lệnh,
cả hai đếm từ chính danh sách):

| Khoá | Cảnh | `main` `48725cb` (QC đã đo) | b2 (`Painter` ghi thẳng) | b3 = cây cuối |
|---|---|---|---|---|
| `alloc` | `Flat paint`, một khung | T + 4 (1.003 ở N = 1.000; 10.003 ở N = 10.000) | ≤ T + 2 | ≤ T + 2 |
| `realloc` | `Flat paint`, một khung | 28 (N = 1.000); 38 (N = 10.000) | ≤ `realloc(main)` − (⌈log₂ L⌉ − 1) | ≤ ⌈log₂ L⌉ + 2 |
| `peak` | `Flat paint` N = 10.000, đỉnh byte sống trong khung trừ lúc bắt đầu | 3.764.089 B | ≤ 0,6 × `main` | ≤ 0,6 × `main` |
| `alloc`, `peak` | mọi cảnh khác của tệp dò | đo ở b0 | không lớn hơn `main` | không lớn hơn `main` |

⌈log₂ L⌉ − 1 là số lần mọc của A2 ở `main` (dung lượng 1 → 4 → 8 → … → 2^⌈log₂ L⌉): 10 ở L = 1.499, 13 ở L = 14.999, khớp phần
`realloc` mà bản thử (a) của QC bỏ được (28 → 18, 38 → 25). Ngăn xếp A5 còn tới b3 nên `realloc` ≤ ⌈log₂ L⌉ + 2 chỉ đòi ở b3: bản
thử (a) có 18 > 13 ở N = 1.000; trừ 9 lần mọc của ngăn xếp còn khoảng 9 (N = 1.000) và khoảng 12 (N = 10.000), dưới 13 và 16 (ước, chưa
đo).

### 3.2 Lỗi trang

Tệp dò (3.1 (2)), N = 10.000, release, `taskset -c 5`, ba tiến trình mỗi bản, 100 khung đo sau 10 khung khởi động; đại lượng là trung
vị `minflt` mỗi khung của tiến trình. **Đạt** khi cả ba tiến trình của B ≤ 0,6 × trung vị ba tiến trình của A (`main`) ở `Flat paint`,
và ở mọi cảnh khác cả ba tiến trình của B ≤ 1,05 × trung vị của A. **Không đạt** khi trung vị ba tiến trình của B > 0,6 × A ở `Flat
paint`, **hoặc** trung vị ba tiến trình của B > 1,05 × A ở bất kỳ cảnh nào khác. Còn lại: chưa đủ dữ liệu.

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
- Một lượt **đủ phân giải** cho một ca khi có ≥ 12 vòng sạch và khoảng ≥ 95 % của trung vị nằm trong ±2 điểm quanh trung vị. Đây là
  quy tắc phần 2 của U-VIRTUAL-LIST (`changes/U-VIRTUAL-LIST.md:18-19`), **chọn rõ** thay cho quy tắc của WP-MSAA 7.3 (độ rộng IQR của
  nhánh A/A', ≥ 8 vòng): vòng ABBA ở đây không có nhánh A'.
- **Chênh cùng bản lớn nhất** của một ca trong một lượt: `max` qua mọi vòng sạch của lượt của `max(|A1/A2 − 1|, |B1/B2 − 1|)`, với A1,
  A2, B1, B2 là p50 của bốn lần chạy trong vòng (thứ tự chạy không đổi tên: A1 luôn là lần chạy A đầu tiên của vòng).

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
   `tải_ngoài`; ở log của tệp dò: `alloc` = T + hằng số của bản (A: 4, B: 2) ở `Flat paint`, `minflt` là số nguyên không âm, và
   dòng cảnh danh sách ảo không có trong log của C (`c5fa91e` chỉ chạy `alloc_probe_flat`).
3. **Mô hình tham chiếu ngẫu nhiên**: một cài đặt độc lập, ngắn của quy tắc 3.3 tính kết luận từ dữ liệu sinh ngẫu nhiên (≥ 300 bộ log
   mỗi nhánh kết luận); parser phải cho cùng kết luận ở mọi bộ.
4. **Đột biến hoá trường**: ≥ 2.000 biến đổi tự động của log hợp lệ (xoá dòng, nhân đôi, đổi nhãn, đổi đơn vị, đổi SHA, chèn NaN, đảo thứ
   tự, cắt cụt). Định luật: parser **từ chối** hoặc kết luận **không bao giờ tốt lên** so với log gốc.
5. Script không có lệnh xoá đệ quy (sai khác đã xảy ra ở phiên b3: mục 16); bản sao `git archive` vào thư mục mới tạo bằng `mktemp -d`; từ chối symlink trong archive.
6. **Kế hoạch và đủ tập đã đăng ký** (thêm ở ualloc-b0-fix1, mục 12; không đổi ngưỡng nào): log tệp dò ghi `@plan labels=..
   scenes=.. procs=.. probe_order=v1` trước lần chạy đầu và `@stop runs=.. reason=done|load|error`; parser ép từng lần chạy đúng thứ
   tự của kế hoạch và chỉ đọc log `reason=done` đủ lần chạy. Lệnh kết luận (`gate`, `verdict`, `budget`, `o4`) đòi cấu hình đăng ký
   (`mode=count`, riêng `o4` `mode=dump`; `env=-`, `rustflags=--cap-lints=warn`, `cpu=5`), đủ mọi cảnh của A và B (C chỉ cảnh Flat),
   mỗi cảnh đúng 3 tiến trình (`o4`: 1) cùng một phiên, `sizes` của mỗi nhãn và bằng nhau; `--kit`, `--sha`, `--patch` của mọi nhãn
   bắt buộc (`measure.py`: `--kit`, `--patch`). Thiếu thì từ chối (CHƯA ĐỦ DỮ LIỆU), không bao giờ ĐẠT hay TIẾP TỤC; cổng b0 với
   trung vị A = 0 và B = 0 là CHƯA ĐỦ DỮ LIỆU. `prepare` ghi băm kit và sha256 từng tệp dò đã chép; `probe` từ chối khi chúng đổi; lần
   chạy có dòng `Compiling` hay dòng `Running` không trỏ `target/probe-<nhãn>/` bị từ chối. Đột biến gồm cả mức khối (≥ 2.000). Băm
   kit và băm từng lần chạy chỉ chống sửa nhầm hay dùng nhầm kit, không phải chữ ký: ai sửa log cũng tính lại được.

## 4. Tính bất biến

Kết quả vẽ không đổi **từng phần tử**. Oracle:

- **O1, bản chép cũ** (b1): chép nguyên `paint_into` của `main` (ngăn xếp giữ mọi anh em chờ) và `finish` của `main` (gom đoạn liền
  nhau cùng clip rồi dựng nhóm) vào module con `#[cfg(test)]` của `paint.rs`/`painter.rs` (không module cấp cao mới,
  `check_boundaries.py` không đổi; như `rebuild_by_clone` làm oracle của `rebuild`, `app.rs:2190`). Widget nhận `&mut Painter<'_>`
  (`label.rs:8`, `button.rs:25`, `canvas.rs:143`, ...), nên bản chép `paint_into` chạy trên **cùng** kiểu `Painter` của mã đang xét,
  dựng bằng `Painter::traced`; không có kiểu "`Painter` hai pha" thứ hai. Vết ghi `(chủ, phần, clip, lệnh)` theo thứ tự phát, trước khi
  định tuyến (2.1), nên không phụ thuộc cách `Painter` gom. Bản chép `finish` cũ áp lên dãy `(clip, lệnh)` của vết cho danh sách vẽ cũ;
  đầu ra của chính painter bên oracle bị bỏ. Lỗi bên oracle: lỗi duyệt của bản chép `paint_into` (khi đó không áp `finish`), không thì lỗi
  của bản chép `finish`. Cache canvas nằm trong runtime (`canvas.rs:170-184`, `store.hit`/`store.put`) và `retain` đổi runtime, nên các
  lượt chạy trên app/runtime **riêng** dựng từ cùng hạt (cùng cây, cùng chuỗi sự kiện); chạy hai lượt trên cùng runtime thì lần hai
  trúng cache. Từ ui63-fix1 có ba lượt: lần vẽ thật (`paint_frames`), đường mới có vết, oracle (mục 16). So bản mới với oracle: `DisplayList` bằng `==` **và** `format!("{:?}")` bằng nhau (`Debug` dẫn xuất in cả `depth`,
  `too_deep`, trường riêng mà `==` bỏ qua), `TabFrames` bằng nhau, lỗi bằng nhau (`PaintError: PartialEq`), nhật ký lời gọi painter của
  canvas bằng nhau, tập đời canvas còn giữ sau `retain` bằng nhau, vết bằng nhau.
- **O2, oracle độc lập**: `iter_flat` của engine trả `Clip`/`Viewport` nguyên khối, không đi vào trong (engine `display_list.rs:845-851`),
  nên không dùng được. Tự viết hàm làm phẳng **một tầng**, đi song song với vết đã bỏ lệnh có clip không diện tích: phần tử cấp trên
  cùng ứng với lệnh vết ghi clip `None` (gồm nhóm của canvas, vết `(None, Clip)`, giữ nguyên khối) so trực tiếp với lệnh đó; `Clip` cấp
  trên cùng do painter dựng thì mở ra thành `(Some(hình chữ nhật của nhóm), lệnh)` và so lần lượt với các lệnh vết có clip `Some`. Oracle
  này không chép thuật toán gom nhóm, nhưng vì thế **không** bắt lỗi tách hay gộp nhóm cùng clip (dãy phẳng như nhau) và không bắt clip
  ±0 (M2): chỉ O1 bắt các lỗi đó. Hàm này cũng cho số lệnh lá mà bộ đếm `moved` so (3.1 (1)).
- **O3, golden**: 37 tệp `tests/golden/**` không đổi (0 tệp dự kiến đổi; một tệp đổi là lỗi, không phải golden mới).
- **O4, A/B với `main`**: tệp dò (3.1 (2)) ghi `Debug` của danh sách vẽ mỗi khung ở mọi cảnh (`alloc_probe_flat`: `Flat` × ba loại
  khung; `alloc_probe_scenes`: `Keyed` × ba, `list` × ba, danh sách ảo), kit băm SHA-256; băm của A và B phải giống hệt. C (`c5fa91e`)
  chỉ chạy `alloc_probe_flat`. Danh sách vẽ giống hệt thì đầu vào của bộ vẽ engine giống hệt, nên không cần
  so ảnh GPU (test `offscreen_` vẫn chạy ở CI như cũ).

`pub` mới: **không có**. Mọi thay đổi là `pub(crate)` hay riêng (`Painter` đã là `pub(crate)`, `painter.rs:166`). `paint::paint`,
`PaintInput`, `UiHost`, `UiApp` giữ chữ ký; kiểm bằng `tools/api_surface.py <CODEMAP.json của main> docs/CODEMAP.json` (diff rỗng) và
`tools/rustdoc_surface.py` hai bản. Nếu sau này cần `pub` (vd. P6 ở engine) thì đó là câu hỏi cho chủ dự án trước khi viết mã.

## 5. Kế hoạch kiểm thử

**Đỏ trước** (commit b1, đầu PR b1–b3, chưa đổi mã sản phẩm ngoài `cfg(test)`): test bộ đếm (3.1 (1)) đỏ trên mã hiện hành ở assert
`moved` (≈ 2 × số lệnh thay vì 1 ×), `buffers` (3 thay vì 1 ở `Flat`) và `stack_max` (999 thay vì ≤ 3 ở `Flat` N = 1.000); ghi tên test
và giá trị đỏ vào mô tả PR. Đỏ chỉ trên nhánh: b1–b3 là **một PR** (mục 6), PR chỉ merge khi mọi test xanh, nên `main` và CI của nó
không bao giờ đỏ; không thêm `#[ignore]`. Unit test luật nhóm (dưới) kiểm hợp đồng **không đổi** của `Painter` qua API hiện có
(`set_clip`, `rect`, `text`, `clip_group`, `finish`), nên xanh ngay trên mã hiện hành (test đặc tả) và phải giữ xanh qua b2; không cần
hàm `todo!()` nào.

**Unit test luật nhóm** (viết ở b1, giữ xanh qua b2): clip `None` liền nhau; `Some(a)` → `Some(b)` → `Some(a)` thành ba nhóm; hai clip
chỉ khác dấu số không gộp một nhóm mang clip của lệnh đầu; clip có kích thước NaN bỏ lệnh, clip có gốc NaN cho `Err(Clip(..))`; clip
không diện tích bỏ lệnh; nhóm canvas giữa nhóm đang mở; nhóm cuối được đóng ở `finish`; hai nhóm lỗi thì lỗi đầu thắng; lỗi duyệt
(`NotReconciled`) sau một nhóm lỗi thì lỗi duyệt thắng; có lỗi hoãn thì `retain` đời canvas vẫn chạy.

**Mô hình ngẫu nhiên** (b1, chạy mọi bước sau): ≥ 500 hạt, cây ngẫu nhiên tới 200 nút (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`
lồng có độ lệch, `Label`, `Button` các sắc thái, `TextInput`, `TextArea`, `List`, `VirtualList`, `Canvas` trả `ClipGroup` lồng tới và quá
`MAX_CLIP_DEPTH`, `Modal`, `TabBar`, focus, hover, vô hiệu, nút cỡ 0), và trong test trong crate tiêm clip của `LayoutNode` (NaN, ∞, không
diện tích, xen kẽ hai clip, hai clip chỉ khác dấu số không). So bằng O1 và O2; từ b3, mỗi hạt cũng kiểm bộ đếm 3.1 (1). Bảng ô phủ bắt buộc (như 51 ô của `virtual_list_model`): mỗi luật của 2.1 (a) và (b) có ít
nhất một hạt chạm, test đỏ nếu một ô không được chạm.

**Ngân sách**: bộ đếm (3.1 (1)) `moved`, `buffers`, `heap_changed` xanh từ b2; `stack_max`, `stack_growths` xanh từ b3. Số cấp phát thật
(3.1 (2)) đo bằng tệp dò trên home1 ở commit b2 và b3, ghi vào mô tả PR: b2 đòi `alloc ≤ T + 2` và `realloc ≤ realloc(main) −
(⌈log₂ L⌉ − 1)`; b3 đòi cả hai khoá của cột b3.

**Đột biến** (b4; `changes/U-ALLOC/mutate.py` từ `changes/U-VIRTUAL-LIST/mutate.py`: biên dịch rồi chạy, bốn kết luận, `LỖI HẠ TẦNG`
không tính). Dự kiến **18**, cần ≥ 10 và mọi đột biến bị bắt. M15–M18 chạy cả tệp dò 3.1 (2) trên home1 (cột "tệp dò"); M15 chỉ tệp
dò bắt (chuỗi chữ do widget tạo, bộ đếm của `Painter` không thấy), nên CI bắt 17/18:

| # | Đột biến | Test dự kiến bắt |
|---|---|---|
| M1 | clip đổi mà không mở nhóm mới | O1, unit A→B→A |
| M2 | so clip theo bit (`to_bits` từng trường) thay `==`: hai clip chỉ khác dấu số không bị tách thành hai nhóm (phần NaN của đột biến này không thấy được, 2.1 luật 1) | unit ±0, O1 (tiêm ±0) |
| M3 | lệnh của clip không diện tích đẩy ra cấp trên | unit, O1, O2 |
| M4 | điều kiện diện tích `>= 0` thay `> 0` | unit, O1 |
| M5 | dựng nhóm lỗi thì bỏ nhóm và đi tiếp, không ghi `deferred` (`finish` trả `Ok` thiếu nhóm) | unit nhóm lỗi, unit hai nhóm lỗi, O1 (`Ok` thay `Err`) |
| M6 | giữ lỗi hoãn cuối thay lỗi đầu | unit hai nhóm lỗi |
| M7 | `finish` không đóng nhóm đang mở | O1, golden |
| M8 | `clip_group` không đóng nhóm đang mở | O1, test canvas |
| M9 | thanh cuộn phát ngay khi thăm nút | O1, golden scroll |
| M10 | duyệt con theo thứ tự ngược | O1, golden |
| M11 | nền của tầng không khôi phục khi bỏ tầng (anh em nhận nền của con trước) | O1, test màu chữ |
| M12 | nút lệch tag vẫn có thanh cuộn | O1 (tiêm lệch tag) |
| M13 | `index` tăng ở bước thanh cuộn | O1, golden |
| M14 | có lỗi hoãn thì bỏ `retain` đời canvas | unit `retain` |
| M15 | `label::paint` chép chuỗi thật thêm một lần: `TextPrimitive::new(content.origin, text.to_owned().clone(), …)` | tệp dò: `alloc` = T + 2 + số nhãn > T + 2 (mỗi nhãn thêm một `malloc`; CI không bắt) |
| M16 | `finish` dựng `DisplayList` mới và chuyển lại mọi lệnh của `out` cũ qua `push` đã gắn đếm (lượt chép thứ hai như `main`) | bộ đếm `moved` (CI); tệp dò: `alloc` (+1), `realloc` (+12 ở N = 10.000) |
| M17 | ngăn xếp tầng thay bằng ngăn xếp đẩy cả anh em một lúc (như `main`) | bộ đếm `stack_max`, `stack_growths` (CI); tệp dò: `realloc` (+13 ở N = 10.000). `peak` **không** bắt: ngăn xếp 256 KiB cộng `out` vẫn ≈ 0,58 × |
| M18 | `push` đẩy `primitive.clone()` thay bản gốc (ngoài vết) | bộ đếm `heap_changed` (CI); tệp dò: `alloc` (+T) |

Cổng mỗi bước (home1, `remote-check.sh`): `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`,
`cargo doc` với `-D warnings`, `cargo test --workspace --locked -- --skip offscreen_`, `python3 tools/check_boundaries.py`,
`python tools/generate_codemap.py --check`, `python -m unittest discover -s tools -p "test_*.py"`, test của kit. **Mọi commit thêm,
bớt hay đổi tên test** (đổi số `#[test]` theo tệp và module của CODEMAP): chạy `python tools/generate_codemap.py` rồi `--check` và commit
cả `docs/CODEMAP.md` lẫn `docs/CODEMAP.json` trong chính commit đó, không dồn tới b4.

## 6. Các bước (b1–b3 một PR; mỗi bước khác một PR)

b1, b2, b3 là ba commit (hay nhóm commit) trên **một nhánh và một PR**, như các pha của U-VIRTUAL-LIST: test đỏ của b1 chỉ đỏ trên nhánh,
PR merge khi cả ba bước xong và mọi test xanh. Cổng của từng bước được kiểm và ghi ở commit của bước đó.

| Bước | Nội dung | Xong khi | Diff (ước) | Ai |
|---|---|---|---|---|
| **b0** dò/đo + kit | (1) Kit `changes/U-ALLOC/` theo 3.4 và test của nó, commit **trước** lần đo đầu. (2) Tệp dò `changes/U-ALLOC/probe/` và `probe.sh` (3.1 (2), 4/O4), chỉ API công khai, ngoài `crates/`: CODEMAP không đổi. (3) Dò trên home1, một mình: xác nhận `size_of` QC đã đo (`Primitive` 112, `Step` 16, `TextStyle` 40); `alloc`/`realloc`/byte/`peak`/`minflt` mọi cảnh trên `main` (và `Flat` trên `c5fa91e`); bản thử ghi thẳng của cổng (dưới); chẩn đoán, không phải cổng: đếm `mmap`/`munmap`/`mremap`/`brk` mỗi khung (`strace -c` trên 100 khung) để tìm ~250 trang chưa giải thích (1.3), và biến môi trường glibc (`MALLOC_MMAP_THRESHOLD_`, `MALLOC_TRIM_THRESHOLD_`, `MALLOC_TOP_PAD_`). (4) Ghi số tuyệt đối cho ngân sách `peak` (3.1) theo công thức đã đăng ký | kit có test xanh (gồm ≥ 300 log mô hình, ≥ 2.000 đột biến trường); bảng b0 trong tệp này. **Cổng** (thay cho "H1 + H3 giải thích ≥ 50 %", vốn không có cách tính vì chuỗi được cấp phát xen giữa lúc A2 mọc): bản thử `Painter` ghi thẳng 2.1 (a) **không commit** (như bản thử của QC), đo bằng tệp dò theo 3.2 (ba tiến trình mỗi bản, `taskset -c 5`, N = 10.000): `minflt` và `peak` của bản thử B so `main` A. **Dừng** nếu trung vị `minflt` B/A > 0,6 hay `peak` B/A > 0,6: báo PM, không làm b1. Bằng chứng sơ bộ đã có (QC, một tiến trình): 791 → 0, đỉnh 0,58 ×, test xanh | kit ~800 dòng Python, tệp dò ~250 dòng; sản phẩm 0 | Claude |
| **b1** bộ đếm + oracle (PR b1–b3) | bộ đếm `cfg(test)` (3.1 (1)) gắn vào mã hiện hành và test của chúng (đỏ, ghi tên); module chép `cfg(test)` (O1) và test so sánh, O2, mô hình ngẫu nhiên và ô phủ; unit test luật nhóm (đặc tả, xanh); `generate_codemap.py` rồi `--check` | gate xanh trừ các test bộ đếm đỏ đã liệt kê (ghi tên và giá trị); O1/O2/mô hình/unit luật nhóm xanh trên mã hiện hành; CODEMAP khớp | ≤ 700 dòng (≈ 300 là bản chép), sản phẩm 0 dòng ngoài `cfg(test)` | Codex `main` nếu còn credit, không thì Claude (Phước) |
| **b2** `Painter` ghi thẳng | 2.1 (a) trong `painter.rs` | O1, O2, golden, unit luật nhóm xanh; bộ đếm `moved`, `buffers`, `heap_changed` xanh; tệp dò trên home1: `alloc ≤ T + 2` và `realloc ≤ realloc(main) − (⌈log₂ L⌉ − 1)` | ≤ 150 dòng `painter.rs` | như b1 |
| **b3** duyệt theo độ sâu | 2.1 (b) trong `paint.rs` | như b2, và mọi test xanh (PR merge được); tệp dò: `alloc ≤ T + 2`, `realloc ≤ ⌈log₂ L⌉ + 2`, `peak ≤ 0,6 × main` | ≤ 100 dòng `paint.rs` | như b1 |
| **b4** đột biến + tài liệu | `changes/U-ALLOC/mutate.py` (≥ 10, dự kiến 18), chạy trên home1, M15–M18 chạy cả tệp dò; `//!` của `paint.rs`/`painter.rs` nói bộ gom ghi thẳng; `generate_codemap.py` rồi `--check` | mọi đột biến `BỊ BẮT`, 0 `LỖI HẠ TẦNG` sau chạy lại; CODEMAP khớp | ≤ 350 dòng | soạn: như b1; Claude chạy và đọc |
| **b5** đo | 3.1–3.3 trên home1 một mình: tệp dò (A/B với cả hai tệp, C chỉ `alloc_probe_flat`; băm O4), hai lượt ABBA | bảng kết quả và kết luận theo đúng quy tắc vào tệp này; không đổi ngưỡng | tài liệu + log rút gọn | Claude |
| **b6** (điều kiện) | P6: PR engine `DisplayList::with_capacity` và bump rev ở macon-ui | chỉ mở khi chủ dự án duyệt Q2 **và** b5 cho thấy phần mọc của A4 còn ≥ 10 % thời gian `Flat paint` (theo chẩn đoán b0) | PR riêng hai repo | hỏi trước |

PR b1–b3 và b4 merge theo bằng chứng tất định (bộ đếm 3.1 (1), O1–O3 ở CI) và số đo tệp dò trên home1 (3.1 (2), O4); thời gian chỉ đo
ở b5 trên cây cuối, như WP-MSAA 7.3.

## 7. Rủi ro, câu hỏi cho chủ dự án, điều không làm

### 7.1 Rủi ro

| | Rủi ro | Giảm |
|---|---|---|
| R1 | Lỗi trang chủ yếu đến từ chuỗi (H2), P2 không đạt 3.2; hay 791 → 0 của bản thử QC chỉ là may về bố cục heap | cổng của b0: bản thử ghi thẳng đo theo 3.2 (ba tiến trình), dừng trước khi viết mã |
| R2 | Sai lệch tinh vi khi gộp nhóm (±0, NaN, clip rỗng, thứ tự lỗi) | luật chép từng biểu thức (2.1), O1 + O2 + ô phủ, M1–M14 |
| R3 | ms dời theo bố cục heap dù việc giảm (như uvlist-padfix: cùng mã máy, chênh 2,6 %) | cổng CI là bộ đếm `cfg(test)` tất định trong `Painter`/`paint_into` cùng danh sách vẽ giống hệt (3.1 (1), mục 4); số cấp phát thật và lỗi trang là nghiệm thu đo trên home1 bằng tệp dò (3.1 (2), 3.2); ms theo quy tắc đăng ký, không chọn bản |
| R4 | Xung đột với U-R3/U-P1 (`paint.rs`, `painter.rs` là tệp nóng, `changes/U-ARCH-HARDEN-design.md:198`) | U-R3 chưa có mã; P2 giữ nguyên giao diện `Painter` với `widgets` (`rect`, `text`, `clip_group`, `set_clip`) |
| R5 | Bộ đếm bị luồng khác làm lệch | bộ đếm `cfg(test)` là `thread_local!` như `TRACED`; tệp dò đếm theo luồng, chỉ trong guard, `--test-threads=1` |
| R6 | Đếm khác nhau giữa Ubuntu và Windows (CI) | CI chỉ assert bộ đếm `cfg(test)`: đếm thao tác của mã macon-ui, không phụ thuộc bộ cấp phát hay hệ điều hành; số cấp phát thật, byte và `peak` chỉ đo bằng tệp dò trên home1 (Linux) |
| R7 | Bộ đếm `cfg(test)` chỉ thấy chỗ đã gắn: bộ đệm mới không gắn đếm thì CI không thấy | tệp dò ở commit b2, b3 và b5 là nghiệm thu; M15–M18 chạy cả tệp dò (mục 5); câu hỏi Q5 |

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
- **Q5** (ưu tiên thấp) Có đổi lint workspace `unsafe_code` từ `forbid` sang `deny` (`Cargo.toml:16`) và đặt
  `#![allow(unsafe_code)]` chỉ ở một tệp test đếm cấp phát, để có cổng đếm cấp phát thật trong CI (Ubuntu và Windows)? Đổi `Cargo.toml`,
  ngoài phạm vi WP này. **Khuyến nghị: không** (mặc định): bộ đếm `cfg(test)` (3.1 (1)) cùng tệp dò trên home1 đã đủ cho WP; chỉ xét lại
  nếu sau này hồi quy cấp phát lọt qua bộ đếm mà chỉ home1 thấy (R7).
- **Q6** Cửa sổ home1 một mình: b0 khoảng 2 giờ, b5 tới 2 × 4 giờ đo + biên dịch. **Khuyến nghị**: xếp b5 vào đêm không có phép đo khác.
- **Q7** Đường dựng lại (mục 1.4): làm ở giai đoạn sau của WP này hay WP riêng? **Khuyến nghị**: WP này chỉ cam kết đường vẽ; mục 1.4
  là kiểm kê để lập kế hoạch giai đoạn 2 sau b5.

### 7.3 Điều KHÔNG làm

- Không đổi engine, rev, `Cargo.toml`, `Cargo.lock`, `deny.toml`, `rust-toolchain.toml`, `.github`, ADR; không thêm crate.
- Không thêm `pub`; không đổi chữ ký `paint`, `PaintInput`, `UiHost`, `UiApp`, `Element`.
- Không cache lệnh vẽ qua khung, không segment (U-P1), không dùng bit invalidation để bỏ việc (U-R3).
- Không đặt `#[global_allocator]` hay gọi `mallopt` trong thư viện; bộ cấp phát đếm chỉ ở tệp dò ngoài `crates/`
  (`changes/U-ALLOC/probe/`), biên dịch trong bản sao tạm; không thêm `unsafe` vào workspace.
- Không sửa `tests/bench_rebuild.rs`, `bench_list_frames.rs` (để A/B với `main` và `c5fa91e` đo đúng cùng bench); không sửa golden.
- Không nới ngưỡng, không bỏ vòng, không chạy lại để lấy số đẹp, không chọn bản theo ms.
- Không sửa đường dựng lại trong b1–b5 (mục 1.4 chỉ kiểm kê).

## 8. Giao việc

- **Codex `main` nếu còn credit, không thì Claude (Phước)** (Codex `ta` đang hết credit; nhỏ, rõ, có oracle sẵn): PR b1–b3 (bộ đếm và
  test đỏ theo đặc tả 3.1 và 5, bản chép, mô hình ngẫu nhiên theo danh sách ô; mã theo luật 2.1 từng dòng), soạn `mutate.py` của b4 từ
  danh sách M1–M18. Nếu Claude làm PR b1–b3 thì review chéo do một phiên Claude khác hay Codex khi có credit.
- **Claude** (đo nhiều vòng, phán đoán): b0 (kit có kiểm dữ liệu, dò lỗi trang, phân xử H1–H3, cổng dừng), chạy và đọc đột biến b4, b5
  (hai lượt ABBA một mình, kết luận theo quy tắc), chạy tệp dò ở commit b2, b3; review chéo mỗi PR của Codex.

## 9. Điều chưa kiểm ở bước 0

- Mọi số "chưa đo": phân bổ lỗi trang theo pha, số lời gọi `mmap`/`brk`, số của các cảnh khác `Flat paint` (các số của `Flat paint`
  ở `48725cb` nay là số đo của QC, mục 1.2).
- `--cap-lints=warn` của tệp dò mới chạy trên home1 (Linux); không chạy ở CI nên không cần trên Windows.
- Bộ đếm `cfg(test)` (3.1 (1)) mới là thiết kế: giá trị `main` trong bảng là suy ra từ mã, b1 đo và ghi.
- Hai `realloc` của bộ chứa nhỏ có thể khác ước lượng theo chính sách mọc của `Vec` ở toolchain 1.96.
- Đường dựng lại chỉ được kiểm kê bằng đọc mã (mục 1.4), chưa đếm.
- Cửa sổ thật (bộ vẽ engine, cosmic-text, GPU): ngoài phạm vi, không đo.

## 10. Nhật ký sửa ualloc-plan-fix1

Theo QC độc lập r1 (`pm/macon-engine/results/qc-ualloc-r1.md`, CHẶN) và quyết định của PM. Mỗi mục được kiểm lại bằng mã ở `48725cb`
(engine `b77f1d0`) trước khi sửa; số đo là của QC trên home1. Không mục nào bị bác.

| # | Kiểm | Sửa |
|---|---|---|
| F1 | Đúng: `Cargo.toml:16` `forbid`, `crates/macon-ui/Cargo.toml:10-11`, `tests/bench_tree.rs:27-29` | Theo quyết định PM: cổng CI là bộ đếm `cfg(test)` trong `Painter`/`paint_into` + danh sách vẽ giống hệt (3.1 (1)); đếm cấp phát thật và lỗi trang là nghiệm thu trên home1 bằng tệp dò ngoài `crates/` (3.1 (2)); bỏ `tests/alloc_budget.rs`, `tests/bench_alloc.rs`; sửa tóm tắt, 3.2, kit 3.4.2, mục 5, b0–b4, R3, R5, R6, thêm R7, 7.3, Q5 thành câu hỏi đổi lint (khuyến nghị: không) |
| F2 | Đúng: bản thử (a) `realloc` 18 > 13 ở N = 1.000 vì ngăn xếp còn tới b3 | b2: `alloc ≤ T + 2`, `realloc ≤ realloc(main) − (⌈log₂ L⌉ − 1)` (số mọc của A2, khớp 28 → 18 và 38 → 25); b3: `realloc ≤ ⌈log₂ L⌉ + 2` (3.1, mục 5, mục 6) |
| F3 | Đúng: chuỗi cấp phát xen giữa lúc A2 mọc nên "giải thích ≥ 50 %" không tính được; phép đặt ngưỡng của uvlist-padfix khớp mọi H | Cổng b0 = bản thử ghi thẳng không commit, dừng nếu `minflt` hay `peak` B/A > 0,6; ghi bản thử QC (791 → 0, 0,58 ×, test xanh, một tiến trình) làm bằng chứng sơ bộ; `Step` 16 B, A5 256 KiB/64 trang, `TextStyle` 40 B; đỉnh `main` ở `finish` = 3.764.089 B; nêu ~250 trang chưa giải thích (1.3); bỏ chỗ dẫn uvlist-padfix như bằng chứng riêng của H1 |
| F4 | Đúng: M15 (`String` → `String` là đồng nhất), M2 (NaN không thấy được: `painter.rs:332`, engine `display_list.rs:400-404`) tương đương; M16/M17 không do `peak` bắt; M5 cần định nghĩa | M15 = `to_owned().clone()`; M2 = so theo bit, thấy được qua clip ±0 (`Rect: PartialEq` dẫn xuất); M5 = bỏ nhóm lỗi không ghi `deferred`; M16 định nghĩa qua `push` đã gắn đếm, cột bắt sửa; thêm M18 (`clone` trong `push`, cho bộ đếm `cloned`). Số đột biến: 18 (CI bắt 17, M15 chỉ tệp dò) |
| F5 | Đúng: widget nhận `&mut Painter<'_>`; cache canvas trong runtime (`canvas.rs:170-184`) | O1 = bản chép `paint_into` cũ trên cùng kiểu `Painter` (`Painter::traced`) + bản chép `finish` cũ áp lên vết; hai bên trên app/runtime riêng từ cùng hạt |
| F6 | Đúng: `iter_flat` không đi vào `Clip`/`Viewport` (engine `display_list.rs:845-851`) | O2 = hàm làm phẳng một tầng đi song song với vết; nói rõ O2 không bắt tách/gộp nhóm cùng clip và ±0 |
| F7 | Đúng: b1 đỏ sẽ làm CI của `main` đỏ; `todo!()` trái "0 dòng ngoài `cfg(test)`" | b1–b3 một PR (không `#[ignore]`); unit test luật nhóm là test đặc tả xanh trên mã hiện hành, bỏ `todo!()` |
| F8 | Đúng | 3.2 thêm vế KHÔNG ĐẠT: trung vị B > 1,05 × A ở bất kỳ cảnh nào khác |
| F9 | Đúng: `git grep VirtualList c5fa91e -- crates/macon-ui/src` rỗng | Tách tệp dò: `alloc_probe_flat` (chạy trên C) và `alloc_probe_scenes` (chỉ A/B); kit kiểm log của C không có cảnh danh sách ảo |
| F10 | Đúng | `Step` 16, `TextStyle` 40, P 112, `realloc` `main` 38 (28 ở N = 1.000, khớp 13 + 12 + 13 và 10 + 9 + 9), chuỗi 6–10 B |
| F11 | Đúng | Kỳ vọng 2.1: đỉnh chỉ giảm nhờ bỏ A2 (0,58 × đo sau (a), ≈ 0,51 × ước sau (b)) |
| F12 | Đúng: `paint.rs:365-367` đẩy cả con, lấy ra theo thứ tự trước | Gọi đúng: duyệt trước theo độ sâu, ngăn xếp giữ mọi anh em chờ; (b) đổi tên thành "ngăn xếp tầng" |
| F13 | Đúng | 10.003 ghi là số đo của QC ở `48725cb`; số `ptrace` cũ ghi kèm SHA cũ |
| F14 | Đúng | Định nghĩa chênh cùng bản lớn nhất; chọn rõ quy tắc U-VIRTUAL-LIST phần 2 thay WP-MSAA 7.3 (không có A') |
| F15 | Đúng | Mọi commit thêm/bớt test chạy `generate_codemap.py` rồi `--check`, commit cả hai tệp (mục 5); b0 không thêm tệp nào trong `crates/` |
| F16 | Đúng | Người làm PR b1–b3 và soạn b4: Codex `main` nếu còn credit, không thì Claude (Phước) (mục 6, 8) |

Ngoài QC: `Cargo.toml:13` → `:12` (dòng ghim engine); `rebuild_by_clone` trỏ `app.rs:2190`; băm O4 do kit tính bằng `hashlib` (không
thêm crate); trích dẫn quy tắc U-VIRTUAL-LIST sửa thành `:18-19`.

Chưa kiểm ở lượt sửa này: bộ đếm `cfg(test)` mới là thiết kế (số `main` trong bảng 3.1 (1) suy ra từ mã); `realloc` ~12 và đỉnh 0,51 ×
sau (b) là ước; `--cap-lints=warn` chỉ QC chạy, chưa chạy với hai tệp dò tách; đột biến mới chỉ phân tích trên giấy.

## 11. Kết quả b0

**Cổng b0: TIẾP TỤC** (không dừng). Bản thử ghi thẳng B so `main` A ở `Flat paint`, N = 10.000, ba tiến trình mỗi bản: trung vị
`minflt` B/A = 0/791 = **0**, `peak` B/A = 2.191.033/3.764.089 = **0,582** (≤ 0,6). Ngưỡng đã đăng ký không đổi.

### 11.1 Lượt đo

- home1 một mình, 2026-12-20 05:21–05:36 UTC; `taskset -c 5`, `nice -n 10` (của `remote-check.sh`), release,
  `RUSTFLAGS=--cap-lints=warn`; rustc 1.96.0 (`ac68faa20`), glibc 2.35, THP `madvise`. Lúc mở: loadavg 0,04, `ps` không có tiến trình
  bận (stdout và stderr của `b0.sh`: `changes/U-ALLOC/b0/b0-console.txt`). Trước mỗi lần chạy tệp dò kit chờ loadavg 1 phút < 1,0; số thấy được 0,90–0,99, phần lớn là trung bình trượt của chính lần chạy
  một lõi liền trước (3.3 đặt 0,30 cho bench ms, không cho tệp dò). Trung vị theo tiến trình giống hệt nhau giữa ba tiến trình (trừ một ô
  `minflt`, 11.2), nên không thấy ảnh hưởng của tải.
- Kit: commit `d49c2ce`, băm kit `46457e7b16dec06614be5d7cd46b32c2b337df015e30b8e50909814464a393e4` (ghi trong mọi log). Bản: A =
  `main` `4b490f3` (mã giống `48725cb`, chỉ thêm tệp này); B = A + bản thử `Painter` ghi thẳng 2.1 (a) của QC, **không commit
  vào mã** (diff lưu làm bằng chứng ở `changes/U-ALLOC/b0/p2a-trial.patch`, chỉ sửa `crates/macon-ui/src/painter.rs`; sha256
  `87a94d96a8997176e0007e6d78baf1350f8c8f5c0c2f8ebd02421083dbe51195`, kit ghi vào `@reg`); C = `c5fa91e` (chỉ
  `alloc_probe_flat`).
- Phiên `b0.sh`: `b0-count.log` (mọi cảnh, ba tiến trình mỗi bản, 81 lần chạy), `b0-dump.log` (O4, 29), `b0-mark.log` (`strace`, A
  và B `Flat paint`), năm log biến môi trường glibc (A và B `Flat paint`, ba tiến trình), `calib.txt`. Mọi lần chạy thoát 0; kit nhận
  mọi log (kiểm băm từng lần chạy, SHA đăng ký, băm kit, `alloc` = T + hằng số của bản ở `Flat paint`).
- Log: `changes/U-ALLOC/b0/b0-logs.tar.gz` (sha256 `44498a89e2ba8ca2acd29289e52eecaa41822bf23a633cd78c8a4583dacc6f9e`, bản đã
  ẩn danh hoá đường dẫn thư mục nhà ở ualloc-b0-fix2; bản gốc `a28792cc…`, số đo không đổi: mục 13). Log b0 là
  **định dạng v0** (không có `@plan`, `@stop` không có `reason`), đo bằng kit `d49c2ce`. Kiểm lại bằng **kit ghim ở `d49c2ce`**: `git
  archive d49c2ce changes/U-ALLOC | tar -x -C <thư mục mới>`, giải nén log vào một thư mục mới khác, rồi `python <thư mục
  mới>/changes/U-ALLOC/probe.py gate work/b0-count.log --sha A=4b490f398041926e8af92a50a54af5f5a4c3c01f --sha
  B=4b490f398041926e8af92a50a54af5f5a4c3c01f --sha C=c5fa91e7866ef1eb2d1b653bc70e329c4138bfda --kit 46457e7b… --const A=4 --const B=2
  --const C=4` (đổi `gate` thành `table`, `verdict`, `o4`, `budget`; `strace` chỉ với hai tệp `…-flat_paint.txt`). Đầu ra đầy đủ:
  `changes/U-ALLOC/b0/check-d49c2ce.txt`. Kit sau ualloc-b0-fix1 (mục 12) từ chối log v0 ở chỗ thiếu `@plan`; cờ `--v0-log` đọc
  đúng tám log b0 này (khớp sha256 từng tệp) với kế hoạch lấy theo `b0.sh`, cần thêm `--patch A=- --patch B=87a94d96… --patch C=-`,
  và cho cùng kết quả (`b0/check-v0.txt`, test `test_probe.V0Logs`).
- Bỏ đi, không tính: các lần chạy khói `UALLOC_FRAMES=3` khi viết kit (kit từ chối: số khung ≠ 100); lần mở phiên đầu dừng ở dòng
  `set -o pipefail` vì bản chép kit cục bộ có CRLF (blob trong commit là LF), chưa lần chạy nào bắt đầu.

### 11.2 Số đo

`size_of` (cả A, B, C): `Primitive` 112, `TextPrimitive` 112, `RectPrimitive` 88, `TextStyle` 40, `ClipGroup` 32, `DisplayList` 40,
`Step` 16 (bản sao hình dạng của `paint::Step` riêng tư, như QC). Khớp QC.

Mỗi ô là trung vị của ba trung vị theo tiến trình (mỗi tiến trình: trung vị qua 100 khung), trong ngoặc là nhỏ nhất…lớn nhất qua
mọi khung của mọi tiến trình khi khác nhau (`probe.py table`; ví dụ 78,5 = trung vị(275; 0; 78,5) ở A `keyed_rebuild_same`).
"byte" là tổng byte xin trong khung; `peak` là đỉnh byte sống trong khung trừ lúc bắt đầu; "huỷ" là `minflt` của lượt `take_draw` và
huỷ danh sách (chỉ cảnh `UiApp` + `FakeHost`). T, L là số `TextPrimitive` và số lệnh của danh sách vẽ.

| Bản | Cảnh | alloc | realloc | dealloc | byte | peak | sống cuối | minflt | huỷ | T | L |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| A | flat_paint | 10003 | 38 | 3 | 7957561 | 3764089 | 1928889 | 791 | 0 | 9999 | 14999 |
| A | flat_rebuild_same | 75032 | 114 | 65032 | 27095359 | 11185030 | 1928889 | 0 (0…1395) | 0 | 9999 | 14999 |
| A | flat_rebuild_churn | 75073 (75055…75091) | 114.5 (114…115) | 65071 (65059…65083) | 30138123 (27096351…33179895) | 12706416 (11185222…14227610) | 1928899 (-1113099…4970897) | 0 (0…234) | 0 | 10001 (9999…10003) | 15001 (14999…15003) |
| A | flat1k_paint | 1003 | 28 | 3 | 958014 | 467326 | 237758 | 53 | 0 | 999 | 1499 |
| A | keyed_paint | 7504 | 36 | 3 | 7531854 | 3731598 | 1896398 | 519 | 0 | 7500 | 10001 |
| A | keyed_rebuild_same | 135115 | 2594 | 127614 | 26445511 | 11976605 | 1896398 | 78.5 (0…1532) | 0 | 7500 | 10001 |
| A | keyed_rebuild_churn | 135170.5 (135136…135205) | 2597.5 (2596…2599) | 127668 (127648…127688) | 27349497.5 (26586399…28112596) | 12358974 (11976449…12741499) | 1896418.5 (1132216…2660621) | 137.5 (0…1102) | 0 | 7501.5 (7500…7503) | 10003 (10001…10005) |
| A | list_unchanged | 5179 | 47 | 5179 | 4010560 | 1903285 | 0 | 0 | – | 5031 | 5033 |
| A | list_scroll | 257159 (257153…257159) | 9126 | 257159 (257156…257159) | 48392849 (48391791…48392868) | 5644818 | 0 (-492…492) | 0 (0…610) | – | 5032 (5031…5032) | 5035 (5034…5035) |
| A | list_rebuild_labels | 297989 | 16996 | 297989 | 57393375 | 7539518 | 0 | 0 (0…948) | – | 5012 | 5014 |
| A | virtual_wheel | 596 (587…596) | 35 | 596 (589…596) | 56328 (55630…56334) | 23876 | 0 (-496…496) | 0 (0…2) | – | 12 (11…12) | 16 (15…16) |
| B | flat_paint | 10001 | 25 | 1 | 4287689 | 2191033 | 1928889 | 0 | 0 | 9999 | 14999 |
| B | flat_rebuild_same | 75030 | 101 | 65030 | 23425487 | 11185030 | 1928889 | 0 (0…297) | 0 | 9999 | 14999 |
| B | flat_rebuild_churn | 75071 (75053…75089) | 101.5 (101…102) | 65069 (65057…65081) | 26468251 (23426479…29510023) | 12706416 (11185222…14227610) | 1928899 (-1113099…4970897) | 0 (0…204) | 0 | 10001 (9999…10003) | 15001 (14999…15003) |
| B | flat1k_paint | 1001 | 18 | 1 | 499406 | 254142 | 237758 | 0 | 0 | 999 | 1499 |
| B | keyed_paint | 7502 | 23 | 1 | 3861982 | 1961934 | 1896398 | 0 | 0 | 7500 | 10001 |
| B | keyed_rebuild_same | 135113 | 2581 | 127612 | 22775639 | 11976605 | 1896398 | 0 (0…1492) | 0 | 7500 | 10001 |
| B | keyed_rebuild_churn | 135168.5 (135134…135203) | 2584.5 (2583…2586) | 127666 (127646…127686) | 23679625.5 (22916527…24442724) | 12358974 (11976449…12741499) | 1896418.5 (1132216…2660621) | 0 (0…1493) | 0 | 7501.5 (7500…7503) | 10003 (10001…10005) |
| B | list_unchanged | 5144 | 31 | 5144 | 2166240 | 1113781 | 0 | 0 | – | 5031 | 5033 |
| B | list_scroll | 257122 (257117…257122) | 9110 | 257122 (257119…257122) | 46548305 (46547359…46548324) | 5644818 | 0 (-492…492) | 0 (0…578) | – | 5032 (5031…5032) | 5035 (5034…5035) |
| B | list_rebuild_labels | 297985 | 16981 | 297985 | 55555151 | 7539518 | 0 | 0 (0…949) | – | 5012 | 5014 |
| B | virtual_wheel | 580 (572…580) | 32 | 580 (573…580) | 52856 (52270…52862) | 23876 | 0 (-496…496) | 0 (0…2) | – | 12 (11…12) | 16 (15…16) |
| C | flat_paint | 10003 | 38 | 3 | 7957561 | 3764089 | 1928889 | 791 | 0 | 9999 | 14999 |
| C | flat_rebuild_same | 75032 | 114 | 65032 | 27095359 | 11185030 | 1928889 | 0 (0…1395) | 0 | 9999 | 14999 |
| C | flat_rebuild_churn | 75073 (75055…75091) | 114.5 (114…115) | 65071 (65059…65083) | 30138123 (27096351…33179895) | 12706752 (11185558…14227946) | 1928899 (-1113099…4970897) | 0 (0…1728) | 0 | 10001 (9999…10003) | 15001 (14999…15003) |
| C | flat1k_paint | 1003 | 28 | 3 | 958014 | 467326 | 237758 | 53 | 0 | 999 | 1499 |

Trung vị theo tiến trình của sáu đại lượng (`alloc`, `realloc`, `dealloc`, byte, `peak`, `minflt`; `minflt` là đầu vào của 3.2) giống
hệt nhau qua ba tiến trình ở mọi bản và mọi cảnh, trừ đúng một chỗ: `minflt` của A `keyed_rebuild_same` 275 / 0 / 78,5 (B 0 / 0 / 0).

O4: A và B cùng băm ở cả 11 cảnh × 100 khung (lệch 0); A và C cùng băm ở 4 cảnh `Flat` × 100 khung; băm của mỗi bản giống nhau giữa
các tiến trình. C giống A ở mọi số đếm của `Flat paint`: chênh `Flat paint` giữa `c5fa91e` và `main` (#56) không nằm ở số cấp phát
hay lỗi trang của khung vẽ.

Tham khảo, không phải kết luận của b5 (B ở đây là bản thử, không phải cây cuối): quy tắc 3.2 áp lên bản thử ra **ĐẠT**; `probe.py
budget --stage b2` đạt mọi dòng (`alloc ≤ T + 2`, `realloc` 25 ≤ 38 − 13, `peak`, mọi cảnh khác `alloc` và `peak` không lớn hơn A);
`--stage b3` không đạt đúng một dòng như đã biết (`realloc` 25 > ⌈log₂ 14.999⌉ + 2 = 16: ngăn xếp A5 còn tới b3).

### 11.3 So với QC r1

Mọi số của QC (`qc-ualloc-r1.md`, bảng "Số đo của QC") lặp lại đúng từng đơn vị, nay với ba tiến trình ghim lõi thay vì một: `main`
`alloc` 10.003 / 1.003, `realloc` 38 / 28, `dealloc` 3, `peak` 3.764.089 / 467.326 B, sống cuối 1.928.889 / 237.758 B, `minflt` 791 /
53; bản thử `alloc` 10.001 / 1.001, `realloc` 25 / 18, `dealloc` 1, `peak` 2.191.033 / 254.142 B, `minflt` 0 / 0; `size_of` như trên.
Mới so với QC: các cảnh `Keyed`, `list`, danh sách ảo và hai đường dựng lại (bảng 11.2), `strace` và biến môi trường (11.5).

### 11.4 Ngân sách `peak` tuyệt đối (3.1)

`peak` của `main` ở `Flat paint` N = 10.000 = 3.764.089 B, nên ở b3 và b5: `peak` ≤ 0,6 × 3.764.089 = 11.292.267/5 = 2.258.453,4 B,
tức **≤ 2.258.453 B** (kit so phân số đúng). Các khoá khác theo công thức đã đăng ký, với số của `main` ở bảng 11.2: `realloc` b2 ≤ 38 −
13 = 25, b3 ≤ 14 + 2 = 16 (N = 10.000); mọi cảnh khác `alloc`, `peak` không lớn hơn cột A.

### 11.5 Chẩn đoán lỗi trang (~250 trang của 1.3), không phải cổng

`strace` (`b0-mark.log`): dấu `statx("/UALLOC-MARK/…")` quanh khoảng khung (`handle(RedrawRequested)`) và khoảng huỷ (`take_draw` +
huỷ danh sách), 100 khung đo, chỉ đếm lời gọi của luồng đặt dấu:

| Bản | Khoảng khung | Khoảng huỷ |
|---|---|---|
| A `Flat paint` | 0 lời gọi bộ nhớ (`brk`, `mmap`, `munmap`, `mremap`, `madvise`, `mprotect`) | đúng 1 `madvise(…, 4.456.448, MADV_DONTNEED)` mỗi khung (100/100) = **1.088 trang**; `minflt` 0 |
| B `Flat paint` | 0 | 0 |

(`brk`/`mmap` khác của tiến trình nằm ngoài hai khoảng: khởi động, dựng cây, khung khởi động.) Luồng test cấp phát ở arena phụ của
glibc (không phải `brk`), nên trả bộ nhớ là `madvise` lên đỉnh heap của arena.

Biến môi trường glibc, `Flat paint`, `minflt` mỗi khung (trung vị; giống hệt nhau qua 100 khung × 3 tiến trình):

| Biến | A | B | B/A |
|---|---:|---:|---:|
| (không đặt) | 791 | 0 | 0 |
| `MALLOC_TRIM_THRESHOLD_=1073741824` | 822 | 411 | 0,50 |
| `MALLOC_MMAP_THRESHOLD_=131072` | 822 | 411 | 0,50 |
| `MALLOC_MMAP_THRESHOLD_=33554432` | 790 | 379 | 0,48 |
| `MALLOC_TOP_PAD_=67108864` | 0 | 0 | – |
| cả ba (`TRIM` 1 GiB, `TOP_PAD` 64 MiB, `MMAP` 32 MiB) | 0 | 0 | – |

Đọc từ số đo:

1. H1 dạng "khối lớn hơn ngưỡng `mmap`" bị loại cho cấu hình mặc định: không có `mmap`/`munmap`/`mremap` nào mỗi khung. Cơ chế đo được
   là **một lần trim đỉnh arena ở lượt huỷ** (1.088 trang), rồi khung sau chạm lại **791** trang trong vùng đó.
2. H1 + H2 + H3 ≈ 1.040 trang không cộng được: A5 (H3, 64 trang) được giải phóng trước khi A4 đầy (1.2), nên A4 dùng lại vùng của nó;
   đỉnh khung là 3.764.089 B byte xin = A2 + A4 (2 × 16.384 × 112 = 3.670.016 B) + 94.073 B chữ, ≈ 919 trang (chưa kể đầu khối của
   `malloc`, các khối chữ 32 B thì ≈ 974). Phần còn lại giữa ~919–974 và 791 là phần đỉnh khung nằm dưới điểm trim (không bị trả về);
   b0 **không** tách thêm (cần `malloc_info` hay gdb).
3. B không trả trang nào ở lượt huỷ, nên khung sau không lỗi trang: bỏ A2 làm mất trim, không phải chỉ bớt 448 trang. Suy luận, chưa
   kiểm: `mallopt(3)` nói glibc nâng ngưỡng `mmap` lên cỡ khối `mmap` lớn nhất đã giải phóng và đặt ngưỡng trim = 2 × ngưỡng đó; vùng
   trống ở đỉnh sau lượt huỷ của B (A4 + chữ ≈ 1,9 MB) dưới ngưỡng, của A (4,46 MB) trên ngưỡng. Bảng biến môi trường khớp: đặt bất kỳ
   biến ngưỡng nào thì tắt ngưỡng động, B lên 379–411 lỗi trang (≈ 0,5 × A); chỉ `TOP_PAD` 64 MiB (heap luôn dư đỉnh, không trim) cho 0
   ở cả hai.
4. Hệ quả cho R1: 0 của B **tất định** ở N = 10.000 với glibc 2.35 mặc định (3 tiến trình × 100 khung, cả `flat1k` và `keyed_paint`), không
   phải may bố cục ngẫu nhiên; nhưng là hiệu ứng ngưỡng. Ở N lớn hơn, hay khi ứng dụng đặt `MALLOC_*`, B vẫn có thể lỗi trang; với ngưỡng
   cố định B/A đo được 0,48–0,50, vẫn ≤ 0,6. "Đặt cố định ngưỡng `mmap` và `trim` thì lỗi trang gần như hết" của uvlist-padfix (1.3)
   chỉ lặp lại khi có `TOP_PAD`; `TRIM` hay `MMAP` riêng lẻ làm A **tăng** (822). Không biết chính xác biến uvlist-padfix đã đặt.

### 11.6 Kit (3.4)

Test của kit (`python3 -m unittest -v test_measure test_probe test_run` trong `changes/U-ALLOC/`): home1 (Python 3.10.12) **39 test OK**
trong 465 s, gồm hai test đầu-cuối `EndToEnd` (cargo, rustc giả; chỉ chạy trên Linux); Windows: OK, bỏ qua đúng hai test đó.

| Phần | Số |
|---|---|
| Mô hình tham chiếu, thời gian (3.3) | 900 cặp log: ĐẠT 300, KHÔNG ĐẠT 300, CHƯA ĐỦ DỮ LIỆU 300; vế hai của KHÔNG ĐẠT chạm 112 lần; trung vị đúng +2 % chạm 600 lần |
| Mô hình tham chiếu, tệp dò (cổng b0, 3.2) | 2.749 bộ log: cổng DỪNG 1.547, TIẾP TỤC 1.202; 3.2 ĐẠT 339, KHÔNG ĐẠT 2.110, CHƯA ĐỦ 300; biên 0,6 đúng 627 lần |
| Đột biến, thời gian, kiểm băm | 2.100: từ chối 2.091, không tốt lên 9 (đổi chỗ hai dòng giống hệt), miễn 0 |
| Đột biến, thời gian, không kiểm băm | 2.100: từ chối 1.374, không tốt lên 725, miễn 1 (đổi chỗ số đo cùng ca giữa hai lần chạy, danh sách miễn có lý do) |
| Đột biến, tệp dò, kiểm băm | 2.100: từ chối 2.087, không tốt lên 13 (chỉ đổi mã phiên, định danh vô nghĩa), miễn 0 |
| Đột biến, tệp dò, không kiểm băm | 2.100: từ chối 1.739, không tốt lên 361, miễn 0 |

Mười loại đột biến mỗi nhóm (xoá dòng, nhân đôi, đổi nhãn, đổi khoá, đổi đơn vị hay số khung, đổi SHA, chèn NaN, đảo thứ tự, cắt cụt,
đổi chỗ số đo), mỗi loại 184–243 lần. Không đột biến nào **trong mười toán tử mức trường này** làm kết luận tốt lên. Tập toán
tử đó không có toán tử mức khối (xoá, nhân đôi, đảo cả khối lần chạy, bỏ cảnh, cắt ở ranh giới kèm `@stop` hợp lệ, đổi cấu hình), và
mô hình tham chiếu cùng giả định "đủ cảnh" với parser, nên không bắt được CE1–CE3 của QC ualloc-b0 r1 (F5). Bảng trên là số của kit
`d49c2ce`; số của kit sau sửa ở mục 12.

Chi tiết cách chạy thêm ở b0 (không đổi ngưỡng nào của 3.2, 3.3):

- Thước đo `tải_ngoài` (3.3) tự kiểm với dung sai: rảnh < 0,3, một tiến trình bận |x − 1| ≤ 0,3, hai |x − 2| ≤ 0,3. Đo ở b0: rảnh
  0,051, một 1,049, hai 2,052: **dùng được** cho b5.
- Lượt ms dừng ở 12 vòng sạch (`@stop reason=rounds`), hết 4 giờ (`deadline`) hay tải (`load`); kit đọc lại log của chính lượt để đếm
  vòng sạch.
- Tệp dò chờ loadavg < 1,0 trước mỗi lần chạy (số đếm tất định; 0,30 của 3.3 chỉ cho bench ms).
- `flat_rebuild_churn` đổi trạng thái qua `app_mut()` thay vì `post` (chữ ký `post` của `c5fa91e` khác `main`).
- Tệp dò in một dòng trống trước dòng `UALLOC` đầu (libtest in `test <tên> ... ` không xuống dòng); parser bench ms bỏ tiền tố đó.
- Mỗi lần chạy ghi băm SHA-256 của chính nó ở `@end`; mã phiên 32 hex cùng thời điểm bắt đầu tính bằng ns chống nộp lại cùng một lượt.

### 11.7 Chưa kiểm ở b0

- Cơ chế "ngưỡng trim động" ở 11.5 (3) là suy luận từ `mallopt(3)` và bảng biến môi trường, chưa kiểm bằng `malloc_info`/gdb; phần
  ~128–183 trang giữa đỉnh khung và 791 chưa tách.
- `strace` chỉ chạy cho `Flat paint` A và B ở cấu hình mặc định; biến môi trường chỉ ở `Flat paint`. Cảnh khác và N khác 1.000, 10.000
  chưa dò.
- Bản thử B là diff của QC (chỉ 2.1 (a)), không phải mã b2: b2, b3 đo lại bằng tệp dò theo 3.1.
- Ba tệp `.rs` của tệp dò không theo `rustfmt` mặc định (vài dòng > 100 cột; `rustfmt --check --edition 2024` báo khác). Chúng nằm
  ngoài workspace nên `cargo fmt --check` không xét; định dạng lại thì đổi băm kit mà mọi log b0 đã ghi, nên để tới lần sửa kit sau.
- Không đo ms (b5).

## 12. Nhật ký sửa ualloc-b0-fix1

Theo QC độc lập ualloc-b0 r1 (`pm/macon-engine/results/qc-ualloc-b0-r1.md`, CẦN SỬA, không CHẶN). QC xác nhận số đo b0 và cổng
TIẾP TỤC đúng: **không đo lại, kết quả b0 (mục 11) không đổi**. Lỗi nằm ở kit sẽ kết luận ở b2, b3, b5. F1 và F2 là hai lớp lỗi đã gặp ở
WP-PATH b9 (r1 Chặn #1, r5 Chặn #2), nên sửa bằng thiết kế (kế hoạch ghi trong log, đòi đủ tập đã đăng ký; 3.4 mục 6), không vá từng ca.
Mỗi mục được kiểm bằng mã thật ở kit `d49c2ce` trước khi sửa (cột "Kiểm"); không mục nào bị bác.

| # | Kiểm (kit `d49c2ce`) | Sửa |
|---|---|---|
| F1 | Đúng. CE2 chạy lại: `b0-count.log` cắt trước lần chạy `alloc_probe_scenes` đầu, `@stop runs=39` ⇒ `TIẾP TỤC`, `ĐẠT`. CE3 (log tổng hợp): đủ cảnh ⇒ 3.2 `KHÔNG ĐẠT`; bỏ `keyed_paint` của cả A và B ⇒ `ĐẠT`; bỏ riêng của B ⇒ `ĐẠT`; `budget` không có dòng `keyed_paint` khi thiếu | `run.py` ghi `@plan labels= scenes= procs= probe_order=v1` sau `@reg`, `@stop runs= reason=done\|load\|error`, thoát mã 3 khi dừng sớm. `probe.parse` ép mỗi lần chạy đúng phần tử của `probe_order` (một nguồn, chuyển từ `run.py` sang `probe.py`) và chỉ đọc log `reason=done` đủ lần chạy. `require()` (gọi trong `gate`, `verdict`, `budget`, `o4`) đòi mọi cảnh của `scenes_for(nhãn)` cho A và B (C chỉ cảnh Flat), đúng 3 tiến trình (`o4`: 1). Test: `Regression.test_ce2_truncated_at_run_boundary`, `test_ce3_missing_scene_never_passes`, `Format.test_plan_and_stop`, `V0Logs.test_v0_only_for_committed_logs` (CE2 trên log thật) |
| F2 | Đúng. CE1 chạy lại: `gate`/`verdict` trên `b0-env-toppad.log` ⇒ `TIẾP TỤC`, `ĐẠT` (A = 0, B = 0); `b0-env-trim`, `-mmap32m`, `-mmap128k`, `-all` cũng ra `TIẾP TỤC`/`ĐẠT` (`b0/check-d49c2ce.txt`); log tổng hợp `mode=dump` ba tiến trình ⇒ 3.2 `ĐẠT` | `require()` đòi `mode=count` (`o4`: `dump`) và `REGISTERED` = `env=-`, `rustflags=--cap-lints=warn`, `cpu=5`. Cổng: trung vị A = 0 và B = 0 (minflt hay peak) ⇒ `CHƯA ĐỦ DỮ LIỆU` (A = 0 mà B > 0 vẫn là `DỪNG`). Test: `Regression.test_ce1_misconfigured_log`, `Format.test_registered_config`, `test_gate_zero_denominator`, `V0Logs.test_v0_env_and_mark_logs_give_no_conclusion` (CE1 trên log thật) |
| F3 | Đúng. CE5 chạy lại: `check` không `--sha`/`--kit` ⇒ `TIẾP TỤC`, `ĐẠT`; không có `--patch` | `--kit`, `--sha`, `--patch NHÃN=<64 hex>\|-` bắt buộc cho **mọi** nhãn có `@reg` (thiếu hay thừa nhãn: từ chối); `measure.py` bắt buộc `--kit` và thêm `--patch` A, B. Test: `Format.test_sha_patch_kit_mandatory_for_every_label`, `test_cli_requires_registration`, `test_measure.Format.test_registered_sha_and_kit_must_match`, `test_cli_requires_kit` |
| F4 | Đúng: manifest không có băm kit hay băm tệp dò; thân lần chạy có `Compiling` và `Running … target/probe-B/` dưới nhãn A vẫn được nhận | `prepare` ghi `kit` và `probe_files` (sha256 từng tệp dò đã chép) vào `trees-probe.json`; `read_manifest` (mọi `probe`/`timing`) từ chối khi băm kit hiện tại khác, hay tệp trong bản sao khác tệp kit. Parser từ chối dòng `Compiling` và đòi đúng một dòng `Running tests/<tệp>.rs (…/target/probe-<nhãn>/…)`. Log b0: 0 `Compiling`, mọi lần chạy (81 + 29 + 4 + 5 × 8) đúng một `Running` đúng nhãn. Test: `Format.test_cargo_lines_checked`, `test_run.EndToEnd.test_probe_refuses_when_kit_or_probe_file_changed` |
| F5 | Đúng: `gen` chỉ hai cảnh luôn đủ, toán tử chỉ mức dòng | Mô hình sinh log **đủ 11 cảnh** có `@plan` (30 % là hai log, mỗi nhãn một log), nhánh "TỪ CHỐI" (thiếu cảnh trong kế hoạch, dừng sớm, B thiếu cảnh, sai cấu hình, hai tiến trình, `size_of` khác, tiến trình từ hai phiên, kế hoạch thiếu B, chế độ dump/mark). Đột biến mức khối (10 toán tử: xoá, nhân đôi, đảo khối; đảo thân cùng nhãn và cảnh; bỏ một cảnh; bỏ cảnh khỏi kế hoạch; cắt ở ranh giới kèm `@stop` hợp lệ; đổi `env`/`cpu`/`rustflags`/`mode`; đổi `procs` của kế hoạch; bỏ nhãn khỏi kế hoạch), log viết lại đúng định dạng với `seq` và băm tính lại. Sửa câu 11.6 |
| F6 | Đúng: `o4` luôn thoát 0, cảnh thiếu bị bỏ qua | `o4` in `O4: GIỐNG HỆT \| LỆCH \| CHƯA ĐỦ DỮ LIỆU`, mã thoát 0 / 1 / 2; đòi đủ cảnh, đủ 100 băm mỗi bên. Test: `Format.test_o4` |
| F7 | Đúng: thứ tự lần chạy không bị kiểm; `sizes` tuỳ chọn; tiến trình gộp từ nhiều phiên | Thứ tự ép theo `@plan` (F1); `require()` đòi `sizes` của mỗi nhãn và `size_of` bằng nhau, ba tiến trình của một (nhãn, cảnh) cùng một phiên. Test: `Format.test_plan_and_stop`, `test_processes_from_two_sessions_rejected`, `test_sizes_required_and_equal` |
| F8 | Đúng: T, L đổi giữa các khung của `keyed_paint` được nhận | Thêm: T, L hằng qua các khung ở `flat_paint`, `flat1k_paint`, `keyed_paint`; `alloc ≥ 1 ⇒ bytes ≥ 1`. Ghi rõ (`probe.py`, `kitlog.py`, 3.4 mục 6) băm chỉ chống sửa nhầm. Test: `Format.test_cheap_invariants` |
| F9 | Đúng: tệp strace không có dấu nào ⇒ `({}, 0)`, không báo lỗi | `strace_summary` ghép cặp dấu mở/đóng theo luồng, đòi mỗi khoảng `frame` (và `drop` khi cảnh có lượt huỷ) của khung 0..99 có đúng một cặp, không thì từ chối; cảnh lấy từ tên tệp của `run.py` (tệp `sizes` bị từ chối). Hai tệp b0: dấu đủ 100/100 cả hai khoảng, số đếm như 11.5. Test: `Strace` |
| F10 | Đúng: patch chỉ ở thư mục tạm của người viết | `changes/U-ALLOC/b0/p2a-trial.patch` (sha256 blob trong commit `87a94d96…`, khớp `@reg` B) và `b0/b0-console.txt` (stdout + stderr của `b0.sh`, 917 dòng). Không thuộc `KIT_SUFFIXES` |
| F11 | Đúng | 11.2: "trung vị của ba trung vị theo tiến trình"; 11.1: lệnh kiểm lại ghim kit `d49c2ce`, log b0 là định dạng v0 |
| F12 | Đúng, không phải lỗi kit (kit làm đúng quy tắc đăng ký 3.2) | **Không sửa kit, không đổi ngưỡng.** Câu hỏi cho PM, phải quyết **trước b5** (trước khi thấy số b5): ở 7/11 cảnh trung vị `minflt` của A là 0, nên 1,05 × 0 = 0 và chỉ một tiến trình B có trung vị 1 trang là ra CHƯA ĐỦ DỮ LIỆU, trung vị B ≥ 1 là KHÔNG ĐẠT. Giữ nguyên hay đăng ký lại (ví dụ thêm sàn tuyệt đối) |

**Log b0 (định dạng v0).** Kit đổi nên băm kit đổi (`46457e7b…` ở `d49c2ce`, `1fcf2d20…` sau lượt sửa này). Log b0 giữ
nguyên, đã đo với kit `d49c2ce` và được kiểm bằng kit đó (11.1). Kit mới từ chối chúng ở đúng chỗ thiếu: `dòng 7: thiếu @plan`. Cờ
`--v0-log` là đường đọc tương thích **chỉ** cho tám log b0 đã commit (`V0_LOGS`: sha256 từng tệp, kế hoạch lấy theo lệnh của `b0.sh`;
log sửa hay cắt thì không khớp, bị từ chối). So với kit `d49c2ce` (`b0/check-d49c2ce.txt` và `b0/check-v0.txt`, `diff` hai tệp):
`table`, `gate`, `verdict`, `budget --stage b2/b3` trên `b0-count.log` và `o4` A/B, A/C trên `b0-dump.log` **giống từng dòng**
(`TIẾP TỤC`, `ĐẠT`, b2 đạt mọi dòng, b3 không đạt đúng `realloc 25 > 16`, O4 lệch 0 ở 11 + 4 cảnh), chỉ thêm dòng `O4: GIỐNG HỆT`; test
`V0Logs.test_v0_results_equal_kit_d49c2ce` so từng dòng. Khác có chủ ý: `gate`/`verdict` trên năm log biến môi trường và `b0-mark.log`
nay bị từ chối (cấu hình khác đăng ký), trước đó ra `TIẾP TỤC`/`ĐẠT` (CE1); `strace` in thêm số dấu đủ.

**Test đỏ trên kit cũ.** Test hồi quy viết theo định dạng mới (`@plan`, `check(…, patch)`) nên không chạy nguyên văn trên `d49c2ce`;
bằng chứng đỏ là cùng các phản ví dụ chạy trên kit `d49c2ce` (cột "Kiểm"): CE1, CE2, CE5 ⇒ `TIẾP TỤC`/`ĐẠT`; CE3 ⇒ `ĐẠT`; dump ba
tiến trình ⇒ `ĐẠT`; `Compiling`/`Running` sai nhãn, T đổi ở `keyed_paint` ⇒ nhận; strace không dấu ⇒ `({}, 0)`. Trên kit mới: từ chối
hay `CHƯA ĐỦ DỮ LIỆU`.

**Ngoài QC.** `run.py ext_load` in `f"{x:.3f}"`, nên `tải_ngoài` âm rất nhỏ ra `-0.000`, dạng mà `measure.py` (`signed_decimal`)
từ chối: ở b5 một lần chạy như vậy làm hỏng cả lượt ms. Lỗi có từ `d49c2ce`, lộ ra khi `test_run.EndToEnd.test_timing_pass_reads_back`
lỗi ở một lượt chạy trên home1 (`ext: '-0.000' không phải số thập phân`). Sửa: `fmt_load` in `0.000`; test
`KitSource.test_ext_load_never_writes_negative_zero`.

**Test của kit sau sửa** (`cd changes/U-ALLOC && python3 -m unittest -v test_measure test_probe test_run`, home1, Python 3.10.12, băm
kit `1fcf2d20f66c509b13ae2133cd88b756615ac8b19f72a1465e6f3b5f3bcc2459`): **62 test OK**
trong 642 s, không bỏ qua test nào (gồm năm test `EndToEnd`: cargo, rustc giả). Hai lượt trước trên home1 mỗi lượt lỗi một test: lượt
một lỗi ở chính test mô hình (nhánh "thiếu cảnh trong kế hoạch" gọi `rng.choice` trong list comprehension nên có lúc không bỏ cảnh nào,
log đủ cảnh hợp lệ; đã sửa test), lượt hai là lỗi `-0.000` ở trên.

| Phần | Số |
|---|---|
| Mô hình tham chiếu, tệp dò (đủ 11 cảnh, có `@plan`) | 1.200 bộ log (274 bộ là hai log): cổng DỪNG 300, CHƯA ĐỦ DỮ LIỆU 300, TIẾP TỤC 300; 3.2 KHÔNG ĐẠT 300, CHƯA ĐỦ DỮ LIỆU 300, ĐẠT 300; TỪ CHỐI 300 (thiếu cảnh trong kế hoạch 42, `size_of` khác 44, kế hoạch thiếu B 37, B thiếu cảnh 33, hai tiến trình 31, dừng sớm 30, sai cấu hình 28, tiến trình từ hai phiên 28, chế độ dump/mark 27); biên 0,6 đúng 158 lần |
| Đột biến mức khối, tệp dò, kiểm băm | 2.100: từ chối 1.890, không tốt lên 210 (đúng 210 lần "đảo thân cùng nhãn và cảnh", kết luận không đổi), miễn 0; mỗi loại 182–240 lần |
| Đột biến mức trường, tệp dò, kiểm băm | 2.100: từ chối 2.098, không tốt lên 2, miễn 0 |
| Đột biến mức trường, tệp dò, không kiểm băm | 2.100: từ chối 1.681, không tốt lên 419, miễn 0 |
| Thời gian (3.3) | không đổi so với 11.6 (900 cặp log; đột biến 2.100 + 2.100) |

Không đột biến nào trong **hai mươi** toán tử (mười mức trường, mười mức khối) làm kết luận tốt lên. Toán tử chưa có: ghép khối lần
chạy lấy từ log khác (cùng nhãn, cảnh, tiến trình) rồi tính lại băm. Kit không chống được việc đó (băm không phải chữ ký); đó là giả
mạo, nằm ngoài những gì định dạng log chặn được.

Chưa kiểm ở lượt sửa này: chưa chạy `run.py` thật với cargo (chỉ cargo giả của `EndToEnd`; lượt đo sau sẽ là lần đầu `@plan` do
`run.py` thật ghi); `measure.py` chỉ thêm `--kit`/`--patch` bắt buộc, không thêm kế hoạch cho log thời gian (tập ca cố định, `enough`
đòi ≥ 12 vòng sạch: QC không thấy lỗi cùng lớp F1); `REGISTERED["cpu"] = "5"` cố định theo 3.2, đổi lõi thì phải đăng ký lại; CPU
trong `@config` vẫn chưa kiểm có trong `sched_getaffinity(0)` và mức `nice` chưa ghi (QC lớp (f), chỉ ghi nhận).

## 13. Nhật ký sửa ualloc-b0-fix2

Theo Codex main review ualloc-b0 r1 (`pm/macon-engine/results/codex-review-ualloc-b0-r1.md`: CHẶN, hai nên sửa, một nhỏ). Mỗi mục
kiểm bằng mã thật trước khi sửa; không mục nào bị bác. **Không đo lại; số đo và kết luận b0 (mục 11) không đổi** (chứng minh ở dưới).

| # | Kiểm | Xử lý |
|---|---|---|
| CHẶN: `--cap-lints=warn` hạ `forbid(unsafe_code)` khi dựng tệp dò | Đúng về cơ chế (`run.py cargo_env`), nhưng là thiết kế đã merge (3.1 (2)), QC đã kiểm, chỉ ở bản sao tạm | **Chính sách, không sửa mã.** Đoạn "Ngoại lệ `unsafe` của tệp dò" (3.1) nêu phạm vi và cách kiểm; test `test_run.ProbeIsolation` (3 test). PM xin chủ dự án xác nhận |
| Nên sửa: quá giờ chỉ `proc.kill()` tiến trình trực tiếp | Đúng: cargo chạy tệp test như tiến trình con; giết cargo thì con giữ đầu ghi pipe, vòng đọc tới EOF treo, tiến trình đo còn chạy | `run_process` chạy lệnh trong nhóm tiến trình riêng (`start_new_session=True`); quá giờ hay `on_line` lỗi: `os.killpg(SIGKILL)` cả nhóm, đọc nốt tối đa `grace` (5 s) rồi đóng pipe dù còn tiến trình (đã tự `setsid`) giữ nó. Đọc bằng `selectors` và thu hồi chỉ ở luồng gọi (bỏ `threading.Timer`), nên `killpg` không bao giờ nhắm số nhóm đã thu hồi. Test `test_run.ProcessGroup` (4 test, chỉ Linux) |
| Nên sửa (riêng tư): đường dẫn thư mục nhà trong bằng chứng | Đúng: 8.329 dòng trong `b0-logs.tar.gz` (giải nén vào thư mục mới ngoài repo), 9 dòng trong `b0-console.txt`; tệp khác của nhánh: 0 (`git grep`) | Công cụ `anonymize.py` (+ `test_anonymize.py`), tar và console mới, `V0_LOGS` mới; chi tiết ở dưới |
| Nhỏ: `git diff --check` báo khoảng trắng cuối dòng ở `b0/p2a-trial.patch:61,65` | Đúng; đó là dòng trống có khoảng trắng của diff gốc (`+ `), patch có sha256 đăng ký trong `@reg` B | **Không sửa** (chính sách ở dưới) |

**Test đỏ trên `run.py` cũ** (home1, `python3 -m unittest -v test_run.ProcessGroup`, trước khi sửa): 3/4 hỏng.
`test_timeout_kills_whole_group`: "run_process chưa trả sau 30 s dù quá giờ 2 s"; `test_on_line_error_kills_whole_group`: hai tiến
trình mồ côi còn chạy; `test_pipe_reclaimed_when_holder_left_group`: `run_process` cũ không có `grace`. `test_normal_exit_keeps_lines_and_code`
xanh cả trước lẫn sau (giữ cách tách dòng và `\r` -> `\\r`).

**Ẩn danh hoá.** Thay thế duy nhất: `/home/<tên>` -> `/home/USER` (tên không bắt đầu bằng `.`: `"/home/.cargo/config.toml"` trong
`strace`, chỗ cargo dò thư mục cha, không phải thư mục nhà, giữ nguyên). Băm bị ảnh hưởng:

- Băm `@end` của từng lần chạy phủ dòng `Running tests/<tệp>.rs (/home/<tên>/macon-build/…/target/probe-<nhãn>/…)` của cargo (mỗi lần
  chạy đúng một dòng; không có `Compiling`, `Finished` không có đường dẫn), nên **phụ thuộc đường dẫn**. `anonymize.py` kiểm băm cũ khớp
  các dòng gốc, đòi trong thân lần chạy chỉ dòng `Running` đổi và ngoài thân không dòng nào đổi, rồi tính lại băm `@end` trên dòng mới.
- Băm `UALLOC hash` (O4) là băm `Debug` của danh sách vẽ: không đổi (công cụ từ chối nếu đổi).
- sha256 cả tệp của tám log (`V0_LOGS` của `--v0-log`) và của tar: tính lại, bảng dưới.
- Băm kit `46457e7b…` ghi trong log không đổi (dòng `@kit` không có đường dẫn).

Kiểm độc lập (không qua `anonymize.py`): giải nén tar mới vào thư mục mới, đổi ngược `/home/USER` rồi `diff` với log gốc: khác **chỉ**
ở trường `sha256=` của `@end` (81 + 29 + 4 + 5 × 8 dòng), mọi tệp khác giống hệt. Tar mới giữ thứ tự, tên, chế độ, mtime, uid/gid và
định dạng GNU; gzip mtime 0: chạy lại `anonymize.py` từ blob của commit trước cho đúng từng byte.

| Tệp (trong tar `work/`) | sha256 gốc | sha256 ẩn danh | dòng đổi | `@end` tính lại |
|---|---|---|---:|---:|
| `b0-count.log` | `9fa8b947cc584757ec1589bd300b9e2f53e1ae05a6ccc83c2a06a9ccdf15e81b` | `a56f4d33cdb01acd21a6ac664c12ba83c86aa6a37966f370aab8c55a070e69f3` | 81 | 81 |
| `b0-dump.log` | `46eba9aac5827e24acd05fee47d668edde3c74fdcefd5831e04ac8fe03941238` | `8207783b0fa32b9ea167ddcac23af0b97659b193485de013a40f2f962ae71d5a` | 29 | 29 |
| `b0-mark.log` | `7ab13558514fffe4237f200012a859320826c8ba82e779c3545eebccbe0123ef` | `76e0d98fc7d399236d6da515070b297ced63837cf8d114763c4f8d7c5e0bafba` | 4 | 4 |
| `b0-env-trim.log` | `fd3501af4d3bafc44c59a3d48c6241155074927cd93555a16a35cc228842bcae` | `164b20ff5caecf1d50d6eea2cfff8019cdc2d9b15632e3c2cd5075bde0b986b3` | 8 | 8 |
| `b0-env-toppad.log` | `ed91dde64751ab3722cca36db4a8aa24b03e9d39eac98136cfa153c7c25e38a6` | `7e586eccca830102146f2495d1c012b658894a7c13f5dcf817c849fa49d75904` | 8 | 8 |
| `b0-env-mmap32m.log` | `48be6904b598694f35977fcaa9b8f100697066564ba27377159e2fc317d34b91` | `0ec7d6abdb5c86c479fa77c1cb1df437fd039aa9862916f5311870742bd1d2e0` | 8 | 8 |
| `b0-env-mmap128k.log` | `eeac3056eadadc9de3f3470853a9d1a945da15955749028d71123fd04b99747a` | `9fdcda20985dda18b3580de358431779a7e766aed1cf897dbd60fb264811a8b7` | 8 | 8 |
| `b0-env-all.log` | `435671fba835c4ae7cb2ae67bdb8013dcd2ada10eca5f2e318eb77f4ab101a5f` | `1f047fe91d9013f1972417b4b26470ba8d514ea6ef5513d1595853df6e5fb637` | 8 | 8 |
| `calib.txt` | `10081158c47e6f111364f5df9e262a6f3b88f5acad262fd7ab52615fdcf5e202` | (không đổi) | 0 | – |
| `trees-probe.json` | `00804265c044cb34a4e27016b65d97369a5d75b7b5ae2fe5718d87673d3d427f` | `c87eb504e5fb7a94e5805ed9c865f27c062d66e26764e6bac19cfc07e921da90` | 3 | – |
| `strace/b0-mark.log-1-A-sizes.txt` | `3a9411b38482ac2e528848c54891adfdb6389ccd9383c3a0df04823cf11779a7` | `ea5e081a419d51a87f23e238a74511140ea255686f8e4c2b6863b19bb6c7fbcd` | 2043 | – |
| `strace/b0-mark.log-2-B-sizes.txt` | `edeea9138b8f4c8dd7e741f5bc9ed9a6cb5382a0c83ffc7bdab64b8376f0f79f` | `50f4955c0c611a467cb94800230a411cc407e75fb818bf18eb7fef88c84b5e9c` | 2043 | – |
| `strace/b0-mark.log-3-A-flat_paint.txt` | `49b98ba80fe0df88f460e9cc235552359d67f9b47bc23a68d90af381839991e3` | `7a7a45e771af17f99d1f9310c309ce0daaa8a75b15afae9d113198e1d784d162` | 2043 | – |
| `strace/b0-mark.log-4-B-flat_paint.txt` | `089e3c1f74d816998cd51cb715c9b937bea13b1cb2a8a4ece3683fcbfcff481b` | `3212a9ad85c4f26b5a428c5ae5984731fe058390813a85973db3ba8b6e925d91` | 2043 | – |
| tar `b0/b0-logs.tar.gz` | `a28792cc06fee4581974bb733f33388468b18531ecf9d26298ac58a90f09bc07` | `44498a89e2ba8ca2acd29289e52eecaa41822bf23a633cd78c8a4583dacc6f9e` | 8.329 | 154 |
| `b0/b0-console.txt` | `713df623f056f5118d6c3fa8adc434122db6d4e551a1eca82290843aa6d4848c` | `646a94ff62b7b146d67d21732de215e77262ec9163949e8567f8978405b04d78` | 9 | – |

Lệnh: `python3 changes/U-ALLOC/anonymize.py <thư mục MỚI> b0-logs.tar.gz b0-console.txt` (đầu vào là blob của commit trước), rồi chép
hai tệp ra vào `b0/`. `V0_LOGS` (`probe.py`) nay chỉ nhận tám băm ẩn danh; log gốc (còn trong lịch sử git) bị `--v0-log` từ chối.

**Kết quả b0 sau ẩn danh hoá: không đổi.** Cùng các lệnh của `check-*.txt` (`table`, `gate`, `verdict`, `budget --stage b2/b3` trên
`b0-count.log`; `o4`, `o4 --b C` trên `b0-dump.log`; `gate`, `verdict` trên năm log biến môi trường và `b0-mark.log`; `strace` hai tệp
`…-flat_paint.txt`; với kit mới thêm `gate` không `--v0-log`), chạy trên log ẩn danh giải nén vào thư mục mới:

- Kit ghim `d49c2ce` (`git archive d49c2ce changes/U-ALLOC`, kiểm băm `@end` mỗi lần chạy): **giống từng byte** `b0/check-d49c2ce.txt`
  (bỏ dòng tiêu đề), và giống từng byte chính kit đó trên log gốc. Ngoại lệ đã biết, có sẵn từ trước: hai dòng `log sai: A flat_paint: 1
  tiến trình…` của `b0-mark.log` trong `check-d49c2ce.txt` đã commit có thêm một `\r` cuối dòng.
- Kit hiện tại với `--v0-log`: **giống từng byte** `b0/check-v0.txt` (bỏ dòng tiêu đề). So với `check-d49c2ce.txt` chỉ khác ở các dòng
  đã biết của mục 12 (thêm `O4: GIỐNG HỆT`; năm log biến môi trường và `b0-mark.log` bị từ chối vì cấu hình khác đăng ký; `strace` in
  thêm số dấu đủ; mục "không --v0-log" từ chối ở `thiếu @plan`). Test `V0Logs.test_v0_results_equal_kit_d49c2ce` so từng dòng trên tar mới.
- Test `test_anonymize.CommittedEvidence`: tar và console đã commit không còn `/home/<tên>` nào khác `USER`; tám log `.log` trong tar đúng
  là tám băm của `V0_LOGS`.

**Chính sách khoảng trắng của bằng chứng.** Tệp `.patch` bằng chứng dưới `changes/*/b0/` (hiện chỉ `b0/p2a-trial.patch`, sha256 đăng
ký trong `@reg`) được **miễn** kiểm khoảng trắng (`git diff --check`): nội dung là diff gốc như đã áp khi đo, sửa thì đổi băm đã đăng ký và
không còn là bằng chứng của lượt đo. `git diff --check` của nhánh báo đúng hai dòng đó (61, 65); không tệp nào khác.

**Lịch sử git.** Commit trước ualloc-b0-fix2 của nhánh (đã đẩy lên PR #60) vẫn chứa đường dẫn gốc; lượt sửa này không viết lại lịch sử
(không push). Gỡ hẳn khỏi lịch sử (squash và đẩy đè nhánh, hay để GitHub giữ ref của PR) là quyết định của PM.

**Kit sau sửa** (băm kit `a28c2aef4306545e38f137a2466d9c14baa250795cfc8ff8b23187f1b25553c9`, thêm `anonymize.py`,
`test_anonymize.py`): `cd changes/U-ALLOC && python3 -m unittest -v test_anonymize test_measure test_probe test_run`, home1
(Python 3.10.12): **76 test OK** trong 639 s, không bỏ qua test nào; Windows: 76 test, OK, bỏ qua 9 (năm `EndToEnd`, bốn
`ProcessGroup`: chỉ Linux). Lượt đầy đủ trước đó trên home1 lỗi một lần ở `test_on_line_error_kills_whole_group`: helper `alive` của
test đọc `/proc/<pid>/stat` đúng lúc tiến trình biến mất và `read` ném ESRCH (tiến trình đã chết, đúng điều test muốn); đã sửa helper
(coi ESRCH là đã chết), sau đó 10/10 lượt `ProcessGroup` OK. Cùng cây (mã Rust không đổi trong lượt sửa này): `cargo fmt --check`,
`clippy -D warnings`, `cargo doc` (`-D warnings`), `cargo test --workspace -- --skip offscreen_` (mọi `test result: ok`),
`tools/check_boundaries.py` OK, `tools/generate_codemap.py --check` khớp.

Chưa kiểm ở lượt sửa này: `run.py` mới chưa chạy với cargo thật (chỉ tiến trình Python giả trong `ProcessGroup` và cargo giả của
`EndToEnd`); `ProbeIsolation` chỉ đọc văn bản `Cargo.toml`/workflow (không gọi `cargo metadata`), nên một target trỏ tới `changes/`
qua cách viết không có chữ `changes` (ví dụ biến môi trường hay symlink) thì test không thấy.

## 14. Kết quả b4 (đột biến)

(Số của mục này đo trên cây trước PR #63. Kết quả trên mã hiện tại: mục 17.)

Công cụ `changes/U-ALLOC/mutate.py` (commit `f0437e8`, tự kiểm `test_mutate.py`: 34 test, OK trên home1; Windows bỏ qua 3) áp từng
đột biến M1–M18 của mục 5 lên **bản sao** của cây (repo không bị sửa), biên dịch (`--no-run`) rồi chạy bộ test; M15–M18 chạy thêm tệp
dò 3.1 (2) qua `run.py prepare/probe` trên bản sao tạm của `git archive` (ngoại lệ `unsafe` của tệp dò chỉ ở đó). Bốn kết luận như
`changes/U-VIRTUAL-LIST/mutate.py`: `BỊ BẮT` (có test đỏ có tên), `SỐNG`, `KHÔNG BIÊN DỊCH`, `LỖI HẠ TẦNG` (không tính, phải chạy lại).
Chỉ kiểm đúng/đột biến; không phải phép đo hiệu năng (b5).

### 14.1 Bộ test (CI)

Lệnh mỗi lượt (home1, `remote-check.sh`): `cargo test --locked -p macon-ui --no-fail-fast --lib --test paint --test canvas --test
scroll --test modal --test list --test tabs -- --skip offscreen_`. Bản gốc xanh ở cả hai lượt. Log nguyên văn:
`changes/U-ALLOC/b4/tests-m1-m9.txt` (chạy ở lượt trước, ghi trong commit `c49c5c0`; mã Rust và `mutate.py` như `f0437e8`),
`changes/U-ALLOC/b4/tests-m10-m18.txt` (cây sạch `c49c5c0`, khác `f0437e8` chỉ ở tệp log M1–M9).

| # | Đột biến | Kết luận | Số test đỏ | Test bắt (tiêu biểu; đủ tên trong log) |
|---|---|---|---:|---|
| M1 | clip đổi mà không mở nhóm mới | BỊ BẮT | 17 | O1 `random_trees_paint_like_the_legacy_copy`, unit `clip_runs_preserve_order_and_close_at_finish`, golden tab/sidebar |
| M2 | so clip theo bit thay `==` | BỊ BẮT | 2 | unit ±0 `equal_signed_zero_clips_share_first_group`, O1 |
| M3 | lệnh của clip không diện tích đẩy ra cấp trên | BỊ BẮT | 2 | unit `clips_without_area_drop_and_non_finite_origins_fail`, O1 |
| M4 | diện tích `>= 0` thay `> 0` | BỊ BẮT | 2 | unit `clips_without_area_drop_and_non_finite_origins_fail`, O1 |
| M5 | nhóm lỗi bị bỏ, không ghi `deferred` | BỊ BẮT | 5 | unit `the_first_failing_group_wins`, `a_traversal_error_beats_a_deferred_group_error`, `a_deferred_error_still_retains_canvas_lives`, O1 |
| M6 | giữ lỗi hoãn cuối thay lỗi đầu | BỊ BẮT | 1 | unit `the_first_failing_group_wins` |
| M7 | `finish` không đóng nhóm đang mở | BỊ BẮT | 34 | O1, golden (scroll, sidebar, tab), unit luật nhóm |
| M8 | `clip_group` không đóng nhóm đang mở | BỊ BẮT | 3 | unit `a_canvas_group_closes_the_open_run`, O1, `invalidation_model::a_failed_paint_drops_the_painted_text_frames` |
| M9 | thanh cuộn phát ngay khi thăm nút | BỊ BẮT | 9 | O1, golden `golden_clip_flat_nested_scroll`, `golden_scroll_top_mid_end_and_dragging` |
| M10 | duyệt con theo thứ tự ngược | BỊ BẮT | 47 | O1, 17 golden, `alternating_clips_keep_paint_order_in_flat_groups` |
| M11 | nền của tầng không khôi phục khi bỏ tầng | BỊ BẮT | 4 | O1, golden `golden_panel_label_{light,dark}`, `invalidation_model::generated_bits_cover_the_minimal_bits_of_random_mutations` |
| M12 | nút lệch tag vẫn có thanh cuộn | BỊ BẮT | 1 | O1 (tiêm lệch tag) |
| M13 | `index` tăng ở bước thanh cuộn | BỊ BẮT | 4 | O1, golden `golden_clip_flat_nested_scroll` |
| M14 | có lỗi hoãn thì bỏ `retain` đời canvas | BỊ BẮT | 2 | unit `a_deferred_error_still_retains_canvas_lives`, O1 |
| M15 | `label::paint` chép chuỗi thêm một lần | SỐNG ở CI (đúng kế hoạch: chỉ tệp dò bắt) | 0 | tệp dò, 14.2 |
| M16 | `finish` chuyển lại mọi lệnh cấp trên cùng (lượt chép thứ hai) | BỊ BẮT | 2 | bộ đếm `flat_paint_moves_each_command_once`, O1 |
| M17 | ngăn xếp đẩy cả anh em (như `main`) | BỊ BẮT | 2 | bộ đếm `flat_paint_stack_stays_within_tree_depth`, O1 |
| M18 | `push` đẩy `primitive.clone()` | BỊ BẮT | 2 | bộ đếm `flat_paint_copies_no_text`, O1 |

CI bắt 17/18 (đúng dự kiến của mục 5); không đột biến nào `KHÔNG BIÊN DỊCH`, 0 `LỖI HẠ TẦNG`, không lượt chạy lại.

Ghi chú về cách viết đột biến (kiểm bằng mã thật ở cây của b4):

- M16: `DisplayList` của engine (rev `b77f1d0`) có `Drop` và không cho lấy lệnh ra theo giá trị, nên "dựng `DisplayList` mới rồi chuyển lại
  mọi lệnh của `out` cũ" được viết như `main`: lệnh cấp trên cùng gom vào một `Vec` trung gian, chuyển vào `out` ở `finish`, mỗi lần chuyển
  đếm `moved` như mọi lần chuyển khác.
- M14: cần một hàm `pub(crate)` thêm trong bản sao (`mutant_has_deferred`) để `paint_into` biết có lỗi hoãn; chỉ có trong bản sao đột biến.

### 14.2 Tệp dò (M15–M18)

Lệnh (home1, `remote-check.sh`, thư mục tạm `mktemp -d` ngoài repo, xoá sau lượt): `python3 changes/U-ALLOC/mutate.py probe --dest <tạm>
--tar <git archive fe1e928> M15 M16 M17 M18`. Nhãn B = cây `fe1e928` không đột biến, P/Q/R/S = B + patch của M15/M16/M17/M18 (sha256
patch trong `@reg`); `run.py probe --scenes flat_paint --procs 1`, chế độ đếm, N = 10.000, 100 khung mỗi nhãn. Băm kit
`667f1f500c84698747f3d844832f171c7eea6046ce8f36dc3e2a8acc8dac834d`. Log rút gọn: `changes/U-ALLOC/b4/probe-m15-m18.txt`. Khoá là cột
b3 của 3.1: `alloc ≤ T + 2 = 10.001`, `realloc ≤ ⌈log₂ L⌉ + 2 = 16` ở mọi khung, `peak` trung vị `≤ 0,6 × 3.764.089 = 2.258.453`.

| Nhãn | `alloc` | `realloc` | `peak` (trung vị) | Khoá vượt (số khung) | Kết luận | Dự kiến ở mục 5 |
|---|---:|---:|---:|---|---|---|
| B (gốc) | 10.001 | 12 | 1.929.050 | không | đạt b3 (điều kiện để lượt có nghĩa) | – |
| M15 | 15.001 | 12 | 1.929.060 | `alloc` (100/100) | BỊ BẮT | `alloc` = T + 2 + số nhãn: đúng (+5.000) |
| M16 | 10.002 | 24 | 3.763.897 | `alloc`, `realloc`, `peak` (100/100) | BỊ BẮT | `alloc` +1, `realloc` +12: đúng |
| M17 | 10.001 | 25 | 2.322.105 | `realloc`, `peak` (100/100) | BỊ BẮT | `realloc` +13: đúng; xem dưới về `peak` |
| M18 | 20.000 | 12 | 1.929.060 | `alloc` (100/100) | BỊ BẮT | `alloc` +T: đúng (+9.999) |

(`peak` ghi theo bản in `%g` của công cụ, 6 chữ số có nghĩa, trừ M16/M17 in đủ.)

Cả bốn đột biến bị bắt, 0 `LỖI HẠ TẦNG`, không chạy lại. Khác dự kiến một chỗ: mục 5 ghi "`peak` **không** bắt" M17 (ước ≈ 0,58 ×);
đo được 2.322.105 = 0,617 × `main`, vượt khoá 0,6 ×. Kết luận không đổi (M17 đã bị `realloc` và bộ đếm CI bắt); không dùng điều này để
nới hay siết khoá. Cảnh báo `struct Level is never constructed` khi dựng R là của chính đột biến M17 (thay `Level` bằng ngăn xếp cũ), chỉ
trong bản sao; các cảnh báo `unsafe` là của tệp dò dưới `--cap-lints=warn` (ngoại lệ 3.1 (2)).

### 14.3 Tổng và điều chưa làm ở b4

- 18/18 đột biến bị bắt: 17 bởi bộ test CI (14.1), M15 bởi tệp dò (14.2); M16–M18 bị bắt bởi cả hai. Không test nào bị sửa hay nới.
- Chưa làm (ngoài phạm vi lượt này, việc của PM): sửa `//!` của `paint.rs`/`painter.rs` cho nói bộ gom ghi thẳng (mục 6 dòng b4; đổi tệp
  sản phẩm và CODEMAP); probe b3 chính thức/O4 và đo b5.

## 15. Số đo tệp dò của PR b1–b3

(Mục 14 dành cho kết quả b4 trên nhánh `feat/u-alloc-b4`.) Đây là phép đo mà mục 5 và mục 6 đòi ở commit b2 và ở cây cuối của PR, trả lời
mục CHẶN của Codex ualloc-b123 r1. **Kết luận: b2 và b3 đạt mọi ngân sách 3.1; quy tắc 3.2 ĐẠT; O4 GIỐNG HỆT.** Không đổi ngưỡng, không bỏ
lượt nào. Không đo ms (b5).

| Nhãn | SHA | Là gì |
|---|---|---|
| A | `12ae7163335d63170faa72bc1e1107f6754a6a28` | `main` khi đo (engine `2518887`) |
| B | `31770b09a407480ed68885af91dbe51b7ff107ad` | cây cuối của PR: b1–b3 đã gộp A |
| D | `430116aa67f173e2beec91f00dd13480398d011c` | gốc của PR, trước khi gộp `main` (engine `b77f1d0`) |
| E | `bbcd59201c67530ac0a8457558521f67036ccb8c` | commit b2 (`Painter` ghi thẳng, còn ngăn xếp cũ) |

So B với A cho b3, E với D cho b2: mỗi cặp dùng cùng một engine. Mọi nhãn không có patch.

**Cách chạy.** home1 qua `remote-check.sh` với khoá độc quyền, 2026-12-22 từ 09:01 UTC. Kit không đổi so với `main`, băm
`a28c2aef4306545e38f137a2466d9c14baa250795cfc8ff8b23187f1b25553c9`. Cấu hình đăng ký: `taskset -c 5`, `--cap-lints=warn`, không biến môi
trường glibc. Log đếm: 11 cảnh, ba tiến trình mỗi bản, đủ 136/136 lần chạy. Log O4 (`mode=dump`): đủ 48/48. Mọi lần chạy thoát 0, cả hai
log `reason=done`. Tệp dò chỉ được chép vào bản sao tạm (ngoại lệ `unsafe` ở 3.1).

`Flat paint`, N = 10.000; ba tiến trình cho cùng trung vị ở mọi ô:

| Khoá | A | B (b3) | Ngưỡng b3 | D | E (b2) | Ngưỡng b2 |
|---|---:|---:|---|---:|---:|---|
| `alloc` | 10.003 | 10.001 | ≤ T + 2 = 10.001 | 10.003 | 10.001 | ≤ T + 2 = 10.001 |
| `realloc` | 38 | 12 | ≤ ⌈log₂ L⌉ + 2 = 16 | 38 | 25 | ≤ 38 − 13 = 25 |
| `peak` (B) | 3.764.089 | 1.929.049 (0,512 ×) | ≤ 0,6 × A | 3.764.089 | 2.191.033 (0,582 ×) | ≤ 0,6 × D |
| `minflt` | 791 | 0 | ≤ 0,6 × A | 791 | 0 | ≤ 0,6 × D |

- Mười cảnh còn lại: `alloc` và `peak` không lớn hơn bản gốc ở cả hai cặp. `minflt` đạt ngưỡng 1,05 × ở mọi cảnh, cả hai cặp.
- O4: B so A và E so D đều lệch 0 khung ở 11 cảnh × 100 khung.
- `size_of::<DisplayList>()` là 56 B ở A, B và 40 B ở D, E, do engine mới. Các kiểu khác không đổi.
- `minflt` = 0 vẫn là hiệu ứng ngưỡng trim của glibc (11.5): đúng cho N và cấu hình đã đo, không phải cam kết cho mọi ứng dụng.

**Bằng chứng** (`changes/U-ALLOC/b3/`, đường dẫn thư mục nhà đã ẩn bằng `anonymize.py`):

| Tệp | Nội dung | sha256 |
|---|---|---|
| `b3-logs.tar.gz` | `work/b3-count.log`, `work/b3-dump.log`, `work/trees-probe.json` | `610d77d6fcb7ba2254ac3642e44098d81b054305d19908622f80bc78a2951787` |
| `b3-console.txt` | stdout và stderr của phiên | `0228092fec7c77e04e4f3dd4cc27b18215a7e5d568d3e2e6599a978094ae3cec` |
| `check.txt` | đầu ra đầy đủ của `table`, `budget`, `verdict`, `gate`, `o4` | – |
| `session.txt` | script của phiên (đuôi `.txt` để không đổi băm kit); có `rm -rf "$work/target"`, trái 3.4 (5), xem mục 16 | – |

Kiểm lại: giải nén tar vào thư mục mới rồi chạy, với `REG` là
`--kit a28c2aef… --sha A=… --sha B=… --sha D=… --sha E=… --patch A=- --patch B=- --patch D=- --patch E=- --const A=4 --const B=2 --const D=4 --const E=2`
(SHA đầy đủ ở bảng trên):

```
probe.py budget  work/b3-count.log --a A --b B --stage b3 REG
probe.py verdict work/b3-count.log --a A --b B REG
probe.py o4      work/b3-dump.log  --a A --b B REG
probe.py budget  work/b3-count.log --a D --b E --stage b2 REG
probe.py verdict work/b3-count.log --a D --b E REG
probe.py o4      work/b3-dump.log  --a D --b E REG
```

Sau khi b4 thêm `mutate.py` vào kit thì băm kit đổi; khi đó kiểm bằng kit lấy từ `git archive 31770b0 changes/U-ALLOC`.

Chưa làm trong PR này: `mutate.py` và kết quả M1–M18 (b4, PR riêng theo mục 6), đo ms (b5).

## 16. Nhật ký sửa ui63-fix1

Trả lời lượt Codex cuối của PR #63 (không mục CHẶN). Mỗi mục đã kiểm lại bằng mã trước khi sửa.

| Phát hiện | Kiểm | Sửa |
|---|---|---|
| Bộ đếm `cloned` cấp phát (`pushed`, `seen` là `Vec`) | Đúng | Thay bằng `HeapMark`: số địa chỉ và tổng đã trộn bit, `Copy`, không `Vec`. Thêm trường `Vec` vào trạng thái đếm thì không biên dịch được (đột biến C7) |
| `cloned` không phải số lần `Primitive::clone` | Đúng, và còn đếm thiếu: khi `push` chép mọi lệnh, cây `Flat` 999 chuỗi chỉ cho `cloned` = 12, vì bộ cấp phát dùng lại địa chỉ vừa trả | Đổi tên thành `heap_changed` và đặc tả đúng đại lượng; thêm nội dung nhóm clip, viewport vào dấu |
| O1 vẽ hai lần trên một runtime, xoá lỗi duyệt của lượt có vết | Đúng | Ba lượt trên ba runtime cùng hạt, mỗi lượt vẽ một lần; kết quả (`Ok` và `Err`), lời gọi canvas, đời canvas chụp ngay sau từng lượt. Vết đọc được cả khi duyệt lỗi, và được so tới chỗ dừng |
| Ô "lỗi duyệt sau lỗi hoãn" và "retain" xanh quá dễ | Đúng. Test `a_traversal_error_beats_a_deferred_group_error` cũng có lỗ này: nhóm lỗi còn mở khi canvas lỗi | Ô đầu đòi nhóm lỗi đã đóng trước lỗi duyệt; ô sau đòi một id canvas mất mục. Hai test lỗi có thêm nhãn đóng nhóm lỗi trước canvas |
| `session.txt` có `rm -rf` | Đúng | Xem "Đính chính phiên b3" |
| Cây sinh ra không bảo đảm ≤ 200 nút | Đúng về mã; 600 hạt cũ không có cây nào vượt 200 | Ngân sách tính cả gốc, cột trong hộp thoại và hàng danh sách, xét trước mỗi lần sinh con; mỗi hạt assert số nút ≤ giới hạn của hạt (3 tới 200). Cây lớn nhất trong 600 hạt: 109 nút |
| Chú thích `paint_into` "chưa gom clip" | Đúng | Nhóm clip cuối có thể còn mở |
| Lỗi hoãn dựng chuỗi cả khi đã có lỗi đầu | Đúng | `get_or_insert_with` |

**Giới hạn của `heap_changed`.** Không thấy bản chép của lệnh không sở hữu vùng nhớ kể trên (`Rect`, chữ rỗng, phần sau `Arc`), và không thấy
bản chép tạm bị bỏ trong khi bản gốc vẫn được chuyển. `heap_changed == 0` vì thế không chứng minh "không lệnh nào bị chép". Bản chép
tạm có cấp phát chỉ tệp dò thấy (3.1 (2)).

**Đính chính phiên b3.** Script đã chạy (`b3/session.txt`, giữ nguyên vì là bằng chứng) có `rm -rf "$work/target"` khi thoát, trái 3.4 (5).
Lệnh chỉ nhắm thư mục target do chính phiên tạo trong `$work`, sau khi các lần đo đã xong; `kit` (`probe.sh`, `run.py`) không có lệnh
xoá, và số đo không phụ thuộc bước đó. Đây là sai khác, không phải ngoại lệ được duyệt trước. Script của phiên sau bỏ dòng này: lệnh `tar`
đã có `--exclude=work/target` nên không cần xoá.

**Số đo mục 15 còn dùng được.** So với cây đã đo (`31770b0`), mã sản phẩm chỉ đổi một chỗ: `get_or_insert_with` ở nhánh dựng nhóm clip lỗi.
Mọi khung của tệp dò vẽ thành công nên không vào nhánh đó; phần còn lại nằm dưới `cfg(test)`, không có trong bản dựng của tệp dò. Suy ra
từ mã, chưa đo lại.

**Đột biến** (home1, `cargo test -p macon-ui --lib --locked -- paint`; "cũ" là `c0a45cb`). BẮT: có test đỏ; LỌT: mọi test xanh.

| # | Đột biến | Cũ | Mới |
|---|---|---|---|
| N1 | `push` chép mọi lệnh (M18) | BẮT | BẮT |
| N2 | `push` chỉ chép nhóm canvas | LỌT | BẮT |
| N3 | lần vẽ thật bỏ `retain`, lượt có vết thì không | BẮT, chỉ nhờ unit test; O1 LỌT | BẮT, có O1 |
| N4 | phát thêm một lệnh ngay trước khi trả lỗi duyệt | LỌT | BẮT |
| N5 | đường có vết trả lỗi duyệt khác | LỌT | BẮT |
| N6 | lỗi hoãn thắng lỗi duyệt | BẮT, chỉ nhờ O1; unit test LỌT | BẮT, cả hai |
| N7 | có lỗi hoãn thì bỏ `retain` (M14) | BẮT, chỉ nhờ O1; unit test LỌT | BẮT, cả hai |
| C1 | ô "lỗi duyệt sau lỗi hoãn" tính cả nhóm còn mở | – | BẮT |
| C2 | ô "retain" chỉ đòi số canvas có mục đổi | – | BẮT |
| C3 | dấu heap bỏ địa chỉ nội dung nhóm | – | BẮT |
| C4, C5 | sinh con, hay sinh lá, không xét ngân sách | – | BẮT |
| C6 | giữ lỗi hoãn cuối (M6) | – | BẮT |
| C7 | trạng thái đếm giữ một `Vec` | – | không biên dịch (E0204) |

## 17. Chạy lại đột biến sau PR #63 (nhánh b4)

PR #63 đổi `painter.rs`, `paint.rs`, `paint/alloc_oracle.rs` sau lượt của mục 14, nên M1–M18 được chạy lại trên cây đã gộp `main`
(lần gộp cuối: `be14811`, tới PR #79, gồm split pane và bảng). Cây đo: commit `2db184d`, engine `53c18f1`. Không đo ms (b5 vẫn
chưa làm). Hai lượt trước đó, ở `26f2a08` (engine `2518887`) và `5272861` (engine `867aa8c`), cho cùng kết luận và cùng số của
tệp dò. PR #80 (engine `fa40e3e`, không đụng `paint.rs`, `painter.rs`, `label.rs`, oracle) vào `main` sau lượt đo, chưa gộp.

**Sửa kit (chỉ `mutate.py`).** Ba đoạn cần thay không còn khớp: M5 và M6 (`get_or_insert` nay là `get_or_insert_with`), M16
(nhánh `Ok(group)` của `close_run` nay là một khối). Đoạn cũ được viết lại theo mã mới, ý của đột biến giữ nguyên. 15 đột biến còn
lại không đổi. `mutate.py --check`: 18/18 đoạn khớp đúng một chỗ. Băm kit nay là
`6e192faf50af916cf79166891e7bd2bc8842e2fdd2217b06fc4756fa3a3150dd`.

**Lệnh** (home1, `remote-check.sh`, thư mục tạm ngoài repo; bản sao là `git archive 2db184d`, `head.tar` tạo bằng
`probe.sh archive`): `mutate.py tests` và `mutate.py probe` như mục 14. Log: `changes/U-ALLOC/b4/tests-m1-m18-after-63.txt`,
`probe-m15-m18-after-63.txt` (rút gọn). Tự kiểm kit (`python3 -m unittest discover -s changes/U-ALLOC -p "test_*.py"`, 110 test,
OK) chạy ở `26f2a08`; kit không đổi sau đó.

**Bộ test (CI).** Bản gốc xanh; 17/18 `BỊ BẮT`, M15 `SỐNG` đúng kế hoạch; 0 `KHÔNG BIÊN DỊCH`, 0 `LỖI HẠ TẦNG`. Mười đột biến
có đúng tập test đỏ như mục 14; tám đột biến khác ở tập test (viết tắt: `table` =
`the_invalidation_oracle_holds_on_a_table`, `cell` = `paint_draws_each_cell_inside_its_column`, `retired` =
`only_a_lost_canvas_counts_as_retired`):

| # | Số test đỏ: mục 14 → nay | Khác |
|---|---|---|
| M1 | 17 → 19 | thêm `table`, `cell` |
| M5 | 5 → 6 | thêm `retired` |
| M7 | 34 → 35 | thêm `table`, `cell`; bớt `a_deferred_error_still_retains_canvas_lives` |
| M9 | 9 → 10 | thêm `table` |
| M10 | 47 → 49 | thêm `table`, `retired` |
| M14 | 2 → 3 | thêm `retired` |
| M16 | 2 → 3 | thêm `flat_paint_keeps_every_text_in_place` |
| M18 | 2 → 2 | `flat_paint_copies_no_text` nay là `flat_paint_keeps_every_text_in_place` |

M7 bớt một test: suy từ mục 16 (hai test lỗi có thêm nhãn đóng nhóm lỗi trước canvas, nên test đó không còn dựa vào `finish` để đóng
nhóm), chưa kiểm riêng.

**Tệp dò (M15–M18).** Ở `26f2a08` và `5272861`, lượt tệp dò chạy nối sau bộ test dừng ở `tải không xuống dưới 1,0 sau 30 phút`
trước khi đo (`LỖI HẠ TẦNG`, không tính) và phải chạy lại riêng. Ở `2db184d` chạy nối một lần là xong, thoát 0:

| Nhãn | `alloc` | `realloc` | `peak` (trung vị) | Khoá vượt (số khung) | Kết luận |
|---|---:|---:|---:|---|---|
| B (gốc) | 10.001 | 12 | 1.929.050 | không | đạt b3 |
| M15 | 15.001 | 12 | 1.929.060 | `alloc` (100/100) | BỊ BẮT |
| M16 | 10.002 | 24 | 3.763.897 | `alloc`, `realloc`, `peak` (100/100) | BỊ BẮT |
| M17 | 10.001 | 25 | 2.322.105 | `realloc`, `peak` (100/100) | BỊ BẮT |
| M18 | 20.000 | 12 | 1.929.060 | `alloc` (100/100) | BỊ BẮT |

Các số bằng bảng 14.2. Tổng: 18/18 đột biến bị bắt trên mã hiện tại.
