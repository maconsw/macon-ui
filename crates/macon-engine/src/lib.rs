//! Macon Engine: lõi GUI. Không phụ thuộc `macon-ui`.
//!
//! Các module là ranh giới trách nhiệm, chưa phải crate riêng; tách crate khi ranh giới lộ ra từ code.

pub mod events;
pub mod layout;
pub mod platform;
pub mod render;
pub mod state;
pub mod text;
pub mod widget;
