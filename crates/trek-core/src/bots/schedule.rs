//! When a Trek bot runs by itself: every day at a time, on weekdays at a time, or every few
//! hours. Times are the computer's local time. A run missed while Trek was closed happens once
//! when it's next open, never once per missed slot.

use chrono::{DateTime, Datelike, Duration, Local, NaiveTime, TimeZone, Weekday};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "every")]
pub enum Schedule {
    /// Every day at `hour:minute`.
    Day { hour: u32, minute: u32 },
    /// Monday to Friday at `hour:minute`.
    Weekday { hour: u32, minute: u32 },
    /// Every `hours` hours (1–24) from the last run.
    Hours { hours: u32 },
}

impl Schedule {
    /// "daily 09:00", "weekdays 8:30", "every 4h" (what the schedule field takes).
    pub fn parse(text: &str) -> Result<Schedule, String> {
        let t = text.trim().to_lowercase();
        let time = |s: &str| -> Result<(u32, u32), String> {
            let s = s.trim();
            let (h, m) = s.split_once(':').unwrap_or((s, "0"));
            let (h, m) = (h.trim().parse::<u32>(), m.trim().parse::<u32>());
            match (h, m) {
                (Ok(h), Ok(m)) if h < 24 && m < 60 => Ok((h, m)),
                _ => Err(format!("“{s}” isn't a time: write it as 09:00.")),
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
                _ => Err("Every 1 to 24 hours: write it as “every 4h”.".into()),
            };
        }
        Err("Write a schedule as “daily 09:00”, “weekdays 08:30” or “every 4h”.".into())
    }

    /// In words, as `parse` takes it.
    pub fn text(self) -> String {
        match self {
            Schedule::Day { hour, minute } => format!("daily {hour:02}:{minute:02}"),
            Schedule::Weekday { hour, minute } => format!("weekdays {hour:02}:{minute:02}"),
            Schedule::Hours { hours } => format!("every {hours}h"),
        }
    }

    /// The first time it's due after `from`.
    pub fn next_after<Tz: TimeZone>(self, from: DateTime<Tz>) -> DateTime<Tz> {
        match self {
            Schedule::Hours { hours } => from + Duration::hours(hours.clamp(1, 24) as i64),
            Schedule::Day { hour, minute } | Schedule::Weekday { hour, minute } => {
                let weekdays = matches!(self, Schedule::Weekday { .. });
                let at =
                    NaiveTime::from_hms_opt(hour.min(23), minute.min(59), 0).unwrap_or_default();
                let tz = from.timezone();
                let mut day = from.date_naive();
                for _ in 0..9 {
                    let ok_day = !weekdays || !matches!(day.weekday(), Weekday::Sat | Weekday::Sun);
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
        for s in ["daily 09:05", "weekdays 08:00", "every 4h"] {
            assert_eq!(Schedule::parse(s).unwrap().text(), s);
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
