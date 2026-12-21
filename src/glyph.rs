//! Built-in device silhouettes. The tray icon and the studio cards both call
//! these functions, so a mouse still reads as the same outline in both places.
//!
//! No image crate: callers that want an RgbaImage wrap the bytes themselves.

#[derive(Clone)]
pub struct Coverage {
    size: usize,
    scale: usize,
    values: Vec<u8>,
}

impl Coverage {
    pub fn new(size: usize, scale: usize) -> Self {
        let samples = size * scale;
        Self {
            size,
            scale,
            values: vec![0; samples * samples],
        }
    }

    fn set_span(&mut self, row: i32, x0: f64, x1: f64, value: u8) {
        let samples = self.size * self.scale;
        if row < 0 || row >= samples as i32 {
            return;
        }
        let start = ((x0 * self.scale as f64 - 0.5).ceil() as i32).clamp(0, samples as i32);
        let end = ((x1 * self.scale as f64 - 0.5).ceil() as i32).clamp(0, samples as i32);
        if end <= start {
            return;
        }
        let offset = row as usize * samples;
        for x in start..end {
            self.values[offset + x as usize] = value;
        }
    }

    pub fn rounded_rect(
        &mut self,
        cx: f64,
        cy: f64,
        width: f64,
        height: f64,
        radius: f64,
        erase: bool,
    ) {
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let left = cx - width / 2.0;
        let right = cx + width / 2.0;
        let top = cy - height / 2.0;
        let bottom = cy + height / 2.0;
        let radius = radius.max(0.0).min(width / 2.0).min(height / 2.0);
        let start = ((top * self.scale as f64 - 0.5).ceil() as i32).max(0);
        let end =
            ((bottom * self.scale as f64 - 0.5).ceil() as i32).min((self.size * self.scale) as i32);
        for row in start..end {
            let y = (row as f64 + 0.5) / self.scale as f64;
            let inset = if y < top + radius {
                let dy = top + radius - y;
                radius - (radius * radius - dy * dy).max(0.0).sqrt()
            } else if y > bottom - radius {
                let dy = y - (bottom - radius);
                radius - (radius * radius - dy * dy).max(0.0).sqrt()
            } else {
                0.0
            };
            self.set_span(row, left + inset, right - inset, u8::from(!erase));
        }
    }

    pub fn upper_ring(&mut self, cx: f64, cy: f64, outer: f64, inner: f64) {
        let start = (((cy - outer) * self.scale as f64 - 0.5).ceil() as i32).max(0);
        let end =
            ((cy * self.scale as f64 - 0.5).ceil() as i32).min((self.size * self.scale) as i32);
        for row in start..end {
            let y = (row as f64 + 0.5) / self.scale as f64;
            let dy = cy - y;
            if !(0.0..=outer).contains(&dy) {
                continue;
            }
            let outer_half = (outer * outer - dy * dy).max(0.0).sqrt();
            if dy < inner {
                let inner_half = (inner * inner - dy * dy).max(0.0).sqrt();
                self.set_span(row, cx - outer_half, cx - inner_half, 1);
                self.set_span(row, cx + inner_half, cx + outer_half, 1);
            } else {
                self.set_span(row, cx - outer_half, cx + outer_half, 1);
            }
        }
    }

    pub fn polygon(&mut self, points: &[(f64, f64)]) {
        if points.len() < 3 {
            return;
        }
        let min_y = points
            .iter()
            .map(|point| point.1)
            .fold(f64::INFINITY, f64::min);
        let max_y = points
            .iter()
            .map(|point| point.1)
            .fold(f64::NEG_INFINITY, f64::max);
        let start = ((min_y * self.scale as f64 - 0.5).ceil() as i32).max(0);
        let end =
            ((max_y * self.scale as f64 - 0.5).ceil() as i32).min((self.size * self.scale) as i32);
        for row in start..end {
            let y = (row as f64 + 0.5) / self.scale as f64;
            let mut crossings = Vec::new();
            for index in 0..points.len() {
                let (x1, y1) = points[index];
                let (x2, y2) = points[(index + 1) % points.len()];
                if (y1 > y) != (y2 > y) {
                    crossings.push(x1 + (y - y1) * (x2 - x1) / (y2 - y1));
                }
            }
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.chunks_exact(2) {
                self.set_span(row, pair[0], pair[1], 1);
            }
        }
    }

    /// Clockwise progress, starting at twelve o'clock.
    pub fn progress_ring(&mut self, fraction: f64) {
        use std::f64::consts::TAU;
        let width = self.size * self.scale;
        let radius = width as f64 * 0.5;
        let band = (radius * 0.72).powi(2)..radius * radius;
        for (i, v) in self.values.iter_mut().enumerate() {
            let x = (i % width) as f64 + 0.5 - radius;
            let y = (i / width) as f64 + 0.5 - radius;
            if band.contains(&(x * x + y * y))
                && (fraction >= 1. || x.atan2(-y).rem_euclid(TAU) < fraction * TAU)
            {
                *v = 1;
            }
        }
    }

    pub fn alpha(&self, x: usize, y: usize) -> f64 {
        let mut count = 0_u32;
        for sy in 0..self.scale {
            for sx in 0..self.scale {
                count += u32::from(
                    self.values
                        [(y * self.scale + sy) * self.size * self.scale + x * self.scale + sx],
                );
            }
        }
        f64::from(count) / (self.scale * self.scale) as f64
    }
}

// All four silhouettes share a 250-unit drawing grid. Round details scale with
// the body, rather than turning into square cutouts when enlarged in a card.
struct DeviceShape<'a> {
    coverage: &'a mut Coverage,
    cx: f64,
    top: f64,
    unit: f64,
}

impl DeviceShape<'_> {
    fn rounded(&mut self, rect: [f64; 4], radius: f64, erase: bool) {
        let [x, y, w, h] = rect;
        self.coverage.rounded_rect(
            self.cx + (x + w / 2.) * self.unit,
            self.top + (y + h / 2.) * self.unit,
            w * self.unit,
            h * self.unit,
            radius * self.unit,
            erase,
        );
    }

    fn outline(&mut self, start: (f64, f64), curves: &[[f64; 6]]) {
        let mut points = vec![start];
        let mut from = start;
        for &[x1, y1, x2, y2, x3, y3] in curves {
            // At the maximum 256px raster this keeps curve flattening below
            // a supersample, including the tight transitions into the grips.
            for step in 1..=24 {
                let t = f64::from(step) / 24.;
                let s = 1. - t;
                points.push((
                    s.powi(3) * from.0 + 3. * s * s * t * x1 + 3. * s * t * t * x2 + t.powi(3) * x3,
                    s.powi(3) * from.1 + 3. * s * s * t * y1 + 3. * s * t * t * y2 + t.powi(3) * y3,
                ));
            }
            from = (x3, y3);
        }
        for (x, y) in &mut points {
            *x = self.cx + *x * self.unit;
            *y = self.top + *y * self.unit;
        }
        self.coverage.polygon(&points);
    }
}

pub fn draw_shape(
    coverage: &mut Coverage,
    kind: &str,
    size: usize,
    glyph_top: f64,
    glyph_height: f64,
) {
    let mut shape = DeviceShape {
        coverage,
        cx: size as f64 / 2.,
        top: glyph_top,
        unit: glyph_height / 250.,
    };
    match kind {
        "headphone" => {
            shape.outline(
                (-103., 169.),
                &[
                    [-105., 145., -106., 108., -94., 77.],
                    [-79., 35., -44., 16., 0., 16.],
                    [44., 16., 79., 35., 94., 77.],
                    [106., 108., 105., 145., 103., 169.],
                    [96., 169., 88., 169., 81., 169.],
                    [83., 145., 83., 111., 74., 85.],
                    [63., 53., 34., 38., 0., 38.],
                    [-34., 38., -63., 53., -74., 85.],
                    [-83., 111., -83., 145., -81., 169.],
                ],
            );
            shape.rounded([-114., 130., 52., 96.], 25., false);
            shape.rounded([62., 130., 52., 96.], 25., false);
            shape.rounded([-73., 151., 8., 52.], 4., true);
            shape.rounded([65., 151., 8., 52.], 4., true);
        }
        "keyboard" => {
            shape.rounded([-122., 52., 244., 146.], 28., false);
            for row in 0..2 {
                for col in 0..5 {
                    shape.rounded(
                        [
                            -99. + f64::from(col) * 41.5,
                            76. + f64::from(row) * 36.,
                            32.,
                            23.,
                        ],
                        7.,
                        true,
                    );
                }
            }
            shape.rounded([-99., 148., 32., 23.], 7., true);
            shape.rounded([-57., 148., 114., 23.], 7., true);
            shape.rounded([67., 148., 32., 23.], 7., true);
        }
        "gamepad" => {
            shape.top += 20. * shape.unit;
            shape.outline(
                (-59., 29.),
                &[
                    [-83., 29., -96., 43., -103., 69.],
                    [-111., 99., -123., 151., -105., 169.],
                    [-87., 187., -69., 168., -48., 135.],
                    [-40., 124., -33., 123., -20., 123.],
                    [-7., 123., 7., 123., 20., 123.],
                    [33., 123., 40., 124., 48., 135.],
                    [69., 168., 87., 187., 105., 169.],
                    [123., 151., 111., 99., 103., 69.],
                    [96., 43., 83., 29., 59., 29.],
                    [36., 29., 31., 36., 18., 36.],
                    [6., 36., -6., 36., -18., 36.],
                    [-31., 36., -36., 29., -59., 29.],
                ],
            );
            shape.rounded([-66., 74., 44., 14.], 5., true);
            shape.rounded([-51., 59., 14., 44.], 5., true);
            for (dx, dy) in [(0., -1.), (1., 0.), (0., 1.), (-1., 0.)] {
                shape.rounded([41. + dx * 18., 74. + dy * 18., 14., 14.], 7., true);
            }
            shape.rounded([-10., 59., 20., 7.], 3.5, true);
        }
        _ => {
            shape.top += 10. * shape.unit;
            shape.outline(
                (0., 0.),
                &[
                    [-50., 0., -68., 32., -68., 87.],
                    [-70., 165., -60., 216., 0., 216.],
                    [60., 216., 70., 165., 68., 87.],
                    [68., 32., 50., 0., 0., 0.],
                ],
            );
            shape.rounded([-8., 25., 16., 40.], 8., true);
            shape.rounded([-49., 80., 98., 9.], 4.5, true);
        }
    }
}

fn raster(kind: &str, size: u32, top_ratio: f64, height_ratio: f64) -> (usize, Coverage) {
    let size = size.clamp(8, 256) as usize;
    let mut shape = Coverage::new(size, 4);
    let top = (size as f64 * top_ratio).max(0.3);
    let height = (size as f64 * height_ratio).max(4.0);
    draw_shape(&mut shape, kind, size, top, height);
    (size, shape)
}

/// Straight RGBA of the silhouette only, without a battery bar.
pub fn device_glyph_rgba(kind: &str, size: u32, color: [u8; 3]) -> (u32, Vec<u8>) {
    let (size, shape) = raster(kind, size, 0.04, 0.88);
    let mut bytes = vec![0_u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let alpha = (shape.alpha(x, y) * 255.0).round() as u8;
            let index = (y * size + x) * 4;
            bytes[index] = color[0];
            bytes[index + 1] = color[1];
            bytes[index + 2] = color[2];
            bytes[index + 3] = alpha;
        }
    }
    (size as u32, bytes)
}

/// Alpha mask of device_glyph_rgba, one byte per pixel.
pub fn glyph_alpha(kind: &str, size: u32) -> Vec<u8> {
    let (size, shape) = raster(kind, size, 0.04, 0.88);
    let mut alpha = vec![0_u8; size * size];
    for y in 0..size {
        for x in 0..size {
            alpha[y * size + x] = (shape.alpha(x, y) * 255.0).round() as u8;
        }
    }
    alpha
}
