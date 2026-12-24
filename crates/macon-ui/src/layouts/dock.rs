//! Hình học của `dock` (U-DOCK): từ cây ô phẳng và tỉ lệ tới chỗ của từng thanh tab, nội dung và vạch.
//!
//! Bề rộng của mọi ô chỉ phụ thuộc bề rộng dock, chiều cao chỉ phụ thuộc chiều cao, nên [`Docked::divide`] chạy một lần cho mỗi
//! trục, khớp hai lượt trên xuống của `layouts`. Danh sách ô theo thứ tự duyệt trước (cha đứng trước con): mọi phép duyệt là
//! một vòng lặp.

use crate::components::kinds::dock::{DockCell, DockParts};
use crate::components::kinds::split::SplitAxis;
use crate::engine::geometry::Size;
use crate::layout_types::sane;
use crate::themes::ControlTokens;

/// Bước của lưới mà chỗ vạch được làm tròn vào, phần của một dp. Toạ độ trên lưới nhị phân này cộng trừ không sai số, nên mép
/// của hai ô kề nhau là đúng một số và làm tròn về cùng một pixel; nhỏ hơn nhiều so với một pixel ở mọi scale.
const GRID: f64 = 64.0;

/// Chỗ của một chia trong khung: những gì kéo vạch cần để đổi con trỏ thành tỉ lệ (`LayoutNode::dock` của vạch).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DockFrame {
    /// Chỗ dành cho hai ô dọc trục, đã trừ vạch (dp).
    pub(crate) avail: f32,
    /// Cỡ nhỏ nhất của ô đầu và ô sau (dp).
    pub(crate) mins: [f32; 2],
}

impl DockFrame {
    /// Cỡ ô đầu khi app giữ `ratio`: phần `ratio` của chỗ, không ô nào dưới cỡ nhỏ nhất. Không đủ chỗ cho cả hai thì chia
    /// theo tỉ lệ của hai cỡ nhỏ nhất, liền mạch với trường hợp vừa đủ.
    pub(crate) fn first(&self, ratio: f32) -> f32 {
        let avail = f64::from(self.avail);
        let [a, b] = self.mins.map(f64::from);
        let first = if a + b >= avail && a + b > 0.0 {
            avail * (a / (a + b))
        } else {
            (avail * f64::from(ratio)).max(a).min(avail - b)
        };
        (((first * GRID).round() / GRID) as f32).min(self.avail)
    }
}

/// Một `dock` trong một lần layout.
pub(super) struct Docked<'a> {
    /// Chỉ số nút trong lần layout.
    pub(super) node: usize,
    cells: &'a [DockCell],
    /// Tỉ lệ đang áp của từng ô chia: giữ tạm (đang kéo) hoặc của app. Ô nhóm: không dùng.
    ratios: Vec<f32>,
    /// Cỡ nhỏ nhất của từng ô, tính cả mọi nhóm bên trong.
    mins: Vec<Size>,
    /// Chiều cao thanh tab.
    tabs: f32,
    /// Bề dày vạch.
    splitter: f32,
    /// Chỗ `(đầu, cỡ)` của từng con trong vùng nội dung: ngang, rồi dọc.
    spans: [Vec<(f32, f32)>; 2],
    /// Theo chỗ của con; chỉ vạch có.
    frames: Vec<Option<DockFrame>>,
}

/// Cỡ của `size` dọc `axis`.
fn along(axis: SplitAxis, size: Size) -> f32 {
    match axis {
        SplitAxis::Row => size.width,
        SplitAxis::Column => size.height,
    }
}

impl<'a> Docked<'a> {
    /// `held(c)`: tỉ lệ giữ tạm của vạch là con thứ `c`.
    pub(super) fn new<Msg>(
        node: usize,
        parts: &'a DockParts<Msg>,
        controls: &ControlTokens,
        held: impl Fn(usize) -> Option<f32>,
    ) -> Self {
        let cells = &parts.cells[..];
        let (tabs, splitter) = (sane(controls.tab_bar_height), sane(controls.splitter_size));
        let group = Size::new(
            sane(parts.min_group.width),
            sane(parts.min_group.height).max(tabs + sane(controls.min_target)),
        );
        let mut ratios = vec![0.0; cells.len()];
        let mut mins = vec![group; cells.len()];
        // Con luôn đứng sau cha nên duyệt ngược thì con đã có cỡ.
        for (i, cell) in cells.iter().enumerate().rev() {
            if let DockCell::Split {
                axis,
                ratio,
                first,
                second,
                child,
                ..
            } = *cell
            {
                ratios[i] = held(child).unwrap_or(ratio);
                let (a, b) = (mins[first], mins[second]);
                mins[i] = match axis {
                    SplitAxis::Row => {
                        Size::new(sane(a.width + splitter + b.width), a.height.max(b.height))
                    }
                    SplitAxis::Column => {
                        Size::new(a.width.max(b.width), sane(a.height + splitter + b.height))
                    }
                };
            }
        }
        // Nhóm có hai con, chia có một. Cây rỗng: một con chiếm cả dock.
        let children = cells.iter().map(|cell| match cell {
            DockCell::Group { .. } => 2,
            DockCell::Split { .. } => 1,
        });
        let count = children.sum::<usize>().max(1);
        Self {
            node,
            cells,
            ratios,
            mins,
            tabs,
            splitter,
            spans: [vec![(0.0, 0.0); count], vec![(0.0, 0.0); count]],
            frames: vec![None; count],
        }
    }

    /// Cỡ tự nhiên: cỡ nhỏ nhất của cả cây.
    pub(super) fn natural(&self) -> Size {
        self.mins.first().copied().unwrap_or(Size::new(0.0, 0.0))
    }

    /// Chia vùng nội dung dài `len` theo `axis`.
    pub(super) fn divide(&mut self, axis: SplitAxis, len: f32) {
        let spans = &mut self.spans[axis as usize];
        let mut places = vec![(0.0f32, len); self.cells.len()];
        if self.cells.is_empty() {
            spans[0] = (0.0, len);
        }
        for (i, cell) in self.cells.iter().enumerate() {
            let (at, len) = places[i];
            match *cell {
                DockCell::Group { child, .. } => {
                    let tabs = match axis {
                        SplitAxis::Row => None,
                        SplitAxis::Column => Some(self.tabs.min(len)),
                    };
                    spans[child] = (at, tabs.unwrap_or(len));
                    spans[child + 1] = tabs.map_or((at, len), |tabs| (at + tabs, len - tabs));
                }
                DockCell::Split {
                    axis: split,
                    first,
                    second,
                    child,
                    ..
                } if split == axis => {
                    let thick = self.splitter.min(len);
                    let frame = DockFrame {
                        avail: len - thick,
                        mins: [first, second].map(|cell| along(axis, self.mins[cell])),
                    };
                    let size = frame.first(self.ratios[i]);
                    places[first] = (at, size);
                    spans[child] = (at + size, thick);
                    places[second] = (at + size + thick, len - thick - size);
                    self.frames[child] = Some(frame);
                }
                DockCell::Split {
                    first,
                    second,
                    child,
                    ..
                } => {
                    places[first] = (at, len);
                    places[second] = (at, len);
                    spans[child] = (at, len);
                }
            }
        }
    }

    /// Chỗ `(đầu, cỡ)` của con thứ `child` theo `axis`, sau [`divide`](Self::divide); con thừa có cỡ 0.
    pub(super) fn span(&self, axis: SplitAxis, child: usize) -> (f32, f32) {
        let span = self.spans[axis as usize].get(child);
        span.copied().unwrap_or((0.0, 0.0))
    }

    /// Phép chia của vạch là con thứ `child`; `None` với con khác.
    pub(super) fn frame(&self, child: usize) -> Option<DockFrame> {
        self.frames.get(child).copied().flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::DockFrame;

    fn first(avail: f32, mins: [f32; 2], ratio: f32) -> f32 {
        DockFrame { avail, mins }.first(ratio)
    }

    #[test]
    fn the_first_cell_follows_the_ratio_between_the_minimums() {
        for (avail, mins, ratio, want) in [
            (1000.0, [120.0, 120.0], 0.25, 250.0),
            (1000.0, [120.0, 120.0], 0.05, 120.0),
            (1000.0, [120.0, 200.0], 0.95, 800.0),
            (240.0, [120.0, 120.0], 0.9, 120.0),
            (200.0, [300.0, 100.0], 0.05, 150.0),
            (0.0, [120.0, 120.0], 0.5, 0.0),
            (0.0, [0.0, 0.0], 0.5, 0.0),
            (100.0, [0.0, 0.0], 0.5, 50.0),
        ] {
            assert_eq!(first(avail, mins, ratio), want, "{avail} {mins:?} {ratio}");
        }
    }

    #[test]
    fn hostile_minimums_stay_inside_the_axis() {
        for mins in [[0.0, 1.0e6], [1.0e6, 0.0], [1.0e6, 1.0e6], [0.1, 0.1]] {
            for avail in [0.0, 0.01, 33.3, 1.0e6] {
                let first = first(avail, mins, 0.95);
                assert!((0.0..=avail).contains(&first), "{avail} {mins:?}: {first}");
            }
        }
    }
}
