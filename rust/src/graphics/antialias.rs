//! One-pixel coverage ramps at the edges of circular strokes.
use super::{color::Rgb565, Framebuffer};

fn coverage(distance: f32) -> u8 {
    ((0.5 - distance).clamp(0.0, 1.0) * 15.0 + 0.5) as u8
}

pub fn disc(fb: &mut Framebuffer, cx: i32, cy: i32, radius: i32, color: Rgb565) {
    for y in -radius..=radius {
        for x in -radius..=radius {
            let distance = ((x * x + y * y) as f32).sqrt() - radius as f32;
            fb.blend_pixel(cx + x, cy + y, color, coverage(distance));
        }
    }
}

/// Clockwise from noon. End angles beyond 360 degrees cross the top of the dial.
pub fn arc(
    fb: &mut Framebuffer,
    center: (i32, i32),
    radius: i32,
    width: i32,
    start: f32,
    end: f32,
    color: Rgb565,
) {
    if radius <= 0 || width <= 0 || end <= start {
        return;
    }
    let direction = |angle: f32| {
        let (sin, cos) = angle.to_radians().sin_cos();
        (sin, -cos)
    };
    let a = direction(start);
    let b = direction(end);
    let span = end - start;
    let half = width as f32 * 0.5;
    let r = radius as f32;
    let inner = (r - half - 0.5).max(0.0);
    let outer = r + half + 0.5;
    let limit = outer as i32;
    // Visit only the two strips intersecting the ring on each scanline.
    for dy in -limit..=limit {
        let y = dy as f32;
        let hi = (outer * outer - y * y).sqrt() as i32;
        let lo = (inner * inner - y * y).max(0.0).sqrt() as i32;
        for dx in (-hi..=-lo).chain(lo.max(1)..=hi) {
            let x = dx as f32;
            let after_start = a.0 * y - a.1 * x >= 0.0;
            let before_end = x * b.1 - y * b.0 >= 0.0;
            let inside = if span <= 180.0 {
                after_start && before_end
            } else {
                span >= 360.0 || after_start || before_end
            };
            let distance = if inside {
                ((x * x + y * y).sqrt() - r).abs()
            } else {
                let cap_squared = |(u, v): (f32, f32)| {
                    let sx = x - u * r;
                    let sy = y - v * r;
                    sx * sx + sy * sy
                };
                let nearest = cap_squared(a).min(cap_squared(b));
                if nearest > (half + 0.5) * (half + 0.5) {
                    continue;
                }
                nearest.sqrt()
            };
            fb.blend_pixel(
                center.0 + dx,
                center.1 + dy,
                color,
                coverage(distance - half),
            );
        }
    }
}

/// Round-ended stroke, retaining fractional endpoints for dial marks and hands.
pub fn stroke(fb: &mut Framebuffer, from: (f32, f32), to: (f32, f32), width: f32, color: Rgb565) {
    let (x, y) = from;
    let (dx, dy) = (to.0 - x, to.1 - y);
    let length_sq = dx * dx + dy * dy;
    let inv = if length_sq > 0.0 {
        length_sq.recip()
    } else {
        0.0
    };
    let radius = width * 0.5;
    let pad = radius + 0.5;
    for py in (y.min(to.1) - pad).floor() as i32..=(y.max(to.1) + pad) as i32 {
        for px in (x.min(to.0) - pad).floor() as i32..=(x.max(to.0) + pad) as i32 {
            let (u, v) = (px as f32 - x, py as f32 - y);
            let t = ((u * dx + v * dy) * inv).clamp(0.0, 1.0);
            let (sx, sy) = (u - t * dx, v - t * dy);
            let d2 = sx * sx + sy * sy;
            if d2 < pad * pad {
                fb.blend_pixel(px, py, color, coverage(d2.sqrt() - radius));
            }
        }
    }
}

/// Fill the interior in spans and blend only the four corner regions.
pub fn rounded_rect(
    fb: &mut Framebuffer,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: i32,
    color: Rgb565,
) {
    use super::primitives::fill_rect;
    let r = radius.min(w / 2).min(h / 2).max(0);
    fill_rect(fb, x, y + r, w, h - 2 * r, color);
    for j in 0..r {
        let dy = (r - j) as f32 - 0.5;
        for row in [y + j, y + h - 1 - j] {
            fill_rect(fb, x + r, row, w - 2 * r, 1, color);
            for i in 0..r {
                let dx = (r - i) as f32 - 0.5;
                let alpha = coverage((dx * dx + dy * dy).sqrt() - r as f32);
                fb.blend_pixel(x + i, row, color, alpha);
                fb.blend_pixel(x + w - 1 - i, row, color, alpha);
            }
        }
    }
}
