//! App Store Connect, as a connection Trek runs for agents: zelentsov-dev/asc-mcp (MIT, Swift, the
//! App Store Connect API), built here from its pinned release, with the user's API key (issuer id,
//! key id, `.p8`) in the Keychain and nowhere else. Trek starts the server itself, with the key in
//! that process's environment alone, and agents reach its tools through `trek-mcp remote`
//! ([`SERVER`]): they never see the key, the server's config, or the tools that hand out a token.
//!
//! What a tool does decides how Trek treats a call ([`classify`]): reads and drafts run freely;
//! anything that publishes or is hard to undo (submitting for review, releasing, phased release
//! changes, prices, where it's on sale, deleting, expiring builds, Family Sharing, mail to
//! people…) waits for the user's own yes on an approval card, every time, at every access level.
//!
//! asc-mcp publishes no binaries and has no Homebrew formula: its supported install (Mint) builds
//! the tag from source. Trek does the same with no Mint: the tag's source archive, checked
//! against [`SOURCE_SHA256`] before anything is unpacked, then `swift build` with Xcode's Swift
//! into Trek's own data folder ([`install`]).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The name sessions get the server by (`mcp__trek-app-store-connect__…`): one of Trek's own, so
/// a server of the user's can never take it.
pub const SERVER: &str = "trek-app-store-connect";

/// The asc-mcp release Trek builds.
pub const VERSION: &str = "4.3.0";
/// Its source, as GitHub archives the tag.
pub const SOURCE_URL: &str =
    "https://github.com/zelentsov-dev/asc-mcp/archive/refs/tags/v4.3.0.tar.gz";
/// The SHA-256 of that archive. Nothing is unpacked or built unless the download has it.
pub const SOURCE_SHA256: &str = "4fd92f833b22b2e090e9233f5f56786edd09c441f830c345ea6b914c22e9e2c3";
/// The commit the tag names, for the sheet and the docs.
pub const COMMIT: &str = "a15e8f177c1a838c6a6441e3e96c2349a958a173";
/// The project's page.
pub const REPO: &str = "https://github.com/zelentsov-dev/asc-mcp";
/// Where the user makes an API key.
pub const KEYS_PAGE: &str = "https://appstoreconnect.apple.com/access/integrations/api";
/// The most a downloaded archive may be (v4.3.0's is 1.8 MB).
const MAX_ARCHIVE: usize = 32 << 20;

/// The Keychain account the key is kept under: tied to the build that saved it (not the shared
/// store every program can read through `/usr/bin/security`), as AI providers' keys are.
pub const KEYCHAIN_ACCOUNT: &str = "app-store-connect key";

/// Trek's folder for it: the build, and the empty home the server runs with.
pub fn root() -> PathBuf {
    crate::paths::data_dir().join("app-store-connect")
}

/// Where the pinned release is installed.
pub fn install_dir() -> PathBuf {
    root().join(VERSION)
}

/// The server's program, once installed.
pub fn binary() -> PathBuf {
    install_dir().join("asc-mcp")
}

/// The resources the program reads beside it (its operation manifest).
const BUNDLE: &str = "asc-mcp_asc-mcp.bundle";

/// Whether the pinned release is installed.
pub fn installed() -> bool {
    binary().is_file() && install_dir().join(BUNDLE).is_dir()
}

/// asc-mcp reads a `companies.json` from the user's home before its environment, so a file of the
/// user's own would win over the key Trek gives it. It runs with this empty folder as its home
/// (`CFFIXED_USER_HOME`, which Foundation honours where it ignores `HOME`).
fn empty_home() -> PathBuf {
    root().join("home")
}

// ---------------------------------------------------------------------------------------------
// The key
// ---------------------------------------------------------------------------------------------

/// An App Store Connect API key: all three parts live in the Keychain, as one item.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub issuer_id: String,
    pub key_id: String,
    /// The `.p8` file's contents (a PEM private key).
    pub private_key: String,
}

impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the key, and the ids only as Settings shows them.
        f.debug_struct("Credentials")
            .field("key_id", &masked(&self.key_id))
            .finish_non_exhaustive()
    }
}

/// An id as Settings shows it: its first four characters, then dots.
pub fn masked(id: &str) -> String {
    let head: String = id.chars().take(4).collect();
    format!("{head}••••")
}

impl Credentials {
    /// Checked and tidied: the ids trimmed and of their shape, the key a PEM private key.
    pub fn new(issuer_id: &str, key_id: &str, private_key: &str) -> Result<Self, String> {
        let issuer_id = issuer_id.trim().to_ascii_lowercase();
        let key_id = key_id.trim().to_ascii_uppercase();
        if !is_issuer_id(&issuer_id) {
            return Err("The issuer ID is a UUID, like 57246542-96fe-1a63-e053-0824d011072a. It's above the keys in App Store Connect › Users and Access › Integrations.".into());
        }
        if !is_key_id(&key_id) {
            return Err(
                "The key ID is 10 letters and digits, as in the key's file name (AuthKey_<key ID>.p8)."
                    .into(),
            );
        }
        let private_key = private_key.trim().to_string();
        if !is_private_key(&private_key) {
            return Err("That isn't an App Store Connect key: the .p8 file holds a private key (-----BEGIN PRIVATE KEY-----).".into());
        }
        Ok(Self {
            issuer_id,
            key_id,
            private_key,
        })
    }

    /// Register every part with the scrubber, so none of it shows in a transcript, a log, a
    /// crash report or on a phone, whatever echoes it.
    pub fn remember(&self) {
        crate::session_secrets::remember("ASC_ISSUER_ID", &self.issuer_id);
        crate::session_secrets::remember("ASC_KEY_ID", &self.key_id);
        crate::session_secrets::remember("ASC_PRIVATE_KEY", &self.private_key);
        // The key's body as one line, as a JSON string or a log line may carry it.
        let body: String = self
            .private_key
            .lines()
            .filter(|l| !l.starts_with("-----"))
            .collect();
        crate::session_secrets::remember("ASC_PRIVATE_KEY", &body);
    }

    /// The environment the server is started with: the key, its home, and nothing else of the
    /// user's configuration.
    pub fn server_env(&self) -> Vec<(String, String)> {
        vec![
            ("ASC_ISSUER_ID".into(), self.issuer_id.clone()),
            ("ASC_KEY_ID".into(), self.key_id.clone()),
            ("ASC_PRIVATE_KEY".into(), self.private_key.clone()),
            ("ASC_COMPANY_NAME".into(), "App Store Connect".into()),
            (
                "CFFIXED_USER_HOME".into(),
                empty_home().display().to_string(),
            ),
        ]
    }
}

pub fn is_issuer_id(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

pub fn is_key_id(s: &str) -> bool {
    s.len() == 10
        && s.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

fn is_private_key(s: &str) -> bool {
    s.len() < 8 << 10
        && s.starts_with("-----BEGIN PRIVATE KEY-----")
        && s.contains("-----END PRIVATE KEY-----")
}

/// How the Keychain answered for the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stored {
    None,
    /// Saved by another build of Trek: readable after the user allows it (`keychain::unlock`).
    Locked,
    Found(Credentials),
}

/// The key, read quietly (never a prompt). Off the main thread.
pub fn load() -> Stored {
    from_lookup(crate::keychain::read(KEYCHAIN_ACCOUNT))
}

/// The key, letting macOS ask the user for one another build saved. Only for their click.
pub fn unlock() -> Stored {
    from_lookup(crate::keychain::unlock(KEYCHAIN_ACCOUNT))
}

fn from_lookup(lookup: crate::keychain::Lookup) -> Stored {
    if lookup.is_locked() {
        return Stored::Locked;
    }
    match lookup
        .found()
        .and_then(|v| serde_json::from_str::<Credentials>(&v).ok())
    {
        Some(c) => {
            c.remember();
            Stored::Found(c)
        }
        None => Stored::None,
    }
}

/// Keep the key in the Keychain. Off the main thread.
pub fn save(credentials: &Credentials) -> anyhow::Result<()> {
    credentials.remember();
    crate::keychain::write(KEYCHAIN_ACCOUNT, &serde_json::to_string(credentials)?)
}

/// Forget the key.
pub fn remove() -> anyhow::Result<()> {
    crate::keychain::delete(KEYCHAIN_ACCOUNT)
}

// ---------------------------------------------------------------------------------------------
// Finding a key the user already has
// ---------------------------------------------------------------------------------------------

/// A key found on this computer: its file, its id (from the file's name), and its issuer when a
/// script that uses it names one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundKey {
    pub key_id: String,
    pub issuer_id: Option<String>,
    pub path: PathBuf,
    /// Where Trek learnt of it: a project's script (relative to the project) or a folder.
    pub source: String,
}

impl FoundKey {
    /// The key read from its file, with the issuer given (or the one found).
    pub fn credentials(&self, issuer_id: Option<&str>) -> Result<Credentials, String> {
        let issuer = issuer_id
            .or(self.issuer_id.as_deref())
            .ok_or("Type the issuer ID: no script names it.")?;
        let meta = std::fs::metadata(&self.path)
            .map_err(|e| format!("{} can't be read: {e}", self.path.display()))?;
        if meta.len() > 8 << 10 {
            return Err(format!("{} is too big to be a key.", self.path.display()));
        }
        let key = std::fs::read_to_string(&self.path)
            .map_err(|e| format!("{} can't be read: {e}", self.path.display()))?;
        Credentials::new(issuer, &self.key_id, &key)
    }
}

/// The folders keys are usually kept in, by the tools that read them (`altool`, `notarytool`,
/// asc-mcp's README) and where a download lands.
const KEY_FOLDERS: &[&str] = &[
    ".appstoreconnect/private_keys",
    "private_keys",
    ".private_keys",
    ".keys",
    "Downloads",
];

/// The folders of a project that hold its release scripts.
const SCRIPT_FOLDERS: &[&str] = &[
    "",
    "script",
    "scripts",
    "bin",
    "ios/scripts",
    "ios/script",
    "fastlane",
    "ci",
    ".github/workflows",
];

/// What a project's scripts say of a key: the ids they name, the folders they keep it in.
#[derive(Debug, Default)]
struct ScriptHints {
    /// (key id, the script's path in the project).
    key_ids: Vec<(String, String)>,
    /// (issuer id, the script's path).
    issuers: Vec<(String, String)>,
    /// (folder, the script's path).
    folders: Vec<(PathBuf, String)>,
}

/// Keys on this computer: those the scripts of `projects` use (this repo's TestFlight script
/// keeps one in `~/.trek-signing`, its id and issuer as defaults), those Trek's own environment
/// names, and any `AuthKey_<id>.p8` in the usual folders. Each file once, script-named first.
pub fn find_keys(
    home: &Path,
    projects: &[PathBuf],
    env: &dyn Fn(&str) -> Option<String>,
) -> Vec<FoundKey> {
    let mut hints = ScriptHints::default();
    for project in projects {
        read_scripts(project, home, &mut hints);
    }
    let mut out: Vec<FoundKey> = vec![];
    let add = |found: FoundKey, out: &mut Vec<FoundKey>| {
        let same = |k: &FoundKey| {
            k.path == found.path
                || std::fs::canonicalize(&k.path).ok() == std::fs::canonicalize(&found.path).ok()
        };
        if let Some(had) = out.iter_mut().find(|k| same(k)) {
            if had.issuer_id.is_none() {
                had.issuer_id = found.issuer_id;
            }
        } else {
            out.push(found);
        }
    };
    // What the scripts name: a key id, found in a folder they keep keys in.
    for (key_id, script) in &hints.key_ids {
        let issuer = hints
            .issuers
            .iter()
            .find(|(_, s)| s == script)
            .or_else(|| (hints.issuers.len() == 1).then(|| &hints.issuers[0]))
            .map(|(i, _)| i.clone());
        let folders = hints
            .folders
            .iter()
            .map(|(f, _)| f.clone())
            .chain(KEY_FOLDERS.iter().map(|f| home.join(f)));
        for folder in folders {
            let path = folder.join(format!("AuthKey_{key_id}.p8"));
            if path.is_file() {
                add(
                    FoundKey {
                        key_id: key_id.clone(),
                        issuer_id: issuer.clone(),
                        path,
                        source: script.clone(),
                    },
                    &mut out,
                );
                break;
            }
        }
    }
    // Trek's own environment, as the repo's scripts and asc-mcp name it.
    for (id, issuer, path) in [
        ("TREK_ASC_KEY_ID", "TREK_ASC_ISSUER_ID", "TREK_ASC_KEY_PATH"),
        ("ASC_KEY_ID", "ASC_ISSUER_ID", "ASC_PRIVATE_KEY_PATH"),
        (
            "APP_STORE_CONNECT_API_KEY_KEY_ID",
            "APP_STORE_CONNECT_API_KEY_ISSUER_ID",
            "APP_STORE_CONNECT_API_KEY_KEY_FILEPATH",
        ),
    ] {
        let Some(file) = env(path).map(PathBuf::from).filter(|p| p.is_file()) else {
            continue;
        };
        let key_id = env(id)
            .filter(|k| is_key_id(k))
            .or_else(|| key_id_of(&file));
        if let Some(key_id) = key_id {
            add(
                FoundKey {
                    key_id,
                    issuer_id: env(issuer).filter(|i| is_issuer_id(i)),
                    path: file,
                    source: path.to_string(),
                },
                &mut out,
            );
        }
    }
    // Any key file in the usual folders.
    for folder in KEY_FOLDERS {
        let dir = home.join(folder);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let Some(key_id) = key_id_of(&path) else {
                continue;
            };
            let issuer = hints
                .key_ids
                .iter()
                .find(|(k, _)| *k == key_id)
                .and_then(|(_, script)| hints.issuers.iter().find(|(_, s)| s == script))
                .map(|(i, _)| i.clone());
            add(
                FoundKey {
                    key_id,
                    issuer_id: issuer,
                    path,
                    source: format!("~/{folder}"),
                },
                &mut out,
            );
        }
    }
    out
}

/// The key id in a key file's name (`AuthKey_<id>.p8`).
fn key_id_of(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let id = name.strip_prefix("AuthKey_")?.strip_suffix(".p8")?;
    is_key_id(id).then(|| id.to_string())
}

/// Read the scripts of `project` for what they say of a key.
fn read_scripts(project: &Path, home: &Path, hints: &mut ScriptHints) {
    const SCRIPT_EXTS: &[&str] = &[
        "sh", "bash", "zsh", "mjs", "js", "cjs", "ts", "rb", "py", "yml", "yaml", "env",
    ];
    let mut read = 0;
    for folder in SCRIPT_FOLDERS {
        let dir = project.join(folder);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let scripty = SCRIPT_EXTS.contains(&ext) || matches!(name, "Appfile" | "Fastfile");
            if !scripty || read >= 400 {
                continue;
            }
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if !meta.is_file() || meta.len() > 256 << 10 {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            read += 1;
            // As the project names it, with `/` on every system.
            let shown = if folder.is_empty() {
                name.to_string()
            } else {
                format!("{folder}/{name}")
            };
            hint_from(&text, home, &shown, hints);
        }
    }
}

/// What one script says: key ids and issuers on the lines that name them, and the folders it
/// keeps `AuthKey_…` files in.
fn hint_from(text: &str, home: &Path, script: &str, hints: &mut ScriptHints) {
    use std::sync::LazyLock;
    static UUID: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r"\b[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}\b",
        )
        .unwrap()
    });
    static KEY_ID: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\b[A-Z0-9]{10}\b").unwrap());
    static FOLDER: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"((?:\$\{?HOME\}?|~|/)[^\s'"`:;=()]*?)/AuthKey_"#).unwrap()
    });
    for line in text.lines() {
        let upper = line.to_ascii_uppercase();
        if upper.contains("ISSUER") {
            for m in UUID.find_iter(line) {
                let id = m.as_str().to_ascii_lowercase();
                if !hints.issuers.iter().any(|(i, _)| *i == id) {
                    hints.issuers.push((id, script.to_string()));
                }
            }
        }
        if upper.contains("KEY_ID") || upper.contains("KEYID") || upper.contains("KEY-ID") {
            for m in KEY_ID.find_iter(line) {
                let id = m.as_str();
                // All letters is a word in capitals, not an id.
                if id.chars().any(|c| c.is_ascii_digit())
                    && !hints.key_ids.iter().any(|(k, _)| k == id)
                {
                    hints.key_ids.push((id.to_string(), script.to_string()));
                }
            }
        }
        for c in FOLDER.captures_iter(line) {
            let raw = &c[1];
            let rest = raw
                .strip_prefix("${HOME}")
                .or_else(|| raw.strip_prefix("$HOME"))
                .or_else(|| raw.strip_prefix('~'));
            let folder = match rest {
                Some(rest) => home.join(rest.trim_start_matches('/')),
                None if raw.starts_with('/') => PathBuf::from(raw),
                None => continue,
            };
            if !hints.folders.iter().any(|(f, _)| *f == folder) {
                hints.folders.push((folder, script.to_string()));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// What agents get
// ---------------------------------------------------------------------------------------------

/// A part of App Store Connect the user can give agents: asc-mcp's workers (`--workers`) for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub key: &'static str,
    pub label: &'static str,
    pub detail: &'static str,
    pub workers: &'static [&'static str],
    /// On unless the user turns it off.
    pub default: bool,
}

/// Every area, in the order the sheet lists them. The two on by default carry some 110 tools;
/// all of asc-mcp is 537, some 63K tokens a session would carry.
pub const AREAS: &[Area] = &[
    Area {
        key: "releases",
        label: "Releases and review",
        detail: "Apps, versions, builds, metadata, export compliance, review submissions",
        workers: &[
            "apps",
            "app_info",
            "versions",
            "builds",
            "build_processing",
            "export_compliance",
            "review_submissions",
            "review_attachments",
        ],
        default: true,
    },
    Area {
        key: "testflight",
        label: "TestFlight",
        detail: "Beta groups, testers, beta review, what to test, feedback",
        workers: &[
            "build_beta",
            "beta_app",
            "beta_groups",
            "beta_testers",
            "beta_feedback",
            "pre_release",
            "beta_license",
        ],
        default: true,
    },
    Area {
        key: "reviews",
        label: "Customer reviews",
        detail: "Ratings and reviews, and your public replies",
        workers: &["reviews"],
        default: false,
    },
    Area {
        key: "pricing",
        label: "Pricing and availability",
        detail: "The app's price and the countries it's sold in",
        workers: &["pricing"],
        default: false,
    },
    Area {
        key: "purchases",
        label: "In-app purchases and subscriptions",
        detail: "Products, prices, offers, Family Sharing (some 180 tools)",
        workers: &["iap", "subscriptions", "promoted", "sandbox"],
        default: false,
    },
    Area {
        key: "store_page",
        label: "Screenshots and product page",
        detail: "Screenshots, previews, custom product pages, page tests, in-app events",
        workers: &[
            "screenshots",
            "assets",
            "custom_pages",
            "ppo",
            "app_events",
            "accessibility",
        ],
        default: false,
    },
    Area {
        key: "reports",
        label: "Reports",
        detail: "Sales, finance, analytics and performance metrics",
        workers: &["analytics", "metrics"],
        default: false,
    },
];

/// The areas on, from what settings keep (`None`: never chosen, so the defaults).
pub fn areas_on(chosen: Option<&[String]>) -> Vec<&'static Area> {
    AREAS
        .iter()
        .filter(|a| match chosen {
            Some(keys) => keys.iter().any(|k| k == a.key),
            None => a.default,
        })
        .collect()
}

/// The server's arguments for those areas: its workers, comma-separated.
pub fn server_args(areas: &[&Area]) -> Vec<String> {
    let mut workers: Vec<&str> = vec![];
    for a in areas {
        for w in a.workers {
            if !workers.contains(w) {
                workers.push(w);
            }
        }
    }
    if workers.is_empty() {
        // Nothing chosen: the apps list alone, rather than every worker.
        workers.push("apps");
    }
    vec!["--workers".into(), workers.join(",")]
}

// ---------------------------------------------------------------------------------------------
// What needs the user
// ---------------------------------------------------------------------------------------------

/// How Trek treats a call to one of the server's tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    /// Reads and drafts: they run.
    Free,
    /// Publishes, or is hard to undo: the user approves this call, every time.
    Ask(Risk),
    /// Never offered: credentials are Trek's business.
    Hidden,
}

/// What a call that needs the user would do, as the card's title says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Risk {
    SubmitForReview,
    Release,
    PhasedRelease,
    Prices,
    Availability,
    FamilySharing,
    Delete,
    ExpireBuild,
    Cancel,
    PublicReply,
    MailPeople,
    TeamAccess,
    StoreTest,
    ApplyAssets,
    Distribute,
    PublicLink,
    Other,
}

impl Risk {
    /// The card's title.
    pub fn title(self) -> &'static str {
        match self {
            Risk::SubmitForReview => "Submit to App Review",
            Risk::Release => "Release on the App Store",
            Risk::PhasedRelease => "Change the phased release",
            Risk::Prices => "Change prices or offers",
            Risk::Availability => "Change where it's on sale",
            Risk::FamilySharing => "Turn on Family Sharing",
            Risk::Delete => "Delete in App Store Connect",
            Risk::ExpireBuild => "Expire a build",
            Risk::Cancel => "Cancel in App Store Connect",
            Risk::PublicReply => "Reply publicly to a review",
            Risk::MailPeople => "Email people from App Store Connect",
            Risk::TeamAccess => "Change your team's access",
            Risk::StoreTest => "Change a product page test",
            Risk::ApplyAssets => "Apply a store asset change",
            Risk::Distribute => "Give a build to testers",
            Risk::PublicLink => "Open a public TestFlight link",
            Risk::Other => "Change App Store Connect",
        }
    }

    /// Why it's asked, in a line for the card.
    pub fn why(self) -> &'static str {
        match self {
            Risk::SubmitForReview => "Apple reviews it, and once approved it can go live.",
            Risk::Release => "Customers get this version.",
            Risk::PhasedRelease => "This changes who gets the update, and when.",
            Risk::Prices => "Customers pay the new price, or can redeem the offer.",
            Risk::Availability => "This can take it off sale in some or all countries.",
            Risk::FamilySharing => "Once on, Apple doesn't let Family Sharing be turned off.",
            Risk::Delete => "This can't be undone.",
            Risk::ExpireBuild => "Testers lose the build, and it can't be brought back.",
            Risk::Cancel => "This withdraws it; it goes back to the end of the queue.",
            Risk::PublicReply => "Everyone who reads the review sees the reply.",
            Risk::MailPeople => "Apple emails these people; it can't be unsent.",
            Risk::TeamAccess => "This changes who can do what in your team's account.",
            Risk::StoreTest => "Customers can see the product page test.",
            Risk::ApplyAssets => "This can upload, place, archive or delete store assets.",
            Risk::Distribute => "Testers get the build, and TestFlight tells them.",
            Risk::PublicLink => "Anyone with the link can join and install the build.",
            Risk::Other => "This changes App Store Connect in a way that's hard to undo.",
        }
    }
}

/// The verbs in a tool's name that only read (asc-mcp's own read-only markers).
const READS: &[&str] = &[
    "list",
    "get",
    "search",
    "find",
    "stats",
    "summary",
    "inventory",
    "prepare",
    "inspect",
    "status",
    "check",
    "current",
    "verify",
    "parse",
    "triage",
    "validate",
    "summarizations",
];

/// How Trek treats a call to `tool` with `args`. Reads and drafts run; what publishes, sells,
/// mails or can't be undone asks the user each time. Names are asc-mcp's (`app_versions_release`,
/// `pricing_set_price_schedule`…); arguments matter where one tool does both (Family Sharing is
/// an argument of a subscription's update).
pub fn classify(tool: &str, args: &Value) -> Class {
    let tool = tool.trim().to_ascii_lowercase();
    if tool.starts_with("auth_") || tool.starts_with("company_") {
        return Class::Hidden;
    }
    // `pre_release_…` is a domain (TestFlight's pre-release versions), not a release.
    let named = tool.replace("pre_release", "prerelease");
    let words: Vec<&str> = named.split('_').collect();
    let has = |w: &str| words.contains(&w);
    // Turning on Family Sharing is for good, whatever the tool that does it.
    if tool.contains("family") && !reads_only(&words) || turns_on_family_sharing(args) {
        return Class::Ask(Risk::FamilySharing);
    }
    if reads_only(&words) {
        return Class::Free;
    }
    let risk = if has("submit") {
        Some(Risk::SubmitForReview)
    } else if tool.contains("phased_release") {
        Some(Risk::PhasedRelease)
    } else if has("release") {
        Some(Risk::Release)
    } else if has("expire") || has("expired") || args_set_true(args, &["expired"]) {
        Some(Risk::ExpireBuild)
    } else if has("delete")
        || has("remove")
        || has("revoke")
        || has("clear")
        || args_set_true(args, &["removed"])
    {
        Some(Risk::Delete)
    } else if has("deactivate") || has("disable") {
        Some(Risk::Delete)
    } else if has("cancel") {
        Some(Risk::Cancel)
    } else if tool.contains("price") || tool.contains("offer") {
        // An offer (intro, promotional, win-back, a code) is a price customers can redeem.
        Some(Risk::Prices)
    } else if tool.contains("availabilit") || tool.contains("territor") {
        Some(Risk::Availability)
    } else if tool.starts_with("reviews_") && (has("response") || has("reply")) {
        Some(Risk::PublicReply)
    } else if tool.starts_with("users_") {
        Some(Risk::TeamAccess)
    } else if args_set_true(args, &["public_link_enabled", "publicLinkEnabled"]) {
        Some(Risk::PublicLink)
    } else if (tool.starts_with("beta_") || tool.starts_with("builds_")) && has("add") {
        // A build added to testers or groups goes out to them; a tester added to a group is
        // invited by mail.
        Some(if words.iter().any(|w| w.starts_with("build")) {
            Risk::Distribute
        } else {
            Risk::MailPeople
        })
    } else if tool == "beta_testers_create" {
        Some(Risk::MailPeople)
    } else if has("send") || has("invite") || has("notification") || has("notify") {
        Some(Risk::MailPeople)
    } else if tool.starts_with("ppo_") && args.get("state").is_some_and(|v| !v.is_null()) {
        Some(Risk::StoreTest)
    } else if tool == "assets_apply_change" {
        Some(Risk::ApplyAssets)
    } else if (tool.starts_with("custom_pages_") || tool.starts_with("promoted_"))
        && args_set_true(
            args,
            &["visible", "visible_for_all_users", "visibleForAllUsers"],
        )
    {
        Some(Risk::Release)
    } else {
        None
    };
    match risk {
        Some(risk) => Class::Ask(risk),
        None => Class::Free,
    }
}

/// A name of only reads: its first verb is one of [`READS`]. What comes after is its object
/// (`app_versions_get_phased_release` reads a phased release; `beta_groups_delete_…` deletes).
fn reads_only(words: &[&str]) -> bool {
    const CHANGES: &[&str] = &[
        "create",
        "update",
        "set",
        "delete",
        "remove",
        "submit",
        "release",
        "cancel",
        "send",
        "invite",
        "revoke",
        "clear",
        "expire",
        "upload",
        "apply",
        "add",
        "deactivate",
        "disable",
        "enable",
        "start",
        "commit",
        "reserve",
    ];
    words
        .iter()
        .find(|w| READS.contains(w) || CHANGES.contains(w))
        .is_some_and(|w| READS.contains(w))
}

/// Whether `args` turn Family Sharing on, under any spelling asc-mcp or Apple uses.
fn turns_on_family_sharing(args: &Value) -> bool {
    any_key(args, &|k, v| {
        let k = k.to_ascii_lowercase().replace(['_', '-'], "");
        k.contains("familyshar") && v != &Value::Bool(false) && !v.is_null()
    })
}

/// Whether any of `keys` is set to true anywhere in `args`.
fn args_set_true(args: &Value, keys: &[&str]) -> bool {
    any_key(args, &|k, v| {
        keys.iter().any(|want| k.eq_ignore_ascii_case(want)) && v == &Value::Bool(true)
    })
}

fn any_key(v: &Value, f: &dyn Fn(&str, &Value) -> bool) -> bool {
    match v {
        Value::Object(map) => map.iter().any(|(k, v)| f(k, v) || any_key(v, f)),
        Value::Array(items) => items.iter().any(|v| any_key(v, f)),
        _ => false,
    }
}

/// The card's detail for a call that asks: why, the tool, and what it was given, each argument on
/// a line (long values cut).
pub fn card_detail(tool: &str, args: &Value, risk: Risk) -> String {
    let mut lines = vec![
        risk.why().to_string(),
        String::new(),
        format!("Tool: {tool}"),
    ];
    if let Some(map) = args.as_object() {
        for (k, v) in map {
            let shown = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let shown: String = if shown.chars().count() > 240 {
                format!("{}…", shown.chars().take(240).collect::<String>())
            } else {
                shown
            };
            lines.push(format!("{k}: {shown}"));
        }
    }
    lines.join("\n")
}

/// The note a tool that asks carries in its description, for the agent to know a card comes.
pub const ASKS_NOTE: &str = "Trek asks the user to approve each call of this tool on an approval card; if they decline, the call fails with their answer.";

/// The tools of the server as agents get them: hidden ones left out, and those that always ask
/// say so. `tools` is the server's own `tools/list`.
pub fn offered(tools: Vec<Value>) -> Vec<Value> {
    tools
        .into_iter()
        .filter_map(|mut t| {
            let name = t["name"].as_str()?.to_string();
            match classify(&name, &Value::Null) {
                Class::Hidden => None,
                Class::Ask(_) => {
                    let said = t["description"]
                        .as_str()
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    t["description"] = Value::String(if said.is_empty() {
                        ASKS_NOTE.to_string()
                    } else {
                        format!("{said} {ASKS_NOTE}")
                    });
                    Some(t)
                }
                Class::Free => Some(t),
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Installing
// ---------------------------------------------------------------------------------------------

/// Where an install has got to, for the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Downloading,
    Building,
}

/// Whether `bytes` are the pinned source: its SHA-256, in constant time for no reason but habit.
pub fn verify(bytes: &[u8], expected: &str) -> Result<(), String> {
    use sha2::Digest as _;
    let got = hex::encode(sha2::Sha256::digest(bytes));
    if got.eq_ignore_ascii_case(expected) {
        Ok(())
    } else {
        Err(format!(
            "The download doesn't match asc-mcp {VERSION}'s checksum (expected {expected}, got {got}), so nothing was installed."
        ))
    }
}

/// Unpack a verified `.tar.gz` into `into`, without its top folder (`asc-mcp-4.3.0/`). Entries
/// that would land outside `into` are refused.
pub fn unpack(bytes: &[u8], into: &Path) -> Result<(), String> {
    let gz = flate2::read::GzDecoder::new(bytes);
    let mut archive = tar::Archive::new(gz);
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    for entry in archive.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path().map_err(|e| e.to_string())?.into_owned();
        let inner: PathBuf = path.components().skip(1).collect();
        if inner.as_os_str().is_empty() {
            continue;
        }
        if inner
            .components()
            .any(|c| !matches!(c, std::path::Component::Normal(_)))
        {
            return Err(format!(
                "The archive has an unsafe path: {}",
                path.display()
            ));
        }
        let kind = entry.header().entry_type();
        if !(kind.is_file() || kind.is_dir()) {
            // Links and the rest: the source needs none.
            continue;
        }
        entry
            .unpack(into.join(&inner))
            .map_err(|e| format!("{}: {e}", inner.display()))?;
    }
    Ok(())
}

/// Download the pinned source, check it, build it with Xcode's Swift, and install the program
/// and its resources into [`install_dir`]. Blocking: minutes, on a thread of its own.
pub fn install(step: &dyn Fn(Step)) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("asc-mcp runs only on a Mac.".into());
    }
    let swift = crate::procs::command("/usr/bin/xcrun")
        .args(["--find", "swift"])
        .output()
        .ok()
        .filter(|o| o.status.success());
    if swift.is_none() {
        return Err("Building asc-mcp needs Xcode (Swift 6.2 or later). Install Xcode from the App Store, open it once, then try again.".into());
    }
    step(Step::Downloading);
    let bytes = crate::runtime()
        .block_on(download(SOURCE_URL))
        .map_err(|e| format!("Couldn't download asc-mcp {VERSION}: {e}"))?;
    verify(&bytes, SOURCE_SHA256)?;
    let root = root();
    let work = root.join("build-work");
    let _ = std::fs::remove_dir_all(&work);
    let src = work.join("src");
    unpack(&bytes, &src)?;
    step(Step::Building);
    let scratch = work.join("build");
    let out = crate::procs::command("/usr/bin/xcrun")
        .args(["swift", "build", "-c", "release", "--product", "asc-mcp"])
        .arg("--package-path")
        .arg(&src)
        .arg("--scratch-path")
        .arg(&scratch)
        .env("PATH", crate::detect::login_path())
        .output()
        .map_err(|e| format!("Couldn't run swift build: {e}"))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).to_string()
            + &String::from_utf8_lossy(&out.stdout);
        let tail: Vec<&str> = said
            .lines()
            .filter(|l| l.contains("error"))
            .take(3)
            .collect();
        let _ = std::fs::remove_dir_all(&work);
        return Err(if tail.is_empty() {
            "swift build failed. asc-mcp needs Xcode 26 or later (Swift 6.2).".into()
        } else {
            format!("swift build failed: {}", tail.join(" "))
        });
    }
    let built = scratch.join("release");
    let staged = root.join(format!("{VERSION}.new"));
    let _ = std::fs::remove_dir_all(&staged);
    std::fs::create_dir_all(&staged).map_err(|e| e.to_string())?;
    std::fs::copy(built.join("asc-mcp"), staged.join("asc-mcp"))
        .map_err(|e| format!("Couldn't copy the program: {e}"))?;
    copy_dir(&built.join(BUNDLE), &staged.join(BUNDLE))
        .map_err(|e| format!("Couldn't copy its resources: {e}"))?;
    let _ = std::fs::remove_dir_all(install_dir());
    std::fs::rename(&staged, install_dir()).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&work);
    // Older releases Trek built: gone once this one is in.
    for entry in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let a_release = name.chars().next().is_some_and(|c| c.is_ascii_digit());
        if a_release && name != VERSION {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    let _ = trek_private::create_dir(&empty_home());
    Ok(())
}

async fn download(url: &str) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.len() > MAX_ARCHIVE {
        return Err("it's far bigger than the release".into());
    }
    Ok(bytes.to_vec())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn asks(tool: &str, args: Value) -> Option<Risk> {
        match classify(tool, &args) {
            Class::Ask(r) => Some(r),
            _ => None,
        }
    }

    #[test]
    fn reads_and_drafts_run_freely() {
        for tool in [
            "apps_list",
            "apps_get_details",
            "app_versions_get_phased_release",
            "builds_list",
            "pricing_list_price_points",
            "pricing_get_availability",
            "export_compliance_check_release_readiness",
            "reviews_get_response",
            "subscriptions_list_prices",
            "assets_prepare_change",
            "analytics_sales_report",
            "metrics_app_perf_power",
            // TestFlight's pre-release versions are read, not released.
            "pre_release_list",
            "pre_release_get",
            "pre_release_list_builds",
        ] {
            assert_eq!(classify(tool, &json!({})), Class::Free, "{tool} reads");
        }
        for tool in [
            "app_versions_create",
            "app_versions_update",
            "apps_update_metadata",
            "apps_create_localization",
            "app_info_update_localization",
            "builds_set_beta_localization",
            "beta_groups_create",
            "beta_groups_update",
            "app_versions_attach_build",
            "review_submissions_create",
            "review_submissions_add_item",
            "screenshots_upload",
            "build_uploads_upload",
            "subscriptions_create_localization",
        ] {
            assert_eq!(classify(tool, &json!({})), Class::Free, "{tool} drafts");
        }
    }

    #[test]
    fn what_publishes_or_cant_be_undone_asks_every_time() {
        let cases = [
            ("app_versions_submit_for_review", Risk::SubmitForReview),
            ("review_submissions_submit", Risk::SubmitForReview),
            ("beta_app_submit_for_review", Risk::SubmitForReview),
            ("iap_submit_for_review", Risk::SubmitForReview),
            ("app_versions_release", Risk::Release),
            ("app_versions_create_phased_release", Risk::PhasedRelease),
            ("app_versions_update_phased_release", Risk::PhasedRelease),
            ("app_versions_delete_phased_release", Risk::PhasedRelease),
            ("pricing_set_price_schedule", Risk::Prices),
            ("iap_set_price_schedule", Risk::Prices),
            ("pricing_create_availability", Risk::Availability),
            ("iap_set_availability", Risk::Availability),
            ("subscriptions_update_plan_availability", Risk::Availability),
            ("app_versions_delete", Risk::Delete),
            ("beta_testers_remove_from_app", Risk::Delete),
            ("provisioning_revoke_certificate", Risk::Delete),
            ("sandbox_clear_purchase_history", Risk::Delete),
            ("offer_codes_deactivate", Risk::Delete),
            ("builds_expire", Risk::ExpireBuild),
            ("app_versions_cancel_review", Risk::Cancel),
            ("reviews_create_response", Risk::PublicReply),
            ("beta_testers_send_invitation", Risk::MailPeople),
            ("builds_send_beta_notification", Risk::MailPeople),
            ("users_invite", Risk::TeamAccess),
            ("users_update", Risk::TeamAccess),
            ("assets_apply_change", Risk::ApplyAssets),
            ("beta_groups_add_builds", Risk::Distribute),
            ("builds_add_to_beta_groups", Risk::Distribute),
            ("builds_add_individual_testers", Risk::Distribute),
            ("beta_testers_add_to_builds", Risk::Distribute),
            ("beta_groups_add_testers", Risk::MailPeople),
            ("beta_testers_add_to_groups", Risk::MailPeople),
            ("beta_testers_create", Risk::MailPeople),
            ("offer_codes_create", Risk::Prices),
            ("offer_codes_generate_one_time", Risk::Prices),
            ("intro_offers_create", Risk::Prices),
            ("subscriptions_create_retention_offer", Risk::Prices),
        ];
        for (tool, risk) in cases {
            assert_eq!(asks(tool, json!({})), Some(risk), "{tool}");
        }
    }

    #[test]
    fn arguments_that_publish_ask_too() {
        // Family Sharing can't be turned off again, whichever tool or spelling turns it on.
        assert_eq!(
            asks(
                "subscriptions_update",
                json!({ "subscription_id": "1", "family_sharable": true })
            ),
            Some(Risk::FamilySharing)
        );
        assert_eq!(
            asks(
                "iap_update",
                json!({ "attributes": { "familySharable": true } })
            ),
            Some(Risk::FamilySharing)
        );
        assert_eq!(
            classify(
                "subscriptions_update",
                &json!({ "family_sharable": false, "name": "Pro" })
            ),
            Class::Free,
            "turning it off (or leaving it) is a draft"
        );
        // A build marked expired, through whichever tool.
        assert_eq!(
            asks("builds_update", json!({ "build_id": "1", "expired": true })),
            Some(Risk::ExpireBuild)
        );
        // A product page test started or stopped, a custom page made visible.
        assert_eq!(
            asks("ppo_update_experiment", json!({ "state": "ACCEPTED" })),
            Some(Risk::StoreTest)
        );
        assert_eq!(
            classify("ppo_update_experiment", &json!({ "name": "Spring" })),
            Class::Free
        );
        assert_eq!(
            asks("custom_pages_update", json!({ "visible": true })),
            Some(Risk::Release)
        );
        // A public TestFlight link opened; an item pulled from a submission.
        assert_eq!(
            asks(
                "beta_groups_update",
                json!({ "group_id": "g", "public_link_enabled": true })
            ),
            Some(Risk::PublicLink)
        );
        assert_eq!(
            asks("review_submissions_update_item", json!({ "removed": true })),
            Some(Risk::Delete)
        );
        assert_eq!(
            classify(
                "review_submissions_update_item",
                &json!({ "resolved": true })
            ),
            Class::Free
        );
    }

    #[test]
    fn tools_that_hand_out_credentials_are_never_offered() {
        for tool in [
            "auth_generate_token",
            "auth_refresh_token",
            "auth_token_status",
            "company_list",
            "company_switch",
        ] {
            assert_eq!(classify(tool, &json!({})), Class::Hidden, "{tool}");
        }
        let tools = offered(vec![
            json!({ "name": "auth_generate_token", "description": "A JWT" }),
            json!({ "name": "apps_list", "description": "Lists apps" }),
            json!({ "name": "app_versions_release", "description": "Release a version" }),
        ]);
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!(names, ["apps_list", "app_versions_release"]);
        assert_eq!(tools[0]["description"], "Lists apps");
        assert!(
            tools[1]["description"]
                .as_str()
                .unwrap()
                .ends_with(ASKS_NOTE)
        );
    }

    #[test]
    fn the_card_says_what_and_why_with_each_argument() {
        let detail = card_detail(
            "app_versions_release",
            &json!({ "version_id": "abc", "note": "x".repeat(300) }),
            Risk::Release,
        );
        assert!(detail.starts_with("Customers get this version."));
        assert!(detail.contains("Tool: app_versions_release"));
        assert!(detail.contains("version_id: abc"));
        assert!(detail.contains('…'), "a long value is cut");
    }

    #[test]
    fn credentials_are_checked_and_never_printed() {
        let key = "-----BEGIN PRIVATE KEY-----\nMIGTAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBHkwdwIBAQQg\n-----END PRIVATE KEY-----\n";
        let c =
            Credentials::new(" FAAD455C-1D5F-4256-A109-D63A6ACD023E ", "4xfa2mcmzm", key).unwrap();
        assert_eq!(c.issuer_id, "faad455c-1d5f-4256-a109-d63a6acd023e");
        assert_eq!(c.key_id, "4XFA2MCMZM");
        let shown = format!("{c:?}");
        assert!(
            !shown.contains("MIGT") && !shown.contains("faad") && !shown.contains("4XFA2MCMZM"),
            "{shown}"
        );
        assert!(Credentials::new("nope", "4XFA2MCMZM", key).is_err());
        assert!(Credentials::new("faad455c-1d5f-4256-a109-d63a6acd023e", "short", key).is_err());
        assert!(
            Credentials::new(
                "faad455c-1d5f-4256-a109-d63a6acd023e",
                "4XFA2MCMZM",
                "hello"
            )
            .is_err()
        );
        let env = c.server_env();
        assert!(
            env.iter()
                .any(|(k, v)| k == "ASC_PRIVATE_KEY" && v.contains("MIGT"))
        );
        assert!(
            env.iter().any(|(k, _)| k == "CFFIXED_USER_HOME"),
            "the user's own companies.json can't win"
        );
        assert!(
            !env.iter().any(|(k, _)| k == "ASC_PRIVATE_KEY_PATH"),
            "the key goes in memory, not a file"
        );
    }

    #[test]
    fn the_key_this_repos_testflight_script_uses_is_found_with_its_issuer() {
        let dir = std::env::temp_dir().join(format!("trek-asc-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        let project = dir.join("project");
        std::fs::create_dir_all(home.join(".trek-signing")).unwrap();
        std::fs::create_dir_all(project.join("ios/scripts")).unwrap();
        std::fs::create_dir_all(home.join("Downloads")).unwrap();
        // As ios/scripts/testflight.sh has it.
        std::fs::write(
            project.join("ios/scripts/testflight.sh"),
            r#"#!/bin/sh
TREK_ASC_KEY_ID="${TREK_ASC_KEY_ID:-4XFA2MCMZM}"
TREK_ASC_ISSUER_ID="${TREK_ASC_ISSUER_ID:-faad455c-1d5f-4256-a109-d63a6acd023e}"
TREK_ASC_KEY_PATH="${TREK_ASC_KEY_PATH:-$HOME/.trek-signing/AuthKey_$TREK_ASC_KEY_ID.p8}"
"#,
        )
        .unwrap();
        std::fs::write(
            home.join(".trek-signing/AuthKey_4XFA2MCMZM.p8"),
            "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----\n",
        )
        .unwrap();
        // Another key in Downloads, which no script names.
        std::fs::write(home.join("Downloads/AuthKey_ZZ99ZZ99ZZ.p8"), "x").unwrap();
        std::fs::write(home.join("Downloads/notes.txt"), "x").unwrap();
        let found = find_keys(&home, &[project.clone()], &|_| None);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].key_id, "4XFA2MCMZM");
        assert_eq!(
            found[0].issuer_id.as_deref(),
            Some("faad455c-1d5f-4256-a109-d63a6acd023e")
        );
        assert_eq!(found[0].source, "ios/scripts/testflight.sh");
        assert_eq!(
            found[0].path,
            home.join(".trek-signing/AuthKey_4XFA2MCMZM.p8")
        );
        assert_eq!(found[1].key_id, "ZZ99ZZ99ZZ");
        assert_eq!(found[1].issuer_id, None);
        assert_eq!(found[1].source, "~/Downloads");
        let c = found[0].credentials(None).unwrap();
        assert_eq!(c.key_id, "4XFA2MCMZM");
        assert!(
            found[1].credentials(None).is_err(),
            "no issuer to go with it"
        );
        // Named in Trek's environment instead.
        let env_home = dir.join("other");
        std::fs::create_dir_all(&env_home).unwrap();
        let file = home.join(".trek-signing/AuthKey_4XFA2MCMZM.p8");
        let env = |k: &str| match k {
            "ASC_PRIVATE_KEY_PATH" => Some(file.display().to_string()),
            "ASC_ISSUER_ID" => Some("faad455c-1d5f-4256-a109-d63a6acd023e".into()),
            _ => None,
        };
        let found = find_keys(&env_home, &[], &env);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].key_id, "4XFA2MCMZM", "from the file's name");
        assert_eq!(found[0].source, "ASC_PRIVATE_KEY_PATH");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_pinned_source_is_unpacked() {
        let mut tarball = vec![];
        {
            let gz = flate2::write::GzEncoder::new(&mut tarball, flate2::Compression::fast());
            let mut builder = tar::Builder::new(gz);
            let body = b"// swift-tools-version: 6.2\n";
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "asc-mcp-4.3.0/Package.swift", &body[..])
                .unwrap();
            builder.into_inner().unwrap().finish().unwrap();
        }
        assert!(verify(&tarball, SOURCE_SHA256).is_err(), "not the release");
        use sha2::Digest as _;
        let its_own = hex::encode(sha2::Sha256::digest(&tarball));
        verify(&tarball, &its_own).unwrap();
        let into = std::env::temp_dir().join(format!("trek-asc-unpack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&into);
        unpack(&tarball, &into).unwrap();
        assert!(
            into.join("Package.swift").is_file(),
            "its top folder is dropped"
        );
        let _ = std::fs::remove_dir_all(&into);
    }

    #[test]
    fn the_default_areas_are_narrow() {
        let on = areas_on(None);
        assert_eq!(
            on.iter().map(|a| a.key).collect::<Vec<_>>(),
            ["releases", "testflight"]
        );
        let args = server_args(&on);
        assert_eq!(args[0], "--workers");
        assert!(args[1].contains("versions") && args[1].contains("beta_groups"));
        assert!(!args[1].contains("subscriptions") && !args[1].contains("auth"));
        assert_eq!(server_args(&[]), ["--workers", "apps"]);
        let chosen = vec!["pricing".to_string()];
        assert_eq!(areas_on(Some(&chosen)).len(), 1);
    }
}
