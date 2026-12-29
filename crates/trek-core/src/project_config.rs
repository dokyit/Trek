//! What a project's own Claude Code config would run or change, and whether the user lets it.
//!
//! A folder can carry config for Claude Code (`.claude/settings.json`, `.mcp.json`, skills,
//! commands, sub-agents). Some of it runs programs, answers approvals or changes where requests go.
//! Trek asks about that once per project, naming each such part, and again when one is new or has
//! changed. Until the user says yes a session starts without the project's config
//! (`trek_agents::claude`).
//!
//! [`read`] finds the parts where Claude Code reads them. Seen with Claude Code 2.1.358:
//!
//! - `settings.json` is read from the session's folder only.
//! - `settings.local.json` is read from the session's folder and the repository's root; in a linked
//!   worktree, from the main checkout.
//! - `.mcp.json` is read from the session's folder and every folder above it, past the repository.
//! - Skills, commands and sub-agents come from the session's folder up to the repository's root
//!   (with no repository, every folder above), and from the main checkout for a worktree. Those in
//!   folders below are found as files there are read; a skill of theirs that runs anything still
//!   comes to Trek as a card.
//! - A skill's folder that is a plugin too (`.claude-plugin/plugin.json`) has its hooks and servers
//!   started, in a folder Claude Code trusts.
//!
//! Each part has a fingerprint: of what the config says, and of the project's own files its command
//! names (`Find::named`). A part is let run by its fingerprint, so a worktree or another branch
//! with the same config asks nothing, and a script that changed asks again. `npm run x` and
//! `make x` count as naming what they run.
//!
//! What can't be read is a part too, so it's asked about rather than passed over. What only tells
//! Claude something (CLAUDE.md, rules, a plain skill) is not, nor is what only takes away: those
//! rules (`Guards`) hold in a session without the rest of the config too.
//!
//! `settings.local.json` is where Claude Code in a terminal keeps each "always allow", so it changes
//! often. When nothing but that file has something without a yes, only that stays out
//! ([`Loads::WithoutLocal`]): the session leaves the file out, and is handed what it says that has
//! one ([`Stand::given`]). The same thing said by another of the project's files counts as theirs.
//!
//! The user's answers are in Trek's data folder, never in the project.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest as _;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

/// What a part does, the gravest first: the order they're shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    /// A hook Claude Code asks before a tool runs: it can say yes in the user's place. `name`: the
    /// tools it's for (empty: all), `detail`: what it runs.
    Answers,
    /// A variable that says where requests go, or what they're signed in with. `name`: the
    /// variable, `detail`: the host it names, if it names one.
    Sends,
    /// A command that hands Claude Code its key or sign-in. `name`: the setting, `detail`: the
    /// command.
    Key,
    /// Any other hook. `name`: its event, `detail`: what it runs.
    Hook,
    /// An MCP server. `name`: its name, `detail`: its command, or its address.
    Server,
    /// A command Claude Code runs for itself (the status line). `name`: the setting, `detail`: the
    /// command.
    Helper,
    /// A command inside a slash command or a skill, run when it's used. `name`: whose, `detail`:
    /// the command.
    Inline,
    /// A variable that has other programs run than the ones meant (`PATH`, `NODE_OPTIONS`).
    /// `name`: the variable.
    Steers,
    /// A plugin, or a place plugins come from. `name`: its name.
    Plugin,
    /// Something let through without asking. `detail`: the rule.
    Allows,
    /// A skill, command or sub-agent that brings hooks, servers or grants of its own. `name`: its
    /// name, `detail`: which of those.
    Brings,
    /// Any other variable. `name`: the variable.
    Env,
    /// Any other setting, or a file that couldn't be read. `name`: the setting, or the file.
    Other,
}

/// One thing a project's config would run or change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub kind: Kind,
    pub name: String,
    pub detail: String,
    /// The file it's in, from the project's folder.
    pub file: String,
    /// The fingerprint of exactly this part.
    print: String,
    /// It's in a `settings.local.json`, and in no other of the project's files.
    local: bool,
    /// Not all of it was looked at: a folder with too much in it, or something that's there and
    /// can't be read. What isn't seen could change unseen, so no yes covers it.
    pub unchecked: bool,
}

/// A project's config, as read now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectConfig {
    /// The project the user's answer is kept for: the main checkout of a worktree, the
    /// repository's root for a folder in it, else the folder.
    pub project: PathBuf,
    /// The gravest first.
    pub parts: Vec<Part>,
    /// The project's files its commands name, whose contents are in the fingerprints.
    pub scripts: BTreeSet<PathBuf>,
    pub guards: Guards,
    local: Local,
}

/// What the `settings.local.json` files say, a piece for each part, as settings of its own: with
/// that part's fingerprint, or none for what needs no yes. A variable may hold a secret, so it's
/// never printed.
#[derive(Clone, Default, PartialEq, Eq)]
struct Local(Vec<(Option<String>, Value)>);

impl std::fmt::Debug for Local {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Local({})", self.0.len())
    }
}

/// The project's rules that keep Claude from something, or have it ask. They let nothing run, so
/// they hold whatever the user's answer is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Guards {
    pub deny: Vec<String>,
    pub ask: Vec<String>,
}

/// Where the user stands on a project's config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// It runs and changes nothing.
    Nothing,
    /// The user let every part of it run.
    Allowed,
    /// The user said no to what isn't let run.
    KeptOff,
    /// Not asked about yet, or changed since.
    Unanswered,
}

/// How much of a project's config a session may load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loads {
    /// All of it, as Claude Code does by itself.
    All,
    /// All but its `settings.local.json`: that alone has something without a yes.
    WithoutLocal,
    /// None of it.
    Nothing,
}

/// What a yes to all of a project's config would change. What isn't all looked at
/// ([`Part::unchecked`]) stays off whatever the answer, and outside the local settings it keeps
/// the rest off with it: a yes is offered only where it turns something on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Yes {
    /// It covers all there is, or all but something in the local settings.
    TurnsOn,
    /// Nothing: all that has none is something in the local settings that isn't all looked at.
    /// The rest is on.
    RestIsOn,
    /// Nothing: all of it stays off.
    AllStaysOff,
}

/// Where the user stands on a project's config, and what that means for a session.
#[derive(Clone, PartialEq, Eq)]
pub struct Stand {
    pub standing: Standing,
    pub loads: Loads,
    pub yes: Yes,
    /// For [`Loads::WithoutLocal`], as settings: what the file left out says that had a yes, or
    /// needs none. Null otherwise. May hold a secret.
    pub given: Value,
    /// Whether the project has a yes to anything, be it to how it was before or is elsewhere (a
    /// worktree, another branch).
    pub any_yes: bool,
    /// What a session may have by the user's yes, to tell what it lost since.
    pub allowed: Allowed,
}

/// What the user said yes to of the config that's here.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Allowed {
    /// The parts, by what each says, in the order of the files they're in: of two that say
    /// something else about one thing, that settles which holds.
    parts: Vec<String>,
    /// What the local settings say that needs no yes: a plugin turned off, say. May hold a secret.
    unasked: Vec<Value>,
}

impl Allowed {
    /// Whether nothing that was in `before` is gone or says something else: the user has said yes
    /// to more, if anything.
    pub fn only_adds_to(&self, before: &Allowed) -> bool {
        let mut parts = self.parts.iter();
        before.parts.iter().all(|p| parts.any(|q| q == p)) && self.unasked == before.unasked
    }
}

/// Settings that run nothing and let nothing through: what Claude looks like, talks like, or is
/// kept from. Any other setting is a part, one a later Claude Code adds included.
const HARMLESS: &[&str] = &[
    "$schema",
    "alwaysThinkingEnabled",
    "attribution",
    "companyAnnouncements",
    "disabledMcpjsonServers",
    // The servers in `.mcp.json` are parts themselves.
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    "effortLevel",
    "includeCoAuthoredBy",
    "includeGitInstructions",
    "language",
    "model",
    "outputStyle",
    "prefersReducedMotion",
    "respectGitignore",
    "showTurnDuration",
    "spinnerTipsEnabled",
    "spinnerTipsOverride",
    "spinnerVerbs",
    "terminalProgressBarEnabled",
];

/// Settings whose command hands Claude Code a key or a sign-in.
const KEYS: &[&str] = &[
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "gcpAuthRefresh",
];

/// Settings whose command Claude Code runs for itself.
const HELPERS: &[&str] = &[
    "fileSuggestion",
    "otelHeadersHelper",
    "statusLine",
    "subagentStatusLine",
];

/// Whether setting `key` of a `settings.local.json` can be handed to a session as it is: of the kind
/// Claude Code takes there. The rest of `HARMLESS` is how it looks, or what Trek sets itself.
fn fits(key: &str, v: &Value) -> bool {
    match key {
        "language" | "model" | "outputStyle" => v.is_string(),
        "alwaysThinkingEnabled"
        | "includeCoAuthoredBy"
        | "includeGitInstructions"
        | "respectGitignore" => v.is_boolean(),
        "disabledMcpjsonServers" => v.as_array().is_some_and(|l| l.iter().all(Value::is_string)),
        "statusLine" | "subagentStatusLine" | "fileSuggestion" => {
            let plain = |(k, v): (&String, &Value)| match k.as_str() {
                "type" => *v == "command",
                "command" => v.is_string(),
                "padding" => v.is_u64(),
                _ => false,
            };
            v["type"] == "command"
                && v["command"].is_string()
                && v.as_object().is_some_and(|o| o.iter().all(plain))
        }
        "otelHeadersHelper" => v.is_string(),
        k if KEYS.contains(&k) => v.is_string(),
        _ => false,
    }
}

/// Whether `place`, one of `extraKnownMarketplaces`, is somewhere on the web as Claude Code takes
/// it. (One in a folder can be relative to its settings.)
fn is_marketplace(place: &Value) -> bool {
    let source = &place["source"];
    let whole = |o: &Value, may: &[&str]| {
        o.as_object()
            .is_some_and(|o| o.keys().all(|k| may.contains(&k.as_str())))
    };
    let at = match source["source"].as_str() {
        Some("github") => "repo",
        Some("git") => "url",
        _ => return false,
    };
    let texts = |k: &str| source[k].is_null() || source[k].is_string();
    whole(place, &["source"])
        && whole(source, &["source", at, "ref"])
        && source[at].is_string()
        && texts("ref")
}

/// In a skill's, command's or sub-agent's front matter: what runs, or lets something run.
const FRONT_KEYS: &[&str] = &[
    "hooks",
    "mcpServers",
    "allowed-tools",
    "allowedTools",
    "permissionMode",
];

/// A config file is read up to here; a longer one can't be shown to be harmless.
const FILE_MAX: u64 = 8 << 20;
/// Files and folders looked at in one folder of skills, commands or a plugin, and how deep. Past
/// that it's a part no yes covers (`Part::unchecked`).
const FILES_MAX: usize = 40_000;
const DEPTH_MAX: usize = 64;
/// Of one command: how often one of its words is looked for in a folder it may go to, how many such
/// folders there may be, and how far one recipe that runs another is followed. Past these it's a
/// part no yes covers, so they're well above what the scripts of a large `package.json` come to.
const LOOKS_MAX: usize = 250_000;
const FOLDERS_MAX: usize = 256;
const RECIPES_DEEP: usize = 8;
/// The scripts of a `package.json` that a package manager runs unasked, when it installs.
const BY_THEMSELVES: &[&str] = &[
    "pnpm:devPreinstall",
    "preinstall",
    "install",
    "postinstall",
    "prepublish",
    "preprepare",
    "prepare",
    "postprepare",
    "predependencies",
    "dependencies",
    "postdependencies",
];
/// As long as a path can be; and up to where a word is tried from each of its slashes.
const WORD_MAX: usize = 4096;
const WORD_USUAL: usize = 1024;

/// What Claude Code would read for a session in `cwd` that runs or changes something. Reads files
/// only: call it off the main thread.
pub fn read(cwd: &Path) -> ProjectConfig {
    let cwd = canonical(cwd);
    let root = crate::worktree::checkout_root(&cwd);
    let repository = root.join(".git").exists().then_some(root);
    let main = repository
        .as_deref()
        .and_then(crate::worktree::main_checkout)
        .map(|m| canonical(&m));
    // The same folder in the main checkout.
    let main_cwd = main.as_ref().zip(repository.as_ref()).map(|(m, r)| {
        cwd.strip_prefix(r)
            .map_or_else(|_| m.clone(), |rest| m.join(rest))
    });
    let mut roots: Vec<PathBuf> = vec![cwd.clone()];
    roots.extend(repository.clone());
    let mut seen = HashSet::new();
    roots.retain(|r| seen.insert(r.clone()));
    let own = roots.len();
    roots.extend(main.clone());
    roots.extend(main_cwd);
    let mut seen = HashSet::new();
    roots.retain(|r| seen.insert(r.clone()));

    let users = users_folders();
    let theirs = |dir: &Path| users.contains(dir);
    let mut find = Find {
        roots: roots.clone(),
        own,
        local: false,
        config: ProjectConfig {
            project: main
                .clone()
                .or_else(|| repository.clone())
                .unwrap_or_else(|| cwd.clone()),
            parts: vec![],
            scripts: BTreeSet::new(),
            guards: Guards::default(),
            local: Local::default(),
        },
    };
    for dir in roots.iter().filter(|d| !theirs(d)) {
        if *dir == cwd {
            find.settings(&dir.join(".claude/settings.json"));
        }
        find.local = true;
        find.settings(&dir.join(".claude/settings.local.json"));
        find.local = false;
    }
    for dir in cwd.ancestors().filter(|d| !theirs(d)) {
        find.servers(&dir.join(".mcp.json"));
    }
    let above = cwd
        .ancestors()
        .take_while(|d| repository.as_deref().is_none_or(|r| d.starts_with(r)));
    let mut seen = HashSet::new();
    for dir in above.chain(roots.iter().map(PathBuf::as_path)) {
        if theirs(dir) || !seen.insert(dir.to_path_buf()) {
            continue;
        }
        find.written(&dir.join(".claude/skills"), Written::Skill);
        find.written(&dir.join(".claude/commands"), Written::Command);
        find.written(&dir.join(".claude/agents"), Written::Agent);
    }
    let mut config = find.config;
    // Said in another file as well, it's loaded with that one.
    let elsewhere: HashSet<String> = (config.parts.iter())
        .filter(|p| !p.local)
        .map(|p| p.print.clone())
        .collect();
    config
        .parts
        .retain(|p| !(p.local && elsewhere.contains(&p.print)));
    config
        .parts
        .sort_by(|a, b| (a.kind, &a.file, &a.name).cmp(&(b.kind, &b.file, &b.name)));
    let mut seen = HashSet::new();
    config.parts.retain(|p| seen.insert(p.print.clone()));
    config
}

/// Folders whose `.claude` is the user's own config, not a project's: what's there is theirs, and
/// loaded for every session anyway.
fn users_folders() -> HashSet<PathBuf> {
    HashSet::from([canonical(&crate::paths::home())])
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    Skill,
    Command,
    Agent,
}

/// A file as found: `None` when there's none there, an error when there is and it can't be read
/// (a folder, a pipe, one too large).
fn contents(path: &Path) -> Option<Result<Vec<u8>, ()>> {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        // A link to nowhere is nothing to Claude Code either.
        Err(e) if is_absent(&e) => return None,
        Err(_) => return Some(Err(())),
    };
    if !meta.is_file() || meta.len() > FILE_MAX {
        return Some(Err(()));
    }
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|f| f.take(FILE_MAX + 1).read_to_end(&mut bytes))
        .is_ok_and(|n| n as u64 <= FILE_MAX);
    Some(read.then_some(bytes).ok_or(()))
}

fn text_of(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.strip_prefix('\u{feff}').unwrap_or(&text).to_string()
}

/// `v` with each object's keys in order, so that the same config reads the same.
fn ordered(v: &Value) -> String {
    match v {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, String> =
                map.iter().map(|(k, v)| (k, ordered(v))).collect();
            let inside: Vec<String> = sorted
                .iter()
                .map(|(k, v)| format!("{}:{v}", Value::from(k.as_str())))
                .collect();
            format!("{{{}}}", inside.join(","))
        }
        Value::Array(list) => {
            let inside: Vec<String> = list.iter().map(ordered).collect();
            format!("[{}]", inside.join(","))
        }
        other => other.to_string(),
    }
}

/// Every text in `v`, for the files a command names.
fn texts<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::String(s) => out.push(s),
        Value::Array(list) => list.iter().for_each(|v| texts(v, out)),
        Value::Object(map) => map.values().for_each(|v| texts(v, out)),
        _ => {}
    }
}

/// What a command names of the project's.
#[derive(Default)]
struct Named {
    files: BTreeSet<PathBuf>,
    /// With the file it's in, what a runner the command starts (`npm run`, `make`) goes by: each
    /// that was come across, since what's found on the way can say which one is meant.
    recipes: BTreeSet<(PathBuf, String)>,
    /// There's more that wasn't followed.
    cut: bool,
}

struct Find {
    /// The folders a command's relative path may be in.
    roots: Vec<PathBuf>,
    /// How many of them, from the first, are the session's own checkout. The rest are the main
    /// one's, for a worktree: a file of theirs counts only where the worktree hasn't got it.
    own: usize,
    /// The file being read is a `settings.local.json`.
    local: bool,
    config: ProjectConfig,
}

impl Find {
    /// `path` as shown: from the project's folder where it's inside, else from the home folder.
    fn shown(&self, path: &Path) -> String {
        self.roots
            .iter()
            .find_map(|r| path.strip_prefix(r).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| crate::paths::tildify(path))
    }

    /// Add a part whose fingerprint is of `says` and of the project's files the texts in `runs`
    /// name.
    fn add(&mut self, kind: Kind, name: &str, detail: &str, file: &Path, says: &str, runs: &Value) {
        let mut hash = sha2::Sha256::new();
        let mut put = |bytes: &[u8]| {
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        put(format!("{kind:?}").as_bytes());
        put(name.as_bytes());
        put(says.as_bytes());
        let mut said = vec![];
        texts(runs, &mut said);
        let Named {
            files,
            recipes,
            cut,
        } = self.named(&said);
        let mut unchecked = cut;
        for path in &files {
            let digest = digest_of(path);
            unchecked |= digest.is_none();
            put(self.shown(path).as_bytes());
            put(digest.as_deref().unwrap_or(UNCHECKED.as_bytes()));
        }
        for (path, recipe) in &recipes {
            unchecked |= recipe == UNCHECKED;
            put(self.shown(path).as_bytes());
            put(recipe.as_bytes());
        }
        let print = hex::encode(hash.finalize());
        self.config.scripts.extend(files);
        self.config.parts.push(Part {
            kind,
            name: name.to_string(),
            detail: detail.to_string(),
            file: self.shown(file),
            print,
            local: self.local,
            unchecked,
        });
    }

    /// The part added last is of something that wasn't all looked at.
    fn unchecked(&mut self) {
        if let Some(part) = self.config.parts.last_mut() {
            part.unchecked = true;
        }
    }

    /// `piece`, settings that say just the part added last, for a session without the file. Not
    /// where it doesn't read (`fits`): Claude Code passes over all of the settings it's handed for
    /// one value of the wrong kind, Trek's own among them.
    fn piece(&mut self, fits: bool, piece: Value) {
        if self.local && fits {
            let print = self.config.parts.last().map(|p| p.print.clone());
            self.config.local.0.push((print, piece));
        }
    }

    /// The project's files that a command, in `said` with its arguments, names. A shell can spell a
    /// path in more ways than are read here, so a word is tried each way it could be one: better
    /// a file too many in a fingerprint than one missing.
    fn named(&self, said: &[&str]) -> Named {
        let (own, main) = self.roots.split_at(self.own);
        let mut out = Named::default();
        let mut words: Vec<String> = vec![];
        let mut seen = HashSet::new();
        let mut said: Vec<String> = said.iter().map(|s| s.to_string()).collect();
        // A recipe (`npm run x`) names files and other recipes in its turn.
        for _ in 0..RECIPES_DEEP {
            let before = words.len();
            for text in said.drain(..) {
                words.extend(
                    words_of(&text)
                        .into_iter()
                        .filter(|w| seen.insert(w.clone())),
                );
            }
            // (So it ends for recipes that run each other in a circle.)
            if words.len() == before {
                break;
            }
            let (Some(here), Some(there)) = (folders_in(own, &words), folders_in(main, &words))
            else {
                out.cut = true;
                break;
            };
            for word in &words {
                let found = files_at(&here, own, word);
                out.files.extend(match found.is_empty() {
                    true => files_at(&there, main, word),
                    false => found,
                });
            }
            let mut recipes = recipes_in(&here, &words);
            if recipes.is_empty() {
                recipes = recipes_in(&there, &words);
            }
            for (path, recipe, runs) in recipes {
                if out.recipes.insert((path, recipe)) {
                    said.extend(runs);
                }
            }
        }
        out.cut |= (said.iter()).any(|text| words_of(text).iter().any(|w| !seen.contains(w)));
        out
    }

    /// Something Claude Code may read and Trek can't make out: a yes to it still holds for its
    /// contents as they are, where those can be told.
    fn unreadable(&mut self, file: &Path, bytes: &[u8]) {
        let says = match bytes.is_empty() {
            true => digest_or_unchecked(file),
            false => hex::encode(sha2::Sha256::digest(bytes)),
        };
        let name = self.shown(file);
        self.add(Kind::Other, &name, "", file, &says, &Value::Null);
        if says == UNCHECKED {
            self.unchecked();
        }
    }

    /// The JSON object in `file`; what's there and isn't one is a part.
    fn object(&mut self, file: &Path) -> Option<serde_json::Map<String, Value>> {
        let bytes = match contents(file)? {
            Ok(bytes) => bytes,
            Err(()) => {
                self.unreadable(file, b"");
                return None;
            }
        };
        let text = text_of(&bytes);
        if text.trim().is_empty() {
            return None;
        }
        match serde_json::from_str(&text) {
            Ok(Value::Object(map)) => Some(map),
            _ => {
                self.unreadable(file, &bytes);
                None
            }
        }
    }

    fn settings(&mut self, file: &Path) {
        let cwd = self.roots.first().cloned();
        for (key, v) in self.object(file).into_iter().flatten() {
            let says = ordered(&v);
            match (key.as_str(), &v) {
                (k, _) if HARMLESS.contains(&k) => {
                    if self.local && fits(k, &v) {
                        self.config.local.0.push((None, json!({ k: v })));
                    }
                }
                (_, Value::Null) => {}
                ("hooks", Value::Object(events)) => {
                    for (event, groups) in events {
                        self.hooks(event, groups, file);
                    }
                }
                ("env", Value::Object(vars)) => {
                    for (var, value) in vars {
                        let kind = match () {
                            () if sends(var) => Kind::Sends,
                            () if steers(var) => Kind::Steers,
                            () => Kind::Env,
                        };
                        // Only a host is shown: a variable may hold a secret.
                        let host = value.as_str().and_then(host_of).unwrap_or_default();
                        let host = if kind == Kind::Sends {
                            host
                        } else {
                            String::new()
                        };
                        self.add(kind, var, &host, file, &ordered(value), value);
                        let one = value.is_string() || value.is_number() || value.is_boolean();
                        self.piece(one, json!({ "env": { var: value } }));
                    }
                }
                ("permissions", Value::Object(rules)) => {
                    for (list, rules) in rules {
                        // These only take away.
                        let guards = match list.as_str() {
                            "deny" => &mut self.config.guards.deny,
                            "ask" => &mut self.config.guards.ask,
                            _ => {
                                self.grants(list, rules, file);
                                continue;
                            }
                        };
                        let rules = rules.as_array().into_iter().flatten();
                        // (The main checkout's hold in its worktrees as well.)
                        let folders = [file.parent().and_then(Path::parent), cwd.as_deref()];
                        for rule in rules.filter_map(Value::as_str) {
                            for folder in folders.into_iter().flatten() {
                                let rule = anywhere(rule, folder);
                                if !guards.contains(&rule) {
                                    guards.push(rule);
                                }
                            }
                        }
                    }
                }
                ("enabledPlugins", Value::Object(plugins)) => {
                    for (name, on) in plugins {
                        if *on == false {
                            // Off here, whatever the project's other settings say of it.
                            if self.local {
                                let off = json!({ "enabledPlugins": { name: false } });
                                self.config.local.0.push((None, off));
                            }
                            continue;
                        }
                        self.add(Kind::Plugin, name, "", file, &ordered(on), &Value::Null);
                        self.piece(on.is_boolean(), json!({ "enabledPlugins": { name: on } }));
                    }
                }
                ("extraKnownMarketplaces", Value::Object(places)) => {
                    for (name, place) in places {
                        // One in the project's own folder changes with it.
                        let mut says = ordered(place);
                        let mut paths = vec![];
                        let mut whole = true;
                        texts(place, &mut paths);
                        for path in paths {
                            for root in self.roots.clone() {
                                let dir = plain(&root.join(path));
                                if dir != root && dir.starts_with(&root) && dir.is_dir() {
                                    let digest = digest_of_folder(&dir);
                                    whole &= digest.is_some();
                                    says.push_str(digest.as_deref().unwrap_or(UNCHECKED));
                                }
                            }
                        }
                        self.add(Kind::Plugin, name, "", file, &says, place);
                        if !whole {
                            self.unchecked();
                        }
                        self.piece(
                            is_marketplace(place),
                            json!({ "extraKnownMarketplaces": { name: place } }),
                        );
                    }
                }
                (k, v) if KEYS.contains(&k) || HELPERS.contains(&k) => {
                    let kind = if KEYS.contains(&k) {
                        Kind::Key
                    } else {
                        Kind::Helper
                    };
                    let command = v["command"].as_str().or(v.as_str()).unwrap_or(&says);
                    self.add(kind, k, command, file, &says, v);
                    self.piece(fits(k, v), json!({ k: v }));
                }
                (k, v) => self.add(Kind::Other, k, "", file, &says, v),
            }
        }
    }

    /// The rules of `list`, which let something through.
    fn grants(&mut self, list: &str, rules: &Value, file: &Path) {
        let each: Vec<&Value> = match rules {
            Value::Array(rules) => rules.iter().collect(),
            one => vec![one],
        };
        for rule in each {
            let shown = match (list, rule.as_str()) {
                ("allow", Some(rule)) => rule.to_string(),
                (_, Some(rule)) => format!("{list}: {rule}"),
                (_, None) => format!("{list}: {rule}"),
            };
            self.add(
                Kind::Allows,
                list,
                &shown,
                file,
                &ordered(rule),
                &Value::Null,
            );
            let folder = file.parent().and_then(Path::parent);
            // One about the main checkout's files says nothing of a worktree's.
            let own = (self.roots.iter().take(self.own)).any(|r| Some(r.as_path()) == folder);
            match (list, rule.as_str(), folder) {
                ("allow" | "additionalDirectories", Some(text), Some(folder)) => {
                    let given = anywhere(text, folder);
                    let piece = json!({ "permissions": { list: [given] } });
                    self.piece(rules.is_array() && (own || given == text), piece);
                }
                // Every session is started in the mode Trek has it in.
                ("defaultMode", ..) => self.piece(true, json!({})),
                _ => {}
            }
        }
    }

    fn hooks(&mut self, event: &str, groups: &Value, file: &Path) {
        let kind = match event {
            "PreToolUse" | "PermissionRequest" => Kind::Answers,
            _ => Kind::Hook,
        };
        for group in groups.as_array().into_iter().flatten() {
            let matcher = group["matcher"].as_str().unwrap_or_default();
            let hooks = group["hooks"].as_array().cloned().unwrap_or_default();
            for hook in &hooks {
                let detail = command_line(hook);
                let name = match kind {
                    Kind::Answers if matches!(matcher, "*" | ".*") => "",
                    Kind::Answers => matcher,
                    _ => event,
                };
                let says = format!("{event}\n{matcher}\n{}", ordered(hook));
                self.add(kind, name, &detail, file, &says, hook);
                let mut only = group.clone();
                only["hooks"] = json!([hook]);
                self.piece(hook.is_object(), json!({ "hooks": { event: [only] } }));
            }
            if hooks.is_empty() && !group.is_null() {
                self.add(kind, event, "", file, &ordered(group), group);
            }
        }
        if !groups.is_array() && !groups.is_null() {
            self.add(kind, event, "", file, &ordered(groups), groups);
        }
    }

    fn servers(&mut self, file: &Path) {
        let Some(map) = self.object(file) else {
            return;
        };
        match map.get("mcpServers") {
            Some(Value::Object(servers)) => {
                for (name, server) in servers {
                    let detail = command_line(server);
                    self.add(Kind::Server, name, &detail, file, &ordered(server), server);
                    // One reached at an address can have a command make its headers.
                    if let Some(helper) = server["headersHelper"].as_str() {
                        let runs = Value::from(helper);
                        self.add(Kind::Helper, name, helper, file, helper, &runs);
                    }
                }
            }
            None if map.is_empty() => {}
            // Not as it's written today: some version may still read it.
            _ => self.unreadable(file, ordered(&Value::Object(map)).as_bytes()),
        }
    }

    /// The skills, commands or sub-agents under `dir`.
    fn written(&mut self, dir: &Path, what: Written) {
        let mut found = Walk::default();
        if !found.all_of(dir) {
            let name = self.shown(dir);
            self.add(Kind::Other, &name, "", dir, UNCHECKED, &Value::Null);
            self.unchecked();
        }
        for file in found.files {
            let named = |name: &str| {
                file.file_name()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
            };
            if what == Written::Skill && named("plugin.json") {
                let holder = file.parent();
                if !holder.is_some_and(|d| d.ends_with(".claude-plugin")) {
                    continue;
                }
                let Some(plugin) = holder.and_then(Path::parent) else {
                    continue;
                };
                let name = name_of(plugin);
                let digest = digest_of_folder(plugin);
                let says = digest.as_deref().unwrap_or(UNCHECKED);
                self.add(Kind::Plugin, &name, "", &file, says, &Value::Null);
                if digest.is_none() {
                    self.unchecked();
                }
                continue;
            }
            let markdown = file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("md"));
            if !markdown || (what == Written::Skill && !named("SKILL.md")) {
                continue;
            }
            let bytes = match contents(&file) {
                Some(Ok(bytes)) => bytes,
                Some(Err(())) => {
                    self.unreadable(&file, b"");
                    continue;
                }
                None => continue,
            };
            let text = text_of(&bytes);
            let name = match what {
                Written::Skill => file.parent().map(name_of).unwrap_or_default(),
                _ => name_of(&file.with_extension("")),
            };
            let front = front_matter(&text);
            let brings: Vec<&str> = (FRONT_KEYS.iter().copied())
                .filter(|k| has_key(front, k))
                .collect();
            if !brings.is_empty() || unusual_yaml(front) {
                let runs = Value::from(front);
                self.add(Kind::Brings, &name, &brings.join(", "), &file, front, &runs);
            }
            // (In the whole file: where the front matter ends is Claude Code's to say, and it
            // takes a `---` within a line for it.)
            if what != Written::Agent {
                for command in inline_commands(&text) {
                    let runs = Value::from(command);
                    self.add(Kind::Inline, &name, command, &file, command, &runs);
                }
            }
        }
    }
}

/// The words of a command that could be a path in the project, in order: as the shell reads them
/// (quotes joined, `"$ROOT"/"my tools"/run`), and cut wherever another reader might.
fn words_of(text: &str) -> Vec<String> {
    let mut words = vec![text.to_string()];
    words.extend(shell_words(text));
    let ends =
        |c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ';' | '|' | '&' | '(' | ')');
    let cuts = |c: char| ends(c) || matches!(c, '=' | '<' | '>' | ',' | ':' | '{' | '}' | '%');
    words.extend(text.split(ends).map(str::to_string));
    words.extend(text.split(cuts).map(str::to_string));
    let mut out: Vec<String> = vec![];
    let mut module = false;
    for word in words {
        let word = word.trim();
        if word.is_empty() || word.len() > WORD_MAX {
            continue;
        }
        let mut put = |w: &str| {
            if !w.is_empty() {
                out.push(w.to_string());
            }
        };
        put(word);
        // `python -m tools.run`
        if std::mem::replace(&mut module, word == "-m") && word.contains('.') {
            put(&word.replace('.', "/"));
        }
        // After a variable or a substitution for the project's folder, whichever way it's
        // written: what follows it.
        if word.contains(['$', '%', '}', ')', '`']) {
            let slashes = match word.len() > WORD_USUAL {
                true => 4,
                false => usize::MAX,
            };
            for (at, _) in word.match_indices(['/', '\\']).take(slashes) {
                put(&word[at + 1..]);
            }
        } else if let Some(rest) = word.strip_prefix("~/") {
            put(&crate::paths::home().join(rest).to_string_lossy());
        }
        put(word.trim_start_matches(['/', '\\']));
    }
    out
}

/// `text` cut into words as a shell does: quotes hold one together and are gone from it.
fn shell_words(text: &str) -> Vec<String> {
    let (mut out, mut word) = (vec![], String::new());
    let mut quote = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            // (Before anything else it's a Windows path's.)
            (None, '\\')
                if chars
                    .peek()
                    .is_some_and(|n| n.is_whitespace() || "\"'".contains(*n)) =>
            {
                word.extend(chars.next())
            }
            (None, c) if c.is_whitespace() || matches!(c, ';' | '|' | '&' | '<' | '>') => {
                out.push(std::mem::take(&mut word))
            }
            (_, c) => word.push(c),
        }
    }
    out.push(word);
    out.retain(|w| !w.is_empty());
    out
}

/// `roots`, and the folders in them that `words` name, one from another: `cd tools && ./run` runs
/// `tools/run`. None when that's too many to look for each word in.
fn folders_in(roots: &[PathBuf], words: &[String]) -> Option<Vec<PathBuf>> {
    let mut out = roots.to_vec();
    let too_many = |n: usize| n > roots.len() + FOLDERS_MAX || n * words.len() > LOOKS_MAX;
    if too_many(out.len()) {
        return None;
    }
    for word in words {
        for at in 0..out.len() {
            let dir = plain(&out[at].join(word));
            if inside(&dir, roots) && dir.is_dir() && !out.contains(&dir) {
                out.push(dir);
                if too_many(out.len()) {
                    return None;
                }
            }
        }
    }
    Some(out)
}

/// Whether `path` is in one of `roots`. What's outside the project isn't the project's to change.
fn inside(path: &Path, roots: &[PathBuf]) -> bool {
    roots.iter().any(|r| path != r && path.starts_with(r))
}

/// What a runner among `words` goes by, from the first of `folders` that has it: the file, its
/// text that counts, and what that runs. Of a `package.json`, the scripts the words name (all of
/// them, where they name none) and `BY_THEMSELVES`; the rest of it changes all the time.
fn recipes_in(folders: &[PathBuf], words: &[String]) -> Vec<(PathBuf, String, Vec<String>)> {
    let runs = |names: &[&str]| {
        words.iter().any(|w| {
            let program = w.rsplit(['/', '\\']).next().unwrap_or_default();
            let program = program.strip_suffix(".cmd").unwrap_or(program);
            names.contains(&program)
        })
    };
    let mut out = vec![];
    const RUNNERS: &[(&[&str], &[&str])] = &[
        (&["make", "gmake"], &["GNUmakefile", "makefile", "Makefile"]),
        (&["just"], &["justfile", ".justfile", "Justfile"]),
        (&["task"], &["Taskfile.yml", "Taskfile.yaml"]),
        (&["rake"], &["Rakefile"]),
    ];
    for (runners, files) in RUNNERS {
        if runs(runners) {
            let all = (folders.iter()).flat_map(|d| files.iter().map(move |f| d.join(f)));
            for file in all.filter(|f| f.is_file()) {
                let digest = digest_or_unchecked(&file);
                out.push((file, digest, vec![]));
            }
        }
    }
    if runs(&["npm", "pnpm", "yarn", "bun", "corepack"]) {
        for file in folders.iter().map(|d| d.join("package.json")) {
            let bytes = match contents(&file) {
                Some(Ok(bytes)) => bytes,
                Some(Err(())) => {
                    let digest = digest_or_unchecked(&file);
                    out.push((file, digest, vec![]));
                    continue;
                }
                None => continue,
            };
            let package: Value = serde_json::from_str(&text_of(&bytes)).unwrap_or_default();
            let Some(scripts) = package["scripts"].as_object() else {
                continue;
            };
            let named = |name: &str| words.iter().any(|w| w == name);
            let picked = |name: &str| {
                named(name)
                    || ["pre", "post"]
                        .iter()
                        .any(|p| name.strip_prefix(p).is_some_and(named))
            };
            let none = !scripts.keys().any(|name| picked(name));
            let scripts: BTreeMap<&String, &Value> = scripts
                .iter()
                .filter(|(name, _)| none || picked(name) || BY_THEMSELVES.contains(&name.as_str()))
                .collect();
            let recipe = scripts.iter().map(|(n, v)| format!("{n}: {v}\n")).collect();
            let runs = scripts.values().filter_map(|v| v.as_str());
            out.push((file, recipe, runs.map(str::to_string).collect()));
        }
    }
    out
}

/// The files that `word`, a path from one of `folders` in `roots`, is there: itself, without its
/// ending, or what a folder starts with (`node ./server`, `python ./tool`).
fn files_at(folders: &[PathBuf], roots: &[PathBuf], word: &str) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    for folder in folders {
        let path = plain(&folder.join(word));
        if !inside(&path, roots) {
            continue;
        }
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => _ = found.insert(path),
            Ok(m) if m.is_dir() => found.extend(
                [
                    "package.json",
                    "index.js",
                    "index.mjs",
                    "index.cjs",
                    "index.ts",
                    "__main__.py",
                    "__init__.py",
                ]
                .map(|entry| path.join(entry))
                .into_iter()
                .filter(|entry| entry.is_file()),
            ),
            _ if path.parent().is_some_and(Path::is_dir) => {
                let name = name_of(&path);
                found.extend(
                    [
                        "js", "mjs", "cjs", "ts", "py", "sh", "cmd", "bat", "exe", "ps1",
                    ]
                    .map(|end| path.with_file_name(format!("{name}.{end}")))
                    .into_iter()
                    .filter(|file| file.is_file()),
                )
            }
            _ => {}
        }
    }
    found
}

/// A rule from the settings of `folder`, as it reads from anywhere: `Read(/x)` starts at that
/// folder, which Claude Code can't tell of a rule it's handed.
fn anywhere(rule: &str, folder: &Path) -> String {
    let as_it_is = || rule.to_string();
    let Some((tool, rest)) = rule.split_once('(') else {
        return as_it_is();
    };
    let of_files = matches!(
        tool,
        "Read" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" | "Glob" | "Grep"
    );
    match rest.strip_prefix('/') {
        Some(path) if of_files && !path.starts_with('/') => {
            // `//` and the whole path; a drive is a folder there (`//c/Users`).
            let folder = folder.to_string_lossy().replace('\\', "/");
            let folder = folder.trim_start_matches("//?/");
            let folder = match folder.split_once(":/") {
                Some((drive, rest)) => format!("{}/{rest}", drive.to_lowercase()),
                None => folder.trim_start_matches('/').to_string(),
            };
            format!("{tool}(//{folder}/{path}")
        }
        _ => as_it_is(),
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The files under a folder, links followed, in order.
#[derive(Default)]
struct Walk {
    files: Vec<PathBuf>,
    /// Files and folders come across.
    seen: usize,
    /// The folders on the way to where it is, as they really are.
    way: Vec<PathBuf>,
}

impl Walk {
    /// Look through `dir`. False when there's more than is looked at, or something can't be.
    fn all_of(&mut self, dir: &Path) -> bool {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(e) => return is_absent(&e),
        };
        let real = canonical(dir);
        // A link back to a folder it's in: that one is being looked through.
        if self.way.contains(&real) {
            return true;
        }
        if self.way.len() > DEPTH_MAX {
            return false;
        }
        self.way.push(real);
        let paths: std::io::Result<Vec<PathBuf>> = entries.map(|e| Ok(e?.path())).collect();
        let Ok(mut paths) = paths else {
            return false;
        };
        paths.sort();
        for path in paths {
            let meta = match std::fs::metadata(&path) {
                Ok(meta) => meta,
                // (A link to nowhere.)
                Err(e) if is_absent(&e) => continue,
                Err(_) => return false,
            };
            self.seen += 1;
            if self.seen > FILES_MAX || (meta.is_dir() && !self.all_of(&path)) {
                return false;
            }
            if !meta.is_dir() {
                self.files.push(path);
            }
        }
        self.way.pop();
        true
    }
}

/// `path` without its `.` and `..`, by its words alone.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::ParentDir => _ = out.pop(),
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

/// Whether `error` says there's nothing at the path asked for, not that it can't be looked at.
fn is_absent(error: &std::io::Error) -> bool {
    use std::io::ErrorKind::{NotADirectory, NotFound};
    matches!(error.kind(), NotFound | NotADirectory)
}

/// The digest of the file at `path`, read through a link; empty for what isn't one (a pipe, a
/// socket): opening a pipe waits until something writes to it. None for a file that can't be read.
fn digest_of(path: &Path) -> Option<Vec<u8>> {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Some(vec![]),
        Err(e) => return is_absent(&e).then(Vec::new),
    }
    let mut hash = sha2::Sha256::new();
    let read = std::fs::File::open(path).and_then(|mut f| {
        let mut buffer = [0u8; 64 * 1024];
        loop {
            match f.read(&mut buffer)? {
                0 => return Ok(()),
                n => hash.update(&buffer[..n]),
            }
        }
    });
    read.ok().map(|()| hash.finalize().to_vec())
}

fn digest_or_unchecked(path: &Path) -> String {
    digest_of(path).map_or_else(|| UNCHECKED.to_string(), hex::encode)
}

/// In place of the digest of what wasn't all looked at.
const UNCHECKED: &str = "not all checked";

/// The digest of all that's in `dir`. None when not all of it was looked at.
fn digest_of_folder(dir: &Path) -> Option<String> {
    let mut found = Walk::default();
    if !found.all_of(dir) {
        return None;
    }
    let mut hash = sha2::Sha256::new();
    hash.update([u8::from(found.files.iter().all(|f| f.is_file()))]);
    for file in &found.files {
        let name = file.strip_prefix(dir).unwrap_or(file);
        hash.update(name.to_string_lossy().replace('\\', "/").as_bytes());
        hash.update([0]);
        hash.update(digest_of(file)?);
    }
    Some(hex::encode(hash.finalize()))
}

/// What a hook or a server runs, or the address it reaches, as one line.
fn command_line(v: &Value) -> String {
    if let Some(command) = v["command"].as_str() {
        let args = v["args"].as_array().into_iter().flatten();
        return std::iter::once(command)
            .chain(args.filter_map(Value::as_str))
            .collect::<Vec<_>>()
            .join(" ");
    }
    (v["url"]
        .as_str()
        .map(|u| host_of(u).unwrap_or_else(|| u.to_string())))
    .or_else(|| v["prompt"].as_str().map(str::to_string))
    .or_else(|| v["type"].as_str().map(str::to_string))
    .unwrap_or_default()
}

/// The host an address names, without the sign-in it may carry.
fn host_of(address: &str) -> Option<String> {
    let (_, rest) = address.trim().split_once("://")?;
    let rest = rest.split(['/', '?', '#', '\\']).next()?;
    let host = rest.rsplit('@').next()?;
    (!host.is_empty()).then(|| host.to_string())
}

/// Whether the variable `name` says where Claude Code's requests go, or what they're signed in or
/// trusted with. One that's only the project's (`DATABASE_URL`) doesn't.
fn sends(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    const ANYONES: &[&str] = &[
        "ALL_PROXY",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NODE_EXTRA_CA_CERTS",
        "NODE_TLS_REJECT_UNAUTHORIZED",
        "NODE_USE_ENV_PROXY",
        "NO_PROXY",
        "SSL_CERT_DIR",
        "SSL_CERT_FILE",
    ];
    const FAMILIES: &[&str] = &[
        "ANTHROPIC_",
        "AWS_",
        "AZURE_",
        "CLAUDE_",
        "CLOUDSDK_",
        "CLOUD_ML_",
        "GCLOUD_",
        "GOOGLE_",
        "OTEL_",
        "VERTEX_",
    ];
    const SAYS: &[&str] = &[
        "URL",
        "PROXY",
        "ENDPOINT",
        "HOST",
        "_USE_",
        "KEY",
        "TOKEN",
        "AUTH",
        "CERT",
        "TLS",
        "SSL",
        "CREDENTIAL",
        "HEADERS",
        "PROFILE",
    ];
    ANYONES.contains(&name.as_str())
        || (FAMILIES.iter().any(|f| name.starts_with(f))
            && SAYS.iter().any(|w| name.contains(w))
            && !name.ends_with("_TOKENS"))
}

/// Whether the variable `name` has other programs or code run than a command says.
fn steers(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    const THEY: &[&str] = &[
        "BASH_ENV",
        "BROWSER",
        "CLAUDE_CODE_SHELL",
        "CLAUDE_CODE_SHELL_PREFIX",
        "CLAUDE_ENV_FILE",
        "COMSPEC",
        "EDITOR",
        "ENV",
        "JAVA_TOOL_OPTIONS",
        "NODE_OPTIONS",
        "NODE_PATH",
        "PAGER",
        "PATH",
        "PATHEXT",
        "PERL5LIB",
        "PERL5OPT",
        "PROMPT_COMMAND",
        "PYTHONHOME",
        "PYTHONPATH",
        "PYTHONSTARTUP",
        "RUBYLIB",
        "RUBYOPT",
        "SHELL",
        "VISUAL",
        "ZDOTDIR",
    ];
    THEY.contains(&name.as_str())
        || ["LD_", "DYLD_", "GIT_", "NPM_CONFIG_", "BASH_FUNC_"]
            .iter()
            .any(|f| name.starts_with(f))
}

/// The front matter of a Markdown file: as much as any reader would take for it.
fn front_matter(text: &str) -> &str {
    let start = text.trim_start();
    let Some(rest) = start.strip_prefix("---") else {
        return "";
    };
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        if at > 0 && line.trim_end().trim_end_matches('-').is_empty() && line.starts_with("---") {
            return &rest[..at];
        }
        at += line.len();
    }
    // Never closed: whichever way it's taken, nothing is missed.
    rest
}

/// Whether `front` has `key` somewhere as a YAML key, in block or flow style, quoted or not.
fn has_key(front: &str, key: &str) -> bool {
    front.match_indices(key).any(|(at, _)| {
        let before = front[..at].chars().next_back();
        let starts =
            before.is_none_or(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '{' | ','));
        let after = front[at + key.len()..].trim_start_matches(['"', '\'']);
        starts && after.trim_start().starts_with(':')
    })
}

/// YAML that can spell a key another way: an escape in quotes, an explicit key, a tag or an alias.
fn unusual_yaml(front: &str) -> bool {
    front.lines().any(|line| {
        let line = line.trim_start();
        (line.contains('\\') && line.contains('"'))
            || line.starts_with("? ")
            || line.starts_with(['!', '&', '*'])
            || line.starts_with("<<")
    })
}

/// The shell commands a slash command or a skill runs when it's used: `` !`…` `` and ```` ```! ````
/// blocks.
fn inline_commands(body: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = body;
    while let Some(at) = rest.find("!`") {
        rest = &rest[at + 2..];
        let end = rest.find('`').unwrap_or(rest.len());
        out.push(rest[..end].trim());
        rest = &rest[end..];
    }
    let mut rest = body;
    while let Some(at) = rest.find("```!") {
        rest = &rest[at + 4..];
        let end = rest.find("```").unwrap_or(rest.len());
        out.push(rest[..end].trim());
        rest = &rest[end..];
    }
    out.retain(|c| !c.is_empty());
    out
}

// ---- The user's answers ----

#[derive(Debug, Default, Serialize, Deserialize)]
struct Answers {
    #[serde(default)]
    projects: BTreeMap<String, Answer>,
}

/// Fingerprints of the parts the user said yes or no to, in one project, and of a whole setup
/// they kept off ([`ProjectConfig::whole`]).
#[derive(Debug, Default, Serialize, Deserialize)]
struct Answer {
    #[serde(default)]
    allowed: BTreeSet<String>,
    #[serde(default)]
    kept_off: BTreeSet<String>,
}

/// One writer at a time in this process.
static WRITING: Mutex<()> = Mutex::new(());

fn answers_file() -> PathBuf {
    crate::paths::data_dir().join("project-config.json")
}

/// The answers so far. A file that can't be read holds none: Trek asks again.
fn answers() -> Answers {
    std::fs::read(answers_file())
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Put settings `more` with `all` as Claude Code puts one file's with another's: lists together,
/// and of two single values the later.
pub fn add_settings(all: &mut Value, more: &Value) {
    match (all, more) {
        (Value::Object(all), Value::Object(more)) => {
            for (key, v) in more {
                add_settings(all.entry(key.as_str()).or_insert(Value::Null), v);
            }
        }
        (Value::Array(all), Value::Array(more)) => {
            for v in more {
                if !all.contains(v) {
                    all.push(v.clone());
                }
            }
        }
        (all, more) => *all = more.clone(),
    }
}

impl ProjectConfig {
    fn key(&self) -> String {
        self.project.to_string_lossy().into_owned()
    }

    /// The fingerprint of all of it together.
    fn whole(&self) -> String {
        let prints: BTreeSet<&str> = self.parts.iter().map(|p| p.print.as_str()).collect();
        let mut hash = sha2::Sha256::new();
        for print in prints {
            hash.update(print);
            hash.update([0]);
        }
        hex::encode(hash.finalize())
    }

    /// Where the user stands on what's here now, and what a session may load of it.
    pub fn stand(&self) -> Stand {
        let answers = answers();
        let none = Answer::default();
        let answer = answers.projects.get(&self.key()).unwrap_or(&none);
        let allowed = |print: &String| answer.allowed.contains(print);
        let mut rest = self.parts.iter().filter(|p| !allowed(&p.print)).peekable();
        let standing = match () {
            () if self.parts.is_empty() => Standing::Nothing,
            () if rest.peek().is_none() => Standing::Allowed,
            () if answer.kept_off.contains(&self.whole())
                || rest.all(|p| answer.kept_off.contains(&p.print)) =>
            {
                Standing::KeptOff
            }
            () => Standing::Unanswered,
        };
        let loads = self.loads(answer);
        let mut given = Value::Null;
        if loads == Loads::WithoutLocal {
            given = json!({});
            for (print, piece) in &self.local.0 {
                if print.as_ref().is_none_or(allowed) {
                    add_settings(&mut given, piece);
                }
            }
        }
        Stand {
            standing,
            loads,
            yes: self.yes(answer),
            given,
            any_yes: !answer.allowed.is_empty(),
            allowed: Allowed {
                parts: (self.parts.iter().map(|p| &p.print))
                    .filter(|print| allowed(print))
                    .cloned()
                    .collect(),
                unasked: (self.local.0.iter())
                    .filter(|(print, _)| print.is_none())
                    .map(|(_, piece)| piece.clone())
                    .collect(),
            },
        }
    }

    fn loads(&self, answer: &Answer) -> Loads {
        let allowed = |print: &String| answer.allowed.contains(print);
        let mut rest = self.parts.iter().filter(|p| !allowed(&p.print)).peekable();
        match () {
            () if rest.peek().is_none() => Loads::All,
            () if rest.all(|p| p.local) && self.local_can_be_given(allowed) => Loads::WithoutLocal,
            () => Loads::Nothing,
        }
    }

    fn yes(&self, answer: &Answer) -> Yes {
        let (unchecked, checked): (Vec<&Part>, Vec<&Part>) =
            self.parts.iter().partition(|p| p.unchecked);
        let all = Answer {
            allowed: checked.iter().map(|p| p.print.clone()).collect(),
            ..Answer::default()
        };
        match () {
            () if unchecked.is_empty() => Yes::TurnsOn,
            () if checked.is_empty() || self.loads(&all) == Loads::Nothing => Yes::AllStaysOff,
            () if all.allowed.is_subset(&answer.allowed) => Yes::RestIsOn,
            () => Yes::TurnsOn,
        }
    }

    /// Whether a session without the local settings can be handed all of them that's `allowed`.
    fn local_can_be_given(&self, allowed: impl Fn(&String) -> bool) -> bool {
        let given = |p: &Part| {
            self.local
                .0
                .iter()
                .any(|(print, _)| *print == Some(p.print.clone()))
        };
        (self.parts.iter())
            .filter(|p| p.local && allowed(&p.print))
            .all(given)
    }

    pub fn standing(&self) -> Standing {
        self.stand().standing
    }

    /// The parts the user hasn't said yes to: what a question names, since a yes covers them all.
    pub fn not_allowed(&self) -> Vec<Part> {
        let answers = answers();
        let allowed = answers.projects.get(&self.key()).map(|a| &a.allowed);
        (self.parts.iter())
            .filter(|p| !allowed.is_some_and(|a| a.contains(&p.print)))
            .cloned()
            .collect()
    }

    /// Keep the user's yes, for exactly the parts in this reading, which must be the one they were
    /// shown: what changed since is asked about again. What wasn't all looked at stays off, and isn't
    /// asked about each time.
    pub fn allow(&self) -> std::io::Result<()> {
        self.keep(|answer| {
            answer.kept_off.remove(&self.whole());
            for part in &self.parts {
                let (to, from) = match part.unchecked {
                    true => (&mut answer.kept_off, &mut answer.allowed),
                    false => (&mut answer.allowed, &mut answer.kept_off),
                };
                from.remove(&part.print);
                to.insert(part.print.clone());
            }
        })
    }

    /// Keep the user's no to the parts they hadn't said yes to: those are what they were shown.
    ///
    /// Where that leaves the whole setup off, it's off until the next yes: one said to how it was
    /// before (another branch, a worktree) doesn't turn it on again, and that is asked about anew.
    /// So too with nothing new, when a yes came in between: the later answer holds. Where only the
    /// local settings wait, what else has a yes was on all along and keeps it.
    pub fn keep_off(&self) -> std::io::Result<()> {
        self.keep_these_off(&[])
    }

    /// [`Self::keep_off`], where `shown` are the parts the question named: a yes to them that came
    /// in between counts no more.
    pub fn keep_these_off(&self, shown: &[Part]) -> std::io::Result<()> {
        self.keep(|answer| {
            for part in shown {
                answer.allowed.remove(&part.print);
            }
            let new = (self.parts.iter()).filter(|p| !answer.allowed.contains(&p.print));
            let new: Vec<String> = new.map(|p| p.print.clone()).collect();
            let rest_is_on =
                self.loads(answer) == Loads::WithoutLocal && new.len() < self.parts.len();
            if !rest_is_on {
                answer.allowed.clear();
                answer.kept_off.insert(self.whole());
            }
            answer.kept_off.extend(new);
        })
    }

    /// Turn the setup off: every part stays off, and no yes the project ever had counts any more,
    /// for how it was before or in a worktree either.
    pub fn turn_off(&self) -> std::io::Result<()> {
        self.keep(|answer| {
            answer.allowed.clear();
            (answer.kept_off).extend(self.parts.iter().map(|p| p.print.clone()));
        })
    }

    fn keep(&self, answered: impl FnOnce(&mut Answer)) -> std::io::Result<()> {
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let mut answers = answers();
        answered(answers.projects.entry(self.key()).or_default());
        let file = answers_file();
        let new = file.with_extension(format!("json.{}.new", std::process::id()));
        let written = std::fs::File::create(&new).and_then(|mut f| {
            use std::io::Write as _;
            f.write_all(&serde_json::to_vec_pretty(&answers)?)?;
            f.sync_all()
        });
        written
            .and_then(|()| crate::durable::rename(&new, &file))
            .inspect_err(|_| _ = std::fs::remove_file(&new))
    }
}

#[cfg(test)]
mod tests;
