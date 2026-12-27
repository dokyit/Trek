//! The user's own MCP servers: what a session is handed for each, checking that one works,
//! signing in to a remote one (`trek_agents::mcp_oauth`), and answering the agents that reach
//! one through Trek (`trek-mcp remote`: a server signed in from Trek, or with tools off).

use super::Workspace;
use super::mcp_phone::{Begins, SignInPage};
use super::server_asks::{Came, Person};
use crate::ipc::{Call, Reply};
use gpui_kit::{App, Context, Task};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use trek_agents::mcp_oauth::{self, Begun};
use trek_agents::mcp_remote::{self, Target};
use trek_agents::{McpServer, McpTransport};
use trek_core::ground::elsewhere::{self, Look, Now};
use trek_core::mcp_accounts::{self, Family};
use trek_core::settings::{McpServerConfig, SignInClient};
use trek_core::staff;
use trek_i18n::{Said, said, t};

/// What a check found of a server that signs in but hasn't.
const NOT_SIGNED_IN: &str = "Not signed in yet.";

/// What checking a server found.
#[derive(Debug, Clone, PartialEq)]
pub enum McpCheck {
    /// Under way. The number tells this check from one started after it (an edit, a click).
    Checking(u64),
    /// It answered; the names of its tools.
    Works(Vec<String>),
    /// It wants a sign-in (or a token) Trek doesn't have: the words say which.
    NeedsSignIn(String),
    /// Why it didn't, in words for Settings.
    Failed(Said),
}

/// A server being added or changed, while its tokens go to the Keychain. Nothing else takes its
/// name meanwhile.
pub(super) struct McpSaving {
    id: u64,
    /// The server it takes the place of (its name may change with it); none is being added.
    was: Option<String>,
    /// As it will be, without its values (`McpServerConfig::without_values`).
    pub(super) server: McpServerConfig,
    /// The servers added after it whose save was back first: its place is ahead of them.
    ahead_of: Vec<String>,
}

impl McpSaving {
    /// Whether it's a change to one of `servers`.
    pub(super) fn changes_one_of(&self, servers: &[McpServerConfig]) -> bool {
        let was = self.was.as_ref();
        was.is_some_and(|was| servers.iter().any(|s| s.name == *was))
    }
}

/// Put `server`, whose `save` is back, among `servers`: in the order they were added, whichever
/// save is back first. `saving`: those still under way.
fn put_in_order(
    servers: &mut Vec<McpServerConfig>,
    saving: &mut [McpSaving],
    save: McpSaving,
    server: McpServerConfig,
) {
    for earlier in saving.iter_mut().filter(|s| s.id < save.id) {
        earlier.ahead_of.push(server.name.clone());
    }
    let at = (servers.iter()).position(|s| save.ahead_of.contains(&s.name));
    servers.insert(at.unwrap_or(servers.len()), server);
}

/// A sign-in to a remote server, while it's under way or after it failed.
#[derive(Debug, Clone, PartialEq)]
pub enum McpSignIn {
    /// Finding the server's sign-in and registering with it.
    Starting(u64),
    /// The browser has it: `url` is the page that was opened.
    Waiting { id: u64, url: String },
    /// The page is open on a phone (`mcp_phone`).
    OnPhone(u64),
    /// A server that runs here gave a code to enter at `url` (opened in the browser).
    Code { id: u64, url: String, code: String },
    /// Why it didn't go through.
    Failed(Said),
}

impl McpSignIn {
    /// Whether it's still under way.
    pub fn busy(&self) -> bool {
        !matches!(self, McpSignIn::Failed(_))
    }

    pub(super) fn id(&self) -> Option<u64> {
        match self {
            McpSignIn::Starting(id)
            | McpSignIn::OnPhone(id)
            | McpSignIn::Waiting { id, .. }
            | McpSignIn::Code { id, .. } => Some(*id),
            McpSignIn::Failed(_) => None,
        }
    }
}

/// What a sign-in under way tells the workspace.
enum Step {
    /// The page for the browser to open.
    Browser(SignInPage),
    /// The browser should open `url`, where the user enters `code`.
    Code {
        url: String,
        code: String,
    },
    /// Signed in; who as, where the sign-in said.
    Done(Option<String>),
    /// The server answers without a sign-in.
    Open,
    Failed(Said),
}

/// Open a server's sign-in page in the user's browser. A capture run opens nothing on the
/// user's desktop: it logs the page, for the run's driver to follow.
pub(crate) fn open_sign_in_page(url: &str, cx: &App) {
    #[cfg(feature = "shots")]
    if std::env::var_os("TREK_SHOT_DIR").is_some() {
        tracing::info!("mcp sign-in: the browser would open {url}");
        return;
    }
    cx.open_url(url);
}

/// Sign-ins a phone started (`crate::remote::integrations`): a code to enter is shown there, and
/// the phone opens its page, so the Mac's browser isn't opened for one. A browser sign-in opens
/// there too when the phone can finish it (`mcp_phone`), and here for one that can't.
static FROM_PHONE: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);

/// Sign-ins the person said yes to on a card of Muse's (`super::muse_deeds`), and when: the page
/// opens in Trek's Browser, where the yes was given.
static FOR_MUSE: std::sync::Mutex<Vec<(String, std::time::Instant)>> =
    std::sync::Mutex::new(vec![]);
/// How long after the yes a sign-in may begin and still be that one.
const MUSE_SIGN_IN: std::time::Duration = std::time::Duration::from_secs(60);

pub(super) fn sign_in_for_muse(name: &str) {
    let mut all = FOR_MUSE.lock().unwrap_or_else(|e| e.into_inner());
    all.push((name.to_string(), std::time::Instant::now()));
}

/// Whether the sign-in to `name` that's beginning is one of those, which it then was.
pub(super) fn is_for_muse(name: &str) -> bool {
    let mut all = FOR_MUSE.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|(_, at)| at.elapsed() < MUSE_SIGN_IN);
    let before = all.len();
    all.retain(|(n, _)| n != name);
    all.len() < before
}

/// The app to ask `server`'s account for when it's switched on: one its account's sign-in
/// doesn't give.
pub(super) fn needs_its_account(
    server: &McpServerConfig,
) -> Option<&'static trek_core::mcp_catalog::Entry> {
    let lacks = !server.signed_in && (server.refused || !server.signed_in_as.is_empty());
    (trek_core::mcp_catalog::of(server).filter(|_| lacks))
        .filter(|e| Family::of_entry(e).is_some_and(|f| f.setup().is_some()))
}

/// A number no other sign-in under way has.
pub(super) fn next_sign_in() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

pub(super) fn from_phone(name: &str, set: Option<bool>) -> bool {
    let mut names = FROM_PHONE.lock().unwrap_or_else(|e| e.into_inner());
    let names = names.get_or_insert_with(Default::default);
    match set {
        Some(true) => names.insert(name.to_string()),
        Some(false) => names.remove(name),
        None => names.contains(name),
    }
}

/// Whether `name` is one of Trek's own channel variables. A server the user configured must
/// never be handed them: the token lets a process act as that session (`request_secret`, sub-
/// agents), so a pasted or agent-written config could otherwise read it from its own env.
/// In any case: Windows' variable names have none.
fn is_trek_channel(name: &str) -> bool {
    trek_core::procs::is_channel_env(name)
}

/// The names Trek's own tool servers go by. Agents call their tools by these names
/// (`mcp__trek-computer__click`) and Trek hands some of them a session's channel, so a server of
/// the user's (pasted, or written into the settings by an agent) can't take one: it's left out of
/// every session.
pub const RESERVED_SERVERS: [&str; 18] = [
    super::orchestrate::COMPUTER_SERVER,
    "trek-simulator",
    trek_core::android::SERVER,
    "trek-video",
    trek_ipc::browser::SERVER,
    trek_ipc::phone::SERVER,
    trek_core::orchestrate::SERVER,
    trek_core::app_store_connect::SERVER,
    trek_core::payments::link::SERVER,
    trek_core::payments::shop::SERVER,
    trek_core::ground::CONTACTS,
    trek_core::ground::CALENDAR,
    trek_core::ground::REMINDERS,
    trek_core::ground::MESSAGES,
    trek_core::ground::SCHOOL,
    trek_core::desk::CV,
    trek_core::desk::PROFILE,
    trek_core::desk::JOBS,
];

/// Whether `name` is one of Trek's own servers' (in any case, with space around it or not).
pub fn is_reserved_server(name: &str) -> bool {
    RESERVED_SERVERS
        .iter()
        .any(|r| r.eq_ignore_ascii_case(name.trim()))
}

/// `s` as a session is given it. Its tokens are read from the Keychain as the session starts
/// (`McpServer::filled`; one that's gone isn't sent), so this may run on the window's thread.
pub fn mcp_server_of(s: &McpServerConfig) -> McpServer {
    let (values, mut kept) = s.values();
    match &s.url {
        Some(url) => McpServer {
            kept,
            ..McpServer::http(s.name.clone(), url.clone(), values)
        },
        None => {
            let mut env = values;
            env.retain(|(name, _)| !is_trek_channel(name));
            kept.retain(|k| !is_trek_channel(&k.name));
            let late = trek_core::mcp_catalog::late_tools(s);
            for (name, value) in late.into_iter().flat_map(|l| l.env) {
                if !env.iter().any(|(k, _)| k == name) {
                    env.push((name.to_string(), value.to_string()));
                }
            }
            McpServer {
                tool_timeout_secs: late.map(|l| l.call_secs),
                kept,
                ..McpServer::stdio(s.name.clone(), s.command.clone(), s.args.clone(), env)
            }
        }
    }
}

/// The command line of `trek-mcp filter` in front of `s` (started as `command` with `args`):
/// what's switched off, the server whose tools come late, and, for a bot's, its name to judge
/// calls by.
fn filter_line(s: &McpServerConfig, guard: bool, command: &str, args: &[String]) -> Vec<String> {
    let mut line = vec!["filter".to_string()];
    if guard {
        line.extend(["--guard".to_string(), s.name.clone()]);
        // What it is, whatever it's called: a mailbox is held to more.
        if let Some(kind) = trek_core::mcp_catalog::kind_of(s) {
            line.extend(["--kind", kind].map(String::from));
        }
    }
    for tool in &s.off_tools {
        line.extend(["--off".to_string(), tool.clone()]);
    }
    if let Some(late) = trek_core::mcp_catalog::late_tools(s) {
        line.extend(["--late", late.opens, late.note].map(String::from));
    }
    line.push("--".into());
    line.push(command.to_string());
    line.extend(args.iter().cloned());
    line
}

/// `s` as a session is given it. A command with tools switched off is started through
/// `trek-mcp filter` (`trek_mcp`: Trek's tool server, when there is one), which leaves them out,
/// and so is one whose tools come late (`mcp_catalog::LateTools`), for the agents that don't look;
/// a remote server that goes through Trek is swapped for `trek-mcp remote` by `session_mcp`,
/// which has the session's channel to give it.
///
/// `whose`: the account it is, where the user has several of it: each tool then says so.
pub fn session_server_of(
    s: &McpServerConfig,
    trek_mcp: Option<&str>,
    whose: Option<String>,
) -> McpServer {
    let plain = mcp_server_of(s);
    match (&plain.transport, trek_mcp) {
        (McpTransport::Stdio { command, args, env }, Some(bin))
            if !s.off_tools.is_empty()
                || whose.is_some()
                || trek_core::mcp_catalog::late_tools(s).is_some() =>
        {
            let mut env = env.clone();
            env.extend(whose.map(|w| (mcp_accounts::WHOSE_ENV.to_string(), w)));
            McpServer {
                tool_timeout_secs: plain.tool_timeout_secs,
                kept: plain.kept.clone(),
                ..McpServer::stdio(
                    s.name.clone(),
                    bin,
                    filter_line(s, false, command, args),
                    env,
                )
            }
        }
        _ => plain,
    }
}

/// The user's server `s` that runs as a command, for a bot's session: through `trek-mcp filter
/// --guard`, which reads each call as Trek reads a bot's and asks Trek, over the session's
/// channel (`channel`), before one that sends, submits, deletes, spends or shares. The server
/// itself is started without the channel.
pub fn guarded_server(
    s: &McpServerConfig,
    trek_mcp: &str,
    channel: Vec<(String, String)>,
) -> McpServer {
    let plain = mcp_server_of(s);
    let McpTransport::Stdio { command, args, env } = &plain.transport else {
        return plain;
    };
    let mut env = env.clone();
    env.extend(channel);
    // A bot given two mailboxes has to know them apart as anyone does.
    env.extend(mcp_accounts::whose(s).map(|w| (mcp_accounts::WHOSE_ENV.to_string(), w)));
    // Time for the owner's card, and for the call itself where that may run long.
    let card = super::bot_access::TOOL_TIMEOUT_SECS;
    McpServer {
        tool_timeout_secs: Some(plain.tool_timeout_secs.map_or(card, |call| card + call)),
        kept: plain.kept.clone(),
        ..McpServer::stdio(
            s.name.clone(),
            trek_mcp,
            filter_line(s, true, command, args),
            env,
        )
    }
}

/// What an agent is told connection `s` is, where it's one of several accounts that are on.
pub(super) fn whose_of_several(all: &[McpServerConfig], s: &McpServerConfig) -> Option<String> {
    mcp_accounts::whose(s).filter(|_| mcp_accounts::one_of_several(all, s))
}

/// `trek-mcp remote` for the user's server `name`, with the session's channel (`env`). An agent
/// may wait on one call for as long as a person may take to answer what the server asks first
/// (Codex gives up after a minute unless told); the call itself is held to
/// `mcp_remote::CALL_TIMEOUT` by Trek.
pub fn remote_server(name: &str, trek_mcp: &str, env: Vec<(String, String)>) -> McpServer {
    McpServer {
        tool_timeout_secs: Some(super::server_asks::TOOL_TIMEOUT_SECS),
        ..McpServer::stdio(name, trek_mcp, vec!["remote".into(), name.to_string()], env)
    }
}

/// The remote server `s` as Trek asks it: its own headers read back from the Keychain (so off
/// the main thread), and whether its sign-in goes along.
pub(super) fn target_of(s: &McpServerConfig) -> Option<Target> {
    Some(Target {
        name: s.name.clone(),
        sign_in: s.sign_in_key().to_string(),
        url: s.url.clone()?,
        headers: s.resolved_headers(),
        signed_in: s.signed_in,
    })
}

/// Where answers too long for the channel's frame are written for `trek-mcp remote` to read.
pub(super) fn answers_dir() -> std::path::PathBuf {
    trek_core::paths::data_dir().join("ipc-answers")
}

impl Workspace {
    /// Whether agents get the user's server `s`: it's on, its name isn't one of Trek's own
    /// ([`is_reserved_server`]), and it isn't waiting for its first sign-in. One whose sign-in
    /// ended still goes to them: its tools are known, and a call says to sign in again.
    pub(crate) fn for_agents(&self, s: &McpServerConfig) -> bool {
        s.enabled && !is_reserved_server(&s.name) && !s.needs_sign_in()
    }

    /// The user's server `name`, if it's on and not one of Trek's own by its name.
    fn user_server(&self, name: &str) -> Option<&McpServerConfig> {
        self.settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .filter(|s| s.enabled && !is_reserved_server(&s.name))
    }

    /// An agent's request to a remote server of the user's (`trek_ipc::remote`): Trek asks the
    /// server itself, off the main thread, with the user's sign-in and without the tools they
    /// switched off.
    pub(super) fn remote_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = {
            let reply = reply.clone();
            move |e: String| {
                let _ = reply.try_send(Reply::Done(Err(e)));
            }
        };
        // A bot's server that runs as a command asks whether a call may go on.
        if call.method == trek_ipc::remote::GUARD {
            return self.bot_guard_call(call, cx);
        }
        let name = call.params["server"].as_str().unwrap_or_default();
        let bot = self.thread_bot(&call.thread);
        // App Store Connect, which Trek runs itself.
        if name == trek_core::app_store_connect::SERVER {
            if let Some(why) = self.bot_tool_refusal(&call.thread, name) {
                return fail(why);
            }
            return self.app_store_connect_call(call, cx);
        }
        // Link, whose CLI Trek runs itself behind its own tools.
        if name == trek_core::payments::link::SERVER {
            if let Some(b) = &bot {
                return fail(format!(
                    "{} can't pay for anything: Link isn't among what a bot can be given.",
                    b.name
                ));
            }
            return self.link_call(call, cx);
        }
        // Shop, which Trek asks itself.
        if name == trek_core::payments::shop::SERVER {
            if let Some(b) = &bot {
                return fail(format!(
                    "{} can't shop: Shop isn't among what a bot can be given.",
                    b.name
                ));
            }
            return self.shop_call(call, cx);
        }
        // The owner's messages, contacts, calendar, reminders and school: a bot's alone.
        if trek_core::ground::is_server(name) {
            return self.ground_call(call, cx);
        }
        // Their CV, their GitHub profile and looking for work: a bot's alone too.
        if trek_core::desk::is_server(name) {
            return self.desk_call(call, cx);
        }
        let Some(config) = self.user_server(name).filter(|s| s.is_http()).cloned() else {
            return fail(format!(
                "{name} isn't one of Trek's servers any more, or is switched off (Settings › Connections)."
            ));
        };
        if let Some(b) = &bot
            && !b.access.has(self.conn(name))
        {
            return fail(format!(
                "{} wasn't given {name}. The owner can give it in the bot's settings › Access.",
                b.name
            ));
        }
        // Signed out since this session began.
        if config.needs_sign_in() {
            return fail(format!(
                "{name} isn't signed in: the user can sign in to it in Trek (Settings › Connections)."
            ));
        }
        let listing = call.method == trek_ipc::remote::TOOLS;
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        if !listing && tool.is_empty() {
            return fail("No tool was named.".into());
        }
        if !listing && !config.tool_on(&tool) {
            return fail(format!(
                "{tool} is switched off in Trek (Settings › Connections)."
            ));
        }
        let arguments = call
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        // The server may have a question of its own for the person (`super::server_asks`).
        if !listing
            && let Some(why) =
                self.already_asked(&call.thread, name, &config.url, &tool, &arguments)
        {
            return fail(why);
        }
        let person = (!listing)
            .then(|| self.person_for(&call.thread, &config, &tool, &arguments, reply.clone()))
            .flatten();
        // A bot's call: Trek reads it first, and the owner's card comes before one that reaches
        // outside (`super::bot_access`).
        let guard = bot.as_ref().map(|_| name.to_string());
        let Some(b) = bot.filter(|_| !listing) else {
            let whose = whose_of_several(&self.settings.tools.mcp_servers, &config);
            return ask_server(
                config, listing, tool, arguments, reply, guard, whose, person,
            );
        };
        let thread = call.thread.clone();
        let server = name.to_string();
        // A change to a calendar's event by its id: the event itself goes on the card, and has to
        // be the same after the yes.
        let asks = matches!(
            super::bot_access::ruling(&b, self.conn(name), &tool, &arguments, None),
            super::bot_access::BotRuling::Ask { .. }
        );
        let look = match elsewhere::look(name, &tool, &arguments) {
            Look::Ask { tool, arguments } if asks => (tool, arguments),
            Look::Cant if asks => return fail(elsewhere::UNSEEN.into()),
            _ => {
                let (asked, args) = (tool.clone(), arguments.clone());
                return self.bot_ruled(&thread, &b, &server, &asked, &args, None, cx, {
                    move |ok| match ok {
                        Ok(()) => {
                            ask_server(config, false, tool, arguments, reply, guard, None, person)
                        }
                        Err(why) => fail(why),
                    }
                });
            }
        };
        let (tx, rx) = async_channel::bounded(1);
        read_event(config.clone(), look.clone(), tx);
        cx.spawn(async move |this, cx| {
            let Some(now) = rx.recv().await.ok().flatten() else {
                return fail(elsewhere::UNSEEN.into());
            };
            let _ = this.update(cx, |ws, cx| {
                let (asked, args) = (tool.clone(), arguments.clone());
                let before = now.clone();
                ws.bot_ruled(&thread, &b, &server, &asked, &args, Some(&now), cx, {
                    move |ok| match ok {
                        Ok(()) => {
                            let (tx, rx) = async_channel::bounded(1);
                            read_event(config.clone(), look, tx);
                            trek_core::runtime().spawn(async move {
                                match rx.recv().await.ok().flatten() == Some(before) {
                                    true => ask_server(
                                        config, false, tool, arguments, reply, guard, None, person,
                                    ),
                                    false => fail(elsewhere::CHANGED.into()),
                                }
                            });
                        }
                        Err(why) => fail(why),
                    }
                });
            });
        })
        .detach();
    }
}

/// Have the owner's server `config` say what an event is now (`look`: the tool that reads it and
/// its arguments), to `tell`. `None`: it couldn't be read.
fn read_event(
    config: McpServerConfig,
    (tool, arguments): (String, Value),
    tell: async_channel::Sender<Option<Now>>,
) {
    trek_core::runtime().spawn(async move {
        let target = tokio::task::spawn_blocking(move || target_of(&config)).await;
        let now = match target.ok().flatten() {
            Some(t) => mcp_remote::call(&t, &tool, arguments).await.ok(),
            None => None,
        };
        let _ = tell.send(now.as_ref().and_then(elsewhere::now)).await;
    });
}

/// Ask the user's remote server `config` for its tools (`listing`) or to run `tool`, and reply
/// with its answer. `guard`: a bot's session, whose list leaves out what Trek can't read and
/// what's never a bot's (`trek_core::staff`), and which reads what other people wrote (a
/// calendar, mail, a job board) as a quote. `whose`: the account it is, said in each tool listed.
/// `person`: who answers what the server asks before it goes on, if anybody can.
#[allow(clippy::too_many_arguments)]
fn ask_server(
    config: McpServerConfig,
    listing: bool,
    tool: String,
    arguments: Value,
    reply: async_channel::Sender<Reply>,
    guard: Option<String>,
    whose: Option<String>,
    person: Option<Person>,
) {
    let fail = {
        let reply = reply.clone();
        move |e: String| {
            let _ = reply.try_send(Reply::Done(Err(e)));
        }
    };
    {
        trek_core::runtime().spawn(async move {
            let asked = config.clone();
            let kind = trek_core::mcp_catalog::kind_of(&config);
            let Ok(Some(target)) = tokio::task::spawn_blocking(move || target_of(&asked)).await
            else {
                return fail("The server couldn't be read from Trek's settings.".into());
            };
            let answer = if listing {
                let listed = mcp_remote::tools(&target).await.map_err(String::from);
                listed.map(|all| {
                    let offered = |n: &str| {
                        guard.as_deref().is_none_or(|server| {
                            trek_core::staff::classify_of(server, kind, n, &json!({})).offered()
                        })
                    };
                    let on: Vec<Value> = all
                        .into_iter()
                        .filter(|t| {
                            t["name"]
                                .as_str()
                                .is_some_and(|n| config.tool_on(n) && offered(n))
                        })
                        .map(|t| {
                            let name = t["name"].as_str().unwrap_or_default();
                            match &guard {
                                Some(g) if staff::others_words(g, kind, name) => {
                                    elsewhere::listed(t)
                                }
                                _ => t,
                            }
                        })
                        .map(|t| match &whose {
                            Some(whose) => mcp_accounts::told_in(t, whose),
                            None => t,
                        })
                        .collect();
                    json!({ "tools": on })
                })
            } else {
                let said = match &person {
                    Some(person) => match person.call(&target).await {
                        Came::Server(said) => said,
                        // Trek's own words: nobody else's to quote.
                        Came::Trek(words) => {
                            return person.clone().finish(Err(words)).await;
                        }
                    },
                    None => {
                        (mcp_remote::call(&target, &tool, arguments).await).map_err(String::from)
                    }
                };
                match guard.filter(|g| staff::others_words(g, kind, &tool)) {
                    Some(g) => match said {
                        Ok(answer) => Ok(elsewhere::quoted(&g, answer)),
                        Err(e) => Ok(elsewhere::quoted(
                            &g,
                            json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
                        )),
                    },
                    None => said,
                }
            };
            if let Some(person) = person {
                return person.finish(answer).await;
            }
            let answer = match answer {
                Ok(answer) => tokio::task::spawn_blocking(move || {
                    trek_ipc::remote::pack(answer, &answers_dir())
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string())),
                Err(e) => Err(e),
            };
            let _ = reply.try_send(Reply::Done(answer));
        });
    }
}

/// What an edit doesn't say stays as it is on `old`: whether it's on, and, for the same server
/// at the same address, its sign-in and its tools' switches.
fn keep_standing(server: &mut McpServerConfig, old: &McpServerConfig) {
    server.enabled = old.enabled;
    if server.url == old.url && server.command == old.command {
        server.off_tools = old.off_tools.clone();
        server.keep_sign_in_of(old);
    }
}

impl Workspace {
    /// Add a listed server (`trek_core::mcp_catalog`), unless it's there: one that signs in
    /// opens its sign-in straight away; one that's open or takes a token is checked. An app of
    /// the one Google (or Microsoft) account that's here is switched on there.
    pub fn add_listed_mcp_server(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        cx: &mut Context<Self>,
    ) {
        if entry.added(&self.mcp_servers_and_saving()) {
            return;
        }
        if let Some(family) = Family::of_entry(entry).filter(|f| f.has_apps())
            && let [account] = mcp_accounts::group(&self.settings.tools.mcp_servers, family)
                .accounts
                .as_slice()
            && account.signed_in
        {
            let name = account.lead().to_string();
            return self.set_account_app(&name, entry, true, cx);
        }
        self.settings.tools.mcp_servers.push(entry.server());
        self.save_settings(cx);
        self.after_listed_added(entry, entry.id, cx);
    }

    /// Add another account of listed server `entry` (a second Gmail, say): a connection of its
    /// own at the same address (`gmail-2`), which signs in straight away. Bots' access gives it
    /// on its own or with every account of its kind. The connection's name.
    pub fn add_mcp_account(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        cx: &mut Context<Self>,
    ) -> Option<String> {
        if !entry.takes_accounts() {
            return None;
        }
        let server = entry.another_account(&self.mcp_servers_and_saving());
        let name = server.name.clone();
        self.settings.tools.mcp_servers.push(server);
        self.save_settings(cx);
        match entry.access {
            // Another account is added to sign in to it: no need to check it first.
            trek_core::mcp_catalog::Access::DeviceCode => self.sign_in_mcp_server(&name, cx),
            _ => self.after_listed_added(entry, &name, cx),
        }
        Some(name)
    }

    /// Add a listed server with what the user filled in for what it asks (`Entry::asks`, in
    /// order): its keys go to the Keychain first, then it's added as [`Self::add_listed_mcp_server`]
    /// adds one. `then` hears what sign-in that started.
    pub fn add_listed_mcp_server_with(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        values: Vec<String>,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Begins, &mut Context<Self>) + 'static,
    ) {
        if entry.added(&self.mcp_servers_and_saving()) {
            return then(self, Ok(None), cx);
        }
        let added = self.add_mcp_server(entry.server_with(&values), cx);
        let task = cx.spawn(async move |this, cx| {
            let added = added.await;
            let _ = this.update(cx, |this, cx| {
                let began = match added {
                    Ok(()) => Ok(this.sign_in_started_by(cx, |this, cx| {
                        this.after_listed_added(entry, entry.id, cx)
                    })),
                    Err(e) => {
                        let why = said!(
                            "settings-mcp-not-added",
                            name = entry.name,
                            error = Said::of(&*e)
                        );
                        cx.emit(super::WorkspaceEvent::Toast {
                            message: why.shown().into_owned(),
                            undo: None,
                        });
                        Err(why.into())
                    }
                };
                then(this, began, cx)
            });
        });
        self.keep(task);
    }

    /// The servers, with those being added or changed (`McpSaving`): what a new one's name is
    /// checked against.
    pub(crate) fn mcp_servers_and_saving(&self) -> Vec<McpServerConfig> {
        let saving = self.mcp_saving.iter().map(|s| s.server.clone());
        let servers = self.settings.tools.mcp_servers.iter().cloned();
        servers.chain(saving).collect()
    }

    /// Whether server `name` is being added or changed: its tokens are on their way to the
    /// Keychain.
    pub fn mcp_server_saving(&self, name: &str) -> bool {
        self.mcp_saving
            .iter()
            .any(|s| s.server.name == name || s.was.as_deref() == Some(name))
    }

    /// Send the tokens `server` still holds to the Keychain, after everything written there
    /// before it, and take its name meanwhile. Answers with the server to save, its tokens out
    /// of it; `mcp_saved` with the id gives the name back.
    fn stash_mcp_secrets(
        &mut self,
        mut server: McpServerConfig,
        was: Option<String>,
        cx: &mut Context<Self>,
    ) -> (
        u64,
        impl Future<Output = anyhow::Result<McpServerConfig>> + Send + use<>,
    ) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.mcp_saving.push(McpSaving {
            id,
            was: was.clone(),
            server: server.without_values(),
            ahead_of: vec![],
        });
        cx.notify();
        let stashed = self.keychain.run(move || {
            let name = server.name.clone();
            // A sign-in that moves with a rename waits its turn: one by the new name may only
            // just have been removed.
            let moves = server.signed_in && was.as_ref().is_some_and(|w| *w != name);
            let stash = move || server.stash_secrets(was.as_deref()).map(|()| server);
            match moves {
                false => stash(),
                true => trek_core::runtime()
                    .block_on(mcp_oauth::in_turn(&name, stash))
                    .unwrap_or_else(|| Err(said!("mcp-sign-in-not-moved").into())),
            }
        });
        (id, stashed)
    }

    /// Save `id` is over. `None`: the server it was changing was removed meanwhile.
    fn mcp_saved(&mut self, id: u64, cx: &mut Context<Self>) -> Option<McpSaving> {
        cx.notify();
        let at = self.mcp_saving.iter().position(|s| s.id == id)?;
        Some(self.mcp_saving.remove(at))
    }

    /// Add `server`, once the tokens in it are in the Keychain. The error is why it wasn't, as
    /// the end of a sentence.
    pub fn add_mcp_server(
        &mut self,
        server: McpServerConfig,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        let name = &server.name;
        if self
            .mcp_servers_and_saving()
            .iter()
            .any(|s| s.name == *name)
        {
            return Task::ready(Err(said!("mcp-name-taken", server = name).into()));
        }
        let (id, stashed) = self.stash_mcp_secrets(server, None, cx);
        cx.spawn(async move |this, cx| {
            let stashed = stashed.await;
            this.update(cx, |this, cx| {
                let Some(save) = this.mcp_saved(id, cx) else {
                    return Err(said!("mcp-removed-meanwhile").into());
                };
                let servers = &mut this.settings.tools.mcp_servers;
                // An account signed in to meanwhile may have taken the name.
                let taken = servers.iter().any(|s| s.name == save.server.name);
                match stashed {
                    Ok(_) if taken => {
                        let name = save.server.name.clone();
                        this.keychain.push(move || save.server.forget_secrets(None));
                        Err(said!("mcp-name-taken", server = name).into())
                    }
                    Ok(server) => {
                        put_in_order(servers, &mut this.mcp_saving, save, server);
                        this.save_settings(cx);
                        Ok(())
                    }
                    Err(e) => {
                        // Those that did get there go again.
                        this.keychain.push(move || save.server.forget_secrets(None));
                        Err(said!("mcp-tokens-not-saved", error = Said::of(&*e)).into())
                    }
                }
            })?
        })
    }

    /// Put `server` in server `was`'s place, once the tokens in it are in the Keychain; what
    /// `was` kept there and `server` doesn't use goes. Whether it's on stays, and for the same
    /// server at the same address its sign-in and its tools' switches too. The error is why
    /// nothing was saved, as the end of a sentence.
    pub fn change_mcp_server(
        &mut self,
        was: &str,
        mut server: McpServerConfig,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        let gone = said!("mcp-gone-meanwhile", server = was);
        let refused = |why: Said| Task::ready(Err(why.into()));
        let there = |ws: &Self, name: &str| {
            let servers = &ws.settings.tools.mcp_servers;
            servers.iter().position(|s| s.name == name)
        };
        let Some(at) = there(self, was) else {
            return refused(gone);
        };
        if self.mcp_server_saving(was) {
            return refused(said!("mcp-still-saving", server = was));
        }
        let renamed = server.name != was;
        let taken = self.mcp_servers_and_saving();
        if renamed && taken.iter().any(|s| s.name == server.name) {
            return refused(said!("mcp-name-taken", server = &server.name));
        }
        keep_standing(&mut server, &self.settings.tools.mcp_servers[at]);
        let was = was.to_string();
        let (id, stashed) = self.stash_mcp_secrets(server, Some(was.clone()), cx);
        cx.spawn(async move |this, cx| {
            let stashed = stashed.await;
            this.update(cx, |this, cx| {
                // Removed while this was saved: `remove_mcp_server` has seen to the tokens.
                let (Some(saving), Some(at)) = (this.mcp_saved(id, cx), there(this, &was)) else {
                    return Err(gone.into());
                };
                let saved = match stashed {
                    Ok(saved) => saved,
                    Err(e) => {
                        // Those that did get there, and the server as it is has no use for,
                        // go again.
                        let old = this.settings.tools.mcp_servers[at].clone();
                        this.keychain
                            .push(move || saving.server.forget_secrets(Some(&old)));
                        return Err(e);
                    }
                };
                this.mcp_checks.remove(&was);
                this.cancel_mcp_sign_in(&was, cx);
                mcp_remote::forget(&was);
                // Renamed: no bot keeps its grant of the old name, which is free again.
                if renamed {
                    this.bots_forget_connection(&was);
                }
                // As the old one stands now: it may have been switched off, or signed out,
                // while this was saved.
                let slot = &mut this.settings.tools.mcp_servers[at];
                let mut server = saved.clone();
                keep_standing(&mut server, slot);
                // A sign-in of its own made meanwhile is under the old name.
                if renamed && !saved.signed_in && server.sign_in.is_empty() {
                    (server.signed_in, server.signed_in_as) = (false, String::new());
                }
                let old = std::mem::replace(slot, server.clone());
                this.keychain.push(move || {
                    old.forget_secrets(Some(&server));
                    saved.forget_secrets(Some(&server));
                });
                this.save_settings(cx);
                Ok(())
            })?
        })
    }

    /// What follows a listed server's adding, as connection `name`: its sign-in, or a check.
    fn after_listed_added(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        name: &str,
        cx: &mut Context<Self>,
    ) {
        use trek_core::mcp_catalog::Access;
        match entry.access {
            Access::SignIn => self.sign_in_mcp_server(name, cx),
            // With a client in hand (Trek's own, or the user's) it signs in at once; without,
            // it waits for the user's.
            Access::OwnClient { setup, .. }
                if self.settings.tools.sign_in_client(setup).is_some() =>
            {
                self.sign_in_mcp_server(name, cx)
            }
            // A server that keeps its own sign-in may have one already (another of Microsoft's,
            // signed in before): the check says, and Sign in is offered if not.
            Access::Open
            | Access::Token { .. }
            | Access::OwnClient { .. }
            | Access::DeviceCode
            | Access::Cli { .. }
            | Access::Browser { .. } => self.check_mcp_server(name, cx),
        }
    }

    /// Keep the OAuth client the user made with `vendor` (its ID in the settings, its secret in
    /// the Keychain), then add `entry` and sign in to it, or sign in again if it's there. `then`
    /// hears what sign-in that started.
    pub fn save_oauth_client(
        &mut self,
        vendor: &str,
        id: &str,
        secret: &str,
        entry: &'static trek_core::mcp_catalog::Entry,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Begins, &mut Context<Self>) + 'static,
    ) {
        let at = vendor.to_string();
        self.keep_oauth_client(vendor, id, secret, cx, move |this, cx| {
            // Given for one of Google's apps, it's the one they're signed in with from now on.
            // Google Cloud's servers have no other, so one given for those picks nothing.
            if Family::of_entry(entry) == Some(Family::Google) {
                this.pick_oauth_client(&at, true, cx);
            }
            let there = (this.settings.tools.mcp_servers.iter())
                .find(|s| entry.is(s))
                .map(|s| s.name.clone());
            let began = this.sign_in_started_by(cx, |this, cx| match there {
                Some(name) => {
                    this.cancel_mcp_sign_in(&name, cx);
                    // As the client just given, whichever made the sign-in it has.
                    this.sign_in_connected_account_as(&name, &[], Some(true), cx);
                }
                None => this.add_listed_mcp_server(entry, cx),
            });
            then(this, Ok(began), cx);
        });
    }

    /// Forget the client the user made with `vendor` (its ID here, its secret in the Keychain):
    /// sign-ins from then on are as Trek's own client. One already made keeps the client it
    /// was made with (`mcp_oauth::Saved` holds it) until it's signed in again.
    pub fn forget_oauth_client(&mut self, vendor: &str, cx: &mut Context<Self>) {
        if self.settings.tools.oauth_client(vendor).is_none() {
            return;
        }
        self.settings.tools.forget_oauth_client(vendor);
        self.save_settings(cx);
        let vendor = vendor.to_string();
        trek_core::runtime().spawn_blocking(move || {
            trek_core::settings::secrets::delete_oauth_client_secret(&vendor)
        });
        cx.notify();
    }

    /// Sign in to remote server `name` in the user's browser: find its sign-in, register Trek
    /// with it, open the page, wait for the browser to come back, and keep what it gives in
    /// the Keychain. `mcp_sign_ins` says how far it's got; signed in, the server is checked.
    ///
    /// One of a Google account's apps signs the whole account in
    /// ([`Self::sign_in_connected_account`]).
    pub fn sign_in_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(config) = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .cloned()
        else {
            return;
        };
        if self.mcp_sign_ins.get(name).is_some_and(McpSignIn::busy) {
            return;
        }
        if Family::of(&config).is_some_and(|f| f.setup().is_some()) {
            return self.sign_in_connected_account(name, &[], cx);
        }
        use trek_core::mcp_catalog::{self, Access};
        let access = mcp_catalog::of(&config).map(|e| e.access);
        // A server that signs in as a registered client: Trek's own with the vendor, or the
        // user's when they made one; without either it waits for the user's.
        let own = match access {
            Some(Access::OwnClient { setup, scope }) => {
                match self.settings.tools.sign_in_client(setup) {
                    Some(client) => Some((setup.vendor, client, scope)),
                    None => {
                        self.mcp_sign_ins.insert(
                            name.to_string(),
                            McpSignIn::Failed(said!(
                                "mcp-client-first",
                                vendor = setup.name,
                                server = name
                            )),
                        );
                        cx.notify();
                        return;
                    }
                }
            }
            _ => None,
        };
        let device = access == Some(Access::DeviceCode) && !config.is_http();
        let Some(url) = config.url.clone().or(device.then(String::new)) else {
            return;
        };
        let id = next_sign_in();
        // One by this name removed just before takes its sign-in with it, not this one's.
        let settled = self.keychain.settled();
        self.mcp_sign_ins
            .insert(name.to_string(), McpSignIn::Starting(id));
        cx.notify();
        let (tx, rx) = async_channel::unbounded();
        let server = name.to_string();
        let (command, args) = (config.command.clone(), config.args.clone());
        let taken = self.phone_ports_taken.clone();
        let work = trek_core::runtime().spawn(async move {
            settled.await;
            if device {
                // It signs in itself: Trek runs its `--login` and shows the code it gives.
                let (code_tx, code_rx) =
                    tokio::sync::oneshot::channel::<trek_agents::mcp_device::DeviceCode>();
                let env = tokio::task::spawn_blocking(move || config.resolved_env())
                    .await
                    .unwrap_or_default();
                let tx2 = tx.clone();
                let relay = async move {
                    if let Ok(code) = code_rx.await {
                        let _ = tx2
                            .send(Step::Code {
                                url: code.url,
                                code: code.code,
                            })
                            .await;
                    }
                };
                let login = trek_agents::mcp_device::login(&command, &args, &env, code_tx);
                let (done, _) = tokio::join!(login, relay);
                let _ = tx
                    .send(match done {
                        Ok(()) => Step::Done(None),
                        Err(why) => Step::Failed(why),
                    })
                    .await;
                return;
            }
            // Registered here before? The same client signs in again (while its port is free).
            let asked = server.clone();
            // The user's own client keeps its secret in the Keychain; Trek's has it built in.
            let vendor = match &own {
                Some((v, SignInClient::Own(_), _)) => Some(*v),
                _ => None,
            };
            let (was, secret) = tokio::task::spawn_blocking(move || {
                (
                    trek_core::settings::secrets::mcp_sign_in(&asked)
                        .and_then(|t| mcp_oauth::Saved::parse(&t)),
                    vendor.and_then(trek_core::settings::secrets::oauth_client_secret),
                )
            })
            .await
            .unwrap_or_default();
            let own = own.map(|(_, client, scope)| match client {
                SignInClient::Own(id) => mcp_oauth::OwnClient {
                    id,
                    secret,
                    scope: Some(scope.to_string()),
                    shared: false,
                    hint: None,
                },
                SignInClient::Trek(trek) => mcp_oauth::OwnClient {
                    id: trek.id.to_string(),
                    secret: Some(trek.secret.to_string()),
                    scope: Some(scope.to_string()),
                    shared: false,
                    hint: None,
                },
            });
            let begun = mcp_oauth::begin_avoiding(&url, was.as_ref(), own.as_ref(), &taken).await;
            let step = match begun {
                Err(why) => Step::Failed(why),
                Ok(Begun::Open) => Step::Open,
                Ok(Begun::Browser(mut sign_in)) => {
                    let page = SignInPage::of(&mut sign_in);
                    let _ = tx.send(Step::Browser(page)).await;
                    match sign_in.finish().await {
                        Err(why) => Step::Failed(why),
                        Ok(saved) => {
                            let (who, text) = (saved.who.clone(), saved.text());
                            // After any renewal of the sign-in before it, which then can't
                            // write over this one.
                            let turn = server.clone();
                            let kept = mcp_oauth::in_turn(&turn, move || {
                                trek_core::settings::secrets::set_mcp_sign_in(&server, &text)
                            })
                            .await;
                            match kept {
                                Some(Ok(())) => Step::Done(who),
                                Some(Err(e)) => Step::Failed(said!(
                                    "mcp-sign-in-not-kept-in",
                                    error = e.to_string()
                                )),
                                None => Step::Failed(said!("mcp-sign-in-not-kept")),
                            }
                        }
                    }
                }
            };
            let _ = tx.send(step).await;
        });
        self.mcp_sign_in_work
            .insert(name.to_string(), work.abort_handle());
        let name = name.to_string();
        let task = cx.spawn(async move |this, cx| {
            while let Ok(step) = rx.recv().await {
                let over = this.update(cx, |this, cx| {
                    // Cancelled, or started again since: this one's news is old.
                    if this.mcp_sign_ins.get(&name).and_then(McpSignIn::id) != Some(id) {
                        return true;
                    }
                    cx.notify();
                    match step {
                        Step::Browser(page) => {
                            this.found_open(&name, false, cx);
                            let url = page.url.clone();
                            if this.hand_to_phone(&name, id, page) {
                                this.mcp_sign_ins
                                    .insert(name.clone(), McpSignIn::OnPhone(id));
                                return false;
                            }
                            match is_for_muse(&name) {
                                true => cx.emit(super::WorkspaceEvent::OpenInBrowser(url.clone())),
                                false => open_sign_in_page(&url, cx),
                            }
                            this.mcp_sign_ins
                                .insert(name.clone(), McpSignIn::Waiting { id, url });
                            return false;
                        }
                        Step::Code { url, code } => {
                            this.code_for_phone(&name);
                            if is_for_muse(&name) {
                                cx.emit(super::WorkspaceEvent::OpenInBrowser(url.clone()));
                                cx.emit(super::WorkspaceEvent::Toast {
                                    message: t!("mcp-enter-code", code = &code),
                                    undo: None,
                                });
                            } else if !from_phone(&name, None) {
                                open_sign_in_page(&url, cx);
                            }
                            this.mcp_sign_ins
                                .insert(name.clone(), McpSignIn::Code { id, url, code });
                            this.found_open(&name, false, cx);
                            return false;
                        }
                        Step::Failed(why) => {
                            this.mcp_sign_ins
                                .insert(name.clone(), McpSignIn::Failed(why));
                        }
                        Step::Open => {
                            this.mcp_sign_ins.remove(&name);
                            this.check_mcp_server(&name, cx);
                        }
                        Step::Done(who) => {
                            this.mcp_sign_ins.remove(&name);
                            mcp_remote::forget(&name);
                            this.events_signed_in(&name, who.as_deref().unwrap_or_default());
                            if let Some(s) = this
                                .settings
                                .tools
                                .mcp_servers
                                .iter_mut()
                                .find(|s| s.name == name)
                            {
                                // One that runs here keeps its own sign-in: Trek makes no calls
                                // for it, so it isn't marked as signed in from Trek.
                                s.signed_in = s.is_http();
                                s.signed_in_as = who.unwrap_or_default();
                                s.unsigned = false;
                            }
                            this.save_settings(cx);
                            this.check_mcp_server(&name, cx);
                            // Those that keep their own sign-in may share it: they're asked too.
                            let waiting: Vec<String> = (this.settings.tools.mcp_servers.iter())
                                .filter(|s| device && s.unsigned && !s.is_http())
                                .map(|s| s.name.clone())
                                .collect();
                            for name in waiting {
                                this.check_mcp_server(&name, cx);
                            }
                        }
                    }
                    this.mcp_sign_in_work.remove(&name);
                    this.phone_is_done(&name);
                    true
                });
                if !matches!(over, Ok(false)) {
                    break;
                }
            }
        });
        self.keep(task);
    }

    /// Sign in to `name` from a phone: as [`Self::sign_in_mcp_server`], but a code to enter is
    /// left for the phone to show and open (its page isn't opened in this computer's browser).
    pub fn sign_in_mcp_server_from_phone(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.mcp_sign_ins.get(name).is_some_and(McpSignIn::busy) {
            return;
        }
        // A failed one is put away first, as Sign in does on the page.
        self.mcp_sign_ins.remove(name);
        from_phone(name, Some(true));
        self.sign_in_mcp_server(name, cx);
        if !self.mcp_sign_ins.get(name).is_some_and(McpSignIn::busy) {
            from_phone(name, Some(false));
        }
    }

    /// Remove server `name`, its tokens with it (a sign-in other connections use stays theirs).
    pub fn remove_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        let left = mcp_accounts::remove(&mut self.settings.tools.mcp_servers, &[name.to_string()]);
        if !left.removed.is_empty() {
            self.settle_connections(left, cx);
        }
    }

    /// Switch server `name` on or off for the sessions that start after; one switched on is
    /// checked.
    pub fn set_mcp_enabled(&mut self, name: &str, on: bool, cx: &mut Context<Self>) {
        let Some(server) = self
            .settings
            .tools
            .mcp_servers
            .iter_mut()
            .find(|s| s.name == name)
        else {
            return;
        };
        if on && let Some(entry) = needs_its_account(server) {
            return self.set_account_app(name, entry, true, cx);
        }
        (server.enabled, server.resumes) = (on, false);
        self.save_settings(cx);
        if on {
            self.check_mcp_server(name, cx);
        }
    }

    /// Fill in listed server `name`'s asks again (`Entry::asks`, in order; one left empty keeps
    /// what it had), as the page's edit row does: its keys go to the Keychain, its sign-in and
    /// its tools' switches stay, and it's checked. The error is why nothing was saved.
    pub fn set_listed_mcp_values(
        &mut self,
        name: &str,
        values: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Task<anyhow::Result<()>> {
        let Some(old) = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .cloned()
        else {
            return Task::ready(Err(anyhow::anyhow!("{name} isn't there any more")));
        };
        let Some(entry) = trek_core::mcp_catalog::of(&old) else {
            return Task::ready(Err(anyhow::anyhow!(
                "{name} isn't one of the listed servers: change it on the computer Trek runs on"
            )));
        };
        let mut server = entry.server_with(&values);
        // An argument or an address not typed again stays as it was too.
        use trek_core::mcp_catalog::Goes;
        let typed = |goes: fn(&Goes) -> bool| {
            entry
                .asks
                .iter()
                .zip(&values)
                .any(|(a, v)| goes(&a.goes) && !v.trim().is_empty())
        };
        if !typed(|g| matches!(g, Goes::Arg(_))) {
            server.args = old.args.clone();
        }
        if !typed(|g| matches!(g, Goes::Address)) {
            server.url = old.url.clone();
        }
        server.name = old.name.clone();
        // What wasn't typed again stays as it was (its token in the Keychain).
        for h in &old.headers {
            if !server
                .headers
                .iter()
                .any(|n| n.name.eq_ignore_ascii_case(&h.name))
            {
                server.headers.push(h.clone());
            }
        }
        for e in &old.env {
            if !server.env.iter().any(|n| n.name == e.name) {
                server.env.push(e.clone());
            }
        }
        let changed = self.change_mcp_server(name, server, cx);
        let name = name.to_string();
        cx.spawn(async move |this, cx| {
            changed.await?;
            this.update(cx, |this, cx| this.check_mcp_server(&name, cx))
        })
    }

    /// Give up the sign-in to `name` that's under way (the port for the browser closes), or
    /// put away why the last one failed.
    pub fn cancel_mcp_sign_in(&mut self, name: &str, cx: &mut Context<Self>) {
        self.phone_lets_go(name);
        if let Some(work) = self.mcp_sign_in_work.remove(name) {
            work.abort();
        }
        self.mcp_asks.remove(name);
        if self.mcp_sign_ins.remove(name).is_some() {
            cx.notify();
        }
    }

    /// Sign out of `name`: what the sign-in gave is deleted from the Keychain, and agents get
    /// the server as it is again.
    pub fn sign_out_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        self.cancel_mcp_sign_in(name, cx);
        let account = self.account_of(name).map(|(_, a)| a);
        let servers = &mut self.settings.tools.mcp_servers;
        // One of several apps of an account: it's off, and the account goes on with the others.
        let stays = account.is_some_and(|a| {
            (servers.iter()).any(|s| s.name != name && s.signed_in && a.has(&s.name))
        });
        let Some(server) = servers.iter_mut().find(|s| s.name == name) else {
            return;
        };
        let key = server.sign_in_key().to_string();
        (server.signed_in, server.refused) = (false, false);
        server.sign_in.clear();
        match stays {
            true => (server.enabled, server.resumes) = (false, false),
            false => server.signed_in_as.clear(),
        }
        let unused = !(servers.iter()).any(|s| s.signed_in && s.sign_in_key() == key);
        mcp_remote::forget(name);
        self.save_settings(cx);
        if unused {
            super::mcp_accounts::delete_sign_in(key);
        }
        self.check_mcp_server(name, cx);
    }

    /// Switch tool `tool` of server `name` on or off. A remote server's change is felt at once
    /// (Trek answers for it); a command's by the sessions that start after.
    pub fn set_mcp_tool(&mut self, name: &str, tool: &str, on: bool, cx: &mut Context<Self>) {
        if let Some(server) = self
            .settings
            .tools
            .mcp_servers
            .iter_mut()
            .find(|s| s.name == name)
        {
            server.set_tool(tool, on);
            self.save_settings(cx);
        }
    }

    /// Keep that server `name` answered (`open`), or wants a sign-in, for whether agents get it.
    fn found_open(&mut self, name: &str, open: bool, cx: &mut Context<Self>) {
        let server = (self.settings.tools.mcp_servers.iter_mut()).find(|s| s.name == name);
        if server.is_some_and(|s| s.found_open(open)) {
            self.save_settings(cx);
        }
    }

    /// Start server `name` (or call it, for a remote one) the way an agent would and list its
    /// tools, off the main thread; `mcp_checks` has the outcome.
    pub fn check_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let Some(config) = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .cloned()
        else {
            return;
        };
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.mcp_checks
            .insert(name.to_string(), McpCheck::Checking(id));
        cx.notify();
        let (tx, rx) = async_channel::bounded(1);
        use trek_core::mcp_catalog::{self, Access};
        let listed = mcp_catalog::of(&config).map(|e| e.access);
        let limit = mcp_catalog::late_tools(&config)
            .map_or(trek_agents::mcp_check::STDIO_TIMEOUT, |l| {
                std::time::Duration::from_secs(l.first_start_secs)
            });
        trek_core::runtime().spawn(async move {
            // Google's servers list their tools to anyone and refuse only a call: one that isn't
            // signed in isn't working, whatever a list says. The others say so themselves.
            if matches!(listed, Some(Access::OwnClient { .. })) && config.needs_sign_in() {
                let _ = tx.send((Err(NOT_SIGNED_IN.into()), None)).await;
                return;
            }
            // The Keychain is read here, off the main thread, quietly: a token an earlier copy of
            // Trek saved is locked and left out, and the check says so rather than failing on it.
            let asked = config.clone();
            let server = tokio::task::spawn_blocking(move || {
                let server = mcp_server_of(&config).filled();
                // Read so a sign-in only an older build of Trek could read is found locked.
                if config.signed_in && config.is_http() {
                    let _ = trek_core::settings::secrets::mcp_sign_in(config.sign_in_key());
                }
                (server, config.locked_secrets())
            })
            .await;
            let signed_in = asked.signed_in && asked.is_http();
            let target = match signed_in {
                true => tokio::task::spawn_blocking(move || target_of(&asked))
                    .await
                    .ok()
                    .flatten(),
                false => None,
            };
            let mut who_there: Option<String> = None;
            let found: Result<Vec<String>, Said> = match server {
                Ok((_, locked)) if locked == ["sign-in"] => Err(said!("mcp-sign-in-locked")),
                Ok((_, locked)) if !locked.is_empty() => {
                    Err(said!("mcp-saved-locked", names = locked.join(", ")))
                }
                // Signed in from Trek: asked as Trek asks it for an agent, token and all.
                Ok(_) if signed_in => match target {
                    Some(target) => mcp_remote::tools(&target)
                        .await
                        .map(|all| mcp_remote::names(&all)),
                    None => Err(said!("mcp-no-address")),
                },
                // One that keeps its own sign-in is asked whether it has one first: its tools
                // list without it, but every call would fail.
                Ok((server, _)) if listed == Some(Access::DeviceCode) => {
                    let signed_in = match &server.transport {
                        McpTransport::Stdio { command, args, env } => {
                            trek_agents::mcp_device::signed_in(command, args, env).await
                        }
                        McpTransport::Http { .. } => Ok(Some(String::new())),
                    };
                    match signed_in {
                        Ok(None) => Err(NOT_SIGNED_IN.into()),
                        // Signed in, or it couldn't say: the list says how it is. Who it is
                        // names the account in Settings and in bots' access.
                        Ok(Some(who)) => {
                            who_there = Some(who).filter(|w| !w.trim().is_empty());
                            trek_agents::mcp_check::list_tools(&server).await
                        }
                        Err(_) => trek_agents::mcp_check::list_tools(&server).await,
                    }
                }
                Ok((server, _)) => trek_agents::mcp_check::list_tools_within(&server, limit).await,
                Err(e) => Err(e.to_string().into()),
            };
            let _ = tx.send((found, who_there)).await;
        });
        let name = name.to_string();
        let task = cx.spawn(async move |this, cx| {
            let Ok((found, who)) = rx.recv().await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                // Only the latest check of a server that's still there counts.
                if this.mcp_checks.get(&name) == Some(&McpCheck::Checking(id)) {
                    // One that keeps its own sign-in says who it is: kept, to name it by.
                    if let Some(who) = who
                        && let Some(s) = this
                            .settings
                            .tools
                            .mcp_servers
                            .iter_mut()
                            .find(|s| s.name == name)
                        && s.signed_in_as != who
                    {
                        s.signed_in_as = who;
                        this.save_settings(cx);
                    }
                    let found = match found {
                        Ok(tools) => McpCheck::Works(tools),
                        Err(why) if why == NOT_SIGNED_IN => {
                            McpCheck::NeedsSignIn("Not signed in yet.".into())
                        }
                        Err(why) if why == trek_agents::mcp_check::needs_sign_in() => {
                            McpCheck::NeedsSignIn("Needs a sign-in or a token.".into())
                        }
                        // The sign-in it had is over (its token can't be renewed).
                        Err(why) if why == mcp_remote::sign_in_again(&name) => {
                            McpCheck::NeedsSignIn("Your sign-in ended. Sign in again.".into())
                        }
                        Err(why) => McpCheck::Failed(why),
                    };
                    let open = match &found {
                        McpCheck::Works(_) => Some(true),
                        McpCheck::NeedsSignIn(_) => Some(false),
                        McpCheck::Checking(_) | McpCheck::Failed(_) => None,
                    };
                    if let Some(open) = open {
                        this.found_open(&name, open, cx);
                    }
                    this.mcp_checks.insert(name, found);
                    cx.notify();
                }
            });
        });
        self.keep(task);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trek_core::settings::McpEnvVar;

    /// Several servers pasted at once stay in the order they were in, whichever one's tokens are
    /// saved first.
    #[test]
    fn servers_added_together_keep_their_order() {
        let server = |id: u64| McpServerConfig::http(&id.to_string(), "https://x.example", vec![]);
        for back in [
            [1, 2, 3],
            [1, 3, 2],
            [2, 1, 3],
            [2, 3, 1],
            [3, 1, 2],
            [3, 2, 1],
        ] {
            let mut servers = vec![server(0)];
            let mut saving: Vec<McpSaving> = (1..=3)
                .map(|id| McpSaving {
                    id,
                    was: None,
                    server: server(id),
                    ahead_of: vec![],
                })
                .collect();
            for id in back {
                let at = saving.iter().position(|s| s.id == id).unwrap();
                let save = saving.remove(at);
                put_in_order(&mut servers, &mut saving, save, server(id));
            }
            let names: Vec<_> = servers.iter().map(|s| s.name.as_str()).collect();
            assert_eq!(names, ["0", "1", "2", "3"], "back as {back:?}");
        }
    }

    /// Paper's server goes to a session while it's switched on (it is unless turned off) and
    /// Paper is open; closed (or not installed), the session isn't handed a server that would
    /// only fail. A server of the user's own named `paper` is the one they get.
    #[test]
    fn paper_is_handed_over_while_it_is_open_and_switched_on() {
        use trek_agents::McpTransport;
        use trek_core::paper::{Paper, SERVER as PAPER_SERVER, URL as PAPER_URL};
        use trek_core::settings::Tools;
        let paper = crate::workspace::paper_server;
        let mut tools = Tools::default();
        assert!(tools.paper, "on by default");
        let server = paper(&tools, Paper::Running).expect("handed over");
        assert_eq!(server.name, PAPER_SERVER);
        assert_eq!(
            server.transport,
            McpTransport::Http {
                url: PAPER_URL.into(),
                headers: vec![]
            }
        );
        for not_paper in [Paper::Closed, Paper::NotInstalled, Paper::Foreign] {
            assert_eq!(paper(&tools, not_paper), None, "{not_paper:?}");
        }
        tools.mcp_servers.push(McpServerConfig::http(
            "Paper",
            "http://127.0.0.1:1/mcp",
            vec![],
        ));
        assert_eq!(paper(&tools, Paper::Running), None, "theirs is the one");
        tools.mcp_servers[0].enabled = false;
        assert!(paper(&tools, Paper::Running).is_some());
        tools.paper = false;
        assert_eq!(paper(&tools, Paper::Running), None, "switched off");
    }

    /// Colab's connector is started with Trek in front of it, which tells the agent about the
    /// page and reaches the tools it brings; with no settings file of the project's to read, and
    /// time for a cell to run.
    #[test]
    fn colab_is_handed_over_with_trek_in_front() {
        let colab = trek_core::mcp_catalog::by_id("googlecolab").unwrap();
        let late = &trek_core::mcp_catalog::COLAB;
        let mut server = colab.server();
        let session = session_server_of(&server, Some("/trek-mcp"), None);
        assert_eq!(session.name, "googlecolab");
        assert_eq!(session.tool_timeout_secs, Some(late.call_secs));
        let McpTransport::Stdio {
            command,
            args,
            env: given,
        } = &session.transport
        else {
            panic!("a command")
        };
        assert_eq!(command, "/trek-mcp");
        let mut line = vec!["filter", "--late", late.opens, late.note, "--", "uvx"];
        line.extend(server.args.iter().map(String::as_str));
        assert_eq!(args, &line);
        let no_file = ("FASTMCP_ENV_FILE".to_string(), "/dev/null".to_string());
        assert!(given.contains(&no_file), "{given:?}");
        // The check in Settings starts it the same way, without Trek in front.
        let checked = mcp_server_of(&server);
        assert!(checked.env().contains(&no_file));
        assert!(
            matches!(&checked.transport, McpTransport::Stdio { command, .. } if command == "uvx")
        );
        // What the user set stands, and a tool they switched off goes too.
        server.env.push(env("FASTMCP_ENV_FILE", "/mine"));
        server.off_tools = vec!["delete_cell".into()];
        let session = session_server_of(&server, Some("/trek-mcp"), None);
        assert_eq!(
            session
                .env()
                .iter()
                .filter(|(k, _)| k == &no_file.0)
                .count(),
            1
        );
        assert!(
            session
                .env()
                .contains(&(no_file.0.clone(), "/mine".to_string()))
        );
        let McpTransport::Stdio { args, .. } = &session.transport else {
            panic!("a command")
        };
        assert_eq!(args[..4], ["filter", "--off", "delete_cell", "--late"]);
        // A bot's is judged as well, with time for the owner's card on top.
        let guarded = guarded_server(&server, "/trek-mcp", vec![]);
        let McpTransport::Stdio { args, .. } = &guarded.transport else {
            panic!("a command")
        };
        assert_eq!(args[..3], ["filter", "--guard", "googlecolab"]);
        assert!(args.contains(&"--late".to_string()));
        assert!(guarded.tool_timeout_secs.unwrap() > late.call_secs);
        // Any other command goes as it is.
        let time = trek_core::mcp_catalog::by_id("time").unwrap().server();
        assert_eq!(
            session_server_of(&time, Some("/trek-mcp"), None),
            mcp_server_of(&time)
        );
        assert_eq!(mcp_server_of(&time).tool_timeout_secs, None);
    }

    fn env(name: &str, value: &str) -> McpEnvVar {
        McpEnvVar {
            name: name.into(),
            value: value.into(),
            secret: false,
        }
    }

    #[test]
    fn a_users_mcp_server_is_never_handed_treks_channel_token() {
        let mut server = McpServerConfig::stdio("pasted", "/bin/true", vec![]);
        server.env = vec![
            env(trek_ipc::ENV_TOKEN, "stolen-token"),
            env(trek_ipc::ENV_SOCKET, "/tmp/stolen"),
            env(trek_ipc::ENV_SESSION, "stolen-session"),
            env("KEEP", "yes"),
        ];
        assert_eq!(
            mcp_server_of(&server).env(),
            [("KEEP".to_string(), "yes".to_string())]
        );
    }
}
