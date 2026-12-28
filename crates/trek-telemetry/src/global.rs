//! The app's one `Telemetry`, and what runs it: a loop on Trek's tokio runtime (never the UI
//! thread) that sends what's due in batches, says the day's open once a day, and saves the
//! counts now and then. Everything here does nothing until `start`, which only the app calls.

use crate::event::{Feature, Platform};
use crate::feedback::{Feedback, NotSent};
use crate::queue::Outcome;
use crate::scrub::Scrubber;
use crate::state::Consent;
use crate::{Batch, Config, Status, Telemetry};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use trek_i18n::said;

/// The loop wakes at least this often.
const TICK_SECS: i64 = 600;
/// A request gives up after this.
const TIMEOUT: Duration = Duration::from_secs(20);

/// What the app knows at launch.
pub struct Start {
    pub data_dir: PathBuf,
    /// The update channel: `stable`, `beta`, `nightly`.
    pub channel: String,
    /// Trek was set up in this data folder before this launch (an existing user's first count).
    pub set_up_before: bool,
    /// The OS version (`26.1`), asked for off the UI thread: it may start a process.
    pub os_version: fn() -> Option<String>,
    /// Takes what could name the user out of crash reports.
    pub scrubber: Scrubber,
}

struct Global {
    telemetry: Mutex<Telemetry>,
    wake: tokio::sync::Notify,
    changed: (async_channel::Sender<()>, async_channel::Receiver<()>),
    /// The loop's client, whose connection a quit's send may still have open.
    client: OnceLock<reqwest::Client>,
    /// The send a quit started (`quit`): when the quit began, and a note once it's over.
    quit: Mutex<Option<(Instant, std::sync::mpsc::Receiver<()>)>>,
}

static GLOBAL: OnceLock<Global> = OnceLock::new();

/// Telemetry is over for this process (`stop`).
static STOPPED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// End telemetry for the rest of this process: nothing more is counted, saved or sent. For
/// "Delete all Trek data", which deletes the install id and the queue, so they aren't saved
/// again on the way out.
pub fn stop() {
    STOPPED.store(true, std::sync::atomic::Ordering::SeqCst);
    crate::crashes::set_allowed(false);
    if let Some(global) = GLOBAL.get() {
        global
            .telemetry
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .cancel_pending();
    }
}

fn with<R>(f: impl FnOnce(&mut Telemetry) -> R) -> Option<R> {
    if STOPPED.load(std::sync::atomic::Ordering::SeqCst) {
        return None;
    }
    let global = GLOBAL.get()?;
    let mut telemetry = global
        .telemetry
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    Some(f(&mut telemetry))
}

/// Tell whoever listens (Settings › Privacy) that something changed. One pending note is
/// enough.
fn changed() {
    if let Some(global) = GLOBAL.get() {
        let _ = global.changed.0.try_send(());
    }
}

fn wake() {
    if let Some(global) = GLOBAL.get() {
        global.wake.notify_one();
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Start telemetry for this run: read what's kept (small files, so the first frame already
/// knows whether to ask), then, on the runtime, what the launch has to say and the loop.
pub fn start(start: Start) {
    let config = Config::detect(&start.data_dir);
    let platform = Platform::here(None, &start.channel);
    let telemetry = Telemetry::open(&start.data_dir, config, platform);
    let global = Global {
        telemetry: Mutex::new(telemetry),
        wake: tokio::sync::Notify::new(),
        changed: async_channel::bounded(1),
        client: OnceLock::new(),
        quit: Mutex::new(None),
    };
    if GLOBAL.set(global).is_err() {
        return;
    }
    let Start {
        set_up_before,
        os_version,
        scrubber,
        ..
    } = start;
    trek_core::runtime().spawn(async move {
        let _ = tokio::task::spawn_blocking(move || {
            let version = os_version();
            with(|t| {
                t.set_os_version(version);
                t.launched(set_up_before, &scrubber, chrono::Local::now());
            });
        })
        .await;
        changed();
        run().await;
    });
}

async fn run() {
    let Some(global) = GLOBAL.get() else {
        return;
    };
    let client = match client() {
        Ok(client) => client,
        Err(e) => {
            tracing::warn!("telemetry: no HTTP client ({e}); nothing is sent this run");
            return;
        }
    };
    let _ = global.client.set(client.clone());
    loop {
        with(|t| {
            t.daily(chrono::Local::now());
            t.save_if_changed();
        });
        while let Some(batch) = with(|t| t.take_batch(now())).flatten() {
            let Some(outcome) = post_usage(&batch, post(&client, &batch)).await else {
                break;
            };
            with(|t| t.settle(batch, &outcome, now()));
            changed();
            if outcome != Outcome::Sent {
                break;
            }
        }
        let wait = with(|t| t.next_due())
            .flatten()
            .map_or(TICK_SECS, |due| (due - now()).clamp(1, TICK_SECS));
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(wait as u64)) => {}
            _ = global.wake.notified() => {}
        }
    }
}

fn client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(TIMEOUT)
        .user_agent(format!("Trek/{}", trek_core::VERSION))
        .build()
}

/// Dropping the HTTP future cancels an in-flight request. Check revocation first even when
/// both branches are ready, and subscribe when taking the batch so no change can be missed.
/// Bytes already transmitted cannot be recalled from the server.
async fn post_usage<T>(batch: &Batch, send: impl std::future::Future<Output = T>) -> Option<T> {
    let mut permission = batch.permission.clone()?;
    tokio::select! {
        biased;
        _ = permission.changed() => None,
        outcome = send => Some(outcome),
    }
}

async fn post(client: &reqwest::Client, batch: &Batch) -> Outcome {
    match client.post(&batch.url).json(&batch.body).send().await {
        Ok(response) => Outcome::of_status(response.status().as_u16()),
        Err(e) if e.is_timeout() => Outcome::Retry(said!("posthog-late")),
        Err(e) if e.is_connect() => Outcome::Retry(said!("posthog-offline")),
        Err(e) => Outcome::Retry(e.without_url().to_string().into()),
    }
}

/// The user's answer, once started.
pub fn consent() -> Option<Consent> {
    with(|t| t.consent())
}

/// Whether the card asking should show this launch.
pub fn should_ask() -> bool {
    with(|t| t.should_ask()).unwrap_or(false)
}

pub fn set_consent(yes: bool) {
    with(|t| t.set_consent(yes, chrono::Utc::now()));
    // A yes may have something to say straight away (today's open).
    wake();
    changed();
}

/// Settings' switch for the usage data alone (`Telemetry::set_shared`).
pub fn set_shared(yes: bool) {
    with(|t| t.set_shared(yes, chrono::Utc::now()));
    wake();
    changed();
}

/// The answer about usage totals (`Telemetry::set_totals`).
pub fn set_totals(yes: bool) {
    with(|t| t.set_totals(yes));
    wake();
    changed();
}

/// The card was closed without a choice (`Telemetry::close_ask`).
pub fn close_ask() {
    with(|t| t.close_ask());
}

/// A turn's tokens for today's totals (`Telemetry::tokens`).
pub fn tokens(agent: &str, model: &str, used: &crate::state::Tokens, priced: bool) {
    with(|t| t.tokens(agent, model, used, priced, chrono::Local::now()));
}

/// The setup as it is now (`Telemetry::set_setup`). The day's `setup` waits for the first, so
/// it goes now if it hasn't today.
pub fn set_setup(setup: crate::event::Setup) {
    with(|t| t.set_setup(setup));
    wake();
}

/// Trek is quitting: today's counts go now (`Telemetry::quitting`), sent on the runtime while
/// the rest of the quit goes on (`quit_wait` waits for them). What doesn't go in time stays
/// queued for the next launch.
pub fn quit() {
    let began = Instant::now();
    let sending = with(|t| {
        t.quitting(chrono::Local::now());
        t.sending()
    });
    let Some(global) = GLOBAL.get().filter(|_| sending == Some(true)) else {
        return;
    };
    let (done, over) = std::sync::mpsc::channel();
    let warm = global.client.get().cloned();
    trek_core::runtime().spawn(async move {
        if let Some(client) = warm.or_else(|| client().ok()) {
            while let Some(batch) = with(|t| t.take_batch(now())).flatten() {
                let Some(outcome) = post_usage(&batch, post(&client, &batch)).await else {
                    break;
                };
                let sent = outcome == Outcome::Sent;
                with(|t| t.settle(batch, &outcome, now()));
                if !sent {
                    break;
                }
            }
        }
        let _ = done.send(());
    });
    *global.quit.lock().unwrap_or_else(PoisonError::into_inner) = Some((began, over));
}

/// The end of a quit: wait for what `quit` sent, until `limit` after the quit began, and keep
/// what was counted since.
pub fn quit_wait(limit: Duration) {
    let Some(global) = GLOBAL.get() else {
        return;
    };
    let sending = global
        .quit
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some((began, over)) = sending {
        let _ = over.recv_timeout(limit.saturating_sub(began.elapsed()));
    }
    with(|t| t.save_if_changed());
}

pub fn reset_install_id() {
    with(|t| t.reset_install_id());
    changed();
}

/// One more use of `name` (Trek's own word for an agent or a tool) today. Whether it was
/// counted: not without a yes.
pub fn count(feature: Feature, name: &str) -> bool {
    with(|t| t.count(feature, name, chrono::Local::now())).unwrap_or(false)
}

pub fn status() -> Option<Status> {
    with(|t| t.status())
}

/// The platform events describe, for a feedback form's diagnostics.
pub fn platform() -> Option<Platform> {
    with(|t| t.platform().clone())
}

/// Where feedback goes: PostHog's host, or why it can't go.
pub fn feedback_destination() -> Result<String, NotSent> {
    // Not started (a test that didn't): what this process's config would say.
    with(|t| destination(&t.config))
        .unwrap_or_else(|| destination(&Config::detect(&trek_core::paths::data_dir())))
}

fn destination(config: &Config) -> Result<String, NotSent> {
    if config.blocked == Some(crate::Blocked::Isolated) {
        return Err(NotSent::TestProfile);
    }
    config
        .key
        .as_ref()
        .map(|k| k.host_name().to_string())
        .ok_or(NotSent::NoKey)
}

/// A note each time something the Privacy page shows changed (sent, failed, answered).
pub fn changes() -> Option<async_channel::Receiver<()>> {
    GLOBAL.get().map(|g| g.changed.1.clone())
}

/// How a feedback send went, when it has.
pub type Answer = futures::channel::oneshot::Receiver<Result<(), NotSent>>;

/// An answer given already: what a stand-in for PostHog hands back.
pub fn answered(result: Result<(), NotSent>) -> Answer {
    let (tx, rx) = futures::channel::oneshot::channel();
    let _ = tx.send(result);
    rx
}

/// Send `feedback` now, on the runtime; the answer comes back on the channel.
pub fn send_feedback(feedback: Feedback) -> Answer {
    let (tx, rx) = futures::channel::oneshot::channel();
    let request =
        with(|t| t.feedback_request(&feedback, chrono::Utc::now())).unwrap_or(Err(NotSent::NoKey));
    let batch = match request {
        Ok(batch) => batch,
        Err(why) => {
            let _ = tx.send(Err(why));
            return rx;
        }
    };
    trek_core::runtime().spawn(async move {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(format!("Trek/{}", trek_core::VERSION))
            .build();
        let outcome = match client {
            Ok(client) => post(&client, &batch).await,
            Err(e) => Outcome::Retry(e.to_string().into()),
        };
        let result = match outcome {
            Outcome::Sent => {
                with(|t| t.record_sent(&batch, now()));
                changed();
                Ok(())
            }
            Outcome::Retry(why) | Outcome::Rejected(why) => Err(NotSent::Failed(why)),
        };
        let _ = tx.send(result);
    });
    rx
}
