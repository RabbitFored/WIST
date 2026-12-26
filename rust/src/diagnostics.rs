//! Minimal hardware diagnostics for W.I.S.T. OS P0.1-Rust.
//!
//! Deliberately does NOT initialize display, touch, IMU, RTC, audio,
//! networking, or power latch.

use core::ffi::CStr;
use core::ptr;

use esp_idf_sys as sys;

use crate::build_info;
use crate::error::{Result, WistError};
use crate::hal::usb_serial::write_line;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
struct EspChipInfo {
    model: u32,
    features: u32,
    revision: u16,
    cores: u8,
}

extern "C" {
    fn esp_chip_info(out_info: *mut EspChipInfo);
}

#[derive(Debug, Clone, Copy)]
pub struct MemorySnapshot {
    pub heap_free: u32,
    pub heap_min_free: u32,
    pub internal_free: usize,
    pub psram_total: usize,
    pub psram_free: usize,
}

#[derive(Debug, Clone, Copy)]
pub struct SystemDiagnostics {
    pub chip_model: &'static str,
    pub chip_revision: u16,
    pub chip_cores: u8,
    pub cpu_freq_mhz: u32,
    pub idf_version: &'static str,
    pub reset_reason: &'static str,
    pub mac: [u8; 6],
    pub flash_size_bytes: u32,
    pub memory: MemorySnapshot,
    pub uptime_ms: u64,
}

pub fn reset_reason_str(reason: sys::esp_reset_reason_t) -> &'static str {
    match reason {
        sys::esp_reset_reason_t_ESP_RST_POWERON => "POWERON",
        sys::esp_reset_reason_t_ESP_RST_EXT => "EXT",
        sys::esp_reset_reason_t_ESP_RST_SW => "SW",
        sys::esp_reset_reason_t_ESP_RST_PANIC => "PANIC",
        sys::esp_reset_reason_t_ESP_RST_INT_WDT => "INT_WDT",
        sys::esp_reset_reason_t_ESP_RST_TASK_WDT => "TASK_WDT",
        sys::esp_reset_reason_t_ESP_RST_WDT => "WDT",
        sys::esp_reset_reason_t_ESP_RST_DEEPSLEEP => "DEEPSLEEP",
        sys::esp_reset_reason_t_ESP_RST_BROWNOUT => "BROWNOUT",
        sys::esp_reset_reason_t_ESP_RST_SDIO => "SDIO",
        sys::esp_reset_reason_t_ESP_RST_USB => "USB",
        _ => "UNKNOWN",
    }
}

fn chip_model_str(model: u32) -> &'static str {
    match model {
        1 => "ESP32",
        2 => "ESP32-S2",
        5 => "ESP32-C3",
        9 => "ESP32-S3",
        12 => "ESP32-C2",
        13 => "ESP32-C6",
        16 => "ESP32-H2",
        18 => "ESP32-P4",
        _ => "ESP32-UNKNOWN",
    }
}

pub fn uptime_ms() -> u64 {
    // esp_timer_get_time returns microseconds since boot.
    unsafe { (sys::esp_timer_get_time() / 1000) as u64 }
}

/// Returns the minimum free stack space in bytes for the calling (main) task.
pub fn main_stack_high_water_mark_bytes() -> u32 {
    unsafe { sys::uxTaskGetStackHighWaterMark(ptr::null_mut()) }
}

pub fn read_memory_snapshot() -> MemorySnapshot {
    unsafe {
        MemorySnapshot {
            heap_free: sys::esp_get_free_heap_size(),
            heap_min_free: sys::esp_get_minimum_free_heap_size(),
            internal_free: sys::heap_caps_get_free_size(sys::MALLOC_CAP_INTERNAL),
            psram_total: sys::heap_caps_get_total_size(sys::MALLOC_CAP_SPIRAM),
            psram_free: sys::heap_caps_get_free_size(sys::MALLOC_CAP_SPIRAM),
        }
    }
}

pub fn collect_system_diagnostics() -> Result<SystemDiagnostics> {
    let mut chip_info = EspChipInfo::default();
    unsafe {
        esp_chip_info(&mut chip_info);
    }

    let mut mac = [0u8; 6];
    let mac_err = unsafe { sys::esp_read_mac(mac.as_mut_ptr(), sys::esp_mac_type_t_ESP_MAC_EFUSE_FACTORY) };
    if mac_err != sys::ESP_OK {
        return Err(WistError::from_esp_err("esp_read_mac", mac_err));
    }

    let mut flash_size_bytes: u32 = 0;
    let flash_err = unsafe { sys::esp_flash_get_size(ptr::null_mut(), &mut flash_size_bytes) };
    if flash_err != sys::ESP_OK {
        return Err(WistError::from_esp_err("esp_flash_get_size", flash_err));
    }

    let idf_version = unsafe {
        CStr::from_ptr(sys::esp_get_idf_version())
            .to_str()
            .unwrap_or("unknown")
    };

    let cpu_freq_mhz = sys::CONFIG_ESP_DEFAULT_CPU_FREQ_MHZ;

    let reset_reason = unsafe { reset_reason_str(sys::esp_reset_reason()) };

    Ok(SystemDiagnostics {
        chip_model: chip_model_str(chip_info.model),
        chip_revision: chip_info.revision,
        chip_cores: chip_info.cores,
        cpu_freq_mhz,
        idf_version,
        reset_reason,
        mac,
        flash_size_bytes,
        memory: read_memory_snapshot(),
        uptime_ms: uptime_ms(),
    })
}

/// Allocates a small test buffer in external OPI PSRAM, writes a deterministic
/// byte pattern, reads it back, and frees it immediately.
pub fn verify_psram_roundtrip(test_bytes: usize) -> Result<usize> {
    let total = unsafe { sys::heap_caps_get_total_size(sys::MALLOC_CAP_SPIRAM) };
    if total == 0 {
        return Err(WistError::PsramUnavailable);
    }

    let ptr = unsafe { sys::heap_caps_malloc(test_bytes, sys::MALLOC_CAP_SPIRAM) } as *mut u8;
    if ptr.is_null() {
        return Err(WistError::PsramAllocFailed {
            requested_bytes: test_bytes,
        });
    }

    let result = (|| {
        for i in 0..test_bytes {
            let pattern = ((i * 37) ^ 0xA5) as u8;
            unsafe {
                ptr.add(i).write_volatile(pattern);
            }
        }
        for i in 0..test_bytes {
            let expected = ((i * 37) ^ 0xA5) as u8;
            let actual = unsafe { ptr.add(i).read_volatile() };
            if actual != expected {
                return Err(WistError::PsramVerifyFailed {
                    offset: i,
                    expected,
                    actual,
                });
            }
        }
        Ok(test_bytes)
    })();

    unsafe {
        sys::heap_caps_free(ptr as *mut core::ffi::c_void);
    }

    result
}

pub fn print_boot_banner(diag: &SystemDiagnostics, psram_verify: &Result<usize>) {
    write_line("");
    write_line("========================================");
    write_line(&format!(
        "  {} (v{})",
        build_info::FIRMWARE_NAME,
        build_info::PKG_VERSION
    ));
    write_line("========================================");
    write_line(&format!(
        "Build          : {} ({}, {})",
        build_info::PKG_NAME,
        build_info::BUILD_PROFILE,
        build_info::TARGET_ARCH
    ));
    write_line(&format!(
        "Boot status    : OK (reset_reason={}, uptime={}ms)",
        diag.reset_reason, diag.uptime_ms
    ));
    write_line(&format!(
        "Chip           : {} rev {} ({} cores @ {} MHz)",
        diag.chip_model, diag.chip_revision, diag.chip_cores, diag.cpu_freq_mhz
    ));
    write_line(&format!(
        "Chip ID (MAC)  : {:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        diag.mac[0], diag.mac[1], diag.mac[2], diag.mac[3], diag.mac[4], diag.mac[5]
    ));
    write_line(&format!("ESP-IDF        : {}", diag.idf_version));
    write_line(&format!(
        "Flash          : {} bytes ({:.2} MB)",
        diag.flash_size_bytes,
        diag.flash_size_bytes as f32 / (1024.0 * 1024.0)
    ));
    match psram_verify {
        Ok(bytes) => write_line(&format!(
            "PSRAM          : OK ({} bytes total, {} bytes free, verified {}B R/W)",
            diag.memory.psram_total, diag.memory.psram_free, bytes
        )),
        Err(err) => write_line(&format!("PSRAM          : ERROR ({err})")),
    }
    write_line(&format!(
        "Heap           : {} bytes free, {} bytes min free ({} bytes internal free)",
        diag.memory.heap_free, diag.memory.heap_min_free, diag.memory.internal_free
    ));
    write_line(&format!(
        "Stack HWM      : {} bytes free (main task)",
        main_stack_high_water_mark_bytes()
    ));
    write_line("Peripherals    : Read-only I2C + SPD2010 display + SPD2010 touch");
    write_line("========================================");
}

pub fn print_heartbeat(count: u64) {
    let mem = read_memory_snapshot();
    let up_s = uptime_ms() / 1000;
    write_line(&format!(
        "[HEARTBEAT #{}] uptime={}s heap_free={} internal_free={} psram_free={}",
        count, up_s, mem.heap_free, mem.internal_free, mem.psram_free
    ));
}
