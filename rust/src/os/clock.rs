#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockDateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl ClockDateTime {
    pub const INITIAL: Self = Self {
        year: 2026,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
    };

    pub fn days_in_month(self) -> u8 {
        match self.month {
            4 | 6 | 9 | 11 => 30,
            2 if self.year % 4 == 0 => 29,
            2 => 28,
            _ => 31,
        }
    }

    pub fn is_valid(self) -> bool {
        (2000..=2099).contains(&self.year)
            && (1..=12).contains(&self.month)
            && (1..=self.days_in_month()).contains(&self.day)
            && self.hour < 24
            && self.minute < 60
            && self.second < 60
    }

    // PCF85063 weekday numbering starts on Sunday. 2000-01-01 was Saturday.
    pub fn weekday(self) -> u8 {
        let years = self.year - 2000;
        let prior_months: u16 = (1..self.month)
            .map(|month| u16::from(Self { month, ..self }.days_in_month()))
            .sum();
        ((6 + years * 365 + (years + 3) / 4 + prior_months + u16::from(self.day) - 1) % 7) as u8
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockState {
    Unset,
    Unavailable,
    Valid(ClockDateTime),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_calendar_and_computes_weekday() {
        let leap_day = ClockDateTime {
            year: 2028,
            month: 2,
            day: 29,
            ..ClockDateTime::INITIAL
        };
        assert!(leap_day.is_valid());
        assert_eq!(leap_day.weekday(), 2);
        assert!(!ClockDateTime {
            year: 2027,
            ..leap_day
        }
        .is_valid());
        assert!(!ClockDateTime {
            year: 2100,
            ..leap_day
        }
        .is_valid());
        assert!(!ClockDateTime { day: 0, ..leap_day }.is_valid());
        assert!(!ClockDateTime {
            hour: 24,
            ..leap_day
        }
        .is_valid());
        assert_eq!(ClockDateTime::INITIAL.weekday(), 4);
    }
}
