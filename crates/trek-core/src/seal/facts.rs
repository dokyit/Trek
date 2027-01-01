//! What the list ([`super::Seals`]) holds, and what comes of comparing Trek's files with it: what
//! Trek runs on, and what waits for the owner.
//!
//! Where a file and the list differ, the list decides and the file's own version is kept, to be
//! taken or dropped by the owner: nothing of theirs is deleted for not matching.

use crate::bots::Config;
use crate::bots::access::{self, Access, Grant};
use crate::bots::events::{On, Watch};
use crate::bots::gateway::Person;
use crate::bots::group::Group;
use crate::bots::store::{Bot, TrekBot};
use crate::permission_rules::{PermissionRule, RuleAction};
use crate::settings::{OtherThreads, Settings};
use crate::types::HandHolding;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use trek_i18n::{Said, said};

/// A phone, or another machine, that may connect.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phone {
    pub id: String,
    /// The hash of its token, as `devices.json` has it: a device kept under its own name with
    /// someone else's token is another device.
    pub token: String,
}

/// Everything that decides who may say yes, and what a bot or a thread may do unasked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub phones: Vec<Phone>,
    /// Each bot, without what changes by itself ([`deciding`]).
    pub bots: Vec<Bot>,
    pub groups: Vec<Chat>,
    pub permissions: Permissions,
    pub threads: Threads,
}

impl Record {
    /// Put the phones, bots, groups and threads of `more`, which is newer, on the list too.
    /// Whether that changed it.
    pub fn add(&mut self, more: Record) -> bool {
        fn put<T>(to: &mut Vec<T>, from: Vec<T>, id: impl Fn(&T) -> &str) {
            to.retain(|y| !from.iter().any(|x| id(x) == id(y)));
            to.extend(from);
        }
        let before = self.clone();
        self.threads.add(more.threads);
        put(&mut self.phones, more.phones, |p| &p.id);
        put(&mut self.bots, more.bots, |b| &b.id);
        put(&mut self.groups, more.groups, |g| &g.id);
        *self != before
    }

    /// `self` came from `base`, and so did `theirs`: each phone, bot, group, setting and thread as
    /// `self` has it where that changed it, else as `theirs` has it.
    pub fn over(self, base: &Record, theirs: &Record) -> Record {
        fn each<T: PartialEq + Clone>(
            mine: Vec<T>,
            base: &[T],
            theirs: &[T],
            id: impl Fn(&T) -> &str,
        ) -> Vec<T> {
            if theirs == base {
                return mine;
            }
            let of = |list: &[T], x: &T| list.iter().find(|y| id(y) == id(x)).cloned();
            let mut out: Vec<T> = theirs
                .iter()
                .filter_map(|t| match (of(&mine, t), of(base, t)) {
                    (m, b) if m == b => Some(t.clone()),
                    (m, _) => m,
                })
                .collect();
            for m in mine {
                if of(theirs, &m).is_none() && of(base, &m).as_ref() != Some(&m) {
                    out.push(m);
                }
            }
            out
        }
        let mut threads = theirs.threads.clone();
        let all = [&self.threads, &base.threads];
        for id in all.iter().flat_map(|t| t.ids()) {
            let (now, was) = (self.threads.of(id), base.threads.of(id));
            if now != was {
                threads.set(id, now.0, now.1);
            }
        }
        let mut permissions =
            (theirs.permissions).with_changes(&base.permissions, &self.permissions);
        // An older Trek on this folder writes the list without it.
        permissions.other_threads = (permissions.other_threads).or(self.permissions.other_threads);
        Record {
            phones: each(self.phones, &base.phones, &theirs.phones, |p| &p.id),
            bots: each(self.bots, &base.bots, &theirs.bots, |b| &b.id),
            groups: each(self.groups, &base.groups, &theirs.groups, |g| &g.id),
            permissions,
            threads,
        }
    }
}

/// A group chat's members and threads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chat {
    pub id: String,
    pub members: Vec<String>,
    #[serde(default)]
    pub lead: Option<String>,
    #[serde(default)]
    pub threads: BTreeMap<String, String>,
}

/// The settings that let something through unasked.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Permissions {
    pub full_access_unlocked: bool,
    pub rules: Vec<PermissionRule>,
    /// The phone may write rules, and say yes for the rest of a session.
    pub phone_rules: bool,
    pub session_approvals: bool,
    /// What new threads start at, and those of each project that has a level of its own.
    pub level: HandHolding,
    pub projects: BTreeMap<String, HandHolding>,
    /// Chats cut off by a quit go on by themselves, with this message.
    pub resume: Option<String>,
    /// The threads agents reach besides their own. `None` in a list from a Trek that didn't keep
    /// it there, which had no such setting: it counts as Off ([`Permissions::with_unlisted`]).
    pub other_threads: Option<OtherThreads>,
}

/// The threads that run commands unasked, and those held back because Muse started them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Threads {
    pub auto: BTreeSet<String>,
    pub full: BTreeSet<String>,
    pub muse: BTreeSet<String>,
}

impl Threads {
    /// Set what thread `id` runs at. `muse`: it's held for Muse, whatever its level says.
    pub fn set(&mut self, id: &str, level: HandHolding, muse: bool) {
        let put = |set: &mut BTreeSet<String>, on: bool| match on {
            true if !set.contains(id) => drop(set.insert(id.to_string())),
            true => {}
            false => drop(set.remove(id)),
        };
        put(&mut self.auto, level == HandHolding::Auto && !muse);
        put(&mut self.full, level == HandHolding::FullAccess && !muse);
        put(&mut self.muse, muse);
    }

    fn ids(&self) -> impl Iterator<Item = &str> {
        (self.auto.iter().chain(&self.full).chain(&self.muse)).map(String::as_str)
    }

    /// What's here of thread `id`, as [`Self::set`] takes it.
    fn of(&self, id: &str) -> (HandHolding, bool) {
        let level = match () {
            _ if self.full.contains(id) => HandHolding::FullAccess,
            _ if self.auto.contains(id) => HandHolding::Auto,
            _ => HandHolding::Supervised,
        };
        (level, self.muse.contains(id))
    }

    /// What `more` has set goes here too.
    pub fn add(&mut self, more: Threads) {
        for id in &more.auto {
            self.set(id, HandHolding::Auto, false);
        }
        for id in &more.full {
            self.set(id, HandHolding::FullAccess, false);
        }
        for id in &more.muse {
            self.set(id, HandHolding::Supervised, true);
        }
    }

    /// Whether thread `id` may run at `level`. Editing files unasked isn't kept here.
    pub fn allows(&self, id: &str, level: HandHolding) -> bool {
        match level {
            HandHolding::Supervised | HandHolding::AutoAcceptEdits => true,
            HandHolding::Auto => self.auto.contains(id) || self.full.contains(id),
            HandHolding::FullAccess => self.full.contains(id),
        }
    }
}

// ---------- bots ----------

/// `b` without what changes by itself and decides nothing: where polling is, what it last said
/// about itself, when it last ran, its looks.
pub fn deciding(b: &Bot) -> Bot {
    let mut b = b.clone();
    take_noise(&mut b, None);
    b
}

/// What `kept` decides, with the rest of `b` as it is.
pub fn with_the_rest_of(kept: &Bot, b: &Bot) -> Bot {
    let mut out = kept.clone();
    take_noise(&mut out, Some(b));
    out
}

/// The threads Trek gave bot `ran` since it was `had` are bot `to`'s too, and held as they are: an
/// edit of it made before knows nothing of them.
pub fn threads_since(to: &mut Bot, had: &Bot, ran: &Bot) {
    fn add(to: &mut Vec<String>, had: &[String], ran: &[String]) {
        for t in ran {
            if !had.contains(t) && !to.contains(t) {
                to.push(t.clone());
            }
        }
    }
    let (Some(had), Some(ran)) = (&had.trek, &ran.trek) else {
        return;
    };
    let of = |t: &TrekBot| t.events.clone().unwrap_or_default().threads;
    let (had_by_events, by_events) = (of(had), of(ran));
    let new = |had: &[String], ran: &[String]| ran.iter().any(|t| !had.contains(t));
    if !new(&had.threads, &ran.threads)
        && !new(&had.others, &ran.others)
        && !new(&had_by_events, &by_events)
    {
        return;
    }
    // Also where the edit has nothing left of it.
    let to = to.trek.get_or_insert_default();
    add(&mut to.threads, &had.threads, &ran.threads);
    add(&mut to.others, &had.others, &ran.others);
    if new(&had_by_events, &by_events) {
        let events = to.events.get_or_insert_default();
        add(&mut events.threads, &had_by_events, &by_events);
    }
}

/// What `b` watches for and `had` didn't, or not there, starts afresh: what's there already is old,
/// as when the owner changes it in Trek.
pub fn watch_afresh(b: &mut Bot, had: &Bot) {
    let had = (had.trek.as_ref().and_then(|t| t.events.clone())).unwrap_or_default();
    for (on, w) in watches_mut(b) {
        if !w.same(&had.watch(*on)) {
            w.rest();
        }
    }
}

fn take_noise(b: &mut Bot, from: Option<&Bot>) {
    b.detail = from.map(|f| f.detail.clone()).unwrap_or_default();
    b.conversation = from.and_then(|f| f.conversation.clone());
    b.config = from.map_or_else(Config::default, |f| f.config.clone());
    b.cursor = from.and_then(|f| f.cursor.clone());
    b.created = from.map_or(0, |f| f.created);
    b.avatar = from.and_then(|f| f.avatar.clone());
    b.reply_events = from.map(|f| f.reply_events.clone()).unwrap_or_default();
    if let Some(t) = &mut b.trek {
        let f = from.and_then(|f| f.trek.as_ref());
        t.last_run = f.and_then(|f| f.last_run);
        t.career = f.is_some_and(|f| f.career);
        if let Some(a) = &mut t.access {
            a.before = f
                .and_then(|f| f.access.as_ref())
                .and_then(|a| a.before.clone());
        }
        if let Some(s) = &mut t.school {
            s.said = f
                .and_then(|f| f.school.as_ref())
                .map(|s| s.said.clone())
                .unwrap_or_default();
        }
        if let Some(w) = &mut t.weekly {
            w.last = f.and_then(|f| f.weekly).map_or(0, |w| w.last);
        }
        if let Some(e) = &mut t.events {
            let f = f.and_then(|f| f.events.as_ref());
            e.started = f.map(|f| f.started.clone()).unwrap_or_default();
            e.last = f.map(|f| f.last.clone()).unwrap_or_default();
            for (on, w) in &mut e.watches {
                let f = f.and_then(|f| f.watches.get(on));
                w.looked = f.and_then(|f| f.looked);
                w.failed = f.and_then(|f| f.failed.clone());
                w.seen = f.map(|f| f.seen.clone()).unwrap_or_default();
                w.full = f.is_some_and(|f| f.full);
                // Which it read then. What the bot was given is in its access.
                w.sources = f.map(|f| f.sources.clone()).unwrap_or_default();
            }
        }
    }
    if let Some(c) = &mut b.control {
        c.requests = from
            .and_then(|f| f.control.as_ref())
            .map(|c| c.requests.clone())
            .unwrap_or_default();
    }
}

/// The bots in the file against the list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bots {
    /// What Trek runs on.
    pub run: Vec<Bot>,
    /// Not on the list: kept as they are, and not run.
    pub unknown: Vec<Bot>,
    /// On the list as something else: the file's version. The list's is in `run`.
    pub changed: Vec<Bot>,
    /// On the list and not in the file: in `run` again.
    pub back: Vec<String>,
}

/// `b` as the file has it, to be run, if it decides what the list's `kept` does.
///
/// Since when a watch counts is as good as the list's where it's later: Trek moves it on as a
/// source goes and comes back, and may have been closed before that was on the list too. Earlier,
/// what the owner never asked for would count.
fn agreed(kept: &Bot, mut b: Bot) -> Result<Bot, Bot> {
    let watches = |b: &Bot| {
        let events = b.trek.as_ref().and_then(|t| t.events.as_ref());
        events.map(|e| e.watches.clone()).unwrap_or_default()
    };
    // The list's may be from a Trek that kept more in it than decides anything.
    let (list, mut file) = (deciding(kept), deciding(&b));
    let since = watches(&list);
    for (on, w) in watches_mut(&mut file) {
        if let Some(l) = since.get(on)
            && (w.from == 0 || l.from == 0 || w.from >= l.from)
        {
            w.from = l.from;
        }
    }
    if list != file {
        return Err(b);
    }
    // At rest on the list: whatever the file says, it counts from when it's next read.
    for (on, w) in watches_mut(&mut b) {
        if since.get(on).is_some_and(|l| l.from == 0) {
            w.from = 0;
        }
    }
    Ok(b)
}

fn watches_mut(b: &mut Bot) -> impl Iterator<Item = (&On, &mut Watch)> {
    let events = b.trek.as_mut().and_then(|t| t.events.as_mut());
    events.into_iter().flat_map(|e| &mut e.watches)
}

pub fn bots(file: Vec<Bot>, record: &Record) -> Bots {
    let mut out = Bots::default();
    let mut seen = BTreeSet::new();
    for b in file {
        match record.bots.iter().find(|k| k.id == b.id) {
            None => out.unknown.push(b),
            // A second one under a known bot's id is nobody's.
            Some(_) if !seen.insert(b.id.clone()) => {}
            Some(kept) => match agreed(kept, b) {
                Ok(b) => out.run.push(b),
                Err(b) => {
                    out.run.push(with_the_rest_of(kept, &b));
                    out.changed.push(b);
                }
            },
        }
    }
    for kept in &record.bots {
        if !seen.contains(&kept.id) {
            out.back.push(kept.name.clone());
            out.run.push(kept.clone());
        }
    }
    out
}

/// What to save of the bots Trek runs, so the file keeps what the owner hasn't decided on.
pub fn bots_to_save(run: &[Bot], unknown: &[Bot], changed: &[Bot]) -> Vec<Bot> {
    run.iter()
        .map(|b| match changed.iter().find(|c| c.id == b.id) {
            Some(c) => with_the_rest_of(c, b),
            None => b.clone(),
        })
        .chain(unknown.iter().cloned())
        .collect()
}

/// What a bot is started by, where that's looked for, and what it's asked then.
fn starts_on((on, w): (&On, &Watch)) -> Said {
    let ask = w.asked(*on);
    match (on, &w.pick, &w.mailbox) {
        (On::Error, Some(p), _) => {
            // Two organizations may each have one by the same name.
            let name = match p.label.as_str() {
                "" => p.id.clone(),
                label if label == p.id => p.id.clone(),
                label => format!("{label} ({})", p.id),
            };
            said!(
                "seal-bot-on-error",
                project = name,
                over = w.over(),
                ask = ask
            )
        }
        (On::Error, None, _) => said!("seal-bot-on-errors", ask = ask),
        (On::Email, _, Some(m)) => {
            let inbox = match w.account.as_str() {
                "" => m.clone(),
                account => format!("{m} ({account})"),
            };
            said!(
                "seal-bot-on-email",
                which = w.which(),
                inbox = inbox,
                ask = ask
            )
        }
        (On::Email, _, None) => said!("seal-bot-on-any-email", which = w.which(), ask = ask),
        (On::Deadline, ..) => said!("seal-bot-on-deadline", ask = ask),
        (On::Clash, ..) => said!("seal-bot-on-clash", ask = ask),
    }
}

/// What a bot may do and who it listens to, a line each, for the owner to look over.
pub fn bot_may(b: &Bot) -> Vec<Said> {
    let mut out = vec![];
    if let Some(t) = &b.trek {
        let safe = Access::safe();
        let access = t.access.as_ref().unwrap_or(&safe);
        out.push(match access.level() {
            HandHolding::Supervised => said!("seal-bot-asks"),
            HandHolding::AutoAcceptEdits => said!("seal-bot-edits"),
            _ => said!("seal-bot-runs"),
        });
        for g in &access.connections {
            out.push(match g {
                Grant::Connection(name) if name == access::PHONE => said!("seal-bot-uses-phone"),
                Grant::Connection(name) => {
                    said!("seal-bot-uses", connection = access::shown_name(name))
                }
                Grant::Kind { kind } => said!("seal-bot-uses-every", kind = kind),
                Grant::Accounts {
                    connection,
                    accounts,
                } => said!(
                    "seal-bot-uses-accounts",
                    connection = connection,
                    accounts = accounts.join(", ")
                ),
            });
        }
        let rules = access.rules.iter();
        out.extend(rules.map(|r| said!("seal-bot-rule", rule = r.named())));
        if let Some(agent) = &t.agent {
            out.push(said!("seal-bot-agent", agent = agent.to_string()));
        }
        if let Some(folder) = &t.project {
            out.push(said!("seal-bot-folder", folder = folder.to_string_lossy()));
        }
        if t.schedule.is_some() && !t.routine.is_empty() {
            out.push(said!("seal-bot-schedule", ask = &t.routine));
        }
        if let Some(e) = &t.events {
            out.extend(e.watches.iter().filter(|(_, w)| w.on).map(starts_on));
            if e.watches.values().any(|w| w.on) {
                out.push(said!("seal-bot-most", count = u32::from(e.most.max(1))));
            }
        }
    }
    if let Some(l) = &b.link {
        out.extend(l.people.iter().map(|p| match l.approve {
            true => said!("seal-bot-person-approves", person = p.label()),
            false => said!("seal-bot-person", person = p.label()),
        }));
    }
    if b.control.as_ref().is_some_and(|c| c.on) {
        out.push(said!("seal-bot-muse"));
    }
    out
}

/// How `theirs` differs from `mine`, the same bot as Trek has it: what it may do now, then what it
/// may no longer, then what else is different.
pub fn bot_changes(mine: &Bot, theirs: &Bot) -> Vec<Said> {
    let (had, has) = (bot_may(mine), bot_may(theirs));
    let mut out: Vec<Said> = has.iter().filter(|l| !had.contains(l)).cloned().collect();
    // (A level and an agent are one line each way: the new one says it.)
    let told = |l: &str| {
        ["It asks", "It edits", "It runs", "It works"]
            .iter()
            .any(|s| l.starts_with(s))
    };
    out.extend(
        (had.iter())
            .filter(|l| !has.contains(l) && !told(l))
            .map(|l| said!("seal-bot-no-longer", what = l)),
    );
    let says = |b: &Bot| b.trek.as_ref().map(|t| t.instructions.clone());
    if says(mine) != says(theirs) {
        out.push(said!("seal-bot-instructions"));
    }
    if mine.name != theirs.name {
        out.push(said!("seal-bot-called", name = &theirs.name));
    }
    // Whatever the lines above don't say.
    let mut rest = theirs.clone();
    rest.name.clone_from(&mine.name);
    if let (Some(r), Some(m)) = (&mut rest.trek, &mine.trek) {
        r.instructions.clone_from(&m.instructions);
        // (One taken out has no line.)
        if r.agent.is_some() {
            r.agent.clone_from(&m.agent);
        }
        if r.project.is_some() {
            r.project.clone_from(&m.project);
        }
        if let (Some(r), Some(m)) = (&mut r.access, &m.access) {
            let before = r.before.take();
            r.clone_from(m);
            r.before = before;
        }
    }
    if let (Some(r), Some(m)) = (&mut rest.link, &mine.link) {
        // Somebody else by the same name reads the same.
        let unseen = |a: &[Person], b: &[Person]| {
            a.iter().any(|p| {
                !b.iter().any(|x| x.user == p.user) && b.iter().any(|x| x.label() == p.label())
            })
        };
        if !unseen(&r.people, &m.people) && !unseen(&m.people, &r.people) {
            r.people.clone_from(&m.people);
        }
        r.approve = m.approve;
    }
    if deciding(&rest) != deciding(mine) {
        out.push(said!("seal-bot-other"));
    }
    out
}

// ---------- group chats ----------

impl From<&Group> for Chat {
    fn from(g: &Group) -> Chat {
        Chat {
            id: g.id.clone(),
            members: g.members.clone(),
            lead: g.lead.clone(),
            threads: g.threads.clone(),
        }
    }
}

/// The group chats in the file against the list: those on it, as it has them, and the others.
pub fn groups(file: Vec<Group>, record: &Record) -> (Vec<Group>, Vec<Group>) {
    let mut unknown = vec![];
    let mut run = vec![];
    for mut g in file {
        match record.groups.iter().find(|k| k.id == g.id) {
            Some(k) => {
                g.members = k.members.clone();
                g.lead = k.lead.clone();
                g.threads = k.threads.clone();
                run.push(g);
            }
            None => unknown.push(g),
        }
    }
    (run, unknown)
}

// ---------- settings ----------

impl Permissions {
    pub fn of(s: &Settings) -> Permissions {
        Permissions {
            full_access_unlocked: s.permissions.full_access_unlocked,
            rules: s.permissions.rules.clone(),
            phone_rules: s.mobile.phone_rules,
            session_approvals: s.mobile.session_approvals,
            level: s.general.hand_holding,
            projects: s
                .projects
                .iter()
                .filter_map(|(p, prefs)| Some((p.clone(), prefs.hand_holding?)))
                .collect(),
            resume: (s.general.resume_interrupted).then(|| s.general.resume_message.clone()),
            other_threads: Some(s.permissions.other_threads),
        }
    }

    /// Put them in `s`.
    pub fn apply(&self, s: &mut Settings) {
        s.permissions.full_access_unlocked = self.full_access_unlocked;
        s.permissions.rules = self.rules.clone();
        s.mobile.phone_rules = self.phone_rules;
        s.mobile.session_approvals = self.session_approvals;
        s.general.hand_holding = self.level;
        s.general.resume_interrupted = self.resume.is_some();
        if let Some(message) = &self.resume {
            s.general.resume_message.clone_from(message);
        }
        if let Some(others) = self.other_threads {
            s.permissions.other_threads = others;
        }
        for (p, prefs) in &mut s.projects {
            prefs.hand_holding = self.projects.get(p).copied();
        }
        for (p, level) in &self.projects {
            s.projects.entry(p.clone()).or_default().hand_holding = Some(*level);
        }
    }

    /// `self`, and `file`'s rules that ask for more than it: those hold whoever put them there.
    pub fn and_stricter(mut self, file: &Permissions) -> Permissions {
        let more = (file.rules.iter()).filter(|r| r.action != RuleAction::Allow);
        let more: Vec<PermissionRule> = more.filter(|r| !self.rules.contains(r)).cloned().collect();
        self.rules.extend(more);
        self
    }

    /// `self`, and as a new Trek has it what a list from an older one says nothing of: the owner
    /// can't have chosen anything else there.
    pub fn with_unlisted(mut self) -> Permissions {
        self.other_threads = self.other_threads.or(Some(OtherThreads::Off));
        self
    }

    /// What of them can stand with nothing to check them against: everything that asks more, and
    /// nothing that asks less.
    pub fn tightened(&self) -> Permissions {
        let level = |l: HandHolding| match l {
            HandHolding::Auto | HandHolding::FullAccess => HandHolding::AutoAcceptEdits,
            l => l,
        };
        Permissions {
            full_access_unlocked: false,
            rules: self
                .rules
                .iter()
                .filter(|r| r.action != RuleAction::Allow)
                .cloned()
                .collect(),
            phone_rules: false,
            session_approvals: false,
            level: level(self.level),
            projects: self
                .projects
                .iter()
                .map(|(p, l)| (p.clone(), level(*l)))
                .collect(),
            resume: None,
            other_threads: Some(OtherThreads::Off),
        }
    }

    /// `self` with what the owner changed meanwhile, from `before` to `now`.
    pub fn with_changes(&self, before: &Permissions, now: &Permissions) -> Permissions {
        fn pick<T: PartialEq + Clone>(mine: &T, before: &T, now: &T) -> T {
            if now == before { mine } else { now }.clone()
        }
        let mut rules = self.rules.clone();
        rules.retain(|r| now.rules.contains(r) || !before.rules.contains(r));
        let added = now.rules.iter().filter(|r| !before.rules.contains(r));
        for r in added {
            if !rules.contains(r) {
                rules.push(r.clone());
            }
        }
        let mut projects = self.projects.clone();
        for p in before.projects.keys().chain(now.projects.keys()) {
            match (before.projects.get(p), now.projects.get(p)) {
                (a, b) if a == b => {}
                (_, Some(l)) => drop(projects.insert(p.clone(), *l)),
                (_, None) => drop(projects.remove(p)),
            }
        }
        Permissions {
            full_access_unlocked: pick(
                &self.full_access_unlocked,
                &before.full_access_unlocked,
                &now.full_access_unlocked,
            ),
            rules,
            phone_rules: pick(&self.phone_rules, &before.phone_rules, &now.phone_rules),
            session_approvals: pick(
                &self.session_approvals,
                &before.session_approvals,
                &now.session_approvals,
            ),
            level: pick(&self.level, &before.level, &now.level),
            projects,
            resume: pick(&self.resume, &before.resume, &now.resume),
            other_threads: pick(
                &self.other_threads,
                &before.other_threads,
                &now.other_threads,
            ),
        }
    }

    /// What `self` has that `than` hasn't, for the owner to look over, in plain words: what lets
    /// the most through first.
    pub fn beside(&self, than: &Permissions) -> Vec<Said> {
        let mut out: Vec<Said> = vec![];
        let on = |on: bool| if on { "yes" } else { "no" };
        if self.full_access_unlocked != than.full_access_unlocked {
            out.push(said!(
                "seal-full-access",
                on = on(self.full_access_unlocked)
            ));
        }
        if self.phone_rules != than.phone_rules {
            out.push(said!("seal-phone-rules", on = on(self.phone_rules)));
        }
        if self.session_approvals != than.session_approvals {
            out.push(said!(
                "seal-phone-sessions",
                on = on(self.session_approvals)
            ));
        }
        if let Some(others) = self.other_threads
            && self.other_threads != than.other_threads
        {
            let to = match others {
                OtherThreads::Off => "off",
                OtherThreads::Project => "project",
                OtherThreads::All => "all",
            };
            out.push(said!("seal-other-threads", to = to));
        }
        if self.level != than.level {
            out.push(said!(
                "seal-new-threads",
                level = access::level_name(self.level)
            ));
        }
        if self.resume != than.resume {
            out.push(match &self.resume {
                Some(message) => said!("seal-chats-go-on", message = message),
                None => said!("seal-chats-wait"),
            });
        }
        for p in self.projects.keys().chain(than.projects.keys()) {
            let (now, was) = (self.projects.get(p), than.projects.get(p));
            let line = said!(
                "seal-new-threads-in",
                project = Path::new(p)
                    .file_name()
                    .map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned()),
                level = access::level_name(now.copied().unwrap_or(self.level))
            );
            if now != was && !out.contains(&line) {
                out.push(line);
            }
        }
        let mut added: Vec<&PermissionRule> = (self.rules.iter())
            .filter(|r| !than.rules.contains(r))
            .collect();
        added.sort_by_key(|r| r.action != RuleAction::Allow);
        out.extend(added.into_iter().map(PermissionRule::named));
        out.extend(
            (than.rules.iter())
                .filter(|r| !self.rules.contains(r))
                .map(|r| said!("seal-rule-removed", rule = r.named())),
        );
        if out.is_empty() && self != than {
            out.push(said!("seal-rules-order"));
        }
        out
    }
}
