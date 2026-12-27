//! Interactive Settings screen (Index 6): Backlight, Auto-Dim, Wake, Sound, Face, Sleep.

use crate::graphics::dirty::{DirtyTracker, Rect};
use crate::graphics::Framebuffer;
use crate::graphics::{
    antialias::rounded_rect,
    primitives::fill_rect,
    typography::{LABEL, SMALL},
};
use crate::input::gesture::GestureEvent;
use crate::os::app::{AppAction, FaceStyle, ScreenApp, ScreenId, UiContext};
use crate::os::clock::{ClockDateTime, ClockState};
use crate::os::event::SystemEvent;
use crate::ui::theme;
use crate::ui::widgets::{draw_bezel_frame, draw_header, draw_list_row, draw_page_dots, Slider};

const SLIDER_BAND: Rect = Rect::new(60, 78, 292, 62);
const ROW_DIM: Rect = Rect::new(58, 148, 296, 28);
const ROW_WAKE: Rect = Rect::new(58, 182, 296, 28);
const ROW_FACE: Rect = Rect::new(58, 216, 296, 28);
const ROW_SOUND: Rect = Rect::new(58, 250, 296, 28);
const BTN_CLOCK: Rect = Rect::new(66, 292, 108, 34);
const BTN_BEEP: Rect = Rect::new(182, 292, 67, 34);
const BTN_SLEEP: Rect = Rect::new(257, 292, 89, 34);
const BTN_CANCEL_CLOCK: Rect = Rect::new(76, 292, 124, 34);
const BTN_SAVE_CLOCK: Rect = Rect::new(212, 292, 124, 34);
const CLOCK_ROWS: [(&str, i16); 5] = [
    ("YEAR", 92),
    ("MONTH", 128),
    ("DAY", 164),
    ("HOUR", 200),
    ("MINUTE", 236),
];

pub struct SettingsScreen {
    slider: Slider,
    dragging_slider: bool,
    full_dirty: bool,
    dirty_slider: bool,
    dirty_toggles: bool,
    clock_edit: Option<ClockDateTime>,
    clock_message: Option<bool>,
}

impl SettingsScreen {
    pub const fn new() -> Self {
        Self {
            slider: Slider::new(76, 102, 260, 34, 10, 100),
            dragging_slider: false,
            full_dirty: true,
            dirty_slider: false,
            dirty_toggles: false,
            clock_edit: None,
            clock_message: None,
        }
    }

    pub fn is_capturing_drag(&self) -> bool {
        self.dragging_slider || self.clock_edit.is_some()
    }

    pub fn finish_clock_save(&mut self, saved: bool) {
        self.clock_message = Some(saved);
        self.full_dirty = true;
    }

    fn edit_clock(&mut self, mut time: ClockDateTime, x: i32, y: i32) -> AppAction {
        if BTN_CANCEL_CLOCK.contains(x, y) {
            self.clock_edit = None;
            self.clock_message = None;
            self.full_dirty = true;
            return AppAction::None;
        }
        if BTN_SAVE_CLOCK.contains(x, y) {
            return AppAction::SetClock(time);
        }
        for (field, (label, top)) in CLOCK_ROWS.iter().enumerate() {
            let step = if Rect::new(66, *top, 65, 30).contains(x, y) {
                -1
            } else if Rect::new(281, *top, 65, 30).contains(x, y) {
                1
            } else {
                continue;
            };
            let wrap = |value: i32, min: i32, max: i32| {
                (value - min + step).rem_euclid(max - min + 1) + min
            };
            match field {
                0 => time.year = wrap(i32::from(time.year), 2000, 2099) as u16,
                1 => time.month = wrap(i32::from(time.month), 1, 12) as u8,
                2 => time.day = wrap(i32::from(time.day), 1, i32::from(time.days_in_month())) as u8,
                3 => time.hour = wrap(i32::from(time.hour), 0, 23) as u8,
                4 => time.minute = wrap(i32::from(time.minute), 0, 59) as u8,
                _ => unreachable!("unexpected clock field {label}"),
            }
            time.day = time.day.min(time.days_in_month());
            self.clock_edit = Some(time);
            self.clock_message = None;
            self.full_dirty = true;
            break;
        }
        AppAction::None
    }

    fn draw_button(
        fb: &mut Framebuffer,
        rect: Rect,
        label: &str,
        color: crate::graphics::color::Rgb565,
    ) {
        let x = i32::from(rect.x);
        let y = i32::from(rect.y);
        let w = i32::from(rect.w);
        rounded_rect(fb, x, y, w, i32::from(rect.h), 12, theme::SURFACE_ALT);
        LABEL.draw(
            fb,
            x + (w - LABEL.width(label)) / 2,
            y + i32::from(rect.h) / 2 + 7,
            label,
            color,
        );
    }

    fn draw_clock(&self, fb: &mut Framebuffer, time: ClockDateTime) {
        fb.clear(theme::BG);
        draw_bezel_frame(fb, theme::HIGHLIGHT);
        draw_header(fb, "SET CLOCK");
        let values = [
            time.year,
            time.month.into(),
            time.day.into(),
            time.hour.into(),
            time.minute.into(),
        ];
        for ((label, y), value) in CLOCK_ROWS.into_iter().zip(values) {
            Self::draw_button(fb, Rect::new(66, y, 65, 30), "LESS", theme::ACCENT);
            Self::draw_button(fb, Rect::new(281, y, 65, 30), "MORE", theme::ACCENT);
            SMALL.centered(fb, i32::from(y) + 8, label, theme::MUTED);
            LABEL.centered(fb, i32::from(y) + 28, &format!("{value:02}"), theme::TEXT);
        }
        Self::draw_button(fb, BTN_CANCEL_CLOCK, "BACK", theme::MUTED);
        Self::draw_button(fb, BTN_SAVE_CLOCK, "SAVE", theme::OK);
        if let Some(saved) = self.clock_message {
            let (label, color) = if saved {
                ("CLOCK SAVED", theme::OK)
            } else {
                ("CLOCK SAVE FAILED", theme::WARN)
            };
            LABEL.centered(fb, 354, label, color);
        }
    }

    fn draw_toggles(fb: &mut Framebuffer, ctx: &UiContext) {
        let dim_str = if ctx.auto_dim_s == 0 {
            "OFF".to_string()
        } else {
            format!("{}S", ctx.auto_dim_s)
        };
        let wake = if ctx.raise_to_wake { "ON" } else { "OFF" };
        let face = match ctx.face_style {
            FaceStyle::Digital => "DIG",
            FaceStyle::Analog => "ANA",
        };
        let snd = if ctx.sound_on { "ON" } else { "OFF" };
        draw_list_row(fb, ROW_DIM.y as i32, "AUTO DIM", &dim_str, theme::ACCENT);
        draw_list_row(
            fb,
            ROW_WAKE.y as i32,
            "RAISE WAKE",
            wake,
            if ctx.raise_to_wake {
                theme::OK
            } else {
                theme::MUTED
            },
        );
        draw_list_row(fb, ROW_FACE.y as i32, "WATCH FACE", face, theme::HIGHLIGHT);
        draw_list_row(
            fb,
            ROW_SOUND.y as i32,
            "SOUND",
            snd,
            if ctx.sound_on {
                theme::OK
            } else {
                theme::MUTED
            },
        );
    }
}

impl ScreenApp for SettingsScreen {
    fn id(&self) -> ScreenId {
        ScreenId::Settings
    }

    fn on_resume(&mut self, _ctx: &UiContext) {
        self.dragging_slider = false;
        self.full_dirty = true;
    }

    fn on_event(&mut self, ev: &SystemEvent, ctx: &UiContext) -> AppAction {
        if let Some(time) = self.clock_edit {
            return match ev {
                SystemEvent::Gesture(GestureEvent::Tap { x, y, .. }) => {
                    self.edit_clock(time, i32::from(*x), i32::from(*y))
                }
                _ => AppAction::None,
            };
        }
        if let SystemEvent::Gesture(g) = ev {
            match *g {
                GestureEvent::Down { x, y } => {
                    if SLIDER_BAND.contains(x as i32, y as i32) {
                        self.dragging_slider = true;
                    }
                }
                GestureEvent::Tap { x, y, .. } => {
                    self.dragging_slider = false;
                    let px = x as i32;
                    let py = y as i32;
                    if SLIDER_BAND.contains(px, py) {
                        self.dirty_slider = true;
                        return AppAction::SetBacklight(self.slider.value_from_x(x));
                    }
                    if ROW_DIM.contains(px, py) {
                        self.dirty_toggles = true;
                        return AppAction::CycleAutoDim;
                    }
                    if ROW_WAKE.contains(px, py) {
                        self.dirty_toggles = true;
                        return AppAction::ToggleRaiseToWake;
                    }
                    if ROW_FACE.contains(px, py) {
                        self.dirty_toggles = true;
                        return AppAction::ToggleFaceStyle;
                    }
                    if ROW_SOUND.contains(px, py) {
                        self.dirty_toggles = true;
                        return AppAction::ToggleSound;
                    }
                    if BTN_BEEP.contains(px, py) {
                        return AppAction::PlayChime;
                    }
                    if BTN_CLOCK.contains(px, py) {
                        let time = match ctx.clock {
                            ClockState::Valid(time) => ClockDateTime { second: 0, ..time },
                            _ => ClockDateTime::INITIAL,
                        };
                        self.clock_edit = Some(time);
                        self.clock_message = None;
                        self.full_dirty = true;
                    }
                    if BTN_SLEEP.contains(px, py) {
                        return AppAction::SleepNow;
                    }
                }
                GestureEvent::Drag {
                    start_x,
                    start_y,
                    x,
                    ..
                } => {
                    if self.dragging_slider || SLIDER_BAND.contains(start_x as i32, start_y as i32)
                    {
                        self.dragging_slider = true;
                        self.dirty_slider = true;
                        return AppAction::SetBacklight(self.slider.value_from_x(x));
                    }
                }
                GestureEvent::DragEnd { .. } | GestureEvent::Swipe { .. } => {
                    self.dragging_slider = false;
                }
                GestureEvent::LongPress { .. } => {
                    self.dragging_slider = false;
                    return AppAction::Navigate(ScreenId::WatchFace);
                }
            }
        }
        AppAction::None
    }

    fn on_tick(&mut self, _ctx: &UiContext) -> bool {
        self.full_dirty || self.dirty_slider || self.dirty_toggles
    }

    fn on_render(&mut self, fb: &mut Framebuffer, dirty: &mut DirtyTracker, ctx: &UiContext) {
        if let Some(time) = self.clock_edit {
            if self.full_dirty {
                self.draw_clock(fb, time);
                dirty.mark_full();
                self.full_dirty = false;
            }
            return;
        }
        if self.full_dirty {
            fb.clear(theme::BG);
            draw_bezel_frame(fb, theme::HIGHLIGHT);
            draw_header(fb, "SETTINGS");

            LABEL.draw(
                fb,
                76,
                94,
                &format!("BACKLIGHT  {}%", ctx.backlight_pct),
                theme::TEXT,
            );
            self.slider.draw(fb, ctx.backlight_pct);
            Self::draw_toggles(fb, ctx);

            Self::draw_button(fb, BTN_CLOCK, "CLOCK", theme::ACCENT);
            Self::draw_button(fb, BTN_BEEP, "BEEP", theme::ACCENT);
            Self::draw_button(fb, BTN_SLEEP, "SLEEP", theme::WARN);

            SMALL.centered(fb, 347, "HOLD FOR HOME", theme::MUTED);
            draw_page_dots(fb, self.id().index(), ScreenId::ALL.len());
            dirty.mark_full();
            self.full_dirty = false;
            self.dirty_slider = false;
            self.dirty_toggles = false;
            return;
        }

        if self.dirty_slider {
            // The corners of the wider touch band overlap the circular bezel.
            fill_rect(fb, 72, 78, 268, 62, theme::BG);
            LABEL.draw(
                fb,
                76,
                94,
                &format!("BACKLIGHT  {}%", ctx.backlight_pct),
                theme::TEXT,
            );
            self.slider.draw(fb, ctx.backlight_pct);
            dirty.mark(SLIDER_BAND);
            self.dirty_slider = false;
        }

        if self.dirty_toggles {
            Self::draw_toggles(fb, ctx);
            dirty.mark(Rect::new(58, 148, 296, 134));
            self.dirty_toggles = false;
        }
    }

    fn on_pause(&mut self) {
        self.clock_edit = None;
        self.clock_message = None;
    }
}
