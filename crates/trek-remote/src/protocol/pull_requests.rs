//! The pull requests of the projects a phone is shown (feature `pull_requests`), to look at and to
//! open. Nothing here acts on one: a card in a thread does that (`card_action`).
//!
//! `pull_requests` opens the page on this connection: the answer is the whole list as the computer
//! last read it, at once. From then on, while the page is open, only what changes comes, as
//! `pull_requests_changed`; `pull_requests_close`, or the connection's end, stops it. The computer
//! asks GitHub only while some device has the page open, and every device gets the same answer.
//!
//! What's read is someone else's text (titles, branches, names of people and checks): it comes as
//! plain words on one line, cut to a length, and is never more than words.

use serde::{Deserialize, Serialize};

/// The most open and closed pull requests one list holds. What's over it is counted
/// ([`PullStatus::left_out`]).
pub const MAX_OPEN_PULLS: usize = 200;
pub const MAX_CLOSED_PULLS: usize = 40;

/// `pull_requests`: open the page, or look again with `again` (at most every 30 seconds goes to
/// GitHub, whoever asks).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PullRequestsRequest {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub again: bool,
}

/// The reply to `pull_requests`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PullRequests {
    /// Stands for the list as it is here: the next change says which one it goes on from.
    pub rev: u64,
    /// In the order to show them: by section, and a stack's together, the one to merge first at
    /// the top.
    #[serde(default)]
    pub pulls: Vec<PullRow>,
    #[serde(default)]
    pub status: PullStatus,
}

/// `pull_requests_changed`: what's new since `from`. A phone whose list isn't at `from` asks for
/// the whole list again, unless it's at `rev` or past it already.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PullRequestsChanged {
    pub from: u64,
    pub rev: u64,
    /// Rows that are new or changed, whole.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pulls: Vec<PullRow>,
    /// Keys of rows that are gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gone: Vec<String>,
    /// Every key in order, when the order isn't what it was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<Vec<String>>,
    /// How the reading goes, when that changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<PullStatus>,
}

/// How the reading of the list goes.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct PullStatus {
    /// When GitHub last answered (unix ms), the longest ago of the projects'. None: not yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub read_at: Option<i64>,
    /// GitHub is being asked now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reading: bool,
    /// Open pull requests there are beyond those listed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out: u32,
    /// None of the projects is on GitHub: there's nothing to ask about.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_projects: bool,
    /// What couldn't be read, and why. The rows of a project that can't be read now stay as they
    /// were; those of one there's no access to are gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<PullProblem>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullProblem {
    /// `signed_out` (the GitHub CLI has no login), `no_gh` (there's no GitHub CLI), `no_access`,
    /// `offline` (the computer doesn't reach GitHub), `limited` (GitHub wants fewer questions; until
    /// `until`), `failed` or `not_asked` (more projects than are read); more may come.
    pub why: String,
    /// The projects it's about. Empty: all of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<i64>,
}

/// One pull request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRow {
    /// Its own, and the same for as long as it's listed (`acme/atlas-web#128`).
    pub key: String,
    pub number: u64,
    pub title: String,
    /// Its page: always `https`, made by the computer and not taken from what was read.
    pub url: String,
    pub project_id: String,
    /// `needs_you`, `open` or `closed`. A stack is in one section, whole: in `needs_you` when one of
    /// it is, so not every row there has `needs_you`.
    pub section: String,
    /// It waits for this user. Only said when GitHub did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_you: bool,
    pub state: PullState,
    /// The stack it's in, by the key of its first. None: it stands alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack: Option<String>,
    /// The number of the pull request it stands on: still open, or merged
    /// ([`PullState::BaseMerged`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u64>,
    /// The branch it goes into.
    #[serde(default)]
    pub base: String,
    /// Checks, as far as GitHub told: passed, not over yet, and failed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub passed: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub failed: u32,
    /// The first of the failed checks' names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failing: Vec<String>,
    /// Someone approved it, and nobody's request for changes stands.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approved: bool,
    /// Who opened it, by their name on GitHub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// When it last changed, or closed (unix ms).
    pub at: i64,
    /// The thread it's from, one of those in the phone's list.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
}

/// Where a pull request stands, in one word: the first of these that holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PullState {
    Merged,
    /// Closed without being merged.
    Closed,
    Draft,
    /// This user was asked to review it.
    NeedsReview,
    Conflicts,
    Failing,
    ChangesRequested,
    Running,
    /// Its turn comes once the one it stands on ([`PullRow::after`]) is in.
    After,
    /// The one it stood on is merged, and it still goes into that one's branch.
    BaseMerged,
    /// GitHub says it can be merged now.
    Ready,
    /// Someone else's review is waited for.
    Waiting,
    Approved,
    /// Checks were cancelled, and none failed.
    Cancelled,
    /// Open, and GitHub says no more (or something this phone doesn't know yet).
    #[default]
    #[serde(other)]
    Open,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{ClientEnvelope, ClientMessage, ServerEnvelope, ServerMessage};
    use std::path::PathBuf;

    /// What the phones' own tests read: every message, and a row in every state.
    fn examples() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../ios/TrekTests/Fixtures/pull-requests-wire.jsonl")
    }

    fn row(number: u64, title: &str, state: PullState) -> PullRow {
        PullRow {
            key: format!("acme/atlas-web#{number}"),
            number,
            title: title.into(),
            url: format!("https://github.com/acme/atlas-web/pull/{number}"),
            project_id: "p1".into(),
            section: "open".into(),
            needs_you: false,
            state,
            stack: None,
            after: None,
            base: "main".into(),
            passed: 0,
            left: 0,
            failed: 0,
            failing: vec![],
            approved: false,
            author: Some("sample-dev".into()),
            at: 1_798_000_000_000,
            thread_id: None,
        }
    }

    fn list() -> PullRequests {
        use PullState::*;
        let first = "acme/atlas-web#128".to_string();
        let needs = |row: PullRow| PullRow {
            section: "needs_you".into(),
            needs_you: true,
            ..row
        };
        let closed = |row: PullRow| PullRow {
            section: "closed".into(),
            ..row
        };
        PullRequests {
            rev: 7,
            pulls: vec![
                PullRow {
                    stack: Some(first.clone()),
                    passed: 14,
                    approved: true,
                    thread_id: Some("t1".into()),
                    ..needs(row(128, "Refresh sessions in the auth middleware", Ready))
                },
                PullRow {
                    section: "needs_you".into(),
                    stack: Some(first),
                    after: Some(128),
                    base: "sessions".into(),
                    passed: 14,
                    ..row(131, "Sign out every device at once", After)
                },
                PullRow {
                    failed: 2,
                    failing: vec!["clippy".into(), "Test (macOS)".into()],
                    ..needs(row(87, "Keep drafts when the connection drops", Failing))
                },
                needs(row(412, "Fix the tide chart on small screens", NeedsReview)),
                needs(row(143, "One form for every setting", ChangesRequested)),
                PullRow {
                    left: 3,
                    ..row(90, "Search notes by what's in their pictures", Running)
                },
                row(57, "Cache hut forecasts for an hour", Conflicts),
                row(409, "Moon phases under the tide chart", Waiting),
                row(140, "Try the new map tiles", Draft),
                row(141, "Name the map tiles", Approved),
                row(142, "Sort the map tiles", Cancelled),
                PullRow {
                    after: Some(126),
                    base: "expiry".into(),
                    ..row(144, "Say when a session ends", BaseMerged)
                },
                row(145, "Draw the legend", Open),
                closed(row(126, "Read session expiry from the token", Merged)),
                closed(row(125, "Another way to read it", Closed)),
            ],
            status: PullStatus {
                read_at: Some(1_798_000_100_000),
                reading: true,
                left_out: 12,
                no_projects: false,
                problems: vec![PullProblem {
                    why: "no_access".into(),
                    project_ids: vec!["p2".into()],
                    until: None,
                }],
            },
        }
    }

    #[test]
    fn the_phones_examples_are_what_the_computer_sends() {
        let asks = [
            ClientMessage::PullRequests(PullRequestsRequest { again: false }),
            ClientMessage::PullRequests(PullRequestsRequest { again: true }),
            ClientMessage::PullRequestsClose,
        ]
        .map(|msg| {
            let ask = ClientEnvelope {
                id: Some("1".into()),
                msg,
            };
            let text = serde_json::to_string(&ask).unwrap();
            assert_eq!(serde_json::from_str::<ClientEnvelope>(&text).unwrap(), ask);
            text
        });
        let changed = PullRequestsChanged {
            from: 7,
            rev: 8,
            pulls: vec![row(
                90,
                "Search notes by what's in their pictures",
                PullState::Waiting,
            )],
            gone: vec!["acme/atlas-web#125".into()],
            order: Some(vec![
                "acme/atlas-web#90".into(),
                "acme/atlas-web#128".into(),
            ]),
            status: Some(PullStatus {
                problems: vec![PullProblem {
                    why: "limited".into(),
                    project_ids: vec![],
                    until: Some(1_798_000_900_000),
                }],
                ..Default::default()
            }),
        };
        let answers = [
            ServerEnvelope::reply(Some("1".into()), ServerMessage::PullRequests(list())),
            ServerEnvelope::push(ServerMessage::PullRequestsChanged(changed)),
        ]
        .map(|sent| {
            let text = sent.to_json();
            let read: ServerEnvelope = serde_json::from_str(&text).unwrap();
            assert_eq!(read.msg, sent.msg);
            text
        });
        let lines: Vec<String> = asks.into_iter().chain(answers).collect();
        let text = lines.join("\n") + "\n";
        let path = examples();
        if std::env::var_os("TREK_WRITE_FIXTURES").is_some() {
            std::fs::write(&path, &text).unwrap();
        }
        let kept = std::fs::read_to_string(&path).unwrap_or_default();
        assert_eq!(
            kept.replace("\r\n", "\n"),
            text,
            "the phones' examples are out of date: run with TREK_WRITE_FIXTURES=1"
        );
    }

    #[test]
    fn a_state_a_phone_does_not_know_yet_reads_as_open() {
        let mut row = serde_json::to_value(row(1, "One", PullState::Ready)).unwrap();
        row["state"] = "in_the_merge_queue".into();
        assert_eq!(
            serde_json::from_value::<PullRow>(row).unwrap().state,
            PullState::Open
        );
    }
}
