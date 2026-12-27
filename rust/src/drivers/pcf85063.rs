//! PCF85063 RTC driver (0x51).
//!
//! Register map verified against Waveshare ESP32-S3-Touch-LCD-1.46B schematic
//! and PCF85063 datasheet (note: seconds register is 0x04 with OS flag 0x80).

use crate::bsp::i2c_addr;
use crate::error::{Result, WistError};
use crate::hal::i2c::I2cBus;
use crate::os::clock::{ClockDateTime, ClockState};

pub const REG_CONTROL_1: u8 = 0x00;
pub const REG_CONTROL_2: u8 = 0x01;
pub const REG_SECONDS: u8 = 0x04;
const OS_BIT_MASK: u8 = 0x80;
const STOP_BIT_MASK: u8 = 0x20;
const MODE_12H_MASK: u8 = 0x02;

#[derive(Debug, Clone, Copy)]
pub struct Pcf85063Snapshot {
    pub ctrl1: u8,
    pub ctrl2: u8,
    pub os_flag_set: bool,
    pub weekday: u8,
    pub date_time: ClockDateTime,
    calendar_bcd_valid: bool,
}

impl Pcf85063Snapshot {
    pub fn clock_state(&self) -> ClockState {
        if self.os_flag_set || self.ctrl1 & (STOP_BIT_MASK | MODE_12H_MASK) != 0
            || !self.calendar_bcd_valid || !self.date_time.is_valid()
        {
            ClockState::Unset
        } else {
            ClockState::Valid(self.date_time)
        }
    }
}

fn bcd_to_dec(val: u8) -> u8 {
    ((val >> 4) * 10) + (val & 0x0F)
}

fn dec_to_bcd(val: u8) -> u8 {
    ((val / 10) << 4) | (val % 10)
}

/// Explicitly sets the PCF85063 wall clock (clears the OS flag bit 0x80).
/// Never called automatically on boot — only from explicit user action.
pub fn set_datetime(bus: &mut I2cBus<'_>, time: ClockDateTime) -> Result<ClockDateTime> {
    let addr = i2c_addr::PCF85063;
    let rtc_error = |detail| WistError::I2c { op: "set_datetime", addr, detail };
    if !time.is_valid() {
        return Err(rtc_error("invalid date or time"));
    }
    let ctrl1 = bus.read_reg(addr, REG_CONTROL_1)?;
    let running_24h = ctrl1 & !(STOP_BIT_MASK | MODE_12H_MASK);
    if running_24h != ctrl1 {
        bus.write_reg(addr, REG_CONTROL_1, running_24h)?;
    }
    // The RTC freezes the calendar during one I2C access. Write all seven registers together.
    let frame = [
        REG_SECONDS,
        dec_to_bcd(time.second), // clears OS
        dec_to_bcd(time.minute),
        dec_to_bcd(time.hour),
        dec_to_bcd(time.day),
        time.weekday(),
        dec_to_bcd(time.month),
        dec_to_bcd((time.year - 2000) as u8),
    ];
    bus.write_regs(addr, &frame)?;
    if let ClockState::Valid(actual) = read_snapshot(bus)?.clock_state() {
        // The editor sets whole minutes. Allow one second to elapse at readback.
        if actual == time || (time.second < 59 && actual == (ClockDateTime { second: time.second + 1, ..time })) {
            return Ok(actual);
        }
    }
    Err(rtc_error("clock readback did not match"))
}

pub fn read_snapshot(bus: &mut I2cBus<'_>) -> Result<Pcf85063Snapshot> {
    let addr = i2c_addr::PCF85063;
    let ctrl1 = bus.read_reg(addr, REG_CONTROL_1)?;
    let ctrl2 = bus.read_reg(addr, REG_CONTROL_2)?;

    let mut raw = [0u8; 7];
    bus.read_regs(addr, REG_SECONDS, &mut raw)?;

    let calendar = [raw[0] & 0x7F, raw[1] & 0x7F, raw[2] & 0x3F, raw[3] & 0x3F, raw[5] & 0x1F, raw[6]];
    let [second, minute, hour, day, month, year] = calendar.map(bcd_to_dec);
    Ok(Pcf85063Snapshot {
        ctrl1,
        ctrl2,
        os_flag_set: (raw[0] & OS_BIT_MASK) != 0,
        weekday: raw[4] & 0x07,
        date_time: ClockDateTime { year: 2000 + u16::from(year), month, day, hour, minute, second },
        calendar_bcd_valid: calendar.iter().all(|v| v & 0x0F <= 9 && v >> 4 <= 9),
    })
}

pub fn print_diagnostics(bus: &mut I2cBus<'_>) {
    match read_snapshot(bus) {
        Ok(s) => {
            let t = s.date_time;
            crate::hal::usb_serial::write_line(&format!(
                "PCF85063 (0x{:02X}): {:04}-{:02}-{:02} {:02}:{:02}:{:02} (wd={} os_lost={} ctrl1=0x{:02X} ctrl2=0x{:02X})",
                i2c_addr::PCF85063,
                t.year, t.month, t.day,
                t.hour, t.minute, t.second,
                s.weekday, s.os_flag_set, s.ctrl1, s.ctrl2
            ));
        }
        Err(e) => crate::hal::usb_serial::write_line(&format!(
            "PCF85063 (0x{:02X}): ERROR ({e})",
            i2c_addr::PCF85063
        )),
    }
}
