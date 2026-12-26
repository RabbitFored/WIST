//! Read-only diagnostic driver for the PCF85063 RTC (0x51).
//!
//! Register map verified against Waveshare ESP32-S3-Touch-LCD-1.46B schematic
//! and PCF85063 datasheet (note: seconds register is 0x04 with OS flag 0x80).

use crate::bsp::i2c_addr;
use crate::error::Result;
use crate::hal::i2c::I2cBus;

pub const REG_CONTROL_1: u8 = 0x00;
pub const REG_CONTROL_2: u8 = 0x01;
pub const REG_SECONDS: u8 = 0x04;
const OS_BIT_MASK: u8 = 0x80;

#[derive(Debug, Clone, Copy)]
pub struct Pcf85063Snapshot {
    pub ctrl1: u8,
    pub ctrl2: u8,
    pub os_flag_set: bool,
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

fn bcd_to_dec(val: u8) -> u8 {
    ((val >> 4) * 10) + (val & 0x0F)
}

pub fn read_snapshot(bus: &mut I2cBus<'_>) -> Result<Pcf85063Snapshot> {
    let addr = i2c_addr::PCF85063;
    let ctrl1 = bus.read_reg(addr, REG_CONTROL_1)?;
    let ctrl2 = bus.read_reg(addr, REG_CONTROL_2)?;

    let mut raw = [0u8; 7];
    bus.read_regs(addr, REG_SECONDS, &mut raw)?;

    Ok(Pcf85063Snapshot {
        ctrl1,
        ctrl2,
        os_flag_set: (raw[0] & OS_BIT_MASK) != 0,
        second: bcd_to_dec(raw[0] & 0x7F),
        minute: bcd_to_dec(raw[1] & 0x7F),
        hour: bcd_to_dec(raw[2] & 0x3F),
        day: bcd_to_dec(raw[3] & 0x3F),
        weekday: raw[4] & 0x07,
        month: bcd_to_dec(raw[5] & 0x1F),
        year: 2000u16 + bcd_to_dec(raw[6]) as u16,
    })
}

pub fn print_diagnostics(bus: &mut I2cBus<'_>) {
    match read_snapshot(bus) {
        Ok(s) => {
            crate::hal::usb_serial::write_line(&format!(
                "PCF85063 (0x{:02X}): {:04}-{:02}-{:02} {:02}:{:02}:{:02} (wd={} os_lost={} ctrl1=0x{:02X} ctrl2=0x{:02X})",
                i2c_addr::PCF85063,
                s.year, s.month, s.day,
                s.hour, s.minute, s.second,
                s.weekday, s.os_flag_set, s.ctrl1, s.ctrl2
            ));
        }
        Err(e) => crate::hal::usb_serial::write_line(&format!(
            "PCF85063 (0x{:02X}): ERROR ({e})",
            i2c_addr::PCF85063
        )),
    }
}
