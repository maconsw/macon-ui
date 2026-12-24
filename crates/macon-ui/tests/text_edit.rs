//! Test lõi soạn văn bản thuần (U8a), chạy bằng CPU, không cần font hay GPU.

use macon_ui::engine::input::{Key, Modifiers, NamedKey};
use macon_ui::engine::text_index;
use macon_ui::text_edit::{
    EditCommand, EditOutcome, Motion, Preedit, TextEditState, command_for_key,
};

fn ins(s: &mut TextEditState, text: &str) -> EditOutcome {
    s.apply(EditCommand::Insert(text.to_owned()))
}

fn mv(s: &mut TextEditState, motion: Motion, select: bool) -> EditOutcome {
    s.apply(EditCommand::Move { motion, select })
}

fn caret_at(s: &mut TextEditState, byte: usize) {
    s.apply(EditCommand::SetCaret {
        byte,
        select: false,
    });
}

// Không dựng `Modifiers` bằng literal (quy ước 2.2): engine có thể thêm trường.
#[allow(clippy::field_reassign_with_default)]
fn mods(ctrl: bool, shift: bool, alt: bool, logo: bool) -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = ctrl;
    m.shift = shift;
    m.alt = alt;
    m.logo = logo;
    m
}

// ── Khởi tạo và truy vấn ────────────────────────────────────────────────────────────────────

#[test]
fn new_places_caret_at_end_without_selection() {
    let s = TextEditState::new("abc");
    assert_eq!(s.text(), "abc");
    assert_eq!(s.caret(), 3);
    assert_eq!(s.selection(), 3..3);
    assert_eq!(s.selected_text(), "");
    assert!(s.preedit().is_none());
    assert_eq!(s.max_len(), None);
}

#[test]
fn default_is_empty() {
    let s = TextEditState::default();
    assert_eq!(s.text(), "");
    assert_eq!(s.caret(), 0);
    assert_eq!(s.display(), (String::new(), None));
}

#[test]
fn new_strips_control_characters() {
    let s = TextEditState::new("a\nb\tc\r");
    assert_eq!(s.text(), "abc");
}

// ── Grapheme ─────────────────────────────────────────────────────────────────────────────────

#[test]
fn backspace_removes_base_and_combining_mark_together() {
    let mut s = TextEditState::new("xe\u{301}");
    let out = s.apply(EditCommand::Backspace);
    assert_eq!(s.text(), "x");
    assert!(out.text_changed && out.caret_moved);
}

#[test]
fn delete_removes_base_and_combining_mark_together() {
    let mut s = TextEditState::new("e\u{301}x");
    caret_at(&mut s, 0);
    s.apply(EditCommand::Delete);
    assert_eq!(s.text(), "x");
}

#[test]
fn zwj_emoji_is_one_grapheme() {
    let family = "👩\u{200d}💻";
    assert_eq!(text_index::grapheme_count(family), 1);
    let mut s = TextEditState::new(format!("a{family}b"));
    caret_at(&mut s, 1);
    mv(&mut s, Motion::Right, false);
    assert_eq!(
        s.caret(),
        1 + family.len(),
        "một lần Right qua cả chuỗi ZWJ"
    );
    s.apply(EditCommand::Backspace);
    assert_eq!(s.text(), "ab", "một lần Backspace xoá cả chuỗi ZWJ");
}

#[test]
fn flag_is_one_grapheme() {
    let flag = "🇻🇳";
    let mut s = TextEditState::new(format!("{flag}x"));
    caret_at(&mut s, 0);
    mv(&mut s, Motion::Right, false);
    assert_eq!(s.caret(), flag.len());
    mv(&mut s, Motion::Left, false);
    assert_eq!(s.caret(), 0);
    s.apply(EditCommand::Delete);
    assert_eq!(s.text(), "x");
}

#[test]
fn left_right_stop_at_ends() {
    let mut s = TextEditState::new("ab");
    caret_at(&mut s, 0);
    let out = mv(&mut s, Motion::Left, false);
    assert_eq!(out, EditOutcome::default(), "đứng yên ở đầu chuỗi");
    mv(&mut s, Motion::End, false);
    let out = mv(&mut s, Motion::Right, false);
    assert_eq!(out, EditOutcome::default(), "đứng yên ở cuối chuỗi");
}

#[test]
fn one_huge_grapheme_is_clamped_and_walked_in_reasonable_time() {
    // Một grapheme duy nhất: chữ gốc + 20 000 dấu tổ hợp (40 001 byte). Kẹp một vị trí gần cuối từng là bậc hai.
    let text = format!("e{}", "\u{301}".repeat(20_000));
    let start = std::time::Instant::now();

    let mut s = TextEditState::new(&text);
    assert_eq!(text_index::grapheme_count(&text), 1);
    for byte in [text.len() - 1, text.len() - 2, text.len() / 2, 1] {
        caret_at(&mut s, byte);
        assert_eq!(s.caret(), 0, "byte {byte} nằm giữa grapheme nên kẹp về 0");
    }
    caret_at(&mut s, usize::MAX);
    assert_eq!(s.caret(), text.len(), "quá cuối chuỗi kẹp về cuối");
    mv(&mut s, Motion::Left, false);
    assert_eq!(s.caret(), 0);
    mv(&mut s, Motion::Right, false);
    assert_eq!(s.caret(), text.len());
    s.apply(EditCommand::Backspace);
    assert_eq!(s.text(), "", "Backspace xoá cả grapheme");

    let elapsed = start.elapsed();
    assert!(
        elapsed < std::time::Duration::from_secs(2),
        "grapheme dài quá chậm: {elapsed:?}"
    );
}

// ── Từ (tiếng Việt NFC/NFD) ──────────────────────────────────────────────────────────────────

const VI_NFC: &str = "Tiếng Việt có dấu";
const VI_NFD: &str = "Tie\u{302}\u{301}ng Vie\u{323}\u{302}t co\u{301} da\u{302}u\u{301}";

fn word_starts(text: &str) -> Vec<usize> {
    // Đầu mỗi từ = byte sau một khoảng trắng, cộng 0.
    let mut v = vec![0];
    for (i, c) in text.char_indices() {
        if c == ' ' {
            v.push(i + 1);
        }
    }
    v
}

fn walk_words(text: &str) -> Vec<usize> {
    let mut s = TextEditState::new(text);
    caret_at(&mut s, 0);
    let mut seen = vec![s.caret()];
    // Mỗi bước phải tiến ít nhất một byte nên không quá `text.len()` bước; vượt là hồi quy (caret luân phiên).
    for _ in 0..=text.len() {
        let out = mv(&mut s, Motion::WordRight, false);
        if !out.caret_moved {
            return seen;
        }
        seen.push(s.caret());
    }
    panic!("WordRight không dừng sau {} bước: {seen:?}", text.len());
}

#[test]
fn word_right_walks_vietnamese_nfc_word_by_word() {
    let mut expected = word_starts(VI_NFC);
    expected.push(VI_NFC.len());
    assert_eq!(walk_words(VI_NFC), expected);
}

#[test]
fn word_right_walks_vietnamese_nfd_word_by_word() {
    let mut expected = word_starts(VI_NFD);
    expected.push(VI_NFD.len());
    assert_eq!(walk_words(VI_NFD), expected);
}

#[test]
fn word_left_walks_vietnamese_back_to_each_word_start() {
    for text in [VI_NFC, VI_NFD] {
        let mut s = TextEditState::new(text);
        let mut expected = word_starts(text);
        expected.reverse();
        let mut seen = Vec::new();
        // Giới hạn bước như `walk_words`: caret luân phiên thì báo lỗi thay vì treo.
        let mut stopped = false;
        for _ in 0..=text.len() {
            let out = mv(&mut s, Motion::WordLeft, false);
            if !out.caret_moved {
                stopped = true;
                break;
            }
            seen.push(s.caret());
        }
        assert!(
            stopped,
            "WordLeft không dừng sau {} bước: {seen:?}",
            text.len()
        );
        assert_eq!(seen, expected, "{text:?}");
    }
}

#[test]
fn delete_word_backward_removes_trailing_word_only() {
    let mut s = TextEditState::new("xin chào Việt");
    s.apply(EditCommand::DeleteWordBackward);
    assert_eq!(s.text(), "xin chào ");
    s.apply(EditCommand::DeleteWordBackward);
    assert_eq!(s.text(), "xin ", "bỏ qua khoảng trắng rồi xoá cả từ");
}

#[test]
fn delete_word_forward_removes_word_and_following_blank() {
    let mut s = TextEditState::new("xin chào Việt");
    caret_at(&mut s, 0);
    s.apply(EditCommand::DeleteWordForward);
    assert_eq!(s.text(), "chào Việt");
}

#[test]
fn delete_word_with_selection_removes_only_selection() {
    let mut s = TextEditState::new("abc def");
    caret_at(&mut s, 1);
    mv(&mut s, Motion::Right, true);
    s.apply(EditCommand::DeleteWordBackward);
    assert_eq!(s.text(), "ac def");
}

// ── Vùng chọn ────────────────────────────────────────────────────────────────────────────────

#[test]
fn shift_home_selects_to_start() {
    let mut s = TextEditState::new("hello");
    caret_at(&mut s, 3);
    mv(&mut s, Motion::Home, true);
    assert_eq!(s.selection(), 0..3);
    assert_eq!(s.caret(), 0);
    assert_eq!(s.selected_text(), "hel");
}

#[test]
fn shift_end_selects_to_end() {
    let mut s = TextEditState::new("hello");
    caret_at(&mut s, 2);
    mv(&mut s, Motion::End, true);
    assert_eq!(s.selection(), 2..5);
    assert_eq!(s.caret(), 5);
}

#[test]
fn typing_replaces_selection() {
    let mut s = TextEditState::new("hello");
    s.apply(EditCommand::SelectAll);
    let out = ins(&mut s, "yo");
    assert_eq!(s.text(), "yo");
    assert_eq!(s.caret(), 2);
    assert_eq!(s.selection(), 2..2);
    assert!(out.text_changed);
}

#[test]
fn plain_left_right_collapse_selection_to_edges() {
    let mut s = TextEditState::new("abcd");
    caret_at(&mut s, 1);
    mv(&mut s, Motion::Right, true);
    mv(&mut s, Motion::Right, true); // chọn 1..3, caret 3
    mv(&mut s, Motion::Left, false);
    assert_eq!((s.caret(), s.selection()), (1, 1..1), "Left về mép trái");
    caret_at(&mut s, 1);
    mv(&mut s, Motion::Right, true);
    mv(&mut s, Motion::Right, true);
    mv(&mut s, Motion::Right, false);
    assert_eq!((s.caret(), s.selection()), (3, 3..3), "Right về mép phải");
}

#[test]
fn shift_arrow_extends_and_shrinks() {
    let mut s = TextEditState::new("abc");
    caret_at(&mut s, 1);
    mv(&mut s, Motion::Right, true);
    mv(&mut s, Motion::Right, true);
    assert_eq!(s.selection(), 1..3);
    mv(&mut s, Motion::Left, true);
    assert_eq!(s.selection(), 1..2);
}

#[test]
fn select_all_then_backspace_clears() {
    let mut s = TextEditState::new("abc");
    s.apply(EditCommand::SelectAll);
    s.apply(EditCommand::Backspace);
    assert_eq!(s.text(), "");
    assert_eq!(s.caret(), 0);
}

#[test]
fn set_caret_snaps_into_grapheme_boundary_and_clamps() {
    let mut s = TextEditState::new("ae\u{301}b");
    caret_at(&mut s, 2); // giữa e và dấu tổ hợp
    assert_eq!(s.caret(), 1);
    caret_at(&mut s, 999);
    assert_eq!(s.caret(), s.text().len());
}

#[test]
fn set_caret_with_select_keeps_anchor() {
    let mut s = TextEditState::new("abcdef");
    caret_at(&mut s, 2);
    s.apply(EditCommand::SetCaret {
        byte: 5,
        select: true,
    });
    assert_eq!(s.selection(), 2..5);
    s.apply(EditCommand::SetCaret {
        byte: 0,
        select: true,
    });
    assert_eq!(s.selection(), 0..2);
}

// ── Chèn và giới hạn ─────────────────────────────────────────────────────────────────────────

#[test]
fn insert_in_the_middle_moves_caret_after_it() {
    let mut s = TextEditState::new("ac");
    caret_at(&mut s, 1);
    ins(&mut s, "b");
    assert_eq!(s.text(), "abc");
    assert_eq!(s.caret(), 2);
}

#[test]
fn insert_drops_control_characters() {
    let mut s = TextEditState::new("");
    ins(&mut s, "a\r\nb\tc");
    assert_eq!(s.text(), "abc");
    let out = ins(&mut s, "\n\r");
    assert_eq!(out, EditOutcome::default());
}

#[test]
fn max_len_counts_graphemes_not_bytes() {
    let mut s = TextEditState::new("").with_max_len(3);
    ins(&mut s, "e\u{301}👩\u{200d}💻🇻🇳xyz");
    assert_eq!(text_index::grapheme_count(s.text()), 3);
    assert_eq!(s.text(), "e\u{301}👩\u{200d}💻🇻🇳");
}

#[test]
fn max_len_truncates_existing_text_and_set_text() {
    let mut s = TextEditState::new("abcdef").with_max_len(4);
    assert_eq!(s.text(), "abcd");
    s.set_text("123456");
    assert_eq!(s.text(), "1234");
    assert_eq!(s.max_len(), Some(4));
}

#[test]
fn max_len_full_rejects_insert_but_selection_makes_room() {
    let mut s = TextEditState::new("abc").with_max_len(3);
    let out = ins(&mut s, "x");
    assert_eq!(s.text(), "abc");
    assert!(!out.text_changed);
    mv(&mut s, Motion::Left, true); // chọn "c"
    ins(&mut s, "xyz");
    assert_eq!(
        s.text(),
        "abx",
        "vùng chọn bị thay, phần chèn bị cắt còn một grapheme"
    );
}

#[test]
fn max_len_allows_combining_mark_that_merges_into_previous_grapheme() {
    let mut s = TextEditState::new("e").with_max_len(1);
    ins(&mut s, "\u{301}");
    assert_eq!(
        s.text(),
        "e\u{301}",
        "dấu tổ hợp nhập vào grapheme sẵn có nên không vượt giới hạn"
    );
}

#[test]
fn insert_before_combining_mark_puts_caret_after_merged_grapheme() {
    // Dấu tổ hợp U+0301 đứng một mình ở đầu chuỗi; chèn "e" ghép thành "é" (một grapheme).
    let mut s = TextEditState::new("\u{301}x");
    caret_at(&mut s, 0);
    let out = ins(&mut s, "e");
    assert_eq!(s.text(), "e\u{301}x");
    assert_eq!(
        s.caret(),
        "e\u{301}".len(),
        "con trỏ sau grapheme đã ghép, không lùi về trước"
    );
    assert!(out.text_changed && out.caret_moved);
    assert_eq!(s.selection(), s.caret()..s.caret());
    // Gõ tiếp thì chữ đi sau "é".
    ins(&mut s, "y");
    assert_eq!(s.text(), "e\u{301}yx");
}

#[test]
fn insert_before_combining_mark_respects_max_len() {
    let mut s = TextEditState::new("\u{301}").with_max_len(1);
    caret_at(&mut s, 0);
    ins(&mut s, "e");
    assert_eq!(
        s.text(),
        "e\u{301}",
        "ghép vào một grapheme nên vẫn vừa giới hạn"
    );
    assert_eq!(s.caret(), s.text().len());
}

#[test]
fn max_len_zero_keeps_text_empty() {
    let mut s = TextEditState::new("abc").with_max_len(0);
    assert_eq!(s.text(), "");
    ins(&mut s, "x");
    assert_eq!(s.text(), "");
}

// ── Xoá ──────────────────────────────────────────────────────────────────────────────────────

#[test]
fn backspace_and_delete_at_boundaries_do_nothing() {
    let mut s = TextEditState::new("ab");
    caret_at(&mut s, 0);
    assert_eq!(s.apply(EditCommand::Backspace), EditOutcome::default());
    mv(&mut s, Motion::End, false);
    assert_eq!(s.apply(EditCommand::Delete), EditOutcome::default());
    assert_eq!(s.text(), "ab");
}

#[test]
fn delete_removes_char_after_caret_keeps_caret() {
    let mut s = TextEditState::new("abc");
    caret_at(&mut s, 1);
    let out = s.apply(EditCommand::Delete);
    assert_eq!(s.text(), "ac");
    assert_eq!(s.caret(), 1);
    assert!(out.text_changed && !out.caret_moved);
}

#[test]
fn backspace_with_selection_deletes_selection_only() {
    let mut s = TextEditState::new("abcd");
    caret_at(&mut s, 1);
    mv(&mut s, Motion::Right, true);
    mv(&mut s, Motion::Right, true);
    s.apply(EditCommand::Backspace);
    assert_eq!(s.text(), "ad");
    assert_eq!(s.caret(), 1);
}

// ── IME ──────────────────────────────────────────────────────────────────────────────────────

fn preedit(text: &str) -> EditCommand {
    EditCommand::SetPreedit(Preedit::new(text, None))
}

#[test]
fn telex_sequence_commits_exactly_one_accented_letter() {
    let mut s = TextEditState::new("");
    let out = s.apply(preedit("a"));
    assert!(out.preedit_changed && !out.text_changed);
    assert_eq!(s.display(), ("a".to_owned(), Some(0..1)));
    s.apply(preedit("â"));
    assert_eq!(s.display(), ("â".to_owned(), Some(0..2)));
    assert_eq!(s.text(), "", "preedit chưa vào chuỗi chính");
    let out = s.apply(EditCommand::ClearPreedit);
    assert!(out.preedit_changed);
    ins(&mut s, "â");
    assert_eq!(s.text(), "â");
    assert!(s.preedit().is_none());
    assert_eq!(s.display(), ("â".to_owned(), None));
}

#[test]
fn insert_without_prior_clear_also_commits_and_drops_preedit() {
    let mut s = TextEditState::new("");
    s.apply(preedit("â"));
    let out = ins(&mut s, "â");
    assert_eq!(s.text(), "â");
    assert!(s.preedit().is_none());
    assert!(out.text_changed && out.preedit_changed);
}

#[test]
fn display_inserts_preedit_at_caret() {
    let mut s = TextEditState::new("abcd");
    caret_at(&mut s, 2);
    s.apply(preedit("ế"));
    assert_eq!(s.display(), ("abếcd".to_owned(), Some(2..5)));
    assert_eq!(s.text(), "abcd");
}

#[test]
fn preedit_with_cursor_in_the_middle_is_kept() {
    let mut s = TextEditState::new("");
    s.apply(EditCommand::SetPreedit(Preedit::new(
        "xin chào",
        Some((2, 5)),
    )));
    assert_eq!(s.preedit().map(|p| p.cursor), Some(Some((2, 5))));
    assert_eq!(s.preedit().map(|p| p.text.as_str()), Some("xin chào"));
}

#[test]
fn preedit_with_invalid_cursor_drops_cursor() {
    let mut s = TextEditState::new("");
    for bad in [(5, 2), (0, 99), (1, 2)] {
        // "ế" là 3 byte: (1, 2) nằm giữa ký tự.
        s.apply(EditCommand::SetPreedit(Preedit::new("ế", Some(bad))));
        assert_eq!(s.preedit().map(|p| p.cursor), Some(None), "{bad:?}");
    }
}

#[test]
fn empty_preedit_clears_like_clear_preedit() {
    let mut s = TextEditState::new("");
    s.apply(preedit("a"));
    let out = s.apply(preedit(""));
    assert!(out.preedit_changed);
    assert!(s.preedit().is_none());
}

#[test]
fn repeating_the_same_preedit_reports_no_change() {
    let mut s = TextEditState::new("");
    s.apply(preedit("a"));
    assert_eq!(s.apply(preedit("a")), EditOutcome::default());
    assert!(s.apply(EditCommand::ClearPreedit).preedit_changed);
    assert_eq!(s.apply(EditCommand::ClearPreedit), EditOutcome::default());
}

#[test]
fn starting_composition_keeps_selected_text_and_shows_preedit_in_its_place() {
    let mut s = TextEditState::new("abc");
    s.apply(EditCommand::SelectAll);
    let out = s.apply(preedit("x"));
    assert!(out.preedit_changed && !out.text_changed && !out.caret_moved);
    assert_eq!(s.text(), "abc", "văn bản bị thay thế chưa được xoá");
    assert_eq!(s.selection(), 0..3);
    assert_eq!(s.display(), ("x".to_owned(), Some(0..1)));
}

#[test]
fn display_replaces_only_the_selected_range_with_preedit() {
    let mut s = TextEditState::new("abcde");
    caret_at(&mut s, 4);
    mv(&mut s, Motion::Left, true);
    mv(&mut s, Motion::Left, true);
    mv(&mut s, Motion::Left, true); // chọn ngược "bcd": neo ở 4, con trỏ ở 1
    assert_eq!(s.selection(), 1..4);
    s.apply(preedit("XY"));
    assert_eq!(s.display(), ("aXYe".to_owned(), Some(1..3)));
    assert_eq!(s.text(), "abcde");
    assert_eq!((s.caret(), s.selection()), (1, 1..4));
}

#[test]
fn cancelling_composition_restores_selection_and_text() {
    let cancels: [(&str, EditCommand); 2] = [
        ("ClearPreedit", EditCommand::ClearPreedit),
        ("SetPreedit rỗng", preedit("")),
    ];
    for (name, cancel) in cancels {
        let mut s = TextEditState::new("abc");
        s.apply(EditCommand::SelectAll);
        s.apply(preedit("x"));
        s.apply(preedit("xy"));
        let out = s.apply(cancel);
        assert!(out.preedit_changed, "{name}");
        assert!(!out.text_changed && !out.caret_moved, "{name}");
        assert_eq!(s.text(), "abc", "{name}");
        assert_eq!(s.selection(), 0..3, "{name}");
        assert!(s.preedit().is_none(), "{name}");
        assert_eq!(s.display(), ("abc".to_owned(), None), "{name}");
    }
}

#[test]
fn cancelling_composition_keeps_backward_selection_direction() {
    let mut s = TextEditState::new("abcde");
    caret_at(&mut s, 4);
    mv(&mut s, Motion::Left, true);
    mv(&mut s, Motion::Left, true); // neo ở 4, con trỏ ở 2
    s.apply(preedit("x"));
    s.apply(EditCommand::ClearPreedit);
    assert_eq!((s.caret(), s.selection(), s.text()), (2, 2..4, "abcde"));
}

#[test]
fn navigation_during_composition_cancels_it_without_losing_the_selected_text() {
    let mut s = TextEditState::new("abc");
    s.apply(EditCommand::SelectAll);
    s.apply(preedit("x"));
    mv(&mut s, Motion::Left, false);
    assert_eq!(s.text(), "abc");
    assert!(s.preedit().is_none());
    assert_eq!(s.selection(), 0..0, "Trái thu vùng chọn về mép đầu");
}

#[test]
fn backspace_during_composition_cancels_it_then_deletes_the_selected_text() {
    // Lệnh khác huỷ preedit rồi mới chạy: chữ đang chọn (vẫn nằm trong chuỗi chính) bị xoá bởi Backspace.
    let mut s = TextEditState::new("abc");
    s.apply(EditCommand::SelectAll);
    s.apply(preedit("x"));
    assert_eq!(s.text(), "abc", "đang soạn thì chuỗi chính còn nguyên");
    let out = s.apply(EditCommand::Backspace);
    assert!(out.text_changed && out.preedit_changed);
    assert_eq!(s.text(), "");
    assert!(s.preedit().is_none());
    assert_eq!((s.caret(), s.selection()), (0, 0..0));
}

#[test]
fn backspace_during_composition_without_selection_deletes_previous_grapheme() {
    let mut s = TextEditState::new("abc");
    s.apply(preedit("x"));
    s.apply(EditCommand::Backspace);
    assert_eq!(s.text(), "ab");
    assert!(s.preedit().is_none());
}

#[test]
fn move_during_composition_cancels_it_then_moves_from_the_restored_selection() {
    let mut s = TextEditState::new("abcde");
    caret_at(&mut s, 4);
    mv(&mut s, Motion::Left, true);
    mv(&mut s, Motion::Left, true); // neo ở 4, con trỏ ở 2
    s.apply(preedit("x"));
    let out = mv(&mut s, Motion::Right, false);
    assert!(out.caret_moved && out.preedit_changed && !out.text_changed);
    assert_eq!(s.text(), "abcde");
    assert!(s.preedit().is_none());
    assert_eq!(
        (s.caret(), s.selection()),
        (4, 4..4),
        "Phải thu vùng chọn về mép cuối"
    );
}

#[test]
fn committing_composition_replaces_the_selection() {
    let mut s = TextEditState::new("abc");
    s.apply(EditCommand::SelectAll);
    s.apply(preedit("x"));
    s.apply(preedit("xy"));
    let out = ins(&mut s, "xy");
    assert_eq!(s.text(), "xy");
    assert_eq!((s.caret(), s.selection()), (2, 2..2));
    assert!(s.preedit().is_none());
    assert!(out.text_changed && out.preedit_changed);
    assert_eq!(s.display(), ("xy".to_owned(), None));
}

#[test]
fn committing_composition_replaces_only_the_selected_middle() {
    let mut s = TextEditState::new("abcde");
    caret_at(&mut s, 1);
    mv(&mut s, Motion::Right, true);
    mv(&mut s, Motion::Right, true); // chọn "bc"
    s.apply(preedit("X"));
    ins(&mut s, "X");
    assert_eq!(s.text(), "aXde");
    assert_eq!(s.caret(), 2);
}

#[test]
fn composing_with_selection_keeps_max_len_check_at_commit() {
    let mut s = TextEditState::new("abc").with_max_len(3);
    s.apply(EditCommand::SelectAll);
    s.apply(preedit("wxyz"));
    assert_eq!(s.text(), "abc");
    ins(&mut s, "wxyz");
    assert_eq!(s.text(), "wxy", "chốt vẫn bị cắt theo max_len");
}

#[test]
fn navigation_cancels_preedit_so_state_cannot_get_stuck() {
    let mut s = TextEditState::new("ab");
    s.apply(preedit("x"));
    let out = mv(&mut s, Motion::Left, false);
    assert!(out.preedit_changed);
    assert!(s.preedit().is_none());
    assert_eq!(s.caret(), 1);
}

#[test]
fn preedit_ignores_control_characters() {
    let mut s = TextEditState::new("");
    s.apply(preedit("a\nb"));
    assert_eq!(s.display().0, "ab");
    s.apply(preedit("\n"));
    assert!(
        s.preedit().is_none(),
        "chỉ còn ký tự điều khiển thì coi như rỗng"
    );
}

#[test]
fn preedit_cursor_is_remapped_after_stripping_controls() {
    let mut s = TextEditState::new("");
    // "a\nbc" với khoảng (2, 3) chỉ ký tự "b"; sau khi lọc "\n" thành "abc" thì khoảng là (1, 2).
    s.apply(EditCommand::SetPreedit(Preedit::new("a\nbc", Some((2, 3)))));
    let preedit = s.preedit().expect("preedit");
    assert_eq!(preedit.text, "abc");
    assert_eq!(preedit.cursor, Some((1, 2)));
    // Khoảng bao cả ký tự điều khiển co lại cho khớp.
    s.apply(EditCommand::SetPreedit(Preedit::new(
        "a\nb\tc",
        Some((0, 5)),
    )));
    assert_eq!(s.preedit().expect("preedit").cursor, Some((0, 3)));
    // Khoảng đứng ngay sau ký tự điều khiển bị lọc ở cuối chuỗi.
    s.apply(EditCommand::SetPreedit(Preedit::new("ab\n", Some((3, 3)))));
    assert_eq!(s.preedit().expect("preedit").cursor, Some((2, 2)));
    // Ký tự nhiều byte: "é" 2 byte, khoảng (3, 5) chỉ "x" sau khi bỏ "\n".
    s.apply(EditCommand::SetPreedit(Preedit::new("é\nx", Some((3, 4)))));
    let preedit = s.preedit().expect("preedit");
    assert_eq!(preedit.text, "éx");
    assert_eq!(preedit.cursor, Some((2, 3)));
}

#[test]
fn preedit_invalid_cursor_stays_dropped_after_stripping_controls() {
    let mut s = TextEditState::new("");
    // Đảo ngược, quá dài, và rơi giữa ký tự "é" (2 byte): đều bị bỏ, dù chuỗi có ký tự điều khiển.
    for (text, cursor) in [("a\nbc", (3, 2)), ("a\nbc", (0, 99)), ("é\nx", (1, 2))] {
        s.apply(EditCommand::SetPreedit(Preedit::new(text, Some(cursor))));
        assert_eq!(
            s.preedit().expect("preedit").cursor,
            None,
            "{text:?} {cursor:?}"
        );
    }
}

// ── set_text ─────────────────────────────────────────────────────────────────────────────────

#[test]
fn set_text_shorter_clamps_caret_and_anchor() {
    let mut s = TextEditState::new("abcdef");
    s.apply(EditCommand::SelectAll);
    s.set_text("ab");
    assert_eq!(s.text(), "ab");
    assert_eq!(s.caret(), 2);
    assert_eq!(s.selection(), 0..2);
}

#[test]
fn set_text_snaps_caret_out_of_the_middle_of_a_grapheme() {
    let mut s = TextEditState::new("abcdef");
    caret_at(&mut s, 2); // giữa "ab" và "c"
    s.set_text("ae\u{301}"); // byte 2 nằm giữa e và dấu tổ hợp
    assert_eq!(s.caret(), 1);
}

#[test]
fn set_text_with_same_value_changes_nothing() {
    let mut s = TextEditState::new("abc");
    caret_at(&mut s, 1);
    s.apply(preedit("ế"));
    let before = s.clone();
    s.set_text("abc");
    assert_eq!(
        s, before,
        "phản chiếu on_change không được phá caret hay phiên IME"
    );
}

#[test]
fn set_text_with_new_value_keeps_preedit() {
    let mut s = TextEditState::new("abc");
    s.apply(preedit("ế"));
    s.set_text("xyz");
    assert_eq!(s.text(), "xyz");
    assert!(s.preedit().is_some());
}

#[test]
fn set_text_strips_controls() {
    let mut s = TextEditState::new("");
    s.set_text("a\nb");
    assert_eq!(s.text(), "ab");
}

// ── command_for_key ──────────────────────────────────────────────────────────────────────────

fn named(k: NamedKey) -> Key {
    Key::Named(k)
}

fn ch(c: &str) -> Key {
    Key::Character(c.to_owned())
}

fn mvc(motion: Motion, select: bool) -> Option<EditCommand> {
    Some(EditCommand::Move { motion, select })
}

#[test]
fn command_for_key_table() {
    let none = Modifiers::default();
    let ctrl = mods(true, false, false, false);
    let shift = mods(false, true, false, false);
    let ctrl_shift = mods(true, true, false, false);
    let alt = mods(false, false, true, false);
    let altgr = mods(true, false, true, false);
    let logo = mods(false, false, false, true);

    let table: Vec<(Key, Modifiers, Option<EditCommand>)> = vec![
        (
            named(NamedKey::Backspace),
            none,
            Some(EditCommand::Backspace),
        ),
        (
            named(NamedKey::Backspace),
            shift,
            Some(EditCommand::Backspace),
        ),
        (
            named(NamedKey::Backspace),
            ctrl,
            Some(EditCommand::DeleteWordBackward),
        ),
        (named(NamedKey::Delete), none, Some(EditCommand::Delete)),
        (
            named(NamedKey::Delete),
            ctrl,
            Some(EditCommand::DeleteWordForward),
        ),
        (named(NamedKey::Delete), shift, None),
        (named(NamedKey::ArrowLeft), none, mvc(Motion::Left, false)),
        (named(NamedKey::ArrowRight), none, mvc(Motion::Right, false)),
        (named(NamedKey::ArrowLeft), shift, mvc(Motion::Left, true)),
        (named(NamedKey::ArrowRight), shift, mvc(Motion::Right, true)),
        (
            named(NamedKey::ArrowLeft),
            ctrl,
            mvc(Motion::WordLeft, false),
        ),
        (
            named(NamedKey::ArrowRight),
            ctrl,
            mvc(Motion::WordRight, false),
        ),
        (
            named(NamedKey::ArrowLeft),
            ctrl_shift,
            mvc(Motion::WordLeft, true),
        ),
        (
            named(NamedKey::ArrowRight),
            ctrl_shift,
            mvc(Motion::WordRight, true),
        ),
        (named(NamedKey::Home), none, mvc(Motion::Home, false)),
        (named(NamedKey::End), none, mvc(Motion::End, false)),
        (named(NamedKey::Home), shift, mvc(Motion::Home, true)),
        (named(NamedKey::End), shift, mvc(Motion::End, true)),
        (named(NamedKey::Home), ctrl, mvc(Motion::Home, false)),
        (named(NamedKey::End), ctrl_shift, mvc(Motion::End, true)),
        (ch("a"), ctrl, Some(EditCommand::SelectAll)),
        (ch("A"), ctrl, Some(EditCommand::SelectAll)),
        (ch("a"), ctrl_shift, None),
        (ch("a"), none, None),
        (ch("z"), ctrl, Some(EditCommand::Undo)),
        (ch("Z"), ctrl, Some(EditCommand::Undo)),
        (ch("y"), ctrl, Some(EditCommand::Redo)),
        (ch("Z"), ctrl_shift, Some(EditCommand::Redo)),
        (ch("y"), ctrl_shift, None),
        (ch("z"), none, None),
        (ch("z"), alt, None),
        (ch("z"), altgr, None),
        (ch("c"), ctrl, None),
        (ch("v"), ctrl, None),
        (ch("€"), altgr, None),
        (ch("a"), altgr, None),
        (named(NamedKey::ArrowLeft), alt, None),
        (named(NamedKey::Backspace), alt, None),
        (named(NamedKey::ArrowLeft), logo, None),
        (ch("a"), logo, None),
        (named(NamedKey::ArrowUp), none, None),
        (named(NamedKey::ArrowDown), none, None),
        (named(NamedKey::Enter), none, None),
        (named(NamedKey::Tab), none, None),
        (named(NamedKey::Escape), none, None),
        (named(NamedKey::Space), none, None),
        (named(NamedKey::PageUp), none, None),
        (named(NamedKey::F6), none, None),
        (Key::Unidentified, none, None),
        (Key::Unidentified, ctrl, None),
    ];
    assert!(table.len() >= 20);
    for (key, m, expected) in table {
        assert_eq!(command_for_key(&key, m), expected, "{key:?} + {m:?}");
    }
}

#[test]
fn key_commands_drive_the_state_end_to_end() {
    let ctrl = mods(true, false, false, false);
    let shift = mods(false, true, false, false);
    let mut s = TextEditState::new("xin chào");
    let run = |s: &mut TextEditState, key: Key, m: Modifiers| {
        let cmd = command_for_key(&key, m).expect("phím phải ra lệnh");
        s.apply(cmd)
    };
    run(&mut s, named(NamedKey::ArrowLeft), ctrl);
    assert_eq!(s.caret(), "xin ".len());
    run(&mut s, named(NamedKey::End), shift);
    assert_eq!(s.selected_text(), "chào");
    run(&mut s, ch("a"), ctrl);
    assert_eq!(s.selected_text(), "xin chào");
    run(&mut s, named(NamedKey::Backspace), none());
    assert_eq!(s.text(), "");
}

fn none() -> Modifiers {
    Modifiers::default()
}

// ── Bất biến (ngẫu nhiên xác định) ───────────────────────────────────────────────────────────

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % n
    }
}

/// Ngắt bắt buộc của UAX #14 (lớp BK, CR, LF, NL), liệt kê tay (oracle độc lập với mã).
const MANDATORY_BREAKS: [char; 7] = [
    '\u{a}', '\u{b}', '\u{c}', '\u{d}', '\u{85}', '\u{2028}', '\u{2029}',
];

/// `s` là chữ một dòng: không ký tự điều khiển, không ngắt bắt buộc.
fn single_line(s: &str) -> bool {
    !s.chars()
        .any(|c| c.is_control() || MANDATORY_BREAKS.contains(&c))
}

#[test]
fn random_commands_keep_invariants() {
    const PIECES: [&str; 14] = [
        "a",
        "ế",
        "e\u{301}",
        "👩\u{200d}💻",
        "🇻🇳",
        " ",
        "xin chào",
        "\u{301}",
        "漢字",
        // Codex u8b-r9 #2: ngắt dòng/đoạn (UAX #14 BK, CR, LF, NL) trong chữ chèn và preedit.
        "a\u{2028}b",
        "\u{2029}",
        "\r\n",
        "x\u{85}y",
        "\u{b}\u{c}",
    ];
    for (seed, max) in [
        (1u64, None),
        (2, Some(5usize)),
        (3, Some(1)),
        (4, None),
        (5, Some(12)),
    ] {
        let mut rng = Lcg(seed);
        let mut s = TextEditState::new("Việt Nam");
        if let Some(m) = max {
            s = s.with_max_len(m);
        }
        for _ in 0..600 {
            let motion = [
                Motion::Left,
                Motion::Right,
                Motion::WordLeft,
                Motion::WordRight,
                Motion::Home,
                Motion::End,
            ][rng.next(6) as usize];
            let cmd = match rng.next(11) {
                0 => EditCommand::Insert(PIECES[rng.next(PIECES.len() as u64) as usize].to_owned()),
                1 => EditCommand::Backspace,
                2 => EditCommand::Delete,
                3 => EditCommand::DeleteWordBackward,
                4 => EditCommand::DeleteWordForward,
                5 | 6 => EditCommand::Move {
                    motion,
                    select: rng.next(2) == 0,
                },
                7 => EditCommand::SelectAll,
                8 => EditCommand::SetCaret {
                    byte: rng.next(40) as usize,
                    select: rng.next(2) == 0,
                },
                9 => EditCommand::SetPreedit(Preedit::new(
                    PIECES[rng.next(PIECES.len() as u64) as usize],
                    Some((rng.next(4) as usize, rng.next(8) as usize)),
                )),
                _ => EditCommand::ClearPreedit,
            };
            let before = (s.text().to_owned(), s.caret(), s.selection());
            s.apply(cmd.clone());
            if matches!(cmd, EditCommand::SetPreedit(_) | EditCommand::ClearPreedit) {
                // Soạn và huỷ không bao giờ đụng tới chuỗi chính hay vùng chọn: chỉ `Insert` mới chốt.
                assert_eq!(
                    (s.text().to_owned(), s.caret(), s.selection()),
                    before,
                    "{cmd:?}"
                );
            }
            let t = s.text();
            let sel = s.selection();
            assert!(
                text_index::check_grapheme_boundary(t, s.caret()).is_ok(),
                "caret sai sau {cmd:?}: {t:?}"
            );
            assert!(
                text_index::check_grapheme_boundary(t, sel.start).is_ok(),
                "{cmd:?}"
            );
            assert!(
                text_index::check_grapheme_boundary(t, sel.end).is_ok(),
                "{cmd:?}"
            );
            assert!(single_line(t), "{cmd:?}: {t:?}");
            assert!(single_line(&s.display().0), "{cmd:?}: hiển thị");
            if let Some(p) = s.preedit() {
                assert!(single_line(&p.text), "{cmd:?}: preedit");
            }
            if let Some(m) = max {
                assert!(
                    text_index::grapheme_count(t) <= m,
                    "vượt max_len sau {cmd:?}: {t:?}"
                );
            }
            let (shown, range) = s.display();
            match (s.preedit(), range) {
                (Some(p), Some(r)) => {
                    assert_eq!(&shown[r.clone()], p.text, "{cmd:?}");
                    // Preedit thay vùng chọn (nếu có) tại chỗ; văn bản chính không bị đụng tới khi đang soạn.
                    assert_eq!(r.start, sel.start, "{cmd:?}");
                    assert_eq!(&shown[..r.start], &t[..sel.start], "{cmd:?}");
                    assert_eq!(&shown[r.end..], &t[sel.end..], "{cmd:?}");
                }
                (None, None) => assert_eq!(shown, t),
                other => panic!("preedit và khoảng không khớp: {other:?}"),
            }
        }
    }
}
