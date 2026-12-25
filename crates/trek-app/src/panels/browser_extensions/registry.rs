//! Which extensions are installed (macOS), in `extensions.json` beside them: WebKit keeps an
//! extension's storage but not the list of what to load, nor what the user let it do. WebView2
//! keeps its own list (Windows), so there this file isn't written.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub id: String,
    /// A folder of the user's own (an unpacked extension being worked on), a copy of which runs;
    /// else the extension is in `<extensions dir>/<id>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    pub enabled: bool,
    /// Permissions and sites allowed when it asked later (optional ones), beyond those it was
    /// installed with.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed: Vec<String>,
    /// The user let it read other extensions' pages (the `scripting` permission), on the Install
    /// card or the Extensions page's row. Kept apart from `allowed` so the card's answer is the one
    /// that holds, and a yes from before this flag existed is asked for again.
    #[serde(default, skip_serializing_if = "is_false")]
    pub script_ok: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_sites: Vec<String>,
    /// Native messaging hosts (programs on the Mac) the user let it start, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_hosts: Vec<String>,
}

impl Installed {
    pub fn folder_in(&self, dir: &Path) -> PathBuf {
        self.folder.clone().unwrap_or_else(|| dir.join(&self.id))
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn file(dir: &Path) -> PathBuf {
    dir.join("extensions.json")
}

/// What's installed in `dir`, as far as the list can be read.
pub fn load(dir: &Path) -> Vec<Installed> {
    trek_core::unread_file::read_list(&file(dir), None, "your browser extensions")
}

pub fn save(dir: &Path, all: &[Installed]) {
    if let Err(e) = trek_core::unread_file::may_save(&file(dir)) {
        tracing::warn!("the browser extensions aren't saved: {e}");
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    let text = serde_json::to_string_pretty(all).unwrap_or_default();
    let tmp = file(dir).with_extension("json.tmp");
    if std::fs::write(&tmp, text).is_ok() {
        let _ = std::fs::rename(&tmp, file(dir));
    }
}

/// Change the list in `dir` with `f`, and save it.
pub fn update<R>(dir: &Path, f: impl FnOnce(&mut Vec<Installed>) -> R) -> R {
    let mut all = load(dir);
    let out = f(&mut all);
    save(dir, &all);
    out
}

/// The extensions taken out whose pages' own data is still to be cleared (`note_clearing`).
pub fn clearing(dir: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(dir.join(".clearing")).unwrap_or_default();
    text.lines().map(str::to_string).collect()
}

/// Note that what extension `id`'s pages kept is still to be cleared, or (`!on`) that it is;
/// whether it's noted.
pub fn note_clearing(dir: &Path, id: &str, on: bool) -> bool {
    let mut all = clearing(dir);
    all.retain(|e| e != id);
    if on {
        all.push(id.to_string());
    }
    let path = dir.join(".clearing");
    let saved = match all.is_empty() {
        true => std::fs::remove_file(&path),
        false => {
            let new = dir.join(".clearing.new");
            std::fs::write(&new, all.join("\n")).and_then(|()| std::fs::rename(&new, &path))
        }
    };
    match saved {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!("browser extensions: what's still to be cleared isn't noted: {e}");
            false
        }
        _ => true,
    }
}

/// Put `entry` in the list, in place of one with its id (keeping what that one was allowed).
pub fn put(all: &mut Vec<Installed>, mut entry: Installed) {
    if let Some(old) = all.iter_mut().find(|e| e.id == entry.id) {
        if entry.allowed.is_empty() {
            entry.allowed = std::mem::take(&mut old.allowed);
        }
        if entry.allowed_sites.is_empty() {
            entry.allowed_sites = std::mem::take(&mut old.allowed_sites);
        }
        if entry.allowed_hosts.is_empty() {
            entry.allowed_hosts = std::mem::take(&mut old.allowed_hosts);
        }
        *old = entry;
    } else {
        all.push(entry);
    }
}

/// Move the unpacked extension at `from` to `to`, in place of what was there.
pub fn replace_dir(from: &Path, to: &Path) -> Result<(), String> {
    if from == to {
        return Ok(());
    }
    let _ = std::fs::remove_dir_all(to);
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(from, to).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_still_to_be_cleared_is_remembered() {
        let dir = std::env::temp_dir().join(format!("trek-ext-clearing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for id in ["a", "b", "a"] {
            assert!(note_clearing(&dir, id, true));
        }
        assert_eq!(clearing(&dir), ["b", "a"]);
        note_clearing(&dir, "b", false);
        assert_eq!(clearing(&dir), ["a"]);
        note_clearing(&dir, "a", false);
        assert!(clearing(&dir).is_empty());
    }

    #[test]
    fn the_list_keeps_what_was_allowed_across_an_update() {
        let dir = std::env::temp_dir().join(format!("trek-ext-registry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load(&dir).is_empty());
        update(&dir, |all| {
            put(
                all,
                Installed {
                    id: "a".into(),
                    enabled: true,
                    allowed: vec!["tabs".into()],
                    ..Default::default()
                },
            );
            put(
                all,
                Installed {
                    id: "b".into(),
                    folder: Some("/src/b".into()),
                    ..Default::default()
                },
            );
        });
        // Installed again (an update): what it was allowed stays.
        update(&dir, |all| {
            put(
                all,
                Installed {
                    id: "a".into(),
                    enabled: true,
                    ..Default::default()
                },
            )
        });
        let all = load(&dir);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].allowed, ["tabs"]);
        assert_eq!(all[0].folder_in(&dir), dir.join("a"));
        assert_eq!(all[1].folder_in(&dir), PathBuf::from("/src/b"));
        assert!(!all[1].enabled);

        let (from, to) = (dir.join("in"), dir.join("out"));
        std::fs::create_dir_all(from.join("x")).unwrap();
        std::fs::create_dir_all(to.join("old")).unwrap();
        replace_dir(&from, &to).unwrap();
        assert!(to.join("x").is_dir() && !to.join("old").exists() && !from.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
