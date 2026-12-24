//! Windowless accessibility semantics for declarative views.
//!
//! This is the data layer a platform accessibility provider (for example UI
//! Automation) can expose. It describes the last layout; it does not register
//! an OS provider or send announcements by itself.

use super::runtime::NodeId;
use crate::geom::Rect;

/// Semantic control type, independent of its painted appearance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccessibilityRole {
    Group,
    Text,
    Button,
    /// A modal dialog: the platform adapter marks it modal; the host owns its
    /// child controls and must expose only this subtree while it is open.
    Dialog,
    /// A transient, non-interactive status message. Platform adapters expose
    /// it as a polite live region so newly shown or changed text can be read.
    Status,
    /// A tab in a host-owned navigation strip; selected state is meaningful.
    Tab,
    /// Toggle button at the top of an inline selection list.
    Disclosure {
        expanded: bool,
    },
    Option,
    /// Determinate for a bar, indeterminate for a spinner.
    Progress,
    Switch,
    /// Two-state or indeterminate checkbox (`mixed == true`).
    Checkbox {
        mixed: bool,
    },
    /// Mutually exclusive choice within a group of siblings.
    Radio,
    Slider,
    TextInput,
    TextArea,
    Swatch,
    Divider,
    Custom,
}

/// Snapshot of one view node after layout and interaction state collection.
/// Bounds are in window DIP coordinates. `visible` means at least part of the
/// rectangle intersects the current viewport; offscreen nodes stay in the tree
/// so a screen reader can follow keyboard focus into a scrolled region.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessibilityNode {
    pub id: NodeId,
    pub parent: Option<NodeId>,
    pub key: Option<String>,
    pub role: AccessibilityRole,
    /// Authored accessible name, or the best control-owned fallback (button
    /// caption, text content, placeholder, then explicit key).
    pub name: String,
    pub description: Option<String>,
    /// Text shown by edits, or a percentage string for sliders.
    pub value: Option<String>,
    /// Slider position in 0..=1 for range-value providers.
    pub numeric_value: Option<f32>,
    /// Switch state; `None` for other roles.
    pub checked: Option<bool>,
    /// Selection state for a choice or currently chosen item, when applicable.
    pub selected: Option<bool>,
    pub enabled: bool,
    pub focused: bool,
    pub bounds: Rect,
    pub visible: bool,
}

/// Platform-neutral action requested by an assistive technology. The host
/// posts it onto its UI thread so the scene and runtime stay single-threaded.
#[derive(Clone, Debug, PartialEq)]
pub enum AccessibilityAction {
    Focus,
    Click,
    SetValue(String),
    SetNumericValue(f32),
    /// Increase or decrease a bounded numeric control by its declared small step.
    Increment,
    Decrement,
}

/// Owned request transferred from the UIA adapter to the window thread.
#[derive(Clone, Debug, PartialEq)]
pub struct AccessibilityRequest {
    pub node: u64,
    pub action: AccessibilityAction,
}
