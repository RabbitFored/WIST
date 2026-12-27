//! Cooperative PowerManager state machine for WIST OS P0.6.
//!
//! States: `Awake` (user brightness) -> `Dimmed` (10%) -> `ScreenOff` (0%).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Awake,
    Dimmed,
    ScreenOff,
}

pub const DIM_BACKLIGHT_PCT: u8 = 10;
pub const OFF_GRACE_MS: u64 = 15_000;

pub struct PowerManager {
    pub state: PowerState,
    pub last_activity_ms: u64,
    pub auto_dim_s: u16, // 0 = never
}

impl PowerManager {
    pub const fn new(now_ms: u64) -> Self {
        Self {
            state: PowerState::Awake,
            last_activity_ms: now_ms,
            auto_dim_s: 30,
        }
    }

    /// Records user interaction (touch, button, raise-to-wake).
    /// Returns `Some(target_backlight_pct)` if the backlight needs to change.
    pub fn notify_activity(&mut self, now_ms: u64, awake_bl_pct: u8) -> Option<u8> {
        self.last_activity_ms = now_ms;
        if self.state != PowerState::Awake {
            self.state = PowerState::Awake;
            return Some(awake_bl_pct);
        }
        None
    }

    pub fn force_sleep(&mut self) -> u8 {
        self.state = PowerState::ScreenOff;
        0
    }

    /// Advances the auto-dim / screen-off timer.
    /// Returns `Some(target_backlight_pct)` on state transition.
    pub fn tick(&mut self, now_ms: u64) -> Option<u8> {
        if self.auto_dim_s == 0 {
            return None;
        }
        let idle_ms = now_ms.saturating_sub(self.last_activity_ms);
        let dim_ms = (self.auto_dim_s as u64) * 1_000;
        let off_ms = dim_ms + OFF_GRACE_MS;

        match self.state {
            PowerState::Awake if idle_ms >= off_ms => {
                self.state = PowerState::ScreenOff;
                Some(0)
            }
            PowerState::Awake if idle_ms >= dim_ms => {
                self.state = PowerState::Dimmed;
                Some(DIM_BACKLIGHT_PCT)
            }
            PowerState::Dimmed if idle_ms >= off_ms => {
                self.state = PowerState::ScreenOff;
                Some(0)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transitions_awake_dim_off_and_wakes() {
        let mut pm = PowerManager::new(0);
        pm.auto_dim_s = 15;
        assert_eq!(pm.tick(10_000), None);
        assert_eq!(pm.tick(15_000), Some(DIM_BACKLIGHT_PCT));
        assert_eq!(pm.state, PowerState::Dimmed);
        assert_eq!(pm.tick(30_000), Some(0));
        assert_eq!(pm.state, PowerState::ScreenOff);
        assert_eq!(pm.notify_activity(31_000, 45), Some(45));
        assert_eq!(pm.state, PowerState::Awake);
    }
}
