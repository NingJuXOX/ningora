//! Components. Each one paints from a Visual plus a value; motion lives in AnimationManager.
//!
//! Specimens pass a forced Visual and no id, so they never join the hit list.
//! Live controls pass an id and the gallery records one hit. That is the only
//! interaction path.
use crate::geom::Rect;
use crate::interact::{Hot, HotKind, Visual};
use crate::paint::Fonts;
use crate::theme::Palette;
use windows::Win32::Graphics::Direct2D::ID2D1HwndRenderTarget;

mod controls;
mod layout;
mod media;
#[cfg(feature = "device-widgets")]
mod power;
mod text;

pub use controls::*;
pub use layout::*;
pub use media::*;
#[cfg(feature = "device-widgets")]
pub use power::*;
pub use text::*;

pub struct Paint<'a> {
    pub target: &'a ID2D1HwndRenderTarget,
    pub fonts: &'a Fonts,
    pub palette: Palette,
    pub hits: &'a mut Vec<Hot>,
}

impl Paint<'_> {
    pub(crate) fn hit(&mut self, id: Option<u32>, rect: Rect, visual: Visual, kind: HotKind) {
        let Some(id) = id else {
            return;
        };
        self.hits.push(Hot {
            id,
            rect,
            disabled: visual.disabled,
            kind,
        });
    }
}

/// Scroll offset for list-like pages: wheel moves it, pages read `offset`/`max`.
pub struct Scroll {
    pub offset: f32,
    pub max: f32,
}

impl Scroll {
    pub fn new(max: f32) -> Self {
        Self { offset: 0.0, max }
    }

    /// Move by wheel notches; `step` is pixels per notch.
    pub fn wheel(&mut self, delta: i32, step: f32) {
        self.offset = (self.offset + delta as f32 * step).clamp(0.0, self.max);
    }

    /// Re-clamp after the content height changed.
    pub fn set_max(&mut self, max: f32) {
        self.max = max;
        self.offset = self.offset.clamp(0.0, self.max);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialog_actions_follow_the_reveal_and_extra_button() {
        let client = Rect::new(20.0, 40.0, 800.0, 600.0);
        let pair = dialog_layout(client, 1.0, false);
        let triple = dialog_layout(client, 0.5, true);
        assert!(pair.extra.is_none());
        assert_eq!(pair.card.x, 210.0);
        assert_eq!(triple.card.y, pair.card.y + 5.0);
        assert_eq!(triple.cancel.y, pair.cancel.y + 5.0);
        assert_eq!(triple.confirm.x, pair.confirm.x);
        assert!(triple.extra.is_some_and(|middle| middle.x == pair.cancel.x
            && triple.cancel.right() < middle.x
            && middle.right() < triple.confirm.x));
    }

    #[test]
    fn marker_stays_within_character_sides() {
        let tall = Rect::new(0.0, 0.0, 80.0, 400.0);
        let (top, bottom) = nav_marker_span(tall, 3, 1);
        assert!((bottom - top) <= 28.0 + 0.01, "vertical {}", bottom - top);
        let wide = Rect::new(0.0, 0.0, 600.0, 44.0);
        let (left, right) = nav_marker_span(wide, 3, 1);
        assert!((right - left) <= 42.0 + 0.01, "horizontal {}", right - left);
        assert!(right - left > 20.0, "horizontal too short");
        let narrow = Rect::new(0.0, 0.0, 90.0, 40.0);
        let slot = nav_slot(narrow, 3, 0);
        let (a, b) = nav_marker_span(narrow, 3, 0);
        assert!(b - a <= slot.w + 0.01, "line overflowed the cell");
    }

    #[test]
    fn caret_helpers_move_and_edit() {
        assert_eq!(caret_step(3, 5, VK_LEFT), 2);
        assert_eq!(caret_step(0, 5, VK_LEFT), 0);
        assert_eq!(caret_step(5, 5, VK_RIGHT), 5);
        assert_eq!(caret_step(2, 5, VK_HOME), 0);
        assert_eq!(caret_step(2, 5, 0x28), 5);
        let mut text = String::from("ab");
        assert_eq!(caret_insert(&mut text, 1, 'X'), 2);
        assert_eq!(text, "aXb");
        assert_eq!(caret_backspace(&mut text, 2), 1);
        assert_eq!(text, "ab");
        assert_eq!(caret_backspace(&mut text, 0), 0);
    }

    #[test]
    fn caret_index_clamps_outside_text() {
        let rect = Rect::new(0.0, 0.0, 240.0, 32.0);
        assert_eq!(caret_index("abc", rect, -50.0), 0);
        assert_eq!(caret_index("abc", rect, 500.0), 3);
    }

    #[test]
    fn slider_span_snaps_to_step() {
        let rect = Rect::new(0.0, 0.0, 216.0, 28.0);
        let v = slider_span_value_at(rect, 108.0, 0.0, 100.0, 5.0);
        assert!((v - 50.0).abs() < 0.01, "v {v}");
        let v2 = slider_span_value_at(rect, 70.0, 0.0, 100.0, 5.0);
        assert!((v2 - 30.0).abs() < 0.01, "v2 {v2}");
    }
}
