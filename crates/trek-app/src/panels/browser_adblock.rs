//! The Browser's ad blocker: the user's own uBlock Origin, imported from its folder (or a .zip /
//! .crx of it). Nothing of uBlock Origin ships with Trek (it's GPL, its lists GPL / CC-BY-SA):
//! what's imported stays in the user's data folder.
//!
//! - macOS and Linux: WebKit runs no Manifest V2 extensions, so the extension's declarativeNetRequest rulesets (and
//!   the site-specific element hiding in its bundled filter lists) are converted to WebKit content
//!   rules (`convert`), written to `adblock/rules.json`, and compiled by WebKit into a store of
//!   Trek's own (`adblock/compiled`), once: a list is found again by its identifier, a hash of
//!   what it holds, and only compiled when that changes (a re-import, a site allowed). The lists
//!   go on every Browser view's content controller and apply from its next load.
//! - Windows: WebView2 runs unpacked Chromium extensions, Manifest V2 ones included (while Edge
//!   still does: Microsoft's schedule turns MV2 off from early 2027), so the folder is copied
//!   beside the Browser's other extensions and installed as one (`browser_extensions`).
//!
//! `AdBlocker` is shared by every Browser (a global entity): an import, a compile or a change of
//! the setting notifies it, and each Browser puts the current lists on its views.

/// Trek's own blocker: uBlock Origin's lists, its scriptlets, Brave's engine, built in a process
/// of its own.
pub mod build;
#[cfg_attr(windows, allow(dead_code))] // Windows installs the extension instead.
pub mod convert;
pub mod engine;
pub mod lists;
#[cfg(target_os = "macos")]
pub mod page;
#[cfg(target_os = "linux")]
#[path = "browser_adblock/page_gtk.rs"]
pub mod page;
#[cfg(windows)]
#[path = "browser_adblock/page_webview2.rs"]
pub mod page;
pub mod scriptlets;
#[cfg(target_os = "linux")]
#[path = "browser_adblock/webkitgtk.rs"]
pub mod webkit;
/// No WebKit: WebView2 asks Trek about each request instead (`page`), so there are no compiled
/// lists for its views.
#[cfg(windows)]
pub mod webkit {
    pub type List = std::convert::Infallible;
}

use crate::workspace::{Workspace, WorkspaceEvent};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use trek_i18n::{Said, t};

/// Where the ad blocker keeps what it imported and compiled.
pub fn dir() -> PathBuf {
    trek_core::paths::data_dir().join("adblock")
}

/// What was imported, and what became of its rules (`adblock/state.json`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Imported {
    pub name: String,
    pub version: String,
    pub manifest_version: u64,
    /// The folder or archive it came from (for "Re-import").
    pub source: PathBuf,
    /// The rulesets read (their manifest ids).
    pub rulesets: Vec<String>,
    pub total: usize,
    pub active: usize,
    pub redirects: usize,
    pub skipped: usize,
    /// Skipped rules by why, largest first.
    pub skipped_by: Vec<(convert::Skip, usize)>,
    pub webkit_rules: usize,
    pub cosmetic: usize,
    /// Windows: installed as an extension (no rules converted).
    pub extension: bool,
    /// Windows: the id WebView2 gave it ("" for one installed before Trek kept it).
    pub extension_id: String,
}

/// `35,864` for 35864 (`35.864` where the language groups digits so).
pub fn thousands(n: usize) -> String {
    let group = match trek_i18n::current().code {
        "de" | "it" => '.',
        _ => ',',
    };
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(group);
        }
        out.push(c);
    }
    out
}

impl Imported {
    /// "uBlock Origin 1.75.0".
    pub fn title(&self) -> String {
        format!("{} {}", self.name, self.version).trim().to_string()
    }

    /// "35,864 rules → 34,000 active, 1,864 skipped (1,189 redirects as blocks)".
    pub fn summary(&self) -> String {
        if self.extension {
            return t!("browser-adblock-extension");
        }
        let (total, active, skipped) = (
            thousands(self.total),
            thousands(self.active),
            thousands(self.skipped),
        );
        let rules = if self.redirects > 0 {
            t!(
                "browser-adblock-rules-redirects",
                total = total,
                active = active,
                skipped = skipped,
                redirects = thousands(self.redirects)
            )
        } else {
            t!(
                "browser-adblock-rules",
                total = total,
                active = active,
                skipped = skipped
            )
        };
        if self.cosmetic > 0 {
            let hiding = t!("browser-adblock-hiding", count = thousands(self.cosmetic));
            format!("{rules}; {hiding}")
        } else {
            rules
        }
    }
}

/// The site an address is on, as "Allow ads on this site" keeps it: its host, lowercase, without
/// `www.`. Web pages only.
pub fn site_of(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next()?;
    let host = host.rsplit('@').next()?;
    let host = host.split(':').next()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host).to_string();
    (!host.is_empty() && convert::webkit_domain(&host).is_some()).then_some(host)
}

/// An extension's folder, from the folder itself or an archive unpacked into a scratch folder
/// (removed when this goes).
struct Source {
    root: PathBuf,
    scratch: Option<PathBuf>,
}

impl Drop for Source {
    fn drop(&mut self) {
        if let Some(scratch) = &self.scratch {
            let _ = std::fs::remove_dir_all(scratch);
        }
    }
}

/// The folder with `manifest.json`: `dir` itself, or its one subfolder that has it (a zip of a
/// folder).
fn manifest_root(dir: &Path) -> Option<PathBuf> {
    if dir.join("manifest.json").is_file() {
        return Some(dir.to_path_buf());
    }
    let subs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("manifest.json").is_file())
        .collect();
    (subs.len() == 1).then(|| subs[0].clone())
}

fn open_source(path: &Path, scratch: &Path) -> Result<Source, String> {
    if path.is_dir() {
        let root = manifest_root(path).ok_or(t!("browser-adblock-no-manifest"))?;
        return Ok(Source {
            root,
            scratch: None,
        });
    }
    const MAX_BYTES: u64 = 256 << 20;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err(t!("browser-adblock-too-large"));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let zip = super::browser_extensions::crx_zip(&bytes)?;
    let _ = std::fs::remove_dir_all(scratch);
    std::fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
    let source = Source {
        root: scratch.join("unpacked"),
        scratch: Some(scratch.to_path_buf()),
    };
    let archive = scratch.join("package.zip");
    std::fs::write(&archive, zip).map_err(|e| e.to_string())?;
    trek_core::registry::unpack_zip(&archive, &source.root)
        .map_err(|e| Said::of(e.as_ref()).shown().into_owned())?;
    let mut source = source;
    source.root = manifest_root(&source.root).ok_or(t!("browser-adblock-archive"))?;
    Ok(source)
}

/// The extension's name and version from its manifest (a `__MSG_name__` name looked up in its
/// default locale's messages).
fn describe(root: &Path, manifest: &Value) -> (String, String, u64) {
    let mut name = manifest["name"].as_str().unwrap_or("Extension").to_string();
    if let Some(key) = name
        .strip_prefix("__MSG_")
        .and_then(|k| k.strip_suffix("__"))
    {
        let locale = manifest["default_locale"].as_str().unwrap_or("en");
        let messages = root.join("_locales").join(locale).join("messages.json");
        let found = std::fs::read_to_string(messages)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|m| {
                m.as_object()?
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(key))
                    .and_then(|(_, v)| v["message"].as_str().map(str::to_string))
            });
        name = found.unwrap_or_else(|| key.to_string());
    }
    let version = manifest["version"].as_str().unwrap_or("").to_string();
    let mv = manifest["manifest_version"].as_u64().unwrap_or(0);
    (name, version, mv)
}

/// `rel` under `root`, refusing a path that leaves it.
fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel.trim_start_matches(['/', '\\']));
    let plain = rel
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)));
    plain.then(|| root.join(rel))
}

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        t!(
            "browser-adblock-unreadable",
            path = path.display().to_string(),
            error = e.to_string()
        )
    })?;
    serde_json::from_str(&text).map_err(|e| {
        t!(
            "browser-adblock-not-json",
            path = path.display().to_string(),
            error = e.to_string()
        )
    })
}

/// The extension's enabled declarativeNetRequest rulesets: (id, rules).
#[cfg_attr(windows, allow(dead_code))]
fn rulesets(root: &Path, manifest: &Value) -> Result<Vec<(String, Vec<Value>)>, String> {
    let mut out = vec![];
    let resources = manifest["declarative_net_request"]["rule_resources"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for res in resources {
        if res["enabled"].as_bool() == Some(false) {
            continue;
        }
        let id = res["id"].as_str().unwrap_or("rules").to_string();
        let Some(path) = res["path"].as_str().and_then(|p| inside(root, p)) else {
            continue;
        };
        let rules = match read_json(&path)? {
            Value::Array(rules) => rules,
            _ => {
                return Err(t!(
                    "browser-adblock-not-rules",
                    path = path.display().to_string()
                ));
            }
        };
        out.push((id, rules));
    }
    Ok(out)
}

/// The text of the filter lists the extension ships and turns on by default (uBlock Origin's
/// `assets/assets.json`, its local copies), for element hiding.
#[cfg_attr(windows, allow(dead_code))]
fn filter_lists(root: &Path) -> Vec<String> {
    const MAX_BYTES: u64 = 32 << 20;
    let Ok(assets) = read_json(&root.join("assets/assets.json")) else {
        return vec![];
    };
    let Some(assets) = assets.as_object() else {
        return vec![];
    };
    let mut out = vec![];
    for entry in assets.values() {
        if entry["content"] != "filters" || entry["off"] == true {
            continue;
        }
        let urls: Vec<&str> = match &entry["contentURL"] {
            Value::String(s) => vec![s.as_str()],
            Value::Array(a) => a.iter().filter_map(Value::as_str).collect(),
            _ => vec![],
        };
        let local = urls
            .into_iter()
            .filter(|u| !u.contains("://"))
            .filter_map(|u| inside(root, u))
            .find(|p| p.is_file());
        if let Some(text) = local
            .filter(|p| std::fs::metadata(p).is_ok_and(|m| m.len() <= MAX_BYTES))
            .and_then(|p| std::fs::read_to_string(p).ok())
        {
            out.push(text);
        }
    }
    out
}

/// Write `bytes` to `path` whole: a sibling written first, then moved over it.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("partial");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

/// Read the extension at `path`, convert its rules, and keep them in `into` (`rules.json`, with
/// `state.json` saying what they are). Slow-ish (tens of MB of JSON): off the main thread.
#[cfg_attr(windows, allow(dead_code))] // Windows installs the extension instead.
pub fn import_rules(path: &Path, into: &Path) -> Result<Imported, String> {
    let source = open_source(path, &into.join("unpacking"))?;
    let root = &source.root;
    let manifest = read_json(&root.join("manifest.json"))?;
    let (name, version, manifest_version) = describe(root, &manifest);
    let sets = rulesets(root, &manifest)?;
    if sets.is_empty() {
        return Err(t!("browser-adblock-no-rules", name = name));
    }
    let mut rules = vec![];
    let mut unreadable = 0;
    for (_, set) in &sets {
        for rule in set {
            match serde_json::from_value::<convert::DnrRule>(rule.clone()) {
                Ok(r) => rules.push(r),
                Err(_) => unreadable += 1,
            }
        }
    }
    let lists = filter_lists(root);
    let cosmetic = convert::cosmetic_rules(lists.iter().map(String::as_str));
    let converted = convert::convert(&rules, cosmetic);
    let stats = &converted.stats;
    let mut skipped_by: Vec<(convert::Skip, usize)> =
        stats.skipped.iter().map(|(k, n)| (*k, *n)).collect();
    if unreadable > 0 {
        skipped_by.push((convert::Skip::Unreadable, unreadable));
    }
    skipped_by.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
    let imported = Imported {
        name,
        version,
        manifest_version,
        source: path.to_path_buf(),
        rulesets: sets.iter().map(|(id, _)| id.clone()).collect(),
        total: stats.total + unreadable,
        active: stats.active,
        redirects: stats.redirects,
        skipped: stats.skipped_total() + unreadable,
        skipped_by,
        webkit_rules: stats.webkit_rules,
        cosmetic: stats.cosmetic,
        extension: false,
        extension_id: String::new(),
    };
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let all: Vec<&Value> = converted
        .network
        .iter()
        .chain(&converted.cosmetic)
        .collect();
    write_atomic(
        &into.join("rules.json"),
        &serde_json::to_vec(&all).map_err(|e| e.to_string())?,
    )?;
    save_state(into, &imported)?;
    Ok(imported)
}

/// Copy the extension at `path` into `dest` (replacing what was there), for WebView2 to run from
/// a folder that stays put (it drops an extension whose files change). Windows' import.
#[cfg_attr(not(windows), allow(dead_code))] // Tested everywhere; only Windows installs.
pub fn import_extension(path: &Path, dest: &Path, into: &Path) -> Result<Imported, String> {
    let source = open_source(path, &into.join("unpacking"))?;
    let manifest = read_json(&source.root.join("manifest.json"))?;
    let (name, version, manifest_version) = describe(&source.root, &manifest);
    let staging = dest.with_extension("partial");
    let _ = std::fs::remove_dir_all(&staging);
    copy_dir(&source.root, &staging).map_err(|e| {
        let _ = std::fs::remove_dir_all(&staging);
        t!("browser-adblock-copy-failed", error = e.to_string())
    })?;
    // The store's signatures: Chromium won't load an unpacked folder that has them.
    let _ = std::fs::remove_dir_all(staging.join("_metadata"));
    let _ = std::fs::remove_dir_all(dest);
    std::fs::rename(&staging, dest).map_err(|e| e.to_string())?;
    let imported = Imported {
        name,
        version,
        manifest_version,
        source: path.to_path_buf(),
        extension: true,
        ..Default::default()
    };
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    save_state(into, &imported)?;
    Ok(imported)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target)?;
        }
        // Links are left behind: an extension's files are its own.
    }
    Ok(())
}

fn save_state(into: &Path, imported: &Imported) -> Result<(), String> {
    write_atomic(
        &into.join("state.json"),
        &serde_json::to_vec_pretty(imported).map_err(|e| e.to_string())?,
    )
}

pub fn load_state(from: &Path) -> Option<Imported> {
    let text = std::fs::read_to_string(from.join("state.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/// The lists to compile from what's kept in `from`, with `allowed` sites let through: each
/// list's identifier (a hash of its JSON: the same rules find the same compiled list) and JSON.
///
/// Network rules and element hiding go in lists of their own. In one list, every request a page
/// makes is checked against each hiding rule's sites too (they match any URL): measured on a
/// news site, its DOMContentLoaded came about half a second later, and the list took nearly
/// twice as long to compile. Apart, nothing changes what blocks: the hiding came after every
/// network rule, so no network rule could undo it; the allowed sites end each list.
#[cfg_attr(windows, allow(dead_code))] // Windows installs the extension instead.
pub fn prepared_lists(from: &Path, allowed: &[String]) -> Result<Vec<(String, String)>, String> {
    let rules = match read_json(&from.join("rules.json"))? {
        Value::Array(rules) => rules,
        _ => return Err(t!("browser-adblock-damaged")),
    };
    let (hiding, network): (Vec<Value>, Vec<Value>) = rules
        .into_iter()
        .partition(|r| r["action"]["type"] == "css-display-none");
    let mut lists = convert::Converted::lists(&network, allowed);
    if !hiding.is_empty() {
        lists.extend(convert::Converted::lists(&hiding, allowed));
    }
    Ok(lists
        .into_iter()
        .map(|json| {
            (
                format!("{LIST_PREFIX}{:016x}", fnv1a(json.as_bytes())),
                json,
            )
        })
        .collect())
}

/// The compiled lists' identifiers start so (any other in the store is an old one).
#[cfg_attr(windows, allow(dead_code))] // Windows installs the extension instead.
pub const LIST_PREFIX: &str = "trek-adblock-";

/// FNV-1a: a hash that stays the same from one build to the next (std's may not).
#[cfg_attr(windows, allow(dead_code))] // Windows installs the extension instead.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Windows: the imported extension's folder among the Browser's extensions.
#[cfg(windows)]
const EXTENSION_FOLDER: &str = "ublock-origin-imported";

/// The ad blocker every Browser shares: what's imported, and (macOS, Linux) the compiled lists.
pub struct AdBlocker {
    pub imported: Option<Imported>,
    /// What's under way ("Importing…"), while something is.
    pub busy: Option<String>,
    pub error: Option<String>,
    /// The compiled lists (macOS, Linux), for the views.
    #[cfg(not(windows))]
    lists: Vec<webkit::List>,
    /// The sites allowed in the lists compiled (`None`: nothing compiled yet).
    #[cfg(not(windows))]
    built_for: Option<Vec<String>>,
    /// The sites the lists should allow (the last asked for).
    #[cfg(not(windows))]
    wanted: Vec<String>,
    /// An extension imported and waiting for a Browser view to install it into (Windows).
    #[cfg(windows)]
    pending: Option<PathBuf>,
    /// Whether the imported extension is on, as WebView2 last said (Windows; `None`: not asked
    /// yet). Trek's own blocker stays off while it is, so that never both block.
    #[cfg(windows)]
    own_on: Option<bool>,
    /// WebView2 is being asked that (Windows).
    #[cfg(windows)]
    own_asked: bool,
    /// The user has just turned the imported extension on: Trek's own blocker goes off for it.
    #[cfg(windows)]
    own_turned_on: bool,
    /// Where to say how an import went, once it's ready (or failed).
    announce: Option<WeakEntity<Workspace>>,
    _task: Option<Task<()>>,
    /// Trek's own blocker: where it stands, and its work under way.
    pub blocker: Blocker,
    blocker_task: Option<Task<()>>,
    blocker_lists: Vec<webkit::List>,
    /// Looks at the lists again every few hours while Trek runs (they change daily).
    blocker_timer: Option<Task<()>>,
}

/// Where Trek's own blocker stands, for the menu and Settings.
#[derive(Debug, Clone, Default)]
pub struct Blocker {
    /// What's under way ("Fetching uBlock Origin's lists…"), while something is.
    pub busy: Option<String>,
    pub error: Option<String>,
    pub stats: Option<engine::Stats>,
    /// uBlock Origin's release its scriptlets came from, and how many there are.
    pub release: String,
    pub scriptlets: usize,
    /// Lists that couldn't be fetched last time (their last copy is used).
    pub failed: Vec<String>,
    /// When the lists were last built, and what the user's own filters were then.
    pub built: Option<std::time::Instant>,
    built_with: Option<Vec<String>>,
    /// What the engine and the lists in use were made from; `None` while uBlock Origin's
    /// scriptlets are missing from it, so that the next look reads them.
    made: Option<build::Keys>,
    /// What was asked while a build ran (on, sites let through, the user's filters): built next.
    wanted: Option<(bool, Vec<String>, Vec<String>)>,
    /// What was asked last (for the periodic look at the lists).
    last: Option<(bool, Vec<String>, Vec<String>)>,
}

/// The compiled lists' prefix in WebKit's store for Trek's own blocker.
#[cfg(not(windows))]
pub const BLOCKER_PREFIX: &str = "trek-blocker-";

/// A WebKit list's rules (JSON), for when it isn't in the store compiled.
#[cfg(not(windows))]
pub enum Rules {
    Text(String),
    /// Read only when needed, and not copied into Trek's memory: they're tens of megabytes.
    File(PathBuf),
}

struct Shared(Entity<AdBlocker>);
impl Global for Shared {}

impl AdBlocker {
    /// The shared ad blocker (made, from what's kept, on first use).
    pub fn get(cx: &mut App) -> Entity<Self> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let entity = cx.new(|_| Self {
            imported: load_state(&dir()),
            busy: None,
            error: None,
            #[cfg(not(windows))]
            lists: vec![],
            #[cfg(not(windows))]
            built_for: None,
            #[cfg(not(windows))]
            wanted: vec![],
            #[cfg(windows)]
            pending: None,
            #[cfg(windows)]
            own_on: None,
            #[cfg(windows)]
            own_asked: false,
            #[cfg(windows)]
            own_turned_on: false,
            announce: None,
            _task: None,
            blocker: Blocker::default(),
            blocker_task: None,
            blocker_lists: vec![],
            blocker_timer: None,
        });
        cx.set_global(Shared(entity.clone()));
        entity
    }

    /// The lists for the views (macOS, Linux): empty until compiled.
    #[cfg(not(windows))]
    pub fn lists(&self) -> &[webkit::List] {
        &self.lists
    }

    /// The extension folder a Browser should install (Windows), taken once.
    #[cfg(windows)]
    pub fn take_pending(&mut self) -> Option<PathBuf> {
        self.pending.take()
    }

    /// Whether extension `ext` is the uBlock Origin the user imported (Windows).
    #[cfg(windows)]
    pub fn is_own(&self, ext: &super::browser_extensions::Extension) -> bool {
        self.imported.as_ref().is_some_and(|i| {
            i.extension
                && match i.extension_id.as_str() {
                    "" => i.name == ext.name,
                    id => id == ext.id,
                }
        })
    }

    /// Whether the imported extension is on, or may be: WebView2 hasn't said (Windows).
    #[cfg(windows)]
    pub fn own_blocks(&self) -> bool {
        self.imported.as_ref().is_some_and(|i| i.extension) && self.own_on != Some(false)
    }

    /// Whether WebView2 is to be asked about the imported extension now (Windows): once. When it
    /// can't say, the extension counts as on until the user turns Trek's own blocker on.
    #[cfg(windows)]
    pub fn ask_own(&mut self) -> bool {
        let there = self.imported.as_ref().is_some_and(|i| i.extension);
        let ask = there && self.own_on.is_none() && !self.own_asked && self.pending.is_none();
        self.own_asked |= ask;
        ask
    }

    /// The imported extension was found on or off, or WebView2 couldn't say or change that
    /// (Windows).
    #[cfg(windows)]
    pub fn own_is(&mut self, on: Result<bool, String>) {
        self.blocker.error = None;
        match on {
            Ok(on) => self.own_on = Some(on),
            Err(e) => {
                tracing::warn!("adblock: the imported extension: {e}");
                self.blocker.error = Some(e);
            }
        }
    }

    /// The user turned the imported extension on or off, or removed it (Windows).
    #[cfg(windows)]
    pub fn own_changed(&mut self, on: bool, cx: &mut Context<Self>) {
        self.own_on = Some(on);
        self.own_turned_on = on;
        cx.notify();
    }

    /// The import is installed as extension `id`, and on (Windows).
    #[cfg(windows)]
    pub fn own_installed(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(imported) = &mut self.imported {
            imported.extension_id = id;
            if let Err(e) = save_state(&dir(), imported) {
                tracing::warn!("adblock: couldn't keep the import's id: {e}");
            }
        }
        self.own_changed(true, cx);
    }

    /// Whether the user has turned the imported extension on since this was last asked (Windows).
    #[cfg(windows)]
    pub fn take_own_turned_on(&mut self) -> bool {
        std::mem::take(&mut self.own_turned_on)
    }

    /// Import the extension at `path`; then (macOS, Linux) compile its rules with `allowed` sites let
    /// through, or (Windows) leave it for a Browser to install.
    pub fn import(
        &mut self,
        path: PathBuf,
        allowed: Vec<String>,
        announce: WeakEntity<Workspace>,
        cx: &mut Context<Self>,
    ) {
        self.busy = Some(t!("browser-adblock-importing"));
        self.error = None;
        self.announce = Some(announce);
        #[cfg(not(windows))]
        let work = cx.background_spawn(async move { import_rules(&path, &dir()) });
        #[cfg(windows)]
        let dest = super::browser_extensions::extensions_dir().join(EXTENSION_FOLDER);
        #[cfg(windows)]
        let work = {
            let dest = dest.clone();
            cx.background_spawn(async move { import_extension(&path, &dest, &dir()) })
        };
        let _ = &allowed;
        self._task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match result {
                    Ok(imported) => {
                        this.imported = Some(imported);
                        #[cfg(not(windows))]
                        {
                            this.built_for = None;
                            this.compile(allowed, cx);
                        }
                        #[cfg(windows)]
                        {
                            this.pending = Some(dest);
                        }
                    }
                    Err(e) => {
                        this.say(t!("browser-adblock-import-failed", error = &e), cx);
                        this.error = Some(e);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Tell the workspace an import asked to hear (once).
    fn say(&mut self, message: String, cx: &mut Context<Self>) {
        if let Some(ws) = self.announce.take() {
            let _ = ws.update(cx, |_, cx| {
                cx.emit(WorkspaceEvent::Toast {
                    message,
                    undo: None,
                })
            });
        }
    }

    /// Forget the import: its rules, its compiled lists (macOS, Linux) or its copy (Windows: the
    /// extension itself is removed from the Extensions page).
    pub fn remove(&mut self, cx: &mut Context<Self>) {
        self.imported = None;
        self.error = None;
        self.busy = None;
        self._task = None;
        #[cfg(windows)]
        {
            self.own_on = None;
            self.own_asked = false;
            self.own_turned_on = false;
        }
        #[cfg(not(windows))]
        {
            self.lists.clear();
            self.built_for = None;
            webkit::prune(vec![]);
        }
        // WebView2 drops an extension whose folder changes: removing it removes the extension.
        #[cfg(windows)]
        let _ = std::fs::remove_dir_all(
            super::browser_extensions::extensions_dir().join(EXTENSION_FOLDER),
        );
        let _ = std::fs::remove_file(dir().join("rules.json"));
        let _ = std::fs::remove_file(dir().join("state.json"));
        cx.notify();
    }

    /// Have the lists let `allowed` sites through (compiling them when that changed; a set
    /// compiled before is found again at once).
    #[cfg(not(windows))]
    pub fn compile(&mut self, allowed: Vec<String>, cx: &mut Context<Self>) {
        self.wanted = allowed.clone();
        if self.imported.as_ref().is_none_or(|i| i.extension)
            || self.built_for.as_ref() == Some(&allowed)
            || self.busy.is_some()
        {
            return;
        }
        self.busy = Some(t!("browser-adblock-compiling"));
        self.error = None;
        let prepared = {
            let allowed = allowed.clone();
            cx.background_spawn(async move { prepared_lists(&dir(), &allowed) })
        };
        self._task = Some(cx.spawn(async move |this, cx| {
            let loaded = match prepared.await {
                Ok(lists) => webkit::load(
                    lists
                        .into_iter()
                        .map(|(id, json)| (id, Rules::Text(json)))
                        .collect(),
                )
                .recv()
                .await
                .unwrap_or_else(|_| Err(t!("browser-webkit-silent"))),
                Err(e) => Err(e),
            };
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match loaded {
                    Ok(loaded) => {
                        tracing::info!(
                            "adblock: {} list(s) ready in {:?} ({} compiled)",
                            loaded.lists.len(),
                            loaded.took,
                            loaded.compiled
                        );
                        this.lists = loaded.lists;
                        this.built_for = Some(allowed);
                        if let Some(imported) = &this.imported {
                            let line = format!("{}: {}", imported.title(), imported.summary());
                            this.say(line, cx);
                        }
                    }
                    Err(e) => {
                        tracing::warn!("adblock: {e}");
                        this.say(t!("browser-adblock-compile-failed", error = &e), cx);
                        this.error = Some(e);
                        // Not again for the same sites (it would fail the same way).
                        this.built_for = Some(allowed);
                    }
                }
                // Asked for other sites meanwhile: those next.
                let wanted = this.wanted.clone();
                this.compile(wanted, cx);
                cx.notify();
            });
        }));
        cx.notify();
    }
}

impl AdBlocker {
    /// The user turned the blocker on: a build that failed is tried again now, not at the next
    /// check hours from now.
    pub fn retry_failed(&mut self) {
        if self.blocker.error.is_some() {
            self.blocker.built = None;
        }
    }

    /// Run Trek's own blocker as the settings say: `on`, with `allowed` sites let through and the
    /// user's own filters `mine`. The first time (and when its lists are due, or `refresh`), it
    /// fetches uBlock Origin's lists and release, reads its scriptlets, builds the engine and
    /// compiles WebKit's lists (found again at once when compiled before; nothing at all when the
    /// lists turn out as they were); otherwise only what's let through changes, at once.
    pub fn run_blocker(
        &mut self,
        on: bool,
        allowed: Vec<String>,
        mine: Vec<String>,
        refresh: bool,
        cx: &mut Context<Self>,
    ) {
        self.blocker.last = Some((on, allowed.clone(), mine.clone()));
        if !on {
            // A build under way ends here: its lists would go on views that are to have none.
            self.blocker_task = None;
            self.blocker.busy = None;
            self.blocker.wanted = None;
            page::set(false, allowed, None, self.blocker_lists.clone());
            if !build::WEBKIT {
                // The engine went with it: opened again from its file when it's turned on.
                self.blocker.made = None;
                self.blocker.built = None;
            }
            cx.notify();
            return;
        }
        let fresh = self.blocker.built_with.as_ref() == Some(&mine)
            && self
                .blocker
                .built
                .is_some_and(|t| t.elapsed() < Duration::from_secs(6 * 3600));
        if self.blocker.busy.is_some() {
            // After the build under way, with these.
            self.blocker.wanted = Some((on, allowed.clone(), mine));
            page::set(true, allowed, None, self.blocker_lists.clone());
            return;
        }
        if fresh && !refresh {
            // The engine as it is; only on, off or what's let through changes.
            page::set(true, allowed, None, self.blocker_lists.clone());
            return;
        }
        self.blocker.busy = Some(t!("browser-blocker-fetching"));
        self.blocker.error = None;
        cx.notify();
        // While Trek runs, the lists are looked at again every few hours (each is fetched when
        // its own interval has passed: the quick fixes daily, most every four days).
        if self.blocker_timer.is_none() {
            self.blocker_timer = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_secs(6 * 3600))
                        .await;
                    let again = this.update(cx, |this, cx| {
                        if let Some((on, allowed, mine)) = this.blocker.last.clone() {
                            this.run_blocker(on, allowed, mine, false, cx);
                        }
                    });
                    if again.is_err() {
                        break;
                    }
                }
            }));
        }
        let base = dir();
        let made = self.blocker.made;
        self.blocker_task = Some(cx.spawn(async move |this, cx| {
            let result = build_blocker(base, mine.clone(), refresh, made, &this, cx).await;
            let _ = this.update(cx, |this, cx| {
                this.blocker.busy = None;
                match result {
                    Ok(Build::Same { failed }) => {
                        tracing::info!("adblock: Trek's blocker: the lists are as they were");
                        this.blocker.failed = failed;
                        this.blocker.built = Some(std::time::Instant::now());
                        this.blocker.built_with = Some(mine);
                        page::set(true, allowed, None, this.blocker_lists.clone());
                    }
                    Ok(Build::New(engine, lists, built)) => {
                        tracing::info!(
                            "adblock: Trek's blocker: {} lists, {} network filters, {} WebKit rules in {} lists, made in {:?}; {} scriptlets from uBlock Origin {}",
                            built.stats.lists,
                            built.stats.network,
                            built.stats.rules,
                            built.stats.webkit_lists,
                            built.stats.took,
                            built.scriptlets,
                            built.release
                        );
                        this.blocker.stats = Some(built.stats);
                        this.blocker.release = built.release;
                        this.blocker.scriptlets = built.scriptlets;
                        this.blocker.failed = built.failed;
                        this.blocker.made = built.whole.then_some(built.keys);
                        this.blocker.built = Some(std::time::Instant::now());
                        this.blocker.built_with = Some(mine);
                        this.blocker_lists = lists.clone();
                        page::set(true, allowed, Some(engine), lists);
                    }
                    Err(e) => {
                        tracing::warn!("adblock: Trek's blocker: {e}");
                        this.blocker.error = Some(e);
                        // Not again before the next check.
                        this.blocker.built = Some(std::time::Instant::now());
                        this.blocker.built_with = Some(mine);
                    }
                }
                // Asked for more meanwhile (another element picked): that next.
                if let Some((on, allowed, mine)) = this.blocker.wanted.take() {
                    this.run_blocker(on, allowed, mine, false, cx);
                }
                cx.notify();
            });
        }));
    }
}

/// Stops what runs on Trek's runtime when it goes.
struct StopOnDrop(tokio::task::AbortHandle);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The menu's line on Trek's blocker: "9 lists · 312,000 network filters → 140,000 WebKit rules ·
/// 160 scriptlets (uBlock Origin 1.77.2)" (without the WebKit rules where there are none).
pub fn blocker_summary(stats: &engine::Stats, state: &Blocker) -> String {
    let mut parts = vec![if build::WEBKIT {
        t!(
            "browser-blocker-rules",
            lists = stats.lists,
            filters = thousands(stats.network),
            rules = thousands(stats.rules)
        )
    } else {
        t!(
            "browser-blocker-filters",
            lists = stats.lists,
            filters = thousands(stats.network)
        )
    }];
    if state.scriptlets > 0 {
        parts.push(t!(
            "browser-blocker-scriptlets",
            count = state.scriptlets,
            version = &state.release
        ));
    }
    if !state.failed.is_empty() {
        parts.push(t!("browser-blocker-stale", count = state.failed.len()));
    }
    parts.join(" · ")
}

/// What a build of Trek's blocker came to.
struct Built {
    stats: engine::Stats,
    release: String,
    scriptlets: usize,
    failed: Vec<String>,
    keys: build::Keys,
    /// uBlock Origin's scriptlets were read.
    whole: bool,
}

enum Build {
    /// The lists are the ones the engine in use was made from.
    Same {
        failed: Vec<String>,
    },
    New(std::sync::Arc<engine::Pages>, Vec<webkit::List>, Built),
}

/// Run `work` on Trek's runtime; dropped, it stops.
async fn on_runtime<T: Send + 'static>(
    work: impl Future<Output = T> + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = async_channel::bounded(1);
    let running = trek_core::runtime().spawn(async move {
        let _ = tx.send(work.await).await;
    });
    let _running = StopOnDrop(running.abort_handle());
    rx.recv().await.map_err(|_| t!("browser-blocker-stopped"))
}

/// Build Trek's blocker: fetch what's due, and unless that's what's in use already (`made`), read
/// the scriptlets, build the engine (`build`) and compile the WebKit lists.
async fn build_blocker(
    base: PathBuf,
    mine: Vec<String>,
    refresh: bool,
    made: Option<build::Keys>,
    this: &WeakEntity<AdBlocker>,
    cx: &mut AsyncApp,
) -> Result<Build, String> {
    let say = |cx: &mut AsyncApp, what: String| {
        let _ = this.update(cx, |this, cx| {
            this.blocker.busy = Some(what);
            cx.notify();
        });
    };
    // The lists and uBlock Origin's release, from the web, on Trek's runtime. Turned off
    // meanwhile, this is dropped, and the downloads stop with it.
    let (failed, release) = on_runtime({
        let base = base.clone();
        async move {
            let (_fetched, failed) = lists::refresh(&base, refresh).await;
            // The pinned release (fetched once, checked against its hash).
            (failed, scriptlets::fetch(&base).await)
        }
    })
    .await?;
    let user = mine.join("\n");
    let keys = cx
        .background_spawn({
            let (base, user) = (base.clone(), user.clone());
            async move { build::keys(&base, &user) }
        })
        .await
        .ok_or_else(|| t!("browser-blocker-no-lists"))?;
    if made == Some(keys) {
        return Ok(Build::Same { failed });
    }
    // Scriptlets: read from the release once (the web view evaluates its modules), then kept.
    say(cx, t!("browser-blocker-scriptlets-reading"));
    let mut resources = vec![];
    let mut isolated = std::collections::HashSet::new();
    let mut release_name = String::new();
    let mut whole = false;
    if let Ok(release) = &release {
        release_name = scriptlets::UBO_VERSION.to_string();
        // Kept by the release and by how Trek reads it (`bundle`): a Trek that reads it another
        // way reads it again.
        let cache = release.join(scriptlets::cache_name());
        let json = match std::fs::read_to_string(&cache) {
            Ok(json) => Ok(json),
            Err(_) => {
                // Read and put together off the main thread; only the web view's evaluation is
                // on it.
                let bundled = cx
                    .background_spawn({
                        let release = release.clone();
                        async move { scriptlets::bundle(&release) }
                    })
                    .await;
                match bundled {
                    Ok(script) => {
                        let answer = cx
                            .update(|_cx| {
                                // A Browser with no view yet hasn't started it.
                                #[cfg(target_os = "linux")]
                                crate::linux_gtk::ready(_cx);
                                page::evaluate(script)
                            })
                            .recv()
                            .await
                            .map_err(|_| silent())
                            .and_then(|a| a);
                        if let Ok(json) = &answer {
                            let _ = std::fs::write(&cache, json);
                        }
                        answer
                    }
                    Err(e) => Err(e),
                }
            }
        };
        match json.and_then(|j| {
            serde_json::from_str::<Vec<scriptlets::Scriptlet>>(&j).map_err(|e| e.to_string())
        }) {
            Ok(list) => {
                isolated = scriptlets::isolated_functions(&list);
                resources = scriptlets::resources(&list);
                whole = !resources.is_empty();
            }
            Err(e) => tracing::warn!("adblock: uBlock Origin's scriptlets: {e}"),
        }
        resources.extend(scriptlets::redirect_resources(release));
    } else if let Err(e) = &release {
        tracing::warn!("adblock: uBlock Origin's release: {e}");
    }
    let scriptlet_count = resources.len();
    // The engine and the WebKit rules: made in a process of their own unless they're there from
    // before, then opened off the main thread.
    say(cx, t!("browser-blocker-building"));
    let prepare = |rules_again: bool| {
        let (base, user) = (base.clone(), user.clone());
        async move {
            on_runtime(async move {
                build::prepare(&base, &user, keys, rules_again, build::helper()).await
            })
            .await?
        }
    };
    let open = |cx: &mut AsyncApp| {
        let base = base.clone();
        cx.background_spawn(async move { build::open(&base, keys) })
    };
    let mut stats = prepare(false).await?;
    let started = std::time::Instant::now();
    let mut engine = match open(cx).await {
        Ok(engine) => engine,
        Err(e) => {
            tracing::warn!("adblock: the engine kept from before is made again: {e}");
            prepare(false).await?;
            open(cx).await?
        }
    };
    let engine = cx
        .background_spawn(async move {
            engine.use_resources(resources);
            std::sync::Arc::new(engine::Pages { engine, isolated })
        })
        .await;
    stats.engine_took = started.elapsed();
    #[cfg(windows)]
    let lists = {
        // WebView2 asks the engine itself.
        cx.background_spawn(async move { build::tidy(&base, keys) })
            .await;
        vec![]
    };
    #[cfg(not(windows))]
    let lists = {
        say(cx, t!("browser-blocker-compiling"));
        let count = stats.webkit_lists;
        let load = |cx: &mut AsyncApp| {
            let lists = (0..count)
                .map(|i| {
                    (
                        format!("{BLOCKER_PREFIX}{i}-{:016x}", keys.rules),
                        Rules::File(build::rules_path(&base, keys, i)),
                    )
                })
                .collect();
            let loading = cx.update(|_| webkit::load_in(lists, BLOCKER_PREFIX));
            async move {
                loading
                    .recv()
                    .await
                    .unwrap_or_else(|_| Err(t!("browser-webkit-silent")))
            }
        };
        let mut loaded = load(cx).await;
        // The rules are gone once compiled, and WebKit may drop what it compiled (an update of it):
        // made again. Rules it refused wouldn't come out any better.
        if let Err(e) = &loaded
            && !build::rules_there(&base, keys, count)
        {
            tracing::info!("adblock: WebKit's rules are made again: {e}");
            prepare(true).await?;
            loaded = load(cx).await;
        }
        cx.background_spawn({
            let base = base.clone();
            async move { build::tidy(&base, keys) }
        })
        .await;
        let loaded = loaded?;
        tracing::info!(
            "adblock: Trek's blocker: {} WebKit lists ready in {:?} ({} compiled)",
            loaded.lists.len(),
            loaded.took,
            loaded.compiled
        );
        stats.webkit_took = loaded.took;
        stats.compiled = loaded.compiled;
        loaded.lists
    };
    Ok(Build::New(
        engine,
        lists,
        Built {
            stats,
            release: release_name,
            scriptlets: scriptlet_count,
            failed,
            keys,
            whole,
        },
    ))
}

/// Whether a page on `url` is blocked on: the blocker `on`, and its site not let through.
fn blocks(on: bool, allowed: &[String], url: &str) -> bool {
    // Not a web page (Trek's own, a file): nothing to block or hide.
    on && site_of(url).is_some_and(|site| !allowed.contains(&site))
}

/// Whether the user is told what Trek's own blocker downloads before it's on: everywhere but on a
/// Mac.
pub const ASKS_FIRST: bool = !cfg!(target_os = "macos");

/// Whether Trek's own blocker is on: on a Mac unless turned off; on Linux and Windows once the
/// user has turned it on, where the menu says what that downloads. Nothing is fetched before.
pub fn blocker_on(settings: &trek_core::settings::Browser) -> bool {
    !settings.blocker_off && (settings.blocker_agreed || !ASKS_FIRST)
}

/// The web view gave no answer.
fn silent() -> String {
    if cfg!(windows) {
        t!("browser-webview2-silent")
    } else {
        t!("browser-webkit-silent")
    }
}

/// Turn the ad blocker on or off for every Browser (the setting, then each Browser's views).
pub fn set_enabled(ws: &Entity<Workspace>, on: bool, cx: &mut App) {
    let allowed = ws.update(cx, |ws, cx| {
        ws.settings.browser.ad_blocker = on;
        ws.save_settings(cx);
        ws.settings.browser.ad_allow.clone()
    });
    AdBlocker::get(cx).update(cx, |a, cx| {
        #[cfg(not(windows))]
        if on {
            a.compile(allowed, cx);
        }
        #[cfg(windows)]
        let _ = (a, allowed);
        cx.notify();
    });
}

/// Ask for the extension's folder (or, on macOS, a .zip / .crx of it) and import it, turning the
/// ad blocker on.
pub fn pick_and_import(ws: Entity<Workspace>, cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        // WebView2's picker takes folders or files, not both: there, the unpacked folder.
        files: cfg!(target_os = "macos"),
        directories: true,
        multiple: false,
        prompt: Some(t!("browser-adblock-import-button").into()),
    });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(paths))) = picked.await else {
            return;
        };
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        cx.update(|cx| import(&ws, path, cx));
    })
    .detach();
}

/// Import the extension at `path` (a first import or "Re-import"), turning the ad blocker on.
pub fn import(ws: &Entity<Workspace>, path: PathBuf, cx: &mut App) {
    let allowed = ws.update(cx, |ws, cx| {
        ws.settings.browser.ad_blocker = true;
        ws.save_settings(cx);
        ws.settings.browser.ad_allow.clone()
    });
    let announce = ws.downgrade();
    AdBlocker::get(cx).update(cx, |a, cx| a.import(path, allowed, announce, cx));
}

/// WebKit's side (macOS): a content-rule-list store in Trek's data folder, lists found in it by
/// identifier or compiled into it, and put on views.
#[cfg(target_os = "macos")]
pub mod webkit {
    use super::{LIST_PREFIX, Rules, build};
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::{AnyThread as _, MainThreadMarker};
    use objc2_foundation::{NSArray, NSError, NSString, NSURL, NSUTF8StringEncoding};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::time::{Duration, Instant};
    use trek_i18n::t;

    pub type List = Retained<WKContentRuleList>;

    /// Whether `a` and `b` are the same compiled list.
    pub fn same(a: &List, b: &List) -> bool {
        Retained::as_ptr(a) == Retained::as_ptr(b)
    }

    pub struct Loaded {
        pub lists: Vec<List>,
        /// How many had to be compiled (the rest were in the store).
        pub compiled: usize,
        pub took: Duration,
    }

    fn store(mtm: MainThreadMarker) -> Option<Retained<WKContentRuleListStore>> {
        let dir = super::dir().join("compiled");
        std::fs::create_dir_all(&dir).ok()?;
        let path = NSString::from_str(&dir.to_string_lossy());
        let url = NSURL::fileURLWithPath_isDirectory(&path, true);
        // SAFETY: main thread; a file URL.
        unsafe { WKContentRuleListStore::storeWithURL(Some(&url), mtm) }
    }

    fn message(error: *mut NSError) -> String {
        // SAFETY: WebKit hands a valid error or nil.
        unsafe { error.as_ref() }
            .map(|e| e.localizedDescription().to_string())
            .unwrap_or_else(|| t!("browser-adblock-not-compiled"))
    }

    /// `rules` as WebKit takes them. A file's are the file itself, mapped until the string goes.
    fn text(rules: Rules) -> Result<Retained<NSString>, String> {
        let path = match rules {
            Rules::Text(json) => return Ok(NSString::from_str(&json)),
            Rules::File(path) => path,
        };
        let map = build::map(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let bytes = NonNull::from(&map[..]).cast();
        let len = map.len();
        let unmap = RcBlock::new(move |_: NonNull<c_void>, _: usize| {
            // The string keeps this block, and the block the file.
            let _ = &map;
        });
        // SAFETY: the bytes stay as they are for as long as the block that owns them does.
        unsafe {
            NSString::initWithBytesNoCopy_length_encoding_deallocator(
                NSString::alloc(),
                bytes,
                len,
                NSUTF8StringEncoding,
                Some(&unmap),
            )
        }
        .ok_or_else(|| t!("browser-adblock-not-compiled"))
    }

    struct Waiting {
        got: Vec<Option<List>>,
        left: usize,
        compiled: usize,
        error: Option<String>,
        started: Instant,
        tx: async_channel::Sender<Result<Loaded, String>>,
        keep: Vec<String>,
        prefix: &'static str,
    }

    fn arrived(waiting: &Rc<RefCell<Waiting>>, ix: usize, list: Result<List, String>) {
        let mut w = waiting.borrow_mut();
        match list {
            Ok(list) => w.got[ix] = Some(list),
            Err(e) => w.error = Some(e),
        }
        w.left -= 1;
        if w.left > 0 {
            return;
        }
        let answer = match w.error.take() {
            Some(e) => Err(e),
            None => Ok(Loaded {
                lists: w.got.drain(..).flatten().collect(),
                compiled: w.compiled,
                took: w.started.elapsed(),
            }),
        };
        let keep = std::mem::take(&mut w.keep);
        let prefix = w.prefix;
        let _ = w.tx.try_send(answer);
        drop(w);
        prune_in(keep, prefix);
    }

    /// Find each of `lists` (identifier, rules) in the store, or compile it there (WebKit works
    /// off the main thread and answers on it); then drop the store's other lists.
    pub fn load(lists: Vec<(String, Rules)>) -> async_channel::Receiver<Result<Loaded, String>> {
        load_in(lists, LIST_PREFIX)
    }

    /// `load`, for lists whose identifiers start with `prefix` (only those of the store's lists
    /// are dropped): Trek's own blocker keeps its lists apart from an imported uBlock Origin's.
    pub fn load_in(
        lists: Vec<(String, Rules)>,
        prefix: &'static str,
    ) -> async_channel::Receiver<Result<Loaded, String>> {
        let (tx, rx) = async_channel::bounded(1);
        let Some(mtm) = MainThreadMarker::new() else {
            let _ = tx.try_send(Err("Not on the main thread.".into()));
            return rx;
        };
        let Some(store) = store(mtm) else {
            let _ = tx.try_send(Err(t!("browser-adblock-no-store")));
            return rx;
        };
        let waiting = Rc::new(RefCell::new(Waiting {
            got: vec![None; lists.len()],
            left: lists.len(),
            compiled: 0,
            error: None,
            started: Instant::now(),
            tx: tx.clone(),
            keep: lists.iter().map(|(id, _)| id.clone()).collect(),
            prefix,
        }));
        if lists.is_empty() {
            let _ = tx.try_send(Ok(Loaded {
                lists: vec![],
                compiled: 0,
                took: Duration::ZERO,
            }));
            prune_in(vec![], prefix);
            return rx;
        }
        for (ix, (id, rules)) in lists.into_iter().enumerate() {
            let (waiting, compile_store) = (waiting.clone(), store.clone());
            let rules = RefCell::new(Some(rules));
            let identifier = NSString::from_str(&id);
            let looked_up = RcBlock::new(move |list: *mut WKContentRuleList, _: *mut NSError| {
                // SAFETY: WebKit hands a valid list or nil, on the main thread.
                if let Some(list) = unsafe { Retained::retain(list) } {
                    arrived(&waiting, ix, Ok(list));
                    return;
                }
                let Some(rules) = rules.borrow_mut().take() else {
                    return;
                };
                let json = match text(rules) {
                    Ok(json) => json,
                    Err(e) => {
                        arrived(&waiting, ix, Err(e));
                        return;
                    }
                };
                waiting.borrow_mut().compiled += 1;
                let waiting = waiting.clone();
                let compiled =
                    RcBlock::new(move |list: *mut WKContentRuleList, e: *mut NSError| {
                        // SAFETY: as above.
                        let list = unsafe { Retained::retain(list) }.ok_or_else(|| message(e));
                        arrived(&waiting, ix, list);
                    });
                // SAFETY: main thread; WebKit copies the block and the string.
                unsafe {
                    compile_store
                        .compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                            Some(&NSString::from_str(&id)),
                            Some(&json),
                            Some(&compiled),
                        );
                }
            });
            // SAFETY: main thread; WebKit copies the block.
            unsafe {
                store.lookUpContentRuleListForIdentifier_completionHandler(
                    Some(&identifier),
                    Some(&looked_up),
                );
            }
        }
        rx
    }

    /// Remove the store's lists other than `keep` (old imports, sites allowed before).
    pub fn prune(keep: Vec<String>) {
        prune_in(keep, LIST_PREFIX)
    }

    /// `prune`, for lists whose identifiers start with `prefix`.
    pub fn prune_in(keep: Vec<String>, prefix: &'static str) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let Some(store) = store(mtm) else {
            return;
        };
        let remover = store.clone();
        let listed = RcBlock::new(move |ids: *mut NSArray<NSString>| {
            // SAFETY: WebKit hands a valid array or nil, on the main thread.
            let Some(ids) = (unsafe { ids.as_ref() }) else {
                return;
            };
            for id in ids.iter() {
                let id = id.to_string();
                if id.starts_with(prefix) && !keep.contains(&id) {
                    let done = RcBlock::new(|_: *mut NSError| {});
                    // SAFETY: main thread; WebKit copies the block.
                    unsafe {
                        remover.removeContentRuleListForIdentifier_completionHandler(
                            Some(&NSString::from_str(&id)),
                            Some(&done),
                        );
                    }
                }
            }
        });
        // SAFETY: main thread; WebKit copies the block.
        unsafe { store.getAvailableContentRuleListIdentifiers(Some(&listed)) };
    }

    /// Take `remove` off `wv`'s pages and put `add` on, from its next load.
    pub fn apply(wv: &wry::WebView, remove: &[List], add: &[List]) {
        use wry::WebViewExtMacOS as _;
        let view: Retained<WKWebView> = Retained::into_super(wv.webview());
        // SAFETY: main thread (the views live there), a live view and lists.
        unsafe {
            let controller = view.configuration().userContentController();
            for list in remove {
                controller.removeContentRuleList(list);
            }
            for list in add {
                controller.addContentRuleList(list);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        LIST_PREFIX, import_extension, import_rules, load_state, prepared_lists, site_of, thousands,
    };
    use serde_json::Value;
    use std::io::Write as _;
    use std::path::{Path, PathBuf};

    #[test]
    fn linux_and_windows_block_only_once_turned_on() {
        let mut b = trek_core::settings::Browser::default();
        assert_eq!(super::blocker_on(&b), cfg!(target_os = "macos"));
        b.blocker_agreed = true;
        assert!(super::blocker_on(&b));
        b.blocker_off = true;
        assert!(!super::blocker_on(&b));
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("trek-adblock-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const MANIFEST: &str = r#"{
        "manifest_version": 2, "name": "__MSG_extName__", "version": "1.2.3",
        "default_locale": "en",
        "declarative_net_request": {"rule_resources": [
            {"id": "base", "enabled": true, "path": "rulesets/base.json"},
            {"id": "off", "enabled": false, "path": "rulesets/off.json"},
            {"id": "evil", "enabled": true, "path": "../outside.json"}
        ]}
    }"#;
    const RULES: &str = r#"[
        {"id": 1, "priority": 10, "action": {"type": "block"}, "condition": {"urlFilter": "||ads.com^"}},
        {"id": 2, "priority": 11, "action": {"type": "redirect", "redirect": {"extensionPath": "/noop.js"}},
            "condition": {"urlFilter": "||x.com/a.js", "resourceTypes": ["script"]}},
        {"id": 3, "action": {"type": "upgradeScheme"}, "condition": {}},
        {"id": 4, "condition": {}}
    ]"#;
    const ASSETS: &str = r#"{
        "easylist": {"content": "filters", "contentURL": ["https://x/easylist.txt", "assets/easylist.txt"]},
        "off": {"content": "filters", "off": true, "contentURL": "assets/off.txt"}
    }"#;

    fn write_extension(root: &Path) {
        let files = [
            ("manifest.json", MANIFEST),
            (
                "_locales/en/messages.json",
                r#"{"extName": {"message": "uBlock Origin"}}"#,
            ),
            ("rulesets/base.json", RULES),
            ("rulesets/off.json", "not even json"),
            ("assets/assets.json", ASSETS),
            ("assets/easylist.txt", "news.com##.ad-box\n##.generic\n"),
            ("assets/off.txt", "news.com##.never\n"),
        ];
        for (name, body) in files {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
    }

    #[test]
    fn a_folder_imports_its_enabled_rulesets_and_hiding() {
        let base = scratch("folder");
        let ext = base.join("ext");
        write_extension(&ext);
        let into = base.join("data");
        let imported = import_rules(&ext, &into).unwrap();
        assert_eq!(imported.title(), "uBlock Origin 1.2.3");
        assert_eq!(imported.manifest_version, 2);
        assert_eq!(imported.rulesets, vec!["base"]);
        assert_eq!(
            (
                imported.total,
                imported.active,
                imported.redirects,
                imported.skipped
            ),
            (4, 2, 1, 2)
        );
        assert_eq!(imported.cosmetic, 1);
        assert_eq!(
            imported.summary(),
            "4 rules → 2 active, 2 skipped (1 redirects as blocks); 1 element-hiding rules"
        );
        assert_eq!(load_state(&into), Some(imported));
        let lists = prepared_lists(&into, &["news.com".into()]).unwrap();
        assert_eq!(lists.len(), 2);
        let network: Vec<Value> = serde_json::from_str(&lists[0].1).unwrap();
        let hiding: Vec<Value> = serde_json::from_str(&lists[1].1).unwrap();
        // ads.com (two triggers: the rest, sub-frames), the redirect, the allow; the hiding, the
        // allow.
        assert_eq!(network.len(), 4);
        assert_eq!(network[3]["action"]["type"], "ignore-previous-rules");
        assert_eq!(hiding.len(), 2);
        assert_eq!(hiding[0]["action"]["type"], "css-display-none");
        assert_eq!(hiding[1]["action"]["type"], "ignore-previous-rules");
        assert_ne!(lists[0].0, lists[1].0);
        // The same rules, the same identifier; other sites, another.
        assert_eq!(
            prepared_lists(&into, &["news.com".into()]).unwrap()[0].0,
            lists[0].0
        );
        assert_ne!(prepared_lists(&into, &[]).unwrap()[0].0, lists[0].0);
        assert!(lists[0].0.starts_with(LIST_PREFIX));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn an_archive_of_the_folder_imports_too() {
        let base = scratch("zip");
        let ext = base.join("ext");
        write_extension(&ext);
        // A zip with the extension in a folder of its own, as a CRX.
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for name in [
            "manifest.json",
            "_locales/en/messages.json",
            "rulesets/base.json",
        ] {
            zip.start_file(
                format!("uBlock0.chromium/{name}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            zip.write_all(&std::fs::read(ext.join(name)).unwrap())
                .unwrap();
        }
        let zip = zip.finish().unwrap().into_inner();
        let mut crx = b"Cr24".to_vec();
        crx.extend(3u32.to_le_bytes());
        crx.extend(4u32.to_le_bytes());
        crx.extend([0u8; 4]);
        crx.extend(&zip);
        let file = base.join("ublock.crx");
        std::fs::write(&file, crx).unwrap();
        let into = base.join("data");
        let imported = import_rules(&file, &into).unwrap();
        assert_eq!((imported.total, imported.active), (4, 2));
        assert_eq!(imported.cosmetic, 0);
        // The scratch folder goes.
        assert!(!into.join("unpacking").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn without_rules_or_a_manifest_it_says_so() {
        let base = scratch("none");
        std::fs::write(
            base.join("manifest.json"),
            r#"{"name": "X", "version": "1"}"#,
        )
        .unwrap();
        let e = import_rules(&base, &base.join("data")).unwrap_err();
        assert!(e.contains("declarativeNetRequest"), "{e}");
        let empty = base.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        assert!(import_rules(&empty, &base.join("data")).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_extension_is_copied_for_webview2() {
        let base = scratch("copy");
        let ext = base.join("ext");
        write_extension(&ext);
        std::fs::create_dir_all(ext.join("_metadata")).unwrap();
        let dest = base.join("extensions/ublock");
        let imported = import_extension(&ext, &dest, &base.join("data")).unwrap();
        assert!(imported.extension);
        assert_eq!(imported.summary(), "Installed as a browser extension");
        assert!(dest.join("manifest.json").is_file());
        assert!(dest.join("rulesets/base.json").is_file());
        assert!(!dest.join("_metadata").exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Convert a real extension (`TREK_ADBLOCK_SOURCE`) into `TREK_ADBLOCK_OUT`, printing what
    /// became of its rules: for measuring against WebKit by hand.
    #[test]
    #[ignore]
    fn convert_a_real_extension() {
        let (Ok(source), Ok(out)) = (
            std::env::var("TREK_ADBLOCK_SOURCE"),
            std::env::var("TREK_ADBLOCK_OUT"),
        ) else {
            return;
        };
        let started = std::time::Instant::now();
        let imported = import_rules(Path::new(&source), Path::new(&out)).unwrap();
        let took = started.elapsed();
        let lists = prepared_lists(Path::new(&out), &[]).unwrap();
        for (i, (_, json)) in lists.iter().enumerate() {
            std::fs::write(Path::new(&out).join(format!("list-{i}.json")), json).unwrap();
        }
        println!(
            "{}\n{}\nconverted in {took:?}",
            imported.title(),
            imported.summary()
        );
        println!(
            "webkit rules: {} network + {} hiding",
            imported.webkit_rules, imported.cosmetic
        );
        println!("skipped: {:?}", imported.skipped_by);
    }

    #[test]
    fn sites_are_hosts_without_www() {
        assert_eq!(
            site_of("https://www.News.com/a?b").as_deref(),
            Some("news.com")
        );
        assert_eq!(site_of("http://user@x.org:8080/").as_deref(), Some("x.org"));
        assert_eq!(site_of("trek://start"), None);
        assert_eq!(site_of("https://"), None);
        assert_eq!(thousands(35864), "35,864");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1_000_000), "1,000,000");
    }
}
