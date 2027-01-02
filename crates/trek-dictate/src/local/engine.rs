//! Trek's own dictation, on the computer itself: the microphone recorded (`crate::host::capture`)
//! and Whisper turning it into text (`whisper`), its speech model downloaded the first time it's
//! needed (`model`), with the download's progress in `getting_ready`. It's what a Trek on Linux
//! dictates with, and one on Windows without package identity, since Windows' own recognizer
//! never answers one (`windows::winrt` stays for a packaged Trek).
//!
//! One thread (`trek-dictate-local`) keeps the state, as `winrt`'s does: an ask (`open`) gets
//! the model ready (downloading it, the first time, while the composer shows how far it's got),
//! loads it, and opens the mic; the take that starts (`claim`) gets that recording, and a thread
//! of its own decodes it about once a second while there's new speech (`Heard::Partial`, the
//! whole take so far), then once more after ✓, with more care, for the take's text
//! (`Heard::Final`). A minute with nothing said ends a take by itself, with what was heard. ✕,
//! or the take dropped, stops it at once, and the mic goes with it; so does an ask given up.

use super::audio::{self, Resampler};
use super::model::{self, BASE, Fetch};
use super::recording::{Capture, Shared};
use super::transcript::{Language, Transcript};
use super::voice::Spoken;
use super::whisper::{self, Decoded, Model, Pass};
use crate::host::{say, settle};
use crate::problem::Problem;
use crate::{Heard, Progress, tongues};
use async_channel::Sender;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};
use trek_i18n::{Said as Why, said};

/// How long an open recording waits for its take before it lets go of the mic.
const CLAIM: Duration = Duration::from_secs(3);
/// How long the model stays loaded after the last take: about its file's size in memory, and a
/// fraction of a second to load again.
const IDLE: Duration = Duration::from_secs(180);
/// Passes for the text as it comes, at most this often.
const EVERY: Duration = Duration::from_secs(1);
/// How often the state thread looks at its recordings and the model while any is around.
const TICK: Duration = Duration::from_millis(250);
/// The longest a take's last pass is waited for after ✓. On a slow or busy computer it can take
/// many seconds; the pass always ends by itself, and ✕ stops it before.
const LONGEST: Duration = Duration::from_secs(120);
/// How often a take's thread looks at the recording for new speech, ✓ and ✕.
const LOOK: Duration = Duration::from_millis(100);
/// How a take's last pass is decoded, and decoded again where that went round and round: how much
/// silence goes before its sound, and whether with care. A tenth of a second's shift is enough for
/// Whisper to come out of it, and cuts nothing off; then the quick way, another search altogether.
const TRIES: [(usize, bool); 3] = [
    (0, true),
    (super::audio::RATE as usize / 10, true),
    (0, false),
];
/// Speech before the first pass: a second.
const FIRST: usize = super::audio::RATE as usize;

/// The model's download, while one is under way.
static FETCHING: Mutex<Option<Progress>> = Mutex::new(None);

fn set_fetching(progress: Option<Progress>) {
    if let Ok(mut f) = FETCHING.lock() {
        *f = progress;
    }
}

/// How far the speech model's download has got, while it's downloading.
pub fn getting_ready() -> Option<Progress> {
    FETCHING.lock().ok().and_then(|f| *f)
}

/// The user said yes to the model's download (`agree`), until that download ends, is given up, or
/// turns out not to be needed: a yes is to one download, and the next is asked about again.
static AGREED: AtomicBool = AtomicBool::new(false);

/// The model, while downloading it waits for the user's yes: it isn't on disk, and nobody has said
/// yes yet.
pub fn offer() -> Option<crate::Model> {
    if AGREED.load(Ordering::Relaxed) {
        return None;
    }
    Some(model()).filter(|m| !m.on_disk)
}

/// The user said yes to downloading the model.
pub fn agree() {
    AGREED.store(true, Ordering::Relaxed);
}

/// This computer can run the engine: its processor has what whisper.cpp is built for.
pub fn can_run() -> bool {
    whisper::can_run()
}

/// Where the model is kept: `dictation/` in Trek's local data folder (on Windows,
/// `%LOCALAPPDATA%`'s).
fn folder() -> Option<PathBuf> {
    crate::data_dir().map(|d| d.join(model::FOLDER))
}

/// The model, as it stands.
pub fn model() -> crate::Model {
    let folder = folder();
    crate::Model {
        name: said!("dictation-model"),
        bytes: BASE.bytes,
        on_disk: folder
            .as_deref()
            .and_then(|f| model::present(&BASE, f))
            .is_some(),
        folder,
    }
}

/// Delete the model from disk, and from memory once no take uses it.
pub fn remove_model() -> Result<(), Why> {
    if getting_ready().is_some() {
        return Err(said!("dictation-model-downloading"));
    }
    AGREED.store(false, Ordering::Relaxed);
    post(Msg::Forget);
    let Some(folder) = folder() else {
        return Ok(());
    };
    model::remove(&BASE, &folder)
        .map_err(|e| said!("dictation-model-not-deleted", error = e.to_string()))
}

enum Msg {
    /// An ask: get the model ready and open the mic, and answer once it's recording.
    Open(Sender<Result<(), Why>>),
    /// `start`: take `take` takes an open recording (or opens one), hearing through `heard`.
    Claim {
        take: u64,
        heard: Sender<Heard>,
        gauge: Arc<Gauge>,
    },
    /// A recording to decode as a take (the shots harness's `dictate-file`).
    File {
        take: u64,
        sound: Vec<f32>,
        heard: Sender<Heard>,
        gauge: Arc<Gauge>,
    },
    /// The ask was given up before its take started: stop what it started (the download, or
    /// the recording it opened).
    Abandon,
    /// ✓: stop the mic; the take's text follows.
    Finish(u64),
    /// The take is over: stop it, and let go of the mic.
    Cancel(u64),
    /// The download thread is done.
    Fetched(Result<PathBuf, Fetch>),
    /// The model was deleted: let go of it.
    Forget,
    /// A take may be coming: load the model, if it's on disk.
    Warm,
}

/// What a take shares with its `Take`: the waveform's level, and how long its passes take.
#[derive(Default)]
struct Gauge {
    /// The loudest packet since the composer last looked, as f32 bits.
    level: Arc<AtomicU32>,
    /// The slowest pass so far, in milliseconds.
    slowest: AtomicU64,
    /// When the pass under way began.
    running: Mutex<Option<Instant>>,
    /// Some of the take's words were told already (`Heard::Partial`).
    told: AtomicBool,
}

impl Gauge {
    fn began(&self) {
        if let Ok(mut running) = self.running.lock() {
            *running = Some(Instant::now());
        }
    }

    /// The pass under way ended, or was stopped part of the way.
    fn ended(&self) {
        if let Some(began) = self.running.lock().ok().and_then(|mut r| r.take()) {
            self.slowest
                .fetch_max(began.elapsed().as_millis() as u64, Ordering::Relaxed);
        }
    }

    /// How long the take's last pass may take (`Take::grace`).
    fn grace(&self) -> Duration {
        if !self.told.load(Ordering::Relaxed) {
            return LONGEST;
        }
        let running = self.running.lock().ok().and_then(|r| *r);
        let slowest = Duration::from_millis(self.slowest.load(Ordering::Relaxed))
            .max(running.map_or(Duration::ZERO, |began| began.elapsed()));
        (3 * slowest + Duration::from_millis(1_500)).clamp(Duration::from_secs(3), LONGEST)
    }
}

/// One take, as the composer holds it.
pub struct Take {
    id: u64,
    gauge: Arc<Gauge>,
    live: bool,
    open: bool,
}

impl Take {
    /// Text comes as the user speaks, except for a recording given as a file.
    pub fn live(&self) -> bool {
        self.live
    }

    /// How loud the mic has been since the last call, 0 to 1 (0 once it's off).
    pub fn level(&self) -> f32 {
        if self.open {
            f32::from_bits(self.gauge.level.swap(0, Ordering::Relaxed))
        } else {
            0.
        }
    }

    /// Stop the mic; the take's text follows as [`Heard::Final`] (or `Failed`).
    pub fn finish(&mut self) {
        if std::mem::take(&mut self.open) {
            post(Msg::Finish(self.id));
        }
    }

    /// After ✓ the take is decoded once more, with more care than as it came: allow three of
    /// its slowest passes so far (the one under way counts) and a margin, and never less than
    /// 3 s. With no words told yet there's nothing to put in the last pass's place, so it's
    /// waited for: giving up would lose what was said.
    pub fn grace(&self) -> Duration {
        self.gauge.grace()
    }
}

/// A take abandoned (✕, the composer closed, the app quitting), or done with, ends at the mic.
impl Drop for Take {
    fn drop(&mut self) {
        post(Msg::Cancel(self.id));
    }
}

static TAKES: AtomicU64 = AtomicU64::new(1);

/// Get the model ready and open the mic; `reply` hears `Ok` once it's recording, or why it
/// couldn't (and `crate::host::settle` has done what that calls for).
pub fn open(reply: Sender<Result<(), Why>>) {
    if !post(Msg::Open(reply.clone())) {
        let _ = reply.try_send(Err(say(&Problem::NoAnswer)));
    }
}

/// Load the model now, if it's on disk, so a take that comes soon doesn't wait for it.
pub fn warm() {
    post(Msg::Warm);
}

/// The take that starts: what it hears goes to `heard`.
pub fn claim(heard: Sender<Heard>) -> Result<Take, Why> {
    let take = TAKES.fetch_add(1, Ordering::Relaxed);
    let gauge = Arc::new(Gauge::default());
    let claimed = post(Msg::Claim {
        take,
        heard,
        gauge: gauge.clone(),
    });
    claimed
        .then_some(Take {
            id: take,
            gauge,
            live: true,
            open: true,
        })
        .ok_or_else(|| say(&Problem::NoAnswer))
}

pub fn abandon() {
    // Here, not where the message is read: a yes said after this is a new one.
    AGREED.store(false, Ordering::Relaxed);
    post(Msg::Abandon);
}

/// A WAV file's sound as the engine takes it: one channel at 16 kHz.
fn read_wav(file: &Path) -> Result<Vec<f32>, String> {
    let bytes =
        std::fs::read(file).map_err(|e| format!("Couldn't read {}: {e}", file.display()))?;
    let (format, data) = audio::wav(&bytes)?;
    let mut mono = Vec::new();
    audio::mono(data, format, &mut mono);
    let mut sound = Vec::new();
    Resampler::new(format.rate).push(&mono, &mut sound);
    Ok(sound)
}

/// The speech model in `models`, where this computer can run it and it's been downloaded: why not
/// otherwise, in words that end a sentence an agent is told (`watch_video`'s "No transcript: …").
pub fn ready(models: &Path) -> Result<PathBuf, String> {
    let here = trek_words::words().this_computer;
    if !can_run() {
        return Err(format!(
            "{here}'s processor can't run Trek's speech engine, which needs AVX2"
        ));
    }
    model::present(&BASE, models).ok_or_else(|| {
        format!(
            "Trek's speech model isn't on {here} yet: the mic in Trek's composer offers to download it ({})",
            model::size(&BASE)
        )
    })
}

/// A recording's speech, decoded once with the care a take's last pass gets (beam search, all of
/// it), with the model in `models`: for `watch_video`, which has no take. It runs on the calling
/// thread, apart from dictation's own, and never downloads the model.
pub fn transcribe_wav(models: &Path, wav: &Path) -> Result<Vec<crate::Phrase>, String> {
    let path = ready(models)?;
    let sound = read_wav(wav)?;
    let model = whisper::load(&path)?;
    let mut decoder = model.decoder()?;
    let decoded = decoder.decode(Pass {
        audio: &sound,
        offset: 0,
        language: None,
        last: true,
        stop: Vec::new(),
    })?;
    let rate = f64::from(audio::RATE);
    Ok(decoded
        .segments
        .into_iter()
        .filter_map(|s| {
            let text = super::transcript::clean(&s.text);
            (!text.is_empty()).then(|| crate::Phrase {
                start: s.span.start as f64 / rate,
                end: s.span.end as f64 / rate,
                text,
            })
        })
        .collect())
}

/// A take over a recording in a WAV file: no mic, and its text comes once, when it's decoded.
pub fn transcribe_file(file: PathBuf, heard: Sender<Heard>) -> Result<Take, Why> {
    let sound = read_wav(&file)?;
    let take = TAKES.fetch_add(1, Ordering::Relaxed);
    let gauge = Arc::new(Gauge::default());
    let posted = post(Msg::File {
        take,
        sound,
        heard,
        gauge: gauge.clone(),
    });
    posted
        .then_some(Take {
            id: take,
            gauge,
            live: false,
            open: false,
        })
        .ok_or_else(|| say(&Problem::NoAnswer))
}

/// Hand `msg` to the state thread, starting it the first time. `false` if it isn't there.
fn post(msg: Msg) -> bool {
    static INBOX: OnceLock<mpsc::Sender<Msg>> = OnceLock::new();
    INBOX
        .get_or_init(|| {
            let (inbox, messages) = mpsc::channel();
            let posts = inbox.clone();
            let _ = std::thread::Builder::new()
                .name("trek-dictate-local".into())
                .spawn(move || Worker::new(posts).run(messages));
            inbox
        })
        .send(msg)
        .is_ok()
}

/// The state thread's state: the model, its download, and the recordings open now.
struct Worker {
    posts: mpsc::Sender<Msg>,
    /// The model while it's loaded, and when it was last used.
    model: Option<(Arc<Model>, Instant)>,
    fetch: Option<Fetching>,
    sessions: Vec<Session>,
}

/// The model downloading, and what waits for it.
struct Fetching {
    cancel: Arc<AtomicBool>,
    waiting: Vec<Waiting>,
}

/// What waits for the model.
enum Waiting {
    /// An ask, to open the mic once it's ready.
    Ask(Sender<Result<(), Why>>),
    /// A recording to decode.
    File {
        take: u64,
        sound: Vec<f32>,
        heard: Sender<Heard>,
        gauge: Arc<Gauge>,
    },
}

impl Waiting {
    fn fail(self, problem: &Problem) {
        settle(problem);
        match self {
            Waiting::Ask(reply) => {
                let _ = reply.try_send(Err(say(problem)));
            }
            Waiting::File { heard, .. } => {
                let _ = heard.try_send(Heard::Failed(say(problem)));
            }
        }
    }
}

/// A recording, and the take decoding it once one has it.
struct Session {
    /// The microphone, while it's recording (none for a file); dropping it lets go of the mic.
    capture: Option<Capture>,
    rec: Arc<Shared>,
    take: Option<Running>,
    opened: Instant,
}

struct Running {
    id: u64,
    control: Arc<Control>,
}

/// What the state thread says to a take's thread, and what it says back.
#[derive(Default)]
struct Control {
    /// ✓: the mic is off; decode the rest and say the take's text.
    finish: Arc<AtomicBool>,
    /// ✕: stop now, saying nothing more.
    cancel: Arc<AtomicBool>,
    /// The take's thread is done.
    done: AtomicBool,
}

impl Worker {
    fn new(posts: mpsc::Sender<Msg>) -> Worker {
        Worker {
            posts,
            model: None,
            fetch: None,
            sessions: Vec::new(),
        }
    }

    fn run(mut self, messages: mpsc::Receiver<Msg>) {
        loop {
            let msg = if self.sessions.is_empty() && self.model.is_none() {
                match messages.recv() {
                    Ok(msg) => Some(msg),
                    Err(_) => return,
                }
            } else {
                match messages.recv_timeout(TICK) {
                    Ok(msg) => Some(msg),
                    Err(mpsc::RecvTimeoutError::Timeout) => None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            };
            if let Some(msg) = msg {
                self.handle(msg);
            }
            self.tick();
        }
    }

    fn handle(&mut self, msg: Msg) {
        match msg {
            Msg::Open(reply) => self.prepare(Waiting::Ask(reply)),
            Msg::File {
                take,
                sound,
                heard,
                gauge,
            } => self.prepare(Waiting::File {
                take,
                sound,
                heard,
                gauge,
            }),
            Msg::Claim { take, heard, gauge } => self.claim(take, heard, gauge),
            Msg::Abandon => {
                // An ask still waiting for the download is given up: with nothing else waiting,
                // the download stops (what came stays for next time).
                if let Some(fetch) = &mut self.fetch {
                    if let Some(i) = fetch
                        .waiting
                        .iter()
                        .position(|w| matches!(w, Waiting::Ask(_)))
                    {
                        fetch.waiting.remove(i);
                        if fetch.waiting.is_empty() {
                            fetch.cancel.store(true, Ordering::Relaxed);
                        }
                        return;
                    }
                }
                if let Some(i) = self.sessions.iter().position(|s| s.take.is_none()) {
                    self.sessions.remove(i);
                }
            }
            Msg::Finish(id) => {
                if let Some(s) = self.session_of(id) {
                    if let Some(capture) = &s.capture {
                        capture.stop();
                    }
                    if let Some(take) = &s.take {
                        take.control.finish.store(true, Ordering::Relaxed);
                    }
                }
            }
            Msg::Cancel(id) => {
                if let Some(i) = self
                    .sessions
                    .iter()
                    .position(|s| s.take.as_ref().is_some_and(|t| t.id == id))
                {
                    let s = self.sessions.remove(i);
                    if let Some(take) = &s.take {
                        take.control.cancel.store(true, Ordering::Relaxed);
                    }
                    // Dropping it lets go of the mic.
                }
            }
            Msg::Fetched(result) => self.fetched(result),
            Msg::Forget => self.model = None,
            Msg::Warm => {
                let _ = self.loaded();
            }
        }
    }

    fn session_of(&mut self, take: u64) -> Option<&mut Session> {
        self.sessions
            .iter_mut()
            .find(|s| s.take.as_ref().is_some_and(|t| t.id == take))
    }

    /// Between messages: a recording nobody claimed in time, or whose take is over, lets go of
    /// the mic; a model nobody has used for a while lets go of its memory.
    fn tick(&mut self) {
        self.sessions.retain(|s| match &s.take {
            None => s.opened.elapsed() <= CLAIM,
            Some(take) => !take.control.done.load(Ordering::Relaxed),
        });
        // In use as long as a take is.
        if !self.sessions.is_empty()
            && let Some((_, used)) = &mut self.model
        {
            *used = Instant::now();
        }
        if self.sessions.is_empty()
            && self.fetch.is_none()
            && self
                .model
                .as_ref()
                .is_some_and(|(_, used)| used.elapsed() > IDLE)
        {
            self.model = None;
        }
    }

    /// The model, loaded from disk if it isn't yet. `Ok(None)`: it isn't on disk.
    fn loaded(&mut self) -> Result<Option<Arc<Model>>, Problem> {
        if let Some((model, used)) = &mut self.model {
            *used = Instant::now();
            return Ok(Some(model.clone()));
        }
        let folder = folder().ok_or(Problem::NoDataFolder)?;
        let Some(path) = model::present(&BASE, &folder) else {
            return Ok(None);
        };
        let started = Instant::now();
        match whisper::load(&path) {
            Ok(model) => {
                tracing::info!(
                    "dictation: loaded {} in {} ms",
                    BASE.file,
                    started.elapsed().as_millis()
                );
                self.model = Some((model.clone(), Instant::now()));
                Ok(Some(model))
            }
            Err(e) => {
                // Whisper can't read it: it goes, and the next try downloads it afresh.
                tracing::warn!("dictation: couldn't load {}: {e}", path.display());
                let _ = model::remove(&BASE, &folder);
                Err(Problem::ModelUnusable)
            }
        }
    }

    /// Get the model ready for `waiting`: loaded if it's on disk, else downloaded first.
    fn prepare(&mut self, waiting: Waiting) {
        match self.loaded() {
            Ok(Some(model)) => {
                AGREED.store(false, Ordering::Relaxed);
                self.proceed(model, waiting)
            }
            Ok(None) => self.download(waiting),
            Err(problem) => waiting.fail(&problem),
        }
    }

    /// The model is ready: open the mic for an ask, or decode a recording.
    fn proceed(&mut self, model: Arc<Model>, waiting: Waiting) {
        match waiting {
            Waiting::Ask(reply) => {
                let answer = self.listen().map_err(|problem| {
                    settle(&problem);
                    say(&problem)
                });
                let _ = reply.try_send(answer);
            }
            Waiting::File {
                take,
                sound,
                heard,
                gauge,
            } => {
                let rec = Arc::new(Shared::recorded(sound));
                let running = start_take(model, rec.clone(), heard, gauge, take, true);
                self.sessions.push(Session {
                    capture: None,
                    rec,
                    take: Some(running),
                    opened: Instant::now(),
                });
            }
        }
    }

    /// Open the mic: a recording for the take that's about to claim it.
    fn listen(&mut self) -> Result<(), Problem> {
        let capture = crate::host::capture::start()?;
        let rec = capture.shared().clone();
        self.sessions.push(Session {
            capture: Some(capture),
            rec,
            take: None,
            opened: Instant::now(),
        });
        Ok(())
    }

    /// Download the model for `waiting` (or add it to the download under way).
    fn download(&mut self, waiting: Waiting) {
        // Nothing is downloaded, or carried on with, that the user wasn't asked about, whoever
        // wanted the take.
        if offer().is_some() {
            return waiting.fail(&Problem::NotAgreed);
        }
        if let Some(fetch) = &mut self.fetch {
            // A download given up but not stopped yet carries on for this one.
            fetch.cancel.store(false, Ordering::Relaxed);
            fetch.waiting.push(waiting);
            return;
        }
        let Some(folder) = folder() else {
            return waiting.fail(&Problem::NoDataFolder);
        };
        let cancel = Arc::new(AtomicBool::new(false));
        set_fetching(Some(Progress {
            done: 0,
            total: BASE.bytes,
        }));
        let posts = self.posts.clone();
        let stop = cancel.clone();
        let spawned = std::thread::Builder::new()
            .name("trek-dictate-model".into())
            .spawn(move || {
                tracing::info!("dictation: downloading {}", BASE.url);
                let got = model::fetch(&BASE, &folder, &stop, &|done| {
                    set_fetching(Some(Progress {
                        done,
                        total: BASE.bytes,
                    }))
                });
                if let Err(e) = &got {
                    tracing::warn!("dictation: the speech model's download stopped: {e:?}");
                }
                let _ = posts.send(Msg::Fetched(got));
            });
        if spawned.is_err() {
            set_fetching(None);
            return waiting.fail(&Problem::NoAnswer);
        }
        self.fetch = Some(Fetching {
            cancel,
            waiting: vec![waiting],
        });
    }

    fn fetched(&mut self, result: Result<PathBuf, Fetch>) {
        let Some(fetch) = self.fetch.take() else {
            return;
        };
        // The yes was to this download; a later one asks again.
        if !matches!(&result, Err(Fetch::Cancelled) if !fetch.waiting.is_empty()) {
            AGREED.store(false, Ordering::Relaxed);
        }
        match result {
            Ok(_) => {
                for waiting in fetch.waiting {
                    self.prepare(waiting);
                }
                set_fetching(None);
            }
            // Given up, but asked for again before it stopped: start over from what came.
            Err(Fetch::Cancelled) if !fetch.waiting.is_empty() => {
                set_fetching(None);
                for waiting in fetch.waiting {
                    self.download(waiting);
                }
            }
            Err(e) => {
                set_fetching(None);
                if let Some(problem) = Problem::fetching(&e) {
                    for waiting in fetch.waiting {
                        waiting.fail(&problem);
                    }
                }
            }
        }
    }

    /// Take `take` takes the open recording (or opens one) and starts decoding it.
    fn claim(&mut self, take: u64, heard: Sender<Heard>, gauge: Arc<Gauge>) {
        let fail = |problem: &Problem| {
            settle(problem);
            let _ = heard.try_send(Heard::Failed(say(problem)));
        };
        if self.sessions.iter().all(|s| s.take.is_some()) {
            // Started without an ask (or after its recording closed): the model must be on disk
            // already, and the mic opens now.
            match self.loaded() {
                Ok(Some(_)) => {}
                Ok(None) => {
                    return fail(&Problem::ModelDownload(said!("dictation-model-not-yet")));
                }
                Err(problem) => return fail(&problem),
            }
            if let Err(problem) = self.listen() {
                return fail(&problem);
            }
        }
        let model = match self.loaded() {
            Ok(Some(model)) => model,
            Ok(None) => return fail(&Problem::ModelUnusable),
            Err(problem) => return fail(&problem),
        };
        let Some(s) = self.sessions.iter_mut().find(|s| s.take.is_none()) else {
            return;
        };
        // The waveform from now on.
        if let Ok(mut meter) = s.rec.meter.lock() {
            *meter = Some(gauge.level.clone());
        }
        s.take = Some(start_take(model, s.rec.clone(), heard, gauge, take, false));
    }
}

/// Start take `id`'s thread over `rec`; `finished` for a recording that's already complete.
fn start_take(
    model: Arc<Model>,
    rec: Arc<Shared>,
    heard: Sender<Heard>,
    gauge: Arc<Gauge>,
    id: u64,
    finished: bool,
) -> Running {
    let control = Arc::new(Control::default());
    control.finish.store(finished, Ordering::Relaxed);
    let theirs = control.clone();
    let spawned = std::thread::Builder::new()
        .name("trek-dictate-take".into())
        .spawn(move || {
            decode(&model, &rec, &theirs, &heard, &gauge);
            theirs.done.store(true, Ordering::Relaxed);
        });
    if spawned.is_err() {
        control.done.store(true, Ordering::Relaxed);
    }
    Running { id, control }
}

/// A take's thread: decode the recording as it grows, and the rest of it once the take ends.
fn decode(model: &Model, rec: &Shared, control: &Control, heard: &Sender<Heard>, gauge: &Gauge) {
    let fail = |why: String| {
        rec.stop();
        let _ = heard.try_send(Heard::Failed(say(&Problem::Transcribe(why))));
    };
    let mut decoder = match model.decoder() {
        Ok(decoder) => decoder,
        Err(e) => return fail(e),
    };
    let mut speech = Spoken::default();
    let mut text = Transcript::default();
    let mut language = Language::new(
        tongues::chosen().and_then(|tag| tongues::whisper_id(&tag)),
        trek_i18n::system_languages()
            .iter()
            .filter_map(|tag| tongues::whisper_id(tag))
            .collect(),
    );
    // Samples given to `speech`; where the last pass ended; the text last said.
    let mut fed = 0;
    let mut decoded = 0;
    let mut said = String::new();
    let mut last_pass: Option<Instant> = None;
    loop {
        if control.cancel.load(Ordering::Relaxed) {
            return;
        }
        let new = rec.since(fed);
        fed += new.len();
        speech.push(&new);

        // ✓, a minute with nothing said, or the microphone gone: the take ends with the rest
        // of it decoded.
        let lost = rec.lost();
        if control.finish.load(Ordering::Relaxed) || speech.over() || lost.is_some() {
            rec.stop();
            // The last packets in: the recording stops within one.
            let until = Instant::now() + Duration::from_millis(500);
            while !rec.stopped.load(Ordering::Relaxed) && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(10));
            }
            let new = rec.since(fed);
            fed += new.len();
            speech.push(&new);
            let last = pass(
                &mut decoder,
                rec,
                &mut text,
                &speech,
                &mut language,
                fed,
                true,
                control,
            );
            if control.cancel.load(Ordering::Relaxed) {
                return;
            }
            let _ = match (last, lost) {
                (Err(why), _) => heard.try_send(Heard::Failed(say(&Problem::Transcribe(why)))),
                // The words stay, and the composer says why it stopped.
                (Ok(_), Some(problem)) => {
                    let _ = heard.try_send(Heard::Partial(in_language(text.text(), &language)));
                    heard.try_send(Heard::Failed(say(&problem)))
                }
                // There was speech, and no pass made words of it: not the same as nothing said.
                (Ok(None), None) if text.text().is_empty() => {
                    heard.try_send(Heard::Failed(say(&Problem::Unmade)))
                }
                (Ok(_), None) => {
                    let known = language.best().and_then(whisper::language);
                    let text = super::transcript::finished(&text.text(), known);
                    heard.try_send(Heard::Final(in_language(text, &language)))
                }
            };
            return;
        }

        // The text as it comes: a pass when there's speech the last one didn't reach (the
        // first once there's a second of it: less is too little to make out, or to tell its
        // language by, and guessing that costs a pass of its own).
        let fresh = speech
            .heard()
            .is_some_and(|h| h.end > decoded && (last_pass.is_some() || h.len() >= FIRST));
        if fresh && last_pass.is_none_or(|at| at.elapsed() >= EVERY) {
            last_pass = Some(Instant::now());
            gauge.began();
            let passed = pass(
                &mut decoder,
                rec,
                &mut text,
                &speech,
                &mut language,
                fed,
                false,
                control,
            );
            gauge.ended();
            match passed {
                // Dropped: tried again a moment later, with more to go on.
                Ok(None) => {}
                Ok(Some(end)) => {
                    decoded = end;
                    let now = text.text();
                    if now != said {
                        said = now.clone();
                        gauge.told.store(true, Ordering::Relaxed);
                        let _ = heard.try_send(Heard::Partial(in_language(now, &language)));
                    }
                }
                // Stopped part of the way for ✓ or ✕: the top of the loop sees to it.
                Err(_)
                    if control.finish.load(Ordering::Relaxed)
                        || control.cancel.load(Ordering::Relaxed) => {}
                Err(why) => return fail(why),
            }
            continue;
        }
        std::thread::sleep(LOOK);
    }
}

/// `text` as heard in `language`: only English is written up (`crate::written`).
fn in_language(text: String, language: &Language) -> crate::Said {
    crate::Said {
        foreign: language.best().and_then(whisper::language) != Some("en"),
        ..text.into()
    }
}

/// One pass: decode what the transcript has open, given where speech was heard, and make it the
/// take's text. `last`: the take is over, so decode with care, and only ✕ stops it. Where the
/// pass ended (the recording's end when there was no speech to decode), or `None` where it went
/// round and round and counts for nothing.
#[allow(clippy::too_many_arguments)]
fn pass(
    decoder: &mut whisper::Decoder,
    rec: &Shared,
    text: &mut Transcript,
    speech: &Spoken,
    language: &mut Language,
    recorded: usize,
    last: bool,
    control: &Control,
) -> Result<Option<usize>, String> {
    let heard = speech.heard();
    let Some(window) = text.window(recorded, heard.as_ref()) else {
        return Ok(Some(recorded));
    };
    let sound = rec.slice(window.clone());
    let spoken = heard.map_or(0, |h| {
        h.end
            .min(window.end)
            .saturating_sub(h.start.max(window.start))
    });
    language.listen(spoken, last, || decoder.languages(&sound));
    let mut stop = vec![control.cancel.clone()];
    if !last {
        stop.push(control.finish.clone());
    }
    let tries = if last { &TRIES[..] } else { &[(0, false)] };
    let Some(decoded) = sensible(sound.len(), tries, |quiet, care| {
        let mut audio = vec![0.; quiet];
        audio.extend_from_slice(&sound);
        decoder.decode(Pass {
            audio: &audio,
            offset: window.start.saturating_sub(quiet),
            language: language.best(),
            last: care,
            stop: stop.clone(),
        })
    })?
    else {
        return Ok(None);
    };
    language.told(decoded.language);
    text.heard(window.clone(), decoded.segments);
    Ok(Some(window.end))
}

/// The first of `tries` over `samples` of sound that makes sense. One that went round and round
/// ("Use the chain rule to use the chain rule to …") counts for nothing: the text stays as it was
/// shown. Taken, it could settle into the take for good. Nor does a second try without a word, of
/// speech the first made too many of.
fn sensible(
    samples: usize,
    tries: &[(usize, bool)],
    mut decode: impl FnMut(usize, bool) -> Result<Decoded, String>,
) -> Result<Option<Decoded>, String> {
    let seconds = samples as f32 / audio::RATE as f32;
    for (again, &(quiet, care)) in tries.iter().enumerate() {
        let decoded = decode(quiet, care)?;
        if super::transcript::babbled(samples, &decoded.segments) {
            tracing::warn!(
                "dictation: a pass over {seconds:.1} s heard more words than anyone says; dropped"
            );
        } else if again > 0 && !super::transcript::worded(&decoded.segments) {
            tracing::warn!("dictation: another pass over {seconds:.1} s heard no words; dropped");
        } else {
            return Ok(Some(decoded));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    /// On a slow or busy computer the first pass may not be through by ✓: the words are waited
    /// for, not given up as "Nothing heard." after the 3 s that do where some are on screen.
    #[test]
    fn a_slow_last_pass_is_waited_for() {
        use super::{Gauge, LONGEST};
        use std::sync::atomic::Ordering::Relaxed;
        use std::time::{Duration, Instant};
        let gauge = Gauge::default();
        assert_eq!(
            gauge.grace(),
            LONGEST,
            "nothing told, so nothing to fall back on"
        );
        gauge.began();
        assert_eq!(gauge.grace(), LONGEST);
        gauge.ended();

        gauge.told.store(true, Relaxed);
        gauge.slowest.store(0, Relaxed);
        assert_eq!(gauge.grace(), Duration::from_secs(3));
        gauge.slowest.store(4_000, Relaxed);
        assert_eq!(gauge.grace(), Duration::from_millis(13_500));

        // The pass ✓ came in the middle of counts, while it runs and once it's stopped.
        let long_ago = Instant::now().checked_sub(Duration::from_secs(10));
        if long_ago.is_some() {
            *gauge.running.lock().unwrap() = long_ago;
            assert!(gauge.grace() >= Duration::from_millis(31_500));
            gauge.ended();
            assert!(gauge.running.lock().unwrap().is_none());
            assert!(gauge.grace() >= Duration::from_millis(31_500));
        }
        gauge.slowest.store(500_000, Relaxed);
        assert_eq!(gauge.grace(), LONGEST);
    }

    /// Whisper now and then says a sentence it heard right again and again. The take's last pass is
    /// then decoded another way, and only one that makes sense counts.
    #[test]
    fn a_last_pass_that_goes_round_and_round_is_decoded_another_way() {
        use super::{Decoded, TRIES, sensible, whisper};
        use crate::local::transcript::Segment;
        let samples = 12 * super::audio::RATE as usize;
        let heard = |times: usize| Decoded {
            segments: vec![Segment {
                span: 0..samples,
                text: " Read the notes and fix the test.".repeat(times),
            }],
            language: 0,
        };
        // Which tries were made, given how often each says the sentence.
        let made = |says: [usize; 3]| {
            let mut tried = vec![];
            let got = sensible(samples, &TRIES, |quiet, care| {
                tried.push((quiet, care));
                Ok(heard(says[tried.len() - 1]))
            });
            let words = got
                .unwrap()
                .map(|d: whisper::Decoded| d.segments[0].text.len());
            (tried, words.map(|n| n / heard(1).segments[0].text.len()))
        };
        assert_eq!(made([2, 0, 0]), (TRIES[..1].to_vec(), Some(2)));
        assert_eq!(made([40, 2, 0]), (TRIES[..2].to_vec(), Some(2)));
        assert_eq!(made([40, 40, 1]), (TRIES.to_vec(), Some(1)));
        assert_eq!(made([40, 40, 40]), (TRIES.to_vec(), None));
        // No words at first is a take with none; of speech that made too many, it's no answer.
        assert_eq!(made([0, 0, 0]), (TRIES[..1].to_vec(), Some(0)));
        assert_eq!(made([40, 0, 2]), (TRIES.to_vec(), Some(2)));
        assert_eq!(made([40, 0, 0]), (TRIES.to_vec(), None));
        // Whisper failing, or stopped by ✕, isn't tried again.
        let mut asked = 0;
        let failed = sensible(samples, &TRIES, |_, _| {
            asked += 1;
            Err("stopped".into())
        });
        assert!(failed.is_err() && asked == 1);
    }

    /// The system's speech synthesizer reads `words` into a WAV file at `wav` (22 kHz, so the
    /// resampler is in what reads it too): espeak-ng on Linux. False where there's none.
    #[cfg(target_os = "linux")]
    fn say_into(words: &str, wav: &std::path::Path) -> bool {
        std::process::Command::new("espeak-ng")
            .args(["-v", "en-us", "-s", "150", "-w"])
            .arg(wav)
            .arg(words)
            .status()
            .is_ok_and(|s| s.success())
    }

    #[cfg(windows)]
    fn say_into(words: &str, wav: &std::path::Path) -> bool {
        let say = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile('{}'); $s.Speak('{words}'); $s.Dispose()",
            wav.display()
        );
        let spoke = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &say])
            .status()
            .expect("Windows PowerShell");
        assert!(spoke.success(), "the speech synthesizer failed");
        true
    }

    /// `watch_video` is told why there's no transcript rather than getting a download: a folder
    /// without the model says the mic gets it.
    #[test]
    fn a_recording_without_the_model_says_where_to_get_it() {
        let empty = std::env::temp_dir().join(format!("trek-dictate-none-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&empty);
        let why = super::ready(&empty).unwrap_err();
        if super::can_run() {
            assert_eq!(
                why,
                format!(
                    "Trek's speech model isn't on {} yet: the mic in Trek's composer offers to download it (141 MB)",
                    trek_words::words().this_computer
                )
            );
        } else {
            assert!(why.contains("AVX2"), "{why}");
        }
        assert_eq!(
            crate::transcribe_wav(&empty, &empty.join("none.wav")).unwrap_err(),
            why,
            "nothing is read, or downloaded, before the model is there"
        );
        assert!(
            std::fs::read_dir(&empty).unwrap().next().is_none(),
            "and nothing is written"
        );
        let _ = std::fs::remove_dir_all(&empty);
    }

    /// A video's audio, as `watch_video` hands it over (a WAV file), transcribed on this computer with
    /// dictation's model, its phrases timed: where `TREK_DICTATION_DIR` (or `TREK_DATA_DIR`'s
    /// `dictation/`) has the model; otherwise it says so and passes.
    #[test]
    fn a_recording_is_transcribed_with_dictations_model() {
        let models = std::env::var_os("TREK_DICTATION_DIR")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let data = std::path::PathBuf::from(std::env::var_os("TREK_DATA_DIR")?);
                Some(data.join(super::model::FOLDER))
            })
            .filter(|dir| super::ready(dir).is_ok());
        let Some(models) = models else {
            eprintln!(
                "skipped: no speech model (set TREK_DICTATION_DIR, or TREK_DATA_DIR to a data folder with one)"
            );
            return;
        };
        let wav =
            std::env::temp_dir().join(format!("trek-dictate-video-{}.wav", std::process::id()));
        // espeak-ng's voice ends "build" as "built", so Linux says words it says clearly.
        let (said, words) = if cfg!(target_os = "linux") {
            (
                "The meeting starts at nine. Please read the project notes and fix the broken test.",
                ["meeting", "project", "notes", "test"],
            )
        } else {
            (
                "The meeting starts at nine. Bring the slides about the Windows build.",
                ["meeting", "slides", "windows", "build"],
            )
        };
        if !say_into(said, &wav) {
            eprintln!("skipped: no speech synthesizer (install espeak-ng)");
            return;
        }
        let started = std::time::Instant::now();
        let heard = crate::transcribe_wav(&models, &wav).expect("a transcript");
        let _ = std::fs::remove_file(&wav);
        eprintln!("transcribed in {:?}: {heard:?}", started.elapsed());
        let text: String = heard
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        for word in words {
            assert!(text.contains(word), "{word:?} in {text:?}");
        }
        // Whisper writes a spoken number as a figure ("at 9").
        assert!(text.contains('9') || text.contains("nine"), "{text:?}");
        assert!(
            heard
                .windows(2)
                .all(|w| w[0].start <= w[1].start && w[0].end <= w[1].end),
            "in order"
        );
        let last = heard.last().unwrap();
        assert!(
            last.end > 3. && last.end < 10.,
            "timed in seconds: {last:?}"
        );
    }

    /// A long take as a person makes one, through the live path itself (`decode`, with its passes
    /// about once a second, the open part settling past 20 s, and the last pass after ✓): the
    /// recording arrives in real time, as the microphone's would, and what was said comes out once.
    /// A mic test of the sort people do, "Hello?" three times with pauses, then sentences: the
    /// text must hold three, not more (a phrase settled and then heard again past its edge would
    /// repeat), and the sentences whole. Where `TREK_DICTATION_DIR` (or `TREK_DATA_DIR`'s
    /// `dictation/`) has the model; otherwise it says so and passes. About 35 s.
    #[cfg(windows)] // Its words, and their timing, are Windows' synthesizer's.
    #[test]
    fn a_long_take_says_each_phrase_once() {
        use super::{Control, Gauge, Shared, decode, model, ready, whisper};
        use crate::Heard;
        use std::sync::atomic::Ordering;
        let models = std::env::var_os("TREK_DICTATION_DIR")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let data = std::path::PathBuf::from(std::env::var_os("TREK_DATA_DIR")?);
                Some(data.join(model::FOLDER))
            })
            .filter(|dir| ready(dir).is_ok());
        let Some(models) = models else {
            eprintln!(
                "skipped: no speech model (set TREK_DICTATION_DIR, or TREK_DATA_DIR to a data folder with one)"
            );
            return;
        };
        // Windows' synthesizer, with the pauses a person leaves while waiting to see words.
        let wav =
            std::env::temp_dir().join(format!("trek-dictate-long-{}.wav", std::process::id()));
        let ssml = "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='en-US'>\
            Hello? <break time='2500ms'/> Hello? <break time='2500ms'/> Hello? <break time='3s'/> \
            Can you hear me? <break time='3s'/> I am testing the microphone in Trek, to see whether \
            my words come through properly. <break time='2500ms'/> The weather is lovely today, \
            and I would like a cup of coffee. <break time='2s'/></speak>";
        let say = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile('{}'); $s.SpeakSsml(\"{ssml}\"); $s.Dispose()",
            wav.display()
        );
        let spoke = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &say])
            .status()
            .expect("Windows PowerShell");
        assert!(spoke.success(), "the speech synthesizer failed");
        let sound = super::read_wav(&wav).expect("the synthesized take");
        let _ = std::fs::remove_file(&wav);
        let seconds = sound.len() as f32 / super::audio::RATE as f32;
        assert!(
            seconds > 22.,
            "long enough for the open part to settle: {seconds} s"
        );

        let model = whisper::load(&ready(&models).unwrap()).expect("the model loads");
        let rec = std::sync::Arc::new(Shared::default());
        let control = std::sync::Arc::new(Control::default());
        let (heard, said) = async_channel::unbounded();
        let take = std::thread::spawn({
            let (rec, control) = (rec.clone(), control.clone());
            move || decode(&model, &rec, &control, &heard, &Gauge::default())
        });
        // The microphone: 100 ms packets, in real time.
        let packet = super::audio::RATE as usize / 10;
        let started = std::time::Instant::now();
        for (i, chunk) in sound.chunks(packet).enumerate() {
            rec.audio.lock().unwrap().extend_from_slice(chunk);
            let due = std::time::Duration::from_millis(100 * (i as u64 + 1));
            std::thread::sleep(due.saturating_sub(started.elapsed()));
        }
        // ✓: the mic stops, and the last pass runs.
        rec.stop();
        rec.stopped.store(true, Ordering::Relaxed);
        control.finish.store(true, Ordering::Relaxed);
        let finished = std::time::Instant::now();
        take.join().unwrap();
        let mut partials = 0;
        let mut text = None;
        while let Ok(h) = said.try_recv() {
            match h {
                Heard::Partial(_) => partials += 1,
                Heard::Final(t) => text = Some(t.text),
                Heard::Failed(why) => panic!("the take failed: {why}"),
            }
        }
        let text = text.expect("the take's text");
        eprintln!(
            "{seconds:.1} s take, {partials} partial texts, the last pass {:?} after ✓: {text:?}",
            finished.elapsed()
        );
        let lower = text.to_lowercase();
        assert_eq!(lower.matches("hello").count(), 3, "{text:?}");
        assert_eq!(lower.matches("can you hear me").count(), 1, "{text:?}");
        for words in [
            "testing the microphone",
            "come through properly",
            "cup of coffee",
        ] {
            assert_eq!(
                lower.matches(words).count(),
                1,
                "{words:?} once in {text:?}"
            );
        }
        assert!(partials >= 5, "the text came as it was spoken: {partials}");
    }

    /// A sentence Whisper writes plainly when left to itself ("use the chain rule to find the
    /// derivative of sine of x squared", read slowly by Windows' synthesizer) comes back with
    /// its capital and full stop, as the Mac's recognizer writes it: a take as `dictate-file`
    /// runs one, ✓ at once and its last pass over all of it. Where `TREK_DICTATION_DIR` (or
    /// `TREK_DATA_DIR`'s `dictation/`) has the model; otherwise it says so and passes.
    #[cfg(windows)] // Its words, and their timing, are Windows' synthesizer's.
    #[test]
    fn a_take_comes_back_written_with_capitals_and_stops() {
        use super::{Control, Gauge, Shared, decode, model, ready, whisper};
        use crate::Heard;
        use std::sync::atomic::Ordering;
        let models = std::env::var_os("TREK_DICTATION_DIR")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let data = std::path::PathBuf::from(std::env::var_os("TREK_DATA_DIR")?);
                Some(data.join(model::FOLDER))
            })
            .filter(|dir| ready(dir).is_ok());
        let Some(models) = models else {
            eprintln!(
                "skipped: no speech model (set TREK_DICTATION_DIR, or TREK_DATA_DIR to a data folder with one)"
            );
            return;
        };
        let wav =
            std::env::temp_dir().join(format!("trek-dictate-plain-{}.wav", std::process::id()));
        let say = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = -1; $s.SetOutputToWaveFile('{}'); $s.Speak('Use the chain rule to find the derivative of sine of x squared.'); $s.Dispose()",
            wav.display()
        );
        let spoke = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &say])
            .status()
            .expect("Windows PowerShell");
        assert!(spoke.success(), "the speech synthesizer failed");
        let sound = super::read_wav(&wav).expect("the synthesized take");
        let _ = std::fs::remove_file(&wav);

        let model = whisper::load(&ready(&models).unwrap()).expect("the model loads");
        let written = "Use the chain rule to find the derivative of sine of x squared.";
        let said = |heard: async_channel::Receiver<Heard>| {
            let (mut partials, mut text) = (vec![], None);
            while let Ok(h) = heard.try_recv() {
                match h {
                    Heard::Final(t) => text = Some(t.text),
                    Heard::Partial(t) => partials.push(t.text),
                    Heard::Failed(why) => panic!("the take failed: {why}"),
                }
            }
            (partials, text.expect("the take's text"))
        };

        // ✓ at once, as `dictate-file` runs a take: its last pass over all of it.
        let rec = Shared::recorded(sound.clone());
        let control = Control::default();
        control.finish.store(true, Ordering::Relaxed);
        let (heard, words) = async_channel::unbounded();
        decode(&model, &rec, &control, &heard, &Gauge::default());
        let (_, text) = said(words);
        eprintln!("heard {text:?}");
        assert_eq!(text, written, "written as the Mac writes it");

        // As spoken into the microphone (100 ms packets, in real time), then ✓: the words that
        // show as they come are written too, and so is the take.
        let rec = std::sync::Arc::new(Shared::default());
        let control = std::sync::Arc::new(Control::default());
        let (heard, words) = async_channel::unbounded();
        let take = std::thread::spawn({
            let (rec, control) = (rec.clone(), control.clone());
            move || decode(&model, &rec, &control, &heard, &Gauge::default())
        });
        let packet = super::audio::RATE as usize / 10;
        let started = std::time::Instant::now();
        let quiet = vec![0.; super::audio::RATE as usize];
        for (i, chunk) in sound.chunks(packet).chain(quiet.chunks(packet)).enumerate() {
            rec.audio.lock().unwrap().extend_from_slice(chunk);
            let due = std::time::Duration::from_millis(100 * (i as u64 + 1));
            std::thread::sleep(due.saturating_sub(started.elapsed()));
        }
        rec.stop();
        rec.stopped.store(true, Ordering::Relaxed);
        control.finish.store(true, Ordering::Relaxed);
        take.join().unwrap();
        let (partials, text) = said(words);
        eprintln!("as it came {partials:?}, then {text:?}");
        assert!(!partials.is_empty(), "words showed as they came");
        // As they came, never more words than were said: prompted, a quick pass over the first
        // second went round and round ("Use the chain rule to use the chain rule to …").
        let said_words = written.split_whitespace().count();
        for p in &partials {
            assert!(
                p.split_whitespace().count() <= said_words,
                "more words than were said: {p:?}"
            );
        }
        assert_eq!(text, written);
    }

    /// A spoken sentence through the whole of the engine but the microphone: Windows' speech
    /// synthesizer reads "Trek can now take dictation on Windows" into a WAV file (22 kHz, so the
    /// resampler is in it too), and the take's last pass, as ✓ runs it, must hear those words.
    ///
    /// It needs the speech model, and runs only where there is one (otherwise it says so and
    /// passes): `TREK_DICTATE_MODEL` names the file, or Trek's isolated data folder
    /// (`TREK_DATA_DIR`) has it in `dictation/`, where the isolated app's mic downloads it.
    #[cfg(windows)] // Its words, and their timing, are Windows' synthesizer's.
    #[test]
    fn a_spoken_sentence_is_heard() {
        use super::super::transcript::{Language, Transcript};
        use super::super::voice::Spoken;
        use super::{audio, model, whisper};
        let found = std::env::var_os("TREK_DICTATE_MODEL")
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let data = std::path::PathBuf::from(std::env::var_os("TREK_DATA_DIR")?);
                Some(data.join(model::FOLDER).join(model::BASE.file))
            })
            .filter(|p| p.is_file());
        let Some(path) = found else {
            eprintln!(
                "skipped: no speech model (set TREK_DICTATE_MODEL to a ggml model, or TREK_DATA_DIR to a data folder with one)"
            );
            return;
        };
        if !whisper::can_run() {
            eprintln!("skipped: this processor can't run whisper.cpp");
            return;
        }

        let wav = std::env::temp_dir().join(format!("trek-dictate-{}.wav", std::process::id()));
        let say = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.SetOutputToWaveFile('{}'); $s.Speak('Trek can now take dictation on Windows'); $s.Dispose()",
            wav.display()
        );
        let spoke = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &say])
            .status()
            .expect("Windows PowerShell");
        assert!(spoke.success(), "the speech synthesizer failed");
        let bytes = std::fs::read(&wav).expect("the synthesized WAV");
        let _ = std::fs::remove_file(&wav);
        let (format, data) = audio::wav(&bytes).expect("a WAV the engine reads");
        let mut mono = Vec::new();
        audio::mono(data, format, &mut mono);
        let mut sound = Vec::new();
        audio::Resampler::new(format.rate).push(&mono, &mut sound);
        // A breath of silence after it, as a take has before ✓.
        sound.extend(std::iter::repeat_n(0., audio::RATE as usize / 2));

        let loading = std::time::Instant::now();
        let model = whisper::load(&path).expect("the model loads");
        let loaded = loading.elapsed();
        let mut decoder = model.decoder().expect("a decoder");
        let rec = super::Shared::recorded(sound.clone());
        let mut speech = Spoken::default();
        speech.push(&sound);
        assert!(speech.heard().is_some(), "the voice is heard as speech");
        let control = super::Control::default();
        let mut language = Language::default();
        // A pass as the text comes, then the last one, as a take runs them.
        let mut text = Transcript::default();
        let partial = std::time::Instant::now();
        super::pass(
            &mut decoder,
            &rec,
            &mut text,
            &speech,
            &mut language,
            sound.len(),
            false,
            &control,
        )
        .expect("a pass");
        let partial = partial.elapsed();
        let as_it_came = text.text();
        let last = std::time::Instant::now();
        super::pass(
            &mut decoder,
            &rec,
            &mut text,
            &speech,
            &mut language,
            sound.len(),
            true,
            &control,
        )
        .expect("the last pass");
        let last = last.elapsed();
        let heard = text.text();
        eprintln!(
            "model loaded in {loaded:?}; {:.1} s of speech: a pass in {partial:?} ({as_it_came:?}), the last in {last:?} ({heard:?}), {} threads",
            sound.len() as f32 / audio::RATE as f32,
            whisper::threads()
        );
        let words: Vec<String> = heard
            .split_whitespace()
            .map(|w| {
                w.chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect::<String>()
                    .to_lowercase()
            })
            .collect();
        assert_eq!(
            words,
            ["trek", "can", "now", "take", "dictation", "on", "windows"],
            "{heard:?}"
        );
        assert_eq!(
            language.kept().and_then(whisper::language),
            Some("en"),
            "the language is kept from the first pass"
        );

        // A quick pass over a second of it leaves a guess its whole window (the "Trek:" change in
        // whisper.cpp): with what such a pass looks at, plain English came back as Latvian.
        let fresh = model.decoder().expect("a decoder").languages(&sound);
        let quick = whisper::Pass {
            audio: &sound[..audio::RATE as usize],
            offset: 0,
            language: Some(0),
            last: false,
            stop: vec![],
        };
        decoder.decode(quick).expect("a quick pass");
        let after = decoder.languages(&sound).expect("a guess");
        for (id, (a, b)) in fresh.expect("a guess").iter().zip(&after).enumerate() {
            assert!((a - b).abs() < 0.001, "language {id}: {a} fresh, {b} after");
        }
    }
}
