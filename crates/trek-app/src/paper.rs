//! Paper in Trek: what Trek asks Paper's own MCP server for itself. Its state for Settings ›
//! Connections (version, the file that's open, its tools), the frames a turn made with a
//! picture of each (`paper_card`), and what's selected, for the composer. The agent's own calls
//! go to Paper directly; these are Trek's, each in a short session of its own.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use trek_agents::mcp_check::HttpSession;
use trek_core::paper::{self, Paper};

/// One of Paper's tools, as its `tools/list` has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    /// It only reads (`annotations.readOnlyHint`).
    pub reads: bool,
}

/// Paper as Settings › Connections shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub found: Paper,
    /// Paper's version, as its server says it.
    pub version: Option<String>,
    /// The file in front in Paper.
    pub file: Option<String>,
    pub tools: Vec<Tool>,
    /// Why its details couldn't be read, though its server answered.
    pub problem: Option<String>,
}

impl Status {
    pub fn of(found: Paper) -> Self {
        Self {
            found,
            version: None,
            file: None,
            tools: vec![],
            problem: None,
        }
    }
}

/// Whether Trek may talk to the real Paper: not in an isolated run (a test, the verify app
/// without real agents), and not while a test says what's found.
pub fn reachable() -> bool {
    trek_core::paths::real_agents() && paper::forced().is_none()
}

/// A session with Paper's server, refused unless it says it's Paper's.
async fn open() -> Result<HttpSession, String> {
    if !reachable() {
        return Err("Paper isn't reached from this run.".into());
    }
    let session = HttpSession::open(paper::URL, &[]).await?;
    if session.server_name() != Some(paper::SERVER_INFO) {
        return Err("Something else answers where Paper's server lives.".into());
    }
    Ok(session)
}

/// A result's text parts, each read as JSON where it is JSON.
fn parts(content: &[Value]) -> Vec<Value> {
    content
        .iter()
        .filter_map(|c| c["text"].as_str())
        .filter_map(|t| serde_json::from_str::<Value>(t).ok())
        .collect()
}

/// The file a result says it acted on: `(id, name)`.
fn file_in(content: &[Value]) -> Option<(String, String)> {
    parts(content).into_iter().find_map(|v| {
        let file = v.get("file")?;
        Some((
            file.get("id")?.as_str()?.to_string(),
            file["name"].as_str().unwrap_or_default().to_string(),
        ))
    })
}

/// A result's own answer: its first JSON part that isn't the file it acted on.
fn answer(content: &[Value]) -> Option<Value> {
    parts(content).into_iter().find(|v| v.get("file").is_none())
}

/// Paper's state, with what its server says when it's up. Off the main thread.
pub async fn status() -> Status {
    let found = tokio::task::spawn_blocking(paper::found)
        .await
        .unwrap_or(Paper::NotInstalled);
    let mut status = Status::of(found);
    if found != Paper::Running || !reachable() {
        return status;
    }
    let details = async {
        let mut session = open().await?;
        status.version = session.server_version().map(str::to_string);
        let listed = session.request("tools/list", json!({})).await?;
        status.tools = listed["tools"]
            .as_array()
            .map(|tools| {
                tools
                    .iter()
                    .filter_map(|t| {
                        Some(Tool {
                            name: t["name"].as_str()?.to_string(),
                            reads: t["annotations"]["readOnlyHint"].as_bool() == Some(true),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        // No file open is no failure: Paper says so, and the row just has no file to name.
        if let Ok(info) = session.call("get_basic_info", json!({})).await {
            status.file = file_in(&info)
                .map(|(_, name)| name)
                .filter(|n| !n.is_empty());
        }
        session.close().await;
        Ok::<_, String>(())
    };
    if let Err(why) = details.await {
        status.problem = Some(why);
    }
    status
}

/// A frame (an artboard) in a Paper file, with Trek's own picture of it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Frame {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    /// Where Trek keeps its picture, once Paper has given one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shot: Option<String>,
}

/// The frames a turn's layers belong to, as Paper has them now.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Frames {
    pub file_id: String,
    pub file: String,
    pub page: Option<String>,
    pub frames: Vec<Frame>,
}

/// The most frames a card shows.
pub const MOST_FRAMES: usize = 6;

/// A node's whole numbers out of Paper's JSON (sizes come as numbers, or null when unmeasured).
fn whole(v: &Value) -> u32 {
    v.as_f64().map_or(0, |n| n.round().max(0.) as u32)
}

/// The page a top-level node is on, from its parent (`root_node_<page>`).
fn page_of(node: &Value) -> Option<String> {
    node["parentId"]
        .as_str()?
        .strip_prefix("root_node_")
        .filter(|p| !p.is_empty())
        .map(str::to_string)
}

/// What Paper says of `ids` now. A layer that has gone is left out: Paper answers for the
/// rest when asked for each by itself.
async fn nodes(session: &mut HttpSession, file: &str, ids: &[String]) -> Vec<Value> {
    if ids.is_empty() {
        return vec![];
    }
    let ask = |ids: &[String]| json!({ "fileId": file, "nodeIds": ids });
    let read = |content: Vec<Value>| -> Vec<Value> {
        answer(&content)
            .and_then(|a| a["nodes"].as_array().cloned())
            .unwrap_or_default()
    };
    match session.call("get_node_info", ask(ids)).await {
        Ok(content) => read(content),
        Err(_) => {
            let mut found = vec![];
            for id in ids.iter().take(24) {
                if let Ok(content) = session
                    .call("get_node_info", ask(std::slice::from_ref(id)))
                    .await
                {
                    found.extend(read(content));
                }
            }
            found
        }
    }
}

/// The frames the layers `touched` belong to, in the order they were first touched, each with a
/// picture saved under `dir` (Paper's own `get_screenshot`). `file` is the one the turn's calls
/// named; without it, the file in front in Paper. Off the main thread.
pub async fn frames(
    file: Option<String>,
    touched: &[String],
    dir: &Path,
) -> Result<Frames, String> {
    let mut session = open().await?;
    let (file_id, mut file_name) = match file {
        Some(id) => (id, String::new()),
        None => {
            let info = session.call("get_basic_info", json!({})).await?;
            file_in(&info).ok_or("Paper has no file open.")?
        }
    };
    let found = nodes(&mut session, &file_id, touched).await;
    // Each layer's frame: the artboard it's in, or itself when it sits on the page.
    let mut ids: Vec<String> = vec![];
    for node in &found {
        let frame = node["artboardId"]
            .as_str()
            .or_else(|| page_of(node).and(node["id"].as_str()));
        if let Some(frame) = frame {
            if !ids.iter().any(|id| id == frame) {
                ids.push(frame.to_string());
            }
        }
    }
    ids.truncate(MOST_FRAMES);
    let known = |id: &str| found.iter().find(|n| n["id"].as_str() == Some(id)).cloned();
    let unknown: Vec<String> = ids
        .iter()
        .filter(|id| known(id).is_none())
        .cloned()
        .collect();
    let more = nodes(&mut session, &file_id, &unknown).await;
    let mut out = Frames {
        file_id: file_id.clone(),
        ..Frames::default()
    };
    let _ = tokio::fs::create_dir_all(dir).await;
    for id in &ids {
        let Some(node) =
            known(id).or_else(|| more.iter().find(|n| n["id"].as_str() == Some(id)).cloned())
        else {
            continue;
        };
        if out.page.is_none() {
            out.page = page_of(&node);
        }
        let mut frame = Frame {
            id: id.clone(),
            name: node["name"].as_str().unwrap_or_default().to_string(),
            width: whole(&node["width"]),
            height: whole(&node["height"]),
            shot: None,
        };
        // About 480 px across: sharp at the card's size, small on disk.
        let scale = if frame.width == 0 {
            1.0
        } else {
            (480.0 / frame.width as f64).clamp(0.5, 2.0)
        };
        let shot = session
            .call(
                "get_screenshot",
                json!({ "fileId": file_id, "nodeId": id, "scale": (scale * 100.0).round() / 100.0 }),
            )
            .await;
        if let Ok(content) = shot {
            if file_name.is_empty() {
                file_name = file_in(&content).map(|(_, name)| name).unwrap_or_default();
            }
            frame.shot = save_picture(&content, dir, id).await;
        }
        out.frames.push(frame);
    }
    if file_name.is_empty() {
        if let Ok(info) = session
            .call("get_basic_info", json!({ "fileId": file_id }))
            .await
        {
            file_name = file_in(&info).map(|(_, name)| name).unwrap_or_default();
        }
    }
    out.file = file_name;
    session.close().await;
    Ok(out)
}

/// Save the image in a `get_screenshot` result under `dir`, named for `id` and the moment (a
/// later picture of the same frame is another file: a drawn image is kept by its path).
async fn save_picture(content: &[Value], dir: &Path, id: &str) -> Option<String> {
    use base64::Engine as _;
    let image = content.iter().find(|c| c["type"] == "image")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(image["data"].as_str()?)
        .ok()?;
    let ext = match image["mimeType"].as_str() {
        Some("image/png") => "png",
        Some("image/webp") => "webp",
        _ => "jpg",
    };
    let safe: String = id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let path = dir.join(format!("{safe}-{}.{ext}", crate::pr_card::now_ms()));
    tokio::fs::write(&path, bytes).await.ok()?;
    Some(path.display().to_string())
}

/// Where `thread`'s frame pictures are kept.
pub fn pictures_dir(thread: &str) -> PathBuf {
    trek_core::paths::data_dir().join("paper").join(thread)
}

/// What's open and selected in Paper, for a message: a note the agent reads in place of its
/// own first calls, and a picture of the selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// A Markdown file: the file, page, artboards, what's selected, and Paper's guide.
    pub note: PathBuf,
    /// A picture of the first thing selected.
    pub picture: Option<PathBuf>,
    /// "2 layers in Scratchpad", for the toast.
    pub summary: String,
}

/// One node as the note lists it: its name, kind (`kind` when Paper doesn't say) and size, then
/// its id for Paper's tools.
fn node_line(node: &Value, kind: &str) -> String {
    let name = node["name"].as_str().unwrap_or("Untitled");
    let kind = node["component"].as_str().unwrap_or(kind);
    let size = match (whole(&node["width"]), whole(&node["height"])) {
        (0, _) | (_, 0) => String::new(),
        (w, h) => format!(", {w} × {h}"),
    };
    let id = node["id"].as_str().unwrap_or_default();
    format!("- \"{name}\": {kind}{size} (id `{id}`)")
}

/// The note for `file`, `info` (Paper's `get_basic_info`), `selected` (its `get_selection`
/// nodes) and `guide`.
pub fn note(
    file: &(String, String),
    info: &Value,
    selected: &[Value],
    pictured: bool,
    guide: &str,
) -> String {
    let (file_id, file_name) = file;
    let mut out = format!(
        "# Paper: {file_name}\n\nWhat's open in Paper Desktop, read by Trek through Paper's own MCP server (`paper`) as this message was written. Start from it: there's no need to call get_basic_info, get_selection or get_guide first. If Paper shows something else by the time you work, what Paper says wins.\n\n- File: {file_name} (fileId `{file_id}`: pass it to Paper's tools)\n"
    );
    if let Some(page) = info["pageName"].as_str() {
        out.push_str(&format!(
            "- Page: {page} (pageId `{}`)\n",
            info["pageId"].as_str().unwrap_or_default()
        ));
    }
    let fonts: Vec<&str> = info["fontFamilies"]
        .as_array()
        .map(|f| f.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    if !fonts.is_empty() {
        out.push_str(&format!("- Fonts in the file: {}\n", fonts.join(", ")));
    }
    let artboards = info["artboards"].as_array().cloned().unwrap_or_default();
    out.push_str("\n## Artboards on this page\n\n");
    if artboards.is_empty() {
        out.push_str("None yet.\n");
    }
    for artboard in artboards.iter().take(40) {
        out.push_str(&node_line(artboard, "Artboard"));
        out.push('\n');
    }
    out.push_str("\n## Selected in Paper\n\n");
    if selected.is_empty() {
        out.push_str("Nothing is selected.\n");
    }
    for node in selected.iter().take(40) {
        out.push_str(&node_line(node, "Layer"));
        out.push('\n');
    }
    if pictured {
        out.push_str("\nA picture of the first selected layer is attached to the message.\n");
    }
    if !guide.trim().is_empty() {
        out.push_str(&format!(
            "\n## Paper's guide\n\nThis is what `get_guide({{ topic: \"{}\" }})` returns, already loaded for you.\n\n{}\n",
            paper::GUIDE_TOPIC,
            guide.trim()
        ));
    }
    out
}

/// The note's file name: "Paper - Scratchpad.md", with nothing a path can't hold.
fn note_name(file: &str) -> String {
    let safe: String = file
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect();
    match safe.trim().trim_matches('.') {
        "" => "Paper.md".to_string(),
        name => format!("Paper - {}.md", name.chars().take(60).collect::<String>()),
    }
}

/// "2 layers in Scratchpad" / "Scratchpad, nothing selected".
fn summary(file: &str, selected: usize) -> String {
    match selected {
        0 => format!("{file}, nothing selected"),
        1 => format!("1 layer in {file}"),
        n => format!("{n} layers in {file}"),
    }
}

/// Read what's open and selected in Paper and save it under `dir` for a message. Off the main
/// thread.
pub async fn selection(dir: &Path) -> Result<Selection, String> {
    let mut session = open().await?;
    let info = session.call("get_basic_info", json!({})).await?;
    let file = file_in(&info).ok_or("Open a file in Paper first.")?;
    let info = answer(&info).unwrap_or(Value::Null);
    let selected: Vec<Value> = session
        .call("get_selection", json!({}))
        .await
        .ok()
        .and_then(|c| answer(&c))
        .and_then(|a| a["selectedNodes"].as_array().cloned())
        .unwrap_or_default();
    // The guide is prose: the part that isn't the file it was asked in.
    let guide = session
        .call("get_guide", json!({ "topic": paper::GUIDE_TOPIC }))
        .await
        .ok()
        .and_then(|content| {
            content
                .iter()
                .filter_map(|c| c["text"].as_str())
                .filter(|t| serde_json::from_str::<Value>(t).is_err())
                .max_by_key(|t| t.len())
                .map(str::to_string)
        })
        .unwrap_or_default();
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| format!("Couldn't save it: {e}"))?;
    let mut picture = None;
    if let Some(id) = selected.first().and_then(|n| n["id"].as_str()) {
        if let Ok(content) = session
            .call("get_screenshot", json!({ "fileId": file.0, "nodeId": id }))
            .await
        {
            picture = save_picture(&content, dir, "paper-selection")
                .await
                .map(PathBuf::from);
        }
    }
    session.close().await;
    let text = note(&file, &info, &selected, picture.is_some(), &guide);
    // Named for the file, as its tile on the composer reads; in a folder of its own, so a later
    // one of the same file is another note.
    let folder = dir.join(format!("paper-{}", crate::attachments::timestamp()));
    tokio::fs::create_dir_all(&folder)
        .await
        .map_err(|e| format!("Couldn't save it: {e}"))?;
    let path = folder.join(note_name(&file.1));
    tokio::fs::write(&path, text)
        .await
        .map_err(|e| format!("Couldn't save it: {e}"))?;
    Ok(Selection {
        note: path,
        picture,
        summary: summary(&file.1, selected.len()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_names_the_file_the_selection_and_carries_the_guide() {
        let info = json!({
            "pageName": "Page 1", "pageId": "p-1-0", "fontFamilies": ["Inter"],
            "artboards": [{ "id": "6-0", "name": "Landing", "width": 1440, "height": 900 }],
        });
        let selected = [
            json!({ "id": "8-0", "name": "Title", "component": "Text", "width": 320.4, "height": null }),
        ];
        let file = ("01M8".to_string(), "Scratchpad".to_string());
        let text = note(
            &file,
            &info,
            &selected,
            true,
            "## Review Checkpoints\nLook twice.",
        );
        for wanted in [
            "# Paper: Scratchpad",
            "fileId `01M8`",
            "Page 1 (pageId `p-1-0`)",
            "Fonts in the file: Inter",
            "- \"Landing\": Artboard, 1440 × 900 (id `6-0`)",
            "- \"Title\": Text (id `8-0`)",
            "A picture of the first selected layer is attached",
            "get_guide({ topic: \"paper-mcp-instructions\" })",
            "Look twice.",
        ] {
            assert!(text.contains(wanted), "{wanted}\n{text}");
        }
        let empty = note(&file, &json!({}), &[], false, "");
        assert!(empty.contains("Nothing is selected.") && empty.contains("None yet."));
        assert!(!empty.contains("Paper's guide") && !empty.contains("A picture"));
        assert_eq!(summary("Scratchpad", 0), "Scratchpad, nothing selected");
        assert_eq!(summary("Scratchpad", 2), "2 layers in Scratchpad");
        assert_eq!(note_name("Scratchpad"), "Paper - Scratchpad.md");
        assert_eq!(note_name("a/b: c"), "Paper - a-b- c.md");
        assert_eq!(note_name(" .. "), "Paper.md");
    }

    #[test]
    fn a_result_gives_its_file_and_its_answer() {
        let content = [
            json!({ "type": "text", "text": r#"{"file":{"id":"01M8","name":"Scratchpad"},"contentHash":{}}"# }),
            json!({ "type": "text", "text": r#"{"nodes":[{"id":"6-0","parentId":"root_node_p-1-0","width":320.2}]}"# }),
        ];
        assert_eq!(
            file_in(&content),
            Some(("01M8".into(), "Scratchpad".into()))
        );
        let nodes = answer(&content).unwrap();
        assert_eq!(page_of(&nodes["nodes"][0]).as_deref(), Some("p-1-0"));
        assert_eq!(whole(&nodes["nodes"][0]["width"]), 320);
        assert_eq!(whole(&Value::Null), 0);
    }

    /// An isolated run never talks to the Paper on this computer.
    #[test]
    fn a_test_run_does_not_reach_paper() {
        assert!(!reachable());
    }
}
