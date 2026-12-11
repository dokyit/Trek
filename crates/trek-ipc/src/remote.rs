//! A remote MCP server of the user's, called through Trek: the agent is handed `trek-mcp remote
//! <name>`, which passes the agent's `tools/list` and `tools/call` to the Trek that started it,
//! and Trek asks the server itself. So a server the user signed in to from Trek works in every
//! agent, none of them holds its token, and a tool switched off in Settings isn't offered.
//!
//! ```text
//! → {"id":1,"method":"remote_tools","params":{"server":"linear"}}
//! ← {"id":1,"result":{"tools":[{"name":"list_issues","description":"…","inputSchema":{…}}]}}
//! → {"id":2,"method":"remote_call","params":{"server":"linear","name":"list_issues","arguments":{…}}}
//! ← {"id":2,"result":{"content":[{"type":"text","text":"…"}],"isError":false}}
//! ```
//!
//! An answer too long for one frame (a page of a document, a picture) comes as a file made for
//! that call alone, `{"file":"<path>"}`, which `trek-mcp` reads and removes.

use serde_json::Value;

/// The server's tools, as it describes them, less the ones switched off.
pub const TOOLS: &str = "remote_tools";
/// One call to a tool of the server.
pub const CALL: &str = "remote_call";
/// Whether a bot may make one call to a server of the user's that runs as a command (`trek-mcp
/// filter --guard`): `{"server","name","arguments"}`. Trek answers once the owner has said on
/// its card (`{}`), or with why not as the error. The call itself goes to the server from the
/// filter, never through Trek.
pub const GUARD: &str = "remote_guard";

/// Whether `method` is one of these (a request Trek answers by asking the user's server).
pub fn is_method(method: &str) -> bool {
    method == TOOLS || method == CALL || method == GUARD
}

/// An answer that goes as a file rather than in the frame, when it's longer than this.
pub const INLINE_MAX: usize = crate::MAX_FRAME / 2;

/// How long an answer's file is kept for `trek-mcp` to read.
const STALE: std::time::Duration = std::time::Duration::from_secs(600);

/// What Trek answered: the answer itself, or the one in the file it names (read, then removed).
pub fn answer(result: Value) -> Result<Value, String> {
    let Some(path) = result.get("file").and_then(Value::as_str) else {
        return Ok(result);
    };
    let text = std::fs::read_to_string(path);
    let _ = std::fs::remove_file(path);
    let text = text.map_err(|e| format!("Trek's answer couldn't be read: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("Trek's answer isn't JSON: {e}"))
}

/// `result` as Trek sends it: as it is, or (longer than `INLINE_MAX`) written to a new file in
/// `dir` and named.
pub fn pack(result: Value, dir: &std::path::Path) -> Result<Value, String> {
    let text = result.to_string();
    if text.len() <= INLINE_MAX {
        return Ok(result);
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    // One never read (its `trek-mcp` went first) isn't left lying around.
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| at.elapsed().ok())
            .is_some_and(|age| age > STALE);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let random = crate::token().map_err(|e| e.to_string())?;
    let path = dir.join(format!("answer-{}.json", &random[..24]));
    write_private(&path, &text).map_err(|e| format!("The answer couldn't be passed on: {e}"))?;
    Ok(serde_json::json!({ "file": path }))
}

/// Write `text` to a new file only this user can read.
fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.open(path)?.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_long_answer_goes_as_a_file_and_comes_back_whole() {
        let dir = std::env::temp_dir().join(format!("trek-ipc-remote-{}", std::process::id()));
        let short = json!({ "content": [{ "type": "text", "text": "ok" }] });
        assert_eq!(pack(short.clone(), &dir).unwrap(), short);
        assert_eq!(answer(short.clone()).unwrap(), short);
        let long = json!({ "content": [{ "type": "text", "text": "é".repeat(crate::MAX_FRAME) }] });
        let packed = pack(long.clone(), &dir).unwrap();
        let path = std::path::PathBuf::from(packed["file"].as_str().unwrap());
        assert!(path.starts_with(&dir) && path.is_file());
        assert!(crate::encode(&packed).len() < 300);
        assert_eq!(answer(packed).unwrap(), long);
        assert!(!path.exists(), "read once, then gone");
        assert!(
            is_method(TOOLS) && is_method(CALL) && is_method(GUARD) && !is_method("delegate_task")
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
