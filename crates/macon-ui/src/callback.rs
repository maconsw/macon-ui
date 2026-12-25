//! A cloneable and comparable closure, so that the [`Element`](crate::components::Element) description tree stays
//! `Clone + PartialEq + Debug + Send + Sync` when a widget needs to carry a function (e.g. `on_change`).

use std::fmt;
use std::sync::Arc;

/// Experimental: An `Fn(T) -> R` closure wrapped in an `Arc`.
///
/// - `Clone`: clones the `Arc` pointer (not the closure).
/// - `PartialEq`: compares **addresses** (`Arc::ptr_eq`). Two `Callback`s cloned from each other are equal;
///   two closures created separately with [`Callback::new`] are always different, even with identical code. So a
///   `view()` that builds a new closure every frame yields a tree "different" from the old one.
/// - `Debug`: prints only `Callback(..)`.
/// - `Send + Sync`: required of the closure, which keeps `Element<Msg>` `Send + Sync`.
pub struct Callback<T, R>(Arc<dyn Fn(T) -> R + Send + Sync>);

impl<T, R> Callback<T, R> {
    /// Experimental: Wraps a closure.
    pub fn new(f: impl Fn(T) -> R + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }

    /// Experimental: Calls the closure.
    pub fn call(&self, value: T) -> R {
        (self.0)(value)
    }
}

impl<T, R> Clone for Callback<T, R> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T, R> PartialEq for Callback<T, R> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T, R> fmt::Debug for Callback<T, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Callback(..)")
    }
}
