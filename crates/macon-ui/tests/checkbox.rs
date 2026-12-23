//! Test của `Checkbox` (U-CHECKBOX): layout, vẽ, chuột, phím.

use macon_ui::components::{Element, ElementKind};
use macon_ui::engine::geometry::Size;
use macon_ui::layouts::{Align, FixedAdvanceMeasure, Insets, LayoutInput, LayoutNode, layout};
use macon_ui::runtime::UiRuntime;
use macon_ui::themes::Theme;
use macon_ui::widgets::checkbox::{CheckState, Checkbox};

type El = Element<()>;

fn checkbox(label: &str, state: CheckState) -> El {
    El::checkbox(Checkbox::new(label, state, ()))
}

/// Node của `checkbox` trong một cột không kéo giãn con.
fn lay(checkbox: El) -> LayoutNode {
    let root = El::column(vec![checkbox]).align(Align::Start);
    let theme = Theme::light();
    let input = LayoutInput::new(Size::new(300.0, 100.0), 1.0, &theme);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("cây hợp lệ");
    let tree = layout(&root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime);
    tree.expect("layout").nodes()[1].clone()
}

#[test]
fn check_state_from_bool() {
    assert_eq!(CheckState::from(true), CheckState::Checked);
    assert_eq!(CheckState::from(false), CheckState::Unchecked);
    assert_eq!(CheckState::default(), CheckState::Unchecked);
}

#[test]
fn the_description_reads_back() {
    let c = Checkbox::new("Tự lưu", true, ());
    assert_eq!((c.label(), c.state()), ("Tự lưu", CheckState::Checked));
    let ElementKind::Checkbox(inside) = El::checkbox(c.clone()).kind().clone() else {
        panic!("không phải checkbox");
    };
    assert_eq!(inside, c);
}

/// 10 ký tự, chữ 14, mỗi ký tự 0,5 em: 70 dp, sau chỗ của ô (16 + 8).
#[test]
fn layout_reserves_the_box_before_the_label() {
    let node = lay(checkbox("0123456789", CheckState::Unchecked));
    assert_eq!(node.rect.size, Size::new(94.0, 32.0));
}

#[test]
fn an_empty_label_is_still_24_wide() {
    let node = lay(checkbox("", CheckState::Checked));
    assert_eq!(node.rect.size, Size::new(24.0, 32.0));
}

#[test]
fn explicit_padding_keeps_the_box_slot() {
    let node = lay(checkbox("0123456789", CheckState::Mixed).padding(Insets::all(4.0)));
    assert_eq!(node.rect.size.width, 102.0);
    assert_eq!(node.content.size.width, 94.0);
}
