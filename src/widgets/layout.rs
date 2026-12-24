//! Layout and feedback: Flex, dividers, navigation, stepper, dialog and bubbles.
use super::controls::{button, frame};
use super::Paint;
use crate::geom::{mix, Rect};
use crate::interact::{Glyph, HotKind, Role, Visual};
use crate::paint;
use crate::theme::CARD_RADIUS;

pub struct Flex {
    rect: Rect,
    column: bool,
    gap: f32,
    sizes: Vec<f32>,
}

impl Flex {
    pub fn column(rect: Rect, gap: f32) -> Self {
        Self {
            rect,
            column: true,
            gap,
            sizes: Vec::new(),
        }
    }

    pub fn row(rect: Rect, gap: f32) -> Self {
        Self {
            rect,
            column: false,
            gap,
            sizes: Vec::new(),
        }
    }

    /// Reserve a child with a known main-axis size.
    pub fn push(&mut self, main: f32) {
        self.sizes.push(main);
    }

    /// Reserve a child whose main size comes from a measure pass.
    pub fn push_measure<F>(&mut self, paint: &Paint<'_>, measure: F)
    where
        F: FnOnce(&Paint<'_>) -> f32,
    {
        self.sizes.push(measure(paint));
    }

    /// One rect per pushed child, in order: full cross size, main size as pushed.
    pub fn rects(&self) -> Vec<Rect> {
        let mut out = Vec::with_capacity(self.sizes.len());
        if self.column {
            let mut y = self.rect.y;
            for &size in &self.sizes {
                out.push(Rect::new(self.rect.x, y, self.rect.w, size));
                y += size + self.gap;
            }
        } else {
            let mut x = self.rect.x;
            for &size in &self.sizes {
                out.push(Rect::new(x, self.rect.y, size, self.rect.h));
                x += size + self.gap;
            }
        }
        out
    }
}

pub fn divider(paint: &mut Paint<'_>, rect: Rect, label: Option<&str>) {
    let y = rect.y + rect.h * 0.5;
    if let Some(label) = label {
        let text_w = 72.0;
        let mid = rect.x + rect.w * 0.5;
        paint::line(
            paint.target,
            rect.x,
            y,
            mid - text_w * 0.5,
            y,
            paint.palette.line,
            1.0,
            1.0,
        );
        paint::line(
            paint.target,
            mid + text_w * 0.5,
            y,
            rect.right(),
            y,
            paint.palette.line,
            1.0,
            1.0,
        );
        paint::text(
            paint.target,
            &paint.fonts.caption_center,
            label,
            Rect::new(mid - text_w * 0.5, rect.y, text_w, rect.h),
            paint.palette.muted,
            1.0,
        );
    } else {
        paint::line(
            paint.target,
            rect.x,
            y,
            rect.right(),
            y,
            paint.palette.line,
            1.0,
            1.0,
        );
    }
}

pub fn tooltip_bubble(paint: &mut Paint<'_>, rect: Rect, label: &str, reveal: f32) -> Rect {
    let reveal = reveal.clamp(0.0, 1.0);
    if reveal <= 0.01 || rect.w < 8.0 {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    }
    paint::shadow(paint.target, rect, 6.0, &paint.palette);
    let fill = mix(
        paint.palette.card,
        paint.palette.text,
        if paint.palette.dark { 0.08 } else { 0.04 },
    );
    paint::fill(paint.target, rect, 6.0, fill, 0.96 * reveal);
    paint::stroke(paint.target, rect, 6.0, paint.palette.line, reveal, 1.0);
    paint::text(
        paint.target,
        &paint.fonts.caption_center,
        label,
        rect,
        paint.palette.text,
        reveal,
    );
    rect
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkSide {
    Start,
    End,
}

const EM: f32 = 14.0;

/// Visual pill for item `index`. Size is one cell; only its position should move.
pub fn nav_slot(rect: Rect, count: usize, index: usize) -> Rect {
    let count = count.max(1);
    let index = index.min(count - 1);
    let vertical = rect.h > rect.w;
    if vertical {
        let gap = 8.0;
        let inner = rect.inset(8.0);
        let slot_h = (inner.h - gap * (count as f32 - 1.0)) / count as f32;
        let slot_y = inner.y + index as f32 * (slot_h + gap);
        Rect::new(inner.x, slot_y, inner.w, slot_h)
    } else {
        let inner = rect.inset(4.0);
        let slot_w = inner.w / count as f32;
        let slot_x = inner.x + index as f32 * slot_w;
        Rect::new(slot_x + 2.0, inner.y, (slot_w - 4.0).max(2.0), inner.h)
    }
}

/// Along-axis span of item `index`. Vertical nav returns Y; horizontal returns X.
/// Vertical length stays inside the cell and never exceeds two character sides.
/// Horizontal length never exceeds three character sides.
pub fn nav_marker_span(rect: Rect, count: usize, index: usize) -> (f32, f32) {
    let slot = nav_slot(rect, count, index);
    let vertical = rect.h > rect.w;
    if vertical {
        let available = (slot.h - 4.0).max(2.0);
        let len = (slot.h - 16.0).clamp(2.0, EM * 2.0).min(available);
        let mid = slot.y + slot.h * 0.5;
        (mid - len * 0.5, mid + len * 0.5)
    } else {
        let available = (slot.w - 4.0).max(2.0);
        let len = (EM * 3.0).min(available);
        let mid = slot.x + slot.w * 0.5;
        (mid - len * 0.5, mid + len * 0.5)
    }
}

/// Four-step (or fewer) wizard marks. Circles sit on `rect.y + 28`.
/// A hit that eats the pointer and does nothing. Later hits still win.
pub fn plate(paint: &mut Paint<'_>, rect: Rect, id: u32) {
    paint.hit(Some(id), rect, Visual::rest(), HotKind::Click);
}

pub fn stepper(paint: &mut Paint<'_>, rect: Rect, labels: &[&str], step: usize) {
    let count = labels.len().max(1);
    let gap = if count <= 1 {
        0.0
    } else {
        ((rect.w - 160.0) / (count - 1) as f32).clamp(72.0, 120.0)
    };
    let start = rect.x + (rect.w - gap * (count - 1) as f32) * 0.5;
    let y = rect.y + 28.0;
    for (index, label) in labels.iter().enumerate() {
        let x = start + index as f32 * gap;
        if index + 1 < count {
            paint::line(
                paint.target,
                x + 14.0,
                y,
                x + gap - 14.0,
                y,
                paint.palette.line,
                1.0,
                1.0,
            );
        }
        let on = index == step;
        let ink = if on {
            paint.palette.tinted_text(paint.palette.accent)
        } else {
            paint.palette.line
        };
        paint::ellipse(paint.target, x, y, 11.0, 11.0, ink, 1.0);
        let number = Rect::new(x - 11.0, y - 10.0, 22.0, 20.0);
        let digit = format!("{}", index + 1);
        if on {
            paint::text(
                paint.target,
                &paint.fonts.caption_center,
                &digit,
                number,
                [0xff, 0xff, 0xff],
                1.0,
            );
        } else {
            paint::text(
                paint.target,
                &paint.fonts.caption_center,
                &digit,
                number,
                paint.palette.muted,
                1.0,
            );
        }
        paint::text(
            paint.target,
            &paint.fonts.caption_center,
            label,
            Rect::new(x - 28.0, y + 14.0, 56.0, 18.0),
            if on {
                paint.palette.text
            } else {
                paint.palette.muted
            },
            1.0,
        );
    }
}

/// Everything a navigation strip needs besides its rectangle: the labels, their
/// ids and interaction states, which one is selected, where the sliding marker
/// currently sits, and optional icons that sit above the labels.
pub struct Nav<'a> {
    pub items: &'a [&'a str],
    pub ids: &'a [u32],
    pub visuals: &'a [Visual],
    pub selected: f32,
    pub marker: Option<(f32, f32)>,
    pub side: MarkSide,
    pub icons: Option<&'a [Glyph]>,
}

pub fn navigation(paint: &mut Paint<'_>, rect: Rect, nav: &Nav<'_>) {
    let Nav {
        items,
        ids,
        visuals,
        selected,
        marker,
        side,
        icons,
    } = *nav;

    paint::fill(paint.target, rect, 8.0, paint.palette.rail, 1.0);
    let vertical = rect.h > rect.w;
    let selected_ink = paint.palette.tinted_text(paint.palette.accent);
    for (index, item) in items.iter().enumerate() {
        let slot = nav_slot(rect, items.len(), index);
        let visual = visuals.get(index).copied().unwrap_or(Visual::rest());
        let on = (selected - index as f32).abs() < 0.5;
        let hot = visual.hover.max(visual.press);
        let mut hole = paint.palette.rail;
        if !visual.disabled {
            hole = mix(hole, paint.palette.control_hover, hot);
            if vertical && icons.is_some() {
                // Tie selection to the live marker so it crossfades in transit.
                let active = marker.map_or(if on { 1. } else { 0. }, |(a, b)| {
                    (1. - ((a + b) * 0.5 - slot.center().1).abs() / slot.h).clamp(0., 1.)
                });
                hole = mix(hole, selected_ink, 0.13 * active);
            }
            if hole != paint.palette.rail {
                paint::fill(paint.target, slot, 15., hole, 1.);
            }
        }
        let ink = if on {
            selected_ink
        } else {
            mix(paint.palette.muted, paint.palette.text, visual.hover)
        };
        if let Some(kind) = icons.and_then(|list| list.get(index)).copied() {
            let block = 22.0 + 4.0 + 18.0;
            let top = slot.y + (slot.h - block).max(0.0) * 0.5;
            let lift = visual.hover * 2. - visual.press * 2.;
            let icon = Rect::new(slot.x + (slot.w - 23.0) * 0.5, top - lift, 23.0, 23.0);
            paint::glyph(paint.target, kind, icon, ink, hole);
            let label = Rect::new(slot.x, top + 27.0, slot.w, 18.0);
            paint::text(
                paint.target,
                &paint.fonts.caption_center,
                item,
                label,
                ink,
                1.0,
            );
        } else {
            paint::text(paint.target, &paint.fonts.control, item, slot, ink, 1.0);
        }
        if let Some(id) = ids.get(index).copied() {
            paint.hit(Some(id), slot, visual, HotKind::Click);
            if !visual.disabled {
                paint::focus_ring(paint.target, slot, 12.0, paint.palette.accent, visual.focus);
            }
        }
    }
    if let Some((a, b)) = marker {
        let a0 = a.min(b);
        let a1 = a.max(b);
        let bar = if vertical {
            let x = match side {
                MarkSide::Start => rect.x + 8.0,
                MarkSide::End => rect.right() - 11.0,
            };
            Rect::new(x, a0, 3.0, (a1 - a0).max(2.0))
        } else {
            let y = match side {
                MarkSide::Start => rect.y + 8.0,
                MarkSide::End => rect.bottom() - 11.0,
            };
            Rect::new(a0, y, (a1 - a0).max(2.0), 3.0)
        };
        paint::clip_push(paint.target, rect.inset(4.0));
        paint::fill(paint.target, bar, 1.5, selected_ink, 1.0);
        paint::clip_pop(paint.target);
    }
}

/// Shared bounds for painting, pointer routing and accessibility.
pub struct DialogLayout {
    pub card: Rect,
    pub cancel: Rect,
    pub extra: Option<Rect>,
    pub confirm: Rect,
}

pub fn dialog_layout(client: Rect, reveal: f32, has_extra: bool) -> DialogLayout {
    let card = Rect::new(
        client.x + (client.w - 420.0) * 0.5,
        client.y + (client.h - 220.0) * 0.5 + (1.0 - reveal.clamp(0.0, 1.0)) * 10.0,
        420.0,
        220.0,
    );
    let button = |slot: f32| {
        Rect::new(
            card.right() - 116.0 - slot * 104.0,
            card.bottom() - 56.0,
            92.0,
            34.0,
        )
    };
    DialogLayout {
        card,
        cancel: button(if has_extra { 2.0 } else { 1.0 }),
        extra: has_extra.then(|| button(1.0)),
        confirm: button(0.0),
    }
}

/// Content and action wiring of a modal dialog.
pub struct Dialog<'a> {
    pub title: &'a str,
    pub body: &'a str,
    /// Visual state of the confirm and cancel buttons.
    pub confirm: (Visual, Visual),
    /// Hit ids reported for the confirm and cancel buttons.
    pub ids: (u32, u32),
    /// Destructive confirmation: the confirm button takes the danger role.
    pub danger: bool,
    /// Optional middle action (label, role, visual, id), drawn between the
    /// cancel and confirm buttons; shifts them apart to make room.
    pub extra: Option<(&'a str, Role, Visual, u32)>,
    /// Confirm-button label override; empty keeps the default "OK".
    pub confirm_label: &'a str,
    /// Cancel-button label override; empty keeps the default "Cancel".
    pub cancel_label: &'a str,
}

pub fn dialog(paint: &mut Paint<'_>, client: Rect, reveal: f32, dialog: &Dialog<'_>) {
    let Dialog {
        title,
        body,
        confirm: (ok, cancel),
        ids: (ok_id, cancel_id),
        danger,
        extra,
        confirm_label,
        cancel_label,
    } = *dialog;

    let reveal = reveal.clamp(0.0, 1.0);
    if reveal <= 0.01 {
        return;
    }
    let scrim = if paint.palette.dark { 0.55 } else { 0.32 };
    paint::fill(
        paint.target,
        client,
        0.0,
        [0x08, 0x10, 0x18],
        scrim * reveal,
    );
    let layout = dialog_layout(client, reveal, extra.is_some());
    let card = layout.card;
    paint::shadow(paint.target, card, CARD_RADIUS, &paint.palette);
    frame(
        paint,
        card,
        CARD_RADIUS,
        paint.palette.line,
        reveal,
        1.0,
        paint.palette.card,
        reveal,
    );
    paint::text(
        paint.target,
        &paint.fonts.title,
        title,
        Rect::new(card.x + 24.0, card.y + 20.0, card.w - 48.0, 32.0),
        paint.palette.text,
        reveal,
    );
    paint::text(
        paint.target,
        &paint.fonts.body,
        body,
        Rect::new(card.x + 24.0, card.y + 60.0, card.w - 48.0, 72.0),
        paint.palette.muted,
        reveal,
    );
    let cancel_label = if cancel_label.is_empty() {
        "Cancel"
    } else {
        cancel_label
    };
    button(
        paint,
        layout.cancel,
        cancel_label,
        Role::Subtle,
        cancel,
        Some(cancel_id),
    );
    if let (Some(bounds), Some((label, role, visual, id))) = (layout.extra, extra) {
        button(paint, bounds, label, role, visual, Some(id));
    }
    let confirm_label = if confirm_label.is_empty() {
        "OK"
    } else {
        confirm_label
    };
    button(
        paint,
        layout.confirm,
        confirm_label,
        if danger { Role::Danger } else { Role::Primary },
        ok,
        Some(ok_id),
    );
}

pub fn toast_bubble(paint: &mut Paint<'_>, rect: Rect, label: &str, reveal: f32) {
    let reveal = reveal.clamp(0.0, 1.0);
    if reveal <= 0.01 {
        return;
    }
    let rect = Rect::new(rect.x, rect.y + (1.0 - reveal) * 8.0, rect.w, rect.h);
    paint::shadow(paint.target, rect, 8.0, &paint.palette);
    frame(
        paint,
        rect,
        8.0,
        paint.palette.line,
        reveal,
        1.0,
        mix(paint.palette.card, paint.palette.accent, 0.08),
        0.96 * reveal,
    );
    paint::fill(
        paint.target,
        Rect::new(rect.x + 12.0, rect.y + 14.0, 6.0, 6.0),
        3.0,
        paint.palette.accent,
        reveal,
    );
    paint::text(
        paint.target,
        &paint.fonts.body,
        label,
        Rect::new(rect.x + 28.0, rect.y, rect.w - 40.0, rect.h),
        paint.palette.text,
        reveal,
    );
}

pub fn popover(
    paint: &mut Paint<'_>,
    rect: Rect,
    reveal: f32,
    rows: &[(&str, Visual, u32)],
) -> Rect {
    let reveal = reveal.clamp(0.0, 1.0);
    if reveal <= 0.01 || rows.is_empty() || rect.w < 8.0 {
        return Rect::new(0.0, 0.0, 0.0, 0.0);
    }
    let row_h = 36.0;
    paint::shadow(paint.target, rect, 8.0, &paint.palette);
    frame(
        paint,
        rect,
        8.0,
        paint.palette.line,
        reveal,
        1.0,
        paint.palette.card,
        0.98 * reveal,
    );
    for (index, (label, visual, id)) in rows.iter().enumerate() {
        let row = Rect::new(
            rect.x + 6.0,
            rect.y + 6.0 + index as f32 * row_h,
            rect.w - 12.0,
            row_h - 2.0,
        );
        if visual.hover > 0.01 || visual.press > 0.01 {
            paint::fill(
                paint.target,
                row,
                6.0,
                mix(
                    paint.palette.control,
                    paint.palette.control_hover,
                    visual.hover.max(visual.press),
                ),
                reveal,
            );
        }
        paint::text(
            paint.target,
            &paint.fonts.body,
            label,
            row.inset(8.0),
            paint.palette.text,
            reveal,
        );
        paint::focus_ring(
            paint.target,
            row,
            6.0,
            paint.palette.accent,
            visual.focus * reveal,
        );
        paint.hit(Some(*id), row, *visual, HotKind::Click);
    }
    rect
}
