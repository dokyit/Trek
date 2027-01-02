//! The composer (MonoCode-style): a card with context on top, the prompt, then pills for
//! model (Fast · Effort › · Model ›) and access level, plus attach and send.
//! On a new thread it floats over the background hero. Where the thread runs is on the line under it.

use crate::TogglePlan;
use crate::attachments::{self, Attaching, Outbox};
use crate::dictate;
use crate::fluent::{self, ControlExt as _};
use crate::mentions::{self, PickKind};
use crate::palette;
use crate::scale::{height, radius, space, text, to_rems};
use crate::screenclip;
use crate::ui::KeyboardReachable as _;
use crate::ui::Tip as _;
use crate::ui::{self, Pill};
use crate::workspace::permission_requests::ReplyNote;
use crate::workspace::{Helper, Route, Scope, Workspace, WorkspaceEvent};
use gpui_kit::base::actions::Confirm;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{
    Enter, Escape, IndentInline, InputEvent, InputHistory, MoveDown, MoveToNextWord, MoveUp,
    Textarea, TextareaState,
};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use std::sync::Arc;
use trek_core::catalog::ModelInfo;
use trek_core::orchestrate::{Consult, Consultant, Style};
use trek_core::settings::FollowUp;
use trek_core::store::Item;
use trek_core::{AgentId, Effort, HandHolding, RunState};
use trek_i18n::{Said, said, t};

mod carry_bar;
mod checks_bar;
mod compact_chip;
pub(crate) mod look;
mod machine_chip;
mod model_names;
mod muse_chip;
mod predict;
mod slim;
pub use machine_chip::reach_dot;
mod machine_upload;
mod machine_wake;
pub mod pickers;
mod queue;
pub(crate) use queue::sender_label;
mod steps_bar;
mod switch_bar;
pub mod voice;

pub use pickers::{PickerHost, Pickers};
pub use slim::{BoardEvent, OnBoard};

pub struct Composer {
    workspace: Entity<Workspace>,
    /// The main window's composer follows its route; a thread window's is bound to one thread.
    scope: Scope,
    /// The approval card of the transcript above, which Tab goes to while it's up (`reach_card`).
    card: Option<crate::thread_view::CardReach>,
    input: Entity<TextareaState>,
    /// The model and access menus, and the `/`, `@` and `$` picker (shared with the editor's AI
    /// input, `pickers`).
    pickers: Pickers,
    /// Images going out with the next message.
    outbox: Outbox,
    /// The outbox's images and files as last noted unsent: they change in many places, and a
    /// change shows here, at the next render.
    attached_noted: Vec<PathBuf>,
    snapshotting: bool,
    /// Windows: the wait for what Snipping Tool puts on the clipboard (`snapshot_by_screenclip`).
    /// It ends with the composer, and with `window` (a composer can outlive its window).
    screenclip: Option<Task<()>>,
    window: AnyWindowHandle,
    /// `general.send_with_cmd_enter`: ↩ inserts a newline and ⌘↩ sends (else ↩ sends, ⇧↩ newline).
    cmd_enter: bool,
    /// Width of the composer card at last layout; narrow cards get compact pills.
    width: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// Height of the whole composer at last layout. The window caches this view at that height
    /// (cached views need a definite size) on frames where the composer didn't change.
    height: std::rc::Rc<std::cell::Cell<Pixels>>,
    /// The message being edited, to send again in its place.
    editing: Option<Editing>,
    /// A queued follow-up being changed in the prompt.
    queue_edit: Option<queue::QueueEdit>,
    /// What the switch bar last worked out.
    switch_preview: Option<switch_bar::Preview>,
    /// The switch bar's card with the text is open.
    switch_preview_open: bool,
    /// The agent's list of steps, above the prompt.
    steps: steps_bar::Shown,
    /// How many of the bars above the prompt this frame has drawn (`bar_corners`).
    bars_drawn: usize,
    /// Threads whose Compact chip was dismissed, with their last activity then: it stays gone
    /// until they've been active again.
    compact_dismissed: std::collections::HashMap<String, i64>,
    /// Redraws as a large idle thread's prompt cache runs out.
    _cache_lapse: Option<(i64, Task<()>)>,
    /// Redraws the usage-limit bar's countdown while it's up.
    limit_tick: Option<Task<()>>,
    /// Redraws Muse's hour as its minutes go by (`muse_chip`).
    muse_tick: Option<Task<()>>,
    /// What the context card's Compact now is doing.
    compact: crate::context_popover::Compact,
    /// The context card is open (from its ring, or from the title bar's hub).
    context_open: bool,
    /// Counts compact runs, so each one's bar animation is its own.
    compact_gen: u64,
    /// Watches the context after Compact now, to say what it freed.
    _compact_watch: Option<Task<()>>,
    /// Redraws when the PR/release chip's linger ends, so a settled chip goes on time.
    _chip_expiry: Option<(i64, Task<()>)>,
    /// The chip the user moved on from by sending a message (its card's row and phase): a
    /// settled chip goes then; a later change to that card brings it back.
    chip_dismissed: Option<(String, crate::pr_card::Phase)>,
    /// When the chip took its current state, for its fade in (row, phase, then).
    chip_since: Option<(String, crate::pr_card::Phase, std::time::Instant)>,
    /// How tall the strip of background tasks right above is (`Composer::element_under`).
    strip_above: f32,
    /// Create PR was clicked and the turn it started is still going.
    creating_pr: bool,
    /// Models to consult with the next message, and how (see `trek_core::orchestrate`).
    consult: Consult,
    /// Keep the consultants after sending (else they clear).
    consult_pinned: bool,
    consult_open: bool,
    /// Stop asks which of the sub-agents out to stop (`stop_menu`).
    stop_open: bool,
    /// The thread it was opened on: the menu goes when the composer moves to another.
    stop_for: Option<String>,
    /// The press now down on Stop shut its menu, so letting go doesn't open it again.
    stop_shut: bool,
    /// The menu was shut by the event being handled.
    stop_shutting: bool,
    /// The agent whose models the consult menu lists.
    consult_rail: Option<AgentId>,
    /// The consultant whose effort the consult menu's side panel is picking.
    consult_effort: Option<usize>,
    /// The consult menu's side panel is picking an arena's judge.
    consult_judge: bool,
    /// Ask the agent to restate the next message in its own words before it does anything
    /// (`trek_core::restate`). Clears once that message is sent.
    restate: bool,
    /// Voice mode (`voice`): the toolbar row while dictating, the text heard so far, the levels.
    voice: voice::Voice,
    /// The take in flight: the mic and the recognizer listening to it.
    dictation: Option<dictate::Dictation>,
    /// `dictate_demo`'s voice: how many readings of it the waveform has taken.
    #[cfg(feature = "shots")]
    demo_voice: Option<u32>,
    /// While a take is open: what reads its results, the waveform's 20 fps tick, the wait after ✓.
    voice_tasks: Vec<Task<()>>,
    /// Holds the keyboard while the waveform is up (esc is ✕, ↩ is ✓).
    voice_focus: FocusHandle,
    /// Where the text on screen belongs (`Attaching::target`): a thread, or a new one in a project.
    draft_key: String,
    quotes: Vec<trek_core::quotes::Quote>,
    removed_quotes: Vec<RemovedQuote>,
    /// The prompt's placeholder as last set (`placeholder`).
    placeholder: std::borrow::Cow<'static, str>,
    /// The prediction after the caret (`predict`).
    prediction: predict::Prediction,
    /// Whether Plan mode was on when last shown, for the thread or draft of this key, and what a
    /// screen reader was told of it since (`plan_announcer`).
    plan_heard: (String, bool, Option<Said>),
    /// What was typed for the threads and drafts not on screen, by `draft_key`. A split's two
    /// composers share theirs: a thread's message is there for whichever pane it next opens in.
    drafts: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<String, Draft>>>,
    /// The attachments of a message to another machine, on their way there ahead of it.
    machine_upload: Option<machine_upload::MachineUpload>,
    /// A message waiting for its computer to wake (`machine_wake`).
    machine_wake: Option<machine_wake::MachineWake>,
    /// The board of designs this is the message box of (`Scope::Design`).
    on_board: Option<OnBoard>,
    _subscriptions: Vec<Subscription>,
}

/// A message in progress for a thread or draft the composer isn't showing.
#[derive(Default)]
struct Draft {
    history: Option<InputHistory>,
    removed_quotes: Vec<RemovedQuote>,
    text: String,
    cursor: usize,
    images: Vec<PathBuf>,
    restate: bool,
}

struct RemovedQuote {
    at: usize,
    text: trek_core::quotes::Quote,
    // Let the textarea undo any later typing before restoring a chip.
    words: String,
}

/// A message of yours the composer holds to send again in its place.
struct Editing {
    thread: String,
    item: String,
    /// Put the files back as they were when it was first sent; `None` when there's no checkpoint.
    restore: Option<bool>,
    /// Why the files can't be put back, when they can't.
    why_not: Said,
    /// What putting the files back would change, once checked.
    files: EditFiles,
    /// What the composer held before (text, images): back on cancel, and once the edit is sent.
    draft: (String, Vec<PathBuf>),
    /// `LiveThread::replaced` when the edit began: a thread on another machine rewritten there
    /// since has other items under its ids, and `item` may no longer be this message.
    replaced: u64,
    _check: Option<Task<()>>,
}

enum EditFiles {
    Checking,
    Changes(Vec<trek_core::checkpoint::FileChange>),
    Failed(String),
}

/// Files a tooltip lists before "and N more".
const FILES_LISTED: usize = 8;

/// True when `id` is `candidate` or a dated snapshot of it (claude-haiku-4-5-20251001).
pub fn same_model(id: &str, candidate: &str) -> bool {
    id == candidate
        || id
            .strip_prefix(candidate)
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|date| date.len() == 8 && date.chars().all(|c| c.is_ascii_digit()))
}

/// Display name for a model id. One the list doesn't have (an older thread's, a list still loading,
/// a 1M-context list without the plain id) is named from its id when it's Claude's, as the list
/// would name it, else shown as it is.
pub fn model_name(models: &[ModelInfo], id: &str) -> String {
    models
        .iter()
        .find(|i| same_model(id, &i.id))
        .map(|i| i.name.clone())
        .or_else(|| trek_core::catalog::claude_model_name(id))
        .unwrap_or_else(|| id.to_string())
}

/// The agent's default when the thread hasn't picked one: the newest Opus for Claude (5.6, or 5.5
/// where the list has no 5.6), the first live model otherwise; an older one only where there's
/// nothing else.
pub fn default_model(models: &[ModelInfo]) -> Option<&ModelInfo> {
    ["claude-opus-5-6", "claude-opus-5-5"]
        .iter()
        .find_map(|id| models.iter().find(|m| m.id == *id && !m.older))
        .or_else(|| models.iter().find(|m| !m.older))
        .or_else(|| models.first())
}

/// What turns fast mode on for the model a thread runs on (`picked`, else the agent's default), if
/// that model has one.
pub fn fast_tier(models: &[ModelInfo], picked: Option<&str>) -> Option<String> {
    let model = match picked {
        Some(id) => models.iter().find(|m| same_model(id, &m.id)),
        None => default_model(models),
    };
    model.and_then(|m| m.fast.clone())
}

/// `/consult`'s models and message, split at the first colon followed by a space (or ending
/// it): model ids may have colons of their own (`qwen2.5-coder:7b`).
pub fn consult_split(rest: &str) -> Option<(&str, &str)> {
    let at = rest
        .char_indices()
        .find(|&(i, c)| c == ':' && rest[i + 1..].chars().next().is_none_or(char::is_whitespace))?
        .0;
    Some((&rest[..at], &rest[at + 1..]))
}

/// `/restate` alone (`Some(None)`), or with the message to send (`Some(Some(message))`); `None`
/// when `text` isn't the command.
pub fn restate_command(text: &str) -> Option<Option<String>> {
    let rest = text.trim_start().strip_prefix("/restate")?;
    let rest = rest.strip_prefix(':').unwrap_or(rest);
    if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {
        return None;
    }
    let rest = rest.trim();
    Some((!rest.is_empty()).then(|| rest.to_string()))
}

/// A consultant on `model` of `agent`, at `effort` (High, unless asked) within what the model takes.
pub fn consultant(agent: AgentId, model: &ModelInfo, effort: Option<Effort>) -> Consultant {
    let effort = effort.unwrap_or(Effort::High);
    let effort = if model.efforts.is_empty() {
        effort
    } else {
        effort.clamp_to(&model.efforts)
    };
    Consultant {
        agent,
        model: model.id.clone(),
        effort,
    }
}

/// The model `query` names among the agents the user can pick: by id or name, whole or in part
/// ("sol", "opus 5.5", "gpt-5.6-luna"), optionally after its agent ("codex sol").
pub fn find_model(ws: &crate::workspace::Workspace, query: &str) -> Option<(AgentId, ModelInfo)> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let all: Vec<(AgentId, ModelInfo)> = ws
        .offered_agents()
        .into_iter()
        .flat_map(|a| ws.models_for(&a).into_iter().map(move |m| (a.clone(), m)))
        .collect();
    let named = |(a, m): &&(AgentId, ModelInfo)| {
        let agent = a.display_name().to_lowercase();
        [
            m.id.to_lowercase(),
            m.name.to_lowercase(),
            format!("{agent} {}", m.name.to_lowercase()),
            format!("{} {}", a.key(), m.id.to_lowercase()),
        ]
        .contains(&q)
    };
    let partly = |(_, m): &&(AgentId, ModelInfo)| {
        m.name.to_lowercase().contains(&q) || m.id.to_lowercase().contains(&q)
    };
    // "sol" is the current Sol, wherever an older one comes in the list.
    all.iter()
        .find(named)
        .or_else(|| all.iter().filter(|(_, m)| !m.older).find(partly))
        .or_else(|| all.iter().find(partly))
        .cloned()
}

/// Why `agent` can't be consulted: a Google agent on a personal plan, which only the user may
/// drive (`trek_core::google`). `None`: it can.
pub fn consult_refusal(agent: &AgentId) -> Option<trek_i18n::Said> {
    trek_core::google::check(agent, None, trek_core::google::Driver::Consult).err()
}

/// The agents a consult can ask: those the user can pick, but Google's on a personal plan.
pub fn consult_agents(ws: &crate::workspace::Workspace) -> Vec<AgentId> {
    ws.offered_agents()
        .into_iter()
        .filter(|a| consult_refusal(a).is_none())
        .collect()
}

/// Every model on offer for an arena, each agent's default first, then its others, smartest
/// first; the older ones after every current one, so that none is taken in its place.
pub fn arena_options(ws: &crate::workspace::Workspace) -> Vec<(AgentId, ModelInfo)> {
    let (mut defaults, mut others) = (vec![], vec![]);
    for agent in consult_agents(ws) {
        let mut models = ws.models_for(&agent);
        let default = ws.default_model_for(&agent).map(|m| m.id);
        models.sort_by_key(|m| std::cmp::Reverse(m.tier));
        for m in models {
            if Some(&m.id) == default.as_ref() {
                defaults.push((agent.clone(), m));
            } else {
                others.push((agent.clone(), m));
            }
        }
    }
    others.sort_by_key(|(_, m)| m.older);
    defaults.append(&mut others);
    defaults
}

/// The models Trek may put in an arena by itself: `arena_options`, but of OpenCode's only the one
/// it runs on when none is named, and those the user `picked` for this arena. Its others may cost
/// money or keep what's sent: the user picks those.
pub fn arena_own_picks(
    ws: &crate::workspace::Workspace,
    picked: &[Consultant],
) -> Vec<(AgentId, ModelInfo)> {
    let opencode = ws.default_model_for(&AgentId::OpenCode).map(|m| m.id);
    let mut options = arena_options(ws);
    options.retain(|(a, m)| {
        *a != AgentId::OpenCode
            || opencode.as_ref() == Some(&m.id)
            || picked.iter().any(|c| c.agent == *a && c.model == m.id)
    });
    options
}

pub fn hand_icon(level: HandHolding) -> Icon {
    match level {
        HandHolding::Supervised => Icon::new(crate::assets::Lucide::Lock),
        HandHolding::AutoAcceptEdits => Icon::new(crate::assets::Lucide::FilePen),
        HandHolding::Auto => Icon::new(crate::assets::Lucide::Route),
        HandHolding::FullAccess => Icon::new(crate::assets::Lucide::LockOpen),
    }
}

impl Composer {
    pub fn new(
        workspace: Entity<Workspace>,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let cmd_enter = workspace.read(cx).settings.general.send_with_cmd_enter;
        // Linux: what the session can take a snapshot through is asked for lazily, the first
        // time it's needed (the + menu, the shortcut, Settings) — `session` starts the look
        // itself, so opening Trek doesn't start the desktop's portal.
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 12)
                .submit_on_enter(!cmd_enter)
                .placeholder(placeholder(None, Prompt::Plain).to_string())
        });
        let pickers = Pickers::new(window, cx);
        let subscriptions = vec![
            cx.subscribe_in(
                &input,
                window,
                |this, state, event: &InputEvent, window, cx| {
                    if let InputEvent::PressEnter { shift, secondary } = event {
                        let send = if this.cmd_enter { *secondary } else { !*shift };
                        let swallowed = this.pickers.swallowed();
                        // A picker with no rows (`echo $HOME`, `thanks @bob`) has nothing to pick: send.
                        let picking = this.pickers.trigger.is_some()
                            && !pickers::picker_items(this, cx).is_empty();
                        if send && !picking && !swallowed {
                            this.submit(state.clone(), window, cx);
                        }
                    } else if matches!(event, InputEvent::Focus | InputEvent::Blur) {
                        // A prediction is asked for only while this prompt has the keyboard.
                        this.look_at_prediction_again(window, cx);
                    } else if matches!(event, InputEvent::Change) {
                        pickers::update_trigger(this, cx);
                        this.follow_machine_wake(window, cx);
                        this.sync_prediction(window, cx);
                        this.note_unsent(cx);
                        // The user has started typing: get the agent process up before they hit Return.
                        // Not while editing: sending that starts a session of its own, after the rewind.
                        let typing = {
                            let v = state.read(cx).value();
                            v.trim().len() >= 2 && !v.starts_with('/')
                        } && this.editing.is_none();
                        if typing {
                            let scope = this.scope.clone();
                            this.workspace
                                .update(cx, |ws, cx| ws.warm_up_in(&scope, cx));
                        }
                        cx.notify();
                    }
                },
            ),
            cx.subscribe(&workspace, |this, ws, event: &WorkspaceEvent, cx| {
                // The same thread can be in a window of its own and in the main one: only where
                // Stop was pressed asks.
                if let WorkspaceEvent::ChooseStop { id, own_window } = event
                    && matches!(this.scope, Scope::Thread(_)) == *own_window
                    && ws.read(cx).thread_id_in(&this.scope) == Some(id.as_str())
                {
                    this.open_stop(true, cx);
                }
            }),
            cx.observe_in(&workspace, window, |this, ws, window, cx| {
                // Nothing left to ask about: they ended, or the user is on another thread. Nor is a
                // menu in the main window on screen once that shows the editor.
                if this.stop_open
                    && (this.stoppable_helpers(cx).len() < 2
                        || ws.read(cx).thread_id_in(&this.scope) != this.stop_for.as_deref()
                        || this.scope.in_main_window() && ws.read(cx).ide())
                {
                    this.open_stop(false, cx);
                }
                let cmd_enter = ws.read(cx).settings.general.send_with_cmd_enter;
                if cmd_enter != this.cmd_enter {
                    this.cmd_enter = cmd_enter;
                    this.input
                        .update(cx, |s, cx| s.set_submit_on_enter(!cmd_enter, cx));
                }
                // The message being edited is gone from view (another thread, or a rewind took it).
                let stale = this.editing.as_ref().is_some_and(|e| {
                    let ws = ws.read(cx);
                    ws.thread_id_in(&this.scope) != Some(e.thread.as_str())
                        || ws
                            .live
                            .get(&e.thread)
                            .is_none_or(|l| l.items.position(&e.item).is_none())
                });
                if stale {
                    this.cancel_edit(window, cx);
                }
                // Another thread or draft on screen: what was typed stays with the one it was typed for.
                this.follow_route(window, cx);
                this.follow_machine_wake(window, cx);
                // Off screen, its announcement goes: coming back is no switch of Plan mode.
                let there = {
                    let ws = ws.read(cx);
                    ws.thread_id_in(&this.scope).is_some() || ws.is_draft_in(&this.scope)
                };
                if !there {
                    this.plan_heard.2 = None;
                }
                this.end_take_when_closed(window, cx);
                // Mid-turn the prompt says where a message goes; on Study, what to learn or
                // practise; in a study session, that thinking out loud is welcome.
                let placeholder = {
                    let ws = ws.read(cx);
                    let running = ws
                        .thread_id_in(&this.scope)
                        .is_some_and(|id| ws.turn_running(id));
                    let prompt = if ws.no_agent_yet(&this.scope) {
                        Prompt::NoAgent
                    } else if ws.is_study_in(&this.scope) {
                        Prompt::Study(ws.study.kind)
                    } else if ws.is_study_session_in(&this.scope) {
                        Prompt::Session
                    } else {
                        Prompt::Plain
                    };
                    let note = ws
                        .thread_id_in(&this.scope)
                        .and_then(|id| ws.reply_note(id));
                    match (&this.on_board, note) {
                        (Some(board), _) => board.hint.to_string().into(),
                        (_, Some(note)) => reply_placeholder(note),
                        (_, None) => {
                            placeholder(running.then_some(ws.settings.general.follow_up), prompt)
                        }
                    }
                };
                if this.placeholder != placeholder {
                    this.input.update(cx, |s, cx| {
                        s.set_placeholder(placeholder.to_string(), window, cx)
                    });
                    this.placeholder = placeholder;
                }
                // The turn ended, a card came up, the setting changed: the prediction follows.
                this.sync_prediction(window, cx);
                // An open @ picker follows the folder on screen.
                if this
                    .pickers
                    .trigger
                    .as_ref()
                    .is_some_and(|t| t.kind == PickKind::Mention)
                {
                    pickers::ensure_file_index(this, cx);
                }
                cx.notify()
            }),
            cx.observe(pickers.model_search(), |_, _, cx| cx.notify()),
            // The cursor blinks and moves without an input event; this view is cached, so redraw.
            // A prediction follows the caret too: it's only ever shown at the end of the text.
            cx.observe_in(&input, window, |this, _, window, cx| {
                this.sync_prediction(window, cx);
                cx.notify()
            }),
            // A take ends when Trek goes to the background (what was heard stays, with a toast).
            // And a prediction is asked for only in the window in front: behind others, one on
            // its way is given up, and in front again, the prompt is looked at anew.
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.voice_step(voice::Event::Background, window, cx);
                }
                this.look_at_prediction_again(window, cx);
            }),
        ];
        let mut this = Self {
            workspace,
            scope,
            input,
            pickers,
            outbox: Outbox::default(),
            attached_noted: vec![],
            snapshotting: false,
            screenclip: None,
            window: window.window_handle(),
            cmd_enter,
            card: None,
            width: std::rc::Rc::new(std::cell::Cell::new(px(760.))),
            height: std::rc::Rc::new(std::cell::Cell::new(px(0.))),
            editing: None,
            queue_edit: None,
            switch_preview: None,
            switch_preview_open: false,
            steps: Default::default(),
            bars_drawn: 0,
            compact_dismissed: Default::default(),
            _cache_lapse: None,
            limit_tick: None,
            muse_tick: None,
            compact: crate::context_popover::Compact::Idle,
            context_open: false,
            compact_gen: 0,
            _compact_watch: None,
            _chip_expiry: None,
            chip_dismissed: None,
            chip_since: None,
            strip_above: 0.,
            creating_pr: false,
            consult: Consult {
                implement: true,
                ..Default::default()
            },
            consult_pinned: false,
            consult_open: false,
            stop_open: false,
            stop_for: None,
            stop_shut: false,
            stop_shutting: false,
            consult_rail: None,
            consult_effort: None,
            consult_judge: false,
            restate: false,
            voice: voice::Voice::default(),
            dictation: None,
            #[cfg(feature = "shots")]
            demo_voice: None,
            voice_tasks: Vec::new(),
            voice_focus: cx.focus_handle(),
            draft_key: String::new(),
            quotes: vec![],
            removed_quotes: vec![],
            placeholder: placeholder(None, Prompt::Plain),
            prediction: Default::default(),
            plan_heard: Default::default(),
            drafts: Default::default(),
            machine_upload: None,
            machine_wake: None,
            on_board: None,
            _subscriptions: subscriptions,
        };
        this.draft_key = this.target(cx);
        // What the last run kept for what's on screen comes back, once the window is up.
        cx.defer_in(window, |this, window, cx| {
            this.bring_back_unsent(window, cx)
        });
        // And what's here as Trek quits, attachments too, is kept for the next.
        cx.on_app_quit(|this: &mut Self, cx| {
            this.note_unsent(cx);
            this.workspace.update(cx, |ws, _| ws.save_unsent());
            async {}
        })
        .detach();
        // TREK_REVIEW_COMPOSER=restate (Restate first on) or arena (the Consult menu open on an
        // arena): states a click reaches, for design review of a window that isn't in front.
        match std::env::var("TREK_REVIEW_COMPOSER").as_deref() {
            Ok("restate") if this.scope == Scope::Main => this.restate = true,
            // Once the agents on this Mac have been found, so every family can take part.
            Ok("arena") if this.scope == Scope::Main => cx
                .spawn(async move |this, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(3))
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        this.consult.style = Style::Arena;
                        this.consult.consultants = this.arena_defaults(cx);
                        this.consult_open = true;
                        cx.notify();
                    });
                })
                .detach(),
            _ => {}
        }
        this
    }

    fn submit(
        &mut self,
        state: Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.dismiss_settled_chip(cx);
        self.submit_as(state, None, window, cx);
    }

    /// Sending a message moves on from a chip whose work is done (or failed): it goes now.
    fn dismiss_settled_chip(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let settled = ws
            .thread_id_in(&self.scope)
            .and_then(|id| ws.pr_chip_keyed(id))
            .filter(|(_, card)| card.phase.terminal())
            .map(|(key, card)| (key, card.phase));
        if settled.is_some() {
            self.chip_dismissed = settled;
        }
    }

    /// Send what's typed. `follow`: how it goes if a turn is running (`None`: as Settings ›
    /// General has it; ⌥↩ sends it the other way).
    fn submit_as(
        &mut self,
        state: Entity<TextareaState>,
        follow: Option<FollowUp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Nothing could answer: what's typed stays for when an agent is ready.
        if self.workspace.read(cx).no_agent_yet(&self.scope) {
            let written = !state.read(cx).value().trim().is_empty() || !self.outbox.is_empty();
            if written {
                let looking = self.workspace.read(cx).first_look();
                self.toast(
                    match looking {
                        true => t!("composer-no-agent-looking"),
                        false => t!("composer-no-agent-send"),
                    }
                    .into(),
                    cx,
                );
            }
            return;
        }
        // Nothing on the board could be changed by it: what's typed stays.
        if let Some(why) = self.on_board.as_ref().and_then(|b| b.cant.clone()) {
            if !state.read(cx).value().trim().is_empty() || !self.outbox.is_empty() {
                self.toast(why.to_string(), cx);
            }
            return;
        }
        let target = self.target(cx);
        if self.outbox.hold_send(target) {
            cx.notify();
            return;
        }
        // Plan mode is on for an agent with none: it would refuse the message after it was sent.
        {
            let ws = self.workspace.read(cx);
            let prefs = ws.chosen_prefs_in(&self.scope);
            if prefs.plan
                && let Some(why) = ws.plan_unavailable(&prefs.agent)
            {
                self.toast(t!("composer-plan-off-to-send-this", why = why), cx);
                return;
            }
        }
        // To a computer that may be asleep, it waits for it to be woken (`machine_wake`).
        if self.machine_wake_first(follow, cx) {
            return;
        }
        // A file's path is this computer's: to a thread on another machine, the attachments go
        // there first, and the message waits for them as it is (`machine_upload`).
        let typed = state.read(cx).value().to_string();
        if self.machine_files_first(&typed, follow, window, cx) {
            cx.notify();
            return;
        }
        // Files on the strip go as `@path` mentions after what's typed, as agents read them.
        let text = with_files(&state.read(cx).value(), &self.outbox.files);
        if text.trim().is_empty() && self.outbox.paths.is_empty() && self.quotes.is_empty() {
            return;
        }
        // `/consult <models>: <message>` picks consultants (and sends, when there's a message).
        let boards = self.on_board.is_some();
        let command = (!boards).then(|| self.consult_command(&text, cx));
        let text = match command.flatten() {
            Some(Ok(Some(message))) => message,
            Some(Ok(None)) => {
                state.update(cx, |s, cx| s.set_value("", window, cx));
                self.pickers.trigger = None;
                self.consult_open = true;
                self.sync_overlay(cx);
                cx.notify();
                return;
            }
            Some(Err(why)) => {
                self.workspace.update(cx, |_, cx| {
                    cx.emit(WorkspaceEvent::Toast {
                        message: why,
                        undo: None,
                    })
                });
                return;
            }
            None => text,
        };
        // `/restate <message>` sends it asking for a restatement first. `/restate` alone, in a
        // thread under way, asks the agent to restate the thread so far; in a new thread it turns
        // that on (or off) for the first message.
        let under_way =
            self.editing.is_none() && self.workspace.read(cx).thread_in(&self.scope).is_some();
        let text = match restate_command(&text).filter(|_| !boards) {
            Some(None) if under_way => {
                self.restate = true;
                trek_core::restate::THREAD.to_string()
            }
            Some(None) => {
                state.update(cx, |s, cx| s.set_value("", window, cx));
                self.pickers.trigger = None;
                self.restate = !self.restate;
                self.sync_overlay(cx);
                cx.notify();
                return;
            }
            Some(Some(message)) => {
                self.restate = true;
                message
            }
            None => text,
        };
        // With consultants picked, the agent is told to ask them first. Picks clear once it's
        // sent (unless pinned); a message that isn't sent keeps them, and comes back as written.
        let text = crate::quotes::prepend(&self.quotes, text);
        let plain = text.clone();
        let restating =
            self.restate && !text.trim().is_empty() && !text.trim_start().starts_with('/');
        let consulting = !(self.consult.consultants.is_empty()
            || text.trim().is_empty()
            || text.trim_start().starts_with('/'));
        if consulting {
            let agent = self.workspace.read(cx).chosen_prefs_in(&self.scope).agent;
            if let Some(why) = self.workspace.read(cx).consult_unavailable(&agent) {
                self.workspace.update(cx, |_, cx| {
                    cx.emit(WorkspaceEvent::Toast {
                        message: t!("composer-consult-refused", why = why.shown()),
                        undo: None,
                    })
                });
                return;
            }
        }
        let text = if restating {
            trek_core::restate::with_restate(&text)
        } else {
            text
        };
        // An arena names its judge: the one picked, else Trek's pick.
        let mut consult = self.consult.clone();
        if consulting && consult.style == Style::Arena && consult.judge.is_none() {
            consult.judge = self.arena_judge(cx);
        }
        if let Some(why) = trek_core::orchestrate::arena_problem(&consult).filter(|_| consulting) {
            self.workspace.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Toast {
                    message: why.shown().into_owned(),
                    undo: None,
                })
            });
            return;
        }
        let text = if consulting {
            let names = self.consultant_names(|e| e.label().to_string(), cx);
            trek_core::orchestrate::consult_prompt(&text, &consult, |c| names(c))
        } else {
            text
        };
        if let Some(e) = &self.editing {
            let ws = self.workspace.read(cx);
            let why = if ws.turn_running(&e.thread) {
                Some(t!("composer-edit-while-running"))
            } else if !ws.can_rewind(&e.thread, &e.item)
                || ws.live.get(&e.thread).map_or(0, |l| l.replaced) != e.replaced
            {
                Some(t!("composer-edit-too-late"))
            } else {
                None
            };
            if let Some(message) = why {
                self.workspace.update(cx, |_, cx| {
                    cx.emit(WorkspaceEvent::Toast {
                        message: message.into(),
                        undo: None,
                    })
                });
                return;
            }
        }
        // A queued message being changed while a secret's card is up: the words may be the
        // secret, which the queue would keep and send on after the turn. They stay here.
        if self
            .queue_edit
            .as_ref()
            .is_some_and(|e| self.workspace.read(cx).asks_for_secret(&e.thread))
        {
            self.workspace.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Toast {
                    message: t!("secret-in-card"),
                    undo: None,
                })
            });
            return;
        }
        state.update(cx, |s, cx| s.set_value("", window, cx));
        self.pickers.trigger = None;
        self.sync_overlay(cx);
        let images = std::mem::take(&mut self.outbox.paths);
        self.outbox.files.clear();
        self.quotes.clear();
        self.removed_quotes.clear();
        // A queued follow-up being changed goes back in its place, not out.
        if self.send_queue_edit(&text, &images, window, cx) {
            self.note_unsent(cx);
            return;
        }
        let scope = self.scope.clone();
        // Sending starts a turn, so ask first. An edit sent again starts one anyway.
        let was_running = self.editing.is_none() && self.workspace.read(cx).turn_running_in(&scope);
        // The message goes to the agent the user picked: the move happens now, not before.
        self.workspace
            .update(cx, |ws, cx| ws.commit_switch_in(&scope, &text, cx));
        self.switch_preview_open = false;
        let sent = match self.editing.take() {
            // Sent in place of the message: the conversation goes back to just before it. What
            // the composer held before the edit comes back.
            Some(e) => {
                let restore = e.restore == Some(true)
                    && !matches!(&e.files, EditFiles::Changes(c) if c.is_empty());
                let sent = self.workspace.update(cx, |ws, cx| {
                    ws.edit_and_resend(&e.thread, &e.item, text, images.clone(), restore, cx)
                });
                let (text, images) = if sent {
                    e.draft.clone()
                } else {
                    (plain, images)
                };
                self.put_back(&text, images, None, window, cx);
                if !sent {
                    self.editing = Some(e);
                }
                sent
            }
            None => {
                self.workspace.update(cx, |ws, cx| {
                    ws.send_typed(&scope, text, images, follow, cx);
                });
                true
            }
        };
        self.after_send(window, cx);
        // Sent: it's no message in progress any more (clearing the field says nothing by itself).
        self.note_unsent(cx);
        if sent {
            self.workspace
                .update(cx, |ws, cx| ws.note_prompt_sent(&scope, was_running, cx));
        }
        if consulting && sent && !self.consult_pinned {
            self.consult.consultants.clear();
            self.consult.judge = None;
            self.consult_effort = None;
        }
        if restating && sent {
            self.restate = false;
        }
    }

    /// "Not quite…" on a restatement: the composer takes focus, and the correction is restated too.
    pub fn correct(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.restate = true;
        self.focus(window, cx);
        cx.notify();
    }

    /// A message comes back into the composer: put back by a rewind, or (`edit`: its item id) to
    /// edit and send again in its place.
    pub fn compose(
        &mut self,
        thread: &str,
        text: &str,
        images: &[PathBuf],
        edit: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.follow_route(window, cx);
        // A message sent with consultants comes back as it was written, its consultants picked
        // (and asking for a restatement again, if it did). Muse's words pick nothing.
        let mut text = text;
        if !trek_core::bots::muse_control::is_sent_again(text) {
            let (own, consult) = trek_core::orchestrate::split_consult(text);
            if let Some(c) = consult {
                self.consult = c;
            }
            let (own, restate) = trek_core::restate::split_restate(own);
            self.restate |= restate;
            text = own;
        }
        let Some(item) = edit else {
            self.restore(text, images, window, cx);
            return;
        };
        let draft = match self.editing.take() {
            Some(e) => e.draft,
            None => self.take_written(cx),
        };
        let ws = self.workspace.read(cx);
        let replaced = ws.live.get(thread).map_or(0, |l| l.replaced);
        // A message of a thread on another machine: the machine says which files sending it
        // again would put back there (`turn_preview`), and puts them back when it has them.
        if crate::machines::is_remote(thread) {
            let preview = ws.machine_turn_preview(thread, &item, trek_remote::TurnAction::Rewind);
            let check = preview.map(|preview| {
                cx.spawn(async move |this, cx| {
                    let said = preview.await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(e) = this.editing.as_mut() {
                            match said.files {
                                Ok(changes) => e.files = EditFiles::Changes(changes),
                                Err(why) => {
                                    e.restore = None;
                                    e.why_not = why;
                                    e.files = EditFiles::Changes(vec![]);
                                }
                            }
                            cx.notify();
                        }
                    });
                })
            });
            self.editing = Some(Editing {
                thread: thread.to_string(),
                item,
                restore: check.is_some().then_some(true),
                why_not: said!("composer-restore-machine-away"),
                files: EditFiles::Checking,
                draft,
                replaced,
                _check: check,
            });
            self.put_back(text, images.to_vec(), Some(text.len()), window, cx);
            self.pickers.trigger = None;
            self.sync_overlay(cx);
            self.focus(window, cx);
            cx.notify();
            return;
        }
        let checkpoint = ws.rewind_files(thread, &item);
        let why_not = ws
            .no_checkpoint(thread, &item)
            .unwrap_or(crate::workspace::NoCheckpoint::Missing)
            .explain()
            .into();
        // Which files sending it would put back (those its turns changed), found off the main thread.
        let check = checkpoint.as_ref().map(|_| {
            let files = ws.rewind_files(thread, &item);
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { files.map_or(Ok(vec![]), |f| f.changes()) })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(e) = this.editing.as_mut() {
                        e.files = match result {
                            Ok(changes) => EditFiles::Changes(changes),
                            Err(e) => EditFiles::Failed(format!("{e:#}")),
                        };
                        cx.notify();
                    }
                });
            })
        });
        self.editing = Some(Editing {
            thread: thread.to_string(),
            item,
            restore: checkpoint.is_some().then_some(true),
            why_not,
            files: EditFiles::Checking,
            draft,
            replaced,
            _check: check,
        });
        self.put_back(text, images.to_vec(), Some(text.len()), window, cx);
        self.pickers.trigger = None;
        self.sync_overlay(cx);
        self.focus(window, cx);
        cx.notify();
    }

    /// Swap drafts if the thread or draft on screen has changed since the text was typed.
    fn follow_route(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.target(cx);
        if key != self.draft_key {
            self.switch_draft(key, window, cx);
        }
    }

    /// Put away what's typed for the thread or draft that was on screen and bring back what was
    /// typed for `key`'s (nothing, if nothing was).
    fn switch_draft(&mut self, key: String, window: &mut Window, cx: &mut Context<Self>) {
        // A message being edited belongs to its thread: leaving it puts the draft it replaced back first.
        if self
            .editing
            .as_ref()
            .is_some_and(|e| format!("thread:{}", e.thread) != key)
        {
            self.cancel_edit(window, cx);
        }
        // So does a queued follow-up being changed: it goes back in its place.
        if self
            .queue_edit
            .as_ref()
            .is_some_and(|e| format!("thread:{}", e.thread) != key)
        {
            self.cancel_queue_edit(window, cx);
        }
        // A take in progress ends unconfirmed: its words don't follow into a draft put away.
        if self.voice.phase != voice::Phase::Idle {
            self.voice_step(voice::Event::Cancel, window, cx);
        }
        // So do attachments on their way to another machine: they were for the draft put away.
        if self
            .machine_upload
            .as_ref()
            .is_some_and(|u| u.target != key)
        {
            self.cancel_machine_upload(cx);
        }
        let cursor = self.input.read(cx).cursor();
        let removed_quotes = std::mem::take(&mut self.removed_quotes);
        let (text, images) = self.take_written(cx);
        let restate = std::mem::take(&mut self.restate);
        let old = std::mem::replace(&mut self.draft_key, key.clone());
        if !text.is_empty() || !images.is_empty() {
            let (scope, kept, attached) = (self.scope.clone(), text.clone(), images.clone());
            let now = cx.background_executor().now();
            self.workspace.update(cx, |ws, cx| {
                ws.note_unsent(&scope, &old, &kept, attached, now, cx)
            });
        }
        if !text.is_empty() || !images.is_empty() || restate || !removed_quotes.is_empty() {
            self.drafts.borrow_mut().insert(
                old,
                Draft {
                    removed_quotes,
                    history: Some(self.input.update(cx, |input, _| input.take_history())),
                    text,
                    cursor,
                    images,
                    restate,
                },
            );
        } else {
            self.drafts.borrow_mut().remove(&old);
        }
        let parked = self.drafts.borrow_mut().remove(&key);
        let next = parked
            .or_else(|| self.kept_for(&key, cx))
            .unwrap_or_default();
        self.pickers.trigger = None;
        self.restore_draft(next, window, cx);
        self.sync_overlay(cx);
    }

    fn restore_draft(&mut self, draft: Draft, window: &mut Window, cx: &mut Context<Self>) {
        self.restate = draft.restate;
        self.put_back(&draft.text, draft.images, Some(draft.cursor), window, cx);
        self.removed_quotes = draft.removed_quotes;
        if let Some(history) = draft.history {
            self.input
                .update(cx, |input, _| input.restore_history(history));
        }
    }

    /// Share what's put away with `other`'s composer (a split's two), and take up what's there for
    /// the thread on screen.
    /// Tab goes to `card` (the approval card of the transcript above) while one is up, instead
    /// of round the window: one press to its first button, Deny.
    pub fn reach_card(&mut self, card: crate::thread_view::CardReach) {
        self.card = Some(card);
    }

    pub fn share_drafts_with(
        &mut self,
        other: &Entity<Composer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.drafts = other.read(cx).drafts.clone();
        self.take_up_parked(window, cx);
    }

    /// Bring in what's been put away for the thread on screen, when the prompt is empty: the
    /// thread came here from the pane beside, whose composer put it away as this one looked.
    pub fn take_up_parked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.input.read(cx).value().is_empty()
            || !self.outbox.is_empty()
            || !self.quotes.is_empty()
        {
            return;
        }
        let Some(draft) = self.drafts.borrow_mut().remove(&self.draft_key) else {
            return;
        };
        self.restore_draft(draft, window, cx);
        // It's this composer's message now (`set_value` says nothing of a change): sent from
        // here, it's no message in progress, whichever pane first had it.
        self.note_unsent(cx);
        cx.notify();
    }

    /// The composer has the keyboard.
    pub fn is_focused(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle(cx).is_focused(window)
    }

    /// What has the keyboard when the composer does.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }

    /// Tell the workspace what's in the prompt, to keep for the next launch and to know someone's
    /// typing. A message being edited isn't noted: it's in the transcript, and the draft it
    /// replaced for now is what would be lost.
    fn note_unsent(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            return;
        }
        let mut text = self.written(cx);
        let mut images = self.outbox.paths.clone();
        // A queued message being changed is in the prompt, and what was there before waits to
        // come back: both are what would be lost.
        if let Some((before, before_images)) = self.held_draft() {
            if !before.is_empty() {
                if !text.is_empty() {
                    text.push_str("\n\n");
                }
                text.push_str(before);
            }
            images.extend(before_images.iter().cloned());
        }
        let (scope, key) = (self.scope.clone(), self.draft_key.clone());
        let now = cx.background_executor().now();
        self.workspace.update(cx, |ws, cx| {
            ws.note_unsent(&scope, &key, &text, images, now, cx)
        });
    }

    /// What the last run kept for `key`, once.
    fn kept_for(&mut self, key: &str, cx: &mut Context<Self>) -> Option<Draft> {
        let scope = self.scope.clone();
        let (text, images) = self
            .workspace
            .update(cx, |ws, _| ws.take_restored_message(&scope, key))?;
        Some(Draft {
            cursor: text.len(),
            text,
            images,
            ..Default::default()
        })
    }

    /// What the last run kept for what's on screen as this composer opens. Anything already typed
    /// stays: the message goes in beside it.
    fn bring_back_unsent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.draft_key.clone();
        if let Some(kept) = self.kept_for(&key, cx) {
            self.restore(&kept.text, &kept.images, window, cx);
        }
    }

    /// The bar above the prompt of a chat a quit or a crash cut off: what became of it, how it comes
    /// back, and the way to bring it back. Nothing here runs anything by itself.
    fn interrupted_bar(
        &mut self,
        id: &str,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use crate::workspace::resume::{ResumeState, how_it_resumes};
        let ws = self.workspace.read(cx);
        let offer = ws.interrupted_offer(id)?.clone();
        let how = how_it_resumes(ws.thread(id)?).shown().into_owned();
        let theme = cx.theme().clone();
        let (title, detail, tint) = match (&offer.state, offer.turn.waiting) {
            (ResumeState::Going, _) => return None,
            (ResumeState::Resuming, _) => (t!("sidebar-resuming"), how, theme.muted_foreground),
            (ResumeState::Failed(why), _) => (
                t!("sidebar-not-resumed"),
                why.shown().into_owned(),
                palette::failed(cx),
            ),
            (ResumeState::Offered, true) => (
                t!("composer-was-waiting"),
                offer
                    .turn
                    .asked
                    .clone()
                    .unwrap_or_else(|| t!("composer-question-gone")),
                palette::needs_you(cx),
            ),
            (ResumeState::Offered, false) => {
                (t!("sidebar-interrupted"), how, palette::needs_you(cx))
            }
        };
        let action = |key: &'static str, label: String, strong: bool| {
            div()
                .id(key)
                .test_support()
                .flex_none()
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .text_color(if strong {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .when(strong, |el| el.font_medium())
                .hover(|s| {
                    s.bg(theme.foreground.opacity(0.06))
                        .text_color(theme.foreground)
                })
                .child(label)
        };
        let ws = self.workspace.clone();
        let on = |f: fn(&mut Workspace, &str, &mut Context<Workspace>)| {
            let (ws, id) = (ws.clone(), id.to_string());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                ws.update(cx, |ws, cx| f(ws, &id, cx))
            }
        };
        let mut actions: Vec<AnyElement> = vec![];
        match (&offer.state, offer.turn.waiting) {
            (ResumeState::Offered, false) => {
                actions.push(
                    action("resume-thread", t!("sidebar-resume"), true)
                        .on_click(on(|ws, id, cx| ws.resume_interrupted(id, cx)))
                        .into_any_element(),
                );
                actions.push(
                    action("resume-edit", t!("composer-edit-message"), false)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.edit_resume_message(window, cx)),
                        )
                        .into_any_element(),
                );
            }
            (ResumeState::Offered, true) => actions.push(
                action("resume-thread", t!("composer-ask-again"), true)
                    .on_click(on(|ws, id, cx| ws.resume_interrupted(id, cx)))
                    .into_any_element(),
            ),
            (ResumeState::Failed(_), _) => actions.push(
                action("resume-retry", t!("sidebar-retry"), true)
                    .on_click(on(|ws, id, cx| ws.resume_interrupted(id, cx)))
                    .into_any_element(),
            ),
            _ => {}
        }
        if offer.open() {
            actions.push(
                action("resume-dismiss", t!("composer-dismiss"), false)
                    .on_click(on(|ws, id, cx| ws.dismiss_interrupted(id, cx)))
                    .into_any_element(),
            );
        }
        let resuming = offer.state == ResumeState::Resuming;
        let wash = if resuming {
            theme.foreground.opacity(0.04)
        } else {
            tint.opacity(0.07)
        };
        Some(
            v_flex()
                .id("interrupted-bar")
                .test_support()
                .mx(px(12.))
                .rounded_t(px(self.bar_corners()))
                .border_1()
                .border_b_0()
                .border_color(if resuming {
                    theme.foreground.opacity(0.1)
                } else {
                    tint.opacity(0.28)
                })
                .bg(wash)
                .text_size(px(text::BODY))
                .child(
                    h_flex()
                        .h(px(36.))
                        .pl(px(12.))
                        .pr(px(6.))
                        .gap(px(8.))
                        .child(if resuming {
                            gpui_kit::component::spinner::Spinner::new()
                                .xsmall()
                                .color(theme.muted_foreground)
                                .into_any_element()
                        } else {
                            Icon::new(crate::assets::Lucide::RotateCcwClock)
                                .small()
                                .text_color(tint)
                                .into_any_element()
                        })
                        .child(
                            div()
                                .id("interrupted-title")
                                .test_support()
                                .flex_none()
                                .font_medium()
                                .text_color(theme.foreground)
                                .child(title),
                        )
                        .child({
                            let whole = SharedString::from(detail.clone());
                            div()
                                .id("interrupted-detail")
                                .test_support()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .when(!compact, |el| el.child(detail))
                                .tip(whole.clone())
                        })
                        .children(actions),
                )
                .into_any_element(),
        )
    }

    /// The top corners of the next bar drawn above the prompt: the first is rounded as the
    /// prompt is, and any under it meets the one above square, so a stack of them reads as one.
    pub(super) fn bar_corners(&mut self) -> f32 {
        self.bars_drawn += 1;
        if self.bars_drawn == 1 {
            fluent::surface(radius::CARD)
        } else {
            0.
        }
    }

    /// "Edit message": the resume message in the prompt, to change and send like any other (the
    /// offer takes it as the resume). What's typed already stays where it is: that's what goes.
    fn edit_resume_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).value().is_empty() {
            let text = self.workspace.read(cx).resume_message();
            self.input.update(cx, |s, cx| {
                let end = text.len();
                s.set_value(text, window, cx);
                s.set_selected_range(end..end, cx);
            });
        }
        self.focus(window, cx);
        cx.notify();
    }

    /// Stop editing: what the composer held before comes back.
    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editing.take() else { return };
        let (text, images) = e.draft;
        self.put_back(&text, images, None, window, cx);
        cx.notify();
    }

    /// "Editing message" above the prompt while one is.
    fn edit_banner(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let e = self.editing.as_ref()?;
        let theme = cx.theme().clone();
        let tooltip = |text: String| {
            move |window: &mut Window, cx: &mut App| {
                gpui_kit::component::tooltip::Tooltip::new(text.clone()).build(window, cx)
            }
        };
        let restore = match (e.restore, &e.files) {
            (Some(_), EditFiles::Changes(changes)) if changes.is_empty() => ui::check_row(
                "edit-restore",
                t!("composer-restore-files"),
                false,
                true,
                cx,
            )
            .tooltip(tooltip(t!("composer-restore-unchanged"))),
            (Some(on), files) => {
                // What sending it puts back, before it's sent: restoring reverts edits made since
                // (yours too) and removes files created since.
                let (label, tip) = match files {
                    EditFiles::Checking => (
                        t!("composer-restore-files"),
                        t!("composer-restore-checking"),
                    ),
                    EditFiles::Failed(why) => (
                        t!("composer-restore-files"),
                        t!("composer-restore-unchecked", why = why),
                    ),
                    EditFiles::Changes(changes) => {
                        let mut tip = String::from(t!("composer-restore-tip"));
                        for f in changes
                            .iter()
                            .filter(|f| {
                                !matches!(
                                    f.change,
                                    trek_core::checkpoint::Change::Nested
                                        | trek_core::checkpoint::Change::Kept
                                )
                            })
                            .take(FILES_LISTED)
                        {
                            tip.push('\n');
                            tip.push_str(&match f.change {
                                trek_core::checkpoint::Change::Added => {
                                    t!("composer-restore-deletes", path = &f.path)
                                }
                                trek_core::checkpoint::Change::Deleted => {
                                    t!("composer-restore-brings-back", path = &f.path)
                                }
                                _ => t!("composer-restore-reverts", path = &f.path),
                            });
                        }
                        let n = changes
                            .iter()
                            .filter(|f| {
                                !matches!(
                                    f.change,
                                    trek_core::checkpoint::Change::Nested
                                        | trek_core::checkpoint::Change::Kept
                                )
                            })
                            .count();
                        if n > FILES_LISTED {
                            tip.push('\n');
                            tip.push_str(&t!("composer-restore-more", count = n - FILES_LISTED));
                        }
                        (t!("composer-restore-count", n = n), tip)
                    }
                };
                ui::check_row("edit-restore", label, on, false, cx)
                    .tooltip(tooltip(tip))
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(e) = this.editing.as_mut() {
                            e.restore = e.restore.map(|on| !on);
                        }
                        cx.notify();
                    }))
            }
            (None, _) => ui::check_row(
                "edit-restore",
                t!("composer-restore-files"),
                false,
                true,
                cx,
            )
            .tooltip(tooltip(e.why_not.shown().into_owned())),
        };
        Some(
            h_flex()
                .id("edit-banner")
                .test_support()
                .px(px(look::PAD))
                .pt(px(8.))
                .gap(px(8.))
                .text_size(px(text::BODY))
                .text_color(theme.muted_foreground)
                .child(Icon::new(crate::assets::Lucide::Pencil).xsmall())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(t!("composer-editing")),
                )
                .child(restore)
                .child(
                    gpui_kit::component::button::Button::new("edit-cancel")
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::Close).text_color(theme.muted_foreground))
                        .tooltip(t!("composer-edit-cancel"))
                        .on_click(cx.listener(|this, _, window, cx| this.cancel_edit(window, cx))),
                )
                .into_any_element(),
        )
    }

    /// Open the context card over its ring (the title bar's hub asks for it). The ring shows
    /// while the card is open, however little of the window is used.
    pub fn open_context_card(&mut self, cx: &mut Context<Self>) {
        if !self.context_open {
            self.context_card_toggled(true, cx);
        }
    }

    /// The context card opened or closed.
    fn context_card_toggled(&mut self, open: bool, cx: &mut Context<Self>) {
        self.context_open = open;
        // Closed after a compaction finished: its result has been seen, and the ring
        // goes back to showing only past `QUIET`.
        if !open
            && matches!(
                self.compact,
                crate::context_popover::Compact::Freed { .. }
                    | crate::context_popover::Compact::Unchanged { .. }
            )
        {
            self.compact = crate::context_popover::Compact::Idle;
        }
        if open {
            // A compaction reported before the context moved on is old news.
            let used = self
                .workspace
                .read(cx)
                .thread_id_in(&self.scope)
                .and_then(|id| self.workspace.read(cx).live.get(id).and_then(|l| l.context))
                .map(|c| c.0);
            let before = match self.compact {
                crate::context_popover::Compact::Freed { before, .. }
                | crate::context_popover::Compact::Unchanged { before } => Some(before),
                _ => None,
            };
            if before.is_some_and(|before| used.is_some_and(|used| used > before)) {
                self.compact = crate::context_popover::Compact::Idle;
            }
            self.workspace.update(cx, |ws, cx| {
                ws.read_chosen_usage(&ws.chosen_prefs_in(&self.scope), cx);
            });
        }
        cx.notify();
    }

    /// The context ring, and the card it opens: what fills the window, the plan's limits, and
    /// Compact now.
    fn context_card(&mut self, used: u64, window: u64, cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity().downgrade();
        Popover::new("context-card")
            // Above the ring, right-aligned with it.
            .anchor(Anchor::BottomRight)
            .offset(px(8.))
            .appearance(false)
            .open(self.context_open)
            .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                this.context_card_toggled(*open, cx);
            }))
            .trigger(crate::context_popover::RingTrigger::new(
                used,
                window,
                // A turn of `/compact` shows on the ring as a folding arrow.
                matches!(
                    self.compact,
                    crate::context_popover::Compact::Running { .. }
                ),
            ))
            // Gathered only while the card is open: the transcript is walked to estimate its
            // share, which is no work to do on every keystroke behind a closed card.
            .content(move |_, win, cx| match me.upgrade() {
                Some(composer) => {
                    let card = {
                        let composer = composer.read(cx);
                        let ws = composer.workspace.read(cx);
                        let (used, window) = ws
                            .thread_id_in(&composer.scope)
                            .and_then(|id| ws.live.get(id))
                            .and_then(|l| l.context)
                            .unwrap_or((used, window));
                        crate::context_popover::Card::of(
                            ws,
                            &composer.scope,
                            ws.thread_in(&composer.scope),
                            used,
                            window,
                            composer.compact.clone(),
                        )
                    };
                    card.render(me.clone(), win, cx)
                }
                None => div().into_any_element(),
            })
            .into_any_element()
    }

    /// A finished PR/release chip lingers a few seconds, then fades (`pr_card::chip_until`);
    /// nothing else may redraw the composer then, so it asks for a redraw when the fade starts.
    fn redraw_when_chip_goes(&mut self, cx: &mut Context<Self>) {
        let until = {
            let ws = self.workspace.read(cx);
            ws.thread_id_in(&self.scope)
                .and_then(|id| ws.pr_chip(id))
                .and_then(|card| crate::pr_card::chip_until(&card))
                // From the start of the fade, which then asks for its own frames.
                .map(|until| until - crate::pr_card::Phase::CHIP_FADE_MS)
        };
        let now = crate::pr_card::now_ms();
        let Some(until) = until.filter(|until| *until > now) else {
            self._chip_expiry = None;
            return;
        };
        if self
            ._chip_expiry
            .as_ref()
            .is_some_and(|(at, _)| *at == until)
        {
            return;
        }
        let wait = std::time::Duration::from_millis((until - now) as u64 + 50);
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        });
        self._chip_expiry = Some((until, task));
    }

    /// The row the reference floats over the composer's top right: the changes chip
    /// ("4 files +128 −36 ■■■■□"), then Create PR (a dark action pill, "◌ Creating PR" once
    /// clicked) or the status chip of the newest PR, run or release card ("● #128 3 conflicts").
    /// A finished chip holds a few seconds and fades (`pr_card::chip_until`); a failure stays
    /// until the next message is sent.
    fn chip_row(
        &mut self,
        running: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        use crate::pr_card::{self, Kind, Phase};
        let compact_offer = {
            let ws = self.workspace.read(cx);
            let id = ws.thread_id_in(&self.scope)?.to_string();
            self.compact_chip_offer(&id, cx).map(|o| (id, o))
        };
        let thread = (self.workspace.read(cx).thread_id_in(&self.scope))?.to_string();
        let (id, keyed, turn_end, files, can_open_pr) = {
            let ws = self.workspace.read(cx);
            let id = thread.clone();
            // An approval, question or plan card sits right above the composer (the thread's
            // live footer), as does the one about a project's own setup; the row would lie over
            // its buttons, so it waits for the answer.
            if ws.live.get(&id).is_some_and(|l| !l.permissions.is_empty())
                || ws.setup_card_over(&self.scope)
            {
                return None;
            }
            let keyed = ws.pr_chip_keyed(&id);
            // What the agent last changed: the newest turn that changed files (its "Edited N
            // files" card), as the reference's "4 files +128 −36".
            let turn = ws.live.get(&id).and_then(|live| {
                live.items
                    .iter()
                    .enumerate()
                    .rev()
                    .filter(|(_, item)| matches!(item, trek_core::store::Item::TurnEnd { .. }))
                    .find_map(|(ix, _)| {
                        let changes = ws.turn_changes(&id, ix).filter(|c| !c.files.is_empty())?;
                        Some((live.items.id_at(ix)?.to_string(), changes))
                    })
            });
            let (turn_end, files): (Option<String>, Vec<(u32, u32)>) = match turn {
                Some((end, c)) => (
                    Some(end),
                    c.files.iter().map(|f| (f.added, f.removed)).collect(),
                ),
                None => (None, vec![]),
            };
            let can_open_pr = ws.git_in(&self.scope).is_some_and(|g| {
                g.is_repo && g.branch.is_some() && !g.on_default() && (g.changed > 0 || g.ahead > 0)
            });
            (id, keyed, turn_end, files, can_open_pr)
        };
        let now = pr_card::now_ms();
        let has_pr = keyed.as_ref().is_some_and(|(_, c)| c.kind == Kind::Pr);
        if self.creating_pr && (has_pr || !running) {
            self.creating_pr = false;
        }
        // What's failing is on the bar above the card (`checks_bar`): the chip would only say it
        // again, on top of the bar's actions. What else this row has floats above the bar.
        let checks_bar_up = self.workspace.read(cx).pr_checks_bar_up(&id);
        // The status chip, unless it's done and gone, or moved on from.
        let status = keyed.filter(|(key, card)| {
            pr_card::chip_shown(card, now)
                && self.chip_dismissed.as_ref() != Some(&(key.clone(), card.phase))
                && !(checks_bar_up && card.kind == Kind::Pr)
        });
        let creating = self.creating_pr
            || status
                .as_ref()
                .is_some_and(|(_, c)| c.kind == Kind::Pr && c.number.is_none());

        // Fades: in as a state arrives (`motion::FADE`), out at the end of a finished chip's linger.
        // Without motion it's there at once, and gone at the end of its linger.
        let mut moving = false;
        let fades = crate::motion::enabled(cx);
        let opacity = status.as_ref().map_or(1., |(key, card)| {
            let fresh = self
                .chip_since
                .as_ref()
                .is_none_or(|(k, p, _)| k != key || *p != card.phase);
            if fresh {
                self.chip_since = Some((key.clone(), card.phase, std::time::Instant::now()));
            }
            let since = self.chip_since.as_ref().map_or(0., |(.., at)| {
                at.elapsed().as_secs_f32()
                    / crate::motion::scaled(crate::motion::FADE)
                        .as_secs_f32()
                        .max(0.001)
            });
            let left = pr_card::chip_until(card).map_or(1., |until| {
                ((until - now) as f32 / Phase::CHIP_FADE_MS as f32).clamp(0., 1.)
            });
            let o = if fades {
                since.min(1.).min(left)
            } else if left > 0. {
                1.
            } else {
                0.
            };
            moving = o < 1.;
            o
        });
        if moving && fades {
            window.request_animation_frame();
        }
        let merged = status
            .as_ref()
            .is_some_and(|(_, c)| c.phase == Phase::Merged);

        let changes = (!files.is_empty() && !merged).then(|| {
            let (added, removed) = files
                .iter()
                .fold((0u32, 0u32), |(a, r), (fa, fr)| (a + fa, r + fr));
            // Its caret opens that turn's diff, as the card's Review does.
            let ws = self.workspace.clone();
            let scope = self.scope.clone();
            let (thread, end) = (id.clone(), turn_end.clone().unwrap_or_default());
            changes_chip(
                files.len(),
                added,
                removed,
                move |_, _, cx| {
                    let (thread, end) = (thread.clone(), end.clone());
                    ws.update(cx, |ws, cx| {
                        // Another machine's git isn't here to ask: its card lists the files.
                        if crate::machines::is_remote(&thread) {
                            let end = crate::workspace::ItemRef::Id(end);
                            return ws.reveal_in(&scope, end, cx);
                        }
                        cx.emit(crate::workspace::WorkspaceEvent::ShowTurnDiff {
                            thread,
                            end,
                            path: None,
                        })
                    });
                },
                cx,
            )
        });
        let action: Option<AnyElement> = if creating {
            Some(main_chip(
                "create-pr",
                true,
                t!("composer-pr-creating"),
                None,
                cx,
            ))
        } else if let Some((_, card)) = status.as_ref() {
            Some(pr_card::status_chip(card, opacity, cx))
        } else if can_open_pr && !has_pr && !running {
            let ws = self.workspace.clone();
            let me = cx.entity().downgrade();
            Some(main_chip(
                "create-pr",
                false,
                t!("composer-pr-create"),
                Some(Box::new(move |_, _, cx| {
                    let id = id.clone();
                    let _ = me.update(cx, |this, cx| {
                        this.creating_pr = true;
                        cx.notify();
                    });
                    ws.update(cx, |ws, cx| {
                        ws.send_to(&id, "Create PR".to_string(), vec![], cx)
                    });
                })),
                cx,
            ))
        } else {
            None
        };
        let compact_chip = compact_offer.map(|(id, o)| self.compact_chip(&id, &o, cx));
        let muse_chip = self.muse_chip(&thread, cx);
        if changes.is_none() && action.is_none() && compact_chip.is_none() && muse_chip.is_none() {
            return None;
        }
        Some(
            h_flex()
                .id("composer-chips")
                .test_support()
                .absolute()
                .bottom_full()
                .right_0()
                .pb(px(8.))
                .mb(px(self.strip_above))
                .gap(px(6.))
                .items_center()
                .children(muse_chip)
                .children(compact_chip)
                .children(changes)
                .children(action)
                .into_any_element(),
        )
    }

    /// Compact now: send the agent's own `/compact`, then watch its context reports for what it
    /// freed. The card says what happened; nothing is assumed when the agent says nothing.
    pub(crate) fn compact_now(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.compact,
            crate::context_popover::Compact::Running { .. }
        ) {
            return;
        }
        let (id, before) = {
            let ws = self.workspace.read(cx);
            let Some(id) = ws.thread_id_in(&self.scope).map(str::to_string) else {
                return;
            };
            if ws.turn_running(&id) || ws.held_back(&id) {
                return;
            }
            let Some(before) = ws.live.get(&id).and_then(|l| l.context).map(|c| c.0) else {
                return;
            };
            (id, before)
        };
        self.workspace.update(cx, |ws, cx| {
            ws.send_to(&id, "/compact".to_string(), vec![], cx)
        });
        self.compact_gen += 1;
        self.compact = crate::context_popover::Compact::Running {
            generation: self.compact_gen,
            before,
        };
        cx.notify();
        self._compact_watch = Some(cx.spawn(async move |this, cx| {
            let mut saw_turn = false;
            // Five minutes: longer than a compaction takes, short enough to stop watching.
            for _ in 0..600 {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(500))
                    .await;
                let done = this
                    .update(cx, |this, cx| {
                        let (used, running) = {
                            let ws = this.workspace.read(cx);
                            let used = ws.live.get(&id).and_then(|l| l.context).map(|c| c.0);
                            (used, ws.turn_running(&id))
                        };
                        match used {
                            Some(used) if used < before => {
                                this.compact = crate::context_popover::Compact::Freed {
                                    tokens: before - used,
                                    before,
                                };
                                cx.notify();
                                true
                            }
                            // Its turn is over and the context only grew: the agent answered
                            // rather than compacted.
                            Some(used) if !running && used > before => {
                                this.compact =
                                    crate::context_popover::Compact::Unchanged { before };
                                cx.notify();
                                true
                            }
                            _ if saw_turn && !running => {
                                this.compact =
                                    crate::context_popover::Compact::Unchanged { before };
                                cx.notify();
                                true
                            }
                            _ => {
                                saw_turn |= running;
                                false
                            }
                        }
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if matches!(
                    this.compact,
                    crate::context_popover::Compact::Running { .. }
                ) {
                    this.compact = crate::context_popover::Compact::Unchanged { before };
                    cx.notify();
                }
            });
        }));
    }

    /// The bar above the prompt while the thread is paused at a usage limit: when it resets, what
    /// happens then, and the ways on (resume at the reset, snooze until it, another agent). The
    /// messages waiting for the reset are listed under it.
    fn limit_bar(&mut self, id: &str, compact: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ws = self.workspace.read(cx);
        let pause = ws.pause(id)?.clone();
        if ws.turn_running(id) {
            return None;
        }
        let now = ws.now();
        let snoozed = ws
            .thread(id)
            .and_then(|t| t.snoozed_until)
            .is_some_and(|u| u > now);
        // The countdown moves on its own: redraw this view (not the window) twice a minute.
        if self.limit_tick.is_none() {
            self.limit_tick = Some(cx.spawn(async move |this, cx| {
                loop {
                    // Waiting for the connection, the next try is seconds or minutes off.
                    let every = this.update(cx, |this, cx| {
                        let ws = this.workspace.read(cx);
                        let offline = ws
                            .thread_id_in(&this.scope)
                            .is_some_and(|id| ws.pause(id).is_some_and(|p| p.offline));
                        if offline { 5 } else { 30 }
                    });
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(every.unwrap_or(30)))
                        .await;
                    let paused = this.update(cx, |this, cx| {
                        let ws = this.workspace.read(cx);
                        let paused = ws
                            .thread_id_in(&this.scope)
                            .is_some_and(|id| ws.pause(id).is_some());
                        if paused {
                            cx.notify();
                        } else {
                            this.limit_tick = None;
                        }
                        paused
                    });
                    if !paused.unwrap_or(false) {
                        break;
                    }
                }
            }));
        }
        if pause.offline {
            return Some(self.offline_bar(id, &pause, compact, now, cx));
        }
        let theme = cx.theme().clone();
        let tone = crate::limit_bar::pause_tint(pause.cleared, pause.wrapped, cx);
        // Another account of the agent with room: the quickest way on, and the user's to take. The
        // bar says less of the rest then, so there's still room for when the limit resets.
        let next = self.workspace.read(cx).next_account(id);
        let offered = next.is_some();
        let when = |at: i64| {
            let clock = crate::time::reset_clock(at, now);
            let clock = clock.shown();
            if compact || offered {
                clock.into()
            } else {
                let countdown = crate::time::countdown(at, now);
                t!("composer-limit-clock", clock = clock, countdown = countdown)
            }
        };
        // Stopped ahead of the limit, as Trek asked, rather than by it.
        let title = if pause.cleared {
            t!("composer-limit-reset")
        } else if pause.wrapped {
            t!("composer-limit-wrapped")
        } else {
            t!("composer-limit-reached")
        };
        let detail = match (pause.resets_at, pause.resume) {
            (Some(at), true) => t!(
                "composer-limit-resumes",
                when = when(at + trek_core::limit::RESUME_GRACE_MS)
            ),
            (Some(at), false) => t!("composer-limit-resets", when = when(at)),
            (None, _) if pause.cleared => t!("composer-limit-ready"),
            (None, _) => t!("context-reset-unknown"),
        };
        let action = |key: &'static str, label: SharedString, strong: bool| {
            div()
                .id(key)
                .test_support()
                .flex_none()
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .text_color(if strong {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .when(strong, |el| el.font_medium())
                .hover(|s| {
                    s.bg(theme.foreground.opacity(0.06))
                        .text_color(theme.foreground)
                })
                .child(label)
        };
        let ws = self.workspace.clone();
        let on = |f: fn(&mut Workspace, &str, &mut Context<Workspace>)| {
            let (ws, id) = (ws.clone(), id.to_string());
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                ws.update(cx, |ws, cx| f(ws, &id, cx))
            }
        };
        let mut actions: Vec<AnyElement> = vec![];
        if let Some(next) = next {
            let (ws, id, account) = (self.workspace.clone(), id.to_string(), next.id.clone());
            actions.push(
                action(
                    "limit-continue",
                    t!("composer-limit-continue", account = next.label.shown()).into(),
                    true,
                )
                .tip(t!("composer-limit-continue-tip"))
                .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    ws.update(cx, |ws, cx| {
                        ws.pick_continue_on_account(&id, account.clone(), cx)
                    })
                })
                .into_any_element(),
            );
        }
        match (pause.resets_at.is_some(), pause.resume) {
            (true, false) => actions.push(
                action("limit-resume", t!("composer-limit-resume").into(), true)
                    .on_click(on(|ws, id, cx| ws.resume_at_reset(id, cx)))
                    .into_any_element(),
            ),
            (true, true) => actions.push(
                action("limit-cancel", t!("connections-cancel").into(), false)
                    .on_click(on(|ws, id, cx| ws.cancel_resume(id, cx)))
                    .into_any_element(),
            ),
            (false, _) => actions.push(
                action(
                    "limit-retry",
                    if pause.cleared {
                        t!("sidebar-resume")
                    } else {
                        t!("connections-try-again")
                    }
                    .into(),
                    true,
                )
                .on_click(on(|ws, id, cx| ws.end_pause(id, true, cx)))
                .into_any_element(),
            ),
        }
        if pause.resets_at.is_some() && !snoozed && !offered {
            let label = if compact {
                t!("composer-snooze")
            } else {
                t!("composer-snooze-until-reset")
            };
            actions.push(
                action("limit-snooze", label.into(), false)
                    .on_click(on(|ws, id, cx| ws.snooze_until_reset(id, cx)))
                    .into_any_element(),
            );
        }
        actions.push(
            action(
                "limit-switch",
                if compact || offered {
                    t!("composer-switch")
                } else {
                    t!("composer-switch-agent")
                }
                .into(),
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| {
                pickers::open_model_menu(this, cx);
            }))
            .into_any_element(),
        );
        // Without a reset time, nothing sends them on its own: "Try again" (or the next message) does.
        let waits_for = if pause.resets_at.is_some() {
            t!("composer-queued-for-reset")
        } else {
            t!("composer-queued-for-retry")
        };
        // Drawn from here on: its place in the stack of bars.
        let corners = self.bar_corners();
        let in_line = pause.queued.len();
        let queued = pause.queued.iter().enumerate().map(|(ix, q)| {
            let ws = self.workspace.clone();
            let id = id.to_string();
            let moved = |to: usize| {
                let (ws, id) = (ws.clone(), id.clone());
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    ws.update(cx, |ws, cx| ws.move_queued_for_reset(&id, ix, to, cx))
                }
            };
            let text = if q.text.trim().is_empty() {
                t!("composer-images", count = q.images.len())
            } else {
                q.words().lines().next().unwrap_or_default().to_string()
            };
            h_flex()
                .id(("limit-queued", ix))
                .test_support()
                .group("limit-queued")
                .h(px(28.))
                .px(px(12.))
                .gap(px(8.))
                .border_t_1()
                .border_color(theme.foreground.opacity(0.07))
                .child(
                    Icon::new(crate::assets::Lucide::Clock)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(theme.foreground.opacity(0.85))
                        .child(text),
                )
                .children(q.from.as_ref().map(|f| {
                    let id = ("limit-queued-from", ix);
                    queue::sender_label(id, &f.name, theme.muted_foreground)
                }))
                .child(div().flex_1())
                .when(!compact, |el| {
                    el.child(
                        div()
                            .flex_none()
                            .text_color(theme.muted_foreground)
                            .child(waits_for.clone()),
                    )
                })
                // The way to reorder them, with the pointer on the row.
                .child(
                    h_flex()
                        .flex_none()
                        .invisible()
                        .group_hover("limit-queued", |s| s.visible())
                        .when(ix > 0, |el| {
                            el.child(
                                gpui_kit::component::button::Button::new(("limit-queued-up", ix))
                                    .ghost()
                                    .xsmall()
                                    .icon(
                                        Icon::new(IconName::ArrowUp)
                                            .text_color(theme.muted_foreground),
                                    )
                                    .tooltip(t!("composer-move-up"))
                                    .on_click(moved(ix - 1)),
                            )
                        })
                        .when(ix + 1 < in_line, |el| {
                            el.child(
                                gpui_kit::component::button::Button::new(("limit-queued-down", ix))
                                    .ghost()
                                    .xsmall()
                                    .icon(
                                        Icon::new(IconName::ArrowDown)
                                            .text_color(theme.muted_foreground),
                                    )
                                    .tooltip(t!("composer-move-down"))
                                    .on_click(moved(ix + 1)),
                            )
                        }),
                )
                .child(
                    gpui_kit::component::button::Button::new(("limit-unqueue", ix))
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::Close).text_color(theme.muted_foreground))
                        .tooltip(t!("composer-limit-unqueue"))
                        .on_click(move |_, _, cx| {
                            ws.update(cx, |ws, cx| ws.unqueue_for_reset(&id, ix, cx))
                        }),
                )
                .into_any_element()
        });
        Some(
            v_flex()
                .id("limit-bar")
                .test_support()
                .mx(px(12.))
                .rounded_t(px(corners))
                .border_1()
                .border_b_0()
                .border_color(tone.opacity(0.28))
                .bg(tone.opacity(0.07))
                .text_size(px(text::BODY))
                .child(
                    h_flex()
                        .h(px(36.))
                        .pl(px(12.))
                        .pr(px(6.))
                        .gap(px(8.))
                        .child(
                            Icon::new(crate::assets::Lucide::Gauge)
                                .small()
                                .text_color(tone),
                        )
                        .child(
                            div()
                                .flex_none()
                                .font_medium()
                                .text_color(theme.foreground)
                                .child(title),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(detail),
                        )
                        .children(actions),
                )
                .children(queued)
                .into_any_element(),
        )
    }

    /// The bar above the prompt while the network has the thread paused (`workspace::recover`):
    /// when Trek tries again. "Try now" goes at once; "Stop" leaves the turn where it stopped.
    fn offline_bar(
        &mut self,
        id: &str,
        pause: &trek_core::limit::Pause,
        compact: bool,
        now: i64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let tone = palette::caution(cx);
        let next = trek_core::recover::trying_again(pause.resets_at, now);
        let mut detail = next.shown().into_owned();
        if !pause.queued.is_empty() {
            detail.push_str(" · ");
            detail.push_str(&t!("composer-offline-queued", count = pause.queued.len()));
        }
        if !compact && pause.tries > 0 {
            detail.push_str(" · ");
            detail.push_str(&t!("composer-offline-tries", count = pause.tries));
        }
        let action = |key: &'static str, label: String, strong: bool| {
            div()
                .id(key)
                .test_support()
                .flex_none()
                .h(px(24.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(fluent::control(radius::CONTROL)))
                .cursor_pointer()
                .text_color(if strong {
                    theme.foreground
                } else {
                    theme.muted_foreground
                })
                .when(strong, |el| el.font_medium())
                .hover(|s| {
                    s.bg(theme.foreground.opacity(0.06))
                        .text_color(theme.foreground)
                })
                .child(label)
        };
        let (ws, thread) = (self.workspace.clone(), id.to_string());
        let try_now = action("offline-retry", t!("composer-offline-try-now"), true).on_click(
            move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                ws.update(cx, |ws, cx| ws.retry_offline_now(&thread, cx))
            },
        );
        let (ws, thread) = (self.workspace.clone(), id.to_string());
        let stop = action("offline-stop", t!("composer-stop"), false)
            .tip(t!("composer-offline-stop-tip"))
            .on_click(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                ws.update(cx, |ws, cx| ws.interrupt(&thread, cx))
            });
        let corners = self.bar_corners();
        v_flex()
            .id("limit-bar")
            .test_support()
            .mx(px(12.))
            .rounded_t(px(corners))
            .border_1()
            .border_b_0()
            .border_color(tone.opacity(0.28))
            .bg(tone.opacity(0.07))
            .text_size(px(text::BODY))
            .child(
                h_flex()
                    .h(px(36.))
                    .pl(px(12.))
                    .pr(px(6.))
                    .gap(px(8.))
                    .child(
                        Icon::new(crate::assets::Lucide::Wifi)
                            .small()
                            .text_color(tone),
                    )
                    .child(
                        div()
                            .flex_none()
                            .font_medium()
                            .text_color(theme.foreground)
                            .child(t!("composer-offline")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(detail),
                    )
                    .child(try_now)
                    .child(stop),
            )
            .into_any_element()
    }

    /// Tell the workspace whether one of our popovers is open over the tools panel (native views
    /// hide under it). Only the main window has native views. The `/`, `@` and `$` list isn't
    /// one: it sits over the composer, in the thread's column, and stays up as long as the draft
    /// has its word at the caret, so counting it left the Browser's page hidden (black) while a
    /// draft held a path or a mention.
    fn sync_overlay(&self, cx: &mut Context<Self>) {
        // The board's box is over pages that run in web views.
        if !self.scope.in_main_window() && self.scope != Scope::Design {
            return;
        }
        let open = self.pickers.model_open
            || self.pickers.access_open
            || self.consult_open
            || self.stop_open;
        self.workspace.update(cx, |ws, cx| {
            if ws.overlay_open != open {
                ws.overlay_open = open;
                cx.notify();
            }
        });
    }

    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Where the caret is in the prompt's text, in bytes.
    #[cfg(any(test, feature = "test-support"))]
    pub fn caret(&self, cx: &App) -> usize {
        self.input.read(cx).cursor()
    }

    /// Whether the prompt has the keys (the capture build's `plugin-keys`).
    #[cfg(feature = "shots")]
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.input.read(cx).focus_handle(cx).is_focused(window)
    }

    /// The open picker's rows, by label.
    #[cfg(any(test, feature = "test-support"))]
    pub fn picks(&self, cx: &App) -> Vec<String> {
        pickers::picker_items(self, cx)
            .into_iter()
            .map(|i| i.label)
            .collect()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn slash_completion(&self, cx: &App) -> (Option<String>, usize, usize) {
        let s = self.input.read(cx);
        (pickers::slash_ghost(self, cx), s.tokens().len(), s.cursor())
    }

    /// The consultants picked for the next message (`agent/model/effort`), and whether they stay.
    #[cfg(any(test, feature = "test-support"))]
    pub fn consultants(&self) -> (Vec<String>, bool) {
        (
            self.consult
                .consultants
                .iter()
                .map(Consultant::key)
                .collect(),
            self.consult_pinned,
        )
    }

    /// Whether the next message asks for a restatement first.
    #[cfg(any(test, feature = "test-support"))]
    pub fn restating(&self) -> bool {
        self.restate
    }

    /// The judge an arena sent now would name.
    #[cfg(any(test, feature = "test-support"))]
    pub fn judge(&self, cx: &App) -> Option<String> {
        self.arena_judge(cx).map(|j| j.key())
    }

    /// Images attached to the next message, and how many are still being saved.
    #[cfg(any(test, feature = "test-support"))]
    pub fn attached(&self) -> (Vec<PathBuf>, usize) {
        (self.outbox.paths.clone(), self.outbox.saving)
    }

    /// The other files on the strip (tiles), in order.
    #[cfg(any(test, feature = "test-support"))]
    pub fn attached_files(&self) -> Vec<PathBuf> {
        self.outbox.files.clone()
    }

    /// What sending now would send as text: what's typed, the files mentioned after it.
    #[cfg(any(test, feature = "test-support"))]
    pub fn written_text(&self, cx: &App) -> String {
        self.written(cx)
    }

    /// A snapshot is waiting on Snipping Tool.
    #[cfg(any(test, feature = "test-support"))]
    pub fn snapshot_waiting(&self) -> bool {
        self.screenclip.is_some()
    }

    /// Send what's typed as an aside: to a side chat beside this study session, open in the
    /// tools panel, so the session's question stays unanswered.
    fn send_aside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().trim().to_string();
        let Some(thread) = self
            .workspace
            .read(cx)
            .thread_id_in(&self.scope)
            .map(str::to_string)
        else {
            return;
        };
        if text.is_empty() {
            return;
        }
        let started = self
            .workspace
            .update(cx, |ws, cx| ws.study_aside(&thread, &text, cx));
        if started {
            self.set_text("", window, cx);
        }
    }

    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| s.set_value(text, window, cx));
    }

    /// Height at the last layout (zero before the first).
    pub fn height(&self) -> Pixels {
        self.height.get()
    }

    /// The composer as a window lays it out: cached at its last height on frames where it didn't
    /// change (the working animation's frames, chiefly), laid out from its content when it did.
    /// `changed` is the window's flag, set when the composer notifies and cleared here.
    ///
    /// Under a strip of background tasks it's [`Composer::element_under`].
    pub fn element(composer: &Entity<Composer>, changed: &mut bool, cx: &App) -> AnyElement {
        let height = composer.read(cx).height();
        if std::mem::take(changed) || height <= px(0.) {
            return composer.clone().into_any_element();
        }
        composer
            .clone()
            .cached(StyleRefinement::default().w_full().flex_none().h(height))
            .into_any_element()
    }

    /// [`Composer::element`] right under `strip`. The chips float up from the composer's card, out
    /// of the layout, to just where the strip is laid out: they're told how tall it is, and stand
    /// above it.
    pub fn element_under(
        composer: &Entity<Composer>,
        strip: &Entity<crate::background_strip::BackgroundStrip>,
        changed: &mut bool,
        cx: &mut App,
    ) -> AnyElement {
        let height = strip.read(cx).height();
        if composer.read(cx).strip_above != height {
            composer.update(cx, |composer, _| composer.strip_above = height);
            *changed = true;
        }
        Self::element(composer, changed, cx)
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Stop's menu has the keys: it's drawn a frame after it opens over a draft, and what the
        // window finds unfocused meanwhile would come here. Closing, it gives them back.
        if self.stop_open {
            return;
        }
        let handle = self.input.read(cx).focus_handle(cx);
        handle.focus(window, cx);
    }

    /// Insert text at the cursor (on its own line if the cursor is mid-text) and focus the composer.
    pub fn insert_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.follow_route(window, cx);
        self.input.update(cx, |s, cx| {
            let value = s.value().to_string();
            let cursor = s.cursor().min(value.len());
            let needs_break = cursor > 0 && !value[..cursor].ends_with('\n');
            let text = if needs_break {
                format!("\n{text}")
            } else {
                text.to_string()
            };
            s.insert(text, window, cx);
        });
        self.focus(window, cx);
        cx.notify();
    }

    /// The mic button: open voice mode (a take), or confirm the one that's open.
    pub fn dictate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.voice_step(voice::Event::Mic, window, cx);
    }

    /// Move voice mode on (`voice::Voice::step`) and do what that calls for.
    pub fn voice_step(&mut self, event: voice::Event, window: &mut Window, cx: &mut Context<Self>) {
        let effect = self.voice.step(event);
        if effect.agree {
            dictate::agree();
        }
        if effect.ask {
            self.ask_to_dictate(window, cx);
        }
        if effect.abandon {
            dictate::abandon();
        }
        if effect.finish {
            if let Some(d) = self.dictation.as_mut() {
                d.finish();
            }
            // A live take has its words on screen already: if the recognizer is slow to settle
            // them, they go in as shown (after as long as the take says its last pass may take).
            if self.voice.live {
                let grace = self.dictation.as_ref().map_or(voice::GRACE, |d| d.grace());
                self.voice_tasks
                    .push(cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(grace).await;
                        let _ = this.update_in(cx, |c, window, cx| {
                            c.voice_step(voice::Event::GraceOver, window, cx)
                        });
                    }));
            }
        }
        if effect.end {
            self.dictation = None;
            // Not dropped here: this can run inside one of them (the listener's own update).
            let tasks = std::mem::take(&mut self.voice_tasks);
            cx.spawn(async move |_, _| drop(tasks)).detach();
            if let Some(text) = effect.commit.as_deref() {
                self.insert_dictated(text, effect.heard.as_deref(), window, cx);
            } else if self.voice_focus.is_focused(window) {
                self.focus(window, cx);
            }
        }
        if effect.count_down {
            if self.may_send_said(window, cx) {
                self.count_down(window, cx);
            } else {
                self.voice.step(voice::Event::Cancel);
            }
        }
        if effect.send {
            let input = self.input.clone();
            self.submit(input, window, cx);
        }
        if let Some(message) = effect.toast {
            let pane = voice::privacy_pane(&message);
            let message = message.shown().into_owned();
            match pane {
                Some(permission) => self.workspace.update(cx, |_, cx| {
                    cx.emit(WorkspaceEvent::Toast {
                        message,
                        undo: Some(crate::workspace::UndoAction::OpenPrivacy(permission)),
                    })
                }),
                None => self.toast(message, cx),
            }
        }
        cx.notify();
    }

    /// "Send it" may send here: someone is looking, it isn't an older message being changed,
    /// which would take the conversation back to it, and no other computer has the thread.
    fn may_send_said(&self, window: &Window, cx: &App) -> bool {
        (window.is_window_active() || crate::mascot::force_active())
            && self.editing.is_none()
            && self.queue_edit.is_none()
            && !self.carried_away(cx)
    }

    /// Whether another computer has the thread on screen: a bar stands where this is.
    fn carried_away(&self, cx: &App) -> bool {
        let ws = self.workspace.read(cx);
        ws.thread_id_in(&self.scope)
            .is_some_and(|id| ws.carry_closed(id))
    }

    /// The thread went to another computer while it was being spoken to: the microphone closes,
    /// as nothing on screen would. What was said so far stays with what's typed.
    fn end_take_when_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use voice::{Event, Phase};
        let event = match self.voice.phase {
            Phase::Idle | Phase::Finishing => return,
            Phase::Listening => Event::Confirm,
            _ => Event::Cancel,
        };
        if self.carried_away(cx) {
            self.voice_step(event, window, cx);
        }
    }

    /// "Send it" was said: the message goes in a moment (`voice::SENDING`), unless it's stopped
    /// or changed first.
    fn count_down(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let now = |c: &Self, cx: &App| {
            let s = c.input.read(cx);
            (s.value(), s.selected_range())
        };
        let (take, before) = (self.voice.take, now(self, cx));
        // With reduced motion the row counts in words: drawn again for its last second.
        if crate::motion::reduced(cx) {
            self.voice_tasks.push(cx.spawn(async move |this, cx| {
                let first = voice::SENDING - std::time::Duration::from_secs(1);
                cx.background_executor().timer(first).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            }));
        }
        self.voice_tasks
            .push(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(voice::SENDING).await;
                let _ = this.update_in(cx, |c, window, cx| {
                    // The words belong to the thread they were said in.
                    c.follow_route(window, cx);
                    if c.voice.take != take || c.voice.phase != voice::Phase::Sending {
                        return;
                    }
                    let same = now(c, cx) == before && c.may_send_said(window, cx);
                    c.voice_step(
                        if same {
                            voice::Event::SendingOver
                        } else {
                            voice::Event::Cancel
                        },
                        window,
                        cx,
                    );
                });
            }));
    }

    /// Ready what a take needs before the mic is pressed (the pointer came to it): what
    /// recognizes speech, and the folder's file names. The microphone stays closed.
    fn ready_to_dictate(&mut self, cx: &mut Context<Self>) {
        let general = &self.workspace.read(cx).settings.general;
        dictate::speak_in(general.dictation_language.as_deref());
        dictate::warm();
        pickers::ensure_file_index(self, cx);
    }

    /// The names dictation writes as the project does, likeliest first: what the thread has
    /// been talking about, its branch, the agents and models, the folder's crates and packages,
    /// commands and files. They stay on this computer, as the sound does.
    fn dictation_names(&self, cx: &App) -> dictate::names::Names {
        use dictate::names::{EXTENSIONS, Kind, Names, mentioned};
        let ws = self.workspace.read(cx);
        let is_file = |name: &str| {
            name.rsplit_once('.')
                .is_some_and(|(stem, ext)| !stem.is_empty() && EXTENSIONS.contains(&ext))
        };
        let mut names = Names::new();
        let mut talk = vec![self.input.read(cx).value().to_string()];
        if let Some(live) = ws.thread_id_in(&self.scope).and_then(|id| ws.live.get(id)) {
            talk.extend(
                live.items
                    .iter()
                    .rev()
                    .take(voice::TALK)
                    .filter_map(|i| match i {
                        Item::User { text, .. } | Item::Assistant { text } => Some(text.clone()),
                        _ => None,
                    }),
            );
        }
        for name in talk.iter().flat_map(|t| mentioned(t)).take(voice::TALK * 2) {
            let kind = if is_file(&name) {
                Kind::File
            } else {
                Kind::Symbol
            };
            names.add(kind, &name);
        }
        let thread = ws.thread_in(&self.scope);
        let branch = thread
            .and_then(|t| t.worktree.as_ref().map(|w| w.branch.clone()))
            .or_else(|| ws.git_in(&self.scope).and_then(|g| g.branch.clone()));
        for branch in branch.iter().map(String::as_str).chain(["origin/main"]) {
            names.add(Kind::Branch, branch);
        }
        let agent = pickers::shown_prefs(self, cx).agent;
        for a in ws.ready_agents().iter().chain([&agent]) {
            // "Claude Code" is said "Claude" too.
            let name = a.display_name();
            names.add(Kind::Model, &name);
            names.add(Kind::Model, name.split(' ').next().unwrap_or(&name));
        }
        for model in ws.models_for(&agent) {
            // "Opus 5.5" is said "Opus", with or without its number.
            if let Some(word) = model.name.split_whitespace().next() {
                names.add(Kind::Model, word);
            }
        }
        for command in ws.slash_commands(&self.scope, &agent) {
            if command.kind != trek_agents::CommandKind::Agent {
                names.add(Kind::Command, &command.name);
            }
        }
        let files = self.pickers.files(ws.cwd_in(&self.scope).as_deref());
        // The folders named as code is, nearest the top first: a workspace's crates, packages.
        let mut folders: Vec<&str> = files
            .iter()
            .filter_map(|f| f.strip_suffix('/'))
            .filter(|f| f.matches('/').count() <= 1 && !f.starts_with('.'))
            .filter_map(|f| f.rsplit('/').next())
            .filter(|f| f.contains(['-', '_']))
            .collect();
        folders.sort_unstable();
        for folder in folders.into_iter().take(voice::FOLDERS) {
            names.add(Kind::Package, folder);
        }
        let mut found: Vec<&String> = files.iter().filter(|f| is_file(f)).collect();
        // Pictures, fonts and other people's code last, however near the top they're kept.
        let seldom_said = |f: &str| {
            let ext = f.rsplit('.').next().unwrap_or_default();
            matches!(
                ext,
                "svg" | "png" | "webp" | "jpg" | "jpeg" | "gif" | "ico" | "ttf" | "woff" | "woff2"
            ) || f.split('/').any(|d| {
                matches!(
                    d,
                    "vendor" | "node_modules" | "third_party" | "dist" | "build"
                )
            })
        };
        found.sort_by_cached_key(|f| (seldom_said(f), f.matches('/').count()));
        for file in found.into_iter().take(voice::FILES) {
            names.add(Kind::File, file.rsplit('/').next().unwrap_or(file));
        }
        names
    }

    /// Ask for the mic and speech recognition (on Windows and Linux that loads the speech model and
    /// opens the mic, so the mic spins until it listens; the first time, the voice row asks to
    /// download the model, and shows how far it's got); once allowed, open the take. A take given up
    /// while it started (another draft, the composer closed) is abandoned instead, so whatever was opened
    /// for it lets go of the mic.
    fn ask_to_dictate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(model) = dictate::offer() {
            self.voice_step(voice::Event::Offer(model.bytes), window, cx);
            return;
        }
        let take = self.voice.take;
        self.ready_to_dictate(cx);
        let (tx, rx) = async_channel::bounded(1);
        dictate::ensure_permission(tx);
        // While the ask waits, whatever dictation is getting ready (a download) shows.
        self.voice_tasks
            .push(cx.spawn_in(window, async move |this, cx| {
                loop {
                    let going = this.update_in(cx, |c, window, cx| {
                        if c.voice.take != take
                            || !matches!(
                                c.voice.phase,
                                voice::Phase::Asking | voice::Phase::Preparing
                            )
                        {
                            return false;
                        }
                        if let Some(progress) = dictate::getting_ready()
                            && c.voice.progress != Some(progress)
                        {
                            c.voice_step(voice::Event::Preparing(progress), window, cx);
                        }
                        true
                    });
                    if !going.unwrap_or(false) {
                        break;
                    }
                    cx.background_executor().timer(voice::PREPARING).await;
                }
            }));
        cx.spawn_in(window, async move |this, cx| {
            let allowed = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err(trek_i18n::said!("composer-dictation-ended")));
            let opened = allowed.is_ok();
            let started = this.update_in(cx, |c, window, cx| {
                // Still this take's ask (spinning, or showing what it got ready).
                if c.voice.take != take
                    || !matches!(
                        c.voice.phase,
                        voice::Phase::Asking | voice::Phase::Preparing
                    )
                {
                    return false;
                }
                let (heard, results) = async_channel::unbounded();
                c.voice.names = Arc::new(c.dictation_names(cx));
                match allowed.and_then(|()| dictate::start(heard, c.voice.names.clone())) {
                    Ok(d) => {
                        let live = d.live();
                        c.dictation = Some(d);
                        c.begin_voice(live, results, window, cx);
                        true
                    }
                    Err(e) => {
                        c.voice_step(voice::Event::Failed(e), window, cx);
                        false
                    }
                }
            });
            if opened && !started.unwrap_or(false) {
                dictate::abandon();
            }
        })
        .detach();
    }

    /// The take is open: the waveform row replaces the toolbar, results feed the preview, and
    /// the levels tick at 20 fps.
    pub fn begin_voice(
        &mut self,
        live: bool,
        results: async_channel::Receiver<dictate::Heard>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (value, cursor) = {
            let s = self.input.read(cx);
            (s.value().to_string(), s.cursor())
        };
        self.voice.sends = self.editing.is_none()
            && self.queue_edit.is_none()
            && self.workspace.read(cx).settings.general.voice_send;
        self.voice_step(
            voice::Event::Started {
                live,
                value,
                cursor,
            },
            window,
            cx,
        );
        self.voice_tasks
            .push(cx.spawn_in(window, async move |this, cx| {
                while let Ok(heard) = results.recv().await {
                    let event = match heard {
                        dictate::Heard::Partial(t) => voice::Event::Partial(t),
                        dictate::Heard::Final(t) => voice::Event::Final(t),
                        dictate::Heard::Failed(e) => voice::Event::Failed(e),
                    };
                    if this
                        .update_in(cx, |c, window, cx| {
                            c.voice_step(event, window, cx);
                            // Words are coming, as when typing: the agent's process starts now
                            // rather than with the message.
                            let said = &c.voice.interim;
                            if said.len() >= 2 && !said.starts_with('/') && c.editing.is_none() {
                                let scope = c.scope.clone();
                                c.workspace.update(cx, |ws, cx| ws.warm_up_in(&scope, cx));
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            }));
        // The folder's files were still being read: their names count from when they're in.
        let mut reading = self.pickers.reading_files();
        self.voice_tasks
            .push(cx.spawn_in(window, async move |this, cx| {
                loop {
                    cx.background_executor().timer(voice::TICK).await;
                    let going = this.update_in(cx, |c, window, cx| {
                        if !c.voice.active() {
                            return false;
                        }
                        if reading && !c.pickers.reading_files() {
                            reading = false;
                            c.voice.names = Arc::new(c.dictation_names(cx));
                        }
                        let level = c.dictation.as_ref().map_or(0., |d| d.level());
                        #[cfg(feature = "shots")]
                        let level = c.demo_level().unwrap_or(level);
                        if c.voice.tick(level) {
                            c.voice_step(voice::Event::Confirm, window, cx);
                        }
                        cx.notify();
                        true
                    });
                    if !going.unwrap_or(false) {
                        break;
                    }
                }
            }));
        self.voice_focus.focus(window, cx);
    }

    /// Transcribe an audio file as if it were a dictated take — the shots harness's
    /// `dictate-file` verb, exercising Speech and the insert path without the mic: voice mode
    /// opens already settling (✓ spinning) and the text goes in when Speech is done.
    #[cfg(feature = "shots")]
    pub fn dictate_file(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let (heard, results) = async_channel::unbounded();
        match dictate::transcribe_file(file, heard) {
            Ok(d) => {
                self.dictation = Some(d);
                self.begin_voice(false, results, window, cx);
                self.voice_step(voice::Event::Confirm, window, cx);
            }
            Err(e) => self.toast(e.shown().into_owned(), cx),
        }
    }

    /// Voice mode with no mic and no Speech, for captures (the shots harness's `dictate-demo
    /// [text]`): a live take opens, and `text`, if any, shows as heard so far with a made-up
    /// voice at the waveform. ✓ and ✕ then work as in a real take. A text that ends with
    /// "send it" is one that's over: its voice goes quiet.
    #[cfg(feature = "shots")]
    pub fn dictate_demo(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (heard, results) = async_channel::unbounded();
        let text = text.trim();
        pickers::ensure_file_index(self, cx);
        if !text.is_empty() {
            let _ = heard.try_send(dictate::Heard::Partial(text.into()));
        }
        drop(heard);
        self.voice.names = Arc::new(self.dictation_names(cx));
        self.begin_voice(true, results, window, cx);
        self.demo_voice = (!text.is_empty()).then_some(0);
        if !text.is_empty() {
            for _ in 0..160 {
                let level = self.demo_level().unwrap_or(0.);
                self.voice.levels.push(level);
            }
        }
        if text
            .to_lowercase()
            .trim_end_matches('.')
            .ends_with("send it")
        {
            self.demo_voice = None;
        }
        cx.notify();
    }

    /// The next reading of `dictate_demo`'s voice: syllables five a second, in words and
    /// phrases with gaps between, over a quiet room.
    #[cfg(feature = "shots")]
    fn demo_level(&mut self) -> Option<f32> {
        let i = self.demo_voice.as_mut()?;
        *i += 1;
        let t = *i as f32 * voice::TICK.as_secs_f32();
        let phrase = (t * 0.9).sin() > -0.55;
        let word = (t * 5.3).sin() + (t * 2.1).cos() > -0.5;
        let syllable = (t * 15.7).sin().abs() * 0.6 + (t * 7.3).sin().abs() * 0.4;
        Some(if phrase && word {
            0.22 + 0.5 * syllable
        } else {
            0.06
        })
    }

    /// The text area while the waveform is up: what's typed, with what's heard so far at the
    /// caret in italic and muted (it's still being revised).
    fn voice_preview(&self, window: &Window, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (text, interim) = self.voice.preview();
        let body = if text.trim().is_empty() {
            div()
                .text_color(theme.muted_foreground)
                .child(t!("composer-listening"))
                .into_any_element()
        } else {
            let style = HighlightStyle {
                font_style: Some(FontStyle::Italic),
                color: Some(theme.muted_foreground),
                ..Default::default()
            };
            let ranges = (!interim.is_empty()).then_some((interim, style));
            StyledText::new(text)
                .with_highlights(ranges)
                .into_any_element()
        };
        div()
            .id("voice-preview")
            .test_support()
            .track_focus(&self.voice_focus)
            // The text box's own lines and inset, so the words don't move as it takes over.
            .line_height(rems(1.25))
            .pt(px(4.))
            .min_h(window.rem_size() * 2.5 + px(4.))
            .max_h(window.rem_size() * 15. + px(4.))
            .overflow_y_scroll()
            .text_color(theme.foreground)
            .child(body)
            .into_any_element()
    }

    /// The text heard so far as the preview shows it, and where the interim part is.
    #[cfg(any(test, feature = "test-support"))]
    pub fn voice_preview_text(&self) -> (String, std::ops::Range<usize>) {
        self.voice.preview()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn voice_phase(&self) -> voice::Phase {
        self.voice.phase
    }

    /// What the voice row says while dictation gets ready.
    #[cfg(any(test, feature = "test-support"))]
    pub fn voice_preparing_text(&self) -> Option<String> {
        self.voice.preparing()
    }

    /// What the voice row asks before a download, and its button.
    #[cfg(any(test, feature = "test-support"))]
    pub fn voice_offering_text(&self) -> Option<(String, String)> {
        self.voice.offering()
    }

    /// A note for the user (dictation problems, mostly) up as a workspace toast.
    fn toast(&self, message: String, cx: &mut Context<Self>) {
        self.workspace.update(cx, |_, cx| {
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            })
        });
    }

    /// What was said, at the cursor, a space from the text it lands in. `heard`: the words as
    /// they were heard, where writing them changed them. They go in first and `text` over them,
    /// so undo brings them back, and undo again takes them out.
    fn insert_dictated(
        &mut self,
        text: &str,
        heard: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.input.update(cx, |s, cx| {
            let (value, at) = (s.value(), s.cursor());
            let text = voice::fitted(&value, at, text);
            let Some(heard) = heard else {
                s.insert(text, window, cx);
                return;
            };
            let heard = voice::spaced(&value, at, heard);
            // At the caret, which is either end of a selection: what's selected stays.
            s.insert(heard.clone(), window, cx);
            s.set_selected_range(at..at + heard.len(), cx);
            s.replace(text, window, cx);
        });
        self.focus(window, cx);
        cx.notify();
    }

    /// Attach an image file (shown in the attachment strip, sent with the next message).
    pub fn attach_image(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.outbox.add([path]);
        cx.notify();
    }

    /// Put follow-ups that never went out back into the composer.
    pub fn restore(
        &mut self,
        text: &str,
        images: &[PathBuf],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.follow_route(window, cx);
        let (text, consult) = trek_core::orchestrate::split_consult(text);
        if let Some(c) = consult {
            self.consult = c;
        }
        let (text, restate) = trek_core::restate::split_restate(text);
        self.restate |= restate;
        let (quotes, text) = crate::quotes::split(text);
        self.quotes.extend(quotes);
        // Files it went with go back on the strip.
        let (text, files) = trek_core::media::split_attached(text, std::path::Path::exists);
        if !text.is_empty() {
            self.insert_text(text, window, cx);
        }
        for path in images {
            self.attach_image(path.clone(), cx);
        }
        self.outbox.add_files(files);
        cx.notify();
    }

    /// Attach files and folders from the open panel: images on the strip as thumbnails, the rest
    /// as tiles beside them. Windows' open dialog picks files or folders, not both (asked for
    /// both, it shows folders alone): there it's files, and folders have an item of their own
    /// (`attach_folders`).
    pub fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let directories = cx.can_select_mixed_files_and_dirs();
        self.attach_picked(true, directories, window, cx);
    }

    /// Attach folders from the open panel, as tiles: for Windows, whose dialog can't offer them
    /// beside files (`attach`).
    pub fn attach_folders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.attach_picked(false, true, window, cx);
    }

    fn attach_picked(
        &mut self,
        files: bool,
        directories: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files,
            directories,
            multiple: true,
            prompt: Some(t!("composer-attach").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let (images, files) = attachments::split_files(paths);
                let _ = this.update_in(cx, |this, window, cx| {
                    attachments::attach_files(this, images, window, cx)
                });
                if files.is_empty() {
                    return;
                }
                let _ = this.update(cx, |this, cx| this.add_files(&files, cx));
            }
        })
        .detach();
    }

    /// Bring what's open in Paper to the message: a picture of what's selected there, and a note
    /// with the file, page, artboards, selection and Paper's guide (`paper::selection`), so the
    /// agent starts from them without asking Paper first.
    pub fn attach_paper(&mut self, cx: &mut Context<Self>) {
        let dir = mentions::snapshot_path()
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx.send(crate::paper::selection(&dir).await).await;
        });
        cx.spawn(async move |this, cx| {
            let Ok(found) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| match found {
                Ok(selection) => {
                    this.outbox.add(selection.picture);
                    this.outbox.add_files([selection.note]);
                    this.toast(t!("composer-from-paper", selection = selection.summary), cx);
                    cx.notify();
                }
                Err(why) => this.toast(why, cx),
            });
        })
        .detach();
    }

    /// Files going with the next message that aren't images (videos, PDFs, folders): tiles on the
    /// strip beside the images, mentioned after the message as `@path` as it goes.
    pub fn add_files(&mut self, files: &[PathBuf], cx: &mut Context<Self>) {
        self.outbox.add_files(files.iter().cloned());
        cx.notify();
    }

    /// Take `path` off the strip, as its ×: what's on its way to another machine for the message
    /// stops.
    pub fn remove_attachment(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        self.outbox.remove(path);
        self.cancel_machine_upload(cx);
        cx.notify();
    }

    /// What's in the prompt as it's kept or sent: what's typed, with the strip's files mentioned
    /// after it, as agents, the transcript, the queue and drafts have them.
    fn written(&self, cx: &App) -> String {
        crate::quotes::prepend(
            &self.quotes,
            with_files(&self.input.read(cx).value(), &self.outbox.files),
        )
    }

    /// `written`, and the images, taken out of the strip (what's typed stays).
    pub(crate) fn take_written(&mut self, cx: &App) -> (String, Vec<PathBuf>) {
        let written = self.written(cx);
        self.quotes.clear();
        self.removed_quotes.clear();
        self.outbox.files.clear();
        (written, std::mem::take(&mut self.outbox.paths))
    }

    /// Put a message `written` had (and its images) in the prompt: the files mentioned at its end
    /// go back on the strip as tiles. The caret goes to `caret` (in what's left), or where a new
    /// value puts it.
    pub(crate) fn put_back(
        &mut self,
        text: &str,
        images: Vec<PathBuf>,
        caret: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (quotes, text) = crate::quotes::split(text);
        self.quotes = quotes;
        self.removed_quotes.clear();
        let (words, files) = trek_core::media::split_attached(text, std::path::Path::exists);
        self.outbox.paths = images;
        self.outbox.files = files;
        let words = words.to_string();
        // The text it came from starts with these words, so a caret in them is on a boundary.
        let caret = caret.map(|c| c.min(words.len()));
        self.input.update(cx, |s, cx| {
            s.set_value(words, window, cx);
            if let Some(c) = caret {
                s.set_selected_range(c..c, cx);
            }
        });
    }

    /// Photos and videos from the Photos library: the system's picker, as a sheet on this
    /// window (Mac). Where there's none, the open panel.
    pub fn attach_photos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            use crate::photos::picker::{self, Opened};
            match picker::open(window, crate::photos::dir()) {
                Opened::Showing(picked) => return self.take_photos(picked, window, cx),
                Opened::AlreadyShowing => return,
                Opened::Unavailable => {}
            }
        }
        self.attach(window, cx);
    }

    /// What the Photos picker hands over (`photos::Picked`): the strip shows the picks as
    /// saving while they're copied out of the library, then photos go on it as thumbnails and
    /// videos as tiles, as files picked in Finder do. A send meanwhile waits for them; a
    /// thread switched to meanwhile leaves them in the draft they were picked for.
    pub fn take_photos(
        &mut self,
        picked: async_channel::Receiver<crate::photos::Picked>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::photos::{self, Failed, Picked};
        let meant_for = self.target(cx);
        cx.spawn_in(window, async move |this, cx| {
            // Closed without a word: cancelled, nothing picked.
            let Ok(Picked::Copying(n)) = picked.recv().await else {
                return;
            };
            if this
                .update(cx, |c, cx| attachments::expect(c, n, cx))
                .is_err()
            {
                return;
            }
            let done = match picked.recv().await {
                Ok(Picked::Done(done)) => done,
                _ => Vec::new(),
            };
            let done = cx
                .background_executor()
                .spawn(async move {
                    done.into_iter()
                        .map(|result| {
                            let pick = result?;
                            let name = pick.name.clone();
                            photos::ready(pick).map_err(|e| Failed {
                                name,
                                why: format!("{e:#}"),
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .await;
            let _ = this.update_in(cx, |c, window, cx| {
                c.photos_landed(n, &meant_for, done, window, cx)
            });
        })
        .detach();
    }

    /// The `n` picks `take_photos` waited for are in (or failed), picked for `meant_for`.
    fn photos_landed(
        &mut self,
        n: usize,
        meant_for: &str,
        done: Vec<Result<PathBuf, crate::photos::Failed>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (photos, videos, failed) = crate::photos::sort(done);
        if meant_for == self.target(cx) {
            self.outbox.add(photos);
            self.outbox.add_files(videos);
        } else {
            // A draft put away keeps its files mentioned after its text (`written`).
            self.land_elsewhere(meant_for, photos);
            if !videos.is_empty() {
                let mut drafts = self.drafts.borrow_mut();
                if let Some(draft) = drafts.get_mut(meant_for) {
                    draft.text = with_files(&draft.text, &videos);
                }
            }
        }
        let failed = failed
            .into_iter()
            .map(|f| (f.name, anyhow::anyhow!(f.why)))
            .collect();
        attachments::arrived(self, n, failed, window, cx);
    }

    /// What takes snapshots here: `screencapture` on a Mac, Snipping Tool on Windows, and on Linux
    /// the desktop's screenshot portal and the X server, as far as the session has them (a
    /// runtime value: `screenclip::desktop`, which a test stands in for on any platform).
    pub fn snapshot_tool() -> screenclip::Tool {
        if let Some(desktop) = screenclip::desktop::capture() {
            screenclip::Tool::Desktop(desktop.session())
        } else if crate::words::is_linux() {
            screenclip::Tool::Desktop(screenclip::desktop::Session::default())
        } else if cfg!(windows) {
            screenclip::Tool::Snipping
        } else {
            screenclip::Tool::Screencapture
        }
    }

    /// Whether snapshots are there at all: the + menu's rows and Settings › App Snapshots. Not on
    /// a Linux session with neither a screenshot portal nor an X server of its own.
    pub fn snapshots_offered() -> bool {
        Self::snapshot_tool().offered()
    }

    /// The snapshot ⌘⇧S takes (Settings → App Snapshots).
    pub fn snapshot_default(&mut self, cx: &mut Context<Self>) {
        if !Self::snapshots_offered() {
            // The shortcut is bound all the same: say why nothing happens.
            self.toast(t!("composer-snapshot-impossible"), cx);
            return;
        }
        let mode = match self.workspace.read(cx).settings.snapshots.default_mode {
            trek_core::settings::SnapshotMode::Window => "window",
            trek_core::settings::SnapshotMode::Area => "area",
            trek_core::settings::SnapshotMode::Screen => "screen",
        };
        self.snapshot(mode, cx);
    }

    /// Take a screenshot with the system's own picker and attach it. `mode`: "window", "area" or
    /// "screen".
    fn snapshot(&mut self, mode: &'static str, cx: &mut Context<Self>) {
        match Self::snapshot_tool() {
            screenclip::Tool::Desktop(session) => {
                // The desktop's picker decides between a window and an area; where nothing picks
                // (a bare X11 session), the shortcut takes the screen.
                let wanted = match mode {
                    "screen" => screenclip::desktop::Mode::Screen,
                    _ => screenclip::desktop::Mode::Pick,
                };
                return match session.nearest(wanted) {
                    Some(mode) => self.snapshot_by_desktop(mode, cx),
                    None => self.toast(t!("composer-snapshot-impossible"), cx),
                };
            }
            // Snipping Tool's overlay picks the window or area itself, so `mode` has no say.
            screenclip::Tool::Snipping => return self.snapshot_by_screenclip(cx),
            screenclip::Tool::Screencapture => {}
        }
        if self.snapshotting {
            return;
        }
        self.snapshotting = true;
        let prefs = self.workspace.read(cx).settings.snapshots.clone();
        let jpg = prefs.format == trek_core::settings::SnapshotFormat::Jpg;
        let out = mentions::snapshot_path().with_extension(if jpg { "jpg" } else { "png" });
        if prefs.hide_trek {
            cx.hide();
        }
        cx.spawn(async move |this, cx| {
            if prefs.hide_trek {
                // Let the window finish hiding before the picker appears.
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(250))
                    .await;
            }
            let taken = cx
                .background_executor()
                .spawn(async move {
                    let mut cmd = std::process::Command::new("/usr/sbin/screencapture");
                    match mode {
                        "window" => cmd.args(["-i", "-W"]),
                        "area" => cmd.args(["-i", "-s"]),
                        _ => cmd.arg("-m"),
                    };
                    if mode == "window" && !prefs.window_shadow {
                        cmd.arg("-o");
                    }
                    if !prefs.sound {
                        cmd.arg("-x");
                    }
                    cmd.args(["-t", if jpg { "jpg" } else { "png" }]);
                    let ok = cmd.arg(&out).status().map(|s| s.success()).unwrap_or(false)
                        && std::fs::metadata(&out)
                            .map(|m| m.len() > 0)
                            .unwrap_or(false);
                    // A screen of a large display is over what agents take: made smaller here.
                    ok.then(|| attachments::fit_in_place(&out))
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.snapshotting = false;
                if prefs.hide_trek {
                    crate::system::activate(cx);
                }
                match taken {
                    Some(Ok(path)) => this.outbox.add([path]),
                    Some(Err(e)) => this.toast(
                        t!("composer-snapshot-failed", why = attachments::why(&e)),
                        cx,
                    ),
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Windows: open Snipping Tool's overlay and attach what is picked in it, which it puts on the
    /// clipboard (`screenclip`). Asking again while waiting gives up on the snip, quietly: a snip
    /// that is cancelled in the overlay leaves nothing to tell it by.
    pub fn snapshot_by_screenclip(&mut self, cx: &mut Context<Self>) {
        if self.snapshotting {
            if self.screenclip.take().is_some() {
                self.snapshotting = false;
                cx.notify();
            }
            return;
        }
        let backend = screenclip::backend(cx);
        let mut source = backend.source();
        // Taken before the overlay opens, so only an image copied after it counts.
        let seen = source.sequence();
        if let Err(e) = backend.launch() {
            self.toast(t!("composer-snipping-tool-failed", why = e), cx);
            return;
        }
        self.snapshotting = true;
        cx.notify();
        let path = mentions::snapshot_path();
        let (interval, timeout) = (backend.interval(), backend.timeout());
        self.screenclip = Some(cx.spawn(async move |this, cx| {
            let mut pickup = screenclip::Pickup::new(seen, interval, timeout);
            let arrived = loop {
                cx.background_executor().timer(interval).await;
                // The window was closed meanwhile: nobody is left to attach it to.
                let open = this
                    .update(cx, |this, cx| cx.windows().contains(&this.window))
                    .unwrap_or(false);
                if !open {
                    let _ = this.update(cx, |this, _| {
                        this.snapshotting = false;
                        if let Some(task) = this.screenclip.take() {
                            task.detach();
                        }
                    });
                    return;
                }
                let (back, wait, poll) = cx
                    .background_executor()
                    .spawn(async move {
                        let poll = pickup.poll(source.as_mut());
                        (source, pickup, poll)
                    })
                    .await;
                (source, pickup) = (back, wait);
                match poll {
                    screenclip::Poll::Waiting => {}
                    screenclip::Poll::Arrived(clip) => break Some(clip),
                    screenclip::Poll::TimedOut => break None,
                }
            };
            let saved = match arrived {
                Some(clip) => {
                    let out = path.clone();
                    Some(
                        cx.background_executor()
                            .spawn(async move {
                                screenclip::to_png(clip)
                                    .and_then(|png| Ok(std::fs::write(&out, png)?))
                                    .and_then(|()| attachments::fit_in_place(&out))
                            })
                            .await,
                    )
                }
                None => None,
            };
            let _ = this.update(cx, |this, cx| {
                this.snapshotting = false;
                // This task is the one finishing: let it go on rather than cancel itself.
                if let Some(task) = this.screenclip.take() {
                    task.detach();
                }
                match saved {
                    Some(Ok(path)) => this.outbox.add([path]),
                    Some(Err(e)) => this.toast(
                        t!("composer-snapshot-failed", why = attachments::why(&e)),
                        cx,
                    ),
                    None => this.toast(
                        crate::keys::localize(&t!("composer-snapshot-timed-out")).into_owned(),
                        cx,
                    ),
                }
                cx.notify();
            });
        }));
    }

    /// Linux: take `mode` the way the session has (the desktop's screenshot portal, or the screen
    /// from the X server: `screenclip::desktop`) and attach it. Hide Trek and Format apply as on a
    /// Mac; a picker the user closes attaches nothing and says nothing.
    pub fn snapshot_by_desktop(&mut self, mode: screenclip::desktop::Mode, cx: &mut Context<Self>) {
        use screenclip::desktop::{Format, Taken};
        if self.snapshotting {
            return;
        }
        let route = screenclip::desktop::capture()
            .and_then(|desktop| Some((desktop.session().route(mode)?, desktop)));
        let Some((route, desktop)) = route else {
            return self.toast(t!("composer-snapshot-impossible"), cx);
        };
        self.snapshotting = true;
        cx.notify();
        let prefs = self.workspace.read(cx).settings.snapshots.clone();
        let format = match prefs.format {
            trek_core::settings::SnapshotFormat::Jpg => Format::Jpg,
            trek_core::settings::SnapshotFormat::Png => Format::Png,
        };
        let out = mentions::snapshot_path().with_extension(format.extension());
        // A quiet test run's window is already where nobody sees it, and stays put.
        let hide = prefs.hide_trek && !crate::system::quiet_test_run();
        let window = self.window;
        cx.spawn(async move |this, cx| {
            if hide {
                cx.update(|cx| desktop.step_aside(cx));
                // Let the windows finish going before the screen is read or the picker appears.
                cx.background_executor().timer(desktop.settle()).await;
            }
            let taken = cx
                .background_executor()
                .spawn({
                    let desktop = desktop.clone();
                    async move {
                        match screenclip::desktop::take(desktop.as_ref(), route, format, &out) {
                            // A screen of a large display is over what agents take: made smaller here.
                            Taken::Saved => Some(
                                attachments::fit_in_place(&out).map_err(|e| attachments::why(&e)),
                            ),
                            Taken::Cancelled => None,
                            Taken::Failed(why) => Some(Err(why)),
                        }
                    }
                })
                .await;
            if hide {
                cx.update(|cx| desktop.come_back(window, cx));
            }
            let _ = this.update(cx, |this, cx| {
                this.snapshotting = false;
                match taken {
                    Some(Ok(path)) => this.outbox.add([path]),
                    Some(Err(e)) => this.toast(t!("composer-snapshot-failed", why = e), cx),
                    None => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Files dropped on the composer: images on the strip as thumbnails, the rest as tiles.
    pub fn add_paths(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let (images, files) = attachments::split_files(paths.iter().cloned());
        attachments::attach_files(self, images, window, cx);
        self.outbox.add_files(files);
        cx.notify();
    }

    // ---------- pickers ----------

    fn insert_trigger(&mut self, ch: &str, window: &mut Window, cx: &mut Context<Self>) {
        pickers::insert_trigger(self, ch, window, cx);
    }

    fn picker_action(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if key == "escape" && self.pickers.trigger.is_none() && self.editing.is_some() {
            self.cancel_edit(window, cx);
            cx.stop_propagation();
            return;
        }
        if key == "escape" && self.pickers.trigger.is_none() && self.queue_edit.is_some() {
            self.cancel_queue_edit(window, cx);
            cx.stop_propagation();
            return;
        }
        pickers::picker_action(self, key, window, cx);
    }

    /// What a screen reader is told as Plan mode is switched, by whichever way: a live region with
    /// nothing on screen. The pill shows it, but the keyboard stays in the prompt, where nothing
    /// said so. Going to a thread where it's the other way round isn't a switch.
    fn plan_announcer(&mut self, cx: &App) -> impl IntoElement + use<> {
        let key = self.target(cx);
        let plan = self.workspace.read(cx).prefs_in(&self.scope).plan;
        if self.plan_heard.0 != key {
            self.plan_heard = (key, plan, None);
        } else if self.plan_heard.1 != plan {
            self.plan_heard.1 = plan;
            self.plan_heard.2 = Some(match plan {
                true => said!("composer-plan-heard-on"),
                false => said!("composer-plan-heard-off"),
            });
        }
        div()
            .id("plan-announcer")
            .absolute()
            .size_0()
            .overflow_hidden()
            .role(gpui_kit::Role::Status)
            .aria_live(gpui_kit::accesskit::Live::Polite)
            .when_some(self.plan_heard.2.as_ref(), |el, words| {
                el.aria_value(words.shown().into_owned())
            })
    }

    /// Enter reaches us before the textarea: it picks a row while a picker is open, and sends on
    /// ⌘↩ in "send with ⌘↩" mode (the textarea would otherwise insert a newline first).
    fn on_enter(&mut self, action: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        // The model menu open takes ↩ too, when its search has the keyboard (`pickers::model_key`).
        if (self.pickers.trigger.is_some() || self.pickers.model_open)
            && !action.shift
            && !action.secondary
        {
            self.picker_action("enter", window, cx);
        } else if self.cmd_enter && action.secondary && !action.shift {
            cx.stop_propagation();
            let input = self.input.clone();
            self.submit(input, window, cx);
        } else if (self.cmd_enter || action.shift) && continue_list(&self.input, window, cx) {
            // A new line, which the textarea would make: it carries a list on instead.
            cx.stop_propagation();
        }
    }

    pub(crate) fn add_quote(
        &mut self,
        quote: trek_core::quotes::Quote,
        consult: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.follow_route(window, cx);
        self.quotes.push(quote);
        self.note_unsent(cx);
        self.focus(window, cx);
        if consult {
            self.consult_open = true;
            self.sync_overlay(cx);
        }
        cx.notify();
    }

    fn quote_strip(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .flex_wrap()
            .gap(px(6.))
            .px(px(look::PAD))
            .pt(px(8.))
            .children(self.quotes.iter().enumerate().map(|(i, quote)| {
                let remove = crate::quotes::remove_button(i, cx).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if i < this.quotes.len() {
                            this.removed_quotes.push(RemovedQuote {
                                at: i,
                                text: this.quotes.remove(i),
                                words: this.input.read(cx).value().to_string(),
                            });
                            this.note_unsent(cx);
                            this.focus(window, cx);
                            cx.notify();
                        }
                    },
                ));
                crate::quotes::chip(
                    ("draft-quote", i),
                    quote,
                    Some(remove.test_support().into_any_element()),
                    cx,
                )
            }))
            .into_any_element()
    }

    fn attachment_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.outbox.is_empty()
            && !self.snapshotting
            && self.outbox.saving == 0
            && self.machine_upload.is_none()
        {
            return None;
        }
        let me = cx.entity().downgrade();
        let remove = move |path: &std::path::Path, _: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| this.remove_attachment(path, cx));
        };
        let progress = self
            .machine_upload
            .as_ref()
            .map(|u| u.progress())
            .unwrap_or_default();
        let uploading = self.machine_upload_line(cx);
        let waiting = self.screenclip.is_some().then(|| {
            div()
                .id("snapshot-wait")
                .test_support()
                .pt(px(6.))
                .text_size(px(text::LABEL))
                .text_color(cx.theme().muted_foreground)
                .child(crate::keys::localize(&t!("composer-snapshot-pick")).into_owned())
        });
        Some(
            div()
                .px(px(look::PAD))
                .pt(px(look::PAD_Y))
                .child(attachments::strip_sending(
                    &self.outbox.paths,
                    &self.outbox.files,
                    px(56.),
                    self.snapshotting || self.outbox.saving > 0,
                    &progress,
                    remove,
                    cx,
                ))
                .children(uploading)
                .children(waiting)
                .into_any_element(),
        )
    }

    /// On Study, the card's header: Learn | Practice, the kind of session it starts. What each
    /// does is its tooltip (and the placeholder says it once more); a pick gives the keys back.
    fn study_kind_row(&self, cx: &mut Context<Self>) -> AnyElement {
        use trek_core::study::Kind;
        let ws = self.workspace.clone();
        let me = cx.entity().downgrade();
        let kind = ws.read(cx).study.kind;
        let refocus: crate::study::Refocus = {
            let me = me.clone();
            std::rc::Rc::new(move |window, cx| {
                let _ = me.update(cx, |c, cx| c.focus(window, cx));
            })
        };
        let options = crate::study::options_row(&ws, kind, refocus, cx);
        v_flex()
            .px(px(look::PAD))
            .pt(px(look::PAD_Y))
            .gap(px(8.))
            .child(
                h_flex()
                    .id("study-kind-tip")
                    .tip(kind.blurb())
                    .child(ui::segmented(
                        "study-kind",
                        Kind::ALL
                            .iter()
                            .map(|k| (*k, crate::study::kind_name(*k)))
                            .collect(),
                        kind,
                        move |k, window, cx| {
                            ws.update(cx, |ws, cx| ws.set_study_kind(k, cx));
                            let _ = me.update(cx, |c, cx| c.focus(window, cx));
                        },
                        cx,
                    )),
            )
            .children(options)
            .into_any_element()
    }

    /// "+" menu: files and photos, snapshots, the three pickers, and restating first.
    fn plus_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::photos::Source;
        let me = cx.entity();
        // What plugins add to the menu (the main window's composer only).
        let plugin_place = crate::plugins::render::Place {
            thread: self
                .workspace
                .read(cx)
                .thread_id_in(&self.scope)
                .map(str::to_string),
            ..crate::plugins::render::Place::of(&self.workspace)
        };
        let plugin_items = if self.scope == crate::workspace::Scope::Main {
            crate::plugins::render::plus_items(&plugin_place, cx)
        } else {
            Vec::new()
        };
        // A board's box: what a design can start from, and nothing that's for work in a project.
        let on_board = self.on_board.is_some();
        let theme = cx.theme().clone();
        let restate = self.restate;
        let paper_on = self.workspace.read(cx).settings.tools.paper;
        gpui_kit::component::button::Button::new("attach")
            .ghost()
            .accessibility_label(t!("composer-attach"))
            .with_size(px(look::CONTROL))
            .w(px(look::CONTROL))
            .h(px(look::CONTROL))
            .p_0()
            .rounded(px(fluent::control(radius::CONTROL)))
            // A child, not `.icon()`: the kit sizes an icon to 3/4 of its button.
            .child(
                Icon::new(IconName::Plus)
                    .size(px(13.))
                    .text_color(theme.muted_foreground),
            )
            .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                let (a, b, e, f, g, h) = (
                    me.clone(),
                    me.clone(),
                    me.clone(),
                    me.clone(),
                    me.clone(),
                    me.clone(),
                );
                let mut menu = menu
                    .min_w(px(230.))
                    .check_side(gpui_kit::component::Side::Right);
                // The Mac's open panel can't reach the Photos library: the Mac has its picker
                // beside it (`photos::menu`).
                let sources = crate::photos::menu();
                let photos_beside = sources.contains(&Source::Photos);
                if on_board {
                    use crate::assets::Lucide;
                    menu = menu.label(t!("designs-plus-board"));
                    for (label, id, icon, browser) in [
                        (
                            t!("designs-bring-browser"),
                            "plus-from-browser",
                            Lucide::AppWindow,
                            true,
                        ),
                        (
                            t!("designs-bring-files"),
                            "plus-from-files",
                            Lucide::ImagePlus,
                            false,
                        ),
                    ] {
                        let me = me.clone();
                        menu = menu.item(named(label, id).icon(icon).on_click(move |_, _, cx| {
                            me.update(cx, |_, cx| {
                                cx.emit(match browser {
                                    true => BoardEvent::FromBrowser,
                                    false => BoardEvent::PickFiles,
                                })
                            })
                        }));
                    }
                    menu = menu.separator().label(t!("designs-plus-words"));
                }
                for &source in sources {
                    // The agent of a design reads nothing outside its own folder.
                    if on_board && source == Source::Folders {
                        continue;
                    }
                    use crate::assets::Lucide;
                    let me = a.clone();
                    let (label, icon) = match source {
                        // Files beside the Photos picker; alone, photos are picked there too.
                        Source::Files if photos_beside => {
                            (t!("composer-attach-files"), Lucide::Paperclip)
                        }
                        Source::Files => (t!("composer-attach-photos-files"), Lucide::Image),
                        // A design is drawn from pictures: its agent can't watch a video.
                        Source::Photos if on_board => (t!("designs-plus-photos"), Lucide::Image),
                        Source::Photos => (t!("composer-attach-photos-videos"), Lucide::Image),
                        Source::Folders => (t!("composer-attach-folder"), Lucide::FolderOpen),
                    };
                    menu = menu.item(PopupMenuItem::new(label).icon(icon).on_click(
                        move |_, window, cx| {
                            me.update(cx, |c, cx| match source {
                                Source::Photos => c.attach_photos(window, cx),
                                Source::Files => c.attach(window, cx),
                                Source::Folders => c.attach_folders(window, cx),
                            })
                        },
                    ));
                }
                if on_board {
                    return menu;
                }
                // What this platform's tool can take, and on Linux this session's: Snipping Tool
                // and a desktop's portal have the window, area and screen choice in a picker of
                // their own; a bare X11 session has the screen alone. No rows (a session with
                // nothing to capture through): no line of their own either.
                let tool = Self::snapshot_tool();
                let mut menu = if tool.offered() {
                    menu.separator()
                } else {
                    menu
                };
                for &row in tool.rows() {
                    use crate::assets::Lucide;
                    use screenclip::Row;
                    let (label, id, icon, mode) = match row {
                        Row::Any => (
                            t!("composer-snapshot"),
                            "plus-snapshot",
                            Lucide::Camera,
                            "area",
                        ),
                        Row::Window => (
                            t!("composer-snapshot-window"),
                            "plus-snapshot-window",
                            Lucide::Camera,
                            "window",
                        ),
                        Row::Area => (
                            t!("composer-snapshot-area"),
                            "plus-snapshot-area",
                            Lucide::Crosshair,
                            "area",
                        ),
                        Row::Screen => (
                            t!("composer-snapshot-screen"),
                            "plus-snapshot-screen",
                            Lucide::Monitor,
                            "screen",
                        ),
                    };
                    // A Linux desktop's rows come and go with the session, so they answer to an
                    // id (tests and the live check find them by it).
                    let item = match tool {
                        screenclip::Tool::Desktop(_) => named(label, id),
                        _ => PopupMenuItem::new(label),
                    };
                    let me = b.clone();
                    menu = menu.item(
                        item.icon(icon)
                            .on_click(move |_, _, cx| me.update(cx, |c, cx| c.snapshot(mode, cx))),
                    );
                }
                // What's selected in Paper, while Paper is here and handed to agents. Its state
                // is the last one seen (a menu can't wait on a socket); looking again is
                // started for the next time the menu opens.
                std::thread::spawn(trek_core::paper::found);
                if paper_on
                    && matches!(
                        trek_core::paper::last(),
                        Some(trek_core::paper::Paper::Running | trek_core::paper::Paper::Closed)
                    )
                {
                    let me = h.clone();
                    menu = menu.separator().item(
                        named(t!("composer-paper-selection"), "plus-paper")
                            .icon(crate::assets::Lucide::Layers)
                            .on_click(move |_, _, cx| me.update(cx, |c, cx| c.attach_paper(cx))),
                    );
                }
                menu.separator()
                    .item(
                        hinted(t!("composer-mention-file"), "@", "plus-mention")
                            .icon(IconName::File)
                            .on_click(move |_, window, cx| {
                                e.update(cx, |c, cx| c.insert_trigger("@", window, cx))
                            }),
                    )
                    .item(
                        hinted(t!("composer-use-skill"), "$", "plus-skill")
                            .icon(crate::icons::Mark::Skills)
                            .on_click(move |_, window, cx| {
                                f.update(cx, |c, cx| c.insert_trigger("$", window, cx))
                            }),
                    )
                    .item(
                        hinted(t!("composer-run-command"), "/", "plus-command")
                            .icon(IconName::SquareTerminal)
                            .on_click(move |_, window, cx| {
                                g.update(cx, |c, cx| c.insert_trigger("/", window, cx))
                            }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::element(|_, cx| {
                            v_flex()
                                .id("plus-restate")
                                .test_support()
                                .child(t!("composer-restate"))
                                .child(
                                    div()
                                        .text_size(to_rems(text::META))
                                        .text_color(cx.theme().muted_foreground)
                                        .child(t!("composer-restate-note")),
                                )
                        })
                        .icon(crate::assets::Lucide::MessageSquareQuote)
                        .checked(restate)
                        .on_click(move |_, window, cx| {
                            h.update(cx, |c, cx| {
                                c.restate = !c.restate;
                                c.focus(window, cx);
                                cx.notify();
                            })
                        }),
                    )
                    .map(|mut menu| {
                        if !plugin_items.is_empty() {
                            menu = menu.separator();
                        }
                        for (plugin, label, action) in plugin_items.clone() {
                            let place = plugin_place.clone();
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .icon(crate::icons::Mark::Plugins)
                                    .on_click(move |_, window, cx| {
                                        crate::plugins::render::run(
                                            &plugin, &action, &place, window, cx,
                                        )
                                    }),
                            );
                        }
                        menu
                    })
            })
    }

    // ---------- consult ----------

    /// "Sol · High": a consultant as the menu and the agent's instructions name it. `effort`
    /// names its effort: in English for the agent (`Effort::label`).
    fn consultant_names(
        &self,
        effort: fn(Effort) -> String,
        cx: &App,
    ) -> Box<dyn Fn(&Consultant) -> String> {
        let ws = self.workspace.read(cx);
        let models: Vec<(AgentId, Vec<ModelInfo>)> = self
            .consult
            .consultants
            .iter()
            .map(|c| (c.agent.clone(), ws.models_for(&c.agent)))
            .collect();
        Box::new(move |c: &Consultant| {
            let name = models
                .iter()
                .find(|(a, _)| *a == c.agent)
                .map(|(_, m)| model_name(m, &c.model))
                .unwrap_or_else(|| c.model.clone());
            format!("{name} · {}", effort(c.effort))
        })
    }

    /// `/consult sol high, opus max: <message>` (also `discuss`, `report`): the consultants it
    /// names are picked; returns the message to send, `None` when there's none (the menu opens).
    /// `None` overall when `text` isn't the command.
    fn consult_command(
        &mut self,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Option<Result<Option<String>, String>> {
        let rest = text.trim_start().strip_prefix("/consult")?;
        if !(rest.is_empty() || rest.starts_with(char::is_whitespace)) {
            return None;
        }
        let agent = self.workspace.read(cx).chosen_prefs_in(&self.scope).agent;
        if let Some(why) = self.workspace.read(cx).consult_unavailable(&agent) {
            return Some(Err(t!("composer-consult-refused", why = why.shown())));
        }
        let (targets, message) = match consult_split(rest) {
            Some((t, m)) => (t, Some(m.trim().to_string()).filter(|m| !m.is_empty())),
            None => (rest, None),
        };
        let ws = self.workspace.read(cx);
        let mut picked = vec![];
        for part in targets.split(',') {
            let mut words: Vec<&str> = part.split_whitespace().collect();
            words.retain(|w| match w.to_lowercase().as_str() {
                "discuss" => {
                    self.consult.style = Style::Discuss;
                    false
                }
                "advise" => {
                    self.consult.style = Style::Advise;
                    false
                }
                "arena" => {
                    self.consult.style = Style::Arena;
                    false
                }
                "report" => {
                    self.consult.implement = false;
                    false
                }
                "implement" => {
                    self.consult.implement = true;
                    false
                }
                _ => true,
            });
            if words.is_empty() {
                continue;
            }
            let effort = words
                .last()
                .and_then(|w| Effort::parse(w))
                .filter(|_| words.len() > 1);
            if effort.is_some() {
                words.pop();
            }
            let query = words.join(" ");
            let Some((agent, model)) = find_model(ws, &query) else {
                return Some(Err(t!("composer-consult-unknown", query = query)));
            };
            if let Some(why) = consult_refusal(&agent) {
                return Some(Err(why.shown().into_owned()));
            }
            picked.push(consultant(agent, &model, effort));
        }
        // An arena's designs all run at once, so there are no more than can.
        let most = trek_core::orchestrate::MAX_RUNNING;
        if self.consult.style == Style::Arena && picked.len() > most {
            return Some(Err(t!("composer-arena-name-up-to", most = most)));
        }
        if !picked.is_empty() {
            self.consult.consultants = picked;
        }
        // Picks kept from an advice or a discussion: the first that can run at once, as the
        // menu's switch to Arena keeps.
        if self.consult.style == Style::Arena {
            self.consult.consultants.truncate(most);
        }
        // An arena with nobody named draws one design from each model family.
        if self.consult.style == Style::Arena && self.consult.consultants.is_empty() {
            self.consult.consultants = self.arena_defaults(cx);
        }
        match message {
            Some(_) if self.consult.consultants.is_empty() => {
                Some(Err(t!("composer-consult-name-one")))
            }
            message => Some(Ok(message)),
        }
    }

    fn arena_options(&self, cx: &App) -> Vec<(AgentId, ModelInfo)> {
        arena_options(self.workspace.read(cx))
    }

    /// The thread's own agent and model.
    fn main_model(&self, cx: &App) -> (AgentId, String) {
        let ws = self.workspace.read(cx);
        let prefs = ws.chosen_prefs_in(&self.scope);
        let models = ws.models_for(&prefs.agent);
        let model = prefs
            .model
            .clone()
            .or_else(|| ws.default_model_for(&prefs.agent).map(|m| m.id))
            .unwrap_or_default();
        // As the model list names it, so it's told apart from the others there.
        let model = models
            .iter()
            .find(|m| same_model(&model, &m.id))
            .map(|m| m.id.clone())
            .unwrap_or(model);
        (prefs.agent, model)
    }

    /// An arena's candidates when none are picked: one per model family.
    fn arena_defaults(&self, cx: &App) -> Vec<Consultant> {
        trek_core::orchestrate::arena_defaults(&arena_own_picks(self.workspace.read(cx), &[]))
    }

    /// Who judges the arena: the one picked, else a model of another family than the thread's.
    fn arena_judge(&self, cx: &App) -> Option<Consultant> {
        let (agent, model) = self.main_model(cx);
        self.consult.judge.clone().or_else(|| {
            trek_core::orchestrate::pick_judge(
                (&agent, &model),
                &self.consult.consultants,
                &arena_own_picks(self.workspace.read(cx), &self.consult.consultants),
            )
        })
    }

    /// The consult menu: who's consulted, at what effort, how, and then what.
    fn consult_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.workspace.read(cx);
        let prefs = ws.chosen_prefs_in(&self.scope);
        let agents = consult_agents(ws);
        // Another agent than the thread's own comes first: a second opinion from elsewhere.
        let rail = self
            .consult_rail
            .clone()
            .filter(|a| agents.contains(a))
            .or_else(|| agents.iter().find(|a| **a != prefs.agent).cloned())
            .or_else(|| agents.first().cloned());
        let models = rail.as_ref().map(|a| ws.models_for(a)).unwrap_or_default();
        let picked_models: Vec<Vec<ModelInfo>> = self
            .consult
            .consultants
            .iter()
            .map(|c| ws.models_for(&c.agent))
            .collect();
        let main_agent = prefs.agent.display_name();
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let hairline = look::hairline(cx);
        let me = cx.entity();
        let empty = self.consult.consultants.is_empty();

        let header = h_flex()
            .px(px(12.))
            .pt(px(6.))
            .pb(px(2.))
            .gap(px(6.))
            .child(
                div()
                    .flex_1()
                    .text_size(px(text::BODY))
                    .font_medium()
                    .child(t!("composer-consult-others")),
            )
            .when(!empty, |el| {
                el.child(
                    div()
                        .id("consult-clear")
                        .test_support()
                        .text_size(px(text::BODY))
                        .text_color(muted)
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme.foreground))
                        .child(t!("composer-consult-clear"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.consult.consultants.clear();
                            this.consult.judge = None;
                            this.consult_effort = None;
                            this.consult_judge = false;
                            cx.notify();
                        })),
                )
            })
            .child(
                gpui_kit::component::button::Button::new("consult-pin")
                    .ghost()
                    .xsmall()
                    .selected(self.consult_pinned)
                    .icon(
                        Icon::new(if self.consult_pinned {
                            crate::assets::Lucide::Pin
                        } else {
                            crate::assets::Lucide::PinOff
                        })
                        .text_color(if self.consult_pinned {
                            theme.foreground
                        } else {
                            muted
                        }),
                    )
                    .tooltip(if self.consult_pinned {
                        t!("composer-consult-pinned")
                    } else {
                        t!("composer-consult-pin")
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.consult_pinned = !this.consult_pinned;
                        cx.notify();
                    })),
            );
        let note = match self.consult.style {
            Style::Advise => t!("composer-consult-advise-note", agent = main_agent),
            Style::Discuss => t!(
                "composer-consult-discuss-note",
                agent = main_agent,
                rounds = trek_core::orchestrate::DISCUSS_ROUNDS
            ),
            Style::Arena => {
                let (agent, model) = self.main_model(cx);
                let own = trek_core::orchestrate::family(&agent, &model);
                match self.arena_judge(cx) {
                    Some(j) if trek_core::orchestrate::family(&j.agent, &j.model) == own => {
                        t!("composer-consult-arena-note-any", agent = main_agent)
                    }
                    _ => t!("composer-consult-arena-note", agent = main_agent),
                }
            }
        };
        // An arena's designs all run at once: no more than can.
        let most = trek_core::orchestrate::MAX_RUNNING;
        let full = self.consult.style == Style::Arena && self.consult.consultants.len() >= most;
        let note = if full {
            t!("composer-consult-arena-full", note = note, most = most)
        } else {
            note
        };
        let picked = v_flex()
            .px(px(6.))
            .children(self.consult.consultants.iter().enumerate().map(|(i, c)| {
                let name = picked_models
                    .get(i)
                    .map(|m| model_name(m, &c.model))
                    .unwrap_or_else(|| c.model.clone());
                let choosing = self.consult_effort == Some(i);
                look::row(("consultant", i), choosing, cx)
                    .test_support()
                    .min_h(px(32.))
                    .child(ui::agent_glyph(&c.agent, cx))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        h_flex()
                            .id(("consultant-effort", i))
                            .test_support()
                            .gap(px(2.))
                            .text_color(muted)
                            .hover(|s| s.text_color(theme.foreground))
                            .child(pickers::effort_name(c.effort))
                            .child(Icon::new(IconName::ChevronRight).xsmall())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.consult_effort = if this.consult_effort == Some(i) {
                                    None
                                } else {
                                    Some(i)
                                };
                                this.consult_judge = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id(("consultant-remove", i))
                            .test_support()
                            .child(Icon::new(IconName::Close).xsmall().text_color(muted))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                if i < this.consult.consultants.len() {
                                    this.consult.consultants.remove(i);
                                }
                                this.consult_effort = None;
                                cx.notify();
                            })),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.consult_effort = if this.consult_effort == Some(i) {
                            None
                        } else {
                            Some(i)
                        };
                        this.consult_judge = false;
                        cx.notify();
                    }))
            }));
        // An arena's judge, with a side panel to pick another.
        let judge = (self.consult.style == Style::Arena).then(|| {
            let j = self.arena_judge(cx);
            let name = j
                .as_ref()
                .map(|j| {
                    format!(
                        "{} · {}",
                        model_name(&ws.models_for(&j.agent), &j.model),
                        pickers::effort_name(j.effort)
                    )
                })
                .unwrap_or_else(|| t!("composer-consult-no-judge").into());
            v_flex().px(px(6.)).pt(px(2.)).child(
                look::row("consult-judge", self.consult_judge, cx)
                    .test_support()
                    .min_h(px(32.))
                    .child(
                        Icon::new(crate::assets::Lucide::Scale)
                            .small()
                            .text_color(muted),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(muted)
                            .child(t!("composer-consult-judge")),
                    )
                    .children(j.as_ref().map(|j| ui::agent_glyph(&j.agent, cx)))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(Icon::new(IconName::ChevronRight).xsmall().text_color(muted))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.consult_judge = !this.consult_judge;
                        this.consult_effort = None;
                        cx.notify();
                    })),
            )
        });
        // Which agent's models to list: a row of tabs, so no logo sits beside a model it isn't.
        let rail_row = h_flex()
            .flex_wrap()
            .gap(px(2.))
            .px(px(6.))
            .pt(px(6.))
            .children(agents.iter().map(|a| {
                let active = rail.as_ref() == Some(a);
                let (target, tip) = (a.clone(), SharedString::from(a.display_name()));
                div()
                    .id(SharedString::from(format!("consult-rail-{}", a.key())))
                    .test_support()
                    .size(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(fluent::control(radius::BUTTON)))
                    .cursor_pointer()
                    .when(active, |el| el.bg(look::pressed(cx)))
                    .hover(|s| s.bg(look::chip_fill(cx)))
                    .tip(tip.clone())
                    .child(ui::agent_glyph(a, cx))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.consult_rail = Some(target.clone());
                        cx.notify();
                    }))
            }));
        let list = v_flex()
            .id("consult-models")
            .min_w_0()
            .px(px(6.))
            .pt(px(4.))
            .max_h(px(220.))
            .overflow_y_scroll()
            .children(rail.iter().flat_map(|agent| {
                models.iter().map(|m| {
                    let on = self
                        .consult
                        .consultants
                        .iter()
                        .any(|c| c.agent == *agent && same_model(&c.model, &m.id));
                    let (agent, model) = (agent.clone(), m.clone());
                    look::row(
                        SharedString::from(format!("consult-add-{}-{}", agent.key(), m.id)),
                        false,
                        cx,
                    )
                    .test_support()
                    .min_h(px(30.))
                    .when(full && !on, |el| el.opacity(0.45).cursor_default())
                    .child(div().flex_1().min_w_0().truncate().child(m.name.clone()))
                    .when(on, |el| el.child(Icon::new(IconName::Check).small()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let at = this
                            .consult
                            .consultants
                            .iter()
                            .position(|c| c.agent == agent && same_model(&c.model, &model.id));
                        let full = this.consult.style == Style::Arena
                            && this.consult.consultants.len()
                                >= trek_core::orchestrate::MAX_RUNNING;
                        match at {
                            Some(i) => _ = this.consult.consultants.remove(i),
                            None if full => return,
                            None => this.consult.consultants.push(consultant(
                                agent.clone(),
                                &model,
                                None,
                            )),
                        }
                        this.consult_effort = None;
                        cx.notify();
                    }))
                })
            }));
        let (m1, m2) = (me.clone(), me.clone());
        let main = look::surface(cx)
            .id("consult-menu-body")
            .test_support()
            .w(px(330.))
            .p_0()
            .pb(px(8.))
            .child(header)
            .child(
                div()
                    .px(px(12.))
                    .pb(px(6.))
                    .text_size(px(text::BODY))
                    .line_height(relative(1.4))
                    .text_color(muted)
                    .child(note),
            )
            .when(!empty, |el| el.child(picked))
            .children(judge)
            .child(
                v_flex()
                    .mt(px(6.))
                    .border_t_1()
                    .border_color(hairline)
                    .child(rail_row)
                    .child(list),
            )
            .child(
                v_flex()
                    // The switches hug their options: stretched, they'd trail an empty track.
                    .items_start()
                    .gap(px(8.))
                    .px(px(12.))
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(hairline)
                    .child(crate::ui::segmented(
                        "consult-style",
                        vec![
                            (Style::Advise, t!("composer-consult-advise")),
                            (Style::Discuss, t!("composer-consult-discuss")),
                            (Style::Arena, t!("composer-consult-arena")),
                        ],
                        self.consult.style,
                        move |v, _, cx| {
                            m1.update(cx, |c, cx| {
                                c.consult.style = v;
                                // An arena starts from one design per model family.
                                if v == Style::Arena && c.consult.consultants.is_empty() {
                                    c.consult.consultants = c.arena_defaults(cx);
                                }
                                if v == Style::Arena {
                                    c.consult
                                        .consultants
                                        .truncate(trek_core::orchestrate::MAX_RUNNING);
                                }
                                if v != Style::Arena {
                                    c.consult_judge = false;
                                }
                                cx.notify();
                            })
                        },
                        cx,
                    ))
                    .child(crate::ui::segmented(
                        "consult-then",
                        vec![
                            (true, t!("composer-consult-implement")),
                            (false, t!("composer-consult-report")),
                        ],
                        self.consult.implement,
                        move |v, _, cx| {
                            m2.update(cx, |c, cx| {
                                c.consult.implement = v;
                                cx.notify();
                            })
                        },
                        cx,
                    )),
            );
        let judges = self.consult_judge.then(|| {
            let (agent, model) = self.main_model(cx);
            let current = self.arena_judge(cx);
            let options = trek_core::orchestrate::judges((&agent, &model), &self.arena_options(cx));
            look::surface(cx)
                .id("consult-judges")
                .test_support()
                .w(px(230.))
                .max_h(px(300.))
                .overflow_y_scroll()
                .when(options.is_empty(), |el| {
                    el.child(
                        div()
                            .p(px(8.))
                            .text_size(px(text::BODY))
                            .text_color(muted)
                            .child(t!("composer-consult-no-judges")),
                    )
                })
                .children(options.into_iter().map(|(agent, m)| {
                    let on = current
                        .as_ref()
                        .is_some_and(|j| j.agent == agent && same_model(&j.model, &m.id));
                    look::picked_row(
                        SharedString::from(format!("consult-judge-{}-{}", agent.key(), m.id)),
                        on,
                        cx,
                    )
                    .test_support()
                    .child(ui::agent_glyph(&agent, cx))
                    .child(div().flex_1().min_w_0().truncate().child(m.name.clone()))
                    .when(on, |el| el.child(Icon::new(IconName::Check).small()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.consult.judge = Some(consultant(agent.clone(), &m, None));
                        this.consult_judge = false;
                        cx.notify();
                    }))
                }))
                .into_any_element()
        });
        let side = self.consult_effort.and_then(|i| {
            let c = self.consult.consultants.get(i)?;
            let efforts = picked_models
                .get(i)
                .and_then(|ms| ms.iter().find(|m| same_model(&c.model, &m.id)))
                .map(|m| m.efforts.clone())
                .filter(|e| !e.is_empty());
            let efforts = efforts.unwrap_or_else(|| {
                vec![
                    Effort::Low,
                    Effort::Medium,
                    Effort::High,
                    Effort::XHigh,
                    Effort::Max,
                ]
            });
            let current = c.effort;
            Some(
                look::surface(cx)
                    .w(px(170.))
                    .children(efforts.into_iter().map(|e| {
                        look::picked_row(
                            SharedString::from(format!("consult-eff-{}", e.as_str())),
                            e == current,
                            cx,
                        )
                        .test_support()
                        .child(div().flex_1().child(pickers::effort_name(e)))
                        .when(e == current, |el| {
                            el.child(Icon::new(IconName::Check).small())
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(c) = this.consult.consultants.get_mut(i) {
                                c.effort = e;
                            }
                            this.consult_effort = None;
                            cx.notify();
                        }))
                    }))
                    .into_any_element(),
            )
        });
        h_flex()
            .items_end()
            .gap(px(6.))
            .child(main)
            .children(side.or(judges))
            .into_any_element()
    }

    /// The Consult pill: quiet until models are picked, then their logos and how they'll be asked.
    fn consult_pill(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let open = self.consult_open;
        let empty = self.consult.consultants.is_empty();
        let names = self.consultant_names(pickers::effort_name, cx);
        let tip: SharedString = if empty {
            t!("composer-consult-tip").into()
        } else {
            let who: Vec<String> = self.consult.consultants.iter().map(|c| names(c)).collect();
            let who = who.join(", ");
            if self.consult_pinned {
                t!("composer-consulting-pinned", models = who)
            } else {
                t!("composer-consulting", models = who)
            }
            .into()
        };
        let style = match self.consult.style {
            Style::Advise => t!("composer-consult-advise"),
            Style::Discuss => t!("composer-consult-discuss"),
            Style::Arena => t!("composer-consult-arena"),
        };
        let logos = h_flex().children(self.consult.consultants.iter().take(4).enumerate().map(
            |(i, c)| {
                div()
                    .when(i > 0, |el| el.ml(px(-5.))) // scale: ok, logos overlap
                    .p(px(2.))
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .bg(look::card_fill(cx))
                    .child(ui::agent_logo(&c.agent, px(14.), cx))
            },
        ));
        // An agent that wouldn't get `delegate_task` can't consult: the pill says why, and opens
        // only to let go of consultants already picked.
        let agent = self.workspace.read(cx).chosen_prefs_in(&self.scope).agent;
        if let (Some(why), true) = (self.workspace.read(cx).consult_unavailable(&agent), empty) {
            return Pill::new("consult-pill")
                .tooltip(t!("composer-consult-refused-tip", why = why.shown()))
                .child(
                    Icon::new(crate::assets::Lucide::MessagesSquare)
                        .size(px(look::ICON))
                        .text_color(muted.opacity(0.5)),
                )
                .when(!compact, |p| {
                    p.child(
                        div()
                            .text_color(muted.opacity(0.5))
                            .child(t!("composer-consult")),
                    )
                })
                .into_any_element();
        }
        let entity = cx.entity();
        Popover::new("consult-menu")
            .anchor(Anchor::BottomLeft)
            .appearance(false)
            .open(open)
            .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                this.consult_open = *open;
                if !*open {
                    this.consult_effort = None;
                    this.consult_judge = false;
                }
                this.sync_overlay(cx);
                cx.notify();
            }))
            .trigger(
                // On while it has models to ask.
                Pill::new("consult-pill")
                    .open(open)
                    .selected(!empty)
                    .tooltip(tip)
                    .when(empty, |p| {
                        p.child(
                            Icon::new(crate::assets::Lucide::MessagesSquare)
                                .size(px(look::ICON))
                                .text_color(muted),
                        )
                        .when(!compact, |p| {
                            p.child(div().text_color(muted).child(t!("composer-consult")))
                        })
                    })
                    .when(!empty, |p| {
                        p.child(logos)
                            .when(!compact, |p| {
                                p.child(div().text_color(ui::muted_in(true, cx)).child(style))
                            })
                            .when(self.consult_pinned, |p| {
                                p.child(
                                    Icon::new(crate::assets::Lucide::Pin)
                                        .xsmall()
                                        .text_color(ui::muted_in(true, cx)),
                                )
                            })
                    }),
            )
            .content(move |_, _, cx| entity.update(cx, |c, cx| c.consult_menu(cx)))
            .into_any_element()
    }

    // ---------- stop ----------

    /// The sub-agents Stop asks about: with no turn running, and more than one of them out.
    fn stoppable_helpers(&self, cx: &App) -> Vec<(Helper, String)> {
        let ws = self.workspace.read(cx);
        ws.thread_id_in(&self.scope)
            .filter(|id| ws.live.get(*id).is_some_and(|l| l.turn_started.is_none()))
            .map(|id| ws.helpers_out(id))
            .unwrap_or_default()
    }

    fn open_stop(&mut self, open: bool, cx: &mut Context<Self>) {
        self.stop_open = open;
        self.stop_for = (open.then(|| self.workspace.read(cx).thread_id_in(&self.scope)))
            .flatten()
            .map(str::to_string);
        self.sync_overlay(cx);
        cx.notify();
    }

    /// The Stop button (or what stands in its place, when ⌘. was pressed), with the menu it opens
    /// over it when several sub-agents are out.
    fn with_stop_menu(&self, stop: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let entity = cx.entity();
        Popover::new("stop-menu")
            .anchor(Anchor::BottomRight)
            .appearance(false)
            .open(self.stop_open)
            // Only its click opens it (`Workspace::stop_pressed`): most stops ask nothing.
            .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                if !*open && this.stop_open {
                    this.open_stop(false, cx);
                    this.stop_shutting = true;
                    let composer = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = composer.update(cx, |this, _| this.stop_shutting = false);
                    });
                }
            }))
            .trigger(crate::background_strip::Trigger {
                open: self.stop_open,
                el: stop,
            })
            .content(move |_, _, cx| entity.update(cx, |c, cx| c.stop_menu(cx)))
            .into_any_element()
    }

    /// A row of the menu: `helper` stops, or all of them.
    fn stop_picked(&mut self, helper: Option<&Helper>, cx: &mut Context<Self>) {
        let thread = self.workspace.read(cx).thread_id_in(&self.scope);
        if let Some(id) = thread.map(str::to_string) {
            self.workspace.update(cx, |ws, cx| match helper {
                Some(helper) => ws.stop_helper(&id, helper, cx),
                None => ws.interrupt(&id, cx),
            });
        }
        self.open_stop(false, cx);
    }

    /// The sub-agents out, a row each that stops that one, and a row for all of them.
    fn stop_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let out = self.stoppable_helpers(cx);
        let muted = cx.theme().muted_foreground;
        let ring = ui::focus_ring(cx);
        let glyph = || {
            Icon::new(crate::assets::Lucide::Square)
                .size(px(12.))
                .text_color(muted)
        };
        let all = out.len();
        ui::menu_surface(cx)
            .id("stop-menu-card")
            .test_support()
            .w(px(300.))
            .p(px(4.))
            .child(
                div()
                    .px(px(8.))
                    .py(px(4.))
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(t!("composer-stop-which")),
            )
            .children(out.into_iter().enumerate().map(|(ix, (helper, name))| {
                let by_key = helper.clone();
                ui::menu_row(("stop-one", ix), false, cx)
                    .reachable_with(ring.clone())
                    .arrow_walk()
                    .role(Role::MenuItem)
                    .aria_label(name.clone())
                    .test_support()
                    .child(glyph())
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    // The popover takes Return and Space for itself, or they'd only close it.
                    .on_action(cx.listener(move |this, _: &Confirm, _, cx| {
                        this.stop_picked(Some(&by_key), cx)
                    }))
                    .on_click(
                        cx.listener(move |this, _, _, cx| this.stop_picked(Some(&helper), cx)),
                    )
            }))
            .child(div().mx(px(8.)).my(px(4.)).h(px(1.)).bg(cx.theme().border))
            .child(
                ui::menu_row("stop-all", false, cx)
                    .reachable_with(ring)
                    .arrow_walk()
                    .role(Role::MenuItem)
                    .aria_label(t!("composer-stop-all", count = all))
                    .test_support()
                    .child(glyph())
                    .child(t!("composer-stop-all", count = all))
                    .on_action(cx.listener(|this, _: &Confirm, _, cx| this.stop_picked(None, cx)))
                    .on_click(cx.listener(|this, _, _, cx| this.stop_picked(None, cx))),
            )
            .into_any_element()
    }

    // ---------- project + clone ----------

    fn project_label(&self, cx: &App) -> String {
        let ws = self.workspace.read(cx);
        ws.draft_project_in(&self.scope)
            .map(|p| ws.project_name(&p))
            .unwrap_or_else(|| t!("sidebar-no-project").into())
    }

    fn project_chip(&self, fit: FooterFit, cx: &mut Context<Self>) -> AnyElement {
        let label = self.project_label(cx);
        let ws = self.workspace.read(cx);
        let project = ws.draft_project_in(&self.scope);
        // The project's colour on its folder, as on its badge in the sidebar.
        let tint = project.as_ref().and_then(|p| ws.project_tint_at(p, cx));
        let projects: Vec<(String, std::path::PathBuf)> = ws
            .workspace_projects()
            .into_iter()
            .map(|p| (p.label(), p.path.clone()))
            .collect();
        let ws_entity = self.workspace.clone();
        let composer = cx.entity();
        let picker = look::chip_button(
            gpui_kit::component::button::Button::new("project-picker"),
            vec![
                Icon::new(IconName::FolderOpen)
                    .size(px(look::ICON))
                    .when_some(tint, |i, c| i.text_color(c))
                    .into_any_element(),
                fit.name(label.clone()).into_any_element(),
            ],
            cx,
        )
        .when(fit.cuts(), |b| b.tooltip(label))
        .min_w_0()
        .flex_shrink(1.)
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
            let ws = ws_entity.clone();
            // A thread of its own, in no project: a folder of its own to work in.
            let mut menu = menu
                .min_w(px(280.))
                .max_h(px(360.))
                .scrollable(true)
                // As the design has it, and the check no longer takes the icons' column.
                .when(fluent::WINDOWS, |menu| {
                    menu.check_side(gpui_kit::component::Side::Right)
                })
                .item(
                    PopupMenuItem::new(t!("sidebar-no-project"))
                        .checked(project.is_none())
                        .on_click(move |_, _, cx| {
                            ws.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx))
                        }),
                )
                .separator()
                .label(t!("sidebar-projects"));
            for (name, path) in projects.clone() {
                let ws = ws_entity.clone();
                let checked = project.as_ref() == Some(&path);
                menu = menu.item(
                    PopupMenuItem::new(name)
                        .when(fluent::WINDOWS, |item| item.icon(IconName::Folder))
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let path = path.clone();
                            ws.update(cx, |ws, cx| {
                                ws.navigate(
                                    Route::Draft {
                                        project: Some(path),
                                    },
                                    cx,
                                )
                            })
                        }),
                );
            }
            let ws = ws_entity.clone();
            let c = composer.clone();
            menu.separator()
                .item(
                    PopupMenuItem::new(t!("sidebar-open-folder"))
                        .icon(IconName::FolderOpen)
                        .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.open_folder(cx))),
                )
                .item(
                    PopupMenuItem::new(t!("sidebar-clone"))
                        .icon(IconName::Github)
                        .on_click(move |_, window, cx| {
                            let ws = c.read(cx).workspace.clone();
                            crate::clone_dialog::open(ws, window, cx)
                        }),
                )
        });
        look::gives_way(picker)
    }

    /// Where a draft runs: the project folder, or a worktree of its own (git projects). A quiet
    /// menu; the choice is fixed once the thread starts. `blocked`: why a worktree can't start
    /// from the project folder right now (no branch, or no commit, to start from).
    fn place_chip(
        &self,
        worktree: bool,
        blocked: Option<String>,
        words: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.clone();
        let scope = self.scope.clone();
        let label = place_words(worktree);
        let icon = if worktree {
            crate::assets::Lucide::GitBranchPlus
        } else {
            crate::assets::Lucide::FolderGit2
        };
        look::chip_button(
            gpui_kit::component::button::Button::new("env-place"),
            vec![
                Icon::new(icon)
                    .size(px(look::ICON))
                    .text_color(if worktree && blocked.is_some() {
                        palette::caution(cx)
                    } else {
                        theme.muted_foreground
                    })
                    .into_any_element(),
            ]
            .into_iter()
            .chain(words.then(|| div().child(label.clone()).into_any_element()))
            .collect(),
            cx,
        )
        .when(!words, |b| b.tooltip(label))
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
            let pick = |label: String, on: bool| {
                let (ws, scope) = (ws.clone(), scope.clone());
                PopupMenuItem::new(label)
                    .checked(worktree == on)
                    .on_click(move |_, _, cx| {
                        ws.update(cx, |ws, cx| {
                            let mut p = ws.prefs_in(&scope);
                            p.worktree = on;
                            ws.set_prefs_in(&scope, p, cx);
                        })
                    })
            };
            // The items have icons, which would take the check's place on the left.
            let menu = menu
                .min_w(px(240.))
                .check_side(gpui_kit::component::Side::Right)
                .label(t!("composer-place-title"))
                .item(
                    pick(t!("composer-place-local-option"), false)
                        .icon(crate::assets::Lucide::FolderGit2),
                )
                .item(
                    pick(t!("composer-place-worktree-option"), true)
                        .icon(crate::assets::Lucide::GitBranchPlus)
                        .disabled(blocked.is_some() && !worktree),
                );
            match blocked.clone() {
                Some(why) => menu.separator().label(why),
                None => menu,
            }
        })
        .into_any_element()
    }

    /// What [`Self::env_chips`] would say, each word and name as wide as `wide` finds it.
    fn lead(&self, with_project: bool, wide: impl Fn(&str) -> f32, cx: &App) -> Lead {
        let ws = self.workspace.read(cx);
        let is_draft = ws.is_draft_in(&self.scope);
        let main_draft = is_draft && with_project && self.scope == Scope::Main;
        let project = ws.draft_project_in(&self.scope).filter(|_| main_draft);
        let chosen = (ws.draft_machine(project.as_deref())).filter(|_| main_draft);
        let elsewhere = chosen.is_some();
        let on = |name: &str| wide(&t!("hub-source-on", machine = name));
        let mut lead = Lead::default();
        if with_project {
            lead.name(wide(&self.project_label(cx)));
        }
        if main_draft && (project.is_some() || !ws.machines.list.is_empty()) {
            match chosen.as_deref().and_then(|id| ws.machines.get(id)) {
                Some(m) => lead.name(on(&m.entry.name)),
                None => lead.word(wide(&t!("composer-on-this-computer"))),
            }
        }
        if let Some((name, _, doing)) = self.on_machine(cx) {
            lead.name(on(&name));
            lead.fixed += doing.map_or(0., |d| space::S + wide(&d));
        }
        let worktree = (ws.thread_in(&self.scope)).and_then(|t| t.worktree.as_ref());
        let draft_worktree = is_draft && ws.prefs_in(&self.scope).worktree;
        if worktree.is_some() {
            lead.word(wide(&t!("composer-worktree")));
        } else if is_draft && !(elsewhere && project.is_none()) {
            lead.word(wide(&place_words(draft_worktree)));
        }
        match ws.git_in(&self.scope) {
            _ if elsewhere => {}
            _ if worktree.is_some() => {
                let wt = worktree.unwrap();
                lead.name(wide(&wt.branch));
                lead.words += space::S + wide(&t!("composer-worktree-base", base = &wt.base));
            }
            Some(g) if g.is_repo => {
                let name = &branch_name(g);
                if draft_worktree {
                    lead.name(wide(name));
                    lead.fixed += space::S + wide(&t!("composer-worktree-from"));
                } else {
                    lead.name(wide(name));
                    lead.changes = changes_words(g).map(|(whole, short)| {
                        let chip = LEAD_CHIP + space::S;
                        (chip + wide(&whole), chip + wide(&short))
                    });
                }
            }
            Some(_) if ws.cwd_in(&self.scope).is_some() => lead.word(wide(&t!("composer-not-git"))),
            _ => {}
        }
        lead
    }

    /// Where the agent runs (this Mac: the project folder or the thread's worktree) and on which
    /// branch, with a branch switcher (not for worktrees: their branch is the thread's).
    /// What gives way in a narrow pane is `fit`'s to say ([`footer_fit`], from [`Self::lead`]).
    fn env_chips(&self, with_project: bool, fit: FooterFit, cx: &mut Context<Self>) -> AnyElement {
        let words = fit.words;
        let ws = self.workspace.read(cx);
        let git = ws.git_in(&self.scope).cloned();
        let cwd = ws.cwd_in(&self.scope);
        let has_cwd = cwd.is_some();
        let is_draft = ws.is_draft_in(&self.scope);
        let draft_worktree = ws.prefs_in(&self.scope).worktree;
        let worktree = ws.thread_in(&self.scope).and_then(|t| t.worktree.clone());
        // The main window's draft in a project picks the machine its thread starts on; a thread
        // on another machine names it. On another machine, this Mac's branch is beside the point.
        let main_draft = is_draft && with_project && self.scope == Scope::Main;
        let draft_project = ws.draft_project_in(&self.scope).filter(|_| main_draft);
        let elsewhere = main_draft && ws.draft_machine(draft_project.as_deref()).is_some();
        let has_machines = !ws.machines.list.is_empty();
        let theme = cx.theme().clone();
        // One that only says something (no menu): the controls' size and type, and nothing under
        // the pointer.
        let chip = |id: &'static str| {
            h_flex()
                .id(id)
                .h(px(look::CONTROL))
                .px(px(space::M))
                .gap(px(space::S))
                .rounded_control()
                .text_size(to_rems(look::LABEL))
                .text_color(theme.muted_foreground)
        };
        // A worktree needs a branch to start from (and a commit on it). The menu shows for any git
        // project, and whenever the draft is set to a worktree (its git state may not be in yet):
        // what it says is what sending does, and it can always go back to Local.
        let is_repo = git.as_ref().is_some_and(|g| g.is_repo);
        let blocked = match &git {
            Some(g) if g.is_repo && g.branch.is_none() => Some(t!("composer-place-no-branch")),
            Some(g) if g.is_repo && g.branches.is_empty() => Some(t!("composer-place-no-commits")),
            _ => None,
        };
        let place = if is_draft && (is_repo || draft_worktree) {
            Some(self.place_chip(draft_worktree, blocked, words, cx))
        } else if let Some(wt) = worktree.clone() {
            let tip = t!(
                "composer-worktree-tip",
                path = trek_core::paths::tildify(&wt.path)
            );
            Some(
                chip("env-worktree")
                    .test_support()
                    .child(
                        Icon::new(crate::assets::Lucide::GitBranchPlus)
                            .size(px(look::ICON))
                            .text_color(theme.muted_foreground),
                    )
                    .when(words, |el| el.child(t!("composer-worktree")))
                    .tip(tip.clone())
                    .into_any_element(),
            )
        } else if is_draft {
            Some(
                chip("env-local")
                    .test_support()
                    .child(
                        Icon::new(crate::assets::Lucide::FolderGit2)
                            .size(px(look::ICON))
                            .text_color(theme.muted_foreground),
                    )
                    .when(words, |el| el.child(place_words(false)))
                    .tip(t!("composer-place-local-tip"))
                    .into_any_element(),
            )
        } else {
            // A thread in the project folder is the usual case: only a worktree is worth a chip.
            None
        };
        let branch: Option<AnyElement> = match git {
            // The thread's own branch, off its base.
            _ if worktree.is_some() => worktree.map(|wt| {
                chip("env-branch")
                    .test_support()
                    .min_w_0()
                    .tip(t!(
                        "composer-worktree-branch-tip",
                        branch = &wt.branch,
                        base = &wt.base
                    ))
                    .child(
                        Icon::new(crate::assets::Lucide::GitBranch)
                            .size(px(look::ICON))
                            .text_color(theme.muted_foreground),
                    )
                    .child(fit.name(wt.branch.clone()))
                    .when(words, |el| {
                        el.child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(t!("composer-worktree-base", base = wt.base)),
                        )
                    })
                    .into_any_element()
            }),
            // A draft headed for a worktree: the branch it starts from, with no switcher (switching
            // would check another branch out in the project folder, not pick a base).
            Some(g) if is_draft && draft_worktree && g.is_repo => Some(
                chip("env-base")
                    .test_support()
                    .min_w_0()
                    .child(
                        Icon::new(crate::assets::Lucide::GitBranch)
                            .size(px(look::ICON))
                            .text_color(theme.muted_foreground),
                    )
                    .when_some(g.branch.clone(), |el, b| {
                        el.child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(t!("composer-worktree-from")),
                        )
                        .child(fit.name(b))
                    })
                    .when(g.branch.is_none(), |el| {
                        el.text_color(palette::caution(cx))
                            .child(t!("composer-detached-head"))
                    })
                    .tip(match &g.branch {
                        Some(b) => t!("composer-worktree-base-branch-tip", branch = b),
                        None => t!("composer-worktree-base-tip").into(),
                    })
                    .into_any_element(),
            ),
            Some(g) if g.is_repo => {
                let name = branch_name(&g);
                let ws_entity = self.workspace.clone();
                let branches = g.branches.clone();
                let elsewhere = g.elsewhere.clone();
                let current = g.branch.clone();
                let default = g.default_branch.clone();
                let status = changes_words(&g);
                Some(look::gives_way(
                    look::chip_button(
                        gpui_kit::component::button::Button::new("branch-chip"),
                        vec![
                            Icon::new(crate::assets::Lucide::GitBranch)
                                .size(px(look::ICON))
                                // Muted on any branch: the name says which, and colour is
                                // kept for what needs the user.
                                .text_color(theme.muted_foreground)
                                .into_any_element(),
                            fit.name(name.clone()).into_any_element(),
                        ],
                        cx,
                    )
                    .when(fit.cuts(), |b| b.tooltip(name))
                    .min_w_0()
                    .flex_shrink(1.)
                    .dropdown_menu_with_anchor(
                        Anchor::TopLeft,
                        move |mut menu, _, cx| {
                            // Read as the menu opens: an agent may have started since the chip drew.
                            let blocked = cwd
                                .as_deref()
                                .and_then(|c| ws_entity.read(cx).switch_blocked(c))
                                .map(|why| why.shown().into_owned());
                            menu = menu
                                .min_w(px(220.))
                                .max_h(px(320.))
                                .scrollable(true)
                                .when(fluent::WINDOWS, |menu| {
                                    menu.check_side(gpui_kit::component::Side::Right)
                                })
                                .label(
                                    blocked
                                        .clone()
                                        .unwrap_or_else(|| t!("composer-branch-switch").into()),
                                );
                            if let Some(cwd) = cwd.clone() {
                                let ws = ws_entity.clone();
                                menu = menu.item(
                                    PopupMenuItem::new(t!("composer-branch-new"))
                                        .disabled(blocked.is_some())
                                        .on_click(move |_, window, cx| {
                                            crate::panels::git::open_new_branch_dialog(
                                                ws.clone(),
                                                cwd.clone(),
                                                window,
                                                cx,
                                            )
                                        }),
                                );
                            }
                            for b in branches.clone() {
                                let (ws, cwd) = (ws_entity.clone(), cwd.clone());
                                let is_current = Some(&b) == current.as_ref();
                                // Git won't check out a branch another worktree has (a worktree thread's).
                                let taken = elsewhere.contains(&b);
                                let label = match (Some(&b) == default.as_ref(), taken) {
                                    (_, true) => t!("composer-branch-taken", branch = &b),
                                    (true, false) => t!("composer-branch-default", branch = &b),
                                    (false, false) => b.clone(),
                                };
                                menu = menu.item(
                                    PopupMenuItem::new(label)
                                        .checked(is_current)
                                        .disabled(!is_current && (taken || blocked.is_some()))
                                        .on_click(move |_, _, cx| {
                                            let b = b.clone();
                                            if let Some(cwd) = cwd.clone() {
                                                ws.update(cx, |ws, cx| ws.switch_branch(cwd, b, cx))
                                            }
                                        }),
                                );
                            }
                            menu
                        },
                    ),
                ))
                .map(|branch| {
                    // What's changed, beside the branch: it opens Source control, where they are.
                    // Uncommitted work is normal, not a warning: quiet, like the branch's details.
                    let (s, tip) = match (status, fit.changes) {
                        (Some((whole, _)), Changes::Whole) => {
                            (whole, t!("composer-source-control").into())
                        }
                        (Some((whole, short)), Changes::Short) => (
                            short,
                            t!("composer-source-control-changes", changes = whole),
                        ),
                        _ => return branch,
                    };
                    let ws = self.workspace.clone();
                    let muted = theme.muted_foreground;
                    h_flex()
                        .min_w_0()
                        .gap(px(2.))
                        .child(branch)
                        .child(
                            gpui_kit::component::button::Button::new("changes-to-git")
                                .ghost()
                                .small()
                                .flex_none()
                                .h(px(look::CONTROL))
                                .rounded(px(fluent::control(radius::CONTROL)))
                                .child(
                                    h_flex()
                                        .gap(px(space::S))
                                        .text_size(to_rems(look::LABEL))
                                        .text_color(muted)
                                        .child(
                                            Icon::new(crate::assets::Lucide::GitCompare)
                                                .size(px(look::ICON)),
                                        )
                                        .child(s),
                                )
                                .tooltip(tip)
                                .on_click(move |_, _, cx| {
                                    ws.update(cx, |_, cx| {
                                        cx.emit(crate::workspace::WorkspaceEvent::OpenTool(
                                            crate::workspace::PanelTool::Git,
                                        ))
                                    })
                                }),
                        )
                        .into_any_element()
                })
            }
            Some(_) if has_cwd => Some(
                chip("env-nogit")
                    .text_color(theme.muted_foreground)
                    .child(Icon::new(crate::assets::Lucide::GitBranch).size(px(look::ICON)))
                    .when(words, |el| el.child(t!("composer-not-git")))
                    .when(!words, |el| el.tip(t!("composer-not-git")))
                    .into_any_element(),
            ),
            _ => None,
        };
        // No project and no machine paired: nowhere else to start, so no chip for it.
        let machine = (main_draft && (draft_project.is_some() || has_machines))
            .then(|| self.machine_chip(draft_project.clone(), fit, cx));
        let on_machine = self.on_machine_chip(fit, cx);
        // A thread in no project on another machine runs in its home folder there, not "Local".
        let place = place.filter(|_| !elsewhere || draft_project.is_some());
        let project = with_project.then(|| self.project_chip(fit, cx));
        // Over the user's art each chip sits on the card's own ground, as it does in the card.
        let on_art = self.workspace.read(cx).draft_on_art(&self.scope);
        let grounded = |id: &'static str, chip: Option<AnyElement>| {
            chip.map(|chip| {
                if !on_art {
                    return chip;
                }
                look::ground(div(), cx)
                    .id(id)
                    .test_support()
                    .min_w_0()
                    .child(chip)
                    .into_any_element()
            })
        };
        h_flex()
            .min_w_0()
            .gap(px(look::GAP))
            .children(grounded("ground-project", project))
            .children(grounded("ground-machine", machine))
            .children(grounded("ground-on-machine", on_machine))
            .children(grounded("ground-place", place))
            .children(grounded("ground-branch", branch.filter(|_| !elsewhere)))
            .into_any_element()
    }

    /// The thread's worktree folder is gone: say so, and offer the ways on. Messages wait.
    fn missing_worktree(
        &self,
        wt: &trek_core::worktree::Worktree,
        id: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let (ws1, ws2, id2) = (self.workspace.clone(), self.workspace.clone(), id.clone());
        h_flex()
            .id("worktree-missing")
            .test_support()
            .px(px(look::PAD))
            .py(px(8.))
            .gap(px(8.))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.07))
            .child(
                Icon::new(IconName::TriangleAlert)
                    .small()
                    .text_color(palette::caution(cx)),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(to_rems(text::LABEL))
                            .font_medium()
                            .child(t!("composer-worktree-missing")),
                    )
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(t!("composer-worktree-missing-note", branch = &wt.branch)),
                    ),
            )
            // Where another app's worktree was is that app's to fill again.
            .when(
                self.workspace.read(cx).worktree_owner(&id).is_none(),
                |el| {
                    el.child(
                        gpui_kit::component::button::Button::new("wt-recreate")
                            .small()
                            .outline()
                            .label(t!("composer-worktree-recreate"))
                            .on_click({
                                let id = id.clone();
                                move |_, _, cx| {
                                    let id = id.clone();
                                    ws1.update(cx, |ws, cx| ws.recreate_worktree(&id, cx))
                                }
                            }),
                    )
                },
            )
            .child(
                gpui_kit::component::button::Button::new("wt-local")
                    .small()
                    .ghost()
                    .label(t!("composer-worktree-run-local"))
                    .on_click(move |_, _, cx| {
                        let id = id2.clone();
                        ws2.update(cx, |ws, cx| ws.run_in_project_folder(&id, cx))
                    }),
            )
            .into_any_element()
    }
}

impl PickerHost for Composer {
    fn holds_switches(&self) -> bool {
        true
    }

    fn pickers(&mut self) -> &mut Pickers {
        &mut self.pickers
    }

    fn pickers_ref(&self) -> &Pickers {
        &self.pickers
    }

    fn workspace(&self) -> &Entity<Workspace> {
        &self.workspace
    }

    fn scope(&self) -> &Scope {
        &self.scope
    }

    fn input(&self) -> &Entity<TextareaState> {
        &self.input
    }

    fn overlay_changed(&mut self, cx: &mut Context<Self>) {
        self.sync_overlay(cx);
    }
}

/// `text` with `@path` references to `files` after it, and a space after them (`text` as it is
/// without files). `media::split_attached` reads them back off.
pub fn with_files(text: &str, files: &[PathBuf]) -> String {
    if files.is_empty() {
        return text.to_string();
    }
    let refs: Vec<String> = files
        .iter()
        .map(|p| trek_core::media::mention_of(&p.display().to_string()))
        .collect();
    let mut v = text.to_string();
    if !v.is_empty() && !v.ends_with(' ') {
        v.push(' ');
    }
    v.push_str(&refs.join(" "));
    v.push(' ');
    v
}

/// A new line typed on a `-`, `1.`, checklist or `>` line carries it on, as in Notes
/// (`notes::newline`); typed on an empty item, it ends the list instead. Whether it did: on any
/// other line the textarea makes the new line itself. Only the span that changes is replaced, so
/// the tokens around it and the textarea's undo stay as they are.
pub(crate) fn continue_list(
    input: &Entity<TextareaState>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    input.update(cx, |s, cx| {
        let text = s.value().to_string();
        let sel = s.selected_range();
        let edit = trek_core::notes::newline(&text, sel.clone());
        if edit.text == format!("{}\n{}", &text[..sel.start], &text[sel.end..]) {
            return false;
        }
        let (old, new) = changed_span(&text, &edit.text);
        s.set_selected_range(old, cx);
        s.replace(edit.text[new].to_string(), window, cx);
        s.set_selected_range(edit.selection, cx);
        true
    })
}

/// Where `a` and `b` differ, as a range of each: what's between their common start and end.
fn changed_span(a: &str, b: &str) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
    let start = a
        .char_indices()
        .zip(b.chars())
        .find(|((_, x), y)| x != y)
        .map(|((i, _), _)| i)
        .unwrap_or(a.len().min(b.len()));
    let room = a.len().min(b.len()) - start;
    let end = a[start..]
        .chars()
        .rev()
        .zip(b[start..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .scan(0, |sum, n| {
            *sum += n;
            Some(*sum)
        })
        .take_while(|sum| *sum <= room)
        .last()
        .unwrap_or(0);
    (start..a.len() - end, start..b.len() - end)
}

impl Attaching for Composer {
    fn outbox(&mut self) -> &mut Outbox {
        &mut self.outbox
    }

    fn target(&self, cx: &App) -> String {
        // A board's is the same before its thread is made and after.
        if let Some(board) = &self.on_board {
            return format!("design:{}", board.board);
        }
        let ws = self.workspace.read(cx);
        match ws.thread_id_in(&self.scope) {
            Some(id) => format!("thread:{id}"),
            // What's typed for a session stays with Study, apart from any draft's.
            None if ws.is_study_in(&self.scope) => "study".into(),
            None if ws.is_draft_in(&self.scope) => format!(
                "draft:{}",
                ws.draft_project_in(&self.scope)
                    .map(|p| p.display().to_string())
                    .unwrap_or_default()
            ),
            None => String::new(),
        }
    }

    fn send_held(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = self.input.clone();
        self.submit(input, window, cx);
    }

    fn tiles_files(&self) -> bool {
        true
    }

    fn land_elsewhere(&mut self, target: &str, paths: Vec<PathBuf>) {
        let mut drafts = self.drafts.borrow_mut();
        let draft = drafts.entry(target.to_string()).or_default();
        for path in paths {
            if !draft.images.contains(&path) {
                draft.images.push(path);
            }
        }
    }
}

/// Below this card width Consult and Plan are down to their icons. What the agent may touch keeps
/// its words: it's what must be read before a message goes.
const COMPACT: f32 = 600.;
/// Below this card width the composer's pills get their narrowest form.
const NARROW: f32 = 472.;
/// The same beside a board, where the row has no access level, Consult or Plan to share with.
const NARROW_BESIDE_BOARD: f32 = 330.;
/// How much sooner they do with the context ring out: its own place, and room for a model name
/// longer than most.
const RING_ROOM: f32 = 75.;
/// And with the mic there.
const MIC_ROOM: f32 = 35.;
/// Past the narrow form, what the model pill needs to name the account too ("Default", "Work").
const ACCOUNT_ROOM: f32 = 130.;
/// What the pill that names what the turn waits for ("Needs your yes") takes over the send
/// button it stands in for: the pills get their narrow form that much sooner.
const AWAIT_ROOM: f32 = 93.;
/// The model pill with its agent's glyph and a short name whole ("Mock Swift", "Fable 5.2").
const MODEL_ROOM: f32 = 100.;
/// A pill down to its icon, and the context ring in its place.
const ICON_PILL: f32 = 30.;
const RING: f32 = 40.;
/// What stands in the composer's row of controls beside the model pill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowAsk {
    /// The turn waits on the user: how many letters the pill saying so has.
    pub awaiting: Option<usize>,
    /// The Consult pill has no models picked and its menu is shut: it can go.
    pub spare_consult: bool,
    /// The other pills (access, Plan, Restate first), each down to its icon.
    pub pills: usize,
    pub ring: bool,
    pub mic: bool,
}

/// What a narrow row of controls keeps, so the model pill keeps its name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowFit {
    /// The waiting pill says what it waits for; without it, its glyph alone (the words are in
    /// its tooltip and on the card above).
    pub awaiting_words: bool,
    /// The Consult pill is drawn.
    pub consult: bool,
}

impl RowFit {
    const ALL: Self = Self {
        awaiting_words: true,
        consult: true,
    };
}

/// What gives way in a row of controls `width` wide (the card's), in its narrow form: the model
/// pill is the last to. First a Consult pill nothing is picked in goes, then the waiting pill's
/// words (and the Consult pill is back if that left room for it); only then is the model's name
/// cut short.
pub(crate) fn row_fit(width: f32, ask: RowAsk) -> RowFit {
    let room = |words: bool, consult: bool| {
        // +, the model pill, the pills, the spacer, what's at the right end.
        let mut items = 4 + ask.pills;
        let mut taken = look::CONTROL + ICON_PILL * ask.pills as f32 + 4.;
        if consult {
            items += 1;
            taken += ICON_PILL;
        }
        if ask.ring {
            items += 1;
            taken += RING;
        }
        if ask.mic {
            items += 1;
            taken += look::CONTROL;
        }
        taken += match ask.awaiting {
            // The glyph, the gap and the pill's own padding, then the words.
            Some(letters) if words => 38. + 6.3 * letters as f32,
            _ => look::CONTROL,
        };
        width - look::ROW_START - space::M - taken - look::GAP * (items - 1) as f32
    };
    let consult = !ask.spare_consult || room(true, true) >= MODEL_ROOM;
    let awaiting_words = ask.awaiting.is_none() || room(true, consult) >= MODEL_ROOM;
    let consult = consult || !awaiting_words && room(false, true) >= MODEL_ROOM;
    RowFit {
        awaiting_words,
        consult,
    }
}

/// A branch's name, or what stands for it when there is none.
fn branch_name(g: &crate::workspace::GitInfo) -> String {
    (g.branch.clone()).unwrap_or_else(|| t!("composer-detached-head"))
}

/// Where a new thread runs: the project's folder, or a worktree of its own.
fn place_words(worktree: bool) -> String {
    if worktree {
        t!("composer-place-worktree")
    } else {
        t!("composer-place-local")
    }
}

/// What's changed on a branch, whole ("2 changed · ↑1") and short ("2 ↑1").
fn changes_words(g: &crate::workspace::GitInfo) -> Option<(String, String)> {
    match (g.changed, g.ahead) {
        (0, 0) => None,
        (c, 0) => Some((t!("composer-branch-changed", changed = c), c.to_string())),
        (0, a) => Some((format!("↑{a}"), format!("↑{a}"))),
        (c, a) => Some((
            t!("composer-branch-changed-ahead", changed = c, ahead = a),
            format!("{c} ↑{a}"),
        )),
    }
}

/// Where the thread runs, as the strip under the card says it.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) struct Lead {
    /// How many it says it in, what's changed aside.
    pub chips: usize,
    /// The names, each cut short when all else has given way: the project, another computer,
    /// the branch.
    pub names: [f32; 3],
    /// The words an icon can stand for ("On this Mac", "Local"), all together.
    pub words: f32,
    /// The words no icon can stand for ("asleep").
    pub fixed: f32,
    /// What's changed on the branch, whole and short.
    pub changes: Option<(f32, f32)>,
}

/// A chip down to its icon.
const LEAD_CHIP: f32 = look::ICON + 2. * space::M;
/// What of a name stays while the words beside it do, and while the count of changes does.
const NAME_ROOM: f32 = 120.;
const NAME_LEAST: f32 = 48.;

impl Lead {
    fn name(&mut self, width: f32) {
        self.chips += 1;
        if let Some(free) = self.names.iter_mut().find(|n| **n == 0.) {
            *free = width;
        }
    }

    fn word(&mut self, width: f32) {
        self.chips += 1;
        self.words += space::S + width;
    }

    /// How wide it is with what `fit` keeps, no name wider than `most`.
    fn width(&self, fit: FooterFit, most: f32) -> f32 {
        let names = (self.names.iter().filter(|n| **n > 0.)).map(|n| space::S + n.min(most));
        let changes = match (self.changes, fit.changes) {
            (Some((whole, _)), Changes::Whole) => look::GAP + whole,
            (Some((_, short)), Changes::Short) => look::GAP + short,
            _ => 0.,
        };
        self.chips as f32 * LEAD_CHIP
            + look::GAP * self.chips.saturating_sub(1) as f32
            + names.sum::<f32>()
            + if fit.words { self.words } else { 0. }
            + self.fixed
            + changes
    }

    /// The widest a name can be with what `fit` keeps in `room`: a short one is whole, and the
    /// long ones share what that leaves.
    fn most(&self, fit: FooterFit, room: f32) -> f32 {
        let mut left = (room - self.width(fit, 0.)).max(0.);
        let mut names = self.names.to_vec();
        names.retain(|n| *n > 0.);
        names.sort_by(f32::total_cmp);
        for (i, name) in names.iter().enumerate() {
            let share = (left / (names.len() - i) as f32).floor();
            if *name > share {
                return share;
            }
            left -= name;
        }
        f32::INFINITY
    }
}

/// What the strip under the card says, each as wide as it's drawn.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub(crate) struct FooterAsk {
    pub lead: Lead,
    pub cost: Option<f32>,
    pub cache: Option<f32>,
    /// The note that another thread edits the folder (it cuts its own words short).
    pub crowded: bool,
    /// Terminal, whole and down to its icon.
    pub terminal: Option<(f32, f32)>,
}

/// How the strip says what's changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Changes {
    Whole,
    Short,
    Gone,
}

/// What the strip keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FooterFit {
    pub cost: bool,
    pub cache: bool,
    /// The words an icon can stand for, Terminal's too.
    pub words: bool,
    pub changes: Changes,
    /// The widest a name may be: infinite with every name whole.
    pub most: f32,
}

impl FooterFit {
    const ALL: Self = Self {
        cost: true,
        cache: true,
        words: true,
        changes: Changes::Whole,
        most: f32::INFINITY,
    };

    /// Whether a name is cut short.
    fn cuts(self) -> bool {
        self.most.is_finite()
    }

    /// A name, no wider than it may be.
    fn name(self, name: impl Into<SharedString>) -> Div {
        div()
            .min_w_0()
            .when(self.cuts(), |el| el.max_w(px(self.most)))
            .truncate()
            .child(name.into())
    }

    /// The lead's share of the strip: less beside a note, and less again beside a warning.
    fn share(self, ask: FooterAsk) -> f32 {
        if ask.crowded {
            0.45
        } else if self.cost && ask.cost.is_some() || self.cache && ask.cache.is_some() {
            0.7
        } else {
            1.
        }
    }
}

/// The strip's gap, its padding each side (its words stand under the message's), and the least of the folder note worth drawing.
const FOOTER_GAP: f32 = 12.;
const FOOTER_PAD: f32 = look::PAD + 1.;
const CROWDED_LEAST: f32 = 120.;

/// What a strip `width` wide (the card's) keeps, on its one line. The cache note goes first, then
/// the cost, each whole rather than cut or drawn over its neighbour; then the words an icon can
/// stand for; then the word in what's changed, and all of it. The names are the last to be cut.
pub(crate) fn footer_fit(width: f32, ask: FooterAsk) -> FooterFit {
    // What the lead has with `fit` beside it.
    let room = |fit: FooterFit| {
        // The lead and the spacer, then whatever else is there.
        let mut items = 2;
        let mut taken = 0.;
        let mut add = |w: Option<f32>| {
            if let Some(w) = w {
                items += 1;
                taken += w;
            }
        };
        add(ask.cost.filter(|_| fit.cost));
        add(ask.cache.filter(|_| fit.cache));
        add(ask.crowded.then_some(CROWDED_LEAST));
        add(ask
            .terminal
            .map(|(whole, icon)| if fit.words { whole } else { icon }));
        width - 2. * FOOTER_PAD - taken - FOOTER_GAP * (items - 1) as f32
    };
    let fits = |fit: FooterFit, most: f32| {
        ask.lead.width(fit, most) <= room(fit).min(width * fit.share(ask))
    };
    // A note stays while the lead has its share of the strip.
    let beside = |fit: FooterFit| {
        let lead = ask.lead.width(fit, f32::INFINITY);
        fits(fit, NAME_ROOM) && lead.min(width * fit.share(ask)) <= room(fit)
    };
    let all = FooterFit::ALL;
    let no_cache = FooterFit {
        cache: false,
        ..all
    };
    let no_notes = FooterFit {
        cost: false,
        ..no_cache
    };
    let icons = FooterFit {
        words: false,
        ..no_notes
    };
    let short = FooterFit {
        changes: Changes::Short,
        ..icons
    };
    let fit = if beside(all) {
        all
    } else if beside(no_cache) {
        no_cache
    } else if fits(no_notes, NAME_ROOM) {
        no_notes
    } else if fits(icons, NAME_ROOM) {
        icons
    } else if fits(short, NAME_LEAST) {
        short
    } else {
        FooterFit {
            changes: Changes::Gone,
            ..short
        }
    };
    let lead_room = room(fit).min(width * fit.share(ask));
    FooterFit {
        most: ask.lead.most(fit, lead_room),
        ..fit
    }
}

/// A menu row that answers to an id of its own.
fn named(label: impl Into<SharedString>, id: &'static str) -> PopupMenuItem {
    let label = label.into();
    PopupMenuItem::element(move |_, _| h_flex().id(id).test_support().w_full().child(label.clone()))
}

/// A + menu row that names a key typed in the prompt, the key in the quiet text to its right (as
/// the thread menu shows its shortcuts).
fn hinted(label: impl Into<SharedString>, key: &'static str, id: &'static str) -> PopupMenuItem {
    let label = label.into();
    PopupMenuItem::element(move |_, cx| {
        h_flex()
            .id(id)
            .test_support()
            .w_full()
            .gap_4()
            .justify_between()
            .child(label.clone())
            .child(
                div()
                    .flex_none()
                    .text_size(to_rems(text::META))
                    .text_color(cx.theme().muted_foreground)
                    .child(key),
            )
    })
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("Composer");
        self.redraw_when_chip_goes(cx);
        // An attachment alone is a message not sent yet, as typing is.
        let attached = (self.outbox.paths.iter())
            .chain(&self.outbox.files)
            .cloned()
            .collect::<Vec<_>>();
        if attached != self.attached_noted {
            self.attached_noted = attached;
            cx.defer_in(window, |this, _, cx| this.note_unsent(cx));
        }
        self.redraw_when_cache_lapses(cx);
        let ws = self.workspace.read(cx);
        let prefs = ws.prefs_in(&self.scope);
        // A board's box starts something each time: none of it is a turn of the thread beside it.
        let thread = match self.on_board {
            Some(_) => None,
            None => ws.thread_in(&self.scope).cloned(),
        };
        let is_draft = ws.is_draft_in(&self.scope);
        // Study's composer starts a session: no project, worktree or plan mode to choose.
        let study = ws.is_study_in(&self.scope);
        // A study session: the learner thinks out loud here; no branch, changes or plan mode.
        let session = ws.is_study_session_in(&self.scope);
        // No agent is ready: the message can be written, and nothing here names an agent.
        let no_agent = ws.no_agent_yet(&self.scope);
        let first_look = ws.first_look();
        let has_machines = !ws.machines.list.is_empty();
        let main = self.scope.in_main_window();
        let follow_up = ws.settings.general.follow_up;
        let own_turn = thread
            .as_ref()
            .is_some_and(|t| matches!(t.run_state, RunState::Working | RunState::NeedsYou));
        // Its turn is over but it waits on sub-agents (Trek's, or its agent's own in the background).
        let children_working = thread
            .as_ref()
            .is_some_and(|t| !ws.running_children(&t.id).is_empty() || ws.waiting(&t.id));
        let live = thread.as_ref().and_then(|t| ws.live.get(&t.id));
        // The API cost estimate: changes as usage is reported, not per token.
        let billing = thread.as_ref().and_then(|t| ws.billing_of(t));
        let spend = live.and_then(|l| l.spend.clone()).unwrap_or_default();
        let cost_label = crate::cost::label(billing.as_ref(), &spend);
        // Beside the estimate: how much of the prompts the cache served (a model on this Mac
        // has no estimate and no cache to speak of).
        let cache_hits = cost_label
            .as_ref()
            .and_then(|_| crate::cost::CacheHits::of(&spend));
        let billing_tip = crate::cost::billing_note(billing.as_ref());
        let theme = cx.theme().clone();
        let empty = self.input.read(cx).value().trim().is_empty()
            && self.outbox.is_empty()
            && self.quotes.is_empty()
            && self.outbox.saving == 0;
        // Stop also ends sub-agents still at work after their parent's turn, unless there's a
        // message to send: the parent is free to take it.
        let running = own_turn || (children_working && empty);
        // With a message to send the button does what Enter does, steering or queueing it (its
        // tip says which), and ⌘. still stops. An edited message goes only once the turn is over.
        let stops = running && (empty || self.editing.is_some());
        // The turn waits on the user (its own card above, or a sub-agent's): the button says so,
        // in the colour of what needs them, rather than offer Stop as if it were at work.
        let awaiting = thread.as_ref().filter(|_| own_turn).and_then(|t| {
            let first = |id: &str| ws.live.get(id).and_then(|l| l.permissions.first());
            let asking = first(&t.id).or_else(|| first(&ws.sub_agent_asking(&t.id)?))?;
            Some(awaiting_glyph(asking.prompt.as_ref()))
        });
        let thread_id = thread.as_ref().map(|t| t.id.clone());
        let plugin_thread = thread_id.clone();
        let context = thread
            .as_ref()
            .and_then(|t| ws.live.get(&t.id))
            .and_then(|l| l.context);
        // No ring to hold the card up (another thread, or one with nothing reported yet).
        if context.is_none() {
            self.context_open = false;
        }
        // The pills keep their words down to this card width; the pill that says what the turn
        // waits for is wider than the send button it stands in for, so they go that much sooner
        // (else the model pill is squeezed to its glyph).
        let compact_below = COMPACT + if awaiting.is_some() { AWAIT_ROOM } else { 0. };
        let compact = self.width.get() < px(compact_below);
        // Past `QUIET`, or while Compact now runs and says what it freed: the compaction itself
        // drops the window below it, and the card must stay.
        let ring_out = context.is_some_and(|(used, window)| {
            used as f32 / window as f32 >= crate::context_popover::QUIET
                || !matches!(self.compact, crate::context_popover::Compact::Idle)
                || self.context_open
        });
        // A side bar's width (the editor's AI side bar): the model pill drops its effort and
        // cuts its name shorter, so the send button stays in view. What sits beside the send
        // button takes room from them.
        let narrow_below = if self.on_board.is_some() {
            NARROW_BESIDE_BOARD
        } else {
            NARROW
        } + if ring_out { RING_ROOM } else { 0. }
            + if dictate::available() || dictate::fallback().is_some() {
                MIC_ROOM
            } else {
                0.
            }
            + if awaiting.is_some() { AWAIT_ROOM } else { 0. };
        let narrow = self.width.get() < px(narrow_below);
        // Narrower still (a split's pane), the model pill keeps its name and others give way.
        let row_ask = RowAsk {
            awaiting: awaiting.as_ref().map(|a| a.1.chars().count()),
            spare_consult: self.consult.consultants.is_empty() && !self.consult_open,
            pills: 1 + usize::from(!study && !session) + usize::from(self.restate),
            ring: ring_out,
            mic: dictate::available() || dictate::fallback().is_some(),
        };
        let fit = if narrow {
            row_fit(self.width.get().as_f32(), row_ask)
        } else {
            RowFit::ALL
        };
        // The strip under the card: what it would say, measured, and what there's room for.
        // Where it runs is said there at every width, for a new thread and one under way alike.
        // With no agent here it would only be in the way, unless a paired machine's could answer.
        let preparing = live.is_some_and(|l| l.preparing);
        let where_under = !study && !session && (!no_agent || has_machines);
        // The AI side bar's new chat works in the IDE folder: it has no project to pick.
        let with_project = is_draft && self.scope != Scope::Ide;
        let on_art = ws.draft_on_art(&self.scope);
        let terminal = main && !study && !session && !no_agent;
        let footer_ask = {
            let size = to_rems(look::LABEL).to_pixels(window.rem_size());
            let font = window.text_style().font();
            let wide = |s: &str| {
                let run = TextRun {
                    len: s.len(),
                    font: font.clone(),
                    color: theme.muted_foreground,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                window
                    .text_system()
                    .shape_line(SharedString::from(s.to_string()), size, &[run], None)
                    .width
                    .as_f32()
                    .ceil()
            };
            FooterAsk {
                lead: match where_under {
                    true => self.lead(with_project, &wide, cx),
                    false => Lead::default(),
                },
                cost: cost_label.as_deref().map(&wide),
                cache: cache_hits.as_ref().map(|c| wide(&c.label())),
                crowded: thread.as_ref().is_some_and(|t| ws.sharing_folder(&t.id)),
                terminal: terminal.then(|| {
                    let icon = look::ICON + if on_art { look::GROUND_LINE } else { 0. };
                    (icon + space::S + wide(&t!("palette-terminal")), icon)
                }),
            }
        };
        let footer = footer_fit(self.width.get().as_f32(), footer_ask);
        let plan = prefs.plan;
        // An agent that has no plan mode: the pill says so, and can only turn the mode off.
        let no_plan = ws.plan_unavailable(&prefs.agent);
        let plan_ink = match (plan, &no_plan) {
            (true, _) => cx.theme().foreground,
            (false, None) => cx.theme().muted_foreground,
            (false, Some(_)) => cx.theme().muted_foreground.opacity(0.5),
        };
        // Its agent's CLI is being updated: messages wait for the new version.
        let updating = thread
            .as_ref()
            .filter(|t| ws.agent_updating(&t.agent.key()))
            .map(|t| t.agent.display_name());
        let missing = thread.as_ref().and_then(|t| {
            Some((
                t.worktree
                    .clone()
                    .filter(|w| !preparing && crate::system::lately::worktree_missing(w, cx))?,
                t.id.clone(),
            ))
        });
        // Another thread edits the same folder right now: offer a worktree for the next one.
        let crowded = thread
            .as_ref()
            .filter(|t| ws.sharing_folder(&t.id))
            .map(|t| ws.project_dir(t));
        // The way out is a worktree, for git projects.
        let crowded_repo = crowded
            .clone()
            .flatten()
            .filter(|p| crate::system::lately::exists(&p.join(".git"), cx));

        // Model pill + menu, access pill + menu (`pickers`). Short labels (Consult, Plan) go
        // first; the access level's stays until the card is side-bar narrow.
        // The account's name beside the model's takes room of its own: short of it, the pill
        // would cut the model's name to fit it.
        let account_room = self.width.get() >= px(narrow_below + ACCOUNT_ROOM);
        let agent = prefs.agent.display_name();
        // Which agent runs it, and how the session is billed (what it would cost is the
        // estimate under the card).
        let agent_tip = SharedString::from(match billing_tip {
            Some(note) => format!("{agent} · {note}"),
            None => agent,
        });
        let model_pill = pickers::model_pill(
            self,
            // The effort is in its menu, and beside it in the whole box.
            narrow || self.is_slim(),
            compact,
            account_room,
            false,
            agent_tip,
            window,
            cx,
        );
        let access_pill = pickers::access_pill(self, narrow, false, cx);
        let hh = prefs.hand_holding;

        // One square each: stop / send, the mic, and voice mode's ✕ and ✓.
        let ring = ui::focus_ring(cx);
        let square = |id: &'static str| look::square(id).reachable_with(ring.clone());
        let fill = palette::send(cx);
        let fill_hover = palette::ember_hover(cx);
        let on_fill = palette::on_send(cx);
        // What the keys do, on the button: sending, a new line, and steer or queue mid-turn.
        let reply = self
            .workspace
            .read(cx)
            .thread_id_in(&self.scope)
            .and_then(|id| self.workspace.read(cx).reply_note(id));
        let hint = match reply {
            Some(note) => reply_hint(self.cmd_enter, follow_up, note),
            None => delivery_hint(self.cmd_enter, follow_up, own_turn),
        };
        let send = if let Some((glyph, label, words)) = awaiting {
            // Not a button: a pill that names what the card above asks, so it doesn't read as a
            // Send that's off. What to answer is on the card; ⌘. still stops the turn.
            let (ember, words_ink) = (palette::needs_you(cx), palette::needs_you_text(cx));
            h_flex()
                .id("awaiting")
                .test_support()
                .flex_none()
                .h(px(look::CONTROL))
                .map(|el| {
                    if fit.awaiting_words {
                        el.pl(px(space::M)).pr(px(space::M))
                    } else {
                        el.w(px(look::CONTROL)).justify_center()
                    }
                })
                .gap(px(6.))
                .rounded_control()
                .role(Role::Label)
                .aria_value(words.clone())
                .tip(crate::keys::shared(&t!(
                    "composer-awaiting-tip",
                    waiting = words
                )))
                .bg(ember.opacity(0.14))
                .text_size(to_rems(text::META))
                .font_weight(FontWeight::MEDIUM)
                .text_color(words_ink)
                .child(Icon::new(glyph).size(px(look::ICON)).text_color(ember))
                .when(fit.awaiting_words, |el| el.child(label))
                .into_any_element()
        } else if stops {
            // Neutral: ember is for what needs the user and the main action, red for what failed.
            let by_key = thread_id.clone();
            square("stop")
                .test_support()
                .cursor_pointer()
                .tip(crate::keys::localize(&t!("composer-stop-tip", hint = hint)).into_owned())
                .bg(theme.foreground)
                .hover(|s| s.opacity(0.85))
                // scale: ok, the stop glyph
                .child(div().size(px(9.)).rounded(px(2.)).bg(theme.background))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, _| this.stop_shut = this.stop_shutting),
                )
                // Return and Space, which the menu's popover takes.
                .on_action(cx.listener(move |this, _: &Confirm, _, cx| {
                    if this.stop_open {
                        this.open_stop(false, cx);
                    } else if let Some(id) = by_key.clone() {
                        let scope = this.scope.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.stop_pressed(&id, &scope, cx));
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if std::mem::take(&mut this.stop_shut) {
                        return;
                    }
                    if let Some(id) = thread_id.clone() {
                        let scope = this.scope.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.stop_pressed(&id, &scope, cx));
                    }
                }))
                .into_any_element()
        } else if no_agent {
            square("send")
                .test_support()
                .aria_disabled(true)
                .tip(t!("composer-no-agent-send-tip"))
                .bg(theme.foreground.opacity(0.08))
                .child(
                    Icon::new(IconName::ArrowUp)
                        .size(px(16.))
                        .text_color(theme.muted_foreground.opacity(0.6)),
                )
                .into_any_element()
        } else {
            square("send")
                .test_support()
                .tip(hint.clone())
                // Ember once there's something to send (the screen's one main action); quiet
                // ink while the box is empty, so ember isn't on every screen.
                .map(|el| {
                    if empty {
                        el.bg(theme.foreground.opacity(0.08))
                    } else {
                        ui::faced(el.cursor_pointer(), "send", ui::send_faces(cx), window, cx)
                    }
                })
                .child(
                    Icon::new(IconName::ArrowUp)
                        .size(px(16.))
                        .text_color(if empty {
                            theme.muted_foreground
                        } else {
                            on_fill
                        }),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    let input = this.input.clone();
                    this.submit(input, window, cx);
                }))
                .into_any_element()
        };

        // With a draft typed, ⌘. asks over Send, so the menu hangs from whatever is drawn.
        let send = if stops || self.stop_open {
            self.with_stop_menu(send, cx)
        } else {
            send
        };

        // The mic opens voice mode where Trek can dictate (see dictate::available): a Mac bundle
        // that can ask, or Windows (Whisper on the PC; Windows' own recognizer for a packaged
        // Trek). Only where neither of Windows' engines can run (a processor without AVX2) does
        // the mic open Windows' voice typing (Win+H) into the composer instead, the last resort,
        // with a toast that says why Trek's own isn't there.
        let asking = self.voice.phase == voice::Phase::Asking;
        let elsewhere = dictate::fallback().map(|tip| {
            square("dictate-elsewhere")
                .test_support()
                .cursor_pointer()
                .tip(tip.shown().into_owned())
                .child(
                    Icon::new(crate::assets::Lucide::Mic)
                        .size(px(look::ICON))
                        .text_color(theme.muted_foreground),
                )
                // The system's dictation types into the field with the focus: the composer's.
                // Either way the ask's answer says, in a toast, why Trek's own isn't there.
                .on_click(cx.listener(|this, _, window, cx| {
                    this.focus(window, cx);
                    dictate::open_system_dictation();
                    this.dictate(window, cx)
                }))
                .into_any_element()
        });
        let mic = dictate::available().then(|| {
            square("dictate")
                .test_support()
                .cursor_pointer()
                .hover(|s| s.bg(look::chip_fill(cx)))
                .tip(if asking {
                    t!("composer-dictation-starting")
                } else {
                    dictate::tip().shown().into_owned()
                })
                .child(if asking {
                    gpui_kit::component::spinner::Spinner::new()
                        .xsmall()
                        .color(theme.muted_foreground)
                        .into_any_element()
                } else {
                    Icon::new(crate::assets::Lucide::Mic)
                        .size(px(look::ICON))
                        .text_color(theme.muted_foreground)
                        .into_any_element()
                })
                .when(!asking, |el| {
                    el.on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if *over {
                            this.ready_to_dictate(cx)
                        }
                    }))
                    .on_click(cx.listener(|this, _, window, cx| this.dictate(window, cx)))
                })
                .into_any_element()
        });
        let mic = mic.or(elsewhere);
        // Voice mode: the waveform, ✕ and ✓ in place of the toolbar. While dictation gets ready
        // (its speech model downloading, the first time on Windows and Linux), the same row says
        // how far it's got over the waveform's dotted line, filling as it goes, with ✓ spinning.
        // Before that, on Linux, it asks: ✓ is a button with the download's size.
        let voice_row = self.voice.row().then(|| {
            let (offering, download) = self.voice.offering().unzip();
            let preparing = self.voice.preparing();
            let finishing = self.voice.phase == voice::Phase::Finishing || preparing.is_some();
            // "Send it" was said: ✓ is the send button, which it does.
            let sending = self.voice.phase == voice::Phase::Sending;
            let sends = sending || self.voice.asks_send;
            // The strip moves while there's a voice to follow, or a wait to count down.
            let still = crate::motion::reduced(cx);
            if !still && !finishing && offering.is_none() {
                window.request_animation_frame();
            }
            let hover = look::chip_fill(cx);
            let cancel = square("voice-cancel")
                .test_support()
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .tip(crate::keys::shared(&if sending {
                    t!("composer-dictation-keep-tip")
                } else if offering.is_some() {
                    t!("composer-dictation-not-now")
                } else {
                    t!("composer-dictation-discard")
                }))
                // ✕ throws the words away; this keeps them, so it says so.
                .map(|el| {
                    if sending {
                        el.w_auto().px(px(12.)).child(
                            div()
                                .whitespace_nowrap()
                                .text_size(px(look::LABEL))
                                .text_color(theme.foreground)
                                .child(t!("composer-dictation-keep")),
                        )
                    } else {
                        el.child(
                            Icon::new(IconName::Close)
                                .size(px(13.))
                                .text_color(theme.muted_foreground),
                        )
                    }
                })
                .on_click(cx.listener(|this, _, window, cx| {
                    this.voice_step(voice::Event::Cancel, window, cx)
                }));
            let waiting = if preparing.is_some() {
                t!("composer-dictation-getting-ready")
            } else {
                t!("composer-dictation-finishing")
            };
            // Ember is for what sends (docs/COLOUR.md); putting the words in is plain ink.
            let (fill, fill_hover, on_fill) = if sends {
                (fill, fill_hover, on_fill)
            } else {
                (
                    theme.foreground,
                    theme.foreground.opacity(0.85),
                    theme.background,
                )
            };
            let confirm = square("voice-confirm")
                .test_support()
                .bg(fill)
                .tip(crate::keys::shared(&if finishing {
                    waiting
                } else if download.is_some() {
                    t!("composer-dictation-download-tip")
                } else if sending {
                    t!("composer-dictation-send-now") // keys::shared, above
                } else if sends {
                    t!("composer-dictation-insert-send") // keys::shared, above
                } else {
                    t!("composer-dictation-insert") // keys::shared, above
                }))
                .child(if finishing {
                    gpui_kit::component::spinner::Spinner::new()
                        .xsmall()
                        .color(on_fill)
                        .into_any_element()
                } else if let Some(download) = download.clone() {
                    div()
                        .whitespace_nowrap()
                        .text_size(px(look::LABEL))
                        .text_color(on_fill)
                        .child(download)
                        .into_any_element()
                } else {
                    Icon::new(if sends {
                        IconName::ArrowUp
                    } else {
                        IconName::Check
                    })
                    .size(px(15.))
                    .text_color(on_fill)
                    .into_any_element()
                })
                .when(download.is_some(), |el| el.w_auto().px(px(12.)))
                // At full strength from the start: it takes the send button's place, so there's
                // nothing for a fade to bring in.
                .when(!finishing, |el| {
                    el.cursor_pointer()
                        .hover(move |s| s.bg(fill_hover))
                        .on_click(cx.listener(|this, ev: &ClickEvent, window, cx| {
                            // The button that agrees to a download comes up where the mic was: a
                            // double click on the mic isn't a yes to it.
                            if this.voice.phase == voice::Phase::Offering && ev.click_count() > 1 {
                                return;
                            }
                            this.voice_step(voice::Event::Confirm, window, cx)
                        }))
                });
            // The strip runs from the text's left edge to 16 px short of ✕; ✕ and ✓ sit where
            // the mic and send were, 4 px apart.
            let told = preparing.or_else(|| {
                sending.then(|| {
                    if still {
                        self.voice.sending_in()
                    } else {
                        t!("composer-dictation-sending")
                    }
                })
            });
            let strip = match told {
                None if offering.is_some() => div()
                    .id("voice-offering")
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(look::LABEL))
                    .text_color(theme.muted_foreground)
                    .children(offering)
                    .into_any_element(),
                Some(said) => {
                    let fraction = if !sending {
                        self.voice.progress.map_or(0., |p| p.fraction())
                    } else if still {
                        1.
                    } else {
                        self.voice.left()
                    };
                    h_flex()
                        .id("voice-preparing")
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .gap(px(space::M))
                        .child(
                            div()
                                .flex_none()
                                .max_w(relative(0.7))
                                .truncate()
                                .text_size(px(look::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(said),
                        )
                        .child(voice::progress_line(fraction, theme.muted_foreground))
                        .into_any_element()
                }
                None => h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(12.))
                    .child(voice::waveform(
                        self.voice.levels.bars().collect(),
                        // After ✓ the strip stops where it was, at half strength.
                        (!still).then(|| {
                            if finishing {
                                1.
                            } else {
                                self.voice.levels.drift()
                            }
                        }),
                        self.voice.levels.steady(),
                        theme.foreground.opacity(if finishing { 0.5 } else { 1. }),
                        theme
                            .muted_foreground
                            .opacity(if finishing { 0.5 } else { 1. }),
                    ))
                    .child(
                        div()
                            .id("voice-clock")
                            .test_support()
                            .flex_none()
                            .text_size(px(look::LABEL))
                            .text_color(theme.muted_foreground)
                            .font_features(crate::context_popover::figures())
                            .child(self.voice.clock()),
                    )
                    .into_any_element(),
            };
            h_flex()
                .id("voice-row")
                .test_support()
                .px(px(look::PAD))
                .pt(px(4.))
                .pb(px(look::PAD_Y))
                .min_w_0()
                .child(strip)
                .child(div().w(px(16.)).flex_none())
                .child(cancel)
                .child(div().w(px(4.)).flex_none())
                .child(confirm)
        });

        // Record the card's width; crossing the compact threshold re-renders the pills.
        let width_cell = self.width.clone();
        let me = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, _, cx| {
                let before = width_cell.get();
                width_cell.set(bounds.size.width);
                let after = bounds.size.width;
                let crossed = |at: f32| (before < px(at)) != (after < px(at));
                // What a narrow row keeps, and the strip under the card, change with the width too.
                let kept = |w: Pixels| {
                    (
                        (w < px(narrow_below)).then(|| row_fit(w.as_f32(), row_ask)),
                        footer_fit(w.as_f32(), footer_ask),
                    )
                };
                if crossed(compact_below) || crossed(narrow_below) || kept(before) != kept(after) {
                    let me = me.clone();
                    cx.defer(move |cx| {
                        let _ = me.update(cx, |_, cx| cx.notify());
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full();
        // What plugins put in and on the composer (nothing, and free, with none): only the main
        // window's composer takes them.
        let plugged = self.scope == crate::workspace::Scope::Main;
        let place = crate::plugins::render::Place {
            ws: self.workspace.clone(),
            thread: plugin_thread,
            project: {
                let ws = self.workspace.read(cx);
                thread
                    .as_ref()
                    .and_then(|t| t.cwd.clone())
                    .or_else(|| ws.draft_project_in(&self.scope))
            },
            threads: None,
            original: Default::default(),
        };
        let slot = |s: trek_core::plugins::Slot, cx: &App| {
            if plugged {
                crate::plugins::render::slot(s, &place, cx)
            } else {
                Vec::new()
            }
        };
        let plugin_actions = slot(trek_core::plugins::Slot::ComposerActions, cx);
        let plugin_banners = slot(trek_core::plugins::Slot::ComposerBanner, cx);
        let plugin_chips = slot(trek_core::plugins::Slot::ComposerTop, cx);
        let focus_ring = if plugged {
            crate::plugins::focus::ring(&self.workspace, cx)
        } else {
            None
        };
        if self.is_slim() {
            let card = self.slim_card(
                model_pill,
                send,
                voice_row,
                measure.into_any_element(),
                window,
                cx,
            );
            return self
                .keyed(div().relative().w_full(), cx)
                .child(card)
                .into_any_element();
        }
        if self.on_board.is_some() {
            let measure = measure.into_any_element();
            let card = self.whole_card(model_pill, mic, send, voice_row, measure, window, cx);
            return self
                .keyed(div().relative().w_full(), cx)
                .child(card)
                .into_any_element();
        }
        // How the agent runs: which model, what it may touch, and the modes that are on.
        let pills = h_flex()
            .min_w_0()
            .gap(px(look::GAP))
            // Short of room (a split's pane) the name gives way: the send button stays.
            .child(div().min_w(px(56.)).child(model_pill))
            .children(fit.consult.then(|| self.consult_pill(compact, cx)))
            .when(self.restate, |el| {
                el.child(
                    Pill::new("restate-pill")
                        .selected(true)
                        .tooltip(t!("composer-restate-tip"))
                        .child(
                            Icon::new(crate::assets::Lucide::MessageSquareQuote)
                                .size(px(look::ICON))
                                .text_color(theme.foreground.opacity(0.85)),
                        )
                        .when(!compact, |p| p.child(t!("composer-restate")))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.restate = false;
                            cx.notify();
                        })),
                )
            })
            .child(access_pill)
            // The same pill on a new thread and in one under way (⇧⇥ either way).
            .when(!study && !session, |el| {
                el.child(
                    Pill::new("plan-pill")
                        .selected(plan)
                        .tooltip(match &no_plan {
                            Some(why) => SharedString::from(if plan {
                                t!("composer-plan-off-to-send", why = why)
                            } else {
                                why.clone()
                            }),
                            None if plan => crate::keys::shared(&t!("composer-plan-on-tip")),
                            None => crate::keys::shared(&t!("composer-plan-tip")),
                        })
                        .child(
                            Icon::new(crate::assets::Lucide::ListChecks)
                                .size(px(look::ICON))
                                .text_color(plan_ink),
                        )
                        .when(!compact, |p| {
                            p.child(
                                div()
                                    .id("plan-pill-label")
                                    .test_support()
                                    .text_color(plan_ink)
                                    .when(plan, |el| el.font_medium())
                                    .child(t!("composer-plan")),
                            )
                        })
                        .on_click({
                            let unavailable = no_plan.is_some();
                            cx.listener(move |this, _, _, cx| {
                                pickers::update_prefs(this, cx, |p| {
                                    p.plan = !p.plan && !unavailable
                                })
                            })
                        }),
                )
            })
            // In a study session: a side question, asked in a side chat beside it, that
            // can't give away the answer the session is waiting for.
            .when(session && !empty, |el| {
                el.child(
                    Pill::new("study-aside")
                        .tooltip(t!("composer-aside-tip"))
                        .child(
                            Icon::new(crate::assets::Lucide::MessageSquare)
                                .size(px(look::ICON))
                                .text_color(theme.muted_foreground),
                        )
                        .when(!narrow, |p| p.child(t!("composer-aside")))
                        .on_click(cx.listener(|this, _, window, cx| this.send_aside(window, cx))),
                )
            });
        // The message is the card's first line, with no row over it.
        let waits = !is_draft && (preparing || updating.is_some());
        let text_first = !waits || session || !self.outbox.is_empty() || self.editing.is_some();
        // Under liquid glass the card is a frosted pane too, a touch firmer than the panel it sits on.
        let glass = self.workspace.read(cx).glass().is_some();
        let card = v_flex()
            .relative()
            .child(measure)
            .w_full()
            // A near-white card on a 1 px hairline with a soft shadow (the design's composer).
            .rounded(px(look::RADIUS))
            .bg(
                if glass && !crate::ui::solid_panes(self.workspace.read(cx).glass()) {
                    look::card_fill(cx).opacity(0.82)
                } else {
                    look::card_fill(cx)
                },
            )
            .border_1()
            .border_color(if hh == HandHolding::FullAccess {
                palette::caution(cx).opacity(0.3)
            } else {
                look::ring(cx)
            })
            .shadow(look::card_shadow(cx))
            // What the thread waits for before its agent can start.
            .when(waits, |el| {
                el.child(
                    h_flex()
                        .h(px(40.))
                        .pt(px(4.))
                        .px(px(look::PAD - space::M))
                        .gap(px(8.))
                        .text_size(px(look::LABEL))
                        .text_color(theme.muted_foreground)
                        .when(preparing, |el| {
                            el.child(
                                h_flex()
                                    .gap(px(6.))
                                    .child(
                                        gpui_kit::component::spinner::Spinner::new()
                                            .xsmall()
                                            .color(theme.muted_foreground),
                                    )
                                    .child(t!("composer-worktree-creating")),
                            )
                        })
                        .when_some(updating, |el, name| {
                            el.child(
                                h_flex()
                                    .id("composer-agent-updating")
                                    .test_support()
                                    .min_w_0()
                                    .gap(px(6.))
                                    .child(
                                        gpui_kit::component::spinner::Spinner::new()
                                            .xsmall()
                                            .color(theme.muted_foreground),
                                    )
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .child(t!("composer-agent-updating", name = name)),
                                    ),
                            )
                        })
                        .child(div().flex_1()),
                )
            })
            .when(!plugin_banners.is_empty(), |el| {
                el.child(
                    v_flex()
                        .px(px(look::PAD))
                        .pt(px(look::PAD_Y - 4.))
                        .gap(px(6.))
                        .children(plugin_banners),
                )
            })
            .when(study, |el| el.child(self.study_kind_row(cx)))
            .when_some(missing, |el, (wt, id)| {
                el.child(self.missing_worktree(&wt, id, cx))
            })
            .children(self.edit_banner(cx))
            .children(self.machine_wake_line(cx))
            .children(self.attachment_strip(cx))
            .when(!self.quotes.is_empty(), |el| el.child(self.quote_strip(cx)))
            .child(
                div()
                    .id("composer-text")
                    .test_support()
                    .when(self.voice.phase == voice::Phase::Sending, |el| {
                        el.capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                            this.voice_step(voice::Event::Cancel, window, cx)
                        }))
                    })
                    .px(px(if self.voice.active() {
                        look::PAD
                    } else {
                        look::PAD - look::INPUT_INSET
                    }))
                    .pt(px(if text_first { look::ABOVE_TEXT } else { 2. }))
                    .text_size(rems(look::TEXT))
                    .when(self.voice.active(), |el| el.pb(px(6.)))
                    .when(self.voice.phase == voice::Phase::Sending, |el| {
                        el.pb(px(2.))
                    })
                    .child(self.plan_announcer(cx))
                    .map(|el| {
                        if self.voice.active() {
                            el.child(self.voice_preview(window, cx))
                        } else {
                            el.relative()
                                .when_some(crate::themes::look(cx).prompt.clone(), |el, mark| {
                                    el.pl(px(look::PROMPT)).child(look::prompt_mark(
                                        mark,
                                        if text_first { look::ABOVE_TEXT } else { 2. },
                                        cx,
                                    ))
                                })
                                .child(self.textarea(cx))
                                .children(pickers::slash_ghost_overlay(self, cx))
                                .children(self.prediction_overlay(cx))
                                .children(crate::plugins::render::text_effects(&self.input, cx))
                        }
                    }),
            )
            .when_some(voice_row, |el, row| el.child(row))
            .when(!self.voice.row(), |el| {
                el.child(
                    // The first icon stands under the text's first letter.
                    h_flex()
                        .pl(px(look::ROW_START))
                        .pr(px(space::M))
                        .pt(px(4.))
                        .pb(px(space::M))
                        .gap(px(look::GAP))
                        .min_w_0()
                        .overflow_hidden()
                        .when(no_agent, |el| {
                            el.child(
                                h_flex()
                                    .id("no-agent")
                                    .test_support()
                                    .pl(px((look::CONTROL - look::ICON) / 2.))
                                    .h(px(look::CONTROL))
                                    .min_w_0()
                                    .gap(px(space::S))
                                    .text_size(px(look::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(
                                        Icon::new(crate::icons::Mark::Models).size(px(look::ICON)),
                                    )
                                    .child(div().min_w_0().truncate().child(if first_look {
                                        t!("composer-agents-looking")
                                    } else {
                                        t!("composer-no-agent")
                                    })),
                            )
                        })
                        .when(!no_agent, |el| el.child(self.plus_button(cx)).child(pills))
                        .children(plugin_actions)
                        .child(div().flex_1().min_w(px(4.)))
                        .when_some(
                            context.filter(|_| ring_out),
                            // The ring keeps its own trigger (`context_popover`); here it only gets
                            // the row's height.
                            |el, (used, window)| {
                                el.child(
                                    h_flex()
                                        .h(px(look::CONTROL))
                                        .flex_none()
                                        .items_center()
                                        .child(self.context_card(used, window, cx)),
                                )
                            },
                        )
                        .children(mic)
                        .child(send),
                )
            });
        // A plugin's focus timer walks the card's edge; its chips sit on the top edge, at the right.
        let ringed = focus_ring.is_some();
        let card = card
            .children(focus_ring)
            .when(!plugin_chips.is_empty(), |el| {
                el.child(
                    h_flex()
                        .absolute()
                        .top(px(-11.))
                        .right(px(look::PAD + 4.))
                        .gap(px(6.))
                        .children(plugin_chips),
                )
            });

        self.bars_drawn = 0;
        let limit_bar = thread
            .as_ref()
            .and_then(|t| self.limit_bar(&t.id, compact, cx));
        let interrupted_bar = thread
            .as_ref()
            .and_then(|t| self.interrupted_bar(&t.id, compact, cx));
        let checks_bar = thread
            .as_ref()
            .and_then(|t| self.checks_bar(&t.id, compact, cx));
        let switch_bar = thread
            .as_ref()
            .and_then(|t| self.switch_bar(&t.id, compact, cx));
        let steps_bar = thread
            .as_ref()
            .and_then(|t| self.steps_bar(&t.id, window, cx));
        let queue_bar = thread
            .as_ref()
            .and_then(|t| self.queue_bar(&t.id, compact, cx));
        let status_chips = self.chip_row(running, window, cx);
        let picker = pickers::picker(self, window, cx);
        let drop_tint = palette::accent(cx);
        // Another of the user's computers has the thread: where it is, in place of the prompt.
        let carried = thread
            .as_ref()
            .and_then(|t| Some((t.id.clone(), self.workspace.read(cx).carry_bar(&t.id)?)));
        let closed = carried.is_some();
        let carried = carried.map(|(id, bar)| self.carry_bar(&id, bar, compact, cx));
        let card = div()
            .id("composer-card")
            .test_support()
            .relative()
            .w_full()
            // In here, so the chips and the picker float above them rather than over them.
            .children(limit_bar)
            .children(interrupted_bar)
            .children(checks_bar)
            .children(switch_bar)
            .children(steps_bar)
            .children(queue_bar)
            .child(card)
            .when(picker.is_none(), |el| el.children(status_chips))
            .when_some(picker, |el, p| {
                // Over the card; on Study, under it (the page above the card is shorter than
                // the rows), drawn after the strip below so it lies over that.
                el.child(if study {
                    deferred(
                        div()
                            .absolute()
                            .top_full()
                            .left_0()
                            .w_full()
                            .pt(px(8.))
                            .child(p),
                    )
                    .into_any_element()
                } else {
                    div()
                        .absolute()
                        .bottom_full()
                        .left_0()
                        .w_full()
                        .pb(px(8.))
                        .child(p)
                        .into_any_element()
                })
            })
            .drag_over::<ExternalPaths>(move |s, _, _, _| s.opacity(0.85).border_color(drop_tint))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.add_paths(paths.paths(), window, cx)
            }));
        let card = match carried {
            Some(bar) => bar,
            None => card.into_any_element(),
        };

        // Status strip under the card (threads and drafts). Over the user's art, each end of it on
        // the card's own ground.
        let status = (!no_agent || where_under).then(|| {
            h_flex()
                .id("composer-status")
                .test_support()
                // Never wider than the card: what doesn't fit goes (`footer_fit`) or is cut
                // short with an ellipsis, rather than run under the next pane.
                .w_full()
                .min_w_0()
                .overflow_hidden()
                // On grounds of their own its ends line up with the setup card under them.
                .px(px(if on_art { space::XS } else { look::ROW_START }))
                .pr(px(if on_art { space::XS } else { FOOTER_PAD }))
                .pt(px(space::XS))
                // Room for the keyboard's ring round what's on it.
                .pb(px(space::HAIR))
                .gap(px(FOOTER_GAP))
                .text_size(to_rems(look::LABEL))
                .text_color(theme.muted_foreground)
                .child(
                    h_flex()
                        .id("composer-lead")
                        .test_support()
                        .min_w_0()
                        // Its share of the line: past it a name is cut short. A warning beside it
                        // gives way first.
                        .when(crowded.is_some(), |el| el.flex_none())
                        .max_w(self.width.get() * footer.share(footer_ask))
                        .when(where_under, |el| {
                            el.child(self.env_chips(with_project, footer, cx))
                        }),
                )
                .when_some(cost_label.filter(|_| footer.cost), |el, label| {
                    let label = label.shown().into_owned();
                    el.child(cost_chip(label, billing.clone(), spend, cx))
                })
                .when_some(cache_hits.filter(|_| footer.cache), |el, c| {
                    let tip = c.detail().shown().into_owned();
                    el.child(
                        div()
                            .id("cache-hits")
                            .test_support()
                            .flex_none()
                            .child(c.label().shown().into_owned())
                            .tip(tip.clone()),
                    )
                })
                .when(crowded.is_some(), |el| {
                    let ws = self.workspace.clone();
                    el.child(
                        h_flex()
                            .id("folder-shared")
                            .test_support()
                            .min_w_0()
                            .overflow_hidden()
                            .gap(px(6.))
                            .child(
                                Icon::new(IconName::TriangleAlert)
                                    .size(px(look::ICON))
                                    .text_color(palette::caution(cx)),
                            )
                            // The words give way before the link does; whole under the pointer.
                            .tip(t!("composer-folder-shared"))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_shrink(20.)
                                    .truncate()
                                    .child(t!("composer-folder-shared")),
                            )
                            .when_some(crowded_repo, |el, project| {
                                el.child(
                                    div()
                                        .id("next-in-worktree")
                                        .test_support()
                                        .min_w_0()
                                        .truncate()
                                        .cursor_pointer()
                                        .text_color(theme.foreground.opacity(0.85))
                                        .hover(|s| s.text_color(theme.foreground).underline())
                                        // Cut short in a narrow pane.
                                        .tip(t!("composer-folder-use-worktree"))
                                        .child(t!("composer-folder-use-worktree"))
                                        .on_click(move |_, _, cx| {
                                            let project = project.clone();
                                            ws.update(cx, |ws, cx| {
                                                ws.new_thread_in_worktree(project, cx)
                                            })
                                        }),
                                )
                            }),
                    )
                })
                .child(div().flex_1())
                // The terminal docks under the chat in the main window (⌃` too); lit while it's
                // out. Study has no dock under it.
                .when(terminal, |el| {
                    let open = self.workspace.read(cx).settings.layout.terminal_open;
                    let tip = crate::keys::shared(&if open {
                        t!("composer-terminal-hide-tip") // keys::shared
                    } else {
                        t!("composer-terminal-show-tip") // keys::shared
                    });
                    el.child(
                        h_flex()
                            .id("open-terminal")
                            .keyboard_reachable(cx)
                            .test_support()
                            .flex_none()
                            .gap(px(6.))
                            .map(|el| look::ground_line(el, on_art, cx))
                            .cursor_pointer()
                            .when(open, |el| el.text_color(theme.foreground))
                            .hover(|s| s.text_color(theme.foreground))
                            .child(Icon::new(IconName::SquareTerminal).size(px(look::ICON)))
                            .when(footer.words, |el| el.child(t!("palette-terminal")))
                            .tip(tip.clone())
                            .on_click(|_, window, cx| {
                                window.dispatch_action(Box::new(crate::ToggleTerminal), cx)
                            }),
                    )
                })
        });

        let measure_height = self.measure_height(cx);
        let all = h_flex()
            .relative()
            .w_full()
            .justify_center()
            // Less room around it in the editor's side bar, where every point counts.
            .when(self.scope == Scope::Ide, |el| el.px_3())
            .when(self.scope != Scope::Ide, |el| el.px_6())
            .pb(px(if is_draft { 0. } else { 12. }))
            .child(measure_height);
        self.keyed(all, cx)
            .child(
                v_flex()
                    .w_full()
                    .max_w(self.workspace.read(cx).column())
                    // Room for the hiker to walk the card's edge, above it and below.
                    .when(ringed, |el| {
                        el.child(div().h(px(crate::plugins::focus::CLEARANCE)).flex_none())
                    })
                    .child(card)
                    .when(ringed, |el| {
                        el.child(div().h(px(crate::plugins::focus::CLEARANCE)).flex_none())
                    })
                    // On Study the agent shows in the model pill; the strip would float alone.
                    .when(!study && !closed, |el| el.children(status)),
            )
            .into_any_element()
    }
}

impl Composer {
    fn textarea(&self, cx: &mut Context<Self>) -> Textarea {
        Textarea::new(&self.input)
            .aria_label(t!("composer-message"))
            .appearance(false)
            .text_size(rems(look::TEXT))
            .token(|token, _, cx| {
                // An accepted `/` command or skill: plain blue text, no pill.
                div()
                    .text_color(crate::palette::token(cx))
                    .child(token.token().label().clone())
            })
            .on_paste({
                let me = cx.entity().downgrade();
                move |item, window, cx| match attachments::pasted(item) {
                    Some(p) => me
                        .update(cx, |this, cx| {
                            let input = this.input.clone();
                            attachments::paste(this, p, &input, window, cx)
                        })
                        .is_ok(),
                    None => false,
                }
            })
    }

    /// `el` with the keys the message box has, whatever it looks like.
    fn keyed(&self, el: Div, cx: &mut Context<Self>) -> Div {
        el.key_context("Composer")
            .capture_action(
                cx.listener(|this, _: &gpui_kit::component::input::Undo, _, cx| {
                    if this
                        .removed_quotes
                        .last()
                        .is_some_and(|q| q.words == this.input.read(cx).value().as_str())
                    {
                        cx.stop_propagation();
                        let q = this.removed_quotes.pop().unwrap();
                        this.quotes.insert(q.at.min(this.quotes.len()), q.text);
                        this.note_unsent(cx);
                        cx.notify();
                    }
                }),
            )
            .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                // ⌥↩ sends the other way from the default while a turn runs (steer ⇄ queue).
                let k = &ev.keystroke;
                // Voice mode: esc is ✕ and ↩ is ✓ (and while dictation asks for its download or
                // gets ready, esc gives up; ↩ is the composer's own, as its text is still typed).
                // A message about to be sent because it was asked for: ↩ sends it now, esc keeps
                // it, and typing (or anything else) goes on with the text.
                if this.voice.phase == voice::Phase::Sending {
                    let sends = k.key == "enter" && !k.modifiers.modified();
                    if sends || k.key == "escape" {
                        cx.stop_propagation();
                    }
                    let event = if sends {
                        voice::Event::Confirm
                    } else {
                        voice::Event::Cancel
                    };
                    this.voice_step(event, window, cx);
                    if sends || k.key == "escape" {
                        return;
                    }
                }
                if (this.voice.active()
                    || matches!(
                        this.voice.phase,
                        voice::Phase::Offering | voice::Phase::Preparing
                    ) && k.key == "escape")
                    && !k.modifiers.modified()
                    && matches!(k.key.as_str(), "escape" | "enter")
                {
                    cx.stop_propagation();
                    let event = if k.key == "escape" {
                        voice::Event::Cancel
                    } else {
                        voice::Event::Confirm
                    };
                    this.voice_step(event, window, cx);
                    return;
                }
                if k.key == "enter"
                    && k.modifiers.alt
                    && !k.modifiers.secondary()
                    && !k.modifiers.shift
                    && this.pickers.trigger.is_none()
                {
                    cx.stop_propagation();
                    let other = match this.workspace.read(cx).settings.general.follow_up {
                        FollowUp::Steer => FollowUp::Queue,
                        FollowUp::Queue => FollowUp::Steer,
                    };
                    let input = this.input.clone();
                    this.submit_as(input, Some(other), window, cx);
                    return;
                }
                pickers::picker_key(this, ev, window, cx)
            }))
            // The textarea binds these keys to actions, which never reach key listeners.
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if !this.walks_board(false, cx) {
                    this.picker_action("up", window, cx)
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if !this.walks_board(true, cx) {
                    this.picker_action("down", window, cx)
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                // A prediction is put away first (none is up while a picker or menu is).
                if this.dismiss_prediction(window, cx) {
                    cx.stop_propagation();
                    return;
                }
                // Stop's menu, opened over a draft that kept the keyboard.
                if this.stop_open {
                    cx.stop_propagation();
                    this.open_stop(false, cx);
                    return;
                }
                if this.on_board.is_some()
                    && this.pickers.trigger.is_none()
                    && !this.pickers.model_open
                {
                    cx.stop_propagation();
                    cx.emit(BoardEvent::Leave);
                    return;
                }
                this.picker_action("escape", window, cx)
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                // No picker or menu open: an approval card that's up is the next stop, and
                // then a prediction, which Tab takes.
                if this.pickers.trigger.is_none()
                    && !this.pickers.model_open
                    && (this.card.as_ref().is_some_and(|c| c.take_focus(window, cx))
                        || this.accept_prediction(false, window, cx))
                {
                    cx.stop_propagation();
                    return;
                }
                this.picker_action("tab", window, cx)
            }))
            // The next-word key (⌥→ on a Mac) takes a prediction a word at a time; with none
            // up it moves the caret as ever.
            .capture_action(cx.listener(|this, _: &MoveToNextWord, window, cx| {
                if this.accept_prediction(true, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(
                cx.listener(|this, action: &Enter, window, cx| this.on_enter(action, window, cx)),
            )
            .on_action(cx.listener(|this, _: &TogglePlan, _, cx| {
                let ws = this.workspace.read(cx);
                // Study has no plan pill, so no hidden setting to flip; an agent with no plan mode
                // can only have it turned off.
                if ws.is_study_in(&this.scope) || ws.is_study_session_in(&this.scope) {
                    return;
                }
                let unavailable = ws
                    .plan_unavailable(&ws.prefs_in(&this.scope).agent)
                    .is_some();
                pickers::update_prefs(this, cx, |p| p.plan = !p.plan && !unavailable)
            }))
    }
}

/// Whose prompt the composer is: an ordinary one, the Study screen's (starting a session of a
/// kind), or a study session's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Prompt {
    Plain,
    /// No agent is ready to answer yet (`Workspace::no_agent_yet`).
    NoAgent,
    Study(trek_core::study::Kind),
    Session,
}

/// The prompt's placeholder: what to type, or mid-turn (`running`: the default way a message
/// goes), where a message sent now goes. On Study, what to learn or practise (the row under the
/// card adds material and voice); in a session, that the learner's thinking is what helps; with
/// no agent ready, that the message can be written already.
fn placeholder(running: Option<FollowUp>, prompt: Prompt) -> std::borrow::Cow<'static, str> {
    if running.is_none()
        && let Prompt::Study(kind) = prompt
    {
        return kind.placeholder().into();
    }
    match running {
        None if prompt == Prompt::Session => t!("composer-placeholder-session").into(),
        None if prompt == Prompt::NoAgent => t!("composer-placeholder-no-agent").into(),
        None => t!("composer-placeholder").into(),
        Some(FollowUp::Steer) => crate::keys::localize(&t!("composer-placeholder-steer"))
            .into_owned()
            .into(),
        Some(FollowUp::Queue) => crate::keys::localize(&t!("composer-placeholder-queue"))
            .into_owned()
            .into(),
    }
}

/// The prompt's quiet note while a card waits: what sending would do to it.
fn reply_placeholder(note: ReplyNote) -> std::borrow::Cow<'static, str> {
    match note {
        ReplyNote::Declines => t!("composer-placeholder-declines").into(),
        ReplyNote::KeepsPlanning => t!("composer-placeholder-keeps-planning").into(),
        ReplyNote::SecretInCard => t!("composer-placeholder-secret").into(),
        ReplyNote::Answers => t!("composer-placeholder-answers").into(),
    }
}

/// The send button's tooltip while a card waits: where the words go.
fn reply_hint(cmd_enter: bool, follow: FollowUp, note: ReplyNote) -> String {
    let send = if cmd_enter { "⌘↩" } else { "↩" }; // keys::localize below
    let text = match (note, follow) {
        (ReplyNote::SecretInCard, _) => t!("composer-reply-secret"),
        (ReplyNote::Answers, _) => t!("composer-reply-answers", send = send), // keys::localize below
        // The other key queues: the card stays, and the words wait for the turn to end.
        (_, FollowUp::Steer) => {
            t!("composer-reply-declines-or-queues", send = send) // keys::localize below
        }
        (_, FollowUp::Queue) => t!("composer-reply-declines", send = send), // keys::localize below
    };
    crate::keys::localize(&text).into_owned()
}

/// The send button's tooltip: which keys send and add a line, and while a turn runs (`running`),
/// which key steers it and which queues for after it.
pub fn delivery_hint(cmd_enter: bool, follow: FollowUp, running: bool) -> String {
    let (send, line) = if cmd_enter {
        ("⌘↩", "↩") // keys::localize below
    } else {
        ("↩", "⇧↩") // keys::localize below
    }; // keys::localize below
    let text = if !running {
        t!("composer-send-tip", send = send, line = line)
    } else {
        match follow {
            FollowUp::Steer => t!("composer-steers", send = send), // keys::localize below
            FollowUp::Queue => t!("composer-queues", send = send), // keys::localize below
        }
    };
    crate::keys::localize(&text).into_owned()
}

/// The API cost estimate in the status strip, with its breakdown on hover (worked out only then).
fn cost_chip(
    label: String,
    billing: Option<trek_agents::Billing>,
    spend: crate::cost::ThreadSpend,
    cx: &App,
) -> AnyElement {
    let hover = cx.theme().foreground;
    // TREK_HOVER_COST=<seconds> hovers the first estimate drawn, once, that long after it's
    // drawn (once the agents have said how they're billed), so its breakdown can be reviewed in
    // a window that isn't in front, without moving the real pointer.
    static HOVERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static DELAY: std::sync::LazyLock<Option<std::time::Duration>> =
        std::sync::LazyLock::new(|| {
            std::env::var("TREK_HOVER_COST")
                .ok()
                .map(|s| std::time::Duration::from_secs(s.trim().parse().unwrap_or(0)))
        });
    let delay = *DELAY;
    let review = delay.is_some() && !HOVERED.load(std::sync::atomic::Ordering::Relaxed);
    div()
        .id("cost-estimate")
        .test_support()
        .relative()
        // Whole when the strip has room for it (`footer_fit`); should it still be short of
        // room, its own words are cut, not the Terminal's.
        .min_w_0()
        .truncate()
        .hover(move |s| s.text_color(hover.opacity(0.8)))
        .child(label)
        .when(review, |el| {
            el.child(
                canvas(
                    move |bounds, window, cx| {
                        if !HOVERED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                            let position = bounds.center();
                            let after = delay.unwrap_or_default();
                            window
                                .spawn(cx, async move |cx| {
                                    cx.background_executor().timer(after).await;
                                    let _ = cx.update(|window, cx| {
                                        window.dispatch_event(
                                            PlatformInput::MouseMove(MouseMoveEvent {
                                                position,
                                                pressed_button: None,
                                                modifiers: Default::default(),
                                            }),
                                            cx,
                                        );
                                    });
                                })
                                .detach();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
        })
        .tooltip(move |window, cx| {
            let tip = crate::cost::breakdown(billing.as_ref(), &spend);
            gpui_kit::component::tooltip::Tooltip::element(move |_, cx| {
                tip.as_ref()
                    .map_or_else(|| div().into_any_element(), |b| cost_breakdown(b, cx))
            })
            .build(window, cx)
        })
        .into_any_element()
}

/// The tooltip: the estimate, how it's billed, each model's tokens by kind at their price, the
/// sub-agents' share, and where the prices come from.
fn cost_breakdown(b: &crate::cost::Breakdown, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let muted = theme.muted_foreground;
    let rule = theme.foreground.opacity(0.07);
    let models = b.models.iter().map(|m| {
        v_flex()
            .gap(px(2.))
            .child(
                h_flex()
                    .gap(px(12.))
                    .text_size(to_rems(text::META))
                    .font_medium()
                    .child(div().flex_1().child(m.name.shown().into_owned()))
                    .child(m.amount.shown().into_owned()),
            )
            .children(m.rows.iter().map(|r| {
                h_flex()
                    .gap(px(8.))
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(div().w(px(76.)).child(r.kind.shown().into_owned()))
                    .child(
                        div()
                            .w(px(44.))
                            .flex()
                            .justify_end()
                            .child(r.tokens.clone()),
                    )
                    .child(
                        div().pl(px(4.)).child(
                            r.rate
                                .as_ref()
                                .map(|r| format!("× {}", r.shown()))
                                .unwrap_or_else(|| "—".into()),
                        ),
                    )
            }))
    });
    v_flex()
        .id("cost-breakdown")
        .test_support()
        .max_w(px(340.))
        .gap(px(8.))
        .child(
            v_flex()
                .gap(px(2.))
                .child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .font_medium()
                        .child(b.headline.shown().into_owned()),
                )
                .when_some(b.billing.as_ref(), |el, l| {
                    el.child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(muted)
                            .child(l.shown().into_owned()),
                    )
                }),
        )
        .when(!b.models.is_empty(), |el| {
            el.child(
                v_flex()
                    .gap(px(8.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(rule)
                    .children(models),
            )
        })
        .when(b.subs.is_some() || b.unpriced.is_some(), |el| {
            el.child(
                v_flex()
                    .gap(px(2.))
                    .text_size(to_rems(text::META))
                    .when_some(b.subs.as_ref(), |el, s| el.child(s.shown().into_owned()))
                    .when_some(b.unpriced.as_ref(), |el, u| {
                        el.child(div().text_color(muted).child(u.shown().into_owned()))
                    }),
            )
        })
        .when(!b.sources.is_empty(), |el| {
            el.child(
                v_flex()
                    .gap(px(2.))
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(rule)
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .children(b.sources.iter().map(|s| s.shown().into_owned())),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{
        Changes, FOOTER_GAP, FOOTER_PAD, FooterAsk, FooterFit, Lead, RowAsk, RowFit, consult_split,
        footer_fit, model_name, restate_command, row_fit,
    };

    /// A split's pane at its narrowest leaves the card this wide.
    const PANE_CARD: f32 = 298.;

    fn row(awaiting: bool) -> RowAsk {
        RowAsk {
            awaiting: awaiting.then_some("Needs your yes".len()),
            spare_consult: true,
            pills: 2,
            ring: false,
            mic: false,
        }
    }

    #[test]
    fn a_narrow_row_keeps_the_model_and_lets_the_rest_give_way() {
        // Room for all of it: nothing goes.
        assert_eq!(row_fit(300., row(false)), RowFit::ALL);
        assert_eq!(row_fit(400., row(true)), RowFit::ALL);
        // Less: an empty Consult pill goes first, the waiting pill keeping its words.
        let fit = row_fit(360., row(true));
        assert!(fit.awaiting_words && !fit.consult, "{fit:?}");
        // Less again: the words go, which leaves room for the Consult pill after all.
        let fit = row_fit(330., row(true));
        assert!(!fit.awaiting_words && fit.consult, "{fit:?}");
        // A pane at its narrowest has room for every control's icon; only the words go.
        assert_eq!(row_fit(PANE_CARD, row(false)), RowFit::ALL);
        let fit = row_fit(PANE_CARD, row(true));
        assert!(!fit.awaiting_words && fit.consult, "{fit:?}");
        // Narrower than any pane: the empty Consult pill goes too.
        assert!(!row_fit(260., row(true)).consult);
        // Consultants picked (or its menu open): it stays whatever the width.
        let picked = RowAsk {
            spare_consult: false,
            ..row(true)
        };
        assert!(row_fit(PANE_CARD, picked).consult);
    }

    #[test]
    fn the_strip_drops_the_cache_note_then_the_cost_and_never_the_terminal() {
        // One chip, 70 wide: 30 of it the icon and its padding, 6 the gap.
        let lead = Lead {
            chips: 1,
            names: [34., 0., 0.],
            ..Lead::default()
        };
        let ask = FooterAsk {
            lead,
            cost: Some(201.),
            cache: Some(66.),
            crowded: false,
            terminal: Some((62., 14.)),
        };
        let all = FooterFit::ALL;
        assert_eq!(footer_fit(700., ask), all);
        // 70 + 201 + 66 + 62 and four gaps of 12 between the five (the spacer is one), in a
        // strip padded 17 each side: 481.
        assert_eq!(footer_fit(481., ask), all);
        let fit = footer_fit(480., ask);
        assert!(fit.cost && !fit.cache, "{fit:?}");
        // The cost alone needs 403.
        assert!(footer_fit(403., ask).cost);
        let fit = footer_fit(PANE_CARD, ask);
        assert!(!fit.cost && !fit.cache, "{fit:?}");
        // A short cost fits a pane where a long one doesn't.
        let short = FooterAsk {
            cost: Some(25.),
            ..ask
        };
        assert!(footer_fit(PANE_CARD, short).cost);
    }

    #[test]
    fn where_it_runs_shortens_on_its_one_line_and_its_names_last() {
        // "trek-site", "On this Mac", "Local", "main", "2 changed".
        let lead = Lead {
            chips: 4,
            names: [52., 28., 0.],
            words: 66. + 30. + 12.,
            fixed: 0.,
            changes: Some((36. + 56., 36. + 7.)),
        };
        let ask = FooterAsk {
            lead,
            terminal: Some((68., 14.)),
            ..FooterAsk::default()
        };
        assert_eq!(footer_fit(600., ask), FooterFit::ALL);
        // The words go to their icons first, then the one in what's changed, then all of it.
        let mut before = 600.;
        for (words, changes) in [
            (false, Changes::Whole),
            (false, Changes::Short),
            (false, Changes::Gone),
        ] {
            let at = (200..600)
                .rev()
                .map(|w| w as f32)
                .find(|w| {
                    let fit = footer_fit(*w, ask);
                    (fit.words, fit.changes) == (words, changes)
                })
                .unwrap_or_else(|| panic!("never {changes:?}"));
            assert!(at < before, "{changes:?} at {at}, after {before}");
            before = at;
        }
        // In a pane at its narrowest every name is still whole.
        let fit = footer_fit(PANE_CARD, ask);
        let room = PANE_CARD - 2. * FOOTER_PAD - 14. - 2. * FOOTER_GAP;
        assert!(lead.width(fit, f32::INFINITY) <= room, "{fit:?}");
        // A name of any length costs the words nothing where there's room for its start.
        let long = FooterAsk {
            lead: Lead {
                names: [52., 900., 0.],
                ..lead
            },
            ..ask
        };
        let fit = footer_fit(760., long);
        assert!(fit.words && fit.most > 52. && fit.most < 900., "{fit:?}");
        // At the narrowest the two share what room there is.
        assert!(footer_fit(PANE_CARD, long).most >= 44.);
        assert_eq!(footer_fit(400., long).changes, Changes::Short);
    }

    #[test]
    fn a_model_the_list_lacks_is_still_named() {
        let fable_1m = trek_core::catalog::ModelInfo {
            id: "claude-fable-5-1[1m]".into(),
            name: "Fable 5.1 (1M context)".into(),
            efforts: vec![],
            tier: 0,
            fast: None,
            context: None,
            caps: None,
            about: None,
            older: false,
        };
        // A thread on the plain id, with only the 1M one listed: named, not shown raw.
        assert_eq!(
            model_name(&[fable_1m.clone()], "claude-fable-5-1"),
            "Fable 5.1"
        );
        assert_eq!(
            model_name(&[fable_1m], "claude-fable-5-1[1m]"),
            "Fable 5.1 (1M context)"
        );
        // A list still loading.
        assert_eq!(model_name(&[], "claude-opus-5-5-20261001"), "Opus 5.5");
        assert_eq!(model_name(&[], "claude-haiku-5-5"), "Haiku 5.5");
        // Not Claude's: as it is.
        assert_eq!(model_name(&[], "big-pickle"), "big-pickle");
    }

    #[test]
    fn restate_takes_a_message_or_none() {
        assert_eq!(restate_command("/restate"), Some(None));
        assert_eq!(restate_command("  /restate  "), Some(None));
        assert_eq!(
            restate_command("/restate why does it flicker?"),
            Some(Some("why does it flicker?".into()))
        );
        assert_eq!(restate_command("/restate: why?"), Some(Some("why?".into())));
        assert_eq!(restate_command("/restated"), None);
        assert_eq!(restate_command("please /restate"), None);
    }

    #[test]
    fn consult_splits_at_a_colon_and_space() {
        assert_eq!(
            consult_split(" sol high: why?"),
            Some((" sol high", " why?"))
        );
        assert_eq!(
            consult_split(" qwen2.5-coder:7b high: why?"),
            Some((" qwen2.5-coder:7b high", " why?")),
            "a model id's colon stays"
        );
        assert_eq!(consult_split(" sol:"), Some((" sol", "")));
        assert_eq!(consult_split(" qwen2.5-coder:7b"), None);
        assert_eq!(consult_split(" sol"), None);
    }
}

/// The changes chip: "4 files +128 −36 ■■■■□ ⌃", the thread's pending edits; opens the review.
fn changes_chip(
    files: usize,
    added: u32,
    removed: u32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (green, red) = (palette::emerald(cx), palette::red(cx));
    // The squares in the reference's bright green and red (#38DE6F, #DB3B4F) on a light page
    // (the palette's are for text there, and go muddy as small blocks).
    let (sq_green, sq_red) = if theme.mode.is_dark() {
        (green, red)
    } else {
        (rgb(0x38DE6F).into(), rgb(0xDB3B4F).into())
    };
    // Five squares split by what was added and removed, as the reference's.
    let total = (added + removed).max(1) as f32;
    let greens = if added + removed == 0 {
        0
    } else {
        ((added as f32 / total) * 5.).round().clamp(0., 5.) as usize
    };
    let square = |c: Hsla| div().size(px(6.)).rounded(px(1.5)).bg(c);
    crate::pr_card::over_page(h_flex().id("changes-chip"), cx)
        .test_support()
        .aria_label(format!("{files} files changed"))
        .cursor_pointer()
        .hover(|s| s.border_color(theme.foreground.opacity(0.16)))
        .child(
            Icon::new(crate::assets::Lucide::FileText)
                .size(px(12.))
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .id("changes-chip-files")
                .test_support()
                .text_color(theme.foreground)
                .child(t!("composer-changes", count = files)),
        )
        .child(div().text_color(green).child(format!("+{added}")))
        .child(div().text_color(red).child(format!("−{removed}")))
        .child(h_flex().gap(px(2.)).children((0..5).map(|i| {
            square(if added + removed == 0 {
                theme.foreground.opacity(0.15)
            } else if i < greens {
                sq_green
            } else {
                sq_red
            })
        })))
        .child(
            Icon::new(IconName::ChevronUp)
                .size(px(11.))
                .text_color(theme.muted_foreground.opacity(0.6)),
        )
        .on_click(on_click)
        .into_any_element()
}

/// The main action over the card ("Create PR"), in the accent as every main button is; with a
/// spinner while what it started is under way.
fn main_chip(
    id: &'static str,
    busy: bool,
    label: String,
    on_click: Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>,
    cx: &App,
) -> AnyElement {
    let label = SharedString::from(label);
    let theme = cx.theme();
    let (fg, bg, over) = (theme.primary_foreground, theme.primary, theme.primary_hover);
    h_flex()
        .id(id)
        .test_support()
        .aria_label(label.clone())
        .flex_none()
        .h(px(height::REGULAR))
        .px(px(space::M))
        .gap(px(space::S))
        .items_center()
        .rounded_control()
        .bg(bg)
        .when(!busy, |el| el.hover(move |s| s.bg(over)).cursor_pointer())
        .text_size(px(text::LABEL))
        .font_medium()
        .text_color(fg)
        .child(if busy {
            crate::pr_card::ring_spinner(12., fg, cx)
        } else {
            Icon::new(crate::assets::Lucide::GitPullRequest)
                .size(px(12.))
                .text_color(fg)
                .into_any_element()
        })
        .child(label)
        .when_some(on_click, |el, f| el.on_click(f))
        .into_any_element()
}

/// What the composer shows in place of Stop while a turn waits on the user: a glyph and a word
/// for what it waits for, and the words a screen reader and the tooltip give.
fn awaiting_glyph(prompt: Option<&trek_agents::Prompt>) -> (crate::assets::Lucide, String, String) {
    use crate::assets::Lucide;
    match prompt {
        Some(trek_agents::Prompt::Plan(_)) => (
            Lucide::ListChecks,
            t!("composer-awaiting-plan"),
            t!("composer-awaiting-plan-note"),
        ),
        Some(trek_agents::Prompt::Questions(_)) => (
            Lucide::MessageCircleQuestionMark,
            t!("composer-awaiting-question"),
            t!("composer-awaiting-question-note"),
        ),
        Some(trek_agents::Prompt::Secret { .. }) => (
            Lucide::KeyRound,
            t!("composer-awaiting-secret"),
            t!("composer-awaiting-secret-note"),
        ),
        Some(trek_agents::Prompt::Server(_)) => (
            Lucide::ShieldCheck,
            t!("composer-awaiting-question"),
            t!("composer-awaiting-question-note"),
        ),
        None => (
            Lucide::Hand,
            t!("composer-awaiting-approval"),
            t!("composer-awaiting-approval-note"),
        ),
    }
}
