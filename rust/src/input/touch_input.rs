//! Touch input abstraction normalizing raw SPD2010 points into explicit
//! `Down`, `Move`, `Up`, and `Cancel` edges with 1:1 down/up symmetry.

use crate::drivers::touch::TouchPoint;

/// Deadband in pixels to suppress micro-jitter during stationary holds.
pub const JITTER_DEADBAND_PX: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawTouchEvent {
    Down { id: u8, x: u16, y: u16, t_ms: u64 },
    Move { id: u8, x: u16, y: u16, t_ms: u64 },
    Up { id: u8, x: u16, y: u16, t_ms: u64 },
    Cancel { id: u8, t_ms: u64 },
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TouchInput {
    active: Option<(u8, u16, u16)>,
    max_w: u16,
    max_h: u16,
}

impl TouchInput {
    pub const fn new(max_w: u16, max_h: u16) -> Self {
        Self {
            active: None,
            max_w,
            max_h,
        }
    }

    #[inline]
    pub fn is_down(&self) -> bool {
        self.active.is_some()
    }

    fn clamp_point(&self, pt: TouchPoint) -> (u8, u16, u16) {
        let x = pt.x.min(self.max_w.saturating_sub(1));
        let y = pt.y.min(self.max_h.saturating_sub(1));
        (pt.id, x, y)
    }

    /// Processes a valid touch poll sample (`Some(pt)` when finger present, `None` when lifted).
    pub fn update(&mut self, sample: Option<TouchPoint>, t_ms: u64) -> Option<RawTouchEvent> {
        match (self.active, sample) {
            (None, Some(pt)) => {
                let (id, x, y) = self.clamp_point(pt);
                self.active = Some((id, x, y));
                Some(RawTouchEvent::Down { id, x, y, t_ms })
            }
            (Some((aid, ax, ay)), Some(pt)) => {
                let (id, x, y) = self.clamp_point(pt);
                let dx = (x as i32 - ax as i32).abs();
                let dy = (y as i32 - ay as i32).abs();
                if dx < JITTER_DEADBAND_PX && dy < JITTER_DEADBAND_PX {
                    return None;
                }
                self.active = Some((id, x, y));
                Some(RawTouchEvent::Move {
                    id: if id == aid { aid } else { id },
                    x,
                    y,
                    t_ms,
                })
            }
            (Some((aid, ax, ay)), None) => {
                self.active = None;
                Some(RawTouchEvent::Up {
                    id: aid,
                    x: ax,
                    y: ay,
                    t_ms,
                })
            }
            (None, None) => None,
        }
    }

    /// Emits `Cancel` if a finger was currently tracked (e.g., on I2C error).
    pub fn cancel(&mut self, t_ms: u64) -> Option<RawTouchEvent> {
        self.active
            .take()
            .map(|(id, _, _)| RawTouchEvent::Cancel { id, t_ms })
    }
}
