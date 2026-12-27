//! Read-only diagnostic driver for the QMI8658 6-axis IMU (0x6B).
//!
//! Reads identity, revision, and control registers without modifying sensor
//! power or sampling mode.

use crate::bsp::i2c_addr;
use crate::error::{Result, WistError};
use crate::hal::i2c::I2cBus;

pub const REG_WHO_AM_I: u8 = 0x00;
pub const REG_REVISION_ID: u8 = 0x01;
pub const REG_CTRL1: u8 = 0x02;
pub const REG_CTRL2: u8 = 0x03;
pub const REG_CTRL3: u8 = 0x04;
pub const REG_CTRL7: u8 = 0x08;
pub const REG_AX_L: u8 = 0x35;

pub const EXPECTED_WHO_AM_I: u8 = 0x05;

#[derive(Debug, Clone, Copy)]
pub struct Qmi8658Snapshot {
    pub who_am_i: u8,
    pub revision_id: u8,
    pub ctrl1: u8,
    pub ctrl2: u8,
    pub ctrl3: u8,
    pub ctrl7: u8,
    pub accel_raw: Option<[i16; 3]>,
}

pub fn read_snapshot(bus: &mut I2cBus<'_>) -> Result<Qmi8658Snapshot> {
    let addr = i2c_addr::QMI8658;
    let who_am_i = bus.read_reg(addr, REG_WHO_AM_I)?;
    if who_am_i != EXPECTED_WHO_AM_I {
        return Err(WistError::DeviceIdMismatch {
            device: "QMI8658",
            addr,
            expected: EXPECTED_WHO_AM_I,
            actual: who_am_i,
        });
    }

    let revision_id = bus.read_reg(addr, REG_REVISION_ID)?;
    let ctrl1 = bus.read_reg(addr, REG_CTRL1)?;
    let ctrl2 = bus.read_reg(addr, REG_CTRL2)?;
    let ctrl3 = bus.read_reg(addr, REG_CTRL3)?;
    let ctrl7 = bus.read_reg(addr, REG_CTRL7)?;

    // Only read raw accelerometer registers if accel bit (bit 0) is already enabled.
    let accel_raw = if (ctrl7 & 0x01) != 0 {
        let mut raw = [0u8; 6];
        bus.read_regs(addr, REG_AX_L, &mut raw)?;
        Some([
            i16::from_le_bytes([raw[0], raw[1]]),
            i16::from_le_bytes([raw[2], raw[3]]),
            i16::from_le_bytes([raw[4], raw[5]]),
        ])
    } else {
        None
    };

    Ok(Qmi8658Snapshot {
        who_am_i,
        revision_id,
        ctrl1,
        ctrl2,
        ctrl3,
        ctrl7,
        accel_raw,
    })
}

/// Safely enables QMI8658 accelerometer only (`±4g`, `~62.5 Hz`, low-power).
/// Leaves gyroscope off to conserve battery.
pub fn enable_accel(bus: &mut I2cBus<'_>) -> Result<()> {
    let addr = i2c_addr::QMI8658;
    let who = bus.read_reg(addr, REG_WHO_AM_I)?;
    if who != EXPECTED_WHO_AM_I {
        return Err(WistError::DeviceIdMismatch {
            device: "QMI8658",
            addr,
            expected: EXPECTED_WHO_AM_I,
            actual: who,
        });
    }
    // CTRL2: aFS = ±4g (0b001 << 4 = 0x10), aODR = 62.5 Hz (0b0111 = 0x07) -> 0x17
    bus.write_reg(addr, REG_CTRL2, 0x17)?;
    // CTRL7: enable accelerometer (bit 0 = 1)
    bus.write_reg(addr, REG_CTRL7, 0x01)?;
    Ok(())
}

/// Reads accelerometer in units of `g` (assuming `±4g` range => 8192 LSB/g).
pub fn read_accel_g(bus: &mut I2cBus<'_>) -> Result<[f32; 3]> {
    let mut raw = [0u8; 6];
    bus.read_regs(i2c_addr::QMI8658, REG_AX_L, &mut raw)?;
    let ax = i16::from_le_bytes([raw[0], raw[1]]) as f32 / 8192.0;
    let ay = i16::from_le_bytes([raw[2], raw[3]]) as f32 / 8192.0;
    let az = i16::from_le_bytes([raw[4], raw[5]]) as f32 / 8192.0;
    Ok([ax, ay, az])
}

pub fn print_diagnostics(bus: &mut I2cBus<'_>) {
    match read_snapshot(bus) {
        Ok(s) => {
            crate::hal::usb_serial::write_line(&format!(
                "QMI8658 (0x{:02X}) : WHO_AM_I=0x{:02X} REV=0x{:02X} CTRL1=0x{:02X} CTRL2=0x{:02X} CTRL3=0x{:02X} CTRL7=0x{:02X}",
                i2c_addr::QMI8658,
                s.who_am_i, s.revision_id, s.ctrl1, s.ctrl2, s.ctrl3, s.ctrl7
            ));
            if let Some([ax, ay, az]) = s.accel_raw {
                crate::hal::usb_serial::write_line(&format!(
                    "                  accel_raw=({ax}, {ay}, {az})"
                ));
            } else {
                crate::hal::usb_serial::write_line(
                    "                  sensors currently disabled (read-only mode)",
                );
            }
        }
        Err(e) => crate::hal::usb_serial::write_line(&format!(
            "QMI8658 (0x{:02X}) : ERROR ({e})",
            i2c_addr::QMI8658
        )),
    }
}
