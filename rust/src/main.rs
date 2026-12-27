mod apps;
mod bsp;
mod build_info;
mod cli;
mod diagnostics;
mod drivers;
mod error;
mod graphics;
mod hal;
mod input;
mod os;
mod ui;

use std::thread;
use std::time::Duration;

use esp_idf_hal::gpio::{Input, Output, PinDriver, Pull};
use esp_idf_hal::peripherals::Peripherals;

use crate::apps::display_test::{self, DisplayTestStats};
use crate::drivers::display::{self, Spd2010Display};
use crate::drivers::pcf85063;
use crate::drivers::qmi8658;
use crate::drivers::touch::Spd2010Touch;
use crate::graphics::Framebuffer;
use crate::hal::audio::AudioBeeper;
use crate::hal::battery_adc::BatteryAdc;
use crate::hal::i2c::I2cBus;
use crate::hal::interaction;
use crate::hal::usb_serial::{write_line, UsbSerialConsole};
use crate::hal::wifi_radar::WifiRadar;
use crate::input::gesture::{GestureEvent, GestureRecognizer};
use crate::input::touch_input::{RawTouchEvent, TouchInput};
use crate::os::anim::{AnimTarget, AnimationScheduler, Easing};
use crate::os::app::{AppAction, MediaState, ScreenId, UiContext};
use crate::os::clock::ClockState;
use crate::os::config::{self, WatchConfig};
use crate::os::event::{EventQueue, SystemEvent};
use crate::os::motion::MotionEngine;
use crate::os::power::{PowerManager, PowerState};
use crate::ui::nav::NavigationManager;

const HEARTBEAT_INTERVAL_MS: u64 = 1_000;
const DIAG_SUMMARY_INTERVAL_MS: u64 = 60_000;
const IMU_POLL_INTERVAL_MS: u64 = 50;
const BAT_POLL_INTERVAL_MS: u64 = 5_000;
const DRAG_LOG_INTERVAL_MS: u64 = 150;
const IDLE_SLEEP_MS: u64 = 8;
const ACTIVE_SLEEP_MS: u64 = 2;

fn init_peripherals() -> (
    Option<I2cBus<'static>>,
    Option<PinDriver<'static, Input>>,
    Option<PinDriver<'static, Input>>,
    Option<PinDriver<'static, Output>>,
) {
    let peripherals = match Peripherals::take() {
        Ok(p) => p,
        Err(e) => {
            write_line(&format!("[ERROR] Peripherals::take() failed: {e}"));
            return (None, None, None, None);
        }
    };

    // Assert BAT_LATCH (GPIO 7) HIGH immediately so battery power stays latched safely.
    let pwr_latch = match PinDriver::output(peripherals.pins.gpio7) {
        Ok(mut pin) => {
            let _ = pin.set_high();
            Some(pin)
        }
        Err(e) => {
            write_line(&format!("[WARN] PWR_LATCH GPIO7 init failed: {e}"));
            None
        }
    };

    let i2c_bus = match I2cBus::new(
        peripherals.i2c0,
        peripherals.pins.gpio11.into(),
        peripherals.pins.gpio10.into(),
        bsp::i2c::DIAGNOSTIC_FREQ_HZ,
    ) {
        Ok(bus) => Some(bus),
        Err(e) => {
            write_line(&format!("[ERROR] I2C init failed: {e}"));
            None
        }
    };

    let touch_int = match PinDriver::input(peripherals.pins.gpio4, Pull::Up) {
        Ok(pin) => Some(pin),
        Err(e) => {
            write_line(&format!("[ERROR] TOUCH_INT GPIO4 init failed: {e}"));
            None
        }
    };

    let pwr_btn = match PinDriver::input(peripherals.pins.gpio6, Pull::Up) {
        Ok(pin) => Some(pin),
        Err(e) => {
            write_line(&format!("[WARN] PWR_BTN GPIO6 init failed: {e}"));
            None
        }
    };

    (i2c_bus, touch_int, pwr_btn, pwr_latch)
}

fn tick_heartbeat(
    now_ms: u64,
    next_hb_ms: &mut u64,
    heartbeat: &mut u64,
    display: &mut Option<Spd2010Display>,
    screen_on: bool,
) -> bool {
    if now_ms >= *next_hb_ms {
        *heartbeat += 1;
        diagnostics::print_heartbeat(*heartbeat);
        if screen_on {
            if let Some(disp) = display.as_mut() {
                let _ = display_test::update_heartbeat_dot(disp, (*heartbeat % 2) == 0);
            }
        }
        *next_hb_ms += HEARTBEAT_INTERVAL_MS;
        if now_ms >= *next_hb_ms {
            *next_hb_ms = now_ms + HEARTBEAT_INTERVAL_MS;
        }
        return true;
    }
    false
}

fn read_clock(bus: &mut Option<I2cBus<'_>>) -> ClockState {
    bus.as_mut()
        .and_then(|bus| pcf85063::read_snapshot(bus).ok())
        .map_or(ClockState::Unavailable, |rtc| rtc.clock_state())
}

fn main() {
    esp_idf_sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    let mut usb_console = match UsbSerialConsole::install() {
        Ok(c) => c,
        Err(e) => {
            println!("[ERROR] USB Serial/JTAG driver install failed: {e}");
            println!("[WARN] Continuing in degraded TX-only mode");
            UsbSerialConsole::degraded()
        }
    };

    thread::sleep(Duration::from_millis(1500));

    let cached_psram_verify = diagnostics::verify_psram_roundtrip(4096);
    let boot_diag = match diagnostics::collect_system_diagnostics() {
        Ok(diag) => {
            diagnostics::print_boot_banner(&diag, &cached_psram_verify);
            Some(diag)
        }
        Err(err) => {
            write_line(&format!("[ERROR] Failed to collect system diagnostics: {err}"));
            if let Err(psram_err) = &cached_psram_verify {
                write_line(&format!("[ERROR] PSRAM verification failed: {psram_err}"));
            }
            None
        }
    };

    write_line(&format!(
        "USB-Serial/JTAG: direct bounded TX (TX={}B, RX={}B, timeout={}ms, installed={})",
        hal::usb_serial::TX_BUFFER_SIZE,
        hal::usb_serial::RX_BUFFER_SIZE,
        hal::usb_serial::TX_WRITE_TIMEOUT_MS,
        usb_console.is_driver_installed()
    ));

    let (mut i2c_bus, touch_int, pwr_btn, _pwr_latch) = init_peripherals();
    let mut cached_i2c_addrs: Vec<u8> = Vec::new();
    cli::run_i2c_scan(&mut i2c_bus, &mut cached_i2c_addrs);
    cli::run_peripheral_diagnostics(&mut i2c_bus);

    // Initialize NVS flash safely and load persisted user settings.
    unsafe {
        let _ = esp_idf_sys::nvs_flash_init();
    }
    let (mut watch_cfg, nvs_ok) = config::load_config();
    write_line(&format!(
        "NVS: loaded={} bl={}% dim={}s wake={} sound={} face={:?}",
        nvs_ok,
        watch_cfg.backlight_pct,
        watch_cfg.auto_dim_s,
        watch_cfg.raise_to_wake,
        watch_cfg.sound_on,
        watch_cfg.face_style
    ));

    // Opt-in hardware peripherals (graceful fallback if unavailable).
    let mut battery_adc = BatteryAdc::init();
    let mut audio = AudioBeeper::init();
    let radar = WifiRadar::new();

    write_line(&format!(
        "SUBSYSTEMS: bat_adc={} audio_i2s={} pwr_latch={}",
        battery_adc.is_some(),
        audio.is_some(),
        _pwr_latch.is_some()
    ));

    let imu_ready = match i2c_bus.as_mut() {
        Some(bus) => match qmi8658::enable_accel(bus) {
            Ok(()) => {
                write_line("IMU: QMI8658 accel enabled (62.5Hz, +-4g)");
                true
            }
            Err(e) => {
                write_line(&format!("[WARN] QMI8658 enable failed: {e}"));
                false
            }
        },
        None => false,
    };

    let mut serial_cli = cli::SerialCli::new();
    let mut heartbeat: u64 = 0;
    let boot_ms = diagnostics::uptime_ms();
    let mut next_hb_ms = boot_ms + HEARTBEAT_INTERVAL_MS;
    let mut next_summary_ms = boot_ms + DIAG_SUMMARY_INTERVAL_MS;
    let mut next_imu_ms = boot_ms + IMU_POLL_INTERVAL_MS;
    let mut next_bat_ms = boot_ms;

    let mut display_stats: Option<DisplayTestStats> = None;
    let mut display: Option<Spd2010Display> = None;
    let mut framebuffer: Option<Framebuffer> = None;

    if let Some(i2c) = i2c_bus.as_mut() {
        match (
            Spd2010Display::init(i2c),
            Framebuffer::new_in_psram(display::WIDTH, display::HEIGHT),
        ) {
            (Ok(mut disp), Ok(mut fb)) => {
                write_line(&format!(
                    "DISPLAY: SPD2010 {}x{} initialized in {}ms (backlight={}%)",
                    display::WIDTH,
                    display::HEIGHT,
                    disp.init_time_ms,
                    disp.backlight_percent()
                ));
                let stats = display_test::run_sequence(&mut disp, &mut fb, |dwell_ms| {
                    let end_ms = diagnostics::uptime_ms() + dwell_ms;
                    while diagnostics::uptime_ms() < end_ms {
                        let mut dummy_bus: Option<I2cBus<'static>> = None;
                        serial_cli.poll(
                            &mut usb_console,
                            &mut dummy_bus,
                            &cached_psram_verify,
                            &mut cached_i2c_addrs,
                        );
                        let mut no_disp: Option<Spd2010Display> = None;
                        tick_heartbeat(
                            diagnostics::uptime_ms(),
                            &mut next_hb_ms,
                            &mut heartbeat,
                            &mut no_disp,
                            false,
                        );
                        thread::sleep(Duration::from_millis(2));
                    }
                });
                display_stats = Some(stats);
                display = Some(disp);
                framebuffer = Some(fb);
            }
            (Err(e), _) => write_line(&format!("[ERROR] Display init failed: {e}")),
            (_, Err(e)) => write_line(&format!("[ERROR] PSRAM framebuffer alloc failed: {e}")),
        }
    } else {
        write_line("[ERROR] Skipping display init: I2C bus unavailable");
    }

    let mut touch = i2c_bus.as_mut().map(Spd2010Touch::init);
    let mut touch_input = TouchInput::new(display::WIDTH as u16, display::HEIGHT as u16);
    let mut gesture_rec = GestureRecognizer::new();
    let mut event_queue = EventQueue::new();
    let mut anims = AnimationScheduler::new();
    let mut motion = MotionEngine::new();
    let mut power = PowerManager::new(diagnostics::uptime_ms());
    power.auto_dim_s = watch_cfg.auto_dim_s;
    let mut nav = NavigationManager::new(ScreenId::WatchFace);

    let mut ui_ctx = UiContext {
        backlight_pct: watch_cfg.backlight_pct,
        auto_dim_s: watch_cfg.auto_dim_s,
        face_style: watch_cfg.face_style,
        raise_to_wake: watch_cfg.raise_to_wake,
        sound_on: watch_cfg.sound_on,
        ui_telemetry_on: watch_cfg.ui_telemetry_on,
        nvs_ok,
        audio_ready: audio.is_some(),
        imu_ready,
        step_goal: motion.step_goal,
        active_screen: ScreenId::WatchFace,
        clock: read_clock(&mut i2c_bus),
        ..UiContext::default()
    };
    if let Some(disp) = display.as_mut() {
        disp.set_backlight_percent(ui_ctx.backlight_pct);
    }
    if ui_ctx.sound_on {
        if let Some(beep) = audio.as_mut() {
            beep.play_chime_ok();
        }
    }
    let mut pwr_btn_down_ms: Option<u64> = None;

    if let (Some(disp), Some(fb)) = (display.as_mut(), framebuffer.as_mut()) {
        if let Some(ms) = nav.render_and_flush(disp, fb, &ui_ctx) {
            ui_ctx.last_flush_ms = ms;
        }
    }

    let mut voice = None::<std::sync::mpsc::Receiver<i32>>;
    let mut last_drag_log_ms: u64 = 0;
    cli::print_help();

    loop {
        serial_cli.poll(
            &mut usb_console,
            &mut i2c_bus,
            &cached_psram_verify,
            &mut cached_i2c_addrs,
        );

        let now_ms = diagnostics::uptime_ms();
        ui_ctx.uptime_ms = now_ms;
        ui_ctx.uptime_s = now_ms / 1_000;

        let media_state = interaction::media_state();
        if ui_ctx.media_state != media_state {
            ui_ctx.media_state = media_state;
            if voice.is_none() {
                ui_ctx.voice_status = "";
            }
        }
        if let Some(sent) = interaction::take_media_pause_result() {
            if voice.is_none() {
                ui_ctx.voice_status = if sent { "PAUSE SENT" } else { "PAUSE NOT SENT" };
            }
        }
        if let Some(receiver) = &voice {
            match receiver.try_recv() {
                Ok(result) => {
                    voice = None;
                    ui_ctx.voice_status = match result {
                        1 if nav.start_countdown(now_ms) => "TIMER STARTED",
                        1 => "TIMER STATE CHANGED",
                        0 => "COMMAND NOT HEARD",
                        _ => "VOICE UNAVAILABLE",
                    };
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    voice = None;
                    ui_ctx.voice_status = "VOICE UNAVAILABLE";
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if interaction::voice_ready() {
                        ui_ctx.voice_status = "SAY START TIMER";
                    }
                }
            }
        }

        if nav.take_countdown_alert(now_ms) {
            let audible = ui_ctx.sound_on && audio.is_some();
            if power.state != PowerState::Awake || !audible {
                if touch_input.is_down() {
                    gesture_rec.consume_wake_contact();
                }
                if let Some(bl) = power.notify_activity(now_ms, ui_ctx.backlight_pct) {
                    if let Some(disp) = display.as_mut() {
                        disp.set_backlight_percent(bl);
                    }
                }
                nav.navigate(ScreenId::Stopwatch, &mut ui_ctx);
            }
            if ui_ctx.sound_on {
                if let Some(beep) = audio.as_mut() {
                    beep.play_chime_ok();
                }
            }
            if ui_ctx.ui_telemetry_on {
                write_line("@WIST TIMER expired");
            }
        }

        // Update battery ADC every 5s.
        if now_ms >= next_bat_ms {
            next_bat_ms = now_ms + BAT_POLL_INTERVAL_MS;
            if let Some(adc) = battery_adc.as_mut() {
                let (mv, pct) = adc.sample();
                ui_ctx.battery_mv = mv;
                ui_ctx.battery_pct = pct;
            }
        }

        // Poll SPD2010 touch only when GPIO4 TOUCH_INT is asserted LOW.
        if let (Some(pin), Some(tp), Some(i2c)) =
            (touch_int.as_ref(), touch.as_mut(), i2c_bus.as_mut())
        {
            let raw = if pin.is_low() && tp.stats.ready {
                match tp.poll_on_irq(i2c) {
                    Ok(point) => touch_input.update(point, now_ms),
                    Err(_) => touch_input.cancel(now_ms),
                }
            } else {
                touch_input.update(None, now_ms)
            };
            if let Some(raw) = raw {
                if matches!(raw, RawTouchEvent::Down { .. } | RawTouchEvent::Move { .. }) {
                    if let Some(bl) = power.notify_activity(now_ms, ui_ctx.backlight_pct) {
                        gesture_rec.consume_wake_contact();
                        if let Some(disp) = display.as_mut() {
                            disp.set_backlight_percent(bl);
                        }
                    }
                }
                if let Some(g) = gesture_rec.on_touch(raw) {
                    let _ = event_queue.push(SystemEvent::Gesture(g));
                }
            }
        }

        if let Some(g) = gesture_rec.on_tick(now_ms) {
            let _ = event_queue.push(SystemEvent::Gesture(g));
        }

        // Poll QMI8658 accelerometer at ~20 Hz for Raise-to-Wake, steps, and spirit level.
        if imu_ready && now_ms >= next_imu_ms {
            next_imu_ms = now_ms + IMU_POLL_INTERVAL_MS;
            if let Some(bus) = i2c_bus.as_mut() {
                if let Ok(accel_g) = qmi8658::read_accel_g(bus) {
                    ui_ctx.accel_g = accel_g;
                    let woke = motion.update(accel_g, now_ms);
                    ui_ctx.tilt_x = motion.tilt_x;
                    ui_ctx.tilt_y = motion.tilt_y;
                    ui_ctx.steps = motion.steps;
                    if woke && ui_ctx.raise_to_wake && power.state != PowerState::Awake {
                        if let Some(bl) = power.notify_activity(now_ms, ui_ctx.backlight_pct) {
                            if let Some(disp) = display.as_mut() {
                                disp.set_backlight_percent(bl);
                            }
                            if ui_ctx.ui_telemetry_on {
                                write_line("@WIST POWER wake=raise");
                            }
                        }
                    }
                }
            }
        }

        // Hardware Power Button (GPIO 6 active-LOW): short press = wake/Home, long >= 1.5s = Sleep.
        if let Some(btn) = pwr_btn.as_ref() {
            if btn.is_low() {
                if pwr_btn_down_ms.is_none() {
                    pwr_btn_down_ms = Some(now_ms);
                }
            } else if let Some(t0) = pwr_btn_down_ms.take() {
                let held_ms = now_ms.saturating_sub(t0);
                if held_ms >= 1_500 {
                    let bl = power.force_sleep();
                    if let Some(disp) = display.as_mut() {
                        disp.set_backlight_percent(bl);
                    }
                } else {
                    let was_sleeping = power.state != PowerState::Awake;
                    if let Some(bl) = power.notify_activity(now_ms, ui_ctx.backlight_pct) {
                        if let Some(disp) = display.as_mut() {
                            disp.set_backlight_percent(bl);
                        }
                    }
                    if !was_sleeping {
                        nav.navigate(ScreenId::WatchFace, &mut ui_ctx);
                    }
                }
            }
        }

        // Auto-dim / Screen-off timer.
        if let Some(bl) = power.tick(now_ms) {
            if let Some(disp) = display.as_mut() {
                disp.set_backlight_percent(bl);
            }
            if ui_ctx.ui_telemetry_on {
                write_line(&format!("@WIST POWER state={:?} bl={bl}%", power.state));
            }
        }

        // Advance active animations (wired to toast alpha).
        anims.tick(now_ms, |u| {
            if u.target == AnimTarget::ToastAlpha {
                ui_ctx.toast_alpha = if u.finished { 0 } else { u.value };
            }
        });

        ui_ctx.heartbeat = heartbeat;
        ui_ctx.dropped_events = event_queue.dropped;
        ui_ctx.usb_drop_lines = hal::usb_serial::tx_stats().dropped_lines;
        if let Some(tp) = touch.as_ref() {
            ui_ctx.touch_irqs = tp.stats.irq_count;
            ui_ctx.touch_events = tp.stats.events;
            ui_ctx.touch_bad_pkt = tp.stats.malformed_packets;
            ui_ctx.touch_i2c_errs = tp.stats.i2c_errors;
        }

        while let Some(ev) = event_queue.pop() {
            if ui_ctx.ui_telemetry_on {
                if let SystemEvent::Gesture(g) = ev {
                    match g {
                        GestureEvent::Drag { x, y, .. } => {
                            if now_ms.saturating_sub(last_drag_log_ms) >= DRAG_LOG_INTERVAL_MS {
                                last_drag_log_ms = now_ms;
                                write_line(&format!("@WIST UI drag x={x} y={y}"));
                            }
                        }
                        GestureEvent::Tap { x, y, duration_ms } => {
                            write_line(&format!("@WIST UI tap x={x} y={y} dur={duration_ms}ms"));
                        }
                        GestureEvent::LongPress { x, y } => {
                            write_line(&format!("@WIST UI long_press x={x} y={y}"));
                        }
                        GestureEvent::Swipe { dir, velocity_px_s, .. } => {
                            write_line(&format!("@WIST UI swipe dir={dir:?} v={velocity_px_s}"));
                        }
                        _ => {}
                    }
                }
            }

            let action = nav.dispatch(&ev, &mut ui_ctx);
            let mut cfg_changed = false;
            match action {
                AppAction::ListenForTimer if voice.is_none() => {
                    match interaction::listen() {
                        Ok(receiver) => {
                            voice = Some(receiver);
                            ui_ctx.voice_status = "LOADING VOICE";
                        }
                        Err(_) => ui_ctx.voice_status = "VOICE UNAVAILABLE",
                    }
                }
                AppAction::MediaControl if voice.is_none() => {
                    ui_ctx.voice_status = if ui_ctx.media_state == MediaState::Connected {
                        if interaction::pause_media() { "SENDING PAUSE" } else { "PAUSE NOT SENT" }
                    } else if interaction::pair_media() {
                        "PAIR WIST MEDIA ON PC"
                    } else {
                        "BLUETOOTH ERROR"
                    };
                }

                AppAction::SetClock(time) => {
                    let mut saved = false;
                    if let Some(bus) = i2c_bus.as_mut() {
                        match pcf85063::set_datetime(bus, time) {
                            Ok(actual) => {
                                ui_ctx.clock = ClockState::Valid(actual);
                                saved = true;
                            }
                            Err(err) => write_line(&format!("[WARN] RTC save failed: {err}")),
                        }
                    }
                    if !saved {
                        ui_ctx.clock = read_clock(&mut i2c_bus);
                    }
                    nav.finish_clock_save(saved);
                }
                AppAction::SetBacklight(bl) => {
                    if let Some(disp) = display.as_mut() {
                        disp.set_backlight_percent(bl);
                    }
                    cfg_changed = true;
                }
                AppAction::CycleAutoDim => {
                    power.auto_dim_s = ui_ctx.auto_dim_s;
                    cfg_changed = true;
                }
                AppAction::ToggleFaceStyle
                | AppAction::ToggleRaiseToWake
                | AppAction::ToggleSound
                | AppAction::ToggleUiTelemetry => {
                    cfg_changed = true;
                }
                AppAction::PlayChime => {
                    if let Some(beep) = audio.as_mut() {
                        beep.play_chime_ok();
                    }
                }
                AppAction::PlayTick => {
                    if ui_ctx.sound_on && voice.is_none() {
                        if let Some(beep) = audio.as_mut() {
                            beep.play_tick();
                        }
                    }
                }
                AppAction::StartRadarScan => {
                    if radar.start_scan() && ui_ctx.ui_telemetry_on {
                        write_line("@WIST RADAR scan=started");
                    }
                }
                AppAction::ResetSteps => {
                    motion.reset_steps();
                    ui_ctx.steps = 0;
                }
                AppAction::SleepNow => {
                    let bl = power.force_sleep();
                    if let Some(disp) = display.as_mut() {
                        disp.set_backlight_percent(bl);
                    }
                }
                _ => {}
            }
            if cfg_changed {
                watch_cfg = WatchConfig {
                    backlight_pct: ui_ctx.backlight_pct,
                    auto_dim_s: ui_ctx.auto_dim_s,
                    face_style: ui_ctx.face_style,
                    raise_to_wake: ui_ctx.raise_to_wake,
                    sound_on: ui_ctx.sound_on,
                    ui_telemetry_on: ui_ctx.ui_telemetry_on,
                };
                ui_ctx.nvs_ok = config::save_config(&watch_cfg);
                anims.start(AnimTarget::ToastAlpha, 255, 0, now_ms, 1_200, Easing::EaseOutCubic);
            }
        }

        // Sync radar background scan state into RadarScreen.
        nav.update_radar(radar.snapshot());

        let screen_on = power.state != PowerState::ScreenOff;
        let show_dot = screen_on && ui_ctx.active_screen == ScreenId::Diagnostics;
        if tick_heartbeat(now_ms, &mut next_hb_ms, &mut heartbeat, &mut display, show_dot) {
            let m = diagnostics::read_memory_snapshot();
            ui_ctx.heap_free = m.heap_free;
            ui_ctx.internal_free = m.internal_free as u32;
            ui_ctx.psram_free = m.psram_free as u32;

            ui_ctx.clock = read_clock(&mut i2c_bus);

            let _ = event_queue.push(SystemEvent::Heartbeat {
                seq: heartbeat,
                uptime_s: now_ms / 1_000,
            });
        }

        if screen_on {
            nav.tick(&ui_ctx);
            if let (Some(disp), Some(fb)) = (display.as_mut(), framebuffer.as_mut()) {
                if let Some(ms) = nav.render_and_flush(disp, fb, &ui_ctx) {
                    ui_ctx.last_flush_ms = ms;
                    if show_dot {
                        let _ = display_test::update_heartbeat_dot(disp, (heartbeat % 2) == 0);
                    }
                }
            }
        }

        if now_ms >= next_summary_ms {
            let touch_summary = touch.as_ref().map(|t| t.format_summary());
            cli::print_periodic_summary(
                boot_diag.as_ref(),
                &cached_psram_verify,
                &cached_i2c_addrs,
                display_stats.as_ref(),
                touch_summary.as_deref(),
                &mut i2c_bus,
            );
            next_summary_ms += DIAG_SUMMARY_INTERVAL_MS;
            if now_ms >= next_summary_ms {
                next_summary_ms = now_ms + DIAG_SUMMARY_INTERVAL_MS;
            }
        }

        let sleep_ms = if touch_input.is_down() || !event_queue.is_empty() || anims.is_active() {
            ACTIVE_SLEEP_MS
        } else {
            IDLE_SLEEP_MS
        };
        thread::sleep(Duration::from_millis(sleep_ms));
    }
}
