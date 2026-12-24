//! Modal input and status messages share the host clock with the page.
use super::Dialog;
use crate::anim::{AnimationManager, TrackId, REVEAL};
use crate::geom::Rect;
use crate::paint::{self, Fonts};
use crate::theme::Palette;
use crate::ui::{
    layout::compute_content_layout, runtime::DirectMeter, AccessibilityNode, AccessibilityRole,
    Align, Justify, LayoutBox, NodeId, Size2, TextMeasure, Ui, View,
};
use crate::widgets;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

const REVEAL_TRACK: TrackId = TrackId::new(1, 0);

#[derive(Clone, Copy)]
pub(super) enum Choice {
    Confirm,
    Cancel,
}

pub(super) struct Modal<M> {
    dialog: Dialog<M>,
    pub ui: Ui<Choice>,
    pub closing: bool,
    anim: AnimationManager,
}

impl<M> Modal<M> {
    pub fn new(dialog: Dialog<M>) -> Self {
        let mut ui = Ui::new();
        let focus = if dialog.danger { "cancel" } else { "confirm" };
        ui.request_target(focus.into(), true);
        let mut anim = AnimationManager::new();
        anim.set_goal(REVEAL_TRACK, 1.0, REVEAL);
        Self {
            dialog,
            ui,
            closing: false,
            anim,
        }
    }

    pub fn finish(&mut self, choice: Choice) -> Option<M> {
        if self.closing {
            return None;
        }
        self.closing = true;
        self.ui.cancel_pointer();
        self.anim.set_goal(REVEAL_TRACK, 0.0, REVEAL);
        match choice {
            Choice::Confirm => self.dialog.confirm.1.take(),
            Choice::Cancel => self.dialog.cancel.1.take(),
        }
    }

    pub fn tick(&mut self, now: Instant, dt: f32) -> bool {
        self.anim.tick(now, dt) | self.ui.tick(now, dt)
    }
    pub fn moving(&self) -> bool {
        self.anim.moving() || self.ui.wants_frames() || self.closing
    }
    pub fn active_count(&self) -> usize {
        self.anim.active_count() + self.ui.active_animations()
    }
    pub fn finished(&self) -> bool {
        self.closing && !self.anim.moving()
    }

    pub fn prepare(
        &mut self,
        size: Size2,
        meter: &dyn TextMeasure,
    ) -> (View<Choice>, LayoutBox, Rect) {
        let d = &self.dialog;
        let accept = View::button(&d.confirm.0, Choice::Confirm)
            .key("confirm")
            .min_width(84.0);
        let accept = if d.danger {
            accept.danger()
        } else {
            accept.primary()
        };
        let actions = crate::row![
            View::button(&d.cancel.0, Choice::Cancel)
                .key("cancel")
                .min_width(84.0),
            accept
        ]
        .gap(10.0)
        .justify_content(Justify::End)
        .stack_below(180.0);
        let mut body = View::column().gap(16.0).child(View::title(&d.title));
        if !d.description.is_empty() {
            body = body.child(View::text(&d.description));
        }
        let view = View::card(body.child(actions.align_self(Align::Stretch)))
            .key("ningora.modal")
            .padding(20.0)
            .accessible_name(&d.title)
            .accessible_description(&d.description);
        let width = (size.width - 24.0).clamp(1.0, 420.0);
        let layout = compute_content_layout(&view, width, meter);
        let height = layout.rect.h.min((size.height - 32.0).max(1.0));
        let offset = (1.0 - self.anim.get(REVEAL_TRACK)) * 8.0;
        let clip = Rect::new(
            (size.width - width) * 0.5,
            (size.height - height) * 0.5 + offset,
            width,
            height,
        );
        self.ui.prepare_overlay(&view, &layout, clip, meter);
        if let Some(root) = self.ui.accessibility.first_mut() {
            root.role = AccessibilityRole::Dialog;
            root.bounds = clip;
        }
        (view, layout, clip)
    }

    pub fn paint(
        &mut self,
        target: &ID2D1HwndRenderTarget,
        fonts: &Fonts,
        palette: Palette,
        size: Size2,
    ) {
        let (view, layout, clip) = self.prepare(size, &DirectMeter { fonts });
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
        self.ui
            .draw_layout(&view, layout, target, fonts, palette, clip);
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
