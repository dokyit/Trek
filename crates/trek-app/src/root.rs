//! The main window: title bar, sidebar, and the routed content area.

use crate::basecamp::Basecamp;
use crate::command_palette::CommandPalette;
use crate::composer::Composer;
use crate::fluent;
use crate::onboarding::Onboarding;
use crate::panels::RightPanel;
use crate::panels::terminal::Job;
use crate::scale::{height, radius, space, text, to_rems};
use crate::settings_view::{SettingsNav, SettingsView};
use crate::sidebar::Sidebar;
use crate::thread_view::{CardKey, ThreadView};
use crate::ui::KeyboardReachable as _;
use crate::ui::Tip as _;
use crate::working_bar::WorkingBar;
use crate::workspace::{
    EditorCommand, Route, Scope, SettingsPage, UndoAction, Workspace, WorkspaceEvent,
};
use crate::*;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, StyledExt as _, TitleBar,
    h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

pub mod split;

/// The sidebar as it opens (and in the editor's own side bar): the user's own width is
/// `Workspace::sidebar_width`.
pub const SIDEBAR_WIDTH: f32 = trek_core::settings::DEFAULT_SIDEBAR_WIDTH;
/// What the pinned hub needs: its own column and a transcript 600 wide beside it.
const HUB_ROOM: f32 = 600. + 316.;
/// The pinned hub's column.
const HUB_COLUMN: f32 = 316.;

/// How far the mode arriving (the editor, or Agents back) slides in from its side.
const MODE_SLIDE: f32 = 14.;

/// Below this window width the title bar takes its compact form.
const TITLE_NARROW: f32 = 1000.;

pub struct TrekWindow {
    workspace: Entity<Workspace>,
    pub sidebar: Entity<Sidebar>,
    pub thread_view: Entity<ThreadView>,
    pub composer: Entity<Composer>,
    settings: Entity<SettingsView>,
    settings_nav: Entity<SettingsNav>,
    pub basecamp: Entity<Basecamp>,
    pub notes: Entity<crate::notes::NotesView>,
    pub designs: Entity<crate::designs::DesignsView>,
    pub bots: Entity<crate::bots::BotsView>,
    pub study: Entity<crate::study::StudyView>,
    /// The plugin page the main pane shows: its web view exists only while one is open.
    pub page_host: Entity<crate::plugins::page::PageHost>,
    pub right_panel: Entity<RightPanel>,
    /// The terminal docked under the chat (⌃`).
    pub terminal_dock: Entity<crate::terminal_dock::TerminalDock>,
    pub working_bar: Entity<WorkingBar>,
    /// What the thread's agent runs in the background, above the composer.
    pub background_strip: Entity<crate::background_strip::BackgroundStrip>,
    /// Editor mode's workbench. It keeps the open files' tabs, which a lone `Route::Editor` in
    /// the harness shows too.
    pub ide: Entity<crate::ide::IdeWorkbench>,
    title: Entity<WindowTitle>,
    onboarding: Entity<Onboarding>,
    pub palette: Entity<CommandPalette>,
    /// Attachments up close, over everything else in the window.
    pub preview: Entity<crate::image_preview::ImagePreview>,
    /// What the updater has to say, when it's asked.
    pub update_card: Entity<crate::update_card::UpdateCard>,
    /// After an update, the painting clearing off the window.
    pub reveal: Entity<crate::cover::Reveal>,
    /// Takes keyboard focus when whatever had it leaves the screen (the composer, once a settings
    /// page opens): with nothing focused, keys reach none of the window's shortcuts, ⌘K included.
    focus: FocusHandle,
    /// The composer changed since the last frame: lay it out from its content again rather than
    /// reusing its cached frame (see `Composer::element`).
    composer_changed: bool,
    /// Right-panel resize in progress: (pointer x at grab, width at grab).
    panel_drag: Option<(Pixels, f32)>,
    /// Sidebar resize in progress: pointer x at grab, the width at grab (0 from the folded
    /// edge), and the width it had before this drag, which a drag that folds it keeps.
    sidebar_drag: Option<(Pixels, f32, f32)>,
    /// The right pane of a split (`split`), while there is one.
    pub beside: Option<split::BesidePane>,
    /// The split's threads when last looked: left and right.
    split_shown: Option<(String, String)>,
    /// The split's divider in hand.
    split_drag: Option<split::SplitDrag>,
    /// The left button is down from a press in the pane without the focus: that pane, and the
    /// composer that had the keyboard (`pane_press_ended`).
    pane_press: Option<(crate::workspace::split::Pane, Entity<Composer>)>,
    /// What the window was last told about its glass (`ui::apply_glass`).
    pub glass_applied: Option<crate::ui::GlassState>,
    /// How far the sidebar is out (1) or folded away (0), on a spring the title bar shares: a
    /// second ⌘B mid-way turns it round where it is.
    pub sidebar_motion: SharedSpring,
    /// Agents (0) to the editor (1): the two cross over on a spring as the mode switches.
    pub mode_motion: crate::motion::Spring,
    /// The last frame was mid-way between the modes (see `mode_motion`'s use in `render`).
    mode_fading: bool,
    /// The tools panel coming out from the window's right edge (1) or gone back into it (0), and
    /// growing from its side to fill the window (1) or back (0). On `SURFACE` when the pointer
    /// does it; at once from the keyboard (⌘J) and without motion.
    pub panel_motion: crate::motion::Spring,
    pub panel_fill: crate::motion::Spring,
    /// With `TREK_FORCE_ACTIVE`, frames for the window while it's hidden (see `mascot::force_active`).
    _hidden_frames: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

pub type SharedSpring = std::rc::Rc<std::cell::RefCell<crate::motion::Spring>>;

/// The sidebar's spring at `now`, headed for out or folded as `collapsed` says; `window` gets
/// frames while it moves. The window and its title bar each ask (they agree: the same spring).
fn sidebar_shown(
    spring: &SharedSpring,
    collapsed: bool,
    motion: bool,
    now: std::time::Instant,
    window: &Window,
) -> f32 {
    let mut s = spring.borrow_mut();
    s.set_with(
        toggle_feel(window),
        if collapsed { 0. } else { 1. },
        motion,
        now,
    );
    s.frame(now, window).clamp(0., 1.)
}

/// The spring a surface toggles on: `QUICK` when a key did it (⌘B, the switch to the editor:
/// done tens of times a day, so it wants to be over), `SURFACE` when the pointer did. Read as the
/// target changes, so a mouse moved mid-flight doesn't change how it goes.
fn toggle_feel(window: &Window) -> gpui_kit::SpringConfig {
    if window.last_input_was_keyboard() {
        crate::motion::QUICK
    } else {
        crate::motion::SURFACE
    }
}

/// The chat column never gets narrower than this while the right panel is open.
const MIN_CHAT: f32 = 440.;

/// Whether the sidebar steps aside for the open tools panel: the window can't fit the sidebar,
/// the chat at its narrowest and the panel at its narrowest.
pub fn sidebar_yields(
    window_width: f32,
    sidebar_width: f32,
    panel_open: bool,
    in_settings: bool,
) -> bool {
    panel_open
        && !in_settings
        && window_width - sidebar_width - 16. < MIN_CHAT + crate::panels::MIN_PANEL
}

/// The tools panel's width while its left edge is dragged: grabbed at `from` when it was `start`
/// wide, the pointer now at `x`. Pulled left it widens, pushed right it narrows, within
/// `MIN_PANEL` and `max` (and no wider than `max` when the window leaves less than `MIN_PANEL`).
pub fn panel_drag_width(start: f32, from: f32, x: f32, max: f32) -> f32 {
    let min = crate::panels::MIN_PANEL.min(max);
    (start + (from - x)).clamp(min, max)
}

/// The most the sidebar may be in a window `window_width` wide: the chat keeps its width.
pub fn sidebar_room(window_width: f32) -> f32 {
    window_width - MIN_CHAT - 16.
}

/// Whether the tools panel floats over the chat rather than beside it: when `room` (the width
/// beside the sidebar, if any) would leave the chat too narrow to read.
pub fn overlay_panel(room: f32) -> bool {
    room < MIN_CHAT * 0.8 + crate::panels::MIN_PANEL
}

/// Whether the panel that's open beside a board stands at the window's right edge, from its top
/// to its bottom, with `room` beside the sidebar. Not on Windows, whose own buttons are there.
fn panel_docks(panel: &RightPanel, room: f32) -> bool {
    !fluent::WINDOWS && panel.open && !panel.full && !overlay_panel(room)
}

/// ⌘B and the title bar's button. With the sidebar stepped aside for the tools panel, showing it
/// closes the panel to make room.
fn toggle_sidebar(
    workspace: &Entity<Workspace>,
    right_panel: &Entity<RightPanel>,
    window: &Window,
    cx: &mut App,
) {
    let in_settings = matches!(workspace.read(cx).route, Route::Settings(_));
    let window_width = window.viewport_size().width.as_f32();
    if sidebar_yields(
        window_width,
        workspace.read(cx).sidebar_width(window_width),
        right_panel.read(cx).open,
        in_settings,
    ) {
        right_panel.update(cx, |p, cx| p.toggle(cx));
        workspace.update(cx, |ws, cx| {
            ws.put_sidebar(false);
            cx.notify();
        });
        return;
    }
    workspace.update(cx, |ws, cx| {
        let folded = ws.sidebar_folded();
        ws.put_sidebar(!folded);
        cx.notify();
    })
}

impl TrekWindow {
    pub fn new(workspace: Entity<Workspace>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Its close button asks about unsaved edits, and where the app ends with its main window
        // it's the Quit command, which asks about agents at work (`main_window_should_close`).
        window.on_window_should_close(cx, main_window_should_close);
        // What the taskbar and window switchers label it with.
        window.set_window_title(trek_core::APP_NAME);
        let sidebar = cx.new(|cx| Sidebar::new(workspace.clone(), window, cx));
        let composer = cx.new(|cx| Composer::new(workspace.clone(), Scope::Main, window, cx));
        let thread_view = cx.new(|cx| {
            ThreadView::new(composer.clone(), workspace.clone(), Scope::Main, window, cx)
        });
        let card = thread_view.read(cx).card_reach();
        composer.update(cx, |c, _| c.reach_card(card));
        let working_bar = cx.new(|cx| WorkingBar::new(workspace.clone(), Scope::Main, window, cx));
        let background_strip = cx.new(|cx| {
            crate::background_strip::BackgroundStrip::new(
                workspace.clone(),
                Scope::Main,
                window,
                cx,
            )
        });
        let handle = window.window_handle();
        // Notified: what follows a window (the taskbar badge) is put on the new one.
        workspace.update(cx, |ws, cx| {
            ws.main_window = Some(handle);
            cx.notify();
        });
        // The next launch opens the main window where this one is left.
        // The display's own scale (the window's is that times the interface's zoom).
        let display_scale = |window: &Window| window.scale_factor() / window.ui_zoom();
        let mut scale = display_scale(window);
        cx.observe_window_bounds(window, move |_, window, cx| {
            crate::window_place::remember(window, cx);
            if display_scale(window) != std::mem::replace(&mut scale, display_scale(window)) {
                crate::system::scale_changed(window, cx);
            }
            // Resized: the zoom as it fits now (`zoom::fitted`).
            crate::zoom::fit(window, cx);
        })
        .detach();
        let settings = cx.new(|cx| SettingsView::new(workspace.clone(), window, cx));
        let onboarding = cx.new(|cx| Onboarding::new(workspace.clone(), window, cx));
        let settings_nav = cx.new(|cx| SettingsNav::new(workspace.clone(), cx));
        let basecamp = cx.new(|cx| Basecamp::new(workspace.clone(), cx));
        let notes = cx.new(|cx| crate::notes::NotesView::new(workspace.clone(), window, cx));
        let designs = cx.new(|cx| crate::designs::DesignsView::new(workspace.clone(), window, cx));
        let bots = cx.new(|cx| crate::bots::BotsView::new(workspace.clone(), window, cx));
        // Bots are read from the start: their messages, schedules and the sidebar's count don't
        // wait for the page to be opened.
        workspace.update(cx, |ws, cx| ws.bots_ensure(cx));
        let study = cx.new(|cx| {
            crate::study::StudyView::new(workspace.clone(), composer.clone(), window, cx)
        });
        let page_host =
            cx.new(|cx| crate::plugins::page::PageHost::new(workspace.clone(), window, cx));
        let ide = cx.new(|cx| crate::ide::IdeWorkbench::new(workspace.clone(), window, cx));
        let saved_width = workspace.read(cx).settings.layout.right_panel_width;
        let right_panel = cx.new(|_| {
            let mut p = RightPanel::new(workspace.clone());
            p.width = saved_width.max(crate::panels::MIN_PANEL);
            p.designs = Some(designs.clone());
            p
        });
        // The Browser was the tool on show when Trek last ran, with its tabs kept: it opens again,
        // its tabs back (`browser_tabs`), once the window is up. Its width is the panel's, kept
        // in the settings' layout.
        if crate::panels::browser::shown_at_launch(workspace.read(cx)) {
            let panel = right_panel.clone();
            cx.defer_in(window, move |_, window, cx| {
                panel.update(cx, |p, cx| {
                    p.open_tool(crate::workspace::PanelTool::Browser, window, cx)
                });
            });
        }
        let terminal_dock =
            cx.new(|cx| crate::terminal_dock::TerminalDock::new(workspace.clone(), cx));
        let palette = cx.new(|cx| {
            CommandPalette::new(
                workspace.clone(),
                right_panel.clone(),
                basecamp.clone(),
                window,
                cx,
            )
        });
        let now = crate::motion::now(cx);
        let sidebar_motion: SharedSpring =
            std::rc::Rc::new(std::cell::RefCell::new(crate::motion::Spring::new(
                crate::motion::SURFACE,
                crate::motion::UNIT,
                if workspace.read(cx).sidebar_folded() {
                    0.
                } else {
                    1.
                },
                now,
            )));
        let (panel_motion, panel_fill) = {
            let p = right_panel.read(cx);
            let at = |v: bool| {
                crate::motion::Spring::new(
                    crate::motion::SURFACE,
                    crate::motion::UNIT,
                    if v { 1. } else { 0. },
                    now,
                )
            };
            (at(p.open), at(p.open && p.full))
        };
        let mode_motion = crate::motion::Spring::new(
            crate::motion::SURFACE,
            crate::motion::UNIT,
            if workspace.read(cx).ide() { 1. } else { 0. },
            now,
        );
        let title = cx.new(|cx| {
            WindowTitle::new(
                workspace.clone(),
                right_panel.clone(),
                designs.clone(),
                sidebar_motion.clone(),
                cx,
            )
        });
        let preview = cx.new(|cx| crate::image_preview::ImagePreview::new(window, cx));
        let update_card = cx.new(|cx| crate::update_card::UpdateCard::new(workspace.clone(), cx));
        let reveal = cx.new(|cx| crate::cover::Reveal::new(workspace.clone(), cx));
        let subscriptions = vec![
            // The dock's showing and hiding changes the chat column's layout.
            cx.observe(&terminal_dock, |_, _, cx| cx.notify()),
            // Open files follow checkouts and rewinds in the workbench, which keeps them.
            cx.observe_in(&workspace, window, |this, _, window, cx| {
                let board = this.workspace.read(cx).route == Route::Designs;
                this.right_panel.update(cx, |p, cx| {
                    p.beside_board(board, window, cx);
                    p.sync_native(cx)
                });
                cx.notify();
            }),
            // Toasts, alerts, the palette from elsewhere and bringing this window forward are
            // handled app-wide (`init`), so they keep working while this window is closed.
            cx.subscribe_in(
                &workspace,
                window,
                |this, _, event: &WorkspaceEvent, window, cx| match event {
                    WorkspaceEvent::Toast { .. }
                    | WorkspaceEvent::Failure { .. }
                    | WorkspaceEvent::Attention { .. }
                    | WorkspaceEvent::ActivateMain
                    | WorkspaceEvent::OpenPalette => {}
                    // Settings' to hear (`manager_login_ended`).
                    WorkspaceEvent::SetupFinished { .. } => {}
                    WorkspaceEvent::OpenUpdateCard { whats_new } => this
                        .update_card
                        .update(cx, |card, cx| card.open(*whats_new, window, cx)),
                    // Its composer's (`Composer::open_stop`).
                    WorkspaceEvent::ChooseStop { .. } => {}
                    // The editor's AI side bar takes these (`ide::ai::AiPane`).
                    WorkspaceEvent::FocusAiInput
                    | WorkspaceEvent::ReviewChanged { .. }
                    | WorkspaceEvent::AddToChat(_) => {}
                    // The board of designs takes it (`designs::DesignsView`).
                    WorkspaceEvent::DesignAsked { .. } => {}
                    WorkspaceEvent::OpenReview { thread }
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        let thread = thread.clone();
                        this.ide
                            .update(cx, |ide, cx| ide.open_review(thread, window, cx));
                    }
                    WorkspaceEvent::OpenReview { .. } => {}
                    WorkspaceEvent::BringPage(None) => {
                        if let Some(browser) = this.right_panel.read(cx).browser() {
                            browser.update(cx, |b, cx| b.leave_part(cx));
                        }
                    }
                    WorkspaceEvent::BringPage(Some(take)) => {
                        let browser = this.right_panel.read(cx).browser();
                        let page = browser.map(|b| b.update(cx, |b, cx| b.bring(*take, cx)));
                        this.designs.update(cx, |d, cx| d.page_coming(page, cx));
                    }
                    WorkspaceEvent::FocusComposer
                    | WorkspaceEvent::InsertIntoComposer(_)
                    | WorkspaceEvent::AttachImage(_)
                        if this.workspace.read(cx).ide() => {}
                    // Basecamp has no composer: it takes the keys itself (Esc goes back).
                    WorkspaceEvent::FocusComposer
                        if this.workspace.read(cx).route == Route::Basecamp =>
                    {
                        this.basecamp.read(cx).focus_handle().focus(window, cx)
                    }
                    // Nor have notes: the note's text takes them.
                    WorkspaceEvent::FocusComposer
                        if this.workspace.read(cx).route == Route::Notes =>
                    {
                        this.notes.read(cx).focus_handle(cx).focus(window, cx)
                    }
                    WorkspaceEvent::FocusComposer
                        if this.workspace.read(cx).route == Route::Designs =>
                    {
                        this.designs.update(cx, |d, cx| d.take_keys(window, cx))
                    }
                    // Bots has a composer of its own.
                    WorkspaceEvent::FocusComposer
                        if this.workspace.read(cx).route == Route::Bots =>
                    {
                        this.bots.update(cx, |b, cx| b.take_keys(window, cx))
                    }
                    WorkspaceEvent::FocusComposer => this
                        .focused_composer(window, cx)
                        .update(cx, |c, cx| c.focus(window, cx)),
                    // The editor has its terminal in the bottom panel; other tools are the harness's.
                    WorkspaceEvent::OpenTool(crate::workspace::PanelTool::Terminal)
                        if this.workspace.read(cx).ide() =>
                    {
                        this.ide.update(cx, |ide, cx| {
                            ide.show_panel(crate::ide::PanelTab::Terminal, window, cx)
                        });
                    }
                    // The harness's terminal is the dock under the chat.
                    WorkspaceEvent::OpenTool(crate::workspace::PanelTool::Terminal) => {
                        this.workspace
                            .update(cx, |ws, cx| ws.set_mode(crate::workspace::Mode::Agents, cx));
                        this.terminal_dock.update(cx, |d, cx| d.show(window, cx));
                    }
                    WorkspaceEvent::OpenPluginPanel { plugin, panel } => {
                        let (plugin, panel) = (plugin.clone(), panel.clone());
                        this.workspace
                            .update(cx, |ws, cx| ws.set_mode(crate::workspace::Mode::Agents, cx));
                        this.right_panel
                            .update(cx, |p, cx| p.open_plugin_panel(&plugin, &panel, window, cx));
                    }
                    WorkspaceEvent::OpenTool(tool) => {
                        let tool = *tool;
                        this.workspace
                            .update(cx, |ws, cx| ws.set_mode(crate::workspace::Mode::Agents, cx));
                        this.right_panel
                            .update(cx, |p, cx| p.open_tool(tool, window, cx));
                    }
                    WorkspaceEvent::Simulator {
                        activity, follow, ..
                    } => {
                        let (activity, follow) = (activity.clone(), *follow);
                        this.right_panel.update(cx, |p, cx| {
                            p.simulator_activity(activity, follow, window, cx)
                        });
                    }
                    // An agent's browser call: the main window's Browser runs it.
                    WorkspaceEvent::BrowserUse(slot)
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        if let Some(call) = slot.borrow_mut().take() {
                            this.right_panel
                                .update(cx, |p, cx| p.browser_call(call, window, cx));
                        }
                    }
                    WorkspaceEvent::BrowserUse(_) => {}
                    // A purchase's fill: the main window's Browser makes it.
                    WorkspaceEvent::PaymentFill(slot)
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        if let Some(fill) = slot.borrow_mut().take() {
                            this.right_panel
                                .update(cx, |p, cx| p.payment_fill(fill, cx));
                        }
                    }
                    WorkspaceEvent::PaymentFill(_) => {}
                    // A checkout the user said to open (Shop's card): the main window's Browser.
                    WorkspaceEvent::OpenCheckout(page)
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        let page = page.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.set_mode(crate::workspace::Mode::Agents, cx));
                        // Settings covers the Browser (the yes can come from the phone).
                        if matches!(this.workspace.read(cx).route, Route::Settings(_)) {
                            this.workspace.update(cx, |ws, cx| ws.leave_settings(cx));
                        }
                        this.right_panel
                            .update(cx, |p, cx| p.open_checkout(&page, window, cx));
                    }
                    WorkspaceEvent::OpenCheckout(_) => {}
                    WorkspaceEvent::BotBrowser(bot)
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        let bot = bot.clone();
                        this.right_panel
                            .update(cx, |p, cx| p.bot_browser(bot, window, cx));
                    }
                    WorkspaceEvent::BotBrowser(_) => {}
                    // An agent's iPhone call: the main window's iPhone tool runs it.
                    WorkspaceEvent::PhoneUse(slot)
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        if let Some(call) = slot.borrow_mut().take() {
                            this.right_panel
                                .update(cx, |p, cx| p.phone_call(call, window, cx));
                        }
                    }
                    WorkspaceEvent::PhoneUse(_) => {}
                    // The Browser is the tools panel's, beside the chat, as for `OpenTool`.
                    WorkspaceEvent::OpenInBrowser(url) => {
                        let url = url.clone();
                        this.workspace
                            .update(cx, |ws, cx| ws.set_mode(crate::workspace::Mode::Agents, cx));
                        this.right_panel
                            .update(cx, |p, cx| p.open_url(&url, window, cx));
                    }
                    WorkspaceEvent::RunInTerminal { command, cwd }
                    | WorkspaceEvent::RunProjectAction { command, cwd } => {
                        let job = match event {
                            WorkspaceEvent::RunProjectAction { .. } => Job::Action(command.clone()),
                            _ => Job::Setup(command.clone()),
                        };
                        let cwd = cwd.clone();
                        if matches!(this.workspace.read(cx).route, Route::Settings(_)) {
                            // A sheet of Settings' would stay over the terminal. Closed first: it
                            // gives the keys back to what had them, and the terminal takes them.
                            gpui_kit::component::WindowExt::close_all_dialogs(window, cx);
                            this.workspace.update(cx, |ws, cx| ws.leave_settings(cx));
                        }
                        if this.workspace.read(cx).ide() {
                            this.ide
                                .update(cx, |ide, cx| ide.run_command(job, cwd, window, cx));
                        } else {
                            this.terminal_dock
                                .update(cx, |d, cx| d.run_command(job, cwd, window, cx));
                        }
                    }
                    WorkspaceEvent::InsertIntoComposer(text) => this
                        .focused_composer(window, cx)
                        .update(cx, |c, cx| c.insert_text(text, window, cx)),
                    WorkspaceEvent::SendDraft
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        this.focused_composer(window, cx)
                            .update(cx, |c, cx| c.send_now(window, cx))
                    }
                    WorkspaceEvent::SendDraft => {}
                    WorkspaceEvent::OpenEditor {
                        path,
                        line,
                        preview,
                    } if this.workspace.read(cx).main_window == Some(window.window_handle()) => {
                        if this.workspace.read(cx).ide() {
                            let (path, line, preview) = (path.clone(), *line, *preview);
                            this.ide
                                .update(cx, |ide, cx| ide.open(path, line, preview, window, cx));
                        } else {
                            this.open_editor(path.clone(), *line, window, cx);
                        }
                    }
                    WorkspaceEvent::OpenEditor { .. } => {}
                    WorkspaceEvent::Editor(command)
                        if this.workspace.read(cx).main_window == Some(window.window_handle()) =>
                    {
                        match command {
                            EditorCommand::Close => {
                                this.close_editor(window, cx);
                            }
                            EditorCommand::Format => match this.editor(cx) {
                                Some(editor) => editor.update(cx, |e, cx| e.format(window, cx)),
                                None => this.workspace.update(cx, |_, cx| {
                                    cx.emit(WorkspaceEvent::Toast {
                                        message: t!("window-format-nothing"),
                                        undo: None,
                                    })
                                }),
                            },
                        }
                    }
                    WorkspaceEvent::Editor(_) => {}
                    WorkspaceEvent::AttachImage(path) => {
                        let path = path.clone();
                        this.focused_composer(window, cx)
                            .update(cx, |c, cx| c.attach_image(path, cx));
                    }
                    WorkspaceEvent::RestoreQueued {
                        thread,
                        text,
                        images,
                    } => {
                        // A thread window showing the thread takes them instead.
                        let shown = this.workspace.read(cx).shown_in(thread);
                        if shown.as_ref().is_some_and(Scope::in_main_window)
                            && let Some(composer) = this.composer_showing(thread, window, cx)
                        {
                            composer.update(cx, |c, cx| c.restore(text, images, window, cx));
                        }
                    }
                    // The pane showing it: a fork lands in the one with the focus.
                    WorkspaceEvent::ComposeIn {
                        scope: Scope::Main | Scope::Beside,
                        thread,
                        text,
                        images,
                        edit,
                    } => {
                        if let Some(composer) = this.composer_showing(thread, window, cx) {
                            composer.update(cx, |c, cx| {
                                c.compose(thread, text, images, edit.clone(), window, cx)
                            });
                        }
                    }
                    WorkspaceEvent::ComposeIn { .. } => {}
                    WorkspaceEvent::OpenContextCard(Scope::Main) => {
                        this.composer.update(cx, |c, cx| c.open_context_card(cx));
                    }
                    WorkspaceEvent::OpenContextCard(Scope::Beside) => {
                        this.beside_pane(window, cx)
                            .composer
                            .clone()
                            .update(cx, |c, cx| c.open_context_card(cx));
                    }
                    WorkspaceEvent::OpenContextCard(_) => {}
                    WorkspaceEvent::CorrectRestatement {
                        scope: Scope::Main | Scope::Beside,
                        thread,
                    } => {
                        if let Some(composer) = this.composer_showing(thread, window, cx) {
                            composer.update(cx, |c, cx| c.correct(window, cx));
                        }
                    }
                    WorkspaceEvent::CorrectRestatement { .. } => {}
                    WorkspaceEvent::ShowTurnDiff { thread, end, path } => {
                        let (thread, end, path) = (thread.clone(), end.clone(), path.clone());
                        this.right_panel
                            .update(cx, |p, cx| p.show_turn_diff(thread, end, path, window, cx));
                    }
                    // The transcript views and the background strip redraw themselves.
                    WorkspaceEvent::Transcript { .. }
                    | WorkspaceEvent::Background { .. }
                    | WorkspaceEvent::TurnChanges { .. }
                    | WorkspaceEvent::CardChanged { .. }
                    | WorkspaceEvent::PromptSent(_) => {}
                },
            ),
            // What had the keys is still there but off the screen (a tool panel hidden, the dock
            // or the editor's bottom panel hidden): they go where the screen takes them, not
            // nowhere. Let go of on purpose (`window.blur`), or gone with its view (a closed tab
            // says so itself, `RightPanel::close`), they rest on the anchor, inside the window's
            // shortcuts: a composer given them then would blink on every frame.
            cx.on_focus_lost(window, |this, window, cx| {
                let card = this.update_card.clone();
                if card.read(cx).is_open() {
                    // A link or a button of its that's gone: Escape still closes it.
                    card.update(cx, |card, cx| card.hold_keys(window, cx))
                } else if window.focused(cx).is_some() {
                    this.focus_screen(window, cx)
                } else {
                    this.focus.focus(window, cx)
                }
            }),
            // A split coming or going.
            cx.observe_in(&workspace, window, |this, _, window, cx| {
                this.sync_split(window, cx)
            }),
            // Back from a terminal: a branch switched or a commit made there shows.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    // Back from Windows' Settings, maybe: its Transparency effects and contrast
                    // themes are asked again, as GPUI tells of a switch between light and dark only.
                    // (Nothing to ask on a Mac.)
                    crate::winlook::forget();
                    this.workspace.update(cx, |ws, cx| {
                        ws.refresh_git(cx);
                        // A release that came out while Trek sat behind other windows.
                        ws.check_for_updates_on_activate(cx);
                        ws.look_from_the_front(cx);
                    });
                }
            }),
            cx.observe(&composer, |this, _, _| this.composer_changed = true),
            cx.observe_window_appearance(window, |this, window, cx| {
                if this.workspace.read(cx).settings.appearance.theme
                    == trek_core::settings::ThemeChoice::System
                {
                    crate::set_theme(trek_core::settings::ThemeChoice::System, window, cx);
                }
                crate::ui::colours_changed(&mut this.glass_applied);
                this.workspace.update(cx, |_, cx| cx.notify());
            }),
        ];
        // TREK_OPEN_TOOL=browser (or terminal, explorer, git, side-chat) opens that tool at launch.
        if let Ok(name) = std::env::var("TREK_OPEN_TOOL") {
            let name = name.trim().to_lowercase();
            if let Some(tool) = crate::workspace::PanelTool::offered()
                .into_iter()
                .find(|t| t.label().to_lowercase().replace(' ', "-") == name)
            {
                let panel = right_panel.clone();
                window.defer(cx, move |window, cx| {
                    panel.update(cx, |p, cx| p.open_tool(tool, window, cx))
                });
            }
        }
        // TREK_OPEN_SETTINGS=updates (or any page label, dashes for spaces) opens that settings
        // page at launch, for design review of states that are hard to reach by hand.
        if let Some(place) = std::env::var("TREK_OPEN_SETTINGS")
            .ok()
            .and_then(|n| crate::settings_view::place_named(&n))
        {
            // The project page opens on the project on screen.
            workspace.update(cx, |ws, cx| {
                if place.page == SettingsPage::Project {
                    ws.open_project_settings(None, cx)
                } else {
                    ws.open_settings(place, cx)
                }
            });
        }
        // TREK_OPEN_THREAD=<thread id> opens that thread here at launch, the same way; with
        // `@<n>`, scrolled to its nth item, as a search hit would (the transcript scrolled up).
        if let Ok(spec) = std::env::var("TREK_OPEN_THREAD") {
            let spec = spec.trim().to_string();
            let (id, at) = match spec.split_once('@') {
                Some((id, n)) => (id.to_string(), n.parse::<usize>().ok()),
                None => (spec, None),
            };
            workspace.update(cx, |ws, cx| ws.navigate(Route::Thread(id.clone()), cx));
            // Once the transcript has loaded and settled at its end.
            if let Some(n) = at {
                let ws = workspace.clone();
                cx.spawn(async move |_, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_secs(2))
                        .await;
                    let _ = ws.update(cx, |ws, cx| {
                        ws.open_thread_at(&id, crate::workspace::ItemRef::Position(n), cx)
                    });
                })
                .detach();
            }
        }
        // TREK_OPEN_BASECAMP=1 (or =week, =all) opens Basecamp at launch, the same way.
        if let Ok(which) = std::env::var("TREK_OPEN_BASECAMP") {
            match which.trim() {
                "week" => basecamp.update(cx, |b, cx| {
                    b.set_range(trek_core::basecamp::Range::Week, cx)
                }),
                "all" => {
                    basecamp.update(cx, |b, cx| b.set_range(trek_core::basecamp::Range::All, cx))
                }
                _ => {}
            }
            workspace.update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx));
        }
        // Once this window hears the workspace (it hears nothing until later; see `show_palette`):
        // the composer, or the focus anchor on screens without one, takes the keys, as after
        // a navigation. A window reopened from a thread window may also have a message to show
        // (a fork's) or follow-ups to hand back.
        cx.defer_in(window, |this, window, cx| {
            let ws = this.workspace.clone();
            this.focus_screen(window, cx);
            let pending = ws.update(cx, |ws, _| ws.pending_compose.take());
            if let Some((thread, text, images)) = pending
                && let Some(composer) = this.composer_showing(&thread, window, cx)
            {
                composer.update(cx, |c, cx| {
                    c.compose(&thread, &text, &images, None, window, cx)
                });
            }
            if let Some(id) = ws.read(cx).thread_id_in(&Scope::Main).map(str::to_string) {
                ws.update(cx, |ws, cx| ws.hand_back_queued(&id, cx));
            }
            if let Some(id) = ws.read(cx).thread_id_in(&Scope::Beside).map(str::to_string) {
                ws.update(cx, |ws, cx| ws.hand_back_queued(&id, cx));
            }
        });
        let hidden_frames = crate::system::hidden_frames(window, cx);
        Self {
            workspace,
            sidebar,
            thread_view,
            composer,
            settings,
            settings_nav,
            basecamp,
            notes,
            designs,
            bots,
            study,
            page_host,
            right_panel,
            terminal_dock,
            working_bar,
            background_strip,
            ide,
            title,
            onboarding,
            palette,
            preview,
            update_card,
            reveal,
            focus: cx.focus_handle(),
            composer_changed: true,
            panel_drag: None,
            sidebar_drag: None,
            beside: None,
            split_shown: None,
            pane_press: None,
            split_drag: None,
            glass_applied: None,
            sidebar_motion,
            mode_motion,
            mode_fading: false,
            panel_motion,
            panel_fill,
            _hidden_frames: hidden_frames,
            _subscriptions: subscriptions,
        }
    }

    /// Give the keys to what the screen on show is for: the composer, the note, Basecamp, the
    /// editor's file (Editor mode's in front); else the focus anchor, inside the window's action
    /// handlers (Settings, Onboarding, an editor with no file open).
    pub fn focus_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let route = self.workspace.read(cx).route.clone();
        let screen = matches!(route, Route::Settings(_) | Route::Onboarding);
        if self.workspace.read(cx).ide() && !screen {
            match self.editor(cx) {
                Some(ev) => ev.update(cx, |e, cx| e.focus(window, cx)),
                None => self.focus.focus(window, cx),
            }
            return;
        }
        match route {
            // Study's starter is the composer too.
            Route::Thread(_) | Route::Draft { .. } | Route::Study => self
                .focused_composer(window, cx)
                .update(cx, |c, cx| c.focus(window, cx)),
            Route::Basecamp => self.basecamp.read(cx).focus_handle().focus(window, cx),
            Route::Notes => self.notes.read(cx).focus_handle(cx).focus(window, cx),
            Route::Designs => self.designs.update(cx, |d, cx| d.take_keys(window, cx)),
            Route::Bots => self.bots.update(cx, |b, cx| b.take_keys(window, cx)),
            Route::StudyPage(_) => self.study.read(cx).page_focus(cx).focus(window, cx),
            Route::Page { .. } => self.page_host.read(cx).focus_handle(cx).focus(window, cx),
            Route::Editor { .. } => match self.editor(cx) {
                Some(ev) => ev.update(cx, |e, cx| e.focus(window, cx)),
                None => self.focus.focus(window, cx),
            },
            Route::Settings(_) | Route::Onboarding => self.focus.focus(window, cx),
        }
    }

    /// Where `focus` lives: inside the window's action handlers, and too small to take clicks
    /// (clicking the transcript leaves the composer focused).
    fn focus_anchor(&self) -> Div {
        div().absolute().size_0().track_focus(&self.focus)
    }

    /// The editor tab in front (the workbench's; a lone `Route::Editor` shows it too).
    pub fn editor(&self, cx: &App) -> Option<Entity<crate::editor::EditorView>> {
        self.ide.read(cx).active_editor()
    }

    /// Close the file in front: the editor's tab, or the file shown on its own in Agents mode
    /// (which goes back to the screen it came from). `false` when no file is in front.
    pub fn close_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let route = self.workspace.read(cx).route.clone();
        if self.workspace.read(cx).ide() {
            self.ide.update(cx, |ide, cx| ide.close_active(window, cx));
            true
        } else if let Route::Editor { path } = route {
            self.ide
                .update(cx, |ide, cx| ide.close_file(&path, window, cx));
            true
        } else {
            false
        }
    }

    /// Open a file in the in-app editor, optionally on a line: a tab in the editor, the center
    /// surface in the harness. Deep links (`trek://edit?path=…&line=…`) and file-tree clicks
    /// land here.
    pub fn open_editor(
        &mut self,
        path: std::path::PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.workspace.read(cx).ide() {
            self.ide
                .update(cx, |ide, cx| ide.open(path, line, false, window, cx));
            return;
        }
        self.ide
            .update(cx, |ide, cx| ide.view_for(&path, window, cx));
        self.workspace.update(cx, |ws, cx| {
            ws.ide_file_seen(&path);
            ws.navigate(Route::Editor { path }, cx);
        });
        // A preview (an image, a PDF) has no lines to go to.
        if let Some((line, view)) = line.zip(self.editor(cx)) {
            view.update(cx, |e, cx| e.goto_line(line, window, cx));
        }
        cx.notify();
    }
}

/// The title bar: sidebar toggle, the project and thread on screen, the project's actions, "Open
/// in", the tools panel and Settle. A view of its own so the working animation's frames reuse it.
pub struct WindowTitle {
    workspace: Entity<Workspace>,
    right_panel: Entity<RightPanel>,
    designs: Entity<crate::designs::DesignsView>,
    /// The window's sidebar spring: the title's left part widens and narrows with the sidebar.
    sidebar_motion: SharedSpring,
    /// What the title bar last said of the board on screen.
    designs_words: crate::designs::TitleWords,
    _subscription: Vec<Subscription>,
}

impl WindowTitle {
    fn new(
        workspace: Entity<Workspace>,
        right_panel: Entity<RightPanel>,
        designs: Entity<crate::designs::DesignsView>,
        sidebar_motion: SharedSpring,
        cx: &mut Context<Self>,
    ) -> Self {
        // The panel opening can make the sidebar step aside, which moves the title's left edge.
        let _subscription = vec![
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.observe(&right_panel, |_, _, cx| cx.notify()),
            // The board draws every frame of a pan; its words up here seldom change.
            cx.observe(&designs, |this, designs, cx| {
                let words = designs.read(cx).title_words();
                if this.designs_words != words {
                    this.designs_words = words;
                    cx.notify();
                }
            }),
        ];
        Self {
            workspace,
            right_panel,
            designs,
            designs_words: Default::default(),
            sidebar_motion,
            _subscription,
        }
    }

    /// The title bar's left end: the sidebar's toggle (Agents), Trek's mark and its wordmark.
    /// `shown` is how far out the sidebar under it is (1 out): the cluster is as wide as the
    /// sidebar, as far as that's out.
    fn left_cluster(
        &self,
        toggle: Option<AnyElement>,
        mark: bool,
        wordmark: bool,
        shown: f32,
        sidebar_width: f32,
        cx: &App,
    ) -> Div {
        let theme = cx.theme();
        let width = crate::chrome::left_cluster(sidebar_width);
        h_flex()
            .gap_2()
            .when(shown > 0., |el| el.min_w(px(width * shown)))
            .when(shown >= 1., |el| el.w(px(width)))
            .flex_none()
            .children(toggle.map(|toggle| crate::chrome::no_drag("toggle-sidebar", toggle)))
            // The small mark at 16 pt: the signpost fills its box top to bottom, so centred
            // on the row it stands beside the toggle and the wordmark as a capital would.
            .when(mark, |el| el.child(crate::brand::logo_mark(px(16.))))
            .when(mark && wordmark, |el| {
                el.child(
                    div()
                        .text_size(to_rems(text::LABEL))
                        .font_semibold()
                        .text_color(theme.foreground.opacity(0.9))
                        .child("Trek"),
                )
            })
    }
}

/// The title bar's switch between the two layouts: `[💬 Agents | </> Editor]` (⌥⌘E).
/// `icons`: without their words, on a board, whose name and page go in their place.
fn mode_switch(mode: crate::workspace::Mode, icons: bool, cx: &App) -> impl IntoElement {
    use crate::workspace::Mode;
    use gpui_kit::component::face;
    let theme = cx.theme().clone();
    let ring = crate::ui::focus_ring(cx);
    // Places, as the tabs under it and the side bar's rows are: the one shown is filled, with no
    // track round the two.
    let quiet = face::quiet(theme.muted_foreground, theme.foreground, cx);
    let chosen = crate::ui::chosen_place(cx);
    h_flex()
        .id("mode-switch")
        .test_support()
        .flex_none()
        .h(px(height::SMALL))
        .gap(px(space::HAIR))
        .children(
            [
                (
                    Mode::Agents,
                    t!("settings-group-agents"),
                    Icon::new(crate::assets::Lucide::MessageSquare),
                    "mode-agents",
                ),
                (
                    Mode::Editor,
                    t!("window-editor"),
                    Icon::new(crate::assets::Lucide::CodeXml),
                    "mode-editor",
                ),
            ]
            .into_iter()
            .map(move |(m, label, icon, id)| {
                let on = m == mode;
                h_flex()
                    .id(id)
                    .reachable_with(ring.clone())
                    .test_support()
                    .h_full()
                    .map(|el| match icons {
                        true => (el.w(px(height::SMALL)).justify_center())
                            .role(gpui_kit::accesskit::Role::Button)
                            .aria_label(label.clone()),
                        false => el.px(px(space::M)).gap(px(space::S)),
                    })
                    .items_center()
                    .rounded(px(fluent::control(radius::CONTROL)))
                    .text_size(px(text::LABEL))
                    .cursor_pointer()
                    .when(on, |el| {
                        el.bg(chosen)
                            .text_color(theme.foreground)
                            .font_weight(FontWeight::MEDIUM)
                    })
                    .when(!on, |el| {
                        el.text_color(theme.muted_foreground)
                            .hover(|s| s.text_color(theme.foreground).bg(quiet.hover.fill))
                            .active(|s| s.bg(quiet.pressed.fill))
                    })
                    .child(icon.size(px(if icons { 15. } else { 13. })))
                    .when(!icons, |el| el.child(label))
                    .tip(crate::keys::shared(&if m == Mode::Agents {
                        t!("window-agents-tip") // keys::shared
                    } else {
                        t!("window-editor-tip") // keys::shared
                    }))
                    .on_click(move |_, _, cx| {
                        let ws = crate::workspace::workspace_global(cx);
                        ws.update(cx, |ws, cx| ws.set_mode(m, cx));
                    })
            }),
        )
}

impl WindowTitle {
    /// Editor mode's title bar: the switch, a Command Center pill naming the folder (it opens
    /// Quick Open), and the layout toggles. The harness's Run, Open and Settle aren't
    /// here: they belong to a thread on screen, and the editor's chat is in its side bar.
    fn render_editor(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.workspace.read(cx);
        let theme = cx.theme().clone();
        let layout = ws.settings.ide.layout.clone();
        let folder = ws.ide_root.as_ref().map(|r| {
            r.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| r.display().to_string())
        });
        let transparent = ws.see_through();
        let toggle =
            |id: &'static str, icon: IconName, tip: String, on: bool, action: Box<dyn Action>| {
                crate::ui::icon_button(id, icon, tip)
                    .when(on, |b| b.selected(true))
                    .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
            };
        crate::chrome::title_bar(transparent, cx)
            .child(
                h_flex()
                    .w_full()
                    .h_full()
                    .items_center()
                    .gap_2()
                    .pr_2()
                    // The layout toggles are on the right, as VS Code and Cursor have them.
                    .child(self.left_cluster(
                        None,
                        true,
                        true,
                        if layout.primary_open { 1. } else { 0. },
                        SIDEBAR_WIDTH,
                        cx,
                    ))
                    .child(crate::chrome::no_drag(
                        "mode-switch",
                        mode_switch(crate::workspace::Mode::Editor, false, cx),
                    ))
                    .child(
                        // The pill is laid over the room left (absolute): `TitleBar` keeps its row
                        // at least as wide as what's in it, so a 420 px pill counted in it would
                        // push the toggles and Windows's caption buttons off a narrow window.
                        div().flex_1().min_w_0().h_full().relative().child(
                            h_flex()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left_0()
                                .right_0()
                                .justify_center()
                                .items_center()
                                .child(
                                    crate::chrome::no_drag(
                                        "command-center",
                                        h_flex()
                                            .id("command-center")
                                            .test_support()
                                            .w_full()
                                            .h(px(24.))
                                            .px(px(8.))
                                            .gap(px(8.))
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(fluent::control(radius::BUTTON)))
                                            .border_1()
                                            .border_color(theme.foreground.opacity(0.08))
                                            .bg(theme.foreground.opacity(0.035))
                                            .hover(|s| s.bg(theme.foreground.opacity(0.06)))
                                            .cursor_pointer()
                                            .text_size(px(text::BODY))
                                            .text_color(theme.muted_foreground)
                                            .child(Icon::new(IconName::Search).size(px(13.)))
                                            .when_some(folder, |el, f| {
                                                el.child(
                                                    div()
                                                        .text_color(theme.foreground)
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .child(f),
                                                )
                                                .child("—")
                                            })
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .child(t!("window-go-to")),
                                            )
                                            .child(
                                                div()
                                                    .text_color(theme.muted_foreground)
                                                    .child(crate::keys::shared("⌘P")),
                                            )
                                            .on_click(|_, window, cx| {
                                                window
                                                    .dispatch_action(Box::new(crate::QuickOpen), cx)
                                            }),
                                    )
                                    // Unlike the buttons, the pill gives way (the area is `flex_none` otherwise).
                                    .flex_shrink(1.)
                                    .min_w_0()
                                    .w(px(420.))
                                    .max_w(relative(1.)),
                                ),
                        ),
                    )
                    .child(crate::chrome::no_drag(
                        "layout-toggles",
                        h_flex()
                            .id("layout-toggles")
                            .test_support()
                            .flex_none()
                            .gap(px(2.))
                            .child(toggle(
                                "toggle-primary",
                                IconName::PanelLeft,
                                t!("window-primary-bar-tip"), // icon_button( localizes
                                layout.primary_open,
                                Box::new(ToggleSidebar),
                            ))
                            .child(toggle(
                                "toggle-panel",
                                IconName::PanelBottom,
                                t!("window-panel-tip"), // icon_button( localizes
                                layout.panel_open,
                                Box::new(ToggleRightPanel),
                            ))
                            .child(toggle(
                                "toggle-ai",
                                IconName::PanelRight,
                                t!("window-ai-bar-tip"), // icon_button( localizes
                                layout.ai_open,
                                Box::new(crate::ToggleAiBar),
                            ))
                            .child(
                                crate::ui::icon_button(
                                    "ide-settings",
                                    IconName::Settings,
                                    t!("settings-open-tooltip"), // icon_button( localizes
                                )
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(Box::new(OpenSettings), cx)
                                }),
                            ),
                    )),
            )
            .into_any_element()
    }
}

impl Render for WindowTitle {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("WindowTitle");
        crate::zoom::drawing(window);
        if self.workspace.read(cx).ide() {
            return self.render_editor(cx);
        }
        let ws = self.workspace.read(cx);
        let window_width = window.viewport_size().width.as_f32();
        let sidebar_width = ws.sidebar_width(window_width);
        let collapsed = ws.sidebar_folded()
            || sidebar_yields(
                window_width,
                sidebar_width,
                self.right_panel.read(cx).open,
                matches!(ws.route, Route::Settings(_)),
            );
        let shown = sidebar_shown(
            &self.sidebar_motion,
            collapsed,
            ws.sidebar_animates(collapsed, cx),
            crate::motion::now(cx),
            window,
        );
        // The Inbox is out of sight: the toggle says when something in it needs the user.
        let needs_you = if collapsed { ws.needs_you_count() } else { 0 };
        let theme = cx.theme().clone();
        let thread = ws.current_thread().cloned();
        // A study session's folder is Study, wherever the data folder puts it.
        let study = trek_core::study::root();
        let project_name = |p: &std::path::Path| {
            if p.starts_with(&study) {
                return t!("palette-study");
            }
            p.file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        };
        let (project, title, folder): (Option<String>, String, Option<std::path::PathBuf>) = {
            match &ws.route {
                Route::Thread(_) => match &thread {
                    // A thread without a project has a folder of its own, but no project to name.
                    // A thread on another machine is under that machine's name.
                    Some(t) => (
                        t.cwd
                            .as_deref()
                            .filter(|c| !trek_core::paths::is_chat_dir(c))
                            .map(project_name)
                            .or_else(|| ws.on_machine_in(&ws.harness_scope())),
                        t.title.clone(),
                        t.cwd.clone(),
                    ),
                    None => (None, "Trek".into(), None),
                },
                Route::Draft { project } => (
                    project.as_deref().map(project_name),
                    t!("palette-new-thread"),
                    project.clone(),
                ),
                Route::Settings(_) => (None, t!("settings-title"), None),
                Route::Basecamp => (None, t!("sidebar-basecamp"), None),
                Route::Notes => (None, t!("palette-notes"), None),
                Route::Designs => (None, self.designs.read(cx).board_name().to_string(), None),
                Route::Study => (None, t!("palette-study"), None),
                Route::StudyPage(page) => (None, crate::study::page_title(page).into(), None),
                Route::Bots => (None, t!("palette-bots"), None),
                Route::Page { plugin, page } => (
                    None,
                    crate::plugins::page::page_of(plugin, page, cx)
                        .and_then(|(m, _, _)| {
                            m.pages
                                .iter()
                                .find(|p| &p.id == page)
                                .map(|p| p.title.clone())
                        })
                        .unwrap_or_else(|| t!("window-plugin-page"))
                        .into(),
                    None,
                ),
                Route::Editor { path } => {
                    let project = path.parent().map(|d| trek_core::store::project_root(d));
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    (project.as_deref().map(project_name), name.into(), project)
                }
                Route::Onboarding => (None, String::new(), None),
            }
        };
        let settle_id = thread
            .as_ref()
            .filter(|t| t.settled_at.is_none())
            .map(|t| t.id.clone());
        // On Windows Settle leads Trek's buttons, away from the window's Minimize.
        let settle = settle_id.map(|id| {
            crate::chrome::no_drag(
                "settle",
                Button::new("settle")
                    .ghost()
                    .small()
                    .icon(IconName::Check)
                    .label(t!("menu-settle"))
                    .tooltip(crate::keys::shared(&t!("window-settle-tip")))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let id = id.clone();
                        this.workspace.update(cx, |ws, cx| ws.settle(&id, cx))
                    })),
            )
        });
        let (settle_first, settle_last) = if crate::fluent::WINDOWS {
            (settle, None)
        } else {
            (None, settle)
        };
        let worktree = thread.as_ref().and_then(|t| t.worktree.clone());
        let reveal = match (&ws.route, &thread) {
            (Route::Thread(_), Some(t)) => {
                ws.title_reveal(&t.id).map(|(p, old)| (p, old.to_string()))
            }
            _ => None,
        };
        if reveal.is_some() {
            window.request_animation_frame();
        }
        // The project's icon and its actions (Settings → Project).
        // A thread knows its project (a worktree's folder isn't the project's).
        let root = thread.as_ref().and_then(|t| ws.project_dir(t)).or_else(|| {
            folder
                .as_deref()
                .filter(|f| !trek_core::paths::is_chat_dir(f))
                .map(trek_core::store::project_root)
        });
        let project_entry = root
            .as_ref()
            .and_then(|r| ws.projects.iter().find(|p| &p.path == r));
        let project = project_entry.map(|p| p.name.clone()).or(project);
        let look = root
            .as_ref()
            .map(|r| ws.project_look(r))
            .unwrap_or_default();
        // Where the thread or draft works, and what it has to hand (Open in, Run, git…).
        let hub = crate::hub::shown(ws, &ws.harness_scope());
        let hub_open = ws.settings.layout.hub_open;
        let hub_scope = ws.harness_scope();
        let hub_room = ws.hub_room.get();
        let board = self.workspace.read(cx).route == Route::Designs;
        let transparent = board || self.workspace.read(cx).see_through();
        // The panel beside a board goes up to the window's top and has a button of its own that
        // puts it away.
        let panel_at_top = board && {
            let side = if collapsed { 8. } else { sidebar_width };
            panel_docks(self.right_panel.read(cx), window_width - side - 16.)
        };
        let name_at = board.then(|| self.designs.read(cx).name_at.clone());
        let board_part = (board)
            .then(|| self.designs.read(cx).title_part())
            .unwrap_or_default();
        // A narrow window keeps what the bar does and drops what repeats: the wordmark and the
        // project's name beside its badge.
        let narrow = window.viewport_size().width < px(TITLE_NARROW);
        // What plugins put in a thread's header (after its title) and at the bar's right end.
        let place = crate::plugins::render::Place {
            ws: self.workspace.clone(),
            thread: thread.as_ref().map(|t| t.id.clone()),
            project: root.clone(),
            ..crate::plugins::render::Place::of(&self.workspace)
        };
        let plugin_header = if thread.is_some() {
            crate::plugins::render::slot(trek_core::plugins::Slot::ThreadHeader, &place, cx)
        } else {
            Vec::new()
        };
        let plugin_status =
            crate::plugins::render::slot(trek_core::plugins::Slot::Status, &place, cx);
        crate::chrome::title_bar(transparent, cx)
            .child(
                h_flex()
                    .w_full()
                    .h_full()
                    .items_center()
                    .gap_2()
                    .pr_2()
                    .child({
                        let toggle = crate::ui::icon_button(
                            "toggle-sidebar",
                            IconName::PanelLeft,
                            t!("window-sidebar-tip"), // icon_button( localizes
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            let (ws, panel) = (this.workspace.clone(), this.right_panel.clone());
                            toggle_sidebar(&ws, &panel, window, cx)
                        }));
                        let toggle = div().relative().child(toggle).when(needs_you > 0, |el| {
                            el.child(
                                div()
                                    .id("toggle-sidebar-needs-you")
                                    .test_support()
                                    .absolute()
                                    .top(px(3.))
                                    .right(px(3.))
                                    .size(px(7.))
                                    .rounded_full()
                                    .bg(crate::palette::needs_you(cx)),
                            )
                        });
                        self.left_cluster(
                            Some(toggle.into_any_element()),
                            !board,
                            !narrow,
                            shown,
                            sidebar_width,
                            cx,
                        )
                    })
                    .child(crate::chrome::no_drag(
                        "mode-switch",
                        mode_switch(crate::workspace::Mode::Agents, board, cx),
                    ))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .pl_2()
                            .gap_2()
                            .text_size(to_rems(text::LABEL))
                            .when_some(project.clone(), |el, p| {
                                el.child(
                                    div()
                                        .id("title-project")
                                        .test_support()
                                        .flex_none()
                                        .child(crate::ui::project_badge(&p, &look, cx)),
                                )
                                .when(!narrow, |el| {
                                    el.child(
                                        div()
                                            .flex_shrink_1()
                                            .min_w(px(24.))
                                            .truncate()
                                            .text_color(theme.muted_foreground)
                                            .child(p),
                                    )
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_color(theme.muted_foreground.opacity(0.6))
                                            .child("/"),
                                    )
                                })
                            })
                            .when(board, |el| {
                                el.child(
                                    div()
                                        .flex_none()
                                        .text_color(theme.muted_foreground)
                                        .child(t!("palette-designs")),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .text_color(theme.muted_foreground.opacity(0.6))
                                        .child("/"),
                                )
                            })
                            .child(
                                div()
                                    .id("title-text")
                                    .test_support()
                                    .min_w_0()
                                    // The board's menu hangs from its name.
                                    .when_some(name_at, |el, at| {
                                        el.relative().child(
                                            canvas(
                                                move |b, _, _| at.set(b.left()),
                                                |_, _, _, _| {},
                                            )
                                            .absolute()
                                            .size_full(),
                                        )
                                    })
                                    .when(board_part.is_empty(), |el| el.font_medium())
                                    .child(crate::ui::title_text(
                                        "window-title",
                                        &title,
                                        reveal.as_ref().map(|(p, old)| (*p, old.as_str())),
                                        match board_part.is_empty() {
                                            false => theme.muted_foreground,
                                            true => theme.foreground,
                                        },
                                        cx,
                                    )),
                            )
                            .children(board_part.iter().enumerate().flat_map(|(n, part)| {
                                let last = n + 1 == board_part.len();
                                let slash = div()
                                    .flex_none()
                                    .text_color(theme.muted_foreground.opacity(0.6))
                                    .child("/");
                                let part = div()
                                    .flex_none()
                                    .max_w(px(240.))
                                    .truncate()
                                    .when(last, |el| el.font_medium())
                                    .when(!last, |el| el.text_color(theme.muted_foreground))
                                    .child(part.clone());
                                [slash, part]
                            }))
                            .when(board && board_part.is_empty(), |el| {
                                el.child(crate::chrome::no_drag(
                                    "designs-boards",
                                    crate::ui::icon_button(
                                        "designs-boards",
                                        Icon::new(IconName::ChevronDown)
                                            .text_color(theme.muted_foreground),
                                        t!("designs-boards-tip"),
                                    )
                                    // Its arrow is by the name, not its box.
                                    .ml(px(-space::S))
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            this.designs
                                                .update(cx, |d, cx| d.boards_menu(window, cx))
                                        },
                                    )),
                                ))
                            })
                            .when_some(worktree, |el, wt| {
                                el.child(crate::worktree_ui::branch_chip("title-branch", &wt, cx))
                            })
                            .when(!plugin_header.is_empty(), |el| {
                                el.child(crate::chrome::no_drag(
                                    "plugin-header",
                                    h_flex().gap_2().children(plugin_header),
                                ))
                            }),
                    )
                    .when(!plugin_status.is_empty(), |el| {
                        el.child(crate::chrome::no_drag(
                            "plugin-status",
                            h_flex().gap_2().children(plugin_status),
                        ))
                    })
                    .when(board, |el| {
                        let controls = self.designs.update(cx, |d, cx| d.title_controls(cx));
                        el.child(crate::chrome::no_drag("designs-controls", controls))
                    })
                    .children(settle_first)
                    .when_some(thread.as_ref().map(|t| t.id.clone()), |el, id| {
                        el.child(crate::chrome::no_drag(
                            "thread-menu",
                            crate::thread_menu::button(
                                self.workspace.clone(),
                                id,
                                crate::thread_menu::Place::Main,
                            ),
                        ))
                    })
                    .when(hub, |el| {
                        el.child(crate::chrome::no_drag(
                            "hub",
                            crate::hub::toggle(
                                self.workspace.clone(),
                                hub_scope.clone(),
                                hub_open,
                                hub_room,
                            ),
                        ))
                    })
                    .when(!crate::fluent::WINDOWS && !board, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .w(px(1.))
                                .h(px(16.))
                                .mx_1()
                                .bg(theme.border),
                        )
                    })
                    .when(!panel_at_top, |el| {
                        el.child(crate::chrome::no_drag(
                            "toggle-tools",
                            crate::ui::icon_button(
                                "toggle-tools",
                                IconName::PanelRight,
                                t!("window-tools-tip"), // icon_button( localizes
                            )
                            .selected(board && self.right_panel.read(cx).open)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.right_panel.update(cx, |p, cx| {
                                    p.glide = true;
                                    p.toggle(cx)
                                })
                            })),
                        ))
                    })
                    .children(settle_last)
                    // Where Trek's buttons end and the window's own begin.
                    .when(crate::fluent::WINDOWS, |el| {
                        el.child(
                            div()
                                .flex_none()
                                .w(px(1.))
                                .h(px(20.))
                                .mx(px(crate::chrome::CAPTION_DIVIDER_MARGIN))
                                .bg(theme.border),
                        )
                    }),
            )
            .into_any_element()
    }
}

/// TREK_WINDOW_SIZE=<width>x<height> (points) sizes the main window at launch, for design review
/// at sizes a screenshot can't be dragged to.
fn launch_size() -> Option<Size<Pixels>> {
    let v = std::env::var("TREK_WINDOW_SIZE").ok()?;
    let (w, h) = v.trim().split_once('x')?;
    Some(size(px(w.parse().ok()?), px(h.parse().ok()?)))
}

/// Open the main window: at launch, and again when something needs it after it was closed.
/// `focus: false` opens it behind other apps' windows and leaves keyboard focus where it is (a
/// launch in the background).
pub fn open_main(workspace: Entity<Workspace>, focus: bool, cx: &mut App) -> anyhow::Result<()> {
    let min = size(
        px(crate::window_place::MAIN_MIN_WIDTH_PX),
        px(crate::window_place::MAIN_MIN_HEIGHT_PX),
    );
    // Where it was left, unless a size is asked for (or it's a capture run, which wants the same
    // window every time). A test run with a display of its own opens there, centred.
    let same_every_time =
        std::env::var_os("TREK_SHOT_DIR").is_some() || crate::test_display::id().is_some();
    let (display_id, window_bounds) = match launch_size() {
        Some(asked) => crate::test_display::centered(asked, cx),
        None if same_every_time => crate::test_display::centered(size(px(1280.), px(820.)), cx),
        None => crate::window_place::initial(size(px(1280.), px(820.)), min, focus, cx),
    };
    let mut options = WindowOptions {
        window_bounds: Some(window_bounds),
        display_id,
        window_min_size: Some(min),
        app_id: Some("dev.trek.Trek".into()),
        focus,
        show: focus || crate::system::SHOW_BEHIND,
        ..TitleBar::window_options()
    };
    if crate::mascot::force_active() {
        // Measured as it is in front: at the display's rate.
        options.inactive_frame_interval = None;
    }
    gpui_kit::open_window(options, cx, |window, cx| {
        if !focus {
            crate::system::order_back(window);
        }
        // The window Windows' permission prompt (an agent's update that needs an administrator)
        // is put in front of.
        if cfg!(windows)
            && let Ok(handle) = raw_window_handle::HasWindowHandle::window_handle(&*window)
            && let raw_window_handle::RawWindowHandle::Win32(win) = handle.as_raw()
        {
            trek_core::elevated::set_owner_window(win.hwnd.get());
        }
        if let Some(error) = workspace.update(cx, |ws, _| ws.store_error.take()) {
            window.on_next_frame(move |window, cx| database_error(&error, window, cx));
        }
        cx.new(|cx| TrekWindow::new(workspace, window, cx))
    })?;
    Ok(())
}

/// What the dialog says when the database at `file` couldn't be opened: why, that nothing is
/// saved now, and what to do, for a damaged file too (it used to speak only of another Trek).
pub fn database_error_detail(error: &str, file: &std::path::Path) -> String {
    let first = error.lines().next().unwrap_or(error).trim();
    t!(
        "window-database-detail",
        error = first,
        file = trek_core::paths::tildify(file)
    )
}

/// Trek's database couldn't be opened (another Trek holding it, a damaged file): this session
/// saves nothing, so ask before the user starts working in it.
fn database_error(error: &str, window: &mut Window, cx: &mut App) {
    let detail = database_error_detail(error, &trek_core::paths::database_file());
    let answer = window.prompt(
        gpui_kit::PromptLevel::Critical,
        &t!("window-database-title"),
        Some(&detail),
        &[
            PromptButton::new(t!("window-quit")),
            PromptButton::new(t!("window-continue-unsaved")),
        ],
        cx,
    );
    cx.spawn(async move |cx| {
        if answer.await == Ok(0) {
            let _ = cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

/// Bring the main window forward, reopening it if it was closed.
pub fn show_main(workspace: Entity<Workspace>, cx: &mut App) {
    // Trek is on screen again: no longer working on with its windows closed.
    if cx.has_global::<InBackground>() {
        cx.remove_global::<InBackground>();
    }
    let main = workspace.read(cx).main_window;
    if main.is_some_and(|m| {
        m.update(cx, |_, window, cx| {
            crate::system::activate_window(window, cx)
        })
        .is_ok()
    }) {
        return;
    }
    if let Err(e) = open_main(workspace, true, cx) {
        tracing::warn!("main window: {e:#}");
    }
}

/// ⌘K from a thread window or with no window open: the palette opens in the main window (its
/// commands act there), which comes forward, reopened if it was closed. Opened here rather than
/// through an event to the window, as a window opened just now hears none until later.
pub fn show_palette(workspace: Entity<Workspace>, cx: &mut App) {
    show_main(workspace.clone(), cx);
    let Some(main) = workspace.read(cx).main_window else {
        return;
    };
    let _ = main.update(cx, |root, window, cx| {
        let view = root
            .downcast::<gpui_kit::component::Root>()
            .ok()
            .map(|r| r.read(cx).view().clone());
        if let Some(trek) = view.and_then(|v| v.downcast::<TrekWindow>().ok()) {
            let palette = trek.read(cx).palette.clone();
            palette.update(cx, |p, cx| p.open(window, cx));
        }
    });
}

/// Workspace events that belong to no single window: toasts and alerts go to whichever Trek
/// window is in front (else the main one, else any), and "show the main window" reopens it.
/// Handled here rather than by the main window so they keep working after it's closed.
pub fn init(workspace: Entity<Workspace>, cx: &mut App) {
    // A click on one of Trek's banners opens its thread. GPUI keeps one handler for the app,
    // which replaces GPUI Kit's own; that one only serves toasts delivered to the system as
    // well, and Trek posts none (see `attention`). A Windows banner with a link opens it by
    // starting Trek on it instead (`banner_link`), and the link reveals the thread as this does.
    let ws = workspace.downgrade();
    cx.on_system_notification_response(move |response, cx| {
        let Some(ws) = ws.upgrade() else { return };
        // A browser extension's own (`chrome.notifications`): the extension hears of the click.
        if crate::panels::browser_extensions::banner_clicked(
            &response.tag,
            response.action_id.as_deref(),
        ) {
            crate::system::activate(cx);
            return;
        }
        // The banner that said Trek went to the tray brings its window back.
        if response.tag.as_ref() == TRAY_TAG {
            show_main(ws, cx);
            return;
        }
        let Some(thread) = attention_thread(&response.tag) else {
            return;
        };
        crate::system::activate(cx);
        // Not deferred: no window is busy here, and nothing would run a deferred call until
        // the next event.
        reveal_now(&ws, thread, cx);
    });
    cx.subscribe(&workspace, |ws, event: &WorkspaceEvent, cx| match event {
        WorkspaceEvent::Toast { message, undo } => {
            toast(&ws, message.clone(), undo.clone(), false, cx)
        }
        WorkspaceEvent::Failure { message } => toast(&ws, message.clone(), None, true, cx),
        WorkspaceEvent::Attention {
            message,
            thread,
            button,
        } => {
            ws.update(cx, |ws, _| ws.push_alert(message, thread));
            attention(
                &ws,
                message.shown().into_owned(),
                thread,
                button.clone(),
                cx,
            )
        }
        WorkspaceEvent::ActivateMain => show_main(ws, cx),
        WorkspaceEvent::OpenPalette => show_palette(ws, cx),
        // A checkout the user said to open from their phone, or from a thread's own window, with
        // the main window closed: it opens behind what they're doing, and then the page in it.
        WorkspaceEvent::OpenCheckout(page) if ws.read(cx).main_window.is_none() => {
            if let Err(e) = open_main(ws.clone(), false, cx) {
                tracing::warn!("main window: {e:#}");
                return;
            }
            let (ws, page) = (ws.clone(), page.clone());
            cx.spawn(async move |cx| {
                // A window opened just now hears nothing until it's up.
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(500))
                    .await;
                ws.update(cx, |ws, cx| {
                    // Nor once the agent has been told it didn't open.
                    if ws.main_window.is_some() && !page.opened().is_closed() {
                        cx.emit(WorkspaceEvent::OpenCheckout(page));
                    }
                });
            })
            .detach();
        }
        _ => {}
    })
    .detach();
    let ws = workspace.downgrade();
    cx.on_window_closed(move |cx, id| {
        let closed_main = ws
            .update(cx, |ws, cx| {
                match ws.main_window.filter(|m| m.window_id() == id) {
                    Some(main) => {
                        ws.main_window_closed(main, cx);
                        // Not where a quit under way is what closes it (`quit_now`).
                        !ws.quitting
                    }
                    None => false,
                }
            })
            .unwrap_or(false);
        if closed_main && cx.has_global::<QuitWithMainWindow>() && !cx.has_global::<InBackground>()
        {
            cx.dispatch_action(&crate::Quit);
        }
    })
    .detach();
}

/// The main window's close button where the app ends with it (Windows, which has no Dock to keep
/// Trek up with its windows closed): Quit. With an agent at work, or one being updated, it asks
/// first: Trek can carry on with its windows closed and quit once that's done (`keep_working`),
/// as closing the Mac's window lets agents carry on; or quit now, stopping it.
pub fn close_main(window: &mut Window, cx: &mut App) {
    let ws = crate::workspace::workspace_global(cx);
    // Kept in the tray, its icon there to bring the window back: the windows close and Trek stays
    // up whatever is at work, as a Mac's does in the Dock. The editor goes with the window, so
    // unsaved edits are asked about first.
    let (stay_in_tray, menu_bar_icon) = {
        let settings = &ws.read(cx).settings;
        (
            settings.general.stay_in_tray,
            settings.notifications.menu_bar_icon,
        )
    };
    let icon_up = stay_in_tray && menu_bar_icon && crate::tray::reachable(cx);
    if stay_in_tray && menu_bar_icon && !icon_up {
        tracing::warn!(
            "close: Keep in the tray is on, but the taskbar has no Trek icon to come back through; the window closes as with it off"
        );
    }
    if stays_in_tray(stay_in_tray, menu_bar_icon, icon_up) {
        // Once the window's own update is over: inside it, the window can't be closed.
        settle_unsaved(window, cx, |cx| {
            cx.defer(|cx| {
                keep_working(STAY, cx);
                tray_notice(cx);
            })
        });
        return;
    }
    let (titles, updating) = {
        let ws = ws.read(cx);
        let titles: Vec<String> = ws
            .working_threads()
            .iter()
            .map(|t| t.title.clone())
            .collect();
        (titles, ws.agent_updates.running())
    };
    // The Quit command, as the menu's is (`quit`), once the window's own update is over: an
    // action dispatched inside it couldn't reach the window, and would be lost.
    let Some((title, detail)) = still_working(&titles, updating) else {
        cx.defer(|cx| cx.dispatch_action(&crate::Quit));
        return;
    };
    let answer = window.prompt(
        PromptLevel::Info,
        &title,
        Some(&detail),
        &[
            PromptButton::new(t!("window-keep-working")),
            PromptButton::new(t!("window-quit")),
            PromptButton::cancel(t!("connections-cancel")),
        ],
        cx,
    );
    let main = window.window_handle();
    cx.spawn(async move |cx| {
        let choice = answer.await;
        let _ = cx.update(|cx| match choice {
            // The windows close and the editor with them: unsaved edits are asked about first.
            Ok(0) => {
                let asked = main.update(cx, |_, window, cx| {
                    settle_unsaved(window, cx, |cx| {
                        cx.defer(|cx| keep_working(BACKGROUND_GRACE, cx))
                    })
                });
                if asked.is_err() {
                    keep_working(BACKGROUND_GRACE, cx);
                }
            }
            Ok(1) => cx.defer(|cx| cx.dispatch_action(&crate::Quit)),
            _ => {}
        });
    })
    .detach();
}

/// Whether closing the main window keeps Trek up in the tray (`general.stay_in_tray`): only with
/// its icon made (`notifications.menu_bar_icon`) and on the taskbar now (`icon_up`,
/// `tray::reachable`). Without one the window closes as it would with the setting off, rather than
/// leave a Trek running that nothing on screen can reach or quit.
pub fn stays_in_tray(stay_in_tray: bool, menu_bar_icon: bool, icon_up: bool) -> bool {
    stay_in_tray && menu_bar_icon && icon_up
}

/// The main window's close button. Where the app ends with its main window it's the Quit command
/// (`close_main`). Elsewhere (the Mac) the window just closes, taking the editor with it, so
/// unsaved edits are asked about first (`settle_unsaved`).
pub fn main_window_should_close(window: &mut Window, cx: &mut App) -> bool {
    if cx.has_global::<QuitWithMainWindow>() {
        close_main(window, cx);
        return false;
    }
    if crate::workspace::workspace_global(cx)
        .read(cx)
        .unsaved_files(cx)
        == 0
    {
        return true;
    }
    let handle = window.window_handle();
    settle_unsaved(window, cx, move |cx| {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        })
    });
    false
}

/// The question a quit asks with edits not saved in `names` (one file's name, or several): the
/// title and the buttons, as closing an editor tab asks it.
pub fn unsaved_question(names: &[String]) -> (String, [PromptButton; 3]) {
    let (title, save) = match names {
        [one] => (t!("window-save-file", file = one), t!("connections-save")),
        many => (
            t!("window-save-files", count = many.len()),
            t!("window-save-all"),
        ),
    };
    let buttons = [
        PromptButton::new(save),
        PromptButton::new(t!("window-save-not")),
        PromptButton::cancel(t!("connections-cancel")),
    ];
    (title, buttons)
}

/// Before Trek quits or its editor closes with the window: with files that have unsaved edits,
/// ask in `window` to save them, not to, or to stay. `then` runs once that's settled: at once when
/// nothing is unsaved, after Save once every file saved (a save that didn't land says why in a
/// toast, and nothing closes), or after Don't Save. Cancel runs nothing.
pub fn settle_unsaved(window: &mut Window, cx: &mut App, then: impl FnOnce(&mut App) + 'static) {
    let ws = crate::workspace::workspace_global(cx);
    let editors = ws.read(cx).unsaved_editors(cx);
    if editors.is_empty() {
        then(cx);
        return;
    }
    let names: Vec<String> = editors
        .iter()
        .map(|e| {
            e.read(cx)
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default()
        })
        .collect();
    let (title, buttons) = unsaved_question(&names);
    let answer = window.prompt(
        PromptLevel::Warning,
        &title,
        Some(&t!("window-save-note")),
        &buttons,
        cx,
    );
    cx.spawn(async move |cx| {
        let choice = answer.await;
        let _ = cx.update(|cx| match choice {
            Ok(0) => {
                let saved = editors.iter().fold(true, |all, e| {
                    e.update(cx, |e, cx| e.save_for_close(cx)) && all
                });
                if saved {
                    then(cx);
                }
            }
            Ok(1) => then(cx),
            _ => {}
        });
    })
    .detach();
}

/// What closing the main window would stop, as the question `close_main` asks it (title, detail):
/// the threads at work (`titles`), and an agent's update `updating`. `None` when nothing would.
pub fn still_working(titles: &[String], updating: bool) -> Option<(String, String)> {
    let (title, work) = match titles {
        [] if updating => (t!("window-updating-title"), t!("window-updating")),
        [] => return None,
        [one] => (
            t!("window-working-title", count = 1),
            t!("window-working-one", thread = one),
        ),
        [a, b] => (
            t!("window-working-title", count = 2),
            t!("window-working-two", first = a, second = b),
        ),
        [a, b, rest @ ..] => (
            t!("window-working-title", count = titles.len()),
            t!(
                "window-working-more",
                first = a,
                second = b,
                count = rest.len()
            ),
        ),
    };
    // The one agent, updated or at work, or all of them.
    let count = titles.len().max(1);
    let detail = t!("window-working-detail", work = work, count = count);
    Some((title, detail))
}

/// Set while Trek works on with its windows closed (`keep_working`), until a window of its is
/// back on screen: with it, the main window closing isn't the Quit command. It carries the
/// number of the `keep_working` that set it, so a watcher from an earlier one knows to stop.
struct InBackground(u64);

impl Global for InBackground {}

/// How long Trek waits, its windows closed, once its agents are done before it quits: the banners
/// saying they're done can still bring a thread back (a click on one reaches a Trek that runs).
pub const BACKGROUND_GRACE: std::time::Duration = std::time::Duration::from_secs(180);

/// How long a Trek kept in the tray (`general.stay_in_tray`) waits once nothing is at work before
/// it quits: for ever. The tray's Quit, or the Quit command, ends it.
pub const STAY: std::time::Duration = std::time::Duration::MAX;

/// How often a Trek working in the background looks to see whether it's done.
const BACKGROUND_TICK: std::time::Duration = std::time::Duration::from_secs(2);

/// Close Trek's windows and let its agents finish: it quits once nothing has been at work for
/// `grace` (never, for `STAY`), unless a window of its opens meanwhile (a launch of Trek, a banner
/// clicked, the tray icon).
pub fn keep_working(grace: std::time::Duration, cx: &mut App) {
    static TIMES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let this = TIMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    cx.set_global(InBackground(this));
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| window.remove_window());
    }
    // In the tray for good: nothing to watch for but the icon itself.
    if grace == STAY {
        tracing::info!("windows closed: Trek stays in the tray until its Quit");
        watch_tray(this, cx);
        return;
    }
    tracing::info!("windows closed: Trek works on and quits once nothing is at work");
    cx.spawn(async move |cx| {
        let mut idle_since: Option<std::time::Instant> = None;
        loop {
            cx.background_executor().timer(BACKGROUND_TICK).await;
            let done = cx.update(|cx| {
                // The main window is back (`show_main`), or closed again since and watched by a
                // later `keep_working`: nothing for this one to watch.
                if cx.try_global::<InBackground>().map(|b| b.0) != Some(this) {
                    return true;
                }
                // A thread's own window is (a banner clicked): not while it's open.
                if !cx.windows().is_empty() {
                    idle_since = None;
                    return false;
                }
                let ws = crate::workspace::workspace_global(cx);
                let busy = {
                    let ws = ws.read(cx);
                    !ws.working_threads().is_empty() || ws.agent_updates.running()
                };
                let now = std::time::Instant::now();
                if busy {
                    idle_since = None;
                    return false;
                }
                let since = *idle_since.get_or_insert(now);
                if now.duration_since(since) < grace {
                    return false;
                }
                cx.remove_global::<InBackground>();
                cx.dispatch_action(&crate::Quit);
                true
            });
            if done {
                break;
            }
        }
    })
    .detach();
}

/// How long Trek kept in the tray goes without its icon on the taskbar before its main window comes
/// back. Explorer restarting takes a few seconds, and the icon is added again once the taskbar
/// says it's back (`tray-icon` hears `TaskbarCreated`); one that doesn't come back would leave a
/// Trek nothing on screen can reach.
const TRAY_LOST: std::time::Duration = std::time::Duration::from_secs(20);

/// How long the way back to a Trek with its windows closed has been gone.
#[derive(Default)]
struct WayBack {
    gone_since: Option<std::time::Instant>,
}

impl WayBack {
    /// Seen `up` (the tray icon there, or a window of Trek's open) or not at `now`: true once it
    /// has been gone for `TRAY_LOST` without a break.
    fn gone_too_long(&mut self, up: bool, now: std::time::Instant) -> bool {
        if up {
            self.gone_since = None;
            return false;
        }
        now.duration_since(*self.gone_since.get_or_insert(now)) >= TRAY_LOST
    }
}

/// While Trek is kept in the tray by the `keep_working` numbered `this`: should the taskbar lose
/// its icon for good (`WayBack`), the main window comes back.
fn watch_tray(this: u64, cx: &mut App) {
    cx.spawn(async move |cx| {
        let mut way_back = WayBack::default();
        loop {
            cx.background_executor().timer(BACKGROUND_TICK).await;
            let done = cx.update(|cx| {
                // On screen again, or closed again and watched by a later `keep_working`.
                if cx.try_global::<InBackground>().map(|b| b.0) != Some(this) {
                    return true;
                }
                let up = !cx.windows().is_empty() || crate::tray::reachable(cx);
                if !way_back.gone_too_long(up, std::time::Instant::now()) {
                    return false;
                }
                tracing::warn!(
                    "kept in the tray, but the taskbar has had no Trek icon for {}s: the window comes back",
                    TRAY_LOST.as_secs()
                );
                show_main(crate::workspace::workspace_global(cx), cx);
                true
            });
            if done {
                break;
            }
        }
    })
    .detach();
}

/// Set on an app that ends with its main window: Windows has no Dock to keep Trek alive with no
/// window open, and the thread windows left would be a Trek with nothing to bring the main
/// window back. (On macOS the app stays, and the Dock icon reopens the main window.)
struct QuitWithMainWindow;

impl Global for QuitWithMainWindow {}

/// The quit is Trek's own (`quit`), not GPUI's, which quits the moment the last window is gone,
/// with no time for what `quit` waits for.
pub fn quit_with_main_window(cx: &mut App) {
    cx.set_global(QuitWithMainWindow);
    cx.set_quit_mode(QuitMode::Explicit);
}

/// End the app: the agents' sessions first.
///
/// On Windows the windows go first too, and the quit follows them after a moment. A window's
/// native state is let go by a task its drop queues, and one still queued as the loop ends never
/// runs: a text field in focus has handed the window the handle it takes the keys by, which is
/// then left holding the field's state when GPUI drops its entities (a `shots` build, or a test,
/// panics with "Exited with leaked handles" there). A window being updated can't be removed from
/// inside that update, so the work waits for the current one to finish; and a window closed by its
/// own close button has its task queued already, which the moment lets run.
///
/// A test run on a display of its own (`test_display`) does the same on a Mac: its windows close,
/// then the display goes, then the app. A display that went with a window still on it (one macOS
/// is still drawing as it closes counts) would have macOS put that window on the owner's screen
/// for what's left of the quit, so the moment is as long as that takes, three seconds at most;
/// and the display is given a moment to leave before the app does (see `test_display::end`).
pub fn quit(cx: &mut App) {
    // Files with unsaved edits: asked about first, in the main window (else whichever is open),
    // after the update the Quit command runs in, as that window may be the one being updated.
    let ws = crate::workspace::workspace_global(cx);
    if ws.read(cx).unsaved_files(cx) > 0 {
        let window = ws
            .read(cx)
            .main_window
            .or_else(|| cx.windows().into_iter().next());
        if let Some(window) = window {
            cx.defer(move |cx| {
                let asked = window.update(cx, |_, window, cx| {
                    settle_unsaved(window, cx, |cx| cx.defer(quit_now))
                });
                if asked.is_err() {
                    quit_now(cx);
                }
            });
            return;
        }
    }
    quit_now(cx);
}

/// `quit`, once nothing unsaved is in the way.
fn quit_now(cx: &mut App) {
    // The way out may hold the main thread a while (every thread saved, an update installed,
    // the windows let go of first on Windows): that's no freeze.
    crate::logging::freeze::stop();
    crate::workspace::workspace_global(cx).update(cx, |ws, _| {
        ws.quitting = true;
        ws.shutdown_sessions()
    });
    if !cfg!(target_os = "macos") || crate::test_display::id().is_some() {
        cx.defer(|cx| {
            for window in cx.windows() {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
            cx.spawn(async |cx| {
                for _ in 0..20 {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(150))
                        .await;
                    if !cx.update(|_| crate::test_display::windows_up()) {
                        break;
                    }
                }
                if cx.update(|_| crate::test_display::end()) {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(200))
                        .await;
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    } else {
        cx.quit();
    }
}

/// The Trek window with keyboard focus; `None` when another app is in front.
fn key_window(cx: &mut App) -> Option<AnyWindowHandle> {
    cx.windows().into_iter().find(|w| {
        w.update(cx, |_, window, _| window.is_window_active())
            .unwrap_or(false)
    })
}

/// Where an in-app notification goes: the window in front, else the main window, else any.
fn notice_window(
    workspace: &Entity<Workspace>,
    front: Option<AnyWindowHandle>,
    cx: &App,
) -> Option<AnyWindowHandle> {
    front
        .or(workspace.read(cx).main_window)
        .or_else(|| cx.windows().into_iter().next())
}

/// A thread needs the user or finished: toast, banner and sound per the notification settings.
/// Decided once for all windows, so a sound or banner never doubles up. Clicking either opens
/// the thread.
fn attention(
    workspace: &Entity<Workspace>,
    message: String,
    thread: &str,
    button: Option<String>,
    cx: &mut App,
) {
    let front = key_window(cx);
    let ws = workspace.read(cx);
    let alert = crate::system::alert_for(
        &ws.settings.notifications,
        front.is_some(),
        ws.viewing(thread, front),
    );
    if alert.sound {
        crate::system::play_alert_sound();
    }
    if alert.banner {
        #[cfg(all(windows, not(any(test, feature = "test-support"))))]
        register_toast_identity();
        // Posted by Trek rather than through a toast's system delivery, so it goes out with no
        // window open too, and its tag says which thread to open when it's clicked.
        let banner = SystemNotification {
            tag: attention_tag(thread),
            title: message.clone().into(),
            body: SharedString::default(),
            actions: Vec::new(),
        };
        match banner_link(thread) {
            Some(link) => cx.show_system_notification_with_launch(banner, link),
            None => cx.show_system_notification(banner),
        }
        // The first banner is where macOS asks for Notifications (its own prompt, with no room
        // for a reason): the card on Trek's window says why, for when the user is back, and
        // goes by itself once they're allowed. Only while they've never been asked: banners
        // turned down (on a Mac, or off for Trek in Windows' settings) were the user's choice,
        // which Settings › Notifications shows.
        if crate::permissions::status(crate::permissions::Permission::Notifications)
            == crate::permissions::Status::NotYet
        {
            workspace.update(cx, |ws, cx| {
                ws.ask_for(crate::setup::Feature::Banners, true, cx)
            });
        }
    }
    if alert.toast {
        let Some(target) = notice_window(workspace, front, cx) else {
            return;
        };
        let (ws, thread) = (workspace.clone(), thread.to_string());
        let note = match button {
            None => crate::toast::Toast::new(message),
            // The way to the thread spelled out, for one the user may not know is there (an
            // agent started it): the whole toast still opens it.
            Some(label) => {
                let (ws, thread) = (ws.clone(), thread.clone());
                let lifetime = toast_lifetime(&message, true);
                crate::toast::Toast::content(move |_, cx| {
                    let (ws, thread) = (ws.clone(), thread.clone());
                    h_flex()
                        .id("toast-body")
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(to_rems(text::LABEL))
                                .text_color(cx.theme().foreground)
                                .child(message.clone()),
                        )
                        .child(
                            Button::new("toast-open-thread")
                                .label(label.clone())
                                .small()
                                .flex_none()
                                .on_click(move |_, _, cx| reveal_thread(&ws, &thread, cx)),
                        )
                        .into_any_element()
                })
                .lifetime(lifetime)
            }
        }
        .on_click(move |_, _, cx| reveal_thread(&ws, &thread, cx));
        let _ = target.update(cx, |_, window, cx| crate::toast::push(window, note, cx));
    }
}

/// Windows shows a toast under its AppUserModelID's name and icon, which Trek, being no installed
/// app, registers itself: once a run, before the first toast.
#[cfg(all(windows, not(any(test, feature = "test-support"))))]
fn register_toast_identity() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        if let Some(png) = crate::assets::brand_bytes("brand/icon.png") {
            crate::winsys::register_toast_identity(
                crate::winsys::APP_ID,
                crate::winsys::APP_NAME,
                &png,
            );
        }
    });
}

const ATTENTION_TAG: &str = "trek-attention-";
const TRAY_TAG: &str = "trek-in-tray";

/// The file in the data folder that says the tray banner has been shown (`tray_notice`).
const TRAY_NOTICED: &str = "tray-noticed";

/// Whether the tray banner is still to be shown on this computer, noting that it now has been:
/// true the first time only.
pub fn tray_notice_due(data_dir: &std::path::Path) -> bool {
    let marker = data_dir.join(TRAY_NOTICED);
    if marker.exists() {
        return false;
    }
    let _ = std::fs::create_dir_all(data_dir);
    std::fs::write(&marker, b"").is_ok()
}

/// The first time closing the window leaves Trek in the tray, a banner says so: Windows tucks a
/// new tray icon away behind its ^ arrow, and a Trek that seems gone but is running can't be
/// found to bring back or to quit. Clicking the banner brings the window back. Not with banners
/// off, and not from a capture run, which would post it as the user's own Trek.
fn tray_notice(cx: &mut App) {
    let ws = crate::workspace::workspace_global(cx);
    let off = ws.read(cx).settings.notifications.mode == trek_core::settings::NotifyMode::Off;
    if off || std::env::var_os("TREK_SHOT_DIR").is_some() {
        return;
    }
    if !tray_notice_due(&trek_core::paths::data_dir()) {
        return;
    }
    #[cfg(all(windows, not(any(test, feature = "test-support"))))]
    register_toast_identity();
    cx.show_system_notification(SystemNotification {
        tag: TRAY_TAG.into(),
        title: t!("window-tray-title").into(),
        body: t!("window-tray-note").into(),
        actions: Vec::new(),
    });
}

/// The system notification tag for an alert about `thread`; a newer alert replaces an older one.
pub(crate) fn attention_tag(thread: &str) -> SharedString {
    format!("{ATTENTION_TAG}{thread}").into()
}

/// The thread a banner Trek posted is about.
fn attention_thread(tag: &str) -> Option<&str> {
    tag.strip_prefix(ATTENTION_TAG).filter(|id| !id.is_empty())
}

/// What a banner about `thread` opens when it's clicked, on Windows: its `trek://` link, which
/// Windows hands to Trek however things stand then. Trek running, the launch it makes passes the
/// link to it (`single_instance`); Trek quit (it does, once the work it kept going for is done),
/// the launch is Trek, which opens on the thread. Without one, a click reaches only the Trek that
/// posted the banner, while it runs (`init`'s handler).
///
/// Only from the Trek the links open (`winsys::owns_links`): a trial build's or a test's banner
/// would open the user's own Trek. None on macOS, whose banners go as they did.
fn banner_link(thread: &str) -> Option<String> {
    #[cfg(windows)]
    if crate::winsys::owns_links() {
        return Some(crate::thread_menu::link(thread));
    }
    let _ = thread;
    None
}

/// Bring `thread` on screen: its own window if it has one, else the main window (reopened if
/// it was closed) showing it. Deferred: called from a toast, the window it's in is busy, and
/// reaching it then would look like it had closed (and open a second main window).
pub fn reveal_thread(workspace: &Entity<Workspace>, thread: &str, cx: &mut App) {
    let (workspace, thread) = (workspace.clone(), thread.to_string());
    cx.defer(move |cx| reveal_now(&workspace, &thread, cx));
}

fn reveal_now(workspace: &Entity<Workspace>, thread: &str, cx: &mut App) {
    // A bot's alert opens Bots on it.
    if let Some(bot) = thread.strip_prefix(crate::workspace::bots::ALERT_PREFIX) {
        workspace.update(cx, |ws, cx| match bot {
            crate::workspace::bot_staff::ALERT => ws.open_staff(cx),
            bot => ws.open_bot(bot, cx),
        });
        return show_main(workspace.clone(), cx);
    }
    if workspace.read(cx).thread(thread).is_none() {
        return show_main(workspace.clone(), cx);
    }
    let own = workspace.read(cx).thread_windows.get(thread).copied();
    if own.is_some_and(|w| {
        w.update(cx, |_, window, cx| {
            crate::system::activate_window(window, cx)
        })
        .is_ok()
    }) {
        return;
    }
    // In the editor it opens in the AI side bar.
    workspace.update(cx, |ws, cx| ws.open_thread_here(thread, cx));
    show_main(workspace.clone(), cx);
}

/// The jump key: the next thread that needs the user, or a word on why there's none.
pub fn jump_to_needs_you(cx: &mut App) {
    let workspace = crate::workspace::workspace_global(cx);
    let from = thread_in_front(&workspace, cx);
    let next = workspace.update(cx, |ws, _| ws.next_needing_you(from.as_deref()));
    go_or_say(&workspace, next, cx);
}

/// The key back to where the user last sent a prompt.
pub fn jump_to_last_prompt(cx: &mut App) {
    let workspace = crate::workspace::workspace_global(cx);
    let from = thread_in_front(&workspace, cx);
    let back = workspace.read(cx).last_prompt_thread(from.as_deref());
    go_or_say(&workspace, back, cx);
}

/// The thread the user is on: the one in a thread window with the keys, else the main window's.
fn thread_in_front(workspace: &Entity<Workspace>, cx: &mut App) -> Option<String> {
    let front = key_window(cx);
    let ws = workspace.read(cx);
    front
        .and_then(|front| {
            ws.thread_windows
                .iter()
                .find(|(_, window)| **window == front)
                .map(|(id, _)| id.clone())
        })
        .or_else(|| ws.focused_thread().map(str::to_string))
}

fn go_or_say(workspace: &Entity<Workspace>, target: Result<String, String>, cx: &mut App) {
    match target {
        Ok(id) => reveal_thread(workspace, &id, cx),
        Err(message) => workspace.update(cx, |_, cx| {
            cx.emit(WorkspaceEvent::Toast {
                message,
                undo: None,
            })
        }),
    }
}

/// What plugins draw behind the chat (`background`), filling it, under everything else in it.
fn plugin_background(
    ws: &Entity<Workspace>,
    thread: Option<String>,
    cx: &App,
) -> Option<AnyElement> {
    let place = crate::plugins::render::Place {
        thread,
        ..crate::plugins::render::Place::of(ws)
    };
    let layers = crate::plugins::render::slot(trek_core::plugins::Slot::Background, &place, cx);
    (!layers.is_empty()).then(|| {
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .children(layers)
            .into_any_element()
    })
}

/// Sit `window`'s toasts `bottom` above its bottom edge, clear of the composer: they rise from
/// the bottom of the window, away from the title bar, the tabs and the start of the transcript.
pub fn place_toasts(bottom: Pixels, middle: Option<Pixels>, window: &Window, cx: &mut App) {
    crate::toast::place(window, bottom, middle, cx);
}

/// How long a toast stays up: long enough to read it, and at least ten seconds when it offers
/// an undo. The pointer on it holds it (`crate::toast`).
pub fn toast_lifetime(message: &str, undo: bool) -> std::time::Duration {
    // About four words a second, after a moment to notice it.
    let words = message.split_whitespace().count() as u64;
    let read = std::time::Duration::from_millis(2_000 + words * 250).clamp(
        std::time::Duration::from_secs(5),
        std::time::Duration::from_secs(12),
    );
    if undo {
        read.max(std::time::Duration::from_secs(10))
    } else {
        read
    }
}

fn toast(
    workspace: &Entity<Workspace>,
    message: String,
    undo: Option<UndoAction>,
    failed: bool,
    cx: &mut App,
) {
    let front = key_window(cx);
    let Some(target) = notice_window(workspace, front, cx) else {
        return;
    };
    // Putting files back can be taken back for a while: long enough to see what moved.
    // (So is moving Trek and clearing the old copy: a button that isn't missed in ten seconds.)
    let restore = matches!(
        undo,
        Some(UndoAction::Unrestore { .. } | UndoAction::MoveTrek | UndoAction::RemoveOldCopy(_))
    );
    let lifetime = if restore {
        UNDO_RESTORE_TOAST
    } else {
        let read = toast_lifetime(&message, undo.is_some());
        // Something that went wrong stays up long enough to read the reason.
        if failed {
            read.max(FAILURE_TOAST)
        } else {
            read
        }
    };
    let action = undo.map(|action| {
        let label = toast_button_label(&action);
        let for_good = toast_button_deletes(&action);
        (action, label, for_good)
    });
    // Spent once used: on its way out the toast takes no clicks, and this keeps a second press
    // before then from undoing twice.
    let gone = std::rc::Rc::new(std::cell::Cell::new(false));
    let ws = workspace.downgrade();
    let key = crate::toast::Toast::new_key();
    let own = key.clone();
    // The message and its button in one row.
    let note = crate::toast::Toast::content(move |_, cx| {
        h_flex()
            .id("toast-body")
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(to_rems(text::LABEL))
                    .text_color(cx.theme().foreground)
                    .child(message.clone()),
            )
            .when_some(action.clone(), |el, (action, label, for_good)| {
                let (ws, gone, own) = (ws.clone(), gone.clone(), own.clone());
                el.child(
                    Button::new("undo")
                        .when(for_good, |b| b.destructive())
                        .label(label)
                        .small()
                        .flex_none()
                        .on_click(move |_, window, cx| {
                            if gone.replace(true) {
                                return;
                            }
                            let _ = ws.update(cx, |ws, cx| ws.undo(action.clone(), cx));
                            crate::toast::dismiss(window, &own, cx);
                        }),
                )
            })
            .into_any_element()
    })
    .key(key)
    .lifetime(lifetime);
    let note = if failed { note.failed() } else { note };
    let _ = target.update(cx, |_, window, cx| crate::toast::push(window, note, cx));
}

/// What the button on a toast says.
pub fn toast_button_label(action: &UndoAction) -> String {
    match action {
        UndoAction::CancelRestart | UndoAction::CancelMove => t!("toast-not-now"),
        UndoAction::MaintainVerification(_) => t!("toast-maintain"),
        UndoAction::MoveTrek => t!("toast-move-trek"),
        UndoAction::RemoveOldCopy(_) => t!("toast-remove-old-copy"),
        UndoAction::OpenThread(_) => t!("toast-open-thread"),
        UndoAction::OpenPlugins => t!("toast-manage"),
        UndoAction::RevealFile(_) => t!("platform-show-in-file-manager"),
        UndoAction::OpenPrivacy(_) => t!("toast-open-settings"),
        UndoAction::SendFeedback => t!("palette-feedback"),
        UndoAction::RestartToUpdate => t!("updater-restart"),
        UndoAction::InstallWhenFree => t!("toast-when-they-finish"),
        _ => t!("toast-undo"),
    }
}

/// Whether the button on a toast deletes something for good, so its words are red.
pub fn toast_button_deletes(action: &UndoAction) -> bool {
    matches!(action, UndoAction::RemoveOldCopy(_))
}

/// The least a failure toast stays up.
pub const FAILURE_TOAST: std::time::Duration = std::time::Duration::from_secs(8);

/// How long a toast whose Undo puts files back stays up.
pub const UNDO_RESTORE_TOAST: std::time::Duration = std::time::Duration::from_secs(30);

/// One of the copies of the thread the main window acts on (`thread_menu::Copy`), if it has one.
fn copy_focused(ws: &Entity<Workspace>, what: crate::thread_menu::Copy, cx: &mut App) {
    if let Some(id) = crate::thread_menu::focused(ws, cx) {
        crate::thread_menu::copy(ws, &id, what, cx);
    }
}

impl TrekWindow {
    /// The sidebar's edge is pressed at `x`: from the folded edge the drag starts at no width, and
    /// the width the sidebar had is what a drag that folds it again gives back.
    fn begin_sidebar_drag(&mut self, x: Pixels, window: &Window, cx: &mut Context<Self>) {
        let folded = self.sidebar_motion.borrow().target() == 0.;
        let before = self
            .workspace
            .read(cx)
            .sidebar_width(window.viewport_size().width.as_f32());
        self.sidebar_drag = Some((x, if folded { 0. } else { before }, before));
        self.workspace.update(cx, |ws, cx| {
            ws.sidebar_dragging = true;
            // Native views (browser, simulator) would swallow the drag.
            ws.overlay_open = true;
            cx.notify();
        });
        cx.notify();
    }

    /// The pointer is at `x`: the sidebar's width follows it within its range, and folds when it's
    /// pulled narrower than the snap (and opens again when brought back out).
    fn drag_sidebar(&mut self, x: Pixels, window_width: f32, cx: &mut Context<Self>) {
        let Some((x0, w0, _)) = self.sidebar_drag else {
            return;
        };
        let wanted = w0 + (x - x0).as_f32();
        self.workspace.update(cx, |ws, cx| {
            let can_fold = !matches!(ws.route, Route::Settings(_));
            match trek_core::settings::sidebar_drag(
                wanted,
                sidebar_room(window_width),
                ws.sidebar_folded(),
                can_fold,
            ) {
                trek_core::settings::SidebarDrag::Open(w) => {
                    ws.settings.layout.sidebar_width = w;
                    ws.put_sidebar(false);
                }
                trek_core::settings::SidebarDrag::Folded => ws.put_sidebar(true),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// The pointer is let go: the width is kept (a sidebar left folded keeps the width it had
    /// before the drag, for the toggle to bring back).
    fn end_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        let Some((_, _, before)) = self.sidebar_drag.take() else {
            return;
        };
        self.workspace.update(cx, |ws, cx| {
            if ws.sidebar_folded() {
                ws.settings.layout.sidebar_width = before;
            }
            ws.sidebar_dragging = false;
            ws.overlay_open = false;
            ws.save_settings(cx);
            cx.notify();
        });
        cx.notify();
    }

    /// A double-click on the edge: Trek's own width, shown.
    fn reset_sidebar_width(&mut self, cx: &mut Context<Self>) {
        self.workspace.update(cx, |ws, cx| {
            ws.settings.layout.sidebar_width = trek_core::settings::DEFAULT_SIDEBAR_WIDTH;
            ws.put_sidebar(false);
            ws.save_settings(cx);
            cx.notify();
        });
    }

    /// The pointer moved with a column's edge in hand: that column follows it. A move with the
    /// button already up (let go before a frame was drawn to hear it) ends the drag instead.
    fn edge_dragged(
        &mut self,
        e: &MouseMoveEvent,
        panel_max: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.terminal_dock.read(cx).dragging() {
            let viewport = window.viewport_size().height.as_f32();
            self.terminal_dock
                .update(cx, |d, cx| d.drag_to(e.position.y, viewport, cx));
            return;
        }
        if !e.dragging() {
            self.edge_let_go(cx);
            return;
        }
        if let Some((x0, w0)) = self.panel_drag {
            let w = panel_drag_width(w0, x0.as_f32(), e.position.x.as_f32(), panel_max);
            self.right_panel.update(cx, |p, cx| {
                p.width = w;
                cx.notify();
            });
            cx.notify();
        } else if self.sidebar_drag.is_some() {
            self.drag_sidebar(e.position.x, window.viewport_size().width.as_f32(), cx);
        } else if self.split_drag.is_some() {
            self.drag_split(e.position.x, cx);
        }
    }

    /// The button came up with a column's edge in hand: the drag ends, its width kept.
    fn edge_let_go(&mut self, cx: &mut Context<Self>) {
        self.end_panel_drag(cx);
        self.end_sidebar_drag(cx);
        self.end_split_drag(cx);
        if self.terminal_dock.read(cx).dragging() {
            self.terminal_dock.update(cx, |d, cx| d.end_drag(cx));
        }
    }

    fn end_panel_drag(&mut self, cx: &mut Context<Self>) {
        if self.panel_drag.take().is_none() {
            return;
        }
        let w = self.right_panel.read(cx).width;
        self.right_panel.update(cx, |p, cx| p.set_width(w, cx));
        self.workspace.update(cx, |ws, cx| {
            ws.overlay_open = false;
            cx.notify();
        });
        cx.notify();
    }
}

impl Render for TrekWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("TrekWindow");
        crate::zoom::drawing(window);
        crate::perf::frame_begins();
        crate::chrome::let_go_of_hover(window, cx);
        self.workspace
            .update(cx, |ws, cx| ws.look_at_setup_on_screen(false, cx));
        let route = self.workspace.read(cx).route.clone();
        // A window too narrow for the sidebar, the chat and the tools panel: the sidebar steps aside.
        let in_settings = matches!(route, Route::Settings(_));
        let window_width = window.viewport_size().width.as_f32();
        let sidebar_width = self.workspace.read(cx).sidebar_width(window_width);
        let collapsed = self.workspace.read(cx).sidebar_folded()
            || sidebar_yields(
                window_width,
                sidebar_width,
                self.right_panel.read(cx).open,
                in_settings,
            );
        // A gear menu doesn't outlive a frame it's missing from, so the filter closes with the
        // sidebar rather than come back still waiting on that menu.
        if collapsed || in_settings {
            self.sidebar
                .update(cx, |sidebar, cx| sidebar.close_filter(cx));
        }
        if route == Route::Onboarding {
            // Glass shows on onboarding too, so its Appearance step changes the window live.
            let glass = self.workspace.read(cx).glass();
            crate::ui::apply_glass(
                window,
                glass,
                cx.theme().mode.is_dark(),
                &mut self.glass_applied,
                cx,
            );
            // Installs and sign-ins started from the agents step run in the terminal dock, under
            // the steps.
            let dock = self
                .terminal_dock
                .read(cx)
                .is_open(cx)
                .then(|| self.terminal_dock.clone());
            return v_flex()
                .size_full()
                .when(glass.is_none(), |el| el.bg(cx.theme().background))
                .text_color(cx.theme().foreground)
                .child(crate::chrome::title_bar(false, cx))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(self.onboarding.clone()),
                )
                .children(dock)
                .child(self.focus_anchor())
                .children(crate::motion::leaving_sheet(window, cx))
                .into_any_element();
        }
        // Toasts clear the composer on a thread, and the status bar in the editor.
        let mut toasts_middle = None;
        let toast_bottom = match &route {
            _ if self.workspace.read(cx).ide() => px(40.),
            Route::Thread(_) => {
                self.focused_composer(window, cx)
                    .read(cx)
                    .height()
                    .max(px(120.))
                    + px(16.)
            }
            // Over the header of a bot that is a web page, which would cover them lower down.
            Route::Bots => match self.bots.read(cx).toasts_top(cx) {
                Some(top) => (window.viewport_size().height - top + px(6.)).max(px(24.)),
                None => px(24.),
            },
            // Over the board's strip, or the box in its place.
            Route::Designs => {
                let (over, middle) = self.designs.read(cx).toasts_over(window, cx);
                toasts_middle = Some(middle);
                over
            }
            _ => px(24.),
        };
        place_toasts(toast_bottom, toasts_middle, window, cx);
        let backdrop = self.workspace.read(cx).backdrop();
        let glass = self.workspace.read(cx).glass();
        crate::ui::apply_glass(
            window,
            glass,
            cx.theme().mode.is_dark(),
            &mut self.glass_applied,
            cx,
        );
        let ide = self.workspace.read(cx).ide();
        let (now, motion) = (crate::motion::now(cx), self.workspace.read(cx).motion(cx));
        let animates = self.workspace.read(cx).sidebar_animates(collapsed, cx);
        let shown = sidebar_shown(&self.sidebar_motion, collapsed, animates, now, window);
        self.mode_motion
            .set_with(toggle_feel(window), if ide { 1. } else { 0. }, motion, now);
        let editor_in = self.mode_motion.frame(now, window).clamp(0., 1.);
        let crossing = self.mode_motion.moving(now);
        // Cached views (the Explorer, the sidebar, the transcript) replay their last painting,
        // opacity and all, while their place and size hold: under the cross-fade they'd stay as
        // they were and vanish when it ends. Each frame of it, and the one after, is drawn whole.
        if crossing || self.mode_fading {
            crate::motion::redraw_whole(window);
        }
        self.mode_fading = crossing;
        let (open, wanted_width, wants_full) = {
            let p = self.right_panel.read(cx);
            (p.open, p.width, p.open && p.full && !in_settings)
        };
        // The tools panel comes out of the window's right edge and grows from its side to fill
        // the window, on SURFACE, when the pointer does it on the panel's own buttons (an
        // occasional surface); a key (⌘J), a tool an agent or a link opens, and Reduce motion
        // put it there at once. Decided as the target changes, so a key typed mid-way doesn't
        // cut it short; at rest none of this asks for a frame.
        let glide = self.right_panel.read(cx).glide;
        if glide {
            // Taken: what it says is about this change only. No notify: nothing to redraw.
            self.right_panel.update(cx, |p, _| p.glide = false);
        }
        let by_pointer = motion && glide && !window.last_input_was_keyboard();
        // Closing, it goes back the way it is (full or at the side).
        let fill_to = if open {
            wants_full
        } else {
            self.panel_fill.target() >= 1.
        };
        for (spring, to) in [
            (&mut self.panel_motion, open),
            (&mut self.panel_fill, fill_to),
        ] {
            let to = if to { 1. } else { 0. };
            if spring.target() != to || !motion {
                spring.set(to, by_pointer, now);
            }
        }
        let panel_in = self.panel_motion.frame(now, window).clamp(0., 1.);
        let fill = self.panel_fill.frame(now, window).clamp(0., 1.);
        // Still drawn while it slides back out.
        let right_open = open || (panel_in > 0. && !in_settings);
        let panel_full = right_open && fill >= 1.;
        let filling = right_open && fill > 0. && fill < 1.;
        // Whatever the stored width, leave the chat column at least MIN_CHAT wide. A window too
        // narrow for both floats the panel over the chat's right side instead (`overlay_panel`).
        let side = if collapsed || in_settings {
            8.
        } else {
            sidebar_width
        };
        let room = window.viewport_size().width.as_f32() - side - 16.;
        // Filling the window, the panel lies over the sidebar and the chat, as wide as the window.
        let beside_overlay = overlay_panel(room);
        let overlay = panel_full || beside_overlay;
        let side_max = if beside_overlay {
            (room - 40.).max(240.)
        } else {
            (room - MIN_CHAT * 0.8).min((room - MIN_CHAT).max(crate::panels::MIN_PANEL))
        };
        let side_width = wanted_width.clamp(crate::panels::MIN_PANEL.min(side_max), side_max);
        let full_width = window.viewport_size().width.as_f32();
        let max_width = if panel_full { full_width } else { side_max };
        // A board of designs has the window to itself: its ground is the window's, and what
        // stands beside it has a line between and no margins.
        let board = route == Route::Designs && !ide;
        // Its panel goes up to the window's top, and the title bar ends where it begins.
        let docked = (board && !fluent::WINDOWS && right_open && !overlay && !filling)
            .then_some(side_width * panel_in);
        let right_width = if panel_full {
            full_width
        } else if filling {
            crate::motion::lerp(side_width, full_width, fill)
        } else {
            side_width
        };
        // On its way to filling the window or back, it's drawn over the chat growing from its
        // side, and the chat keeps the width it has beside the panel until it's all the way
        // there (so what shows to its left doesn't jump).
        let drawn = PanelDrawn {
            shown: panel_in,
            over: filling,
            keep: (filling && !beside_overlay).then_some(side_width),
            leaving: !open,
        };
        let dragging = self.panel_drag.is_some();
        let sidebar_held = self.sidebar_drag.is_some();
        let dock_dragging = self.terminal_dock.read(cx).dragging();
        let split_dragging = self.split_drag.is_some();
        let split_live = self.workspace.read(cx).split_live().is_some();
        // Editor mode: the workbench is everything under the title bar. The harness's route stays
        // as it was, for when the user switches back.
        let body = if crossing {
            // Switching modes: the one arriving fades in over the one leaving, sliding a few
            // points in from its side (the editor from the right). Both are drawn only while
            // they cross.
            let harness = self.harness(
                route,
                shown,
                in_settings,
                glass,
                right_open,
                right_width,
                overlay,
                drawn,
                dragging,
                (sidebar_width, sidebar_held),
                window,
                cx,
            );
            let editor = v_flex()
                .size_full()
                .child(self.ide.clone())
                .into_any_element();
            let (under, under_alpha, over, over_alpha, side) = if ide {
                (harness, 1. - editor_in, editor, editor_in, 1.)
            } else {
                (editor, editor_in, harness, 1. - editor_in, -1.)
            };
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .relative()
                .child(
                    v_flex()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .opacity(under_alpha)
                        .child(under),
                )
                .child(
                    v_flex()
                        .absolute()
                        .top_0()
                        .left(px(side * MODE_SLIDE * (1. - over_alpha)))
                        .size_full()
                        .opacity(over_alpha)
                        .occlude()
                        .child(over),
                )
                .into_any_element()
        } else if ide {
            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .child(self.ide.clone())
                .into_any_element()
        } else {
            self.harness(
                route,
                shown,
                in_settings,
                glass,
                right_open,
                right_width,
                overlay,
                drawn,
                dragging,
                (sidebar_width, sidebar_held),
                window,
                cx,
            )
        };
        // A column's edge in hand (the tools panel's, the sidebar's, a split's divider, the
        // terminal dock's): a cover over the whole window shows the resize pointer and keeps it
        // off what lies under it, and the drag hears every move and the release wherever the
        // pointer is, over the window or past its edge, until the button comes up. Listeners on
        // the window's root heard the pointer only while nothing that keeps it to itself lay over
        // it: over the tools panel, or past the window's right edge, the panel's edge pulled
        // right did nothing.
        let drag_cover = (dragging || sidebar_held || split_dragging || dock_dragging).then(|| {
            let this = cx.entity().downgrade();
            div()
                .id("drag-cover")
                .test_support()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .cursor(if dock_dragging {
                    CursorStyle::ResizeUpDown
                } else {
                    CursorStyle::ResizeLeftRight
                })
                .child(
                    canvas(
                        |_, _, _| (),
                        move |_, _, window, _| {
                            let moved = this.clone();
                            window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                                if phase == DispatchPhase::Bubble {
                                    let _ = moved.update(cx, |this, cx| {
                                        this.edge_dragged(e, max_width, window, cx)
                                    });
                                }
                            });
                            let released = this.clone();
                            window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                                if phase == DispatchPhase::Bubble && e.button == MouseButton::Left {
                                    let _ = released.update(cx, |this, cx| this.edge_let_go(cx));
                                }
                            });
                        },
                    )
                    .absolute()
                    .size_full(),
                )
        });
        v_flex()
            .id("trek-window")
            .key_context("TrekWindow")
            // Always there with a split showing: a quick click lets go before another frame.
            // Captured, so the focus has moved before the button let go over hears of its click.
            .when(split_live, |el| {
                el.capture_any_mouse_up(cx.listener(|this, e: &MouseUpEvent, window, cx| {
                    if e.button == MouseButton::Left {
                        this.pane_press_ended(window, cx)
                    }
                }))
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| this.pane_press_ended(window, cx)),
                )
            })
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .on_action(cx.listener(|this, _: &NewThread, window, cx| {
                // In the editor, ⌘N is a new chat in the AI side bar.
                if this.workspace.read(cx).ide() {
                    this.workspace.update(cx, |ws, cx| ws.ide_new_chat(cx));
                    this.ide.update(cx, |ide, cx| ide.focus_ai(window, cx));
                } else {
                    this.workspace.update(cx, |ws, cx| ws.new_thread(cx))
                }
            }))
            .on_action(cx.listener(|this, _: &crate::TakeSnapshot, window, cx| {
                this.focused_composer(window, cx)
                    .update(cx, |c, cx| c.snapshot_default(cx))
            }))
            .on_action(cx.listener(|this, _: &OpenFolder, _, cx| {
                // In the editor a folder opens as the IDE folder.
                if this.workspace.read(cx).ide() {
                    this.workspace.update(cx, |ws, cx| ws.open_ide_folder(cx))
                } else {
                    this.workspace.update(cx, |ws, cx| ws.open_folder(cx))
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| {
                this.workspace.update(cx, |ws, cx| {
                    ws.navigate(Route::Settings(SettingsPage::General), cx)
                })
            }))
            .on_action(cx.listener(|this, _: &About, _, cx| {
                this.workspace.update(cx, |ws, cx| {
                    ws.navigate(Route::Settings(SettingsPage::About), cx)
                })
            }))
            .on_action(cx.listener(|this, _: &CheckForUpdates, _, cx| {
                this.workspace.update(cx, |ws, cx| {
                    ws.check_for_updates(true, cx);
                    ws.navigate(Route::Settings(SettingsPage::Updates), cx);
                })
            }))
            // The interface's zoom, or the Browser's page while it has the keys.
            .on_action(cx.listener(|this, _: &crate::ZoomIn, window, cx| {
                let browser = this.right_panel.read(cx).browser();
                crate::zoom::key(crate::zoom::Step::In, browser, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::ZoomOut, window, cx| {
                let browser = this.right_panel.read(cx).browser();
                crate::zoom::key(crate::zoom::Step::Out, browser, window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::ResetZoom, window, cx| {
                let browser = this.right_panel.read(cx).browser();
                crate::zoom::key(crate::zoom::Step::Reset, browser, window, cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| {
                if this.workspace.read(cx).ide() {
                    this.ide.update(cx, |ide, cx| ide.toggle_primary(cx));
                    return;
                }
                let (ws, panel) = (this.workspace.clone(), this.right_panel.clone());
                toggle_sidebar(&ws, &panel, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SettleThread, _, cx| {
                // ⌘E settles in the harness only; the editor leaves it unbound.
                this.workspace.update(cx, |ws, cx| {
                    if let (false, Route::Thread(id)) = (ws.ide(), ws.route.clone()) {
                        ws.settle(&id, cx);
                    }
                })
            }))
            .on_action(cx.listener(|this, _: &Interrupt, _, cx| {
                this.workspace.update(cx, |ws, cx| {
                    if let Some(id) = ws.focused_thread().map(str::to_string) {
                        // The editor's side bar has no menu to ask with.
                        match ws.ide() {
                            true => ws.stop_here(&id, cx),
                            false => ws.stop_pressed(&id, &Scope::Main, cx),
                        }
                    }
                })
            }))
            .on_action(cx.listener(|this, _: &crate::AllowRequest, window, cx| {
                this.answer_card(CardKey::Allow, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &crate::AllowRequestForSession, window, cx| {
                    this.answer_card(CardKey::AllowForSession, window, cx)
                }),
            )
            .on_action(
                cx.listener(|this, _: &crate::AlwaysAllowRequest, window, cx| {
                    this.answer_card(CardKey::AlwaysAllow, window, cx)
                }),
            )
            .on_action(cx.listener(|this, _: &crate::DenyRequest, window, cx| {
                this.answer_card(CardKey::Deny, window, cx)
            }))
            .on_action(cx.listener(|this, _: &CycleHandHolding, _, cx| {
                this.workspace.update(cx, |ws, cx| {
                    let scope = ws.focused_scope();
                    ws.cycle_hand_holding(&scope, cx)
                })
            }))
            .on_action(cx.listener(|this, _: &OpenInNewWindow, _, cx| {
                if let Some(id) = this.workspace.read(cx).focused_thread().map(str::to_string) {
                    crate::thread_window::open(this.workspace.clone(), &id, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::OpenBeside, window, cx| {
                this.open_beside_keys(window, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::ShareThread, window, cx| {
                if let Some(id) = crate::thread_menu::focused(&this.workspace, cx) {
                    crate::share::open(this.workspace.clone(), &id, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &crate::CopyThreadLink, _, cx| {
                copy_focused(&this.workspace, crate::thread_menu::Copy::Link, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::CopyThreadMarkdown, _, cx| {
                copy_focused(&this.workspace, crate::thread_menu::Copy::Markdown, cx)
            }))
            .on_action(cx.listener(|this, _: &crate::CopyThreadFolder, _, cx| {
                copy_focused(&this.workspace, crate::thread_menu::Copy::Folder, cx)
            }))
            .on_action(cx.listener(|_, _: &Minimize, window, _| window.minimize_window()))
            .on_action(cx.listener(|this, _: &ToggleRightPanel, window, cx| {
                // ⌘J: the bottom panel in the editor, the tools panel in the harness.
                if this.workspace.read(cx).ide() {
                    this.ide.update(cx, |ide, cx| ide.toggle_panel(window, cx));
                } else {
                    this.right_panel.update(cx, |p, cx| p.toggle(cx))
                }
            }))
            .on_action(cx.listener(|this, _: &crate::SwitchMode, window, cx| {
                if this.workspace.read(cx).main_window == Some(window.window_handle()) {
                    this.workspace.update(cx, |ws, cx| ws.toggle_ide(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &crate::ToggleIde, window, cx| {
                // ⌘⇧E: the Explorer, in the editor (⌥⌘E is the one switch between modes).
                if this.workspace.read(cx).ide()
                    && this.workspace.read(cx).main_window == Some(window.window_handle())
                {
                    this.ide.update(cx, |ide, cx| {
                        ide.show_view(crate::ide::SideView::Explorer, window, cx)
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &crate::ToggleIdeSearch, window, cx| {
                if this.workspace.read(cx).ide()
                    && this.workspace.read(cx).main_window == Some(window.window_handle())
                {
                    this.ide.update(cx, |ide, cx| {
                        ide.show_view(crate::ide::SideView::Search, window, cx)
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &crate::FocusScm, window, cx| {
                if this.workspace.read(cx).ide() {
                    this.ide.update(cx, |ide, cx| {
                        ide.show_view(crate::ide::SideView::Scm, window, cx)
                    });
                }
            }))
            .on_action(cx.listener(|this, _: &crate::ToggleAiBar, window, cx| {
                if this.workspace.read(cx).ide() {
                    this.ide.update(cx, |ide, cx| ide.toggle_ai(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &crate::ToggleTerminal, window, cx| {
                if this.workspace.read(cx).ide() {
                    this.ide
                        .update(cx, |ide, cx| ide.toggle_terminal(window, cx));
                } else {
                    this.terminal_dock.update(cx, |d, cx| d.toggle(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &crate::QuickOpen, window, cx| {
                // ⌘P: the IDE folder's files in the editor; the palette in the harness.
                if this.workspace.read(cx).ide() {
                    this.palette.update(cx, |p, cx| p.toggle_files(window, cx));
                } else {
                    this.palette.update(cx, |p, cx| p.toggle(window, cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenPalette, window, cx| {
                this.palette.update(cx, |p, cx| p.toggle(window, cx))
            }))
            .on_action(cx.listener(|this, _: &OpenBasecamp, _, cx| {
                this.workspace
                    .update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx))
            }))
            .on_action(cx.listener(|this, _: &crate::OpenNotes, _, cx| {
                this.workspace
                    .update(cx, |ws, cx| ws.navigate(Route::Notes, cx))
            }))
            .on_action(cx.listener(|this, _: &crate::OpenStudy, _, cx| {
                this.workspace
                    .update(cx, |ws, cx| ws.navigate(Route::Study, cx))
            }))
            .on_action(cx.listener(|this, _: &crate::CloseTab, window, cx| {
                // ⌘W: the editor tab in front, or the file shown on its own (asking first if it
                // has unsaved edits), else the thread's tab.
                if this.close_editor(window, cx) {
                    return;
                }
                this.workspace.update(cx, |ws, cx| {
                    // In a split, the pane with the focus: its thread keeps its tab.
                    if ws.close_focused_pane(cx) {
                        return;
                    }
                    if let Route::Thread(id) = ws.route.clone() {
                        ws.close_tab(&id, cx);
                    }
                })
            }))
            .on_action(cx.listener(|this, _: &crate::NextTab, window, cx| {
                if this.workspace.read(cx).ide() {
                    this.ide.update(cx, |ide, cx| ide.cycle_tab(1, window, cx));
                } else {
                    this.workspace.update(cx, |ws, cx| ws.cycle_tab(1, cx))
                }
            }))
            .on_action(cx.listener(|this, _: &crate::PreviousTab, window, cx| {
                if this.workspace.read(cx).ide() {
                    this.ide.update(cx, |ide, cx| ide.cycle_tab(-1, window, cx));
                } else {
                    this.workspace.update(cx, |ws, cx| ws.cycle_tab(-1, cx))
                }
            }))
            .bg(match board {
                true => crate::designs::draw::ground(cx),
                false => crate::ui::chrome_bg(glass, cx),
            })
            // Out beside a board, the sidebar has its own ground, up to the window's top.
            .when(board && shown > 0., |el| {
                let backdrop = backdrop.clone().map(|(spec, dim)| {
                    crate::ui::window_backdrop(&spec, dim, Some(sidebar_width), cx)
                });
                el.relative().child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h_full()
                        .w(px(sidebar_width * shown))
                        .overflow_hidden()
                        .bg(crate::ui::chrome_bg(None, cx))
                        .child(
                            div()
                                .relative()
                                .h_full()
                                .w(window.viewport_size().width)
                                .children(backdrop.into_iter().flatten()),
                        )
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .right_0()
                                .h_full()
                                .w(px(1.))
                                .bg(crate::ui::panel_border(None, cx)),
                        ),
                )
            })
            .when_some(backdrop.filter(|_| !board), |el, (spec, dim)| {
                el.relative().children(crate::ui::window_backdrop(
                    &spec,
                    dim,
                    Some(sidebar_width),
                    cx,
                ))
            })
            .child(self.focus_anchor())
            // Interactive artifacts' web views: numbered here, placed by `layer_end` below.
            .child(crate::artifact::layer_start())
            .child(
                self.title.clone().cached(
                    match docked {
                        Some(panel) => {
                            StyleRefinement::default().w(window.viewport_size().width - px(panel))
                        }
                        None => StyleRefinement::default().w_full(),
                    }
                    .flex_none()
                    .h(gpui_kit::component::TITLE_BAR_HEIGHT),
                ),
            )
            .child(body)
            // A theme switch's veil, over the window while its layout changes (`themes`).
            .children(crate::themes::veil(cx))
            // ⌘K, drawn over everything else in the window.
            .child(self.palette.clone())
            .child(self.preview.clone())
            .child(self.update_card.clone())
            .children(crate::motion::leaving_sheet(window, cx))
            .child(self.reveal.clone())
            // Windows: the caption buttons stay reachable over what covers the title bar.
            .children(
                (self.palette.read(cx).open
                    || self.preview.read(cx).is_open()
                    || self.update_card.read(cx).is_open()
                    || self.reveal.read(cx).showing())
                .then(|| crate::chrome::caption_over_overlays(window, cx))
                .flatten(),
            )
            // Over everything while an edge is in hand.
            .children(drag_cover)
            .child(crate::artifact::layer_end())
            // TREK_PERF: painted last, it times the frame.
            .children(crate::perf::probe())
            .into_any_element()
    }
}

impl TrekWindow {
    /// Everything under the title bar in the harness: the inbox, the routed content, the tools.
    #[allow(clippy::too_many_arguments)]
    fn harness(
        &mut self,
        route: Route,
        shown: f32,
        in_settings: bool,
        glass: Option<f32>,
        right_open: bool,
        right_width: f32,
        overlay: bool,
        drawn: PanelDrawn,
        dragging: bool,
        (sidebar_width, sidebar_held): (f32, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // The heavy views are cached: a frame that only moves the working bar reuses them as
        // drawn. Each re-renders when it's notified.
        let fill = || StyleRefinement::default().size_full();
        let tabs = crate::tabs::strip(&self.workspace, cx);
        // The hub, pinned at the right edge under the tabs while it's shown (its button hides it).
        // Only with room for it beside the transcript: what's left of the window once the sidebar
        // and a docked tools panel have theirs. A narrower window keeps the transcript whole.
        let room = window.viewport_size().width.as_f32()
            - sidebar_width * shown
            - match drawn.keep {
                Some(kept) => kept,
                None if right_open && !overlay && !drawn.over => right_width * drawn.shown,
                None => 0.,
            };
        // The main area inside its margins and border: what a split's two panes would share.
        let main_room = room - 10. - 8. * (1. - shown);
        let (hub_scope, split_live) = {
            let ws = self.workspace.read(cx);
            ws.split_room.set(main_room);
            (ws.harness_scope(), ws.split_live().is_some())
        };
        // In a split it comes after the two panes' minimum: they hold what opened them.
        let hub_room = if split_live {
            crate::workspace::split::fits(main_room - HUB_COLUMN)
        } else {
            room >= HUB_ROOM
        };
        self.workspace.read(cx).hub_room.set(hub_room);
        let hub_col = {
            let ws = self.workspace.read(cx);
            ws.settings.layout.hub_open && hub_room && crate::hub::shown(ws, &hub_scope)
        }
        .then(|| crate::hub::column(self.workspace.clone(), hub_scope, window, cx));
        let hub_width = if hub_col.is_some() { HUB_COLUMN } else { 0. };
        let tab_height = if tabs.is_some() {
            crate::tabs::HEIGHT
        } else {
            0.
        };
        // The terminal dock, under the chat (threads and drafts) while the one on screen has it shown.
        let dock = self
            .terminal_dock
            .read(cx)
            .is_open(cx)
            .then(|| self.terminal_dock.clone());
        // Art across the chat (a new thread, or behind a thread's transcript and composer), under
        // the scrim its text needs; the new-thread screen shows it stronger.
        let chat_art = match &route {
            Route::Draft { .. } | Route::Thread(_) => crate::backgrounds::chat_pane_art(
                &self.workspace.read(cx).settings.appearance,
                matches!(route, Route::Draft { .. }),
                cx,
            ),
            _ => None,
        };
        // What plugins put over and under the new-thread composer, in its column.
        let draft_project = match &route {
            Route::Draft { project } => project.clone(),
            _ => None,
        };
        let (draft_above, draft_below) = match &route {
            Route::Draft { project } => {
                let place = crate::plugins::render::Place {
                    project: project.clone(),
                    ..crate::plugins::render::Place::of(&self.workspace)
                };
                let column = self.workspace.read(cx).column();
                let band = |items: Vec<AnyElement>, below: bool| {
                    (!items.is_empty()).then(|| {
                        h_flex()
                            .w_full()
                            .justify_center()
                            .px_6()
                            .child(
                                v_flex()
                                    .w_full()
                                    .max_w(column)
                                    .px(px(4.))
                                    .gap(px(16.))
                                    .when(below, |el| el.pt(px(32.)))
                                    .when(!below, |el| el.pb(px(32.)))
                                    .children(items),
                            )
                            .into_any_element()
                    })
                };
                (
                    band(
                        crate::plugins::render::slot(
                            trek_core::plugins::Slot::NewThreadAbove,
                            &place,
                            cx,
                        ),
                        false,
                    ),
                    band(
                        crate::plugins::render::slot(
                            trek_core::plugins::Slot::NewThreadBelow,
                            &place,
                            cx,
                        ),
                        true,
                    ),
                )
            }
            _ => (None, None),
        };
        // Trek's own over and under the new-thread composer: an agent to set up when none is
        // ready, a feature's permissions to allow, and the rest of setup (`setup`).
        let mut setting_up = false;
        let (setup_above, setup_below) = match &route {
            Route::Draft { .. } => {
                let column = self.workspace.read(cx).column();
                let band = |el: AnyElement, below: bool| {
                    h_flex()
                        .w_full()
                        .justify_center()
                        .px_6()
                        .child(
                            v_flex()
                                .w_full()
                                .max_w(column)
                                .when(below, |el| el.pt(px(12.)))
                                .when(!below, |el| el.pb(px(16.)))
                                .child(el),
                        )
                        .into_any_element()
                };
                // The panel gives way in a short window (it scrolls inside its own card), so the
                // composer under it stays on screen.
                let shrinks = |el: AnyElement| {
                    v_flex()
                        .w_full()
                        .min_h_0()
                        .items_center()
                        .px_6()
                        .child(
                            v_flex()
                                .w_full()
                                .min_h_0()
                                .max_w(column)
                                .pb(px(16.))
                                .child(el),
                        )
                        .into_any_element()
                };
                let panel = crate::setup::connect_panel(&self.workspace, cx);
                setting_up = panel.is_some();
                (
                    panel
                        .map(shrinks)
                        .or_else(|| crate::setup::ask_card(&self.workspace, cx))
                        .or_else(|| {
                            crate::project_setup::card(&self.workspace, &Scope::Main, window, cx)
                        }),
                    crate::setup::setup_card(&self.workspace, cx).map(|el| band(el, true)),
                )
            }
            _ => (
                crate::setup::ask_card(&self.workspace, cx).or_else(|| {
                    crate::project_setup::card(&self.workspace, &Scope::Main, window, cx)
                }),
                None,
            ),
        };
        let board = route == Route::Designs;
        let content = {
            match route {
                Route::Settings(_) => self.settings.clone().into_any_element(),
                Route::Basecamp => self.basecamp.clone().cached(fill()).into_any_element(),
                Route::Notes => self.notes.clone().into_any_element(),
                Route::Designs => self.designs.clone().into_any_element(),
                Route::Study | Route::StudyPage(_) => self.study.clone().into_any_element(),
                Route::Bots => self.bots.clone().into_any_element(),
                Route::Page { .. } => self.page_host.clone().into_any_element(),
                Route::Editor { path } => {
                    let ev = self
                        .ide
                        .update(cx, |ide, cx| ide.view_for(&path, window, cx));
                    // An editor draws its own header here, with its ×; a preview (an image, a PDF)
                    // has none, so the way out is drawn over it.
                    let header = self.editor(cx).is_none().then(|| {
                        let theme = cx.theme().clone();
                        let name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        let dir = path
                            .parent()
                            .map(trek_core::paths::tildify)
                            .unwrap_or_default();
                        h_flex()
                            .px_3()
                            .h(px(40.))
                            .flex_none()
                            .gap_2()
                            .border_b_1()
                            .border_color(theme.border)
                            .text_size(to_rems(text::LABEL))
                            .child(
                                Icon::new(IconName::File)
                                    .small()
                                    .text_color(theme.muted_foreground),
                            )
                            .child(div().min_w_0().truncate().font_medium().child(name))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(dir),
                            )
                            .child(
                                crate::ui::icon_button(
                                    "editor-close",
                                    IconName::Close,
                                    t!(
                                        "window-editor-close-tip",
                                        keys = crate::keys::hint(crate::keys::Id::CloseTab)
                                    ),
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.workspace.update(cx, |_, cx| {
                                            cx.emit(WorkspaceEvent::Editor(EditorCommand::Close))
                                        })
                                    },
                                )),
                            )
                    });
                    v_flex()
                        .size_full()
                        .min_w_0()
                        .children(tabs)
                        .children(header)
                        .child(div().flex_1().min_h_0().child(ev.cached(fill())))
                        .into_any_element()
                }
                Route::Draft { .. } => v_flex()
                    .size_full()
                    .min_w_0()
                    .children(tabs)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .children(plugin_background(&self.workspace, None, cx))
                                    .child(
                                        div()
                                            .absolute()
                                            .top_0()
                                            .left_0()
                                            .size_full()
                                            .child(self.thread_view.clone().cached(fill())),
                                    )
                                    .child(
                                        v_flex()
                                            .absolute()
                                            .top_0()
                                            .left_0()
                                            .size_full()
                                            .justify_center()
                                            .pb(px(32.))
                                            // Its card may take the whole height: not its edge.
                                            .when(setting_up, |el| el.pt(px(16.)).pb(px(16.)))
                                            // The new-thread screen: Trek's own (the composer,
                                            // with what plugins put over and under it), or a
                                            // plugin's in its place.
                                            .child(crate::plugins::render::surface(
                                                trek_core::plugins::Surface::NewThread,
                                                v_flex()
                                                    .w_full()
                                                    .when(setting_up, |el| {
                                                        el.min_h_0().max_h_full()
                                                    })
                                                    .children(setup_above)
                                                    .children(draft_above)
                                                    .child(div().w_full().flex_none().child(
                                                        Composer::element(
                                                            &self.composer,
                                                            &mut self.composer_changed,
                                                            cx,
                                                        ),
                                                    ))
                                                    .children(setup_below)
                                                    .children(draft_below)
                                                    .into_any_element(),
                                                crate::plugins::render::Place {
                                                    project: draft_project.clone(),
                                                    ..crate::plugins::render::Place::of(
                                                        &self.workspace,
                                                    )
                                                },
                                                cx,
                                            )),
                                    ),
                            )
                            .children(hub_col),
                    )
                    .children(dock)
                    .into_any_element(),
                _ if split_live => {
                    let panes = self.split_view(main_room - hub_width, setup_above, window, cx);
                    v_flex()
                        .size_full()
                        .min_w_0()
                        .children(tabs)
                        .child(h_flex().flex_1().min_h_0().child(panes).children(hub_col))
                        .children(dock)
                        .into_any_element()
                }
                _ => v_flex()
                    .size_full()
                    .min_w_0()
                    .children(tabs)
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h_0()
                            .child(
                                v_flex()
                                    .relative()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    .child(Composer::in_pane(&self.composer, cx))
                                    .children(plugin_background(
                                        &self.workspace,
                                        self.workspace
                                            .read(cx)
                                            .focused_thread()
                                            .map(str::to_string),
                                        cx,
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_h_0()
                                            .child(self.thread_view.clone().cached(fill())),
                                    )
                                    .child(crate::working_bar::cached(
                                        &self.working_bar,
                                        self.thread_view.read(cx).tail.clone(),
                                        cx,
                                    ))
                                    .child(crate::background_strip::cached(
                                        &self.background_strip,
                                        cx,
                                    ))
                                    .children(setup_above)
                                    // The composer: Trek's own, or a plugin's around it.
                                    .child(crate::plugins::render::surface(
                                        trek_core::plugins::Surface::Composer,
                                        Composer::element_under(
                                            &self.composer,
                                            &self.background_strip,
                                            &mut self.composer_changed,
                                            cx,
                                        ),
                                        crate::plugins::render::Place {
                                            thread: self
                                                .workspace
                                                .read(cx)
                                                .focused_thread()
                                                .map(str::to_string),
                                            ..crate::plugins::render::Place::of(&self.workspace)
                                        },
                                        cx,
                                    )),
                            )
                            .children(hub_col),
                    )
                    .children(dock)
                    .into_any_element(),
            }
        };
        let drop_zones = self.drop_zones(tab_height, main_room, main_room - hub_width, cx);
        let docked = board && !fluent::WINDOWS && !overlay && !drawn.over;
        let main = div().flex_1().min_w_0().h_full();
        let main = match board {
            // Edge to edge: its ground is the window's.
            true => main.child(content),
            false => main
                .pr_2()
                .pb_2()
                .when(shown < 1., |el| el.pl(px(8. * (1. - shown)))) // scale: ok, eased into place
                .child(
                    div()
                        .size_full()
                        .rounded(px(fluent::surface(radius::CARD)))
                        .border_1()
                        .border_color(crate::ui::panel_border(glass, cx))
                        .bg(crate::ui::panel_bg(glass, cx))
                        .overflow_hidden()
                        .relative()
                        .children(chat_art)
                        .children(crate::ui::glass_sheen(glass, cx))
                        .child(content)
                        .children(drop_zones),
                ),
        };
        // On a board the row begins at the window's top, for the panel, and what else is in it
        // stays under the title bar.
        let under = px(if docked {
            crate::chrome::TITLE_BAR_HEIGHT_PX
        } else {
            0.
        });
        let main = main.when(board, |el| el.pt(under));
        h_flex()
            .flex_1()
            .min_h_0()
            .relative()
            .mt(-under)
            // The sidebar slides out to the left as it folds (`shown` of it showing), the
            // content widening into its room; at rest it's simply there or not.
            .when(shown > 0. && !in_settings, |el| {
                let sidebar = self.sidebar.clone().cached(
                    StyleRefinement::default()
                        .w(px(sidebar_width))
                        .h_full()
                        .flex_none(),
                );
                let sidebar = div().h_full().flex_none().pt(under).child(sidebar);
                el.child(if shown >= 1. {
                    sidebar.into_any_element()
                } else {
                    // Folding away, it's inert: a click on its way out does nothing.
                    let sidebar = if self.sidebar_motion.borrow().target() == 0. {
                        crate::motion::inert(sidebar).into_any_element()
                    } else {
                        sidebar.into_any_element()
                    };
                    div()
                        .w(px(sidebar_width * shown))
                        .h_full()
                        .flex_none()
                        .overflow_hidden()
                        .child(
                            div()
                                .w(px(sidebar_width))
                                .h_full()
                                .ml(px(-sidebar_width * (1. - shown))) // scale: ok, eased into place
                                .child(sidebar),
                        )
                        .into_any_element()
                })
            })
            .when(in_settings, |el| el.child(self.settings_nav.clone()))
            .child(main)
            // Grab strip on the sidebar's right edge (on the folded edge, to bring it out): drag to
            // resize and to fold, double-click for the default width.
            .child({
                let edge = if in_settings {
                    sidebar_width
                } else {
                    sidebar_width * shown
                };
                crate::ui::column_grab("sidebar-resize", sidebar_held, cx)
                    .top(under)
                    .bottom_0()
                    .left(px((edge - 6.).max(0.)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            if e.click_count >= 2 {
                                this.reset_sidebar_width(cx);
                                return;
                            }
                            this.begin_sidebar_drag(e.position.x, window, cx);
                        }),
                    )
                    .test_support()
            })
            .when(right_open && !in_settings, |el| {
                let theme = cx.theme().clone();
                // Grab strip on the panel's left edge: drag to resize, double-click to reset.
                let handle = crate::ui::column_grab("panel-resize", dragging, cx)
                    .map(|el| match board && !overlay {
                        true => el.bottom_0().left(px(-6.)),
                        false => el.bottom(px(8.)).left(px(-9.)),
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                            // It lies a little over the chat's edge: the press is the grab's alone.
                            cx.stop_propagation();
                            if e.click_count >= 2 {
                                this.right_panel.update(cx, |p, cx| {
                                    p.set_width(trek_core::settings::DEFAULT_RIGHT_PANEL_WIDTH, cx)
                                });
                                return;
                            }
                            this.panel_drag = Some((e.position.x, right_width));
                            // Native views (browser, simulator) would swallow the drag.
                            this.workspace.update(cx, |ws, cx| {
                                ws.overlay_open = true;
                                cx.notify();
                            });
                            cx.notify();
                        }),
                    )
                    .test_support();
                let full = self.right_panel.read(cx).full;
                let beside = board && !overlay && !drawn.over;
                let panel = div()
                    .relative()
                    .w(px(right_width))
                    .flex_none()
                    .h_full()
                    // The pointer over the panel is the panel's, margins included: over the chat
                    // (a narrow window) or the whole window (filling it), a click on its header or
                    // a tool must not also reach the tab strip's + or a sidebar row lying under it.
                    .occlude()
                    .when(!beside, |el| el.pr_2().pb_2())
                    // Filling the window it has nothing beside it to be dragged against.
                    .when(full, |el| el.pl_2())
                    .child(
                        div()
                            .size_full()
                            .map(|el| match beside {
                                // Beside a board, a line is between the two and that's all.
                                true => el.border_l_1(),
                                false => (el.rounded(px(fluent::surface(radius::CARD)))).border_1(),
                            })
                            .border_color(crate::ui::panel_border(glass, cx))
                            // Over the chat it needs a solid face, and a shadow to lift it off.
                            .when(overlay, |el| el.bg(theme.background).shadow_lg())
                            .when(overlay && fluent::WINDOWS, |el| {
                                el.shadow(fluent::flyout_shadow(Vec::new(), cx))
                            })
                            .when(!overlay, |el| {
                                el.bg(crate::ui::panel_bg(glass.filter(|_| !beside), cx))
                            })
                            .overflow_hidden()
                            .relative()
                            .when(!overlay, |el| {
                                el.children(crate::ui::glass_sheen(glass.filter(|_| !beside), cx))
                            })
                            .child(self.right_panel.clone().cached(fill())),
                    )
                    .when(!full, |el| el.child(handle));
                // Coming out of the window's right edge (or going back in): as much of it as is
                // out shows, its left edge leading, laid out whole so nothing in it rewraps.
                let panel = if drawn.shown < 1. {
                    div()
                        .id("tools-sliding")
                        .test_support()
                        .w(px(right_width * drawn.shown))
                        .flex_none()
                        .h_full()
                        .overflow_hidden()
                        .child(panel)
                } else {
                    div()
                        .id("tools-out")
                        .test_support()
                        .flex_none()
                        .h_full()
                        .child(panel)
                };
                // On its way back in, what's left of it still takes the pointer (nothing under it
                // gets a click meant for it) but does nothing with it, as a sheet or the palette
                // leaving: a second press on its hide button doesn't bring it back, and a press
                // on a terminal going away doesn't leave the keys in it.
                let panel = panel.relative().when(drawn.leaving, |el| {
                    el.child(
                        div()
                            .id("tools-leaving")
                            .test_support()
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .occlude(),
                    )
                });
                if overlay || drawn.over {
                    el.relative()
                        .when_some(drawn.keep, |el, kept| {
                            el.child(div().w(px(kept)).flex_none().h_full())
                        })
                        .child(
                            div()
                                .id("tools-overlay")
                                .test_support()
                                .absolute()
                                .top_0()
                                .right_0()
                                .h_full()
                                .child(panel),
                        )
                } else {
                    el.child(panel)
                }
            })
            .into_any_element()
    }
}

/// How the tools panel is drawn this frame (see `render`): how far it's out of the window's right
/// edge, whether it's on its way to filling the window or back (drawn over the chat), and the
/// width the chat keeps beside it meanwhile, and whether it's on its way back in (closed, still
/// drawn as it goes).
#[derive(Clone, Copy)]
pub(crate) struct PanelDrawn {
    shown: f32,
    over: bool,
    keep: Option<f32>,
    leaving: bool,
}

#[cfg(test)]
mod tray_tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{TRAY_LOST, WayBack, stays_in_tray};
    use std::time::{Duration, Instant};

    #[test]
    fn closing_keeps_trek_in_the_tray_only_with_its_icon_there() {
        assert!(stays_in_tray(true, true, true));
        assert!(
            !stays_in_tray(true, true, false),
            "an icon the taskbar never took (or lost) is no way back"
        );
        assert!(!stays_in_tray(true, false, false), "the icon turned off");
        assert!(!stays_in_tray(false, true, true), "the setting off");
    }

    #[test]
    fn the_window_comes_back_once_the_icon_has_been_gone_a_while() {
        let start = Instant::now();
        let mut way_back = WayBack::default();
        assert!(!way_back.gone_too_long(true, start));
        assert!(!way_back.gone_too_long(false, start), "Explorer restarting");
        assert!(!way_back.gone_too_long(false, start + TRAY_LOST / 2));
        // Back before the time was up: the count starts again.
        assert!(!way_back.gone_too_long(true, start + TRAY_LOST / 2));
        assert!(!way_back.gone_too_long(false, start + TRAY_LOST));
        assert!(!way_back.gone_too_long(false, start + TRAY_LOST + TRAY_LOST / 2));
        assert!(way_back.gone_too_long(false, start + TRAY_LOST * 2));
        assert!(way_back.gone_too_long(false, start + TRAY_LOST * 2 + Duration::from_secs(1)));
    }
}

#[cfg(test)]
mod panel_drag_tests {
    use super::panel_drag_width;
    use crate::panels::MIN_PANEL;

    #[test]
    fn the_panels_edge_follows_the_pointer_both_ways_within_its_range() {
        // Grabbed at x=800 with the panel 440 wide, room for up to 900.
        assert_eq!(panel_drag_width(440., 800., 700., 900.), 540.); // pulled left: wider
        assert_eq!(panel_drag_width(440., 800., 880., 900.), 360.); // pushed right: narrower
        assert_eq!(panel_drag_width(440., 800., 800., 900.), 440.); // not moved
        // Held at both ends.
        assert_eq!(panel_drag_width(440., 800., 5000., 900.), MIN_PANEL);
        assert_eq!(panel_drag_width(440., 800., -5000., 900.), 900.);
        // A window with less room than the minimum: no panic, the room is the most.
        assert_eq!(panel_drag_width(440., 800., 900., 240.), 240.);
        assert_eq!(panel_drag_width(440., 800., 100., 240.), 240.);
    }
}
