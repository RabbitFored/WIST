//! Visual acceptance test suite for W.I.S.T. OS P0.3.1-Rust.
//!
//! Preserves the exact P0.3-Rust test sequence and boot screen, and adds a
//! tiny 16x16 partial-region LCD heartbeat dot updated by the main loop.

use crate::drivers::display::{self, Spd2010Display};
use crate::error::Result;
use crate::graphics::color::Rgb565;
use crate::graphics::primitives::{
    draw_circle, draw_line, draw_rect, draw_text_centered, fill_rect,
};
use crate::graphics::Framebuffer;
use crate::hal::usb_serial::write_line;

/// Position/size of the physical main-loop heartbeat indicator (bottom center,
/// inside the round bezel and well clear of `DISPLAY ONLINE` at y=286).
pub const HB_DOT_X: u16 = 198;
pub const HB_DOT_Y: u16 = 336;
pub const HB_DOT_SIZE: u16 = 16;

#[derive(Debug, Clone, Copy)]
pub struct DisplayTestStats {
    pub init_ms: u64,
    pub last_flush_ms: u64,
    pub avg_flush_ms: u64,
    pub patterns_rendered: u32,
}

fn render_color_bars(fb: &mut Framebuffer) {
    let palette = [
        Rgb565::WHITE,
        Rgb565::YELLOW,
        Rgb565::CYAN,
        Rgb565::GREEN,
        Rgb565::MAGENTA,
        Rgb565::RED,
        Rgb565::BLUE,
        Rgb565::BLACK,
    ];
    let bar_w = (fb.width as i32) / (palette.len() as i32);
    for (i, &c) in palette.iter().enumerate() {
        let x = (i as i32) * bar_w;
        let w = if i == palette.len() - 1 {
            (fb.width as i32) - x
        } else {
            bar_w
        };
        fill_rect(fb, x, 0, w, fb.height as i32, c);
    }
}

fn render_checkerboard_and_grid(fb: &mut Framebuffer) {
    fb.clear(Rgb565::BLACK);
    let cell = 24;
    let rows = (fb.height as i32 + cell - 1) / cell;
    let cols = (fb.width as i32 + cell - 1) / cell;
    for r in 0..rows {
        for c in 0..cols {
            if (r + c) % 2 == 0 {
                fill_rect(fb, c * cell, r * cell, cell, cell, Rgb565::DARK_GREY);
            }
        }
    }
    for x in (0..fb.width as i32).step_by(cell as usize) {
        draw_line(fb, x, 0, x, fb.height as i32 - 1, Rgb565::CYAN);
    }
    for y in (0..fb.height as i32).step_by(cell as usize) {
        draw_line(fb, 0, y, fb.width as i32 - 1, y, Rgb565::CYAN);
    }
    draw_rect(fb, 0, 0, fb.width as i32, fb.height as i32, Rgb565::WHITE);
}

fn render_circles_and_crosshairs(fb: &mut Framebuffer) {
    fb.clear(Rgb565::BLACK);
    let cx = (fb.width as i32) / 2;
    let cy = (fb.height as i32) / 2;

    draw_line(fb, 0, cy, fb.width as i32 - 1, cy, Rgb565::DARK_GREY);
    draw_line(fb, cx, 0, cx, fb.height as i32 - 1, Rgb565::DARK_GREY);

    let rings = [
        (200, Rgb565::RED),
        (170, Rgb565::AMBER),
        (140, Rgb565::YELLOW),
        (110, Rgb565::GREEN),
        (80, Rgb565::CYAN),
        (50, Rgb565::BLUE),
        (20, Rgb565::WHITE),
    ];
    for (r, c) in rings {
        draw_circle(fb, cx, cy, r, c);
    }
    draw_line(fb, cx - 16, cy, cx + 16, cy, Rgb565::WHITE);
    draw_line(fb, cx, cy - 16, cx, cy + 16, Rgb565::WHITE);
}

pub fn render_boot_screen(fb: &mut Framebuffer) {
    fb.clear(Rgb565::BLACK);
    let cx = (fb.width as i32) / 2;
    let cy = (fb.height as i32) / 2;

    draw_circle(fb, cx, cy, 198, Rgb565::CYAN);
    draw_circle(fb, cx, cy, 190, Rgb565::DARK_GREY);
    draw_line(fb, 76, 178, 336, 178, Rgb565::DARK_GREY);
    draw_line(fb, 76, 266, 336, 266, Rgb565::DARK_GREY);

    draw_text_centered(fb, 118, "WIST", 6, Rgb565::CYAN);
    draw_text_centered(fb, 198, "MANDEVILLA", 3, Rgb565::WHITE);
    draw_text_centered(fb, 232, "P0.4-RUST", 2, Rgb565::AMBER);
    draw_text_centered(fb, 286, "TOUCH READY", 2, Rgb565::GREEN);

    // Subtle border around the partial-region main-loop heartbeat indicator.
    draw_rect(
        fb,
        HB_DOT_X as i32 - 2,
        HB_DOT_Y as i32 - 2,
        HB_DOT_SIZE as i32 + 4,
        HB_DOT_SIZE as i32 + 4,
        Rgb565::DARK_GREY,
    );
}

/// Updates only the 16x16 heartbeat dot over QSPI (512 bytes, < 1 ms).
pub fn update_heartbeat_dot(disp: &mut Spd2010Display, on: bool) -> Result<()> {
    let color = if on { Rgb565::GREEN } else { Rgb565::DARK_GREY };
    disp.fill_rect_partial(HB_DOT_X, HB_DOT_Y, HB_DOT_SIZE, HB_DOT_SIZE, color)
}

/// Runs the full acceptance sequence while calling `on_tick` during dwells.
pub fn run_sequence<F>(
    disp: &mut Spd2010Display,
    fb: &mut Framebuffer,
    mut on_tick: F,
) -> DisplayTestStats
where
    F: FnMut(u64),
{
    let steps: [(&str, u64, fn(&mut Framebuffer)); 9] = [
        ("FILL_BLACK", 500, |f| f.clear(Rgb565::BLACK)),
        ("FILL_RED", 650, |f| f.clear(Rgb565::RED)),
        ("FILL_GREEN", 650, |f| f.clear(Rgb565::GREEN)),
        ("FILL_BLUE", 650, |f| f.clear(Rgb565::BLUE)),
        ("FILL_WHITE", 650, |f| f.clear(Rgb565::WHITE)),
        ("COLOR_BARS", 900, render_color_bars),
        ("CHECKER_GRID", 900, render_checkerboard_and_grid),
        ("CONCENTRIC_CROSSHAIR", 1000, render_circles_and_crosshairs),
        ("BOOT_SCREEN", 0, render_boot_screen),
    ];

    write_line(&format!(
        "@WIST DISPLAY BEGIN res={}x{} init_ms={} backlight_pct={}",
        display::WIDTH,
        display::HEIGHT,
        disp.init_time_ms,
        disp.backlight_percent()
    ));

    let mut total_flush_ms = 0u64;
    let mut last_flush_ms = 0u64;
    let mut count = 0u32;

    for (name, dwell_ms, draw) in steps {
        draw(fb);
        match disp.flush_framebuffer(fb) {
            Ok(ms) => {
                total_flush_ms += ms;
                last_flush_ms = ms;
                count += 1;
                write_line(&format!(
                    "@WIST DISPLAY STEP name={name} flush_ms={ms} status=ok"
                ));
            }
            Err(e) => {
                write_line(&format!(
                    "@WIST DISPLAY STEP name={name} status=error msg={e}"
                ));
            }
        }
        on_tick(dwell_ms);
    }

    let avg_flush_ms = if count > 0 {
        total_flush_ms / count as u64
    } else {
        0
    };
    write_line(&format!(
        "@WIST DISPLAY END patterns={count} avg_flush_ms={avg_flush_ms} last_flush_ms={last_flush_ms}"
    ));

    DisplayTestStats {
        init_ms: disp.init_time_ms,
        last_flush_ms,
        avg_flush_ms,
        patterns_rendered: count,
    }
}
