//! Hình học thuần của `split_pane` (U-SPLIT): chia một trục cho các ô có cỡ tối thiểu, và dời một vạch.
//!
//! Hàm trả số **chưa** làm tròn: snap vào pixel vật lý là việc của `layout` (`snap_rect`), nên kéo nhiều lần không trôi.

use std::sync::Arc;

use super::{Flex, distribute, weight_of};
use crate::components::kinds::split::{PaneFact, PaneSize, SplitAxis, SplitSpec};
use crate::engine::geometry::Size;
use crate::layout_types::sane;

/// Phép chia mà layout đã áp cho một `split_pane`: nguồn của mọi phép kéo và phím (`LayoutNode::split`), vì rect của các ô đã
/// snap và rect của vùng chứa còn cả padding.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SplitFrame {
    /// Chỗ dành cho các ô dọc trục: vùng nội dung trừ các vạch (dp, chưa snap).
    pub(crate) avail: f32,
    /// Cỡ mọi ô (dp, chưa snap).
    pub(crate) extents: Vec<f32>,
    /// `extents` tính từ `WidgetState::split_sizes`, không phải từ cỡ của app.
    pub(crate) held: bool,
}

/// Một `split_pane` trong một lần layout. Con ở chỗ chẵn `2i` là ô `i`, ở chỗ lẻ `2i + 1` là vạch `i`; cây dựng tay có thể thừa
/// hay thiếu con so với `2n - 1`.
pub(super) struct Split<'a> {
    /// Chỉ số nút trong lần layout.
    pub(super) node: usize,
    axis: SplitAxis,
    panes: &'a [PaneFact],
    /// Các ô với cỡ giữ tạm ([`resized`]), nếu có và đúng số ô.
    held: Option<Vec<PaneFact>>,
    /// Bề dày khai của vạch.
    splitter: f32,
    /// Bề dày vạch đã áp.
    thick: f32,
    pub(super) frame: Option<Arc<SplitFrame>>,
}

impl<'a> Split<'a> {
    pub(super) fn new<Msg>(
        node: usize,
        spec: &'a SplitSpec<Msg>,
        sizes: Option<&[f32]>,
        splitter: f32,
    ) -> Self {
        Self {
            node,
            axis: spec.axis,
            panes: &spec.panes,
            held: sizes.and_then(|sizes| resized(&spec.panes, sizes)),
            splitter: sane(splitter),
            thick: 0.0,
            frame: None,
        }
    }

    /// Số con có chỗ (ô và vạch).
    pub(super) fn slots(&self) -> usize {
        (2 * self.panes.len()).saturating_sub(1)
    }

    /// Chỗ `slot` là một ô (không phải vạch, không phải con thừa).
    pub(super) fn is_pane(&self, slot: usize) -> bool {
        slot < self.slots() && slot.is_multiple_of(2)
    }

    /// Cỡ tự nhiên: dọc trục là tổng cỡ khai (không dưới `min`; ô `Fill` góp `min`) cộng các vạch; trục kia là `cross` (lớn
    /// nhất của các ô).
    pub(super) fn natural(&self, cross: Size) -> Size {
        let along = self.natural_of(self.panes);
        match self.axis {
            SplitAxis::Row => Size::new(along, cross.height),
            SplitAxis::Column => Size::new(cross.width, along),
        }
    }

    fn natural_of(&self, panes: &[PaneFact]) -> f32 {
        let sizes: f32 = panes
            .iter()
            .map(|pane| match pane.size {
                PaneSize::Fixed(v) => sane(v).max(sane(pane.min)),
                PaneSize::Fill(_) => sane(pane.min),
            })
            .sum();
        sane(sizes + panes.len().saturating_sub(1) as f32 * self.splitter)
    }

    /// Bề rộng tự nhiên tính theo cỡ đang giữ tạm (lúc kéo vạch) thay cho cỡ khai. Dùng trong `scroll_row`, nơi bề rộng tự nhiên là
    /// sàn của bề rộng đã áp: khung lúc kéo và khung sau khi app trả các cỡ đó về phải ra cùng một bề rộng.
    pub(super) fn held_width(&self) -> Option<f32> {
        let held = self
            .held
            .as_deref()
            .filter(|_| self.axis == SplitAxis::Row)?;
        Some(self.natural_of(held))
    }

    /// Chia vùng nội dung dài `len` dọc trục.
    pub(super) fn divide(&mut self, len: f32) {
        let dividers = self.panes.len().saturating_sub(1) as f32;
        self.thick = if dividers > 0.0 {
            self.splitter.min(len / dividers)
        } else {
            0.0
        };
        let avail = (len - dividers * self.thick).max(0.0);
        self.frame = Some(Arc::new(SplitFrame {
            avail,
            extents: pane_extents(avail, self.held.as_deref().unwrap_or(self.panes)),
            held: self.held.is_some(),
        }));
    }

    /// Cỡ dọc trục của con ở chỗ `slot` sau [`divide`](Self::divide); 0 cho con thừa.
    pub(super) fn extent(&self, slot: usize) -> f32 {
        if slot >= self.slots() {
            0.0
        } else if self.is_pane(slot) {
            self.frame.as_ref().map_or(0.0, |f| f.extents[slot / 2])
        } else {
            self.thick
        }
    }
}

/// Cỡ mọi ô (dp, theo thứ tự) khi chúng chia nhau `avail`: hữu hạn, không âm, tổng bằng `avail` khi có ít nhất một ô.
///
/// - `Fixed` lấy `max(cỡ, min)`; phần còn lại chia cho các ô `Fill` theo trọng số (không ô nào dưới `min`). Không có ô
///   `Fill` trọng số dương thì ô **cuối** nhận phần còn lại.
/// - Thiếu chỗ: co từ ô cuối về ô đầu, mỗi ô xuống tới `min`; vẫn thiếu thì co tiếp từ ô cuối về 0.
///
/// **Điểm bất động**: các số của `panes` vốn đã là một cách chia hợp lệ của `avail` thì được trả nguyên từng bit, nên đưa kết
/// quả trở lại làm cỡ (app nhận `on_resize` rồi trả lại) không làm ô nào xê dịch, kể cả một pixel do sai số `f32`.
pub(crate) fn pane_extents(avail: f32, panes: &[PaneFact]) -> Vec<f32> {
    let avail = sane(avail);
    let Some(last) = panes.len().checked_sub(1) else {
        return Vec::new();
    };
    if is_division(avail, panes) {
        return panes.iter().map(|pane| pane.size.number()).collect();
    }
    let filled = panes
        .iter()
        .any(|pane| matches!(pane.size, PaneSize::Fill(w) if weight_of(w) > 0.0));
    let flex: Vec<Flex> = panes
        .iter()
        .enumerate()
        .map(|(i, pane)| {
            let min = sane(pane.min);
            let (basis, weight) = match pane.size {
                PaneSize::Fixed(v) => (sane(v).max(min), 0.0),
                PaneSize::Fill(w) => (min, weight_of(w)),
            };
            Flex {
                basis,
                weight: if !filled && i == last { 1.0 } else { weight },
                min: basis,
                max: f32::INFINITY,
            }
        })
        .collect();
    let mut sizes: Vec<f64> = distribute(&flex, avail, 0.0)
        .into_iter()
        .map(f64::from)
        .collect();
    let mut over = sizes.iter().sum::<f64>() - f64::from(avail);
    for keep_min in [true, false] {
        for (size, pane) in sizes.iter_mut().zip(panes).rev() {
            let floor = if keep_min { sane(pane.min) } else { 0.0 };
            let cut = (*size - f64::from(floor)).min(over).max(0.0);
            *size -= cut;
            over -= cut;
        }
    }
    sizes.into_iter().map(|size| size as f32).collect()
}

/// Số trong `panes` đã là một cách chia `avail`: hữu hạn, không ô nào dưới `min`, tổng bằng `avail`; hai phép so sau cho phép
/// sai số `f32` (dưới một phần trăm pixel ở mọi cửa sổ thật).
fn is_division(avail: f32, panes: &[PaneFact]) -> bool {
    let slack = (f64::from(avail) * 1.0e-6).max(1.0e-3);
    let valid = |pane: &PaneFact| {
        let v = pane.size.number();
        v == sane(v) && f64::from(v) + slack >= f64::from(sane(pane.min))
    };
    let total: f64 = panes.iter().map(|p| f64::from(p.size.number())).sum();
    panes.iter().all(valid) && (total - f64::from(avail)).abs() <= slack
}

/// `panes` với các số thay bằng `sizes` (giữ loại `Fixed`/`Fill` và `min`). `None` khi độ dài khác nhau: app vừa thêm hay bớt
/// ô nên `sizes` không còn nói về các ô này.
pub(crate) fn resized(panes: &[PaneFact], sizes: &[f32]) -> Option<Vec<PaneFact>> {
    (panes.len() == sizes.len()).then(|| {
        panes
            .iter()
            .zip(sizes)
            .map(|(pane, &size)| PaneFact {
                size: match pane.size {
                    PaneSize::Fixed(_) => PaneSize::Fixed(size),
                    PaneSize::Fill(_) => PaneSize::Fill(size),
                },
                min: pane.min,
            })
            .collect()
    })
}

/// Dời vạch `i` để ô `i` có cỡ `first`: chỉ ô `i` và `i + 1` đổi, tổng của chúng giữ nguyên, không ô nào xuống dưới `min`
/// chừng nào còn chỗ. `first` không hữu hạn, hay không có vạch `i`: không đổi gì. Vạch không dời (kể cả vì đã ở mép) thì mọi cỡ
/// giữ nguyên từng bit: tính lại ô kia bằng phép trừ có thể lệch ở bit cuối, và người gọi sẽ báo một lần đổi không có thật.
pub(crate) fn move_divider(extents: &mut [f32], panes: &[PaneFact], i: usize, first: f32) {
    let (Some(&[a, b]), Some([left, right])) = (extents.get(i..i + 2), panes.get(i..i + 2)) else {
        return;
    };
    if !first.is_finite() {
        return;
    }
    let pair = a + b;
    let lo = sane(left.min).min(pair);
    let hi = (pair - sane(right.min)).max(lo);
    let first = first.clamp(lo, hi);
    if (first - a).abs() <= (pair * 1.0e-6).max(1.0e-3) {
        return;
    }
    extents[i] = first;
    extents[i + 1] = pair - first;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed(v: f32) -> PaneFact {
        PaneFact {
            size: PaneSize::Fixed(v),
            min: 48.0,
        }
    }

    fn fill(w: f32) -> PaneFact {
        PaneFact {
            size: PaneSize::Fill(w),
            min: 48.0,
        }
    }

    fn sum(sizes: &[f32]) -> f64 {
        sizes.iter().copied().map(f64::from).sum()
    }

    #[test]
    fn extents_follow_the_table_of_the_plan() {
        let cases: [(f32, Vec<PaneFact>, Vec<f32>); 11] = [
            (400.0, vec![], vec![]),
            (400.0, vec![fixed(200.0)], vec![400.0]),
            (400.0, vec![fixed(200.0), fill(1.0)], vec![200.0, 200.0]),
            (
                784.0,
                vec![fixed(220.0), fill(1.0), fixed(280.0)],
                vec![220.0, 284.0, 280.0],
            ),
            (400.0, vec![fill(1.0), fill(3.0)], vec![100.0, 300.0]),
            // Phần của ô đầu dưới `min`: nó lấy `min`, ô kia nhận phần còn lại.
            (400.0, vec![fill(1.0), fill(99.0)], vec![48.0, 352.0]),
            // Không có ô `Fill`: ô cuối phủ kín.
            (400.0, vec![fixed(100.0), fixed(100.0)], vec![100.0, 300.0]),
            // Trọng số không hợp lệ như không có ô `Fill`.
            (400.0, vec![fill(0.0), fill(f32::NAN)], vec![48.0, 352.0]),
            // Thiếu chỗ: co từ cuối về `min`, rồi về 0.
            (300.0, vec![fixed(200.0), fixed(200.0)], vec![200.0, 100.0]),
            (150.0, vec![fixed(200.0), fixed(200.0)], vec![102.0, 48.0]),
            (100.0, vec![fill(1.0); 3], vec![48.0, 48.0, 4.0]),
        ];
        for (avail, panes, want) in cases {
            assert_eq!(pane_extents(avail, &panes), want, "{avail} {panes:?}");
        }
    }

    #[test]
    fn a_divider_moves_only_the_two_panes_beside_it() {
        let panes = [fixed(220.0), fill(1.0), fixed(280.0)];
        let start = [220.0, 284.0, 280.0];
        let moved = |i, first| {
            let mut e = start;
            move_divider(&mut e, &panes, i, first);
            e
        };
        assert_eq!(moved(0, 300.0), [300.0, 204.0, 280.0]);
        assert_eq!(moved(1, 1000.0), [220.0, 516.0, 48.0]);
        assert_eq!(moved(1, -5.0), [220.0, 48.0, 516.0]);
        for (i, first) in [(0, f32::NAN), (0, f32::INFINITY), (2, 100.0), (9, 100.0)] {
            assert_eq!(moved(i, first), start, "vạch {i}, {first}");
        }
        // Cặp hẹp hơn hai `min`: ô trước giữ `min` của nó, không ô nào âm.
        let mut tight = [30.0, 30.0];
        move_divider(&mut tight, &panes[..2], 0, 0.0);
        assert_eq!(tight, [48.0, 12.0]);
    }

    #[test]
    fn hostile_numbers_still_cover_the_axis() {
        let odd = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0, 0.0, 1e30];
        for a in odd {
            for b in odd {
                for avail in [0.0, 1.0, 500.0] {
                    for panes in [
                        [PaneSize::Fixed(a), PaneSize::Fill(b)],
                        [PaneSize::Fill(a), PaneSize::Fixed(b)],
                        [PaneSize::Fixed(a), PaneSize::Fixed(b)],
                        [PaneSize::Fill(a), PaneSize::Fill(b)],
                    ] {
                        let panes = panes.map(|size| PaneFact { size, min: a });
                        let got = pane_extents(avail, &panes);
                        assert!(got.iter().all(|v| v.is_finite() && *v >= 0.0), "{got:?}");
                        assert!((sum(&got) - f64::from(avail)).abs() < 1.0, "{got:?}");
                    }
                }
                assert_eq!(pane_extents(a, &[fixed(b)]).len(), 1);
            }
        }
    }

    #[test]
    fn a_divider_that_does_not_move_keeps_every_bit() {
        let panes = [fill(1.0), fill(1.0)];
        // Từ 48 dp trở lên ở cả hai ô: không phép chia nào cho ô trước dưới `min` mà ô sau còn chỗ.
        for k in 336..2336 {
            let start = [k as f32 / 7.0, (4001 - k) as f32 / 11.0];
            let mut e = start;
            move_divider(&mut e, &panes, 0, start[0]);
            assert_eq!(e, start);
            move_divider(&mut e, &panes, 0, f32::MAX);
            let edge = e;
            move_divider(&mut e, &panes, 0, f32::MAX);
            assert_eq!(e, edge, "đã ở mép, từ {start:?}");
        }
    }

    #[test]
    fn random_divisions_cover_the_axis_and_are_fixed_points() {
        let mut state = 0x5711_u64;
        let mut next = |n: u32| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            ((state >> 33) as u32 % n) as f32
        };
        for round in 0..4000 {
            let n = 1 + next(20) as usize;
            let panes: Vec<PaneFact> = (0..n)
                .map(|_| PaneFact {
                    size: if next(2) == 0.0 {
                        PaneSize::Fixed(next(4000) / 7.0)
                    } else {
                        PaneSize::Fill(next(50) / 3.0)
                    },
                    min: next(900) / 9.0,
                })
                .collect();
            let avail = next(30_000) / 11.0;
            let mut sizes = pane_extents(avail, &panes);
            let ok = |sizes: &[f32]| {
                sizes.iter().all(|v| v.is_finite() && *v >= 0.0)
                    && (sum(sizes) - f64::from(avail)).abs() < 0.01
            };
            assert!(ok(&sizes), "lượt {round}: {avail} {panes:?} {sizes:?}");
            let mins: f32 = panes.iter().map(|p| p.min).sum();
            if avail < mins + 0.01 {
                continue;
            }
            for step in 0..3 {
                let facts = resized(&panes, &sizes).expect("cùng số ô");
                assert_eq!(pane_extents(avail, &facts), sizes, "lượt {round}.{step}");
                if n > 1 {
                    let i = next(n as u32 - 1) as usize;
                    let before = sizes.clone();
                    move_divider(&mut sizes, &panes, i, next(3000) - 200.0);
                    assert!(ok(&sizes), "lượt {round}.{step}: {sizes:?}");
                    for k in (0..n).filter(|&k| k != i && k != i + 1) {
                        assert_eq!(sizes[k], before[k], "ô {k} không kề vạch {i}");
                    }
                }
            }
        }
    }

    #[test]
    fn sizes_for_another_number_of_panes_are_refused() {
        assert_eq!(resized(&[fixed(1.0)], &[1.0, 2.0]), None);
        assert_eq!(
            resized(&[fixed(1.0), fill(1.0)], &[9.0, 8.0]),
            Some(vec![fixed(9.0), fill(8.0)])
        );
    }
}
