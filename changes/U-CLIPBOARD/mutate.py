"""Chạy các đột biến của U-CLIPBOARD: mỗi đột biến sửa mã sản phẩm, chạy bộ test, rồi trả tệp về như cũ.

Chạy ở gốc repo, trên một BẢN SAO bỏ đi (tiến trình bị giết giữa chừng thì tệp còn bản đột biến):

    python3 changes/U-CLIPBOARD/mutate.py --check     # chỉ kiểm mọi đoạn mã cần thay còn đúng một chỗ, không chạy cargo
    python3 changes/U-CLIPBOARD/mutate.py [tên...]    # chạy tất cả, hay chỉ các đột biến nêu tên

Mỗi lượt có hai bước: biên dịch (`--no-run`, mọi target), rồi chạy test, **mỗi target một lệnh `cargo test` riêng** để
tổng kết, tên test đỏ và mã thoát gắn với đúng target đó (Codex uclip-r4). Mỗi target hợp lệ khi log của nó có **đúng
một** tổng kết và tổng kết khớp mã thoát: `ok` (`test result: ok.`, mã 0, không test đỏ có tên) hay `đỏ`
(`test result: FAILED.`, mã khác 0, ít nhất một test đỏ có tên `test <tên> ... FAILED`). Mỗi đột biến in một dòng với một
trong bốn kết luận:
- `BỊ BẮT`: mọi target hợp lệ và ít nhất một target `đỏ`; kèm tên các test đỏ.
- `SỐNG`: biên dịch được, mọi target `ok`.
- `KHÔNG BIÊN DỊCH`: bước biên dịch trả mã khác 0 (không tính là bị bắt).
- `LỖI HẠ TẦNG`: quá thời gian, không chạy được lệnh, hay một target không hợp lệ (tiến trình test chết, không có hay có
  nhiều hơn một tổng kết, mã thoát không khớp tổng kết), kể cả khi target khác có test đỏ có tên: không tính là bị bắt,
  không tính là sống, phải chạy lại.
Mã thoát 0 khi bản gốc xanh và mọi đột biến `BỊ BẮT`.

    python3 changes/U-CLIPBOARD/test_mutate.py        # tự kiểm phần phân loại bằng dữ liệu giả, không chạy cargo
"""

import re
import subprocess
import sys
from pathlib import Path

SRC = Path("crates/macon-ui/src")
CARGO_TEST = ["cargo", "test", "--locked", "-p", "macon-ui", "--no-fail-fast"]
# Các target, mỗi cái một lệnh test riêng; mỗi target in đúng một dòng `test result:`.
TARGETS = {
    "lib": ["--lib"],
    "clipboard": ["--test", "clipboard"],
}  # fmt: skip
BUILD = CARGO_TEST + [arg for args in TARGETS.values() for arg in args] + ["--no-run"]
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
# `ClipboardWait::begin_event`: lần xin trong lúc xử lý câu trả lời (`handle(ClipboardText)`) không được ghi nhận (uclip-fix4).
NOT_ANSWERING = "        self.recording = !answering;\n"
# Cổng lúc giao (`UiApp::answer_gate`): đời ô đã xin phải còn sống (uclip-fix2).
SAME_LIFE = "self.runtime.generation(&target.id) != Some(target.generation)"
# Xác nhận cắt (`UiApp::confirm_cut`): đầu phép so chuỗi đọc lại.
COMPARE = "        let confirmed = match answer {\n"
# `UiApp::post`: cùng sự kiện với `handle` đã trả `scope`, không đặt ranh giới (uclip-fix3, Codex uclip-r4; scope: uclip-fix4).
POST_BOUNDARY = "        // chính `UiApp` này (định danh lẫn số sự kiện).\n"
# `ClipboardWait::begin_post`: lần xin trong `post` sau `handle(ClipboardText)` không được ghi nhận (uclip-fix3, uclip-fix4).
POST_ANSWERING = "        self.recording = current && !self.answering;\n"
# `UiApp::post`: chỉ scope của lần `handle` gần nhất của chính `UiApp` đó ghi nhận lần xin (uclip-fix4, Codex uclip-r5;
# định danh `UiApp`: uclip-fix5, Codex uclip-r6).
POST_SCOPE = "self.clipboard.begin_post(scope == self.current_scope());"
# `UiApp::handle`: mỗi lần một scope mới (uclip-fix4).
NEW_SCOPE = "        self.scope = self.scope.wrapping_add(1);\n"
# `ClipboardWait::ask`: lời gọi không ghi nhận (`recording` tắt) thì không có lần xin nào được chờ (uclip-fix4).
ASK_GATE = """        if !self.recording {
            return None;
        }
        Some(self.awaiting"""
# `ClipboardWait::begin_event`: lần xin của sự kiện trước hết hạn ở mọi sự kiện khác `ClipboardText` (uclip-redesign).
HANDLE_EXPIRE = """        if !answering {
            self.expire();
        }
"""
# `UiApp::begin_rerun`: quên lần xin đang chờ và số câu muộn còn nợ.
RERUN = "        self.clipboard = ClipboardWait::default();\n"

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
    "C19": ("L5 lần xin sau thay lần xin trước của cùng sự kiện (app mất câu khi ô cũng xin)", [
        ("app.rs", "self.awaiting.get_or_insert_with(Awaiting::default)", "self.awaiting.insert(Awaiting::default())"),
    ]),
    "C20": ("L5 chờ cả lần xin trong lúc xử lý ClipboardText", [
        ("app.rs", NOT_ANSWERING, "        self.recording = true;\n"),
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
        ("app.rs", SAME_LIFE, "false"),
    ]),
    "C26": ("đổi host giữ lần xin đang chờ của host cũ", [
        ("app.rs", RERUN, "        self.clipboard.late = 0;\n"),
    ]),
    "C27": ("đổi host giữ số câu muộn còn nợ của host cũ", [
        ("app.rs", RERUN, "        self.clipboard.awaiting = None;\n"),
    ]),
    # uclip-redesign (Codex uclip-r3): câu trả lời chỉ dùng khi tới ngay sau sự kiện đã xin.
    "C30": ("không xoá lần xin đang chờ ở sự kiện kế tiếp (handle)", [
        ("app.rs", HANDLE_EXPIRE, ""),
    ]),
    "C31": ("giao câu trả lời muộn (bỏ số câu muộn còn nợ)", [
        ("app.rs", "        if self.late == 0 {\n", "        if true {\n"),
    ]),
    "C32": ("câu muộn không làm lần xin đang chờ hết hạn", [
        ("app.rs", "        self.late -= 1;\n        // Câu muộn này", "        self.late -= 1;\n        return None;\n        // Câu muộn này"),
    ]),
    "C33": ("cổng lúc giao bỏ kiểm focus cửa sổ", [
        ("app.rs", "!self.window_focused || ", ""),
    ]),
    "C34": ("UiCx::exit không bỏ lần xin của sự kiện", [
        ("app.rs", "        *self.exited = true;\n", ""),
    ]),
    "C35": ("CloseRequested không bỏ lần xin của sự kiện", [
        ("app.rs", "                    host.exit();\n                    self.exited = true;\n", "                    host.exit();\n"),
    ]),
    "C36": ("câu trả lời không ai xin vẫn tới app", [
        ("app.rs", "            return self.awaiting.take();\n", "            return Some(self.awaiting.take().unwrap_or(Awaiting { field: None, app: true }));\n"),
    ]),
    # uclip-fix3 (Codex uclip-r4): ranh giới sự kiện chốt trước mọi callback; `post` không đặt ranh giới. C37 bỏ ở
    # uclip-fix4: mã nó nhắm (chốt `answer` ở đầu `handle`) đã bị xoá; C20 nhắm cùng bảo đảm qua `recording`.
    "C38": ("post làm lần xin của sự kiện đang chạy hết hạn", [
        ("app.rs", POST_BOUNDARY, POST_BOUNDARY + "        self.clipboard.expire();\n"),
    ]),
    "C39": ("chờ lần xin trong post sau handle(ClipboardText)", [
        ("app.rs", POST_ANSWERING, "        self.recording = current;\n"),
    ]),
    # uclip-fix4 (Codex uclip-r5): `post` nhận `EventScope` của `handle`.
    "C40": ("post bỏ kiểm scope hiện tại (nhận scope cũ)", [
        ("app.rs", POST_SCOPE, "self.clipboard.begin_post(scope.instance == self.instance);"),
    ]),
    "C41": ("handle không phát scope mới", [
        ("app.rs", NEW_SCOPE, ""),
    ]),
    "C42": ("lần xin không được ghi nhận vẫn ghi vào lần xin đang chờ (của ô), như trước scope", [
        ("app.rs", ASK_GATE, "        Some(self.awaiting"),
    ]),
    # uclip-fix5 (Codex uclip-r6): scope mang định danh của `UiApp` đã trả nó.
    "C43": ("post bỏ kiểm định danh UiApp (nhận scope của UiApp khác cùng số sự kiện)", [
        ("app.rs", POST_SCOPE, "self.clipboard.begin_post(scope.event == self.scope);"),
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


def judge_target(name, run):
    """(trạng thái, tên test đỏ, lý do) của một target từ (mã thoát, log) của riêng nó: trạng thái `"ok"`, `"đỏ"`, hay
    `None` khi lượt của target không hợp lệ (lý do nói vì sao)."""
    code, log = run
    if code is None:
        return None, [], f"{name}: {log}"
    failed = sorted(set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. FAILED", log, re.M)))
    results = re.findall(r"^test result: (\w+)\.", log, re.M)
    if results == ["ok"] and code == 0 and not failed:
        return "ok", [], ""
    if results == ["FAILED"] and code != 0 and failed:
        return "đỏ", failed, ""
    why = f"{name}: mã thoát {code}, {len(results)} tổng kết ({', '.join(results) or 'không có'}), {len(failed)} test đỏ có tên"
    return None, failed, why


def judge_tests(runs):
    """(kết luận, chi tiết) của bước chạy test, sau khi bước biên dịch đã qua. `runs`: {target: (mã thoát, log)}, mỗi target
    của `TARGETS` một lần chạy riêng."""
    if set(runs) != set(TARGETS):
        return INFRA, [f"test: các target đã chạy {sorted(runs)} khác {sorted(TARGETS)}"]
    states, failed, why, logs = [], set(), [], []
    for name in TARGETS:
        state, names, reason = judge_target(name, runs[name])
        states.append(state)
        failed.update(names)
        if reason:
            why.append(reason)
            logs.append(runs[name][1])
    # Codex uclip-r1, r4: mọi target hợp lệ (đúng một tổng kết, khớp mã thoát của chính nó) TRƯỚC mọi kết luận; một target
    # chết hay có tổng kết lạ thì lượt không hợp lệ, kể cả khi target khác có test đỏ có tên.
    if None in states:
        return INFRA, why + [f"test đỏ: {name}" for name in sorted(failed)] + [e for log in logs for e in errors(log)]
    if "đỏ" in states:
        return CAUGHT, sorted(failed)
    return ALIVE, []


def run():
    """(kết luận, chi tiết) của một lượt: biên dịch, rồi chạy test của từng target nếu biên dịch được."""
    return judge_build(call(BUILD)) or judge_tests(
        {name: call(CARGO_TEST + args) for name, args in TARGETS.items()}
    )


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
