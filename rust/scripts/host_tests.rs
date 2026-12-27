//! Host regressions for firmware logic. Run from rust/ with:
//! rustc +stable --edition=2021 --test scripts/host_tests.rs -o /tmp/wist-host-tests
//! /tmp/wist-host-tests

#![allow(dead_code)]

extern crate self as esp_idf_sys;

#[allow(non_camel_case_types)]
pub type esp_err_t = i32;

#[path = "../src/os/anim.rs"]
mod anim;
#[path = "../src/os/app.rs"]
pub mod app;
#[path = "../src/os/battery.rs"]
mod battery;
#[path = "../src/os/clock.rs"]
pub mod clock;
#[path = "../src/graphics/mod.rs"]
mod graphics;
#[path = "../src/ui/screens/mod.rs"]
mod screens;
#[path = "../src/ui/theme.rs"]
pub mod theme;
use screens::watch_face;
#[path = "../src/ui/widgets.rs"]
pub mod widgets;

mod ui {
    pub use crate::{theme, widgets};
}

// Substitute host allocation for ESP PSRAM while exercising the production framebuffer.
pub const MALLOC_CAP_SPIRAM: u32 = 0;
extern "C" {
    #[link_name = "malloc"]
    fn malloc(size: usize) -> *mut core::ffi::c_void;
    #[link_name = "free"]
    fn heap_caps_free(ptr: *mut core::ffi::c_void);
}
unsafe fn heap_caps_malloc(size: usize, _caps: u32) -> *mut core::ffi::c_void {
    malloc(size)
}
#[path = "../src/error.rs"]
mod error;
#[path = "../src/os/event.rs"]
pub mod event;
#[path = "../src/input/gesture.rs"]
pub mod gesture;
#[path = "../src/os/motion.rs"]
mod motion;
#[path = "../src/drivers/pcf85063.rs"]
mod pcf85063;
#[path = "../src/os/power.rs"]
mod power;
#[path = "../src/os/timer.rs"]
pub mod timer;
#[path = "../src/input/touch_input.rs"]
pub mod touch_input;
#[path = "../src/hal/wifi_radar.rs"]
pub mod wifi_radar;

mod bsp {
    pub mod i2c_addr {
        pub const PCF85063: u8 = 0x51;
    }
}

mod drivers {
    pub mod display {
        pub const WIDTH: usize = 412;
        pub const HEIGHT: usize = 412;
    }
    pub mod touch {
        #[derive(Debug, Clone, Copy)]
        pub struct TouchPoint {
            pub id: u8,
            pub x: u16,
            pub y: u16,
        }
    }
}

mod hal {
    pub use crate::wifi_radar;
    pub mod i2c {
        use crate::error::Result;

        #[derive(Default)]
        pub struct I2cBus<'a> {
            pub register_frame: [u8; 11],
            pub writes: Vec<Vec<u8>>,
            pub discard_calendar_write: bool,
            pub marker: core::marker::PhantomData<&'a ()>,
        }

        impl I2cBus<'_> {
            pub fn read_reg(&mut self, _address: u8, reg: u8) -> Result<u8> {
                Ok(self.register_frame[usize::from(reg)])
            }

            pub fn read_regs(&mut self, _address: u8, reg: u8, buf: &mut [u8]) -> Result<()> {
                let offset = usize::from(reg);
                let end = offset + buf.len();
                buf.copy_from_slice(&self.register_frame[offset..end]);
                Ok(())
            }

            pub fn write_reg(&mut self, _address: u8, reg: u8, value: u8) -> Result<()> {
                self.register_frame[usize::from(reg)] = value;
                self.writes.push(vec![reg, value]);
                Ok(())
            }

            pub fn write_regs(&mut self, _address: u8, input: &[u8]) -> Result<()> {
                self.writes.push(input.to_vec());
                if !self.discard_calendar_write {
                    let offset = usize::from(input[0]);
                    let values = &input[1..];
                    self.register_frame[offset..offset + values.len()].copy_from_slice(values);
                }
                Ok(())
            }
        }
    }

    pub mod usb_serial {
        pub fn write_line(_: &str) {}
    }
}

mod input {
    pub use crate::{gesture, touch_input};
}

mod os {
    pub use crate::{app, clock, event, timer};
}

#[test]
fn rtc_sets_calendar_in_one_transaction_and_confirms_readback() {
    use hal::i2c::I2cBus;
    use os::clock::{ClockDateTime, ClockState};
    use pcf85063::{read_snapshot, set_datetime};

    let mut bus = I2cBus::default();
    bus.register_frame[0] = 0x23; // Stopped and in 12-hour mode, with CAP_SEL set.
    bus.register_frame[4] = 0x80;
    assert_eq!(
        read_snapshot(&mut bus).unwrap().clock_state(),
        ClockState::Unset
    );
    let clock = ClockDateTime {
        year: 2028,
        month: 2,
        day: 29,
        hour: 21,
        minute: 35,
        second: 0,
    };
    assert_eq!(set_datetime(&mut bus, clock).unwrap(), clock);
    assert_eq!(
        bus.writes,
        [vec![0, 1], vec![4, 0, 0x35, 0x21, 0x29, 2, 2, 0x28]]
    );
    assert_eq!(
        read_snapshot(&mut bus).unwrap().clock_state(),
        ClockState::Valid(clock)
    );
}

#[test]
fn rtc_rejects_invalid_calendar_and_mismatched_readback() {
    use hal::i2c::I2cBus;
    use os::clock::{ClockDateTime, ClockState};
    use pcf85063::{read_snapshot, set_datetime};

    let mut bus = I2cBus::default();
    bus.register_frame[4..].copy_from_slice(&[0x1A, 0, 0, 1, 4, 1, 0x26]);
    assert_eq!(
        read_snapshot(&mut bus).unwrap().clock_state(),
        ClockState::Unset
    );
    assert!(set_datetime(
        &mut bus,
        ClockDateTime {
            month: 13,
            ..ClockDateTime::INITIAL
        }
    )
    .is_err());
    assert!(bus.writes.is_empty());
    bus.discard_calendar_write = true;
    assert!(set_datetime(&mut bus, ClockDateTime::INITIAL).is_err());
}

#[test]
fn coverage_blends_native_channels_and_clips() {
    use graphics::color::Rgb565;
    let mut fb = graphics::Framebuffer::new_in_psram(1, 1).unwrap();
    fb.clear(Rgb565::RED);
    fb.blend_pixel(-1, 0, Rgb565::WHITE, 8);
    fb.blend_pixel(0, 0, Rgb565::BLUE, 0);
    assert_eq!(fb.as_bytes(), &[0xf8, 0]);
    fb.blend_pixel(0, 0, Rgb565::BLUE, 8);
    assert_eq!(fb.as_bytes(), &[0x70, 0x11]);
    fb.blend_pixel(0, 0, Rgb565::WHITE, 15);
    assert_eq!(fb.as_bytes(), &[255, 255]);
}

#[test]
fn seconds_stroke_crosses_noon_without_a_gap() {
    use graphics::{antialias::arc, color::Rgb565};
    let mut fb = graphics::Framebuffer::new_in_psram(412, 412).unwrap();
    arc(&mut fb, (206, 206), 172, 3, 354.0, 362.0, Rgb565::WHITE);
    let pixel = |x: usize, y: usize| fb.as_bytes()[2 * (412 * y + x)];
    for x in 190..=211 {
        assert_eq!(pixel(x, 34), 255);
    }
    assert_eq!(pixel(206, 378), 0);
    assert_eq!(pixel(218, 34), 0);
}

#[test]
fn watch_face_renders_native_masks() {
    use app::{ScreenApp, UiContext};
    use clock::{ClockDateTime, ClockState};
    use graphics::typography::{CLOCK, LABEL};
    assert_eq!(CLOCK.width("11:11"), CLOCK.width("08:08"));
    assert!(LABEL.width("%") > 0);
    assert!(LABEL.width("BAT 100%  BL 100%") < 210);
    let mut fb = graphics::Framebuffer::new_in_psram(412, 412).unwrap();
    let ctx = UiContext {
        clock: ClockState::Valid(ClockDateTime {
            hour: 10,
            minute: 28,
            second: 36,
            ..ClockDateTime::INITIAL
        }),
        steps: 3816,
        step_goal: 6000,
        battery_mv: 3950,
        battery_pct: 78,
        ..UiContext::default()
    };
    let mut dirty = graphics::dirty::DirtyTracker::new(412, 412);
    let mut face = watch_face::WatchFaceScreen::new();
    face.on_render(&mut fb, &mut dirty, &ctx);
    assert!(dirty.is_full());
    assert!(!face.on_tick(&ctx));
    let digits = &fb.as_bytes()[144 * 824..194 * 824];
    let shades: std::collections::BTreeSet<_> = digits.chunks_exact(2).map(|p| p[0]).collect();
    assert!(shades.len() >= 16);
    if let Some(path) = std::env::var_os("WIST_PREVIEW_RGB565") {
        std::fs::write(path, fb.as_bytes()).unwrap();
    }
}

fn tap(x: u16, y: u16) -> event::SystemEvent {
    event::SystemEvent::Gesture(gesture::GestureEvent::Tap {
        x,
        y,
        duration_ms: 50,
    })
}

#[test]
fn render_all_screens() {
    use app::{FaceStyle, ScreenApp, UiContext};
    use clock::{ClockDateTime, ClockState};
    use screens::*;
    use wifi_radar::{ApEntry, RadarState};
    let ctx = UiContext {
        clock: ClockState::Valid(ClockDateTime {
            hour: 10,
            minute: 9,
            second: 37,
            ..ClockDateTime::INITIAL
        }),
        face_style: FaceStyle::Analog,
        steps: 3816,
        step_goal: 6000,
        battery_mv: 3950,
        battery_pct: 78,
        imu_ready: true,
        tilt_x: 0.32,
        tilt_y: -0.28,
        accel_g: [0.32, -0.28, -0.9],
        touch_irqs: 13442,
        touch_events: 996,
        heap_free: 7896052,
        psram_free: 7540900,
        nvs_ok: true,
        ..UiContext::default()
    };
    let render = |name: &str, screen: &mut dyn ScreenApp, ctx: &UiContext| {
        let mut fb = graphics::Framebuffer::new_in_psram(412, 412).unwrap();
        let mut dirty = graphics::dirty::DirtyTracker::new(412, 412);
        screen.on_resume(ctx);
        screen.on_render(&mut fb, &mut dirty, ctx);
        assert!(dirty.is_full(), "{name}");
        let lit = fb
            .as_bytes()
            .chunks_exact(2)
            .filter(|p| p != &[0, 0])
            .count();
        assert!(lit > 3000, "{name}");
        if let Some(dir) = std::env::var_os("WIST_SCREEN_DIR") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{name}.rgb")),
                fb.as_bytes(),
            )
            .unwrap();
        }
    };
    render("analog", &mut watch_face::WatchFaceScreen::new(), &ctx);
    render("launcher", &mut launcher::LauncherScreen::new(), &ctx);
    render("motion", &mut motion_screen::MotionScreen::new(), &ctx);
    render(
        "diagnostics",
        &mut diagnostics_screen::DiagnosticsScreen::new(),
        &ctx,
    );
    let mut settings = settings_screen::SettingsScreen::new();
    render("settings", &mut settings, &ctx);
    settings.on_event(&tap(120, 310), &ctx);
    render("clock", &mut settings, &ctx);
    let mut timer = stopwatch::StopwatchScreen::new();
    timer.on_event(&tap(120, 260), &ctx);
    let running = UiContext {
        uptime_ms: 83500,
        ..ctx
    };
    timer.on_event(&tap(270, 260), &running);
    render(
        "stopwatch",
        &mut timer,
        &UiContext {
            uptime_ms: 93400,
            ..ctx
        },
    );
    timer.on_event(&tap(200, 90), &ctx);
    render("timer", &mut timer, &ctx);
    let mut radar = radar_screen::RadarScreen::new();
    radar.update_snapshot(RadarState::Complete(
        [
            ("Studio", -43),
            ("Home WiFi", -54),
            ("Guest", -67),
            ("Office_2G", -74),
            ("Workshop", -82),
            ("WWWWWWWWWWWWWW", -128),
        ]
        .into_iter()
        .map(|(name, rssi)| ApEntry {
            ssid: name.into(),
            rssi,
        })
        .collect(),
    ));
    render("radar", &mut radar, &ctx);
}

#[test]
fn incremental_settings_updates_match_a_clean_redraw() {
    use app::{ScreenApp, UiContext};
    use graphics::{dirty::DirtyTracker, Framebuffer};
    use screens::settings_screen::SettingsScreen;
    let mut screen = SettingsScreen::new();
    let mut fb = Framebuffer::new_in_psram(412, 412).unwrap();
    let mut dirty = DirtyTracker::new(412, 412);
    let mut ctx = UiContext::default();
    screen.on_render(&mut fb, &mut dirty, &ctx);
    for (x, y) in [(336, 120), (90, 196)] {
        dirty.clear();
        screen.on_event(&tap(x, y), &ctx);
        if y == 120 {
            ctx.backlight_pct = 100;
        } else {
            ctx.raise_to_wake = false;
        }
        screen.on_render(&mut fb, &mut dirty, &ctx);
        assert!(!dirty.is_empty() && !dirty.is_full());
        let mut clean = Framebuffer::new_in_psram(412, 412).unwrap();
        SettingsScreen::new().on_render(&mut clean, &mut dirty, &ctx);
        assert!(
            fb.as_bytes() == clean.as_bytes(),
            "different pixels after tap at {x},{y}"
        );
    }
}

#[test]
fn keypad_sets_countdown_and_voice_start_does_not_toggle_it() {
    use app::{AppAction, ScreenApp, UiContext};
    let mut screen = screens::stopwatch::StopwatchScreen::new();
    let ctx = UiContext::default();
    assert!(!screen.start_countdown(0));
    screen.on_event(&tap(200, 90), &ctx);
    screen.on_event(&tap(200, 310), &ctx);

    // 0060 is invalid. Correct it to 00:50 before saving.
    for (x, y) in [(200, 290), (200, 290), (300, 190), (200, 290), (300, 290)] {
        screen.on_event(&tap(x, y), &ctx);
    }
    assert!(!screen.start_countdown(3_000));
    for (x, y) in [(110, 290), (110, 290), (200, 190), (200, 290), (300, 290)] {
        screen.on_event(&tap(x, y), &ctx);
    }
    assert_eq!(
        screen.on_event(&tap(130, 350), &ctx),
        AppAction::ListenForTimer
    );
    assert_eq!(
        screen.on_event(&tap(265, 350), &ctx),
        AppAction::MediaControl
    );
    assert!(screen.start_countdown(3_000));
    assert!(!screen.start_countdown(4_000));
    assert!(!screen.take_countdown_alert(52_999));
    assert!(screen.take_countdown_alert(53_000));
    assert!(!screen.take_countdown_alert(54_000));
}
