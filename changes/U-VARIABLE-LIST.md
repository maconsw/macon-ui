# U-VARIABLE-LIST: danh sách ảo có hàng cao khác nhau (#158)

API công khai chỉ **cộng thêm**: `RowHeight::Estimated(f32)`, `VirtualRow::Content { key, content }` và `VirtualRow::content(key, element)`.
Hai enum đã là `#[non_exhaustive]`. Hợp đồng cho app ở `//!` của `widgets::virtual_list` ("Rows of different heights"), quy tắc giữ
chỗ đọc ở `//!` của `widgets::scroll` ("Keeping the reading position").

Thay đổi hành vi duy nhất ở mã cũ: `scroll_view` có `follow_end` mà người dùng đã rời cuối thì giữ yên chỗ đang đọc khi nội dung phía
trên đổi. Đó là giới hạn còn lại của #157.

## Cách dùng

```rust
let list = VirtualList::new(
    messages.len(),
    RowHeight::Estimated(60.0),
    move |i| keys[i].key(),
    move |i| VirtualRow::content(rows[i].key(), bubble(&rows[i])),
);
Element::scroll_view(vec![Element::virtual_list(list).with_key("messages")])
    .with_key("chat")
    .follow_end(true)
```

App không đo gì và không báo gì khi một tin đổi chiều cao. Khoá phải đi theo dữ liệu, không phải là chỉ số.

## Hành vi

| Việc xảy ra | Kết quả |
|---|---|
| Hàng được dựng | cao bằng nội dung ở bề rộng của danh sách, lên tròn pixel vật lý, ít nhất 1 dp |
| Hàng chưa dựng lần nào | tính bằng ước lượng; chỉ thanh cuộn thấy sai số |
| Thêm, bỏ, đo lại, đổi chiều cao ở phía trên | hàng thấy được đầu tiên đứng yên |
| Hàng đó bị xoá | hàng thấy được kế tiếp đứng yên |
| Hàng đó chỉ còn thấy phần cuối rồi co lại | đáy của nó dừng ở mép trên, các hàng dưới dời không quá phần đã thấy |
| Đang ở đầu (độ lệch 0), phía trên có thêm hàng | hàng đang đọc đứng yên |
| Đang ở đầu, chỉ có khối phía trên đổi chiều cao | vẫn ở đầu |
| `follow_end` và đang ở cuối, hay vừa cuộn tới cuối | ở cuối, tính theo chiều cao thật |
| Phím ↑ ↓ Home End | cả hàng hoạt động vào khung, tính theo chiều cao thật |
| Con lăn qua hàng chưa đo | nội dung dời đúng quãng của con lăn |

## Vì sao làm vậy

- **Đo trong chính lượt layout**: layout vốn tính chiều cao tự nhiên của mọi node, nên số đo dùng ngay ở lượt đó; không có khung nào vẽ
  chiều cao cũ, không cần app gọi lại. Câu trả lời dài ra ở cuối vẫn tốn một lượt layout mỗi khung.
- **Neo bằng hàng, không bù độ lệch sau layout**: runtime giữ "hàng này cách mép trên y dp" trong một khung (`Hold`), layout tính độ lệch từ
  đỉnh mới của hàng. Bù bằng hiệu chiều cao thì cộng dồn sai số và phải thêm một lượt.
- **Hàng lên tròn pixel**: mọi đỉnh hàng nằm trên lưới pixel, nên neo không bị làm tròn và không trôi dần sau nhiều lần nạp thêm.
- **Bảng chiều cao là cây Fenwick** (12 byte mỗi hàng): tìm hàng theo toạ độ và ngược lại O(log n). Khung có số đo mới chép bảng (nhanh,
  liền khối) để layout không phải sửa state; khung không có số đo mới thì không.
- **Tìm lại hàng bằng khoá**: thử chỉ số cũ, chỉ số cũ cộng số hàng vừa thêm, `index_of`, rồi mới quét. Nạp thêm ở đầu hay ở cuối không quét.
  Hàng kế chỉ thay hàng đang đọc khi biết chắc hàng đó đã mất, nên xoá đúng hàng đang đọc mà không có `index_of` thì quét một lần.
- **Vùng cuộn thường không có `follow_end` giữ hành vi cũ**: đổi mặc định của mọi vùng cuộn là đổi hành vi ngoài phạm vi issue.

## Thời gian

`cargo test --release -p macon-ui --test variable_list bench_ -- --ignored --nocapture`, host giả, máy dùng chung, vùng nhìn 200 dp, hai lượt chạy cho số gần nhau.
Trung bình mỗi khung của lượt cuối:

| Số hàng | Cuộn 90 dp, `Fixed` | Cuộn 90 dp, `Estimated` | Thêm 50 hàng ở đầu, `Fixed` | Thêm 50 hàng ở đầu, `Estimated` |
|---:|---:|---:|---:|---:|
| 1.000 | 155 µs | 140 µs | 250 µs | 142 µs |
| 10.000 | 113 µs | 109 µs | 208 µs | 174 µs |
| 100.000 | 102 µs | 130 µs | 374 µs | 581 µs |
| 1.000.000 | 102 µs | 450 µs | 4,9 ms | 8,2 ms |

Cột "thêm ở đầu" gồm cả việc giải phóng dữ liệu cũ của app. Hai kiểu không vẽ số hàng như nhau (hàng `Fixed` cao 65 dp, hàng `Estimated` cao 20 tới
110 dp), nên chỉ nên đọc theo cột dọc. Ở 1.000.000 hàng, phần tăng là việc chép và dựng lại bảng.

## Giới hạn đã biết

- Thanh cuộn là ước lượng cho tới khi hàng được dựng; kéo con trượt qua hàng chưa đo thì nó có thể lệch khỏi con trỏ.
- `scroll_into_view` không tới được hàng chưa dựng (không có node), như với `Fixed`.
- Chèn hay xoá ở giữa làm lệch chiều cao đã nhớ của vài hàng ngoài khung; chúng được đo lại khi hiện ra.
- Cả danh sách cao nhiều nhất `MAX_DIMENSION`. Hàng của `Table` vẫn cao bằng nhau.
- Giữ chỗ đọc cần khoá và chỉ theo chiều dọc. Gần hai đầu nội dung, độ lệch bị kẹp nên chỗ đọc vẫn có thể dời.
- Chỉ thử bằng sự kiện giả, chưa thử trên cửa sổ thật.

## Kiểm

- `tests/variable_list.rs`: từng dòng của bảng hành vi; 10.000 hàng chỉ dựng phần thấy được; mô hình ngẫu nhiên 60 hạt × 60 bước (cuộn, thêm ở
  đầu, chèn, xoá, đổi chiều cao), sau mỗi bước kiểm hàng liền nhau, đúng cỡ, phủ kín khung và hàng đang đọc không dời; `scroll_view` có
  `follow_end` với hộp, cột, `list` và `virtual_list`.
- Test được viết trước mã: trên bản khung API (Estimated chạy như Fixed) 24 trên 27 test đỏ; một test trong đó đỏ vì lỗi của chính test, đã sửa trước
  khi viết mã. Mô hình ngẫu nhiên tìm ra hai lỗi trong lúc cài: neo vào hàng vừa khuất ở mép trên, và hàng co lại kéo cả phần dưới lên.
- `components/kinds/virtual_list.rs`: bảng Fenwick so với phép cộng thẳng.
- Vòng soát đối kháng tìm ra và sửa ba lỗi, mỗi lỗi có test đỏ trên bản trước: một khung vừa chèn phía trên vừa thêm hay xoá phía dưới thì
  neo nhầm hàng; hai danh sách trong một vùng cuộn thì danh sách đã khuất giành chỗ giữ; tỉ lệ lẻ và độ lệch rơi đúng nửa pixel thì chỗ đọc
  dời một pixel. Mô hình ngẫu nhiên nay đổi dữ liệu một tới ba chỗ trong một khung, có và không có `index_of`.
