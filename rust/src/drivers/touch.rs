//! SPD2010 capacitive touch TDDI driver (I2C 0x53) for W.I.S.T. OS P0.4-Rust.
//!
//! Uses 16-bit big-endian command/register addresses on the wire with clean
//! STOP-terminated write and read phases. Zero `unsafe` code.

use std::thread;
use std::time::Duration;

use crate::bsp::i2c_addr;
use crate::drivers::display;
use crate::drivers::tca9554;
use crate::error::Result;
use crate::hal::i2c::I2cBus;
use crate::hal::usb_serial::write_line;

const REG_HDP_DATA: u16 = 0x0003;
const REG_CLEAR_INT: u16 = 0x0200;
const REG_CPU_START: u16 = 0x0400;
const REG_STATUS: u16 = 0x2000;
const REG_FW_INFO: u16 = 0x2600;
const REG_START: u16 = 0x4600;
const REG_POINT_MODE: u16 = 0x5000;
const REG_HDP_STATUS: u16 = 0xFC02;

const CMD_CLEAR_INT: [u8; 2] = [0x01, 0x00];
const CMD_CPU_START: [u8; 2] = [0x01, 0x00];
const CMD_POINT_MODE: [u8; 2] = [0x00, 0x00];
const CMD_START: [u8; 2] = [0x00, 0x00];

const MAX_HDP_LEN: usize = 64;
const BOOT_POLL_ITERS: usize = 15;
const BOOT_POLL_DELAY_MS: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchPoint {
    pub id: u8,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Copy)]
pub struct TouchFwInfo {
    pub dummy: u32,
    pub dver: u16,
    pub raw_prefix: [u8; 6],
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TouchStats {
    pub ready: bool,
    pub used_tp_reset: bool,
    pub fw_dummy: u32,
    pub fw_dver: u16,
    pub irq_count: u32,
    pub events: u32,
    pub i2c_errors: u32,
    pub malformed_packets: u32,
    pub hdp_acks: u32,
    pub last_point: Option<TouchPoint>,
    pub last_status: [u8; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchStatus {
    pub pt_exist: bool,
    pub tic_in_bios: bool,
    pub tic_in_cpu: bool,
    pub cpu_run: bool,
    pub read_len: u16,
}

/// Parses the 18-byte SPD2010 firmware info payload from `0x2600` (little-endian).
pub fn parse_fw_info(raw: &[u8; 18]) -> TouchFwInfo {
    let dummy = u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]);
    let dver = u16::from_le_bytes([raw[4], raw[5]]);
    let mut raw_prefix = [0u8; 6];
    raw_prefix.copy_from_slice(&raw[..6]);
    TouchFwInfo {
        dummy,
        dver,
        raw_prefix,
    }
}

/// Parses the 4-byte SPD2010 status register from `0x2000`.
pub fn parse_status(status: &[u8; 4]) -> TouchStatus {
    TouchStatus {
        pt_exist: (status[0] & 0x01) != 0,
        tic_in_bios: (status[1] & 0x40) != 0,
        tic_in_cpu: (status[1] & 0x20) != 0,
        cpu_run: (status[1] & 0x08) != 0,
        read_len: u16::from_le_bytes([status[2], status[3]]),
    }
}

/// Parses one primary touch point from an SPD2010 HDP packet (`0x0003`).
/// Returns `Ok(Some(pt))` for valid coordinates, `Ok(None)` for non-touch IDs,
/// or `Err(())` for truncated or out-of-range packets.
pub fn parse_hdp_point(hdp: &[u8], max_w: u16, max_h: u16) -> core::result::Result<Option<TouchPoint>, ()> {
    if hdp.len() < 8 {
        return Err(());
    }
    let id = hdp[4];
    if id > 0x0A {
        return Ok(None);
    }
    let x = (((hdp[7] & 0xF0) as u16) << 4) | (hdp[5] as u16);
    let y = (((hdp[7] & 0x0F) as u16) << 8) | (hdp[6] as u16);
    if x >= max_w || y >= max_h {
        return Err(());
    }
    Ok(Some(TouchPoint { id, x, y }))
}

pub struct Spd2010Touch {
    addr: u8,
    pub stats: TouchStats,
}

impl Spd2010Touch {
    /// Initializes SPD2010 touch using a safe probe-first strategy:
    /// 1. Attempts firmware readout + TDDI CPU boot WITHOUT touching `EXIO1 / TP_RST`.
    /// 2. Only if that fails, pulses `BIT_TP_RST` via single-bit TCA9554 write and retries.
    pub fn init(bus: &mut I2cBus<'_>) -> Self {
        let mut touch = Self {
            addr: i2c_addr::SPD2010_TOUCH,
            stats: TouchStats::default(),
        };

        if touch.try_boot(bus) {
            return touch;
        }

        write_line("[WARN] SPD2010 probe without TP_RST failed; trying single-bit EXIO1 TP_RST pulse");
        touch.stats.used_tp_reset = true;
        if let Err(e) = tca9554::pulse_tp_reset(bus) {
            write_line(&format!("[ERROR] TCA9554 TP_RST pulse failed: {e}"));
            return touch;
        }

        let _ = touch.try_boot(bus);
        touch
    }

    fn try_boot(&mut self, bus: &mut I2cBus<'_>) -> bool {
        if !bus.probe(self.addr) {
            self.stats.i2c_errors = self.stats.i2c_errors.saturating_add(1);
            return false;
        }

        match self.read_fw_info(bus) {
            Ok(info) => {
                self.stats.fw_dummy = info.dummy;
                self.stats.fw_dver = info.dver;
                write_line(&format!(
                    "TOUCH: SPD2010 fw_info dummy=0x{:08X} dver=0x{:04X} raw={:02X?}",
                    info.dummy, info.dver, info.raw_prefix
                ));
            }
            Err(e) => {
                self.stats.i2c_errors = self.stats.i2c_errors.saturating_add(1);
                write_line(&format!("[WARN] SPD2010 fw_info read failed: {e}"));
                return false;
            }
        }

        let mut reached_run = false;
        for _ in 0..BOOT_POLL_ITERS {
            match self.step_state_machine(bus) {
                Ok((_, cpu_run)) => {
                    if cpu_run {
                        reached_run = true;
                    }
                }
                Err(_) => {
                    self.stats.i2c_errors = self.stats.i2c_errors.saturating_add(1);
                }
            }
            thread::sleep(Duration::from_millis(BOOT_POLL_DELAY_MS));
        }

        self.stats.ready = reached_run;
        write_line(&format!(
            "TOUCH: SPD2010 boot {} (tp_reset={}, status={:02X?}, i2c_errs={})",
            if reached_run { "READY" } else { "INCOMPLETE" },
            self.stats.used_tp_reset,
            self.stats.last_status,
            self.stats.i2c_errors
        ));
        reached_run
    }

    pub fn read_fw_info(&self, bus: &mut I2cBus<'_>) -> Result<TouchFwInfo> {
        let mut raw = [0u8; 18];
        bus.read_reg16(self.addr, REG_FW_INFO, &mut raw)?;
        Ok(parse_fw_info(&raw))
    }

    /// Polls SPD2010 when `TOUCH_INT` (GPIO 4) is asserted LOW.
    pub fn poll_on_irq(&mut self, bus: &mut I2cBus<'_>) -> Result<Option<TouchPoint>> {
        self.stats.irq_count = self.stats.irq_count.saturating_add(1);
        match self.step_state_machine(bus) {
            Ok((pt, _)) => {
                if let Some(p) = pt {
                    self.stats.events = self.stats.events.saturating_add(1);
                    self.stats.last_point = Some(p);
                }
                Ok(pt)
            }
            Err(e) => {
                self.stats.i2c_errors = self.stats.i2c_errors.saturating_add(1);
                Err(e)
            }
        }
    }

    /// Reads status register `0x2000` and advances the TDDI state machine.
    /// Returns `(optional_touch_point, cpu_run_flag)`.
    fn step_state_machine(&mut self, bus: &mut I2cBus<'_>) -> Result<(Option<TouchPoint>, bool)> {
        let mut status = [0u8; 4];
        bus.read_reg16(self.addr, REG_STATUS, &mut status)?;
        self.stats.last_status = status;

        let st = parse_status(&status);
        let read_len = st.read_len as usize;

        if st.tic_in_bios {
            bus.write_reg16(self.addr, REG_CLEAR_INT, &CMD_CLEAR_INT)?;
            bus.write_reg16(self.addr, REG_CPU_START, &CMD_CPU_START)?;
            return Ok((None, false));
        }

        if st.tic_in_cpu {
            bus.write_reg16(self.addr, REG_POINT_MODE, &CMD_POINT_MODE)?;
            bus.write_reg16(self.addr, REG_START, &CMD_START)?;
            bus.write_reg16(self.addr, REG_CLEAR_INT, &CMD_CLEAR_INT)?;
            return Ok((None, false));
        }

        if st.cpu_run && read_len == 0 {
            bus.write_reg16(self.addr, REG_CLEAR_INT, &CMD_CLEAR_INT)?;
            return Ok((None, true));
        }

        if st.pt_exist {
            if read_len < 8 || read_len > MAX_HDP_LEN {
                self.stats.malformed_packets = self.stats.malformed_packets.saturating_add(1);
                let mut hdp_status = [0u8; 8];
                if bus.read_reg16(self.addr, REG_HDP_STATUS, &mut hdp_status).is_ok()
                    && hdp_status[5] == 0x82
                {
                    let _ = bus.write_reg16(self.addr, REG_CLEAR_INT, &CMD_CLEAR_INT);
                    self.stats.hdp_acks = self.stats.hdp_acks.saturating_add(1);
                }
                return Ok((None, st.cpu_run));
            }

            let mut hdp = [0u8; MAX_HDP_LEN];
            bus.read_reg16(self.addr, REG_HDP_DATA, &mut hdp[..read_len])?;

            let valid_pt = match parse_hdp_point(
                &hdp[..read_len],
                display::WIDTH as u16,
                display::HEIGHT as u16,
            ) {
                Ok(pt) => pt,
                Err(()) => {
                    self.stats.malformed_packets = self.stats.malformed_packets.saturating_add(1);
                    None
                }
            };

            // Mandatory HDP ACK handshake so the controller does not freeze.
            let mut hdp_status = [0u8; 8];
            bus.read_reg16(self.addr, REG_HDP_STATUS, &mut hdp_status)?;
            if hdp_status[5] == 0x82 {
                bus.write_reg16(self.addr, REG_CLEAR_INT, &CMD_CLEAR_INT)?;
                self.stats.hdp_acks = self.stats.hdp_acks.saturating_add(1);
            }

            return Ok((valid_pt, st.cpu_run));
        }

        Ok((None, st.cpu_run))
    }

    pub fn format_summary(&self) -> String {
        let last = match self.stats.last_point {
            Some(p) => format!("({},{})", p.x, p.y),
            None => "none".to_string(),
        };
        format!(
            "TOUCH: ready={} tp_rst={} fw=0x{:08X}/0x{:04X} irqs={} events={} errs={} bad_pkt={} acks={} last={}",
            self.stats.ready,
            self.stats.used_tp_reset,
            self.stats.fw_dummy,
            self.stats.fw_dver,
            self.stats.irq_count,
            self.stats.events,
            self.stats.i2c_errors,
            self.stats.malformed_packets,
            self.stats.hdp_acks,
            last
        )
    }
}
