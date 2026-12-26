//! Crash and error reports to Sentry (`toby-dok/trek-desktop`), under the same yes as the usage
//! data, whose card lists "crash and error reports": panics, `tracing` errors (each place once a
//! run) with the warnings before them as breadcrumbs, native crashes (signals, aborts, access
//! violations) as the crashed threads' stacks, and release-health sessions. Nothing goes from a
//! debug build or a test, from the isolated verify profile or a capture run, with `DO_NOT_TRACK`,
//! or without a yes: every envelope asks `allowed()` on its way out (`Http`), one queued before a
//! no never goes (`GENERATION`), and a no stops a send under way (`revoked`).
//!
//! What goes is scrubbed first (`before_send`, `before_breadcrumb`): messages and fields lose
//! paths, web addresses, emails, secrets and quoted text (`Scrubber`, as PostHog's crash reports
//! do); file names in frames and loaded images keep their path, with the home folder as `~`; the
//! user's name goes wherever it is; no host name, device name, user or IP address
//! (`send_default_pii` off).
//!
//! Native crashes: a crash reporter process (this executable again, with `REPORTER_ENV` set)
//! holds the other end of a socket. When Trek crashes, its handler asks the reporter for a
//! minidump of it. The dump never leaves the computer (it holds the app's stacks, which can hold
//! anything): the reporter walks each thread's stack itself, with the unwind tables of the
//! libraries on disk, and sends only the return addresses and the ids of the libraries they are in
//! (`walk`, `native_event`), which Sentry names from the release's symbols. The dump is deleted
//! once read. The reporter is started off the main thread once Sentry is, so a launch never waits
//! for it.

use crate::config::Config;
use crate::state::{Consent, Files};
use sentry::protocol::{
    Breadcrumb, Context, DebugImage, DebugMeta, Event, Exception, Frame, Level, Mechanism,
    Stacktrace, SymbolicDebugImage, Thread, ThreadId, Value,
};
use sentry::transports::RateLimiter;
use sentry::{ClientOptions, Envelope, Transport};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::Duration;
use trek_core::scrub::{Scrubber, replace_ignoring_case, replace_word};

/// Where reports go: `trek-desktop` in the `toby-dok` organization. A DSN is a public client key:
/// it can only send events, and every build carries it.
pub const DSN: &str = "https://a46c5dc7a89e50d8b566c5782be1ea06@o4509690453753856.ingest.us.sentry.io/4512552640708608";
/// Set in the crash reporter process (`run_if_reporter`).
pub const REPORTER_ENV: &str = "TREK_CRASH_REPORTER";
/// A `dev` build (not one the release workflow made) reports whatever the user said, even in the
/// verify profile: for proving reports arrive. A release build ignores it.
pub const DEV_ENV: &str = "TREK_SENTRY_DEV";
/// A `dev` build with this set makes something to report a few seconds after Sentry starts:
/// `panic` (a warning, an error and a panic on a thread of its own, each naming a file in the
/// home folder, which must arrive scrubbed) or `abort` (a native crash, walked by the reporter).
pub const TEST_ENV: &str = "TREK_SENTRY_TEST";
/// The most of any one text that's sent.
const MAX_TEXT: usize = 1000;
/// The most of a breadcrumb's message (a warning before the report): its gist, not what followed.
const MAX_CRUMB: usize = 200;
/// The most frames sent of one thread, and threads of one crash.
const MAX_FRAMES: usize = 128;
const MAX_THREADS: usize = 64;

/// The environment reports carry: the channel the release workflow built for (`stable`, `beta`,
/// `nightly`), or `dev` for any other build.
pub fn environment() -> &'static str {
    environment_from(option_env!("TREK_SENTRY_ENVIRONMENT"))
}

fn environment_from(built: Option<&'static str>) -> &'static str {
    match built.map(str::trim) {
        Some(e) if !e.is_empty() => e,
        _ => "dev",
    }
}

/// This process may report at all: a release build that nothing blocks (`start`).
static PERMITTED: AtomicBool = AtomicBool::new(false);
/// The user's answer is yes.
static ALLOWED: AtomicBool = AtomicBool::new(false);
/// `DEV_ENV` in a `dev` build.
static FORCED: AtomicBool = AtomicBool::new(false);
/// Sentry's client, once started; kept for the life of the process (`finish` ends its session).
static GUARD: Mutex<Option<sentry::ClientInitGuard>> = Mutex::new(None);
/// The crash reporter's handle while it runs: dropping it detaches the crash handler.
static REPORTER: Mutex<Option<minidumper_child::ClientHandle>> = Mutex::new(None);
/// A reporter is being started.
static STARTING: AtomicBool = AtomicBool::new(false);
/// This is the crash reporter process: the answer is read from disk each time (the app's can
/// change it while this runs).
static IN_REPORTER: AtomicBool = AtomicBool::new(false);
/// Goes up with each no: an envelope queued before it never leaves.
static GENERATION: AtomicU64 = AtomicU64::new(0);
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static SCRUB: RwLock<Option<Arc<Scrub>>> = RwLock::new(None);

/// Whether a report may leave now.
pub fn allowed() -> bool {
    if !PERMITTED.load(Ordering::SeqCst) {
        return false;
    }
    if FORCED.load(Ordering::SeqCst) {
        return true;
    }
    if IN_REPORTER.load(Ordering::SeqCst) {
        return DATA_DIR.get().is_some_and(|dir| consent_on_disk(dir));
    }
    ALLOWED.load(Ordering::SeqCst)
}

/// Woken by a no, to stop a send under way.
fn revoked() -> &'static tokio::sync::Notify {
    static REVOKED: OnceLock<tokio::sync::Notify> = OnceLock::new();
    REVOKED.get_or_init(tokio::sync::Notify::new)
}

/// In the crash reporter process (`REPORTER_ENV` set): be the reporter, and never return. First
/// thing in `main`, before anything of the app's starts.
pub fn run_if_reporter() {
    if std::env::var_os(REPORTER_ENV).is_none() {
        return;
    }
    let data_dir = trek_core::paths::data_dir();
    let home = trek_core::paths::home();
    set_scrub(Scrub::new(default_scrubber(&data_dir, None), &home));
    let crashes = crashes_dir(&data_dir);
    let _ = DATA_DIR.set(data_dir);
    IN_REPORTER.store(true, Ordering::SeqCst);
    PERMITTED.store(true, Ordering::SeqCst);
    FORCED.store(dev_forced(), Ordering::SeqCst);
    let _guard = sentry::init(options(true));
    let reporter = minidumper_child::MinidumperChild::new()
        .with_server_env_var(REPORTER_ENV.to_string())
        .with_crashes_dir(crashes)
        .on_minidump(|dump, _path| {
            // The answer as it is now (`allowed` reads it from disk here, and again as it's sent).
            if !allowed() {
                return;
            }
            let Some(walked) = walk(&dump) else {
                return;
            };
            sentry::capture_event(native_event(walked));
            if let Some(client) = sentry::Hub::current().client() {
                client.flush(Some(Duration::from_secs(10)));
            }
        });
    // Runs the reporter's loop until the app exits, then exits itself.
    let code = i32::from(reporter.spawn().is_err());
    std::process::exit(code);
}

/// Start reporting for this run if the user said yes (read from the data folder, so the first
/// frame needn't wait for the rest of telemetry). After `trek_logging::init`, so a panic is
/// captured before Trek's own hook logs it.
pub fn start(data_dir: &Path, log_dir: &Path) {
    if cfg!(debug_assertions) || cfg!(test) {
        return;
    }
    let _ = DATA_DIR.set(data_dir.to_path_buf());
    let home = trek_core::paths::home();
    set_scrub(Scrub::new(default_scrubber(data_dir, Some(log_dir)), &home));
    if dev_forced() {
        FORCED.store(true, Ordering::SeqCst);
    } else if blocked(data_dir) {
        return;
    }
    PERMITTED.store(true, Ordering::SeqCst);
    ALLOWED.store(
        Files::new(data_dir).load_state().consent == Consent::Yes,
        Ordering::SeqCst,
    );
    if allowed() {
        begin();
    }
}

/// The user's answer changed (`Telemetry::share`), or telemetry stopped for good (`stop`).
pub fn set_allowed(yes: bool) {
    if !PERMITTED.load(Ordering::SeqCst) {
        return;
    }
    ALLOWED.store(yes, Ordering::SeqCst);
    if allowed() {
        begin();
    } else {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        revoked().notify_waiters();
        trek_logging::send_to_sentry(false);
        REPORTER
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }
}

/// What takes paths, emails and secrets out, once the app knows the user's projects (the one
/// `start` makes knows only the home, data and log folders).
pub fn set_scrubber(scrubber: Scrubber) {
    set_scrub(Scrub::new(scrubber, &trek_core::paths::home()));
}

/// On the way out: end the session (an orderly exit), and send what's waiting.
pub fn finish() {
    if GUARD
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_none()
    {
        return;
    }
    sentry::end_session();
    if let Some(client) = sentry::Hub::main().client() {
        client.flush(Some(Duration::from_secs(2)));
    }
}

fn begin() {
    {
        let mut guard = GUARD.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.is_none() {
            *guard = Some(sentry::init(options(false)));
            // Sentry's panic hook is around Trek's now, and waits for its report to be sent.
            trek_caught::quiet_repeats();
            test_report();
        }
    }
    trek_logging::send_to_sentry(true);
    start_reporter();
}

fn dev_forced() -> bool {
    environment() == "dev" && crate::config::yes(std::env::var(DEV_ENV).ok().as_deref())
}

/// Nothing may go from this process: Do Not Track, an isolated profile, or a capture run (which
/// `start` comes before the isolation of: until then, `data_dir` is still the user's).
fn blocked(data_dir: &Path) -> bool {
    std::env::var_os("TREK_SHOT_DIR").is_some() || Config::detect(data_dir).blocked.is_some()
}

fn consent_on_disk(data_dir: &Path) -> bool {
    !blocked(data_dir) && Files::new(data_dir).load_state().consent == Consent::Yes
}

fn crashes_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("crash-reports").join("native")
}

fn options(reporter: bool) -> ClientOptions {
    let mut options = ClientOptions::default();
    options.dsn = DSN.parse().ok();
    options.release = Some(trek_core::VERSION.into());
    options.environment = Some(environment().into());
    options.send_default_pii = false;
    // Not the host name, which often names its owner.
    options.server_name = Some("".into());
    options.auto_session_tracking = !reporter;
    options.session_mode = sentry::SessionMode::Application;
    options.max_breadcrumbs = 40;
    options.in_app_include = vec!["trek"];
    options.shutdown_timeout = Duration::from_secs(2);
    options.before_send = Some(Arc::new(before_send));
    options.before_breadcrumb = Some(Arc::new(before_breadcrumb));
    options.transport = Some(Arc::new(|options: &ClientOptions| {
        Arc::new(Http::new(options)) as Arc<dyn Transport>
    }));
    options
}

/// Start the crash reporter on a thread of its own: it waits for the new process to listen.
fn start_reporter() {
    let Some(data_dir) = DATA_DIR.get() else {
        return;
    };
    if REPORTER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()
        || STARTING.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let crashes = crashes_dir(data_dir);
    let started = std::thread::Builder::new()
        .name("trek-crash-reporter".into())
        .spawn(move || {
            loop {
                let reporter = minidumper_child::MinidumperChild::new()
                    .with_server_env_var(REPORTER_ENV.to_string())
                    .with_crashes_dir(crashes.clone())
                    .on_process(|command| {
                        #[cfg(unix)]
                        {
                            use std::os::unix::process::CommandExt as _;
                            command.arg0("Trek Crash Reporter");
                        }
                        command.stdin(std::process::Stdio::null());
                    })
                    // Runs in the reporter process only (`run_if_reporter` has the real one).
                    .on_minidump(|_, _| {});
                let dropped = match reporter.spawn() {
                    Ok(handle) if allowed() => {
                        *REPORTER.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
                        false
                    }
                    // A no while it started: it goes again.
                    Ok(_) => true,
                    Err(e) => {
                        tracing::warn!("the crash reporter didn't start: {e}");
                        false
                    }
                };
                STARTING.store(false, Ordering::SeqCst);
                // A yes that came back while it was being dropped found it starting, and left the
                // start to this: start once more, unless something else has.
                if !dropped
                    || !allowed()
                    || REPORTER
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .is_some()
                    || STARTING.swap(true, Ordering::SeqCst)
                {
                    return;
                }
            }
        });
    if started.is_err() {
        STARTING.store(false, Ordering::SeqCst);
    }
}

/// `TEST_ENV`'s report, in a `dev` build only.
fn test_report() {
    if environment() != "dev" {
        return;
    }
    let Ok(what) = std::env::var(TEST_ENV) else {
        return;
    };
    let _ = std::thread::Builder::new()
        .name("sentry-test".into())
        .spawn(move || {
            // Long enough for the crash reporter to be listening.
            std::thread::sleep(Duration::from_secs(8));
            let file = trek_core::paths::home().join("Projects/secret-client/notes.md");
            tracing::warn!("Sentry test: a warning naming {}", file.display());
            if what == "abort" {
                std::process::abort();
            }
            tracing::error!("Sentry test: an error naming {}", file.display());
            panic!("Sentry test: Trek couldn't open {}", file.display());
        });
}

fn default_scrubber(data_dir: &Path, log_dir: Option<&Path>) -> Scrubber {
    let mut folders = vec![(data_dir.display().to_string(), "[Trek data]")];
    if let Some(logs) = log_dir {
        folders.push((logs.display().to_string(), "[Trek logs]"));
    }
    Scrubber::new(
        Some(trek_core::paths::home().display().to_string()),
        folders,
        &[],
        vec![],
        trek_core::scrub::redact_secrets,
    )
    .with_live_secrets()
}

fn set_scrub(scrub: Scrub) {
    *SCRUB.write().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(scrub));
}

fn scrub() -> Arc<Scrub> {
    if let Some(scrub) = SCRUB
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        return scrub.clone();
    }
    let home = trek_core::paths::home();
    Arc::new(Scrub::new(
        default_scrubber(&trek_core::paths::data_dir(), None),
        &home,
    ))
}

/// The names the user goes by on this computer: the home folder's own name, and the login's.
fn user_names(home: &Path) -> Vec<String> {
    let mut names: Vec<String> = home
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .into_iter()
        .chain(
            ["USER", "USERNAME", "LOGNAME"]
                .iter()
                .filter_map(|v| std::env::var(v).ok()),
        )
        .map(|n| n.trim().to_string())
        // A name this short is in too many words to take out.
        .filter(|n| n.chars().count() >= 3)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// What a report's texts go through.
struct Scrub {
    text: Scrubber,
    home: Option<String>,
    users: Vec<String>,
}

impl Scrub {
    fn new(text: Scrubber, home: &Path) -> Scrub {
        let home_text = home.display().to_string();
        Scrub {
            text,
            home: (home_text.len() > 1).then_some(home_text),
            users: user_names(home),
        }
    }

    /// A message or a field: paths, addresses, emails, secrets, quoted text and the user's name.
    fn text(&self, text: &str) -> String {
        let text = self
            .text
            .scrub(&trek_core::scrub::without_quoted_text(text));
        truncate(self.users(text))
    }

    /// A file's path (a frame's, a loaded library's): itself, from `~`, without the user's name.
    fn path(&self, path: &str) -> String {
        let path = match &self.home {
            Some(home) => replace_ignoring_case(path, home, "~"),
            None => path.to_string(),
        };
        self.users(path)
    }

    fn users(&self, mut text: String) -> String {
        for user in &self.users {
            text = replace_word(&text, user, "[user]");
        }
        text
    }

    fn value(&self, value: &mut Value) {
        match value {
            Value::String(s) => *s = self.text(s),
            Value::Array(items) => items.iter_mut().for_each(|v| self.value(v)),
            Value::Object(map) => map.values_mut().for_each(|v| self.value(v)),
            _ => {}
        }
    }

    fn stacktrace(&self, stacktrace: &mut Option<Stacktrace>) {
        for frame in stacktrace.iter_mut().flat_map(|s| s.frames.iter_mut()) {
            for path in [&mut frame.abs_path, &mut frame.filename, &mut frame.package] {
                if let Some(p) = path.as_mut() {
                    *p = self.path(p);
                }
            }
            // A stripped Mac binary keeps one symbol, which names every frame in it: no name at
            // all lets Sentry name them from the release's symbols by address.
            if frame.instruction_addr.is_some()
                && [&frame.function, &frame.symbol]
                    .iter()
                    .any(|name| name.as_deref() == Some("__mh_execute_header"))
            {
                frame.function = None;
                frame.symbol = None;
            }
            frame.vars.clear();
            frame.pre_context.clear();
            frame.context_line = None;
            frame.post_context.clear();
        }
    }
}

fn truncate(text: String) -> String {
    cut(text, MAX_TEXT)
}

fn cut(text: String, most: usize) -> String {
    if text.chars().count() <= most {
        return text;
    }
    let mut cut: String = text.chars().take(most).collect();
    cut.push('…');
    cut
}

fn before_send(mut event: Event<'static>) -> Option<Event<'static>> {
    if !allowed() {
        return None;
    }
    if trek_caught::on_purpose() {
        mark_caught(&mut event);
    }
    scrub_event(&scrub(), &mut event);
    Some(event)
}

/// A panic Trek catches and goes on from is an error, not the crash that ends the session.
fn mark_caught(event: &mut Event<'static>) {
    for mechanism in (event.exception.values.iter_mut()).filter_map(|e| e.mechanism.as_mut()) {
        if mechanism.ty == "panic" {
            mechanism.handled = Some(true);
            event.level = Level::Error;
        }
    }
}

fn scrub_event(s: &Scrub, event: &mut Event<'static>) {
    event.server_name = None;
    event.user = Some(no_place());
    event.request = None;
    event.modules.clear();
    event.message = event.message.as_deref().map(|m| s.text(m));
    if let Some(entry) = event.logentry.as_mut() {
        entry.message = s.text(&entry.message);
        entry.params.iter_mut().for_each(|v| s.value(v));
    }
    event.culprit = event.culprit.as_deref().map(|c| s.path(c));
    event.transaction = event.transaction.as_deref().map(|t| s.path(t));
    for exception in event.exception.values.iter_mut() {
        exception.value = exception.value.as_deref().map(|v| s.text(v));
        s.stacktrace(&mut exception.stacktrace);
        s.stacktrace(&mut exception.raw_stacktrace);
    }
    for thread in event.threads.values.iter_mut() {
        thread.name = thread.name.as_deref().map(|n| s.path(n));
        s.stacktrace(&mut thread.stacktrace);
        s.stacktrace(&mut thread.raw_stacktrace);
    }
    s.stacktrace(&mut event.stacktrace);
    for crumb in event.breadcrumbs.values.iter_mut() {
        scrub_breadcrumb(s, crumb);
    }
    event.extra.values_mut().for_each(|v| s.value(v));
    for value in event.tags.values_mut() {
        *value = s.text(value);
    }
    for (name, context) in event.contexts.iter_mut() {
        match context {
            // Often "<name>'s MacBook".
            Context::Device(device) => device.name = None,
            Context::Other(fields) => {
                // A `tracing` error's own fields (`peer`, `name`, …) could hold anything: only
                // where it was logged (`log.target`, `log.file`, …) goes, as with a warning.
                if name == TRACING_FIELDS {
                    fields.retain(|key, _| key.starts_with("log."));
                }
                fields.values_mut().for_each(|v| s.value(v));
            }
            _ => {}
        }
    }
    event.contexts.retain(|name, context| {
        !(name == TRACING_FIELDS && matches!(context, Context::Other(f) if f.is_empty()))
    });
    for image in event.debug_meta.to_mut().images.iter_mut() {
        match image {
            DebugImage::Apple(apple) => apple.name = s.path(&apple.name),
            DebugImage::Symbolic(image) => {
                image.name = s.path(&image.name);
                image.debug_file = image.debug_file.as_deref().map(|f| s.path(f));
            }
            _ => {}
        }
    }
}

/// Where `sentry_tracing` puts an error's fields.
const TRACING_FIELDS: &str = "Rust Tracing Fields";

/// The user an event says it's from: no one, and nowhere. Sentry looks up where the connection it
/// came in on is (a city, from the IP address, which it doesn't keep) for an event without a
/// place, even with `send_default_pii` off and no IP address in it; one that has a place, even
/// an empty one, is left as it is.
fn no_place() -> sentry::User {
    let mut user = sentry::User::default();
    user.other
        .insert("geo".into(), Value::Object(Default::default()));
    user
}

fn before_breadcrumb(mut crumb: Breadcrumb) -> Option<Breadcrumb> {
    if !allowed() {
        return None;
    }
    scrub_breadcrumb(&scrub(), &mut crumb);
    Some(crumb)
}

/// A breadcrumb keeps its kind, place and scrubbed message; its fields could hold anything.
fn scrub_breadcrumb(s: &Scrub, crumb: &mut Breadcrumb) {
    crumb.message = crumb.message.as_deref().map(|m| cut(s.text(m), MAX_CRUMB));
    crumb.data.clear();
}

/// A native crash as the reporter walked it: each thread's return addresses (innermost first) and
/// the libraries they are in. Nothing of the app's memory.
#[derive(Debug, Default)]
struct Walked {
    /// What the system said happened (`EXC_BAD_ACCESS / KERN_INVALID_ADDRESS`, `SIGSEGV`, …).
    reason: Option<String>,
    /// Which of `threads` crashed.
    crashed: Option<usize>,
    threads: Vec<WalkedThread>,
    images: Vec<SymbolicDebugImage>,
}

#[derive(Debug, Default)]
struct WalkedThread {
    id: u32,
    name: Option<String>,
    frames: Vec<u64>,
}

/// Walk a minidump's threads here, with the unwind tables of the libraries on disk (the same
/// ones the crashed app had loaded), and keep only addresses and the ids of the libraries in
/// them. `None` for a dump that can't be read or a processor Sentry's symbols don't cover.
fn walk(bytes: &[u8]) -> Option<Walked> {
    use minidump::system_info::Cpu;
    use minidump::{Minidump, MinidumpModuleList, MinidumpSystemInfo, Module};
    let dump = Minidump::read(bytes).ok()?;
    let system = dump.get_stream::<MinidumpSystemInfo>().ok()?;
    let arch = match system.cpu {
        Cpu::X86_64 => "x86_64",
        Cpu::Arm64 => "arm64",
        _ => return None,
    };
    let modules = dump
        .get_stream::<MinidumpModuleList>()
        .unwrap_or_else(|_| MinidumpModuleList::new());
    let state = futures::executor::block_on(async {
        let unwinder =
            minidump_unwind::debuginfo::DebugInfoSymbolProvider::new(&system, &modules).await;
        minidump_processor::process_minidump(&dump, &unwinder).await
    })
    .ok()?;
    let mut used = std::collections::BTreeSet::new();
    let threads: Vec<WalkedThread> = state
        .threads
        .iter()
        .take(MAX_THREADS)
        .map(|thread| WalkedThread {
            id: thread.thread_id,
            name: thread.thread_name.clone(),
            frames: thread
                .frames
                .iter()
                .take(MAX_FRAMES)
                .map(|frame| {
                    if let Some(module) = &frame.module {
                        used.insert(module.base_address());
                    }
                    frame.resume_address
                })
                .collect(),
        })
        .collect();
    let images = state
        .modules
        .iter()
        .filter(|module| used.contains(&module.base_address()))
        .filter_map(|module| {
            Some(SymbolicDebugImage {
                name: module.code_file().into_owned(),
                arch: Some(arch.into()),
                image_addr: module.base_address().into(),
                image_size: module.size(),
                image_vmaddr: 0u64.into(),
                id: module.debug_identifier()?,
                code_id: module.code_identifier(),
                debug_file: module.debug_file().map(|f| f.into_owned()),
            })
        })
        .collect();
    Some(Walked {
        reason: state.exception_info.map(|e| e.reason.to_string()),
        crashed: state.requesting_thread.filter(|&i| i < threads.len()),
        threads,
        images,
    })
}

/// The event a native crash is sent as: a fatal error whose frames are bare addresses in the
/// listed libraries, for Sentry to name from the release's symbols.
fn native_event(walked: Walked) -> Event<'static> {
    let stack = |frames: &[u64]| Stacktrace {
        // Sentry wants the outermost first; each address is a return address but the innermost.
        frames: frames
            .iter()
            .rev()
            .map(|&addr| Frame {
                instruction_addr: Some(addr.into()),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let crashed = walked.crashed.and_then(|i| walked.threads.get(i));
    let exception = Exception {
        ty: walked
            .reason
            .clone()
            .unwrap_or_else(|| "Native crash".into()),
        stacktrace: crashed.map(|t| stack(&t.frames)),
        thread_id: crashed.map(|t| ThreadId::Int(t.id.into())),
        mechanism: Some(Mechanism {
            ty: "minidump".into(),
            handled: Some(false),
            ..Default::default()
        }),
        ..Default::default()
    };
    let threads: Vec<Thread> = walked
        .threads
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let is_crashed = walked.crashed == Some(i);
            Thread {
                id: Some(ThreadId::Int(t.id.into())),
                name: t.name.clone(),
                // The crashed thread's stack is the exception's.
                stacktrace: (!is_crashed).then(|| stack(&t.frames)),
                crashed: is_crashed,
                current: is_crashed,
                ..Default::default()
            }
        })
        .collect();
    Event {
        level: Level::Fatal,
        platform: "native".into(),
        exception: vec![exception].into(),
        threads: threads.into(),
        debug_meta: std::borrow::Cow::Owned(DebugMeta {
            images: walked
                .images
                .into_iter()
                .map(DebugImage::Symbolic)
                .collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Sends envelopes through Trek's own HTTP client, one at a time on a thread of its own, as
/// Sentry's rate limits allow, and only while `allowed()`.
struct Http {
    jobs: std::sync::mpsc::SyncSender<Job>,
}

enum Job {
    /// With the `GENERATION` it was queued in.
    Send(Envelope, u64),
    Flush(std::sync::mpsc::Sender<()>),
}

impl Http {
    fn new(options: &ClientOptions) -> Http {
        let (jobs, todo) = std::sync::mpsc::sync_channel(64);
        let dsn = options.dsn.clone();
        let agent = options.user_agent.to_string();
        let _ = std::thread::Builder::new()
            .name("trek-sentry".into())
            .spawn(move || {
                if let Some(dsn) = dsn {
                    send_all(&dsn, &agent, todo);
                }
            });
        Http { jobs }
    }
}

impl Transport for Http {
    fn send_envelope(&self, envelope: Envelope) {
        // Full (offline for a while): this one is dropped, as Sentry's own transports do.
        let generation = GENERATION.load(Ordering::SeqCst);
        let _ = self.jobs.try_send(Job::Send(envelope, generation));
    }

    fn flush(&self, timeout: Duration) -> bool {
        let (done, sent) = std::sync::mpsc::channel();
        self.jobs.try_send(Job::Flush(done)).is_ok() && sent.recv_timeout(timeout).is_ok()
    }
}

fn send_all(dsn: &sentry::types::Dsn, agent: &str, todo: std::sync::mpsc::Receiver<Job>) {
    let url = dsn.envelope_api_url().to_string();
    let auth = dsn.to_auth(Some(agent)).to_string();
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(agent)
        .build()
    else {
        return;
    };
    let mut limits = RateLimiter::new();
    // Queued under the yes in force now: not one from before a no since.
    let current = |generation| allowed() && GENERATION.load(Ordering::SeqCst) == generation;
    for job in todo {
        let (envelope, generation) = match job {
            Job::Flush(done) => {
                let _ = done.send(());
                continue;
            }
            Job::Send(envelope, generation) => (envelope, generation),
        };
        if !current(generation) {
            continue;
        }
        // What Sentry's own transports do; it has no other way to say it yet.
        #[expect(deprecated)]
        let envelope = limits.filter_envelope(envelope);
        let Some(envelope) = envelope else {
            continue;
        };
        let mut body = Vec::new();
        if envelope.to_writer(&mut body).is_err() {
            continue;
        }
        let request = client
            .post(&url)
            .header("X-Sentry-Auth", &auth)
            .header("Content-Type", "application/x-sentry-envelope")
            .body(body);
        // Inside the runtime: the request's timer needs its reactor. A no while it's sent stops
        // it (what went already went; the rest doesn't).
        let response = trek_core::runtime().block_on(async move {
            let no = revoked().notified();
            tokio::pin!(no);
            no.as_mut().enable();
            if !current(generation) {
                return None;
            }
            tokio::select! {
                response = request.send() => response.ok(),
                () = no => None,
            }
        });
        let Some(response) = response else {
            continue;
        };
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        if let Some(limit) = header("x-sentry-rate-limits") {
            limits.update_from_sentry_header(&limit);
        } else if let Some(after) = header("retry-after") {
            limits.update_from_retry_after(&after);
        } else if response.status().as_u16() == 429 {
            limits.update_from_429();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrubber(home: &str) -> Scrub {
        Scrub {
            text: Scrubber::new(
                Some(home.to_string()),
                vec![],
                &[],
                vec![],
                trek_core::scrub::redact_secrets,
            ),
            home: Some(home.to_string()),
            users: vec!["jordan".to_string()],
        }
    }

    #[test]
    fn a_build_without_a_channel_is_dev() {
        assert_eq!(environment_from(None), "dev");
        assert_eq!(environment_from(Some(" ")), "dev");
        assert_eq!(environment_from(Some("beta")), "beta");
        // Tests are debug builds: nothing starts, whatever the answer.
        start(Path::new("/nonexistent"), Path::new("/nonexistent"));
        set_allowed(true);
        assert!(!allowed());
    }

    #[test]
    fn a_panic_trek_caught_is_no_crash() {
        let mut event = Event {
            level: Level::Fatal,
            exception: vec![Exception {
                ty: "panic".into(),
                mechanism: Some(Mechanism {
                    ty: "panic".into(),
                    handled: Some(false),
                    ..Default::default()
                }),
                ..Default::default()
            }]
            .into(),
            ..Default::default()
        };
        mark_caught(&mut event);
        assert_eq!(event.level, Level::Error);
        let mechanism = event.exception.values[0].mechanism.as_ref().unwrap();
        assert_eq!(mechanism.handled, Some(true));
    }

    #[test]
    fn an_event_loses_paths_names_and_the_machine() {
        let s = scrubber("/Users/jordan");
        let frame = Frame {
            abs_path: Some("/Users/jordan/code/trek/crates/x/src/lib.rs".into()),
            filename: Some("/Users/jordan/code/trek/crates/x/src/lib.rs".into()),
            function: Some("trek_app::run".into()),
            context_line: Some("let key = secret;".into()),
            ..Default::default()
        };
        let mut event = Event {
            server_name: Some("jordan-macbook".into()),
            message: Some("couldn't read /Users/jordan/Projects/acme/plan.md".into()),
            exception: vec![Exception {
                ty: "panic".into(),
                value: Some("jordan wrote `the whole prompt text here` to mail@example.com".into()),
                stacktrace: Some(Stacktrace {
                    frames: vec![frame],
                    ..Default::default()
                }),
                ..Default::default()
            }]
            .into(),
            debug_meta: std::borrow::Cow::Owned(DebugMeta {
                images: vec![DebugImage::Symbolic(SymbolicDebugImage {
                    name: "C:\\USERS\\TOBIAS\\AppData\\Local\\Trek\\trek.exe".into(),
                    arch: None,
                    image_addr: 0.into(),
                    image_size: 0,
                    image_vmaddr: 0.into(),
                    id: Default::default(),
                    code_id: None,
                    debug_file: Some("/Users/jordan/Applications/Trek.app/trek".into()),
                })],
                ..Default::default()
            }),
            ..Default::default()
        };
        event.contexts.insert(
            "device".into(),
            Context::Device(Box::new(sentry::protocol::DeviceContext {
                name: Some("Jordan's MacBook".into()),
                ..Default::default()
            })),
        );
        event.extra.insert(
            "field".into(),
            Value::String("at /Users/jordan/secret.txt".into()),
        );
        scrub_event(&s, &mut event);
        let json = serde_json::to_string(&event).unwrap();
        assert!(!json.to_lowercase().contains("jordan"), "{json}");
        assert!(
            !json.contains("acme") && !json.contains("plan.md"),
            "{json}"
        );
        assert!(
            !json.contains("whole prompt") && !json.contains("example.com"),
            "{json}"
        );
        assert!(!json.contains("secret"), "{json}");
        let frame = &event.exception.values[0]
            .stacktrace
            .as_ref()
            .unwrap()
            .frames[0];
        assert_eq!(
            frame.abs_path.as_deref(),
            Some("~/code/trek/crates/x/src/lib.rs")
        );
        assert_eq!(frame.function.as_deref(), Some("trek_app::run"));
        assert!(event.server_name.is_none());
        let DebugImage::Symbolic(image) = &event.debug_meta.images[0] else {
            unreachable!()
        };
        assert_eq!(
            image.name,
            "C:\\USERS\\[user]\\AppData\\Local\\Trek\\trek.exe"
        );
    }

    #[test]
    fn an_event_says_no_place_and_keeps_only_where_an_error_was_logged() {
        let s = scrubber("/Users/jordan");
        let mut event = Event {
            message: Some("phone at 192.168.1.186:7000 and 2600:4040:1234::5 failed".into()),
            user: Some(sentry::User {
                ip_address: Some(sentry::protocol::IpAddress::Auto),
                username: Some("jordan".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("peer".to_string(), Value::String("100.101.102.103".into()));
        fields.insert("name".to_string(), Value::String("Alex's iPhone".into()));
        fields.insert(
            "log.target".to_string(),
            Value::String("trek_remote".into()),
        );
        event
            .contexts
            .insert(TRACING_FIELDS.into(), Context::Other(fields));
        scrub_event(&s, &mut event);
        let json = serde_json::to_value(&event).unwrap();
        // An empty place, so Sentry looks none up; no address, no name.
        assert_eq!(json["user"], serde_json::json!({"geo": {}}));
        assert_eq!(json["message"], "phone at [lan ip]:7000 and [ip] failed");
        assert_eq!(
            json["contexts"][TRACING_FIELDS],
            serde_json::json!({"type": "unknown", "log.target": "trek_remote"})
        );
        // Fields with nothing left say nothing at all.
        let mut event = Event::default();
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("peer".to_string(), Value::String("1.2.3.4".into()));
        event
            .contexts
            .insert(TRACING_FIELDS.into(), Context::Other(fields));
        scrub_event(&s, &mut event);
        assert!(event.contexts.is_empty());
    }

    #[test]
    fn a_stripped_frame_is_left_for_sentry_to_name() {
        let mut stacktrace = Some(Stacktrace {
            frames: vec![
                Frame {
                    function: Some("__mh_execute_header".into()),
                    instruction_addr: Some(0x1042ba654u64.into()),
                    ..Default::default()
                },
                Frame {
                    function: Some("_pthread_start".into()),
                    instruction_addr: Some(0x196dfcce4u64.into()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        scrubber("/Users/jordan").stacktrace(&mut stacktrace);
        let frames = &stacktrace.unwrap().frames;
        assert_eq!(frames[0].function, None);
        assert_eq!(frames[1].function.as_deref(), Some("_pthread_start"));
    }

    #[test]
    fn a_name_inside_a_longer_word_stays() {
        assert_eq!(
            replace_word("jordan jordansen Jordan", "jordan", "[user]"),
            "[user] jordansen [user]"
        );
        assert_eq!(
            replace_ignoring_case("C:\\Users\\Me\\x", "c:\\users\\me", "~"),
            "~\\x"
        );
    }

    #[test]
    fn a_native_crash_sends_addresses_and_library_ids_only() {
        let id: sentry::types::DebugId = "52375739-8447-3a4f-88db-b9ade7fe22d2".parse().unwrap();
        let walked = Walked {
            reason: Some("EXC_BAD_ACCESS / KERN_INVALID_ADDRESS".into()),
            crashed: Some(1),
            threads: vec![
                WalkedThread {
                    id: 1,
                    name: Some("main".into()),
                    frames: vec![0x1000, 0x2000],
                },
                WalkedThread {
                    id: 7,
                    name: Some("worker of jordan".into()),
                    frames: vec![0x1042_ba654, 0x1042_b0000, 0x1042_a0000],
                },
            ],
            images: vec![SymbolicDebugImage {
                name: "/Users/jordan/Applications/Trek.app/Contents/MacOS/trek".into(),
                arch: Some("arm64".into()),
                image_addr: 0x1040_00000u64.into(),
                image_size: 0x400_0000,
                image_vmaddr: 0u64.into(),
                id,
                code_id: None,
                debug_file: Some("/Users/jordan/Applications/Trek.app/Contents/MacOS/trek".into()),
            }],
        };
        let mut event = native_event(walked);
        scrub_event(&scrubber("/Users/jordan"), &mut event);

        assert_eq!(event.level, Level::Fatal);
        let exception = &event.exception.values[0];
        assert_eq!(exception.ty, "EXC_BAD_ACCESS / KERN_INVALID_ADDRESS");
        assert_eq!(exception.thread_id, Some(ThreadId::Int(7)));
        assert_eq!(exception.mechanism.as_ref().unwrap().handled, Some(false));
        // Outermost first, and nothing but the address.
        let frames = &exception.stacktrace.as_ref().unwrap().frames;
        let addrs: Vec<u64> = frames
            .iter()
            .map(|f| f.instruction_addr.unwrap().0)
            .collect();
        assert_eq!(addrs, [0x1042_a0000, 0x1042_b0000, 0x1042_ba654]);
        assert!(
            frames
                .iter()
                .all(|f| f.function.is_none() && f.vars.is_empty())
        );
        // The crashed thread's stack goes once, with the exception.
        let crashed = &event.threads.values[1];
        assert!(crashed.crashed && crashed.stacktrace.is_none());
        assert_eq!(
            event.threads.values[0]
                .stacktrace
                .as_ref()
                .unwrap()
                .frames
                .len(),
            2
        );

        let json = serde_json::to_string(&event).unwrap();
        assert!(!json.to_lowercase().contains("jordan"), "{json}");
        assert!(json.contains("~/Applications/Trek.app"), "{json}");
        assert!(
            json.contains("52375739-8447-3a4f-88db-b9ade7fe22d2"),
            "{json}"
        );
    }

    #[test]
    fn what_isnt_a_minidump_sends_nothing() {
        assert!(walk(b"").is_none());
        assert!(walk(b"MDMP and then nothing a minidump has").is_none());
    }

    #[test]
    fn a_breadcrumb_keeps_only_its_gist() {
        let mut crumb = Breadcrumb {
            message: Some(format!(
                "session/load failed: {}",
                "the agent said so ".repeat(40)
            )),
            ..Default::default()
        };
        scrub_breadcrumb(&scrubber("/Users/jordan"), &mut crumb);
        let message = crumb.message.unwrap();
        assert!(message.starts_with("session/load failed: "));
        assert_eq!(message.chars().count(), MAX_CRUMB + 1);
    }
}
