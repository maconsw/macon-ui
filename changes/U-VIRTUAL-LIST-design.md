# U-VIRTUAL-LIST, bước 0: tài liệu thiết kế (chưa có mã)

Đặc tả: `UI-TERM-WPS.md` §4.19 (kế hoạch PM, **ngoài repo**: `pm/macon-engine/plans/UI-TERM-WPS.md` dòng 933–953). §4.19 gọi
tài liệu này là `changes/U-VIRTUAL-LIST.md`; tệp này là bản thiết kế cho PM và Codex duyệt (`-design`). Change note thật
(`changes/U-VIRTUAL-LIST.md`) viết khi cài. **Điều kiện bắt đầu mã: U-R2 (PR macon-ui #38) đã vào `main`** (mục 7).

Quy ước dẫn chứng: `tệp:dòng` không ghi nhánh là `main` @ `123c55d`; `[R2] tệp:dòng` là nhánh chưa merge
`origin/feat/u-r2-classify-in-rebuild` @ `572eab4` (đọc bằng `git show`). Đường dẫn mã tính từ `crates/macon-ui/src/`. Điều
chưa đọc ghi **chưa kiểm**. Không có lệnh `cargo` nào chạy cho tài liệu này.

## 1. Vấn đề, số đo gốc, ngân sách

- `ListView` không ảo hoá: mỗi hàng là một node `list_entry` (`widgets/list.rs:5-17`, `:81-82`), nên dựng khung là O(số
  hàng) ở `view`, `reconcile`, layout, chỉ mục input (`changes/U-LIST.md:229-234`).
- Số đo gốc (`changes/U-LIST.md:220-227`, bench `bench_list_rows` ở `tests/list.rs:2667-2705`, home1, đo chữ giả, vùng nhìn
  280 dp, một lượt): 10.000 hàng, khung đầu 69,7 ms; **một lần nhấn ↓ (nhấn + nhả) p50 106 ms** (p95 110, p99 118); 300 hàng:
  2,8 ms. Lần đo sau đó: 117 ms (`changes/U-LIST-MEASURE.md:767-768`).
- ADR 0017 (`macon-engine/docs/adr/0017-…md:177`): "Virtualization danh sách: việc riêng của widget, incremental không thay
  được".
- **Ngân sách của WP** (§4.19 dòng 952; home1, release, `bench_virtual_list`):
  | Mục | Ngưỡng |
  |---|---|
  | 10.000 hàng, một lần nhấn ↓ (nhấn + nhả) | p50 **≤ 4 ms** |
  | Số node sống của danh sách | ≤ khung nhìn / chiều cao hàng + 2·overscan + hằng số (mục 5.1 chốt công thức) |
  | Khung đầu | ≤ 5 ms |
  | Bộ nhớ theo `total` | ≤ O(total · 16 B) (bảng chiều cao, V2) |

## 2. Cơ chế cấp con theo khung nhìn (quyết định chính)

### 2.1 Đường ống hiện có và điểm nối

`redraw` (`app.rs:1309-1365`; [R2] `app.rs:1418-1475`) chạy một trong hai nhánh rồi vẽ:

| Nhánh | Khi nào | Bước | Dẫn chứng |
|---|---|---|---|
| dựng lại | `dirty` (mọi sự kiện tới app, mọi lần nhấn phím: `app.rs:593-598`, `:619-620`) | `view` → `ResolvedTree::resolve` (kiểm khoá) → `check_layout_input` → `runtime.apply` → `build_frame` → `self.tree = Some(tree)` | `app.rs:1536-1589`; [R2] `app.rs:1694-1749`, `apply(&resolved, self.tree.as_ref())` ở [R2] `:1709` |
| chỉ layout lại | `needs_relayout` (cuộn: `set_scroll_offset`, `scroll_intent` đặt cờ: `runtime.rs:766-788`) | kiểm → `build_frame` trên **cây cũ**; không `view`, không `apply` | `app.rs:1647-1670`; doc `app.rs:10-12` ("độ lệch cuộn đổi thì khung kế tiếp chỉ layout lại … không gọi `view`") |

`build_frame` (`app.rs:534-581`; [R2] `:607`): layout (`:545`) → `scroll::sync_offsets` (`:546`) → `InputIndex::build`
(`:548`) → `settle_active` (`:550`) → `settle_tabs`/`settle_overlays`/`settle_focus`/`settle_capture` (`:554-560`) →
`scroll::apply_request` (`:566`); có độ lệch đổi thì **layout và chỉ mục lại đúng một lần** (`:566-572`). Layout là một hàm
nguyên khối trên cả cây (`layouts.rs:1073-1130…`), đọc `&UiRuntime` (độ lệch cuộn).

Hệ quả: chỗ duy nhất biết kích thước khung nhìn của danh sách là `LayoutTree` (rect, `clip` = "vùng thấy được sau khi cắt
theo các tổ tiên cuộn/cắt", `layouts.rs:354-355`), có **sau** layout; chỗ cấp node là `apply` (**trước** layout). Mọi phương
án phải đặt `row(i)` vào khoảng giữa hai thứ đó, hoặc bỏ node hàng.

**Mâu thuẫn trong đặc tả (nêu, không đoán):** §4.19 dòng 949 dự kiến dựa trên `Element::lazy` của U-R4 (ADR QĐ-5). Nhưng
`lazy` trong ADR là **memo**: `Element::lazy<D>(deps: D, build: fn(&D) -> Element<Msg>)` (ADR dòng 935-939), `build` là con
trỏ `fn` không bắt biến, đầu vào duy nhất là `deps` của app; nó **không** nhận kích thước khung nhìn hay độ lệch cuộn. Thêm
nữa U-R4 chỉ làm "khi số đo đòi" (ADR dòng 331, 1148) và phụ thuộc U-R3. Vậy `lazy` không giải bài này và chờ nó là chặn vô
thời hạn. Đề xuất dưới đây không cần U-R4 và không cần API engine mới.

### 2.2 Ba phương án

**(A) UiApp vật chất hoá hàng trong đường dựng khung (khuyến nghị).** `view` trả một phần tử `virtual_list` **không có con**,
mang mô tả (`total`, `row`, `key_of`, chiều cao, overscan). UiApp tự sinh con `list_entry` cho dải hàng cần thiết:
1. *Dự đoán* (trước `apply`, ở cả hai nhánh): dải thấy được `V` tính từ layout **đã chốt** của khung trước (rect và `clip`
   của node danh sách) cộng phần độ lệch cuộn đã đổi từ đó (độ lệch lưu trong runtime trừ `ScrollInfo::offset` đã áp, của mọi
   `ScrollView` tổ tiên). Chưa có layout (khung đầu, danh sách mới hay bị đặt lại): `V = [0, ⌈cao cửa sổ / h⌉)`.
2. *Vật chất hoá*: `M = (V ± overscan) ∩ [0, total)`; gọi `row(i)` cho `i ∈ M`, dựng con bằng đúng hàm `entry`
   (`widgets/list.rs:353-358`), chép `disabled` của danh sách xuống hàng (hàng không thừa hưởng: `components.rs:661-672`).
3. *Kiểm rồi áp*: khoá trong `M` không trùng (HashSet O(|M|)), `resolve` cả cây đã mở rộng, rồi `apply(resolved, old)` với
   `old` = cây đã mở rộng của lần áp trước.
4. *Sửa trong khung*: sau layout và `apply_request` của `build_frame`, tính `V` thật; nếu `V ⊄ M` thì mở rộng lại, `apply`
   lần hai (`old` = cây của lần một), rồi **gộp vào lần layout lại có sẵn** ở `app.rs:566-572` (tối đa 2 layout/khung như
   hôm nay, tối đa 2 `apply`).
5. Nhánh chỉ layout lại (cuộn): nếu `V` dự đoán ⊄ `M` hiện có thì vật chất hoá lại **không gọi `view`** (sao chép cây đã lưu,
   thay con của danh sách, `apply`); nếu không thì layout lại thuần như hôm nay.

Vì sao hội tụ sau đúng một lần sửa (V1, `Fixed`): chiều cao danh sách là `total · h`, không phụ thuộc `M`; nên layout của
mọi node ngoài con của danh sách, `max_offset` và độ lệch đã kẹp không đổi khi `M` đổi; `apply_request` đã chạy (yêu cầu
cuộn đã bị lấy, `take_scroll_request`, `runtime.rs:792-794`). Do đó `V` sau lần sửa bằng `V` trước nó.

**(B) Hai lượt `view`.** Danh sách phát thông điệp "dải thấy được đổi" (`on_range`), app lưu dải vào model, `view` lần sau
chỉ dựng các hàng đó; UiApp chạy lại `update` + `view` trong cùng khung nếu dải sai. API Elm thuần, nhưng: (1) cuộn hết là
"chỉ layout lại" (trái `app.rs:10-12`, `:621-622`): mỗi khung cuộn gọi `view` 1–2 lần, O(cả app); (2) thông điệp phát
**giữa** dựng khung, trái hợp đồng "chuyển trạng thái do chốt khung được báo sau khi khung được vẽ" (`app.rs:606-610`); (3)
app phải tự giữ dải và tự dựng hàng đúng dải (dễ sai, khó mô hình hoá); (4) `view` lần hai lỗi giữa khung để lại lần áp một
đã chốt: hai giao dịch trong một khung, `layout_stale` phải định nghĩa lại.

**(C) Lá tự vẽ giữ cửa sổ dữ liệu.** Một node duy nhất tự vẽ hàng thấy được và tự hit-test vùng con (như `TabBar`, hover
qua `hover_part`), cuộn qua `ScrollIntent`. Không đụng reconcile, rẻ nhất. Bị loại vì đi ngược bài học đã trả giá của U-LIST:
"hàng là node của `InputIndex`; không có phép tính vùng nào trong `list.rs`" (`changes/U-LIST.md:44-47`, `:150`; doc
`widgets/list.rs:14-17`); U-TABS mất bốn vòng sửa vùng con. Phải làm lại hover/nhấn/capture/chuỗi nhấp/phạm vi modal/
`audit_targets` cho vùng con, và `ListEntry` không dùng lại được.

| | (A) vật chất hoá trong UiApp | (B) hai lượt `view` | (C) lá tự vẽ |
|---|---|---|---|
| U-R2: `apply(old)` phải là cây áp lần trước ([R2] `runtime.rs:504-515`) | giữ: `self.tree` là **cây đã mở rộng**; lần hai dùng cây lần một | giữ nhưng hai `view`/khung | không liên quan (không con) |
| U-R2: bit theo nút (`Node::mark` hợp trong khung, [R2] `runtime.rs:373`) | hàng vào `FRESH`, ra vào `retired_nodes`, `list` nhận `STRUCTURE` (khoá con đổi); hai `apply` trong khung **hợp** bit | như (A) | chỉ `PAINT` trên một node |
| U-R2: `layout_stale` ([R2] `app.rs:1435`, `:1441`) | lỗi kiểm ở dự đoán = lỗi dựng khung như nay; **`relayout` lần đầu có thể lỗi thật** (khoá trùng khi cuộn): M30 hết tương đương (mục 5.4) | cần định nghĩa lại cho khung hai `view` | không đổi |
| U-R2: `queued`/`unpainted` ([R2] `runtime.rs:367`, `:725-760`) | không đổi: hàng là `list_entry`, không có setter ghi sau vẽ; đời bị gỡ bỏ qua bằng thế hệ arena | không đổi | không đổi |
| Chi phí ↓ ở 10.000 hàng | `view` O(app) + `apply`/layout/chỉ mục O(app + \|M\|) | như (A) + `view` thứ hai khi dải đổi | O(app) |
| Chi phí con lăn | `relayout`, + sao chép cây O(app) và `apply` khi dải đổi | `view` mỗi lần dải đổi | `relayout` |
| Focus / modal / IME / overlay | như `ListView` (hàng là node, `focus_owner` `dispatch.rs:807-819`; modal chặn qua chỉ mục) | như (A) | làm lại từ đầu |
| API mới (`Experimental:`) | `VirtualList`, `RowHeight`, `Element::virtual_list`, `ElementKind::VirtualList` (enum `#[non_exhaustive]`, `components.rs:119`) | như (A) + `on_range` + quy ước cho app | như (A), không `ElementKind` con |
| Rủi ro chính | thêm `apply` vào nhánh cuộn (đổi bất biến U-R2 "layout lại không qua `apply`", [R2] `runtime.rs:511-512`) | đổi hợp đồng thứ tự sự kiện | lặp lỗi vùng con |

**Khuyến nghị: (A).** Giữ `Ui::view(&self)` và hợp đồng "cuộn không gọi `view`", dùng lại toàn bộ đường input/vẽ của
`ListView`, thoả bất biến `old` của U-R2 khi lưu cây đã mở rộng, và không chờ U-R4. Chỗ đổi bất biến (nhánh cuộn có thể
`apply`) được kiểm tường minh (mục 5).

### 2.3 Điểm nối chính xác (A)

| Việc | Ở đâu (mã hiện có) | Thay đổi |
|---|---|---|
| Mở rộng trước khi kiểm | `rebuild`: giữa `view` và `resolve` (`app.rs:1542-1546`; [R2] `:1694-1709`) | `virtual_list::expand(&mut tree, plan)`; `tree` của `view` được sở hữu nên sửa tại chỗ |
| Vật chất hoá khi cuộn | `relayout` trước `resolve` (`app.rs:1653-1654`; [R2] `:1815`) | dải đổi: sao chép `self.tree`, mở rộng, `resolve`, `apply(old = self.tree)`, `gone`/`fresh` không còn luôn rỗng (`FrameDelta`, `app.rs:525-532`, `:1660-1664`) |
| Sửa trong khung | `build_frame` sau `apply_request` (`app.rs:566-572`; [R2] `:639`) | `build_frame` trả "cần dải mới" thay vì tự áp (nó chỉ có `&ResolvedTree`); nơi gọi mở rộng, kiểm, `apply`, rồi gọi lại phần layout + chỉ mục + `settle_focus`/`settle_capture` |
| Oracle dựng lại cũ | `rebuild_by_clone` (`app.rs:1600-1642`, `cfg(test)`) | gọi cùng `expand`, cùng thứ tự |
| Layout hàng theo chỉ số | `kind_layout` (`layouts.rs:615-700`), thân `layout_resolved` (`:1073`) | `VirtualList`: chế độ mới, cao `total·h`, con thứ `k` ở `y = content.top + top(start + k)`, cao đúng `h` (không sàn `list_row_height`, xem Q5) |
| Hộp hàng hoạt động | `list::active_row` (`widgets/list.rs:595-605`) dùng ở vẽ vòng (`paint.rs:442-443`) và cuộn-vào-khung (`widgets/scroll.rs:227-237`) | đổi thành **một** hàm trả `Rect`: `ListView` lấy rect node hàng; `VirtualList` tính từ bảng chiều cao (snap như layout), **không cần node**. Không sửa thì hàng hoạt động ngoài `M` rơi về `focus_ring_box(cả danh sách)` cao 280.000 dp |
| Bàn phím | `list_navigate` (`dispatch.rs:2201-2228`) đọc hàng từ chỉ mục (`rows`, `:823-835`) | `VirtualList` điều hướng theo **chỉ số** `0..total`; `list::respond`/`resolve_active` (`widgets/list.rs:433-438`, `:493-565`) tổng quát hoá qua một trait nguồn hàng để hai widget dùng **một** hàm |
| Chốt hàng hoạt động | `settle_active` (`dispatch.rs:2235-2250`) | `VirtualList`: theo khoá + gợi ý chỉ số (mục 4) |
| Trạng thái riêng | `WidgetState` (`runtime.rs:177-208`) | **không** thêm bảng/dải vào `WidgetState`: U-R2 so và chép `WidgetState` mỗi nút mỗi khung ([R2] `runtime.rs:700`, `:725-735`). Bảng phụ trong `UiRuntime` theo đời node danh sách (mục 3) |

## 3. Mô hình dữ liệu

### 3.1 API đề xuất (mọi mục `Experimental:`)

```rust
// widgets/virtual_list.rs
#[non_exhaustive] pub enum RowHeight { Fixed(f32) /* V2 thêm: Estimated { guess: f32 } */ }
pub struct VirtualList<Msg> { /* total, row: Callback<usize, ListItem<Msg>>, key_of: Option<Callback<usize, Key>>,
                                 row_height, overscan, first_selected: Option<usize>, index_of: Option<Callback<Key, Option<usize>>> */ }
impl<Msg> VirtualList<Msg> {
    pub fn new(total: usize, row_height: RowHeight, row: impl Fn(usize) -> ListItem<Msg> + Send + Sync + 'static) -> Self;
    pub fn key_of(self, f: impl Fn(usize) -> Key + Send + Sync + 'static) -> Self;      // mặc định: row(i).key
    pub fn overscan(self, rows: usize) -> Self;                                          // mặc định 4, kẹp ≥ 1
    pub fn first_selected(self, index: Option<usize>) -> Self;                          // Q3
    pub fn index_of(self, f: impl Fn(Key) -> Option<usize> + Send + Sync + 'static) -> Self; // Q4, tuỳ chọn
}
impl<Msg> Element<Msg> { pub fn virtual_list(list: VirtualList<Msg>) -> Self; }   // rộng Fill(1.0), focus được
```

- Closure bọc `Callback` (`callback.rs:15-39`: `Clone` = `Arc`, `PartialEq` = cùng địa chỉ) để `Element` giữ `Clone +
  PartialEq + Debug + Send + Sync` (`components.rs:341`). `row`/`key_of` phải thuần (ADR H8): UiApp gọi chúng **ngoài**
  `view` (khi cuộn, khi Enter trên hàng hoạt động ngoài `M`). App giữ dữ liệu trong `Arc` để `view` chỉ nhân bản con trỏ.
- `classify` (H1): `total`, `row_height` → `LAYOUT | PAINT` trên node danh sách; `overscan`, `first_selected`, closure →
  không bit (ảnh hưởng của chúng hiện qua con được vật chất hoá, tự phân loại; như H3 với thông điệp). Mẫu `samples()` của
  test phủ trường thêm `virtual_list`.

### 3.2 Bảng chiều cao và độ phức tạp

- **V1 `Fixed(h)`**: không có bảng. `top(i) = i·h` (tính f64 rồi về f32), `row_at(y) = ⌊y/h⌋`, tổng `total·h`. Bộ nhớ O(1).
  Giới hạn: `total·h ≤ MAX_DIMENSION = 1e7` dp (`layouts.rs:505-507`; layout kẹp mọi chiều dài): ở h = 28 là ≈ 357.000 hàng;
  vượt thì `total` hiệu lực bị kẹp và ghi rõ trong doc (chọn kẹp, không panic).
- **V2 `Estimated { guess }`**: `heights: Vec<f32>` (4 B/hàng; chưa đo = `guess`) + Fenwick `Vec<f64>` (8 B/hàng) + bit "đã đo"
  (1 bit) ≈ **12,1 B/hàng ≤ 16 B**. Neo: sau mỗi khung chốt, lưu (khoá của hàng đầu thấy được, độ lệch trong hàng); khung sau
  nếu chiều cao phía trên neo đổi thì `set_scroll_offset(top(neo) + độ lệch)` trước layout (cuộn không nhảy).

| Thao tác | V1 | V2 (Fenwick) |
|---|---|---|
| cuộn: tìm dải `V` từ độ lệch | O(1) | O(log n) (nâng nhị phân trên Fenwick) |
| reveal hàng `i` (hộp từ bảng) | O(1) | O(log n) |
| đổi chiều cao một hàng | — | O(log n) |
| chèn/xoá giữa chừng (`total` đổi) | O(1) | O(n) dựng lại Fenwick (10.000 hàng: cỡ chục µs, **chưa đo**); chiều cao đã đo bám theo chỉ số, hàng vật chất hoá có khoá khác khoá đã ghi thì coi là chưa đo |
| mỗi khung | O(\|M\|) lời gọi `row` | O(\|M\| + log n) |

### 3.3 Trạng thái theo đời node danh sách (bảng phụ trong `UiRuntime`)

`VirtualState { start: usize, len: usize, active_hint: Option<usize>, anchor (V2), heights (V2) }`. Sống đúng bằng đời node
(đời mới: rỗng; gỡ hay đặt lại: xoá; cùng chỗ U-R2 ghi `retired_nodes`, [R2] `runtime.rs:537`, `:574`). Không thuộc
`WidgetState` (lý do ở mục 2.3). `active_item: Option<Key>` vẫn ở `WidgetState` (`runtime.rs:197-201`), setter
`set_active_item` (`:885-893`) giữ nguyên.

## 4. Hành vi giữ nguyên so với `ListView`

| Hành vi | `ListView` hôm nay | `VirtualList` (V1) |
|---|---|---|
| Mục hoạt động theo **khoá** | `resolve_active`: khoá lưu, rồi mục chọn đầu, rồi hàng đầu (`widgets/list.rs:433-438`) | cùng hàm (qua trait nguồn hàng). Tìm khoá: `key_of(active_hint) == khoá` O(1); trượt thì `index_of` (nếu có) rồi quét `key_of` O(total) (chỉ ở khung gợi ý trượt; bộ đếm `virtual_key_scans`). Mục chọn đầu = `first_selected` (Q3) |
| Hàng hoạt động ngoài khung | hàng vẫn là node | không cần node: điều hướng theo chỉ số, Enter/Space gọi `row(active)` |
| Reveal | `ScrollIntent::KeyboardFocus(list)` (`dispatch.rs:2224-2225`), hộp `active_row` | như cũ, hộp từ bảng chiều cao (mục 2.3) |
| Thanh cuộn, con lăn, kéo, phím của `ScrollView`, phân xử U7 | theo `content_size` | danh sách cao `total·h` nên `max_offset`, con trượt, phân xử (`widgets/scroll.rs:126-153`) không đổi |
| Focus, Tab một điểm dừng, modal, bẫy Tab | `focus_owner`, chỉ mục input | không đổi (hàng là node) |
| Nhấn chọn, nhấp đúp | `press` đặt hàng hoạt động (`dispatch.rs:1787-1793`), chuỗi nhấp U-LIST | không đổi; thêm ghi `active_hint` = `start + vị trí con` |
| Thu nhóm | `ListSection` thu bỏ mục khỏi cây (`widgets/list.rs:317-349`) | app đổi `total`/`row`; hàng tiêu đề cần kiểu hàng mới (Q2) |
| Vô hiệu | lan xuống hàng có lúc gọi (`components.rs:661-672`) | `expand` chép `disabled` cho mọi hàng sinh ra |
| PageUp/PageDown | bị nuốt (`widgets/list.rs:44-45`) | giữ nguyên (Q10) |
| Trợ năng | crate chưa có (`widgets/tabs.rs:97-98`) | không làm; yêu cầu ghi lại cho WP trợ năng: công bố `total` và chỉ số hàng hoạt động, không cần node hàng ngoài khung |

**Lệch có chủ ý (đưa vào mô hình như ngoại lệ có tên):** D1 khoá trùng chỉ phát hiện trong `M` (ListView: cả danh sách);
D2 hàng rời `M` rồi quay lại là **đời mới** (chuỗi nhấp đúp đang `Completed` trên hàng đó bị `Lost`; ListView giữ); D3 hàng ra
khỏi `M` khi đang nhấn: cú nhấp bị huỷ qua `retire` thay vì qua clip (kết quả quan sát giống nhau).

## 5. Kế hoạch kiểm

### 5.1 Bảng trạng thái một khung và bất biến

| Pha | Vào | Việc | Bất biến sau pha |
|---|---|---|---|
| P1 dự đoán | layout đã chốt, độ lệch lưu | `V_pred`; dựng lại: `M := T(V_pred)`; cuộn: giữ `M` nếu `V_pred ⊆ M` và `total`, `h` không đổi | `M = T(·) ∩ [0,total)` |
| P2 kiểm | cây mở rộng | khoá `M` không trùng, `resolve`, `check_layout_input` | lỗi: không đổi gì (U-R1), `layout_stale` bật như [R2] `app.rs:1435`/`:1441` |
| P3 áp | `old` = cây áp trước | `apply` | `self.tree` (sau khung) là cây **đã mở rộng** đã áp cuối |
| P4 layout + cuộn | | `build_frame` tới `apply_request` | |
| P5 sửa | `V_act` | `V_act ⊄ M` → `M := T(V_act)`, kiểm, `apply` lần hai, layout lần hai | `V_act ⊆ M`; số `apply` ≤ 2, số layout ≤ 2 |
| P6 chốt | | chỉ mục, `settle_*`, vẽ | I1–I7 |

`T(V) = [V.start − o, V.end + o) ∩ [0,total)`, `o = overscan ≥ 1`. `V` = hàng giao (`clip` của node danh sách ∩ cửa sổ).
- I1 `V ⊆ M` sau mỗi khung dựng thành công. I2 `|M| ≤ ⌈H/h⌉ + 1 + 2o` với H = chiều cao vùng thấy được lúc vật chất hoá
  (≤ chiều cao cửa sổ). I3 rect hàng `i` trong layout = hộp từ bảng (cùng snap). I4 `active_item` luôn trỏ một chỉ số `< total`
  hoặc `None` khi `total = 0`. I5 `row` chỉ được gọi cho `i ∈ M` và hàng hoạt động (bộ đếm). I6 cuộn không gọi `view`. I7
  `VirtualState` chết cùng đời node.

### 5.2 Mô hình tham chiếu ngẫu nhiên so với `ListView`

Hai app cùng dữ liệu, cùng khoá node danh sách, trong cùng `ScrollView`: một dùng `Element::list(ListView::flat(...))`, một
`Element::virtual_list`. Kịch bản: hạt cố định, PRNG xorshift tự viết (như U-LIST), ≥ 150 hạt × 50 thao tác: ↑/↓/Home/End/
Enter/Space/←/→ (cả lặp), nhấp/nhấp đúp/nhấn-nhả lệch hàng, con lăn, kéo con trượt, Tab/Shift+Tab, chèn/xoá/đổi chỗ dữ liệu
(trên/trong/dưới khung), đổi `total` về 0, đổi cỡ cửa sổ, mở/đóng modal. Sau **mỗi** thao tác so:
1. dãy thông điệp phát ra; 2. `active_item`; 3. widget đang focus; 4. `ScrollInfo::offset`, `max_offset`, con trượt của
`ScrollView`; 5. rect của mọi hàng giao clip (id giống nhau vì cùng khoá); 6. **danh sách vẽ** cả khung (ListView chỉ vẽ hàng
giao clip, `changes/U-LIST.md:79`, nên hai danh sách phải bằng nhau); 7. đúng một vòng focus khi có focus; 8. `click_count`;
9. (chỉ ảo hoá) I1, I2, I5 và số `apply`/khung ≤ 2. Đếm phủ theo ô (phím × nhánh, như `model::EXPECTED` của U-LIST) và
assert mọi ô > 0. D1–D3 không sinh trong kịch bản so sánh; có test riêng.

### 5.3 Test (tên; ≥ 30)

`tests/virtual_list.rs`: `fixed_rows_materialize_only_the_window_plus_overscan`, `node_count_is_bounded_for_300_10k_and_100k_rows`,
`the_list_is_as_tall_as_total_times_row_height`, `rows_sit_at_index_times_height_after_any_scroll`,
`keyboard_reaches_row_9000_of_10000_with_the_list_view_offset` (độ lệch `(9000+1)·28 − 280`), `home_and_end_jump_to_the_first_and_last_row`,
`end_then_up_stops_each_row_exactly_at_the_edge`, `dragging_the_thumb_to_row_9000_covers_it_in_the_same_frame`,
`wheel_scroll_rematerializes_without_calling_view`, `a_down_press_needs_no_correction_pass`,
`an_offscreen_active_row_survives_and_down_reveals_it`, `enter_and_space_on_an_offscreen_active_row_send_its_messages`,
`click_selects_and_double_click_activates`, `a_click_does_not_scroll`, `a_row_leaving_the_window_while_pressed_cancels_the_click`,
`a_completed_click_chain_is_lost_when_its_row_leaves_and_returns` (D2), `inserting_rows_above_keeps_the_active_item_by_key`,
`deleting_rows_in_the_middle_keeps_the_active_key_with_and_without_index_of`,
`deleting_the_active_row_falls_back_to_first_selected_then_the_first_row`, `shrinking_total_clamps_the_offset_and_the_window`,
`tab_is_one_stop_and_shift_tab_leaves`, `a_modal_blocks_keys_clicks_and_focus_of_the_list_below_it`,
`a_disabled_virtual_list_disables_every_materialized_row`, `duplicate_keys_in_the_window_keep_the_last_good_frame` (D1),
`a_duplicate_key_found_while_scrolling_marks_the_layout_stale`, `a_first_frame_in_a_tall_window_is_covered`,
`resizing_taller_covers_the_new_viewport`, `two_virtual_lists_in_one_scroll_view_are_both_covered`,
`a_virtual_list_outside_any_scroll_view_covers_the_window`, `the_ring_box_from_the_table_equals_the_row_rect`,
`row_is_called_only_for_materialized_rows_and_the_active_row`, `touch_targets_contrast_and_text_sizes_pass_in_both_themes`;
golden `tests/golden/virtual_list/{top_light,top_dark,row_9000_light}.txt`.
`tests/virtual_list_model.rs`: `random_reference_model_agrees_with_list_view`, `the_random_scenarios_are_deterministic_and_cover_every_cell`.
Trong crate: `invalidation.rs` `classify_ignores_row_closures_and_marks_total_change_layout`; `invalidation_model` (của [R2])
`materialization_bits_new_rows_fresh_list_structure_old_rows_retired`, `a_frame_with_two_applies_ors_bits_and_counts_both`,
`the_invalidation_oracle_holds_on_virtual_list_scenarios` (oracle `check`/`paint_traced` của U-R2 trên kịch bản cuộn/↓/kéo);
`runtime.rs` `virtual_state_dies_with_the_list_life`; `tests/bench_virtual_list.rs` `samples_time_exactly_the_frames_they_claim`.

### 5.4 Mutation (≥ 12; mỗi cái phải đỏ ít nhất một test có tên)

| # | Đột biến | Bị bắt bởi |
|---|---|---|
| V1 | `M = V` (bỏ overscan) | `a_down_press_needs_no_correction_pass` |
| V2 | dự đoán bỏ phần độ lệch đổi từ khung trước | `wheel_scroll_…`, mô hình (danh sách vẽ thiếu hàng) |
| V3 | bỏ pha sửa P5 | `dragging_the_thumb_…`, `resizing_taller_…` |
| V4 | con xếp từ 0 (bỏ `start`) | `rows_sit_at_…`, I3 |
| V5 | chiều cao danh sách = `\|M\|·h` | `the_list_is_as_tall_…`, `keyboard_reaches_row_9000_…` |
| V6 | hộp hàng hoạt động ngoài `M` = cả danh sách | `an_offscreen_active_row_…`, `keyboard_reaches_…` |
| V7 | tin `active_hint` không so `key_of` | `inserting_rows_above_…` |
| V8 | fallback bỏ `first_selected` | `deleting_the_active_row_…`, mô hình |
| V9 | `expand` không chép `disabled` | `a_disabled_virtual_list_…` |
| V10 | `relayout` không vật chất hoá lại | `wheel_scroll_…`, mô hình |
| V11 | vật chất hoá khi cuộn gọi `apply(.., None)` | `materialization_bits_…` (`nodes_classified`) |
| V12 | `VirtualState` không xoá khi đời kết thúc | `virtual_state_dies_…` |
| V13 | `relayout` lỗi không bật `layout_stale` (= M30 của U-R2, `U-R2.md:302`, nay hết tương đương) | `a_duplicate_key_found_while_scrolling_…` |
| V14 | ↓ không kẹp ở `total − 1` | `home_and_end_…`, mô hình |
| V15 | `expand` gọi `row` cho mọi `i < total` | `row_is_called_only_…` |
| V16 | `classify` bỏ `total` | `classify_ignores_row_closures_…` |
| V17 | `view` được gọi ở nhánh cuộn (đánh dấu `dirty` khi dải đổi) | `wheel_scroll_…` (`view_count`) |

### 5.5 Bench `bench_virtual_list` (`tests/bench_virtual_list.rs`, `#[ignore]`, chỉ API công khai)

- Cây: như `bench_list_rows` (cột [`ScrollView` 280 dp chứa danh sách, nút], đo chữ giả của `FakeHost`) để so được với 106 ms;
  thêm biến thể `ScrollView` 800 dp. `total` ∈ {300, 10.000, 100.000}, overscan 4, `Fixed(28)`. Cùng tệp đo `ListView` ở 300
  hàng làm mốc.
- **Đúng một khung mỗi mẫu** (bài học `changes/U-LIST-MEASURE.md:526-527`, `:584-588`): thao tác đưa vào bằng
  `Harness::send_before_redraw` (`testing/harness.rs:98-104`, không phát khung), rồi đo đúng một `render`; mỗi mẫu assert
  `redraw_count` tăng đúng 1 từ trước thao tác, `view_count` tăng 1 ở mẫu phím và 0 ở mẫu con lăn/kéo, độ lệch đổi ở mẫu cuộn.
  "Một lần nhấn ↓ (nhấn + nhả)" = mẫu khung của sự kiện nhấn **cộng** mẫu khung của sự kiện nhả nếu sự kiện nhả xin khung
  (nhả có xin khung không: **chưa kiểm**; test thường `samples_time_exactly_the_frames_they_claim` chốt con số đó). Mẫu: khung
  đầu (harness mới + một `render`), ↓, End, con lăn 1 nấc, kéo con trượt tới hàng 9.000.
- In thêm `frame_stats()`: `view_calls`, `nodes_reconciled`, `node_allocs`, `nodes_classified` ([R2]), số `apply`/khung, số
  hàng sống (I2).
- Chạy: home1 qua `pm/tools/remote-check.sh`, `--release`, mỗi cây build trong thư mục và `target` riêng (`touch` sau
  `git archive`), `taskset -c 5`, 30 khung khởi động, 400 mẫu mỗi tình huống, ≥ 8 vòng, ghi load average mỗi vòng; báo trung vị
  qua các vòng của p50/p95/p99 và min p50 (cách của `changes/U-LIST-MEASURE.md:946-951`). So với ngân sách mục 1 bằng số
  tuyệt đối; nhiễu máy dùng chung không được dùng để "đạt có điều kiện" mà không ghi rõ (bài học `:962-968`).

## 6. Pha, thứ tự commit, tệp

**V1 (`Fixed`)**, mỗi commit một ý, gate đầy đủ ở commit cuối, `clippy` + test liên quan ở commit trung gian:
1. `widgets/list.rs`, `paint.rs`, `widgets/scroll.rs`, `dispatch.rs`: trait nguồn hàng cho `respond`/`resolve_active`; hộp hàng
   hoạt động trả `Rect`. Không đổi hành vi (test U-LIST xanh nguyên).
2. `widgets/virtual_list.rs`, `widgets/mod.rs`, `components.rs` (biến thể, `tag`, `is_focusable`), `invalidation.rs`
   (`classify`, `samples()`), `layouts.rs` (`kind_layout`, xếp theo chỉ số), `paint.rs`: widget và layout, chưa nối UiApp.
3. `runtime.rs` (`VirtualState`), `app.rs` (`expand` ở `rebuild`/`rebuild_by_clone`, vật chất hoá ở `relayout`, pha sửa),
   `dispatch.rs` (`Behavior::List` mang nguồn hàng; điều hướng theo chỉ số; `press` ghi gợi ý).
4. `tests/virtual_list.rs`, golden; 5. `tests/virtual_list_model.rs`; 6. `tests/bench_virtual_list.rs`;
7. sửa doc U-R2 bị đổi (bình luận [R2] `runtime.rs:511-512`, doc `relayout`, `U-R2.md:143`/`:302`);
8. `python tools/generate_codemap.py` rồi `--check`, commit `docs/CODEMAP.*` (CLAUDE.md); 9. `changes/U-VIRTUAL-LIST.md`.

**V2 (`Estimated`)**: bảng + Fenwick + neo trong `widgets/virtual_list.rs`, `layouts.rs` đọc bảng qua `&UiRuntime`; chỉ mở khi có
nguồn hàng cao thay đổi (Q6).

| Tệp | V1 | V2 | Đụng U-R2 (#38) | Đụng U-R3 | Đụng TextArea |
|---|---|---|---|---|---|
| `app.rs` | C | n | **C** (`redraw`, `rebuild`, `relayout`) | C (cờ bẩn) | — |
| `runtime.rs` | C | n | **C** (`apply`) | C | — |
| `layouts.rs` | C | C | — | C (cache layout) | n (`kind_layout` có nhánh `TextArea`) |
| `invalidation.rs` | n | n | C | C | n |
| `dispatch.rs` | C | — | — | — | n (match `Behavior`) |
| `components.rs`, `paint.rs`, `widgets/{list,scroll,mod}.rs` | C/n | — | `paint.rs` C | — | n |
| `widgets/virtual_list.rs`, `tests/virtual_list*.rs`, `tests/bench_virtual_list.rs`, golden | C | C | — | — | — |

- **U-R2**: cùng hàm `redraw`/`rebuild`/`relayout`/`apply`; mã chỉ bắt đầu sau khi #38 vào `main`, rồi rebase.
- **U-R3** (chưa mở; điều kiện: đo lại ngân sách U-R2, issue #36, `U-R2.md:465`, `:514-516`): phải biết (a) nhánh cuộn có thể `apply`;
  (b) V2 có đầu vào layout ngoài `Element`/`WidgetState` (bảng chiều cao) cần nguồn bit `LAYOUT` cho node danh sách. Khuyến
  nghị V1 trước U-R3; U-R3 thêm kịch bản danh sách ảo vào fuzz của nó.
- **TextArea**: không phụ thuộc (quyết định ở `changes/U-MULTILINE-EDITOR.md:91-101`: ảo hoá theo dòng trong một node); chỉ xung
  đột nhánh `match`.

## 7. Rủi ro, câu hỏi mở, điều kiện bắt đầu

**Rủi ro.** R1 nhánh cuộn có `apply` (đổi bất biến U-R2, có test V11/V13). R2 sao chép cây O(app) mỗi lần dải đổi khi cuộn
(app lớn thì đáng kể; chưa đo; phương án sau: `apply` riêng cây con). R3 độ chính xác `f32` ở toạ độ lớn (ulp ≈ 1/32 dp ở
280.000 dp, ≈ 1 dp gần `1e7`), tính f64 rồi snap. R4 `row` không thuần (đọc trạng thái chia sẻ) cho hàng sai khi cuộn không
`view`: lỗi app, chỉ ghi doc. R5 mô hình so với `ListView` cần ngoại lệ D1–D3. R6 khoá trùng phát hiện ở P5 (sau `apply`
lần một) không thể huỷ lần một (Q7).

**Câu hỏi MỞ cho PM / chủ dự án:**
- **Q1** Duyệt (A) thay cho "dựa trên `Element::lazy` U-R4" của §4.19 (lý do ở 2.1: `lazy` không thấy khung nhìn)?
- **Q2** `row` trả `ListItem` (§4.19) không biểu diễn tiêu đề nhóm, nhưng §4.19 đòi "thu nhóm như `ListView`". Thêm
  `VirtualRow::{Header, Item}` (khuyến nghị) hay V1 chỉ danh sách phẳng?
- **Q3** Fallback "mục chọn đầu" cần biết mục chọn mà không gọi `row` O(total): app cấp `first_selected(Option<usize>)`
  (khuyến nghị; debug assert khớp các hàng trong `M`) hay chấp nhận quét?
- **Q4** `index_of` tuỳ chọn + quét `key_of` O(total) khi gợi ý trượt: chấp nhận chi phí đó ở khung dữ liệu đổi?
- **Q5** `Fixed(h)` khác `list_row_height` (28, `themes.rs:682`): hàng ảo cao đúng `h` (bỏ sàn), bắt buộc `h ≥ min_target` (24,
  `:676`)? Hay chỉ cho chiều cao theo theme? Giữ sàn thì layout lệch bảng (vỡ I3).
- **Q6** Hàng `ListItem` luôn cao cố định (`changes/U-LIST.md:132`), nên V2 `Estimated` chưa có nguồn chiều cao thay đổi. Hoãn V2
  tới khi có kiểu hàng nhiều dòng và một nơi dùng thật?
- **Q7** Khoá trùng chỉ thấy ở P5: giữ khung của lần áp một (hợp lệ, đã layout), ghi `last_error = Reconcile`, **không** bật
  `layout_stale` (layout khớp cây đã áp), khung kế lỗi theo đường thường. Chấp nhận, hay coi cả khung là lỗi?
- **Q8** Chấp nhận lệch D2 (chuỗi nhấp đúp mất khi hàng rời rồi quay lại khung)?
- **Q9** Đổi tài liệu/bình luận của U-R2 (nhánh cuộn có thể `apply`; M30 hết tương đương) trong WP này hay WP riêng?
- **Q10** PageUp/PageDown: giữ như `ListView` (nuốt)?
- **Q11** Định nghĩa ngân sách "nhấn + nhả" = tổng hai mẫu một khung (5.5)?

**Điều kiện bắt đầu mã:** U-R2 vào `main`; PM trả lời Q1, Q2, Q3, Q5; Codex duyệt tài liệu này (§4.19 dòng 949).

**Chưa kiểm** (không đọc mã/không chạy): sự kiện nhả phím có xin khung không; thân `dispatch::press` ngoài `dispatch.rs:1780-1795`;
`settle_capture` khi chủ capture bị gỡ (dựa vào `changes/U-LIST.md:100`); `PaintInput`/`paint.rs` ngoài `:14`, `:328`, `:374`,
`:442-443`; trạng thái PR #38 trên GitHub (chỉ đọc nhánh); nội dung kế hoạch U-R3/U-R4 ngoài các dòng ADR đã dẫn; mọi con số
chi phí đề xuất ở 3.2 và R2 (chưa đo).
