//! Where Trek's log goes: stderr (a terminal launch), and a file a day in `~/Library/Logs/Trek`
//! (kept a week), so a Finder launch leaves breadcrumbs too. A panic is logged with where it
//! happened and a backtrace, and leaves a note the next launch shows and a report it can send
//! (`CrashReport`, with the user's yes). A main thread that stops making progress is logged too,
//! with its stacks on a Mac (`freeze`).

pub mod freeze;

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use tracing_subscriber::layer::SubscriberExt as _;

/// How many days of log files are kept.
const KEEP_DAYS: i64 = 7;

/// The log folder: `~/Library/Logs/Trek` (`%LOCALAPPDATA%\Trek\logs` on Windows), or `logs` in
/// the data folder `TREK_DATA_DIR` moved or a test isolated (which never reads the user's).
pub fn log_dir() -> PathBuf {
    if trek_core::paths::isolated() {
        return trek_core::paths::data_dir().join("logs");
    }
    match std::env::var_os("TREK_DATA_DIR").filter(|d| !d.is_empty()) {
        Some(dir) => PathBuf::from(dir).join("logs"),
        #[cfg(windows)]
        None => std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| trek_core::paths::home().join("AppData/Local"))
            .join("Trek/logs"),
        #[cfg(not(windows))]
        None => trek_core::paths::home().join("Library/Logs/Trek"),
    }
}

/// Log to stderr and the day's file, and log panics. Once, first thing in `main`.
pub fn init() {
    let filter = || {
        tracing_subscriber::EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| "warn,trek=info".into())
    };
    let file = DailyFile::open(log_dir());
    let file_layer = file.map(|f| {
        let f: &'static DailyFile = Box::leak(Box::new(f));
        let _ = FILE.set(f);
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(move || f.writer())
    });
    let subscriber = tracing_subscriber::registry()
        .with(filter())
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .with(file_layer)
        .with(ToSentry::default());
    // Not `init()`: that hands `log` records to tracing as they are, and GPUI's carry no target.
    if tracing::subscriber::set_global_default(subscriber).is_ok()
        && log::set_boxed_logger(Box::new(LogBridge::default())).is_ok()
    {
        log::set_max_level(tracing_log::AsLog::as_log(
            &tracing::level_filters::LevelFilter::current(),
        ));
    }
    install_panic_hook();
}

/// Warnings and errors go to Sentry too (`send_to_sentry`).
static TO_SENTRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The most `tracing` errors one run sends to Sentry as events; past it, and after a place's first,
/// they're breadcrumbs.
const MAX_SENTRY_ERRORS: usize = 20;

thread_local! {
    /// The panic hook is logging its panic, which Sentry's own hook has reported already.
    static IN_PANIC_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Hand `tracing` warnings (as breadcrumbs) and errors (as events) to Sentry, or stop: only while
/// the user's yes holds (trek-telemetry's `crashes`, which scrubs them before they leave).
pub fn send_to_sentry(on: bool) {
    TO_SENTRY.store(on, std::sync::atomic::Ordering::SeqCst);
}

/// The layer that does it: an error's first time from its place is an event, each run's first
/// `MAX_SENTRY_ERRORS` of them; the rest, and warnings, are breadcrumbs for the next event. Off,
/// it does nothing at all with an event.
#[derive(Default)]
struct ToSentry {
    errors: sentry_tracing::ErrorLayer,
    breadcrumbs: sentry_tracing::BreadcrumbLayer,
    told: Mutex<Vec<tracing::callsite::Identifier>>,
}

impl ToSentry {
    /// Whether this error is one to send as an event (its place's first, under the cap).
    fn first(&self, metadata: &tracing::Metadata<'_>) -> bool {
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        let place = metadata.callsite();
        if told.len() >= MAX_SENTRY_ERRORS || told.contains(&place) {
            return false;
        }
        told.push(place);
        true
    }
}

impl<S> tracing_subscriber::Layer<S> for ToSentry
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    fn on_event(&self, event: &tracing::Event<'_>, ctx: tracing_subscriber::layer::Context<'_, S>) {
        if !TO_SENTRY.load(std::sync::atomic::Ordering::Relaxed) || IN_PANIC_HOOK.get() {
            return;
        }
        let metadata = event.metadata();
        match *metadata.level() {
            tracing::Level::ERROR if self.first(metadata) => self.errors.on_event(event, ctx),
            tracing::Level::ERROR | tracing::Level::WARN => self.breadcrumbs.on_event(event, ctx),
            _ => {}
        }
    }
}

/// GPUI's (and other crates') `log` records, handed to tracing. What GPUI logs with `log_err`
/// names its target from a path under `crates/`, which a crate from the registry hasn't got: its
/// lines came out as `ERROR : RefCell already borrowed`, saying neither what nor where. Such a
/// record gets its target from its file (`gpui_pre::window`) and the file and line it was logged
/// at, which for `log_err` is the call that failed (a window's resize callback, a frame).
#[derive(Default)]
struct LogBridge(tracing_log::LogTracer);

impl log::Log for LogBridge {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        self.0.enabled(metadata)
    }

    fn log(&self, record: &log::Record<'_>) {
        if !record.target().is_empty() {
            return self.0.log(record);
        }
        let Some((target, file)) = record.file().and_then(source_of) else {
            return self.0.log(record);
        };
        let line = record.line().unwrap_or(0);
        self.0.log(
            &log::Record::builder()
                .level(record.level())
                .target(&target)
                .module_path(Some(&target))
                .file(Some(&file))
                .line(record.line())
                .args(format_args!("{} (at {file}:{line})", record.args()))
                .build(),
        );
    }

    fn flush(&self) {}
}

/// What came of an update that may not have run, `None` if it didn't. A window that has closed
/// meanwhile is nothing to tell; an update GPUI refused because the app was being updated already
/// ("RefCell already borrowed": it was asked for from inside another, as a Win32 call that has
/// Windows call back at once does) was lost, and is logged once per place, with where.
#[track_caller]
pub fn ran<T>(result: anyhow::Result<T>) -> Option<T> {
    let error = match result {
        Ok(value) => return Some(value),
        Err(e) => e,
    };
    if error.chain().any(|e| e.is::<std::cell::BorrowMutError>()) {
        let at = std::panic::Location::caller();
        static TOLD: Mutex<Vec<(&str, u32)>> = Mutex::new(Vec::new());
        let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        if !told.contains(&(at.file(), at.line())) {
            told.push((at.file(), at.line()));
            tracing::warn!(
                "an update at {}:{} didn't run: the app was being updated already ({error})",
                at.file(),
                at.line()
            );
        }
    }
    None
}

/// A source file's module and its path from its crate's folder: `…\registry\src\index…\gpui-pre-0.3.7\src\app\async_context.rs`
/// is `gpui_pre::app::async_context`, in `gpui-pre-0.3.7/src/app/async_context.rs`. Either
/// separator, as a path built on one system is read on the other; `None` for a path with no `src`.
fn source_of(path: &str) -> Option<(String, String)> {
    let parts: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let src = parts
        .iter()
        .rposition(|p| *p == "src")
        .filter(|&i| i > 0 && i + 1 < parts.len())?;
    let folder = parts[src - 1];
    // The folder is the package and its version (`gpui-pre-0.3.7`), or the package alone.
    let package = folder
        .match_indices('-')
        .find(|(i, _)| folder[i + 1..].starts_with(|c: char| c.is_ascii_digit()))
        .map_or(folder, |(i, _)| &folder[..i]);
    let mut module = vec![package.replace('-', "_")];
    for (n, part) in parts[src + 1..].iter().enumerate() {
        let part = part.strip_suffix(".rs").unwrap_or(part);
        let last = n + 2 == parts.len() - src;
        if !(last && matches!(part, "lib" | "main" | "mod")) {
            module.push(part.to_string());
        }
    }
    Some((module.join("::"), parts[src - 1..].join("/")))
}

fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "an unknown place".into());
        let message = trek_caught::message(info);
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let backtrace = backtrace_text(&std::backtrace::Backtrace::force_capture());
        IN_PANIC_HOOK.set(true);
        tracing::error!("panic on thread '{thread}' at {location}: {message}\n{backtrace}");
        IN_PANIC_HOOK.set(false);
        let data_dir = trek_core::paths::data_dir();
        if let Some(what) = crash_note(&location, &message) {
            write_crash_note(&data_dir, &what);
        }
        write_crash_report(
            &data_dir,
            CrashReport {
                at: chrono::Utc::now().timestamp(),
                version: trek_core::VERSION.to_string(),
                thread,
                location,
                message,
                backtrace,
            },
        );
        default(info);
    }));
    trek_caught::quiet_repeats();
}

/// What the crash note says of this panic: nothing if Trek catches it on purpose and goes on. If
/// that one couldn't be unwound after all, Trek is ending, and the note says what went wrong.
fn crash_note(location: &str, message: &str) -> Option<String> {
    if trek_caught::follows_a_panic(message) {
        return trek_caught::take_last();
    }
    (!trek_caught::on_purpose()).then(|| format!("{location}: {message}"))
}

/// A backtrace as the log and the crash report keep it. A release build is stripped, so its
/// frames have no names: then each keeps its address (the short form leaves them out), under the
/// line saying which binary they are in and where it was loaded, and `agent-cli symbolicate`
/// names them from the symbols the release saved (docs/RELEASING.md, "Symbols").
fn backtrace_text(backtrace: &std::backtrace::Backtrace) -> String {
    let short = backtrace.to_string();
    // A stripped Mac binary keeps one symbol, so its frames come out as that, not as unknown.
    if short.contains("<unknown>") || short.contains("__mh_execute_header") {
        format!("{}\n{backtrace:#}", binary_image())
    } else {
        short
    }
}

/// The running Trek as symbols are found for it: its version and architecture and, on a Mac, the
/// executable's name, UUID and load address, as in `Trek 0.4.64 (aarch64), trek
/// <2F2D0CB7-2A2F-397E-A644-A954494E8264> at 0x104710000`. The UUID is the one its saved dSYM
/// carries; the load address turns the addresses in a backtrace into offsets in the binary.
pub fn binary_image() -> String {
    let arch = std::env::consts::ARCH;
    match executable_image() {
        Some((name, uuid, base)) => {
            format!(
                "Trek {} ({arch}), {name} <{uuid}> at {base:#x}",
                trek_core::VERSION
            )
        }
        None => format!("Trek {} ({arch})", trek_core::VERSION),
    }
}

/// The main executable's file name, LC_UUID and load address, from dyld's image 0.
#[cfg(target_os = "macos")]
fn executable_image() -> Option<(String, String, usize)> {
    const MH_MAGIC_64: u32 = 0xfeed_facf;
    const LC_UUID: u32 = 0x1b;
    // dyld's own, in libSystem (libc's bindings are deprecated in favour of the mach2 crate).
    unsafe extern "C" {
        fn _dyld_get_image_header(image_index: u32) -> *const std::ffi::c_void;
        fn _dyld_get_image_name(image_index: u32) -> *const std::ffi::c_char;
    }
    // SAFETY: image 0 is the main executable, mapped for the life of the process; its header and
    // load commands are read within the `sizeofcmds` the header gives.
    unsafe {
        let header = _dyld_get_image_header(0).cast::<u8>();
        if header.is_null() || header.cast::<u32>().read_unaligned() != MH_MAGIC_64 {
            return None;
        }
        let ncmds = header.add(16).cast::<u32>().read_unaligned();
        let sizeofcmds = header.add(20).cast::<u32>().read_unaligned() as usize;
        let commands = header.add(32);
        let mut at = 0usize;
        let mut uuid = None;
        for _ in 0..ncmds {
            if at + 8 > sizeofcmds {
                break;
            }
            let cmd = commands.add(at).cast::<u32>().read_unaligned();
            let size = commands.add(at + 4).cast::<u32>().read_unaligned() as usize;
            if cmd == LC_UUID && size >= 24 && at + 24 <= sizeofcmds {
                let b = std::slice::from_raw_parts(commands.add(at + 8), 16);
                uuid = Some(format!(
                    "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
                    b[0],
                    b[1],
                    b[2],
                    b[3],
                    b[4],
                    b[5],
                    b[6],
                    b[7],
                    b[8],
                    b[9],
                    b[10],
                    b[11],
                    b[12],
                    b[13],
                    b[14],
                    b[15]
                ));
                break;
            }
            if size < 8 {
                break;
            }
            at += size;
        }
        let name = _dyld_get_image_name(0);
        let name = if name.is_null() {
            "trek".to_string()
        } else {
            let path = std::ffi::CStr::from_ptr(name).to_string_lossy();
            path.rsplit('/').next().unwrap_or("trek").to_string()
        };
        Some((name, uuid?, header as usize))
    }
}

/// Windows: the executable's name, its PDB's GUID and age (what the release's PDB is found by)
/// and where it's loaded.
#[cfg(windows)]
fn executable_image() -> Option<(String, String, usize)> {
    freeze::windows::executable_image()
}

/// Linux: the executable's name, its GNU build ID (what the release's `.debug` files are found by)
/// and where it's loaded.
#[cfg(target_os = "linux")]
fn executable_image() -> Option<(String, String, usize)> {
    freeze::linux::executable_image()
}

/// Elsewhere the version and architecture alone (docs/RELEASING.md, "Symbols").
#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn executable_image() -> Option<(String, String, usize)> {
    None
}

/// What a panic leaves for the next launch to report, if the user said yes to crash reports
/// (`trek-telemetry`). Paths, URLs, emails and secrets are scrubbed before it is written,
/// then scrubbed again before it is sent.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CrashReport {
    /// When, in seconds since 1970 (UTC).
    pub at: i64,
    /// The Trek that crashed: the next launch may be a newer one.
    pub version: String,
    pub thread: String,
    pub location: String,
    pub message: String,
    pub backtrace: String,
}

/// How many crash reports wait for the next launch at most: the newest are kept.
const KEEP_CRASH_REPORTS: usize = 5;

fn crash_reports_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("crash-reports")
}

/// What a panic's words go through before they're kept (the report, the note): paths, web
/// addresses, emails, keys by their shape, and the secrets agents were given. Those are read
/// without waiting (not `known()`): this may be the thread changing the list.
fn crash_scrubber(data_dir: &Path) -> trek_core::scrub::Scrubber {
    trek_core::scrub::Scrubber::new(
        Some(trek_core::paths::home().display().to_string()),
        vec![
            (data_dir.display().to_string(), "[Trek data]"),
            (log_dir().display().to_string(), "[Trek logs]"),
        ],
        &[],
        vec![],
        trek_core::scrub::redact_secrets,
    )
    .with_live_secrets()
}

fn write_crash_report(data_dir: &Path, mut report: CrashReport) {
    let scrubber = crash_scrubber(data_dir);
    report.message = trek_core::scrub::without_quoted_text(&report.message);
    for text in [
        &mut report.message,
        &mut report.backtrace,
        &mut report.location,
        &mut report.thread,
        &mut report.version,
    ] {
        *text = scrubber.scrub(text);
    }
    let dir = crash_reports_dir(data_dir);
    let Ok(json) = serde_json::to_string_pretty(&report) else {
        return;
    };
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    // Two panics in one second (two threads) each keep their own.
    let mut n = 0;
    let path = loop {
        let path = dir.join(format!("panic-{}-{n}.json", report.at));
        if !path.exists() || n > 8 {
            break path;
        }
        n += 1;
    };
    let _ = std::fs::write(path, json);
    let mut files = crash_report_files(data_dir);
    while files.len() > KEEP_CRASH_REPORTS {
        let _ = std::fs::remove_file(files.remove(0));
    }
}

/// The report files, oldest first.
fn crash_report_files(data_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(crash_reports_dir(data_dir)) else {
        return vec![];
    };
    let mut files: Vec<(i64, usize, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let (at, n) = name
                .strip_prefix("panic-")?
                .strip_suffix(".json")?
                .split_once('-')?;
            Some((at.parse().ok()?, n.parse().ok()?, e.path()))
        })
        .collect();
    files.sort();
    files.into_iter().map(|(_, _, p)| p).collect()
}

/// The crash reports waiting, oldest first. A file that can't be read is left out.
pub fn crash_reports(data_dir: &Path) -> Vec<CrashReport> {
    crash_report_files(data_dir)
        .iter()
        .filter_map(|p| serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok())
        .collect()
}

/// The crash reports waiting, which are gone after: sent, or not wanted.
pub fn take_crash_reports(data_dir: &Path) -> Vec<CrashReport> {
    let reports = crash_reports(data_dir);
    for path in crash_report_files(data_dir) {
        let _ = std::fs::remove_file(path);
    }
    reports
}

/// The note a panic leaves for the next launch.
fn crash_note_path(data_dir: &Path) -> PathBuf {
    data_dir.join("last-crash.txt")
}

/// `what` is scrubbed as the crash report beside it is: a panic's message can quote a path, an
/// address or a key, and the note stays on disk until the next launch.
fn write_crash_note(data_dir: &Path, what: &str) {
    let what = crash_scrubber(data_dir)
        .scrub(&trek_core::scrub::without_quoted_text(what))
        .replace(['\n', '\r'], " ");
    let note = format!(
        "{}\n{what}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M")
    );
    let _ = std::fs::write(crash_note_path(data_dir), note);
}

/// What the last run's panic left, as a toast, once: the note is gone after.
pub fn take_crash_note(data_dir: &Path) -> Option<String> {
    let path = crash_note_path(data_dir);
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let mut lines = text.lines();
    let when = lines.next().unwrap_or_default().trim().to_string();
    let what: String = lines
        .next()
        .unwrap_or_default()
        .trim()
        .chars()
        .take(200)
        .collect();
    Some(format!(
        "Trek ran into an internal error on {when} ({what}). The log in {} has the details, if you'd like to report it.",
        trek_core::paths::tildify(&log_dir())
    ))
}

/// The log files are closed for good (`stop_files`).
static STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stop writing log files, for the rest of this process: "Delete all Trek data" is deleting them,
/// and the log mustn't make them again on the way out. The log still goes to stderr.
pub fn stop_files() {
    STOPPED.store(true, std::sync::atomic::Ordering::SeqCst);
    if let Some(file) = FILE.get() {
        *file.current.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// The day's file the log writes to, once `init` opened its folder.
static FILE: std::sync::OnceLock<&'static DailyFile> = std::sync::OnceLock::new();

/// `trek-<date>.log` in a folder, a new file each day, older ones pruned.
struct DailyFile {
    dir: PathBuf,
    current: Mutex<Option<(String, std::fs::File)>>,
}

impl DailyFile {
    fn open(dir: PathBuf) -> Option<DailyFile> {
        std::fs::create_dir_all(&dir).ok()?;
        prune(&dir, chrono::Local::now().date_naive());
        Some(DailyFile {
            dir,
            current: Mutex::new(None),
        })
    }

    fn writer(&'static self) -> LogWriter {
        LogWriter(self)
    }

    fn write(&self, buf: &[u8]) -> std::io::Result<()> {
        if STOPPED.load(std::sync::atomic::Ordering::SeqCst) {
            return Ok(());
        }
        let text = String::from_utf8_lossy(buf);
        let cleaned = scrub_log_line(&text);
        let buf = cleaned.as_bytes();
        let today = chrono::Local::now().date_naive();
        let day = today.format("%Y-%m-%d").to_string();
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref().is_none_or(|(d, _)| *d != day) {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.dir.join(format!("trek-{day}.log")))?;
            *current = Some((day, file));
            prune(&self.dir, today);
        }
        match current.as_mut() {
            Some((_, file)) => file.write_all(buf),
            None => Ok(()),
        }
    }
}

/// A log line with the secrets agents were given this run taken out, any private key removed,
/// and whatever has the shape of a key or token (`sk-…`, `ghp_…`, `API_KEY=…`, a login in a web
/// address). Paths, emails and web addresses stay: the file is local, and they make it useful.
fn scrub_log_line(text: &str) -> std::borrow::Cow<'_, str> {
    scrub_log_line_with(text, &trek_core::session_secrets::try_known())
}

/// `scrub_log_line`, with `secrets` as the values given this run.
fn scrub_log_line_with<'a>(
    text: &'a str,
    secrets: &[(String, String)],
) -> std::borrow::Cow<'a, str> {
    use std::borrow::Cow;
    let mut out = trek_core::session_secrets::scrub(text, secrets);
    // Its patterns are compiled once; a line costs a few microseconds (`redact_secrets` takes
    // out private keys too).
    let shaped = trek_core::scrub::redact_secrets(&out);
    if shaped != *out {
        out = Cow::Owned(shaped);
    }
    out
}

struct LogWriter(&'static DailyFile);

impl std::io::Write for LogWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Remove `trek-<date>.log` files more than `KEEP_DAYS` before `today`.
fn prune(dir: &Path, today: chrono::NaiveDate) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(date) = name
            .strip_prefix("trek-")
            .and_then(|n| n.strip_suffix(".log"))
        else {
            continue;
        };
        if chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
            .is_ok_and(|d| (today - d).num_days() >= KEEP_DAYS)
        {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use super::*;
    #[cfg(test)]
    use log::Log as _;

    /// What `f` logs on this thread, as the log file has it (no time, no colour).
    pub fn captured(f: impl FnOnce()) -> String {
        #[derive(Clone, Default)]
        struct Lines(std::sync::Arc<Mutex<Vec<u8>>>);
        impl std::io::Write for Lines {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let lines = Lines::default();
        let writer = lines.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_ansi(false)
            .without_time()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, f);
        String::from_utf8_lossy(&lines.0.lock().unwrap_or_else(PoisonError::into_inner))
            .into_owned()
    }

    #[test]
    fn a_source_file_names_its_module_and_where_it_is() {
        // As a crate from the registry is built on Windows and on a Mac, and with its paths trimmed.
        let gpui = (
            String::from("gpui_pre::app::async_context"),
            String::from("gpui-pre-0.3.7/src/app/async_context.rs"),
        );
        for path in [
            r"C:\Users\runneradmin\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\gpui-pre-0.3.7\src\app\async_context.rs",
            "/Users/me/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.7/src/app/async_context.rs",
            "gpui-pre-0.3.7/src/app/async_context.rs",
        ] {
            assert_eq!(source_of(path), Some(gpui.clone()), "{path}");
        }
        assert_eq!(
            source_of(r"D:\a\deps\gpui-pre-windows-0.3.7\src\window.rs")
                .map(|s| s.0)
                .as_deref(),
            Some("gpui_pre_windows::window")
        );
        // A crate's root and a folder's `mod.rs` are the module itself; a folder without a version is the package.
        assert_eq!(
            source_of("/src/tree-sitter-json-0.24.8/src/lib.rs")
                .map(|s| s.0)
                .as_deref(),
            Some("tree_sitter_json")
        );
        assert_eq!(
            source_of("/x/wry/src/webview2/mod.rs")
                .map(|s| s.0)
                .as_deref(),
            Some("wry::webview2")
        );
        // Nothing to go on.
        assert_eq!(source_of("lib.rs"), None);
        assert_eq!(source_of("/x/src"), None);
    }

    /// GPUI's `log_err` from a crate in the registry: no target. It's given one, and where.
    #[test]
    fn a_log_record_without_a_target_says_what_and_where() {
        let said = captured(|| {
            LogBridge::default().log(
                &log::Record::builder()
                    .level(log::Level::Error)
                    .target("")
                    .file(Some(r"C:\Users\runneradmin\.cargo\registry\src\index.crates.io-1949cf8c6b5b557f\gpui-pre-0.3.7\src\window.rs"))
                    .line(Some(1959))
                    .args(format_args!("RefCell already borrowed"))
                    .build(),
            );
            // One with a target is left as it is.
            LogBridge::default().log(
                &log::Record::builder()
                    .level(log::Level::Warn)
                    .target("gpui_windows::directx_devices")
                    .args(format_args!("no debug layer"))
                    .build(),
            );
        });
        assert!(said.contains("ERROR gpui_pre::window: RefCell already borrowed (at gpui-pre-0.3.7/src/window.rs:1959)"), "{said}");
        assert!(
            said.contains("WARN gpui_windows::directx_devices: no debug layer\n"),
            "{said}"
        );
    }

    #[test]
    fn a_refused_update_is_told_once_per_place() {
        let cell = std::cell::RefCell::new(());
        let busy = cell.borrow();
        let refused =
            || -> anyhow::Result<()> { Err(cell.try_borrow_mut().map(|_| ()).unwrap_err().into()) };
        let said = captured(|| {
            for _ in 0..3 {
                assert_eq!(ran(refused()), None);
            }
            assert_eq!(ran(refused()), None);
            // A window that's gone is no news.
            assert_eq!(ran::<()>(Err(anyhow::anyhow!("window not found"))), None);
            assert_eq!(ran(Ok(5)), Some(5));
        });
        drop(busy);
        assert_eq!(
            said.matches("didn't run").count(),
            2,
            "once for each of the two places: {said}"
        );
        assert!(
            said.contains(file!()) && !said.contains("window not found"),
            "{said}"
        );
    }

    pub fn scratch() -> PathBuf {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "trek-logs-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_week_of_logs_is_kept() {
        let dir = scratch();
        let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 8).unwrap();
        for name in [
            "trek-2026-10-08.log",
            "trek-2026-10-02.log",
            "trek-2026-10-01.log",
            "trek-2026-09-01.log",
            "other.log",
        ] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        prune(&dir, today);
        let mut left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            ["other.log", "trek-2026-10-02.log", "trek-2026-10-08.log"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lines_go_to_the_days_file() {
        let dir = scratch();
        let f: &'static DailyFile = Box::leak(Box::new(DailyFile::open(dir.clone()).unwrap()));
        f.writer().write_all(b"hello\n").unwrap();
        f.writer().write_all(b"again\n").unwrap();
        let day = chrono::Local::now().format("%Y-%m-%d");
        assert_eq!(
            std::fs::read_to_string(dir.join(format!("trek-{day}.log"))).unwrap(),
            "hello\nagain\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn log_files_hold_no_known_secret_or_private_key() {
        let dir = scratch();
        let secret = "log-file-secret-value";
        trek_core::session_secrets::remember("TOKEN", secret);
        let f: &'static DailyFile = Box::leak(Box::new(DailyFile::open(dir.clone()).unwrap()));
        f.writer()
            .write_all(
                format!(
                    "agent printed {secret} and\n-----BEGIN RSA PRIVATE KEY-----\nbody\n-----END RSA PRIVATE KEY-----\nafter\n"
                )
                .as_bytes(),
            )
            .unwrap();
        let day = chrono::Local::now().format("%Y-%m-%d");
        let text = std::fs::read_to_string(dir.join(format!("trek-{day}.log"))).unwrap();
        assert!(!text.contains(secret), "{text}");
        assert!(!text.contains("body"), "{text}");
        assert!(
            text.contains("[TOKEN hidden]") && text.contains("after"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(test)]
    fn report(at: i64, message: &str) -> CrashReport {
        CrashReport {
            at,
            version: "0.4.40".into(),
            thread: "main".into(),
            location: "crates/x/src/lib.rs:3".into(),
            message: message.into(),
            backtrace: "   0: x::y\n".into(),
        }
    }

    #[test]
    fn a_crash_report_waits_for_the_next_launch_and_is_taken_once() {
        let dir = scratch();
        assert_eq!(take_crash_reports(&dir), vec![]);
        write_crash_report(&dir, report(100, "boom"));
        write_crash_report(&dir, report(100, "again"));
        assert_eq!(
            crash_reports(&dir)
                .iter()
                .map(|r| r.message.as_str())
                .collect::<Vec<_>>(),
            ["boom", "again"],
            "two in one second are both kept, in order"
        );
        assert_eq!(take_crash_reports(&dir).len(), 2);
        assert_eq!(crash_reports(&dir), vec![]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn crash_report_files_are_scrubbed_before_the_next_launch() {
        let dir = scratch();
        let sensitive = "me@example.com /Users/alice/private/file.rs https://private.example/secret https://api.openai.com/v1/messages?key=private sk-proj-1234567890abcdefghijklmnop";
        let mut crash = report(100, sensitive);
        crash.thread = sensitive.into();
        crash.location = sensitive.into();
        crash.backtrace = sensitive.into();
        write_crash_report(&dir, crash);
        let raw = std::fs::read_to_string(&crash_report_files(&dir)[0]).unwrap();
        for secret in [
            "me@example.com",
            "alice",
            "file.rs",
            "private.example",
            "messages",
            "1234567890",
        ] {
            assert!(!raw.contains(secret), "{secret} survived in {raw}");
        }
        let saved = crash_reports(&dir).pop().unwrap();
        for text in [saved.message, saved.thread, saved.location, saved.backtrace] {
            assert_eq!(
                text,
                "[email] [path] [url] https://api.openai.com [redacted]"
            );
        }
        write_crash_report(
            &dir,
            report(101, "panic in `private words from a document`"),
        );
        assert_eq!(crash_reports(&dir)[1].message, "panic in `[text]`");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crash_report_scrubs_a_secret_while_the_registry_is_contended() {
        let dir = scratch();
        let secret = "crash-contention-secret";
        trek_core::session_secrets::remember("TOKEN", secret);
        let writer = std::thread::spawn(|| {
            for n in 0..1000 {
                trek_core::session_secrets::remember("TOKEN", &format!("other-secret-{n}"));
            }
        });
        write_crash_report(&dir, report(101, &format!("panic contains {secret}")));
        writer.join().unwrap();
        let saved = crash_reports(&dir);
        assert_eq!(saved.len(), 1);
        assert!(!saved[0].message.contains(secret), "{:?}", saved[0].message);
        assert!(saved[0].message.contains("hidden"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_newest_crash_reports_are_kept() {
        let dir = scratch();
        for at in 1..=8 {
            write_crash_report(&dir, report(at, &format!("crash {at}")));
        }
        let kept: Vec<i64> = crash_reports(&dir).iter().map(|r| r.at).collect();
        assert_eq!(kept, [4, 5, 6, 7, 8]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_binary_image_line_names_this_build() {
        let line = binary_image();
        let head = format!("Trek {} ({})", trek_core::VERSION, std::env::consts::ARCH);
        assert!(line.starts_with(&head), "{line}");
        #[cfg(target_os = "macos")]
        {
            let exe = std::env::current_exe().unwrap();
            let name = exe.file_name().unwrap().to_string_lossy().into_owned();
            assert!(line.contains(&format!(", {name} <")), "{line}");
            // The UUID the linker gave this executable, as dwarfdump reads it from the file.
            if let Ok(out) = std::process::Command::new("dwarfdump")
                .arg("--uuid")
                .arg(&exe)
                .output()
            {
                let out = String::from_utf8_lossy(&out.stdout).into_owned();
                if let Some(uuid) = out.split_whitespace().nth(1) {
                    assert!(line.contains(&format!("<{uuid}>")), "{line} / {out}");
                }
            }
            let at = line.rsplit(" at 0x").next().unwrap();
            assert!(usize::from_str_radix(at, 16).is_ok_and(|a| a > 0), "{line}");
        }
    }

    /// A build ID and an address have a key's shape, more or less; a report without them names nothing.
    #[test]
    fn scrubbing_leaves_the_line_that_names_the_build() {
        let dir = scratch();
        for line in [
            "Trek 0.4.64 (x86_64), trek <3f1c9a7be25d4086b1e0d7a94c52f86317ab0e9d> at 0x5581c0a3e000",
            "Trek 0.4.64 (x86_64), trek.exe <0F1E2D3C4B5A69788796A5B4C3D2E1F01> at 0x7ff6d1a40000",
            "freeze: stack in trek+0x52d1a4 < libc.so.6+0x29d90 < trek+0x101234",
        ] {
            assert_eq!(crash_scrubber(&dir).scrub(line), line);
            assert_eq!(trek_core::scrub::redact_secrets(line), line);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The whole hook, in a process of its own as the hook is the process's: this test again,
    /// with the folder to leave things in, and whether to end as a real crash does.
    #[test]
    fn a_caught_panic_is_reported_once_and_is_no_crash() {
        const DIR: &str = "TREK_TEST_PANIC_DIR";
        const ENDS: &str = "TREK_TEST_PANIC_ENDS";
        fn parser_bug() {
            panic!("a parser bug");
        }
        /// As one the system calls: a panic can't leave it.
        extern "C" fn callback() {
            parser_bug();
        }
        if let Some(dir) = std::env::var_os(DIR).map(PathBuf::from) {
            trek_core::paths::isolate(dir.clone());
            install_panic_hook();
            for _ in 0..3 {
                assert!(trek_caught::caught(parser_bug).is_err());
            }
            assert_eq!(take_crash_note(&dir), None);
            assert_eq!(crash_reports(&dir).len(), 1);
            if std::env::var_os(ENDS).is_some() {
                let _ = trek_caught::caught(|| callback());
                unreachable!("the panic left the callback");
            }
            assert!(std::panic::catch_unwind(|| panic!("a real one")).is_err());
            assert!(take_crash_note(&dir).unwrap().contains("a real one"));
            assert_eq!(crash_reports(&dir).len(), 2);
            return;
        }
        let dir = scratch();
        let mut again = std::process::Command::new(std::env::current_exe().unwrap());
        again
            .args(["--exact", "--nocapture"])
            .arg("tests::a_caught_panic_is_reported_once_and_is_no_crash")
            .env(DIR, &dir);
        let out = again.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&out.stderr)
        );

        // One meant to be caught that ends Trek after all leaves its note, said before or not.
        let _ = take_crash_reports(&dir);
        assert!(!again.env(ENDS, "1").output().unwrap().status.success());
        let note = take_crash_note(&dir).unwrap();
        assert!(note.contains("a parser bug"), "{note}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_crash_note_is_shown_once() {
        let dir = scratch();
        assert_eq!(take_crash_note(&dir), None);
        write_crash_note(&dir, "src/x.rs:3: boom");
        let note = take_crash_note(&dir).unwrap();
        assert!(note.contains("src/x.rs:3: boom"), "{note}");
        assert_eq!(take_crash_note(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The note beside the report is scrubbed as the report is: it's on disk until the next
    /// launch, and a panic's message can quote anything.
    #[test]
    fn a_crash_note_is_scrubbed_like_the_report() {
        let dir = scratch();
        let secret = "crash-note-secret-41c7";
        trek_core::session_secrets::remember("NOTE_TOKEN", secret);
        write_crash_note(
            &dir,
            &format!(
                "/Users/alice/private/plan.rs:3: bad key sk-proj-1234567890abcdefghijklmnop for me@example.com at https://private.example/x with {secret} in `words from a document`"
            ),
        );
        let raw = std::fs::read_to_string(crash_note_path(&dir)).unwrap();
        for gone in [
            "alice",
            "plan.rs",
            "1234567890",
            "me@example.com",
            "private.example",
            secret,
            "words from",
        ] {
            assert!(!raw.contains(gone), "{gone} survived in {raw}");
        }
        assert!(
            raw.contains("[path]:3: bad key [redacted] for [email]"),
            "{raw}"
        );
        assert_eq!(raw.lines().count(), 2, "when, then what: {raw}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The log file loses what's shaped like a key, and keeps the paths and addresses that make
    /// it useful.
    #[test]
    fn a_log_line_loses_keys_by_their_shape_and_keeps_the_rest() {
        for (line, kept) in [
            (
                "WARN provider said no: key sk-proj-1234567890abcdefghijklmnop\n",
                "WARN provider said no: key [redacted]\n",
            ),
            (
                "INFO pushing with ghp_abcdefghijklmnopqrstuvwxyz0123 to origin\n",
                "INFO pushing with [redacted] to origin\n",
            ),
            (
                "DEBUG env OPENAI_API_KEY=abc123def456 set\n",
                "DEBUG env OPENAI_API_KEY=[redacted] set\n",
            ),
            (
                "DEBUG clone https://me:hunter2pw@example.com/repo.git\n",
                "DEBUG clone https://[redacted]@example.com/repo.git\n",
            ),
        ] {
            assert_eq!(scrub_log_line(line), kept);
        }
        let plain = "2026-01-02T03:04:05Z INFO trek_app::workspace: opened /Users/me/code/app (3 threads) from https://github.com/x/y in 12ms\n";
        assert!(matches!(
            scrub_log_line(plain),
            std::borrow::Cow::Borrowed(same) if same == plain
        ));
    }

    /// The shape pass runs on every line written: it has to stay far below what writing the
    /// line costs. Prints what a line took (`--nocapture`).
    ///
    /// Without the run's secrets: they're the whole process's, and under `cargo test` other tests
    /// here add theirs (the contention test a thousand), which made this time a thousand
    /// substring searches a line rather than the shape pass. And the fastest of many batches, so
    /// a batch the system took the processor from (a shared runner, other tests' threads) isn't
    /// what's measured.
    #[test]
    fn scrubbing_a_log_line_is_cheap() {
        let line = "2026-01-02T03:04:05Z INFO trek_app::workspace::orchestrate: session started thread=\"0b7e\" agent=claude-code model=opus cwd=/Users/me/code/app servers=5 elapsed=12ms\n";
        let _ = scrub_log_line_with(line, &[]);
        let per_batch: u32 = 200;
        let mut fastest = std::time::Duration::MAX;
        for _ in 0..50 {
            let start = std::time::Instant::now();
            for _ in 0..per_batch {
                std::hint::black_box(scrub_log_line_with(std::hint::black_box(line), &[]));
            }
            fastest = fastest.min(start.elapsed());
        }
        let each = fastest / per_batch;
        println!("scrub_log_line: {each:?} a line");
        // Generous (a debug build): a regression to milliseconds is the worry.
        assert!(each < std::time::Duration::from_micros(500), "{each:?}");
    }
}
