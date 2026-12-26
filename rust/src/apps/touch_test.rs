//! Minimal First-Touch visual overlay for W.I.S.T. OS P0.4-Rust.
//!
//! Draws a small 12x12 cyan touch dot using partial-region QSPI updates and
//! restores the exact underlying pixels from the PSRAM `Framebuffer` when the
//! touch moves or lifts. Stays clear of the 16x16 heartbeat dot at (198, 336).

use crate::apps::display_test::{HB_DOT_SIZE, HB_DOT_X, HB_DOT_Y};
use crate::drivers::display::{self, Spd2010Display};
use crate::drivers::touch::TouchPoint;
use crate::graphics::color::Rgb565;
use crate::graphics::Framebuffer;

const DOT_SIZE: u16 = 12;
const HALF_DOT: i32 = (DOT_SIZE / 2) as i32;

pub struct TouchOverlay {
    last_rect: Option<(u16, u16)>,
}

impl TouchOverlay {
    pub fn new() -> Self {
        Self { last_rect: None }
    }

    fn dot_origin(pt: TouchPoint) -> (u16, u16) {
        let max_x = (display::WIDTH as u16).saturating_sub(DOT_SIZE);
        let max_y = (display::HEIGHT as u16).saturating_sub(DOT_SIZE);
        let x = (pt.x as i32 - HALF_DOT).clamp(0, max_x as i32) as u16;
        let y = (pt.y as i32 - HALF_DOT).clamp(0, max_y as i32) as u16;
        (x, y)
    }

    fn overlaps_heartbeat(x: u16, y: u16) -> bool {
        let x2 = x + DOT_SIZE;
        let y2 = y + DOT_SIZE;
        let hx1 = HB_DOT_X.saturating_sub(3);
        let hy1 = HB_DOT_Y.saturating_sub(3);
        let hx2 = HB_DOT_X + HB_DOT_SIZE + 3;
        let hy2 = HB_DOT_Y + HB_DOT_SIZE + 3;
        x < hx2 && x2 > hx1 && y < hy2 && y2 > hy1
    }

    pub fn update(
        &mut self,
        disp: &mut Spd2010Display,
        fb: &Framebuffer,
        pt: Option<TouchPoint>,
    ) {
        if let Some((lx, ly)) = self.last_rect.take() {
            let _ = disp.blit_rect_partial(lx, ly, DOT_SIZE, DOT_SIZE, fb);
        }
        if let Some(p) = pt {
            let (nx, ny) = Self::dot_origin(p);
            if !Self::overlaps_heartbeat(nx, ny) {
                let _ = disp.fill_rect_partial(nx, ny, DOT_SIZE, DOT_SIZE, Rgb565::CYAN);
                self.last_rect = Some((nx, ny));
            }
        }
    }
}
