/// Monotonic stopwatch with an optional countdown limit.
#[derive(Default)]
pub struct Timer {
    elapsed_ms: u64,
    started_ms: Option<u64>,
}

impl Timer {
    pub const fn new() -> Self {
        Self {
            elapsed_ms: 0,
            started_ms: None,
        }
    }

    pub fn is_running(&self) -> bool {
        self.started_ms.is_some()
    }

    pub fn elapsed(&self, now_ms: u64) -> u64 {
        self.elapsed_ms.saturating_add(
            self.started_ms
                .map_or(0, |start| now_ms.saturating_sub(start)),
        )
    }

    pub fn toggle(&mut self, now_ms: u64, limit_ms: Option<u64>) {
        if self.is_running() {
            self.elapsed_ms = self.elapsed(now_ms);
            self.started_ms = None;
        } else {
            if limit_ms.is_some_and(|limit| self.elapsed_ms >= limit) {
                self.elapsed_ms = 0;
            }
            self.started_ms = Some(now_ms);
        }
    }

    /// Returns true exactly once when a running countdown reaches its limit.
    pub fn take_expiration(&mut self, now_ms: u64, limit_ms: u64) -> bool {
        if self.is_running() && self.elapsed(now_ms) >= limit_ms {
            self.elapsed_ms = limit_ms;
            self.started_ms = None;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_expires_once_without_intermediate_ticks() {
        let mut timer = Timer::new();
        timer.toggle(100, Some(60_000));
        assert!(!timer.take_expiration(60_099, 60_000));
        assert!(timer.take_expiration(62_000, 60_000));
        assert_eq!(timer.elapsed(80_000), 60_000);
        assert!(!timer.take_expiration(80_000, 60_000));
        timer.toggle(80_000, Some(60_000));
        assert_eq!(timer.elapsed(80_001), 1);
    }

    #[test]
    fn pause_and_resume_preserve_elapsed_time() {
        let mut timer = Timer::new();
        timer.toggle(100, Some(5_000));
        timer.toggle(1_100, Some(5_000));
        assert_eq!(timer.elapsed(5_000), 1_000);
        assert!(!timer.take_expiration(5_000, 5_000));
        timer.toggle(5_000, Some(5_000));
        assert!(!timer.take_expiration(8_999, 5_000));
        assert!(timer.take_expiration(9_000, 5_000));
    }
}
