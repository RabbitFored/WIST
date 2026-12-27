//! Pure, host-testable IMU motion algorithms for WIST OS P0.6:
//! - Raise-to-Wake transition detector (with cooldown)
//! - Pedometer / step counter (accel magnitude peak detector)
//! - Smoothed tilt/bubble coordinates for the spirit-level screen

pub const STEP_THRESHOLD_HIGH_G: f32 = 1.22;
pub const STEP_THRESHOLD_LOW_G: f32 = 1.05;
pub const STEP_MIN_INTERVAL_MS: u64 = 280;
pub const WAKE_COOLDOWN_MS: u64 = 2_000;

#[derive(Debug, Clone, Copy)]
pub struct MotionEngine {
    pub steps: u32,
    pub step_goal: u32,
    pub tilt_x: f32, // -1.0 .. +1.0 (left/right)
    pub tilt_y: f32, // -1.0 .. +1.0 (up/down)
    above_step_thresh: bool,
    last_step_ms: u64,
    was_lowered: bool,
    last_wake_ms: u64,
}

impl MotionEngine {
    pub const fn new() -> Self {
        Self {
            steps: 0,
            step_goal: 6_000,
            tilt_x: 0.0,
            tilt_y: 0.0,
            above_step_thresh: false,
            last_step_ms: 0,
            was_lowered: true,
            last_wake_ms: 0,
        }
    }

    pub fn reset_steps(&mut self) {
        self.steps = 0;
    }

    /// Processes an accelerometer sample in units of `g` (`[ax, ay, az]`).
    /// Returns `true` if a Raise-to-Wake gesture fired on this sample.
    pub fn update(&mut self, accel_g: [f32; 3], now_ms: u64) -> bool {
        let [ax, ay, az] = accel_g;

        // Low-pass filter for smooth spirit-level bubble movement.
        let alpha = 0.25f32;
        self.tilt_x += alpha * (ax.clamp(-1.0, 1.0) - self.tilt_x);
        self.tilt_y += alpha * (ay.clamp(-1.0, 1.0) - self.tilt_y);

        // Step counter (hysteresis magnitude peak detector).
        let mag_sq = ax * ax + ay * ay + az * az;
        let mag = mag_sq.sqrt();
        if !self.above_step_thresh && mag >= STEP_THRESHOLD_HIGH_G {
            if now_ms.saturating_sub(self.last_step_ms) >= STEP_MIN_INTERVAL_MS {
                self.steps = self.steps.saturating_add(1);
                self.last_step_ms = now_ms;
            }
            self.above_step_thresh = true;
        } else if self.above_step_thresh && mag <= STEP_THRESHOLD_LOW_G {
            self.above_step_thresh = false;
        }

        // Raise-to-wake heuristic:
        // Wrist lowered: |ay| > 0.55 or az > -0.35 (face tilted away / down).
        // Wrist raised toward face: az < -0.55 and |ax| < 0.65 and ay in [-0.65, 0.35].
        let is_lowered = ay.abs() > 0.55 || az > -0.30;
        let is_raised = az < -0.55 && ax.abs() < 0.65 && ay > -0.65 && ay < 0.45;
        let mut wake = false;
        if is_lowered {
            self.was_lowered = true;
        } else if self.was_lowered
            && is_raised
            && now_ms.saturating_sub(self.last_wake_ms) >= WAKE_COOLDOWN_MS
        {
            self.was_lowered = false;
            self.last_wake_ms = now_ms;
            wake = true;
        }
        wake
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_steps_with_hysteresis() {
        let mut m = MotionEngine::new();
        assert!(!m.update([0.0, 0.0, 1.0], 1000));
        m.update([0.0, 0.0, 1.4], 1100);
        assert_eq!(m.steps, 1);
        // Too soon & still high => no double count
        m.update([0.0, 0.0, 1.5], 1200);
        assert_eq!(m.steps, 1);
        // Drop below low threshold, then spike again after cooldown
        m.update([0.0, 0.0, 0.95], 1300);
        m.update([0.0, 0.0, 1.4], 1500);
        assert_eq!(m.steps, 2);
    }

    #[test]
    fn detects_raise_to_wake_transition() {
        let mut m = MotionEngine::new();
        assert!(!m.update([0.0, 0.85, 0.1], 0)); // lowered
        assert!(m.update([0.0, 0.1, -0.95], 2500)); // raised
        // Repeated raised sample must not re-fire
        assert!(!m.update([0.0, 0.1, -0.95], 3000));
    }
}
