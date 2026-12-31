//! Designs on a phone, to look at (feature `designs`): the boards there are, one board's screens
//! with their versions, what an agent is drawing and what isn't done, and the screens' pictures.
//!
//! A phone gets **pictures, never the pages** they're of: a page is code an agent wrote, and the
//! computer is where it runs, shut in. Nor does it get an address (only the name of the site a
//! screen came from) or a file's path. A board, a screen and a picture are asked for by the ids
//! these replies gave, which are looked up among those there are.
//!
//! A picture never changes: a screen that does has a new `picture`. So a phone may keep them by
//! that id, and one that has a board open asks for it again every few seconds with the `rev` it
//! has: the answer says `same` until there's something new.

use super::LongPicture;
use serde::{Deserialize, Serialize};

/// The reply to `designs`: every board, the one changed last first.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DesignBoards {
    #[serde(default)]
    pub boards: Vec<DesignBoardRow>,
    /// Who is asked for a design as things stand on the computer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<DesignAgent>,
}

/// A board in the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignBoardRow {
    pub board_id: String,
    pub name: String,
    /// How many screens are on it, those still to come among them.
    pub screens: u32,
    /// Its first screen that has a picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<DesignPictureRef>,
    /// When anything on it changed last (unix ms).
    pub changed_at: i64,
    /// What there is to know of it from outside: the most pressing, in the order of
    /// [`DesignState`]. None: nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<DesignState>,
}

/// How a board, or a screen on one, stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignState {
    /// An agent asks something: the one of `works` that says `needs_you`, in its thread.
    NeedsYou,
    Working,
    /// Something that was asked for isn't done, and nobody is at it.
    NotDone,
    /// Something is ready that nobody has looked at.
    Ready,
}

/// Who draws what's asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignAgent {
    /// Its key (`claude-code`).
    pub agent: String,
    pub name: String,
    /// Why it can't be asked now, and what to do about it. None: it can.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_ready: Option<String>,
}

/// A picture there is, and how large what it shows is, in points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignPictureRef {
    /// For `design_picture`, and to keep it by.
    pub picture: String,
    pub width: f32,
    pub height: f32,
}

/// `design`: one board. `rev`: the one the phone has, from the last reply.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DesignRequest {
    pub board_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
}

/// The reply to `design`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DesignBoard {
    pub board_id: String,
    /// Stands for all of what follows: to be sent with the next `design`.
    pub rev: String,
    /// It's all as the phone has it, and left out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same: bool,
    #[serde(default)]
    pub name: String,
    /// In reading order: row by row, from the left.
    #[serde(default)]
    pub screens: Vec<DesignScreen>,
    /// The thread with what was asked on this board and what came of it: `subscribe` to it. It's
    /// in no list, and is written by Trek alone. None: nothing was asked yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chat_thread_id: Option<String>,
}

/// A screen on a board.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignScreen {
    pub screen_id: String,
    pub name: String,
    /// `web`, `tablet`, `phone`, `part` (of a page) or `picture`; more may come.
    pub kind: String,
    /// Where it stands on the board and how large it is, in points.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// None: it isn't drawn yet, and `works` or `left` says how it's coming along.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// The name of the site it was taken from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    /// Other ways it could be, as each is finished.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<DesignVersion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<DesignState>,
    /// How long it took to draw, in seconds, until something else is done to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn_in: Option<u32>,
    /// What's being done to it now: one thing, or changes to several of its parts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub works: Vec<DesignWork>,
    /// What was asked for and isn't done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<DesignLeft>,
}

/// One way a screen could be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignVersion {
    #[serde(flatten)]
    pub picture: DesignPictureRef,
    pub name: String,
    /// Its idea, in a line.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub idea: String,
    /// It's the one the screen shows.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept: bool,
    /// Nobody has looked at it yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
}

/// What was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignAsked {
    /// A screen that wasn't there.
    New,
    Change,
    /// A change to one part of it.
    Part,
    Improve,
    Versions,
}

/// An agent at work on a screen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignWork {
    pub asked: DesignAsked,
    /// The first of what was asked, in the person's words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// The part of the screen it's for, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// What the agent means to make of it, once it has said so.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub plan: String,
    /// Who's at it, by name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub agent: String,
    /// Since when (unix ms).
    pub since: i64,
    /// Its agent asks something, and waits for the answer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_you: bool,
    /// The thread it's done in, where it's read and answered. It's in the inbox only while it
    /// asks something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    /// Nothing is done until this is over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits: Option<DesignWaits>,
    /// How many versions are there of how many, where that's what was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub landed: Option<[u32; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DesignWaits {
    /// The computer is offline.
    Connection,
    /// The plan's limit resets later.
    Limit,
}

/// Something that was asked for and isn't done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignLeft {
    pub asked: DesignAsked,
    /// As [`DesignWork::words`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// The part of the screen it's for, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// What happened, in a sentence.
    pub why: String,
    /// Its agent can go on from where it was. Otherwise it's begun anew.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub goes_on: bool,
    /// The thread it was done in, if that's still there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
}

/// `design_picture`: a screen's or a version's picture, as a JPEG that fits in `max_px` a side
/// (at most [`super::MAX_ATTACHMENT_PX`]). `long`, for a page taller than a phone shows at once:
/// as for `attachment`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DesignPictureRequest {
    pub board_id: String,
    pub picture: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_px: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long: Option<LongPicture>,
}

/// The reply to `design_picture`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DesignPicture {
    pub board_id: String,
    pub picture: String,
    pub mime: String,
    /// Base64.
    pub data: String,
    pub width: u32,
    pub height: u32,
    /// Only its top.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cut: bool,
}

#[cfg(test)]
mod tests {
    use super::super::*;

    fn examples() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../ios/TrekTests/Fixtures/designs-wire.jsonl")
    }

    /// What a phone asks and what the computer answers, as
    /// `ios/TrekTests/Fixtures/designs-wire.jsonl` has it: the phones' tests read that same file.
    /// After a change here, run with `TREK_WRITE_FIXTURES=1` to write it again.
    #[test]
    fn the_phones_examples_are_what_is_sent() {
        let picture = |id: &str, (width, height)| DesignPictureRef {
            picture: id.into(),
            width,
            height,
        };
        let web = (1440., 3120.);
        let asks = [
            ClientMessage::Designs,
            ClientMessage::Design(DesignRequest {
                board_id: "a-booking-page".into(),
                rev: Some("5b1f0a77c2d94e10".into()),
            }),
            ClientMessage::DesignPicture(DesignPictureRequest {
                board_id: "a-booking-page".into(),
                picture: "p1".into(),
                max_px: Some(780),
                long: Some(LongPicture::Top),
            }),
        ];
        let row = |id: &str, name: &str, state| DesignBoardRow {
            board_id: id.into(),
            name: name.into(),
            screens: 6,
            cover: Some(picture("p1", web)),
            changed_at: 1_766_880_000_000,
            state,
        };
        let boards = DesignBoards {
            boards: vec![
                row(
                    "a-booking-page",
                    "A booking page",
                    Some(DesignState::NeedsYou),
                ),
                row("museum", "Museum", Some(DesignState::Working)),
                row("bakery", "Bakery", Some(DesignState::NotDone)),
                row("shop", "Shop", Some(DesignState::Ready)),
                DesignBoardRow {
                    screens: 0,
                    cover: None,
                    ..row("untitled-board", "Untitled board", None)
                },
            ],
            agent: Some(DesignAgent {
                agent: "claude-code".into(),
                name: "Claude Code".into(),
                not_ready: Some(
                    "Claude Code is signed out. Sign in to it on your computer, or pick another \
                     agent there."
                        .into(),
                ),
            }),
        };
        let screen = |id: &str, name: &str, x| DesignScreen {
            screen_id: id.into(),
            name: name.into(),
            kind: "web".into(),
            x,
            y: 0.,
            width: web.0,
            height: web.1,
            picture: Some(id.into()),
            site: None,
            versions: vec![],
            state: None,
            drawn_in: None,
            works: vec![],
            left: None,
        };
        let work = DesignWork {
            asked: DesignAsked::New,
            words: "A booking page for a small hotel".into(),
            part: None,
            plan: "One calm page: the room, the dates, the price.".into(),
            agent: "Claude Code".into(),
            since: 1_766_879_900_000,
            needs_you: false,
            thread_id: Some("t1".into()),
            waits: None,
            landed: None,
        };
        let version = |id: &str, name: &str| DesignVersion {
            picture: picture(id, web),
            name: name.into(),
            idea: "The dates come first.".into(),
            kept: false,
            fresh: true,
        };
        let board = DesignBoard {
            board_id: "a-booking-page".into(),
            rev: "91c2be04d7a3f658".into(),
            same: false,
            name: "A booking page".into(),
            screens: vec![
                DesignScreen {
                    drawn_in: Some(210),
                    ..screen("p1", "Home", 0.)
                },
                // Five versions, two of them there.
                DesignScreen {
                    state: Some(DesignState::Working),
                    versions: vec![
                        DesignVersion {
                            kept: true,
                            fresh: false,
                            ..version("v1", "Calendar first")
                        },
                        version("v2", "One long page"),
                    ],
                    works: vec![DesignWork {
                        asked: DesignAsked::Versions,
                        words: String::new(),
                        plan: String::new(),
                        landed: Some([2, 5]),
                        ..work.clone()
                    }],
                    ..screen("p2", "Rooms", 1575.)
                },
                // A place that's kept for one that isn't drawn yet.
                DesignScreen {
                    picture: None,
                    kind: "phone".into(),
                    width: 390.,
                    height: 844.,
                    state: Some(DesignState::Working),
                    works: vec![work.clone()],
                    ..screen("waits-1", "Booking on a phone", 3150.)
                },
                // One that asks something, and one that waits for the connection.
                DesignScreen {
                    state: Some(DesignState::NeedsYou),
                    works: vec![
                        DesignWork {
                            asked: DesignAsked::Part,
                            words: "Make this larger".into(),
                            part: Some("Price".into()),
                            plan: String::new(),
                            needs_you: true,
                            ..work.clone()
                        },
                        DesignWork {
                            asked: DesignAsked::Part,
                            words: "Shorter".into(),
                            part: Some("Header".into()),
                            plan: String::new(),
                            waits: Some(DesignWaits::Connection),
                            ..work.clone()
                        },
                    ],
                    ..screen("p3", "Prices", 4725.)
                },
                DesignScreen {
                    state: Some(DesignState::NotDone),
                    left: Some(DesignLeft {
                        asked: DesignAsked::Change,
                        words: "A warmer photo at the top".into(),
                        part: None,
                        why: "Claude Code is at its limit for now.".into(),
                        goes_on: true,
                        thread_id: Some("t2".into()),
                    }),
                    ..screen("p4", "Garden", 6300.)
                },
                DesignScreen {
                    site: Some("example.com".into()),
                    kind: "picture".into(),
                    state: Some(DesignState::Ready),
                    ..screen("p5", "The page as it is", 7875.)
                },
            ],
            chat_thread_id: Some("t0".into()),
        };
        let same = DesignBoard {
            board_id: "a-booking-page".into(),
            rev: "5b1f0a77c2d94e10".into(),
            same: true,
            ..DesignBoard::default()
        };
        let shown = DesignPicture {
            board_id: "a-booking-page".into(),
            picture: "p1".into(),
            mime: "image/jpeg".into(),
            data: "/9j/".into(),
            width: 780,
            height: 780,
            cut: true,
        };
        let asks = asks.map(|msg| {
            let id = Some("1".into());
            let ask = ClientEnvelope { id, msg };
            let text = serde_json::to_string(&ask).unwrap();
            assert_eq!(serde_json::from_str::<ClientEnvelope>(&text).unwrap(), ask);
            text
        });
        let answers = [
            ServerMessage::Designs(boards),
            ServerMessage::Design(board),
            ServerMessage::Design(same),
            ServerMessage::DesignPicture(shown),
        ];
        let answers = answers.map(|msg| {
            let text = ServerEnvelope::reply(Some("1".into()), msg.clone()).to_json();
            assert_eq!(
                serde_json::from_str::<ServerEnvelope>(&text).unwrap().msg,
                msg
            );
            text
        });
        let lines: Vec<String> = asks.into_iter().chain(answers).collect();
        let text = lines.join("\n") + "\n";
        let path = examples();
        if std::env::var_os("TREK_WRITE_FIXTURES").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        // A Windows checkout may have turned its line ends into CRLF.
        let kept = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            kept.replace("\r\n", "\n"),
            text,
            "the phones' examples are out of date: run with TREK_WRITE_FIXTURES=1"
        );
    }

    /// Whatever is added to a board, a screen or a version later: no page, address or file goes.
    #[test]
    fn nothing_that_is_sent_is_named_for_a_page_an_address_or_a_path() {
        let text = std::fs::read_to_string(examples()).unwrap();
        fn keys(v: &serde_json::Value, out: &mut std::collections::BTreeSet<String>) {
            match v {
                serde_json::Value::Object(m) => {
                    for (k, v) in m {
                        out.insert(k.clone());
                        keys(v, out);
                    }
                }
                serde_json::Value::Array(all) => all.iter().for_each(|v| keys(v, out)),
                _ => {}
            }
        }
        let mut all = Default::default();
        for line in text.lines() {
            keys(&serde_json::from_str(line).unwrap(), &mut all);
        }
        for bad in [
            "html", "page", "url", "from", "path", "file", "dir", "folder",
        ] {
            assert!(!all.contains(bad), "{bad}");
        }
    }
}
