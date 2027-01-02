//! The time as this computer's clock shows it, in words. Rust's own library only knows UTC, so SQLite works out the
//! rest. All times here are in seconds since 1970, UTC.

use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub struct Clock {
    /// It has no file.
    db: Connection,
    /// When it stopped, for a test
    stopped: Option<i64>,
}

impl Default for Clock {
    fn default() -> Self {
        let db = Connection::open_in_memory().expect("SQLite only needs a little memory");
        Self { db, stopped: None }
    }
}

impl Clock {
    /// One that always shows the same time
    pub fn stopped(time: i64) -> Self {
        Self {
            stopped: Some(time),
            ..Self::default()
        }
    }

    pub fn now(&self) -> i64 {
        self.stopped.unwrap_or_else(|| {
            let now = SystemTime::now().duration_since(UNIX_EPOCH);
            now.unwrap_or_default().as_secs() as i64
        })
    }

    /// Such as "13:56"
    pub fn time(&self, time: i64) -> String {
        let [.., hour, minute] = self.local(time);
        format!("{hour:02}:{minute:02}")
    }

    /// Such as "27 December". It has the year if that's long ago.
    pub fn date(&self, time: i64) -> String {
        self.date_with(time, name)
    }

    /// The same, such as "27 Dec"
    pub fn short_date(&self, time: i64) -> String {
        self.date_with(time, |month| &name(month)[..3])
    }

    /// Today's date for the name of a file, such as "2026-12-27"
    pub fn file_date(&self) -> String {
        let [year, month, day, ..] = self.local(self.now());
        format!("{year}-{month:02}-{day:02}")
    }

    fn date_with(&self, time: i64, name: impl Fn(i64) -> &'static str) -> String {
        let [year, month, day, ..] = self.local(time);
        let date = format!("{day} {}", name(month));
        if self.now().saturating_sub(time) > 300 * DAY {
            format!("{date} {year}")
        } else {
            date
        }
    }

    /// The date it was here, counted from 1970
    pub fn day(&self, time: i64) -> i64 {
        let text = "SELECT unixepoch(?1, 'unixepoch', 'localtime')";
        let local: rusqlite::Result<Option<i64>> =
            self.db.query_row(text, [time], |row| row.get(0));
        local.ok().flatten().unwrap_or(time).div_euclid(DAY)
    }

    /// If it was today, or will be
    pub fn is_today(&self, time: i64) -> bool {
        self.day(time) == self.day(self.now())
    }

    /// Such as "at 13:56", or "on 27 December at 13:56" if that wasn't today
    pub fn when(&self, time: i64) -> String {
        let at = format!("at {}", self.time(time));
        if self.is_today(time) {
            at
        } else {
            format!("on {} {at}", self.date(time))
        }
    }

    /// Such as "12 minutes ago"
    pub fn ago(&self, time: i64) -> String {
        let (n, unit) = match self.now() - time {
            ..MINUTE => return "under a minute ago".into(),
            age @ ..HOUR => (age / MINUTE, "minute"),
            age @ ..DAY => (age / HOUR, "hour"),
            age => (age / DAY, "day"),
        };
        let s = if n == 1 { "" } else { "s" };
        format!("{n} {unit}{s} ago")
    }

    /// The year, month, day, hour and minute
    fn local(&self, time: i64) -> [i64; 5] {
        let text = "SELECT strftime('%Y %m %d %H %M', ?1, 'unixepoch', 'localtime')";
        let text: String = self
            .db
            .query_row(text, [time], |row| row.get(0))
            .unwrap_or_default();
        let mut numbers = text.split(' ').map(|number| number.parse().unwrap_or(1));
        [(); 5].map(|()| numbers.next().unwrap_or(1))
    }
}

fn name(month: i64) -> &'static str {
    MONTHS[(month - 1) as usize % 12]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_zone;

    /// 29 December 2026, 14:08 UTC
    const NOW: i64 = 1_798_553_280;

    #[test]
    fn it_shows_local_dates_and_times() {
        let summer = 1_784_678_400; // 22 July 2026, 00:00 UTC
        let evening = NOW - 14 * HOUR; // 00:08 UTC
        let night = NOW - 15 * HOUR; // 23:08 UTC, the day before
        let test = "clock::tests::it_shows_local_dates_and_times";
        let zones = ["EST5EDT", "UTC0", "CET-1CEST"];
        let Some(zone) = test_zone::each(test, &zones) else {
            return;
        };
        let (words, times, days_ago) = match zone {
            "EST5EDT" => (
                [
                    "21 July",
                    "on 28 December at 19:08",
                    "on 28 December at 18:08",
                ],
                ["20:00", "09:08"],
                [1, 1],
            ),
            "UTC0" => (
                ["22 July", "at 00:08", "on 28 December at 23:08"],
                ["00:00", "14:08"],
                [0, 1],
            ),
            _ => (
                ["22 July", "at 01:08", "at 00:08"],
                ["02:00", "15:08"],
                [0, 0],
            ),
        };
        let clock = Clock::stopped(NOW);
        assert_eq!(
            [clock.date(summer), clock.when(evening), clock.when(night)],
            words
        );
        assert_eq!([clock.time(summer), clock.time(NOW)], times);
        assert_eq!(clock.short_date(summer), words[0][..6]);
        let ago = [evening, night].map(|time| clock.day(NOW) - clock.day(time));
        assert_eq!(ago, days_ago);
        let file_dates = [summer, evening].map(|time| Clock::stopped(time).file_date());
        let expected = match zone {
            "EST5EDT" => ["2026-07-21", "2026-12-28"],
            _ => ["2026-07-22", "2026-12-29"],
        };
        assert_eq!(file_dates, expected);
    }

    #[test]
    fn it_says_how_long_ago_something_was() {
        let clock = Clock::stopped(NOW);
        for (age, words) in [
            (-HOUR, "under a minute ago"),
            (59, "under a minute ago"),
            (MINUTE, "1 minute ago"),
            (12 * MINUTE + 59, "12 minutes ago"),
            (HOUR, "1 hour ago"),
            (DAY - 1, "23 hours ago"),
            (DAY, "1 day ago"),
            (400 * DAY, "400 days ago"),
        ] {
            assert_eq!(clock.ago(NOW - age), words);
        }
        // It's another day in some time zones
        let (spring, last_year) = (NOW - 299 * DAY, NOW - 400 * DAY);
        assert!(clock.date(spring).ends_with(" March"));
        assert!(clock.short_date(spring).ends_with(" Mar"));
        assert!(clock.date(last_year).ends_with(" November 2025"));
        assert!(clock.short_date(last_year).ends_with(" Nov 2025"));
        // The same date a year ago
        assert!(!clock.is_today(NOW - 365 * DAY));
    }

    #[test]
    fn it_never_stops_by_itself() {
        let clock = Clock::default();
        assert!(clock.is_today(clock.now()));
        assert!(!clock.is_today(clock.now() - 2 * DAY));
        // A time that can't be right doesn't stop the app
        for time in [i64::MIN, -1, 253_402_300_800, i64::MAX] {
            clock.time(time);
            clock.short_date(time);
        }
    }
}
