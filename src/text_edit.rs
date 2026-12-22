//! Multiline editable text area state and painting.
//!
//! `TextEdit` owns the caret, selection anchor, selection range and scroll
//! offset of one text area. The application owns the string; every edit goes
//! through these methods so the caret and selection stay consistent. Layout
//! (caret position, hit testing) still comes from the shared DirectWrite
//! layout in `paint`.

use crate::clipboard;
use crate::geom::{mix, Rect};
use crate::interact::{HotKind, Visual};
use crate::paint;
use crate::theme::CONTROL_RADIUS;
use crate::widgets::{self, Paint};

/// Caret, selection and viewport state for one multiline text area.
#[derive(Clone, Debug)]
pub struct TextEdit {
    caret: usize,
    anchor: usize,
    selection: Option<(usize, usize)>,
    scroll: f32,
    bounds: Rect,
}

impl Default for TextEdit {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEdit {
    pub const fn new() -> Self {
        Self {
            caret: 0,
            anchor: 0,
            selection: None,
            scroll: 0.0,
            bounds: Rect::new(0.0, 0.0, 0.0, 0.0),
        }
    }

    pub(crate) fn at(caret: usize, scroll: f32) -> Self {
        Self {
            caret,
            anchor: caret,
            scroll,
            ..Self::new()
        }
    }

    /// Put the caret at the end of the text and clear the selection.
    pub fn reset(&mut self, text: &str) {
        let len = text.chars().count();
        self.caret = len;
        self.anchor = len;
        self.selection = None;
        self.scroll = 0.0;
    }

    /// Forget the painted bounds so pointer input no longer reaches the area.
    pub fn hide(&mut self) {
        self.bounds = Rect::new(0.0, 0.0, 0.0, 0.0);
    }

    pub const fn bounds(&self) -> Rect {
        self.bounds
    }

    pub const fn caret(&self) -> usize {
        self.caret
    }

    pub const fn selection(&self) -> Option<(usize, usize)> {
        self.selection
    }

    #[cfg(feature = "text-area")]
    /// Build a disposable composition view; the committed selection, caret and
    /// scroll remain intact so cancellation never edits the underlying text.
    pub(crate) fn preedit_preview(
        &self,
        value: &str,
        incoming: &str,
        cursor: usize,
    ) -> (String, Self, std::ops::Range<usize>) {
        let mut preview = self.clone();
        preview.sync(value.chars().count());
        let start = preview.selection.map_or(preview.caret, |(a, _)| a);
        let mut text = value.to_owned();
        preview.insert_text(&mut text, incoming);
        let end = preview.caret;
        preview.caret = start + cursor.min(end.saturating_sub(start));
        preview.anchor = preview.caret;
        preview.reveal(&text);
        (text, preview, start..end)
    }

    #[cfg(feature = "text-area")]
    pub(crate) fn set_bounds(&mut self, bounds: Rect) {
        self.bounds = bounds;
    }

    pub const fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Caret index to hand to painting, or `None` while the field is not focused.
    pub const fn caret_for(&self, focused: bool) -> Option<usize> {
        if focused {
            Some(self.caret)
        } else {
            None
        }
    }

    /// Caret rect in window client coordinates (DIP), clamped to the visible
    /// interior. `None` before the first paint laid the area out.
    pub fn caret_rect(&self, text: &str) -> Option<Rect> {
        if self.bounds.w <= 0.0 || self.bounds.h <= 0.0 {
            return None;
        }
        let inner = self.bounds.inset(10.0);
        let width = (self.bounds.w - 20.0).max(8.0);
        let (x, y) = paint::area_caret(text, width, self.caret);
        let top = (inner.y - self.scroll + y).clamp(inner.y, (inner.bottom() - 22.0).max(inner.y));
        Some(Rect::new(inner.x + x, top, 1.5, 22.0))
    }

    fn sync(&mut self, len: usize) {
        self.caret = self.caret.min(len);
        self.anchor = self.anchor.min(len);
        self.selection = match self.selection {
            Some((a, b)) => {
                let a = a.min(len);
                let b = b.min(len);
                if b > a {
                    Some((a, b))
                } else {
                    None
                }
            }
            None => None,
        };
    }

    /// Drop the current selection without touching the text.
    pub fn clear_selection(&mut self) {
        self.selection = None;
        self.anchor = self.caret;
    }

    /// The selected text, normalized to char indices, if any characters are selected.
    pub fn selected_text(&self, text: &str) -> Option<String> {
        let (a, b) = self.selection?;
        if b <= a {
            return None;
        }
        let selected: String = text.chars().skip(a).take(b.saturating_sub(a)).collect();
        if selected.is_empty() {
            None
        } else {
            Some(selected)
        }
    }

    /// Select every character and leave the caret at the end.
    pub fn select_all(&mut self, text: &str) {
        let len = text.chars().count();
        self.caret = len;
        self.anchor = 0;
        self.selection = if len > 0 { Some((0, len)) } else { None };
        self.reveal(text);
    }

    fn hit(&self, text: &str, x: f32, y: f32) -> usize {
        let width = (self.bounds.w - 20.0).max(8.0);
        let local_x = x - self.bounds.x - 10.0;
        let local_y = y - self.bounds.y - 10.0 + self.scroll;
        paint::area_hit(text, width, local_x, local_y)
    }

    /// Pointer pressed inside the area: place the caret and start a new anchor.
    pub fn click(&mut self, text: &str, x: f32, y: f32) {
        self.sync(text.chars().count());
        let caret = self.hit(text, x, y).min(text.chars().count());
        self.caret = caret;
        self.anchor = caret;
        self.selection = None;
        self.reveal(text);
    }

    /// Pointer dragged while the press started in the area: extend the selection
    /// from the anchor to the hit position. Returns false outside the area.
    pub fn drag(&mut self, text: &str, x: f32, y: f32) -> bool {
        if self.bounds.w <= 0.0 || self.bounds.h <= 0.0 || !self.bounds.contains(x, y) {
            return false;
        }
        let len = text.chars().count();
        self.sync(len);
        let caret = self.hit(text, x, y).min(len);
        self.caret = caret;
        self.selection = if self.anchor == caret {
            None
        } else {
            Some((self.anchor.min(caret), self.anchor.max(caret)))
        };
        self.reveal(text);
        true
    }

    /// Scroll the minimum needed to keep the caret line inside the area.
    pub fn reveal(&mut self, text: &str) {
        let view = (self.bounds.h - 20.0).max(20.0);
        let width = (self.bounds.w - 20.0).max(8.0);
        let (_x, y) = paint::area_caret(text, width, self.caret);
        let max = (paint::area_height(text, width) - view).max(0.0);
        if y < self.scroll {
            self.scroll = y;
        } else if y + 20.0 > self.scroll + view {
            self.scroll = y + 20.0 - view;
        }
        self.scroll = self.scroll.clamp(0.0, max);
    }

    /// Mouse wheel while the pointer is over the area. Returns false when the
    /// pointer is elsewhere so the caller can scroll its page instead.
    pub fn wheel(&mut self, text: &str, x: f32, y: f32, delta: i32) -> bool {
        if !self.bounds.contains(x, y) {
            return false;
        }
        if delta == 0 {
            return true;
        }
        let step = if delta > 0 { -48.0 } else { 48.0 };
        let width = (self.bounds.w - 20.0).max(8.0);
        let view = (self.bounds.h - 20.0).max(0.0);
        let max = (paint::area_height(text, width) - view).max(0.0);
        self.scroll = (self.scroll + step).clamp(0.0, max);
        true
    }

    /// Remove the selected characters, if any. Returns true when it deleted a range.
    fn delete_selection(&mut self, text: &mut String) -> bool {
        let Some((a, b)) = self.selection.take() else {
            return false;
        };
        let len = text.chars().count();
        let a = a.min(len);
        let b = b.min(len);
        if b <= a {
            self.caret = a;
            self.anchor = a;
            return false;
        }
        let mut out = String::with_capacity(text.len().saturating_sub(b - a));
        for (index, ch) in text.chars().enumerate() {
            if index < a || index >= b {
                out.push(ch);
            }
        }
        *text = out;
        self.caret = a;
        self.anchor = a;
        true
    }

    /// Insert one typed character, replacing the selection first.
    pub fn insert(&mut self, text: &mut String, ch: char) {
        self.delete_selection(text);
        self.caret = widgets::caret_insert(text, self.caret, ch);
        self.anchor = self.caret;
        self.reveal(text);
    }

    /// Insert already-read text (line breaks kept, carriage returns dropped),
    /// replacing the selection first.
    pub fn insert_text(&mut self, text: &mut String, incoming: &str) {
        self.delete_selection(text);
        for ch in incoming.chars() {
            if ch == '\r' {
                continue;
            }
            self.caret = widgets::caret_insert(text, self.caret, ch);
        }
        self.anchor = self.caret;
        self.reveal(text);
    }

    /// Backspace: remove the selection, or the character before the caret.
    pub fn backspace(&mut self, text: &mut String) {
        if !self.delete_selection(text) {
            self.caret = widgets::caret_backspace(text, self.caret);
            self.anchor = self.caret;
        }
        self.reveal(text);
    }

    /// Paste clipboard text, replacing the selection. Empty or unavailable
    /// clipboards leave the text and selection untouched.
    pub fn paste(&mut self, text: &mut String) {
        let Some(incoming) = clipboard::text() else {
            return;
        };
        self.insert_text(text, &incoming);
    }

    /// Handle editing keys while the area has focus: arrows, Home/End,
    /// Backspace, Ctrl+A, Ctrl+C and Ctrl+V. Returns true when consumed.
    pub fn key(&mut self, text: &mut String, vk: u16, shift: bool, ctrl: bool) -> bool {
        if matches!(vk, 0x25 | 0x27 | 0x24 | 0x23) {
            let len = text.chars().count();
            self.sync(len);
            let target = widgets::caret_step(self.caret, len, vk);
            if shift {
                if self.selection.is_none() {
                    self.anchor = self.caret;
                }
                self.caret = target;
                self.selection = if self.anchor == target {
                    None
                } else {
                    Some((self.anchor.min(target), self.anchor.max(target)))
                };
            } else {
                self.caret = target;
                self.anchor = target;
                self.selection = None;
            }
            self.reveal(text);
            return true;
        }
        if ctrl && vk == 0x41 {
            self.select_all(text);
            return true;
        }
        if ctrl && vk == 0x43 {
            if let Some(selected) = self.selected_text(text) {
                let _copied = clipboard::copy(&selected);
            }
            return true;
        }
        if ctrl && vk == 0x56 {
            self.paste(text);
            return true;
        }
        if vk == 0x08 {
            self.backspace(text);
            return true;
        }
        false
    }
}

/// Paint an editable multiline text area and record its bounds on `edit`.
///
/// Draws the frame, the selection highlight under the text, the wrapped text,
/// the caret while `focused`, the scrollbar when the content is taller than
/// the area, and the focus ring. `placeholder` is drawn inside the box while
/// the value is empty and the area is unfocused; it is never stored text.
/// Returns the full content height.
// Eight args: paint/rect/value/placeholder/edit/focused/visual/id — the
// placeholder is a draw-time hint, keeping it inline avoids a wrapper struct.
#[allow(clippy::too_many_arguments)]
pub fn text_area(
    paint: &mut Paint<'_>,
    rect: Rect,
    value: &str,
    placeholder: &str,
    edit: &mut TextEdit,
    focused: bool,
    visual: Visual,
    id: Option<u32>,
) -> f32 {
    edit.bounds = rect;
    let bounds = paint::field_bounds(paint.target, rect);
    let radius = CONTROL_RADIUS;
    widgets::frame(
        paint,
        bounds,
        radius,
        mix(paint.palette.line, paint.palette.accent, visual.focus),
        1.0,
        1.0,
        paint.palette.control,
        1.0,
    );
    let inner = rect.inset(10.0);
    let content = paint::area_height(value, inner.w);
    let max_scroll = (content - inner.h).max(0.0);
    edit.scroll = edit.scroll.clamp(0.0, max_scroll);
    edit.sync(value.chars().count());
    paint::clip_push(paint.target, inner);
    if let Some((a, b)) = edit.selection {
        paint::area_selection(
            paint.target,
            value,
            inner,
            edit.scroll,
            a..b,
            paint.palette.accent,
        );
    }
    if !placeholder.is_empty() && value.is_empty() && !focused {
        paint::text(
            paint.target,
            &paint.fonts.body,
            placeholder,
            Rect::new(inner.x, inner.y - edit.scroll, inner.w, 22.0),
            paint.palette.muted,
            1.0,
        );
    }
    paint::draw_area(
        paint.target,
        value,
        inner.x,
        inner.y - edit.scroll,
        inner.w,
        paint.palette.text,
        1.0,
    );
    if focused {
        let (x, y) = paint::area_caret(value, inner.w, edit.caret);
        let caret_y = inner.y - edit.scroll + y;
        if caret_y + 22.0 > inner.y && caret_y < inner.bottom() {
            paint::fill(
                paint.target,
                Rect::new(inner.x + x, caret_y, 1.5, 22.0),
                0.0,
                paint.palette.accent,
                1.0,
            );
        }
    }
    paint::clip_pop(paint.target);
    if content > inner.h + 1.0 && rect.h > 12.0 {
        let track = Rect::new(rect.right() - 8.0, rect.y + 6.0, 4.0, rect.h - 12.0);
        paint::fill(paint.target, track, 2.0, paint.palette.line, 0.7);
        let thumb_h = (track.h * inner.h / content).clamp(18.0_f32.min(track.h), track.h);
        let span = (content - inner.h).max(1.0);
        let thumb_y = track.y + (track.h - thumb_h) * (edit.scroll / span).clamp(0.0, 1.0);
        paint::fill(
            paint.target,
            Rect::new(track.x, thumb_y, track.w, thumb_h),
            2.0,
            paint.palette.muted,
            0.9,
        );
    }
    paint::focus_ring(
        paint.target,
        bounds,
        radius,
        paint.palette.accent,
        visual.focus,
    );
    paint.hit(id, rect, visual, HotKind::Click);
    content
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "text-area")]
    #[test]
    fn multiline_preedit_preserves_committed_selection_and_cursor() {
        let text = "第一行\n🦀中文末尾";
        let mut edit = TextEdit::new();
        edit.reset(text);
        let mut source = text.to_owned();
        edit.key(&mut source, 0x25, true, false);
        edit.key(&mut source, 0x25, true, false);
        let caret = edit.caret();
        let selection = edit.selection();
        let scroll = edit.scroll();
        let (preview, transient, range) = edit.preedit_preview(text, "nan'k", 3);
        assert_eq!(preview, "第一行\n🦀中文nan'k");
        assert_eq!(transient.caret(), 10);
        assert_eq!(range, 7..12);
        assert!(transient.selection().is_none());
        assert_eq!(
            (edit.caret(), edit.selection(), edit.scroll()),
            (caret, selection, scroll)
        );
        let mut committed = text.to_owned();
        edit.insert_text(&mut committed, "南开");
        assert_eq!(committed, "第一行\n🦀中文南开");
    }

    #[test]
    fn reset_puts_the_caret_at_the_end() {
        let mut edit = TextEdit::new();
        let mut text = String::from("abc");
        edit.reset(&text);
        assert_eq!(edit.caret(), 3);
        assert_eq!(edit.caret_for(true), Some(3));
        assert_eq!(edit.caret_for(false), None);
        assert_eq!(edit.scroll(), 0.0);
        assert!(edit.selection().is_none());
        edit.insert(&mut text, 'd');
        assert_eq!(text, "abcd");
        assert_eq!(edit.caret(), 4);
    }

    #[test]
    fn typing_and_backspace_follow_the_caret() {
        let mut edit = TextEdit::new();
        let mut text = String::new();
        edit.insert(&mut text, 'a');
        edit.insert(&mut text, 'c');
        assert!(edit.key(&mut text, 0x25, false, false));
        edit.insert(&mut text, 'b');
        assert_eq!(text, "abc");
        assert_eq!(edit.caret(), 2);
        edit.backspace(&mut text);
        assert_eq!(text, "ac");
        assert_eq!(edit.caret(), 1);
        assert!(edit.key(&mut text, 0x24, false, false));
        edit.backspace(&mut text);
        assert_eq!(text, "ac");
        assert_eq!(edit.caret(), 0);
    }

    #[test]
    fn shift_arrows_select_and_typing_replaces_the_selection() {
        let mut edit = TextEdit::new();
        let mut text = String::from("abcd");
        edit.reset(&text);
        assert!(edit.key(&mut text, 0x24, true, false));
        assert_eq!(edit.selection(), Some((0, 4)));
        assert_eq!(edit.selected_text(&text).as_deref(), Some("abcd"));
        edit.insert(&mut text, 'X');
        assert_eq!(text, "X");
        assert!(edit.selection().is_none());
        assert_eq!(edit.caret(), 1);
    }

    #[test]
    fn select_all_copy_range_and_paste_text_handle_multibyte_chars() {
        let mut edit = TextEdit::new();
        let mut text = String::from("鼠标\r\n电池");
        edit.reset(&text);
        assert!(edit.key(&mut text, 0x41, false, true));
        assert_eq!(edit.selection(), Some((0, text.chars().count())));
        assert_eq!(edit.selected_text(&text).as_deref(), Some("鼠标\r\n电池"));
        assert!(edit.key(&mut text, 0x25, false, false));
        assert!(edit.selection().is_none());
        edit.reset(&text);
        assert!(edit.key(&mut text, 0x24, true, false));
        assert_eq!(edit.selected_text(&text).as_deref(), Some("鼠标\r\n电池"));
        edit.insert_text(&mut text, "新\r\n值");
        assert_eq!(text, "新\n值");
        assert_eq!(edit.caret(), 3);
        edit.backspace(&mut text);
        assert_eq!(text, "新\n");
        assert_eq!(edit.caret(), 2);
    }

    #[test]
    fn shortcuts_require_control_and_unrelated_keys_fall_through() {
        let mut edit = TextEdit::new();
        let mut text = String::from("ab");
        edit.reset(&text);
        assert!(!edit.key(&mut text, 0x41, false, false));
        assert!(!edit.key(&mut text, 0x1b, false, false));
        assert!(!edit.key(&mut text, 0x09, false, false));
        assert!(edit.key(&mut text, 0x41, false, true));
        assert_eq!(edit.selection(), Some((0, 2)));
        assert!(!edit.wheel("", 0.0, 0.0, 120));
    }
}
