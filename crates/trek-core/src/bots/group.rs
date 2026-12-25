//! Group chats: up to [`MOST_BOTS`] of Trek's own bots in one chat with the user.
//!
//! The user addresses a bot with `@Name`. With no `@`, the message goes to the group's lead (a
//! bot marked lead), which splits a bigger request into parts, each on a line of its own as
//! `@Name what to do`. Trek passes each part on and, when every bot it handed work to has
//! answered, brings the lead their answers to report back. Any bot may hand work on the same
//! way. Everything said between bots is a line in the group, so the user sees it.
//!
//! Each bot's work in a group is one ordinary Trek thread of its own (approvals, Needs you and
//! phone alerts as any thread), so only Trek's bots join groups: another platform's bot's words
//! are untrusted text, never handed to an agent.
//!
//! Guardrails, all said in the group when they hold something back:
//! - a hand-off is at most [`HOP_LIMIT`] bots deep;
//! - a bot is never handed work by one it handed work to, nor itself (no loops);
//! - a lead's report ends its round: what it says then isn't passed on;
//! - one request of the user's leads to at most [`MOST_HANDOFFS`] hand-offs in all.
//!
//! This module is the rules and the record (`bots/groups.json`); the app sends and reads the
//! threads (`crate::workspace::bots_group` in trek-app).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The most bots in one group.
pub const MOST_BOTS: usize = 12;
/// How many bots deep a hand-off may go: the user's bot hands to a second, it to a third…
pub const HOP_LIMIT: u8 = 3;
/// The most hand-offs one request of the user's leads to.
pub const MOST_HANDOFFS: u8 = 16;
/// The most lines kept in one group; older ones go first.
const KEEP_LINES: usize = 1000;

/// Who said a line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", tag = "kind", content = "id")]
pub enum Speaker {
    You,
    /// A member, by its bot id.
    Bot(String),
    /// Trek itself: what a guardrail held back, a bot that couldn't answer.
    Trek,
}

/// One line in a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub id: String,
    pub at: i64,
    pub from: Speaker,
    pub text: String,
    /// The bots it was passed to, by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to: Vec<String>,
    /// The line this answers (a bot's answer to what it was handed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<String>,
    /// The thread the answer came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<String>,
    /// A lead's report: the end of a round.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub report: bool,
}

/// Work handed to one bot, waiting its turn or under way in its thread.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Out {
    pub bot: String,
    /// The line it answers.
    pub line: String,
    /// What it's sent, in words for the bot.
    pub text: String,
    /// How many bots deep (0: from the user).
    pub hop: u8,
    /// The bots it came through, first to last, for the loop guard.
    #[serde(default)]
    pub chain: Vec<String>,
    /// The user's line it all started from.
    pub request: String,
    /// It asks a lead to report back: what it says ends the round.
    #[serde(default)]
    pub report: bool,
    /// Sent to its thread (else waiting for the bot's thread to be free).
    #[serde(default)]
    pub sent: bool,
}

/// A bot waiting on the bots it handed work to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    pub owner: String,
    /// The owner's line that handed the work out.
    pub line: String,
    pub hop: u8,
    #[serde(default)]
    pub chain: Vec<String>,
    pub request: String,
    /// Still to answer, by bot id.
    pub waiting: Vec<String>,
    /// Answers in, as (bot id, text).
    #[serde(default)]
    pub answers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    /// Its bots, by id, in the order they joined.
    pub members: Vec<String>,
    /// The member a message without `@` goes to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<String>,
    pub created: i64,
    #[serde(default)]
    pub lines: Vec<Line>,
    /// Each member's thread in this group, by bot id.
    #[serde(default)]
    pub threads: BTreeMap<String, String>,
    #[serde(default)]
    pub outs: Vec<Out>,
    #[serde(default)]
    pub rounds: Vec<Round>,
    /// Hand-offs so far, by the user's line they came from.
    #[serde(default)]
    pub handoffs: BTreeMap<String, u8>,
    /// When the user last looked at it, in ms.
    #[serde(default)]
    pub seen: i64,
}

/// A member as the rules need it: its id and name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    pub id: String,
    pub name: String,
    pub role: String,
}

/// Why a group can't be made as asked.
pub fn check_members(members: &[String], lead: Option<&str>) -> Result<(), String> {
    if members.len() < 2 {
        return Err("Pick at least two bots.".into());
    }
    if members.len() > MOST_BOTS {
        return Err(format!("A group has at most {MOST_BOTS} bots."));
    }
    if let Some(l) = lead
        && !members.iter().any(|m| m == l)
    {
        return Err("The lead has to be one of the group's bots.".into());
    }
    Ok(())
}

impl Group {
    pub fn new(name: &str, members: Vec<String>, lead: Option<String>) -> Result<Group, String> {
        let mut seen = std::collections::HashSet::new();
        let members: Vec<String> = members
            .into_iter()
            .filter(|m| seen.insert(m.clone()))
            .collect();
        check_members(&members, lead.as_deref())?;
        let name = name.trim();
        Ok(Group {
            id: uuid::Uuid::new_v4().simple().to_string(),
            name: if name.is_empty() {
                "Group".into()
            } else {
                name.to_string()
            },
            members,
            lead,
            created: crate::store::now_ms(),
            lines: vec![],
            threads: BTreeMap::new(),
            outs: vec![],
            rounds: vec![],
            handoffs: BTreeMap::new(),
            seen: 0,
        })
    }

    /// Lines newer than the user last looked, not theirs.
    pub fn unread(&self) -> usize {
        self.lines
            .iter()
            .filter(|l| l.from != Speaker::You && l.at > self.seen)
            .count()
    }

    pub fn newest(&self) -> Option<&Line> {
        self.lines.iter().max_by_key(|l| l.at)
    }

    /// Whether `bot` has work handed to it not yet answered.
    pub fn busy(&self, bot: &str) -> bool {
        self.outs.iter().any(|o| o.bot == bot)
    }

    fn push(&mut self, line: Line) {
        self.lines.push(line);
        if self.lines.len() > KEEP_LINES {
            let extra = self.lines.len() - KEEP_LINES;
            self.lines.drain(..extra);
        }
    }

    fn line(from: Speaker, text: String) -> Line {
        Line {
            id: uuid::Uuid::new_v4().simple().to_string(),
            at: crate::store::now_ms(),
            from,
            text,
            to: vec![],
            answers: None,
            thread: None,
            report: false,
        }
    }

    fn note(&mut self, text: String) {
        let line = Group::line(Speaker::Trek, text);
        self.push(line);
    }

    fn name_of<'a>(members: &'a [Member], id: &str) -> &'a str {
        members
            .iter()
            .find(|m| m.id == id)
            .map_or("a bot", |m| m.name.as_str())
    }

    /// The user said `text`: it goes to the bots it names with `@`, else to the lead.
    pub fn say(&mut self, text: &str, members: &[Member]) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let mut line = Group::line(Speaker::You, text.to_string());
        let mut to = mentions(text, &self.in_group(members));
        if to.is_empty() {
            to = match (&self.lead, self.members.as_slice()) {
                (Some(l), _) if self.members.contains(l) => vec![l.clone()],
                (_, [only]) => vec![only.clone()],
                _ => vec![],
            };
        }
        line.to = to.clone();
        let id = line.id.clone();
        self.push(line);
        if to.is_empty() {
            self.note(
                "No bot was named, and the group has no lead: write @ and a bot's name.".into(),
            );
            return;
        }
        for bot in to {
            let words = intro_for_you(text);
            self.outs.push(Out {
                bot,
                line: id.clone(),
                text: words,
                hop: 0,
                chain: vec![],
                request: id.clone(),
                report: false,
                sent: false,
            });
        }
    }

    /// The members that are in this group, as given.
    fn in_group(&self, members: &[Member]) -> Vec<Member> {
        members
            .iter()
            .filter(|m| self.members.contains(&m.id))
            .cloned()
            .collect()
    }

    /// The next piece of work to send to each bot whose thread is free: marked sent here.
    pub fn take_ready(&mut self) -> Vec<Out> {
        let mut out = vec![];
        let mut taken: Vec<String> = self
            .outs
            .iter()
            .filter(|o| o.sent)
            .map(|o| o.bot.clone())
            .collect();
        for o in self.outs.iter_mut() {
            if !o.sent && !taken.contains(&o.bot) {
                o.sent = true;
                taken.push(o.bot.clone());
                out.push(o.clone());
            }
        }
        out
    }

    /// `bot` answered the work it was sent, in `thread`: its answer becomes a line, the bots it
    /// names get their parts (within the guardrails), and a round it finishes goes back to its
    /// owner.
    pub fn answered(&mut self, bot: &str, thread: &str, answer: &str, members: &[Member]) {
        let Some(i) = self.outs.iter().position(|o| o.bot == bot && o.sent) else {
            return;
        };
        let out = self.outs.remove(i);
        let members = self.in_group(members);
        let answer = answer.trim();
        let mut line = Group::line(Speaker::Bot(bot.to_string()), answer.to_string());
        line.answers = Some(out.line.clone());
        line.thread = Some(thread.to_string());
        line.report = out.report;
        let line_id = line.id.clone();
        // Who it hands work to, and what's held back.
        let named: Vec<String> = mentions(answer, &members)
            .into_iter()
            .filter(|m| m != bot)
            .collect();
        let mut handed = vec![];
        let mut held: Vec<String> = vec![];
        let hop = out.hop + 1;
        let mut chain = out.chain.clone();
        chain.push(bot.to_string());
        for to in named {
            let who = Group::name_of(&members, &to).to_string();
            let count = self.handoffs.get(&out.request).copied().unwrap_or(0);
            if out.report {
                held.push(format!(
                    "Not passed to {who}: a report ends its round. Ask again to start another."
                ));
            } else if chain.contains(&to) {
                held.push(format!(
                    "Not passed to {who}: it handed this work on, so it would go round in a loop."
                ));
            } else if hop > HOP_LIMIT {
                held.push(format!(
                    "Not passed to {who}: hand-offs go at most {HOP_LIMIT} bots deep."
                ));
            } else if count >= MOST_HANDOFFS {
                held.push(format!(
                    "Not passed to {who}: one request is handed on at most {MOST_HANDOFFS} times."
                ));
            } else {
                *self.handoffs.entry(out.request.clone()).or_default() += 1;
                handed.push(to);
            }
        }
        line.to = handed.clone();
        if answer.is_empty() {
            line.text = "(no answer)".into();
        }
        self.push(line);
        for h in held {
            self.note(h);
        }
        let from = Group::name_of(&members, bot).to_string();
        if !handed.is_empty() {
            for to in &handed {
                let mine = Group::name_of(&members, to).to_string();
                self.outs.push(Out {
                    bot: to.clone(),
                    line: line_id.clone(),
                    text: intro_handed(&from, &mine, answer),
                    hop,
                    chain: chain.clone(),
                    request: out.request.clone(),
                    report: false,
                    sent: false,
                });
            }
            self.rounds.push(Round {
                owner: bot.to_string(),
                line: line_id.clone(),
                hop: out.hop,
                chain: out.chain.clone(),
                request: out.request.clone(),
                waiting: handed,
                answers: vec![],
            });
        }
        self.close_round(&out.line, bot, answer, &members);
    }

    /// `bot` couldn't answer (its thread failed or was stopped): said in the group, and a round
    /// waiting on it goes on without it.
    pub fn failed(&mut self, bot: &str, why: &str, members: &[Member]) {
        let Some(i) = self.outs.iter().position(|o| o.bot == bot && o.sent) else {
            return;
        };
        let out = self.outs.remove(i);
        let members = self.in_group(members);
        let who = Group::name_of(&members, bot).to_string();
        self.note(format!("{who} didn't answer: {}", why.trim()));
        self.close_round(&out.line, bot, "(didn't answer)", &members);
    }

    /// An answer to `line` from `bot` is in: when it was the last a round waited on, its owner
    /// is asked to report back.
    fn close_round(&mut self, line: &str, bot: &str, answer: &str, members: &[Member]) {
        let Some(r) = self
            .rounds
            .iter_mut()
            .find(|r| r.line == line && r.waiting.iter().any(|w| w == bot))
        else {
            return;
        };
        r.waiting.retain(|w| w != bot);
        r.answers.push((bot.to_string(), answer.to_string()));
        if !r.waiting.is_empty() {
            return;
        }
        let r = r.clone();
        self.rounds.retain(|x| x.line != r.line);
        if !self.members.contains(&r.owner) {
            return;
        }
        let answers: Vec<(String, String)> = r
            .answers
            .iter()
            .map(|(b, t)| (Group::name_of(members, b).to_string(), t.clone()))
            .collect();
        self.outs.push(Out {
            bot: r.owner.clone(),
            line: r.line.clone(),
            text: intro_report(&answers),
            hop: r.hop,
            chain: r.chain,
            request: r.request,
            report: true,
            sent: false,
        });
    }

    /// A member leaves (or its bot was removed): its work and its rounds go.
    pub fn drop_member(&mut self, bot: &str) {
        self.members.retain(|m| m != bot);
        self.outs.retain(|o| o.bot != bot);
        self.threads.remove(bot);
        if self.lead.as_deref() == Some(bot) {
            self.lead = None;
        }
        for r in self.rounds.iter_mut() {
            r.waiting.retain(|w| w != bot);
        }
    }
}

/// What a bot is told about the group it's in, before its first piece of work there.
pub fn intro(group: &Group, me: &str, members: &[Member]) -> String {
    let others: Vec<String> = members
        .iter()
        .filter(|m| m.id != me && group.members.contains(&m.id))
        .map(|m| match m.role.trim() {
            "" => m.name.clone(),
            r => format!("{} ({r})", m.name),
        })
        .collect();
    let mut out = format!(
        "You're in a group chat in Trek called \"{}\", with the user and these bots: {}.",
        group.name,
        others.join(", ")
    );
    let lead = group
        .lead
        .as_deref()
        .and_then(|l| members.iter().find(|m| m.id == l));
    match lead {
        Some(l) if l.id == me => out.push_str(
            "\n\nYou're the group's lead. When a request is bigger than one task, split it: \
             write each part on a line of its own as \"@Name what to do\". Trek passes each part \
             on and brings you the answers; then report back to the user in a few lines.",
        ),
        Some(l) => {
            out.push_str(&format!("\n\nThe lead is {}.", l.name));
            out.push_str(HAND_ON);
        }
        None => out.push_str(HAND_ON),
    }
    out.push_str(
        "\n\nWrite @ before a bot's name only to hand it work. Your answer is shown in the group.",
    );
    out
}

const HAND_ON: &str = "\n\nTo hand part of your work to another bot, write \"@Name what to do\" \
                       on a line of its own; Trek brings you its answer.";

fn intro_for_you(text: &str) -> String {
    format!("The user wrote in the group:\n\n{text}")
}

fn intro_handed(from: &str, me: &str, text: &str) -> String {
    format!(
        "{from} handed you part of its work in the group. Your part is what follows @{me}:\n\n{text}"
    )
}

fn intro_report(answers: &[(String, String)]) -> String {
    let mut out = String::from("The bots you handed work to answered:\n");
    for (who, text) in answers {
        out.push_str(&format!("\n{who}:\n{}\n", text.trim()));
    }
    out.push_str("\nReport back to the user in a few lines.");
    out
}

/// The members `text` names with `@`, in the order named, each once. A name matches whole, in
/// any case, at the start or after a space or punctuation (so an email address names no one);
/// the longest name wins ("@Trek Helper" over "@Trek").
pub fn mentions(text: &str, members: &[Member]) -> Vec<String> {
    let mut sorted: Vec<&Member> = members
        .iter()
        .filter(|m| !m.name.trim().is_empty())
        .collect();
    sorted.sort_by_key(|m| std::cmp::Reverse(m.name.chars().count()));
    let lower = text.to_lowercase();
    let mut out: Vec<String> = vec![];
    let mut prev: Option<char> = None;
    for (i, c) in lower.char_indices() {
        let starts = c == '@' && prev.is_none_or(|p| !p.is_alphanumeric() && p != '@');
        prev = Some(c);
        if !starts {
            continue;
        }
        let rest = &lower[i + 1..];
        for m in &sorted {
            let name = m.name.trim().to_lowercase();
            if let Some(after) = rest.strip_prefix(name.as_str())
                && after.chars().next().is_none_or(|n| !n.is_alphanumeric())
            {
                if !out.contains(&m.id) {
                    out.push(m.id.clone());
                }
                break;
            }
        }
    }
    out
}

/// The `@word` being typed at the end of `text`, if any: what the composer suggests names for.
pub fn typing_mention(text: &str) -> Option<&str> {
    let at = text.rfind('@')?;
    let before = text[..at].chars().next_back();
    if before.is_some_and(|p| p.is_alphanumeric()) {
        return None;
    }
    let word = &text[at + 1..];
    // A name has at most one space in it as typed so far, and no line break.
    (!word.contains('\n') && word.matches(' ').count() <= 1 && word.len() <= 32).then_some(word)
}

// ---------- on disk ----------

fn path() -> std::path::PathBuf {
    super::store::dir().join("groups.json")
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    groups: Vec<Group>,
}

/// Every group. Where one can't be read, the others are here all the same, and the file as it was
/// is kept beside this one (`unread_file`).
pub fn load() -> Vec<Group> {
    load_from(&path())
}

fn load_from(path: &std::path::Path) -> Vec<Group> {
    crate::unread_file::read_list(path, Some("groups"), super::store::YOURS)
}

pub fn save(groups: &[Group]) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(&File {
        groups: groups.to_vec(),
    })?;
    let p = path();
    crate::unread_file::may_save(&p)?;
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(id: &str, name: &str) -> Member {
        Member {
            id: id.into(),
            name: name.into(),
            role: String::new(),
        }
    }

    fn crew() -> Vec<Member> {
        vec![
            m("lead", "Maple"),
            m("q", "Quill"),
            m("w", "Wren"),
            m("h", "Trek Helper"),
            m("t", "Trek"),
        ]
    }

    fn group() -> Group {
        Group::new(
            "Launch",
            vec![
                "lead".into(),
                "q".into(),
                "w".into(),
                "h".into(),
                "t".into(),
            ],
            Some("lead".into()),
        )
        .unwrap()
    }

    /// Send what's ready and answer it as each bot would.
    fn run(g: &mut Group, answers: &dyn Fn(&str, &Out) -> String) -> Vec<String> {
        let mut order = vec![];
        for _ in 0..50 {
            let ready = g.take_ready();
            if ready.is_empty() {
                break;
            }
            for o in ready {
                order.push(o.bot.clone());
                let a = answers(&o.bot, &o);
                g.answered(&o.bot, &format!("t-{}", o.bot), &a, &crew());
            }
        }
        order
    }

    #[test]
    fn one_damaged_group_leaves_the_others_and_the_file_as_it_was_is_kept() {
        let dir = std::env::temp_dir().join(format!("trek-groups-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, kept) = (dir.join("groups.json"), dir.join("groups.unread.json"));
        let kept_too = dir.join("groups.unread-2.json");
        let groups = vec![group(), group(), group()];
        let mut file = serde_json::to_value(File {
            groups: groups.clone(),
        })
        .unwrap();
        std::fs::write(&path, file.to_string()).unwrap();
        assert_eq!(load_from(&path), groups);
        assert!(!kept.exists(), "all of it was read");

        file["groups"][1]["members"] = serde_json::json!("not a list");
        std::fs::write(&path, file.to_string()).unwrap();
        assert_eq!(
            load_from(&path),
            [groups[0].clone(), groups[2].clone()],
            "the damaged one alone is left out"
        );
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), file.to_string());

        // Nothing of it reads: no groups, and it is kept too.
        std::fs::write(&path, "{\"groups\": [").unwrap();
        assert!(load_from(&path).is_empty());
        assert_eq!(
            std::fs::read_to_string(&kept_too).unwrap(),
            "{\"groups\": ["
        );
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), file.to_string());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_mention_names_a_member_whole_in_any_case_and_the_longest_wins() {
        let c = crew();
        assert_eq!(mentions("@quill and @WREN, please", &c), ["q", "w"]);
        assert_eq!(mentions("ask @Trek Helper", &c), ["h"]);
        assert_eq!(mentions("ask @Trek", &c), ["t"]);
        assert_eq!(mentions("@Quill @quill", &c), ["q"]);
        // An address, a longer word, or a name never said.
        assert!(mentions("mail me@quill.dev", &c).is_empty());
        assert!(mentions("@Quillish", &c).is_empty());
        assert!(mentions("@Juniper", &c).is_empty());
        assert_eq!(mentions("(@Wren)", &c), ["w"]);
    }

    #[test]
    fn the_word_being_typed_after_an_at_is_suggested_for() {
        assert_eq!(typing_mention("hey @Qu"), Some("Qu"));
        assert_eq!(typing_mention("@"), Some(""));
        assert_eq!(typing_mention("me@x"), None);
        assert_eq!(typing_mention("@Quill do it\nand"), None);
        assert_eq!(typing_mention("no at"), None);
    }

    #[test]
    fn a_group_has_two_to_twelve_bots_and_its_lead_is_one_of_them() {
        assert!(Group::new("x", vec!["a".into()], None).is_err());
        let many: Vec<String> = (0..13).map(|i| i.to_string()).collect();
        assert!(Group::new("x", many.clone(), None).is_err());
        assert!(Group::new("x", many[..12].to_vec(), None).is_ok());
        assert!(Group::new("x", vec!["a".into(), "b".into()], Some("c".into())).is_err());
        // The same bot twice is one member.
        assert!(Group::new("x", vec!["a".into(), "a".into()], None).is_err());
    }

    #[test]
    fn a_message_goes_to_the_bots_named_else_to_the_lead() {
        let mut g = group();
        g.say("@Quill draft the notes", &crew());
        assert_eq!(g.lines[0].to, ["q"]);
        g.say("Get the launch ready", &crew());
        assert_eq!(g.lines[1].to, ["lead"]);
        let mut leaderless = Group::new("x", vec!["q".into(), "w".into()], None).unwrap();
        leaderless.say("anyone?", &crew());
        assert!(leaderless.outs.is_empty());
        assert_eq!(leaderless.lines.last().unwrap().from, Speaker::Trek);
    }

    #[test]
    fn the_lead_splits_the_work_and_reports_back_once_everyone_answered() {
        let mut g = group();
        g.say("Get the launch notes ready", &crew());
        let order = run(&mut g, &|bot, o| match (bot, o.report) {
            ("lead", false) => "@Quill draft the notes.\n@Wren check the claims.".into(),
            ("lead", true) => {
                assert!(o.text.contains("Quill:\nDrafted.") && o.text.contains("Wren:\nChecked."));
                "Notes drafted and checked.".into()
            }
            ("q", _) => {
                assert!(o.text.contains("Your part is what follows @Quill"));
                "Drafted.".into()
            }
            ("w", _) => "Checked.".into(),
            _ => panic!("{bot} wasn't asked"),
        });
        assert_eq!(order, ["lead", "q", "w", "lead"]);
        let said: Vec<&str> = g.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(said.last(), Some(&"Notes drafted and checked."));
        assert!(g.lines.last().unwrap().report);
        // What the lead handed out is a line the user sees, with whom it went to.
        assert_eq!(g.lines[1].to, ["q", "w"]);
        assert!(g.outs.is_empty() && g.rounds.is_empty());
    }

    #[test]
    fn bots_never_hand_work_back_round_in_a_loop() {
        let mut g = group();
        g.say("@Quill start", &crew());
        run(&mut g, &|bot, _| match bot {
            "q" => "@Wren your turn".into(),
            "w" => "@Quill back to you".into(),
            _ => "ok".into(),
        });
        assert!(
            g.lines
                .iter()
                .any(|l| l.from == Speaker::Trek && l.text.contains("loop"))
        );
        // Quill got its first task and the report from Wren, never Wren's hand-back.
        assert!(g.outs.is_empty());
    }

    #[test]
    fn a_hand_off_goes_at_most_three_bots_deep() {
        let mut g = group();
        g.say("@Maple go", &crew());
        run(&mut g, &|bot, o| match (bot, o.report) {
            (_, true) => "done".into(),
            ("lead", _) => "@Quill go".into(),
            ("q", _) => "@Wren go".into(),
            ("w", _) => "@Trek Helper go".into(),
            ("h", _) => "@Trek go".into(),
            _ => "ok".into(),
        });
        assert!(
            g.lines
                .iter()
                .any(|l| l.text == "Not passed to Trek: hand-offs go at most 3 bots deep.")
        );
        assert!(g.outs.is_empty());
    }

    #[test]
    fn a_report_ends_its_round() {
        let mut g = group();
        g.say("go", &crew());
        let order = run(&mut g, &|bot, o| match (bot, o.report) {
            ("lead", false) => "@Quill go".into(),
            ("lead", true) => "@Quill again".into(),
            _ => "ok".into(),
        });
        assert_eq!(order, ["lead", "q", "lead"]);
        assert!(
            g.lines
                .iter()
                .any(|l| l.text.contains("a report ends its round"))
        );
    }

    #[test]
    fn a_bot_that_cant_answer_doesnt_hold_up_the_round() {
        let mut g = group();
        g.say("go", &crew());
        let lead = g.take_ready();
        assert_eq!(lead[0].bot, "lead");
        g.answered("lead", "t", "@Quill a\n@Wren b", &crew());
        let two = g.take_ready();
        assert_eq!(two.len(), 2);
        g.answered("q", "t", "a done", &crew());
        g.failed("w", "it was stopped", &crew());
        let report = g.take_ready();
        assert_eq!(report.len(), 1);
        assert!(report[0].report && report[0].text.contains("(didn't answer)"));
    }

    #[test]
    fn each_bot_does_one_piece_of_work_at_a_time() {
        let mut g = group();
        g.say("@Quill one", &crew());
        g.say("@Quill two", &crew());
        assert_eq!(g.take_ready().len(), 1);
        assert!(g.take_ready().is_empty());
        g.answered("q", "t", "one done", &crew());
        let next = g.take_ready();
        assert!(next[0].text.ends_with("two"));
    }

    #[test]
    fn the_intro_says_who_is_there_and_how_to_hand_on() {
        let g = group();
        let lead = intro(&g, "lead", &crew());
        assert!(lead.contains("You're the group's lead") && lead.contains("Quill"));
        assert!(!lead.contains("Maple"));
        let q = intro(&g, "q", &crew());
        assert!(q.contains("The lead is Maple") && q.contains("@Name what to do"));
    }

    #[test]
    fn a_removed_member_leaves_no_work_behind() {
        let mut g = group();
        g.say("@Quill one", &crew());
        g.drop_member("q");
        g.drop_member("lead");
        assert!(g.outs.is_empty() && g.lead.is_none());
    }
}
