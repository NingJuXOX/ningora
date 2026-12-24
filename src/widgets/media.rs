//! Media widgets: badges, cards, and (with `device-widgets`) battery/device widgets.
#[cfg(feature = "device-widgets")]
use super::controls::{frame, press_mix};
use super::Paint;
use crate::geom::{mix, Rect};
#[cfg(feature = "device-widgets")]
use crate::interact::{Glyph, HotKind, LinkState, StatusKind, Visual};
use crate::paint;
#[cfg(feature = "device-widgets")]
use crate::theme::{level_color, CONTROL_RADIUS};
use crate::theme::{CARD_RADIUS, PILL_RADIUS};

/// Read-only progress. Indeterminate indicators share the visible page's clock.
pub(crate) fn progress_indicator(
    target: &windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget,
    rect: Rect,
    palette: &crate::theme::Palette,
    value: Option<f32>,
    phase: f32,
) {
    if let Some(fraction) = value {
        let height = rect.h.min(6.0);
        let track = Rect::new(rect.x, rect.center().1 - height * 0.5, rect.w, height);
        paint::fill(target, track, height * 0.5, palette.line, 1.0);
        let width = track.w * fraction;
        if width > 0.0 {
            paint::fill(
                target,
                Rect { w: width, ..track },
                width.min(height) * 0.5,
                palette.accent,
                1.0,
            );
        }
    } else {
        let (x, y) = rect.center();
        let size = rect.w.min(rect.h).min(24.0);
        let dot = size * 0.075;
        for i in 0..8 {
            let angle = (phase - i as f32 / 12.0) * std::f32::consts::TAU;
            let (sin, cos) = angle.sin_cos();
            paint::ellipse(
                target,
                x + cos * size * 0.4,
                y + sin * size * 0.4,
                dot,
                dot,
                palette.accent,
                1.0 - i as f32 * 0.11,
            );
        }
    }
}

/// Fluent pill badge with a tinted background, subtle border and high-contrast label.
pub fn badge(paint: &mut Paint<'_>, rect: Rect, label: &str, color: [u8; 3]) {
    let palette = paint.palette;
    let fill = mix(palette.card, color, if palette.dark { 0.20 } else { 0.14 });
    let border = mix(palette.line, color, 0.35);
    let radius = PILL_RADIUS.min(rect.h * 0.5);
    paint::fill(paint.target, rect, radius, fill, 1.0);
    paint::stroke(paint.target, rect, radius, border, 1.0, 1.0);
    paint::text(
        paint.target,
        &paint.fonts.caption_center,
        label,
        rect,
        palette.tinted_text(color),
        1.0,
    );
}

#[cfg(feature = "device-widgets")]
pub fn battery_indicator(paint: &mut Paint<'_>, rect: Rect, percent: Option<u8>, charging: bool) {
    let body = Rect::new(rect.x + 4.0, rect.y + rect.h * 0.5 - 10.0, 36.0, 20.0);
    let nub = Rect::new(body.right() + 1.0, body.y + 6.0, 3.0, 8.0);
    paint::fill(paint.target, nub, 1.0, paint.palette.muted, 1.0);
    paint::stroke(paint.target, body, 3.0, paint.palette.muted, 1.0, 1.25);
    let color = level_color(&paint.palette, percent, charging);
    if let Some(value) = percent {
        let inner = body.inset(3.0);
        let w = inner.w * (f32::from(value) / 100.0).clamp(0.0, 1.0);
        if w > 0.5 {
            paint::fill(
                paint.target,
                Rect::new(inner.x, inner.y, w, inner.h),
                1.5,
                color,
                1.0,
            );
        }
    }
    let label = match percent {
        Some(value) => format!("{value}%"),
        None => "--".to_owned(),
    };
    paint::text(
        paint.target,
        &paint.fonts.caption,
        &label,
        Rect::new(nub.right() + 6.0, rect.y, (rect.w - 52.0).max(24.0), rect.h),
        if percent.is_some() {
            color
        } else {
            paint.palette.muted
        },
        1.0,
    );
}

#[cfg(feature = "device-widgets")]
/// Vertical battery with the percent label inside the body.
pub fn battery_vertical(paint: &mut Paint<'_>, rect: Rect, percent: Option<u8>, charging: bool) {
    let body_w = 52.0;
    let body_h = (rect.h - 8.0).clamp(48.0, 76.0);
    let body = Rect::new(
        rect.x + (rect.w - body_w) * 0.5,
        rect.y + 8.0,
        body_w,
        body_h,
    );
    let nub = Rect::new(body.x + body_w * 0.5 - 5.0, body.y - 6.0, 10.0, 5.0);
    paint::fill(paint.target, nub, 1.5, paint.palette.muted, 1.0);
    frame(
        paint,
        body,
        4.0,
        paint.palette.muted,
        1.0,
        1.5,
        paint.palette.control,
        1.0,
    );
    let color = level_color(&paint.palette, percent, charging);
    if let Some(value) = percent {
        let inner = body.inset(3.0);
        let h = inner.h * (f32::from(value) / 100.0).clamp(0.0, 1.0);
        if h > 0.5 {
            paint::fill(
                paint.target,
                Rect::new(inner.x, inner.bottom() - h, inner.w, h),
                1.5,
                color,
                1.0,
            );
        }
    }
    let label = match percent {
        Some(value) => format!("{value}%"),
        None => "--".to_owned(),
    };
    paint::text(
        paint.target,
        &paint.fonts.caption_center,
        &label,
        body,
        paint.palette.text,
        1.0,
    );
    if percent.is_some() {
        let inner = body.inset(3.0);
        let h = inner.h * (f32::from(percent.unwrap_or(0)) / 100.0).clamp(0.0, 1.0);
        if h > 0.5 {
            let fill_rect = Rect::new(inner.x, inner.bottom() - h, inner.w, h);
            paint::clip_push(paint.target, fill_rect);
            paint::text(
                paint.target,
                &paint.fonts.caption_center,
                &label,
                body,
                [0xff, 0xff, 0xff],
                1.0,
            );
            paint::clip_pop(paint.target);
        }
    }
}

#[cfg(feature = "device-widgets")]
pub fn battery_progress(paint: &mut Paint<'_>, rect: Rect, percent: Option<u8>, charging: bool) {
    let label_w = 44.0;
    let track = Rect::new(
        rect.x,
        rect.y + rect.h * 0.5 - 3.0,
        (rect.w - label_w - 12.0).max(24.0),
        6.0,
    );
    let color = level_color(&paint.palette, percent, charging);
    if percent.is_some() {
        paint::fill(
            paint.target,
            track,
            3.0,
            mix(paint.palette.line, paint.palette.control, 0.4),
            1.0,
        );
    }
    if let Some(value) = percent {
        let w = track.w * (f32::from(value) / 100.0).clamp(0.0, 1.0);
        if w > 0.5 {
            paint::fill(
                paint.target,
                Rect::new(track.x, track.y, w, track.h),
                3.0,
                color,
                1.0,
            );
        }
    }
    if let Some(value) = percent {
        paint::text(
            paint.target,
            &paint.fonts.caption,
            &format!("{value}%"),
            Rect::new(rect.right() - label_w, rect.y, label_w, rect.h),
            color,
            1.0,
        );
    }
}

#[cfg(feature = "device-widgets")]
pub fn device_icon(paint: &mut Paint<'_>, rect: Rect, kind: Glyph, selected: bool) {
    let well = mix(
        paint.palette.card,
        paint.palette.accent,
        if selected { 0.16 } else { 0.0 },
    );
    paint::fill(paint.target, rect, 8.0, well, 1.0);
    paint::stroke(
        paint.target,
        rect,
        8.0,
        if selected {
            paint.palette.accent
        } else {
            paint.palette.line
        },
        1.0,
        1.0,
    );
    let ink = if selected {
        paint.palette.accent
    } else {
        paint.palette.text
    };
    let mark = rect.inset(6.0);
    if !crate::tray_icon::draw(paint.target, kind, mark, ink, 1.0) {
        paint::glyph(paint.target, kind, mark, ink, well);
    }
}

#[cfg(feature = "device-widgets")]
pub fn status_badge(paint: &mut Paint<'_>, rect: Rect, status: StatusKind) {
    let color = match status {
        StatusKind::Online => paint.palette.accent,
        StatusKind::Charging => paint.palette.charge,
        StatusKind::Sleep => paint.palette.warn,
        StatusKind::Offline => paint.palette.muted,
        StatusKind::Missing => paint.palette.bad,
    };
    paint::fill(
        paint.target,
        rect,
        rect.h * 0.5,
        mix(paint.palette.card, color, 0.16),
        1.0,
    );
    paint::stroke(
        paint.target,
        rect,
        rect.h * 0.5,
        mix(paint.palette.line, color, 0.55),
        1.0,
        1.0,
    );
    paint::ellipse(
        paint.target,
        rect.x + 12.0,
        rect.y + rect.h * 0.5,
        3.5,
        3.5,
        color,
        1.0,
    );
    paint::text(
        paint.target,
        &paint.fonts.caption_center,
        status.label(),
        Rect::new(rect.x + 18.0, rect.y, rect.w - 22.0, rect.h),
        paint.palette.text,
        1.0,
    );
}

#[cfg(feature = "device-widgets")]
pub fn connection_status(paint: &mut Paint<'_>, rect: Rect, state: LinkState, pulse: f32) {
    let color = match state {
        LinkState::Connected => paint.palette.charge,
        LinkState::Connecting => paint.palette.accent,
        LinkState::Disconnected => paint.palette.muted,
    };
    let alpha = match state {
        LinkState::Connecting => 0.35 + 0.65 * pulse,
        _ => 1.0,
    };
    paint::fill(paint.target, rect, CONTROL_RADIUS, paint.palette.card, 1.0);
    paint::stroke(
        paint.target,
        rect,
        CONTROL_RADIUS,
        paint.palette.line,
        1.0,
        1.0,
    );
    let cy = rect.y + rect.h * 0.5;
    if matches!(state, LinkState::Disconnected) {
        paint::stroke(
            paint.target,
            Rect::new(rect.x + 10.0, cy - 4.0, 8.0, 8.0),
            4.0,
            color,
            1.0,
            1.25,
        );
    } else {
        paint::ellipse(paint.target, rect.x + 14.0, cy, 4.0, 4.0, color, alpha);
    }
    paint::text(
        paint.target,
        &paint.fonts.body,
        state.label(),
        Rect::new(rect.x + 28.0, rect.y, rect.w - 36.0, rect.h),
        paint.palette.text,
        1.0,
    );
}

#[cfg(feature = "device-widgets")]
pub struct DeviceSample<'a> {
    pub name: &'a str,
    pub kind: Glyph,
    pub percent: Option<u8>,
    pub charging: bool,
    pub status: StatusKind,
    pub selected: bool,
}

#[cfg(feature = "device-widgets")]
pub fn device_card(
    paint: &mut Paint<'_>,
    rect: Rect,
    sample: &DeviceSample<'_>,
    visual: Visual,
    id: Option<u32>,
) {
    let fill_color = if visual.disabled {
        mix(paint.palette.card, paint.palette.bg, 0.4)
    } else {
        press_mix(
            mix(paint.palette.card, paint.palette.card_hover, visual.hover),
            &paint.palette,
            visual,
        )
    };
    if visual.hover > 0.05 && !visual.disabled {
        paint::shadow(paint.target, rect, CARD_RADIUS, &paint.palette);
    }
    paint::fill(paint.target, rect, CARD_RADIUS, fill_color, 1.0);
    let border = mix(
        paint.palette.line,
        paint.palette.accent,
        visual.hover * 0.45 + visual.focus * 0.35,
    );
    if sample.selected {
        paint::stroke(
            paint.target,
            rect,
            CARD_RADIUS,
            paint.palette.accent,
            1.5,
            1.0,
        );
    } else {
        paint::stroke(
            paint.target,
            rect,
            CARD_RADIUS,
            border,
            if visual.disabled { 0.5 } else { 1.0 },
            1.0,
        );
    }
    device_icon(
        paint,
        Rect::new(rect.x + 14.0, rect.y + 16.0, 44.0, 44.0),
        sample.kind,
        visual.hover > 0.5,
    );
    paint::text(
        paint.target,
        &paint.fonts.section,
        sample.name,
        Rect::new(rect.x + 70.0, rect.y + 12.0, rect.w - 84.0, 22.0),
        if visual.disabled {
            paint.palette.muted
        } else {
            paint.palette.text
        },
        1.0,
    );
    status_badge(
        paint,
        Rect::new(rect.x + 70.0, rect.y + 36.0, 72.0, 22.0),
        sample.status,
    );
    if sample.percent.is_some() {
        battery_progress(
            paint,
            Rect::new(rect.x + 14.0, rect.y + rect.h - 28.0, rect.w - 28.0, 18.0),
            sample.percent,
            sample.charging,
        );
    }
    if !visual.disabled {
        paint::focus_ring(
            paint.target,
            rect,
            CARD_RADIUS,
            paint.palette.accent,
            visual.focus,
        );
    }
    paint.hit(id, rect, visual, HotKind::Click);
}

pub(crate) fn card_background(
    target: &windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget,
    rect: Rect,
    palette: &crate::theme::Palette,
) {
    paint::shadow(target, rect, CARD_RADIUS, palette);
    paint::fill(target, rect, CARD_RADIUS, palette.card, 1.0);
    paint::stroke(target, rect, CARD_RADIUS, palette.line, 1.0, 1.0);
}

pub fn card(paint: &mut Paint<'_>, rect: Rect, title: &str, body: &str) {
    card_background(paint.target, rect, &paint.palette);
    paint::text(
        paint.target,
        &paint.fonts.section,
        title,
        Rect::new(rect.x + 16.0, rect.y + 12.0, rect.w - 32.0, 24.0),
        paint.palette.text,
        1.0,
    );
    paint::text(
        paint.target,
        &paint.fonts.body,
        body,
        Rect::new(rect.x + 16.0, rect.y + 40.0, rect.w - 32.0, rect.h - 52.0),
        paint.palette.muted,
        1.0,
    );
}
