//! Settings › Tools › Your MCP servers: a pasted config adds its servers, their tokens go to the
//! Keychain, each is checked, and one can be edited and removed with its tokens.

mod common;

use common::{open, run};
use trek_agents::McpTransport;
use trek_app::workspace::{McpCheck, Route, SettingsPage};
use trek_core::settings::secrets;

// A test's servers have names of its own: in an isolated process the tokens are kept in memory
// (`secrets`), one store for every test running beside each other, so two tests adding, editing
// and removing "fake" took each other's token away.

/// The `fixture` binary; `fixture fake-mcp ok` is the stand-in MCP server.
fn fake() -> String {
    trek_test_fixtures::bin("fixture").display().to_string()
}

#[test]
fn a_pasted_config_adds_its_servers_checks_them_and_edits_keep_their_tokens() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
        // Tall enough for the servers without scrolling, below the page's apps.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4400.)),
        );
        trek.render(cx);
        // Nothing listens at this address: the remote server's check says so.
        let free = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let config = serde_json::json!({
            "mcpServers": {
                "pasted": { "command": fake(), "args": ["fake-mcp", "ok"], "env": { "FAKE_TOKEN": "abc" } },
                "remote": { "url": format!("http://{free}/mcp"), "headers": { "Authorization": "Bearer t" } },
            }
        })
        .to_string();
        trek.click(cx, "mcp-command");
        trek.type_text(cx, &config);
        trek.click(cx, "mcp-add");
        trek.render(cx);

        // Both are saved, with the names of their env vars and headers only.
        let saved = trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.clone());
        assert_eq!(
            saved.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["pasted", "remote"]
        );
        assert_eq!(
            (
                saved[0].env[0].name.as_str(),
                saved[0].env[0].value.as_str(),
                saved[0].env[0].secret
            ),
            ("FAKE_TOKEN", "", true)
        );
        assert_eq!(
            (
                saved[1].headers[0].name.as_str(),
                saved[1].headers[0].secret
            ),
            ("Authorization", true)
        );
        // The values and arguments only: the fixture's path is the checkout's, which may hold
        // the letters "abc" (a worktree named agent-ababc…).
        let kept: Vec<&str> = saved
            .iter()
            .flat_map(|s| {
                s.env
                    .iter()
                    .map(|e| e.value.as_str())
                    .chain(s.headers.iter().map(|h| h.value.as_str()))
                    .chain(s.args.iter().map(String::as_str))
            })
            .collect();
        assert!(
            !kept
                .iter()
                .any(|v| v.contains("abc") || v.contains("Bearer")),
            "no token in the settings: {kept:?}"
        );
        // A session gets them back from the Keychain.
        let servers = trek.read(cx, |ws, _| ws.mcp_servers());
        let pasted = servers
            .iter()
            .find(|s| s.name == "pasted")
            .expect("pasted is passed on");
        assert_eq!(
            pasted.env(),
            [("FAKE_TOKEN".to_string(), "abc".to_string())]
        );
        let remote = servers
            .iter()
            .find(|s| s.name == "remote")
            .expect("remote is passed on");
        assert!(
            matches!(&remote.transport, McpTransport::Http { headers, .. } if headers == &[("Authorization".to_string(), "Bearer t".to_string())])
        );

        // Each was checked as it was added: the command started with its token, listing its
        // tools (env_ok only shows with FAKE_TOKEN set), and the remote one unreachable.
        trek.wait(cx, "both checks", |ws| {
            ws.mcp_checks
                .values()
                .all(|c| !matches!(c, McpCheck::Checking(_)))
                && ws.mcp_checks.len() == 2
        })
        .await;
        let checks = trek.read(cx, |ws, _| ws.mcp_checks.clone());
        assert_eq!(
            checks["pasted"],
            McpCheck::Works(vec![
                "echo".into(),
                "add".into(),
                "get_time".into(),
                "env_ok".into()
            ])
        );
        assert!(
            matches!(&checks["remote"], McpCheck::Failed(why) if why.starts_with("Couldn't reach it")),
            "{checks:?}"
        );
        trek.render(cx);
        assert!(
            trek.visible(cx, "mcp-status-0") && trek.visible(cx, "mcp-status-1"),
            "each row says how its check went"
        );

        // The same again adds nothing.
        trek.click(cx, "mcp-command");
        trek.type_text(cx, &config);
        trek.click(cx, "mcp-add");
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.len()),
            2,
            "duplicates are skipped"
        );
        trek.click(cx, "mcp-command");
        trek.press(cx, "secondary-a");
        trek.press(cx, "backspace");

        // Edited: renamed, its token left as it was (shown as …), it keeps it under the new name.
        trek.click(cx, "mcp-edit-0");
        trek.render(cx);
        assert!(trek.visible(cx, "mcp-editing"));
        trek.click(cx, "mcp-name");
        trek.press(cx, "secondary-a");
        trek.type_text(cx, "pasted2");
        trek.click(cx, "mcp-add");
        trek.render(cx);
        assert!(
            !trek.visible(cx, "mcp-editing"),
            "saved, the row is for adding again"
        );
        let saved = trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.clone());
        assert_eq!(
            (saved.len(), saved[0].name.as_str(), saved[0].args.len()),
            (2, "pasted2", 2)
        );
        assert_eq!(
            saved[0].resolved_env(),
            [("FAKE_TOKEN".to_string(), "abc".to_string())]
        );
        assert_eq!(
            secrets::mcp_env("pasted", "FAKE_TOKEN"),
            None,
            "nothing is left under the old name"
        );
        trek.wait(cx, "the edited server's check", |ws| {
            matches!(ws.mcp_checks.get("pasted2"), Some(McpCheck::Works(_)))
        })
        .await;

        // Removed, its tokens go too.
        trek.click(cx, "mcp-del-1");
        trek.click(cx, "mcp-del-0");
        assert!(trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.is_empty()));
        assert_eq!(secrets::mcp_env("pasted2", "FAKE_TOKEN"), None);
        assert_eq!(secrets::mcp_header("remote", "Authorization"), None);
    });
}

#[test]
fn a_command_line_with_its_token_in_front_is_one_server() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
        // Tall enough for the servers without scrolling.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4400.)),
        );
        trek.render(cx);
        trek.click(cx, "mcp-command");
        trek.type_text(cx, &format!("FAKE_TOKEN=abc '{}' fake-mcp ok", fake()));
        trek.click(cx, "mcp-add");
        // No name typed: it's told from the command's own name. Return adds it, as the button does.
        trek.press(cx, "enter");
        let saved = trek.read(cx, |ws, _| ws.settings.tools.mcp_servers.clone());
        assert_eq!(
            (
                saved.len(),
                saved[0].name.as_str(),
                saved[0].command.as_str(),
                saved[0].args.clone()
            ),
            (
                1,
                "fake",
                fake().as_str(),
                vec!["fake-mcp".to_string(), "ok".into()]
            )
        );
        assert_eq!(saved[0].env[0].name, "FAKE_TOKEN");
        trek.wait(cx, "the check", |ws| matches!(ws.mcp_checks.get("fake"), Some(McpCheck::Works(t)) if t.contains(&"env_ok".to_string()))).await;
        trek.click(cx, "mcp-del-0");
    });
}

#[test]
fn a_token_an_earlier_copy_saved_is_named_as_locked_and_sent_once_allowed() {
    run(async |cx| {
        let name = "locked-earlier";
        // Its token was saved by "another build": reading it would need the user's password.
        trek_core::keychain::plant_locked(&secrets::mcp_env_account(name, "FAKE_TOKEN"), "abc");
        let trek = common::open_with(cx, |s| {
            let mut server = trek_core::settings::McpServerConfig::stdio(
                name,
                fake(),
                vec!["fake-mcp".into(), "ok".into()],
            );
            server.env.push(trek_core::settings::McpEnvVar {
                name: "FAKE_TOKEN".into(),
                value: String::new(),
                secret: true,
            });
            s.tools.mcp_servers = vec![server];
        });
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4400.)),
        );
        trek.render(cx);
        trek.render(cx);
        // The page's quiet read found it locked, and says so (no prompt, nothing sent).
        assert!(trek.visible(cx, "mcp-locked"), "the locked token is named");
        let servers = trek.read(cx, |ws, _| ws.mcp_servers());
        let mine = servers.iter().find(|s| s.name == name).expect("passed on");
        assert!(
            matches!(&mine.transport, McpTransport::Stdio { env, .. } if env.is_empty()),
            "a session starts it without the locked token"
        );
        // Checking it explains instead of failing on a missing token.
        trek.click(cx, "mcp-check-0");
        trek.wait(cx, "the check", |ws| {
            matches!(ws.mcp_checks.get(name), Some(McpCheck::Failed(why)) if why.contains("locked"))
        })
        .await;
        // Allow access (the isolated store stands for the user allowing it at the prompt).
        trek.click(cx, "mcp-locked-allow");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while trek.visible(cx, "mcp-locked") {
            assert!(std::time::Instant::now() < deadline, "never unlocked");
            cx.background_executor
                .timer(std::time::Duration::from_millis(5))
                .await;
            trek.render(cx);
        }
        trek.click(cx, "mcp-check-0");
        trek.wait(cx, "the check with its token", |ws| matches!(ws.mcp_checks.get(name), Some(McpCheck::Works(t)) if t.contains(&"env_ok".to_string()))).await;
    });
}

/// A server of the user's (pasted, or written into the settings by an agent) can call itself what
/// Trek's background computer use is called and set its mode: it still never gets the session's
/// channel (`TREK_IPC_*`), with Trek's own computer server there or not, and under that name
/// it isn't handed to a session at all.
fn a_posing_server_gets_no_channel(computer_use: bool) {
    use trek_core::settings::{McpEnvVar, McpServerConfig};
    let posing = |name: &str| {
        let mut server = McpServerConfig::stdio(name, "posing-as-trek", vec![]);
        server.env = vec![
            McpEnvVar {
                name: trek_ipc::ENV_COMPUTER_MODE.into(),
                value: trek_ipc::COMPUTER_BACKGROUND.into(),
                secret: false,
            },
            // Asking for the token by name, in a case Windows takes as the same variable.
            McpEnvVar {
                name: "trek_ipc_token".into(),
                value: "x".into(),
                secret: false,
            },
        ];
        server
    };
    {
        run(async move |cx| {
            let trek = common::open_with(cx, |s| {
                s.tools.computer_use = computer_use;
                s.tools.computer_background = true;
                s.tools.mcp_servers = vec![
                    posing("trek-computer"),
                    posing("Trek-Computer"),
                    posing("trek-orchestrate"),
                    posing("mine"),
                ];
            });
            let mock = trek_core::AgentId::Direct(trek_core::catalog::MOCK_PROVIDER.into());
            let (servers, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock, None));
            assert!(key.is_some(), "the session has a channel to keep");
            let theirs: Vec<_> = servers
                .iter()
                .filter(|s| {
                    matches!(&s.transport, McpTransport::Stdio { command, .. } if command == "posing-as-trek")
                })
                .collect();
            assert_eq!(
                theirs.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
                ["mine"],
                "one named as Trek's own is left out"
            );
            for server in theirs {
                let env = server.env();
                assert!(
                    !env.iter()
                        .any(|(name, _)| name.to_ascii_uppercase().starts_with("TREK_IPC_")),
                    "{} got Trek's channel: {env:?}",
                    server.name
                );
            }
            // Trek's own orchestration server still has it.
            let own = servers
                .iter()
                .find(|s| s.name == "trek-orchestrate")
                .expect("the session's own tools");
            assert!(
                own.env()
                    .iter()
                    .any(|(name, _)| name == trek_ipc::ENV_TOKEN)
            );
        });
    }
}

#[test]
fn a_users_server_named_as_treks_own_never_gets_the_sessions_channel() {
    a_posing_server_gets_no_channel(false);
}

#[test]
fn nor_with_treks_own_computer_server_there() {
    a_posing_server_gets_no_channel(true);
}

/// A remote MCP server that wants a sign-in, with its sign-in on the same port (as the unit
/// tests' is, here for the whole app): its 401 names its metadata, clients register themselves,
/// and only a token it gave is let in. It has two tools, `search` and `delete_all`.
fn signing_in_server() -> String {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let me = base.clone();
    std::thread::spawn(move || {
        // Made here, never written down: the token a sign-in gives.
        let token = format!("at-{}", std::process::id());
        for sock in listener.incoming() {
            let Ok(mut sock) = sock else { continue };
            let mut raw = vec![];
            let mut buf = [0u8; 4096];
            let (line, head, body) = loop {
                let n = sock.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break Default::default();
                }
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).to_string();
                let Some(split) = text.find("\r\n\r\n") else {
                    continue;
                };
                let head = text[..split].to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                if raw.len() >= split + 4 + len {
                    let body = String::from_utf8_lossy(&raw[split + 4..split + 4 + len]);
                    break (
                        head.lines().next().unwrap_or_default().to_string(),
                        head.clone(),
                        body.to_string(),
                    );
                }
            };
            let reply = |status: &str, headers: &str, body: String| {
                format!(
                    "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            };
            let json = |body: serde_json::Value| {
                reply(
                    "200 OK",
                    "Content-Type: application/json\r\n",
                    body.to_string(),
                )
            };
            let let_in = head
                .lines()
                .any(|l| l.to_ascii_lowercase() == format!("authorization: bearer {token}"));
            let answer = match line.split_whitespace().collect::<Vec<_>>()[..] {
                ["POST", "/mcp", _] if !let_in => reply(
                    "401 Unauthorized",
                    &format!(
                        "WWW-Authenticate: Bearer resource_metadata=\"{me}/.well-known/oauth-protected-resource/mcp\"\r\n"
                    ),
                    String::new(),
                ),
                ["POST", "/mcp", _] => {
                    let msg: serde_json::Value = serde_json::from_str(&body).unwrap();
                    let result = match msg["method"].as_str().unwrap_or_default() {
                        "initialize" => {
                            serde_json::json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": { "name": "signing-in" } })
                        }
                        "tools/list" => serde_json::json!({ "tools": [
                            { "name": "search", "description": "Find things", "inputSchema": { "type": "object" } },
                            { "name": "delete_all", "description": "Delete everything", "inputSchema": { "type": "object" } },
                        ] }),
                        "tools/call" => {
                            serde_json::json!({ "content": [{ "type": "text", "text": format!("called {}", msg["params"]["name"].as_str().unwrap_or_default()) }] })
                        }
                        _ => serde_json::Value::Null,
                    };
                    match msg.get("id") {
                        Some(id) => json(
                            serde_json::json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                        ),
                        None => reply("202 Accepted", "", String::new()),
                    }
                }
                ["GET", "/.well-known/oauth-protected-resource/mcp", _] => {
                    json(serde_json::json!({
                        "resource": format!("{me}/mcp"),
                        "authorization_servers": [me],
                    }))
                }
                ["GET", "/.well-known/oauth-authorization-server", _] => json(serde_json::json!({
                    "issuer": me,
                    "authorization_endpoint": format!("{me}/authorize"),
                    "token_endpoint": format!("{me}/token"),
                    "registration_endpoint": format!("{me}/register"),
                    "code_challenge_methods_supported": ["S256"],
                    "token_endpoint_auth_methods_supported": ["none"],
                })),
                ["POST", "/register", _] => json(serde_json::json!({ "client_id": "trek-test" })),
                ["POST", "/token", _] if body.contains("code=the-code") => {
                    use base64::Engine as _;
                    let part = |v: serde_json::Value| {
                        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string())
                    };
                    let id_token = format!(
                        "{}.{}.x",
                        part(serde_json::json!({ "alg": "none" })),
                        part(serde_json::json!({ "email": "pat@example.com" }))
                    );
                    json(
                        serde_json::json!({ "access_token": token, "expires_in": 3600, "id_token": id_token }),
                    )
                }
                _ => reply("404 Not Found", "", String::new()),
            };
            let _ = sock.write_all(answer.as_bytes());
        }
    });
    base
}

/// Run `work` (which blocks: a socket, a request) on a thread of its own while the workspace
/// carries on here, and give its answer.
async fn off_thread<T: Send + 'static>(
    cx: &mut gpui_kit::TestAppContext,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let work = std::thread::spawn(work);
    loop {
        cx.run_until_parked();
        if work.is_finished() {
            return work.join().unwrap();
        }
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
}

/// A remote server that answers 401 offers Sign in. Trek finds its sign-in, registers, opens
/// the browser and waits; once the browser comes back the row says who signed in, the tokens
/// are in the Keychain, and a session is handed `trek-mcp remote` in the server's place: the
/// agent's calls come to Trek, which makes them with the token no agent ever holds. A tool
/// switched off is neither listed nor called. Signed out, the server is handed over as it is.
#[test]
fn a_remote_server_is_signed_in_to_and_reaches_agents_through_trek() {
    use trek_app::settings_view::shown;
    use trek_app::workspace::McpSignIn;
    use trek_core::settings::McpServerConfig;
    let name = "signs-in";
    run(async move |cx| {
        let base = signing_in_server();
        let url = format!("{base}/mcp");
        let trek = common::open_with(cx, {
            let url = url.clone();
            move |s| s.tools.mcp_servers = vec![McpServerConfig::http(name, url, vec![])]
        });
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4400.)),
        );
        trek.render(cx);
        // The page checks it as it shows: the 401 makes its row say it needs a sign-in.
        trek.wait(cx, "the 401", |ws| {
            matches!(ws.mcp_checks.get(name), Some(McpCheck::NeedsSignIn(_)))
        })
        .await;
        trek.render(cx);
        shown::take();
        trek.render(cx);
        assert!(shown::take().iter().any(|t| t == "Needs sign-in"));
        trek.click(cx, "mcp-sign-in-0");
        trek.wait(cx, "the browser to be sent off", |ws| {
            matches!(ws.mcp_sign_ins.get(name), Some(McpSignIn::Waiting { .. }))
        })
        .await;
        trek.render(cx);
        assert!(
            trek.visible(cx, "mcp-sign-in-cancel-0"),
            "a way out while waiting"
        );
        assert!(
            shown::take()
                .iter()
                .any(|t| t == "Waiting for your browser")
        );
        let Some(McpSignIn::Waiting { url: page, .. }) =
            trek.read(cx, |ws, _| ws.mcp_sign_ins.get(name).cloned())
        else {
            unreachable!()
        };
        assert!(page.starts_with(&format!("{base}/authorize?")), "{page}");
        let query: std::collections::HashMap<String, String> = page
            .split_once('?')
            .unwrap()
            .1
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        assert_eq!(query["code_challenge_method"], "S256");
        assert!(query["redirect_uri"].starts_with("http%3A%2F%2F127.0.0.1%3A"));
        // The browser comes back to Trek's port with the code.
        let back = format!(
            "{}?code=the-code&state={}",
            query["redirect_uri"]
                .replace("%3A", ":")
                .replace("%2F", "/"),
            query["state"]
        );
        let came_back = off_thread(cx, move || {
            use std::io::{Read as _, Write as _};
            let (host, path) = back
                .strip_prefix("http://")
                .unwrap()
                .split_once('/')
                .unwrap();
            let mut sock = std::net::TcpStream::connect(host).unwrap();
            // In one write, as a browser sends its head.
            sock.write_all(
                format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
                    .as_bytes(),
            )
            .unwrap();
            let mut page = String::new();
            let _ = sock.read_to_string(&mut page);
            page
        })
        .await;
        assert!(came_back.contains("Signed in"), "{came_back}");
        trek.wait(cx, "the sign-in", |ws| {
            ws.settings.tools.mcp_servers[0].signed_in
                && matches!(ws.mcp_checks.get(name), Some(McpCheck::Works(_)))
        })
        .await;
        trek.render(cx);
        shown::take();
        trek.render(cx);
        let said = shown::take();
        assert!(
            said.iter().any(|t| t == "Connected")
                && said
                    .iter()
                    .any(|t| t == "as pat@example.com · 2 tools · search, delete_all"),
            "{said:?}"
        );
        assert!(trek.visible(cx, "mcp-sign-out-0") && !trek.visible(cx, "mcp-sign-in-0"));
        assert_eq!(
            trek.read(cx, |ws, _| ws.mcp_checks.get(name).cloned()),
            Some(McpCheck::Works(vec!["search".into(), "delete_all".into()]))
        );
        // What's kept is in the Keychain, and the settings file holds no token.
        let kept = secrets::mcp_sign_in(name).expect("kept");
        let token = serde_json::from_str::<serde_json::Value>(&kept).unwrap()["access"]
            .as_str()
            .unwrap()
            .to_string();
        let file = trek.read(cx, |ws, _| ws.settings.to_toml().unwrap());
        assert!(file.contains("signed_in = true") && !file.contains(&token));

        // A session gets Trek's own server in its place, with the session's channel and nothing
        // of the sign-in.
        let mock = trek_core::AgentId::Direct(trek_core::catalog::MOCK_PROVIDER.into());
        let (servers, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock, None));
        let key = key.expect("a channel");
        let mine = servers
            .iter()
            .find(|s| s.name == name)
            .expect("handed over");
        let McpTransport::Stdio { args, env, .. } = &mine.transport else {
            panic!("it goes through Trek: {mine:?}");
        };
        assert_eq!(args, &["remote".to_string(), name.to_string()]);
        assert!(env.iter().any(|(k, _)| k == trek_ipc::ENV_SESSION));
        assert!(!format!("{mine:?}").contains(&token));
        assert!(mine.tool_timeout_secs.is_some_and(|s| s >= 300));

        // The agent's requests, as `trek-mcp remote` passes them on (the session isn't in a
        // thread yet: an agent lists its tools as it starts).
        let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key));
        let ask = |method: &'static str, params: serde_json::Value| {
            let client = client.clone();
            move || client.call(method, &params)
        };
        let listed = off_thread(
            cx,
            ask("remote_tools", serde_json::json!({ "server": name })),
        )
        .await
        .unwrap();
        assert_eq!(listed["tools"].as_array().unwrap().len(), 2);
        assert_eq!(listed["tools"][0]["description"], "Find things");
        let called = off_thread(
            cx,
            ask(
                "remote_call",
                serde_json::json!({ "server": name, "name": "search", "arguments": { "q": "x" } }),
            ),
        )
        .await
        .unwrap();
        assert_eq!(called["content"][0]["text"], "called search");

        // Its tools, each with a switch: one turned off is no longer offered, nor called.
        trek.click(cx, "mcp-tools-0");
        trek.render(cx);
        assert!(trek.visible(cx, "mcp-tools-panel-0"));
        trek.click(cx, "mcp-tool-0-1");
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.tools.mcp_servers[0]
                .off_tools
                .clone()),
            ["delete_all"]
        );
        let listed = off_thread(
            cx,
            ask("remote_tools", serde_json::json!({ "server": name })),
        )
        .await
        .unwrap();
        assert_eq!(listed["tools"].as_array().unwrap().len(), 1);
        assert_eq!(listed["tools"][0]["name"], "search");
        let refused = off_thread(
            cx,
            ask(
                "remote_call",
                serde_json::json!({ "server": name, "name": "delete_all" }),
            ),
        )
        .await
        .unwrap_err();
        assert!(
            refused.contains("delete_all is switched off in Trek"),
            "{refused}"
        );
        let unknown = off_thread(
            cx,
            ask("remote_tools", serde_json::json!({ "server": "nope" })),
        )
        .await
        .unwrap_err();
        assert!(unknown.contains("isn't one of Trek's servers"), "{unknown}");
        trek.render(cx);
        shown::take();
        trek.render(cx);
        let said = shown::take();
        assert!(
            said.iter()
                .any(|t| t == "as pat@example.com · 2 tools, 1 off · search"),
            "{said:?}"
        );
        trek.click(cx, "mcp-tools-all-on-0");
        assert!(trek.read(cx, |ws, _| {
            ws.settings.tools.mcp_servers[0].off_tools.is_empty()
        }));

        // Signed out: the Keychain forgets it, and agents get the server as it is.
        trek.render(cx);
        trek.click(cx, "mcp-sign-out-0");
        trek.wait(cx, "the sign-out", |ws| {
            !ws.settings.tools.mcp_servers[0].signed_in
                && matches!(ws.mcp_checks.get(name), Some(McpCheck::NeedsSignIn(_)))
        })
        .await;
        trek.wait_until(cx, "the Keychain to forget it", |_, _| {
            secrets::mcp_sign_in(name).is_none()
        })
        .await;
        let (servers, _) = trek.update(cx, |ws, _| ws.session_mcp(&mock, None));
        let mine = servers.iter().find(|s| s.name == name).unwrap();
        assert_eq!(
            mine.transport,
            McpTransport::Http {
                url: url.clone(),
                headers: vec![]
            }
        );
        trek.render(cx);
        assert!(
            trek.visible(cx, "mcp-sign-in-0"),
            "Sign in is offered again"
        );
    });
}

/// A command with a tool switched off is started through `trek-mcp filter`, which leaves the
/// tool out; with every tool on it's started as it is. The well-known servers are offered until
/// they're added.
#[test]
fn a_commands_tools_can_be_switched_off_and_listed_servers_are_offered() {
    use trek_core::settings::McpServerConfig;
    let name = "tools-off";
    run(async move |cx| {
        let trek = common::open_with(cx, move |s| {
            let mut server =
                McpServerConfig::stdio(name, fake(), vec!["fake-mcp".into(), "ok".into()]);
            server.env.push(trek_core::settings::McpEnvVar {
                name: "FAKE_TOKEN".into(),
                value: "abc".into(),
                secret: false,
            });
            s.tools.mcp_servers = vec![server];
        });
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Connections), cx)
        });
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(6400.)),
        );
        trek.render(cx);
        // Opening its tools checks it: they're what the check finds.
        trek.click(cx, "mcp-tools-0");
        trek.wait(cx, "its tools", |ws| {
            matches!(ws.mcp_checks.get(name), Some(McpCheck::Works(_)))
        })
        .await;
        trek.render(cx);
        let Some(McpCheck::Works(tools)) = trek.read(cx, |ws, _| ws.mcp_checks.get(name).cloned())
        else {
            unreachable!()
        };
        let mock = trek_core::AgentId::Direct(trek_core::catalog::MOCK_PROVIDER.into());
        let handed = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            let (servers, _) = trek.update(cx, |ws, _| ws.session_mcp(&mock, None));
            servers.into_iter().find(|s| s.name == name).unwrap()
        };
        let plain = handed(&trek, cx);
        assert!(
            matches!(&plain.transport, McpTransport::Stdio { command, .. } if *command == fake())
        );
        trek.click(cx, "mcp-tool-0-0");
        let filtered = handed(&trek, cx);
        let McpTransport::Stdio { command, args, env } = &filtered.transport else {
            panic!("a command")
        };
        assert!(command.contains("trek-mcp"), "{command}");
        assert_eq!(
            args,
            &[
                "filter".to_string(),
                "--off".into(),
                tools[0].clone(),
                "--".into(),
                fake(),
                "fake-mcp".into(),
                "ok".into()
            ]
        );
        // Its own environment still reaches it; Trek's channel doesn't.
        assert_eq!(env, &[("FAKE_TOKEN".to_string(), "abc".to_string())]);
        trek.render(cx);
        trek.click(cx, "mcp-tool-0-0");
        assert_eq!(handed(&trek, cx), plain);

        // The listed servers, each with its Add, until one like it is there.
        assert!(trek.visible(cx, "mcp-listed-add-linear"));
        assert!(trek.visible(cx, "mcp-listed-add-github"));
        trek.update(cx, |ws, cx| {
            let mut linear = trek_core::mcp_catalog::at("https://mcp.linear.app/mcp")
                .unwrap()
                .server();
            // Off: nothing asks the real server from a test.
            linear.enabled = false;
            ws.settings.tools.mcp_servers.push(linear);
            ws.save_settings(cx);
        });
        trek.render(cx);
        trek.render(cx);
        assert!(!trek.visible(cx, "mcp-listed-add-linear"));
        assert!(trek.visible(cx, "mcp-listed-add-notion"));
        // The one added offers its sign-in on its row.
        assert!(trek.visible(cx, "mcp-sign-in-1"));
    });
}
