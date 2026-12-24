//! Ningora — a Windows Fluent UI component kit built on Direct2D/DirectWrite.
//! Start with [`App`] and [`prelude`] for a single declarative window.
//! Use [`frame::Scene`] for custom input, rendering and animation behavior.
//!
//! Tokens and motion timings are ported from the BatteryTray studio window.
//!
//! Run the gallery with: cargo run --bin ningora-gallery
//! The gallery and App share the same [`frame::run_scene`] host.
//!
#![doc = include_str!("../docs/tutorial.md")]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod anim;
pub mod app;
pub mod clipboard;
pub mod debug;
#[cfg(feature = "file-dialog")]
pub mod file_dialog;
pub mod frame;
pub mod geom;
#[cfg(feature = "device-widgets")]
pub mod glyph;
pub mod hitch;
pub mod interact;
pub mod paint;
pub mod prelude;
pub mod text_edit;
pub mod theme;
#[cfg(feature = "device-widgets")]
mod tray_icon;
pub mod ui;
pub mod widgets;

pub use anim::{AnimationManager, Motion};
pub use app::{testing, App, AppSender, BoxedApp, Context, Dialog, ViewContext};
#[cfg(feature = "backdrop")]
pub use frame::Backdrop;
pub use interact::{Modifiers, MouseButton};
pub use testing::TestApp;
pub use theme::{Theme, ThemeMode, ThemeTokens, ACCENTS};

/// Application startup result, matching [`frame::run_scene`].
pub type Result<T> = std::result::Result<T, String>;
