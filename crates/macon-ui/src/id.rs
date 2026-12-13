//! Định danh widget ổn định (experimental).
//!
//! `WidgetId` là đường dẫn từ gốc cây đến widget: mỗi đoạn (`Segment`) là khóa tường minh do người
//! dùng đặt (`Key`) hoặc vị trí trong số các anh em KHÔNG có khóa. Quy tắc reconcile dựa trên đó nằm ở
//! [`crate::runtime`].

use std::fmt;

/// Experimental: Khóa tường minh do người dùng đặt cho một widget, duy nhất trong cùng cha.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(String);

impl Key {
    /// Experimental: Tạo khóa từ chuỗi bất kỳ (kể cả rỗng).
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// Experimental: Nội dung khóa.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Key {
    fn from(key: &str) -> Self {
        Self::new(key)
    }
}

impl From<String> for Key {
    fn from(key: String) -> Self {
        Self(key)
    }
}

/// Experimental: Một đoạn của đường dẫn `WidgetId`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Segment {
    /// Widget có khóa: định danh theo khóa, không phụ thuộc vị trí.
    Keyed(Key),
    /// Widget không khóa: chỉ số tính trong các anh em không khóa (anh em có khóa không được đếm,
    /// nên đổi chỗ các widget có khóa không làm đổi id của widget không khóa).
    Positional(usize),
}

/// Experimental: Định danh ổn định của widget: đường dẫn cây (cha → con) gồm các `Segment`.
///
/// Hai `WidgetId` bằng nhau khi và chỉ khi cùng đường dẫn. Đoạn có khóa và đoạn theo vị trí không bao
/// giờ trùng nhau (khóa `"0"` khác vị trí `0`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct WidgetId {
    path: Vec<Segment>,
}

impl WidgetId {
    /// Experimental: Id của phần tử gốc (đường dẫn rỗng).
    pub fn root() -> Self {
        Self::default()
    }

    /// Experimental: Id của con có khóa `key` dưới widget này.
    #[must_use]
    pub fn keyed_child(&self, key: Key) -> Self {
        self.child(Segment::Keyed(key))
    }

    /// Experimental: Id của con không khóa thứ `index` (tính trong các anh em không khóa).
    #[must_use]
    pub fn positional_child(&self, index: usize) -> Self {
        self.child(Segment::Positional(index))
    }

    /// Experimental: Id của widget có đường dẫn toàn khóa: `from_keys(["main", "term"])` là `/@main/@term`.
    /// Dùng để hỏi một widget theo đường dẫn khóa (focus, click trong test) mà không phải dựng từng bước
    /// bằng [`WidgetId::keyed_child`]. Danh sách rỗng cho id của gốc.
    pub fn from_keys<I, K>(keys: I) -> Self
    where
        I: IntoIterator<Item = K>,
        K: Into<Key>,
    {
        keys.into_iter()
            .fold(Self::root(), |id, key| id.keyed_child(key.into()))
    }

    fn child(&self, segment: Segment) -> Self {
        let mut path = Vec::with_capacity(self.path.len() + 1);
        path.extend(self.path.iter().cloned());
        path.push(segment);
        Self { path }
    }

    /// Experimental: Đường dẫn từ gốc.
    pub fn path(&self) -> &[Segment] {
        &self.path
    }

    /// Experimental: Độ sâu (gốc = 0).
    pub fn depth(&self) -> usize {
        self.path.len()
    }

    /// Experimental: Có phải id của gốc không.
    pub fn is_root(&self) -> bool {
        self.path.is_empty()
    }

    /// Experimental: Id của cha; `None` với gốc.
    pub fn parent(&self) -> Option<Self> {
        let (_, rest) = self.path.split_last()?;
        Some(Self {
            path: rest.to_vec(),
        })
    }

    /// Experimental: Có phải hậu duệ thật sự (không tính chính nó) của `ancestor` không.
    pub fn is_descendant_of(&self, ancestor: &Self) -> bool {
        self.path.len() > ancestor.path.len() && self.path.starts_with(&ancestor.path)
    }
}

impl fmt::Display for WidgetId {
    /// Dạng `/#2/@ok`: `#n` là vị trí, `@khóa` là khóa; gốc là `/`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            return f.write_str("/");
        }
        for segment in &self.path {
            match segment {
                Segment::Keyed(key) => write!(f, "/@{}", key.as_str())?,
                Segment::Positional(i) => write!(f, "/#{i}")?,
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn root_has_empty_path() {
        let root = WidgetId::root();
        assert!(root.is_root());
        assert_eq!(root.depth(), 0);
        assert_eq!(root.parent(), None);
        assert_eq!(root.to_string(), "/");
    }

    #[test]
    fn same_path_same_id_different_path_different_id() {
        let root = WidgetId::root();
        assert_eq!(root.positional_child(0), root.positional_child(0));
        assert_ne!(root.positional_child(0), root.positional_child(1));
        assert_eq!(
            root.keyed_child(Key::new("a")),
            root.keyed_child(Key::from("a"))
        );
        assert_ne!(
            root.keyed_child(Key::new("a")),
            root.keyed_child(Key::new("b"))
        );
    }

    #[test]
    fn keyed_and_positional_segments_never_collide() {
        let root = WidgetId::root();
        assert_ne!(root.keyed_child(Key::new("0")), root.positional_child(0));
    }

    #[test]
    fn id_includes_whole_path() {
        let root = WidgetId::root();
        let a = root.positional_child(0).keyed_child(Key::new("x"));
        let b = root.positional_child(1).keyed_child(Key::new("x"));
        assert_ne!(a, b);
        assert_eq!(a.depth(), 2);
    }

    #[test]
    fn parent_and_descendant() {
        let root = WidgetId::root();
        let p = root.keyed_child(Key::new("p"));
        let c = p.positional_child(3);
        assert_eq!(c.parent(), Some(p.clone()));
        assert!(c.is_descendant_of(&p));
        assert!(c.is_descendant_of(&root));
        assert!(!c.is_descendant_of(&c), "id không là hậu duệ của chính nó");
        assert!(!p.is_descendant_of(&c));
        assert!(!root.positional_child(1).is_descendant_of(&p));
    }

    #[test]
    fn display_is_readable_and_distinguishes_segments() {
        let id = WidgetId::root()
            .positional_child(2)
            .keyed_child(Key::new("ok"));
        assert_eq!(id.to_string(), "/#2/@ok");
    }

    #[test]
    fn from_keys_builds_a_fully_keyed_path() {
        let id = WidgetId::from_keys(["main", "term"]);
        assert_eq!(id.to_string(), "/@main/@term");
        assert_eq!(
            id,
            WidgetId::root()
                .keyed_child(Key::new("main"))
                .keyed_child(Key::new("term"))
        );
        assert_eq!(WidgetId::from_keys(Vec::<&str>::new()), WidgetId::root());
        assert_eq!(
            WidgetId::from_keys(vec![String::from("a")]),
            WidgetId::root().keyed_child(Key::new("a"))
        );
    }

    #[test]
    fn usable_as_hash_key() {
        let mut set = HashSet::new();
        set.insert(WidgetId::root().positional_child(0));
        assert!(set.contains(&WidgetId::root().positional_child(0)));
        assert!(!set.contains(&WidgetId::root().positional_child(1)));
    }
}
