//! Native ESP-IDF QSPI master HAL for the SPD2010 412x412 display.
//!
//! Uses `esp-idf-sys` generated bindings for `spi_master` (`SPI2_HOST`),
//! manual GPIO chip-select (`GPIO 21`), `SPI_MODE3`, and a small internal
//! DMA-capable staging buffer so a full RGB565 framebuffer can live in OPI PSRAM.

use core::ffi::c_void;
use core::mem;
use core::ptr;

use esp_idf_sys as sys;

use crate::error::{Result, WistError};

/// Pixels staged per internal DMA transfer chunk (8192 px = 16 KB, ~20 rows).
pub const DMA_CHUNK_PIXELS: usize = 8192;
pub const DMA_CHUNK_BYTES: usize = DMA_CHUNK_PIXELS * 2;

/// Default conservative QSPI clock (40 MHz; SPD2010 supports up to 80 MHz).
pub const QSPI_CLOCK_HZ: i32 = 40_000_000;

/// QSPI wire opcodes matching `Arduino_ESP32QSPI` for SPD2010.
const CMD_WRITE_REG: u16 = 0x02;
const CMD_WRITE_PIXELS: u16 = 0x32;
const ADDR_RAMWR_STREAM: u64 = 0x00_3C_00;

pub struct QspiBus {
    handle: sys::spi_device_handle_t,
    cs_gpio: i32,
    dma_buf: *mut u8,
}

impl QspiBus {
    pub fn new(
        cs_gpio: i32,
        sck_gpio: i32,
        d0_gpio: i32,
        d1_gpio: i32,
        d2_gpio: i32,
        d3_gpio: i32,
        clock_hz: i32,
    ) -> Result<Self> {
        unsafe {
            // Configure manual CS pin as output, initially deasserted (HIGH).
            let cs = cs_gpio as sys::gpio_num_t;
            let err = sys::gpio_set_direction(cs, sys::gpio_mode_t_GPIO_MODE_OUTPUT);
            if err != sys::ESP_OK {
                return Err(WistError::from_esp_err("gpio_set_direction(CS)", err));
            }
            let _ = sys::gpio_set_level(cs, 1);

            let mut bus_cfg: sys::spi_bus_config_t = mem::zeroed();
            bus_cfg.__bindgen_anon_1.mosi_io_num = d0_gpio;
            bus_cfg.__bindgen_anon_2.miso_io_num = d1_gpio;
            bus_cfg.sclk_io_num = sck_gpio;
            bus_cfg.__bindgen_anon_3.quadwp_io_num = d2_gpio;
            bus_cfg.__bindgen_anon_4.quadhd_io_num = d3_gpio;
            bus_cfg.data4_io_num = -1;
            bus_cfg.data5_io_num = -1;
            bus_cfg.data6_io_num = -1;
            bus_cfg.data7_io_num = -1;
            bus_cfg.max_transfer_sz = (DMA_CHUNK_BYTES + 16) as i32;
            bus_cfg.flags = sys::SPICOMMON_BUSFLAG_MASTER | sys::SPICOMMON_BUSFLAG_GPIO_PINS;

            let err = sys::spi_bus_initialize(
                sys::spi_host_device_t_SPI2_HOST,
                &bus_cfg,
                sys::spi_common_dma_t_SPI_DMA_CH_AUTO,
            );
            if err != sys::ESP_OK {
                return Err(WistError::from_esp_err("spi_bus_initialize", err));
            }

            let mut dev_cfg: sys::spi_device_interface_config_t = mem::zeroed();
            dev_cfg.command_bits = 8;
            dev_cfg.address_bits = 24;
            dev_cfg.dummy_bits = 0;
            dev_cfg.mode = 3; // SPD2010 requires SPI_MODE3
            dev_cfg.clock_source = sys::soc_periph_spi_clk_src_t_SPI_CLK_SRC_DEFAULT;
            dev_cfg.clock_speed_hz = clock_hz;
            dev_cfg.spics_io_num = -1; // manual CS control across chunked QIO transfers
            dev_cfg.flags = sys::SPI_DEVICE_HALFDUPLEX;
            dev_cfg.queue_size = 1;

            let mut handle: sys::spi_device_handle_t = ptr::null_mut();
            let err = sys::spi_bus_add_device(
                sys::spi_host_device_t_SPI2_HOST,
                &dev_cfg,
                &mut handle,
            );
            if err != sys::ESP_OK {
                let _ = sys::spi_bus_free(sys::spi_host_device_t_SPI2_HOST);
                return Err(WistError::from_esp_err("spi_bus_add_device", err));
            }

            let dma_buf = sys::heap_caps_aligned_alloc(
                16,
                DMA_CHUNK_BYTES,
                sys::MALLOC_CAP_DMA | sys::MALLOC_CAP_INTERNAL,
            ) as *mut u8;
            if dma_buf.is_null() {
                let _ = sys::spi_bus_remove_device(handle);
                let _ = sys::spi_bus_free(sys::spi_host_device_t_SPI2_HOST);
                return Err(WistError::Display {
                    detail: "Failed to allocate 16KB internal DMA buffer",
                });
            }

            Ok(Self {
                handle,
                cs_gpio,
                dma_buf,
            })
        }
    }

    #[inline]
    fn cs_low(&self) {
        unsafe {
            let _ = sys::gpio_set_level(self.cs_gpio as sys::gpio_num_t, 0);
        }
    }

    #[inline]
    fn cs_high(&self) {
        unsafe {
            let _ = sys::gpio_set_level(self.cs_gpio as sys::gpio_num_t, 1);
        }
    }

    fn polling_transmit(&mut self, trans: &mut sys::spi_transaction_t) -> Result<()> {
        let err = unsafe { sys::spi_device_polling_transmit(self.handle, trans) };
        if err != sys::ESP_OK {
            return Err(WistError::from_esp_err("spi_device_polling_transmit", err));
        }
        Ok(())
    }

    pub fn write_cmd(&mut self, cmd: u8) -> Result<()> {
        let mut t: sys::spi_transaction_t = unsafe { mem::zeroed() };
        t.flags = sys::SPI_TRANS_MULTILINE_CMD | sys::SPI_TRANS_MULTILINE_ADDR;
        t.cmd = CMD_WRITE_REG;
        t.addr = (cmd as u64) << 8;
        t.length = 0;

        self.cs_low();
        let res = self.polling_transmit(&mut t);
        self.cs_high();
        res
    }

    pub fn write_cmd_bytes(&mut self, cmd: u8, data: &[u8]) -> Result<()> {
        let mut t: sys::spi_transaction_t = unsafe { mem::zeroed() };
        t.flags = sys::SPI_TRANS_MULTILINE_CMD | sys::SPI_TRANS_MULTILINE_ADDR;
        t.cmd = CMD_WRITE_REG;
        t.addr = (cmd as u64) << 8;
        t.length = data.len() * 8;

        self.cs_low();
        let res = if data.is_empty() {
            self.polling_transmit(&mut t)
        } else if data.len() <= DMA_CHUNK_BYTES {
            unsafe {
                ptr::copy_nonoverlapping(data.as_ptr(), self.dma_buf, data.len());
            }
            t.__bindgen_anon_1.tx_buffer = self.dma_buf as *const c_void;
            self.polling_transmit(&mut t)
        } else {
            Err(WistError::Display {
                detail: "write_cmd_bytes payload exceeds DMA staging buffer",
            })
        };
        self.cs_high();
        res
    }

    pub fn write_cmd_u8(&mut self, cmd: u8, value: u8) -> Result<()> {
        self.write_cmd_bytes(cmd, &[value])
    }

    pub fn write_cmd_u16_u16(&mut self, cmd: u8, v1: u16, v2: u16) -> Result<()> {
        let [a, b] = v1.to_be_bytes();
        let [c, d] = v2.to_be_bytes();
        self.write_cmd_bytes(cmd, &[a, b, c, d])
    }

    /// Streams big-endian RGB565 pixels over 4-line QIO in DMA-sized chunks.
    pub fn write_pixels_qio(&mut self, pixels_be: &[u8]) -> Result<()> {
        if pixels_be.is_empty() {
            return Ok(());
        }
        let mut offset = 0usize;
        let mut first = true;
        self.cs_low();

        let res = (|| {
            while offset < pixels_be.len() {
                let chunk_len = (pixels_be.len() - offset).min(DMA_CHUNK_BYTES);
                unsafe {
                    ptr::copy_nonoverlapping(
                        pixels_be.as_ptr().add(offset),
                        self.dma_buf,
                        chunk_len,
                    );
                }

                let mut ext: sys::spi_transaction_ext_t = unsafe { mem::zeroed() };
                if first {
                    ext.base.flags = sys::SPI_TRANS_MODE_QIO;
                    ext.base.cmd = CMD_WRITE_PIXELS;
                    ext.base.addr = ADDR_RAMWR_STREAM;
                    first = false;
                } else {
                    ext.base.flags = sys::SPI_TRANS_MODE_QIO
                        | sys::SPI_TRANS_VARIABLE_CMD
                        | sys::SPI_TRANS_VARIABLE_ADDR
                        | sys::SPI_TRANS_VARIABLE_DUMMY;
                    ext.command_bits = 0;
                    ext.address_bits = 0;
                    ext.dummy_bits = 0;
                }
                ext.base.__bindgen_anon_1.tx_buffer = self.dma_buf as *const c_void;
                ext.base.length = chunk_len * 8;

                let trans_ptr = &mut ext.base as *mut sys::spi_transaction_t;
                let err = unsafe { sys::spi_device_polling_transmit(self.handle, trans_ptr) };
                if err != sys::ESP_OK {
                    return Err(WistError::from_esp_err("spi_device_polling_transmit(QIO)", err));
                }
                offset += chunk_len;
            }
            Ok(())
        })();

        self.cs_high();
        res
    }

    /// Streams a rectangular sub-region from a row-major big-endian RGB565
    /// framebuffer straight through `self.dma_buf` (zero extra stack or heap).
    pub fn write_region_qio(
        &mut self,
        fb_be: &[u8],
        fb_width: usize,
        x: usize,
        y: usize,
        w: usize,
        h: usize,
    ) -> Result<()> {
        if w == 0 || h == 0 {
            return Ok(());
        }
        let row_bytes = w * 2;
        let stride = fb_width * 2;
        let max_rows_per_chunk = (DMA_CHUNK_BYTES / row_bytes).max(1);
        let mut row = 0usize;
        let mut first = true;
        self.cs_low();

        let res = (|| {
            while row < h {
                let rows_this_chunk = (h - row).min(max_rows_per_chunk);
                let chunk_len = rows_this_chunk * row_bytes;
                unsafe {
                    for r in 0..rows_this_chunk {
                        let src_off = (y + row + r) * stride + x * 2;
                        let dst_off = r * row_bytes;
                        ptr::copy_nonoverlapping(
                            fb_be.as_ptr().add(src_off),
                            self.dma_buf.add(dst_off),
                            row_bytes,
                        );
                    }
                }

                let mut ext: sys::spi_transaction_ext_t = unsafe { mem::zeroed() };
                if first {
                    ext.base.flags = sys::SPI_TRANS_MODE_QIO;
                    ext.base.cmd = CMD_WRITE_PIXELS;
                    ext.base.addr = ADDR_RAMWR_STREAM;
                    first = false;
                } else {
                    ext.base.flags = sys::SPI_TRANS_MODE_QIO
                        | sys::SPI_TRANS_VARIABLE_CMD
                        | sys::SPI_TRANS_VARIABLE_ADDR
                        | sys::SPI_TRANS_VARIABLE_DUMMY;
                    ext.command_bits = 0;
                    ext.address_bits = 0;
                    ext.dummy_bits = 0;
                }
                ext.base.__bindgen_anon_1.tx_buffer = self.dma_buf as *const c_void;
                ext.base.length = chunk_len * 8;

                let trans_ptr = &mut ext.base as *mut sys::spi_transaction_t;
                let err = unsafe { sys::spi_device_polling_transmit(self.handle, trans_ptr) };
                if err != sys::ESP_OK {
                    return Err(WistError::from_esp_err("spi_device_polling_transmit(region)", err));
                }
                row += rows_this_chunk;
            }
            Ok(())
        })();

        self.cs_high();
        res
    }
}

impl Drop for QspiBus {
    fn drop(&mut self) {
        unsafe {
            if !self.dma_buf.is_null() {
                sys::heap_caps_free(self.dma_buf as *mut c_void);
                self.dma_buf = ptr::null_mut();
            }
            let _ = sys::spi_bus_remove_device(self.handle);
            let _ = sys::spi_bus_free(sys::spi_host_device_t_SPI2_HOST);
        }
    }
}
