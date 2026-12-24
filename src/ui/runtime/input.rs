use super::*;

impl<M> Ui<M> {
    pub(super) fn sync_tooltip(&mut self, tip: Option<(NodeId, (String, Rect))>) {
        if let Some((id, (text, anchor))) = tip {
            #[cfg(feature = "dialog")]
            if self.modal.is_some() {
                return;
            }
            if self.tooltip_target != Some(id) {
                self.tooltip_target = Some(id);
                self.tooltip_active = Some((text, anchor));
                self.anim.snap(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 0.0);
                self.anim
                    .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 1.0, TIP_ARM);
                self.anim
                    .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL), 0.0, REVEAL);
            }
        } else if self.tooltip_target.is_some() {
            self.tooltip_target = None;
            self.anim.snap(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 0.0);
            self.anim
                .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL), 0.0, REVEAL);
        }
    }

    pub(super) fn set_hover(&mut self, next: Option<NodeId>) {
        if self.hovered == next {
            return;
        }
        if let Some(old) = self.hovered.take() {
            self.set_channel(old, CH_HOVER, 0.0, HOVER);
        }
        if let Some(id) = next {
            self.set_channel(id, CH_HOVER, 1.0, HOVER);
        }
        self.hovered = next;
        let tip = next.and_then(|id| vec_map_get(&self.tooltips, &id).cloned().map(|v| (id, v)));
        if tip.is_some() || next.is_none() {
            self.sync_tooltip(tip);
        }
    }

    pub(super) fn set_focus(&mut self, next: Option<NodeId>) {
        if self.focus == next {
            return;
        }
        self.preedit = None;
        if let Some(old) = self.focus.take() {
            if let Some(cursor) = vec_map_get_mut(&mut self.text_cursors, &old) {
                cursor.selected_all = false;
            }
            self.set_channel(old, CH_FOCUS, 0.0, FOCUS);
            #[cfg(feature = "text-area")]
            if self
                .controls
                .get(&old)
                .is_some_and(|entry| matches!(entry.kind, ControlKind::TextArea { .. }))
            {
                if let Some(edit) = vec_map_get_mut(&mut self.text_edits, &old) {
                    edit.clear_selection();
                }
            }
        }
        if let Some(id) = next {
            self.set_channel(id, CH_FOCUS, 1.0, FOCUS);
        }
        self.focus = next;
    }

    pub(super) fn hit_at_point(&self, x: f32, y: f32) -> Option<HitTarget> {
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(x, y))
            .copied()
    }

    pub(super) fn hit_of(&self, id: NodeId) -> Option<HitTarget> {
        self.hits.iter().find(|hit| hit.id == id).copied()
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        if let Some(drag) = &mut self.reorder {
            drag.update(x, y, self.hit_clip);
            if drag.dragging() {
                self.set_hover(self.pressed);
                return;
            }
        }
        let hovered = self.hit_at_point(x, y).map(|hit| hit.id);
        self.set_hover(hovered);
        let tip = hovered
            .and_then(|id| vec_map_get(&self.tooltips, &id).cloned().map(|v| (id, v)))
            .or_else(|| {
                self.tooltips
                    .iter()
                    .rev()
                    .find(|(_, (_, rect))| rect.contains(x, y))
                    .cloned()
            });
        self.sync_tooltip(tip);
        if let Some(pressed) = self.pressed {
            let inside = self.hovered == Some(pressed) || self.dragging == Some(pressed);
            self.set_channel(pressed, CH_PRESS, if inside { 1.0 } else { 0.0 }, PRESS);
        }
        if let Some(dragging) = self.dragging {
            if let Some(hit) = self.hit_of(dragging) {
                self.emit_slider_position(hit, x, false);
            }
        }
        if let Some(id) = self.pressed {
            match self.controls.get(&id).map(|entry| &entry.kind) {
                Some(ControlKind::TextInput { .. }) => self.place_text_caret(id, x),
                #[cfg(feature = "text-area")]
                Some(ControlKind::TextArea { .. }) => self.move_area_pointer(id, x, y, true),
                _ => {}
            }
        }
    }

    pub fn pointer_leave(&mut self) {
        self.set_hover(None);
        self.sync_tooltip(None);
    }

    /// Emit the top-most `on_context_menu` handler covering `(x, y)`.
    pub fn right_click(&mut self, x: f32, y: f32) -> bool
    where
        M: Clone,
    {
        self.pointer = (x, y);
        let found = self
            .context_menus
            .iter()
            .rev()
            .find(|(_, rect, _)| rect.contains(x, y))
            .map(|(id, _, msg)| (*id, msg.clone()));
        if let Some((id, msg)) = found {
            self.events.push(UiEvent {
                id,
                key: self.controls.get(&id).and_then(|c| c.key.clone()),
                message: (*msg).clone(),
            });
            return true;
        }
        false
    }

    /// Emit the top-most `on_double_click` handler covering `(x, y)`.
    pub fn double_click(&mut self, x: f32, y: f32) -> bool
    where
        M: Clone,
    {
        self.pointer = (x, y);
        let found = self
            .double_clicks
            .iter()
            .rev()
            .find(|(_, rect, _)| rect.contains(x, y))
            .map(|(id, _, msg)| (*id, msg.clone()));
        if let Some((id, msg)) = found {
            self.events.push(UiEvent {
                id,
                key: self.controls.get(&id).and_then(|c| c.key.clone()),
                message: (*msg).clone(),
            });
            return true;
        }
        false
    }

    fn emit_slider_position(&mut self, hit: HitTarget, x: f32, force: bool) {
        let value = widgets::slider_value_at(hit.rect, x);
        if !force
            && self
                .drag_value
                .is_some_and(|last| (last - value).abs() < 0.0005)
        {
            return;
        }
        self.drag_value = Some(value);
        let Some(entry) = self.controls.get(&hit.id) else {
            return;
        };
        let ControlKind::Slider { on_change, .. } = &entry.kind else {
            return;
        };
        let message = on_change(value);
        self.events.push(UiEvent {
            id: hit.id,
            key: entry.key.clone(),
            message,
        });
    }

    pub(super) fn emit_slider_value(&mut self, id: NodeId, value: f32) {
        let Some(entry) = self.controls.get_mut(&id) else {
            return;
        };
        let ControlKind::Slider {
            on_change,
            value: stored,
        } = &mut entry.kind
        else {
            return;
        };
        *stored = value.clamp(0.0, 1.0);
        let message = on_change(*stored);
        self.events.push(UiEvent {
            id,
            key: entry.key.clone(),
            message,
        });
    }
}

impl<M: Clone> Ui<M> {
    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.reorder = None;
        self.pointer = (x, y);
        self.tooltip_target = None;
        self.anim.snap(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 0.0);
        self.anim
            .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL), 0.0, REVEAL);
        #[cfg(feature = "dialog")]
        if let Some(modal) = &self.modal {
            if !modal.bounds.contains(x, y) {
                let dismiss = modal.dismiss.clone();
                if let Some(action) = dismiss {
                    self.events.push(UiEvent {
                        id: modal.owner_id,
                        key: None,
                        message: (*action).clone(),
                    });
                }
                return;
            }
        }
        if let Some(pop) = &self.popover {
            if !pop.bounds.contains(x, y) && !pop.anchor_rect.contains(x, y) {
                let anchor_id = pop.anchor_id;
                let dismiss = pop.dismiss.clone();
                if let Some(action) = dismiss {
                    self.events.push(UiEvent {
                        id: anchor_id,
                        key: self.controls.get(&anchor_id).and_then(|c| c.key.clone()),
                        message: (*action).clone(),
                    });
                }
                self.pressed = None;
                return;
            }
        }
        let Some(hit) = self.hit_at_point(x, y) else {
            return;
        };
        self.set_hover(Some(hit.id));
        self.set_focus(Some(hit.id));
        self.pressed = Some(hit.id);
        self.set_channel(hit.id, CH_PRESS, 1.0, PRESS);
        if hit.kind == HitKind::Slider {
            self.dragging = Some(hit.id);
            self.drag_value = None;
            self.emit_slider_position(hit, x, true);
        } else if hit.kind == HitKind::TextInput {
            self.place_text_caret(hit.id, x);
        }
        #[cfg(feature = "text-area")]
        if hit.kind == HitKind::TextArea {
            self.move_area_pointer(hit.id, x, y, false);
        }
    }

    pub(super) fn activate(&mut self, id: NodeId) {
        let Some(entry) = self.controls.get(&id) else {
            return;
        };
        if entry.disabled {
            return;
        }
        let action = match &entry.kind {
            ControlKind::Button { action }
            | ControlKind::Toggle { action }
            | ControlKind::Checkbox { action }
            | ControlKind::Radio { action } => action.clone(),
            ControlKind::Slider { .. } | ControlKind::TextInput { .. } => None,
            #[cfg(feature = "text-area")]
            ControlKind::TextArea { .. } => None,
        };
        let Some(action) = action else {
            return;
        };
        let message = (*action).clone();
        self.events.push(UiEvent {
            id,
            key: entry.key.clone(),
            message,
        });
        // The option disappears when the application closes its list.
        if let Some(header) = self.option_header(id) {
            self.reveal_focus(header);
            self.set_focus(Some(header));
        }
    }

    /// End capture without activating a control when a page is hidden or covered.
    pub fn cancel_pointer(&mut self) {
        self.pointer_leave();
        if self.release_press().is_some() {
            if let Some(drag) = &mut self.reorder {
                drag.release(None);
            }
        }
    }

    fn release_press(&mut self) -> Option<NodeId> {
        self.dragging = None;
        self.drag_value = None;
        let id = self.pressed.take()?;
        self.set_channel(id, CH_PRESS, 0.0, PRESS);
        Some(id)
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        self.pointer = (x, y);
        if let Some(id) = self.release_press() {
            if let Some(drag) = &mut self.reorder {
                drag.update(x, y, self.hit_clip);
                if drag.dragging() {
                    if let Some(event) = drag.release(Some(id)) {
                        self.events.push(event);
                    }
                    return;
                }
                self.reorder = None;
            }
            if let Some(hit) = self.hit_at_point(x, y) {
                if hit.id == id
                    && matches!(
                        hit.kind,
                        HitKind::Button | HitKind::Toggle | HitKind::Checkbox | HitKind::Radio
                    )
                {
                    self.activate(id);
                }
            }
        }
        let hovered = self.hit_at_point(x, y).map(|hit| hit.id);
        self.set_hover(hovered);
    }

    /// Keyboard path: Tab/Shift+Tab cycles controls, Enter/Space activates,
    /// arrows adjust a focused slider, Escape drops focus. Returns handled.
    pub fn key(&mut self, vk: u16, shift: bool) -> bool {
        self.key_with_modifiers(vk, shift, false)
    }

    /// Like [`Self::key`], with Ctrl available for copy/paste in text inputs.
    /// The host derives its modifier state at the WM_KEYDOWN site.
    pub fn key_with_modifiers(&mut self, vk: u16, shift: bool, ctrl: bool) -> bool {
        const TAB: u16 = 0x09;
        const RETURN: u16 = 0x0D;
        const ESCAPE: u16 = 0x1B;
        const SPACE: u16 = 0x20;
        const LEFT: u16 = 0x25;
        const UP: u16 = 0x26;
        const RIGHT: u16 = 0x27;
        const DOWN: u16 = 0x28;
        if matches!(vk, ESCAPE | LEFT | RIGHT | UP | DOWN) && self.choice_key(vk) {
            return true;
        }
        if vk == TAB {
            if self.focus_order.is_empty() {
                return false;
            }
            let current = self
                .focus
                .and_then(|focus| self.focus_order.iter().position(|id| *id == focus));
            let next = match (current, shift) {
                (Some(position), false) => (position + 1) % self.focus_order.len(),
                (Some(position), true) => {
                    (position + self.focus_order.len() - 1) % self.focus_order.len()
                }
                (None, false) => 0,
                (None, true) => self.focus_order.len() - 1,
            };
            let next = self.focus_order[next];
            self.reveal_focus(next);
            self.set_focus(Some(next));
            return true;
        }
        if vk == ESCAPE {
            #[cfg(feature = "dialog")]
            if let Some(modal) = &self.modal {
                let owner_id = modal.owner_id;
                if let Some(action) = modal.dismiss.clone() {
                    self.events.push(UiEvent {
                        id: owner_id,
                        key: None,
                        message: (*action).clone(),
                    });
                }
                return true;
            }
            if let Some(pop) = &self.popover {
                let anchor_id = pop.anchor_id;
                if let Some(action) = pop.dismiss.clone() {
                    self.events.push(UiEvent {
                        id: anchor_id,
                        key: self.controls.get(&anchor_id).and_then(|c| c.key.clone()),
                        message: (*action).clone(),
                    });
                }
                self.reveal_focus(anchor_id);
                self.set_focus(Some(anchor_id));
                return true;
            }
            if self.focus.is_some() {
                self.set_focus(None);
                return true;
            }
            return false;
        }
        let Some(id) = self.focus else {
            return false;
        };
        if self.edit_text_key(id, vk, shift, ctrl) {
            return true;
        }
        enum Decision {
            Activate,
            Slide(f32),
            None,
        }
        let decision = match self.controls.get(&id) {
            Some(entry) if !entry.disabled => match &entry.kind {
                ControlKind::Button { .. }
                | ControlKind::Toggle { .. }
                | ControlKind::Checkbox { .. }
                | ControlKind::Radio { .. }
                    if vk == RETURN || vk == SPACE =>
                {
                    Decision::Activate
                }
                ControlKind::Slider { value, .. } if vk == LEFT || vk == DOWN => {
                    Decision::Slide(value - if shift { 0.1 } else { 0.05 })
                }
                ControlKind::Slider { value, .. } if vk == RIGHT || vk == UP => {
                    Decision::Slide(value + if shift { 0.1 } else { 0.05 })
                }
                ControlKind::TextInput { .. } => Decision::None,
                #[cfg(feature = "text-area")]
                ControlKind::TextArea { .. } => Decision::None,
                _ => Decision::None,
            },
            _ => Decision::None,
        };
        match decision {
            Decision::Activate => {
                self.activate(id);
                true
            }
            Decision::Slide(value) => {
                self.emit_slider_value(id, value);
                true
            }
            Decision::None => false,
        }
    }
}
