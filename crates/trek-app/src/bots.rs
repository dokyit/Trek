//! Bots (sidebar › Bots): a message page. On the left, every bot in one list, each with its
//! character, its role, its newest line, when, what's unseen and what it's doing. On the right, a
//! plain chat with the one picked: you send it a task and it does it. A Trek bot's chat is its
//! threads, shown as the bot's replies with the steps it took ticked off and a card for how the
//! task ended; another platform's bot is its conversation there. Its character stands on the
//! composer and says what it's doing now (`now`). Columns show several bots'
//! chats as columns, each with its own composer. Everything else (setup, schedule, controls,
//! activity) is in the bot's settings sheet, behind its header.
//!
//! New bot makes one of Trek's own (a role, a name, a character, standing instructions);
//! Connect adds one from another platform, its credential kept in the keychain only. A Telegram
//! bot is a way in to one of Trek's: its page pairs a person (a code, as a link and a QR), says
//! who answers, and shows each chat as it goes (`crate::workspace::bot_gateway`).
//!
//! Another platform's words are drawn as plain text: no markdown, links or cards, nothing run.
//! What Trek's own agents say (a Trek bot's answers, also those it gave in a chat app) is drawn
//! as any thread's answer is.

mod access;
mod activity;
mod cast;
mod chat_app;
mod desk;
mod digest;
mod events;
mod fold;
mod ground;
mod group;
mod kinds;
mod memory;
mod muse;
mod muse_deploy;
mod muse_settings;
mod now;
mod phone;
mod portrait;
pub mod runs_on;
mod scene;
pub(crate) mod staff;
mod upkeep;
pub(crate) use cast::Character;
pub(crate) use phone::{look, preview, starts, step, wants};
use portrait::{Mood, portrait};

use crate::scale::{radius, space, text, to_rems};
use crate::ui::{self, KeyboardReachable as _};
use crate::workspace::bots::{MausBotSignIn, NewTrekBot};
use crate::workspace::schedules::RunsOn;
use crate::workspace::{Route, SettingsPage, ThreadState, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use trek_core::bots::access::{Access, effort_name};
use trek_core::bots::events::On;
use trek_core::bots::{
    Account, Author, Avatar, Bot, Config, Control, PALS, Platform, Role as Job, Schedule, Status,
    TrekBot, Uses,
};
use trek_core::store::{Item, ToolStatus};
use trek_core::{AgentId, Effort};
use trek_i18n::{Said, said, t};

/// The widest a chat's messages get, centred in a wide window.
const CHAT_W: f32 = 760.;
/// The most bots side by side.
const BOARD_MOST: usize = 4;
/// The most steps listed under a task; older ones fold into "and N earlier steps".
const STEPS_SHOWN: usize = 6;

/// Connect a bot from another platform, under way.
struct Adding {
    platform: Option<Platform>,
    checking: bool,
    account: Option<Account>,
    error: Option<Said>,
    /// Which of the account's bots to import.
    picked: Vec<bool>,
    /// MausBot: the sign-in waiting for Allow there, with the code it shows.
    signing: Option<MausBotSignIn>,
    /// MausBot: where it answers and the session it gave Trek, once allowed (the credential the
    /// bots picked are added with).
    session: Option<(String, String)>,
}

/// Hire a bot, under way.
struct Hiring {
    role: Option<&'static Job>,
    /// The kind selected in the list, shown in the preview.
    kind: &'static Job,
    /// The preview was opened, where it has no room beside the list (`kinds`).
    preview: bool,
    /// The kind picked before, while the list is back to pick another: what it filled in goes.
    before: Option<&'static Job>,
    avatar: Avatar,
    customized: bool,
    agent: Option<AgentId>,
    error: Option<Said>,
    /// The schedule fields are open.
    schedule: bool,
    /// The folder it works in (a Study partner's study folder, an upkeep job's project; none:
    /// its own).
    folder: Option<std::path::PathBuf>,
    /// What it's given from the start, for a role that needs something (`trek_core::bots::Uses`).
    access: Access,
}

/// New group (or a group's settings), under way.
struct Grouping {
    /// The group being changed (none: a new one).
    editing: Option<String>,
    /// Its bots, in the order picked.
    picked: Vec<String>,
    lead: Option<String>,
    error: Option<Said>,
    /// Remove was pressed once.
    confirm_remove: bool,
}

/// One text field and whether it's many lines.
enum Field {
    Line(Entity<InputState>),
    Text(Entity<TextareaState>),
}

impl Field {
    fn value(&self, cx: &App) -> String {
        match self {
            Field::Line(s) => s.read(cx).value().to_string(),
            Field::Text(s) => s.read(cx).value().to_string(),
        }
    }

    fn set(&self, value: &str, window: &mut Window, cx: &mut App) {
        match self {
            Field::Line(s) => s.update(cx, |s, cx| s.set_value(value.to_string(), window, cx)),
            Field::Text(s) => s.update(cx, |s, cx| s.set_value(value.to_string(), window, cx)),
        }
    }

    fn view(&self, label: impl Into<SharedString>) -> AnyElement {
        match self {
            Field::Line(s) => Input::new(s).small().into_any_element(),
            Field::Text(s) => Textarea::new(s)
                .aria_label(label.into())
                .text_size(px(text::BODY))
                .into_any_element(),
        }
    }
}

/// `ui::keep_placeholder` for a field of many lines.
fn keep_placeholder(
    input: &Entity<TextareaState>,
    text: String,
    window: &mut Window,
    cx: &mut App,
) {
    if input.read(cx).presentation().placeholder().as_ref() != text {
        input.update(cx, |s, cx| s.set_placeholder(text, window, cx));
    }
}

/// The text fields the page edits.
struct Fields {
    name: Field,
    instructions: Field,
    model: Field,
    description: Field,
    short: Field,
    commands: Field,
    role: Field,
    schedule: Field,
    routine: Field,
    secret: Field,
    endpoint: Field,
    remote: Field,
    /// A Grok Bot routine's reply relay.
    relay: Field,
    /// Where the person's Worker for Muse is.
    worker: Field,
    message: Entity<TextareaState>,
    search: Entity<InputState>,
    group_name: Entity<InputState>,
    memory_add: Entity<InputState>,
    memory_edit: Entity<InputState>,
    /// A rule for one bot alone, as typed in its Access.
    bot_rule: Entity<InputState>,
    /// A role on the staff the owner words themselves.
    staff_role: Entity<InputState>,
    /// The vendor number the product digest's sales are asked for with.
    vendor: Entity<InputState>,
    /// A calendar to give a bot by its address: what to call it, and its address.
    feed_name: Entity<InputState>,
    feed_address: Entity<InputState>,
    /// What work the owner is looking for, on a bot's CV and drafts page.
    criteria: Field,
    /// Whose emails a bot starts on, and what they're about.
    people: Field,
    about: Field,
    /// What a bot does when something happens, one for each thing (`events::at`).
    events: [Field; 4],
}

impl Fields {
    /// The placeholders in the language of now: the fields live as long as the window. What the
    /// message's says goes with who it's for (`write_to`).
    fn keep_placeholders(&self, window: &mut Window, cx: &mut App) {
        for (field, text) in [
            (&self.name, t!("managers-key-name")),
            (&self.instructions, t!("bot-field-instructions")),
            (&self.model, t!("settings-general-model")),
            (&self.description, t!("bot-field-description")),
            (&self.short, t!("bot-field-short")),
            (&self.commands, t!("bot-field-commands")),
            (&self.role, t!("bot-field-role")),
            (&self.schedule, t!("bot-field-schedule")),
            (&self.routine, t!("bot-field-routine")),
            (&self.secret, t!("managers-key-paste")),
            (&self.remote, t!("market-ask-optional")),
            (&self.criteria, t!("bot-field-criteria")),
            (&self.people, t!("bot-field-people")),
            (&self.about, t!("bot-field-about")),
        ]
        .into_iter()
        .chain(self.events.iter().map(|f| (f, t!("bot-event-ask"))))
        {
            match field {
                Field::Line(s) => ui::keep_placeholder(s, text, window, cx),
                Field::Text(s) => keep_placeholder(s, text, window, cx),
            }
        }
        for (input, text) in [
            (&self.search, t!("sidebar-search")),
            (&self.group_name, t!("bot-field-group")),
            (&self.memory_add, t!("bot-field-memory")),
            (&self.bot_rule, t!("bot-field-rule")),
            (&self.staff_role, t!("bot-field-staff-role")),
            (&self.vendor, t!("bot-field-vendor")),
            (&self.feed_name, t!("bot-field-feed-name")),
            (&self.feed_address, t!("bot-field-feed")),
        ] {
            ui::keep_placeholder(input, text, window, cx);
        }
    }
}

pub struct BotsView {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    /// Several bots' chats side by side.
    board: bool,
    adding: Option<Adding>,
    hiring: Option<Hiring>,
    grouping: Option<Grouping>,
    staff: staff::StaffPage,
    /// The memory note being edited in the settings sheet.
    memory_editing: Option<String>,
    /// The group chat's scroll, and how many lines it had when last drawn (it follows new ones
    /// to the bottom, as a chat does).
    group_scroll: ScrollHandle,
    group_seen_lines: Option<(String, usize)>,
    /// A bot's chat's scroll, and what it showed when last drawn (whose chat, how many
    /// messages): it opens at the newest and follows new ones there.
    chat_scroll: ScrollHandle,
    /// The thread the chat on screen was last seen at work on.
    at_work: Option<String>,
    /// The thread that ended just now in front of the user, until its character settles.
    glad: Option<(String, gpui_kit::Task<()>)>,
    /// The bot whose chat is open, and what its character said as it opened: said at once, where
    /// what it says next fades in.
    opened: Option<(String, Option<String>)>,
    /// The last thing done in each thread at work, and when (`doing_now`).
    did: std::cell::RefCell<HashMap<String, (Said, std::time::Instant)>>,
    /// When this frame began, for all of it to say the same.
    frame_at: std::time::Instant,
    /// The tasks whose steps are listed as they come, and the one whose steps are folding into a
    /// line now: from what height, and how far.
    listed: std::cell::RefCell<HashSet<String>>,
    folding: std::cell::RefCell<Option<(String, f32, crate::motion::Spring)>>,
    /// What Allow or Try again beside the character would do, and since when it's there.
    offered: Option<(now::Offer, std::time::Instant)>,
    /// The files under each answer that are there (`files_there`).
    there: std::cell::RefCell<HashMap<String, now::There>>,
    chat_seen: std::cell::RefCell<Option<(String, Option<String>, usize)>>,
    /// The picked bot's settings sheet is open.
    settings: bool,
    /// The chat app bot whose pairing card is open in its settings.
    pairing: Option<String>,
    /// The Trek bot a chat app's bot is being connected for (it answers, once added).
    connect_for: Option<String>,
    /// The conversation shown, per bot (an external bot with several).
    conversation: Option<(String, String)>,
    /// Trek bots whose next message starts a new chat (a thread of its own).
    fresh: HashSet<String>,
    /// Files to go with the next message.
    files: Vec<PathBuf>,
    /// What was typed and attached but not sent, by whom it's for (`named_for`): it waits there
    /// while another is picked.
    drafts: HashMap<String, (String, Vec<PathBuf>)>,
    /// Finished tasks whose steps are shown.
    steps_open: HashSet<String>,
    /// The answer copied a moment ago, until its button says Copy again.
    copied: Option<(String, gpui_kit::Task<()>)>,
    /// The next second of a working bot's clock (`keep_time`).
    ticking: Option<gpui_kit::Task<()>>,
    /// The chat's rows and the list's, which slide to new places and fade in as they come.
    chat_flip: crate::motion::FlipStore,
    list_flip: crate::motion::FlipStore,
    /// The chat as this frame drew it, and as the last one did (`ChatFit`).
    chat_fit: Option<ChatFit>,
    chat_was: Option<ChatFit>,
    /// Something in the chat was unfolded: it opens in place, and doesn't go to the newest.
    chat_hold: bool,
    fields: Fields,
    /// Each side-by-side column's composer, by bot.
    columns: HashMap<String, Entity<InputState>>,
    /// The bot the settings fields were filled from.
    filled_for: Option<String>,
    /// They were read while another computer had its schedule.
    filled_away: bool,
    /// The bot the composer's placeholder names.
    named_for: Option<String>,
    saving: bool,
    note: Option<(Said, bool)>,
    /// What went wrong turning a routine's replies on.
    replies_error: Option<Said>,
    /// The workspace's pick count last seen (`BotsState::picks`).
    picks: u64,
    /// The bot whose Remove was pressed once (the second press removes it).
    confirm_remove: Option<String>,
    /// Runs of looks opened in its Activity, by when each began.
    looks_open: HashSet<i64>,
    /// The character of the card under the pointer on the empty page: in the lineup it stands
    /// up straight.
    card_pal: Option<u8>,
    /// Trek bots' answers as markdown, by their text (theirs come from Trek's own agents, as any
    /// thread's do; other platforms' bots stay plain text).
    answers: std::cell::RefCell<HashMap<String, Entity<TextViewState>>>,
    /// The list of bots or a page, where there's no room for both.
    fold: fold::Fold,
    kinds: kinds::Kinds,
    /// Muse's own page, once its bot was opened.
    muse: Option<muse::Page>,
    /// Its Worker's deploy, while there's one to show.
    deploy: Option<muse_deploy::Deploy>,
    /// A school calendar being added in the settings sheet.
    feed: ground::AddFeed,
    /// The picked bot's CV and drafts page.
    desk: desk::DeskPage,
    _subs: Vec<Subscription>,
}

impl BotsView {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // `Fields::keep_placeholders` gives each the words that have a language.
        let line = |placeholder: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            Field::Line(cx.new(|cx| InputState::new(window, cx).placeholder(placeholder)))
        };
        let text = |rows: usize, window: &mut Window, cx: &mut Context<Self>| {
            Field::Text(cx.new(|cx| TextareaState::new(window, cx).auto_grow(rows, 12)))
        };
        let fields = Fields {
            name: line("", window, cx),
            instructions: text(4, window, cx),
            model: line("", window, cx),
            description: text(2, window, cx),
            short: line("", window, cx),
            commands: text(3, window, cx),
            role: line("", window, cx),
            schedule: line("", window, cx),
            routine: text(3, window, cx),
            secret: Field::Line(cx.new(|cx| InputState::new(window, cx).masked(true))),
            endpoint: line("https://…", window, cx),
            remote: line("", window, cx),
            relay: line(trek_core::bots::reply::RELAY_HINT, window, cx),
            worker: line(trek_core::bots::muse_control::ADDRESS_HINT, window, cx),
            message: cx.new(|cx| {
                TextareaState::new(window, cx)
                    .auto_grow(1, 8)
                    .submit_on_enter(true)
            }),
            search: cx.new(|cx| InputState::new(window, cx)),
            group_name: cx.new(|cx| InputState::new(window, cx)),
            memory_add: cx.new(|cx| InputState::new(window, cx)),
            memory_edit: cx.new(|cx| InputState::new(window, cx)),
            bot_rule: cx.new(|cx| InputState::new(window, cx)),
            staff_role: cx.new(|cx| InputState::new(window, cx)),
            vendor: cx.new(|cx| InputState::new(window, cx)),
            feed_name: cx.new(|cx| InputState::new(window, cx)),
            // It usually has a token in it.
            feed_address: cx.new(|cx| InputState::new(window, cx).masked(true)),
            criteria: text(3, window, cx),
            people: line("", window, cx),
            about: line("", window, cx),
            events: [(); 4].map(|()| text(2, window, cx)),
        };
        let mut subs = vec![cx.observe(&workspace, |this: &mut Self, _, cx| {
            this.sync_muse(cx);
            this.sync_deploy(cx);
            cx.notify()
        })];
        subs.push(cx.subscribe_in(
            &fields.message,
            window,
            |this, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.send(window, cx);
                }
            },
        ));
        subs.push(cx.observe(&fields.search, |_, _, cx| cx.notify()));
        subs.push(cx.observe(&fields.vendor, |_, _, cx| cx.notify()));
        for f in &fields.events {
            if let Field::Text(f) = f {
                subs.push(cx.observe(f, |_, _, cx| cx.notify()));
            }
        }
        for f in [&fields.people, &fields.about] {
            if let Field::Line(f) = f {
                subs.push(cx.observe(f, |_, _, cx| cx.notify()));
            }
        }
        subs.push(
            cx.subscribe(&fields.staff_role, |this, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.role_typed(cx);
                }
            }),
        );
        // What's typed after an @ changes the names suggested.
        subs.push(cx.observe(&fields.message, |_, _, cx| cx.notify()));
        BotsView {
            workspace,
            focus: cx.focus_handle(),
            board: false,
            adding: None,
            hiring: None,
            grouping: None,
            staff: Default::default(),
            memory_editing: None,
            group_scroll: ScrollHandle::new(),
            group_seen_lines: None,
            chat_scroll: ScrollHandle::new(),
            at_work: None,
            glad: None,
            offered: None,
            there: Default::default(),
            opened: None,
            did: Default::default(),
            frame_at: crate::motion::now(cx),
            listed: Default::default(),
            folding: Default::default(),
            chat_seen: Default::default(),
            settings: false,
            pairing: None,
            connect_for: None,
            conversation: None,
            fresh: HashSet::new(),
            files: vec![],
            drafts: HashMap::new(),
            steps_open: HashSet::new(),
            copied: None,
            ticking: None,
            chat_flip: Default::default(),
            list_flip: Default::default(),
            chat_fit: None,
            chat_was: None,
            chat_hold: false,
            fields,
            columns: HashMap::new(),
            filled_for: None,
            filled_away: false,
            named_for: None,
            saving: false,
            note: None,
            replies_error: None,
            picks: 0,
            confirm_remove: None,
            looks_open: HashSet::new(),
            card_pal: None,
            answers: Default::default(),
            fold: Default::default(),
            kinds: kinds::Kinds::new(cx),
            muse: None,
            deploy: None,
            feed: Default::default(),
            desk: Default::default(),
            _subs: subs,
        }
    }

    pub fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }

    fn selected(&self, cx: &App) -> Option<Bot> {
        let ws = self.workspace.read(cx);
        ws.bots
            .selected
            .as_deref()
            .and_then(|id| ws.bot(id))
            .cloned()
    }

    fn pick(&mut self, id: String, cx: &mut Context<Self>) {
        self.leave_for_another_bot();
        self.workspace
            .update(cx, |ws, cx| ws.select_bot(Some(id), cx));
        cx.notify();
    }

    /// What belongs to the bot on screen goes when another is picked, from the list or from
    /// elsewhere (an alert, the palette): Hire, Connect and a new group close, and so do its
    /// settings sheet, a note being edited and a removal being confirmed. Settings left open
    /// would show over the next bot's chat and cover its composer. What was typed and attached
    /// waits with its bot (`write_to`).
    fn leave_for_another_bot(&mut self) {
        self.fold.list = false;
        self.adding = None;
        self.hiring = None;
        self.grouping = None;
        self.staff.leave();
        self.memory_editing = None;
        self.settings = false;
        self.desk = Default::default();
        self.confirm_remove = None;
        self.note = None;
    }

    /// The composer is `whom`'s now (a bot, a group, the staff): what was typed and attached for
    /// the last one is kept for it, and what was kept for this one is back.
    fn write_to(
        &mut self,
        whom: String,
        words: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let message = self.fields.message.clone();
        keep_placeholder(&message, words, window, cx);
        if self.named_for.as_deref() == Some(&whom) {
            return;
        }
        // The first one written to takes what's there.
        let Some(before) = self.named_for.replace(whom.clone()) else {
            return;
        };
        let typed = message.read(cx).value().to_string();
        let files = std::mem::take(&mut self.files);
        if !(typed.trim().is_empty() && files.is_empty()) {
            self.drafts.insert(before, (typed, files));
        }
        let (typed, files) = self.drafts.remove(&whom).unwrap_or_default();
        self.files = files;
        message.update(cx, |s, cx| {
            s.set_value("", window, cx);
            // Inserted, so the caret is where they left off.
            s.insert(typed, window, cx);
        });
    }

    fn start_hiring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_fields(window, cx);
        self.fold.list = false;
        self.adding = None;
        self.grouping = None;
        self.settings = false;
        self.board = false;
        // Whether the Career template can offer a GitHub profile.
        self.workspace.update(cx, |ws, cx| ws.github_check(cx));
        self.hiring = Some(Hiring {
            role: None,
            kind: kinds::first(),
            preview: false,
            before: None,
            avatar: Avatar::Pal(1),
            customized: false,
            agent: None,
            error: None,
            schedule: false,
            folder: None,
            access: Access::safe(),
        });
        self.kinds.to_top();
        self.kinds.focus.focus(window, cx);
        cx.notify();
    }

    fn start_connecting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.clear_fields(window, cx);
        self.fold.list = false;
        self.connect_for = None;
        self.hiring = None;
        self.grouping = None;
        self.settings = false;
        self.board = false;
        self.adding = Some(Adding {
            platform: None,
            checking: false,
            account: None,
            error: None,
            picked: vec![],
            signing: None,
            session: None,
        });
        cx.notify();
    }

    fn clear_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for f in [
            &self.fields.secret,
            &self.fields.endpoint,
            &self.fields.name,
            &self.fields.model,
            &self.fields.remote,
            &self.fields.role,
            &self.fields.instructions,
            &self.fields.schedule,
            &self.fields.routine,
            &self.fields.people,
            &self.fields.about,
        ] {
            f.set("", window, cx);
        }
        self.filled_for = None;
    }

    /// What a new bot of `role`'s is called until the owner says otherwise.
    fn free_name(&self, role: &Job, cx: &App) -> &'static str {
        let bots = &self.workspace.read(cx).bots.bots;
        let taken: Vec<&str> = bots.iter().map(|b| b.name.as_str()).collect();
        trek_core::bots::free_name(role, &taken)
    }

    /// A role picked in Hire a bot: its name, character and instructions to start from.
    fn hire_role(&mut self, role: &'static Job, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.free_name(role, cx);
        let f = &self.fields;
        f.name.set(name, window, cx);
        let title = match role.is_own() {
            true => String::new(),
            false => role.title().shown().into_owned(),
        };
        f.role.set(&title, window, cx);
        f.instructions.set(role.instructions, window, cx);
        // A Study partner starts from its guide and the study folder, with its daily review
        // nudge on the schedule. Any role's is shown, so it can be changed or cleared.
        let before = self.hiring.as_ref().and_then(|h| h.role.or(h.before));
        let is_partner = |r: &Job| r.key == trek_core::bots::partner::KEY;
        // Another upkeep job in its place keeps the project, the day and the level picked.
        let upkeep = role.uses == Uses::Project;
        let same = upkeep && before.is_some_and(|r| r.uses == Uses::Project);
        let anew = !role.schedule.is_empty()
            || before.is_some_and(|r| is_partner(r) || !r.schedule.is_empty());
        if anew {
            if !same {
                f.schedule.set(role.schedule, window, cx);
            }
            f.routine.set(role.routine, window, cx);
        }
        let partner = is_partner(role).then(crate::study_partner::template);
        let error = match &partner {
            Some(Ok(t)) => {
                f.instructions.set(&t.instructions, window, cx);
                f.schedule.set(&t.schedule, window, cx);
                f.routine.set(&t.routine, window, cx);
                None
            }
            Some(Err(e)) => Some(said!(
                "bot-study-folder-failed",
                error = Said::of(e.as_ref())
            )),
            None => None,
        };
        if let Some(h) = self.hiring.as_mut() {
            h.role = Some(role);
            h.kind = role;
            if !h.customized {
                h.avatar = Avatar::available(&self.workspace.read(cx).bots.bots, role.pal);
            }
            h.error = error;
            let kept = h.folder.take().filter(|_| same);
            h.folder = kept.or(partner.and_then(Result::ok).map(|t| t.folder));
            // One the owner typed stays, and stays in sight.
            h.schedule = h.folder.is_some() || !role.schedule.is_empty() || (h.schedule && !anew);
            if !same {
                h.access = match upkeep {
                    true => trek_core::bots::upkeep::access(),
                    false => Access::safe(),
                };
            }
            if role.uses == Uses::Career {
                for s in [trek_core::desk::CV, trek_core::desk::JOBS] {
                    h.access.set(s, true);
                }
            }
        }
        cx.notify();
    }

    /// The settings fields, filled from `bot` (once per bot, so typing isn't undone).
    fn fill(&mut self, bot: &Bot, window: &mut Window, cx: &mut Context<Self>) {
        // Its schedule is out of its record while another computer has it, or nobody can say.
        let ws = self.workspace.read(cx);
        let away = ws.schedule_fixed(&bot.id).is_some()
            || matches!(ws.runs_on(&bot.id), RunsOn::Unknown { .. });
        if self.filled_for.as_deref() == Some(&bot.id) && self.filled_away == away {
            return;
        }
        self.filled_for = Some(bot.id.clone());
        self.filled_away = away;
        self.feed = Default::default();
        // The owner may have been to System Settings since.
        if bot.trek.is_some() {
            self.workspace.update(cx, |ws, cx| {
                ws.apple_check(true, cx);
                ws.github_check(cx);
            });
        }
        let f = &self.fields;
        f.name.set(&bot.name, window, cx);
        let c = &bot.config;
        f.model
            .set(c.model.as_deref().unwrap_or_default(), window, cx);
        f.description
            .set(c.description.as_deref().unwrap_or_default(), window, cx);
        f.short.set(
            c.short_description.as_deref().unwrap_or_default(),
            window,
            cx,
        );
        f.commands
            .set(c.commands.as_deref().unwrap_or_default(), window, cx);
        let t = bot.trek.clone().unwrap_or_default();
        f.instructions.set(
            if bot.platform == Platform::Trek {
                &t.instructions
            } else {
                c.instructions.as_deref().unwrap_or_default()
            },
            window,
            cx,
        );
        f.role.set(&t.role, window, cx);
        f.schedule.set(
            &t.schedule.map(|s| s.text()).unwrap_or_default(),
            window,
            cx,
        );
        f.routine.set(&t.routine, window, cx);
        f.relay
            .set(bot.replies.as_deref().unwrap_or_default(), window, cx);
        let worker = bot.control.as_ref().map(|c| c.worker.as_str());
        f.worker.set(worker.unwrap_or_default(), window, cx);
        self.events_fill(bot, window, cx);
        self.note = None;
        self.replies_error = None;
    }

    // ---------- actions ----------

    fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(g) = self.shown_group(cx) {
            self.send_group(&g.id, window, cx);
            return;
        }
        if self.shown_staff(cx) {
            return self.send_staff(window, cx);
        }
        let Some(bot) = self.selected(cx) else { return };
        let text = self.fields.message.read(cx).value().to_string();
        if text.trim().is_empty() && self.files.is_empty() {
            return;
        }
        if bot.paused && bot.platform != Platform::Trek {
            return;
        }
        // What's typed and attached stays where it is when it can't go.
        let fresh = self.fresh.contains(&bot.id);
        if !(self.workspace).update(cx, |ws, cx| ws.bot_takes(&bot.id, fresh, cx)) {
            cx.notify();
            return;
        }
        let files = std::mem::take(&mut self.files);
        if bot.platform == Platform::Trek && self.fresh.remove(&bot.id) {
            self.workspace
                .update(cx, |ws, cx| ws.bot_new_chat(&bot.id, text, files, cx));
        } else {
            let conversation = match bot.platform {
                Platform::Trek => None,
                _ => self.conversation_of(&bot, cx),
            };
            self.workspace.update(cx, |ws, cx| {
                ws.bot_send(&bot.id, conversation, text, files, cx)
            });
        }
        self.clear_message(window, cx);
        cx.notify();
    }

    /// Nothing is written in the message box yet.
    fn wrote_nothing(&self, cx: &App) -> bool {
        self.fields.message.read(cx).value().trim().is_empty()
    }

    fn clear_message(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields
            .message
            .update(cx, |s, cx| s.set_value(String::new(), window, cx));
    }

    /// Send what's typed in `bot`'s side-by-side column.
    fn send_column(&mut self, bot: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.columns.get(bot).cloned() else {
            return;
        };
        let text = state.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let Some(b) = self.workspace.read(cx).bot(bot).cloned() else {
            return;
        };
        if b.paused && b.platform != Platform::Trek {
            return;
        }
        let conversation = match b.platform {
            Platform::Trek => None,
            _ => self.conversation_of(&b, cx),
        };
        if !(self.workspace).update(cx, |ws, cx| ws.bot_takes(bot, false, cx)) {
            return;
        }
        self.workspace.update(cx, |ws, cx| {
            ws.bot_send(bot, conversation, text, vec![], cx)
        });
        state.update(cx, |s, cx| s.set_value(String::new(), window, cx));
    }

    /// The conversation shown for `bot`: the one picked, else its standing one, else its newest.
    fn conversation_of(&self, bot: &Bot, cx: &App) -> Option<String> {
        if let Some((b, c)) = &self.conversation
            && *b == bot.id
        {
            return (!c.is_empty()).then(|| c.clone());
        }
        if bot.conversation.is_some() {
            return bot.conversation.clone();
        }
        let ws = self.workspace.read(cx);
        ws.bots
            .log(&bot.id)
            .and_then(|l| l.conversations().first().map(|c| c.0.clone()))
    }

    fn pick_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(t!("composer-attach").into()),
        });
        // Another bot can be picked while the files are being chosen.
        let whom = self.named_for.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                match whom.filter(|w| this.named_for.as_ref() != Some(w)) {
                    Some(whom) => this.drafts.entry(whom).or_default().1.extend(paths),
                    None => this.files.extend(paths),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Pick a picture from disk for bot `id`, or for the bot being hired (`None`).
    fn pick_picture(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("bot-picture-use").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.set_avatar(id.as_deref(), Avatar::Image(path), cx);
            });
        })
        .detach();
    }

    fn set_avatar(&mut self, id: Option<&str>, avatar: Avatar, cx: &mut Context<Self>) {
        match id {
            Some(id) => {
                let result = self
                    .workspace
                    .update(cx, |ws, cx| ws.bot_set_avatar(id, avatar, cx));
                if let Err(e) = result {
                    self.note = Some((e, true));
                }
            }
            None => {
                if let Some(h) = self.hiring.as_mut() {
                    h.avatar = avatar;
                    h.customized = true;
                }
            }
        }
        cx.notify();
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        let Some(platform) = self.adding.as_ref().and_then(|a| a.platform) else {
            return;
        };
        if platform == Platform::MausBot {
            self.mausbot_connect(cx);
            return;
        }
        let secret = self.fields.secret.value(cx);
        let endpoint = Some(self.fields.endpoint.value(cx)).filter(|e| !e.trim().is_empty());
        if secret.trim().is_empty() && platform != Platform::Custom {
            if let Some(a) = self.adding.as_mut() {
                a.error = Some(said!(
                    "bot-paste-first",
                    credential = platform
                        .credential()
                        .unwrap_or_else(|| said!("bot-credential"))
                ));
            }
            cx.notify();
            return;
        }
        let task = self
            .workspace
            .update(cx, |ws, cx| ws.bot_validate(platform, secret, endpoint, cx));
        if let Some(a) = self.adding.as_mut() {
            a.checking = true;
            a.error = None;
            a.account = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.adding.as_mut() {
                    a.checking = false;
                    match result {
                        Ok(account) => {
                            a.picked = vec![true; account.bots.len()];
                            a.account = Some(account);
                        }
                        Err(e) => a.error = Some(e.said()),
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Connect MausBot: find it on this computer, ask it to let Trek in, and wait while the
    /// person checks the code and presses Allow there. Then list its bots, as Check does.
    fn mausbot_connect(&mut self, cx: &mut Context<Self>) {
        let task = self.workspace.update(cx, |ws, cx| ws.mausbot_sign_in(cx));
        if let Some(a) = self.adding.as_mut() {
            a.checking = true;
            a.error = None;
            a.account = None;
            a.signing = None;
            a.session = None;
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let sign_in = match task.await {
                Ok(s) => s,
                Err(e) => {
                    let _ = this.update(cx, |this, cx| this.mausbot_failed(e.said(), cx));
                    return;
                }
            };
            let id = sign_in.id.clone();
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.adding.as_mut() {
                    a.signing = Some(sign_in.clone());
                }
                cx.notify();
            });
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                // Left Connect, or started again: this sign-in is no longer asked about.
                let Ok(Some(task)) = this.update(cx, |this, cx| {
                    let waiting = this
                        .adding
                        .as_ref()
                        .and_then(|a| a.signing.as_ref())
                        .is_some_and(|s| s.id == id);
                    waiting.then(|| {
                        this.workspace
                            .update(cx, |ws, cx| ws.mausbot_signed_in(sign_in.clone(), cx))
                    })
                }) else {
                    return;
                };
                match task.await {
                    Ok(None) => continue,
                    Ok(Some(token)) => {
                        let base = sign_in.base.clone();
                        let _ = this.update(cx, |this, cx| this.mausbot_allowed(base, token, cx));
                        return;
                    }
                    Err(e) => {
                        let _ = this.update(cx, |this, cx| this.mausbot_failed(e.said(), cx));
                        return;
                    }
                }
            }
        })
        .detach();
    }

    fn mausbot_failed(&mut self, error: Said, cx: &mut Context<Self>) {
        if let Some(a) = self.adding.as_mut() {
            a.checking = false;
            a.signing = None;
            a.error = Some(error);
        }
        cx.notify();
    }

    /// MausBot let Trek in: list its bots with the session it gave.
    fn mausbot_allowed(&mut self, base: String, token: String, cx: &mut Context<Self>) {
        let task = self.workspace.update(cx, |ws, cx| {
            ws.bot_validate(Platform::MausBot, token.clone(), Some(base.clone()), cx)
        });
        if let Some(a) = self.adding.as_mut() {
            a.signing = None;
            a.session = Some((base, token));
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(a) = this.adding.as_mut() {
                    a.checking = false;
                    match result {
                        Ok(account) => {
                            a.picked = vec![true; account.bots.len()];
                            a.account = Some(account);
                        }
                        Err(e) => {
                            a.session = None;
                            a.error = Some(e.said());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Import what Connect checked: the account's bots picked, or one named by hand.
    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(adding) = self.adding.as_ref() else {
            return;
        };
        let Some(platform) = adding.platform else {
            return;
        };
        let (secret, endpoint) = match &adding.session {
            Some((base, token)) => (token.clone(), Some(base.clone())),
            None => (
                self.fields.secret.value(cx),
                Some(self.fields.endpoint.value(cx)).filter(|e| !e.trim().is_empty()),
            ),
        };
        let name = self.fields.name.value(cx);
        let model = Some(self.fields.model.value(cx)).filter(|m| !m.trim().is_empty());
        let remotes: Vec<_> = adding
            .account
            .as_ref()
            .map(|a| {
                a.bots
                    .iter()
                    .zip(&adding.picked)
                    .filter(|(_, on)| **on)
                    .map(|(r, _)| r.clone())
                    .collect()
            })
            .unwrap_or_default();
        let remote_id = Some(self.fields.remote.value(cx)).filter(|r| !r.trim().is_empty());
        let result: anyhow::Result<Option<String>> = self.workspace.update(cx, |ws, cx| {
            let mut last = None;
            if remotes.is_empty() {
                let remote = remote_id.map(|id| trek_core::bots::Remote {
                    id: id.trim().to_string(),
                    name: name.clone(),
                    detail: String::new(),
                    conversation: None,
                });
                last = Some(ws.bot_add(
                    platform,
                    &secret,
                    endpoint.clone(),
                    remote,
                    &name,
                    model.clone(),
                    cx,
                )?);
            } else {
                for r in remotes {
                    // Each bot keeps its own copy of the credential, and its platform's name.
                    last = Some(ws.bot_add(
                        platform,
                        &secret,
                        endpoint.clone(),
                        Some(r),
                        "",
                        model.clone(),
                        cx,
                    )?);
                }
            }
            Ok(last)
        });
        match result {
            Ok(Some(id)) => {
                self.fields.secret.set("", window, cx);
                self.adding = None;
                // Connected from a Trek bot's settings: that bot answers.
                if let Some(answers) = self.connect_for.take() {
                    self.workspace
                        .update(cx, |ws, cx| ws.bot_set_answers(&id, Some(answers), cx));
                }
                self.pick(id, cx);
            }
            Ok(None) => {}
            Err(e) => {
                if let Some(a) = self.adding.as_mut() {
                    a.error = Some(Said::of(e.as_ref()));
                }
                cx.notify();
            }
        }
    }

    /// Hire the bot Hire a bot describes.
    fn hire(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hiring) = self.hiring.as_ref() else {
            return;
        };
        let schedule = match parse_schedule(&self.fields.schedule.value(cx)) {
            Ok(s) => s,
            Err(e) => {
                if let Some(h) = self.hiring.as_mut() {
                    h.error = Some(e);
                }
                cx.notify();
                return;
            }
        };
        let upkeep = hiring.role.is_some_and(|r| r.uses == Uses::Project);
        if upkeep && hiring.folder.is_none() {
            if let Some(h) = self.hiring.as_mut() {
                h.error = Some(said!("bot-hire-project-first"));
            }
            cx.notify();
            return;
        }
        let mail = hiring.role.is_some_and(|r| r.uses == Uses::Mail);
        let (people, about) = (self.fields.people.value(cx), self.fields.about.value(cx));
        // Named, but nowhere to look: it would never start.
        let empty = |typed: &str| trek_core::bots::events::names(typed).is_empty();
        let named = !(empty(&people) && empty(&about));
        let ws = self.workspace.read(cx);
        let picked = (ws.bot_connections_offered().iter())
            .filter(|o| (o.kind).is_some_and(|(id, _)| id == trek_core::desk::mail::KIND))
            .any(|o| hiring.access.has(ws.conn(&o.name)));
        if mail && named && ws.mailboxes_in(&hiring.access).is_empty() {
            let why = match picked {
                // Not signed in yet, or its search is switched off.
                true => said!("bot-inbox-unread"),
                false => said!("bot-inbox-pick"),
            };
            if let Some(h) = self.hiring.as_mut() {
                h.error = Some(why);
            }
            cx.notify();
            return;
        }
        let new = NewTrekBot {
            name: self.fields.name.value(cx),
            role: self.fields.role.value(cx),
            instructions: self.fields.instructions.value(cx),
            agent: hiring.agent.clone(),
            model: None,
            effort: None,
            schedule,
            routine: self.fields.routine.value(cx),
            avatar: match hiring.avatar {
                Avatar::Image(_) => None,
                Avatar::Pal(n) if hiring.customized => Some(Avatar::Pal(n)),
                Avatar::Pal(n) => Some(Avatar::available(&self.workspace.read(cx).bots.bots, n)),
            },
            project: hiring.folder.clone(),
            worktree: upkeep,
            access: Some(hiring.access.clone()),
            career: hiring.role.is_some_and(|r| r.uses == Uses::Career),
        };
        let avatar = hiring.avatar.clone();
        let made = self.workspace.update(cx, |ws, cx| ws.bot_add_trek(new, cx));
        match made {
            Ok(id) => {
                // A picture from disk is copied in under the bot's id, so it's set once it has one.
                if matches!(avatar, Avatar::Image(_)) {
                    self.set_avatar(Some(&id), avatar, cx);
                }
                // It looks from now on, where it was given an inbox and told what for.
                if mail {
                    self.workspace.update(cx, |ws, cx| {
                        ws.bot_event_names(&id, &people, &about, cx);
                        if !ws.bot_events(&id).watch(On::Email).unnamed() {
                            ws.bot_event_switch(&id, On::Email, true, cx);
                        }
                    });
                }
                self.hiring = None;
                self.clear_fields(window, cx);
                self.pick(id, cx);
                self.take_keys(window, cx);
            }
            Err(e) => {
                if let Some(h) = self.hiring.as_mut() {
                    h.error = Some(Said::of(e.as_ref()));
                }
                cx.notify();
            }
        }
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(bot) = self.selected(cx) else { return };
        let caps = bot.platform.capabilities();
        let v = |f: &Field, cx: &App| Some(f.value(cx));
        let name = v(&self.fields.name, cx).filter(|n| !n.trim().is_empty());
        let mut config = Config::default();
        if caps.edit_name.yes() && bot.platform != Platform::Trek {
            config.name = name.clone();
        }
        if caps.edit_instructions.yes() && bot.platform != Platform::Trek {
            config.instructions = v(&self.fields.instructions, cx);
        }
        if caps.edit_model.yes() && bot.platform != Platform::Trek {
            config.model = v(&self.fields.model, cx).filter(|m| !m.trim().is_empty());
        }
        if caps.edit_profile.yes() {
            config.description = v(&self.fields.description, cx);
            config.short_description = v(&self.fields.short, cx);
            config.commands = v(&self.fields.commands, cx);
        }
        let trek = match bot.trek.clone() {
            Some(t) => match parse_schedule(&self.fields.schedule.value(cx)) {
                Ok(schedule) => Some(TrekBot {
                    role: self.fields.role.value(cx).trim().to_string(),
                    instructions: self.fields.instructions.value(cx).trim().to_string(),
                    schedule,
                    routine: self.fields.routine.value(cx).trim().to_string(),
                    ..t
                }),
                Err(e) => {
                    self.note = Some((e, true));
                    cx.notify();
                    return;
                }
            },
            None => None,
        };
        self.saving = true;
        self.note = None;
        let task = self.workspace.update(cx, |ws, cx| {
            ws.bot_configure(&bot.id, name, config, trek, cx)
        });
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.note = Some(match result {
                    Ok(()) => (said!("bot-saved"), false),
                    Err(e) => (e, true),
                });
                // Read back what the platform has now.
                this.filled_for = None;
                cx.notify();
            });
        })
        .detach();
    }

    fn control(&mut self, control: Control, cx: &mut Context<Self>) {
        let Some(bot) = self.selected(cx) else { return };
        self.workspace
            .update(cx, |ws, cx| ws.bot_control(&bot.id, control, cx));
    }

    fn set_prefs(
        &mut self,
        agent: Option<AgentId>,
        model: Option<String>,
        effort: Option<Effort>,
        cx: &mut Context<Self>,
    ) {
        let Some(bot) = self.selected(cx) else { return };
        let result = self.workspace.update(cx, |ws, cx| {
            ws.bot_set_prefs(&bot.id, agent, model, effort, cx)
        });
        if let Err(e) = result {
            self.note = Some((e, true));
            cx.notify();
        }
    }

    fn open_thread(&self, thread: String, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |ws, cx| ws.navigate(Route::Thread(thread), cx));
    }

    /// The bots side by side: up to `BOARD_MOST`, the picked one first, then the most recent.
    fn board_bots(&self, cx: &App) -> Vec<Bot> {
        let ws = self.workspace.read(cx);
        let mut bots: Vec<(i64, Bot)> = ws
            .bots
            .bots
            .iter()
            // Muse's chat is its own page, which is no column.
            .filter(|b| b.platform != Platform::Muse)
            .map(|b| (ws.bot_last(b).map_or(b.created, |(at, _)| at), b.clone()))
            .collect();
        bots.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        let mut out: Vec<Bot> = vec![];
        if let Some(b) = self.selected(cx).filter(|b| b.platform != Platform::Muse) {
            out.push(b);
        }
        for (_, b) in bots {
            if out.len() >= BOARD_MOST {
                break;
            }
            if !out.iter().any(|o| o.id == b.id) {
                out.push(b);
            }
        }
        out
    }

    // ---------- drawing: the list ----------

    /// `alone`: in a page's place, as wide as it would be.
    fn list(&self, alone: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let needing = ws.threads_calling();
        let selected = ws.bots.selected.clone();
        let query = self.fields.search.read(cx).value().trim().to_lowercase();
        let mut bots: Vec<&Bot> = ws
            .bots
            .bots
            .iter()
            .filter(|b| {
                query.is_empty()
                    || b.name.to_lowercase().contains(&query)
                    || b.role().to_lowercase().contains(&query)
            })
            .collect();
        bots.sort_by_key(|b| std::cmp::Reverse(ws.bot_last(b).map_or(b.created, |(at, _)| at)));
        let elsewhere = ws.bots.group.is_some() || self.grouping.is_some() || self.shown_staff(cx);
        let mut rows: Vec<(Place, SharedString, AnyElement)> = bots
            .into_iter()
            .map(|bot| {
                let status = ws.bot_status(bot, &needing);
                let unread = ws.bot_unread(bot, &needing);
                let last = ws.bot_last(bot);
                let at = last.as_ref().map_or(bot.created, |(at, _)| *at);
                let active = selected.as_deref() == Some(&bot.id)
                    && self.adding.is_none()
                    && self.hiring.is_none()
                    && !elsewhere;
                let id = bot.id.clone();
                let trouble = ws.muse_trouble(bot).map(|why| why.shown().into_owned());
                let said = trouble.or(last.as_ref().map(|l| l.1.clone()));
                let doing = match status {
                    Status::Working => self.row_doing(bot, ws),
                    Status::NeedsYou => now::wants(bot, ws),
                    Status::Scheduled => (ws.schedule_line(bot)).map(|s| s.shown().into_owned()),
                    _ => None,
                };
                let failed = status == Status::NeedsYou && now::failed(bot, ws);
                let line = row_line(bot, status, doing, failed, said.as_deref(), active, cx);
                let row = v_flex()
                    .id(SharedString::from(format!("bot-row-{}", bot.id)))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(match unread {
                        0 => t!("bot-row", bot = &bot.name, status = status_name(status)),
                        n => t!(
                            "bot-row-new",
                            bot = &bot.name,
                            status = status_name(status),
                            count = n
                        ),
                    })
                    .child(
                        h_flex()
                            .px(px(12.))
                            .py(px(8.))
                            .gap(px(12.))
                            .rounded(px(crate::fluent::control(radius::BUTTON)))
                            .cursor_pointer()
                            .when(active, |el| el.bg(crate::ui::chosen_place(cx)))
                            .when(!active, |el| {
                                el.hover(|s| s.bg(theme.foreground.opacity(0.035)))
                            })
                            .child(portrait(
                                &bot.avatar(),
                                48.,
                                portrait::mood(bot, status, ws),
                                unread,
                            ))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .max_w(px(130.))
                                                    .truncate()
                                                    .text_size(px(text::BODY))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(bot.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_size(to_rems(text::META))
                                                    .text_color(crate::ui::muted_in(active, cx))
                                                    .child(bot.role()),
                                            )
                                            .when_some(last.as_ref(), |el, (at, _)| {
                                                el.child(
                                                    div()
                                                        .flex_none()
                                                        .text_size(to_rems(text::META))
                                                        .text_color(crate::ui::muted_in(active, cx))
                                                        .child(clock(*at)),
                                                )
                                            }),
                                    )
                                    .child(
                                        h_flex()
                                            .gap(px(8.))
                                            .child(div().flex_1().min_w_0().child(line))
                                            .when(unread > 0, |el| {
                                                el.child(count_badge(unread, status, failed, cx))
                                            }),
                                    ),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.board = false;
                        this.pick(id.clone(), cx)
                    }))
                    .into_any_element();
                let key = SharedString::from(format!("bot-{}", bot.id));
                (place(status, at), key, row)
            })
            .collect();
        // Groups sit among the bots, by the same.
        rows.extend(self.group_rows(ws, &query, cx));
        rows.sort_by_key(|(place, ..)| *place);
        // One slides to its new place. A search narrows in place.
        let now = crate::motion::now(cx);
        let slides = crate::motion::enabled(cx) && query.is_empty();
        self.list_flip.borrow_mut().begin(slides);
        let rows: Vec<AnyElement> = (rows.into_iter())
            .map(|(_, key, row)| {
                crate::motion::flip_row(&self.list_flip, key, row, now, window).into_any_element()
            })
            .collect();
        self.list_flip.borrow_mut().end();
        let no_rows = rows.is_empty();
        let staff = self.staff_row(&query, cx);
        let empty = ws.bots.bots.is_empty();
        let has_search = !query.is_empty();
        v_flex()
            .id("bot-list")
            .test_support()
            .h_full()
            .map(|el| match alone {
                true => el.flex_1().min_w_0(),
                false => (el.w(px(fold::LIST_W)).flex_none())
                    .border_r_1()
                    .border_color(theme.foreground.opacity(0.06)),
            })
            .child(
                h_flex()
                    .flex_none()
                    .px(px(12.))
                    .pt(px(8.))
                    .pb(px(6.))
                    .gap(px(4.))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&self.fields.search)
                                .small()
                                .prefix(
                                    Icon::new(gpui_kit::component::IconName::Search)
                                        .size(px(13.))
                                        .text_color(theme.muted_foreground),
                                )
                                .cleanable(true),
                        ),
                    )
                    .child(
                        ui::icon_button(
                            "bot-board",
                            crate::assets::Lucide::Columns2,
                            t!("bot-board"),
                        )
                        .selected(self.board)
                        .disabled(self.board_bots(cx).is_empty())
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.board = !this.board;
                            this.adding = None;
                            this.hiring = None;
                            this.settings = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        ui::icon_button(
                            "group-add",
                            crate::assets::Lucide::Users,
                            t!("bot-group-new"),
                        )
                        .selected(self.grouping.as_ref().is_some_and(|g| g.editing.is_none()))
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.start_grouping(None, window, cx)
                            }),
                        ),
                    )
                    .child(
                        ui::icon_button("bot-add", crate::assets::Lucide::Plus, t!("bot-new"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.start_hiring(window, cx)),
                            ),
                    ),
            )
            .children(staff)
            .child(
                v_flex()
                    .id("bot-rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(6.))
                    .pb(px(6.))
                    .gap(px(2.))
                    .children(crate::seal_review::notice(
                        "bots-seal-notice",
                        &self.workspace,
                        cx,
                    ))
                    .when(empty && !ws.seal_waiting(), |el| {
                        el.child(
                            div()
                                .p(px(12.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-list-empty")),
                        )
                    })
                    .when(has_search && no_rows && !empty, |el| {
                        el.child(
                            div()
                                .p(px(12.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-list-no-match")),
                        )
                    })
                    .child(crate::motion::flip_scope(
                        &self.list_flip,
                        v_flex().w_full().gap(px(2.)).children(rows),
                    )),
            )
            .into_any_element()
    }

    // ---------- drawing: one bot's chat ----------

    fn header(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let status = ws.bot_status(bot, &ws.threads_calling());
        let mood = portrait::mood(bot, status, ws);
        let trek = bot.platform == Platform::Trek;
        let fresh = self.fresh.contains(&bot.id);
        let id = bot.id.clone();
        let answers = bot
            .link
            .as_ref()
            .and_then(|l| l.answers.as_deref())
            .and_then(|a| ws.bot(a))
            .map(|b| b.name.clone());
        let sub = match (bot.platform, answers) {
            (Platform::Trek | Platform::Muse, _) => bot.role(),
            (p, Some(a)) => t!("bot-platform-answered-by", platform = p.label(), bot = a),
            (p, None) if bot.role().is_empty() => p.label().to_string(),
            (p, None) => format!("{} · {}", bot.role(), p.label()),
        };
        // Narrow, what it's doing goes under its name, in its role's place.
        let narrow = self.narrow();
        // Not what the character on the composer already says.
        let told = (self.now(bot, cx)).is_some_and(|n| n.tells(status));
        let chip = (status.said() && !told).then(|| state_chip(bot, status, mood, cx));
        let (under, beside) = match narrow {
            true => (chip, None),
            false => (None, chip),
        };
        h_flex()
            .flex_none()
            .h(px(60.))
            .px(px(if narrow { 12. } else { 16. }))
            .gap(px(if narrow { 6. } else { 8. }))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.06))
            .children(self.list_button(cx))
            .child(
                h_flex()
                    .id("bot-header")
                    .test_support()
                    .role(Role::Button)
                    .aria_label(t!("bot-row-settings", bot = &bot.name))
                    .flex_1()
                    .min_w_0()
                    .gap(px(12.))
                    .cursor_pointer()
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(text::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(bot.name.clone()),
                            )
                            .when(!sub.is_empty() && under.is_none(), |el| {
                                el.child(
                                    div()
                                        .truncate()
                                        .text_size(to_rems(text::META))
                                        .text_color(theme.muted_foreground)
                                        .child(sub),
                                )
                            })
                            .children(under.map(|chip| h_flex().child(chip))),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings = true;
                        cx.notify();
                    })),
            )
            .children(beside)
            .when(trek && Self::has_desk(bot), |el| {
                let bid = id.clone();
                el.child(
                    ui::icon_button("bot-desk-open", crate::icons::Mark::Cv, t!("bot-tool-cv"))
                        .selected(self.desk.open)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match this.desk.open {
                                true => this.desk = Default::default(),
                                false => this.desk_open(&bid, cx),
                            }
                            cx.notify();
                        })),
                )
            })
            .when(trek, |el| {
                let bid = id.clone();
                el.child(
                    ui::icon_button(
                        "bot-browser",
                        crate::assets::Lucide::Globe,
                        t!("bot-browser-tip", bot = &bot.name),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.open_bot_browser(&bid, cx));
                    })),
                )
            })
            .when(trek, |el| {
                el.child(
                    ui::icon_button(
                        "bot-new-chat",
                        crate::icons::Mark::NewThread,
                        t!("palette-new-thread"),
                    )
                    .selected(fresh)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.fresh.remove(&id) {
                            this.fresh.insert(id.clone());
                        }
                        cx.notify();
                    })),
                )
            })
            .when(bot.platform == Platform::Muse, |el| {
                el.child(self.muse_reload(cx))
            })
            .child(
                ui::icon_button(
                    "bot-settings-open",
                    gpui_kit::component::IconName::Ellipsis,
                    t!("settings-title"),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.settings = !this.settings;
                    cx.notify();
                })),
            )
            .into_any_element()
    }

    /// The chat with `bot`, as rows. `compact`: a side-by-side column.
    /// Each row has a key of its own, which it keeps as the chat grows. `told`: the thread the
    /// character on the composer speaks about, which needs no card of its own.
    fn messages(
        &self,
        bot: &Bot,
        told: Option<&str>,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Vec<Row> {
        let mut out: Vec<Row> = vec![];
        let mut day: Option<chrono::NaiveDate> = None;
        let mut divider = |at: Option<i64>, out: &mut Vec<Row>, cx: &App| {
            let Some(d) = at.and_then(local_day) else {
                return;
            };
            if day != Some(d) {
                day = Some(d);
                out.push((format!("day {d} {}", out.len()).into(), day_divider(d, cx)));
            }
        };
        if let Some(t) = bot.trek.clone() {
            let threads = {
                let ws = self.workspace.read(cx);
                let mut threads: Vec<String> = (t.threads.iter())
                    .filter(|id| ws.thread(id).is_some())
                    .cloned()
                    .collect();
                // Those on another computer, while its threads are listed here.
                let mut there: Vec<String> = (t.ran_there.iter())
                    .filter(|id| ws.thread(id).is_some())
                    .cloned()
                    .collect();
                there.extend(ws.schedule_runs(&bot.id));
                if !there.is_empty() {
                    threads.extend(there);
                    threads.sort_by_key(|id| (ws.thread(id).map(|t| t.created_at), id.clone()));
                    threads.dedup();
                }
                threads
            };
            for thread in threads {
                // A run on the computer that has its schedule, or had it: it's read there.
                if let Some((host, _)) = crate::machines::split_id(&thread) {
                    let (name, at, title, state) = {
                        let ws = self.workspace.read(cx);
                        let t = ws.thread(&thread);
                        let host = ws.machines.get(host);
                        (
                            host.map(|m| m.entry.name.clone()).unwrap_or_default(),
                            t.map(|t| t.created_at),
                            t.map(|t| task_title(&bot.name, &t.title))
                                .unwrap_or_default(),
                            ws.thread_state(&thread),
                        )
                    };
                    divider(at, &mut out, cx);
                    let key = |part: &str| SharedString::from(format!("{thread} {part}"));
                    out.push((
                        key("from"),
                        aside_right(t!("hub-source-on", machine = name), cx),
                    ));
                    out.push((
                        key("card"),
                        run_card(bot, &thread, title, state, compact, cx),
                    ));
                    continue;
                }
                let (tasks, state, asks, model, title, from, cwd) = {
                    let ws = self.workspace.read(cx);
                    let state = ws.thread_state(&thread);
                    (
                        tasks_of(ws, &thread, state),
                        state,
                        ws.bot_thread_asks(&thread),
                        thread_model(ws, &thread),
                        ws.thread(&thread)
                            .map(|t| task_title(&bot.name, &t.title))
                            .unwrap_or_default(),
                        ws.bot_thread_chat(&thread),
                        ws.thread(&thread).and_then(|t| t.cwd.clone()),
                    )
                };
                let n = tasks.len();
                for (i, task) in tasks.into_iter().enumerate() {
                    let last = i + 1 == n;
                    let at = format!("{thread}#{i}");
                    let key = |part: &str| SharedString::from(format!("{at} {part}"));
                    divider(task.at, &mut out, cx);
                    // A chat app's thread says where its asks came from.
                    if i == 0
                        && let Some(from) = &from
                    {
                        out.push((
                            key("from"),
                            aside_right(t!("bot-asked-from", chat = from), cx),
                        ));
                    }
                    if !task.ask.is_empty() {
                        out.push((key("ask"), mine(&task.ask, compact, cx)));
                    }
                    if !compact && !task.images.is_empty() {
                        let names: Vec<String> = (task.images.iter())
                            .filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
                            .collect();
                        out.push((
                            key("files"),
                            aside_right(t!("bot-attached", files = names.join(", ")), cx),
                        ));
                    }
                    let working = last && state == ThreadState::Working;
                    // It ended, whichever way: finished, stopped, or let down by its agent. One
                    // that answered may still have sub-agents at work.
                    let over = !last
                        || task.took.is_some()
                        || matches!(state, ThreadState::Finished | ThreadState::Failed);
                    if !task.steps.is_empty() {
                        // Done with, its steps fold into a line: what came of them is what counts.
                        // One that failed shows how far it got.
                        let folds = !compact && over && task.error.is_none();
                        out.push((
                            key("steps"),
                            match folds {
                                true => self.folded_steps(&at, &task, cx),
                                false => {
                                    if !compact {
                                        self.listed.borrow_mut().insert(at.clone());
                                    }
                                    let waits = last && state == ThreadState::NeedsApproval;
                                    steps(&task.steps, waits, compact, cx)
                                }
                            },
                        ));
                    }
                    if !task.answer.is_empty() {
                        let md = self.answer(&at, &task.answer, cx);
                        out.push((
                            key("answer"),
                            reply(bot, None, &task.answer, Some(md), compact, false, cx),
                        ));
                        if !compact && over {
                            // The one spoken about opens from there.
                            let opens = last && told != Some(thread.as_str());
                            let line = now::Came {
                                answer: &task.answer,
                                files: self.files_there(&at, &task.files, cwd.as_deref(), cx),
                                model: model.as_deref(),
                                opens: opens.then_some(thread.as_str()),
                            };
                            out.push((key("result"), self.result_line(&at, line, cx)));
                        } else if !compact {
                            // Its room is there already, so the answer stays put as it ends.
                            out.push((key("room"), now::result_room()));
                        }
                    } else if compact
                        && working
                        && !task
                            .steps
                            .iter()
                            .any(|(_, s)| *s == Some(ToolStatus::Running))
                    {
                        // A step at work already turns in the list above.
                        out.push((key("working"), working_line(bot, &task.steps, cx)));
                    }
                    // In a chat, a card is for a thread that isn't the one spoken about.
                    if last
                        && told != Some(thread.as_str())
                        && (compact || state != ThreadState::Finished)
                        && let Some(card) = result_card(
                            bot,
                            &thread,
                            &title,
                            state,
                            asks.clone(),
                            &task,
                            compact,
                            cx,
                        )
                    {
                        out.push((key("card"), card));
                    }
                }
            }
            return out;
        }
        let (log, busy) = {
            let ws = self.workspace.read(cx);
            (
                ws.bots.log(&bot.id).cloned().unwrap_or_default(),
                ws.bots.busy.contains(&bot.id),
            )
        };
        let current = self.conversation_of(bot, cx);
        let messages = current
            .as_deref()
            .map(|c| log.conversation(c))
            .unwrap_or_default();
        // What a chat app's bot says is what Trek sent as it: a Trek agent's answer, or the
        // user's own words.
        let ours = bot.link.is_some();
        let mut keys: HashSet<(i64, bool)> = HashSet::new();
        for m in &messages {
            divider(Some(m.at), &mut out, cx);
            let row = match &m.author {
                Author::You => mine(&m.text, compact, cx),
                Author::Bot if ours => {
                    // A line break in the chat is a line break here (markdown would join them).
                    let lines = m.text.replace('\n', "  \n");
                    let md = self.answer(&format!("{}#{}", bot.id, m.id), &lines, cx);
                    reply(bot, None, &m.text, Some(md), compact, false, cx)
                }
                Author::Bot => reply(bot, None, &m.text, None, compact, false, cx),
                Author::Person(name) => person(name, &m.text, compact, cx),
            };
            // A message sent from here takes the id its platform gives it once it's there: by its
            // time and author it stays the same row.
            let who = matches!(m.author, Author::You);
            let other = match keys.insert((m.at, who)) {
                true => "",
                false => m.id.as_str(),
            };
            let key = |part: &str| SharedString::from(format!("{} {who} {other} {part}", m.at));
            out.push((key("said"), row));
            // A Grok Bot routine's run: started from here, answered there or, with replies on,
            // here.
            if bot.platform == Platform::GrokBot && m.author == Author::You {
                let newest = messages
                    .iter()
                    .rev()
                    .find(|o| o.author == Author::You)
                    .is_some_and(|o| o.id == m.id);
                out.push((
                    key("run"),
                    aside_right(self.run_words(bot, m, newest, cx), cx),
                ));
            }
            if !m.attachments.is_empty() {
                out.push((
                    key("files"),
                    div()
                        .w_full()
                        .text_size(to_rems(text::META))
                        .text_color(cx.theme().muted_foreground)
                        .when(m.author == Author::You, |el| el.text_right())
                        .child(t!("bot-attached", files = m.attachments.join(", ")))
                        .into_any_element(),
                ));
            }
        }
        if busy && compact {
            out.push(("working".into(), working_line(bot, &[], cx)));
        }
        out
    }

    /// A finished task's steps as one line. Just ended in front of the user, the list closes up
    /// into it.
    fn folded_steps(&self, at: &str, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        let line = self.steps_line(at, task, cx);
        let clock = crate::motion::now(cx);
        let mut folding = self.folding.borrow_mut();
        if self.listed.borrow_mut().remove(at)
            && crate::motion::enabled(cx)
            && let Some(from) = (self.chat_flip.borrow()).height(&format!("{at} steps"))
        {
            use crate::motion::{QUICK, Spring, UNIT};
            let mut spring = Spring::new(QUICK, UNIT, 0., clock);
            spring.set(1., true, clock);
            *folding = Some((at.to_string(), from, spring));
        }
        let t = match &*folding {
            Some((which, from, spring)) if which == at => (spring.moving(clock)
                && !self.steps_open.contains(at))
            .then(|| (*from, spring.value(clock).clamp(0., 1.))),
            _ => return line,
        };
        let Some((from, t)) = t else {
            *folding = None;
            return line;
        };
        // One goes before the other comes: they stand in the same place.
        div()
            .relative()
            .w_full()
            .overflow_hidden()
            .h(px(crate::motion::lerp(from, STEPS_LINE.min(from), t)))
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .opacity((1. - 2. * t).max(0.))
                    .child(steps(&task.steps, false, false, cx)),
            )
            .child(div().opacity((2. * t - 1.).max(0.)).child(line))
            .into_any_element()
    }

    /// A finished task's steps as one line, which opens to all of them.
    fn steps_line(&self, at: &str, task: &Task, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let open = self.steps_open.contains(at);
        let short = (task.steps.iter())
            .filter(|(_, s)| *s == Some(ToolStatus::Failed))
            .count();
        let words = match (task.took_steps(), short) {
            (0, _) => t!("bot-steps-said"),
            (n, 0) => t!("bot-steps", count = n),
            (n, short) => t!(
                "bot-steps-failed",
                steps = t!("bot-steps", count = n),
                failed = short
            ),
        };
        let key = at.to_string();
        v_flex()
            .gap(px(4.))
            .child(
                h_flex().child(
                    h_flex()
                        .id(SharedString::from(format!("bot-steps-{at}")))
                        .keyboard_reachable(cx)
                        .test_support()
                        .role(Role::Button)
                        .aria_label(match open {
                            true => t!("bot-steps-hide", steps = &words),
                            false => t!("bot-steps-show", steps = &words),
                        })
                        .gap(px(4.))
                        .pl(px(6.))
                        .pr(px(8.))
                        .py(px(2.))
                        .rounded(px(crate::fluent::control(radius::BUTTON)))
                        .cursor_pointer()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .hover(|s| {
                            s.bg(theme.foreground.opacity(0.05))
                                .text_color(theme.foreground)
                        })
                        .child(
                            Icon::new(match open {
                                true => gpui_kit::component::IconName::ChevronDown,
                                false => gpui_kit::component::IconName::ChevronRight,
                            })
                            .size(px(11.)),
                        )
                        .child(words)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.steps_open.remove(&key) {
                                this.steps_open.insert(key.clone());
                            }
                            this.chat_hold = true;
                            cx.notify();
                        })),
                ),
            )
            .when(open, |el| el.child(steps(&task.steps, false, false, cx)))
            .into_any_element()
    }

    /// What's said under a Grok Bot run: where its answer is, or that it's awaited.
    fn run_words(
        &self,
        bot: &Bot,
        run: &trek_core::bots::Message,
        newest: bool,
        cx: &App,
    ) -> String {
        let ws = self.workspace.read(cx);
        let at = clock(run.at);
        let is_event = trek_core::bots::reply::is_event_id(&run.id);
        if ws.bot_answered(bot, &run.id) {
            return t!("bot-run-started", when = at);
        }
        if bot.replies.is_none() || !is_event || !bot.reply_events.contains(&run.id) {
            return match (newest, bot.replies.is_none()) {
                (true, true) => t!("bot-run-replies-off", when = at),
                _ => t!("bot-run-elsewhere", when = at),
            };
        }
        if ws.bot_run_awaiting_reply(bot, &run.id, run.at) {
            t!("bot-run-awaited", when = at)
        } else {
            t!("bot-run-unanswered", when = at)
        }
    }

    /// A Trek bot's answer as markdown, made once per message: `key` names where it's drawn (a
    /// thread's task, a group's line), as one view can't be drawn twice in a frame (two bots
    /// answering in the same words would abort the app).
    fn answer(&self, key: &str, text_: &str, cx: &mut Context<Self>) -> Entity<TextViewState> {
        let key = format!("{key}\u{0}{text_}");
        let mut answers = self.answers.borrow_mut();
        if let Some(md) = answers.get(&key) {
            return md.clone();
        }
        if answers.len() > 400 {
            answers.clear();
        }
        let md = cx.new(|cx| TextViewState::markdown(text_, cx));
        answers.insert(key, md.clone());
        md
    }

    fn chat(&mut self, bot: &Bot, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let (conflict, error, log, offline) = {
            let ws = self.workspace.read(cx);
            (
                ws.bot_conflict_words(&bot.id),
                ws.bots.errors.get(&bot.id).cloned(),
                ws.bots.log(&bot.id).cloned().unwrap_or_default(),
                ws.bot_offline(bot).then(|| ws.bot_unreached(bot)),
            )
        };
        let conversations = log.conversations();
        let waiting = log.waiting();
        let current = self.conversation_of(bot, cx);
        let now = self.now(bot, cx);
        // Back from another page is opening it again.
        if self.chat_was.is_none() {
            self.opened = None;
        }
        self.opens_with(bot, now.as_ref());
        let told = now.as_ref().and_then(|n| n.thread.clone());
        let messages = self.messages(bot, told.as_deref(), false, cx);
        let empty = messages.is_empty();
        // Steps closing up into their line, begun only where motion is on (`folded_steps`).
        let clock = crate::motion::now(cx);
        if let Some((.., spring)) = &*self.folding.borrow() {
            spring.frame(clock, window);
        }
        // Opened, another chat picked or a message came in: to the newest, as a chat does. An
        // answer that grows as it's written keeps the newest in view when it was there.
        let showing = (bot.id.clone(), current.clone(), messages.len());
        let at_newest =
            (self.chat_scroll.offset().y + self.chat_scroll.max_offset().y).abs() < px(4.);
        // What was just unfolded opens downward from where it was pressed.
        let hold = std::mem::take(&mut self.chat_hold);
        if (at_newest && !hold) || self.chat_seen.borrow().as_ref() != Some(&showing) {
            self.chat_scroll.scroll_to_bottom();
        }
        *self.chat_seen.borrow_mut() = Some(showing);
        let id = bot.id.clone();
        // Several people write to a Telegram bot: each is a chat of its own, picked above.
        let chats = (bot.platform != Platform::Trek && conversations.len() > 1).then(|| {
            h_flex()
                .id("bot-conversations")
                .test_support()
                .flex_none()
                .px(px(16.))
                .pt(px(8.))
                .gap(px(6.))
                .flex_wrap()
                .children(conversations.iter().enumerate().map(|(i, (c, title, _))| {
                    let on = current.as_deref() == Some(c.as_str());
                    let waits = waiting.contains(c);
                    let (bid, cid) = (bot.id.clone(), c.clone());
                    let title = if title.is_empty() {
                        log.conversation(c)
                            .first()
                            .map(|m| one_line(&m.text, 24))
                            .unwrap_or_else(|| t!("bot-chat"))
                    } else {
                        title.clone()
                    };
                    crate::ui::tab(h_flex().id(("bot-conversation", i)), on, cx)
                        .test_support()
                        .h(px(crate::scale::height::SMALL))
                        .max_w_full()
                        .gap(px(6.))
                        .px(px(8.))
                        .text_size(px(text::LABEL))
                        .child(div().min_w_0().truncate().child(title))
                        .when(waits, |el| el.child(dot(crate::palette::needs_you(cx))))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.conversation = Some((bid.clone(), cid.clone()));
                            this.workspace
                                .update(cx, |ws, cx| ws.bot_seen(&bid, &cid, cx));
                            cx.notify();
                        }))
                }))
                .into_any_element()
        });
        let strip = self.chat_strip(bot, current.as_deref(), &conversations, cx);
        let offline_banner = offline.filter(|_| conflict.is_none()).map(|why| {
            let id = bot.id.clone();
            banner(
                "bot-offline",
                why.shown().into_owned(),
                Some((
                    t!("composer-offline-try-now"),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| ws.bot_retry(&id, cx))
                    })) as Click,
                )),
                false,
                cx,
            )
        });
        let conflict_banner = conflict.map(|words| {
            banner(
                "bot-conflict",
                words.shown().into_owned(),
                Some((
                    t!("bot-take-over"),
                    Box::new(cx.listener(|this, _, _, cx| this.control(Control::TakeOver, cx)))
                        as Click,
                )),
                false,
                cx,
            )
        });
        let error_banner = error.map(|e| {
            banner(
                "bot-error",
                e.shown().into_owned(),
                Some((
                    t!("composer-dismiss"),
                    Box::new(cx.listener(move |this, _, _, cx| {
                        this.workspace
                            .update(cx, |ws, cx| ws.bot_clear_error(&id, cx))
                    })) as Click,
                )),
                true,
                cx,
            )
        });
        let hello = empty.then(|| self.hello(bot, cx));
        let composer = self.composer(bot, cx);
        // An empty chat has the character already, big.
        let working = (now.as_ref()).is_some_and(|n| n.state == ThreadState::Working);
        self.keep_time(working, window, cx);
        self.notice_the_end(now.as_ref(), cx);
        let now_line = (!empty).then(|| self.now_line(bot, now, cx));
        // At its newest a chat stands on its last line: a new row fades in there and the ones
        // over it slide up, as seen in the window. Scrolled back, just opened or given another
        // size, it's drawn in place.
        let chat = format!("{} {}", bot.id, current.as_deref().unwrap_or_default());
        let banners = usize::from(chats.is_some())
            + usize::from(conflict_banner.is_some())
            + usize::from(offline_banner.is_some())
            + usize::from(error_banner.is_some())
            + usize::from(strip.is_some());
        let fit = ChatFit {
            chat: chat.clone(),
            beside: self.settings || self.desk.open,
            size: size(self.fold.width(), window.viewport_size().height),
            banners,
            newest: at_newest,
        };
        if self.chat_was.as_ref().is_none_or(|was| was.chat != chat) {
            self.chat_flip = Default::default();
        }
        let still = at_newest && !hold && self.chat_was.as_ref() == Some(&fit);
        self.chat_fit = Some(fit);
        self.chat_flip
            .borrow_mut()
            .begin(still && crate::motion::enabled(cx));
        // Those further up are out of sight.
        let from = messages.len().saturating_sub(SLIDING);
        let messages: Vec<AnyElement> = (messages.into_iter().enumerate())
            .map(|(i, (key, row))| match i < from {
                true => row,
                false => crate::motion::flip_row(&self.chat_flip, key, row, clock, window)
                    .into_any_element(),
            })
            .collect();
        self.chat_flip.borrow_mut().end();
        let rows = v_flex()
            .w_full()
            .gap(px(12.))
            .children(hello)
            .children(messages);
        let scrolled = v_flex()
            .id("bot-messages")
            .test_support()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .items_center()
            .px(px(16.))
            .py(px(16.))
            .child(
                // A short chat stands by the composer, next to who answers.
                div()
                    .w_full()
                    .max_w(px(CHAT_W))
                    .when(!empty, |el| el.mt_auto())
                    .child(rows),
            );
        v_flex()
            .id("bot-chat")
            .test_support()
            .flex_1()
            .min_h_0()
            .children(chats)
            .children(conflict_banner)
            .children(offline_banner)
            .children(error_banner)
            .children(strip)
            // Placed against what doesn't scroll, so a row is where it's seen.
            .child(crate::motion::flip_scope(&self.chat_flip, scrolled))
            .children(now_line.map(|line| {
                h_flex()
                    .flex_none()
                    .justify_center()
                    .px(px(16.))
                    // Its feet are on the composer's edge.
                    .mb(px(-3.)) // scale: ok, its feet touch the box
                    .child(line)
            }))
            .child(composer)
            .into_any_element()
    }

    /// What an empty chat says: the bot, big, and what to do.
    fn hello(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        if bot.link.is_some() {
            return self.chat_app_hello(bot, cx);
        }
        let theme = cx.theme();
        let asks: &[&str] = match bot.platform {
            Platform::Trek => trek_core::bots::first_asks(&bot.role()),
            _ => &[],
        };
        let line = match bot.platform {
            Platform::Trek => match self.workspace.read(cx).schedule_times(bot).0 {
                Some(when) => t!(
                    "bot-hello-trek-scheduled",
                    bot = &bot.name,
                    when = when.shown()
                ),
                None => t!("bot-hello-trek"),
            },
            Platform::Telegram => t!("bot-hello-telegram", bot = &bot.name),
            Platform::GrokBot if bot.replies.is_some() => {
                t!("bot-hello-grok-replies", bot = &bot.name)
            }
            Platform::GrokBot => t!("bot-hello-grok", bot = &bot.name),
            Platform::MausBot => t!("bot-hello-mausbot", bot = &bot.name),
            _ => t!("bot-hello-other", bot = &bot.name),
        };
        v_flex()
            .id("bot-hello")
            .test_support()
            .w_full()
            .pt(px(space::SECTION * 2.))
            .items_center()
            .gap(px(8.))
            .child(portrait(&bot.avatar(), 126., Mood::Idle, 0))
            .child(
                div()
                    .text_size(px(text::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(bot.name.clone()),
            )
            .child(
                div()
                    .max_w(px(380.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(line),
            )
            .when(!asks.is_empty(), |el| {
                el.child(
                    v_flex()
                        .pt(px(12.))
                        .w_full()
                        .max_w(px(420.))
                        .gap(px(6.))
                        .children(asks.iter().enumerate().map(|(i, ask)| {
                            let ask = *ask;
                            h_flex()
                                .id(("bot-first-ask", i))
                                .keyboard_reachable(cx)
                                .test_support()
                                .role(Role::Button)
                                .aria_label(ask)
                                .w_full()
                                .gap(px(8.))
                                .px(px(12.))
                                .py(px(8.))
                                .rounded(px(crate::fluent::surface(radius::CARD)))
                                .border_1()
                                .border_color(theme.foreground.opacity(0.1))
                                .cursor_pointer()
                                .hover(|s| s.bg(theme.foreground.opacity(0.04)))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(text::BODY))
                                        // One the owner finishes trails off.
                                        .child(match ask.strip_suffix(' ') {
                                            Some(start) => format!("{start}…"),
                                            None => ask.to_string(),
                                        }),
                                )
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.start_ask(ask, window, cx)
                                }))
                        })),
                )
            })
            .into_any_element()
    }

    /// The keys go where this page writes: the composer on screen, else the page.
    pub fn take_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let forms = self.hiring.is_some() || self.adding.is_some() || self.grouping.is_some();
        let (muse, chat) = match self.selected(cx) {
            Some(b) => (b.platform == Platform::Muse, true),
            None => (false, self.shown_group(cx).is_some()),
        };
        // In a narrow window the list of bots has the page, and no message box is drawn. A bot
        // opened from elsewhere takes the list's place in the next frame.
        let opening = self.workspace.read(cx).bots.picks != self.picks;
        let listed = self.narrow() && self.fold.list && !opening;
        if self.picking_kind() {
            self.kinds.focus.focus(window, cx);
        } else if listed
            || !chat
            || muse
            || forms
            || self.settings
            || self.board
            || self.shown_staff(cx)
        {
            self.focus.focus(window, cx);
        } else {
            self.fields.message.update(cx, |s, cx| s.focus(window, cx));
        }
    }

    /// Put `ask` in the composer, for the owner to finish and send.
    fn start_ask(&mut self, ask: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.message.update(cx, |s, cx| {
            // The caret is after it, and undo brings back what was there.
            s.select_all(window, cx);
            s.replace(ask.to_string(), window, cx);
            s.focus(window, cx);
        });
        cx.notify();
    }

    fn composer(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let caps = bot.platform.capabilities();
        let paused = bot.paused && bot.platform != Platform::Trek;
        let busy = self.workspace.read(cx).bots.busy.contains(&bot.id);
        let fresh = self.fresh.contains(&bot.id);
        // A chat app's bot writes in a chat: with none yet, there's nowhere to write, and the
        // page shows how to pair instead.
        if bot.platform == Platform::Telegram && self.conversation_of(bot, cx).is_none() {
            return div().into_any_element();
        }
        let blocked = paused;
        let nothing = self.wrote_nothing(cx) && self.files.is_empty();
        let picker = match bot.platform {
            Platform::Trek => self.model_picker(bot, cx),
            _ => platform_chip(bot, cx),
        };
        let send_words: String = if bot.platform == Platform::GrokBot {
            t!("settings-project-action-run")
        } else {
            t!("keys-send")
        };
        v_flex()
            .flex_none()
            .items_center()
            .px(px(16.))
            .pb(px(16.))
            .child(
                crate::composer::look::message_box(cx)
                    .id("bot-composer")
                    .test_support()
                    .max_w(px(CHAT_W))
                    .when(paused, |el| {
                        el.child(
                            h_flex()
                                .gap(px(8.))
                                .px(px(4.))
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(t!("bot-is-paused", bot = &bot.name)),
                                )
                                .child(
                                    Button::new("bot-resume")
                                        .xsmall()
                                        .outline()
                                        .label(t!("sidebar-resume"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.control(Control::Resume, cx)
                                        })),
                                ),
                        )
                    })
                    .when(fresh, |el| {
                        el.child(
                            div()
                                .px(px(4.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-next-new-thread")),
                        )
                    })
                    .when(!self.files.is_empty(), |el| {
                        el.child(h_flex().gap(px(6.)).flex_wrap().children(
                            self.files.iter().enumerate().map(|(i, f)| {
                                let name = f
                                    .file_name()
                                    .map(|n| n.to_string_lossy().to_string())
                                    .unwrap_or_default();
                                Button::new(("bot-file", i))
                                    .xsmall()
                                    .ghost()
                                    .label(name)
                                    .icon(Icon::new(crate::assets::Lucide::X))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if i < this.files.len() {
                                            this.files.remove(i);
                                        }
                                        cx.notify();
                                    }))
                            }),
                        ))
                    })
                    .child(
                        crate::composer::look::message_field()
                            .id("bot-message-input")
                            .test_support()
                            .child(
                                Textarea::new(&self.fields.message)
                                    .aria_label(ask_words(bot))
                                    .appearance(false)
                                    .text_size(px(text::BODY)),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(4.))
                            .when(caps.attachments.yes(), |el| {
                                el.child(
                                    ui::icon_button(
                                        "bot-attach",
                                        Icon::new(gpui_kit::component::IconName::Plus)
                                            .text_color(theme.muted_foreground),
                                        t!("bot-attach-files"),
                                    )
                                    .with_size(px(crate::composer::look::CONTROL))
                                    .with_icon_size(px(crate::composer::look::CONTROL_GLYPH))
                                    .on_click(cx.listener(
                                        |this, _, window, cx| this.pick_files(window, cx),
                                    )),
                                )
                            })
                            .child(picker)
                            .child(div().flex_1())
                            .child(
                                Button::new("bot-send")
                                    .with_size(px(crate::composer::look::CONTROL))
                                    .with_icon_size(px(crate::composer::look::CONTROL_GLYPH))
                                    .map(|b| ui::send_button(b, nothing, cx))
                                    .icon(
                                        Icon::new(gpui_kit::component::IconName::ArrowUp)
                                            .size(px(16.)),
                                    )
                                    .accessibility_label(send_words.clone())
                                    .tooltip(send_words)
                                    .loading(busy)
                                    .disabled(blocked)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.send(window, cx)),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// A Trek bot's agent, model and effort, as the thread composer's pill shows them, with a menu
    /// of the agents it may run on (each with its models) and the efforts.
    fn model_picker(&self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let t = bot.trek.clone().unwrap_or_default();
        let agent = t
            .agent
            .as_deref()
            .map(AgentId::from_key)
            .unwrap_or_else(|| ws.draft_prefs.agent.clone());
        let models = ws.models_for(&agent);
        let label = t
            .model
            .as_deref()
            .map(|m| crate::composer::model_name(&models, m))
            .or_else(|| ws.default_model_for(&agent).map(|m| m.name))
            .unwrap_or_else(|| agent.display_name());
        let effort = t
            .effort
            .as_deref()
            .and_then(Effort::parse)
            .unwrap_or(ws.draft_prefs.effort);
        let shown = t
            .model
            .as_deref()
            .and_then(|m| {
                models
                    .iter()
                    .find(|i| crate::composer::same_model(m, &i.id))
                    .cloned()
            })
            .or_else(|| ws.default_model_for(&agent));
        let has_effort = trek_core::catalog::takes_effort(&agent, shown.as_ref());
        let efforts: Vec<Effort> = shown
            .as_ref()
            .map(|m| m.efforts.clone())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| vec![Effort::Low, Effort::Medium, Effort::High]);
        let agents: Vec<(AgentId, Vec<(String, String)>)> = ws
            .bot_agents()
            .into_iter()
            .map(|a| {
                let models = ws
                    .models_for(&a)
                    .into_iter()
                    .map(|m| (m.id, m.name))
                    .collect();
                (a, models)
            })
            .collect();
        let me = cx.entity().downgrade();
        let (now_agent, now_model) = (agent.clone(), t.model.clone());
        Button::new("bot-model")
            .ghost()
            .small()
            .child(
                h_flex()
                    .gap(px(6.))
                    .child(ui::agent_glyph(&agent, cx))
                    .child(
                        div()
                            .max_w(px(180.))
                            .truncate()
                            .text_color(theme.foreground.opacity(0.82))
                            .child(label),
                    )
                    .when(has_effort, |el| {
                        el.child(
                            h_flex()
                                .gap(px(6.))
                                .child(crate::composer::look::effort_bars(effort, cx))
                                .child(
                                    div()
                                        .text_color(theme.muted_foreground)
                                        .child(effort_name(effort).shown().into_owned()),
                                ),
                        )
                    }),
            )
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |mut menu, window, cx| {
                for (a, models) in &agents {
                    let (me, a2, models) = (me.clone(), a.clone(), models.clone());
                    let on = *a == now_agent;
                    let now_model = now_model.clone();
                    menu = menu.submenu(a.display_name(), window, cx, move |mut sub, _, _| {
                        let (me1, a1) = (me.clone(), a2.clone());
                        sub = sub.item(
                            PopupMenuItem::new(t!("bot-default-model"))
                                .checked(on && now_model.is_none())
                                .on_click(move |_, _, cx| {
                                    let _ = me1.update(cx, |this, cx| {
                                        this.set_prefs(Some(a1.clone()), None, Some(effort), cx)
                                    });
                                }),
                        );
                        for (id, name) in &models {
                            let (me, a3, id2) = (me.clone(), a2.clone(), id.clone());
                            sub = sub.item(
                                PopupMenuItem::new(name.clone())
                                    .checked(on && now_model.as_deref() == Some(id.as_str()))
                                    .on_click(move |_, _, cx| {
                                        let _ = me.update(cx, |this, cx| {
                                            this.set_prefs(
                                                Some(a3.clone()),
                                                Some(id2.clone()),
                                                Some(effort),
                                                cx,
                                            )
                                        });
                                    }),
                            );
                        }
                        sub
                    });
                }
                if has_effort {
                    menu = menu.separator().label(t!("composer-model-effort"));
                    for e in &efforts {
                        let (me, e2, a2, m2) =
                            (me.clone(), *e, now_agent.clone(), now_model.clone());
                        menu = menu.item(
                            PopupMenuItem::new(effort_name(*e).shown().into_owned())
                                .checked(*e == effort)
                                .on_click(move |_, _, cx| {
                                    let _ = me.update(cx, |this, cx| {
                                        this.set_prefs(Some(a2.clone()), m2.clone(), Some(e2), cx)
                                    });
                                }),
                        );
                    }
                }
                menu
            })
            .into_any_element()
    }

    // ---------- drawing: side by side ----------

    fn board(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let bots = self.board_bots(cx);
        // Each column's composer, made the first time it shows.
        for b in &bots {
            if !self.columns.contains_key(&b.id) {
                let state = cx.new(|cx| InputState::new(window, cx));
                let id = b.id.clone();
                self._subs.push(cx.subscribe_in(
                    &state,
                    window,
                    move |this, _, e: &InputEvent, window, cx| {
                        if matches!(e, InputEvent::PressEnter { .. }) {
                            this.send_column(&id, window, cx);
                        }
                    },
                ));
                self.columns.insert(b.id.clone(), state);
            }
            if let Some(input) = self.columns.get(&b.id) {
                ui::keep_placeholder(input, t!("bot-ask-bot", bot = &b.name), window, cx);
            }
        }
        let theme = cx.theme().clone();
        let needing = self.workspace.read(cx).threads_calling();
        let mut columns: Vec<AnyElement> = vec![];
        for (i, bot) in bots.iter().enumerate() {
            let status = self.workspace.read(cx).bot_status(bot, &needing);
            let mood = portrait::mood(bot, status, self.workspace.read(cx));
            let messages: Vec<AnyElement> = (self.messages(bot, None, true, cx).into_iter())
                .map(|(_, row)| row)
                .collect();
            let empty = messages.is_empty();
            let input = self.columns.get(&bot.id).cloned();
            let nothing = (input.as_ref()).is_none_or(|i| i.read(cx).value().trim().is_empty());
            let (pick, send) = (bot.id.clone(), bot.id.clone());
            let paused = bot.paused && bot.platform != Platform::Trek;
            columns.push(
                v_flex()
                    .id(("bot-column", i))
                    .test_support()
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w(px(200.))
                    .overflow_hidden()
                    .h_full()
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.07))
                    .bg(theme.background)
                    .child(
                        h_flex()
                            .id(("bot-column-head", i))
                            .test_support()
                            .flex_none()
                            .px(px(12.))
                            .py(px(8.))
                            .gap(px(8.))
                            .cursor_pointer()
                            .border_b_1()
                            .border_color(theme.foreground.opacity(0.05))
                            .child(portrait(&bot.avatar(), 34., mood, 0))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(text::BODY))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(bot.name.clone()),
                                    )
                                    // A column has room for one of them whole.
                                    .child(match status.said() {
                                        true => h_flex()
                                            .child(state_chip(bot, status, mood, cx))
                                            .into_any_element(),
                                        false => div()
                                            .truncate()
                                            .text_size(to_rems(text::META))
                                            .text_color(theme.muted_foreground)
                                            .child(bot.role())
                                            .into_any_element(),
                                    }),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.board = false;
                                this.pick(pick.clone(), cx);
                            })),
                    )
                    .child(
                        v_flex()
                            .id(("bot-column-messages", i))
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(12.))
                            .py(px(8.))
                            .gap(px(8.))
                            .when(empty, |el| {
                                el.child(
                                    div()
                                        .pt(px(24.))
                                        .text_center()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(t!("bot-hello-other", bot = &bot.name)),
                                )
                            })
                            // Few of them stand by the line to write on, as in the chat itself.
                            .when(!empty, |el| el.child(div().mt_auto()))
                            .children(messages),
                    )
                    .child(
                        h_flex()
                            .flex_none()
                            .m(px(8.))
                            .pl(px(4.))
                            .gap(px(4.))
                            .rounded(px(crate::fluent::surface(radius::CARD)))
                            .border_1()
                            .border_color(crate::composer::look::ring(cx))
                            .bg(crate::composer::look::card_fill(cx))
                            .shadow(crate::composer::look::card_shadow(cx))
                            .children(input.map(|s| {
                                div().flex_1().min_w_0().overflow_hidden().child(
                                    Input::new(&s).appearance(false).small().disabled(paused),
                                )
                            }))
                            .child(
                                Button::new(("bot-column-send", i))
                                    .small()
                                    .map(|b| ui::send_button(b, nothing, cx))
                                    .icon(Icon::new(gpui_kit::component::IconName::ArrowUp))
                                    .accessibility_label(t!("bot-send-to", bot = &bot.name))
                                    .tooltip(t!("bot-send-to", bot = &bot.name))
                                    .disabled(paused)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.send_column(&send, window, cx)
                                    })),
                            ),
                    )
                    .into_any_element(),
            );
        }
        v_flex()
            .id("bots-board")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.foreground.opacity(0.02))
            .child(
                h_flex()
                    .flex_none()
                    .h(px(44.))
                    .px(px(12.))
                    .gap(px(8.))
                    .child(
                        ui::icon_button(
                            "bot-board",
                            crate::assets::Lucide::Columns2,
                            t!("bot-board-back"),
                        )
                        .selected(true)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.board = false;
                            cx.notify();
                        })),
                    )
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("bot-board")),
                    )
                    .when(!self.narrow(), |el| {
                        el.child(
                            div()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(t!("bot-board-note")),
                        )
                    }),
            )
            .child(
                h_flex()
                    .id("bots-board-columns")
                    .flex_1()
                    .min_h_0()
                    .overflow_x_scroll()
                    .px(px(12.))
                    .pb(px(12.))
                    .gap(px(12.))
                    .children(columns),
            )
            .into_any_element()
    }

    // ---------- drawing: settings ----------

    /// A Grok Bot routine's Replies: where its answers come back through, and what to paste into
    /// the routine so it sends them (docs/bot-replies.md).
    fn replies_section(&self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use trek_core::bots::reply;
        let theme = cx.theme().clone();
        let mut out = vec![section(t!("bot-replies"), cx)];
        let id = bot.id.clone();
        match &bot.replies {
            Some(relay) => out.push(
                div()
                    .id("bot-replies")
                    .test_support()
                    .child(control_row(
                        t!("bot-replies-on"),
                        t!("bot-replies-on-note", relay = reply::host(relay)),
                        Button::new("bot-replies-off")
                            .small()
                            .outline()
                            .label(t!("bot-muse-turn-off"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.bot_replies_off(&id, cx));
                            }))
                            .into_any_element(),
                        cx,
                    ))
                    .into_any_element(),
            ),
            None => {
                out.push(caption(t!("bot-replies-why"), cx));
                out.push(field_row(
                    t!("bot-relay"),
                    div()
                        .id("bot-replies-relay")
                        .test_support()
                        .child(self.fields.relay.view(t!("bot-relay")))
                        .into_any_element(),
                    cx,
                ));
                out.push(caption(t!("bot-relay-note"), cx));
                // The error wraps beside the button: a long one (the relay's address it wants)
                // stays inside the sheet, however narrow.
                out.push(
                    h_flex()
                        .w_full()
                        .items_start()
                        .gap(px(8.))
                        .child(
                            Button::new("bot-replies-on")
                                .small()
                                .primary()
                                .label(t!("bot-replies-turn-on"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let relay = this.fields.relay.value(cx);
                                    let result = this
                                        .workspace
                                        .update(cx, |ws, cx| ws.bot_replies_on(&id, &relay, cx));
                                    this.replies_error = result.err();
                                    cx.notify();
                                })),
                        )
                        .children(self.replies_error.clone().map(|e| {
                            div()
                                .id("bot-replies-error")
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .pt(px(2.))
                                .text_size(px(text::LABEL))
                                .text_color(crate::palette::failed(cx))
                                .child(e.shown().into_owned())
                        }))
                        .into_any_element(),
                );
            }
        }
        let how = reply::instructions();
        let copy = how.clone();
        out.push(
            h_flex()
                .w_full()
                .flex_none()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(t!("bot-replies-paste")),
                )
                .child(
                    Button::new("bot-replies-copy")
                        .small()
                        .outline()
                        .label(t!("connections-copy"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy.clone()))
                        }),
                )
                .into_any_element(),
        );
        // All of it, growing with its text (the sheet scrolls): a box of its own that scrolled
        // inside the sheet cut its last lines off with nothing saying there was more.
        out.push(
            div()
                .id("bot-replies-instructions")
                .test_support()
                .flex_none()
                .w_full()
                .p(px(12.))
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .bg(theme.foreground.opacity(0.04))
                .text_size(to_rems(text::META))
                .font_family(theme.mono_font_family.clone())
                .child(how)
                .into_any_element(),
        );
        out
    }

    fn settings_sheet(&mut self, bot: &Bot, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let caps = bot.platform.capabilities();
        let trek = bot.platform == Platform::Trek;
        let (conflict, busy, entries) = {
            let ws = self.workspace.read(cx);
            (
                ws.bots.conflicts.get(&bot.id).copied(),
                ws.bots.busy.contains(&bot.id),
                ws.bots
                    .log(&bot.id)
                    .map(|l| l.recent_activity(activity::MOST))
                    .unwrap_or_default(),
            )
        };
        let mut body: Vec<AnyElement> = vec![];
        // Who it is: its picture, name and role.
        let picker = self.avatar_picker(Some(bot.id.clone()), &bot.avatar(), cx);
        body.push(
            v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .gap(px(12.))
                        .child(portrait(&bot.avatar(), 88., Mood::Idle, 0))
                        .child(
                            v_flex()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(px(text::HEADING))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(bot.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(match bot.platform {
                                            Platform::Trek => t!("bot-of-trek"),
                                            Platform::Muse => bot.role(),
                                            p => t!("bot-on-platform", platform = p.label()),
                                        }),
                                ),
                        ),
                )
                .child(picker)
                .into_any_element(),
        );
        if caps.edit_name.yes() {
            body.push(field_row(
                t!("managers-key-name"),
                self.fields.name.view(t!("managers-key-name")),
                cx,
            ));
        }
        if trek {
            body.push(field_row(
                t!("bot-role"),
                self.fields.role.view(t!("bot-role")),
                cx,
            ));
        }
        if caps.edit_instructions.yes() {
            body.push(field_row(
                if trek {
                    t!("bot-instructions")
                } else {
                    t!("context-instructions")
                },
                self.fields.instructions.view(t!("context-instructions")),
                cx,
            ));
        }
        if caps.edit_model.yes() && !trek {
            body.push(field_row(
                t!("settings-general-model"),
                self.fields.model.view(t!("settings-general-model")),
                cx,
            ));
        }
        if caps.edit_profile.yes() {
            body.push(field_row(
                t!("bot-description"),
                self.fields.description.view(t!("bot-description")),
                cx,
            ));
            body.push(field_row(
                t!("bot-short"),
                self.fields.short.view(t!("bot-short")),
                cx,
            ));
            body.push(field_row(
                t!("palette-commands"),
                self.fields.commands.view(t!("palette-commands")),
                cx,
            ));
        }
        if let Some(project) = bot
            .trek
            .as_ref()
            .and_then(|t| t.project.as_ref().filter(|_| t.worktree))
        {
            body.push(field_row(
                t!("bot-works-in"),
                div()
                    .id("bot-project")
                    .test_support()
                    .text_size(px(text::BODY))
                    .child(trek_core::paths::tildify(project))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(t) = &bot.trek {
            let next = t
                .schedule
                .and_then(|s| s.next_ms(t.last_run.unwrap_or(bot.created)));
            let when = match (t.schedule, next, bot.paused) {
                (None, _, _) => t!("bot-schedule-none"),
                (Some(_), _, true) => t!("bot-schedule-paused"),
                (Some(_), Some(n), false) => t!("bot-schedule-next", when = next_words(n)),
                (Some(s), None, false) => s.said().shown().into_owned(),
            };
            body.push(section(t!("bot-schedule"), cx));
            let away = self.runs_on_away(bot, cx);
            if away.is_empty() {
                body.push(field_row(
                    t!("bot-digest-when"),
                    self.fields.schedule.view(t!("bot-schedule")),
                    cx,
                ));
                body.push(caption(when, cx));
                body.extend(self.runs_on_here(bot, cx));
            } else {
                body.extend(away);
            }
            body.push(field_row(
                t!("bot-routine-each-time"),
                self.fields.routine.view(t!("bot-routine")),
                cx,
            ));
        }
        let fixed = self.workspace.read(cx).schedule_fixed(&bot.id);
        let editable = fixed.is_none()
            && [
                caps.edit_name,
                caps.edit_instructions,
                caps.edit_model,
                caps.edit_profile,
            ]
            .iter()
            .any(|c| c.yes());
        let remote = matches!(
            bot.platform,
            Platform::Telegram | Platform::Manus | Platform::MausBot
        );
        let rid = bot.id.clone();
        body.extend(fixed.clone().map(|why| {
            div()
                .id("bot-fixed")
                .test_support()
                .child(caption(why.shown().into_owned(), cx))
                .into_any_element()
        }));
        body.push(
            h_flex()
                .w_full()
                .items_start()
                .gap(px(8.))
                .when(editable, |el| {
                    el.child(
                        Button::new("bot-save")
                            .small()
                            .primary()
                            .label(if remote {
                                t!("bot-save-to", platform = bot.platform.label())
                            } else {
                                t!("connections-save")
                            })
                            .loading(self.saving)
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    )
                })
                .when(remote, |el| {
                    el.child(
                        Button::new("bot-reload")
                            .small()
                            .outline()
                            .label(t!("bot-read-from", platform = bot.platform.label()))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.filled_for = None;
                                this.workspace
                                    .update(cx, |ws, cx| ws.bot_refresh_config(&rid, cx));
                            })),
                    )
                })
                .when_some(self.note.clone(), |el, (n, bad)| {
                    el.child(
                        div()
                            .id("bot-config-note")
                            .test_support()
                            .flex_1()
                            .min_w_0()
                            .pt(px(2.))
                            .text_size(px(text::LABEL))
                            .text_color(if bad {
                                crate::palette::failed(cx)
                            } else {
                                theme.muted_foreground
                            })
                            .child(n.shown().into_owned()),
                    )
                })
                .into_any_element(),
        );
        if bot.link.is_some() {
            let chat_app = self.chat_app_section(bot, cx);
            body.extend(chat_app);
        }
        if bot.platform == Platform::GrokBot {
            let replies = self.replies_section(bot, cx);
            body.extend(replies);
        }
        if bot.platform == Platform::Muse {
            let control = self.muse_control_section(bot, cx);
            body.extend(control);
        }
        // Controls.
        if trek {
            // What it may do went along with its schedule; one from another computer is this
            // one's to limit.
            let from = matches!(
                self.workspace.read(cx).runs_on(&bot.id),
                RunsOn::From { .. }
            );
            if fixed.is_none() || from {
                let access = self.access_section(bot, cx);
                body.extend(access);
            }
            if fixed.is_none() {
                let events = self.events_section(bot, cx);
                body.extend(events);
            }
            let memory = self.memory_section(bot, cx);
            body.extend(memory);
            let reached = self.reached_section(bot, cx);
            body.extend(reached);
        }
        body.push(section(t!("bot-controls"), cx));
        if let Some(t) = &bot.trek {
            let lead_id = bot.id.clone();
            body.push(control_row(
                t!("bot-lead"),
                t!("bot-lead-note"),
                Switch::new("bot-lead")
                    .checked(t.lead)
                    .small()
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        let on = *on;
                        this.workspace
                            .update(cx, |ws, cx| ws.bot_mark_lead(&lead_id, on, cx));
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if caps.run_now.yes() {
            body.push(control_row(
                t!("bot-run-now"),
                if bot.platform == Platform::GrokBot && bot.replies.is_some() {
                    t!("bot-run-now-replies")
                } else if bot.platform == Platform::GrokBot {
                    t!("bot-run-now-grok")
                } else {
                    t!("bot-run-now-trek")
                },
                Button::new("bot-run-now")
                    .small()
                    .outline()
                    .icon(Icon::new(crate::assets::Lucide::Play))
                    .label(t!("bot-run-now"))
                    .loading(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.control(Control::RunNow, cx)))
                    .into_any_element(),
                cx,
            ));
        }
        if let Some(webhook) = conflict {
            body.push(control_row(
                t!("bot-take-over"),
                if webhook {
                    t!("bot-take-over-webhook")
                } else {
                    t!("bot-take-over-other")
                },
                Button::new("bot-take-over")
                    .small()
                    .outline()
                    .label(t!("bot-take-over"))
                    .on_click(cx.listener(|this, _, _, cx| this.control(Control::TakeOver, cx)))
                    .into_any_element(),
                cx,
            ));
        }
        if caps.pause.yes() {
            body.push(control_row(
                if bot.paused {
                    t!("sidebar-paused")
                } else {
                    t!("bot-pause")
                },
                bot.platform.pause_means().shown().into_owned(),
                Button::new("bot-pause")
                    .small()
                    .outline()
                    .icon(Icon::new(if bot.paused {
                        crate::assets::Lucide::Play
                    } else {
                        crate::assets::Lucide::Pause
                    }))
                    .label(if bot.paused {
                        t!("sidebar-resume")
                    } else {
                        t!("bot-pause")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        let paused = this.selected(cx).is_some_and(|b| b.paused);
                        this.control(
                            if paused {
                                Control::Resume
                            } else {
                                Control::Pause
                            },
                            cx,
                        )
                    }))
                    .into_any_element(),
                cx,
            ));
        }
        if bot.platform == Platform::GrokBot {
            let link = trek_core::bots::grok_bot::deep_link(bot.remote_id.as_deref(), "");
            body.push(control_row(
                t!("bot-open-grok"),
                t!("bot-open-grok-note"),
                Button::new("bot-open-grok")
                    .small()
                    .outline()
                    .label(t!("settings-open"))
                    .on_click(move |_, _, cx| cx.open_url(&link))
                    .into_any_element(),
                cx,
            ));
        }
        let id = bot.id.clone();
        let told = self.workspace.read(cx).schedule_remove_note(&id);
        body.push(control_row(
            t!("settings-remove"),
            if let Some(told) = told {
                t!("bot-remove-told", what = told.shown())
            } else if trek {
                t!("bot-remove-trek")
            } else if bot.platform == Platform::Muse {
                t!("bot-remove-muse")
            } else {
                t!("bot-remove-other")
            },
            {
                let asking = self.confirm_remove.as_deref() == Some(bot.id.as_str());
                Button::new("bot-remove")
                    .small()
                    .outline()
                    .destructive()
                    .when(asking, |b| b.danger())
                    .label(if asking {
                        t!("bot-remove-sure")
                    } else {
                        t!("settings-remove")
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // Asked once: the second press removes it.
                        if this.confirm_remove.as_deref() != Some(id.as_str()) {
                            this.confirm_remove = Some(id.clone());
                            cx.notify();
                            return;
                        }
                        this.confirm_remove = None;
                        this.filled_for = None;
                        this.settings = false;
                        this.workspace.update(cx, |ws, cx| ws.bot_remove(&id, cx));
                    }))
                    .into_any_element()
            },
            cx,
        ));
        // What it did.
        body.extend(self.activity(&entries, cx));
        div()
            .id("bot-settings-layer")
            .absolute()
            .inset_0()
            // Muse's page stays in use beside its settings.
            .when(bot.platform != Platform::Muse, |el| {
                el.child(
                    div()
                        .id("bot-settings-scrim")
                        .absolute()
                        .inset_0()
                        .bg(black().opacity(0.18))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings = false;
                            cx.notify();
                        })),
                )
            })
            .child(
                v_flex()
                    .id("bot-settings")
                    .test_support()
                    .occlude()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(self.settings_width(bot))
                    .max_w_full()
                    .bg(theme.background)
                    .border_l_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .shadow_lg()
                    .child(
                        h_flex()
                            .flex_none()
                            .h(px(48.))
                            .px(px(16.))
                            .border_b_1()
                            .border_color(theme.foreground.opacity(0.06))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(text::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t!("settings-title")),
                            )
                            .child(
                                ui::icon_button(
                                    "bot-settings-close",
                                    crate::assets::Lucide::X,
                                    t!("palette-close"),
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.settings = false;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        v_flex()
                            .id("bot-settings-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(16.))
                            .py(px(16.))
                            .gap(px(12.))
                            .children(body),
                    ),
            )
            .into_any_element()
    }

    /// Trek's characters to pick from, and a picture of your own. `id`: the bot it's for (none:
    /// the one being hired).
    fn avatar_picker(
        &self,
        id: Option<String>,
        now: &Avatar,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let narrow = self.narrow();
        let mut row = h_flex()
            .id("bot-avatars")
            .test_support()
            .gap(px(if narrow { 0. } else { 2. }))
            .justify_between();
        // Another character keeps the outfit of the one before: dressed, or plain.
        let (current, dressed) = match now {
            Avatar::Pal(n) => {
                let (n, dressed) = Avatar::look(*n);
                (Some(n), dressed)
            }
            Avatar::Image(_) => (None, true),
        };
        let ring = |on: bool| {
            if on {
                theme.foreground
            } else {
                transparent_black()
            }
        };
        for n in 1..=PALS {
            let choice = Avatar::dress(n, dressed);
            let id = id.clone();
            row = row.child(
                div()
                    .id(("bot-avatar", n as usize))
                    .test_support()
                    .role(Role::Button)
                    .aria_label(cast::CAST[n as usize - 1].name().shown().into_owned())
                    .p(px(2.))
                    .rounded(px(crate::fluent::control(radius::CONTROL)))
                    .cursor_pointer()
                    .border_1()
                    .border_color(ring(current == Some(n)))
                    .hover(|s| s.bg(theme.foreground.opacity(0.05)))
                    .child(portrait(
                        &choice,
                        if narrow { 30. } else { 38. },
                        Mood::Idle,
                        0,
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_avatar(id.as_deref(), choice.clone(), cx)
                    })),
            );
        }
        let mut below = h_flex().gap(px(6.)).flex_wrap();
        if let Some(n) = current {
            let who = &cast::CAST[n as usize - 1];
            let wears = who.wears().shown().into_owned();
            for (i, (label, on)) in [(t!("bot-wears-plain"), false), (wears, true)]
                .into_iter()
                .enumerate()
            {
                let id = id.clone();
                let choice = Avatar::dress(n, on);
                below = below.child(
                    h_flex()
                        .id(("bot-outfit", i))
                        .test_support()
                        .role(Role::Button)
                        .aria_label(label.clone())
                        .pl(px(6.))
                        .pr(px(12.))
                        .py(px(4.))
                        .gap(px(6.))
                        .rounded(px(crate::fluent::control(radius::CONTROL)))
                        .cursor_pointer()
                        .border_1()
                        .border_color(ring(on == dressed))
                        .hover(|s| s.bg(theme.foreground.opacity(0.05)))
                        .child(avatar_of(&choice, 30.))
                        .child(div().text_size(px(text::LABEL)).child(label))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_avatar(id.as_deref(), choice.clone(), cx)
                        })),
                );
            }
        }
        let target = id.clone();
        let old = now.clone();
        below = below
            .child(
                Button::new("bot-shuffle")
                    .small()
                    .ghost()
                    .label(t!("bot-shuffle"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let start = uuid::Uuid::new_v4().as_bytes()[0];
                        let bots = &this.workspace.read(cx).bots.bots;
                        let looks: Vec<Avatar> = (0..2 * PALS)
                            .map(|i| (start % (2 * PALS) + i) % (2 * PALS))
                            .map(|v| Avatar::dress(v % PALS + 1, v < PALS))
                            .filter(|a| *a != old)
                            .collect();
                        // One no other bot has, while there is one.
                        let choice = looks
                            .iter()
                            .find(|a| !bots.iter().any(|b| b.avatar() == **a))
                            .unwrap_or(&looks[0])
                            .clone();
                        this.set_avatar(target.as_deref(), choice, cx)
                    })),
            )
            .child(
                Button::new("bot-avatar-image")
                    .small()
                    .ghost()
                    .selected(matches!(now, Avatar::Image(_)))
                    .icon(Icon::new(crate::assets::Lucide::ImagePlus))
                    .label(t!("bot-picture-yours"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick_picture(id.clone(), window, cx)
                    })),
            );
        v_flex()
            .gap(px(8.))
            .child(row)
            .child(below)
            .into_any_element()
    }

    // ---------- drawing: hire, connect, empty ----------

    /// What the role picked needs to be given, and what it starts on.
    fn hire_uses(&self, role: &'static Job, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let Some(access) = self.hiring.as_ref().map(|h| h.access.clone()) else {
            return vec![];
        };
        let ws = self.workspace.read(cx);
        // Each one's name in its session, what the owner sees, and a line about it.
        let offered: Vec<(String, String, String)> = match role.uses {
            Uses::Nothing | Uses::Project => return vec![],
            Uses::Career => (trek_core::desk::SERVERS.into_iter())
                .filter(|s| *s != trek_core::desk::PROFILE || ws.github_ready())
                .map(|s| {
                    (
                        s.to_string(),
                        trek_core::bots::access::shown_name(s).shown().into_owned(),
                        desk::what(s),
                    )
                })
                .collect(),
            Uses::Mail => (ws.bot_connections_offered().into_iter())
                .filter(|o| (o.kind).is_some_and(|(id, _)| id == trek_core::desk::mail::KIND))
                .map(|o| {
                    let account =
                        (o.account.clone()).unwrap_or_else(|| o.shown.shown().into_owned());
                    (o.name, account, t!("bot-connection-mail"))
                })
                .collect(),
        };
        let mail = role.uses == Uses::Mail;
        let mut out: Vec<AnyElement> = vec![];
        if offered.is_empty() {
            out.push(
                h_flex()
                    .id("hire-no-mail")
                    .test_support()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(caption(t!("bot-mail-none"), cx))
                    .child(
                        Button::new("hire-add-mail")
                            .xsmall()
                            .outline()
                            .label(t!("bot-mail-add"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.navigate(Route::Settings(SettingsPage::Connections), cx)
                                })
                            })),
                    )
                    .into_any_element(),
            );
        } else {
            let all: Vec<String> = offered.iter().map(|(name, ..)| name.clone()).collect();
            let rows: Vec<AnyElement> = (offered.into_iter().enumerate())
                .map(|(i, (name, title, note))| {
                    let on = access.has(ws.conn(&name));
                    let others = all.clone();
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .when(i > 0, |el| {
                            el.border_t_1().border_color(theme.foreground.opacity(0.06))
                        })
                        .child(control_row(
                            title,
                            note,
                            Switch::new(("hire-use", i))
                                .checked(on)
                                .small()
                                .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                    if let Some(h) = this.hiring.as_mut() {
                                        // One inbox is watched, so it's clear which.
                                        for other in others.iter().filter(|_| mail && *on) {
                                            h.access.set(other, false);
                                        }
                                        h.access.set(&name, *on);
                                        h.error = None;
                                    }
                                    cx.notify();
                                }))
                                .into_any_element(),
                            cx,
                        ))
                        .into_any_element()
                })
                .collect();
            out.push(
                v_flex()
                    .id("hire-uses")
                    .test_support()
                    .rounded(px(crate::fluent::surface(radius::CARD)))
                    .border_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .children(rows)
                    .into_any_element(),
            );
        }
        let mut all = vec![field_row(
            if mail {
                t!("bot-mail-inbox")
            } else {
                t!("bot-can-use")
            },
            v_flex().w_full().children(out).into_any_element(),
            cx,
        )];
        if mail {
            all.push(field_row(
                t!("bot-starts-on-mail"),
                v_flex()
                    .id("hire-names")
                    .test_support()
                    .w_full()
                    .gap(px(8.))
                    .children(self.event_name_rows(cx))
                    .into_any_element(),
                cx,
            ));
        }
        all
    }

    fn hire_view(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(hiring) = self.hiring.as_ref() else {
            return div().into_any_element();
        };
        let Some(role) = hiring.role else {
            return div().into_any_element();
        };
        let now = hiring.avatar.clone();
        let agent = hiring.agent.clone();
        let schedule = hiring.schedule;
        let folder = hiring.folder.clone();
        let error = hiring.error.clone();
        let mut body: Vec<AnyElement> = vec![];
        // Under the form, always in sight: Make, and what keeps it from being made.
        let mut foot: Vec<AnyElement> = vec![];
        let narrow = self.narrow();
        body.push(
            h_flex()
                .gap(px(8.))
                .children(self.list_button(cx))
                .child(
                    div()
                        .text_size(px(text::DISPLAY_S))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(match role.is_own() {
                            true => t!("bot-new"),
                            false => role.title().shown().into_owned(),
                        }),
                )
                .child(div().flex_1())
                .child(
                    Button::new("hire-roles-all")
                        .small()
                        .ghost()
                        .label(t!("bot-pick-kind"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(h) = this.hiring.as_mut() {
                                h.before = h.role.take();
                                h.preview = false;
                                h.error = None;
                                this.kinds.reveal_next(h.kind.key);
                            }
                            this.kinds.focus.focus(window, cx);
                            cx.notify();
                        })),
                )
                .into_any_element(),
        );
        body.push(caption(role.blurb().shown().into_owned(), cx));
        let upkeep = role.uses == Uses::Project;
        let picker = self.avatar_picker(None, &now, cx);
        body.push(
            h_flex()
                .when(narrow, |el| el.flex_wrap())
                .items_center()
                .gap(px(16.))
                .py(px(6.))
                .child(portrait(&now, 112., Mood::Idle, 0))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .when(narrow, |el| el.min_w_full())
                        .gap(px(8.))
                        .child(field_row(
                            t!("managers-key-name"),
                            self.fields.name.view(t!("managers-key-name")),
                            cx,
                        ))
                        .child(picker),
                )
                .into_any_element(),
        );
        // What there is to decide comes before the words, which are long.
        if upkeep {
            body.extend(self.hire_upkeep(cx));
        }
        body.push(field_row(
            t!("bot-role"),
            self.fields.role.view(t!("bot-role")),
            cx,
        ));
        body.push(field_row(
            t!("bot-instructions"),
            self.fields.instructions.view(t!("bot-instructions")),
            cx,
        ));
        if let Some(folder) = folder.as_ref().filter(|_| !upkeep) {
            body.push(field_row(
                t!("bot-works-in"),
                div()
                    .id("hire-folder")
                    .test_support()
                    .text_size(px(text::BODY))
                    .child(t!(
                        "bot-study-folder",
                        folder = folder
                            .strip_prefix(trek_core::paths::home())
                            .map_or_else(|_| folder.clone(), |r| std::path::Path::new("~").join(r))
                            .display()
                            .to_string()
                    ))
                    .into_any_element(),
                cx,
            ));
        }
        body.extend(self.hire_uses(role, cx));
        let (ready, label) = {
            let ws = self.workspace.read(cx);
            (
                ws.bot_agents(),
                agent.as_ref().map(|a| a.display_name()).unwrap_or_else(|| {
                    t!(
                        "bot-agent-default",
                        agent = ws.draft_prefs.agent.display_name()
                    )
                }),
            )
        };
        let me = cx.entity().downgrade();
        body.push(field_row(
            t!("tool-agent"),
            h_flex()
                .child(
                    Button::new("hire-agent")
                        .small()
                        .outline()
                        .label(label)
                        .dropdown_menu(move |mut menu, _, _| {
                            for a in &ready {
                                let (me, a2) = (me.clone(), a.clone());
                                menu = menu.item(PopupMenuItem::new(a.display_name()).on_click(
                                    move |_, _, cx| {
                                        let _ = me.update(cx, |this, cx| {
                                            if let Some(h) = this.hiring.as_mut() {
                                                h.agent = Some(a2.clone());
                                            }
                                            cx.notify();
                                        });
                                    },
                                ));
                            }
                            menu
                        }),
                )
                .into_any_element(),
            cx,
        ));
        if schedule {
            if !upkeep {
                body.push(field_row(
                    t!("bot-routine-when"),
                    self.fields.schedule.view(t!("bot-schedule")),
                    cx,
                ));
            }
            body.push(field_row(
                t!("bot-routine-each-time"),
                self.fields.routine.view(t!("bot-routine")),
                cx,
            ));
        }
        let name = self.fields.name.value(cx);
        let name = if name.trim().is_empty() {
            self.free_name(role, cx).to_string()
        } else {
            name.trim().to_string()
        };
        // Where its fields come.
        if !schedule {
            body.push(
                h_flex()
                    .child(
                        Button::new("hire-schedule")
                            .ghost()
                            .small()
                            .icon(Icon::new(crate::assets::Lucide::CalendarClock))
                            .label(t!("bot-make-scheduled"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(h) = this.hiring.as_mut() {
                                    h.schedule = true;
                                }
                                cx.notify();
                            })),
                    )
                    .into_any_element(),
            );
        }
        foot.push(
            h_flex()
                .child(
                    Button::new("hire-go")
                        .small()
                        .primary()
                        .label(t!("bot-make", bot = name))
                        .on_click(cx.listener(|this, _, window, cx| this.hire(window, cx))),
                )
                .into_any_element(),
        );
        if let Some(e) = error {
            foot.insert(
                0,
                div()
                    .id("add-error")
                    .test_support()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(e.shown().into_owned())
                    .into_any_element(),
            );
        }
        body.push(
            div()
                .mt(px(12.))
                .pt(px(12.))
                .border_t_1()
                .border_color(theme.foreground.opacity(0.06))
                .child(self.have_a_bot(window, cx))
                .into_any_element(),
        );
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .child(
                v_flex()
                    .id("bots-hire")
                    .test_support()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .items_center()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(px(640.))
                            .px(self.form_margin())
                            .py(px(24.))
                            .gap(px(12.))
                            .children(body),
                    ),
            )
            .when(!foot.is_empty(), |el| {
                el.child(
                    v_flex()
                        .flex_none()
                        .w_full()
                        .items_center()
                        .border_t_1()
                        .border_color(theme.foreground.opacity(0.06))
                        .child(
                            v_flex()
                                .w_full()
                                .max_w(px(640.))
                                .px(self.form_margin())
                                .py(px(12.))
                                .gap(px(8.))
                                .children(foot),
                        ),
                )
            })
            .into_any_element()
    }

    /// Connect › MausBot before its bots are listed: Connect, then the code MausBot shows beside
    /// Allow while Trek waits for it.
    fn mausbot_sign_in_view(&self, adding: &Adding, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if adding.session.is_some() {
            return div().into_any_element();
        }
        let Some(sign_in) = &adding.signing else {
            let mut note = h_flex().flex_wrap().gap_x(px(8.)).child(
                div()
                    .max_w_full()
                    .child(caption(t!("bot-mausbot-kept"), cx)),
            );
            if let Some(url) = Platform::MausBot.credential_page() {
                note = note.child(ui::web_link(
                    "add-credential-page",
                    t!("bot-mausbot-get"),
                    url.to_string(),
                    cx,
                ));
            }
            return v_flex()
                .gap(px(12.))
                .child(note)
                .child(
                    h_flex().child(
                        Button::new("add-check")
                            .small()
                            .outline()
                            .label(t!("bot-mausbot-connect"))
                            .loading(adding.checking)
                            .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                    ),
                )
                .into_any_element();
        };
        v_flex()
            .id("add-mausbot-allow")
            .test_support()
            .gap(px(6.))
            .p(px(16.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.foreground.opacity(0.09))
            .child(
                div()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("bot-mausbot-allow")),
            )
            .child(caption(t!("bot-mausbot-code"), cx))
            .child(
                div()
                    .id("add-mausbot-code")
                    .test_support()
                    .pt(px(2.))
                    .font_family(theme.mono_font_family.clone())
                    .text_size(px(text::HEADING))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(sign_in.code.clone()),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(Spinner::new().xsmall().color(crate::palette::working(cx)))
                    .child(caption(t!("bot-mausbot-waiting"), cx)),
            )
            .into_any_element()
    }

    fn connect_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(adding) = self.adding.as_ref() else {
            return div().into_any_element();
        };
        let mut body: Vec<AnyElement> = vec![];
        match adding.platform {
            None => {
                body.push(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            ui::icon_button(
                                "add-back",
                                gpui_kit::component::IconName::ChevronLeft,
                                t!("bot-back-to-new"),
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.start_hiring(window, cx)),
                            ),
                        )
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t!("bot-connect")),
                        )
                        .into_any_element(),
                );
                body.push(caption(t!("bot-connect-note"), cx));
                for p in Platform::ALL.into_iter().filter(|p| *p != Platform::Trek) {
                    body.push(
                        h_flex()
                            .id(SharedString::from(format!(
                                "add-platform-{}",
                                platform_key(p)
                            )))
                            .test_support()
                            .role(Role::Button)
                            .aria_label(t!(
                                "bot-role-line",
                                role = p.label(),
                                note = p.blurb().shown()
                            ))
                            .gap(px(12.))
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(crate::fluent::surface(radius::CARD)))
                            .border_1()
                            .border_color(theme.foreground.opacity(0.08))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.foreground.opacity(0.035)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(2.))
                                    .child(
                                        div()
                                            .text_size(px(text::BODY))
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(p.label()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(text::LABEL))
                                            .text_color(theme.muted_foreground)
                                            .child(p.blurb().shown().into_owned()),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if p == Platform::Muse {
                                    return this.add_muse(cx);
                                }
                                if let Some(a) = this.adding.as_mut() {
                                    a.platform = Some(p);
                                    a.error = None;
                                    a.account = None;
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                }
            }
            Some(p) => {
                body.push(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            ui::icon_button(
                                "add-back",
                                gpui_kit::component::IconName::ChevronLeft,
                                t!("bot-back-to-platforms"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(a) = this.adding.as_mut() {
                                    a.platform = None;
                                    a.account = None;
                                    a.error = None;
                                    a.checking = false;
                                    a.signing = None;
                                    a.session = None;
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            div()
                                .text_size(px(text::DISPLAY_S))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(t!("bot-connect-platform", platform = p.label())),
                        )
                        .into_any_element(),
                );
                body.push(caption(p.blurb().shown().into_owned(), cx));
                if p == Platform::MausBot {
                    body.push(self.mausbot_sign_in_view(adding, cx));
                } else {
                    if let Some(e) = p.endpoint() {
                        let e = e.shown().into_owned();
                        body.push(field_row(e.clone(), self.fields.endpoint.view(e), cx));
                    }
                    let label = p
                        .credential()
                        .map_or_else(|| t!("bot-credential-label"), |c| c.shown().into_owned());
                    body.push(field_row(label.clone(), self.fields.secret.view(label), cx));
                    let mut note = h_flex().flex_wrap().gap_x(px(8.)).child(
                        div()
                            .max_w_full()
                            .child(caption(t!("bot-credential-note"), cx)),
                    );
                    if let Some(url) = p.credential_page() {
                        note = note.child(ui::web_link(
                            "add-credential-page",
                            t!("bot-credential-page"),
                            url.to_string(),
                            cx,
                        ));
                    }
                    body.push(note.into_any_element());
                    body.push(
                        h_flex()
                            .child(
                                Button::new("add-check")
                                    .small()
                                    .outline()
                                    .label(match p {
                                        Platform::GrokBot | Platform::Telegram => t!("bot-check"),
                                        _ => t!("bot-check-list"),
                                    })
                                    .loading(adding.checking)
                                    .on_click(cx.listener(|this, _, _, cx| this.check(cx))),
                            )
                            .into_any_element(),
                    );
                }
                if let Some(account) = &adding.account {
                    body.push(
                        div()
                            .text_size(px(text::BODY))
                            .font_weight(FontWeight::MEDIUM)
                            .child(account.name.shown().into_owned())
                            .into_any_element(),
                    );
                    if let Some(n) = &account.note {
                        body.push(caption(n.shown().into_owned(), cx));
                    }
                    for (i, r) in account.bots.iter().enumerate() {
                        let on = adding.picked.get(i).copied().unwrap_or(false);
                        body.push(
                            ui::check_row(
                                SharedString::from(format!("add-pick-{i}")),
                                format!("{}  {}", r.name, r.detail),
                                on,
                                false,
                                cx,
                            )
                            .test_support()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(p) =
                                    this.adding.as_mut().and_then(|a| a.picked.get_mut(i))
                                {
                                    *p = !*p;
                                }
                                cx.notify();
                            }))
                            .into_any_element(),
                        );
                    }
                    // A MausBot bot is made in MausBot: with none, there's nothing to add.
                    let named = account.bots.is_empty() && p != Platform::MausBot;
                    if named {
                        body.push(field_row(
                            t!("managers-key-name"),
                            self.fields.name.view(t!("managers-key-name")),
                            cx,
                        ));
                        if p.capabilities().edit_model.yes() {
                            body.push(field_row(
                                t!("settings-general-model"),
                                self.fields.model.view(t!("settings-general-model")),
                                cx,
                            ));
                            if !account.models.is_empty() {
                                body.push(caption(
                                    t!("bot-models", models = short_list(&account.models, 8)),
                                    cx,
                                ));
                            }
                        }
                        if p == Platform::GrokBot {
                            body.push(field_row(
                                t!("bot-grok-id-label"),
                                self.fields.remote.view(t!("bot-grok-id")),
                                cx,
                            ));
                        }
                    }
                    let count = adding.picked.iter().filter(|p| **p).count();
                    if named || !account.bots.is_empty() {
                        body.push(
                            h_flex()
                                .child(
                                    Button::new("add-import")
                                        .small()
                                        .primary()
                                        .label(match account.bots.is_empty() {
                                            true => t!("bot-add"),
                                            false => t!("bot-add-count", count = count),
                                        })
                                        .disabled(!account.bots.is_empty() && count == 0)
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.import(window, cx)
                                        })),
                                )
                                .into_any_element(),
                        );
                    }
                }
                if let Some(e) = &adding.error {
                    body.push(
                        div()
                            .id("add-error")
                            .test_support()
                            .text_size(px(text::LABEL))
                            .text_color(crate::palette::failed(cx))
                            .child(e.shown().into_owned())
                            .into_any_element(),
                    );
                }
            }
        }
        v_flex()
            .id("bot-add-flow")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .items_center()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(640.))
                    .px(self.form_margin())
                    .py(px(24.))
                    .gap(px(8.))
                    .children(body),
            )
            .into_any_element()
    }

    /// No bots yet: the characters, and an invitation to hire one.
    fn empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        // The eight stand in a row above the invitation, alive (`scene`); the one a card under
        // the pointer is about stands up straight.
        let lineup = scene::Lineup {
            about: self.card_pal,
        };
        let side = if self.narrow() {
            self.form_margin()
        } else {
            px(40.)
        };
        // In the middle while there's room. Taller than its room (a short window, the cards in
        // one column, a large zoom) it scrolls from the row down to the buttons, rather than
        // lose both past its edges.
        let page = v_flex()
            .id("bots-empty")
            .test_support()
            .w_full()
            .min_h_full()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .px(side)
            .py(px(16.))
            .child(lineup)
            .child(
                div()
                    .text_size(px(text::DISPLAY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center()
                    .child(t!("bot-empty-title")),
            )
            .child(
                div()
                    .max_w(px(460.))
                    .text_center()
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!("bot-empty-note")),
            )
            .child(self.starters(cx))
            .child(
                h_flex()
                    .pt(px(2.))
                    .gap(px(8.))
                    .child(
                        // Ink, not ember: ember is only "needs you" and Send (docs/COLOUR.md).
                        Button::new("bots-empty-add")
                            .outline()
                            .label(t!("bot-all-kinds"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.start_hiring(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("bots-empty-connect")
                            .ghost()
                            .label(t!("bot-connect"))
                            .on_click(
                                cx.listener(|this, _, window, cx| {
                                    this.start_connecting(window, cx)
                                }),
                            ),
                    ),
            );
        div()
            .id("bots-empty-page")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .min_h_0()
            .overflow_y_scroll()
            .child(page)
            .into_any_element()
    }
}

/// The roles the empty page offers, by key: one that runs by itself, and three to ask.
const STARTERS: [&str; 4] = ["brief", "researcher", "docs", "reviewer"];

impl BotsView {
    /// A few bots to begin with, each a press away from its name and Make.
    fn starters(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let narrow = self.narrow();
        h_flex()
            .id("bots-starters")
            .test_support()
            .pt(px(12.))
            .w_full()
            .max_w(px(560.))
            .flex_wrap()
            .justify_center()
            .gap(px(8.))
            .children(
                (STARTERS.iter().filter_map(|k| trek_core::bots::role(k))).map(|r| {
                    h_flex()
                        .id(SharedString::from(format!("bots-start-{}", r.key)))
                        .keyboard_reachable(cx)
                        .test_support()
                        .role(Role::Button)
                        .aria_label(t!(
                            "bot-role-line",
                            role = r.title().shown(),
                            note = r.blurb().shown()
                        ))
                        .map(|el| match narrow {
                            true => el.w_full(),
                            false => el.w(px(276.)),
                        })
                        .items_start()
                        .gap(px(8.))
                        .p(px(12.))
                        .rounded(px(crate::fluent::surface(radius::CARD)))
                        .border_1()
                        .border_color(theme.foreground.opacity(0.1))
                        .cursor_pointer()
                        .hover(|s| {
                            s.bg(theme.foreground.opacity(0.04))
                                .border_color(theme.foreground.opacity(0.18))
                        })
                        .child(pal_image(r.pal, 36.))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(px(2.))
                                .child(
                                    div()
                                        .text_size(px(text::BODY))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(r.title().shown().into_owned()),
                                )
                                .child(
                                    div()
                                        .text_size(px(text::LABEL))
                                        .text_color(theme.muted_foreground)
                                        .child(r.blurb().shown().into_owned()),
                                ),
                        )
                        .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                            // Leaving one clears only its own: the pointer may already be over
                            // the next card.
                            let now = on.then_some(r.pal);
                            if (*on || this.card_pal == Some(r.pal)) && this.card_pal != now {
                                this.card_pal = now;
                                cx.notify();
                            }
                        }))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.start_hiring(window, cx);
                            this.hire_role(r, window, cx);
                        }))
                }),
            )
            .into_any_element()
    }
}

impl Render for BotsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("bots")
            .test_support()
            .key_context("Bots")
            .track_focus(&self.focus)
            .size_full()
            .child(self.fitted(cx))
    }
}

impl BotsView {
    /// The list of bots, the page picked and its settings, or those there's room for.
    fn shown(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // None where something else was drawn in between.
        self.chat_was = self.chat_fit.take();
        self.frame_at = crate::motion::now(cx);
        self.fields.keep_placeholders(window, cx);
        self.workspace.update(cx, |ws, cx| ws.bots_ensure(cx));
        self.muse_undrawn();
        // A bot picked from elsewhere (an alert, the palette) leaves what the last one had open,
        // as a pick from the list does.
        let picks = self.workspace.read(cx).bots.picks;
        if picks != self.picks {
            self.picks = picks;
            self.leave_for_another_bot();
        }
        let bot = self.selected(cx);
        self.workspace.update(cx, |ws, _| ws.bots.chat_shown = None);
        let empty = self.workspace.read(cx).bots.bots.is_empty();
        let shown_group = self.shown_group(cx);
        let shown_staff = self.shown_staff(cx);
        let narrow = self.narrow();
        self.fold.list &= narrow;
        // Where only one fits, the list when it was asked for or there's no page to show.
        let list_alone = narrow
            && !empty
            && !self.board
            && (self.fold.list
                || (bot.is_none()
                    && self.hiring.is_none()
                    && self.adding.is_none()
                    && self.grouping.is_none()
                    && shown_group.is_none()
                    && !shown_staff));
        if let Some(b) = &bot
            && !list_alone
            && self.adding.is_none()
            && self.hiring.is_none()
            && self.grouping.is_none()
            && shown_group.is_none()
            && !shown_staff
        {
            self.fill(b, window, cx);
            self.write_to(b.id.clone(), ask_words(b), window, cx);
            // A message that didn't go comes back, to send again.
            if self.fields.message.read(cx).value().is_empty()
                && let Some(text) = self
                    .workspace
                    .update(cx, |ws, _| ws.bots.unsent.remove(&b.id))
            {
                self.fields
                    .message
                    .update(cx, |s, cx| s.set_value(text, window, cx));
            }
            // Looking at a chat is seeing it.
            if !self.board {
                let id = b.id.clone();
                match b.platform {
                    Platform::Trek => {
                        // Settings and the desk stand over what the chat says about it.
                        let covered = self.settings || self.desk.open && Self::has_desk(b);
                        self.workspace.update(cx, |ws, cx| {
                            ws.bots.chat_shown = (!covered).then(|| id.clone());
                            ws.bot_seen_threads(&id, cx)
                        })
                    }
                    _ => {
                        if let Some(c) = self.conversation_of(b, cx) {
                            self.workspace.update(cx, |ws, cx| ws.bot_seen(&id, &c, cx));
                        }
                    }
                }
            }
        }
        if let Some(g) = &shown_group {
            self.write_to(
                format!("group:{}", g.id),
                t!("bot-group-placeholder"),
                window,
                cx,
            );
        }
        if shown_staff {
            let words = self.staff_placeholder(cx);
            self.write_to("staff".into(), words, window, cx);
        }
        let main = if list_alone {
            self.list(true, window, cx)
        } else if self.picking_kind() {
            self.kinds_view(window, cx)
        } else if self.hiring.is_some() {
            self.hire_view(window, cx)
        } else if self.adding.is_some() {
            self.connect_view(cx)
        } else if self.grouping.is_some() {
            self.group_form(cx)
        } else if self.board && !empty {
            self.board(window, cx)
        } else if let Some(g) = &shown_group {
            let gid = g.id.clone();
            self.workspace.update(cx, |ws, cx| ws.group_seen(&gid, cx));
            self.group_view(g, window, cx)
        } else if shown_staff {
            self.staff_view(cx)
        } else if let Some(b) = &bot {
            let header = self.header(b, cx);
            let chat = match b.platform {
                Platform::Muse => self.muse_page(b, window, cx),
                _ => self.chat(b, window, cx),
            };
            v_flex()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(header)
                .child(chat)
                .into_any_element()
        } else {
            self.empty(cx)
        };
        let sheet = match &bot {
            Some(b)
                if (self.settings || self.desk.open && Self::has_desk(b))
                    && !list_alone
                    && !self.board
                    && self.adding.is_none()
                    && self.hiring.is_none()
                    && self.grouping.is_none()
                    && shown_group.is_none()
                    && !shown_staff =>
            {
                Some(match self.settings {
                    true => self.settings_sheet(b, cx),
                    false => self.desk_sheet(b, window, cx),
                })
            }
            _ => None,
        };
        self.sync_muse(cx);
        // Columns take the whole width, as several chats need it, and so do New bot's kinds.
        let list = (!(self.board && !empty)
            && !narrow
            && !self.picking_kind()
            && (!empty
                || self.hiring.is_some()
                || self.adding.is_some()
                || self.grouping.is_some()))
        .then(|| self.list(false, window, cx));
        h_flex()
            .relative()
            .size_full()
            .children(list)
            .child(main)
            .children(sheet)
            .into_any_element()
    }
}

// ---------- pieces ----------

/// One task of a Trek bot's: what was asked, the steps taken, what it said, how it ended.
#[derive(Debug, Default, Clone, PartialEq)]
struct Task {
    ask: String,
    /// The files it was asked with.
    images: Vec<PathBuf>,
    at: Option<i64>,
    /// Each with how it stands. None: something it said on the way.
    steps: Vec<Step>,
    /// What it said last before a step, whole, and which of `steps` that is.
    aside: Option<(usize, String)>,
    answer: String,
    /// It's saying something: its answer came after its last step.
    saying: bool,
    took: Option<u32>,
    error: Option<Said>,
    /// The user stopped it.
    stopped: bool,
    /// The files it wrote and left there, as its agent named them: one entry can name several
    /// (`now::placed`).
    files: Vec<String>,
}

/// A step of a task's, in words, and how it stands.
type Step = (String, Option<ToolStatus>);

impl Task {
    /// What it said is followed by a step: it keeps its place among them, and the answer is
    /// what comes after.
    fn step(&mut self, words: String, status: ToolStatus) {
        self.go_on();
        self.steps.push((words, Some(status)));
        self.saying = false;
    }

    /// There's more after what it said last.
    fn go_on(&mut self) {
        if !self.answer.is_empty() {
            let said = std::mem::take(&mut self.answer);
            self.aside = Some((self.steps.len(), said.clone()));
            self.steps.push((one_line(&plain(&said), 160), None));
        }
        self.took = None;
    }

    /// It's over. With nothing said after its last step, what it said before is its answer.
    fn end(&mut self) {
        if let Some((at, said)) = self.aside.take()
            && self.answer.is_empty()
        {
            self.steps.remove(at);
            self.answer = said;
        }
        self.saying = false;
    }

    /// How many steps it took.
    fn took_steps(&self) -> usize {
        self.steps.iter().filter(|(_, s)| s.is_some()).count()
    }
}

/// `thread`'s tasks. One that isn't at work any more has its answer, however it ended.
fn tasks_of(ws: &Workspace, thread: &str, state: ThreadState) -> Vec<Task> {
    let mut tasks = turns(&ws.bot_transcript(thread));
    if !matches!(state, ThreadState::Working | ThreadState::NeedsApproval)
        && let Some(t) = tasks.last_mut()
    {
        t.end();
    }
    tasks
}

/// How a chat was drawn: its rows slide only between two frames of the same chat with the same
/// room for it.
#[derive(PartialEq)]
struct ChatFit {
    chat: String,
    /// Settings or the desk is beside it.
    beside: bool,
    size: Size<Pixels>,
    /// How many lines are over it.
    banners: usize,
    /// It stood at its newest line. Scrolled there since, its rows are where they belong.
    newest: bool,
}

/// About how high the line a task's steps fold into is.
const STEPS_LINE: f32 = 22.;

/// How many of a chat's newest rows slide and fade: more than fit in a window.
const SLIDING: usize = 40;

/// A thread's transcript as tasks: each message the user sent starts one.
fn turns(items: &[Item]) -> Vec<Task> {
    let mut out: Vec<Task> = vec![];
    for item in items {
        match item {
            Item::User {
                text,
                images,
                at,
                aside: false,
                ..
            } => {
                if let Some(t) = out.last_mut() {
                    t.end();
                }
                out.push(Task {
                    ask: TrekBot::asked(text).trim().to_string(),
                    images: images.iter().map(PathBuf::from).collect(),
                    at: *at,
                    ..Default::default()
                })
            }
            _ if out.is_empty() => {}
            Item::Tool {
                title,
                detail,
                status,
                ..
            } => {
                if let Some(t) = out.last_mut() {
                    t.step(now::step_words(title, detail), *status);
                    now::wrote(&mut t.files, item);
                }
            }
            Item::Assistant { text } if !text.trim().is_empty() => {
                // What it said last in the task is its answer; what it said between steps isn't.
                if let Some(t) = out.last_mut() {
                    t.go_on();
                    t.answer = text.trim().to_string();
                    t.saying = true;
                }
            }
            // As a turn the user stopped ends (`Workspace`, "Interrupted").
            Item::Notice { text } if text == "Interrupted" => {
                if let Some(t) = out.last_mut() {
                    t.end();
                    t.stopped = true;
                }
            }
            Item::TurnEnd { at, took_secs } => {
                if let Some(t) = out.last_mut() {
                    t.end();
                    t.took = Some(*took_secs);
                    t.at = t.at.or(Some(*at));
                }
            }
            Item::Error { text } => {
                if let Some(t) = out.last_mut() {
                    t.error = Some(text.clone());
                }
            }
            _ => {}
        }
    }
    out
}

/// A thread's title as the task's name: without the bot's name it starts with.
fn task_title(bot: &str, title: &str) -> String {
    title
        .strip_prefix(bot)
        .and_then(|t| t.strip_prefix(": "))
        .unwrap_or(title)
        .to_string()
}

/// The model a thread runs on, by name.
fn thread_model(ws: &Workspace, thread: &str) -> Option<String> {
    let t = ws.thread(thread)?;
    let models = ws.models_for(&t.agent);
    Some(
        t.model
            .as_deref()
            .map(|m| crate::composer::model_name(&models, m))
            .or_else(|| ws.default_model_for(&t.agent).map(|m| m.name))
            .unwrap_or_else(|| t.agent.display_name()),
    )
}

/// Where a row stands in the list: what needs the user, then what's at work, then the rest, each
/// newest first. However many bots there are, one that waits is in sight.
type Place = (u8, std::cmp::Reverse<i64>);

fn place(status: Status, at: i64) -> Place {
    let rank = match status {
        Status::NeedsYou => 0,
        Status::Working => 1,
        _ => 2,
    };
    (rank, std::cmp::Reverse(at))
}

/// The second line of a bot's row: what it's doing, or its newest line.
fn row_line(
    bot: &Bot,
    status: Status,
    doing: Option<String>,
    failed: bool,
    last: Option<&str>,
    open: bool,
    cx: &App,
) -> AnyElement {
    let quiet = crate::ui::muted_in(open, cx);
    let said = last.map(|l| one_line(&plain(l), 80)).unwrap_or_default();
    let (words, color) = match status {
        // The step it's at, or what it asks for, as its chat has it. Of another platform's bot
        // Trek knows only that it's at work.
        Status::Working if bot.trek.is_some() => (
            doing.unwrap_or_else(|| t!("doing-thinking")),
            crate::palette::working(cx),
        ),
        Status::NeedsYou if doing.is_some() => (
            doing.unwrap_or_default(),
            match failed {
                true => crate::palette::failed(cx),
                false => crate::palette::needs_you_text(cx),
            },
        ),
        Status::Working => {
            let secs = (trek_core::store::now_ms() / 1000).max(0) as u64;
            let word = crate::mascot::word(&bot.id, secs);
            (format!("{word}…"), crate::palette::working(cx))
        }
        Status::NeedsYou => (
            if said.is_empty() {
                t!("mark-needs-you")
            } else {
                said
            },
            crate::palette::needs_you_text(cx),
        ),
        Status::Paused => (t!("sidebar-paused"), quiet),
        Status::Scheduled if said.is_empty() => {
            (doing.unwrap_or_else(|| t!("bot-scheduled")), quiet)
        }
        _ if bot.platform == Platform::Muse && said.is_empty() => (t!("bot-muse-role"), quiet),
        _ if said.is_empty() => (t!("bot-staff-nothing-yet"), quiet),
        _ => (said, quiet),
    };
    div()
        .truncate()
        .text_size(px(text::LABEL))
        .text_color(color)
        .child(words)
        .into_any_element()
}

pub(crate) use muse_settings::{from_muse, words as muse_words};

/// A bot's picture at `size`, for elsewhere in Trek (a bot's tabs in the Browser).
pub(crate) fn bot_avatar(bot: &Bot, size: f32) -> AnyElement {
    avatar(bot, size)
}

/// A bot's picture at `size`.
pub(crate) fn avatar(bot: &Bot, size: f32) -> AnyElement {
    avatar_of(&bot.avatar(), size)
}

fn avatar_of(a: &Avatar, size: f32) -> AnyElement {
    match a {
        Avatar::Pal(n) => portrait::still(*n, size),
        Avatar::Image(path) => img(path.clone())
            .size(px(size))
            .flex_none()
            .rounded_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
    }
}

fn pal_image(n: u8, size: f32) -> AnyElement {
    portrait::still(n, size)
}

/// A count of what's new: ember when it needs the user (red when that's as it failed), emerald
/// when it's finished, the ink otherwise.
fn count_badge(n: usize, status: Status, failed: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (bg, fg) = match status {
        Status::NeedsYou if failed => (crate::palette::failed(cx), theme.background),
        Status::NeedsYou => (crate::palette::needs_you(cx), crate::palette::on_ember(cx)),
        Status::Done => (crate::palette::emerald(cx), theme.background),
        _ => (theme.foreground.opacity(0.82), theme.background),
    };
    div()
        .id("bot-count")
        .test_support()
        .flex_none()
        .min_w(px(18.))
        .h(px(18.))
        .px(px(6.))
        .rounded_full()
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .text_size(to_rems(text::META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .child(if n > 99 {
            "99+".to_string()
        } else {
            n.to_string()
        })
        .into_any_element()
}

/// `bot-state-working`, `bot-state-needs-you`: the one place on its page that says it.
fn state_id(status: Status) -> SharedString {
    let word = status.label().to_lowercase().replace(' ', "-");
    format!("bot-state-{word}").into()
}

fn first_up(words: &str) -> String {
    let mut letters = words.chars();
    (letters.next()).map_or_else(String::new, |c| c.to_uppercase().chain(letters).collect())
}

/// A bot's state as a small chip: the word with its mark (a turning loader while it works, the
/// ember dot when it needs you, emerald when it's done).
fn state_chip(bot: &Bot, status: Status, mood: Mood, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let mark: AnyElement = match status {
        Status::Working => Spinner::new()
            .xsmall()
            .color(crate::palette::working(cx))
            .into_any_element(),
        Status::NeedsYou if mood == Mood::Sad => dot(crate::palette::failed(cx)),
        Status::NeedsYou => dot(crate::palette::needs_you(cx)),
        Status::Done if mood == Mood::Sad => dot(theme.muted_foreground),
        Status::Done => dot(crate::palette::emerald(cx)),
        Status::Scheduled => Icon::new(crate::assets::Lucide::Clock)
            .size(px(11.))
            .text_color(theme.muted_foreground)
            .into_any_element(),
        Status::Paused => Icon::new(crate::assets::Lucide::Pause)
            .size(px(11.))
            .text_color(theme.muted_foreground)
            .into_any_element(),
        Status::Idle => div().into_any_element(),
    };
    h_flex()
        .id(state_id(status))
        .test_support()
        .flex_none()
        .gap(px(6.))
        .px(px(8.))
        .py(px(2.))
        .rounded(px(radius::TAG))
        .bg(theme.foreground.opacity(0.06))
        .child(mark)
        .child(
            div()
                .text_size(to_rems(text::META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(match status {
                    Status::NeedsYou if mood == Mood::Sad => crate::palette::failed(cx),
                    Status::NeedsYou => crate::palette::needs_you_text(cx),
                    Status::Working => crate::palette::working(cx),
                    _ => theme.foreground.opacity(0.75),
                })
                .child(match (status, bot.trek.as_ref().and_then(|t| t.schedule)) {
                    // A bot on a timer says when: "Every day at 08:30".
                    (Status::Scheduled, Some(when)) => first_up(&when.said().shown()),
                    _ if mood == Mood::Sad => t!("mark-failed"),
                    _ if mood == Mood::Thinking => t!("doing-thinking"),
                    _ => status_name(status),
                }),
        )
        .into_any_element()
}

/// The user's message: on the right, on the ground a thread's has.
fn mine(text_: &str, compact: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .w_full()
        .justify_end()
        .pl(px(if compact { 24. } else { 64. })) // scale: ok, what's left free beside a message
        .child(
            div()
                .min_w_0()
                .px(px(if compact { 8. } else { 12. }))
                .py(px(if compact { 6. } else { 8. }))
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .bg(theme.secondary)
                .text_size(px(if compact { text::LABEL } else { text::BODY }))
                .line_height(relative(1.45))
                .child(SharedString::from(text_.to_string())),
        )
        .into_any_element()
}

/// What the bot said, on a card in its colour. `named`: with its face and name, where several
/// bots talk (and the model it ran on).
fn reply(
    bot: &Bot,
    model: Option<&str>,
    text_: &str,
    md: Option<Entity<TextViewState>>,
    compact: bool,
    named: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .pr(px(if compact { 0. } else { 64. })) // scale: ok, what's left free beside a message
        .child(
            v_flex()
                .gap(px(4.))
                .px(px(if compact { 8. } else { 12. }))
                .py(px(if compact { 6. } else { 8. }))
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .bg(portrait::tint(bot, theme.foreground).opacity(0.11))
                .when(named, |el| {
                    el.child(
                        h_flex()
                            .gap(px(6.))
                            .child(avatar(bot, 26.))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(bot.name.clone()),
                            )
                            .when_some(model, |el, m| {
                                el.child(
                                    div()
                                        .px(px(6.))
                                        .rounded(px(radius::TAG))
                                        .bg(theme.foreground.opacity(0.06))
                                        .text_size(to_rems(text::META))
                                        .text_color(theme.muted_foreground)
                                        .child(m.to_string()),
                                )
                            }),
                    )
                })
                .child(match md {
                    // A Trek bot's answer is a Trek agent's, drawn as any thread's answer is.
                    Some(md) => div()
                        .min_w_0()
                        .child(crate::md::view(
                            &md,
                            None,
                            None,
                            px(if compact { text::LABEL } else { text::BODY }),
                            cx,
                        ))
                        .into_any_element(),
                    // Another platform's: text, never markup, so its words can't become links,
                    // cards or instructions.
                    None => div()
                        .text_size(px(if compact { text::LABEL } else { text::BODY }))
                        .line_height(relative(1.5))
                        .child(SharedString::from(text_.to_string()))
                        .into_any_element(),
                }),
        )
        .into_any_element()
}

/// Someone else in a bot's chat (a person writing to a Telegram bot).
fn person(name: &str, text_: &str, compact: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .w_full()
        .pr(px(if compact { 0. } else { 64. })) // scale: ok, what's left free beside a message
        .child(
            v_flex()
                .gap(px(4.))
                .px(px(if compact { 8. } else { 12. }))
                .py(px(if compact { 6. } else { 8. }))
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.09))
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.to_string()),
                )
                .child(
                    div()
                        .text_size(px(if compact { text::LABEL } else { text::BODY }))
                        .line_height(relative(1.5))
                        .child(SharedString::from(text_.to_string())),
                ),
        )
        .into_any_element()
}

/// The steps a task took, ticked off as they're done, with what it said on the way. `waits`: the
/// one under way waits for the user's OK, so nothing turns.
fn steps(steps: &[Step], waits: bool, compact: bool, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let hidden = steps.len().saturating_sub(STEPS_SHOWN);
    v_flex()
        .pl(px(if compact { 2. } else { 6. }))
        .gap(px(2.))
        .when(hidden > 0, |el| {
            el.child(
                div()
                    .text_size(to_rems(text::META))
                    .text_color(theme.muted_foreground)
                    .child(t!("bot-steps-before", count = hidden)),
            )
        })
        .children(steps.iter().skip(hidden).map(|(title, status)| {
            let Some(status) = status else {
                return div()
                    .pl(px(22.)) // scale: ok, under the words, past the mark
                    .text_size(to_rems(text::META))
                    .text_color(theme.muted_foreground)
                    .child(title.clone())
                    .into_any_element();
            };
            let mark: AnyElement = match status {
                ToolStatus::Done => Icon::new(crate::assets::Lucide::Check)
                    .size(px(10.))
                    .text_color(crate::palette::emerald(cx))
                    .into_any_element(),
                ToolStatus::Running if waits => dot(crate::palette::needs_you(cx)),
                ToolStatus::Running => Spinner::new()
                    .xsmall()
                    .color(crate::palette::working(cx))
                    .into_any_element(),
                ToolStatus::Failed => Icon::new(crate::assets::Lucide::X)
                    .size(px(10.))
                    .text_color(crate::palette::failed(cx))
                    .into_any_element(),
                ToolStatus::Denied | ToolStatus::Interrupted => {
                    Icon::new(crate::assets::Lucide::CircleSlash)
                        .size(px(10.))
                        .text_color(theme.muted_foreground)
                        .into_any_element()
                }
            };
            h_flex()
                .gap(px(6.))
                .child(
                    div()
                        .size(px(15.))
                        .flex_none()
                        .rounded_full()
                        .bg(theme.foreground.opacity(0.05))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(mark),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(to_rems(text::META))
                        .text_color(theme.foreground.opacity(0.7))
                        .child(one_line(title, 90)),
                )
                .into_any_element()
        }))
        .into_any_element()
}

fn working_line(bot: &Bot, steps: &[Step], cx: &App) -> AnyElement {
    let theme = cx.theme();
    let now = steps
        .iter()
        .rev()
        .find(|(_, s)| *s == Some(ToolStatus::Running))
        .map(|(t, _)| one_line(t, 60));
    h_flex()
        .id("bot-working")
        .test_support()
        .gap(px(8.))
        .pl(px(6.))
        .child(portrait(
            &bot.avatar(),
            38.,
            if steps.is_empty() {
                Mood::Thinking
            } else {
                Mood::Working
            },
            0,
        ))
        .child(
            div()
                .text_size(px(text::LABEL))
                .text_color(theme.muted_foreground)
                .child(now.unwrap_or_else(|| {
                    if steps.is_empty() {
                        t!("bot-thinking")
                    } else {
                        t!("bot-working")
                    }
                })),
        )
        .into_any_element()
}

/// How a task ended, as a card: waiting on the user (with Review), done, or failed.
#[allow(clippy::too_many_arguments)]
fn result_card(
    bot: &Bot,
    thread: &str,
    title: &str,
    state: ThreadState,
    asks: Option<String>,
    task: &Task,
    compact: bool,
    cx: &mut Context<BotsView>,
) -> Option<AnyElement> {
    let theme = cx.theme().clone();
    let (icon, head, sub, main): (AnyElement, String, String, bool) = match state {
        ThreadState::NeedsApproval => (
            dot(crate::palette::needs_you(cx)),
            asks.unwrap_or_else(|| title.to_string()),
            t!("mark-needs-you"),
            true,
        ),
        ThreadState::Finished if task.took.is_some() => (
            Icon::new(crate::assets::Lucide::CircleCheck)
                .size(px(14.))
                .text_color(crate::palette::emerald(cx))
                .into_any_element(),
            title.to_string(),
            task.took
                .map(|s| t!("bot-finished-in", took = took_words(s)))
                .unwrap_or_else(|| t!("thread-finished")),
            false,
        ),
        ThreadState::Failed => (
            Icon::new(crate::assets::Lucide::CircleX)
                .size(px(14.))
                .text_color(crate::palette::failed(cx))
                .into_any_element(),
            t!("mark-failed"),
            task.error
                .as_ref()
                .map(|e| one_line(&e.shown(), 90))
                .unwrap_or_else(|| title.to_string()),
            false,
        ),
        ThreadState::Paused => (
            Icon::new(crate::assets::Lucide::Pause)
                .size(px(13.))
                .text_color(theme.muted_foreground)
                .into_any_element(),
            title.to_string(),
            t!("thread-paused-at-limit"),
            false,
        ),
        ThreadState::Interrupted => (
            Icon::new(crate::assets::Lucide::Pause)
                .size(px(13.))
                .text_color(theme.muted_foreground)
                .into_any_element(),
            title.to_string(),
            t!("bot-interrupted"),
            false,
        ),
        _ => return None,
    };
    let sub = (sub, theme.muted_foreground);
    Some(thread_card(bot, thread, icon, head, sub, main, compact, cx))
}

/// A run on another computer: what it was and how it stands, and Open, which shows it.
fn run_card(
    bot: &Bot,
    thread: &str,
    title: String,
    state: ThreadState,
    compact: bool,
    cx: &mut Context<BotsView>,
) -> AnyElement {
    let muted = cx.theme().muted_foreground;
    let working = crate::palette::working(cx);
    let icon = |i, color| {
        Icon::new(i)
            .size(px(14.))
            .text_color(color)
            .into_any_element()
    };
    use crate::assets::Lucide;
    let (icon, sub, main) = match state {
        ThreadState::NeedsApproval => (
            dot(crate::palette::needs_you(cx)),
            t!("mark-needs-you"),
            true,
        ),
        ThreadState::Working => (
            Spinner::new().xsmall().color(working).into_any_element(),
            t!("mark-working"),
            false,
        ),
        ThreadState::Finished => {
            let done = crate::palette::emerald(cx);
            (
                icon(Lucide::CircleCheck, done),
                t!("thread-finished"),
                false,
            )
        }
        ThreadState::Failed => {
            let failed = crate::palette::failed(cx);
            (icon(Lucide::CircleX, failed), t!("mark-failed"), false)
        }
        ThreadState::Paused => (
            icon(Lucide::Pause, muted),
            t!("thread-paused-at-limit"),
            false,
        ),
        ThreadState::Interrupted => (icon(Lucide::Pause, muted), t!("bot-interrupted"), false),
    };
    let ink = match state {
        ThreadState::Working => working,
        _ => muted,
    };
    let sub = (sub, ink);
    thread_card(bot, thread, icon, title, sub, main, compact, cx)
}

/// `main`: it needs the person, so Review rather than Open.
#[allow(clippy::too_many_arguments)]
fn thread_card(
    bot: &Bot,
    thread: &str,
    icon: AnyElement,
    head: String,
    sub: (String, Hsla),
    main: bool,
    compact: bool,
    cx: &mut Context<BotsView>,
) -> AnyElement {
    let theme = cx.theme().clone();
    let open = thread.to_string();
    h_flex()
        .id(SharedString::from(format!("bot-result-{thread}")))
        .test_support()
        .w_full()
        .when(!compact, |el| el.max_w(px(420.)))
        .gap(px(8.))
        .px(px(if compact { 8. } else { 12. }))
        .py(px(if compact { 6. } else { 8. }))
        .rounded(px(crate::fluent::surface(radius::CARD)))
        .border_1()
        .border_color(theme.foreground.opacity(0.09))
        .bg(portrait::tint(bot, theme.foreground).opacity(0.08))
        .child(
            div()
                .size(px(26.))
                .flex_none()
                .rounded_full()
                .bg(theme.foreground.opacity(0.05))
                .flex()
                .items_center()
                .justify_center()
                .child(icon),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .line_clamp(2)
                        .text_size(px(text::LABEL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(head),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(to_rems(text::META))
                        .text_color(sub.1)
                        .child(sub.0),
                ),
        )
        .child(
            Button::new(SharedString::from(format!("bot-open-{open}")))
                .xsmall()
                // Review is for what needs you: ember, as Allow is.
                .map(|b| match main {
                    true => crate::ui::ember_button(b, cx),
                    false => b.ghost(),
                })
                .label(match main {
                    true => t!("changes-review"),
                    false => t!("settings-open"),
                })
                .on_click(cx.listener(move |this, _, _, cx| this.open_thread(open.clone(), cx))),
        )
        .into_any_element()
}

/// The composer's chip for another platform's bot: the platform and its model.
fn platform_chip(bot: &Bot, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let model = bot.config.model.clone().filter(|m| !m.is_empty());
    h_flex()
        .id("bot-platform")
        .test_support()
        .gap(px(6.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(radius::TAG))
        .bg(theme.foreground.opacity(0.05))
        .text_size(px(text::LABEL))
        .text_color(theme.foreground.opacity(0.75))
        .child(bot.platform.label())
        .when_some(model, |el, m| {
            el.child(div().text_color(theme.muted_foreground).child(m))
        })
        .into_any_element()
}

/// What the composer's box says for `bot`.
fn ask_words(bot: &Bot) -> String {
    match bot.platform {
        Platform::GrokBot => t!("bot-ask-run", bot = &bot.name),
        Platform::Telegram => t!("bot-ask-as", bot = &bot.name),
        _ => t!("bot-ask-bot", bot = &bot.name),
    }
}

/// A quiet line under something of the user's, on the right.
fn aside_right(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .w_full()
        .text_right()
        .text_size(to_rems(text::META))
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
        .into_any_element()
}

/// A row of a chat, by the key it keeps while the chat grows.
type Row = (SharedString, AnyElement);

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One line over the chat, with its action.
fn banner(
    id: &'static str,
    s: impl Into<SharedString>,
    action: Option<(String, Click)>,
    failed: bool,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    h_flex()
        .id(id)
        .test_support()
        .flex_none()
        .mx(px(16.))
        .mt(px(8.))
        .px(px(12.))
        .py(px(8.))
        .gap(px(8.))
        .rounded(px(crate::fluent::control(radius::BUTTON)))
        .bg(if failed {
            crate::palette::failed(cx).opacity(0.08)
        } else {
            theme.foreground.opacity(0.05)
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(text::LABEL))
                .child(s.into()),
        )
        .when_some(action, |el, (label, f)| {
            el.child(
                div().flex_none().child(
                    Button::new(SharedString::from(format!("{id}-action")))
                        .xsmall()
                        .outline()
                        .label(label)
                        .on_click(move |e, w, cx| f(e, w, cx)),
                ),
            )
        })
        .into_any_element()
}

fn local_day(ms: i64) -> Option<chrono::NaiveDate> {
    use chrono::TimeZone as _;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|t| t.date_naive())
}

fn day_divider(d: chrono::NaiveDate, cx: &App) -> AnyElement {
    use chrono::Datelike as _;
    let words = first_up(&t!(
        "bot-long-date",
        weekday = t!("bot-weekday", weekday = d.weekday().number_from_monday()),
        day = d.day(),
        month = t!("bot-month", month = d.month())
    ));
    div()
        .w_full()
        .pt(px(4.))
        .text_center()
        .text_size(to_rems(text::META))
        .text_color(cx.theme().muted_foreground)
        .child(words)
        .into_any_element()
}

/// When, for a row: the time today, the weekday this week, else the date.
fn clock(ms: i64) -> String {
    use chrono::{Datelike as _, TimeZone as _};
    let Some(t) = chrono::Local.timestamp_millis_opt(ms).single() else {
        return String::new();
    };
    let days = (chrono::Local::now().date_naive() - t.date_naive()).num_days();
    match days {
        0 => t.format("%H:%M").to_string(),
        1..=6 => t!("time-weekday", weekday = t.weekday().number_from_monday()),
        _ => t!(
            "bot-clock-day",
            day = t.day(),
            month = t!("time-month", month = t.month())
        ),
    }
}

fn took_words(secs: u32) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3600, secs / 60 % 60),
    }
}

/// `status` as the page says it.
fn status_name(status: Status) -> String {
    match status {
        Status::Idle => t!("bot-status-idle"),
        Status::Working => t!("mark-working"),
        Status::NeedsYou => t!("mark-needs-you"),
        Status::Done => t!("thread-finished"),
        Status::Scheduled => t!("bot-status-timer"),
        Status::Paused => t!("sidebar-paused"),
    }
}

fn parse_schedule(text: &str) -> Result<Option<Schedule>, Said> {
    if text.trim().is_empty() {
        Ok(None)
    } else {
        Schedule::parse(text).map(Some)
    }
}

fn platform_key(p: Platform) -> String {
    format!("{p:?}").to_lowercase()
}

fn short_list(items: &[String], n: usize) -> String {
    let some = items.iter().take(n).cloned().collect::<Vec<_>>().join(", ");
    match items.len().saturating_sub(n) {
        0 => some,
        more => t!("bot-list-more", items = some, count = more),
    }
}

/// A line of markdown as a preview reads it: without its marks (`#`, `*`, backticks).
fn plain(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '#' | '*' | '`'))
        .collect()
}

fn one_line(s: &str, n: usize) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > n {
        format!("{}…", one.chars().take(n).collect::<String>())
    } else {
        one
    }
}

/// When a run comes, in words.
fn next_words(ms: i64) -> String {
    use chrono::{Datelike as _, TimeZone as _};
    match chrono::Local.timestamp_millis_opt(ms).single() {
        Some(t) if t.date_naive() == chrono::Local::now().date_naive() => {
            t!("bot-next-today", time = t.format("%H:%M").to_string())
        }
        Some(t) => t!(
            "bot-next-day",
            weekday = t!("time-weekday", weekday = t.weekday().number_from_monday()),
            day = t.day(),
            month = t!("time-month", month = t.month()),
            time = t.format("%H:%M").to_string()
        ),
        None => t!("bot-next-soon"),
    }
}

fn dot(color: Hsla) -> AnyElement {
    div()
        .size(px(7.))
        .flex_none()
        .rounded_full()
        .bg(color)
        .into_any_element()
}

fn caption(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .text_size(px(text::LABEL))
        .text_color(cx.theme().muted_foreground)
        .child(s.into())
        .into_any_element()
}

fn section(s: impl Into<SharedString>, cx: &App) -> AnyElement {
    div()
        .pt(px(8.))
        .text_size(px(text::TITLE))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.theme().foreground)
        .child(s.into())
        .into_any_element()
}

fn field_row(label: impl Into<SharedString>, field: AnyElement, cx: &App) -> AnyElement {
    v_flex()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(text::LABEL))
                .font_weight(FontWeight::MEDIUM)
                .text_color(cx.theme().muted_foreground)
                .child(label.into()),
        )
        .child(field)
        .into_any_element()
}

fn control_row(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    control: AnyElement,
    cx: &App,
) -> AnyElement {
    h_flex()
        .gap(px(16.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .child(title.into()),
                )
                .child(
                    div()
                        .text_size(px(text::LABEL))
                        .text_color(cx.theme().muted_foreground)
                        .child(detail.into()),
                ),
        )
        .child(control)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that brings GPUI's own `test` attribute in over the standard one.
    use super::{Task, one_line, parse_schedule, plain, short_list, task_title, took_words, turns};
    use trek_core::bots::TrekBot;
    use trek_core::store::{Item, ToolStatus};

    #[test]
    fn an_empty_schedule_is_none_and_a_bad_one_says_why() {
        assert_eq!(parse_schedule("  "), Ok(None));
        assert!(parse_schedule("daily 9:00").unwrap().is_some());
        assert!(parse_schedule("whenever").is_err());
    }

    #[test]
    fn long_lists_and_lines_are_cut_short() {
        let models: Vec<String> = (0..10).map(|i| format!("m{i}")).collect();
        assert_eq!(short_list(&models, 2), "m0, m1 and 8 more");
        assert_eq!(one_line("a\n b   c", 10), "a b c");
        assert_eq!(one_line("abcdef", 3), "abc…");
        assert_eq!(
            one_line(&plain("## How it **starts** in `main`"), 40),
            "How it starts in main"
        );
    }

    #[test]
    fn a_thread_reads_as_tasks_with_steps_and_the_last_thing_said() {
        let first = TrekBot::default().first_message("Quill", "Draft the post");
        let user = |text: &str| Item::User {
            text: text.into(),
            images: vec![],
            at: Some(1),
            resume: None,
            aside: false,
        };
        let items = vec![
            user(&first),
            Item::Assistant {
                text: "Looking.".into(),
            },
            Item::Tool {
                id: "1".into(),
                title: "Read notes.md".into(),
                detail: String::new(),
                output: String::new(),
                status: ToolStatus::Done,
            },
            Item::Assistant {
                text: "Drafted.".into(),
            },
            Item::TurnEnd {
                at: 5,
                took_secs: 74,
            },
            user("Shorter"),
            Item::Error {
                text: "It stopped.".into(),
            },
        ];
        // With nothing said after its last step, what came before it is its answer.
        let quiet = turns(&[&items[..3], &items[4..5]].concat());
        assert_eq!(quiet[0].answer, "Looking.");
        assert_eq!(quiet[0].steps.len(), 1);
        // While it works, that's still one of the things it did.
        let working = turns(&items[..3]);
        assert_eq!(
            (working[0].answer.as_str(), working[0].steps.len()),
            ("", 2)
        );
        assert_eq!(working[0].took_steps(), 1);
        // More said after it had answered, as when its sub-agents come back: that's the answer,
        // and what it said before keeps its place.
        let more = [&items[..2], &items[4..5], &items[3..4]].concat();
        let more = turns(&more);
        assert_eq!(more[0].answer, "Drafted.");
        assert_eq!(more[0].steps, vec![("Looking.".into(), None)]);
        assert_eq!(more[0].took, None);
        let t = turns(&items);
        assert_eq!(t.len(), 2);
        assert_eq!(
            t[0],
            Task {
                ask: "Draft the post".into(),
                at: Some(1),
                steps: vec![
                    ("Looking.".into(), None),
                    ("Read notes.md".into(), Some(ToolStatus::Done)),
                ],
                answer: "Drafted.".into(),
                took: Some(74),
                ..Default::default()
            }
        );
        assert_eq!(t[1].ask, "Shorter");
        assert_eq!(t[1].error.as_deref(), Some("It stopped."));
    }

    #[test]
    fn a_task_is_named_without_its_bot_and_timed_in_words() {
        assert_eq!(task_title("Quill", "Quill: Launch post"), "Launch post");
        assert_eq!(task_title("Quill", "Launch post"), "Launch post");
        assert_eq!(took_words(42), "42s");
        assert_eq!(took_words(74), "1m 14s");
        assert_eq!(took_words(3720), "1h 2m");
    }
}
