//! What Codex's commands may read at Supervised: the project, and the system and tools they run
//! with. Anything else asks first, as with Claude Code.
//!
//! Codex's plain read-only sandbox reads the whole disk without a word. A permission profile says
//! what can be read instead (`config.permissions.<id>.filesystem`, chosen with `permissions`), and
//! what it leaves out a command can only read once the user has said yes to running it outside the
//! sandbox. Tried with codex-cli 0.160, 0.170 and 0.180 on a Mac and 0.180 on Linux, with a
//! stand-in model:
//!
//! - It has to list what can be read. A profile that reads everything and denies the home folder
//!   refuses the read after the user's yes too.
//! - `:minimal` alone isn't enough: Codex can't read itself, and starts no command.
//! - A folder above the session's that has an AGENTS.md has to be readable, or the thread doesn't
//!   start: the repository's root is.
//! - A link in the project to a file outside it is refused as that file is.
//! - It can't go with `sandbox` or `sandboxPolicy` in one request, but turns can go from one to the
//!   other: the profile is given to every thread, and each turn says which it runs under.
//!
//! It's for the commands Codex runs in its sandbox. Not on Windows, where that runs as the user and
//! can't keep them from a file.

use crate::SessionConfig;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

/// The profile one session's commands read under at Supervised.
pub(crate) struct Reads {
    /// Its name in Codex's config. New each time, so that nothing in the user's config or the
    /// project's adds to it.
    pub id: String,
    filesystem: Value,
}

impl Reads {
    /// For a session as `config` has it; `None` where Codex can't hold its commands to it.
    pub fn new(config: &SessionConfig, id: &str) -> Option<Reads> {
        if cfg!(windows) {
            return None;
        }
        let home = trek_core::paths::home();
        let codex_home = crate::account_dir("CODEX_HOME")
            .unwrap_or_else(|| trek_core::import::codex::codex_home_for(&home));
        let mut paths: Vec<PathBuf> = SYSTEM.iter().map(PathBuf::from).collect();
        paths.extend(OF_CODEX.iter().map(|p| codex_home.join(p)));
        // Codex installs itself in its default folder, whichever one an account has.
        paths.push(home.join(".codex/packages"));
        paths.push(trek_core::import::codex::codex_home_for(&home).join("packages"));
        paths.extend(programs(&home));
        // Where macOS's own `git`, `clang` and `make` keep which Xcode they belong to. Without it
        // each of them starts Xcode to ask, which takes seconds every time.
        if cfg!(target_os = "macos") {
            paths.push(std::env::temp_dir().join("xcrun_db"));
        }
        paths.extend(
            trek_core::detect::which("codex")
                .iter()
                .flat_map(|p| program_folders(p)),
        );
        paths.extend(of_project(&config.cwd, &home));
        paths.extend(config.read_dirs.iter().cloned());
        Some(Reads {
            id: format!("trek-{id}"),
            filesystem: filesystem(paths, &home),
        })
    }

    /// Put it in a thread's `params`, and choose it.
    pub fn choose(&self, params: &mut Value) {
        params["config"]["permissions"] = json!({ &self.id: { "filesystem": self.filesystem } });
        params["permissions"] = json!(self.id);
        if let Some(p) = params.as_object_mut() {
            p.remove("sandbox");
        }
    }

    /// Whether Codex took it, by its answer to the thread's start. An older one that doesn't know
    /// profiles leaves the thread without.
    pub fn taken(&self, opened: &Value) -> bool {
        opened["activePermissionProfile"]["id"] == self.id.as_str()
    }
}

/// What programs are made of and run with. Not the users' folders, nor `/tmp`, `/var`, `/run`,
/// `/mnt` or `/Volumes`.
#[cfg(target_os = "macos")]
const SYSTEM: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/opt",
    "/etc",
    "/dev",
    "/nix",
    "/System",
    "/Library",
    "/Applications",
    "/private/etc",
    "/private/var/db",
    "/private/var/select",
];

/// The same on Linux. `/dev` and `/proc` aren't here: Codex's sandbox (bubblewrap) makes its own,
/// and the computer's in their place would leave commands without `/dev/null` and show them every
/// other process.
#[cfg(not(target_os = "macos"))]
const SYSTEM: &[&str] = &[
    "/usr",
    "/bin",
    "/sbin",
    "/opt",
    "/etc",
    "/nix",
    "/lib",
    "/lib32",
    "/lib64",
    "/snap",
    "/home/linuxbrew",
    "/run/current-system",
];

/// In Codex's own folder: itself, what it's told and what it can do. Not `auth.json`, its config
/// or its threads.
const OF_CODEX: &[&str] = &[
    "AGENTS.md",
    "AGENTS.override.md",
    "packages",
    "plugins",
    "shell_snapshots",
    "skills",
];

/// Where tools are installed in a home folder. Only what holds programs and libraries: the
/// folders beside them often hold a token (`~/.cargo/credentials.toml`, `~/.npmrc`,
/// `~/.gem/credentials`, `~/.m2/settings.xml`).
const TOOLS: &[&str] = &[
    ".agents/skills",
    ".asdf",
    ".bun/bin",
    ".bun/install",
    ".cargo/bin",
    ".cargo/config.toml",
    ".cargo/env",
    ".cargo/git",
    ".cargo/registry",
    ".config/git/attributes",
    ".config/git/config",
    ".config/git/ignore",
    ".deno/bin",
    ".fnm",
    ".gem/ruby",
    ".gitconfig",
    ".gradle/caches",
    ".gradle/jdks",
    ".gradle/wrapper",
    ".local/bin",
    ".local/lib",
    ".local/pipx",
    ".local/share/claude/versions",
    ".local/share/fnm",
    ".local/share/mise",
    ".local/share/pipx",
    ".local/share/pnpm",
    ".local/share/uv",
    ".m2/repository",
    ".nvm",
    ".pyenv",
    ".rbenv",
    ".rustup",
    ".rvm",
    ".sdkman/candidates",
    ".volta",
    "Library/Python",
    "Library/pnpm",
    "anaconda3",
    "go/bin",
    "go/pkg",
    "miniconda3",
    "miniforge3",
    "sdk",
];

/// Where the programs a command starts are, besides the system's.
fn programs(home: &Path) -> Vec<PathBuf> {
    let mut out = in_home(home, trek_core::detect::login_path());
    // The ones Trek downloaded (ffmpeg, yt-dlp), which are on that PATH too.
    out.push(trek_core::media_tools::dir());
    out
}

/// The tools' folders in `home`, and the folders of programs `path` names there.
fn in_home(home: &Path, path: &str) -> Vec<PathBuf> {
    let programs = std::env::split_paths(path).filter(|d| {
        let name = d.file_name().unwrap_or_default().to_string_lossy();
        d.starts_with(home) && matches!(&*name, "bin" | "sbin" | "shims" | ".bin")
    });
    TOOLS.iter().map(|t| home.join(t)).chain(programs).collect()
}

/// The folders a program at `path` is in: where it's linked from, where it is, and all of the
/// packages it's installed among (npm's, whose program starts another in a package beside it).
fn program_folders(path: &Path) -> Vec<PathBuf> {
    let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let packages = real
        .ancestors()
        .filter(|a| a.file_name().is_some_and(|n| n == "node_modules"))
        .last()
        .map(Path::to_path_buf);
    [
        path.parent().map(Path::to_path_buf),
        real.parent().map(Path::to_path_buf),
        packages,
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What belongs to the project besides the session's folder: the rest of its repository, and for
/// a worktree the main checkout's `.git`, where its history is.
fn of_project(cwd: &Path, home: &Path) -> Vec<PathBuf> {
    let root = trek_core::worktree::checkout_root(cwd);
    let mut out = vec![];
    // A home folder kept in git isn't a project to read all of.
    if !home.starts_with(&root) {
        out.push(root.clone());
    }
    if let Some(git) = main_git(&root) {
        out.push(git);
    }
    out
}

/// The `.git` of the main checkout that `root` is a worktree of. Only where that checkout says so
/// too, of this very folder: the file in `root` is the project's to write, or to link.
fn main_git(root: &Path) -> Option<PathBuf> {
    let git = trek_core::worktree::main_checkout(root)?.join(".git");
    let here = root.canonicalize().ok()?;
    let known = std::fs::read_dir(git.join("worktrees")).ok()?;
    known
        .flatten()
        .any(|w| {
            // (A pipe would be waited for.)
            Some(w.path().join("gitdir"))
                .filter(|file| file.is_file())
                .and_then(|file| std::fs::read_to_string(file).ok())
                .map(|back| w.path().join(back.trim()))
                .and_then(|back| back.parent()?.canonicalize().ok())
                .is_some_and(|back| back == here)
        })
        .then_some(git)
}

/// The profile's filesystem table. A path is listed as it's written and as it is, for a sandbox
/// that goes by either; one that isn't there is left out, and so is one that would open the home
/// folder or all of the disk.
fn filesystem(paths: Vec<PathBuf>, home: &Path) -> Value {
    let real_home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let mut table = Map::new();
    table.insert(":minimal".into(), json!("read"));
    table.insert(":workspace_roots".into(), json!({ ".": "read" }));
    for path in paths {
        let Ok(real) = path.canonicalize() else {
            continue;
        };
        for p in [path, real] {
            let wide = p.parent().is_none() || home.starts_with(&p) || real_home.starts_with(&p);
            if p.is_absolute() && !wide {
                table.insert(p.to_string_lossy().into_owned(), json!("read"));
            }
        }
    }
    Value::Object(table)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("trek-codex-reads-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir.canonicalize().unwrap()
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn the_home_folder_is_read_only_where_tools_are() {
        let home = folder("home");
        for dir in [".cargo/bin", ".cargo/registry", "work/bin", "notes", ".nvm"] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
        }
        write(home.join(".cargo/credentials.toml"), "x");
        let path = std::env::join_paths([home.join("work/bin"), home.join("notes"), home.clone()]);
        let table = filesystem(in_home(&home, path.unwrap().to_str().unwrap()), &home);
        let listed = |p: &str| table.get(home.join(p).to_str().unwrap()).is_some();
        for dir in [".cargo/bin", ".cargo/registry", "work/bin", ".nvm"] {
            assert!(listed(dir), "{dir}: {table}");
        }
        for not in [
            "",
            ".cargo",
            ".cargo/credentials.toml",
            "notes",
            "work",
            ".rustup",
        ] {
            assert!(!listed(not), "{not}: {table}");
        }
        assert_eq!(table[":workspace_roots"], json!({ ".": "read" }));
    }

    #[test]
    fn nothing_opens_the_home_folder_or_the_disk() {
        let home = folder("wide");
        let above = home.parent().unwrap().to_path_buf();
        std::os::unix::fs::symlink(&home, above.join("trek-codex-reads-link")).ok();
        let table = filesystem(
            vec![
                "/".into(),
                home.clone(),
                above.clone(),
                above.join("trek-codex-reads-link"),
            ],
            &home,
        );
        let _ = std::fs::remove_file(above.join("trek-codex-reads-link"));
        let paths: Vec<&String> = table
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| k.starts_with('/'))
            .collect();
        // (The link itself is only its name: the sandbox goes by where it leads.)
        assert!(paths.iter().all(|p| p.ends_with("reads-link")), "{paths:?}");
        // A repository that is the home folder, or above it, isn't one to read all of.
        std::fs::create_dir_all(home.join(".git")).unwrap();
        std::fs::create_dir_all(home.join("a/b")).unwrap();
        assert_eq!(of_project(&home.join("a/b"), &home), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_worktree_reads_the_history_it_shares_when_both_say_so() {
        let dir = folder("worktree");
        let (repo, wt, home) = (dir.join("repo"), dir.join("wt"), dir.join("home"));
        write(repo.join(".git/worktrees/wt/commondir"), "../..\n");
        write(
            repo.join(".git/worktrees/wt/gitdir"),
            &format!("{}\n", wt.join(".git").display()),
        );
        write(
            wt.join(".git"),
            &format!("gitdir: {}\n", repo.join(".git/worktrees/wt").display()),
        );
        std::fs::create_dir_all(wt.join("sub")).unwrap();
        assert_eq!(
            of_project(&wt.join("sub"), &home),
            [wt.clone(), repo.join(".git")]
        );
        // Another worktree's says nothing that can be read: a pipe isn't waited for.
        let odd = repo.join(".git/worktrees/odd");
        std::fs::create_dir_all(&odd).unwrap();
        let made = trek_core::procs::command("mkfifo")
            .arg(odd.join("gitdir"))
            .status();
        assert!(made.unwrap().success());
        let (tx, rx) = std::sync::mpsc::channel();
        let (at, from) = (dir.join("nowhere"), home.clone());
        write(
            at.join(".git"),
            &format!("gitdir: {}\n", repo.join(".git/worktrees/wt").display()),
        );
        std::thread::spawn(move || tx.send(of_project(&at, &from)));
        let found = rx.recv_timeout(std::time::Duration::from_secs(20));
        assert_eq!(found.expect("an answer"), [dir.join("nowhere")]);
        // Another folder that only says it's a worktree of it.
        let other = dir.join("other");
        write(
            other.join(".git"),
            &format!("gitdir: {}\n", repo.join(".git/worktrees/wt").display()),
        );
        assert_eq!(of_project(&other, &home), [other]);
        // One whose `.git` is a link to the worktree's own.
        let linked = dir.join("linked");
        std::fs::create_dir_all(&linked).unwrap();
        std::os::unix::fs::symlink(wt.join(".git"), linked.join(".git")).unwrap();
        assert_eq!(of_project(&linked, &home), [linked]);
        // The worktree by another name is the worktree.
        let alias = dir.join("alias");
        std::os::unix::fs::symlink(&wt, &alias).unwrap();
        assert_eq!(of_project(&alias, &home), [alias, repo.join(".git")]);
    }

    /// Trek's own ffmpeg and yt-dlp run there too.
    #[test]
    fn the_programs_trek_downloaded_can_be_read() {
        let tools = trek_core::media_tools::dir();
        let on_path = std::env::split_paths(trek_core::detect::login_path()).any(|d| d == tools);
        assert!(on_path && programs(&folder("tools")).contains(&tools));
    }

    #[test]
    fn a_program_from_npm_reads_the_packages_beside_it() {
        let dir = folder("npm");
        let program = dir.join("lib/node_modules/@openai/codex/bin/codex.js");
        write(program.clone(), "");
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::os::unix::fs::symlink(&program, dir.join("bin/codex")).unwrap();
        let folders = program_folders(&dir.join("bin/codex"));
        assert!(
            folders.contains(&dir.join("bin")) && folders.contains(&dir.join("lib/node_modules"))
        );
    }

    #[test]
    fn a_thread_takes_the_profile_in_the_sandboxs_place() {
        let reads = Reads {
            id: "trek-1".into(),
            filesystem: json!({ ":minimal": "read" }),
        };
        let mut params = json!({ "sandbox": "read-only", "config": { "mcp_servers": {} } });
        reads.choose(&mut params);
        assert_eq!(
            params,
            json!({ "permissions": "trek-1", "config": {
                "mcp_servers": {},
                "permissions": { "trek-1": { "filesystem": { ":minimal": "read" } } },
            } })
        );
        assert!(reads.taken(&json!({ "activePermissionProfile": { "id": "trek-1" } })));
        assert!(!reads.taken(&json!({ "activePermissionProfile": null })));
    }
}
