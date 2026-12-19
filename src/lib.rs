//! Ningora — a Windows Fluent UI component kit built directly on
//! Direct2D/DirectWrite in immediate mode. No widget tree, no retained state:
//! a scene closure paints each frame from tokens and animation values.
//!
//! Tokens and motion timings are ported from the BatteryTray studio window.
//!
//! Run the gallery with: cargo run --bin ningora-gallery
//! The showcase and its own window host live in `src/bin/ningora-gallery/`,
//! outside this library's API.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod anim;
pub mod clipboard;
pub mod frame;
pub mod geom;
pub mod glyph;
pub mod hitch;
pub mod interact;
pub mod paint;
pub mod text_edit;
pub mod theme;
mod tray_icon;
pub mod ui;
pub mod widgets;

pub use anim::AnimationManager;
pub use theme::{Theme, ThemeMode, ACCENTS};
