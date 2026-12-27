//! Motion & Steps screen (Index 4): Live QMI8658 bubble spirit level + pedometer.

use crate::graphics::dirty::{DirtyTracker, Rect};
use crate::graphics::Framebuffer;
use crate::graphics::{
    antialias::{arc, disc, rounded_rect},
    primitives::draw_line,
    typography::{LABEL, SECONDS},
};
use crate::input::gesture::GestureEvent;
use crate::os::app::{AppAction, ScreenApp, ScreenId, UiContext};
use crate::os::event::SystemEvent;
use crate::ui::theme;
use crate::ui::widgets::{draw_bezel_frame, draw_header, draw_page_dots};

const BTN_RESET_STEPS: Rect = Rect::new(146, 312, 120, 32);

pub struct MotionScreen {
    full_dirty: bool,
    last_render_ms: u64,
}

impl MotionScreen {
    pub const fn new() -> Self {
        Self {
            full_dirty: true,
            last_render_ms: 0,
        }
    }
}

impl ScreenApp for MotionScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Motion
    }

    fn on_resume(&mut self, _ctx: &UiContext) {
        self.full_dirty = true;
    }

    fn on_event(&mut self, ev: &SystemEvent, _ctx: &UiContext) -> AppAction {
        if let SystemEvent::Gesture(GestureEvent::Tap { x, y, .. }) = ev {
            if BTN_RESET_STEPS.contains(*x as i32, *y as i32) {
                self.full_dirty = true;
                return AppAction::ResetSteps;
            }
        }
        AppAction::None
    }

    fn on_tick(&mut self, ctx: &UiContext) -> bool {
        self.full_dirty || ctx.uptime_ms.saturating_sub(self.last_render_ms) >= 120
    }

    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, ctx: &UiContext) {
        fb.clear(theme::BG);
        draw_bezel_frame(
            fb,
            if ctx.imu_ready {
                theme::OK
            } else {
                theme::WARN
            },
        );
        draw_header(fb, "MOTION");

        // Spirit-level crosshair target (center shifted slightly up)
        let cx = theme::CENTER_X;
        let cy = 172;
        let r = 74;
        disc(fb, cx, cy, r, theme::SURFACE);
        arc(fb, (cx, cy), r, 2, 0.0, 360.0, theme::BORDER);
        arc(fb, (cx, cy), 24, 2, 0.0, 360.0, theme::SURFACE_ALT);
        draw_line(fb, cx - r, cy, cx + r, cy, theme::BORDER);
        draw_line(fb, cx, cy - r, cx, cy + r, theme::BORDER);

        if ctx.imu_ready {
            let bx = cx + (ctx.tilt_x * (r - 14) as f32) as i32;
            let by = cy + (ctx.tilt_y * (r - 14) as f32) as i32;
            let level = ctx.tilt_x.abs() < 0.12 && ctx.tilt_y.abs() < 0.12;
            disc(
                fb,
                bx,
                by,
                12,
                if level { theme::OK } else { theme::ACCENT },
            );
            disc(fb, bx, by, 5, theme::TEXT);
        } else {
            LABEL.centered(fb, 178, "IMU OFF", theme::WARN);
        }

        let steps_str = format!("{} / {}", ctx.steps, ctx.step_goal);
        let font = if SECONDS.width(&steps_str) <= 316 {
            &SECONDS
        } else {
            &LABEL
        };
        font.centered(fb, 280, &steps_str, theme::OK);

        // Progress bar
        let bar_w = 220;
        let bx0 = (theme::SCREEN_W - bar_w) / 2;
        rounded_rect(fb, bx0, 294, bar_w, 10, 5, theme::SURFACE_ALT);
        let pct = (ctx.steps as f32 / ctx.step_goal.max(1) as f32).clamp(0.0, 1.0);
        let fw = (pct * bar_w as f32) as i32;
        if fw > 0 {
            rounded_rect(fb, bx0, 294, fw.max(10), 10, 5, theme::OK);
        }

        // Reset button
        rounded_rect(
            fb,
            BTN_RESET_STEPS.x as i32,
            BTN_RESET_STEPS.y as i32,
            BTN_RESET_STEPS.w as i32,
            BTN_RESET_STEPS.h as i32,
            14,
            theme::SURFACE,
        );
        LABEL.centered(fb, 334, "RESET", theme::MUTED);

        draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
        dirty.mark_full();
        self.full_dirty = false;
        self.last_render_ms = ctx.uptime_ms;
    }

    fn on_pause(&mut self) {}
}
