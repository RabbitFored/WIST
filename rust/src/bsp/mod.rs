//! Board Support Package for Waveshare ESP32-S3-Touch-LCD-1.46B.
//!
//! Pin assignments cross-checked against Waveshare wiki/schematic references
//! and existing W.I.S.T. Arduino examples. Unverified TCA9554 power/reset
//! output mutations are intentionally omitted in P0.2-Rust.

pub const BOARD_MODEL: &str = "Waveshare ESP32-S3-Touch-LCD-1.46B";
pub const MCU_VARIANT: &str = "ESP32-S3R8 (16 MB Flash, 8 MB OPI PSRAM)";

/// Shared internal I2C bus (IO Expander, RTC, IMU, Touch TDDI).
pub mod i2c {
    pub const SDA_GPIO: i32 = 11;
    pub const SCL_GPIO: i32 = 10;
    /// Conservative 100 kHz for read-only bring-up and bus diagnostics.
    pub const DIAGNOSTIC_FREQ_HZ: u32 = 100_000;
    pub const SCAN_START_ADDR: u8 = 0x08;
    pub const SCAN_END_ADDR: u8 = 0x77;
}

/// Verified 7-bit I2C device addresses on the shared internal bus.
pub mod i2c_addr {
    /// TCA9554 8-bit I/O expander.
    pub const TCA9554: u8 = 0x20;
    /// PCF85063 RTC (note: repo notes previously mislabeled this PCF8563).
    pub const PCF85063: u8 = 0x51;
    /// SPD2010 TDDI capacitive touch controller.
    pub const SPD2010_TOUCH: u8 = 0x53;
    /// QMI8658 6-axis IMU (accelerometer + gyroscope).
    pub const QMI8658: u8 = 0x6B;
}

/// Returns a human-readable label for known onboard I2C addresses.
pub fn identify_i2c_device(addr: u8) -> &'static str {
    match addr {
        i2c_addr::TCA9554 => "TCA9554 (IO Expander)",
        i2c_addr::PCF85063 => "PCF85063 (RTC)",
        i2c_addr::SPD2010_TOUCH => "SPD2010 (Touch TDDI)",
        i2c_addr::QMI8658 => "QMI8658 (6-axis IMU)",
        _ => "Unknown",
    }
}

/// Reference GPIO map (documented only — NOT initialized in P0.2-Rust).
#[allow(dead_code)]
pub mod pins_reference {
    pub const LCD_CS: i32 = 21;
    pub const LCD_SCK: i32 = 40;
    pub const LCD_D0: i32 = 46;
    pub const LCD_D1: i32 = 45;
    pub const LCD_D2: i32 = 42;
    pub const LCD_D3: i32 = 41;
    pub const LCD_BL: i32 = 5;
    pub const TOUCH_INT: i32 = 4;
    pub const PWR_BTN: i32 = 6;
    pub const PWR_LATCH: i32 = 7;
    pub const BAT_ADC: i32 = 8;
    pub const I2S_SPK_LRCK: i32 = 38;
    pub const I2S_SPK_BCK: i32 = 48;
    pub const I2S_SPK_DIN: i32 = 47;
    pub const I2S_MIC_WS: i32 = 2;
    pub const I2S_MIC_SCK: i32 = 15;
    pub const I2S_MIC_SD: i32 = 39;
    pub const SD_CLK: i32 = 14;
    pub const SD_CMD: i32 = 17;
    pub const SD_D0: i32 = 16;
}
