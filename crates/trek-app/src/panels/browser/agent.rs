//! Browser use: agents drive the Browser tool's own page, which the user watches. Their
//! `trek-mcp browser` tools reach Trek over its local channel; the workspace hands each call to
//! the main window's Browser (`RightPanel::browser_call`), which runs them here one at a time.
//!
//! Each call runs the page side (`agent.js`) in a script world of Trek's own (`isolated.rs`: the
//! page can't stand in for it, or change what it sees of the page) and waits for
//! what it set going (a load, a new tab). An element the agent acts on is outlined in the page
//! for a moment, and a strip over the page says an agent is at work, with Stop: the user takes
//! the browser back, and that turn's calls fail saying so (its next turn may use it again).
//! What needs the user's approval (`agent_core::ask_for`) goes to the thread's approval card
//! first (`Workspace::browser_ask`).

use super::BrowserPanel;
use super::agent_core::{self as core, Wait};
use super::frames::{self, Frame};
use super::isolated::{self, Untrusted};
use crate::assets::Lucide;
use crate::ipc::Reply;
use crate::scale::{text, to_rems};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::*;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};
use trek_agents::Decision;
use trek_core::HandHolding;
use trek_i18n::{said, t};

/// What a call gets once the user has taken the browser back.
pub const TOOK_OVER: &str = "The user took over the browser: stop using it and wait for them. (They can hand it back, or carry on with you in their next message.)";

/// What a call for a tab in another browser profile gets.
const OTHER_PROFILE: &str = "That tab is in another browser profile (the user's, or another bot's): browser_tabs lists this thread's.";

/// What a script or a screenshot gets when the page came to hold what Trek fills in while it waited.
const NOW_FILLED: &str = "The page in front changed while waiting and holds something Trek filled in for the user now, so nothing was done. Call this again, and Trek asks the user.";

/// How long the strip stays after an agent's last call.
const STRIP_LINGER: Duration = Duration::from_secs(12);
/// How long a page gets to load after `browser_open` (and after an action that starts a load).
const LOAD_WAIT: Duration = Duration::from_secs(20);
/// How long a script in the page gets to answer.
const EVAL_WAIT: Duration = Duration::from_secs(10);
/// How long the user has to answer an approval.
const ASK_WAIT: Duration = Duration::from_secs(15 * 60);
/// How long after an agent's last call a page's passkey request still counts as the agent's.
const PASSKEY_AFTER: Duration = Duration::from_secs(30);
/// The longest side of a screenshot of the view, and the size a full page is fitted into.
const SHOT_SIDE: u32 = 1568;
const FULL_WIDTH: u32 = 1280;
const FULL_HEIGHT: u32 = 8000;
/// How many screens a full-page screenshot takes at most.
const FULL_SCREENS: u32 = 12;

/// One tool call from an agent's session, for the Browser to run. It always gets an answer: one
/// dropped unanswered (no main window, the Browser closed mid-call) says so.
pub struct AgentCall {
    pub thread: String,
    /// The thread's title, for the strip.
    pub title: String,
    pub method: String,
    pub params: Value,
    /// The thread's access level: what needs asking.
    pub access: HandHolding,
    /// When the thread's current turn started: the user takes the browser back from a turn.
    pub turn: Option<Instant>,
    /// The Browser may come forward to show it (the setting is on and the thread is in view).
    pub follow: bool,
    /// The browser profile it works in: the Trek bot whose thread it is (its own sign-ins),
    /// none for any other thread (the user's).
    pub profile: Option<String>,
    /// It's a bot's that holds what's the owner's beside what others wrote
    /// (`BotOfThread::asks_all`): what it tells a site is asked about each time.
    pub held: bool,
    reply: Option<async_channel::Sender<Reply>>,
}

/// A call on its way to the main window's Browser, which takes it out (`WorkspaceEvent`s go to
/// every window).
pub type AgentCallSlot = Rc<RefCell<Option<AgentCall>>>;

impl AgentCall {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        thread: String,
        title: String,
        method: String,
        params: Value,
        access: HandHolding,
        turn: Option<Instant>,
        follow: bool,
        reply: async_channel::Sender<Reply>,
    ) -> Self {
        Self {
            thread,
            title,
            method,
            params,
            access,
            turn,
            follow,
            profile: None,
            held: false,
            reply: Some(reply),
        }
    }

    /// Nobody waits for its answer any more: the one who asked has gone on (its wait ended for
    /// a message of the user's).
    fn unheard(&self) -> bool {
        self.reply.as_ref().is_none_or(|tx| tx.is_closed())
    }

    pub fn answer(mut self, result: Result<Value, String>) {
        if let Some(tx) = self.reply.take() {
            let _ = tx.try_send(Reply::Done(result));
        }
    }
}

impl Drop for AgentCall {
    fn drop(&mut self) {
        if let Some(tx) = self.reply.take() {
            let _ = tx.try_send(Reply::Done(Err(
                "Trek's Browser didn't get to this call (its window or the Browser tool closed). Try again.".into(),
            )));
        }
    }
}

/// What the strip shows: who's at it and what they did last.
struct Activity {
    /// The thread whose agent it is.
    thread: String,
    title: String,
    action: String,
    at: Instant,
}

/// The Browser's side of browser use.
#[derive(Default)]
pub(super) struct Driver {
    queue: VecDeque<AgentCall>,
    running: bool,
    last: Option<Activity>,
    /// Threads the user took the browser back from, with the turn each was in then.
    taken: HashMap<String, Option<Instant>>,
    /// Each thread's latest turn that used the browser (Stop takes it back from them).
    turns: HashMap<String, Option<Instant>>,
    /// Bumped by Stop: a call under way checks it between steps.
    stops: u64,
    /// What each thread's user allowed for the rest of the run ("Allow for this session"): a kind
    /// of action, on one site (`core::Ask::site`).
    allowed: HashSet<(String, core::Sensitive, String)>,
    shots: u64,
    evals: u64,
    linger: Option<Task<()>>,
    /// What had the keys before the Browser was made for an agent: a new Browser puts them in
    /// its address bar, and the user may be typing elsewhere.
    refocus: Option<FocusHandle>,
    /// Page dialogs Trek answered during the call under way (`dismissed`), for its answer.
    dialogs: Vec<String>,
    /// Form submissions to another site the navigation policy refused during a call (`Msg::SubmitBlocked`).
    pub(super) blocked: Vec<String>,
}

impl Driver {
    /// Whether an agent's call is under way.
    pub(super) fn acting(&self) -> bool {
        self.running
    }

    /// The page put up a dialog while an agent acted, and Trek answered it (`what`: how).
    pub(super) fn dismissed(&mut self, what: String) {
        self.dialogs.push(what);
    }

    /// Why `call` can't run now: the user has the browser, for the turn it's from.
    fn refused(&mut self, call: &AgentCall) -> Option<String> {
        match self.taken.get(&call.thread) {
            Some(turn) if *turn == call.turn => Some(TOOK_OVER.into()),
            // A new turn: the user carried on with the agent, which may use it again.
            Some(_) => {
                self.taken.remove(&call.thread);
                None
            }
            None => None,
        }
    }

    pub(super) fn taken_over(&self) -> bool {
        !self.taken.is_empty()
    }

    /// The thread whose agent a passkey request arriving now is put down to: the last one to
    /// use the Browser, while a call of its is under way, its turn is still running (`running`:
    /// a page can wait as long as it likes before it asks), or its last call ended a moment ago
    /// (a page asks for its passkey a beat after the click that led to it: it fetches a
    /// challenge first). Its approval card asks. Otherwise the user is driving, and the bar
    /// asks them.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub(super) fn passkey_thread(&self, running: impl Fn(&str) -> bool) -> Option<String> {
        let busy = self.running || !self.queue.is_empty();
        self.last
            .as_ref()
            .filter(|a| busy || a.at.elapsed() < PASSKEY_AFTER || running(&a.thread))
            .filter(|a| !self.taken.contains_key(&a.thread))
            .map(|a| a.thread.clone())
    }
}

impl BrowserPanel {
    /// The Browser was just made for an agent, taking the keys from `focus`: they go back once
    /// its first tab is up.
    pub fn agent_refocus(&mut self, focus: Option<FocusHandle>) {
        self.agent.refocus = focus;
    }

    /// An agent's tool call: run after those before it.
    pub fn agent_call(&mut self, call: AgentCall, window: &mut Window, cx: &mut Context<Self>) {
        // A site's page is the person's alone (`site`). The tools look in the tool panel only, so
        // none gets here; this holds if one ever does.
        if self.site.is_some() {
            call.answer(Err("That page is the user's own.".into()));
            return;
        }
        if let Some(why) = self.agent.refused(&call) {
            call.answer(Err(why));
            return;
        }
        self.agent.turns.insert(call.thread.clone(), call.turn);
        self.agent.last = Some(Activity {
            thread: call.thread.clone(),
            title: call.title.clone(),
            action: starting(&call.method),
            at: Instant::now(),
        });
        self.agent.queue.push_back(call);
        cx.notify();
        if self.agent.running {
            return;
        }
        self.agent.running = true;
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let next = this.update(cx, |p, _| {
                    p.agent.dialogs.clear();
                    let next = p.agent.queue.pop_front();
                    if next.is_none() {
                        p.agent.running = false;
                    }
                    next.map(|c| (c, p.agent.stops))
                });
                let Ok(Some((call, stops))) = next else { break };
                let mut result = Run {
                    this: this.clone(),
                    cx,
                    call: &call,
                    stops,
                    submit_ok: false,
                    paid: None,
                    asked: false,
                    refound: vec![],
                    ends_unheard: call.method == "browser_wait",
                    frame: None,
                    aimed: None,
                    limit: None,
                    silent: None,
                    ran_in: None,
                }
                .go()
                .await;
                // A password Trek filled in for the user never goes back to an agent, whatever
                // tool or page brought it (a field the page turned to text, a script's answer).
                let _ = this.update(cx, |p, _| p.redact_filled(&mut result));
                let done = match &result {
                    Ok(v) => v["text"]
                        .as_str()
                        .map(first_line)
                        .unwrap_or("Done")
                        .to_string(),
                    Err(e) => first_line(e).to_string(),
                };
                call.answer(result);
                if this.update(cx, |p, cx| p.agent_done(done, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// A call ended with `what`: the strip says so, and goes a while after the last.
    fn agent_done(&mut self, what: String, cx: &mut Context<Self>) {
        if let Some(a) = self.agent.last.as_mut() {
            a.action = what;
            a.at = Instant::now();
        }
        self.agent.linger = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STRIP_LINGER).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        }));
        cx.notify();
    }

    /// The user takes the browser back: the call under way stops at its next step, those
    /// waiting fail, and the turns that used it get no more.
    fn agent_stop(&mut self, cx: &mut Context<Self>) {
        self.agent.stops += 1;
        let turns: Vec<_> = self.agent.turns.drain().collect();
        self.agent.taken.extend(turns);
        for call in self.agent.queue.drain(..) {
            call.answer(Err(TOOK_OVER.into()));
        }
        self.agent.last = None;
        cx.notify();
    }

    /// The user hands the browser back to the agents they took it from.
    fn agent_hand_back(&mut self, cx: &mut Context<Self>) {
        self.agent.taken.clear();
        cx.notify();
    }

    /// The strip over the page while an agent uses the browser (or the user took it back).
    pub(super) fn agent_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let accent = crate::palette::accent(cx);
        let row = |id: &'static str| {
            h_flex()
                .id(id)
                .h(px(32.))
                .px(px(12.))
                .gap(px(8.))
                .text_size(to_rems(text::META))
                .border_b_1()
                .border_color(theme.border)
        };
        let busy = self.agent.running || !self.agent.queue.is_empty();
        if let Some(a) = self
            .agent
            .last
            .as_ref()
            .filter(|a| busy || a.at.elapsed() < STRIP_LINGER)
        {
            return Some(
                row("browser-agent-strip")
                    .bg(accent.opacity(0.1))
                    .child(Icon::new(Lucide::Sparkles).xsmall().text_color(accent))
                    .child(
                        div()
                            .flex_shrink_0()
                            .font_weight(FontWeight::MEDIUM)
                            .child(if busy {
                                t!("browser-agent-using")
                            } else {
                                t!("browser-agent-used")
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(theme.muted_foreground)
                            .child(format!("{} · {}", a.title, a.action)),
                    )
                    .child(
                        Button::new("browser-agent-stop")
                            .xsmall()
                            .outline()
                            .icon(Lucide::Hand)
                            .label(t!("composer-stop"))
                            .tooltip(t!("browser-agent-stop-tip"))
                            .on_click(cx.listener(|this, _, _, cx| this.agent_stop(cx))),
                    )
                    .into_any_element(),
            );
        }
        self.agent.taken_over().then(|| {
            row("browser-agent-taken")
                .bg(theme.foreground.opacity(0.04))
                .child(
                    Icon::new(Lucide::Hand)
                        .xsmall()
                        .text_color(theme.muted_foreground),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(theme.muted_foreground)
                        .child(t!("browser-agent-taken")),
                )
                .child(
                    Button::new("browser-agent-hand-back")
                        .xsmall()
                        .ghost()
                        .label(t!("browser-agent-hand-back"))
                        .on_click(cx.listener(|this, _, _, cx| this.agent_hand_back(cx))),
                )
                .into_any_element()
        })
    }

    /// Bring profile `profile`'s newest tab to the front, or open one on the start page (a Trek
    /// bot's, for the user to sign in for it or watch it).
    pub fn show_profile(
        &mut self,
        profile: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.newest_in_profile(&profile) {
            Some(id) => self.show_tab(id, window, cx),
            None => {
                self.new_tab_in(super::START_URL, profile, window, cx);
            }
        }
        cx.notify();
    }

    /// Tab `id`'s browser profile (a Trek bot's id, or none for the user's), open or waiting;
    /// none when there's no such tab.
    pub(super) fn profile_of(&self, id: u64) -> Option<Option<String>> {
        self.tabs
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.profile.clone())
            .or_else(|| {
                self.waiting
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.kept.profile.clone())
            })
    }

    /// The tab of profile `want` the user or an agent looked at last: an open one, else one
    /// waiting for its page.
    pub(super) fn newest_in_profile(&self, want: &Option<String>) -> Option<u64> {
        self.tabs
            .iter()
            .filter(|t| t.profile == *want && !self.checkouts.holds(t.id))
            .max_by_key(|t| t.seen)
            .map(|t| t.id)
            .or_else(|| {
                self.waiting
                    .iter()
                    .find(|w| w.kept.profile == *want)
                    .map(|w| w.id)
            })
    }

    /// The tab in front and the document in it.
    fn shown_now(&self) -> Shown {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let document = self.document_of(self.active).filter(|born| *born != 0);
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let document = None;
        Shown {
            tab: self.active,
            document,
        }
    }

    /// Every tab in the strip's order, as `browser_tabs` lists them: a suspended or kept tab
    /// waiting for its page with its kept address and title (`browser_switch` loads it).
    fn agent_tab_list(&self) -> Vec<(u64, String, String, bool)> {
        self.strip_ids()
            .into_iter()
            // A checkout the user opened isn't an agent's to see: its address has a key in it.
            .filter(|id| !self.checkouts.holds(*id))
            .filter_map(|id| match self.tabs.iter().find(|t| t.id == id) {
                Some(t) => {
                    let (url, title) = self.for_agent(t.page.address(), t.page.label().into());
                    Some((t.id, title, url, t.page.loading))
                }
                None => self.waiting.iter().find(|w| w.id == id).map(|w| {
                    let title = match w.kept.title.trim() {
                        "" => w.kept.url.clone(),
                        title => title.to_string(),
                    };
                    let (url, title) = self.for_agent(w.kept.url.clone(), title);
                    (w.id, title, url, false)
                }),
            })
            .collect()
    }

    /// The tab in front's page, as an agent reads it.
    fn agent_page(&self) -> Option<PageNow> {
        let tab = self.active_tab()?;
        let url = match tab.page.failed {
            Some(_) => Self::bar_address(tab),
            None => tab.page.url.clone(),
        };
        let (url, title) = self.for_agent(url, tab.page.label().into());
        Some(PageNow {
            tab: tab.id,
            url,
            title,
            loading: tab.page.loading,
            failed: tab.page.failed.is_some(),
            ready: tab.page.ready,
        })
    }
}

/// "Clicking…" for the strip while a call of `method` runs.
fn starting(method: &str) -> String {
    match method {
        "browser_open" => t!("browser-agent-opening"),
        "browser_snapshot" | "browser_text" => t!("browser-agent-reading"),
        "browser_click" => t!("browser-agent-clicking"),
        "browser_type" => t!("browser-agent-typing"),
        trek_ipc::browser::FILL_SECRET => t!("browser-agent-signing-in"),
        "browser_press" => t!("browser-agent-pressing"),
        "browser_select" => t!("browser-agent-choosing"),
        "browser_hover" => t!("browser-agent-pointing"),
        "browser_scroll" => t!("browser-agent-scrolling"),
        "browser_wait" => t!("browser-agent-waiting-page"),
        "browser_screenshot" => t!("browser-agent-screenshot"),
        "browser_eval" => t!("browser-agent-script"),
        "browser_back" | "browser_forward" | "browser_reload" => t!("browser-agent-history"),
        _ => t!("browser-agent-tabs"),
    }
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or_default()
}

/// The tab in front, as last reported.
#[derive(Debug, Clone, PartialEq)]
struct PageNow {
    tab: u64,
    url: String,
    title: String,
    loading: bool,
    failed: bool,
    ready: bool,
}

/// A call being run.
struct Run<'a> {
    this: WeakEntity<BrowserPanel>,
    cx: &'a mut AsyncWindowContext,
    call: &'a AgentCall,
    /// `Driver::stops` when it started: Stop since means the user took over.
    stops: u64,
    /// The user allowed this action as a form submission to another site: the tab's
    /// form-submission guard (`super::form_guard`) stays down for it.
    submit_ok: bool,
    /// This is the first thing the agent does in a page since Trek filled in a purchase the user
    /// approved there (its tab and document): placing the order is part of that purchase.
    paid: Option<(u64, u64)>,
    /// The user said yes to a card for this action.
    asked: bool,
    /// What the reply says of refs whose elements the page had replaced, found again by their
    /// role and name (`agent.js`, `refind`).
    refound: Vec<String>,
    /// It's a wait: once nobody waits for its answer (`AgentCall::unheard`) it ends, also while
    /// it gets its tab or lets a page finish loading (`check`). A script it has sent the page or a frame is
    /// waited for all the same: what follows its answer (`run_command`, `run_in_frames`) has to
    /// be done.
    ends_unheard: bool,
    /// The frame from another site this call's commands run in (`aim`); none: the page itself.
    frame: Option<Frame>,
    /// The tab and frame this call aimed at by a ref: the frame the agent last worked in, once
    /// the call has done what it was for (`go`).
    aimed: Option<(u64, u32)>,
    /// When this call's own time is up (a wait's): no step in a frame is given longer.
    limit: Option<Instant>,
    /// A frame asked something since `met_in_frames` began that didn't answer in time (which
    /// site's): that doesn't say that what a wait wants gone is gone from it.
    silent: Option<String>,
    /// The mark of the tab this call's last script in a page ran in (`run_in_tab`): what a probe
    /// says is that tab's word, should another tab have come to the front since (`untrusted`).
    ran_in: Option<Untrusted>,
}

/// What running one of Trek's commands in the agent's tab needs of the Browser (`run_in_tab`).
/// Kept apart from it, so the order of a run is tested without one.
trait Host {
    /// The tab the agent works in (`agent_tab`), and its own mark (`Tab::untrusted_probe`).
    fn agent_tab(&mut self) -> Result<(u64, Untrusted), String>;
    /// Run `ours` in Trek's world of tab `tab` (`isolated::eval`), or `pages` in the page's own
    /// world should Trek's not be had (Windows), which sets `untrusted` as it falls back.
    fn eval_in(
        &mut self,
        tab: u64,
        ours: &str,
        pages: &str,
        untrusted: Untrusted,
        done: isolated::Done,
    ) -> Result<(), String>;
    /// What `rx` brings within `within`: nothing if it doesn't.
    async fn wait_for(
        &mut self,
        rx: async_channel::Receiver<String>,
        within: Duration,
    ) -> Option<String>;
}

/// Run one of Trek's commands, as `ours` and `pages` (`core::script`), in the agent's tab, and
/// read its answer. The script carries that tab's own mark, which a fallback to the page's world
/// sets there and then: the tab is marked whether this still waits for the answer or gave up,
/// and whichever tab is in front by then, so every click, type and press in it asks (`approve`).
async fn run_in_tab(host: &mut impl Host, ours: &str, pages: &str) -> Result<Value, String> {
    let (tab, untrusted) = host.agent_tab()?;
    let (tx, rx) = async_channel::bounded::<String>(1);
    let done: isolated::Done = Box::new(move |s| {
        let _ = tx.try_send(s);
    });
    host.eval_in(tab, ours, pages, untrusted, done)?;
    match host.wait_for(rx, EVAL_WAIT).await {
        Some(raw) => core::answer(&raw),
        None => Err("The page didn't answer in time: it may be busy, or still loading.".into()),
    }
}

/// Whether a probe can't be trusted: the tab in front is marked (`front`), or the tab the call's
/// last script ran in is (`Run::ran_in`), which another tab may have come in front of since.
fn distrusted(front: bool, ran_in: Option<&Untrusted>) -> bool {
    front || ran_in.is_some_and(Untrusted::get)
}

impl Host for Run<'_> {
    fn agent_tab(&mut self) -> Result<(u64, Untrusted), String> {
        self.this
            .update(self.cx, |p, _| {
                p.agent_tab().map(|t| (t.id, t.untrusted_probe.clone()))
            })
            .map_err(gone)?
    }

    fn eval_in(
        &mut self,
        tab: u64,
        ours: &str,
        pages: &str,
        untrusted: Untrusted,
        done: isolated::Done,
    ) -> Result<(), String> {
        self.ran_in = Some(untrusted.clone());
        self.this
            .update(self.cx, |p, cx| -> Result<(), String> {
                let tab = p.tabs.iter().find(|t| t.id == tab).ok_or(NO_TAB)?;
                isolated::eval(tab.view.read(cx).raw(), ours, pages, Some(untrusted), done)
                    .map_err(|e| format!("The page can't run scripts: {e}"))
            })
            .map_err(gone)?
    }

    async fn wait_for(
        &mut self,
        rx: async_channel::Receiver<String>,
        within: Duration,
    ) -> Option<String> {
        self.recv(rx, within).await
    }
}

/// The most frames from other sites read into one outline, and how deep a frame within a frame
/// is followed.
const FRAMES_READ: usize = 12;
const FRAMES_DEEP: usize = 3;
/// The most frames asked for their text, or whether they hold what a wait is for.
const FRAMES_ASKED: usize = 24;
/// How long the page's frames are waited for to be listed whole: after that, what answered is
/// what there is (`frames::live_now`: a frame's process that hangs never answers).
const LISTING_WAIT: Duration = Duration::from_millis(1500);
/// What's said when the page in front became another while it and its frames were being read,
/// twice over: an outline of two pages is of neither.
const CHANGED: &str = "The page in front changed while Trek was reading it and its frames, so there's no one page to give. Call the tool again for the page that's there now.";

/// Lowers a tab's form-submission guard on drop, so a `?` in the guarded section can't leave it
/// up for the next navigation.
struct GuardDown(Option<u64>);

impl Drop for GuardDown {
    fn drop(&mut self) {
        if let Some(id) = self.0 {
            super::form_guard(id, false);
        }
    }
}

fn gone<E>(_: E) -> String {
    "Trek's Browser closed.".to_string()
}

pub(super) const NO_TAB: &str = "The Browser has no tab open.";

/// A tab, and which document it has, once its page has said so (where Trek fills sign-ins).
#[derive(Debug, Clone, Copy)]
struct Shown {
    tab: u64,
    document: Option<u64>,
}

impl Shown {
    /// Whether this is still the page `then` was.
    fn is(self, then: Shown) -> bool {
        let another = |(now, then)| now != then;
        self.tab == then.tab && !self.document.zip(then.document).is_some_and(another)
    }
}

const MOVED_ON: &str = "Another page came to the front while the picture was being taken, so there isn't one. Call browser_screenshot again for the page in front now.";

/// How long a screenshot waits for the Browser it brought forward to come on screen, and what's
/// said when it doesn't (Trek's window is minimised, or on another Space).
const SHOWN_WAIT: Duration = Duration::from_secs(3);
const NOT_SHOWN: &str = "The Browser was brought forward for the screenshot, but Trek's window isn't showing it (it may be minimised or on another desktop), and a page draws nothing off screen. browser_snapshot and browser_text work either way.";

impl Run<'_> {
    fn text(text: impl Into<String>) -> Result<Value, String> {
        Ok(json!({ "text": text.into() }))
    }

    async fn go(mut self) -> Result<Value, String> {
        let out = self.act().await;
        // The frame it was aimed at is the one the agent works in now, if it did the thing: a
        // call that was refused, or failed, leaves the keyboard's frame as it was.
        if let (Ok(_), Some((tab, n))) = (&out, self.aimed) {
            frames::acted(tab, n);
        }
        core::with_notes(out, &self.refound)
    }

    async fn act(&mut self) -> Result<Value, String> {
        self.ready().await?;
        self.enter_profile().await?;
        let p = self.call.params.clone();
        let s = |k: &str| p[k].as_str().unwrap_or_default().to_string();
        let r = s("ref");
        // One approved purchase is one order: anything else done in the page first (another card
        // picked, a quantity changed), and placing it asks again.
        if matches!(
            self.call.method.as_str(),
            "browser_click"
                | "browser_type"
                | "browser_press"
                | "browser_select"
                | "browser_hover"
                | "browser_eval"
        ) {
            let paid = self
                .this
                .update(self.cx, |p, _| p.take_purchase())
                .unwrap_or_default();
            self.paid = paid
                .filter(|_| matches!(self.call.method.as_str(), "browser_click" | "browser_press"));
        }
        match self.call.method.as_str() {
            "browser_open" => {
                self.approve("browser_open", &p, None).await?;
                self.open(&s("url"), p["new_tab"].as_bool() == Some(true))
                    .await
            }
            "browser_tabs" => self.tabs(),
            "browser_switch" => self.switch(p["tab"].as_u64()).await,
            "browser_close" => self.close(p["tab"].as_u64()).await,
            "browser_back" | "browser_forward" | "browser_reload" => {
                let method = self.call.method.clone();
                self.history(&method).await
            }
            "browser_snapshot" => {
                // The page and its frames are read one after the other: they're given as one
                // outline only if the page in front stayed the same page meanwhile.
                let mut tries = 0;
                let snap = loop {
                    self.settle(Duration::from_secs(10), false).await?;
                    let of = self.front()?;
                    let filled = self.filled_in_front();
                    let mut snap = self
                        .page_js(
                            "snapshot",
                            &[json!({
                                "interactive_only": p["interactive_only"].as_bool() == Some(true),
                                "hide_values": filled,
                            })],
                        )
                        .await?;
                    // Refs of Trek's own making only, before any frame's are put beside them.
                    core::page_refs(&mut snap);
                    let framed = self
                        .read_frames(
                            &mut snap,
                            &json!({
                                "interactive_only": p["interactive_only"].as_bool() == Some(true),
                                "hide_values": filled,
                                "max_nodes": 600,
                            }),
                        )
                        .await?;
                    if !framed || self.still_front(&of)? {
                        break snap;
                    }
                    tries += 1;
                    if tries == 2 {
                        return Err(CHANGED.into());
                    }
                };
                // What Trek filled in goes before the outline is made: it cuts long text short,
                // and half of a secret isn't found afterwards.
                let mut snap = Ok(snap);
                let fields = self
                    .this
                    .update(self.cx, |p, _| {
                        p.redact_filled(&mut snap);
                        p.filled_fields()
                    })
                    .map_err(gone)?;
                let mut snap = snap?;
                core::name_filled(&mut snap, &fields);
                Self::text(core::outline(&snap))
            }
            "browser_text" => {
                let mut tries = 0;
                let (t, framed) = loop {
                    self.settle(Duration::from_secs(10), false).await?;
                    let of = self.front()?;
                    let t = self.page_js("text", &[]).await?;
                    let framed = self.frames_text().await?;
                    if framed.is_empty() || self.still_front(&of)? {
                        break (t, framed);
                    }
                    tries += 1;
                    if tries == 2 {
                        return Err(CHANGED.into());
                    }
                };
                // The lines that say which frame text is from are Trek's to write: what a
                // page wrote that reads as one is shown as its own words (`core::page_text`),
                // whether or not there's a frame on it.
                let text = core::page_text(&t);
                Self::text(format!(
                    "Page: {}\nURL: {}\n\n{text}{framed}",
                    core::unframed(t["title"].as_str().unwrap_or_default()),
                    core::unframed(t["url"].as_str().unwrap_or_default()),
                ))
            }
            "browser_click" => self.click(&r).await,
            "browser_type" => {
                self.type_text(
                    &r,
                    &s("text"),
                    p["submit"].as_bool() == Some(true),
                    p["clear"].as_bool() != Some(false),
                )
                .await
            }
            trek_ipc::browser::FILL_SECRET => {
                self.fill_secret(&r, &s("reference"), &s("field"), &s("why"))
                    .await
            }
            "browser_press" => self.press(&s("key"), p["ref"].as_str()).await,
            "browser_select" => self.select(&r, &s("option")).await,
            "browser_hover" => {
                let r = self.aim(&r).await?;
                let v = self.page_js("hover", &[json!(r)]).await?;
                Self::text(did(&v))
            }
            "browser_scroll" => {
                // An element in a frame from another site scrolls in that frame.
                let within = match p["ref"].as_str() {
                    Some(r) => Some(self.aim(r).await?),
                    None => None,
                };
                let v = self
                    .page_js(
                        "scroll",
                        &[
                            json!(p["direction"].as_str()),
                            json!(p["amount"].as_f64()),
                            json!(within),
                        ],
                    )
                    .await?;
                Self::text(format!(
                    "{}. Now {} px down, {} px more below.",
                    did(&v),
                    v["y"].as_i64().unwrap_or(0),
                    (v["page_height"].as_i64().unwrap_or(0)
                        - v["height"].as_i64().unwrap_or(0)
                        - v["y"].as_i64().unwrap_or(0))
                    .max(0)
                ))
            }
            "browser_wait" => self.wait().await,
            "browser_screenshot" => {
                self.screenshot(p["full_page"].as_bool() == Some(true))
                    .await
            }
            "browser_eval" => self.eval(&s("js")).await,
            other => Err(format!("Trek's Browser has no tool called {other}.")),
        }
    }

    /// Stop if the user took over (or the Browser went), or this is a wait nobody waits for.
    fn check(&mut self) -> Result<(), String> {
        if self.ends_unheard {
            self.heard()?;
        }
        let (stops, at_checkout) = self
            .this
            .update(self.cx, |p, _| (p.agent.stops, p.at_checkout()))
            .map_err(gone)?;
        if stops != self.stops {
            Err(TOOK_OVER.into())
        } else if at_checkout {
            Err(super::checkout::AT_CHECKOUT.into())
        } else {
            Ok(())
        }
    }

    /// A wait nobody waits for ends, so the agent's next call isn't held up behind it.
    fn heard(&self) -> Result<(), String> {
        match self.call.unheard() {
            true => Err("The wait was ended.".into()),
            false => Ok(()),
        }
    }

    async fn sleep(&mut self, d: Duration) {
        self.cx.background_executor().timer(d).await;
    }

    /// Wait for what `rx` brings, for `within` at most.
    async fn recv<T: Send + 'static>(
        &mut self,
        rx: async_channel::Receiver<T>,
        within: Duration,
    ) -> Option<T> {
        let (tx, out) = async_channel::bounded::<Option<T>>(1);
        let timer = self.cx.background_executor().timer(within);
        let t2 = tx.clone();
        self.cx
            .background_executor()
            .spawn(async move {
                if let Ok(v) = rx.recv().await {
                    let _ = t2.try_send(Some(v));
                }
            })
            .detach();
        self.cx
            .background_executor()
            .spawn(async move {
                timer.await;
                let _ = tx.try_send(None);
            })
            .detach();
        out.recv().await.ok().flatten()
    }

    fn page(&mut self) -> Result<PageNow, String> {
        self.this
            .update(self.cx, |p, _| p.agent_page())
            .map_err(gone)?
            .ok_or_else(|| NO_TAB.to_string())
    }

    /// A tab to work in: the Browser's first one is made a moment after the tool opens.
    async fn ready(&mut self) -> Result<(), String> {
        let started = Instant::now();
        loop {
            self.check()?;
            let (tabs, unavailable) = self
                .this
                .update(self.cx, |p, _| (p.tabs.len(), p.unavailable))
                .map_err(gone)?;
            if tabs > 0 {
                let _ = self.this.update_in(self.cx, |p, window, cx| {
                    if let Some(focus) = p.agent.refocus.take() {
                        p.editing = false;
                        focus.focus(window, cx);
                        cx.notify();
                    }
                });
                return Ok(());
            }
            if unavailable {
                return Err(crate::words::words().browser_unavailable.to_string());
            }
            if started.elapsed() > Duration::from_secs(10) {
                return Err("The Browser didn't open a tab.".into());
            }
            self.sleep(Duration::from_millis(100)).await;
        }
    }

    /// Run one of Trek's commands (`agent.js`) in the tab in front, in a script world of Trek's
    /// own where the page can't reach it (`isolated`), and read its answer.
    async fn run_command(&mut self, command: &str, args: &[Value]) -> Result<Value, String> {
        self.check()?;
        if let Some(frame) = self.frame.clone() {
            return self.run_framed(&frame, command, args).await;
        }
        let (ours, pages) = (
            core::script(command, args, true),
            core::script(command, args, false),
        );
        run_in_tab(self, &ours, &pages).await
    }

    /// The frames of the page in front that Trek can run its script in (`frames.rs`): none where
    /// it can't.
    async fn frames(&mut self) -> Result<Vec<Frame>, String> {
        if !frames::READS {
            return Ok(vec![]);
        }
        let (tx, rx) = async_channel::bounded::<Vec<Frame>>(1);
        let tab = self
            .this
            .update(self.cx, |p, cx| -> Result<u64, String> {
                let tab = p.agent_tab()?;
                frames::live(
                    tab.view.read(cx).raw(),
                    tab.id,
                    Box::new(move |found| {
                        let _ = tx.try_send(found);
                    }),
                );
                Ok(tab.id)
            })
            .map_err(gone)??;
        // A frame's handle stays on this thread, so the answer is looked for, not sent for.
        let (started, most) = (Instant::now(), self.at_most(EVAL_WAIT));
        let mut whole = true;
        loop {
            match rx.try_recv() {
                Ok(found) => return Ok(frames::of_sites(found)),
                Err(async_channel::TryRecvError::Closed) => return Ok(vec![]),
                Err(async_channel::TryRecvError::Empty) => {}
            }
            // Not every frame's process has answered: the ones that have are what there is.
            if whole && started.elapsed() > most.min(LISTING_WAIT) {
                whole = false;
                frames::live_now(tab);
                continue;
            }
            if started.elapsed() > most {
                return Ok(vec![]);
            }
            self.sleep(Duration::from_millis(15)).await;
        }
    }

    /// How long a step may take: `most`, or what's left of this call's own time when that's less.
    fn at_most(&self, most: Duration) -> Duration {
        match self.limit {
            Some(by) => most
                .min(by.saturating_duration_since(Instant::now()))
                .max(Duration::from_millis(250)),
            None => most,
        }
    }

    /// The page in front, to tell later whether it's still that one: its tab and document, and
    /// its address, for where the document isn't known (off macOS, and before its first word).
    fn front(&mut self) -> Result<(Shown, String), String> {
        Ok((self.shown()?, self.page()?.url))
    }

    /// Whether the page in front is the one `of` was.
    fn still_front(&mut self, of: &(Shown, String)) -> Result<bool, String> {
        let now = self.shown()?;
        Ok(now.tab == of.0.tab
            && match (now.document, of.0.document) {
                (Some(now), Some(then)) => now == then,
                (None, None) => self.page()?.url == of.1,
                // It said its first word meanwhile, or went: not known to be the same one.
                _ => false,
            })
    }

    /// Run each of `scripts` in its frame of `frames`, all at once, in Trek's own script world
    /// there: what each evaluated to (none: no answer in time), and the tab they're in.
    async fn ask_frames(
        &mut self,
        frames: &[Frame],
        scripts: Vec<String>,
    ) -> Result<(u64, Vec<Option<String>>), String> {
        let (tab, waiting) = self
            .this
            .update(self.cx, |p, cx| -> Result<_, String> {
                let tab = p.agent_tab()?;
                let view = tab.view.read(cx);
                let waiting: Vec<_> = frames
                    .iter()
                    .zip(&scripts)
                    .map(|(frame, script)| {
                        let (tx, rx) = async_channel::bounded::<String>(1);
                        frames::eval(
                            view.raw(),
                            frame,
                            script,
                            Box::new(move |s| {
                                let _ = tx.try_send(s);
                            }),
                        )
                        .ok()
                        .map(|()| rx)
                    })
                    .collect();
                Ok((tab.id, waiting))
            })
            .map_err(gone)??;
        let (started, most) = (Instant::now(), self.at_most(EVAL_WAIT));
        let mut out = Vec::with_capacity(frames.len());
        for rx in waiting {
            let left = most
                .saturating_sub(started.elapsed())
                .max(Duration::from_millis(50));
            out.push(match rx {
                Some(rx) => self.recv(rx, left).await,
                None => Some(String::new()),
            });
        }
        Ok((tab, out))
    }

    /// Run `command` in each of `frames` at once, in Trek's own script world there, and read
    /// what each said: where its document is, and the command's answer with its refs named for
    /// the frame. None for a frame that said nothing; one whose document has gone is forgotten.
    async fn run_in_frames(
        &mut self,
        frames: &[Frame],
        command: &str,
        args: &[Value],
    ) -> Result<Vec<Option<core::FrameSaid>>, String> {
        self.check()?;
        if frames.is_empty() {
            return Ok(vec![]);
        }
        let whole = |frame: &Frame| core::frame_script(command, args, &frame.still());
        // Where it is, is asked of every frame every time: in few words of one that has Trek's
        // commands already.
        let short = command == "where";
        let scripts = frames.iter().map(|frame| match short {
            true => core::frame_where(&frame.still()),
            false => whole(frame),
        });
        let (tab, mut raws) = self.ask_frames(frames, scripts.collect()).await?;
        if short {
            let fresh = |raw: &Option<String>| raw.as_deref().is_some_and(core::frame_fresh);
            let at: Vec<usize> = (0..raws.len()).filter(|i| fresh(&raws[*i])).collect();
            if !at.is_empty() {
                let again: Vec<Frame> = at.iter().map(|i| frames[*i].clone()).collect();
                let scripts = again.iter().map(whole).collect();
                let (_, more) = self.ask_frames(&again, scripts).await?;
                for (i, raw) in at.into_iter().zip(more) {
                    raws[i] = raw;
                }
            }
        }
        let mut out = Vec::with_capacity(frames.len());
        for (frame, raw) in frames.iter().zip(raws) {
            let said = raw.as_deref().and_then(core::frame_answer).map(|mut said| {
                if let Ok(v) = said.out.as_mut() {
                    core::frame_refs(v, frame.n);
                }
                said
            });
            // It answered, and not as the document Trek meant (or the frame isn't there): its
            // refs name nothing now. One that's only slow keeps its number.
            match (&raw, &said) {
                (Some(_), None) => frames::gone(tab, frame.n),
                (None, _) => {
                    self.silent.get_or_insert_with(|| frame_from(frame));
                }
                _ => {}
            }
            out.push(said);
        }
        Ok(out)
    }

    /// `run_command`, in a frame from another site. A probe says which page the frame is in
    /// (`inside`), for the approval card.
    async fn run_framed(
        &mut self,
        frame: &Frame,
        command: &str,
        args: &[Value],
    ) -> Result<Value, String> {
        let said = self
            .run_in_frames(std::slice::from_ref(frame), command, args)
            .await?
            .pop()
            .flatten();
        let Some(said) = said else {
            self.frame = None;
            return Err(format!(
                "Frame f{} isn't on the page any more, or didn't answer (its page may have changed). Take a new browser_snapshot.",
                frame.n
            ));
        };
        // A ref in what the frame says is the frame's own (`e12`), which as the agent writes it
        // would be the page's: the error says which frame it's about.
        let mut out = said.out.map_err(|e| {
            format!(
                "In frame f{n}: {e} (A ref there is written f{n}e…, as the snapshot gives it.)",
                n = frame.n
            )
        })?;
        if command == "probe"
            && let Some(o) = out.as_object_mut()
        {
            o.insert("inside".into(), json!(self.page()?.url));
        }
        Ok(out)
    }

    /// Aim the commands that follow at the document `r` is in: a frame from another site
    /// (`f3e12`) or the page itself (`e12`). The ref as that document has it.
    async fn aim(&mut self, r: &str) -> Result<String, String> {
        let (n, local) = core::split_ref(r);
        self.frame = None;
        let Some(n) = n else {
            return Ok(local);
        };
        let no_frame = || {
            format!(
                "No frame f{n} on the page any more (its page may have changed, or the frame gone). Take a new browser_snapshot."
            )
        };
        let frame = self
            .frames()
            .await?
            .into_iter()
            .find(|f| f.n == n)
            .ok_or_else(no_frame)?;
        // The frame says what it holds now, before anything is done in it: a page of the user's
        // checkout is no more an agent's in a frame than in a tab.
        let said = self
            .run_in_frames(std::slice::from_ref(&frame), "where", &[])
            .await?
            .pop()
            .flatten()
            .ok_or_else(no_frame)?;
        let tab = self
            .this
            .update(self.cx, |p, _| -> Result<u64, String> {
                if p.checkouts.covers(&said.url) {
                    return Err(super::checkout::THEIRS.into());
                }
                Ok(p.agent_tab()?.id)
            })
            .map_err(gone)??;
        self.aimed = Some((tab, n));
        self.frame = Some(frame);
        Ok(local)
    }

    /// A line for the end of this call's answer, once.
    fn note(&mut self, note: String) {
        if !self.refound.contains(&note) {
            self.refound.push(note);
        }
    }

    /// The frames from other sites on the page now that someone could see, each with its place
    /// under the top page: those a wait or `browser_text` reads besides the page itself.
    async fn frames_seen(&mut self) -> Result<Vec<(String, Frame)>, String> {
        let frames = self.frames().await?;
        let said = self.run_in_frames(&frames, "where", &[]).await?;
        // A page of the user's checkout stays theirs in a frame too: it's left unread.
        let theirs: Vec<bool> = self
            .this
            .update(self.cx, |p, _| {
                said.iter()
                    .map(|s| s.as_ref().is_some_and(|s| p.checkouts.covers(&s.url)))
                    .collect()
            })
            .map_err(gone)?;
        let mut seen: Vec<(String, Frame)> = frames
            .into_iter()
            .zip(said)
            .zip(theirs)
            .filter_map(|((frame, said), theirs)| {
                let said = said?;
                (!said.reach && said.seen && !theirs).then_some((said.place?, frame))
            })
            .collect();
        // As the page has them, top to bottom ("2/0" is the third frame's first).
        let order = |place: &str| -> Vec<u32> {
            let parts = place.split('/');
            parts.map(|p| p.parse().unwrap_or(u32::MAX)).collect()
        };
        seen.sort_by_cached_key(|(place, _)| order(place));
        Ok(seen)
    }

    /// The first few of `seen`, for a question asked of every frame (its text; whether a wait is
    /// met there), and the one the agent last worked in among them wherever it comes.
    fn few(&mut self, seen: Vec<(String, Frame)>) -> Vec<Frame> {
        let mut frames: Vec<Frame> = seen.into_iter().map(|(_, f)| f).collect();
        let worked = match self
            .this
            .update(self.cx, |p, _| p.agent_tab().map(|t| t.id))
        {
            Ok(Ok(tab)) => frames::last_acted(tab),
            _ => None,
        };
        if let Some(at) = frames.iter().position(|f| Some(f.n) == worked)
            && at >= FRAMES_ASKED
        {
            let frame = frames.remove(at);
            frames.insert(FRAMES_ASKED - 1, frame);
        }
        frames.truncate(FRAMES_ASKED);
        frames
    }

    /// The agent was given the outline or text of `frames`: they're kept while there are others
    /// to drop (`frames::read`).
    fn was_read(&mut self, frames: &[Frame]) {
        let ns: Vec<u32> = frames.iter().map(|f| f.n).collect();
        if let Ok(Ok(tab)) = self
            .this
            .update(self.cx, |p, _| p.agent_tab().map(|t| t.id))
        {
            frames::read(tab, &ns);
        }
    }

    /// Aim at the frame from another site the keyboard is in, when that's the frame the agent
    /// last worked in by a ref: a key with no ref goes where the focus is, as Enter after typing
    /// into a sign-in box does. The keyboard is followed down to the innermost such frame (one
    /// may hold another), and the key goes there or nowhere in a frame: a frame can take the
    /// keyboard by itself, so the key doesn't follow it into one the agent never chose, nor stop
    /// at a frame around the one that has it. It goes to the page around, as it always did, and
    /// the answer says so.
    async fn aim_at_focus(&mut self) -> Result<(), String> {
        self.frame = None;
        if !frames::READS {
            return Ok(());
        }
        let worked = match self
            .this
            .update(self.cx, |p, _| p.agent_tab().map(|t| t.id))
        {
            Ok(Ok(tab)) => frames::last_acted(tab),
            _ => None,
        };
        // The innermost frame the keyboard was followed into, and whether that's where it is
        // (not in a frame further in that couldn't be followed).
        let mut inner: Option<Frame> = None;
        let mut whole = false;
        for _ in 0..=FRAMES_DEEP {
            let at = match self.page_js("focusFrame", &[]).await {
                Ok(at) => at,
                Err(e) if inner.is_none() => return Err(e),
                Err(_) => break,
            };
            let Some(place) = at["frame"].as_str().map(str::to_string) else {
                whole = true;
                break;
            };
            let frame = self
                .frames_seen()
                .await?
                .into_iter()
                .find(|(p, _)| *p == place);
            let Some((_, frame)) = frame else {
                break;
            };
            // The next question is that frame's to answer.
            self.frame = Some(frame.clone());
            inner = Some(frame);
        }
        self.frame = None;
        let Some(inner) = inner else {
            return Ok(());
        };
        let from = frame_from(&inner);
        if whole && worked == Some(inner.n) {
            self.note(format!(
                "(The keyboard was in the frame {from}, where you last worked: the key went there.)"
            ));
            self.frame = Some(inner);
        } else {
            self.note(format!(
                "(The keyboard is in a frame {from} that isn't where you last worked, so the key went to the page around it. To press a key in that frame, give the ref of an element there.)"
            ));
        }
        Ok(())
    }

    /// Read the frames from other sites that the page in `snap` shows, and put each one's outline
    /// under its element (`agent.js` left each frame's place there; `core::stitch`). A frame in
    /// such a frame is read too, a few deep. What isn't read stays said as unread.
    ///
    /// Whether any frame's outline went in.
    async fn read_frames(&mut self, snap: &mut Value, opts: &Value) -> Result<bool, String> {
        let mut places = vec![];
        core::frame_places(&snap["nodes"], &mut places);
        if places.is_empty() {
            return Ok(false);
        }
        let at = self.frames_seen().await?;
        let mut read = 0;
        let mut given = vec![];
        for _ in 0..FRAMES_DEEP {
            let wanted: Vec<(String, Frame)> = places
                .iter()
                .filter_map(|place| at.iter().find(|(p, _)| p == place).cloned())
                .take(FRAMES_READ.saturating_sub(read))
                .collect();
            if wanted.is_empty() {
                break;
            }
            read += wanted.len();
            let asked: Vec<Frame> = wanted.iter().map(|(_, f)| f.clone()).collect();
            let snaps = self
                .run_in_frames(&asked, "snapshot", &[opts.clone()])
                .await?;
            places.clear();
            for ((place, frame), said) in wanted.into_iter().zip(snaps) {
                let Some(Ok(inner)) = said.map(|s| s.out) else {
                    continue;
                };
                core::frame_places(&inner["nodes"], &mut places);
                core::stitch(&mut snap["nodes"], &place, &frame.origin, &inner);
                given.push(frame);
            }
        }
        self.was_read(&given);
        Ok(!given.is_empty())
    }

    /// What the frames from other sites on the page say, for `browser_text`: each under a line
    /// that names the site it's from.
    async fn frames_text(&mut self) -> Result<String, String> {
        let seen = self.frames_seen().await?;
        let asked = self.few(seen);
        let said = self.run_in_frames(&asked, "text", &[]).await?;
        self.was_read(&asked);
        let mut out = String::new();
        for (frame, said) in asked.iter().zip(said) {
            let Some(Ok(t)) = said.map(|s| s.out) else {
                continue;
            };
            // Its own text and that of its own frames, with nothing in it that reads as
            // one of Trek's lines.
            let text = core::page_text(&t);
            let text = text.trim();
            if text.is_empty() || out.len() > 60_000 {
                continue;
            }
            // Cut with the mark of a cut: what takes a filled value out of an answer looks for
            // the start of one before it (`passwords.rs`, `redact_text`).
            let cut = clip_at(text, 20_000);
            let more = if cut.len() < text.len() {
                "\n… (cut: the frame has more)"
            } else {
                ""
            };
            let from = match frame.origin.as_str() {
                "" => "[Frame with no site of its own".to_string(),
                origin => format!("[Frame from {origin}"),
            };
            out.push_str(&format!(
                "\n\n{from}: {}]\n{}{more}",
                core::unframed(t["url"].as_str().unwrap_or_default()),
                cut,
            ));
        }
        Ok(out)
    }

    /// Whether what a wait is for is met in the frames from other sites too: `gone` wants it in
    /// none of them, else any one will do. `top`: what the page itself said, when it was the
    /// page `of`. Gone means every frame there said so: one that didn't answer in time hasn't.
    async fn met_in_frames(
        &mut self,
        args: &[Value],
        gone: bool,
        top: bool,
        of: &(Shown, String),
    ) -> Result<bool, String> {
        self.silent = None;
        // The page alone settles it: found there, or still there.
        if top != gone {
            return Ok(top);
        }
        let seen = self.frames_seen().await?;
        let asked = self.few(seen);
        let said = self.run_in_frames(&asked, "check", args).await?;
        let met = |s: &Option<core::FrameSaid>| {
            let out = s.as_ref().and_then(|s| s.out.as_ref().ok());
            out.is_some_and(|v| v["met"].as_bool() == Some(true))
        };
        let met = if gone {
            // (One whose document has gone since it was listed holds nothing.)
            let mut there = said.iter().filter(|s| s.is_some());
            self.silent.is_none() && there.all(met)
        } else {
            said.iter().any(met)
        };
        // What the page said and what its frames said are of one page, or of none.
        Ok(met && (asked.is_empty() || self.still_front(of)?))
    }

    /// Run `js` in the tab in front, in the page's own world (the agent's own script, which is
    /// there for the page's variables), and read its answer.
    async fn run_js(&mut self, js: String) -> Result<Value, String> {
        self.check()?;
        let (tx, rx) = async_channel::bounded::<String>(1);
        self.this
            .update(self.cx, |p, cx| -> Result<(), String> {
                let tab = p.agent_tab()?;
                tab.view
                    .read(cx)
                    .raw()
                    .evaluate_script_with_callback(&js, move |s| {
                        let _ = tx.try_send(s);
                    })
                    .map_err(|e| format!("The page can't run scripts: {e}"))
            })
            .map_err(gone)??;
        match self.recv(rx, EVAL_WAIT).await {
            Some(raw) => core::answer(&raw),
            None => Err("The page didn't answer in time: it may be busy, or still loading.".into()),
        }
    }

    /// One of the page side's commands.
    async fn page_js(&mut self, command: &str, args: &[Value]) -> Result<Value, String> {
        // A page that's loading may not run it: give the load a moment first.
        self.settle(Duration::from_secs(10), false).await?;
        let first = self.run_command(command, args).await;
        match first {
            // Mid-navigation the script can land in the page that's going: once more, in the new one.
            Err(e) if e.contains("didn't run") => {
                self.sleep(Duration::from_millis(400)).await;
                self.settle(Duration::from_secs(10), false).await?;
                self.run_command(command, args).await
            }
            other => other,
        }
        .inspect(|v| {
            if let Some(note) = core::refound_note(v)
                && !self.refound.contains(&note)
            {
                self.refound.push(note);
            }
        })
    }

    /// Let a load under way finish (within `max`). `kick`: an action just ran, which may have
    /// started one a moment later.
    async fn settle(&mut self, max: Duration, kick: bool) -> Result<(), String> {
        let started = Instant::now();
        if kick {
            self.sleep(Duration::from_millis(250)).await;
        }
        loop {
            self.check()?;
            let page = self.page()?;
            if !page.loading && page.ready || started.elapsed() > max {
                return Ok(());
            }
            self.sleep(Duration::from_millis(100)).await;
        }
    }

    fn tab_ids(&mut self) -> Result<Vec<u64>, String> {
        self.this
            .update(self.cx, |p, _| p.tabs.iter().map(|t| t.id).collect())
            .map_err(gone)
    }

    /// What came of an action: where the page went, a tab it opened.
    async fn aftermath(&mut self, before: &PageNow, tabs: &[u64]) -> Result<String, String> {
        self.settle(LOAD_WAIT, true).await?;
        // A link to a new window opens its tab a moment later.
        let mut opened = None;
        for _ in 0..4 {
            opened = self.tab_ids()?.into_iter().find(|id| !tabs.contains(id));
            if opened.is_some() {
                break;
            }
            self.sleep(Duration::from_millis(150)).await;
        }
        if opened.is_some() {
            self.settle(LOAD_WAIT, false).await?;
        }
        let now = self.page()?;
        let dialogs = self
            .this
            .update(self.cx, |p, _| {
                (
                    std::mem::take(&mut p.agent.dialogs),
                    std::mem::take(&mut p.agent.blocked),
                )
            })
            .map_err(gone)?;
        let (dialogs, blocked) = dialogs;
        let mut out = if let Some(id) = opened {
            format!(
                " It opened tab {id}, now in front: {} ({}).",
                now.url, now.title
            )
        } else if now.failed {
            format!(" The page couldn't load {}.", now.url)
        } else if now.tab == before.tab && now.url != before.url {
            format!(" The page went to {} ({}).", now.url, now.title)
        } else {
            String::new()
        };
        for d in dialogs {
            out.push(' ');
            out.push_str(&d);
        }
        for b in blocked {
            out.push_str(&format!(
                " The page tried to submit a form to {b}; Trek refused it: it wasn't approved as a submission."
            ));
        }
        Ok(out)
    }

    async fn open(&mut self, url: &str, new_tab: bool) -> Result<Value, String> {
        let target = core::open_target(url)?;
        let id = self
            .this
            .update_in(self.cx, |p, window, cx| {
                // A new tab nothing was opened in yet takes the page rather than a tab beside it.
                let blank = p
                    .active_tab()
                    .is_some_and(|t| t.page.is_start() && !t.page.can_back);
                let new = new_tab && !blank || p.tabs.is_empty();
                // An agent's page isn't kept between launches until the user has seen it.
                if new {
                    let id = p.new_tab(&target, window, cx);
                    p.agent_touched(id);
                    Some(id)
                } else {
                    p.agent_touched(p.active);
                    p.editing = false;
                    p.navigate(target.clone(), cx);
                    None
                }
            })
            .map_err(gone)?;
        if let Some(id) = id {
            let started = Instant::now();
            while !self.tab_ids()?.contains(&id) {
                if started.elapsed() > Duration::from_secs(10) {
                    return Err("The Browser couldn't open a new tab.".into());
                }
                self.sleep(Duration::from_millis(100)).await;
            }
        }
        self.settle(LOAD_WAIT, true).await?;
        let now = self.page()?;
        if now.failed {
            return Err(format!(
                "Couldn't load {}: the site can't be reached (Trek's error page is showing).",
                now.url
            ));
        }
        Self::text(format!(
            "Opened {} in tab {}{}: {}. Take a browser_snapshot to read it.",
            now.url,
            now.tab,
            if now.loading { " (still loading)" } else { "" },
            now.title
        ))
    }

    /// A call works in its own browser profile (a Trek bot's, or the user's for any other
    /// thread): the tab in front becomes that profile's newest, or a new tab in it, so one bot's
    /// sign-ins are never used for another or the user.
    async fn enter_profile(&mut self) -> Result<(), String> {
        let want = self.call.profile.clone();
        let opened = self
            .this
            .update_in(self.cx, |p, window, cx| {
                if p.active_tab().is_some_and(|t| t.profile == want) {
                    return None;
                }
                match p.newest_in_profile(&want) {
                    Some(id) => {
                        p.show_tab(id, window, cx);
                        Some(id)
                    }
                    None => {
                        let id = p.new_tab_in(super::START_URL, want.clone(), window, cx);
                        p.agent_touched(id);
                        Some(id)
                    }
                }
            })
            .map_err(gone)?;
        let Some(id) = opened else { return Ok(()) };
        let started = Instant::now();
        while !self.tab_ids()?.contains(&id) {
            self.check()?;
            if started.elapsed() > Duration::from_secs(10) {
                return Err("The Browser couldn't open a tab in this bot's profile.".into());
            }
            self.sleep(Duration::from_millis(100)).await;
        }
        Ok(())
    }

    /// Whether tab `id` is in this call's profile (one in another isn't the call's to use).
    fn ours(&mut self, id: u64) -> Result<bool, String> {
        let want = self.call.profile.clone();
        self.this
            .update(self.cx, |p, _| p.profile_of(id).is_none_or(|of| of == want))
            .map_err(gone)
    }

    /// Tab `id` isn't a checkout the user opened.
    fn not_a_checkout(&mut self, id: u64) -> Result<(), String> {
        let theirs = self
            .this
            .update(self.cx, |p, _| p.checkouts.holds(id))
            .map_err(gone)?;
        if theirs {
            Err(super::checkout::THEIRS.into())
        } else {
            Ok(())
        }
    }

    fn tabs(&mut self) -> Result<Value, String> {
        let want = self.call.profile.clone();
        let (tabs, active) = self
            .this
            .update(self.cx, |p, _| {
                let tabs = p
                    .agent_tab_list()
                    .into_iter()
                    .filter(|(id, ..)| p.profile_of(*id).is_none_or(|of| of == want))
                    .collect::<Vec<_>>();
                (tabs, p.active)
            })
            .map_err(gone)?;
        Self::text(core::tabs_text(&tabs, active))
    }

    async fn switch(&mut self, tab: Option<u64>) -> Result<Value, String> {
        let tab = tab.ok_or("Which tab? Give its id from browser_tabs.")?;
        if !self.ours(tab)? {
            return Err(OTHER_PROFILE.into());
        }
        self.not_a_checkout(tab)?;
        // A tab kept from the last launch, or suspended for being idle, has its page made now.
        let ok = self
            .this
            .update_in(self.cx, |p, window, cx| {
                let there = p.strip_ids().contains(&tab);
                if there {
                    p.show_tab(tab, window, cx);
                }
                there
            })
            .map_err(gone)?;
        if !ok {
            return Err(format!("There's no tab {tab}. browser_tabs lists them."));
        }
        let started = Instant::now();
        while !self.tab_ids()?.contains(&tab) {
            if started.elapsed() > Duration::from_secs(10) {
                return Err(format!("Tab {tab}'s page couldn't be loaded again."));
            }
            self.sleep(Duration::from_millis(100)).await;
        }
        self.settle(LOAD_WAIT, false).await?;
        let now = self.page()?;
        Self::text(format!(
            "Tab {tab} is in front: {} ({}).",
            now.url, now.title
        ))
    }

    async fn close(&mut self, tab: Option<u64>) -> Result<Value, String> {
        if let Some(t) = tab
            && !self.ours(t)?
        {
            return Err(OTHER_PROFILE.into());
        }
        if let Some(t) = tab {
            self.not_a_checkout(t)?;
        }
        let closed = self
            .this
            .update_in(self.cx, |p, window, cx| {
                let id = tab.unwrap_or(p.active);
                let there = p.strip_ids().contains(&id);
                if there {
                    p.close_tab(id, window, cx);
                }
                there.then_some(id)
            })
            .map_err(gone)?;
        let Some(id) = closed else {
            return Err(format!(
                "There's no tab {}. browser_tabs lists them.",
                tab.unwrap_or_default()
            ));
        };
        // The last tab closing leaves a new one in its place, made a moment later.
        self.ready().await?;
        // It closed: no tab in front after it is no failure.
        let Ok(now) = self.page() else {
            return Self::text(format!("Closed tab {id}. No tab is open now."));
        };
        Self::text(format!(
            "Closed tab {id}. Tab {} is in front: {}.",
            now.tab,
            if now.url.starts_with("trek://") {
                "a new tab".to_string()
            } else {
                now.url
            }
        ))
    }

    async fn history(&mut self, method: &str) -> Result<Value, String> {
        let before = self.page()?;
        self.this
            .update(self.cx, |p, cx| {
                p.with_active(cx, |wv| match method {
                    "browser_back" => super::native::go_back(wv),
                    "browser_forward" => super::native::go_forward(wv),
                    _ => {
                        let _ = wv.reload();
                    }
                })
            })
            .map_err(gone)?;
        self.settle(LOAD_WAIT, true).await?;
        // A history move without a load (a fragment, an app's own routing) shows in the URL.
        self.sleep(Duration::from_millis(150)).await;
        let now = self.page()?;
        let what = match method {
            "browser_back" => "Went back",
            "browser_forward" => "Went forward",
            _ => "Reloaded",
        };
        if method != "browser_reload" && now.url == before.url {
            return Self::text(format!(
                "{what}, but the page stayed at {} (no history that way?).",
                now.url
            ));
        }
        Self::text(format!("{what}: {} ({}).", now.url, now.title))
    }

    /// Whether a probe here can't be trusted (`Tab::untrusted_probe`): the tab in front is
    /// marked, or the one this call's last script ran in is, should another tab have come to
    /// the front since.
    fn untrusted(&mut self) -> bool {
        let front = self
            .this
            .update(self.cx, |p, _| {
                p.active_tab().is_some_and(|t| t.untrusted_probe.get())
            })
            .unwrap_or(false);
        distrusted(front, self.ran_in.as_ref())
    }

    /// Ask the user about what `tool` would do, when the thread's access level says to.
    async fn approve(
        &mut self,
        tool: &str,
        args: &Value,
        probe: Option<&Value>,
    ) -> Result<(), String> {
        self.submit_ok = false;
        self.asked = false;
        // A bot (its own browser profile) never hands anything in on LinkedIn, a job board or a
        // school's system, whatever its level (`trek_core::staff`).
        // An action in a frame from another site is on the page around it too: what a bot may
        // hand in there, and buying, are asked of both.
        let around = core::around(probe);
        if self.call.profile.is_some()
            && let Some(why) = core::bot_refusal(tool, args, probe)
                .or_else(|| core::bot_refusal(tool, args, around.as_ref()))
        {
            return Err(why);
        }
        // A tab whose probe ran in the page's own world can't be trusted to say what an element
        // does: every click, type and press there asks, whatever the access level, and the card
        // says why.
        let untrusted =
            matches!(tool, "browser_click" | "browser_type" | "browser_press") && self.untrusted();
        // A page holding a password Trek filled in for the user: a script could read it, so the
        // user is asked every time, whatever the thread's access, and no "for this session".
        let (in_front, beside, shopped) = self
            .this
            .update(self.cx, |p, _| {
                (
                    p.filled_password_in_front(),
                    p.filled_password_beside(),
                    p.active_tab()
                        .is_some_and(|t| p.checkouts.been_at(&t.page.url)),
                )
            })
            .unwrap_or_default();
        // A script at a shop the user is buying from could fetch their checkout from any page.
        if tool == "browser_eval" && shopped {
            return Err(super::checkout::THEIRS.into());
        }
        let filled = matches!(tool, "browser_eval" | "browser_screenshot") && in_front
            || tool == "browser_eval" && beside;
        let mut ask = core::ask_for(tool, args, probe);
        // Buying is asked about on its own every time, whatever else the action is, unless it's
        // the purchase the user approved already and Trek filled in.
        // Another tab may have come to the front since, or that page gone.
        self.paid = self.paid.filter(|paid| {
            self.this
                .read_with(self.cx, |p, _| p.holds_purchase(*paid))
                .unwrap_or(false)
        });
        let buys = if self.paid.is_some() {
            None
        } else {
            core::purchase_ask(tool, args, probe)
                .or_else(|| core::purchase_ask(tool, args, around.as_ref()))
        };
        let buying = buys.is_some();
        if let Some(b) = buys {
            ask = Some(match ask {
                Some(mut a) => {
                    a.detail = b.detail.and("\n\n", a.detail);
                    a
                }
                None => b,
            });
        }
        if filled && ask.is_none() {
            // A screenshot: the page may show the password (a field it turned to text).
            let page = probe.and_then(|p| p["page"].as_str()).unwrap_or_default();
            ask = Some(core::Ask {
                kind: core::Sensitive::Eval,
                title: said!("browser-allow-screenshot", site = core::site_named(page)),
                detail: said!("browser-allow-screenshot-note"),
                site: core::site_of(page),
                hidden: 0,
            });
        }
        if filled && let Some(a) = ask.as_mut() {
            let holds = if in_front {
                said!("browser-allow-filled-page")
            } else {
                said!("browser-allow-filled-tab")
            };
            a.detail = holds.and("\n\n", std::mem::take(&mut a.detail));
        }
        if untrusted {
            ask = Some(match ask {
                Some(mut a) => {
                    let unchecked = match probe.and_then(|p| p["describe"].as_str()) {
                        Some(element) => said!("browser-allow-untrusted", element = element),
                        None => said!("browser-allow-untrusted-unnamed"),
                    };
                    a.detail = unchecked.and("\n\n", a.detail);
                    a
                }
                None => core::page_world_ask(tool, probe),
            });
        }
        let held = self.call.held;
        if held && let Some(out) = core::outgoing_ask(tool, args, probe) {
            ask = Some(match ask {
                Some(mut a) => {
                    a.detail = a.detail.and("\n\n", out.detail);
                    a.hidden = a.hidden.max(out.hidden);
                    a
                }
                None => out,
            });
        }
        let Some(ask) = ask else {
            return Ok(());
        };
        let ask = core::in_frame(ask, probe);
        let always = untrusted || filled || buying || held;
        if !always && !core::needs_asking(&ask.kind, self.call.access) {
            return Ok(());
        }
        let thread = self.call.thread.clone();
        let (allowed, workspace) = self
            .this
            .update(self.cx, |p, cx| {
                if let Some(a) = p.agent.last.as_mut() {
                    a.action = t!("browser-agent-waiting");
                    a.at = Instant::now();
                }
                cx.notify();
                (
                    !always
                        && p.agent.allowed.contains(&(
                            thread.clone(),
                            ask.kind.clone(),
                            ask.site.clone(),
                        )),
                    p.workspace.clone(),
                )
            })
            .map_err(gone)?;
        if allowed {
            self.submit_ok = ask.kind == core::Sensitive::ForeignSubmit;
            return Ok(());
        }
        if ask.hidden > 0 {
            return Err(format!(
                "That's longer than the approval card shows ({} characters; {} at most), and the user can't allow what they can't read. Do it in shorter pieces.",
                core::SCRIPT_SHOWN + ask.hidden,
                core::SCRIPT_SHOWN
            ));
        }
        let (request, rx) = workspace.update(self.cx, |ws, cx| {
            let (title, detail) = (ask.title.clone().into(), ask.detail.clone().into());
            if held {
                ws.browser_ask_for_bot(&thread, title, detail, cx)
            } else if always {
                ws.browser_ask_every_call(&thread, title, detail, cx)
            } else {
                ws.browser_ask(&thread, title, detail, cx)
            }
        });
        let started = Instant::now();
        let decision = loop {
            match rx.try_recv() {
                Ok(d) => break d,
                Err(async_channel::TryRecvError::Closed) => break Decision::Deny,
                Err(async_channel::TryRecvError::Empty) => {}
            }
            // The turn ended (stopped, say), taking the card with it; or the user took over.
            let pending =
                workspace.update(self.cx, |ws, _| ws.browser_ask_pending(&thread, &request));
            let took_over = self.check().is_err();
            if !pending || took_over || started.elapsed() > ASK_WAIT {
                workspace.update(self.cx, |ws, cx| ws.browser_withdraw(&thread, &request, cx));
                if took_over {
                    return Err(TOOK_OVER.into());
                }
                break Decision::Deny;
            }
            self.sleep(Duration::from_millis(200)).await;
        };
        self.asked = decision != Decision::Deny;
        match decision {
            Decision::Allow => {
                self.submit_ok = ask.kind == core::Sensitive::ForeignSubmit;
                Ok(())
            }
            Decision::AllowForSession if always => Ok(()),
            Decision::AllowForSession => {
                self.submit_ok = ask.kind == core::Sensitive::ForeignSubmit;
                let key = (thread, ask.kind.clone(), ask.site.clone());
                let _ = self
                    .this
                    .update(self.cx, |p, _| p.agent.allowed.insert(key));
                Ok(())
            }
            Decision::Deny => Err(format!(
                "The user didn't allow it ({}). Don't try another way round; ask them if it's needed.",
                ask.title
            )),
        }
    }

    /// What the action is held to: what `probe` found, and the name the user's card gave it.
    fn guard(&self, probe: &Value) -> Value {
        if self.asked || self.paid.is_some() {
            core::guard_named(probe)
        } else {
            core::guard(probe)
        }
    }

    /// Raise the active tab's form-submission guard for the action under way, unless the user
    /// approved it as a submission or this access level lets submissions go without asking.
    /// Returns it as a `GuardDown`, which lowers it when dropped.
    fn guard_forms(&mut self) -> GuardDown {
        let id = if !self.submit_ok
            && core::needs_asking(&core::Sensitive::ForeignSubmit, self.call.access)
        {
            self.this
                .update(self.cx, |p, _| p.active_tab().map(|t| t.id))
                .ok()
                .flatten()
        } else {
            None
        };
        if let Some(id) = id {
            super::form_guard(id, true);
        }
        GuardDown(id)
    }

    async fn click(&mut self, r: &str) -> Result<Value, String> {
        let r = &self.aim(r).await?;
        let probe = self.page_js("probe", &[json!(r), Value::Null]).await?;
        self.approve("browser_click", &self.call.params.clone(), Some(&probe))
            .await?;
        let (before, tabs) = (self.page()?, self.tab_ids()?);
        let _guard = self.guard_forms();
        let v = self
            .page_js("click", &[json!(r), self.guard(&probe)])
            .await?;
        let after = self.aftermath(&before, &tabs).await?;
        let note = v["note"]
            .as_str()
            .map(|n| format!(" {n}"))
            .unwrap_or_default();
        Self::text(format!("{}.{note}{after}", did(&v)))
    }

    /// A click on `r` that's part of another tool's work: probed, asked about if it's the user's
    /// to allow, and held to what was probed, as `browser_click` itself is. `r` is in the
    /// document the tool is aimed at already (`aim`).
    async fn checked_click(&mut self, r: &str) -> Result<Value, String> {
        let probe = self.page_js("probe", &[json!(r), Value::Null]).await?;
        self.approve("browser_click", &json!({ "ref": r }), Some(&probe))
            .await?;
        let _guard = self.guard_forms();
        self.page_js("click", &[json!(r), self.guard(&probe)]).await
    }

    async fn type_text(
        &mut self,
        r: &str,
        text: &str,
        submit: bool,
        clear: bool,
    ) -> Result<Value, String> {
        let r = &self.aim(r).await?;
        let probe = self
            .page_js(
                "probe",
                // Typing: the field the text goes into is what's probed.
                &[
                    json!(r),
                    json!(if submit { "Enter" } else { "" }),
                    json!(true),
                ],
            )
            .await?;
        self.approve("browser_type", &self.call.params.clone(), Some(&probe))
            .await?;
        // What was just checked (and asked about, if it needed asking) is what's done: the
        // typing and the Enter after it each read the field again as they act.
        let guard = self.guard(&probe);
        let _guard = self.guard_forms();
        let filled = self.filled_in_front();
        let v = self
            .page_js(
                "type",
                &[
                    json!(r),
                    json!(text),
                    json!(clear),
                    guard.clone(),
                    json!(filled),
                ],
            )
            .await?;
        let mut out = if filled {
            format!("{}.", did(&v))
        } else {
            format!(
                "{}; it now reads {}.",
                did(&v),
                Value::from(v["value"].as_str().unwrap_or_default())
            )
        };
        if submit {
            let (before, tabs) = (self.page()?, self.tab_ids()?);
            let key = core::parse_key("Enter")?;
            let pressed = self
                .page_js("press", &[key, json!(r), core::after_typing(guard)])
                .await
                .map_err(|e| format!("The text was typed, but Enter wasn't pressed. {e}"))?;
            out.push_str(&format!(" {}.", did(&pressed)));
            out.push_str(&self.aftermath(&before, &tabs).await?);
        }
        Self::text(out)
    }

    /// Whether the page in front holds something Trek filled in.
    fn filled_in_front(&mut self) -> bool {
        self.this
            .update(self.cx, |p, _| p.filled_password_in_front())
            .unwrap_or(false)
    }

    /// Have Trek fill field `r` with what `reference` names, which the agent never sees
    /// (`workspace::secret_use` asks and fetches; `passwords` fills).
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    async fn fill_secret(
        &mut self,
        _r: &str,
        _reference: &str,
        _field: &str,
        _why: &str,
    ) -> Result<Value, String> {
        Err("Filling a sign-in in Trek's Browser isn't on this computer's system yet.".into())
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    async fn fill_secret(
        &mut self,
        r: &str,
        reference: &str,
        field: &str,
        why: &str,
    ) -> Result<Value, String> {
        if !matches!(field, "password" | "username" | "otp") {
            return Err("field is the kind of field the ref is: password, username or otp.".into());
        }
        self.settle(Duration::from_secs(10), false).await?;
        // A field in a frame from another site is filled in that frame, for that frame's origin
        // (WebKit's word for it, as the page's is): the card names it and the page it's in, and a
        // saved login is one saved for the frame's site, never the page's around it.
        let full = r;
        let r = &self.aim(r).await?;
        let frame = self.frame.clone();
        let page = self
            .this
            .update(self.cx, |p, _| p.agent_fill_page())
            .map_err(gone)??;
        let origin = match &frame {
            Some(f)
                if trek_passkeys::text::web_origin(&f.origin).as_deref()
                    == Some(f.origin.as_str()) =>
            {
                f.origin.clone()
            }
            Some(_) => {
                return Err("That frame isn't a site Trek can fill a sign-in on.".into());
            }
            None => page.1.clone(),
        };
        let inside = frame.as_ref().map(|_| page.1.clone());
        let mut into = super::passwords::FillAt {
            page: page.clone(),
            frame,
            born: String::new(),
        };
        // Whether the page could take it, before the user is asked about it, and where its form
        // goes if not to the page's own site: the card says so.
        let sends = self.fill_field(&mut into, r, field, None).await?;
        let thread = self.call.thread.clone();
        let (workspace, scripted) = self
            .this
            .update(self.cx, |p, cx| {
                if let Some(a) = p.agent.last.as_mut() {
                    a.action = t!("browser-agent-waiting");
                    a.at = Instant::now();
                }
                cx.notify();
                (p.workspace.clone(), p.script_ran_at(&origin))
            })
            .map_err(gone)?;
        let rx = workspace.update(self.cx, |ws, cx| {
            let into = crate::workspace::FillPage {
                origin: origin.clone(),
                inside: inside.clone(),
                field: field.to_string(),
                sends: sends.clone(),
                scripted,
            };
            ws.secret_fill(&thread, reference, into, why, cx)
        });
        let ready = loop {
            match rx.try_recv() {
                Ok(ready) => break ready?,
                Err(async_channel::TryRecvError::Closed) => {
                    return Err("Trek stopped before it was done.".into());
                }
                Err(async_channel::TryRecvError::Empty) => {}
            }
            // Dropping `rx` takes the card down.
            self.check()?;
            self.sleep(Duration::from_millis(150)).await;
        };
        let filled = match self.check() {
            Ok(()) => self
                .fill_field(&mut into, r, field, Some((&ready.value, &sends)))
                .await
                .map(|_| ()),
            stopped => stopped,
        };
        let named = ready.reference().to_string();
        if filled.is_ok() {
            let framed = inside.is_some();
            let _ = self.this.update(self.cx, |p, cx| {
                p.agent_filled(page.0, full, &named);
                if framed {
                    p.agent_filled_in_frame(page.0, &origin, cx);
                }
            });
        }
        let said = filled.clone();
        workspace.update(self.cx, |ws, cx| ws.secret_filled(ready, said, cx));
        filled?;
        Self::text(match inside {
            Some(inside) => format!(
                "Trek filled the {field} field in the frame from {origin} (inside the page at {inside}) from {named}. You can't read it back; carry on with the sign-in."
            ),
            None => format!(
                "Trek filled the {field} field at {origin} from {named}. You can't read it back; carry on with the sign-in."
            ),
        })
    }

    /// Fill field `r` of `into` (`value`, and where else its form is sent, as the card said), or ask
    /// whether Trek could (none): the answer is then where else its form is sent, and `into`
    /// learns which document a frame holds, for the fill that follows.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    async fn fill_field(
        &mut self,
        into: &mut super::passwords::FillAt,
        r: &str,
        field: &str,
        value: Option<(&zeroize::Zeroizing<String>, &str)>,
    ) -> Result<String, String> {
        let page = &into.page.clone();
        let origin = &into.origin().to_string();
        let (before, rx) = self
            .this
            .update(self.cx, |p, cx| {
                let before = p.filled_password_in_front();
                (before, p.agent_fill(into, r, field, value, cx))
            })
            .map_err(gone)?;
        let said = self.recv(rx?, EVAL_WAIT).await.unwrap_or_default();
        // Any other answer, or none, and something may have gone in.
        let refused = [
            "sends", "moved", "scripted", "copied", "kind", "hidden", "none",
        ];
        if value.is_some() && refused.contains(&said.as_str()) {
            let _ = self
                .this
                .update(self.cx, |p, _| p.agent_fill_refused(page, before));
        }
        if let Some(rest) = said.strip_prefix("ok") {
            // A frame says which document it is (`ok#<born>`): the fill is held to it.
            let sends = match rest.strip_prefix('#') {
                Some(rest) => {
                    let (born, sends) = rest.split_once(' ').unwrap_or((rest, ""));
                    into.born = born.to_string();
                    sends
                }
                None => rest,
            };
            return Ok(sends.trim().to_string());
        }
        // The field as the agent wrote it: a frame's ref, not that frame's own word for it.
        let shown = match &into.frame {
            Some(f) => format!("f{}{r}", f.n),
            None => r.to_string(),
        };
        match (said.as_str(), field) {
            ("filled", _) => Ok(String::new()),
            ("sends", _) => Err(format!("The form {shown} is in goes to another site than it did when the user was asked, so nothing was filled.")),
            ("cleared", _) => Err(format!("Trek put it in {shown}, and the page emptied the field. Take a browser_snapshot to see what the page wants, or ask the user to sign in themselves.")),
            ("moved", _) if into.frame.is_some() => Err(format!("The frame isn't at {origin} any more, so nothing was filled. Take a browser_snapshot for what is there now.")),
            ("moved", _) => Err(format!("The page isn't at {origin} any more, so nothing was filled.")),
            ("scripted", _) => Err("An agent ran a script in this page, so Trek won't fill a sign-in into it until it reloads. Reload it (browser_reload), then ask again.".into()),
            ("copied", _) => Err(format!("More than one element on the page is {shown} now. Take a browser_snapshot and use the field's new ref.")),
            ("kind", "password") => Err(format!("{shown} isn't a password field, and Trek fills a password into nothing else.")),
            ("kind", "otp") => Err(format!("{shown} doesn't say it takes a one-time code, so Trek won't fill one there.")),
            ("kind", _) => Err(format!("{shown} isn't a sign-in's user name field, so Trek won't fill one there.")),
            ("hidden", _) => Err(format!("{shown} can't be seen or typed in, so Trek won't fill it.")),
            ("none", _) if into.frame.is_some() => Err(format!("Trek found no field {shown} in that frame. Take a browser_snapshot for the latest refs.")),
            ("none", _) => Err(format!("Trek found no field {shown} in the page itself. Take a browser_snapshot for the latest refs; a field in a frame {}.", if cfg!(target_os = "linux") { "can't be filled" } else { "of the page's own site can't be filled (one in another site's frame can, by its ref)" })),
            _ => Err("The page didn't answer, so Trek can't say whether the field was filled. Take a browser_snapshot.".into()),
        }
    }

    async fn press(&mut self, key: &str, r: Option<&str>) -> Result<Value, String> {
        let key = core::parse_key(key)?;
        let aimed;
        let r = match r {
            Some(r) => {
                aimed = self.aim(r).await?;
                Some(aimed.as_str())
            }
            None => {
                self.aim_at_focus().await?;
                None
            }
        };
        let mut guard = Value::Null;
        let untrusted = self.untrusted();
        if core::press_asks(&key, untrusted) {
            // The key with its modifiers: Ctrl+Enter sends no form of its own (`A.probe`).
            let probe = self.page_js("probe", &[json!(r), key.clone()]).await?;
            self.approve("browser_press", &self.call.params.clone(), Some(&probe))
                .await?;
            guard = self.guard(&probe);
        }
        let (before, tabs) = (self.page()?, self.tab_ids()?);
        let _guard = self.guard_forms();
        let v = self.page_js("press", &[key, json!(r), guard]).await?;
        let after = self.aftermath(&before, &tabs).await?;
        Self::text(format!("{}.{after}", did(&v)))
    }

    async fn select(&mut self, r: &str, option: &str) -> Result<Value, String> {
        if option.is_empty() {
            return Err("Choose which option? Give its label or value.".into());
        }
        let r = &self.aim(r).await?;
        let v = self.page_js("select", &[json!(r), json!(option)]).await?;
        if v["custom"].as_bool() != Some(true) {
            return Self::text(format!("{}.", did(&v)));
        }
        // A list of the page's own: open it, then click the option once it's there.
        let what = v["describe"].as_str().unwrap_or("it").to_string();
        let (before, tabs) = (self.page()?, self.tab_ids()?);
        // A list of the page's own is opened and chosen from by clicks, and a click is asked
        // about like any other: what the page calls a drop-down may be a button that sends a
        // form away.
        self.checked_click(r).await?;
        let started = Instant::now();
        let option_ref = loop {
            let found = self.page_js("option", &[json!(option)]).await?;
            if let Some(o) = found["ref"].as_str() {
                // As its own document has it: the click is aimed there already.
                break core::split_ref(o).1;
            }
            if started.elapsed() > Duration::from_secs(3) {
                return Err(format!(
                    "Opened {what}, but no option {option:?} showed. Take a browser_snapshot to see what it offers."
                ));
            }
            self.sleep(Duration::from_millis(150)).await;
        };
        let clicked = self.checked_click(&option_ref).await?;
        let after = self.aftermath(&before, &tabs).await?;
        Self::text(format!(
            "Opened {what} and {}.{after}",
            lower_first(&did(&clicked))
        ))
    }

    async fn wait(&mut self) -> Result<Value, String> {
        let (wait, within) = core::parse_wait(&self.call.params)?;
        let started = Instant::now();
        if let Wait::For(d) = wait {
            while started.elapsed() < d {
                self.check()?;
                let left = d.saturating_sub(started.elapsed());
                self.sleep(left.min(Duration::from_millis(250))).await;
            }
            return Self::text(format!("Waited {} ms.", d.as_millis()));
        }
        let (args, what, gone) = match &wait {
            Wait::Text { text, gone } => (
                // Whether a password Trek filled is here: the page side then leaves every
                // field's value out of the text it matches (a show-password toggle unmasks one).
                [
                    json!(text),
                    Value::Null,
                    json!(gone),
                    json!(
                        self.this
                            .update(self.cx, |p, _| p.filled_password_in_front())
                            .unwrap_or(false)
                    ),
                ],
                format!("the text {text:?}"),
                *gone,
            ),
            Wait::Selector { selector, .. }
                if probes_field_values(selector)
                    && self
                        .this
                        .update(self.cx, |p, _| p.filled_password_in_front())
                        .unwrap_or(false) =>
            {
                return Err("This page holds a password Trek filled in for the user, so a wait can't test what fields hold. Wait for text, or for an element by anything but its value.".into());
            }
            Wait::Selector { selector, gone } => (
                [Value::Null, json!(selector), json!(gone), Value::Null],
                format!("an element matching {selector:?}"),
                *gone,
            ),
            Wait::For(_) => unreachable!(),
        };
        // A frame that's slow to answer is given what's left of the wait, not longer.
        self.limit = Some(started + within);
        loop {
            self.settle(Duration::from_secs(10), false).await?;
            let of = self.front()?;
            let v = self.page_js("check", &args).await?;
            let met = v["met"].as_bool() == Some(true);
            if self.met_in_frames(&args, gone, met, &of).await? {
                return Self::text(format!(
                    "{} after {:.1} s.",
                    if gone {
                        format!("Gone: {what}")
                    } else {
                        format!("Found {what}")
                    },
                    started.elapsed().as_secs_f32()
                ));
            }
            if started.elapsed() > within {
                // Gone from the page, and a frame never said: that isn't "still there".
                if let (true, true, Some(from)) = (gone, met, &self.silent) {
                    return Err(format!(
                        "Waited {:.0} s: {what} is gone from the page itself, but a frame {from} didn't answer, so Trek can't tell whether it's gone from there too.",
                        within.as_secs_f32()
                    ));
                }
                return Err(format!(
                    "Waited {:.0} s, and {what} {}.",
                    within.as_secs_f32(),
                    if gone {
                        "is still there"
                    } else {
                        "never showed"
                    }
                ));
            }
            self.sleep(Duration::from_millis(250)).await;
        }
    }

    /// What the page at `url` in front has that a script could press (`core::purchase_ask`).
    async fn for_sale(&mut self, url: &str) -> Value {
        if core::at_home(url) {
            return json!({ "page": url });
        }
        match self.page_js("buttons", &[]).await {
            Ok(v) => json!({ "page": url, "buttons": v["buttons"], "more": v["more"] }),
            // It can't be read: not the same as nothing for sale.
            Err(_) => json!({ "page": url, "more": true }),
        }
    }

    /// Whether tab `tab`'s page holds something Trek filled in, by the page's own account too; with
    /// `beside`, or another tab that a script in it could reach.
    async fn holds_a_fill(&mut self, tab: u64, beside: bool) -> bool {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            let asked = self
                .this
                .update(self.cx, |p, cx| p.password_held(tab, cx))
                .ok()
                .flatten();
            if let Some(rx) = asked
                && self.recv(rx, EVAL_WAIT).await.as_deref() == Some("filled")
            {
                return true;
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        let _ = tab;
        self.this
            .update(self.cx, |p, _| {
                p.filled_password_in_front() || beside && p.filled_password_beside()
            })
            .unwrap_or(false)
    }

    /// Run an agent's script in tab `tab`'s page, marked as having one in the same breath: the page
    /// there now may have come since the user was asked, and Trek fills nothing into it either.
    async fn run_marked(&mut self, tab: u64, js: String) -> Result<Value, String> {
        self.this
            .update(self.cx, |p, cx| {
                let _ = p.agent_script_mark(tab, cx);
            })
            .map_err(gone)?;
        self.run_js(js).await
    }

    async fn eval(&mut self, js: &str) -> Result<Value, String> {
        if js.trim().is_empty() {
            return Err("Run what? Give the script in js.".into());
        }
        // A page on its way out isn't the one to ask about.
        self.settle(Duration::from_secs(10), false).await?;
        let asked = self.page()?;
        // Before asking: a script that waits (or leaves a listener) could catch a password the
        // user fills in meanwhile, so that page is filled only after a reload from now on.
        self.this
            .update(self.cx, |p, cx| {
                let _ = p.agent_script_mark(asked.tab, cx);
            })
            .map_err(gone)?;
        let filled = self.holds_a_fill(asked.tab, true).await;
        let sold = self.for_sale(&asked.url).await;
        self.approve("browser_eval", &self.call.params.clone(), Some(&sold))
            .await?;
        let id = self
            .this
            .update(self.cx, |p, _| {
                p.agent.evals += 1;
                format!("x{}", p.agent.evals)
            })
            .map_err(gone)?;
        self.settle(Duration::from_secs(10), false).await?;
        // The user allowed a script in the page the card named: while it was up, that page may
        // have sent itself elsewhere, or another tab come to the front.
        let now = self.page()?;
        if !core::same_page((asked.tab, &asked.url), (now.tab, &now.url)) {
            return Err(format!(
                "The page in front changed while waiting ({} is in front now, not {}), so the script didn't run. Call browser_eval again for the page in front now.",
                now.url, asked.url
            ));
        }
        // What's there may be another page of that site by now, or have more on it: one that sells
        // is the user's to allow.
        let buys =
            |probe: &Value| core::purchase_ask("browser_eval", &Value::Null, Some(probe)).is_some();
        if !buys(&sold) && buys(&self.for_sale(&now.url).await) {
            return Err("The page changed while Trek was checking it, and something on it buys or pays now, so the script didn't run. Call browser_eval again, and Trek asks the user.".into());
        }
        // Nor is it the shop of a checkout the user opened meanwhile.
        let shopped = self
            .this
            .update(self.cx, |p, _| p.checkouts.been_at(&now.url))
            .unwrap_or(true);
        if shopped {
            return Err(super::checkout::THEIRS.into());
        }
        // Nor did it come to hold what Trek fills in since the user was asked (going back to it).
        if !filled && self.holds_a_fill(asked.tab, true).await {
            return Err(NOW_FILLED.into());
        }
        // An expression, or statements that return: whichever parses.
        let started = match self
            .run_marked(asked.tab, core::eval_script(&id, js, true))
            .await
        {
            Err(e) if e.contains("didn't run") => {
                self.run_marked(asked.tab, core::eval_script(&id, js, false))
                    .await
            }
            other => other,
        };
        if let Err(e) = started {
            return Err(if e.contains("didn't run") {
                "The script didn't run: it may not parse (write an expression, or statements that return a value).".into()
            } else {
                e
            });
        }
        let begun = Instant::now();
        loop {
            let v = self.run_js(core::take_script(&id)).await?;
            if let Some(value) = v["value"].as_str() {
                let value = if value.len() > 100_000 {
                    format!("{}… (cut at 100,000 characters)", clip_at(value, 100_000))
                } else {
                    value.to_string()
                };
                return Self::text(value);
            }
            if let Some(e) = v["error"].as_str() {
                return Err(format!("The script threw: {e}"));
            }
            if v["waiting"].as_bool() != Some(true) {
                return Err("The page went away before the script finished.".into());
            }
            if begun.elapsed() > Duration::from_secs(30) {
                return Err("The script's promise didn't settle within 30 s.".into());
            }
            self.sleep(Duration::from_millis(100)).await;
        }
    }

    /// The page's picture once the Browser is on screen, which a screenshot call brought it to:
    /// it shows within a few frames, unless the user's window is closed or minimised.
    async fn picture_once_shown(
        &mut self,
        of: Shown,
    ) -> Result<async_channel::Receiver<Result<Vec<u8>, String>>, String> {
        let started = Instant::now();
        loop {
            self.sleep(Duration::from_millis(100)).await;
            self.check()?;
            let rx = self
                .this
                .update(self.cx, |p, cx| -> Result<_, String> {
                    let tab = p.agent_tab()?;
                    if !p.shown_now().is(of) {
                        return Err(MOVED_ON.into());
                    }
                    let view = tab.view.read(cx);
                    Ok((p.visible && view.visible()).then(|| page_picture(view.raw())))
                })
                .map_err(gone)??;
            if let Some(rx) = rx {
                return Ok(rx);
            }
            if started.elapsed() > SHOWN_WAIT {
                return Err(NOT_SHOWN.into());
            }
        }
    }

    /// The tab in front and the document in it.
    fn shown(&mut self) -> Result<Shown, String> {
        self.this
            .update(self.cx, |p, _| p.shown_now())
            .map_err(gone)
    }

    /// A picture of the page in front, as decoded pixels: of `of`, which was checked, or none.
    async fn picture(&mut self, of: Shown) -> Result<image::RgbaImage, String> {
        self.check()?;
        let rx = self
            .this
            .update(self.cx, |p, cx| -> Result<_, String> {
                let tab = p.agent_tab()?;
                if !p.shown_now().is(of) {
                    return Err(MOVED_ON.into());
                }
                let view = tab.view.read(cx);
                Ok((p.visible && view.visible()).then(|| page_picture(view.raw())))
            })
            .map_err(gone)??;
        // A screenshot brings the Browser forward beside the chat (`Panels::browser_call`):
        // the page draws once it's on screen.
        let rx = match rx {
            Some(rx) => rx,
            None => self.picture_once_shown(of).await?,
        };
        let bytes = self
            .recv(rx, Duration::from_secs(10))
            .await
            .ok_or("The page didn't draw for the screenshot.")??;
        if !self.shown()?.is(of) {
            return Err(MOVED_ON.into());
        }
        self.cx
            .background_executor()
            .spawn(async move {
                image::load_from_memory(&bytes)
                    .map(|i| i.to_rgba8())
                    .map_err(|e| format!("The screenshot couldn't be read: {e}"))
            })
            .await
    }

    async fn screenshot(&mut self, full: bool) -> Result<Value, String> {
        let page = self.page()?;
        let filled = self.holds_a_fill(page.tab, false).await;
        self.approve(
            "browser_screenshot",
            &self.call.params.clone(),
            Some(&json!({ "page": page.url })),
        )
        .await?;
        self.settle(LOAD_WAIT, false).await?;
        // The page there by now may be one that holds what Trek filled in, which the user wasn't
        // asked about.
        let (now, of) = (self.page()?, self.shown()?);
        let asked = filled && now.tab == page.tab;
        if !asked && self.holds_a_fill(now.tab, false).await {
            return Err(NOW_FILLED.into());
        }
        let state = self.page_js("state", &[]).await?;
        let (view_w, view_h) = (
            state["width"].as_f64().unwrap_or(1.).max(1.),
            state["height"].as_f64().unwrap_or(1.).max(1.),
        );
        let page_h = state["page_height"].as_f64().unwrap_or(view_h);
        let first = self.picture(of).await?;
        let scale = first.width() as f64 / view_w;
        let mut covered = view_h;
        let image = if full && page_h > view_h + 1. {
            let start_y = state["y"].as_f64().unwrap_or(0.);
            let total = page_h.min(view_h * FULL_SCREENS as f64);
            let mut canvas = image::RgbaImage::new(first.width(), (total * scale).round() as u32);
            let mut y = 0.;
            while y < total {
                let at = self.page_js("scrollTo", &[json!(y)]).await?;
                self.sleep(Duration::from_millis(180)).await;
                let shot = self.picture(of).await?;
                let actual = at["y"].as_f64().unwrap_or(y);
                image::imageops::overlay(&mut canvas, &shot, 0, (actual * scale).round() as i64);
                y += view_h;
            }
            let _ = self.page_js("scrollTo", &[json!(start_y)]).await;
            covered = total;
            canvas
        } else {
            first
        };
        // Nor was anything filled in while it was taken.
        if !asked && self.holds_a_fill(now.tab, false).await {
            return Err(NOW_FILLED.into());
        }
        let n = self
            .this
            .update(self.cx, |p, _| {
                p.agent.shots += 1;
                p.agent.shots
            })
            .map_err(gone)?;
        let page = self.page()?;
        let dir = trek_core::paths::data_dir().join("browser-shots");
        let path = dir.join(format!("{}-{n}.png", std::process::id()));
        let out = path.clone();
        let (w, h) = self
            .cx
            .background_executor()
            .spawn(async move {
                let image = fit(image, full);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                image
                    .save_with_format(&out, image::ImageFormat::Png)
                    .map_err(|e| format!("The screenshot couldn't be saved: {e}"))?;
                Ok::<_, String>((image.width(), image.height()))
            })
            .await?;
        Ok(json!({
            "text": format!(
                "{} of {} ({}), {w}×{h} px{}.",
                if full { "The whole page" } else { "The view" },
                page.url,
                page.title,
                if full && covered < page_h { format!(" (the first {} screens of a longer page)", FULL_SCREENS) } else { String::new() }
            ),
            "image": path,
        }))
    }
}

/// A screenshot sized for a model: a view's longest side at most `SHOT_SIDE`, a full page at most
/// `FULL_WIDTH` wide and `FULL_HEIGHT` tall.
fn fit(image: image::RgbaImage, full: bool) -> image::RgbaImage {
    let (w, h) = (image.width() as f64, image.height() as f64);
    let k = if full {
        (FULL_WIDTH as f64 / w).min(FULL_HEIGHT as f64 / h)
    } else {
        SHOT_SIDE as f64 / w.max(h)
    };
    if k >= 1. {
        return image;
    }
    image::imageops::resize(
        &image,
        ((w * k).round() as u32).max(1),
        ((h * k).round() as u32).max(1),
        image::imageops::FilterType::Triangle,
    )
}

/// The page side's "did" line, or a stand-in.
fn did(v: &Value) -> String {
    v["did"].as_str().unwrap_or("Done").to_string()
}

/// Which site `frame` is from, for a sentence: "from https://id.example".
fn frame_from(frame: &Frame) -> String {
    match frame.origin.as_str() {
        "" => "with no site of its own".to_string(),
        origin => format!("from {origin}"),
    }
}

/// `s` up to `n` bytes, cut on a character.
fn clip_at(s: &str, n: usize) -> &str {
    let mut end = n.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

/// The page as the view draws it: TIFF from WebKit, PNG from WebView2 and WebKitGTK.
#[cfg(target_os = "macos")]
fn page_picture(wv: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
    use objc2_app_kit::NSImage;
    use objc2_foundation::NSError;
    use wry::WebViewExtMacOS as _;
    let (tx, rx) = async_channel::bounded(1);
    let done = block2::RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
        // SAFETY: WebKit hands a valid image or nil.
        let tiff = unsafe { image.as_ref() }
            .and_then(|i| i.TIFFRepresentation())
            .map(|d| d.to_vec());
        let _ = tx.try_send(tiff.ok_or_else(|| "WebKit took no picture of the page".to_string()));
    });
    // SAFETY: called on the main thread with a live view; WebKit copies the block.
    unsafe {
        wv.webview()
            .takeSnapshotWithConfiguration_completionHandler(None, &done)
    };
    rx
}

#[cfg(windows)]
fn page_picture(wv: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
    super::capture_png(wv)
}

#[cfg(target_os = "linux")]
fn page_picture(wv: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
    super::webkitgtk::capture_png(wv)
}

#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
fn page_picture(_: &wry::WebView) -> async_channel::Receiver<Result<Vec<u8>, String>> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = tx.try_send(Err("Screenshots of the page aren't available here.".into()));
    rx
}

/// Whether a wait's selector could test what a field holds: it names "value", or uses an
/// attribute selector or a `:has`-style pseudo-class. CSS escapes are undone first (`v\61lue` is
/// `value`), so spelling it differently doesn't get past this.
fn probes_field_values(selector: &str) -> bool {
    let mut plain = String::new();
    let mut chars = selector.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            plain.push(c);
            continue;
        }
        let mut hex = String::new();
        while hex.len() < 6 && chars.peek().is_some_and(char::is_ascii_hexdigit) {
            hex.extend(chars.next());
        }
        if hex.is_empty() {
            plain.extend(chars.next());
            continue;
        }
        if chars.peek().is_some_and(|c| c.is_ascii_whitespace()) {
            chars.next();
        }
        plain.push(
            u32::from_str_radix(&hex, 16)
                .ok()
                .and_then(char::from_u32)
                .unwrap_or('\u{fffd}'),
        );
    }
    let plain = plain.to_ascii_lowercase();
    plain.contains("value")
        || plain.contains('[')
        || [":has", ":is", ":where", ":not", ":matches"]
            .iter()
            .any(|p| plain.contains(p))
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: that would bring GPUI's `test` attribute over the standard one.
    use super::isolated::{self, Untrusted, held::Held};
    use super::{
        AgentCall, Driver, EVAL_WAIT, HandHolding, Host, Reply, Shown, TOOK_OVER, distrusted, fit,
        lower_first, probes_field_values, run_in_tab, starting,
    };
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    /// The Browser as `run_in_tab` sees it, with no pages: its tabs' marks, the one in front, a
    /// view whose DevTools calls wait for the test (`Held`), and what happens while a run waits.
    struct Tabs {
        front: u64,
        marks: BTreeMap<u64, Untrusted>,
        view: Held,
        /// What happens while a run waits for its answer. The wait then has what came by then:
        /// nothing, and it timed out.
        meanwhile: Option<Box<dyn FnOnce(&mut Tabs)>>,
        /// The mark the last script carried, as `Run::ran_in` keeps it.
        ran_in: Option<Untrusted>,
    }

    impl Tabs {
        fn new() -> Self {
            Tabs {
                front: 1,
                marks: [1, 2].map(|id| (id, Untrusted::default())).into(),
                view: Held::default(),
                meanwhile: None,
                ran_in: None,
            }
        }

        /// Whether every click, type and press in tab `id` asks the user (`approve`).
        fn asks(&self, id: u64) -> bool {
            self.marks.get(&id).is_some_and(Untrusted::get)
        }
    }

    impl Host for Tabs {
        fn agent_tab(&mut self) -> Result<(u64, Untrusted), String> {
            let mark = self.marks.get(&self.front).ok_or("no tab")?;
            Ok((self.front, mark.clone()))
        }

        fn eval_in(
            &mut self,
            tab: u64,
            ours: &str,
            pages: &str,
            untrusted: Untrusted,
            done: isolated::Done,
        ) -> Result<(), String> {
            assert!(self.marks.contains_key(&tab));
            self.ran_in = Some(untrusted.clone());
            isolated::eval_on(&self.view, ours, pages, Some(untrusted), done);
            Ok(())
        }

        async fn wait_for(
            &mut self,
            rx: async_channel::Receiver<String>,
            within: Duration,
        ) -> Option<String> {
            assert_eq!(within, EVAL_WAIT);
            if let Some(meanwhile) = self.meanwhile.take() {
                meanwhile(self);
            }
            rx.try_recv().ok()
        }
    }

    /// What `run` comes to: it waits on nothing but `Tabs::wait_for`, which never waits.
    fn now<T>(run: impl Future<Output = T>) -> T {
        use std::task::{Context, Poll, Waker};
        let mut run = std::pin::pin!(run);
        match run.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(out) => out,
            Poll::Pending => panic!("the run waited on something else"),
        }
    }

    #[test]
    fn a_fallback_after_the_wait_gave_up_still_marks_the_tab() {
        let mut tabs = Tabs::new();
        let out = now(run_in_tab(&mut tabs, "ours()", "pages()"));
        let e = out.expect_err("nothing answered within the wait");
        assert!(e.contains("didn't answer in time"), "{e}");
        assert!(!tabs.asks(1), "nothing has run in the page's own world yet");
        // The protocol fails after the wait: the script runs in the page's own world now.
        tabs.view.answer("Page.getFrameTree", None);
        assert!(tabs.asks(1), "its tab asks about every action from now on");
        assert!(!tabs.asks(2));
        tabs.view.page_answers("pages()", "\"{}\"");
        assert!(tabs.asks(1));
    }

    #[test]
    fn a_fallback_marks_the_tab_it_ran_in_not_the_one_in_front() {
        let mut tabs = Tabs::new();
        tabs.meanwhile = Some(Box::new(|tabs| {
            // Another tab comes to the front, then Trek's world isn't made in the first, and
            // the page there answers from its own.
            tabs.front = 2;
            let tree = json!({ "frameTree": { "frame": { "id": "F1" } } });
            tabs.view.answer("Page.getFrameTree", Some(tree));
            tabs.view.answer("Page.createIsolatedWorld", None);
            tabs.view.page_answers("pages()", "\"{\\\"ok\\\":true}\"");
        }));
        let out = now(run_in_tab(&mut tabs, "ours()", "pages()"));
        assert_eq!(out, Ok(json!({ "ok": true })));
        assert!(tabs.asks(1), "the tab the script ran in");
        assert!(!tabs.asks(2), "not the one in front when the wait ended");
        // Late, after the wait gave up, it's the same.
        let mut tabs = Tabs::new();
        let _ = now(run_in_tab(&mut tabs, "ours()", "pages()"));
        tabs.front = 2;
        tabs.view.answer("Page.getFrameTree", None);
        assert!(tabs.asks(1));
        assert!(!tabs.asks(2));
    }

    #[test]
    fn a_probe_from_a_marked_tab_is_distrusted_with_another_in_front() {
        let mut tabs = Tabs::new();
        tabs.meanwhile = Some(Box::new(|tabs| {
            // The probe runs in the page's own world of tab 1, which answers; tab 2 comes to
            // the front before the question.
            tabs.view.answer("Page.getFrameTree", None);
            tabs.view
                .page_answers("pages()", r#""{\"describe\":\"Next\"}""#);
            tabs.front = 2;
        }));
        let probe = now(run_in_tab(&mut tabs, "ours()", "pages()"));
        assert_eq!(probe, Ok(json!({ "describe": "Next" })));
        let in_front = tabs.asks(tabs.front);
        assert!(!in_front, "the tab in front now isn't marked");
        assert!(
            distrusted(in_front, tabs.ran_in.as_ref()),
            "the probe's own tab is"
        );
        // A probe from Trek's own world, in a tab that isn't marked, is trusted.
        assert!(!distrusted(false, Some(&Untrusted::default())));
        assert!(!distrusted(false, None));
    }

    #[test]
    fn a_picture_is_of_the_page_that_was_checked() {
        let page = |tab, document| Shown { tab, document };
        let checked = page(1, Some(7));
        assert!(page(1, Some(7)).is(checked));
        // Another tab, and another document in this one.
        assert!(!page(2, Some(7)).is(checked));
        assert!(!page(1, Some(8)).is(checked));
        // One that only now says which it is: what Trek filled is asked about again after.
        assert!(page(1, Some(7)).is(page(1, None)));
        assert!(!page(2, None).is(page(1, None)));
    }

    fn call(thread: &str, turn: Option<Instant>) -> (AgentCall, async_channel::Receiver<Reply>) {
        let (tx, rx) = async_channel::unbounded();
        (
            AgentCall::new(
                thread.into(),
                "T".into(),
                "browser_tabs".into(),
                json!({}),
                HandHolding::Auto,
                turn,
                true,
                tx,
            ),
            rx,
        )
    }

    #[test]
    fn every_call_is_answered_even_when_dropped() {
        let (c, rx) = call("a", None);
        c.answer(Ok(json!({"text": "ok"})));
        assert_eq!(
            rx.try_recv().unwrap(),
            Reply::Done(Ok(json!({"text": "ok"})))
        );
        assert!(rx.try_recv().is_err(), "once");
        let (c, rx) = call("a", None);
        drop(c);
        match rx.try_recv().unwrap() {
            Reply::Done(Err(e)) => assert!(e.contains("didn't get to this call"), "{e}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn taking_over_stops_the_turn_not_the_next() {
        let mut d = Driver::default();
        let turn = Some(Instant::now());
        d.taken.insert("a".into(), turn);
        let (same, _rx) = call("a", turn);
        assert_eq!(d.refused(&same).as_deref(), Some(TOOK_OVER));
        let (other, _rx) = call("b", turn);
        assert_eq!(
            d.refused(&other),
            None,
            "another thread's agent wasn't stopped"
        );
        let (next, _rx) = call("a", Some(Instant::now() + Duration::from_secs(1)));
        assert_eq!(d.refused(&next), None, "its next turn may use it");
        assert!(!d.taken_over());
    }

    #[test]
    fn screenshots_fit_a_model() {
        let big = image::RgbaImage::new(3200, 2000);
        let v = fit(big.clone(), false);
        assert_eq!((v.width(), v.height()), (1568, 980));
        let tall = image::RgbaImage::new(1600, 20_000);
        let f = fit(tall, true);
        assert_eq!((f.width(), f.height()), (640, 8000));
        let small = image::RgbaImage::new(800, 600);
        assert_eq!(fit(small, false).dimensions(), (800, 600));
    }

    #[test]
    fn the_strip_says_what_is_starting() {
        assert_eq!(starting("browser_click"), "Clicking…");
        assert_eq!(starting("browser_switch"), "Working with tabs…");
        assert_eq!(lower_first("Clicked option \"B\""), "clicked option \"B\"");
    }

    #[test]
    fn a_wait_selector_that_could_read_a_value_is_seen_through_escapes() {
        for s in [
            "input[value^=a]",
            "input[v\\61lue^=a]",
            "input[\\76 alue^=a]",
            "form:has(input:checked)",
            "form:IS(input)",
            "#a:not(.b)",
            ".v\\61lue",
        ] {
            assert!(probes_field_values(s), "{s}");
        }
        for s in ["#done", "button.primary", "div > p.note"] {
            assert!(!probes_field_values(s), "{s}");
        }
    }
}
