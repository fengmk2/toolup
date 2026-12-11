//! The version of a catalog: the minute it was published, in UTC.
//!
//! On npm it is `year.monthday.hourminute`, each part without a leading zero as semver wants
//! its numbers: `2026.1211.930` is 2026-12-11 09:30. The app compares catalogs by one number,
//! year×10^8 + monthday×10^4 + hourminute: `202612110930`. Read as a decimal it shows the minute.
//!
//! The build script includes this file to give the built-in catalog its number, so the file
//! uses nothing of the crate.

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// The number of the minute that `seconds` (since 1970) is in.
pub fn number(seconds: u64) -> u64 {
    let (year, month, day) = date(seconds / DAY);
    let (hour, minute) = (seconds % DAY / HOUR, seconds % HOUR / MINUTE);
    let time = (month * 100 + day) * 10_000 + hour * 100 + minute;
    year.saturating_mul(100_000_000).saturating_add(time)
}

/// The start of the minute a number names, in seconds since 1970. `None`: no such minute.
pub fn seconds(number: u64) -> Option<u64> {
    let (year, monthday, time) = parts(number);
    let (month, day, hour, minute) = (monthday / 100, monthday % 100, time / 100, time % 100);
    let in_range = (1970..=9999).contains(&year) && (1..=12).contains(&month) && day >= 1;
    if !in_range || hour >= 24 || minute >= 60 {
        return None;
    }
    let seconds = days(year, month, day) * DAY + hour * HOUR + minute * MINUTE;
    // A day its month does not have counts on into the next month, and gives another number.
    (self::number(seconds) == number).then_some(seconds)
}

/// The number as npm has it: `2026.1211.930`.
pub fn version(number: u64) -> String {
    let (year, monthday, time) = parts(number);
    format!("{year}.{monthday}.{time}")
}

/// The number of an npm version. `None` for a version that names no minute, and for one written
/// another way: with a leading zero, with a fourth part, as a pre-release or with build data.
pub fn parse(version: &str) -> Option<u64> {
    let mut numbers = version.split('.').map(|part| {
        let digits =
            !part.is_empty() && part.len() <= 4 && part.bytes().all(|b| b.is_ascii_digit());
        let plain = digits && (part == "0" || !part.starts_with('0'));
        plain.then(|| part.parse::<u64>().ok()).flatten()
    });
    let (year, monthday, time) = (numbers.next()??, numbers.next()??, numbers.next()??);
    if numbers.next().is_some() {
        return None;
    }
    let number = year * 100_000_000 + monthday * 10_000 + time;
    seconds(number).map(|_| number)
}

/// Year, month and day as one number, hour and minute as one number.
fn parts(number: u64) -> (u64, u64, u64) {
    (
        number / 100_000_000,
        number / 10_000 % 10_000,
        number % 10_000,
    )
}

// The two functions below count in the Gregorian calendar with years that start in March, so
// that the leap day is the last day of a year. 719 468 days lie between 0000-03-01 and 1970-01-01.

/// The days from 1970-01-01 to a date of 1970 or later.
fn days(year: u64, month: u64, day: u64) -> u64 {
    let year = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (year / 400, year % 400);
    let months = if month > 2 { month - 3 } else { month + 9 };
    let of_year = (153 * months + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The date that many days after 1970-01-01: year, month, day.
fn date(days: u64) -> (u64, u64, u64) {
    let days = days + 719_468;
    let (era, of_era) = (days / 146_097, days % 146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let months = (5 * of_year + 2) / 153;
    let day = of_year - (153 * months + 2) / 5 + 1;
    let month = if months < 10 { months + 3 } else { months - 9 };
    (year + era * 400 + u64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_minute_has_one_number_and_one_version() {
        // 2026-12-09 17:05:56 UTC, as `date -u -r 1796835956` shows it.
        assert_eq!(number(1_796_835_956), 202_612_091_705);
        assert_eq!(version(202_612_091_705), "2026.1209.1705");
        assert_eq!(seconds(202_612_091_705), Some(1_796_835_900));
        assert_eq!(number(0), 197_001_010_000);
        assert_eq!(seconds(197_001_010_000), Some(0));
    }

    #[test]
    fn a_version_has_no_leading_zeros() {
        // 09:30, the 5th of January at 00:05, and the first minute of a year.
        assert_eq!(version(202_612_110_930), "2026.1211.930");
        assert_eq!(version(202_701_050_005), "2027.105.5");
        assert_eq!(version(202_701_010_000), "2027.101.0");
        for number in [202_612_110_930, 202_701_050_005, 202_701_010_000] {
            assert_eq!(parse(&version(number)), Some(number));
        }
    }

    #[test]
    fn a_version_written_another_way_is_none() {
        let refused = [
            "",
            "2026",
            "2026.1211",
            "2026.1211.930.1",
            "2026.1211.0930",
            "2026.0105.5",
            "02026.105.5",
            "2026.1211.930-beta",
            "2026.1211.930+build",
            "v2026.1211.930",
            " 2026.1211.930",
            "2026.1211.930 ",
            "2026.1211.-5",
            "2026.1211.9e2",
            "1.0.0",
            "0.0.0",
            // No such month, day, hour or minute.
            "2026.1311.930",
            "2026.1200.930",
            "2026.1232.930",
            "2026.230.0",
            "2027.229.0",
            "2026.1211.2400",
            "2026.1211.960",
            // Before the count of seconds starts.
            "1969.1231.2359",
        ];
        for version in refused {
            assert_eq!(parse(version), None, "{version}");
        }
        // 2028 has a 29th of February.
        assert_eq!(parse("2028.229.0"), Some(202_802_290_000));
    }

    #[test]
    fn a_later_minute_has_a_higher_number() {
        // Ten days around the end of 2027, and ten around the leap day of 2028.
        for start in [
            seconds(202_712_270_000).unwrap(),
            seconds(202_802_240_000).unwrap(),
        ] {
            let mut before = number(start - MINUTE);
            for minute in 0..10 * 24 * 60 {
                let now = start + minute * MINUTE;
                let this = number(now);
                assert!(this > before, "{this} after {before}");
                assert_eq!(seconds(this), Some(now));
                assert_eq!(number(now + 59), this);
                before = this;
            }
        }
    }
}
