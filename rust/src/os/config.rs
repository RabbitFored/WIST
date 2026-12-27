//! Lightweight NVS persistence for WIST OS user settings (`nvs @ 0x9000`).
//! Only writes to flash when the user explicitly modifies a setting.

use core::ffi::CStr;
use esp_idf_sys as sys;

use crate::os::app::FaceStyle;

const NVS_NAMESPACE: &str = "wist_cfg\0";
const KEY_BL: &str = "bl_pct\0";
const KEY_DIM: &str = "dim_s\0";
const KEY_FLAGS: &str = "flags\0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchConfig {
    pub backlight_pct: u8,
    pub auto_dim_s: u16,
    pub face_style: FaceStyle,
    pub raise_to_wake: bool,
    pub ui_telemetry_on: bool,
    pub sound_on: bool,
}

impl Default for WatchConfig {
    fn default() -> Self {
        Self {
            backlight_pct: 40,
            auto_dim_s: 30,
            face_style: FaceStyle::Digital,
            raise_to_wake: true,
            ui_telemetry_on: true,
            sound_on: true,
        }
    }
}

impl WatchConfig {
    fn pack_flags(&self) -> u8 {
        let mut f = 0u8;
        if self.face_style == FaceStyle::Analog {
            f |= 0x01;
        }
        if self.raise_to_wake {
            f |= 0x02;
        }
        if self.ui_telemetry_on {
            f |= 0x04;
        }
        if self.sound_on {
            f |= 0x08;
        }
        f
    }

    fn apply_flags(&mut self, f: u8) {
        self.face_style = if (f & 0x01) != 0 {
            FaceStyle::Analog
        } else {
            FaceStyle::Digital
        };
        self.raise_to_wake = (f & 0x02) != 0;
        self.ui_telemetry_on = (f & 0x04) != 0;
        self.sound_on = (f & 0x08) != 0;
    }
}

pub fn load_config() -> (WatchConfig, bool) {
    let mut cfg = WatchConfig::default();
    let mut ok = false;
    unsafe {
        let mut handle: sys::nvs_handle_t = 0;
        let ns = CStr::from_bytes_with_nul_unchecked(NVS_NAMESPACE.as_bytes());
        if sys::nvs_open(ns.as_ptr(), sys::nvs_open_mode_t_NVS_READONLY, &mut handle) == sys::ESP_OK
        {
            let mut bl: u8 = cfg.backlight_pct;
            if sys::nvs_get_u8(
                handle,
                CStr::from_bytes_with_nul_unchecked(KEY_BL.as_bytes()).as_ptr(),
                &mut bl,
            ) == sys::ESP_OK
            {
                cfg.backlight_pct = bl.clamp(10, 100);
            }
            let mut dim: u16 = cfg.auto_dim_s;
            if sys::nvs_get_u16(
                handle,
                CStr::from_bytes_with_nul_unchecked(KEY_DIM.as_bytes()).as_ptr(),
                &mut dim,
            ) == sys::ESP_OK
            {
                cfg.auto_dim_s = dim;
            }
            let mut flags: u8 = cfg.pack_flags();
            if sys::nvs_get_u8(
                handle,
                CStr::from_bytes_with_nul_unchecked(KEY_FLAGS.as_bytes()).as_ptr(),
                &mut flags,
            ) == sys::ESP_OK
            {
                cfg.apply_flags(flags);
            }
            sys::nvs_close(handle);
            ok = true;
        }
    }
    (cfg, ok)
}

pub fn save_config(cfg: &WatchConfig) -> bool {
    let mut ok = false;
    unsafe {
        let mut handle: sys::nvs_handle_t = 0;
        let ns = CStr::from_bytes_with_nul_unchecked(NVS_NAMESPACE.as_bytes());
        if sys::nvs_open(ns.as_ptr(), sys::nvs_open_mode_t_NVS_READWRITE, &mut handle) == sys::ESP_OK
        {
            let e1 = sys::nvs_set_u8(
                handle,
                CStr::from_bytes_with_nul_unchecked(KEY_BL.as_bytes()).as_ptr(),
                cfg.backlight_pct.clamp(10, 100),
            );
            let e2 = sys::nvs_set_u16(
                handle,
                CStr::from_bytes_with_nul_unchecked(KEY_DIM.as_bytes()).as_ptr(),
                cfg.auto_dim_s,
            );
            let e3 = sys::nvs_set_u8(
                handle,
                CStr::from_bytes_with_nul_unchecked(KEY_FLAGS.as_bytes()).as_ptr(),
                cfg.pack_flags(),
            );
            if e1 == sys::ESP_OK && e2 == sys::ESP_OK && e3 == sys::ESP_OK {
                ok = sys::nvs_commit(handle) == sys::ESP_OK;
            }
            sys::nvs_close(handle);
        }
    }
    ok
}
