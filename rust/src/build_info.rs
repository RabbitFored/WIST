//! Build-time metadata for W.I.S.T. OS firmware identification.

pub const FIRMWARE_NAME: &str = "W.I.S.T. OS P0.4-Rust";
#[allow(dead_code)]
pub const BOARD_NAME: &str = "Waveshare ESP32-S3-Touch-LCD-1.46B";
pub const PROTOCOL_VERSION: &str = "1";
pub const PKG_NAME: &str = env!("CARGO_PKG_NAME");
pub const PKG_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(debug_assertions)]
pub const BUILD_PROFILE: &str = "debug";
#[cfg(not(debug_assertions))]
pub const BUILD_PROFILE: &str = "release";

pub const TARGET_ARCH: &str = "xtensa-esp32s3-espidf";
