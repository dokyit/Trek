//! Crash and error reports to Sentry (`toby-dok/trek-desktop`), under the same yes as the usage
//! data, whose card lists "crash and error reports": panics, `tracing` errors (each place once a
//! run) with the warnings before them as breadcrumbs, native crashes (signals, aborts, access
//! violations) as minidumps, and release-health sessions. Nothing goes from a debug build or a
//! test, from the isolated verify profile, with `DO_NOT_TRACK`, or without a yes: every envelope
//! asks `allowed()` on its way out (`Http`), so a no stops what was queued too.
//!
//! What goes is scrubbed first (`before_send`, `before_breadcrumb`): messages and fields lose
//! paths, web addresses, emails, secrets and quoted text (`Scrubber`, as PostHog's crash reports
//! do); file names in frames and loaded images keep their path, with the home folder as `~`; the
//! user's name goes wherever it is; no host name, device name, user or IP address
//! (`send_default_pii` off).
//!
//! Native crashes: a crash reporter process (this executable again, with `REPORTER_ENV` set)
//! holds the other end of a socket. When Trek crashes, its handler asks the reporter for a
//! minidump of it, and the reporter sends the dump with the user's name blanked in it and no
//! environment or command line (`sanitize_minidump`). The reporter is started off the main
//! thread once Sentry is, so a launch never waits for it.

use crate::config::Config;
use crate::state::{Consent, Files};
use sentry::protocol::{
    Attachment, AttachmentType, Breadcrumb, Context, DebugImage, Event, Level, Stacktrace, Value,
};
use sentry::transports::RateLimiter;
use sentry::{ClientOptions, Envelope, Transport};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};
use std::time::Duration;
use trek_core::scrub::Scrubber;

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
/// home folder, which must arrive scrubbed) or `abort` (a native crash, as a minidump).
pub const TEST_ENV: &str = "TREK_SENTRY_TEST";
/// The most of any one text that's sent.
const MAX_TEXT: usize = 1000;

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
static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
static SCRUB: RwLock<Option<Arc<Scrub>>> = RwLock::new(None);

/// Whether a report may leave now.
pub fn allowed() -> bool {
    PERMITTED.load(Ordering::SeqCst)
        && (FORCED.load(Ordering::SeqCst) || ALLOWED.load(Ordering::SeqCst))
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
    PERMITTED.store(true, Ordering::SeqCst);
    FORCED.store(dev_forced(), Ordering::SeqCst);
    let _guard = sentry::init(options(true));
    let crashes = crashes_dir(&data_dir);
    let reporter = minidumper_child::MinidumperChild::new()
        .with_server_env_var(REPORTER_ENV.to_string())
        .with_crashes_dir(crashes)
        .on_minidump(move |dump, _path| {
            // The answer as it is now: the app may have changed it since this started.
            ALLOWED.store(consent_on_disk(&data_dir), Ordering::SeqCst);
            if !allowed() {
                return;
            }
            let dump = sanitize_minidump(dump, &user_names(&home));
            sentry::with_scope(
                |scope| {
                    scope.add_attachment(Attachment {
                        buffer: dump,
                        filename: "trek.dmp".into(),
                        ty: Some(AttachmentType::Minidump),
                        ..Default::default()
                    });
                },
                || {
                    sentry::capture_event(Event {
                        level: Level::Fatal,
                        ..Default::default()
                    })
                },
            );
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
    } else if Config::detect(data_dir).blocked.is_some() {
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
            test_report();
        }
    }
    trek_logging::send_to_sentry(true);
    start_reporter();
}

fn dev_forced() -> bool {
    environment() == "dev" && crate::config::yes(std::env::var(DEV_ENV).ok().as_deref())
}

fn consent_on_disk(data_dir: &Path) -> bool {
    Config::detect(data_dir).blocked.is_none()
        && Files::new(data_dir).load_state().consent == Consent::Yes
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
            let reporter = minidumper_child::MinidumperChild::new()
                .with_server_env_var(REPORTER_ENV.to_string())
                .with_crashes_dir(crashes)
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
            match reporter.spawn() {
                // A no while it started: it goes again.
                Ok(handle) if allowed() => {
                    *REPORTER.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
                }
                Ok(_) => {}
                Err(e) => tracing::warn!("the crash reporter didn't start: {e}"),
            }
            STARTING.store(false, Ordering::SeqCst);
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
    if text.chars().count() <= MAX_TEXT {
        return text;
    }
    let mut cut: String = text.chars().take(MAX_TEXT).collect();
    cut.push('…');
    cut
}

/// `text` with each `needle` (ASCII letters in any case: Windows' paths) as `with`.
fn replace_ignoring_case(text: &str, needle: &str, with: &str) -> String {
    replace_where(text, needle, with, |_, _| true)
}

/// `text` with `name` as `with` where it isn't part of a longer word.
fn replace_word(text: &str, name: &str, with: &str) -> String {
    replace_where(text, name, with, |before, after| {
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        !word(before) && !word(after)
    })
}

fn replace_where(
    text: &str,
    needle: &str,
    with: &str,
    keep: impl Fn(Option<char>, Option<char>) -> bool,
) -> String {
    if needle.is_empty() || text.len() < needle.len() {
        return text.to_string();
    }
    let lower = text.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(&lower_needle) {
        let start = at + found;
        let end = start + needle.len();
        let before = text[..start].chars().next_back();
        let after = text[end..].chars().next();
        out.push_str(&text[at..start]);
        if keep(before, after) {
            out.push_str(with);
        } else {
            out.push_str(&text[start..end]);
        }
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

fn before_send(mut event: Event<'static>) -> Option<Event<'static>> {
    if !allowed() {
        return None;
    }
    scrub_event(&scrub(), &mut event);
    Some(event)
}

fn scrub_event(s: &Scrub, event: &mut Event<'static>) {
    event.server_name = None;
    event.user = None;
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
    for context in event.contexts.values_mut() {
        match context {
            // Often "<name>'s MacBook".
            Context::Device(device) => device.name = None,
            Context::Other(fields) => fields.values_mut().for_each(|v| s.value(v)),
            _ => {}
        }
    }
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

fn before_breadcrumb(mut crumb: Breadcrumb) -> Option<Breadcrumb> {
    if !allowed() {
        return None;
    }
    scrub_breadcrumb(&scrub(), &mut crumb);
    Some(crumb)
}

/// A breadcrumb keeps its kind, place and scrubbed message; its fields could hold anything.
fn scrub_breadcrumb(s: &Scrub, crumb: &mut Breadcrumb) {
    crumb.message = crumb.message.as_deref().map(|m| s.text(m));
    crumb.data.clear();
}

/// A minidump as it may leave: no environment or command line (Linux keeps both in it), and each
/// of the user's names blanked wherever it is (module paths, the stack), in UTF-8 and UTF-16,
/// with the same number of bytes so nothing in it moves.
pub fn sanitize_minidump(mut dump: Vec<u8>, users: &[String]) -> Vec<u8> {
    const SIGNATURE: u32 = 0x504d_444d; // "MDMP"
    const LINUX_CMD_LINE: u32 = 0x4767_0006;
    const LINUX_ENVIRON: u32 = 0x4767_0007;
    let u32_at = |d: &[u8], at: usize| -> Option<u32> {
        d.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    if u32_at(&dump, 0) == Some(SIGNATURE) {
        let streams = u32_at(&dump, 8).unwrap_or(0) as usize;
        let directory = u32_at(&dump, 12).unwrap_or(0) as usize;
        for n in 0..streams.min(4096) {
            let entry = directory + n * 12;
            let (Some(kind), Some(size), Some(rva)) = (
                u32_at(&dump, entry),
                u32_at(&dump, entry + 4),
                u32_at(&dump, entry + 8),
            ) else {
                break;
            };
            if kind == LINUX_CMD_LINE || kind == LINUX_ENVIRON {
                let len = dump.len();
                let (start, end) = (rva as usize, rva as usize + size as usize);
                if let Some(bytes) = dump.get_mut(start..end.min(len)) {
                    bytes.fill(0);
                }
            }
        }
    }
    if users.is_empty() {
        return dump;
    }
    // Found in any case of its ASCII letters (`C:\Users\Me`, `me`), at the same places.
    let lower = dump.to_ascii_lowercase();
    for user in users {
        let user = user.to_ascii_lowercase();
        let utf16: Vec<u8> = user.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for needle in [user.as_bytes(), &utf16] {
            blank(&mut dump, &lower, needle);
        }
    }
    dump
}

/// Each `needle` in `lower` (`dump` in lower case) as `*`s in `dump` (in UTF-16 the high bytes
/// stay 0, so it reads `*` there too).
fn blank(dump: &mut [u8], lower: &[u8], needle: &[u8]) {
    if needle.is_empty() {
        return;
    }
    for at in memchr::memmem::find_iter(lower, needle) {
        for byte in &mut dump[at..at + needle.len()] {
            if *byte != 0 {
                *byte = b'*';
            }
        }
    }
}

/// Sends envelopes through Trek's own HTTP client, one at a time on a thread of its own, as
/// Sentry's rate limits allow, and only while `allowed()`.
struct Http {
    jobs: std::sync::mpsc::SyncSender<Job>,
}

enum Job {
    Send(Envelope),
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
        let _ = self.jobs.try_send(Job::Send(envelope));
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
    for job in todo {
        let envelope = match job {
            Job::Flush(done) => {
                let _ = done.send(());
                continue;
            }
            Job::Send(envelope) => envelope,
        };
        if !allowed() {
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
        // Inside the runtime: the request's timer needs its reactor.
        let Ok(response) = trek_core::runtime().block_on(async move { request.send().await })
        else {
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
    use sentry::protocol::{DebugMeta, Exception, Frame, SymbolicDebugImage};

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
            users: vec!["tobias".to_string()],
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
    fn an_event_loses_paths_names_and_the_machine() {
        let s = scrubber("/Users/tobias");
        let frame = Frame {
            abs_path: Some("/Users/tobias/code/trek/crates/x/src/lib.rs".into()),
            filename: Some("/Users/tobias/code/trek/crates/x/src/lib.rs".into()),
            function: Some("trek_app::run".into()),
            context_line: Some("let key = secret;".into()),
            ..Default::default()
        };
        let mut event = Event {
            server_name: Some("tobias-macbook".into()),
            message: Some("couldn't read /Users/tobias/Projects/acme/plan.md".into()),
            exception: vec![Exception {
                ty: "panic".into(),
                value: Some("tobias wrote `the whole prompt text here` to mail@example.com".into()),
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
                    debug_file: Some("/Users/tobias/Applications/Trek.app/trek".into()),
                })],
                ..Default::default()
            }),
            ..Default::default()
        };
        event.contexts.insert(
            "device".into(),
            Context::Device(Box::new(sentry::protocol::DeviceContext {
                name: Some("Tobias's MacBook".into()),
                ..Default::default()
            })),
        );
        event.extra.insert(
            "field".into(),
            Value::String("at /Users/tobias/secret.txt".into()),
        );
        scrub_event(&s, &mut event);
        let json = serde_json::to_string(&event).unwrap();
        assert!(!json.to_lowercase().contains("tobias"), "{json}");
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
        scrubber("/Users/tobias").stacktrace(&mut stacktrace);
        let frames = &stacktrace.unwrap().frames;
        assert_eq!(frames[0].function, None);
        assert_eq!(frames[1].function.as_deref(), Some("_pthread_start"));
    }

    #[test]
    fn a_name_inside_a_longer_word_stays() {
        assert_eq!(
            replace_word("tobias tobiasson Tobias", "tobias", "[user]"),
            "[user] tobiasson [user]"
        );
        assert_eq!(
            replace_ignoring_case("C:\\Users\\Me\\x", "c:\\users\\me", "~"),
            "~\\x"
        );
    }

    #[test]
    fn a_minidump_loses_its_environment_and_the_users_name() {
        // Header, a directory of one stream (the environment), then its bytes and more.
        let mut dump = Vec::new();
        dump.extend(0x504d_444du32.to_le_bytes());
        dump.extend(0u32.to_le_bytes());
        dump.extend(1u32.to_le_bytes());
        dump.extend(32u32.to_le_bytes());
        dump.resize(32, 0);
        let env = b"HOME=/somewhere\0";
        dump.extend(0x4767_0007u32.to_le_bytes());
        dump.extend((env.len() as u32).to_le_bytes());
        dump.extend(44u32.to_le_bytes());
        dump.extend(env);
        dump.extend(b"/Users/tobias/x ");
        dump.extend(
            "C:\\Users\\Tobias"
                .encode_utf16()
                .flat_map(u16::to_le_bytes),
        );
        let len = dump.len();
        let clean = sanitize_minidump(dump, &["tobias".to_string()]);
        assert_eq!(clean.len(), len);
        assert!(clean[44..44 + env.len()].iter().all(|b| *b == 0));
        assert!(memchr::memmem::find(&clean, b"tobias").is_none());
        let text = String::from_utf8_lossy(&clean);
        assert!(text.contains("/Users/******/x"), "{text}");
        let utf16: Vec<u8> = "Tobias".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(memchr::memmem::find(&clean, &utf16).is_none());
    }
}
