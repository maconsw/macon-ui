# U-FOLLOW-END: vùng cuộn bám cuối khi nội dung chảy về (#157)

API công khai chỉ **cộng thêm**: `Element::follow_end`, `Element::on_end_change`, `UiCx::scroll_to_end`,
`LayoutProps::follow_end`. Không bật thì vùng cuộn chạy như trước. Hợp đồng cho app ở `///` của ba hàm; quy tắc trong mã ở `//!` của
`widgets::scroll`, mục "Following the end".

## Cách dùng

```rust
Element::scroll_view(messages)
    .with_key("chat")
    .height(Length::Fill(1.0))
    .follow_end(true)
    .on_end_change(Msg::AtEnd) // app giữ bool này; `false` thì hiện nút "tới tin mới nhất"
```

Nút đó gọi `cx.scroll_to_end(&chat_id)`. Danh sách (`list`, `virtual_list`, `table`) cuộn trong `scroll_view` bọc ngoài, nên đặt
`follow_end` ở `scroll_view` đó. `scroll_row` dùng cùng mã, theo trục ngang.

## Hành vi

| Việc xảy ra | Kết quả |
|---|---|
| Vùng mới (kể cả khoá mới: mở cuộc trò chuyện khác) | bắt đầu ở cuối |
| Đang ở cuối: nội dung dài ra hay co lại, vùng đổi cỡ | ở lại cuối, trong cùng lượt layout |
| Người dùng cuộn lên dù ít đến đâu (con lăn, touchpad, thanh cuộn, phím) | thôi bám ngay; thêm nội dung ở cuối không dời chỗ đang đọc |
| Tab, `UiCx::focus`, `scroll_into_view`, gõ chữ làm vùng cuộn lùi lên | thôi bám |
| Người dùng về tới cuối | bám lại |
| Nội dung co lại tới mức cuối hiện ra, hay vừa hết trong vùng | bám lại |
| `scroll_to_end` | về cuối ở khung kế tiếp, tính cả nội dung thêm trong cùng thông điệp, rồi bám lại |
| Bật `follow_end` khi đang ở giữa | không dời: app có thể chỉ bật khi câu trả lời đang chảy về |

`on_end_change` chạy cho mọi vùng cuộn, có bám hay không: một lần sau khung đầu, rồi sau mỗi khung mà giá trị đổi.

## Vì sao làm vậy

- **Bám ngay trong layout**, không dời độ lệch sau layout: layout biết `max_offset` của chính lượt đó, nên mỗi mẩu chữ mới vẫn tốn một
  lượt layout. Danh sách ảo cần thêm một lượt khi nội dung nhảy xa hơn số hàng dựng sẵn, như khi cuộn xa.
- **Lùi dưới một pixel cũng là rời cuối**: nếu có dung sai theo chiều lùi thì touchpad chậm không bao giờ thoát khỏi cuối. Chiều tới có dung
  sai 0,5 dp vì vị trí kéo thanh cuộn tính bằng phép chia.
- **Báo bằng thông điệp**, không phải hàm đọc ở `UiCx`: `view` không có `UiCx`, và app cần được dựng lại đúng lúc nút phải hiện hay ẩn.
- **Mọi vùng cuộn đều ghi nhận đã rời cuối hay chưa**, nên bật `follow_end` giữa chừng không kéo người đang đọc.

## Thời gian

Đo tạm trên home1, `--release`, host giả, cây 10.000 nhãn: việc báo `on_end_change` tốn 41 µs mỗi khung khi duyệt cả cây, còn 0,2 µs
khi `InputIndex::end_reports` ghi sẵn các vùng có đăng ký. Khung tĩnh khoảng 0,8 ms, khung thêm một hàng khoảng 25 ms; bám hay không
bám chênh nhau không quá khoảng 2 % ở cỡ cây này.

## Giới hạn đã biết

- Nội dung chèn hay đổi cỡ **phía trên** chỗ đang đọc (nạp tin cũ) nay không còn đẩy chỗ đang đọc đi trong `scroll_view`: xem
  `changes/U-VARIABLE-LIST.md` (#158). `scroll_row` thì vẫn đẩy.
- `scroll_into_view` tới một tin cao hơn vùng nhìn căn theo đỉnh tin, nên cũng làm thôi bám.
- Nhảy về cuối là tức thì, không có chuyển động.
- Thông điệp của `on_end_change` tới sau khi khung đã vẽ, nên nút hiện chậm một khung.
- Chỉ thử bằng sự kiện giả, chưa thử trên cửa sổ thật hay touchpad thật.

## Kiểm

- `tests/follow_end.rs`: từng dòng của bảng trên, số lượt layout, thứ tự `scroll_to_end` với `scroll_into_view`, cuộn lên trước khung có nội
  dung mới, `scroll_row`, danh sách ảo có node cho hàng cuối, hai vùng lồng nhau, lần cuộn bị bỏ vì
  danh sách ảo trùng khoá.
- `widget_state/scroll.rs`: luật "rời cuối, về cuối", hàng `ScrollToEnd` của bộ phân xử.
- Hàng `layout.follow_end` và `state.end` trong bảng của `invalidation`.
