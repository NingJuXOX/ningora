//! A product image inside a battery gauge. Labels and status come from the host.
//! Motion is finite. Keeping the displayed number separate from the moving fill
//! prevents invented readings during the sweep.
use super::Paint;
use crate::geom::{luma, mix, smoothstep, Rect};
use crate::interact::{Glyph, Visual};
use crate::paint::{
    self,
    fx::{self, Circle},
};
use crate::theme::Palette;
use std::f32::consts::{PI, TAU};

type Color = [u8; 3];
const WHITE: Color = [255; 3];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GaugeStyle {
    #[default]
    Orbit,
    Tide,
    Pulse,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerTone {
    Normal,
    Low,
    Charging,
    Muted,
}

/// Draw a labelled choice and return the preview slot and its foreground tint.
pub fn preview_choice(
    paint: &mut Paint<'_>,
    rect: Rect,
    visual: Visual,
    label: &str,
    selected: bool,
) -> (Rect, [u8; 3]) {
    let t = paint.target;
    let p = paint.palette;
    let alpha = if selected { 1. } else { visual.hover * 0.5 };
    let color = mix(p.muted, p.tinted_text(p.accent), alpha);
    paint::fill(t, rect, 11., mix(p.control, p.accent, alpha * 0.11), 1.);
    paint::stroke(
        t,
        rect.inset(0.65),
        10.5,
        mix(p.line, p.accent, alpha),
        1.,
        if selected { 1.4 } else { 1. },
    );
    let text = Rect::new(rect.x + 41., rect.y, rect.w - 48., rect.h);
    paint::text(
        t,
        &paint.fonts.control,
        label,
        text,
        if selected { color } else { p.text },
        1.,
    );
    paint::focus_ring(t, rect, 11., p.accent, visual.focus);
    (
        Rect::new(rect.x + 13., rect.center().1 - 11., 22., 22.),
        color,
    )
}

/// A small live key to the three full-size gauge designs.
pub fn gauge_choice(
    paint: &mut Paint<'_>,
    rect: Rect,
    visual: Visual,
    style: GaugeStyle,
    label: &str,
    selected: bool,
    motion: GaugeMotion,
) {
    let (slot, color) = preview_choice(paint, rect, visual, label, selected);
    let t = paint.target;
    let circle = Circle {
        x: slot.center().0,
        y: slot.center().1,
        r: slot.w * 0.5,
    };
    let (x, y) = (circle.x, circle.y);
    let f = motion.level();
    match style {
        GaugeStyle::Orbit => {
            let a = 0.75 * PI;
            circle.arc(t, a..a + 1.5 * PI, 2., [color; 2], 0.24);
            circle.arc(t, a..a + 1.5 * PI * f, 2.5, [color; 2], 1.);
            let (px, py) = circle.at(a + 1.5 * PI * f);
            paint::ellipse(t, px, py, 2.5, 2.5, color, 1.);
        }
        GaugeStyle::Tide => {
            circle.arc(t, 0.0..TAU, 1.5, [color; 2], 1.);
            circle
                .inset(2.)
                .liquid(t, f * 0.8, 3., motion.phase() * TAU, [color; 2], 1.);
        }
        GaugeStyle::Pulse => {
            for i in 0..7 {
                let h = 6. + 13. * (0.8 * i as f32 + motion.phase() * TAU).sin().abs();
                let a = if (i as f32) < f * 7. { 1. } else { 0.28 };
                paint::fill(
                    t,
                    Rect::new(x - 13. + i as f32 * 4., y - h * 0.5, 2.5, h),
                    1.25,
                    color,
                    a,
                );
            }
        }
    }
}

/// A single device's animation. The owner associates it with a stable key,
/// not a position in a list. Time advances only while the gauge is on screen.
#[derive(Clone, Copy, Debug)]
pub struct GaugeMotion {
    from: f32,
    to: f32,
    elapsed: f32,
}

impl GaugeMotion {
    const SECONDS: f32 = 1.6;
    pub fn still(percent: Option<u8>) -> Self {
        let level = percent.unwrap_or_default().min(100) as f32 / 100.;
        Self {
            from: level,
            to: level,
            elapsed: Self::SECONDS,
        }
    }

    pub fn reveal(&mut self, index: usize) {
        self.from = 0.;
        self.elapsed = -(index.min(4) as f32) * 0.095;
    }

    pub fn retarget(&mut self, percent: u8) {
        let new = Self::still(Some(percent));
        if self.to != new.to {
            self.from = self.level();
            self.to = new.to;
            self.elapsed = 0.;
        }
    }

    /// Replay the travelling highlight without emptying the gauge.
    pub fn highlight(&mut self) {
        if !self.moving() {
            self.from = self.to;
            self.elapsed = 0.;
        }
    }

    pub fn moving(&self) -> bool {
        self.elapsed < Self::SECONDS
    }

    /// Also request the last frame, so no glow is left behind at rest.
    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.moving() {
            return false;
        }
        self.elapsed = (self.elapsed + dt.max(0.)).min(Self::SECONDS);
        true
    }

    fn phase(self) -> f32 {
        (self.elapsed / Self::SECONDS).clamp(0., 1.)
    }

    fn level(self) -> f32 {
        let t = self.phase() / 0.72;
        if t >= 1. {
            return self.to;
        }
        // Cubic ease-out with a short acceleration at the start.
        let q = 1. - (1. - t).powi(3) * (1. + 3. * t);
        self.from + (self.to - self.from) * q
    }

    fn energy(self) -> f32 {
        let t = self.phase();
        smoothstep(t * 6.) * (1. - smoothstep((t - 0.46) / 0.54))
    }
}

pub struct PowerCard<'a> {
    pub name: &'a str,
    pub status: &'a str,
    pub caption: &'a str,
    pub tone: PowerTone,
    pub percent: Option<u8>,
    pub style: GaugeStyle,
    pub motion: GaugeMotion,
    pub high_contrast: bool,
}

struct Inks {
    base: Color,
    tip: Color,
    ink: Color,
    track: Color,
}

/// A nearby hue gives each theme its own luminous edge. Keep greys neutral.
fn edge([r, g, b]: Color) -> Color {
    let color = [r, g, b];
    let chroma = r.max(g).max(b) - r.min(g).min(b);
    let tip = if g >= r && g >= b {
        [0, 211, 222]
    } else if b >= r {
        mix(
            [67, 209, 255],
            [238, 110, 252],
            (f32::from(r) - f32::from(g) + 22.) / 81.,
        )
    } else {
        mix([255, 128, 60], [255, 213, 75], f32::from(g) / 161.)
    };
    mix(
        mix(color, WHITE, 0.23),
        tip,
        (chroma as f32 / 98.).min(0.84),
    )
}

impl Inks {
    fn new(p: Palette, tone: PowerTone, hc: bool) -> Self {
        if hc {
            return Self {
                base: p.text,
                tip: p.text,
                ink: p.text,
                track: p.muted,
            };
        }
        let dark = 1. - luma(p.card);
        let (base, tip) = match tone {
            PowerTone::Charging => ([13, 173, 122], [119, 229, 95]),
            PowerTone::Low => ([242, 86, 70], [255, 167, 55]),
            PowerTone::Muted => (mix(p.muted, p.card, 0.24), mix(p.muted, p.card, 0.46)),
            PowerTone::Normal => {
                let accent = mix(p.accent, WHITE, dark * 0.17);
                let contrast = (luma(accent) - luma(p.card)).abs();
                let base = mix(accent, p.text, (0.32 - contrast) * 1.4);
                (base, edge(base))
            }
        };
        let ink = if tone == PowerTone::Muted {
            p.muted
        } else {
            p.tinted_text(base)
        };
        Self {
            base,
            tip,
            ink,
            track: mix(p.card, p.line, 0.36 + 0.74 * dark),
        }
    }
}

/// Corner radius shared by the card and its interaction outlines.
pub fn power_card_radius(rect: Rect) -> f32 {
    if rect.w < 385. || rect.h < 375. {
        19.
    } else {
        24.
    }
}

/// Draw the card as one interactive leaf. The callback receives a square in
/// the clear centre, so the host can fit either a photo or a vector glyph.
pub fn power_card(
    paint: &mut Paint<'_>,
    rect: Rect,
    visual: Visual,
    card: &PowerCard<'_>,
    art: impl FnOnce(&mut Paint<'_>, Rect),
) {
    let target = paint.target;
    let p = paint.palette;
    let hc = card.high_contrast;
    let inks = Inks::new(p, card.tone, hc);
    let hot = if hc { 0. } else { visual.hover };
    let compact = rect.w < 385. || rect.h < 375.;
    let radius = power_card_radius(rect);
    let pad = if compact { 17. } else { 24. };
    let glow = card.motion.energy();
    let r = (rect.w * 0.39)
        .min(rect.h * 0.348)
        .min(rect.h * 0.50 - 47.)
        .max(1.);
    let disc = Circle {
        x: rect.center().0,
        y: rect.y + rect.h * 0.498,
        r,
    };
    let dark = 1. - luma(p.card);
    if hc {
        paint::fill(target, rect, radius, p.card, 1.);
    } else {
        paint::shadow(target, rect.inset(1.0), radius, &p);
        let tint = mix(p.card, inks.tip, 0.045 + 0.04 * hot);
        fx::panel(target, rect, radius, [p.card, tint]);
        fx::glow(
            target,
            (disc.x, disc.y),
            (r * 1.26, r * 1.26),
            inks.tip,
            0.095 + 0.07 * glow + 0.04 * hot,
        );
        if dark > 0.05 {
            fx::glow(
                target,
                (disc.x, disc.y - r * 0.18),
                (r * 0.95, r * 0.95),
                WHITE,
                0.14 * dark,
            );
        }
    }
    if !hc {
        fx::dither(target, rect.inset(1.), radius);
    }
    let border = if hc {
        p.text
    } else {
        mix(p.line, inks.base, hot)
    };
    paint::stroke(
        target,
        rect.inset(0.5),
        radius,
        border,
        if hc { 1. } else { 0.38 + hot * 0.55 },
        1.,
    );
    let head_y = rect.y + (rect.h * 0.081).max(24.);
    let label_w =
        paint::measure_text(&paint.fonts.caption, card.status, None).map_or(40., |(w, _)| w);
    let badge = Rect::new(
        rect.right() - pad - label_w - 30.,
        head_y - 12.,
        label_w + 30.,
        24.,
    );
    if !hc {
        paint::fill(target, badge, 12., inks.base, 0.095 + 0.06 * dark);
    }
    if card.tone == PowerTone::Charging {
        let x = badge.x + 11.;
        paint::line(
            target,
            x + 1.8,
            head_y - 5.,
            x - 2.3,
            head_y + 0.7,
            inks.ink,
            1.,
            2.,
        );
        paint::line(target, x - 2.9, head_y, x + 3., head_y, inks.ink, 1., 1.8);
        paint::line(
            target,
            x + 2.3,
            head_y - 0.7,
            x - 1.4,
            head_y + 5.,
            inks.ink,
            1.,
            2.,
        );
    } else {
        paint::ellipse(target, badge.x + 11., head_y, 3., 3., inks.ink, 1.);
    }
    paint::text(
        target,
        &paint.fonts.caption,
        card.status,
        Rect::new(badge.x + 19., badge.y, label_w + 2., badge.h),
        inks.ink,
        1.,
    );
    let title = Rect::new(
        rect.x + pad,
        head_y - 14.,
        (badge.x - rect.x - pad - 7.).max(16.),
        28.,
    );
    device_label(paint, title, card.name, compact);
    let (size, offset) = match card.style {
        GaugeStyle::Orbit => {
            orbit(paint, disc, &inks, card);
            (1.39, 0.06)
        }
        GaugeStyle::Tide => {
            tide(paint, disc, &inks, card);
            (1.32, 0.08)
        }
        GaugeStyle::Pulse => {
            pulse(paint, disc, &inks, card);
            (1.48, 0.204)
        }
    };
    let picture = size * r;
    let raised = if hc {
        0.
    } else {
        glow * (hot * 3. + r * 0.032) - visual.press * 2.
    };
    let cy = disc.y - r * offset - raised;
    if !hc {
        let ground = disc.y - r * offset + picture * 0.49;
        fx::glow(
            target,
            (disc.x, ground),
            (picture * (0.36 - 0.03 * glow), picture * 0.046),
            p.shadow,
            0.16 + 0.31 * dark,
        );
    }
    art(
        paint,
        Rect::new(disc.x - picture / 2., cy - picture / 2., picture, picture),
    );
    let y = rect.y + rect.h * 0.842;
    reading(paint, (disc.x, y), card, compact);
    paint::text(
        target,
        &paint.fonts.caption_center,
        card.caption,
        Rect::new(
            rect.x + pad,
            rect.y + rect.h * 0.93 - 10.,
            rect.w - 2. * pad,
            20.,
        ),
        p.muted,
        1.,
    );
}

/// The accessible name can stay complete while this one-line label elides.
pub fn device_label(paint: &Paint<'_>, rect: Rect, name: &str, compact: bool) {
    let font = if compact {
        &paint.fonts.device_name_small
    } else {
        &paint.fonts.device_name
    };
    paint::text(paint.target, font, name, rect, paint.palette.text, 1.);
}

/// Small decorative group for an empty device collection.
pub fn device_group(paint: &Paint<'_>, rect: Rect) {
    let t = paint.target;
    let p = paint.palette;
    let ink = p.tinted_text(p.accent);
    let (x, y) = rect.center();
    fx::glow(t, (x, y), (rect.w * 0.49, rect.h * 0.5), ink, 0.14);
    for (dx, dy, size, kind) in [
        (-74., 17., 54., Glyph::Keyboard),
        (74., 17., 54., Glyph::Mouse),
        (0., -10., 82., Glyph::Headphone),
    ] {
        let tile = Rect::new(x + dx - size * 0.5, y + dy - size * 0.5, size, size);
        let radius = 0.29 * size;
        paint::shadow(t, tile, radius, &p);
        paint::fill(t, tile, radius, p.card, 1.);
        paint::stroke(t, tile, radius, ink, 0.26, 1.);
        let mark = tile.inset(size * 0.18);
        if !crate::tray_icon::draw(t, kind, mark, ink, 1.) {
            paint::glyph(t, kind, mark, ink, p.card);
        }
    }
}

/// A freestanding silhouette without the boxed icon-picker decoration.
pub fn power_glyph(paint: &mut Paint<'_>, rect: Rect, kind: Glyph) {
    let ink = mix(paint.palette.text, paint.palette.accent, 0.35);
    let mark = rect.inset(rect.w * 0.08);
    if !crate::tray_icon::draw(paint.target, kind, mark, ink, 1.) {
        paint::glyph(paint.target, kind, mark, ink, paint.palette.card);
    }
}

fn reading(paint: &Paint<'_>, (x, y): (f32, f32), card: &PowerCard<'_>, compact: bool) {
    let p = paint.palette;
    let font = if compact {
        &paint.fonts.reading_small
    } else {
        &paint.fonts.reading
    };
    let digits = card
        .percent
        .map_or_else(|| "—".to_string(), |pct| pct.to_string());
    let width = paint::measure_text(font, &digits, None).map_or(55., |(w, _)| w);
    let unit = if card.percent.is_none() {
        0.
    } else if compact {
        18.
    } else {
        25.
    };
    let cy = y - if compact { 1. } else { 2. };
    let color = if card.tone == PowerTone::Muted {
        p.muted
    } else {
        p.text
    };
    paint::text(
        paint.target,
        font,
        &digits,
        Rect::new(x - 0.5 * unit - 72., cy - 33., 144., 66.),
        color,
        1.,
    );
    if unit > 0. {
        let suffix = if compact {
            &paint.fonts.control
        } else {
            &paint.fonts.percent
        };
        let baseline = if compact { 6. } else { 8. };
        paint::text(
            paint.target,
            suffix,
            "%",
            Rect::new(
                x + (width - unit) * 0.5 + 2.,
                cy + baseline - 16.,
                unit,
                32.,
            ),
            color,
            1.,
        );
    }
}

fn orbit(paint: &Paint<'_>, disc: Circle, inks: &Inks, card: &PowerCard<'_>) {
    let t = paint.target;
    let start = PI * 0.745;
    let sweep = PI * 1.51;
    let level = card.motion.level();
    let energy = card.motion.energy();
    let head = start + sweep * level;
    let width = (disc.r * 0.061).max(6.);
    let hc = card.high_contrast;
    let phase = card.motion.phase();
    let sweep_at = smoothstep((phase - 0.05) / 0.88);
    // A fine inner comet crosses the whole dial, even for an almost flat
    // battery. The heavier arc and its marker always stop at the actual level.
    if !hc && energy > 0.01 {
        let angle = start + sweep * sweep_at;
        let track = disc.inset(width * 2.1);
        let point = track.at(angle);
        let tint = mix(inks.base, inks.tip, sweep_at);
        fx::glow(
            t,
            point,
            (disc.r * 0.42, disc.r * 0.42),
            tint,
            0.23 * energy,
        );
        for i in 0..5 {
            let end = angle - i as f32 * 0.18;
            let strength = 1. - i as f32 * 0.2;
            track.arc(
                t,
                (end - 0.18).max(start)..end,
                1.6 * strength,
                [tint; 2],
                energy * strength * 0.7,
            );
        }
        paint::ellipse(t, point.0, point.1, 2.8, 2.8, tint, energy);
        paint::ellipse(t, point.0, point.1, 1.45, 1.45, WHITE, energy);
    }
    let steps = if disc.r > 128. { 60 } else { 40 };
    let ticks = disc.inset(-width * 1.26);
    for i in 0..=steps {
        let pos = i as f32 / steps as f32;
        let a = start + sweep * pos;
        let major = i % 5 == 0;
        let (x, y) = ticks.at(a);
        let ripple = (1. - (pos - sweep_at).abs() * 11.).max(0.) * energy;
        let (lx, ly) = ticks
            .inset((if major { -5.5 } else { -2. }) - ripple * width * 0.63)
            .at(a);
        let active = pos <= level && level > 0.;
        let color = mix(
            if active {
                inks.base
            } else {
                paint.palette.muted
            },
            inks.tip,
            ripple,
        );
        let opacity = if hc {
            1.
        } else if active {
            0.78
        } else if major {
            0.4
        } else {
            0.25
        };
        paint::line(
            t,
            x,
            y,
            lx,
            ly,
            color,
            opacity + ripple * 0.33,
            if major { 1.65 } else { 1. },
        );
    }
    // Track, fine inner reflection, and a soft penumbra behind the filled arc.
    disc.arc(
        t,
        start..start + sweep,
        if hc { 2. } else { width },
        [inks.track; 2],
        1.,
    );
    if level <= 0. {
        return;
    }
    let ramp = [inks.base, inks.tip];
    if !hc {
        disc.arc(t, start..head, width * 1.95, ramp, 0.08 + energy * 0.065);
        disc.arc(t, start..head, width * 1.45, ramp, 0.11 + energy * 0.07);
    }
    disc.arc(t, start..head, width, ramp, 1.);
    if !hc {
        disc.inset(width * 0.25)
            .arc(t, start..head, 1., [WHITE; 2], 0.40);
    }
    let (x, y) = disc.at(head);
    let color = mix(inks.base, inks.tip, (x - disc.x + disc.r) / (disc.r * 2.));
    if !hc {
        fx::glow(
            t,
            (x, y),
            (width * 2.65, width * 2.65),
            color,
            0.43 + energy * 0.25,
        );
    }
    paint::ellipse(t, x, y, width * 0.89, width * 0.89, color, 1.);
    paint::ellipse(
        t,
        x,
        y,
        width * 0.53,
        width * 0.53,
        if hc { paint.palette.card } else { WHITE },
        1.,
    );
    if energy > 0. && !hc {
        let spot = if card.motion.from == 0. {
            head
        } else {
            start + (head - start) * smoothstep(phase / 0.74)
        };
        for i in 0..6 {
            let z = i as f32 / 6.;
            let end = spot - z * 0.7;
            if end > start {
                disc.arc(
                    t,
                    (end - 0.12).max(start)..end,
                    width * 0.6,
                    [WHITE; 2],
                    (1. - z) * energy * 0.65,
                );
            }
        }
        let (sx, sy) = disc.at(spot);
        spark(paint, (sx, sy), width * 1.7, energy);
        // Flecks fan out tangentially, then disappear before the final frame.
        for i in 0..9 {
            let seed = i as f32 * 2.4;
            let age = (phase * 2. + seed).fract();
            let angle = spot - age * 0.42;
            if angle < start {
                continue;
            }
            let offset = (0.7 + age * 1.9) * width * seed.cos();
            let (px, py) = disc.inset(offset).at(angle);
            let size = (1. - age) * 2. + 0.6;
            paint::ellipse(t, px, py, size, size, color, energy * (1. - age));
        }
    }
}

fn spark(paint: &Paint<'_>, (x, y): (f32, f32), radius: f32, alpha: f32) {
    fx::glow(
        paint.target,
        (x, y),
        (radius * 1.55, radius * 1.55),
        WHITE,
        alpha * 0.8,
    );
    for i in 0..4 {
        let s = radius * (1. - i as f32 * 0.22);
        let width = 0.8 + i as f32 * 0.6;
        paint::line(paint.target, x - s, y, x + s, y, WHITE, alpha * 0.62, width);
        paint::line(paint.target, x, y - s, x, y + s, WHITE, alpha * 0.62, width);
    }
}

fn tide(paint: &Paint<'_>, origin: Circle, inks: &Inks, card: &PowerCard<'_>) {
    let t = paint.target;
    let p = paint.palette;
    let disc = Circle {
        y: origin.y - origin.r * 0.088,
        r: origin.r * 0.84,
        ..origin
    };
    let level = card.motion.level();
    let phase = card.motion.phase();
    let e = card.motion.energy();
    let r = disc.r;
    let center = (disc.x, disc.y);
    let theta = -phase * TAU * 2.;
    let amplitude = r * (0.058 + 0.06 * e) * (level.min(1. - level) * 8.).clamp(0., 1.);
    let colors = [
        mix(inks.tip, WHITE, 0.12),
        mix(inks.base, [0, 32, 69], 0.29),
    ];
    if !card.high_contrast {
        fx::glow(t, center, (r * 1.25, r * 1.25), inks.tip, 0.22);
        paint::ellipse(t, disc.x, disc.y, r, r, p.card, 0.59);
        disc.inset(-4.).arc(t, 0.0..TAU, 8., colors, 0.13);
        disc.liquid(
            t,
            level,
            amplitude,
            theta + PI * 0.8,
            [inks.base, inks.tip],
            0.5,
        );
        disc.liquid(t, level, amplitude, theta, colors, 0.87);
        fx::glow(
            t,
            (disc.x - r * 0.34, disc.y - r * 0.53),
            (r * 0.45, r * 0.32),
            WHITE,
            0.18,
        );
        // Bubbles only rise through the filled part of the globe.
        for i in 0..21 {
            let seed = i as f32 * 1.7;
            let age = (seed + phase).fract();
            let dx = (seed * 1.12).sin() * r * 0.91;
            let half = (r * r - dx * dx).max(0.).sqrt();
            let surface = (r * (1. - 2. * level) + amplitude).max(-half);
            if half - surface < 14. {
                continue;
            }
            let y = disc.y + half - 4. - (half - surface - 8.) * age;
            let size = 1. + (seed * 5.).cos().abs() * r * 0.024;
            let a = (age * PI).sin() * (0.46 + 0.5 * e);
            let bubble = Circle {
                x: disc.x + dx,
                y,
                r: size,
            };
            bubble.arc(t, 0.0..TAU, 1., [WHITE; 2], a * 0.65);
            paint::ellipse(
                t,
                bubble.x - size * 0.28,
                y - size * 0.32,
                size * 0.45,
                size * 0.45,
                WHITE,
                a,
            );
        }
        disc.inset(2.)
            .arc(t, PI * 1.05..PI * 1.53, 3.6, [WHITE; 2], 0.72);
        disc.inset(6.)
            .arc(t, PI * 0.14..PI * 0.41, 2., [WHITE; 2], 0.68);
        disc.inset(-1.).arc(t, 0.0..TAU, 1., [inks.base; 2], 0.46);
        if e > 0.01 {
            spark(paint, disc.at(PI * (1.12 + 0.55 * phase)), r * 0.088, e);
        }
    } else {
        disc.arc(t, 0.0..TAU, 2., [p.text; 2], 1.);
        disc.liquid(t, level, 0., 0., [p.accent; 2], 1.);
    }
}

fn pulse(paint: &Paint<'_>, disc: Circle, inks: &Inks, card: &PowerCard<'_>) {
    let t = paint.target;
    let e = card.motion.energy();
    let level = card.motion.level();
    let phase = card.motion.phase();
    let count = if disc.r > 130. { 44 } else { 32 };
    let pitch = disc.r * 2.17 / count as f32;
    let bar = pitch * 0.59;
    let center = disc.y + disc.r * 0.66;
    let front = if card.motion.from == 0. {
        level
    } else {
        smoothstep(phase / 0.8) * level
    };
    if !card.high_contrast {
        fx::glow(
            t,
            (disc.x, center),
            (disc.r * 1.21, disc.r * 0.26),
            inks.tip,
            0.16 + 0.18 * e,
        );
    }
    for i in 0..count {
        let pos = (i as f32 + 0.5) / count as f32;
        let x = disc.x + (pos - 0.5) * pitch * count as f32;
        let color = mix(inks.base, inks.tip, pos);
        let pressure = ((front - pos) * 16.).powi(2);
        let peak = e * (-pressure).exp();
        let echo = (TAU * (pos * 2.35 - phase * 2.)).sin().powi(4) * e;
        let filled = (level * count as f32 - i as f32).clamp(0., 1.);
        let k = (pos * 5.4 * PI + 0.4).sin().abs();
        let h = (pitch * (1.42 + 0.89 * k + 2.75 * peak + 0.79 * filled + echo * 1.43))
            .min(disc.r * 0.32);
        let rect = Rect::new(x - bar * 0.5, center - h * 0.5, bar, h);
        if !card.high_contrast || filled > 0. {
            paint::fill(t, rect, bar * 0.5, mix(inks.track, color, filled), 1.);
        } else {
            paint::stroke(t, rect, bar * 0.5, inks.track, 1., 1.);
        }
        if peak > 0.02 {
            paint::ellipse(
                t,
                x,
                rect.y + bar * 0.5,
                bar * 0.27,
                bar * 0.27,
                WHITE,
                peak,
            );
        }
        if e > 0. && i % 3 == 1 {
            let rise = (phase * 2. + pos * 6.7).fract();
            let y = rect.y - 3. - rise * disc.r * 0.18;
            let radius = bar * (0.5 - 0.32 * rise);
            paint::ellipse(
                t,
                x,
                y,
                radius,
                radius,
                color,
                filled * (rise * PI).sin() * e * 0.75,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::GaugeMotion;

    #[test]
    fn sweep_duration_is_independent_of_refresh_rate_and_list_length() {
        for hz in [30, 60, 120, 144, 240] {
            for index in [0, 1, 4, 200] {
                let mut m = GaugeMotion::still(Some(73));
                m.reveal(index);
                assert_eq!(m.level(), 0.);
                let mut prev = 0.;
                let mut frames = 0;
                for _ in 0..hz * 2 {
                    if !m.tick(1. / hz as f32) {
                        break;
                    }
                    frames += 1;
                    assert!((prev..=0.73).contains(&m.level()));
                    prev = m.level();
                }
                assert!(frames >= hz * 3 / 2 && frames <= hz * 2);
                assert!(!m.moving());
                assert_eq!(prev, 0.73);
                assert_eq!(m.energy(), 0.);
                assert!(!m.tick(0.05));
            }
        }
    }

    #[test]
    fn mid_sweep_retarget_is_continuous_and_highlight_preserves_level() {
        let mut m = GaugeMotion::still(Some(99));
        m.reveal(0);
        m.tick(0.55);
        let shown = m.level();
        assert!(shown > 0.1 && shown < 0.99);
        m.retarget(10);
        assert_eq!(shown, m.level());
        m.tick(0.5);
        assert!(m.level() < shown && m.level() > 0.1);
        m.tick(2.);
        m.retarget(10);
        assert!(!m.moving());
        m.highlight();
        m.tick(0.4);
        assert_eq!(m.level(), 0.1);
        assert!(m.energy() > 0.9);
        m.tick(2.);
        assert!(!m.moving());
    }
}
