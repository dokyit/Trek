//! Bots as chats on a phone (feature `bot_chats`): what each row says beside its state, a
//! conversation with a bot on another platform, writing to a bot, its page to read, and what was
//! seen. The same calls and words as Bots here.
//!
//! What came from outside is data: cut to a size and sent as text. A chat's id on its platform can
//! be a person's, so a phone gets a key made from it, good until Trek quits.

use super::integrations::{bad, missing_key_words};
use crate::bots as page;
use crate::workspace::bots::Unsent;
use crate::workspace::{ThreadState, Workspace};
use gpui_kit::Context;
use std::collections::HashSet;
use std::hash::{BuildHasher as _, RandomState};
use std::sync::OnceLock;
use trek_core::bots::access::{Grant, shown_name};
use trek_core::bots::memory::NOTE_CHARS;
use trek_core::bots::{Author, Bot, Platform, Status};
use trek_core::orchestrate;
use trek_core::store::Item;
use trek_remote as tr;

/// The messages of a page, unless a phone says fewer or more, and the most it may say.
const PAGE: u32 = 50;
const PAGE_MOST: u32 = 100;
/// The most of one text, and of a page's texts together, in bytes.
pub(super) const TEXT: usize = 16 << 10;
const TEXTS: usize = 256 << 10;
/// The longest message a phone sends to a bot, in bytes.
const MESSAGE: usize = 32 << 10;
/// The conversations listed, a page's lines, and the notes of its memory.
const TALKS: usize = 30;
const LINES: usize = 20;
const NOTES: usize = 100;
/// How much of a thread's end is read for how it ended.
const END: usize = 20;
/// How many messages that didn't go wait in a chat for a phone to take them: no more are sent there
/// until it has.
const UNSENT: usize = 8;

/// `text`'s first `most` bytes, never through a character, and whether there was more.
fn cut(text: &str, most: usize) -> (String, bool) {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_string(), end < text.len())
}

/// The key a phone has for a bot's `conversation`. It's hashed with a number made when Trek
/// starts, which never leaves this computer.
fn chat_key(bot: &str, conversation: &str) -> String {
    static SALT: OnceLock<RandomState> = OnceLock::new();
    let salt = SALT.get_or_init(RandomState::new);
    format!("{:016x}", salt.hash_one((bot, conversation)))
}

/// A message's place: when it was said, and which of those said at that moment.
fn place(id: &str) -> Option<(i64, usize)> {
    let (at, nth) = id.rsplit_once('-')?;
    Some((at.parse().ok()?, nth.parse().ok()?))
}

fn gone() -> tr::HostError {
    tr::HostError::not_found("That chat isn't here any more.")
}

impl Workspace {
    /// What `b`'s row says beside its state.
    pub(super) fn bot_glance(
        &self,
        b: &Bot,
        status: Status,
        needing: &HashSet<String>,
    ) -> tr::BotGlance {
        let thread_id = self.bot_chat_goes_on(b);
        // Its work in groups and for the staff is its too; a chat app's bot is what its chats'
        // threads are.
        let mut threads: Vec<String> = match (&b.trek, &b.link) {
            (Some(t), _) => {
                let mut all = self.bot_group_threads(&b.id);
                all.extend(self.bot_staff_threads(&b.id));
                all.extend(t.threads.iter().cloned());
                all
            }
            (None, Some(l)) if l.answers.is_some() => l.threads.values().cloned().collect(),
            _ => vec![],
        };
        threads.extend(thread_id.clone());
        let about = (threads.into_iter().rev()).find(|t| match status {
            Status::NeedsYou => needing.contains(t),
            Status::Working => self.thread_state(t) == ThreadState::Working,
            _ => false,
        });
        // Someone in one of its chats, where no thread answers them.
        let log = self.bots.log(&b.id);
        let waiting = log.filter(|_| status == Status::NeedsYou && b.trek.is_none());
        let waiting = waiting.and_then(|l| {
            let waits = l.waiting();
            (l.conversations().into_iter())
                .find(|(id, who, _)| waits.contains(id) && !who.is_empty())
        });
        let doing = match (status, &about) {
            (Status::Working, Some(t)) => Some(page::step(t, self)),
            (Status::NeedsYou, about) => (about.as_ref())
                .and_then(|t| self.bot_thread_asks_phone(t))
                .or_else(|| page::wants(b, self))
                .or_else(|| {
                    let (_, who, _) = waiting.as_ref()?;
                    let who = page::preview(who, 40);
                    Some(format!("{who} is waiting for a reply"))
                }),
            _ => None,
        };
        let since = match (status, &about) {
            (Status::Working, Some(t)) => (self.live.get(t))
                .and_then(|l| l.turn_started)
                .map(super::instant_ms),
            (Status::NeedsYou, Some(t)) => self.thread(t).map(|t| t.updated_at),
            (Status::NeedsYou, None) => waiting.map(|(_, _, at)| at),
            _ => None,
        };
        let trek = b.trek.as_ref();
        tr::BotGlance {
            last: self.bot_last_said(b).map(|(at, text, who)| tr::BotLast {
                text: page::preview(&text, 200),
                at,
                mine: who == Author::You,
                name: match who {
                    Author::Person(name) => Some(page::preview(&name, 80)),
                    Author::You | Author::Bot => None,
                },
            }),
            unread: self.bot_unread(b, needing) as u32,
            about_thread_id: about.filter(|t| thread_id.as_ref() != Some(t)),
            thread_id,
            look: page::look(b, status, self),
            lead: trek.is_some_and(|t| t.lead)
                || self.staff().lead.as_deref() == Some(b.id.as_str()),
            schedule: self.schedule_times(b).0.map(String::from),
            next_run: self.bot_next_run(b),
            doing: doing.map(|d| page::preview(&d, 80)),
            since,
        }
    }

    /// When `b` runs by itself next, while it isn't paused.
    fn bot_next_run(&self, b: &Bot) -> Option<i64> {
        (!self.bot_halted(b)).then(|| self.schedule_times(b).1)?
    }

    /// Bot `id`, which a phone may read and write to (Muse has a page of its own).
    pub(super) fn phone_bot(&mut self, id: &str, cx: &mut Context<Self>) -> tr::HostResult<Bot> {
        self.bots_ensure(cx);
        match self.bot(id) {
            None => Err(tr::HostError::not_found("That bot isn't here any more.")),
            Some(b) if b.platform == Platform::Muse => Err(bad("Muse has a page of its own.")),
            Some(b) => Ok(b.clone()),
        }
    }

    /// The conversation a phone means by `key`; with none, the one `b`'s page opens on.
    fn phone_talk(&self, b: &Bot, key: Option<&str>) -> tr::HostResult<Option<String>> {
        let talks = self.bots.log(&b.id).map(|l| l.conversations());
        let mut all = (b.conversation.iter().cloned())
            .chain(talks.into_iter().flatten().map(|(id, _, _)| id));
        match key {
            None => Ok(all.next()),
            Some(key) => all
                .find(|c| chat_key(&b.id, c) == key)
                .map(Some)
                .ok_or_else(gone),
        }
    }

    /// What a phone wrote to bot `id` that didn't go, as `talk` shows it. One written for another
    /// chat is never offered here: it would go to someone else.
    fn unsent_in(&self, id: &str, talk: Option<&str>) -> impl Iterator<Item = &Unsent> {
        (self.bots.phone_unsent.get(id).into_iter().flatten())
            .filter(move |u| u.conversation.is_none() || u.conversation.as_deref() == talk)
    }

    /// Why nothing can be written to `b` now.
    fn cant_write(&self, b: &Bot) -> Option<String> {
        if let Some(why) = self.staff_halted(&b.id) {
            return Some(why.into());
        }
        if b.trek.is_some() {
            return None;
        }
        if b.paused {
            return Some("This bot is paused: resume it to send.".into());
        }
        let missing = self.bots.missing_keys.contains(&b.id);
        missing.then(|| missing_key_words(b.platform).into())
    }

    pub(super) fn remote_bot_chat(
        &mut self,
        req: tr::BotChatRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::BotChat> {
        let b = self.phone_bot(&req.bot_id, cx)?;
        if b.trek.is_some() {
            return Err(bad("This bot's chat is a thread."));
        }
        let talk = self.phone_talk(&b, req.conversation.as_deref())?;
        let before = match req.before.as_deref() {
            Some(id) => Some(place(id).ok_or_else(|| bad("No such message."))?),
            None => None,
        };
        let said = (talk.as_deref()).map_or(vec![], |c| self.bot_messages(&b.id, c));
        let mut nth = 0;
        let mut placed = Vec::with_capacity(said.len());
        for (i, m) in said.iter().enumerate() {
            nth = if i > 0 && said[i - 1].at == m.at {
                nth + 1
            } else {
                0
            };
            if before.is_none_or(|b| (m.at, nth) < b) {
                placed.push((nth, m));
            }
        }
        let limit = req.limit.unwrap_or(PAGE).clamp(1, PAGE_MOST) as usize;
        let (mut messages, mut size) = (vec![], 0);
        for (nth, m) in placed.iter().rev().take(limit) {
            let (text, cut) = cut(&m.text, TEXT);
            size += text.len();
            if size > TEXTS && !messages.is_empty() {
                break;
            }
            let (from, name) = match &m.author {
                Author::You => (tr::BotWriter::You, None),
                Author::Bot => (tr::BotWriter::Bot, None),
                Author::Person(who) => (tr::BotWriter::Person, Some(page::preview(who, 80))),
            };
            let file = |f: &String| page::preview(f.rsplit(['/', '\\']).next().unwrap_or(f), 120);
            messages.push(tr::BotMessage {
                id: format!("{}-{nth}", m.at),
                from,
                name,
                text,
                cut,
                at: m.at,
                files: m.attachments.iter().take(LINES).map(file).collect(),
            });
        }
        messages.reverse();
        let log = self.bots.log(&b.id);
        let waits = log.map(|l| l.waiting()).unwrap_or_default();
        let conversations: Vec<_> = (log.map(|l| l.conversations()).into_iter().flatten())
            .take(TALKS)
            .map(|(id, who, at)| tr::BotConversation {
                title: page::preview(&who, 80),
                at,
                waits: waits.contains(&id),
                id: chat_key(&b.id, &id),
            })
            .collect();
        let unsent = (self.unsent_in(&b.id, talk.as_deref()))
            .map(|u| tr::BotUnsent {
                id: u.id.clone(),
                text: u.text.clone(),
                why: page::preview(&u.why, 300),
                at: u.at,
            })
            .collect();
        let nobody = (self.bot_writes_to_people(&b) && talk.is_none())
            .then(|| "Nobody has written to this bot yet.".to_string());
        let status = self.bot_status(&b, &self.threads_calling());
        Ok(tr::BotChat {
            more: messages.len() < placed.len(),
            messages,
            conversation: talk.map(|c| chat_key(&b.id, &c)),
            working: self.bots.busy.contains(&b.id) || status == Status::Working,
            conversations: match conversations.len() {
                0 | 1 => vec![],
                _ => conversations,
            },
            unsent,
            cant_send: self.cant_write(&b).or(nobody),
            bot_id: b.id,
        })
    }

    /// A message to a bot. One of Trek's own takes it as `send` to its thread does; `Err` means
    /// nothing was sent and nothing is kept here.
    pub(super) fn remote_bot_send(
        &mut self,
        req: tr::BotSendRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<(Option<String>, Option<tr::Open>)> {
        let b = self.phone_bot(&req.bot_id, cx)?;
        let text = req.text.trim().to_string();
        if text.is_empty() {
            return Err(bad("Write something first."));
        }
        if text.len() > MESSAGE {
            return Err(bad("That's too long for one message. Send it in parts."));
        }
        if let Some(why) = self.cant_write(&b) {
            return Err(tr::HostError::conflict(why));
        }
        if b.trek.is_some() {
            let Some(thread) = self.bot_chat_goes_on(&b) else {
                let made = self.bot_start_thread(&b.id, &text, vec![], false, cx);
                cx.notify();
                return match made {
                    Some(thread) => Ok((Some(thread), None)),
                    None => Err(tr::HostError::conflict(
                        (self.bots.errors.get(&b.id).cloned())
                            .unwrap_or_else(|| "Couldn't start its thread.".into()),
                    )),
                };
            };
            let refused = self.bot_apply_prefs(&b, &thread, cx).or_else(|| {
                (self.thread(&thread)).and_then(|t| Self::bot_refusal(&t.agent, t.cwd.as_deref()))
            });
            if let Some(why) = refused {
                return Err(tr::HostError::conflict(why));
            }
            let open = self.remote_send(
                tr::SendRequest {
                    thread_id: thread.clone(),
                    text,
                    mode: None,
                    images: vec![],
                    consult: None,
                    files: vec![],
                    shows_steers: false,
                },
                cx,
            )?;
            if open.is_none() {
                self.bot_note(&b.id, trek_i18n::said!("bot-log-task"), false);
            }
            return Ok((Some(thread), open));
        }
        // It lands on a person's phone, so who it's for is said, never guessed.
        if req.conversation.is_none() && self.bot_writes_to_people(&b) {
            return Err(bad("Pick who it goes to first."));
        }
        let talk = match req.conversation.as_deref() {
            Some(key) => self.phone_talk(&b, Some(key))?,
            None => None,
        };
        // Only those its chat shows count: others can't be cleared from there.
        let shown = match &talk {
            Some(_) => talk.clone(),
            None => self.phone_talk(&b, None)?,
        };
        if self.unsent_in(&b.id, shown.as_deref()).count() >= UNSENT {
            return Err(tr::HostError::conflict(
                "Some messages in this chat didn't go. Send or clear those first.",
            ));
        }
        self.bot_send_out(&b, talk, text, vec![], None, true, cx)
            .map_err(tr::HostError::conflict)?;
        Ok((None, None))
    }

    pub(super) fn remote_bot_seen(
        &mut self,
        req: tr::BotSeenRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<()> {
        let b = self.phone_bot(&req.bot_id, cx)?;
        // What the phone says it has goes, whatever comes of the rest. Nothing else does.
        if let Some(kept) = self.bots.phone_unsent.get_mut(&b.id) {
            kept.retain(|u| !req.taken.contains(&u.id));
        }
        if b.trek.is_some() {
            self.bot_seen_threads(&b.id, cx);
        } else if let Some(talk) = self.phone_talk(&b, req.conversation.as_deref())? {
            self.bot_seen(&b.id, &talk, cx);
        }
        Ok(())
    }

    /// How a bot's `thread` ended, on one line, and whether it stopped before it was done. Only its
    /// end is read.
    fn thread_ended(&self, thread: &str) -> (Option<String>, bool) {
        let state = self.thread_state(thread);
        let failed = matches!(state, ThreadState::Failed | ThreadState::Interrupted);
        let said = match state {
            ThreadState::NeedsApproval => Some("Needs you".to_string()),
            ThreadState::Working | ThreadState::Paused | ThreadState::Interrupted => None,
            ThreadState::Finished | ThreadState::Failed => {
                let kept;
                let end = match self.live.get(thread).filter(|l| l.loaded) {
                    Some(l) => {
                        let all: &[Item] = &l.items;
                        &all[all.len().saturating_sub(END)..]
                    }
                    None => {
                        kept = self.store.last_items(thread, END).unwrap_or_default();
                        &kept[..]
                    }
                };
                match failed {
                    true => orchestrate::last_error(end),
                    false => orchestrate::final_answer(end, None),
                }
            }
        };
        // An answer's first line says what came of it.
        let first =
            said.and_then(|s| (s.lines().map(|l| page::preview(l, 160))).find(|l| !l.is_empty()));
        (first.or_else(|| Some(state.label().into())), failed)
    }

    pub(super) fn remote_bot_page(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::BotPage> {
        let b = self.phone_bot(id, cx)?;
        let did = (self.bots.log(id).map(|l| l.recent_activity(LINES)))
            .unwrap_or_default()
            .into_iter()
            .map(|e| tr::BotDid {
                at: e.at,
                text: page::preview(&e.text, 300),
                failed: e.failed,
            })
            .collect();
        let mut out = tr::BotPage {
            bot_id: b.id.clone(),
            did,
            next_run: self.bot_next_run(&b),
            ..Default::default()
        };
        let Some(t) = &b.trek else { return Ok(out) };
        out.instructions = cut(&t.instructions, TEXT).0;
        out.routine = cut(&t.routine, TEXT).0;
        out.schedule = self.schedule_times(&b).0.map(String::from);
        out.last_run = t.last_run;
        out.threads = (t.threads.iter().rev())
            .filter_map(|id| self.thread(id))
            .take(LINES)
            .map(|t| {
                let (words, failed) = self.thread_ended(&t.id);
                tr::BotThread {
                    thread_id: t.id.clone(),
                    title: page::preview(&t.title, 200),
                    at: t.updated_at,
                    words,
                    failed,
                }
            })
            .collect();
        let access = t.access.clone().unwrap_or_default();
        let level = self.bot_level(&access);
        let offered = self.bot_connections_offered();
        let mut uses: Vec<String> = vec![];
        for grant in &access.connections {
            let name = match grant {
                Grant::Connection(name)
                | Grant::Accounts {
                    connection: name, ..
                } => (offered.iter().find(|o| o.name == *name))
                    .map_or_else(|| shown_name(name).into(), |o| o.shown.to_string()),
                Grant::Kind { kind } => (offered.iter().filter_map(|o| o.kind))
                    .find(|(id, _)| id == kind)
                    .map_or_else(|| kind.clone(), |(_, name)| name.to_string()),
            };
            if !uses.contains(&name) {
                uses.push(name);
            }
        }
        out.may = Some(tr::BotMay {
            level: level.label().into(),
            words: level.description().into(),
            uses,
            starts: page::starts(id, self),
        });
        out.memory = (self.bot_memory(id).ordered().into_iter())
            .take(NOTES)
            .map(|n| tr::BotNote {
                id: Some(n.id.clone()),
                // All of it: a phone sends back what it changed of this.
                text: cut(&n.text, 4 * NOTE_CHARS).0,
                at: n.at,
                pinned: n.pinned,
            })
            .collect();
        out.edit = Some(self.bot_editable(&b, t));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_never_cut_through_a_character() {
        assert_eq!(cut("abc", 3), ("abc".into(), false));
        // Each of these is two, three or four bytes long.
        for c in ["é", "語", "🦊"] {
            let text = c.repeat(5);
            for most in 0..text.len() {
                let (kept, more) = cut(&text, most);
                assert!(more && kept.len() <= most && text.starts_with(&kept));
                assert_eq!(kept.len(), most / c.len() * c.len());
            }
        }
    }

    #[test]
    fn a_chats_key_says_nothing_of_its_id() {
        let key = chat_key("b1", "4242");
        assert_eq!(key, chat_key("b1", "4242"));
        assert_eq!(key.len(), 16);
        assert_ne!(key, chat_key("b1", "4243"));
        assert_ne!(key, chat_key("b2", "4242"));
        assert_eq!(place("1766400000000-2"), Some((1766400000000, 2)));
        assert_eq!(place("4242"), None);
    }
}
