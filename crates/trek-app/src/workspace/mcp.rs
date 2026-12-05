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
use trek_core::settings::McpServerConfig;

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
            McpSignIn::Starting(id) | McpSignIn::Waiting { id, .. } => Some(*id),
            McpSignIn::Failed(_) => None,
        }
    }
}

/// What a sign-in under way tells the workspace.
enum Step {
    /// The browser should open `url`.
    Browser(String),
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
pub const RESERVED_SERVERS: [&str; 6] = [
    super::orchestrate::COMPUTER_SERVER,
    "trek-simulator",
    "trek-video",
    trek_ipc::browser::SERVER,
    trek_ipc::phone::SERVER,
    trek_core::orchestrate::SERVER,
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
    pub(super) fn remote_call(&mut self, call: Call, _cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = {
            let reply = reply.clone();
            move |e: String| {
                let _ = reply.try_send(Reply::Done(Err(e)));
            }
        };
        let name = call.params["server"].as_str().unwrap_or_default();
        let Some(config) = self.user_server(name).filter(|s| s.is_http()).cloned() else {
            return fail(format!(
                "{name} isn't one of Trek's servers any more, or is switched off (Settings › Connections)."
            ));
        };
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
        trek_core::runtime().spawn(async move {
            let asked = config.clone();
            let Ok(Some(target)) = tokio::task::spawn_blocking(move || target_of(&asked)).await
            else {
                return fail("The server couldn't be read from Trek's settings.".into());
            };
            let answer = if listing {
                mcp_remote::tools(&target).await.map(|all| {
                    let on: Vec<Value> = all
                        .into_iter()
                        .filter(|t| t["name"].as_str().is_some_and(|n| config.tool_on(n)))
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

    /// Add a listed server (`trek_core::mcp_catalog`), unless it's there: one that signs in
    /// opens its sign-in straight away; one that's open or takes a token is checked.
    pub fn add_listed_mcp_server(
        &mut self,
        entry: &'static trek_core::mcp_catalog::Entry,
        cx: &mut Context<Self>,
    ) {
        use trek_core::mcp_catalog::Access;
        if entry.added(&self.settings.tools.mcp_servers) {
            return;
        }
        self.settings.tools.mcp_servers.push(entry.server());
        self.save_settings(cx);
        match entry.access {
            Access::SignIn => self.sign_in_mcp_server(entry.id, cx),
            Access::Open | Access::Token { .. } => self.check_mcp_server(entry.id, cx),
        }
    }

    /// Sign in to remote server `name` in the user's browser: find its sign-in, register Trek
    /// with it, open the page, wait for the browser to come back, and keep what it gives in
    /// the Keychain. `mcp_sign_ins` says how far it's got; signed in, the server is checked.
    pub fn sign_in_mcp_server(&mut self, name: &str, cx: &mut Context<Self>) {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let Some(url) = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| s.url.clone())
        else {
            return;
        };
        if self.mcp_sign_ins.get(name).is_some_and(McpSignIn::busy) {
            return;
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        self.mcp_sign_ins
            .insert(name.to_string(), McpSignIn::Starting(id));
        cx.notify();
        let (tx, rx) = async_channel::unbounded();
        let server = name.to_string();
        let work = trek_core::runtime().spawn(async move {
            // Registered here before? The same client signs in again (while its port is free).
            let asked = server.clone();
            let was = tokio::task::spawn_blocking(move || {
                trek_core::settings::secrets::mcp_sign_in(&asked)
                    .and_then(|t| mcp_oauth::Saved::parse(&t))
            })
            .await
            .ok()
            .flatten();
            let step = match mcp_oauth::begin(&url, was.as_ref()).await {
                Err(why) => Step::Failed(why),
                Ok(Begun::Open) => Step::Open,
                Ok(Begun::Browser(sign_in)) => {
                    let _ = tx.send(Step::Browser(sign_in.url.clone())).await;
                    match sign_in.finish().await {
                        Err(why) => Step::Failed(why),
                        Ok(saved) => {
                            let (who, text) = (saved.who.clone(), saved.text());
                            let kept = tokio::task::spawn_blocking(move || {
                                trek_core::settings::secrets::set_mcp_sign_in(&server, &text)
                            })
                            .await;
                            match kept {
                                Ok(Ok(())) => Step::Done(who),
                                Ok(Err(e)) => Step::Failed(format!(
                                    "Signed in, but it couldn't be kept in {}: {e}.",
                                    crate::words::words().your_credential_store
                                )),
                                Err(e) => Step::Failed(e.to_string()),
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
                                s.signed_in = true;
                                s.signed_in_as = who.unwrap_or_default();
                            }
                            this.save_settings(cx);
                            this.check_mcp_server(&name, cx);
                        }
                    }
                    this.mcp_sign_in_work.remove(&name);
                    true
                });
                if !matches!(over, Ok(false)) {
                    break;
                }
            }
        });
        self.keep(task);
    }

    /// Give up the sign-in to `name` that's under way (the port for the browser closes), or
    /// put away why the last one failed.
    pub fn cancel_mcp_sign_in(&mut self, name: &str, cx: &mut Context<Self>) {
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
        let gone = name.to_string();
        trek_core::runtime().spawn_blocking(move || {
            trek_core::settings::secrets::delete_mcp_sign_in(&gone);
        });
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
        trek_core::runtime().spawn(async move {
            // The Keychain is read here, off the main thread, quietly: a token an earlier copy of
            // Trek saved is locked and left out, and the check says so rather than failing on it.
            let asked = config.clone();
            let server = tokio::task::spawn_blocking(move || {
                let server = mcp_server_of(&config);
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
            let found = match server {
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
                Ok((server, _)) => trek_agents::mcp_check::list_tools(&server).await,
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(found).await;
        });
        let name = name.to_string();
        let task = cx.spawn(async move |this, cx| {
            let Ok(found) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                // Only the latest check of a server that's still there counts.
                if this.mcp_checks.get(&name) == Some(&McpCheck::Checking(id)) {
                    let found = match found {
                        Ok(tools) => McpCheck::Works(tools),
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
