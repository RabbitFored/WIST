//! Interrupt-driven USB Serial/JTAG transport built on ESP-IDF v5.5.6 bindings.
//!
//! P0.3.1-Rust reliability upgrades:
//! - Increases TX ring buffer from 1024 B -> 4096 B (RX stays 1024 B).
//! - Routes all W.I.S.T. diagnostic/heartbeat/CLI output through bounded direct
//!   `usb_serial_jtag_write_bytes()` calls (`TX_WRITE_TIMEOUT_MS = 20`) instead
//!   of relying solely on `usbjtag_tx_char_via_driver()`, which sets a sticky
//!   `s_ctx.tx_tried_blocking = true` flag and silently drops future `println!`
//!   output once the TX ring fills during a host read pause.
//! - Tracks `bytes_written`, `short_writes`, `write_failures`, and
//!   `dropped_lines` counters so TX health is observable in periodic summaries.
//! - Keeps `esp_vfs_usb_serial_jtag_use_driver()` enabled so ESP-IDF `ESP_LOG*`
//!   shares the same 4096 B ring buffer without competing drivers.

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use esp_idf_hal::delay::TickType;
use esp_idf_sys as sys;

use crate::error::{Result, WistError};

pub const TX_BUFFER_SIZE: u32 = 4096;
pub const RX_BUFFER_SIZE: u32 = 1024;
pub const TX_WRITE_TIMEOUT_MS: u64 = 20;

static DRIVER_READY: AtomicBool = AtomicBool::new(false);
static TX_BYTES_WRITTEN: AtomicU32 = AtomicU32::new(0);
static TX_SHORT_WRITES: AtomicU32 = AtomicU32::new(0);
static TX_WRITE_FAILURES: AtomicU32 = AtomicU32::new(0);
static TX_DROPPED_LINES: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Copy)]
pub struct UsbTxStats {
    pub bytes_written: u32,
    pub short_writes: u32,
    pub write_failures: u32,
    pub dropped_lines: u32,
    pub host_connected: bool,
}

pub fn tx_stats() -> UsbTxStats {
    let host_connected = if DRIVER_READY.load(Ordering::Relaxed) {
        unsafe { sys::usb_serial_jtag_is_connected() }
    } else {
        false
    };
    UsbTxStats {
        bytes_written: TX_BYTES_WRITTEN.load(Ordering::Relaxed),
        short_writes: TX_SHORT_WRITES.load(Ordering::Relaxed),
        write_failures: TX_WRITE_FAILURES.load(Ordering::Relaxed),
        dropped_lines: TX_DROPPED_LINES.load(Ordering::Relaxed),
        host_connected,
    }
}

/// Bounded direct write to the USB Serial/JTAG TX ring buffer.
/// Never blocks longer than `TX_WRITE_TIMEOUT_MS`, and does not trigger the
/// VFS sticky `tx_tried_blocking` silent-drop latch.
pub fn write_direct(bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    if !DRIVER_READY.load(Ordering::Relaxed) {
        TX_DROPPED_LINES.fetch_add(1, Ordering::Relaxed);
        return;
    }

    let ticks = TickType::new_millis(TX_WRITE_TIMEOUT_MS).ticks();
    let written = unsafe {
        sys::usb_serial_jtag_write_bytes(
            bytes.as_ptr() as *const core::ffi::c_void,
            bytes.len(),
            ticks,
        )
    };

    if written <= 0 {
        TX_WRITE_FAILURES.fetch_add(1, Ordering::Relaxed);
        TX_DROPPED_LINES.fetch_add(1, Ordering::Relaxed);
    } else if (written as usize) < bytes.len() {
        TX_BYTES_WRITTEN.fetch_add(written as u32, Ordering::Relaxed);
        TX_SHORT_WRITES.fetch_add(1, Ordering::Relaxed);
        TX_DROPPED_LINES.fetch_add(1, Ordering::Relaxed);
    } else {
        TX_BYTES_WRITTEN.fetch_add(written as u32, Ordering::Relaxed);
    }
}

/// Writes a line followed by CRLF using bounded direct USB writes.
pub fn write_line(line: &str) {
    let mut buf = String::with_capacity(line.len() + 2);
    buf.push_str(line);
    buf.push_str("\r\n");
    write_direct(buf.as_bytes());
}

pub struct UsbSerialConsole {
    driver_installed: bool,
}

impl UsbSerialConsole {
    /// Installs the interrupt-driven USB Serial/JTAG driver idempotently and
    /// routes the ESP-IDF VFS console through it.
    pub fn install() -> Result<Self> {
        let already_installed = unsafe { sys::usb_serial_jtag_is_driver_installed() };
        if !already_installed {
            let mut cfg = sys::usb_serial_jtag_driver_config_t {
                tx_buffer_size: TX_BUFFER_SIZE,
                rx_buffer_size: RX_BUFFER_SIZE,
            };
            let err = unsafe { sys::usb_serial_jtag_driver_install(&mut cfg) };
            if err != sys::ESP_OK {
                return Err(WistError::from_esp_err("usb_serial_jtag_driver_install", err));
            }
        }

        // Keep VFS sharing the same driver for ESP-IDF internal log output.
        unsafe {
            sys::esp_vfs_usb_serial_jtag_use_driver();
        }
        DRIVER_READY.store(true, Ordering::Relaxed);

        Ok(Self {
            driver_installed: true,
        })
    }

    pub fn degraded() -> Self {
        DRIVER_READY.store(false, Ordering::Relaxed);
        Self {
            driver_installed: false,
        }
    }

    pub fn is_driver_installed(&self) -> bool {
        self.driver_installed
    }

    /// Reads up to `buf.len()` bytes from the interrupt-driven RX ring buffer,
    /// waiting at most `timeout_ms` milliseconds. Returns bytes read (`0` on timeout).
    pub fn read_bytes(&mut self, buf: &mut [u8], timeout_ms: u64) -> usize {
        if !self.driver_installed || buf.is_empty() {
            return 0;
        }
        let ticks = TickType::new_millis(timeout_ms).ticks();
        let n = unsafe {
            sys::usb_serial_jtag_read_bytes(
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                buf.len() as u32,
                ticks,
            )
        };
        if n > 0 {
            n as usize
        } else {
            0
        }
    }
}
