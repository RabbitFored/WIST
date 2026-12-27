//! Opt-in ESP-IDF I2S audio chime driver for Waveshare 1.46B speaker
//! (`LRCK=38`, `BCK=48`, `DIN=47`, `44.1 kHz`, 16-bit stereo).
//!
//! NEVER overwrites TCA9554 configuration (`0xFB` preserved).

use core::ffi::c_void;
use core::mem;
use core::ptr;

use esp_idf_sys as sys;

use crate::bsp::pins_reference;

const SAMPLE_RATE: u32 = 44_100;
const CHUNK_FRAMES: usize = 256;

pub struct AudioBeeper {
    tx_handle: sys::i2s_chan_handle_t,
}

impl AudioBeeper {
    pub fn init() -> Option<Self> {
        unsafe {
            let mut chan_cfg: sys::i2s_chan_config_t = mem::zeroed();
            chan_cfg.id = sys::i2s_port_t_I2S_NUM_0;
            chan_cfg.role = sys::i2s_role_t_I2S_ROLE_MASTER;
            chan_cfg.dma_desc_num = 4;
            chan_cfg.dma_frame_num = CHUNK_FRAMES as u32;
            chan_cfg.__bindgen_anon_1.auto_clear = true;

            let mut tx_handle: sys::i2s_chan_handle_t = ptr::null_mut();
            if sys::i2s_new_channel(&chan_cfg, &mut tx_handle, ptr::null_mut()) != sys::ESP_OK
                || tx_handle.is_null()
            {
                return None;
            }

            let mut std_cfg: sys::i2s_std_config_t = mem::zeroed();
            std_cfg.clk_cfg.sample_rate_hz = SAMPLE_RATE;
            std_cfg.clk_cfg.clk_src = sys::soc_periph_i2s_clk_src_t_I2S_CLK_SRC_DEFAULT;
            std_cfg.clk_cfg.mclk_multiple = sys::i2s_mclk_multiple_t_I2S_MCLK_MULTIPLE_256;

            std_cfg.slot_cfg.data_bit_width = sys::i2s_data_bit_width_t_I2S_DATA_BIT_WIDTH_16BIT;
            std_cfg.slot_cfg.slot_bit_width = sys::i2s_slot_bit_width_t_I2S_SLOT_BIT_WIDTH_AUTO;
            std_cfg.slot_cfg.slot_mode = sys::i2s_slot_mode_t_I2S_SLOT_MODE_STEREO;
            std_cfg.slot_cfg.slot_mask = sys::i2s_std_slot_mask_t_I2S_STD_SLOT_BOTH;
            std_cfg.slot_cfg.ws_width = 16;
            std_cfg.slot_cfg.bit_shift = true;

            std_cfg.gpio_cfg.mclk = -1;
            std_cfg.gpio_cfg.bclk = pins_reference::I2S_SPK_BCK;
            std_cfg.gpio_cfg.ws = pins_reference::I2S_SPK_LRCK;
            std_cfg.gpio_cfg.dout = pins_reference::I2S_SPK_DIN;
            std_cfg.gpio_cfg.din = -1;

            if sys::i2s_channel_init_std_mode(tx_handle, &std_cfg) != sys::ESP_OK {
                let _ = sys::i2s_del_channel(tx_handle);
                return None;
            }
            if sys::i2s_channel_enable(tx_handle) != sys::ESP_OK {
                let _ = sys::i2s_del_channel(tx_handle);
                return None;
            }

            Some(Self { tx_handle })
        }
    }

    /// Plays a short, bounded sine-wave chime (non-blocking budget ~30-150 ms).
    pub fn play_tone(&mut self, freq_hz: f32, duration_ms: u32, volume: f32) {
        let total_frames = ((SAMPLE_RATE as u64) * (duration_ms.min(250) as u64)) / 1_000;
        let gain = volume.clamp(0.05, 0.5) * 32_767.0;
        let phase_step = (2.0 * core::f32::consts::PI * freq_hz) / (SAMPLE_RATE as f32);
        let mut phase = 0.0f32;
        let mut buf = [0i16; CHUNK_FRAMES * 2];
        let mut sent = 0u64;

        while sent < total_frames {
            let frames = ((total_frames - sent) as usize).min(CHUNK_FRAMES);
            for i in 0..frames {
                let s = (phase.sin() * gain) as i16;
                buf[i * 2] = s;
                buf[i * 2 + 1] = s;
                phase += phase_step;
                if phase >= 2.0 * core::f32::consts::PI {
                    phase -= 2.0 * core::f32::consts::PI;
                }
            }
            let mut written: usize = 0;
            let byte_len = frames * 4;
            let _ = unsafe {
                sys::i2s_channel_write(
                    self.tx_handle,
                    buf.as_ptr() as *const c_void,
                    byte_len,
                    &mut written,
                    80,
                )
            };
            sent += frames as u64;
        }
    }

    pub fn play_chime_ok(&mut self) {
        self.play_tone(880.0, 55, 0.25);
        self.play_tone(1_320.0, 75, 0.25);
    }

    pub fn play_tick(&mut self) {
        self.play_tone(1_046.0, 18, 0.14);
    }
}

impl Drop for AudioBeeper {
    fn drop(&mut self) {
        if !self.tx_handle.is_null() {
            unsafe {
                let _ = sys::i2s_channel_disable(self.tx_handle);
                let _ = sys::i2s_del_channel(self.tx_handle);
            }
            self.tx_handle = ptr::null_mut();
        }
    }
}
