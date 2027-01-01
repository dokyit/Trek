//! Compact relative times for the sidebar ("now", "4m", "3h", "2d", "Sep 12"), and when snoozes end.

use chrono::{DateTime, Datelike as _, Duration, TimeZone, Timelike as _};
use trek_i18n::{Said, said, t};

/// How long ago something was, for a sentence that reads differently in each case ("Just now",
/// "4m ago", "on Sep 12").
#[derive(Debug, Clone, PartialEq)]
pub enum Since {
    Now,
    /// "4m", "3h", "2d".
    Ago(Said),
    /// "Sep 12".
    On(Said),
}

impl Since {
    /// It alone: "now", "4m", "Sep 12".
    pub fn said(self) -> Said {
        match self {
            Since::Now => said!("time-now"),
            Since::Ago(said) | Since::On(said) => said,
        }
    }
}

pub fn since(ms: i64) -> Since {
    let now = trek_core::store::now_ms();
    let s = ((now - ms) / 1000).max(0);
    match s {
        0..=44 => Since::Now,
        45..=3_599 => Since::Ago(said!("time-minutes", count = (s + 30) / 60)),
        3_600..=86_399 => Since::Ago(said!("time-hours", count = s / 3_600)),
        86_400..=604_799 => Since::Ago(said!("time-days", count = s / 86_400)),
        _ => Since::On(short_date(ms, &chrono::Local)),
    }
}

/// How long ago `ms` was, as a row shows it: "now", "4m", "Sep 12".
pub fn relative(ms: i64) -> String {
    since(ms).said().shown().into_owned()
}

/// When `ms` was, in the middle of a sentence: "just now", "4m ago", "on Sep 12".
pub fn in_a_sentence(ms: i64) -> String {
    match since(ms) {
        Since::Now => t!("time-when-now"),
        Since::Ago(time) => t!("time-ago", time = time.shown()),
        Since::On(date) => t!("time-when-on", date = date.shown()),
    }
}

/// "Sep 12" in the given zone (the user's own, not UTC).
pub fn short_date<Tz: TimeZone>(ms: i64, tz: &Tz) -> Said {
    DateTime::from_timestamp_millis(ms)
        .map(|d| {
            let d = d.with_timezone(tz);
            said!("time-short-date", month = month(d.month()), day = d.day())
        })
        .unwrap_or_default()
}

/// Elapsed run time: "12s", "4m 03s", "1h 3m".
pub fn elapsed(d: std::time::Duration) -> String {
    let s = d.as_secs();
    match s {
        0..=59 => format!("{s}s"),
        60..=3_599 => format!("{}m {:02}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3_600, (s % 3_600) / 60),
    }
}

/// How long something has run, for a list: "13s", then "12m", then "1h 4m". No seconds past the
/// first minute, so a row's words keep their width and its title its room.
pub fn running(d: std::time::Duration) -> String {
    let (s, m) = (d.as_secs(), d.as_secs() / 60);
    match m {
        0 => format!("{s}s"),
        1..60 => format!("{m}m"),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{}h {}m", m / 60, m % 60),
    }
}

/// "in 14m", "in 2h 14m", "Fri 3:00 PM (in 3d)": how long until a unix-ms instant.
pub fn until(ms: i64) -> Said {
    let now = trek_core::store::now_ms();
    let s = ((ms - now) / 1000).max(0);
    match s {
        0..=59 => said!("time-under-a-minute"),
        60..=3_599 => said!("time-in-minutes", minutes = s / 60),
        3_600..=86_399 => said!(
            "time-in-hours",
            hours = s / 3_600,
            minutes = (s % 3_600) / 60
        ),
        _ => DateTime::from_timestamp_millis(ms)
            .map(|d| d.with_timezone(&chrono::Local))
            .map(|at| {
                said!(
                    "time-in-days",
                    weekday = said!("time-weekday", weekday = at.weekday().number_from_monday()),
                    time = clock_time(&at),
                    days = s / 86_400
                )
            })
            .unwrap_or_default(),
    }
}

/// "Oct", of 10.
pub fn month(month: u32) -> Said {
    said!("time-month", month = month)
}

/// "2:10 AM".
fn clock_time(at: &DateTime<chrono::Local>) -> Said {
    said!(
        "time-clock",
        hour = at.hour(),
        minute = format!("{:02}", at.minute())
    )
}

/// "3:42 PM" today, "Oct 1, 3:42 PM" otherwise.
pub fn clock(ms: i64) -> String {
    let Some(t) =
        chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local))
    else {
        return String::new();
    };
    let time = clock_time(&t);
    if t.date_naive() == chrono::Local::now().date_naive() {
        time.shown().into_owned()
    } else {
        on_date(&t, time).shown().into_owned()
    }
}

/// "Oct 9, 2:10 AM", of `time` on `at`'s day.
fn on_date(at: &DateTime<chrono::Local>, time: Said) -> Said {
    said!(
        "time-date",
        month = month(at.month()),
        day = at.day(),
        time = time
    )
}

/// When a usage limit resets, as of `now` (both unix ms): "2:10 AM" today, "tomorrow 2:10 AM",
/// "Oct 9, 2:10 AM" further out.
pub fn reset_clock(ms: i64, now: i64) -> Said {
    let local = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local))
    };
    let (Some(at), Some(now)) = (local(ms), local(now)) else {
        return Said::default();
    };
    let time = clock_time(&at);
    match (at.date_naive() - now.date_naive()).num_days() {
        0 => time,
        1 => said!("time-tomorrow", time = time),
        _ => on_date(&at, time),
    }
}

/// How long until `ms`, as of `now` (both unix ms): "3h 41m", "41m", "2d 4h", "under a minute".
pub fn countdown(ms: i64, now: i64) -> String {
    let s = ((ms - now) / 1000).max(0);
    match s {
        0..=59 => t!("time-left-under-a-minute"),
        60..=3_599 => t!("time-minutes", count = (s + 30) / 60),
        3_600..=86_399 => t!(
            "time-left-hours",
            hours = s / 3_600,
            minutes = (s % 3_600) / 60
        ),
        _ => t!(
            "time-left-days",
            days = s / 86_400,
            hours = (s % 86_400) / 3_600
        ),
    }
}

/// "42s", "4m 02s", "1h 05m".
pub fn took(secs: u32) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3_599 => format!("{}m {:02}s", secs / 60, secs % 60),
        _ => format!("{}h {:02}m", secs / 3_600, (secs % 3_600) / 60),
    }
}

/// Snoozes "until the morning" end at this hour.
const MORNING: u32 = 9;
/// Before this hour the user's day hasn't ended yet: "tomorrow morning" at 1 AM is the morning
/// about to come, not the one after.
const DAY_ENDS: u32 = 5;

/// When a snooze until the morning `days` from now ends: 9:00 local time on that day, counted
/// from the day the user is still in. A clock change can skip 9:00 (a DST gap, in the few zones
/// that change then) or repeat it: the first 9:00 is used, or the hour after a skipped one.
pub fn morning<Tz: TimeZone>(now: &DateTime<Tz>, days: i64) -> Option<DateTime<Tz>> {
    let today = if now.hour() < DAY_ENDS {
        now.date_naive().pred_opt()?
    } else {
        now.date_naive()
    };
    let at = (today + Duration::days(days)).and_hms_opt(MORNING, 0, 0)?;
    let tz = now.timezone();
    tz.from_local_datetime(&at).earliest().or_else(|| {
        tz.from_local_datetime(&(at + Duration::hours(1)))
            .earliest()
    })
}

#[cfg(test)]
mod tests {
    use super::{countdown, in_a_sentence, morning, reset_clock, running, short_date};
    use chrono::{
        DateTime, FixedOffset, MappedLocalTime, NaiveDate, NaiveDateTime, Offset, TimeZone,
    };

    fn at(tz: &impl TimeZone<Offset = FixedOffset>, s: &str) -> DateTime<FixedOffset> {
        let naive = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").expect("time");
        tz.from_local_datetime(&naive)
            .earliest()
            .expect("exists")
            .fixed_offset()
    }

    fn fmt(t: Option<DateTime<FixedOffset>>) -> String {
        t.map(|t| t.format("%Y-%m-%d %H:%M %:z").to_string())
            .unwrap_or_default()
    }

    #[test]
    fn a_running_clock_drops_its_seconds_after_the_first_minute() {
        let said = |s| running(std::time::Duration::from_secs(s));
        assert_eq!(said(0), "0s");
        assert_eq!(said(13), "13s");
        assert_eq!(said(60), "1m");
        assert_eq!(said(12 * 60 + 59), "12m");
        assert_eq!(said(3600), "1h");
        assert_eq!(said(3600 + 4 * 60 + 9), "1h 4m");
    }

    #[test]
    fn a_time_in_a_sentence_says_how_long_ago_or_the_day() {
        let ago = |s: i64| in_a_sentence(trek_core::store::now_ms() - s * 1000);
        assert_eq!(ago(5), "just now");
        assert_eq!(ago(4 * 60), "4m ago");
        assert_eq!(ago(3 * 3_600), "3h ago");
        assert!(ago(30 * 86_400).starts_with("on "));
    }

    #[test]
    fn old_dates_are_the_users_own_day() {
        // 01:00 UTC on Sep 12 is still the evening of Sep 11 at UTC-8, and already Sep 12 at UTC+9.
        let ms = NaiveDate::from_ymd_opt(2026, 9, 12)
            .unwrap()
            .and_hms_opt(1, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp_millis();
        assert_eq!(
            short_date(ms, &FixedOffset::west_opt(8 * 3600).unwrap()),
            "Sep 11"
        );
        assert_eq!(
            short_date(ms, &FixedOffset::east_opt(9 * 3600).unwrap()),
            "Sep 12"
        );
    }

    #[test]
    fn mornings_count_from_the_day_the_user_is_in() {
        let cet = FixedOffset::east_opt(3600).unwrap();
        // Evening, and just before midnight: the next calendar day.
        assert_eq!(
            fmt(morning(&at(&cet, "2026-03-10 18:30"), 1)),
            "2026-03-11 09:00 +01:00"
        );
        assert_eq!(
            fmt(morning(&at(&cet, "2026-03-10 23:59"), 1)),
            "2026-03-11 09:00 +01:00"
        );
        // Just after midnight it's still last night: the morning about to come.
        assert_eq!(
            fmt(morning(&at(&cet, "2026-03-11 00:01"), 1)),
            "2026-03-11 09:00 +01:00"
        );
        assert_eq!(
            fmt(morning(&at(&cet, "2026-03-11 04:59"), 1)),
            "2026-03-11 09:00 +01:00"
        );
        // From 5 AM on, tomorrow is the next calendar day, even before 9.
        assert_eq!(
            fmt(morning(&at(&cet, "2026-03-11 05:00"), 1)),
            "2026-03-12 09:00 +01:00"
        );
        assert_eq!(
            fmt(morning(&at(&cet, "2026-03-11 08:00"), 1)),
            "2026-03-12 09:00 +01:00"
        );
        // Next week: the same weekday a week on, across a month and a year end.
        assert_eq!(
            fmt(morning(&at(&cet, "2026-03-27 16:00"), 7)),
            "2026-04-03 09:00 +01:00"
        );
        assert_eq!(
            fmt(morning(&at(&cet, "2026-12-29 10:00"), 7)),
            "2027-01-05 09:00 +01:00"
        );
        assert_eq!(
            fmt(morning(&at(&cet, "2027-01-01 02:00"), 7)),
            "2027-01-07 09:00 +01:00"
        );
        // Every wake time is ahead.
        for h in 0..24 {
            let now = at(&cet, &format!("2026-03-11 {h:02}:30"));
            assert!(morning(&now, 1).expect("wake") > now, "{h}:30");
        }
    }

    /// A zone that switches clocks at 9:00 local time: forward an hour on 2026-03-29 (9:00–9:59
    /// never happens) and back an hour on 2026-10-25 (9:00–9:59 happens twice).
    #[derive(Clone, Copy, Debug)]
    struct ShiftsAtNine;

    impl ShiftsAtNine {
        fn summer(d: NaiveDate) -> bool {
            d > NaiveDate::from_ymd_opt(2026, 3, 29).unwrap()
                && d < NaiveDate::from_ymd_opt(2026, 10, 25).unwrap()
        }
    }

    impl TimeZone for ShiftsAtNine {
        type Offset = FixedOffset;
        fn from_offset(_: &FixedOffset) -> Self {
            ShiftsAtNine
        }
        fn offset_from_local_date(&self, local: &NaiveDate) -> MappedLocalTime<FixedOffset> {
            self.offset_from_local_datetime(&local.and_hms_opt(12, 0, 0).unwrap())
        }
        fn offset_from_local_datetime(
            &self,
            local: &NaiveDateTime,
        ) -> MappedLocalTime<FixedOffset> {
            let (winter, summer) = (
                FixedOffset::east_opt(3600).unwrap(),
                FixedOffset::east_opt(7200).unwrap(),
            );
            let (d, h) = (
                local.date(),
                local
                    .time()
                    .format("%H")
                    .to_string()
                    .parse::<u32>()
                    .unwrap(),
            );
            if d == NaiveDate::from_ymd_opt(2026, 3, 29).unwrap() {
                return match h {
                    0..9 => MappedLocalTime::Single(winter),
                    9 => MappedLocalTime::None,
                    _ => MappedLocalTime::Single(summer),
                };
            }
            if d == NaiveDate::from_ymd_opt(2026, 10, 25).unwrap() {
                return match h {
                    0..9 => MappedLocalTime::Single(summer),
                    9 => MappedLocalTime::Ambiguous(summer, winter),
                    _ => MappedLocalTime::Single(winter),
                };
            }
            MappedLocalTime::Single(if Self::summer(d) { summer } else { winter })
        }
        fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
            self.offset_from_utc_datetime(&utc.and_hms_opt(12, 0, 0).unwrap())
        }
        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
            let local = *utc + chrono::Duration::hours(1);
            self.offset_from_local_datetime(&local)
                .earliest()
                .unwrap_or(FixedOffset::east_opt(3600).unwrap())
                .fix()
        }
    }

    #[test]
    fn clock_changes_neither_lose_nor_double_a_wake_time() {
        let tz = ShiftsAtNine;
        let wake = |s: &str, days| {
            morning(
                &tz.from_local_datetime(
                    &NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap(),
                )
                .unwrap(),
                days,
            )
            .map(|t| t.fixed_offset())
        };
        // 9:00 is skipped: the hour after it.
        assert_eq!(fmt(wake("2026-03-28 20:00", 1)), "2026-03-29 10:00 +02:00");
        assert_eq!(fmt(wake("2026-03-22 20:00", 7)), "2026-03-29 10:00 +02:00");
        // 9:00 happens twice: the first one.
        assert_eq!(fmt(wake("2026-10-24 20:00", 1)), "2026-10-25 09:00 +02:00");
        // An ordinary summer day.
        assert_eq!(fmt(wake("2026-07-01 20:00", 1)), "2026-07-02 09:00 +02:00");
    }

    #[test]
    fn limit_resets_read_as_a_clock_and_a_countdown() {
        use chrono::Local;
        let local = |s: &str| {
            Local
                .from_local_datetime(&NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap())
                .earliest()
                .unwrap()
                .timestamp_millis()
        };
        let now = local("2026-10-02 22:29");
        assert_eq!(reset_clock(local("2026-10-02 23:40"), now), "11:40 PM");
        assert_eq!(
            reset_clock(local("2026-10-03 02:10"), now),
            "tomorrow 2:10 AM"
        );
        assert_eq!(
            reset_clock(local("2026-10-09 15:00"), now),
            "Oct 9, 3:00 PM"
        );
        assert_eq!(countdown(now + (3 * 60 + 41) * 60_000, now), "3h 41m");
        assert_eq!(countdown(now + 41 * 60_000, now), "41m");
        assert_eq!(countdown(now + 30_000, now), "under a minute");
        assert_eq!(countdown(now - 5_000, now), "under a minute");
        assert_eq!(countdown(now + 52 * 3_600_000, now), "2d 4h");
    }
}
