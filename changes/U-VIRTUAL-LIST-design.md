# U-VIRTUAL-LIST, bước 0: tài liệu thiết kế

**V1 đã cài**: kết quả, số đo và chỗ lệch so với tài liệu này ở `changes/U-VIRTUAL-LIST.md`. Phần dưới là thiết kế đã duyệt (dẫn chứng theo cây mã mới: mục 9); V2 chưa có mã.

Đặc tả: `UI-TERM-WPS.md` §4.19 (kế hoạch PM, **ngoài repo**: `pm/macon-engine/plans/UI-TERM-WPS.md` dòng 933–953). §4.19 gọi
tài liệu này là `changes/U-VIRTUAL-LIST.md`; tệp này là bản thiết kế cho PM và Codex duyệt (`-design`). Change note thật
(`changes/U-VIRTUAL-LIST.md`) viết khi cài. **Điều kiện bắt đầu mã: U-R2 (PR macon-ui #38) đã vào `main`** (mục 7, mục 8).
Bản này đã sửa theo Codex `vlist-design-r1` (5 nên sửa + 1 nhỏ) và ghi quyết định của PM cho Q1–Q11 (mục 8).

Quy ước dẫn chứng: mọi `tệp:dòng` của mã là `main` @ `c5fa91e` (sau U-R2 và U-ARCH-HARDEN), đọc lại ngày 2026-12-17; bản đầu dẫn
`123c55d` và nhánh U-R2 `572eab4`, cách ánh xạ ở mục 9. Đường dẫn mã tính từ `crates/macon-ui/src/` (`tests/…` tính từ
`crates/macon-ui/`). Điều chưa đọc ghi **chưa kiểm**. Không có lệnh `cargo` nào chạy cho tài liệu này.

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
  | 10.000 hàng, một lần nhấn ↓ (nhấn + nhả) | p50 **≤ 4 ms**, phân vị trên **tổng** thời gian khung của từng cặp nhấn–nhả (mục 5.5) |
  | Số node sống của danh sách | ≤ khung nhìn / chiều cao hàng + 2·overscan + hằng số (mục 5.1 chốt công thức) |
  | Khung đầu | ≤ 5 ms |
  | Bộ nhớ theo `total` | ≤ O(total · 16 B) (bảng chiều cao, V2) |

## 2. Cơ chế cấp con theo khung nhìn (quyết định chính)

### 2.1 Đường ống hiện có và điểm nối

`redraw` (`app.rs:1309-1386`) chạy một trong hai nhánh rồi vẽ:

| Nhánh | Khi nào | Bước | Dẫn chứng |
|---|---|---|---|
| dựng lại | `dirty` (mọi sự kiện tới app, mọi lần nhấn phím: `app.rs:558-563`, `:584-585`) | `view` → `ResolvedTree::resolve` (kiểm khoá) → `check_layout_input` → `runtime.apply` → `build_frame` → `self.tree = Some(tree)` | `app.rs:1626-1684`, `apply(&resolved, self.tree.as_ref())` ở `:1641` |
| chỉ layout lại | `needs_relayout` (cuộn: `set_scroll_offset`, `scroll_intent` đặt cờ: `runtime.rs:1129-1151`) | kiểm → `build_frame` trên **cây cũ**; không `view`, không `apply` | `app.rs:1751-1779`; doc `app.rs:10-12` ("độ lệch cuộn đổi thì khung kế tiếp chỉ layout lại … không gọi `view`") |

`build_frame` (`app.rs:499-546`): layout (`:510`) → `scroll::sync_offsets` (`:511`) → `InputIndex::build`
(`:513`) → `settle_active` (`:515`) → `settle_tabs`/`settle_overlays`/`settle_focus`/`settle_capture` (`:519-525`) →
`scroll::apply_request` (`:531`); có độ lệch đổi thì **layout và chỉ mục lại đúng một lần** (`:531-537`). Layout là một hàm
nguyên khối trên cả cây (`layouts.rs:901-955…`), đọc `&UiRuntime` (độ lệch cuộn).

Hệ quả: chỗ duy nhất biết kích thước khung nhìn của danh sách là `LayoutTree` (rect, `clip` = "vùng thấy được sau khi cắt
theo các tổ tiên cuộn/cắt", `layouts.rs:222-223`), có **sau** layout; chỗ cấp node là `apply` (**trước** layout). Mọi phương
án phải đặt `row(i)` vào khoảng giữa hai thứ đó, hoặc bỏ node hàng.

**Mâu thuẫn trong đặc tả (nêu, không đoán):** §4.19 dòng 949 dự kiến dựa trên `Element::lazy` của U-R4 (ADR QĐ-5). Nhưng
`lazy` trong ADR là **memo**: `Element::lazy<D>(deps: D, build: fn(&D) -> Element<Msg>)` (ADR dòng 935-939), `build` là con
trỏ `fn` không bắt biến, đầu vào duy nhất là `deps` của app; nó **không** nhận kích thước khung nhìn hay độ lệch cuộn. Thêm
nữa U-R4 chỉ làm "khi số đo đòi" (ADR dòng 331, 1148) và phụ thuộc U-R3. Vậy `lazy` không giải bài này và chờ nó là chặn vô
thời hạn. Đề xuất dưới đây không cần U-R4 và không cần API engine mới.

### 2.2 Ba phương án

**(A) UiApp vật chất hoá hàng trong đường dựng khung (khuyến nghị).** `view` trả một phần tử `virtual_list` **không có con**,
mang mô tả (`total`, `row`, `key_of`, chiều cao, overscan). UiApp tự sinh con `list_entry` cho dải hàng cần thiết.

Hàm dùng chung cho dự đoán và sửa: **`visible(L, list, runtime) -> Range<usize>`**, tính dải hàng thấy được *nếu* layout
`L` được tính lại với độ lệch cuộn **hiện có trong runtime**, không chạy layout. Với `A_1..A_k` là các `ScrollView` tổ tiên của
node danh sách (từ trong ra ngoài) và `Δ_j = eff(runtime.scroll_offset(A_j)) − L[A_j].scroll.offset`, với `eff` đúng phép
layout dùng (NaN → 0, kẹp `[0, max_offset]`, `snap_to_pixel`, rồi kẹp lại; `layouts.rs:1228-1231`). Layout dời mọi hậu duệ của
`A_j` bằng `translate_y` theo độ lệch cộng dồn rồi `snap_rect` (`layouts.rs:1210-1233`); cuộn chỉ theo trục dọc
(`widgets/scroll.rs:152-174`):
- đỉnh danh sách sau cuộn: `y0 = L[list].rect.y − Σ_{j=1..k} Δ_j`;
- dải nhìn tuyệt đối: `B = cửa sổ ∩ ⋂_j dời(L[A_j].rect, −Σ_{i>j} Δ_i)` (vùng nhìn của `A_j` chỉ dời theo các tổ tiên ngoài
  nó), cùng phép `layout_types::intersect` (`layout_types.rs:167`);
- `B` rỗng thì `V = ∅`; không thì `V = [⌊(B.top − y0 − ε)/h_eff⌋, ⌈(B.bottom − y0 + ε)/h_eff⌉) ∩ [0, total_eff)`, `ε = 1/scale` dp
  (một pixel vật lý: phủ sai lệch do `snap_rect`, `layouts.rs:384-393`); phép tính f64, kẹp trước khi đổi sang `usize`
  (mục 3.2).

Hàm này **chính xác** (sai tối đa `ε`, đã được nới) khi giữa `L` và layout mới chỉ khác (a) con của danh sách và (b) độ lệch
cuộn: (a) không dời node nào ngoài danh sách vì kích thước đo của `VirtualList` **không đọc con** (rộng `Fill(1.0)`, cao
`total_eff · h_eff`; hợp đồng của `kind_layout`, test `the_list_size_ignores_its_children`); (b) cuộn dời cả cây con của `A_j`
đi đúng `−Δ_j` theo trục dọc, `max_offset` không đổi vì `content_size` không đổi theo (a), nên `apply_request` (đã kẹp vào
`[0, max_offset]`, `widgets/scroll.rs:166`) không cần kẹp lại.

1. *Dự đoán* (pha P1, trước `apply`, ở cả hai nhánh): `V_pred = visible(layout đã chốt của khung trước, list, runtime)`.
   Chưa có layout (khung đầu, danh sách mới hay bị đặt lại): `V_pred = [0, ⌈cao cửa sổ / h_eff⌉) ∩ [0, total_eff)`. Ở nhánh chỉ
   layout lại `V_pred` chính xác (cùng cây, cùng cỡ cửa sổ: `Resized` luôn dựng lại); ở nhánh dựng lại nó chỉ là dự đoán
   (`view` có thể dời danh sách).
2. *Vật chất hoá*: `M = T(V_pred)` (`T` ở mục 5.1); gọi `row(i)` cho `i ∈ M`, dựng con bằng đúng hàm `entry`
   (`widgets/list.rs:237-242`), chép `disabled` của danh sách xuống hàng (hàng không thừa hưởng: `components.rs:651-661`).
3. *Kiểm rồi áp*: khoá trong `M` không trùng (HashSet O(|M|)), `key_of(i) == khoá của row(i)` với mọi `i ∈ M` (mục 3.1),
   `resolve` cả cây đã mở rộng, rồi `apply(resolved, old)` với `old` = cây đã mở rộng của lần áp trước.
4. *Layout 1* rồi phần đầu `build_frame` tới hết `apply_request` (`app.rs:510-531`), không đổi.
5. *Sửa* (pha P5): ngay sau `apply_request` và **trước** lượt layout lại, `V_fin = visible(layout 1, list, runtime)`, với
   độ lệch runtime đã gồm phần `apply_request` vừa ghi. `V_fin ⊄ M` thì `M := T(V_fin)`, kiểm như bước 3, `apply` lần hai
   (`old` = cây lần một). Lượt layout lại ở `app.rs:531-537` chạy khi `apply_request` đổi độ lệch **hoặc** `M` vừa đổi (điều
   kiện cũ chỉ có vế đầu); đó là lượt layout **cuối**. Theo đoạn trên, layout 2 có đúng `V(layout 2) ⊆ V_fin ⊆ M` mà không
   cần layout thứ ba: **≤ 2 layout và ≤ 2 `apply` mỗi khung, với mọi khoảng cuộn** (kể cả kéo hay End vượt xa `M`, vì
   `V_fin` không đọc `M`). Không có vòng lặp: P5 chạy đúng một lần, sau đó không còn nguồn đổi độ lệch nào trong khung
   (yêu cầu cuộn đã bị lấy, `take_scroll_request`, `runtime.rs:1155-1157`; `sync_offsets` không chạy ở lượt layout lại).
6. Nhánh chỉ layout lại (cuộn): nếu `V_pred ⊄ M` hiện có thì vật chất hoá lại **không gọi `view`** (sao chép cây đã lưu,
   thay con của danh sách, `apply`); nếu không thì layout lại thuần như hôm nay. P5 vẫn chạy (nhánh này cũng có
   `apply_request`, ví dụ `scroll_into_view` của app).

Nhiều danh sách ảo trong một khung: mỗi danh sách tính `V`/`M` riêng; mọi danh sách cần sửa dùng **chung** một `apply` lần
hai.

**(B) Hai lượt `view`.** Danh sách phát thông điệp "dải thấy được đổi" (`on_range`), app lưu dải vào model, `view` lần sau
chỉ dựng các hàng đó; UiApp chạy lại `update` + `view` trong cùng khung nếu dải sai. API Elm thuần, nhưng: (1) cuộn hết là
"chỉ layout lại" (trái `app.rs:10-12`, `:586-587`): mỗi khung cuộn gọi `view` 1–2 lần, O(cả app); (2) thông điệp phát
**giữa** dựng khung, trái hợp đồng "chuyển trạng thái do chốt khung được báo sau khi khung được vẽ" (`app.rs:571-575`); (3)
app phải tự giữ dải và tự dựng hàng đúng dải (dễ sai, khó mô hình hoá); (4) `view` lần hai lỗi giữa khung để lại lần áp một
đã chốt: hai giao dịch trong một khung, `layout_stale` phải định nghĩa lại.

**(C) Lá tự vẽ giữ cửa sổ dữ liệu.** Một node duy nhất tự vẽ hàng thấy được và tự hit-test vùng con (như `TabBar`, hover
qua `hover_part`), cuộn qua `ScrollIntent`. Không đụng reconcile, rẻ nhất. Bị loại vì đi ngược bài học đã trả giá của U-LIST:
"hàng là node của `InputIndex`; không có phép tính vùng nào trong `list.rs`" (`changes/U-LIST.md:44-47`, `:150`; doc
`widgets/list.rs:14-17`); U-TABS mất bốn vòng sửa vùng con. Phải làm lại hover/nhấn/capture/chuỗi nhấp/phạm vi modal/
`audit_targets` cho vùng con, và `ListEntry` không dùng lại được.

| | (A) vật chất hoá trong UiApp | (B) hai lượt `view` | (C) lá tự vẽ |
|---|---|---|---|
| U-R2: `apply(old)` phải là cây áp lần trước (`runtime.rs:554-563`) | giữ: `self.tree` là **cây đã mở rộng**; lần hai dùng cây lần một | giữ nhưng hai `view`/khung | không liên quan (không con) |
| U-R2: bit theo nút (`Node::mark` hợp trong khung, `runtime.rs:421`) | hàng vào `FRESH`, ra vào `retired_nodes`, `list` nhận `STRUCTURE` (khoá con đổi); hai `apply` trong khung **hợp** bit | như (A) | chỉ `PAINT` trên một node |
| U-R2: `layout_stale` (`app.rs:1326`, `:1332`) | lỗi kiểm ở dự đoán = lỗi dựng khung như nay; **`relayout` lần đầu có thể lỗi thật** (khoá trùng khi cuộn): M30 hết tương đương (mục 5.4) | cần định nghĩa lại cho khung hai `view` | không đổi |
| U-R2: `queued`/`unpainted` (`runtime.rs:409`, `:810-849`) | không đổi: hàng là `list_entry`, không có setter ghi sau vẽ; đời bị gỡ bỏ qua bằng thế hệ arena | không đổi | không đổi |
| Chi phí ↓ ở 10.000 hàng | `view` O(app) + `apply`/layout/chỉ mục O(app + \|M\|) | như (A) + `view` thứ hai khi dải đổi | O(app) |
| Chi phí con lăn | `relayout`, + sao chép cây O(app) và `apply` khi dải đổi | `view` mỗi lần dải đổi | `relayout` |
| Focus / modal / IME / overlay | như `ListView` (hàng là node, `focus_owner` `dispatch.rs:765-777`; modal chặn qua chỉ mục) | như (A) | làm lại từ đầu |
| API mới (`Experimental:`) | `VirtualList`, `RowHeight`, `Element::virtual_list`, `ElementKind::VirtualList` (enum `#[non_exhaustive]`, `components.rs:106`) | như (A) + `on_range` + quy ước cho app | như (A), không `ElementKind` con |
| Rủi ro chính | thêm `apply` vào nhánh cuộn (đổi bất biến U-R2 "layout lại không qua `apply`", `runtime.rs:562-563`) | đổi hợp đồng thứ tự sự kiện | lặp lỗi vùng con |

**Khuyến nghị: (A).** Giữ `Ui::view(&self)` và hợp đồng "cuộn không gọi `view`", dùng lại toàn bộ đường input/vẽ của
`ListView`, thoả bất biến `old` của U-R2 khi lưu cây đã mở rộng, và không chờ U-R4. Chỗ đổi bất biến (nhánh cuộn có thể
`apply`) được kiểm tường minh (mục 5).

### 2.3 Điểm nối chính xác (A)

| Việc | Ở đâu (mã hiện có) | Thay đổi |
|---|---|---|
| Mở rộng trước khi kiểm | `rebuild`: giữa `view` và `resolve` (`app.rs:1632-1641`) | `virtual_list::expand(&mut tree, plan)`; `tree` của `view` được sở hữu nên sửa tại chỗ |
| Vật chất hoá khi cuộn | `relayout` trước `resolve` (`app.rs:1757-1758`) | dải đổi: sao chép `self.tree`, mở rộng, `resolve`, `apply(old = self.tree)`, `gone`/`fresh` không còn luôn rỗng (`FrameDelta`, `app.rs:490-497`, `:1765-1769`) |
| Sửa trong khung | `build_frame` sau `apply_request` (`app.rs:531-537`) | `build_frame` tách đôi tại `apply_request`: phần đầu trả layout 1 + cờ "độ lệch đổi"; nơi gọi tính `V_fin = visible(layout 1, …)` (mục 2.2 bước 5), nếu cần thì mở rộng, kiểm, `apply` lần hai, rồi gọi phần sau (layout lại + chỉ mục + `settle_focus`/`settle_capture`) khi độ lệch đổi hoặc `M` đổi. Lỗi kiểm ở đây theo hợp đồng E3 (mục 5.1) |
| Oracle dựng lại cũ | `rebuild_by_clone` (`app.rs:1695-1742`, `cfg(test)`) | gọi cùng `expand`, cùng thứ tự |
| Layout hàng theo chỉ số | `kind_layout` (`layouts.rs:443-528`), thân `layout_resolved` (`:901`) | `VirtualList`: chế độ mới, cao `total_eff·h_eff`, kích thước đo **không đọc con** (điều kiện chính xác của `visible`, mục 2.2), con thứ `k` ở `y = content.top + top(start + k)`, cao đúng `h_eff` (không sàn `list_row_height`; `h_eff ≥ min_target`, mục 3.2, Q5) |
| Hộp hàng hoạt động | `list::active_row` (`widgets/list.rs:479-489`) dùng ở vẽ vòng (`paint.rs:459-460`) và cuộn-vào-khung (`widgets/scroll.rs:139-149`) | đổi thành **một** hàm trả `Rect`: `ListView` lấy rect node hàng; `VirtualList` tính từ bảng chiều cao (snap như layout), **không cần node**. Không sửa thì hàng hoạt động ngoài `M` rơi về `focus_ring_box(cả danh sách)` cao 280.000 dp |
| Bàn phím | `list_navigate` (`dispatch.rs:2159-2186`) đọc hàng từ chỉ mục (`rows`, `:781-793`) | `VirtualList` điều hướng theo **chỉ số** `0..total`; `list::respond`/`resolve_active` (`widgets/list.rs:317-322`, `:377-449`) tổng quát hoá qua một trait nguồn hàng để hai widget dùng **một** hàm |
| Chốt hàng hoạt động | `settle_active` (`dispatch.rs:2193-2208`) | `VirtualList`: theo khoá + gợi ý chỉ số (mục 4) |
| Trạng thái riêng | `WidgetState` (`widget_state.rs:17-48`) | **không** thêm bảng/dải vào `WidgetState`: U-R2 so và chép `WidgetState` mỗi nút mỗi khung (`runtime.rs:771`, `:810-824`). Bảng phụ trong `UiRuntime` theo đời node danh sách (mục 3) |

## 3. Mô hình dữ liệu

### 3.1 API đề xuất (mọi mục `Experimental:`)

```rust
// khai báo ở components/kinds/virtual_list.rs, đường dẫn công khai `macon_ui::widgets::virtual_list` (mục 9)
#[non_exhaustive] pub enum RowHeight { Fixed(f32) /* V2 thêm: Estimated { guess: f32 } */ }
#[non_exhaustive] pub enum VirtualRow<Msg> {                                        // Q2 (mục 8)
    Header(ListHeader<Msg>),                                                       // như hàng tiêu đề của ListView
    Item { item: ListItem<Msg>, header: Option<usize> },                           // chỉ số hàng tiêu đề nhóm (cho ←)
}
pub struct VirtualList<Msg> { /* total, row: Callback<usize, VirtualRow<Msg>>, key_of: Callback<usize, Key>,
                                 row_height, overscan, first_selected: Option<usize>, index_of: Option<Callback<Key, Option<usize>>> */ }
impl<Msg> VirtualList<Msg> {
    pub fn new(total: usize, row_height: RowHeight,
               key_of: impl Fn(usize) -> Key + Send + Sync + 'static,               // BẮT BUỘC, không có mặc định
               row: impl Fn(usize) -> VirtualRow<Msg> + Send + Sync + 'static) -> Self;
    pub fn overscan(self, rows: usize) -> Self;                                          // mặc định 4, kẹp vào [1, 64]
    pub fn first_selected(self, index: Option<usize>) -> Self;                          // Q3
    pub fn index_of(self, f: impl Fn(&Key) -> Option<usize> + Send + Sync + 'static) -> Self; // Q4, tuỳ chọn
}
impl<Msg> Element<Msg> { pub fn virtual_list(list: VirtualList<Msg>) -> Self; }   // rộng Fill(1.0), focus được
```

- **`key_of` bắt buộc** (tham số của `new`; Codex r1 #3, PM chốt): không có mặc định "`row(i)` rồi lấy khoá", nên không đường
  nào gọi `row` chỉ để lấy khoá. Hợp đồng: `key_of(i)` bằng khoá của `row(i)` với mọi `i < total_eff`; UiApp kiểm điều đó
  cho mọi `i ∈ M` ở pha kiểm (O(|M|), mọi bản build), sai thì lỗi có tên `VirtualListError::KeyMismatch { index }` (bọc trong
  `UiError`), xử lý như lỗi kiểm (E1/E2/E3, mục 5.1). Hàng ngoài `M` không kiểm được (sai ở đó là lỗi app, ghi doc).
- `VirtualRow::Item { header }`: chỉ số hàng tiêu đề của nhóm chứa mục (`None` khi nhóm không có tiêu đề); `←` trên mục dùng
  nó để nhảy lên tiêu đề như `ListView` (`widgets/list.rs:39`) mà không quét ngược.
- Closure bọc `Callback` (`callback.rs:15-39`: `Clone` = `Arc`, `PartialEq` = cùng địa chỉ) để `Element` giữ `Clone +
  PartialEq + Debug + Send + Sync` (`components.rs:328`). `row`/`key_of` phải thuần (ADR H8): UiApp gọi chúng **ngoài**
  `view` (khi cuộn, khi Enter trên hàng hoạt động ngoài `M`). App giữ dữ liệu trong `Arc` để `view` chỉ nhân bản con trỏ.
- `classify` (H1): `total`, `row_height` → `LAYOUT | PAINT` trên node danh sách; `overscan`, `first_selected`, closure →
  không bit (ảnh hưởng của chúng hiện qua con được vật chất hoá, tự phân loại; như H3 với thông điệp). Mẫu `samples()` của
  test phủ trường thêm `virtual_list`.

### 3.2 Bảng chiều cao và độ phức tạp

- **Miền đầu vào (Codex r1 #4; mọi ca: kẹp, không lỗi, không panic).** Chọn **kẹp** thay vì lỗi có tên, cùng chính sách
  với layout (`sane` ở `layout_types.rs:149-157`, `clamp_len` ở `layouts.rs:372-380`: kẹp mọi độ dài sai) và vì `min_target` đổi theo theme: lỗi sẽ làm một
  danh sách hợp lệ ở theme này hỏng khung ở theme khác. Giá trị hiệu lực tính một lần mỗi khung, mọi chỗ khác chỉ đọc chúng:

  | Đầu vào | Giá trị hiệu lực |
  |---|---|
  | `Fixed(h)`: `h` NaN, ±∞, ≤ 0 hoặc `< min_target` | `h_eff = theme.controls.min_target` (24, `themes.rs:678`); Q5 (mục 8). Từ mục 10: sàn là `min_target` kẹp vào `[1, MAX_DIMENSION]` (24 khi token không hữu hạn hay ≤ 0) |
  | `Fixed(h)`: `h > MAX_DIMENSION` | `h_eff = MAX_DIMENSION` (`layout_types.rs:147`) |
  | `total` | `total_eff = min(total, ⌊MAX_DIMENSION / h_eff⌋)` (f64); ở `h_eff = 28` là 357.142, ở 24 là 416.666; hàng `≥ total_eff` không tới được (End dừng ở `total_eff − 1`), ghi doc |
  | `total = 0` (hay `total_eff = 0`) | cao 0, `M = ∅`, `active_item = None` (I4), ↑/↓/Home/End/Enter/Space không làm gì (bị nuốt như ListView rỗng), không gọi `row`/`key_of` |
  | `overscan(o)` | `o_eff = o.clamp(1, 64)`: chặn `\|M\|` (I2) dù app truyền `usize::MAX` |
  | `index_of(k) = Some(i)`, `i ≥ total_eff` | coi như `None` (rồi quét, mục 4) |
  | `first_selected(Some(i))`, `i ≥ total_eff` | coi như `None` |
  | `active_hint ≥ total_eff` (sau khi `total` giảm) | bỏ gợi ý, tìm khoá như gợi ý trượt |
  | toạ độ → chỉ số (`row_at`, `visible`) | tính f64; NaN hay âm → 0, `≥ total_eff` → `total_eff`; kẹp rồi mới đổi sang `usize` |
  | dải `T(V)` | `[V.start.saturating_sub(o_eff), V.end.saturating_add(o_eff).min(total_eff))`: không tràn ở `0` hay ở `usize::MAX` |

  `row(i)`/`key_of(i)` chỉ được UiApp gọi với `i < total_eff` (debug assert ở chỗ gọi). Panic **bên trong** closure của app là
  của app (không bắt).
- **V1 `Fixed(h)`**: không có bảng. `top(i) = i·h_eff` (tính f64 rồi về f32), `row_at(y) = ⌊y/h_eff⌋` (kẹp như bảng trên),
  tổng `total_eff·h_eff ≤ MAX_DIMENSION`. Bộ nhớ O(1).
- **V2 `Estimated { guess }`**: Fenwick `Vec<f64>` (8 B/hàng; chiều cao hàng `i` = `prefix(i+1) − prefix(i)`, O(log n), nên
  không cần mảng chiều cao riêng) + **dấu khoá** `Vec<u32>` (4 B/hàng: băm 32 bit của khoá lúc đo, đặt bit thấp = 1; `0` =
  chưa đo, thay bit "đã đo") = **12 B/hàng ≤ 16 B**, gồm cả phần lưu khoá (Codex r1 #6). Dấu chỉ được so ở hàng vật chất hoá
  (khoá đã biết, O(|M|)): khác dấu thì hàng coi là chưa đo (chiều cao về `guess`, đo lại ở khung này). Hàng ngoài `M` giữ
  chiều cao cũ như **ước lượng** (sau chèn/xoá có thể lệch chỉ số; chỉ làm con trượt ước lượng lệch, neo giữ vùng nhìn); trùng
  băm (2⁻³² mỗi hàng) giữ chiều cao cũ tới khi hàng được đo lại khi vào `M`. Neo: sau mỗi khung chốt, lưu (khoá của hàng
  đầu thấy được, độ lệch trong hàng); khung sau nếu chiều cao phía trên neo đổi thì `set_scroll_offset(top(neo) + độ lệch)`
  trước layout (cuộn không nhảy).

| Thao tác | V1 | V2 (Fenwick) |
|---|---|---|
| cuộn: tìm dải `V` từ độ lệch | O(1) | O(log n) (nâng nhị phân trên Fenwick) |
| reveal hàng `i` (hộp từ bảng) | O(1) | O(log n) |
| đổi chiều cao một hàng | — | O(log n) |
| chèn/xoá giữa chừng (`total` đổi) | O(1) | O(n) dựng lại Fenwick (10.000 hàng: cỡ chục µs, **chưa đo**); dấu khoá như trên |
| mỗi khung (`row`) | dựng lại: đúng \|M\| lời gọi `row` (≤ 2\|M\| nếu P5 đổi `M`); chỉ layout lại: 0 nếu `M` giữ, \|M\| nếu vật chất hoá lại | như V1 + O(log n) |
| mỗi khung (`key_of`) | \|M\| lời gọi (kiểm khớp khoá) + 1 (kiểm gợi ý) | như V1 |
| khung dữ liệu đổi, gợi ý trượt, không `index_of` | thêm ≤ `total_eff` lời gọi `key_of`, **0** lời gọi `row` (mục 4) | như V1 |
| sự kiện Enter/Space/←/→ trên hàng hoạt động | Enter/Space/→: 1 lời gọi `row(active)`; ←: ≤ 2 (`row(active)`, rồi `row(header)` nếu là mục trong nhóm có tiêu đề) | như V1 |

### 3.3 Trạng thái theo đời node danh sách (bảng phụ trong `UiRuntime`)

`VirtualState { start: usize, len: usize, active_hint: Option<usize>, anchor (V2), heights (V2) }`. Sống đúng bằng đời node
(đời mới: rỗng; gỡ hay đặt lại: xoá; cùng chỗ U-R2 ghi `retired_nodes`, `runtime.rs:586`, `:629`). Không thuộc
`WidgetState` (lý do ở mục 2.3). `active_item: Option<Key>` vẫn ở `WidgetState` (`widget_state.rs:37-41`), setter
`set_active_item` (`runtime.rs:1271-1279`) giữ nguyên.

## 4. Hành vi giữ nguyên so với `ListView`

| Hành vi | `ListView` hôm nay | `VirtualList` (V1) |
|---|---|---|
| Mục hoạt động theo **khoá** | `resolve_active`: khoá lưu, rồi mục chọn đầu, rồi hàng đầu (`widgets/list.rs:317-322`) | cùng hàm (qua trait nguồn hàng). Tìm khoá, theo thứ tự: (1) `key_of(active_hint) == khoá` (1 lời gọi); (2) `index_of(&khoá)` nếu có, nhận khi `i < total_eff` và `key_of(i) == khoá`; (3) **quét** `key_of` từ gợi ý ra hai phía (`h, h+1, h−1, h+2, …`, kẹp vào `[0, total_eff)`) tới khi gặp khoá hay hết: O(khoảng trượt), xấu nhất `total_eff` lời gọi `key_of`, **không** gọi `row`; bộ đếm `virtual_key_scans` (+1 mỗi lần quét) và `key_of_calls`. Không thấy thì mục chọn đầu = `first_selected` (Q3), rồi hàng 0 |
| Khi nào quét | — | chỉ ở khung **dựng lại** (dữ liệu có thể đổi) mà (1) trượt. Nhánh chỉ layout lại không gọi `view` nên closure và dữ liệu không đổi: không bao giờ quét khi cuộn. Chi phí ước (**chưa đo**): `key_of` trả `Key` (một `String` cấp phát mỗi lời gọi, `id.rs:11`), cỡ 50 ns/lời gọi, nên quét hết 10.000 hàng ≈ 0,5 ms, 100.000 hàng ≈ 5 ms, 416.666 hàng ≈ 20 ms. Ngưỡng ghi trong doc người dùng: `total` > 50.000 hay dữ liệu đổi thường xuyên thì cấp `index_of`. Bench đo ca này (mục 5.5) |
| Hàng hoạt động ngoài khung | hàng vẫn là node | không cần node: điều hướng theo chỉ số, Enter/Space gọi `row(active)` (mục 3.2) |
| Reveal | `ScrollIntent::KeyboardFocus(list)` (`dispatch.rs:2182-2183`), hộp `active_row` | như cũ, hộp từ bảng chiều cao (mục 2.3) |
| Thanh cuộn, con lăn, kéo, phím của `ScrollView`, phân xử U7 | theo `content_size` | danh sách cao `total·h` nên `max_offset`, con trượt, phân xử (`widget_state/scroll.rs:63-90`) không đổi |
| Focus, Tab một điểm dừng, modal, bẫy Tab | `focus_owner`, chỉ mục input | không đổi (hàng là node) |
| Nhấn chọn, nhấp đúp | `press` đặt hàng hoạt động (`dispatch.rs:1745-1751`), chuỗi nhấp U-LIST | không đổi; thêm ghi `active_hint` = `start + vị trí con` |
| Thu nhóm | `ListSection` thu bỏ mục khỏi cây (`widgets/list.rs:201-233`) | app đổi `total`/`row`; hàng tiêu đề là `VirtualRow::Header` (Q2), cùng phím/chuột với tiêu đề của `ListView` |
| Vô hiệu | lan xuống hàng có lúc gọi (`components.rs:651-661`) | `expand` chép `disabled` cho mọi hàng sinh ra |
| PageUp/PageDown | bị nuốt (`widgets/list.rs:44-45`) | giữ nguyên (Q10) |
| Trợ năng | crate chưa có (`components/kinds/tabs.rs:17-18`) | không làm; yêu cầu ghi lại cho WP trợ năng: công bố `total` và chỉ số hàng hoạt động, không cần node hàng ngoài khung |

**Lệch có chủ ý (đưa vào mô hình như ngoại lệ có tên):** D1 khoá trùng chỉ phát hiện trong `M` (ListView: cả danh sách;
hợp đồng lỗi E1–E3 ở mục 5.1);
D2 hàng rời `M` rồi quay lại là **đời mới** (chuỗi nhấp đúp đang `Completed` trên hàng đó bị `Lost`; ListView giữ); D3 hàng ra
khỏi `M` khi đang nhấn: cú nhấp bị huỷ qua `retire` thay vì qua clip (kết quả quan sát giống nhau).

## 5. Kế hoạch kiểm

### 5.1 Bảng trạng thái một khung và bất biến

| Pha | Vào | Việc | Bất biến sau pha |
|---|---|---|---|
| P1 dự đoán | layout đã chốt, độ lệch lưu | `V_pred = visible(…)` (mục 2.2); dựng lại: `M := T(V_pred)`; cuộn: giữ `M` nếu `V_pred ⊆ M` và `total_eff`, `h_eff`, `o_eff` không đổi | `M = T(·)` |
| P2 kiểm | cây mở rộng | khoá `M` không trùng, `key_of` khớp `row` trên `M`, `resolve`, `check_layout_input` | lỗi: E1 (dựng lại) / E2 (chỉ layout lại) |
| P3 áp | `old` = cây áp trước | `apply` | `self.tree` (sau khung) là cây **đã mở rộng** đã áp cuối |
| P4 layout 1 + cuộn | | `build_frame` tới hết `apply_request` | |
| P5 sửa | layout 1, độ lệch sau `apply_request` | `V_fin = visible(layout 1, …)`; `V_fin ⊄ M` → `M := T(V_fin)`, kiểm, `apply` lần hai; layout 2 khi độ lệch đổi hoặc `M` đổi | thành công: `V(layout cuối) ⊆ V_fin ⊆ M`; số `apply` ≤ 2, số layout ≤ 2; lỗi kiểm: E3 |
| P6 chốt | | chỉ mục, `settle_*`, vẽ | I1–I7 |

`T(V) = [V.start.saturating_sub(o_eff), V.end.saturating_add(o_eff).min(total_eff))`, `T(∅) = ∅` (mục 3.2). `V` = hàng giao
(`clip` của node danh sách ∩ cửa sổ) của layout cuối.

**Hợp đồng lỗi (Codex r1 #2; PM chốt, Q7 đã quyết ở mục 8).** Ba nhánh lỗi, không nhánh nào khác. "Giữ" = giá trị của khung
tốt trước, không đụng tới:

| | E1: P2 lỗi ở nhánh dựng lại | E2: P2 lỗi ở nhánh chỉ layout lại (vật chất hoá khi cuộn) | E3: P5 lỗi (cả hai nhánh), sau `apply` lần một |
|---|---|---|---|
| Ví dụ | `view` mới có khoá trùng trong `M`, `key_of` lệch, viewport sai | con lăn đưa vùng có khoá trùng vào `M` | `End`/kéo/`scroll_into_view` cần dải có khoá trùng mà `M` của P1 không chứa |
| Cây (`self.tree`), runtime (đời node, `WidgetState`, `VirtualState`) | giữ (không `apply` nào chạy, U-R1) | giữ | **cây đã mở rộng `M` của lần áp một** (hợp lệ, đã áp); runtime như sau `apply` một; `VirtualState` ghi `M` lần một |
| Layout, chỉ mục input | giữ | giữ | layout 1 và chỉ mục của nó (kèm `settle_active`/`settle_tabs`/`settle_overlays`/`settle_focus`/`settle_capture` đã chạy trên đó) |
| Độ lệch cuộn trong runtime | giữ giá trị sự kiện đã ghi (có thể khác layout) | giữ giá trị con lăn đã ghi (khác layout) | **khôi phục**: mọi `ScrollView` mà `apply_request` vừa ghi được đặt lại về `ScrollInfo::offset` của layout 1; yêu cầu cuộn đã lấy **bị bỏ** (không đặt lại) |
| `layout_stale` | bật (`app.rs:1326`) | bật (`app.rs:1332`) | **tắt** (layout 1 khớp cây đã áp và độ lệch đã khôi phục); `laid_out` = môi trường của khung này |
| `needs_relayout` | giữ | giữ (`?` trả trước `build_frame`, như `app.rs:1757-1759`) | xoá (`clear_relayout` cuối `build_frame`, sau khi khôi phục) |
| `last_error` | `Some(e)` | `Some(e)` | `Some(e)` (`UiError::Reconcile(..)` hay `KeyMismatch`), dù khung được chốt |
| `rebuilt`/`gone` (giao `Resized`, `frame_committed`) | không | không (như hôm nay) | như khung dựng thành công, theo báo cáo của `apply` một |
| I1 | không áp dụng | không áp dụng | **không** bảo đảm: hàng thấy được ngoài `M` lần một để trống, lỗi nằm ở `last_error` |

Khung kế tiếp sau E3 chạy theo đường thường: P1 dự đoán từ layout 1; nếu dải cần vẫn chứa khoá trùng thì lỗi E1/E2 (lúc đó mới
bật `layout_stale`), không thì thành công và xoá `last_error`. Hệ quả quan sát: danh sách **không cuộn vào** vùng có khoá
trùng; mục hoạt động (đã dời ở sự kiện) có thể nằm ngoài vùng nhìn tới khi dữ liệu được sửa.

- I1 `V ⊆ M` sau mỗi khung dựng thành công (`last_error = None`). I2 `|M| ≤ ⌈H/h_eff⌉ + 1 + 2·o_eff` (cộng 2 hàng biên do `ε`)
  với H = chiều cao vùng thấy được lúc vật chất hoá (≤ chiều cao cửa sổ), nên `|M| ≤ ⌈H/f⌉ + 131` với sàn `f` (mục 10.1, #4): `⌈H/24⌉ + 131`
  ở mọi theme có sẵn, `⌈H⌉ + 131` ở sàn thấp nhất 1 dp. I3 rect hàng `i` trong
  layout = hộp từ bảng (cùng snap). I4 `active_item` luôn trỏ một chỉ số `< total_eff` hoặc `None` khi `total_eff = 0`. I5
  `row` chỉ được gọi với `i ∈ M` lúc vật chất hoá (P1/P5) và với hàng hoạt động (hay tiêu đề nhóm của nó) lúc xử lý
  Enter/Space/←/→; **không bao giờ** khi tìm khoá (mục 4); bộ đếm `row_calls` theo chỉ số. I6 cuộn không gọi `view`. I7
  `VirtualState` chết cùng đời node.
- Bộ đếm mới trong `UiFrameStats` (`Experimental:`, chưa có ở `app.rs:296-324`): `layout_passes`, `applies`, `row_calls`,
  `key_of_calls`, `virtual_key_scans`. Test và bench đọc chúng qua `Harness::frame_stats`.

### 5.2 Mô hình tham chiếu ngẫu nhiên so với `ListView`

Hai app cùng dữ liệu, cùng khoá node danh sách, trong cùng `ScrollView`: một dùng `Element::list(ListView::flat(...))`, một
`Element::virtual_list`. Kịch bản: hạt cố định, PRNG xorshift tự viết (như U-LIST), ≥ 150 hạt × 50 thao tác: ↑/↓/Home/End/
Enter/Space/←/→ (cả lặp), nhấp/nhấp đúp/nhấn-nhả lệch hàng, con lăn, kéo con trượt, Tab/Shift+Tab, chèn/xoá/đổi chỗ dữ liệu
(trên/trong/dưới khung), đổi `total` về 0, đổi cỡ cửa sổ, mở/đóng modal. Sau **mỗi** thao tác so:
1. dãy thông điệp phát ra; 2. `active_item`; 3. widget đang focus; 4. `ScrollInfo::offset`, `max_offset`, con trượt của
`ScrollView`; 5. rect của mọi hàng giao clip (id giống nhau vì cùng khoá); 6. **danh sách vẽ** cả khung (ListView chỉ vẽ hàng
giao clip, `changes/U-LIST.md:79`, nên hai danh sách phải bằng nhau); 7. đúng một vòng focus khi có focus; 8. `click_count`;
9. (chỉ ảo hoá) I1, I2, I5, `applies` ≤ 2 và `layout_passes` ≤ 2 mỗi khung, và `V(layout cuối) ⊆ V_fin` khi P5 chạy. Đếm phủ theo ô (phím × nhánh, như `model::EXPECTED` của U-LIST) và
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

Ca thêm theo Codex r1 (mỗi ca nêu điều assert):
- #1 số lượt layout: `end_from_the_top_covers_the_last_rows_with_one_correction` (10.000 hàng, focus ở hàng 0, End: khung đó
  `applies == 2`, `layout_passes == 2`, mọi hàng giao clip của layout cuối có node và rect = hộp bảng, offset = `max_offset`);
  `dragging_the_thumb_far_beyond_m_needs_no_correction` (kéo con trượt từ đầu tới hàng 9.000: `applies == 1`,
  `layout_passes == 1` vì P1 chính xác ở nhánh cuộn, vùng nhìn cuối phủ đủ); `scroll_into_view_far_away_in_a_relayout_frame`
  (`scroll_into_view` của app tới hàng 9.000 ở khung chỉ layout lại: `applies == 2`, `layout_passes == 2`, phủ đủ);
  `the_list_size_ignores_its_children` (cùng `total`, `M` khác nhau → rect của mọi node ngoài con danh sách bằng nhau).
- #2 hợp đồng lỗi: `a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply` (E3: khoá hàng 9.997 = khoá hàng
  9.998, ngoài `M` của P1, trong `T(V_fin)` của End. Khung lỗi: `last_error` là `Reconcile` khoá trùng, `layout_stale` tắt,
  con của danh sách = khoá của `M` lần một, offset runtime = `ScrollInfo::offset` = giá trị trước End, chỉ mục input chứa đúng
  hàng của `M` lần một, `active_item` = khoá hàng 9.999. Thao tác kế: (a) ↑ → lại E3 cùng trạng thái; (b) con lăn 1 nấc
  xuống → thành công, `last_error = None`; (c) app sửa khoá rồi End → thành công, offset = `max_offset`, hàng 9.999 thấy
  được); `duplicate_keys_in_the_window_keep_the_last_good_frame` (E1: thêm assert `layout_stale` bật, cây/chỉ mục giữ);
  `a_duplicate_key_found_while_scrolling_marks_the_layout_stale` (E2: thêm assert offset runtime giữ giá trị con lăn,
  `needs_relayout` còn, khung kế không con lăn vẫn lỗi E2); `a_key_of_that_disagrees_with_row_is_a_named_error`.
- #3 `key_of` bắt buộc: `deleting_or_moving_the_active_row_scans_key_of_but_never_calls_row` (10.000 hàng, không
  `index_of`, hàng hoạt động 5.000 ngoài `M`; (a) đổi chỗ nó tới 9.500: `active_item` giữ khoá, `virtual_key_scans == 1`,
  `key_of_calls ≤ 2·4.500 + |M| + 2` (quét hai phía), `row_calls` chỉ chứa chỉ số trong `M`; (b) xoá nó: `active_item` = khoá của
  `first_selected`, không có thì hàng 0, `row_calls` như (a); (c) con lăn sau đó: `virtual_key_scans == 0`).
- #4 miền đầu vào: `row_heights_below_min_target_or_not_finite_are_clamped_to_min_target` (`Fixed(0.0)`, `Fixed(-5.0)`,
  `Fixed(NaN)`, `Fixed(∞)`, `Fixed(10.0)` → hàng cao 24, cùng hộp bảng); `a_row_height_above_max_dimension_is_clamped`;
  `a_huge_overscan_is_capped_at_64` (`overscan(usize::MAX)` → `|M| ≤ ⌈H/h⌉ + 131`, không tràn);
  `total_zero_has_no_rows_no_active_item_and_keys_do_nothing` (cả chuyển từ 10.000 về 0 rồi lại 10);
  `a_total_beyond_max_dimension_is_clamped_and_end_reaches_the_last_reachable_row` (`total = usize::MAX`, `Fixed(28)` →
  End tới hàng 357.141, `row`/`key_of` không bao giờ nhận chỉ số ≥ 357.142);
  `out_of_range_index_of_and_first_selected_are_ignored`; trong crate (`components/kinds/virtual_list.rs`):
  `range_math_saturates_at_zero_and_at_total` (`T` với `V.start = 0`, `V.end = total_eff`, `o_eff = 64`; `row_at` với
  y NaN, âm, ±∞, `≥ total_eff·h`).
`tests/virtual_list_model.rs`: `random_reference_model_agrees_with_list_view`, `the_random_scenarios_are_deterministic_and_cover_every_cell`.
Trong crate: `invalidation.rs` `classify_ignores_row_closures_and_marks_total_change_layout`; `invalidation_model` (của U-R2)
`materialization_bits_new_rows_fresh_list_structure_old_rows_retired`, `a_frame_with_two_applies_ors_bits_and_counts_both`,
`the_invalidation_oracle_holds_on_virtual_list_scenarios` (oracle `check`/`paint_traced` của U-R2 trên kịch bản cuộn/↓/kéo);
`runtime.rs` `virtual_state_dies_with_the_list_life`; `tests/bench_virtual_list.rs` `samples_time_exactly_the_frames_they_claim`.

### 5.4 Mutation (≥ 12; mỗi cái phải đỏ ít nhất một test có tên)

| # | Đột biến | Bị bắt bởi |
|---|---|---|
| V1 | `M = V` (bỏ overscan) | `a_down_press_needs_no_correction_pass` |
| V2 | dự đoán bỏ phần độ lệch đổi từ khung trước | `wheel_scroll_…`, mô hình (danh sách vẽ thiếu hàng) |
| V3 | bỏ pha sửa P5 | `end_from_the_top_…`, `resizing_taller_…` (kéo con trượt không bắt: P1 đã chính xác ở nhánh cuộn) |
| V4 | con xếp từ 0 (bỏ `start`) | `rows_sit_at_…`, I3 |
| V5 | chiều cao danh sách = `\|M\|·h` | `the_list_is_as_tall_…`, `keyboard_reaches_row_9000_…` |
| V6 | hộp hàng hoạt động ngoài `M` = cả danh sách | `an_offscreen_active_row_…`, `keyboard_reaches_…` |
| V7 | tin `active_hint` không so `key_of` | `inserting_rows_above_…` |
| V8 | fallback bỏ `first_selected` | `deleting_the_active_row_…`, mô hình |
| V9 | `expand` không chép `disabled` | `a_disabled_virtual_list_…` |
| V10 | `relayout` không vật chất hoá lại | `wheel_scroll_…`, mô hình |
| V11 | vật chất hoá khi cuộn gọi `apply(.., None)` | `materialization_bits_…` (`nodes_classified`) |
| V12 | `VirtualState` không xoá khi đời kết thúc | `virtual_state_dies_…` |
| V13 | `relayout` lỗi không bật `layout_stale` (= M30 của U-R2, `U-R2.md:315`, nay hết tương đương) | `a_duplicate_key_found_while_scrolling_…` |
| V14 | ↓ không kẹp ở `total − 1` | `home_and_end_…`, mô hình |
| V15 | `expand` gọi `row` cho mọi `i < total` | `row_is_called_only_…` |
| V16 | `classify` bỏ `total` | `classify_ignores_row_closures_…` |
| V17 | `view` được gọi ở nhánh cuộn (đánh dấu `dirty` khi dải đổi) | `wheel_scroll_…` (`view_count`) |
| V18 | P5 tính `V_fin` từ độ lệch **trước** `apply_request` | `end_from_the_top_…`, `scroll_into_view_far_away_…` |
| V19 | layout lại chỉ khi độ lệch đổi (bỏ vế "`M` đổi") | `resizing_taller_…`, mô hình (I1) |
| V20 | E3 không khôi phục độ lệch (hay bật `layout_stale`) | `a_duplicate_key_only_in_the_correction_range_…` |
| V21 | tìm khoá gọi `row(i).key` thay `key_of(i)` | `deleting_or_moving_the_active_row_…` (`row_calls`) |
| V22 | bỏ kẹp `h_eff ≥ min_target` | `row_heights_below_min_target_…` |
| V23 | `T` dùng `-`/`+` thường thay `saturating_*` | `range_math_saturates_…` (panic tràn ở debug), `a_huge_overscan_…` |

### 5.5 Bench `bench_virtual_list` (`tests/bench_virtual_list.rs`, `#[ignore]`, chỉ API công khai)

- Cây: như `bench_list_rows` (cột [`ScrollView` 280 dp chứa danh sách, nút], đo chữ giả của `FakeHost`) để so được với 106 ms;
  thêm biến thể `ScrollView` 800 dp. `total` ∈ {300, 10.000, 100.000}, overscan 4, `Fixed(28)`. Cùng tệp đo `ListView` ở 300
  hàng làm mốc.
- **Đúng một khung mỗi lần đo** (bài học `changes/U-LIST-MEASURE.md:526-527`, `:584-588`): thao tác đưa vào bằng
  `Harness::send_before_redraw` (`testing/harness.rs:98-104`, không phát khung), rồi đo đúng một `render`; mỗi lần đo assert
  `redraw_count` tăng đúng 1 từ trước thao tác, `view_count` tăng 1 ở khung phím và 0 ở khung con lăn/kéo.
- **Mẫu "một lần nhấn ↓ (nhấn + nhả)"** (Codex r1 #5, Q11): **một mẫu = một cặp**, ghép theo vòng lặp, không ghép sau:
  trong cùng lần lặp `k`, `t_k = đo(send_before_redraw(nhấn ↓); render()) + đo(send(nhả ↓))`; `Harness::send` tự phát khung
  khi và chỉ khi sự kiện nhả xin khung (`testing/harness.rs:92-96`), nên vế hai gồm đúng khung của sự kiện nhả nếu có (nhả có
  xin khung không: **chưa kiểm**; mỗi mẫu ghi `redraw_count` tăng ở vế hai (0 hay 1) và test thường
  `samples_time_exactly_the_frames_they_claim` chốt con số đó). p50/p95/p99
  tính trên dãy 400 giá trị `t_k` đã sắp xếp; **không** cộng p50 của nhấn với p50 của nhả. Cùng cách ghép áp cho `ListView`
  mốc 300 hàng (để so được với `bench_list_rows`, nơi `Harness::key` gửi nhấn rồi nhả và cả hai khung nằm trong một lần
  đo, `tests/list.rs:2681-2685`, `testing/harness.rs:177-187`).
- **Trạng thái đầu của mỗi mẫu** (đặt **ngoài** khoảng đo; mẫu không thoả điều kiện trước thì assert thất bại, không bỏ qua):

  | Mẫu | Trạng thái đầu (đặt lại không đo) | Assert quanh mẫu (đọc `ScrollInfo::offset` qua `Harness::layout`) |
  |---|---|---|
  | ↓ | lần đầu: focus danh sách, mục hoạt động = hàng cuối thấy được (hàng 9 ở 280 dp); các mẫu sau nối tiếp (mỗi ↓ dời một hàng ở mép dưới) | `offset_sau − offset_trước == h_eff` (±1 px vật lý); 400 mẫu từ hàng 9 dừng ở hàng 409 < `total` |
  | End | Home (+ mọi khung của nó) trước mỗi mẫu | `offset_trước == 0`, `offset_sau == max_offset`, `offset_trước != offset_sau` |
  | con lăn 1 nấc | lần đầu offset 0; trước mẫu nào mà `offset + nấc > max_offset` thì đặt lại về 0 (Home) | `offset_sau − offset_trước ==` một nấc (±1 px vật lý) |
  | kéo con trượt tới hàng 9.000 | trước mỗi mẫu kéo con trượt về đỉnh (offset 0), không đo | `offset_trước == 0`, `offset_sau ==` offset đưa hàng 9.000 vào đỉnh vùng nhìn (±1 px vật lý), `applies == 1` |
  | khung đầu | harness mới mỗi mẫu | `redraw_count == 1` |
  | xoá hàng hoạt động, không `index_of` (ca quét, mục 4) | trước mỗi mẫu dựng lại dữ liệu đầy đủ, hàng hoạt động = 5.000 | `virtual_key_scans == 1`, `row_calls` chỉ trong `M` |

  Ở 300 hàng (↓ nối tiếp hết sau 290 mẫu): trước mẫu nào mà mục hoạt động là hàng cuối thì đặt lại ngoài khoảng đo bằng
  Home rồi 9 lần ↓ (mục hoạt động về hàng 9, offset 0), nên mẫu kế vẫn đổi offset đúng `h_eff`.
- In thêm `frame_stats()`: `view_calls`, `nodes_reconciled`, `node_allocs`, `nodes_classified`, số `apply`/khung, số
  hàng sống (I2).
- Chạy: home1 qua `pm/tools/remote-check.sh`, `--release`, mỗi cây build trong thư mục và `target` riêng (`touch` sau
  `git archive`), `taskset -c 5`, 30 khung khởi động, 400 mẫu mỗi tình huống, ≥ 8 vòng, ghi load average mỗi vòng; báo trung vị
  qua các vòng của p50/p95/p99 và min p50 (cách của `changes/U-LIST-MEASURE.md:946-951`). So với ngân sách mục 1 bằng số
  tuyệt đối; nhiễu máy dùng chung không được dùng để "đạt có điều kiện" mà không ghi rõ (bài học `:962-968`).

## 6. Pha, thứ tự commit, tệp

**V1 (`Fixed`)**, mỗi commit một ý, gate đầy đủ ở commit cuối, `clippy` + test liên quan ở commit trung gian:
0. (Q9, commit riêng **đầu tiên**, sau khi U-R2 vào `main`) sửa doc/bình luận U-R2 mà WP này sẽ làm sai (ghi rõ "từ U-VIRTUAL-LIST"): bình luận
   `runtime.rs:562-563` ("layout lại không qua `apply`"), doc `relayout` (`app.rs:1744-1750`), `U-R2.md:154`/`:315` (M30 hết tương đương). Chỉ
   văn bản, không đổi hành vi; số dòng đọc lại trên `main` lúc đó.
1. `widgets/list.rs`, `paint.rs`, `widgets/scroll.rs`, `dispatch.rs`: trait nguồn hàng cho `respond`/`resolve_active`; hộp hàng
   hoạt động trả `Rect`. Không đổi hành vi (test U-LIST xanh nguyên).
2. `components/kinds/virtual_list.rs` (kiểu mô tả và phép hình học hàng), `widgets/virtual_list.rs` (re-export, hàm dựng), `widgets/mod.rs`, `components.rs` (biến thể, `tag`, `is_focusable`), `invalidation.rs`
   (`classify`, `samples()`), `layouts.rs` (`kind_layout`, xếp theo chỉ số), `paint.rs`: widget và layout, chưa nối UiApp.
3. `widget_state/virtual_list.rs` (`VirtualState`), `runtime.rs` (bảng phụ theo đời node), `app.rs` (`expand` ở `rebuild`/`rebuild_by_clone`, vật chất hoá ở `relayout`, pha sửa),
   `dispatch.rs` (`Behavior::List` mang nguồn hàng; điều hướng theo chỉ số; `press` ghi gợi ý).
4. `tests/virtual_list.rs`, golden; 5. `tests/virtual_list_model.rs`; 6. `tests/bench_virtual_list.rs`;
7. (đã chuyển lên commit 0, Q9);
8. `python tools/generate_codemap.py` rồi `--check`, commit `docs/CODEMAP.*` (CLAUDE.md); 9. `changes/U-VIRTUAL-LIST.md`.

**V2 (`Estimated`)**: bảng + Fenwick + neo trong `widgets/virtual_list.rs`, `layouts.rs` đọc bảng qua `&UiRuntime`. Vẫn trong phạm vi
WP; chỉ mở khi có nguồn chiều cao hàng thay đổi; **chờ chủ dự án xác nhận hoãn V2** (Q6, mục 8). V1 làm trước.

| Tệp | V1 | V2 | Đụng U-R2 (#38) | Đụng U-R3 | Đụng TextArea |
|---|---|---|---|---|---|
| `app.rs` | C | n | **C** (`redraw`, `rebuild`, `relayout`) | C (cờ bẩn) | — |
| `runtime.rs` | C | n | **C** (`apply`) | C | — |
| `layouts.rs` | C | C | — | C (cache layout) | n (`kind_layout` có nhánh `TextArea`) |
| `invalidation.rs` | n | n | C | C | n |
| `dispatch.rs` | C | — | — | — | n (match `Behavior`) |
| `components.rs`, `paint.rs`, `widgets/{list,scroll,mod}.rs` | C/n | — | `paint.rs` C | — | n |
| `components/kinds/virtual_list.rs`, `widget_state/virtual_list.rs`, `widgets/virtual_list.rs`, `tests/virtual_list*.rs`, `tests/bench_virtual_list.rs`, golden | C | C | — | — | — |

- **U-R2**: cùng hàm `redraw`/`rebuild`/`relayout`/`apply`; mã chỉ bắt đầu sau khi #38 vào `main`, rồi rebase.
- **U-R3** (chưa mở; điều kiện: đo lại ngân sách U-R2, issue #36, `U-R2.md:516`, `:1153`): phải biết (a) nhánh cuộn có thể `apply`;
  (b) V2 có đầu vào layout ngoài `Element`/`WidgetState` (bảng chiều cao) cần nguồn bit `LAYOUT` cho node danh sách. Khuyến
  nghị V1 trước U-R3; U-R3 thêm kịch bản danh sách ảo vào fuzz của nó.
- **TextArea**: không phụ thuộc (quyết định ở `changes/U-MULTILINE-EDITOR.md:91-101`: ảo hoá theo dòng trong một node); chỉ xung
  đột nhánh `match`.

## 7. Rủi ro, câu hỏi mở, điều kiện bắt đầu

**Rủi ro.** R1 nhánh cuộn có `apply` (đổi bất biến U-R2, có test V11/V13). R2 sao chép cây O(app) mỗi lần dải đổi khi cuộn
(app lớn thì đáng kể; chưa đo; phương án sau: `apply` riêng cây con). R3 độ chính xác `f32` ở toạ độ lớn (ulp ≈ 1/32 dp ở
280.000 dp, ≈ 1 dp gần `1e7`), tính f64 rồi snap. R4 `row` không thuần (đọc trạng thái chia sẻ) cho hàng sai khi cuộn không
`view`: lỗi app, chỉ ghi doc. R5 mô hình so với `ListView` cần ngoại lệ D1–D3. R6 khoá trùng phát hiện ở P5 (sau `apply`
lần một) không thể huỷ lần một: đã chốt hợp đồng E3 (mục 5.1, Q7). R7 quét `key_of` O(`total_eff`) ở khung dữ liệu đổi khi
không có `index_of` (mục 4; đo ở bench).


**Câu hỏi đã gửi PM / chủ dự án** (giữ nguyên văn để đối chiếu; **trả lời ở mục 8**):
- **Q1** Duyệt (A) thay cho "dựa trên `Element::lazy` U-R4" của §4.19 (lý do ở 2.1: `lazy` không thấy khung nhìn)?
- **Q2** `row` trả `ListItem` (§4.19) không biểu diễn tiêu đề nhóm, nhưng §4.19 đòi "thu nhóm như `ListView`". Thêm
  `VirtualRow::{Header, Item}` (khuyến nghị) hay V1 chỉ danh sách phẳng?
- **Q3** Fallback "mục chọn đầu" cần biết mục chọn mà không gọi `row` O(total): app cấp `first_selected(Option<usize>)`
  (khuyến nghị; debug assert khớp các hàng trong `M`) hay chấp nhận quét?
- **Q4** `index_of` tuỳ chọn + quét `key_of` O(total) khi gợi ý trượt: chấp nhận chi phí đó ở khung dữ liệu đổi?
- **Q5** `Fixed(h)` khác `list_row_height` (28, `themes.rs:684`): hàng ảo cao đúng `h` (bỏ sàn), bắt buộc `h ≥ min_target` (24,
  `:678`)? Hay chỉ cho chiều cao theo theme? Giữ sàn thì layout lệch bảng (vỡ I3).
- **Q6** Hàng `ListItem` luôn cao cố định (`changes/U-LIST.md:132`), nên V2 `Estimated` chưa có nguồn chiều cao thay đổi. Hoãn V2
  tới khi có kiểu hàng nhiều dòng và một nơi dùng thật?
- **Q7** Khoá trùng chỉ thấy ở P5: giữ khung của lần áp một (hợp lệ, đã layout), ghi `last_error = Reconcile`, **không** bật
  `layout_stale` (layout khớp cây đã áp), khung kế lỗi theo đường thường. Chấp nhận, hay coi cả khung là lỗi?
- **Q8** Chấp nhận lệch D2 (chuỗi nhấp đúp mất khi hàng rời rồi quay lại khung)?
- **Q9** Đổi tài liệu/bình luận của U-R2 (nhánh cuộn có thể `apply`; M30 hết tương đương) trong WP này hay WP riêng?
- **Q10** PageUp/PageDown: giữ như `ListView` (nuốt)?
- **Q11** Định nghĩa ngân sách "nhấn + nhả" = tổng hai mẫu một khung (5.5)?

**Điều kiện bắt đầu mã:** xem mục 8 (thay bản cũ "PM trả lời Q1, Q2, Q3, Q5").

**Chưa kiểm** (không đọc mã/không chạy): sự kiện nhả phím có xin khung không; thân `dispatch::press` ngoài `dispatch.rs:1738-1753`;
`settle_capture` khi chủ capture bị gỡ (dựa vào `changes/U-LIST.md:100`); `PaintInput`/`paint.rs` ngoài `:14`, `:328`, `:374`,
`:442-443`; trạng thái PR #38 trên GitHub (chỉ đọc nhánh); nội dung kế hoạch U-R3/U-R4 ngoài các dòng ADR đã dẫn; mọi con số
chi phí đề xuất ở 3.2, mục 4 (quét `key_of`) và R2 (chưa đo); `visible` với `ScrollView` lồng nhau (đã đọc phép dời ở
`layouts.rs:1210-1233`, chưa có test; `two_virtual_lists_in_one_scroll_view_…` và I1 của mô hình bắt nếu sai).

## 8. Quyết định của PM (2026-12-15)

Trả lời Q1–Q11 (mục 7) và các điểm Codex `vlist-design-r1`. Nội dung do PM giao; tài liệu đã sửa theo đó.

| # | Quyết định | Nơi áp trong tài liệu |
|---|---|---|
| Q1 | **DUYỆT (A)** thay cho `Element::lazy`: `lazy` trong ADR chỉ là memo `fn(&D)`; (A) là API `Experimental:` mới trong phạm vi WP đã duyệt | mục 2.1, 2.2 |
| Q2 | **THÊM `VirtualRow::{Header, Item}`**: V1 có tiêu đề nhóm như `ListView` | mục 3.1, 4 |
| Q3 | App cấp `first_selected(Option<usize>)`; debug assert khớp `selected` của các hàng trong `M` | mục 3.1, 4 |
| Q4 | Chấp nhận quét `key_of` O(`total`) **khi dữ liệu đổi** (khung dựng lại mà gợi ý trượt), **không** khi cuộn | mục 4, 3.2, R7 |
| Q5 | `Fixed(h)` cao đúng `h`, bắt buộc `h ≥ min_target` (24, `themes.rs:678`). Chọn: **kẹp** `h` nhỏ hơn (và NaN/∞/≤ 0) lên `min_target`, không lỗi có tên (lý do ở mục 3.2) | mục 3.2 (miền đầu vào), 2.3 |
| Q6 | V2 `Estimated` **giữ trong phạm vi** nhưng chỉ mở khi có nguồn chiều cao hàng thay đổi; **chờ chủ dự án xác nhận hoãn V2** (PM không tự thu hẹp phạm vi đã được duyệt). V1 làm trước | mục 6 |
| Q7 | Chốt hợp đồng E3: khoá trùng ở P5 → giữ cây/chỉ mục input của lần áp **đầu** (hợp lệ, đã layout) và độ lệch của layout đó, `last_error = Reconcile`, **không** bật `layout_stale`; khung kế lỗi theo đường thường. E1/E2 như U-R2. Là điều kiện đã quyết trước khi viết mã | mục 5.1 |
| Q8 | Chấp nhận D2 (chuỗi nhấp đúp mất khi hàng rời khung rồi quay lại); ghi giới hạn đã biết trong doc người dùng khi làm mã | mục 4 |
| Q9 | Sửa doc/bình luận U-R2 (nhánh cuộn có thể `apply`, M30 hết tương đương) **trong cùng WP**, commit riêng **đầu tiên** sau khi U-R2 vào `main` | mục 6 (commit 0) |
| Q10 | PageUp/PageDown bị nuốt như `ListView` | mục 4 |
| Q11 | "Nhấn + nhả" = tổng hai mẫu một khung của cùng một cặp, p50 trên dãy tổng (Codex r1 #5) | mục 1, 5.5 |

**Điều kiện bắt đầu mã (cập nhật):**
1. U-R2 (PR macon-ui #38) vào `main` (chủ dự án chưa quyết nợ đo `rebuild_same` của #38).
2. Codex đã duyệt tài liệu này (r1, bản đã sửa theo r1) và PM đã trả lời Q1–Q11 (bảng trên; Q7 đã quyết).
Q6 (hoãn V2) không chặn V1.

## 9. Cập nhật sau U-ARCH-HARDEN (2026-12-17)

Bản thiết kế viết trên `123c55d` và nhánh U-R2 `572eab4`. Từ đó `main` nhận U-R2 (#38, cả opt2) và U-ARCH-HARDEN (ba PR: 23 module,
14 tầng, `changes/U-ARCH-HARDEN.md`). Mục này liệt kê mọi chỗ lệch. **Không quyết định nào của mục 8 đổi**, và cấu trúc mới không làm quyết
định nào thành không làm được. Số dòng được ánh xạ theo nội dung dòng (script ngoài repo: lấy dòng ở commit cũ, tìm đúng dòng đó trong cây
hiện tại), rồi đọc lại từng chỗ dùng để cài.

### 9.1 Thứ đổi tệp

| Thiết kế gốc dẫn | Nay ở | Hệ quả cho WP |
|---|---|---|
| `WidgetState` trong `runtime.rs` | `widget_state.rs:17-48` (re-export `runtime::WidgetState`) | không thêm trường (như mục 2.3); `VirtualState` đặt ở `widget_state/virtual_list.rs`, `UiRuntime` giữ bảng phụ |
| Bộ phân xử cuộn trong `widgets/scroll.rs` | `widget_state/scroll.rs:63-90` | không đổi luật; `widgets/scroll.rs` còn `sync_offsets` (`:92`), `apply_request` (`:126`) |
| `intersect`, `sane`, `MAX_DIMENSION` trong `layouts.rs` | `layout_types.rs:167`, `:151`, `:147` | `visible` và các phép kẹp dùng bản ở `layout_types` |
| `ListItem`, `ListHeader`, `ListEntry` trong `widgets/list.rs` | `components/kinds/list.rs` | `VirtualRow` dùng các kiểu này, nên cũng ở `components/kinds` |
| Doc trợ năng của `widgets/tabs.rs` | `components/kinds/tabs.rs:17-18` | không |
| `impl TextMeasure for Context` trong `app.rs` | `host.rs:133` | không |
| `[R2] app.rs`, `[R2] runtime.rs`, `[R2] invalidation.rs` | cùng tệp trên `main` | nhãn `[R2]` được bỏ |

### 9.2 Ràng buộc tầng (`MODULE_LAYERS`, `tools/check_boundaries.py:129-144`)

Bản gốc đặt cả widget trong `widgets/virtual_list.rs`. Nay `components` (tầng 4), `widget_state` (5), `invalidation` (6), `runtime` (7) và `layouts`
(8) đều **dưới** `widgets` (10) nên không được nhắc tới nó, mà cả năm đều cần một phần của danh sách ảo. Ánh xạ:

| Phần | Nơi đặt | Ai đọc |
|---|---|---|
| Kiểu mô tả (`VirtualList`, `VirtualRow`, `RowHeight`) và hình học hàng (`h_eff`, `total_eff`, `top(i)`, `row_at(y)`, `T(V)`: hàm thuần) | `components/kinds/virtual_list.rs` | `components` (biến thể), `invalidation`, `layouts`, `widgets`, `dispatch`, `paint`, `app` |
| `VirtualState` (dải đã vật chất hoá, gợi ý chỉ số) | `widget_state/virtual_list.rs` | `runtime` (bảng phụ theo đời node) |
| `Element::virtual_list`, `visible`, `expand`, tìm khoá, hộp hàng hoạt động | `widgets/virtual_list.rs`, kèm `pub use` các kiểu mô tả | `dispatch`, `paint`, `app` |

Không thêm module cấp cao, không sửa `MODULE_LAYERS`. Đường dẫn công khai vẫn là `macon_ui::widgets::virtual_list::*` như mục 3.1.

### 9.3 Điểm mã nay khác giả định của bản gốc

1. `classify` có lối tắt `unchanged_common` (`invalidation.rs:887-913`, opt2). `VirtualList` **không** vào lối tắt: nó rơi vào nhánh `_` và đi đường
   đầy đủ `classify_fields`, nơi `kind_facts` (`:393-569`) phải có trường mới `virtual_list`.
2. `UiRuntime::apply` đặt lại bộ đếm `classified` ở mỗi lần gọi (`runtime.rs:566`). Khung có hai `apply` phải **cộng** bộ đếm của cả hai
   (`a_frame_with_two_applies_ors_bits_and_counts_both`).
3. `UiApp::list_or_empty` (`app.rs:1592`) giữ `last_error` của lần dựng khung hỏng khi cây dự phòng vẽ tốt, nhưng chỉ nhận ra
   `UiError::Reconcile | Layout`. `KeyMismatch` là lỗi dựng khung nên phải vào phép so đó; không thì lần vẽ dự phòng xoá mất lỗi (E1, E2).
4. `redraw` lấy `last_error` và `layout_stale` từ cùng một `Result` (`app.rs:1309-1332`). E3 cần "chốt khung **và** có lỗi", nên `rebuild` và `relayout`
   trả lỗi của P5 tách khỏi lỗi huỷ khung.
5. `sync_offsets` ghi độ lệch hiệu lực của mọi `ScrollView` vào runtime ngay sau layout 1, nên "khôi phục" của E3 là ghi lại `ScrollInfo::offset` của
   layout 1. Không cần `apply_request` trả danh sách những gì nó đã ghi.
6. U-R2 (#38) và U-ARCH-HARDEN đã ở `main` (số đo gộp của U-ARCH-HARDEN: #54), nên điều kiện bắt đầu mã 1 và 2 của mục 8 đã thoả.
7. Cách đo hiện hành là của `changes/U-ARCH-HARDEN-measure.md` (`taskset -c 5`, chờ tải < 0,30 tối đa 30 phút, hai lần chạy cùng bản để biết nhiễu).
   Bench của WP theo cách đó; ngưỡng ở mục 1 giữ nguyên.

### 9.4 Dẫn chứng không ánh xạ

Dẫn chứng tới `changes/*.md`, tới ADR 0017 và tới `UI-TERM-WPS.md` giữ như bản gốc, trừ `U-R2.md`: hai dòng mà commit kế tiếp sửa
(`:154`, `:315`) và điều kiện mở U-R3 (`:516`, `:1153`).
Mục 8 chỉ đổi số dòng của `themes.rs` (`:676` thành `:678`).

## 10. Vòng sửa sau Codex `uvlist-r1` (2026-12-17)

Codex `uvlist-r1` trên PR #55 (`1c4bf71`): không chặn, kết luận "cần sửa trước khi merge"; diff Codex thấy bị cắt ở `dispatch.rs`. PM trả lời các
câu còn mở: ba golden mới **duyệt**; `ListHeader::{new, collapsed, on_toggle}` **chấp nhận** (`Experimental:`); phần 2 **đo lại** trên mã cuối
(mục 10.2); V2 vẫn chờ chủ dự án. Mọi phát hiện được kiểm bằng mã trước khi sửa; không cái nào bị bác bỏ.

### 10.1 Phát hiện và cách sửa

| # | Phát hiện | Kiểm bằng mã | Sửa | Commit |
|---|---|---|---|---|
| 1 | `mutate.py` tính quá thời gian và tiến trình test chết là "bị bắt" | đúng: `run()` trả `True, ["(quá thời gian)"]` khi `TimeoutExpired` (cả lúc đang biên dịch), và mã thoát ≠ 0 mà không có tên test đỏ thành `"(tiến trình test chết)"`, đều đếm là `BỊ BẮT`. Lượt đã công bố không bị đếm sai: `mutations.txt` có tên test đỏ cho cả 29 | hai bước: biên dịch (`--no-run`) rồi chạy test. Kết luận thứ tư `LỖI HẠ TẦNG` (quá thời gian, không chạy được lệnh, mã thoát ≠ 0 mà không có test đỏ có tên, target thiếu `test result`): không tính bắt, không tính sống. `BỊ BẮT` chỉ khi có ít nhất một tên test đỏ (kể cả `- should panic`). `SỐNG` chỉ khi mã thoát 0 và đủ ba `test result: ok`. Tự kiểm: `test_mutate.py`, 20 ca dữ liệu giả | `fd3337f` |
| 2 | `measure.sh`: mã thoát của `cargo` bị `tail` nuốt; hạn giờ chỉ kiểm đầu vòng; bench không có giới hạn thời gian | đúng (`set -u` không có `pipefail`; `SECONDS < until` chỉ ở điều kiện vòng `for`) | `set -o pipefail`; trước **từng** lần chạy: còn đủ thời gian cho một lần như lần trước (kể cả nghỉ) mới chạy, chờ tải cũng dừng ở hạn; mỗi bench chạy dưới `timeout -k 30 900`. Hạn tới giữa vòng thì vòng dở, `measure.py` bỏ nó. Quy tắc chờ tải (< 0,30, tối đa 30 phút, quá thì dừng) không đổi | `a36f754` |
| 3 | `measure.py`: dòng `-- sau <nhãn>` gán cho lần chạy đang mở bất kể nhãn; chỉ vòng cuối được kiểm | đúng | mỗi vòng được kiểm: nhãn mở/đóng khớp, thứ tự `B1 B2` hay `A1 B1 B2 A2`, không ca trùng trong một lần chạy, mọi lần chạy cùng tập ca đo (gồm ca canh), không số đo ngoài lần chạy, số vòng liên tiếp. Sai thì dừng (`LogError`, mã thoát 2) và báo tệp, dòng, phần, vòng. Chỉ vòng cuối của mỗi log được dở. Đọc được nhiều log nối tiếp (mục 10.2). Tự kiểm: `test_measure.py`, 18 ca. Bảng của `ngan-sach.log` và `listview.log` giống hệt bản cũ | `84ae60e` |
| 4 | `RowGrid::of` nhận mọi `min_target` hữu hạn dương: `Fixed(f32::MIN_POSITIVE)` với `min_target` bằng nó và 100.000 hàng cho `rows_between(0, 280) = 0..100.000`, vượt I2 | đúng, và tới được từ API công khai: `Ui::theme()` do app cài trả `Theme`; `Theme::controls` và `ControlTokens::min_target` là trường `pub` (`themes.rs:451`, `:574`); `check_layout_input` (`layouts.rs:928`) chỉ kiểm viewport; `virtual_list::windows` (`widgets/virtual_list.rs:192`) và layout (`layouts.rs:977`) gọi `RowGrid::of(list, theme.controls.min_target)`. Không chỗ nào kiểm token | giữ Q5 (sàn là `min_target`) và thêm **cận dưới được hỗ trợ 1 dp** ở nơi tạo lưới: `min_target` hữu hạn, dương thì kẹp vào `[1, MAX_DIMENSION]`; không hữu hạn hay ≤ 0 vẫn là 24. Không đổi API. I2 (mục 5.1) viết theo sàn thật: `\|M\| ≤ ⌈H/f⌉ + 131`; theme có sẵn (`min_target` 24, test ở `themes.rs:1023`) giữ `⌈H/24⌉ + 131`, sàn 1 dp cho `⌈H⌉ + 131` (cửa sổ 400 dp, overscan 4: ≤ 411 hàng; vùng nhìn 800 dp: ≤ 811). Ca biên **đỏ trước**: unit `a_theme_floor_below_one_dp_is_raised_to_one_dp` (`min_target` `MIN_POSITIVE`, `1e-30`, 0,5, 0,999 × `Fixed` `MIN_POSITIVE`, 0,25, 0, −1, NaN, ∞; và sàn 1–24 của theme được giữ) và tích hợp `a_theme_min_target_below_one_dp_still_bounds_the_built_rows` (qua `Ui::theme`, 100.000 hàng, khung đầu và sau con lăn, `check` với `h = 1`), cả hai đỏ ở assert trước khi sửa. NaN, ∞, 0, âm của `min_target` đã có ca (`heights_are_clamped_…`), không đổi hành vi | `3daf27c` |
| 5 | Rustdoc của bộ đếm nói 0 khi không dựng lại, trong khi khung chỉ cuộn có áp (`kiem-lai.log:6`: `applies 1 views 0 reconciled 24 classified 4`); doc `UiApp` hứa giữ khung tốt trước dù E3 chốt lần áp đầu | đúng: `apply_tree` (`app.rs`) cộng bốn bộ đếm ở **mọi** lần áp, kể cả từ `relayout` | `nodes_reconciled`, `node_allocs`, `nodes_classified`, `nodes_removed` mô tả theo lần áp; `rebuilds` ghi E3 vẫn tính; doc `UiApp` nêu ngoại lệ E3; `UiApp::last_error` có hợp đồng E1/E2/E3 (theo mục 5.1) | `f385365` |
| 6 | Phần 2 chưa đủ dữ liệu trên mã cuối | đúng (6 vòng sạch trên `e78a0e3`, cần 12; `578901f` chỉ có chẩn đoán) | đo lại, mục 10.2 | |

Bộ đột biến chạy lại đủ 29 bằng `mutate.py` mới trên mã cuối (`84ae60e`): 29 bị bắt, 0 lỗi hạ tầng; chi tiết ở `changes/U-VIRTUAL-LIST.md`, mục
Đột biến. Gate trên home1 ở `84ae60e` xanh: `cargo fmt --check`, `clippy --workspace --all-targets -D warnings`, `cargo doc` với `-D warnings`,
`cargo test --workspace` (cả test GPU offscreen), `cargo build --examples`, `check_boundaries.py`, `generate_codemap.py --check`, 280 test của
`tools/`, `test_mutate.py` (20), `test_measure.py` (18).

### 10.2 Đo lại phần 2 trên mã cuối: kế hoạch, ghi trước khi đo

Quy tắc của phần 2 ở `changes/U-VIRTUAL-LIST.md` giữ nguyên: A = `c5fa91e`, B = commit cuối của vòng sửa này (mã của crate như `84ae60e`; commit
sau đó chỉ đổi tài liệu); cùng hai bench, 100 mẫu, `taskset -c 5`, chờ tải 1 phút < 0,30 trước mỗi lần chạy (tối đa 30 phút), nghỉ 1,2 lần thời gian
chạy, vòng `A1 B1 B2 A2`; vòng sạch khi không mẫu tải nào ≥ 1,0 và hai lần chạy cùng bản chênh p50 ≤ 3 % ở bốn ca canh; **đạt** khi ≥ 12 vòng sạch,
trung vị chênh p50 (B so A) ≤ +2 % và khoảng ≥ 95 % của trung vị nằm trong ±2 điểm; thiếu vòng hay không phân giải được là **chưa đủ dữ liệu**.
Ngưỡng không đổi.

Chỉ giới hạn thời gian đổi, theo PM (2026-12-17): thay "14 vòng hay 80 phút", đo tới khi có **≥ 12 vòng sạch** trong **ngân sách 4 giờ** cho cả
giai đoạn đo (home1 dùng chung với một agent khác). Một lệnh nền dài nhiều nhất hai giờ, nên đo bằng nhiều lần `measure.sh 2 <vòng> <phút>`, mỗi lần
biên dịch lại hai bản; `measure.py` đọc mọi log theo thứ tự và nối vòng. Dừng khi số vòng sạch (theo quy tắc trên, chỉ phụ thuộc tải và nhiễu cùng
bản, không phụ thuộc chênh B so A) đạt 12 sau một lần chạy, hay khi hết ngân sách. Mọi vòng đủ bốn lần chạy được tính, kể cả vòng sau vòng sạch thứ
12; vòng dở cuối mỗi log bị bỏ như cũ. Không vòng nào bị bỏ sau khi đo, không chạy lại để lấy số đẹp hơn.

**Đo thêm sau lượt r1 (`uvlist-measure2`), ghi trước khi đo.** Lượt r1 (`listview-r1a.log`, `listview-r1b.log`) có 15 vòng đủ, 7 sạch. Theo PM:
đo thêm bằng `measure.sh 2 <vòng> <phút>` đúng như trên (A = `c5fa91e`, B = `HEAD` của nhánh; mã của crate như `84ae60e`, chỉ tài liệu và log
đổi sau đó), cho tới khi **gộp r1 và các lượt mới** (`measure.py listview-r1a.log listview-r1b.log listview-r2*.log`, theo thứ tự) có ≥ 12 vòng
sạch, hoặc hết **ngân sách 3 giờ** tính từ lúc bắt đầu đo, không kể biên dịch lại. Quy tắc, ngưỡng và cách tính không đổi; điều kiện dừng như
đoạn trên. Log rút gọn như r1: `listview-r2a.log`, `listview-r2b.log`, ...

**Chẩn đoán `Flat paint`, chỉ khi** sau ≥ 12 vòng sạch dòng này là **không đạt** hay vẫn **không phân giải**, và còn ngân sách. Không phải phép
đo theo quy tắc, không đổi kết luận nào ở trên. Đường của `Flat paint` (`RedrawRequested` không dựng lại: `paint` và `draw` trên cây 10.000 nút,
không có danh sách) chỉ bị bốn commit chạm tới mã: `edaa9a3` (`paint.rs`, `widgets/list.rs`), `2c743c3` (`paint.rs`, `app.rs`, `layouts.rs`,
`runtime.rs`), `578901f` (`layouts.rs`); `3daf27c` chỉ đổi mã của danh sách ảo, `028bf46` và `f385365` chỉ đổi chú thích. Năm bản `git archive`,
mỗi bản một target: A = `c5fa91e`, P = `edaa9a3`, Q = `2c743c3`, R = `578901f`, B = `HEAD` (R và B cùng mã trên đường này: cặp đối chứng). Chỉ
chạy `bench_rebuild:rebuild_frame_bench`, cùng `taskset -c 5`, chờ tải 1 phút < 0,30 trước mỗi lần chạy, nghỉ 1,2 lần thời gian chạy; vòng
`A P Q R B`, vòng sau đảo ngược (`B R Q P A`), xen kẽ. Vòng có mẫu tải ≥ 1,0 bị loại. Mỗi bản so với A trong cùng vòng (chênh p50 `Flat paint`);
báo trung vị và khoảng ≥ 95 % (thống kê thứ tự, như `measure.py`) của từng bản, và bước nhảy giữa hai bản kề nhau. Commit "gây ra" là bước có
chênh mà khoảng không chứa 0; không bước nào như vậy thì báo là không chỉ ra được.

**Kết quả đo thêm** (chi tiết: `changes/U-VIRTUAL-LIST.md`, "Phần 2 đo thêm"): ba lần `measure.sh 2` (`listview-r2a.log`, `r2b`, `r2c`), cửa sổ đo
95 + 42 + 46 phút, tức hết ngân sách 3 giờ (mốc tính từ lần chạy đầu 10:07 UTC, nên cửa sổ đo của lần một bắt đầu sớm hơn vài phút, lúc biên
dịch xong). 17 vòng đủ mới: 3 sạch, 7 nhiễm tải, 7 nhiễm chế độ. Gộp với r1: 32 vòng đủ, **10 sạch (cần 12)**: mọi dòng **chưa đủ dữ liệu**.
Bisect `Flat paint` không chạy vì điều kiện (≥ 12 vòng sạch, còn ngân sách) không thỏa.

**Chạy bisect (`uvlist-bisect`), ghi trước khi đo (2026-12-17).** PM yêu cầu chạy bisect trên dù phần 2 còn chưa đủ dữ liệu, vì `Flat paint` chênh
dương qua cả ba lượt (+2,25, +2,06, +1,96 %); điều kiện "chỉ khi" ở đoạn kế hoạch không còn áp dụng. Năm bản, bench, cách ghim lõi, chờ tải, nghỉ và
thứ tự lượt xen kẽ giữ nguyên. Đây vẫn là chẩn đoán: không đổi kết luận nào của phần 2. Các chỗ thêm hay đổi, và lý do:

- **Ngân sách**: 3 giờ tính từ lần chạy đầu. Nhiều lần chạy kịch bản thì log nối tiếp; xét dừng chỉ sau mỗi lần chạy kịch bản: đủ 12 vòng sạch hay hết ngân sách.
- **Vòng** là một cặp lượt liền nhau `A P Q R B` + `B R Q P A` (lượt chẵn rồi lượt lẻ kế nó trong cùng log). Lý do: như vậy mỗi bản chạy hai lần trong một
  vòng, nên áp được nguyên quy tắc vòng sạch của phần 2 (kế hoạch cũ chỉ loại theo tải, trong khi 13 trên 32 vòng của phần 2 nhiễm chế độ ở tải thấp).
  Sạch: không mẫu tải nào ≥ 1,0, và hai lần chạy cùng bản chênh p50 ≤ 3 % ở `rebuild_same` Flat và Keyed (hai ca canh mà bench này có), ở **cả năm** bản.
  Giá trị của một bản trong vòng là trung bình hai lần chạy.
- **Kết luận**: bước giữa hai bản kề là "chỉ ra được" khi có ≥ 12 vòng sạch, khoảng ≥ 95 % của trung vị chênh không chứa 0 và nằm trong ±2 điểm quanh trung vị.
  Không đủ: "chưa phân giải". Bước "chiếm hầu hết" khi trung vị của nó ≥ một nửa chênh B so A. Cách tính của kế hoạch cũ (từng lượt, chỉ loại theo
  tải) vẫn in bên cạnh để đọc.
- **Đối chứng**: R và B cùng mã trên đường này, nên bước R→B cho biết riêng việc mã máy dời chỗ (không đổi mã của đường vẽ) gây chênh bao nhiêu. Một bước
  không lớn hơn hẳn R→B thì không được gán cho mã nguồn của commit. Sau khi đo, mã máy (`objdump`) của năm bản được so ở các hàm của đường vẽ.
- Biên dịch có hạn 30 phút mỗi bản, như `measure.sh`.

**Kết quả bisect** (chi tiết và bảng: `changes/U-VIRTUAL-LIST.md`, "Bisect `Flat paint`"): hai lần chạy, 13:40–16:32 UTC, hết ngân sách. 16 vòng đủ, 8 sạch (cần 12), 8 nhiễm
chế độ: theo quy tắc, **chưa phân giải**. Cách tính của kế hoạch cũ (33 lượt, không lượt nào bị loại vì tải) chỉ ra một bước: `edaa9a3` → `2c743c3`, +3,94 % [+3,01 … +4,79];
`578901f` lấy lại một phần (−1,61 % [−3,90 … −1,18]); B so A còn +2,25 % [+1,47 … +2,87]. Mã máy cho thấy cơ chế của bước đó: `KindLayout` to thêm nên `kind_layout` không còn được nhúng
rút gọn vào `effective_padding`, hàm mà lần vẽ gọi cho từng nút; `578901f` đã sửa đúng chỗ này. Phần +2 % còn lại không gán được cho đoạn mã nào: mã nguồn không thêm
việc cho một nút, `Keyed paint` đi cùng các hàm lại nhanh hơn. Đối chứng R→B: không hàm nào trên đường vẽ khác nhau, đúng như giả định. Không đo tiếp.

**Sửa và đo lại `Flat paint` (`uvlist-padfix`), ghi trước khi đo (2026-12-18).** Chẩn đoán trước khi sửa (máy có tải 1,7–8, không phải phép đo theo quy tắc) cho thấy:

- Cây `Flat` của `bench_rebuild` là một `Stack` nhãn và nút, không có `ListView`. Đếm từng lệnh của một khung (`ptrace`): B thêm khoảng 6 lệnh và 12 lần chạm ngăn xếp mỗi nút
  trong `paint_frames`, và khoảng 87 lệnh mỗi nút **trong libc** (cùng số lần `malloc`, đường đi dài hơn); mọi hàm khác chạy đúng số lệnh như A (`UiRuntime::state` lệch 0,06 %).
- `apply_tree` (`2c743c3`) chép `ReconcileReport` vào `Lives` rồi giải phóng report trước layout; A giữ nó tới hết `rebuild`. Riêng việc giữ report sống lâu như A (bản thử H, không
  dùng) đổi `Flat paint` so với A từ +1,42 % [+0,94 … +2,12] thành −1,27 % [−1,63 … −0,95]: phần lớn chênh là bố cục heap mà lần dựng để lại.
- Sửa (`8fc8847`): `Lives::of` nhận luôn các danh sách của report, không sao chép id. Bản thử cho +0,70 % [+0,34 … +2,06]. Đề xuất `kind_padding` (mục bisect) đã thử và **bị bỏ**: nó
  chậm hơn B.

Đo: `measure.sh 2`, cả chín ca, A = `c5fa91e`, B = `HEAD` của nhánh (mã của crate như `8fc8847`). Quy tắc vòng sạch, ngưỡng, cách tính, cách kết luận như trên, không đổi. Chỉ gộp các log của
đợt này (`listview-r3*.log`): mã của B khác các đợt trước. Ngân sách 3 giờ tính từ lần chạy đầu; sau mỗi lần chạy kịch bản thì dừng nếu đã có ≥ 12 vòng sạch hay hết ngân sách. Mọi
vòng đủ được tính, không chọn vòng. Một đợt duy nhất: không sửa mã rồi đo lại theo số thấy được.

**Kết quả đo lại sau bản sửa** (bảng: `changes/U-VIRTUAL-LIST.md`, "Sửa thử và đo lại `Flat paint`"): một lần chạy, 17:41–19:20 UTC, 18 vòng đủ, 15 sạch (cần 12), 3 nhiễm chế độ. `Flat paint` +2,64 %
[+0,83 … +3,95] và `Keyed paint` +4,39 % [+3,54 … +6,03]: **không đạt**; bảy ca còn lại đạt. `8fc8847` đã hoàn nguyên, nên mã cuối của crate như `9664f3a` và kết luận cho nó vẫn là chưa đủ dữ liệu (đợt r1, r2).
Nguyên nhân của chênh là bố cục heap mà lần dựng để lại: hai bản có mã máy các hàm vẽ giống hệt nhau vẫn chênh 2,6 % ở `Flat paint`.
