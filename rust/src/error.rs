//! Shared error types for W.I.S.T. OS modules.

use core::fmt;
use esp_idf_sys::esp_err_t;

#[derive(Debug)]
pub enum WistError {
    EspIdf { context: &'static str, code: esp_err_t },
    PsramUnavailable,
    PsramAllocFailed { requested_bytes: usize },
    PsramVerifyFailed { offset: usize, expected: u8, actual: u8 },
    I2c { op: &'static str, addr: u8, detail: &'static str },
    DeviceIdMismatch { device: &'static str, addr: u8, expected: u8, actual: u8 },
    Display { detail: &'static str },
}

pub type Result<T> = core::result::Result<T, WistError>;

impl WistError {
    pub fn from_esp_err(context: &'static str, code: esp_err_t) -> Self {
        Self::EspIdf { context, code }
    }
}

impl fmt::Display for WistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EspIdf { context, code } => {
                write!(f, "ESP-IDF error in {context}: code={code} (0x{code:x})")
            }
            Self::PsramUnavailable => write!(f, "PSRAM is not initialized or total size is 0"),
            Self::PsramAllocFailed { requested_bytes } => {
                write!(f, "PSRAM allocation failed ({requested_bytes} bytes)")
            }
            Self::PsramVerifyFailed {
                offset,
                expected,
                actual,
            } => write!(
                f,
                "PSRAM readback mismatch at offset {offset}: expected 0x{expected:02x}, got 0x{actual:02x}"
            ),
            Self::I2c { op, addr, detail } => {
                write!(f, "I2C {op} failed at 0x{addr:02x}: {detail}")
            }
            Self::DeviceIdMismatch {
                device,
                addr,
                expected,
                actual,
            } => write!(
                f,
                "{device} at 0x{addr:02x} returned ID 0x{actual:02x} (expected 0x{expected:02x})"
            ),
            Self::Display { detail } => write!(f, "Display error: {detail}"),
        }
    }
}
