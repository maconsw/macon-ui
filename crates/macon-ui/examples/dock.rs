//! `Dock`: khung bảng ghép được. Chọn, đóng tab, kéo vạch; nút trong mỗi bảng tách nó ra hoặc đưa nó về mép dưới.
//!
//! Chạy: `cargo run -p macon-ui --example dock` (cần cửa sổ thật; CI chỉ biên dịch).
//!
//! App giữ `DockTree` và áp từng `DockAction`. Kéo tab sang nhóm khác hay ra mép để chuyển bảng (Esc để bỏ); nút trong bảng làm cùng
//! việc đó không cần kéo.

use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::WindowConfig;
use macon_ui::id::Key;
use macon_ui::layouts::Insets;
use macon_ui::runtime::Ui;
use macon_ui::widgets::dock::{
    Dock, DockAction, DockError, DockSide, DockTab, DockTarget, DockTree,
};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Dock(DockAction),
    Reset,
}

struct Workspace {
    tree: DockTree,
    /// Lỗi của lệnh sau cùng, ví dụ chia quá sâu.
    error: Option<DockError>,
}

/// Tệp ở giữa, danh sách thư mục bên trái, nhật ký bên dưới.
fn initial() -> Result<DockTree, DockError> {
    let mut tree = DockTree::new(["main.rs", "lib.rs", "dock.rs"].map(Key::new))?;
    tree.insert(Key::new("Nhật ký"), DockTarget::Edge(DockSide::Bottom))?;
    tree.insert(Key::new("Thư mục"), DockTarget::Edge(DockSide::Left))?;
    Ok(tree)
}

impl Workspace {
    fn panel(&self, key: &Key) -> Element<Msg> {
        let mut lines = vec![Element::label(format!("Bảng {}", key.as_str()))];
        let action = |label: &str, to: DockTarget| {
            let panel = key.clone();
            Element::button(label, Msg::Dock(DockAction::Move { panel, to }))
        };
        if let Some(group) = self.tree.group_of(key) {
            let side = DockSide::Right;
            lines.push(action("Tách sang phải", DockTarget::Beside { group, side }));
        }
        lines.push(action("Xuống mép dưới", DockTarget::Edge(DockSide::Bottom)));
        if let Some(error) = &self.error {
            lines.push(Element::label(error.to_string()));
        }
        // Có đệm, để vòng focus của nút không bị ô cắt.
        Element::column(lines)
            .surface(SurfaceRole::Surface)
            .padding(Insets::all(8.0))
            .gap(8.0)
    }
}

impl Ui for Workspace {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        let result = match msg {
            Msg::Dock(action) => self.tree.apply(action).map(|_| ()),
            Msg::Reset => initial().map(|tree| self.tree = tree),
        };
        self.error = result.err();
    }

    fn view(&self) -> Element<Msg> {
        let tab = |key: &Key| DockTab::new(key.as_str()).closable(true);
        let dock = Dock::new(&self.tree, tab, |key| self.panel(key), Msg::Dock);
        Element::dock(dock.empty(Element::column(vec![Element::button(
            "Mở lại các bảng",
            Msg::Reset,
        )])))
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = Workspace {
        tree: initial()?,
        error: None,
    };
    macon_ui::app::run(
        WindowConfig::new("Macon UI: dock", Size::new(960.0, 540.0)),
        app,
    )?;
    Ok(())
}
