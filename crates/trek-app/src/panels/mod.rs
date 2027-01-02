//! Right panel (Synara-style): tabs of tools — Terminal, Browser, Simulator, iPhone, Explorer,
//! Side chat, Git.

pub mod branch_graph;
pub mod browser;
pub mod browser_adblock;
pub mod browser_extensions;
pub mod explorer;
pub mod git;
pub mod ide_search;
#[cfg(target_os = "macos")]
pub mod phone;
// A PC's iPhone tool: its screen through CoreDevice's services, its apps and files through Apple
// Mobile Device Service.
pub mod android;
#[cfg(windows)]
#[path = "phone/windows.rs"]
pub mod phone;
mod simhid;
pub mod simulator;
pub mod team;
pub mod terminal;
pub mod terminal_links;

use crate::fluent;
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::ui::Tip as _;
use crate::workspace::{PanelTool, Workspace};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use trek_i18n::t;

pub fn tool_icon(tool: PanelTool) -> Icon {
    match tool {
        PanelTool::Terminal => Icon::new(IconName::SquareTerminal),
        PanelTool::Browser => Icon::new(IconName::Globe),
        PanelTool::Explorer => Icon::new(IconName::FolderOpen),
        PanelTool::SideChat => Icon::new(crate::assets::Lucide::MessageSquare),
        PanelTool::Git => Icon::new(crate::assets::Lucide::GitBranch),
        PanelTool::Simulator => Icon::new(crate::icons::Mark::Simulator),
        PanelTool::Android => Icon::new(crate::assets::Lucide::Tablet),
        PanelTool::Phone => Icon::new(crate::icons::Mark::Phone),
        PanelTool::Plugin => Icon::new(crate::icons::Mark::Plugins),
        PanelTool::Design => Icon::new(crate::assets::Lucide::MessageSquare),
        PanelTool::Team => Icon::new(crate::assets::Lucide::SquareKanban),
    }
}

/// A tool's name as the panel shows it; `PanelTool::label` is its stable English one.
pub fn tool_name(tool: PanelTool) -> String {
    match tool {
        PanelTool::Terminal => t!("palette-terminal"),
        PanelTool::Simulator => t!("palette-simulator"),
        PanelTool::Explorer => t!("palette-explorer"),
        PanelTool::SideChat => t!("palette-side-chat"),
        PanelTool::Design => t!("tool-design"),
        PanelTool::Team => t!("tool-team"),
        PanelTool::Browser
        | PanelTool::Android
        | PanelTool::Phone
        | PanelTool::Git
        | PanelTool::Plugin => tool.label().to_string(),
    }
}

/// What a tool is for, in a line: the empty panel's grid says it under the tool's name.
pub fn tool_blurb(tool: PanelTool) -> String {
    match tool {
        PanelTool::Terminal => t!("tool-terminal-note"),
        PanelTool::Browser => t!("tool-browser-note"),
        PanelTool::Simulator => t!("tool-simulator-note"),
        PanelTool::Android => t!("tool-android-note"),
        PanelTool::Phone => t!("tool-phone-note"),
        PanelTool::Explorer => t!("tool-explorer-note"),
        PanelTool::SideChat => t!("tool-side-chat-note"),
        PanelTool::Git => t!("tool-git-note"),
        PanelTool::Plugin => t!("tool-plugin-note"),
        PanelTool::Design => t!("tool-design-note"),
        PanelTool::Team => t!("tool-team-note"),
    }
}

/// Quiet centered message for empty tool states.
pub fn empty(text: impl Into<SharedString>, cx: &App) -> Div {
    v_flex()
        .size_full()
        .items_center()
        .justify_center()
        .px_6()
        .text_size(to_rems(text::LABEL))
        .text_center()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

enum View {
    Git(Entity<git::GitPanel>),
    Explorer(Entity<explorer::ExplorerPanel>),
    Terminal(Entity<terminal::TerminalPanel>),
    Browser(Entity<browser::BrowserPanel>),
    /// The side chat: the editor's AI side bar, on `Scope::Side`.
    SideChat(Entity<crate::ide::ai::AiPane>),
    Simulator(Entity<simulator::SimulatorPanel>),
    Android(Entity<android::AndroidPanel>),
    #[cfg(any(target_os = "macos", windows))]
    Phone(Entity<phone::PhonePanel>),
    /// A plugin's panel: its page in a fenced web view (`plugins::page`).
    Plugin(Entity<crate::plugins::page::PageHost>),
    /// The thread of the board of designs.
    Design(Entity<crate::designs::pane::DesignPane>),
    Team(Entity<team::TeamPanel>),
}

struct Tab {
    id: u64,
    tool: PanelTool,
    view: View,
}

pub const MIN_PANEL: f32 = 320.;
/// A labelled tab's width beside its label (padding, icon, close button), and a label character's
/// rough width: enough to tell whether the labels fit before they're laid out.
const TAB_CHROME: f32 = 58.;
const TAB_CHAR: f32 = 7.4;

pub struct RightPanel {
    workspace: Entity<Workspace>,
    /// The board of designs, whose thread is a tool here while it's on screen.
    pub designs: Option<Entity<crate::designs::DesignsView>>,
    /// A board is on screen.
    boards: bool,
    /// How the panel is where it isn't now: beside a board, or everywhere else.
    elsewhere: Place,
    /// The board's tab, while there's no board on screen.
    design_tab: Option<Tab>,
    pub open: bool,
    /// Width in points (persisted in settings.layout); the root clamps it to the window.
    pub width: f32,
    /// The panel fills the window under the title bar, over the sidebar and the chat (the
    /// header's fill button). Not kept: Trek opens with the panel at its side.
    pub full: bool,
    /// The next open, close or fill was the pointer's, on one of the panel's own buttons: it
    /// slides or grows (`TrekWindow::render`). Everything else (⌘J, a tool opened by an agent or
    /// a link, the sidebar making room) puts it there at once. Taken when the root draws it.
    pub glide: bool,

    tabs: Vec<Tab>,
    active: Option<u64>,
    next_id: u64,
    tabs_menu_open: bool,
    launcher_open: bool,
    /// Where the tab strip is scrolled to, and what it was drawn with: overflowing, cut off at
    /// its start, at its end (see `watch_overflow`).
    tab_scroll: ScrollHandle,
    drawn: std::rc::Rc<std::cell::Cell<(bool, bool, bool)>>,
    /// The tab last scrolled into view.
    scrolled_to: Option<u64>,
    /// When the Simulator tool last opened itself for an agent (`simulator_activity`).
    sim_followed: Option<std::time::Instant>,
    /// When the Browser tool last came forward for an agent (`browser_call`).
    browser_followed: Option<std::time::Instant>,
    /// When the iPhone tool last came forward for an agent (`phone_call`).
    #[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
    phone_followed: Option<std::time::Instant>,
}

/// Beside a board the panel is as it was left there, and elsewhere as it was left elsewhere.
#[derive(Default)]
struct Place {
    open: bool,
    full: bool,
    active: Option<u64>,
}

/// After the Simulator tool opened itself for an agent, how long it leaves the panel be: closed
/// or covered by the user meanwhile, it doesn't keep coming back.
const SIM_FOLLOW_QUIET: std::time::Duration = std::time::Duration::from_secs(300);

impl RightPanel {
    pub fn new(workspace: Entity<Workspace>) -> Self {
        Self {
            workspace,
            designs: None,
            boards: false,
            elsewhere: Place::default(),
            design_tab: None,
            open: false,
            full: false,
            glide: false,

            width: trek_core::settings::DEFAULT_RIGHT_PANEL_WIDTH,
            tabs: vec![],
            active: None,
            next_id: 1,
            launcher_open: false,
            tabs_menu_open: false,
            tab_scroll: ScrollHandle::new(),
            drawn: Default::default(),
            scrolled_to: None,
            sim_followed: None,
            browser_followed: None,
            phone_followed: None,
        }
    }

    /// Set and persist the width (the root clamps what's drawn to the window).
    pub fn set_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.width = width.max(MIN_PANEL);
        let w = self.width;
        self.workspace.update(cx, |ws, cx| {
            ws.settings.layout.right_panel_width = w;
            ws.save_settings(cx);
        });
        cx.notify();
    }

    /// A board of designs came on screen, or went. Its thread is the first tool there, and the
    /// one the panel opens with; the others are there as ever.
    pub fn beside_board(&mut self, there: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.boards == there {
            return;
        }
        let Some(designs) = self.designs.clone() else {
            return;
        };
        self.boards = there;
        let now = Place {
            open: self.open,
            full: self.full,
            active: self.active,
        };
        let to = std::mem::replace(&mut self.elsewhere, now);
        (self.open, self.full, self.active) = (to.open, to.full, to.active);
        (self.launcher_open, self.tabs_menu_open) = (false, false);
        if there {
            self.open = (self.workspace.read(cx).settings.layout).design_panel_open;
            let tab = self.design_tab.take();
            let tab = tab.unwrap_or_else(|| self.board_tab(designs, window, cx));
            let id = tab.id;
            self.tabs.insert(0, tab);
            self.active = self.active.or(Some(id));
        } else if let Some(at) = self.tabs.iter().position(|t| t.tool == PanelTool::Design) {
            self.design_tab = Some(self.tabs.remove(at));
        }
        // The tab that was in front may have been closed meanwhile.
        if !self.tabs.iter().any(|t| Some(t.id) == self.active) {
            self.active = self.tabs.first().map(|t| t.id);
        }
        self.sync_native(cx);
        cx.notify();
    }

    fn board_tab(
        &mut self,
        designs: Entity<crate::designs::DesignsView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Tab {
        let ws = self.workspace.clone();
        let id = self.next_id;
        self.next_id += 1;
        Tab {
            id,
            tool: PanelTool::Design,
            view: View::Design(
                cx.new(|cx| crate::designs::pane::DesignPane::new(designs, ws, window, cx)),
            ),
        }
    }

    /// The tools that can be opened here.
    fn offered(&self, cx: &App) -> Vec<PanelTool> {
        let mut tools = PanelTool::offered();
        let ws = self.workspace.read(cx);
        if ws.current_thread().is_some_and(|t| ws.in_team(&t.id)) {
            tools.insert(0, PanelTool::Team);
        }
        if self.boards {
            tools.insert(0, PanelTool::Design);
        }
        tools
    }

    /// The tool on show and whether it fills the window, while the panel is open. Not a board's
    /// thread: that comes with the board.
    pub fn in_front(&self) -> Option<(PanelTool, bool)> {
        let tab = self.active_tab().filter(|_| self.open)?;
        (tab.tool != PanelTool::Design).then_some((tab.tool, self.full))
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        self.sync_native(cx);
        cx.notify();
    }

    /// Open a tool (reusing an existing tab except for terminals, which stack; the side chat has
    /// tabs of its own).
    pub fn open_tool(&mut self, tool: PanelTool, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.launcher_open = false;
        let reuse = !matches!(tool, PanelTool::Terminal);
        if reuse {
            if let Some(t) = self.tabs.iter().find(|t| t.tool == tool) {
                self.active = Some(t.id);
                self.after_activate(window, cx);
                return;
            }
        }
        if tool == PanelTool::Design {
            // Only a board on screen has one.
            if let Some(designs) = self.designs.clone().filter(|_| self.boards) {
                let tab = self.board_tab(designs, window, cx);
                self.active = Some(tab.id);
                self.tabs.insert(0, tab);
                self.after_activate(window, cx);
            }
            return;
        }
        crate::privacy::count_tool(tool);
        let ws = self.workspace.clone();
        let view = match tool {
            PanelTool::Git => View::Git(cx.new(|cx| git::GitPanel::new(ws, window, cx))),
            PanelTool::Explorer => {
                View::Explorer(cx.new(|cx| explorer::ExplorerPanel::new(ws, cx)))
            }
            PanelTool::Terminal => {
                let (cwd, shell) = (
                    ws.read(cx).current_cwd(),
                    ws.read(cx).settings.terminal.shell.clone(),
                );
                let ws = ws.downgrade();
                View::Terminal(cx.new(|cx| terminal::TerminalPanel::new(ws, cwd, shell, cx)))
            }
            PanelTool::Browser => {
                View::Browser(cx.new(|cx| browser::BrowserPanel::new(ws, window, cx)))
            }
            PanelTool::SideChat => View::SideChat(cx.new(|cx| {
                crate::ide::ai::AiPane::new(ws, crate::workspace::Scope::Side, window, cx)
            })),
            PanelTool::Simulator => {
                View::Simulator(cx.new(|cx| simulator::SimulatorPanel::new(ws, window, cx)))
            }
            PanelTool::Android => {
                View::Android(cx.new(|cx| android::AndroidPanel::new(ws, window, cx)))
            }
            #[cfg(any(target_os = "macos", windows))]
            PanelTool::Phone => View::Phone(cx.new(|cx| phone::PhonePanel::new(ws, window, cx))),
            // Not offered off macOS and Windows.
            #[cfg(not(any(target_os = "macos", windows)))]
            PanelTool::Phone => return,
            PanelTool::Team => View::Team(cx.new(|cx| team::TeamPanel::new(ws, cx))),
            // A plugin's panel names its plugin: `open_plugin_panel`.
            PanelTool::Plugin | PanelTool::Design => return,
        };
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab { id, tool, view });
        self.active = Some(id);
        self.after_activate(window, cx);
    }

    /// Open plugin `plugin`'s panel `panel` in a tab (the one it has, if it's open already).
    pub fn open_plugin_panel(
        &mut self,
        plugin: &str,
        panel: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open = true;
        self.launcher_open = false;
        let there = self.tabs.iter().find(|t| match &t.view {
            View::Plugin(host) => host.read(cx).shows(plugin, panel),
            _ => false,
        });
        if let Some(t) = there {
            self.active = Some(t.id);
            self.after_activate(window, cx);
            return;
        }
        let (ws, plugin, panel) = (
            self.workspace.clone(),
            plugin.to_string(),
            panel.to_string(),
        );
        let host =
            cx.new(|cx| crate::plugins::page::PageHost::panel(ws, plugin, panel, window, cx));
        let id = self.next_id;
        self.next_id += 1;
        self.tabs.push(Tab {
            id,
            tool: PanelTool::Plugin,
            view: View::Plugin(host),
        });
        self.active = Some(id);
        self.after_activate(window, cx);
    }

    /// Open the Browser tool on `url` (a link clicked in a terminal).
    pub fn open_url(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tool(PanelTool::Browser, window, cx);
        if let Some(Tab {
            view: View::Browser(b),
            ..
        }) = self.active_tab()
        {
            b.update(cx, |b, cx| b.open_url(url, window, cx));
        }
    }

    /// Open `page`, a checkout the user said to open, in the Browser: a tab no agent acts in.
    pub fn open_checkout(
        &mut self,
        page: &crate::workspace::shop::Page,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_tool(PanelTool::Browser, window, cx);
        if let Some(Tab {
            view: View::Browser(b),
            ..
        }) = self.active_tab()
        {
            b.update(cx, |b, cx| b.open_checkout(page, window, cx));
        }
    }

    /// Open the Git tool on the changes of the turn ending at `end` (by item id) of `thread`,
    /// `path`'s diff open.
    pub fn show_turn_diff(
        &mut self,
        thread: String,
        end: String,
        path: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_tool(PanelTool::Git, window, cx);
        if let Some(Tab {
            view: View::Git(g), ..
        }) = self.active_tab()
        {
            g.update(cx, |g, cx| {
                g.show_turn(thread, end, path, cx);
                g.focus_diff(window, cx);
            });
        }
    }

    fn after_activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_native(cx);
        match self.active_tab().map(|t| &t.view) {
            Some(View::Terminal(t)) => {
                let handle = t.read(cx).focus_handle();
                handle.focus(window, cx);
            }
            // A side chat is there to be typed in: the keys go to its box at once.
            Some(View::SideChat(s)) => s.update(cx, |p, cx| p.focus(window, cx)),
            _ => {}
        }
        cx.notify();
    }

    /// An agent drove a simulator. With `follow` (the setting on, its thread in view) the
    /// Simulator tool comes to the front to show it, unless it did so lately; an open Simulator
    /// tool hears of it either way (a test run to follow, a device just booted).
    pub fn simulator_activity(
        &mut self,
        activity: simulator::SimActivity,
        follow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let showing = self.open
            && self
                .active_tab()
                .is_some_and(|t| t.tool == PanelTool::Simulator);
        let quiet = self
            .sim_followed
            .is_some_and(|t| t.elapsed() < SIM_FOLLOW_QUIET);
        if follow && !showing && !quiet && !cfg!(windows) {
            self.sim_followed = Some(std::time::Instant::now());
            self.open_tool(PanelTool::Simulator, window, cx);
        }
        if let Some(sim) = self.tabs.iter().find_map(|t| match &t.view {
            View::Simulator(s) => Some(s.clone()),
            _ => None,
        }) {
            sim.update(cx, |s, cx| s.activity(activity, cx));
        }
    }

    /// A Link purchase's fill (`workspace::purchase`), for the Browser that shows the checkout.
    pub fn payment_fill(
        &mut self,
        fill: crate::workspace::purchase::PaymentFill,
        cx: &mut Context<Self>,
    ) {
        let browser = self.tabs.iter().find_map(|t| match &t.view {
            View::Browser(b) => Some(b.clone()),
            _ => None,
        });
        match browser {
            Some(b) => b.update(cx, |b, cx| b.payment_fill(fill, cx)),
            None => {
                let _ = fill
                    .reply
                    .try_send(Err("Open the checkout in Trek's Browser first.".into()));
            }
        }
    }

    /// An agent's browser tool call, for the Browser tool: made if there's none (in front when
    /// the call may `follow`, else behind the tab in front), and brought forward as the
    /// Simulator is (`simulator_activity`).
    pub fn browser_call(
        &mut self,
        call: browser::AgentCall,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A Browser made now puts the keys in its address bar: they go back where they were.
        let focus = window.focused(cx);
        let made = !self.tabs.iter().any(|t| t.tool == PanelTool::Browser);
        let showing = self.open
            && self
                .active_tab()
                .is_some_and(|t| t.tool == PanelTool::Browser);
        let quiet = self
            .browser_followed
            .is_some_and(|t| t.elapsed() < SIM_FOLLOW_QUIET);
        // A screenshot needs the page on screen: a page draws nothing off it.
        let picture = call.method == "browser_screenshot";
        if ((call.follow && !quiet) || picture) && !showing {
            self.browser_followed = Some(std::time::Instant::now());
            self.open_tool(PanelTool::Browser, window, cx);
        }
        let browser = self.tabs.iter().find_map(|t| match &t.view {
            View::Browser(b) => Some(b.clone()),
            _ => None,
        });
        let browser = browser.unwrap_or_else(|| {
            let ws = self.workspace.clone();
            let b = cx.new(|cx| browser::BrowserPanel::new(ws, window, cx));
            let id = self.next_id;
            self.next_id += 1;
            self.tabs.push(Tab {
                id,
                tool: PanelTool::Browser,
                view: View::Browser(b.clone()),
            });
            self.sync_native(cx);
            cx.notify();
            b
        });
        browser.update(cx, |b, cx| {
            if made {
                b.agent_refocus(focus);
            }
            b.agent_call(call, window, cx)
        });
    }

    /// Bring the Browser forward on Trek bot `bot`'s profile: its newest tab, or a new one to
    /// sign in for it.
    pub fn bot_browser(&mut self, bot: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_tool(PanelTool::Browser, window, cx);
        let browser = self.tabs.iter().find_map(|t| match &t.view {
            View::Browser(b) => Some(b.clone()),
            _ => None,
        });
        if let Some(b) = browser {
            b.update(cx, |b, cx| b.show_profile(Some(bot), window, cx));
        }
    }

    /// An agent's iPhone tool call, for the iPhone tool: made if there's none (in front when the
    /// call may `follow`, else behind the tab in front), as the Browser is for its calls.
    pub fn phone_call(
        &mut self,
        call: crate::workspace::phone_use::PhoneCall,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        #[cfg(any(target_os = "macos", windows))]
        {
            let showing = self.open
                && self
                    .active_tab()
                    .is_some_and(|t| t.tool == PanelTool::Phone);
            let quiet = self
                .phone_followed
                .is_some_and(|t| t.elapsed() < SIM_FOLLOW_QUIET);
            if call.follow && !showing && !quiet {
                self.phone_followed = Some(std::time::Instant::now());
                self.open_tool(PanelTool::Phone, window, cx);
            }
            let found = self.tabs.iter().find_map(|t| match &t.view {
                View::Phone(p) => Some(p.clone()),
                _ => None,
            });
            let panel = found.unwrap_or_else(|| {
                let ws = self.workspace.clone();
                let p = cx.new(|cx| phone::PhonePanel::new(ws, window, cx));
                let id = self.next_id;
                self.next_id += 1;
                self.tabs.push(Tab {
                    id,
                    tool: PanelTool::Phone,
                    view: View::Phone(p.clone()),
                });
                self.sync_native(cx);
                cx.notify();
                p
            });
            panel.update(cx, |p, cx| p.agent_call(call, window, cx));
        }
        #[cfg(not(any(target_os = "macos", windows)))]
        {
            let _ = (window, cx);
            call.answer(Err("The iPhone tools run only on macOS and Windows.".into()));
        }
    }

    /// The Browser tool, if it's open (the shots harness's `browser` command).
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    /// The Explorer tool, if it's open (the tests').
    #[cfg(any(test, feature = "test-support"))]
    pub fn explorer(&self) -> Option<Entity<explorer::ExplorerPanel>> {
        self.tabs.iter().find_map(|t| match &t.view {
            View::Explorer(e) => Some(e.clone()),
            _ => None,
        })
    }

    pub fn browser(&self) -> Option<Entity<browser::BrowserPanel>> {
        self.tabs.iter().find_map(|t| match &t.view {
            View::Browser(b) => Some(b.clone()),
            _ => None,
        })
    }

    /// The iPhone tool, if it's open (the shots harness's `phone`, and the tests').
    #[cfg(all(
        any(target_os = "macos", windows),
        any(feature = "shots", feature = "test-support")
    ))]
    pub fn phone(&self) -> Option<Entity<phone::PhonePanel>> {
        self.tabs.iter().find_map(|t| match &t.view {
            View::Phone(p) => Some(p.clone()),
            _ => None,
        })
    }

    /// The Terminal tab in front, while the panel is open (the shots harness's `terminal`).
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn shown_terminal(&self) -> Option<Entity<terminal::TerminalPanel>> {
        match self.active_tab().map(|t| &t.view) {
            Some(View::Terminal(t)) if self.open => Some(t.clone()),
            _ => None,
        }
    }

    /// The tab in front, by its id.
    #[cfg(any(test, feature = "test-support"))]
    pub fn active_id(&self) -> Option<u64> {
        self.active
    }

    fn active_tab(&self) -> Option<&Tab> {
        self.active
            .and_then(|id| self.tabs.iter().find(|t| t.id == id))
    }

    /// What the Git tool's commit message box holds, while it's the tab on show.
    #[cfg(any(test, feature = "test-support"))]
    pub fn git_message(&self, cx: &App) -> Option<String> {
        match self.active_tab().map(|t| &t.view) {
            Some(View::Git(g)) => Some(g.read(cx).message_text(cx)),
            _ => None,
        }
    }

    /// The turn the Git tool shows (its files) and the file selected, while it's the tab on show.
    #[cfg(any(test, feature = "test-support"))]
    pub fn git_turn(&self, cx: &App) -> Option<(Vec<String>, Option<String>)> {
        match self.active_tab().map(|t| &t.view) {
            Some(View::Git(g)) => g.read(cx).turn_shown(),
            _ => None,
        }
    }

    /// The Git tool's lines by kind of file (`LineBreakdown::describe`), while it's the tab on show.
    #[cfg(any(test, feature = "test-support"))]
    pub fn git_lines(&self, cx: &App) -> Option<Vec<String>> {
        match self.active_tab().map(|t| &t.view) {
            Some(View::Git(g)) => Some(g.read(cx).line_breakdown().describe()),
            _ => None,
        }
    }

    /// The Git tool, while it's the tab on show.
    #[cfg(any(test, feature = "test-support"))]
    pub fn git_panel(&self) -> Option<Entity<git::GitPanel>> {
        match self.active_tab().map(|t| &t.view) {
            Some(View::Git(g)) => Some(g.clone()),
            _ => None,
        }
    }

    /// The Git tool's diff scroll offset, while it's the tab on show.
    #[cfg(any(test, feature = "test-support"))]
    pub fn git_diff_offset(&self, cx: &App) -> Option<Point<Pixels>> {
        match self.active_tab().map(|t| &t.view) {
            Some(View::Git(g)) => Some(g.read(cx).diff_offset()),
            _ => None,
        }
    }

    /// Close the Browser tool's tab, as its close button does (the shots harness's `browser
    /// reopen`).
    #[cfg(feature = "shots")]
    pub fn close_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self
            .tabs
            .iter()
            .find(|t| t.tool == PanelTool::Browser)
            .map(|t| t.id)
        {
            self.close(id, window, cx);
        }
    }

    fn close(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        match self.tabs.iter().find(|t| t.id == id).map(|t| &t.view) {
            Some(View::Browser(b)) => b.update(cx, |b, cx| {
                b.set_visible(false, cx);
                b.set_shown(false, cx);
            }),
            Some(View::Simulator(s)) => s.update(cx, |s, cx| s.release(window, cx)),
            Some(View::Android(a)) => a.update(cx, |a, cx| a.release(window, cx)),
            #[cfg(any(target_os = "macos", windows))]
            Some(View::Phone(p)) => p.update(cx, |p, cx| p.release(window, cx)),
            _ => {}
        }
        // The keys were in the tab going (its shell), or nothing took them from it: once its view
        // goes they'd be with nothing, so they go back to the composer unless the tab in front
        // after it takes them.
        let before = window.focused(cx);
        let had_keys = self.open
            && self.active == Some(id)
            && match self.tabs.iter().find(|t| t.id == id).map(|t| &t.view) {
                Some(View::Terminal(t)) => t.read(cx).focus_handle().is_focused(window),
                _ => before.is_some(),
            };
        let ix = self.tabs.iter().position(|t| t.id == id);
        self.tabs.retain(|t| t.id != id);
        if self.active == Some(id) {
            self.active = ix
                .and_then(|i| self.tabs.get(i.saturating_sub(1)).or(self.tabs.first()))
                .map(|t| t.id);
        }
        self.after_activate(window, cx);
        if had_keys && window.focused(cx) == before {
            self.workspace.update(cx, |_, cx| {
                cx.emit(crate::workspace::WorkspaceEvent::FocusComposer)
            });
        }
    }

    /// Native web views draw above GPUI, so only the visible Browser tab may show.
    /// The Simulator only mirrors (and polls the device) while its tab is on screen.
    pub fn sync_native(&mut self, cx: &mut Context<Self>) {
        let active = self.active;
        // Editor mode, Settings and Onboarding don't draw this panel (`root.rs` leaves it out), so
        // its views must not float over them.
        let open = {
            let ws = self.workspace.read(cx);
            self.open
                && !ws.ide()
                && !matches!(
                    ws.route,
                    crate::workspace::Route::Settings(_) | crate::workspace::Route::Onboarding
                )
        };
        if self.boards {
            let chat =
                open && (self.active_tab()).is_some_and(|t| matches!(t.view, View::Design(_)));
            // The message box is the panel's now, or the board's: never both.
            if let Some(designs) = &self.designs {
                designs.update(cx, |d, cx| d.set_chat_open(chat, cx));
            }
            let now = self.open;
            if self.workspace.read(cx).settings.layout.design_panel_open != now {
                self.workspace.update(cx, |ws, cx| {
                    ws.settings.layout.design_panel_open = now;
                    ws.save_settings(cx);
                });
            }
        }
        let menu_open =
            self.launcher_open || self.tabs_menu_open || self.workspace.read(cx).overlay_open;
        for t in &self.tabs {
            match &t.view {
                View::Browser(b) => {
                    // Hidden while the launcher menu is open, or it would cover the menu.
                    let show = open && active == Some(t.id) && !menu_open;
                    // Whether it's the tool in front of the open panel, Settings or a menu over
                    // it or not: kept, so the next launch opens it.
                    let shown = match self.boards {
                        // A board has its own say in that.
                        true => self.elsewhere.open && self.elsewhere.active == Some(t.id),
                        false => self.open && active == Some(t.id),
                    };
                    b.update(cx, |b, cx| {
                        b.set_visible(show, cx);
                        b.set_shown(shown, cx);
                    });
                }
                View::Simulator(s) => {
                    let show = open && active == Some(t.id);
                    s.update(cx, |s, cx| s.set_visible(show, cx));
                }
                View::Android(a) => {
                    let show = open && active == Some(t.id);
                    a.update(cx, |a, cx| a.set_visible(show, cx));
                }
                // A web view: hidden under a menu, as the Browser's is.
                View::Plugin(host) => {
                    let show = open && active == Some(t.id) && !menu_open;
                    host.update(cx, |h, cx| h.set_active(show, cx));
                }
                View::Design(pane) => {
                    let show = open && active == Some(t.id);
                    pane.update(cx, |p, cx| p.set_shown(show, cx));
                }
                #[cfg(any(target_os = "macos", windows))]
                View::Phone(p) => {
                    let show = open && active == Some(t.id);
                    p.update(cx, |p, cx| p.set_visible(show, cx));
                }
                _ => {}
            }
        }
    }

    /// The + menu's rows: a tool per row.
    fn launcher_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        self.offered(cx)
            .into_iter()
            .map(|tool| {
                h_flex()
                    .id(SharedString::from(format!("launch-{}", tool.label())))
                    .gap(px(12.))
                    .px(px(12.))
                    .h(px(34.))
                    .rounded(px(fluent::control(radius::BUTTON)))
                    .cursor_pointer()
                    .text_size(to_rems(text::LABEL))
                    .hover(|s| s.bg(theme.foreground.opacity(0.08)))
                    .child(tool_icon(tool).small().text_color(theme.muted_foreground))
                    .child(tool_name(tool))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_tool(tool, window, cx)),
                    )
                    .into_any_element()
            })
            .collect()
    }

    /// The empty panel: the tools in a compact grid, each with what it's for. One column when
    /// the panel is too narrow for two.
    fn tool_grid(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let cols = if self.width >= 420. { 2 } else { 1 };
        let tiles = self.offered(cx).into_iter().map(|tool| {
            h_flex()
                .id(SharedString::from(format!("tool-tile-{}", tool.label())))
                .test_support()
                .min_w_0()
                .items_start()
                .gap(px(8.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(fluent::control(radius::BUTTON)))
                .cursor_pointer()
                .hover(|s| s.bg(theme.foreground.opacity(0.06)))
                .child(
                    div()
                        .flex_none()
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(fluent::control(radius::BUTTON)))
                        .bg(theme.foreground.opacity(0.06))
                        .child(tool_icon(tool).small().text_color(theme.muted_foreground)),
                )
                .child(
                    v_flex()
                        .min_w_0()
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(to_rems(text::LABEL))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.foreground)
                                .child(tool_name(tool)),
                        )
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(tool_blurb(tool)),
                        ),
                )
                .on_click(cx.listener(move |this, _, window, cx| this.open_tool(tool, window, cx)))
        });
        v_flex()
            .id("tool-grid")
            .test_support()
            .size_full()
            .items_center()
            .justify_center()
            .px_4()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(if cols == 2 { 520. } else { 300. }))
                    .gap(px(8.))
                    .child(
                        div()
                            .px(px(12.))
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(t!("tools-open")),
                    )
                    .child(div().grid().grid_cols(cols).gap(px(4.)).children(tiles)),
            )
            .into_any_element()
    }
}

impl Render for RightPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("RightPanel");
        let theme = cx.theme().clone();
        let active = self.active;
        // Labels while they fit; past that the tabs not in front show just their icon (named on
        // hover), and if even those don't fit the strip scrolls, fades at a cut edge and lists
        // every tab in a menu. No tab is ever cut to a sliver.
        let room = match self.tab_scroll.bounds().size.width {
            w if w > px(0.) => f32::from(w),
            _ => self.width - 140.,
        };
        let labelled: f32 = self
            .tabs
            .iter()
            .map(|t| TAB_CHROME + TAB_CHAR * tool_name(t.tool).chars().count() as f32 + 4.)
            .sum();
        let compact = labelled > room;
        if active != self.scrolled_to {
            self.scrolled_to = active;
            if let Some(ix) = self.tabs.iter().position(|t| Some(t.id) == active) {
                self.tab_scroll.scroll_to_item(ix);
            }
        }
        let (over, cut_start, cut_end) = tab_overflow(&self.tab_scroll);
        self.drawn.set((over, cut_start, cut_end));
        let tabs = h_flex()
            .id("panel-tabs")
            .test_support()
            .size_full()
            .gap_1()
            .overflow_x_scroll()
            .track_scroll(&self.tab_scroll)
            .children(self.tabs.iter().map(|t| {
                let id = t.id;
                let is_active = Some(id) == active;
                let icon_only = compact && !is_active;
                let label: SharedString = match &t.view {
                    View::Plugin(host) => host.read(cx).title().into(),
                    _ => tool_name(t.tool).into(),
                };
                crate::ui::tab(h_flex().id(("panel-tab", id as usize)), is_active, cx)
                    .test_support()
                    .group("panel-tab")
                    .pl(px(8.))
                    .pr(px(if icon_only { 8. } else { 4. }))
                    .gap(px(6.))
                    .when(icon_only, {
                        let label = label.clone();
                        move |el| el.tip(label.clone())
                    })
                    .child(tool_icon(t.tool).xsmall())
                    .when(!icon_only, |el| el.child(label))
                    .when(!icon_only, |el| {
                        el.child(
                            div()
                                .id(("panel-tab-close", id as usize))
                                .test_support()
                                .size(px(18.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(radius::TAG))
                                .when(!is_active, |el| {
                                    el.invisible().group_hover("panel-tab", |s| s.visible())
                                })
                                .hover(|s| s.bg(theme.foreground.opacity(0.1)))
                                .child(Icon::new(IconName::Close).xsmall())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close(id, window, cx);
                                })),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.active = Some(id);
                        this.after_activate(window, cx);
                    }))
            }));
        let bg = crate::ui::panel_bg(self.workspace.read(cx).glass(), cx);
        let fade = |id: &'static str, left: bool| {
            let (from, to) = if left {
                (bg, bg.opacity(0.))
            } else {
                (bg.opacity(0.), bg)
            };
            div()
                .id(id)
                .test_support()
                .absolute()
                .top_0()
                .bottom_0()
                .w(px(24.))
                .when(left, |el| el.left_0())
                .when(!left, |el| el.right_0())
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(from, 0.),
                    linear_color_stop(to, 1.),
                ))
        };
        let tabs = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(px(28.))
            .child(tabs)
            .when(cut_start, |el| {
                el.child(fade("panel-tabs-fade-start", true))
            })
            .when(cut_end, |el| el.child(fade("panel-tabs-fade-end", false)))
            .child(watch_overflow(
                self.tab_scroll.clone(),
                self.drawn.clone(),
                self.tabs.iter().position(|t| Some(t.id) == active),
            ));
        // On Windows the panel's own controls lead its header: at its right end they'd stack under
        // the window's minimize, maximize and close, and read as more of them.
        let anchor = if crate::fluent::WINDOWS {
            Anchor::TopLeft
        } else {
            Anchor::TopRight
        };
        let all_tabs = over.then(|| {
            let items: Vec<(u64, PanelTool, bool)> = self
                .tabs
                .iter()
                .map(|t| (t.id, t.tool, Some(t.id) == active))
                .collect();
            let panel = cx.entity().downgrade();
            let tabs_panel = panel.clone();
            ui::icon_button(
                "panel-tabs-all",
                IconName::ChevronDown,
                t!("tools-all-tabs"),
            )
            .dropdown_menu_with_anchor(anchor, move |mut menu, _, _| {
                menu = menu.min_w(px(180.));
                for (id, tool, on) in &items {
                    let (panel, id) = (panel.clone(), *id);
                    menu = menu.item(
                        PopupMenuItem::new(tool_name(*tool))
                            .icon(tool_icon(*tool))
                            .checked(*on)
                            .on_click(move |_, window, cx| {
                                let _ = panel.update(cx, |p, cx| {
                                    p.active = Some(id);
                                    p.after_activate(window, cx);
                                });
                            }),
                    );
                }
                menu
            })
            .on_open_change(move |open, _, cx| {
                let _ = tabs_panel.update(cx, |p, cx| {
                    p.tabs_menu_open = *open;
                    p.sync_native(cx);
                });
            })
        });

        let launcher_open = self.launcher_open;
        let entity = cx.entity();
        let launcher = Popover::new("panel-launcher")
            .anchor(anchor)
            .appearance(false)
            .open(launcher_open)
            .on_open_change(cx.listener(|this, open: &bool, _, cx| {
                this.launcher_open = *open;
                this.sync_native(cx);
                cx.notify();
            }))
            .trigger(ui::icon_button(
                "panel-add",
                IconName::Plus,
                t!("tools-open"),
            ))
            .content(move |_, _, cx| {
                let rows = entity.update(cx, |p, cx| p.launcher_rows(cx));
                ui::menu_surface(cx).w(px(220.)).children(rows)
            });

        // One button, two sizes: at the side, as wide as it was dragged, or the whole window.
        let wide = {
            let full = self.full;
            ui::icon_button(
                "panel-fill",
                if full {
                    IconName::Minimize
                } else {
                    IconName::Maximize
                },
                if full {
                    t!("tools-to-side")
                } else {
                    t!("tools-fill-window")
                },
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.full = !full;
                this.glide = true;

                this.sync_native(cx);
                cx.notify();
            }))
        };
        // Beside a board it's in line with the window's title.
        let at_top = self.boards && !self.full && !crate::fluent::WINDOWS;
        let row = h_flex()
            .h(px(if at_top {
                crate::chrome::TITLE_BAR_HEIGHT_PX
            } else {
                44.
            }))
            .px_2()
            .gap_1()
            .border_b_1()
            .border_color(theme.border);
        let header = if crate::fluent::WINDOWS {
            // No close here: the title bar's tools button, right above it, does that.
            row.child(launcher)
                .child(wide)
                .child(tabs)
                .children(all_tabs)
        } else {
            row.child(tabs)
                .children(all_tabs)
                .child(launcher)
                .child(wide)
                .child(
                    ui::icon_button("panel-close", IconName::PanelRightClose, t!("tools-hide"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.glide = true;
                            this.toggle(cx)
                        })),
                )
        };

        let body = match self.active_tab() {
            Some(t) => match &t.view {
                View::Git(v) => v.clone().into_any_element(),
                View::Explorer(v) => v.clone().into_any_element(),
                View::Terminal(v) => v.clone().into_any_element(),
                View::Browser(v) => v.clone().into_any_element(),
                View::SideChat(v) => v.clone().into_any_element(),
                View::Simulator(v) => v.clone().into_any_element(),
                View::Android(v) => v.clone().into_any_element(),
                #[cfg(any(target_os = "macos", windows))]
                View::Phone(v) => v.clone().into_any_element(),
                View::Plugin(v) => v.clone().into_any_element(),
                View::Design(v) => v.clone().into_any_element(),
                View::Team(v) => v.clone().into_any_element(),
            },
            None => self.tool_grid(cx),
        };

        v_flex()
            .size_full()
            .child(header)
            .child(div().flex_1().min_h_0().child(body))
    }
}

/// Whether the tool tabs overflow their strip, and whether some are cut off at its start and end.
fn tab_overflow(scroll: &ScrollHandle) -> (bool, bool, bool) {
    let max = scroll.max_offset().x;
    let at = -scroll.offset().x;
    let over = max > px(0.5);
    (over, over && at > px(0.5), over && at < max - px(0.5))
}

/// Draws the panel again when its tab strip, once laid out, isn't what it was drawn as (tabs came
/// to overflow it, or it scrolled to an edge), so the fades and the menu keep up; and scrolls the
/// tab in front into view once it has been laid out (the panel is a cached view: no other frame
/// would get to it).
fn watch_overflow(
    scroll: ScrollHandle,
    drawn: std::rc::Rc<std::cell::Cell<(bool, bool, bool)>>,
    front: Option<usize>,
) -> impl IntoElement {
    canvas(
        move |_, window, _| {
            let view = scroll.bounds();
            let hidden = front
                .and_then(|ix| scroll.bounds_for_item(ix))
                .is_some_and(|b| {
                    let at = scroll.offset().x;
                    b.left() + at < view.left() - px(0.5) || b.right() + at > view.right() + px(0.5)
                });
            if hidden {
                scroll.scroll_to_item(front.unwrap_or_default());
            }
            if hidden || tab_overflow(&scroll) != drawn.get() {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}
