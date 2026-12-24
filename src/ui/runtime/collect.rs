use super::*;
use crate::geom::place_popup;
use crate::ui::layout::Dimension;

struct PendingPopover<'a, M> {
    owner_id: NodeId,
    anchor_id: NodeId,
    anchor_rect: Rect,
    dismiss: Option<Rc<M>>,
    content: &'a View<M>,
}

#[cfg(feature = "dialog")]
struct PendingModal<'a, M> {
    owner_id: NodeId,
    dismiss: Option<Rc<M>>,
    content: &'a View<M>,
}

struct PendingOverlays<'a, M> {
    popover: Option<PendingPopover<'a, M>>,
    #[cfg(feature = "dialog")]
    modal: Option<PendingModal<'a, M>>,
}

impl<'a, M> Default for PendingOverlays<'a, M> {
    fn default() -> Self {
        Self {
            popover: None,
            #[cfg(feature = "dialog")]
            modal: None,
        }
    }
}

impl<M> Ui<M> {
    /// Headless counterpart to `paint_scrolled_at`: lay out natural content
    /// height, apply the retained scroll offset, and refresh hits, focus order
    /// and accessibility semantics without creating a render target. Returns
    /// the maximum scroll offset. `meter` supplies deterministic font metrics.
    pub fn prepare_scrolled(
        &mut self,
        view: &View<M>,
        viewport: Size2,
        meter: &dyn TextMeasure,
    ) -> f32 {
        let layout = compute_content_layout(view, viewport.width, meter);
        self.scroll_max = (layout.rect.h - viewport.height).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, self.scroll_max);
        self.prepare_viewport(
            view,
            &layout,
            Rect::new(0.0, 0.0, viewport.width, viewport.height),
            meter,
        );
        self.last_layout = Some(layout);
        self.scroll_max
    }

    pub(super) fn prepare_viewport(
        &mut self,
        view: &View<M>,
        layout: &LayoutBox,
        clip: Rect,
        meter: &dyn TextMeasure,
    ) {
        let resized = self
            .hit_clip
            .is_some_and(|old| old.w != clip.w || old.h != clip.h);
        let keep_visible = resized && self.focus.is_some_and(|id| self.hit_of(id).is_some());
        self.hit_clip = Some(clip);
        self.prepare(view, layout, clip.x, clip.y - self.scroll_y, meter);
        // Reflow may push a previously visible edit below the fold. Never
        // override manual scrolling during ordinary repaints.
        let before = (self.scroll_y, self.focus);
        if let Some((key, focus)) = self.requested_target.take() {
            if let Some(node) = self.accessibility_node(&key) {
                let (id, bounds) = (node.id, node.bounds);
                if focus && self.focus_order.contains(&id) {
                    self.set_focus(Some(id));
                }
                self.reveal_bounds(bounds);
            }
        } else if keep_visible {
            if let Some(id) = self.focus {
                self.reveal_focus(id);
            }
        }
        if before != (self.scroll_y, self.focus) {
            self.prepare(view, layout, clip.x, clip.y - self.scroll_y, meter);
        }
    }

    /// Build the layout, then sync the hit table and animation goals. `paint`
    /// calls this before drawing; tests call it without a Direct2D target.
    pub(super) fn prepare(
        &mut self,
        view: &View<M>,
        layout: &LayoutBox,
        origin_x: f32,
        origin_y: f32,
        meter: &dyn TextMeasure,
    ) {
        self.hits.clear();
        self.controls.clear();
        self.focus_order.clear();
        self.accessibility.clear();
        self.tooltips.clear();
        self.context_menus.clear();
        self.double_clicks.clear();
        for area in &mut self.scroll_areas {
            area.seen = false;
        }
        self.control_scroll_parent.clear();
        #[cfg(feature = "virtual-list")]
        self.virtual_lists.clear();
        self.text_caret = None;
        self.spinner_visible = false;
        let mut pending = PendingOverlays::default();
        self.collect(
            view,
            layout,
            ROOT_SEED,
            None,
            0,
            Point {
                x: origin_x,
                y: origin_y,
            },
            false,
            None,
            meter,
            &mut pending,
        );

        #[cfg(feature = "dialog")]
        if let Some(modal) = pending.modal {
            self.popover = None;
            self.tooltips.clear();
            self.tooltip_target = None;
            self.tooltip_active = None;
            self.anim.snap(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 0.0);
            self.anim
                .snap(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL), 0.0);

            let prev_modal = self.modal.take();
            if prev_modal.is_none() {
                self.modal_saved_focus = self.focus.take();
            }
            let prev_scroll = prev_modal
                .filter(|m| m.owner_id == modal.owner_id)
                .map_or(0.0, |m| m.scroll_y);

            let clip = self
                .hit_clip
                .unwrap_or(Rect::new(0.0, 0.0, layout.rect.w, layout.rect.h));
            let width = (clip.w - 24.0).clamp(1.0, 440.0);
            let modal_layout = compute_content_layout(modal.content, width, meter);
            let height = modal_layout.rect.h.min((clip.h - 32.0).max(1.0));
            let card = Rect::new(
                clip.x + (clip.w - width) * 0.5,
                clip.y + (clip.h - height) * 0.5,
                width,
                height,
            );
            let scroll_max = (modal_layout.rect.h - height).max(0.0);
            let scroll_y = prev_scroll.clamp(0.0, scroll_max);

            self.hits.clear();
            self.controls.clear();
            self.focus_order.clear();
            self.accessibility.clear();
            self.text_caret = None;
            self.spinner_visible = false;

            let saved_clip = self.hit_clip;
            self.hit_clip = Some(card);
            let mut nested = PendingOverlays::default();
            self.collect(
                modal.content,
                &modal_layout,
                modal.owner_id.0,
                None,
                1,
                Point {
                    x: card.x,
                    y: card.y - scroll_y,
                },
                false,
                None,
                meter,
                &mut nested,
            );
            if let Some(root) = self.accessibility.first_mut() {
                root.role = AccessibilityRole::Dialog;
                root.bounds = card;
            }
            self.hit_clip = saved_clip;
            self.modal = Some(ActiveModal {
                owner_id: modal.owner_id,
                bounds: card,
                dismiss: modal.dismiss,
                layout: modal_layout,
                scroll_y,
                scroll_max,
            });
            self.finalize_prepare();
            return;
        }

        #[cfg(feature = "dialog")]
        if self.modal.take().is_some() {
            if let Some(saved) = self.modal_saved_focus.take() {
                if self.focus_order.contains(&saved) {
                    self.focus = Some(saved);
                    self.set_channel(saved, CH_FOCUS, 1.0, FOCUS);
                    for node in &mut self.accessibility {
                        node.focused = node.id == saved;
                    }
                }
            }
        }

        self.popover = None;
        if let Some(pop) = pending.popover {
            let clip = self
                .hit_clip
                .unwrap_or(Rect::new(0.0, 0.0, layout.rect.w, layout.rect.h));
            let max_w = (clip.w - 16.0).max(1.0);
            let desired_w = match pop.content.style.width {
                Dimension::Px(w) if w.is_finite() && w > 0.0 => w.min(max_w),
                _ => pop.anchor_rect.w.max(160.0).min(max_w),
            };
            let pop_layout = compute_content_layout(pop.content, desired_w, meter);
            let actual_w = pop_layout.rect.w.max(desired_w.min(max_w)).min(max_w);
            let actual_h = pop_layout.rect.h.min((clip.h - 16.0).max(1.0));
            let bounds = place_popup(pop.anchor_rect, actual_w, actual_h, clip, true);
            let content_id = NodeId::child(pop.owner_id.0, 1, pop.content.key.as_deref());
            let mut nested = PendingOverlays::default();
            self.collect(
                pop.content,
                &pop_layout,
                pop.owner_id.0,
                Some(pop.anchor_id),
                1,
                Point {
                    x: bounds.x,
                    y: bounds.y,
                },
                false,
                None,
                meter,
                &mut nested,
            );
            self.popover = Some(ActivePopover {
                owner_id: pop.owner_id,
                content_id,
                anchor_id: pop.anchor_id,
                anchor_rect: pop.anchor_rect,
                bounds,
                dismiss: pop.dismiss,
                layout: pop_layout,
            });
        }

        self.finalize_prepare();
    }

    fn finalize_prepare(&mut self) {
        if let Some(focus) = self.focus {
            if !self.focus_order.contains(&focus) {
                self.focus = None;
                self.set_channel(focus, CH_FOCUS, 0.0, FOCUS);
            }
        }
        if let Some(hovered) = self.hovered {
            if self.hit_of(hovered).is_none() {
                self.hovered = None;
                self.set_channel(hovered, CH_HOVER, 0.0, HOVER);
            }
        }
        if let Some(pressed) = self.pressed {
            if self.hit_of(pressed).is_none()
                && !(self.reorder.is_some()
                    && self.controls.get(&pressed).is_some_and(|c| !c.disabled))
            {
                self.pressed = None;
                self.set_channel(pressed, CH_PRESS, 0.0, PRESS);
            }
        }
        if let Some(dragging) = self.dragging {
            if self
                .hit_of(dragging)
                .is_none_or(|hit| hit.kind != HitKind::Slider)
            {
                self.dragging = None;
                self.drag_value = None;
            }
        }
        // Keep tooltip target synchronized with the currently hovered node.
        let tip_entry = self
            .hovered
            .and_then(|id| {
                vec_map_get(&self.tooltips, &id)
                    .cloned()
                    .map(|val| (id, val))
            })
            .or_else(|| {
                self.tooltip_target.and_then(|id| {
                    vec_map_get(&self.tooltips, &id)
                        .cloned()
                        .map(|val| (id, val))
                })
            });
        if let Some((id, (text, anchor))) = tip_entry {
            if self.tooltip_target != Some(id) {
                self.tooltip_target = Some(id);
                self.anim.snap(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 0.0);
                self.anim
                    .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 1.0, TIP_ARM);
                self.anim
                    .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL), 0.0, REVEAL);
            }
            self.tooltip_active = Some((text, anchor));
        } else if self.tooltip_target.is_some() {
            self.tooltip_target = None;
            self.anim.snap(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM), 0.0);
            self.anim
                .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL), 0.0, REVEAL);
        }
        self.sync_reorder();
        if self.known_controls.len() != self.controls.len() {
            self.known_controls
                .retain(|id| self.controls.contains_key(id));
            // Keep off-screen controls. Only a change in membership needs a sweep.
            let live: HashSet<_> = self.known_controls.iter().map(|id| id.anim_id()).collect();
            self.anim
                .retain_controls(|id| id == TOOLTIP_TRACK_ID || live.contains(&id));
        }
        #[cfg(feature = "text-area")]
        self.text_edits.retain(|(id, _)| {
            self.controls
                .get(id)
                .is_some_and(|c| matches!(c.kind, ControlKind::TextArea { .. }))
        });
        self.text_cursors.retain(|(id, _)| {
            self.controls
                .get(id)
                .is_some_and(|c| matches!(c.kind, ControlKind::TextInput { .. }))
        });
        self.scroll_areas.retain(|area| area.seen);
    }

    #[allow(clippy::too_many_arguments, clippy::only_used_in_recursion)]
    fn collect<'a>(
        &mut self,
        view: &'a View<M>,
        layout: &LayoutBox,
        parent: u64,
        a11y_parent: Option<NodeId>,
        index: usize,
        origin: Point,
        parent_disabled: bool,
        active_scroll_area: Option<NodeId>,
        meter: &dyn TextMeasure,
        pending: &mut PendingOverlays<'a, M>,
    ) {
        if view.opacity == 0.0 {
            return;
        }
        let id = NodeId::child(parent, index, view.key.as_deref());
        let rect = Rect::new(
            origin.x + layout.rect.x,
            origin.y + layout.rect.y + view.offset_y,
            layout.rect.w,
            layout.rect.h,
        );

        if let NodeKind::Popover {
            open,
            dismiss,
            content,
        } = &view.kind
        {
            if let (Some(anchor), Some(anchor_layout)) =
                (view.children.first(), layout.children.first())
            {
                let anchor_id = NodeId::child(id.0, 0, anchor.key.as_deref());
                let anchor_rect = Rect::new(
                    rect.x + anchor_layout.rect.x,
                    rect.y + anchor_layout.rect.y + anchor.offset_y,
                    anchor_layout.rect.w,
                    anchor_layout.rect.h,
                );
                self.collect(
                    anchor,
                    anchor_layout,
                    id.0,
                    a11y_parent,
                    0,
                    Point {
                        x: rect.x,
                        y: rect.y,
                    },
                    parent_disabled || view.disabled,
                    active_scroll_area,
                    meter,
                    pending,
                );
                if *open && !parent_disabled && !view.disabled && !anchor.disabled {
                    if let Some(content) = content.as_deref() {
                        pending.popover = Some(PendingPopover {
                            owner_id: id,
                            anchor_id,
                            anchor_rect,
                            dismiss: dismiss.clone(),
                            content,
                        });
                    }
                }
            }
            return;
        }

        #[cfg(feature = "dialog")]
        if let NodeKind::Modal {
            open,
            dismiss,
            content,
        } = &view.kind
        {
            if *open {
                if let Some(content) = content.as_deref() {
                    pending.modal = Some(PendingModal {
                        owner_id: id,
                        dismiss: dismiss.clone(),
                        content,
                    });
                    return;
                }
            }
            if let (Some(base), Some(base_layout)) =
                (view.children.first(), layout.children.first())
            {
                self.collect(
                    base,
                    base_layout,
                    id.0,
                    a11y_parent,
                    0,
                    Point {
                        x: rect.x,
                        y: rect.y,
                    },
                    parent_disabled || view.disabled,
                    active_scroll_area,
                    meter,
                    pending,
                );
            }
            return;
        }

        if matches!(view.kind, NodeKind::ScrollArea) {
            let disabled = parent_disabled || view.disabled;
            if !disabled {
                let visible = self
                    .hit_clip
                    .map_or(Some(rect), |clip| intersect(rect, clip));
                if let Some(visible) = visible {
                    if let Some(msg) = &view.context_menu {
                        self.context_menus.push((id, visible, msg.clone()));
                    }
                    if let Some(msg) = &view.double_click {
                        self.double_clicks.push((id, visible, msg.clone()));
                    }
                }
            }
            let parent_id = a11y_parent.or(if parent == ROOT_SEED {
                None
            } else {
                Some(NodeId(parent))
            });
            let mut described = self.describe_node(view, id, parent_id, rect);
            described.enabled &= !(parent_disabled || view.disabled);
            self.accessibility.push(described);
            let content_h =
                layout.children.first().map_or(0.0, |c| c.rect.h) + view.style.padding.vertical();
            let max = (content_h - rect.h).max(0.0);
            let offset = self
                .scroll_areas
                .iter()
                .find(|entry| entry.id == id)
                .map_or(0.0, |entry| entry.state.offset)
                .clamp(0.0, max);
            let clipped = self
                .hit_clip
                .map_or(Some(rect), |clip| intersect(rect, clip));
            let prev_clip = self.hit_clip;
            self.hit_clip = clipped;
            if let (Some(child), Some(child_layout)) =
                (view.children.first(), layout.children.first())
            {
                self.collect(
                    child,
                    child_layout,
                    id.0,
                    Some(id),
                    0,
                    Point {
                        x: rect.x,
                        y: rect.y - offset,
                    },
                    parent_disabled || view.disabled,
                    Some(id),
                    meter,
                    pending,
                );
            }
            self.hit_clip = prev_clip;
            if let Some(pos) = self.scroll_areas.iter().position(|entry| entry.id == id) {
                self.scroll_areas.remove(pos);
            }
            self.scroll_areas.push(ScrollAreaEntry {
                id,
                key: view.key.clone(),
                state: ScrollAreaState {
                    offset,
                    max,
                    bounds: rect,
                    viewport: clipped.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0)),
                    content_h,
                },
                seen: true,
            });
            return;
        }

        #[cfg(feature = "virtual-list")]
        if let NodeKind::VirtualList {
            count,
            item_height,
            render_row,
        } = &view.kind
        {
            let disabled = parent_disabled || view.disabled;
            if !disabled {
                let visible = self
                    .hit_clip
                    .map_or(Some(rect), |clip| intersect(rect, clip));
                if let Some(visible) = visible {
                    if let Some(msg) = &view.context_menu {
                        self.context_menus.push((id, visible, msg.clone()));
                    }
                    if let Some(msg) = &view.double_click {
                        self.double_clicks.push((id, visible, msg.clone()));
                    }
                }
            }
            let parent_id = a11y_parent.or(if parent == ROOT_SEED {
                None
            } else {
                Some(NodeId(parent))
            });
            let mut described = self.describe_node(view, id, parent_id, rect);
            described.enabled &= !(parent_disabled || view.disabled);
            self.accessibility.push(described);
            let pad = view.style.padding;
            let gap = view.style.gap.max(0.0);
            let item_h = item_height.max(1.0);
            let stride = item_h + gap;
            let content_h = pad.vertical()
                + if *count == 0 {
                    0.0
                } else {
                    *count as f32 * item_h + (*count - 1) as f32 * gap
                };
            let max = (content_h - rect.h).max(0.0);
            let offset = self
                .scroll_areas
                .iter()
                .find(|entry| entry.id == id)
                .map_or(0.0, |entry| entry.state.offset)
                .clamp(0.0, max);
            let inner_w = (rect.w - pad.horizontal()).max(1.0);
            let raw_first = ((offset - pad.top) / stride).floor().max(0.0) as usize;
            let first = raw_first.saturating_sub(1).min(*count);
            let raw_end =
                (((offset + rect.h - pad.top) / stride).ceil().max(0.0) as usize).saturating_add(1);
            let end = raw_end.min(*count);
            let clipped = self
                .hit_clip
                .map_or(Some(rect), |clip| intersect(rect, clip));
            let prev_clip = self.hit_clip;
            self.hit_clip = clipped;
            let mut layouts = Vec::with_capacity(end.saturating_sub(first));
            for row_index in first..end {
                let row_view = render_row(row_index);
                let row_layout = compute_layout(&row_view, Size2::new(inner_w, item_h), meter);
                let row_y = rect.y + pad.top + row_index as f32 * stride - offset;
                let mut row_pending = PendingOverlays::default();
                self.collect(
                    &row_view,
                    &row_layout,
                    id.0,
                    Some(id),
                    row_index,
                    Point {
                        x: rect.x + pad.left,
                        y: row_y,
                    },
                    parent_disabled || view.disabled,
                    Some(id),
                    meter,
                    &mut row_pending,
                );
                layouts.push(row_layout);
            }
            self.hit_clip = prev_clip;
            if let Some(pos) = self.scroll_areas.iter().position(|entry| entry.id == id) {
                self.scroll_areas.remove(pos);
            }
            self.scroll_areas.push(ScrollAreaEntry {
                id,
                key: view.key.clone(),
                state: ScrollAreaState {
                    offset,
                    max,
                    bounds: rect,
                    viewport: clipped.unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0)),
                    content_h,
                },
                seen: true,
            });
            vec_map_insert(
                &mut self.virtual_lists,
                id,
                VirtualListCache {
                    first,
                    stride,
                    pad_left: pad.left,
                    pad_top: pad.top,
                    layouts,
                },
            );
            return;
        }

        let mut value_goal = None;
        let mut disabled = parent_disabled || view.disabled;
        let control = match &view.kind {
            NodeKind::Button { action, .. }
            | NodeKind::ColorChoice { action, .. }
            | NodeKind::Custom {
                action: action @ Some(_),
                ..
            } => {
                disabled |= action.is_none();
                Some((
                    ControlKind::Button {
                        action: action.clone(),
                    },
                    HitKind::Button,
                ))
            }
            NodeKind::Switch { value, action } | NodeKind::SwitchRow { value, action } => {
                disabled |= action.is_none();
                value_goal = Some(if *value { 1.0 } else { 0.0 });
                Some((
                    ControlKind::Toggle {
                        action: action.clone(),
                    },
                    HitKind::Toggle,
                ))
            }
            NodeKind::Checkbox { mark, action, .. } => {
                disabled |= action.is_none();
                value_goal = Some(if *mark == CheckMark::Off { 0.0 } else { 1.0 });
                Some((
                    ControlKind::Checkbox {
                        action: action.clone(),
                    },
                    HitKind::Checkbox,
                ))
            }
            NodeKind::Radio {
                selected, action, ..
            } => {
                disabled |= action.is_none();
                value_goal = Some(if *selected { 1.0 } else { 0.0 });
                Some((
                    ControlKind::Radio {
                        action: action.clone(),
                    },
                    HitKind::Radio,
                ))
            }
            NodeKind::Slider {
                value,
                on_change: Some(callback),
            } => {
                let value = value.clamp(0.0, 1.0);
                value_goal = Some(value);
                Some((
                    ControlKind::Slider {
                        on_change: callback.clone(),
                        value,
                    },
                    HitKind::Slider,
                ))
            }
            NodeKind::TextInput {
                value,
                filter,
                on_change: Some(callback),
                ..
            } => {
                let value = filter.clean(value);
                let length = value.chars().count();
                let cursor = vec_map_or_insert_with(&mut self.text_cursors, id, || TextCursor {
                    caret: length,
                    selected_all: false,
                });
                cursor.caret = cursor.caret.min(length);
                Some((
                    ControlKind::TextInput {
                        value,
                        filter: *filter,
                        on_change: callback.clone(),
                    },
                    HitKind::TextInput,
                ))
            }
            #[cfg(feature = "text-area")]
            NodeKind::TextArea {
                value,
                on_change: Some(callback),
                ..
            } => {
                vec_map_or_insert_with(&mut self.text_edits, id, || {
                    let mut edit = TextEdit::new();
                    edit.reset(value);
                    edit
                })
                .set_bounds(rect);
                Some((
                    ControlKind::TextArea {
                        value: value.clone(),
                        on_change: callback.clone(),
                    },
                    HitKind::TextArea,
                ))
            }
            _ => view.click.as_ref().map(|action| {
                (
                    ControlKind::Button {
                        action: Some(action.clone()),
                    },
                    HitKind::Button,
                )
            }),
        };
        if let Some((kind, hit_kind)) = control {
            let entry = ControlEntry {
                kind,
                key: view.key.clone(),
                disabled,
                bounds: rect,
            };
            let aid = id.anim_id();
            let is_new = self.known_controls.insert(id);
            if let Some(goal) = value_goal {
                let track = TrackId::new(aid, CH_VALUE);
                if is_new {
                    self.anim.snap(track, goal);
                } else {
                    self.anim.set_goal(track, goal, KNOB);
                }
            }
            let hover_goal = if !disabled && self.hovered == Some(id) {
                1.0
            } else {
                0.0
            };
            let pressed_here =
                self.pressed == Some(id) && (self.dragging == Some(id) || self.hovered == Some(id));
            let press_goal = if !disabled && pressed_here { 1.0 } else { 0.0 };
            let focus_goal = if !disabled && self.focus == Some(id) {
                1.0
            } else {
                0.0
            };
            self.anim
                .set_goal(TrackId::new(aid, CH_HOVER), hover_goal, HOVER);
            self.anim
                .set_goal(TrackId::new(aid, CH_PRESS), press_goal, PRESS);
            self.anim
                .set_goal(TrackId::new(aid, CH_FOCUS), focus_goal, FOCUS);
            self.controls.insert(id, entry);
            if let Some(area_id) = active_scroll_area {
                vec_map_insert(&mut self.control_scroll_parent, id, area_id);
            }
            if !disabled {
                let visible = self
                    .hit_clip
                    .map_or(Some(rect), |clip| intersect(rect, clip));
                if let Some(visible) = visible {
                    self.hits.push(HitTarget {
                        id,
                        rect: visible,
                        kind: hit_kind,
                    });
                }
                // Tab order includes controls outside the viewport. The full
                // rectangle lets keyboard navigation bring them into view.
                self.focus_order.push(id);
            }
        }
        if !disabled {
            let visible = self
                .hit_clip
                .map_or(Some(rect), |clip| intersect(rect, clip));
            if let Some(visible) = visible {
                if let Some(tip) = &view.tooltip {
                    vec_map_insert(&mut self.tooltips, id, (tip.clone(), visible));
                }
                if let Some(msg) = &view.context_menu {
                    self.context_menus.push((id, visible, msg.clone()));
                }
                if let Some(msg) = &view.double_click {
                    self.double_clicks.push((id, visible, msg.clone()));
                }
            }
        }
        let parent_id = a11y_parent.or(if parent == ROOT_SEED {
            None
        } else {
            Some(NodeId(parent))
        });
        let omit_a11y = matches!(view.kind, NodeKind::Image { .. })
            && view.accessible_name.is_none()
            && view.key.is_none()
            && view.click.is_none();
        if !omit_a11y {
            let mut described = self.describe_node(view, id, parent_id, rect);
            described.enabled &= !disabled;
            if matches!(view.kind, NodeKind::Progress(None)) && described.visible {
                self.spinner_visible = true;
            }
            self.accessibility.push(described);
        }
        // The label and the track form one accessible and interactive control.
        if matches!(view.kind, NodeKind::SwitchRow { .. }) {
            return;
        }
        for (child_index, (child, child_layout)) in
            view.children.iter().zip(layout.children.iter()).enumerate()
        {
            self.collect(
                child,
                child_layout,
                id.0,
                Some(id),
                child_index,
                Point {
                    x: rect.x,
                    y: rect.y,
                },
                parent_disabled || view.disabled,
                active_scroll_area,
                meter,
                pending,
            );
        }
    }

    fn describe_node(
        &self,
        view: &View<M>,
        id: NodeId,
        parent: Option<NodeId>,
        bounds: Rect,
    ) -> AccessibilityNode {
        let key = view.key.clone();
        let mut role = AccessibilityRole::Group;
        let mut default_name = String::new();
        let mut value = None;
        let mut numeric_value = None;
        let mut checked = None;
        let mut selected = view.accessible_selected;
        let mut enabled = !view.disabled;
        match &view.kind {
            NodeKind::Container
            | NodeKind::Card
            | NodeKind::Popover { .. }
            | NodeKind::ScrollArea => {}
            #[cfg(feature = "virtual-list")]
            NodeKind::VirtualList { .. } => {}
            #[cfg(feature = "dialog")]
            NodeKind::Modal { .. } => {}
            NodeKind::Image { .. } => {
                role = AccessibilityRole::Group;
                default_name = key.clone().unwrap_or_default();
            }
            NodeKind::Badge { label, .. } => {
                role = AccessibilityRole::Text;
                default_name = label.clone();
            }
            NodeKind::Text { text, .. } => {
                role = AccessibilityRole::Text;
                default_name = text.clone();
            }
            NodeKind::Progress(position) => {
                role = AccessibilityRole::Progress;
                numeric_value = *position;
                value = position.map(|part| format!("{:.0}%", part * 100.0));
            }
            NodeKind::Button {
                label,
                action,
                semantic,
                ..
            } => {
                role = *semantic;
                default_name = label.clone();
                enabled = !view.disabled && action.is_some();
            }
            NodeKind::Switch { value: on, action } | NodeKind::SwitchRow { value: on, action } => {
                role = AccessibilityRole::Switch;
                default_name = key.clone().unwrap_or_default();
                checked = Some(*on);
                enabled = !view.disabled && action.is_some();
            }
            NodeKind::Checkbox {
                mark,
                label,
                action,
            } => {
                role = AccessibilityRole::Checkbox {
                    mixed: *mark == CheckMark::Mixed,
                };
                default_name = label.clone();
                checked = Some(*mark == CheckMark::On);
                enabled = !view.disabled && action.is_some();
            }
            NodeKind::Radio {
                selected: on,
                label,
                action,
            } => {
                role = AccessibilityRole::Radio;
                default_name = label.clone();
                checked = Some(*on);
                selected = Some(*on);
                enabled = !view.disabled && action.is_some();
            }
            NodeKind::Slider {
                value: position,
                on_change,
            } => {
                role = AccessibilityRole::Slider;
                default_name = key.clone().unwrap_or_default();
                let position = position.clamp(0.0, 1.0);
                numeric_value = Some(position);
                value = Some(format!("{:.0}%", position * 100.0));
                enabled = !view.disabled && on_change.is_some();
            }
            NodeKind::TextInput {
                value: model,
                placeholder,
                filter,
                on_change,
            } => {
                role = AccessibilityRole::TextInput;
                default_name = if placeholder.is_empty() {
                    key.clone().unwrap_or_default()
                } else {
                    placeholder.clone()
                };
                value = Some(match self.controls.get(&id).map(|entry| &entry.kind) {
                    Some(ControlKind::TextInput { value, .. }) => value.clone(),
                    _ => filter.clean(model),
                });
                enabled = !view.disabled && on_change.is_some();
            }
            #[cfg(feature = "text-area")]
            NodeKind::TextArea {
                value: model,
                placeholder,
                on_change,
            } => {
                role = AccessibilityRole::TextArea;
                default_name = if placeholder.is_empty() {
                    key.clone().unwrap_or_default()
                } else {
                    placeholder.clone()
                };
                value = Some(match self.controls.get(&id).map(|entry| &entry.kind) {
                    Some(ControlKind::TextArea { value, .. }) => value.clone(),
                    _ => model.clone(),
                });
                enabled = !view.disabled && on_change.is_some();
            }
            NodeKind::Swatch { color } => {
                role = AccessibilityRole::Swatch;
                value = Some(format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]));
            }
            NodeKind::ColorChoice {
                selected: on,
                action,
                ..
            } => {
                role = AccessibilityRole::Button;
                default_name = key.clone().unwrap_or_default();
                selected = Some(*on);
                enabled = !view.disabled && action.is_some();
            }
            NodeKind::Custom { action, .. } => {
                if action.is_some() {
                    role = AccessibilityRole::Button;
                    default_name = key.clone().unwrap_or_default();
                } else {
                    role = AccessibilityRole::Custom;
                }
            }
            NodeKind::Divider { .. } => role = AccessibilityRole::Divider,
        }
        if view.click.is_some()
            && matches!(role, AccessibilityRole::Group | AccessibilityRole::Text)
        {
            role = AccessibilityRole::Button;
            enabled = !view.disabled;
        }
        AccessibilityNode {
            id,
            parent,
            key,
            role,
            name: view.accessible_name.clone().unwrap_or(default_name),
            description: view.accessible_description.clone(),
            value,
            numeric_value,
            checked,
            selected,
            enabled,
            focused: self.focus == Some(id),
            bounds,
            visible: self
                .hit_clip
                .is_none_or(|clip| intersect(bounds, clip).is_some()),
        }
    }
}
