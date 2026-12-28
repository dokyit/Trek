//! When a Trek bot runs by itself: every day at a time, on weekdays at a time, once a week, or
//! every few hours. Times are the computer's local time. A run missed while Trek was closed happens once
//! when it's next open, never once per missed slot.

use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone, Weekday};
use serde::{Deserialize, Serialize};
use trek_i18n::{Said, said};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "every")]
pub enum Schedule {
    /// Every day at `hour:minute`.
    Day { hour: u32, minute: u32 },
    /// Monday to Friday at `hour:minute`.
    Weekday { hour: u32, minute: u32 },
    /// Once a week: `day` (0 is Monday) at `hour:minute`.
    Week { day: u32, hour: u32, minute: u32 },
    /// Every `hours` hours (1–24) from the last run.
    Hours { hours: u32 },
}

/// Monday first.
const DAYS: [&str; 7] = [
    "monday",
    "tuesday",
    "wednesday",
    "thursday",
    "friday",
    "saturday",
    "sunday",
];

impl Schedule {
    /// "daily 09:00", "weekdays 8:30", "every 4h" (what the schedule field takes).
    pub fn parse(text: &str) -> Result<Schedule, Said> {
        let t = text.trim().to_lowercase();
        let time = |s: &str| -> Result<(u32, u32), Said> {
            let s = s.trim();
            let (h, m) = s.split_once(':').unwrap_or((s, "0"));
            let (h, m) = (h.trim().parse::<u32>(), m.trim().parse::<u32>());
            match (h, m) {
                (Ok(h), Ok(m)) if h < 24 && m < 60 => Ok((h, m)),
                _ => Err(said!("bot-schedule-not-a-time", text = s)),
            }
        };
        if let Some(rest) = t
            .strip_prefix("daily")
            .or(t.strip_prefix("every day at"))
            .or(t.strip_prefix("every day"))
        {
            let (hour, minute) = time(rest.trim().trim_start_matches("at").trim())?;
            return Ok(Schedule::Day { hour, minute });
        }
        if let Some(rest) = t.strip_prefix("weekdays") {
            let (hour, minute) = time(rest.trim().trim_start_matches("at").trim())?;
            return Ok(Schedule::Weekday { hour, minute });
        }
        // "mondays 09:00", "every monday at 9", "weekly on monday 09:00".
        let week = t
            .strip_prefix("every ")
            .or(t.strip_prefix("weekly"))
            .unwrap_or(&t);
        let week = week.trim().trim_start_matches("on ").trim_start();
        if let Some((day, rest)) = DAYS
            .iter()
            .enumerate()
            .find_map(|(i, d)| Some((i as u32, week.strip_prefix(d)?)))
        {
            let rest = rest.strip_prefix('s').unwrap_or(rest);
            let (hour, minute) = time(rest.trim().trim_start_matches("at").trim())?;
            return Ok(Schedule::Week { day, hour, minute });
        }
        if let Some(rest) = t.strip_prefix("every") {
            let n = rest
                .trim()
                .trim_end_matches("hours")
                .trim_end_matches("hour")
                .trim_end_matches('h')
                .trim();
            let hours = if n.is_empty() {
                Ok(1)
            } else {
                n.parse::<u32>()
            };
            return match hours {
                Ok(h) if (1..=24).contains(&h) => Ok(Schedule::Hours { hours: h }),
                _ => Err(said!("bot-schedule-hours")),
            };
        }
        Err(said!("bot-schedule-shape"))
    }

    /// In words, as `parse` takes it.
    pub fn text(self) -> String {
        match self {
            Schedule::Day { hour, minute } => format!("daily {hour:02}:{minute:02}"),
            Schedule::Weekday { hour, minute } => format!("weekdays {hour:02}:{minute:02}"),
            Schedule::Week { day, hour, minute } => {
                format!("{}s {hour:02}:{minute:02}", DAYS[day.min(6) as usize])
            }
            Schedule::Hours { hours } => format!("every {hours}h"),
        }
    }

    /// In a sentence: "every day at 09:00", "every 4 hours".
    pub fn said(self) -> Said {
        let at = |hour, minute| format!("{hour:02}:{minute:02}");
        match self {
            Schedule::Day { hour, minute } => said!("bot-when-daily", time = at(hour, minute)),
            Schedule::Weekday { hour, minute } => {
                said!("bot-when-weekdays", time = at(hour, minute))
            }
            Schedule::Week { day, hour, minute } => {
                let (weekday, time) = (day.min(6) + 1, at(hour, minute));
                said!("bot-when-weekly", weekday = weekday, time = time)
            }
            Schedule::Hours { hours } => said!("bot-when-hours", hours = hours),
        }
    }

    /// The first time it's due after `from`.
    pub fn next_after<Tz: TimeZone>(self, from: DateTime<Tz>) -> DateTime<Tz> {
        match self {
            Schedule::Hours { hours } => from + Duration::hours(hours.clamp(1, 24) as i64),
            Schedule::Day { hour, minute }
            | Schedule::Weekday { hour, minute }
            | Schedule::Week { hour, minute, .. } => {
                let on = |d: Weekday| match self {
                    Schedule::Weekday { .. } => !matches!(d, Weekday::Sat | Weekday::Sun),
                    Schedule::Week { day, .. } => d.num_days_from_monday() == day.min(6),
                    _ => true,
                };
                let at =
                    NaiveTime::from_hms_opt(hour.min(23), minute.min(59), 0).unwrap_or_default();
                let tz = from.timezone();
                let mut day = from.date_naive();
                for _ in 0..9 {
                    let ok_day = on(day.weekday());
                    // A time a clock change skips is taken an hour later.
                    let when = tz
                        .from_local_datetime(&day.and_time(at))
                        .earliest()
                        .or_else(|| {
                            tz.from_local_datetime(&(day.and_time(at) + Duration::hours(1)))
                                .earliest()
                        });
                    if ok_day
                        && let Some(when) = when
                        && when > from
                    {
                        return when;
                    }
                    day = day.succ_opt().unwrap_or(day);
                }
                from + Duration::days(1)
            }
        }
    }

    /// Whether a run is due at `now`, given the last run (or, never run, when it was set up).
    pub fn due(self, now_ms: i64, last_ms: i64) -> bool {
        let (Some(now), Some(last)) = (
            Local.timestamp_millis_opt(now_ms).single(),
            Local.timestamp_millis_opt(last_ms).single(),
        ) else {
            return false;
        };
        self.next_after(last) <= now
    }

    /// The next run after `last_ms`, in ms.
    pub fn next_ms(self, last_ms: i64) -> Option<i64> {
        Local
            .timestamp_millis_opt(last_ms)
            .single()
            .map(|l| self.next_after(l).timestamp_millis())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn schedules_parse_from_words_and_back() {
        assert_eq!(
            Schedule::parse("daily 9:05"),
            Ok(Schedule::Day { hour: 9, minute: 5 })
        );
        assert_eq!(
            Schedule::parse("Every day at 18:30"),
            Ok(Schedule::Day {
                hour: 18,
                minute: 30
            })
        );
        assert_eq!(
            Schedule::parse("weekdays at 08:00"),
            Ok(Schedule::Weekday { hour: 8, minute: 0 })
        );
        assert_eq!(
            Schedule::parse("every 4h"),
            Ok(Schedule::Hours { hours: 4 })
        );
        assert_eq!(
            Schedule::parse("every 2 hours"),
            Ok(Schedule::Hours { hours: 2 })
        );
        assert!(Schedule::parse("daily 25:00").is_err());
        assert!(Schedule::parse("every 30h").is_err());
        assert!(Schedule::parse("sometimes").is_err());
        for week in [
            "Mondays 9:00",
            "every monday at 9",
            "weekly on monday 09:00",
        ] {
            let day = Schedule::Week {
                day: 0,
                hour: 9,
                minute: 0,
            };
            assert_eq!(Schedule::parse(week), Ok(day), "{week}");
        }
        assert!(Schedule::parse("mondays").is_err());
        for s in ["daily 09:05", "weekdays 08:00", "sundays 18:30", "every 4h"] {
            assert_eq!(Schedule::parse(s).unwrap().text(), s);
        }
    }

    #[test]
    fn a_schedule_reads_well_in_a_sentence() {
        for (typed, said) in [
            ("daily 8:30", "every day at 08:30"),
            ("weekdays 9:00", "weekdays at 09:00"),
            ("mondays 7:05", "Mondays at 07:05"),
            ("every 1h", "every hour"),
            ("every 4h", "every 4 hours"),
        ] {
            assert_eq!(Schedule::parse(typed).unwrap().said(), said);
        }
    }

    #[test]
    fn a_daily_run_is_the_next_time_of_day() {
        let s = Schedule::Day { hour: 9, minute: 0 };
        assert_eq!(
            s.next_after(at("2026-11-29T08:00:00Z")),
            at("2026-11-29T09:00:00Z")
        );
        assert_eq!(
            s.next_after(at("2026-11-29T09:00:00Z")),
            at("2026-11-30T09:00:00Z")
        );
    }

    #[test]
    fn a_weekday_run_skips_the_weekend() {
        let s = Schedule::Weekday { hour: 9, minute: 0 };
        // 2026-11-27 is a Friday.
        assert_eq!(
            s.next_after(at("2026-11-27T10:00:00Z")),
            at("2026-11-30T09:00:00Z")
        );
    }

    #[test]
    fn a_weekly_run_comes_on_its_day() {
        let s = Schedule::Week {
            day: 0,
            hour: 9,
            minute: 0,
        };
        // 2026-11-30 is a Monday.
        for (from, next) in [
            ("2026-11-27T10:00:00Z", "2026-11-30T09:00:00Z"),
            ("2026-11-30T08:59:00Z", "2026-11-30T09:00:00Z"),
            ("2026-11-30T09:00:00Z", "2026-12-07T09:00:00Z"),
        ] {
            assert_eq!(s.next_after(at(from)), at(next), "{from}");
        }
        // Three weeks shut: once.
        let last = at("2026-11-30T09:00:00Z").timestamp_millis();
        let now = at("2026-12-22T12:00:00Z").timestamp_millis();
        assert!(s.due(now, last) && !s.due(now + 1000, now));
    }

    #[test]
    fn missed_runs_happen_once() {
        let s = Schedule::Hours { hours: 1 };
        let last = at("2026-11-29T00:00:00Z").timestamp_millis();
        let now = at("2026-11-29T05:00:00Z").timestamp_millis();
        assert!(s.due(now, last));
        // Run at `now`: nothing more is due until an hour after it.
        assert!(!s.due(now + 1000, now));
        assert_eq!(s.next_ms(now), Some(now + 3_600_000));
    }
}
