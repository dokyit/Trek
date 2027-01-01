//! Trek goes by what it wrote itself (`trek_core::seal`): at launch, what the files say of who may
//! say yes and what a bot may do is compared with Trek's own list, and whatever the list doesn't
//! have waits here until the owner says whose it is. Everything else carries on.
//!
//! The list is looked at on a background thread, as it's checked against the credential store.
//! Until then no bot is read, nothing is resumed, no phone is let in, every thread asks and no
//! setting lets anything through, which is over in a moment.

use super::Workspace;
use crate::remote as phones;
use gpui_kit::Context;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use trek_core::bots::Platform;
use trek_core::bots::group::Group;
use trek_core::bots::store::Bot;
use trek_core::keychain::{Stays, stays};
use trek_core::seal::facts::{self, Chat, Permissions, Phone, Record};
use trek_core::seal::{Doubt, Seals, Standing};
use trek_core::settings::Settings;
use trek_core::staff::bus::{self, Staff};
use trek_i18n::{Said, said};
use trek_remote as tr;

/// How long after finding the credential store locked Trek looks again, at first and at most.
const AGAIN: Duration = Duration::from_secs(30);
const AGAIN_MOST: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct SealState {
    /// `None`: the files are taken as they are (tests, and a Trek with nothing to check by).
    seals: Option<Arc<Seals>>,
    /// Not compared yet.
    pending: bool,
    doubt: Option<Doubt>,
    /// Bots in the file that aren't on the list, as they are there.
    bots: Vec<Bot>,
    /// Bots that are something else there than on the list: the file's versions.
    changed: Vec<Bot>,
    /// Those as Trek had them when it found that.
    had: Vec<Bot>,
    /// Bots that were gone from the file, by name: said once.
    back: Vec<String>,
    groups: Vec<Group>,
    /// While pending, the threads the file says are bots'.
    bots_threads: HashSet<String>,
    staff: Option<(Staff, bool)>,
    /// The permission settings as last put in force by what's checked here: what's different in
    /// the settings since is the owner's doing.
    before: Permissions,
    /// What the owner did to them while the list was in doubt, each time as it was and as it
    /// came to be: a setting put on and off again is off, whatever the list says.
    steps: Vec<(Permissions, Permissions)>,
    /// Sessions of other apps are to be brought in once it's known at what level.
    pub(super) import: bool,
    /// The database couldn't be opened: the one in its place has no say in the list of threads.
    no_database: bool,
    /// The owner asked to unlock the credential store, and it's being asked.
    pub unlocking: bool,
    /// It was locked, and is looked at again from time to time.
    looking: bool,
}

/// Something that waits for the owner.
#[derive(Debug, Clone, PartialEq)]
pub enum Waits {
    Phone(tr::DeviceInfo),
    /// Not on Trek's list.
    Bot(Box<Bot>),
    /// On it as something else: it runs as Trek had it.
    Changed(Box<Bot>),
    Group(Group),
    /// What the settings say beside what's in force.
    Permissions(Vec<Said>),
    /// How many threads, and the names of some.
    Threads(usize, Vec<String>),
    /// Bots that were gone from Trek's files, and are back.
    Back(Vec<String>),
}

/// What the list starts from on a first run: the phones in the devices file.
struct Looked {
    standing: Standing,
    phones: Vec<Phone>,
    staff: (Staff, bool),
}

fn look(seals: &Arc<Seals>, unlock: bool) -> Looked {
    let standing = seals.look(unlock);
    Looked {
        standing,
        phones: match standing {
            Standing::First => phones::phones_on_file(),
            _ => vec![],
        },
        // An isolated process keeps that hash in memory, so its next launch never has it.
        staff: bus::load(standing != Standing::First && !trek_core::paths::isolated()),
    }
}

impl SealState {
    /// `sealed`: nothing counts until it has been compared, so `settings` only keep what asks for
    /// more.
    pub(super) fn begun(sealed: bool, settings: &mut Settings) -> SealState {
        let mut state = SealState::default();
        if sealed {
            state.hold(settings);
        }
        state
    }

    fn hold(&mut self, settings: &mut Settings) {
        if std::mem::replace(&mut self.pending, true) {
            return;
        }
        let file = (settings.guard.aside.take()).unwrap_or_else(|| Permissions::of(settings));
        self.before = file.tightened();
        self.before.apply(settings);
        settings.guard.aside = Some(file);
    }

    /// The threads of the bots that wait: what Trek gives a bot's thread without its bot is the
    /// least there is (`Workspace::thread_bot`).
    pub(super) fn bot_of_thread(&self, thread: &str) -> Option<String> {
        if self.pending && self.bots_threads.contains(thread) {
            return Some(String::new());
        }
        let own = self.bots.iter().chain(&self.changed).find(|b| {
            b.trek
                .as_ref()
                .is_some_and(|t| t.threads.iter().any(|x| x == thread))
        });
        own.map(|b| b.id.clone()).or_else(|| {
            self.groups.iter().find_map(|g| {
                let (b, _) = g.threads.iter().find(|(_, t)| *t == thread)?;
                Some(b.clone())
            })
        })
    }
}

impl Workspace {
    /// Start looking at the list, for a Trek of its own (not the tests' bare `with`).
    pub(super) fn seal_begin(&mut self, cx: &mut Context<Self>) {
        self.seal_with(Seals::here(), cx);
    }

    /// Hold this workspace to `seals`, once they've been looked at.
    pub fn seal_with(&mut self, seals: Arc<Seals>, cx: &mut Context<Self>) {
        self.seal.seals = Some(seals.clone());
        self.seal.hold(&mut self.settings);
        self.seal.no_database = self.store_error.is_some();
        self.rules_in_force();
        let looked = cx
            .background_executor()
            .spawn(async move { look(&seals, false) });
        let task = cx.spawn(async move |this, cx| {
            let looked = looked.await;
            let _ = this.update(cx, |ws, cx| ws.seal_landed(looked, cx));
        });
        self.keep(task);
    }

    /// The same, at once: tests and frames.
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn seal_now(&mut self, seals: Arc<Seals>, cx: &mut Context<Self>) {
        self.seal.seals = Some(seals.clone());
        self.seal.hold(&mut self.settings);
        let looked = stays(Stays::Driver, || look(&seals, false));
        self.seal_landed(looked, cx);
    }

    /// Put the permission rules in force.
    pub(super) fn rules_in_force(&self) {
        trek_core::permission_rules::set_current(&self.settings.permissions.rules);
    }

    fn seal_landed(&mut self, looked: Looked, cx: &mut Context<Self>) {
        let Some(seals) = self.seal.seals.clone() else {
            return;
        };
        seals.landed();
        self.seal.pending = false;
        self.seal.unlocking = false;
        self.seal.bots_threads.clear();
        self.seal.staff = Some(looked.staff);
        self.seal.doubt = match looked.standing {
            Standing::Doubted(d) => Some(d),
            _ => None,
        };
        let first = looked.standing == Standing::First;
        // The threads, read again as they may run.
        let record = seals.record();
        let mut allowed = match first {
            true => self.store.levels_on_disk().unwrap_or_default(),
            false => record.threads.clone(),
        };
        // And what the owner has set since the window opened.
        let since = self.store.allowed_levels();
        allowed.add(since.clone());
        let keeps = seals.clone();
        let here = !self.seal.no_database;
        let held = self.store.keep_levels(allowed, move |levels| {
            if here {
                keeps.put(|r| r.threads.clone_from(levels));
            }
        });
        if here && since != Default::default() {
            // (Read first: the store tells the list of a change with its levels in hand.)
            let now = self.store.allowed_levels();
            seals.put(|r| r.threads = now);
        }
        let threads = held.unwrap_or_else(|e| {
            tracing::warn!("seal: couldn't read the threads' levels: {e:#}");
            0
        });
        self.reload(cx);
        // The settings: what the list has is in force, and the file keeps its own.
        let now = Permissions::of(&self.settings);
        let before = std::mem::take(&mut self.seal.before);
        let mut steps = std::mem::take(&mut self.seal.steps);
        let done = |p: Permissions, steps: &[(Permissions, Permissions)]| {
            (steps.iter()).fold(p, |p, (before, now)| p.with_changes(before, now))
        };
        let file = self.settings.guard.aside.take();
        let file = file.map_or_else(|| now.clone(), |f| f.with_changes(&before, &now));
        if now != before {
            steps.push((before, now));
        }
        let mine = match looked.standing {
            Standing::Doubted(_) => done(file.tightened(), &steps),
            Standing::Kept => done(record.permissions.clone(), &steps)
                .with_unlisted()
                .and_stricter(&file),
            _ => file.clone(),
        };
        let changed =
            !steps.is_empty() || (looked.standing == Standing::Kept && mine != record.permissions);
        mine.apply(&mut self.settings);
        self.seal.before = mine.clone();
        if self.seal.doubt.is_some() {
            self.seal.steps = steps;
        }
        self.settings.guard.aside = (mine != file).then_some(file);
        self.store
            .set_import_level(self.settings.general.hand_holding);
        self.apply_default_prefs(cx);
        self.rules_in_force();
        // The bots (read here for the first time, against the list).
        // One the owner made while it was looked at isn't in the file yet.
        let had = std::mem::take(&mut self.bots.bots);
        self.bots.loaded = false;
        self.bots_ensure(cx);
        let made: Vec<Bot> = had
            .into_iter()
            .filter(|b| !self.bots.bots.iter().any(|x| x.id == b.id))
            .filter(|b| !self.seal.bots.iter().any(|x| x.id == b.id))
            .collect();
        if !made.is_empty() {
            self.bots.bots.extend(made);
            self.bots_save();
        }
        if first {
            let mut record = self.seal_record(&seals);
            record.phones = looked.phones;
            match self.seal.no_database || self.settings.guard.blocked().is_some() {
                true => seals.go_by(record),
                false => seals.settle(record),
            }
        }
        if changed {
            // The owner changed something while it was looked at, or in doubt (maybe in an earlier
            // run).
            self.save_settings(cx);
        }
        // Phones that connected before an unlock told whose they are.
        if let Some(remote) = &mut self.remote {
            remote.handle.vouch_again();
            remote.read_devices();
        }
        *self.saved_devices.borrow_mut() = None;
        // In doubt about nothing: the list starts again from here. One that only couldn't be
        // looked at is as good as it was.
        if self.seal.doubt == Some(Doubt::Locked) {
            if trek_core::keychain::reads_quietly() {
                self.seal_look_again(cx);
            }
        } else if !self.seal_waiting() {
            self.seal_settled();
        }
        if self.seal_waiting() {
            tracing::warn!(
                "seal: waiting for the owner: {} bots, {} changed, {} groups, {} threads, {} phones, settings {}",
                self.seal.bots.len(),
                self.seal.changed.len(),
                self.seal.groups.len(),
                threads,
                self.held_phones().len(),
                self.settings.guard.aside.is_some(),
            );
        }
        self.resume_at_launch(cx);
        if std::mem::take(&mut self.seal.import) {
            self.import_threads(cx);
        }
        cx.notify();
    }

    /// Everything that decides, as Trek runs on it now.
    fn seal_record(&self, seals: &Seals) -> Record {
        Record {
            phones: seals.record().phones,
            bots: self.bots.bots.iter().map(facts::deciding).collect(),
            groups: self.bots.groups.iter().map(Chat::from).collect(),
            permissions: Permissions::of(&self.settings),
            threads: self.store.allowed_levels(),
        }
    }

    // ---------- what Trek changes goes on the list ----------

    /// Whether the bots and groups in memory are all there is: not while they haven't been read.
    pub(crate) fn seal_pending(&self) -> bool {
        self.seal.pending
    }

    /// The bots as just read from the file, held to the list.
    pub(super) fn seal_bots(&mut self, file: Vec<Bot>) -> Vec<Bot> {
        let Some(seals) = self.seal.seals.clone() else {
            return file;
        };
        if matches!(seals.standing(), Standing::First) {
            return file;
        }
        let found = facts::bots(file, &seals.record());
        self.seal.bots = found.unknown;
        self.seal.had = (found.run.iter())
            .filter(|b| found.changed.iter().any(|c| c.id == b.id))
            .cloned()
            .collect();
        self.seal.changed = found.changed;
        self.seal.back = found.back;
        found.run
    }

    pub(super) fn seal_groups(&mut self, file: Vec<Group>) -> Vec<Group> {
        let Some(seals) = self.seal.seals.clone() else {
            return file;
        };
        if matches!(seals.standing(), Standing::First) {
            return file;
        }
        let (run, unknown) = facts::groups(file, &seals.record());
        self.seal.groups = unknown;
        run
    }

    /// What to write to the bots' file, with what waits in it as it was.
    pub(super) fn bots_for_the_file(&self) -> Vec<Bot> {
        let mut file = facts::bots_to_save(&self.bots.bots, &self.seal.bots, &self.seal.changed);
        for b in &mut file {
            if self.seal_edit_waits(&b.id) {
                self.seal_threads_since(b);
            }
        }
        file
    }

    /// Whether an edit of bot `id` waits for the owner. The file keeps the edit till then, with
    /// nothing in it of what an event started.
    pub(super) fn seal_edit_waits(&self, id: &str) -> bool {
        self.seal.changed.iter().any(|c| c.id == id)
    }

    /// What Trek's bot `edit` is an edit of got to work in since the edit was found is `edit`'s
    /// too.
    fn seal_threads_since(&self, edit: &mut Bot) {
        let had = self.seal.had.iter().find(|b| b.id == edit.id);
        if let (Some(had), Some(ran)) = (had, self.bot(&edit.id)) {
            facts::threads_since(edit, had, ran);
        }
    }

    pub(super) fn groups_for_the_file(&self) -> Vec<Group> {
        (self.bots.groups.iter().chain(&self.seal.groups))
            .cloned()
            .collect()
    }

    pub(super) fn seal_the_bots(&self) {
        if let Some(s) = &self.seal.seals {
            let bots: Vec<Bot> = self.bots.bots.iter().map(facts::deciding).collect();
            s.put(|r| r.bots = bots);
        }
    }

    pub(super) fn seal_the_groups(&self) {
        if let Some(s) = &self.seal.seals {
            let groups: Vec<Chat> = self.bots.groups.iter().map(Chat::from).collect();
            s.put(|r| r.groups = groups);
        }
    }

    /// Before the settings are saved: what the owner changed is on the list, and in the version
    /// that waits. While the list is being looked at, that's done when it has been.
    pub(super) fn seal_the_settings(&mut self) {
        if self.seal.pending {
            return;
        }
        let Some(seals) = self.seal.seals.clone() else {
            return;
        };
        let now = Permissions::of(&self.settings);
        let before = std::mem::replace(&mut self.seal.before, now.clone());
        if let Some(file) = self.settings.guard.aside.take() {
            let file = file.with_changes(&before, &now);
            self.settings.guard.aside = (file != now).then_some(file);
        }
        if self.seal.doubt.is_some() && before != now {
            self.seal.steps.push((before, now.clone()));
        }
        // What this Trek may not save isn't to be held against the file (another has the folder).
        if self.settings.guard.blocked().is_none() {
            seals.put(|r| r.permissions = now);
        }
    }

    /// While pending, remember which threads the file says are bots': they get the least.
    pub(super) fn seal_note_bots(&mut self) {
        if self.seal.bots_threads.is_empty() {
            let bots = trek_core::bots::store::load();
            let own = bots
                .iter()
                .filter_map(|b| b.trek.as_ref())
                .flat_map(|t| t.threads.iter().cloned());
            let groups = trek_core::bots::group::load();
            let grouped = groups.iter().flat_map(|g| g.threads.values().cloned());
            self.seal.bots_threads = own.chain(grouped).collect();
        }
    }

    pub(super) fn seal_staff(&mut self) -> (Staff, bool) {
        // Read with the list, off this thread (`look`). Without one it's a test's workspace.
        (self.seal.staff.take()).unwrap_or_else(|| stays(Stays::Driver, || bus::load(false)))
    }

    /// The phone server's word on who is paired.
    pub fn vouch(&self) -> Option<tr::Vouch> {
        let seals = self.seal.seals.clone()?;
        let (knows, keeps) = (seals.clone(), seals);
        Some(tr::Vouch::new(
            move |id, token| {
                knows
                    .record()
                    .phones
                    .iter()
                    .any(|p| p.id == id && p.token == token)
            },
            move |now| {
                keeps.put(|r| {
                    r.phones = now
                        .into_iter()
                        .map(|(id, token)| Phone { id, token })
                        .collect();
                })
            },
        ))
    }

    pub fn seals(&self) -> Option<Arc<Seals>> {
        self.seal.seals.clone()
    }

    /// On the way out: what changed last is on the list.
    pub fn seal_flush(&self) {
        if let Some(s) = &self.seal.seals {
            s.flush(Duration::from_secs(2));
        }
    }

    // ---------- what waits for the owner ----------

    /// Why the list itself can't be believed.
    pub fn seal_doubt(&self) -> Option<Doubt> {
        self.seal.doubt
    }

    /// The credential store was locked when Trek looked.
    pub(super) fn seal_locked(&self) -> bool {
        self.seal.doubt == Some(Doubt::Locked)
    }

    /// The same, and Trek won't look again by itself: only the owner can unlock it.
    pub fn seal_needs_unlock(&self) -> bool {
        self.seal_locked() && !trek_core::keychain::reads_quietly()
    }

    /// Bot `id` waits for the owner's word.
    pub(super) fn seal_holds_bot(&self, id: &str) -> bool {
        self.seal.bots.iter().any(|b| b.id == id)
    }

    pub fn seal_waits(&self) -> Vec<Waits> {
        if self.seal.pending || self.seal.seals.is_none() {
            return vec![];
        }
        let mut out: Vec<Waits> = self.held_phones().into_iter().map(Waits::Phone).collect();
        out.extend(
            self.seal
                .bots
                .iter()
                .map(|b| Waits::Bot(Box::new(b.clone()))),
        );
        out.extend(
            self.seal
                .changed
                .iter()
                .map(|b| Waits::Changed(Box::new(b.clone()))),
        );
        out.extend(self.seal.groups.iter().cloned().map(Waits::Group));
        if let Some(file) = &self.settings.guard.aside {
            let beside = file.beside(&Permissions::of(&self.settings));
            if !beside.is_empty() {
                out.push(Waits::Permissions(beside));
            }
        }
        if self.store.holds_levels() {
            let (n, some) = self.store.held_levels();
            out.push(Waits::Threads(n, some));
        }
        if !self.seal.back.is_empty() {
            out.push(Waits::Back(self.seal.back.clone()));
        }
        out
    }

    /// Whether anything waits (cheaper than [`Self::seal_waits`], for each frame).
    pub fn seal_waiting(&self) -> bool {
        !self.seal.pending
            && self.seal.seals.is_some()
            && (!self.seal.bots.is_empty()
                || !self.seal.changed.is_empty()
                || !self.seal.groups.is_empty()
                || !self.seal.back.is_empty()
                || self.store.holds_levels()
                || self.settings.guard.aside.is_some()
                || !self.held_phones().is_empty())
    }

    /// The owner has said something: from here on the list is what Trek runs on, and what still
    /// waits isn't on it.
    fn seal_settled(&mut self) {
        if self.seal.doubt.take().is_some()
            && let Some(seals) = self.seal.seals.clone()
        {
            self.seal.steps.clear();
            seals.settle(self.seal_record(&seals));
        }
    }

    /// It's the owner's: Trek goes by it.
    pub fn seal_keep(&mut self, what: &Waits, cx: &mut Context<Self>) {
        self.seal_settled();
        match what {
            Waits::Phone(d) => self.admit_phone(&d.device_id, cx),
            Waits::Bot(b) => {
                let Some(i) = self.seal.bots.iter().position(|x| x == &**b) else {
                    return;
                };
                let b = self.seal.bots.remove(i);
                // Two under one id can't both be a bot: the one Trek runs stays.
                if self.bot(&b.id).is_none() {
                    let id = b.id.clone();
                    self.bot_take_in(b);
                    self.bots_keys_fetch(vec![id], cx);
                }
                self.bots_save();
            }
            Waits::Changed(b) => {
                self.seal.changed.retain(|x| x.id != b.id);
                let had = self.bot(&b.id).cloned();
                if let Some(had) = &had {
                    let mut kept = facts::with_the_rest_of(b, had);
                    self.seal_threads_since(&mut kept);
                    facts::watch_afresh(&mut kept, had);
                    if let Some(now) = self.bot_mut(&b.id) {
                        *now = kept;
                    }
                }
                if had.is_some_and(|h| facts::deciding(&h) != facts::deciding(b)) {
                    self.bot_access_moved(&b.id, cx);
                    self.bot_note(&b.id, said!("bot-log-changed-outside"), false);
                }
                self.bots_save();
            }
            Waits::Group(g) => {
                self.seal.groups.retain(|x| x.id != g.id);
                if self.group(&g.id).is_none() {
                    self.bots.groups.push(g.clone());
                }
                self.groups_save();
            }
            Waits::Permissions(_) => {
                if let Some(file) = self.settings.guard.aside.take() {
                    file.apply(&mut self.settings);
                    self.save_settings(cx);
                }
            }
            Waits::Threads(..) => {
                self.store.allow_held_levels();
                self.reload(cx);
            }
            Waits::Back(_) => self.seal.back.clear(),
        }
        if let Waits::Bot(b) | Waits::Changed(b) = what
            && b.platform == Platform::Muse
        {
            self.muse_begin(cx);
        }
        cx.notify();
    }

    /// It isn't: it goes, or stays as Trek had it.
    pub fn seal_drop(&mut self, what: &Waits, cx: &mut Context<Self>) {
        self.seal_settled();
        match what {
            Waits::Phone(d) => self.revoke_device(&d.device_id, cx),
            Waits::Bot(b) => {
                self.seal.bots.retain(|x| x != &**b);
                self.bots_save();
                if self.bot(&b.id).is_none() {
                    self.staff_drop_bot(&b.id, cx);
                }
            }
            Waits::Changed(b) => {
                self.seal.changed.retain(|x| x.id != b.id);
                self.bots_save();
            }
            Waits::Group(g) => {
                self.seal.groups.retain(|x| x.id != g.id);
                self.groups_save();
            }
            Waits::Permissions(_) => {
                self.settings.guard.aside = None;
                self.save_settings(cx);
            }
            Waits::Threads(..) => {
                if let Err(e) = self.store.drop_held_levels() {
                    self.save_failed(&e, cx);
                }
                self.reload(cx);
            }
            Waits::Back(_) => self.seal.back.clear(),
        }
        cx.notify();
    }

    /// Everything that waits is the owner's.
    pub fn seal_keep_all(&mut self, cx: &mut Context<Self>) {
        for w in self.seal_waits() {
            self.seal_keep(&w, cx);
        }
        self.seal_settled();
        cx.notify();
    }

    /// Look again from time to time while the credential store is locked, asking nothing: once
    /// it's open, everything is as it was, without a click.
    fn seal_look_again(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.seal.looking, true) {
            return;
        }
        let task = cx.spawn(async move |this, cx| {
            let mut wait = AGAIN;
            loop {
                cx.background_executor().timer(wait).await;
                wait = (wait * 2).min(AGAIN_MOST);
                let seals = this.update(cx, |ws, _| match ws.seal.doubt {
                    Some(Doubt::Locked) => ws.seal.seals.clone(),
                    _ => None,
                });
                let Ok(Some(seals)) = seals else { break };
                let looked = cx
                    .background_executor()
                    .spawn(async move { look(&seals, false) })
                    .await;
                let over = this.update(cx, |ws, cx| {
                    // The owner is being asked, or has answered: that's what counts.
                    if ws.seal.unlocking {
                        return false;
                    }
                    if ws.seal.doubt != Some(Doubt::Locked) {
                        return true;
                    }
                    if looked.standing == Standing::Doubted(Doubt::Locked) {
                        return false;
                    }
                    ws.seal_landed(looked, cx);
                    true
                });
                if !matches!(over, Ok(false)) {
                    break;
                }
            }
            let _ = this.update(cx, |ws, _| ws.seal.looking = false);
        });
        self.keep(task);
    }

    /// Let Trek read the credential store: macOS may ask the owner, on a background thread.
    pub fn seal_unlock(&mut self, cx: &mut Context<Self>) {
        let Some(seals) = self.seal.seals.clone() else {
            return;
        };
        if std::mem::replace(&mut self.seal.unlocking, true) {
            return;
        }
        cx.notify();
        let looked = cx
            .background_executor()
            .spawn(async move { look(&seals, true) });
        let task = cx.spawn(async move |this, cx| {
            let looked = looked.await;
            let _ = this.update(cx, |ws, cx| ws.seal_landed(looked, cx));
        });
        self.keep(task);
    }
}
