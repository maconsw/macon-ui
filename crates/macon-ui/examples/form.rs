//! Ví dụ cho U8b và U-FORMS: biểu mẫu có hai ô nhập văn bản (`TextInput`), các widget chọn giá trị và một hộp thoại có ô nhập,
//! trên cửa sổ thật.
//!
//! Chạy: `cargo run -p macon-ui --example form`. Thông điệp in ra cửa sổ dòng lệnh.
//!
//! **Trạng thái kiểm: CHƯA kiểm bằng IME thật.** Các test của `TextInput` đã kiểm bằng giả lập sự kiện (chuỗi
//! `Key.text`, `ImePreedit`, `TextInput` theo hợp đồng của engine, qua `Harness`/`FakeHost`); chưa có kết quả nào từ
//! Telex, Unikey hay IME tiếng Nhật trên cửa sổ thật. Việc đó cần người ngồi máy: mục "U8b TextInput" trong
//! `MANUAL-CHECKS.md` của PM, **chờ kiểm tay ban đêm**. Không coi hành vi IME thật là đã được xác nhận.
//!
//! Danh sách kiểm tay (ghi kết quả vào MANUAL-CHECKS của PM):
//! - gõ "Việt Nam" bằng Telex của Microsoft, rồi bằng Unikey (Telex, bảng mã Unicode dựng sẵn): chữ đang soạn hiện
//!   gạch chân tại con trỏ, cửa sổ gợi ý của IME nằm ngay dưới con trỏ; `on_change` chỉ in khi chữ được chốt;
//! - IME tiếng Nhật: gõ "nihon", chọn chữ Hán; khung gợi ý theo con trỏ cả khi ô đã cuộn ngang;
//! - Backspace xoá đúng một chữ (kể cả emoji ghép, chữ có dấu tổ hợp); Ctrl+←/→ nhảy theo từ; Shift chọn; Ctrl+A;
//! - con trỏ nhấp nháy chỉ khi ô có focus và cửa sổ có focus (chuyển sang cửa sổ khác: con trỏ **ẩn**, không nhấp nháy;
//!   quay lại cửa sổ: con trỏ hiện ngay rồi nhấp nháy lại);
//! - Enter ở ô "Tên" in `gửi`; nút "Mở hộp thoại" rồi Esc ở ô trong hộp thoại in `huỷ` (ô có `on_cancel`, hộp thoại
//!   vẫn mở); bấm lên nền mờ thì đóng hộp thoại (`on_dismiss`); khi hộp thoại mở, gõ không tới ô nền.

use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::widgets::checkbox::Checkbox;
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::progress::ProgressBar;
use macon_ui::widgets::radio::RadioGroup;
use macon_ui::widgets::slider::Slider;
use macon_ui::widgets::switch::Switch;
use macon_ui::widgets::text_input::TextInput;

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Ô "Tên" đổi chữ đã chốt.
    Name(String),
    /// Ô "Ghi chú" đổi chữ đã chốt.
    Note(String),
    /// Bật/tắt "Gửi cả ghi chú".
    ToggleNote,
    /// Bật/tắt "Nhận thông báo".
    ToggleNotify,
    /// Chọn mức ưu tiên (chỉ số trong [`PRIORITIES`]).
    Priority(usize),
    /// Kéo thanh "Nhắc trước" (số ngày); phát ngay trong lúc kéo.
    Remind(f64),
    /// Enter ở ô "Tên".
    Submit,
    /// Mở hộp thoại.
    Open,
    /// Ô trong hộp thoại đổi chữ đã chốt.
    Dialog(String),
    /// Esc ở ô trong hộp thoại.
    Cancel,
    /// Hộp thoại bị đóng (Esc ngoài ô, bấm nền mờ).
    Dismiss,
}

/// Số chữ tối đa của ô "Ghi chú".
const NOTE_MAX: usize = 40;

/// Các mức ưu tiên.
const PRIORITIES: [&str; 3] = ["Thấp", "Vừa", "Cao"];

/// Trạng thái của biểu mẫu: app giữ mọi chuỗi (ô nhập có điều khiển).
#[derive(Default)]
struct Form {
    name: String,
    note: String,
    with_note: bool,
    notify: bool,
    priority: Option<usize>,
    remind: f64,
    dialog: Option<String>,
}

impl Ui for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        println!("thông điệp: {msg:?}");
        match msg {
            Msg::Name(s) => self.name = s,
            // Giới hạn do app: không nhận chữ số (app từ chối thì ô trở về giá trị cũ).
            Msg::Note(s) if s.chars().any(|c| c.is_ascii_digit()) => println!("từ chối: có chữ số"),
            Msg::Note(s) => self.note = s,
            Msg::ToggleNote => self.with_note = !self.with_note,
            Msg::Priority(i) => self.priority = Some(i),
            Msg::Remind(days) => self.remind = days,
            Msg::ToggleNotify => self.notify = !self.notify,
            Msg::Submit if self.with_note => println!("gửi: {:?} / {:?}", self.name, self.note),
            Msg::Submit => println!("gửi: {:?}", self.name),
            Msg::Open => self.dialog = Some(String::new()),
            Msg::Dialog(s) => self.dialog = Some(s),
            Msg::Cancel => println!("huỷ"),
            Msg::Dismiss => self.dialog = None,
        }
    }

    fn view(&self) -> Element<Msg> {
        let form = Element::column(vec![
            Element::label("Tên"),
            Element::text_input(
                TextInput::new(self.name.clone(), Msg::Name)
                    .placeholder("Nguyễn Văn A")
                    .on_submit(Msg::Submit),
            )
            .with_key("name"),
            Element::label("Ghi chú (không chữ số, tối đa 40 chữ)"),
            Element::text_input(
                TextInput::new(self.note.clone(), Msg::Note)
                    .placeholder("…")
                    .max_len(NOTE_MAX),
            )
            .with_key("note"),
            Element::checkbox(Checkbox::new(
                "Gửi cả ghi chú",
                self.with_note,
                Msg::ToggleNote,
            ))
            .with_key("with_note"),
            Element::switch(Switch::new(
                "Nhận thông báo",
                self.notify,
                Msg::ToggleNotify,
            ))
            .with_key("notify"),
            Element::label("Mức ưu tiên"),
            Element::radio_group(RadioGroup::new(PRIORITIES, self.priority, Msg::Priority))
                .with_key("priority"),
            Element::label(format!("Nhắc trước {} ngày", self.remind)),
            Element::slider(
                Slider::new(self.remind, Msg::Remind)
                    .range(0.0, 14.0)
                    .step(1.0),
            )
            .width(Length::Fill(1.0))
            .with_key("remind"),
            Element::label("Ghi chú đã dùng"),
            Element::progress_bar(ProgressBar::new(
                self.note.chars().count() as f32 / NOTE_MAX as f32,
            ))
            .width(Length::Fill(1.0)),
            Element::button("Mở hộp thoại", Msg::Open).with_key("open"),
        ])
        .padding(Insets::all(16.0))
        .gap(8.0)
        .width(Length::Fixed(360.0))
        .with_key("form");
        let mut layers = vec![form];
        if let Some(value) = &self.dialog {
            let body = Element::column(vec![
                Element::label("Đổi tên tệp"),
                Element::text_input(
                    TextInput::new(value.clone(), Msg::Dialog).on_cancel(Msg::Cancel),
                )
                .with_key("field"),
            ])
            .padding(Insets::all(16.0))
            .gap(8.0)
            .with_key("body");
            layers.push(
                Element::modal(
                    Modal::new(body)
                        .on_dismiss(Msg::Dismiss)
                        .width(Length::Fixed(320.0)),
                )
                .with_key("dialog"),
            );
        }
        Element::stack(layers)
    }
}

fn main() -> Result<(), macon_ui::engine::Error> {
    macon_ui::app::run(
        WindowConfig::new("Macon UI: form", Size::new(640.0, 400.0)),
        Form::default(),
    )
}
