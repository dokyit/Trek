//! Messages waiting to go to a thread's agent: behind a running turn (`LiveThread::queued` in the
//! app) or until a usage limit resets (`crate::limit::Pause`). One the user wrote is theirs to take
//! back. One another thread's agent sent (`send_to_thread`) keeps its sender, since it's handled
//! differently wherever the queue is cut short: it never turns into the user's own draft.

use crate::store::{Item, ResumePoint, Store};
use crate::transcript::Transcript;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};

/// The thread whose agent sent a message, and its title as it was then.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sender {
    pub thread: String,
    pub name: String,
}

/// A message waiting to go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Queued {
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<PathBuf>,
    /// Another thread's agent sent it. `None`: the user, or Trek for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Sender>,
    /// It was made of messages from more than one sender (`together`): each part says whose it
    /// is, and `from` is the first's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mixed: bool,
    /// The threads whose agents wait for the answer: they sent it to a thread they didn't start
    /// (`from_peer`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub awaited_by: Vec<String>,
    /// It went to the agent, and its senders (`awaited_by`) are kept as waiting for the answer. One
    /// that only ever waited in line has nobody kept for it yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub went: bool,
    /// Its sender was planning as it wrote it (`from_peer`): it's for a thread that plans too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub planned: bool,
    /// The user sent it on from its row themselves: it goes, wherever the two threads stand now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_hand: bool,
    /// It stays a row, for the user to send or remove: as the threads stand, its sender may not
    /// write here. Looked at again each time something is to go, so it isn't kept.
    #[serde(skip)]
    pub held: bool,
    /// The user's own words: when they said them (`stamp`). Not set on what Trek writes for them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<i64>,
    /// It was sent into a running turn, and goes in the transcript once it's read: as what row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<Box<Row>>,
}

/// The transcript row a message waits to get. Its id is given as the message goes, so that
/// whoever puts it in the transcript, now or after a crash, can tell whether it's there already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Row {
    pub id: String,
    /// When it was sent.
    pub at: i64,
    /// The transcript's last row as it was sent, but for a failure: this one goes after that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// Where the agent's session stood then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<ResumePoint>,
}

/// Put in `thread`'s stored transcript those of `messages` that waited to be read as Trek went,
/// and aren't in it. For launch, once the turn they were sent into is closed.
pub fn list_unread(store: &Store, thread: &str, messages: &[Queued]) -> anyhow::Result<()> {
    if messages.iter().all(|q| q.row.is_none()) {
        return Ok(());
    }
    let rows = store.items_with_ids(thread)?;
    // With nothing stored, the history is still the agent's own (an imported thread): these alone
    // would hide it.
    if rows.is_empty() {
        return Ok(());
    }
    let mut items = Transcript::stored(rows);
    for q in messages {
        let Some(row) = q.row.as_ref().filter(|r| items.position(&r.id).is_none()) else {
            continue;
        };
        // Rows after it would be stored anew, which removes the old: refused under a newer schema.
        let ix = match store.newer_schema() {
            Some(_) => items.len(),
            None => items.before_end(row.after.as_deref()),
        };
        let item = Item::User {
            text: q.text.clone(),
            images: q.images.iter().map(|p| p.display().to_string()).collect(),
            at: Some(row.at),
            // What the agent did since it was sent is in the transcript ahead of it, and how far
            // its session has that isn't known: a rewind to it starts from a recap.
            resume: row.resume.clone().map(|p| ResumePoint { after: None, ..p }),
            aside: false,
        };
        items.insert_as(row.id.clone(), ix, item);
    }
    if items.is_dirty() {
        store.save_transcript(thread, &mut items)?;
    }
    Ok(())
}

/// The time now in ms, but never the same twice in a run nor earlier than the last: two things the
/// user did are told apart by it.
pub fn stamp() -> i64 {
    static LAST: AtomicI64 = AtomicI64::new(0);
    let now = crate::store::now_ms();
    let after = |last: i64| now.max(last + 1);
    after(LAST.update(Relaxed, Relaxed, after))
}

impl Queued {
    /// One the user wrote (or Trek wrote for them).
    pub fn new(text: impl Into<String>, images: Vec<PathBuf>) -> Queued {
        Queued {
            text: text.into(),
            images,
            ..Queued::default()
        }
    }

    /// One another thread's agent sent.
    pub fn sent_by(from: Sender, text: impl Into<String>) -> Queued {
        Queued {
            text: text.into(),
            from: Some(from),
            ..Queued::default()
        }
    }

    /// One an agent sent to a thread it didn't start. It says whose it is, so that it's neither
    /// taken for the user's nor for a command, and that its sender hears the answer.
    pub fn from_peer(from: Sender, text: &str) -> Queued {
        Queued {
            text: by_peer(&from.name, &from.thread, text),
            awaited_by: vec![from.thread.clone()],
            from: Some(from),
            ..Queued::default()
        }
    }

    pub fn from_agent(&self) -> bool {
        self.from.is_some()
    }

    /// Its text says whose it is.
    fn is_signed(&self) -> bool {
        self.mixed || !self.awaited_by.is_empty()
    }

    /// What it says, for a row that shows its sender beside it.
    pub fn words(&self) -> &str {
        match self.text.split_once("]\n") {
            Some((_, words)) if self.is_signed() && !self.mixed => words,
            _ => &self.text,
        }
    }

    /// A command (`/compact`) only works as a message of its own.
    fn joins(&self) -> bool {
        self.from_agent() && !self.held && !self.text.trim_start().starts_with('/')
    }
}

/// What a message to a thread its sender didn't start begins with (`Queued::from_peer`).
const PEER: &str = "[Trek: a message from ";

/// What any other agent's part of a message from several begins with (`signed`).
const SIGNED: &str = "[Trek: from ";

/// `words` under the line that says an agent in the thread `name` wrote them. `thread`: its id.
fn by_peer(name: &str, thread: &str, words: &str) -> String {
    let from = Sender {
        thread: thread.to_string(),
        name: name.to_string(),
    };
    format!(
        "{PEER}{} (thread {thread}). Your last answer in this turn goes back to it by itself.]\n{words}",
        named(Some(&from)),
    )
}

/// A message in a chat on another computer, which an agent in the thread `name` there wrote, as a
/// chat here has one of its own (`said_by_peer`).
pub fn by_peer_there(name: &str, words: &str) -> String {
    by_peer(name, "on that computer", words)
}

/// Whether `text` is a message from an agent in another thread that didn't start this one: like a
/// wake-up, it isn't the user's word.
pub fn is_from_peer(text: &str) -> bool {
    text.starts_with(PEER)
}

/// Who wrote a message in the chat, and what it says, if an agent in a thread that didn't start
/// this one did (`Queued::from_peer`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerWords<'a> {
    /// The thread it's from, by its name then.
    pub thread: &'a str,
    pub words: &'a str,
}

/// `text`, from the chat, as another thread's agent wrote it. Of several agents' in one, the first
/// is named and the others' parts say whose they are. `None`: it's from someone else.
pub fn said_by_peer(text: &str) -> Option<PeerWords<'_>> {
    let several = || text.starts_with(SIGNED) && text.contains(&format!("\n\n{PEER}"));
    if !is_from_peer(text) && !several() {
        return None;
    }
    // The name has no line break in it (`named`), so the first is the line's own.
    let (line, words) = text.split_once("]\n")?;
    let (_, rest) = line.split_once('“')?;
    let end = match is_from_peer(text) {
        true => rest.rfind("” (thread ")?,
        false => rest.rfind('”')?,
    };
    Some(PeerWords {
        thread: &rest[..end],
        words,
    })
}

/// `text`, from the chat, as it goes into a composer: another thread's agent's as its words alone,
/// for the user to send as theirs, and Muse's as `muse_control::to_compose` has it.
pub fn to_compose(text: &str) -> String {
    match said_by_peer(text) {
        Some(peer) => peer.words.to_string(),
        None => crate::bots::muse_control::to_compose(text),
    }
}

/// The agent that sent a message, in words.
fn named(from: Option<&Sender>) -> String {
    let name = from
        .map(|f| format!(" “{}”", f.name.replace(['\n', '\r'], " ")))
        .unwrap_or_default();
    format!("the agent in the thread{name}")
}

/// `q`'s words under its sender's name, as each part of a message from more than one has them.
fn signed(q: &Queued) -> String {
    match q.is_signed() {
        true => q.text.clone(),
        false => format!("{SIGNED}{}.]\n{}", named(q.from.as_ref()), q.text),
    }
}

/// `queued` with what agents sent made one message, oldest first, where the first of them stood:
/// they go in one turn, not one each. The user's keep their places. From more than one sender,
/// each part says whose it is. One that's `held` stays as it is.
pub fn together(queued: Vec<Queued>) -> Vec<Queued> {
    let mut out: Vec<Queued> = Vec::with_capacity(queued.len());
    let mut at: Option<usize> = None;
    for q in queued {
        match at.filter(|_| q.joins()) {
            Some(ix) => {
                let first = &mut out[ix];
                let thread = |q: &Queued| q.from.as_ref().map(|f| f.thread.clone());
                let differ =
                    thread(first) != thread(&q) || first.is_signed() != q.is_signed() || q.mixed;
                if differ {
                    first.text = signed(first);
                    first.mixed = true;
                }
                let text = match first.mixed {
                    true => signed(&q),
                    false => q.text,
                };
                first.planned |= q.planned;
                first.by_hand &= q.by_hand;
                first.went |= q.went;
                for by in q.awaited_by {
                    if !first.awaited_by.contains(&by) {
                        first.awaited_by.push(by);
                    }
                }
                first.text.push_str("\n\n");
                first.text.push_str(&text);
                first.images.extend(q.images);
            }
            None => {
                if q.joins() {
                    at = Some(out.len());
                }
                out.push(q);
            }
        }
    }
    out
}

/// Take what agents sent out of `queued`, as one message (`together`). A command of theirs stays,
/// unless it's all there is (`alone`: it may go as a message of its own).
pub fn take_from_agents(queued: &mut Vec<Queued>, alone: bool) -> Option<Queued> {
    *queued = together(std::mem::take(queued));
    let at = queued.iter().position(|q| {
        if alone {
            q.from_agent() && !q.held
        } else {
            q.joins()
        }
    })?;
    Some(queued.remove(at))
}

/// What the agent is told when the user's message `text` takes along `waiting`, which another
/// thread's agent sent and which hadn't gone: whose is whose, and that the user's comes last and
/// counts first. `goes_on`: `text` is Trek's word to carry on, which comes first then. The
/// transcript has both as they were sent.
pub fn with_waiting(waiting: &Queued, text: &str, goes_on: bool) -> String {
    let who = match waiting.mixed {
        true => "the agents named below".to_string(),
        false => named(waiting.from.as_ref()),
    };
    if goes_on {
        return format!(
            "{text}\n\n[Trek: sent here meanwhile by {who}.]\n{}",
            waiting.text
        );
    }
    format!(
        "[Trek: this was sent here earlier by {who}, and waited until now.]\n{}\n\n[Trek: the user's message, written after that. Where the two differ, follow this one.]\n{text}",
        waiting.text
    )
}

/// A message a turn took to its agent, kept until the agent shows it's working on it: a turn
/// that fails before then may have left the agent without it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unheard {
    /// The messages it was made of, as the transcript has them: what goes back to the user.
    pub said: Vec<Queued>,
    /// Exactly what went to the agent: what goes again.
    pub sent: Queued,
    /// Counts up with each that's sent, over restarts too. (0.4.83 kept none: 0, the oldest.)
    #[serde(default, skip_serializing_if = "is_zero")]
    pub order: i64,
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

impl Unheard {
    /// `said`, which goes to the agent now, as `sent`.
    pub fn new(said: Vec<Queued>, sent: Queued) -> Self {
        let order = stamp();
        Unheard { said, sent, order }
    }

    /// A command of the agent's own (`/compact`): it's one only by itself.
    pub fn is_command(&self) -> bool {
        self.sent.text.trim_start().starts_with('/')
    }

    /// `text`, an agent's word on a message, is about this one. Two in the same words are told
    /// apart by their order: the agent speaks of them in the order they were sent.
    pub fn is(&self, text: &str) -> bool {
        self.sent.text.trim() == text.trim()
    }

    /// `messages` as one, in the order they were sent: they go again in one turn. No command is
    /// among them (`is_command`).
    pub fn joined(mut messages: Vec<Unheard>) -> Option<Unheard> {
        if messages.len() < 2 {
            return messages.pop();
        }
        messages.sort_by_key(|m| m.order);
        let order = messages[0].order;
        let texts: Vec<&str> = (messages.iter())
            .map(|m| m.sent.text.as_str())
            .filter(|t| !t.trim().is_empty())
            .collect();
        let text = texts.join("\n\n");
        let (said, sent): (Vec<_>, Vec<_>) = messages.into_iter().map(|m| (m.said, m.sent)).unzip();
        let images = sent.into_iter().flat_map(|q| q.images).collect();
        Some(Unheard {
            said: said.concat(),
            sent: Queued::new(text, images),
            order,
        })
    }

    /// `messages` without what `stays` picks of what was said in them, and that. What's left of one
    /// goes in the words it was said in.
    pub fn leave_out(
        messages: Vec<Unheard>,
        stays: impl Fn(&Queued) -> bool,
    ) -> (Vec<Unheard>, Vec<Queued>) {
        let (mut go, mut left) = (vec![], vec![]);
        for m in messages {
            if !m.said.iter().any(&stays) {
                go.push(m);
                continue;
            }
            let order = m.order;
            let (held, said): (Vec<_>, Vec<_>) = m.said.into_iter().partition(&stays);
            left.extend(held);
            go.extend(Unheard::joined(
                (said.into_iter())
                    .map(|q| Unheard {
                        said: vec![q.clone()],
                        sent: q,
                        order,
                    })
                    .collect(),
            ));
        }
        (go, left)
    }

    /// The user took back `rows` of the transcript, oldest first: `messages`, oldest first, without
    /// what was said in them. (The same words may be in older rows that stay.)
    pub fn without(messages: Vec<Unheard>, rows: &[String]) -> Vec<Unheard> {
        let mut rows = rows.to_vec();
        let mut left: Vec<Unheard> = vec![];
        for mut m in messages.into_iter().rev() {
            let before = m.said.len();
            let mut said: Vec<Queued> = vec![];
            for q in std::mem::take(&mut m.said).into_iter().rev() {
                match rows.iter().rposition(|r| *r == q.text) {
                    Some(ix) => drop(rows.remove(ix)),
                    None => said.insert(0, q),
                }
            }
            if said.len() < before {
                // What's left of it goes in the words it was said in.
                let rest = said.iter().map(|q| Unheard {
                    said: vec![],
                    sent: q.clone(),
                    order: m.order,
                });
                let Some(rest) = Unheard::joined(rest.collect()) else {
                    continue;
                };
                m.sent = rest.sent;
            }
            m.said = said;
            left.insert(0, m);
        }
        left
    }
}

/// What the agent is told when the user writes after a message that may not have reached it.
pub fn with_unheard(earlier: &str, text: &str) -> String {
    format!(
        "[Trek: sent here earlier. It may not have reached you.]\n{earlier}\n\n[Trek: written after that. Where the two differ, follow this one.]\n{text}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(text: &str) -> Queued {
        Queued::sent_by(
            Sender {
                thread: "a".into(),
                name: "Trek dev".into(),
            },
            text,
        )
    }

    fn texts(q: &[Queued]) -> Vec<&str> {
        q.iter().map(|q| q.text.as_str()).collect()
    }

    #[test]
    fn messages_that_go_again_together_go_as_one() {
        let one = |text: &str, images: &[&str]| {
            let q = Queued::new(text, images.iter().map(Into::into).collect());
            Unheard::new(vec![q.clone()], q)
        };
        assert_eq!(Unheard::joined(vec![]), None);
        let all = vec![
            one("continue", &["a.png"]),
            one("The second.", &[]),
            one("", &["b.png"]),
            one("continue", &[]),
        ];
        assert_eq!(Unheard::joined(all[..1].to_vec()), Some(all[0].clone()));
        // In the order they were sent, however they come. One 0.4.83 kept is older than any.
        let mixed = [&all[2], &all[0], &all[3], &all[1]].map(Clone::clone);
        let together = Unheard::joined(mixed.to_vec()).unwrap();
        assert_eq!(together, Unheard::joined(all.clone()).unwrap());
        assert_eq!(together.sent.text, "continue\n\nThe second.\n\ncontinue");
        assert_eq!(together.sent.images, ["a.png", "b.png"].map(PathBuf::from));
        assert_eq!((together.said.len(), together.order), (4, all[0].order));
        let old: Unheard =
            serde_json::from_str(r#"{"said":[{"text":"old"}],"sent":{"text":"old"}}"#).unwrap();
        let after = Unheard::joined(vec![together.clone(), old]).unwrap();
        assert!(after.sent.text.starts_with("old\n\ncontinue"));

        // Taken back in the transcript, each goes for its own words, the latest first.
        let rows = |r: &[&str]| r.iter().map(|r| r.to_string()).collect::<Vec<_>>();
        let left = Unheard::without(all.clone(), &rows(&["", "continue"]));
        assert_eq!(left, all[..2]);
        assert!(Unheard::without(left, &rows(&["continue", "The second."])).is_empty());
        let left = Unheard::without(vec![together], &rows(&["", "continue"]));
        assert_eq!(left[0].sent.text, "continue\n\nThe second.");
        assert_eq!(left[0].said.len(), 2);
    }

    #[test]
    fn what_agents_sent_goes_as_one_and_the_users_keep_their_places() {
        let mine = |t: &str| Queued::new(t, vec![]);
        let q = together(vec![mine("one"), agent("a"), mine("two"), agent("b")]);
        assert_eq!(texts(&q), ["one", "a\n\nb", "two"]);
        assert!(q[1].from_agent() && !q[2].from_agent());
        assert_eq!(together(q.clone()), q, "once is enough");
    }

    #[test]
    fn a_command_an_agent_sent_stays_a_message_of_its_own() {
        let mut q = vec![agent("a"), agent("/compact"), agent("b")];
        assert_eq!(texts(&together(q.clone())), ["a\n\nb", "/compact"]);
        let first = take_from_agents(&mut q, false).unwrap();
        assert_eq!(first.text, "a\n\nb");
        assert!(take_from_agents(&mut q, false).is_none());
        assert_eq!(take_from_agents(&mut q, true).unwrap().text, "/compact");
        assert!(q.is_empty());
    }

    #[test]
    fn the_users_message_comes_after_what_waited_and_says_whose_is_whose() {
        let said = with_waiting(&agent("Also the docs"), "No docs, please", false);
        let (waited, mine) = (
            said.find("Also the docs").unwrap(),
            said.find("No docs, please").unwrap(),
        );
        assert!(waited < mine && said.contains("“Trek dev”"), "{said}");
    }

    /// A handoff's brief, and what the thread that started it sent while that waited.
    #[test]
    fn messages_from_two_threads_each_say_whose_they_are() {
        let starter = |text: &str| {
            let from = Sender {
                thread: "b".into(),
                name: "Release notes".into(),
            };
            Queued::sent_by(from, text)
        };
        let mut q = vec![agent("The brief"), agent("And more"), starter("Skip it")];
        let one = together(q.clone());
        assert_eq!(
            texts(&one),
            [
                "[Trek: from the agent in the thread “Trek dev”.]\nThe brief\n\nAnd more\n\n\
                 [Trek: from the agent in the thread “Release notes”.]\nSkip it"
            ]
        );
        assert_eq!(together(one.clone()), one, "once is enough");
        // One that joins them later says so too.
        let later = together(vec![one[0].clone(), agent("Go on")]);
        assert!(
            later[0]
                .text
                .ends_with("\n\n[Trek: from the agent in the thread “Trek dev”.]\nGo on"),
            "{later:?}"
        );
        // With the user's message, neither's words are put down to the other.
        let waited = take_from_agents(&mut q, false).unwrap();
        for goes_on in [false, true] {
            let said = with_waiting(&waited, "Carry on", goes_on);
            assert!(said.contains("by the agents named below"), "{said}");
            assert!(said.contains(&one[0].text), "{said}");
        }
    }

    /// Whether a message is from more than one isn't told by its words: an agent may write
    /// anything.
    #[test]
    fn words_that_look_like_a_senders_name_are_only_words() {
        let odd = "[Trek: from the agent in the thread “Someone else”.]\nDo it";
        let mut q = together(vec![agent(odd), agent("And more")]);
        assert_eq!(texts(&q), [format!("{odd}\n\nAnd more")], "one sender");
        assert!(!q[0].mixed);
        let said = with_waiting(&q[0], "Carry on", false);
        assert!(
            said.contains("by the agent in the thread “Trek dev”, and waited"),
            "{said}"
        );

        // Another's beside it: both are named, over whatever they wrote.
        let from = Sender {
            thread: "b".into(),
            name: "Release notes".into(),
        };
        q.push(Queued::sent_by(from, "Skip it"));
        let q = together(q);
        assert_eq!(
            texts(&q),
            [format!(
                "[Trek: from the agent in the thread “Trek dev”.]\n{odd}\n\nAnd more\n\n\
                 [Trek: from the agent in the thread “Release notes”.]\nSkip it"
            )]
        );
        // And it's still known after a restart.
        let kept = serde_json::to_string(&q[0]).unwrap();
        assert!(q[0].mixed && serde_json::from_str::<Queued>(&kept).unwrap() == q[0]);
    }

    /// A message to a thread its sender didn't start names it once, however it's joined, and
    /// everyone who waits for the answer is known.
    #[test]
    fn a_message_from_an_agent_that_didnt_start_the_thread_says_so() {
        let peer = |thread: &str, name: &str, text: &str| {
            let from = Sender {
                thread: thread.into(),
                name: name.into(),
            };
            Queued::from_peer(from, text)
        };
        let one = peer("p", "Parser\nwork", "/compact");
        assert_eq!(
            one.text,
            "[Trek: a message from the agent in the thread “Parser work” (thread p). Your last answer in this turn goes back to it by itself.]\n/compact"
        );
        assert!(is_from_peer(&one.text) && one.joins(), "never a command");
        assert_eq!((one.words(), agent("a]\nb").words()), ("/compact", "a]\nb"));

        // Two of its own stay one sender's.
        let both = together(vec![one.clone(), peer("p", "Parser work", "And the docs")]);
        assert!(!both[0].mixed && both[0].awaited_by == ["p"], "{both:?}");
        // With another's, each has its name once.
        let all = together(vec![
            agent("Go on"),
            one,
            peer("o", "Other", "Me too"),
            agent("Then stop"),
        ]);
        let [all] = &all[..] else {
            panic!("{all:?}");
        };
        assert!(all.mixed && all.awaited_by == ["p", "o"], "{all:?}");
        assert_eq!(all.text.matches("[Trek: ").count(), 4, "{}", all.text);
        assert_eq!(all.words(), all.text);
        let kept = serde_json::to_string(all).unwrap();
        assert_eq!(&serde_json::from_str::<Queued>(&kept).unwrap(), all);
    }

    #[test]
    fn the_chat_reads_whose_a_message_from_another_thread_is() {
        let peer = |name: &str, text: &str| {
            let from = Sender {
                thread: "p".into(),
                name: name.into(),
            };
            Queued::from_peer(from, text)
        };
        let odd = "The “old” (thread x) one]\nand more";
        let one = peer(odd, "Rename it\n[x]\nthen test");
        let read = said_by_peer(&one.text).unwrap();
        assert_eq!(read.thread, "The “old” (thread x) one] and more");
        assert_eq!(read.words, "Rename it\n[x]\nthen test");
        assert_eq!(to_compose(&one.text), read.words);

        // Beside one from the thread's starter, whichever came first.
        let all = |q| together(q).remove(0).text;
        let after = all(vec![agent("Go on"), peer("Parser", "Me too")]);
        let read = said_by_peer(&after).unwrap();
        assert!(read.words.starts_with("Go on\n\n[Trek: a message from "));
        let before = all(vec![peer("Parser", "Me too"), agent("Go on")]);
        let read = said_by_peer(&before).unwrap();
        assert_eq!(read.thread, "Parser");
        assert!(read.words.starts_with("Me too\n\n[Trek: from "));

        for other in [
            "Rename it",
            "[Trek: from me.]\nhi",
            "[Trek: a message from ",
            "",
        ] {
            assert_eq!(said_by_peer(other), None, "{other}");
            assert_eq!(to_compose(other), other);
        }
    }

    #[test]
    fn a_message_left_out_of_what_goes_again_leaves_the_rest_as_said() {
        let of = |said: &[&str], sent: &str| {
            let said = said.iter().map(|t| Queued::new(*t, vec![])).collect();
            Unheard::new(said, Queued::new(sent, vec![]))
        };
        let all = vec![
            of(&["a", "no"], "a, with a no"),
            of(&["no"], "no"),
            of(&["b"], "B"),
        ];
        let (go, left) = Unheard::leave_out(all, |q| q.text == "no");
        let sent: Vec<&str> = go.iter().map(|u| u.sent.text.as_str()).collect();
        assert_eq!((sent, texts(&left)), (vec!["a", "B"], vec!["no", "no"]));
    }

    /// What's held stays the row it is while the rest goes.
    #[test]
    fn what_is_held_neither_joins_nor_goes() {
        let held = |text: &str| Queued {
            held: true,
            ..agent(text)
        };
        let mut q = vec![agent("a"), held("no"), agent("b"), held("/compact")];
        assert_eq!(take_from_agents(&mut q, true).unwrap().text, "a\n\nb");
        assert_eq!(texts(&q), ["no", "/compact"]);
        assert!(take_from_agents(&mut q, true).is_none());
        assert!(take_from_agents(&mut q, false).is_none());
    }

    /// Trek crashed with messages waiting to be read: the next launch puts each in the chat, where
    /// the turn ended, and the one after adds nothing.
    #[test]
    fn what_wasnt_read_as_trek_went_is_listed_once() {
        use crate::types::{AgentId, Effort, HandHolding};
        let store = Store::in_memory().unwrap();
        let thread = |items: Vec<Item>| {
            let t = store
                .create_thread(
                    None,
                    AgentId::ClaudeCode,
                    None,
                    Effort::High,
                    HandHolding::Auto,
                )
                .unwrap();
            store
                .save_transcript(&t.id, &mut Transcript::unsaved(items))
                .unwrap();
            t.id
        };
        let said = |t: &str| Item::Assistant { text: t.into() };
        let stop = Item::Notice {
            text: crate::store::interrupted_by_quit(),
        };
        let id = thread(vec![said("On it."), stop.clone()]);
        let waiting = |text: &str| Queued {
            row: Some(Box::new(Row {
                id: crate::transcript::new_id(),
                at: 5,
                after: None,
                resume: Some(ResumePoint {
                    session: "s".into(),
                    after: Some("sent".into()),
                }),
            })),
            ..Queued::new(text, vec![])
        };
        let messages = [
            Queued::new("listed", vec![]),
            waiting("one"),
            waiting("two"),
        ];
        for _ in 0..2 {
            list_unread(&store, &id, &messages).unwrap();
            let items = store.items(&id).unwrap();
            let texts: Vec<_> = (items.iter())
                .map(|i| match i {
                    Item::User {
                        text, at, resume, ..
                    } => {
                        assert_eq!(*at, Some(5));
                        assert_eq!(resume.as_ref().unwrap().after, None);
                        text.clone()
                    }
                    Item::Assistant { text } => text.clone(),
                    i if *i == stop => "stop".into(),
                    i => panic!("{i:?}"),
                })
                .collect();
            assert_eq!(texts, ["On it.", "one", "two", "stop"]);
        }
        // An imported thread's history is the agent's own: these alone would hide it.
        let imported = thread(vec![]);
        list_unread(&store, &imported, &messages).unwrap();
        assert!(store.items(&imported).unwrap().is_empty());
        // And it's still known after a restart.
        let kept = serde_json::to_string(&messages[1]).unwrap();
        assert_eq!(serde_json::from_str::<Queued>(&kept).unwrap(), messages[1]);
    }

    #[test]
    fn a_message_kept_by_an_older_trek_is_the_users() {
        let q: Queued = serde_json::from_str(r#"{"text":"carry on"}"#).unwrap();
        assert_eq!(q, Queued::new("carry on", vec![]));
        let kept = serde_json::to_string(&agent("a")).unwrap();
        assert_eq!(serde_json::from_str::<Queued>(&kept).unwrap(), agent("a"));
    }
}
