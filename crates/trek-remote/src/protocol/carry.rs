//! A thread's work carried from the user's other computer to this one, and back (feature
//! `carry`; `docs/MULTI-MACHINE.md`, "Continuing a thread on another computer").
//!
//! A, where the thread is, asks B which of its commits it has (`carry_ask`), sends what B lacks as
//! an upload (`upload_part`), and only then asks B to take the thread (`carry_take`). B has the
//! files in place before it says yes. Later A asks for the work back (`carry_back`), reads it in
//! pieces (`carry_piece`), and says once it's in place (`carry_done`), or that it can't be put
//! there and B is to go on (`carry_stay`).
//!
//! When B is out of reach, the person may have the thread go on at A without it. A says so once B
//! answers again (`carry_apart`), and B closes its copy; its work stays there.
//!
//! One computer has the thread at any moment. Every move has an id A makes up, and asking twice
//! with the same id does nothing twice; when an answer is lost, `carry_state` says which computer
//! has it. Only the device that sent a thread can ask for it back.

use serde::{Deserialize, Serialize};

use super::{Access, AgentRule};

/// The most commits a `carry_ask` names.
pub const MAX_CARRY_COMMITS: usize = 256;

/// The most of a file one `carry_piece` answers with, before base64.
pub const MAX_CARRY_PIECE: u64 = super::MAX_UPLOAD_PART;

/// The longest hand-over or message that comes with a thread, in bytes.
pub const MAX_CARRY_TEXT: usize = 1 << 20;

/// `carry_ask`: which of `commits` the project has, answered with `carry_ready`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryAsk {
    pub project_id: String,
    /// Full commit names, [`MAX_CARRY_COMMITS`] at most.
    pub commits: Vec<String>,
}

/// The commit a branch is at, and a commit of the files as they are on it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryWork {
    pub head: String,
    pub files: String,
    /// The branch, where it's from (`None`: none was checked out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
}

/// `carry_take`: take the thread over. Answered with `ack {thread_id}` once its files are in place
/// here and it has started; asked again with the same `move_id`, with the same thread. Anything
/// but an `ack` means it wasn't taken.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryTake {
    /// A UUID, in lower case, that A makes up for the move.
    pub move_id: String,
    pub project_id: String,
    pub work: CarryWork,
    /// The upload that holds the git bundle.
    pub bundle: String,
    /// The upload that holds the conversation as Markdown, secrets taken out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<String>,
    pub title: String,
    pub agent: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub access: Access,
    /// The agent only plans until a plan is approved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plan: bool,
    /// What the agent is told of the conversation so far.
    pub handover: String,
    /// The person's own next message, which it starts with.
    pub message: String,
    /// The other computer's rules that ask or refuse: they hold for it here too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<AgentRule>,
    /// It isn't Muse's to know of there, so it isn't here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept_from_muse: bool,
    /// What stayed there, by path: as in [`CarryPack::stays`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stays: Vec<String>,
    /// The computer it comes from, by name.
    pub computer: String,
    /// The device that asks: the server's word, never the message's.
    #[serde(skip)]
    pub from: String,
}

impl std::fmt::Debug for CarryTake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Not the conversation.
        f.debug_struct("CarryTake")
            .field("move_id", &self.move_id)
            .field("project_id", &self.project_id)
            .field("work", &self.work)
            .field("agent", &self.agent)
            .finish_non_exhaustive()
    }
}

/// `carry_state`, `carry_back`, `carry_done`, `carry_stay` and `carry_apart`: about one move.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryMove {
    pub move_id: String,
    /// As in [`CarryTake`].
    #[serde(skip)]
    pub from: String,
}

/// The reply to `carry_back`: the thread has stopped here, and what it did is packed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryPack {
    pub work: CarryWork,
    /// The bundle's length in bytes.
    pub bundle: u64,
    /// The conversation's here, as Markdown.
    pub transcript: u64,
    /// What the agent there is told of what happened here.
    pub handover: String,
    /// What stays here, by path: new files that are too big or there to hold keys, repositories
    /// inside this one with work only they have, and what git doesn't look at.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stays: Vec<String>,
    /// Branches made here with commits that don't come along, and how many stashes were.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub branches: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stashes: usize,
    /// The person's messages that waited in its queue here: they go on there. Those with pictures
    /// stay, and are counted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pictures: usize,
    /// What read as a key was taken out of one of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keys: bool,
    /// Muse had a say in it here, so it did there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muse: bool,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl std::fmt::Debug for CarryPack {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CarryPack")
            .field("work", &self.work)
            .field("bundle", &self.bundle)
            .finish_non_exhaustive()
    }
}

/// Which file of a pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CarryFile {
    Bundle,
    Transcript,
}

/// `carry_piece`: the bytes of a pack's file from `offset`, answered with `carry_bytes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryPiece {
    pub move_id: String,
    pub file: CarryFile,
    pub offset: u64,
    /// As in [`CarryTake`].
    #[serde(skip)]
    pub from: String,
}

/// The reply to `carry_piece`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarryBytes {
    pub offset: u64,
    /// Base64, [`MAX_CARRY_PIECE`] bytes at most; empty at the file's end.
    pub data: String,
}

impl std::fmt::Debug for CarryBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CarryBytes {{ offset: {}, .. }}", self.offset)
    }
}

/// Whether `id` names a move: a UUID in lower case.
pub fn valid_move_id(id: &str) -> bool {
    super::valid_upload_id(id) && !id.bytes().any(|b| b.is_ascii_uppercase())
}

fn valid_commit(s: &str) -> bool {
    matches!(s.len(), 40 | 64)
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl CarryAsk {
    pub fn check(&self) -> Result<(), String> {
        if self.commits.len() > MAX_CARRY_COMMITS || !self.commits.iter().all(|c| valid_commit(c)) {
            return Err("Those aren't commits".into());
        }
        Ok(())
    }
}

impl CarryTake {
    pub fn check(&self) -> Result<(), String> {
        if !valid_move_id(&self.move_id) {
            return Err("A move's id is a UUID in lower case".into());
        }
        if !valid_commit(&self.work.head) || !valid_commit(&self.work.files) {
            return Err("Those aren't commits".into());
        }
        if self.message.trim().is_empty() {
            return Err("A thread that's carried on needs a message to start with".into());
        }
        if self.handover.len() > MAX_CARRY_TEXT || self.message.len() > MAX_CARRY_TEXT {
            return Err("That's too long to carry".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";

    fn take() -> CarryTake {
        CarryTake {
            move_id: ID.into(),
            project_id: "p".into(),
            work: CarryWork {
                head: "a".repeat(40),
                files: "b".repeat(40),
                branch: Some("work".into()),
            },
            bundle: ID.into(),
            transcript: None,
            title: "Fix the parser".into(),
            agent: "claude".into(),
            model: None,
            effort: None,
            access: Access::Supervised,
            plan: false,
            handover: "the private story so far".into(),
            message: "Carry on".into(),
            rules: vec![],
            kept_from_muse: false,
            stays: vec![],
            computer: "Laptop".into(),
            from: String::new(),
        }
    }

    #[test]
    fn a_take_is_checked_before_anything_is_done() {
        assert_eq!(take().check(), Ok(()));
        let wrong = |f: &dyn Fn(&mut CarryTake)| {
            let mut t = take();
            f(&mut t);
            t.check().is_err()
        };
        assert!(wrong(&|t| t.move_id = "../../heads/main".into()));
        assert!(wrong(&|t| t.move_id = ID.to_uppercase()));
        assert!(wrong(&|t| t.work.head = "HEAD".into()));
        assert!(wrong(&|t| t.work.files = "--upload-pack=x".into()));
        assert!(wrong(&|t| t.message = "  ".into()));
        assert!(wrong(&|t| t.handover = "x".repeat(MAX_CARRY_TEXT + 1)));
        let ask = |commits: Vec<String>| CarryAsk {
            project_id: "p".into(),
            commits,
        };
        assert!(ask(vec!["c".repeat(40)]).check().is_ok());
        assert!(ask(vec!["--all".into()]).check().is_err());
        assert!(
            ask(vec!["c".repeat(40); MAX_CARRY_COMMITS + 1])
                .check()
                .is_err()
        );
    }

    #[test]
    fn the_conversation_stays_out_of_logs() {
        assert!(!format!("{:?}", take()).contains("private"));
    }
}
