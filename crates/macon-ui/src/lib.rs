//! Macon UI: API công khai và thư viện component. Ứng dụng chỉ cần `cargo add macon-ui`.
//!
//! Phụ thuộc `macon-engine` (repo riêng); engine không biết gì về crate này.

pub mod app;
pub mod callback;
pub mod capture;
pub mod components;
mod dispatch;
mod dock_model;
mod host;
pub mod icons;
pub mod id;
pub mod invalidation;
#[cfg(test)]
mod invalidation_model;
mod keyboard;
mod layout_types;
pub mod layouts;
pub mod paint;
mod painter;
mod retained;
#[cfg(test)]
mod retained_model;
pub mod runtime;
pub mod shortcuts;
#[cfg(test)]
mod split_model;
pub mod styles;
pub mod testing;
pub mod text_edit;
pub mod themes;
mod widget_state;
pub mod widgets;

// TODO: thay bằng `prelude` chọn lọc khi có API thật; hiện re-export cả engine để ứng dụng chỉ cần một dependency.
pub use macon_engine as engine;
