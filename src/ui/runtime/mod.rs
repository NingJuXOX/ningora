//! Stateful runtime for the declarative view tree: layout, hit testing, focus,
//! animation and event emission. Rendering still uses the proven widgets.

mod a11y;
mod choices;
mod collect;
mod draw;
mod input;
mod reorder;
#[cfg(test)]
mod tests;
mod text;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use crate::anim::{
    AnimationManager, Motion, TrackId, CH_ARM, CH_FOCUS, CH_HOVER, CH_PRESS, CH_REVEAL, CH_VALUE,
    FOCUS, HOVER, KNOB, PRESS, REVEAL, TIP_ARM,
};
use crate::geom::Rect;
use crate::interact::{CheckMark, Visual};
use crate::paint::{self, Fonts};
#[cfg(feature = "text-area")]
use crate::text_edit::{self, TextEdit};
use crate::theme::Palette;
use crate::widgets;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

use super::a11y::{AccessibilityNode, AccessibilityRole};
use super::layout::{
    compute_content_layout, compute_layout, FontRole, LayoutBox, Size2, TextMeasure, TextRequest,
};
use super::view::{BadgeTone, CustomRender, ImageFit, NodeKind, TextFilter, View};
use reorder::Reorder;

pub(super) const TOOLTIP_TRACK_ID: u32 = u32::MAX - 1;

/// Stable identity of a view node. Derived from its parent id and either its
/// explicit key or its sibling index. Not a memory address; safe to store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NodeId(u64);

impl NodeId {
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Reattach a stable identifier previously read from a semantic snapshot.
    pub const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }

    pub(super) fn child(parent: u64, index: usize, key: Option<&str>) -> Self {
        let mut hash = hash_bytes(0xcbf2_9ce4_8422_2325, &parent.to_le_bytes());
        hash = hash_bytes(hash, &[0xa5]);
        if let Some(key) = key {
            hash = hash_bytes(hash, &[1]);
            hash = hash_bytes(hash, key.as_bytes());
        } else {
            hash = hash_bytes(hash, &[0]);
            hash = hash_bytes(hash, &(index as u64).to_le_bytes());
        }
        Self(if hash == 0 { 1 } else { hash })
    }

    pub(super) fn anim_id(self) -> u32 {
        let folded = (self.0 ^ (self.0 >> 32)) as u32;
        if folded == 0 {
            1
        } else {
            folded
        }
    }
}

fn hash_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub(super) const ROOT_SEED: u64 = 0x6e69_6e67_6f72_615f;

/// One message from a control. `id` is stable, `key` is the optional builder
/// key, and `message` is the application's own message cloned or mapped by the
/// view callback.
#[derive(Debug)]
pub struct UiEvent<M> {
    pub id: NodeId,
    pub key: Option<String>,
    pub message: M,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum HitKind {
    Button,
    Toggle,
    Checkbox,
    Radio,
    Slider,
    TextInput,
    #[cfg(feature = "text-area")]
    TextArea,
}

#[derive(Clone, Copy)]
pub(super) struct HitTarget {
    pub(super) id: NodeId,
    pub(super) rect: Rect,
    pub(super) kind: HitKind,
}

pub(super) enum ControlKind<M> {
    Button {
        action: Option<Rc<M>>,
    },
    Toggle {
        action: Option<Rc<M>>,
    },
    Checkbox {
        action: Option<Rc<M>>,
    },
    Radio {
        action: Option<Rc<M>>,
    },
    Slider {
        on_change: Rc<dyn Fn(f32) -> M>,
        value: f32,
    },
    TextInput {
        value: String,
        filter: TextFilter,
        on_change: Rc<dyn Fn(String) -> M>,
    },
    #[cfg(feature = "text-area")]
    TextArea {
        value: String,
        on_change: Rc<dyn Fn(String) -> M>,
    },
}

#[derive(Clone, Copy)]
pub(super) struct TextCursor {
    pub(super) caret: usize,
    pub(super) selected_all: bool,
}

pub(super) struct ControlEntry<M> {
    pub(super) bounds: Rect,
    pub(super) kind: ControlKind<M>,
    pub(super) key: Option<String>,
    pub(super) disabled: bool,
}

pub(crate) struct DirectMeter<'a> {
    pub(crate) fonts: &'a Fonts,
}

impl TextMeasure for DirectMeter<'_> {
    fn measure(&self, request: &TextRequest<'_>) -> Size2 {
        let format = match request.font {
            FontRole::Title => &self.fonts.title,
            FontRole::Body => &self.fonts.body,
            FontRole::Caption => &self.fonts.caption,
            FontRole::Mono => &self.fonts.area,
        };
        if let Some((width, height)) = paint::measure_text(format, request.text, request.max_width)
        {
            return Size2::new(width, height);
        }
        fallback_text_size(request)
    }
}

pub(crate) fn fallback_text_size(request: &TextRequest<'_>) -> Size2 {
    let characters = request.text.chars().count() as f32;
    let (advance, line) = match request.font {
        FontRole::Title => (16.0, 30.0),
        FontRole::Body => (14.0, 20.0),
        FontRole::Caption => (11.0, 18.0),
        FontRole::Mono => (14.0, 22.0),
    };
    let natural = characters * advance;
    if let Some(max_width) = request.max_width {
        let width = max_width.max(1.0);
        let lines = ((natural / width).ceil()).max(1.0);
        Size2::new(natural.min(width), lines * line)
    } else {
        Size2::new(natural, line)
    }
}

fn nonneg_step(value: f32) -> f32 {
    if value.is_finite() {
        value.abs()
    } else {
        0.0
    }
}

pub(super) fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());
    (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
}

pub(super) struct ActivePopover<M> {
    pub(super) owner_id: NodeId,
    pub(super) content_id: NodeId,
    pub(super) anchor_id: NodeId,
    pub(super) anchor_rect: Rect,
    pub(super) bounds: Rect,
    pub(super) dismiss: Option<Rc<M>>,
    pub(super) layout: LayoutBox,
}

#[cfg(feature = "dialog")]
pub(super) struct ActiveModal<M> {
    pub(super) owner_id: NodeId,
    pub(super) bounds: Rect,
    pub(super) dismiss: Option<Rc<M>>,
    pub(super) layout: LayoutBox,
    pub(super) scroll_y: f32,
    pub(super) scroll_max: f32,
}

pub(super) fn vec_map_get<'a, K: PartialEq, V>(map: &'a [(K, V)], key: &K) -> Option<&'a V> {
    map.iter().find_map(|(k, v)| (k == key).then_some(v))
}

pub(super) fn vec_map_get_mut<'a, K: PartialEq, V>(
    map: &'a mut [(K, V)],
    key: &K,
) -> Option<&'a mut V> {
    map.iter_mut().find_map(|(k, v)| (k == key).then_some(v))
}

pub(super) fn vec_map_insert<K: PartialEq, V>(map: &mut Vec<(K, V)>, key: K, value: V) {
    if let Some(existing) = vec_map_get_mut(map, &key) {
        *existing = value;
    } else {
        map.push((key, value));
    }
}

pub(super) fn vec_map_or_insert_with<K: PartialEq, V>(
    map: &mut Vec<(K, V)>,
    key: K,
    make: impl FnOnce() -> V,
) -> &mut V {
    let pos = match map.iter().position(|(k, _)| *k == key) {
        Some(pos) => pos,
        None => {
            let pos = map.len();
            map.push((key, make()));
            pos
        }
    };
    &mut map[pos].1
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ScrollAreaState {
    pub(super) offset: f32,
    pub(super) max: f32,
    pub(super) bounds: Rect,
    pub(super) viewport: Rect,
    pub(super) content_h: f32,
}

pub(super) struct ScrollAreaEntry {
    pub(super) id: NodeId,
    pub(super) key: Option<String>,
    pub(super) state: ScrollAreaState,
    pub(super) seen: bool,
}

#[cfg(feature = "virtual-list")]
pub(super) struct VirtualListCache {
    pub(super) first: usize,
    pub(super) stride: f32,
    pub(super) pad_left: f32,
    pub(super) pad_top: f32,
    pub(super) layouts: Vec<LayoutBox>,
}

/// Owns only interaction/animation state. Drop it to reset focus and motion;
/// the application keeps its own model and rebuilds the `View` from it.
pub(super) struct Point {
    pub(super) x: f32,
    pub(super) y: f32,
}

pub struct Ui<M> {
    pub(super) anim: AnimationManager,
    pub(super) spinner_visible: bool,
    pub(super) spinner_phase: f32,
    pub(super) pointer: (f32, f32),
    pub(super) hovered: Option<NodeId>,
    pub(super) pressed: Option<NodeId>,
    pub(in crate::ui::runtime) reorder: Option<Reorder<M>>,
    pub(super) dragging: Option<NodeId>,
    pub(super) drag_value: Option<f32>,
    pub(super) focus: Option<NodeId>,
    pub(super) hits: Vec<HitTarget>,
    pub(super) controls: HashMap<NodeId, ControlEntry<M>>,
    pub(super) focus_order: Vec<NodeId>,
    pub(crate) accessibility: Vec<AccessibilityNode>,
    pub(super) requested_target: Option<(String, bool)>,
    pub(super) known_controls: HashSet<NodeId>,
    pub(super) last_layout: Option<LayoutBox>,
    pub(super) prepared_at: Option<Instant>,
    pub(super) events: Vec<UiEvent<M>>,
    pub(super) text_cursors: Vec<(NodeId, TextCursor)>,
    #[cfg(feature = "text-area")]
    pub(super) text_edits: Vec<(NodeId, TextEdit)>,
    pub(super) scroll_y: f32,
    pub(super) scroll_max: f32,
    pub(super) hit_clip: Option<Rect>,
    pub(super) text_caret: Option<Rect>,
    pub(super) preedit: Option<(NodeId, String, usize)>,
    pub(super) tooltips: Vec<(NodeId, (String, Rect))>,
    pub(super) context_menus: Vec<(NodeId, Rect, Rc<M>)>,
    pub(super) double_clicks: Vec<(NodeId, Rect, Rc<M>)>,
    pub(super) tooltip_target: Option<NodeId>,
    pub(super) tooltip_active: Option<(String, Rect)>,
    pub(super) popover: Option<ActivePopover<M>>,
    #[cfg(feature = "dialog")]
    pub(super) modal: Option<ActiveModal<M>>,
    #[cfg(feature = "dialog")]
    pub(super) modal_saved_focus: Option<NodeId>,
    pub(super) scroll_areas: Vec<ScrollAreaEntry>,
    pub(super) control_scroll_parent: Vec<(NodeId, NodeId)>,
    #[cfg(feature = "virtual-list")]
    pub(super) virtual_lists: Vec<(NodeId, VirtualListCache)>,
}

impl<M> Ui<M> {
    pub fn new() -> Self {
        Self {
            anim: AnimationManager::new(),
            spinner_visible: false,
            spinner_phase: 0.0,
            pointer: (0.0, 0.0),
            hovered: None,
            pressed: None,
            reorder: None,
            dragging: None,
            drag_value: None,
            focus: None,
            hits: Vec::new(),
            controls: HashMap::new(),
            focus_order: Vec::new(),
            accessibility: Vec::new(),
            requested_target: None,
            known_controls: HashSet::new(),
            last_layout: None,
            prepared_at: None,
            events: Vec::new(),
            text_cursors: Vec::new(),
            #[cfg(feature = "text-area")]
            text_edits: Vec::new(),
            scroll_y: 0.0,
            scroll_max: 0.0,
            hit_clip: None,
            text_caret: None,
            preedit: None,
            tooltips: Vec::new(),
            context_menus: Vec::new(),
            double_clicks: Vec::new(),
            tooltip_target: None,
            tooltip_active: None,
            popover: None,
            #[cfg(feature = "dialog")]
            modal: None,
            #[cfg(feature = "dialog")]
            modal_saved_focus: None,
            scroll_areas: Vec::new(),
            control_scroll_parent: Vec::new(),
            #[cfg(feature = "virtual-list")]
            virtual_lists: Vec::new(),
        }
    }

    /// Vertical scroll offset of a keyed `scroll_area` or `virtual_list`.
    pub fn scroll_area_offset(&self, key: &str) -> Option<f32> {
        self.scroll_areas
            .iter()
            .find(|entry| entry.key.as_deref() == Some(key))
            .map(|entry| entry.state.offset)
    }

    /// Maximum vertical scroll offset of a keyed `scroll_area` or `virtual_list`.
    pub fn scroll_area_max(&self, key: &str) -> Option<f32> {
        self.scroll_areas
            .iter()
            .find(|entry| entry.key.as_deref() == Some(key))
            .map(|entry| entry.state.max)
    }

    /// Currently visible hover tooltip text and anchor rectangle, if revealed.
    pub fn active_tooltip(&self) -> Option<(&str, Rect)> {
        if self.anim.get(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL)) <= 0.01 {
            return None;
        }
        self.tooltip_active
            .as_ref()
            .map(|(text, anchor)| (text.as_str(), *anchor))
    }

    pub fn last_layout(&self) -> Option<&LayoutBox> {
        self.last_layout.as_ref()
    }

    /// End of layout and interaction preparation, before drawing the last
    /// painted view. Only recorded when the paint meter is enabled.
    pub fn prepared_at(&self) -> Option<Instant> {
        self.prepared_at
    }

    /// Accessibility snapshot from the latest layout, in view order. Hosts
    /// can map it to UI Automation; offscreen focusable nodes remain present
    /// with `visible == false`.
    pub fn accessibility(&self) -> &[AccessibilityNode] {
        &self.accessibility
    }

    /// Find an accessible node by its authored stable key.
    pub fn accessibility_node(&self, key: &str) -> Option<&AccessibilityNode> {
        self.accessibility
            .iter()
            .find(|node| node.key.as_deref() == Some(key))
    }
    pub fn hovered(&self) -> Option<NodeId> {
        self.hovered
    }

    /// Stable application key under the pointer, even after a layout change.
    pub fn hovered_key(&self) -> Option<&str> {
        self.controls.get(&self.hovered?)?.key.as_deref()
    }

    /// Keys of the pressed control and a different drop target under the
    /// pointer. Query before pointer_up releases capture. Both must be visible.
    pub fn drag_keys(&self, x: f32, y: f32) -> Option<(&str, &str)> {
        let source = self.pressed?;
        let target = self.hit_at_point(x, y)?.id;
        if source == target {
            return None;
        }
        let key = |id| self.controls.get(&id)?.key.as_deref();
        Some((key(source)?, key(target)?))
    }

    pub fn focused(&self) -> Option<NodeId> {
        self.focus
    }

    /// Stable application key of the focused control, when it supplied one.
    /// Hosts use this to keep external model refreshes from overwriting an
    /// actively edited field without coupling the library to business state.
    pub fn focused_key(&self) -> Option<&str> {
        self.focus
            .and_then(|id| self.controls.get(&id))
            .and_then(|entry| entry.key.as_deref())
    }

    /// True while the pointer is over an enabled control, including text fields.
    pub fn hovered_interactive(&self) -> bool {
        self.hovered.is_some()
    }

    /// True when the hovered runtime control accepts text rather than a click.
    pub fn hovered_text(&self) -> bool {
        self.hovered
            .and_then(|id| self.hit_of(id))
            .is_some_and(|hit| match hit.kind {
                HitKind::TextInput => true,
                #[cfg(feature = "text-area")]
                HitKind::TextArea => true,
                _ => false,
            })
    }
    pub fn wants_frames(&self) -> bool {
        self.spinner_visible
            || self.anim.moving()
            || self.reorder.as_ref().is_some_and(|drag| drag.anim.moving())
    }

    /// Active control tracks, drag transitions and the shared spinner clock.
    pub fn active_animations(&self) -> usize {
        self.anim.active_count()
            + usize::from(self.spinner_visible)
            + self
                .reorder
                .as_ref()
                .map_or(0, |drag| drag.anim.active_count())
    }

    pub(crate) fn hit_bounds(&self, id: NodeId) -> Option<Rect> {
        self.hit_of(id).map(|hit| hit.rect)
    }

    /// Caret rectangle in window coordinates from the most recent scrolled
    /// paint, for an IME candidate window or accessibility caret. `None` when
    /// no editable field is focused.
    pub fn text_caret(&self) -> Option<Rect> {
        self.text_caret
    }

    pub fn has_text_focus(&self) -> bool {
        self.focus
            .and_then(|id| self.controls.get(&id))
            .is_some_and(|entry| {
                !entry.disabled
                    && match entry.kind {
                        ControlKind::TextInput { .. } => true,
                        #[cfg(feature = "text-area")]
                        ControlKind::TextArea { .. } => true,
                        _ => false,
                    }
            })
    }

    /// Vertical page scroll in DIP from the most recent scrolled layout.
    pub fn scroll_offset(&self) -> f32 {
        self.scroll_y
    }

    pub fn scroll_max(&self) -> f32 {
        self.scroll_max
    }

    /// Scroll a page by whole wheel notches. Positive `delta` is wheel-up.
    /// Returns true when the page has overflow, even at a scroll boundary.
    pub fn wheel(&mut self, delta: i32, step: f32) -> bool {
        #[cfg(feature = "dialog")]
        if let Some(modal) = &mut self.modal {
            if modal.scroll_max > 0.0 && delta != 0 {
                let direction = if delta > 0 { -1.0 } else { 1.0 };
                let next =
                    (modal.scroll_y + direction * nonneg_step(step)).clamp(0.0, modal.scroll_max);
                let shift = modal.scroll_y - next;
                modal.scroll_y = next;
                if shift != 0.0 {
                    for hit in &mut self.hits {
                        hit.rect.y += shift;
                    }
                    for control in self.controls.values_mut() {
                        control.bounds.y += shift;
                    }
                    if let Some(caret) = self.text_caret.as_mut() {
                        caret.y += shift;
                    }
                }
            }
            return true;
        }
        #[cfg(feature = "text-area")]
        if let Some(hit) = self.hit_at_point(self.pointer.0, self.pointer.1) {
            if hit.kind == HitKind::TextArea {
                let value = self.area_value(hit.id);
                if let (Some(value), Some(edit)) =
                    (value, vec_map_get_mut(&mut self.text_edits, &hit.id))
                {
                    if edit.wheel(&value, self.pointer.0, self.pointer.1, delta) {
                        return true;
                    }
                }
            }
        }
        // Check local scroll areas from innermost to outermost; bubble at boundaries.
        if delta != 0 {
            let direction = if delta > 0 { -1.0 } else { 1.0 };
            let step = nonneg_step(step);
            let mut scrolled = None;
            for entry in self.scroll_areas.iter_mut().rev() {
                if entry.state.max <= 0.0
                    || !entry
                        .state
                        .viewport
                        .contains(self.pointer.0, self.pointer.1)
                {
                    continue;
                }
                let next = (entry.state.offset + direction * step).clamp(0.0, entry.state.max);
                let shift = entry.state.offset - next;
                if shift.abs() > 0.001 {
                    entry.state.offset = next;
                    scrolled = Some((entry.id, shift));
                    break;
                }
            }
            if let Some((area_id, shift)) = scrolled {
                self.shift_scroll_area_children(area_id, shift);
                return true;
            }
        }
        if self.scroll_max <= 0.0 {
            return false;
        }
        if delta != 0 {
            let direction = if delta > 0 { -1.0 } else { 1.0 };
            let next = self.scroll_y + direction * nonneg_step(step);
            self.scroll_to(next);
        }
        true
    }

    /// Move the page and keep the rectangles used by pointer input, focus
    /// reveal, and IME placement in sync even before the next repaint.
    fn scroll_to(&mut self, next: f32) {
        let next = next.clamp(0.0, self.scroll_max);
        let shift = self.scroll_y - next;
        if shift == 0.0 {
            return;
        }
        self.scroll_y = next;
        if let Some(drag) = &mut self.reorder {
            drag.scroll(shift);
            drag.update(self.pointer.0, self.pointer.1, self.hit_clip);
        }
        for hit in &mut self.hits {
            hit.rect.y += shift;
        }
        for control in self.controls.values_mut() {
            control.bounds.y += shift;
        }
        if let Some(caret) = self.text_caret.as_mut() {
            caret.y += shift;
        }
        if let Some(pop) = self.popover.as_mut() {
            pop.anchor_rect.y += shift;
            pop.bounds.y += shift;
        }
        for (_, (_, anchor)) in &mut self.tooltips {
            anchor.y += shift;
        }
        for (_, r, _) in &mut self.context_menus {
            r.y += shift;
        }
        for (_, r, _) in &mut self.double_clicks {
            r.y += shift;
        }
        if let Some((_, anchor)) = self.tooltip_active.as_mut() {
            anchor.y += shift;
        }
        for entry in &mut self.scroll_areas {
            entry.state.bounds.y += shift;
            entry.state.viewport.y += shift;
        }
    }

    pub(super) fn shift_scroll_area_children(&mut self, area_id: NodeId, shift: f32) {
        let mut inside = Vec::new();
        for &(ctrl_id, parent_area) in &self.control_scroll_parent {
            if parent_area == area_id {
                inside.push(ctrl_id);
            }
        }
        if inside.is_empty() {
            return;
        }
        for hit in &mut self.hits {
            if inside.contains(&hit.id) {
                hit.rect.y += shift;
            }
        }
        for (&ctrl_id, control) in &mut self.controls {
            if inside.contains(&ctrl_id) {
                control.bounds.y += shift;
            }
        }
        if self.focus.is_some_and(|f| inside.contains(&f)) {
            if let Some(caret) = self.text_caret.as_mut() {
                caret.y += shift;
            }
        }
    }

    /// Bring a focused control into the clipped viewport, with a small margin
    /// when it fits. Oversized controls align to the top so their upper part
    /// remains reachable. Uses the full bounds recorded by the latest layout.
    pub(super) fn reveal_focus(&mut self, id: NodeId) {
        if let Some(&area_id) = vec_map_get(&self.control_scroll_parent, &id) {
            if let (Some(entry), Some(area_entry)) = (
                self.controls.get(&id),
                self.scroll_areas.iter_mut().find(|e| e.id == area_id),
            ) {
                let bounds = entry.bounds;
                let area_bounds = area_entry.state.bounds;
                if area_entry.state.max > 0.0 && area_bounds.h > 0.0 {
                    let margin = 8.0_f32.min(area_bounds.h / 4.0);
                    let top = area_bounds.y + margin;
                    let bottom = area_bounds.bottom() - margin;
                    let delta = if bounds.y < top || bounds.h > bottom - top {
                        bounds.y - top
                    } else if bounds.bottom() > bottom {
                        bounds.bottom() - bottom
                    } else {
                        0.0
                    };
                    if delta != 0.0 {
                        let next =
                            (area_entry.state.offset + delta).clamp(0.0, area_entry.state.max);
                        let shift = area_entry.state.offset - next;
                        area_entry.state.offset = next;
                        if shift.abs() > 0.001 {
                            self.shift_scroll_area_children(area_id, shift);
                        }
                    }
                }
            }
        }
        if let Some(entry) = self.controls.get(&id) {
            self.reveal_bounds(entry.bounds);
        }
    }

    pub(crate) fn request_target(&mut self, key: String, focus: bool) {
        self.requested_target = Some((key, focus));
    }

    pub(super) fn reveal_bounds(&mut self, bounds: Rect) {
        if self.scroll_max <= 0.0 {
            return;
        }
        let Some(viewport) = self.hit_clip else {
            return;
        };
        let margin = 8.0_f32.min(viewport.h / 4.0);
        let top = viewport.y + margin;
        let bottom = viewport.bottom() - margin;
        let shift = if bounds.y < top || bounds.h > bottom - top {
            bounds.y - top
        } else if bounds.bottom() > bottom {
            bounds.bottom() - bottom
        } else {
            0.0
        };
        if shift != 0.0 {
            self.scroll_to(self.scroll_y + shift);
        }
    }
    /// Advance control animations. The host supplies a monotonic `now` and a
    /// clamped dt; callers keep painting only while `wants_frames()` is true.
    pub fn tick(&mut self, now: Instant, dt: f32) -> bool {
        if self.spinner_visible {
            self.spinner_phase = (self.spinner_phase + dt).rem_euclid(1.0);
        }
        let reordering = self
            .reorder
            .as_mut()
            .is_some_and(|drag| drag.anim.tick(now, dt));
        let moved = self.anim.tick(now, dt);
        if self.tooltip_target.is_some()
            && self.anim.get(TrackId::new(TOOLTIP_TRACK_ID, CH_ARM)) >= 0.99
            && self.anim.goal(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL)) < 1.0
        {
            self.anim
                .set_goal(TrackId::new(TOOLTIP_TRACK_ID, CH_REVEAL), 1.0, REVEAL);
        }
        moved || reordering || self.spinner_visible
    }

    pub fn take_events(&mut self) -> Vec<UiEvent<M>> {
        std::mem::take(&mut self.events)
    }

    pub(super) fn set_channel(&mut self, id: NodeId, channel: u8, goal: f32, motion: Motion) {
        self.anim
            .set_goal(TrackId::new(id.anim_id(), channel), goal, motion);
    }

    #[cfg(test)]
    pub(super) fn prepare_for_test(
        &mut self,
        view: &View<M>,
        viewport: Size2,
        meter: &dyn TextMeasure,
    ) -> LayoutBox {
        let layout = compute_layout(view, viewport, meter);
        self.hit_clip = Some(Rect::new(0.0, 0.0, viewport.width, viewport.height));
        self.prepare(view, &layout, 0.0, 0.0, meter);
        self.last_layout = Some(layout.clone());
        layout
    }

    #[cfg(test)]
    pub(super) fn prepare_scrolled_for_test(
        &mut self,
        view: &View<M>,
        viewport: Size2,
        meter: &dyn TextMeasure,
    ) -> f32 {
        self.prepare_scrolled(view, viewport, meter)
    }

    #[cfg(feature = "text-area")]
    pub(super) fn area_value(&self, id: NodeId) -> Option<String> {
        match &self.controls.get(&id)?.kind {
            ControlKind::TextArea { value, .. } => Some(value.clone()),
            _ => None,
        }
    }
}

impl<M> Default for Ui<M> {
    fn default() -> Self {
        Self::new()
    }
}
