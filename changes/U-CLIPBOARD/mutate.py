"""Chạy các đột biến của U-CLIPBOARD: mỗi đột biến sửa mã sản phẩm, chạy bộ test, rồi trả tệp về như cũ.

Chạy ở gốc repo, trên một BẢN SAO bỏ đi (tiến trình bị giết giữa chừng thì tệp còn bản đột biến):

    python3 changes/U-CLIPBOARD/mutate.py --check     # chỉ kiểm mọi đoạn mã cần thay còn đúng một chỗ, không chạy cargo
    python3 changes/U-CLIPBOARD/mutate.py [tên...]    # chạy tất cả, hay chỉ các đột biến nêu tên

Mỗi lượt có hai bước: biên dịch (`--no-run`), rồi chạy test. Mỗi đột biến in một dòng với một trong bốn kết luận:
- `BỊ BẮT`: mỗi target in đúng một tổng kết hợp lệ (`test result: ok.` hay `test result: FAILED.`), ít nhất một tổng kết
  `FAILED`, mã thoát khác 0, và có ít nhất một test đỏ có tên (`test <tên> ... FAILED`); kèm tên các test đỏ.
- `SỐNG`: biên dịch được, mã thoát 0, cả hai target báo `test result: ok`, không test đỏ.
- `KHÔNG BIÊN DỊCH`: bước biên dịch trả mã khác 0 (không tính là bị bắt).
- `LỖI HẠ TẦNG`: quá thời gian, không chạy được lệnh, số tổng kết khác số target (tiến trình test chết, target thiếu kết quả,
  kể cả khi target khác có test đỏ có tên), hay bước test trả mã khác 0 mà không có test đỏ có tên: không tính là bị bắt,
  không tính là sống, phải chạy lại.
Mã thoát 0 khi bản gốc xanh và mọi đột biến `BỊ BẮT`.

    python3 changes/U-CLIPBOARD/test_mutate.py        # tự kiểm phần phân loại bằng dữ liệu giả, không chạy cargo
"""

import re
import subprocess
import sys
from pathlib import Path

SRC = Path("crates/macon-ui/src")
TEST = [
    "cargo", "test", "--locked", "-p", "macon-ui", "--no-fail-fast",
    "--lib", "--test", "clipboard",
]  # fmt: skip
BUILD = TEST + ["--no-run"]
# Số target của `TEST`: `--lib` và một `--test`; mỗi target in đúng một dòng `test result:`.
TARGETS = 2
TIMEOUT = 900

CAUGHT, ALIVE, NO_BUILD, INFRA = "BỊ BẮT", "SỐNG", "KHÔNG BIÊN DỊCH", "LỖI HẠ TẦNG"

INPUT = "widgets/text_input.rs"
# Dán: câu trả lời qua cổng rồi `respond` của ô (`UiApp::clipboard_answer`).
GATE = """                    if let Some((id, event)) = self.answer_gate(&target, text.clone()) {
                        self.respond_text(&id, event, host);
                    }
"""
# Dán ghi thẳng state của ô (`TextEditState::new`: không `max_len`, không `on_change`), vẫn qua cổng.
RAW = """                    if let Some((id, _)) = self.answer_gate(&target, text.clone())
                        && let Some(old) = self.runtime.state(&id).and_then(|s| s.edit.clone())
                    {
                        let raw = format!("{}{}", old.text(), text);
                        self.runtime.set_edit(&id, Some(crate::text_edit::TextEditState::new(raw)));
                    }
"""
# Bỏ cả cổng lúc giao (`UiApp::answer_gate`): ô đã xin luôn nhận, dù dán hay xác nhận cắt.
OPEN_GATE = """        dispatch::text_input_event(&self.index, &self.runtime, &self.input, &input)
    }
"""
NO_GATE = """        let CanvasInput::Keyboard { event: PlatformEvent::TextInput(text), .. } = input else { unreachable!() };
        Some((target.id.clone(), TextEvent::Commit(text)))
    }
"""
# Cắt (`UiApp::cut`): ghi bị từ chối thì dừng.
WRITE = """        if host.set_clipboard_text(text.clone()).is_err() {
            return;
        }
"""
# Xoá ngay khi gửi lệnh ghi, kể cả khi ghi bị từ chối; không đợi xác nhận.
DELETE_NOW = """        let _ = host.set_clipboard_text(text.clone());
        self.respond_text(id, TextEvent::CutAccepted, host);
        if true {
            return;
        }
"""
ASK_BACK = """        host.request_clipboard_text();
    }

    /// Câu trả lời của lần đọc xác nhận"""
UNCHANGED = """                edit.preedit().is_none()
                    && edit.selection() == selection
                    && edit.selected_text() == written
"""
NOT_ANSWERING = """        if self.answering {
            return None;
        }
"""
# Cổng lúc giao (`UiApp::answer_gate`): đời ô đã xin phải còn sống (uclip-fix2).
SAME_LIFE = """        if self.runtime.generation(&target.id) != Some(target.generation) {
            return None;
        }
"""
# Xác nhận cắt (`UiApp::confirm_cut`): đầu phép so chuỗi đọc lại.
COMPARE = "        let confirmed = match answer {\n"
# `UiApp::post`: mở một sự kiện mới của hàng chờ.
POST_EVENT = "        self.clipboard.begin_event(false);\n"

# tên: (luật và mô tả, [(tệp, đoạn cũ, đoạn mới)])
MUTANTS = {
    "C1": ("L1 cắt xoá ngay khi gửi lệnh ghi, kể cả khi ghi bị từ chối", [
        ("app.rs", WRITE, DELETE_NOW),
    ]),
    "C2": ("L2 dán ghi thẳng state của ô, bỏ max_len và on_change", [
        ("app.rs", GATE, RAW),
    ]),
    "C3": ("L3 bỏ điều kiện ô vẫn đang focus lúc giao", [
        ("app.rs", "            focused_only: true,\n", "            focused_only: false,\n"),
    ]),
    "C4": ("L3 bỏ cả cổng lúc giao (focus, vô hiệu, phạm vi)", [
        ("app.rs", OPEN_GATE, NO_GATE),
    ]),
    "C5": ("L4 Debug của FakeHost in nội dung clipboard", [
        ("testing/host.rs", "&self.clipboard.text.as_ref().map(String::len),", "&self.clipboard.text,"),
    ]),
    "C6": ("L4 Debug của yêu cầu clipboard in nội dung", [
        (INPUT, 'f.debug_struct("Copy").field("bytes", &text.len())', 'f.debug_struct("Copy").field("bytes", text)'),
    ]),
    "C7": ("IME: phím clipboard chạy cả khi đang có preedit", [
        (INPUT, "    if edit.preedit().is_some() {\n", "    if false && edit.preedit().is_some() {\n"),
    ]),
    "C8": ("Shift+Delete không phải cắt", [
        ("text_edit.rs", "(Key::Named(NamedKey::Delete), false, true) => Some(ClipboardKey::Cut),", "(Key::Named(NamedKey::Delete), false, true) => None,"),
    ]),
    "C9": ("câu trả lời của ô vẫn tới app", [
        ("app.rs", "if app_asked {", "if true {"),
    ]),
    "C10": ("L5 hàng chờ chỉ giữ một mục", [
        ("app.rs", "const MAX_CLIPBOARD_WAITS: usize = 8;", "const MAX_CLIPBOARD_WAITS: usize = 1;"),
    ]),
    "C11": ("ô nhiều dòng bỏ qua phím clipboard", [
        ("widgets/text_area.rs", "if let Some(action) = clipboard_key(&key, modifiers) {", "if let Some(action) = clipboard_key(&key, modifiers).filter(|_| false) {"),
    ]),
    "C12": ("Context không chuyển yêu cầu đọc cho engine", [
        ("host.rs", "        Context::request_clipboard_text(self);\n", ""),
    ]),
    "C13": ("L1 cắt xoá ngay khi ghi Ok, không đợi xác nhận", [
        ("app.rs", ASK_BACK, ASK_BACK.replace("text();\n", "text();\n        self.respond_text(id, TextEvent::CutAccepted, host);\n", 1)),
    ]),
    "C14": ("L1 bỏ so khớp chuỗi đọc lại với chuỗi đã ghi", [
        ("app.rs", "Ok(read) => *read == written,", "Ok(_) => true,"),
    ]),
    "C15": ("L1 xoá khi lần đọc xác nhận lỗi", [
        ("app.rs", "Err(_) => false,", "Err(_) => true,"),
    ]),
    "C16": ("L1 + L3 bỏ cổng ô lúc xác nhận cắt", [
        ("app.rs", "if !confirmed || self.answer_gate(&life, String::new()).is_none() {", "if !confirmed {"),
    ]),
    "C17": ("L1 bỏ điều kiện vùng chọn chưa đổi lúc xác nhận cắt", [
        ("app.rs", UNCHANGED, "                true\n"),
    ]),
    "C18": ("L5 hàng đầy: bỏ mục cũ mà không bỏ câu trả lời của nó", [
        ("app.rs", "                self.dropped += 1;\n", ""),
    ]),
    "C19": ("L5 mỗi lần xin một mục, không gộp theo sự kiện", [
        ("app.rs", ".is_none_or(|wait| wait.event != self.event)", ".is_none_or(|_| true)"),
    ]),
    "C20": ("L5 chờ cả lần xin trong lúc xử lý ClipboardText", [
        ("app.rs", NOT_ANSWERING, ""),
    ]),
    # uclip-fix2 (Codex uclip-r2): thứ tự ghi trước, đọc sau của cắt; đích là đời ô; đổi host; ranh giới của `post`.
    "C21": ("L1 đọc trước khi ghi: cắt xin đọc ở sự kiện phím, ghi khi câu trả lời tới", [
        ("app.rs", WRITE, ""),
        ("app.rs", COMPARE, "        let _ = host.set_clipboard_text(written.clone());\n" + COMPARE),
    ]),
    "C22": ("L1 bỏ riêng lần ghi của cắt (vẫn xin đọc lại)", [
        ("app.rs", WRITE, ""),
    ]),
    "C23": ("đích dán không kiểm đời ô (ô mới cùng id nhận)", [
        ("app.rs", "self.answer_gate(&target, text.clone())", "self.answer_gate(&self.runtime.life(&target.id).unwrap_or(target.clone()), text.clone())"),
    ]),
    "C24": ("L1 xác nhận cắt không kiểm đời ô (ô mới cùng id bị xoá)", [
        ("app.rs", "self.answer_gate(&life, String::new())", "self.answer_gate(&self.runtime.life(&life.id).unwrap_or(life.clone()), String::new())"),
    ]),
    "C25": ("cổng lúc giao bỏ kiểm đời ô (cả dán và cắt)", [
        ("app.rs", SAME_LIFE, ""),
    ]),
    "C26": ("đổi host giữ các mục chờ của host cũ", [
        ("app.rs", "        self.queue.clear();\n", ""),
    ]),
    "C27": ("đổi host giữ số câu phải bỏ của host cũ", [
        ("app.rs", "        self.dropped = 0;\n", ""),
    ]),
    "C28": ("post thuộc sự kiện của lần handle trước", [
        ("app.rs", POST_EVENT, ""),
    ]),
    "C29": ("post thừa hưởng cờ đang trả lời của lần handle trước", [
        ("app.rs", POST_EVENT, POST_EVENT.replace("(false)", "(self.clipboard.answering)")),
    ]),
}  # fmt: skip


def with_mutant(files, action):
    """Ghi bản đột biến `files` ({đường dẫn: nội dung}), chạy `action()`, rồi trả mọi tệp về **đúng từng byte** như trước
    (kể cả CRLF), dù `action` xong hay ném lỗi (Codex uclip-r2)."""
    before = {path: path.read_bytes() for path in files}
    try:
        for path, text in files.items():
            path.write_text(text, encoding="utf-8", newline="\n")
        return action()
    finally:
        for path, data in before.items():
            path.write_bytes(data)


def edited(edits):
    """Nội dung mới của từng tệp; dừng nếu một đoạn cũ không có đúng một chỗ."""
    out = {}
    for name, old, new in edits:
        path = SRC / name
        text = out.get(path) or path.read_text(encoding="utf-8")
        found = text.count(old)
        if found != 1:
            raise SystemExit(f"{name}: {found} chỗ khớp, cần 1: {old[:90]!r}")
        out[path] = text.replace(old, new)
    return out


def call(cmd, timeout=TIMEOUT):
    """(mã thoát, log) của `cmd`. Mã thoát `None` khi quá thời gian hay không chạy được; khi đó log là lý do."""
    try:
        done = subprocess.run(
            cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout
        )  # fmt: skip
    except subprocess.TimeoutExpired:
        return None, f"quá {timeout} giây"
    except OSError as e:
        return None, f"không chạy được: {e}"
    return done.returncode, done.stdout + done.stderr


def errors(log, limit=3):
    return re.findall(r"^error.*", log, re.M)[:limit]


def judge_build(build):
    """Kết luận của bước biên dịch: `None` khi biên dịch được, không thì (kết luận, chi tiết)."""
    code, log = build
    if code is None:
        return INFRA, [f"biên dịch: {log}"]
    if code != 0:
        return NO_BUILD, errors(log) or [f"biên dịch: mã thoát {code}"]
    return None


def judge_tests(tests):
    """(kết luận, chi tiết) của bước chạy test, sau khi bước biên dịch đã qua."""
    code, log = tests
    if code is None:
        return INFRA, [f"test: {log}"]
    failed = sorted(set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. FAILED", log, re.M)))
    results = re.findall(r"^test result: (\w+)\.", log, re.M)
    # Codex uclip-r1: đủ tổng kết hợp lệ (mỗi target đúng một) TRƯỚC mọi kết luận; target chết hay thiếu tổng kết thì lượt
    # không hợp lệ, kể cả khi target khác có test đỏ có tên.
    if len(results) != TARGETS or not set(results) <= {"ok", "FAILED"}:
        why = f"test: mã thoát {code}, {len(results)}/{TARGETS} target có tổng kết hợp lệ ({', '.join(results) or 'không có'})"
        return INFRA, [why] + [f"test đỏ: {name}" for name in failed] + errors(log)
    if failed and code != 0 and "FAILED" in results:
        return CAUGHT, failed
    if not failed and code == 0 and results == ["ok"] * TARGETS:
        return ALIVE, []
    why = f"test: mã thoát {code}, {results.count('ok')}/{TARGETS} target báo ok, {len(failed)} test đỏ có tên"
    return INFRA, [why] + errors(log)


def run():
    """(kết luận, chi tiết) của một lượt: biên dịch, rồi chạy test nếu biên dịch được."""
    return judge_build(call(BUILD)) or judge_tests(call(TEST))


def tally(verdicts):
    """(số không bị bắt, số lỗi hạ tầng, mã thoát) từ các kết luận của mọi đột biến."""
    alive = sum(v in (ALIVE, NO_BUILD) for v in verdicts)
    infra = sum(v == INFRA for v in verdicts)
    return alive, infra, 0 if verdicts and alive == infra == 0 else 1


def main(args):
    names = [a for a in args if not a.startswith("--")] or list(MUTANTS)
    changes = {name: edited(MUTANTS[name][1]) for name in names}
    print(f"{len(names)} đột biến, mọi đoạn cần thay khớp đúng một chỗ", flush=True)
    if "--check" in args:
        return 0
    verdict, details = run()
    print(f"bản gốc: {'xanh' if verdict == ALIVE else f'{verdict} {details}'}", flush=True)
    if verdict != ALIVE:
        return 1
    verdicts = []
    for name in names:
        verdict, details = with_mutant(changes[name], run)
        verdicts.append(verdict)
        print(f"{name} | {MUTANTS[name][0]} | {verdict} | {len(details) if verdict == CAUGHT else ''} | {', '.join(details)}", flush=True)
    alive, infra, code = tally(verdicts)
    print(f"không bị bắt: {alive}; lỗi hạ tầng: {infra}", flush=True)
    return code


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
