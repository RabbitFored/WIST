//! Fixed-slot, time-based animation scheduler for WIST OS P0.5.

pub const MAX_ANIMS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Easing {
    Linear,
    EaseOutCubic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimTarget {
    NavScroll,
    ToastAlpha,
    Custom(u8),
}

#[derive(Debug, Clone, Copy)]
struct AnimSlot {
    target: AnimTarget,
    start_val: i32,
    end_val: i32,
    start_ms: u64,
    duration_ms: u32,
    easing: Easing,
}

#[derive(Debug, Clone, Copy)]
pub struct AnimUpdate {
    pub target: AnimTarget,
    pub value: i32,
    pub finished: bool,
}

pub struct AnimationScheduler {
    slots: [Option<AnimSlot>; MAX_ANIMS],
}

impl AnimationScheduler {
    pub const fn new() -> Self {
        Self {
            slots: [None; MAX_ANIMS],
        }
    }

    pub fn is_active(&self) -> bool {
        self.slots.iter().any(|s| s.is_some())
    }

    pub fn cancel_target(&mut self, target: AnimTarget) {
        for slot in self.slots.iter_mut() {
            if let Some(s) = slot {
                if s.target == target {
                    *slot = None;
                }
            }
        }
    }

    pub fn start(
        &mut self,
        target: AnimTarget,
        start_val: i32,
        end_val: i32,
        now_ms: u64,
        duration_ms: u32,
        easing: Easing,
    ) {
        self.cancel_target(target);
        let new_slot = AnimSlot {
            target,
            start_val,
            end_val,
            start_ms: now_ms,
            duration_ms: duration_ms.max(1),
            easing,
        };
        if let Some(empty) = self.slots.iter_mut().find(|s| s.is_none()) {
            *empty = Some(new_slot);
        }
    }

    /// Evaluates active animations and invokes `on_update` for each slot.
    pub fn tick<F>(&mut self, now_ms: u64, mut on_update: F)
    where
        F: FnMut(AnimUpdate),
    {
        for slot in self.slots.iter_mut() {
            if let Some(s) = *slot {
                let elapsed = now_ms.saturating_sub(s.start_ms);
                let dur = s.duration_ms as u64;
                if elapsed >= dur {
                    *slot = None;
                    on_update(AnimUpdate {
                        target: s.target,
                        value: s.end_val,
                        finished: true,
                    });
                } else {
                    let t_q10 = ((elapsed * 1024) / dur) as i64; // 0..1024
                    let eased_q10 = match s.easing {
                        Easing::Linear => t_q10,
                        Easing::EaseOutCubic => {
                            let inv = 1024 - t_q10;
                            1024 - (inv * inv * inv) / (1024 * 1024)
                        }
                    };
                    let delta = (s.end_val - s.start_val) as i64;
                    let value = s.start_val + ((delta * eased_q10) / 1024) as i32;
                    on_update(AnimUpdate {
                        target: s.target,
                        value,
                        finished: false,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eases_to_exact_end_value() {
        let mut sched = AnimationScheduler::new();
        sched.start(AnimTarget::NavScroll, 100, 0, 10, 200, Easing::EaseOutCubic);
        let mut mid = 999;
        sched.tick(110, |u| mid = u.value);
        assert!(mid > 0 && mid < 100);
        let mut done = false;
        let mut end = 999;
        sched.tick(250, |u| {
            end = u.value;
            done = u.finished;
        });
        assert!(done);
        assert_eq!(end, 0);
        assert!(!sched.is_active());
    }
}
