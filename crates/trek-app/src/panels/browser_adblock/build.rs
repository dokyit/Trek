//! Where Trek's own blocker is built: in a process of its own, never in the app.
//!
//! Reading uBlock Origin's lists into WebKit's rules and the engine takes hundreds of
//! megabytes for a few seconds. Built in the app, the allocator kept most of that afterwards, a
//! few hundred megabytes more with each build, though nothing used it (macOS: `Malloc Large
//! (empty)` in `vmmap`; `malloc_zone_pressure_relief` gave none of it back). So the app starts
//! this executable again as a helper ([`run_if_builder`], as the crash reporter is started), which
//! writes what it made to files and exits: its memory goes with it. The app maps the files.
//!
//! What was made is kept in `adblock/built`, found again by what it was made from ([`Keys`]), so a
//! look at the lists that finds them unchanged, and Trek's next start, build nothing.
//!
//! On Windows the engine answers WebView2's requests itself, so WebKit's rules aren't made
//! ([`WEBKIT`]).

use super::{engine, lists};
use memmap2::Mmap;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Whether the network filters are made into WebKit's rules here.
pub const WEBKIT: bool = !cfg!(windows);

/// Set in the helper process.
const BUILDER_ENV: &str = "TREK_ADBLOCK_BUILDER";

/// Goes up when what a build writes changes without the app's version doing so.
const FORMAT: u32 = 1;

/// A helper that takes longer is stopped. A build takes seconds.
const LONGEST: Duration = Duration::from_secs(300);

/// This executable, once it's known to be Trek and so to answer as the helper (a test's isn't),
/// and which file it was then.
static HELPER: OnceLock<(PathBuf, FileId)> = OnceLock::new();

/// A file's device, inode, size and time of change (on Windows the time it was made in place of
/// the first two): another file in its place has others.
type FileId = (u64, u64, u64, i64);

#[cfg(windows)]
fn file_id(path: &Path) -> Option<FileId> {
    use std::os::windows::fs::MetadataExt as _;
    let m = std::fs::metadata(path).ok()?;
    let changed = i64::try_from(m.last_write_time()).ok()?;
    Some((0, m.creation_time(), m.file_size(), changed))
}

#[cfg(not(windows))]
fn file_id(path: &Path) -> Option<FileId> {
    use std::os::unix::fs::MetadataExt as _;
    let m = std::fs::metadata(path).ok()?;
    Some((m.dev(), m.ino(), m.size(), m.mtime()))
}

/// The helper to build with, if there's one: not once another Trek has been put in this one's
/// place, which may be one that would open its window instead.
pub fn helper() -> Option<PathBuf> {
    let (path, was) = HELPER.get()?;
    (file_id(path)? == *was).then(|| path.clone())
}

/// What a build is found again by: hashes of the lists as fetched, the user's own filters and
/// Trek's version. WebKit's rules are made from network filters alone, so an element the user
/// picked to hide changes only `engine`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub rules: u64,
    pub engine: u64,
}

struct Hash(u64);

impl Hash {
    fn eat(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// The keys for the lists in `base` and the user's `user` lines; `None` when no list has been
/// fetched. The lists are read a piece at a time: they're some 46 MB.
pub fn keys(base: &Path, user: &str) -> Option<Keys> {
    let mut hash = Hash(0xcbf2_9ce4_8422_2325);
    let mut any = false;
    let mut piece = vec![0; 64 * 1024];
    for list in lists::DEFAULTS {
        let Ok(mut file) = File::open(lists::path(base, list)) else {
            continue;
        };
        any = true;
        hash.eat(list.id.as_bytes());
        hash.eat(&[0]);
        loop {
            match file.read(&mut piece) {
                Ok(0) => break,
                Ok(n) => hash.eat(&piece[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => return None,
            }
        }
    }
    if !any {
        return None;
    }
    // A newer Trek may make other rules from the same lists.
    hash.eat(env!("CARGO_PKG_VERSION").as_bytes());
    hash.eat(&FORMAT.to_le_bytes());
    for line in user.lines().filter(|l| engine::is_network_line(l)) {
        hash.eat(line.as_bytes());
        hash.eat(b"\n");
    }
    let rules = hash.0;
    hash.eat(&[0]);
    hash.eat(user.as_bytes());
    Some(Keys {
        rules,
        engine: hash.0,
    })
}

fn dir(base: &Path) -> PathBuf {
    base.join("built")
}

fn stats_path(base: &Path, keys: Keys) -> PathBuf {
    dir(base).join(format!("rules-{:016x}.json", keys.rules))
}

/// WebKit's rules, list `i` of them: there from the build until WebKit has compiled them.
pub fn rules_path(base: &Path, keys: Keys, i: usize) -> PathBuf {
    dir(base).join(format!("rules-{:016x}-{i}.json", keys.rules))
}

fn engine_path(base: &Path, keys: Keys) -> PathBuf {
    dir(base).join(format!("engine-{:016x}.dat", keys.engine))
}

fn read_stats(base: &Path, keys: Keys) -> Option<engine::Stats> {
    serde_json::from_slice(&std::fs::read(stats_path(base, keys)).ok()?).ok()
}

/// What the helper is asked for (JSON, on its standard input).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    base: PathBuf,
    user: String,
    keys: Keys,
    rules: bool,
    engine: bool,
}

impl Job {
    /// Whether everything asked for is there.
    fn is_done(&self) -> bool {
        let rules = |stats: engine::Stats| rules_there(&self.base, self.keys, stats.webkit_lists);
        (!self.rules || read_stats(&self.base, self.keys).is_some_and(rules))
            && (!self.engine || engine_path(&self.base, self.keys).is_file())
    }
}

/// Whether all `lists` of the rules for `keys` are still on disk.
pub fn rules_there(base: &Path, keys: Keys, lists: usize) -> bool {
    (0..lists).all(|i| rules_path(base, keys, i).is_file())
}

/// Written beside its place and moved there, so a file is whole or not there, and one that's
/// mapped never changes.
fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    // Each its own: two builds in one process may write the same file.
    static WRITTEN: AtomicUsize = AtomicUsize::new(0);
    let n = WRITTEN.fetch_add(1, Ordering::Relaxed);
    let partial = path.with_extension(format!("{}-{n}.partial", std::process::id()));
    std::fs::write(&partial, bytes)
        .and_then(|()| std::fs::rename(&partial, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&partial);
            format!("{}: {e}", path.display())
        })
}

/// Do `job` in this process: the helper's work, and the app's own only when no helper runs.
pub fn make(job: &Job) -> Result<(), String> {
    // The lists changed meanwhile, or the helper is another version of Trek (just updated).
    if keys(&job.base, &job.user) != Some(job.keys) {
        return Err("the lists aren't the ones asked for".into());
    }
    std::fs::create_dir_all(dir(&job.base)).map_err(|e| e.to_string())?;
    let sources = engine::sources(&job.base);
    if job.rules {
        let (rules, stats) = if WEBKIT {
            engine::content_rules(&sources, &job.user)
        } else {
            (vec![], engine::counted(&sources))
        };
        for (i, json) in rules.iter().enumerate() {
            write(&rules_path(&job.base, job.keys, i), json.as_bytes())?;
        }
        // Last: with it there, the rules were all written.
        let stats_json = serde_json::to_vec(&stats).map_err(|e| e.to_string())?;
        write(&stats_path(&job.base, job.keys), &stats_json)?;
    }
    if job.engine {
        let engine = engine::engine(&sources, &job.user, vec![]).serialize();
        write(&engine_path(&job.base, job.keys), &engine)?;
    }
    Ok(())
}

/// In the helper process: do the job and exit. Early in `main`, before anything of the app's
/// starts. In the app: remember that this executable is one that can be the helper.
pub fn run_if_builder() {
    if std::env::var_os(BUILDER_ENV).is_none() {
        if let Ok(exe) = std::env::current_exe()
            && let Some(id) = file_id(&exe)
        {
            let _ = HELPER.set((exe, id));
        }
        return;
    }
    let mut job = String::new();
    let done = std::io::stdin()
        .read_to_string(&mut job)
        .map_err(|e| e.to_string())
        .and_then(|_| serde_json::from_str::<Job>(&job).map_err(|e| e.to_string()))
        .and_then(|job| make(&job));
    std::process::exit(match done {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "{e}");
            1
        }
    });
}

/// Have `helper` do `job`. Dropped, it's stopped.
async fn ask(helper: &Path, job: &Job) -> Result<(), String> {
    use tokio::io::AsyncWriteExt as _;
    let mut command = trek_core::procs::async_command(helper);
    #[cfg(not(windows))]
    command.arg0("Trek Ad Blocker");
    command
        .env(BUILDER_ENV, "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    let work = async {
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        let json = serde_json::to_vec(job).map_err(|e| e.to_string())?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(&json).await.map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().await.map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(());
        }
        let said = String::from_utf8_lossy(&out.stderr);
        Err(format!("{}: {}", out.status, said.trim()))
    };
    tokio::time::timeout(LONGEST, work)
        .await
        .unwrap_or_else(|_| Err("it took too long".into()))
}

/// What there is for `keys`, made first where it's missing (`rules_again`: WebKit's rules even if
/// they were made before, for a WebKit that no longer has them compiled). On Trek's runtime.
pub async fn prepare(
    base: &Path,
    user: &str,
    keys: Keys,
    rules_again: bool,
    helper: Option<PathBuf>,
) -> Result<engine::Stats, String> {
    let job = Job {
        base: base.to_path_buf(),
        user: user.to_string(),
        keys,
        rules: rules_again || read_stats(base, keys).is_none(),
        engine: !engine_path(base, keys).is_file(),
    };
    if job.rules || job.engine {
        let asked = match &helper {
            Some(helper) => ask(helper, &job).await,
            None => Err("there's no helper".into()),
        }
        .and_then(|()| match job.is_done() {
            true => Ok(()),
            false => Err("the helper made nothing".into()),
        });
        if let Err(e) = asked {
            tracing::warn!("adblock: built in Trek itself: {e}");
            let here = job.clone();
            tokio::task::spawn_blocking(move || make(&here))
                .await
                .map_err(|e| e.to_string())??;
        }
    }
    let mut stats = read_stats(base, keys).ok_or("the build left nothing")?;
    if !job.rules {
        // Made before: that took nothing now.
        stats.took = Duration::ZERO;
    }
    Ok(stats)
}

/// A file as it is on disk, without a copy of it in memory.
pub fn map(path: &Path) -> std::io::Result<Mmap> {
    let file = File::open(path)?;
    // SAFETY: Trek's own file, only ever replaced as a whole or removed (`write`, `tidy`), which
    // leaves what's mapped as it was.
    unsafe { Mmap::map(&file) }
}

/// The page engine made for `keys`, without uBlock Origin's resources (`use_resources`). One that
/// can't be read is removed, to be made again.
pub fn open(base: &Path, keys: Keys) -> Result<adblock::Engine, String> {
    let path = engine_path(base, keys);
    let mut engine = adblock::Engine::default();
    let read = map(&path)
        .map_err(|e| e.to_string())
        .and_then(|data| engine.deserialize(&data).map_err(|e| format!("{e:?}")));
    if let Err(e) = read {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(engine)
}

/// Once WebKit has compiled the lists for `keys`, or refused them: drop their rules, and what
/// older builds left.
pub fn tidy(base: &Path, keys: Keys) {
    let keep = [stats_path(base, keys), engine_path(base, keys)];
    for file in std::fs::read_dir(dir(base)).into_iter().flatten().flatten() {
        if !keep.contains(&file.path()) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("trek-build-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(lists::path(&base, &lists::DEFAULTS[0]).parent().unwrap()).unwrap();
        base
    }

    fn list(base: &Path, text: &str) {
        std::fs::write(lists::path(base, &lists::DEFAULTS[0]), text).unwrap();
    }

    #[test]
    fn keys_follow_the_lists_and_the_user_s_filters() {
        let base = scratch("keys");
        assert_eq!(keys(&base, ""), None);
        list(&base, "||ads.example^\n");
        let first = keys(&base, "").unwrap();
        assert_eq!(keys(&base, ""), Some(first));
        // An element the user picked changes no WebKit rule: the compiled lists are kept.
        let picked = keys(&base, "shop.test##.promo").unwrap();
        assert_eq!(picked.rules, first.rules);
        assert_ne!(picked.engine, first.engine);
        assert_ne!(keys(&base, "||tracker.test^").unwrap().rules, first.rules);
        list(&base, "||ads.example^\n||more.example^\n");
        let changed = keys(&base, "").unwrap();
        assert!(changed.rules != first.rules && changed.engine != first.engine);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_helper_that_makes_nothing_is_made_up_for() {
        let base = scratch("nothing");
        list(&base, "||ads.example^\n");
        let keys = keys(&base, "").unwrap();
        let prepared = |rules_again: bool, helper: Option<&str>| {
            trek_core::runtime()
                .block_on(prepare(
                    &base,
                    "",
                    keys,
                    rules_again,
                    helper.map(PathBuf::from),
                ))
                .unwrap()
        };
        // A program that answers with nothing done.
        let nothing = if cfg!(windows) {
            r"C:\Windows\System32\whoami.exe"
        } else {
            "/usr/bin/true"
        };
        let made = prepared(false, Some(nothing));
        assert_eq!(made.webkit_lists, usize::from(WEBKIT));
        assert_eq!((made.lists, made.network), (1, 1));
        assert_eq!(rules_there(&base, keys, 1), WEBKIT);
        assert!(open(&base, keys).is_ok());
        // Compiled and tidied, then no longer in WebKit's store: the rules can be had again.
        tidy(&base, keys);
        assert_eq!(prepared(false, None).took, Duration::ZERO);
        assert!(!rules_there(&base, keys, 1));
        prepared(true, None);
        assert_eq!(rules_there(&base, keys, 1), WEBKIT);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_build_read_back_is_the_engine_that_was_made() {
        let base = scratch("same");
        list(
            &base,
            "||ads.example^\nnews.test##.ad-box\nnews.test##div:has-text(Sponsored)\n##.generic-ad\nnews.test#@#.generic-ad\n",
        );
        let mine = "shop.test##.promo";
        let keys = keys(&base, mine).unwrap();
        let job = Job {
            base: base.clone(),
            user: mine.into(),
            keys,
            rules: true,
            engine: true,
        };
        make(&job).unwrap();
        let read = open(&base, keys).unwrap();
        let made = engine::engine(&engine::sources(&base), mine, vec![]);
        for url in [
            "https://news.test/a",
            "https://shop.test/",
            "https://x.test/",
        ] {
            assert_eq!(engine::page(&read, url), engine::page(&made, url), "{url}");
        }
        assert_eq!(
            engine::generic(&read, &["generic-ad".into()], &[], &[]),
            vec![".generic-ad".to_string()]
        );
        let stats = read_stats(&base, keys).unwrap();
        assert_eq!((stats.lists, stats.webkit_lists), (1, usize::from(WEBKIT)));
        // Compiled: the rules go, what the next start needs stays.
        let rules = rules_path(&base, keys, 0);
        if WEBKIT {
            assert!(std::fs::read_to_string(&rules).unwrap().contains("ads"));
        }
        tidy(&base, keys);
        assert!(!rules.exists());
        assert!(read_stats(&base, keys).is_some() && open(&base, keys).is_ok());
        // Cut short on disk: refused, and out of the way of the next build.
        let path = engine_path(&base, keys);
        let whole = std::fs::read(&path).unwrap();
        std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
        assert!(open(&base, keys).is_err() && !path.exists());
        // Asked for lists that have changed since: nothing is written under their key.
        list(&base, "||other.example^\n");
        assert!(make(&job).is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}
