//! SPD2010 412x412 round QSPI display driver for Waveshare ESP32-S3-Touch-LCD-1.46B.
//!
//! Uses:
//! - TCA9554 bit 2 (`0x04`) for safe single-bit LCD hardware reset
//! - `QspiBus` (SPI2_HOST, manual CS=21, MODE3, 40 MHz, chunked DMA staging)
//! - LEDC PWM on GPIO 5 (5 kHz, 8-bit) for conservative backlight dimming

use std::mem;
use std::thread;
use std::time::Duration;

use esp_idf_sys as sys;

use crate::bsp;
use crate::diagnostics;
use crate::drivers::display_init_table::{InitOp, SPD2010_INIT_OPS};
use crate::drivers::tca9554;
use crate::error::{Result, WistError};
use crate::graphics::color::Rgb565;
use crate::graphics::Framebuffer;
use crate::hal::i2c::I2cBus;
use crate::hal::qspi::{QspiBus, QSPI_CLOCK_HZ};

pub const WIDTH: usize = 412;
pub const HEIGHT: usize = 412;
pub const INITIAL_BACKLIGHT_PCT: u8 = 40;

const CMD_INVOFF: u8 = 0x20;
const CMD_CASET: u8 = 0x2A;
const CMD_PASET: u8 = 0x2B;
const CMD_RAMWR: u8 = 0x2C;

const BL_LEDC_FREQ_HZ: u32 = 5_000;
const BL_LEDC_MAX_DUTY: u32 = 255;

pub struct Spd2010Display {
    qspi: QspiBus,
    bl_ready: bool,
    backlight_pct: u8,
    pub init_time_ms: u64,
}

impl Spd2010Display {
    /// Performs safe LCD reset via TCA9554 bit 2, initializes QSPI and LEDC
    /// backlight (starting OFF), runs the exact vendor SPD2010 init sequence,
    /// and leaves backlight at `INITIAL_BACKLIGHT_PCT`.
    pub fn init(i2c: &mut I2cBus<'_>) -> Result<Self> {
        let t0 = diagnostics::uptime_ms();

        // Configure backlight PWM starting at 0% so no garbage frame flashes.
        let bl_ready = init_backlight_pwm(bsp::pins_reference::LCD_BL).is_ok();
        if !bl_ready {
            unsafe {
                let pin = bsp::pins_reference::LCD_BL as sys::gpio_num_t;
                let _ = sys::gpio_set_direction(pin, sys::gpio_mode_t_GPIO_MODE_OUTPUT);
                let _ = sys::gpio_set_level(pin, 0);
            }
        }

        // Safe single-bit LCD hardware reset (leaves all other TCA9554 bits untouched).
        tca9554::pulse_lcd_reset(i2c)?;

        // Initialize QSPI bus on verified 1.46B pins.
        let mut qspi = QspiBus::new(
            bsp::pins_reference::LCD_CS,
            bsp::pins_reference::LCD_SCK,
            bsp::pins_reference::LCD_D0,
            bsp::pins_reference::LCD_D1,
            bsp::pins_reference::LCD_D2,
            bsp::pins_reference::LCD_D3,
            QSPI_CLOCK_HZ,
        )?;

        // Execute exact vendor initialization table.
        for op in SPD2010_INIT_OPS {
            match *op {
                InitOp::Cmd(c) => qspi.write_cmd(c)?,
                InitOp::CmdU8(c, v) => qspi.write_cmd_u8(c, v)?,
                InitOp::CmdBytes(c, bytes) => qspi.write_cmd_bytes(c, bytes)?,
                InitOp::Delay(ms) => thread::sleep(Duration::from_millis(ms as u64)),
            }
        }

        // Confirmed `invertDisplay(false)` in Arduino P0.1/P0.2 examples.
        qspi.write_cmd(CMD_INVOFF)?;

        let mut disp = Self {
            qspi,
            bl_ready,
            backlight_pct: 0,
            init_time_ms: diagnostics::uptime_ms().saturating_sub(t0),
        };
        disp.set_backlight_percent(INITIAL_BACKLIGHT_PCT);
        Ok(disp)
    }

    pub fn set_backlight_percent(&mut self, pct: u8) {
        let clamped = pct.min(100);
        self.backlight_pct = clamped;
        if self.bl_ready {
            let duty = (clamped as u32 * BL_LEDC_MAX_DUTY) / 100;
            unsafe {
                let _ = sys::ledc_set_duty(
                    sys::ledc_mode_t_LEDC_LOW_SPEED_MODE,
                    sys::ledc_channel_t_LEDC_CHANNEL_0,
                    duty,
                );
                let _ = sys::ledc_update_duty(
                    sys::ledc_mode_t_LEDC_LOW_SPEED_MODE,
                    sys::ledc_channel_t_LEDC_CHANNEL_0,
                );
            }
        } else {
            unsafe {
                let _ = sys::gpio_set_level(
                    bsp::pins_reference::LCD_BL as sys::gpio_num_t,
                    if clamped > 0 { 1 } else { 0 },
                );
            }
        }
    }

    pub fn backlight_percent(&self) -> u8 {
        self.backlight_pct
    }

    /// Sets the column/row address window and enters RAM write mode.
    pub fn set_window(&mut self, x: u16, y: u16, w: u16, h: u16) -> Result<()> {
        if w == 0 || h == 0 || (x as usize) + (w as usize) > WIDTH || (y as usize) + (h as usize) > HEIGHT {
            return Err(WistError::Display {
                detail: "address window out of bounds",
            });
        }
        self.qspi.write_cmd_u16_u16(CMD_CASET, x, x + w - 1)?;
        self.qspi.write_cmd_u16_u16(CMD_PASET, y, y + h - 1)?;
        self.qspi.write_cmd(CMD_RAMWR)?;
        Ok(())
    }

    /// Flushes a full `412x412` RGB565 framebuffer and returns transfer time in ms.
    pub fn flush_framebuffer(&mut self, fb: &Framebuffer) -> Result<u64> {
        if fb.width != WIDTH || fb.height != HEIGHT {
            return Err(WistError::Display {
                detail: "framebuffer dimensions do not match 412x412",
            });
        }
        let t0 = diagnostics::uptime_ms();
        self.set_window(0, 0, WIDTH as u16, HEIGHT as u16)?;
        self.qspi.write_pixels_qio(fb.as_bytes())?;
        Ok(diagnostics::uptime_ms().saturating_sub(t0))
    }

    /// Fills a small rectangular region directly over QSPI using a partial
    /// address window (no full-screen flush). Bounded to 256 pixels per call.
    pub fn fill_rect_partial(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        color: Rgb565,
    ) -> Result<()> {
        let px_count = (w as usize) * (h as usize);
        if px_count == 0 || px_count > 256 {
            return Err(WistError::Display {
                detail: "partial rect must be 1..=256 pixels",
            });
        }
        let [hi, lo] = color.to_be_bytes();
        let mut buf = [0u8; 512];
        for pair in buf[..px_count * 2].chunks_exact_mut(2) {
            pair[0] = hi;
            pair[1] = lo;
        }
        self.set_window(x, y, w, h)?;
        self.qspi.write_pixels_qio(&buf[..px_count * 2])
    }

    /// Restores a small rectangular region directly from `fb` over QSPI using a
    /// partial address window (no full-screen flush). Bounded to 256 pixels.
    pub fn blit_rect_partial(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        fb: &Framebuffer,
    ) -> Result<()> {
        let px_count = (w as usize) * (h as usize);
        if px_count == 0
            || px_count > 256
            || (x as usize) + (w as usize) > fb.width
            || (y as usize) + (h as usize) > fb.height
        {
            return Err(WistError::Display {
                detail: "partial blit out of bounds or > 256 pixels",
            });
        }
        let mut buf = [0u8; 512];
        let src = fb.as_bytes();
        let row_bytes = (w as usize) * 2;
        for row in 0..(h as usize) {
            let src_off = ((y as usize + row) * fb.width + x as usize) * 2;
            let dst_off = row * row_bytes;
            buf[dst_off..dst_off + row_bytes].copy_from_slice(&src[src_off..src_off + row_bytes]);
        }
        self.set_window(x, y, w, h)?;
        self.qspi.write_pixels_qio(&buf[..px_count * 2])
    }

    /// Streams an arbitrary rectangular region from `fb` over QSPI using the
    /// existing 16 KB internal DMA staging buffer (zero extra stack or RAM).
    pub fn blit_region(
        &mut self,
        x: u16,
        y: u16,
        w: u16,
        h: u16,
        fb: &Framebuffer,
    ) -> Result<u64> {
        if w == 0
            || h == 0
            || (x as usize) + (w as usize) > fb.width
            || (y as usize) + (h as usize) > fb.height
        {
            return Err(WistError::Display {
                detail: "region blit out of bounds",
            });
        }
        if x == 0 && y == 0 && w as usize == fb.width && h as usize == fb.height {
            return self.flush_framebuffer(fb);
        }
        let t0 = diagnostics::uptime_ms();
        self.set_window(x, y, w, h)?;
        self.qspi.write_region_qio(
            fb.as_bytes(),
            fb.width,
            x as usize,
            y as usize,
            w as usize,
            h as usize,
        )?;
        Ok(diagnostics::uptime_ms().saturating_sub(t0))
    }
}

fn init_backlight_pwm(gpio: i32) -> Result<()> {
    unsafe {
        let mut timer: sys::ledc_timer_config_t = mem::zeroed();
        timer.speed_mode = sys::ledc_mode_t_LEDC_LOW_SPEED_MODE;
        timer.duty_resolution = sys::ledc_timer_bit_t_LEDC_TIMER_8_BIT;
        timer.timer_num = sys::ledc_timer_t_LEDC_TIMER_0;
        timer.freq_hz = BL_LEDC_FREQ_HZ;
        timer.clk_cfg = sys::soc_periph_ledc_clk_src_legacy_t_LEDC_AUTO_CLK;
        let err = sys::ledc_timer_config(&timer);
        if err != sys::ESP_OK {
            return Err(WistError::from_esp_err("ledc_timer_config", err));
        }

        let mut ch: sys::ledc_channel_config_t = mem::zeroed();
        ch.gpio_num = gpio;
        ch.speed_mode = sys::ledc_mode_t_LEDC_LOW_SPEED_MODE;
        ch.channel = sys::ledc_channel_t_LEDC_CHANNEL_0;
        ch.timer_sel = sys::ledc_timer_t_LEDC_TIMER_0;
        ch.duty = 0;
        ch.hpoint = 0;
        let err = sys::ledc_channel_config(&ch);
        if err != sys::ESP_OK {
            return Err(WistError::from_esp_err("ledc_channel_config", err));
        }
    }
    Ok(())
}
