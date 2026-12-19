//! Device silhouettes from the shared glyph raster.
//!
//! glyph::glyph_alpha is the same coverage drawing the notification icon uses.
//! The alpha mask is cached; only the tint is uploaded again when the theme colour moves.

use crate::geom::Rect;
use crate::interact::Glyph;
use crate::paint;
use std::cell::RefCell;
use windows::Win32::Graphics::Direct2D::{ID2D1Bitmap, ID2D1HwndRenderTarget};

struct TrayBitmap {
    kind: &'static str,
    px: u32,
    alpha: Vec<u8>,
    color: [u8; 3],
    bitmap: ID2D1Bitmap,
}

thread_local! {
    static BITMAPS: RefCell<Vec<TrayBitmap>> = const { RefCell::new(Vec::new()) };
    static PIXELS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

pub fn drop_bitmaps() {
    BITMAPS.with(|slot| slot.borrow_mut().clear());
}

fn kind_name(kind: Glyph) -> Option<&'static str> {
    match kind {
        Glyph::Mouse => Some("mouse"),
        Glyph::Keyboard => Some("keyboard"),
        Glyph::Headphone => Some("headphone"),
        Glyph::Gamepad => Some("gamepad"),
        Glyph::Custom => Some("device"),
        _ => None,
    }
}

fn tint(alpha: &[u8], ink: [u8; 3], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(alpha.len() * 4);
    for &coverage in alpha {
        out.extend_from_slice(&paint::bgra(ink, coverage));
    }
}

/// Draws one tray silhouette. Returns false for toolbar marks, or when the
/// bitmap could not be created, so the caller can fall back.
pub fn draw(
    target: &ID2D1HwndRenderTarget,
    kind: Glyph,
    rect: Rect,
    ink: [u8; 3],
    opacity: f32,
) -> bool {
    let Some(kind) = kind_name(kind) else {
        return false;
    };
    if rect.w < 8.0 || rect.h < 8.0 || opacity <= 0.01 {
        return true;
    }
    let mut dpi_x = 0.0;
    let mut dpi_y = 0.0;
    // SAFETY: both pointers are locals and outlive the call.
    unsafe { target.GetDpi(&mut dpi_x, &mut dpi_y) };
    let dpi = if dpi_x >= 48.0 { dpi_x } else { 96.0 };
    let side = rect.w.min(rect.h);
    let px = ((side * dpi / 96.0).round() as u32).clamp(16, 256);
    let dip = px as f32 * 96.0 / dpi;
    let (cx, cy) = rect.center();
    let dest = Rect::new(cx - dip * 0.5, cy - dip * 0.5, dip, dip);
    BITMAPS.with(|slot| {
        let mut cache = slot.borrow_mut();
        if let Some(item) = cache
            .iter_mut()
            .find(|item| item.kind == kind && item.px == px)
        {
            if item.color != ink {
                let copied = PIXELS.with(|buf| {
                    let mut pixels = buf.borrow_mut();
                    tint(&item.alpha, ink, &mut pixels);
                    // SAFETY: the same fixed-size mask and pitch created this bitmap.
                    unsafe {
                        item.bitmap
                            .CopyFromMemory(None, pixels.as_ptr().cast(), px * 4)
                    }
                });
                if copied.is_err() {
                    return false;
                }
                item.color = ink;
            }
            paint::draw_bitmap(target, &item.bitmap, dest, opacity);
            return true;
        }
        let alpha = crate::glyph::glyph_alpha(kind, px);
        let Some(bitmap) = PIXELS.with(|buf| {
            let mut pixels = buf.borrow_mut();
            tint(&alpha, ink, &mut pixels);
            paint::bitmap_from_bgra(target, &pixels, px, px, dpi)
        }) else {
            return false;
        };
        paint::draw_bitmap(target, &bitmap, dest, opacity);
        cache.push(TrayBitmap {
            kind,
            px,
            alpha,
            color: ink,
            bitmap,
        });
        true
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn tray_mouse_is_not_the_keyboard() {
        let mouse = crate::glyph::glyph_alpha("mouse", 32);
        let keyboard = crate::glyph::glyph_alpha("keyboard", 32);
        assert_ne!(mouse, keyboard);
        assert!(mouse.iter().any(|pixel| *pixel > 0));
    }
}
