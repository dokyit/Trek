//! Paper Desktop (paper.design), the design tool whose own MCP server Trek hands to agents:
//! finding it on this computer (its app, and its server by what it says it is, never by its
//! port alone), opening it, and reading its tools' calls and results into the words and frames
//! a transcript shows.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use trek_i18n::{Said, said};

/// Where Paper Desktop's MCP server listens: local, no login, up while a file is open in Paper.
pub const URL: &str = "http://127.0.0.1:29979/mcp";
const PORT: u16 = 29979;
/// The name Trek gives the server in a session.
pub const SERVER: &str = "paper";
/// What Paper's server calls itself in its answer to `initialize`.
pub const SERVER_INFO: &str = "paper-desktop";
/// Paper Desktop's bundle on a Mac.
pub const BUNDLE_ID: &str = "com.todesktop.2601167vjw8xe";
/// Where Paper is downloaded from.
pub const DOWNLOAD: &str = "https://paper.design/downloads";
/// Paper's own page about its MCP server.
pub const DOCS: &str = "https://paper.design/docs/mcp";
/// The guide Paper's server tells every agent to read before its other tools.
pub const GUIDE_TOPIC: &str = "paper-mcp-instructions";

/// Paper Desktop on this computer, as a session that starts now finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paper {
    /// No Paper app here, and nothing answers as its server.
    NotInstalled,
    /// Installed; its server doesn't answer: Paper is closed, or has no file open.
    Closed,
    /// Something answers where Paper's server lives, and it isn't Paper. Never handed over.
    Foreign,
    /// Paper's server answers, and says it's Paper's.
    Running,
}

/// 0: not forced; else a state + 1 (`force`).
static FORCED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

const STATES: [Paper; 4] = [
    Paper::NotInstalled,
    Paper::Closed,
    Paper::Foreign,
    Paper::Running,
];

/// Say what `found` answers from now on (`None`: look again), for a test or a check that can't
/// depend on what's installed where it runs.
pub fn force(state: Option<Paper>) {
    let n = state
        .and_then(|s| STATES.iter().position(|x| *x == s))
        .map_or(0, |i| i as u8 + 1);
    FORCED.store(n, std::sync::atomic::Ordering::Relaxed);
}

/// What `force` set, if anything.
pub fn forced() -> Option<Paper> {
    match FORCED.load(std::sync::atomic::Ordering::Relaxed) {
        0 => None,
        n => STATES.get(n as usize - 1).copied(),
    }
}

static LAST: std::sync::Mutex<Option<(Instant, Paper)>> = std::sync::Mutex::new(None);

/// Paper Desktop as it is now. Its server counts only when it answers an MCP `initialize` as
/// `paper-desktop`: another program on that port is `Foreign` and no session is handed it.
/// Asked when a session starts, so one begun while Paper is closed isn't handed a server its
/// agent would report as failed. A closed port refuses at once; a silent one costs half a
/// second at most. An isolated process (a test, the verify app without real agents) finds none:
/// what it shows mustn't depend on the machine. An answer is kept for two seconds: the context
/// card lists a session's servers each time it draws, and Paper shouldn't be knocked on that
/// often.
pub fn found() -> Paper {
    if let Some(forced) = forced() {
        return forced;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, found)) = *last
        && at.elapsed() < Duration::from_secs(2)
    {
        return found;
    }
    let found = look();
    *last = Some((Instant::now(), found));
    found
}

/// The last answer `found` gave, however old, without asking the machine: for a menu that
/// can't wait on a socket. `None` before anything has looked.
pub fn last() -> Option<Paper> {
    forced().or_else(|| {
        LAST.lock()
            .unwrap_or_else(|e| e.into_inner())
            .map(|(_, found)| found)
    })
}

/// Forget the kept answer: the next `found` looks again (after Open Paper, say).
pub fn look_again() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// `found`, asked of the machine.
fn look() -> Paper {
    if !crate::paths::real_agents() {
        return Paper::NotInstalled;
    }
    match knock(PORT) {
        Knock::Paper => Paper::Running,
        Knock::Other => Paper::Foreign,
        Knock::Nothing if app().is_some() => Paper::Closed,
        Knock::Nothing => Paper::NotInstalled,
    }
}

/// What answered on the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Knock {
    Nothing,
    Other,
    Paper,
}

/// Ask whatever listens on `port` of this computer who it is, as an MCP client would: one
/// `initialize`, read until its `serverInfo` has come. Plain sockets: this runs where a session
/// starts, outside any async runtime.
fn knock(port: u16) -> Knock {
    use std::io::{Read as _, Write as _};
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(150))
    else {
        return Knock::Nothing;
    };
    let wait = Some(Duration::from_millis(250));
    let _ = stream.set_read_timeout(wait);
    let _ = stream.set_write_timeout(wait);
    let body = format!(
        r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"Trek","version":"{}"}}}}}}"#,
        env!("CARGO_PKG_VERSION")
    );
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nAccept: application/json, text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return Knock::Other;
    }
    let started = Instant::now();
    let mut answer = Vec::new();
    let mut buf = [0u8; 4096];
    let mut name = None;
    // An event stream stays open after its answer: stop at the name, not at the end.
    while name.is_none()
        && answer.len() < 64 * 1024
        && started.elapsed() < Duration::from_millis(500)
    {
        match stream.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => answer.extend_from_slice(&buf[..n]),
        }
        name = server_name(&String::from_utf8_lossy(&answer));
    }
    let text = String::from_utf8_lossy(&answer);
    // Done with the session it opened for us: let the server drop it.
    if let Some(session) = header(&text, "mcp-session-id") {
        let session = session.to_string();
        std::thread::spawn(move || {
            if let Ok(mut s) =
                std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(150))
            {
                let _ = s.set_write_timeout(Some(Duration::from_millis(250)));
                let _ = s.write_all(
                    format!("DELETE /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nMcp-Session-Id: {session}\r\nConnection: close\r\n\r\n").as_bytes(),
                );
            }
        });
    }
    if name.as_deref() == Some(SERVER_INFO) {
        Knock::Paper
    } else {
        Knock::Other
    }
}

/// The `serverInfo.name` in an `initialize` answer, read from the raw reply (JSON, or an event
/// stream's `data:` line), once all of it has come.
fn server_name(reply: &str) -> Option<String> {
    let info = &reply[reply.find("\"serverInfo\"")?..];
    let name = &info[info.find("\"name\"")? + 6..];
    let name = name
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    Some(name[..name.find('"')?].to_string())
}

/// A response header's value, in any case.
fn header<'a>(reply: &'a str, name: &str) -> Option<&'a str> {
    reply
        .split("\r\n\r\n")
        .next()?
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
        })
        .filter(|v| !v.is_empty())
}

/// Paper Desktop's app on this computer, where its installer puts it.
pub fn app() -> Option<PathBuf> {
    let home = crate::paths::home();
    app_places(
        &home,
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .as_deref(),
    )
    .into_iter()
    .find(|place| is_paper(place))
}

/// Where Paper's installers put it: /Applications or the user's own on a Mac, the per-user
/// Programs folder on Windows, /opt on Linux.
fn app_places(home: &Path, local_app_data: Option<&Path>) -> Vec<PathBuf> {
    if cfg!(target_os = "macos") {
        vec![
            PathBuf::from("/Applications/Paper.app"),
            home.join("Applications/Paper.app"),
        ]
    } else if cfg!(windows) {
        local_app_data
            .map(|local| local.join("Programs").join("Paper").join("Paper.exe"))
            .into_iter()
            .collect()
    } else {
        vec![PathBuf::from("/opt/Paper/paper")]
    }
}

/// Whether `place` holds Paper: on a Mac a bundle with Paper's id (another app may be named
/// Paper too), elsewhere the program itself.
fn is_paper(place: &Path) -> bool {
    if cfg!(target_os = "macos") {
        plist::Value::from_file(place.join("Contents/Info.plist"))
            .ok()
            .and_then(|info| {
                info.as_dictionary()?
                    .get("CFBundleIdentifier")?
                    .as_string()
                    .map(|id| id == BUNDLE_ID)
            })
            .unwrap_or(false)
    } else {
        place.is_file()
    }
}

/// Start Paper Desktop (or bring it forward). The system's own launcher, so the app opens as
/// it does from the Dock or Start.
pub fn open() -> Result<(), Said> {
    look_again();
    let mut command = if cfg!(target_os = "macos") {
        let mut c = crate::procs::command("/usr/bin/open");
        c.args(["-b", BUNDLE_ID]);
        c
    } else {
        let Some(app) = app() else {
            return Err(said!("paper-not-installed"));
        };
        crate::procs::command(app)
    };
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string().into())
}

/// The link that opens `file` (at `page`) in Paper Desktop.
pub fn link(file: &str, page: Option<&str>) -> String {
    match page.filter(|p| !p.is_empty()) {
        Some(page) => format!("paper://file/{file}/{page}"),
        None => format!("paper://file/{file}"),
    }
}

// ---------- its tools, as a transcript reads them ----------

/// What a Paper tool does to the design, for how a turn's work is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    /// Reads the design, a file list, comments, the guide.
    Reads,
    /// Makes or changes frames on the canvas.
    Draws,
    /// Takes frames away.
    Deletes,
    /// Says the agent is done with the frames it worked on.
    Finishes,
    /// Files, folders, pages, tokens, comments, exports: changes that aren't frames.
    Other,
}

/// Paper's tools as of Paper 0.5 (`tools/list`): name, what it does.
const TOOLS: &[(&str, Does)] = &[
    ("get_guide", Does::Reads),
    ("get_basic_info", Does::Reads),
    ("get_selection", Does::Reads),
    ("get_node_info", Does::Reads),
    ("get_children", Does::Reads),
    ("get_tree_summary", Does::Reads),
    ("get_screenshot", Does::Reads),
    ("get_jsx", Does::Reads),
    ("get_computed_styles", Does::Reads),
    ("get_fill_image", Does::Reads),
    ("find_nodes", Does::Reads),
    ("get_font_family_info", Does::Reads),
    ("get_tokens", Does::Reads),
    ("list_resources", Does::Reads),
    ("list_comment_threads", Does::Reads),
    ("get_comment_thread", Does::Reads),
    ("list_comment_thread_authors", Does::Reads),
    ("create_artboard", Does::Draws),
    ("write_html", Does::Draws),
    ("update_styles", Does::Draws),
    ("set_text_content", Does::Draws),
    ("rename_nodes", Does::Draws),
    ("duplicate_nodes", Does::Draws),
    ("move_nodes", Does::Draws),
    ("delete_nodes", Does::Deletes),
    ("finish_working_on_nodes", Does::Finishes),
    ("open_file", Does::Other),
    ("create_file", Does::Other),
    ("create_folder", Does::Other),
    ("rename_resource", Does::Other),
    ("archive_resources", Does::Other),
    ("unarchive_resources", Does::Other),
    ("move_resources", Does::Other),
    ("create_page", Does::Other),
    ("update_pages", Does::Other),
    ("arrange_pages", Does::Other),
    ("set_comment_thread_status", Does::Other),
    ("create_tokens", Does::Other),
    ("set_tokens", Does::Other),
    ("export", Does::Other),
    ("export_combined_pdf", Does::Other),
];

/// The Paper tool a tool row titled `title` calls, named however the agent names MCP tools:
/// `mcp__paper__write_html` (Claude, Codex as Trek reports it), `paper_write_html` (OpenCode),
/// `paper.write_html`. Paper's names are everyday words (`export`, `open_file`), so a bare one
/// isn't taken for Paper's: the server's name has to be there.
pub fn tool(title: &str) -> Option<&str> {
    let title = title.trim();
    let rest = title.strip_prefix("mcp__").unwrap_or(title);
    let lower = rest.to_ascii_lowercase();
    let after = lower.strip_prefix(SERVER)?;
    let name = after.trim_start_matches(['_', '.', '/', ':', '-']);
    (name.len() < after.len() && !name.is_empty()).then(|| &rest[rest.len() - name.len()..])
}

/// Whether a tool row is a call to Paper.
pub fn is_tool(title: &str) -> bool {
    tool(title).is_some()
}

/// What a Paper tool row reads as ("Created an artboard in Paper"). A tool a later Paper adds
/// reads as "Used Paper" with its own name.
pub fn label(title: &str) -> Option<Said> {
    Some(match tool(title)? {
        "get_guide" => said!("paper-guide"),
        "get_basic_info" => said!("paper-file-info"),
        "get_selection" => said!("paper-selection"),
        "get_node_info" | "get_children" => said!("paper-layers"),
        "get_tree_summary" => said!("paper-tree"),
        "get_screenshot" => said!("paper-screenshot"),
        "get_jsx" => said!("paper-code"),
        "get_computed_styles" => said!("paper-styles"),
        "get_fill_image" => said!("paper-image"),
        "find_nodes" => said!("paper-find"),
        "get_font_family_info" => said!("paper-font"),
        "get_tokens" => said!("paper-tokens"),
        "list_resources" => said!("paper-files"),
        "list_comment_threads" => said!("paper-comments"),
        "get_comment_thread" => said!("paper-comment"),
        "list_comment_thread_authors" => said!("paper-commenters"),
        "create_artboard" => said!("paper-artboard"),
        "write_html" => said!("paper-draw"),
        "update_styles" => said!("paper-restyle"),
        "set_text_content" => said!("paper-text"),
        "rename_nodes" => said!("paper-rename-layers"),
        "duplicate_nodes" => said!("paper-duplicate"),
        "move_nodes" => said!("paper-move-layers"),
        "delete_nodes" => said!("paper-delete"),
        "finish_working_on_nodes" => said!("paper-finish"),
        "open_file" => said!("paper-open-file"),
        "create_file" => said!("paper-create-file"),
        "create_folder" => said!("paper-create-folder"),
        "rename_resource" => said!("paper-rename-file"),
        "archive_resources" => said!("paper-archive"),
        "unarchive_resources" => said!("paper-restore"),
        "move_resources" => said!("paper-move-files"),
        "create_page" => said!("paper-add-page"),
        "update_pages" => said!("paper-rename-pages"),
        "arrange_pages" => said!("paper-reorder-pages"),
        "set_comment_thread_status" => said!("paper-resolve-comment"),
        "create_tokens" => said!("paper-create-tokens"),
        "set_tokens" => said!("paper-change-tokens"),
        "export" => said!("paper-export"),
        "export_combined_pdf" => said!("paper-export-pdf"),
        name => said!("paper-other", tool = name.replace('_', " ")),
    })
}

/// What a Paper tool row does to the design.
pub fn does(title: &str) -> Option<Does> {
    let name = tool(title)?;
    Some(
        TOOLS
            .iter()
            .find(|(tool, _)| *tool == name)
            .map_or(Does::Other, |(_, does)| *does),
    )
}

/// What a call was about, in the user's words: the name it gave something, the topic it read,
/// the text it looked for. Never an id (Paper asks that node ids aren't shown), and never the
/// HTML or styles it wrote.
pub fn about(title: &str, detail: &str) -> String {
    let Ok(Value::Object(args)) = serde_json::from_str::<Value>(detail.trim()) else {
        return String::new();
    };
    let said = |key: &str| args.get(key).and_then(Value::as_str).map(str::trim);
    match tool(title) {
        // The one guide every session reads says nothing by its topic.
        Some("get_guide") => said("topic")
            .filter(|t| *t != GUIDE_TOPIC)
            .map(|t| t.replace('-', " ")),
        Some("get_font_family_info") => args.get("familyNames").and_then(|names| {
            let names: Vec<&str> = names.as_array()?.iter().filter_map(Value::as_str).collect();
            (!names.is_empty()).then(|| names.join(", "))
        }),
        _ => ["name", "textValue", "search"]
            .into_iter()
            .find_map(said)
            .map(str::to_string),
    }
    .filter(|s| !s.is_empty())
    .unwrap_or_default()
}

/// The JSON values in a tool's output: Paper answers with several text parts, each one JSON
/// (the file it acted on, then the result), which an agent hands on one after another.
fn values(output: &str) -> Vec<Value> {
    serde_json::Deserializer::from_str(output)
        .into_iter::<Value>()
        .map_while(Result::ok)
        .collect()
}

/// The file a call acted on, as every Paper result starts by saying: `(id, name)`.
pub fn file_of(output: &str) -> Option<(String, String)> {
    values(output).into_iter().find_map(|v| {
        let file = v.get("file")?;
        Some((
            file.get("id")?.as_str()?.to_string(),
            file.get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        ))
    })
}

/// The file a call was aimed at, from its arguments.
pub fn file_asked(detail: &str) -> Option<String> {
    serde_json::from_str::<Value>(detail.trim())
        .ok()?
        .get("fileId")?
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

/// The layers a finished call made, changed or removed, by id: what its arguments named and
/// what its result says it created. Trek asks Paper which frames they belong to.
pub fn touched(title: &str, detail: &str, output: &str) -> Vec<String> {
    let Some(name) = tool(title) else {
        return vec![];
    };
    let args: Value = serde_json::from_str(detail.trim()).unwrap_or(Value::Null);
    let results = values(output);
    let mut ids: Vec<String> = vec![];
    let mut add = |v: Option<&Value>| {
        if let Some(id) = v.and_then(Value::as_str).filter(|id| !id.is_empty()) {
            if !ids.iter().any(|x| x == id) {
                ids.push(id.to_string());
            }
        }
    };
    let each = |v: &Value, key: &str| -> Vec<Value> {
        v.get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    match name {
        "create_artboard" => {
            for r in &results {
                if r.get("file").is_none() {
                    add(r.get("id"));
                }
            }
        }
        "write_html" => {
            add(args.get("targetNodeId"));
            for r in &results {
                for node in each(r, "createdNodes") {
                    add(node.get("id"));
                }
            }
        }
        "set_text_content" | "rename_nodes" => {
            for update in each(&args, "updates") {
                add(update.get("nodeId"));
            }
        }
        "update_styles" => {
            for update in each(&args, "updates") {
                for id in each(&update, "nodeIds") {
                    add(Some(&id));
                }
            }
        }
        "move_nodes" => {
            for m in each(&args, "moves") {
                add(m.get("nodeId"));
            }
        }
        "duplicate_nodes" => {
            for r in &results {
                for key in ["duplicatedNodes", "nodes", "duplicates"] {
                    for node in each(r, key) {
                        add(node
                            .get("newId")
                            .or(node.get("id"))
                            .or(node.get("newNodeId")));
                    }
                }
            }
            // Its result's shape isn't promised: the originals' frames are redrawn too.
            for node in each(&args, "nodes") {
                add(node.get("id"));
            }
        }
        "delete_nodes" | "finish_working_on_nodes" => {
            for id in each(&args, "nodeIds") {
                add(Some(&id));
            }
        }
        _ => {}
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};

    /// A server on a free local port that answers one request with `reply`, then closes.
    fn serve(reply: &'static str) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(2) {
                let Ok(mut stream) = stream else { continue };
                let mut buf = [0u8; 2048];
                let _ = stream.read(&mut buf);
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        port
    }

    #[test]
    fn only_a_server_that_says_it_is_paper_counts_as_paper() {
        let paper = serve(
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\nmcp-session-id: abc\r\n\r\nevent: message\ndata: {\"result\":{\"protocolVersion\":\"2025-06-18\",\"capabilities\":{\"tools\":{}},\"serverInfo\":{\"name\":\"paper-desktop\",\"version\":\"0.5.19\"}},\"jsonrpc\":\"2.0\",\"id\":1}\n\n",
        );
        assert_eq!(knock(paper), Knock::Paper);
        // Another MCP server that took the port, a dev server, and a port nobody has.
        let other = serve(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\r\n{\"result\":{\"serverInfo\":{\"name\":\"something-else\",\"version\":\"1\"}},\"jsonrpc\":\"2.0\",\"id\":1}",
        );
        assert_eq!(knock(other), Knock::Other);
        let web = serve("HTTP/1.1 404 Not Found\r\ncontent-length: 9\r\n\r\nNot Found");
        assert_eq!(knock(web), Knock::Other);
        let free = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        assert_eq!(knock(free), Knock::Nothing);
    }

    #[test]
    fn a_forced_state_is_what_is_found() {
        // Unforced, a test process (isolated) finds no Paper whatever this computer has.
        for state in STATES {
            force(Some(state));
            assert_eq!(found(), state);
        }
        force(None);
        assert_eq!(forced(), None);
    }

    #[test]
    fn a_mac_app_counts_by_its_bundle_id_not_its_name() {
        if !cfg!(target_os = "macos") {
            return;
        }
        let dir = std::env::temp_dir().join(format!("trek-paper-app-{}", std::process::id()));
        let write = |name: &str, id: &str| {
            let app = dir.join(name);
            std::fs::create_dir_all(app.join("Contents")).unwrap();
            std::fs::write(
                app.join("Contents/Info.plist"),
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleIdentifier</key><string>{id}</string></dict></plist>"
                ),
            )
            .unwrap();
            app
        };
        assert!(is_paper(&write("Paper.app", BUNDLE_ID)));
        assert!(!is_paper(&write("Other/Paper.app", "com.example.paper")));
        assert!(!is_paper(&dir.join("Missing.app")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_row_is_papers_only_with_its_servers_name() {
        assert_eq!(tool("mcp__paper__write_html"), Some("write_html"));
        assert_eq!(tool("paper_get_basic_info"), Some("get_basic_info"));
        assert_eq!(tool("paper.export"), Some("export"));
        assert_eq!(tool("mcp__Paper__get_guide"), Some("get_guide"));
        // Everyday names: not Paper's without its server, nor another server's.
        assert_eq!(tool("export"), None);
        assert_eq!(tool("mcp__figma__get_screenshot"), None);
        assert_eq!(tool("mcp__paperclip__send"), None);
        assert_eq!(tool("paper"), None);
        assert_eq!(
            label("mcp__paper__create_artboard").as_deref(),
            Some("Created an artboard in Paper")
        );
        assert_eq!(
            label("mcp__paper__make_gradient").as_deref(),
            Some("Used Paper: make gradient"),
            "a tool a later Paper adds"
        );
        assert_eq!(does("mcp__paper__write_html"), Some(Does::Draws));
        assert_eq!(does("mcp__paper__get_jsx"), Some(Does::Reads));
        assert_eq!(does("Read"), None);
    }

    #[test]
    fn every_tool_is_named_once() {
        for (i, (name, _)) in TOOLS.iter().enumerate() {
            assert!(!TOOLS[..i].iter().any(|(n, _)| n == name), "{name} twice");
            let label = label(&format!("mcp__paper__{name}")).unwrap();
            assert!(!label.starts_with("Used Paper:"), "{name} has no label");
        }
    }

    #[test]
    fn a_row_says_what_it_was_about_without_ids() {
        let t = "mcp__paper__create_artboard";
        assert_eq!(
            about(
                t,
                r#"{"fileId":"01M8","name":"Landing","styles":{"width":"1440px"}}"#
            ),
            "Landing"
        );
        assert_eq!(
            about(
                "mcp__paper__get_guide",
                r#"{"topic":"paper-mcp-instructions"}"#
            ),
            ""
        );
        assert_eq!(
            about("mcp__paper__get_guide", r#"{"topic":"image-generation"}"#),
            "image generation"
        );
        assert_eq!(
            about(
                "mcp__paper__write_html",
                r#"{"fileId":"01M8","targetNodeId":"6-0","mode":"insert-children","html":"<div>Hi</div>"}"#
            ),
            ""
        );
        assert_eq!(
            about(
                "mcp__paper__get_font_family_info",
                r#"{"fileId":"f","familyNames":["Inter","Geist"]}"#
            ),
            "Inter, Geist"
        );
    }

    const FILE: &str =
        r#"{"file":{"id":"01M8T4","name":"Scratchpad"},"contentHash":{"tokens":"811c"}}"#;

    #[test]
    fn results_say_which_file_and_which_layers() {
        let made = format!(
            "{FILE}\n{}",
            r#"{"id":"6-0","name":"Trek probe","worldX":-160,"worldY":-100,"width":320,"height":200}"#
        );
        assert_eq!(
            file_of(&made),
            Some(("01M8T4".to_string(), "Scratchpad".to_string()))
        );
        assert_eq!(
            touched(
                "mcp__paper__create_artboard",
                r#"{"name":"Trek probe"}"#,
                &made
            ),
            ["6-0"]
        );
        let wrote = format!(
            "{FILE}{}",
            r#"{"createdNodes":[{"id":"7-0","name":"Frame"},{"id":"8-0","name":"Hello"}]}"#
        );
        assert_eq!(
            touched(
                "mcp__paper__write_html",
                r#"{"fileId":"01M8T4","targetNodeId":"6-0","mode":"insert-children","html":"<p>Hello</p>"}"#,
                &wrote
            ),
            ["6-0", "7-0", "8-0"]
        );
        assert_eq!(
            touched(
                "mcp__paper__update_styles",
                r#"{"fileId":"f","updates":[{"nodeIds":["7-0","8-0"],"styles":{"color":"red"}},{"nodeIds":["7-0"],"styles":{}}]}"#,
                FILE
            ),
            ["7-0", "8-0"]
        );
        assert_eq!(
            touched(
                "mcp__paper__delete_nodes",
                r#"{"fileId":"f","nodeIds":["6-0"]}"#,
                FILE
            ),
            ["6-0"]
        );
        assert_eq!(
            file_asked(r#"{"fileId":"01M8T4","nodeIds":[]}"#).as_deref(),
            Some("01M8T4")
        );
        // A read names nothing to redraw; nor does another server's tool.
        assert!(touched("mcp__paper__get_basic_info", "{}", FILE).is_empty());
        assert!(touched("mcp__figma__write_html", r#"{"targetNodeId":"1"}"#, "").is_empty());
        assert_eq!(file_of("OK"), None);
    }

    #[test]
    fn links_open_the_file_in_paper() {
        assert_eq!(link("01M8T4", Some("p-1-0")), "paper://file/01M8T4/p-1-0");
        assert_eq!(link("01M8T4", None), "paper://file/01M8T4");
    }
}
