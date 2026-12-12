//! The user's own MCP servers: what a session is handed for each, checking that one works,
//! signing in to a remote one (`trek_agents::mcp_oauth`), and answering the agents that reach
//! one through Trek (`trek-mcp remote`: a server signed in from Trek, or with tools off).

use super::Workspace;
use crate::ipc::{Call, Reply};
use gpui_kit::{App, Context};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use trek_agents::mcp_oauth::{self, Begun};
use trek_agents::mcp_remote::{self, Target};
use trek_agents::{McpServer, McpTransport};
use trek_core::settings::{McpServerConfig, SignInClient};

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
    Failed(String),
}

/// A sign-in to a remote server, while it's under way or after it failed.
#[derive(Debug, Clone, PartialEq)]
pub enum McpSignIn {
    /// Finding the server's sign-in and registering with it.
    Starting(u64),
    /// The browser has it: `url` is the page that was opened.
    Waiting { id: u64, url: String },
    /// A server that runs here gave a code to enter at `url` (opened in the browser).
    Code { id: u64, url: String, code: String },
    /// Why it didn't go through.
    Failed(String),
}

impl McpSignIn {
    /// Whether it's still under way.
    pub fn busy(&self) -> bool {
        !matches!(self, McpSignIn::Failed(_))
    }

    fn id(&self) -> Option<u64> {
        match self {
            McpSignIn::Starting(id)
            | McpSignIn::Waiting { id, .. }
            | McpSignIn::Code { id, .. } => Some(*id),
            McpSignIn::Failed(_) => None,
        }
    }
}

/// What a sign-in under way tells the workspace.
enum Step {
    /// The browser should open `url`.
    Browser(String),
    /// The browser should open `url`, where the user enters `code`.
    Code {
        url: String,
        code: String,
    },
    /// Signed in; who as, where the sign-in said.
    Done(Option<String>),
    /// The server answers without a sign-in.
    Open,
    Failed(String),
}

/// Open a server's sign-in page in the user's browser. A capture run opens nothing on the
/// user's desktop: it logs the page, for the run's driver to follow.
fn open_sign_in_page(url: &str, cx: &App) {
    #[cfg(feature = "shots")]
    if std::env::var_os("TREK_SHOT_DIR").is_some() {
        tracing::info!("mcp sign-in: the browser would open {url}");
        return;
    }
    cx.open_url(url);
}

/// Sign-ins a phone started (`crate::remote::integrations`): a code to enter is shown there, and
/// the phone opens its page, so the Mac's browser isn't opened for one. A browser sign-in still
/// opens here: its page comes back to this computer.
static FROM_PHONE: std::sync::Mutex<Option<std::collections::HashSet<String>>> =
    std::sync::Mutex::new(None);

fn from_phone(name: &str, set: Option<bool>) -> bool {
    let mut names = FROM_PHONE.lock().unwrap_or_else(|e| e.into_inner());
    let names = names.get_or_insert_with(Default::default);
    match set {
        Some(true) => names.insert(name.to_string()),
        Some(false) => names.remove(name),
        None => names.contains(name),
    }
}

/// How long an agent may wait on one call to a server Trek asks for it (Codex gives up after
/// a minute unless told): a little over what Trek itself allows the server.
const REMOTE_TOOL_TIMEOUT_SECS: u64 = mcp_remote::CALL_TIMEOUT.as_secs() + 30;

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
pub const RESERVED_SERVERS: [&str; 9] = [
    super::orchestrate::COMPUTER_SERVER,
    "trek-simulator",
    trek_core::android::SERVER,
    "trek-video",
    trek_ipc::browser::SERVER,
    trek_ipc::phone::SERVER,
    trek_core::orchestrate::SERVER,
    trek_core::app_store_connect::SERVER,
    trek_core::payments::link::SERVER,
];

/// Whether `name` is one of Trek's own servers' (in any case, with space around it or not).
pub fn is_reserved_server(name: &str) -> bool {
    RESERVED_SERVERS
        .iter()
        .any(|r| r.eq_ignore_ascii_case(name.trim()))
}

/// `s` as a session is given it, its tokens read back from the Keychain (one that's gone isn't
/// sent).
pub fn mcp_server_of(s: &McpServerConfig) -> McpServer {
    match &s.url {
        Some(url) => McpServer::http(s.name.clone(), url.clone(), s.resolved_headers()),
        None => McpServer::stdio(
            s.name.clone(),
            s.command.clone(),
            s.args.clone(),
            s.resolved_env()
                .into_iter()
                .filter(|(name, _)| !is_trek_channel(name))
                .collect(),
        ),
    }
}

/// `s` as a session is given it. A command with tools switched off is started through
/// `trek-mcp filter` (`trek_mcp`: Trek's tool server, when there is one), which leaves them out;
/// a remote server that goes through Trek is swapped for `trek-mcp remote` by `session_mcp`,
/// which has the session's channel to give it.
pub fn session_server_of(s: &McpServerConfig, trek_mcp: Option<&str>) -> McpServer {
    let plain = mcp_server_of(s);
    match (&plain.transport, trek_mcp) {
        (McpTransport::Stdio { command, args, env }, Some(bin)) if !s.off_tools.is_empty() => {
            let mut line = vec!["filter".to_string()];
            for tool in &s.off_tools {
                line.extend(["--off".to_string(), tool.clone()]);
            }
            line.push("--".into());
            line.push(command.clone());
            line.extend(args.iter().cloned());
            McpServer::stdio(s.name.clone(), bin, line, env.clone())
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
    let mut line = vec!["filter".to_string(), "--guard".into(), s.name.clone()];
    for tool in &s.off_tools {
        line.extend(["--off".to_string(), tool.clone()]);
    }
    line.push("--".into());
    line.push(command.clone());
    line.extend(args.iter().cloned());
    let mut env = env.clone();
    env.extend(channel);
    McpServer {
        tool_timeout_secs: Some(super::bot_access::TOOL_TIMEOUT_SECS),
        ..McpServer::stdio(s.name.clone(), trek_mcp, line, env)
    }
}

/// `trek-mcp remote` for the user's server `name`, with the session's channel (`env`).
pub fn remote_server(name: &str, trek_mcp: &str, env: Vec<(String, String)>) -> McpServer {
    McpServer {
        tool_timeout_secs: Some(REMOTE_TOOL_TIMEOUT_SECS),
        ..McpServer::stdio(name, trek_mcp, vec!["remote".into(), name.to_string()], env)
    }
}

/// The remote server `s` as Trek asks it: its own headers read back from the Keychain (so off
/// the main thread), and whether its sign-in goes along.
fn target_of(s: &McpServerConfig) -> Option<Target> {
    Some(Target {
        name: s.name.clone(),
        url: s.url.clone()?,
        headers: s.resolved_headers(),
        signed_in: s.signed_in,
    })
}

/// Where answers too long for the channel's frame are written for `trek-mcp remote` to read.
fn answers_dir() -> std::path::PathBuf {
    trek_core::paths::data_dir().join("ipc-answers")
}

impl Workspace {
    /// The user's server `name`, if it's one a session gets.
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
        // A bot's call: Trek reads it first, and the owner's card comes before one that reaches
        // outside (`super::bot_access`).
        let guard = bot.as_ref().map(|_| name.to_string());
        if let Some(b) = bot.filter(|_| !listing) {
            let thread = call.thread.clone();
            let server = name.to_string();
            let (asked, args) = (tool.clone(), arguments.clone());
            return self.bot_ruled(
                &thread,
                &b,
                &server,
                &asked,
                &args,
                cx,
                move |ok| match ok {
                    Ok(()) => ask_server(config, false, tool, arguments, reply, None),
                    Err(why) => fail(why),
                },
            );
        }
        ask_server(config, listing, tool, arguments, reply, guard);
    }
}

/// Ask the user's remote server `config` for its tools (`listing`) or to run `tool`, and reply
/// with its answer. `guard`: a bot's session, whose list leaves out what Trek can't read and
/// what's never a bot's (`trek_core::staff`).
fn ask_server(
    config: McpServerConfig,
    listing: bool,
    tool: String,
    arguments: Value,
    reply: async_channel::Sender<Reply>,
    guard: Option<String>,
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
            let Ok(Some(target)) = tokio::task::spawn_blocking(move || target_of(&asked)).await
            else {
                return fail("The server couldn't be read from Trek's settings.".into());
            };
            let answer = if listing {
                mcp_remote::tools(&target).await.map(|all| {
                    let offered = |n: &str| {
                        guard.as_deref().is_none_or(|server| {
                            trek_core::staff::classify(server, n, &json!({})).offered()
                        })
                    };
                    let on: Vec<Value> = all
                        .into_iter()
                        .filter(|t| {
                            t["name"]
                                .as_str()
                                .is_some_and(|n| config.tool_on(n) && offered(n))
                        })
                        .collect();
                    json!({ "tools": on })
                })
            } else {
                mcp_remote::call(&target, &tool, arguments).await
            };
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

impl Workspace {
    /// Add a listed server (`trek_core::mcp_catalog`), unless it's there: one that signs in
    /// opens its sign-in straight away; one that's open or takes a token is checked.
    pub fn add_listed_mcp_server(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        cx: &mut Context<Self>,
    ) {
        if entry.added(&self.settings.tools.mcp_servers) {
            return;
        }
        self.settings.tools.mcp_servers.push(entry.server());
        self.save_settings(cx);
        self.after_listed_added(entry, entry.id, cx);
    }

    /// Add another account of listed server `entry` (a second Gmail, say): a connection of its
    /// own at the same address (`gmail-2`), which signs in straight away. Bots' access gives it
    /// on its own or with every account of its kind.
    pub fn add_mcp_account(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        cx: &mut Context<Self>,
    ) {
        if !entry.takes_accounts() {
            return;
        }
        let server = entry.another_account(&self.settings.tools.mcp_servers);
        let name = server.name.clone();
        self.settings.tools.mcp_servers.push(server);
        self.save_settings(cx);
        match entry.access {
            // Another account is added to sign in to it: no need to check it first.
            trek_core::mcp_catalog::Access::DeviceCode => self.sign_in_mcp_server(&name, cx),
            _ => self.after_listed_added(entry, &name, cx),
        }
    }

    /// Add a listed server with what the user filled in for what it asks (`Entry::asks`, in
    /// order): its keys go to the Keychain first, then it's added as [`Self::add_listed_mcp_server`]
    /// adds one.
    pub fn add_listed_mcp_server_with(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        values: Vec<String>,
        cx: &mut Context<Self>,
    ) {
        if entry.added(&self.settings.tools.mcp_servers) {
            return;
        }
        let mut server = entry.server_with(&values);
        let stashed = trek_core::runtime()
            .spawn_blocking(move || server.stash_secrets(None).map(|()| server));
        let task = cx.spawn(async move |this, cx| {
            let server = match stashed.await {
                Ok(Ok(server)) => server,
                Ok(Err(e)) => {
                    tracing::warn!("couldn't keep {}'s keys: {e:#}", entry.id);
                    return;
                }
                Err(e) => {
                    tracing::warn!("couldn't keep {}'s keys: {e}", entry.id);
                    return;
                }
            };
            let _ = this.update(cx, |this, cx| {
                if entry.added(&this.settings.tools.mcp_servers) {
                    return;
                }
                this.settings.tools.mcp_servers.push(server);
                this.save_settings(cx);
                this.after_listed_added(entry, entry.id, cx);
            });
        });
        self.keep(task);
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
            | Access::Cli { .. } => self.check_mcp_server(name, cx),
        }
    }

    /// Keep the OAuth client the user made with `vendor` (its ID in the settings, its secret in
    /// the Keychain), then add `entry` and sign in to it, or sign in again if it's there.
    pub fn save_oauth_client(
        &mut self,
        vendor: &str,
        id: &str,
        secret: &str,
        entry: &'static trek_core::mcp_catalog::Entry,
        cx: &mut Context<Self>,
    ) {
        let (id, secret) = (id.trim().to_string(), secret.trim().to_string());
        if id.is_empty() {
            return;
        }
        self.settings.tools.set_oauth_client(vendor, &id);
        self.save_settings(cx);
        let vendor = vendor.to_string();
        let saved = trek_core::runtime().spawn_blocking(move || match secret.is_empty() {
            true => trek_core::settings::secrets::delete_oauth_client_secret(&vendor),
            false => {
                if let Err(e) =
                    trek_core::settings::secrets::set_oauth_client_secret(&vendor, &secret)
                {
                    tracing::warn!("couldn't keep the {vendor} client's secret: {e:#}");
                }
            }
        });
        let task = cx.spawn(async move |this, cx| {
            let _ = saved.await;
            let _ = this.update(cx, |this, cx| {
                let there = this
                    .settings
                    .tools
                    .mcp_servers
                    .iter()
                    .find(|s| entry.is(s))
                    .map(|s| s.name.clone());
                match there {
                    Some(name) => {
                        this.cancel_mcp_sign_in(&name, cx);
                        this.sign_in_mcp_server(&name, cx);
                    }
                    None => this.add_listed_mcp_server(entry, cx),
                }
            });
        });
        self.keep(task);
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
    pub fn sign_in_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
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
        if self.mcp_sign_ins.get(name).is_some_and(McpSignIn::busy) {
            return;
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
                            McpSignIn::Failed(format!(
                                "Add your {} OAuth client first: Connections › Browse › {name}.",
                                setup.name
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
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.mcp_sign_ins
            .insert(name.to_string(), McpSignIn::Starting(id));
        cx.notify();
        let (tx, rx) = async_channel::unbounded();
        let server = name.to_string();
        let (command, args) = (config.command.clone(), config.args.clone());
        let work = trek_core::runtime().spawn(async move {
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
                },
                SignInClient::Trek(trek) => mcp_oauth::OwnClient {
                    id: trek.id.to_string(),
                    secret: Some(trek.secret.to_string()),
                    scope: Some(scope.to_string()),
                },
            });
            let step = match mcp_oauth::begin_with(&url, was.as_ref(), own.as_ref()).await {
                Err(why) => Step::Failed(why),
                Ok(Begun::Open) => Step::Open,
                Ok(Begun::Browser(sign_in)) => {
                    let _ = tx.send(Step::Browser(sign_in.url.clone())).await;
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
                                Some(Err(e)) => Step::Failed(format!(
                                    "Signed in, but it couldn't be kept in {}: {e}.",
                                    crate::words::words().your_credential_store
                                )),
                                None => Step::Failed("Signed in, but it couldn't be kept.".into()),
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
                        Step::Browser(url) => {
                            open_sign_in_page(&url, cx);
                            this.mcp_sign_ins
                                .insert(name.clone(), McpSignIn::Waiting { id, url });
                            return false;
                        }
                        Step::Code { url, code } => {
                            if !from_phone(&name, None) {
                                open_sign_in_page(&url, cx);
                            }
                            this.mcp_sign_ins
                                .insert(name.clone(), McpSignIn::Code { id, url, code });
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
                            }
                            this.save_settings(cx);
                            this.check_mcp_server(&name, cx);
                        }
                    }
                    this.mcp_sign_in_work.remove(&name);
                    from_phone(&name, Some(false));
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

    /// Remove server `name`, its tokens with it.
    pub fn remove_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(i) = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .position(|s| s.name == name)
        else {
            return;
        };
        let gone = self.settings.tools.mcp_servers.remove(i);
        // Its tokens go with it.
        gone.forget_secrets(None);
        self.mcp_checks.remove(&gone.name);
        self.cancel_mcp_sign_in(&gone.name, cx);
        mcp_remote::forget(&gone.name);
        // A sign-in being renewed right now doesn't come back once it lands: deleted again,
        // after it (`mcp_oauth::in_turn`).
        if gone.signed_in {
            let name = gone.name.clone();
            let deleted = mcp_oauth::in_turn(&gone.name, move || {
                trek_core::settings::secrets::delete_mcp_sign_in(&name)
            });
            trek_core::runtime().spawn(deleted);
        }
        // Another Microsoft account's own sign-in, kept in files of its own; the last one on
        // the sign-in Microsoft's servers share signs that out. Not from an isolated process
        // (tests, the verify app): that sign-in is in the user's own Keychain.
        let last =
            trek_core::mcp_catalog::last_shared_sign_in(&gone, &self.settings.tools.mcp_servers)
                && !trek_core::paths::isolated();
        let files = gone.clone();
        trek_core::runtime().spawn_blocking(move || {
            trek_core::mcp_catalog::forget_account_files(&files);
            if last && !trek_core::mcp_catalog::log_out_shared(&files) {
                tracing::warn!(
                    "couldn't sign {} out of Microsoft's shared sign-in",
                    files.name
                );
            }
        });
        // No bot keeps it: the next account added may be given its name.
        self.bots_forget_connection(&gone.name);
        self.save_settings(cx);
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
        server.enabled = on;
        self.save_settings(cx);
        if on {
            self.check_mcp_server(name, cx);
        }
    }

    /// Fill in listed server `name`'s asks again (`Entry::asks`, in order; one left empty keeps
    /// what it had), as the page's edit row does: its keys go to the Keychain, its sign-in and
    /// its tools' switches stay, and it's checked.
    pub fn set_listed_mcp_values(
        &mut self,
        name: &str,
        values: Vec<String>,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let Some(old) = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .cloned()
        else {
            anyhow::bail!("{name} isn't there any more.");
        };
        let Some(entry) = trek_core::mcp_catalog::of(&old) else {
            anyhow::bail!("{name} isn't one of the listed servers: change it on the Mac.");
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
        server.enabled = old.enabled;
        if server.url == old.url && server.command == old.command {
            server.off_tools = old.off_tools.clone();
            (server.signed_in, server.signed_in_as) = (old.signed_in, old.signed_in_as.clone());
        }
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
        server.stash_secrets(Some(name))?;
        old.forget_secrets(Some(&server));
        self.mcp_checks.remove(name);
        mcp_remote::forget(name);
        if let Some(slot) = self
            .settings
            .tools
            .mcp_servers
            .iter_mut()
            .find(|s| s.name == name)
        {
            *slot = server;
        }
        self.save_settings(cx);
        self.check_mcp_server(name, cx);
        Ok(())
    }

    /// Give up the sign-in to `name` that's under way (the port for the browser closes), or
    /// put away why the last one failed.
    pub fn cancel_mcp_sign_in(&mut self, name: &str, cx: &mut Context<Self>) {
        from_phone(name, Some(false));
        if let Some(work) = self.mcp_sign_in_work.remove(name) {
            work.abort();
        }
        if self.mcp_sign_ins.remove(name).is_some() {
            cx.notify();
        }
    }

    /// Sign out of `name`: what the sign-in gave is deleted from the Keychain, and agents get
    /// the server as it is again.
    pub fn sign_out_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        self.cancel_mcp_sign_in(name, cx);
        let Some(server) = self
            .settings
            .tools
            .mcp_servers
            .iter_mut()
            .find(|s| s.name == name)
        else {
            return;
        };
        (server.signed_in, server.signed_in_as) = (false, String::new());
        mcp_remote::forget(name);
        // After a renewal under way, so it can't write the sign-in back (`mcp_oauth::in_turn`).
        let gone = name.to_string();
        let deleted = mcp_oauth::in_turn(name, move || {
            trek_core::settings::secrets::delete_mcp_sign_in(&gone)
        });
        trek_core::runtime().spawn(deleted);
        self.save_settings(cx);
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
        trek_core::runtime().spawn(async move {
            // Google's servers list their tools to anyone and refuse only a call: one that isn't
            // signed in isn't working, whatever a list says.
            if matches!(listed, Some(Access::OwnClient { .. })) && !config.signed_in {
                let _ = tx.send((Err(NOT_SIGNED_IN.to_string()), None)).await;
                return;
            }
            // The Keychain is read here, off the main thread, quietly: a token an earlier copy of
            // Trek saved is locked and left out, and the check says so rather than failing on it.
            let asked = config.clone();
            let server = tokio::task::spawn_blocking(move || {
                let server = mcp_server_of(&config);
                // Read so a sign-in only an older build of Trek could read is found locked.
                if config.signed_in && config.is_http() {
                    let _ = trek_core::settings::secrets::mcp_sign_in(&config.name);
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
            let found = match server {
                Ok((_, locked)) if locked == ["sign-in"] => Err(
                    "Its sign-in is locked: an earlier copy of Trek saved it. Allow access above, or sign in again."
                        .to_string(),
                ),
                Ok((_, locked)) if !locked.is_empty() => Err(format!(
                    "Its saved {} is locked: an earlier copy of Trek saved it. Allow access above, or edit the server and paste it again.",
                    locked.join(", ")
                )),
                // Signed in from Trek: asked as Trek asks it for an agent, token and all.
                Ok(_) if signed_in => match target {
                    Some(target) => mcp_remote::tools(&target)
                        .await
                        .map(|all| mcp_remote::names(&all)),
                    None => Err("It has no address.".to_string()),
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
                        Ok(None) => Err(NOT_SIGNED_IN.to_string()),
                        // Signed in, or it couldn't say: the list says how it is. Who it is
                        // names the account in Settings and in bots' access.
                        Ok(Some(who)) => {
                            who_there = Some(who).filter(|w| !w.trim().is_empty());
                            trek_agents::mcp_check::list_tools(&server).await
                        }
                        Err(_) => trek_agents::mcp_check::list_tools(&server).await,
                    }
                }
                Ok((server, _)) => trek_agents::mcp_check::list_tools(&server).await,
                Err(e) => Err(e.to_string()),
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
                        Err(why) if why == trek_agents::mcp_check::NEEDS_SIGN_IN => {
                            McpCheck::NeedsSignIn("Needs a sign-in or a token.".into())
                        }
                        // The sign-in it had is over (its token can't be renewed).
                        Err(why) if why == mcp_remote::sign_in_again(&name) => {
                            McpCheck::NeedsSignIn("Your sign-in ended. Sign in again.".into())
                        }
                        Err(why) => McpCheck::Failed(why),
                    };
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
