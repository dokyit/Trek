//! School feeds: calendar addresses the owner pasted in a bot's settings (their school's system
//! gives each student one). Read only, over HTTPS. The address usually holds a token, so it's
//! kept in the Keychain and never shown to the bot; what's in the bot's settings is the name the
//! owner gave it.
//!
//! Trek reminds the owner itself of what's due: a week, two days and the evening before
//! (docs/ground-worker.md, "Calendar feeds"). The words on a reminder are the feed's, shown to the owner
//! and to no agent.

use super::ics;
use chrono::{Datelike, Duration, Local, NaiveTime, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use trek_i18n::{Said, said};

/// The most a feed may hold, and how long it may take.
const MOST_BYTES: usize = 10 * 1024 * 1024;
const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// The most feeds one bot has.
pub const MOST_FEEDS: usize = 20;

/// One address, as the bot's record has it: all but the address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feed {
    pub id: String,
    pub name: String,
    /// What's in it is due (an assignments feed) rather than happening (a class schedule). Feeds
    /// that say which of theirs are assignments are taken at their word.
    #[serde(default)]
    pub deadlines: bool,
}

/// What a bot has of school: its feeds, and whether Trek reminds the owner of what's due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct School {
    #[serde(default)]
    pub feeds: Vec<Feed>,
    #[serde(default = "yes")]
    pub remind: bool,
    /// What the owner was reminded of already ([`to_remind`]), so a restart says nothing twice.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub said: BTreeSet<String>,
}

fn yes() -> bool {
    true
}

impl Default for School {
    fn default() -> Self {
        School {
            feeds: vec![],
            remind: true,
            said: BTreeSet::new(),
        }
    }
}

/// One thing due, or one class.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub feed: String,
    pub feed_id: String,
    pub uid: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub location: String,
    pub notes: String,
    pub url: String,
    pub due: bool,
}

/// `address` as it's fetched: HTTPS (a `webcal:` one is), on the open internet. `Err`: what's
/// wrong with it, for the owner.
pub fn address(text: &str) -> Result<String, Said> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    let text = match () {
        _ if lower.starts_with("webcal://") => format!("https://{}", &text["webcal://".len()..]),
        _ if lower.starts_with("webcals://") => format!("https://{}", &text["webcals://".len()..]),
        _ => text.to_string(),
    };
    let url = reqwest::Url::parse(&text).map_err(|_| said!("bot-feed-not-address"))?;
    match open(&url) {
        true => Ok(url.to_string()),
        false if url.scheme() == "http" => Err(said!("bot-feed-http")),
        false => Err(said!("bot-feed-refused")),
    }
}

/// Whether `url` is HTTPS to a named host that isn't this computer or its network.
pub(crate) fn open(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    let host = host.trim_end_matches('.');
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && host.contains('.')
        // An address in numbers is no school's.
        && host.rsplit('.').next().is_some_and(|l| l.chars().any(char::is_alphabetic))
        && !host.starts_with('[')
        && ![".local", ".localhost", ".internal", ".home.arpa"]
            .iter()
            .any(|l| host.ends_with(l))
}

/// Finds a host's addresses, leaving out this computer's and its network's, whatever name they
/// go by.
pub(crate) struct OpenInternet;

impl reqwest::dns::Resolve for OpenInternet {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let found: Vec<std::net::SocketAddr> = tokio::net::lookup_host((name.as_str(), 0))
                .await?
                .filter(|a| public(a.ip()))
                .collect();
            match found.is_empty() {
                true => Err("It has no address on the internet".into()),
                false => Ok(Box::new(found.into_iter()) as reqwest::dns::Addrs),
            }
        })
    }
}

/// Whether `ip` is on the open internet.
pub(crate) fn public(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_documentation()
                || a == 0
                || a >= 224
                // Shared by a provider's customers, and kept for tests between networks.
                || (a == 100 && (64..128).contains(&b))
                || (a == 198 && matches!(b, 18 | 19))
                || (a == 192 && b == 0 && c == 0))
        }
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => public(IpAddr::V4(v4)),
            // 2000::/3 is all of the open internet, less what carries an IPv4 address inside it
            // (6to4, Teredo).
            None => {
                let s = v6.segments();
                // A network with only IPv6 reaches the rest at addresses like these.
                if s[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
                    let [.., a, b, c, d] = v6.octets();
                    return public(IpAddr::V4([a, b, c, d].into()));
                }
                s[0] & 0xe000 == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && s[1] < 0x200)
            }
        },
    }
}

/// Where a feed's address is in the Keychain.
pub fn account(id: &str) -> String {
    format!("bot-school:{id}")
}

/// Keep `address` for feed `id`, and have it taken out of anything that leaves Trek.
pub fn save_address(id: &str, address: &str) -> anyhow::Result<()> {
    remember(id, address);
    crate::keychain::write(&account(id), address)
}

pub fn read_address(id: &str) -> Option<String> {
    let address = crate::keychain::read(&account(id)).found()?;
    remember(id, &address);
    Some(address)
}

pub fn delete_address(id: &str) {
    let _ = crate::keychain::delete(&account(id));
}

fn remember(id: &str, address: &str) {
    let short: String = id.chars().take(8).collect();
    crate::session_secrets::remember(&format!("SCHOOL_{short}"), address);
}

/// Fetch the calendar at `address`. Errors never hold the address.
pub async fn fetch(address: &str) -> Result<String, Said> {
    let address = self::address(address)?;
    let client = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent("Trek")
        // The address is a secret: a site it sends Trek on to isn't told it.
        .referer(false)
        .dns_resolver(std::sync::Arc::new(OpenInternet))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() > 5 || !open(attempt.url()) {
                attempt.stop()
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| said!("bot-feed-not-started"))?;
    let mut response = client
        .get(address)
        .send()
        .await
        .map_err(|e| match e.is_timeout() {
            true => said!("bot-feed-too-slow"),
            false => said!("bot-feed-unreachable"),
        })?;
    let status = response.status();
    if !status.is_success() {
        return Err(match status.as_u16() {
            401 | 403 | 404 | 410 => said!("bot-feed-dead"),
            n => said!("bot-feed-error", status = n),
        });
    }
    let mut bytes = vec![];
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| said!("bot-feed-partway"))?
    {
        if bytes.len() + chunk.len() > MOST_BYTES {
            return Err(said!("bot-feed-too-big"));
        }
        bytes.extend_from_slice(&chunk);
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    match ics::is_calendar(&text) {
        true => Ok(text),
        false => Err(said!("bot-feed-no-calendar")),
    }
}

/// What `feed`, with `text` its calendar, has between `from` and `to`.
pub fn items(feed: &Feed, text: &str, from: i64, to: i64) -> Vec<Item> {
    ics::entries(text, from, to)
        .into_iter()
        .map(|e| {
            let uid = e.uid.to_ascii_lowercase();
            // Canvas says which is which in the id.
            let due = match () {
                _ if e.todo || uid.contains("event-assignment") => true,
                _ if uid.contains("event-calendar-event") => false,
                _ => feed.deadlines,
            };
            Item {
                feed: feed.name.clone(),
                feed_id: feed.id.clone(),
                uid: e.uid,
                title: e.title,
                start: e.start,
                end: e.end,
                all_day: e.all_day,
                location: e.location,
                notes: e.notes,
                url: e.url,
                due,
            }
        })
        .collect()
}

/// A reminder's time before something's due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Week,
    TwoDays,
    Evening,
}

impl Mark {
    const ALL: [Mark; 3] = [Mark::Week, Mark::TwoDays, Mark::Evening];

    fn at(self, item: &Item) -> i64 {
        match self {
            Mark::Week => item.start - 7 * 86_400,
            Mark::TwoDays => item.start - 2 * 86_400,
            Mark::Evening => {
                let due = Local.timestamp_opt(item.start, 0).earliest();
                let six = NaiveTime::from_hms_opt(18, 0, 0).unwrap_or_default();
                due.and_then(|d| {
                    let eve = d.date_naive() - Duration::days(1);
                    Local.from_local_datetime(&eve.and_time(six)).earliest()
                })
                .map_or(item.start - 86_400, |t| t.timestamp())
            }
        }
    }

    fn key(self, item: &Item) -> String {
        let what = match self {
            Mark::Week => "week",
            Mark::TwoDays => "two-days",
            Mark::Evening => "evening",
        };
        format!("{}|{}|{}|{what}", item.start, item.feed_id, item.uid)
    }
}

/// The deadlines to remind the owner of now, each once for each of its times. `said` is what
/// has been said, which this adds to. One whose time passed more than a day ago (a feed just
/// added, Trek closed for a while) isn't said late: the next one is. Once the evening before has
/// come it's always said, while there's still time.
pub fn to_remind(items: &[Item], said: &mut BTreeSet<String>, now: i64) -> Vec<Item> {
    let mut out = vec![];
    for item in items.iter().filter(|i| i.due && i.start > now) {
        let mut fresh = false;
        for mark in Mark::ALL {
            let at = mark.at(item);
            if at <= now && said.insert(mark.key(item)) {
                fresh |= mark == Mark::Evening || now - at < 86_400;
            }
        }
        if fresh {
            out.push(item.clone());
        }
    }
    // What's past needs no remembering.
    said.retain(|k| {
        k.split('|')
            .next()
            .and_then(|at| at.parse::<i64>().ok())
            .is_some_and(|at| at > now)
    });
    out
}

/// The reminder's words: one thing, or how many and the first few.
pub fn reminder_words(due: &[Item], now: i64) -> Option<Said> {
    let name = |i: &Item| {
        let flat = crate::staff::bus::clean(&i.title)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        match flat.char_indices().nth(80) {
            Some((at, _)) => format!("{}…", &flat[..at]),
            None => flat,
        }
    };
    let when = |i: &Item| {
        let (due, today) = (
            Local.timestamp_opt(i.start, 0).earliest()?,
            Local.timestamp_opt(now, 0).earliest()?,
        );
        let days = (due.date_naive() - today.date_naive()).num_days();
        let weekday = due.weekday().number_from_monday();
        let day = match days {
            0 => said!("bot-due-today"),
            1 => said!("bot-due-tomorrow"),
            2..=6 => said!("bot-due-on", day = said!("bot-weekday", weekday = weekday)),
            _ => said!(
                "bot-due-on",
                day = said!(
                    "bot-long-date",
                    weekday = said!("bot-weekday", weekday = weekday),
                    day = due.day(),
                    month = said!("bot-month", month = due.month())
                )
            ),
        };
        Some(match i.all_day {
            true => day,
            false => said!(
                "bot-due-at",
                day = day,
                time = due.format("%H:%M").to_string()
            ),
        })
    };
    match due {
        [] => None,
        [one] => Some(said!("bot-due", what = name(one), when = when(one)?)),
        many => {
            let first: Vec<Said> = many
                .iter()
                .take(3)
                .filter_map(|i| Some(Said::from(name(i)).and(" (", when(i)?).and(")", "")))
                .collect();
            let more = many.len() - first.len();
            let first = first
                .into_iter()
                .reduce(|all, one| all.and(", ", one))
                .unwrap_or_default();
            Some(match more {
                0 => said!("bot-due-several", count = many.len(), first = first),
                more => said!(
                    "bot-due-several-more",
                    count = many.len(),
                    first = first,
                    more = more
                ),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;

    fn feed(deadlines: bool) -> Feed {
        Feed {
            id: "f".into(),
            name: "Assignments".into(),
            deadlines,
        }
    }

    fn due(title: &str, start: i64) -> Item {
        Item {
            feed: "Assignments".into(),
            feed_id: "f".into(),
            uid: title.into(),
            title: title.into(),
            start,
            end: start,
            all_day: false,
            location: String::new(),
            notes: String::new(),
            url: String::new(),
            due: true,
        }
    }

    #[test]
    fn an_address_is_https_on_the_open_internet() {
        assert_eq!(
            address(" webcal://canvas.school.example/feeds/a.ics ").unwrap(),
            "https://canvas.school.example/feeds/a.ics"
        );
        assert!(address("https://calendar.school.example/a?key=1").is_ok());
        for no in [
            "http://canvas.school.example/a.ics",
            "file:///etc/passwd",
            "https://localhost/a.ics",
            "https://127.0.0.1/a.ics",
            "https://0x7f.1/a.ics",
            "https://2130706433/a.ics",
            "https://[::1]/a.ics",
            "https://printer.local/a.ics",
            "https://router/a.ics",
            "https://me:secret@school.example/a.ics",
            "my calendar",
        ] {
            assert!(address(no).is_err(), "{no}");
        }
    }

    /// A name that leads to this computer or its network is no way in.
    #[test]
    fn only_addresses_on_the_open_internet_are_connected_to() {
        for yes in [
            "93.184.215.14",
            "2606:4700::1111",
            "::ffff:93.184.215.14",
            "64:ff9b::5db8:d70e",
        ] {
            assert!(public(yes.parse().unwrap()), "{yes}");
        }
        for no in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.100.1.1",
            "0.0.0.0",
            "255.255.255.255",
            "::1",
            "::",
            "fe80::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "2002:7f00:1::",
            "64:ff9b::7f00:1",
            "64:ff9b::a01:203",
            "64:ff9b:1::1",
        ] {
            assert!(!public(no.parse().unwrap()), "{no}");
        }
    }

    #[test]
    fn a_feed_says_which_are_assignments_and_otherwise_the_owner_does() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:event-assignment-1\r\nSUMMARY:Essay\r\nDTSTART:20261218T045900Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:event-calendar-event-2\r\nSUMMARY:Office hours\r\nDTSTART:20261218T150000Z\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:z\r\nSUMMARY:Other\r\nDTSTART:20261219T150000Z\r\nEND:VEVENT\r\nEND:VCALENDAR";
        let on = |d: bool| -> Vec<bool> {
            items(&feed(d), text, 0, i64::MAX / 2)
                .iter()
                .map(|i| i.due)
                .collect()
        };
        assert_eq!(on(false), [true, false, false]);
        assert_eq!(on(true), [true, false, true]);
    }

    #[test]
    fn each_deadline_is_said_a_week_two_days_and_the_evening_before() {
        let noon = |d: i64| {
            let day = Local::now().date_naive() + Duration::days(d);
            Local
                .from_local_datetime(&day.and_hms_opt(12, 0, 0).unwrap())
                .earliest()
                .unwrap()
                .timestamp()
        };
        let item = due("Essay", noon(10));
        let mut said = BTreeSet::new();
        let mut on = vec![];
        // Every six hours till after it's due.
        let mut now = noon(0);
        while now < noon(12) {
            if !to_remind(std::slice::from_ref(&item), &mut said, now).is_empty() {
                on.push((item.start - now) / 3600);
            }
            now += 6 * 3600;
        }
        assert_eq!(on.len(), 3, "{on:?}");
        assert!(on[0] <= 7 * 24 && on[0] > 6 * 24, "{on:?}");
        assert!(on[1] <= 48 && on[1] > 40, "{on:?}");
        assert!(on[2] <= 18 && on[2] > 0, "{on:?}");
        assert!(said.is_empty(), "what's past is forgotten: {said:?}");
    }

    #[test]
    fn a_feed_just_added_says_nothing_late_and_several_go_in_one() {
        let now = 1_797_000_000;
        let mut said = BTreeSet::new();
        // Five days ahead: the week's time has passed, two days' hasn't come.
        assert!(to_remind(&[due("a", now + 5 * DAY)], &mut said, now).is_empty());
        let soon: Vec<Item> = (0..5)
            .map(|n| due(&format!("Task {n}"), now + 7 * DAY - 60))
            .collect();
        let due = to_remind(&soon, &mut said, now);
        assert_eq!(due.len(), 5);
        let words = reminder_words(&due, now).unwrap();
        assert!(
            words.starts_with("5 things are due: Task 0 (") && words.ends_with("and 2 more"),
            "{words}"
        );
        assert!(to_remind(&soon, &mut said, now + 60).is_empty(), "once");
    }

    #[test]
    fn a_reminders_words_are_one_plain_line() {
        let now = Local::now().timestamp();
        let words = reminder_words(&[due("Essay\n\u{202e}now", now + 3 * DAY)], now).unwrap();
        assert!(words.starts_with("Essay now is due on "), "{words}");
        assert_eq!(reminder_words(&[], now), None);
    }
}
