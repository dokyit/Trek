//! Sub-agents. An agent in Trek hands work to another agent and model through Trek's
//! orchestration tools (`trek-mcp orchestrate` → `ipc` → `handle_call`). Each sub-agent is a
//! thread of its own whose `parent_id` is the thread that asked: it runs in its parent's folder,
//! stays out of the inbox, shows as a row in its parent's transcript, and reports back with its
//! last message: to a caller still waiting, else in a message that wakes the parent.
//!
//! A report that's due goes in the store until the parent has it (`Store::hold_report`), so a
//! relaunch still delivers it; a parent free to take it gets it within `GATHER`, together with
//! any that came in alongside. While it waits on sub-agents (Trek's, or its agent's own working
//! in the background), a parent counts as working (`Workspace::waiting`).

use super::Workspace;
use crate::ipc::{Call, Reply};
use gpui_kit::{Context, Task};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::time::Duration;
use trek_agents::{AgentEvent, Command, Decision, McpServer, McpTransport};
use trek_core::catalog;
use trek_core::google::{self, Driver};
use trek_core::limit::LimitScope;
use trek_core::orchestrate::{
    self as orch, MAX_DEPTH, MAX_PER_REQUEST, MAX_RUNNING, Mode, Outcome, Report,
};
use trek_core::queue::Queued;
use trek_core::store::{Item, Thread, ToolStatus, now_ms};
use trek_core::{AgentId, Effort, HandHolding, RunState};
use trek_i18n::{Said, said};

/// What Trek keeps about a sub-agent it started this run.
pub struct Delegation {
    pub parent: String,
    pub mode: Mode,
    /// The plan it offered, advising in plan mode: that's its advice.
    plan: Option<String>,
    /// Calls waiting for its answer (`delegate_task` or `task_result` with `wait`).
    waiters: Vec<async_channel::Sender<Reply>>,
    /// Stopped on its parent's behalf (Stop, `cancel_task`, archiving): its end isn't news.
    cancelled: bool,
    /// How it ended, once it has. Later turns (the user carrying on in it) don't report again.
    pub outcome: Option<Outcome>,
    /// When it began its current stretch of work (ms, on `Workspace::now`): when it started, or
    /// when it took its task back up after a usage limit.
    since: i64,
    /// Time it worked before a usage limit paused it (ms): the pause itself doesn't count.
    worked: i64,
    /// When it ended (ms): how long it ran doesn't change when the user carries on in it.
    ended: Option<i64>,
    /// It failed at a usage limit and its thread is paused until the limit resets: resumed, it
    /// takes its task back up and reports again (`task_resumed`).
    limited: bool,
    /// Ends it for good if it hasn't stopped within `STOP_GRACE` of being asked to.
    _stop: Option<Task<()>>,
}

impl Delegation {
    /// Stopped on its parent's behalf.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

/// Where a sub-agent stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Running,
    /// Waiting on the user (an approval, working with its parent's access level).
    NeedsYou,
    Done,
    Failed,
    Cancelled,
}

impl TaskState {
    pub fn label(self) -> Said {
        match self {
            TaskState::Running => said!("task-running"),
            TaskState::NeedsYou => said!("task-needs-you"),
            TaskState::Done => said!("task-done"),
            TaskState::Failed => said!("mark-failed"),
            TaskState::Cancelled => said!("notice-stopped"),
        }
    }

    fn key(self) -> &'static str {
        match self {
            TaskState::Running => "running",
            TaskState::NeedsYou => "needs_approval",
            TaskState::Done => "done",
            TaskState::Failed => "failed",
            TaskState::Cancelled => "cancelled",
        }
    }

    pub fn live(self) -> bool {
        matches!(self, TaskState::Running | TaskState::NeedsYou)
    }
}

/// How long Stop gives a sub-agent to end its turn before its session is shut down.
const STOP_GRACE: Duration = Duration::from_secs(5);
/// Trek's computer-use server, as sessions name it.
pub const COMPUTER_SERVER: &str = "trek-computer";
/// Trek's tool servers that wait for a screen by themselves, and so ask Trek whether the user has
/// written meanwhile (`trek_ipc::UserWrote`).
const WAITING_SERVERS: [&str; 3] = [
    COMPUTER_SERVER,
    "trek-simulator",
    trek_core::android::SERVER,
];
/// The per-call limit Codex and Claude get for Trek's orchestration tools: longer than the
/// longest wait.
const TOOL_TIMEOUT_SECS: u64 = 1900;
/// The longest an ACP agent's call waits for a sub-agent. ACP gives Trek no way to set an MCP
/// call's time limit, and clients commonly give up after a minute; past this the call returns
/// "running", and the answer comes in a wake-up message instead.
const ACP_WAIT: Duration = Duration::from_secs(50);
/// How long a report waits for others before it wakes its parent: sub-agents that finish
/// together wake it once, with all their answers. Longer in tests: on a loaded CI runner, two
/// mock sub-agents started together can finish a few hundred milliseconds apart.
const GATHER: Duration = Duration::from_millis(if cfg!(any(test, feature = "test-support")) {
    600
} else {
    120
});
/// After a launch, reports held from before it wait this long: Trek finds its feet first.
const LAUNCH_WAKE: Duration = Duration::from_secs(if cfg!(any(test, feature = "test-support")) {
    0
} else {
    3
});
/// How long a sub-agent whose agent's own sub-agents have all ended gets to take the turn their
/// reports start (Claude Code takes it within a second) before it's taken to be done without it.
const SELF_TURN_GRACE: Duration = Duration::from_secs(15);

/// A sub-agent as Stop names it: Trek's own by its thread, an agent's own by the agent's id for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Helper {
    Trek(String),
    Own(String),
}

/// Something a thread waits on: a sub-agent at work for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Waited {
    /// Whose logo it wears.
    pub agent: AgentId,
    /// "Sol: Review the cache", or the task an agent's own sub-agent was given.
    pub name: String,
    /// The model it runs ("Sol"), for one Trek runs: `None` for the agent's own.
    pub model: Option<String>,
    /// How long it has been at it.
    pub elapsed: Duration,
}

/// "Waiting on Sol", "Waiting on Sol and Opus 5.5", "Waiting on 3 sub-agents": who `waited` are,
/// by model for Trek's own and counted for an agent's.
pub fn waiting_label(waited: &[Waited]) -> Said {
    let mut models: Vec<&str> = vec![];
    for m in waited.iter().filter_map(|w| w.model.as_deref()) {
        if !models.contains(&m) {
            models.push(m);
        }
    }
    let theirs = waited.iter().filter(|w| w.model.is_none()).count();
    match (models.as_slice(), theirs) {
        ([], 0) => Said::default(),
        ([one], 0) if waited.len() == 1 => said!("waiting-on-one", model = *one),
        ([a, b], 0) if waited.len() == 2 => said!("waiting-on-two", model = *a, other = *b),
        ([one], 1) if waited.len() == 2 => said!("waiting-on-mixed", model = *one),
        _ => said!("waiting-on-count", count = waited.len()),
    }
}

impl Workspace {
    /// Open Trek's end of the orchestration tools. Without it, sessions just don't get them.
    pub(super) fn start_ipc(&mut self, cx: &mut Context<Self>) {
        match crate::ipc::IpcServer::start(&trek_core::paths::data_dir().join("ipc")) {
            Ok((server, calls)) => {
                self.ipc = Some(server);
                self.start_server_asks(cx);
                self._ipc_calls = Some(cx.spawn(async move |this, cx| {
                    while let Ok(call) = calls.recv().await {
                        if this.update(cx, |ws, cx| ws.handle_call(call, cx)).is_err() {
                            break;
                        }
                    }
                }));
            }
            Err(e) => tracing::warn!("sub-agent tools are off this run: {e}"),
        }
    }

    /// MCP servers for a new session of `agent` in `thread` (`None`: a draft's, warmed up before
    /// its thread exists): `mcp_servers`, plus Trek's orchestration and browser tools with a
    /// session key of their own. Background computer use gets the same key, to tell Trek what it's doing (for its
    /// picture-in-picture window). Returns the key too, to name the session's thread and to
    /// retire it.
    ///
    /// The session's channel (`ipc.env`: where Trek listens, its token, the key) goes only to
    /// servers Trek built here, never to one of the user's, whatever it's named or set to.
    pub fn session_mcp(
        &mut self,
        agent: &AgentId,
        thread: Option<&str>,
    ) -> (Vec<McpServer>, Option<String>) {
        // A bot's thread has what its access gives it (`super::bot_access`), and no more.
        let bot = thread.and_then(|t| self.thread_bot(t)).map(|b| b.access);
        let mut servers = self.own_mcp_servers();
        if let Some(a) = &bot {
            servers.retain(|s| {
                trek_core::bots::access::is_trek_tool(&s.name)
                    && a.has(trek_core::bots::access::Conn::named(&s.name))
            });
            // Nor does its Computer use reach Messages, a terminal and the rest of `KEPT_OFF`. On a
            // Mac it works in one window behind, whatever the owner's setting: in front, its
            // picture of the whole screen and its keys would take them in.
            for s in servers.iter_mut().filter(|s| s.name == COMPUTER_SERVER) {
                if let McpTransport::Stdio { env, .. } = &mut s.transport {
                    env.retain(|(k, _)| k != trek_ipc::ENV_COMPUTER_MODE);
                    env.extend(super::trek_mcp_env(
                        "computer",
                        true,
                        crate::words::is_windows(),
                    ));
                    env.push((
                        trek_ipc::ENV_COMPUTER_KEEP_OFF.to_string(),
                        super::bot_access::KEPT_OFF.clone(),
                    ));
                }
            }
        }
        let own = servers.len();
        // The mock talks to Trek itself; a real agent needs the server binary.
        let mock = matches!(agent, AgentId::Direct(p) if p == catalog::MOCK_PROVIDER);
        let bin = super::trek_mcp_binary();
        // Trek's tool server as a command, for the user's servers it stands in front of.
        let trek_mcp = match (&bin, mock) {
            (Some(bin), _) => Some(bin.display().to_string()),
            (None, true) => Some("trek-mcp".to_string()),
            (None, false) => None,
        };
        let mut theirs = self.session_user_servers(trek_mcp.as_deref());
        // A bot's are only those it was given, each with Trek in front of it to read its calls.
        if let Some(a) = &bot {
            theirs.retain(|s| trek_mcp.is_some() && a.has(self.conn(&s.name)));
        }
        // The remote ones that go through Trek (signed in from it, or with tools off; all of a
        // bot's): each is swapped for `trek-mcp remote` below, once the session has a channel.
        let through_trek: Vec<String> = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .filter(|s| {
                trek_mcp.is_some() && s.is_http() && (bot.is_some() || s.goes_through_trek())
            })
            .map(|s| s.name.clone())
            .filter(|name| theirs.iter().any(|s| &s.name == name))
            .collect();
        // A bot's that run as a command: through `trek-mcp filter --guard`, which asks Trek.
        let guarded: Vec<String> = match bot {
            Some(_) => theirs
                .iter()
                .filter(|s| !through_trek.contains(&s.name))
                .map(|s| s.name.clone())
                .collect(),
            None => vec![],
        };
        servers.extend(theirs);
        // The server carries the transcript tools every session gets, and the sub-agent tools
        // when they're on. None for a thread of Muse's: they read other threads, and it asks for
        // the user's secrets (`handle_call` refuses it them all the same).
        let of_muse = thread.is_some_and(|t| self.held_for_muse(t));
        let transcript = (mock || bin.is_some()) && !of_muse;
        let orchestrate = transcript && self.orchestrates(agent, thread);
        let given = |server: &str| {
            bot.as_ref()
                .is_none_or(|a| a.has(trek_core::bots::access::Conn::named(server)))
        };
        let browser =
            self.browser_tools() && (mock || bin.is_some()) && given(trek_ipc::browser::SERVER);
        let phone = self.phone_tools() && bin.is_some() && given(trek_ipc::phone::SERVER);
        let app_store = self.app_store_connect_tools()
            && (mock || bin.is_some())
            && given(trek_core::app_store_connect::SERVER);
        // The owner's messages, contacts, calendar, reminders and school, each on its own: a
        // bot's that was given it, and nobody else's.
        let ground: Vec<&'static str> = match bot.is_some() && (mock || bin.is_some()) {
            true => (trek_core::ground::SERVERS.into_iter())
                .filter(|s| given(s))
                .filter(|s| trek_core::ground::part(s).is_none() || crate::apple::available())
                // Their CV, profile and looking for work (`super::desk`), the same.
                .chain((trek_core::desk::SERVERS.into_iter()).filter(|s| given(s)))
                .collect(),
            false => vec![],
        };
        // Paying is never a bot's: Link isn't among what a bot can be given.
        let link = self.link_tools() && (mock || bin.is_some()) && bot.is_none();
        // Nor is shopping.
        let shop = self.shop_tools() && (mock || bin.is_some()) && bot.is_none();
        // Background use says what it does, and these wait for things by themselves, which a
        // message from the user ends. Among Trek's own only: the user's come after them.
        let waits = servers[..own]
            .iter()
            .any(|s| WAITING_SERVERS.contains(&s.name.as_str()));
        let Some(ipc) = self.ipc.as_ref().filter(|_| {
            transcript
                || browser
                || phone
                || app_store
                || link
                || shop
                || !ground.is_empty()
                || waits
                || !through_trek.is_empty()
                || !guarded.is_empty()
        }) else {
            // With no channel, Trek can't read a bot's calls: it gets none of the user's.
            if bot.is_some() {
                servers.truncate(own);
            }
            return (servers, None);
        };
        let key = ipc.open_session(thread);
        // A sign-in near its end is renewed now, as the session starts, rather than on the
        // agent's first call (each call renews it too, when it must). One that just couldn't be
        // is left alone for a while.
        let sign_ins: std::collections::BTreeSet<String> = (self.settings.tools.mcp_servers.iter())
            .filter(|s| s.signed_in && through_trek.contains(&s.name))
            .map(|s| s.sign_in_key().to_string())
            .collect();
        for key in sign_ins {
            trek_core::runtime().spawn(async move {
                if let Some(e) = trek_agents::mcp_oauth::renew_ahead(&key).await {
                    tracing::info!("the sign-in {key} wasn't renewed: {}", e.words());
                }
            });
        }
        if let Some(trek_mcp) = &trek_mcp {
            for server in servers[own..]
                .iter_mut()
                .filter(|s| through_trek.contains(&s.name))
            {
                let mut env = ipc.env(&key);
                let whose = (self.settings.tools.mcp_servers.iter())
                    .find(|c| c.name == server.name)
                    .and_then(trek_core::mcp_accounts::whose);
                env.extend(whose.map(|w| (trek_core::mcp_accounts::WHOSE_ENV.to_string(), w)));
                *server = super::mcp::remote_server(&server.name, trek_mcp, env);
            }
            for server in servers[own..]
                .iter_mut()
                .filter(|s| guarded.contains(&s.name))
            {
                if let Some(config) = self
                    .settings
                    .tools
                    .mcp_servers
                    .iter()
                    .find(|c| c.name == server.name)
                {
                    *server = super::mcp::guarded_server(config, trek_mcp, ipc.env(&key));
                }
            }
        }
        for server in servers[..own]
            .iter_mut()
            .filter(|s| WAITING_SERVERS.contains(&s.name.as_str()))
        {
            if let McpTransport::Stdio { env, .. } = &mut server.transport {
                env.extend(ipc.env(&key));
            }
        }
        if browser {
            servers.push(super::browser_use::server(
                bin.as_ref()
                    .map(|b| b.display().to_string())
                    .unwrap_or_else(|| "trek-mcp".into()),
                ipc.env(&key),
            ));
        }
        if phone && let Some(bin) = &bin {
            servers.push(super::phone_use::server(
                bin.display().to_string(),
                ipc.env(&key),
            ));
        }
        if app_store {
            servers.push(super::app_store_connect::server(
                &bin.as_ref()
                    .map(|b| b.display().to_string())
                    .unwrap_or_else(|| "trek-mcp".into()),
                ipc.env(&key),
            ));
        }
        for name in ground {
            let bin = bin
                .as_ref()
                .map_or("trek-mcp".into(), |b| b.display().to_string());
            servers.push(McpServer {
                // Time for the owner's card on top of the call.
                tool_timeout_secs: Some(super::bot_access::TOOL_TIMEOUT_SECS),
                ..super::mcp::remote_server(name, &bin, ipc.env(&key))
            });
        }
        if link {
            servers.push(super::purchase::server(
                &bin.as_ref()
                    .map(|b| b.display().to_string())
                    .unwrap_or_else(|| "trek-mcp".into()),
                ipc.env(&key),
            ));
        }
        if shop {
            servers.push(super::shop::server(
                &bin.as_ref()
                    .map(|b| b.display().to_string())
                    .unwrap_or_else(|| "trek-mcp".into()),
                ipc.env(&key),
            ));
        }
        if transcript {
            let mut env = ipc.env(&key);
            if !orchestrate {
                // The staff's lead, on one of the owner's requests, hands work to the others.
                let tools = match thread.is_some_and(|t| self.staff_leads(t)) {
                    true => trek_ipc::staff::TOOLS,
                    false => trek_ipc::TRANSCRIPT_ONLY,
                };
                env.push((trek_ipc::ENV_TOOLS.to_string(), tools.to_string()));
            } else if self.settings.tools.team_board {
                env.push((
                    trek_ipc::ENV_TOOLS.to_string(),
                    trek_ipc::team::TOOLS.to_string(),
                ));
            }
            servers.push(McpServer {
                tool_timeout_secs: Some(TOOL_TIMEOUT_SECS),
                ..McpServer::stdio(
                    trek_agents::mock::ORCHESTRATE_SERVER,
                    bin.map(|b| b.display().to_string())
                        .unwrap_or_else(|| "trek-mcp".into()),
                    vec!["orchestrate".into()],
                    env,
                )
            });
        }
        (servers, Some(key))
    }

    /// Whether a session of `agent` in `thread` (`None`: it has none yet) may run other agents.
    pub(super) fn orchestrates(&self, agent: &AgentId, thread: Option<&str>) -> bool {
        let cwd = (thread.and_then(|t| self.thread(t))).and_then(|t| t.cwd.as_deref());
        self.settings.tools.orchestration
            // Not a bot: a sub-agent or a thread it started wouldn't be held to its access.
            && thread.is_none_or(|t| self.thread_bot(t).is_none() && !self.held_for_muse(t))
            // A Google agent on a personal plan gets no sub-agent tools: their reports would come
            // back to it by themselves, Trek driving it (`trek_core::google`).
            && !google::personal(agent, cwd)
    }

    /// Why an agent of `agent` can't consult other models (it wouldn't get `delegate_task`), for
    /// the composer: `None` when it can.
    pub fn consult_unavailable(&self, agent: &AgentId) -> Option<Said> {
        let mock = matches!(agent, AgentId::Direct(p) if p == catalog::MOCK_PROVIDER);
        if !self.settings.tools.orchestration {
            Some(said!("consult-tools-off"))
        } else if self.ipc.is_none() {
            Some(said!("consult-no-channel"))
        } else if matches!(agent, AgentId::Direct(_)) && !mock {
            Some(said!("consult-agent-cannot", agent = agent.display_name()))
        } else if google::personal(agent, None) {
            Some(google::refusal(&agent.display_name(), Driver::Orchestrator))
        } else if !mock && super::trek_mcp_binary().is_none() {
            Some(said!("consult-no-server"))
        } else {
            None
        }
    }

    /// `id`'s session now goes by `key`; the key of the session it replaces is retired.
    pub(super) fn adopt_ipc_session(&mut self, id: &str, key: Option<String>) {
        let old = std::mem::replace(
            &mut self.live.entry(id.to_string()).or_default().ipc_session,
            key.clone(),
        );
        let Some(ipc) = &self.ipc else { return };
        if let Some(old) = old.filter(|o| Some(o) != key.as_ref()) {
            ipc.close_session(&old);
        }
        if let Some(key) = &key {
            ipc.bind(key, id);
        }
    }

    /// `id`'s session ended: its orchestration key goes with it.
    pub(super) fn retire_ipc_session(&mut self, id: &str) {
        if let (Some(key), Some(ipc)) = (
            self.live.get_mut(id).and_then(|l| l.ipc_session.take()),
            &self.ipc,
        ) {
            ipc.close_session(&key);
        }
    }

    /// A tool call from an agent's session.
    pub fn handle_call(&mut self, mut call: Call, cx: &mut Context<Self>) {
        // Names and shapes agents guess (`message` for `prompt`, `script` for `js`…), as the
        // tools read them, whichever way the call came.
        trek_ipc::args::normalize(&call.method, &mut call.params);
        let id = || {
            call.params
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
                .to_string()
        };
        // A thread of Muse's has none of Trek's tools, unless the person let it: what it finds
        // out, Muse may be told.
        if self.held_for_muse(&call.thread) {
            let why = "This thread was started from Muse: it has none of Trek's tools.";
            let _ = call.reply.try_send(Reply::Done(Err(why.into())));
            return;
        }
        // A bot's thread uses only the tools it was given (`super::bot_access`), whatever reaches
        // the channel.
        let tool_server = if trek_ipc::browser::is_method(&call.method) {
            Some(trek_ipc::browser::SERVER)
        } else if trek_ipc::phone::is_method(&call.method) {
            Some(trek_ipc::phone::SERVER)
        } else {
            None
        };
        if let Some(why) = tool_server.and_then(|s| self.bot_tool_refusal(&call.thread, s)) {
            let _ = call.reply.try_send(crate::ipc::Reply::Done(Err(why)));
            return;
        }
        // Browser use comes the same way, for the Browser tool to answer.
        if trek_ipc::browser::is_method(&call.method) {
            return self.browser_call(call, cx);
        }
        // And iPhone use, for the iPhone tool.
        if trek_ipc::phone::is_method(&call.method) {
            return self.phone_call(call, cx);
        }
        // A remote server of the user's, asked by Trek for the agent.
        if trek_ipc::remote::is_method(&call.method) {
            return self.remote_call(call, cx);
        }
        // The staff's tools: the lead's alone (`super::bot_staff`).
        if trek_ipc::staff::is_method(&call.method) {
            return self.staff_call(call, cx);
        }
        // The lead reads what came from outside, so no secret goes through it.
        if self.staff_leads(&call.thread)
            && (call.method == trek_ipc::SECRET_TOOL
                || trek_ipc::REFERENCE_TOOLS.contains(&call.method.as_str()))
        {
            let _ = call.reply.try_send(Reply::Done(Err(
                "The staff's lead uses no secrets. Hand this to the bot whose work it is.".into(),
            )));
            return;
        }
        // A secret, through a card: every agent may ask, whatever the settings say.
        if call.method == trek_ipc::SECRET_TOOL {
            return self.secret_call(call, cx);
        }
        // Secrets by reference, through a card each use: every agent may ask, as for the above.
        if trek_ipc::REFERENCE_TOOLS.contains(&call.method.as_str()) {
            return self.secret_reference_call(call, cx);
        }
        // The thread's transcript, which every agent may read whatever the settings say.
        if trek_ipc::TRANSCRIPT_TOOLS.contains(&call.method.as_str()) {
            return self.transcript_call(call, cx);
        }
        let computer = [trek_ipc::COMPUTER_ACTIVITY, trek_ipc::COMPUTER_STOPPED]
            .contains(&call.method.as_str());
        let bot = (!computer).then(|| self.thread_bot(&call.thread)).flatten();
        let result = if self.thread(&call.thread).is_none() {
            Err("This thread isn't in Trek any more.".to_string())
        } else if let Some(bot) = bot {
            // A sub-agent or a thread a bot started wouldn't be held to its access.
            Err(format!(
                "{} can't start sub-agents or other threads: a bot works within its own access.",
                bot.name
            ))
        } else if !computer && !self.settings.tools.orchestration {
            // A session can hold a key for background computer use alone: the key doesn't
            // bring the sub-agent tools with it.
            Err("Sub-agent tools are off in Trek's settings (Tools).".to_string())
        } else if trek_ipc::team::is_method(&call.method) {
            return self.team_call(call, cx);
        } else {
            match call.method.as_str() {
                // Background computer use saying what it's doing, for its picture-in-picture window.
                trek_ipc::COMPUTER_ACTIVITY => {
                    let (thread, picture) =
                        (call.thread.clone(), self.settings.tools.background_pip);
                    self.background_use
                        .update(cx, |b, cx| b.record(&thread, &call.params, picture, cx));
                    Ok(json!({}))
                }
                trek_ipc::COMPUTER_STOPPED => {
                    let stopped = self.background_use.read(cx).stopped(&call.thread);
                    Ok(json!({ "stopped": stopped }))
                }
                "list_models" => self.list_models(&call.thread, &call.params),
                "delegate_task" => match self.delegate(&call.thread, &call.params, cx) {
                    Ok(child) if call.params.get("wait").and_then(Value::as_bool) == Some(true) => {
                        if let Some(d) = self.delegations.get_mut(&child) {
                            d.waiters.push(call.reply.clone());
                        }
                        let wait =
                            crate::ipc::wait_for(&call.params).min(self.longest_wait(&call.thread));
                        let _ = call.reply.try_send(Reply::Waiting(child, wait));
                        return;
                    }
                    Ok(child) => {
                        let mut v = self.task_json(&child, false);
                        v["note"] = json!(
                            "It runs on its own. Trek sends you its answer in a message when it finishes: end your turn rather than polling, or collect it in this turn with task_result and wait true."
                        );
                        Ok(v)
                    }
                    Err(e) => Err(e),
                },
                "task_status" => self.task_status(&call.thread, &id()),
                "task_result" => {
                    let child = id();
                    let wait = call.params.get("wait").and_then(Value::as_bool) == Some(true);
                    // Waiting on one still at work: its answer comes when it ends, as for a
                    // `delegate_task` that waits. Several started without waiting run side by
                    // side while the agent collects them one by one.
                    let live = self.own_task(&call.thread, &child).is_ok()
                        && self.task_state(&child).live();
                    if let Some(d) = self
                        .delegations
                        .get_mut(&child)
                        .filter(|d| wait && live && d.outcome.is_none())
                    {
                        d.waiters.push(call.reply.clone());
                        let wait =
                            crate::ipc::wait_for(&call.params).min(self.longest_wait(&call.thread));
                        let _ = call.reply.try_send(Reply::Waiting(child, wait));
                        return;
                    }
                    let result = self.task_result(&call.thread, &child);
                    // Read now, its answer needn't wake the agent later, nor after a restart.
                    if result
                        .as_ref()
                        .is_ok_and(|_| !self.task_state(&child).live())
                    {
                        self.heard(&call.thread, &child);
                    }
                    result
                }
                "cancel_task" => self.cancel_task(&call.thread, &id(), cx),
                "start_thread" | "handoff" | "list_threads" | "thread_status" | "read_thread"
                | "send_to_thread" => match self.handle_thread_call(&call, cx) {
                    Some(result) => result,
                    // It waits on the thread: the answer comes when that's done.
                    None => return,
                },
                other => Err(format!("Trek has no tool called {other}.")),
            }
        };
        let _ = call.reply.try_send(Reply::Done(result));
    }

    /// What `list_models` answers: every agent the user can pick in Trek right now, with its
    /// models and efforts, and where the caller stands among sub-agents.
    /// An agent with hundreds shows the first few, unless `asked` for it (`agent`) or for some of
    /// them (`find`).
    pub fn list_models(&self, caller: &str, asked: &Value) -> Result<Value, String> {
        let said = |k: &str| {
            (asked.get(k).and_then(Value::as_str))
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let (only, find) = (said("agent"), said("find"));
        let ready = self.offered_agents();
        let cwd = self.thread(caller).and_then(|t| t.cwd.clone());
        // Google's agents on a personal plan aren't on offer: only the user may drive them.
        let (ready, held): (Vec<AgentId>, Vec<AgentId>) = ready
            .into_iter()
            .partition(|a| !google::personal(a, cwd.as_deref()));
        // Any name delegate_task takes.
        let only = match only {
            Some(name) => {
                let agent = self.resolve_agent(Some(name), &AgentId::ClaudeCode)?;
                google::check(&agent, cwd.as_deref(), Driver::SubAgent)?;
                Some(agent)
            }
            None => None,
        };
        let agents: Vec<Value> = ready
            .iter()
            .filter(|a| only.as_ref().is_none_or(|o| *a == o))
            .filter_map(|a| {
                let models = self.models_for(a);
                let default = self.default_model_for(a).map(|m| m.id);
                let (shown, more) =
                    orch::models_shown(&models, default.as_deref(), find, only.is_some());
                if find.is_some() && shown.is_empty() {
                    return None;
                }
                let shown: Vec<Value> = shown
                    .iter()
                    .map(|m| {
                        let mut v = json!({ "id": m.id, "name": m.name });
                        if !m.efforts.is_empty() {
                            v["efforts"] =
                                json!(m.efforts.iter().map(|e| e.as_str()).collect::<Vec<_>>());
                        }
                        v
                    })
                    .collect();
                let mut v = json!({
                    "agent": a.key(),
                    "name": a.display_name(),
                    "default_model": default,
                    "models": shown,
                });
                if more > 0 {
                    v["more"] = json!(more);
                }
                Some(v)
            })
            .collect();
        let me = self.thread(caller);
        let depth = self.depth(caller);
        let not_offered: Vec<Value> = held
            .iter()
            .map(|a| json!({ "agent": a.key(), "name": a.display_name(), "why": google::refusal(&a.display_name(), Driver::SubAgent).as_str() }))
            .collect();
        Ok(json!({
            "agents": agents,
            "not_offered": not_offered,
            "you": { "agent": me.map(|t| t.agent.key()), "model": me.and_then(|t| t.model.clone()), "effort": me.map(|t| t.effort.as_str()) },
            "sub_agents": {
                "depth": depth,
                "max_depth": MAX_DEPTH,
                "can_delegate": depth < MAX_DEPTH,
                "running": self.running_children(caller).len(),
                "max_running": MAX_RUNNING,
            },
        }))
    }

    /// How long a call from `caller`'s agent can wait on a sub-agent before its client gives up.
    pub fn longest_wait(&self, caller: &str) -> Duration {
        match self.thread(caller).map(|t| &t.agent) {
            Some(AgentId::Acp(_) | AgentId::OpenCode | AgentId::Droid) => ACP_WAIT,
            _ => Duration::MAX,
        }
    }

    /// Whether `id` is a sub-agent that only advises, still on its task: nothing it does may
    /// change files.
    pub fn advising(&self, id: &str) -> bool {
        self.delegations
            .get(id)
            .is_some_and(|d| d.mode == Mode::Advise && d.outcome.is_none())
    }

    /// Sub-agents `caller` started since the user's last message (wake-ups and other agents'
    /// messages don't count).
    fn started_since_asked(&self, caller: &str) -> usize {
        let since = self.live.get(caller).and_then(|l| {
            l.items.iter().rev().find_map(|i| match i {
                Item::User { text, at, .. } if super::lineage::is_users(text) => {
                    Some(at.unwrap_or(0))
                }
                _ => None,
            })
        });
        self.children(caller)
            .iter()
            .filter(|t| since.is_none_or(|s| t.created_at >= s))
            .count()
    }

    /// How many sub-agent levels `id` sits under.
    pub fn depth(&self, id: &str) -> usize {
        orch::depth(id, |t| {
            self.thread(t)
                .cloned()
                .or_else(|| self.store.thread(t).ok().flatten())
                .and_then(|t| t.parent_id)
        })
    }

    /// The thread sub-agent `id` works for in the end; `None` for one that isn't a sub-agent.
    fn top_parent(&self, id: &str) -> Option<String> {
        let parent = |id: &str| {
            let kept = || self.store.thread(id).ok().flatten();
            self.thread(id).cloned().or_else(kept)?.parent_id
        };
        let mut top = parent(id)?;
        for _ in 0..MAX_DEPTH {
            match parent(&top) {
                Some(above) => top = above,
                None => break,
            }
        }
        Some(top)
    }

    /// Start a sub-agent of `caller` as `params` ask. Returns its thread id.
    pub fn delegate(
        &mut self,
        caller: &str,
        params: &Value,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let parent = self
            .thread(caller)
            .cloned()
            .ok_or("This thread isn't in Trek any more.")?;
        google::check(&parent.agent, parent.cwd.as_deref(), Driver::Orchestrator)?;
        if self.depth(caller) >= MAX_DEPTH {
            return Err(format!(
                "You're a sub-agent {MAX_DEPTH} levels down, and Trek allows no deeper: do this part yourself."
            ));
        }
        crate::privacy::count_action("sub-agent");
        let running = self.running_children(caller).len();
        if running >= MAX_RUNNING {
            return Err(format!(
                "This thread already has {running} sub-agents running, the most Trek allows at once. Wait for one to finish (task_status), or stop one (cancel_task)."
            ));
        }
        if self.started_since_asked(caller) >= MAX_PER_REQUEST {
            return Err(format!(
                "You've started {MAX_PER_REQUEST} sub-agents since the user's last message, the most Trek allows. Report what you have and let the user decide what's next."
            ));
        }
        let text = |k: &str| {
            params
                .get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let title =
            text("title").ok_or("delegate_task needs a title: a few words naming the task.")?;
        let prompt = text("prompt").ok_or(
            "delegate_task needs a prompt: the sub-agent's whole task, complete on its own.",
        )?;
        let mode = match text("mode") {
            None => Mode::Advise,
            Some(m) => Mode::parse(m)
                .ok_or_else(|| format!("mode is \"advise\" or \"implement\", not “{m}”."))?,
        };
        if mode == Mode::Implement && self.advising(caller) {
            return Err("You're advising, read-only, so a sub-agent you start can't change files either: use mode \"advise\".".into());
        }
        let agent = self.resolve_agent(text("agent"), &parent.agent)?;
        google::check(&agent, parent.cwd.as_deref(), Driver::SubAgent)?;
        let (model, effort) = self.pick_model(&agent, &parent, text("model"), text("effort"))?;
        let account = self.account_after(&parent, &agent);
        if let Some(why) = self.at_limit(&agent, account.as_deref(), model.as_deref()) {
            return Err(why);
        }
        // Advising, it can't change anything: nothing it asks to do is approved (`screen_advice`).
        let hand_holding = if mode == Mode::Advise {
            HandHolding::Supervised
        } else {
            self.level_for(Some(caller), parent.hand_holding)
        };
        // Its parent's project (none for a thread in a folder of its own: that folder isn't one).
        let project = self.project_dir(&parent);
        let mut child = self
            .store
            .create_thread(project.as_deref(), agent, model, effort, hand_holding)
            .map_err(|e| format!("Couldn't start the sub-agent: {e}"))?;
        child.title = title.chars().take(80).collect();
        // On the account its parent is on: what that one's plan is for.
        child.account = account;
        // Its parent's folder, worktree and all.
        child.cwd = parent.cwd.clone();
        child.worktree = parent.worktree.clone();
        child.parent_id = Some(caller.to_string());
        // An editor chat's sub-agents stay out of Agents' lists (and its search) with it.
        child.editor_chat = parent.editor_chat;
        (child.from_muse, child.muse_allowed) = (parent.from_muse, parent.muse_allowed);
        self.store
            .save_thread(&child)
            .map_err(|e| format!("Couldn't start the sub-agent: {e}"))?;
        let id = child.id.clone();
        self.threads.push(child);
        self.threads_gen += 1;
        self.live.entry(id.clone()).or_default().loaded = true;
        let since = self.now();
        self.delegations.insert(
            id.clone(),
            Delegation {
                parent: caller.to_string(),
                mode,
                plan: None,
                waiters: vec![],
                cancelled: false,
                outcome: None,
                since,
                worked: 0,
                ended: None,
                limited: false,
                _stop: None,
            },
        );
        self.team_grows(caller);
        self.team_joins(caller, &id);
        // Its report reaches the parent one way or another, after a relaunch too.
        if let Err(e) = self.store.await_report(caller, &id) {
            tracing::warn!("keep the sub-agent's report due: {e:#}");
        }
        let row = Item::Tool {
            id: orch::task_row(&id),
            title: "Sub-agent".into(),
            detail: title.to_string(),
            output: String::new(),
            status: ToolStatus::Running,
        };
        self.push_row(caller, row, cx);
        let first = Queued::sent_by(self.sender(caller), orch::child_prompt(mode, prompt));
        self.deliver(&id, first, None, false, cx);
        Ok(id)
    }

    /// The model and effort a thread of `agent` started on `parent`'s behalf runs: `model` and
    /// `effort` as an agent asked for them (checked against what `agent` offers), else
    /// `parent`'s own.
    pub(super) fn pick_model(
        &self,
        agent: &AgentId,
        parent: &Thread,
        model: Option<&str>,
        effort: Option<&str>,
    ) -> Result<(Option<String>, Effort), String> {
        let models = self.models_for(agent);
        let default = || match self.default_model_for(agent) {
            Some(m) => Ok(Some(m.id)),
            // OpenCode with nothing the user chose and no free model Trek starts on: theirs to say.
            None if *agent == AgentId::OpenCode && !models.is_empty() => Err(orch::ASK_WHICH_MODEL),
            None => Ok(None),
        };
        let model = match model {
            // No model picked: the caller's own when the sub-agent is the same agent (a thread on
            // SWE-2 delegates to SWE-2), else the agent's default.
            None if *agent == parent.agent && parent.model.is_some() => parent.model.clone(),
            None => default()?,
            Some(m) => Some(
                models
                    .iter()
                    .find(|i| {
                        crate::composer::same_model(m, &i.id)
                            || i.id.eq_ignore_ascii_case(m)
                            || i.name.eq_ignore_ascii_case(m)
                    })
                    .map(|i| i.id.clone())
                    .or_else(|| models.is_empty().then(|| m.to_string()))
                    .ok_or_else(|| {
                        let (near, more) = orch::models_near(&models, m);
                        let list: Vec<String> = near
                            .iter()
                            .map(|i| format!("{} ({})", i.id, i.name))
                            .collect();
                        let rest = if more > 0 {
                            format!(", and {more} more (list_models with agent and find)")
                        } else {
                            String::new()
                        };
                        format!(
                            "{} has no model “{m}”. Its models: {}{rest}.",
                            agent.display_name(),
                            list.join(", ")
                        )
                    })?,
            ),
        };
        let effort = match effort {
            None => parent.effort,
            Some(e) => Effort::parse(e).ok_or_else(|| {
                format!("effort is one of off, minimal, low, medium, high, xhigh, max; not “{e}”.")
            })?,
        };
        let efforts = model
            .as_ref()
            .and_then(|m| {
                models
                    .iter()
                    .find(|i| crate::composer::same_model(m, &i.id))
            })
            .map(|i| i.efforts.clone())
            .unwrap_or_default();
        let effort = if efforts.is_empty() {
            effort
        } else {
            effort.clamp_to(&efforts)
        };
        Ok((model, effort))
    }

    /// The agent `name` stands for, among those the user can pick (by key or name), else `default`.
    pub(super) fn resolve_agent(
        &self,
        name: Option<&str>,
        default: &AgentId,
    ) -> Result<AgentId, String> {
        // The ones on offer first, then those only an existing thread is on.
        let mut ready = self.offered_agents();
        let offered = ready.len();
        for a in self.ready_agents() {
            if !ready.contains(&a) {
                ready.push(a);
            }
        }
        let Some(name) = name else {
            return Ok(if ready.contains(default) {
                default.clone()
            } else {
                ready.first().cloned().unwrap_or(default.clone())
            });
        };
        let want = name.to_lowercase();
        ready
            .iter()
            .find(|a| {
                let key = a.key();
                key == want
                    || a.display_name().to_lowercase() == want
                    || key.split_once(':').is_some_and(|(_, id)| id == want)
                    || (want == "claude" && **a == AgentId::ClaudeCode)
            })
            .cloned()
            .ok_or_else(|| {
                format!(
                    "Trek can't run “{name}” now. These it can: {}.",
                    ready[..offered]
                        .iter()
                        .map(|a| a.key())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
    }

    /// Why `agent` can't take more work on `model` now: a usage limit it has used up, as its usage
    /// windows say (those on another model don't count), or as a thread of it paused at one says,
    /// unless its usage was read since and shows room there.
    pub(super) fn at_limit(
        &self,
        agent: &AgentId,
        account: Option<&str>,
        model: Option<&str>,
    ) -> Option<String> {
        let now = self.now();
        let window = self.status_on(agent, account).and_then(|st| {
            st.limits.iter().find(|l| {
                l.percent >= 99.5
                    && trek_agents::limits::applies(l, &LimitScope::Other, model)
                    && l.resets_at.is_none_or(|r| r > now)
            })
        });
        if let Some(l) = window {
            let resets = l
                .resets_at
                .map(|r| format!(" (it resets {})", crate::time::reset_clock(r, now)))
                .unwrap_or_default();
            return Some(format!(
                "{} has used up its {}{resets}. Pick another agent.",
                agent.display_name(),
                l.label.to_lowercase()
            ));
        }
        let paused = self
            .threads
            .iter()
            .filter(|t| t.agent == *agent && t.account.as_deref() == account)
            .filter_map(|t| t.paused.as_ref().map(|p| (t, p)))
            // Its usage, read since, shows room there: the limit reset ahead of time.
            .filter(|(t, p)| !self.pause_outdated(t, p))
            .filter(|(t, p)| match &p.scope {
                LimitScope::Model(_) => t
                    .model
                    .as_deref()
                    .zip(model)
                    .is_some_and(|(a, b)| crate::composer::same_model(a, b)),
                _ => true,
            })
            .filter_map(|(_, p)| {
                p.resets_at
                    .filter(|r| *r > now)
                    .map(|r| (r, p.scope.label()))
            })
            .max_by_key(|(r, _)| *r);
        paused.map(|(r, label)| {
            format!(
                "{} has used up its {} (it resets {}). Pick another agent.",
                agent.display_name(),
                label.to_lowercase(),
                crate::time::reset_clock(r, now)
            )
        })
    }

    /// The row for a sub-agent or thread `parent`'s agent started (or handed off to), in its
    /// transcript where the call was made.
    pub(super) fn push_row(&mut self, parent: &str, row: Item, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(parent) else {
            return;
        };
        let came = std::time::Instant::now();
        live.pending_rows.push_back((row, came));
        // Asked outside a turn, there's no call row to wait for.
        let idle = live.turn_started.is_none();
        live.place_task_rows(idle);
        if !live.pending_rows.is_empty() {
            // Its call may never show here (an agent naming the tool its own way): it goes in
            // once it has waited long enough.
            let id = parent.to_string();
            let due = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(super::ROW_WAIT).await;
                let _ = this.update(cx, |ws, cx| {
                    let Some(live) = ws.live.get_mut(&id) else {
                        return;
                    };
                    let before = live.revision;
                    live.place_waited_rows(came);
                    if live.revision != before {
                        ws.persist_soon(&id, cx);
                        cx.notify();
                    }
                });
            });
            self.keep(due);
        }
        self.persist_soon(parent, cx);
        cx.notify();
    }

    /// Settle the sub-agent's row in its parent: how it ended, and its answer.
    fn settle_task_row(
        &mut self,
        parent: &str,
        child: &str,
        status: ToolStatus,
        output: String,
        cx: &mut Context<Self>,
    ) {
        let row = orch::task_row(child);
        let is_row = |i: &Item| matches!(i, Item::Tool { id, .. } if *id == row);
        // Not placed yet (its call hasn't reached the transcript): it goes in settled.
        if let Some(Item::Tool {
            status: s,
            output: o,
            ..
        }) = self.live.get_mut(parent).and_then(|l| {
            l.pending_rows
                .iter_mut()
                .map(|(i, _)| i)
                .find(|i| is_row(i))
        }) {
            *s = status;
            *o = output;
            return;
        }
        if let Some(live) = self.live.get_mut(parent).filter(|l| l.loaded && !l.loading) {
            if let Some(Item::Tool {
                status: s,
                output: o,
                ..
            }) = live.items.rfind_mut(is_row)
            {
                *s = status;
                *o = output;
            }
            live.revision += 1;
            self.persist_items(parent, cx);
        } else if let Some((item_id, mut item)) = self
            .store
            .items_with_ids(parent)
            .ok()
            .and_then(|rows| rows.into_iter().rev().find(|(_, i)| is_row(i)))
        {
            if let Item::Tool {
                status: s,
                output: o,
                ..
            } = &mut item
            {
                *s = status;
                *o = output;
            }
            let _ = self.store.update_item(&item_id, &item);
        }
        cx.notify();
    }

    /// `parent`'s sub-agents still in Trek's lists, oldest first.
    pub fn children(&self, parent: &str) -> Vec<&Thread> {
        let mut out = self
            .places
            .children(&self.threads, self.threads_gen, parent);
        out.sort_by_key(|t| t.created_at);
        out
    }

    /// `parent`'s sub-agents that are still at work (or waiting on the user).
    pub fn running_children(&self, parent: &str) -> Vec<&Thread> {
        self.children(parent)
            .into_iter()
            .filter(|t| self.task_state(&t.id).live())
            .collect()
    }

    /// Threads with a sub-agent under them (at any depth) waiting on the user's approval.
    /// Sub-agents stay out of the inbox, so the cards of those above them carry the request.
    pub fn waiting_on_sub_agents(&self) -> HashSet<String> {
        let mut out = HashSet::new();
        for t in self
            .threads
            .iter()
            .filter(|t| t.parent_id.is_some() && t.run_state == RunState::NeedsYou)
        {
            let mut up = t.parent_id.clone();
            while let Some(p) = up.take() {
                if out.len() > self.threads.len() || !out.insert(p.clone()) {
                    break;
                }
                up = self.thread(&p).and_then(|p| p.parent_id.clone());
            }
        }
        out
    }

    /// A sub-agent under `id` (theirs too) with a request waiting on the user, the one that has
    /// waited longest: its parent's thread shows the request where its own would be, so it's
    /// answered there instead of in the sub-agent's thread, found by scrolling back to where it
    /// was started.
    pub fn sub_agent_asking(&self, id: &str) -> Option<String> {
        let under = |t: &Thread| {
            let mut up = t.parent_id.clone();
            for _ in 0..self.threads.len().min(64) {
                match up {
                    Some(p) if p == id => return true,
                    Some(p) => up = self.thread(&p).and_then(|p| p.parent_id.clone()),
                    None => return false,
                }
            }
            false
        };
        self.threads
            .iter()
            .filter(|t| t.parent_id.is_some() && t.run_state == RunState::NeedsYou)
            .filter(|t| {
                self.live
                    .get(&t.id)
                    .is_some_and(|l| !l.permissions.is_empty())
            })
            .filter(|t| under(t))
            .min_by_key(|t| t.updated_at)
            .map(|t| t.id.clone())
    }

    /// Every sub-agent under `id`, theirs too, archived ones included.
    fn descendants(&self, id: &str) -> Vec<Thread> {
        let mut out = vec![];
        let mut queue = vec![id.to_string()];
        while let Some(at) = queue.pop() {
            for t in self.store.sub_agents(&at).unwrap_or_default() {
                queue.push(t.id.clone());
                out.push(t);
            }
            if out.len() > 1000 {
                break;
            }
        }
        out
    }

    /// Where sub-agent `child` stands.
    pub fn task_state(&self, child: &str) -> TaskState {
        if let Some(outcome) = self.delegations.get(child).and_then(|d| d.outcome.as_ref()) {
            return match outcome {
                Outcome::Done(_) => TaskState::Done,
                Outcome::Failed(_) => TaskState::Failed,
                Outcome::Cancelled => TaskState::Cancelled,
            };
        }
        let Some(t) = self.thread(child) else {
            return TaskState::Cancelled;
        };
        let busy = self.live.get(child).is_some_and(|l| {
            l.turn_started.is_some()
                || l.background_agents().next().is_some()
                // Not what an agent sent and a stop or a failure left: that waits for the user.
                || l.queued.iter().any(|q| !q.from_agent())
                || l.preparing
        }) || (self.queued(child) > 0 && self.holds_queue(child));
        match t.run_state {
            RunState::NeedsYou => TaskState::NeedsYou,
            _ if busy => TaskState::Running,
            // Started this run and not ended: between turns, it waits on sub-agents of its own.
            _ if self.delegations.contains_key(child) => TaskState::Running,
            RunState::Failed => TaskState::Failed,
            // Ended in an earlier run: its row says how. One still "running" was cut off when
            // Trek quit (`settle_cut_off_rows`).
            _ => match self.task_row_status(child) {
                Some(ToolStatus::Denied) => TaskState::Cancelled,
                Some(ToolStatus::Failed | ToolStatus::Running) => TaskState::Failed,
                _ => TaskState::Done,
            },
        }
    }

    fn task_row_status(&self, child: &str) -> Option<ToolStatus> {
        self.task_row_of(child).map(|(status, _)| status)
    }

    /// The row of `child` in its parent's transcript (once that's loaded): status and output.
    fn task_row_of(&self, child: &str) -> Option<(ToolStatus, &str)> {
        let parent = self.thread(child)?.parent_id.as_deref()?;
        let live = self.live.get(parent)?;
        // A long transcript's own rows are listed, not looked for.
        let own = live.items.own_rows().map(|(_, i)| i);
        live.rest.iter().chain(own).rev().find_map(|i| match i {
            Item::Tool {
                id, status, output, ..
            } if orch::task_of_row(id) == Some(child) => Some((*status, output.as_str())),
            _ => None,
        })
    }

    /// Rows of sub-agents still "running" in `parent`'s transcript, just read from the store,
    /// that no sub-agent of this run stands behind: Trek quit while they worked. They failed.
    pub(super) fn settle_cut_off_rows(&mut self, parent: &str, cx: &mut Context<Self>) {
        let Some(live) = self.live.get_mut(parent) else {
            return;
        };
        let mut changed = false;
        for ix in 0..live.items.len() {
            let cut_off = matches!(&live.items[ix], Item::Tool { id, status: ToolStatus::Running, .. } if orch::task_of_row(id).is_some_and(|c| !self.delegations.contains_key(c)));
            // Asked first: `get_mut` alone has the row written again.
            if cut_off && let Some(Item::Tool { status, output, .. }) = live.items.get_mut(ix) {
                *status = ToolStatus::Failed;
                *output = orch::CUT_OFF.into();
                changed = true;
            }
        }
        if changed {
            live.revision += 1;
            self.persist_items(parent, cx);
        }
    }

    /// How long `child` has worked (so far, or in all), time paused at a usage limit aside.
    pub fn task_elapsed(&self, child: &str) -> Duration {
        let Some(t) = self.thread(child) else {
            return Duration::ZERO;
        };
        let ms = match self.delegations.get(child) {
            Some(d) => d.worked + (d.ended.unwrap_or_else(|| self.now()) - d.since).max(0),
            None if self.task_state(child).live() => now_ms() - t.created_at,
            // Ended in an earlier run.
            None => t.updated_at - t.created_at,
        };
        Duration::from_millis(ms.max(0) as u64)
    }

    /// "Sol", "Opus 5.5": the short name of the model `t` runs.
    pub fn model_label(&self, t: &Thread) -> String {
        let models = self.models_for(&t.agent);
        let id = t
            .model
            .clone()
            .or_else(|| self.default_model_for(&t.agent).map(|m| m.id));
        id.map(|m| crate::composer::model_name(&models, &m))
            .unwrap_or_else(|| t.agent.display_name())
    }

    /// `child`'s answer as it stands: how it ended, else its last message so far.
    fn task_answer(&self, child: &str) -> Option<String> {
        match self.delegations.get(child).and_then(|d| d.outcome.as_ref()) {
            Some(Outcome::Done(a)) => return Some(a.clone()),
            Some(Outcome::Failed(e)) => return Some(e.clone()),
            Some(Outcome::Cancelled) => return None,
            None => {}
        }
        let items = match self.live.get(child).filter(|l| l.loaded) {
            Some(l) => l.items.to_vec(),
            None => self.store.items(child).unwrap_or_default(),
        };
        match self.task_state(child) {
            // Cut off in an earlier run, its row says so.
            TaskState::Failed => orch::last_error(&items).or_else(|| {
                self.task_row_of(child)
                    .map(|(_, why)| why.to_string())
                    .filter(|w| !w.is_empty())
            }),
            _ => orch::final_answer(
                &items,
                self.delegations.get(child).and_then(|d| d.plan.as_deref()),
            ),
        }
    }

    /// A sub-agent as the tools describe it; with its answer (capped) when `result` and it's done.
    fn task_json(&self, child: &str, result: bool) -> Value {
        let Some(t) = self.thread(child) else {
            return json!({ "id": child, "status": "cancelled" });
        };
        let state = self.task_state(child);
        let mut v = json!({
            "id": child,
            "title": t.title,
            "status": state.key(),
            "agent": t.agent.key(),
            "model": self.model_label(t),
            "effort": t.effort.as_str(),
            "elapsed_seconds": self.task_elapsed(child).as_secs(),
        });
        if let Some(d) = self.delegations.get(child) {
            v["mode"] = json!(d.mode.as_str());
        }
        if result && !state.live() {
            match (state, self.task_answer(child)) {
                (TaskState::Failed, why) => {
                    v["error"] =
                        json!(why.unwrap_or_else(|| "It stopped without saying why.".into()))
                }
                (TaskState::Cancelled, _) => {}
                (_, answer) => {
                    v["result"] = json!(orch::cap(
                        &answer.unwrap_or_else(|| "(It finished without saying anything.)".into()),
                        orch::RESULT_CAP,
                        "That's as much as Trek passes on."
                    ))
                }
            }
        }
        v
    }

    /// `id`, if it's a sub-agent of `caller`.
    fn own_task(&self, caller: &str, id: &str) -> Result<(), String> {
        let parent = self
            .thread(id)
            .cloned()
            .or_else(|| self.store.thread(id).ok().flatten())
            .and_then(|t| t.parent_id);
        if id.is_empty() || parent.as_deref() != Some(caller) {
            return Err(format!(
                "This thread has no sub-agent “{id}”. Use the id delegate_task returned."
            ));
        }
        if self.thread(id).is_none() {
            return Err("That sub-agent's thread was archived or deleted.".into());
        }
        Ok(())
    }

    pub fn task_status(&self, caller: &str, id: &str) -> Result<Value, String> {
        self.own_task(caller, id)?;
        let mut v = self.task_json(id, false);
        match self.task_state(id) {
            TaskState::Done | TaskState::Failed => {
                if let Some(a) = self.task_answer(id) {
                    v["preview"] = json!(orch::preview(&a, orch::PREVIEW_CAP));
                }
            }
            TaskState::Running => {
                // What it's doing right now: its latest step.
                let step = self.live.get(id).and_then(|l| {
                    l.items.iter().rev().find_map(|i| match i {
                        Item::Tool { title, detail, .. } => {
                            Some(orch::preview(&format!("{title} {detail}"), 120))
                        }
                        _ => None,
                    })
                });
                if let Some(s) = step {
                    v["latest_step"] = json!(s);
                }
            }
            _ => {}
        }
        Ok(v)
    }

    pub fn task_result(&self, caller: &str, id: &str) -> Result<Value, String> {
        self.own_task(caller, id)?;
        let mut v = self.task_json(id, true);
        if self.task_state(id).live() {
            v["note"] = json!(
                "Not finished yet. Trek sends you its answer when it is, or call task_result with wait true to wait for it."
            );
        }
        Ok(v)
    }

    pub fn cancel_task(
        &mut self,
        caller: &str,
        id: &str,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        self.own_task(caller, id)?;
        if !self.task_state(id).live() {
            let mut v = self.task_json(id, false);
            v["note"] = json!("It had already ended.");
            return Ok(v);
        }
        self.stop_task(id, cx);
        Ok(json!({ "id": id, "status": "cancelled" }))
    }

    /// Stop sub-agent `child` on its parent's behalf: its turn is interrupted (its own sub-agents
    /// with it), and if it hasn't ended within `STOP_GRACE` its session is shut down.
    fn stop_task(&mut self, child: &str, cx: &mut Context<Self>) {
        if let Some(d) = self.delegations.get_mut(child) {
            d.cancelled = true;
        }
        self.interrupt(child, cx);
        // Between turns (waiting on its own sub-agents) there's no turn to end: it ends now.
        if self
            .live
            .get(child)
            .is_none_or(|l| l.turn_started.is_none())
        {
            self.end_task_now(child, cx);
            return;
        }
        let id = child.to_string();
        let stop = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(STOP_GRACE).await;
            let _ = this.update(cx, |ws, cx| ws.end_task_now(&id, cx));
        });
        match self.delegations.get_mut(child) {
            Some(d) if d.outcome.is_none() => d._stop = Some(stop),
            Some(_) => {}
            None => self.keep(stop),
        }
    }

    /// Give up on sub-agent `child`, whatever its parent has gone on to: at work it stops, paused
    /// at a usage limit it doesn't resume, and a report of its not heard yet isn't.
    pub(super) fn drop_task(&mut self, child: &str, cx: &mut Context<Self>) {
        match self.task_state(child).live() {
            true => self.stop_task(child, cx),
            false => self.forget_limited(child, cx),
        }
        let Some(parent) = self.delegations.get(child).map(|d| d.parent.clone()) else {
            return;
        };
        if let Some(held) = self.wakes.get_mut(&parent)
            && held.iter().any(|r| r.id == child)
        {
            held.retain(|r| r.id != child);
            if held.is_empty() {
                self.wakes.remove(&parent);
            }
            let _ = self.store.drop_report(&parent, child);
        }
    }

    /// Stop every sub-agent of `parent` that's still at work (Stop on the parent), and those
    /// further down still working under one that's done.
    pub(super) fn stop_children(&mut self, parent: &str, cx: &mut Context<Self>) {
        let kids: Vec<(String, bool)> = self
            .children(parent)
            .into_iter()
            .map(|t| (t.id.clone(), self.task_state(&t.id).live()))
            .collect();
        for (child, live) in kids {
            if live {
                self.stop_task(&child, cx);
            } else {
                self.forget_limited(&child, cx);
                self.stop_children(&child, cx);
            }
        }
    }

    /// A sub-agent that didn't stop when asked: end its session and its turn here.
    pub(super) fn end_task_now(&mut self, child: &str, cx: &mut Context<Self>) {
        if !self.task_state(child).live() {
            return;
        }
        if let Some(live) = self.live.get_mut(child) {
            if let Some(tx) = live.commands.take() {
                let _ = tx.try_send(Command::Shutdown);
            }
            live._events = None;
            live.held.clear();
            live.queued.clear();
            live.forget_sent();
            live.permissions.clear();
            if live.land_steers()
                && let Some(ipc) = &self.ipc
            {
                ipc.user_wrote(child, false);
            }
            if live.turn_started.take().is_some() {
                live.close_turn(false);
                live.streaming = None;
                live.reasoning = None;
                live.items.push(Item::Notice {
                    text: said!("notice-stopped"),
                });
            }
            live.lose_background();
            live.revision += 1;
        }
        self.keep_agents_queue();
        self.retire_ipc_session(child);
        self.persist_items(child, cx);
        // Paused at its usage limit, it mustn't take the task back up at the reset.
        let paused = self.pause(child).is_some();
        self.mutate_thread(child, cx, |t| {
            if matches!(t.run_state, RunState::Working | RunState::NeedsYou) {
                t.run_state = RunState::Idle;
            }
            t.paused = None;
        });
        if paused {
            self.schedule_limits(cx);
        }
        self.finish_task(child, Outcome::Cancelled, cx);
    }

    /// Requests an advising sub-agent makes are declined on the spot (it works read-only); a plan
    /// it offers is kept as its advice. The rest of `events` goes on as usual.
    pub(super) fn screen_advice(&mut self, id: &str, events: Vec<AgentEvent>) -> Vec<AgentEvent> {
        let tx = self.live.get(id).and_then(|l| l.commands.clone());
        let Some(d) = self
            .delegations
            .get_mut(id)
            .filter(|d| d.mode == Mode::Advise && d.outcome.is_none())
        else {
            return events;
        };
        events
            .into_iter()
            .filter_map(|ev| match ev {
                AgentEvent::PermissionRequest {
                    request_id, prompt, ..
                } => {
                    if let Some(trek_agents::Prompt::Plan(plan)) = prompt {
                        d.plan = Some(plan);
                    }
                    if let Some(tx) = &tx {
                        let _ = tx.try_send(Command::Respond {
                            request_id,
                            decision: Decision::Deny,
                        });
                    }
                    None
                }
                other => Some(other),
            })
            .collect()
    }

    /// A sub-agent's turn ended (`interrupted`: it was stopped): it reports how.
    pub(super) fn task_turn_ended(&mut self, id: &str, interrupted: bool, cx: &mut Context<Self>) {
        let Some(d) = self.delegations.get(id).filter(|d| d.outcome.is_none()) else {
            return;
        };
        // Waiting for the connection, to go on once it's back (`recover`): not over yet.
        if self.pause(id).is_some_and(|p| p.offline) {
            return;
        }
        let (cancelled, plan) = (d.cancelled, d.plan.clone());
        let failed = self
            .thread(id)
            .is_some_and(|t| t.run_state == RunState::Failed);
        // Paused at a usage limit: it can't go on until the limit resets.
        let paused = self.pause(id).map(|p| (p.scope.label(), p.resets_at));
        // Sub-agents of its own still at work (Trek's, or its agent's in the background), or
        // reports from them it hasn't had: it isn't done until the turn after its last wake-up.
        let awaiting = self.awaits_trek_reports(id)
            || self
                .live
                .get(id)
                .is_some_and(|l| l.background_agents().next().is_some());
        if awaiting && !(interrupted || cancelled || failed || paused.is_some()) {
            return;
        }
        let items = self
            .live
            .get(id)
            .map(|l| l.items.to_vec())
            .unwrap_or_default();
        let outcome = if interrupted || cancelled {
            Outcome::Cancelled
        } else if let Some((label, resets)) = paused {
            // Not for good: resumed at the reset, it takes the task back up (`task_resumed`).
            if let Some(d) = self.delegations.get_mut(id) {
                d.limited = true;
            }
            let when = resets
                .map(|r| format!(", which resets {}", crate::time::reset_clock(r, self.now())))
                .unwrap_or_default();
            Outcome::Failed(format!(
                "It hit its {}{when}. Ask another model, or let it resume from its thread at the reset.",
                label.to_lowercase()
            ))
        } else if failed {
            Outcome::Failed(
                orch::last_error(&items).unwrap_or_else(|| "It stopped without saying why.".into()),
            )
        } else {
            Outcome::Done(
                orch::final_answer(&items, plan.as_deref())
                    .unwrap_or_else(|| "(It finished without saying anything.)".into()),
            )
        };
        self.finish_task(id, outcome, cx);
    }

    /// Sub-agent `id`'s session ended between turns while its agent's own sub-agents were still
    /// out: they went with it, and the turn their reports would have started never comes. Unless
    /// Trek's sub-agents will wake it yet, it's done, and failed.
    pub(super) fn background_agents_lost(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.delegations.get(id).is_none_or(|d| d.outcome.is_some())
            || self.awaits_trek_reports(id)
        {
            return;
        }
        let why = "Its session ended while its own sub-agents were still at work. Its thread keeps what it did.";
        self.finish_task(id, Outcome::Failed(why.into()), cx);
    }

    /// Sub-agent `id`'s agent's own sub-agents have all ended with no turn of its own open. It
    /// normally takes one for their reports, and reports itself as that ends; if it doesn't
    /// within `SELF_TURN_GRACE` (they were stopped, say), it's done as it stands.
    pub(super) fn background_agents_gone(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.delegations.get(id).is_none_or(|d| d.outcome.is_some()) {
            return;
        }
        let id = id.to_string();
        let check = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SELF_TURN_GRACE).await;
            let _ = this.update(cx, |ws, cx| {
                let idle = ws.live.get(&id).is_none_or(|l| {
                    l.turn_started.is_none() && l.background_agents().next().is_none()
                });
                if idle {
                    ws.task_turn_ended(&id, false, cx);
                }
            });
        });
        self.keep(check);
    }

    /// Reports from Trek's sub-agents of `id`, or of a call that waits for the person, are still
    /// to come (or to be heard).
    fn awaits_trek_reports(&self, id: &str) -> bool {
        !self.running_children(id).is_empty()
            || self.wakes.get(id).is_some_and(|w| !w.is_empty())
            || self.server_call_reports(id)
    }

    /// Sub-agent `id`, stopped by a usage limit, resumes at the reset (`send_resume`): it takes its
    /// task back up, its row runs again, and it reports to its parent when it's done.
    pub(super) fn task_resumed(&mut self, id: &str, cx: &mut Context<Self>) {
        let now = self.now();
        let Some(d) = self
            .delegations
            .get_mut(id)
            .filter(|d| d.limited && !d.cancelled)
        else {
            return;
        };
        d.limited = false;
        d.outcome = None;
        // The clock picks up where it stopped: the wait for the reset isn't work.
        if let Some(ended) = d.ended.take() {
            d.worked += (ended - d.since).max(0);
        }
        d.since = now;
        let parent = d.parent.clone();
        let _ = self.store.await_report(&parent, id);
        self.settle_task_row(&parent, id, ToolStatus::Running, String::new(), cx);
    }

    /// A sub-agent of `parent`'s that a usage limit paused won't resume: its parent has moved
    /// on (Stop, archiving).
    pub(super) fn forget_limited(&mut self, child: &str, cx: &mut Context<Self>) {
        let Some(d) = self.delegations.get_mut(child).filter(|d| d.limited) else {
            return;
        };
        d.limited = false;
        d.cancelled = true;
        if self.pause(child).is_some() {
            self.mutate_thread(child, cx, |t| t.paused = None);
            self.schedule_limits(cx);
        }
    }

    /// Sub-agent `child` ended as `outcome`: its row in the parent shows it, its session goes,
    /// and its answer reaches the parent: the calls waiting for it, else a message that wakes
    /// the parent (not when the parent's side stopped it).
    fn finish_task(&mut self, child: &str, outcome: Outcome, cx: &mut Context<Self>) {
        let now = self.now();
        let Some(d) = self
            .delegations
            .get_mut(child)
            .filter(|d| d.outcome.is_none())
        else {
            return;
        };
        d.outcome = Some(outcome.clone());
        d.ended = Some(now);
        d._stop = None;
        let (parent, waiters, silent) = (
            d.parent.clone(),
            std::mem::take(&mut d.waiters),
            d.cancelled,
        );
        let (status, output) = match &outcome {
            Outcome::Done(answer) => (
                ToolStatus::Done,
                orch::cap(
                    answer,
                    orch::RESULT_CAP,
                    "Open the sub-agent's thread for the rest.",
                ),
            ),
            Outcome::Failed(why) => (ToolStatus::Failed, why.clone()),
            Outcome::Cancelled => (ToolStatus::Denied, String::new()),
        };
        self.settle_task_row(&parent, child, status, output, cx);
        // Failed or stopped, it has no use for sub-agents of its own still at work.
        self.stop_children(child, cx);
        // Its work is done: its session (150–250 MB) goes. A message from the user starts it again.
        if let Some(tx) = self.live.get_mut(child).and_then(|l| l.commands.take()) {
            let _ = tx.try_send(Command::Shutdown);
        }
        self.retire_ipc_session(child);
        let answer = self.task_json(child, true);
        self.keep_from_muse_too(child, &parent, cx);
        let mut heard = false;
        for w in waiters {
            heard |= w.try_send(Reply::Done(Ok(answer.clone()))).is_ok();
        }
        if !heard && !silent {
            let report = Report {
                id: child.to_string(),
                title: self
                    .thread(child)
                    .map(|t| t.title.clone())
                    .unwrap_or_default(),
                model: self
                    .thread(child)
                    .map(|t| self.model_label(t))
                    .unwrap_or_default(),
                outcome,
                thread: None,
            };
            if let Err(e) = self.store.hold_report(&parent, &report) {
                tracing::warn!("keep the sub-agent's report: {e:#}");
            }
            self.wakes.entry(parent.clone()).or_default().push(report);
            self.gather_wakes(&parent, cx);
        } else {
            let _ = self.store.drop_report(&parent, child);
            self.parent_may_be_done(&parent, cx);
        }
        self.team_over(child, cx);
        cx.notify();
    }

    /// Wake `parent` with its reports once `GATHER` has passed: sub-agents that finish together
    /// reach it in one message.
    pub(super) fn gather_wakes(&mut self, parent: &str, cx: &mut Context<Self>) {
        if self.gathering.contains_key(parent) {
            return;
        }
        let id = parent.to_string();
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GATHER).await;
            let _ = this.update(cx, |ws, cx| {
                ws.gathering.remove(&id);
                ws.deliver_wakes(&id, cx);
            });
        });
        self.gathering.insert(parent.to_string(), task);
    }

    /// Reports a parent hadn't heard when Trek last quit, back in line for it: those held for it,
    /// and for each sub-agent the quit cut off, that it was. A parent whose own turn was cut off
    /// too (`cut_off`: it was waiting for an answer mid-turn) isn't woken: the user picks it up,
    /// and its reports go out once that turn is over (`parked`). So with one an earlier launch
    /// parked that the user hasn't picked up since: its transcript promised them for after their
    /// next message. Nor is a parent that's a sub-agent itself: its own answer would have nobody
    /// to go to (its parent hears it was cut off). What came of a server's call it made goes to the
    /// thread it worked for, which might have the same thing done again.
    pub(super) fn restore_wakes(&mut self, cut_off: &[String], cx: &mut Context<Self>) {
        let held = self.store.held_reports().unwrap_or_else(|e| {
            tracing::warn!("read held reports: {e:#}");
            vec![]
        });
        let mut parked_before: std::collections::HashMap<String, bool> =
            std::collections::HashMap::new();
        let mut waiting_parents: HashSet<String> = HashSet::new();
        for (mut parent, child, report) in held {
            if let Some(r) =
                (report.as_ref()).filter(|r| r.thread.as_deref() == Some(orch::A_SERVER))
                && let Some(above) = self.top_parent(&parent)
                && self.store.hold_report(&above, r).is_ok()
            {
                parent = above;
            }
            if self.thread(&parent).is_none() && !self.store.may_forget(&parent) {
                continue;
            }
            let alive = self
                .thread(&parent)
                .is_some_and(|t| t.archived_at.is_none() && t.parent_id.is_none());
            // Who it's of, for one that doesn't say.
            let named = || {
                let kid = (self.thread(&child).cloned())
                    .or_else(|| self.store.thread(&child).ok().flatten());
                kid.map(|t| (t.title.clone(), self.model_label(&t)))
                    .unwrap_or_default()
            };
            let report = match report {
                Some(mut r) if alive => {
                    if r.title.is_empty() && r.model.is_empty() {
                        (r.title, r.model) = named();
                    }
                    r
                }
                None if alive => {
                    let (title, model) = named();
                    let r = Report {
                        id: child.clone(),
                        title,
                        model,
                        outcome: Outcome::Failed(format!(
                            "{} Its thread keeps what it did; start it again if you still need it.",
                            orch::CUT_OFF
                        )),
                        thread: None,
                    };
                    let _ = self.store.hold_report(&parent, &r);
                    r
                }
                _ => {
                    let _ = self.store.drop_report(&parent, &child);
                    continue;
                }
            };
            let before = *parked_before.entry(parent.clone()).or_insert_with(|| {
                self.store
                    .items(&parent)
                    .is_ok_and(|items| still_parked(&items))
            });
            // Nothing runs by itself after a restart unless the user turned that on: a parent left
            // waiting on its sub-agents is a chat cut off like any other, and hears when it's
            // picked up.
            if !before && !cut_off.contains(&parent) && !self.settings.general.resume_interrupted {
                waiting_parents.insert(parent.clone());
            }
            let parked = before || cut_off.contains(&parent) || waiting_parents.contains(&parent);
            let line = if parked {
                &mut self.parked
            } else {
                &mut self.wakes
            };
            line.entry(parent).or_default().push(report);
        }
        // The quit ended its turn and the user will pick it up: its transcript says what's kept
        // for it, under the turn's "Interrupted" (one parked before says so already).
        let parked: Vec<(String, (usize, usize), bool)> = self
            .parked
            .iter()
            .filter(|(p, _)| cut_off.contains(p) || waiting_parents.contains(*p))
            .map(|(p, r)| {
                let servers = (r.iter())
                    .filter(|r| r.thread.as_deref() == Some(orch::A_SERVER))
                    .count();
                let threads =
                    (r.iter()).all(|r| r.thread.as_deref().is_some_and(|t| t != orch::A_SERVER));
                (p.clone(), (r.len() - servers, servers), threads)
            })
            .collect();
        for parent in &waiting_parents {
            if let Err(e) =
                self.store
                    .note_interrupted(parent, false, None, trek_core::store::now_ms())
            {
                tracing::warn!("note interrupted {parent}: {e:#}");
            }
        }
        for (parent, n, threads) in parked {
            self.ensure_loaded(&parent, cx);
            let agent = self
                .thread(&parent)
                .map(|t| t.agent.display_name())
                .unwrap_or_default();
            if let Some(live) = self.live.get_mut(&parent) {
                live.items.push(Item::Notice {
                    text: match threads {
                        true => threads_notice(&agent),
                        false => parked_notice(n, &agent),
                    },
                });
                live.revision += 1;
                self.persist_items(&parent, cx);
            }
        }
        if self.wakes.is_empty() {
            return;
        }
        // Threads cut off that go on by themselves have started by then: that they were cut off is
        // no news (`still_news`). One that couldn't is.
        let wait = if self.settings.general.resume_interrupted
            && (self.wakes.values().flatten()).any(super::lineage::says_cut_off)
        {
            Duration::from_millis(super::limits::LAUNCH_DELAY_MS as u64) + LAUNCH_WAKE.max(GATHER)
        } else {
            LAUNCH_WAKE
        };
        let task = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |ws, cx| {
                let parents: Vec<String> = ws.wakes.keys().cloned().collect();
                for p in parents {
                    ws.deliver_wakes(&p, cx);
                }
            });
        });
        self.keep(task);
    }

    /// `parent`'s agent read `child`'s answer itself: no message brings it again, whether it's
    /// in line for the next wake-up or kept for after the user's turn (`parked`). The parked
    /// notice already in the transcript keeps its count.
    pub(super) fn heard(&mut self, parent: &str, child: &str) {
        let mut had = false;
        for line in [&mut self.wakes, &mut self.parked] {
            if let Some(w) = line
                .get_mut(parent)
                .filter(|w| w.iter().any(|r| r.id == child))
            {
                w.retain(|r| r.id != child);
                had = true;
                if w.is_empty() {
                    line.remove(parent);
                }
            }
        }
        if had {
            let _ = self.store.drop_report(parent, child);
        }
    }

    /// `id` had its turn cut off by the last quit with reports kept for it: a turn of the user's
    /// has ended there since, so they go out now.
    /// Not after a turn that news of its threads started, once it has had as many as Trek allows:
    /// the rest waits for the user's next message.
    pub(super) fn unpark_wakes(&mut self, id: &str) {
        if !self.parked.contains_key(id) || self.capped(id) {
            return;
        }
        self.take_parked(id);
    }

    /// `id`'s parked reports are in line for its next wake-up.
    fn take_parked(&mut self, id: &str) {
        if let Some(reports) = self.parked.remove(id).filter(|r| !r.is_empty()) {
            self.wakes
                .entry(id.to_string())
                .or_default()
                .extend(reports);
        }
    }

    /// Whether `id`'s transcript promises kept reports for after the user's next message there.
    pub(super) fn promised_later(&self, id: &str) -> bool {
        match self.live.get(id).filter(|l| l.loaded) {
            Some(l) => still_parked(&l.items.to_vec()),
            None => self.store.items(id).is_ok_and(|i| still_parked(&i)),
        }
    }

    /// Say in `id`'s transcript that news of threads it started is kept for it, unless it says
    /// so already. `capped`: because it was woken as often as Trek allows.
    pub(super) fn say_news_kept(&mut self, id: &str, capped: bool, cx: &mut Context<Self>) {
        self.ensure_loaded(id, cx);
        let agent = self
            .thread(id)
            .map(|t| t.agent.display_name())
            .unwrap_or_default();
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if still_parked(&live.items.to_vec()) {
            return;
        }
        let notice = threads_notice(&agent);
        let text = if capped {
            let times = trek_core::lineage::MAX_PER_REQUEST;
            said!("notice-threads-woke", agent = &agent, count = times).and(" ", notice)
        } else {
            notice
        };
        // What the agent says next starts below it.
        live.streaming = None;
        live.reasoning = None;
        live.items.push(Item::Notice { text });
        live.revision += 1;
        self.persist_items(id, cx);
    }

    /// A sub-agent of `parent` ended without news for it: if `parent` is a sub-agent itself that
    /// was only waiting on it, idle with nothing left to hear, it's done too.
    fn parent_may_be_done(&mut self, parent: &str, cx: &mut Context<Self>) {
        let idle = self.live.get(parent).is_none_or(|l| {
            l.turn_started.is_none()
                && l.background_agents().next().is_none()
                && l.queued.iter().all(|q| q.from_agent())
                && !l.preparing
        });
        let waiting = !self.running_children(parent).is_empty()
            || self.wakes.get(parent).is_some_and(|w| !w.is_empty());
        if idle
            && !waiting
            && self
                .delegations
                .get(parent)
                .is_some_and(|d| d.outcome.is_none())
        {
            self.task_turn_ended(parent, false, cx);
        }
    }

    /// Wake `parent` with its sub-agents' reports, once it's free to take them: no turn running,
    /// nothing asked of the user, no message of theirs on its way. What it runs in the background
    /// (a dev server, a browser) doesn't hold them back. Not loaded (Trek just started, say), it's
    /// read first; reports go out once they're in its transcript.
    pub(super) fn deliver_wakes(&mut self, parent: &str, cx: &mut Context<Self>) {
        if self.thread(parent).is_none_or(|t| t.archived_at.is_some()) {
            for r in self.wakes.remove(parent).unwrap_or_default() {
                let _ = self.store.drop_report(parent, &r.id);
            }
            return;
        }
        if self.wakes.get(parent).is_none_or(|w| w.is_empty())
            || self.gathering.contains_key(parent)
        {
            return;
        }
        self.ensure_loaded(parent, cx);
        let busy = self.live.get(parent).is_some_and(|l| {
            l.turn_started.is_some() || !l.permissions.is_empty() || !l.held.is_empty() || l.loading
        }) || self.holds_messages(parent);
        // Paused at a usage limit, it hears them once the limit lifts (`limits_due`, a resume).
        let paused = self.pause(parent).is_some_and(|p| p.resets_at.is_some());
        if busy || paused {
            return;
        }
        // Woken by its sub-agents past the cap on news of its threads, it hears what was kept of
        // those too. Not what a restart kept: that waits for the user.
        let left = self.interrupted_offer(parent).is_some_and(|o| o.open());
        if self.parked.contains_key(parent) && !left && self.capped(parent) {
            self.take_parked(parent);
        }
        let mut reports = self.wakes.remove(parent).unwrap_or_default();
        for r in &reports {
            let _ = self.store.drop_report(parent, &r.id);
        }
        // What has changed since isn't news: a request answered, a thread picked up again.
        reports.retain(|r| self.still_news(r));
        if reports.is_empty() {
            cx.notify();
            return;
        }
        // Follow-ups still queued here were left by a turn that failed or stopped.
        if let Some(l) = self.live.get_mut(parent).filter(|l| !l.queued.is_empty()) {
            l.hold_queue = true;
        }
        self.send_to(parent, orch::wake_text(&reports), vec![], cx);
    }

    /// The sub-agents `id` waits on while its agent has no turn of its own running: Trek's still
    /// at work for it (their reports wake it), and its agent's own working in the background (it
    /// takes a turn when they report). A turn blocked in a call that waits for one counts too,
    /// as does one whose only calls still running are its agent's own sub-agents (Claude's
    /// `Task`, run in the foreground).
    /// Empty when it waits on nothing, or on the user.
    pub fn waiting_on(&self, id: &str) -> Vec<Waited> {
        if crate::machines::is_remote(id) {
            return self.machine_waiting_on(id);
        }
        let Some(live) = self.live.get(id) else {
            return vec![];
        };
        let Some(t) = self.thread(id) else {
            return vec![];
        };
        if !live.permissions.is_empty() || t.run_state == RunState::NeedsYou {
            return vec![];
        }
        let turn = live.turn_started.is_some();
        let mut out: Vec<Waited> = self
            .running_children(id)
            .into_iter()
            // Mid-turn, only those it's blocked on: a call still waiting for their answer.
            .filter(|c| {
                !turn
                    || self
                        .delegations
                        .get(&c.id)
                        .is_some_and(|d| d.waiters.iter().any(|w| !w.is_closed()))
            })
            .map(|c| {
                let model = self.model_label(c);
                Waited {
                    agent: c.agent.clone(),
                    name: format!("{model}: {}", c.title),
                    model: Some(model),
                    elapsed: self.task_elapsed(&c.id),
                }
            })
            .collect();
        if !turn {
            // Between turns, every one of its agent's own still at work is out in the background
            // (the turn's end closed the rest): as the sidebar and the transcript have them.
            out.extend(live.own_at_work(&t.agent).into_iter().map(|a| Waited {
                agent: a.agent,
                name: a.name,
                model: None,
                elapsed: a.elapsed,
            }));
        } else if out.is_empty() {
            // Mid-turn, blocked on its agent's own: the calls still running are all sub-agents.
            out.extend(live.blocked_on_tasks().map(|k| Waited {
                agent: t.agent.clone(),
                name: k.description.clone(),
                model: None,
                elapsed: k.started.elapsed(),
            }));
        }
        out
    }

    /// The sub-agents at work under `id` that can be stopped one by one (`stop_helper`), Trek's and
    /// its agent's own out in the background: what stops each, and its name.
    pub fn helpers_out(&self, id: &str) -> Vec<(Helper, String)> {
        let mut out: Vec<(Helper, String)> = self
            .running_children(id)
            .into_iter()
            .map(|c| {
                let name = format!("{}: {}", self.model_label(c), c.title);
                (Helper::Trek(c.id.clone()), name)
            })
            .collect();
        out.extend(self.live.get(id).into_iter().flat_map(|l| {
            l.background_agents()
                .filter(|b| b.task.stoppable && !b.stopping)
                .map(|b| (Helper::Own(b.task.id.clone()), b.task.title.clone()))
        }));
        out
    }

    /// Stop one sub-agent of `id`'s, and nothing else.
    pub fn stop_helper(&mut self, id: &str, helper: &Helper, cx: &mut Context<Self>) {
        match helper {
            Helper::Trek(child) => {
                if let Err(why) = self.stop_sub_agent(id, &orch::task_row(child), cx) {
                    cx.emit(super::WorkspaceEvent::Toast {
                        message: why.shown().into_owned(),
                        undo: None,
                    });
                }
            }
            Helper::Own(task) => self.stop_background(id, task, cx),
        }
    }

    /// Whether `id` waits on sub-agents with no turn of its own running: it counts as working
    /// (the Working group, the working header), not as a thread that's done. Reports on their
    /// way to it count too.
    pub fn waiting(&self, id: &str) -> bool {
        // A thread on another machine waits as its row there says (`busy_in_background`; a
        // machine too old to say, while it has sub-agents out).
        if crate::machines::is_remote(id) {
            return self.machines.waiting_one(id)
                && self.live.get(id).is_none_or(|l| l.permissions.is_empty());
        }
        let free = self
            .live
            .get(id)
            .is_some_and(|l| l.turn_started.is_none() && l.permissions.is_empty());
        free && self
            .thread(id)
            .is_some_and(|t| t.run_state == RunState::Idle)
            && !self.held_back(id)
            && (!self.waiting_on(id).is_empty()
                || self.wakes.get(id).is_some_and(|w| !w.is_empty()))
    }

    /// Threads that `waiting` holds for, worked out together (for the sidebar's sections).
    pub fn waiting_threads(&self) -> HashSet<String> {
        let mut maybe: HashSet<&str> = self
            .delegations
            .values()
            .filter(|d| d.outcome.is_none())
            .map(|d| d.parent.as_str())
            .collect();
        maybe.extend(
            self.live
                .iter()
                .filter(|(_, l)| {
                    l.background_agents().next().is_some()
                        || l.tasks.iter().any(|t| t.done.is_none())
                })
                .map(|(id, _)| id.as_str()),
        );
        maybe.extend(
            self.wakes
                .iter()
                .filter(|(_, w)| !w.is_empty())
                .map(|(id, _)| id.as_str()),
        );
        maybe
            .into_iter()
            .filter(|id| self.waiting(id))
            .map(str::to_string)
            .collect()
    }

    /// `id` won't hear the reports held for it: it was stopped from above, or by the user.
    pub(super) fn forget_wakes(&mut self, id: &str) {
        for r in self.wakes.remove(id).unwrap_or_default() {
            let _ = self.store.drop_report(id, &r.id);
        }
        self.gathering.remove(id);
    }

    /// Put away `id`'s sub-agents with it (archiving): any still at work stop, quietly.
    /// Returns who went, for the caller to take off screen.
    pub(super) fn archive_children(&mut self, id: &str, cx: &mut Context<Self>) -> Vec<String> {
        let mut archived = vec![];
        for child in self
            .descendants(id)
            .into_iter()
            .filter(|t| t.archived_at.is_none())
        {
            self.forget_limited(&child.id, cx);
            if let Some(d) = self.delegations.get_mut(&child.id) {
                d.cancelled = true;
            }
            if self.task_state(&child.id).live() {
                self.end_task_now(&child.id, cx);
            }
            if let Some(tx) = self.live.get_mut(&child.id).and_then(|l| l.commands.take()) {
                let _ = tx.try_send(Command::Shutdown);
            }
            let _ = self
                .store
                .update_thread(&child.id, |t| t.archived_at = Some(now_ms()));
            self.threads.retain(|t| t.id != child.id);
            self.threads_gen += 1;
            archived.push(child.id);
        }
        archived
    }

    /// Bring `id`'s sub-agents back with it (undoing an archive).
    pub(super) fn unarchive_children(&mut self, id: &str) {
        for child in self.descendants(id) {
            let _ = self
                .store
                .update_thread(&child.id, |t| t.archived_at = None);
        }
    }

    /// `id`'s sub-agents, all the way down, for deleting with it: their sessions stop.
    pub(super) fn drop_children(&mut self, id: &str, cx: &mut Context<Self>) -> Vec<Thread> {
        let all = self.descendants(id);
        for child in &all {
            if let Some(d) = self.delegations.get_mut(&child.id) {
                d.cancelled = true;
            }
            if self.task_state(&child.id).live() {
                self.end_task_now(&child.id, cx);
            }
            if let Some(tx) = self.live.get_mut(&child.id).and_then(|l| l.commands.take()) {
                let _ = tx.try_send(Command::Shutdown);
            }
            self.retire_ipc_session(&child.id);
            self.delegations.remove(&child.id);
        }
        all
    }

    /// What else someone is to know who has thread `id` archived or deleted (`verb`).
    pub fn leave_note(&self, id: &str, verb: &str) -> Option<Said> {
        let away = (self.carry_delete_note(id)).filter(|_| verb == "deleted");
        (self.sub_agents_note(id, verb == "deleted").into_iter())
            .chain(away)
            .reduce(|note, more| note.and(" ", more))
    }

    /// What archiving or deleting `id` does to its sub-agents, for the confirmation: `None`
    /// without any.
    pub fn sub_agents_note(&self, id: &str, deleting: bool) -> Option<Said> {
        let all = self.children(id);
        let running = all.iter().filter(|t| self.task_state(&t.id).live()).count();
        let n = all.len();
        let stop = match running {
            0 => "none",
            _ if n == 1 => "it",
            _ => "some",
        };
        (n > 0).then(|| match deleting {
            true => said!(
                "sub-agents-deleted",
                count = n,
                stop = stop,
                running = running
            ),
            false => said!(
                "sub-agents-archived",
                count = n,
                stop = stop,
                running = running
            ),
        })
    }
}

/// The same as `parked_notice`, of threads the agent started rather than sub-agents.
fn threads_notice(agent: &str) -> Said {
    said!("notice-parked-threads", agent = agent)
}

/// How the English of a parked notice ends, whichever Trek wrote it.
const PARKED_UNTIL: &str = "once your next message here is answered.";

/// Said in a thread whose turn a quit cut off while it waited on `n` sub-agents' reports: its
/// agent hears them after the user's next message there.
/// `servers` are answers to calls that waited for the user (`server_asks`).
fn parked_notice((n, servers): (usize, usize), agent: &str) -> Said {
    match n {
        0 => said!("notice-parked-call", agent = agent),
        _ if servers > 0 => {
            said!("notice-parked-reports", count = n + servers, agent = agent)
        }
        _ => said!("notice-parked-sub-agents", count = n, agent = agent),
    }
}

/// Whether a transcript still has reports parked: it says so after the user's last message.
fn still_parked(items: &[Item]) -> bool {
    let notice = items
        .iter()
        .rposition(|i| matches!(i, Item::Notice { text } if text.ends_with(PARKED_UNTIL)));
    let user = items.iter().rposition(
        |i| matches!(i, Item::User { text, aside: false, .. } if super::lineage::is_users(text)),
    );
    notice.is_some_and(|n| user.is_none_or(|u| u < n))
}

/// Steering a sub-agent from its row: the Mac's and the phone's. Trek's own runs in a thread of
/// its own, which takes anything a thread does; the agent's own (`SubTask`) only what its agent
/// lets Trek do (`SubAgentControl`).
impl Workspace {
    /// Stop the sub-agent on `thread`'s row `row` (a transcript item id): Trek's own, as
    /// `cancel_task` does, or the agent's own, by the call that started it, leaving its parent at
    /// work. `Err` says why it can't be.
    pub fn stop_sub_agent(
        &mut self,
        thread: &str,
        row: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), Said> {
        if crate::machines::is_remote(thread) {
            return self.machine_stop_sub_agent(thread, row, cx);
        }
        if let Some(child) = orch::task_of_row(row) {
            if self
                .thread(child)
                .is_none_or(|t| t.parent_id.as_deref() != Some(thread))
            {
                return Err(said!("sub-agent-not-its"));
            }
            if self.task_state(child).live() {
                self.stop_task(child, cx);
            }
            return Ok(());
        }
        let gone = || said!("sub-agent-no-thread");
        let agent = self
            .thread(thread)
            .map(|t| t.agent.clone())
            .ok_or_else(gone)?;
        let live = self.live.get(thread).ok_or_else(gone)?;
        if !live.tasks.iter().any(|t| t.id == row && t.done.is_none()) {
            return Err(said!("sub-agent-finished"));
        }
        let background = live
            .background_agents()
            .find(|b| b.task.call.as_deref() == Some(row) && b.task.stoppable)
            .map(|b| b.task.id.clone());
        let tx = (live.commands.clone()).ok_or_else(|| said!("sub-agent-session-ended"))?;
        // One out in the background stops as background work does (Stop in the working bar).
        if let Some(task) = background {
            self.stop_background(thread, &task, cx);
            return Ok(());
        }
        if !trek_agents::SubAgentControl::of(&agent).stop {
            return Err(said!("sub-agent-no-stop", agent = agent.display_name()));
        }
        let _ = tx.try_send(Command::StopTask { id: row.into() });
        if let Some(t) =
            (self.live.get_mut(thread)).and_then(|l| l.tasks.iter_mut().find(|t| t.id == row))
        {
            t.stopped = true;
        }
        // Still out `STOP_WAIT` later, the agent wouldn't stop it, so how it ends is its own doing.
        let (id, row) = (thread.to_string(), row.to_string());
        let kept_on = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(super::STOP_WAIT).await;
            let _ = this.update(cx, |ws, _| {
                if let Some(t) = (ws.live.get_mut(&id))
                    .and_then(|l| l.tasks.iter_mut().find(|t| t.id == row && t.done.is_none()))
                {
                    t.stopped = false;
                }
            });
        });
        self.keep(kept_on);
        Ok(())
    }

    /// Send the agent's own sub-agent on `thread`'s row `row` a message mid-run, where its agent
    /// takes one (`SubAgentControl::message`). It shows in the sub-agent's transcript at once.
    pub fn message_sub_agent(
        &mut self,
        thread: &str,
        row: &str,
        text: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), Said> {
        let text = text.trim();
        if text.is_empty() {
            return Err(said!("sub-agent-write-something"));
        }
        if crate::machines::is_remote(thread) {
            return self.machine_message_sub_agent(thread, row, text, cx);
        }
        let gone = || said!("sub-agent-no-thread");
        let ended = || said!("sub-agent-session-ended");
        let agent = self
            .thread(thread)
            .map(|t| t.agent.clone())
            .ok_or_else(gone)?;
        if !trek_agents::SubAgentControl::of(&agent).message {
            return Err(trek_agents::SubAgentControl::no_message(&agent).into());
        }
        let live = self.live.get_mut(thread).ok_or_else(gone)?;
        if !live.tasks.iter().any(|t| t.id == row && t.done.is_none()) {
            return Err(said!("sub-agent-finished"));
        }
        let tx = live.commands.clone().ok_or_else(ended)?;
        tx.try_send(Command::MessageTask {
            id: row.into(),
            text: text.into(),
        })
        .map_err(|_| ended())?;
        live.sub_logs
            .entry(row.to_string())
            .or_default()
            .told(text.into());
        live.revision += 1;
        self.persist_soon(thread, cx);
        cx.notify();
        Ok(())
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Workspace {
    /// `parent` has reports in line that a delivery already tried and held back.
    pub fn wakes_held(&self, parent: &str) -> bool {
        !self.gathering.contains_key(parent)
            && self.wakes.get(parent).is_some_and(|w| !w.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::{Waited, parked_notice, still_parked, waiting_label};
    use std::time::Duration;
    use trek_core::AgentId;

    fn on(model: Option<&str>) -> Waited {
        Waited {
            agent: AgentId::Codex,
            name: String::new(),
            model: model.map(str::to_string),
            elapsed: Duration::ZERO,
        }
    }

    #[test]
    fn the_wait_names_who_by_model_and_counts_the_rest() {
        assert_eq!(waiting_label(&[on(Some("Sol"))]), "Waiting on Sol");
        assert_eq!(
            waiting_label(&[on(Some("Sol")), on(Some("Opus 5.5"))]),
            "Waiting on Sol and Opus 5.5"
        );
        assert_eq!(
            waiting_label(&[on(Some("Sol")), on(Some("Sol"))]),
            "Waiting on 2 sub-agents",
            "two on one model aren't one"
        );
        assert_eq!(
            waiting_label(&[on(Some("Sol")), on(None)]),
            "Waiting on Sol and a sub-agent"
        );
        assert_eq!(waiting_label(&[on(None)]), "Waiting on a sub-agent");
        assert_eq!(
            waiting_label(&[on(None), on(None), on(Some("Sol"))]),
            "Waiting on 3 sub-agents"
        );
        assert_eq!(waiting_label(&[]), "");
    }

    #[test]
    fn reports_stay_parked_until_the_user_says_something() {
        use trek_core::store::Item;
        let user = |t: &str| Item::User {
            text: t.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        };
        let notice = Item::Notice {
            text: parked_notice((2, 0), "Codex"),
        };
        assert!(still_parked(&[
            user("go"),
            Item::Notice {
                text: trek_core::store::INTERRUPTED_BY_QUIT.into()
            },
            notice.clone()
        ]));
        for n in [(1, 0), (2, 1), (0, 1)] {
            let text = parked_notice(n, "Codex");
            assert!(still_parked(&[user("go"), Item::Notice { text }]), "{n:?}");
        }
        assert!(
            !still_parked(&[user("go"), notice.clone(), user("carry on")]),
            "picked up"
        );
        let from = trek_core::queue::Sender {
            thread: "another".into(),
            name: "Parser".into(),
        };
        let peers = trek_core::queue::Queued::from_peer(from, "carry on").text;
        assert!(
            still_parked(&[user("go"), notice.clone(), user(&peers)]),
            "another thread's agent isn't the user"
        );
        assert!(
            still_parked(&[
                user("go"),
                notice.clone(),
                Item::User {
                    text: "and this?".into(),
                    images: vec![],
                    at: None,
                    resume: None,
                    aside: true
                }
            ]),
            "a side question isn't a turn of the thread's"
        );
        assert!(
            !still_parked(&[
                user("go"),
                Item::Assistant {
                    text: "Done.".into()
                }
            ]),
            "nothing was parked"
        );
    }
}
