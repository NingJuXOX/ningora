use super::*;

impl<M: Clone> Ui<M> {
    /// Perform an assistive-technology action against the last prepared tree.
    /// Click/Focus/SetValue reuse the same state transitions and callbacks as
    /// pointer or keyboard input; no paint or OS call is made here.
    pub fn accessibility_action(
        &mut self,
        node: u64,
        action: crate::ui::AccessibilityAction,
    ) -> bool {
        use crate::ui::AccessibilityAction as Action;
        let id = NodeId(node);
        match action {
            Action::Focus => {
                if self.focus_order.contains(&id) {
                    self.reveal_focus(id);
                    self.set_focus(Some(id));
                    true
                } else {
                    false
                }
            }
            Action::Click => {
                let clickable = self.controls.get(&id).is_some_and(|entry| {
                    !entry.disabled
                        && matches!(
                            entry.kind,
                            ControlKind::Button { action: Some(_) }
                                | ControlKind::Toggle { action: Some(_) }
                                | ControlKind::Checkbox { action: Some(_) }
                                | ControlKind::Radio { action: Some(_) }
                        )
                });
                if clickable {
                    self.activate(id);
                }
                clickable
            }
            Action::SetNumericValue(number) => {
                let slider = self.controls.get(&id).is_some_and(|entry| {
                    !entry.disabled && matches!(entry.kind, ControlKind::Slider { .. })
                });
                if slider && number.is_finite() {
                    self.emit_slider_value(id, number);
                    true
                } else {
                    false
                }
            }
            ref action @ (Action::Increment | Action::Decrement) => {
                let delta = if matches!(action, Action::Increment) {
                    0.05
                } else {
                    -0.05
                };
                let value = self.controls.get(&id).and_then(|entry| {
                    if entry.disabled {
                        return None;
                    }
                    match &entry.kind {
                        ControlKind::Slider { value, .. } => Some(*value + delta),
                        _ => None,
                    }
                });
                if let Some(value) = value {
                    self.emit_slider_value(id, value);
                    true
                } else {
                    false
                }
            }
            Action::SetValue(value) => match self.controls.get(&id) {
                Some(ControlEntry {
                    kind: ControlKind::TextInput { filter, .. },
                    disabled: false,
                    ..
                }) => {
                    if filter.clean(&value) != value {
                        return false;
                    }
                    let caret = value.chars().count();
                    self.set_text_value(id, value, caret);
                    true
                }
                #[cfg(feature = "text-area")]
                Some(ControlEntry {
                    kind: ControlKind::TextArea { .. },
                    disabled: false,
                    ..
                }) => {
                    if let Some(edit) = vec_map_get_mut(&mut self.text_edits, &id) {
                        edit.reset(&value);
                    }
                    self.emit_text_change(id, value);
                    true
                }
                _ => false,
            },
        }
    }
}
