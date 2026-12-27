//! App Store Connect, the workspace's part (`trek_core::app_store_connect`): sessions get
//! `trek-mcp remote trek-app-store-connect`, whose `tools/list` and `tools/call` come here over
//! Trek's local channel. Trek runs asc-mcp itself, with the key from the Keychain in that
//! process's environment alone; agents get its tools less the ones that hand out a token, and a
//! call that publishes or is hard to undo waits on the thread's approval card first, every time
//! and at every access level (`Workspace::browser_ask_every_call`, which the phone answers too).

use super::Workspace;
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use trek_agents::{Decision, McpHub, McpServer};
use trek_core::app_store_connect::{self as asc, Class};

/// How long an agent may wait on one call: an approval the user takes their time over, then the
/// call itself (an upload).
const TOOL_TIMEOUT_SECS: u64 = 25 * 60;
/// How long the server gets for one call.
const CALL_SECS: u64 = 8 * 60;
/// How long a card waits for the user before the call is given up.
const ASK_WAIT: Duration = Duration::from_secs(15 * 60);
/// The server's name inside Trek's hub (never an agent's).
pub(super) const INNER: &str = "asc-mcp";

/// The server running, and what it was started with (a digest of the key and its workers): a
/// key or areas changed start a new one, and the old one ends once no call holds it.
static RUNNING: Mutex<Option<(u64, Arc<McpHub>)>> = Mutex::new(None);

/// What runs in place of asc-mcp in tests: a command and its arguments.
#[cfg(any(test, feature = "test-support"))]
static TEST_SERVER: Mutex<Option<(String, Vec<String>)>> = Mutex::new(None);

/// Run `command args…` in place of asc-mcp (a stand-in server), as if it were installed.
#[cfg(any(test, feature = "test-support"))]
pub fn use_test_server(command: String, args: Vec<String>) {
    *TEST_SERVER.lock().unwrap() = Some((command, args));
    stop();
}

/// Whether asc-mcp is installed (or a test's stand-in is set).
pub fn installed() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    if TEST_SERVER.lock().unwrap().is_some() {
        return true;
    }
    asc::installed()
}

/// End the running server: the key was removed or changed, or the connection turned off.
pub fn stop() {
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The session's server: `trek-mcp remote` under Trek's name for it, with the session's channel.
pub(super) fn server(trek_mcp: &str, env: Vec<(String, String)>) -> McpServer {
    McpServer {
        tool_timeout_secs: Some(TOOL_TIMEOUT_SECS),
        ..McpServer::stdio(
            asc::SERVER,
            trek_mcp,
            vec!["remote".into(), asc::SERVER.to_string()],
            env,
        )
    }
}

/// The server for `areas`, with the key read from the Keychain: the running one if it was
/// started so, else a new one. Blocking (the Keychain).
fn hub(areas: Option<&[String]>) -> Result<Arc<McpHub>, String> {
    let (digest, config) = config(areas)?;
    let mut running = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((had, hub)) = running.as_ref()
        && *had == digest
    {
        return Ok(hub.clone());
    }
    let hub = Arc::new(McpHub::new(vec![config]));
    *running = Some((digest, hub.clone()));
    Ok(hub)
}

/// A server of the product digest's own (`super::staff_digest`), for what it reads whatever parts
/// agents have. It ends when it's dropped. Blocking (the Keychain).
pub(super) fn reader(areas: &[String]) -> Result<McpHub, String> {
    Ok(McpHub::new(vec![config(Some(areas))?.1]))
}

/// How the server for `areas` is started, and what tells it from another. Blocking (the Keychain).
fn config(areas: Option<&[String]>) -> Result<(u64, McpServer), String> {
    let credentials = match asc::load() {
        asc::Stored::Found(c) => c,
        asc::Stored::Locked => {
            return Err("Trek can't read its App Store Connect key until the user allows it: Settings › Connections › App Store Connect, Allow access.".into());
        }
        asc::Stored::None => {
            return Err("There's no App Store Connect key in Trek. The user adds one in Settings › Connections › App Store Connect.".into());
        }
    };
    let args = asc::server_args(&asc::areas_on(areas));
    let (command, args) = {
        #[cfg(any(test, feature = "test-support"))]
        let test = TEST_SERVER.lock().unwrap().clone();
        #[cfg(not(any(test, feature = "test-support")))]
        let test: Option<(String, Vec<String>)> = None;
        match test {
            Some((command, mut theirs)) => {
                theirs.extend(args);
                (command, theirs)
            }
            None if asc::installed() => (asc::binary().display().to_string(), args),
            None => {
                return Err("asc-mcp isn't installed. The user installs it in Settings › Connections › App Store Connect.".into());
            }
        }
    };
    let digest = {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (
            &credentials.issuer_id,
            &credentials.key_id,
            &credentials.private_key,
            &command,
            &args,
        )
            .hash(&mut h);
        h.finish()
    };
    let config = McpServer {
        tool_timeout_secs: Some(CALL_SECS),
        ..McpServer::stdio(INNER, command, args, credentials.server_env())
    };
    Ok((digest, config))
}

/// `answer` with every value Trek knows to be secret taken out (the key, should anything echo
/// it), as Trek hands it on.
fn scrubbed(answer: Value) -> Value {
    let known = trek_core::session_secrets::known();
    let text = answer.to_string();
    match trek_core::session_secrets::scrub(&text, &known) {
        std::borrow::Cow::Borrowed(_) => answer,
        std::borrow::Cow::Owned(clean) => serde_json::from_str(&clean).unwrap_or_else(
            |_| json!({ "content": [{ "type": "text", "text": clean }], "isError": true }),
        ),
    }
}

/// Where answers too long for the channel's frame go for `trek-mcp remote` to read.
fn answers_dir() -> std::path::PathBuf {
    trek_core::paths::data_dir().join("ipc-answers")
}

/// Ask the server off the main thread: its tools (`tool` none) or one call, then the reply.
fn run(
    areas: Option<Vec<String>>,
    tool: Option<(String, Value)>,
    reply: async_channel::Sender<Reply>,
) {
    trek_core::runtime().spawn(async move {
        let hub = tokio::task::spawn_blocking(move || hub(areas.as_deref()))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
        let answer = match hub {
            Err(e) => Err(e),
            Ok(hub) => match tool {
                None => hub
                    .tools_json(INNER)
                    .await
                    .map(|tools| json!({ "tools": asc::offered(tools) }))
                    .map_err(|e| format!("App Store Connect isn't available: {e}")),
                Some((name, arguments)) => hub.call_json(INNER, &name, arguments).await,
            },
        };
        let answer = match answer {
            Ok(answer) => {
                let answer = scrubbed(answer);
                tokio::task::spawn_blocking(move || trek_ipc::remote::pack(answer, &answers_dir()))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()))
            }
            Err(e) => Err(trek_core::session_secrets::scrub(
                &e,
                &trek_core::session_secrets::known(),
            )
            .into_owned()),
        };
        let _ = reply.try_send(Reply::Done(answer));
    });
}

impl Workspace {
    /// Whether sessions get App Store Connect: on in Settings, on a Mac, with asc-mcp installed.
    pub(super) fn app_store_connect_tools(&self) -> bool {
        self.settings.tools.app_store_connect && cfg!(target_os = "macos") && installed()
    }

    /// An agent's request to App Store Connect (`trek_ipc::remote`, server [`asc::SERVER`]).
    pub(super) fn app_store_connect_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = |e: String| {
            let _ = call.reply.try_send(Reply::Done(Err(e)));
        };
        if !self.settings.tools.app_store_connect {
            return fail("App Store Connect is off in Trek (Settings › Connections).".into());
        }
        let areas = self.settings.tools.app_store_connect_areas.clone();
        if call.method == trek_ipc::remote::TOOLS {
            return run(areas, None, reply);
        }
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        if tool.is_empty() {
            return fail("No tool was named.".into());
        }
        let arguments = call
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let risk = match asc::classify(&tool, &arguments) {
            Class::Free => return run(areas, Some((tool, arguments)), reply),
            Class::Hidden => {
                return fail(format!(
                    "Trek doesn't offer {tool}: App Store Connect's key and its tokens are Trek's to use, never an agent's."
                ));
            }
            Class::Ask(risk) => risk,
        };
        if self.thread(&call.thread).is_none() {
            return fail("This thread isn't in Trek any more.".into());
        }
        // The user's yes, on this thread's card (and the phone's), each time.
        let title = risk.title();
        let detail = asc::card_detail(&tool, &arguments, risk);
        let thread = call.thread.clone();
        let (request, rx) =
            self.browser_ask_every_call(&thread, title.clone().into(), detail.into(), cx);
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break Some(Decision::Deny),
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                // The turn ended (stopped, say), taking the card with it; or nobody answered.
                let pending = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &request))
                    .unwrap_or(false);
                if !pending || started.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &request, cx));
                    break None;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            match decision {
                Some(Decision::Allow | Decision::AllowForSession) => {
                    tracing::info!("App Store Connect: the user allowed {tool}");
                    run(areas, Some((tool, arguments)), reply);
                }
                Some(Decision::Deny) => {
                    tracing::info!("App Store Connect: the user declined {tool}");
                    let _ = reply.try_send(Reply::Done(Err(format!(
                        "The user didn't allow it ({title}). Don't try another way round; ask them if it's needed."
                    ))));
                }
                None => {
                    let _ = reply.try_send(Reply::Done(Err(format!(
                        "Nobody answered the approval card ({title}), so nothing was done. Ask the user, then try again."
                    ))));
                }
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_session_gets_trek_mcp_remote_with_time_for_an_approval() {
        let s = server("/x/trek-mcp", vec![("TREK_IPC_SESSION".into(), "k".into())]);
        assert_eq!(s.name, "trek-app-store-connect");
        assert!(s.tool_timeout_secs.unwrap() > ASK_WAIT.as_secs());
        match &s.transport {
            trek_agents::McpTransport::Stdio { command, args, env } => {
                assert_eq!(command, "/x/trek-mcp");
                assert_eq!(args, &["remote", "trek-app-store-connect"]);
                assert_eq!(env.len(), 1, "the channel, and never the key");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn what_comes_back_has_the_key_taken_out() {
        trek_core::session_secrets::remember("ASC_KEY_ID", "QQ11WW22EE");
        let answer =
            scrubbed(json!({ "content": [{ "type": "text", "text": "key QQ11WW22EE works" }] }));
        let text = answer["content"][0]["text"].as_str().unwrap();
        assert!(!text.contains("QQ11WW22EE"), "{text}");
        let untouched = json!({ "content": [{ "type": "text", "text": "3 apps" }] });
        assert_eq!(scrubbed(untouched.clone()), untouched);
    }
}
