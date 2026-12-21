//! Text widgets and caret helpers: fields, areas and the type hierarchy.
use super::controls::frame;
use super::Paint;
use crate::geom::{mix, Rect};
use crate::interact::{HotKind, Visual};
use crate::paint;
use crate::theme::CONTROL_RADIUS;

pub fn caret_index(value: &str, rect: Rect, x: f32) -> usize {
    let rel = (x - rect.x - 12.0).max(0.0);
    crate::paint::text_hit_index(value, rel).unwrap_or(value.chars().count())
}

fn caret_x(value: &str, index: usize) -> f32 {
    crate::paint::text_prefix_width(value, index)
}

pub fn text_field(
    paint: &mut Paint<'_>,
    rect: Rect,
    value: &str,
    placeholder: &str,
    caret: Option<usize>,
    visual: Visual,
    id: Option<u32>,
) {
    let editing = caret.is_some();
    let bounds = paint::field_bounds(paint.target, rect);
    let border = if visual.focus > 0.05 {
        paint.palette.accent
    } else if editing {
        mix(paint.palette.line, paint.palette.accent, 0.55)
    } else {
        mix(
            paint.palette.line,
            paint.palette.muted,
            0.15 + visual.hover * 0.25,
        )
    };
    frame(
        paint,
        bounds,
        CONTROL_RADIUS,
        border,
        1.0,
        1.0,
        paint.palette.control,
        1.0,
    );
    let text_rect = Rect::new(rect.x + 12.0, rect.y, (rect.w - 20.0).max(8.0), rect.h);
    paint::clip_push(paint.target, rect.inset(8.0));
    if value.is_empty() && !editing {
        paint::text(
            paint.target,
            &paint.fonts.body,
            placeholder,
            text_rect,
            paint.palette.muted,
            1.0,
        );
    } else {
        paint::text(
            paint.target,
            &paint.fonts.body,
            value,
            text_rect,
            paint.palette.text,
            1.0,
        );
        if let Some(index) = caret {
            let x = text_rect.x + caret_x(value, index);
            paint::line(
                paint.target,
                x,
                rect.y + 8.0,
                x,
                rect.bottom() - 8.0,
                paint.palette.accent,
                1.0,
                1.25,
            );
        }
    }
    paint::clip_pop(paint.target);
    if visual.focus > 0.01 {
        paint::focus_ring(
            paint.target,
            bounds,
            CONTROL_RADIUS,
            paint.palette.accent,
            visual.focus,
        );
    }
    paint.hit(id, rect, visual, HotKind::Click);
}

/// Multiline field. Background follows the theme. `caret` is None when read-only.
pub fn text_area(
    paint: &mut Paint<'_>,
    rect: Rect,
    value: &str,
    scroll: f32,
    caret: Option<usize>,
    visual: Visual,
    id: Option<u32>,
) -> f32 {
    let mut edit = crate::text_edit::TextEdit::at(caret.unwrap_or(0), scroll);
    crate::text_edit::text_area(
        paint,
        rect,
        value,
        "",
        &mut edit,
        caret.is_some(),
        visual,
        id,
    )
}

pub fn section_title(paint: &mut Paint<'_>, rect: Rect, title: &str, hint: &str) {
    paint::fill(
        paint.target,
        Rect::new(rect.x, rect.y + 6.0, 3.0, 16.0),
        1.5,
        paint.palette.accent,
        1.0,
    );
    paint::text(
        paint.target,
        &paint.fonts.title,
        title,
        Rect::new(rect.x + 12.0, rect.y, 240.0, rect.h),
        paint.palette.text,
        1.0,
    );
    paint::text(
        paint.target,
        &paint.fonts.caption,
        hint,
        Rect::new(rect.x + 250.0, rect.y, (rect.w - 250.0).max(80.0), rect.h),
        paint.palette.muted,
        1.0,
    );
}

pub fn caption(paint: &mut Paint<'_>, rect: Rect, label: &str) {
    paint::text(
        paint.target,
        &paint.fonts.caption_center,
        label,
        rect,
        paint.palette.muted,
        1.0,
    );
}

pub fn body_text(paint: &mut Paint<'_>, rect: Rect, label: &str) {
    paint::text(
        paint.target,
        &paint.fonts.body,
        label,
        rect,
        paint.palette.text,
        1.0,
    );
}

pub fn heading(paint: &mut Paint<'_>, rect: Rect, label: &str) {
    paint::text(
        paint.target,
        &paint.fonts.section,
        label,
        rect,
        paint.palette.text,
        1.0,
    );
}

pub fn body_muted(paint: &mut Paint<'_>, rect: Rect, label: &str) {
    paint::text(
        paint.target,
        &paint.fonts.body,
        label,
        rect,
        paint.palette.muted,
        1.0,
    );
}

pub fn muted(paint: &mut Paint<'_>, rect: Rect, label: &str) {
    paint::text(
        paint.target,
        &paint.fonts.caption,
        label,
        rect,
        paint.palette.muted,
        1.0,
    );
}

/// Append a theme-coloured hint after a left-aligned caption.
pub fn accent_suffix(paint: &mut Paint<'_>, rect: Rect, caption: &str, hint: &str) {
    let font = &paint.fonts.caption;
    if let Some((width, _)) = paint::measure_text(font, caption, None) {
        let offset = width.ceil() + 10.0;
        if offset < rect.w {
            let tail = Rect::new(rect.x + offset, rect.y, rect.w - offset, rect.h);
            let ink = paint.palette.tinted_text(paint.palette.accent);
            paint::text(paint.target, font, hint, tail, ink, 1.0);
        }
    }
}

/// A settings row: title on the first line, optional hint below it. Controls
/// go to the right of `rect`; the row itself only paints the text.
pub fn setting_row(paint: &mut Paint<'_>, rect: Rect, title: &str, hint: &str) {
    body_text(paint, Rect::new(rect.x, rect.y, rect.w, 24.0), title);
    if !hint.is_empty() {
        muted(paint, Rect::new(rect.x, rect.y + 26.0, rect.w, 22.0), hint);
    }
}

/// Label beside a pill switch: the connect page's inline toggles.
pub const VK_LEFT: u16 = 0x25;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_HOME: u16 = 0x24;

/// Move a caret index by a virtual-key code: Left steps back one, Right steps
/// forward one, Home jumps to 0, any other key jumps to the end.
pub fn caret_step(index: usize, len: usize, vk: u16) -> usize {
    match vk {
        VK_LEFT => index.saturating_sub(1),
        VK_RIGHT => index.saturating_add(1).min(len),
        VK_HOME => 0,
        _ => len,
    }
}

/// Insert `ch` at the caret and return the new caret index (one past `ch`).
pub fn caret_insert(text: &mut String, caret: usize, ch: char) -> usize {
    let index = caret.min(text.chars().count());
    let byte: usize = text.chars().take(index).map(char::len_utf8).sum();
    text.insert(byte, ch);
    index + 1
}

/// Delete the character before the caret and return the new caret index.
pub fn caret_backspace(text: &mut String, caret: usize) -> usize {
    if caret == 0 {
        return 0;
    }
    let index = caret.min(text.chars().count());
    let end: usize = text.chars().take(index).map(char::len_utf8).sum();
    let start: usize = text.chars().take(index - 1).map(char::len_utf8).sum();
    text.replace_range(start..end, "");
    index - 1
}
