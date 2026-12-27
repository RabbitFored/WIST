//! Pure, host-testable LiPo battery curve + rolling-average filter
//! matching Waveshare ESP32-S3-Touch-LCD-1.46B `batteryStatus.cpp`.

/// Converts battery millivolts (`3300..=4150 mV`) to percentage (`0..=100`).
pub fn mv_to_percent(mv: u16) -> u8 {
    if mv <= 3_300 {
        return 0;
    }
    if mv >= 4_150 {
        return 100;
    }
    let pct = ((mv - 3_300) as u32 * 100) / (4_150 - 3_300);
    pct.min(100) as u8
}

/// Fixed-size exponential smoother for ADC millivolt readings.
#[derive(Debug, Clone, Copy)]
pub struct BatteryFilter {
    smoothed_mv: Option<u32>,
}

impl BatteryFilter {
    pub const fn new() -> Self {
        Self { smoothed_mv: None }
    }

    pub fn push(&mut self, sample_mv: u16) -> (u16, u8) {
        let s = match self.smoothed_mv {
            None => sample_mv as u32,
            Some(prev) => (prev * 7 + sample_mv as u32) / 8,
        };
        self.smoothed_mv = Some(s);
        let mv = s as u16;
        (mv, mv_to_percent(mv))
    }

    pub fn current(&self) -> (u16, u8) {
        match self.smoothed_mv {
            Some(mv) => (mv as u16, mv_to_percent(mv as u16)),
            None => (0, 0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lipo_curve_matches_verified_driver() {
        assert_eq!(mv_to_percent(3_200), 0);
        assert_eq!(mv_to_percent(3_300), 0);
        assert_eq!(mv_to_percent(3_725), 50);
        assert_eq!(mv_to_percent(4_150), 100);
        assert_eq!(mv_to_percent(4_250), 100);
    }

    #[test]
    fn smoother_converges_cleanly() {
        let mut f = BatteryFilter::new();
        assert_eq!(f.push(3_900).0, 3_900);
        let mv1 = f.push(4_100).0;
        assert!(mv1 > 3_900 && mv1 < 4_100);
    }
}
