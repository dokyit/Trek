//! How many files this process may have open at once (sockets, pipes and files alike).
//!
//! macOS starts an app from the Dock with room for 256, and most Linux desktops with 1,024. Each
//! running agent takes a few pipes, and as it starts a connection to every server it's given: a
//! morning with several agents reached 256, and then nothing could be opened any more, a turn, a
//! log or a phone's connection. The system lets a process raise its own limit up to a ceiling, so
//! Trek does, once, as it starts.
//!
//! What Trek starts (agents, their tools, terminals) inherits it, on purpose:
//!
//! - They run builds, watchers and dev servers, which run out at 256 themselves.
//! - Giving them the old limit back would take a `pre_exec` hook on every command, which makes
//!   the standard library fork this large process instead of `posix_spawn`ing.
//! - [`ENOUGH`] is low enough to be safe to inherit. A program that uses `select` can't use a file
//!   numbered 1,024 or more, but only meets one with that many open, where it would have failed
//!   at the old limit as well; and one that closes every number up to the limit as it starts has
//!   ten thousand to go through, not a billion.
//!
//! Windows has no such limit to raise: a process may hold millions of handles, and what Trek opens
//! there goes by handles, not by the C library's table of 512 (which only `fopen` and `_open` use).

use std::collections::BTreeMap;
use std::path::PathBuf;

/// What Trek asks for: many times what it was seen to use (macOS's own `OPEN_MAX`, too).
pub const ENOUGH: u64 = 10_240;

/// What the limit should become: [`ENOUGH`], or the most the system allows if that's less. `None`
/// when it's as high already, so a higher one the user set stays.
fn raised(now: u64, ceiling: u64, per_process: Option<u64>) -> Option<u64> {
    let most = ENOUGH.min(ceiling).min(per_process.unwrap_or(u64::MAX));
    (most > now).then_some(most)
}

/// Raise this process's limit as far as Trek needs. The limit from now on.
#[cfg(unix)]
pub fn raise() -> std::io::Result<u64> {
    let mut limit = limits()?;
    let Some(to) = raised(limit.rlim_cur, limit.rlim_max, per_process()) else {
        return Ok(limit.rlim_cur);
    };
    limit.rlim_cur = to;
    // SAFETY: `limit` is a whole `rlimit`, read just now, with only its soft limit changed.
    match unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &limit) } {
        0 => Ok(to),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Windows has no limit to raise.
#[cfg(not(unix))]
pub fn raise() -> std::io::Result<u64> {
    Ok(raised(u64::MAX, u64::MAX, None).unwrap_or(u64::MAX))
}

/// How many this process may have open, where there's a limit.
#[cfg(unix)]
fn limit() -> Option<u64> {
    limits().ok().map(|l| l.rlim_cur)
}

/// How many this process may have open, where there's a limit.
#[cfg(not(unix))]
fn limit() -> Option<u64> {
    None
}

#[cfg(unix)]
fn limits() -> std::io::Result<libc::rlimit> {
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a valid place for the answer.
    match unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) } {
        0 => Ok(limit),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// macOS caps each process besides its own ceiling, which is often "unlimited".
#[cfg(target_os = "macos")]
fn per_process() -> Option<u64> {
    let mut most: libc::c_int = 0;
    let mut size = std::mem::size_of_val(&most);
    // SAFETY: the name is a C string, and `most` and `size` describe a place for its `int`.
    let told = unsafe {
        libc::sysctlbyname(
            c"kern.maxfilesperproc".as_ptr(),
            (&raw mut most).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (told == 0).then(|| u64::try_from(most).ok()).flatten()
}

/// Linux's ceiling for a process (`fs.nr_open`) already bounds its hard limit.
#[cfg(all(unix, not(target_os = "macos")))]
fn per_process() -> Option<u64> {
    None
}

/// What this process has open now.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Held {
    /// How many of each kind (`file`, `socket`, `pipe`…).
    pub kinds: BTreeMap<&'static str, usize>,
    /// Where the files among them are, one entry for each time one is open.
    pub files: Vec<PathBuf>,
}

impl Held {
    pub fn total(&self) -> usize {
        self.kinds.values().sum()
    }

    /// For Trek's log: how many of each kind, and the file names open most often (only those open
    /// many times, which nothing is meant to be).
    pub fn line(&self) -> String {
        const MANY: usize = 10;
        let mut said: Vec<String> = (self.kinds.iter())
            .map(|(kind, n)| format!("{kind} {n}"))
            .collect();
        let mut names = BTreeMap::<String, usize>::new();
        for name in self.files.iter().filter_map(|p| p.file_name()) {
            *names
                .entry(name.to_string_lossy().into_owned())
                .or_default() += 1;
        }
        let mut often: Vec<_> = names.into_iter().filter(|(_, n)| *n >= MANY).collect();
        often.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        said.extend((often.iter().take(5)).map(|(name, n)| format!("{name} open {n} times")));
        said.join(", ")
    }
}

/// What this process has open, asked of the system. `None` where it can't be told.
#[cfg(target_os = "macos")]
pub fn held() -> Option<Held> {
    const ONE: usize = std::mem::size_of::<libc::proc_fdinfo>();
    // SAFETY: with no buffer it only says how many bytes the list takes.
    let bytes = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDLISTFDS,
            0,
            std::ptr::null_mut(),
            0,
        )
    };
    // A few more than there are: others are opened meanwhile.
    let room = usize::try_from(bytes).ok().filter(|n| *n > 0)? / ONE + 64;
    let mut list = vec![
        libc::proc_fdinfo {
            proc_fd: 0,
            proc_fdtype: 0
        };
        room
    ];
    // SAFETY: `list` has room for as many bytes as it's said to.
    let bytes = unsafe {
        libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDLISTFDS,
            0,
            list.as_mut_ptr().cast(),
            i32::try_from(room * ONE).ok()?,
        )
    };
    list.truncate(usize::try_from(bytes).ok().filter(|n| *n > 0)? / ONE);
    let mut held = Held::default();
    for one in list {
        // The system's `PROX_FDTYPE_*`.
        let kind = match one.proc_fdtype {
            1 => "file",
            2 => "socket",
            5 => "kqueue",
            6 => "pipe",
            _ => "other",
        };
        *held.kinds.entry(kind).or_default() += 1;
        if kind != "file" {
            continue;
        }
        let mut path = [0u8; libc::PATH_MAX as usize];
        // SAFETY: `F_GETPATH` writes a path of at most `PATH_MAX` bytes. A number closed since
        // the list was made is an error, and one opened again names what it is now.
        if unsafe { libc::fcntl(one.proc_fd, libc::F_GETPATH, path.as_mut_ptr()) } == 0
            && let Ok(path) = std::ffi::CStr::from_bytes_until_nul(&path)
        {
            use std::os::unix::ffi::OsStrExt as _;
            (held.files).push(std::ffi::OsStr::from_bytes(path.to_bytes()).into());
        }
    }
    Some(held)
}

/// What this process has open, asked of the system. `None` where it can't be told.
#[cfg(target_os = "linux")]
pub fn held() -> Option<Held> {
    let mut held = Held::default();
    for one in std::fs::read_dir("/proc/self/fd").ok()?.flatten() {
        let Ok(to) = std::fs::read_link(one.path()) else {
            continue;
        };
        let said = to.to_string_lossy();
        let kind = match () {
            _ if said.starts_with('/') => "file",
            _ if said.starts_with("socket:") => "socket",
            _ if said.starts_with("pipe:") => "pipe",
            _ => "other",
        };
        *held.kinds.entry(kind).or_default() += 1;
        if kind == "file" {
            held.files.push(to);
        }
    }
    Some(held)
}

/// What this process has open, asked of the system. `None` where it can't be told.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn held() -> Option<Held> {
    None
}

/// Says in Trek's log what is open once half of what's allowed is, and again at each further
/// tenth: whatever grows is named there before nothing more can be opened.
#[derive(Debug, Default)]
pub struct Watch {
    /// How many tenths of the limit were open when it was last said.
    said: u64,
}

impl Watch {
    /// How often to look.
    pub const EVERY: std::time::Duration = std::time::Duration::from_secs(60);

    /// Whether `open` of `limit` is worth a line now.
    fn due(&mut self, open: u64, limit: u64) -> bool {
        let tenths = open.saturating_mul(10) / limit.max(1);
        let due = tenths >= 5 && tenths > self.said;
        // Said again when it grows back after it went down.
        self.said = if due { tenths } else { self.said.min(tenths) };
        due
    }

    /// Look once, and say so if it's time to.
    pub fn look(&mut self) {
        let (Some(held), Some(most)) = (held(), limit()) else {
            return;
        };
        let open = held.total();
        if self.due(open as u64, most) {
            tracing::warn!("open files: {open} of {most}: {}", held.line());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What's open is counted by kind, each time a file is open counts, and a closed one goes.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn what_is_open_is_counted_and_named() {
        let dir = std::env::temp_dir().join(format!("trek-held-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("counted.db");
        std::fs::write(&path, "x").unwrap();
        let times = |h: &Held| h.files.iter().filter(|p| p.ends_with("counted.db")).count();
        let open: Vec<_> = (0..12)
            .map(|_| std::fs::File::open(&path).unwrap())
            .collect();
        let now = held().unwrap();
        assert_eq!(times(&now), 12);
        assert!(now.total() >= 12);
        assert!(now.line().contains("counted.db open 12 times"), "{now:?}");
        drop(open);
        assert_eq!(times(&held().unwrap()), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_full_table_is_said_as_it_fills_and_not_every_minute() {
        let mut w = Watch::default();
        assert!(!w.due(100, 10_240));
        assert!(w.due(5_200, 10_240), "half");
        assert!(!w.due(5_300, 10_240), "said already");
        assert!(w.due(9_300, 10_240), "it still grows");
        assert!(!w.due(200, 10_240), "back down");
        assert!(w.due(5_200, 10_240), "and up again");
    }

    #[test]
    fn the_limit_goes_up_as_far_as_the_system_lets_it_and_never_down() {
        const NONE: u64 = u64::MAX;
        assert_eq!(raised(256, NONE, Some(122_880)), Some(ENOUGH), "a Mac");
        assert_eq!(raised(1_024, 524_288, None), Some(ENOUGH), "Linux");
        assert_eq!(raised(256, 4_096, None), Some(4_096), "a low ceiling");
        assert_eq!(raised(256, NONE, Some(2_048)), Some(2_048), "a low cap");
        assert_eq!(raised(65_536, NONE, None), None, "the user's own is higher");
        assert_eq!(raised(4_096, 4_096, None), None, "at the ceiling");
    }

    /// For real, in a process of its own (the limit is the whole process's), started with room
    /// for 256 as the Dock starts an app: it ends with more, and so does what it starts.
    #[cfg(unix)]
    #[test]
    fn a_process_started_with_256_gets_more_and_passes_it_on() {
        const INSIDE: &str = "TREK_TEST_RAISE_OPEN_FILES";
        if std::env::var_os(INSIDE).is_some() {
            assert_eq!(limits().unwrap().rlim_cur, 256);
            let now = raise().unwrap();
            assert_eq!(limits().unwrap().rlim_cur, now);
            let child = crate::procs::command("/bin/sh")
                .args(["-c", "ulimit -n"])
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8_lossy(&child.stdout).trim(),
                now.to_string()
            );
            println!("raised to {now}");
            return;
        }
        let ceiling = limits().unwrap().rlim_max;
        let name = "open_files::tests::a_process_started_with_256_gets_more_and_passes_it_on";
        let out = crate::procs::command("/bin/sh")
            .args([
                "-c",
                "ulimit -S -n 256 && exec \"$0\" --exact --nocapture \"$1\"",
            ])
            .arg(std::env::current_exe().unwrap())
            .arg(name)
            .env(INSIDE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{said}");
        let want = raised(256, ceiling, per_process()).unwrap_or(256);
        assert!(said.contains(&format!("raised to {want}")), "{said}");
    }
}
