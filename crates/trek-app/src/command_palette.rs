//! ⌘K: one field over threads (titles first, then what was said in them), projects and commands.
//! Choosing a message match opens its thread scrolled to that message. With the field empty it's a
//! switcher: the latest threads first, each with its project and age, ⌘1–⌘9 opening them.
//!
//! ⌘P in the editor opens the same palette on the IDE folder's files only (Quick Open); `>`
//! there lists the commands.

use crate::icons::Mark;
use crate::keys::{self, Id};
use crate::panels::RightPanel;
use crate::scale::{radius, text};
use crate::ui::{self, FieldList as _};
use crate::workspace::{ItemRef, PanelTool, Route, SettingsPage, Workspace, WorkspaceEvent};
use gpui_kit::component::input::{Enter, Escape, Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::ops::Range;
use std::path::PathBuf;
use trek_core::settings::ThemeChoice;
use trek_core::store::SearchHit;
use trek_core::{AgentId, HandHolding};
use trek_i18n::t;

mod labels;
use labels::{Name, PaletteCommand, best_score, level_key, name, range_key, tool_name, with_name};

const WIDTH: f32 = 600.;
/// Rows per group: recent threads (empty field, one per ⌘1–⌘9), title and message matches,
/// projects, commands.
const RECENT: usize = 9;
const TITLE_HITS: usize = 6;
const MESSAGE_HITS: usize = 8;
const PROJECTS: usize = 6;
/// Enough for every settings page ("settings" lists them all).
const COMMANDS: usize = 24;
/// Title matches further in than this are brought forward, so the matched words stay in view.
const TITLE_LEAD: usize = 32;

/// What choosing an entry does.
#[derive(Debug, Clone, PartialEq)]
enum Action {
    OpenThread(String),
    OpenMessage(SearchHit),
    NewThreadIn(PathBuf),
    ProjectSettings(String),
    NewThread,
    OpenFolder,
    Basecamp,
    BasecampRange(trek_core::basecamp::Range),
    Notes,
    Designs,
    Study,
    Bots,
    NewChat,
    Glass(bool),
    Settings(SettingsPage),
    ToggleSidebar,
    ToggleTools,
    OpenTool(PanelTool),
    Theme(ThemeChoice),
    /// Switch to a Trek theme, by its id.
    TrekTheme(String),
    /// A plugin's command, a plugin's page, or a plugin turned on or off.
    PluginCommand(String, String),
    PluginPage(String, String),
    PluginPanel(String, String),
    PluginSwitch(String, bool),
    HandHolding(HandHolding),
    Settle(String),
    /// Pin the thread, or take its pin off.
    Pin(String),
    Rename(String),
    /// Out of the inbox until tomorrow morning.
    Snooze(String),
    MarkUnread(String),
    Fork(String),
    CheckForUpdates,
    /// Help › Send Feedback….
    SendFeedback,
    /// Settings › Get Set Up, whether or not Settings still lists it.
    Setup,
    /// Go to file — the IDE's ⌘P.
    OpenFile(PathBuf),
    /// Agents ⇄ Editor.
    SwitchMode(crate::workspace::Mode),
    /// The editor's layout toggles, as their shortcuts do.
    Dispatch(IdeCommand),
    /// Something done to the file in front.
    Editor(crate::workspace::EditorCommand),
    /// The thread and window commands a menu bar has (`WindowCommand`).
    Window(WindowCommand),
    /// Bring back (or put away) the picture of background computer use.
    BackgroundUse,
}

/// What a Mac's menus offer that nothing else in the palette did. Windows draws no menu bar, so
/// the palette is where they are, beside their shortcuts. Not Close Window: the palette is the
/// main window's (a thread window's ⌘K opens it there), where the menu's Close Window is off, and
/// closing the main window on Windows ends Trek.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WindowCommand {
    /// The thread on screen, in a window of its own.
    OpenInNewWindow,
    /// Pick a thread to open beside the one on screen, or with a split open, the focus across it.
    OpenBeside,
    /// The split's pane with the focus.
    ClosePane,
    /// The Share sheet for the thread on screen.
    Share,
    /// One of its copies, as its shortcut does.
    CopyLink,
    CopyMarkdown,
    CopyFolder,
    /// Interrupt the thread on screen's running turn.
    StopAgent,
    /// The composer's plan mode, for the thread on screen or the next one.
    TogglePlan,
    /// The keys that go through what needs the user.
    NextNeedsYou,
    BackToLastPrompt,
    Minimize,
    Quit,
    /// The whole interface larger, smaller, or as designed.
    ZoomIn,
    ZoomOut,
    ResetZoom,
}

/// The editor's commands that are window actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdeCommand {
    PrimaryBar,
    AiBar,
    Panel,
    NewChat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    /// Go-to-file matches in IDE mode.
    Files,
    Threads,
    Projects,
    Commands,
}

impl Group {
    fn label(self, searching: bool) -> String {
        match self {
            Group::Threads if searching => t!("palette-threads"),
            Group::Threads => t!("palette-recent"),
            Group::Files => t!("palette-files"),
            Group::Projects => t!("palette-projects"),
            Group::Commands => t!("palette-commands"),
        }
    }
}

#[derive(Clone)]
enum Glyph {
    Agent(AgentId),
    Project(String, ui::ProjectLook),
    Icon(Icon),
}

#[derive(Clone)]
pub struct Entry {
    group: Group,
    glyph: Glyph,
    pub label: SharedString,
    /// Matched words in the label (thread titles).
    label_ranges: Vec<Range<usize>>,
    /// A second line: the matching excerpt of a message.
    snippet: Option<(SharedString, Vec<Range<usize>>)>,
    /// Quiet text on the right: a shortcut, a project, a folder.
    pub hint: Option<SharedString>,
    checked: bool,
    /// A thread's project on the right: name, look, and the worktree branch it runs on.
    project: Option<(String, ui::ProjectLook, Option<String>)>,
    /// How long ago a thread last changed, after its title.
    age: Option<SharedString>,
    /// ⌘<n> opens it (the recent threads).
    pub jump: Option<usize>,
    action: Action,
}

impl Entry {
    /// All the row shows, as a screen reader says it.
    fn called(&self) -> String {
        let project = self.project.as_ref().map(|(name, ..)| name.as_str());
        let snippet = self.snippet.as_ref().map(|(words, _)| words.as_ref());
        let rest = [snippet, self.hint.as_deref(), project, self.age.as_deref()];
        let all = std::iter::once(self.label.as_ref()).chain(rest.into_iter().flatten());
        all.collect::<Vec<_>>().join(", ")
    }

    fn new(group: Group, glyph: Glyph, label: impl Into<SharedString>, action: Action) -> Self {
        Entry {
            group,
            glyph,
            label: label.into(),
            label_ranges: vec![],
            snippet: None,
            hint: None,
            checked: false,
            project: None,
            age: None,
            jump: None,
            action,
        }
    }

    fn hint(mut self, hint: impl Into<SharedString>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

/// How well `query` matches a command or project: higher is better, `None` is no match. Case
/// is ignored. The label starting with the query beats a word in it starting with the query,
/// which beats every query word starting some word, then a substring, then a keyword, then the
/// query's letters appearing in order (a typo-tolerant last resort). Within the first two, the
/// whole label or a whole word scores a little higher; other ties keep the candidates' order
/// ("settings" lists the settings pages in the order Settings shows them).
pub fn score(query: &str, label: &str, keywords: &str) -> Option<u32> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Some(0);
    }
    let label = label.to_lowercase();
    let words = |s: &str| {
        s.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    let label_words = words(&label);
    if label == q {
        return Some(1100);
    }
    if let Some(rest) = label.strip_prefix(&q) {
        let whole_word = !rest.starts_with(char::is_alphanumeric);
        return Some(1000 + if whole_word { 10 } else { 0 });
    }
    if label_words.iter().any(|w| w.starts_with(&q)) {
        return Some(800 + if label_words.contains(&q) { 10 } else { 0 });
    }
    let query_words = words(&q);
    if !query_words.is_empty()
        && query_words
            .iter()
            .all(|qw| label_words.iter().any(|w| w.starts_with(qw.as_str())))
    {
        return Some(600);
    }
    if label.contains(&q) {
        return Some(400);
    }
    // Below here a one- or two-letter query would match nearly everything.
    if q.chars().count() < 3 {
        return None;
    }
    let keyword_words = words(&keywords.to_lowercase());
    if !query_words.is_empty()
        && query_words.iter().all(|qw| {
            keyword_words
                .iter()
                .chain(&label_words)
                .any(|w| w.starts_with(qw.as_str()))
        })
    {
        return Some(300);
    }
    let mut chars = label.chars();
    if q.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| chars.any(|l| l == c))
    {
        return Some(100);
    }
    None
}

/// Where row `selected` sits among the list's children, which include a label before each
/// group's first row. Moving up onto a group's first row (or onto the very first) brings its label
/// into view too, so that row reports the label's place; moving down, the row itself is the
/// target (the label sits above it, so the row would stay below the fold).
fn scroll_target(groups: &[Group], selected: usize, upward: bool) -> Option<usize> {
    let mut labels = 0;
    for (i, g) in groups.iter().enumerate() {
        let first_of_group = i == 0 || groups[i - 1] != *g;
        if first_of_group {
            labels += 1;
        }
        if i == selected {
            return Some(if first_of_group && (upward || i == 0) {
                i + labels - 1
            } else {
                i + labels
            });
        }
    }
    None
}

/// Whether `query` names one of `commands`: it starts the label or one of its words.
fn commands_named(query: &str, best: Option<u32>) -> bool {
    query.chars().count() >= 2 && best.is_some_and(|s| s >= 800)
}

/// How long ago `ms` was, as of `now` (both unix ms), for a switcher row: "now", "3m", "2h",
/// "Yesterday", "4d", then the date ("Sep 12"). Hours hold across midnight for a few hours.
pub fn age(ms: i64, now: i64) -> String {
    let s = ((now - ms) / 1000).max(0);
    let day = |ms: i64| {
        chrono::DateTime::from_timestamp_millis(ms)
            .map(|d| d.with_timezone(&chrono::Local).date_naive())
    };
    let days = match (day(ms), day(now)) {
        (Some(then), Some(today)) => (today - then).num_days(),
        _ => s / 86_400,
    };
    match s {
        0..=59 => t!("time-now"),
        60..=3_599 => t!("time-minutes", count = s / 60),
        _ if days == 0 || s < 6 * 3_600 => t!("time-hours", count = s / 3_600),
        _ if days == 1 => t!("time-yesterday"),
        _ if days < 7 => t!("time-days", count = days),
        _ => crate::time::short_date(ms, &chrono::Local)
            .shown()
            .into_owned(),
    }
}

/// The footer's keys and what they do; ⌘1–9 only while the recent threads are listed.
fn footer_keys(jump: bool) -> Vec<(String, String)> {
    let mut out = vec![
        ("↑↓".to_string(), t!("palette-navigate")),
        (keys::localize("↵").into_owned(), t!("palette-open")),
    ];
    if jump {
        out.push((keys::localize("⌘1–9").into_owned(), t!("palette-jump")));
    }
    out.push(("Esc".to_string(), t!("palette-close")));
    out
}

/// A key as the footer and the rows show it: its letters, in ink beside grey words.
fn keycap(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_none()
        .text_size(px(text::LABEL))
        .text_color(cx.theme().foreground)
        .child(text.into())
}

/// Characters of a folder shown as a hint, at most.
const FOLDER_HINT: usize = 30;

/// `path` cut to its last folders, to fit in about `max` characters: projects side by side in one
/// parent differ only at the end. A last folder that's too long on its own is kept whole. Cut
/// at `/` or, in a Windows path (`~\Code\trek`), at `\`, and joined with the one it has.
pub(crate) fn path_tail(path: &str, max: usize) -> String {
    if path.chars().count() <= max {
        return path.to_string();
    }
    let sep = if path.contains('\\') { "\\" } else { "/" };
    let mut tail: Vec<&str> = vec![];
    let mut len = 2;
    for part in path.rsplit(['/', '\\']).filter(|p| !p.is_empty()) {
        let n = part.chars().count() + 1;
        if !tail.is_empty() && len + n > max {
            break;
        }
        len += n;
        tail.push(part);
    }
    tail.reverse();
    format!("…{sep}{}", tail.join(sep))
}

/// The search results the Threads group shows: title matches, then message matches (one per
/// thread, `Store::search` sees to that) from threads not listed already.
fn thread_hits(hits: &[SearchHit]) -> Vec<&SearchHit> {
    let (titles, messages): (Vec<&SearchHit>, Vec<&SearchHit>) =
        hits.iter().partition(|h| h.position.is_none());
    let titles: Vec<&SearchHit> = titles.into_iter().take(TITLE_HITS).collect();
    let listed: std::collections::HashSet<&str> =
        titles.iter().map(|h| h.thread_id.as_str()).collect();
    let messages = messages
        .into_iter()
        .filter(|h| !listed.contains(h.thread_id.as_str()))
        .take(MESSAGE_HITS);
    titles.into_iter().chain(messages).collect()
}

/// Titles can hold line breaks (a pasted first message); rows show them on one line.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Keep the candidates `query` matches, best first; equal scores keep their order.
fn rank<T>(query: &str, candidates: Vec<(T, String, String)>) -> Vec<T> {
    let scored = candidates
        .into_iter()
        .filter_map(|(item, label, keywords)| score(query, &label, &keywords).map(|s| (s, item)))
        .collect();
    by_score(scored)
}

fn by_score<T>(mut scored: Vec<(u32, T)>) -> Vec<T> {
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(_, item)| item).collect()
}

pub struct CommandPalette {
    /// The IDE's go-to-file index, rebuilt (off the main thread) when the palette opens on a
    /// different root.
    file_index: Vec<String>,
    file_root: Option<PathBuf>,
    _index: Option<Task<()>>,
    /// Quick Open (⌘P in the editor): files only, `>` for commands.
    pub files_only: bool,
    /// Picking a thread to open beside the one on screen (⌘\): threads only.
    pub beside_only: bool,
    workspace: Entity<Workspace>,
    right_panel: Entity<RightPanel>,
    basecamp: Entity<crate::basecamp::Basecamp>,
    input: Entity<InputState>,
    pub open: bool,
    /// It opens at once (opened all day, mostly from the keyboard: no animation, as Raycast has
    /// none) and leaves on `QUICK`: dismissed, it stays drawn (rows and all) until it has faded.
    presence: crate::motion::Presence<()>,
    query: String,
    selected: usize,
    /// The arrow keys put it there, since the last letter.
    stepped: bool,
    /// Full-text results and the query they answer (kept on screen until the next ones arrive).
    hits: Vec<SearchHit>,
    hits_for: String,
    /// `Workspace::search_epoch` the hits were searched at; a newer one searches again.
    epoch: u64,
    /// Enter came before the results for the current text: confirm once they're in.
    confirm_when_ready: bool,
    scroll: ScrollHandle,
    /// The desktop's first look at what it can snapshot is out: redraw when it answers, so the
    /// Settings entries include App Snapshots without waiting for another change.
    desktop_check: bool,
    /// Where focus was before the palette opened; it goes back there on close.
    restore: Option<FocusHandle>,
    _search: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl CommandPalette {
    pub fn new(
        workspace: Entity<Workspace>,
        right_panel: Entity<RightPanel>,
        basecamp: Entity<crate::basecamp::Basecamp>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t!("palette-search")));
        let subscriptions = vec![
            cx.subscribe_in(
                &input,
                window,
                |this, state, event: &InputEvent, window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let q = state.read(cx).value().to_string();
                        this.set_query(q, window, cx);
                    }
                },
            ),
            // The index took in more (background indexing, a finished turn): search again.
            cx.observe_in(&workspace, window, |this, ws, window, cx| {
                if this.open
                    && ws.read(cx).search_epoch != this.epoch
                    && !this.query.trim().is_empty()
                {
                    this.search(window, cx);
                }
            }),
        ];
        Self {
            workspace,
            right_panel,
            basecamp,
            file_index: vec![],
            file_root: None,
            _index: None,
            files_only: false,
            beside_only: false,
            input,
            open: false,
            presence: crate::motion::Presence::new(crate::motion::QUICK),
            query: String::new(),
            selected: 0,
            stepped: false,
            hits: vec![],
            hits_for: String::new(),
            epoch: 0,
            confirm_when_ready: false,
            scroll: ScrollHandle::new(),
            desktop_check: false,
            restore: None,
            _search: None,
            _subscriptions: subscriptions,
        }
    }

    /// The row the keyboard is on.
    #[cfg(any(test, feature = "test-support"))]
    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open && !self.files_only && !self.beside_only {
            self.dismiss(window, cx)
        } else {
            self.set_files_only(false, window, cx);
            self.show(window, cx)
        }
    }

    /// ⌘\ on a thread: pick another to open beside it (again: closes it).
    pub fn toggle_beside(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open && self.beside_only {
            self.dismiss(window, cx)
        } else {
            self.set_files_only(false, window, cx);
            self.beside_only = true;
            self.input.update(cx, |s, cx| {
                s.set_placeholder(t!("palette-beside"), window, cx)
            });
            self.show(window, cx)
        }
    }

    /// ⌘P in the editor: Quick Open on the IDE folder's files (again: closes it).
    pub fn toggle_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open && self.files_only {
            self.dismiss(window, cx)
        } else {
            self.set_files_only(true, window, cx);
            self.show(window, cx)
        }
    }

    fn set_files_only(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.files_only = on;
        self.beside_only = false;
        let hint = if on {
            t!("palette-file-search")
        } else {
            t!("palette-search")
        };
        self.input
            .update(cx, |s, cx| s.set_placeholder(hint, window, cx));
    }

    /// Show the palette, or leave it as it is when it's already open (⌘K from a thread window).
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            // The beside picker was for the keys that asked for it.
            if self.beside_only {
                self.set_files_only(false, window, cx);
            }
            self.show(window, cx);
        }
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The editor's go-to-file: index the IDE root the first time the palette opens on it, in
        // the background (a big folder takes a while); rows come in when it's done.
        let root = self
            .workspace
            .read(cx)
            .ide()
            .then(|| self.workspace.read(cx).ide_root.clone())
            .flatten();
        if root != self.file_root {
            self.file_root = root.clone();
            self.file_index.clear();
            self._index = root.map(|r| {
                cx.spawn(async move |this, cx| {
                    let files = cx
                        .background_executor()
                        .spawn(async move { crate::mentions::index_files(&r) })
                        .await;
                    let _ = this.update(cx, |this, cx| {
                        this.file_index = files;
                        cx.notify();
                    });
                })
            });
        }
        // Already open (⌘P then ⌘K): what has focus now is the palette's own input, not what to go back to.
        let reopened = self.open;
        self.open = true;
        // At once, even mid-exit: reopened as it fades, it's back whole.
        self.presence.enter((), false, crate::motion::now(cx));
        if !reopened {
            self.restore = window.focused(cx);
        }
        self.selected = 0;
        self.stepped = false;
        self.input.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        self.set_query(String::new(), window, cx);
        self.set_overlay(true, cx);
        cx.notify();
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        let motion = self.workspace.read(cx).motion(cx);
        self.presence.exit(motion, crate::motion::now(cx));
        self._search = None;
        self.confirm_when_ready = false;
        if let Some(h) = self.restore.take() {
            h.focus(window, cx);
        }
        // Keys mustn't reach it while it goes.
        if self
            .input
            .read(cx)
            .focus_handle(cx)
            .contains_focused(window, cx)
        {
            window.blur(cx);
        }
        self.set_overlay(false, cx);
        cx.notify();
    }

    /// Native views (the browser) hide while a Trek surface is over them.
    fn set_overlay(&self, open: bool, cx: &mut Context<Self>) {
        self.workspace.update(cx, |ws, cx| {
            if ws.overlay_open != open {
                ws.overlay_open = open;
                cx.notify();
            }
        });
    }

    fn set_query(&mut self, query: String, window: &mut Window, cx: &mut Context<Self>) {
        self.query = query;
        self.selected = 0;
        self.stepped = false;
        self.scroll.scroll_to_item(0);
        self.search(window, cx);
    }

    /// Results for the current text are still on their way.
    fn pending(&self) -> bool {
        let q = self.query.trim();
        !q.is_empty() && self.hits_for != q
    }

    fn search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let q = self.query.trim().to_string();
        let ws = self.workspace.read(cx);
        self.epoch = ws.search_epoch;
        // Quick Open lists no threads, and the beside picker goes by title: nothing to search for.
        if trek_core::store::fts_query(&q).is_none() || self.files_only || self.beside_only {
            self.hits.clear();
            self.hits_for = q;
            self._search = None;
            cx.notify();
            return;
        }
        let store = ws.store.clone();
        self._search = Some(cx.spawn_in(window, async move |this, cx| {
            let query = q.clone();
            // Title matches crowd out message matches from the same thread, so ask for enough
            // of each that MESSAGE_HITS remain.
            let hits = cx
                .background_executor()
                .spawn(async move { store.search(&query, TITLE_HITS + MESSAGE_HITS) })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                match hits {
                    Ok(hits) => this.hits = hits,
                    Err(e) => {
                        tracing::warn!("search: {e}");
                        this.hits.clear();
                    }
                }
                this.hits_for = q;
                if std::mem::take(&mut this.confirm_when_ready) {
                    this.confirm(this.selected, window, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn entries(&self, cx: &App) -> Vec<Entry> {
        if self.files_only {
            return self.file_entries(cx);
        }
        if self.beside_only {
            return self.beside_entries(cx);
        }
        let ws = self.workspace.read(cx);
        let q = self.query.trim();
        let searching = !q.is_empty();
        let now = trek_core::store::now_ms();
        // A thread's project badge and age.
        let about = |mut e: Entry, t: &trek_core::store::Thread| {
            if let Some(p) = t.project_id.as_ref().and_then(|p| ws.project(p)) {
                let branch = t.worktree.as_ref().map(|w| w.branch.clone());
                e.project = Some((p.name.clone(), ws.project_look(&p.path), branch));
            }
            e.age = Some(age(t.updated_at, now).into());
            e
        };
        let mut out = Vec::new();
        // Typing a command's name ("theme", "terminal") puts the commands first: below a page of
        // threads that merely mention the word, the command would be out of sight.
        let (named, commands) = self.commands(q, cx);
        let n = commands.len();
        let commands: Vec<Entry> = commands
            .into_iter()
            .take(if searching { COMMANDS } else { n })
            .collect();
        if named {
            out.extend(commands.iter().cloned());
        }

        // In the editor, files lead ⌘K too.
        if searching && ws.ide() {
            out.extend(self.matching_files(q, 12));
        }

        // Agents' threads and projects are Agents mode's: the editor lists none (its own chats
        // are in the AI side bar's history).
        let ide = ws.ide();
        if searching && !ide {
            for h in thread_hits(&self.hits) {
                let Some(t) = ws.thread(&h.thread_id) else {
                    continue;
                };
                let mut e = match ItemRef::of_hit(h) {
                    // A message: the thread's title, and the excerpt under it.
                    Some(_) => {
                        let mut e = Entry::new(
                            Group::Threads,
                            Glyph::Agent(t.agent.clone()),
                            one_line(&t.title),
                            Action::OpenMessage((*h).clone()),
                        );
                        let (snippet, ranges) = ui::lead_to_match(&h.snippet, &h.ranges, 32);
                        e.snippet = Some((snippet.into(), ranges));
                        e
                    }
                    None => {
                        // Long titles (an imported thread's first prompt) can hide the match past the cut.
                        let (label, ranges) = ui::lead_to_match(&h.snippet, &h.ranges, TITLE_LEAD);
                        let mut e = Entry::new(
                            Group::Threads,
                            Glyph::Agent(t.agent.clone()),
                            label,
                            Action::OpenThread(t.id.clone()),
                        );
                        e.label_ranges = ranges;
                        e
                    }
                };
                e = about(e, t);
                out.push(e);
            }
        } else if !ide {
            // Sub-agents show in their parent; a search still finds them. Side chats and editor
            // chats aren't Agents threads.
            let mut recent: Vec<_> = ws
                .threads
                .iter()
                .filter(|t| {
                    t.side_of.is_none()
                        && !t.editor_chat
                        && (!t.for_board || t.needs_you())
                        && t.parent_id.is_none()
                        && t.archived_at.is_none()
                })
                .collect();
            recent.sort_by_key(|t| -t.updated_at);
            for (n, t) in recent.into_iter().take(RECENT).enumerate() {
                let mut e = about(
                    Entry::new(
                        Group::Threads,
                        Glyph::Agent(t.agent.clone()),
                        one_line(&t.title),
                        Action::OpenThread(t.id.clone()),
                    ),
                    t,
                );
                e.jump = Some(n + 1);
                out.push(e);
            }
        }

        // Projects: a new thread in one, or its settings (those only when searching).
        let mut projects = vec![];
        for p in ws.workspace_projects().into_iter().filter(|_| !ide) {
            let glyph = Glyph::Project(p.name.clone(), ws.project_look(&p.path));
            let folder = trek_core::paths::tildify(&p.path);
            let keywords = format!("{} {}", p.remote.clone().unwrap_or_default(), folder);
            let folder = path_tail(&folder, FOLDER_HINT);
            let new = Entry::new(
                Group::Projects,
                glyph.clone(),
                t!("palette-project-new", project = &p.name),
                Action::NewThreadIn(p.path.clone()),
            )
            .hint(folder.clone());
            projects.push((new, p.name.clone(), keywords.clone()));
            if searching {
                let settings = Entry::new(
                    Group::Projects,
                    glyph,
                    t!("palette-project-settings", project = &p.name),
                    Action::ProjectSettings(p.id.clone()),
                )
                .hint(folder);
                let label = settings.label.to_string();
                projects.push((settings, label, format!("{keywords} settings")));
            }
        }
        out.extend(
            rank(q, projects)
                .into_iter()
                .take(if searching { PROJECTS } else { 4 }),
        );
        if !named {
            out.extend(commands);
        }
        out
    }

    /// The threads ⌘\ offers: the sub-agents of the thread on screen first (to watch one beside
    /// its parent), then the recent ones. Not the thread on screen: it can't go beside itself.
    fn beside_entries(&self, cx: &App) -> Vec<Entry> {
        let ws = self.workspace.read(cx);
        let now = trek_core::store::now_ms();
        let front = ws.focused_thread();
        let mut threads: Vec<&trek_core::store::Thread> = ws
            .threads
            .iter()
            .filter(|t| {
                t.side_of.is_none()
                    && !t.editor_chat
                    && (!t.for_board || t.needs_you())
                    && t.archived_at.is_none()
                    && Some(t.id.as_str()) != front
            })
            .collect();
        threads.sort_by_key(|t| {
            let child = front.is_some() && t.parent_id.as_deref() == front;
            (!child, t.parent_id.is_some(), -t.updated_at)
        });
        let candidates = threads
            .into_iter()
            .map(|t| {
                let mut e = Entry::new(
                    Group::Threads,
                    Glyph::Agent(t.agent.clone()),
                    one_line(&t.title),
                    Action::OpenThread(t.id.clone()),
                );
                if let Some(p) = t.project_id.as_ref().and_then(|p| ws.project(p)) {
                    let branch = t.worktree.as_ref().map(|w| w.branch.clone());
                    e.project = Some((p.name.clone(), ws.project_look(&p.path), branch));
                }
                e.age = Some(age(t.updated_at, now).into());
                (e, t.title.clone(), ws.model_label(t).to_string())
            })
            .collect();
        rank(self.query.trim(), candidates)
            .into_iter()
            .take(RECENT)
            .collect()
    }

    /// The IDE folder's files matching `q`, best first.
    fn matching_files(&self, q: &str, limit: usize) -> Vec<Entry> {
        let Some(root) = &self.file_root else {
            return vec![];
        };
        crate::mentions::match_files(&self.file_index, q, limit)
            .into_iter()
            .filter(|f| !f.ends_with('/'))
            .map(|rel| {
                let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
                let dir = rel.rsplit_once('/').map(|(d, _)| d.to_string());
                let mut e = Entry::new(
                    Group::Files,
                    Glyph::Icon(Icon::new(IconName::File)),
                    name,
                    Action::OpenFile(root.join(&rel)),
                );
                if let Some(d) = dir {
                    e = e.hint(path_tail(&d, FOLDER_HINT));
                }
                e
            })
            .collect()
    }

    /// Quick Open's rows: the files matching the text (with none, the ones opened lately, then
    /// the folder's first), or with `>`, the commands.
    fn file_entries(&self, cx: &App) -> Vec<Entry> {
        let q = self.query.trim();
        if let Some(rest) = q.strip_prefix('>') {
            return self
                .commands(rest.trim(), cx)
                .1
                .into_iter()
                .take(COMMANDS * 2)
                .collect();
        }
        if !q.is_empty() {
            return self.matching_files(q, 40);
        }
        let Some(root) = &self.file_root else {
            return vec![];
        };
        let ws = self.workspace.read(cx);
        let recent = ws
            .settings
            .ide
            .recent_files
            .iter()
            .map(PathBuf::from)
            .filter(|p| p.starts_with(root))
            .filter_map(|p| p.strip_prefix(root).ok().map(crate::mentions::rel_string));
        let mut seen = std::collections::HashSet::new();
        recent
            .chain(
                self.file_index
                    .iter()
                    .filter(|f| !f.ends_with('/'))
                    .cloned(),
            )
            .filter(|rel| seen.insert(rel.clone()))
            .take(30)
            .map(|rel| {
                let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
                let dir = rel.rsplit_once('/').map(|(d, _)| d.to_string());
                let mut e = Entry::new(
                    Group::Files,
                    Glyph::Icon(Icon::new(IconName::File)),
                    name,
                    Action::OpenFile(root.join(&rel)),
                );
                if let Some(d) = dir {
                    e = e.hint(path_tail(&d, FOLDER_HINT));
                }
                e
            })
            .collect()
    }

    /// Whether commands lead the results, and each matching command once.
    fn commands(&self, query: &str, cx: &App) -> (bool, Vec<Entry>) {
        let ws = self.workspace.read(cx);
        let mut out = vec![];
        let mut add = |PaletteCommand { entry, english }: PaletteCommand, keywords: &str| {
            if let Some(rank) = best_score(query, &entry.label, &english, keywords) {
                out.push((rank, entry));
            }
        };
        let icon = |i: Icon| Glyph::Icon(i);

        // A thread is Agents mode's; the editor has New chat (below).
        if !ws.ide() {
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::icons::Mark::NewThread)),
                    name("palette-new-thread"),
                    Action::NewThread,
                )
                .hint(keys::hint(Id::NewThread)),
                "create start chat compose",
            );
        }
        // Agents ⇄ Editor, and the editor's layout.
        if ws.ide() {
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::MessageSquare)),
                    name("palette-switch-agents"),
                    Action::SwitchMode(crate::workspace::Mode::Agents),
                )
                .hint(keys::hint(Id::SwitchMode)),
                "harness inbox chat threads mode layout",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::icons::Mark::NewThread)),
                    name("palette-new-chat"),
                    Action::Dispatch(IdeCommand::NewChat),
                )
                .hint(keys::hint(Id::NewThread)),
                "agent ai side bar conversation",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(IconName::PanelLeft)),
                    name("palette-primary-bar"),
                    Action::Dispatch(IdeCommand::PrimaryBar),
                )
                .hint(keys::hint(Id::ToggleSidebar)),
                "explorer files hide show layout",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(IconName::PanelRight)),
                    name("palette-ai-bar"),
                    Action::Dispatch(IdeCommand::AiBar),
                )
                .hint(keys::hint(Id::ToggleAiBar)),
                "agent chat hide show layout",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(IconName::PanelBottom)),
                    name("palette-panel"),
                    Action::Dispatch(IdeCommand::Panel),
                )
                .hint(keys::hint(Id::ToggleRightPanel)),
                "terminal problems output bottom hide show layout",
            );
        } else {
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::CodeXml)),
                    name("palette-switch-editor"),
                    Action::SwitchMode(crate::workspace::Mode::Editor),
                )
                .hint(keys::hint(Id::SwitchMode)),
                "ide code files workbench mode layout",
            );
        }
        // The file in front: in the editor, or on its own in Agents mode.
        if ws.ide() || matches!(ws.route, Route::Editor { .. }) {
            use crate::workspace::EditorCommand;
            add(
                PaletteCommand::new(
                    icon(Icon::new(IconName::Close)),
                    name("palette-close-file"),
                    Action::Editor(EditorCommand::Close),
                )
                .hint(keys::hint(Id::CloseTab)),
                "editor tab exit leave back",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::CodeXml)),
                    name("palette-format"),
                    Action::Editor(EditorCommand::Format),
                )
                .hint(keys::hint(Id::FormatDocument)),
                "editor prettier rustfmt black gofmt indent tidy",
            );
        }
        add(
            PaletteCommand::new(
                icon(Icon::new(IconName::FolderOpen)),
                name("palette-folder"),
                Action::OpenFolder,
            )
            .hint(keys::hint(Id::OpenFolder)),
            "project add repository",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::icons::Mark::Basecamp)),
                name("menu-basecamp"),
                Action::Basecamp,
            )
            .hint(keys::hint(Id::OpenBasecamp)),
            "recap today week all time summary inbox review usage tokens stats",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(IconName::CircleAlert)),
                name("palette-next"),
                Action::Window(WindowCommand::NextNeedsYou),
            )
            .hint(keys::hint(Id::NextNeedsYou)),
            "jump go waiting approval question failed finished unread inbox attention",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::assets::Lucide::Undo2)),
                name("palette-previous"),
                Action::Window(WindowCommand::BackToLastPrompt),
            )
            .hint(keys::hint(Id::BackToLastPrompt)),
            "jump go return previous thread message",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(Mark::Setup)),
                name("settings-general-setup-again"),
                Action::Setup,
            ),
            "show onboarding welcome get set up tour intro permissions agents api keys local models phone first run",
        );
        // On Basecamp, the span its recap covers.
        if ws.route == Route::Basecamp {
            let current = self.basecamp.read(cx).range();
            for range in trek_core::basecamp::Range::PRESETS {
                let e = PaletteCommand::new(
                    icon(Icon::new(crate::icons::Mark::Basecamp)),
                    name(range_key(range)).map(|range| format!("Basecamp: {range}")),
                    Action::BasecampRange(range),
                )
                .checked(range == current);
                add(
                    e,
                    "recap range span today week month all time ever history analytics",
                );
            }
        }
        // While an agent uses the computer in the background: its picture-in-picture window.
        let behind = ws.background_use.read(cx);
        if !behind.sessions.is_empty() {
            let label = if behind.showing() {
                name("palette-hide-background")
            } else {
                name("palette-show-background")
            };
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::AppWindow)),
                    label,
                    Action::BackgroundUse,
                ),
                "computer use picture in picture pip window watch agent clicking typing",
            );
        }
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::icons::Mark::Notes)),
                name("palette-notes"),
                Action::Notes,
            )
            .hint(keys::hint(Id::OpenNotes)),
            "jot write todo checklist scratch pad memo",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::assets::Lucide::AppWindow)),
                name("palette-designs"),
                Action::Designs,
            ),
            "design canvas board screens pages mockup prototype draw ui website app",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::icons::Mark::Study)),
                name("palette-study"),
                Action::Study,
            )
            .hint(keys::hint(Id::OpenStudy)),
            "learn tutor teach practice quiz flashcards understand course lesson",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::icons::Mark::Bots)),
                name("palette-bots"),
                Action::Bots,
            ),
            "bot telegram mausbot manus openai grok xai agent assistant routine schedule",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::icons::Mark::NewThread)),
                name("palette-no-project"),
                Action::NewChat,
            ),
            "chat scratch no project question",
        );

        let glass = ws.settings.appearance.glass;
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::icons::Mark::Appearance)),
                if glass {
                    name("palette-glass-off")
                } else {
                    name("palette-glass-on")
                },
                Action::Glass(!glass),
            ),
            "appearance translucent blur transparent vibrancy theme",
        );

        // The thread on screen: the harness's, or the editor's AI side bar chat.
        let thread = ws.focused_thread().and_then(|id| ws.thread(id)).cloned();
        if let Some(t) = thread.as_ref().filter(|t| t.settled_at.is_none()) {
            add(
                PaletteCommand::new(
                    icon(Icon::new(IconName::Check)),
                    name("palette-settle"),
                    Action::Settle(t.id.clone()),
                )
                .hint(keys::hint(Id::SettleThread)),
                "done finish inbox archive",
            );
        }
        if let Some(t) = thread.as_ref() {
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::GitFork)),
                    name("palette-fork"),
                    Action::Fork(t.id.clone()),
                ),
                "branch copy duplicate conversation",
            );
            let pinned = t.pinned_at.is_some();
            add(
                PaletteCommand::new(
                    icon(Icon::new(if pinned {
                        crate::assets::Lucide::PinOff
                    } else {
                        crate::assets::Lucide::Pin
                    })),
                    if pinned {
                        name("palette-unpin")
                    } else {
                        name("palette-pin")
                    },
                    Action::Pin(t.id.clone()),
                ),
                "favorite keep top",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::Pencil)),
                    name("palette-rename"),
                    Action::Rename(t.id.clone()),
                ),
                "title name",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::Clock)),
                    name("palette-snooze"),
                    Action::Snooze(t.id.clone()),
                ),
                "later remind hide wake",
            );
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::CircleDashed)),
                    name("palette-unread"),
                    Action::MarkUnread(t.id.clone()),
                ),
                "inbox unseen",
            );
        }
        // Hand-holding applies to the thread on screen, or to the next new thread.
        if ws.ide() || matches!(ws.route, Route::Thread(_) | Route::Draft { .. }) {
            let current = ws.prefs_in(&ws.focused_scope()).hand_holding;
            let unlocked = ws.settings.permissions.full_access_unlocked;
            for level in HandHolding::ALL {
                let mut e = PaletteCommand::new(
                    icon(crate::composer::hand_icon(level)),
                    with_name("palette-autonomy", "level", name(level_key(level))),
                    Action::HandHolding(level),
                )
                .checked(level == current);
                if level == HandHolding::FullAccess && !unlocked {
                    e = e.hint(t!("palette-off"));
                }
                add(e, "permissions access mode approval supervise autonomy");
            }
        }
        add(
            PaletteCommand::new(
                icon(Icon::new(IconName::PanelLeft)),
                name("palette-sidebar"),
                Action::ToggleSidebar,
            )
            .hint(keys::hint(Id::ToggleSidebar)),
            "hide show inbox",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(IconName::PanelRight)),
                name("palette-tools"),
                Action::ToggleTools,
            )
            .hint(keys::hint(Id::ToggleRightPanel)),
            "right panel hide show",
        );
        for tool in PanelTool::offered() {
            add(
                PaletteCommand::new(
                    icon(crate::panels::tool_icon(tool)),
                    with_name("palette-open-item", "item", tool_name(tool)),
                    Action::OpenTool(tool),
                ),
                "tools panel",
            );
        }
        let theme = ws.settings.appearance.theme;
        for (choice, label, glyph) in [
            (
                ThemeChoice::Night,
                with_name("palette-theme", "theme", Name::plain("Night")),
                Icon::new(crate::assets::Lucide::Moon),
            ),
            (
                ThemeChoice::Paper,
                with_name("palette-theme", "theme", Name::plain("Paper")),
                Icon::new(crate::assets::Lucide::Sun),
            ),
            (
                ThemeChoice::System,
                with_name(
                    "palette-theme",
                    "theme",
                    name(match trek_words::os() {
                        trek_words::Os::Mac => "palette-system-mac",
                        trek_words::Os::Linux => "palette-system",
                        trek_words::Os::Windows => "palette-system-windows",
                    }),
                ),
                Icon::new(crate::assets::Lucide::Monitor),
            ),
        ] {
            add(
                PaletteCommand::new(icon(glyph), label, Action::Theme(choice))
                    .checked(choice == theme),
                "appearance dark light system mode colors",
            );
        }
        // Trek themes: a whole look each (`themes`).
        let shown = crate::themes::shown_id(cx);
        for t in crate::themes::list(cx) {
            let checked = t.id == shown;
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::Palette)),
                    with_name("palette-use-theme", "name", Name::plain(t.name)),
                    Action::TrekTheme(t.id),
                )
                .checked(checked),
                &format!(
                    "theme themes look style template appearance skin {}",
                    t.description.to_lowercase()
                ),
            );
        }
        // Plugins: their commands and pages, and each one's switch.
        for entry in crate::plugins::palette_entries(cx) {
            use crate::plugins::PaletteEntry;
            match entry {
                PaletteEntry::Command {
                    plugin,
                    command,
                    title,
                    key,
                } => add(
                    PaletteCommand::new(
                        icon(Icon::new(crate::icons::Mark::Plugins)),
                        Name::plain(title),
                        Action::PluginCommand(plugin.clone(), command),
                    )
                    // Its keys as the user has them (Settings › Keyboard Shortcuts).
                    .hint(key.map(|k| keys::label(&k)).unwrap_or_default()),
                    &format!("plugin mod {plugin}"),
                ),
                PaletteEntry::Page {
                    plugin,
                    page,
                    title,
                    icon: name,
                } => add(
                    PaletteCommand::new(
                        icon(Icon::empty().path(crate::plugins::icon_path(&name))),
                        with_name("palette-open-item", "item", Name::plain(title)),
                        Action::PluginPage(plugin.clone(), page),
                    ),
                    &format!("page plugin mod {plugin}"),
                ),
                PaletteEntry::Panel {
                    plugin,
                    panel,
                    title,
                    icon: name,
                } => add(
                    PaletteCommand::new(
                        icon(Icon::empty().path(crate::plugins::icon_path(&name))),
                        with_name("palette-plugin-panel", "title", Name::plain(title)),
                        Action::PluginPanel(plugin.clone(), panel),
                    ),
                    &format!("panel plugin mod tool {plugin}"),
                ),
                PaletteEntry::Switch { plugin, name, on } => add(
                    PaletteCommand::new(
                        icon(Icon::new(crate::icons::Mark::Plugins)),
                        with_name(
                            if on {
                                "palette-plugin-off"
                            } else {
                                "palette-plugin-on"
                            },
                            "name",
                            Name::plain(name),
                        ),
                        Action::PluginSwitch(plugin.clone(), !on),
                    ),
                    &format!("plugin mod widget enable disable {plugin}"),
                ),
            }
        }
        for page in crate::settings_view::pages(ws) {
            let mut e = PaletteCommand::new(
                icon(crate::settings_view::page_icon(page)),
                with_name(
                    "settings-palette-page",
                    "page",
                    Name {
                        display: page.title(),
                        english: page.label().into(),
                    },
                ),
                Action::Settings(page),
            );
            if page == SettingsPage::General {
                e = e.hint(keys::hint(Id::OpenSettings));
            }
            add(e, &settings_search(page));
        }
        add(
            PaletteCommand::new(
                icon(Icon::new(IconName::RefreshCw)),
                name("palette-updates"),
                Action::CheckForUpdates,
            ),
            "update version release upgrade",
        );
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::icons::Mark::Feedback)),
                name("palette-feedback"),
                Action::SendFeedback,
            ),
            "feedback bug report issue problem idea suggestion help contact",
        );
        // The thread and window commands a Mac's menus have and Windows, with no menu bar, finds here.
        let running = thread
            .as_ref()
            .is_some_and(|t| ws.live.get(&t.id).is_some_and(|l| l.turn_started.is_some()));
        if thread.is_some() {
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::SquareArrowOutUpRight)),
                    name("palette-window"),
                    Action::Window(WindowCommand::OpenInNewWindow),
                )
                .hint(keys::hint(Id::OpenInNewWindow)),
                "pop out separate window detach",
            );
            if ws.split_live().is_some() {
                add(
                    PaletteCommand::new(
                        icon(Icon::new(crate::assets::Lucide::Columns2)),
                        name("palette-focus-pane"),
                        Action::Window(WindowCommand::OpenBeside),
                    )
                    .hint(keys::hint(Id::OpenBeside)),
                    "split view side by side switch across",
                );
                add(
                    PaletteCommand::new(
                        icon(Icon::new(IconName::Close)),
                        name("palette-close-pane"),
                        Action::Window(WindowCommand::ClosePane),
                    )
                    .hint(keys::hint(Id::CloseTab)),
                    "split view side by side full width",
                );
            } else if !ws.ide() {
                add(
                    PaletteCommand::new(
                        icon(Icon::new(crate::assets::Lucide::Columns2)),
                        name("palette-split"),
                        Action::Window(WindowCommand::OpenBeside),
                    )
                    .hint(keys::hint(Id::OpenBeside)),
                    "split view side by side two compare models",
                );
            }
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::Share)),
                    name("palette-share"),
                    Action::Window(WindowCommand::Share),
                ),
                "share link gist export html markdown send phone iphone machine",
            );
            for (label, command, id, glyph, words) in [
                (
                    name("palette-link"),
                    WindowCommand::CopyLink,
                    Id::CopyThreadLink,
                    Icon::new(crate::assets::Lucide::Link),
                    "copy url trek link",
                ),
                (
                    name("palette-markdown"),
                    WindowCommand::CopyMarkdown,
                    Id::CopyThreadMarkdown,
                    Icon::new(IconName::Copy),
                    "copy transcript conversation markdown",
                ),
                (
                    name("palette-folder-path"),
                    WindowCommand::CopyFolder,
                    Id::CopyThreadFolder,
                    Icon::new(IconName::FolderOpen),
                    "copy folder path cwd directory",
                ),
            ] {
                add(
                    PaletteCommand::new(icon(glyph), label, Action::Window(command))
                        .hint(keys::hint(id)),
                    words,
                );
            }
        }
        if running {
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::Square)),
                    name("palette-stop"),
                    Action::Window(WindowCommand::StopAgent),
                )
                .hint(keys::hint(Id::Interrupt)),
                "interrupt cancel halt abort turn",
            );
        }
        if ws.ide() || matches!(ws.route, Route::Thread(_) | Route::Draft { .. }) {
            let plan = ws.prefs_in(&ws.focused_scope()).plan;
            add(
                PaletteCommand::new(
                    icon(Icon::new(crate::assets::Lucide::Map)),
                    name("palette-plan"),
                    Action::Window(WindowCommand::TogglePlan),
                )
                .hint(keys::hint(Id::TogglePlan))
                .checked(plan),
                "toggle plan before acting read only",
            );
        }
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::assets::Lucide::Minus)),
                name("palette-minimize"),
                Action::Window(WindowCommand::Minimize),
            )
            .hint(keys::hint(Id::Minimize)),
            "hide taskbar",
        );
        let zoom = crate::zoom::current(cx);
        for (glyph, label, command, id, words) in [
            (
                crate::assets::Lucide::ZoomIn,
                name("palette-zoom-in"),
                WindowCommand::ZoomIn,
                Id::ZoomIn,
                "larger bigger text size font scale",
            ),
            (
                crate::assets::Lucide::Minus,
                name("palette-zoom-out"),
                WindowCommand::ZoomOut,
                Id::ZoomOut,
                "smaller text size font scale",
            ),
            (
                crate::assets::Lucide::Type,
                name("palette-zoom-reset"),
                WindowCommand::ResetZoom,
                Id::ResetZoom,
                "zoom reset 100 default text size font scale",
            ),
        ] {
            add(
                PaletteCommand::new(
                    icon(Icon::new(glyph)),
                    label.map(|label| {
                        format!("{label} ({})", trek_core::settings::zoom_percent(zoom))
                    }),
                    Action::Window(command),
                )
                .hint(keys::hint(id)),
                words,
            );
        }
        add(
            PaletteCommand::new(
                icon(Icon::new(crate::assets::Lucide::Power)),
                name("menu-quit"),
                Action::Window(WindowCommand::Quit),
            )
            .hint(keys::hint(Id::Quit)),
            "quit exit close app",
        );
        let named = commands_named(query, out.iter().map(|(score, _)| *score).max());
        (named, by_score(out))
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        let groups: Vec<Group> = self.entries(cx).iter().map(|e| e.group).collect();
        if groups.is_empty() {
            return;
        }
        self.selected = (self.selected as isize + delta).rem_euclid(groups.len() as isize) as usize;
        self.stepped = true;
        if let Some(child) = scroll_target(&groups, self.selected, delta < 0) {
            self.scroll.scroll_to_item(child);
        }
        cx.notify();
    }

    /// ⌘<n>: open the n-th recent thread, when they're listed. False when there's none to open.
    pub fn jump(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.entries(cx).iter().position(|e| e.jump == Some(n)) else {
            return false;
        };
        self.confirm(ix, window, cx);
        true
    }

    fn confirm(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(entry) = self.entries(cx).into_iter().nth(ix) else {
            return;
        };
        let beside = std::mem::take(&mut self.beside_only);
        self.dismiss(window, cx);
        let ws = self.workspace.clone();
        match entry.action {
            Action::OpenThread(id) if beside => ws.update(cx, |ws, cx| ws.open_beside(&id, cx)),
            Action::OpenThread(id) => ws.update(cx, |ws, cx| ws.open_thread_here(&id, cx)),
            Action::OpenMessage(hit) => ws.update(cx, |ws, cx| ws.open_hit(&hit, cx)),
            Action::NewThreadIn(path) => ws.update(cx, |ws, cx| {
                ws.navigate(
                    Route::Draft {
                        project: Some(path),
                    },
                    cx,
                )
            }),
            Action::ProjectSettings(id) => {
                ws.update(cx, |ws, cx| ws.open_project_settings(Some(id), cx))
            }
            Action::NewThread => ws.update(cx, |ws, cx| ws.new_thread(cx)),
            Action::Basecamp => ws.update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx)),
            Action::BasecampRange(range) => {
                self.basecamp.update(cx, |b, cx| b.set_range(range, cx))
            }
            Action::Notes => ws.update(cx, |ws, cx| ws.navigate(Route::Notes, cx)),
            Action::Designs => ws.update(cx, |ws, cx| ws.navigate(Route::Designs, cx)),
            Action::Study => ws.update(cx, |ws, cx| ws.navigate(Route::Study, cx)),
            Action::Bots => ws.update(cx, |ws, cx| ws.open_bots(cx)),
            Action::Setup => ws.update(cx, |ws, cx| ws.open_settings(SettingsPage::GetSetUp, cx)),
            Action::BackgroundUse => {
                let b = ws.read(cx).background_use.clone();
                b.update(cx, |b, cx| b.toggle(cx));
            }
            Action::NewChat => {
                ws.update(cx, |ws, cx| ws.navigate(Route::Draft { project: None }, cx))
            }
            Action::Glass(on) => ws.update(cx, |ws, cx| {
                ws.settings.appearance.glass = on;
                ws.save_settings(cx);
            }),
            Action::OpenFolder => ws.update(cx, |ws, cx| ws.open_folder(cx)),
            Action::Settings(SettingsPage::Project) => {
                ws.update(cx, |ws, cx| ws.open_project_settings(None, cx))
            }
            Action::Settings(page) => {
                ws.update(cx, |ws, cx| ws.navigate(Route::Settings(page), cx))
            }
            // The window's own action: in the editor it's the primary side bar.
            Action::ToggleSidebar => window.dispatch_action(Box::new(crate::ToggleSidebar), cx),
            Action::ToggleTools => self.right_panel.update(cx, |p, cx| p.toggle(cx)),
            // The terminal's place depends on the mode (the dock under the chat, the editor's panel).
            Action::OpenTool(PanelTool::Terminal) => self.workspace.update(cx, |_, cx| {
                cx.emit(crate::workspace::WorkspaceEvent::OpenTool(
                    PanelTool::Terminal,
                ))
            }),
            Action::OpenTool(tool) => self
                .right_panel
                .update(cx, |p, cx| p.open_tool(tool, window, cx)),
            Action::Theme(choice) => {
                ws.update(cx, |ws, cx| {
                    ws.settings.appearance.theme = choice;
                    ws.save_settings(cx);
                });
                crate::set_theme(choice, window, cx);
            }
            Action::TrekTheme(id) => crate::themes::switch_to(&id, &ws, cx),
            Action::PluginCommand(plugin, command) => {
                crate::plugins::run_command(&plugin, &command, &ws, window, cx)
            }
            Action::PluginPage(plugin, page) => crate::plugins::open_page(&plugin, &page, &ws, cx),
            Action::PluginPanel(plugin, panel) => {
                crate::plugins::open_panel(&plugin, &panel, &ws, cx)
            }
            Action::PluginSwitch(plugin, on) => crate::plugins::set_on(&plugin, on, &ws, cx),
            Action::HandHolding(level) => ws.update(cx, |ws, cx| {
                let id = ws.focused_thread().map(str::to_string);
                if let Err(message) = ws.set_hand_holding(id.as_deref(), level, cx) {
                    cx.emit(WorkspaceEvent::Toast {
                        message: message.shown().into_owned(),
                        undo: None,
                    });
                }
            }),
            Action::Settle(id) => ws.update(cx, |ws, cx| ws.settle(&id, cx)),
            Action::Pin(id) => ws.update(cx, |ws, cx| ws.toggle_pin(&id, cx)),
            Action::Snooze(id) => ws.update(cx, |ws, cx| ws.snooze_until_morning(&id, 1, cx)),
            Action::MarkUnread(id) => ws.update(cx, |ws, cx| ws.mark_unread(&id, cx)),
            Action::Rename(id) => {
                if let Some(title) = ws.read(cx).thread(&id).map(|t| t.title.clone()) {
                    crate::thread_menu::open_rename_dialog(ws.clone(), id, title, window, cx);
                }
            }
            Action::Fork(id) => ws.update(cx, |ws, cx| {
                let scope = ws.focused_scope();
                _ = ws.fork_thread(&id, crate::workspace::ForkAt::End, &scope, cx)
            }),
            Action::OpenFile(path) => ws.update(cx, |ws, cx| ws.open_editor(path, None, cx)),
            Action::SwitchMode(mode) => ws.update(cx, |ws, cx| ws.set_mode(mode, cx)),
            Action::Editor(command) => {
                ws.update(cx, |_, cx| cx.emit(WorkspaceEvent::Editor(command)))
            }
            Action::Dispatch(command) => window.dispatch_action(
                match command {
                    IdeCommand::PrimaryBar => Box::new(crate::ToggleSidebar),
                    IdeCommand::AiBar => Box::new(crate::ToggleAiBar),
                    IdeCommand::Panel => Box::new(crate::ToggleRightPanel),
                    IdeCommand::NewChat => Box::new(crate::NewThread),
                },
                cx,
            ),
            Action::CheckForUpdates => ws.update(cx, |ws, cx| {
                ws.check_for_updates(true, cx);
                ws.navigate(Route::Settings(SettingsPage::Updates), cx);
            }),
            Action::SendFeedback => {
                crate::feedback::open(ws, window, cx);
            }
            Action::Window(command) => match command {
                WindowCommand::OpenInNewWindow => {
                    window.dispatch_action(Box::new(crate::OpenInNewWindow), cx)
                }
                WindowCommand::OpenBeside => {
                    window.dispatch_action(Box::new(crate::OpenBeside), cx)
                }
                WindowCommand::ClosePane => window.dispatch_action(Box::new(crate::CloseTab), cx),
                WindowCommand::Share => window.dispatch_action(Box::new(crate::ShareThread), cx),
                WindowCommand::CopyLink => {
                    window.dispatch_action(Box::new(crate::CopyThreadLink), cx)
                }
                WindowCommand::CopyMarkdown => {
                    window.dispatch_action(Box::new(crate::CopyThreadMarkdown), cx)
                }
                WindowCommand::CopyFolder => {
                    window.dispatch_action(Box::new(crate::CopyThreadFolder), cx)
                }
                WindowCommand::StopAgent => window.dispatch_action(Box::new(crate::Interrupt), cx),
                WindowCommand::TogglePlan => ws.update(cx, |ws, cx| {
                    let scope = ws.focused_scope();
                    let mut prefs = ws.prefs_in(&scope);
                    prefs.plan = !prefs.plan;
                    ws.set_prefs_in(&scope, prefs, cx);
                }),
                WindowCommand::NextNeedsYou => {
                    window.dispatch_action(Box::new(crate::NextNeedsYou), cx)
                }
                WindowCommand::BackToLastPrompt => {
                    window.dispatch_action(Box::new(crate::BackToLastPrompt), cx)
                }
                WindowCommand::Minimize => window.minimize_window(),
                WindowCommand::Quit => window.dispatch_action(Box::new(crate::Quit), cx),
                WindowCommand::ZoomIn => window.dispatch_action(Box::new(crate::ZoomIn), cx),
                WindowCommand::ZoomOut => window.dispatch_action(Box::new(crate::ZoomOut), cx),
                WindowCommand::ResetZoom => window.dispatch_action(Box::new(crate::ResetZoom), cx),
            },
        }
    }

    /// Row `ix` of `of`.
    fn row(&self, ix: usize, of: usize, e: Entry, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let selected = ix == self.selected;
        let called = e.called();
        let glyph = match e.glyph {
            Glyph::Agent(a) => ui::agent_logo(&a, px(14.), cx),
            Glyph::Project(name, look) => ui::project_badge(&name, &look, cx),
            Glyph::Icon(i) => i
                .size(px(14.))
                .text_color(ui::muted_in(selected, cx))
                .into_any_element(),
        };
        // Matched words in full colour against a quieter rest, so they read at a glance.
        let label = div()
            .min_w_0()
            .truncate()
            .when(!e.label_ranges.is_empty(), |el| {
                el.text_color(theme.foreground.opacity(0.72))
            })
            .child(ui::match_text(&e.label, &e.label_ranges, cx));
        let age_in_text = e.snippet.is_some();
        let text = match e.snippet {
            Some((snippet, ranges)) => v_flex()
                .flex_1()
                .min_w_0()
                .py(px(6.))
                .gap(px(2.))
                .child(label)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(px(text::LABEL))
                        .text_color(ui::muted_in(selected, cx))
                        .child(ui::match_text(&snippet, &ranges, cx)),
                )
                .into_any_element(),
            None => h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(8.))
                .child(label)
                .when_some(e.age.clone(), |el, age| {
                    el.child(
                        div()
                            .flex_none()
                            .text_size(px(text::LABEL))
                            .text_color(ui::muted_in(selected, cx))
                            .child(age),
                    )
                })
                .into_any_element(),
        };
        // The project on the right, as the sidebar marks it, and the worktree branch it runs on.
        let project = e.project.map(|(name, look, branch)| {
            h_flex()
                .flex_none()
                .max_w(px(200.))
                .gap(px(6.))
                .text_size(px(text::LABEL))
                .text_color(ui::muted_in(selected, cx))
                .child(ui::project_badge(&name, &look, cx))
                .child(div().min_w_0().truncate().child(name))
                .when_some(branch, |el, b| {
                    el.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(ui::muted_in(selected, cx))
                            .child(format!("· {b}")),
                    )
                })
        });

        h_flex()
            .id(("palette-row", ix))
            .test_support()
            .row_beside_field(called, ix, of, selected && self.stepped)
            .relative()
            .flex_shrink_0()
            .mx(px(4.))
            .px(px(8.))
            .min_h(px(32.))
            .gap(px(8.))
            .rounded(px(crate::fluent::control(radius::BUTTON)))
            .text_size(px(text::BODY))
            .cursor_pointer()
            .when(selected, |el| el.bg(crate::ui::chosen_place(cx)))
            .children(crate::fluent::selection_bar(selected, cx))
            .child(
                div()
                    .flex_none()
                    .w(px(20.))
                    .flex()
                    .justify_center()
                    .child(glyph),
            )
            .child(text)
            .when_some(e.hint, |el, h| {
                el.child(
                    div()
                        .flex_none()
                        .max_w(px(200.))
                        .truncate()
                        .text_size(px(text::LABEL))
                        .text_color(ui::muted_in(selected, cx))
                        .child(h),
                )
            })
            .children(project)
            // A message match has its excerpt under the title: the age sits on the right.
            .when_some(e.age.filter(|_| age_in_text), |el, age| {
                el.child(
                    div()
                        .flex_none()
                        .text_size(px(text::LABEL))
                        .text_color(ui::muted_in(selected, cx))
                        .child(age),
                )
            })
            .when_some(e.jump, |el, n| {
                el.child(keycap(keys::label(&format!("secondary-{n}")), cx))
            })
            .when(e.checked, |el| {
                el.child(
                    Icon::new(IconName::Check)
                        .size(px(14.))
                        .text_color(theme.muted_foreground),
                )
            })
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                if this.selected != ix {
                    this.selected = ix;
                    this.stepped = false;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| this.confirm(ix, window, cx)))
            .into_any_element()
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Dismissed, it stays (inert: clicks go to what's under it) while it fades and lifts away.
        let Some(t) = self.presence.sample(crate::motion::now(cx), window) else {
            return div().into_any_element();
        };
        let leaving = !self.open;
        let theme = cx.theme().clone();
        let entries = self.entries(cx);
        // The entries were built while the desktop's look was still out: redraw when it lands.
        if !self.desktop_check && crate::screenclip::desktop::looking() {
            self.desktop_check = true;
            crate::screenclip::desktop::refresh_when_known(cx);
        }
        self.selected = self.selected.min(entries.len().saturating_sub(1));
        let searching = !self.query.trim().is_empty();
        let pending = self.pending();
        let mut list = v_flex()
            .id("palette-list")
            .role(Role::ListBox)
            .aria_label(t!("palette-results"))
            .max_h(px(400.))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pb(px(4.));
        let mut group = None;
        let empty = entries.is_empty();
        let of = entries.len();
        let jump = entries.iter().any(|e| e.jump.is_some());
        for (ix, e) in entries.into_iter().enumerate() {
            if group != Some(e.group) {
                group = Some(e.group);
                list = list.child(
                    div()
                        .flex_shrink_0()
                        .px(px(12.))
                        .pt(px(12.))
                        .pb(px(4.))
                        .text_size(px(text::LABEL))
                        .font_medium()
                        .text_color(theme.muted_foreground)
                        .child(e.group.label(searching)),
                );
            }
            list = list.child(self.row(ix, of, e, cx));
        }
        if empty {
            list = list.child(
                div()
                    .px(px(12.))
                    .py(px(12.))
                    .text_size(px(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(if pending {
                        t!("palette-searching")
                    } else {
                        t!("palette-empty")
                    }),
            );
        }
        let overlay =
            div()
                .id("palette-overlay")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .when(!leaving, |el| el.occlude())
                .bg(theme.overlay.opacity(t))
                .flex()
                .justify_center()
                .items_start()
                .pt(px(76.)) // scale: ok, how far down the window it opens
                .child(
                    ui::menu_surface(cx)
                        .id("palette")
                        .test_support()
                        .when(t < 1., |el| el.opacity(t).mt(px(-8. * (1. - t)))) // scale: ok, eased into place
                        .w(px(WIDTH))
                        .max_w(relative(0.9))
                        .p_0()
                        .overflow_hidden()
                        .key_context("CommandPalette")
                        // The field binds these keys for itself; take them first.
                        .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                            this.move_selection(-1, cx);
                            cx.stop_propagation();
                        }))
                        .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                            this.move_selection(1, cx);
                            cx.stop_propagation();
                        }))
                        .capture_action(cx.listener(|this, _: &Enter, window, cx| {
                            cx.stop_propagation();
                            // Rows on screen may answer the text as it was a keystroke ago.
                            if this.pending() {
                                this.confirm_when_ready = true;
                            } else {
                                this.confirm(this.selected, window, cx);
                            }
                        }))
                        .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                            cx.stop_propagation();
                            this.dismiss(window, cx);
                        }))
                        // ⌘1–⌘9: the recent thread with that number.
                        .capture_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                            let m = ev.keystroke.modifiers;
                            // ⌘ (Ctrl on Windows) alone: with the other of the two held it's not this key.
                            if !m.secondary()
                                || (m.platform && m.control)
                                || m.alt
                                || m.shift
                                || m.function
                            {
                                return;
                            }
                            let Some(n) = ev
                                .keystroke
                                .key
                                .parse::<usize>()
                                .ok()
                                .filter(|n| (1..=9).contains(n))
                            else {
                                return;
                            };
                            if this.jump(n, window, cx) {
                                cx.stop_propagation();
                            }
                        }))
                        .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, window, cx| {
                            this.dismiss(window, cx)
                        }))
                        .child(
                            h_flex()
                                .h(px(44.))
                                .px(px(8.))
                                .border_b_1()
                                .border_color(theme.foreground.opacity(0.07))
                                .child(
                                    Input::new(&self.input).appearance(false).prefix(
                                        Icon::new(IconName::Search)
                                            .size(px(15.))
                                            .text_color(theme.muted_foreground),
                                    ),
                                ),
                        )
                        .child(list)
                        .child(
                            h_flex()
                                .id("palette-footer")
                                .test_support()
                                .px(px(12.))
                                .h(px(34.))
                                .gap(px(12.))
                                .justify_end()
                                .border_t_1()
                                .border_color(theme.foreground.opacity(0.07))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .children(footer_keys(jump).into_iter().map(|(key, what)| {
                                    h_flex().gap(px(6.)).child(keycap(key, cx)).child(what)
                                })),
                        ),
                );
        if leaving {
            crate::motion::inert(overlay).into_any_element()
        } else {
            overlay.into_any_element()
        }
    }
}

/// What a Settings page is found by: its name and description in the language shown, and in
/// English.
fn settings_search(page: SettingsPage) -> String {
    format!(
        "{} {} {} {}",
        trek_i18n::english_text("settings-title"),
        page.label(),
        crate::settings_view::page_blurb(page),
        crate::settings_view::page_blurb_in_english(page)
    )
}

#[cfg(test)]
mod tests {
    use super::{
        COMMANDS as CAP, Group, MESSAGE_HITS, TITLE_HITS, age, commands_named, footer_keys,
        path_tail, rank, score, scroll_target, thread_hits,
    };
    use trek_core::store::SearchHit;

    fn ranked(query: &str, labels: &[(&str, &str)]) -> Vec<String> {
        rank(
            query,
            labels
                .iter()
                .map(|(l, k)| (l.to_string(), l.to_string(), k.to_string()))
                .collect(),
        )
    }

    const COMMANDS: &[(&str, &str)] = &[
        ("New thread", "create start chat"),
        ("Open folder…", "project add"),
        ("Toggle tools panel", "right panel"),
        ("Open Terminal", "tools panel"),
        ("Open Git", "tools panel"),
        ("Theme: Night", "appearance dark light"),
        ("Settings: General", ""),
        (
            "Settings: Appearance",
            "Theme, text size, background art and motion.",
        ),
        ("Settings: Agents & Subscriptions", ""),
        ("Check for updates", "update version"),
    ];

    #[test]
    fn prefixes_beat_word_starts_beat_substrings_beat_keywords() {
        // Equally good matches keep the order they were offered in.
        assert_eq!(
            ranked("open", COMMANDS),
            ["Open folder…", "Open Terminal", "Open Git"]
        );
        // "theme" starts a label, then shows up only in keywords.
        assert_eq!(
            ranked("theme", COMMANDS),
            ["Theme: Night", "Settings: Appearance"]
        );
        assert_eq!(
            ranked("appear", COMMANDS),
            ["Settings: Appearance", "Theme: Night"]
        );
        // Every word must start some word, in any order.
        assert_eq!(ranked("term op", COMMANDS), ["Open Terminal"]);
        assert_eq!(ranked("pdate", COMMANDS), ["Check for updates"]);
    }

    #[test]
    fn letters_in_order_are_a_last_resort() {
        assert_eq!(ranked("chkupd", COMMANDS), ["Check for updates"]);
        assert!(ranked("zzz", COMMANDS).is_empty());
        // Short queries don't reach into keywords or scattered letters.
        assert!(score("sg", "Settings: General", "").is_none());
        assert!(score("pa", "Settings: General", "panel").is_none());
        assert!(score("pan", "Settings: General", "panel").is_some());
    }

    #[test]
    fn an_empty_query_keeps_everything_in_order() {
        assert_eq!(ranked("", COMMANDS).len(), COMMANDS.len());
        assert_eq!(ranked("  ", COMMANDS)[0], "New thread");
    }

    #[test]
    fn whole_labels_and_words_break_ties_then_the_original_order() {
        assert_eq!(
            ranked("git", &[("Gitlab", ""), ("Git settings", ""), ("Git", "")]),
            ["Git", "Git settings", "Gitlab"]
        );
        assert_eq!(
            ranked("term", &[("Open Terminals", ""), ("Open Term", "")]),
            ["Open Term", "Open Terminals"]
        );
        assert_eq!(ranked("x", &[("Xb", ""), ("Xa", "")]), ["Xb", "Xa"]);
    }

    /// Shown in German, a page is still found by its English name and description.
    #[test]
    fn a_settings_page_is_found_in_either_language() {
        trek_i18n::test::preview(true);
        trek_i18n::set(trek_i18n::by_code("de").unwrap());
        let page = super::SettingsPage::Appearance;
        let label = trek_i18n::t!("settings-palette-page", page = page.title());
        assert_eq!(label, "Einstellungen: Darstellung");
        let search = super::settings_search(page);
        for query in ["darstellung", "appearance", "settings", "theme"] {
            assert!(score(query, &label, &search).is_some(), "{query}");
        }
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
    }

    #[test]
    fn settings_lists_every_page_in_page_order() {
        let labels: Vec<String> = crate::settings_view::all_pages()
            .map(|p| format!("Settings: {}", p.label()))
            .collect();
        let offered: Vec<(&str, &str)> = labels
            .iter()
            .map(|l| (l.as_str(), ""))
            .chain(COMMANDS.iter().copied())
            .collect();
        let found = ranked("settings", &offered);
        assert!(labels.len() <= CAP, "{} pages, {CAP} rows", labels.len());
        assert_eq!(found[..labels.len()], labels[..]);
    }

    #[test]
    fn a_commands_name_puts_the_commands_first() {
        let named = |query| {
            commands_named(
                query,
                COMMANDS
                    .iter()
                    .filter_map(|(label, words)| score(query, label, words))
                    .max(),
            )
        };
        assert!(named("theme"));
        assert!(named("term"), "a word of the label");
        assert!(!named("parser"));
        // Only in keywords, or a letter: threads keep the top.
        assert!(!named("dark"));
        assert!(!named("t"));
    }

    #[test]
    fn folder_hints_keep_their_last_folders() {
        // A long path starts with its ellipsis, then a separator: "…/repositories", never
        // "/…repositories".
        let cut = path_tail("/Users/someone/Developer/clones/repositories", 30);
        assert_eq!(cut, "…/clones/repositories");
        assert!(!cut.starts_with("/…"));
        assert_eq!(path_tail("~/Code/trek", 30), "~/Code/trek");
        assert_eq!(
            path_tail("~/Documents/Documents - Alex's MacBook Air/Direct", 30),
            "…/Direct"
        );
        assert_eq!(
            path_tail("~/Documents/Projects/Clients/acme/web", 30),
            "…/Projects/Clients/acme/web"
        );
        assert_eq!(
            path_tail("~/a/an-uncommonly-long-project-folder-name", 30),
            "…/an-uncommonly-long-project-folder-name"
        );
        // A Windows path is cut at its own separator, and keeps it.
        assert_eq!(path_tail("~\\Code\\trek", 30), "~\\Code\\trek");
        assert_eq!(
            path_tail("~\\Documents\\Projects\\Clients\\acme\\web", 30),
            "…\\Projects\\Clients\\acme\\web"
        );
        assert_eq!(
            path_tail("C:\\Users\\me\\OneDrive\\Documents\\FC 24 LE v24.1.1.0", 30),
            "…\\FC 24 LE v24.1.1.0"
        );
    }

    #[test]
    fn keyboard_moves_scroll_rows_and_group_labels_into_view() {
        use Group::*;
        let groups = [Threads, Threads, Projects, Commands, Commands];
        // Children: [Threads label, t0, t1, Projects label, p0, Commands label, c0, c1].
        let up: Vec<usize> = (0..groups.len())
            .map(|i| scroll_target(&groups, i, true).unwrap())
            .collect();
        assert_eq!(up, [0, 2, 3, 5, 7]);
        // Going down, a group's first row is the target, not the label above it (the top row
        // still brings the list's first label).
        let down: Vec<usize> = (0..groups.len())
            .map(|i| scroll_target(&groups, i, false).unwrap())
            .collect();
        assert_eq!(down, [0, 2, 4, 6, 7]);
        assert_eq!(scroll_target(&groups, 5, false), None);
        assert_eq!(scroll_target(&[], 0, true), None);
    }

    #[test]
    fn ages_read_as_minutes_hours_yesterday_days_then_a_date() {
        use chrono::TimeZone as _;
        // Noon, local time: hours ago are still today.
        let noon = chrono::Local
            .with_ymd_and_hms(2026, 10, 8, 12, 0, 0)
            .unwrap()
            .timestamp_millis();
        let ago = |minutes: i64| age(noon - minutes * 60_000, noon);
        assert_eq!(ago(0), "now");
        assert_eq!(ago(3), "3m");
        assert_eq!(ago(59), "59m");
        assert_eq!(ago(2 * 60), "2h");
        assert_eq!(ago(11 * 60 + 59), "11h");
        // Yesterday evening, then the days before.
        assert_eq!(ago(16 * 60), "Yesterday");
        assert_eq!(ago(3 * 24 * 60), "3d");
        assert_eq!(ago(10 * 24 * 60), "Sep 28");
        // Just after midnight, an hour ago is an hour ago.
        let late = chrono::Local
            .with_ymd_and_hms(2026, 10, 8, 0, 30, 0)
            .unwrap()
            .timestamp_millis();
        assert_eq!(age(late - 3_600_000, late), "1h");
        assert_eq!(age(late - 10 * 3_600_000, late), "Yesterday");
    }

    #[test]
    fn the_footer_names_the_keys_and_jumping_only_with_recents() {
        use crate::keys;
        let on_a_mac = |jump| keys::with_mac(true, || footer_keys(jump));
        assert_eq!(
            on_a_mac(true),
            [
                ("↑↓".to_string(), "Navigate".to_string()),
                ("↵".to_string(), "Open".to_string()),
                ("⌘1–9".to_string(), "Jump".to_string()),
                ("Esc".to_string(), "Close".to_string())
            ]
        );
        assert!(!on_a_mac(false).iter().any(|(k, _)| k == "⌘1–9"));
        let on_windows = keys::with_mac(false, || footer_keys(true));
        assert_eq!(
            on_windows
                .iter()
                .map(|(k, _)| k.as_str())
                .collect::<Vec<_>>(),
            ["↑↓", "Enter", "Ctrl+1–9", "Esc"]
        );
    }

    #[test]
    fn message_matches_fill_in_after_titles_from_other_threads() {
        let hit = |thread: usize, position: Option<usize>| SearchHit {
            thread_id: format!("t{thread}"),
            title: format!("Thread {thread}"),
            position,
            item_id: None,
            snippet: String::new(),
            ranges: vec![],
        };
        // What Store::search returns: titles first, then the best message per thread.
        let hits: Vec<SearchHit> = (0..TITLE_HITS + 2)
            .map(|t| hit(t, None))
            .chain((0..TITLE_HITS + MESSAGE_HITS).map(|t| hit(t, Some(t))))
            .collect();
        let rows: Vec<(String, Option<usize>)> = thread_hits(&hits)
            .into_iter()
            .map(|h| (h.thread_id.clone(), h.position))
            .collect();
        let titles: Vec<_> = (0..TITLE_HITS).map(|t| (format!("t{t}"), None)).collect();
        // Threads past the title cap still show up by their message; listed ones don't twice.
        let messages: Vec<_> = (TITLE_HITS..TITLE_HITS + MESSAGE_HITS)
            .map(|t| (format!("t{t}"), Some(t)))
            .collect();
        assert_eq!(rows, [titles, messages].concat());
    }
}
