//! Dual-style Watch Face screen (Home, Index 1) with live Battery & Step arcs.

use crate::graphics::antialias::{arc, disc, rounded_rect, stroke};
use crate::graphics::dirty::DirtyTracker;
use crate::graphics::primitives::draw_line;
use crate::graphics::typography::{CLOCK, LABEL, SECONDS};
use crate::graphics::Framebuffer;

use crate::input::gesture::GestureEvent;
use crate::os::app::{AppAction, FaceStyle, ScreenApp, ScreenId, UiContext};
use crate::os::clock::{ClockDateTime, ClockState};
use crate::os::event::SystemEvent;
use crate::ui::theme;
use crate::ui::widgets::draw_page_dots;

const CENTER: (i32, i32) = (theme::CENTER_X, theme::CENTER_Y);

pub struct WatchFaceScreen {
    last_clock: ClockState,
    last_style: FaceStyle,
    full_dirty: bool,
}

impl WatchFaceScreen {
    pub const fn new() -> Self {
        Self {
            last_clock: ClockState::Unavailable,
            last_style: FaceStyle::Digital,
            full_dirty: true,
        }
    }

    fn draw_clock_status(&self, fb: &mut Framebuffer, status: ClockState) {
        fb.clear(theme::BG);
        arc(fb, CENTER, 198, 1, 0.0, 360.0, theme::BORDER);
        LABEL.centered(fb, 98, "WIST OS", theme::ACCENT);
        CLOCK.centered(fb, 193, "--:--", theme::TEXT);
        let label = if status == ClockState::Unset {
            "CLOCK UNSET"
        } else {
            "CLOCK UNAVAILABLE"
        };
        LABEL.centered(fb, 242, label, theme::WARN);
        LABEL.centered(fb, 282, "SETTINGS / CLOCK", theme::MUTED);
        draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
    }

    fn draw_digital(&self, fb: &mut Framebuffer, ctx: &UiContext, time: ClockDateTime) {
        let ClockDateTime {
            hour: h,
            minute: m,
            second: s,
            ..
        } = time;
        fb.clear(theme::BG);
        arc(fb, CENTER, 198, 1, 0.0, 360.0, theme::BORDER);

        let goal = ctx.step_goal.max(1) as f32;
        let step_frac = (ctx.steps as f32 / goal).clamp(0.0, 1.0);
        arc(fb, CENTER, 190, 5, 0.0, 360.0, theme::SURFACE_ALT);
        if step_frac > 0.0 {
            arc(fb, CENTER, 190, 5, 0.0, step_frac * 360.0, theme::ACCENT);
        }

        if ctx.battery_mv > 0 {
            let bat_color = if ctx.battery_pct >= 50 {
                theme::OK
            } else if ctx.battery_pct >= 20 {
                theme::HIGHLIGHT
            } else {
                theme::WARN
            };
            let bat_span = (ctx.battery_pct as f32 * 0.6).max(3.0);
            arc(fb, CENTER, 178, 4, 330.0 - bat_span, 330.0, bat_color);
        }

        // Seconds sweep marker
        let sec_deg = (s as f32) * 6.0;
        arc(fb, CENTER, 172, 3, sec_deg, sec_deg + 8.0, theme::HIGHLIGHT);

        LABEL.centered(fb, 98, "WIST OS", theme::ACCENT);

        let hm_str = format!("{h:02}:{m:02}");
        CLOCK.centered(fb, 193, &hm_str, theme::TEXT);

        let s_str = format!(":{s:02}");
        SECONDS.centered(fb, 228, &s_str, theme::HIGHLIGHT);

        draw_line(fb, 96, 248, 316, 248, theme::BORDER);

        let steps_str = format!("{} STEPS", ctx.steps);
        LABEL.centered(fb, 276, &steps_str, theme::OK);

        let info_str = if ctx.battery_mv > 0 {
            format!("BAT {}%  BL {}%", ctx.battery_pct, ctx.backlight_pct)
        } else {
            format!(
                "{:02}/{:02}  BL {}%",
                time.month, time.day, ctx.backlight_pct
            )
        };
        let half_width = (LABEL.width(&info_str) / 2 + 14).max(104);
        rounded_rect(
            fb,
            CENTER.0 - half_width,
            293,
            half_width * 2,
            29,
            14,
            theme::SURFACE,
        );
        LABEL.centered(fb, 314, &info_str, theme::MUTED);

        // Animated toast pill (driven by AnimationScheduler)
        if ctx.toast_alpha > 0 {
            rounded_rect(fb, 136, 48, 140, 24, 12, theme::ACCENT);
            LABEL.centered(fb, 67, "SAVED", theme::BG);
        }

        draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
    }

    fn draw_analog(&self, fb: &mut Framebuffer, ctx: &UiContext, h: u8, m: u8, s: u8) {
        fb.clear(theme::BG);
        arc(fb, CENTER, 198, 1, 0.0, 360.0, theme::BORDER);
        let radial = |degrees: f32, length: f32| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            (
                CENTER.0 as f32 + length * sin,
                CENTER.1 as f32 - length * cos,
            )
        };
        for tick in 0..60 {
            let angle = tick as f32 * 6.0;
            let (inner, width, color) = if tick == 30 {
                // Leave room above six o'clock for the navigation dots.
                (181.0, 4.0, theme::TEXT)
            } else if tick % 15 == 0 {
                (169.0, 4.0, theme::TEXT)
            } else if tick % 5 == 0 {
                (175.0, 3.0, theme::MUTED)
            } else {
                (184.0, 1.5, theme::BORDER)
            };
            stroke(fb, radial(angle, inner), radial(angle, 189.0), width, color);
        }
        LABEL.centered(fb, 121, "WIST OS", theme::MUTED);
        let status = if ctx.battery_mv > 0 {
            format!("{}%", ctx.battery_pct)
        } else {
            format!("{}", ctx.steps)
        };
        let half = (LABEL.width(&status) / 2 + 12).max(38);
        rounded_rect(fb, CENTER.0 - half, 273, half * 2, 30, 15, theme::SURFACE);
        LABEL.centered(fb, 295, &status, theme::OK);

        // Paint hands above the dial so the battery readout never cuts a hand in two.
        let seconds = f32::from(s);
        let minutes = f32::from(m) + seconds / 60.0;
        let hours = f32::from(h % 12) + minutes / 60.0;
        let pivot = radial(0.0, 0.0);
        stroke(fb, pivot, radial(hours * 30.0, 96.0), 8.0, theme::TEXT);
        stroke(fb, pivot, radial(minutes * 6.0, 142.0), 5.0, theme::ACCENT);
        stroke(
            fb,
            radial(seconds * 6.0, -24.0),
            radial(seconds * 6.0, 162.0),
            2.0,
            theme::HIGHLIGHT,
        );
        disc(fb, CENTER.0, CENTER.1, 8, theme::HIGHLIGHT);
        disc(fb, CENTER.0, CENTER.1, 4, theme::BG);
        draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
    }
}

impl ScreenApp for WatchFaceScreen {
    fn id(&self) -> ScreenId {
        ScreenId::WatchFace
    }

    fn on_resume(&mut self, ctx: &UiContext) {
        self.full_dirty = true;
        self.last_style = ctx.face_style;
    }

    fn on_event(&mut self, ev: &SystemEvent, ctx: &UiContext) -> AppAction {
        match ev {
            SystemEvent::Gesture(GestureEvent::Tap { .. }) => {
                self.full_dirty = true;
                AppAction::ToggleFaceStyle
            }
            SystemEvent::Gesture(GestureEvent::LongPress { .. }) => {
                let next_bl = if ctx.backlight_pct > 25 { 20 } else { 55 };
                AppAction::SetBacklight(next_bl)
            }
            _ => AppAction::None,
        }
    }

    fn on_tick(&mut self, ctx: &UiContext) -> bool {
        ctx.clock != self.last_clock || ctx.face_style != self.last_style || self.full_dirty
    }

    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, ctx: &UiContext) {
        if self.on_tick(ctx) {
            match (ctx.clock, ctx.face_style) {
                (ClockState::Valid(time), FaceStyle::Digital) => self.draw_digital(fb, ctx, time),
                (ClockState::Valid(time), FaceStyle::Analog) => {
                    self.draw_analog(fb, ctx, time.hour, time.minute, time.second)
                }
                (status, _) => self.draw_clock_status(fb, status),
            }
            dirty.mark_full();
            self.full_dirty = false;
            self.last_clock = ctx.clock;
            self.last_style = ctx.face_style;
        }
    }

    fn on_pause(&mut self) {}
}
