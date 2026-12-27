//! Stopwatch (with laps) & Countdown Timer screen (Index 3) + audio chime.

use crate::graphics::dirty::{DirtyTracker, Rect};
use crate::graphics::Framebuffer;
use crate::graphics::{
    antialias::{arc, rounded_rect},
    typography::{LABEL, SECONDS, TIMER},
};
use crate::input::gesture::GestureEvent;
use crate::os::app::{AppAction, MediaState, ScreenApp, ScreenId, UiContext};
use crate::os::event::SystemEvent;
use crate::os::timer::Timer;
use crate::ui::theme;
use crate::ui::widgets::{draw_bezel_frame, draw_header, draw_page_dots};

const BTN_MODE: Rect = Rect::new(136, 74, 140, 30);
const BTN_START: Rect = Rect::new(76, 240, 124, 46);
const BTN_AUX: Rect = Rect::new(212, 240, 124, 46); // LAP (SW) or RESET (TMR)
const BTN_RESET: Rect = Rect::new(126, 298, 160, 32);

const BTN_LISTEN: Rect = Rect::new(80, 337, 120, 32);
const BTN_MEDIA: Rect = Rect::new(212, 337, 120, 32);
const KEYS: [&str; 12] = [
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "DEL", "0", "SET",
];

fn keypad_button(index: usize) -> Rect {
    Rect::new(
        72 + (index % 3) as i16 * 92,
        124 + (index / 3) as i16 * 49,
        84,
        43,
    )
}

fn button(fb: &mut Framebuffer, rect: Rect, text: &str, color: crate::graphics::color::Rgb565) {
    let (x, y, w, h) = (
        i32::from(rect.x),
        i32::from(rect.y),
        i32::from(rect.w),
        i32::from(rect.h),
    );
    rounded_rect(fb, x, y, w, h, 12, theme::SURFACE_ALT);
    LABEL.draw(
        fb,
        x + (w - LABEL.width(text)) / 2,
        y + h / 2 + 7,
        text,
        color,
    );
}

#[derive(Default)]
struct DurationEntry {
    digits: u16,
    count: u8,
    invalid: bool,
}

impl DurationEntry {
    fn input(&mut self, digit: u16) {
        if self.count < 4 {
            self.digits = self.digits * 10 + digit;
            self.count += 1;
            self.invalid = false;
        }
    }

    fn duration_ms(&self) -> Option<u64> {
        let seconds = self.digits % 100;
        (self.digits != 0 && seconds < 60)
            .then_some(u64::from(self.digits / 100 * 60 + seconds) * 1000)
    }
}

pub struct StopwatchScreen {
    timer_mode: bool,
    timer: Timer,
    preset_ms: u64,
    laps: [Option<u64>; 2],
    last_shown_ds: u64,
    full_dirty: bool,
    entry: Option<DurationEntry>,
    last_io: (&'static str, MediaState),
}

impl StopwatchScreen {
    pub const fn new() -> Self {
        Self {
            timer_mode: false,
            timer: Timer::new(),
            preset_ms: 60_000,
            laps: [None, None],
            last_shown_ds: u64::MAX,
            full_dirty: true,
            entry: None,
            last_io: ("", MediaState::Idle),
        }
    }

    pub fn start_countdown(&mut self, now_ms: u64) -> bool {
        if !self.timer_mode || self.entry.is_some() || self.timer.is_running() {
            return false;
        }
        self.timer.toggle(now_ms, Some(self.preset_ms));
        self.full_dirty = true;
        true
    }

    pub fn take_countdown_alert(&mut self, now_ms: u64) -> bool {
        if self.timer_mode && self.timer.take_expiration(now_ms, self.preset_ms) {
            self.full_dirty = true;
            return true;
        }
        false
    }

    fn fmt_ms(ms: u64) -> String {
        let total_s = ms / 1_000;
        let mins = total_s / 60;
        let secs = total_s % 60;
        let tenths = (ms % 1_000) / 100;
        format!("{mins:02}:{secs:02}.{tenths}")
    }
}

impl ScreenApp for StopwatchScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Stopwatch
    }

    fn on_resume(&mut self, _ctx: &UiContext) {
        self.full_dirty = true;
    }

    fn on_event(&mut self, ev: &SystemEvent, ctx: &UiContext) -> AppAction {
        if let SystemEvent::Gesture(GestureEvent::Tap { x, y, .. }) = ev {
            let px = *x as i32;
            let py = *y as i32;
            if let Some(entry) = &mut self.entry {
                self.full_dirty = true;
                if BTN_MODE.contains(px, py) {
                    self.entry = None;
                } else if let Some(key) =
                    (0..KEYS.len()).find(|&key| keypad_button(key).contains(px, py))
                {
                    match key {
                        9 => {
                            entry.digits /= 10;
                            entry.count = entry.count.saturating_sub(1);
                            entry.invalid = false;
                        }
                        11 => {
                            if let Some(duration) = entry.duration_ms() {
                                self.preset_ms = duration;
                                self.timer = Timer::new();
                                self.entry = None;
                            } else {
                                entry.invalid = true;
                            }
                        }
                        10 => entry.input(0),
                        _ => entry.input(key as u16 + 1),
                    }
                }
                return AppAction::None;
            }
            if self.timer_mode && BTN_MEDIA.contains(px, py) {
                return AppAction::MediaControl;
            }
            if self.timer_mode && BTN_LISTEN.contains(px, py) && !self.timer.is_running() {
                return AppAction::ListenForTimer;
            }
            if BTN_MODE.contains(px, py) {
                self.timer_mode = !self.timer_mode;
                self.timer = Timer::new();
                self.laps = [None, None];
                self.full_dirty = true;
                return AppAction::PlayTick;
            } else if BTN_START.contains(px, py) {
                if !self.start_countdown(ctx.uptime_ms) {
                    self.timer
                        .toggle(ctx.uptime_ms, self.timer_mode.then_some(self.preset_ms));
                }
                self.full_dirty = true;
                return AppAction::PlayTick;
            } else if BTN_AUX.contains(px, py) {
                if !self.timer_mode && self.timer.is_running() {
                    self.laps[1] = self.laps[0];
                    self.laps[0] = Some(self.timer.elapsed(ctx.uptime_ms));
                    self.full_dirty = true;
                    return AppAction::PlayTick;
                } else {
                    self.timer = Timer::new();
                    self.laps = [None, None];
                    self.full_dirty = true;
                }
            } else if BTN_RESET.contains(px, py) {
                if self.timer_mode {
                    if !self.timer.is_running() {
                        self.entry = Some(DurationEntry::default());
                    }
                } else {
                    self.timer = Timer::new();
                    self.laps = [None, None];
                }
                self.full_dirty = true;
            }
        }
        AppAction::None
    }

    fn on_tick(&mut self, ctx: &UiContext) -> bool {
        let ds = self.timer.elapsed(ctx.uptime_ms) / 100;
        self.full_dirty
            || (self.entry.is_none() && ds != self.last_shown_ds)
            || (self.timer_mode && (ctx.voice_status, ctx.media_state) != self.last_io)
    }

    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, ctx: &UiContext) {
        let elapsed_ms = self.timer.elapsed(ctx.uptime_ms);
        let running = self.timer.is_running();
        fb.clear(theme::BG);
        self.last_io = (ctx.voice_status, ctx.media_state);
        if let Some(entry) = &self.entry {
            draw_bezel_frame(fb, theme::ACCENT);
            draw_header(fb, "SET TIMER");
            button(fb, BTN_MODE, "CANCEL", theme::MUTED);
            LABEL.centered(
                fb,
                116,
                &format!("{:02}:{:02}", entry.digits / 100, entry.digits % 100),
                theme::TEXT,
            );
            for (index, key) in KEYS.iter().enumerate() {
                button(
                    fb,
                    keypad_button(index),
                    key,
                    if index == 11 { theme::OK } else { theme::TEXT },
                );
            }
            LABEL.centered(
                fb,
                346,
                if entry.invalid {
                    "ENTER 00:01 - 99:59"
                } else {
                    "MINUTES : SECONDS"
                },
                theme::MUTED,
            );
            dirty.mark_full();
            self.full_dirty = false;
            return;
        }
        let done = self.timer_mode && elapsed_ms >= self.preset_ms;
        draw_bezel_frame(fb, if done { theme::OK } else { theme::HIGHLIGHT });
        draw_header(
            fb,
            if self.timer_mode {
                "TIMER"
            } else {
                "STOPWATCH"
            },
        );

        let frac = if self.timer_mode {
            1.0 - (elapsed_ms as f32 / self.preset_ms as f32).clamp(0.0, 1.0)
        } else {
            ((elapsed_ms % 60_000) as f32) / 60_000.0
        };
        arc(
            fb,
            (theme::CENTER_X, theme::CENTER_Y),
            188,
            6,
            0.0,
            360.0,
            theme::SURFACE_ALT,
        );
        if frac > 0.01 {
            arc(
                fb,
                (theme::CENTER_X, theme::CENTER_Y),
                188,
                6,
                0.0,
                frac * 360.0,
                if done { theme::OK } else { theme::HIGHLIGHT },
            );
        }

        rounded_rect(
            fb,
            BTN_MODE.x as i32,
            BTN_MODE.y as i32,
            BTN_MODE.w as i32,
            BTN_MODE.h as i32,
            15,
            theme::SURFACE,
        );
        LABEL.centered(
            fb,
            96,
            if self.timer_mode {
                "SW / [TMR]"
            } else {
                "[SW] / TMR"
            },
            theme::ACCENT,
        );

        let show_ms = if self.timer_mode {
            self.preset_ms.saturating_sub(elapsed_ms)
        } else {
            elapsed_ms
        };
        let digits = Self::fmt_ms(show_ms);
        let font = if TIMER.width(&digits) <= 328 {
            &TIMER
        } else {
            &SECONDS
        };
        font.centered(fb, 174, &digits, if done { theme::OK } else { theme::TEXT });
        if done {
            LABEL.centered(fb, 213, "TIME UP", theme::OK);
        }

        // Show up to 2 laps in stopwatch mode
        if !self.timer_mode {
            if let Some(l0) = self.laps[0] {
                LABEL.centered(fb, 208, &format!("L1 {}", Self::fmt_ms(l0)), theme::ACCENT);
            }
            if let Some(l1) = self.laps[1] {
                LABEL.centered(fb, 228, &format!("L2 {}", Self::fmt_ms(l1)), theme::MUTED);
            }
        }

        // Start/Pause button
        rounded_rect(
            fb,
            BTN_START.x as i32,
            BTN_START.y as i32,
            BTN_START.w as i32,
            BTN_START.h as i32,
            16,
            if running { theme::HIGHLIGHT } else { theme::OK },
        );
        let sl = if running { "PAUSE" } else { "START" };
        LABEL.draw(
            fb,
            BTN_START.x as i32 + (BTN_START.w as i32 - LABEL.width(sl)) / 2,
            BTN_START.y as i32 + 30,
            sl,
            theme::BG,
        );

        // Aux button (LAP when running SW, else RESET)
        let al = if !self.timer_mode && running {
            "LAP"
        } else {
            "RESET"
        };
        rounded_rect(
            fb,
            BTN_AUX.x as i32,
            BTN_AUX.y as i32,
            BTN_AUX.w as i32,
            BTN_AUX.h as i32,
            16,
            theme::SURFACE_ALT,
        );
        LABEL.draw(
            fb,
            BTN_AUX.x as i32 + (BTN_AUX.w as i32 - LABEL.width(al)) / 2,
            BTN_AUX.y as i32 + 30,
            al,
            theme::TEXT,
        );

        // Bottom pill (preset in TMR, RESET in SW)
        rounded_rect(
            fb,
            BTN_RESET.x as i32,
            BTN_RESET.y as i32,
            BTN_RESET.w as i32,
            BTN_RESET.h as i32,
            14,
            theme::SURFACE,
        );
        let bl = if self.timer_mode {
            format!(
                "SET {:02}:{:02}",
                self.preset_ms / 60_000,
                self.preset_ms / 1_000 % 60
            )
        } else {
            "RESET ALL".to_string()
        };
        LABEL.centered(fb, 321, &bl, theme::ACCENT);

        if self.timer_mode {
            let media = match ctx.media_state {
                MediaState::Connected => "PAUSE PC",
                MediaState::Pairing => "PAIRING",
                MediaState::Idle | MediaState::Failed => "PAIR PC",
            };
            let voice_color = if running { theme::MUTED } else { theme::TEXT };
            button(fb, BTN_LISTEN, "LISTEN", voice_color);
            button(fb, BTN_MEDIA, media, theme::TEXT);
            let status = if !ctx.voice_status.is_empty() {
                ctx.voice_status
            } else if ctx.media_state == MediaState::Failed {
                "BLUETOOTH ERROR"
            } else if ctx.media_state == MediaState::Pairing {
                "PAIR WIST MEDIA ON PC"
            } else {
                ""
            };
            LABEL.centered(fb, 230, status, theme::MUTED);
        }
        draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
        dirty.mark_full();
        self.full_dirty = false;
        self.last_shown_ds = elapsed_ms / 100;
    }

    fn on_pause(&mut self) {
        self.entry = None;
    }
}
