//! Proleptic Gregorian calendar arithmetic on `i64`, as timelib does it.
//!
//! jiff's civil and timestamp types stop at the years -9999 and 9999, but
//! PHP formats `9999-12-31 23:59:59` in a zone east of UTC as a time in the
//! year 10000. Instants are kept as microseconds since the Unix epoch; jiff
//! is used only for time zone data (see `Zone` in the parent module).

use super::is_leap;

/// Microseconds in one second.
pub(crate) const MICROS: i64 = 1_000_000;
const DAY: i64 = 86_400;

/// Days since 1970-01-01 of a date (H. Hinnant's `days_from_civil`).
pub(crate) fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let (m, d) = (i64::from(m), i64::from(d));
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day number (H. Hinnant's `civil_from_days`).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    // d is 1..=31 and m is 1..=12: the casts cannot truncate.
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = yoe + era * 400;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// A wall time (local or UTC) with microseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Wall {
    pub(crate) year: i64,
    pub(crate) month: u32,
    pub(crate) day: u32,
    pub(crate) hour: u32,
    pub(crate) minute: u32,
    pub(crate) second: u32,
    pub(crate) micro: u32,
}

impl Wall {
    /// The wall time `t` microseconds after 1970-01-01 00:00:00.
    pub(crate) fn from_micros(t: i64) -> Wall {
        let secs = t.div_euclid(MICROS);
        let days = secs.div_euclid(DAY);
        let sod = secs.rem_euclid(DAY);
        let (year, month, day) = civil_from_days(days);
        // All values are bounded by the rem_euclid divisors.
        Wall {
            year,
            month,
            day,
            hour: (sod / 3600) as u32,
            minute: (sod % 3600 / 60) as u32,
            second: (sod % 60) as u32,
            micro: t.rem_euclid(MICROS) as u32,
        }
    }

    /// Microseconds after 1970-01-01 00:00:00 (`None` on overflow).
    pub(crate) fn to_micros(self) -> Option<i64> {
        let secs = self
            .days()
            .checked_mul(DAY)?
            .checked_add(i64::from(self.hour * 3600 + self.minute * 60 + self.second))?;
        secs.checked_mul(MICROS)?.checked_add(i64::from(self.micro))
    }

    fn days(self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    /// 0 (Sunday) to 6 (Saturday).
    pub(crate) fn weekday_from_sunday(self) -> u32 {
        // 1970-01-01 was a Thursday; the value is 0..=6.
        (self.days() + 4).rem_euclid(7) as u32
    }

    /// 1 (Monday) to 7 (Sunday).
    pub(crate) fn weekday_from_monday(self) -> u32 {
        (self.weekday_from_sunday() + 6) % 7 + 1
    }

    /// 0-based day of the year.
    pub(crate) fn ordinal0(self) -> u32 {
        // At most 365.
        (self.days() - days_from_civil(self.year, 1, 1)) as u32
    }

    /// ISO-8601 week-numbering year and week.
    pub(crate) fn iso_week(self) -> (i64, u32) {
        let week =
            (i64::from(self.ordinal0()) + 1 - i64::from(self.weekday_from_monday()) + 10) / 7;
        if week < 1 {
            (self.year - 1, iso_weeks_in_year(self.year - 1))
        } else if week > i64::from(iso_weeks_in_year(self.year)) {
            (self.year + 1, 1)
        } else {
            // 1..=53.
            (self.year, week as u32)
        }
    }
}

/// 53 when the year starts on a Thursday (or a Wednesday in a leap year).
fn iso_weeks_in_year(y: i64) -> u32 {
    let jan1 = (days_from_civil(y, 1, 1) + 4).rem_euclid(7);
    if jan1 == 4 || (jan1 == 3 && is_leap(y)) {
        53
    } else {
        52
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_known_dates() {
        for t in [
            0,
            -1,
            86_400 * MICROS - 1,
            -5_000_000_000 * MICROS,
            253_402_300_799 * MICROS,
            253_402_300_799 * MICROS + 14 * 3600 * MICROS,
            -62_135_596_800 * MICROS,
        ] {
            assert_eq!(Wall::from_micros(t).to_micros(), Some(t));
        }
        let w = Wall::from_micros(253_402_300_799 * MICROS);
        assert_eq!(
            (w.year, w.month, w.day, w.hour, w.minute, w.second),
            (9999, 12, 31, 23, 59, 59)
        );
        let w = Wall::from_micros(-1);
        assert_eq!((w.year, w.month, w.day, w.micro), (1969, 12, 31, 999_999));
        // 2021-01-03 (Sunday) is in ISO week 53 of 2020.
        let w = Wall::from_micros(days_from_civil(2021, 1, 3) * DAY * MICROS);
        assert_eq!((w.weekday_from_sunday(), w.iso_week()), (0, (2020, 53)));
        // 2024-12-30 (Monday) is in ISO week 1 of 2025.
        let w = Wall::from_micros(days_from_civil(2024, 12, 30) * DAY * MICROS);
        assert_eq!(
            (w.weekday_from_monday(), w.iso_week(), w.ordinal0()),
            (1, (2025, 1), 364)
        );
    }
}
