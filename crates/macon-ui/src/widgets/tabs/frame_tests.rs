//! Test thuộc tính ngẫu nhiên của các vùng bấm trong `TabFrame` (Codex tabs-r4, `changes/U-TABS.md` mục
//! "Codex tabs-r4").
//!
//! Mỗi mẫu là một thanh ngẫu nhiên (số tab, tab đóng được hay không, tab chọn, tab hover), một hình chữ nhật thanh
//! (gốc lẻ, rộng từ 0 tới tràn), clip của tổ tiên, độ lệch cuộn, hệ số scale, `tab_width(min, max)` (kể cả đúng
//! `min_target`, nhỏ hơn `tab_close_size`, đúng `tab_close_size + spacing.xs`) và các token theme hợp lệ ngẫu nhiên
//! (`min_target`, `tab_close_size`, `spacing.xs`, `spacing.sm`, `icon_size`). PRNG tự viết (xorshift64*), hạt cố định.
//!
//! Bất biến của khung (vẽ đọc **cùng** `FrameTab::close`, `prev`, `next`, nên đây cũng là thứ được vẽ):
//!
//! - mỗi vùng bấm có đúng một chủ: nút ◂, nút ▸, hoặc một tab (thân tab, chứa nút × của chính nó);
//! - vùng của hai chủ khác nhau **không giao nhau**; × ⊆ thân của chính tab đó; thân ⊆ tab ∩ dải ∩ clip;
//! - tab của khung mang khoá của tab có cùng chỉ số; × chỉ có ở tab đóng được, đang chọn hoặc hover, và không nhỏ
//!   hơn `min_target` trừ tối đa một pixel thiết bị (hai mép làm tròn lưới pixel độc lập);
//! - `hit`, `target_at` và `release_at` tại một điểm trả đúng chủ của điểm đó (và khoá của nó).
//!
//! So sánh dùng sai số `EPS` (1/1000 dp) cho làm tròn của `origin + size` trên `f32`; điểm thử nằm sâu hơn `EPS`
//! trong vùng.

use super::{Tab, TabBar, TabFrame, TabHit, TabTarget, clip_to, intersect};
use crate::engine::geometry::{Point, Rect, Size};
use crate::layouts::snap_to_pixel;
use crate::painter::has_area;
use crate::themes::Theme;

/// Số mẫu.
const CASES: usize = 6000;
/// Số điểm ngẫu nhiên thử mỗi mẫu (cộng các điểm trong và quanh từng nút ×).
const POINTS: usize = 24;
/// Hạt cố định.
const SEED: u64 = 0x7AB5_0004_C105_E5ED;
const EPS: f32 = 1.0e-3;

/// xorshift64* (không thêm dependency).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len())]
    }

    /// Số thực trong `[lo, hi)`.
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        let unit = (self.next() >> 40) as f32 / (1u64 << 24) as f32;
        lo + (hi - lo) * unit
    }
}

/// Chọn ngẫu nhiên một trong các phương án; mọi phương án được tính **trước** (có thể dùng `rng`), rồi mới chọn.
macro_rules! pick {
    ($rng:expr, [$($option:expr),+ $(,)?]) => {{
        let options = [$($option),+];
        $rng.pick(&options)
    }};
}

/// Theme sáng/tối với token ngẫu nhiên hợp lệ (dương, hữu hạn; `spacing` có thể 0).
fn random_theme(rng: &mut Rng) -> Theme {
    let mut theme = if rng.chance(50) {
        Theme::light()
    } else {
        Theme::dark()
    };
    if rng.chance(75) {
        let min_target = pick!(
            rng,
            [16.0, 20.0, 24.0, 24.0, 32.0, 44.0, rng.range(12.0, 48.0)]
        );
        theme.controls.min_target = min_target;
        theme.controls.tab_close_size = pick!(
            rng,
            [
                min_target,
                min_target - 4.0,
                24.0,
                28.0,
                32.0,
                40.0,
                rng.range(8.0, 56.0),
            ]
        );
        theme.spacing.xs = pick!(rng, [0.0, 2.0, 4.0, 6.0, rng.range(0.0, 12.0)]);
        theme.spacing.sm = pick!(rng, [0.0, 4.0, 8.0, rng.range(0.0, 16.0)]);
        theme.controls.icon_size = rng.range(8.0, 24.0);
    }
    theme
}

/// Một mẫu: thanh, hình chữ nhật của nó, clip, độ lệch cuộn, tab hover, theme, scale.
struct Case {
    bar: TabBar<u32>,
    rect: Rect,
    clip: Option<Rect>,
    scroll: f32,
    hovered: Option<usize>,
    theme: Theme,
    scale: f32,
}

impl Case {
    fn random(rng: &mut Rng) -> Self {
        let theme = random_theme(rng);
        let min_target = theme.controls.min_target;
        let close = theme.controls.tab_close_size.max(min_target);
        let gap = theme.spacing.xs;
        let count = if rng.chance(70) {
            pick!(rng, [1usize, 2, 3, 5, 8, 13, 40])
        } else {
            1 + rng.below(20)
        };
        let tabs = (0..count)
            .map(|i| {
                let tab = Tab::new(format!("k{i}"), format!("Tab {i}"), 2 * i as u32);
                if rng.chance(85) {
                    tab.closable(2 * i as u32 + 1)
                } else {
                    tab
                }
            })
            .collect();
        let min = pick!(
            rng,
            [
                min_target,
                min_target,
                24.0,
                close - 1.0,
                close + gap - 0.5,
                close + gap,
                close + gap + 0.5,
                rng.range(min_target, close + gap + 4.0),
                rng.range(1.0, 300.0),
                // Tab đủ chỗ cho nút: × được vẽ đủ nhiều để kiểm phần "× ⊆ thân".
                close + gap + rng.range(0.0, 8.0),
                close + gap + rng.range(0.0, 200.0),
                close + gap + rng.range(0.0, 200.0),
            ]
        );
        let max = pick!(
            rng,
            [min, min, min + rng.range(0.0, 300.0), rng.range(1.0, 300.0)]
        );
        let mut bar = TabBar::new(tabs).tab_width(min, max);
        match rng.below(10) {
            0..=6 => bar = bar.selected(format!("k{}", rng.below(count))),
            7 => bar = bar.selected("không có"),
            _ => {}
        }
        // Tab hover: bất kỳ (kể cả ngoài phạm vi), hay cạnh tab chọn (thường nằm trong dải khi cuộn tới tab chọn).
        let near = bar.selected_index().unwrap_or_else(|| rng.below(count));
        let hovered = if rng.chance(70) {
            Some(pick!(
                rng,
                [rng.below(count + 1), near, near + 1, near.saturating_sub(1)]
            ))
        } else {
            None
        };
        let tab_w = min.max(min_target);
        let width = pick!(
            rng,
            [
                rng.range(0.0, 1200.0),
                count as f32 * tab_w * rng.range(0.5, 1.5),
                3.0 * min_target,
                3.0 * min_target - 1.0,
                tab_w + 2.0 * min_target,
            ]
        );
        let height = pick!(rng, [36.0, min_target, close, rng.range(8.0, 64.0)]);
        let scale = pick!(rng, [1.0, 1.25, 1.5, 1.75, 2.0, 3.0, rng.range(0.5, 4.0)]);
        // Layout snap rect của node (và vì thế clip, là giao các rect tổ tiên) vào pixel vật lý
        // (`layouts::snap_rect`); vẫn giữ một phần mẫu có cạnh lẻ (đầu vào thù địch: bất biến phải giữ, dù khi ấy
        // × dễ lệch khỏi thân dưới một pixel và không hiện).
        let on_grid = rng.chance(80);
        let snapped = |r: Rect| {
            if !on_grid {
                return r;
            }
            let x0 = snap_to_pixel(r.origin.x, scale);
            let y0 = snap_to_pixel(r.origin.y, scale);
            let x1 = snap_to_pixel(r.origin.x + r.size.width, scale);
            let y1 = snap_to_pixel(r.origin.y + r.size.height, scale);
            Rect::new(Point::new(x0, y0), Size::new(x1 - x0, y1 - y0))
        };
        let rect = snapped(Rect::new(
            Point::new(rng.range(-40.0, 200.0), rng.range(0.0, 100.0)),
            Size::new(width, height),
        ));
        let clip = rng.chance(40).then(|| {
            snapped(Rect::new(
                Point::new(
                    rect.origin.x + rng.range(-50.0, width),
                    rect.origin.y + rng.range(-20.0, height),
                ),
                Size::new(rng.range(0.0, width + 100.0), rng.range(0.0, height + 40.0)),
            ))
        });
        // Độ lệch cuộn: ngẫu nhiên, hai đầu, hay đúng chỗ `reveal` đặt tab chọn (tab chọn có × trong dải).
        let revealed = bar
            .strip(rect, 0.0, &theme, scale)
            .reveal(near.min(count - 1));
        let scroll = pick!(
            rng,
            [
                0.0,
                rng.range(0.0, 400.0),
                rng.range(0.0, 4000.0),
                f32::INFINITY,
                revealed,
                revealed,
            ]
        );
        Self {
            bar,
            rect,
            clip,
            scroll,
            hovered,
            theme,
            scale,
        }
    }

    fn frame(&self) -> TabFrame {
        TabFrame::compute(
            &self.bar,
            self.rect,
            self.clip,
            self.scroll,
            self.hovered,
            &self.theme,
            self.scale,
        )
    }
}

/// `a` ⊆ `b` (sai số `EPS`).
fn within(a: Rect, b: Rect) -> bool {
    a.origin.x >= b.origin.x - EPS
        && a.origin.y >= b.origin.y - EPS
        && a.origin.x + a.size.width <= b.origin.x + b.size.width + EPS
        && a.origin.y + a.size.height <= b.origin.y + b.size.height + EPS
}

/// `a` và `b` có phần chung dày hơn `EPS` theo cả hai chiều.
fn overlap(a: Rect, b: Rect) -> bool {
    let i = intersect(a, b);
    i.size.width > EPS && i.size.height > EPS
}

/// `p` nằm trong `r` và cách mọi cạnh của `r` hơn `EPS`.
fn deep(r: Rect, p: Point) -> bool {
    p.x > r.origin.x + EPS
        && p.x < r.origin.x + r.size.width - EPS
        && p.y > r.origin.y + EPS
        && p.y < r.origin.y + r.size.height - EPS
}

/// Chủ của một vùng bấm.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Owner {
    Prev,
    Next,
    /// Tab có chỉ số này (thân tab cùng nút × của nó).
    Tab(usize),
}

/// Các vùng (chủ, hình chữ nhật) của khung: nút cuộn, thân tab, nút ×. Chỉ vùng có diện tích.
fn regions(frame: &TabFrame) -> Vec<(Owner, Rect)> {
    let mut out = Vec::new();
    out.extend(frame.prev.map(|r| (Owner::Prev, r)));
    out.extend(frame.next.map(|r| (Owner::Next, r)));
    for t in &frame.tabs {
        out.push((Owner::Tab(t.index), t.body));
        out.extend(t.close.map(|c| (Owner::Tab(t.index), c)));
    }
    out.retain(|(_, r)| has_area(*r));
    out
}

/// Kiểm mọi bất biến của khung của `case`; `Err` mô tả vi phạm đầu tiên.
fn check(case: &Case, frame: &TabFrame, rng: &mut Rng, stats: &mut Stats) -> Result<(), String> {
    let strip = &frame.strip;
    let view = intersect(strip.strip_rect(), clip_to(case.clip, strip.bar()));
    let min_target = case.theme.controls.min_target;
    let selected = case.bar.selected_index();

    // Tab của khung: đúng chỉ số, đúng khoá, thân ⊆ tab ∩ dải ∩ clip; × ⊆ thân của chính nó.
    let expected: Vec<usize> = strip.visible_range().collect();
    let indices: Vec<usize> = frame.tabs.iter().map(|t| t.index).collect();
    if indices != expected {
        return Err(format!("chỉ số {indices:?} ≠ visible_range {expected:?}"));
    }
    for t in &frame.tabs {
        let tab = &case.bar.tabs()[t.index];
        if t.key != tab.key || t.closable != tab.on_close.is_some() {
            return Err(format!("tab {}: khoá/đóng được sai", t.index));
        }
        let tab_rect = strip.tab_rect(t.index);
        if has_area(t.body) && !(within(t.body, tab_rect) && within(t.body, view)) {
            return Err(format!(
                "thân {} {:?} ngoài tab {tab_rect:?} ∩ {view:?}",
                t.index, t.body
            ));
        }
        let placed = strip.close_rect(t.index);
        let wanted = t.closable && (selected == Some(t.index) || case.hovered == Some(t.index));
        if wanted && has_area(placed) && !within(placed, tab_rect) {
            stats.spilling += 1;
        }
        let Some(close) = t.close else {
            continue;
        };
        stats.closes += 1;
        if !wanted {
            return Err(format!(
                "× của tab {} hiện dù không đóng được/không chọn/không hover",
                t.index
            ));
        }
        if !has_area(close) || !within(close, t.body) {
            return Err(format!(
                "× của tab {} {close:?} không nằm trong thân {:?} của chính nó",
                t.index, t.body
            ));
        }
        // `close_rect` làm tròn hai mép (trên, dưới) độc lập vào lưới pixel, mỗi mép lệch tối đa nửa pixel: cạnh
        // có thể hụt tới **một** pixel thiết bị ở scale lẻ và gốc lẻ (hình học có sẵn từ trước r4).
        let pixel = 1.0 / case.scale;
        if close.size.width < min_target - pixel - 2.0 * EPS
            || close.size.height < min_target - pixel - 2.0 * EPS
        {
            return Err(format!(
                "× của tab {} {close:?} nhỏ hơn min_target {min_target}",
                t.index
            ));
        }
        if tab_rect.size.width < placed.size.width + case.theme.spacing.xs + 1.0 {
            stats.tight += 1;
        }
    }

    // Vùng của hai chủ khác nhau không giao nhau.
    let all = regions(frame);
    for (i, (a, ra)) in all.iter().enumerate() {
        for (b, rb) in &all[i + 1..] {
            if a != b && overlap(*ra, *rb) {
                return Err(format!("vùng {a:?} {ra:?} giao vùng {b:?} {rb:?}"));
            }
        }
    }

    // Điểm thử: ngẫu nhiên quanh thanh, và trong/quanh từng nút × (bốn góc lùi vào 0,01 dp, tâm, và ngay ngoài
    // hai mép ngang).
    let bar = strip.bar();
    let mut points: Vec<Point> = (0..POINTS)
        .map(|_| {
            Point::new(
                rng.range(bar.origin.x - 10.0, bar.origin.x + bar.size.width + 10.0),
                rng.range(bar.origin.y - 10.0, bar.origin.y + bar.size.height + 10.0),
            )
        })
        .collect();
    for close in frame.tabs.iter().filter_map(|t| t.close) {
        let (x0, y0) = (close.origin.x, close.origin.y);
        let (x1, y1) = (x0 + close.size.width, y0 + close.size.height);
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        points.extend([
            Point::new(x0 + 0.01, y0 + 0.01),
            Point::new(x1 - 0.01, y0 + 0.01),
            Point::new(x0 + 0.01, y1 - 0.01),
            Point::new(x1 - 0.01, y1 - 0.01),
            Point::new(cx, cy),
            Point::new(x0 - 0.5, cy),
            Point::new(x1 + 0.5, cy),
        ]);
    }
    for p in points {
        check_point(frame, &all, p, stats).map_err(|e| format!("điểm {p:?}: {e}"))?;
    }
    Ok(())
}

/// Tại `p`: không hai chủ cùng chứa `p` (sâu hơn `EPS`); `hit`, `target_at`, `release_at` trả đúng chủ.
fn check_point(
    frame: &TabFrame,
    all: &[(Owner, Rect)],
    p: Point,
    stats: &mut Stats,
) -> Result<(), String> {
    let mut owners: Vec<Owner> = all
        .iter()
        .filter(|(_, r)| deep(*r, p))
        .map(|(o, _)| *o)
        .collect();
    owners.dedup();
    if owners.len() > 1 {
        return Err(format!("nhiều chủ {owners:?}"));
    }
    let hit = frame.hit(p);
    let Some(owner) = owners.first().copied() else {
        // Không chủ nào chứa sâu `p` (ngoài mọi vùng, hay sát một cạnh): kết quả phải là một vùng chứa `p`.
        let fine = match hit {
            None => true,
            Some(TabHit::ScrollPrev) => frame.prev.is_some_and(|r| r.contains(p)),
            Some(TabHit::ScrollNext) => frame.next.is_some_and(|r| r.contains(p)),
            Some(TabHit::Tab(i)) => frame.tab(i).is_some_and(|t| t.body.contains(p)),
            Some(TabHit::Close(i)) => frame
                .tab(i)
                .is_some_and(|t| t.close.is_some_and(|c| c.contains(p)) && t.body.contains(p)),
        };
        return if fine {
            Ok(())
        } else {
            Err(format!("hit {hit:?} ngoài vùng của nó"))
        };
    };
    let want = match owner {
        Owner::Prev => TabHit::ScrollPrev,
        Owner::Next => TabHit::ScrollNext,
        Owner::Tab(i) => {
            let t = frame.tab(i).ok_or("chủ không có trong khung")?;
            match t.close {
                Some(c) if deep(c, p) => TabHit::Close(i),
                // Sát cạnh của ×: × hay thân, đều của tab `i`.
                Some(c) if c.contains(p) && matches!(hit, Some(TabHit::Close(j)) if j == i) => {
                    TabHit::Close(i)
                }
                _ => TabHit::Tab(i),
            }
        }
    };
    if hit != Some(want) {
        return Err(format!("hit {hit:?}, đúng là {want:?}"));
    }
    let target = frame.target_at(p).ok_or("target_at rỗng")?;
    let key_of = |i: usize| frame.tab(i).map(|t| t.key.clone()).ok_or("khoá");
    let want_target = match want {
        TabHit::ScrollPrev => TabTarget::ScrollPrev,
        TabHit::ScrollNext => TabTarget::ScrollNext,
        TabHit::Tab(i) => TabTarget::Tab(key_of(i)?),
        TabHit::Close(i) => TabTarget::Close(key_of(i)?),
    };
    if target != want_target {
        return Err(format!("target_at {target:?}, đúng là {want_target:?}"));
    }
    if frame.release_at(&target, p) != Some(want) {
        return Err(format!("release_at {target:?} không nhận lại {want:?}"));
    }
    // Nhả tại `p` không bao giờ kích hoạt vùng của tab khác.
    if let Owner::Tab(i) = owner {
        stats.tab_points += 1;
        for other in frame.tabs.iter().filter(|t| t.index != i) {
            for t in [
                TabTarget::Tab(other.key.clone()),
                TabTarget::Close(other.key.clone()),
            ] {
                if let Some(r) = frame.release_at(&t, p) {
                    return Err(format!(
                        "nhả trên tab {i} kích hoạt {r:?} của tab {}",
                        other.index
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Độ phủ: test chỉ có nghĩa nếu các tình huống này xảy ra đủ nhiều.
#[derive(Debug, Default)]
struct Stats {
    /// × đã vẽ.
    closes: usize,
    /// × đã vẽ trong tab vừa đủ chỗ (bề rộng tab < cạnh nút + `spacing.xs` + 1 dp).
    tight: usize,
    /// Tab cần × (đóng được, chọn hoặc hover) mà `close_rect` tràn khỏi tab: phải không có ×.
    spilling: usize,
    /// Điểm thử thuộc một tab.
    tab_points: usize,
}

#[test]
fn hit_regions_never_overlap_and_each_belongs_to_its_own_tab() {
    let mut rng = Rng::new(SEED);
    let mut stats = Stats::default();
    for n in 0..CASES {
        let case = Case::random(&mut rng);
        let frame = case.frame();
        if let Err(e) = check(&case, &frame, &mut rng, &mut stats) {
            panic!(
                "mẫu {n}: {e}\nrect {:?} clip {:?} scroll {} scale {} hovered {:?} chọn {:?} tab {} \
                 min_target {} tab_close_size {} xs {}",
                case.rect,
                case.clip,
                case.scroll,
                case.scale,
                case.hovered,
                case.bar.selected_index(),
                frame.strip.tab_width(),
                case.theme.controls.min_target,
                case.theme.controls.tab_close_size,
                case.theme.spacing.xs,
            );
        }
    }
    assert!(stats.closes >= 1000, "{stats:?}");
    assert!(stats.tight >= 100, "{stats:?}");
    assert!(stats.spilling >= 500, "{stats:?}");
    assert!(stats.tab_points >= 20_000, "{stats:?}");
}

/// Ca cụ thể của Codex tabs-r4: `tab_width(24, 24)`, theme mặc định (`min_target` 24, nút × 28, `spacing.xs` 4).
/// `close_rect(1)` là x = 16..44, tràn sang tab `k0` (x = 0..24): tab `k1` (chọn) không có ×; x = 20 là thân `k0`,
/// x = 40 là thân `k1`. Tab 32 dp (= 28 + 4) thì × vừa khít trong tab.
#[test]
fn tab_width_24_has_no_close_button_reaching_into_the_previous_tab() {
    let theme = Theme::light();
    let bar = |w: f32| {
        TabBar::new(
            (0..3)
                .map(|i| Tab::new(format!("k{i}"), "", 2 * i as u32).closable(2 * i as u32 + 1))
                .collect(),
        )
        .tab_width(w, w)
        .selected("k1")
    };
    let rect = Rect::new(Point::new(0.0, 0.0), Size::new(600.0, 36.0));
    let narrow = bar(24.0);
    for hovered in [None, Some(0), Some(1)] {
        let frame = TabFrame::compute(&narrow, rect, None, 0.0, hovered, &theme, 1.0);
        assert_eq!(
            frame.strip.tab_rect(1),
            Rect::new(Point::new(24.0, 0.0), Size::new(24.0, 36.0))
        );
        assert_eq!(
            frame.strip.close_rect(1),
            Rect::new(Point::new(16.0, 4.0), Size::new(28.0, 28.0))
        );
        assert!(frame.tabs.iter().all(|t| t.close.is_none()), "{hovered:?}");
        assert_eq!(frame.hit(Point::new(20.0, 18.0)), Some(TabHit::Tab(0)));
        assert_eq!(frame.hit(Point::new(40.0, 18.0)), Some(TabHit::Tab(1)));
        assert_eq!(
            frame.target_at(Point::new(20.0, 18.0)),
            Some(TabTarget::Tab("k0".into()))
        );
        assert_eq!(
            frame.release_at(&TabTarget::Close("k1".into()), Point::new(20.0, 18.0)),
            None
        );
    }
    let fits = bar(32.0);
    let frame = TabFrame::compute(&fits, rect, None, 0.0, None, &theme, 1.0);
    let close = frame.tab(1).and_then(|t| t.close).expect("× vừa khít");
    assert_eq!(
        close,
        Rect::new(Point::new(32.0, 4.0), Size::new(28.0, 28.0))
    );
    assert_eq!(frame.hit(Point::new(33.0, 18.0)), Some(TabHit::Close(1)));
    assert_eq!(frame.hit(Point::new(31.0, 18.0)), Some(TabHit::Tab(0)));
}
