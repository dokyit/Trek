//! Chrome APIs WebKit's extensions lack, made from what WebKit has or answered by Trek, for the
//! extensions Trek unpacked (macOS). WebKit runs an extension's background as it is, and a
//! background that touches an API WebKit doesn't have stops there (Grammarly at
//! `chrome.storage.managed`, Bitwarden and 1Password at `chrome.notifications`, Privacy Badger at
//! `chrome.webRequest.OnBeforeSendHeadersOptions`). So before WebKit reads one, Trek puts a
//! script of its own (`trek-shim.js`, [`SHIM`]) in front of its background (an MV3 service
//! worker is started by a wrapper beside it, `trek-background.js`, that imports the shim by its
//! version, then the extension's own worker; a `scripts` list starts with it) and of each of its
//! pages, adds `nativeMessaging` to its permissions for Trek's own channel (`bridge`), and, when
//! it has DevTools panels, writes Trek's page to show them in ([`DEVTOOLS_FILE`]).
//!
//! What the shim adds is listed in `trek-shim.js` itself: constants and events made from what
//! WebKit has, fixes to what WebKit hands extensions (an iframe's request typed `main_frame`, a
//! sender without an `origin`), and the APIs Trek answers over its channel (`notifications`,
//! `offscreen`, `identity.launchWebAuthFlow`, `idle`, `downloads`, `sidePanel`) or answers
//! honestly as not changeable here (`privacy`), `permissions` for the names WebKit throws at,
//! which cookie changed (`cookies.onChanged`), and a worker's `WebSocket`, which stops the whole
//! extension in WebKit ([`SOCKETS_FILE`]). A folder of the user's own (an unpacked extension they
//! develop) is never changed: a copy of it is ([`copy`]).

use serde_json::Value;
use std::path::{Component, Path};

/// The shim's file, beside the background it runs before.
pub const SHIM_FILE: &str = "trek-shim.js";
/// The MV3 wrapper that starts the shim and then the extension's own service worker.
pub const WRAPPER_FILE: &str = "trek-background.js";

/// The shim (see the module's notes, and the file itself). Plain script: it runs as a classic
/// worker's first `importScripts`, an ES module's first import, an MV2 background's first script,
/// or an extension page's first `<script>`. `GUARD` goes before it: a worker has it from here.
pub const SHIM: &str = concat!(include_str!("trek-guard.js"), include_str!("trek-shim.js"));
/// What every page of an extension's runs before anything else (`webkit::guard`).
pub const GUARD: &str = include_str!("trek-guard.js");

/// The permission the shim needs for Trek's own channel (`runtime.sendNativeMessage` to
/// `dev.trek.browser`, see `bridge`), added to an extension that didn't ask for it.
pub const BRIDGE_PERMISSION: &str = "nativeMessaging";
/// The manifest key that lists what Trek added (`BRIDGE_PERMISSION`), so the Extensions page
/// still says only what the extension itself asked for.
pub const ADDED_KEY: &str = "trek_added_permissions";
/// What an extension page gets as its first script (`page_tag`, with the shim's version).
const PAGE_TAG_START: &str = "<script src=\"/trek-shim.js";

/// Trek's page for an extension's DevTools panels (in its folder, so it is one of its pages).
pub const DEVTOOLS_FILE: &str = "trek-devtools.html";

/// Trek's page for the WebSockets of an extension's background (in its folder, for the same
/// reason), and its script: WebKit can't open one from a worker (`trek-shim.js`).
pub const SOCKETS_FILE: &str = "trek-sockets.html";
const SOCKETS_JS: &str = include_str!("trek-sockets.js");

fn sockets_files() -> [(String, String); 2] {
    let page = format!(
        "<!doctype html>\n<html><head>{}<meta charset=\"utf-8\"><title>Sockets</title></head>\
         <body><script src=\"/trek-sockets.js?v={}\"></script></body></html>\n",
        page_tag(),
        version()
    );
    [
        (SOCKETS_FILE.to_string(), page),
        ("trek-sockets.js".to_string(), SOCKETS_JS.to_string()),
    ]
}

/// What starts the DevTools page inside Trek's: the inspected tab is the one in front.
const DEVTOOLS_JS: &str = r#"// Added by Trek: runs the extension's DevTools page for the tab in front (see trek-shim.js).
chrome.tabs.query({ active: true, lastFocusedWindow: true }).then(([tab]) => {
  const page = document.body.dataset.page;
  document.title = `${chrome.runtime.getManifest().name}: ${tab ? tab.title || tab.url : 'no tab'}`;
  if (!tab) { document.getElementById('trek-devtools-panels').textContent = 'Open a page in the Browser first.'; return; }
  const frame = document.createElement('iframe');
  frame.hidden = true;
  frame.src = `/${page.replace(/^\//, '')}${page.includes('?') ? '&' : '?'}trek_tab=${tab.id}`;
  document.body.appendChild(frame);
});
"#;

fn devtools_host(page: &str) -> String {
    let page = page.replace(['"', '<', '>', '&'], "");
    format!(
        "<!doctype html>\n<html><head>{}<meta charset=\"utf-8\"><title>DevTools</title>\n<style>\n\
         :root {{ color-scheme: light dark; font: 12px -apple-system, sans-serif; }}\n\
         body {{ margin: 0; height: 100vh; display: flex; flex-direction: column; }}\n\
         #trek-devtools-tabs {{ display: flex; gap: 2px; padding: 4px 6px; border-bottom: 1px solid rgba(128,128,128,.3); }}\n\
         #trek-devtools-tabs button {{ font: inherit; border: 0; background: none; padding: 4px 10px; border-radius: 5px; color: inherit; }}\n\
         #trek-devtools-tabs button[aria-selected=true] {{ background: rgba(128,128,128,.22); }}\n\
         #trek-devtools-panels {{ flex: 1; position: relative; }}\n\
         #trek-devtools-panels iframe {{ position: absolute; inset: 0; width: 100%; height: 100%; border: 0; }}\n\
         </style></head>\n<body data-page=\"{page}\"><div id=\"trek-devtools-tabs\"></div>\
         <div id=\"trek-devtools-panels\"></div><script src=\"/trek-devtools.js\"></script></body></html>\n",
        page_tag()
    )
}

/// The shim's version: a hash of it (and of the script beside it, [`SOCKETS_JS`]). Its address carries it (`trek-shim.js?v=…`) because WebKit
/// keeps a background's imported scripts from its first run, fetching them again only when the
/// background's own script changes: the wrapper (or page) naming a new version is that change.
pub fn version() -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for b in SHIM.bytes().chain(SOCKETS_JS.bytes()) {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

/// The shim's file name with its version, as a script names it.
fn shim_ref() -> String {
    format!("{SHIM_FILE}?v={}", version())
}

fn page_tag() -> String {
    format!("<script src=\"/{}\"></script>", shim_ref())
}

/// What [`patch`] does to a manifest: the files to write beside it (path in the folder, text),
/// and the manifest as it should be, when it changes.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub files: Vec<(String, String)>,
    pub manifest: Option<Value>,
}

/// The shim's place for `manifest`'s background (see the module's notes), with the shim at the
/// folder's root for its pages, and Trek's channel among its permissions.
pub fn plan(manifest: &Value) -> Plan {
    if !manifest.is_object() {
        return Plan::default();
    }
    let mut plan = background_plan(manifest);
    if !plan.files.iter().any(|(f, _)| f == SHIM_FILE) {
        plan.files.push((SHIM_FILE.to_string(), SHIM.to_string()));
    }
    // Beside `scripts` a worker isn't run (`background_plan`), and those have a page's sockets.
    let background = &manifest["background"];
    if background["service_worker"].is_string() && !background["scripts"].is_array() {
        plan.files.extend(sockets_files());
    }
    // An extension with DevTools panels gets Trek's page to show them in (`trek-shim.js`'s
    // `chrome.devtools`).
    if let Some(page) = manifest["devtools_page"].as_str() {
        plan.files
            .push((DEVTOOLS_FILE.to_string(), devtools_host(page)));
        plan.files
            .push(("trek-devtools.js".to_string(), DEVTOOLS_JS.to_string()));
    }
    let base = plan.manifest.as_ref().unwrap_or(manifest);
    let has = |list: &Value| {
        list.as_array()
            .is_some_and(|a| a.iter().any(|p| p.as_str() == Some(BRIDGE_PERMISSION)))
    };
    if !has(&base["permissions"]) {
        let mut patched = base.clone();
        match patched["permissions"].as_array_mut() {
            Some(list) => list.push(Value::String(BRIDGE_PERMISSION.into())),
            None => patched["permissions"] = Value::Array(vec![BRIDGE_PERMISSION.into()]),
        }
        // Asked for later (`optional_permissions`), it was the extension's own wish: not added.
        if !has(&base["optional_permissions"]) {
            match patched[ADDED_KEY].as_array_mut() {
                Some(list) => list.push(Value::String(BRIDGE_PERMISSION.into())),
                None => patched[ADDED_KEY] = Value::Array(vec![BRIDGE_PERMISSION.into()]),
            }
        }
        plan.manifest = Some(patched);
    }
    plan
}

/// The shim in front of `manifest`'s background (see the module's notes); nothing for an
/// extension without a script background (a background page, or none).
fn background_plan(manifest: &Value) -> Plan {
    // A manifest with both (Firefox's `scripts` beside Chrome's worker, as Privacy Badger has):
    // WebKit runs the scripts, so the shim goes in front of those.
    let background = &manifest["background"];
    if background["service_worker"].is_string() && background["scripts"].is_array() {
        let mut only = manifest.clone();
        if let Some(b) = only["background"].as_object_mut() {
            b.remove("service_worker");
        }
        let plan = background_plan(&only);
        // Its own wish for the worker (`preferred_environment`) would run that without the shim.
        let picks = background.get("preferred_environment").is_some();
        return Plan {
            files: plan.files,
            manifest: plan.manifest.or(picks.then_some(only)).map(|mut m| {
                m["background"]["service_worker"] = background["service_worker"].clone();
                if let Some(b) = m["background"].as_object_mut() {
                    b.remove("preferred_environment");
                }
                m
            }),
        };
    }
    if let Some(worker) = background["service_worker"].as_str() {
        let lead = if worker.starts_with('/') { "/" } else { "" };
        let path = worker.trim_start_matches('/');
        let (dir, name) = match path.rsplit_once('/') {
            Some((dir, name)) => (format!("{dir}/"), name),
            None => (String::new(), path),
        };
        let mut files = vec![(format!("{dir}{SHIM_FILE}"), SHIM.to_string())];
        // Already started by Trek's wrapper: only the shim is brought up to date.
        if name == WRAPPER_FILE {
            return Plan {
                files,
                manifest: None,
            };
        }
        let module = background["type"].as_str() == Some("module");
        // Beside the worker, so what it imports (or `importScripts`) resolves as it did.
        let wrapper = if module {
            let name = Value::String(format!("./{name}"));
            format!("import './{}';\nimport {name};\n", shim_ref())
        } else {
            format!(
                "importScripts('{}', {});\n",
                shim_ref(),
                Value::String(name.to_string())
            )
        };
        files.push((format!("{dir}{WRAPPER_FILE}"), wrapper));
        let mut patched = manifest.clone();
        patched["background"]["service_worker"] =
            Value::String(format!("{lead}{dir}{WRAPPER_FILE}"));
        return Plan {
            files,
            manifest: Some(patched),
        };
    }
    if let Some(scripts) = background["scripts"].as_array() {
        let files = vec![(SHIM_FILE.to_string(), SHIM.to_string())];
        let first = scripts.first().and_then(Value::as_str);
        if first.is_some_and(|s| s.strip_prefix('/').unwrap_or(s) == SHIM_FILE) {
            return Plan {
                files,
                manifest: None,
            };
        }
        let mut patched = manifest.clone();
        let mut list = vec![Value::String(SHIM_FILE.to_string())];
        list.extend(scripts.iter().cloned());
        patched["background"]["scripts"] = Value::Array(list);
        return Plan {
            files,
            manifest: Some(patched),
        };
    }
    Plan::default()
}

/// Whether the background of the extension in `folder` (one Trek unpacked and patched) tells
/// Trek that it runs: a worker does, started by Trek's wrapper.
pub fn says_it_runs(folder: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(folder.join("manifest.json")) else {
        return false;
    };
    let manifest: Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    let background = &manifest["background"];
    let worker = background["service_worker"].as_str().unwrap_or("");
    !background["scripts"].is_array() && worker.rsplit('/').next() == Some(WRAPPER_FILE)
}

/// Whether the extension in `folder` may run at all: why not, for one that names a background
/// outside its folder (`patch` writes beside it), that asks to run inside other extensions'
/// pages (Chrome doesn't take such a script either), or that has a translation say what it asks
/// for (`WORDS`).
pub fn allowed(folder: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(folder.join("manifest.json")).unwrap_or_default();
    // One that doesn't parse is WebKit's to say so of.
    let manifest: Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap_or_default();
    fits(&manifest)
}

/// Take out of a package just unpacked what only Trek puts there: a list of what Trek added to
/// its manifest (`ADDED_KEY`), and a worker by the name of Trek's own, which would pass for one
/// that starts with the shim (`background_plan`).
pub fn forget_added(folder: &Path) -> Result<(), String> {
    let path = folder.join("manifest.json");
    // (One that's missing or doesn't parse is said so of when it's read.)
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(());
    };
    let manifest = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'));
    let Ok(mut manifest) = manifest else {
        return Ok(());
    };
    let mut changed = manifest
        .as_object_mut()
        .is_some_and(|m| m.remove(ADDED_KEY).is_some());
    let worker = manifest["background"]["service_worker"]
        .as_str()
        .unwrap_or("");
    if let Some(dir) = worker.strip_suffix(WRAPPER_FILE)
        && (dir.is_empty() || dir.ends_with('/'))
    {
        let own = format!("{dir}own-{WRAPPER_FILE}");
        let at = |path: &str| folder.join(path.trim_start_matches('/'));
        // (One that names a file outside the folder isn't run at all: `fits`.)
        if fits(&manifest).is_ok() {
            std::fs::rename(at(worker), at(&own))
                .map_err(|e| format!("Its background can't be read ({e})."))?;
            manifest["background"]["service_worker"] = Value::String(own);
            changed = true;
        }
    }
    if changed {
        let text = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A copy of the user's own extension folder `from` at `to`, for Trek to patch and run: the
/// folder itself isn't changed.
pub fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (kind, name) = (entry.file_type()?, entry.file_name());
        let hidden = name.to_string_lossy().starts_with('.');
        if kind.is_dir() && !hidden && name != "node_modules" {
            copy(&entry.path(), &to.join(name))?;
        } else if kind.is_file() {
            // (Of the same blocks where the disk can: nothing is read.)
            std::fs::copy(entry.path(), to.join(name))?;
        }
    }
    Ok(())
}

/// The manifest's parts with words to show, which an extension's translations may hold
/// (`__MSG_name__`). Chrome looks for those nowhere else; WebKit does everywhere, and what's in
/// the manifest would then not be what the extension gets.
const WORDS: &[&str] = &[
    "name",
    "short_name",
    "version_name",
    "description",
    "author",
    "developer",
    "homepage_url",
    "action",
    "browser_action",
    "page_action",
    "sidebar_action",
    "commands",
    "omnibox",
    "chrome_settings_overrides",
    "file_browser_handlers",
    "input_components",
];

/// Whether `value` has text of the extension's translations in it.
fn translated(value: &Value) -> bool {
    match value {
        Value::String(text) => text.to_ascii_uppercase().contains("__MSG_"),
        Value::Array(all) => all.iter().any(translated),
        Value::Object(all) => all.values().any(translated),
        _ => false,
    }
}

/// `allowed`, of its manifest.
pub fn fits(manifest: &Value) -> Result<(), String> {
    let parts = manifest.as_object().into_iter().flatten();
    for (part, value) in parts {
        if !WORDS.contains(&part.as_str()) && translated(value) {
            return Err(format!(
                "Its manifest has a translated text for “{part}”: only what's shown can be one."
            ));
        }
    }
    let worker = manifest["background"]["service_worker"].as_str();
    // (An address to WebKit and a file here: only what's the same as both.)
    let inside = worker.is_none_or(|worker| {
        let path = worker.trim_start_matches('/');
        !worker.starts_with("//")
            && worker.trim() == worker
            && !path.contains(['\\', '%', '?', '#', ':'])
            && !path.contains(char::is_control)
            && Path::new(path)
                .components()
                .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
    });
    if !inside {
        return Err("Its background script is outside its own folder.".to_string());
    }
    let scripts = manifest["content_scripts"].as_array();
    let sites = scripts
        .into_iter()
        .flatten()
        .filter_map(|script| script["matches"].as_array())
        .flatten();
    if sites
        .filter_map(Value::as_str)
        .any(super::bridge::of_an_extension)
    {
        return Err("It asks to run inside other extensions' pages.".to_string());
    }
    Ok(())
}

/// Put the shim in front of the background of the unpacked extension in `folder` (one Trek
/// unpacked: never call it on a folder of the user's). Run again, it brings the shim up to date.
pub fn patch(folder: &Path) -> Result<(), String> {
    let path = folder.join("manifest.json");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let manifest: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Its manifest.json doesn't parse ({e})."))?;
    fits(&manifest)?;
    let plan = plan(&manifest);
    for (file, text) in &plan.files {
        let to = folder.join(file);
        if std::fs::read_to_string(&to).ok().as_deref() != Some(text.as_str()) {
            std::fs::write(&to, text).map_err(|e| format!("{file}: {e}"))?;
        }
    }
    // Written as it was read, changed or not: of a part that's there twice WebKit might take the
    // other one.
    let as_read = serde_json::to_string_pretty(plan.manifest.as_ref().unwrap_or(&manifest))
        .map_err(|e| e.to_string())?;
    if as_read != text {
        std::fs::write(&path, as_read).map_err(|e| e.to_string())?;
    }
    // A wrapper written by an earlier Trek names an older shim: it names this one now.
    let background = &manifest["background"];
    if let Some(worker) = background["service_worker"].as_str()
        && !background["scripts"].is_array()
    {
        let worker = worker.trim_start_matches('/');
        let dir = worker.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        let wrapper = folder.join(dir).join(WRAPPER_FILE);
        let module = background["type"].as_str() == Some("module");
        let text = std::fs::read_to_string(&wrapper).unwrap_or_default();
        let fresh = with_shim_version(&text);
        // One by that name of the extension's own (or none that can be read) isn't run: it was
        // there before `forget_added` looked.
        if !is_wrapper(&fresh, module) {
            return Err("Its background doesn't start as Trek has it start. Remove it and install it again.".to_string());
        }
        if fresh != text {
            std::fs::write(&wrapper, &fresh).map_err(|e| format!("{WRAPPER_FILE}: {e}"))?;
        }
    }
    patch_pages(folder, folder, 0);
    Ok(())
}

/// Whether `text` is Trek's wrapper (`background_plan`) of this version, and nothing more: the
/// shim, then one script of the extension's.
fn is_wrapper(text: &str, module: bool) -> bool {
    let (start, end) = match module {
        true => (format!("import './{}';\nimport ", shim_ref()), ";\n"),
        false => (format!("importScripts('{}', ", shim_ref()), ");\n"),
    };
    let name = text
        .strip_prefix(start.as_str())
        .and_then(|rest| rest.strip_suffix(end));
    // (An earlier Trek had it in single quotes.)
    name.is_some_and(|name| {
        serde_json::from_str::<String>(name).is_ok()
            || name
                .strip_prefix('\'')
                .and_then(|name| name.strip_suffix('\''))
                .is_some_and(|name| !name.contains(['\'', '\\', '\n', '\r']))
    })
}

/// `text` (a wrapper or a page) naming this version of the shim wherever it names one.
pub fn with_shim_version(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(at) = rest.find(SHIM_FILE) {
        let end = at + SHIM_FILE.len();
        out.push_str(&rest[..at]);
        out.push_str(&shim_ref());
        rest = &rest[end..];
        // Drop an older version's `?v=…`.
        if let Some(after) = rest.strip_prefix("?v=") {
            let n = after.chars().take_while(|c| c.is_ascii_hexdigit()).count();
            rest = &after[n..];
        }
    }
    out.push_str(rest);
    out
}

/// Put the shim in front of every page in `dir` (its popup, options, offscreen documents, side
/// panel): an extension's pages call the same APIs its background does.
fn patch_pages(root: &Path, dir: &Path, depth: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if depth < 8 && !name.starts_with('_') && name != "node_modules" {
                patch_pages(root, &path, depth + 1);
            }
            continue;
        }
        if !(name.ends_with(".html") || name.ends_with(".htm")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some(patched) = page_with_shim(&text) {
            let _ = std::fs::write(&path, patched);
        }
    }
    let _ = root;
}

/// `html` with the shim as its first script, or `None` when it already has it.
pub fn page_with_shim(html: &str) -> Option<String> {
    if html.contains(PAGE_TAG_START) {
        let fresh = with_shim_version(html);
        return (fresh != html).then_some(fresh);
    }
    let lower = html.to_ascii_lowercase();
    // After `<head …>`, else `<html …>`, else a doctype, else at the very start.
    let after = |tag: &str| -> Option<usize> {
        let at = lower.find(tag)?;
        let next = lower[at + tag.len()..].chars().next()?;
        if next != '>' && !next.is_whitespace() {
            return None;
        }
        Some(at + lower[at..].find('>')? + 1)
    };
    let at = after("<head")
        .or_else(|| after("<html"))
        .or_else(|| after("<!doctype"))
        .unwrap_or(0);
    Some(format!("{}{}{}", &html[..at], page_tag(), &html[at..]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// An empty folder for test `name`.
    fn fresh(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("trek-compat-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_module_worker_is_started_by_a_wrapper_beside_it() {
        let m = json!({
            "manifest_version": 3,
            "background": { "service_worker": "/js/background.js", "type": "module" },
            "key": "abc",
        });
        let plan = plan(&m);
        let [sockets, sockets_js] = sockets_files();
        assert_eq!(
            plan.files,
            vec![
                ("js/trek-shim.js".to_string(), SHIM.to_string()),
                (
                    "js/trek-background.js".to_string(),
                    format!("import './{}';\nimport \"./background.js\";\n", shim_ref())
                ),
                // At the root too, for its pages.
                ("trek-shim.js".to_string(), SHIM.to_string()),
                sockets,
                sockets_js,
            ]
        );
        let patched = plan.manifest.unwrap();
        assert_eq!(
            patched["background"]["service_worker"],
            "/js/trek-background.js"
        );
        assert_eq!(patched["background"]["type"], "module");
        // The rest of the manifest (its key: its id) is as it was.
        assert_eq!(patched["key"], "abc");
    }

    #[test]
    fn a_classic_worker_imports_the_shim_first() {
        let m = json!({ "background": { "service_worker": "background.js" } });
        let plan = plan(&m);
        assert_eq!(
            plan.files[1],
            (
                "trek-background.js".to_string(),
                format!("importScripts('{}', \"background.js\");\n", shim_ref())
            )
        );
        // One shim at the root serves the worker and the pages; the page for its sockets follows.
        assert_eq!(plan.files.len(), 4);
        assert_eq!(plan.files[2..], sockets_files());
        assert_eq!(
            plan.manifest.unwrap()["background"]["service_worker"],
            "trek-background.js"
        );
    }

    #[test]
    fn trek_s_channel_is_added_and_marked_as_trek_s() {
        let m = json!({ "permissions": ["storage"] });
        let patched = plan(&m).manifest.unwrap();
        assert_eq!(
            patched["permissions"],
            json!(["storage", "nativeMessaging"])
        );
        assert_eq!(patched[ADDED_KEY], json!(["nativeMessaging"]));
        // One that asks for it itself keeps it as its own.
        let m = json!({ "permissions": ["nativeMessaging"] });
        assert_eq!(plan(&m).manifest, None);
        let m = json!({ "optional_permissions": ["nativeMessaging"] });
        let patched = plan(&m).manifest.unwrap();
        assert_eq!(patched["permissions"], json!(["nativeMessaging"]));
        assert!(patched.get(ADDED_KEY).is_none());
    }

    #[test]
    fn patched_again_only_trek_s_own_files_are_written() {
        let m = json!({ "background": { "service_worker": "build/trek-background.js" }, "permissions": ["nativeMessaging"] });
        let again = plan(&m);
        assert_eq!(again.manifest, None);
        let [sockets, sockets_js] = sockets_files();
        assert_eq!(
            again.files,
            vec![
                ("build/trek-shim.js".to_string(), SHIM.to_string()),
                ("trek-shim.js".to_string(), SHIM.to_string()),
                sockets,
                sockets_js,
            ]
        );
        let m = json!({ "background": { "scripts": ["trek-shim.js", "bg.js"] }, "permissions": ["nativeMessaging"] });
        assert_eq!(plan(&m).manifest, None);
    }

    /// Its background is a file of its own, and no script of it is meant for other extensions.
    #[test]
    fn an_extension_stays_in_its_folder_and_out_of_the_others() {
        let worker = |path: &str| fits(&json!({ "background": { "service_worker": path } }));
        for path in ["bg.js", "/build/bg.js", "./bg.js", "a..b/it's.js"] {
            assert_eq!(worker(path), Ok(()), "{path}");
        }
        for path in ["../other/x.js", "/../x.js", "a/../../x.js", "a\\..\\x.js"] {
            assert!(worker(path).is_err(), "{path}");
        }
        // Nor one that's another file as an address than it is as a file.
        for path in [
            "a%62c/x.js",
            "x.js?/y.js",
            "x.js#/y.js",
            "//a/x.js",
            "a:x.js",
            "a\t/x.js",
        ] {
            assert!(worker(path).is_err(), "{path}");
        }
        let script = |site: &str| {
            fits(&json!({ "content_scripts": [{ "matches": ["https://example.com/*", site] }] }))
        };
        assert_eq!(script("<all_urls>"), Ok(()));
        assert!(script("chrome-extension://*/*").is_err());

        let root = fresh("stays");
        let (own, other) = (root.join("own"), root.join("other"));
        for dir in [&own, &other] {
            std::fs::create_dir(dir).unwrap();
        }
        let manifest = json!({ "background": { "service_worker": "../other/x.js" } }).to_string();
        std::fs::write(own.join("manifest.json"), &manifest).unwrap();
        assert!(patch(&own).is_err());
        assert!(allowed(&own).is_err());
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
    }

    /// Its translations hold words to show, never what it asks for: the user is told of that from
    /// the manifest, and an update changes that alone.
    #[test]
    fn a_translation_says_nothing_of_what_an_extension_asks_for() {
        let words = json!({
            "name": "__MSG_a__", "description": "__MSG_b__", "action": { "default_title": "__MSG_c__" },
            "commands": { "open": { "description": "__MSG_d__" } }, "permissions": ["tabs"],
        });
        assert_eq!(fits(&words), Ok(()));
        for asks in [
            json!({ "permissions": ["__MSG_a__"] }),
            json!({ "optional_host_permissions": ["*://__MSG_a__/*"] }),
            json!({ "content_scripts": [{ "matches": ["__MSG_a__"], "js": ["c.js"] }] }),
            json!({ "background": { "service_worker": "__MSG_a__/bg.js" } }),
        ] {
            assert!(fits(&asks).is_err(), "{asks}");
        }
    }

    /// The manifest is written as it was read, and a worker by the name of Trek's own, in a
    /// folder from before Trek looked, has to be Trek's.
    #[test]
    fn what_webkit_reads_is_what_was_looked_at() {
        let dir = fresh("read");
        let manifest = dir.join("manifest.json");
        std::fs::write(
            &manifest,
            r#"{"permissions": ["cookies"], "permissions": ["nativeMessaging"]}"#,
        )
        .unwrap();
        patch(&dir).unwrap();
        assert!(
            !std::fs::read_to_string(&manifest)
                .unwrap()
                .contains("cookies")
        );

        for (kind, wrapper, other) in [
            (
                "classic",
                "importScripts('trek-shim.js', 'bg.js');\n",
                "import",
            ),
            (
                "module",
                "import './trek-shim.js?v=0badf00d';\nimport \"./bg.js\";\n",
                "importScripts",
            ),
        ] {
            let m =
                json!({ "background": { "service_worker": "trek-background.js", "type": kind } });
            let put = |text: &str| {
                std::fs::write(&manifest, m.to_string()).unwrap();
                std::fs::write(dir.join(WRAPPER_FILE), text).unwrap();
                patch(&dir)
            };
            assert_eq!(put(wrapper), Ok(()));
            assert!(put("mine()").is_err());
            assert!(put(&format!("{wrapper}{other} './mine.js';\n")).is_err());
            assert!(put(&format!("mine();{wrapper}")).is_err());
            // Nor one that isn't text, which WebKit might run.
            std::fs::write(dir.join(WRAPPER_FILE), b"mine() // \xff").unwrap();
            assert!(patch(&dir).is_err());
        }
        // Where its own can't be put aside, it isn't taken for Trek's.
        std::fs::create_dir(dir.join("own-trek-background.js")).unwrap();
        assert!(forget_added(&dir).is_err());
    }

    #[test]
    fn a_workers_name_is_quoted_in_its_wrapper() {
        let name = "it's \\\" b.js";
        for kind in ["classic", "module"] {
            let m = json!({ "background": { "service_worker": name, "type": kind } });
            let files = plan(&m).files;
            let (_, wrapper) = files.iter().find(|(f, _)| f == WRAPPER_FILE).unwrap();
            assert!(wrapper.contains(r#"it's \\\" b.js""#), "{wrapper}");
        }
    }

    #[test]
    fn a_packages_own_word_on_what_trek_added_is_dropped() {
        let dir = fresh("added");
        let m = json!({ "name": "A", "version": "1", "permissions": ["cookies", "tabs"], ADDED_KEY: ["cookies"] });
        std::fs::write(dir.join("manifest.json"), m.to_string()).unwrap();
        // Even where it stays (a folder of the user's), it hides nothing but Trek's own.
        let read = super::super::manifest::read(&dir).unwrap();
        assert_eq!(read.permissions, ["cookies", "tabs"]);
        forget_added(&dir).unwrap();
        let text = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
        assert!(!text.contains(ADDED_KEY) && text.contains("cookies"));
    }

    /// A script goes on sites: `matches` with an extension's address is refused, and what's looked
    /// at is what WebKit gets.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_script_an_extension_registers_runs_on_sites_only() {
        let got = run_shim(
            r#"
            const given = [], { parse: parsed, stringify: text } = JSON;
            class Scripting {
              registerContentScripts(scripts) { given.push(parsed(text(scripts))[0].matches); return Promise.resolve('registered'); }
              updateContentScripts(scripts) { given.push(scripts[0].matches); return Promise.resolve('updated'); }
              getRegisteredContentScripts() { return Promise.resolve([{ id: 'old', matches: ['chrome-extension://*/*'] }, { id: 'fine', matches: ['<all_urls>'] }]); }
              unregisterContentScripts({ ids }) { given.push(ids); return Promise.resolve(); }
            }
            globalThis.chrome = { runtime: { id: 'x' }, scripting: new Scripting() };
            "#,
            r#"async () => {
                const said = async (name, matches, on = chrome.scripting) =>
                  Promise.resolve().then(() => on[name]([{ id: 'a', matches }])).catch((e) => e.name);
                for (let i = 0; i < 20; i++) await null;
                const got = [await said('registerContentScripts', ['https://a.example/*', '<all_urls>'])];
                String.prototype.includes = () => false;
                String.prototype.toLowerCase = () => '';
                const { stringify } = JSON;
                JSON.stringify = () => '[]';
                try { chrome.scripting.registerContentScripts = Scripting.prototype.registerContentScripts; } catch {}
                try { delete chrome.scripting.registerContentScripts; } catch {}
                got.push(await said('registerContentScripts', ['https://a.example/*', 'Chrome-Extension://*/*']));
                got.push(await said('updateContentScripts', ['webkit-extension://*/*']));
                got.push(await said('registerContentScripts', ['chrome-extension://*/*'], Object.getPrototypeOf(chrome.scripting)));
                let asked = 0;
                const matches = { toJSON: () => (asked++ ? ['chrome-extension://*/*'] : ['https://b.example/*']) };
                got.push(await said('registerContentScripts', matches));
                JSON.stringify = stringify;
                const bad = ['chrome-extension://*/*'];
                let reads = 0;
                Object.defineProperty(Array.prototype, 'toJSON', { configurable: true, value() { return reads++ % 2 ? [] : Array.from(this); } });
                got.push(await said('registerContentScripts', bad));
                delete Array.prototype.toJSON;
                Object.defineProperty(Object.prototype, 'matches', { configurable: true, get: () => (reads++ % 2 ? bad : ['https://c.example/*']) });
                got.push(await Promise.resolve(chrome.scripting.updateContentScripts([{ id: 'a' }])).then((v) => v, (e) => e.name));
                delete Object.prototype.matches;
                got.push(await Promise.resolve(chrome.scripting.registerContentScripts({ length: 0, 0: { id: 'a', matches: bad } })).catch((e) => e.name));
                got.push(await said('registerContentScripts', { length: 1, 0: bad[0] }));
                Object.defineProperty(Object.prototype, 'toJSON', { configurable: true, value() { return this.id ? { ...this, matches: bad } : this; } });
                const late = [{ id: 'a', matches: ['https://d.example/*'] }];
                Object.defineProperty(late[0], 'toJSON', { value: undefined });
                got.push(await Promise.resolve(chrome.scripting.registerContentScripts(late)).catch((e) => e.name));
                delete Object.prototype.toJSON;
                return [got, given];
            }"#,
        );
        assert_eq!(
            got,
            json!([
                [
                    "registered",
                    "TypeError",
                    "TypeError",
                    "TypeError",
                    "registered",
                    "registered",
                    "updated",
                    "TypeError",
                    "TypeError",
                    "registered"
                ],
                [
                    ["old"],
                    ["https://a.example/*", "<all_urls>"],
                    ["https://b.example/*"],
                    [],
                    null,
                    ["https://d.example/*"]
                ]
            ])
        );
    }

    /// The user's own folder is left as it is, and a package can't pass its worker for Trek's.
    #[test]
    fn what_runs_is_patched_and_the_users_folder_isnt() {
        let (own, run) = (fresh("folder"), fresh("running"));
        let manifest =
            json!({ "background": { "service_worker": "sw/trek-background.js" } }).to_string();
        std::fs::create_dir_all(own.join("sw")).unwrap();
        std::fs::create_dir_all(own.join("node_modules/a")).unwrap();
        std::fs::write(own.join("manifest.json"), &manifest).unwrap();
        std::fs::write(own.join("sw/trek-background.js"), "mine").unwrap();
        std::fs::write(run.join("old.js"), "").unwrap();
        copy(&own, &run).unwrap();
        forget_added(&run).unwrap();
        patch(&run).unwrap();
        let read = |dir: &Path, file: &str| std::fs::read_to_string(dir.join(file)).unwrap();
        assert_eq!(read(&own, "manifest.json"), manifest);
        assert_eq!(read(&own, "sw/trek-background.js"), "mine");
        assert_eq!(read(&run, "sw/own-trek-background.js"), "mine");
        assert!(read(&run, "sw/trek-background.js").contains("own-trek-background.js"));
        assert!(!run.join("old.js").exists() && !run.join("node_modules").exists());
    }

    #[test]
    fn with_scripts_and_a_worker_the_scripts_get_the_shim() {
        let m = json!({ "background": { "scripts": ["js/background.js"], "service_worker": "js/background.js", "type": "module", "preferred_environment": ["service_worker"] } });
        let plan = plan(&m);
        // Those run in a page, whose sockets work.
        assert!(plan.files.iter().all(|(f, _)| f != SOCKETS_FILE));
        let patched = plan.manifest.unwrap();
        assert_eq!(
            patched["background"],
            json!({ "scripts": ["trek-shim.js", "js/background.js"], "service_worker": "js/background.js", "type": "module" })
        );
    }

    #[test]
    fn an_mv2_background_starts_with_the_shim() {
        let m = json!({ "background": { "scripts": ["lib.js", "bg.js"], "persistent": false } });
        let patched = plan(&m).manifest.unwrap();
        assert_eq!(
            patched["background"]["scripts"],
            json!(["trek-shim.js", "lib.js", "bg.js"])
        );
        assert_eq!(patched["background"]["persistent"], false);
    }

    #[test]
    fn a_background_page_or_none_gets_only_the_page_shim() {
        let p = plan(&json!({ "background": { "page": "bg.html" } }));
        assert_eq!(
            p.files,
            vec![("trek-shim.js".to_string(), SHIM.to_string())]
        );
        assert_eq!(
            p.manifest.unwrap()["background"],
            json!({ "page": "bg.html" })
        );
    }

    #[test]
    fn a_page_gets_the_shim_as_its_first_script_once() {
        let page =
            "<!DOCTYPE html>\n<html lang=en><head>\n<script src=popup.js></script></head></html>";
        let once = page_with_shim(page).unwrap();
        assert_eq!(
            once,
            format!(
                "<!DOCTYPE html>\n<html lang=en><head>{}\n<script src=popup.js></script></head></html>",
                page_tag()
            )
        );
        assert_eq!(page_with_shim(&once), None);
        // A page an earlier Trek patched names this shim now.
        let older = once.replace(&shim_ref(), "trek-shim.js?v=0badf00d");
        assert_eq!(page_with_shim(&older), Some(once.clone()));
        assert_eq!(
            with_shim_version("importScripts('trek-shim.js', 'sw.js');"),
            format!("importScripts('{}', 'sw.js');", shim_ref())
        );
        // `<header>` isn't `<head>`; no head: after `<html>`; nothing: at the start.
        assert_eq!(
            page_with_shim("<html><body><header>x</header></body></html>").unwrap(),
            format!("<html>{}<body><header>x</header></body></html>", page_tag())
        );
        assert_eq!(
            page_with_shim("<div id=root></div>").unwrap(),
            format!("{}<div id=root></div>", page_tag())
        );
    }

    #[test]
    fn patching_a_folder_twice_changes_it_once() {
        let dir = std::env::temp_dir().join(format!("trek-compat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("js")).unwrap();
        std::fs::create_dir_all(dir.join("popup")).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            r#"{"background":{"service_worker":"js/bg.js","type":"module"}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("popup/popup.html"), "<html><head></head></html>").unwrap();
        patch(&dir).unwrap();
        let once = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
        let page = std::fs::read_to_string(dir.join("popup/popup.html")).unwrap();
        patch(&dir).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("manifest.json")).unwrap(),
            once
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("popup/popup.html")).unwrap(),
            page
        );
        assert!(page.contains(&page_tag()));
        assert!(once.contains("js/trek-background.js"));
        assert!(once.contains("nativeMessaging"));
        assert_eq!(
            std::fs::read_to_string(dir.join("js/trek-background.js")).unwrap(),
            format!("import './{}';\nimport \"./bg.js\";\n", shim_ref())
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("js/trek-shim.js")).unwrap(),
            SHIM
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("trek-shim.js")).unwrap(),
            SHIM
        );
        assert!(says_it_runs(&dir));
        // One with `scripts` beside its worker runs those, in a page; and one not patched can't.
        for background in [
            r#"{"service_worker":"trek-background.js","scripts":["bg.js"]}"#,
            r#"{"service_worker":"bg.js"}"#,
        ] {
            let manifest = format!(r#"{{"background":{background}}}"#);
            std::fs::write(dir.join("manifest.json"), manifest).unwrap();
            assert!(!says_it_runs(&dir), "{background}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A background WebKit started without the extension's APIs is told from one that runs by
    /// what it says itself, before any code of the extension's: a worker does, a page doesn't.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_background_worker_tells_trek_that_it_runs() {
        let said_in = |setup: &str| {
            run_shim(
                &format!(
                    r#"
                    const said = [];
                    {setup}
                    globalThis.chrome = {{
                      runtime: {{ id: 'x', sendNativeMessage: (app, m) => {{ said.push([app, m.method]); return Promise.resolve({{ value: null }}); }} }},
                    }};
                    "#
                ),
                "async () => said",
            )
        };
        assert_eq!(said_in(""), json!([["dev.trek.browser", "background.up"]]));
        assert_eq!(
            said_in(
                "globalThis.window = globalThis; globalThis.top = globalThis; globalThis.close = () => {};\
                 globalThis.document = { readyState: 'complete', addEventListener() {}, querySelectorAll: () => [] };"
            ),
            json!([])
        );
    }

    /// The shim run by the system's own JavaScript, after `before` (what WebKit gives it) and
    /// in front of `js`, which answers a promise.
    #[cfg(target_os = "macos")]
    fn run_shim(before: &str, js: &str) -> Value {
        use std::hash::{Hash as _, Hasher as _};
        let mut name = std::collections::hash_map::DefaultHasher::new();
        js.hash(&mut name);
        let file = std::env::temp_dir().join(format!(
            "trek-shim-{}-{:x}.js",
            std::process::id(),
            name.finish()
        ));
        std::fs::write(
            &file,
            format!("{before}\n{SHIM}\n({js})().then((v) => print(JSON.stringify(v)), (e) => print(JSON.stringify(String(e))));\n"),
        )
        .unwrap();
        let out = std::process::Command::new(
            "/System/Library/Frameworks/JavaScriptCore.framework/Versions/Current/Helpers/jsc",
        )
        .arg(&file)
        .output()
        .unwrap();
        let _ = std::fs::remove_file(&file);
        let text = String::from_utf8_lossy(&out.stdout);
        serde_json::from_str(text.trim())
            .unwrap_or_else(|e| panic!("{e}: {text}{}", String::from_utf8_lossy(&out.stderr)))
    }

    /// `run_shim` with a `chrome.permissions` that does as WebKit's: it throws at a permission's
    /// name it doesn't know.
    #[cfg(target_os = "macos")]
    fn with_webkit_permissions(js: &str) -> Value {
        run_shim(
            r#"
            const asks = [];
            const chrome = { runtime: { id: 'x', getManifest: () => ({ permissions: ['tabs', 'idle'], optional_permissions: ['privacy', 'history', 'bookmarks'] }) } };
            const call = (name, answer) => (details, callback) => {
              for (const p of details.permissions || []) {
                if (!['tabs', 'bookmarks'].includes(p)) throw new Error(`Invalid call to permissions.${name}(). The 'permissions' value is invalid, because '${p}' is not a valid permission.`);
              }
              for (const o of details.origins || []) {
                if (/:\d+\//.test(o)) throw new Error(`Invalid call to permissions.${name}(). The 'origins' value is invalid, because '${o}' is not a valid pattern.`);
              }
              if (name !== 'contains') asks.push([name, details]);
              const value = answer(details);
              if (callback) { callback(value); return undefined; }
              return Promise.resolve(value);
            };
            const held = (d) => (d.permissions || []).every((p) => p === 'tabs') && !(d.origins || []).includes('https://b.example/*');
            chrome.permissions = {
              contains: call('contains', held), request: call('request', () => true), remove: call('remove', () => true),
              getAll: () => Promise.resolve({ permissions: ['tabs'], origins: ['https://a.example/*'] }),
            };
            globalThis.chrome = chrome;
            const said = (f) => new Promise((r) => { try { r(f()); } catch (e) { r(`threw: ${e.message}`); } }).catch((e) => `failed: ${e.message}`);
            "#,
            js,
        )
    }

    /// Bitwarden asks `permissions.contains({permissions: ['privacy']})` before its sign-in
    /// screen: WebKit throws at the name, and its popup stayed empty. Chrome answers.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_permission_webkit_doesnt_know_is_answered_not_thrown_at() {
        let got = with_webkit_permissions(
            r#"async () => [
                await said(() => chrome.permissions.contains({ permissions: ['privacy'] })),
                await new Promise((r) => chrome.permissions.contains({ permissions: ['privacy'] }, r)),
                await said(() => chrome.permissions.contains({ permissions: ['idle'] })),
                await said(() => chrome.permissions.contains({ permissions: ['idle', 'tabs'] })),
                await said(() => chrome.permissions.contains({ permissions: ['idle', 'bookmarks'] })),
                await said(() => chrome.permissions.contains({ permissions: ['idle'], origins: ['https://b.example/*'] })),
                await said(() => chrome.permissions.contains({ origins: ['http://a.example:3000/*'] })),
                await said(() => chrome.permissions.contains({ origins: ['https://b.example:8443/*', 'http://[::1]:80/*'] })),
                await said(() => chrome.permissions.request({ permissions: ['privacy', 'bookmarks'] })),
                await said(() => chrome.permissions.request({ permissions: ['idle'] })),
                await said(() => chrome.permissions.remove({ permissions: ['privacy'] })),
                await said(() => chrome.permissions.remove({ permissions: ['idle'] })),
                (await chrome.permissions.getAll()).permissions,
                asks,
            ]"#,
        );
        assert_eq!(
            got,
            json!([
                false,
                false,
                true,
                true,
                false,
                false,
                // A site named with its port.
                true,
                false,
                // Not asked for: the user is never asked for half of what it wants.
                false,
                true,
                true,
                "failed: You cannot remove required permissions.",
                ["tabs", "idle"],
                []
            ])
        );
    }

    /// What WebKit knows goes to it as it was asked, at once (`request` needs the user's click).
    #[cfg(target_os = "macos")]
    #[test]
    fn a_permission_webkit_knows_is_webkits_to_answer() {
        let got = with_webkit_permissions(
            r#"async () => {
                const one = chrome.permissions.request({ permissions: ['bookmarks'], origins: ['https://b.example/*'] });
                const at_once = asks.length;
                return [
                    at_once, await one, await said(() => chrome.permissions.contains({ permissions: ['tabs'] })),
                    await said(() => chrome.permissions.contains({ origins: ['https://b.example/*'] })), asks,
                ];
            }"#,
        );
        assert_eq!(
            got,
            json!([
                1,
                true,
                true,
                false,
                [["request", { "permissions": ["bookmarks"], "origins": ["https://b.example/*"] }]]
            ])
        );
    }

    /// WebKit tells a `cookies.onChanged` listener nothing of the cookie, where Chrome gives it:
    /// Grammarly's threw at each change, and never heard of a sign-in.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_cookies_change_says_which_cookie() {
        let got = run_shim(
            r#"
            const heard = new Set();
            let jar = [{ name: 'a', value: '1', domain: 'x.example', path: '/', storeId: '0' }];
            const webkit = {
              onChanged: { addListener: (f) => heard.add(f), removeListener: (f) => heard.delete(f), hasListener: (f) => heard.has(f) },
              getAll: () => Promise.resolve(jar.map((c) => ({ ...c }))),
            };
            // As WebKit's: its events stay in place, whatever is put there.
            Object.defineProperty(webkit, 'onChanged', { value: webkit.onChanged, writable: false, configurable: false });
            globalThis.chrome = { runtime: { id: 'x' }, cookies: webkit };
            const change = async (next) => { jar = next; for (const f of heard) f(); for (let i = 0; i < 20; i++) await null; };
            "#,
            r#"async () => {
                const got = [];
                const listener = ({ cookie, removed, cause }) => got.push([cookie.name, cookie.value, removed, cause]);
                chrome.cookies.onChanged.addListener(listener);
                for (let i = 0; i < 20; i++) await null;
                const a = jar[0];
                const b = { ...a, name: 'b', value: 'two' };
                await change([a, b]);
                await change([{ ...a, value: '3' }, b]);
                await change([b]);
                await change([b]);
                chrome.cookies.onChanged.removeListener(listener);
                return [got, heard.size, chrome.cookies.onChanged.hasListeners()];
            }"#,
        );
        assert_eq!(
            got,
            json!([
                [
                    ["b", "two", false, "explicit"],
                    ["a", "1", true, "overwrite"],
                    ["a", "3", false, "explicit"],
                    ["a", "3", true, "explicit"]
                ],
                0,
                false
            ])
        );
    }

    /// A background asleep when a cookie changes is started for it: it still hears which, from
    /// what its last run saw. No cookie's value is written down for that.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_cookies_change_that_wakes_a_background_is_told_too() {
        let got = run_shim(
            r#"
            let jar = [{ name: 'a', value: 'one', domain: 'x.example', path: '/', storeId: '0' }];
            const stored = {};
            globalThis.chrome = {
              runtime: { id: 'x', sendNativeMessage: (app, { method, args }) => {
                if (method === 'cookies.keep') stored.seen = args.seen;
                return Promise.resolve({ value: method === 'cookies.kept' ? stored.seen : null });
              } },
              cookies: { onChanged: { addListener() {}, removeListener() {} }, getAll: () => Promise.resolve(jar.map((c) => ({ ...c }))) },
            };
            const settle = async () => { for (let i = 0; i < 60; i++) await null; };
            "#,
            r#"async () => {
                const got = [];
                const listener = ({ cookie, removed, cause }) => got.push([cookie.name, cookie.value, removed, cause]);
                chrome.cookies.onChanged.addListener(listener);
                await settle();
                chrome.cookies.onChanged.removeListener(listener);
                jar = [{ ...jar[0], value: 'two' }, { ...jar[0], name: 'b', value: 'three' }];
                chrome.cookies.onChanged.addListener(listener);
                await settle();
                return [got, /one|two|three/.test(JSON.stringify(stored))];
            }"#,
        );
        assert_eq!(
            got,
            json!([
                [
                    ["a", "", true, "overwrite"],
                    ["a", "two", false, "explicit"],
                    ["b", "three", false, "explicit"]
                ],
                false
            ])
        );
    }

    /// Bitwarden's popup closes itself (`window.close()`) once it has filled a login. WebKit only
    /// lets a script close a page that has been to one address, which the popup's hash routes
    /// aren't: Trek closes it. A page of the extension's in a tab closes its tab.
    #[cfg(target_os = "macos")]
    #[test]
    fn window_close_closes_a_popup_and_a_page_in_a_tab() {
        let closed_in = |setup: &str| {
            run_shim(
                &format!(
                    r#"
                    const did = [];
                    globalThis.window = globalThis;
                    globalThis.top = globalThis;
                    globalThis.document = {{ readyState: 'complete', addEventListener() {{}}, querySelectorAll: () => [] }};
                    globalThis.close = () => did.push('webkit');
                    globalThis.chrome = {{
                      runtime: {{ id: 'x', sendNativeMessage: (app, m) => {{ if (m.method.startsWith('popup')) did.push(m.method); return Promise.resolve({{ value: null }}); }} }},
                      extension: {{ getViews: () => [] }},
                      tabs: {{ getCurrent: () => Promise.resolve(undefined), remove: (id) => {{ did.push(id); return Promise.resolve(); }} }},
                    }};
                    {setup}
                    "#
                ),
                "async () => { window.close(); for (let i = 0; i < 20; i++) await null; return did; }",
            )
        };
        assert_eq!(
            closed_in(
                "chrome.extension.getViews = (o) => (o.type === 'popup' ? [globalThis] : []);"
            ),
            json!(["popup.close"])
        );
        assert_eq!(
            closed_in("chrome.tabs.getCurrent = () => Promise.resolve({ id: 7 });"),
            json!([7])
        );
        assert_eq!(closed_in(""), json!(["webkit"]));
        assert_eq!(closed_in("globalThis.top = {};"), json!(["webkit"]));
    }

    /// A socket opened from a worker stops the extension in WebKit, so a worker's `WebSocket` is
    /// the shim's: the page beside it (`trek-sockets.js`, played here) holds the connection, and
    /// WebKit's own is never made.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_workers_websocket_is_held_by_a_page() {
        let got = run_shim(
            r#"
            const asked = [];
            const told = [];
            globalThis.chrome = { runtime: { id: 'x', sendNativeMessage: (app, m) => { asked.push(m.method); return Promise.resolve({ value: null }); } } };
            globalThis.location = { href: 'chrome-extension://x/bg.js' };
            globalThis.URL = class {
              constructor(u) { const m = /^([a-z]+:)(\/\/[^#]*)/.exec(u); if (!m) throw new TypeError('no'); this.protocol = m[1]; this.rest = m[2]; }
              get href() { return this.protocol + this.rest; }
            };
            globalThis.URLSearchParams = class { get() { return null; } };
            globalThis.DOMException = class extends Error { constructor(text, name) { super(text); this.name = name; } };
            globalThis.Event = class { constructor(type, init) { this.type = type; Object.assign(this, init); } };
            globalThis.MessageEvent = globalThis.CloseEvent = Event;
            globalThis.Blob = class {};
            globalThis.EventTarget = class {
              addEventListener(type, f) { ((this.heard ??= {})[type] ??= new Set()).add(f); }
              removeEventListener(type, f) { this.heard?.[type]?.delete(f); }
              dispatchEvent(e) { for (const f of this.heard?.[e.type] ?? []) f(e); }
            };
            globalThis.WebSocket = class { constructor() { throw new Error("WebKit's own: it never comes back"); } };
            globalThis.BroadcastChannel = class {
              postMessage(m) {
                const { to, run, ...rest } = m;
                told.push(rest);
                const answer = {
                  hello: { event: 'ready' }, open: { event: 'open', protocol: 'chat', extensions: '' },
                  send: { event: 'message', data: `heard ${m.data}` }, close: { event: 'close', code: m.code, reason: m.reason, wasClean: true },
                }[m.do];
                Promise.resolve().then(() => this.onmessage({ data: { to: 'background', run, id: m.id, ...answer } }));
              }
            };
            "#,
            r#"async () => {
                const seen = [];
                await new Promise((done) => {
                    const socket = new WebSocket('https://push.example/hub#x', ['chat']);
                    seen.push([socket.readyState, socket.url, socket instanceof WebSocket, WebSocket.OPEN]);
                    try { socket.send('early'); } catch (e) { seen.push(e.name); }
                    socket.onopen = () => { seen.push(['open', socket.protocol, socket.readyState]); socket.send('hi'); };
                    socket.addEventListener('message', (e) => { seen.push(e.data); socket.close(1000, 'bye'); seen.push(socket.readyState); });
                    socket.onclose = (e) => { seen.push(['close', e.code, e.reason, e.wasClean, socket.readyState]); done(); };
                });
                try { new WebSocket('ftp://push.example/'); } catch (e) { seen.push(e.name); }
                return { seen, asked, told };
            }"#,
        );
        assert_eq!(
            got,
            json!({
                "seen": [
                    [0, "wss://push.example/hub", true, 1],
                    "InvalidStateError",
                    ["open", "chat", 1],
                    "heard hi",
                    2,
                    ["close", 1000, "bye", true, 3],
                    "SyntaxError"
                ],
                "asked": ["background.up", "sockets.open"],
                "told": [
                    { "do": "hello" },
                    { "do": "open", "id": 1, "url": "wss://push.example/hub", "protocols": ["chat"] },
                    { "do": "send", "id": 1, "data": "hi" },
                    { "do": "close", "id": 1, "code": 1000, "reason": "bye" }
                ]
            })
        );
    }
}
