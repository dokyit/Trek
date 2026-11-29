//! Google suspends personal accounts whose sign-in other software reads (docs/google-agents.md).
//! This walks every crate, so it lives with trek-parity, which already reads them all and runs on
//! every change.

use std::path::Path;

/// No code of Trek's names a file Google keeps a sign-in in, so none reads, copies or sends
/// one. Only this test names them.
#[test]
fn no_code_reads_googles_sign_in_files() {
    let forbidden = [
        ["oauth", "_creds"].concat(),
        ["google", "_accounts.json"].concat(),
        ["mcp-oauth", "-tokens"].concat(),
        ["application", "_default_credentials"].concat(),
        ["gemini-credentials", ".json"].concat(),
        ["antigravity", "/credentials"].concat(),
    ];
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = vec![];
    let mut dirs = vec![crates];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p.is_dir() {
                if !matches!(name.as_str(), "target" | "node_modules" | ".git") {
                    dirs.push(p);
                }
            } else if matches!(
                p.extension().and_then(|x| x.to_str()),
                Some("rs" | "swift" | "ts" | "js" | "toml" | "json")
            ) && let Ok(text) = std::fs::read_to_string(&p)
            {
                for f in &forbidden {
                    if text.contains(f.as_str()) {
                        found.push(format!("{} names {f}", p.display()));
                    }
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}
