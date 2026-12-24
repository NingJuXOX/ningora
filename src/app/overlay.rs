//! Modal input and status messages share the host clock with the page.
//!
//! `ModalCore` is intentionally non-generic so enabling `dialog` never
//! instantiates a second copy of `Ui<T>`.
use super::Dialog;
use crate::anim::{AnimationManager, TrackId, REVEAL};
use crate::geom::Rect;
#[cfg(feature = "dialog")]
use crate::interact::{sync_visual, visual_of, Role};
#[cfg(feature = "dialog")]
use crate::paint;
use crate::paint::Fonts;
use crate::theme::Palette;
#[cfg(feature = "dialog")]
use crate::ui::{runtime::DirectMeter, AccessibilityAction, FontRole, TextRequest};
use crate::ui::{AccessibilityNode, AccessibilityRole, NodeId, Size2, TextMeasure};
use crate::widgets;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

const REVEAL_TRACK: TrackId = TrackId::new(1, 0);
#[cfg(feature = "dialog")]
const CANCEL_ANIM: u32 = 2;
#[cfg(feature = "dialog")]
const CONFIRM_ANIM: u32 = 3;

#[cfg(feature = "dialog")]
const MODAL_ROOT_ID: NodeId = NodeId::from_raw(0x6e69_6d6f_6461_6c01);
#[cfg(feature = "dialog")]
const MODAL_TITLE_ID: NodeId = NodeId::from_raw(0x6e69_6d6f_6461_6c02);
#[cfg(feature = "dialog")]
const MODAL_DESC_ID: NodeId = NodeId::from_raw(0x6e69_6d6f_6461_6c03);
#[cfg(feature = "dialog")]
const MODAL_CANCEL_ID: NodeId = NodeId::from_raw(0x6e69_6d6f_6461_6c04);
#[cfg(feature = "dialog")]
const MODAL_CONFIRM_ID: NodeId = NodeId::from_raw(0x6e69_6d6f_6461_6c05);

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    #[cfg(feature = "dialog")]
    Confirm,
    Cancel,
}

#[cfg(feature = "dialog")]
pub(super) struct ModalCore {
    title: String,
    description: String,
    confirm_label: String,
    cancel_label: String,
    danger: bool,
    pub closing: bool,
    anim: AnimationManager,
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
    focus: NodeId,
    scroll_y: f32,
    scroll_max: f32,
    card: Rect,
    title_rect: Rect,
    desc_rect: Option<Rect>,
    cancel_rect: Rect,
    confirm_rect: Rect,
    pub accessibility: Vec<AccessibilityNode>,
    pending_choice: Option<Choice>,
}

#[cfg(feature = "dialog")]
impl ModalCore {
    fn new(
        title: String,
        description: String,
        confirm_label: String,
        cancel_label: String,
        danger: bool,
    ) -> Self {
        let mut anim = AnimationManager::new();
        anim.set_goal(REVEAL_TRACK, 1.0, REVEAL);
        let focus = if danger {
            MODAL_CANCEL_ID
        } else {
            MODAL_CONFIRM_ID
        };
        let mut core = Self {
            title,
            description,
            confirm_label,
            cancel_label,
            danger,
            closing: false,
            anim,
            hovered: None,
            pressed: None,
            focus,
            scroll_y: 0.0,
            scroll_max: 0.0,
            card: Rect::new(0.0, 0.0, 0.0, 0.0),
            title_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            desc_rect: None,
            cancel_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            confirm_rect: Rect::new(0.0, 0.0, 0.0, 0.0),
            accessibility: Vec::new(),
            pending_choice: None,
        };
        core.sync_visuals();
        core
    }

    fn sync_visuals(&mut self) {
        let enabled = !self.closing;
        sync_visual(
            &mut self.anim,
            CANCEL_ANIM,
            enabled && self.hovered == Some(MODAL_CANCEL_ID),
            enabled && self.pressed == Some(MODAL_CANCEL_ID),
            enabled && self.focus == MODAL_CANCEL_ID,
            !enabled,
        );
        sync_visual(
            &mut self.anim,
            CONFIRM_ANIM,
            enabled && self.hovered == Some(MODAL_CONFIRM_ID),
            enabled && self.pressed == Some(MODAL_CONFIRM_ID),
            enabled && self.focus == MODAL_CONFIRM_ID,
            !enabled,
        );
    }

    fn begin_close(&mut self) {
        self.closing = true;
        self.hovered = None;
        self.pressed = None;
        self.pending_choice = None;
        self.anim.set_goal(REVEAL_TRACK, 0.0, REVEAL);
        self.sync_visuals();
    }

    pub fn hovered(&self) -> Option<NodeId> {
        self.hovered
    }

    pub fn hovered_interactive(&self) -> bool {
        self.hovered.is_some()
    }

    pub fn scroll_offset(&self) -> f32 {
        self.scroll_y
    }

    pub fn accessibility(&self) -> &[AccessibilityNode] {
        &self.accessibility
    }

    pub fn take_choice(&mut self) -> Option<Choice> {
        self.pending_choice.take()
    }

    pub fn tick(&mut self, now: Instant, dt: f32) -> bool {
        self.anim.tick(now, dt)
    }

    pub fn moving(&self) -> bool {
        self.anim.moving() || self.closing
    }

    pub fn active_count(&self) -> usize {
        self.anim.active_count()
    }

    pub fn finished(&self) -> bool {
        self.closing && !self.anim.moving()
    }

    fn hit_at(&self, x: f32, y: f32) -> Option<NodeId> {
        if self.closing || !self.card.contains(x, y) {
            return None;
        }
        if self.cancel_rect.contains(x, y) {
            Some(MODAL_CANCEL_ID)
        } else if self.confirm_rect.contains(x, y) {
            Some(MODAL_CONFIRM_ID)
        } else {
            None
        }
    }

    pub fn hit_bounds(&self, id: NodeId) -> Option<Rect> {
        let rect = if id == MODAL_CANCEL_ID {
            self.cancel_rect
        } else if id == MODAL_CONFIRM_ID {
            self.confirm_rect
        } else {
            return None;
        };
        let x = rect.x.max(self.card.x);
        let y = rect.y.max(self.card.y);
        let r = rect.right().min(self.card.right());
        let b = rect.bottom().min(self.card.bottom());
        (r > x && b > y).then(|| Rect::new(x, y, r - x, b - y))
    }

    pub fn request_target(&mut self, key: String, focus: bool) {
        let target = match key.as_str() {
            "cancel" => MODAL_CANCEL_ID,
            "confirm" => MODAL_CONFIRM_ID,
            _ => return,
        };
        if focus {
            self.focus = target;
            self.sync_visuals();
        }
        self.reveal_button(target);
    }

    fn reveal_button(&mut self, id: NodeId) {
        if self.scroll_max <= 0.0 {
            return;
        }
        let rect = if id == MODAL_CANCEL_ID {
            self.cancel_rect
        } else {
            self.confirm_rect
        };
        let margin = 8.0_f32.min(self.card.h / 4.0);
        let top = self.card.y + margin;
        let bottom = self.card.bottom() - margin;
        let delta = if rect.y < top {
            rect.y - top
        } else if rect.bottom() > bottom {
            rect.bottom() - bottom
        } else {
            0.0
        };
        if delta != 0.0 {
            self.scroll_y = (self.scroll_y + delta).clamp(0.0, self.scroll_max);
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        self.hovered = self.hit_at(x, y);
        self.sync_visuals();
    }

    pub fn pointer_leave(&mut self) {
        self.hovered = None;
        self.sync_visuals();
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        let hit = self.hit_at(x, y);
        self.hovered = hit;
        self.pressed = hit;
        if let Some(id) = hit {
            self.focus = id;
        }
        self.sync_visuals();
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        let hit = self.hit_at(x, y);
        let pressed = self.pressed.take();
        self.hovered = hit;
        if let (Some(p), Some(h)) = (pressed, hit) {
            if p == h {
                self.pending_choice = Some(if h == MODAL_CANCEL_ID {
                    Choice::Cancel
                } else {
                    Choice::Confirm
                });
            }
        }
        self.sync_visuals();
    }

    pub fn wheel(&mut self, delta: i32, step: f32) {
        if self.scroll_max <= 0.0 || delta == 0 {
            return;
        }
        let direction = if delta > 0 { -1.0 } else { 1.0 };
        let step = if step.is_finite() { step.abs() } else { 0.0 };
        self.scroll_y = (self.scroll_y + direction * step).clamp(0.0, self.scroll_max);
    }

    pub fn key(&mut self, vk: u16, _shift: bool) -> bool {
        self.key_with_modifiers(vk, _shift, false)
    }

    pub fn key_with_modifiers(&mut self, vk: u16, _shift: bool, _ctrl: bool) -> bool {
        if self.closing {
            return false;
        }
        match vk {
            0x09 | 0x25..=0x28 => {
                self.focus = if self.focus == MODAL_CANCEL_ID {
                    MODAL_CONFIRM_ID
                } else {
                    MODAL_CANCEL_ID
                };
                self.reveal_button(self.focus);
                self.sync_visuals();
                true
            }
            0x0D | 0x20 => {
                self.pending_choice = Some(if self.focus == MODAL_CANCEL_ID {
                    Choice::Cancel
                } else {
                    Choice::Confirm
                });
                true
            }
            _ => false,
        }
    }

    pub fn accessibility_action(&mut self, node: u64, action: AccessibilityAction) -> bool {
        if self.closing {
            return false;
        }
        let id = NodeId::from_raw(node);
        if id != MODAL_CANCEL_ID && id != MODAL_CONFIRM_ID {
            return false;
        }
        match action {
            AccessibilityAction::Focus => {
                self.focus = id;
                self.reveal_button(id);
                self.sync_visuals();
                true
            }
            AccessibilityAction::Click => {
                self.pending_choice = Some(if id == MODAL_CANCEL_ID {
                    Choice::Cancel
                } else {
                    Choice::Confirm
                });
                true
            }
            _ => false,
        }
    }

    pub fn prepare(&mut self, size: Size2, meter: &dyn TextMeasure) {
        let card_w = (size.width - 24.0).clamp(1.0, 420.0);
        let pad = 20.0;
        let gap = 16.0;
        let inner_w = (card_w - pad * 2.0).max(1.0);
        let title_h = meter
            .measure(&TextRequest {
                text: &self.title,
                font: FontRole::Title,
                max_width: Some(inner_w),
            })
            .height;
        let desc_h = (!self.description.is_empty()).then(|| {
            meter
                .measure(&TextRequest {
                    text: &self.description,
                    font: FontRole::Body,
                    max_width: Some(inner_w),
                })
                .height
        });
        let btn_h = 34.0;
        let btn_gap = 10.0;
        let stacked = inner_w < 180.0;
        let cancel_w = if stacked {
            inner_w
        } else {
            (meter
                .measure(&TextRequest {
                    text: &self.cancel_label,
                    font: FontRole::Body,
                    max_width: None,
                })
                .width
                + 28.0)
                .max(84.0)
        };
        let confirm_w = if stacked {
            inner_w
        } else {
            (meter
                .measure(&TextRequest {
                    text: &self.confirm_label,
                    font: FontRole::Body,
                    max_width: None,
                })
                .width
                + 28.0)
                .max(84.0)
        };
        let buttons_h = if stacked {
            btn_h * 2.0 + btn_gap
        } else {
            btn_h
        };
        let content_h = pad + title_h + gap + desc_h.map_or(0.0, |h| h + gap) + buttons_h + pad;
        let card_h = content_h.min((size.height - 32.0).max(1.0));
        self.scroll_max = (content_h - card_h).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, self.scroll_max);
        let offset = (1.0 - self.anim.get(REVEAL_TRACK)) * 8.0;
        let card = Rect::new(
            (size.width - card_w) * 0.5,
            (size.height - card_h) * 0.5 + offset,
            card_w,
            card_h,
        );
        self.card = card;
        let x = card.x + pad;
        let mut y = card.y + pad - self.scroll_y;
        self.title_rect = Rect::new(x, y, inner_w, title_h);
        y += title_h + gap;
        self.desc_rect = desc_h.map(|h| {
            let r = Rect::new(x, y, inner_w, h);
            y += h + gap;
            r
        });
        if stacked {
            self.cancel_rect = Rect::new(x, y, cancel_w, btn_h);
            self.confirm_rect = Rect::new(x, y + btn_h + btn_gap, confirm_w, btn_h);
        } else {
            let confirm_x = card.right() - pad - confirm_w;
            let cancel_x = confirm_x - btn_gap - cancel_w;
            self.cancel_rect = Rect::new(cancel_x, y, cancel_w, btn_h);
            self.confirm_rect = Rect::new(confirm_x, y, confirm_w, btn_h);
        }
        self.sync_visuals();

        let visible = |r: Rect| {
            r.x < card.right() && r.right() > card.x && r.y < card.bottom() && r.bottom() > card.y
        };
        self.accessibility.clear();
        self.accessibility.push(AccessibilityNode {
            id: MODAL_ROOT_ID,
            parent: None,
            key: Some("ningora.modal".into()),
            role: AccessibilityRole::Dialog,
            name: self.title.clone(),
            description: (!self.description.is_empty()).then(|| self.description.clone()),
            value: None,
            numeric_value: None,
            checked: None,
            selected: None,
            enabled: true,
            focused: false,
            bounds: card,
            visible: true,
        });
        self.accessibility.push(AccessibilityNode {
            id: MODAL_TITLE_ID,
            parent: Some(MODAL_ROOT_ID),
            key: None,
            role: AccessibilityRole::Text,
            name: self.title.clone(),
            description: None,
            value: None,
            numeric_value: None,
            checked: None,
            selected: None,
            enabled: true,
            focused: false,
            bounds: self.title_rect,
            visible: visible(self.title_rect),
        });
        if let Some(desc_rect) = self.desc_rect {
            self.accessibility.push(AccessibilityNode {
                id: MODAL_DESC_ID,
                parent: Some(MODAL_ROOT_ID),
                key: None,
                role: AccessibilityRole::Text,
                name: self.description.clone(),
                description: None,
                value: None,
                numeric_value: None,
                checked: None,
                selected: None,
                enabled: true,
                focused: false,
                bounds: desc_rect,
                visible: visible(desc_rect),
            });
        }
        self.accessibility.push(AccessibilityNode {
            id: MODAL_CANCEL_ID,
            parent: Some(MODAL_ROOT_ID),
            key: Some("cancel".into()),
            role: AccessibilityRole::Button,
            name: self.cancel_label.clone(),
            description: None,
            value: None,
            numeric_value: None,
            checked: None,
            selected: None,
            enabled: !self.closing,
            focused: self.focus == MODAL_CANCEL_ID,
            bounds: self.cancel_rect,
            visible: visible(self.cancel_rect),
        });
        self.accessibility.push(AccessibilityNode {
            id: MODAL_CONFIRM_ID,
            parent: Some(MODAL_ROOT_ID),
            key: Some("confirm".into()),
            role: AccessibilityRole::Button,
            name: self.confirm_label.clone(),
            description: None,
            value: None,
            numeric_value: None,
            checked: None,
            selected: None,
            enabled: !self.closing,
            focused: self.focus == MODAL_CONFIRM_ID,
            bounds: self.confirm_rect,
            visible: visible(self.confirm_rect),
        });
    }

    pub fn paint(
        &mut self,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        size: Size2,
    ) {
        self.prepare(size, &DirectMeter { fonts });
        let opacity = self.anim.get(REVEAL_TRACK);
        let scrim = if palette.dark { 0.55 } else { 0.32 };
        paint::fill(
            target,
            Rect::new(0.0, 0.0, size.width, size.height),
            0.0,
            [0x08, 0x10, 0x18],
            scrim * opacity,
        );
        let _fade = paint::opacity_layer(target, opacity);
        widgets::card_background(target, self.card, &palette);
        paint::clip_push(target, self.card);
        paint::text(
            target,
            &fonts.title,
            &self.title,
            self.title_rect,
            palette.text,
            1.0,
        );
        if let Some(desc_rect) = self.desc_rect {
            paint::text(
                target,
                &fonts.body,
                &self.description,
                desc_rect,
                palette.text,
                1.0,
            );
        }
        let mut hits = Vec::new();
        let mut painter = widgets::Paint {
            target,
            fonts,
            palette,
            hits: &mut hits,
        };
        widgets::button(
            &mut painter,
            self.cancel_rect,
            &self.cancel_label,
            Role::Subtle,
            visual_of(&self.anim, CANCEL_ANIM, self.closing),
            None,
        );
        widgets::button(
            &mut painter,
            self.confirm_rect,
            &self.confirm_label,
            if self.danger {
                Role::Danger
            } else {
                Role::Primary
            },
            visual_of(&self.anim, CONFIRM_ANIM, self.closing),
            None,
        );
        paint::clip_pop(target);
    }
}

#[cfg(not(feature = "dialog"))]
pub(super) struct ModalCore;

#[cfg(not(feature = "dialog"))]
#[allow(dead_code)]
impl ModalCore {
    pub fn hovered(&self) -> Option<NodeId> {
        None
    }
    pub fn hovered_interactive(&self) -> bool {
        false
    }
    pub fn scroll_offset(&self) -> f32 {
        0.0
    }
    pub fn accessibility(&self) -> &[AccessibilityNode] {
        &[]
    }
    pub fn take_choice(&mut self) -> Option<Choice> {
        None
    }
    pub fn tick(&mut self, _now: Instant, _dt: f32) -> bool {
        false
    }
    pub fn moving(&self) -> bool {
        false
    }
    pub fn active_count(&self) -> usize {
        0
    }
    pub fn finished(&self) -> bool {
        true
    }
    pub fn hit_bounds(&self, _id: NodeId) -> Option<Rect> {
        None
    }
    pub fn request_target(&mut self, _key: String, _focus: bool) {}
    pub fn pointer_move(&mut self, _x: f32, _y: f32) {}
    pub fn pointer_leave(&mut self) {}
    pub fn pointer_down(&mut self, _x: f32, _y: f32) {}
    pub fn pointer_up(&mut self, _x: f32, _y: f32) {}
    pub fn wheel(&mut self, _delta: i32, _step: f32) {}
    pub fn key(&mut self, _vk: u16, _shift: bool) -> bool {
        false
    }
    pub fn key_with_modifiers(&mut self, _vk: u16, _shift: bool, _ctrl: bool) -> bool {
        false
    }
    pub fn accessibility_action(
        &mut self,
        _node: u64,
        _action: crate::ui::AccessibilityAction,
    ) -> bool {
        false
    }
    pub fn prepare(&mut self, _size: Size2, _meter: &dyn TextMeasure) {}
    pub fn paint(
        &mut self,
        _target: &ID2D1HwndRenderTarget,
        _fonts: &Fonts,
        _palette: Palette,
        _size: Size2,
    ) {
    }
}

pub(super) struct Modal<M> {
    pub core: ModalCore,
    confirm_msg: Option<M>,
    cancel_msg: Option<M>,
}

impl<M> Modal<M> {
    #[cfg(feature = "dialog")]
    pub fn new(dialog: Dialog<M>) -> Self {
        Self {
            core: ModalCore::new(
                dialog.title,
                dialog.description,
                dialog.confirm.0,
                dialog.cancel.0,
                dialog.danger,
            ),
            confirm_msg: dialog.confirm.1,
            cancel_msg: dialog.cancel.1,
        }
    }

    #[cfg(not(feature = "dialog"))]
    pub fn new(_dialog: Dialog<M>) -> Self {
        Self {
            core: ModalCore,
            confirm_msg: None,
            cancel_msg: None,
        }
    }

    pub fn closing(&self) -> bool {
        #[cfg(feature = "dialog")]
        {
            self.core.closing
        }
        #[cfg(not(feature = "dialog"))]
        {
            true
        }
    }

    pub fn finish(&mut self, choice: Choice) -> Option<M> {
        #[cfg(feature = "dialog")]
        {
            if self.core.closing {
                return None;
            }
            self.core.begin_close();
            match choice {
                Choice::Confirm => self.confirm_msg.take(),
                Choice::Cancel => self.cancel_msg.take(),
            }
        }
        #[cfg(not(feature = "dialog"))]
        {
            let _ = choice;
            let _ = (&self.confirm_msg, &self.cancel_msg);
            None
        }
    }

    pub fn tick(&mut self, now: Instant, dt: f32) -> bool {
        self.core.tick(now, dt)
    }
    pub fn moving(&self) -> bool {
        self.core.moving()
    }
    pub fn active_count(&self) -> usize {
        self.core.active_count()
    }
    pub fn finished(&self) -> bool {
        self.core.finished()
    }
    pub fn prepare(&mut self, size: Size2, meter: &dyn TextMeasure) {
        self.core.prepare(size, meter);
    }
    pub fn paint(
        &mut self,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        size: Size2,
    ) {
        self.core.paint(target, fonts, palette, size);
    }
}

pub(super) struct Toast {
    text: String,
    duration: Duration,
    shown: Option<Instant>,
    anim: AnimationManager,
}

impl Toast {
    pub fn new(text: String, duration: Duration) -> Self {
        let mut anim = AnimationManager::new();
        anim.set_goal(REVEAL_TRACK, 1.0, REVEAL);
        Self {
            text,
            duration,
            shown: None,
            anim,
        }
    }
    pub fn expire(&mut self, now: Instant) -> bool {
        if self.anim.goal(REVEAL_TRACK) > 0.0
            && self
                .shown
                .is_some_and(|start| now.saturating_duration_since(start) >= self.duration)
        {
            self.anim.set_goal(REVEAL_TRACK, 0.0, REVEAL);
            return true;
        }
        false
    }
    pub fn tick(&mut self, now: Instant, dt: f32) -> bool {
        self.expire(now);
        let changed = self.anim.tick(now, dt);
        if self.anim.get(REVEAL_TRACK) == 1.0 {
            self.shown.get_or_insert(now);
        }
        changed
    }
    pub fn moving(&self) -> bool {
        self.anim.moving()
    }
    pub fn finished(&self) -> bool {
        self.anim.goal(REVEAL_TRACK) == 0.0 && !self.moving()
    }

    pub fn status(&self, size: Size2) -> Option<AccessibilityNode> {
        let reveal = self.anim.get(REVEAL_TRACK);
        if reveal <= 0.01 {
            return None;
        }
        let width = (size.width - 32.0).clamp(1.0, 400.0);
        let bounds = Rect::new(
            (size.width - width) * 0.5,
            size.height - 54.0 + (1.0 - reveal) * 8.0,
            width,
            36.0,
        );
        Some(AccessibilityNode {
            id: NodeId::from_raw(u64::MAX),
            parent: None,
            key: Some("ningora.toast".into()),
            role: AccessibilityRole::Status,
            name: self.text.clone(),
            description: None,
            value: None,
            numeric_value: None,
            checked: None,
            selected: None,
            enabled: true,
            focused: false,
            bounds,
            visible: true,
        })
    }

    pub fn paint(
        &self,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        size: Size2,
    ) -> Option<AccessibilityNode> {
        let node = self.status(size)?;
        let mut hits = Vec::new();
        let mut painter = widgets::Paint {
            target,
            fonts,
            palette,
            hits: &mut hits,
        };
        let rect = Rect {
            y: size.height - 54.0,
            ..node.bounds
        };
        widgets::toast_bubble(&mut painter, rect, &self.text, self.anim.get(REVEAL_TRACK));
        Some(node)
    }
}
