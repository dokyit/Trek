//! The title bar's hub: one quiet button (two dots, two lines) whose card says, for the thread or
//! draft on screen, where it works and what it has to hand. Top to bottom, each section only when
//! it has something to say:
//!
//! - **Where**: the machine and the project (its settings behind "⋯"); Open in the file manager
//!   (the caret lists the terminal and editors), and Run the project's actions.
//! - **Git**: the branch (switch it here), the thread's pull request, Pull / Push / Fetch with how
//!   far the branch is behind and ahead, and what's changed (it opens Source control).
//! - **This thread**: how full the context window is (it opens the context card), the plan's
//!   nearest limit, and the thread's sub-agents.
//! - **Sources**: what the thread used, newest first: images attached, files mentioned, read or
//!   edited, pages fetched.
//! - **Lineage**: threads this one came from or started, and agents it was handed between.
//!
//! The card is drawn as the composer's menus are (`composer::look`): a floating card with a
//! hairline and a soft shadow, 28 px rows. Menus a row has (the caret of a split row, the branch
//! list) unfold inside the card, so a click in them never lands outside it.

use crate::assets::Lucide;
use crate::composer::look;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use crate::workspace::team::Others;
use crate::workspace::{
    GitInfo, LineageRow, PanelTool, Route, Scope, TaskState, Workspace, WorkspaceEvent,
};
use gpui_kit::base::PopoverState;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, Icon, Selectable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use trek_agents::UsageLimit;
use trek_core::AgentId;
use trek_core::settings::ProjectAction;
use trek_core::store::{Item, Thread};
use trek_core::worktree::Worktree;
use trek_i18n::t;

/// The card's width.
const WIDTH: f32 = 300.;
/// What the card leaves of the window's height: past that it scrolls.
const MARGIN: f32 = 80.;
/// Sources listed before "View all".
const SOURCES: usize = 3;
/// A row's icon.
const ICON: f32 = 14.;

/// The hub's button and its card, for `scope` (the main window, or a thread's own window).
pub fn button(ws: Entity<Workspace>, scope: Scope) -> Hub {
    Hub { ws, scope }
}

/// Whether `scope` has anything for the hub: a thread, or a draft (and the main window's editor
/// route, which has a folder to open and actions to run, as the title bar always offered). Not
/// before there's an agent to work anywhere: the new-thread screen is about setting one up.
pub fn shown(ws: &Workspace, scope: &Scope) -> bool {
    subject(ws, scope).is_some() && !ws.no_agent_yet(scope)
}

#[derive(IntoElement)]
pub struct Hub {
    ws: Entity<Workspace>,
    scope: Scope,
}

/// What's unfolded in the open card (folded again each time it opens), and git work under way.
#[derive(Default)]
struct Ui {
    open_in: bool,
    run: bool,
    branch: bool,
    pull: bool,
    agents: bool,
    sources: bool,
    busy: Option<GitOp>,
}

impl RenderOnce for Hub {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ui = window.use_keyed_state("hub-ui", cx, |_, _| Ui::default());
        // Ask for the computer's name now, so the card has it by the time it opens.
        let _ = this_computer();
        let max_h = window.viewport_size().height - px(MARGIN);
        let (ws, scope) = (self.ws, self.scope);
        let (on_open_ui, on_open_ws, on_open_scope) = (ui.clone(), ws.clone(), scope.clone());
        Popover::new("hub-popover")
            // Under the button, its right edge on the button's.
            .anchor(Anchor::TopRight)
            .offset(px(6.))
            .appearance(false)
            .on_open_change(move |open: &bool, _, cx: &mut App| {
                // It opens over the tools panel, where a Browser page would cover it.
                if on_open_scope == Scope::Main {
                    on_open_ws.update(cx, |ws, cx| ws.set_overlay_open(*open, cx));
                }
                if !*open {
                    return;
                }
                on_open_ui.update(cx, |u, cx| {
                    let busy = u.busy;
                    *u = Ui {
                        busy,
                        ..Ui::default()
                    };
                    cx.notify();
                });
                // The plan's limits as the agent last left them on disk, as the context card reads
                // them: the Usage row has them without asking the agent anything.
                let agent = on_open_ws
                    .read(cx)
                    .thread_in(&on_open_scope)
                    .map(|t| t.agent.clone());
                if let Some(agent) = agent {
                    on_open_ws.update(cx, |ws, cx| ws.read_usage_for(agent, cx));
                }
            })
            .trigger(
                Button::new("hub")
                    .ghost()
                    .small()
                    .icon(Icon::empty().path("icons/hub.svg"))
                    .tooltip(t!("hub-title")),
            )
            .content(move |_, window, cx| {
                let pop = cx.entity();
                card(&ws, &scope, &ui, Closer::Popover(pop), max_h, window, cx)
            })
    }
}

/// The main window's hub button: shows and hides the pinned column (`column`), which stays until
/// it's clicked again (`settings.layout.hub_open`, on to begin with). Where the window has no
/// room for the column (the tools panel is open, or it's narrow) there is nothing to show or
/// hide: the button opens the card over the window instead, as a thread's own window does.
pub fn toggle(ws: Entity<Workspace>, scope: Scope, open: bool, room: bool) -> AnyElement {
    if !room {
        return button(ws, scope).into_any_element();
    }
    Button::new("hub")
        .ghost()
        .small()
        .selected(open)
        .icon(Icon::empty().path("icons/hub.svg"))
        .tooltip(if open { t!("hub-hide") } else { t!("hub-show") })
        .on_click(move |_, _, cx| {
            ws.update(cx, |ws, cx| {
                ws.settings.layout.hub_open = !ws.settings.layout.hub_open;
                ws.save_settings(cx);
                cx.notify();
            })
        })
        .into_any_element()
}

/// The hub pinned at the main window's right edge, under the tabs, for `scope`: the card's
/// sections in a column of their own beside the transcript (which keeps its room, never covered).
pub fn column(
    ws: Entity<Workspace>,
    scope: Scope,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let ui = window.use_keyed_state("hub-column-ui", cx, |_, _| Ui::default());
    let _ = this_computer();
    // The Usage row shows the limits Trek already has (the sidebar's usage pill keeps them
    // fresh); pinned open all the time, the column doesn't ask the agent's CLI on its own.
    // Under the title bar and the tabs; past that the card scrolls.
    let max_h = window.viewport_size().height - px(110.);
    div()
        .id("hub-column")
        .test_support()
        .flex_none()
        .h_full()
        .pt(px(8.))
        .pr(px(12.))
        .pl(px(4.))
        .child(card(
            &ws,
            &scope,
            &ui,
            Closer::Pinned(ui.clone()),
            max_h,
            window,
            cx,
        ))
        .into_any_element()
}

// ---------- what the card shows ----------

/// What the hub is about: the thread on screen, or the folder a draft (or the editor) is in.
struct Subject {
    thread: Option<Thread>,
    /// Where Open opens: the thread's folder (its worktree's, for one in a worktree), the draft's
    /// project.
    folder: Option<PathBuf>,
}

fn subject(ws: &Workspace, scope: &Scope) -> Option<Subject> {
    let of_thread = |id: &str| {
        ws.thread(id).map(|t| Subject {
            thread: Some(t.clone()),
            folder: t.cwd.clone(),
        })
    };
    match scope {
        Scope::Main => match &ws.route {
            // In a split the left pane's, whichever pane the route is on.
            Route::Thread(_) => ws.thread_id_in(scope).and_then(of_thread),
            Route::Draft { project } => Some(Subject {
                thread: None,
                folder: project.clone(),
            }),
            Route::Editor { path } => Some(Subject {
                thread: None,
                folder: path.parent().map(trek_core::store::project_root),
            }),
            _ => None,
        },
        Scope::Thread(id) => of_thread(id),
        Scope::Beside => ws.thread_id_in(scope).and_then(of_thread),
        Scope::Ide | Scope::Side | Scope::Design => None,
    }
}

/// How the thread used a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Attached,
    Mentioned,
    Edited,
    Read,
}

impl Use {
    fn label(self) -> String {
        match self {
            Use::Attached => t!("hub-source-attached"),
            Use::Mentioned => t!("hub-source-mentioned"),
            Use::Edited => t!("hub-source-edited"),
            Use::Read => t!("hub-source-read"),
        }
    }
}

/// Something the thread used.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    /// A file: attached, mentioned, read or edited (`verb` says which, last first).
    File { path: PathBuf, verb: Use },
    /// A file on the machine the thread runs on, by its path there: never looked for on this
    /// disk, where something else may be at it.
    There { path: String, verb: Use },
    /// The `number`th picture of a message, on the machine.
    Picture {
        there: crate::there::There,
        number: String,
    },
    /// A page the agent fetched.
    Link { url: String },
}

impl Source {
    fn key(&self) -> String {
        match self {
            Source::File { path, .. } => path.display().to_string(),
            // Apart from a file here at the same path.
            Source::There { path, .. } => format!("there {path}"),
            Source::Picture { there, number } => format!("{} {number}", there.item),
            Source::Link { url } => url.clone(),
        }
    }
}

/// A thread related to this one, or a hand-over between agents in it.
struct Lineage {
    label: String,
    title: String,
    /// The thread it opens, when it's still in Trek.
    open: Option<String>,
    state: Option<String>,
}

/// One section's worth of data each; `None` where there's nothing to show.
struct Model {
    machine: String,
    remote: bool,
    project: Option<String>,
    project_id: Option<String>,
    folder: Option<PathBuf>,
    run_dir: Option<PathBuf>,
    actions: Vec<ProjectAction>,
    git_cwd: Option<PathBuf>,
    git: Option<GitInfo>,
    worktree: Option<Worktree>,
    switch_blocked: Option<String>,
    pr: Option<crate::pr_card::Card>,
    changes: Option<String>,
    context: Option<(u64, u64)>,
    usage: Option<(AgentId, UsageLimit)>,
    agents: Vec<HubAgent>,
    sources: Rc<[Source]>,
    lineage: Vec<Lineage>,
    /// Who else is on the thread's job, where that's more than its own sub-agents.
    team: Option<Others>,
    thread: Option<String>,
}

/// One of the thread's sub-agents, as the hub lists it.
#[derive(Clone, PartialEq)]
struct HubAgent {
    /// Its thread, for one Trek runs (it opens there).
    thread: Option<String>,
    /// Its row in the thread (it opens there, for the agent's own).
    row: String,
    title: String,
    state: TaskState,
}

fn model(ws: &Workspace, scope: &Scope, cx: &App) -> Option<Model> {
    let Subject { thread, folder } = subject(ws, scope)?;
    let chat = folder.as_deref().is_some_and(trek_core::paths::is_chat_dir);
    // A thread knows its project (a worktree's folder isn't the project's).
    let root = thread.as_ref().and_then(|t| ws.project_dir(t)).or_else(|| {
        folder
            .as_deref()
            .filter(|_| !chat)
            .map(trek_core::store::project_root)
    });
    let entry = root
        .as_ref()
        .and_then(|r| ws.projects.iter().find(|p| &p.path == r));
    let project = entry.map(|p| p.name.clone()).or_else(|| {
        root.as_ref()
            .and_then(|r| r.file_name())
            .map(|n| n.to_string_lossy().to_string())
    });
    let worktree = thread.as_ref().and_then(|t| t.worktree.clone());
    // A study session works in the study folder, which is no project: no actions to run there
    // and no Git to show (the folder is a repository only so turns can be rewound).
    let study = ws.is_study_session_in(scope);
    // A worktree thread's actions run on its own copy of the code, where its changes are.
    let run_dir = worktree
        .as_ref()
        .filter(|w| !crate::system::lately::worktree_missing(w, cx))
        .map(|w| w.path.clone())
        .or_else(|| root.clone())
        .filter(|_| !study);
    let actions = root
        .as_ref()
        .map(|r| ws.project_prefs(r).actions)
        .unwrap_or_default();
    let remote_on = ws.on_machine_in(scope).filter(|_| {
        thread
            .as_ref()
            .is_some_and(|t| crate::machines::is_remote(&t.id))
    });
    let remote = remote_on.is_some();
    let machine = remote_on.unwrap_or_else(this_computer);
    let git_cwd = ws.cwd_in(scope).filter(|_| !remote && !chat && !study);
    let git = git_cwd
        .as_ref()
        .and_then(|c| ws.git_info.get(c))
        .filter(|g| g.is_repo)
        .cloned();
    let switch_blocked =
        (git_cwd.as_deref().and_then(|c| ws.switch_blocked(c))).map(|why| why.shown().into_owned());
    let live = thread.as_ref().and_then(|t| ws.live.get(&t.id));
    let pr = live
        .and_then(crate::pr_card::latest_pull_request)
        .filter(|_| !study);
    // The thread's own lines when it has them; else what the working tree has changed.
    let changes = match &thread {
        _ if study => None,
        Some(t) if t.additions > 0 || t.deletions > 0 => {
            Some(format!("+{} −{}", t.additions, t.deletions))
        }
        _ => git
            .as_ref()
            .filter(|g| g.changed > 0)
            .map(|g| t!("composer-branch-changed", changed = g.changed)),
    };
    let context = live.and_then(|l| l.context);
    let usage = thread
        .as_ref()
        .and_then(|t| ws.usage_focus_on(t.agent.clone(), t.model.clone(), t.account.as_deref()));
    // Trek's, each by its thread; then its agent's own, each by its latest run (one woken again
    // is one sub-agent, on the row it works on now).
    let agents = thread
        .as_ref()
        .map(|t| {
            // On another machine: its sub-agents' rows as the machine reads them, in order.
            if let Some((host, _)) = crate::machines::split_id(&t.id)
                && crate::machines::is_remote(&t.id)
            {
                let rows: Vec<&Item> = live.map(|l| l.items.iter().collect()).unwrap_or_default();
                return rows
                    .into_iter()
                    .filter_map(|i| match i {
                        Item::Tool { id, .. } => Some((id, live?.machine_subs.get(id)?)),
                        _ => None,
                    })
                    .filter(|(_, s)| s.continued.is_none())
                    .map(|(row, s)| HubAgent {
                        thread: s
                            .thread_id
                            .as_deref()
                            .map(|c| crate::machines::local_id(host, c)),
                        row: row.clone(),
                        title: s.label.clone(),
                        state: match s.state {
                            trek_remote::SubAgentState::Running => TaskState::Running,
                            trek_remote::SubAgentState::NeedsYou => TaskState::NeedsYou,
                            trek_remote::SubAgentState::Done => TaskState::Done,
                            trek_remote::SubAgentState::Failed => TaskState::Failed,
                            trek_remote::SubAgentState::Stopped => TaskState::Cancelled,
                        },
                    })
                    .collect();
            }
            let mut out: Vec<HubAgent> = ws
                .children(&t.id)
                .into_iter()
                .map(|c| HubAgent {
                    thread: Some(c.id.clone()),
                    row: trek_core::orchestrate::task_row(&c.id),
                    title: c.title.clone(),
                    state: ws.task_state(&c.id),
                })
                .collect();
            out.extend(live.into_iter().flat_map(|l| {
                l.tasks
                    .iter()
                    .filter(|k| k.resumed_by.is_none())
                    .map(|k| HubAgent {
                        thread: None,
                        row: k.id.clone(),
                        title: k.description.clone(),
                        state: k.state(),
                    })
            }));
            out
        })
        .unwrap_or_default();
    let sources = match (&thread, live) {
        (Some(t), Some(l)) => sources_kept(t, l),
        _ => Rc::from([]),
    };
    let team = (thread.as_ref())
        .and_then(|t| ws.team_count(&t.id))
        .filter(|o| !(o.ids.iter()).all(|id| agents.iter().any(|a| a.thread.as_ref() == Some(id))));
    // One row for everyone on the job: nobody it counts is listed again.
    let on_job = |id: &str| team.as_ref().is_some_and(|o| o.ids.iter().any(|o| o == id));
    let covered = |a: &HubAgent| a.thread.as_deref().is_some_and(on_job);
    let agents: Vec<HubAgent> = agents.into_iter().filter(|a| !covered(a)).collect();
    let lineage = thread
        .as_ref()
        .map(|t| {
            lineage(
                ws,
                t,
                live.map(|l| &l.items[..]).unwrap_or_default(),
                &on_job,
            )
        })
        .unwrap_or_default();
    Some(Model {
        machine,
        remote,
        project,
        project_id: entry.map(|p| p.id.clone()),
        folder,
        run_dir,
        actions,
        git_cwd,
        git,
        worktree,
        switch_blocked,
        pr,
        changes,
        context,
        usage,
        agents,
        sources,
        lineage,
        team,
        thread: thread.map(|t| t.id),
    })
}

/// This computer's name ("Jordan's MacBook Pro"), read once off the main thread; "This Mac"
/// until it's in.
fn this_computer() -> String {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};
    static NAME: OnceLock<String> = OnceLock::new();
    static ASKED: AtomicBool = AtomicBool::new(false);
    if let Some(name) = NAME.get() {
        return name.clone();
    }
    if !ASKED.swap(true, Ordering::Relaxed) {
        std::thread::spawn(|| {
            let _ = NAME.set(crate::machines::this_name());
        });
    }
    t!("machine-this-computer")
}

/// `sources` of `thread`, worked out once for each change to its items. The hub is drawn with the
/// window, so many times a second while anything in it moves (a working thread's clock, a key
/// typed, the wheel), and a day-long thread's sources are a walk through 8,000 items: done on every
/// frame, that walk was most of each frame's time, and typing and scrolling lagged behind it.
fn sources_kept(thread: &Thread, live: &crate::workspace::LiveThread) -> Rc<[Source]> {
    kept_sources(&thread.id, thread.cwd.as_deref(), live)
}

/// How many times the hub has worked a thread's sources out on this thread (the UI thread; a test's
/// own): a test holds frames that change nothing to none.
#[cfg(any(test, feature = "test-support"))]
pub fn sources_worked_out() -> usize {
    WORKED_OUT.with(std::cell::Cell::get)
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static WORKED_OUT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `sources_kept`, by the thread's id and folder.
fn kept_sources(
    thread: &str,
    cwd: Option<&Path>,
    live: &crate::workspace::LiveThread,
) -> Rc<[Source]> {
    /// The last few threads' (a split, a thread window): id, items' revision, folder, sources.
    type Kept = Vec<(String, u64, Option<PathBuf>, Rc<[Source]>)>;
    thread_local! {
        static KEPT: std::cell::RefCell<Kept> = const { std::cell::RefCell::new(Vec::new()) };
    }
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if let Some((.., s)) = kept
            .iter()
            .find(|(id, rev, c, _)| id == thread && *rev == live.revision && c.as_deref() == cwd)
        {
            return s.clone();
        }
        let s: Rc<[Source]> = match crate::machines::is_remote(thread) {
            true => sources_there(thread, live),
            false => sources(&live.items, cwd),
        }
        .into();
        kept.retain(|(id, ..)| id != thread);
        if kept.len() >= 4 {
            kept.remove(0);
        }
        kept.push((
            thread.to_string(),
            live.revision,
            cwd.map(Path::to_path_buf),
            s.clone(),
        ));
        s
    })
}

/// What the thread used, newest first, each once: images attached, files mentioned (`@path`),
/// read or edited, pages fetched. Relative paths are the thread's folder's.
fn sources(items: &[Item], cwd: Option<&Path>) -> Vec<Source> {
    #[cfg(any(test, feature = "test-support"))]
    WORKED_OUT.with(|n| n.set(n.get() + 1));
    let resolve = |p: &str| -> Option<PathBuf> {
        let p = p.trim();
        if p.is_empty() {
            return None;
        }
        let path = match p.strip_prefix("~/") {
            Some(rest) => trek_core::paths::home().join(rest),
            None if Path::new(p).is_absolute() => PathBuf::from(p),
            None => cwd?.join(p),
        };
        Some(path)
    };
    let mut out: Vec<Source> = vec![];
    // Each once: a thread can read hundreds of files thousands of times.
    let mut seen = std::collections::HashSet::new();
    let mut push = |s: Source| {
        if seen.insert(s.key()) {
            out.push(s);
        }
    };
    for item in items.iter().rev() {
        match item {
            Item::User {
                text,
                images,
                aside: false,
                ..
            } => {
                for image in images.iter().rev() {
                    push(Source::File {
                        path: PathBuf::from(image),
                        verb: Use::Attached,
                    });
                }
                for word in text.split_whitespace().rev() {
                    let Some(m) = word.strip_prefix('@') else {
                        continue;
                    };
                    let m = m.trim_end_matches([',', '.', ';', ':', ')', '!', '?']);
                    if !(m.contains('/') || m.contains('.')) {
                        continue;
                    }
                    if let Some(path) = resolve(m).filter(|p| p.exists()) {
                        push(Source::File {
                            path,
                            verb: Use::Mentioned,
                        });
                    }
                }
            }
            Item::Tool {
                title,
                detail,
                status,
                ..
            } if !status.fell_short() => {
                use crate::activity::{ToolKind, tool_kind};
                match tool_kind(title) {
                    kind @ (ToolKind::Read | ToolKind::Edit) => {
                        let verb = if kind == ToolKind::Edit {
                            Use::Edited
                        } else {
                            Use::Read
                        };
                        for p in detail.split(", ") {
                            if let Some(path) = resolve(p) {
                                push(Source::File { path, verb });
                            }
                        }
                    }
                    ToolKind::Fetch => {
                        if let Some(url) = fetched_page(detail) {
                            push(Source::Link { url });
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

/// `sources` of a thread on another machine: this computer's own files are those it sent, and the
/// rest are the machine's.
fn sources_there(thread: &str, live: &crate::workspace::LiveThread) -> Vec<Source> {
    use crate::activity::{ToolKind, tool_kind};
    use crate::machines::parts::Attached;
    #[cfg(any(test, feature = "test-support"))]
    WORKED_OUT.with(|n| n.set(n.get() + 1));
    let mut out: Vec<Source> = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut push = |s: Source| {
        if seen.insert(s.key()) {
            out.push(s);
        }
    };
    for (ix, item) in live.items.iter().enumerate().rev() {
        match item {
            Item::User { aside: false, .. } => {
                let Some(item) = live.items.id_at(ix) else {
                    continue;
                };
                let Some(message) = live.machine.messages.get(item) else {
                    continue;
                };
                for picture in message.pictures.iter().rev() {
                    push(match picture {
                        Attached::Here(path) => Source::File {
                            path: path.clone(),
                            verb: Use::Attached,
                        },
                        Attached::There(number) => Source::Picture {
                            there: crate::there::There {
                                thread: thread.to_string(),
                                item: item.to_string(),
                            },
                            number: number.clone(),
                        },
                    });
                }
                for path in message.files.iter().rev() {
                    push(Source::File {
                        path: path.clone(),
                        verb: Use::Mentioned,
                    });
                }
            }
            Item::Tool {
                title,
                detail,
                status,
                ..
            } if !status.fell_short() => match tool_kind(title) {
                kind @ (ToolKind::Read | ToolKind::Edit) => {
                    let verb = match kind {
                        ToolKind::Edit => Use::Edited,
                        _ => Use::Read,
                    };
                    for path in detail.split(", ").map(str::trim).filter(|p| !p.is_empty()) {
                        push(Source::There {
                            path: path.to_string(),
                            verb,
                        });
                    }
                }
                ToolKind::Fetch => {
                    if let Some(url) = fetched_page(detail) {
                        push(Source::Link { url });
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    out
}

/// The web page a fetch names.
fn fetched_page(detail: &str) -> Option<String> {
    detail
        .split_whitespace()
        .find(|w| w.starts_with("https://") || w.starts_with("http://"))
        .map(str::to_string)
}

/// Threads `t` came from or started, and the agents it was handed between, in that order. Those it
/// started that are `on_job` are the Team row's.
fn lineage(
    ws: &Workspace,
    t: &Thread,
    items: &[Item],
    on_job: &dyn Fn(&str) -> bool,
) -> Vec<Lineage> {
    let title_of = |id: &str| {
        ws.thread(id)
            .map(|t| t.title.clone())
            .unwrap_or_else(|| t!("hub-lineage-gone"))
    };
    let open = |id: &str| ws.thread(id).map(|_| id.to_string());
    let mut out = vec![];
    use trek_core::lineage::Link;
    if let Some(from) = &t.continued_from {
        out.push(Lineage {
            label: Link::ContinuedFrom.label().shown().into_owned(),
            title: title_of(from),
            open: open(from),
            state: None,
        });
    }
    if let Some(by) = &t.started_by
        && t.continued_from.as_ref() != Some(by)
    {
        out.push(Lineage {
            label: Link::StartedBy.label().shown().into_owned(),
            title: title_of(by),
            open: open(by),
            state: None,
        });
    }
    for item in items {
        if let Item::Handoff {
            from,
            to,
            from_name,
            to_name,
            ..
        } = item
        {
            let name = |key: &str, named: &Option<String>| {
                named
                    .clone()
                    .unwrap_or_else(|| AgentId::from_key(key).display_name())
            };
            out.push(Lineage {
                label: t!("hub-handed-over"),
                title: format!("{} → {}", name(from, from_name), name(to, to_name)),
                open: None,
                state: None,
            });
        }
    }
    for c in ws.started_threads(&t.id) {
        let link = if c.continued_from.as_deref() == Some(t.id.as_str()) {
            Link::ContinuedIn
        } else {
            Link::Started
        };
        if link == Link::Started && on_job(&c.id) {
            continue;
        }
        out.push(Lineage {
            label: link.label().shown().into_owned(),
            title: c.title.clone(),
            open: Some(c.id.clone()),
            state: Some(ws.thread_stands(&c.id).shown().into_owned()),
        });
    }
    out
}

// ---------- git ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GitOp {
    Pull,
    Push,
    Fetch,
}

impl GitOp {
    /// Git's own name for it.
    fn label(self) -> &'static str {
        match self {
            GitOp::Pull => "Pull",
            GitOp::Push => "Push",
            GitOp::Fetch => "Fetch",
        }
    }

    /// Off the main thread. A pull only fast-forwards: one that would merge says so instead.
    fn run(self, cwd: &Path, wt: Option<&Worktree>) -> Result<(), String> {
        use crate::panels::git::{git, git_read};
        let run = |args: &[&str]| git(cwd, args).map(|_| ());
        match self {
            GitOp::Pull => run(&["pull", "--ff-only"]),
            GitOp::Fetch => run(&["fetch", "--prune"]),
            // As the Git panel pushes: a worktree's branch to origin, else with its upstream (or
            // setting one).
            GitOp::Push => match wt {
                Some(wt) => trek_core::worktree::push(wt).map_err(|e| format!("{e:#}")),
                None if git_read(cwd, &["rev-parse", "--abbrev-ref", "@{u}"]).is_ok() => {
                    run(&["push"])
                }
                None => run(&["push", "-u", "origin", "HEAD"]),
            },
        }
    }
}

/// What the Git section's Pull row is for this checkout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PullRow {
    /// No remote to pull from or push to: a quiet note, nothing to press.
    NoRemote,
    /// On no branch: there's no upstream to speak of.
    Detached,
    /// A remote, but this branch isn't on it yet: push it to start tracking.
    Publish,
    Op(GitOp),
}

fn pull_row(g: &crate::workspace::GitInfo, in_worktree: bool) -> PullRow {
    if !g.has_remote {
        PullRow::NoRemote
    } else if g.branch.is_none() && !in_worktree {
        PullRow::Detached
    } else if !g.has_upstream && !in_worktree {
        PullRow::Publish
    } else if in_worktree && g.behind == 0 {
        // A worktree's branch has no upstream to pull from until it's pushed: Push is the row.
        PullRow::Op(GitOp::Push)
    } else {
        PullRow::Op(GitOp::Pull)
    }
}

/// Run `op` in `cwd`, the row spinning meanwhile; say how it went, then read the branch again.
fn start_git(
    op: GitOp,
    cwd: PathBuf,
    wt: Option<Worktree>,
    ws: Entity<Workspace>,
    ui: Entity<Ui>,
    window: &mut Window,
    cx: &mut App,
) {
    if ui.read(cx).busy.is_some() {
        return;
    }
    // A pull rewrites files as a branch switch does: not under a working agent.
    if op == GitOp::Pull && ws.read(cx).working_in_checkout(&cwd, "").is_some() {
        crate::toast::push(window, t!("hub-pull-blocked"), cx);
        return;
    }
    ui.update(cx, |u, cx| {
        u.busy = Some(op);
        cx.notify();
    });
    let dir = cwd.clone();
    let work = cx
        .background_executor()
        .spawn(async move { op.run(&dir, wt.as_ref()) });
    window
        .spawn(cx, async move |cx| {
            let result = work.await;
            let _ = cx.update(|window, cx| {
                ui.update(cx, |u, cx| {
                    u.busy = None;
                    cx.notify();
                });
                match result {
                    Ok(()) => {
                        crate::toast::push(window, t!("hub-git-done", command = op.label()), cx)
                    }
                    Err(e) => crate::toast::push(
                        window,
                        crate::panels::git::failure_toast(
                            &e,
                            &t!("hub-git-failed", command = op.label()),
                        ),
                        cx,
                    ),
                }
                ws.update(cx, |ws, cx| ws.refresh_checkout(cwd, cx));
            });
        })
        .detach();
}

// ---------- Open in, Run ----------

/// Where a folder opens: the file manager first, then the terminal and editors that are installed.
/// On a Mac the apps are launched through `open -a`; on Windows each is found through the
/// registry and PATH (`trek_core::open_in`) and started with the folder as its argument.
type Opener = (SharedString, Rc<dyn Fn(&mut App)>);

/// Find the programs `openers` lists, on the caller's thread: a slow PATH takes seconds, so never
/// the UI's. Drawing uses what was last found.
pub fn find_openers() {
    trek_core::open_in::warm();
    #[cfg(target_os = "linux")]
    crate::linux_open_in::warm();
}

#[cfg_attr(target_os = "linux", allow(unreachable_code))]
fn openers(dir: &Path) -> Vec<Opener> {
    let mut out: Vec<Opener> = vec![];
    let folder = dir.to_path_buf();
    out.push((
        t!("platform-file-manager").into(),
        Rc::new(move |cx: &mut App| cx.open_with_system(&folder)),
    ));
    if cfg!(windows) {
        for target in trek_core::open_in::windows_targets() {
            let (label, dir) = (target.label, dir.to_path_buf());
            out.push((
                label.into(),
                Rc::new(move |_: &mut App| {
                    let Some(launch) = target.launch(&dir) else {
                        return tracing::warn!(
                            "open in {label}: {} isn't an absolute path",
                            dir.display()
                        );
                    };
                    if let Err(e) = trek_core::open_in::spawn(&launch) {
                        tracing::warn!("open in {label}: {e}");
                    }
                }),
            ));
        }
        return out;
    }
    #[cfg(target_os = "linux")]
    {
        for opener in crate::linux_open_in::openers() {
            let dir = dir.to_path_buf();
            out.push((
                opener.shown().into(),
                Rc::new(move |_: &mut App| opener.open(&dir)),
            ));
        }
        return out;
    }
    let apps = trek_core::open_in::mac_apps();
    for (label, app) in apps {
        let dir = dir.to_path_buf();
        out.push((
            label.into(),
            Rc::new(move |_: &mut App| {
                let _ = std::process::Command::new("/usr/bin/open")
                    .arg("-a")
                    .arg(app)
                    .arg(&dir)
                    .spawn();
            }),
        ));
    }
    out
}

// ---------- the card ----------

/// What picking a row does to the card around it: a popover (a thread's own window) closes; the
/// main window's pinned column stays until the hub button hides it, its unfolded lists folding
/// back as a menu would.
#[derive(Clone)]
enum Closer {
    Popover(Entity<PopoverState>),
    Pinned(Entity<Ui>),
}

fn close(pop: &Closer, window: &mut Window, cx: &mut App) {
    match pop {
        Closer::Popover(pop) => pop.update(cx, |p, cx| p.dismiss(window, cx)),
        Closer::Pinned(ui) => ui.update(cx, |u, cx| {
            let busy = u.busy;
            *u = Ui {
                busy,
                ..Ui::default()
            };
            cx.notify();
        }),
    }
}

fn header(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .px(px(8.))
        .pt(px(8.))
        .pb(px(4.))
        .text_size(px(text::LABEL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

fn rule(cx: &App) -> Div {
    div().h(px(1.)).mx(px(4.)).my(px(4.)).bg(look::hairline(cx))
}

fn icon(icon: impl Into<Icon>, cx: &App) -> Icon {
    let icon: Icon = icon.into();
    icon.size(px(ICON)).text_color(cx.theme().muted_foreground)
}

/// A row's label, cut short when it doesn't fit.
fn label(text: impl Into<SharedString>) -> Div {
    div().flex_1().min_w_0().truncate().child(text.into())
}

/// What a row says on its right, quietly.
fn trailing(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex_none()
        .text_size(px(text::LABEL))
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// The caret half of a split row: it unfolds the row's menu in the card.
/// A split row's caret, named for a screen reader by what it lists (`name`) and whether it's open.
fn caret(id: impl Into<ElementId>, name: String, open: bool, cx: &App) -> Stateful<Div> {
    look::row(id, open, cx)
        .aria_label(name)
        .aria_expanded(open)
        .flex_none()
        .px(px(8.))
        .justify_center()
        .child(
            Icon::new(Lucide::ChevronDown)
                .size(px(12.))
                .text_color(cx.theme().muted_foreground)
                .when(open, |i| {
                    i.transform(Transformation::rotate(radians(std::f32::consts::PI)))
                }),
        )
}

/// A row and its caret, side by side with a hairline between.
fn split(main: impl IntoElement, caret: impl IntoElement, cx: &App) -> Div {
    h_flex()
        .items_center()
        .child(div().flex_1().min_w_0().child(main))
        .child(div().w(px(1.)).h(px(14.)).mx(px(2.)).bg(look::hairline(cx)))
        .child(caret)
}

/// A row that only says something (where, the usage): `look::row`'s shape, with no highlight.
fn plain_row(id: impl Into<ElementId>) -> Stateful<Div> {
    h_flex()
        .id(id)
        .px(px(8.))
        .min_h(px(28.))
        .gap(px(8.))
        .rounded(px(crate::fluent::control(radius::BUTTON)))
        .text_size(px(text::BODY))
}

/// A row in an unfolded menu, set in under its row.
fn sub_row(id: impl Into<ElementId>, active: bool, cx: &App) -> Stateful<Div> {
    look::picked_row(id, active, cx).pl(px(30.)) // scale: ok, under the words, past the mark
}

fn card(
    ws: &Entity<Workspace>,
    scope: &Scope,
    ui: &Entity<Ui>,
    pop: Closer,
    max_h: Pixels,
    _window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let Some(m) = model(ws.read(cx), scope, cx) else {
        return div().into_any_element();
    };
    let theme = cx.theme().clone();
    let u = ui.read(cx);
    let (open_in, run_open, branch_open, pull_open, agents_open, all_sources, busy) = (
        u.open_in, u.run, u.branch, u.pull, u.agents, u.sources, u.busy,
    );
    let from_window = matches!(scope, Scope::Thread(_));
    let pinned = matches!(pop, Closer::Pinned(_));
    let toggle = |ui: &Entity<Ui>, f: fn(&mut Ui)| {
        let ui = ui.clone();
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            ui.update(cx, |u, cx| {
                f(u);
                cx.notify();
            })
        }
    };
    // A thread window's actions surface in the main window: bring it forward.
    let activate = move |cx: &mut Context<Workspace>| {
        if from_window {
            cx.emit(WorkspaceEvent::ActivateMain);
        }
    };
    let mut sections: Vec<AnyElement> = vec![];

    // ----- Where -----
    let mut place = v_flex().child(header(t!("hub-where"), cx)).child(
        plain_row("hub-where")
            .test_support()
            .child(icon(
                if m.remote {
                    Lucide::Monitor
                } else {
                    Lucide::Laptop
                },
                cx,
            ))
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    // The machine keeps its name whole as far as it can; the project gives way first.
                    .child(
                        div()
                            .flex_shrink_0()
                            .max_w(px(170.))
                            .truncate()
                            .child(m.machine.clone()),
                    )
                    .when_some(m.project.clone(), |el, p| {
                        el.child(
                            div()
                                .flex_none()
                                .text_color(theme.muted_foreground)
                                .child("·"),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .child(p),
                        )
                    }),
            )
            .when(m.project_id.is_some(), |el| {
                let (ws, pid, pop) = (ws.clone(), m.project_id.clone(), pop.clone());
                el.child(
                    Button::new("hub-project-settings")
                        .ghost()
                        .xsmall()
                        .icon(icon(Lucide::Ellipsis, cx))
                        .tooltip(t!("sidebar-project-settings"))
                        .on_click(move |_, window, cx| {
                            close(&pop, window, cx);
                            let pid = pid.clone();
                            ws.update(cx, |ws, cx| {
                                ws.open_project_settings(pid, cx);
                                activate(cx);
                            });
                        }),
                )
            }),
    );
    if let Some(dir) = m.folder.clone() {
        let openers = openers(&dir);
        let first = openers[0].clone();
        let pop1 = pop.clone();
        let main = look::row("hub-open", false, cx)
            .test_support()
            .child(icon(Lucide::FolderOpen, cx))
            .child(label(t!("hub-open-in-file-manager")))
            .on_click(move |_, window, cx| {
                close(&pop1, window, cx);
                (first.1)(cx);
            });
        // A caret only when there's somewhere else to open it (a Windows with no editor or
        // terminal found has the file manager alone).
        let more = openers.len() > 1;
        place = if more {
            place.child(split(
                main,
                caret("hub-open-more", t!("hub-open-more"), open_in, cx)
                    .test_support()
                    .on_click(toggle(ui, |u| u.open_in = !u.open_in)),
                cx,
            ))
        } else {
            place.child(main)
        };
        if open_in && more {
            for (i, (name, open)) in openers.into_iter().enumerate().skip(1) {
                let pop = pop.clone();
                place = place.child(
                    sub_row(("hub-open-in", i), false, cx)
                        .test_support()
                        .child(label(name))
                        .on_click(move |_, window, cx| {
                            close(&pop, window, cx);
                            open(cx);
                        }),
                );
            }
        }
    }
    if let Some(dir) = m.run_dir.clone() {
        let edit = {
            let (ws, pid, pop) = (ws.clone(), m.project_id.clone(), pop.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                close(&pop, window, cx);
                let pid = pid.clone();
                ws.update(cx, |ws, cx| {
                    ws.open_project_settings(pid, cx);
                    activate(cx);
                });
            }
        };
        let run = |a: &ProjectAction| {
            let (ws, dir, pop, cmd) = (ws.clone(), dir.clone(), pop.clone(), a.command.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                close(&pop, window, cx);
                let (cmd, dir) = (cmd.clone(), dir.clone());
                ws.update(cx, |ws, cx| {
                    ws.run_project_action(dir, cmd, cx);
                    activate(cx);
                })
            }
        };
        match m.actions.first() {
            // Nothing to run yet: the row adds an action, in this project's settings.
            None => {
                place = place.child(
                    look::row("hub-run", false, cx)
                        .test_support()
                        .child(icon(Lucide::Play, cx))
                        .child(label(t!("hub-run-add")))
                        .on_click(edit),
                );
            }
            Some(first) => {
                let main = look::row("hub-run", false, cx)
                    .test_support()
                    .child(icon(Lucide::Play, cx))
                    .child(label(t!("hub-run", action = &first.name)))
                    .on_click(run(first));
                place = place.child(split(
                    main,
                    caret("hub-run-more", t!("hub-run-more"), run_open, cx)
                        .test_support()
                        .on_click(toggle(ui, |u| u.run = !u.run)),
                    cx,
                ));
                if run_open {
                    for (i, a) in m.actions.iter().enumerate() {
                        place = place.child(
                            sub_row(("hub-run-action", i), false, cx)
                                .test_support()
                                .child(label(a.name.clone()))
                                .child(trailing(a.command.clone(), cx).max_w(px(120.)).truncate())
                                .on_click(run(a)),
                        );
                    }
                    place = place.child(
                        sub_row("hub-run-edit", false, cx)
                            .test_support()
                            .text_color(theme.muted_foreground)
                            .child(label(t!("hub-run-edit")))
                            .on_click(edit),
                    );
                }
            }
        }
    }
    sections.push(place.into_any_element());

    // ----- Git -----
    let mut git = v_flex();
    let mut git_rows = 0;
    if let (Some(g), Some(cwd)) = (m.git.clone(), m.git_cwd.clone()) {
        git_rows += 1;
        match &m.worktree {
            // The thread's own branch, off its base: nothing to switch to here.
            Some(wt) => {
                git = git.child(
                    plain_row("hub-branch")
                        .test_support()
                        .child(icon(Lucide::GitBranch, cx))
                        .child(label(wt.branch.clone()))
                        .child(trailing(t!("composer-worktree-base", base = &wt.base), cx)),
                );
            }
            None => {
                let name = g
                    .branch
                    .clone()
                    .unwrap_or_else(|| t!("composer-detached-head"));
                git = git.child(
                    look::row("hub-branch", branch_open, cx)
                        .test_support()
                        .child(icon(Lucide::GitBranch, cx))
                        .child(label(name))
                        .child(
                            Icon::new(Lucide::ChevronDown)
                                .size(px(12.))
                                .text_color(theme.muted_foreground),
                        )
                        .on_click(toggle(ui, |u| u.branch = !u.branch)),
                );
                if branch_open {
                    if let Some(why) = m.switch_blocked.clone() {
                        git = git.child(
                            div()
                                .pl(px(30.)) // scale: ok, under the words, past the mark
                                .pr(px(8.))
                                .py(px(4.))
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(why),
                        );
                    }
                    let new_branch = {
                        let (ws, cwd, pop) = (ws.clone(), cwd.clone(), pop.clone());
                        let blocked = m.switch_blocked.is_some();
                        sub_row("hub-branch-new", false, cx)
                            .test_support()
                            .when(blocked, |el| el.opacity(0.5).cursor_default())
                            .child(
                                Icon::new(Lucide::Plus)
                                    .size(px(12.))
                                    .text_color(theme.muted_foreground),
                            )
                            .child(label(t!("composer-branch-new")))
                            .when(!blocked, |el| {
                                el.on_click(move |_, window, cx| {
                                    close(&pop, window, cx);
                                    crate::panels::git::open_new_branch_dialog(
                                        ws.clone(),
                                        cwd.clone(),
                                        window,
                                        cx,
                                    );
                                })
                            })
                    };
                    git = git.child(new_branch);
                    let list = g.branches.iter().enumerate().map(|(i, b)| {
                        let current = g.branch.as_ref() == Some(b);
                        // Git won't check out a branch another worktree has (a worktree thread's).
                        let taken = g.elsewhere.contains(b);
                        let off = !current && (taken || m.switch_blocked.is_some());
                        let note = if taken {
                            Some(t!("hub-branch-elsewhere"))
                        } else if g.default_branch.as_ref() == Some(b) {
                            Some(t!("hub-branch-default"))
                        } else {
                            None
                        };
                        let (ws, cwd, b2, pop) = (ws.clone(), cwd.clone(), b.clone(), pop.clone());
                        sub_row(("hub-branch-to", i), current, cx)
                            .test_support()
                            .when(off, |el| el.opacity(0.5).cursor_default())
                            .child(label(b.clone()))
                            .children(note.map(|n| trailing(n, cx)))
                            .when(current, |el| {
                                el.child(
                                    Icon::new(Lucide::Check)
                                        .size(px(12.))
                                        .text_color(theme.muted_foreground),
                                )
                            })
                            .when(!off && !current, |el| {
                                el.on_click(move |_, window, cx| {
                                    close(&pop, window, cx);
                                    let (cwd, b) = (cwd.clone(), b2.clone());
                                    ws.update(cx, |ws, cx| ws.switch_branch(cwd, b, cx));
                                })
                            })
                    });
                    git = git.child(
                        // Its own height, up to 180: a scroll box may shrink to nothing in the card
                        // (which scrolls too), and its rows then ran over the ones below.
                        v_flex()
                            .id("hub-branches")
                            .flex_shrink_0()
                            .max_h(px(180.))
                            .overflow_y_scroll()
                            .children(list),
                    );
                }
            }
        }
        // ↓ behind ↑ ahead, as the branch chip counts them.
        let counts = h_flex()
            .flex_none()
            .gap(px(6.))
            .text_size(px(text::LABEL))
            .text_color(theme.muted_foreground)
            .when(g.behind > 0, |el| el.child(format!("↓{}", g.behind)))
            .when(g.ahead > 0, |el| el.child(format!("↑{}", g.ahead)));
        let pull_busy = busy.is_some();
        let git_op = |op: GitOp| {
            let (ws, ui, cwd, wt) = (ws.clone(), ui.clone(), cwd.clone(), m.worktree.clone());
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                start_git(
                    op,
                    cwd.clone(),
                    wt.clone(),
                    ws.clone(),
                    ui.clone(),
                    window,
                    cx,
                )
            }
        };
        let row = pull_row(&g, m.worktree.is_some());
        if let PullRow::NoRemote | PullRow::Detached = row {
            let none = row == PullRow::NoRemote;
            git = git.child(
                plain_row("hub-pull")
                    .test_support()
                    .child(icon(Lucide::ArrowDown, cx))
                    .child(label(if none {
                        t!("hub-no-remote")
                    } else {
                        t!("hub-no-branch")
                    }))
                    .text_color(theme.muted_foreground)
                    .child(trailing(
                        if none {
                            t!("hub-no-remote-note")
                        } else {
                            t!("hub-no-branch-note")
                        },
                        cx,
                    )),
            );
        } else {
            let main_op = match row {
                PullRow::Op(op) => op,
                _ => GitOp::Push,
            };
            let main = look::row("hub-pull", false, cx)
                .test_support()
                .child(match busy {
                    Some(_) => Icon::new(Lucide::LoaderCircle)
                        .size(px(ICON))
                        .text_color(theme.muted_foreground)
                        .with_animation(
                            "hub-git-busy",
                            crate::motion::looping(std::time::Duration::from_secs(1)),
                            |i, t| i.transform(Transformation::rotate(percentage(t))),
                        )
                        .into_any_element(),
                    None => icon(
                        if main_op == GitOp::Push {
                            Lucide::ArrowUp
                        } else {
                            Lucide::ArrowDown
                        },
                        cx,
                    )
                    .into_any_element(),
                })
                .child(label(match (busy, row) {
                    (Some(op), _) => format!("{}…", op.label()),
                    (None, PullRow::Publish) => t!("hub-publish"),
                    (None, _) => main_op.label().to_string(),
                }))
                .child(counts)
                .when(!pull_busy, |el| el.on_click(git_op(main_op)));
            git = git.child(split(
                main,
                caret("hub-pull-more", t!("hub-git-more"), pull_open, cx)
                    .test_support()
                    .on_click(toggle(ui, |u| u.pull = !u.pull)),
                cx,
            ));
            if pull_open {
                // The rest: what the row itself does isn't listed again under it; a pull needs an
                // upstream to pull from.
                for (id, op) in [
                    ("hub-git-pull", GitOp::Pull),
                    ("hub-git-push", GitOp::Push),
                    ("hub-git-fetch", GitOp::Fetch),
                ]
                .into_iter()
                .filter(|(_, op)| *op != main_op && (*op != GitOp::Pull || g.has_upstream))
                {
                    git = git.child(
                        sub_row(id, false, cx)
                            .test_support()
                            .when(pull_busy, |el| el.opacity(0.5).cursor_default())
                            .child(label(op.label()))
                            .when(!pull_busy, |el| el.on_click(git_op(op))),
                    );
                }
            }
        }
    }
    if let Some(card) = m.pr.clone() {
        git_rows += 1;
        let (what, state) = card.chip_parts();
        let hue = crate::pr_card::verdict_color(&card, cx).unwrap_or(theme.muted_foreground);
        let url = card.url.clone();
        let pop = pop.clone();
        git = git.child(
            look::row("hub-pr", false, cx)
                .test_support()
                .child(icon(
                    if card.phase == crate::pr_card::Phase::Merged {
                        Lucide::GitMerge
                    } else {
                        Lucide::GitPullRequest
                    },
                    cx,
                ))
                .child(div().flex_none().child(what))
                .child(label(card.title.clone()).text_color(theme.muted_foreground))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(text::LABEL))
                        .text_color(hue)
                        .child(state),
                )
                .when_some(url, |el, url| {
                    el.on_click(move |_, window, cx| {
                        close(&pop, window, cx);
                        cx.open_url(&url);
                    })
                }),
        );
    }
    if let Some(changes) = m.changes.clone() {
        git_rows += 1;
        let (ws, pop) = (ws.clone(), pop.clone());
        let (plus, minus) = match changes.split_once(' ') {
            Some((p, m)) if p.starts_with('+') => (Some(p.to_string()), Some(m.to_string())),
            _ => (None, None),
        };
        git = git.child(
            look::row("hub-changes", false, cx)
                .test_support()
                .child(icon(Lucide::GitCompare, cx))
                .child(label(t!("hub-changes")))
                .map(|el| match (plus, minus) {
                    (Some(p), Some(m)) => el.child(
                        h_flex()
                            .flex_none()
                            .gap(px(6.))
                            .text_size(px(text::LABEL))
                            .child(div().text_color(crate::palette::emerald(cx)).child(p))
                            .child(div().text_color(crate::palette::red(cx)).child(m)),
                    ),
                    _ => el.child(trailing(changes.clone(), cx)),
                })
                .on_click(move |_, window, cx| {
                    close(&pop, window, cx);
                    ws.update(cx, |_, cx| {
                        cx.emit(WorkspaceEvent::OpenTool(PanelTool::Git));
                        activate(cx);
                    });
                }),
        );
    }
    if git_rows > 0 {
        sections.push(
            v_flex()
                .child(header("Git", cx))
                .child(git)
                .into_any_element(),
        );
    }

    // ----- This thread -----
    if m.thread.is_some() {
        let mut this = v_flex();
        let mut rows = 0;
        if let Some((used, window)) = m.context {
            rows += 1;
            let frac = crate::context_popover::fraction(used, window);
            let (ws, pop, scope) = (ws.clone(), pop.clone(), scope.clone());
            this = this.child(
                look::row("hub-context", false, cx)
                    .test_support()
                    .child(
                        div()
                            .size(px(ICON))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(crate::context_popover::ring(used, window, cx)),
                    )
                    .child(label(t!("context-title")))
                    .child(trailing(
                        t!(
                            "hub-context",
                            percent = format!("{:.0}", frac * 100.),
                            used = crate::context_popover::fmt_tokens(used),
                            window = crate::context_popover::fmt_tokens(window)
                        ),
                        cx,
                    ))
                    .on_click(move |_, window, cx| {
                        close(&pop, window, cx);
                        let scope = scope.clone();
                        ws.update(cx, |_, cx| cx.emit(WorkspaceEvent::OpenContextCard(scope)));
                    }),
            );
        }
        if let Some((agent, limit)) = m.usage.clone() {
            rows += 1;
            let remaining = crate::limit_bar::remaining(limit.percent);
            let tint = crate::limit_bar::tint(remaining, theme.muted_foreground, cx);
            let left = format!("{remaining:.0}");
            let left = match limit.resets_at {
                Some(at) => t!(
                    "hub-usage-resets",
                    left = left,
                    when = crate::time::until(at).shown()
                ),
                None => t!("usage-left", left = left),
            };
            this = this.child(
                plain_row("hub-usage")
                    .test_support()
                    .child(
                        div()
                            .size(px(ICON))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(crate::ui::agent_logo(&agent, px(12.), cx)),
                    )
                    // The value gives way before its name does.
                    .child(div().flex_none().child(t!("usage-title")))
                    .child(div().flex_1())
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(text::LABEL))
                            .text_color(tint)
                            .child(left),
                    )
                    .tooltip({
                        let tip = format!(
                            "{} · {}",
                            agent.display_name(),
                            trek_agents::limits::limit_name(&limit).shown()
                        );
                        move |window, cx| {
                            gpui_kit::component::tooltip::Tooltip::new(tip.clone())
                                .build(window, cx)
                        }
                    }),
            );
        }
        if !m.agents.is_empty() {
            rows += 1;
            let count = |s: fn(TaskState) -> bool| m.agents.iter().filter(|a| s(a.state)).count();
            let running = count(|s| s == TaskState::Running);
            let waiting = count(|s| s == TaskState::NeedsYou);
            let done = count(|s| s == TaskState::Done);
            let failed = count(|s| matches!(s, TaskState::Failed | TaskState::Cancelled));
            let summary = [
                (running, t!("hub-agents-running", count = running)),
                (waiting, t!("hub-agents-waiting", count = waiting)),
                (done, t!("hub-agents-done", count = done)),
                (failed, t!("hub-agents-stopped", count = failed)),
            ]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(_, said)| said)
            .collect::<Vec<_>>()
            .join(" · ");
            this = this.child(
                look::row("hub-subagents", agents_open, cx)
                    .test_support()
                    .child(icon(Lucide::Users, cx))
                    .child(label(t!("hub-agents", count = m.agents.len())))
                    .child(trailing(summary, cx))
                    .on_click(toggle(ui, |u| u.agents = !u.agents)),
            );
            if agents_open {
                for (i, a) in m.agents.iter().enumerate() {
                    let (ws, pop, a2) = (ws.clone(), pop.clone(), a.clone());
                    let parent = m.thread.clone();
                    this = this.child(
                        sub_row(("hub-subagent", i), false, cx)
                            .test_support()
                            .child(label(a.title.clone()))
                            .child(trailing(a.state.label().shown().into_owned(), cx))
                            .on_click(move |_, window, cx| {
                                close(&pop, window, cx);
                                // Trek's opens its thread; the agent's own, its row here.
                                ws.update(cx, |ws, cx| match (&a2.thread, &parent) {
                                    (Some(id), _) => LineageRow::go(ws, id, from_window, cx),
                                    (None, Some(p)) => ws.reveal_sub_agent(p, &a2.row, cx),
                                    (None, None) => {}
                                });
                            }),
                    );
                }
            }
        }
        // Everyone on the job, the threads its agent started too.
        if let Some(others) = &m.team {
            rows += 1;
            let summary = [
                (
                    others.waiting,
                    t!("hub-agents-waiting", count = others.waiting),
                ),
                (
                    others.working,
                    t!("hub-agents-running", count = others.working),
                ),
            ]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(_, said)| said)
            .collect::<Vec<_>>()
            .join(" · ");
            let (ws, pop) = (ws.clone(), pop.clone());
            // The tool shows the job of the thread beside it.
            let thread = m.thread.clone().filter(|_| from_window);
            this = this.child(
                look::row("hub-team", false, cx)
                    .test_support()
                    .child(icon(Lucide::SquareKanban, cx))
                    .child(label(t!("hub-team", count = others.ids.len())))
                    .child(trailing(summary, cx))
                    .on_click(move |_, window, cx| {
                        close(&pop, window, cx);
                        ws.update(cx, |ws, cx| {
                            if let Some(id) = &thread {
                                ws.show_in_main(Route::Thread(id.clone()), cx);
                            }
                            cx.emit(WorkspaceEvent::OpenTool(PanelTool::Team));
                        });
                    }),
            );
        }
        if rows > 0 {
            sections.push(
                v_flex()
                    .child(header(t!("hub-this-thread"), cx))
                    .child(this)
                    .into_any_element(),
            );
        }
    }

    // ----- Sources -----
    if !m.sources.is_empty() {
        let n = m.sources.len();
        let shown = if all_sources { n } else { n.min(SOURCES) };
        let mut list = v_flex().child(header(t!("hub-sources"), cx));
        for (i, s) in m.sources.iter().take(shown).enumerate() {
            let pop = pop.clone();
            let (glyph, name, detail, s2) = match s {
                Source::File { path, verb } => {
                    let image = crate::image_preview::showable(path);
                    (
                        if image {
                            Lucide::Image
                        } else if *verb == Use::Edited {
                            Lucide::Pencil
                        } else {
                            Lucide::FileText
                        },
                        path.file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| path.display().to_string()),
                        verb.label(),
                        s.clone(),
                    )
                }
                Source::There { path, verb } => (
                    match verb {
                        Use::Edited => Lucide::Pencil,
                        _ => Lucide::FileText,
                    },
                    crate::machines::media::file_name(path),
                    verb.label(),
                    s.clone(),
                ),
                Source::Picture { number, .. } => (
                    Lucide::Image,
                    t!(
                        "hub-source-image",
                        number = number.parse::<usize>().unwrap_or(0) + 1
                    ),
                    Use::Attached.label(),
                    s.clone(),
                ),
                Source::Link { url } => (
                    Lucide::Globe,
                    url.split("://")
                        .nth(1)
                        .unwrap_or(url)
                        .trim_end_matches('/')
                        .to_string(),
                    t!("hub-source-fetched"),
                    s.clone(),
                ),
            };
            let machine = &m.machine;
            let tip = match s {
                Source::There { path, .. } => {
                    t!("answer-on-machine", machine = machine, path = path)
                }
                Source::Picture { .. } => t!("hub-source-on", machine = machine),
                _ => s.key(),
            };
            // A file of the machine's is only said to be there: nothing here opens it.
            let opens = !matches!(s, Source::There { .. });
            list = list.child(
                look::row(("hub-source", i), false, cx)
                    .test_support()
                    .child(icon(glyph, cx))
                    .child(label(name))
                    .child(trailing(detail, cx))
                    .tip(tip.clone())
                    .when(opens, |el| {
                        el.on_click(move |_, window, cx| {
                            close(&pop, window, cx);
                            open_source(&s2, window, cx);
                        })
                    }),
            );
        }
        if n > SOURCES {
            list = list.child(
                look::row("hub-sources-all", false, cx)
                    .test_support()
                    .text_color(theme.muted_foreground)
                    .child(div().w(px(ICON)).flex_none())
                    .child(label(if all_sources {
                        t!("hub-sources-fewer")
                    } else {
                        t!("hub-sources-all", count = n)
                    }))
                    .on_click(toggle(ui, |u| u.sources = !u.sources)),
            );
        }
        sections.push(list.into_any_element());
    }

    // ----- Lineage -----
    if !m.lineage.is_empty() {
        let mut list = v_flex().child(header(t!("hub-lineage"), cx));
        for (i, l) in m.lineage.iter().enumerate() {
            let (ws, pop) = (ws.clone(), pop.clone());
            let row = match l.open {
                Some(_) => look::row(("hub-lineage", i), false, cx),
                None => plain_row(("hub-lineage", i)),
            };
            list = list.child(
                row.test_support()
                    .child(icon(
                        if l.open.is_some() {
                            Lucide::GitFork
                        } else {
                            Lucide::ArrowLeftRight
                        },
                        cx,
                    ))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .py(px(4.))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(l.label.clone()),
                            )
                            .child(div().min_w_0().truncate().child(l.title.clone())),
                    )
                    .children(l.state.clone().map(|s| trailing(s, cx)))
                    .map(|el| match l.open.clone() {
                        Some(id) => el.on_click(move |_, window, cx| {
                            close(&pop, window, cx);
                            let id = id.clone();
                            ws.update(cx, |ws, cx| LineageRow::go(ws, &id, from_window, cx));
                        }),
                        None => el,
                    }),
            );
        }
        sections.push(list.into_any_element());
    }

    let count = sections.len();
    look::surface(cx)
        // Pinned, it sits in the page beside the transcript and covers nothing, so on Windows it
        // rests flat on its stroke; only the title bar's popover floats.
        .when(pinned, |el| {
            el.shadow(crate::fluent::card_shadow(look::menu_shadow(cx)))
        })
        .id("hub-card")
        .test_support()
        .w(px(WIDTH))
        .max_h(max_h.max(px(160.)))
        .overflow_y_scroll()
        .children(sections.into_iter().enumerate().flat_map(move |(i, s)| {
            let mut out = vec![];
            if i > 0 && i < count {
                out.push(rule(cx).into_any_element());
            }
            out.push(s);
            out
        }))
        .into_any_element()
}

/// Open what the thread used as Trek opens it elsewhere: an image in the preview, a folder or
/// another file with the system, a page in the browser.
fn open_source(s: &Source, window: &mut Window, cx: &mut App) {
    match s {
        Source::File { path, .. } if !path.exists() => crate::toast::push(
            window,
            t!("hub-source-gone", path = path.display().to_string()),
            cx,
        ),
        Source::File { path, .. } if crate::image_preview::showable(path) => {
            crate::image_preview::open(vec![path.clone()], 0, window, cx)
        }
        Source::File { path, .. } => cx.open_with_system(path),
        Source::There { .. } => {}
        Source::Picture { there, number } => crate::there::open_attached(there, number, window, cx),
        Source::Link { url } => cx.open_url(url),
    }
}

#[cfg(test)]
mod tests {
    use super::{GitOp, PullRow, Source, Use, kept_sources, pull_row, sources};
    use crate::workspace::GitInfo;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use trek_core::store::{Item, ToolStatus};

    /// A machine's tool names a path this computer has too: it's listed as the machine's, which
    /// nothing here opens.
    #[test]
    fn a_machines_files_are_never_this_computers() {
        let call = |id: &str, title: &str, detail: &str| {
            let item = Item::Tool {
                id: id.into(),
                title: title.into(),
                detail: detail.into(),
                output: String::new(),
                status: ToolStatus::Done,
            };
            (id.to_string(), item)
        };
        let own = std::env::current_exe().unwrap().display().to_string();
        let mut live = crate::workspace::LiveThread::default();
        live.items = trek_core::transcript::Transcript::stored(vec![
            call("i0", "Read", &own),
            call("i1", "Edit", "src/a.rs"),
            (
                "i2".into(),
                Item::User {
                    text: format!("see @{own}"),
                    images: vec![],
                    at: None,
                    resume: None,
                    aside: false,
                },
            ),
        ]);
        // A file sent from here is this computer's, whatever is at its path there.
        let sent = crate::machines::parts::Message {
            files: vec![own.clone().into()],
            ..Default::default()
        };
        live.machine.messages.insert("i2".into(), sent);
        assert_eq!(
            kept_sources("machine:h:t", None, &live)[..],
            [
                Source::File {
                    path: own.clone().into(),
                    verb: Use::Mentioned
                },
                Source::There {
                    path: "src/a.rs".into(),
                    verb: Use::Edited
                },
                Source::There {
                    path: own,
                    verb: Use::Read
                },
            ]
        );
    }

    #[test]
    fn the_pull_row_says_what_the_branch_can_do() {
        let git = |remote, upstream, branch: Option<&str>, behind| GitInfo {
            is_repo: true,
            has_remote: remote,
            has_upstream: upstream,
            branch: branch.map(str::to_string),
            behind,
            ..Default::default()
        };
        // Nothing to pull from or push to: a note, not a button that fails.
        assert_eq!(
            pull_row(&git(false, false, Some("main"), 0), false),
            PullRow::NoRemote
        );
        assert_eq!(
            pull_row(&git(false, false, Some("trek/x"), 0), true),
            PullRow::NoRemote
        );
        // A remote the branch isn't on yet: publish it.
        assert_eq!(
            pull_row(&git(true, false, Some("feat"), 0), false),
            PullRow::Publish
        );
        assert_eq!(
            pull_row(&git(true, false, None, 0), false),
            PullRow::Detached
        );
        assert_eq!(
            pull_row(&git(true, true, Some("main"), 2), false),
            PullRow::Op(GitOp::Pull)
        );
        // A worktree's branch pushes until its base has something to pull.
        assert_eq!(
            pull_row(&git(true, false, Some("trek/x"), 0), true),
            PullRow::Op(GitOp::Push)
        );
        assert_eq!(
            pull_row(&git(true, true, Some("trek/x"), 1), true),
            PullRow::Op(GitOp::Pull)
        );
    }

    fn tool(title: &str, detail: &str, status: ToolStatus) -> Item {
        Item::Tool {
            id: format!("{title}-{detail}"),
            title: title.into(),
            detail: detail.into(),
            output: String::new(),
            status,
        }
    }

    /// A day-long session: 6,000 calls reading and editing 600 files. Each file is listed once,
    /// the newest first, and the list is worked out again only when the thread's items change.
    #[test]
    fn a_long_threads_sources_are_listed_once_each_and_kept_until_it_changes() {
        let items: Vec<Item> = (0..6_000)
            .map(|n| {
                let file = format!("src/part_{}.rs", (n * 7) % 600);
                if n % 3 == 0 {
                    tool("Edit", &file, ToolStatus::Done)
                } else {
                    tool("Read", &file, ToolStatus::Done)
                }
            })
            .collect();
        let got = sources(&items, Some(Path::new("/p")));
        assert_eq!(got.len(), 600);
        assert_eq!(
            got[0],
            Source::File {
                path: PathBuf::from(format!("/p/src/part_{}.rs", (5_999 * 7) % 600)),
                verb: Use::Read
            }
        );
        let mut live = crate::workspace::LiveThread::default();
        live.items = trek_core::transcript::Transcript::unsaved(items);
        let cwd = Some(Path::new("/p"));
        let first = kept_sources("long", cwd, &live);
        assert!(
            Rc::ptr_eq(&first, &kept_sources("long", cwd, &live)),
            "kept"
        );
        live.revision += 1;
        let again = kept_sources("long", cwd, &live);
        assert!(
            !Rc::ptr_eq(&first, &again),
            "worked out again after a change"
        );
        assert_eq!(&*first, &*again);
        assert!(
            kept_sources("long", Some(Path::new("/q")), &live)
                .iter()
                .all(|s| matches!(s, Source::File { path, .. } if path.starts_with("/q"))),
            "another folder is another list"
        );
    }

    #[test]
    fn sources_are_newest_first_once_each_and_skip_failed_calls() {
        let items = vec![
            Item::User {
                text: "look at this".into(),
                images: vec!["/tmp/shot.png".into()],
                at: None,
                resume: None,
                aside: false,
            },
            tool("Read", "src/a.rs", ToolStatus::Done),
            tool("Fetch", "https://example.com/docs", ToolStatus::Done),
            tool("Edit", "src/a.rs, src/b.rs", ToolStatus::Done),
            tool("Read", "src/c.rs", ToolStatus::Failed),
            tool("Run command", "cargo test", ToolStatus::Done),
        ];
        let got = sources(&items, Some(Path::new("/p")));
        assert_eq!(
            got,
            vec![
                Source::File {
                    path: PathBuf::from("/p/src/a.rs"),
                    verb: Use::Edited
                },
                Source::File {
                    path: PathBuf::from("/p/src/b.rs"),
                    verb: Use::Edited
                },
                Source::Link {
                    url: "https://example.com/docs".into()
                },
                Source::File {
                    path: PathBuf::from("/tmp/shot.png"),
                    verb: Use::Attached
                },
            ]
        );
    }
}
