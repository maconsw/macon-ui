"""Chạy các đột biến của U-VIRTUAL-LIST: mỗi đột biến sửa mã sản phẩm, chạy bộ test, rồi trả tệp về như cũ.

Chạy ở gốc repo, trên một BẢN SAO bỏ đi (tiến trình bị giết giữa chừng thì tệp còn bản đột biến):

    python3 changes/U-VIRTUAL-LIST/mutate.py --check     # chỉ kiểm mọi đoạn mã cần thay còn đúng một chỗ, không chạy cargo
    python3 changes/U-VIRTUAL-LIST/mutate.py [tên...]    # chạy tất cả, hay chỉ các đột biến nêu tên

Mỗi đột biến in một dòng: `BỊ BẮT` kèm các test đỏ, `SỐNG`, hay `KHÔNG BIÊN DỊCH` (không tính là bị bắt). Mã thoát 0 khi mọi đột biến bị
bắt và bản gốc xanh.
"""

import re
import subprocess
import sys
from pathlib import Path

SRC = Path("crates/macon-ui/src")
TEST = [
    "cargo", "test", "--locked", "-p", "macon-ui", "--no-fail-fast",
    "--lib", "--test", "virtual_list", "--test", "virtual_list_model",
]  # fmt: skip
TIMEOUT = 900

WIDGET = "widgets/virtual_list.rs"
KIND = "components/kinds/virtual_list.rs"

P5_WINDOWS = "    let windows = virtual_list::missing(resolved, &tree_layout, runtime, checked.get());\n"
REQUEST = "    let moved = scroll::apply_request(runtime, &tree_layout, theme, scale);\n"
SECOND = "                (tree_layout, index) = layout_again(&filled, checked, runtime, stats, host);\n"
RELAYOUT_ERR = """                    gone = committed.gone;
                    self.last_error = committed.error;
                }
                Err(e) => {
                    self.layout_stale = true;
"""

# tên: (mô tả, [(tệp, đoạn cũ, đoạn mới)])
MUTANTS = {
    "V1": ("bỏ overscan: dải = hàng thấy được", [
        (WIDGET, "rows: grid.widen(seen, list.effective_overscan()),", "rows: seen,"),
    ]),
    "V2": ("dự đoán bỏ phần độ lệch cuộn vừa đổi", [
        (WIDGET, "views.push((node, f64::from(next) - f64::from(scroll.offset)));", "views.push((node, 0.0 * f64::from(next)));"),
    ]),
    "V3": ("bỏ lần áp thứ hai", [
        ("app.rs", P5_WINDOWS, "    let windows: Vec<Window> = Vec::new();\n"),
    ]),
    "V4": ("con của danh sách xếp từ hàng 0", [
        ("layouts.rs", "first + (i - p - 1)", "first * 0 + (i - p - 1)"),
    ]),
    "V5": ("chiều cao danh sách = số hàng có node × chiều cao", [
        ("layouts.rs", "Mode::Rows => Size::new(0.0, grid_at(&grids, i).extent()),", "Mode::Rows => Size::new(0.0, children[i].len() as f32 * grid_at(&grids, i).height),"),
        ("layouts.rs", "            Mode::Rows => grid_at(&grids, i).extent(),\n", "            Mode::Rows => children[i].len() as f32 * grid_at(&grids, i).height,\n"),
        ("layouts.rs", "extent[i] = Size::new(contents[i].size.width, grid.extent());", "extent[i] = Size::new(contents[i].size.width, children[i].len() as f32 * grid.height);"),
    ]),
    "V6": ("hộp của hàng hoạt động không có node = cả danh sách", [
        ("widgets/list.rs", "        return Some(virtual_row_rect(list.content, state.grid, at, scale));\n",
         "        if !state.rows.contains(&at) {\n            return Some(list.rect);\n        }\n        return Some(virtual_row_rect(list.content, state.grid, at, scale));\n"),
    ]),
    "V7": ("tin chỉ số cũ của hàng hoạt động, không so khoá", [
        (WIDGET, "self.hint.filter(|&hint| self.is_at(key, hint))", "self.hint.filter(|&hint| hint < self.total)"),
    ]),
    "V8": ("bỏ first_selected khi hàng hoạt động mất", [
        (WIDGET, "        self.list.first_selected.filter(|&at| at < self.total)\n", "        None\n"),
    ]),
    "V9": ("không chép disabled xuống hàng", [
        (WIDGET, ".disabled(disabled));", ".disabled(disabled && false));"),
    ]),
    "V10": ("khung chỉ cuộn không dựng hàng trước layout", [
        ("app.rs", "        let windows = virtual_list::missing(&resolved, &self.layout, &self.runtime, checked.get());\n        let mut scrolled", "        let windows: Vec<Window> = Vec::new();\n        let mut scrolled"),
    ]),
    "V11": ("khung chỉ cuộn áp mà không so với cây cũ", [
        ("app.rs", "                &filled,\n                Some(tree),\n", "                &filled,\n                None,\n"),
    ]),
    "V12": ("trạng thái danh sách ảo sống qua đời node", [
        ("runtime.rs", "                self.virtuals.remove(id);\n", "                let _ = id;\n"),
    ]),
    "V13": ("layout lại lỗi không bật layout_stale", [
        ("app.rs", RELAYOUT_ERR, RELAYOUT_ERR.replace("                    self.layout_stale = true;\n", "")),
    ]),
    "V14": ("↓ không dừng ở hàng cuối", [
        ("widgets/list.rs", "ListKey::Down => moved((active + 1).min(last)),", "ListKey::Down => moved(active + 1),"),
    ]),
    "V15": ("gọi row cho mọi hàng mỗi lần dựng", [
        (WIDGET, "    for index in window.rows.clone() {\n", "    for index in 0..window.grid.total {\n        let _ = list.row.call(index);\n        calls.row += 1;\n    }\n    for index in window.rows.clone() {\n"),
    ]),
    "V16": ("phân loại bit bỏ qua số hàng", [
        ("invalidation.rs", "virtual_list: Some((*total, *row_height)),", "virtual_list: Some((*total * 0, *row_height)),"),
    ]),
    "V17": ("cuộn gọi view", [
        ("app.rs", "        if self.dirty {\n            self.dirty = false;\n            match self.rebuild(host) {", "        if self.dirty || self.runtime.needs_relayout() {\n            self.dirty = false;\n            match self.rebuild(host) {"),
    ]),
    "V18": ("lần áp thứ hai tính dải trước khi cuộn vào tầm nhìn", [
        ("app.rs", P5_WINDOWS, ""),
        ("app.rs", REQUEST, P5_WINDOWS + REQUEST),
    ]),
    "V19": ("chỉ layout lại khi độ lệch đổi, không khi có hàng mới", [
        ("app.rs", SECOND, "                if moved {\n    " + SECOND + "                }\n"),
    ]),
    "V20": ("lần áp thứ hai lỗi không trả độ lệch cuộn", [
        ("app.rs", "                scroll::restore_offsets(runtime, &tree_layout, scale);\n", ""),
    ]),
    "V20b": ("lần áp thứ hai lỗi bật layout_stale", [
        ("app.rs", "                    rebuilt = true;\n", "                    rebuilt = true;\n                    self.layout_stale = committed.error.is_some();\n"),
    ]),
    "V21": ("tìm khoá bằng row thay key_of", [
        (WIDGET, "            self.list.key_of.call(at)\n", "            self.list.row.call(at).key().clone()\n"),
    ]),
    "V22": ("bỏ sàn chiều cao hàng", [
        (KIND, "height.clamp(floor, MAX_DIMENSION)", "height.clamp(1.0, MAX_DIMENSION)"),
    ]),
    "V23": ("nới dải bằng phép trừ, cộng thường", [
        (KIND, "rows.start.saturating_sub(overscan)..rows.end.saturating_add(overscan).min(self.total)", "rows.start - overscan..(rows.end + overscan).min(self.total)"),
    ]),
    "V24": ("ScrollView lồng: chỉ tính độ lệch của vùng cuộn trong cùng", [
        (WIDGET, "        moved += delta;\n", "        moved = delta;\n"),
    ]),
    "V25": ("nhấn chuột ghi thứ tự con thay chỉ số hàng", [
        ("dispatch.rs", "Some((first + slot, facts.key.clone())),", "Some((first * 0 + slot, facts.key.clone())),"),
    ]),
    "V26": ("bỏ kiểm key_of khớp row", [
        (WIDGET, "        if key != *row.key() {\n", "        if false && key != *row.key() {\n"),
    ]),
    "V27": ("tin index_of, không kiểm lại", [
        (WIDGET, "            && self.is_at(key, at)\n        {\n", "            && at < self.total\n        {\n"),
    ]),
    "V28": ("bỏ kẹp số hàng theo giới hạn layout", [
        (KIND, "total: list.total.min(fits),", "total: list.total.min(fits.max(usize::MAX)),"),
    ]),
}  # fmt: skip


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


def run():
    """(biên dịch được, các test đỏ)."""
    try:
        done = subprocess.run(TEST, capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        return True, ["(quá thời gian)"]
    log = done.stdout + done.stderr
    if "test result:" not in log:
        return False, re.findall(r"^error.*", log, re.M)[:3]
    failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", log, re.M)))
    if done.returncode != 0 and not failed:
        failed = ["(tiến trình test chết)"]
    return True, failed


def main(args):
    names = [a for a in args if not a.startswith("--")] or list(MUTANTS)
    changes = {name: edited(MUTANTS[name][1]) for name in names}
    print(f"{len(names)} đột biến, mọi đoạn cần thay khớp đúng một chỗ", flush=True)
    if "--check" in args:
        return 0
    built, failed = run()
    print(f"bản gốc: {'xanh' if built and not failed else f'ĐỎ {failed}'}", flush=True)
    if failed or not built:
        return 1
    alive = 0
    for name in names:
        before = {path: path.read_text(encoding="utf-8") for path in changes[name]}
        try:
            for path, text in changes[name].items():
                path.write_text(text, encoding="utf-8", newline="\n")
            built, failed = run()
        finally:
            for path, text in before.items():
                path.write_text(text, encoding="utf-8", newline="\n")
        verdict = "KHÔNG BIÊN DỊCH" if not built else "BỊ BẮT" if failed else "SỐNG"
        alive += verdict != "BỊ BẮT"
        print(f"{name} | {MUTANTS[name][0]} | {verdict} | {len(failed)} | {', '.join(failed)}", flush=True)
    print(f"không bị bắt: {alive}", flush=True)
    return 1 if alive else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
