//! Bounds-checked 2D graphics primitives for the RGB565 framebuffer.

use crate::graphics::color::Rgb565;
use crate::graphics::font5x7;
use crate::graphics::Framebuffer;

pub fn fill_rect(fb: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32, color: Rgb565) {
    if w <= 0 || h <= 0 {
        return;
    }
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(fb.width as i32);
    let y1 = (y + h).min(fb.height as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            fb.set_pixel(px, py, color);
        }
    }
}

pub fn draw_line(fb: &mut Framebuffer, mut x0: i32, mut y0: i32, x1: i32, y1: i32, color: Rgb565) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;

    loop {
        fb.set_pixel(x0, y0, color);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

pub fn draw_circle(fb: &mut Framebuffer, cx: i32, cy: i32, radius: i32, color: Rgb565) {
    if radius <= 0 {
        fb.set_pixel(cx, cy, color);
        return;
    }
    let mut x = radius;
    let mut y = 0;
    let mut err = 1 - x;

    while x >= y {
        fb.set_pixel(cx + x, cy + y, color);
        fb.set_pixel(cx + y, cy + x, color);
        fb.set_pixel(cx - y, cy + x, color);
        fb.set_pixel(cx - x, cy + y, color);
        fb.set_pixel(cx - x, cy - y, color);
        fb.set_pixel(cx - y, cy - x, color);
        fb.set_pixel(cx + y, cy - x, color);
        fb.set_pixel(cx + x, cy - y, color);

        y += 1;
        if err < 0 {
            err += 2 * y + 1;
        } else {
            x -= 1;
            err += 2 * (y - x) + 1;
        }
    }
}

pub fn draw_rect(fb: &mut Framebuffer, x: i32, y: i32, w: i32, h: i32, color: Rgb565) {
    if w <= 0 || h <= 0 {
        return;
    }
    draw_line(fb, x, y, x + w - 1, y, color);
    draw_line(fb, x, y + h - 1, x + w - 1, y + h - 1, color);
    draw_line(fb, x, y, x, y + h - 1, color);
    draw_line(fb, x + w - 1, y, x + w - 1, y + h - 1, color);
}

pub fn text_width(text: &str, scale: i32) -> i32 {
    if text.is_empty() || scale <= 0 {
        return 0;
    }
    (text.len() as i32) * 6 * scale - scale
}

pub fn draw_text(fb: &mut Framebuffer, x: i32, y: i32, text: &str, scale: i32, color: Rgb565) {
    if scale <= 0 {
        return;
    }
    let mut cursor_x = x;
    for ch in text.chars() {
        let glyph = font5x7::glyph(ch);
        for (col_idx, &col_bits) in glyph.iter().enumerate() {
            for row in 0..7 {
                if (col_bits & (1 << row)) != 0 {
                    fill_rect(
                        fb,
                        cursor_x + (col_idx as i32) * scale,
                        y + row * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
        cursor_x += 6 * scale;
    }
}

pub fn draw_text_centered(fb: &mut Framebuffer, y: i32, text: &str, scale: i32, color: Rgb565) {
    let w = text_width(text, scale);
    let x = ((fb.width as i32) - w) / 2;
    draw_text(fb, x, y, text, scale, color);
}
