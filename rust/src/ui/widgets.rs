//! Reusable zero-allocation native Rust UI widgets for WIST OS P0.5.

use crate::graphics::antialias::{arc, disc, rounded_rect, stroke};
use crate::graphics::color::Rgb565;
use crate::graphics::dirty::Rect;
use crate::graphics::primitives::fill_rect;
use crate::graphics::typography::{LABEL, SMALL};
use crate::graphics::Framebuffer;
use crate::os::app::ScreenId;
use crate::ui::theme;

/// Draws the outer subtle round bezel frame shared across screens.
pub fn draw_bezel_frame(fb: &mut Framebuffer, accent: Rgb565) {
    arc(
        fb,
        (theme::CENTER_X, theme::CENTER_Y),
        198,
        1,
        0.0,
        360.0,
        accent,
    );
    arc(
        fb,
        (theme::CENTER_X, theme::CENTER_Y),
        192,
        1,
        0.0,
        360.0,
        theme::BORDER,
    );
}

/// Draws the carousel indicator at the bottom inside the round bezel.
pub fn draw_page_dots(fb: &mut Framebuffer, active_idx: usize, total: usize) {
    let spacing = 18;
    let y = if active_idx == ScreenId::WatchFace.index() {
        theme::PAGE_DOTS_Y - 5
    } else {
        theme::PAGE_DOTS_Y
    };
    let total_w = ((total.saturating_sub(1)) as i32) * spacing;
    let start_x = theme::CENTER_X - total_w / 2;
    for i in 0..total {
        let cx = start_x + (i as i32) * spacing;
        let color = if i == active_idx {
            theme::ACCENT
        } else {
            theme::BORDER
        };
        let r = if i == active_idx { 5 } else { 3 };
        disc(fb, cx, y, r, color);
    }
}

pub fn draw_header(fb: &mut Framebuffer, title: &str) {
    LABEL.centered(fb, 60, title, theme::ACCENT);
}

pub fn draw_list_row(fb: &mut Framebuffer, y: i32, label: &str, value: &str, value_color: Rgb565) {
    fill_rect(fb, 58, y, 296, 30, theme::BG);
    rounded_rect(fb, 58, y, 296, 30, 8, theme::SURFACE);
    LABEL.draw(fb, 70, y + 22, label, theme::MUTED);
    let available = 262 - LABEL.width(label);
    let (font, baseline) = if LABEL.width(value) <= available {
        (&LABEL, y + 22)
    } else {
        (&SMALL, y + 20)
    };
    let value = font.fitted(value, available);
    font.draw(fb, 342 - font.width(&value), baseline, &value, value_color);
}

pub struct IconTile {
    pub rect: Rect,
    pub label: &'static str,
    pub accent: Rgb565,
    pub pressed: bool,
    pub target: ScreenId,
}

impl IconTile {
    pub const fn new(
        x: i16,
        y: i16,
        w: u16,
        h: u16,
        label: &'static str,
        accent: Rgb565,
        target: ScreenId,
    ) -> Self {
        Self {
            rect: Rect::new(x, y, w, h),
            label,
            accent,
            pressed: false,
            target,
        }
    }

    pub fn draw(&self, fb: &mut Framebuffer) {
        let bg = if self.pressed {
            theme::SURFACE_ALT
        } else {
            theme::SURFACE
        };
        let x = self.rect.x as i32;
        let y = self.rect.y as i32;
        let w = self.rect.w as i32;
        let h = self.rect.h as i32;
        fill_rect(fb, x, y, w, h, theme::BG);
        rounded_rect(fb, x, y, w, h, 18, bg);
        let cx = x + w / 2;
        let cy = y + 25;
        let point = |dx: i32, dy: i32| ((cx + dx) as f32, (cy + dy) as f32);
        let line = |fb: &mut Framebuffer, x1, y1, x2, y2| {
            stroke(fb, point(x1, y1), point(x2, y2), 2.5, self.accent)
        };
        let ring = |fb: &mut Framebuffer, r| arc(fb, (cx, cy), r, 2, 0.0, 360.0, self.accent);
        match self.target {
            ScreenId::WatchFace => {
                ring(fb, 15);
                line(fb, 0, -9, 0, 0);
                line(fb, 0, 0, 7, 4);
            }
            ScreenId::Stopwatch => {
                ring(fb, 13);
                line(fb, -4, -17, 4, -17);
                line(fb, 0, 0, 6, -6);
                line(fb, 10, -10, 13, -13);
            }
            ScreenId::Motion => {
                ring(fb, 14);
                line(fb, -18, 0, -8, 0);
                line(fb, 8, 0, 18, 0);
                disc(fb, cx + 3, cy - 4, 4, self.accent);
            }
            ScreenId::Radar => {
                ring(fb, 15);
                ring(fb, 8);
                line(fb, 0, 0, 11, -11);
                disc(fb, cx - 7, cy + 6, 3, self.accent);
            }
            ScreenId::Settings => {
                for (dy, dx) in [(-10, -6), (0, 6), (10, -2)] {
                    line(fb, -14, dy, 14, dy);
                    disc(fb, cx + dx, cy + dy, 4, self.accent);
                    disc(fb, cx + dx, cy + dy, 2, bg);
                }
            }
            ScreenId::Diagnostics => {
                let points = [(-17, 0), (-9, 0), (-4, -13), (4, 13), (9, 0), (17, 0)];
                for pair in points.windows(2) {
                    line(fb, pair[0].0, pair[0].1, pair[1].0, pair[1].1);
                }
            }
            ScreenId::Launcher => {}
        }
        LABEL.draw(
            fb,
            cx - LABEL.width(self.label) / 2,
            y + h - 11,
            self.label,
            theme::TEXT,
        );
    }
}

pub struct Slider {
    pub rect: Rect,
    pub min: u8,
    pub max: u8,
}

impl Slider {
    pub const fn new(x: i16, y: i16, w: u16, h: u16, min: u8, max: u8) -> Self {
        Self {
            rect: Rect::new(x, y, w, h),
            min,
            max,
        }
    }

    pub fn value_from_x(&self, px: u16) -> u8 {
        let rel = (px as i32 - self.rect.x as i32).clamp(0, self.rect.w as i32);
        let span = (self.max - self.min) as i32;
        (self.min as i32 + (rel * span) / (self.rect.w.max(1) as i32)) as u8
    }

    pub fn draw(&self, fb: &mut Framebuffer, value: u8) {
        let x = self.rect.x as i32;
        let y = self.rect.y as i32;
        let w = self.rect.w as i32;
        let h = self.rect.h as i32;
        let track_y = y + h / 2 - 5;
        rounded_rect(fb, x, track_y, w, 10, 5, theme::SURFACE_ALT);
        let clamped = value.clamp(self.min, self.max);
        let span = (self.max - self.min).max(1) as i32;
        let fill_w = ((clamped - self.min) as i32 * w) / span;
        if fill_w > 0 {
            rounded_rect(fb, x, track_y, fill_w.max(10), 10, 5, theme::ACCENT);
        }
        let knob_x = x + fill_w.clamp(10, w - 10);
        disc(fb, knob_x, y + h / 2, 14, theme::TEXT);
        disc(fb, knob_x, y + h / 2, 6, theme::ACCENT);
    }
}
