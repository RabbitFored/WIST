//! TCA9554 8-bit I2C IO expander driver (0x20).
//!
//! Verified Waveshare ESP32-S3-Touch-LCD-1.46B bit mapping:
//! - Bit 1 (0x02): TP_RST   (EXIO1, active LOW)
//! - Bit 2 (0x04): LCD_RST  (EXIO2, active LOW)
//! - Bit 3 (0x08): SD_CS/D3 (EXIO3)
//!
//! On P0.3-Rust, ONLY bit 2 (LCD_RST) is configured as output for a controlled
//! hardware reset pulse. All other bits remain untouched (INPUT with external
//! pull-ups holding them HIGH).

use std::thread;
use std::time::Duration;

use crate::bsp::i2c_addr;
use crate::error::Result;
use crate::hal::i2c::I2cBus;

pub const REG_INPUT_PORT: u8 = 0x00;
pub const REG_OUTPUT_PORT: u8 = 0x01;
pub const REG_POLARITY_INV: u8 = 0x02;
pub const REG_CONFIG: u8 = 0x03;

/// Verified bit masks (0-indexed register bits).
#[allow(dead_code)]
pub const BIT_TP_RST: u8 = 1 << 1; // 0x02 (EXIO1)
pub const BIT_LCD_RST: u8 = 1 << 2; // 0x04 (EXIO2)

#[derive(Debug, Clone, Copy)]
pub struct Tca9554Snapshot {
    pub input: u8,
    pub output: u8,
    pub polarity: u8,
    pub config: u8,
}

pub fn read_snapshot(bus: &mut I2cBus<'_>) -> Result<Tca9554Snapshot> {
    let addr = i2c_addr::TCA9554;
    Ok(Tca9554Snapshot {
        input: bus.read_reg(addr, REG_INPUT_PORT)?,
        output: bus.read_reg(addr, REG_OUTPUT_PORT)?,
        polarity: bus.read_reg(addr, REG_POLARITY_INV)?,
        config: bus.read_reg(addr, REG_CONFIG)?,
    })
}

/// Safely resets ONLY the LCD controller via TCA9554 bit 2 (`LCD_RST`).
/// Preloads OUTPUT bit 2 HIGH before enabling output direction so there is no
/// spurious glitch, then pulses LOW for 100 ms and HIGH for 120 ms.
pub fn pulse_lcd_reset(bus: &mut I2cBus<'_>) -> Result<()> {
    let addr = i2c_addr::TCA9554;
    let snap = read_snapshot(bus)?;

    // Preserve all other bits; ensure LCD_RST output latch is HIGH first.
    let out_high = snap.output | BIT_LCD_RST;
    let out_low = snap.output & !BIT_LCD_RST;
    let cfg_lcd_out = snap.config & !BIT_LCD_RST;

    bus.write_reg(addr, REG_OUTPUT_PORT, out_high)?;
    bus.write_reg(addr, REG_CONFIG, cfg_lcd_out)?;
    thread::sleep(Duration::from_millis(20));

    // Active-LOW LCD reset pulse.
    bus.write_reg(addr, REG_OUTPUT_PORT, out_low)?;
    thread::sleep(Duration::from_millis(100));

    // Release reset (HIGH) and wait for controller startup.
    bus.write_reg(addr, REG_OUTPUT_PORT, out_high)?;
    thread::sleep(Duration::from_millis(120));

    Ok(())
}

/// Safely resets ONLY the touch controller via TCA9554 bit 1 (`TP_RST`).
/// Preloads OUTPUT bit 1 HIGH before enabling output direction so there is no
/// spurious glitch, then pulses LOW for 50 ms and HIGH for 120 ms.
/// Leaves all other bits (including `LCD_RST`) strictly untouched.
pub fn pulse_tp_reset(bus: &mut I2cBus<'_>) -> Result<()> {
    let addr = i2c_addr::TCA9554;
    let snap = read_snapshot(bus)?;

    let out_high = snap.output | BIT_TP_RST;
    let out_low = snap.output & !BIT_TP_RST;
    let cfg_tp_out = snap.config & !BIT_TP_RST;

    bus.write_reg(addr, REG_OUTPUT_PORT, out_high)?;
    bus.write_reg(addr, REG_CONFIG, cfg_tp_out)?;
    thread::sleep(Duration::from_millis(20));

    bus.write_reg(addr, REG_OUTPUT_PORT, out_low)?;
    thread::sleep(Duration::from_millis(50));

    bus.write_reg(addr, REG_OUTPUT_PORT, out_high)?;
    thread::sleep(Duration::from_millis(120));

    Ok(())
}

pub fn print_diagnostics(bus: &mut I2cBus<'_>) {
    match read_snapshot(bus) {
        Ok(s) => {
            crate::hal::usb_serial::write_line(&format!(
                "TCA9554 (0x{:02X}) : INPUT=0x{:02X} OUTPUT=0x{:02X} POLARITY=0x{:02X} CONFIG=0x{:02X}",
                i2c_addr::TCA9554, s.input, s.output, s.polarity, s.config
            ));
        }
        Err(e) => crate::hal::usb_serial::write_line(&format!(
            "TCA9554 (0x{:02X}) : ERROR ({e})",
            i2c_addr::TCA9554
        )),
    }
}
