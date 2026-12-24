//! Test của `Element::font_weight` và `Element::font_style` (ui#119) qua API công khai: đo và vẽ dùng cùng một kiểu chữ,
//! đổi độ đậm thì layout lại, nhãn trong ô bảng, bộ nhớ đo của ô nhập, và các loại phần tử bỏ qua hai thuộc tính.
//!
//! Thuần CPU: bản đo giả cho chữ đậm (từ 600) rộng 0,8 em mỗi ký tự, chữ khác 0,5 em.

use std::cell::RefCell;
use std::rc::Rc;

use macon_ui::components::{Element, TextRole};
use macon_ui::engine::display_list::{DisplayList, Primitive, TextPrimitive};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::input::NamedKey;
use macon_ui::engine::text::{FontStyle, FontWeight, TextStyle};
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{FixedAdvanceMeasure, Length, TextMeasure};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::checkbox::Checkbox;
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::switch::Switch;
use macon_ui::widgets::table::{Table, TableColumn, TableRow};
use macon_ui::widgets::tabs::{Tab, TabBar};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

type El = Element<Msg>;
type Asked = Rc<RefCell<Vec<(String, TextStyle)>>>;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    /// Đặt (hoặc bỏ) độ đậm và kiểu nghiêng.
    Face(Option<FontWeight>, Option<FontStyle>),
    Ignored,
}

/// Bản đo mà bề rộng phụ thuộc độ đậm; ghi lại mọi lần hỏi.
struct WeightMeasure(Asked);

impl TextMeasure for WeightMeasure {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        self.0.borrow_mut().push((text.to_owned(), *style));
        let em = if style.weight >= FontWeight::SEMIBOLD {
            0.8
        } else {
            0.5
        };
        FixedAdvanceMeasure::new(em).measure(text, style)
    }
}

/// App vẽ một phần tử do `build` dựng, với độ đậm và kiểu nghiêng hiện tại.
struct App {
    build: fn(&dyn Fn(El) -> El) -> El,
    weight: Option<FontWeight>,
    style: Option<FontStyle>,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Face(weight, style) = msg {
            (self.weight, self.style) = (weight, style);
        }
    }

    fn view(&self) -> El {
        (self.build)(&|mut el| {
            if let Some(w) = self.weight {
                el = el.font_weight(w);
            }
            if let Some(s) = self.style {
                el = el.font_style(s);
            }
            el
        })
    }

    fn theme(&self) -> Theme {
        Theme::light()
    }
}

fn start(build: fn(&dyn Fn(El) -> El) -> El) -> (Harness<App>, Asked) {
    let asked = Asked::default();
    let app = App {
        build,
        weight: None,
        style: None,
    };
    let h = Harness::builder(app, Size::new(400.0, 300.0))
        .measure(WeightMeasure(Rc::clone(&asked)))
        .start();
    (h, asked)
}

fn set(h: &mut Harness<App>, weight: FontWeight, style: FontStyle) {
    h.post([Msg::Face(Some(weight), Some(style))]);
}

fn texts_into(list: &DisplayList, out: &mut Vec<TextPrimitive>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => texts_into(group.content(), out),
            Primitive::Text(t) => out.push(t.clone()),
            _ => {}
        }
    }
}

/// Kiểu chữ của đoạn chữ `text` đã vẽ (đúng một đoạn).
fn painted(h: &mut Harness<App>, text: &str) -> TextStyle {
    let mut all = Vec::new();
    texts_into(h.render(), &mut all);
    let found: Vec<_> = all.iter().filter(|t| t.text == text).collect();
    assert_eq!(found.len(), 1, "{text}: {all:?}");
    found[0].style
}

fn width(h: &Harness<App>, tag: &str) -> f32 {
    let nodes = h.layout().nodes();
    let node = nodes.iter().find(|n| n.tag == tag).expect(tag);
    node.rect.size.width
}

fn body() -> TextStyle {
    Theme::light().typography.style_for(TextRole::Body)
}

/// Mỗi loại đọc vai trò chữ: vẽ đúng kiểu đã đặt; loại đo chữ để tính cỡ thì đo đúng kiểu đó.
#[test]
fn every_kind_that_reads_the_text_role_measures_and_paints_the_chosen_face() {
    type Case = (&'static str, bool, fn(&dyn Fn(El) -> El) -> El);
    let cases: [Case; 8] = [
        ("label", true, |face| {
            El::column(vec![face(El::label("chữ"))])
        }),
        ("button", true, |face| {
            El::column(vec![face(El::button("chữ", Msg::Ignored))])
        }),
        ("checkbox", true, |face| {
            let c = Checkbox::new("chữ", false, Msg::Ignored);
            El::column(vec![face(El::checkbox(c))])
        }),
        ("switch", true, |face| {
            let s = Switch::new("chữ", false, Msg::Ignored);
            El::column(vec![face(El::switch(s))])
        }),
        ("text_input", false, |face| {
            let t = TextInput::new("chữ", |_| Msg::Ignored);
            El::column(vec![face(El::text_input(t))])
        }),
        ("text_area", false, |face| {
            let t = TextArea::new("chữ", |_| Msg::Ignored);
            El::column(vec![face(El::text_area(t))])
        }),
        ("gợi ý của text_input", false, |face| {
            let t = TextInput::new("", |_| Msg::Ignored).placeholder("chữ");
            El::column(vec![face(El::text_input(t))])
        }),
        ("gợi ý của text_area", false, |face| {
            let t = TextArea::new("", |_| Msg::Ignored).placeholder("chữ");
            El::column(vec![face(El::text_area(t))])
        }),
    ];
    for (kind, measured, build) in cases {
        let (mut h, asked) = start(build);
        assert_eq!(painted(&mut h, "chữ"), body(), "{kind}: mặc định");

        asked.borrow_mut().clear();
        set(&mut h, FontWeight::BOLD, FontStyle::Italic);
        let want = body()
            .with_weight(FontWeight::BOLD)
            .with_style(FontStyle::Italic);
        assert_eq!(painted(&mut h, "chữ"), want, "{kind}: vẽ");
        if measured {
            let asked = asked.borrow();
            let styles: Vec<_> = asked.iter().filter(|(t, _)| t == "chữ").collect();
            assert!(!styles.is_empty(), "{kind}: phải đo lại");
            assert!(styles.iter().all(|(_, s)| *s == want), "{kind}: {styles:?}");
        }
    }
}

/// Độ đậm đè lên vai trò chữ mà không đổi cỡ hay họ font của nó.
#[test]
fn the_weight_combines_with_the_text_role_in_any_order() {
    let (mut h, _) = start(|face| {
        El::column(vec![
            face(El::label("trước")).text_role(TextRole::Title),
            face(El::label("sau").text_role(TextRole::Title)),
        ])
    });
    h.post([Msg::Face(Some(FontWeight::BOLD), None)]);
    let title = Theme::light().typography.style_for(TextRole::Title);
    let want = title.with_weight(FontWeight::BOLD);
    assert_eq!(painted(&mut h, "trước"), want);
    assert_eq!(painted(&mut h, "sau"), want);
}

/// Bốn ký tự cỡ 14: thường 28 dp, đậm 44,8 dp (làm tròn theo pixel).
#[test]
fn changing_the_weight_lays_the_label_out_again() {
    let (mut h, _) = start(|face| El::row(vec![face(El::label("abcd"))]));
    assert_eq!(width(&h, "label"), 28.0);
    set(&mut h, FontWeight::BOLD, FontStyle::Normal);
    h.render();
    assert!((width(&h, "label") - 44.8).abs() <= 0.5);
    h.post([Msg::Face(None, None)]);
    h.render();
    assert_eq!(width(&h, "label"), 28.0);
}

/// Nhãn xuống dòng: chữ đậm rộng hơn nên cần thêm dòng, và lần vẽ giữ cả độ đậm lẫn bề rộng xuống dòng.
#[test]
fn a_wrapped_label_wraps_by_its_bold_width() {
    let (mut h, _) = start(|face| {
        let label = face(El::label("aaaa bbbb").wrap(true));
        // Gốc luôn đầy cửa sổ, nên cột hẹp phải là con.
        El::row(vec![El::column(vec![label]).width(Length::Fixed(70.0))])
    });
    let lines = |h: &Harness<App>| {
        let nodes = h.layout().nodes();
        let label = nodes.iter().find(|n| n.tag == "label").expect("nhãn");
        (label.rect.size.height / 17.5).round()
    };
    assert_eq!(lines(&h), 1.0);
    set(&mut h, FontWeight::BOLD, FontStyle::Normal);
    let style = painted(&mut h, "aaaa bbbb");
    assert_eq!(lines(&h), 2.0);
    assert_eq!(style.weight, FontWeight::BOLD);
    assert_eq!(style.max_width, Some(70.0));
}

/// Nhãn trong ô bảng (`TableRow::widget`) đo và vẽ theo độ đậm; chữ của ô thường trong cùng hàng giữ nguyên.
#[test]
fn a_label_in_a_table_cell_is_bold_and_the_plain_cells_are_not() {
    fn build(face: &dyn Fn(El) -> El) -> El {
        // Closure của hàng phải `Send + Sync`: đọc hai thuộc tính ra trước, không giữ `face`.
        let props = *face(El::label("")).style_props();
        let rows = VirtualList::new(
            3,
            RowHeight::Fixed(36.0),
            |i| Key::new(format!("r{i}")),
            move |i| {
                let mut label = El::label(format!("đậm{i}"));
                if let Some(w) = props.font_weight {
                    label = label.font_weight(w);
                }
                let row = TableRow::new(format!("r{i}"), [format!("tệp{i}")], Msg::Ignored);
                VirtualRow::Cells(row.widget(1, label))
            },
        );
        let columns = vec![
            TableColumn::fixed("Tên", 120.0),
            TableColumn::fixed("Loại", 120.0),
        ];
        El::table(Table::new(columns, rows, |_| Msg::Ignored))
    }
    let (mut h, _) = start(build);
    let cell = |h: &Harness<App>| {
        let nodes = h.layout().nodes();
        let row = nodes.iter().find(|n| n.tag == "list_entry").expect("hàng");
        let label = nodes
            .iter()
            .find(|n| n.tag == "label" && n.id.is_descendant_of(&row.id));
        label.expect("nhãn trong ô").rect.size.width
    };
    assert_eq!(cell(&h), 28.0);
    set(&mut h, FontWeight::BOLD, FontStyle::Normal);
    assert_eq!(painted(&mut h, "đậm0").weight, FontWeight::BOLD);
    assert_eq!(painted(&mut h, "tệp0").weight, FontWeight::NORMAL);
    assert!((cell(&h) - 44.8).abs() <= 0.5);
}

/// Bộ nhớ đo của ô nhập có độ đậm trong khoá: con trỏ cuối chữ dời theo chữ đậm rồi về chỗ cũ.
#[test]
fn the_caret_follows_the_weight_of_the_field() {
    let input: fn(&dyn Fn(El) -> El) -> El = |face| {
        let t = TextInput::new("abcd", |_| Msg::Ignored);
        El::column(vec![face(El::text_input(t)).with_key("field")])
    };
    let area: fn(&dyn Fn(El) -> El) -> El = |face| {
        let t = TextArea::new("abcd", |_| Msg::Ignored);
        El::column(vec![face(El::text_area(t)).with_key("field")])
    };
    for (kind, build) in [("text_input", input), ("text_area", area)] {
        let (mut h, _) = start(build);
        h.click(&WidgetId::from_keys(["field"])).key(NamedKey::End);
        h.render();
        let caret = |h: &Harness<App>| h.host().ime_area().expect("con trỏ").origin.x;
        let plain = caret(&h);
        set(&mut h, FontWeight::BOLD, FontStyle::Normal);
        h.render();
        let moved = caret(&h) - plain;
        assert!((moved - 16.8).abs() <= 1.0, "{kind}: dời {moved}");
        h.post([Msg::Face(None, None)]);
        h.render();
        assert_eq!(caret(&h), plain, "{kind}: về chữ thường");
    }
}

/// Như `text_role`: vùng chứa, danh sách và thanh tab bỏ qua, phần tử con không thừa hưởng.
#[test]
fn containers_lists_and_tab_bars_ignore_the_weight() {
    let (mut h, _) = start(|face| {
        let list = El::list(ListView::flat(vec![ListItem::new(
            "i",
            "mục",
            Msg::Ignored,
        )]));
        let tabs = El::tab_bar(TabBar::new(vec![Tab::new("t", "tab", Msg::Ignored)]));
        face(El::column(vec![
            El::label("con"),
            face(list),
            face(tabs).height(Length::Fixed(32.0)),
        ]))
    });
    set(&mut h, FontWeight::BOLD, FontStyle::Italic);
    for text in ["con", "mục", "tab"] {
        let style = painted(&mut h, text);
        assert_eq!(style.weight, FontWeight::NORMAL, "{text}");
        assert_eq!(style.style, FontStyle::Normal, "{text}");
    }
}
