use std::time::{SystemTime, UNIX_EPOCH};

const SECONDS_PER_DAY: f64 = 86_400.0;
const UNIX_EPOCH_JULIAN: f64 = 2_440_587.5;
const J2000_JULIAN: f64 = 2_451_545.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Instant {
    pub unix_seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CivilTime {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl Instant {
    pub fn now() -> Self {
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        Self {
            unix_seconds: elapsed.as_secs_f64(),
        }
    }

    pub fn from_civil(civil: CivilTime) -> Self {
        let year = civil.year - i64::from(civil.month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let shifted_month = (i64::from(civil.month) + 9) % 12;
        let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(civil.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        let days = era * 146_097 + day_of_era - 719_468;
        let minutes = i64::from(civil.hour) * 60 + i64::from(civil.minute);
        Self {
            unix_seconds: (days * 86_400 + minutes * 60) as f64,
        }
    }

    pub fn plus_seconds(self, seconds: f64) -> Self {
        Self {
            unix_seconds: self.unix_seconds + seconds,
        }
    }

    pub fn civil(self) -> CivilTime {
        let total_minutes = (self.unix_seconds / 60.0).floor() as i64;
        let minutes = total_minutes.rem_euclid(1440);
        let shifted = total_minutes.div_euclid(1440) + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted_month = (5 * day_of_year + 2) / 153;
        let month = (shifted_month + 2) % 12 + 1;
        CivilTime {
            year: year_of_era + era * 400 + i64::from(month <= 2),
            month: month as u32,
            day: (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32,
            hour: (minutes / 60) as u32,
            minute: (minutes % 60) as u32,
        }
    }

    pub fn julian_date(self) -> f64 {
        UNIX_EPOCH_JULIAN + self.unix_seconds / SECONDS_PER_DAY
    }

    pub fn days_since_j2000(self) -> f64 {
        self.julian_date() - J2000_JULIAN
    }

    pub fn centuries_since_j2000(self) -> f64 {
        self.days_since_j2000() / 36_525.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn civil(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> CivilTime {
        CivilTime {
            year,
            month,
            day,
            hour,
            minute,
        }
    }

    #[test]
    fn matches_known_julian_dates() {
        let j2000 = Instant::from_civil(civil(2000, 1, 1, 12, 0));
        assert_eq!(j2000.julian_date(), 2_451_545.0);
        assert_eq!(
            Instant::from_civil(civil(1970, 1, 1, 0, 0)).unix_seconds,
            0.0
        );
    }

    #[test]
    fn round_trips_civil_time() {
        for value in [
            civil(2026, 12, 24, 18, 30),
            civil(2024, 2, 29, 23, 59),
            civil(1900, 3, 1, 0, 0),
            civil(2049, 12, 31, 12, 0),
        ] {
            assert_eq!(Instant::from_civil(value).civil(), value);
        }
    }
}
