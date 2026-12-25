//! Stable widget identity (experimental).
//!
//! `WidgetId` is the path from the tree root to a widget: each segment (`Segment`) is an explicit key set by the user
//! (`Key`) or a position among the siblings WITHOUT a key. The reconcile rules based on it are in
//! [`crate::runtime`].

use std::fmt;

/// Experimental: An explicit key the user gives a widget, unique within the same parent.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(String);

impl Key {
    /// Experimental: Creates a key from any string (including empty).
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }

    /// Experimental: The key's content.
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

/// Experimental: A segment of a `WidgetId` path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Segment {
    /// A widget with a key: identified by key, independent of position.
    Keyed(Key),
    /// A widget without a key: index counted among keyless siblings (keyed siblings are not counted,
    /// so reordering keyed widgets does not change keyless widgets' ids).
    Positional(usize),
}

/// Experimental: A widget's stable identity: a tree path (parent → child) of `Segment`s.
///
/// Two `WidgetId`s are equal if and only if they have the same path. A keyed segment and a positional segment never
/// collide (key `"0"` differs from position `0`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct WidgetId {
    path: Vec<Segment>,
}

impl WidgetId {
    /// Experimental: The root element's id (empty path).
    pub fn root() -> Self {
        Self::default()
    }

    /// Experimental: The id of the child with key `key` under this widget.
    #[must_use]
    pub fn keyed_child(&self, key: Key) -> Self {
        self.child(Segment::Keyed(key))
    }

    /// Experimental: The id of the `index`-th keyless child (counted among keyless siblings).
    #[must_use]
    pub fn positional_child(&self, index: usize) -> Self {
        self.child(Segment::Positional(index))
    }

    /// Experimental: The id of the widget with an all-key path: `from_keys(["main", "term"])` is `/@main/@term`.
    /// Used to query a widget by key path (focus, click in tests) without building step by step
    /// with [`WidgetId::keyed_child`]. An empty list gives the root's id.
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

    /// Experimental: The path from the root.
    pub fn path(&self) -> &[Segment] {
        &self.path
    }

    /// Experimental: The depth (root = 0).
    pub fn depth(&self) -> usize {
        self.path.len()
    }

    /// Experimental: Whether this is the root's id.
    pub fn is_root(&self) -> bool {
        self.path.is_empty()
    }

    /// Experimental: The parent's id; `None` for the root.
    pub fn parent(&self) -> Option<Self> {
        let (_, rest) = self.path.split_last()?;
        Some(Self {
            path: rest.to_vec(),
        })
    }

    /// Experimental: Whether this is a true descendant (not itself) of `ancestor`.
    pub fn is_descendant_of(&self, ancestor: &Self) -> bool {
        self.path.len() > ancestor.path.len() && self.path.starts_with(&ancestor.path)
    }
}

impl fmt::Display for WidgetId {
    /// The form `/#2/@ok`: `#n` is a position, `@key` is a key; the root is `/`.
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
