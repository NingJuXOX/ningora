//! Declarative, CSS-like UI layer built on headless flex layout.
//!
//! Phase 1 exposes the style vocabulary and headless `compute_layout`; the
//! stateful widget runtime builds on these types without changing the legacy
//! immediate-mode widgets.

pub mod a11y;
pub mod layout;
pub mod runtime;
#[cfg(windows)]
pub(crate) mod uia;
pub mod view;

pub use crate::interact::CheckMark;
pub use a11y::{AccessibilityAction, AccessibilityNode, AccessibilityRequest, AccessibilityRole};
pub use runtime::{NodeId, Ui, UiEvent};
pub use view::{BadgeTone, ImageData, ImageFit, TextAlign, TextFilter, View};

pub use layout::{
    compute_layout, Align, Dimension, Direction, Edges, FontRole, GridColumns, Justify, LayoutBox,
    LayoutElement, Size2, Style, TextMeasure, TextRequest,
};
