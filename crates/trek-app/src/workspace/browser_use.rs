//! Browser use, the workspace's part: the `trek-browser` server every session gets, its calls
//! (over Trek's local channel, as the sub-agent tools' are) handed to the main window's Browser
//! tool (`panels::browser::AgentCall`), and the approvals those calls ask for, which show on the
//! thread's approval card like an agent's own (`browser_ask`; `respond` answers them here).

use super::{Mode, PendingPermission, Workspace, WorkspaceEvent};
use crate::ipc::{Call, Reply};
use crate::panels::browser::AgentCall;
use gpui_kit::Context;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use trek_agents::{Decision, McpServer};
use trek_core::RunState;
use trek_i18n::Said;

/// How long a browser tool call may take: an approval waits for the user.
const TOOL_TIMEOUT_SECS: u64 = 1200;

/// Approval requests Trek's Browser raised: their ids start so, which keeps them apart from an
/// agent's own.
const ASK_PREFIX: &str = "trek-browser-ask-";

/// The answer each approval waits for, by its request id.
static ASKS: LazyLock<Mutex<HashMap<String, async_channel::Sender<Decision>>>> =
    LazyLock::new(Default::default);

/// Trek's browser server, for a session with the channel environment `env`.
pub(super) fn server(bin: String, env: Vec<(String, String)>) -> McpServer {
    McpServer {
        tool_timeout_secs: Some(TOOL_TIMEOUT_SECS),
        ..McpServer::stdio(trek_ipc::browser::SERVER, bin, vec!["browser".into()], env)
    }
}

/// Those of them that are asked every time, whatever the thread's access (a passkey): no
/// change of level answers one for the user.
const EACH_TIME_PREFIX: &str = "trek-browser-ask-each-time-";

/// Whether approval `request_id` is one of the Browser's that only the user's own answer
/// settles, at any access level.
pub(super) fn asks_each_time(request_id: &str) -> bool {
    request_id.starts_with(EACH_TIME_PREFIX)
}

/// Those asked every time that may never be allowed for the rest of the session either (an App
/// Store Connect release): every call needs its own yes. A passkey can still be allowed for the
/// session. They're asked every time too, so the id starts with `EACH_TIME_PREFIX`.
const NO_SESSION_PREFIX: &str = "trek-browser-ask-each-time-no-session-";

/// A bot's call that reaches outside (`super::bot_access`): asked every time, never for the
/// session, with its own reason on the card.
pub(super) const BOT_PREFIX: &str = "trek-browser-ask-each-time-no-session-bot-";

/// A bot's call to send something in the owner's name: answered on the Mac or the phone only,
/// never from a chat app's buttons.
pub(super) const BOT_SEND_PREFIX: &str = "trek-browser-ask-each-time-no-session-bot-send-";

/// What Muse asks to have done in Trek (`super::muse_control`): as a bot's sending, with words
/// of its own on the card.
pub(super) const MUSE_PREFIX: &str = "trek-browser-ask-each-time-no-session-bot-send-muse-";

/// Its message to one thread, the only thing it asks that a yes can be for an hour of.
pub(super) const MUSE_HOUR_PREFIX: &str =
    "trek-browser-ask-each-time-no-session-bot-send-muse-hour-";

/// Whether approval `request_id` may be answered only on the Mac or the phone.
pub(crate) fn mac_and_phone_only(request_id: &str) -> bool {
    request_id.starts_with(BOT_SEND_PREFIX)
        || super::secret_use::is_card(request_id)
        || super::server_asks::is_ask(request_id)
}

/// Whether approval `request_id` is a bot's call to send, submit, delete, spend or share.
pub(super) fn is_bot_ask(request_id: &str) -> bool {
    request_id.starts_with(BOT_PREFIX)
}

/// Whether approval `request_id` may not be allowed for the rest of the session.
pub(super) fn never_for_session(request_id: &str) -> bool {
    request_id.starts_with(NO_SESSION_PREFIX) && !request_id.starts_with(MUSE_HOUR_PREFIX)
}

/// Whether approval `request_id` is the Browser's own (typing a password, sending a form
/// elsewhere…), which only the user answers.
pub(super) fn is_ask(request_id: &str) -> bool {
    request_id.starts_with(ASK_PREFIX)
}

/// The user answered approval `request_id`: whether it was the Browser's (and is now answered).
pub(super) fn answered(request_id: &str, decision: Decision) -> bool {
    if !request_id.starts_with(ASK_PREFIX) {
        return false;
    }
    if let Some(tx) = ASKS.lock().unwrap().remove(request_id) {
        let _ = tx.try_send(decision);
    }
    true
}

impl Workspace {
    /// Whether sessions get Trek's browser tools: on in settings. Every platform has a Browser to
    /// drive (WebView2, WKWebView, WebKitGTK); where it can't be made (Linux on native Wayland,
    /// no WebKitGTK) a call says so.
    pub(super) fn browser_tools(&self) -> bool {
        self.settings.tools.browser
    }

    /// A browser tool call from `call.thread`'s agent: to the main window's Browser.
    pub(super) fn browser_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let Some(thread) = self.thread(&call.thread) else {
            let _ = call.reply.try_send(Reply::Done(Err(
                "This thread isn't in Trek any more.".into()
            )));
            return;
        };
        if !self.browser_tools() {
            let _ = call.reply.try_send(Reply::Done(Err(
                "Browser tools are off in Trek's settings (Tools).".into(),
            )));
            return;
        }
        if self.main_window.is_none() {
            let _ = call.reply.try_send(Reply::Done(Err(
                "Trek's main window is closed, and the Browser is in it: ask the user to open it."
                    .into(),
            )));
            return;
        }
        // Like the Simulator: it comes forward for the thread the user is looking at.
        let follow = self.settings.tools.browser_follow
            && self.mode == Mode::Agents
            && self.in_main(&call.thread);
        let bot = self.thread_bot(&call.thread);
        let mut agent = AgentCall::new(
            call.thread.clone(),
            if thread.title.trim().is_empty() {
                "A thread".to_string()
            } else {
                thread.title.clone()
            },
            call.method,
            call.params,
            // A bot's is its own, whatever level its thread was made at.
            bot.as_ref()
                .map_or(thread.hand_holding, |b| b.access.level()),
            self.live.get(&call.thread).and_then(|l| l.turn_started),
            follow,
            call.reply,
        );
        // A Trek bot's thread browses in its own profile: its sign-ins are its own.
        agent.profile = self.bot_of_thread(&call.thread);
        agent.held = bot.is_some_and(|b| b.asks_all);
        cx.emit(WorkspaceEvent::BrowserUse(std::rc::Rc::new(
            std::cell::RefCell::new(Some(agent)),
        )));
    }

    /// Ask the user, on `thread`'s approval card, whether its agent may do what `title` says:
    /// the request's id, and where the answer comes.
    pub fn browser_ask(
        &mut self,
        thread: &str,
        title: impl Into<Said>,
        detail: impl Into<Said>,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        self.browser_ask_as(ASK_PREFIX, thread, title, detail, cx)
    }

    /// `browser_ask` for what is asked every time (a passkey): raising the thread to Full
    /// access with the card up doesn't answer it.
    pub fn browser_ask_each_time(
        &mut self,
        thread: &str,
        title: impl Into<Said>,
        detail: impl Into<Said>,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        self.browser_ask_as(EACH_TIME_PREFIX, thread, title, detail, cx)
    }

    /// `browser_ask_each_time` for what each call needs its own yes for (an App Store Connect
    /// release): no "allow for this session" on the Mac or the phone.
    pub fn browser_ask_every_call(
        &mut self,
        thread: &str,
        title: impl Into<Said>,
        detail: impl Into<Said>,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        self.browser_ask_as(NO_SESSION_PREFIX, thread, title, detail, cx)
    }

    /// `browser_ask_every_call` for what a held bot would tell a site: answered where its sending
    /// is, on the Mac or the phone, never in a chat the bot is in.
    pub fn browser_ask_for_bot(
        &mut self,
        thread: &str,
        title: impl Into<Said>,
        detail: impl Into<Said>,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        self.browser_ask_as(BOT_SEND_PREFIX, thread, title, detail, cx)
    }

    /// Whether `thread`'s agent is in a turn now.
    pub fn browser_turn_running(&self, thread: &str) -> bool {
        self.live
            .get(thread)
            .is_some_and(|l| l.turn_started.is_some())
    }

    pub(super) fn browser_ask_as(
        &mut self,
        prefix: &str,
        thread: &str,
        title: impl Into<Said>,
        detail: impl Into<Said>,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        self.browser_ask_card(prefix, thread, title, detail, false, cx)
    }

    /// `browser_ask_as`, for a card that may be up with no turn under it (`after_turn`): one
    /// that ends leaves it.
    pub(super) fn browser_ask_card(
        &mut self,
        prefix: &str,
        thread: &str,
        title: impl Into<Said>,
        detail: impl Into<Said>,
        after_turn: bool,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        let id = super::permission_requests::new_id(prefix);
        let (tx, rx) = async_channel::bounded(1);
        let Some(live) = self.live.get_mut(thread) else {
            let _ = tx.try_send(Decision::Deny);
            return (id, rx);
        };
        ASKS.lock().unwrap().insert(id.clone(), tx);
        let (title, detail) = (title.into(), detail.into());
        let why = super::attention::Why::asking(title.clone(), detail.clone(), None);
        live.ask(PendingPermission {
            request_id: id.clone(),
            title,
            detail,
            prompt: None,
            after_turn,
            call: None,
        });
        live.revision += 1;
        self.mutate_thread(thread, cx, |t| t.run_state = RunState::NeedsYou);
        let name = self
            .thread(thread)
            .map(|t| t.title.as_str())
            .unwrap_or_default();
        let message = why.alert(name);
        cx.emit(WorkspaceEvent::Attention {
            message: message.into(),
            thread: thread.to_string(),
            button: None,
        });
        cx.notify();
        (id, rx)
    }

    /// Whether approval `request` is still on `thread`'s card (a turn that ends takes its card
    /// with it).
    pub fn browser_ask_pending(&self, thread: &str, request: &str) -> bool {
        self.live
            .get(thread)
            .is_some_and(|l| l.permissions.iter().any(|p| p.request_id == request))
    }

    /// The Browser no longer waits on approval `request`: off the card, and the thread back at
    /// work (it's still in its turn) unless something else waits on the user.
    pub fn browser_withdraw(&mut self, thread: &str, request: &str, cx: &mut Context<Self>) {
        ASKS.lock().unwrap().remove(request);
        let Some(live) = self.live.get_mut(thread) else {
            return;
        };
        let had = live.permissions.iter().any(|p| p.request_id == request);
        live.settle_prompt(request);
        live.revision += 1;
        let (waiting, running) = (!live.permissions.is_empty(), live.turn_started.is_some());
        if had && !waiting {
            let state = if running {
                RunState::Working
            } else {
                RunState::Idle
            };
            self.mutate_thread(thread, cx, |t| t.run_state = state);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_browsers_own_requests_are_answered_here() {
        assert!(!answered("toolu_123", Decision::Allow), "an agent's own");
        let (tx, rx) = async_channel::bounded(1);
        let id = format!("{ASK_PREFIX}test-1");
        ASKS.lock().unwrap().insert(id.clone(), tx);
        assert!(answered(&id, Decision::AllowForSession));
        assert_eq!(rx.try_recv().unwrap(), Decision::AllowForSession);
        // Withdrawn already: still the Browser's, nothing to send.
        assert!(answered(&id, Decision::Deny));
    }

    #[test]
    fn what_is_asked_every_time_is_the_browsers_own_and_marked() {
        let id = format!("{EACH_TIME_PREFIX}7");
        assert!(is_ask(&id), "answered in Trek, like the rest");
        assert!(asks_each_time(&id));
        assert!(!asks_each_time(&format!("{ASK_PREFIX}7")));
        assert!(!asks_each_time("toolu_123"));
        // A passkey may still be allowed for the session; what asks every call may not.
        assert!(!never_for_session(&id));
        let every_call = format!("{NO_SESSION_PREFIX}8");
        assert!(is_ask(&every_call) && asks_each_time(&every_call));
        let send = format!("{BOT_SEND_PREFIX}9");
        assert!(is_bot_ask(&send) && never_for_session(&send) && mac_and_phone_only(&send));
        assert!(!mac_and_phone_only(&format!("{BOT_PREFIX}9")));
        let bot = format!("{BOT_PREFIX}9");
        assert!(
            is_bot_ask(&bot) && never_for_session(&bot) && asks_each_time(&bot) && is_ask(&bot)
        );
        assert!(!is_bot_ask(&every_call));
        assert!(never_for_session(&every_call));
    }

    #[test]
    fn the_server_runs_trek_mcp_browser_with_time_for_an_approval() {
        let s = server(
            "/x/trek-mcp".into(),
            vec![("TREK_IPC_SESSION".into(), "k".into())],
        );
        assert_eq!(s.name, "trek-browser");
        assert_eq!(s.tool_timeout_secs, Some(TOOL_TIMEOUT_SECS));
        match &s.transport {
            trek_agents::McpTransport::Stdio { args, env, .. } => {
                assert_eq!(args, &["browser".to_string()]);
                assert_eq!(env[0].1, "k");
            }
            other => panic!("{other:?}"),
        }
    }
}
