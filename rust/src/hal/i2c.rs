//! Safe I2C HAL wrapper built on esp-idf-hal.

use esp_idf_hal::delay::TickType;
use esp_idf_hal::gpio::AnyIOPin;
use esp_idf_hal::i2c::{I2cConfig, I2cDriver, I2C0};
use esp_idf_hal::units::Hertz;

use crate::bsp;
use crate::error::{Result, WistError};

/// Conservative per-transaction timeout for diagnostic reads and scans.
const I2C_TIMEOUT_MS: u64 = 100;

pub struct I2cBus<'d> {
    driver: I2cDriver<'d>,
}

impl<'d> I2cBus<'d> {
    pub fn new(i2c: I2C0<'d>, sda: AnyIOPin<'d>, scl: AnyIOPin<'d>, freq_hz: u32) -> Result<Self> {
        let config = I2cConfig::new()
            .baudrate(Hertz(freq_hz))
            .sda_enable_pullup(true)
            .scl_enable_pullup(true);
        let driver = I2cDriver::new(i2c, sda, scl, &config)
            .map_err(|e| WistError::from_esp_err("I2cDriver::new", e.code()))?;
        Ok(Self { driver })
    }

    fn timeout(&self) -> u32 {
        TickType::new_millis(I2C_TIMEOUT_MS).ticks()
    }

    /// Probes a 7-bit address with a zero-byte write (no register mutation).
    pub fn probe(&mut self, addr: u8) -> bool {
        self.driver.write(addr, &[], self.timeout()).is_ok()
    }

    /// Scans the standard 7-bit address range and returns all ACKing addresses.
    pub fn scan(&mut self) -> Vec<u8> {
        let mut found = Vec::new();
        for addr in bsp::i2c::SCAN_START_ADDR..=bsp::i2c::SCAN_END_ADDR {
            if self.probe(addr) {
                found.push(addr);
            }
        }
        found
    }

    /// Writes a 1-byte register address and reads `buf.len()` bytes back.
    pub fn read_regs(&mut self, addr: u8, reg: u8, buf: &mut [u8]) -> Result<()> {
        self.driver
            .write_read(addr, &[reg], buf, self.timeout())
            .map_err(|_| WistError::I2c {
                op: "write_read",
                addr,
                detail: "no ACK or timeout",
            })
    }

    pub fn read_reg(&mut self, addr: u8, reg: u8) -> Result<u8> {
        let mut out = [0u8; 1];
        self.read_regs(addr, reg, &mut out)?;
        Ok(out[0])
    }

    /// Writes a 1-byte register address followed by a 1-byte value.
    pub fn write_reg(&mut self, addr: u8, reg: u8, val: u8) -> Result<()> {
        self.driver
            .write(addr, &[reg, val], self.timeout())
            .map_err(|_| WistError::I2c {
                op: "write_reg",
                addr,
                detail: "no ACK or timeout",
            })
    }

    /// Writes a starting register address followed by consecutive register values.
    pub fn write_regs(&mut self, addr: u8, frame: &[u8]) -> Result<()> {
        self.driver.write(addr, frame, self.timeout()).map_err(|_| WistError::I2c {
            op: "write_regs",
            addr,
            detail: "no ACK or timeout",
        })
    }

    /// Writes a 16-bit big-endian command/register address followed by `data`
    /// in a single STOP-terminated transaction (used by SPD2010 TDDI).
    pub fn write_reg16(&mut self, addr: u8, reg: u16, data: &[u8]) -> Result<()> {
        if data.len() > 64 {
            return Err(WistError::I2c {
                op: "write_reg16",
                addr,
                detail: "payload exceeds 64 bytes",
            });
        }
        let mut frame = [0u8; 66];
        frame[0] = (reg >> 8) as u8;
        frame[1] = (reg & 0xFF) as u8;
        frame[2..2 + data.len()].copy_from_slice(data);
        self.driver
            .write(addr, &frame[..2 + data.len()], self.timeout())
            .map_err(|_| WistError::I2c {
                op: "write_reg16",
                addr,
                detail: "no ACK or timeout",
            })
    }

    /// Reads `buf.len()` bytes from a 16-bit big-endian command/register address
    /// using separate STOP-terminated write and read phases (avoids ESP-IDF
    /// error 259 on SPD2010).
    pub fn read_reg16(&mut self, addr: u8, reg: u16, buf: &mut [u8]) -> Result<()> {
        let cmd = [(reg >> 8) as u8, (reg & 0xFF) as u8];
        self.driver
            .write(addr, &cmd, self.timeout())
            .map_err(|_| WistError::I2c {
                op: "read_reg16_addr",
                addr,
                detail: "no ACK or timeout",
            })?;
        self.driver
            .read(addr, buf, self.timeout())
            .map_err(|_| WistError::I2c {
                op: "read_reg16_data",
                addr,
                detail: "no ACK or timeout",
            })
    }
}
