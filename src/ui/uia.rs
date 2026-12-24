//! Windows UI Automation adapter for declarative runtime snapshots.
//!
//! AccessKit owns the COM provider, UIA patterns and their lifetime. Ningora
//! only supplies an immutable semantic tree and performs requests posted back
//! to the host window's thread.

use std::{collections::HashMap, ffi::c_void};

use accesskit::{
    Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Live, Node,
    NodeId as AkId, Role, Toggled, Tree, TreeId, TreeUpdate,
};
use accesskit_windows::{
    Adapter, HWND as AccessHwnd, LPARAM as AccessLparam, WPARAM as AccessWparam,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use super::a11y::{
    AccessibilityAction, AccessibilityNode, AccessibilityRequest, AccessibilityRole,
};

/// Posted by the UIA adapter thread to the thread that owns the host window.
/// `lparam` is an owned `Box<AccessibilityRequest>` until the window consumes it.
pub(crate) const ACTION_MESSAGE: u32 = WM_APP + 0x42;

pub(crate) fn take_action(lparam: isize) -> Option<AccessibilityRequest> {
    let pointer = lparam as *mut AccessibilityRequest;
    if pointer.is_null() {
        return None;
    }
    // SAFETY: ACTION_MESSAGE is posted only by ActionRouter::do_action with
    // this allocation, and consumed once by the owning window thread.
    Some(unsafe { *Box::from_raw(pointer) })
}

struct ActionRouter {
    hwnd: isize,
}

// SAFETY: the raw window handle is only posted to, never dereferenced here.
// PostMessageW is safe to call from any thread; the request owns its payload.
unsafe impl Send for ActionRouter {}

impl ActionHandler for ActionRouter {
    fn do_action(&mut self, request: ActionRequest) {
        let action = match (request.action, request.data) {
            (Action::Click, _) => AccessibilityAction::Click,
            (Action::Focus, _) => AccessibilityAction::Focus,
            (Action::Increment, _) => AccessibilityAction::Increment,
            (Action::Decrement, _) => AccessibilityAction::Decrement,
            (Action::SetValue, Some(ActionData::Value(value))) => {
                AccessibilityAction::SetValue(String::from(value))
            }
            (Action::SetValue, Some(ActionData::NumericValue(value))) => {
                AccessibilityAction::SetNumericValue(value as f32)
            }
            _ => return,
        };
        let request = Box::new(AccessibilityRequest {
            node: request.target_node.0,
            action,
        });
        let payload = Box::into_raw(request);
        // SAFETY: hwnd belongs to this process. On success the UI thread owns
        // and frees payload; on failure ownership remains here and is released.
        let posted = unsafe {
            PostMessageW(
                HWND(self.hwnd as *mut c_void),
                ACTION_MESSAGE,
                WPARAM(0),
                LPARAM(payload as isize),
            )
        };
        if posted.is_err() {
            // SAFETY: PostMessageW failed, so no receiving thread can own the allocation.
            drop(unsafe { Box::from_raw(payload) });
        }
    }
}

struct Published {
    title: String,
    scale: f32,
    nodes: Vec<AccessibilityNode>,
}

impl Published {
    fn update(&self) -> TreeUpdate {
        let root_id = AkId(0);
        let mut root = Node::new(Role::Window);
        root.set_label(self.title.clone());
        let mut nodes: Vec<(AkId, Node)> = vec![(root_id, root)];
        let mut indices: HashMap<u64, usize> = HashMap::new();
        for (position, snapshot) in self.nodes.iter().enumerate() {
            let id = AkId(snapshot.id.raw());
            let node = describe(snapshot, self.scale);
            nodes.push((id, node));
            indices.insert(snapshot.id.raw(), position + 1);
        }
        for snapshot in &self.nodes {
            let id = AkId(snapshot.id.raw());
            let owner = snapshot
                .parent
                .and_then(|parent| indices.get(&parent.raw()).copied())
                .unwrap_or(0);
            nodes[owner].1.push_child(id);
        }
        let focus = self
            .nodes
            .iter()
            .find(|snapshot| snapshot.focused)
            .map_or(root_id, |snapshot| AkId(snapshot.id.raw()));
        TreeUpdate {
            nodes,
            tree: Some(Tree::new(root_id)),
            tree_id: TreeId::ROOT,
            focus,
        }
    }
}

impl ActivationHandler for Published {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        Some(self.update())
    }
}

fn describe(snapshot: &AccessibilityNode, scale: f32) -> Node {
    use AccessibilityRole as R;
    let role = match snapshot.role {
        R::Group => Role::GenericContainer,
        R::Text => Role::Label,
        R::Button => Role::Button,
        R::Dialog => Role::Dialog,
        R::Status => Role::Status,
        R::Tab => Role::Tab,
        R::Disclosure { .. } => Role::Button,
        R::Option => Role::ListBoxOption,
        R::Progress => Role::ProgressIndicator,
        R::Switch | R::Checkbox { .. } => Role::CheckBox,
        R::Radio => Role::RadioButton,
        R::Slider => Role::Slider,
        R::TextInput => Role::TextInput,
        R::TextArea => Role::MultilineTextInput,
        R::Swatch => Role::ColorWell,
        R::Divider => Role::Splitter,
        R::Custom => Role::GenericContainer,
    };
    let mut node = Node::new(role);
    if let R::Disclosure { expanded } = snapshot.role {
        node.set_expanded(expanded);
    }
    if snapshot.role == R::Dialog {
        node.set_modal();
    }
    if snapshot.role == R::Status {
        node.set_live(Live::Polite);
    }
    let bounds = snapshot.bounds;
    node.set_bounds(accesskit::Rect {
        x0: f64::from(bounds.x) * f64::from(scale),
        y0: f64::from(bounds.y) * f64::from(scale),
        x1: f64::from(bounds.right()) * f64::from(scale),
        y1: f64::from(bounds.bottom()) * f64::from(scale),
    });
    match snapshot.role {
        R::Text => node.set_value(snapshot.name.clone()),
        _ => node.set_label(snapshot.name.clone()),
    }
    if let Some(description) = &snapshot.description {
        node.set_description(description.clone());
    }
    if let Some(key) = &snapshot.key {
        node.set_author_id(key.clone());
    }
    if let Some(value) = &snapshot.value {
        node.set_value(value.clone());
    }
    if let Some(number) = snapshot.numeric_value {
        node.set_numeric_value(f64::from(number));
        node.set_min_numeric_value(0.0);
        node.set_max_numeric_value(1.0);
        if snapshot.role == R::Slider {
            node.set_numeric_value_step(0.05);
        }
    }
    if matches!(snapshot.role, R::Checkbox { mixed: true }) {
        node.set_toggled(Toggled::Mixed);
    } else if let Some(checked) = snapshot.checked {
        node.set_toggled(Toggled::from(checked));
    }
    if let Some(selected) = snapshot.selected {
        node.set_selected(selected);
    }
    if !snapshot.enabled {
        node.set_disabled();
    }
    let clickable = matches!(
        snapshot.role,
        R::Button
            | R::Tab
            | R::Switch
            | R::Checkbox { .. }
            | R::Radio
            | R::Disclosure { .. }
            | R::Option
    );
    let focusable = clickable || matches!(snapshot.role, R::Slider | R::TextInput | R::TextArea);
    if snapshot.focused || (snapshot.enabled && focusable) {
        node.add_action(Action::Focus);
    }
    // AccessKit maps Select on a selected TabItem to Click. Button keeps
    // Invoke; Tab deliberately exposes SelectionItem for selected state.
    if snapshot.enabled && clickable {
        node.add_action(Action::Click);
    }
    if snapshot.enabled && matches!(snapshot.role, R::Slider) {
        node.add_action(Action::Increment);
        node.add_action(Action::Decrement);
    }
    if snapshot.enabled && matches!(snapshot.role, R::Slider | R::TextInput | R::TextArea) {
        node.add_action(Action::SetValue);
    }
    node
}

/// Owns the AccessKit adapter for one product window. All methods except the
/// adapter's cross-thread action callback are invoked on the window thread.
pub(crate) struct AccessibilityBridge {
    adapter: Adapter,
    published: Published,
}

impl AccessibilityBridge {
    pub(crate) fn new(hwnd: isize) -> Self {
        Self {
            adapter: Adapter::new(
                AccessHwnd(hwnd as *mut c_void),
                false,
                ActionRouter { hwnd },
            ),
            published: Published {
                title: String::new(),
                scale: 1.0,
                nodes: Vec::new(),
            },
        }
    }

    /// Like `get_object`, UIA notifications must not run under the app/adapter borrow.
    /// Update the tree and return UIA events for raising AFTER the caller has
    /// released its own window/app borrows. Raising can synchronously deliver
    /// WM_GETOBJECT and paint messages which need those borrows again.
    pub(crate) fn publish(
        &mut self,
        dpi: u32,
        title: &str,
        nodes: &[AccessibilityNode],
    ) -> Option<accesskit_windows::QueuedEvents> {
        self.published.title = title.to_owned();
        self.published.scale = dpi as f32 / 96.0;
        self.published.nodes = nodes.to_vec();
        // Borrow disjoint fields so the update closure can read the published tree.
        let Self { adapter, published } = self;
        adapter.update_if_active(|| published.update())
    }

    /// Returns AccessKit's deferred activation result. The caller MUST drop
    /// its adapter/app borrow before converting it: conversion may call UIA and
    /// synchronously deliver a nested WM_GETOBJECT, which needs the adapter.
    pub(crate) fn get_object(
        &mut self,
        wparam: usize,
        lparam: isize,
    ) -> Option<impl Into<accesskit_windows::LRESULT>> {
        self.adapter.handle_wm_getobject(
            AccessWparam(wparam),
            AccessLparam(lparam),
            &mut self.published,
        )
    }

    /// Caller raises the returned events after releasing the app state borrow.
    pub(crate) fn update_window_focus_state(
        &mut self,
        focused: bool,
    ) -> Option<accesskit_windows::QueuedEvents> {
        self.adapter.update_window_focus_state(focused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Rect;
    use crate::ui::NodeId;

    fn snapshot(raw: u64, parent: Option<u64>, role: AccessibilityRole) -> AccessibilityNode {
        AccessibilityNode {
            id: NodeId::from_raw(raw),
            parent: parent.map(NodeId::from_raw),
            key: Some(format!("node-{raw}")),
            role,
            name: "示例控件".into(),
            description: Some("辅助说明".into()),
            value: None,
            numeric_value: None,
            checked: None,
            selected: None,
            enabled: true,
            focused: false,
            bounds: Rect::new(20.0, 30.0, 160.0, 64.0),
            visible: true,
        }
    }

    #[test]
    fn published_tree_maps_roles_states_bounds_and_focus_in_physical_pixels() {
        let group = snapshot(10, None, AccessibilityRole::Group);
        let mut save = snapshot(11, Some(10), AccessibilityRole::Button);
        save.focused = true;
        let mut toggle = snapshot(12, Some(10), AccessibilityRole::Switch);
        toggle.checked = Some(true);
        let mut slider = snapshot(13, Some(10), AccessibilityRole::Slider);
        slider.numeric_value = Some(0.25);
        slider.value = Some("25%".into());
        let mut edit = snapshot(14, Some(10), AccessibilityRole::TextInput);
        edit.value = Some("风扇".into());
        let mut disabled = snapshot(15, Some(10), AccessibilityRole::Button);
        disabled.enabled = false;
        let heading = snapshot(16, Some(10), AccessibilityRole::Text);
        let published = Published {
            title: "测试面板".into(),
            scale: 1.25,
            nodes: vec![group, save, toggle, slider, edit, disabled, heading],
        };
        let update = published.update();
        assert_eq!(update.nodes.len(), 8);
        assert_eq!(update.focus, AkId(11));
        assert_eq!(update.nodes[0].1.children(), &[AkId(10)]);
        let group = &update.nodes[1].1;
        assert_eq!(group.role(), Role::GenericContainer);
        assert_eq!(
            group.children(),
            &[AkId(11), AkId(12), AkId(13), AkId(14), AkId(15), AkId(16)]
        );
        let save = &update.nodes[2].1;
        assert_eq!(save.role(), Role::Button);
        assert_eq!(save.label(), Some("示例控件"));
        assert!(save.supports_action(Action::Click));
        assert!(save.supports_action(Action::Focus));
        assert_eq!(
            save.bounds(),
            Some(accesskit::Rect {
                x0: 25.0,
                y0: 37.5,
                x1: 225.0,
                y1: 117.5
            })
        );
        let toggle = &update.nodes[3].1;
        assert_eq!(toggle.role(), Role::CheckBox);
        assert_eq!(toggle.toggled(), Some(Toggled::True));
        let slider = &update.nodes[4].1;
        assert_eq!(slider.role(), Role::Slider);
        assert_eq!(slider.numeric_value(), Some(0.25));
        assert_eq!(slider.max_numeric_value(), Some(1.0));
        assert!(slider.supports_action(Action::SetValue));
        assert!(slider.supports_action(Action::Increment));
        assert!(slider.supports_action(Action::Decrement));
        let edit = &update.nodes[5].1;
        assert_eq!(edit.role(), Role::TextInput);
        assert_eq!(edit.value(), Some("风扇"));
        let disabled = &update.nodes[6].1;
        assert!(disabled.is_disabled());
        assert!(!disabled.supports_action(Action::Click));
        let heading = &update.nodes[7].1;
        assert_eq!(heading.role(), Role::Label);
        assert_eq!(heading.value(), Some("示例控件"));
        let mut activation = published;
        let initial = ActivationHandler::request_initial_tree(&mut activation);
        assert!(initial.is_some_and(|tree| tree.tree.is_some()));
    }

    #[test]
    fn progress_and_inline_select_expose_read_only_values_and_choice_state() {
        let mut bar = snapshot(22, None, AccessibilityRole::Progress);
        bar.numeric_value = Some(0.4);
        let node = describe(&bar, 1.0);
        assert_eq!(node.role(), Role::ProgressIndicator);
        assert!(!node.supports_action(Action::SetValue));
        assert!(!node.supports_action(Action::Focus));
        let button = snapshot(23, None, AccessibilityRole::Disclosure { expanded: true });
        let node = describe(&button, 1.0);
        assert_eq!(node.is_expanded(), Some(true));
        assert!(node.supports_action(Action::Click));
        let mut option = snapshot(24, None, AccessibilityRole::Option);
        option.selected = Some(true);
        let node = describe(&option, 1.0);
        assert_eq!(node.role(), Role::ListBoxOption);
        assert_eq!(node.is_selected(), Some(true));
        assert!(node.supports_action(Action::Click));
    }

    #[test]
    fn selected_tab_exposes_selection_and_focus_instead_of_toggle() {
        let mut tab = snapshot(17, None, AccessibilityRole::Tab);
        tab.name = "设置".into();
        tab.selected = Some(true);
        let node = describe(&tab, 1.25);
        assert_eq!(node.role(), Role::Tab);
        assert_eq!(node.label(), Some("设置"));
        assert_eq!(node.is_selected(), Some(true));
        assert!(node.supports_action(Action::Click));
        assert!(node.supports_action(Action::Focus));
        assert!(!node.supports_action(Action::SetValue));
        assert!(!node.is_disabled());
    }

    #[test]
    fn dialog_role_is_modal_and_not_an_actionable_button() {
        let mut dialog = snapshot(18, None, AccessibilityRole::Dialog);
        dialog.name = "发现新版本".into();
        dialog.description = Some("是否下载并安装更新？".into());
        let node = describe(&dialog, 1.25);
        assert_eq!(node.role(), Role::Dialog);
        assert!(node.is_modal());
        assert_eq!(node.label(), Some("发现新版本"));
        assert_eq!(node.description(), Some("是否下载并安装更新？"));
        assert!(!node.supports_action(Action::Click));
        assert!(!node.supports_action(Action::Focus));
    }

    #[test]
    fn status_role_is_a_polite_live_region_without_actions() {
        let mut status = snapshot(19, None, AccessibilityRole::Status);
        status.name = "已应用刷新间隔".into();
        let node = describe(&status, 1.0);
        assert_eq!(node.role(), Role::Status);
        assert_eq!(node.label(), Some("已应用刷新间隔"));
        assert_eq!(node.live(), Some(Live::Polite));
        assert!(!node.supports_action(Action::Click));
        assert!(!node.supports_action(Action::Focus));
    }

    #[test]
    fn checkbox_and_radio_roles_map_to_uia_controls() {
        let mut unchecked = snapshot(20, None, AccessibilityRole::Checkbox { mixed: false });
        unchecked.name = "Enable logs".into();
        unchecked.checked = Some(false);
        let node = describe(&unchecked, 1.0);
        assert_eq!(node.role(), Role::CheckBox);
        assert_eq!(node.toggled(), Some(Toggled::False));
        assert!(node.supports_action(Action::Click));
        assert!(node.supports_action(Action::Focus));

        let mut mixed = snapshot(21, None, AccessibilityRole::Checkbox { mixed: true });
        mixed.name = "Select all".into();
        mixed.checked = Some(false);
        let node = describe(&mixed, 1.0);
        assert_eq!(node.role(), Role::CheckBox);
        assert_eq!(node.toggled(), Some(Toggled::Mixed));

        let mut radio = snapshot(22, None, AccessibilityRole::Radio);
        radio.name = "Fast".into();
        radio.selected = Some(true);
        radio.checked = Some(true);
        let node = describe(&radio, 1.0);
        assert_eq!(node.role(), Role::RadioButton);
        assert_eq!(node.is_selected(), Some(true));
        assert!(node.supports_action(Action::Click));
        assert!(node.supports_action(Action::Focus));
    }
}
