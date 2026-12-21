//! A few geometric primitives for softly lit surfaces. All coordinates are DIPs.
use super::*;
use std::f32::consts::PI;
use std::ops::Range;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_BEZIER_SEGMENT, D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_BEGIN_HOLLOW,
    D2D1_FIGURE_END_CLOSED, D2D1_FIGURE_END_OPEN, D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Brush, ID2D1GeometrySink, ID2D1GradientStopCollection, ID2D1LinearGradientBrush,
    ID2D1PathGeometry, ID2D1StrokeStyle, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_CAP_STYLE_ROUND, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_STROKE_STYLE_PROPERTIES, D2D1_SWEEP_DIRECTION_CLOCKWISE,
};

type Color = [u8; 3];
type Target = ID2D1HwndRenderTarget;
type Gradient = ([Color; 2], bool, ID2D1GradientStopCollection);

thread_local! {
    static ROUND: RefCell<Option<ID2D1StrokeStyle>> = const { RefCell::new(None) };
    static GRADIENTS: RefCell<Vec<Gradient>> = const { RefCell::new(Vec::new()) };
    static GRAIN: RefCell<Option<(f32, windows::Win32::Graphics::Direct2D::ID2D1BitmapBrush)>> = const { RefCell::new(None) };
}

pub(super) fn reset() {
    ROUND.with(|style| style.take());
    GRADIENTS.with(|items| items.borrow_mut().clear());
    GRAIN.with(|item| item.borrow_mut().take());
}

/// Stationary, one-pixel grain masks 8-bit colour steps in large soft lights.
/// Reuse a small GPU tile; never generate random pixels in the frame loop.
pub(crate) fn dither(target: &Target, rect: Rect, radius: f32) {
    use windows::Win32::Graphics::Direct2D::{
        D2D1_BITMAP_BRUSH_PROPERTIES, D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
        D2D1_EXTEND_MODE_WRAP,
    };
    let (mut dpi, mut dpi_y) = (96., 96.);
    // SAFETY: both output pointers refer to live local variables.
    unsafe { target.GetDpi(&mut dpi, &mut dpi_y) };
    GRAIN.with(|slot| {
        let mut cached = slot.borrow_mut();
        if cached.as_ref().is_none_or(|(previous, _)| *previous != dpi) {
            let mut pixels = Vec::with_capacity(128 * 128 * 4);
            let mut seed = 0x6d2b_79f5_u32;
            for _ in 0..128 * 128 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let alpha = 1 + ((seed >> 8) & 1) as u8;
                let value = if seed & 1 == 0 { 0 } else { alpha };
                pixels.extend_from_slice(&[value, value, value, alpha]);
            }
            let Some(bitmap) = bitmap_from_bgra(target, &pixels, 128, 128, dpi) else {
                return;
            };
            let props = D2D1_BITMAP_BRUSH_PROPERTIES {
                extendModeX: D2D1_EXTEND_MODE_WRAP,
                extendModeY: D2D1_EXTEND_MODE_WRAP,
                interpolationMode: D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            };
            // SAFETY: bitmap and brush belong to this target, which copies the properties.
            let Ok(brush) = (unsafe { target.CreateBitmapBrush(&bitmap, Some(&props), None) })
            else {
                return;
            };
            *cached = Some((dpi, brush));
        }
        if let Some((_, brush)) = cached.as_ref() {
            let area = D2D1_ROUNDED_RECT {
                rect: rect_f(rect),
                radiusX: radius,
                radiusY: radius,
            };
            // SAFETY: the cached brush is released when this render target is rebuilt.
            unsafe { target.FillRoundedRectangle(&area, brush) };
        }
    });
}

fn round_caps(target: &Target) -> Option<ID2D1StrokeStyle> {
    ROUND.with(|slot| {
        let mut style = slot.borrow_mut();
        if style.is_none() {
            let caps = D2D1_STROKE_STYLE_PROPERTIES {
                startCap: D2D1_CAP_STYLE_ROUND,
                endCap: D2D1_CAP_STYLE_ROUND,
                miterLimit: 10.,
                ..Default::default()
            };
            // SAFETY: the factory copies the properties. The style is released with the other paint resources.
            *style = unsafe {
                target
                    .GetFactory()
                    .ok()?
                    .CreateStrokeStyle(&caps, None)
                    .ok()
            };
        }
        style.clone()
    })
}

// Gradient stops are immutable and more expensive than moving a light. Reuse
// them across cards and cap the cache during a theme crossfade.
fn stops(target: &Target, colors: [Color; 2], fade: bool) -> Option<ID2D1GradientStopCollection> {
    if let Some(stops) = GRADIENTS.with(|items| {
        items
            .borrow()
            .iter()
            .find(|(pair, clear, _)| *pair == colors && *clear == fade)
            .map(|(_, _, stops)| stops.clone())
    }) {
        return Some(stops);
    }
    let stops = [
        D2D1_GRADIENT_STOP {
            position: 0.,
            color: color_f(colors[0], 1.),
        },
        D2D1_GRADIENT_STOP {
            position: 1.,
            color: color_f(colors[1], if fade { 0. } else { 1. }),
        },
    ];
    // SAFETY: Direct2D copies the two stops into a target-owned resource.
    let stops = unsafe {
        target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
    }
    .ok()?;
    GRADIENTS.with(|items| {
        let mut items = items.borrow_mut();
        let drop = evict_before_insert(items.len(), 48);
        items.drain(..drop);
        items.push((colors, fade, stops.clone()));
    });
    Some(stops)
}

pub(crate) fn glow(
    target: &Target,
    center: (f32, f32),
    radii: (f32, f32),
    color: Color,
    alpha: f32,
) {
    if alpha < 0.005 || radii.0 <= 0. || radii.1 <= 0. {
        return;
    }
    let Some(stops) = stops(target, [color; 2], true) else {
        return;
    };
    let center = D2D_POINT_2F {
        x: center.0,
        y: center.1,
    };
    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
        center,
        radiusX: radii.0,
        radiusY: radii.1,
        ..Default::default()
    };
    let area = D2D1_ELLIPSE {
        point: center,
        radiusX: radii.0,
        radiusY: radii.1,
    };
    // SAFETY: all parameters outlive the draw and belong to this target.
    unsafe {
        if let Ok(brush) = target.CreateRadialGradientBrush(&props, None, &stops) {
            brush.SetOpacity(alpha);
            target.FillEllipse(&area, &brush);
        }
    }
}

fn ramp(
    target: &Target,
    from: D2D_POINT_2F,
    to: D2D_POINT_2F,
    colors: [Color; 2],
    alpha: f32,
) -> Option<ID2D1LinearGradientBrush> {
    let stops = stops(target, colors, false)?;
    let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
        startPoint: from,
        endPoint: to,
    };
    // SAFETY: the gradient stops were created by the same target.
    unsafe {
        let brush = target
            .CreateLinearGradientBrush(&props, None, &stops)
            .ok()?;
        brush.SetOpacity(alpha);
        Some(brush)
    }
}

pub(crate) fn panel(target: &Target, rect: Rect, radius: f32, colors: [Color; 2]) {
    let from = D2D_POINT_2F {
        x: rect.x,
        y: rect.y,
    };
    let to = D2D_POINT_2F {
        x: rect.right(),
        y: rect.bottom(),
    };
    if let Some(brush) = ramp(target, from, to, colors, 1.) {
        let panel = D2D1_ROUNDED_RECT {
            rect: rect_f(rect),
            radiusX: radius,
            radiusY: radius,
        };
        // SAFETY: the rounded rectangle and brush are valid throughout the draw.
        unsafe { target.FillRoundedRectangle(&panel, &brush) };
    } else {
        fill(target, rect, radius, colors[0], 1.);
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Circle {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}

impl Circle {
    pub fn at(self, theta: f32) -> (f32, f32) {
        let (s, c) = theta.sin_cos();
        (self.x + self.r * c, self.y + self.r * s)
    }

    pub fn inset(self, pad: f32) -> Self {
        Self {
            r: self.r - pad,
            ..self
        }
    }

    fn point(self, theta: f32) -> D2D_POINT_2F {
        let (x, y) = self.at(theta);
        D2D_POINT_2F { x, y }
    }

    fn path(
        self,
        target: &Target,
        span: Range<f32>,
        wave: Option<(f32, f32)>,
    ) -> Option<ID2D1PathGeometry> {
        let filled = wave.is_some();
        // SAFETY: the factory and sink stay alive until the single figure has closed.
        unsafe {
            let path = target.GetFactory().ok()?.CreatePathGeometry().ok()?;
            let sink = path.Open().ok()?;
            let start = self.point(span.start);
            let end = self.point(span.end);
            sink.BeginFigure(
                start,
                if filled {
                    D2D1_FIGURE_BEGIN_FILLED
                } else {
                    D2D1_FIGURE_BEGIN_HOLLOW
                },
            );
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: end,
                size: D2D_SIZE_F {
                    width: self.r,
                    height: self.r,
                },
                rotationAngle: 0.,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if span.end - span.start > PI {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            if let Some((amplitude, phase)) = wave {
                wave_edge(&sink, end, start, amplitude, phase);
            }
            sink.EndFigure(if filled {
                D2D1_FIGURE_END_CLOSED
            } else {
                D2D1_FIGURE_END_OPEN
            });
            sink.Close().ok()?;
            Some(path)
        }
    }

    /// Clockwise arc in radians, with round ends and one continuous horizontal ramp.
    pub fn arc(
        self,
        target: &Target,
        span: Range<f32>,
        width: f32,
        colors: [Color; 2],
        alpha: f32,
    ) {
        if self.r <= 0. || span.end - span.start < 0.0001 || alpha < 0.005 {
            return;
        }
        let stroke = |ink: &ID2D1Brush| {
            if span.end - span.start >= 2. * PI {
                let ring = D2D1_ELLIPSE {
                    point: D2D_POINT_2F {
                        x: self.x,
                        y: self.y,
                    },
                    radiusX: self.r,
                    radiusY: self.r,
                };
                // SAFETY: the brush is live and the ellipse is copied during the call.
                unsafe { target.DrawEllipse(&ring, ink, width, None) };
            } else if let Some(path) = self.path(target, span, None) {
                let caps = round_caps(target);
                // SAFETY: geometry and stroke style belong to the target's factory.
                unsafe { target.DrawGeometry(&path, ink, width, caps.as_ref()) };
            }
        };
        if colors[0] == colors[1] {
            if let Some(ink) = brush(target, colors[0], alpha) {
                stroke(&ink);
            }
        } else if let Some(ink) = ramp(target, self.point(PI), self.point(0.), colors, alpha) {
            stroke(&ink);
        }
    }

    /// Fill between a horizontal waterline and the lower arc of the disc.
    pub fn liquid(
        self,
        target: &Target,
        level: f32,
        amplitude: f32,
        phase: f32,
        colors: [Color; 2],
        alpha: f32,
    ) {
        if self.r <= 0. || level <= 0. {
            return;
        }
        let angle = (1. - level.clamp(0., 1.) * 2.).asin();
        let bottom = self.point(PI * 0.5);
        let Some(brush) = ramp(
            target,
            self.point(angle),
            D2D_POINT_2F {
                x: self.point(angle).x,
                ..bottom
            },
            colors,
            alpha,
        ) else {
            return;
        };
        if level >= 1. {
            let area = D2D1_ELLIPSE {
                point: D2D_POINT_2F {
                    x: self.x,
                    y: self.y,
                },
                radiusX: self.r,
                radiusY: self.r,
            };
            // SAFETY: all resources are live and the brush belongs to this target.
            unsafe { target.FillEllipse(&area, &brush) };
        } else if let Some(path) = self.path(target, angle..PI - angle, Some((amplitude, phase))) {
            // SAFETY: the filled path and brush belong to this factory and target.
            unsafe { target.FillGeometry(&path, &brush, None) };
        }
    }
}

// Cubic Hermite interpolation keeps adjacent crests tangent. The envelope pins
// the ends to the glass, including when only a sliver of the disc is filled.
fn wave_edge(
    sink: &ID2D1GeometrySink,
    left: D2D_POINT_2F,
    right: D2D_POINT_2F,
    amplitude: f32,
    phase: f32,
) {
    const N: usize = 6;
    let step = (right.x - left.x) / N as f32;
    let sample = |i: usize| {
        let t = i as f32 / N as f32;
        let (s, c) = (t * PI * 2.4 + phase).sin_cos();
        let envelope = 4. * t * (1. - t);
        let y = left.y + amplitude * envelope * s;
        let dy = amplitude * (4. * (1. - 2. * t) * s + envelope * PI * 2.4 * c) / (N as f32 * 3.);
        (y, dy)
    };
    let (mut y, mut dy) = sample(0);
    for i in 1..=N {
        let x = left.x + step * i as f32;
        let (next, slope) = sample(i);
        let curve = D2D1_BEZIER_SEGMENT {
            point1: D2D_POINT_2F {
                x: x - 2. * step / 3.,
                y: y + dy,
            },
            point2: D2D_POINT_2F {
                x: x - step / 3.,
                y: next - slope,
            },
            point3: D2D_POINT_2F { x, y: next },
        };
        // SAFETY: the sink has an open filled figure and copies each segment.
        unsafe { sink.AddBezier(&curve) };
        (y, dy) = (next, slope);
    }
}
