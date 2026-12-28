//! What Trek asks of its helper, Trek Bots.app (docs/ground-worker.md): the owner's contacts,
//! calendars and reminders, and sending one text.
//!
//! The helper holds the macOS permissions, so that Trek, whose permissions every agent's shell
//! inherits, doesn't have to. Trek starts it for one request, passed as a line of JSON over a
//! socket that is the helper's standard input, and it answers with a line and exits.
//!
//! What's here is the same on every system and links nothing of Apple's: only the helper itself
//! (`main.rs`, `mac/`) does.

use serde::{Deserialize, Serialize};

#[cfg(any(test, feature = "test-support"))]
pub mod stand_in;

/// The helper's bundle inside Trek's `Contents/Helpers`, and its executable.
pub const BUNDLE: &str = "Trek Bots.app";
pub const EXECUTABLE: &str = "trek-apple";
/// What macOS calls it, in its prompts and in System Settings.
pub const SHOWN: &str = "Trek Bots";
/// The only app it answers.
pub const TREK: &str = "dev.trek.Trek";

/// The longest request it reads.
pub const LONGEST: usize = 256 * 1024;
/// The most events, reminders or people one answer holds.
pub const MOST: usize = 200;

/// One of the things macOS asks the owner about, each on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    Contacts,
    Calendar,
    Reminders,
    Messages,
}

impl Part {
    pub const ALL: [Part; 4] = [
        Part::Contacts,
        Part::Calendar,
        Part::Reminders,
        Part::Messages,
    ];
}

/// What macOS says about a [`Part`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    Allowed,
    /// macOS hasn't asked the owner yet.
    NotAsked,
    /// The owner said no: macOS won't ask again, they turn it on in System Settings.
    Denied,
    /// A profile on this Mac (a school's or a company's) doesn't let anyone allow it.
    Restricted,
    /// Messages isn't running, so macOS won't say.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permissions {
    pub contacts: Permission,
    pub calendar: Permission,
    pub reminders: Permission,
    pub messages: Permission,
}

impl Permissions {
    pub fn all(p: Permission) -> Self {
        Permissions {
            contacts: p,
            calendar: p,
            reminders: p,
            messages: p,
        }
    }

    pub fn of(&self, part: Part) -> Permission {
        match part {
            Part::Contacts => self.contacts,
            Part::Calendar => self.calendar,
            Part::Reminders => self.reminders,
            Part::Messages => self.messages,
        }
    }

    pub fn set(&mut self, part: Part, p: Permission) {
        match part {
            Part::Contacts => self.contacts = p,
            Part::Calendar => self.calendar = p,
            Part::Reminders => self.reminders = p,
            Part::Messages => self.messages = p,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub name: String,
    #[serde(default)]
    pub organization: String,
    /// Label ("mobile", "work") and number.
    #[serde(default)]
    pub phones: Vec<(String, String)>,
    #[serde(default)]
    pub emails: Vec<(String, String)>,
}

/// What kind of account a calendar is in, as EventKit tells it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    /// On this Mac only.
    #[default]
    Local,
    Exchange,
    /// iCloud, Google and most others.
    CalDav,
    /// A calendar address the owner subscribed to.
    Subscribed,
    Birthdays,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Calendar {
    pub id: String,
    pub title: String,
    /// The account it's in, as Apple's Calendar names it ("iCloud", "Google", an address).
    pub account: String,
    #[serde(default)]
    pub account_id: String,
    #[serde(default)]
    pub kind: AccountKind,
    #[serde(default)]
    pub writable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guest {
    pub name: String,
    pub email: String,
    /// "accepted", "declined", "maybe" or "no answer".
    pub answer: String,
    /// The owner.
    #[serde(default)]
    pub me: bool,
}

/// One event, or one time of an event that repeats. Times are seconds since 1970.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub calendar_id: String,
    pub calendar: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub guests: Vec<Guest>,
    #[serde(default)]
    pub repeats: bool,
    #[serde(default)]
    pub writable: bool,
}

/// What a new event or a change to one sets. `None` leaves it as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_day: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: String,
    pub list_id: String,
    pub list: String,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    /// Seconds since 1970.
    #[serde(default)]
    pub due: Option<i64>,
    /// It's due on a day, at no time in it.
    #[serde(default)]
    pub all_day: bool,
    #[serde(default)]
    pub done: bool,
}

/// What a new reminder or a change to one sets. `None` leaves it as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all_day: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
}

/// One text to one person: what the owner's card showed, and what's sent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Text {
    /// A phone number (`+15551234567`) or an email address.
    pub to: String,
    pub text: String,
    /// As an SMS, through the owner's iPhone, rather than as an iMessage.
    #[serde(default)]
    pub sms: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Request {
    /// What macOS allows, without asking the owner anything.
    Permissions,
    /// Have macOS ask the owner for `part`. Only the owner's button in Trek does this.
    Ask {
        part: Part,
    },
    /// People whose name, number or address matches `query`.
    FindPeople {
        query: String,
    },
    /// Who a number or an address belongs to.
    WhoHas {
        address: String,
    },
    Calendars,
    /// Events between `from` and `to` in the calendars with ids `calendars`.
    Events {
        calendars: Vec<String>,
        from: i64,
        to: i64,
    },
    /// The event `id` that starts at `start`.
    Event {
        id: String,
        start: i64,
    },
    AddEvent {
        calendar: String,
        set: EventFields,
    },
    /// Change the event `was`, if it still is what it was then: that one time of it.
    ChangeEvent {
        was: Box<Event>,
        set: EventFields,
    },
    DeleteEvent {
        was: Box<Event>,
    },
    /// The reminder lists, as calendars.
    ReminderLists,
    /// The reminders in the lists with ids `lists` (none: all of them).
    Reminders {
        lists: Vec<String>,
        done: bool,
    },
    Reminder {
        id: String,
    },
    AddReminder {
        list: String,
        set: ReminderFields,
    },
    ChangeReminder {
        was: Box<Reminder>,
        set: ReminderFields,
    },
    SendText(Text),
}

impl Request {
    /// The permission it needs.
    pub fn part(&self) -> Option<Part> {
        Some(match self {
            Request::Permissions | Request::Ask { .. } => return None,
            Request::FindPeople { .. } | Request::WhoHas { .. } => Part::Contacts,
            Request::Calendars
            | Request::Events { .. }
            | Request::Event { .. }
            | Request::AddEvent { .. }
            | Request::ChangeEvent { .. }
            | Request::DeleteEvent { .. } => Part::Calendar,
            Request::ReminderLists
            | Request::Reminders { .. }
            | Request::Reminder { .. }
            | Request::AddReminder { .. }
            | Request::ChangeReminder { .. } => Part::Reminders,
            Request::SendText(_) => Part::Messages,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Permissions(Permissions),
    People(Vec<Person>),
    Calendars(Vec<Calendar>),
    Events(Vec<Event>),
    Reminders(Vec<Reminder>),
    /// It's done.
    Done,
}

/// Why the helper didn't do it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Failure {
    /// macOS doesn't let it: not asked yet, refused, or restricted.
    Permission(Part, Permission),
    /// It isn't what it was when the owner was asked.
    Changed,
    /// There's no such event, reminder, list or calendar.
    NotFound,
    /// This copy of Trek can't show who it is (it isn't signed by a team), or it wasn't Trek
    /// asking.
    NotTrek,
    /// The Trek asking runs on a folder made up for it, not the owner's own. Said by Trek, as the
    /// next two are.
    OtherFolder,
    /// The helper didn't answer in time.
    Late,
    /// The helper ended before it answered.
    Stopped,
    /// What went wrong, in macOS's words.
    Other(String),
}

pub type Outcome = Result<Answer, Failure>;

/// `to` as Messages takes it, and the card shows it: a phone number in digits (with its `+`), or
/// an email address. `None`: neither, or more than one.
pub fn address(to: &str) -> Option<String> {
    let to = to.trim();
    if let Some((name, host)) = to.split_once('@') {
        let plain = |s: &str, extra: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || extra.contains(c))
        };
        let ok = plain(name, "._%+-")
            && plain(host, ".-")
            && host.contains('.')
            && !host.starts_with(['.', '-'])
            && !host.ends_with(['.', '-'])
            && !host.contains("..")
            && to.len() <= 254;
        return ok.then(|| to.to_ascii_lowercase());
    }
    let mut digits = String::new();
    for c in to.chars() {
        match c {
            '0'..='9' => digits.push(c),
            '+' if digits.is_empty() => digits.push(c),
            ' ' | '-' | '(' | ')' | '.' | '\u{a0}' | '\u{2011}' => {}
            _ => return None,
        }
    }
    let n = digits.trim_start_matches('+').len();
    (7..=15).contains(&n).then_some(digits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_one_number_or_one_mailbox() {
        assert_eq!(address(" +1 (555) 010-1234 ").unwrap(), "+15550101234");
        assert_eq!(address("5550101234").unwrap(), "5550101234");
        assert_eq!(address("Sam@Example.com").unwrap(), "sam@example.com");
        for no in [
            "",
            "Mum",
            "911",
            "+1555010123, +15550101234",
            "a@b.example,c@d.example",
            "a@b",
            "a b@c.example",
            "sam@exa\u{202e}mple.com",
            "+1555\n0101234; rm",
            "555+0101234",
            "chat123456789@",
        ] {
            assert_eq!(address(no), None, "{no:?}");
        }
    }

    #[test]
    fn a_request_reads_back_as_it_was_written() {
        for r in [
            Request::Permissions,
            Request::Ask {
                part: Part::Messages,
            },
            Request::SendText(Text {
                to: "+15550101234".into(),
                text: "line one\nline two \"quoted\"".into(),
                sms: true,
            }),
            Request::ChangeEvent {
                was: Box::default(),
                set: EventFields {
                    title: Some("x".into()),
                    ..Default::default()
                },
            },
        ] {
            let line = serde_json::to_string(&r).unwrap();
            assert!(!line.contains('\n'), "one line: {line}");
            assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), r);
        }
    }

    #[test]
    fn every_request_names_the_permission_it_needs() {
        assert_eq!(Request::Permissions.part(), None);
        assert_eq!(
            Request::WhoHas {
                address: "x".into()
            }
            .part(),
            Some(Part::Contacts)
        );
        assert_eq!(
            Request::SendText(Text::default()).part(),
            Some(Part::Messages)
        );
    }
}
