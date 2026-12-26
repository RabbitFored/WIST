mod apps;
mod bsp;
mod build_info;
mod cli;
mod diagnostics;
mod drivers;
mod error;
mod graphics;
mod hal;

use std::thread;
use std::time::Duration;

use esp_idf_hal::gpio::{Input, PinDriver, Pull};
use esp_idf_hal::peripherals::Peripherals;

use crate::apps::display_test::{self, DisplayTestStats};
use crate::apps::touch_test::TouchOverlay;
use crate::drivers::display::{self, Spd2010Display};
use crate::drivers::touch::{Spd2010Touch, TouchPoint};
use crate::graphics::Framebuffer;
use crate::hal::i2c::I2cBus;
use crate::hal::usb_serial::{write_line, UsbSerialConsole};

/// Intended 1 Hz heartbeat cadence (deadline-scheduled).
const HEARTBEAT_INTERVAL_MS: u64 = 1_000;

/// Configurable low-frequency read-only diagnostic summary interval.
const DIAG_SUMMARY_INTERVAL_MS: u64 = 60_000;

/// Throttle live touch move telemetry to protect the 4 KB USB TX buffer.
const TOUCH_LOG_INTERVAL_MS: u64 = 100;

fn init_peripherals() -> (Option<I2cBus<'static>>, Option<PinDriver<'static, Input>>) {
    let peripherals = match Peripherals::take() {
        Ok(p) => p,
        Err(e) => {
            write_line(&format!("[ERROR] Peripherals::take() failed: {e}"));
            return (None, None);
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

    (i2c_bus, touch_int)
}

fn tick_heartbeat(
    now_ms: u64,
    next_hb_ms: &mut u64,
    heartbeat: &mut u64,
    display: &mut Option<Spd2010Display>,
) {
    if now_ms >= *next_hb_ms {
        *heartbeat += 1;
        diagnostics::print_heartbeat(*heartbeat);
        if let Some(disp) = display.as_mut() {
            let _ = display_test::update_heartbeat_dot(disp, (*heartbeat % 2) == 0);
        }
        *next_hb_ms += HEARTBEAT_INTERVAL_MS;
        if now_ms >= *next_hb_ms {
            *next_hb_ms = now_ms + HEARTBEAT_INTERVAL_MS;
        }
    }
}

fn main() {
    // Required by esp-idf-sys so runtime patches link properly.
    esp_idf_sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    // Install interrupt-driven USB Serial/JTAG driver (4096 B TX / 1024 B RX).
    let mut usb_console = match UsbSerialConsole::install() {
        Ok(c) => c,
        Err(e) => {
            println!("[ERROR] USB Serial/JTAG driver install failed: {e}");
            println!("[WARN] Continuing in degraded TX-only mode");
            UsbSerialConsole::degraded()
        }
    };

    // Brief non-blocking pause for native USB Serial/JTAG host attachment.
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

    // Safe I2C bring-up, GPIO4 TOUCH_INT input, and initial read-only peripheral scan.
    let (mut i2c_bus, touch_int) = init_peripherals();
    let mut cached_i2c_addrs: Vec<u8> = Vec::new();
    cli::run_i2c_scan(&mut i2c_bus, &mut cached_i2c_addrs);
    cli::run_peripheral_diagnostics(&mut i2c_bus);

    let mut serial_cli = cli::SerialCli::new();
    let mut heartbeat: u64 = 0;
    let boot_ms = diagnostics::uptime_ms();
    let mut next_hb_ms = boot_ms + HEARTBEAT_INTERVAL_MS;
    let mut next_summary_ms = boot_ms + DIAG_SUMMARY_INTERVAL_MS;

    // --- P0.4-Rust: SPD2010 QSPI display + partial-region heartbeat dot ---
    let mut display_stats: Option<DisplayTestStats> = None;
    let mut display: Option<Spd2010Display> = None;
    let mut _framebuffer: Option<Framebuffer> = None;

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
                        );
                    }
                });
                display_stats = Some(stats);
                display = Some(disp);
                _framebuffer = Some(fb);
            }
            (Err(e), _) => write_line(&format!("[ERROR] Display init failed: {e}")),
            (_, Err(e)) => write_line(&format!("[ERROR] PSRAM framebuffer alloc failed: {e}")),
        }
    } else {
        write_line("[ERROR] Skipping display init: I2C bus unavailable");
    }

    // --- P0.4-Rust: SPD2010 Touch bring-up (probe first, single-bit TP_RST fallback) ---
    let mut touch = i2c_bus.as_mut().map(Spd2010Touch::init);
    let mut touch_overlay = TouchOverlay::new();
    let mut active_touch: Option<TouchPoint> = None;
    let mut last_touch_log_ms: u64 = 0;

    cli::print_help();

    loop {
        serial_cli.poll(
            &mut usb_console,
            &mut i2c_bus,
            &cached_psram_verify,
            &mut cached_i2c_addrs,
        );

        let now_ms = diagnostics::uptime_ms();

        // Poll SPD2010 only when GPIO4 TOUCH_INT is asserted LOW (zero idle I2C cost).
        if let (Some(pin), Some(tp), Some(i2c)) =
            (touch_int.as_ref(), touch.as_mut(), i2c_bus.as_mut())
        {
            if pin.is_low() && tp.stats.ready {
                if let Ok(pt_opt) = tp.poll_on_irq(i2c) {
                    match (active_touch, pt_opt) {
                        (None, Some(pt)) => {
                            active_touch = Some(pt);
                            last_touch_log_ms = now_ms;
                            write_line(&format!(
                                "@WIST TOUCH down id={} x={} y={}",
                                pt.id, pt.x, pt.y
                            ));
                            if let (Some(disp), Some(fb)) =
                                (display.as_mut(), _framebuffer.as_ref())
                            {
                                touch_overlay.update(disp, fb, Some(pt));
                            }
                        }
                        (Some(_prev), Some(pt)) => {
                            active_touch = Some(pt);
                            if now_ms.saturating_sub(last_touch_log_ms) >= TOUCH_LOG_INTERVAL_MS {
                                last_touch_log_ms = now_ms;
                                write_line(&format!(
                                    "@WIST TOUCH move id={} x={} y={}",
                                    pt.id, pt.x, pt.y
                                ));
                            }
                            if let (Some(disp), Some(fb)) =
                                (display.as_mut(), _framebuffer.as_ref())
                            {
                                touch_overlay.update(disp, fb, Some(pt));
                            }
                        }
                        (Some(_), None) => {
                            active_touch = None;
                            write_line("@WIST TOUCH up");
                            if let (Some(disp), Some(fb)) =
                                (display.as_mut(), _framebuffer.as_ref())
                            {
                                touch_overlay.update(disp, fb, None);
                            }
                        }
                        (None, None) => {}
                    }
                }
            } else if active_touch.is_some() {
                active_touch = None;
                write_line("@WIST TOUCH up");
                if let (Some(disp), Some(fb)) = (display.as_mut(), _framebuffer.as_ref()) {
                    touch_overlay.update(disp, fb, None);
                }
            }
        }

        tick_heartbeat(now_ms, &mut next_hb_ms, &mut heartbeat, &mut display);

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
    }
}
