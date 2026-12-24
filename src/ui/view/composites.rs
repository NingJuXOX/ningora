//! Convenience builders. Application state, including selection, stays in M's owner.
use super::{AccessibilityRole, Align, NodeKind, Rc, Style, View};

#[cfg(test)]
mod tests;

impl<M> View<M> {
    fn labels(title: &str, description: &str) -> Self {
        let labels = Self::column().child(Self::text(title));
        if description.is_empty() {
            labels
        } else {
            labels.gap(4.0).child(Self::caption(description))
        }
    }

    /// A label and optional hint beside an arbitrary control. The control
    /// inherits missing accessible metadata. Stack below 360 DIP by default.
    pub fn setting_row(title: &str, description: &str, mut control: Self) -> Self {
        control
            .accessible_name
            .get_or_insert_with(|| title.to_owned());
        if !description.is_empty() {
            control
                .accessible_description
                .get_or_insert_with(|| description.to_owned());
        }
        Self::row()
            .child(Self::labels(title, description).grow(1.0))
            .child(control.shrink(0.0))
            .gap(12.0)
            .align_items(Align::Center)
            .stack_below(360.0)
    }

    /// The whole labeled row is one clickable, focusable switch.
    pub fn switch_row(title: &str, description: &str, value: bool, action: M) -> Self {
        let mut row = Self::new(
            NodeKind::SwitchRow {
                value,
                action: Some(Rc::new(action)),
            },
            Style::row(),
        )
        .accessible_name(title)
        .child(Self::labels(title, description).grow(1.0))
        .child(Self::column().width(46.0).height(26.0).shrink(0.0))
        .gap(12.0)
        .align_items(Align::Center);
        if !description.is_empty() {
            row = row.accessible_description(description);
        }
        row
    }

    /// A section heading and a themed card containing the supplied view.
    pub fn section(title: &str, content: Self) -> Self {
        Self::column()
            .gap(10.0)
            .child(Self::title(title))
            .child(Self::card(content))
    }

    /// A centered placeholder. An empty description omits the second line.
    pub fn empty_state(title: &str, description: &str) -> Self {
        Self::center(Self::labels(title, description).align_items(Align::Center)).padding(24.0)
    }

    fn choice(label: String, message: M, semantic: AccessibilityRole, selected: bool) -> Self {
        let mut view = Self::button(label, message);
        if let NodeKind::Button { semantic: role, .. } = &mut view.kind {
            *role = semantic;
        }
        if matches!(semantic, AccessibilityRole::Tab | AccessibilityRole::Option) {
            view = view.accessible_selected(selected);
        }
        if selected {
            view.primary()
        } else {
            view
        }
    }

    /// Horizontal tabs, selected by zero-based index. Arrow keys change tabs.
    pub fn tabs<L: Into<String>>(selected: usize, items: impl IntoIterator<Item = (L, M)>) -> Self {
        let tabs = Self::navigation(selected, items);
        let threshold = (tabs.children.len() as f32 * 70.0 - 6.0).max(0.0);
        tabs.style(Style::row().gap(6.0)).stack_below(threshold)
    }

    /// A vertical list of page choices. Each item supplies its own message.
    pub fn navigation<L: Into<String>>(
        selected: usize,
        items: impl IntoIterator<Item = (L, M)>,
    ) -> Self {
        Self::column()
            .gap(6.0)
            .children(items.into_iter().enumerate().map(|(i, (label, msg))| {
                Self::choice(label.into(), msg, AccessibilityRole::Tab, i == selected)
            }))
    }

    /// A controlled inline dropdown. Toggle `expanded` on the header message.
    /// On an option message, change the selection and close the list.
    /// Options participate in page scrolling and never cover other controls.
    pub fn select<L: Into<String>>(
        selected: usize,
        expanded: bool,
        toggle: M,
        items: impl IntoIterator<Item = (L, M)>,
    ) -> Self {
        let items: Vec<(String, M)> = items
            .into_iter()
            .map(|(label, msg)| (label.into(), msg))
            .collect();
        let label = items.get(selected).map_or("—", |(label, _)| label.as_str());
        let expanded = expanded && !items.is_empty();
        let arrow = if expanded { "▴" } else { "▾" };
        let header = Self::choice(
            format!("{label}  {arrow}"),
            toggle,
            AccessibilityRole::Disclosure { expanded },
            false,
        )
        .accessible_name(label)
        .disabled(items.is_empty());
        let list = Self::column().gap(4.0).child(header);
        if !expanded {
            return list;
        }
        list.children(items.into_iter().enumerate().map(|(i, (label, msg))| {
            Self::choice(label, msg, AccessibilityRole::Option, i == selected)
        }))
    }

    /// A vertical group of mutually exclusive radio buttons.
    /// Arrow keys move selection within the group.
    pub fn radio_group<L: Into<String>>(
        selected: usize,
        items: impl IntoIterator<Item = (L, M)>,
    ) -> Self {
        Self::column().gap(6.0).children(
            items
                .into_iter()
                .enumerate()
                .map(|(i, (label, msg))| Self::radio(i == selected, label, msg)),
        )
    }

    /// A controlled floating dropdown overlay. Unlike [`Self::select`], opening
    /// this list floats above surrounding controls without reflowing the page.
    pub fn dropdown<L: Into<String>>(
        selected: usize,
        open: bool,
        toggle: M,
        items: impl IntoIterator<Item = (L, M)>,
    ) -> Self
    where
        M: Clone,
    {
        let items: Vec<(String, M)> = items
            .into_iter()
            .map(|(label, msg)| (label.into(), msg))
            .collect();
        let label = items.get(selected).map_or("—", |(label, _)| label.as_str());
        let expanded = open && !items.is_empty();
        let arrow = if expanded { "▴" } else { "▾" };
        let header = Self::choice(
            format!("{label}  {arrow}"),
            toggle.clone(),
            AccessibilityRole::Disclosure { expanded },
            false,
        )
        .accessible_name(label)
        .disabled(items.is_empty());
        let list =
            Self::column()
                .padding(6.0)
                .gap(4.0)
                .children(items.into_iter().enumerate().map(|(i, (label, msg))| {
                    Self::choice(label, msg, AccessibilityRole::Option, i == selected)
                }));
        Self::popover(expanded, toggle, header, list)
    }

    /// A read-only progress bar with a fraction in 0..=1.
    pub fn progress(value: f32) -> Self {
        let value = if value.is_nan() {
            0.0
        } else {
            value.clamp(0.0, 1.0)
        };
        Self::new(NodeKind::Progress(Some(value)), Style::default())
    }

    /// An indeterminate progress indicator driven by Ui's frame clock.
    pub fn spinner() -> Self {
        Self::new(NodeKind::Progress(None), Style::default())
            .width(24.0)
            .height(24.0)
    }
}
