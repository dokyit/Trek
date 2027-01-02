//! The sidebar, inbox first (Figma "11 Sidebar options", Option 1). Under the nav, the Inbox: what
//! needs the user (an approval, a question, a plan, a failure, a sub-agent asking, failing checks,
//! a turn cut short when Trek closed), each saying why in its alert's words, then the threads that
//! finished unread; opening one reads it, "Mark all read" reads every finished one, and with
//! nothing in it the Inbox isn't there. A thread in the Inbox leaves its project's list while it's
//! there. Then each project under its badge with the rest of its threads, one line each (pinned,
//! then at work with its clock, then the quiet ones capped behind "Show N more"), Study's
//! sessions, the other machines and the phone (Devices), and settled history folded at the end,
//! grouped by project. Every row starts with the same state column and ends on the same
//! right-hand column (`look`), so state, badges and glyphs line up at the left and counts and
//! times at the right.

pub(crate) mod look;
pub mod workers_card;

use crate::fluent;
use crate::palette;
use crate::scale::{radius, space, text, to_rems};
use crate::time;
use crate::ui::Tip as _;
use crate::ui::{self, KeyboardReachable as _};
use crate::workspace::attention::Why;
use crate::workspace::{Route, SettingsPage, UpdateStatus, Workspace, WorkspaceEvent};
use gpui_kit::component::Disableable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Escape, Input, InputEvent, InputState};
use gpui_kit::component::menu::DropdownMenu as _;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use look::{Mark, TEXT_INSET};
use std::collections::{HashMap, HashSet};
use trek_core::RunState;
use trek_core::store::{SearchHit, Section, Thread};
use trek_i18n::t;
use workers_card::{Job, Peek, Work, Worker};

pub struct Sidebar {
    workspace: Entity<Workspace>,
    pub search: Entity<InputState>,
    project_search: Entity<InputState>,
    /// The window is frontmost; spinners hold still when it isn't.
    active: bool,
    open_projects: HashSet<String>,
    /// The live groups (quiet threads by project) that are open: apart from `open_projects`,
    /// which opens the settled ones.
    open_live_projects: HashSet<String>,
    /// Live and settled project groups the user folded away (session state, like the open sets).
    collapsed_live: HashSet<String>,
    collapsed_settled: HashSet<String>,
    /// The Archived list at the foot is open (session state).
    archived_open: bool,
    filter_open: bool,
    /// The project whose gear menu in the project filter is open. The menu is drawn outside the
    /// filter, so the filter ignores presses outside it meanwhile: closing on one would take the
    /// menu away before the press on its item became a click. By project: pressing another
    /// project's gear opens its menu before the first one says it closed.
    filter_gear_open: Option<String>,
    usage_open: bool,
    /// The Usage card lists every provider to pick the ones it shows.
    usage_picking: bool,
    /// A fourth provider was checked: the hint says why it wasn't.
    usage_refused: bool,
    updater_open: bool,
    /// The agent updates card is open.
    agent_updates_open: bool,
    /// Re-renders once a second while a turn runs, so "4m 12s" counts up, and once a minute
    /// otherwise, so "5m" ages (this view is cached; nothing else would redraw it). The flag is
    /// whether it's the fast one.
    _clock: Option<(bool, Task<()>)>,
    /// Which threads have sub-agents, wait on them, or have one waiting on the user: worked out
    /// once as the list is drawn, not for each of its rows (each answer reads every thread).
    graph: Graph,
    /// What "Archive finished" would take in each project, as of the last render: worked out only
    /// while the pointer is over the sidebar, where its button shows.
    finished: HashMap<String, Vec<String>>,
    /// Why each thread that needs the user does, as of the last render (`Workspace::needing_you`).
    why: HashMap<String, Why>,
    /// The pointer is over the sidebar: the live rows hold still while it's in use there (see
    /// `render`).
    hovered: bool,
    /// When the pointer last moved over the sidebar (the background executor's clock). A pointer
    /// resting there (left on a row it clicked, or uncovered by a menu closing over it) isn't
    /// about to click anything: after `HOLD_REST` the rows stop waiting for it to leave.
    moved_at: Option<std::time::Instant>,
    /// How wide the sidebar is, as of the last render: what a row's icons have room for.
    width: f32,
    /// The live rows as last drawn, held while the pointer is in use over them.
    shown: Option<Vec<LiveGroup>>,
    /// What their headers said (each group's count, "Show N more"), held with them: the Inbox
    /// never counts a thread it doesn't list.
    shown_info: HashMap<String, GroupInfo>,
    /// The held rows aren't what's current: they're redrawn when the pointer leaves or rests.
    deferred: bool,
    /// The redraw for when the pointer will have rested long enough, while rows are held.
    release: Option<(std::time::Instant, Task<()>)>,
    /// The Inbox header's count as last drawn.
    inbox_count: Option<usize>,
    /// The list's layout animation: rows that move between frames slide to their new places,
    /// new ones fade in (`crate::motion`).
    flip: crate::motion::FlipStore,
    /// Live rows whose thread has just gone (archived, deleted): drawn where they were while they
    /// fade, as the rows under them close the gap (AnimatePresence's "pop layout").
    ghosts: Vec<Ghost>,
    /// The live rows last drawn, by thread id: the thread as it was, its group, and whether it
    /// was an Inbox row. What a ghost draws.
    last_rows: HashMap<String, (Thread, String, bool)>,
    /// A search was on last frame: the list it leaves (or comes to) takes its places at once.
    was_searching: bool,
    /// The card beside a row with work out (`workers_card`).
    peek: Peek,
    /// The study folder: a thread working there is a Study session (`look::is_study`).
    study_dir: std::path::PathBuf,
    _subscriptions: Vec<Subscription>,
}

/// A live row fading away after its thread left the list (see `Sidebar::ghosts`).
struct Ghost {
    id: String,
    pid: String,
    /// The row it was under in its group, if any: it's drawn after that one.
    after: Option<String>,
    thread: Thread,
    /// It was an Inbox row.
    card: bool,
    height: f32,
    /// 1 drawn in full, 0 gone.
    left: crate::motion::Spring,
}

/// How far a row's text sits in from its rounded hover box, on both sides: headings and rows
/// line up on it at the left, the right-hand column at the right.
const ROW_INSET: f32 = look::ROW_INSET;
/// What "New thread here" takes from a project's name while the pointer's on its header (the
/// button lies over the count, `HOVER_BUTTON_RIGHT` in from the header's edge).
const HOVER_BUTTON: f32 = 18.;
const HOVER_BUTTON_RIGHT: f32 = 4.;
/// An open project's + at rest: there, faint, till the pointer comes to its header.
const QUIET_NEW: f32 = 0.45;

/// The least a project's name keeps beside why a thread is in the Inbox (it gives way first).
const PROJECT_MIN: f32 = 56.;

/// The Inbox's key among the live groups (no project id looks like it).
const INBOX: &str = "\u{0}inbox";
/// Study's sessions', after the projects (they're in none).
const STUDY: &str = "\u{0}study";
/// The "Projects" label's place among the live groups: over the first project's.
const PROJECTS_LABEL: &str = "live-projects-label";
/// What's only news in the Inbox (a turn cut short, a thread finished unread) on show before
/// "Show N more". What calls for the user never waits behind it.
const NEWS_SHOWN: usize = 5;
/// A project's quiet threads on show before "Show more" (unread ones and the open one always are).
const QUIET_SHOWN: usize = 3;
/// How long a pointer resting over the sidebar keeps its rows still (`Sidebar::moved_at`).
const HOLD_REST: std::time::Duration = std::time::Duration::from_secs(2);
/// A machine's quiet threads on show in Devices before "Show more".
const MACHINE_SHOWN: usize = 3;

/// A project's group in the live list as drawn: its rows top to bottom (thread ids), and whether
/// a "Show more" / "Show less" line closes it.
#[derive(Clone, Debug, PartialEq)]
struct LiveGroup {
    pid: String,
    rows: Vec<String>,
    footer: bool,
}

/// What a live group's header and footer say, worked out with its rows.
#[derive(Clone, Default)]
struct GroupInfo {
    name: String,
    folded: bool,
    open: bool,
    /// Quiet rows behind "Show more".
    more: usize,
    /// Everything it holds, shown or not: its header's count.
    total: usize,
}

/// The threads' standing among their sub-agents, as of the last render (`Sidebar::graph`).
#[derive(Default)]
struct Graph {
    /// Threads with sub-agents in Trek's lists.
    parents: HashSet<String>,
    /// `Workspace::waiting_on_sub_agents`, and `Machines::sub_agents_need_you`.
    needs: HashSet<String>,
    /// `Workspace::waiting_threads`, and `Machines::waiting`.
    waiting: HashSet<String>,
}

impl Sidebar {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        let project_search = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.observe(&workspace, |this, _, cx| {
                this.sync_clock(cx);
                cx.notify()
            }),
            // The cursor blinks and moves without an input event.
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |this, state, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.shown = None;
                    let q = state.read(cx).value().to_string();
                    this.workspace.update(cx, |ws, cx| ws.set_search(q, cx));
                }
            }),
        ];
        let mut subscriptions = subscriptions;
        subscriptions.push(cx.observe(&project_search, |_, _, cx| cx.notify()));
        subscriptions.push(cx.observe_window_activation(window, |this, window, cx| {
            this.active = window.is_window_active();
            // Gone to another app: nothing's under the pointer to hold still for.
            if !this.active {
                this.hovered = false;
                this.close_card(cx);
            }
            cx.notify();
        }));
        let mut this = Self {
            workspace,
            search,
            project_search,
            active: window.is_window_active(),
            open_projects: Default::default(),
            open_live_projects: Default::default(),
            collapsed_live: Default::default(),
            collapsed_settled: Default::default(),
            archived_open: false,
            filter_open: false,
            filter_gear_open: None,
            // TREK_OPEN_USAGE=1 opens the Usage card at launch, for design review.
            usage_open: std::env::var_os("TREK_OPEN_USAGE").is_some(),
            usage_picking: false,
            usage_refused: false,
            updater_open: false,
            // TREK_OPEN_AGENT_UPDATES=1 opens the agent updates card at launch, the same way.
            agent_updates_open: std::env::var_os("TREK_OPEN_AGENT_UPDATES").is_some(),
            _clock: None,
            graph: Graph::default(),
            finished: HashMap::new(),
            why: HashMap::new(),
            hovered: false,
            moved_at: None,
            width: trek_core::settings::DEFAULT_SIDEBAR_WIDTH,
            shown: None,
            shown_info: HashMap::new(),
            deferred: false,
            release: None,
            inbox_count: None,
            flip: Default::default(),
            ghosts: vec![],
            last_rows: HashMap::new(),
            was_searching: false,
            peek: Peek::new(cx),
            study_dir: trek_core::study::root(),
            _subscriptions: subscriptions,
        };
        this.sync_clock(cx);
        this
    }

    /// While the list is narrowed to one project (or to the chats with none), a line that says so
    /// and lets go of it.
    fn filter_note(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ws = self.workspace.read(cx);
        let filter = ws.project_filter.clone()?;
        let name = if filter == crate::workspace::NO_PROJECT {
            t!("sidebar-chats-without-project")
        } else {
            ws.project(&filter)?.name.clone()
        };
        let theme = cx.theme().clone();
        Some(
            h_flex()
                .id("filter-note")
                .test_support()
                .mx_2()
                .mb_1()
                .pl(px(ROW_INSET))
                .pr(px(4.))
                .h(px(24.))
                .gap(px(4.))
                .rounded(px(fluent::control(look::ROW_RADIUS)))
                .bg(theme.foreground.opacity(0.05))
                .text_size(px(look::META_SIZE))
                .text_color(theme.muted_foreground)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(t!("sidebar-only", name = name)),
                )
                .child(
                    ui::icon_button(
                        "filter-clear",
                        IconName::Close,
                        t!("sidebar-show-every-project"),
                    )
                    .xsmall()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.workspace.update(cx, |ws, cx| {
                            ws.project_filter = None;
                            cx.notify();
                        });
                        this.thaw(cx);
                    })),
                )
                .into_any_element(),
        )
    }

    /// Clear the search and give the keys back to the main area.
    fn end_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search.read(cx).value().is_empty() {
            self.search
                .update(cx, |input, cx| input.set_value("", window, cx));
            // Setting the text isn't a change the field reports.
            self.workspace
                .update(cx, |ws, cx| ws.set_search(String::new(), cx));
        }
        self.workspace
            .update(cx, |_, cx| cx.emit(WorkspaceEvent::FocusComposer));
    }

    /// Put the keys in the search field, for tests.
    #[cfg(any(test, feature = "test-support"))]
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.update(cx, |input, cx| input.focus(window, cx));
    }

    /// The pointer came onto the sidebar or left it. Leaving shows what changed while it was there.
    fn hover_changed(&mut self, hovered: bool, cx: &mut Context<Self>) {
        self.hovered = hovered;
        if hovered {
            // The headers' "Archive finished" is worked out from here on.
            cx.notify();
        } else {
            self.moved_at = None;
            if self.deferred {
                cx.notify();
            }
        }
    }

    /// The pointer moved over the sidebar: it's in use there, so the rows hold still for it.
    fn pointer_moved(&mut self, cx: &mut Context<Self>) {
        self.moved_at = Some(cx.background_executor().now());
    }

    /// Whether the rows hold still now: the pointer is over them, or on the card beside one,
    /// and has moved there lately.
    fn holding(&self, cx: &App) -> bool {
        let now = cx.background_executor().now();
        (self.hovered || self.peek.in_use())
            && self
                .moved_at
                .is_some_and(|at| now.saturating_duration_since(at) < HOLD_REST)
    }

    /// Rows are held for a pointer that may come to rest: redraw once it has rested `HOLD_REST`,
    /// so what changed shows without waiting for it to leave.
    fn release_when_rested(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.moved_at.map(|at| at + HOLD_REST) else {
            return;
        };
        if self.release.as_ref().is_some_and(|(when, _)| *when == at) {
            return;
        }
        let wait = at.saturating_duration_since(cx.background_executor().now());
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                this.release = None;
                cx.notify();
            });
        });
        self.release = Some((at, task));
    }

    /// How far the row for `key` (a thread id) is drawn from its place right now, while it
    /// slides there.
    #[cfg(any(test, feature = "test-support"))]
    pub fn row_offset(&self, key: &str, cx: &App) -> Option<f32> {
        self.flip.borrow().offset(key, crate::motion::now(cx))
    }

    /// The Inbox header's count as last drawn (`None`: no Inbox).
    #[cfg(any(test, feature = "test-support"))]
    pub fn inbox_count(&self) -> Option<usize> {
        self.inbox_count
    }

    /// Each live row's band as last drawn and as painted (cut back off the rows over it), top to
    /// bottom, by key: no two painted bands overlap (`motion::Flip::painted_bands`).
    #[cfg(any(test, feature = "test-support"))]
    pub fn painted_bands(&self) -> Vec<(String, crate::motion::Span, crate::motion::Span)> {
        self.flip
            .borrow()
            .painted_bands()
            .into_iter()
            .map(|(key, drawn, painted)| (key.to_string(), drawn, painted))
            .collect()
    }

    /// The threads whose rows are fading away.
    #[cfg(any(test, feature = "test-support"))]
    pub fn ghosts(&self) -> Vec<String> {
        self.ghosts.iter().map(|g| g.id.clone()).collect()
    }

    fn set_filter_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.filter_open = open;
        // Closing the filter takes its gear menu away without the menu saying so.
        if !open {
            self.filter_gear_open = None;
        }
        cx.notify();
    }

    /// The sidebar went out of sight: its filter goes with it, as its gear menu already has.
    pub(crate) fn close_filter(&mut self, cx: &mut Context<Self>) {
        if self.filter_open {
            self.set_filter_open(false, cx);
        }
    }

    /// Let go of the held rows: what the user just did here shows at once.
    fn thaw(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        cx.notify();
    }

    fn sync_clock(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let running = ws.any_turn_running() || ws.machines.any_at_work();
        if self
            ._clock
            .as_ref()
            .is_some_and(|(fast, _)| *fast == running)
        {
            return;
        }
        let every = std::time::Duration::from_secs(if running { 1 } else { 60 });
        self._clock = Some((
            running,
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(every).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }),
        ));
    }

    fn top(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let filtering = self.workspace.read(cx).project_filter.is_some();
        let filter_open = self.filter_open;
        let this = cx.entity();
        let filter = Popover::new("project-filter")
            .anchor(Anchor::TopLeft)
            .appearance(false)
            .open(filter_open)
            .overlay_closable(self.filter_gear_open.is_none())
            .on_open_change(cx.listener(|this, open: &bool, _, cx| this.set_filter_open(*open, cx)))
            .trigger(
                ui::icon_button("filter-projects", IconName::Folder, t!("sidebar-filter"))
                    .selected(filtering),
            )
            .content(move |_, _, cx| this.update(cx, |this, cx| this.project_menu(cx)));
        let add = ui::icon_button(
            "add-project",
            crate::assets::Lucide::FolderPlus,
            t!("sidebar-add-project"),
        )
        .dropdown_menu_with_anchor(Anchor::TopLeft, {
            let ws = self.workspace.clone();
            let sidebar = cx.entity();
            move |menu, _, _| {
                let ws2 = ws.clone();
                let ws = ws.clone();
                let sb = sidebar.clone();
                menu.min_w(px(200.))
                    .item(
                        PopupMenuItem::new(t!("sidebar-open-folder"))
                            .icon(IconName::FolderOpen)
                            .on_click(move |_, _, cx| ws.update(cx, |ws, cx| ws.open_folder(cx))),
                    )
                    .item(
                        PopupMenuItem::new(t!("sidebar-clone"))
                            .icon(IconName::Github)
                            .on_click(move |_, window, cx| {
                                let ws = sb.read(cx).workspace.clone();
                                crate::clone_dialog::open(ws, window, cx)
                            }),
                    )
                    .separator()
                    .item(
                        PopupMenuItem::new(t!("sidebar-new-without-project"))
                            .icon(crate::icons::Mark::NewThread)
                            .on_click({
                                let ws = ws2.clone();
                                move |_, _, cx| {
                                    ws.update(cx, |ws, cx| {
                                        ws.navigate(Route::Draft { project: None }, cx)
                                    })
                                }
                            }),
                    )
            }
        });
        let ws = self.workspace.read(cx);
        let at_basecamp = ws.route == Route::Basecamp;
        let waiting = ws.ready_for_review().len();
        let basecamp = ui::nav_row(
            "open-basecamp",
            Icon::new(crate::icons::Mark::Basecamp),
            t!("sidebar-basecamp"),
            None,
            at_basecamp,
            cx,
        )
        .test_support()
        .when(waiting > 0, |el| {
            el.child(
                div()
                    .text_size(to_rems(text::META))
                    .text_color(theme.muted_foreground)
                    .child(waiting.to_string()),
            )
        })
        .tip(crate::keys::shared(&t!("sidebar-basecamp-tip")))
        .on_click(cx.listener(|this, _, _, cx| {
            this.workspace
                .update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx))
        }));
        let at_notes = self.workspace.read(cx).route == Route::Notes;
        let notes = ui::nav_row(
            "open-notes",
            Icon::new(crate::icons::Mark::Notes),
            t!("sidebar-notes"),
            None,
            at_notes,
            cx,
        )
        .test_support()
        .tip(crate::keys::shared(
            &t!("sidebar-notes-tip"), // keys::shared
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.workspace
                .update(cx, |ws, cx| ws.navigate(Route::Notes, cx))
        }));
        let designs = ui::nav_row(
            "open-designs",
            Icon::new(crate::assets::Lucide::AppWindow),
            "Designs",
            None,
            self.workspace.read(cx).route == Route::Designs,
            cx,
        )
        .test_support()
        .on_click(cx.listener(|this, _, _, cx| {
            this.workspace
                .update(cx, |ws, cx| ws.navigate(Route::Designs, cx))
        }));
        let at_study = matches!(
            self.workspace.read(cx).route,
            Route::Study | Route::StudyPage(_)
        );
        let study = ui::nav_row(
            "open-study",
            Icon::new(crate::icons::Mark::Study),
            t!("mark-study"),
            None,
            at_study,
            cx,
        )
        .test_support()
        .tip(crate::keys::shared(
            &t!("sidebar-study-tip"), // keys::shared
        ))
        .on_click(cx.listener(|this, _, _, cx| {
            this.workspace
                .update(cx, |ws, cx| ws.navigate(Route::Study, cx))
        }));
        let at_bots = self.workspace.read(cx).route == Route::Bots;
        let bots_waiting = self.workspace.read(cx).bots_needing_you();
        let bots = ui::nav_row(
            "open-bots",
            Icon::new(crate::icons::Mark::Bots),
            t!("sidebar-bots"),
            None,
            at_bots,
            cx,
        )
        .test_support()
        .when(bots_waiting > 0, |el| {
            // Ember: a bot needs you (one colour for it on every surface).
            el.aria_label(t!("sidebar-bots-waiting", bots_waiting = bots_waiting))
                .child(
                    div()
                        .id("bots-needing-you")
                        .test_support()
                        .text_size(to_rems(text::META))
                        .text_color(crate::palette::needs_you_text(cx))
                        .child(bots_waiting.to_string()),
                )
        })
        .tip(crate::keys::shared(
            &t!("sidebar-bots-tip"), // keys::shared
        ))
        .on_click(
            cx.listener(|this, _, _, cx| this.workspace.update(cx, |ws, cx| ws.open_bots(cx))),
        );
        v_flex()
            .child(
                h_flex()
                    .px_3()
                    .pt_1()
                    .pb_2()
                    .gap(px(2.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            // Escape ends a search: the text goes and the keys go back to the
                            // composer (or whatever the main area takes them with).
                            .capture_action(cx.listener(|this, _: &Escape, window, cx| {
                                cx.stop_propagation();
                                this.end_search(window, cx);
                            }))
                            .child(
                                Input::new(&self.search)
                                    .small()
                                    .appearance(false)
                                    .cleanable(true)
                                    .prefix(
                                        Icon::new(IconName::Search)
                                            .small()
                                            .text_color(theme.muted_foreground),
                                    ),
                            ),
                    )
                    .child(filter)
                    .child(add)
                    .child(
                        ui::icon_button(
                            "new-thread",
                            crate::icons::Mark::NewThread,
                            t!("sidebar-new-thread-tip"), // icon_button( localizes
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.new_thread(cx))
                        })),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .pb_1()
                    .child(basecamp)
                    .child(notes)
                    .child(designs)
                    .child(study)
                    .child(bots)
                    .children(crate::plugins::render::slot(
                        trek_core::plugins::Slot::SidebarTop,
                        &self.plugin_place(cx),
                        cx,
                    ))
                    .children(crate::plugins::sidebar_pages(&self.workspace, cx)),
            )
    }

    /// What plugins in the sidebar are drawn for: the main window's thread and project.
    fn plugin_place(&self, cx: &App) -> crate::plugins::render::Place {
        let ws = self.workspace.read(cx);
        let thread = ws.focused_thread().map(str::to_string);
        let project = thread
            .as_deref()
            .and_then(|id| ws.thread(id))
            .and_then(|t| t.cwd.clone());
        crate::plugins::render::Place {
            thread,
            project,
            ..crate::plugins::render::Place::of(&self.workspace)
        }
    }

    fn project_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let q = self.project_search.read(cx).value().to_lowercase();
        let current = ws.project_filter.clone();
        let projects: Vec<(String, String, String, std::path::PathBuf)> = ws
            .workspace_projects()
            .into_iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.remote
                        .as_deref()
                        .is_some_and(|r| r.to_lowercase().contains(&q))
            })
            .map(|p| (p.id.clone(), p.name.clone(), p.label(), p.path.clone()))
            .collect();
        fn pick(
            id: Option<String>,
            cx: &mut Context<Sidebar>,
        ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
            cx.listener(move |this: &mut Sidebar, _: &ClickEvent, _, cx| {
                let id = id.clone();
                this.workspace.update(cx, |ws, cx| {
                    ws.project_filter = id;
                    cx.notify();
                });
                this.set_filter_open(false, cx);
                this.thaw(cx);
            })
        }
        /// An item of a project's gear menu: it closes the filter, then does `act`.
        fn gear_item(
            sidebar: &WeakEntity<Sidebar>,
            label: impl Into<SharedString>,
            act: impl Fn(&mut App) + 'static,
        ) -> PopupMenuItem {
            let sidebar = sidebar.clone();
            PopupMenuItem::new(label).on_click(move |_, _, cx| {
                let _ = sidebar.update(cx, |this, cx| this.set_filter_open(false, cx));
                act(cx)
            })
        }
        ui::menu_surface(cx)
            .w(px(280.))
            .child(
                div().px(px(6.)).pb(px(4.)).child(
                    Input::new(&self.project_search).small().prefix(
                        Icon::new(IconName::Search)
                            .small()
                            .text_color(theme.muted_foreground),
                    ),
                ),
            )
            .child(
                ui::menu_row("pf-all", current.is_none(), cx)
                    .child(Icon::new(IconName::Folder).xsmall())
                    .child(t!("sidebar-all-projects"))
                    .on_click(pick(None, cx)),
            )
            .child(
                ui::menu_row(
                    "pf-none",
                    current.as_deref() == Some(crate::workspace::NO_PROJECT),
                    cx,
                )
                .child(Icon::new(crate::assets::Lucide::MessageSquare).xsmall())
                .child(t!("sidebar-no-project"))
                .on_click(pick(Some(crate::workspace::NO_PROJECT.to_string()), cx)),
            )
            .child(
                v_flex()
                    .id("pf-list")
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .children(projects.into_iter().map(|(id, name, label, path)| {
                        // The repo after the name is quieter than it.
                        let repo = label
                            .strip_prefix(name.as_str())
                            .is_some_and(|rest| rest.starts_with("  ·  "))
                            .then(|| (name.len()..label.len(), theme.muted_foreground.into()));
                        let label = StyledText::new(label).with_highlights(repo);
                        let (ws, sidebar, gear_id) =
                            (self.workspace.clone(), cx.weak_entity(), id.clone());
                        ui::menu_row(
                            SharedString::from(format!("pf-{id}")),
                            current.as_ref() == Some(&id),
                            cx,
                        )
                        .group("pf-row")
                        .child(ui::project_badge(
                            &name,
                            &self.workspace.read(cx).project_look(&path),
                            cx,
                        ))
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .child(
                            gpui_kit::component::button::Button::new(SharedString::from(format!(
                                "pf-gear-{id}"
                            )))
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::Settings).text_color(theme.muted_foreground))
                            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                                let (p1, p2, ws2, ws3, id) = (
                                    path.clone(),
                                    path.clone(),
                                    ws.clone(),
                                    ws.clone(),
                                    gear_id.clone(),
                                );
                                menu.item(gear_item(&sidebar, t!("sidebar-new-here"), move |cx| {
                                    let project = Some(p2.clone());
                                    ws2.update(cx, |ws, cx| {
                                        ws.navigate(Route::Draft { project }, cx)
                                    })
                                }))
                                .item(gear_item(
                                    &sidebar,
                                    t!("platform-show-in-file-manager"),
                                    move |cx| cx.reveal_path(&p1),
                                ))
                                .item(gear_item(
                                    &sidebar,
                                    t!("sidebar-project-settings"),
                                    move |cx| {
                                        let id = Some(id.clone());
                                        ws3.update(cx, |ws, cx| ws.open_project_settings(id, cx))
                                    },
                                ))
                            })
                            .on_open_change({
                                let id = id.clone();
                                cx.listener(move |this, open: &bool, _, cx| {
                                    if *open {
                                        this.filter_gear_open = Some(id.clone());
                                    } else if this.filter_gear_open.as_ref() == Some(&id) {
                                        this.filter_gear_open = None;
                                    }
                                    cx.notify();
                                })
                            }),
                        )
                        .on_click(pick(Some(id.clone()), cx))
                    })),
            )
            .into_any_element()
    }

    /// Why a thread is in the Inbox, for its row's second line: the words its alert used, in its
    /// run state's colour (its mark is in the state column), with the way back for a turn a quit
    /// cut short and the offer to send failing checks to its agent. A row held in its place under
    /// the pointer after its thread stopped needing anything says where it stands now, or nothing.
    fn status(&self, t: &Thread, cx: &App) -> (Mark, Option<AnyElement>) {
        let theme = cx.theme();
        let ws = self.workspace.read(cx);
        // The words alone: the mark that goes with them is in the row's state column.
        let words = |id: String, color: Hsla, text: String| {
            div()
                .id(SharedString::from(id))
                .test_support()
                .min_w_0()
                .truncate()
                .text_color(color)
                .child(text)
                .into_any_element()
        };
        // An action on the row itself: it does its one thing, and the row doesn't open.
        let action =
            |id: String, label: String, f: fn(&mut Workspace, &str, &mut Context<Workspace>)| {
                let (ws, tid) = (self.workspace.clone(), t.id.clone());
                div()
                    .id(SharedString::from(id))
                    .test_support()
                    .flex_none()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme.foreground)
                    .cursor_pointer()
                    .hover(|s| s.underline())
                    .child(label)
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        ws.update(cx, |ws, cx| f(ws, &tid, cx));
                    })
            };
        // Cut off by a quit: what became of it, and on the row itself the way back.
        if let Some(offer) = ws.interrupted_offer(&t.id) {
            use crate::workspace::resume::ResumeState;
            let row = |state: AnyElement, label: Option<String>| {
                h_flex()
                    .min_w_0()
                    .gap(px(6.))
                    .child(state)
                    .children(label.map(|label| {
                        action(format!("inbox-resume-{}", t.id), label, |ws, id, cx| {
                            ws.resume_interrupted(id, cx)
                        })
                    }))
                    .into_any_element()
            };
            let id = format!("inbox-interrupted-{}", t.id);
            match (&offer.state, offer.turn.waiting) {
                (ResumeState::Offered, false) => {
                    return (
                        Mark::NeedsYou,
                        Some(row(
                            words(
                                id,
                                palette::needs_you_text(cx),
                                t!("sidebar-interrupted").into(),
                            ),
                            Some(t!("sidebar-resume")),
                        )),
                    );
                }
                (ResumeState::Offered, true) => {
                    return (
                        Mark::NeedsYou,
                        Some(words(
                            id,
                            palette::needs_you_text(cx),
                            t!("sidebar-waiting-for-you").into(),
                        )),
                    );
                }
                (ResumeState::Resuming, _) => {
                    return (
                        Mark::Working,
                        Some(words(
                            id,
                            palette::working(cx),
                            t!("sidebar-resuming").into(),
                        )),
                    );
                }
                (ResumeState::Failed(_), _) => {
                    return (
                        Mark::Failed,
                        Some(row(
                            words(id, palette::failed(cx), t!("sidebar-not-resumed").into()),
                            Some(t!("sidebar-retry")),
                        )),
                    );
                }
                (ResumeState::Going, _) => {}
            }
        }
        // Why it needs the user, after the offer above: that one comes with the way back.
        if let Some(why) = self.why.get(&t.id) {
            // Failing checks come with theirs too.
            if matches!(why, Why::Checks(_)) {
                let offer = ws.pr_checks_offer(&t.id);
                let sending = offer.as_ref().is_some_and(|o| o.sending);
                let line = offer.map_or_else(|| why.words(), |o| o.inbox_words());
                let line = line.shown().into_owned();
                return (
                    Mark::Failed,
                    Some(
                        h_flex()
                            .min_w_0()
                            .gap(px(6.))
                            .child(words(
                                format!("inbox-checks-failed-{}", t.id),
                                palette::failed(cx),
                                line,
                            ))
                            .when(!sending, |el| {
                                el.child(action(
                                    format!("inbox-send-checks-{}", t.id),
                                    t!("sidebar-send-to-agent"),
                                    |ws, id, cx| ws.pr_checks_send(id, cx),
                                ))
                            })
                            .into_any_element(),
                    ),
                );
            }
            return Self::why_line(t, why, cx);
        }
        // Held in place after it stopped needing anything: where it stands now.
        if t.run_state == RunState::Idle && self.graph.waiting.contains(&t.id) {
            return (
                Mark::Working,
                Some(words(
                    format!("inbox-waiting-{}", t.id),
                    palette::working(cx),
                    t!("sidebar-waiting-on-sub-agents").into(),
                )),
            );
        }
        match t.run_state {
            RunState::Working => (
                Mark::Working,
                Some(words(
                    format!("inbox-working-{}", t.id),
                    palette::working(cx),
                    t!("mark-working").into(),
                )),
            ),
            // A machine out of reach: its thread as it last was, with nothing to say what for.
            RunState::NeedsYou => (
                Mark::NeedsYou,
                Some(words(
                    format!("inbox-needs-{}", t.id),
                    palette::needs_you_text(cx),
                    t!("mark-needs-you").into(),
                )),
            ),
            RunState::Failed => (
                Mark::Failed,
                Some(words(
                    format!("inbox-failed-{}", t.id),
                    palette::failed(cx),
                    t!("mark-failed").into(),
                )),
            ),
            RunState::Idle if t.is_unseen() => (Mark::Unread, None),
            RunState::Idle => (Mark::None, None),
        }
    }

    /// Why a thread needs the user, on its Inbox row's second line: the words its alert used, in
    /// its run state's colour (its mark is in the state column); emerald for what only finished.
    /// Words too long for the row end in an ellipsis; the tooltip has them in full.
    fn why_line(t: &Thread, why: &Why, cx: &App) -> (Mark, Option<AnyElement>) {
        let (key, color) = match why {
            Why::Failed(_) | Why::Checks(_) => ("failed", palette::failed(cx)),
            Why::SubAgent => ("sub-needs", palette::needs_you_text(cx)),
            Why::Finished => ("finished", palette::emerald(cx)),
            Why::CutShort => ("cut-short", palette::needs_you_text(cx)),
            Why::Offline => ("offline", palette::caution(cx)),
            _ => ("needs", palette::needs_you_text(cx)),
        };
        (
            Self::why_mark(why),
            Some(
                div()
                    .id(SharedString::from(format!("inbox-{key}-{}", t.id)))
                    .test_support()
                    .min_w_0()
                    .truncate()
                    .text_color(color)
                    .child(why.shown())
                    .into_any_element(),
            ),
        )
    }

    /// The mark of what a thread needs the user for, on its row and on its card.
    fn why_mark(why: &Why) -> Mark {
        match why {
            Why::Failed(_) | Why::Checks(_) => Mark::Failed,
            Why::Finished => Mark::Unread,
            Why::Offline => Mark::Offline,
            _ => Mark::NeedsYou,
        }
    }

    /// How long `t` has been at it: its turn, or its wait for its sub-agents once that's over. A
    /// machine's thread not open here counts from when its row says it started.
    fn at_it_for(&self, t: &Thread, cx: &App) -> Option<std::time::Duration> {
        let ws = self.workspace.read(cx);
        if t.run_state == RunState::Working {
            (ws.live.get(&t.id).and_then(|l| l.turn_started))
                .map(|s| s.elapsed())
                .or_else(|| ws.machines.working_for(&t.id))
        } else {
            (ws.waiting_on(&t.id).iter().map(|w| w.elapsed).max())
                .or_else(|| ws.machines.waited_for(&t.id))
        }
    }

    /// The small icons of `t`'s row that there's room for: beside `title`, and `last`, which ends
    /// its line. `in_front` is its mark, and `listed_apart` whether a header over it names its
    /// computer. `no_folder`: [`look::no_folder`].
    #[allow(clippy::too_many_arguments)]
    fn icons(
        &self,
        t: &Thread,
        kids: &[Worker],
        in_front: Mark,
        listed_apart: bool,
        no_folder: bool,
        title: &str,
        last: Option<&str>,
        cx: &App,
    ) -> look::Icons {
        let ws = self.workspace.read(cx);
        let mut agents = vec![];
        for kid in kids {
            if !agents.contains(&kid.agent) {
                agents.push(kid.agent.clone());
            }
        }
        let place = match (&t.worktree, ws.pr_checks.open_pr(&t.id)) {
            (Some(wt), _) if no_folder => Some(look::Place::NoFolder(t!(
                "worktree-folder-gone",
                branch = &wt.branch
            ))),
            (_, Some((number, state))) => {
                let words = match number {
                    Some(n) => t!("row-pull-request-number", number = format!("#{n}")),
                    None => t!("row-pull-request"),
                };
                Some(look::Place::PullRequest(format!(
                    "{words} · {}",
                    state.shown()
                )))
            }
            (Some(wt), None) => Some(look::Place::Worktree(t!(
                "worktree-off",
                branch = &wt.branch,
                base = &wt.base
            ))),
            (None, None) => None,
        };
        let computer = match crate::machines::split_id(&t.id) {
            Some(_) if listed_apart => None,
            Some((host, _)) => ws.machines.get(host).map(|m| m.entry.name.as_str()),
            None => ws.carried_to(&t.id),
        };
        let icons = look::Icons {
            pinned: t.pinned_at.is_some() && in_front != Mark::Pinned,
            agents,
            one_logo: false,
            helpers: kids.len(),
            place,
            computer: computer.map(|name| t!("row-on-computer", machine = name)),
            unsent: ws.left_unsent(&t.id),
        };
        // The row's own margins and insets, its state column and the gaps.
        let around = 16. + 2. * look::ROW_INSET + look::MARK_W + 2. * look::MARK_GAP;
        let last = last.map_or(0., |l| look::trailing_width(l) + look::ICON_GAP);
        icons.fit(self.width - around - look::title_keeps(title) - last)
    }

    /// While searching, the message that put a thread in the list when its title didn't match.
    fn content_hit(&self, t: &Thread, cx: &App) -> Option<SearchHit> {
        let ws = self.workspace.read(cx);
        let q = ws.search.trim().to_lowercase();
        if q.is_empty() {
            return None;
        }
        ws.search_results.content_hit(&q, t).cloned()
    }

    /// Open a thread from the list; a thread found by its messages opens at the match.
    fn open(&mut self, id: String, hit: Option<SearchHit>, cx: &mut Context<Self>) {
        // A thread with a window of its own: that window comes forward, rather than the thread
        // opening a second time in this one.
        if hit.is_none() && self.workspace.read(cx).thread_windows.contains_key(&id) {
            crate::thread_window::open(self.workspace.clone(), &id, cx);
            return;
        }
        self.workspace.update(cx, |ws, cx| match &hit {
            Some(hit) => ws.open_hit(hit, cx),
            None => ws.navigate(Route::Thread(id), cx),
        })
    }

    /// The matching words of a content hit, on one quiet line.
    fn hit_line(hit: &SearchHit, cx: &App) -> Div {
        let (text, ranges) = ui::lead_to_match(&hit.snippet, &hit.ranges, 12);
        div()
            .min_w_0()
            .truncate()
            .text_size(px(text::LABEL))
            .text_color(cx.theme().muted_foreground)
            .child(ui::match_text(&text, &ranges, cx))
    }

    /// What `t` has at work: its sub-agents (Trek's, and its agent's own, in its turn or working
    /// in the background), and what else its agent runs in the background.
    pub fn at_work(&self, t: &Thread, cx: &App) -> Work {
        let ws = self.workspace.read(cx);
        // One list of what's at work, as the thread, the working bar and the phone show it.
        let workers = ws
            .sub_agents_of(&t.id, self.graph.parents.contains(&t.id))
            .into_iter()
            .map(|a| {
                let asks = a.child.as_deref().and_then(|c| ws.asks(c));
                Worker::new(a, asks)
            })
            .collect();
        let jobs = if crate::machines::is_remote(&t.id) {
            let tasks = ws.machines.background_tasks(&t.id);
            if tasks.is_empty() {
                // An older Trek there gives the titles alone.
                ws.machines
                    .background(&t.id)
                    .iter()
                    .map(|title| Job {
                        title: title.clone(),
                        kind: trek_agents::BackgroundKind::Shell,
                        elapsed: None,
                    })
                    .collect()
            } else {
                crate::machines::background_of(tasks, &[])
                    .into_iter()
                    .map(|b| Job {
                        elapsed: Some(b.started.elapsed()),
                        title: b.task.title,
                        kind: b.task.kind,
                    })
                    .collect()
            }
        } else {
            ws.live
                .get(&t.id)
                .map(|l| {
                    l.background_work()
                        .map(|b| Job {
                            title: b.task.title.clone(),
                            kind: b.task.kind,
                            elapsed: Some(b.started.elapsed()),
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        Work { workers, jobs }
    }

    /// Who runs `t`: "Claude Code · Opus 5.5" (a machine's thread as the machine names its model).
    fn runs(&self, t: &Thread, cx: &App) -> String {
        let ws = self.workspace.read(cx);
        let provider = t.agent.display_name();
        let model = ws
            .machines
            .model_label(&t.id)
            .unwrap_or_else(|| ws.model_label(t));
        if model == provider {
            provider
        } else {
            format!("{provider} · {model}")
        }
    }

    /// A thread in the Inbox, on two lines: its mark (ember or red for what needs the user,
    /// emerald for what finished unread), its title in bold and how long ago, then why it's here
    /// in its alert's words and its project ("Finished · Trek").
    fn inbox_row(
        &self,
        t: &Thread,
        project: &str,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let work = self.at_work(t, cx);
        let kids = work.workers.clone();
        let no_folder = look::no_folder(t);
        let card = self.thread_card(t, work, no_folder, cx);
        let (mark, words) = self.status(t, cx);
        // Waiting for the connection: its words say so, and its pin can have the front.
        let in_front = match mark {
            Mark::Offline if t.pinned_at.is_some() => Mark::Pinned,
            Mark::Offline => Mark::None,
            mark => mark,
        };
        let state_id = SharedString::from(format!("inbox-state-{}", t.id));
        // Regular weight, as every title in the sidebar: only one the user hasn't read is heavier.
        let unread = mark == Mark::Unread
            || (t.is_unseen()
                && !matches!(&self.workspace.read(cx).route, Route::Thread(open) if *open == t.id));
        let id = t.id.clone();
        let shown_title = if look::is_study(t, &self.study_dir) {
            look::study_title(&t.title).0.to_string()
        } else {
            t.title.clone()
        };
        // Its time is on the second line, so the first ends with its icons.
        let icons = (self.icons(t, &kids, in_front, false, no_folder, &shown_title, None, cx))
            .then("inbox", &t.id, None, cx);
        let title = h_flex()
            .h(px(20.))
            .gap(px(look::MARK_GAP))
            .child(look::mark(Some(state_id), in_front, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(unread, |el| el.font_weight(FontWeight::MEDIUM))
                    .child(ui::title_text(
                        SharedString::from(format!("inbox-title-{}", t.id)),
                        &shown_title,
                        self.workspace.read(cx).title_reveal(&t.id),
                        theme.foreground,
                        cx,
                    )),
            )
            .children(icons);
        // Why it's here, then where it's from. The project gives way first, down to a few letters
        // ("· FMCET M…"): why is what the row is for.
        let says_why = words.is_some();
        let place = h_flex()
            .h(px(16.))
            .pl(px(look::MARK_W + look::MARK_GAP))
            .gap(px(4.))
            .min_w_0()
            .text_size(px(look::META_SIZE))
            .children(words)
            .child(
                div()
                    .when(says_why, |el| el.min_w(px(PROJECT_MIN)).flex_shrink(100.))
                    .when(!says_why, |el| el.min_w_0())
                    .truncate()
                    .text_color(look::secondary_in(selected, cx))
                    .child(if says_why {
                        format!("· {project}")
                    } else {
                        project.to_string()
                    }),
            )
            .child(div().flex_1())
            .child(look::trailing(
                Some(format!("inbox-time-{}", t.id)),
                time::relative(t.updated_at),
                look::secondary_in(selected, cx),
            ));
        let inset = look::ROW_INSET - look::INBOX_BORDER - look::INBOX_ROW_MX;
        let row = v_flex()
            .id(SharedString::from(format!("inbox-{}", t.id)))
            .keyboard_reachable(cx)
            .arrow_walk()
            .test_support()
            .relative()
            .mx(px(look::INBOX_ROW_MX))
            .pl(px(inset))
            .pr(px(inset))
            .pt(px(4.))
            .pb(px(6.))
            .gap(px(2.))
            .rounded(px(fluent::control(look::ROW_RADIUS)))
            .cursor_pointer()
            .text_size(px(look::TITLE_SIZE))
            .when(selected, |el| el.bg(look::chosen_row(cx)))
            .when(!selected, |el| {
                el.hover(|s| s.bg(theme.list_hover))
                    .active(|s| s.bg(theme.list_active))
            })
            .children(fluent::selection_bar(selected, cx))
            .child(title)
            .child(place)
            .map(|el| self.with_card(el, &t.id, &card, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.open(id.clone(), None, cx)));
        let row = self.draggable(row, t, cx);
        self.with_menu(row, t, cx).into_any_element()
    }

    /// Codex-style compact row for settled history, dimmer than live work's, its age in the
    /// right-hand column. One whose sub-agents or background work are still going (settled, it
    /// stays here, as a working thread would) has a quiet dot in its state column, and its card
    /// names them; a Study session has its cap.
    fn line(&self, t: &Thread, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let id = t.id.clone();
        let hit = self.content_hit(t, cx);
        // Only a thread that ran in this process can have anything going.
        let work = if self.workspace.read(cx).live.contains_key(&t.id) {
            self.at_work(t, cx)
        } else {
            Work::default()
        };
        let study = look::is_study(t, &self.study_dir);
        let mark = if !work.is_empty() {
            Mark::Background
        } else if study {
            Mark::Study
        } else {
            Mark::None
        };
        let kids = work.workers.clone();
        let mark_id = SharedString::from(format!("line-at-work-{}", t.id));
        let no_folder = look::no_folder(t);
        let card = self.thread_card(t, work, no_folder, cx);
        let shown_title = if study {
            look::study_title(&t.title).0.to_string()
        } else {
            t.title.clone()
        };
        let when = time::relative(t.updated_at);
        let icons = self.icons(
            t,
            &kids,
            mark,
            true,
            no_folder,
            &shown_title,
            Some(&when),
            cx,
        );
        let last = look::trailing(
            Some(format!("line-time-{}", t.id)),
            when,
            theme.muted_foreground,
        );
        let title = h_flex()
            .h(px(look::LINE_H))
            .gap(px(look::MARK_GAP))
            .child(look::mark(Some(mark_id), mark, cx))
            .child(div().flex_1().min_w_0().child(ui::title_text(
                SharedString::from(format!("line-title-{}", t.id)),
                &shown_title,
                self.workspace.read(cx).title_reveal(&t.id),
                if selected {
                    theme.foreground
                } else {
                    theme.foreground.opacity(look::SETTLED)
                },
                cx,
            )))
            .children(icons.then("line", &t.id, Some(last), cx));
        let row = v_flex()
            .id(SharedString::from(format!("line-{}", t.id)))
            .keyboard_reachable(cx)
            .arrow_walk()
            .test_support()
            .relative()
            .mx_2()
            .px(px(ROW_INSET))
            .rounded(px(fluent::control(look::ROW_RADIUS)))
            .cursor_pointer()
            .text_size(px(look::TITLE_SIZE))
            .when(selected, |el| el.bg(look::chosen_row(cx)))
            .when(!selected, |el| {
                el.hover(|s| s.bg(theme.list_hover))
                    .active(|s| s.bg(theme.list_active))
            })
            .children(fluent::selection_bar(selected, cx))
            .child(title)
            .when_some(hit.clone(), |el, h| {
                el.child(
                    Self::hit_line(&h, cx)
                        .pl(px(look::MARK_W + look::MARK_GAP))
                        .mt(px(-5.)) // scale: ok, up against the title
                        .pb(px(6.)),
                )
            })
            .map(|el| self.with_card(el, &t.id, &card, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.open(id.clone(), hit.clone(), cx)));
        let row = self.draggable(row, t, cx);
        self.with_menu(row, t, cx).into_any_element()
    }

    /// A thread in its project (in Study, on its device), on one line. In the state column, how it
    /// stands: the blue loader while it's at work (its turn, its sub-agents, a resume), ember or
    /// red for a turn a quit cut off, a sky dot while only its background work runs, an emerald
    /// check while unread; quiet, its pin or clock, or Study's cap. Then its title (full strength
    /// while at work, open or unread; medium while unread), its small icons (`look::Icons`), and
    /// the right-hand column: how long it's been at work in the ink, the way back after a quit,
    /// "Paused" at a usage limit, a session's kind, or how long ago it last changed.
    fn live_line(&self, t: &Thread, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        use crate::workspace::resume::ResumeState;
        /// Where a turn a quit cut off stands.
        enum Offer {
            Resume,
            Waiting,
            Resuming,
            Retry,
        }
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let id = t.id.clone();
        let hit = self.content_hit(t, cx);
        let work = self.at_work(t, cx);
        let kids = work.workers.clone();
        let unseen = t.is_unseen();
        let snoozed = t
            .snoozed_until
            .is_some_and(|u| u > trek_core::store::now_ms());
        let paused = (t.paused.as_ref()).filter(|_| t.run_state == RunState::Idle);
        let waiting = t.run_state == RunState::Idle && self.graph.waiting.contains(&t.id);
        let study = look::is_study(t, &self.study_dir);
        let (shown_title, kind) = if study {
            let (title, kind) = look::study_title(&t.title);
            (title.to_string(), kind)
        } else {
            (t.title.clone(), None)
        };
        let offer = ws
            .interrupted_offer(&t.id)
            .and_then(|o| match (&o.state, o.turn.waiting) {
                (ResumeState::Offered, false) => Some(Offer::Resume),
                (ResumeState::Offered, true) => Some(Offer::Waiting),
                (ResumeState::Resuming, _) => Some(Offer::Resuming),
                (ResumeState::Failed(_), _) => Some(Offer::Retry),
                (ResumeState::Going, _) => None,
            });
        let resuming = matches!(offer, Some(Offer::Resuming));
        // One mark for how it stands: what's running first, then what's asked of the user, then
        // news, then where the user put it, then what it is. Its name in the row's ids goes with
        // it. A pause says so in words at the right, and not here too.
        let (mark, named) = if t.run_state == RunState::Working || waiting || resuming {
            (Mark::Working, "state")
        } else if !kids.is_empty() {
            (Mark::Working, "at-work")
        } else if matches!(offer, Some(Offer::Resume | Offer::Waiting))
            || t.run_state == RunState::NeedsYou
        {
            (Mark::NeedsYou, "state")
        } else if matches!(offer, Some(Offer::Retry)) || t.run_state == RunState::Failed {
            (Mark::Failed, "state")
        } else if !work.jobs.is_empty() {
            (Mark::Background, "at-work")
        } else if unseen {
            (Mark::Unread, "unseen")
        } else if t.pinned_at.is_some() {
            (Mark::Pinned, "pinned")
        } else if snoozed {
            (Mark::Snoozed, "snoozed")
        } else if study {
            (Mark::Study, "state")
        } else {
            (Mark::None, "state")
        };
        let mark_id = SharedString::from(format!("live-line-{named}-{}", t.id));
        let busy = mark == Mark::Working;
        // The right-hand column.
        let working = palette::working(cx);
        // Its words, and what draws them.
        let link = |label: String| {
            let (ws, tid) = (self.workspace.clone(), t.id.clone());
            let el = div()
                .id(SharedString::from(format!("live-line-resume-{}", t.id)))
                .test_support()
                .flex_none()
                .text_size(px(look::LABEL_SIZE))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.foreground)
                .cursor_pointer()
                .hover(|s| s.underline())
                .child(label.clone())
                .on_click(move |_, _, cx| {
                    // The row opens the thread; this only resumes it.
                    cx.stop_propagation();
                    ws.update(cx, |ws, cx| ws.resume_interrupted(&tid, cx));
                })
                .into_any_element();
            (label, el)
        };
        let says = |named: &str, words: String, color: Hsla| {
            let id = Some(format!("live-line-{named}-{}", t.id));
            (words.clone(), look::trailing(id, words, color))
        };
        let (last, end) = match offer {
            Some(Offer::Resume) => link(t!("sidebar-resume")),
            Some(Offer::Retry) => link(t!("sidebar-retry")),
            Some(Offer::Resuming) => says("working", t!("sidebar-resuming"), working),
            // The loader holds still and the clock ticks: a spinning one would redraw the whole
            // sidebar every frame.
            _ if t.run_state == RunState::Working => {
                let clock = match self.at_it_for(t, cx) {
                    Some(d) => time::running(d),
                    None => crate::mascot::word(&t.id, 0).to_string(),
                };
                says("working", clock, working)
            }
            // Its turn is over but its sub-agents are still out: how long it's waited on them.
            _ if waiting => {
                let clock = match self.at_it_for(t, cx) {
                    Some(d) => time::running(d),
                    None => t!("sidebar-waiting"),
                };
                says("waiting", clock, working)
            }
            _ if let Some(p) = paused => {
                // For the connection (`workspace::recover`), or at a limit.
                let (named, words) = if p.offline {
                    ("offline", trek_core::recover::OFFLINE_TITLE.to_string())
                } else {
                    ("paused", t!("sidebar-paused"))
                };
                says(named, words, palette::caution(cx))
            }
            // Learn or Practice: it says what kind of session this is.
            _ if kind.is_some() => {
                let name = kind.map(crate::study::kind_name).unwrap_or_default();
                let name = SharedString::from(name).to_string();
                (
                    name.clone(),
                    look::trailing(None, name, theme.muted_foreground),
                )
            }
            _ => says(
                "time",
                time::relative(t.updated_at),
                look::secondary_in(selected, cx),
            ),
        };
        let strong = selected || unseen || busy;
        let no_folder = look::no_folder(t);
        let icons = (self.icons(
            t,
            &kids,
            mark,
            true,
            no_folder,
            &shown_title,
            Some(&last),
            cx,
        ))
        .then("live-line", &t.id, Some(end), cx);
        let title = h_flex()
            .h(px(look::LINE_H))
            .gap(px(look::MARK_GAP))
            .child(look::mark(Some(mark_id), mark, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(unseen && !selected, |el| el.font_medium())
                    .child(ui::title_text(
                        SharedString::from(format!("live-line-title-{}", t.id)),
                        &shown_title,
                        ws.title_reveal(&t.id),
                        if strong {
                            theme.foreground
                        } else {
                            theme.foreground.opacity(look::QUIET)
                        },
                        cx,
                    )),
            )
            .children(icons);
        let card = self.thread_card(t, work, no_folder, cx);
        let row = v_flex()
            .id(SharedString::from(format!("live-line-{}", t.id)))
            .keyboard_reachable(cx)
            .arrow_walk()
            .test_support()
            .relative()
            .mx_2()
            .px(px(ROW_INSET))
            .rounded(px(fluent::control(look::ROW_RADIUS)))
            .cursor_pointer()
            .text_size(px(look::TITLE_SIZE))
            .when(selected, |el| el.bg(look::chosen_row(cx)))
            .when(!selected, |el| {
                el.hover(|s| s.bg(theme.list_hover))
                    .active(|s| s.bg(theme.list_active))
            })
            .children(fluent::selection_bar(selected, cx))
            .child(title)
            .when_some(hit.clone(), |el, h| {
                el.child(
                    Self::hit_line(&h, cx)
                        .pl(px(look::MARK_W + look::MARK_GAP))
                        .mt(px(-5.)) // scale: ok, up against the title
                        .pb(px(6.)),
                )
            })
            .map(|el| self.with_card(el, &t.id, &card, cx))
            .on_click(cx.listener(move |this, _, _, cx| this.open(id.clone(), hit.clone(), cx)));
        let row = self.draggable(row, t, cx);
        self.with_menu(row, t, cx).into_any_element()
    }

    /// A project group's header (live threads and settled history): the project's badge in the
    /// state column, its name in the primary colour (the one row with a badge, so a project never
    /// reads as a section) and how many threads it holds in the right-hand column. The fold
    /// chevron follows the name (folded, always; open, to the pointer). An open project of the
    /// live list has "New thread here", a plain +, where its count would be, faint till the
    /// pointer comes; folded (and in settled history), on hover it lies over the count rather than
    /// keeping room for itself, so the count ends where every other row's right-hand column does.
    /// In the live list, a new thread left there with a message not sent has "Keep writing" in
    /// that place, open or folded, which goes back to it (the pencil is a thread's alone). Wrapped
    /// in the project menu. Settled history's are muted. "No project" has a plain glyph for a
    /// badge.
    #[allow(clippy::too_many_arguments)]
    fn group_header(
        &self,
        prefix: &'static str,
        pid: &str,
        name: String,
        count: Option<usize>,
        fold: Option<bool>,
        paths: &HashMap<String, std::path::PathBuf>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let settled = prefix == "settled";
        // A new thread in this project (or in none, for "No project"), from its header.
        let here = if pid.is_empty() {
            Some(None)
        } else {
            paths.get(pid).cloned().map(Some)
        };
        let badge = match paths.get(pid) {
            Some(path) => ui::project_badge(&name, &self.workspace.read(cx).project_look(path), cx),
            // Settled Study sessions: the cap, as on their rows.
            None if pid == STUDY => look::mark(None, Mark::Study, cx),
            None => Icon::new(crate::assets::Lucide::MessageSquare)
                .size(px(13.))
                .text_color(theme.muted_foreground)
                .into_any_element(),
        };
        let group = SharedString::from(format!("{prefix}-proj-group-{pid}"));
        // What "New thread here" takes from the name while it's on show (it lies over the count).
        let hover_room = if here.is_some() { HOVER_BUTTON } else { 0. };
        // "Archive finished", to the pointer, beside the +: only with something to take.
        let finished = (self.finished.get(pid))
            .filter(|_| !settled)
            .map_or(0, Vec::len);
        let both_room = hover_room + if finished > 0 { HOVER_BUTTON + 2. } else { 0. };
        // An open project of the live list shows its + all the time, faint, where its count
        // would be; folded, its count, with the + over it on hover. Settled history's, as folded.
        let always = !settled && fold == Some(false) && here.is_some();
        let left = (here.as_ref())
            .filter(|_| !settled)
            .and_then(|p| self.workspace.read(cx).draft_left_unsent(p.as_deref()));
        let keep = left.is_some();
        let header = h_flex()
            .id(SharedString::from(format!("{prefix}-proj-head-{pid}")))
            .test_support()
            .group(group.clone())
            .relative()
            .mx_2()
            .px(px(ROW_INSET))
            .h(px(look::LINE_H))
            .rounded(px(fluent::control(look::ROW_RADIUS)))
            .hover(|s| s.bg(theme.list_hover))
            .active(|s| s.bg(theme.list_active))
            .child(
                h_flex()
                    .id(SharedString::from(format!("{prefix}-fold-{pid}")))
                    .keyboard_reachable(cx)
                    .test_support()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap(px(look::MARK_GAP))
                    .cursor_pointer()
                    .when(always && !keep, |el| el.pr(px(hover_room)))
                    .when(!keep, |el| {
                        el.group_hover(group.clone(), |s| s.pr(px(both_room)))
                    })
                    .child(
                        h_flex()
                            .flex_none()
                            .w(px(look::MARK_W))
                            .justify_center()
                            .when(settled, |el| el.opacity(0.7))
                            .child(badge),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(look::TITLE_SIZE))
                                    // Regular, as the threads under it: the badge and full
                                    // strength set it apart, weight is kept for unread.
                                    .when(!settled, |el| el.text_color(theme.foreground))
                                    .when(settled, |el| el.text_color(theme.muted_foreground))
                                    .child(name.clone()),
                            )
                            // Folded, the chevron says so; open, it shows only to the pointer.
                            .when_some(fold, |el, folded| {
                                el.child(
                                    div()
                                        .flex_none()
                                        .when(!folded, |el| {
                                            el.invisible()
                                                .group_hover(group.clone(), |s| s.visible())
                                        })
                                        .child(
                                            Icon::new(if folded {
                                                IconName::ChevronRight
                                            } else {
                                                IconName::ChevronDown
                                            })
                                            .xsmall()
                                            .text_color(theme.muted_foreground),
                                        ),
                                )
                            }),
                    )
                    // How many it holds, in the right-hand column; "New thread here" lies over it
                    // on hover.
                    .when_some(count.filter(|n| *n > 0 && !always && !keep), |el, n| {
                        el.child(
                            div()
                                .id(SharedString::from(format!("{prefix}-proj-count-{pid}")))
                                .test_support()
                                .flex_none()
                                .text_size(px(look::LABEL_SIZE))
                                .text_color(theme.muted_foreground)
                                .when(here.is_some(), |el| {
                                    el.group_hover(group.clone(), |s| s.invisible())
                                })
                                .child(n.to_string()),
                        )
                    })
                    .when(fold.is_some(), |el| {
                        let pid = pid.to_string();
                        el.on_click(cx.listener(move |this, _, _, cx| {
                            let set = if prefix == "live" {
                                &mut this.collapsed_live
                            } else {
                                &mut this.collapsed_settled
                            };
                            if !set.remove(&pid) {
                                set.insert(pid.clone());
                            }
                            this.thaw(cx);
                        }))
                    }),
            )
            .when_some(here, |el, project| {
                if let Some(left) = left {
                    return el.child(
                        div()
                            .id(SharedString::from(format!("{prefix}-proj-keep-{pid}")))
                            .keyboard_reachable(cx)
                            .test_support()
                            .flex_none()
                            .h_full()
                            .flex()
                            .items_center()
                            .pl(px(look::MARK_GAP))
                            .text_size(px(look::LABEL_SIZE))
                            .text_color(theme.foreground)
                            .cursor_pointer()
                            .role(Role::Button)
                            .aria_label(t!("sidebar-keep-writing"))
                            .tip(t!("mark-unsent"))
                            .child(t!("sidebar-keep-writing"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                let left = left.clone();
                                this.workspace.update(cx, |ws, cx| ws.navigate(left, cx))
                            })),
                    );
                }
                let tip = if project.is_none() {
                    t!("sidebar-new-without-project")
                } else {
                    t!("sidebar-new-here")
                };
                el.child(
                    h_flex()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .right(px(HOVER_BUTTON_RIGHT))
                        .items_center()
                        .gap(px(2.))
                        .when(always, |el| {
                            el.opacity(QUIET_NEW)
                                .group_hover(group.clone(), |s| s.opacity(1.))
                        })
                        .when(!always, |el| {
                            el.invisible().group_hover(group.clone(), |s| s.visible())
                        })
                        .when(finished > 0, |el| {
                            let id = pid.to_string();
                            el.child(
                                div()
                                    .invisible()
                                    .group_hover(group.clone(), |s| s.visible())
                                    .child(
                                        ui::icon_button(
                                            SharedString::from(format!(
                                                "{prefix}-proj-archive-{pid}"
                                            )),
                                            Icon::new(crate::assets::Lucide::Archive),
                                            t!("sidebar-archive-finished", count = finished),
                                        )
                                        .xsmall()
                                        .on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                cx.stop_propagation();
                                                this.workspace.update(cx, |ws, cx| {
                                                    ws.archive_finished(&id, cx)
                                                });
                                                this.thaw(cx);
                                            }),
                                        ),
                                    ),
                            )
                        })
                        .child(
                            ui::icon_button(
                                SharedString::from(format!("{prefix}-proj-new-{pid}")),
                                // A plain +, in the live list: the square pen would read as the
                                // unsent pencil on the rows under it.
                                if settled {
                                    Icon::from(crate::icons::Mark::NewThread)
                                } else {
                                    Icon::new(IconName::Plus)
                                },
                                tip,
                            )
                            .xsmall()
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    // It lies over the header's fold area, which would take
                                    // the click too.
                                    cx.stop_propagation();
                                    let project = project.clone();
                                    this.workspace.update(cx, |ws, cx| {
                                        ws.navigate(Route::Draft { project }, cx)
                                    })
                                },
                            )),
                        ),
                )
            });
        match paths.get(pid) {
            Some(path) => self
                .with_project_menu(header, pid.to_string(), name, path.clone())
                .into_any_element(),
            None => header.into_any_element(),
        }
    }

    /// A thread's row can be dragged to the main area to open beside what's there
    /// (`root::split`). A click that slipped a little on its way down starts that drag, and lands
    /// back on its own row: it's still a click.
    fn draggable<E: StatefulInteractiveElement>(
        &self,
        row: E,
        t: &Thread,
        cx: &mut Context<Self>,
    ) -> E {
        let hit = self.content_hit(t, cx);
        let dragged = crate::root::split::DraggedThread {
            id: t.id.clone(),
            title: t.title.clone().into(),
        };
        let id = t.id.clone();
        row.on_drag(dragged, |d, _, _, cx| cx.new(|_| d.clone()))
            .on_drop(
                cx.listener(move |this, d: &crate::root::split::DraggedThread, _, cx| {
                    if d.id == id {
                        this.open(id.clone(), hit.clone(), cx);
                    }
                }),
            )
    }

    /// Right-click menu for a thread (T3's set): pin, settle, snooze, rename, copy, project, archive,
    /// delete. What the title bar's "⋯" has too comes from `thread_menu`, so the two agree.
    fn with_menu<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static>(
        &self,
        row: E,
        t: &Thread,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use crate::thread_menu;
        let ws = self.workspace.downgrade();
        let tid = t.id.clone();
        let never_settle = t.never_settle;
        let project = t.project_id.clone().and_then(|pid| {
            self.workspace
                .read(cx)
                .project(&pid)
                .map(|p| (p.id.clone(), p.name.clone()))
        });
        row.context_menu(move |menu, window, cx| {
            // Read as the menu opens: pinned, its folder, its sub-agents.
            let Some(f) = ws
                .upgrade()
                .and_then(|ws| thread_menu::Facts::read(ws.read(cx), &tid))
            else {
                return menu;
            };
            let menu = menu
                .min_w(px(210.))
                .item(thread_menu::open_in_new_window(&ws, &tid))
                .item(thread_menu::open_beside(&ws, &tid))
                .item(thread_menu::fork(&ws, &tid))
                .separator();
            // The same block as the title bar's menu: pin, settle, snooze, rename, mark unread.
            let mut menu = thread_menu::state_items(menu, &ws, &f, window, cx);
            if let Some((pid, name)) = project.clone() {
                let ws = ws.clone();
                menu = menu.item(
                    PopupMenuItem::new(t!("sidebar-filter-by", name = name)).on_click(
                        move |_, _, cx| {
                            let pid = pid.clone();
                            let _ = ws.update(cx, |ws, cx| {
                                ws.project_filter = Some(pid);
                                cx.notify();
                            });
                        },
                    ),
                );
            }
            // A thread on another machine settles by that machine's setting: there's nothing to
            // ask it to keep for this one yet, so the choice isn't offered (it changed nothing).
            if !f.remote {
                menu = menu.submenu(t!("sidebar-auto-settle"), window, cx, {
                    let (ws, tid) = (ws.clone(), tid.clone());
                    move |menu, _, _| {
                        let set = |label: String, never: bool| {
                            let (ws, tid) = (ws.clone(), tid.clone());
                            PopupMenuItem::new(label)
                                .checked(never_settle == never)
                                .on_click(move |_, _, cx| {
                                    let _ = ws
                                        .update(cx, |ws, cx| ws.set_never_settle(&tid, never, cx));
                                })
                        };
                        menu.item(set(t!("sidebar-auto-settle-default"), false))
                            .item(set(t!("sidebar-auto-settle-never"), true))
                    }
                });
            }
            menu = menu.separator();
            menu = thread_menu::copy_submenu(menu, &ws, &f, window, cx);
            if let Some(dir) = f.cwd.clone() {
                menu = menu.item(
                    PopupMenuItem::new(t!("platform-show-folder-in-file-manager"))
                        .on_click(move |_, _, cx| cx.reveal_path(&dir)),
                );
            }
            if let Some((pid, _)) = project.clone() {
                let ws = ws.clone();
                menu = menu.item(PopupMenuItem::new(t!("sidebar-project-settings")).on_click(
                    move |_, _, cx| {
                        let pid = pid.clone();
                        let _ = ws.update(cx, |ws, cx| ws.open_project_settings(Some(pid), cx));
                    },
                ));
            }
            menu.separator()
                .item(thread_menu::archive(&ws, &f))
                .item(thread_menu::delete(&ws, &f))
        })
    }

    /// Right-click menu for a project (settled-history headers and the project filter).
    fn with_project_menu<E: InteractiveElement + ParentElement + Styled + IntoElement + 'static>(
        &self,
        row: E,
        id: String,
        name: String,
        path: std::path::PathBuf,
    ) -> impl IntoElement {
        let ws = self.workspace.downgrade();
        row.context_menu(move |menu, window, cx| {
            let _ = &window;
            // Counted as the menu opens, and again as it's chosen. Not while searching: it would
            // take threads the list doesn't show.
            let finished = (ws.upgrade())
                .filter(|ws| ws.read(cx).search.is_empty())
                .and_then(|ws| Some(ws.read(cx).finished_threads().get(&id)?.len()));
            let act = |label: String, f: fn(&mut Workspace, &str, &std::path::Path, &mut Context<Workspace>)| {
                let (ws, id, path) = (ws.clone(), id.clone(), path.clone());
                PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    let _ = ws.update(cx, |ws, cx| f(ws, &id, &path, cx));
                })
            };
            let (p1, p2) = (path.clone(), path.clone());
            let (ws2, id2, name2) = (ws.clone(), id.clone(), name.clone());
            menu.min_w(px(200.))
                .item(act(t!("sidebar-new-here"), |ws, _, path, cx| ws.navigate(Route::Draft { project: Some(path.to_path_buf()) }, cx)))
                .item(act(t!("sidebar-only-this-project"), |ws, id, _, cx| {
                    ws.project_filter = Some(id.to_string());
                    cx.notify();
                }))
                .separator()
                .item(PopupMenuItem::new(t!("platform-show-in-file-manager")).on_click(move |_, _, cx| cx.reveal_path(&p1)))
                .item(PopupMenuItem::new(t!("sidebar-copy-path")).on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(p2.display().to_string()))))
                .item(act(t!("sidebar-project-settings"), |ws, id, _, cx| ws.open_project_settings(Some(id.to_string()), cx)))
                .separator()
                .when_some(finished, |menu, count| {
                    menu.item(act(t!("sidebar-archive-finished", count = count), |ws, id, _, cx| ws.archive_finished(id, cx)))
                        .separator()
                })
                .item(PopupMenuItem::new(t!("sidebar-remove-project-ask")).icon(crate::assets::Lucide::Trash).on_click(move |_, window, cx| {
                    let (ws, id, name) = (ws2.clone(), id2.clone(), name2.clone());
                    window.open_alert_dialog(cx, move |alert, _, _| {
                        let (ws, id) = (ws.clone(), id.clone());
                        alert
                            .title(t!("sidebar-remove-project-title", name = &name))
                            .description(t!("sidebar-remove-project-note"))
                            .confirm()
                            .ok_text(t!("sidebar-remove-project"))
                            .ok_variant(gpui_kit::component::button::ButtonVariant::Danger)
                            .on_ok(move |_, _, cx| {
                                let _ = ws.update(cx, |ws, cx| ws.remove_project(&id, cx));
                                true
                            })
                    });
                }))
        })
    }

    /// "Show 2 more" / "Show less" under a group, on the titles' line (in the Inbox, its rows').
    fn show_more(
        &self,
        id: String,
        label: String,
        in_box: bool,
        cx: &App,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .id(SharedString::from(id))
            .keyboard_reachable(cx)
            .when(!in_box, |el| el.mx_2().pl(px(TEXT_INSET)))
            .when(in_box, |el| el.pl(px(TEXT_INSET - look::INBOX_BORDER)))
            .h(px(24.))
            .flex()
            .items_center()
            .text_size(px(look::META_SIZE))
            .text_color(theme.muted_foreground)
            .cursor_pointer()
            .hover(|s| s.text_color(theme.foreground))
            .child(label)
            .on_click(on_click)
            .test_support()
    }

    /// The Settled row at the end: the archive glyph, "Settled" with its chevron (right while
    /// folded), and how many threads it holds in the right-hand column.
    fn settled_row(&self, count: usize, open: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .id("settled-toggle")
            .test_support()
            .mx_2()
            .px(px(ROW_INSET))
            .h(px(look::LINE_H))
            .gap(px(look::MARK_GAP))
            .rounded(px(fluent::control(look::ROW_RADIUS)))
            .cursor_pointer()
            .hover(|s| s.bg(theme.list_hover))
            .active(|s| s.bg(theme.list_active))
            .child(
                h_flex()
                    .flex_none()
                    .w(px(look::MARK_W))
                    .h(px(look::MARK_H))
                    .justify_center()
                    .child(
                        Icon::new(crate::assets::Lucide::Archive)
                            .size(px(14.))
                            .text_color(theme.muted_foreground),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(look::TITLE_SIZE))
                            .text_color(theme.muted_foreground)
                            .child(t!("sidebar-settled")),
                    )
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall()
                        .text_color(theme.muted_foreground),
                    ),
            )
            .child(look::trailing(
                Some("settled-count".into()),
                count.to_string(),
                theme.muted_foreground,
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.workspace.update(cx, |ws, cx| {
                    ws.settled_open = !ws.settled_open;
                    cx.notify();
                })
            }))
    }

    /// The Archived row under Settled: what the user archived, to bring back. How many sit in the
    /// right-hand column.
    fn archived_row(&self, count: usize, open: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        h_flex()
            .id("archived-toggle")
            .test_support()
            .mx_2()
            .px(px(ROW_INSET))
            .h(px(look::LINE_H))
            .gap(px(look::MARK_GAP))
            .rounded(px(fluent::control(look::ROW_RADIUS)))
            .cursor_pointer()
            .hover(|s| s.bg(theme.list_hover))
            .active(|s| s.bg(theme.list_active))
            .child(
                h_flex()
                    .flex_none()
                    .w(px(look::MARK_W))
                    .h(px(look::MARK_H))
                    .justify_center()
                    .child(
                        Icon::new(crate::assets::Lucide::Undo2)
                            .size(px(14.))
                            .text_color(theme.muted_foreground),
                    ),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(look::TITLE_SIZE))
                            .text_color(theme.muted_foreground)
                            .child(t!("sidebar-archived")),
                    )
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall()
                        .text_color(theme.muted_foreground),
                    ),
            )
            .child(look::trailing(
                Some("archived-count".into()),
                count.to_string(),
                theme.muted_foreground,
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.archived_open = !this.archived_open;
                cx.notify();
            }))
    }

    /// An archived thread: its title, and when it was archived at the right, which the pointer
    /// turns into "Restore". A click brings it back and opens it.
    fn archived_line(&self, t: &Thread, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let id = t.id.clone();
        let group = SharedString::from(format!("archived-group-{}", t.id));
        h_flex()
            .id(SharedString::from(format!("archived-{}", t.id)))
            .test_support()
            .group(group.clone())
            .relative()
            .mx_2()
            .px(px(ROW_INSET))
            .h(px(look::LINE_H))
            .gap(px(look::MARK_GAP))
            .rounded(px(fluent::control(look::ROW_RADIUS)))
            .cursor_pointer()
            .hover(|s| s.bg(theme.list_hover))
            .active(|s| s.bg(theme.list_active))
            .text_size(px(look::TITLE_SIZE))
            .child(div().flex_none().w(px(look::MARK_W)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.foreground.opacity(look::SETTLED))
                    .child(t.title.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(px(look::LABEL_SIZE))
                    .text_color(theme.muted_foreground)
                    .group_hover(group.clone(), |s| s.invisible())
                    .child(time::relative(t.archived_at.unwrap_or(t.updated_at))),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(ROW_INSET))
                    .flex()
                    .items_center()
                    .invisible()
                    .group_hover(group, |s| s.visible())
                    .text_size(px(look::LABEL_SIZE))
                    .text_color(theme.foreground)
                    .child(t!("sidebar-restore")),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.workspace
                    .update(cx, |ws, cx| ws.restore_archived(&id, cx))
            }))
            .into_any_element()
    }

    fn footer(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let ws = self.workspace.read(cx);
        let in_settings = matches!(ws.route, Route::Settings(_));
        let update = ws.updater.status.clone();
        let theme = cx.theme().clone();
        let importing = ws.importing;
        let (usage_open, updater_open) = (self.usage_open, self.updater_open);
        let this = cx.entity();
        let usage = Popover::new("usage-popover")
            .anchor(Anchor::BottomLeft)
            .appearance(false)
            .open(usage_open)
            .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                this.usage_open = *open;
                this.usage_picking = false;
                this.usage_refused = false;
                if *open {
                    this.workspace.update(cx, |ws, cx| {
                        ws.refresh_usage(cx);
                        // Devin's and Grok's plans take a few seconds: read only when the card shows them.
                        // Grok in use but not on the card is read by `refresh_usage` above.
                        if ws.usage_shown().contains(&crate::workspace::devin_agent()) {
                            ws.refresh_devin_usage(cx);
                        }
                        if ws.usage_shown().contains(&crate::workspace::grok_agent()) {
                            ws.refresh_grok_usage(cx);
                        }
                        ws.refresh_usage_today(cx);
                    });
                }
                cx.notify();
            }))
            .trigger({
                // The provider in use (the open thread's, or what the composer starts with): its
                // logo and the nearest limit’s remaining allowance, as the card
                // says it; the tooltip names the limit. A plain icon before any is known.
                let focus = self.workspace.read(cx).usage_focus();
                let left = focus
                    .as_ref()
                    .map(|(_, l)| crate::limit_bar::remaining(l.percent));
                let tip = focus.as_ref().map_or_else(
                    || t!("usage-title"),
                    |(agent, l)| {
                        t!(
                            "usage-tip",
                            agent = agent.display_name(),
                            limit = trek_agents::limits::limit_name(l).shown().to_lowercase(),
                            left = format!("{:.0}", crate::limit_bar::remaining(l.percent))
                        )
                    },
                );
                ui::Pill::new("usage")
                    .grows()
                    .small(true)
                    .tooltip(tip)
                    .map(|p| match left {
                        Some(left) => p
                            .children(focus.as_ref().map(|(agent, _)| {
                                div().id("usage-agent").test_support().child(ui::agent_logo(
                                    agent,
                                    px(12.),
                                    cx,
                                ))
                            }))
                            .child(usage_ring(left, cx))
                            .child(
                                div()
                                    .id("usage-left")
                                    .test_support()
                                    .text_size(to_rems(text::META))
                                    .text_color(crate::limit_bar::tint(
                                        left,
                                        theme.muted_foreground,
                                        cx,
                                    ))
                                    .child(t!("usage-left", left = format!("{:.0}", left))),
                            ),
                        None => p.child(
                            Icon::new(crate::assets::Lucide::ChartNoAxesColumn)
                                .small()
                                .text_color(theme.muted_foreground),
                        ),
                    })
            })
            .content({
                let this = this.clone();
                move |_, _, cx| this.update(cx, |this, cx| this.usage_card(cx))
            });
        let busy = matches!(
            update,
            UpdateStatus::Checking | UpdateStatus::Downloading { .. }
        );
        let ready = matches!(
            update,
            UpdateStatus::Ready { .. } | UpdateStatus::RestartPending { .. }
        );
        // Found but not downloaded (automatic downloads off): say so, in neutral; ember is for
        // the one-click "restart into it".
        let available = matches!(update, UpdateStatus::Available { .. });
        // Just updated: the pill offers what the update brought, until it's been opened.
        let whats_new =
            !ready && !available && !busy && self.workspace.read(cx).whats_new().is_some();
        // An update to install (or what the last one brought): a notice above the footer, only
        // then; the card it opens has the rest. Checking quietly needs no mark at all.
        let notice: Option<(String, String)> = match &update {
            // Waiting for what it was told to: it says for what, and there's nothing more to press.
            UpdateStatus::RestartPending { version, .. } => {
                Some(match self.workspace.read(cx).update_view(cx).choices {
                    Some(c) => (c.wait, String::new()),
                    None => (
                        t!("updater-ready", version = version),
                        t!("updater-restart"),
                    ),
                })
            }
            // Work running: the card has the choices.
            UpdateStatus::Ready { version, .. } => Some((
                t!("updater-ready", version = version),
                if self.workspace.read(cx).update_view(cx).choices.is_some() {
                    t!("updater-options")
                } else {
                    t!("updater-restart")
                },
            )),
            UpdateStatus::Available { version } => Some((
                t!("updater-available", version = version),
                t!("updater-get"),
            )),
            UpdateStatus::Downloading { version, .. } => {
                Some((t!("updater-downloading", version = version), String::new()))
            }
            _ if whats_new => Some((
                t!("updater-whats-new-in-trek", version = trek_core::VERSION),
                t!("updater-read"),
            )),
            _ => None,
        };
        // Later: it waits for the quit, and the pill stops asking for attention.
        let put_off = match &update {
            UpdateStatus::Ready { version, .. } => {
                self.workspace.read(cx).updater.later.as_ref() == Some(version)
            }
            _ => false,
        };
        let waiting_on_work = matches!(update, UpdateStatus::RestartPending { .. });
        let updater = notice.map(|(text, action)| {
            let accent = if ready && !put_off {
                palette::accent(cx)
            } else {
                theme.foreground
            };
            Popover::new("updater-popover")
                .anchor(Anchor::BottomLeft)
                .appearance(false)
                .open(updater_open)
                .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                    this.updater_open = *open;
                    // Seen once the card closes: marking it on open would empty the card being read.
                    if !*open {
                        this.workspace.update(cx, |ws, cx| {
                            if ws.whats_new().is_some() {
                                ws.mark_whats_new_seen(cx);
                            }
                        });
                    }
                    cx.notify();
                }))
                .trigger(
                    ui::Pill::new("updater")
                        .grows()
                        .flexible()
                        .child(if busy {
                            Spinner::new()
                                .xsmall()
                                .color(theme.muted_foreground)
                                .into_any_element()
                        } else if whats_new && !ready && !available {
                            Icon::new(crate::icons::Mark::WhatsNew)
                                .small()
                                .text_color(palette::accent(cx))
                                .into_any_element()
                        } else if waiting_on_work {
                            Icon::new(crate::assets::Lucide::Clock)
                                .small()
                                .text_color(accent)
                                .into_any_element()
                        } else {
                            Icon::new(crate::assets::Lucide::CircleArrowUp)
                                .small()
                                .text_color(accent)
                                .into_any_element()
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(to_rems(text::META))
                                .child(text),
                        )
                        .when(!action.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .font_medium()
                                    .text_color(accent)
                                    .child(action),
                            )
                        }),
                )
                .content(move |_, _, cx| this.update(cx, |this, cx| this.updater_card(cx)))
        });
        // New agent CLI versions: a quiet pill with how many, only while there's one to install.
        // Kept while its card is open, so the last update finishing doesn't take the card away.
        let agent_updates = {
            let ws = self.workspace.read(cx);
            crate::agent_updates::badge(&ws.agent_updates, ws.settings.updates.check_agents)
        }
        .or(self.agent_updates_open.then_some((0, false)))
        .map(|(count, running)| {
            let ws = self.workspace.clone();
            Popover::new("agent-updates-popover")
                .anchor(Anchor::BottomRight)
                .appearance(false)
                .open(self.agent_updates_open)
                .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                    this.agent_updates_open = *open;
                    cx.notify();
                }))
                .trigger(
                    ui::Pill::new("agent-updates")
                        .grows()
                        .tooltip(match count {
                            0 => t!("agent-updates-title"),
                            n => t!("agent-updates-count", n = n),
                        })
                        .child(if running {
                            Spinner::new()
                                .xsmall()
                                .color(theme.muted_foreground)
                                .into_any_element()
                        } else {
                            Icon::new(crate::assets::Lucide::CircleArrowUp)
                                .small()
                                .text_color(theme.muted_foreground)
                                .into_any_element()
                        })
                        .when(count > 0, |el| {
                            el.child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .child(count.to_string()),
                            )
                        }),
                )
                .content(move |_, window, cx| {
                    crate::agent_updates::card(&ws, window.viewport_size().width, cx)
                })
        });
        let interrupted = self.interrupted_notice(cx);
        let sealed = crate::seal_review::notice("seal-notice", &self.workspace, cx);
        let plugin_foot = crate::plugins::render::slot(
            trek_core::plugins::Slot::SidebarFoot,
            &self.plugin_place(cx),
            cx,
        );
        v_flex()
            .px_3()
            .pb_2()
            .gap(px(6.))
            .children(plugin_foot)
            .children(sealed)
            .children(interrupted)
            .children(updater.map(|u| div().pt_1().child(u)))
            .child(
                h_flex()
                    .pt(px(6.))
                    .gap_1()
                    .border_t_1()
                    .border_color(theme.border.opacity(0.6))
                    .child(
                        ui::Pill::new("open-settings")
                            .grows()
                            .small(true)
                            .selected(in_settings)
                            .tooltip(crate::keys::shared(&trek_i18n::t!("settings-open-tooltip")))
                            .child(
                                Icon::new(IconName::Settings)
                                    .small()
                                    .text_color(theme.muted_foreground),
                            )
                            .child(
                                div()
                                    .text_size(to_rems(text::META))
                                    // As the rows above it (`ui::nav_row`).
                                    .text_color(theme.foreground.opacity(0.82))
                                    .child(trek_i18n::t!("settings-title")),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.navigate(Route::Settings(SettingsPage::General), cx)
                                })
                            })),
                    )
                    .child(div().flex_1())
                    .when(importing, |el| {
                        el.child(Spinner::new().xsmall().color(theme.muted_foreground))
                    })
                    .children(agent_updates)
                    .child(usage),
            )
    }

    /// Plan usage per agent: 5-hour, weekly and per-model windows with reset times, for the
    /// providers picked (up to three; the first with usage to show until the user picks). The
    /// "…" button lists every provider to pick from.
    fn usage_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let picking = self.usage_picking;
        let picker = picking.then(|| self.usage_picker(cx));
        let ws = self.workspace.read(cx);
        let loading = ws.usage_loading || ws.devin_loading || ws.grok_loading;
        let now = ws.now();
        // An agent's own row, then a row for each of its accounts.
        let rows: Vec<_> = ws
            .usage_rows()
            .into_iter()
            .flat_map(|row| {
                let accounts = ws.account_rows(&row.agent);
                std::iter::once(row).chain(accounts)
            })
            .collect();
        let labels: Vec<Option<String>> = rows.iter().map(|r| ws.usage_row_label(r)).collect();
        let summary = (!picking)
            .then(|| ws.usage_summary())
            .flatten()
            .map(|said| crate::limit_bar::summary(said, now, cx));
        // The card keeps to the window, with every account's windows to show.
        let many = rows.iter().any(|r| r.account.is_some());
        // Both the fill and the even-pace mark show what remains, like the label.
        let bar = |id: String, left: f32, pace: Option<f32>, cx: &App| {
            let color = crate::limit_bar::tint(left, cx.theme().foreground.opacity(0.85), cx);
            div()
                .h(px(5.))
                .w_full()
                .rounded_full()
                .bg(cx.theme().foreground.opacity(0.08))
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(color)
                        .w(relative(left / 100.)),
                )
                .when_some(pace, |el, pace| {
                    el.relative()
                        .child(crate::limit_bar::pace_mark(id, 1. - pace, cx))
                })
        };
        let muted = |text: String| {
            div()
                .text_size(to_rems(text::META))
                .text_color(theme.muted_foreground)
                .child(text)
        };
        let as_of = |at: i64| crate::workspace::usage::as_of(at).shown().into_owned();
        ui::menu_surface(cx)
            .id("usage-card")
            .test_support()
            .w(px(380.))
            .p(px(12.))
            .gap(px(12.))
            .when(many, |el| el.max_h(px(560.)).overflow_y_scroll())
            .child(
                v_flex()
                    .gap(px(2.))
                    .child(
                        h_flex()
                            .gap_1()
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(to_rems(text::LABEL))
                                    .font_semibold()
                                    .child(if picking {
                                        t!("usage-show")
                                    } else {
                                        t!("usage-title")
                                    }),
                            )
                            .when(loading && !picking, |el| {
                                el.child(Spinner::new().xsmall().color(theme.muted_foreground))
                            })
                            .child(
                                ui::icon_button(
                                    "usage-choose",
                                    if picking {
                                        IconName::Check
                                    } else {
                                        IconName::Ellipsis
                                    },
                                    if picking {
                                        t!("usage-picked")
                                    } else {
                                        t!("usage-choose")
                                    },
                                )
                                .selected(picking)
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.usage_picking = !this.usage_picking;
                                        this.usage_refused = false;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .children(summary),
            )
            .children(picker)
            .when(!picking && rows.is_empty() && !loading, |el| {
                el.child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(if ws.usage_picked() {
                            t!("usage-none-picked")
                        } else {
                            t!("usage-none-yet")
                        }),
                )
            })
            .when(!picking, |el| {
                el.children(rows.into_iter().zip(labels).map(|(u, label)| {
                    let agent = u.agent.clone();
                    let row_id = match &u.account {
                        Some(account) => format!("usage-row-{}-{account}", agent.key()),
                        None => format!("usage-row-{}", agent.key()),
                    };
                    v_flex()
                        .id(SharedString::from(row_id.clone()))
                        .test_support()
                        .gap(px(if many { 6. } else { 8. }))
                        .child(crate::limit_bar::provider_header(
                            &agent,
                            label,
                            u.plan.clone(),
                            cx,
                        ))
                        .when(u.no_limits, |el| {
                            el.child(muted(t!("usage-no-limits").into()))
                        })
                        .when_some(u.error.clone(), |el, e| {
                            el.child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(palette::caution(cx))
                                    .child(e.shown().into_owned()),
                            )
                        })
                        .when_some(u.note.clone(), |el, n| {
                            el.child(muted(n.shown().into_owned()))
                        })
                        .children(u.limits.iter().map(|l| {
                            let pace = trek_agents::limits::pace(l, now);
                            let name = trek_agents::limits::limit_name(l).shown().into_owned();
                            let left = crate::limit_bar::remaining(l.percent);
                            // One the last answer left out: from before the others.
                            let older = u.older_than_the_rest(&l.label).map(as_of);
                            // With every account's windows to show, one line each.
                            if many {
                                let reset = l
                                    .resets_at
                                    .filter(|at| *at > now)
                                    .map(|at| {
                                        t!(
                                            "usage-left-until",
                                            left = format!("{:.0}", left),
                                            until = time::countdown(at, now)
                                        )
                                    })
                                    .unwrap_or_else(|| {
                                        t!("usage-left", left = format!("{:.0}", left))
                                    });
                                let line = h_flex()
                                    .gap(px(8.))
                                    .text_size(to_rems(text::META))
                                    .child(div().flex_none().w(px(104.)).truncate().child(name))
                                    .child(div().flex_1().min_w_0().child(bar(
                                        format!("pace-{row_id}-{}", l.label),
                                        left,
                                        pace,
                                        cx,
                                    )))
                                    .child(
                                        div()
                                            .flex_none()
                                            .min_w(px(160.))
                                            .whitespace_nowrap()
                                            .text_right()
                                            .text_color(crate::limit_bar::tint(
                                                left,
                                                theme.muted_foreground,
                                                cx,
                                            ))
                                            .child(reset),
                                    );
                                return v_flex()
                                    .child(line)
                                    .children(older.map(|older| muted(older).text_right()))
                                    .into_any_element();
                            }
                            let resets = (l.resets_at)
                                .map(|at| t!("usage-resets", resets = time::until(at).shown()));
                            let under: Vec<String> = resets.into_iter().chain(older).collect();
                            v_flex()
                                .gap(px(4.))
                                .child(
                                    h_flex()
                                        .text_size(to_rems(text::META))
                                        .child(div().flex_1().child(name))
                                        .child(
                                            div()
                                                .text_color(crate::limit_bar::tint(
                                                    left,
                                                    theme.muted_foreground,
                                                    cx,
                                                ))
                                                .child(t!(
                                                    "usage-left",
                                                    left = format!("{:.0}", left)
                                                )),
                                        ),
                                )
                                .child(bar(format!("pace-{row_id}-{}", l.label), left, pace, cx))
                                .when(!under.is_empty(), |el| el.child(muted(under.join(" · "))))
                                .into_any_element()
                        }))
                        // No plan to show: what Trek recorded it using today. Nothing to say, no line:
                        // an account not signed in ends at its own words.
                        .when(u.limits.is_empty(), |el| {
                            let said = match &u.today {
                                Some((n, spend)) if spend.usd() > 0.0 => t!(
                                    "usage-today-cost",
                                    tokens = crate::cost::fmt_tokens(*n),
                                    cost = crate::cost::usd(spend.usd())
                                ),
                                Some((n, _)) => {
                                    t!("usage-today", tokens = crate::cost::fmt_tokens(*n))
                                }
                                None if u.plan.is_none() && !u.no_limits && u.error.is_none() => {
                                    t!("usage-today-none")
                                }
                                None => String::new(),
                            };
                            el.when(!said.is_empty(), |el| el.child(muted(said)))
                        })
                        // Not read lately, or kept from an earlier run. Where only some of the
                        // limits are older, those say so themselves.
                        .when_some(u.all_as_of(), |el, at| el.child(muted(as_of(at))))
                        // Granted, unspent rate-limit resets (Codex's "Usage limit resets").
                        .when(!u.resets.is_empty(), |el| {
                            let n = u.resets.len();
                            el.child(
                                v_flex()
                                    .id(SharedString::from(format!("resets-{}", agent.key())))
                                    .test_support()
                                    .gap(px(8.))
                                    .p(px(12.))
                                    .rounded(px(fluent::control(radius::CONTROL)))
                                    .when(fluent::WINDOWS, |el| {
                                        el.rounded(px(fluent::SURFACE_RADIUS))
                                    })
                                    .border_1()
                                    .border_color(theme.border)
                                    .child(
                                        h_flex()
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .text_size(to_rems(text::META))
                                                    .font_medium()
                                                    .child(t!("usage-limit-resets")),
                                            )
                                            .child(
                                                div()
                                                    .text_size(to_rems(text::META))
                                                    .font_medium()
                                                    .text_color(palette::emerald(cx))
                                                    .child(t!("usage-resets-available", n = n)),
                                            ),
                                    )
                                    .children(u.resets.iter().map(|r| {
                                        let expiry = r
                                            .expires_at
                                            .map(|e| {
                                                t!(
                                                    "usage-reset-expires",
                                                    when = time::until(e).shown()
                                                )
                                            })
                                            .unwrap_or_default();
                                        let (workspace, rid, title) =
                                            (self.workspace.clone(), r.id.clone(), r.title.clone());
                                        h_flex()
                                            .gap_2()
                                            .child(
                                                v_flex()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .gap(px(2.))
                                                    .child(
                                                        div()
                                                            .text_size(to_rems(text::META))
                                                            .truncate()
                                                            .child(r.title.clone()),
                                                    )
                                                    .when(!expiry.is_empty(), |e| {
                                                        e.child(
                                                            div()
                                                                .text_size(to_rems(text::META))
                                                                .text_color(theme.muted_foreground)
                                                                .child(expiry),
                                                        )
                                                    }),
                                            )
                                            .child(
                                                gpui_kit::component::button::Button::new(
                                                    SharedString::from(format!(
                                                        "use-reset-{}",
                                                        r.id
                                                    )),
                                                )
                                                .outline()
                                                .small()
                                                .disabled(ws.reset_credit_in_flight(&r.id))
                                                .label(t!("usage-use-reset"))
                                                .on_click(move |_, window, cx| {
                                                    let (workspace, rid, title) = (
                                                        workspace.clone(),
                                                        rid.clone(),
                                                        title.clone(),
                                                    );
                                                    window.open_alert_dialog(
                                                        cx,
                                                        move |alert, _, _| {
                                                            let (workspace, rid) =
                                                                (workspace.clone(), rid.clone());
                                                            alert
                                                                .title(t!(
                                                                    "usage-use-reset-title",
                                                                    title = &title
                                                                ))
                                                                .description(t!(
                                                                    "usage-use-reset-note"
                                                                ))
                                                                .confirm()
                                                                .ok_text(t!("usage-use-reset"))
                                                                .on_ok(move |_, _, cx| {
                                                                    let _ = workspace.update(
                                                                        cx,
                                                                        |ws, cx| {
                                                                            ws.use_reset_credit(
                                                                                rid.clone(),
                                                                                cx,
                                                                            )
                                                                        },
                                                                    );
                                                                    true
                                                                })
                                                        },
                                                    );
                                                }),
                                            )
                                    })),
                            )
                        })
                }))
            })
            .into_any_element()
    }

    /// The Usage card's provider list: every provider it can show, checked when it does. Three
    /// at most: a fourth is refused with a word, until one is unchecked.
    fn usage_picker(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let shown = ws.usage_shown();
        let full = shown.len() >= trek_core::settings::USAGE_SHOWN_MAX;
        let picked = ws.usage_picked();
        let rows: Vec<AnyElement> = ws
            .usage_providers()
            .into_iter()
            .map(|agent| {
                let on = shown.contains(&agent);
                let blocked = full && !on;
                let key = agent.key();
                ui::menu_row(SharedString::from(format!("usage-pick-{key}")), false, cx)
                    .test_support()
                    .min_h(px(30.))
                    .px(px(8.))
                    .when(blocked, |el| el.opacity(0.5).cursor_default())
                    .child(ui::agent_logo(&agent, px(14.), cx))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(text::BODY))
                            .child(agent.display_name()),
                    )
                    .when(on, |el| {
                        el.child(
                            Icon::new(IconName::Check)
                                .xsmall()
                                .text_color(palette::accent(cx)),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let shown = this
                            .workspace
                            .update(cx, |ws, cx| ws.toggle_usage_shown(&agent, cx));
                        this.usage_refused = !shown;
                        cx.notify();
                    }))
                    .into_any_element()
            })
            .collect();
        let hint = if self.usage_refused {
            Some((t!("usage-full"), palette::caution(cx)))
        } else if full {
            Some((t!("usage-up-to-three"), theme.muted_foreground))
        } else {
            None
        };
        v_flex()
            .id("usage-picker")
            .test_support()
            .gap(px(2.))
            .mx(px(-6.))
            .children(rows)
            .when_some(hint, |el, (text, color)| {
                el.child(
                    div()
                        .id("usage-pick-hint")
                        .test_support()
                        .px(px(8.))
                        .pt(px(6.))
                        .text_size(to_rems(text::META))
                        .text_color(color)
                        .child(text),
                )
            })
            .child(
                h_flex()
                    .px(px(8.))
                    .pt(px(8.))
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(if picked {
                                t!("usage-picked-by-you")
                            } else {
                                t!("usage-picked-automatically")
                            }),
                    )
                    .when(picked, |el| {
                        el.child(
                            ui::Pill::new("usage-pick-auto")
                                .small(true)
                                .child(
                                    div()
                                        .text_size(to_rems(text::META))
                                        .child(t!("usage-pick-automatically")),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.usage_refused = false;
                                    this.workspace
                                        .update(cx, |ws, cx| ws.show_usage_automatically(cx));
                                    cx.notify();
                                })),
                        )
                    }),
            )
            .into_any_element()
    }

    fn updater_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.read(cx);
        let view = ws.update_view(cx);
        let pending = ws.pending_changes();
        let whats_new = ws.whats_new().cloned();
        let channel = format!("{:?}", ws.settings.updates.channel);
        // What an update on offer brings, else what the one just installed brought.
        let changes = match (pending, whats_new) {
            (Some(c), _) => {
                let title = match c.releases.as_slice() {
                    [one] => t!("updater-whats-new-in", version = one.version.to_string()),
                    many => t!("updater-changes", count = many.len()),
                };
                let link = c
                    .compare
                    .map(|url| (t!("updater-compare"), url))
                    .or_else(|| {
                        c.releases
                            .first()
                            .filter(|r| !r.url.is_empty())
                            .map(|r| (t!("updater-release"), r.url.clone()))
                    });
                Some((title, c.releases, link))
            }
            (None, Some(r)) => {
                let link = (!r.url.is_empty()).then(|| (t!("updater-release"), r.url.clone()));
                Some((t!("updater-whats-new"), vec![r], link))
            }
            (None, None) => None,
        };
        ui::menu_surface(cx)
            .w(px(340.))
            .p(px(12.))
            .gap(px(8.))
            .child(
                h_flex()
                    .gap_2()
                    // Centred on the words, as in the title bar.
                    .child(crate::brand::logo_mark(px(16.)))
                    .child(
                        div()
                            .text_size(to_rems(text::LABEL))
                            .font_semibold()
                            .child(format!("Trek {}", trek_core::VERSION)),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(channel),
                    ),
            )
            .child(
                div()
                    .text_size(to_rems(text::LABEL))
                    .text_color(theme.muted_foreground)
                    .child(view.line),
            )
            .when_some(view.progress, |el, p| {
                el.child(
                    div()
                        .h(px(5.))
                        .w_full()
                        .rounded_full()
                        .bg(theme.foreground.opacity(0.08))
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(palette::accent(cx))
                                .w(relative(p)),
                        ),
                )
            })
            .when_some(changes, |el, (title, releases, link)| {
                el.child(
                    v_flex()
                        .gap(px(8.))
                        .pt(px(12.))
                        .border_t_1()
                        .border_color(theme.foreground.opacity(0.07))
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .font_medium()
                                .child(title),
                        )
                        .child(ui::releases_notes("updater-notes", &releases, px(260.), cx))
                        .when_some(link, |el, (label, url)| {
                            el.child(ui::web_link("updater-link", label, url, cx))
                        }),
                )
            })
            .when_some(view.action, |el, action| {
                let wait = view
                    .choices
                    .as_ref()
                    .filter(|c| !c.waiting)
                    .map(|c| SharedString::from(c.wait.clone()));
                el.child(
                    gpui_kit::component::button::Button::new("updater-action")
                        .small()
                        .w_full()
                        .when(action.is_primary() || wait.is_some(), |b| b.primary())
                        .when(!action.is_primary() && wait.is_none(), |b| b.outline())
                        .loading(view.busy)
                        .label(wait.unwrap_or(action.label().into()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.updater_open = false;
                            this.workspace
                                .update(cx, |ws, cx| ws.run_update_action(action, cx))
                        })),
                )
            })
            .when_some(view.choices.as_ref().and(view.secondary), |el, action| {
                el.child(
                    gpui_kit::component::button::Button::new("updater-secondary")
                        .small()
                        .w_full()
                        .outline()
                        .label(action.label())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.updater_open = false;
                            this.workspace
                                .update(cx, |ws, cx| ws.run_update_action(action, cx))
                        })),
                )
            })
            .when(view.choices.as_ref().is_some_and(|c| c.later), |el| {
                el.child(
                    gpui_kit::component::button::Button::new("updater-later")
                        .small()
                        .w_full()
                        .ghost()
                        .label(crate::workspace::UpdateAction::Later.label())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.updater_open = false;
                            this.workspace.update(cx, |ws, cx| {
                                ws.run_update_action(crate::workspace::UpdateAction::Later, cx)
                            })
                        })),
                )
            })
            .when_some(view.choices.and_then(|c| c.now), |el, cost| {
                el.child(
                    div()
                        .id("updater-cost")
                        .test_support()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(cost),
                )
            })
            .into_any_element()
    }

    /// Above the footer after a relaunch: how many chats were cut off, Resume all, and a way to
    /// leave them be. The words open the first of them. Chats waiting on the user are counted, not
    /// resumed: each says so on its own row and composer.
    fn interrupted_notice(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let notice = self.workspace.read(cx).interrupted_notice();
        let headline = notice.headline()?.shown().into_owned();
        let waiting_too = notice.waiting_too().map(|w| w.shown().into_owned());
        let theme = cx.theme().clone();
        // Every chat it counts was cut off, which needs the user: ember either way.
        let tint = palette::needs_you(cx);
        let first = notice.working.first().or(notice.waiting.first()).cloned();
        Some(
            h_flex()
                .id("interrupted-notice")
                .test_support()
                .pl(px(12.))
                .pr(px(4.))
                .py(px(6.))
                .gap(px(6.))
                .rounded(px(fluent::control(radius::BUTTON)))
                .bg(tint.opacity(0.08))
                .text_size(to_rems(text::META))
                .child(
                    Icon::new(crate::assets::Lucide::RotateCcwClock)
                        .small()
                        .text_color(tint),
                )
                .child(
                    v_flex()
                        .id("interrupted-headline")
                        .test_support()
                        .flex_1()
                        .min_w_0()
                        .cursor_pointer()
                        .child(div().truncate().child(headline))
                        .when_some(waiting_too, |el, line| {
                            el.child(
                                div()
                                    .truncate()
                                    .text_color(theme.muted_foreground)
                                    .child(line),
                            )
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(id) = first.clone() {
                                this.workspace.update(cx, |ws, cx| {
                                    ws.navigate(Route::Thread(id), cx);
                                });
                            }
                        })),
                )
                .when(!notice.working.is_empty(), |el| {
                    el.child(
                        div()
                            .id("resume-all")
                            .test_support()
                            .flex_none()
                            .px(px(6.))
                            .h(px(24.))
                            .flex()
                            .items_center()
                            .rounded(px(fluent::control(radius::CONTROL)))
                            .font_medium()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme.foreground.opacity(0.06)))
                            .child(t!("sidebar-resume-all"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.workspace
                                    .update(cx, |ws, cx| ws.resume_all_interrupted(cx));
                            })),
                    )
                })
                .child(
                    gpui_kit::component::button::Button::new("interrupted-dismiss")
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::Close).text_color(theme.muted_foreground))
                        .tooltip(t!("sidebar-leave-interrupted"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.workspace
                                .update(cx, |ws, cx| ws.dismiss_all_interrupted(cx));
                        })),
                )
                .into_any_element(),
        )
    }
}

/// The same remaining percentage and warning thresholds as the open card.
fn usage_ring(left: f32, cx: &App) -> AnyElement {
    let color = crate::limit_bar::tint(left, cx.theme().foreground.opacity(0.85), cx);
    let track = cx.theme().foreground.opacity(0.15);
    let fraction = left / 100.;
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let c = b.center();
            let r = 5.;
            let arc = |from: f32, to: f32, color: Hsla, window: &mut Window| {
                let mut path = PathBuilder::stroke(px(1.8));
                let steps = 32;
                for i in 0..=steps {
                    let a = -std::f32::consts::FRAC_PI_2
                        + (from + (to - from) * i as f32 / steps as f32) * std::f32::consts::TAU;
                    let p = point(c.x + px(r) * a.cos(), c.y + px(r) * a.sin());
                    if i == 0 {
                        path.move_to(p);
                    } else {
                        path.line_to(p);
                    }
                }
                if let Ok(p) = path.build() {
                    window.paint_path(p, color);
                }
            };
            arc(0., 1., track, window);
            if fraction > 0. {
                arc(0., fraction, color, window);
            }
        },
    )
    .size(px(14.))
    .flex_none()
    .into_any_element()
}

/// A project's threads in the order its rows go: pinned first (as pinned), then what's at work,
/// then the rest, unread first and newest first within.
fn row_order(mut threads: Vec<Thread>, at_work: impl Fn(&Thread) -> bool) -> Vec<Thread> {
    threads.sort_by(|a, b| {
        let pin = |t: &Thread| t.pinned_at.unwrap_or(i64::MAX);
        pin(a)
            .cmp(&pin(b))
            .then(at_work(b).cmp(&at_work(a)))
            .then(b.is_unseen().cmp(&a.is_unseen()))
            .then(b.updated_at.cmp(&a.updated_at))
    });
    threads
}

/// The Inbox's rows: everything that calls for the user, then what's only news (a turn cut
/// short, then what finished) up to `NEWS_SHOWN` unless it's open, in `needing_you`'s order. With
/// how many wait behind "Show more".
fn inbox_rows(inbox: &[(Thread, Why)], open: bool) -> (Vec<String>, usize) {
    let news = inbox.iter().filter(|(_, w)| !w.calls_for_you()).count();
    let shown = if open { news } else { news.min(NEWS_SHOWN) };
    let rows = inbox
        .iter()
        .filter(|(_, w)| w.calls_for_you())
        .chain(inbox.iter().filter(|(_, w)| !w.calls_for_you()).take(shown))
        .map(|(t, _)| t.id.clone())
        .collect();
    (rows, news - shown)
}

impl Render for Sidebar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.width = (self.workspace.read(cx)).sidebar_width(window.viewport_size().width.as_f32());
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("Sidebar");
        ui::keep_placeholder(&self.search, t!("sidebar-search"), window, cx);
        ui::keep_placeholder(
            &self.project_search,
            t!("sidebar-search-projects"),
            window,
            cx,
        );
        let filter_note = self.filter_note(cx);
        let ws = self.workspace.read(cx);
        self.graph = Graph {
            parents: ws
                .threads
                .iter()
                .filter_map(|t| t.parent_id.clone())
                .collect(),
            // A machine's threads, as their rows say.
            needs: ws
                .waiting_on_sub_agents()
                .into_iter()
                .chain(ws.machines.sub_agents_need_you())
                .collect(),
            waiting: ws
                .waiting_threads()
                .into_iter()
                .chain(ws.machines.waiting())
                .collect(),
        };
        let ws = self.workspace.read(cx);
        // A title animating in draws a frame at a time, for the moment it takes.
        if ws.retitled.keys().any(|id| ws.title_reveal(id).is_some()) {
            window.request_animation_frame();
        }
        let selected = match &ws.route {
            Route::Thread(id) => Some(id.clone()),
            _ => None,
        };
        let searching = !ws.search.is_empty();
        // What needs the user and what finished unread, in the order the jump key goes through them.
        let needing: Vec<(Thread, Why)> = ws
            .needing_you()
            .into_iter()
            .map(|(t, why)| (t.clone(), why))
            .collect();
        // While searching it would take threads the list doesn't show.
        self.finished = if self.hovered && !searching {
            ws.finished_threads()
        } else {
            HashMap::new()
        };
        self.why = needing
            .iter()
            .map(|(t, why)| (t.id.clone(), why.clone()))
            .collect();
        let settled_open = ws.settled_open || searching;
        let importing = ws.importing;
        // Rows slide to new places only when the list changes under the user, not as a search
        // narrows it (or gives it back).
        let now = crate::motion::now(cx);
        let animate = ws.motion(cx) && !searching && !self.was_searching;
        self.was_searching = searching;
        self.flip.borrow_mut().begin(animate);
        if !animate {
            self.ghosts.clear();
        }
        let flip = self.flip.clone();
        // Settled history can be hundreds of threads; while it's folded only the count is needed.
        // Everything else is live: pinned, snoozed, at work, and the rest of the inbox.
        let mut settled_count = 0;
        let mut settled: Vec<Thread> = vec![];
        let mut live: Vec<Thread> = vec![];
        for (section, threads) in ws.sections() {
            if section == Section::Settled {
                settled_count = threads.len();
                if settled_open {
                    settled = threads.into_iter().cloned().collect();
                }
            } else {
                live.extend(threads.into_iter().cloned());
            }
        }
        // The Inbox: what needs the user (whichever project it's in) and what finished unread, out
        // of a search, which is a list of its own. A finished thread in a project the filter
        // leaves out stays out, as it would in its project.
        let inbox: Vec<(Thread, Why)> = if searching {
            vec![]
        } else {
            let in_view: HashSet<&str> = live.iter().map(|t| t.id.as_str()).collect();
            needing
                .into_iter()
                .filter(|(t, why)| !matches!(why, Why::Finished) || in_view.contains(t.id.as_str()))
                .collect()
        };
        // A thread in the Inbox leaves its project's list while it's there.
        let in_inbox: HashSet<String> = inbox.iter().map(|(t, _)| t.id.clone()).collect();
        let finished: Vec<String> = inbox
            .iter()
            .filter(|(_, why)| matches!(why, Why::Finished))
            .map(|(t, _)| t.id.clone())
            .collect();
        let names: HashMap<String, String> = ws
            .projects
            .iter()
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();
        let paths: HashMap<String, std::path::PathBuf> = ws
            .projects
            .iter()
            .map(|p| (p.id.clone(), p.path.clone()))
            .collect();
        // A machine's thread names its project there and the machine ("trek on W-Desk").
        let places: HashMap<String, String> = ws
            .machines
            .list
            .iter()
            .flat_map(|m| m.threads.iter())
            .filter_map(|t| Some((t.id.clone(), ws.machines.place(&t.id)?)))
            .collect();
        let study_dir = self.study_dir.clone();
        let project_of = |t: &Thread| {
            if let Some(place) = places.get(&t.id) {
                return place.clone();
            }
            if look::is_study(t, &study_dir) {
                return t!("mark-study").into();
            }
            t.project_id
                .as_ref()
                .and_then(|p| names.get(p).cloned())
                .unwrap_or_else(|| t!("sidebar-no-project").into())
        };
        let theme = cx.theme().clone();
        // What a row carries as it goes up past others.
        let see_through = ws.see_through();
        let surfaces = [false, true].map(|in_box| look::passing_surface(see_through, in_box, cx));
        let passing = move |in_box: bool| {
            (
                surfaces[usize::from(in_box)],
                px(fluent::control(look::ROW_RADIUS)),
            )
        };
        let cut_off: HashSet<String> = ws.interrupted.keys().cloned().collect();
        // Something to say: it needs the user, it's at work, a quit cut it off. At work, it stays
        // in its project, on show whatever the project's cap.
        let attention = |t: &Thread| {
            t.needs_you()
                || t.run_state == RunState::Working
                || cut_off.contains(&t.id)
                || self.graph.needs.contains(&t.id)
                || self.graph.waiting.contains(&t.id)
        };

        // Air at the end is the history's (under Settled), so the gap above Settled is a section's.
        let mut list = v_flex().pt_1().children(filter_note);
        // Every live thread is in its project (Study's sessions in Study), at a line's height:
        // pinned ones first, what's at work, then the quiet rest capped at three (an unread row
        // and the open one stay out). A project counts the threads it has in the Inbox too.
        let mut by_id: HashMap<String, Thread> = HashMap::new();
        let mut info: HashMap<String, GroupInfo> = HashMap::new();
        let mut fresh: Vec<LiveGroup> = vec![];
        {
            let mut groups: Vec<(String, String, Vec<Thread>)> = Vec::new();
            for t in live {
                let pid = if look::is_study(&t, &study_dir) {
                    STUDY.to_string()
                } else {
                    t.project_id.clone().unwrap_or_default()
                };
                let ix = groups.iter().position(|g| g.0 == pid).unwrap_or_else(|| {
                    groups.push((pid, project_of(&t), vec![]));
                    groups.len() - 1
                });
                groups[ix].2.push(t);
            }
            // A folder the user added has its header from the start, with or without threads: one
            // just added, or whose threads are all settled, is still in the list, with its menu
            // and "New thread here". (Folders only found in the agents' histories wait for a
            // live thread, or a new one holding a message.)
            if !searching {
                let kept = |pid: &str| ws.project_filter.as_deref().is_none_or(|f| f == pid);
                let mut add = |pid: &str, name: String| {
                    if kept(pid) && !groups.iter().any(|g| g.0 == pid) {
                        groups.push((pid.to_string(), name, vec![]));
                    }
                };
                let (holding, none) = ws.projects_with_unsent_draft();
                if none {
                    add("", t!("sidebar-no-project").into());
                }
                for p in ws.workspace_projects() {
                    let added = ws
                        .settings
                        .user_projects
                        .iter()
                        .any(|u| std::path::Path::new(u) == p.path);
                    if added {
                        add(&p.id, p.name.clone());
                    }
                }
                for p in holding {
                    add(&p.id, p.name.clone());
                }
            }
            // Groups with something to say first, then unread, then their newest activity.
            groups.sort_by(|a, b| {
                let busy = |g: &(String, String, Vec<Thread>)| g.2.iter().any(&attention);
                let unseen = |g: &(String, String, Vec<Thread>)| g.2.iter().any(|t| t.is_unseen());
                let newest = |g: &(String, String, Vec<Thread>)| {
                    g.2.iter().map(|t| t.updated_at).max().unwrap_or(0)
                };
                // Study's sessions go after every project: they're in none.
                (a.0 == STUDY)
                    .cmp(&(b.0 == STUDY))
                    .then(busy(b).cmp(&busy(a)))
                    .then(unseen(b).cmp(&unseen(a)))
                    .then(newest(b).cmp(&newest(a)))
                    .then_with(|| a.1.cmp(&b.1))
            });
            for (pid, name, threads) in groups {
                let total = threads.len();
                let rows = row_order(
                    threads
                        .into_iter()
                        .filter(|t| !in_inbox.contains(&t.id))
                        .collect(),
                    &attention,
                );
                // Pinned and at work: always on show, folded or not. The quiet rest fold away.
                let (kept, quiet): (Vec<Thread>, Vec<Thread>) = rows
                    .into_iter()
                    .partition(|t| t.pinned_at.is_some() || attention(t));
                let folded = self.collapsed_live.contains(&pid) && !searching;
                let open = self.open_live_projects.contains(&pid);
                let shown: HashSet<&str> = if open || searching {
                    quiet.iter().map(|t| t.id.as_str()).collect()
                } else {
                    let mut shown: HashSet<&str> = quiet
                        .iter()
                        .filter(|t| t.is_unseen() || selected.as_deref() == Some(t.id.as_str()))
                        .map(|t| t.id.as_str())
                        .collect();
                    for t in &quiet {
                        if shown.len() >= QUIET_SHOWN {
                            break;
                        }
                        shown.insert(t.id.as_str());
                    }
                    shown
                };
                let more = quiet.len() - shown.len();
                let rows: Vec<String> = kept
                    .iter()
                    .map(|t| t.id.clone())
                    .chain(
                        quiet
                            .iter()
                            .filter(|t| !folded && shown.contains(t.id.as_str()))
                            .map(|t| t.id.clone()),
                    )
                    .collect();
                let footer = !folded
                    && !searching
                    && ((!open && more > 0) || (open && quiet.len() > QUIET_SHOWN));
                info.insert(
                    pid.clone(),
                    GroupInfo {
                        name,
                        folded,
                        open,
                        more,
                        total,
                    },
                );
                fresh.push(LiveGroup { pid, rows, footer });
                by_id.extend(kept.into_iter().chain(quiet).map(|t| (t.id.clone(), t)));
            }
            if !inbox.is_empty() {
                let open = self.open_live_projects.contains(INBOX);
                let (rows, more) = inbox_rows(&inbox, open);
                let news = inbox.iter().filter(|(_, w)| !w.calls_for_you()).count();
                info.insert(
                    INBOX.to_string(),
                    GroupInfo {
                        name: t!("sidebar-inbox").into(),
                        open,
                        more,
                        total: inbox.len(),
                        ..GroupInfo::default()
                    },
                );
                fresh.insert(
                    0,
                    LiveGroup {
                        pid: INBOX.to_string(),
                        footer: news > NEWS_SHOWN,
                        rows,
                    },
                );
                by_id.extend(inbox.into_iter().map(|(t, _)| (t.id.clone(), t)));
            }
        }
        // While the pointer is in use over the sidebar its rows hold their places: a thread
        // answered, stopped or come back with news there mustn't slide another under the next
        // click. What changed shows once the pointer leaves (`hover_changed`) or rests there
        // (`HOLD_REST`: one left on a row it clicked isn't about to click again, and the list
        // mustn't wait on it for good); what the user does here (folding, "Show more", "Mark all
        // read", searching) shows at once. The headers hold with the rows: the Inbox's count is
        // what it lists.
        let before = self.shown.clone();
        let holding = self.holding(cx) && !searching;
        let layout: Vec<LiveGroup> = match self.shown.take().filter(|_| holding) {
            Some(held) => {
                self.deferred = held != fresh;
                if self.deferred {
                    for (pid, held_info) in std::mem::take(&mut self.shown_info) {
                        info.insert(pid, held_info);
                    }
                }
                let ws = self.workspace.read(cx);
                held.into_iter()
                    .map(|mut g| {
                        // A row that left the live list (settled, read, say) keeps its place till
                        // then; one archived or deleted goes.
                        for id in &g.rows {
                            if !by_id.contains_key(id) {
                                if let Some(t) = ws.thread(id).filter(|t| t.archived_at.is_none()) {
                                    by_id.insert(id.clone(), t.clone());
                                }
                            }
                        }
                        g.rows.retain(|id| by_id.contains_key(id));
                        g
                    })
                    .filter(|g| info.contains_key(&g.pid) || !g.rows.is_empty())
                    .collect()
            }
            None => {
                self.deferred = false;
                fresh
            }
        };
        self.shown = Some(layout.clone());
        self.shown_info = info.clone();
        let live_shown = !layout.is_empty();
        // A project with no thread to list (just added) has its header and no rows.
        let rows_shown = layout.iter().any(|g| !g.rows.is_empty());
        // Live rows whose thread went from every list drawn (archived, deleted; settled with the
        // history folded) fade where they were.
        if animate && let Some(before) = before {
            let drawn: HashSet<&str> = layout
                .iter()
                .flat_map(|g| g.rows.iter().map(String::as_str))
                .collect();
            let in_history: HashSet<&str> = if settled_open {
                settled.iter().map(|t| t.id.as_str()).collect()
            } else {
                HashSet::new()
            };
            for g in &before {
                for (ix, id) in g.rows.iter().enumerate() {
                    if drawn.contains(id.as_str())
                        || in_history.contains(id.as_str())
                        || by_id.contains_key(id)
                        || self.ghosts.iter().any(|x| &x.id == id)
                    {
                        continue;
                    }
                    let (Some((thread, _, card)), Some(height)) =
                        (self.last_rows.get(id), self.flip.borrow().height(id))
                    else {
                        continue;
                    };
                    let after = g.rows[..ix]
                        .iter()
                        .rev()
                        .find(|r| drawn.contains(r.as_str()))
                        .cloned();
                    let mut left = crate::motion::Spring::new(
                        crate::motion::SURFACE,
                        crate::motion::UNIT,
                        1.,
                        now,
                    );
                    left.set(0., true, now);
                    self.ghosts.push(Ghost {
                        id: id.clone(),
                        pid: g.pid.clone(),
                        after,
                        thread: thread.clone(),
                        card: *card,
                        height,
                        left,
                    });
                }
            }
        }
        self.ghosts
            .retain(|g| g.left.moving(now) && layout.iter().any(|l| l.pid == g.pid));
        let mut last_rows: HashMap<String, (Thread, String, bool)> = HashMap::new();
        // Each group's header and rows move as one (`flip_stack`).
        let mut live_groups: Vec<(SharedString, AnyElement)> = vec![];
        // Chats with no project sit among them but aren't one: the count leaves them out.
        let projects_shown = layout
            .iter()
            .filter(|g| ![INBOX, STUDY, ""].contains(&g.pid.as_str()))
            .count();
        let mut first_project = true;
        self.inbox_count = None;
        for g in layout {
            let pid = g.pid;
            let in_box = pid == INBOX;
            let is_project = !in_box && pid != STUDY;
            let air = look::group_gap(!in_box && !g.rows.is_empty());
            // Projects are things under one label; the Inbox above them is listed by what it's for.
            if is_project && first_project {
                // A row of its own, so a thread rising past it to the Inbox isn't painted under it.
                let label = look::section_label(
                    "section-projects",
                    t!("sidebar-projects"),
                    Some(projects_shown).filter(|n| *n > 0),
                    cx,
                );
                live_groups.push((
                    PROJECTS_LABEL.into(),
                    div()
                        .w_full()
                        .child(crate::motion::flip_row(
                            &flip,
                            format!("{PROJECTS_LABEL}-row"),
                            label,
                            now,
                            window,
                        ))
                        .into_any_element(),
                ));
                first_project = false;
            }
            // Each group leaves a little air under it, more when it's open, the same wherever it sorts,
            // so its rows never move against it as groups trade places.
            let mut group = if in_box {
                look::inbox_card()
            } else {
                v_flex().w_full()
            };
            let i = info.remove(&pid).unwrap_or_else(|| GroupInfo {
                name: names
                    .get(&pid)
                    .cloned()
                    .unwrap_or_else(|| t!("sidebar-no-project").into()),
                ..GroupInfo::default()
            });
            let head = if in_box {
                // "Mark all read" clears what only finished; what needs the user stays.
                let mark_read = (!finished.is_empty()).then(|| {
                    let ids = finished.clone();
                    div()
                        .id("inbox-mark-read")
                        .test_support()
                        .flex_none()
                        .text_size(px(look::SMALL_SIZE))
                        .text_color(theme.muted_foreground)
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme.foreground))
                        .child(t!("sidebar-mark-all-read"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| ws.mark_read(&ids, cx));
                            this.thaw(cx);
                        }))
                        .into_any_element()
                });
                self.inbox_count = Some(i.total);
                div()
                    .id("inbox")
                    .test_support()
                    .child(look::inbox_header(i.total, mark_read, cx))
                    .into_any_element()
            } else if pid == STUDY {
                // Study's sessions are no project's: a section of their own, its cap on each row.
                div()
                    .id("study-sessions")
                    .test_support()
                    .child(look::section_label(
                        "section-study",
                        t!("mark-study"),
                        Some(i.total),
                        cx,
                    ))
                    .into_any_element()
            } else {
                self.group_header(
                    "live",
                    &pid,
                    i.name.clone(),
                    Some(i.total),
                    Some(i.folded),
                    &paths,
                    cx,
                )
            };
            let (surface, radius) = passing(in_box);
            group = group.child(
                crate::motion::flip_row(&flip, format!("live-h-{pid}"), head, now, window)
                    .surface(surface, radius),
            );
            // The group's rows top to bottom, with what's fading away where it was.
            let mut seq: Vec<Result<&String, usize>> = g.rows.iter().map(Ok).collect();
            for (gx, ghost) in self.ghosts.iter().enumerate().filter(|(_, x)| x.pid == pid) {
                let at = match &ghost.after {
                    None => 0,
                    Some(a) => seq
                        .iter()
                        .position(|r| matches!(r, Ok(id) if *id == a))
                        .map_or(seq.len(), |p| p + 1),
                };
                seq.insert(at, Err(gx));
            }
            for row in seq {
                match row {
                    Ok(id) => {
                        let Some(t) = by_id.get(id) else { continue };
                        let sel = selected.as_deref() == Some(id.as_str());
                        last_rows.insert(id.clone(), (t.clone(), pid.clone(), in_box));
                        let row = if in_box {
                            self.inbox_row(t, &project_of(t), sel, cx)
                        } else {
                            self.live_line(t, sel, cx)
                        };
                        group = group.child(
                            crate::motion::flip_row(&flip, id.clone(), row, now, window)
                                .surface(surface, radius),
                        );
                    }
                    Err(gx) => {
                        let ghost = &self.ghosts[gx];
                        let left = ghost.left.frame(now, window).clamp(0., 1.);
                        let row = if ghost.card {
                            self.inbox_row(&ghost.thread, &project_of(&ghost.thread), false, cx)
                        } else {
                            self.live_line(&ghost.thread, false, cx)
                        };
                        // Out of the layout at once (the rows under it slide up to close the gap),
                        // it fades where it was, under them, inert: a click on it does nothing.
                        let row = div().h(px(0.)).child(crate::motion::inert(
                            div()
                                .absolute()
                                .top_0()
                                .left_0()
                                .w_full()
                                .h(px(ghost.height))
                                .opacity(left)
                                .child(row),
                        ));
                        group = group.child(
                            crate::motion::flip_row(&flip, ghost.id.clone(), row, now, window)
                                .fading(px(ghost.height)),
                        );
                    }
                }
            }
            if g.footer {
                let pid2 = pid.clone();
                let (id, label) = match (in_box, i.open) {
                    (true, true) => ("inbox-less".to_string(), t!("sidebar-show-less")),
                    (true, false) => (
                        "inbox-more".to_string(),
                        t!("sidebar-show-count-more", count = i.more),
                    ),
                    (false, true) => (format!("live-less-{pid}"), t!("sidebar-show-less")),
                    (false, false) if i.more > 0 => (
                        format!("live-more-{pid}"),
                        t!("sidebar-show-count-more", count = i.more),
                    ),
                    (false, false) => (format!("live-more-{pid}"), t!("sidebar-show-more")),
                };
                let toggle = cx.listener(move |this, _, _, cx| {
                    if !this.open_live_projects.remove(&pid2) {
                        this.open_live_projects.insert(pid2.clone());
                    }
                    this.thaw(cx);
                });
                group = group.child(
                    crate::motion::flip_row(
                        &flip,
                        format!("live-f-{pid}"),
                        self.show_more(id, label, in_box, cx, toggle),
                        now,
                        window,
                    )
                    .surface(surface, radius),
                );
            }
            // The Inbox's card moves its edges with the rows (`flip_frame`).
            let group = if in_box {
                crate::motion::flip_frame(&flip, look::inbox_card_look(cx), group)
                    .into_any_element()
            } else {
                group.into_any_element()
            };
            live_groups.push((
                format!("live-g-{pid}").into(),
                div().w_full().pb(px(air)).child(group).into_any_element(),
            ));
        }
        // Nothing live: the list says so, quietly, on the titles' line, where the Inbox would be
        // (above the projects, which may be there with no threads in them).
        if !rows_shown && !searching {
            let filtered = self.workspace.read(cx).project_filter.is_some();
            list = list.child(if filtered {
                look::empty_note(
                    "filter-empty",
                    t!("sidebar-project-empty"),
                    t!("sidebar-project-empty-note"),
                    cx,
                )
            } else {
                look::empty_note(
                    "inbox-zero",
                    if importing {
                        t!("sidebar-finding-threads")
                    } else {
                        t!("sidebar-inbox-zero")
                    },
                    t!("sidebar-inbox-zero-note"),
                    cx,
                )
            });
        }
        list = list.child(crate::motion::flip_stack(&flip, live_groups, now));
        self.last_rows = last_rows;
        // Threads living on other machines, under each machine's name (`machines`), as a project's
        // are under its own: what's at work there with its clock, the quiet rest capped at three,
        // what needs the user in the Inbox. One that can't be reached says since when, and why when
        // Trek can tell. Then the phones paired with this one. Both are Devices: places, not
        // projects, so a device's glyph stands where a project's badge would.
        let machines: Vec<(String, String, bool, Option<String>, bool, Vec<Thread>)> = {
            let ws = self.workspace.read(cx);
            ws.machines
                .list
                .iter()
                .map(|m| {
                    (
                        m.id().to_string(),
                        m.entry.name.clone(),
                        m.reachable(),
                        crate::machines::offline_note(m, &ws.machines.here),
                        ws.can_wake(m.id()),
                        m.listed().into_iter().cloned().collect::<Vec<_>>(),
                    )
                })
                // One with no threads is still a computer that's paired, as a phone is.
                .filter(|(.., threads)| !searching || !threads.is_empty())
                .collect()
        };
        // The iPhone app's pairings (a machine paired the other way round is a machine, not a
        // phone): connected now, or when each was last seen. Out of a search, which they have no
        // threads for.
        let phones: Vec<(String, String, bool, String)> = if searching {
            vec![]
        } else {
            self.workspace
                .read(cx)
                .remote
                .as_ref()
                .map(|r| {
                    r.devices
                        .iter()
                        .filter(|d| d.is_phone())
                        .map(|d| {
                            let on = r.connected.contains(&d.device_id);
                            (
                                d.device_id.clone(),
                                d.name.clone(),
                                on,
                                look::phone_seen(on, d.last_seen_at, d.paired_at),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut devices = v_flex().w_full();
        let mut device_count = 0;
        for (host, name, reachable, offline, can_wake, threads) in machines {
            let total = threads.len();
            let mut threads: Vec<Thread> = row_order(
                threads
                    .into_iter()
                    .filter(|t| !in_inbox.contains(&t.id))
                    .collect(),
                &attention,
            );
            // Like a project's: what's at work, unread and the open thread, then the newest up to
            // three; the rest behind "Show more".
            let quiet = threads.iter().filter(|t| !attention(t)).count();
            let more_key = format!("\u{0}machine:{host}");
            let open = searching || self.open_live_projects.contains(&more_key);
            if !open {
                let mut kept = 0;
                threads.retain(|t| {
                    if attention(t) {
                        return true;
                    }
                    let keep = t.is_unseen()
                        || selected.as_deref() == Some(t.id.as_str())
                        || kept < MACHINE_SHOWN;
                    kept += keep as usize;
                    keep
                });
            }
            let more = quiet - threads.iter().filter(|t| !attention(t)).count();
            let header = h_flex()
                .id(SharedString::from(format!("machine-head-{host}")))
                .test_support()
                .mx_2()
                .px(px(ROW_INSET))
                .h(px(look::LINE_H))
                .gap(px(look::MARK_GAP))
                .child(look::device_glyph(false, reachable, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(look::TITLE_SIZE))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(if reachable {
                            theme.foreground
                        } else {
                            theme.foreground.opacity(0.6)
                        })
                        .child(name),
                )
                .when(total > 0, |el| {
                    el.child(look::trailing(
                        Some(format!("machine-count-{host}")),
                        total.to_string(),
                        theme.muted_foreground,
                    ))
                });
            let air = look::group_gap(!threads.is_empty());
            let mut group = v_flex().w_full().pb(px(air)).child(header);
            device_count += 1;
            if let Some(note) = offline {
                let ws = self.workspace.clone();
                let wakes = host.clone();
                group = group.child(
                    h_flex()
                        .id(SharedString::from(format!("machine-offline-{host}")))
                        .test_support()
                        .mx_2()
                        .pl(px(TEXT_INSET))
                        // Wake's word, not its button's edge, ends where the rows' do.
                        .pr(px(if can_wake {
                            ROW_INSET - space::M
                        } else {
                            ROW_INSET
                        }))
                        .pb_1()
                        .gap_2()
                        .items_start()
                        .text_size(px(look::META_SIZE))
                        .text_color(theme.muted_foreground)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .when(can_wake, |el| el.py(px(space::HAIR)))
                                .child(note),
                        )
                        .when(can_wake, |el| {
                            el.child(
                                Button::new(SharedString::from(format!(
                                    "machine-side-wake-{host}"
                                )))
                                .small()
                                .ghost()
                                .label(t!("wake-button"))
                                .on_click(move |_, _, cx| {
                                    ws.update(cx, |ws, cx| ws.wake_machine(&wakes, cx))
                                }),
                            )
                        }),
                );
            }
            for t in &threads {
                let sel = selected.as_deref() == Some(t.id.as_str());
                group = group.child(self.live_line(t, sel, cx));
            }
            if !searching && (more > 0 || open && quiet > MACHINE_SHOWN) {
                let (id, label) = if open {
                    (format!("machine-less-{host}"), t!("sidebar-show-less"))
                } else {
                    (
                        format!("machine-more-{host}"),
                        t!("sidebar-show-count-more", count = more),
                    )
                };
                let toggle = cx.listener(move |this, _, _, cx| {
                    if !this.open_live_projects.remove(&more_key) {
                        this.open_live_projects.insert(more_key.clone());
                    }
                    cx.notify();
                });
                group = group.child(self.show_more(id, label, false, cx, toggle));
            }
            devices = devices.child(group);
        }
        for (id, name, connected, seen) in phones {
            devices = devices.child(
                div().w_full().pb(px(look::GROUP_GAP)).child(
                    h_flex()
                        .id(SharedString::from(format!("phone-{id}")))
                        .test_support()
                        .mx_2()
                        .px(px(ROW_INSET))
                        .h(px(look::LINE_H))
                        .gap(px(look::MARK_GAP))
                        .rounded(px(fluent::control(look::ROW_RADIUS)))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme.list_hover))
                        .active(|s| s.bg(theme.list_active))
                        .child(look::device_glyph(true, connected, cx))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(look::TITLE_SIZE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(if connected {
                                    theme.foreground
                                } else {
                                    theme.foreground.opacity(0.6)
                                })
                                .child(name),
                        )
                        .child(look::trailing(
                            Some(format!("phone-seen-{id}")),
                            seen,
                            theme.muted_foreground,
                        ))
                        .tip(t!("sidebar-devices-tip"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.workspace.update(cx, |ws, cx| {
                                ws.navigate(Route::Settings(SettingsPage::Mobile), cx)
                            })
                        })),
                ),
            );
            device_count += 1;
        }
        let any_device = device_count > 0;
        if any_device {
            list = list
                .child(
                    div()
                        .id("devices")
                        .test_support()
                        .child(look::section_label(
                            "section-devices",
                            t!("sidebar-devices"),
                            Some(device_count),
                            cx,
                        )),
                )
                .child(devices);
        }

        // Settled history, grouped by project (Codex style): a row that folds, at the end, its
        // count in the right-hand column.
        let mut history = v_flex().pb_3();
        if settled_count > 0 {
            let mut groups: Vec<(String, String, Vec<Thread>)> = Vec::new();
            for t in settled {
                let pid = if look::is_study(&t, &study_dir) {
                    STUDY.to_string()
                } else {
                    t.project_id.clone().unwrap_or_default()
                };
                match groups.iter_mut().find(|g| g.0 == pid) {
                    Some(g) => g.2.push(t),
                    None => {
                        let name = project_of(&t);
                        groups.push((pid, name, vec![t]));
                    }
                }
            }
            history = history.child(crate::motion::flip_row(
                &flip,
                "settled-toggle",
                div()
                    .pt(px(look::SECTION_GAP - look::GROUP_GAP))
                    .pb(px(look::GROUP_GAP))
                    .child(self.settled_row(settled_count, settled_open, cx)),
                now,
                window,
            ));
            if settled_open {
                let mut settled_groups: Vec<(SharedString, AnyElement)> = vec![];
                for (pid, name, items) in groups {
                    let open = self.open_projects.contains(&pid);
                    let shown = if open || searching {
                        items.len()
                    } else {
                        items.len().min(5)
                    };
                    let pid2 = pid.clone();
                    let folded = self.collapsed_settled.contains(&pid) && !searching;
                    let mut group =
                        v_flex()
                            .w_full()
                            .pb(px(look::GROUP_GAP))
                            .child(crate::motion::flip_row(
                                &flip,
                                format!("settled-h-{pid}"),
                                self.group_header(
                                    "settled",
                                    &pid,
                                    name.clone(),
                                    Some(items.len()),
                                    Some(folded),
                                    &paths,
                                    cx,
                                ),
                                now,
                                window,
                            ));
                    for t in items.iter().take(if folded { 0 } else { shown }) {
                        let (surface, radius) = passing(false);
                        group = group.child(
                            crate::motion::flip_row(
                                &flip,
                                t.id.clone(),
                                self.line(t, selected.as_deref() == Some(&t.id), cx),
                                now,
                                window,
                            )
                            .surface(surface, radius),
                        );
                    }
                    if items.len() > 5 && !searching && !folded {
                        let toggle = cx.listener(move |this, _, _, cx| {
                            if !this.open_projects.remove(&pid2) {
                                this.open_projects.insert(pid2.clone());
                            }
                            cx.notify();
                        });
                        group = group.child(
                            self.show_more(
                                format!("more-{pid}"),
                                if open {
                                    t!("sidebar-show-less")
                                } else {
                                    t!("sidebar-show-more")
                                }
                                .to_string(),
                                false,
                                cx,
                                toggle,
                            ),
                        );
                    }
                    settled_groups
                        .push((format!("settled-g-{pid}").into(), group.into_any_element()));
                }
                history = history.child(crate::motion::flip_stack(&flip, settled_groups, now));
            }
        }
        // What the user archived, after Settled, to bring back. Out of a search, which doesn't
        // look there.
        let archived: Vec<Thread> = if searching {
            vec![]
        } else {
            self.workspace.read(cx).archived.clone()
        };
        if !archived.is_empty() {
            history = history.child(crate::motion::flip_row(
                &flip,
                "archived-toggle",
                div()
                    .when(settled_count == 0, |el| {
                        el.pt(px(look::SECTION_GAP - look::GROUP_GAP))
                    })
                    .pb(px(look::GROUP_GAP))
                    .child(self.archived_row(archived.len(), self.archived_open, cx)),
                now,
                window,
            ));
            if self.archived_open {
                for t in &archived {
                    history = history.child(crate::motion::flip_row(
                        &flip,
                        format!("archived-{}", t.id),
                        self.archived_line(t, cx),
                        now,
                        window,
                    ));
                }
            }
        }
        // A search that finds nothing says so, in place of an empty list.
        if searching && !live_shown && settled_count == 0 && !any_device {
            let q = self.workspace.read(cx).search.trim().to_string();
            list = list.child(look::empty_note(
                "search-empty",
                t!("sidebar-nothing-matches", q = q),
                t!("sidebar-search-covers"),
                cx,
            ));
        }

        self.flip.borrow_mut().end();
        if self.deferred {
            self.release_when_rested(cx);
        }
        let backing = crate::backgrounds::sidebar_list_backing(
            &self.workspace.read(cx).settings.appearance,
            cx,
        );
        v_flex()
            .id("sidebar")
            .test_support()
            .w(px(self.width))
            .h_full()
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| this.hover_changed(*hovered, cx)))
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, _, cx| this.pointer_moved(cx)))
            .flex_none()
            .when(!self.workspace.read(cx).see_through(), |el| {
                el.bg(theme.sidebar)
            })
            .child(self.top(cx))
            .child(
                div()
                    .id("sidebar-scroll")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(crate::motion::flip_scope(
                        &flip,
                        v_flex()
                            .w_full()
                            .child(crate::plugins::render::surface(
                                trek_core::plugins::Surface::ThreadList,
                                v_flex()
                                    .w_full()
                                    .child(list)
                                    .child(history)
                                    .into_any_element(),
                                self.plugin_place(cx),
                                cx,
                            ))
                            // Over ASCII art: a backing under the rows so their grey text keeps
                            // 3:1, fading out below them, where the art shows clear.
                            .when_some(backing, |el, a| el.bg(theme.sidebar.opacity(a))),
                    ))
                    .when_some(backing, |el, a| {
                        el.child(div().w_full().h(px(56.)).bg(linear_gradient(
                            180.,
                            linear_color_stop(theme.sidebar.opacity(a), 0.),
                            linear_color_stop(theme.sidebar.opacity(0.), 1.),
                        )))
                    }),
            )
            .child(self.footer(cx))
            .children(self.open_card(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{inbox_rows, row_order};
    use crate::workspace::attention::Why;
    use trek_core::store::{Store, Thread};
    use trek_core::{AgentId, Effort, HandHolding, RunState};

    fn thread(s: &Store, title: &str, state: RunState, age: i64) -> Thread {
        let mut t = s
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::Medium,
                HandHolding::Auto,
            )
            .unwrap();
        t.title = title.into();
        t.run_state = state;
        t.updated_at = 1_000_000 - age;
        t.last_seen_at = t.updated_at;
        t
    }

    fn titles(threads: Vec<Thread>) -> Vec<String> {
        threads.into_iter().map(|t| t.title).collect()
    }

    #[test]
    fn a_project_lists_what_is_pinned_then_what_is_at_work_then_the_rest_newest_first() {
        let s = Store::in_memory().unwrap();
        let mut pinned = thread(&s, "pinned", RunState::Idle, 9_000);
        pinned.pinned_at = Some(5);
        let mut unread = thread(&s, "unread", RunState::Idle, 8_000);
        unread.last_seen_at = 0;
        let threads = vec![
            thread(&s, "older", RunState::Idle, 3_000),
            thread(&s, "running", RunState::Working, 7_000),
            unread,
            thread(&s, "newer", RunState::Idle, 1_000),
            pinned,
        ];
        let order = row_order(threads, |t| t.run_state == RunState::Working);
        assert_eq!(
            titles(order),
            ["pinned", "running", "unread", "newer", "older"]
        );
    }

    #[test]
    fn the_inbox_shows_all_that_calls_for_you_and_caps_the_news() {
        let s = Store::in_memory().unwrap();
        let asks = |n: usize| {
            (
                thread(&s, &format!("asks {n}"), RunState::NeedsYou, 0),
                Why::Approval("run x".into()),
            )
        };
        let done = |n: usize| {
            (
                thread(&s, &format!("done {n}"), RunState::Idle, 0),
                Why::Finished,
            )
        };
        let mut inbox: Vec<(Thread, Why)> = (0..6).map(asks).collect();
        inbox.push((thread(&s, "cut", RunState::Idle, 0), Why::CutShort));
        inbox.extend((0..7).map(done));
        let name = |id: &String| {
            inbox
                .iter()
                .find(|(t, _)| &t.id == id)
                .map(|(t, _)| t.title.clone())
                .unwrap()
        };
        let (rows, more) = inbox_rows(&inbox, false);
        let shown: Vec<String> = rows.iter().map(name).collect();
        assert_eq!(shown.len(), 6 + super::NEWS_SHOWN);
        assert!(shown[..6].iter().all(|t| t.starts_with("asks")));
        assert_eq!(
            shown[6], "cut",
            "a turn cut short comes before what finished"
        );
        assert_eq!(more, 8 - super::NEWS_SHOWN);
        let (rows, more) = inbox_rows(&inbox, true);
        assert_eq!((rows.len(), more), (inbox.len(), 0));
    }
}
