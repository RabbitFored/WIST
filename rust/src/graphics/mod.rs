pub mod color;
pub mod font5x7;
pub mod primitives;

use core::ffi::c_void;
use core::ptr;
use core::slice;

use esp_idf_sys as sys;

use crate::error::{Result, WistError};
use crate::graphics::color::Rgb565;

/// Lightweight PSRAM-backed RGB565 framebuffer (big-endian bytes for direct
/// DMA staging to the SPD2010 QSPI display).
pub struct Framebuffer {
    pub width: usize,
    pub height: usize,
    buf: *mut u8,
    byte_len: usize,
}

impl Framebuffer {
    pub fn new_in_psram(width: usize, height: usize) -> Result<Self> {
        let byte_len = width
            .checked_mul(height)
            .and_then(|px| px.checked_mul(2))
            .ok_or(WistError::Display {
                detail: "framebuffer size overflow",
            })?;
        let buf = unsafe { sys::heap_caps_malloc(byte_len, sys::MALLOC_CAP_SPIRAM) } as *mut u8;
        if buf.is_null() {
            return Err(WistError::PsramAllocFailed {
                requested_bytes: byte_len,
            });
        }
        unsafe {
            ptr::write_bytes(buf, 0, byte_len);
        }
        Ok(Self {
            width,
            height,
            buf,
            byte_len,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.buf, self.byte_len) }
    }

    #[inline]
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Rgb565) {
        if x < 0 || y < 0 {
            return;
        }
        let ux = x as usize;
        let uy = y as usize;
        if ux >= self.width || uy >= self.height {
            return;
        }
        let idx = (uy * self.width + ux) * 2;
        let [hi, lo] = color.to_be_bytes();
        unsafe {
            *self.buf.add(idx) = hi;
            *self.buf.add(idx + 1) = lo;
        }
    }

    pub fn clear(&mut self, color: Rgb565) {
        let [hi, lo] = color.to_be_bytes();
        let data = unsafe { slice::from_raw_parts_mut(self.buf, self.byte_len) };
        for pair in data.chunks_exact_mut(2) {
            pair[0] = hi;
            pair[1] = lo;
        }
    }
}

impl Drop for Framebuffer {
    fn drop(&mut self) {
        if !self.buf.is_null() {
            unsafe {
                sys::heap_caps_free(self.buf as *mut c_void);
            }
            self.buf = ptr::null_mut();
        }
    }
}
