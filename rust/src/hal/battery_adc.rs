//! Native ESP-IDF oneshot ADC driver for Battery Voltage (`GPIO 8` = `ADC1_CH7`).
//!
//! Uses the exact divider calibration verified in `examples/commons/battery/batteryStatus.cpp`:
//!   `Vbat_mv = (raw_adc_mv * 3.0) / 0.990476`
//!   with 12-bit attenuation (`DB_12`) and `BatteryFilter` smoothing.

use core::ptr;

use esp_idf_sys as sys;

use crate::os::battery::BatteryFilter;

pub struct BatteryAdc {
    handle: sys::adc_oneshot_unit_handle_t,
    filter: BatteryFilter,
}

impl BatteryAdc {
    /// Initializes `ADC_UNIT_1`, `ADC_CHANNEL_7` (`GPIO 8`).
    /// Returns `None` gracefully if ADC init fails (never panics).
    pub fn init() -> Option<Self> {
        unsafe {
            let init_cfg = sys::adc_oneshot_unit_init_cfg_t {
                unit_id: sys::adc_unit_t_ADC_UNIT_1,
                clk_src: 0, // ADC_RTC_CLK_SRC_DEFAULT
                ulp_mode: sys::adc_ulp_mode_t_ADC_ULP_MODE_DISABLE,
            };
            let mut handle: sys::adc_oneshot_unit_handle_t = ptr::null_mut();
            if sys::adc_oneshot_new_unit(&init_cfg, &mut handle) != sys::ESP_OK || handle.is_null()
            {
                return None;
            }
            let chan_cfg = sys::adc_oneshot_chan_cfg_t {
                atten: sys::adc_atten_t_ADC_ATTEN_DB_12,
                bitwidth: sys::adc_bitwidth_t_ADC_BITWIDTH_12,
            };
            if sys::adc_oneshot_config_channel(handle, sys::adc_channel_t_ADC_CHANNEL_7, &chan_cfg)
                != sys::ESP_OK
            {
                let _ = sys::adc_oneshot_del_unit(handle);
                return None;
            }
            Some(Self {
                handle,
                filter: BatteryFilter::new(),
            })
        }
    }

    /// Reads 4 samples, converts raw 12-bit reading to battery mV using the
    /// verified divider ratio, smooths, and returns `(battery_mv, battery_pct)`.
    pub fn sample(&mut self) -> (u16, u8) {
        let mut sum = 0i32;
        let mut ok_count = 0i32;
        for _ in 0..4 {
            let mut raw: i32 = 0;
            let err = unsafe {
                sys::adc_oneshot_read(self.handle, sys::adc_channel_t_ADC_CHANNEL_7, &mut raw)
            };
            if err == sys::ESP_OK && raw >= 0 {
                sum += raw;
                ok_count += 1;
            }
        }
        if ok_count == 0 {
            return self.filter.current();
        }
        let avg_raw = (sum as f32) / (ok_count as f32);
        // Approximate calibrated mV at DB_12 on ESP32-S3 (~3100 mV full scale / 4095)
        let pin_mv = (avg_raw * 3_100.0) / 4_095.0;
        let bat_mv = (pin_mv * 3.0) / 0.990_476;
        let clamped_mv = bat_mv.clamp(0.0, 5_000.0) as u16;
        self.filter.push(clamped_mv)
    }
}

impl Drop for BatteryAdc {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                let _ = sys::adc_oneshot_del_unit(self.handle);
            }
            self.handle = ptr::null_mut();
        }
    }
}
