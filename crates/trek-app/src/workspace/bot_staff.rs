//! The staff: the owner's bots working together (Bots › Staff, `crate::bots`). The rules are
//! `trek_core::staff::bus`; this carries what passed them: the owner's request to the lead's
//! thread, each task to its bot's own thread (or, for a Grok Bot routine, as a run), each
//! answer back to the lead as a quote, and all of it to the trail (`trek_core::staff::trail`).
//!
//! Every bot works on a request in a thread of its own for it, an ordinary Trek thread at the
//! bot's own access, so its approvals reach Needs you and the phone as any thread's do. Two
//! things are narrower there than in the bot's other threads ([`Workspace::staff_access`]): the
//! lead only reads, and once anything has been answered on a request, whoever works on it next
//! is asked about every edit and command.
//!
//! Pause staff, and a day's limit reached, stop the bots' running turns and hold what was under
//! way; it's sent again on Resume.

use super::bot_access::BotOfThread;
use super::bots::ALERT_PREFIX;
use super::{Route, ThreadState, Workspace, WorkspaceEvent};
use crate::ipc::{Call, Reply};
use gpui_kit::{Context, Task};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use trek_core::bots::{self, Author, Bot, Message, Platform};
use trek_core::permission_rules::RuleAction;
use trek_core::settings::FollowUp;
use trek_core::staff::bus::{self, ALL, Guard, LEAD_ROLE, LeadStage, Member, Staff, Stage};
use trek_core::staff::trail::{self, Entry, Kind};
use trek_core::staff::writer;
use trek_core::store::{Item, UsageRow, now_ms};
use trek_core::{AgentId, HandHolding, RunState};

/// What a bot's alert names instead of a bot: Bots opens on Staff.
pub const ALERT: &str = "staff";

/// Tokens with no known price are counted at this many dollars a million: more than most cost,
/// so a limit is never passed unseen.
const UNPRICED_PER_M: f64 = 5.;

/// Why a task for a routine waits on the owner.
const LEAVES: &str = "Waits for your OK before it leaves Trek";

/// Whose word the staff goes by, as its trail keeps it.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Word {
    #[default]
    Owner,
    /// Muse asked (`super::muse_deeds`), and the owner said yes to it.
    OwnerForMuse,
    /// Muse's, as the owner lets it do such things by itself.
    Muse,
}

#[derive(Default)]
pub struct StaffState {
    pub staff: Staff,
    /// Set only while [`Workspace::staff_on_word`] runs.
    word: Word,
    /// The page shows Staff instead of a bot.
    pub open: bool,
    /// What each bot spent today, in dollars ([`Workspace::staff_count_spend`]).
    spent: HashMap<String, f64>,
    /// The same for the Trek bots that aren't on the staff and may start by themselves
    /// (`super::bot_events`): what they spend counts where an event starts work.
    apart: HashMap<String, f64>,
    /// And by the bots removed today.
    gone: f64,
    /// The day (its midnight) that was counted for.
    counted: i64,
    /// What each thread's running turn has used so far, in dollars, and when it was told
    /// ([`Workspace::staff_running`]).
    running: HashMap<String, (f64, i64)>,
    /// Threads Trek is stopping (a pause, a limit): what they were on waits to be sent again.
    stopping: HashSet<String>,
    /// Threads whose session started, or was started again, after an answer came in: it asks
    /// about everything ([`Workspace::staff_access`]).
    narrowed: HashSet<String>,
    /// Why the last refusal was, when it's in the trail already.
    refused: Option<String>,
    /// Requests stopped while the store was locked, and why: the staff is read again once it opens.
    stopped: Vec<(String, String)>,
    /// The trail, as last read ([`Workspace::staff_trail`]).
    pub(super) trail: super::kept_log::KeptLog<Entry>,
    /// The product digest's work (`super::staff_digest`).
    pub(super) digest: super::staff_digest::DigestState,
}

/// The local day, as limits are kept by.
fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// When today began, in Unix ms.
pub(super) fn midnight() -> i64 {
    use chrono::TimeZone as _;
    chrono::Local::now()
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|t| chrono::Local.from_local_datetime(&t).earliest())
        .map_or(0, |t| t.timestamp_millis())
}

/// Dollars as the page writes them.
pub fn dollars(usd: f64) -> String {
    format!("${usd:.2}")
}

/// The most of the owner's request a card quotes.
fn short(text: &str, most: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(most) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line,
    }
}

/// What the agent said last after the newest message holding `sent`. `None`: it never got it.
fn answer_to(items: &[Item], sent: &str) -> Option<String> {
    // As it was sent: without what agents were given in secret (`send_as`).
    let known = trek_core::session_secrets::known();
    let sent = trek_core::session_secrets::scrub(sent, &known);
    let at = items.iter().rposition(
        |i| matches!(i, Item::User { text, aside: false, .. } if text.contains(sent.trim())),
    )?;
    Some(
        items[at..]
            .iter()
            .rev()
            .find_map(|i| match i {
                Item::Assistant { text } if !text.trim().is_empty() => Some(text.trim().into()),
                _ => None,
            })
            .unwrap_or_default(),
    )
}

/// `Workspace::second_here`, for the owner.
pub(super) const ELSEWHERE: &str =
    "Your bots run in the other Trek that's open. Write to them and change them there.";

impl Workspace {
    pub fn staff(&self) -> &Staff {
        &self.bots.staff.staff
    }

    pub(super) fn staff_load(&mut self) {
        let (staff, kept) = self.seal_staff();
        self.bots.staff.staff = staff;
        // (While the store is locked it's read again once that opens.)
        if !kept && !self.seal_locked() {
            self.staff_log(Entry {
                kind: Kind::Altered,
                from: "trek".into(),
                text: "The staff's file isn't as Trek left it, or couldn't be checked. It's paused, with no limit raised and no task allowed to leave, until you resume it.".into(),
                ..Default::default()
            });
            self.staff_save();
        }
        // What was stopped while the store was locked is still stopped.
        if !self.seal_locked() && !self.bots.staff.stopped.is_empty() {
            for (id, why) in std::mem::take(&mut self.bots.staff.stopped) {
                self.bots.staff.staff.stop(&id, &why, now_ms());
            }
            self.staff_save();
        }
        // What a quit cut off goes on from Staff, not from its threads.
        let cut: Vec<String> = self
            .interrupted
            .keys()
            .filter(|t| self.staff().whose(t).is_some())
            .cloned()
            .collect();
        for t in cut {
            self.forget_interrupted(&t);
        }
        // A bot removed while this wasn't looking has no work. One that waits for the owner does, and
        // so may one that isn't here because it can't be read.
        let known = !self.bots.not_all_read;
        let gone: Vec<String> = self
            .staff()
            .members
            .iter()
            .map(|m| m.bot.clone())
            .filter(|id| known && self.bot(id).is_none() && !self.seal_holds_bot(id))
            .collect();
        for id in gone {
            self.bots.staff.staff.drop_bot(&id, now_ms());
        }
        self.staff_count_spend();
    }

    /// Save the staff as it is now. Written off the main thread, as it's sealed in the Keychain,
    /// and after what was saved before it.
    pub(super) fn staff_save(&self) {
        // In doubt only because the store is locked, the file is as good as it was.
        if self.second_here() || self.seal_locked() {
            return;
        }
        let staff = self.staff().clone();
        writer::later(move || {
            if let Err(e) = bus::save(&staff) {
                tracing::warn!("couldn't save the staff: {e}");
            }
        });
    }

    fn staff_name(&self, id: &str) -> String {
        match id {
            "you" => "You".into(),
            "muse" => "Muse".into(),
            "trek" => "Trek".into(),
            _ => self
                .bot(id)
                .map_or_else(|| "A bot".into(), |b| b.name.clone()),
        }
    }

    /// Every bot's name by id, for the rules to write answers with while they're borrowed.
    fn staff_names(&self) -> HashMap<String, String> {
        self.bots
            .bots
            .iter()
            .map(|b| (b.id.clone(), b.name.clone()))
            .collect()
    }

    /// Do `act` on `word`: what the trail says the owner did is told as whose it was.
    pub(super) fn staff_on_word<T>(&mut self, word: Word, act: impl FnOnce(&mut Self) -> T) -> T {
        self.bots.staff.word = word;
        let done = act(self);
        self.bots.staff.word = Word::Owner;
        done
    }

    /// Write one line in the trail.
    pub(super) fn staff_log(&mut self, mut e: Entry) {
        e.at = now_ms();
        let word = self.bots.staff.word;
        if e.from == "you" && word == Word::Muse {
            e.from = "muse".into();
        }
        if !e.from.is_empty() {
            e.from_name = self.staff_name(&e.from);
        }
        if e.from == "you" && word == Word::OwnerForMuse {
            e.from_name = "You, asked by Muse".into();
        }
        if !e.to.is_empty() {
            e.to_name = self.staff_name(&e.to);
        }
        trail::note(e);
    }

    // ---------- who is on it ----------

    /// Why `bot` can't be on the staff, in words for the owner. `None`: it can.
    pub fn staff_cant_join(&self, bot: &Bot) -> Option<String> {
        match bot.platform {
            Platform::Trek => self.bot_cant_join(bot),
            Platform::GrokBot if bot.replies.is_none() => {
                Some("Turn on Replies in its settings first, so its answers come back.".into())
            }
            Platform::GrokBot => None,
            p => Some(format!(
                "Trek's own bots and Grok Bot routines can be on the staff, not {}'s.",
                p.label()
            )),
        }
    }

    /// Why `bot` can't lead, in words for the owner. `None`: it can. What comes from outside
    /// reaches the lead as a quote and no other way, so it runs on an agent Trek can keep off the
    /// web and to reading: the others search and fetch by themselves.
    pub fn staff_cant_lead(&self, bot: &Bot) -> Option<String> {
        let Some(t) = &bot.trek else {
            return Some("The lead is one of Trek's own bots.".into());
        };
        let agent = self.bot_agent(t);
        let held = match &agent {
            AgentId::ClaudeCode | AgentId::Codex => true,
            AgentId::Direct(p) => trek_core::catalog::is_mock(p),
            _ => false,
        };
        (!held).then(|| {
            format!(
                "{} runs on {}. The lead runs on Claude Code or Codex, which Trek can keep to reading. Change its agent in its settings, or pick another lead.",
                bot.name,
                agent.display_name()
            )
        })
    }

    /// Make `members` the staff, led by `lead`.
    pub fn staff_set(
        &mut self,
        lead: &str,
        members: Vec<Member>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.bots_ensure(cx);
        if let Some(why) = self.staff_waits() {
            return Err(why);
        }
        if self.bot(lead).is_none_or(|b| b.platform != Platform::Trek) {
            return Err("The lead is one of Trek's own bots.".into());
        }
        if let Some(why) = self.bot(lead).and_then(|b| self.staff_cant_lead(b)) {
            return Err(why);
        }
        if !members.iter().any(|m| m.bot == lead) || members.len() < 2 {
            return Err("Choose a lead and at least one other bot.".into());
        }
        for m in &members {
            let Some(b) = self.bot(&m.bot) else {
                return Err("One of those bots is gone.".into());
            };
            if let Some(why) = self.staff_cant_join(b) {
                return Err(format!("{}: {why}", b.name));
            }
        }
        let was = (self.staff().lead.clone(), self.staff().members.clone());
        let before: Vec<String> = was.1.iter().map(|m| m.bot.clone()).collect();
        for gone in before
            .iter()
            .filter(|b| !members.iter().any(|m| m.bot == **b))
        {
            self.staff_stop_bot(gone, cx);
            self.bots.staff.staff.drop_bot(gone, now_ms());
        }
        let staff = &mut self.bots.staff.staff;
        staff.lead = Some(lead.to_string());
        staff.members = members
            .into_iter()
            .map(|m| Member {
                role: if m.bot == lead {
                    LEAD_ROLE.into()
                } else {
                    m.role
                },
                ..m
            })
            .collect();
        let who: Vec<String> = self
            .staff()
            .members
            .clone()
            .iter()
            .map(|m| format!("{} ({})", self.staff_name(&m.bot), m.role))
            .collect();
        self.staff_save();
        self.staff_count_spend();
        if was != (self.staff().lead.clone(), self.staff().members.clone()) {
            self.staff_log(Entry {
                kind: Kind::Changed,
                from: "you".into(),
                text: who.join(", "),
                ..Default::default()
            });
        }
        self.staff_pump(cx);
        cx.notify();
        Ok(())
    }

    /// Bot `id` was removed.
    pub(super) fn staff_drop_bot(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.staff().has(id) {
            return;
        }
        self.staff_stop_bot(id, cx);
        self.bots.staff.staff.drop_bot(id, now_ms());
        self.staff_save();
        self.staff_pump(cx);
    }

    /// Every thread bot `id` works in: its own, its groups', the staff's, and the chats it
    /// answers.
    pub(super) fn bot_every_thread(&self, id: &str) -> Vec<String> {
        let mut threads: Vec<String> = self
            .bot(id)
            .and_then(|b| b.trek.as_ref())
            .map(|t| t.threads.clone())
            .unwrap_or_default();
        threads.extend(self.bot_group_threads(id));
        threads.extend(self.bot_staff_threads(id));
        threads.extend(
            self.bots
                .bots
                .iter()
                .filter_map(|b| b.link.as_ref())
                .filter(|l| l.answers.as_deref() == Some(id))
                .flat_map(|l| l.threads.values().chain(&l.past).cloned()),
        );
        threads.sort();
        threads.dedup();
        threads
    }

    /// Muse is kept from every thread of the bots' by a mark on the thread itself, so it holds once
    /// the bot, its group or its chat is gone. One starts with it; these are from before that.
    pub(super) fn bots_keep_from_muse(&mut self) {
        let bots = self.bots.bots.iter();
        let threads: HashSet<String> = bots.flat_map(|b| self.bot_every_thread(&b.id)).collect();
        for t in threads {
            let live = self.threads.iter_mut().find(|x| x.id == t);
            let stored = match live {
                Some(x) if x.kept_from_muse => continue,
                Some(x) => {
                    x.kept_from_muse = true;
                    x.clone()
                }
                // Archived: it may come back.
                None => match self.store.thread(&t).ok().flatten() {
                    Some(x) if !x.kept_from_muse => trek_core::store::Thread {
                        kept_from_muse: true,
                        ..x
                    },
                    _ => continue,
                },
            };
            if let Err(e) = self.store.save_thread(&stored) {
                tracing::warn!("couldn't keep a bot's thread from Muse: {e}");
            }
        }
    }

    /// Bot `id` is about to be removed: what it's doing stops, and its sessions can ask nothing
    /// more of Trek. One that isn't in a turn ends now; one that is, when its turn has.
    pub(super) fn bot_stop_everywhere(&mut self, id: &str, cx: &mut Context<Self>) {
        for t in self.bot_every_thread(id) {
            self.staff_interrupt(&t, cx);
            self.retire_ipc_session(&t);
            self.staff_end_session(&t);
        }
    }

    /// End thread `t`'s session, so its next message starts one with what it may do by then.
    /// Mid-turn, it ends when the turn does.
    pub(super) fn staff_end_session(&mut self, t: &str) {
        let Some(live) = self.live.get_mut(t) else {
            return;
        };
        if live.turn_started.is_some() {
            live.relaunch = true;
        } else if let Some(tx) = live.commands.take() {
            let _ = tx.try_send(trek_agents::Command::Shutdown);
            live._events = None;
            live.relaunch = false;
        }
    }

    /// Open Bots on Staff.
    pub fn open_staff(&mut self, cx: &mut Context<Self>) {
        self.bots_ensure(cx);
        self.bots.staff.open = true;
        self.bots.group = None;
        self.bots.picks += 1;
        self.navigate(Route::Bots, cx);
        cx.notify();
    }

    /// The threads bot `id` works in for the staff.
    pub fn bot_staff_threads(&self, id: &str) -> Vec<String> {
        self.staff().threads_of(id).cloned().collect()
    }

    // ---------- what it may do there ----------

    /// Whether `thread` is the lead's on one of the owner's requests, over or not.
    pub(super) fn staff_leads(&self, thread: &str) -> bool {
        self.staff().whose(thread).is_some_and(|(_, lead)| lead)
    }

    /// `bot`'s access in `thread`, where that's a staff thread: never more than its own. The
    /// lead only reads, off the web, with no connection and none of Trek's tools: what comes from
    /// outside reaches it as a quote in an answer and no other way. Anyone else keeps their own,
    /// but is asked about every edit and command once something was answered on the request, and
    /// on one of Muse's from the start: the task may have been shaped by it.
    pub(super) fn staff_access(&self, thread: &str, bot: &mut BotOfThread) {
        let Some((_, lead)) = self.staff().whose(thread) else {
            return;
        };
        if !lead && !self.staff_of_care(thread) {
            return;
        }
        bot.access.level = HandHolding::Supervised;
        bot.access.rules.retain(|r| r.action != RuleAction::Allow);
        bot.asks_all = true;
        if lead {
            bot.reads_only = true;
            bot.offline = true;
            bot.access.connections.clear();
        }
    }

    /// Whether `thread` is the staff's, on a request something from outside may have shaped.
    pub(super) fn staff_of_care(&self, thread: &str) -> bool {
        // A request that's no longer kept had its answers.
        self.staff().whose(thread).is_some()
            && (self.staff().of_thread(thread)).is_none_or(|(r, _)| r.care().is_some())
    }

    /// Whom a bot's card in `thread` is for, as the card says it.
    pub(super) fn staff_card_note(&self, thread: &str) -> Option<String> {
        let (r, bot) = self.staff().of_thread(thread)?;
        if r.digest.is_some() {
            return Some("For the product digest Trek made, which quotes other people.".into());
        }
        let of = if r.muse { "Muse's" } else { "your" };
        let by = match r.lead == bot {
            true => format!("For {of} request"),
            false => format!("Asked by {} for {of} request", self.staff_name(&r.lead)),
        };
        let care = match r.heard() {
            true => " Answers from other bots had come in by then.",
            false => "",
        };
        Some(format!("{by} “{}”.{care}", short(&r.text, 120)))
    }

    /// The owner answered a bot's card in `thread`: the trail keeps it.
    pub(super) fn staff_card_answered(&mut self, thread: &str, allowed: bool, title: &str) {
        let Some((r, bot)) = self.staff().of_thread(thread) else {
            return;
        };
        let e = Entry {
            kind: if allowed {
                Kind::Allowed
            } else {
                Kind::Declined
            },
            request: r.id.clone(),
            task: r.task_of(bot).map(|t| t.id.clone()).unwrap_or_default(),
            from: "you".into(),
            to: bot.to_string(),
            text: title.to_string(),
            ..Default::default()
        };
        self.staff_log(e);
    }

    // ---------- limits ----------

    /// Count again what each bot on the staff, and each that may start by itself, spent today,
    /// over all its threads.
    pub(super) fn staff_count_spend(&mut self) {
        let since = midnight();
        let (mut spent, mut apart) = (HashMap::new(), HashMap::new());
        for b in self.bots.bots.iter().filter(|b| b.trek.is_some()) {
            if self.staff().has(&b.id) {
                spent.insert(b.id.clone(), self.bot_spent_since(&b.id, since));
            } else if self.events_spend(b) {
                apart.insert(b.id.clone(), self.bot_spent_since(&b.id, since));
            }
        }
        self.bots.staff.spent = spent;
        self.bots.staff.apart = apart;
        self.bots.staff.gone = self.spent_in(self.staff().gone_on(&today()), since);
        self.bots.staff.counted = since;
    }

    /// Bot `id` is about to be removed: what it spent today stays part of everyone's.
    pub(super) fn staff_count_gone(&mut self, id: &str) {
        let counts = |b| self.staff().has(id) || self.events_spend(b);
        if !self.bot(id).is_some_and(counts) {
            return;
        }
        // Its threads and not a sum: what's under way says what it used only once it has stopped.
        let threads = self.bot_every_thread(id);
        self.bots.staff.staff.went(&today(), threads);
        self.staff_save();
    }

    /// A new day clears what was spent: nobody stays at yesterday's limit.
    pub(super) fn staff_new_day(&mut self) {
        if self.bots.staff.counted != midnight() {
            self.staff_count_spend();
        }
    }

    /// What bot `id` spent since `since`, over all its threads.
    fn bot_spent_since(&self, id: &str, since: i64) -> f64 {
        self.spent_in(&self.bot_every_thread(id), since)
    }

    /// What was spent in `threads` since `since`.
    fn spent_in(&self, threads: &[String], since: i64) -> f64 {
        // Turns under way, as far as their agents have said.
        let running: f64 = threads
            .iter()
            .filter_map(|t| self.bots.staff.running.get(t))
            .filter(|(_, at)| *at >= since)
            .map(|(usd, _)| usd)
            .sum();
        let rows: Vec<UsageRow> = self
            .store
            .usage_of(threads)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.at >= since)
            .collect();
        let s = UsageRow::spend(&rows);
        let unpriced: u64 = s
            .models
            .iter()
            .filter(|m| !free(&m.agent))
            .map(|m| m.unpriced)
            .sum();
        s.models.iter().map(|m| m.usd).sum::<f64>()
            + unpriced as f64 / 1e6 * UNPRICED_PER_M
            + running
    }

    /// Why events start nothing for bot `id` now, in words: the staff is paused, or a day's limit
    /// is reached, the bot's or everyone's. They hold here for a bot that isn't on the staff too,
    /// whose own conversations have none.
    pub fn events_halted(&self, id: &str) -> Option<String> {
        if let Some(why) = self.staff_halted(id) {
            return Some(why);
        }
        // Whether the staff is paused isn't known then.
        if self.seal_locked() {
            let store = crate::words::words().your_credential_store;
            return Some(format!(
                "It starts nothing by itself while {store} is locked."
            ));
        }
        if self.staff().paused && !self.staff().members.is_empty() {
            return Some("Staff is paused. Resume it in Staff.".into());
        }
        let all = self.staff_money(ALL).0
            + self.bots.staff.apart.values().sum::<f64>()
            + self.bots.staff.gone;
        let own = self.bots.staff.apart.get(id).copied().unwrap_or(0.);
        [(id, own), (ALL, all)]
            .into_iter()
            .find_map(|(who, spent)| {
                let limit = self.staff().limit(who, &today());
                let name = match who {
                    ALL => "Your bots".to_string(),
                    id => self.staff_name(id),
                };
                (spent >= limit).then(|| {
                    format!(
                        "{name} spent {} of {} today. Events can start work again tomorrow.",
                        dollars(spent),
                        dollars(limit)
                    )
                })
            })
    }

    /// Why bot `id` starts nothing by itself now, in words: [`Self::events_halted`], or an edit of
    /// it waits for the owner, who may have more to look at than that.
    pub fn events_held(&self, id: &str) -> Option<String> {
        if self.second_here() {
            return Some(ELSEWHERE.into());
        }
        if self.seal_edit_waits(id) {
            let why = "It starts nothing by itself until you've looked at what was changed in it outside Trek.";
            return Some(why.into());
        }
        self.events_halted(id)
    }

    /// As if bot `id` was last counted yesterday, at `usd`, for tests.
    #[doc(hidden)]
    pub fn staff_counted_yesterday(&mut self, id: &str, usd: f64) {
        self.bots.staff.spent.insert(id.into(), usd);
        self.bots.staff.counted = 0;
    }

    /// What `who` (a bot, or everyone: [`ALL`]) spent today, and may.
    pub fn staff_money(&self, who: &str) -> (f64, f64) {
        let spent = match who {
            ALL => self.bots.staff.spent.values().sum(),
            id => self.bots.staff.spent.get(id).copied().unwrap_or(0.),
        };
        (spent, self.staff().limit(who, &today()))
    }

    /// The limit that holds bot `id` back today: whose ([`ALL`] or the bot's).
    pub fn staff_over(&self, id: &str) -> Option<String> {
        let staff = self.staff();
        if !staff.has(id) || self.bot(id).is_none_or(|b| b.trek.is_none()) {
            return None;
        }
        [ALL, id]
            .into_iter()
            .find(|w| {
                let (spent, limit) = self.staff_money(w);
                spent >= limit
            })
            .map(String::from)
    }

    /// Why the staff can't work or be changed here just now, in words: another Trek has it, the
    /// store it's checked by is locked, or some of its bots wait for the owner's word.
    pub(super) fn staff_waits(&self) -> Option<String> {
        if self.second_here() {
            return Some(ELSEWHERE.into());
        }
        if self.seal_locked() {
            let store = crate::words::words().your_credential_store;
            return Some(format!("Your staff waits, as {store} is locked."));
        }
        let held = |m: &Member| self.seal_holds_bot(&m.bot);
        (self.staff().members.iter().any(held))
            .then(|| "Some of your staff wait for you: say whether they're yours first.".into())
    }

    /// Whether the owner can't change the staff just now, as it isn't saved: says so.
    pub(super) fn staff_shut(&self, cx: &mut Context<Self>) -> bool {
        if !self.second_here() && !self.seal_locked() {
            return false;
        }
        if let Some(message) = self.staff_waits() {
            cx.emit(WorkspaceEvent::Failure { message });
        }
        true
    }

    /// Why bot `id` does nothing for now, in words: the staff is paused, or it reached its day's
    /// limit (`None` for a bot that isn't on the staff); or another Trek runs it.
    pub fn staff_halted(&self, id: &str) -> Option<String> {
        if self.second_here() {
            return Some(ELSEWHERE.into());
        }
        if !self.staff().has(id) {
            return None;
        }
        if let Some(why) = self.staff_waits() {
            return Some(why);
        }
        if self.staff().paused {
            return Some("Staff is paused. Resume it in Staff.".into());
        }
        let who = self.staff_over(id)?;
        let (spent, limit) = self.staff_money(&who);
        let name = match who.as_str() {
            ALL => "The staff".to_string(),
            id => self.staff_name(id),
        };
        Some(format!(
            "{name} spent {} of {} today. It goes on tomorrow, or when you allow more.",
            dollars(spent),
            dollars(limit)
        ))
    }

    /// Grok Bot runs Trek started in the last hour, and when the oldest of them was.
    pub fn staff_grok_hour(&self) -> (usize, Option<i64>) {
        let since = now_ms() - bus::HOUR_MS;
        let mut at: Vec<i64> = self
            .bots
            .bots
            .iter()
            .filter(|b| b.platform == Platform::GrokBot)
            .filter_map(|b| self.bots.logs.get(&b.id))
            .flat_map(|l| &l.messages)
            .filter(|m| {
                m.author == Author::You && m.conversation == bots::grok_bot::RUNS && m.at > since
            })
            .map(|m| m.at)
            .collect();
        // The staff's on their way aren't in the log yet.
        let logged = |t: &bus::Task| {
            self.bots
                .logs
                .get(&t.to)
                .is_some_and(|l| l.messages.iter().any(|m| Some(&m.id) == t.event.as_ref()))
        };
        at.extend(
            self.staff()
                .requests
                .iter()
                .flat_map(|r| &r.tasks)
                .filter(|t| t.event.is_some() && t.stage == Stage::Sent && !logged(t))
                .map(|t| t.deadline.map_or_else(now_ms, |d| d - bus::DEADLINE_MS))
                .filter(|at| *at > since),
        );
        at.sort();
        (at.len(), at.first().copied())
    }

    /// The owner allows `who` ([`ALL`] or a bot) more today.
    pub fn staff_raise(&mut self, who: &str, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        self.bots.staff.staff.raise(who, &today());
        let (_, limit) = self.staff_money(who);
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Limit,
            from: "you".into(),
            to: if who == ALL {
                String::new()
            } else {
                who.into()
            },
            text: format!(
                "Allowed {} more: {} today",
                dollars(bus::RAISE),
                dollars(limit)
            ),
            ..Default::default()
        });
        self.staff_pump(cx);
        cx.notify();
    }

    /// A turn in `thread` reported what it used, all told.
    pub(super) fn staff_usage_kept(&mut self, thread: &str, cx: &mut Context<Self>) {
        self.bots.staff.running.remove(thread);
        self.staff_hold_to_limits(thread, cx);
    }

    /// `thread`'s turn has used this much so far: a bot is stopped when it reaches its limit, not
    /// when it's done.
    #[doc(hidden)]
    pub fn staff_running(&mut self, thread: &str, usd: f64, unpriced: u64, cx: &mut Context<Self>) {
        let Some(t) = self.thread(thread) else { return };
        let unpriced = if free(&t.agent) { 0 } else { unpriced };
        let usd = usd + unpriced as f64 / 1e6 * UNPRICED_PER_M;
        self.bots
            .staff
            .running
            .insert(thread.to_string(), (usd, now_ms()));
        self.staff_hold_to_limits(thread, cx);
    }

    /// `thread` used something: say when a limit is near or reached, and stop who reached one.
    fn staff_hold_to_limits(&mut self, thread: &str, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_of_thread(thread) else {
            return;
        };
        if !self.staff().has(&bot) {
            return self.events_hold_to_limits(&bot, cx);
        }
        self.staff_count_spend();
        let day = today();
        let mut stop: Vec<String> = vec![];
        for who in [bot.as_str(), ALL] {
            let (spent, limit) = self.staff_money(who);
            let what = if spent >= limit {
                "reached"
            } else if spent >= limit * bus::NEAR {
                "near"
            } else {
                continue;
            };
            if what == "reached" {
                match who {
                    ALL => stop = self.staff().members.iter().map(|m| m.bot.clone()).collect(),
                    id => stop.push(id.to_string()),
                }
            }
            if !self.bots.staff.staff.tell_once(who, what, &day) {
                continue;
            }
            let name = match who {
                ALL => "The staff".to_string(),
                id => self.staff_name(id),
            };
            let text = match what {
                "reached" => format!("{name} reached {} for today and stopped", dollars(limit)),
                _ => format!(
                    "{name} spent {} of {} today",
                    dollars(spent),
                    dollars(limit)
                ),
            };
            self.staff_log(Entry {
                kind: Kind::Limit,
                from: "trek".into(),
                to: if who == ALL {
                    String::new()
                } else {
                    who.into()
                },
                text: text.clone(),
                ..Default::default()
            });
            self.staff_alert(text, cx);
        }
        self.staff_save();
        for id in stop {
            self.staff_stop_bot(&id, cx);
        }
        // With what events spent for bots that aren't on the staff, the day's total can be
        // reached before the staff's is.
        self.events_hold_to_limits(&bot, cx);
        cx.notify();
    }

    pub(super) fn staff_alert(&mut self, message: String, cx: &mut Context<Self>) {
        if self.route == Route::Bots && self.bots.staff.open {
            return;
        }
        cx.emit(WorkspaceEvent::Attention {
            message: message.into(),
            thread: format!("{ALERT_PREFIX}{ALERT}"),
            button: Some("Open Staff".into()),
        });
    }

    // ---------- pausing ----------

    /// Stop what bot `id` is doing now, in every one of its threads. Its work for the staff is
    /// held, to be sent again.
    fn staff_stop_bot(&mut self, id: &str, cx: &mut Context<Self>) {
        for t in self.bot_every_thread(id) {
            self.staff_interrupt(&t, cx);
        }
        // Sent and not begun, or held at its provider's own limit: no turn will end for it.
        let idle: Vec<String> = self
            .staff()
            .requests
            .iter()
            .filter(|r| {
                r.open()
                    && r.threads
                        .get(id)
                        .is_none_or(|t| !self.bots.staff.stopping.contains(t))
            })
            .map(|r| r.id.clone())
            .collect();
        for r in idle {
            self.bots.staff.staff.take_back(&r, id);
        }
        self.staff_save();
    }

    /// Stop thread `t`'s turn. On a staff thread its end, stopped, puts what it was on back in
    /// line (`staff_turn_ended`); nothing more is sent there until then.
    pub(super) fn staff_interrupt(&mut self, t: &str, cx: &mut Context<Self>) {
        let in_turn = self.live.get(t).is_some_and(|l| l.turn_started.is_some());
        let paused = self.thread(t).is_some_and(|t| t.paused.is_some());
        if in_turn && self.staff().of_thread(t).is_some() {
            self.bots.staff.stopping.insert(t.to_string());
        }
        self.staff_unpause(t, cx);
        if in_turn || paused || self.thread_state(t) == ThreadState::Working {
            self.interrupt(t, cx);
        }
    }

    /// What thread `t` waits to go on with, at its provider's limit or once the connection is
    /// back, doesn't go by itself. What the owner wrote there meanwhile is theirs again; on a
    /// staff thread it's Trek's own words, which are sent anew when the staff goes on.
    fn staff_unpause(&mut self, t: &str, cx: &mut Context<Self>) {
        let Some(offline) = self.pause(t).map(|p| p.offline) else {
            return;
        };
        if self.staff().of_thread(t).is_some_and(|(r, _)| r.open()) {
            self.update_pause(t, cx, |p| p.queued.clear());
        }
        match offline {
            true => self.end_pause(t, false, cx),
            false => self.cancel_resume(t, cx),
        }
    }

    /// Whether a turn that's due to go on in thread `t` by itself doesn't: its bot does nothing
    /// for now, or its request was stopped. Then it isn't due any more.
    pub(super) fn staff_holds_back(&mut self, t: &str, cx: &mut Context<Self>) -> bool {
        let stopped = (self.staff().of_thread(t)).is_some_and(|(r, _)| r.stopped.is_some());
        let bot = self.bot_of_thread(t);
        let halted = (bot.as_ref()).is_some_and(|b| {
            self.staff_halted(b).is_some()
                || (self.event_thread(t) && self.events_held(b).is_some())
        });
        if !stopped && !halted {
            return false;
        }
        self.staff_unpause(t, cx);
        let request = (self.staff().of_thread(t)).map(|(r, bot)| (r.id.clone(), bot.to_string()));
        if let Some((r, bot)) = request
            && self.bots.staff.staff.take_back(&r, &bot)
        {
            self.staff_save();
        }
        true
    }

    /// Pause staff: every bot on it stops where it is, starts nothing, and takes no message.
    /// What was under way is held until Resume.
    pub fn staff_pause(&mut self, paused: bool, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        if self.staff().paused == paused {
            return;
        }
        let muse = self.bots.staff.word != Word::Owner;
        let staff = &mut self.bots.staff.staff;
        staff.paused = paused;
        staff.muse_paused = paused && muse;
        staff.altered &= paused;
        self.staff_save();
        self.staff_log(Entry {
            kind: if paused { Kind::Paused } else { Kind::Resumed },
            from: "you".into(),
            ..Default::default()
        });
        let members: Vec<String> = self.staff().members.iter().map(|m| m.bot.clone()).collect();
        if paused {
            for id in &members {
                self.staff_stop_bot(id, cx);
            }
            self.events_stop_apart(cx);
        } else {
            // The chat apps their bots answer are read again.
            let chats: Vec<String> = self
                .bots
                .bots
                .iter()
                .filter(|b| {
                    b.link
                        .as_ref()
                        .and_then(|l| l.answers.as_ref())
                        .is_some_and(|a| members.contains(a))
                })
                .map(|b| b.id.clone())
                .collect();
            for id in chats {
                self.gateway_reset(&id);
                self.bot_poll(&id, cx);
            }
            self.staff_pump(cx);
        }
        cx.notify();
    }

    /// Whether `bot` takes nothing now: paused itself, or held with the staff (its own place on
    /// it, or that of the Trek bot that answers for it).
    pub fn bot_halted(&self, bot: &Bot) -> bool {
        bot.paused
            || (bot.trek.is_some() && self.staff_halted(&bot.id).is_some())
            || bot
                .link
                .as_ref()
                .and_then(|l| l.answers.as_ref())
                .is_some_and(|a| self.staff_halted(a).is_some())
    }

    // ---------- a request ----------

    /// The owner asks the staff for `text`.
    pub fn staff_ask(&mut self, text: &str, cx: &mut Context<Self>) -> Result<String, String> {
        self.bots_ensure(cx);
        if let Some(why) = self.staff_waits() {
            return Err(why);
        }
        let others: Vec<(String, String, bool)> = self
            .staff()
            .members
            .iter()
            .filter(|m| Some(&m.bot) != self.staff().lead.as_ref())
            .filter_map(|m| {
                let b = self.bot(&m.bot)?;
                Some((b.name.clone(), m.role.clone(), b.platform != Platform::Trek))
            })
            .collect();
        let muse = self.bots.staff.word != Word::Owner;
        let id =
            (self.bots.staff.staff).ask(text, |t| bus::lead_brief(t, muse, &others), now_ms())?;
        if let Some(r) = self.bots.staff.staff.request_mut(&id) {
            r.muse = muse;
        }
        let lead = self.staff().lead.clone().unwrap_or_default();
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Request,
            request: id.clone(),
            from: "you".into(),
            to: lead,
            trust: if muse { "outside" } else { "owner" }.into(),
            text: text.trim().into(),
            ..Default::default()
        });
        crate::privacy::count_action("staff-request");
        self.staff_pump(cx);
        cx.notify();
        Ok(id)
    }

    /// The owner ends request `id`: its bots stop.
    pub fn staff_stop(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        self.staff_stop_as(id, "You stopped it.", cx);
    }

    /// Muse was turned off, or given another key (`why`): what it had asked of the staff stops, as
    /// the rest of its does.
    pub(super) fn staff_stop_muses(&mut self, why: &str, cx: &mut Context<Self>) {
        let its: Vec<String> = (self.staff().requests.iter())
            .filter(|r| r.muse && r.open())
            .map(|r| r.id.clone())
            .collect();
        for id in its {
            self.staff_stop_as(&id, why, cx);
        }
    }

    fn staff_stop_as(&mut self, id: &str, why: &str, cx: &mut Context<Self>) {
        let Some(r) = self.staff().request(id).filter(|r| r.open()) else {
            return;
        };
        let threads: Vec<String> = r.threads.values().cloned().collect();
        for t in &threads {
            self.staff_unpause(t, cx);
        }
        self.bots.staff.staff.stop(id, why, now_ms());
        if self.seal_locked() {
            self.bots.staff.stopped.push((id.into(), why.into()));
        }
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Failed,
            request: id.into(),
            from: "you".into(),
            why: why.into(),
            ..Default::default()
        });
        for t in threads {
            if self.thread_state(&t) == ThreadState::Working
                || self.live.get(&t).is_some_and(|l| l.turn_started.is_some())
            {
                self.interrupt(&t, cx);
            }
            // The thread was for this request alone, and its agent may have a command running
            // that it never told Trek of. The owner's next word there opens a session again.
            self.stop_session(&t, cx);
        }
        cx.notify();
    }

    /// Go on with request `id`, which a quit cut off.
    pub fn staff_go_on(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        if let Some(r) = self.bots.staff.staff.request_mut(id) {
            r.cut_off = false;
        }
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Resumed,
            request: id.into(),
            from: "you".into(),
            ..Default::default()
        });
        self.staff_pump(cx);
        cx.notify();
    }

    /// The owner's answer to a task that leaves this Mac.
    pub fn staff_allow(&mut self, request: &str, task: &str, yes: bool, cx: &mut Context<Self>) {
        if self.staff_shut(cx) {
            return;
        }
        let Some(t) = self
            .bots
            .staff
            .staff
            .task_mut(request, task)
            .filter(|t| t.stage == Stage::Waiting && !t.allowed)
        else {
            return;
        };
        t.allowed = yes;
        t.held = None;
        let (to, text) = (t.to.clone(), t.text.clone());
        self.staff_log(Entry {
            kind: if yes { Kind::Allowed } else { Kind::Declined },
            request: request.into(),
            task: task.into(),
            from: "you".into(),
            to,
            text,
            ..Default::default()
        });
        if !yes {
            self.bots.staff.staff.declined(request, task, now_ms());
        }
        self.staff_save();
        self.staff_pump(cx);
        cx.notify();
    }

    /// Whether the lead goes on without task `task`: it's marked as not answered.
    pub fn staff_skip(&mut self, request: &str, task: &str, cx: &mut Context<Self>) {
        let thread = self.staff().request(request).and_then(|r| {
            let t = r.task(task).filter(|t| t.stage == Stage::Sent)?;
            r.threads.get(&t.to).cloned()
        });
        self.staff_task_failed(request, task, "The owner went on without it.", cx);
        if let Some(t) = thread {
            self.staff_interrupt(&t, cx);
        }
        self.staff_pump(cx);
        cx.notify();
    }

    /// Tasks that wait on the owner: to leave this Mac, to go on after a quit. And drafts of
    /// posts.
    pub fn staff_waiting(&self) -> usize {
        if self.staff().paused {
            return 0;
        }
        self.staff()
            .requests
            .iter()
            .filter(|r| r.open())
            .map(|r| {
                usize::from(r.cut_off)
                    + r.tasks
                        .iter()
                        .filter(|t| t.held.as_deref() == Some(LEAVES))
                        .count()
            })
            .sum::<usize>()
            + self.staff().drafts.len()
    }

    /// How much of [`Self::staff_needs_you`] is the digest's and its drafts': what strangers
    /// wrote is in them, so Muse isn't shown them.
    pub(super) fn digest_needs_you(&self) -> usize {
        let s = self.staff();
        let asks = |t: &String| self.thread_state(t) == ThreadState::NeedsApproval;
        match s.digest_open().filter(|_| !s.paused) {
            Some(r) => {
                usize::from(r.cut_off)
                    + (r.tasks.iter())
                        .filter(|t| t.held.as_deref() == Some(LEAVES))
                        .count()
                    + r.threads.values().filter(|t| asks(t)).count()
                    + s.drafts.len()
            }
            None if s.paused => 0,
            None => s.drafts.len(),
        }
    }

    /// Whether message `id` of a routine's is its answer to a digest: like the digest, not for
    /// Muse.
    pub(super) fn digest_answer(&self, id: &str) -> bool {
        let Some(event) = bots::reply::event_of(id) else {
            return false;
        };
        (self.staff().requests.iter().filter(|r| r.digest.is_some()))
            .flat_map(|r| &r.tasks)
            .any(|t| t.event.as_deref() == Some(event))
    }

    /// Everything of the staff's that waits on the owner: that, and its bots' own cards.
    pub fn staff_needs_you(&self) -> usize {
        if self.staff().paused {
            return 0;
        }
        self.staff_waiting()
            + self
                .staff()
                .requests
                .iter()
                .flat_map(|r| r.threads.values())
                .filter(|t| self.thread_state(t) == ThreadState::NeedsApproval)
                .count()
    }

    /// Whether a task's hold is one the owner answers.
    pub fn staff_asks(held: Option<&str>) -> bool {
        held == Some(LEAVES)
    }

    /// Why nothing can be sent to bot `id` now, in words for the owner.
    fn staff_hold(&self, id: &str) -> Option<String> {
        self.staff_halted(id).or_else(|| {
            self.bot(id)
                .filter(|b| b.paused)
                .map(|b| format!("{} is paused. Resume it to go on.", b.name))
        })
    }

    /// Send whatever can go: the lead's next message, and each task whose bot is free. What
    /// can't yet says why.
    pub(super) fn staff_pump(&mut self, cx: &mut Context<Self>) {
        if self.staff().paused || self.staff_waits().is_some() {
            return;
        }
        let names = self.staff_names();
        let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| "A bot".into());
        let open: Vec<String> = self
            .staff()
            .requests
            .iter()
            .filter(|r| r.open() && !r.cut_off)
            .map(|r| r.id.clone())
            .collect();
        for id in open {
            self.bots.staff.staff.settle(&id, name);
            let Some(r) = self.staff().request(&id).cloned() else {
                continue;
            };
            if r.stage == LeadStage::Waiting {
                let hold = self.staff_hold(&r.lead);
                let say = hold.is_none().then(|| r.say.clone());
                if let Some(q) = self.bots.staff.staff.request_mut(&id) {
                    q.held = hold;
                }
                if let Some(say) = say
                    && !self.staff_stopping(&r.threads, &r.lead)
                {
                    match self.staff_send_to(&id, &r.lead, &say, cx) {
                        Ok(()) => {
                            if let Some(q) = self.bots.staff.staff.request_mut(&id) {
                                q.stage = LeadStage::Sent;
                                q.lead_by = Some(now_ms() + bus::DEADLINE_MS);
                            }
                        }
                        Err(why) => {
                            self.staff_ended_badly(&id, &why, cx);
                            continue;
                        }
                    }
                }
            }
            for t in r.tasks.iter().filter(|t| t.stage == Stage::Waiting) {
                // One at a time for each bot: the next goes when it's answered.
                let busy = self.staff().request(&id).is_some_and(|r| {
                    r.tasks
                        .iter()
                        .any(|o| o.to == t.to && o.stage == Stage::Sent)
                }) || self.staff_stopping(&r.threads, &t.to);
                if busy {
                    continue;
                }
                let hold = self.staff_hold(&t.to);
                let grok = self
                    .bot(&t.to)
                    .is_some_and(|b| b.platform == Platform::GrokBot);
                let hold = hold.or_else(|| {
                    if !grok {
                        return None;
                    }
                    // What the lead writes may hold what it read here, or in an answer, and
                    // what's sent can't be called back.
                    if !t.allowed {
                        return Some(LEAVES.to_string());
                    }
                    let (runs, first) = self.staff_grok_hour();
                    (runs >= bus::GROK_HOUR).then(|| {
                        let mins = first
                            .map_or(60, |at| (at + bus::HOUR_MS - now_ms()).max(0) / 60_000 + 1);
                        format!(
                            "{} Grok Bot runs started this hour. It goes in {mins} min.",
                            bus::GROK_HOUR
                        )
                    })
                });
                if let Some(why) = hold {
                    let new = t.held.as_ref() != Some(&why);
                    if let Some(q) = self.bots.staff.staff.task_mut(&id, &t.id) {
                        q.held = Some(why.clone());
                    }
                    if new && why == LEAVES {
                        let alert = match r.digest.is_some() {
                            true => "A product digest is ready for you to look at".to_string(),
                            false => {
                                format!("{} wants to send {} a task", name(&r.lead), name(&t.to))
                            }
                        };
                        self.staff_alert(alert, cx);
                    }
                    continue;
                }
                let sent = match grok {
                    true => self.staff_run(&id, &t.id, &t.to, &t.text, cx),
                    false => {
                        let say = match r.digest.is_some() {
                            true => bus::digest_brief(&t.text),
                            false => {
                                let role = self.staff().role(&t.to);
                                bus::task_brief(&name(&r.lead), &t.text, r.care())
                                    + &bus::drafts_note(role)
                            }
                        };
                        self.staff_send_to(&id, &t.to, &say, cx)
                    }
                };
                match sent {
                    Ok(()) => {
                        self.bots.staff.staff.sent(&id, &t.id, now_ms());
                    }
                    Err(why) => self.staff_task_failed(&id, &t.id, &why, cx),
                }
            }
            // One that couldn't be sent may have been the last the lead waited on.
            let ready = self.staff().request(&id).is_some_and(|r| {
                r.open() && r.stage == LeadStage::Asked && r.tasks.iter().all(|t| t.stage.over())
            });
            if ready {
                cx.spawn(async move |this, cx| {
                    let _ = this.update(cx, |ws, cx| ws.staff_pump(cx));
                })
                .detach();
            }
        }
        self.staff_save();
        cx.notify();
    }

    fn staff_stopping(
        &self,
        threads: &std::collections::BTreeMap<String, String>,
        bot: &str,
    ) -> bool {
        threads
            .get(bot)
            .is_some_and(|t| self.bots.staff.stopping.contains(t))
    }

    /// Send `say` to Trek bot `bot` in its thread for `request`, starting that thread with who
    /// the bot is when it's the first.
    fn staff_send_to(
        &mut self,
        request: &str,
        bot: &str,
        say: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let Some(b) = self.bot(bot).cloned() else {
            return Err("It isn't in Trek any more.".into());
        };
        let Some(trek) = b.trek.clone() else {
            return Err("It isn't one of Trek's bots.".into());
        };
        // Its agent may have been changed since it was made the lead.
        if self.staff().request(request).is_some_and(|r| r.lead == bot)
            && let Some(why) = self.staff_cant_lead(&b)
        {
            return Err(why);
        }
        let r = self
            .staff()
            .request(request)
            .ok_or("That request is over.")?;
        let title = format!("Staff: {} · {}", b.name, short(&r.text, 48));
        let (care, lead) = (r.care().is_some(), r.lead == bot);
        let thread = r
            .threads
            .get(bot)
            .filter(|t| self.thread(t).is_some())
            .cloned();
        if let Some(thread) = thread {
            if let Some(why) = self.bot_apply_prefs(&b, &thread, cx).or_else(|| {
                (self.thread(&thread)).and_then(|t| Self::bot_refusal(&t.agent, t.cwd.as_deref()))
            }) {
                return Err(why);
            }
            self.staff_hold_to_access(&thread, cx);
            self.send_as(&thread, say.into(), vec![], Some(FollowUp::Queue), cx);
            return Ok(());
        }
        let Some(mut prefs) = self.bot_thread_prefs(bot, &trek, cx) else {
            return Err(self
                .bots
                .errors
                .get(bot)
                .cloned()
                .unwrap_or_else(|| "It can't run here.".into()));
        };
        if care || lead {
            prefs.hand_holding = HandHolding::Supervised;
        }
        let memory = self.bot_memory_brief(bot);
        let first = trek.first_message_remembering(&b.name, &memory, say);
        let thread = self
            .make_thread(
                trek.project.clone(),
                prefs,
                &first,
                false,
                move |t| {
                    t.title = title;
                    t.kept_from_muse = true;
                },
                cx,
            )
            .map_err(|e| format!("Its thread didn't start: {e}"))?;
        // Known as the staff's before its session starts: what it's given depends on it.
        if let Some(r) = self.bots.staff.staff.request_mut(request) {
            r.threads.insert(bot.to_string(), thread.clone());
        }
        if care || lead {
            self.bots.staff.narrowed.insert(thread.clone());
        }
        self.staff_save();
        self.bot_note(bot, "Was given a task by the staff", false);
        self.send_to(&thread, first, vec![], cx);
        Ok(())
    }

    /// `thread` runs at what its bot may do there now: a level or rules narrowed since its
    /// session started (an answer came in) take a new session.
    fn staff_hold_to_access(&mut self, thread: &str, cx: &mut Context<Self>) {
        let Some(bot) = self.thread_bot(thread) else {
            return;
        };
        let level = bot.access.level();
        let other = self.thread(thread).is_some_and(|t| t.hand_holding != level);
        // At the same level it may still hold what it was allowed for the session before.
        let narrower = bot.asks_all && self.bots.staff.narrowed.insert(thread.to_string());
        if !other && !narrower {
            return;
        }
        self.mutate_thread(thread, cx, |t| t.hand_holding = level);
        self.staff_end_session(thread);
    }

    /// Start a run of Grok Bot routine `bot` with task `task`.
    fn staff_run(
        &mut self,
        request: &str,
        task: &str,
        bot: &str,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let from = self
            .staff()
            .request(request)
            .map(|r| self.staff_name(&r.lead))
            .unwrap_or_default();
        let Some(b) = self.bot(bot).cloned() else {
            return Err("It isn't in Trek any more.".into());
        };
        if b.replies.is_none() {
            return Err("Its Replies are off, so no answer could come back.".into());
        }
        // Nothing Trek holds in secret leaves with it.
        let known = trek_core::session_secrets::known();
        let text = trek_core::session_secrets::scrub(text, &known);
        let digest = (self.staff().request(request)).is_some_and(|r| r.digest.is_some());
        let text = match digest {
            // As the owner was shown it, to the letter.
            true => text.into_owned(),
            // Said in the note too: a routine may take every note for the owner's own word.
            false => format!(
                "{from}, one of the owner's bots, asks (not the owner in person):\n\n{text}{}",
                bus::drafts_note(self.staff().role(bot))
            ),
        };
        let event = bots::reply::event_id();
        if let Some(t) = self.bots.staff.staff.task_mut(request, task) {
            t.event = Some(event.clone());
        }
        self.bot_send_out(
            &b,
            None,
            text,
            vec![],
            Some(bots::StaffTask {
                event,
                from,
                request: request.to_string(),
                task: task.to_string(),
            }),
            false,
            cx,
        )
    }

    /// A routine's run for the staff didn't start.
    pub(super) fn staff_run_failed(
        &mut self,
        run: &bots::StaffTask,
        why: &str,
        cx: &mut Context<Self>,
    ) {
        self.staff_task_failed(&run.request, &run.task, why, cx);
        self.bots.staff.staff.digest_lost(&run.request, now_ms());
        self.staff_pump(cx);
    }

    /// Signed answers came back from a routine: those to the staff's runs go to the lead.
    /// Returns whether they all were.
    pub(super) fn staff_replies(&mut self, messages: &[Message], cx: &mut Context<Self>) -> bool {
        let (mut any, mut all) = (false, true);
        for m in messages.iter().filter(|m| m.author == Author::Bot) {
            let Some(event) = bots::reply::event_of(&m.id) else {
                continue;
            };
            let Some((r, t, bot)) = self.staff().requests.iter().find_map(|r| {
                let t = r.tasks.iter().find(|t| t.event.as_deref() == Some(event))?;
                Some((r.id.clone(), t.id.clone(), t.to.clone()))
            }) else {
                all = false;
                continue;
            };
            any |= self.staff_task_answered(&r, &t, &bot, &m.text, true, cx);
        }
        if any {
            self.staff_pump(cx);
        }
        all
    }

    fn staff_task_answered(
        &mut self,
        request: &str,
        task: &str,
        bot: &str,
        text: &str,
        outside: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self
            .bots
            .staff
            .staff
            .answered(request, task, text, outside, now_ms())
        {
            return false;
        }
        self.staff_save();
        let lead = self
            .staff()
            .request(request)
            .map(|r| r.lead.clone())
            .unwrap_or_default();
        self.staff_log(Entry {
            kind: Kind::Answer,
            request: request.into(),
            task: task.into(),
            from: bot.into(),
            to: lead,
            trust: if outside { "outside" } else { "staff" }.into(),
            text: text.into(),
            ..Default::default()
        });
        self.staff_take_drafts(bot, request, text, cx);
        true
    }

    fn staff_task_failed(&mut self, request: &str, task: &str, why: &str, cx: &mut Context<Self>) {
        let bot = self
            .staff()
            .request(request)
            .and_then(|r| r.task(task))
            .map(|t| t.to.clone())
            .unwrap_or_default();
        if !self.bots.staff.staff.failed(request, task, why, now_ms()) {
            return;
        }
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Failed,
            request: request.into(),
            task: task.into(),
            from: bot,
            why: why.into(),
            ..Default::default()
        });
        cx.notify();
    }

    /// The lead itself came to nothing: so does the request.
    fn staff_ended_badly(&mut self, request: &str, why: &str, cx: &mut Context<Self>) {
        let lead = self
            .staff()
            .request(request)
            .map(|r| r.lead.clone())
            .unwrap_or_default();
        if !self.bots.staff.staff.stop(request, why, now_ms()) {
            return;
        }
        self.staff_save();
        self.staff_log(Entry {
            kind: Kind::Failed,
            request: request.into(),
            from: lead.clone(),
            why: why.into(),
            ..Default::default()
        });
        self.staff_alert(format!("{} stopped: {why}", self.staff_name(&lead)), cx);
        cx.notify();
    }

    /// Thread `thread`'s turn ended. What the staff was waiting on there has its answer, or
    /// hasn't; work Trek stopped goes back in line.
    pub(super) fn staff_turn_ended(
        &mut self,
        thread: &str,
        interrupted: bool,
        paused: bool,
        cx: &mut Context<Self>,
    ) {
        let stopping = self.bots.staff.stopping.remove(thread);
        let Some((r, bot)) = self.staff().of_thread(thread) else {
            return;
        };
        let (request, bot, lead) = (r.id.clone(), bot.to_string(), r.lead.clone());
        if !r.open() {
            return;
        }
        if stopping && interrupted {
            self.bots.staff.staff.take_back(&request, &bot);
            self.staff_save();
            // Resumed, or allowed more, while it was stopping.
            self.staff_pump(cx);
            return;
        }
        // Stopped at its provider's limit: it answers when it goes on.
        if paused {
            return;
        }
        let failed = self
            .thread(thread)
            .is_some_and(|t| t.run_state == RunState::Failed);
        let why = if interrupted {
            Some("It was stopped.")
        } else if failed {
            Some("Its thread failed.")
        } else {
            None
        };
        let items = self.bot_transcript(thread);
        if bot == lead {
            if r.stage != LeadStage::Sent {
                return;
            }
            let Some(said) = answer_to(&items, &r.say) else {
                return;
            };
            if let Some(why) = why {
                return self.staff_ended_badly(&request, why, cx);
            }
            if self.bots.staff.staff.lead_ended(&request, &said, now_ms()) {
                self.staff_log(Entry {
                    kind: Kind::Report,
                    request: request.clone(),
                    from: bot.clone(),
                    to: "you".into(),
                    trust: "staff".into(),
                    text: said,
                    ..Default::default()
                });
                self.staff_alert(format!("{} reported back", self.staff_name(&bot)), cx);
            }
        } else {
            let Some(t) = r
                .tasks
                .iter()
                .find(|t| t.to == bot && t.stage == Stage::Sent)
                .cloned()
            else {
                return;
            };
            let Some(said) = answer_to(&items, &t.text) else {
                return;
            };
            match why {
                Some(why) => self.staff_task_failed(&request, &t.id, why, cx),
                None if said.is_empty() => {
                    self.staff_task_failed(&request, &t.id, "It said nothing.", cx)
                }
                None => {
                    self.staff_task_answered(&request, &t.id, &bot, &said, false, cx);
                }
            }
        }
        self.staff_save();
        self.staff_pump(cx);
    }

    /// The watch (every `bots::TICK`): tasks out of time, held ones whose limit has passed.
    pub(super) fn staff_tick(&mut self, cx: &mut Context<Self>) {
        if self.staff_waits().is_some() {
            return;
        }
        self.digest_tick(cx);
        if self.staff().requests.iter().all(|r| !r.open()) || self.staff().paused {
            return;
        }
        self.staff_tick_leads(cx);
        self.staff_count_spend();
        let now = now_ms();
        let mut late = vec![];
        for r in self.staff().requests.iter().filter(|r| r.open()) {
            for t in r.tasks.iter().filter(|t| t.stage == Stage::Sent) {
                let Some(deadline) = t.deadline else { continue };
                let thread = r.threads.get(&t.to).cloned();
                let asks = thread
                    .as_ref()
                    .is_some_and(|t| self.thread_state(t) == ThreadState::NeedsApproval);
                if asks {
                    // Its time doesn't run while it waits on the owner.
                    late.push((
                        r.id.clone(),
                        t.id.clone(),
                        None,
                        deadline.max(now + 600_000),
                    ));
                } else if deadline < now {
                    late.push((r.id.clone(), t.id.clone(), Some(thread), 0));
                }
            }
        }
        for (r, t, over, deadline) in late {
            match over {
                None => {
                    if let Some(t) = self.bots.staff.staff.task_mut(&r, &t) {
                        t.deadline = Some(deadline);
                    }
                }
                Some(thread) => {
                    self.staff_task_failed(&r, &t, "It didn't answer within an hour.", cx);
                    if let Some(t) = thread {
                        self.staff_interrupt(&t, cx);
                    }
                }
            }
        }
        self.staff_pump(cx);
    }

    /// A lead's turn has an hour too, or it could go on reading, and spending, without end.
    fn staff_tick_leads(&mut self, cx: &mut Context<Self>) {
        let now = now_ms();
        let due: Vec<(String, String)> = self
            .staff()
            .requests
            .iter()
            .filter(|r| r.open() && r.stage == LeadStage::Sent)
            .filter(|r| r.lead_by.is_some_and(|by| by < now))
            .filter_map(|r| Some((r.id.clone(), r.threads.get(&r.lead)?.clone())))
            .collect();
        for (request, thread) in due {
            // It waits on the owner, or on its provider's limit.
            if self.thread_state(&thread) == ThreadState::NeedsApproval
                || self.thread(&thread).is_some_and(|t| t.paused.is_some())
            {
                if let Some(r) = self.bots.staff.staff.request_mut(&request) {
                    r.lead_by = Some(now + 600_000);
                }
                continue;
            }
            self.staff_ended_badly(&request, "It didn't finish within an hour.", cx);
            self.staff_interrupt(&thread, cx);
        }
    }

    // ---------- the lead's tools (`trek_ipc::staff`) ----------

    /// A `staff_*` call from `call.thread`'s agent. Only the lead, on a request, is answered;
    /// anyone else's hand-off is refused, and the trail says so.
    pub(super) fn staff_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let result = self.staff_answer(&call.thread, &call.method, &call.params, cx);
        self.staff_note_refusal(&call, &result);
        let _ = call.reply.try_send(Reply::Done(result));
    }

    /// A hand-off refused before it got as far as the rules ([`Staff::hand`], whose refusals are
    /// logged with their task) is in the trail too.
    fn staff_note_refusal(&mut self, call: &Call, result: &Result<Value, String>) {
        let Err(why) = result else { return };
        let Some(bot) = self.bot_of_thread(&call.thread) else {
            return;
        };
        let said = self.bots.staff.refused.take();
        if call.method != trek_ipc::staff::SEND || said.as_ref() == Some(why) {
            return;
        }
        let text = |k: &str| {
            call.params
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        self.staff_log(Entry {
            kind: Kind::Refused,
            request: self
                .staff()
                .of_thread(&call.thread)
                .map(|(r, _)| r.id.clone())
                .unwrap_or_default(),
            from: bot,
            text: format!("To {}: {}", short(&text("to"), 60), text("task")),
            why: why.clone(),
            ..Default::default()
        });
    }

    fn staff_answer(
        &mut self,
        thread: &str,
        method: &str,
        params: &Value,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        let Some((r, bot)) = self.staff().of_thread(thread) else {
            return Err(match self.bot_of_thread(thread) {
                Some(_) => "These tools work on a request the owner made in Staff. Say what you'd ask for, and they can ask there.".into(),
                None => "Only the lead of the owner's bots has these tools.".into(),
            });
        };
        let (request, bot, lead) = (r.id.clone(), bot.to_string(), r.lead.clone());
        match method {
            trek_ipc::staff::SEND => {
                let text = |k: &str| params.get(k).and_then(Value::as_str).unwrap_or_default();
                let (to, task) = (text("to").trim().to_string(), text("task").to_string());
                let target = self.staff_named(&to)?;
                let turn = self
                    .staff()
                    .request(&request)
                    .is_some_and(|r| r.stage == LeadStage::Sent);
                if bot == lead && !turn {
                    return Err("This request isn't waiting on you: end your turn.".into());
                }
                if let Some(b) = self.bot(&target)
                    && b.platform == Platform::GrokBot
                    && b.replies.is_none()
                {
                    return Err(format!("{} can't answer: its Replies are off.", b.name));
                }
                let handed = self
                    .bots
                    .staff
                    .staff
                    .hand(&request, &bot, &target, &task, now_ms());
                let id = match handed {
                    Ok(id) => id,
                    Err(no) => {
                        tracing::info!("staff: refused a task ({:?})", no.guard);
                        self.staff_log(Entry {
                            kind: Kind::Refused,
                            request,
                            from: bot.clone(),
                            to: target,
                            text: task,
                            why: no.why.clone(),
                            ..Default::default()
                        });
                        if matches!(no.guard, Guard::Loop | Guard::NotLead) {
                            self.bot_note(&bot, "Tried to hand work on: Trek refused it", true);
                        }
                        cx.notify();
                        self.bots.staff.refused = Some(no.why.clone());
                        return Err(no.why);
                    }
                };
                self.staff_save();
                self.staff_log(Entry {
                    kind: Kind::Task,
                    request: request.clone(),
                    task: id.clone(),
                    from: bot,
                    to: target.clone(),
                    trust: "staff".into(),
                    text: task,
                    ..Default::default()
                });
                self.staff_pump(cx);
                let held = self
                    .staff()
                    .request(&request)
                    .and_then(|r| r.task(&id))
                    .and_then(|t| t.held.clone());
                Ok(json!({
                    "task": id,
                    "to": self.staff_name(&target),
                    "status": if held.is_some() { "waiting" } else { "sent" },
                    "why": held,
                    "note": "Send the rest of the parts, then end your turn: their answers come to you together.",
                }))
            }
            _ if bot != lead => Err("Only the lead has these tools.".into()),
            trek_ipc::staff::READ => {
                let names = self.staff_names();
                let read = self
                    .staff()
                    .request(&request)
                    .map(|r| {
                        bus::reread(r, |id| {
                            names.get(id).cloned().unwrap_or_else(|| "A bot".into())
                        })
                    })
                    .unwrap_or_default();
                Ok(match read.is_empty() {
                    true => json!("You haven't asked anyone yet."),
                    false => json!(read.join("\n\n")),
                })
            }
            _ => Ok(self.staff_status()),
        }
    }

    /// The bot on the staff called `name` (or with that id).
    fn staff_named(&self, name: &str) -> Result<String, String> {
        let found: Vec<String> = self
            .staff()
            .members
            .iter()
            .filter(|m| {
                m.bot == name
                    || self
                        .bot(&m.bot)
                        .is_some_and(|b| b.name.trim().eq_ignore_ascii_case(name))
            })
            .map(|m| m.bot.clone())
            .collect();
        match &found[..] {
            [one] => Ok(one.clone()),
            [] => Err(format!(
                "Nobody on the staff is called “{}”. staff_status lists who is.",
                short(name, 60)
            )),
            _ => Err("Two on the staff have that name: the owner can rename one.".into()),
        }
    }

    fn staff_status(&self) -> Value {
        let needing = self.threads_calling();
        let who: Vec<Value> = self
            .staff()
            .members
            .iter()
            .filter_map(|m| {
                let b = self.bot(&m.bot)?;
                let mut v = json!({
                    "name": b.name,
                    "role": m.role,
                    "status": self.bot_status(b, &needing).label(),
                    "outside": b.platform != Platform::Trek,
                });
                if b.trek.is_some() {
                    let (spent, limit) = self.staff_money(&b.id);
                    v["today"] = json!(format!("{} of {}", dollars(spent), dollars(limit)));
                }
                Some(v)
            })
            .collect();
        let (spent, limit) = self.staff_money(ALL);
        json!({
            "staff": who,
            "today": format!("{} of {}", dollars(spent), dollars(limit)),
            "grok_runs_this_hour": format!("{} of {}", self.staff_grok_hour().0, bus::GROK_HOUR),
            "waiting_on_the_owner": self.staff_waiting(),
            "paused": self.staff().paused,
        })
    }

    /// As if bot `name` had just used `usd` dollars of its agent's, for tests and the verify
    /// verbs (`bots staff spent`).
    #[doc(hidden)]
    pub fn staff_spent(
        &mut self,
        name: &str,
        usd: f64,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let apart = self.bot(name).map(|b| b.id.clone());
        let id = self.staff_named(name).or_else(|e| apart.ok_or(e))?;
        let thread = self
            .bot_staff_threads(&id)
            .pop()
            .or_else(|| {
                let t = self.bot(&id)?.trek.as_ref()?;
                t.threads.last().cloned()
            })
            .ok_or("it has no thread yet")?;
        let tokens = trek_core::TokenUsage::default();
        let cost = Some(trek_core::UsageCost::reported(usd));
        self.record_usage(&thread, vec![(None, tokens, cost)]);
        self.staff_usage_kept(&thread, cx);
        Ok(())
    }

    /// For the isolated app: no staff, with what an earlier run left working or waiting stopped
    /// and put away, so nothing after it waits on it.
    #[cfg(feature = "shots")]
    pub fn staff_demo_clear(&mut self, cx: &mut Context<Self>) {
        let staff = self.staff();
        let threads: HashSet<String> = staff
            .requests
            .iter()
            .flat_map(|r| r.threads.values())
            .chain(staff.past.keys())
            .cloned()
            .collect();
        self.bots.staff = StaffState::default();
        self.staff_save();
        for t in threads {
            self.archive_quietly(&t, cx);
        }
        cx.notify();
    }

    /// The demo's staff (`bots demo` first): Maple leads Wren, Quill, Juniper and the routine.
    /// `busy`: with one request done and one under way, made up, nothing sent to an agent: Wren
    /// has answered, Quill is writing, Juniper needs an approval and the routine's task waits
    /// for the owner's OK.
    #[cfg(feature = "shots")]
    pub fn staff_demo(&mut self, busy: bool, cx: &mut Context<Self>) -> Result<(), String> {
        use super::bots::DemoEnd;
        use trek_core::store::ToolStatus;
        let who = |ws: &Self, name: &str| {
            ws.bots
                .bots
                .iter()
                .find(|b| b.name == name)
                .map(|b| b.id.clone())
                .ok_or_else(|| format!("no demo bot called {name}: run `bots demo` first"))
        };
        let maple = who(self, "Maple")?;
        let wren = who(self, "Wren")?;
        let quill = who(self, "Quill")?;
        let juniper = who(self, "Juniper")?;
        let brief = who(self, "Lead: morning brief").or_else(|_| who(self, "Scout"))?;
        // Only the lead is called one here.
        if let Some(b) = self.bots.bots.iter_mut().find(|b| b.id == brief) {
            b.name = "Scout".into();
        }
        let member = |bot: &String, role: &str| Member {
            bot: bot.clone(),
            role: role.into(),
        };
        // Nothing of an earlier run's.
        self.staff_demo_clear(cx);
        self.staff_set(
            &maple,
            vec![
                member(&maple, LEAD_ROLE),
                member(&wren, bus::ROLES[0]),
                member(&quill, bus::ROLES[1]),
                member(&juniper, bus::ROLES[2]),
                member(&brief, bus::ROLES[2]),
            ],
            cx,
        )?;
        self.open_staff(cx);
        if !busy {
            return Ok(());
        }
        let (now, min) = (now_ms(), 60_000);
        let task = |to: &String, text: &str, ago: i64, stage: Stage, answer: &str| bus::Task {
            id: format!("t-demo-{ago}"),
            to: to.clone(),
            text: text.into(),
            at: now - ago * min,
            deadline: (stage == Stage::Sent).then_some(now + bus::DEADLINE_MS),
            told: stage.over(),
            answer: answer.into(),
            stage,
            ..Default::default()
        };
        let done = bus::Request {
            id: "r-demo-1".into(),
            at: now - 190 * min,
            text: "Which of last week's bug reports are the same bug?".into(),
            lead: maple.clone(),
            stage: LeadStage::Over,
            tasks: vec![task(
                &juniper,
                "Group last week's reports by cause.",
                189,
                Stage::Answered,
                "Five are the sidebar crash.",
            )],
            report: "Five of the nine are the same sidebar crash on macOS 27. The other four are separate.".into(),
            ended: Some(now - 181 * min),
            ..Default::default()
        };
        let asks = [
            (
                &wren,
                "List what people asked for most since the last release, with how many asked.",
                9,
                Stage::Answered,
                "Windows signing (14 people), faster reopening (9) and bots that share work (6).",
            ),
            (
                &quill,
                "Write the announcement: three short paragraphs for people who already use Trek.",
                8,
                Stage::Sent,
                "",
            ),
            (
                &juniper,
                "Check that every link on the download page works.",
                7,
                Stage::Sent,
                "",
            ),
            (
                &brief,
                "Look for public posts about Windows signing in desktop apps this week. Give the three most useful, with links.",
                3,
                Stage::Waiting,
                "",
            ),
        ];
        let mut open = bus::Request {
            id: "r-demo-2".into(),
            at: now - 10 * min,
            text: "Get the next release ready to announce: what people asked for, the post, and a check of the download page.".into(),
            lead: maple.clone(),
            stage: LeadStage::Asked,
            tasks: asks
                .iter()
                .map(|(to, text, ago, stage, answer)| task(to, text, *ago, stage.clone(), answer))
                .collect(),
            ..Default::default()
        };
        if let Some(t) = open.tasks.last_mut() {
            t.held = Some(LEAVES.into());
        }
        type Steps = Vec<(&'static str, ToolStatus)>;
        let threads: [(&String, &str, Steps, &str, DemoEnd, i64); 4] = [
            (
                &maple,
                open.text.as_str(),
                vec![("Asked Wren, Quill and Juniper", ToolStatus::Done)],
                "I've asked Wren, Quill and Juniper.",
                DemoEnd::Seen,
                10,
            ),
            (
                &wren,
                asks[0].1,
                vec![("Read 41 issues and 23 messages", ToolStatus::Done)],
                asks[0].4,
                DemoEnd::Seen,
                9,
            ),
            (
                &quill,
                asks[1].1,
                vec![
                    ("Read the last three announcements", ToolStatus::Done),
                    ("Writing announcement.md", ToolStatus::Running),
                ],
                "",
                DemoEnd::Working,
                8,
            ),
            (
                &juniper,
                asks[2].1,
                vec![("Read the download page", ToolStatus::Done)],
                "",
                DemoEnd::Asks("Run script/site/links.sh"),
                7,
            ),
        ];
        let mut made = vec![];
        for (bot, ask, steps, answer, end, ago) in threads {
            let title = format!(
                "Staff: {} · {}",
                self.staff_name(bot),
                short(&open.text, 48)
            );
            let first = ask.to_string();
            if let Some(t) = self.demo_thread(title, first, steps, answer, end, now - ago * min, cx)
            {
                made.push((bot.clone(), t));
            }
        }
        open.threads.extend(made);
        let line = |kind, from: &String, to: &String, trust: &str, text: &str, why: &str| Entry {
            kind,
            request: "r-demo-2".into(),
            from: from.clone(),
            to: to.clone(),
            trust: trust.into(),
            text: text.into(),
            why: why.into(),
            ..Default::default()
        };
        let you = "you".to_string();
        let mut lines = vec![line(Kind::Request, &you, &maple, "owner", &open.text, "")];
        for (to, text, ..) in &asks[..3] {
            lines.push(line(Kind::Task, &maple, to, "staff", text, ""));
        }
        lines.push(line(Kind::Answer, &wren, &maple, "staff", asks[0].4, ""));
        lines.push(line(
            Kind::Refused,
            &quill,
            &wren,
            "",
            "Can you check the numbers again?",
            "Only the lead hands out work.",
        ));
        lines.push(line(Kind::Task, &maple, &brief, "staff", asks[3].1, ""));
        self.bots.staff.staff.requests = vec![done, open];
        self.staff_save();
        for l in lines {
            self.staff_log(l);
        }
        cx.notify();
        Ok(())
    }

    /// Where the trail's CSV goes when the owner exports it: Downloads, or the data folder.
    /// Off the main thread, as it waits for what's still being written.
    pub fn staff_export(&self, cx: &mut Context<Self>) -> Task<std::io::Result<PathBuf>> {
        cx.background_executor().spawn(async {
            let name = format!("trek-staff-trail-{}.csv", today());
            let path = trek_core::paths::home().join("Downloads").join(name);
            trek_private::write(&path, trail::csv().as_bytes())?;
            Ok(path)
        })
    }
}

/// An agent whose tokens cost nothing: models on this computer, and the mock.
fn free(agent: &AgentId) -> bool {
    matches!(agent, AgentId::Direct(p)
        if trek_core::catalog::is_mock(p) || trek_core::catalog::is_local_provider(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        }
    }

    #[test]
    fn an_answer_is_what_was_said_last_since_the_task() {
        let says = |t: &str| Item::Assistant { text: t.into() };
        let items = vec![
            user("You are Quill.\n\nNow: Maple asks:\n\nDraft the notes"),
            says("Looking."),
            // The owner steered it meanwhile: it's still that task's answer.
            user("keep it short"),
            says("Done."),
        ];
        assert_eq!(
            answer_to(&items, "Draft the notes").as_deref(),
            Some("Done.")
        );
        assert_eq!(answer_to(&items, "Something else"), None);
    }
}
