//! Control widgets: buttons, switches, checks, sliders and their row composites.
#[cfg(feature = "device-widgets")]
use super::text::muted;
use super::text::{body_text, setting_row};
use super::Paint;
use crate::geom::{mix, Rect};
use crate::interact::{CheckMark, Glyph, HotKind, Role, Visual};
use crate::paint;
use crate::theme::{Palette, CONTROL_RADIUS};

fn alpha_of(visual: Visual) -> f32 {
    if visual.disabled {
        0.45
    } else {
        1.0
    }
}

pub(crate) fn press_mix(color: [u8; 3], palette: &Palette, visual: Visual) -> [u8; 3] {
    mix(color, palette.bg, visual.press * 0.25)
}

/// Equal-width border by construction: fill frame color, then inset-fill the inner color.
#[allow(clippy::too_many_arguments)]
pub fn frame(
    paint: &mut Paint<'_>,
    rect: Rect,
    radius: f32,
    border: [u8; 3],
    alpha: f32,
    width: f32,
    inner: [u8; 3],
    inner_alpha: f32,
) {
    paint::fill(paint.target, rect, radius, border, alpha);
    paint::fill(
        paint.target,
        rect.inset(width),
        (radius - width).max(0.0),
        inner,
        inner_alpha,
    );
}

/// Flex-like layout container: stacks children along one axis with a gap so
/// callers never accumulate x/y by hand. Push each child's main-axis size
/// (fixed, or measured in a read-only pass), then take `rects()` and draw
pub fn button(
    paint: &mut Paint<'_>,
    rect: Rect,
    label: &str,
    role: Role,
    visual: Visual,
    id: Option<u32>,
) {
    action_button(paint, rect, label, None, role, visual, id);
}

/// Keep the icon and label centred as a unit inside a single hit target.
pub fn action_button(
    paint: &mut Paint<'_>,
    rect: Rect,
    label: &str,
    icon: Option<Glyph>,
    role: Role,
    visual: Visual,
    id: Option<u32>,
) {
    let palette = paint.palette;
    let fill_color = match role {
        Role::Primary => mix(palette.accent, palette.text, visual.hover * 0.12),
        Role::Danger => mix(
            mix(palette.control, palette.bad, 0.14),
            palette.bad,
            visual.hover * 0.12,
        ),
        Role::Subtle => mix(palette.control, palette.control_hover, visual.hover),
    };
    let fill_color = if visual.disabled {
        mix(palette.control, palette.bg, 0.35)
    } else {
        press_mix(fill_color, &palette, visual)
    };
    let ink = if visual.disabled {
        palette.muted
    } else {
        match role {
            Role::Primary => palette.accent_ink,
            Role::Danger => palette.bad,
            Role::Subtle => palette.text,
        }
    };
    if !matches!(role, Role::Primary) {
        let border = if visual.disabled {
            palette.line
        } else if matches!(role, Role::Danger) {
            palette.bad
        } else {
            mix(palette.line, palette.muted, 0.22 + visual.hover * 0.3)
        };
        frame(
            paint,
            rect,
            CONTROL_RADIUS,
            border,
            alpha_of(visual),
            1.0,
            fill_color,
            alpha_of(visual),
        );
    } else {
        paint::fill(
            paint.target,
            rect,
            CONTROL_RADIUS,
            fill_color,
            alpha_of(visual),
        );
    }
    let text = if let Some(icon) = icon {
        let width =
            paint::measure_text(&paint.fonts.control, label, None).map_or(0., |size| size.0);
        let (x, y) = rect.center();
        let left = x - 0.5 * (width + 25.);
        let mark = Rect::new(left, y - 10. + visual.press, 20., 20.);
        paint::glyph(paint.target, icon, mark, ink, fill_color);
        Rect::new(rect.x + 25., rect.y + visual.press, rect.w - 25., rect.h)
    } else {
        rect
    };
    paint::text(
        paint.target,
        &paint.fonts.control,
        label,
        text,
        ink,
        alpha_of(visual),
    );
    if !visual.disabled {
        paint::focus_ring(
            paint.target,
            rect,
            CONTROL_RADIUS,
            palette.accent,
            visual.focus,
        );
    }
    paint.hit(id, rect, visual, HotKind::Click);
}

/// A reorder affordance inside a draggable row. The row owns the hit target.
pub fn drag_handle(paint: &mut Paint<'_>, rect: Rect, visual: Visual) {
    let (x, y) = rect.center();
    let ink = mix(
        paint.palette.muted,
        paint.palette.accent,
        visual.hover.max(visual.press),
    );
    for dy in [-4.0, 0.0, 4.0] {
        paint::fill(
            paint.target,
            Rect::new(x - 7.0, y + dy - 0.9, 14.0, 1.8),
            0.9,
            ink,
            1.0,
        );
    }
}

/// Round theme sample with an explicit check, independent of hue.
pub fn color_choice(
    paint: &mut Paint<'_>,
    rect: Rect,
    visual: Visual,
    color: [u8; 3],
    selected: bool,
) {
    let (x, y) = rect.center();
    let r = rect.w.min(rect.h) * 0.36 + visual.hover * 1.5 - visual.press;
    if selected {
        paint::ellipse(paint.target, x, y, r + 3.5, r + 3.5, color, 1.);
        paint::ellipse(paint.target, x, y, r + 2., r + 2., paint.palette.card, 1.);
    }
    paint::ellipse(paint.target, x, y, r, r, color, 1.);
    if selected {
        let ink = crate::geom::ink_on(color);
        paint::line(paint.target, x - 6., y, x - 1.5, y + 4.5, ink, 1., 2.2);
        paint::line(paint.target, x - 2.5, y + 4.5, x + 6., y - 4., ink, 1., 2.2);
    }
}

/// The preview stays clickable even while a hex field contains partial input.
pub fn color_picker_button(
    paint: &mut Paint<'_>,
    rect: Rect,
    visual: Visual,
    color: [u8; 3],
    label: &str,
) {
    button(paint, rect, "", Role::Subtle, visual, None);
    let (x, y) = rect.center();
    let r = 10. + visual.hover - visual.press;
    paint::ellipse(
        paint.target,
        x - 17.,
        y,
        r + 1.,
        r + 1.,
        paint.palette.line,
        1.,
    );
    paint::ellipse(paint.target, x - 17., y, r, r, color, 1.);
    paint::text(
        paint.target,
        &paint.fonts.control,
        label,
        Rect::new(rect.x + 28., rect.y, rect.w - 28., rect.h),
        paint.palette.text,
        1.,
    );
}

fn fluent_mark(glyph: Glyph) -> Option<&'static str> {
    match glyph {
        Glyph::Add => Some("\u{E710}"),
        Glyph::Refresh => Some("\u{E72C}"),
        Glyph::Close => Some("\u{E711}"),
        Glyph::More => Some("\u{E712}"),
        _ => None,
    }
}

pub fn icon_button(
    paint: &mut Paint<'_>,
    rect: Rect,
    glyph: Glyph,
    visual: Visual,
    id: Option<u32>,
) {
    let palette = paint.palette;
    let fill_color = if visual.disabled {
        mix(palette.control, palette.bg, 0.4)
    } else {
        press_mix(
            mix(palette.control, palette.control_hover, visual.hover),
            &palette,
            visual,
        )
    };
    let ink = if visual.disabled {
        palette.muted
    } else {
        palette.text
    };
    frame(
        paint,
        rect,
        CONTROL_RADIUS,
        mix(palette.line, palette.muted, 0.2 + visual.hover * 0.35),
        alpha_of(visual),
        1.0,
        fill_color,
        alpha_of(visual),
    );
    if let Some(mark) = fluent_mark(glyph) {
        paint::text(
            paint.target,
            &paint.fonts.icon,
            mark,
            rect,
            ink,
            alpha_of(visual),
        );
    } else {
        paint::glyph(paint.target, glyph, rect.inset(6.0), ink, fill_color);
    }
    if !visual.disabled {
        paint::focus_ring(
            paint.target,
            rect,
            CONTROL_RADIUS,
            palette.accent,
            visual.focus,
        );
    }
    paint.hit(id, rect, visual, HotKind::Click);
}

/// Switch with a text label laid out to its left inside `rect`.
pub fn switch_label(
    paint: &mut Paint<'_>,
    rect: Rect,
    knob: f32,
    visual: Visual,
    id: Option<u32>,
    label: &str,
) {
    // Pill track, same aspect as widgets::switch samples (56x30, 44x24);
    // track_w = rect.h used to force a circular track.
    let track_w = rect.h * 1.8;
    let track = Rect::new(rect.right() - track_w, rect.y, track_w, rect.h);
    if !label.is_empty() {
        let text = Rect::new(rect.x, rect.y, (rect.w - track_w - 12.0).max(0.0), rect.h);
        let ink = if visual.disabled {
            paint.palette.muted
        } else {
            paint.palette.text
        };
        paint::text(
            paint.target,
            &paint.fonts.body,
            label,
            text,
            ink,
            alpha_of(visual),
        );
    }
    switch(paint, track, knob, visual, id);
}

/// knob is 0..1, already eased by AnimationManager.
pub fn switch(paint: &mut Paint<'_>, rect: Rect, knob: f32, visual: Visual, id: Option<u32>) {
    let palette = paint.palette;
    let knob = knob.clamp(0.0, 1.0);
    let track = mix(palette.control, palette.accent, knob);
    let track = if visual.disabled {
        mix(palette.control, palette.bg, 0.25)
    } else {
        mix(track, palette.control_hover, visual.hover * 0.2)
    };
    let radius = rect.h * 0.5;
    paint::fill(paint.target, rect, radius, track, alpha_of(visual));
    paint::stroke(
        paint.target,
        rect,
        radius,
        mix(palette.line, palette.accent, knob),
        alpha_of(visual),
        1.0,
    );
    let dot = rect.h * 0.5 - 3.0;
    let cx = rect.x + rect.h * 0.5 + knob * (rect.w - rect.h);
    let cy = rect.y + rect.h * 0.5;
    paint::ellipse(
        paint.target,
        cx,
        cy + 0.6,
        dot + 0.8,
        dot + 0.8,
        [0, 0, 0],
        0.10 * alpha_of(visual),
    );
    paint::ellipse(
        paint.target,
        cx,
        cy,
        dot,
        dot,
        [0xff, 0xff, 0xff],
        alpha_of(visual),
    );
    if !visual.disabled {
        paint::focus_ring(paint.target, rect, radius, palette.accent, visual.focus);
    }
    paint.hit(id, rect, visual, HotKind::Click);
}

pub fn checkbox(
    paint: &mut Paint<'_>,
    rect: Rect,
    mark: CheckMark,
    amount: f32,
    label: &str,
    visual: Visual,
    id: Option<u32>,
) {
    let palette = paint.palette;
    let square = Rect::new(rect.x, rect.y + (rect.h - 18.0) * 0.5, 18.0, 18.0);
    let on = amount.clamp(0.0, 1.0);
    let rest = mix(palette.control, palette.control_hover, visual.hover);
    let lit = press_mix(
        mix(palette.accent, palette.text, visual.hover * 0.08),
        &palette,
        visual,
    );
    let fill_color = if visual.disabled {
        mix(palette.control, palette.bg, 0.3)
    } else if matches!(mark, CheckMark::Mixed) {
        lit
    } else {
        mix(rest, lit, on)
    };
    paint::fill(paint.target, square, 4.0, fill_color, alpha_of(visual));
    let border = if visual.disabled {
        palette.line
    } else if matches!(mark, CheckMark::Mixed) {
        palette.accent
    } else {
        mix(
            mix(palette.line, palette.muted, 0.35 + visual.hover * 0.3),
            palette.accent,
            on,
        )
    };
    paint::stroke(paint.target, square, 4.0, border, alpha_of(visual), 1.0);
    let ink = if visual.disabled {
        palette.muted
    } else {
        palette.accent_ink
    };
    if matches!(mark, CheckMark::Mixed) {
        paint::fill(
            paint.target,
            Rect::new(square.x + 4.0, square.y + 8.0, 10.0, 2.0),
            1.0,
            ink,
            alpha_of(visual),
        );
    } else if on > 0.02 {
        paint::line(
            paint.target,
            square.x + 4.0,
            square.y + 9.0,
            square.x + 7.5,
            square.y + 12.5,
            ink,
            on * alpha_of(visual),
            1.8,
        );
        paint::line(
            paint.target,
            square.x + 7.5,
            square.y + 12.5,
            square.x + 14.0,
            square.y + 5.5,
            ink,
            on * alpha_of(visual),
            1.8,
        );
    }
    let text_rect = Rect::new(
        square.right() + 8.0,
        rect.y,
        (rect.w - 26.0).max(0.0),
        rect.h,
    );
    let text_ink = if visual.disabled {
        palette.muted
    } else {
        palette.text
    };
    paint::text(
        paint.target,
        &paint.fonts.body,
        label,
        text_rect,
        text_ink,
        alpha_of(visual),
    );
    if !visual.disabled {
        paint::focus_ring(paint.target, square, 4.0, palette.accent, visual.focus);
    }
    paint.hit(id, rect, visual, HotKind::Click);
}

pub fn radio(
    paint: &mut Paint<'_>,
    rect: Rect,
    amount: f32,
    label: &str,
    visual: Visual,
    id: Option<u32>,
) {
    let palette = paint.palette;
    let size = 18.0;
    let circle = Rect::new(rect.x, rect.y + (rect.h - size) * 0.5, size, size);
    let (cx, cy) = circle.center();
    let on = amount.clamp(0.0, 1.0);
    let rest = mix(palette.control, palette.control_hover, visual.hover);
    let lit = press_mix(
        mix(palette.accent, palette.text, visual.hover * 0.08),
        &palette,
        visual,
    );
    let fill_color = if visual.disabled {
        mix(palette.control, palette.bg, 0.3)
    } else {
        mix(rest, lit, on)
    };
    let alpha = alpha_of(visual);
    paint::fill(paint.target, circle, size * 0.5, fill_color, alpha);
    let border = if visual.disabled {
        palette.line
    } else {
        mix(
            mix(palette.line, palette.muted, 0.35 + visual.hover * 0.3),
            palette.accent,
            on,
        )
    };
    paint::stroke(paint.target, circle, size * 0.5, border, alpha, 1.0);
    if on > 0.02 {
        let dot_r = 4.2 * on;
        let ink = if visual.disabled {
            palette.muted
        } else {
            palette.accent_ink
        };
        paint::ellipse(paint.target, cx, cy, dot_r, dot_r, ink, on * alpha);
    }
    let text_rect = Rect::new(
        circle.right() + 8.0,
        rect.y,
        (rect.w - 26.0).max(0.0),
        rect.h,
    );
    let text_ink = if visual.disabled {
        palette.muted
    } else {
        palette.text
    };
    paint::text(
        paint.target,
        &paint.fonts.body,
        label,
        text_rect,
        text_ink,
        alpha,
    );
    if !visual.disabled {
        paint::focus_ring(
            paint.target,
            circle,
            size * 0.5,
            palette.accent,
            visual.focus,
        );
    }
    paint.hit(id, rect, visual, HotKind::Click);
}

pub fn slider(paint: &mut Paint<'_>, rect: Rect, value: f32, visual: Visual, id: Option<u32>) {
    let palette = paint.palette;
    let value = value.clamp(0.0, 1.0);
    let track = Rect::new(
        rect.x + 8.0,
        rect.y + rect.h * 0.5 - 2.0,
        (rect.w - 16.0).max(8.0),
        4.0,
    );
    let fill_w = track.w * value;
    paint::fill(paint.target, track, 2.0, palette.line, alpha_of(visual));
    if fill_w > 0.5 {
        paint::fill(
            paint.target,
            Rect::new(track.x, track.y, fill_w, track.h),
            2.0,
            if visual.disabled {
                palette.muted
            } else {
                palette.accent
            },
            alpha_of(visual),
        );
    }
    let cx = track.x + fill_w;
    let cy = rect.y + rect.h * 0.5;
    let radius = 7.0 + visual.hover;
    paint::ellipse(
        paint.target,
        cx,
        cy + 1.0,
        radius + 1.0,
        radius + 1.0,
        palette.shadow,
        0.12 * alpha_of(visual),
    );
    paint::ellipse(
        paint.target,
        cx,
        cy,
        radius,
        radius,
        [0xff, 0xff, 0xff],
        alpha_of(visual),
    );
    paint::stroke(
        paint.target,
        Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
        radius,
        if visual.disabled {
            palette.line
        } else {
            mix(palette.line, palette.accent, 0.35)
        },
        alpha_of(visual),
        1.0,
    );
    if !visual.disabled {
        paint::focus_ring(
            paint.target,
            Rect::new(
                cx - radius - 1.0,
                cy - radius - 1.0,
                radius * 2.0 + 2.0,
                radius * 2.0 + 2.0,
            ),
            radius + 1.0,
            palette.accent,
            visual.focus,
        );
    }
    paint.hit(id, rect, visual, HotKind::Slider);
}

/// Map a pointer x into 0..1 for a slider hit rect.
pub fn slider_value_at(rect: Rect, x: f32) -> f32 {
    let pad = 8.0;
    ((x - rect.x - pad) / (rect.w - pad * 2.0).max(1.0)).clamp(0.0, 1.0)
}

/// Slider over an explicit numeric range; `value` is drawn as given.
pub fn slider_span(
    paint: &mut Paint<'_>,
    rect: Rect,
    value: f32,
    min: f32,
    max: f32,
    visual: Visual,
    id: Option<u32>,
) {
    let span = (max - min).abs().max(f32::EPSILON);
    let norm = ((value - min) / span).clamp(0.0, 1.0);
    slider(paint, rect, norm, visual, id);
}

/// Map a pointer x into `min..max`, snapped to `step`.
pub fn slider_span_value_at(rect: Rect, x: f32, min: f32, max: f32, step: f32) -> f32 {
    let span = (max - min).abs().max(f32::EPSILON);
    let raw = min + slider_value_at(rect, x) * span;
    if step <= 0.0 {
        return raw.clamp(min, max);
    }
    ((raw / step).round() * step).clamp(min, max)
}
pub fn toggle(
    paint: &mut Paint<'_>,
    rect: Rect,
    label: &str,
    knob: f32,
    visual: Visual,
    id: Option<u32>,
) {
    let label_w = crate::paint::text_prefix_width(label, label.chars().count());
    body_text(
        paint,
        Rect::new(rect.x, rect.y + (rect.h - 24.0) / 2.0, label_w, 24.0),
        label,
    );
    switch(
        paint,
        Rect::new(rect.x + label_w + 10.0, rect.y, 56.0, rect.h),
        knob,
        visual,
        id,
    );
}

/// Icon picker row: caption title, glyph buttons, pick button. The preview
/// well stays with the host (it may load a custom image file).
#[cfg(feature = "device-widgets")]
#[allow(clippy::too_many_arguments)]
pub fn icon_row(
    paint: &mut Paint<'_>,
    rect: Rect,
    title: &str,
    kinds: &[(&str, &str)],
    selected: &str,
    visual: impl Fn(u32) -> Visual,
    base: u32,
    pick: u32,
) {
    muted(paint, Rect::new(rect.x, rect.y, rect.w, 18.0), title);
    let row = rect.y + 20.0;
    for (offset, kind) in kinds.iter().enumerate() {
        let id = base + offset as u32;
        let role = if selected == kind.0 {
            Role::Primary
        } else {
            Role::Subtle
        };
        button(
            paint,
            Rect::new(rect.x + offset as f32 * 68.0, row, 62.0, 32.0),
            kind.1,
            role,
            visual(id),
            Some(id),
        );
    }
    button(
        paint,
        Rect::new(rect.x + 348.0, row, 84.0, 32.0),
        "Browse",
        Role::Subtle,
        visual(pick),
        Some(pick),
    );
}

/// setting_row with a trailing pill switch: the standard settings list item.
pub fn setting_switch_row(
    paint: &mut Paint<'_>,
    rect: Rect,
    title: &str,
    hint: &str,
    knob: f32,
    visual: Visual,
    id: Option<u32>,
) {
    setting_row(
        paint,
        Rect::new(rect.x, rect.y, rect.w - 76.0, rect.h),
        title,
        hint,
    );
    switch(
        paint,
        Rect::new(
            rect.right() - 56.0,
            rect.y + (rect.h - 30.0) / 2.0,
            56.0,
            30.0,
        ),
        knob,
        visual,
        id,
    );
}
