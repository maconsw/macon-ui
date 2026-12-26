//! Test tools for the UI layer (experimental): dump a `DisplayList` to text for golden comparison, safe golden
//! comparison, [`FakeHost`] as a fake environment for [`UiHost`](crate::app::UiHost), and [`Harness`], which runs a
//! whole [`UiApp`](crate::app::UiApp) on `FakeHost` with virtual time (with ready-made input injectors: `click`,
//! `press`, `type_text`...) and [`audit_targets`], which checks minimum hit areas.
//!
//! Goldens are text files (usually in `tests/golden/<suite>/<case>.txt`) produced with [`dump_display_list`]. They
//! are rewritten only when the environment variable `MACON_UI_UPDATE_GOLDEN=1` is set; on a mismatch,
//! [`assert_golden`] panics with a line diff. Reviewers must read golden diffs in the PR.

use std::fmt::Write as _;
use std::path::Path;

use crate::engine::display_list::{ClipShape, DisplayList, Primitive};
use crate::engine::geometry::{Color, Rect};
use crate::engine::graphics::effect::BoxShadow;
use crate::engine::graphics::path::PathStyle;
use crate::engine::text::{FontStyle, FontWeight, TextAlign};

mod audit;
mod harness;
mod host;
mod scripted;
mod targets;

pub use audit::{TextSizeIssue, audit_text_sizes};
pub use harness::{Harness, HarnessBuilder};
pub use host::{FakeClipboardWrite, FakeHost, FiredTimer};
pub use scripted::{ScriptedRun, click_events, run_scripted, run_scripted_app};
pub use targets::{TargetIssue, audit_targets};

/// Tên biến môi trường bật chế độ ghi lại golden.
const UPDATE_ENV: &str = "MACON_UI_UPDATE_GOLDEN";

/// Số 2 chữ số thập phân; không bao giờ in `-0.00`.
fn num(v: f32) -> String {
    let s = format!("{v:.2}");
    if s == "-0.00" { "0.00".to_owned() } else { s }
}

/// Màu dạng `#RRGGBBAA`; màu có kênh NaN in `nan` (không giấu thành `00`).
fn color(c: Color) -> String {
    if c.r.is_nan() || c.g.is_nan() || c.b.is_nan() || c.a.is_nan() {
        return "nan".to_owned();
    }
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        ch(c.r),
        ch(c.g),
        ch(c.b),
        ch(c.a)
    )
}

/// `x,y WxH`.
fn rect(r: Rect) -> String {
    format!(
        "{},{} {}x{}",
        num(r.origin.x),
        num(r.origin.y),
        num(r.size.width),
        num(r.size.height)
    )
}

/// Đuôi ` weight=<wght>` và ` style=<kiểu>` của một dòng chữ; rỗng khi không có gì để in.
fn face_suffix(weight: Option<FontWeight>, style: Option<FontStyle>) -> String {
    let mut out = String::new();
    if let Some(w) = weight {
        let _ = write!(out, " weight={}", w.value());
    }
    if let Some(s) = style {
        let _ = write!(out, " style={s:?}");
    }
    out
}

/// Đuôi ` <tên>=<dx>,<dy>/<sigma>/<spread>/<màu>` của một hình có bóng; rỗng khi không có.
fn shadow_suffix(name: &str, shadow: Option<&BoxShadow>) -> String {
    shadow.map_or_else(String::new, |s| {
        format!(
            " {name}={},{}/{}/{}/{}",
            num(s.offset.x),
            num(s.offset.y),
            num(s.sigma),
            num(s.spread),
            color(s.color)
        )
    })
}

fn dump_into(list: &DisplayList, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    for primitive in list.iter_flat() {
        match primitive {
            Primitive::Rect(r) => {
                let border = r.border.map_or_else(
                    || "none".to_owned(),
                    |b| format!("{}/{}", num(b.width), color(b.color)),
                );
                let shadows = shadow_suffix("shadow", r.shadow.as_deref())
                    + &shadow_suffix("inner_shadow", r.inner_shadow.as_deref());
                let _ = writeln!(
                    out,
                    "{pad}rect {} fill={} r={} border={border}{shadows}",
                    rect(r.rect),
                    color(r.fill),
                    num(r.corner_radius)
                );
            }
            Primitive::Text(t) => {
                let max_w = t.style.max_width.map_or_else(|| "-".to_owned(), num);
                let face = face_suffix(
                    Some(t.style.weight).filter(|w| *w != FontWeight::NORMAL),
                    Some(t.style.style).filter(|s| *s != FontStyle::Normal),
                );
                let align = match t.style.align {
                    TextAlign::Start => String::new(),
                    other => format!(" align={other:?}"),
                };
                let _ = writeln!(
                    out,
                    "{pad}text {},{} {:?} size={} family={:?} max_w={max_w} color={} spans={}{face}{align}",
                    num(t.origin.x),
                    num(t.origin.y),
                    t.text,
                    num(t.style.size),
                    t.style.family,
                    color(t.color),
                    t.spans.len()
                );
                for s in &t.spans {
                    let size = s.size.map_or_else(|| "-".to_owned(), num);
                    let span_color = s.color.map_or_else(|| "-".to_owned(), color);
                    // Span: mặc định là `None`; `Some` thường vẫn đè kiểu của cả đoạn nên được in.
                    let face = face_suffix(s.weight, s.style);
                    let _ = writeln!(
                        out,
                        "{pad}  span {}..{} size={size} color={span_color}{face}",
                        s.range.start, s.range.end
                    );
                }
            }
            Primitive::Image(i) => {
                let source = i.source.map_or_else(
                    || "all".to_owned(),
                    |s| format!("{},{} {}x{}", s.x, s.y, s.width, s.height),
                );
                let _ = writeln!(
                    out,
                    "{pad}image {} src={source} sampling={:?} opacity={}",
                    rect(i.rect),
                    i.sampling,
                    num(i.opacity)
                );
            }
            Primitive::Viewport(v) => {
                let _ = writeln!(
                    out,
                    "{pad}viewport {} bg={}",
                    rect(v.rect),
                    color(v.background)
                );
                dump_into(&v.content, depth + 1, out);
            }
            Primitive::Clip(group) => {
                match group.shape() {
                    ClipShape::Rect(r) => {
                        let _ = writeln!(out, "{pad}clip {}", rect(*r));
                    }
                    ClipShape::RoundedRect {
                        rect: r, radius, ..
                    } => {
                        let _ = writeln!(out, "{pad}clip {} r={}", rect(*r), num(*radius));
                    }
                    other => {
                        let _ = writeln!(out, "{pad}clip other({other:?})");
                    }
                }
                dump_into(group.content(), depth + 1, out);
            }
            Primitive::Path(p) => {
                let style = match p.style {
                    PathStyle::Fill(rule) => format!("fill={rule:?}"),
                    PathStyle::Stroke(stroke) => format!("stroke={}", num(stroke.width)),
                    other => format!("style={other:?}"),
                };
                let _ = writeln!(
                    out,
                    "{pad}path {},{} segments={} {style} color={}",
                    num(p.offset.x),
                    num(p.offset.y),
                    p.path.segment_count(),
                    color(p.color)
                );
            }
            _ => {
                let _ = writeln!(out, "{pad}other");
            }
        }
    }
}

/// Experimental: Dump a `DisplayList` to deterministic text, one primitive per line (ending with `\n`), with the
/// content of `clip`/`viewport` indented by 2 spaces. A segment (`Primitive::Segment`) prints nothing of its own: its
/// content is printed in its place, as it is drawn.
///
/// Numbers are printed with 2 decimals, colors as `#RRGGBBAA` (a color with a NaN channel prints `nan`), text with
/// `{:?}`. Each text span prints one more line indented by 2 spaces right below the `text` line:
/// `span <start>..<end> size=<size or -> color=<color or ->` (UTF-8 byte range). A rounded clip ends with
/// ` r=<radius>`. An unknown clip shape (future
/// variant) prints `clip other(<Debug>)`, an unknown primitive `other`:
///
/// Weight and slant style are printed only when not default, at the end of the line: ` weight=<wght>` then
/// ` style=<Italic|Oblique>` (on a `span` line: also `Normal`). The `text` line prints them when they differ from
/// `FontWeight::NORMAL`/`FontStyle::Normal`; a `span` line prints them when the span sets its own value (including the
/// normal value, since it overrides the style of the whole piece of text). A `text` line whose alignment is not
/// `TextAlign::Start` ends with ` align=<Left|Center|Right|End>`.
///
/// ```text
/// rect 0.00,0.00 1280.00x36.00 fill=#1E1E1EFF r=0.00 border=none
/// text 12.00,9.00 "pwsh" size=14.00 family=SansSerif max_w=- color=#E8E8E8FF spans=1
///   span 0..4 size=- color=#FF0000FF
/// clip 0.00,36.00 1040.00x660.00
///   rect ...
/// ```
///
/// A border prints as `border=<thickness>/<color>`; a shadow, only when the rect has it, as
/// ` shadow=<dx>,<dy>/<sigma>/<spread>/<color>` or ` inner_shadow=...` at the end of the line; a viewport as `viewport <shape> bg=<color>`; an image as
/// `image <destination> src=<pixel region or all> sampling=<sampling mode> opacity=<opacity>` on one line, without the
/// texture handle (it is not deterministic between runs); a path as
/// `path <translation> segments=<segment count> fill=<rule>|stroke=<width> color=<color>` (the path's shape is not
/// printed: compare `Path` with `==`).
pub fn dump_display_list(list: &DisplayList) -> String {
    let mut out = String::new();
    dump_into(list, 0, &mut out);
    out
}

/// Experimental: Compare `actual` with the golden file `path`. With `MACON_UI_UPDATE_GOLDEN=1` it writes (creating
/// the parent directory if needed) instead of comparing; otherwise a mismatch (or a missing file) panics with a line
/// diff. Line endings `\r\n` and `\n` are treated as the same.
///
/// # Panics
/// When the golden mismatches or is missing, or the file cannot be written.
#[track_caller]
pub fn assert_golden(path: impl AsRef<Path>, actual: &str) {
    let update = std::env::var(UPDATE_ENV).is_ok_and(|v| v == "1");
    assert_golden_with(path.as_ref(), actual, update);
}

/// Lõi của [`assert_golden`] với cờ ghi lại tường minh (test không cần đổi biến môi trường).
#[track_caller]
pub(crate) fn assert_golden_with(path: &Path, actual: &str, update: bool) {
    if update {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .unwrap_or_else(|e| panic!("không tạo được thư mục {}: {e}", dir.display()));
        }
        std::fs::write(path, actual)
            .unwrap_or_else(|e| panic!("không ghi được golden {}: {e}", path.display()));
        return;
    }
    let expected = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => panic!(
            "không đọc được golden {}: {e}\nchạy lại với {UPDATE_ENV}=1 để tạo",
            path.display()
        ),
    };
    let expected = expected.replace("\r\n", "\n");
    let actual = actual.replace("\r\n", "\n");
    if expected != actual {
        panic!(
            "golden {} lệch (chạy lại với {UPDATE_ENV}=1 để ghi lại nếu thay đổi là chủ ý):\n{}",
            path.display(),
            line_diff(&expected, &actual)
        );
    }
}

/// Diff theo dòng: `- mong đợi` / `+ thực tế` ở các dòng lệch, kèm số dòng (từ 1).
fn line_diff(expected: &str, actual: &str) -> String {
    let e: Vec<&str> = expected.lines().collect();
    let a: Vec<&str> = actual.lines().collect();
    let mut out = String::new();
    for i in 0..e.len().max(a.len()) {
        match (e.get(i), a.get(i)) {
            (Some(x), Some(y)) if x == y => {}
            (x, y) => {
                if let Some(x) = x {
                    let _ = writeln!(out, "{:>4} - {x}", i + 1);
                }
                if let Some(y) = y {
                    let _ = writeln!(out, "{:>4} + {y}", i + 1);
                }
            }
        }
    }
    if out.is_empty() {
        out.push_str("(chỉ khác ở dòng cuối/khoảng trắng cuối)\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::display_list::{
        ClipGroup, PathPrimitive, RectPrimitive, TextPrimitive, ViewportPrimitive,
    };
    use crate::engine::geometry::{Point, Size};
    use crate::engine::graphics::path::{FillRule, PathBuilder, StrokeStyle};
    use crate::engine::text::TextStyle;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "macon-ui-golden-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn dump_formats_numbers_and_colors() {
        let mut list = DisplayList::new();
        list.push_rect(RectPrimitive::new(
            Rect::new(Point::new(-0.0, 0.004), Size::new(10.0, 2.5)),
            Color::new(1.0, 0.0, 0.5, 1.0),
        ));
        assert_eq!(
            dump_display_list(&list),
            "rect 0.00,0.00 10.00x2.50 fill=#FF0080FF r=0.00 border=none\n"
        );
    }

    #[test]
    fn dump_prints_every_span_and_nan_color() {
        use crate::engine::text::Span;
        let mut list = DisplayList::new();
        list.push_text(
            TextPrimitive::new(
                Point::new(0.0, 0.0),
                "héllo",
                Color::BLACK,
                TextStyle::new(12.0),
            )
            .with_spans(vec![
                Span::new(0..1).with_color(Color::new(1.0, 0.0, 0.0, 1.0)),
                Span::new(3..5).with_size(20.0),
            ])
            .expect("span hợp lệ"),
        );
        list.push_rect(RectPrimitive::new(
            Rect::new(Point::new(0.0, 0.0), Size::new(1.0, 1.0)),
            Color::new(f32::NAN, 0.0, 0.0, 1.0),
        ));
        assert_eq!(
            dump_display_list(&list),
            "text 0.00,0.00 \"héllo\" size=12.00 family=SansSerif max_w=- color=#000000FF spans=2\n  \
             span 0..1 size=- color=#FF0000FF\n  \
             span 3..5 size=20.00 color=-\n\
             rect 0.00,0.00 1.00x1.00 fill=nan r=0.00 border=none\n"
        );
    }

    #[test]
    fn dump_nests_clip_and_viewport_with_two_spaces() {
        let mut inner = DisplayList::new();
        inner.push_text(TextPrimitive::new(
            Point::new(1.0, 2.0),
            "a\"b",
            Color::BLACK,
            TextStyle::new(14.0).with_max_width(50.0),
        ));
        let mut list = DisplayList::new();
        let clip = ClipGroup::new(
            ClipShape::Rect(Rect::new(Point::new(0.0, 0.0), Size::new(5.0, 5.0))),
            inner,
        )
        .expect("clip hợp lệ");
        list.push_clip(clip);
        list.push_viewport(ViewportPrimitive::new(
            Rect::new(Point::new(0.0, 0.0), Size::new(4.0, 4.0)),
            Color::WHITE,
            DisplayList::new(),
        ));
        let want = "clip 0.00,0.00 5.00x5.00\n  \
                    text 1.00,2.00 \"a\\\"b\" size=14.00 family=SansSerif max_w=50.00 color=#000000FF spans=0\n\
                    viewport 0.00,0.00 4.00x4.00 bg=#FFFFFFFF\n";
        assert_eq!(dump_display_list(&list), want);
    }

    #[test]
    fn dump_prints_path_offset_style_and_colour() {
        let mut builder = PathBuilder::new();
        builder
            .move_to(Point::new(0.0, 0.0))
            .line_to(Point::new(4.0, 4.0));
        let path = builder.finish().expect("path hợp lệ");
        let stroke = StrokeStyle::new(2.0).expect("nét");
        let mut list = DisplayList::new();
        list.push_path(
            PathPrimitive::stroke(path.clone(), stroke, Color::BLACK)
                .with_offset(Point::new(1.0, 2.0)),
        );
        list.push_path(PathPrimitive::fill(path, FillRule::NonZero, Color::WHITE));
        let want = "path 1.00,2.00 segments=2 stroke=2.00 color=#000000FF\n\
                    path 0.00,0.00 segments=2 fill=NonZero color=#FFFFFFFF\n";
        assert_eq!(dump_display_list(&list), want);
    }

    #[test]
    fn dump_prints_weight_and_style_only_when_not_default() {
        use crate::engine::text::{FontStyle, FontWeight, Span};
        let mut list = DisplayList::new();
        list.push_text(
            TextPrimitive::new(
                Point::new(0.0, 0.0),
                "abc",
                Color::BLACK,
                TextStyle::new(12.0)
                    .with_weight(FontWeight::SEMIBOLD)
                    .with_style(FontStyle::Italic),
            )
            .with_spans(vec![
                // Span đặt tường minh giá trị thường vẫn đè kiểu của cả đoạn, nên phải in.
                Span::new(0..1)
                    .with_weight(FontWeight::NORMAL)
                    .with_style(FontStyle::Normal),
                Span::new(1..2).with_style(FontStyle::Oblique),
                Span::new(2..3).with_weight(FontWeight::BOLD),
            ])
            .expect("span hợp lệ"),
        );
        list.push_text(TextPrimitive::new(
            Point::new(0.0, 0.0),
            "d",
            Color::BLACK,
            TextStyle::new(12.0)
                .with_weight(FontWeight::NORMAL)
                .with_style(FontStyle::Normal),
        ));
        assert_eq!(
            dump_display_list(&list),
            "text 0.00,0.00 \"abc\" size=12.00 family=SansSerif max_w=- color=#000000FF spans=3 \
             weight=600 style=Italic\n  \
             span 0..1 size=- color=- weight=400 style=Normal\n  \
             span 1..2 size=- color=- style=Oblique\n  \
             span 2..3 size=- color=- weight=700\n\
             text 0.00,0.00 \"d\" size=12.00 family=SansSerif max_w=- color=#000000FF spans=0\n"
        );
    }

    #[test]
    fn dump_prints_alignment_only_when_not_default() {
        let base = TextStyle::new(12.0);
        let mut list = DisplayList::new();
        for style in [
            base,
            base.with_align(TextAlign::Center),
            base.with_weight(FontWeight::BOLD)
                .with_align(TextAlign::End),
        ] {
            list.push_text(TextPrimitive::new(
                Point::new(0.0, 0.0),
                "a",
                Color::BLACK,
                style,
            ));
        }
        let line =
            "text 0.00,0.00 \"a\" size=12.00 family=SansSerif max_w=- color=#000000FF spans=0";
        assert_eq!(
            dump_display_list(&list),
            format!("{line}\n{line} align=Center\n{line} weight=700 align=End\n")
        );
    }

    #[test]
    fn golden_writes_then_compares_and_ignores_crlf() {
        let dir = temp_dir("rw");
        let path = dir.join("nested").join("a.txt");
        assert_golden_with(&path, "x\ny\n", true);
        assert_eq!(std::fs::read_to_string(&path).expect("đã ghi"), "x\ny\n");
        assert_golden_with(&path, "x\ny\n", false);
        std::fs::write(&path, "x\r\ny\r\n").expect("ghi CRLF");
        assert_golden_with(&path, "x\ny\n", false);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn golden_mismatch_panics_with_a_line_diff() {
        let dir = temp_dir("diff");
        let path = dir.join("g.txt");
        assert_golden_with(&path, "one\ntwo\n", true);
        let err =
            std::panic::catch_unwind(|| assert_golden_with(&path, "one\nTWO\nthree\n", false))
                .expect_err("phải panic khi lệch");
        let msg = err
            .downcast_ref::<String>()
            .cloned()
            .expect("thông điệp là String");
        assert!(msg.contains("   2 - two"), "{msg}");
        assert!(msg.contains("   2 + TWO"), "{msg}");
        assert!(msg.contains("   3 + three"), "{msg}");
        assert!(!msg.contains("   1 "), "dòng giống nhau không in: {msg}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn golden_missing_file_panics_and_mentions_update_variable() {
        let dir = temp_dir("missing");
        let path = dir.join("none.txt");
        let err = std::panic::catch_unwind(|| assert_golden_with(&path, "x", false))
            .expect_err("thiếu tệp phải panic");
        let msg = err.downcast_ref::<String>().cloned().unwrap_or_default();
        assert!(msg.contains(UPDATE_ENV), "{msg}");
    }
}
