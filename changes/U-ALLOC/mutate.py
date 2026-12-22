"""Đột biến của U-ALLOC b4 (`changes/U-ALLOC.md` mục 5, bảng M1–M18): mỗi đột biến sửa mã sản phẩm trong một BẢN SAO,
chạy bộ test (và với M15–M18 cả tệp dò), rồi kết luận.

    python3 mutate.py --check                       chỉ kiểm mọi đoạn cần thay khớp đúng một chỗ (không cargo)
    python3 mutate.py tests --dest D [tên...]       bộ test trên bản sao mới dưới D (thư mục có sẵn, ngoài repo)
    python3 mutate.py patches --out D [tên...]      ghi patch `patch -p1` của từng đột biến vào thư mục mới dưới D
    python3 mutate.py probe --dest D --tar T [tên...]
                                                    tệp dò (M15–M18) qua `run.py prepare/probe` trên bản sao của tar T
                                                    (`probe.sh archive HEAD T`, cùng cây với repo này), so ngân sách b3

Chạy ở gốc repo (hay bất kỳ đâu: đường dẫn tính từ vị trí tệp này). Repo không bao giờ bị sửa: `tests` chép cây (bỏ `.git`,
`target`) vào thư mục mới `mkdtemp` dưới D rồi sửa và trả lại tệp trong bản sao; `probe` để `run.py prepare` giải nén tar và
áp patch của đột biến vào bản sao của từng nhãn (ngoại lệ `unsafe` của tệp dò, 3.1 (2): chỉ qua `run.py`, chỉ trong bản sao
tạm). Script không xoá gì: người chạy dọn thư mục tạm.

`tests`: mỗi lượt có hai bước, biên dịch (`--no-run`) rồi chạy test; mỗi đột biến một dòng `tên | mô tả | kết luận | số test
đỏ | tên test đỏ` với một trong bốn kết luận (như `changes/U-VIRTUAL-LIST/mutate.py`):
- `BỊ BẮT`: có ít nhất một test đỏ có tên (`test <tên> ... FAILED`).
- `SỐNG`: biên dịch được, mã thoát 0, mọi target báo `test result: ok`, không test đỏ.
- `KHÔNG BIÊN DỊCH`: bước biên dịch trả mã khác 0 (không tính là bị bắt).
- `LỖI HẠ TẦNG`: quá giờ (mã 124 của `run.run_process`), không chạy được lệnh, hay bước test trả mã khác 0 mà không có test
  đỏ có tên: không tính là bị bắt, không tính là sống, phải chạy lại.
Mã thoát 0 khi bản gốc xanh và mọi đột biến `BỊ BẮT`, trừ đột biến trong `PROBE_ONLY` (M15: chuỗi chép trong widget, bộ đếm
của `Painter` không thấy; kế hoạch ghi "CI bắt 17/18"): nó được in `SỐNG` như mọi đột biến khác nhưng chỉ `probe` mới kết luận nó.

`probe`: nhãn B là bản gốc (tar), nhãn P, Q, R, ... là bản gốc + patch của từng đột biến; `run.py probe --scenes flat_paint
--procs 1` (chế độ đếm). Ngân sách cột b3 của 3.1 ở `Flat paint` N = 10.000: `alloc <= T + 2` và `realloc <= ⌈log2 L⌉ + 2` ở
mọi khung, `peak` (trung vị qua khung) `<= 0,6 × 3.764.089` (11.4). Bản gốc phải đạt mọi khoá (không thì tệp dò không phân biệt
được: lỗi hạ tầng); đột biến `BỊ BẮT` khi vượt ít nhất một khoá, `SỐNG` khi không. Đây là phép kiểm đột biến, không phải phép đo
nghiệm thu của b5 (một tiến trình, một cảnh).

    python3 test_mutate.py                          tự kiểm phần phân loại, patch và đoạn thay (không cargo)
"""

import argparse
import difflib
import os
import re
import shutil
import statistics
import sys
import tarfile
import tempfile
from fractions import Fraction

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)

import kitlog  # noqa: E402
import probe  # noqa: E402
import run  # noqa: E402

SRC = "crates/macon-ui/src"
# Bộ test của mỗi lượt: test trong crate (oracle O1/O2, mô hình ngẫu nhiên, bộ đếm, unit luật nhóm) và các target có golden
# hay test vẽ (O3, canvas, thanh cuộn, modal, danh sách, tab).
TEST_TARGETS = ["paint", "canvas", "scroll", "modal", "list", "tabs"]
TEST = ["cargo", "test", "--locked", "-p", "macon-ui", "--no-fail-fast", "--lib"]
for _t in TEST_TARGETS:
    TEST += ["--test", _t]
BUILD = TEST + ["--no-run"]
TEST_RUN = TEST + ["--", "--skip", "offscreen_"]
TARGETS = 1 + len(TEST_TARGETS)  # mỗi target in đúng một dòng `test result:`
BUILD_TIMEOUT = 1800
TEST_TIMEOUT = 1200
TIMEOUT_CODE = 124  # mã của `run.run_process` khi quá giờ

CAUGHT, ALIVE, NO_BUILD, INFRA = "BỊ BẮT", "SỐNG", "KHÔNG BIÊN DỊCH", "LỖI HẠ TẦNG"

PAINTER = "painter.rs"
PAINT = "paint.rs"
LABEL = "widgets/label.rs"

# Đoạn dùng lại nhiều lần.
PUSH_LEVEL = "        if !element.children().is_empty() || scrollbar.is_some() {\n            stack.push(Level {\n"
RETAIN = (
    "    runtime\n"
    "        .canvas_life()\n"
    '        .retain(|id| layout.get(id).is_some_and(|node| node.tag == "canvas"));\n'
    "    Ok((painter, frames))\n"
)
SCROLLBAR_NOW = (
    "            if node.scroll.is_some_and(|scroll| scroll.thumb.is_some()) {\n"
    "                scrollbar = Some(Scrollbar {\n"
    "                    node: i,\n"
    "                    pressed: ctx.pressed,\n"
    "                    disabled: ctx.style.disabled,\n"
    "                });\n"
    "            }\n"
)

# tên: (mô tả, [(tệp dưới SRC, đoạn cũ, đoạn mới)])
MUTANTS = {
    "M1": ("clip đổi mà không mở nhóm mới", [
        (PAINTER, ".is_some_and(|(clip, _)| Some(*clip) != self.clip)", ".is_some_and(|_| self.clip.is_none())"),
    ]),
    "M2": ("so clip theo bit (to_bits từng trường) thay ==", [
        (PAINTER, ".is_some_and(|(clip, _)| Some(*clip) != self.clip)",
         ".is_some_and(|(clip, _)| self.clip.is_none_or(|c| [c.origin.x, c.origin.y, c.size.width, c.size.height]"
         ".map(f32::to_bits) != [clip.origin.x, clip.origin.y, clip.size.width, clip.size.height].map(f32::to_bits)))"),
    ]),
    "M3": ("lệnh của clip không diện tích đẩy ra cấp trên", [
        (PAINTER, "            Some(_) => return, // vùng clip rỗng: mọi thứ trong đó vô hình\n",
         "            Some(_) => &mut self.out,\n"),
    ]),
    "M4": ("điều kiện diện tích >= 0 thay > 0", [
        (PAINTER, "Some(clip) if clip.size.width > 0.0 && clip.size.height > 0.0 =>",
         "Some(clip) if clip.size.width >= 0.0 && clip.size.height >= 0.0 =>"),
    ]),
    "M5": ("dựng nhóm lỗi thì bỏ nhóm, không ghi deferred", [
        (PAINTER, "            Err(e) => {\n                self.deferred\n"
         "                    .get_or_insert_with(|| PaintError::Clip(e.to_string()));\n            }\n",
         "            Err(_) => {}\n"),
    ]),
    "M6": ("giữ lỗi hoãn cuối thay lỗi đầu", [
        (PAINTER, "self.deferred\n                    .get_or_insert_with(|| PaintError::Clip(e.to_string()));",
         "self.deferred = Some(PaintError::Clip(e.to_string()));"),
    ]),
    "M7": ("finish không đóng nhóm đang mở", [
        (PAINTER, "    pub(crate) fn finish(mut self) -> Result<DisplayList, PaintError> {\n        self.close_run();\n",
         "    pub(crate) fn finish(mut self) -> Result<DisplayList, PaintError> {\n        let _ = &mut self.run;\n"),
    ]),
    "M8": ("clip_group không đóng nhóm đang mở", [
        (PAINTER, "        self.set_clip(None);\n        self.push(Primitive::Clip(group));\n",
         "        self.set_clip(None);\n        let open = self.run.take();\n        self.push(Primitive::Clip(group));\n"
         "        self.run = open;\n"),
    ]),
    "M9": ("thanh cuộn phát ngay khi thăm nút", [
        (PAINT, SCROLLBAR_NOW,
         "            if node.scroll.is_some_and(|scroll| scroll.thumb.is_some()) {\n"
         "                scrollbar = None;\n"
         "                painter.set_owner(i, PaintPart::Scrollbar);\n"
         "                painter.set_clip(node.clip);\n"
         "                scroll::paint_scrollbar(&mut painter, node, ctx.pressed, ctx.style.disabled);\n"
         "            }\n"),
    ]),
    "M10": ("duyệt con theo thứ tự ngược", [
        (PAINT, "        let Some(element) = level.children.next() else {\n",
         "        let Some(element) = level.children.next_back() else {\n"),
    ]),
    "M11": ("nền của tầng không khôi phục khi bỏ tầng (anh em nhận nền của con trước)", [
        (PAINT, PUSH_LEVEL,
         "        if !element.children().is_empty() || scrollbar.is_some() {\n"
         "            if let Some(parent) = stack.last_mut() {\n"
         "                parent.backdrop = child_backdrop;\n"
         "            }\n"
         "            stack.push(Level {\n"),
    ]),
    "M12": ("nút lệch tag vẫn có thanh cuộn", [
        (PAINT, PUSH_LEVEL,
         "        if let Some(node) = nodes.get(i)\n"
         "            && node.tag != element.tag()\n"
         "            && node.scroll.is_some_and(|scroll| scroll.thumb.is_some())\n"
         "        {\n"
         "            scrollbar = Some(Scrollbar {\n"
         "                node: i,\n"
         "                pressed: false,\n"
         "                disabled: false,\n"
         "            });\n"
         "        }\n" + PUSH_LEVEL),
    ]),
    "M13": ("index tăng ở bước thanh cuộn", [
        (PAINT, "                    scroll::paint_scrollbar(&mut painter, node, pressed, disabled);\n                }\n",
         "                    scroll::paint_scrollbar(&mut painter, node, pressed, disabled);\n                }\n"
         "                index += 1;\n"),
    ]),
    "M14": ("có lỗi hoãn thì bỏ retain đời canvas", [
        (PAINTER, "    /// Màu của một vai trò nền; `None` với `SurfaceRole::None`.\n",
         "    pub(crate) fn mutant_has_deferred(&mut self) -> bool {\n"
         "        self.close_run();\n"
         "        self.deferred.is_some()\n"
         "    }\n\n"
         "    /// Màu của một vai trò nền; `None` với `SurfaceRole::None`.\n"),
        (PAINT, RETAIN,
         "    if !painter.mutant_has_deferred() {\n"
         "        runtime\n"
         "            .canvas_life()\n"
         '            .retain(|id| layout.get(id).is_some_and(|node| node.tag == "canvas"));\n'
         "    }\n"
         "    Ok((painter, frames))\n"),
    ]),
    "M15": ("label::paint chép chuỗi thật thêm một lần (to_owned().clone())", [
        (LABEL, "painter.text(TextPrimitive::new(content.origin, text, color, style));",
         "painter.text(TextPrimitive::new(content.origin, text.to_owned().clone(), color, style));"),
    ]),
    # DisplayList của engine (rev b77f1d0) có `Drop` và không có cách lấy lệnh ra theo giá trị, nên "chuyển lại mọi lệnh của
    # out cũ" được làm như `main`: lệnh cấp trên cùng (và nhóm clip đã dựng) gom vào một `Vec` trung gian rồi chuyển vào `out` ở
    # `finish`, qua lần đếm `moved` như mọi lần chuyển khác.
    "M16": ("finish chuyển lại mọi lệnh cấp trên cùng qua bộ gom trung gian (lượt chép thứ hai như main)", [
        (PAINTER, "    /// Danh sách đích (cấp trên cùng).\n    out: DisplayList,\n",
         "    /// Danh sách đích (cấp trên cùng).\n    out: DisplayList,\n    stage: Vec<Primitive>,\n"),
        (PAINTER, "            out: DisplayList::new(),\n            run: None,\n",
         "            out: DisplayList::new(),\n            stage: Vec::new(),\n            run: None,\n"),
        (PAINTER, "            None => &mut self.out,\n",
         "            None => {\n"
         "                self.stage.push(primitive);\n"
         "                #[cfg(test)]\n"
         "                counts::bump(|c| c.moved += 1);\n"
         "                return;\n"
         "            }\n"),
        (PAINTER, "                self.out.push_clip(group);\n",
         "                self.stage.push(Primitive::Clip(group));\n"),
        (PAINTER, "        self.close_run();\n        if let Some(error) = self.deferred {\n",
         "        self.close_run();\n"
         "        for primitive in std::mem::take(&mut self.stage) {\n"
         "            self.out.push(primitive);\n"
         "            #[cfg(test)]\n"
         "            counts::bump(|c| c.moved += 1);\n"
         "        }\n"
         "        if let Some(error) = self.deferred {\n"),
    ]),
    "M17": ("ngăn xếp tầng thay bằng ngăn xếp đẩy cả anh em một lúc (như main)", [
        (PAINT,
         "    let mut stack: Vec<Level<'_, Msg>> = Vec::new();\n"
         "    stack.push(Level {\n"
         "        children: std::slice::from_ref(root).iter(),\n"
         "        backdrop: SurfaceRole::Background,\n"
         "        scrollbar: None,\n"
         "    });\n",
         "    enum Step<'e, M> {\n"
         "        Node(&'e Element<M>, SurfaceRole),\n"
         "        Bar(Scrollbar),\n"
         "    }\n"
         "    let mut stack: Vec<Step<'_, Msg>> = vec![Step::Node(root, SurfaceRole::Background)];\n"),
        (PAINT,
         "    while let Some(level) = stack.last_mut() {\n"
         "        let backdrop = level.backdrop;\n"
         "        let Some(element) = level.children.next() else {\n"
         "            if let Some(Scrollbar {\n"
         "                node,\n"
         "                pressed,\n"
         "                disabled,\n"
         "            }) = stack.pop().and_then(|level| level.scrollbar)\n"
         "            {\n",
         "    while let Some(step) = stack.pop() {\n"
         "        let (element, backdrop) = match step {\n"
         "            Step::Node(element, backdrop) => (element, backdrop),\n"
         "            Step::Bar(Scrollbar {\n"
         "                node,\n"
         "                pressed,\n"
         "                disabled,\n"
         "            }) => {\n"),
        (PAINT,
         "                }\n            }\n            continue;\n        };\n        let i = index;\n",
         "                }\n                continue;\n            }\n        };\n        let i = index;\n"),
        (PAINT,
         PUSH_LEVEL
         + "                children: element.children().iter(),\n"
         "                backdrop: child_backdrop,\n"
         "                scrollbar,\n"
         "            });\n"
         "            #[cfg(test)]\n"
         "            crate::painter::counts::stack(&stack, &mut cap);\n"
         "        }\n",
         "        if let Some(bar) = scrollbar {\n"
         "            stack.push(Step::Bar(bar));\n"
         "            #[cfg(test)]\n"
         "            crate::painter::counts::stack(&stack, &mut cap);\n"
         "        }\n"
         "        for child in element.children().iter().rev() {\n"
         "            stack.push(Step::Node(child, child_backdrop));\n"
         "            #[cfg(test)]\n"
         "            crate::painter::counts::stack(&stack, &mut cap);\n"
         "        }\n"),
    ]),
    "M18": ("push đẩy primitive.clone() thay bản gốc (ngoài vết)", [
        (PAINTER, "        target.push(primitive);\n", "        target.push(primitive.clone());\n"),
    ]),
}  # fmt: skip

# Đột biến chạy cả tệp dò (3.1 (2)); M15 chỉ tệp dò bắt (CI không thấy chuỗi chép trong widget).
PROBE = ["M15", "M16", "M17", "M18"]
PROBE_ONLY = {"M15"}
BASE_LABEL = "B"
MUTANT_LABELS = "PQRSTUVWXYZ"
# Ngân sách b3 (3.1, 11.4): `peak` của `main` ở Flat paint N = 10.000.
MAIN_PEAK = 3_764_089
PEAK_SHARE = Fraction(3, 5)
PROBE_SCENE = "flat_paint"


def read(root, name):
    with open(os.path.join(root, SRC, name), encoding="utf-8", newline="") as f:
        return f.read()


def edited(edits, root=None):
    """{tệp dưới SRC: (nội dung cũ, nội dung mới)} trên cây `root` (mặc định repo này); dừng nếu một đoạn cũ không có đúng một
    chỗ (trong nội dung đã sửa bởi các đoạn trước của cùng đột biến)."""
    root = REPO if root is None else root
    out = {}
    for name, old, new in edits:
        before, text = out.get(name) or (read(root, name),) * 2
        found = text.count(old)
        if found != 1:
            raise SystemExit(f"{name}: {found} chỗ khớp, cần 1: {old[:90]!r}")
        out[name] = (before, text.replace(old, new))
    return out


def patch_text(changes):
    """Patch dạng unified (`patch -p1` từ gốc repo) của {tệp: (cũ, mới)}."""
    parts = []
    for name in sorted(changes):
        old, new = changes[name]
        rel = f"{SRC}/{name}"
        parts.extend(difflib.unified_diff(old.splitlines(keepends=True), new.splitlines(keepends=True),
                                          fromfile=f"a/{rel}", tofile=f"b/{rel}"))
    text = "".join(parts)
    if not text.endswith("\n"):
        raise SystemExit("patch rỗng hay tệp không kết thúc bằng xuống dòng")
    return text


# --- tests ------------------------------------------------------------------------------------------------------------


def call(cmd, cwd, timeout):
    """(mã thoát, log) của `cmd` (nhóm tiến trình riêng, quá giờ thì giết cả nhóm). Mã `None` khi quá giờ hay không chạy
    được; khi đó log là lý do."""
    lines = []
    try:
        code = run.run_process(cmd, cwd, dict(os.environ, CARGO_TERM_COLOR="never"), timeout, lines.append)
    except OSError as e:
        return None, f"không chạy được: {e}"
    if code == TIMEOUT_CODE:
        return None, f"quá {timeout} giây"
    return code, "\n".join(lines) + "\n"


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


def judge_tests(tests, targets=TARGETS):
    """(kết luận, chi tiết) của bước chạy test, sau khi bước biên dịch đã qua."""
    code, log = tests
    if code is None:
        return INFRA, [f"test: {log}"]
    failed = sorted(set(re.findall(r"^test (\S+)(?: - should panic)? \.\.\. FAILED", log, re.M)))
    if failed:
        return CAUGHT, failed
    results = re.findall(r"^test result: (\w+)\.", log, re.M)
    if code == 0 and results == ["ok"] * targets:
        return ALIVE, []
    why = f"test: mã thoát {code}, {results.count('ok')}/{targets} target báo ok, không có test đỏ có tên"
    return INFRA, [why] + errors(log)


def run_suite(root):
    """(kết luận, chi tiết) của một lượt trên cây `root`: biên dịch, rồi chạy test nếu biên dịch được."""
    return judge_build(call(BUILD, root, BUILD_TIMEOUT)) or judge_tests(call(TEST_RUN, root, TEST_TIMEOUT))


def tally(results):
    """(số không bị bắt, số lỗi hạ tầng, mã thoát) từ [(tên, kết luận)]; đột biến của PROBE_ONLY sống không tính là không bị
    bắt ở đây (chỉ `probe` kết luận nó), nhưng lỗi hạ tầng của nó vẫn tính."""
    alive = sum(v in (ALIVE, NO_BUILD) and n not in PROBE_ONLY for n, v in results)
    infra = sum(v == INFRA for _, v in results)
    return alive, infra, 0 if results and alive == infra == 0 else 1


def outside_repo(path, what):
    """`path` là thư mục thật có sẵn, không nằm trong repo này; trả đường tuyệt đối."""
    path = kitlog.real_dir(path)
    if os.path.commonpath([path, REPO]) == REPO:
        raise SystemExit(f"{what}: {path} nằm trong repo; cần thư mục ngoài repo")
    return path


def copy_tree(dest):
    """Chép repo (bỏ .git, target, __pycache__) vào thư mục mới dưới `dest`; trả gốc của bản sao."""
    root = os.path.join(tempfile.mkdtemp(prefix="ualloc-mut-tests-", dir=dest), "tree")
    shutil.copytree(REPO, root, ignore=shutil.ignore_patterns(".git", "target", "__pycache__"))
    run.no_links(root)
    return root


def write(root, name, text):
    with open(os.path.join(root, SRC, name), "w", encoding="utf-8", newline="") as f:
        f.write(text)


def cmd_tests(names, dest):
    changes = {name: edited(MUTANTS[name][1]) for name in names}
    root = copy_tree(outside_repo(dest, "--dest"))
    print(f"{len(names)} đột biến, mọi đoạn cần thay khớp đúng một chỗ; bản sao mới dưới --dest", flush=True)
    print(f"lệnh: {' '.join(TEST_RUN)}", flush=True)
    verdict, details = run_suite(root)
    print(f"bản gốc: {'xanh' if verdict == ALIVE else f'{verdict} {details}'}", flush=True)
    if verdict != ALIVE:
        return 1
    results = []
    for name in names:
        try:
            for file, (_, new) in changes[name].items():
                write(root, file, new)
            verdict, details = run_suite(root)
        finally:
            for file, (old, _) in changes[name].items():
                write(root, file, old)
        results.append((name, verdict))
        note = " (chỉ tệp dò bắt theo kế hoạch)" if name in PROBE_ONLY and verdict == ALIVE else ""
        count = len(details) if verdict == CAUGHT else ""
        print(f"{name} | {MUTANTS[name][0]} | {verdict}{note} | {count} | {', '.join(details)}", flush=True)
    alive, infra, code = tally(results)
    print(f"không bị bắt: {alive}; lỗi hạ tầng: {infra}", flush=True)
    return code


# --- patches, probe ---------------------------------------------------------------------------------------------------


def write_patches(names, out_dir):
    """Ghi `<tên>.patch` của từng đột biến vào `out_dir` (thư mục có sẵn; tệp mới, không ghi đè). Trả {tên: đường dẫn}."""
    paths = {}
    for name in names:
        path = kitlog.inside(out_dir, f"{name}.patch")
        with kitlog.create_new(out_dir, path) as f:
            f.write(patch_text(edited(MUTANTS[name][1])))
        paths[name] = path
    return paths


def tar_matches_repo(tar_path, names):
    """SHA (pax header của `git archive`) của tar, sau khi kiểm mọi tệp mà các đột biến `names` sửa giống hệt tệp của repo này
    (patch tính từ repo; tar khác thì patch có thể áp lệch)."""
    files = sorted({f"{SRC}/{file}" for name in names for file, _, _ in MUTANTS[name][1]})
    with tarfile.open(tar_path, "r:") as tf:
        sha = tf.pax_headers.get("comment", "")
        if not kitlog.HEX40.fullmatch(sha):
            raise SystemExit(f"{tar_path}: không có SHA commit trong pax header (không phải tar của git archive?)")
        for rel in files:
            member = tf.extractfile(rel)
            with open(os.path.join(REPO, rel), "rb") as f:
                if member is None or member.read() != f.read():
                    raise SystemExit(f"{tar_path}: {rel} khác tệp của repo này (tar phải là git archive của chính cây này)")
    return sha


def budget_b3(frames):
    """Khoá ngân sách b3 (Flat paint N = 10.000) mà các khung `frames` vượt: [mô tả]."""
    bad = []
    over = [v for v in frames if v["alloc"] > v["T"] + 2]
    if over:
        v = over[0]
        bad.append(f"alloc {v['alloc']} > T + 2 = {v['T'] + 2} ({len(over)}/{len(frames)} khung)")
    over = [v for v in frames if v["realloc"] > probe.ceil_log2(v["L"]) + 2]
    if over:
        v = over[0]
        bad.append(f"realloc {v['realloc']} > ⌈log2 L⌉ + 2 = {probe.ceil_log2(v['L']) + 2} ({len(over)}/{len(frames)} khung)")
    peak = statistics.median(v["peak"] for v in frames)
    if peak > PEAK_SHARE * MAIN_PEAK:
        bad.append(f"peak {peak} > 0,6 × {MAIN_PEAK}")
    return bad


def summary(frames):
    med = {k: statistics.median(v[k] for v in frames) for k in ("alloc", "realloc", "peak", "T", "L")}
    return " ".join(f"{k}={med[k]:g}" for k in ("alloc", "realloc", "peak", "T", "L"))


def judge_probe(log, labels, sha, patches):
    """Kết luận tệp dò từ một ProbeLog đã đọc: [(nhãn, kết luận, chi tiết)] theo thứ tự `labels`. Kiểm @reg của mọi nhãn
    khớp `sha` và sha256 patch đã ghi (`patches`: {nhãn: sha256 | "-"}); bản gốc (nhãn đầu) vượt ngân sách là lỗi hạ tầng."""
    if list(log.regs) != labels:
        raise kitlog.LogError(f"nhãn của log {list(log.regs)} khác {labels}")
    for label in labels:
        if log.regs[label] != (sha, patches[label]):
            raise kitlog.LogError(f"@reg {label} {log.regs[label]} khác ({sha}, {patches[label]})")
    out = []
    for label in labels:
        runs = [r for r in log.runs if r.label == label and r.scene == PROBE_SCENE]
        if len(runs) != 1:
            raise kitlog.LogError(f"{label}: {len(runs)} lần chạy {PROBE_SCENE}, cần 1")
        frames = list(runs[0].frames.values())
        bad = budget_b3(frames)
        if label == labels[0]:
            verdict = INFRA if bad else ALIVE
        else:
            verdict = CAUGHT if bad else ALIVE
        out.append((label, verdict, [summary(frames)] + bad))
    return out


def cmd_patches(names, out):
    out_dir = tempfile.mkdtemp(prefix="ualloc-mut-patches-", dir=outside_repo(out, "--out"))
    for name, path in write_patches(names, out_dir).items():
        print(f"{name}: {path}")
    return 0


def cmd_probe(names, dest, tar_path):
    if len(names) > len(MUTANT_LABELS):
        raise SystemExit(f"tối đa {len(MUTANT_LABELS)} đột biến mỗi lượt tệp dò")
    tar_path = os.path.abspath(tar_path)
    sha = tar_matches_repo(tar_path, names)
    work = tempfile.mkdtemp(prefix="ualloc-mut-probe-", dir=outside_repo(dest, "--dest"))
    os.mkdir(kitlog.inside(work, "patches"))
    paths = write_patches(names, kitlog.inside(work, "patches"))
    labels = [BASE_LABEL] + list(MUTANT_LABELS[: len(names)])
    by_label = dict(zip(labels[1:], names))
    trees = [f"--tree={BASE_LABEL}={tar_path}"] + [f"--tree={lab}={tar_path}+{paths[n]}" for lab, n in by_label.items()]
    patches = {BASE_LABEL: "-"} | {lab: run.sha256_file(paths[n]) for lab, n in by_label.items()}
    print(f"tar {sha}; nhãn: B = bản gốc, " + ", ".join(f"{lab} = {n}" for lab, n in by_label.items()), flush=True)
    try:
        run.main(["prepare", f"--work={work}", "--kind=probe"] + trees)
        run.main(["probe", f"--work={work}", "--log=mutants.log", f"--labels={','.join(labels)}",
                  f"--scenes={PROBE_SCENE}", "--procs=1"])
        results = judge_probe(probe.parse(kitlog.inside(work, "mutants.log")), labels, sha, patches)
    except (SystemExit, Exception) as e:  # noqa: BLE001 — mọi lỗi của prepare/probe/parse là lỗi hạ tầng
        print(f"{INFRA}: {type(e).__name__}: {e}", flush=True)
        return 1
    code = 0
    for label, verdict, details in results:
        name = by_label.get(label, "bản gốc")
        desc = MUTANTS[name][0] if name in MUTANTS else "cây không đột biến (phải đạt ngân sách b3)"
        print(f"{name} | {label} | {desc} | tệp dò {verdict} | {'; '.join(details)}", flush=True)
        code |= verdict != (ALIVE if label == BASE_LABEL else CAUGHT)
    print(f"tệp dò: {'mọi đột biến bị bắt' if code == 0 else 'CÓ đột biến sống hay lỗi hạ tầng'}", flush=True)
    return int(code)


def main(argv):
    if argv == ["--check"]:
        for name in MUTANTS:
            edited(MUTANTS[name][1])
        print(f"{len(MUTANTS)} đột biến, mọi đoạn cần thay khớp đúng một chỗ")
        return 0
    ap = argparse.ArgumentParser(prog="mutate.py")
    sub = ap.add_subparsers(dest="command", required=True)
    p = sub.add_parser("tests")
    p.add_argument("--dest", required=True)
    p.add_argument("names", nargs="*")
    p = sub.add_parser("patches")
    p.add_argument("--out", required=True)
    p.add_argument("names", nargs="*")
    p = sub.add_parser("probe")
    p.add_argument("--dest", required=True)
    p.add_argument("--tar", required=True)
    p.add_argument("names", nargs="*")
    args = ap.parse_args(argv)
    default = PROBE if args.command == "probe" else list(MUTANTS)
    names = args.names or default
    unknown = [n for n in names if n not in MUTANTS]
    if unknown or len(set(names)) != len(names):
        raise SystemExit(f"tên đột biến lạ hay lặp: {names}")
    if args.command == "tests":
        return cmd_tests(names, args.dest)
    if args.command == "patches":
        return cmd_patches(names, args.out)
    return cmd_probe(names, args.dest, args.tar)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
