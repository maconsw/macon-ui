//! Lõi runtime của UI (experimental).
//!
//! # Quy tắc định danh và reconcile
//! 1. Phần tử gốc có id `WidgetId::root()` (khóa của gốc, nếu có, bị bỏ qua).
//! 2. Con có `key` được định danh theo `(đường dẫn cha, key)`: đổi chỗ trong cùng cha KHÔNG đổi id nên
//!    state được giữ.
//! 3. Con không `key` được định danh theo `(đường dẫn cha, chỉ số trong các anh em không key)`: chèn hay
//!    xóa một anh em không key làm trượt id của các anh em không key đứng sau (state trượt theo vị trí).
//!    Anh em có key không được đếm vào chỉ số này.
//! 4. Id gồm cả đường dẫn cha: nếu cha không key bị trượt vị trí thì cả cây con của nó đổi id. Muốn state
//!    của cả cây con sống sót khi đổi chỗ, đặt `key` cho cha.
//! 5. Hai con cùng cha trùng `key` là lỗi có kiểu [`ReconcileError::DuplicateKey`] (không panic) và
//!    runtime giữ nguyên state cũ.
//!
//! Module này KHÔNG có layout, vẽ hay dựng `DisplayList`. Khi U5 thêm chỗ dựng `DisplayList`: chủ dự án
//! yêu cầu CHƯA áp dụng tối ưu "bỏ qua `draw` nếu `DisplayList` giống khung trước" ở Beta.

use crate::components::Element;
use crate::id::{Key, WidgetId};
use std::collections::HashSet;
use std::fmt;

/// [experimental] Lỗi khi dựng cây id/reconcile.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReconcileError {
    /// Hai con của cùng một cha có cùng `key`.
    DuplicateKey {
        /// Id của cha chứa các con trùng khóa.
        parent: WidgetId,
        /// Khóa bị trùng.
        key: Key,
    },
}

impl fmt::Display for ReconcileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateKey { parent, key } => {
                write!(f, "khóa `{}` trùng trong cùng cha {parent}", key.as_str())
            }
        }
    }
}

impl std::error::Error for ReconcileError {}

/// [experimental] Một widget trong cây sau khi gán id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWidget {
    /// Id ổn định.
    pub id: WidgetId,
    /// Tên loại widget (`ElementKind::tag`).
    pub tag: &'static str,
}

/// [experimental] Gán `WidgetId` cho mọi phần tử của cây theo thứ tự duyệt trước (cha trước con, con
/// theo thứ tự), áp dụng quy tắc ở đầu module. Duyệt bằng ngăn xếp tường minh nên cây rất sâu không làm
/// tràn ngăn xếp ở bước này.
pub fn resolve_ids<Msg>(root: &Element<Msg>) -> Result<Vec<ResolvedWidget>, ReconcileError> {
    let mut out = Vec::new();
    let mut stack = vec![(root, WidgetId::root())];
    while let Some((element, id)) = stack.pop() {
        out.push(ResolvedWidget {
            id: id.clone(),
            tag: element.tag(),
        });
        let mut seen: HashSet<&Key> = HashSet::new();
        let mut unkeyed = 0usize;
        let mut children = Vec::with_capacity(element.children().len());
        for child in element.children() {
            let child_id = match child.key() {
                Some(key) => {
                    if !seen.insert(key) {
                        return Err(ReconcileError::DuplicateKey {
                            parent: id,
                            key: key.clone(),
                        });
                    }
                    id.keyed_child(key.clone())
                }
                None => {
                    unkeyed += 1;
                    id.positional_child(unkeyed - 1)
                }
            };
            children.push((child, child_id));
        }
        stack.extend(children.into_iter().rev());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Element;
    use crate::id::{Key, WidgetId};

    type El = Element<()>;

    fn ids(root: &El) -> Vec<String> {
        resolve_ids(root)
            .expect("không trùng khóa")
            .iter()
            .map(|w| w.id.to_string())
            .collect()
    }

    #[test]
    fn lone_root_gets_root_id() {
        let w = resolve_ids(&El::label("x")).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].id, WidgetId::root());
        assert_eq!(w[0].tag, "label");
    }

    #[test]
    fn root_key_does_not_change_root_id() {
        let w = resolve_ids(&El::label("x").with_key("k")).unwrap();
        assert!(w[0].id.is_root());
    }

    #[test]
    fn unkeyed_children_are_identified_by_position_in_preorder() {
        let tree = El::column(vec![
            El::label("a"),
            El::row(vec![El::label("b")]),
            El::label("c"),
        ]);
        assert_eq!(ids(&tree), ["/", "/#0", "/#1", "/#1/#0", "/#2"]);
    }

    #[test]
    fn keyed_children_are_identified_by_key() {
        let tree = El::column(vec![
            El::label("a").with_key("a"),
            El::label("b").with_key("b"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@a", "/@b"]);
    }

    #[test]
    fn position_counts_only_unkeyed_siblings() {
        let tree = El::column(vec![
            El::label("k").with_key("k"),
            El::label("u0"),
            El::label("m").with_key("m"),
            El::label("u1"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@k", "/#0", "/@m", "/#1"]);
    }

    #[test]
    fn reordering_keyed_siblings_keeps_the_same_ids() {
        let a = El::column(vec![
            El::label("1").with_key("one"),
            El::label("2").with_key("two"),
        ]);
        let b = El::column(vec![
            El::label("2").with_key("two"),
            El::label("1").with_key("one"),
        ]);
        let mut ia = ids(&a);
        let mut ib = ids(&b);
        assert_ne!(ia, ib, "thứ tự duyệt khác nhau");
        ia.sort();
        ib.sort();
        assert_eq!(ia, ib);
    }

    #[test]
    fn duplicate_key_in_same_parent_is_a_typed_error() {
        let tree = El::column(vec![
            El::label("a").with_key("dup"),
            El::label("b"),
            El::label("c").with_key("dup"),
        ]);
        let err = resolve_ids(&tree).unwrap_err();
        assert_eq!(
            err,
            ReconcileError::DuplicateKey {
                parent: WidgetId::root(),
                key: Key::new("dup"),
            }
        );
        assert!(err.to_string().contains("dup"));
    }

    #[test]
    fn duplicate_key_is_reported_with_its_nested_parent() {
        let tree = El::column(vec![
            El::row(vec![
                El::label("a").with_key("d"),
                El::label("b").with_key("d"),
            ])
            .with_key("r"),
        ]);
        match resolve_ids(&tree).unwrap_err() {
            ReconcileError::DuplicateKey { parent, key } => {
                assert_eq!(parent.to_string(), "/@r");
                assert_eq!(key, Key::new("d"));
            }
        }
    }

    #[test]
    fn same_key_under_different_parents_is_fine() {
        let tree = El::column(vec![
            El::row(vec![El::label("a").with_key("x")]).with_key("p"),
            El::row(vec![El::label("b").with_key("x")]).with_key("q"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@p", "/@p/@x", "/@q", "/@q/@x"]);
    }
}
