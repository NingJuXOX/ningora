//! Stateful runtime for the declarative view tree: layout, hit testing, focus,
//! animation and event emission. Rendering still uses the proven widgets.

mod choices;
mod reorder;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Instant;

use crate::anim::{
    AnimationManager, Motion, TrackId, CH_FOCUS, CH_HOVER, CH_PRESS, CH_VALUE, FOCUS, HOVER, KNOB,
    PRESS,
};
use crate::geom::Rect;
use crate::interact::Visual;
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
use super::view::{CustomRender, NodeKind, TextFilter, View};
use reorder::Reorder;

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
}

struct DrawContext<'a> {
    parent_disabled: bool,
    target: &'a ID2D1HwndRenderTarget,
    fonts: &'a Fonts,
    palette: Palette,
    lifted: Option<(CustomRender, Rect, f32)>,
}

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

    fn child(parent: u64, index: usize, key: Option<&str>) -> Self {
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

    fn anim_id(self) -> u32 {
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

const ROOT_SEED: u64 = 0x6e69_6e67_6f72_615f;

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
enum HitKind {
    Button,
    Toggle,
    Slider,
    TextInput,
    #[cfg(feature = "text-area")]
    TextArea,
}

#[derive(Clone, Copy)]
struct HitTarget {
    id: NodeId,
    rect: Rect,
    kind: HitKind,
}

enum ControlKind<M> {
    Button {
        action: Option<Rc<M>>,
    },
    Toggle {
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
struct TextCursor {
    caret: usize,
    selected_all: bool,
}

struct ControlEntry<M> {
    bounds: Rect,
    kind: ControlKind<M>,
    key: Option<String>,
    disabled: bool,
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

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());
    (right > x && bottom > y).then(|| Rect::new(x, y, right - x, bottom - y))
}

/// Owns only interaction/animation state. Drop it to reset focus and motion;
/// the application keeps its own model and rebuilds the `View` from it.
pub struct Ui<M> {
    anim: AnimationManager,
    spinner_visible: bool,
    spinner_phase: f32,
    pointer: (f32, f32),
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
    reorder: Option<Reorder<M>>,
    dragging: Option<NodeId>,
    drag_value: Option<f32>,
    focus: Option<NodeId>,
    hits: Vec<HitTarget>,
    controls: HashMap<NodeId, ControlEntry<M>>,
    focus_order: Vec<NodeId>,
    pub(crate) accessibility: Vec<AccessibilityNode>,
    requested_target: Option<(String, bool)>,
    known_controls: HashSet<NodeId>,
    last_layout: Option<LayoutBox>,
    prepared_at: Option<Instant>,
    events: Vec<UiEvent<M>>,
    text_cursors: HashMap<NodeId, TextCursor>,
    #[cfg(feature = "text-area")]
    text_edits: HashMap<NodeId, TextEdit>,
    scroll_y: f32,
    scroll_max: f32,
    hit_clip: Option<Rect>,
    text_caret: Option<Rect>,
    preedit: Option<(NodeId, String, usize)>,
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
            text_cursors: HashMap::new(),
            #[cfg(feature = "text-area")]
            text_edits: HashMap::new(),
            scroll_y: 0.0,
            scroll_max: 0.0,
            hit_clip: None,
            text_caret: None,
            preedit: None,
        }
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
        #[cfg(feature = "text-area")]
        if let Some(hit) = self.hit_at_point(self.pointer.0, self.pointer.1) {
            if hit.kind == HitKind::TextArea {
                let value = self.area_value(hit.id);
                if let (Some(value), Some(edit)) = (value, self.text_edits.get_mut(&hit.id)) {
                    if edit.wheel(&value, self.pointer.0, self.pointer.1, delta) {
                        return true;
                    }
                }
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
    }

    /// Bring a focused control into the clipped viewport, with a small margin
    /// when it fits. Oversized controls align to the top so their upper part
    /// remains reachable. Uses the full bounds recorded by the latest layout.
    fn reveal_focus(&mut self, id: NodeId) {
        if let Some(entry) = self.controls.get(&id) {
            self.reveal_bounds(entry.bounds);
        }
    }

    pub(crate) fn request_target(&mut self, key: String, focus: bool) {
        self.requested_target = Some((key, focus));
    }

    fn reveal_bounds(&mut self, bounds: Rect) {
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
        );
        self.last_layout = Some(layout);
        self.scroll_max
    }

    fn prepare_viewport(&mut self, view: &View<M>, layout: &LayoutBox, clip: Rect) {
        let resized = self
            .hit_clip
            .is_some_and(|old| old.w != clip.w || old.h != clip.h);
        let keep_visible = resized && self.focus.is_some_and(|id| self.hit_of(id).is_some());
        self.hit_clip = Some(clip);
        self.prepare(view, layout, clip.x, clip.y - self.scroll_y);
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
            self.prepare(view, layout, clip.x, clip.y - self.scroll_y);
        }
    }

    pub(crate) fn prepare_overlay(&mut self, view: &View<M>, layout: &LayoutBox, clip: Rect) {
        self.scroll_max = (layout.rect.h - clip.h).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, self.scroll_max);
        self.prepare_viewport(view, layout, clip);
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
        self.anim.tick(now, dt) || reordering || self.spinner_visible
    }

    pub fn take_events(&mut self) -> Vec<UiEvent<M>> {
        std::mem::take(&mut self.events)
    }

    fn set_channel(&mut self, id: NodeId, channel: u8, goal: f32, motion: Motion) {
        self.anim
            .set_goal(TrackId::new(id.anim_id(), channel), goal, motion);
    }

    fn set_hover(&mut self, next: Option<NodeId>) {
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
    }

    fn set_focus(&mut self, next: Option<NodeId>) {
        if self.focus == next {
            return;
        }
        self.preedit = None;
        if let Some(old) = self.focus.take() {
            if let Some(cursor) = self.text_cursors.get_mut(&old) {
                cursor.selected_all = false;
            }
            self.set_channel(old, CH_FOCUS, 0.0, FOCUS);
            #[cfg(feature = "text-area")]
            if self
                .controls
                .get(&old)
                .is_some_and(|entry| matches!(entry.kind, ControlKind::TextArea { .. }))
            {
                if let Some(edit) = self.text_edits.get_mut(&old) {
                    edit.clear_selection();
                }
            }
        }
        if let Some(id) = next {
            self.set_channel(id, CH_FOCUS, 1.0, FOCUS);
        }
        self.focus = next;
    }

    fn hit_at_point(&self, x: f32, y: f32) -> Option<HitTarget> {
        self.hits
            .iter()
            .rev()
            .find(|hit| hit.rect.contains(x, y))
            .copied()
    }

    fn hit_of(&self, id: NodeId) -> Option<HitTarget> {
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
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.reorder = None;
        self.pointer = (x, y);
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

    fn place_text_caret(&mut self, id: NodeId, x: f32) {
        let Some(ControlEntry {
            kind: ControlKind::TextInput { value, .. },
            disabled: false,
            ..
        }) = self.controls.get(&id)
        else {
            return;
        };
        let Some(hit) = self.hit_of(id) else {
            return;
        };
        let caret = widgets::caret_index(value, hit.rect, x).min(value.chars().count());
        self.text_cursors.insert(
            id,
            TextCursor {
                caret,
                selected_all: false,
            },
        );
    }

    #[cfg(feature = "text-area")]
    fn move_area_pointer(&mut self, id: NodeId, x: f32, y: f32, dragging: bool) {
        let Some(value) = self.area_value(id) else {
            return;
        };
        if let Some(edit) = self.text_edits.get_mut(&id) {
            if dragging {
                edit.drag(&value, x, y);
            } else {
                edit.click(&value, x, y);
            }
        }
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

    fn emit_slider_value(&mut self, id: NodeId, value: f32) {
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

    /// Build the layout, then sync the hit table and animation goals. `paint`
    /// calls this before drawing; tests call it without a Direct2D target.
    fn prepare(&mut self, view: &View<M>, layout: &LayoutBox, origin_x: f32, origin_y: f32) {
        self.hits.clear();
        self.controls.clear();
        self.focus_order.clear();
        self.accessibility.clear();
        self.text_caret = None;
        self.spinner_visible = false;
        self.collect(
            view,
            layout,
            ROOT_SEED,
            0,
            Point {
                x: origin_x,
                y: origin_y,
            },
            false,
        );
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
        self.sync_reorder();
        if self.known_controls.len() != self.controls.len() {
            self.known_controls
                .retain(|id| self.controls.contains_key(id));
            // Keep off-screen controls. Only a change in membership needs a sweep.
            let live: HashSet<_> = self.known_controls.iter().map(|id| id.anim_id()).collect();
            self.anim.retain_controls(|id| live.contains(&id));
        }
        #[cfg(feature = "text-area")]
        self.text_edits.retain(|id, _| {
            self.controls
                .get(id)
                .is_some_and(|c| matches!(c.kind, ControlKind::TextArea { .. }))
        });
        self.text_cursors.retain(|id, _| {
            self.controls
                .get(id)
                .is_some_and(|c| matches!(c.kind, ControlKind::TextInput { .. }))
        });
    }

    fn collect(
        &mut self,
        view: &View<M>,
        layout: &LayoutBox,
        parent: u64,
        index: usize,
        origin: Point,
        parent_disabled: bool,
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
        let mut value_goal = None;
        let mut disabled = parent_disabled || view.disabled;
        let control = match &view.kind {
            NodeKind::Button { action, .. }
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
                let cursor = self.text_cursors.entry(id).or_insert(TextCursor {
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
                self.text_edits
                    .entry(id)
                    .or_insert_with(|| {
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
            _ => None,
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
        let parent_id = if parent == ROOT_SEED {
            None
        } else {
            Some(NodeId(parent))
        };
        let mut described = self.describe_node(view, id, parent_id, rect);
        described.enabled &= !disabled;
        if matches!(view.kind, NodeKind::Progress(None)) && described.visible {
            self.spinner_visible = true;
        }
        self.accessibility.push(described);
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
                child_index,
                Point {
                    x: rect.x,
                    y: rect.y,
                },
                parent_disabled || view.disabled,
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
        let mut enabled = !view.disabled;
        match &view.kind {
            NodeKind::Container | NodeKind::Card => {}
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
            NodeKind::Custom { action, .. } => {
                if action.is_some() {
                    role = AccessibilityRole::Button;
                    default_name = key.clone().unwrap_or_default();
                } else {
                    role = AccessibilityRole::Custom;
                }
            }
            NodeKind::Divider => role = AccessibilityRole::Divider,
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
            selected: view.accessible_selected,
            enabled,
            focused: self.focus == Some(id),
            bounds,
            visible: self
                .hit_clip
                .is_none_or(|clip| intersect(bounds, clip).is_some()),
        }
    }

    fn visual(&self, id: NodeId, disabled: bool) -> Visual {
        let aid = id.anim_id();
        Visual {
            hover: if disabled {
                0.0
            } else {
                self.anim.get(TrackId::new(aid, CH_HOVER))
            },
            press: if disabled {
                0.0
            } else {
                self.anim.get(TrackId::new(aid, CH_PRESS))
            },
            focus: if disabled {
                0.0
            } else {
                self.anim.get(TrackId::new(aid, CH_FOCUS))
            },
            disabled,
        }
    }

    /// Layout, hit-test, draw and update controls. Rebuild `view` from your
    /// model each frame; interaction state and motion stay inside `Ui`.
    pub fn paint(
        &mut self,
        view: &View<M>,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
    ) {
        self.paint_at(view, target, fonts, palette, viewport, 0.0, 0.0);
    }

    /// Paint a viewport whose top-left is at `(origin_x, origin_y)` in window
    /// coordinates. Clipped hits and IME coordinates use the same origin.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_at(
        &mut self,
        view: &View<M>,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
        origin_x: f32,
        origin_y: f32,
    ) {
        let meter = DirectMeter { fonts };
        let layout = compute_layout(view, viewport, &meter);
        self.scroll_y = 0.0;
        self.scroll_max = 0.0;
        self.paint_layout(
            view, layout, target, fonts, palette, viewport, origin_x, origin_y,
        );
    }

    /// Paint a vertically scrollable page. Its root is laid out at natural
    /// height, clipped to `viewport`, and shifted by the offset retained from
    /// [`Self::wheel`]. Returns the maximum scroll offset for this frame.
    #[allow(clippy::too_many_arguments)]
    pub fn paint_scrolled_at(
        &mut self,
        view: &View<M>,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
        origin_x: f32,
        origin_y: f32,
    ) -> f32 {
        let meter = DirectMeter { fonts };
        let layout = compute_content_layout(view, viewport.width, &meter);
        self.scroll_max = (layout.rect.h - viewport.height).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, self.scroll_max);
        self.paint_layout(
            view, layout, target, fonts, palette, viewport, origin_x, origin_y,
        );
        self.scroll_max
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_layout(
        &mut self,
        view: &View<M>,
        layout: LayoutBox,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        viewport: Size2,
        origin_x: f32,
        origin_y: f32,
    ) {
        let clip = Rect::new(origin_x, origin_y, viewport.width, viewport.height);
        self.prepare_viewport(view, &layout, clip);
        self.draw_layout(view, layout, target, fonts, palette, clip);
    }

    pub(crate) fn draw_layout(
        &mut self,
        view: &View<M>,
        layout: LayoutBox,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        clip: Rect,
    ) {
        let content_y = clip.y - self.scroll_y;
        self.prepared_at = paint::meter_stamp();
        let mut context = DrawContext {
            parent_disabled: false,
            target,
            fonts,
            palette,
            lifted: None,
        };
        // Focus rings animate up to 6 DIP outside layout bounds (plus stroke).
        // Keep hit testing on the viewport, but leave room for visual overflow.
        paint::clip_push(target, clip.inset(-7.0));
        self.draw(
            view,
            &layout,
            ROOT_SEED,
            0,
            Point {
                x: clip.x,
                y: content_y,
            },
            &mut context,
        );
        if let Some((render, rect, radius)) = context.lifted {
            let mut hits = Vec::new();
            let mut paint = widgets::Paint {
                target,
                fonts,
                palette,
                hits: &mut hits,
            };
            paint::shadow(target, rect, radius, &palette);
            render(&mut paint, rect, Visual::pressed());
            paint::stroke(
                target,
                rect.inset(0.75),
                (radius - 0.75).max(0.0),
                palette.accent,
                1.0,
                1.5,
            );
        }
        paint::clip_pop(target);
        self.last_layout = Some(layout);
    }

    fn draw(
        &mut self,
        view: &View<M>,
        layout: &LayoutBox,
        parent: u64,
        index: usize,
        origin: Point,
        context: &mut DrawContext<'_>,
    ) {
        if view.opacity == 0.0 {
            return;
        }
        let target = context.target;
        let _opacity = paint::opacity_layer(target, view.opacity);
        let inactive = context.parent_disabled || view.disabled;
        let fonts = context.fonts;
        let palette = context.palette;
        let id = NodeId::child(parent, index, view.key.as_deref());
        let rect = Rect::new(
            origin.x + layout.rect.x,
            origin.y + layout.rect.y + view.offset_y,
            layout.rect.w,
            layout.rect.h,
        );
        match &view.kind {
            NodeKind::Container => {}
            NodeKind::Card => widgets::card_background(target, rect, &palette),
            NodeKind::Progress(value) => {
                if self
                    .hit_clip
                    .is_none_or(|clip| intersect(rect, clip).is_some())
                {
                    widgets::progress_indicator(target, rect, &palette, *value, self.spinner_phase);
                }
            }
            NodeKind::Text { text, role } => {
                let format = match role {
                    FontRole::Title => &fonts.title,
                    FontRole::Body => &fonts.body,
                    FontRole::Caption => &fonts.caption,
                    FontRole::Mono => &fonts.area,
                };
                let ink = match role {
                    FontRole::Title | FontRole::Body => palette.text,
                    FontRole::Caption | FontRole::Mono => palette.muted,
                };
                paint::text(target, format, text, rect, ink, 1.0);
            }
            NodeKind::Button {
                label,
                role,
                action,
                ..
            } => {
                if view.children.is_empty()
                    && self
                        .hit_clip
                        .is_some_and(|clip| intersect(rect, clip).is_none())
                {
                    return;
                }
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::button(&mut paint, rect, label, *role, visual, None);
            }
            NodeKind::Switch { value, action } | NodeKind::SwitchRow { value, action } => {
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                let knob = if disabled {
                    if *value {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    self.anim.get(TrackId::new(id.anim_id(), CH_VALUE))
                };
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                let track = if matches!(view.kind, NodeKind::SwitchRow { .. }) {
                    let slot = layout.children[1].rect;
                    Rect::new(rect.x + slot.x, rect.y + slot.y, slot.w, slot.h)
                } else {
                    rect
                };
                widgets::switch(&mut paint, track, knob, visual, None);
            }
            NodeKind::Slider { value, on_change } => {
                let disabled = inactive || on_change.is_none();
                let visual = self.visual(id, disabled);
                let shown = if disabled {
                    value.clamp(0.0, 1.0)
                } else {
                    self.anim.get(TrackId::new(id.anim_id(), CH_VALUE))
                };
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::slider(&mut paint, rect, shown, visual, None);
            }
            NodeKind::TextInput {
                value,
                placeholder,
                on_change,
                ..
            } => {
                let disabled = inactive || on_change.is_none();
                let visual = self.visual(id, disabled);
                let editing = !disabled && self.focus == Some(id);
                let caret = editing.then(|| {
                    self.text_cursors
                        .get(&id)
                        .map_or(value.chars().count(), |cursor| cursor.caret)
                        .min(value.chars().count())
                });
                let preview = self
                    .preedit
                    .as_ref()
                    .filter(|(owner, _, _)| *owner == id)
                    .map(|(_, text, cursor)| {
                        let selected = self.text_cursors.get(&id).is_some_and(|c| c.selected_all);
                        preedit_preview(value, caret.unwrap_or(0), selected, text, *cursor)
                    });
                let (value, caret) = preview
                    .as_ref()
                    .map_or((value.as_str(), caret), |(text, cursor)| {
                        (text.as_str(), Some(*cursor))
                    });
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                widgets::text_field(&mut paint, rect, value, placeholder, caret, visual, None);
                if let Some((_, text, _)) =
                    self.preedit.as_ref().filter(|(owner, _, _)| *owner == id)
                {
                    let selected = self.text_cursors.get(&id).is_some_and(|c| c.selected_all);
                    let start = if selected {
                        0
                    } else {
                        self.text_cursors.get(&id).map_or(0, |c| c.caret)
                    };
                    let left = rect.x + 12.0 + paint::text_prefix_width(value, start);
                    let right = rect.x
                        + 12.0
                        + paint::text_prefix_width(value, start + text.chars().count());
                    paint::clip_push(target, rect.inset(8.0));
                    paint::line(
                        target,
                        left,
                        rect.bottom() - 8.0,
                        right,
                        rect.bottom() - 8.0,
                        palette.text,
                        1.0,
                        1.0,
                    );
                    paint::clip_pop(target);
                }
                if let Some(index) = caret {
                    let x = rect.x + 12.0 + paint::text_prefix_width(value, index);
                    if self
                        .text_cursors
                        .get(&id)
                        .is_some_and(|cursor| cursor.selected_all)
                        && !value.is_empty()
                        && preview.is_none()
                    {
                        let width = paint::text_prefix_width(value, value.chars().count())
                            .min(rect.w - 20.);
                        paint::fill(
                            target,
                            Rect::new(rect.x + 12., rect.y + 8., width, rect.h - 16.),
                            2.,
                            palette.accent,
                            0.25,
                        );
                    }
                    self.text_caret =
                        Some(Rect::new(x, rect.y + 8.0, 1.5, (rect.h - 16.0).max(8.0)));
                }
            }
            #[cfg(feature = "text-area")]
            NodeKind::TextArea {
                value,
                placeholder,
                on_change,
            } => {
                let disabled = inactive || on_change.is_none();
                let visual = self.visual(id, disabled);
                let editing = !disabled && self.focus == Some(id);
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                let edit = self.text_edits.entry(id).or_default();
                let mut preview = self
                    .preedit
                    .as_ref()
                    .filter(|(owner, _, _)| *owner == id)
                    .map(|(_, text, cursor)| edit.preedit_preview(value, text, *cursor));
                let (value, edit, underline) = match preview.as_mut() {
                    Some((text, preview, range)) => (text.as_str(), preview, Some(range.clone())),
                    None => (value.as_str(), edit, None),
                };
                let _height = text_edit::text_area(
                    &mut paint,
                    rect,
                    value,
                    placeholder,
                    edit,
                    editing,
                    visual,
                    None,
                );
                if editing {
                    self.text_caret = edit.caret_rect(value);
                }
                if let Some(range) = underline {
                    let inner = rect.inset(10.0);
                    paint::clip_push(target, inner);
                    paint::area_underline(target, value, inner, edit.scroll(), range, palette.text);
                    paint::clip_pop(target);
                }
            }
            NodeKind::Swatch { color } => {
                paint::fill(target, rect, 6.0, *color, 1.0);
                paint::stroke(target, rect, 6.0, palette.line, 1.0, 1.0);
            }
            NodeKind::Custom { render, action } => {
                let mut rect = rect;
                if let (Some(drag), Some(key)) = (&self.reorder, &view.key) {
                    if let Some((position, lifted)) = drag.position(key) {
                        if lifted {
                            context.lifted = Some((render.clone(), position, drag.radius));
                            return;
                        }
                        rect = position;
                    }
                }
                let disabled = inactive || action.is_none();
                let visual = self.visual(id, disabled);
                let mut scratch = Vec::new();
                let mut paint = widgets::Paint {
                    target,
                    fonts,
                    palette,
                    hits: &mut scratch,
                };
                render(&mut paint, rect, visual);
            }
            NodeKind::Divider => paint::fill(target, rect, 0.0, palette.line, 1.0),
        }
        let previous = std::mem::replace(&mut context.parent_disabled, inactive);
        for (child_index, (child, child_layout)) in
            view.children.iter().zip(layout.children.iter()).enumerate()
        {
            self.draw(
                child,
                child_layout,
                id.0,
                child_index,
                Point {
                    x: rect.x,
                    y: rect.y,
                },
                context,
            );
        }
        context.parent_disabled = previous;
    }

    #[cfg(test)]
    fn prepare_for_test(
        &mut self,
        view: &View<M>,
        viewport: Size2,
        meter: &dyn TextMeasure,
    ) -> LayoutBox {
        let layout = compute_layout(view, viewport, meter);
        self.prepare(view, &layout, 0.0, 0.0);
        self.last_layout = Some(layout.clone());
        layout
    }

    #[cfg(test)]
    fn prepare_scrolled_for_test(
        &mut self,
        view: &View<M>,
        viewport: Size2,
        meter: &dyn TextMeasure,
    ) -> f32 {
        self.prepare_scrolled(view, viewport, meter)
    }

    #[cfg(feature = "text-area")]
    fn area_value(&self, id: NodeId) -> Option<String> {
        match &self.controls.get(&id)?.kind {
            ControlKind::TextArea { value, .. } => Some(value.clone()),
            _ => None,
        }
    }
}

impl<M: Clone> Ui<M> {
    fn activate(&mut self, id: NodeId) {
        let Some(entry) = self.controls.get(&id) else {
            return;
        };
        if entry.disabled {
            return;
        }
        let action = match &entry.kind {
            ControlKind::Button { action } | ControlKind::Toggle { action } => action.clone(),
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
                if hit.id == id && matches!(hit.kind, HitKind::Button | HitKind::Toggle) {
                    self.activate(id);
                }
            }
        }
        let hovered = self.hit_at_point(x, y).map(|hit| hit.id);
        self.set_hover(hovered);
    }

    fn text_value(&self, id: NodeId) -> Option<String> {
        match self.controls.get(&id)?.kind {
            ControlKind::TextInput { ref value, .. } => Some(value.clone()),
            _ => None,
        }
    }

    fn set_text_value(&mut self, id: NodeId, value: String, caret: usize) {
        self.text_cursors.insert(
            id,
            TextCursor {
                caret,
                selected_all: false,
            },
        );
        self.emit_text_change(id, value);
    }

    fn emit_text_change(&mut self, id: NodeId, value: String) {
        let Some(entry) = self.controls.get_mut(&id) else {
            return;
        };
        let (stored, on_change) = match &mut entry.kind {
            ControlKind::TextInput {
                value, on_change, ..
            } => (value, on_change),
            #[cfg(feature = "text-area")]
            ControlKind::TextArea { value, on_change } => (value, on_change),
            _ => return,
        };
        *stored = value.clone();
        self.events.push(UiEvent {
            id,
            key: entry.key.clone(),
            message: on_change(value),
        });
    }

    fn insert_text(&mut self, id: NodeId, incoming: &str) {
        let filter = match &self.controls.get(&id).map(|entry| &entry.kind) {
            Some(ControlKind::TextInput { filter, .. }) => *filter,
            _ => return,
        };
        // A pasted colour replaces the whole swatch, regardless of caret position.
        if filter == TextFilter::HexColor && incoming.len() > 1 {
            let raw = incoming.trim();
            let hex = raw.strip_prefix('#').unwrap_or(raw);
            if !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
                return;
            }
            let value = match hex.len() {
                3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
                6 => hex.to_owned(),
                _ => return,
            };
            self.set_text_value(id, value.to_ascii_uppercase(), 6);
            return;
        }
        let incoming: Vec<char> = incoming.chars().filter(|ch| filter.accepts(*ch)).collect();
        if incoming.is_empty() {
            return;
        }
        let Some(current) = self.text_value(id) else {
            return;
        };
        if self
            .text_cursors
            .get(&id)
            .is_some_and(|cursor| cursor.selected_all)
        {
            let len = incoming.len();
            self.set_text_value(id, incoming.into_iter().collect(), len);
            return;
        }
        if filter == TextFilter::HexColor && current.len() >= 6 {
            return;
        }
        let mut chars: Vec<char> = current.chars().collect();
        let len = chars.len();
        let mut caret = self
            .text_cursors
            .get(&id)
            .map_or(len, |cursor| cursor.caret.min(len));
        for ch in incoming {
            chars.insert(caret, ch);
            caret += 1;
        }
        let value: String = chars.into_iter().collect();
        self.set_text_value(id, value, caret);
    }

    /// Insert a character from WM_CHAR or an IME into the focused runtime
    /// input. Returns false when focus is not an editable runtime field.
    pub fn insert_char(&mut self, ch: char) -> bool {
        let Some(id) = self.focus else {
            return false;
        };
        let filter = match self
            .controls
            .get(&id)
            .map(|entry| (&entry.kind, entry.disabled))
        {
            Some((ControlKind::TextInput { filter, .. }, false)) => *filter,
            #[cfg(feature = "text-area")]
            Some((ControlKind::TextArea { .. }, false)) => {
                let Some(mut value) = self.area_value(id) else {
                    return true;
                };
                if let Some(edit) = self.text_edits.get_mut(&id) {
                    let before = value.clone();
                    edit.insert(&mut value, ch);
                    if value != before {
                        self.emit_text_change(id, value);
                    }
                }
                return true;
            }
            _ => return false,
        };
        if filter.accepts(ch) {
            self.insert_text(id, &ch.to_string());
        }
        true
    }

    /// Editable fields render transient IME text without changing the model.
    pub fn inline_ime(&self) -> bool {
        self.has_text_focus()
    }

    pub fn ime_preedit(&mut self, text: &str, cursor: usize) -> bool {
        self.preedit = self
            .focus
            .filter(|_| self.inline_ime())
            .and_then(|id| (!text.is_empty()).then(|| (id, text.to_owned(), cursor)));
        true
    }

    pub fn ime_commit(&mut self, text: &str) -> bool {
        self.preedit = None;
        if self.inline_ime() {
            if let Some(id) = self.focus {
                #[cfg(feature = "text-area")]
                if let Some(mut value) = self.area_value(id) {
                    if let Some(edit) = self.text_edits.get_mut(&id) {
                        let before = value.clone();
                        edit.insert_text(&mut value, text);
                        if value != before {
                            self.emit_text_change(id, value);
                        }
                    }
                    return true;
                }
                self.insert_text(id, text);
            }
        }
        true
    }

    fn edit_text_key(&mut self, id: NodeId, vk: u16, _shift: bool, ctrl: bool) -> bool {
        #[cfg(feature = "text-area")]
        if matches!(
            self.controls.get(&id),
            Some(ControlEntry {
                kind: ControlKind::TextArea { .. },
                disabled: false,
                ..
            })
        ) {
            let Some(mut value) = self.area_value(id) else {
                return true;
            };
            let Some(edit) = self.text_edits.get_mut(&id) else {
                return true;
            };
            let before = value.clone();
            let handled = edit.key(&mut value, vk, _shift, ctrl);
            if handled && value != before {
                self.emit_text_change(id, value);
            }
            return handled;
        }
        let editable = matches!(
            self.controls.get(&id),
            Some(ControlEntry {
                kind: ControlKind::TextInput { .. },
                disabled: false,
                ..
            })
        );
        if !editable {
            return false;
        }
        if ctrl {
            match vk {
                0x41 => {
                    let caret = self.text_value(id).map_or(0, |value| value.chars().count());
                    self.text_cursors.insert(
                        id,
                        TextCursor {
                            caret,
                            selected_all: caret > 0,
                        },
                    );
                    return true;
                }
                0x43 => {
                    if self
                        .text_cursors
                        .get(&id)
                        .is_some_and(|cursor| cursor.selected_all)
                    {
                        if let Some(value) = self.text_value(id) {
                            let _copied = crate::clipboard::copy(&value);
                        }
                    }
                    return true;
                }
                0x56 => {
                    if let Some(text) = crate::clipboard::text() {
                        self.insert_text(id, &text);
                    }
                    return true;
                }
                _ => {}
            }
        }
        const BACK: u16 = 0x08;
        const DELETE: u16 = 0x2E;
        const LEFT: u16 = 0x25;
        const RIGHT: u16 = 0x27;
        const HOME: u16 = 0x24;
        const END: u16 = 0x23;
        if matches!(vk, BACK | DELETE) {
            if self
                .text_cursors
                .get(&id)
                .is_some_and(|cursor| cursor.selected_all)
            {
                self.set_text_value(id, String::new(), 0);
                return true;
            }
            let Some(value) = self.text_value(id) else {
                return false;
            };
            let mut chars: Vec<char> = value.chars().collect();
            let caret = self
                .text_cursors
                .get(&id)
                .map_or(chars.len(), |cursor| cursor.caret.min(chars.len()));
            let remove = match vk {
                BACK if caret > 0 => Some(caret - 1),
                DELETE if caret < chars.len() => Some(caret),
                _ => None,
            };
            if let Some(index) = remove {
                chars.remove(index);
                let next: String = chars.into_iter().collect();
                self.set_text_value(id, next, index);
            }
            return true;
        }
        if matches!(vk, LEFT | RIGHT | HOME | END) {
            let len = self.text_value(id).map_or(0, |value| value.chars().count());
            let cursor = self.text_cursors.entry(id).or_insert(TextCursor {
                caret: len,
                selected_all: false,
            });
            if cursor.selected_all && vk == LEFT {
                cursor.caret = 0;
            }
            cursor.selected_all = false;
            cursor.caret = cursor.caret.min(len);
            cursor.caret = match vk {
                LEFT => cursor.caret.saturating_sub(1),
                RIGHT => cursor.caret.saturating_add(1).min(len),
                HOME => 0,
                _ => len,
            };
            return true;
        }
        false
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
                ControlKind::Button { .. } | ControlKind::Toggle { .. }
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

    /// Perform an assistive-technology action against the last prepared tree.
    /// Click/Focus/SetValue reuse the same state transitions and callbacks as
    /// pointer or keyboard input; no paint or OS call is made here.
    pub fn accessibility_action(&mut self, node: u64, action: super::AccessibilityAction) -> bool {
        use super::AccessibilityAction as Action;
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
                    if let Some(edit) = self.text_edits.get_mut(&id) {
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

impl<M> Default for Ui<M> {
    fn default() -> Self {
        Self::new()
    }
}

fn preedit_preview(
    value: &str,
    caret: usize,
    selected_all: bool,
    text: &str,
    cursor: usize,
) -> (String, usize) {
    let mut chars: Vec<char> = if selected_all {
        Vec::new()
    } else {
        value.chars().collect()
    };
    let start = if selected_all {
        0
    } else {
        caret.min(chars.len())
    };
    chars.splice(start..start, text.chars());
    (
        chars.into_iter().collect(),
        start + cursor.min(text.chars().count()),
    )
}

#[cfg(test)]
mod tests {
    use super::super::layout::{Align, FontRole, LayoutElement, Style, TextMeasure, TextRequest};
    use super::*;
    use std::time::Duration;

    #[test]
    fn ime_preview_is_transient_and_commit_replaces_selection_once() {
        let view = View::text_input("VK M5", "name", Msg::Text)
            .key("name")
            .width(220.0);
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "name");
        ui.pointer_down(rect.x + 15.0, rect.y + 10.0);
        ui.pointer_up(rect.x + 15.0, rect.y + 10.0);
        ui.key_with_modifiers(0x41, false, true);
        assert!(ui.inline_ime());
        ui.ime_preedit("nan'k", 3);
        assert_eq!(
            ui.focus.and_then(|id| ui.text_value(id)).as_deref(),
            Some("VK M5")
        );
        assert!(ui.take_events().is_empty());
        ui.ime_preedit("", 0);
        assert!(
            ui.take_events().is_empty(),
            "cancelling cannot edit the name"
        );
        ui.ime_preedit("ni", 2);
        ui.ime_commit("你");
        assert_eq!(ui.take_events().len(), 1);
        assert_eq!(
            ui.focus.and_then(|id| ui.text_value(id)).as_deref(),
            Some("你")
        );
        assert!(ui.preedit.is_none());
        assert_eq!(
            preedit_preview("A🦀B", 2, false, "你好", 1),
            ("A🦀你好B".into(), 3)
        );
        ui.set_focus(None);
        assert!(!ui.inline_ime());
    }

    #[cfg(feature = "text-area")]
    #[test]
    fn multiline_ime_commits_once_and_filtered_fields_keep_their_rules() {
        let view = View::text_area("{\n  \"名称\": \"鼠标\"\n}", "protocol", Msg::Text)
            .key("protocol")
            .width(240.0)
            .height(140.0);
        let mut ui = ui_with(&view);
        ui.key(0x09, false);
        assert!(ui.inline_ime());
        ui.key_with_modifiers(0x41, false, true);
        ui.ime_preedit("zhong'wen", 5);
        assert!(ui.take_events().is_empty());
        ui.ime_preedit("", 0);
        assert!(ui.take_events().is_empty());
        ui.ime_preedit("zhong'wen", 9);
        ui.ime_commit("中文\n第二行");
        let events = ui.take_events();
        assert!(
            matches!(events.as_slice(), [UiEvent { message: Msg::Text(text), .. }] if text == "中文\n第二行")
        );
        assert!(ui.preedit.is_none());
        for filter in [TextFilter::Digits, TextFilter::HexColor] {
            let view = View::text_input("12", "filtered", Msg::Text)
                .key("filtered")
                .text_filter(filter)
                .width(96.0);
            let mut ui = ui_with(&view);
            ui.key(0x09, false);
            assert!(ui.inline_ime());
            ui.ime_preedit("zhong", 5);
            ui.ime_commit("中");
            assert!(ui.take_events().is_empty());
            assert_eq!(
                ui.focus.and_then(|id| ui.text_value(id)).as_deref(),
                Some("12")
            );
        }
    }

    struct Meter;
    impl TextMeasure for Meter {
        fn measure(&self, request: &TextRequest<'_>) -> Size2 {
            let width = request.text.chars().count() as f32 * 12.0;
            if let Some(max_width) = request.max_width {
                let lines = ((width / max_width.max(1.0)).ceil()).max(1.0);
                Size2::new(width.min(max_width), lines * 20.0)
            } else {
                Size2::new(width, 20.0)
            }
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Save,
        Move(String, String),
        Toggle,
        Size(f32),
        Text(String),
    }

    const VIEWPORT: Size2 = Size2::new(400.0, 220.0);

    fn sample() -> View<Msg> {
        View::column()
            .padding(10.0)
            .gap(10.0)
            .child(
                View::row()
                    .gap(10.0)
                    .child(
                        View::button("保存", Msg::Save)
                            .key("save")
                            .width(80.0)
                            .height(34.0),
                    )
                    .child(View::toggle(false, Msg::Toggle).key("toggle"))
                    .child(
                        View::slider(0.5, Msg::Size)
                            .key("size")
                            .width(100.0)
                            .height(26.0),
                    ),
            )
            .child(View::caption("状态").key("status"))
    }

    fn cards([a, b, c]: [&str; 3]) -> View<Msg> {
        let card = |key: &str| {
            View::custom(100.0, 40.0, |_, _, _| {})
                .key(format!("card-{key}"))
                .on_click(Msg::Save)
        };
        View::column()
            .gap(10.0)
            .child(
                View::row()
                    .height(40.0)
                    .gap(10.0)
                    .child(card(a))
                    .child(card(b)),
            )
            .child(View::row().height(40.0).child(card(c)))
    }

    #[test]
    fn reorder_tracks_grab_point_slides_across_rows_and_lands_by_key() -> Result<(), &'static str> {
        let mut ui = Ui::new();
        let view = cards(["a", "b", "c"]);
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        ui.pointer_down(12.0, 10.0);
        ui.begin_reorder("card-", 8.0, Msg::Move);
        ui.pointer_move(32.0, 70.0);
        ui.tick(Instant::now() + Duration::from_millis(80), 0.08);
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        let drag = ui.reorder.as_ref().ok_or("missing drag")?;
        assert_eq!(
            drag.position("card-a"),
            Some((Rect::new(20.0, 60.0, 100.0, 40.0), true))
        );
        let (b, _) = drag.position("card-b").ok_or("missing b")?;
        let (c, _) = drag.position("card-c").ok_or("missing c")?;
        assert!(b.x > 0.0 && b.x < 110.0);
        assert!(c.x > 0.0 && c.x < 110.0 && c.y > 0.0 && c.y < 50.0);
        assert!(ui.take_events().is_empty());
        ui.pointer_up(32.0, 70.0);
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].message, Msg::Move("a".into(), "c".into()));
        let committed = cards(["b", "c", "a"]);
        ui.prepare_scrolled(&committed, VIEWPORT, &Meter);
        ui.tick(Instant::now() + Duration::from_millis(80), 0.08);
        let (a, _) = ui
            .reorder
            .as_ref()
            .and_then(|d| d.position("card-a"))
            .ok_or("missing landing")?;
        assert!(a.x > 0.0 && a.x < 20.0 && a.y > 50.0 && a.y < 60.0);
        ui.tick(Instant::now() + Duration::from_secs(1), 0.05);
        ui.prepare_scrolled(&committed, VIEWPORT, &Meter);
        assert!(ui.reorder.is_none());
        assert!(!ui.wants_frames());
        Ok(())
    }

    #[test]
    fn cancelling_from_the_handle_keeps_the_card_visible_and_restores_order(
    ) -> Result<(), &'static str> {
        let mut ui = Ui::new();
        let view = cards(["a", "b", "c"]);
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        ui.pointer_down(95.0, 60.0);
        ui.begin_reorder("card-", 8.0, Msg::Move);
        ui.pointer_move(30.0, 20.0);
        let drag = ui.reorder.as_ref().ok_or("missing drag")?;
        assert_eq!(
            drag.position("card-c"),
            Some((Rect::new(0.0, 10.0, 100.0, 40.0), true))
        );
        ui.cancel_pointer();
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        ui.tick(Instant::now() + Duration::from_secs(1), 0.05);
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        assert!(ui.reorder.is_none());
        assert!(ui.take_events().is_empty());
        Ok(())
    }

    #[test]
    fn returning_drag_does_not_click_but_small_pointer_jitter_does() {
        let mut ui = Ui::new();
        let view = cards(["a", "b", "c"]);
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        ui.pointer_down(12.0, 10.0);
        ui.begin_reorder("card-", 8.0, Msg::Move);
        ui.pointer_move(130.0, 10.0);
        ui.pointer_move(12.0, 10.0);
        ui.pointer_up(12.0, 10.0);
        assert!(ui.take_events().is_empty());
        ui.pointer_down(12.0, 10.0);
        ui.begin_reorder("card-", 8.0, Msg::Move);
        ui.pointer_up(13.0, 11.0);
        assert_eq!(ui.take_events()[0].message, Msg::Save);
    }

    #[test]
    fn cancelled_press_cannot_activate_on_return() {
        let mut ui = ui_with(&sample());
        let rect = hit(&ui, "save");
        let other = hit(&ui, "toggle");
        ui.pointer_down(rect.x + 2.0, rect.y + 2.0);
        assert_eq!(ui.drag_keys(rect.x + 2.0, rect.y + 2.0), None);
        assert_eq!(
            ui.drag_keys(other.x + 2.0, other.y + 2.0),
            Some(("save", "toggle"))
        );
        ui.cancel_pointer();
        assert_eq!(ui.drag_keys(other.x + 2.0, other.y + 2.0), None);
        ui.pointer_up(rect.x + 2.0, rect.y + 2.0);
        assert!(ui.take_events().is_empty());
    }

    #[test]
    fn replaced_controls_do_not_accumulate_tracks() {
        let mut ui = Ui::new();
        for i in 0..512 {
            let view = View::toggle(true, Msg::Toggle).key(format!("item-{i}"));
            ui.prepare_scrolled(&view, VIEWPORT, &Meter);
            assert_eq!(ui.anim.track_count(), 4);
        }
        ui.prepare_scrolled(&View::column(), VIEWPORT, &Meter);
        assert_eq!(ui.anim.track_count(), 0);
    }

    fn ui_with(view: &View<Msg>) -> Ui<Msg> {
        let mut ui = Ui::new();
        ui.prepare_for_test(view, VIEWPORT, &Meter);
        ui
    }

    fn hit(ui: &Ui<Msg>, key: &str) -> Rect {
        let needle = Some(key.to_owned());
        let control = ui.controls.iter().find(|(_, entry)| entry.key == needle);
        assert!(control.is_some(), "missing control {key}");
        let Some((id, _)) = control else {
            return Rect::new(0.0, 0.0, 0.0, 0.0);
        };
        let hit = ui.hit_of(*id);
        assert!(hit.is_some(), "missing hit {key}");
        hit.map(|value| value.rect)
            .unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0))
    }

    #[test]
    fn click_emits_the_button_action_with_stable_key() {
        let view = sample();
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "save");
        let (x, y) = (rect.x + 10.0, rect.y + 10.0);
        ui.pointer_move(x, y);
        assert_eq!(ui.focused(), None);
        ui.pointer_down(x, y);
        assert!(ui.focused().is_some());
        ui.pointer_up(x, y);
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].key.as_deref(), Some("save"));
        assert_eq!(events[0].message, Msg::Save);
        assert!(ui.take_events().is_empty());
    }

    #[test]
    fn release_outside_or_disabled_button_does_not_emit() {
        let view = sample();
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "save");
        ui.pointer_down(rect.x + 10.0, rect.y + 10.0);
        ui.pointer_up(rect.right() + 50.0, rect.y + 10.0);
        assert!(ui.take_events().is_empty());
        let disabled =
            View::<Msg>::column().child(View::button("保存", Msg::Save).key("save").disabled(true));
        let mut ui = ui_with(&disabled);
        let layout = ui.last_layout.as_ref();
        assert!(layout.is_some());
        ui.pointer_down(20.0, 20.0);
        ui.pointer_up(20.0, 20.0);
        assert!(!ui.key(0x09, false));
        assert!(ui.take_events().is_empty());
    }

    #[test]
    fn toggle_emits_its_action_on_release() {
        let view = sample();
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "toggle");
        let (x, y) = (rect.x + 5.0, rect.y + 5.0);
        ui.pointer_down(x, y);
        ui.pointer_up(x, y);
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].message, Msg::Toggle);
        assert_eq!(events[0].key.as_deref(), Some("toggle"));
    }

    #[test]
    fn slider_emits_on_down_drag_and_not_on_up() {
        let view = sample();
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "size");
        let start_x = rect.x + 8.0 + (rect.w - 16.0) * 0.5;
        let end_x = rect.x + 8.0 + (rect.w - 16.0) * 0.75;
        let y = rect.y + rect.h * 0.5;
        ui.pointer_down(start_x, y);
        ui.pointer_move(end_x, y);
        ui.pointer_up(end_x, y);
        let events = ui.take_events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].key.as_deref(), Some("size"));
        let values: Vec<f32> = events
            .iter()
            .filter_map(|event| match &event.message {
                Msg::Size(value) => Some(*value),
                _ => None,
            })
            .collect();
        assert_eq!(values.len(), 2);
        assert!((values[0] - 0.5).abs() < 0.02, "first {}", values[0]);
        assert!((values[1] - 0.75).abs() < 0.02, "second {}", values[1]);
    }

    #[test]
    fn keyboard_tab_activates_and_adjusts_without_a_pointer() {
        let view = sample();
        let mut ui = ui_with(&view);
        assert!(ui.key(0x09, false));
        assert!(ui.key(0x0D, false));
        assert!(ui.key(0x09, false));
        assert!(ui.key(0x20, false));
        assert!(ui.key(0x09, false));
        assert!(ui.key(0x27, false));
        assert!(ui.key(0x27, true));
        let events = ui.take_events();
        assert_eq!(events.len(), 4);
        assert_eq!(events[0].message, Msg::Save);
        assert_eq!(events[1].message, Msg::Toggle);
        let values: Vec<f32> = events
            .iter()
            .filter_map(|event| match &event.message {
                Msg::Size(value) => Some(*value),
                _ => None,
            })
            .collect();
        assert_eq!(values.len(), 2);
        assert!((values[0] - 0.55).abs() < 0.0001, "first {}", values[0]);
        assert!((values[1] - 0.65).abs() < 0.0001, "second {}", values[1]);
        assert!(ui.key(0x1B, false));
        assert_eq!(ui.focused(), None);
    }

    #[test]
    fn keyboard_focus_reveals_controls_below_the_fold_and_back() {
        let mut view = View::<Msg>::column().padding(10.0).gap(8.0);
        for index in 0..8 {
            view = view.child(
                View::button(format!("Action {index}"), Msg::Save)
                    .key(format!("action-{index}"))
                    .height(40.0),
            );
        }
        let viewport = Size2::new(240.0, 120.0);
        let mut ui = Ui::new();
        let maximum = ui.prepare_scrolled(&view, viewport, &Meter);
        assert!(maximum > 0.0, "fixture must overflow the viewport");
        assert!(
            ui.accessibility_node("action-7")
                .is_some_and(|node| { node.role == AccessibilityRole::Button && !node.visible }),
            "offscreen controls remain in the semantic tree but are marked hidden"
        );
        for _ in 0..8 {
            assert!(ui.key(0x09, false));
            ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        }
        assert_eq!(ui.focused_key(), Some("action-7"));
        assert!(
            ui.scroll_offset() > 0.0,
            "reaching the last row scrolls the page"
        );
        assert!(ui
            .accessibility_node("action-7")
            .is_some_and(|node| node.focused && node.visible));
        let last = hit(&ui, "action-7");
        assert!(last.y >= 0.0 && last.bottom() <= viewport.height);
        assert!(ui.key(0x0D, false));
        assert_eq!(ui.take_events()[0].message, Msg::Save);
        assert!(ui.key(0x09, false), "Tab wraps back to the first row");
        ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        assert_eq!(ui.focused_key(), Some("action-0"));
        assert!(
            ui.scroll_offset() < maximum,
            "wrapping back scrolls upward, keeping the row inside the eight-pixel margin"
        );
        let first = hit(&ui, "action-0");
        assert!(first.y >= 8.0 && first.bottom() <= viewport.height);
        assert!(ui.key(0x09, true), "Shift+Tab wraps to the last row again");
        ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        assert_eq!(ui.focused_key(), Some("action-7"));
        assert!(ui.scroll_offset() > 0.0);
        assert!(ui.key(0x09, true), "backward focus stays within viewport");
        ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        assert_eq!(ui.focused_key(), Some("action-6"));
        let previous = hit(&ui, "action-6");
        assert!(previous.bottom() <= viewport.height);
    }

    #[cfg(feature = "text-area")]
    #[test]
    fn accessibility_snapshot_reports_roles_names_states_and_values() {
        let view = View::<Msg>::column()
            .padding(10.0)
            .gap(8.0)
            .child(
                View::button("保存", Msg::Save)
                    .key("save")
                    .accessible_name("保存设置")
                    .accessible_description("写入配置"),
            )
            .child(
                View::toggle(true, Msg::Toggle)
                    .key("notify")
                    .accessible_name("低电量通知"),
            )
            .child(
                View::slider(0.25, Msg::Size)
                    .key("size")
                    .accessible_name("图标大小")
                    .width(100.0),
            )
            .child(
                View::text_input("12a", "输入秒数", Msg::Text)
                    .key("seconds")
                    .accessible_name("刷新间隔")
                    .text_filter(TextFilter::Digits),
            )
            .child(
                View::text_area("one\ntwo", "协议", Msg::Text)
                    .key("protocol")
                    .accessible_name("协议内容")
                    .width(200.0)
                    .height(50.0),
            )
            .child(
                View::button("删除", Msg::Save)
                    .key("unavailable")
                    .disabled(true),
            )
            .child(View::text("说明文字"));
        let mut ui = ui_with(&view);
        let nodes = ui.accessibility();
        assert_eq!(
            nodes.len(),
            8,
            "root and seven leaf controls are all described"
        );
        let save = ui.accessibility_node("save");
        assert!(save.is_some_and(|node| {
            node.role == AccessibilityRole::Button
                && node.name == "保存设置"
                && node.description.as_deref() == Some("写入配置")
                && node.enabled
                && node.visible
                && !node.focused
        }));
        assert!(ui.accessibility_node("notify").is_some_and(|node| {
            node.role == AccessibilityRole::Switch
                && node.name == "低电量通知"
                && node.checked == Some(true)
        }));
        assert!(ui.accessibility_node("size").is_some_and(|node| {
            node.role == AccessibilityRole::Slider
                && node.name == "图标大小"
                && node.numeric_value == Some(0.25)
                && node.value.as_deref() == Some("25%")
        }));
        assert!(ui.accessibility_node("seconds").is_some_and(|node| {
            node.role == AccessibilityRole::TextInput
                && node.name == "刷新间隔"
                && node.value.as_deref() == Some("12")
        }));
        assert!(ui.accessibility_node("protocol").is_some_and(|node| {
            node.role == AccessibilityRole::TextArea && node.value.as_deref() == Some("one\ntwo")
        }));
        assert!(ui.accessibility_node("unavailable").is_some_and(|node| {
            node.role == AccessibilityRole::Button && node.name == "删除" && !node.enabled
        }));
        assert!(ui.accessibility().iter().any(|node| {
            node.parent.is_some() && node.role == AccessibilityRole::Text && node.name == "说明文字"
        }));
        assert!(ui.accessibility()[0].parent.is_none());
        assert!(ui.key(0x09, false));
        ui.prepare_scrolled(&view, VIEWPORT, &Meter);
        assert!(ui
            .accessibility_node("save")
            .is_some_and(|node| node.focused));
    }

    #[test]
    fn hover_animation_requests_frames_then_settles() {
        let view = sample();
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "save");
        ui.pointer_move(rect.x + 5.0, rect.y + 5.0);
        assert!(ui.hovered().is_some());
        assert!(ui.wants_frames());
        let now = Instant::now();
        ui.tick(now + Duration::from_secs(1), 1.0);
        assert!(!ui.wants_frames());
        ui.pointer_leave();
        assert_eq!(ui.hovered(), None);
        assert!(ui.wants_frames());
    }

    #[test]
    fn layout_keeps_its_style_on_a_view_and_children_are_offset_by_padding() {
        let view = sample();
        let ui = ui_with(&view);
        assert!(ui.last_layout().is_some(), "missing layout");
        if let Some(layout) = ui.last_layout() {
            assert!((layout.rect.w - 400.0).abs() < 0.01);
            assert!((layout.children[0].rect.x - 10.0).abs() < 0.01);
            let status = &layout.children[1];
            assert!((status.rect.x - 10.0).abs() < 0.01);
            assert!(status.rect.y > 10.0);
        }
    }

    #[test]
    fn styled_views_carry_align_and_grow() {
        let view = View::<Msg>::row()
            .align_items(Align::Center)
            .gap(5.0)
            .child(View::text("a"))
            .child(View::column().grow(1.0));
        let style = LayoutElement::style(&view);
        assert_eq!(style.align_items, Align::Center);
        assert!((LayoutElement::style(&view.children[1]).flex_grow - 1.0).abs() < 0.001);
        let _ = (Style::default(), FontRole::Body);
    }

    #[test]
    fn custom_decorated_container_lays_out_hit_tests_and_describes_children() {
        let view = View::<Msg>::custom(320.0, 140.0, |_, _, _| {})
            .key("decorated")
            .accessible_name("步骤面板")
            .padding(16.0)
            .child(
                View::button("内部按钮", Msg::Save)
                    .key("inside")
                    .accessible_selected(true),
            )
            .child(View::text("说明"));
        let mut ui = Ui::new();
        ui.prepare_scrolled(&view, Size2::new(400.0, 300.0), &Meter);
        let layout = ui.last_layout();
        assert!(layout.is_some_and(|layout| layout.children.len() == 2));
        let shell = ui.accessibility_node("decorated");
        assert!(shell
            .is_some_and(|node| node.role == AccessibilityRole::Custom && node.name == "步骤面板"));
        let Some(shell_bounds) = shell.map(|node| node.bounds) else {
            return;
        };
        assert!(
            ui.accessibility_node("inside").is_some(),
            "child button must be described inside a decorated custom container"
        );
        let Some(inside) = ui.accessibility_node("inside") else {
            return;
        };
        assert_eq!(inside.role, AccessibilityRole::Button);
        assert_eq!(inside.name, "内部按钮");
        assert_eq!(inside.selected, Some(true));
        assert!(inside.parent == shell.map(|node| node.id));
        assert!(
            inside.bounds.x >= shell_bounds.x && inside.bounds.bottom() <= shell_bounds.bottom()
        );
        let bounds = inside.bounds;
        ui.pointer_down(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
        ui.pointer_up(bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
        assert!(
            matches!(ui.take_events().as_slice(), [UiEvent { key: Some(key), message: Msg::Save, .. }] if key == "inside")
        );
    }

    #[test]
    fn custom_leaf_takes_a_runtime_box_and_emits_on_click() {
        let view = View::<Msg>::column().child(
            View::custom(120.0, 40.0, |_, _, _| {})
                .key("device-card")
                .on_click(Msg::Save),
        );
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "device-card");
        assert_eq!((rect.w, rect.h), (120.0, 40.0));
        ui.pointer_down(rect.x + 20.0, rect.y + 20.0);
        ui.pointer_up(rect.x + 20.0, rect.y + 20.0);
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].message, Msg::Save);
        assert_eq!(events[0].key.as_deref(), Some("device-card"));
    }

    #[test]
    fn paste_hex_replaces_existing_colour_and_ctrl_a_allows_retyping() {
        let view = View::text_input("2F9E5B", "", Msg::Text)
            .key("color")
            .text_filter(TextFilter::HexColor);
        let mut ui = ui_with(&view);
        let id = ui.accessibility_node("color").map(|n| n.id);
        assert!(id.is_some());
        let Some(id) = id else { return };
        ui.set_focus(Some(id));
        ui.insert_text(id, " #abc ");
        assert_eq!(ui.text_value(id).as_deref(), Some("AABBCC"));
        ui.insert_text(id, "#fa105e");
        ui.insert_text(id, "#BAD9999");
        ui.insert_text(id, "#66xx22");
        ui.insert_char('0');
        assert_eq!(ui.text_value(id).as_deref(), Some("FA105E"));
        assert!(ui.key_with_modifiers(0x41, false, true));
        ui.insert_char('3');
        assert_eq!(ui.text_value(id).as_deref(), Some("3"));
        assert!(ui.key_with_modifiers(0x41, false, true));
        ui.key(0x08, false);
        assert_eq!(ui.text_value(id).as_deref(), Some(""));
    }

    #[test]
    fn text_input_filters_edits_and_keeps_caret_across_rebuilds() {
        let view = View::<Msg>::column().padding(10.0).child(
            View::text_input("12", "number", Msg::Text)
                .key("number")
                .text_filter(TextFilter::Digits)
                .width(120.0),
        );
        let mut ui = ui_with(&view);
        let rect = hit(&ui, "number");
        ui.pointer_down(rect.x + 5.0, rect.y + 10.0);
        ui.pointer_up(rect.x + 5.0, rect.y + 10.0);
        assert!(ui.has_text_focus());
        assert!(ui.take_events().is_empty(), "focus alone does not edit");
        assert!(ui.key(0x23, false));
        assert!(ui.insert_char('3'));
        assert!(
            ui.insert_char('x'),
            "rejected input is consumed by the focused field"
        );
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0].message, Msg::Text(value) if value == "123"));
        let mut rebuilt = view;
        if let NodeKind::TextInput { value, .. } = &mut rebuilt.children[0].kind {
            *value = "123".to_owned();
        }
        ui.prepare_for_test(&rebuilt, VIEWPORT, &Meter);
        assert!(ui.key(0x08, false));
        let events = ui.take_events();
        assert!(matches!(&events[0].message, Msg::Text(value) if value == "12"));
        assert!(ui.key(0x24, false));
        assert!(ui.insert_char('0'));
        assert!(ui.key(0x2E, false));
        let events = ui.take_events();
        assert!(matches!(&events[0].message, Msg::Text(value) if value == "012"));
        assert!(matches!(&events[1].message, Msg::Text(value) if value == "02"));
        assert!(ui.key(0x1B, false));
        assert!(!ui.insert_char('9'));
    }

    #[test]
    fn scroll_page_uses_natural_height_and_clips_offscreen_hits() {
        let view = View::<Msg>::column()
            .gap(10.0)
            .children((0..10).map(|index| {
                View::button(format!("row {index}"), Msg::Save).key(format!("row-{index}"))
            }));
        let mut ui = Ui::new();
        let viewport = Size2::new(300.0, 140.0);
        let maximum = ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        assert!(maximum > 0.0, "the tall page overflows its viewport");
        let top = hit(&ui, "row-0");
        assert!(ui.wheel(-1, 20.0));
        assert!((ui.scroll_offset() - 20.0).abs() < 0.01);
        ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        let moved = hit(&ui, "row-0");
        assert_eq!(moved.y, 0.0, "the hit rect is clipped to the viewport");
        assert!((moved.bottom() - (top.bottom() - 20.0)).abs() < 0.01);
        assert!(ui.wheel(1, 1000.0));
        assert_eq!(ui.scroll_offset(), 0.0);
        ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        assert!(ui.wheel(-1, 1000.0));
        assert!((ui.scroll_offset() - maximum).abs() < 0.01);
        ui.prepare_scrolled_for_test(&view, viewport, &Meter);
        let first = ui
            .controls
            .iter()
            .find(|(_, entry)| entry.key.as_deref() == Some("row-0"));
        let last = ui
            .controls
            .iter()
            .find(|(_, entry)| entry.key.as_deref() == Some("row-9"));
        assert!(first.is_some() && last.is_some());
        if let (Some((first_id, _)), Some((last_id, _))) = (first, last) {
            assert!(
                ui.hit_of(*first_id).is_none(),
                "offscreen row must not steal pointers"
            );
            assert!(
                ui.hit_of(*last_id).is_some(),
                "bottom row becomes clickable after scroll"
            );
        }
        let short = View::<Msg>::column().child(View::text("short"));
        ui.prepare_scrolled_for_test(&short, viewport, &Meter);
        assert_eq!(ui.scroll_max(), 0.0);
        assert_eq!(ui.scroll_offset(), 0.0);
        assert!(!ui.wheel(-1, 48.0));
    }

    #[cfg(feature = "text-area")]
    #[test]
    fn multiline_text_area_edits_selection_and_reports_whole_values() {
        let mut view = View::<Msg>::column().padding(10.0).child(
            View::text_area("one", "protocol JSON", Msg::Text)
                .key("protocol")
                .width(240.0)
                .height(140.0),
        );
        let mut ui = ui_with(&view);
        assert!(ui.key(0x09, false));
        assert!(ui.has_text_focus());
        let rect = hit(&ui, "protocol");
        ui.pointer_move(rect.x + 20.0, rect.y + 20.0);
        assert!(ui.hovered_text(), "multiline fields request a text cursor");
        assert!(ui.insert_char('\n'));
        assert!(ui.insert_char('{'));
        let events = ui.take_events();
        assert_eq!(events.len(), 2);
        assert!(matches!(
            &events[1].message,
            Msg::Text(value) if value == "one\n{"
        ));
        assert!(ui.key(0x08, false));
        let events = ui.take_events();
        assert!(matches!(&events[0].message, Msg::Text(value) if value == "one\n"));
        if let NodeKind::TextArea { value, .. } = &mut view.children[0].kind {
            *value = "one\n".to_owned();
        }
        ui.prepare_for_test(&view, VIEWPORT, &Meter);
        assert!(ui.key_with_modifiers(0x41, false, true));
        assert!(
            ui.key_with_modifiers(0x43, false, true),
            "copying a selection is consumed"
        );
        assert!(ui.insert_char('x'));
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        assert!(matches!(&events[0].message, Msg::Text(value) if value == "x"));
        assert!(ui.key(0x1B, false));
        assert!(!ui.insert_char('9'));
    }

    #[cfg(feature = "text-area")]
    #[test]
    fn accessibility_actions_share_controls_events_and_reject_invalid_requests() {
        use crate::ui::{AccessibilityAction as Action, AccessibilityRole as Role};
        fn node(ui: &Ui<Msg>, key: &str) -> u64 {
            ui.accessibility_node(key).map_or(0, |node| node.id.raw())
        }
        fn fixture(seconds: &str, protocol: &str) -> View<Msg> {
            View::<Msg>::column()
                .padding(10.0)
                .gap(8.0)
                .child(View::button("保存", Msg::Save).key("save"))
                .child(
                    View::button("禁用", Msg::Save)
                        .key("disabled")
                        .disabled(true),
                )
                .child(View::toggle(false, Msg::Toggle).key("notify"))
                .child(View::slider(0.25, Msg::Size).key("size").width(160.0))
                .child(
                    View::text_input(seconds, "秒数", Msg::Text)
                        .key("seconds")
                        .text_filter(crate::ui::TextFilter::Digits),
                )
                .child(View::text_area(protocol, "协议", Msg::Text).key("protocol"))
        }
        let mut seconds = "12".to_owned();
        let mut protocol = "one\ntwo".to_owned();
        let mut view = fixture(&seconds, &protocol);
        let mut ui = ui_with(&view);
        assert_eq!(
            ui.accessibility_node("disabled")
                .map(|node| (node.role, node.enabled)),
            Some((Role::Button, false))
        );
        assert!(!ui.accessibility_action(node(&ui, "disabled"), Action::Click));
        assert!(!ui.accessibility_action(node(&ui, "disabled"), Action::Focus));
        assert!(ui.take_events().is_empty());

        assert!(ui.accessibility_action(node(&ui, "save"), Action::Focus));
        assert_eq!(ui.focused_key(), Some("save"));
        assert!(ui.accessibility_action(node(&ui, "save"), Action::Click));
        assert_eq!(
            ui.take_events()
                .into_iter()
                .map(|event| event.message)
                .collect::<Vec<_>>(),
            vec![Msg::Save]
        );
        assert!(!ui.accessibility_action(node(&ui, "save"), Action::SetValue("x".into())));
        assert!(!ui.accessibility_action(node(&ui, "save"), Action::SetNumericValue(0.8)));
        assert!(ui.take_events().is_empty());

        assert!(ui.accessibility_action(node(&ui, "notify"), Action::Click));
        assert_eq!(
            ui.take_events()
                .into_iter()
                .map(|event| event.message)
                .collect::<Vec<_>>(),
            vec![Msg::Toggle]
        );
        assert!(ui.accessibility_action(node(&ui, "size"), Action::SetNumericValue(0.6)));
        let events = ui.take_events();
        assert!(matches!(&events[0].message, Msg::Size(value) if (value - 0.6).abs() < 0.001));
        assert!(ui.accessibility_action(node(&ui, "size"), Action::Increment));
        let events = ui.take_events();
        assert!(matches!(&events[0].message, Msg::Size(value) if (value - 0.65).abs() < 0.001));
        assert!(ui.accessibility_action(node(&ui, "size"), Action::Decrement));
        let events = ui.take_events();
        assert!(matches!(&events[0].message, Msg::Size(value) if (value - 0.6).abs() < 0.001));
        assert!(!ui.accessibility_action(node(&ui, "notify"), Action::Increment));
        assert!(!ui.accessibility_action(node(&ui, "size"), Action::SetNumericValue(f32::NAN)));
        assert!(!ui.accessibility_action(node(&ui, "size"), Action::Click));
        assert!(ui.take_events().is_empty());

        assert!(ui.accessibility_action(node(&ui, "seconds"), Action::SetValue("2048".into())));
        // Like a React-style controlled input, the scene adopts the emitted
        // whole value before rebuilding. Verify that round trip leaves the
        // accessible snapshot and subsequent validation on the new model.
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        seconds = match events.first().map(|event| &event.message) {
            Some(Msg::Text(value)) if value == "2048" => value.clone(),
            _ => String::new(),
        };
        view = fixture(&seconds, &protocol);
        ui.prepare_for_test(&view, VIEWPORT, &Meter);
        assert_eq!(
            ui.accessibility_node("seconds")
                .and_then(|node| node.value.clone()),
            Some("2048".into())
        );
        assert!(!ui.accessibility_action(node(&ui, "seconds"), Action::SetValue("20x".into())));
        assert!(ui.take_events().is_empty());
        assert_eq!(
            ui.accessibility_node("seconds")
                .and_then(|node| node.value.clone()),
            Some("2048".into())
        );
        assert!(ui.accessibility_action(
            node(&ui, "protocol"),
            Action::SetValue("new\nprotocol".into())
        ));
        let events = ui.take_events();
        assert_eq!(events.len(), 1);
        protocol = match events.first().map(|event| &event.message) {
            Some(Msg::Text(value)) if value == "new\nprotocol" => value.clone(),
            _ => String::new(),
        };
        view = fixture(&seconds, &protocol);
        ui.prepare_for_test(&view, VIEWPORT, &Meter);
        assert_eq!(
            ui.accessibility_node("protocol")
                .and_then(|node| node.value.clone()),
            Some("new\nprotocol".into())
        );
        assert!(ui.accessibility_action(node(&ui, "protocol"), Action::Focus));
        assert!(ui.insert_char('!'));
        assert_eq!(
            ui.take_events()
                .into_iter()
                .map(|event| event.message)
                .collect::<Vec<_>>(),
            vec![Msg::Text("new\nprotocol!".into())],
            "SetValue resets the multiline caret to the end of the replacement"
        );
    }
}
