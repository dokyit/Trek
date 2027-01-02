//! Live agent sessions. Every backend (vendor CLI, ACP agent, direct API) is driven through the
//! same channel pair: the UI sends [`Command`]s and receives normalized [`AgentEvent`]s.
//! Sessions run on `trek_core::runtime()`; channels are executor-agnostic.

mod title;
pub use title::{generate_commit_message, generate_title};
mod acp;
mod claude;
mod claude_steps;
mod codex;
mod codex_reads;
mod direct;
pub mod free_start;
pub mod limits;
pub mod mcp_check;
pub mod mcp_device;
pub mod mcp_oauth;
pub mod mcp_remote;
pub mod mock;
mod opencode;
pub mod opencode_free;
mod rules;
#[cfg(not(any(test, feature = "stand-ins")))]
mod stand_in;
#[cfg(any(test, feature = "stand-ins"))]
pub mod stand_in;
mod status;
#[cfg(all(test, windows))]
mod tests_cmd_args;
#[cfg(test)]
mod tests_stop;

pub use acp::{AcpInfo, acp_authenticate, acp_probe, acp_probe_fresh};
pub use claude::Replay as ClaudeReplay;
/// What a Codex thread on Windows is told when its sandbox needs its one-time setup: the thread
/// view offers to run codex in Trek's terminal beside it.
pub use codex::SANDBOX_SETUP_NOTICE as CODEX_SANDBOX_SETUP_NOTICE;
pub use codex::list_models as codex_models;
pub use direct::custom::{Check as CustomCheck, check as check_custom_endpoint};
pub use direct::web::html_to_text;
pub use direct::{
    KeyCheck, NeedsWorkspace, cache_direct_models, cached_direct_models, check_api_key,
    direct_provider_models, forget_direct_models, level_would_ask, load_all_cached_direct_models,
};
/// The Direct harness's agent loop with its options exposed: a key given rather than read from
/// the keychain, another endpoint, the tools run elsewhere (`ToolExecutor`), and an `Observer`
/// of each request, tool call and script run. `trek-bench` drives it; Trek's own Direct
/// sessions run it with the defaults.
pub mod direct_harness {
    pub use crate::direct::executor::{
        ExecOutput, ExecutorGone, LocalExecutor, StdioExecutor, ToolExecutor,
    };
    pub use crate::direct::{DirectOptions, Observer, Stop, endpoint, run_with};
    pub use trek_script::ScriptResult;
}
/// MCP servers Trek runs and talks to itself (stdio or HTTP), started when first needed.
pub use direct::mcp::McpHub;
pub use limits::{Limit, LimitScope};
pub use opencode::share_history as share_opencode_history;
pub use status::{
    AgentStatus, CommandKind, ResetCredit, SlashCommand, USAGE_LATE, UsageLimit, claude_commands,
    claude_status, codex_commands, codex_consume_reset, codex_status, devin_status, grok_status,
};

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use trek_core::{AgentId, Effort, HandHolding, TokenUsage, UsageCost};
use trek_i18n::{Said, said};

#[derive(Debug, Clone)]
pub struct SessionConfig {
    pub agent: AgentId,
    pub cwd: PathBuf,
    pub model: Option<String>,
    pub effort: Effort,
    pub hand_holding: HandHolding,
    pub plan: bool,
    /// Nothing may change files, whatever `hand_holding` lets through (a sub-agent that only
    /// advises): Claude loses its editing tools, ACP agents work in plan mode and can't write
    /// through Trek, Codex keeps the read-only sandbox `Supervised` gives it.
    pub read_only: bool,
    /// The agent's own session id to resume.
    pub resume: Option<String>,
    /// Resume only the conversation up to this point of `resume` (an id from `AgentEvent::Mark`):
    /// everything after it is dropped.
    pub resume_at: Option<String>,
    /// Open `resume` as a copy (a fork), leaving the session itself as it is.
    pub fork: bool,
    /// What was said so far, for a session that starts afresh in a conversation already under
    /// way: the first message carries it. With `resume` set it's the fallback, used if the agent
    /// can't take its session back to `resume_at`.
    pub recap: Option<String>,
    /// Fast mode: Claude `fastMode`, or the Codex service tier to use.
    pub fast: Option<String>,
    /// Extra MCP servers to attach to the session, on top of the agent's own config.
    pub mcp_servers: Vec<McpServer>,
    /// What Trek tells the agent about the project (its verification skill): Claude Code and Direct get it
    /// as part of its system prompt (`notes_in_system_prompt`), other agents with the session's
    /// first message, so Trek gives a session that resumes only notes it hasn't told the thread.
    pub instructions: Option<String>,
    /// Folders outside `cwd` the agent may read without asking (the guides Trek ships): Claude
    /// Code gets them with `--add-dir`, Codex in what its commands may read (`codex_reads`).
    pub read_dirs: Vec<PathBuf>,
    /// Claude Code keeps the built-in tools Trek does its own way or can't show
    /// (`claude::LEFT_OUT_TOOLS`); without it they're left out of the session. Other agents
    /// ignore it.
    pub claude_extra_tools: bool,
    /// A Claude model compacts its conversation by itself when it nears this many tokens, on a
    /// model whose window is larger too (Settings › General; `None`: left to the agent). Claude
    /// Code and ACP agents are started with `claude::COMPACT_WINDOW_VAR` unless the user set
    /// their own (`claude::compact_window`); a Direct session counts a Claude model's window
    /// as no larger (`claude_window`). Other models ignore it.
    pub compact_claude_at: Option<u64>,
    /// Offer the `script` tool (`trek-script`: a program that calls the other tools). Direct
    /// sessions only; off in Trek for now (`trek-bench --script on` turns it on).
    pub script: bool,
    /// The thread's transcript log (`trek_core::session_log`), which Trek keeps as items come
    /// in. A Direct session searches it with its own `transcript_search` and `transcript_read`
    /// once it has started a fresh context (`direct::continue_fresh`) or from a recap.
    pub transcript: Option<PathBuf>,
    /// A bot's session (`trek_core::bots::access`): only the servers in `mcp_servers`, and the
    /// bot's own rules before the user's.
    pub bot: Option<BotSession>,
    /// What lies in `cwd` came from elsewhere (a board's page and what it loads), so no config
    /// found there counts. OpenCode is told so. For the others no file is laid out there under a
    /// name they'd read as theirs (`trek_core::designs::page`).
    ///
    /// Nor do the person's own hooks run, where the agent has a switch for them (Claude Code,
    /// Codex, Droid, and those Grok borrows from others): one that checks code sends the agent
    /// back over a drawn page, and what it answers to that isn't about the page. Trek's own rules
    /// hold all the same.
    ///
    /// Claude Code gets no shell, web or skills here; the others are told to leave them, and ask
    /// before they run anything that isn't harmless.
    pub ignore_project_config: bool,
}

/// What's different about a bot's session.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BotSession {
    /// Permission rules for this bot alone, tried before the user's.
    pub rules: Vec<trek_core::permission_rules::PermissionRule>,
    /// Every edit, command and fetch is the user's call: no rule of theirs, in Trek or in the
    /// agent's own settings, waves one through (a staff bot whose task may carry words from
    /// outside).
    pub asks_all: bool,
    /// Nothing reaches it from the web: no fetch, no search, and no shell to do it with where
    /// the agent can read without one (the staff's lead).
    pub offline: bool,
    /// Its own web search needs no yes, though `asks_all` (a bot given looking for work: a search
    /// reaches its agent's own search alone, not a page).
    pub searches: bool,
    /// Outside text started it (Muse's): what the user's rules allow without asking is asked
    /// about here. Those that ask or refuse still hold.
    pub outside: bool,
    /// Not a bot's session: a thread an agent on another computer paired with Trek started here,
    /// whose `rules` are that computer's (its user's rules that ask or refuse, there as here). It
    /// has the agent's own servers and spends as any thread of the user's does.
    pub from_machine: bool,
}

impl BotSession {
    /// Whether this is a bot's session, rather than a thread's with rules of its own.
    pub fn is_bot(&self) -> bool {
        !self.from_machine
    }

    /// The rules in force for it, with the user's and Trek's as `current` has them.
    pub fn rules_before(
        &self,
        current: &[trek_core::permission_rules::PermissionRule],
    ) -> Vec<trek_core::permission_rules::PermissionRule> {
        use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
        let mut rules: Vec<PermissionRule> = match self.offline {
            true => [
                (RuleKind::Fetch, "*"),
                (RuleKind::Tool, "WebFetch"),
                (RuleKind::Tool, "WebSearch"),
            ]
            .map(|(kind, pattern)| PermissionRule::new(kind, pattern, RuleAction::Deny))
            .to_vec(),
            false => vec![],
        };
        let waves = |r: &&PermissionRule| r.action == RuleAction::Allow;
        let own = self.rules.iter().filter(|r| !self.asks_all || !waves(r));
        let theirs = (current.iter()).filter(|r| !(self.asks_all || self.outside) || !waves(r));
        rules.extend(own.chain(theirs).cloned());
        // Last, so that a rule of the user's that asks or refuses still holds.
        if self.searches && self.asks_all && !self.offline {
            rules.push(trek_core::permission_rules::own_apps::search());
        }
        rules
    }
}

impl SessionConfig {
    /// Whether the agent gets only the servers Trek hands it: its own (Claude Code's claude.ai
    /// connectors and MCP config, Codex's config, apps and plugins) are left out. A bot's are.
    pub fn only_given_servers(&self) -> bool {
        self.bot.as_ref().is_some_and(BotSession::is_bot)
    }

    /// The permission rules in force for this session: a bot's own first, then the user's and
    /// Trek's (`permission_rules::current`), read afresh each time.
    pub fn rules(&self) -> std::sync::Arc<Vec<trek_core::permission_rules::PermissionRule>> {
        rules_for(self.bot.as_ref())
    }
}

/// The permission rules in force for `bot`'s session, or for any other.
pub(crate) fn rules_for(
    bot: Option<&BotSession>,
) -> std::sync::Arc<Vec<trek_core::permission_rules::PermissionRule>> {
    let current = trek_core::permission_rules::current();
    match bot {
        Some(b) if *b != BotSession::default() => std::sync::Arc::new(b.rules_before(&current)),
        _ => current,
    }
}

/// An MCP server Trek adds to a session.
#[derive(Debug, Clone, PartialEq)]
pub struct McpServer {
    pub name: String,
    pub transport: McpTransport,
    /// How long one of its tool calls may take, where the agent caps that itself (Codex: a
    /// minute unless told). Trek's sub-agent tools can wait on a sub-agent for many minutes.
    pub tool_timeout_secs: Option<u64>,
    /// Its values (variables of a command's, headers of an address's) that are in the Keychain:
    /// put in as the session starts ([`McpServer::filled`]), not by whoever asks for one.
    pub kept: Vec<trek_core::settings::KeptValue>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum McpTransport {
    /// A command the agent starts and talks to over its stdio.
    Stdio {
        command: String,
        args: Vec<String>,
        env: Vec<(String, String)>,
    },
    /// A server already running at `url` (streamable HTTP), sent `headers` with each request.
    Http {
        url: String,
        headers: Vec<(String, String)>,
    },
}

impl McpServer {
    pub fn stdio(
        name: impl Into<String>,
        command: impl Into<String>,
        args: Vec<String>,
        env: Vec<(String, String)>,
    ) -> Self {
        Self {
            name: name.into(),
            transport: McpTransport::Stdio {
                command: command.into(),
                args,
                env,
            },
            tool_timeout_secs: None,
            kept: vec![],
        }
    }

    pub fn http(
        name: impl Into<String>,
        url: impl Into<String>,
        headers: Vec<(String, String)>,
    ) -> Self {
        Self {
            name: name.into(),
            transport: McpTransport::Http {
                url: url.into(),
                headers,
            },
            tool_timeout_secs: None,
            kept: vec![],
        }
    }

    /// With its [`McpServer::kept`] values put in, read from the Keychain: off the window's
    /// thread. One that's gone, or locked, isn't sent.
    pub fn filled(mut self) -> Self {
        let values = match &mut self.transport {
            McpTransport::Stdio { env, .. } => env,
            McpTransport::Http { headers, .. } => headers,
        };
        for kept in std::mem::take(&mut self.kept) {
            if let Some(value) = kept.read() {
                // The user's own stands over one Trek put there by the same name.
                values.retain(|(name, _)| *name != kept.name);
                values.push((kept.name, value));
            }
        }
        self
    }

    /// The environment a stdio server is started with (none for a remote one).
    pub fn env(&self) -> &[(String, String)] {
        match &self.transport {
            McpTransport::Stdio { env, .. } => env,
            McpTransport::Http { .. } => &[],
        }
    }

    pub fn is_http(&self) -> bool {
        matches!(self.transport, McpTransport::Http { .. })
    }

    /// `{command, args, env}` or `{type: "http", url, headers}`: the shape Claude's `mcpServers`
    /// takes (Codex's differs for HTTP, see `codex::codex_mcp_servers`).
    pub(crate) fn to_json(&self) -> serde_json::Value {
        let map = |pairs: &[(String, String)]| -> serde_json::Map<String, serde_json::Value> {
            pairs
                .iter()
                .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
                .collect()
        };
        match &self.transport {
            McpTransport::Stdio { command, args, env } => {
                serde_json::json!({ "command": command, "args": args, "env": map(env) })
            }
            McpTransport::Http { url, headers } => {
                serde_json::json!({ "type": "http", "url": url, "headers": map(headers) })
            }
        }
    }
}

/// What a thread says when an agent's program isn't there: where Trek installs it, and the
/// line that does (the catalog's, as Settings runs it).
pub(crate) fn not_installed(name: &str, key: &str) -> Said {
    match trek_core::catalog::install_hint(key) {
        Some(hint) => said!(
            "error-not-installed-command",
            agent = name,
            command = hint.here()
        ),
        None => said!("error-not-installed", agent = name),
    }
}

/// `program` that didn't start, and `why`.
pub(crate) fn start_failed(
    program: impl std::fmt::Display,
    why: impl std::fmt::Display,
) -> anyhow::Error {
    anyhow::anyhow!(said!(
        "error-start-failed",
        program = program.to_string(),
        why = why.to_string()
    ))
}

/// What a thread says of `error`: the message it carries, else its words.
pub fn error_said(error: &anyhow::Error) -> Said {
    if let Some(failed) = error.downcast_ref::<direct::failure::RequestFailure>() {
        return failed.message.clone();
    }
    if let Some(codex::ResponseTimeout(said)) = error.downcast_ref() {
        return said.clone();
    }
    // Given as a context too, which its source hides from `Said::of`.
    if let Some(said) = error.downcast_ref::<Said>() {
        return said.clone();
    }
    Said::of(&**error)
}

/// "a, b and c"; `None` for no items.
pub(crate) fn listed(items: &[Said]) -> Option<Said> {
    let (last, rest) = items.split_last()?;
    let Some((first, rest)) = rest.split_first() else {
        return Some(last.clone());
    };
    let first = rest
        .iter()
        .fold(first.clone(), |all, one| all.and(", ", one.clone()));
    Some(said!("notice-and", first = first, last = last))
}

/// Keep Trek's own channel variables out of an agent process's environment. They belong to the
/// MCP servers Trek starts for the session, never to the agent (or anything it spawns).
///
/// Every program Trek starts already leaves out the ones Trek itself inherited
/// (`trek_core::procs::command`); this also takes back any set on `cmd` since, so call it after
/// the last `env`/`envs`.
pub(crate) fn strip_channel_env(cmd: &mut tokio::process::Command) {
    let set: Vec<std::ffi::OsString> = cmd
        .as_std()
        .get_envs()
        .map(|(name, _)| name.to_os_string())
        .filter(|name| trek_core::procs::is_channel_env(&name.to_string_lossy()))
        .collect();
    for name in set {
        cmd.env_remove(name);
    }
    for name in trek_core::procs::CHANNEL_ENV {
        cmd.env_remove(name);
    }
}

/// `{name: {…}, ...}` for a set of servers, as `agent` can start them, and the notices for the
/// ones it can't (left out). The user's own settings are never changed, only what's handed over.
pub(crate) fn mcp_servers_json(
    servers: &[McpServer],
    agent: BatchHandOff,
) -> (serde_json::Value, Vec<Said>) {
    mcp_servers_json_with(servers, agent, cfg!(windows), |name| {
        trek_core::detect::which_in(trek_core::detect::login_path(), name)
    })
}

/// `mcp_servers_json` with the platform and the lookup of a command name as arguments, so both
/// platforms' output is tested on either.
pub(crate) fn mcp_servers_json_with(
    servers: &[McpServer],
    agent: BatchHandOff,
    windows: bool,
    resolve: impl Fn(&str) -> Option<PathBuf>,
) -> (serde_json::Value, Vec<Said>) {
    let mut out = serde_json::Map::new();
    let mut left_out = vec![];
    for server in servers {
        let mut entry = server.to_json();
        if let McpTransport::Stdio { command, args, .. } = &server.transport {
            match agent_stdio_command(agent, command, args, windows, &resolve) {
                Ok(Some((command, args))) => {
                    entry["command"] = serde_json::json!(command);
                    entry["args"] = serde_json::json!(args);
                }
                Ok(None) => {}
                Err(problem) => {
                    left_out.push(mcp_left_out_notice(&server.name, problem));
                    continue;
                }
            }
        }
        out.insert(server.name.clone(), entry);
    }
    (serde_json::Value::Object(out), left_out)
}

/// What the user is told about a stdio server `agent_stdio_command` found a `problem` with.
pub(crate) fn mcp_left_out_notice(server: &str, problem: Said) -> Said {
    said!("notice-server-left-out", server = server, why = problem)
}

/// How an agent can start a stdio MCP server whose command is a batch script (`npx.cmd`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BatchHandOff {
    /// `cmd /c <command> <args>`: Claude Code starts servers with Node's `spawn`, which refuses a
    /// batch file (and finds no `npx` without the extension); cmd.exe starts it, and reads the
    /// whole command line by its own rules.
    CmdWrapper,
    /// The script's own path: Codex is a Rust program starting servers with tokio's `Command`,
    /// which runs a `.cmd` path through cmd.exe with every argument safely quoted.
    ResolvedPath,
}

/// What an agent is told to run for a stdio server's `command` and `args`: `None` when as written
/// is right. On Windows a command that is (or is found as) a `.cmd` or `.bat` is handed over as
/// `agent` says; an `Err` says why it can't be (in words for the user).
fn agent_stdio_command(
    agent: BatchHandOff,
    command: &str,
    args: &[String],
    windows: bool,
    resolve: &dyn Fn(&str) -> Option<PathBuf>,
) -> Result<Option<(String, Vec<String>)>, Said> {
    if !windows {
        return Ok(None);
    }
    let bare = trek_core::detect::is_bare_name_on(command, true);
    let program = if bare {
        resolve(command)
    } else {
        Some(PathBuf::from(command))
    };
    let Some(program) = program.filter(|p| {
        p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
    }) else {
        return Ok(None);
    };
    if let BatchHandOff::ResolvedPath = agent {
        return match trek_core::detect::batch_script_problem(&program, args) {
            Some(problem) => Err(problem),
            None => Ok(Some((
                program.to_string_lossy().into_owned(),
                args.to_vec(),
            ))),
        };
    }
    // Found by name, cmd.exe finds it again by that name; a path is written with backslashes (a
    // `/` begins cmd's switches).
    let target = if bare {
        command.to_string()
    } else {
        command.replace('/', "\\")
    };
    let Some(problem) = cmd_wrapper_problem(&program, &target, args) else {
        return Ok(Some((
            "cmd".into(),
            ["/c".to_string(), target]
                .into_iter()
                .chain(args.iter().cloned())
                .collect(),
        )));
    };
    // npm's shims (`npx.cmd`, a global package's `.cmd`) only run Node on a script: one cmd.exe
    // can't be handed goes to Node and that script instead, which take every argument as written
    // (`&`, `%`, a quote, a line break) from a folder of any name.
    match node_and_script(&program, resolve) {
        Some((node, script)) => Ok(Some((
            node,
            std::iter::once(script)
                .chain(args.iter().cloned())
                .collect(),
        ))),
        None => Err(problem),
    }
}

/// Why `cmd /c <target> <args>` can't carry a batch script's command as written, if it can't.
fn cmd_wrapper_problem(program: &Path, target: &str, args: &[String]) -> Option<Said> {
    if let Some(problem) = trek_core::detect::batch_script_problem(program, args) {
        return Some(problem);
    }
    let name = trek_core::detect::script_name(program);
    if let Some(n) = std::iter::once(target)
        .chain(args.iter().map(String::as_str))
        .position(|a| a.contains(['&', '|', '<', '>', '^', '%', '"']))
    {
        return Some(if n == 0 {
            said!("error-batch-name", script = name)
        } else {
            said!("error-batch-argument", script = name, argument = n)
        });
    }
    target
        .contains(' ')
        .then(|| said!("error-batch-space", script = name))
}

/// What an npm shim runs: Node, and the script. Two kinds: cmd-shim's, beside each global
/// package's binary (`codex.cmd`), and npm's own `npm.cmd` and `npx.cmd`, beside Node. Node is
/// the one beside the shim when it's there, as both prefer, else the one `resolve` finds by name,
/// as they would. `None` for a batch script that's neither, or whose script isn't there.
fn node_and_script(
    shim: &Path,
    resolve: &dyn Fn(&str) -> Option<PathBuf>,
) -> Option<(String, String)> {
    let text = std::fs::read_to_string(shim)
        .ok()
        .filter(|t| t.len() < 8 * 1024)?;
    // Both run Node: `IF EXIST "%dp0%\node.exe"`, `SET "NODE_EXE=%~dp0\node.exe"`.
    if !text.contains("node.exe") {
        return None;
    }
    let beside = shim.with_file_name("node.exe");
    let node = if beside.is_file() {
        beside
    } else {
        resolve("node")?
    };
    let script = match trek_core::agent_update::cmd_shim_target(shim, &text) {
        Some(script) => script,
        None => {
            let own = npm_own_shim(shim, &text)?;
            // As the shim does on every run: a global npm, in the folder npm-prefix.js names,
            // runs instead of the one beside Node.
            own.global
                .and_then(|(prefix_js, within)| {
                    Some(npm_global_prefix(&node, &prefix_js)?.join(within))
                })
                .filter(|s| s.is_file())
                .unwrap_or(own.script)
        }
    };
    script.is_file().then(|| {
        (
            node.to_string_lossy().into_owned(),
            script.to_string_lossy().into_owned(),
        )
    })
}

/// Node's own `npm.cmd` and `npx.cmd` (npm writes them; they aren't cmd-shim's): the script they
/// run, and how a global npm takes over.
#[derive(Debug, PartialEq)]
struct NpmShim {
    /// The variable the last line runs, `"%NODE_EXE%" "%NPX_CLI_JS%" %*`, as set beside it:
    /// `SET "NPX_CLI_JS=%~dp0\node_modules\npm\bin\npx-cli.js"`.
    script: PathBuf,
    /// `npm-prefix.js`, which prints npm's global folder, and where in that folder a global npm's
    /// own script would be: `SET "NPM_PREFIX_NPX_CLI_JS=%%F\node_modules\npm\bin\npx-cli.js"`.
    global: Option<(PathBuf, PathBuf)>,
}

fn npm_own_shim(shim: &Path, text: &str) -> Option<NpmShim> {
    let dir = shim.parent()?;
    let lines = || text.lines().map(str::trim);
    let var = lines()
        .filter_map(|l| l.strip_prefix("\"%NODE_EXE%\" \"%"))
        .last()?
        .split_once('%')?
        .0;
    let set = |name: &str| {
        lines().find_map(|l| {
            l.strip_prefix("SET \"")?
                .strip_prefix(name)?
                .strip_prefix('=')?
                .strip_suffix('"')
        })
    };
    let under = |value: &str, folder: &str| {
        value
            .strip_prefix(folder)
            .map(|rest| PathBuf::from(rest.trim_start_matches(['\\', '/'])))
    };
    let script = dir.join(under(set(var)?, "%~dp0")?);
    let global = set("NPM_PREFIX_JS")
        .and_then(|v| under(v, "%~dp0"))
        .map(|js| dir.join(js))
        .zip(set(&format!("NPM_PREFIX_{var}")).and_then(|v| under(v, "%%F")));
    Some(NpmShim { script, global })
}

/// npm's global folder, as `npm-prefix.js` prints it to Node's shims (they ask on every run);
/// `None` when it says nothing within ten seconds.
fn npm_global_prefix(node: &Path, prefix_js: &Path) -> Option<PathBuf> {
    use std::io::Read as _;
    let mut child = trek_core::procs::command(node)
        .arg(prefix_js)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        let _ = tx.send(out);
    });
    let out = rx.recv_timeout(std::time::Duration::from_secs(10)).ok();
    if out.is_none() {
        let _ = child.kill();
    }
    let _ = child.wait();
    // The shim's `FOR /F` keeps the last line it's given.
    let out = String::from_utf8(out?).ok()?;
    let prefix = out
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()?;
    Some(PathBuf::from(prefix))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    AllowForSession,
    Deny,
}

/// Something richer than allow/deny that the agent put to the user.
#[derive(Debug, Clone, PartialEq)]
pub enum Prompt {
    /// Multiple-choice questions (Claude's AskUserQuestion).
    Questions(Vec<Question>),
    /// A plan to approve before the agent starts changing things (Claude's ExitPlanMode), as Markdown.
    Plan(String),
    /// A secret the agent asked for through Trek's `request_secret`: Trek saves the value and tells
    /// the agent where, so it's never in the conversation. Answered in its card: on this computer,
    /// or from a paired device over its own connection (`secret_answer`), the value going one
    /// way only, to the computer that asked.
    Secret { name: String, why: String },
    /// What a remote server asks the person before it does what the agent called it for
    /// (`mcp_remote::Asks`). The agent has no part in it: it's answered in its card or on a
    /// paired device, and a plain decision is only ever a no.
    Server(trek_core::server_form::ServerForm),
}

impl Prompt {
    /// A secret's request as a one-question form, for a card that already takes masked answers.
    pub fn secret_question(name: &str, why: &str) -> Question {
        Question {
            question: why.to_string(),
            header: name.to_string(),
            options: vec![],
            multi: false,
            secret: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub question: String,
    pub header: String,
    /// `(label, description)`
    pub options: Vec<(String, String)>,
    pub multi: bool,
    /// The answer is a secret (a token, a password): it must not be shown or kept.
    pub secret: bool,
}

/// Who pays for a session's tokens. Cost figures only mean money for `Metered` sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Billing {
    /// A subscription login ("Claude Max", "ChatGPT Plus"; `None` when the plan isn't named):
    /// usage counts against the plan's limits, and per-token costs are API-price estimates.
    Plan(Option<String>),
    /// Charged per token: an API key, or a cloud account (Bedrock, Vertex).
    Metered,
    /// A model running on this Mac.
    Local,
}

#[derive(Debug, Clone)]
pub enum Command {
    /// Answers to a `Prompt::Questions` request: `(question, chosen labels or free text)`.
    Answer {
        request_id: String,
        answers: Vec<(String, String)>,
    },
    /// A user message; `images` are local image files attached before the text.
    Prompt {
        text: String,
        images: Vec<PathBuf>,
    },
    /// The workspace has applied the turn's outcome and permits this pending follow-up.
    WakeBackground(i64),
    Interrupt,
    /// The user's message has waited long enough behind the step the agent is on (`STEER_GRACE`):
    /// let the agent read it, if that can be done with nothing cut short. Claude Code moves the
    /// running command or sub-agent to its background, and Trek's own loop leaves the command
    /// running and goes on; Codex ends its own waits by itself, and an ACP agent has no way.
    /// Sent again each second while the message is unread: nothing may be movable yet.
    MakeWay,
    /// The user pressed Send now on a message the agent hasn't read: the step it waits behind is
    /// stopped where it can't be left running, and the turn goes on with the message.
    ReadNow,
    Respond {
        request_id: String,
        decision: Decision,
    },
    /// The user typed a reply at a card: the `Respond`s that decline what's up come next, then
    /// their words, as a `Prompt`. Trek's own loop waits for those before it goes on; a CLI has
    /// its own way to take them.
    Replying,
    /// The user is typing the next message, with no turn running: what it will need and has gone
    /// cold is made ready (Trek's own loop: `direct::head_start`). It carries nothing of theirs.
    /// A vendor's agent is ready as long as its process is up.
    Warm,
    /// Where the thread's transcript is (`SessionConfig::transcript`), for a session that was
    /// started before it had a thread. Comes ahead of the first message; only Trek's own loop
    /// reads it.
    Transcript(PathBuf),
    SetHandHolding(HandHolding),
    SetModel {
        model: String,
        effort: Effort,
    },
    /// Settings a session is started with (`SessionConfig::plan`, `fast`, `effort`), for one that
    /// can't be restarted to take them (it has work running in the background). Agents that read
    /// them per turn, or can be told mid-session, take them now; the others with their next session.
    SetModes {
        plan: bool,
        fast: Option<String>,
        effort: Effort,
    },
    /// Read the end of a background task's output (`BackgroundTask::readable`); the answer
    /// comes back as `AgentEvent::TaskOutput`. Starts no turn.
    ReadTask {
        id: String,
    },
    /// Stop a background task (`BackgroundTask::stoppable`), or one of the agent's own
    /// sub-agents by the call that launched it (`SubAgentControl::stop`).
    StopTask {
        id: String,
    },
    /// A message for one of the agent's own sub-agents mid-run, by the call that launched it
    /// (`SubAgentControl::message`).
    MessageTask {
        id: String,
        text: String,
    },
    Shutdown,
}

/// A piece of a sub-agent's own transcript (`AgentEvent::TaskLog`).
#[derive(Debug, Clone, PartialEq)]
pub enum TaskEntry {
    /// What it was sent to do.
    Prompt(String),
    /// Something it said.
    Text(String),
    /// A call it made, titled as the agent's own rows are.
    Call {
        id: String,
        title: String,
        detail: String,
    },
    /// What call `id` gave back.
    Result {
        id: String,
        output: String,
        ok: bool,
    },
}

/// What Trek can do with an agent's own sub-agents while they run (Trek's, which run in threads
/// of their own, take anything a thread does).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SubAgentControl {
    /// `Command::StopTask` with the call that launched one stops it, and leaves its parent
    /// working.
    pub stop: bool,
    /// `Command::MessageTask` reaches it mid-run.
    pub message: bool,
}

impl SubAgentControl {
    /// For `agent`'s own: Claude Code stops one (`stop_task`) and takes no message for it; Codex
    /// steers and interrupts its sub-agents' own threads (`turn/steer`, `turn/interrupt`); Trek's
    /// scripted mock does both, as the tests and the isolated app drive it. Others have none
    /// Trek can reach.
    pub fn of(agent: &AgentId) -> SubAgentControl {
        match agent {
            AgentId::ClaudeCode => SubAgentControl {
                stop: true,
                message: false,
            },
            AgentId::Codex => SubAgentControl {
                stop: true,
                message: true,
            },
            AgentId::Direct(p) if trek_core::catalog::is_mock(p) => SubAgentControl {
                stop: true,
                message: true,
            },
            _ => SubAgentControl::default(),
        }
    }

    /// Why there's no message for `agent`'s own sub-agents, in the words the row says it.
    pub fn no_message(agent: &AgentId) -> Said {
        said!("sub-agent-no-message", agent = agent.display_name())
    }
}

/// Work an agent left running between turns: a shell command (a dev server, a test watcher, a
/// browser session), a `Monitor` watching one, or a sub-agent of its own. It outlives the turn
/// that started it, and when it reports, the agent may take a turn by itself.
#[derive(Debug, Clone, PartialEq)]
pub struct BackgroundTask {
    /// The agent's id for it (what `Command::ReadTask` and `Command::StopTask` take).
    pub id: String,
    pub kind: BackgroundKind,
    /// What it is, in the agent's words: the command, or the task's description.
    pub title: String,
    /// The tool call that started it, when the agent says.
    pub call: Option<String>,
    /// Its output can be read while it runs (`Command::ReadTask`).
    pub readable: bool,
    /// The agent can stop it on request (`Command::StopTask`).
    pub stoppable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundKind {
    /// A shell command left running.
    Shell,
    /// A command whose output the agent watches, an event at a time (Claude's `Monitor`).
    Monitor,
    /// One of the agent's own sub-agents, working on while the agent waits for its report.
    Agent,
    /// Anything else (a workflow, a long MCP call).
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentEvent {
    /// The agent is up; `native_id` resumes it later.
    Started {
        native_id: String,
        model: Option<String>,
    },
    /// Streaming assistant text, appended to the current message.
    TextDelta(String),
    /// The final text of the current assistant message (replaces streamed text).
    TextDone(String),
    ReasoningDelta(String),
    ToolStarted {
        id: String,
        title: String,
        detail: String,
    },
    ToolFinished {
        id: String,
        output: String,
        ok: bool,
    },
    /// Lines a tool call that changed a file added and removed (sent once known; a later report
    /// for the same call replaces it).
    ToolLines {
        id: String,
        added: u32,
        removed: u32,
    },
    /// The agent needs the user: a yes/no approval, or (`prompt`) a question or a plan to review.
    PermissionRequest {
        request_id: String,
        title: String,
        detail: String,
        prompt: Option<Prompt>,
        /// What it would do, as a permission rule reads it, where the agent says: what the card's
        /// "Always allow…" makes a rule from.
        call: Option<trek_core::permission_rules::Call>,
    },
    /// The agent settled a request on its own (it timed out, or the turn moved on): its card goes.
    PermissionResolved {
        request_id: String,
    },
    /// A diff stat for the turn, when the agent reports one.
    DiffStat {
        additions: i64,
        deletions: i64,
    },
    /// A turn ended (`error`: why it failed, or "Interrupted"). What it cost came before it, in
    /// its `Usage` reports.
    TurnComplete {
        error: Option<Said>,
    },
    /// Tokens currently in the context window, and the window size.
    Context {
        used: u64,
        window: u64,
    },
    /// How many tokens the context holds when the agent compacts by itself, where it says
    /// (Claude Code, and a Direct session held to `SessionConfig::compact_claude_at`). `None`:
    /// it doesn't say, or won't.
    CompactsAt(Option<u64>),
    /// Tokens the running turn used on `model` (`None`: the session's own), sent as the agent
    /// reports them, before the turn's `TurnComplete`. A turn may send several: one per model
    /// it used, or one per request. `cost`: what they cost at API prices, as the agent said or
    /// as priced per request (`trek_core::pricing`); `None` when no price is known here.
    Usage {
        model: Option<String>,
        tokens: TokenUsage,
        cost: Option<UsageCost>,
    },
    /// What the running turn has used so far, all of it, in dollars at API prices, and the tokens
    /// with no price known here. Only a bot's session says, where its agent does: a bot is held
    /// to a day's limit while it works, not once it's done. [`AgentEvent::Usage`] takes its place.
    Spending {
        usd: f64,
        unpriced: u64,
    },
    /// How the session is billed, once the agent has said which login it uses.
    Billing(Billing),
    /// A sub-agent (keyed by the tool call that launched it) started, moved on, or finished.
    Task {
        id: String,
        description: Option<String>,
        activity: Option<String>,
        tool_uses: Option<u64>,
        done: Option<bool>,
    },
    /// A sub-agent of the agent's own that had finished works again, under call `id`: a message
    /// sent to it woke it (Claude's `SendMessage`), or it took one queued for it under the call
    /// that first launched it (`id` is then that call). `of`: the call it last worked under, when
    /// the agent's session saw it (a session resumed since starts with none). Sent after the
    /// `Task` for `id`, which says what it was sent to do. From then on its steps, progress and
    /// end come keyed by `id`.
    TaskResumed {
        id: String,
        of: Option<String>,
    },
    /// A tool call a sub-agent made (keyed by the call that launched the sub-agent), for its
    /// row's live activity.
    TaskStep {
        task: String,
        title: String,
        detail: String,
    },
    /// One more piece of what a sub-agent of the agent's own has done (keyed by the call that
    /// launched it), for its transcript: what it was told, what it said, a call it made and what
    /// that gave back.
    TaskLog {
        task: String,
        entry: TaskEntry,
    },
    /// The work the agent has running in the background now, all of it: it replaces the last
    /// set. A turn can end with some still running.
    Background(Vec<BackgroundTask>),
    /// What changed of the list of steps the agent works through. Its rows say the same in the
    /// transcript, as it's sent; this is the list as it stands.
    Steps(trek_core::steps::Change),
    /// The session goes on in a new process, and what the last one had running in the background
    /// ended with it.
    BackgroundGone,
    /// The end of background task `id`'s output, as it stands (the answer to `Command::ReadTask`).
    TaskOutput {
        id: String,
        output: String,
    },
    /// The slash commands the agent offers in this session (replaces any earlier list).
    Commands(Vec<SlashCommand>),
    /// The effort levels the session's `model` offers (they can change with the model: OpenCode
    /// 2's do), and the one it's on. Sent as the session starts and after a model switch.
    Efforts {
        model: String,
        efforts: Vec<Effort>,
        effort: Option<Effort>,
    },
    /// The agent has taken in a message sent while its turn ran: its text as the agent has it
    /// (Trek's may be inside: a recap or notes can go around it). Claude Code and Codex say so,
    /// and Trek's own loop knows; an ACP agent only answers it.
    Read(String),
    /// A message, in the words Trek sent, waits in the turn that runs, said once of each: `Read`
    /// says when it's read. One Trek had sent to begin a turn can, when the agent began one by
    /// itself at that moment. Trek keeps it until it's `Kept`. Claude Code says so.
    Waits(String),
    /// A message that waited is in the agent's session for good. It comes a while after `Read`, in
    /// the same order, and from then on Trek doesn't send the message again after a failure. Said
    /// too of the message a turn had begun with that failed before the agent did anything, once it
    /// has gone on to one behind it. Claude Code says so.
    Kept(String),
    /// Ask the workspace whether this session may continue after a background command.
    BackgroundWake(i64),
    /// The agent has begun a turn, for a message or by itself: a sub-agent of its own wrote or
    /// reported back, a background command ended, a prompt it had scheduled came due. Its first
    /// output may be a while; what's sent to it from now on goes into this turn. Claude Code says
    /// so, and Codex's session of the turns it starts for it (`codex::Session::wake`); one that
    /// another agent begins by itself is known by its first output.
    TurnBegan,
    /// Something the user should know that isn't an error (the transcript shows it as a note).
    Notice(Said),
    /// The latest point the session can be taken back to, for `SessionConfig::resume_at`: the
    /// last message's id (Claude Code) or the last finished turn's (Codex).
    Mark(String),
    /// The agent stopped at a usage limit (5-hour, weekly, a model's, or a provider's rate limit).
    /// `resets_at`: unix ms, when the agent said or it could be worked out. The turn then ends
    /// with an error saying the same.
    LimitReached {
        message: String,
        resets_at: Option<i64>,
        scope: LimitScope,
    },
    /// How much of one of the plan's usage windows is used (0–100) and when it resets (unix ms),
    /// as the agent reports it while it works. Not a limit reached: the turn goes on.
    LimitUsed {
        scope: LimitScope,
        percent: f32,
        resets_at: Option<i64>,
    },
    /// Something went wrong. It ends no turn by itself (an unreadable image, a refused model
    /// change): a turn that fails says so as it completes, or its session ends.
    Error(Said),
    Exited,
}

impl AgentEvent {
    /// The agent at work: it has what its turn was sent to begin it.
    pub fn at_work(&self) -> bool {
        matches!(
            self,
            AgentEvent::TextDelta(_)
                | AgentEvent::TextDone(_)
                | AgentEvent::ReasoningDelta(_)
                | AgentEvent::ToolStarted { .. }
                | AgentEvent::ToolFinished { .. }
                | AgentEvent::PermissionRequest { .. }
                | AgentEvent::Task { .. }
        )
    }
}

pub struct SessionHandle {
    pub commands: async_channel::Sender<Command>,
    pub events: async_channel::Receiver<AgentEvent>,
    /// What the session's agent processes write to stderr (the IDE's Output panel shows it).
    pub log: SessionLog,
    /// Whether the session can be ended while idle and opened again later with its whole
    /// conversation (`Reopens`).
    pub reopens: Reopens,
}

/// Whether a session can be shut down between turns and started again later on the id it
/// reported (`AgentEvent::Started`, then `SessionConfig::resume`), the agent picking up its
/// conversation exactly where it was: what lets Trek give an idle thread's agent process its
/// memory back (`trek_app::idle_sessions`). Known as the session starts, or once the agent says
/// (an ACP agent, in its `initialize` answer).
///
/// - Claude Code (`--resume`), Codex (`thread/resume`) and the scripted mock: yes, always.
/// - An ACP agent (OpenCode, Droid, Gemini, Devin and the registry's): only one that offers
///   `session/load`. One that doesn't would come back to a new, empty session (a recap at best),
///   so it's kept alive.
/// - Direct: until its first message (`direct::session` says). It runs inside Trek, so there is
///   no process to end, and it keeps no session of its own to resume: a new one would start from
///   a recap, which is all that one nobody has written to yet has either.
#[derive(Clone, Default, Debug)]
pub struct Reopens(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Reopens {
    pub fn new(reopens: bool) -> Self {
        Self(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
            reopens,
        )))
    }

    pub fn get(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(crate) fn set(&self, reopens: bool) {
        self.0.store(reopens, std::sync::atomic::Ordering::Relaxed);
    }

    /// What's known of `agent` before its session has said anything (`Reopens`).
    pub fn of(agent: &AgentId) -> bool {
        match agent {
            AgentId::ClaudeCode | AgentId::Codex => true,
            AgentId::Direct(_) => true,
            // Settled by the agent's `initialize` answer (`acp::run`).
            AgentId::Acp(_) | AgentId::OpenCode | AgentId::Droid => false,
        }
    }
}

/// Whether a message sent to `agent` while it's in a turn always reaches it: Claude Code reads it
/// from its stdin at the next step (or as a turn of its own), Codex steers the turn with it (or
/// starts the next one with it), and Trek's own loop gives it to the model after the tools it's
/// running. Over the Agent Client Protocol it's a second `session/prompt` while one is open, which
/// each agent may join to the turn, queue or turn down: turned down, it's lost. The user, who sees
/// that happen, may still steer one; another agent's message waits for the turn's end.
pub fn takes_messages_mid_turn(agent: &AgentId) -> bool {
    match agent {
        AgentId::ClaudeCode | AgentId::Codex | AgentId::Direct(_) => true,
        AgentId::Acp(_) | AgentId::OpenCode | AgentId::Droid => false,
    }
}

/// Whether `agent` says of each message it was sent into a turn that it waits there
/// (`AgentEvent::Waits`): of one it has said nothing of, that it never had it. (The mock stands in
/// for it.)
pub fn says_what_waits(agent: &AgentId) -> bool {
    match agent {
        AgentId::ClaudeCode => true,
        AgentId::Direct(p) => trek_core::catalog::is_mock(p),
        _ => false,
    }
}

/// How long a message the user sends mid-turn waits behind the step the agent is on before that
/// step makes way for it (`Command::MakeWay`). Most steps end by themselves sooner, and moving
/// one that was about to end only makes the agent look its answer up.
pub const STEER_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

pub use trek_core::store::STOPPED_TO_READ;

/// The last lines a session's agent processes wrote to stderr, oldest first.
#[derive(Clone, Default, Debug)]
pub struct SessionLog(std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>>);

/// Lines a `SessionLog` keeps.
const SESSION_LOG_LINES: usize = 2000;

impl SessionLog {
    pub fn lines(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    pub fn len(&self) -> usize {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn push(&self, line: String) {
        let mut l = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        l.push_back(line);
        while l.len() > SESSION_LOG_LINES {
            l.pop_front();
        }
    }
}

tokio::task_local! {
    /// The log of the session whose task is running: the processes it starts write there.
    static SESSION_LOG: SessionLog;
    /// Whether the session whose task is running can be reopened (`Reopens`), for an agent that
    /// says so only once it's up.
    static SESSION_REOPENS: Reopens;
    /// The account the running task's agent processes sign in with (`on_account`).
    static ACCOUNT_HOME: Option<trek_core::accounts::AccountHome>;
}

/// Run `work` on `account`: the agent processes it starts look in that account's config folder
/// for their login and sessions. `None`, or outside this, they run as ever, on the user's normal
/// login with no variable set.
pub async fn on_account<F: std::future::Future>(
    account: Option<&trek_core::accounts::Account>,
    work: F,
) -> F::Output {
    ACCOUNT_HOME
        .scope(account.and_then(|a| a.open()), work)
        .await
}

/// The running session can (or can't) be ended while idle and opened again (`Reopens`).
pub(crate) fn session_reopens(reopens: bool) {
    let _ = SESSION_REOPENS.try_with(|r| r.set(reopens));
}

/// Point a process about to start at the account of the task starting it, if it runs on one.
pub(crate) fn sign_in_as_account(command: &mut tokio::process::Command) {
    let _ = ACCOUNT_HOME.try_with(|home| {
        if let Some(home) = home {
            command.env(home.var, &home.dir);
        }
    });
}

/// The config folder the running task's agent processes are pointed at with `var`, when they run
/// on an account (`on_account`).
pub(crate) fn account_dir(var: &str) -> Option<PathBuf> {
    ACCOUNT_HOME
        .try_with(|home| {
            home.as_ref()
                .filter(|h| h.var == var)
                .map(|h| h.dir.clone())
        })
        .ok()
        .flatten()
}

/// Whether the running task's agent processes run on an account (`on_account`).
pub(crate) fn on_an_account() -> bool {
    ACCOUNT_HOME.try_with(Option::is_some).unwrap_or(false)
}

/// Delete `account`'s folder, and the login in it. The agent's own logout isn't run: nothing here
/// can prove it leaves the user's normal login alone, and a stray Keychain entry (Claude Code keeps
/// one, under a name made from the folder) costs far less than signing the wrong account out. What
/// to do is settled here, and done when the future is run.
pub fn remove_account_login(
    account: trek_core::accounts::Account,
) -> impl std::future::Future<Output = ()> + Send + 'static {
    let dir = account.dir();
    async move {
        if let Some(dir) = dir
            && let Err(e) = trek_core::accounts::remove_folder(&dir)
        {
            tracing::warn!("account folder of {}: {e}", account.id);
        }
    }
}

/// Whether `agent` can resume its session partway (`SessionConfig::resume_at`) and fork it, so a
/// rewind leaves the agent knowing exactly what the transcript keeps. Others start a new session
/// with a recap. (The mock's `mock-recap` model plays an agent that can't.)
pub fn resumes_partway(agent: &AgentId, model: Option<&str>) -> bool {
    match agent {
        AgentId::ClaudeCode | AgentId::Codex => true,
        AgentId::Direct(p) if trek_core::catalog::is_mock(p) => model != Some(mock::RECAP_MODEL),
        _ => false,
    }
}

/// Where session `session` of `agent` stands now (`ResumePoint::after` for a message sent next),
/// read from the agent's own files: for threads whose point Trek doesn't know yet (imported, or
/// kept by an older Trek). Reads the session from the start: run it off the main thread.
pub fn session_tail(agent: &AgentId, session: &str) -> Option<String> {
    match agent {
        AgentId::ClaudeCode => trek_core::import::claude::last_message(session),
        AgentId::Codex => trek_core::import::codex::last_turn(session),
        AgentId::Direct(p) if trek_core::catalog::is_mock(p) => mock::last_mark(session),
        _ => None,
    }
}

/// The first message of a session that starts afresh in a conversation already under way.
pub(crate) fn recap_prompt(recap: &str, text: &str) -> String {
    format!(
        "This conversation began in an earlier session that you can't see. Here is a short orientation to it, so you can carry on where it left off (where it names a transcript, the exact earlier content is there):\n\n<recap>\n{recap}\n</recap>\n\n{text}"
    )
}

/// `commands`, with `recap` put in front of the first message.
pub(crate) fn recap_first(
    commands: async_channel::Receiver<Command>,
    recap: String,
) -> async_channel::Receiver<Command> {
    first_prompt(commands, move |text| recap_prompt(&recap, text))
}

/// Whether `agent` takes the project notes (`SessionConfig::instructions`) in its system prompt,
/// every session (Claude Code; Direct providers and the mock put them in the system prompt from
/// the config). Others get them in a message.
pub fn notes_in_system_prompt(agent: &AgentId) -> bool {
    matches!(agent, AgentId::ClaudeCode | AgentId::Direct(_))
}

/// A session's first message, with what Trek tells the agent about the project.
pub fn instructions_prompt(instructions: &str, text: &str) -> String {
    format!(
        "<trek-project-notes>\n{}\n</trek-project-notes>\n\n{text}",
        instructions.trim()
    )
}

/// Whether `name` is a server of Trek's that asks the user itself before it does what the
/// thread's level wants asked: sub-agents and threads (which run at the asker's own level) and
/// the browser (its own cards for passwords, submitting and downloads), and a bot's way to the
/// owner's messages, contacts, calendar, reminders and school (`trek_core::ground`: reading was
/// the owner's to give, and each change is on a card) and to their CV, profile and looking for
/// work (`trek_core::desk`, the same). Computer use, the
/// Simulator and the iPhone have no cards of their own, so their tools are asked about like any
/// other server's; Claude Code is answered the same way (`claude::trek_tool_allowed`).
pub(crate) fn asks_for_itself(name: &str) -> bool {
    name == trek_core::orchestrate::SERVER
        || name == trek_ipc::browser::SERVER
        || trek_core::ground::is_server(name)
        || trek_core::desk::is_server(name)
}

/// Trek's own MCP servers, by the name Trek gives each, and what each is for in
/// `tool_search_note`'s words.
const TREK_TOOLS: &[(&str, &str)] = &[
    ("trek-browser", "the browser"),
    (trek_core::ground::CALENDAR, "the user's calendar"),
    (COMPUTER_SERVER, "computer use"),
    (trek_core::ground::CONTACTS, "the user's contacts"),
    (trek_core::desk::CV, "the user's CV and drafts"),
    (trek_core::paper::SERVER, "Paper designs"),
    ("trek-phone", "the user's iPhone"),
    (trek_core::ground::REMINDERS, "the user's reminders"),
    (trek_core::ground::SCHOOL, "school deadlines"),
    (trek_core::desk::PROFILE, "the user's GitHub profile"),
    (trek_core::desk::JOBS, "looking for work"),
    ("trek-simulator", "the iOS Simulator"),
    (trek_core::media::VIDEO_SERVER, "watching video"),
    (trek_core::orchestrate::SERVER, "sub-agents and threads"),
    (trek_core::ground::MESSAGES, "texting someone for the user"),
];

/// No listed integration (`trek_core::mcp_catalog`) takes the name of one of Trek's own servers:
/// an agent would have two by that name, and the listed one would be a second way to the same
/// thing.
#[cfg(test)]
#[test]
fn no_listed_integration_is_named_as_trek_s_own_servers() {
    for (name, _) in TREK_TOOLS {
        assert_eq!(trek_core::mcp_catalog::by_id(name), None, "{name}");
    }
}

/// Trek's computer-use server, as sessions name it.
pub const COMPUTER_SERVER: &str = "trek-computer";

/// What an agent handed Trek's computer use is told beside its tools: another agent app may
/// have left a `computer-use` skill of its own in the user's folders (Orca's, in
/// `~/.agents/skills`, sends every agent to its CLI), and an agent that reads it would work
/// through that app instead of the window Trek shows the user. The server's own instructions
/// say the same (`trek-mcp`'s `computer.rs`) for agents that pass those on.
pub const COMPUTER_USE_NOTE: &str = "For apps on this computer use Trek's trek-computer tools, not another app's computer-use skill or CLI.";

/// Whether `servers` hand over Trek's computer use.
pub fn has_computer_use(servers: &[McpServer]) -> bool {
    servers.iter().any(|s| s.name == COMPUTER_SERVER)
}

/// What Claude Code keeps free below its auto-compact window: room for the answer (20,000) and
/// a buffer (13,000), as 2.1.335 has them. A window of 400,000 compacts at 367,000.
pub const CLAUDE_COMPACT_RESERVE: u64 = 33_000;

/// Whether `model` of Direct provider `provider` is one of Anthropic's Claude models, by any
/// route (Anthropic's API, or a gateway that names it `anthropic/claude-…`).
pub fn is_claude_model(provider: &str, model: &str) -> bool {
    provider == "anthropic" || model.to_ascii_lowercase().contains("claude")
}

/// The window a Direct session counts for `model`: its own (`window`), or for a Claude model
/// `compact_at` when that's smaller, as Claude Code counts its auto-compact window.
pub fn claude_window(provider: &str, model: &str, window: u64, compact_at: Option<u64>) -> u64 {
    match compact_at {
        Some(at) if is_claude_model(provider, model) => window.min(at),
        _ => window,
    }
}

/// Whether `agent` keeps MCP tools out of the model's sight until it runs a tool search: Codex
/// sends neither their names nor the servers' instructions (docs/PROMPT_BUDGET.md), so it's told
/// Trek's are there (`tool_search_note`).
pub fn defers_mcp_tools(agent: &AgentId) -> bool {
    matches!(agent, AgentId::Codex)
}

/// One line saying which of Trek's tools `servers` hand over and that a tool search reaches
/// them; `None` when they hand over none of Trek's.
pub fn tool_search_note(servers: &[McpServer]) -> Option<String> {
    let found: Vec<&str> = TREK_TOOLS
        .iter()
        .filter(|(name, _)| servers.iter().any(|s| s.name == *name))
        .map(|(_, what)| *what)
        .collect();
    (!found.is_empty()).then(|| {
        let line = format!(
            "Trek's tools ({}) are MCP servers you reach with a tool search: look there before saying you can't.",
            found.join(", ")
        );
        if has_computer_use(servers) {
            format!("{line} {COMPUTER_USE_NOTE}")
        } else {
            line
        }
    })
}

/// The notes `agent` gets with its first message: `notes`, and for an agent that hides MCP tools
/// until it searches, the line saying Trek's are there. One handed Trek's computer use is told
/// to use it (`COMPUTER_USE_NOTE`), in that line or by itself.
pub fn message_notes(agent: &AgentId, notes: &str, servers: &[McpServer]) -> String {
    let line = if defers_mcp_tools(agent) {
        tool_search_note(servers)
    } else {
        has_computer_use(servers).then(|| COMPUTER_USE_NOTE.to_string())
    };
    match line {
        Some(line) => format!("{}\n\n{line}", notes.trim()),
        None => notes.to_string(),
    }
}

/// `commands`, with the first message rewritten by `f`.
fn first_prompt(
    commands: async_channel::Receiver<Command>,
    f: impl FnOnce(&str) -> String + Send + 'static,
) -> async_channel::Receiver<Command> {
    let (tx, rx) = async_channel::unbounded();
    trek_core::runtime().spawn(async move {
        let mut f = Some(f);
        while let Ok(mut cmd) = commands.recv().await {
            if let Command::Prompt { text, .. } = &mut cmd {
                // A command for the agent itself isn't a message to wrap: it would stop being
                // the command, and the recap is for the first real message anyway.
                if text.trim() != "/compact" {
                    if let Some(f) = f.take() {
                        *text = f(text);
                    }
                }
            }
            if tx.send(cmd).await.is_err() {
                break;
            }
        }
    });
    rx
}

/// Start a session for `config.agent`.
pub fn start(config: SessionConfig) -> SessionHandle {
    start_on(config, None)
}

/// `start`, on `account` when one is given (`None`: the user's normal login).
pub fn start_on(
    mut config: SessionConfig,
    account: Option<trek_core::accounts::Account>,
) -> SessionHandle {
    let (cmd_tx, cmd_rx) = async_channel::unbounded();
    let (ev_tx, ev_rx) = async_channel::unbounded();
    let events = ev_tx.clone();
    // A new session gets the recap with its first message; one that resumes has it as a fallback.
    let cmd_rx = match (&config.recap, &config.resume) {
        (Some(recap), None) => recap_first(cmd_rx, recap.clone()),
        _ => cmd_rx,
    };
    // The project notes go with the first message, unless the agent has them in its system
    // prompt. A session that resumes gets only notes its thread wasn't told (Trek leaves out
    // the rest).
    let cmd_rx = match &config.instructions {
        Some(notes) if !notes_in_system_prompt(&config.agent) => {
            let notes = message_notes(&config.agent, notes, &config.mcp_servers);
            first_prompt(cmd_rx, move |text| instructions_prompt(&notes, text))
        }
        _ => cmd_rx,
    };
    let log = SessionLog::default();
    let reopens = Reopens::new(Reopens::of(&config.agent));
    supervise(
        SESSION_LOG.scope(
            log.clone(),
            SESSION_REOPENS.scope(reopens.clone(), async move {
                on_account(account.as_ref(), async move {
                    // The servers' tokens, here rather than by whoever pressed Send: the Keychain
                    // can take seconds, and the window would wait for it.
                    if config.mcp_servers.iter().any(|s| !s.kept.is_empty()) {
                        let servers = std::mem::take(&mut config.mcp_servers);
                        config.mcp_servers = tokio::task::spawn_blocking(move || {
                            servers.into_iter().map(McpServer::filled).collect()
                        })
                        .await?;
                    }
                    match &config.agent {
                        AgentId::ClaudeCode => claude::run(config, cmd_rx, events).await,
                        AgentId::Codex => codex::run(config, cmd_rx, events).await,
                        AgentId::Direct(p) if trek_core::catalog::is_mock(p) => {
                            mock::run(config, cmd_rx, events).await
                        }
                        AgentId::Direct(_) => direct::run(config, cmd_rx, events).await,
                        AgentId::Acp(_) | AgentId::OpenCode | AgentId::Droid => {
                            acp::run(config, cmd_rx, events).await
                        }
                    }
                })
                .await
            }),
        ),
        ev_tx,
    );
    SessionHandle {
        commands: cmd_tx,
        events: ev_rx,
        log,
        reopens,
    }
}

/// Run a session, then report how it ended: its error, if any, and `Exited`. A session that
/// panics ends the same way, so its thread stops working instead of waiting on it forever.
fn supervise(
    session: impl Future<Output = anyhow::Result<()>> + Send + 'static,
    events: async_channel::Sender<AgentEvent>,
) {
    trek_core::runtime().spawn(async move {
        let result = tokio::spawn(session).await.unwrap_or_else(|e| {
            Err(anyhow::anyhow!(said!(
                "error-session-crashed",
                why = e.to_string()
            )))
        });
        if let Err(e) = result {
            let _ = events.send(AgentEvent::Error(error_said(&e))).await;
        }
        let _ = events.send(AgentEvent::Exited).await;
    });
}

/// Count `+`/`-` lines in a unified diff.
pub fn diff_stat(diff: &str) -> (i64, i64) {
    let mut add = 0;
    let mut del = 0;
    for line in diff.lines() {
        if line.starts_with("+++") || line.starts_with("---") {
            continue;
        }
        if line.starts_with('+') {
            add += 1;
        } else if line.starts_with('-') {
            del += 1;
        }
    }
    (add, del)
}

/// Where a step of an agent's running plan (to-do list) stands.
pub(crate) use trek_core::steps::State as Step;

/// An agent's whole list, sent again: what its row says for the transcript, said as data.
pub(crate) fn plan_event(steps: &[(String, Step)]) -> AgentEvent {
    let steps = steps.iter().map(|(text, state)| trek_core::steps::Said {
        id: None,
        text: text.clone(),
        state: *state,
    });
    AgentEvent::Steps(trek_core::steps::Change::All(steps.collect()))
}

/// A plan update as a tool row: `(detail, output)`. The detail names the step in progress; the
/// output is the whole checklist, a line a step.
pub(crate) fn plan_row(steps: &[(String, Step)]) -> (String, String) {
    let done = steps.iter().filter(|(_, s)| *s == Step::Done).count();
    let detail = match steps.iter().find(|(_, s)| *s == Step::Active) {
        Some((text, _)) => text.clone(),
        None if done == steps.len() => format!("All {} steps done", steps.len()),
        None => format!("{done} of {} steps done", steps.len()),
    };
    let output = steps
        .iter()
        .map(|(text, s)| {
            let mark = match s {
                Step::Done => "✓",
                Step::Active => "→",
                Step::Pending => "○",
            };
            let text: Vec<&str> = (text.lines().map(str::trim))
                .filter(|l| !l.is_empty())
                .collect();
            format!("{mark} {}", text.join(" "))
        })
        .collect::<Vec<_>>()
        .join("\n");
    (clip(&detail, 200), output)
}

/// Said when an agent can't reopen a saved conversation and starts over.
pub(crate) fn lost_session(agent: &str) -> AgentEvent {
    AgentEvent::Notice(said!("notice-lost-session", agent = agent))
}

/// A plan's title for its row: its first non-empty line, without the Markdown heading marks.
pub(crate) fn plan_title(plan: &str) -> String {
    clip(
        plan.lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or_default()
            .trim_start_matches('#')
            .trim(),
        200,
    )
}

/// The longest line of an agent's protocol stream that's read: far more than any message a
/// CLI sends (a tool's whole output in one JSON line runs to a few megabytes).
const MAX_LINE: usize = 64 << 20;

/// An agent's protocol stream, a line at a time. Unlike `tokio::io::Lines`, a line has a longest
/// length (`MAX_LINE`): one that never ends, or runs to gigabytes, is skipped rather than read
/// into memory until there's none left. And a line that isn't UTF-8 is read as well as it can
/// be, where `Lines` ends the stream (and so the session) with an error.
pub(crate) struct ProtocolLines<R> {
    reader: R,
    line: Vec<u8>,
    /// The line being read is over the limit: the rest of it is passed over.
    skipping: bool,
}

impl<R: tokio::io::AsyncBufRead + Unpin> ProtocolLines<R> {
    pub(crate) fn new(reader: R) -> Self {
        ProtocolLines {
            reader,
            line: Vec::new(),
            skipping: false,
        }
    }

    /// The next line, without its line ending; `None` at the end of the stream. What's read of a
    /// line stays read if this is dropped partway (it's used in `select!`).
    pub(crate) async fn next_line(&mut self) -> std::io::Result<Option<String>> {
        use tokio::io::AsyncBufReadExt as _;
        loop {
            let chunk = self.reader.fill_buf().await?;
            if chunk.is_empty() {
                let rest = std::mem::take(&mut self.line);
                return Ok((!rest.is_empty() && !std::mem::take(&mut self.skipping))
                    .then(|| String::from_utf8_lossy(&rest).into_owned()));
            }
            let end = chunk.iter().position(|b| *b == b'\n');
            let taken = end.map_or(chunk.len(), |e| e + 1);
            if !self.skipping {
                if self.line.len() + taken > MAX_LINE {
                    tracing::warn!("a protocol line over {} MB was skipped", MAX_LINE >> 20);
                    self.skipping = true;
                    self.line = Vec::new();
                } else {
                    self.line
                        .extend_from_slice(&chunk[..end.unwrap_or(chunk.len())]);
                }
            }
            self.reader.consume(taken);
            if end.is_some() {
                if std::mem::take(&mut self.skipping) {
                    continue;
                }
                let mut line = std::mem::take(&mut self.line);
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
            }
        }
    }
}

/// A child and everything it starts, in a process group of its own (on Windows, a job object).
pub(crate) struct GroupChild {
    child: Option<tokio::process::Child>,
    group: i32,
    /// The job holding the child and all it starts; closing it ends them all.
    #[cfg(windows)]
    job: Option<job::Job>,
}

/// Start `command` in a process group of its own, tracked by `trek_core::procs` until it's ended.
#[cfg(unix)]
pub(crate) fn spawn_group(command: &mut tokio::process::Command) -> std::io::Result<GroupChild> {
    command.process_group(0);
    let child = command.spawn()?;
    let group = child.id().unwrap_or_default() as i32;
    trek_core::procs::register(group);
    Ok(GroupChild {
        child: Some(child),
        group,
    })
}

/// Start `command` in a job object of its own, with no console window, tracked by
/// `trek_core::procs` (by the child's pid) until it's ended. The job ends everything in it when
/// its last handle closes, so a Trek that crashes or is killed takes its agents along.
///
/// This sets the command's creation flags, replacing any the caller set (tokio's `Command` has
/// no way to read them back to add to): callers set none.
#[cfg(windows)]
pub(crate) fn spawn_group(command: &mut tokio::process::Command) -> std::io::Result<GroupChild> {
    use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
    let job = job::Job::new()?;
    command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
    let child = command.spawn()?;
    // The child runs from here until it's in the job, a few microseconds: anything it starts in
    // that time (it would have to load and get going first) isn't in the job. Starting it
    // suspended would close that gap, but the handle of its first thread, needed to resume it, is
    // one std doesn't hand out. A child that's in a job already (Trek run under a CI runner or a
    // terminal that uses jobs) can be put in this one too: jobs nest since Windows 8.
    let assigned = child.raw_handle().map(|handle| job.assign(handle));
    let job = match assigned {
        Some(Ok(())) => Some(job),
        // Without the job, ending the group ends what can be found under the child by parent ids
        // (`trek_core::procs::end_tree`); what it starts outlives a Trek that crashes.
        Some(Err(e)) => {
            tracing::warn!(
                "couldn't put process {:?} in a job; it will be ended by its process tree instead: {e}",
                child.id()
            );
            None
        }
        // It has been reaped already: nothing to put in a job.
        None => None,
    };
    let group = child.id().unwrap_or_default() as i32;
    trek_core::procs::register(group);
    Ok(GroupChild {
        child: Some(child),
        group,
        job,
    })
}

/// A Windows job object that ends the processes in it when its last handle closes.
#[cfg(windows)]
mod job {
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle, RawHandle};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    pub(crate) struct Job(OwnedHandle);

    impl Job {
        /// A new, unnamed job whose handle no child inherits (a child holding it would keep the
        /// job, and itself, alive). Without JOB_OBJECT_LIMIT_BREAKAWAY_OK nothing in it can
        /// leave: what the child starts stays in.
        pub(crate) fn new() -> std::io::Result<Job> {
            // SAFETY: no security attributes and no name: both may be null.
            let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if h.is_null() {
                return Err(std::io::Error::last_os_error());
            }
            // SAFETY: `h` was just created, and is owned from here on.
            let job = Job(unsafe { OwnedHandle::from_raw_handle(h) });
            // SAFETY: all zeroes is a valid limit information (integers only): no limits.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = std::mem::size_of_val(&info) as u32;
            // SAFETY: `info` is the structure the class names, `size` long.
            if unsafe {
                SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    size,
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error());
            }
            Ok(job)
        }

        pub(crate) fn assign(&self, process: RawHandle) -> std::io::Result<()> {
            // SAFETY: both handles are open: the job is this one's, the process the caller's child's.
            match unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), process) } {
                0 => Err(std::io::Error::last_os_error()),
                _ => Ok(()),
            }
        }

        /// End every process in the job, the way KILL to a process group does.
        pub(crate) fn terminate(&self) {
            // SAFETY: a job handle this owns, with all access.
            unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
        }

        /// Close the job without ending what's in it: the kill-on-close limit is lifted first,
        /// so processes still running go on by themselves.
        pub(crate) fn release(self) {
            // SAFETY: all zeroes is a valid limit information (integers only): no limits.
            let info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            let size = std::mem::size_of_val(&info) as u32;
            // SAFETY: a job handle this owns; `info` is the structure the class names, `size`
            // long.
            unsafe {
                SetInformationJobObject(
                    self.0.as_raw_handle(),
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    size,
                )
            };
        }
    }
}

/// Run `command` in a group of its own, with `input` (if any) on its stdin, and collect its
/// output. The group, and whatever it started, is ended once the command exits or `limit` passes.
pub(crate) async fn output_group(
    command: &mut tokio::process::Command,
    input: Option<Vec<u8>>,
    limit: std::time::Duration,
) -> std::io::Result<std::process::Output> {
    use std::process::Stdio;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    command
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = spawn_group(command)?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        tokio::spawn(async move {
            let _ = stdin.write_all(&input).await;
        });
    }
    fn drain(
        pipe: Option<impl tokio::io::AsyncRead + Unpin + Send + 'static>,
    ) -> tokio::task::JoinHandle<Vec<u8>> {
        tokio::spawn(async move {
            let mut out = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut out).await;
            }
            out
        })
    }
    let (stdout, stderr) = (drain(child.stdout.take()), drain(child.stderr.take()));
    let status = tokio::time::timeout(limit, child.wait()).await;
    child.terminate().await;
    let status =
        status.map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "timed out"))??;
    // The group is gone, so the pipes are closed (or soon will be).
    let collect = |task: tokio::task::JoinHandle<Vec<u8>>| async move {
        tokio::time::timeout(std::time::Duration::from_secs(2), task)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default()
    };
    Ok(std::process::Output {
        status,
        stdout: collect(stdout).await,
        stderr: collect(stderr).await,
    })
}

impl GroupChild {
    /// End the child and everything it started: the gentle stop, up to 2 s for the child to
    /// exit, then the whole group (or job) is killed. For an agent that may have something to
    /// save (a session's transcript, its state); a probe that has its answer uses `kill_now`.
    ///
    /// On Windows the gentle stop is the end of the child's stdin, so it only works when the
    /// caller has dropped any stdin writer it took from the child (`child.stdin.take()`) first;
    /// otherwise the child doesn't hear it and the full 2 s pass before the kill.
    pub(crate) async fn terminate(&mut self) {
        let Some(child) = self.child.take() else {
            return;
        };
        #[cfg(unix)]
        finish_group(child, self.group).await;
        #[cfg(windows)]
        finish_group(child, self.group, self.job.take()).await;
    }

    /// Let the child and what it started go on by themselves: nothing is ended when this is
    /// dropped. For a command that has exited and may have left something running on purpose
    /// (a server it started in the background).
    pub(crate) fn release(mut self) {
        #[cfg(windows)]
        if let Some(job) = self.job.take() {
            job.release();
        }
        if self.child.take().is_some() {
            trek_core::procs::unregister(self.group);
        }
    }

    /// End the group at once, with no grace: KILL (the job's, on Windows), then reap. For a
    /// read-only probe that has what it came for, where the process has nothing to save and
    /// waiting for it to wind down only keeps the caller waiting.
    pub(crate) async fn kill_now(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        #[cfg(unix)]
        signal_group(self.group, libc::SIGKILL);
        // While the child is still held, so its id is still its own.
        #[cfg(windows)]
        end_job_or_tree(self.job.take().as_ref(), self.group);
        let _ = child.start_kill();
        let _ = tokio::time::timeout(REAP_AFTER_KILL, child.wait()).await;
        trek_core::procs::unregister(self.group);
    }
}

impl std::ops::Deref for GroupChild {
    type Target = tokio::process::Child;

    fn deref(&self) -> &Self::Target {
        self.child.as_ref().unwrap()
    }
}

impl std::ops::DerefMut for GroupChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.child.as_mut().unwrap()
    }
}

#[cfg(unix)]
fn signal_group(group: i32, signal: i32) {
    if group > 0 {
        // SAFETY: a negative pid asks kill(2) to signal that process group.
        unsafe { libc::kill(-group, signal) };
    }
}

#[cfg(unix)]
async fn finish_group(mut child: tokio::process::Child, group: i32) {
    signal_group(group, libc::SIGTERM);
    let waited = tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await;
    // The leader can exit while a descendant ignores TERM. KILL the group even when the
    // leader was already reaped, so nothing it started is left behind.
    signal_group(group, libc::SIGKILL);
    if waited.is_err() {
        let _ = child.start_kill();
        let _ = tokio::time::timeout(REAP_AFTER_KILL, child.wait()).await;
    }
    trek_core::procs::unregister(group);
}

/// Windows has no TERM. The gentle stop is the end of the child's stdin, which agents take as the
/// cue to exit, when it's still the group's to close: callers that write to the child take its
/// stdin, and the stop is theirs, by dropping it. A console CTRL_BREAK would be the nearest thing
/// to TERM, but it only reaches processes on the sender's console, and a child started with
/// CREATE_NO_WINDOW has one of its own (Trek, a GUI app, has none to share); attaching to the
/// child's console to send it would change the console of the whole of Trek while other
/// threads run. So past the grace period it's the job's KILL.
#[cfg(windows)]
fn soft_stop(child: &mut tokio::process::Child) {
    drop(child.stdin.take());
}

/// Kill everything in `group`: its job, or with none (the child couldn't be put in one), the
/// child and what can be found under it by parent ids. The caller still holds the child, so its
/// id is its own even once it has exited, and what it left running can be found.
#[cfg(windows)]
fn end_job_or_tree(job: Option<&job::Job>, group: i32) {
    match job {
        Some(job) => job.terminate(),
        None => {
            if !trek_core::procs::end_tree(group) {
                tracing::warn!("couldn't end all of process {group}'s tree");
            }
        }
    }
}

#[cfg(windows)]
async fn finish_group(mut child: tokio::process::Child, group: i32, job: Option<job::Job>) {
    soft_stop(&mut child);
    let waited = tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await;
    // As with KILL to a process group: end the whole job even when the child has exited, so
    // nothing it started is left behind.
    end_job_or_tree(job.as_ref(), group);
    if waited.is_err() {
        let _ = child.start_kill();
        let _ = tokio::time::timeout(REAP_AFTER_KILL, child.wait()).await;
    }
    trek_core::procs::unregister(group);
}

/// How long to wait for a KILLed leader to be reaped: one stuck in uninterruptible I/O can
/// outlive KILL for a while, and isn't waited on forever.
const REAP_AFTER_KILL: std::time::Duration = std::time::Duration::from_secs(5);

/// Wait up to `limit` for `child` to exit. True once it has, or can't be waited on (ECHILD).
fn reaped(child: &mut tokio::process::Child, limit: std::time::Duration) -> bool {
    let deadline = std::time::Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => return true,
            Ok(None) if std::time::Instant::now() >= deadline => return false,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
        }
    }
}

#[cfg(windows)]
impl Drop for GroupChild {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let (group, job) = (self.group, self.job.take());
        soft_stop(&mut child);
        // As on Unix, a thread rather than a runtime task. It holds the job: were the handle
        // closed here, the job would end its processes at once, with no grace.
        std::thread::spawn(move || {
            let exited = reaped(&mut child, std::time::Duration::from_secs(2));
            end_job_or_tree(job.as_ref(), group);
            if !exited {
                let _ = child.start_kill();
                reaped(&mut child, REAP_AFTER_KILL);
            }
            trek_core::procs::unregister(group);
        });
    }
}

#[cfg(unix)]
impl Drop for GroupChild {
    fn drop(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        let group = self.group;
        signal_group(group, libc::SIGTERM);
        // A runtime task can be cancelled as its runtime shuts down. A short-lived OS thread
        // makes dropped handles keep the same cleanup guarantee as explicit termination.
        std::thread::spawn(move || {
            let exited = reaped(&mut child, std::time::Duration::from_secs(2));
            signal_group(group, libc::SIGKILL);
            if !exited {
                let _ = child.start_kill();
                reaped(&mut child, REAP_AFTER_KILL);
            }
            trek_core::procs::unregister(group);
        });
    }
}

/// The last lines a child process wrote to stderr, for a readable error when it dies.
#[derive(Clone)]
pub(crate) struct StderrTail(std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>>);

impl StderrTail {
    pub(crate) fn capture(stderr: tokio::process::ChildStderr, tag: &'static str) -> Self {
        use tokio::io::AsyncBufReadExt as _;
        let tail = Self(Default::default());
        let lines = tail.0.clone();
        // The session that started the process keeps all it says, for the Output panel.
        let session = SESSION_LOG.try_with(SessionLog::clone).ok();
        tokio::spawn(async move {
            let mut reader = tokio::io::BufReader::new(stderr);
            let mut split = StderrLines::default();
            let keep = |l: String| {
                tracing::debug!("{tag} stderr: {l}");
                if let Some(s) = &session {
                    s.push(l.clone());
                }
                let mut t = lines
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                t.push_back(l);
                if t.len() > 20 {
                    t.pop_front();
                }
            };
            loop {
                let chunk = match reader.fill_buf().await {
                    Ok(c) if !c.is_empty() => c,
                    _ => break,
                };
                let n = chunk.len();
                split.push(chunk, keep);
                reader.consume(n);
            }
            if let Some(l) = split.finish() {
                keep(l);
            }
        });
        tail
    }

    /// The lines kept, oldest first.
    pub(crate) fn lines(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    /// "`name` exited: <last non-empty stderr line>".
    pub(crate) fn exited(&self, name: &str) -> anyhow::Error {
        let tail = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match tail.iter().rev().map(|l| l.trim()).find(|l| !l.is_empty()) {
            Some(l) => anyhow::anyhow!(said!("error-agent-exited", agent = name, why = l)),
            None => anyhow::anyhow!(said!("error-agent-exited-silently", agent = name)),
        }
    }
}

/// The most of one stderr line kept; the rest of it is read and dropped.
const STDERR_LINE: usize = 8 * 1024;

/// Stderr split into lines as a terminal shows them: a `\r` not before `\n` starts the line over
/// (progress output), and a line keeps at most `STDERR_LINE` bytes.
#[derive(Default)]
struct StderrLines {
    line: Vec<u8>,
    cr: bool,
}

impl StderrLines {
    fn push(&mut self, bytes: &[u8], mut line: impl FnMut(String)) {
        for &b in bytes {
            match b {
                b'\n' => {
                    self.cr = false;
                    line(String::from_utf8_lossy(&std::mem::take(&mut self.line)).into_owned());
                }
                b'\r' => self.cr = true,
                _ => {
                    if std::mem::take(&mut self.cr) {
                        self.line.clear();
                    }
                    if self.line.len() < STDERR_LINE {
                        self.line.push(b);
                    }
                }
            }
        }
    }

    /// The last line, when it didn't end in `\n`.
    fn finish(self) -> Option<String> {
        (!self.line.is_empty()).then(|| String::from_utf8_lossy(&self.line).into_owned())
    }
}

/// How much of a background task's or command's output Trek keeps while it runs: the end of it.
pub(crate) const OUTPUT_TAIL: usize = 8 * 1024;

/// `text` with `more` added, cut from the front to about `OUTPUT_TAIL` bytes (at a line break
/// when there's one near the cut).
pub(crate) fn keep_tail(text: &mut String, more: &str) {
    text.push_str(more);
    if text.len() <= OUTPUT_TAIL {
        return;
    }
    let mut cut = text.len() - OUTPUT_TAIL;
    while !text.is_char_boundary(cut) {
        cut += 1;
    }
    let cut = text[cut..]
        .find('\n')
        .map(|n| cut + n + 1)
        .filter(|c| *c - cut < 512)
        .unwrap_or(cut);
    text.drain(..cut);
}

pub(crate) fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

/// Lines added and removed going from `old` to `new`. Lines both share at the start and the end
/// are skipped; in between, a line counts as kept when the other side has it too (the lines of a
/// typical edit are distinct, so this matches a line diff without running one).
pub fn line_changes(old: &str, new: &str) -> (u32, u32) {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (old, new) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let mut left: HashMap<&str, usize> = HashMap::new();
    for l in old {
        *left.entry(l).or_default() += 1;
    }
    let mut kept = 0;
    for l in new {
        if let Some(n) = left.get_mut(l).filter(|n| **n > 0) {
            *n -= 1;
            kept += 1;
        }
    }
    ((new.len() - kept) as u32, (old.len() - kept) as u32)
}

/// Read a local image as `(media_type, base64 data)`.
pub(crate) fn load_image(path: &std::path::Path) -> anyhow::Result<(&'static str, String)> {
    use base64::Engine as _;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let media_type = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        other => anyhow::bail!(said!(
            "error-image-type",
            type = other,
            path = path.display().to_string()
        )),
    };
    let bytes = std::fs::read(path).map_err(|e| {
        anyhow::anyhow!(said!(
            "error-image-unread",
            path = path.display().to_string(),
            why = e.to_string()
        ))
    })?;
    Ok((
        media_type,
        base64::engine::general_purpose::STANDARD.encode(bytes),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names `trek_core::procs` keeps out of what Trek starts are `trek_ipc`'s (the crates
    /// don't share them), and an agent's command loses any set on it, in any case.
    #[test]
    fn an_agents_command_never_carries_treks_channel() {
        assert_eq!(
            trek_core::procs::CHANNEL_ENV,
            [
                trek_ipc::ENV_SOCKET,
                trek_ipc::ENV_TOKEN,
                trek_ipc::ENV_SESSION
            ]
        );
        let mut cmd = trek_core::procs::async_command("x");
        cmd.env(trek_ipc::ENV_TOKEN, "t")
            .env("trek_ipc_session", "s")
            .env("KEEP", "yes");
        strip_channel_env(&mut cmd);
        let set: Vec<String> = cmd
            .as_std()
            .get_envs()
            .filter(|(_, value)| value.is_some())
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        assert_eq!(set, ["KEEP"]);
    }

    /// A server's tokens are named where the session is asked for, on the window's thread, and
    /// read as it starts, off it: one that isn't there isn't sent, and the user's own stands over
    /// one Trek put there by the same name.
    #[test]
    fn a_servers_tokens_are_put_in_as_the_session_starts() {
        use trek_core::settings::{McpEnvVar, McpServerConfig, secrets};
        trek_core::paths::isolate(std::env::temp_dir().join("trek-agents-kept"));
        secrets::set_mcp_env("kept-tokens", "TOKEN", "from-the-store").unwrap();
        let var = |name: &str, value: &str, secret| McpEnvVar {
            name: name.into(),
            value: value.into(),
            secret,
        };
        let config = McpServerConfig {
            env: vec![
                var("PLAIN", "said", false),
                var("TOKEN", "", true),
                var("GONE", "", true),
            ],
            ..McpServerConfig::stdio("kept-tokens", "server", vec![])
        };
        let (mut env, kept) = config.values();
        assert_eq!(env, [("PLAIN".to_string(), "said".to_string())]);
        env.push(("TOKEN".into(), "trek's".into()));
        let server = McpServer {
            kept,
            ..McpServer::stdio("kept-tokens", "server", vec![], env)
        };
        assert!(!format!("{server:?}").contains("from-the-store"));
        let filled = server.filled();
        assert!(filled.kept.is_empty());
        assert_eq!(
            filled.env(),
            [
                ("PLAIN".to_string(), "said".to_string()),
                ("TOKEN".to_string(), "from-the-store".to_string())
            ]
        );
    }

    #[test]
    fn a_missing_agent_is_told_the_install_line_trek_uses() {
        let said = not_installed("Claude Code", "claude-code");
        assert!(
            said.starts_with("Claude Code isn't installed. Install it in Settings"),
            "{said}"
        );
        assert!(
            said.contains(
                trek_core::catalog::install_hint("claude-code")
                    .unwrap()
                    .here()
            )
        );
        assert!(!said.contains("npm i -g @anthropic-ai"), "{said}");
        // One with no install line of its own just points at Settings.
        assert_eq!(
            not_installed("Mystery", "mystery"),
            "Mystery isn't installed. Install it in Settings › Agents & Subscriptions."
        );
    }

    fn env_of(command: &tokio::process::Command, var: &str) -> Option<std::ffi::OsString> {
        command
            .as_std()
            .get_envs()
            .find(|(k, _)| *k == std::ffi::OsStr::new(var))
            .and_then(|(_, v)| v.map(|v| v.to_os_string()))
    }

    /// A process started on an account finds its folder through the agent's own variable; one
    /// started on the normal login gets no variable at all, so nothing changes for it.
    #[tokio::test]
    async fn a_process_is_pointed_at_its_accounts_folder_and_no_other() {
        let command = || trek_core::procs::async_command("agent");
        let mut plain = command();
        sign_in_as_account(&mut plain);
        assert_eq!(env_of(&plain, "CODEX_HOME"), None);

        let mut none = command();
        ACCOUNT_HOME
            .scope(None, async { sign_in_as_account(&mut none) })
            .await;
        assert_eq!(env_of(&none, "CODEX_HOME"), None);

        let home = trek_core::accounts::AccountHome {
            var: "CODEX_HOME",
            dir: std::path::PathBuf::from("/accounts/work"),
        };
        let mut on = command();
        ACCOUNT_HOME
            .scope(Some(home), async { sign_in_as_account(&mut on) })
            .await;
        assert_eq!(
            env_of(&on, "CODEX_HOME").as_deref(),
            Some(std::ffi::OsStr::new("/accounts/work"))
        );
        assert_eq!(env_of(&on, "CLAUDE_CONFIG_DIR"), None);
    }

    /// A session that starts from a recap takes it with its first real message: `/compact` is a
    /// command to the agent, and wrapped it would stop being one.
    #[tokio::test]
    async fn the_recap_waits_for_a_message_rather_than_a_compact() {
        let (tx, rx) = async_channel::unbounded();
        let out = recap_first(rx, "RECAP".into());
        for text in ["/compact", "hello"] {
            tx.send(Command::Prompt {
                text: text.into(),
                images: vec![],
            })
            .await
            .unwrap();
        }
        let Ok(Command::Prompt { text, .. }) = out.recv().await else {
            panic!()
        };
        assert_eq!(text, "/compact");
        let Ok(Command::Prompt { text, .. }) = out.recv().await else {
            panic!()
        };
        assert!(text.contains("RECAP") && text.ends_with("hello"), "{text}");
    }

    #[tokio::test]
    async fn protocol_lines_are_read_whole_and_overlong_ones_skipped() {
        let lines =
            |text: &'static [u8]| ProtocolLines::new(tokio::io::BufReader::with_capacity(8, text));
        // Lines longer than the reader's buffer, either line ending, a last one without any.
        let mut l = lines(b"{\"a\":\"0123456789abcdef\"}\r\nsecond\n\nlast");
        let mut got = vec![];
        while let Some(line) = l.next_line().await.unwrap() {
            got.push(line);
        }
        assert_eq!(got, ["{\"a\":\"0123456789abcdef\"}", "second", "", "last"]);
        // Not UTF-8: read as well as it can be, and the stream goes on.
        let mut l = lines(b"caf\xff\nnext\n");
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some("caf\u{fffd}"));
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some("next"));
        assert_eq!(l.next_line().await.unwrap(), None);
        // A line over the limit is passed over, and the one after it read.
        let long = vec![b'x'; MAX_LINE + 10];
        let text: Vec<u8> = [b"first\n".as_slice(), &long, b"\nafter\n"].concat();
        let mut l = ProtocolLines::new(tokio::io::BufReader::new(std::io::Cursor::new(text)));
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some("first"));
        assert_eq!(l.next_line().await.unwrap().as_deref(), Some("after"));
        assert_eq!(l.next_line().await.unwrap(), None);
    }

    /// A shell that runs `unix` under `sh -c`, or `windows` under `cmd /c`.
    fn echo_to_stderr(unix: &str, windows: &str) -> tokio::process::Command {
        if cfg!(windows) {
            let mut c = tokio::process::Command::new("cmd.exe");
            c.args(["/d", "/c", windows]);
            c
        } else {
            let mut c = tokio::process::Command::new("sh");
            c.args(["-c", unix]);
            c
        }
    }

    #[tokio::test]
    async fn stderr_tail_keeps_draining_after_invalid_utf8() {
        use std::process::Stdio;
        let mut command = if cfg!(windows) {
            // cmd has no printf: `type` a file holding the same bytes.
            let file =
                std::env::temp_dir().join(format!("trek-stderr-bytes-{}.bin", std::process::id()));
            std::fs::write(&file, b"\xff\nvalid\n").unwrap();
            let mut c = tokio::process::Command::new("cmd.exe");
            c.args(["/d", "/c", "type"]).arg(file).arg("1>&2");
            c
        } else {
            let mut c = tokio::process::Command::new("sh");
            c.args(["-c", "printf '\\377\\nvalid\\n' >&2"]);
            c
        };
        let mut child = command.stderr(Stdio::piped()).spawn().unwrap();
        let tail = StderrTail::capture(child.stderr.take().unwrap(), "test");
        child.wait().await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert!(tail.exited("test").to_string().ends_with("valid"));
    }

    #[tokio::test]
    async fn a_sessions_processes_write_their_stderr_to_its_log() {
        use std::process::Stdio;
        let log = SessionLog::default();
        SESSION_LOG
            .scope(log.clone(), async {
                let mut child = echo_to_stderr(
                    "echo 'warning: slow' >&2; echo done >&2",
                    "(echo warning: slow)>&2 & (echo done)>&2",
                )
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
                let _tail = StderrTail::capture(child.stderr.take().unwrap(), "test");
                child.wait().await.unwrap();
            })
            .await;
        for _ in 0..100 {
            if log.len() == 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(log.lines(), ["warning: slow", "done"]);
        // Outside a session nothing is kept but the tail.
        let mut child = echo_to_stderr("echo stray >&2", "(echo stray)>&2")
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _tail = StderrTail::capture(child.stderr.take().unwrap(), "test");
        child.wait().await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert_eq!(log.len(), 2);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn ending_or_dropping_a_group_kills_its_grandchild() {
        use std::process::Stdio;
        use tokio::io::{AsyncBufReadExt as _, BufReader};
        async fn tree() -> (GroupChild, i32) {
            let mut command = tokio::process::Command::new("sh");
            command
                .args([
                    "-c",
                    "sh -c 'trap \"\" TERM; exec sleep 300' & echo $!; wait",
                ])
                .stdout(Stdio::piped());
            let mut child = spawn_group(&mut command).unwrap();
            let mut line = String::new();
            BufReader::new(child.stdout.take().unwrap())
                .read_line(&mut line)
                .await
                .unwrap();
            (child, line.trim().parse().unwrap())
        }
        async fn assert_gone(pid: i32) {
            let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(3);
            loop {
                // SAFETY: signal 0 only checks whether this test's child still exists.
                let gone = unsafe { libc::kill(pid, 0) } < 0
                    && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH);
                if gone || tokio::time::Instant::now() >= deadline {
                    assert!(gone, "grandchild {pid} survived its process group");
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
        }

        let (mut child, grandchild) = tree().await;
        child.terminate().await;
        assert_gone(grandchild).await;

        let (child, grandchild) = tree().await;
        drop(child);
        assert_gone(grandchild).await;
    }

    #[test]
    fn stderr_lines_are_capped_and_progress_starts_over() {
        let mut split = StderrLines::default();
        let mut got = vec![];
        let long = vec![b'x'; STDERR_LINE * 3];
        split.push(b"one\r\ntwo\n10%\r50%\r", |l| got.push(l));
        split.push(b"100%\n", |l| got.push(l));
        split.push(&long, |l| got.push(l));
        split.push(b"\nlast", |l| got.push(l));
        assert_eq!(&got[..3], ["one", "two", "100%"]);
        assert_eq!(got[3].len(), STDERR_LINE);
        assert_eq!(split.finish().as_deref(), Some("last"));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn groups_are_tracked_until_ended() {
        let sleeper = || {
            let mut command = tokio::process::Command::new("sleep");
            command.arg("30");
            spawn_group(&mut command).unwrap()
        };
        let mut child = sleeper();
        let group = child.group;
        assert!(trek_core::procs::live().contains(&group));
        child.terminate().await;
        assert!(!trek_core::procs::live().contains(&group));

        let child = sleeper();
        let group = child.group;
        drop(child);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while trek_core::procs::live().contains(&group) && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(
            !trek_core::procs::live().contains(&group),
            "a dropped group is untracked once reaped"
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_command_s_output_is_collected_and_a_slow_one_ended() {
        let mut cat = tokio::process::Command::new("cat");
        let out = output_group(
            &mut cat,
            Some(b"hi".to_vec()),
            std::time::Duration::from_secs(5),
        )
        .await
        .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, b"hi");
        let mut slow = tokio::process::Command::new("sh");
        slow.args(["-c", "sleep 30 & wait"]);
        let started = std::time::Instant::now();
        let err = output_group(&mut slow, None, std::time::Duration::from_millis(200))
            .await
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(3),
            "the group was ended, not waited out"
        );
    }

    /// A process held open from before it's ended, so its id can't be another's when it's checked.
    #[cfg(windows)]
    struct Held(std::os::windows::io::OwnedHandle);

    #[cfg(windows)]
    impl Held {
        fn open(pid: u32) -> Held {
            use std::os::windows::io::FromRawHandle as _;
            use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE};
            // SAFETY: plain call; the handle is checked before it's owned.
            let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            assert!(!h.is_null(), "process {pid} runs");
            Held(unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(h) })
        }

        fn exits_within(&self, limit: std::time::Duration) -> bool {
            use std::os::windows::io::AsRawHandle as _;
            use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
            use windows_sys::Win32::System::Threading::WaitForSingleObject;
            // SAFETY: a process handle with SYNCHRONIZE.
            let waited =
                unsafe { WaitForSingleObject(self.0.as_raw_handle(), limit.as_millis() as u32) };
            waited == WAIT_OBJECT_0
        }
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn ending_or_dropping_a_job_kills_its_grandchild() {
        use std::process::Stdio;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt as _, BufReader};
        // PowerShell starts a ping, says its pid, then runs `then`. The ping doesn't read stdin, so
        // closing it doesn't stop it: only the job's end does.
        async fn tree(then: &str) -> (GroupChild, Held) {
            let script = format!(
                "$i = New-Object Diagnostics.ProcessStartInfo 'ping.exe', '-n 300 127.0.0.1'; $i.UseShellExecute = $false; $i.RedirectStandardOutput = $true; \
                 $p = [Diagnostics.Process]::Start($i); [Console]::Out.WriteLine($p.Id); [Console]::Out.Flush(); {then}"
            );
            let mut command = tokio::process::Command::new("powershell.exe");
            command
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped());
            let mut child = spawn_group(&mut command).unwrap();
            let mut line = String::new();
            let mut stdout = BufReader::new(child.stdout.take().unwrap());
            tokio::time::timeout(Duration::from_secs(60), stdout.read_line(&mut line))
                .await
                .expect("PowerShell said the ping's pid")
                .unwrap();
            (child, Held::open(line.trim().parse().unwrap()))
        }

        let (mut child, grandchild) = tree("Start-Sleep 300").await;
        child.terminate().await;
        assert!(
            grandchild.exits_within(Duration::from_secs(10)),
            "the grandchild survived its job"
        );

        let (child, grandchild) = tree("Start-Sleep 300").await;
        drop(child);
        assert!(
            grandchild.exits_within(Duration::from_secs(10)),
            "the grandchild survived its dropped job"
        );

        // Its parent gone, the grandchild is still the job's: no parent id leads to it any more.
        let (mut child, grandchild) = tree("exit").await;
        assert!(
            tokio::time::timeout(Duration::from_secs(30), child.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        assert!(
            !grandchild.exits_within(Duration::from_millis(500)),
            "the ping runs on"
        );
        child.terminate().await;
        assert!(
            grandchild.exits_within(Duration::from_secs(10)),
            "the orphaned grandchild survived its job"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn groups_are_tracked_until_ended_on_windows() {
        let pinger = || {
            let mut command = tokio::process::Command::new("ping.exe");
            command
                .args(["-n", "30", "127.0.0.1"])
                .stdout(std::process::Stdio::null());
            spawn_group(&mut command).unwrap()
        };
        let mut child = pinger();
        let group = child.group;
        assert!(trek_core::procs::live().contains(&group));
        child.terminate().await;
        assert!(!trek_core::procs::live().contains(&group));

        let child = pinger();
        let group = child.group;
        drop(child);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        while trek_core::procs::live().contains(&group) && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        assert!(
            !trek_core::procs::live().contains(&group),
            "a dropped group is untracked once reaped"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_finished_child_is_gone_and_untracked() {
        let mut command = tokio::process::Command::new("cmd.exe");
        command.args(["/d", "/c", "exit 3"]);
        let mut child = spawn_group(&mut command).unwrap();
        let group = child.group;
        let status = tokio::time::timeout(std::time::Duration::from_secs(30), child.wait())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(status.code(), Some(3));
        let started = std::time::Instant::now();
        child.terminate().await;
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "nothing to wait for once it's exited"
        );
        assert!(!trek_core::procs::live().contains(&group));
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_command_s_output_is_collected_and_a_slow_one_ended_on_windows() {
        // System32's own sort, not one from Git or MSYS that may come first on PATH.
        let sort = std::path::Path::new(&std::env::var_os("SystemRoot").unwrap())
            .join(r"System32\sort.exe");
        let out = output_group(
            &mut tokio::process::Command::new(sort),
            Some(b"b\r\na\r\n".to_vec()),
            std::time::Duration::from_secs(30),
        )
        .await
        .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, b"a\r\nb\r\n");
        // cmd waits for the ping under it; both go when the time is up.
        let mut slow = tokio::process::Command::new("cmd.exe");
        slow.args(["/d", "/c", "ping -n 60 127.0.0.1 >nul"]);
        let started = std::time::Instant::now();
        let err = output_group(&mut slow, None, std::time::Duration::from_secs(1))
            .await
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "the group was ended, not waited out"
        );
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn a_group_with_no_job_is_ended_by_its_tree() {
        use std::process::Stdio;
        use std::time::Duration;
        use tokio::io::{AsyncBufReadExt as _, BufReader};
        // As `spawn_group` leaves a child it couldn't put in a job: tracked, with no job. PowerShell
        // starts a ping, says its pid, then runs `then`.
        async fn tree(then: &str) -> (GroupChild, Held) {
            use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
            let script = format!(
                "$i = New-Object Diagnostics.ProcessStartInfo 'ping.exe', '-n 300 127.0.0.1'; $i.UseShellExecute = $false; $i.RedirectStandardOutput = $true; \
                 $p = [Diagnostics.Process]::Start($i); [Console]::Out.WriteLine($p.Id); [Console]::Out.Flush(); {then}"
            );
            let mut command = tokio::process::Command::new("powershell.exe");
            command
                .args(["-NoProfile", "-NonInteractive", "-Command", &script])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .creation_flags(CREATE_NO_WINDOW);
            let mut child = command.spawn().unwrap();
            let group = child.id().unwrap() as i32;
            trek_core::procs::register(group);
            let mut line = String::new();
            let mut stdout = BufReader::new(child.stdout.take().unwrap());
            tokio::time::timeout(Duration::from_secs(60), stdout.read_line(&mut line))
                .await
                .expect("PowerShell said the ping's pid")
                .unwrap();
            (
                GroupChild {
                    child: Some(child),
                    group,
                    job: None,
                },
                Held::open(line.trim().parse().unwrap()),
            )
        }

        let (mut child, grandchild) = tree("Start-Sleep 300").await;
        child.terminate().await;
        assert!(
            grandchild.exits_within(Duration::from_secs(10)),
            "the grandchild survived its group"
        );

        let (child, grandchild) = tree("Start-Sleep 300").await;
        drop(child);
        assert!(
            grandchild.exits_within(Duration::from_secs(10)),
            "the grandchild survived its dropped group"
        );

        // Its parent gone, the grandchild is still found by its parent's id, which the group
        // holds on to.
        let (mut child, grandchild) = tree("exit").await;
        assert!(
            tokio::time::timeout(Duration::from_secs(30), child.wait())
                .await
                .unwrap()
                .unwrap()
                .success()
        );
        assert!(
            !grandchild.exits_within(Duration::from_millis(500)),
            "the ping runs on"
        );
        child.terminate().await;
        assert!(
            grandchild.exits_within(Duration::from_secs(10)),
            "the orphaned grandchild survived its group"
        );
    }

    /// A Trek that dies without cleaning up (killed: no destructors, no atexit) takes its agents
    /// along: the job's last handle closes with it. The test binary runs itself as that Trek: it
    /// starts a ping in a group, says the ping's pid, and waits to be killed.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_killed_trek_takes_its_jobs_along() {
        use tokio::io::{AsyncBufReadExt as _, BufReader};
        if std::env::var_os("TREK_TEST_KILLED_TREK").is_some() {
            let mut command = tokio::process::Command::new("ping.exe");
            command
                .args(["-n", "120", "127.0.0.1"])
                .stdout(std::process::Stdio::null());
            let child = spawn_group(&mut command).unwrap();
            println!("PING PID {}", child.id().unwrap());
            tokio::time::sleep(std::time::Duration::from_secs(100)).await;
            return;
        }
        let mut command = tokio::process::Command::new(std::env::current_exe().unwrap());
        command
            .args([
                "--exact",
                "tests::a_killed_trek_takes_its_jobs_along",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("TREK_TEST_KILLED_TREK", "1")
            .stdout(std::process::Stdio::piped());
        let mut trek = command.spawn().unwrap();
        let mut lines = BufReader::new(trek.stdout.take().unwrap()).lines();
        let pid: u32 = loop {
            let line = tokio::time::timeout(std::time::Duration::from_secs(60), lines.next_line())
                .await
                .unwrap()
                .unwrap()
                .expect("the stand-in Trek ended before saying the ping's pid");
            // After libtest's "test … ... " on the same line.
            if let Some((_, pid)) = line.split_once("PING PID ") {
                break pid.trim().parse().unwrap();
            }
        };
        let ping = Held::open(pid);
        assert!(
            !ping.exits_within(std::time::Duration::from_millis(500)),
            "the ping runs while its Trek does"
        );
        trek.start_kill().unwrap();
        let _ = trek.wait().await;
        let ended = ping.exits_within(std::time::Duration::from_secs(10));
        if !ended {
            let _ = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .output();
        }
        assert!(ended, "the agent outlived a Trek that was killed");
    }

    /// Trek run inside a job of its own (a CI runner's, a terminal's) still gets its agents into
    /// theirs, nested, and ending that ends the tree. The test binary re-runs itself as that Trek.
    #[cfg(windows)]
    #[tokio::test]
    async fn a_job_works_inside_the_job_trek_runs_in() {
        use windows_sys::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        if std::env::var_os("TREK_TEST_NESTED_JOB").is_some() {
            // SAFETY: plain calls. This stand-in Trek joins a job of its own first (not ended on
            // close; it's left open until the process exits).
            let outer = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            assert!(!outer.is_null());
            assert_ne!(
                unsafe { AssignProcessToJobObject(outer, GetCurrentProcess()) },
                0,
                "{}",
                std::io::Error::last_os_error()
            );
            let mut command = tokio::process::Command::new("ping.exe");
            command
                .args(["-n", "120", "127.0.0.1"])
                .stdout(std::process::Stdio::null());
            let mut child = spawn_group(&mut command).unwrap();
            assert!(
                child.job.is_some(),
                "the child is in a job of its own, inside Trek's"
            );
            let ping = Held::open(child.id().unwrap());
            assert!(!ping.exits_within(std::time::Duration::from_millis(300)));
            child.terminate().await;
            assert!(
                ping.exits_within(std::time::Duration::from_secs(10)),
                "the nested job didn't end the ping"
            );
            println!("NESTED JOB OK");
            return;
        }
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::a_job_works_inside_the_job_trek_runs_in",
                "--nocapture",
                "--test-threads=1",
            ])
            .env("TREK_TEST_NESTED_JOB", "1")
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success() && text.contains("NESTED JOB OK"),
            "{text}"
        );
    }

    #[test]
    fn a_command_s_output_keeps_its_end() {
        let mut out = String::new();
        keep_tail(&mut out, &"line\n".repeat(OUTPUT_TAIL));
        assert!(out.len() <= OUTPUT_TAIL && out.starts_with("line\n") && out.ends_with("line\n"));
        let mut wide = String::new();
        keep_tail(&mut wide, &"é".repeat(OUTPUT_TAIL));
        assert!(wide.len() <= OUTPUT_TAIL + 1 && wide.chars().all(|c| c == 'é'));
    }

    /// Every test in this binary is isolated before any runs: none may reach the user's data
    /// folder or Keychain, whichever runs first.
    #[ctor::ctor(unsafe)]
    fn isolate_process() {
        trek_core::paths::isolate(std::env::temp_dir().join("trek-agents-tests"));
    }

    #[test]
    fn diff_stat_ignores_headers() {
        let d = "--- a/x\n+++ b/x\n@@ -1 +1,2 @@\n-old\n+new\n+more\n";
        assert_eq!(diff_stat(d), (2, 1));
    }

    #[test]
    fn line_changes_count_what_an_edit_did() {
        assert_eq!(line_changes("a\nb\nc\n", "a\nB\nc\n"), (1, 1));
        assert_eq!(line_changes("", "one\ntwo\n"), (2, 0), "a new file");
        assert_eq!(
            line_changes("fn a() {\n}\n", "fn a() {\n    x();\n    y();\n}\n"),
            (2, 0)
        );
        assert_eq!(line_changes("x\ny\nz", ""), (0, 3));
        // Moved lines aren't changes; repeated ones are counted as often as they're added.
        assert_eq!(line_changes("1\n2\n3", "3\n1\n2"), (0, 0));
        assert_eq!(line_changes("}\n", "}\n}\n}\n"), (2, 0));
        assert_eq!(line_changes("same", "same"), (0, 0));
    }

    #[test]
    fn plan_title_is_the_first_line() {
        assert_eq!(
            plan_title("\n# Add `hello.txt`\n\n1. Write it"),
            "Add `hello.txt`"
        );
        assert_eq!(plan_title(""), "");
    }

    #[test]
    fn plan_row_names_the_active_step() {
        let steps = vec![
            ("Read code".to_string(), Step::Done),
            ("Fix bug".into(), Step::Active),
            ("Test".into(), Step::Pending),
        ];
        assert_eq!(
            plan_row(&steps),
            ("Fix bug".into(), "✓ Read code\n→ Fix bug\n○ Test".into())
        );
        let done = vec![("A".to_string(), Step::Done), ("B".into(), Step::Done)];
        assert_eq!(plan_row(&done).0, "All 2 steps done");
        let waiting = vec![("A".to_string(), Step::Done), ("B".into(), Step::Pending)];
        assert_eq!(plan_row(&waiting).0, "1 of 2 steps done");
        // A step an agent wrote over lines is one all the same.
        let long = vec![
            ("Read code:\n\n  the parser".to_string(), Step::Done),
            ("Test".into(), Step::Pending),
        ];
        let (_, list) = plan_row(&long);
        assert_eq!(list, "✓ Read code: the parser\n○ Test");
        let steps = trek_core::team::Steps::read(&list).unwrap();
        assert_eq!((steps.done, steps.all), (1, 2));
    }

    #[test]
    fn direct_sessions_take_the_project_notes_in_the_system_prompt_only() {
        assert!(notes_in_system_prompt(&AgentId::ClaudeCode));
        assert!(notes_in_system_prompt(&AgentId::Direct("openai".into())));
        assert!(notes_in_system_prompt(&AgentId::Direct("local".into())));
        assert!(!notes_in_system_prompt(&AgentId::Codex));
        assert!(!notes_in_system_prompt(&AgentId::OpenCode));
    }

    #[test]
    fn codex_is_told_trek_s_tools_are_behind_its_tool_search() {
        let server = |name: &str| McpServer::stdio(name, "trek-mcp", vec![], vec![]);
        let servers = vec![
            server("trek-browser"),
            server("my-own"),
            server(trek_core::orchestrate::SERVER),
        ];
        let line = tool_search_note(&servers).unwrap();
        assert_eq!(
            line,
            "Trek's tools (the browser, sub-agents and threads) are MCP servers you reach with a \
             tool search: look there before saying you can't."
        );
        // Only the servers handed over are named, and none of Trek's means no line.
        assert!(!line.contains("iPhone"));
        assert_eq!(tool_search_note(&[server("my-own")]), None);
        // Codex gets it after the notes; Claude Code and ACP agents see the tools without it.
        assert_eq!(
            message_notes(&AgentId::Codex, "Notes.\n", &servers),
            format!("Notes.\n\n{line}")
        );
        for agent in [AgentId::ClaudeCode, AgentId::OpenCode] {
            assert_eq!(message_notes(&agent, "Notes.", &servers), "Notes.");
        }
        assert_eq!(message_notes(&AgentId::Codex, "Notes.", &[]), "Notes.");
    }

    /// An agent handed Trek's computer use is told to use it rather than another app's skill
    /// or CLI: Codex in its tool-search line, the others that take notes in a message by itself.
    #[test]
    fn computer_use_is_named_as_the_way_to_use_apps() {
        let server = |name: &str| McpServer::stdio(name, "trek-mcp", vec![], vec![]);
        let with = vec![server("trek-browser"), server(COMPUTER_SERVER)];
        let without = vec![server("trek-browser")];
        assert!(COMPUTER_USE_NOTE.contains("not another app's computer-use skill or CLI"));
        let line = tool_search_note(&with).unwrap();
        assert!(
            line.starts_with("Trek's tools (the browser, computer use)")
                && line.ends_with(COMPUTER_USE_NOTE),
            "{line}"
        );
        assert!(!tool_search_note(&without).unwrap().contains("skill"));
        assert_eq!(
            message_notes(&AgentId::OpenCode, "Notes.", &with),
            format!("Notes.\n\n{COMPUTER_USE_NOTE}")
        );
        assert_eq!(
            message_notes(&AgentId::OpenCode, "Notes.", &without),
            "Notes."
        );
    }

    /// Paper's server is one of the tools Codex is told a tool search reaches.
    #[test]
    fn paper_is_named_among_the_tools_handed_over() {
        let paper = McpServer::http(trek_core::paper::SERVER, trek_core::paper::URL, vec![]);
        let line = tool_search_note(&[paper]).unwrap();
        assert!(line.starts_with("Trek's tools (Paper designs)"), "{line}");
    }

    /// A Direct session counts a Claude model's window as no larger than where it's to compact;
    /// other models, and a setting that's off, keep their own.
    #[test]
    fn a_claude_model_s_window_stops_where_it_compacts() {
        let at = Some(400_000);
        assert_eq!(
            claude_window("anthropic", "claude-opus-5-5", 1_000_000, at),
            400_000
        );
        assert_eq!(
            claude_window("openrouter", "anthropic/claude-sonnet-5", 1_000_000, at),
            400_000
        );
        assert_eq!(
            claude_window("anthropic", "claude-haiku-5-5", 200_000, at),
            200_000
        );
        assert_eq!(claude_window("openai", "gpt-5.5", 1_000_000, at), 1_000_000);
        assert_eq!(
            claude_window("anthropic", "claude-opus-5-5", 1_000_000, None),
            1_000_000
        );
    }

    #[test]
    fn only_a_session_s_first_message_carries_the_project_notes() {
        let (tx, rx) = async_channel::unbounded();
        let out = first_prompt(rx, |text| {
            instructions_prompt("Verify with ./app check.", text)
        });
        trek_core::runtime().block_on(async {
            tx.send(Command::Prompt { text: "first".into(), images: vec![] }).await.unwrap();
            tx.send(Command::Prompt { text: "second".into(), images: vec![] }).await.unwrap();
            let texts: Vec<String> = [out.recv().await.unwrap(), out.recv().await.unwrap()]
                .into_iter()
                .map(|c| if let Command::Prompt { text, .. } = c { text } else { String::new() })
                .collect();
            assert_eq!(texts, ["<trek-project-notes>\nVerify with ./app check.\n</trek-project-notes>\n\nfirst", "second"]);
        });
    }

    #[test]
    fn only_the_first_message_carries_the_recap() {
        let (tx, rx) = async_channel::unbounded();
        let out = recap_first(rx, "User: hi".into());
        let prompt = |t: &str| Command::Prompt {
            text: t.into(),
            images: vec![],
        };
        let got = trek_core::runtime().block_on(async {
            tx.send(Command::SetHandHolding(trek_core::HandHolding::Auto))
                .await
                .unwrap();
            tx.send(prompt("first")).await.unwrap();
            tx.send(prompt("second")).await.unwrap();
            drop(tx);
            let mut got = vec![];
            while let Ok(c) = out.recv().await {
                got.push(c);
            }
            got
        });
        let texts: Vec<String> = got
            .iter()
            .filter_map(|c| {
                if let Command::Prompt { text, .. } = c {
                    Some(text.clone())
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(got.len(), 3, "everything passes through, in order");
        assert!(
            texts[0].contains("<recap>\nUser: hi\n</recap>") && texts[0].ends_with("\n\nfirst"),
            "{}",
            texts[0]
        );
        assert_eq!(texts[1], "second");
    }

    #[test]
    fn which_agents_resume_partway() {
        assert!(
            resumes_partway(&AgentId::ClaudeCode, None)
                && resumes_partway(&AgentId::Codex, Some("gpt-5.6-luna"))
        );
        assert!(
            !resumes_partway(&AgentId::OpenCode, None)
                && !resumes_partway(&AgentId::Direct("anthropic".into()), None)
        );
        let mock = AgentId::Direct(mock::PROVIDER.into());
        assert!(resumes_partway(&mock, None) && !resumes_partway(&mock, Some(mock::RECAP_MODEL)));
    }

    #[test]
    fn which_sessions_can_be_ended_while_idle() {
        let mock = AgentId::Direct(mock::PROVIDER.into());
        // Trek's own loop: until its first message, which its session says.
        let direct = AgentId::Direct("anthropic".into());
        for agent in [AgentId::ClaudeCode, AgentId::Codex, mock.clone(), direct] {
            assert!(Reopens::of(&agent), "{agent:?}");
        }
        // An ACP agent says once it's up.
        for agent in [
            AgentId::OpenCode,
            AgentId::Droid,
            AgentId::Acp("gemini".into()),
        ] {
            assert!(!Reopens::of(&agent), "{agent:?}");
        }
        // The mock's session says so on its handle from the start.
        let h = start(SessionConfig {
            agent: mock,
            cwd: std::env::temp_dir(),
            model: None,
            effort: Effort::Off,
            hand_holding: HandHolding::Auto,
            plan: false,
            read_only: false,
            resume: None,
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        });
        assert!(h.reopens.get());
        let _ = h.commands.try_send(Command::Shutdown);
    }

    #[test]
    fn a_session_that_panics_still_exits() {
        use super::AgentEvent;
        let (tx, rx) = async_channel::unbounded();
        super::supervise(
            async { panic!("overflow when adding duration to instant") },
            tx,
        );
        // The channel closes once the supervisor is done with it.
        let events = trek_core::runtime().block_on(async {
            let mut events = vec![];
            while let Ok(e) = rx.recv().await {
                events.push(e);
            }
            events
        });
        assert!(
            matches!(&events[..], [AgentEvent::Error(e), AgentEvent::Exited] if e.contains("crashed")),
            "{events:?}"
        );
    }
}

#[cfg(test)]
mod live_usage {
    use super::*;
    use std::time::Duration;

    /// One tiny turn with a real agent: the events it sent.
    fn one_turn(agent: AgentId, model: &str) -> Vec<AgentEvent> {
        turn_in(
            agent,
            model,
            None,
            "Reply with just the word: ok",
            HandHolding::Supervised,
        )
    }

    /// The session a turn ran in.
    fn session_of(events: &[AgentEvent]) -> String {
        events
            .iter()
            .find_map(|e| {
                if let AgentEvent::Started { native_id, .. } = e {
                    Some(native_id.clone())
                } else {
                    None
                }
            })
            .expect("started")
    }

    fn turn_in(
        agent: AgentId,
        model: &str,
        resume: Option<String>,
        prompt: &str,
        hand_holding: HandHolding,
    ) -> Vec<AgentEvent> {
        let cwd = std::env::temp_dir().join("trek-basecamp-e2e");
        std::fs::create_dir_all(&cwd).unwrap();
        let session = start(SessionConfig {
            agent,
            cwd,
            model: Some(model.into()),
            effort: Effort::Low,
            hand_holding,
            plan: false,
            resume,
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            read_only: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        });
        trek_core::runtime().block_on(async {
            session
                .commands
                .send(Command::Prompt {
                    text: prompt.into(),
                    images: vec![],
                })
                .await
                .unwrap();
            let mut seen = vec![];
            let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
            loop {
                let ev = tokio::time::timeout_at(deadline, session.events.recv())
                    .await
                    .expect("in time")
                    .expect("open");
                println!("{ev:?}");
                let done = matches!(ev, AgentEvent::TurnComplete { .. } | AgentEvent::Exited);
                seen.push(ev);
                if done {
                    break;
                }
            }
            let _ = session.commands.send(Command::Shutdown).await;
            seen
        })
    }

    fn reported(events: &[AgentEvent]) -> Vec<(Option<String>, TokenUsage)> {
        events
            .iter()
            .filter_map(|e| {
                if let AgentEvent::Usage { model, tokens, .. } = e {
                    Some((model.clone(), *tokens))
                } else {
                    None
                }
            })
            .collect()
    }

    #[test]
    #[ignore = "talks to the real Claude Code"]
    fn claude_live_turn_reports_its_tokens() {
        let ev = one_turn(AgentId::ClaudeCode, "claude-haiku-4-5");
        let used = reported(&ev);
        assert!(
            used.iter().any(
                |(m, t)| m.as_deref().is_some_and(|m| m.starts_with("claude-haiku"))
                    && t.output > 0
            ),
            "{used:?}"
        );
    }

    #[test]
    #[ignore = "talks to the real Claude Code"]
    fn claude_live_resumed_turn_counts_only_itself() {
        let first = turn_in(
            AgentId::ClaudeCode,
            "claude-haiku-4-5",
            None,
            "Reply with just the word: ok",
            HandHolding::Supervised,
        );
        let before: u64 = reported(&first).iter().map(|(_, t)| t.total()).sum();
        // A new process resuming the session: its totals carry the first turn's.
        let second = turn_in(
            AgentId::ClaudeCode,
            "claude-haiku-4-5",
            Some(session_of(&first)),
            "Reply with just the word: yes",
            HandHolding::Supervised,
        );
        let used = reported(&second);
        println!("first {before}, resumed {used:?}");
        assert!(
            matches!(&used[..], [(Some(m), t)] if m.starts_with("claude-haiku") && t.output > 0 && t.output < 200),
            "{used:?}"
        );
        // The first process left its totals in the ledger: the resumed turn is Claude Code's
        // own figure, not one priced here.
        let costs: Vec<UsageCost> = second
            .iter()
            .filter_map(|e| {
                if let AgentEvent::Usage { cost, .. } = e {
                    *cost
                } else {
                    None
                }
            })
            .collect();
        println!("resumed costs {costs:?}");
        assert!(
            matches!(&costs[..], [c] if c.reported && c.usd > 0.0 && c.usd < 0.05),
            "{costs:?}"
        );
    }

    #[test]
    #[ignore = "talks to the real Claude Code"]
    fn claude_live_background_shell_outlives_the_turn_and_wakes_it() {
        let cwd = std::env::temp_dir().join("trek-background-e2e");
        std::fs::create_dir_all(&cwd).unwrap();
        let session = start(SessionConfig {
            agent: AgentId::ClaudeCode,
            cwd,
            model: Some("claude-haiku-4-5".into()),
            effort: Effort::Low,
            hand_holding: HandHolding::FullAccess,
            plan: false,
            resume: None,
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            read_only: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        });
        let prompt = "Use the Bash tool with run_in_background=true to run: echo started-bg; sleep 8; echo done-bg. Then immediately reply with just the word: started. When it completes, reply with just: finished.";
        let seen = trek_core::runtime().block_on(async {
            session
                .commands
                .send(Command::Prompt {
                    text: prompt.into(),
                    images: vec![],
                })
                .await
                .unwrap();
            let mut seen = vec![];
            let mut turns = 0;
            let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
            while turns < 2 {
                let ev = tokio::time::timeout_at(deadline, session.events.recv())
                    .await
                    .expect("in time")
                    .expect("open");
                println!("{ev:?}");
                if let AgentEvent::TurnComplete { .. } = ev {
                    turns += 1;
                    // Between turns, the shell's output can be read.
                    if let Some(id) = seen.iter().rev().find_map(|e| {
                        if let AgentEvent::Background(b) = e {
                            b.first().map(|t: &BackgroundTask| t.id.clone())
                        } else {
                            None
                        }
                    }) {
                        session
                            .commands
                            .send(Command::ReadTask { id })
                            .await
                            .unwrap();
                    }
                }
                seen.push(ev);
            }
            let _ = session.commands.send(Command::Shutdown).await;
            seen
        });
        let first_end = seen
            .iter()
            .position(|e| matches!(e, AgentEvent::TurnComplete { .. }))
            .unwrap();
        assert!(seen[..first_end].iter().any(|e| matches!(e, AgentEvent::Background(b) if b.iter().any(|t| t.kind == BackgroundKind::Shell && t.readable && t.stoppable))), "{seen:?}");
        assert!(seen.iter().any(|e| matches!(e, AgentEvent::TaskOutput { output, .. } if output.contains("started-bg"))), "{seen:?}");
        let rest = &seen[first_end + 1..];
        let emptied = rest
            .iter()
            .position(|e| *e == AgentEvent::Background(vec![]))
            .expect("the shell ends");
        assert!(
            rest[emptied..]
                .iter()
                .any(|e| matches!(e, AgentEvent::TextDelta(_))),
            "the agent takes a turn of its own: {rest:?}"
        );
    }

    #[test]
    #[ignore = "talks to the real Claude Code"]
    fn claude_live_stopped_background_agent_and_what_follows() {
        let cwd = std::env::temp_dir().join("trek-background-e2e");
        std::fs::create_dir_all(&cwd).unwrap();
        let session = start(SessionConfig {
            agent: AgentId::ClaudeCode,
            cwd,
            model: Some("claude-haiku-4-5".into()),
            effort: Effort::Low,
            hand_holding: HandHolding::FullAccess,
            plan: false,
            resume: None,
            resume_at: None,
            fork: false,
            recap: None,
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            read_only: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        });
        let prompt = "Use the Agent tool with run_in_background=true and subagent_type general-purpose, description \"Wait a while\", prompt: \"Run the Bash command `sleep 45` and then reply with just: waited.\" Then immediately reply with just the word: started.";
        let seen = trek_core::runtime().block_on(async {
            session
                .commands
                .send(Command::Prompt {
                    text: prompt.into(),
                    images: vec![],
                })
                .await
                .unwrap();
            let mut seen = vec![];
            let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
            // The turn that sends it out.
            loop {
                let ev = tokio::time::timeout_at(deadline, session.events.recv())
                    .await
                    .expect("in time")
                    .expect("open");
                println!("{ev:?}");
                let done = matches!(ev, AgentEvent::TurnComplete { .. });
                seen.push(ev);
                if done {
                    break;
                }
            }
            let agent = seen
                .iter()
                .rev()
                .find_map(|e| {
                    if let AgentEvent::Background(b) = e {
                        b.iter()
                            .find(|t| t.kind == BackgroundKind::Agent)
                            .map(|t| t.id.clone())
                    } else {
                        None
                    }
                })
                .expect("an agent out");
            println!("--- stopping {agent}");
            session
                .commands
                .send(Command::StopTask { id: agent })
                .await
                .unwrap();
            // Whatever follows within 30 s.
            let quiet = tokio::time::Instant::now() + Duration::from_secs(30);
            while let Ok(Ok(ev)) = tokio::time::timeout_at(quiet, session.events.recv()).await {
                println!("{ev:?}");
                seen.push(ev);
            }
            let _ = session.commands.send(Command::Shutdown).await;
            seen
        });
        let first_end = seen
            .iter()
            .position(|e| matches!(e, AgentEvent::TurnComplete { .. }))
            .unwrap();
        let rest = &seen[first_end + 1..];
        assert!(
            rest.contains(&AgentEvent::Background(vec![])),
            "it stops: {rest:?}"
        );
        // Recorded (Claude Code 2.1.289): it takes a turn of its own to say so, which Trek keeps
        // quiet (`Workspace::interrupt`, `quiet_turn`).
        assert!(
            rest.iter().any(|e| matches!(e, AgentEvent::TextDelta(_))),
            "{rest:?}"
        );
    }

    #[test]
    #[ignore = "talks to the real OpenCode"]
    fn opencode_live_turn_with_tools_counts_every_step() {
        let model = std::env::var("TREK_LIVE_OPENCODE_MODEL")
            .unwrap_or_else(|_| "opencode/ling-3.1-flash-free".into());
        let ev = turn_in(
            AgentId::OpenCode,
            &model,
            None,
            "Use your shell tool to run `ls -a` here, then tell me how many entries it printed.",
            HandHolding::FullAccess,
        );
        let steps = trek_core::import::opencode::usage(&session_of(&ev), 0, i64::MAX);
        let used = reported(&ev);
        println!("steps {steps:?}\nreported {used:?}");
        assert!(
            steps.len() > 1,
            "a turn with a tool call takes more than one step: {steps:?}"
        );
        let total = |t: &[TokenUsage]| t.iter().map(|t| t.total()).sum::<u64>();
        assert_eq!(
            total(&used.iter().map(|(_, t)| *t).collect::<Vec<_>>()),
            total(&steps.iter().map(|(_, _, t, _)| *t).collect::<Vec<_>>())
        );
    }

    #[test]
    #[ignore = "talks to the real Codex"]
    fn codex_live_turn_reports_its_tokens() {
        let ev = one_turn(AgentId::Codex, "gpt-5.6-luna");
        let used = reported(&ev);
        assert!(
            matches!(&used[..], [(Some(m), t)] if m == "gpt-5.6-luna" && t.total() > 0),
            "{used:?}"
        );
    }

    #[test]
    #[ignore = "talks to the real OpenCode"]
    fn opencode_live_turn_reports_what_it_reports() {
        // ACP agents report a turn's tokens in the prompt response when they do at all.
        let ev = one_turn(
            AgentId::OpenCode,
            &std::env::var("TREK_LIVE_OPENCODE_MODEL")
                .unwrap_or_else(|_| "opencode/ling-3.1-flash-free".into()),
        );
        assert!(
            matches!(
                ev.last(),
                Some(AgentEvent::TurnComplete { error: None, .. })
            ),
            "{ev:?}"
        );
        println!("reported: {:?}", reported(&ev));
    }
}

#[cfg(test)]
mod mcp_hand_off_tests {
    use super::*;
    use serde_json::json;

    /// `npx` is a `.cmd` in a folder with a space in its name; `uvx` and `node` are `.exe`s. A
    /// folder no machine has: a CI runner's real `C:\Program Files\nodejs\npx.cmd` would be read
    /// as npm's shim and handed to its Node (`tests_cmd_args` covers that, with shims of its own).
    fn found(name: &str) -> Option<PathBuf> {
        match name {
            "npx" => Some(r"C:\Program Files\No Such Node\npx.cmd".into()),
            "uvx" => Some(r"C:\Users\me\.local\bin\uvx.exe".into()),
            _ => None,
        }
    }

    fn strings(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    fn hand_off(
        agent: BatchHandOff,
        command: &str,
        args: &[&str],
    ) -> Result<Option<(String, Vec<String>)>, Said> {
        agent_stdio_command(agent, command, &strings(args), true, &found)
    }

    #[test]
    fn claude_is_given_a_batch_script_through_cmd() {
        let wrapped =
            |command: &str, args: &[&str]| hand_off(BatchHandOff::CmdWrapper, command, args);
        // By name, as the user wrote it (cmd.exe finds `npx.cmd`, even from a folder with spaces).
        assert_eq!(
            wrapped("npx", &["-y", "@scope/pkg@1.0"]),
            Ok(Some((
                "cmd".into(),
                strings(&["/c", "npx", "-y", "@scope/pkg@1.0"])
            )))
        );
        // By path, with the backslashes cmd.exe wants.
        assert_eq!(
            wrapped("D:/tools/run.cmd", &["a b"]),
            Ok(Some((
                "cmd".into(),
                strings(&["/c", r"D:\tools\run.cmd", "a b"])
            )))
        );
        assert_eq!(
            wrapped(r"C:\tools\run.BAT", &[]),
            Ok(Some(("cmd".into(), strings(&["/c", r"C:\tools\run.BAT"]))))
        );
        // An `.exe`, a name that isn't found, and a path to something else: as written.
        assert_eq!(wrapped("uvx", &["tool"]), Ok(None));
        assert_eq!(wrapped("not-installed", &["x"]), Ok(None));
        assert_eq!(wrapped(r"C:\tools\agent.exe", &["x"]), Ok(None));
    }

    #[test]
    fn claude_is_not_given_what_cmd_would_misread() {
        let wrapped =
            |command: &str, args: &[&str]| hand_off(BatchHandOff::CmdWrapper, command, args);
        let err = wrapped("npx", &["-y", "two\nlines"]).unwrap_err();
        assert_eq!(
            err,
            "npx.cmd is a batch script, which Windows runs through cmd.exe, and cmd.exe can't be given an argument with a line break in it (argument 2 has one)."
        );
        for bad in ["a&b", "a|b", "<x", "x>", "a^b", "%PATH%", "say \"hi\""] {
            let err = wrapped("npx", &["-y", bad]).unwrap_err();
            assert!(
                err.starts_with("npx.cmd is a batch script")
                    && err.contains("argument 2")
                    && !err.contains(bad),
                "{bad}: {err}"
            );
        }
        assert!(
            wrapped(r"C:\a&b\run.cmd", &[])
                .unwrap_err()
                .contains("its name")
        );
        assert!(
            wrapped(r"C:\Program Files\tools\run.cmd", &[])
                .unwrap_err()
                .contains("folder with a space")
        );
        let long = "x".repeat(9000);
        assert!(
            wrapped("npx", &[&long])
                .unwrap_err()
                .contains("over cmd.exe's limit")
        );
    }

    #[test]
    fn codex_is_given_the_scripts_own_path() {
        // Codex starts a server with tokio's `Command`, which runs a `.cmd` path with every argument
        // quoted (see `tests_cmd_args`), so `&` and quotes get through; a line break still can't.
        let given =
            |command: &str, args: &[&str]| hand_off(BatchHandOff::ResolvedPath, command, args);
        assert_eq!(
            given("npx", &["-y", "a&b", "say \"hi\""]),
            Ok(Some((
                r"C:\Program Files\No Such Node\npx.cmd".into(),
                strings(&["-y", "a&b", "say \"hi\""])
            )))
        );
        assert_eq!(
            given(r"C:\tools\run.cmd", &["x"]),
            Ok(Some((r"C:\tools\run.cmd".into(), strings(&["x"]))))
        );
        assert_eq!(given("uvx", &["tool"]), Ok(None));
        assert!(
            given("npx", &["two\r\nlines"])
                .unwrap_err()
                .contains("line break")
        );
    }

    #[test]
    fn nothing_is_different_off_windows() {
        for agent in [BatchHandOff::CmdWrapper, BatchHandOff::ResolvedPath] {
            assert_eq!(
                agent_stdio_command(agent, "npx", &strings(&["-y", "a&b\nc"]), false, &found),
                Ok(None)
            );
        }
        // The same JSON as before, to the byte, however the lookup answers.
        let servers = [
            McpServer::stdio(
                "fs",
                "npx",
                strings(&["-y", "srv"]),
                vec![("K".into(), "v".into())],
            ),
            McpServer::stdio(
                "trek",
                "/Applications/Trek.app/Contents/MacOS/trek-mcp",
                vec![],
                vec![],
            ),
            McpServer::http(
                "linear",
                "https://mcp.linear.app/mcp",
                vec![("Authorization".into(), "Bearer t".into())],
            ),
        ];
        let expected = r#"{"fs":{"args":["-y","srv"],"command":"npx","env":{"K":"v"}},"linear":{"headers":{"Authorization":"Bearer t"},"type":"http","url":"https://mcp.linear.app/mcp"},"trek":{"args":[],"command":"/Applications/Trek.app/Contents/MacOS/trek-mcp","env":{}}}"#;
        // As values: serde_json keeps keys in a different order on each platform's build.
        let expected: serde_json::Value = serde_json::from_str(expected).unwrap();
        for agent in [BatchHandOff::CmdWrapper, BatchHandOff::ResolvedPath] {
            let (out, left_out) = mcp_servers_json_with(&servers, agent, false, found);
            assert_eq!(out, expected);
            assert!(left_out.is_empty());
        }
    }

    #[test]
    fn a_server_that_cant_be_handed_over_is_left_out_with_its_reason() {
        let servers = [
            McpServer::stdio(
                "fs",
                "npx",
                strings(&["-y", "srv"]),
                vec![("K".into(), "v".into())],
            ),
            McpServer::stdio("bad", "npx", strings(&["a\nb"]), vec![]),
            McpServer::http("linear", "https://mcp.linear.app/mcp", vec![]),
        ];
        let (out, left_out) =
            mcp_servers_json_with(&servers, BatchHandOff::CmdWrapper, true, found);
        assert_eq!(
            out,
            json!({"fs":{"command":"cmd","args":["/c","npx","-y","srv"],"env":{"K":"v"}},"linear":{"type":"http","url":"https://mcp.linear.app/mcp","headers":{}}})
        );
        assert_eq!(left_out.len(), 1);
        assert!(
            left_out[0].starts_with("MCP server bad wasn't started: npx.cmd is a batch script"),
            "{left_out:?}"
        );
        // The user's own settings are what they were.
        assert_eq!(
            servers[0].transport,
            McpTransport::Stdio {
                command: "npx".into(),
                args: strings(&["-y", "srv"]),
                env: vec![("K".into(), "v".into())]
            }
        );
    }

    /// Node's own `npx.cmd`, as npm 10 and 11 write it and Node's installer (or nvm) puts it
    /// beside node.exe: not cmd-shim's, and it asks `npm-prefix.js` whether a global npm should
    /// run instead.
    pub(crate) const NODE_NPX_SHIM: &str = r#":: Created by npm, please don't edit manually.
@ECHO OFF

SETLOCAL

SET "NODE_EXE=%~dp0\node.exe"
IF NOT EXIST "%NODE_EXE%" (
  SET "NODE_EXE=node"
)

SET "NPM_PREFIX_JS=%~dp0\node_modules\npm\bin\npm-prefix.js"
SET "NPX_CLI_JS=%~dp0\node_modules\npm\bin\npx-cli.js"
FOR /F "delims=" %%F IN ('CALL "%NODE_EXE%" "%NPM_PREFIX_JS%"') DO (
  SET "NPM_PREFIX_NPX_CLI_JS=%%F\node_modules\npm\bin\npx-cli.js"
)
IF EXIST "%NPM_PREFIX_NPX_CLI_JS%" (
  SET "NPX_CLI_JS=%NPM_PREFIX_NPX_CLI_JS%"
)

"%NODE_EXE%" "%NPX_CLI_JS%" %*
"#;

    /// Another agent's message is sent into a turn only where it can't be turned down.
    #[test]
    fn only_agents_that_never_turn_a_message_down_take_one_mid_turn() {
        for agent in [
            AgentId::ClaudeCode,
            AgentId::Codex,
            AgentId::Direct("mock".into()),
        ] {
            assert!(takes_messages_mid_turn(&agent), "{agent:?}");
        }
        for agent in [
            AgentId::OpenCode,
            AgentId::Droid,
            AgentId::Acp("cursor".into()),
        ] {
            assert!(!takes_messages_mid_turn(&agent), "{agent:?}");
        }
    }

    #[test]
    fn npms_own_shim_is_read_for_its_script_and_a_global_npm() {
        let dir = Path::new(r"C:\nvm4w\nodejs");
        assert_eq!(
            npm_own_shim(&dir.join("npx.cmd"), NODE_NPX_SHIM),
            Some(NpmShim {
                script: dir.join(r"node_modules\npm\bin\npx-cli.js"),
                global: Some((
                    dir.join(r"node_modules\npm\bin\npm-prefix.js"),
                    PathBuf::from(r"node_modules\npm\bin\npx-cli.js")
                )),
            })
        );
        // `npm.cmd` is the same, for npm-cli.js.
        let npm = NODE_NPX_SHIM
            .replace("NPX_CLI_JS", "NPM_CLI_JS")
            .replace("npx-cli.js", "npm-cli.js");
        assert_eq!(
            npm_own_shim(&dir.join("npm.cmd"), &npm).map(|s| s.script),
            Some(dir.join(r"node_modules\npm\bin\npm-cli.js"))
        );
        // One that doesn't ask about a global npm runs its own script.
        let plain = "@ECHO OFF\r\nSET \"NODE_EXE=%~dp0\\node.exe\"\r\nSET \"X_JS=%~dp0\\node_modules\\x\\x.js\"\r\n\"%NODE_EXE%\" \"%X_JS%\" %*\r\n";
        assert_eq!(
            npm_own_shim(&dir.join("x.cmd"), plain),
            Some(NpmShim {
                script: dir.join(r"node_modules\x\x.js"),
                global: None
            })
        );
        // A batch script of the user's isn't one.
        assert_eq!(
            npm_own_shim(&dir.join("run.cmd"), "@echo off\r\npython serve.py %*\r\n"),
            None
        );
    }
}
