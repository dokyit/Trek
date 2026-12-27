//! A take heard by Apple's newer recognizers (macOS 26 and later), through the helper that runs
//! them (helper/main.swift: they have no interface but Swift's). Trek records; the sound goes to
//! the helper as it comes, and what its two recognizers make of it comes back and is put
//! together (`crate::fuse`), with the pauses found in the sound (`crate::said::Pauses`).
//!
//! The helper is started before it's needed (`warm`: the pointer reaching the mic) and stays for
//! a few minutes after a take, so a take's first words don't wait for the models. A take started
//! before it's ready loses nothing: its sound is kept, and goes to the helper once it is.
//!
//! Where the helper can't do it (an older macOS, a language whose model isn't on this Mac yet,
//! a helper that ended), the take goes on with the recognizer Trek used before, from its first
//! sound: `Fallback`.

use crate::fuse::{Fusion, align};
use crate::names::Names;
use crate::said::{Pauses, Word, with_pauses};
use crate::{Heard, Said};
use async_channel::Sender;
use std::io::{BufRead as _, BufReader, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

pub const SOURCE: &str = include_str!("../helper/main.swift");
/// The bundled helper's name, next to Trek's executable.
pub const BUNDLED: &str = "trek-dictate-helper";
/// How long ✓ waits for a helper that has said nothing at all before the fallback hears the
/// take instead: this, and a tenth of the take, which it may only now be getting through.
const SILENT: Duration = Duration::from_millis(2500);
/// How long ✓ waits for the last words of a helper that has been heard from, again with a tenth
/// of the take. One given up on after this is ended: the next take gets a new one.
const SETTLING: Duration = Duration::from_millis(4500);
/// The longest ✓ waits, whatever the take.
const LONGEST: Duration = Duration::from_secs(120);

/// What the recognizer Trek used before does with a take handed to it part of the way.
pub trait Fallback: Send {
    fn sound(&self, samples: &[f32]);
    /// The sound is over: its text follows by itself.
    fn end(&self);
}

/// Makes the fallback when it's needed.
pub type MakeFallback = Box<dyn FnOnce() -> Option<Box<dyn Fallback>> + Send>;

enum Msg {
    Sound(Vec<f32>),
    Finish,
    Cancel,
    Helper(Event),
}

/// A line from the helper.
#[derive(Debug, PartialEq)]
enum Event {
    Heard {
        writer: bool,
        last: bool,
        text: String,
        words: Vec<Word>,
    },
    Done,
    Failed(String),
    /// The helper is gone.
    Gone,
}

/// Whether the helper can be used, as far as is known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Unknown,
    /// Never on this Mac: its macOS is too old, or there's no helper.
    Never,
}

struct Shared {
    link: Option<Link>,
    state: State,
    /// Languages the recognizers don't know.
    unknown: Vec<String>,
    /// The helper's file, once found.
    path: Option<PathBuf>,
    finding: bool,
}

static SHARED: Mutex<Shared> = Mutex::new(Shared::new());

impl Shared {
    const fn new() -> Shared {
        Shared {
            link: None,
            state: State::Unknown,
            unknown: Vec::new(),
            path: None,
            finding: false,
        }
    }

    /// What the helper says of this Mac holds until Trek ends, so a helper that can't be used
    /// isn't started again with each look at the mic.
    fn learn(&mut self, state: &str, locale: Option<&str>) {
        match state {
            "old" | "none" | "unavailable" => self.state = State::Never,
            "language" => self.unknown.extend(locale.map(str::to_string)),
            _ => {}
        }
    }

    fn cannot(&self, locale: &str) -> bool {
        self.state == State::Never || self.unknown.iter().any(|l| l == locale)
    }

    /// End the helper `id` names, if it's still the one: it stopped answering.
    fn end(&mut self, id: u64) {
        if self.link.as_ref().is_some_and(|l| l.id == id)
            && let Some(mut link) = self.link.take()
        {
            let _ = link.child.kill();
            let _ = link.child.wait();
        }
    }
}

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who hears the helper's lines: the take open now.
type Listener = Arc<Mutex<Option<(u64, mpsc::Sender<Msg>)>>>;

/// The running helper.
struct Link {
    id: u64,
    child: Child,
    /// Frames for its stdin, written by a thread of its own: a helper busy loading its models
    /// must not hold up whoever sends.
    frames: mpsc::Sender<Vec<u8>>,
    listener: Listener,
}

impl Link {
    fn start(path: &Path) -> std::io::Result<Link> {
        let mut child = Command::new(path) // spawn: macOS only, no trek-core here
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(std::io::Error::other("the helper has no pipes"));
        };
        let (frames, queue) = mpsc::channel::<Vec<u8>>();
        std::thread::Builder::new()
            .name("trek-dictate-send".into())
            .spawn(move || {
                for frame in queue {
                    if stdin
                        .write_all(&frame)
                        .and_then(|()| stdin.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        let listener: Listener = Arc::default();
        let theirs = listener.clone();
        std::thread::Builder::new()
            .name("trek-dictate-hear".into())
            .spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    match parse(&line) {
                        Some(Line::State(state, locale)) => {
                            shared().learn(&state, locale.as_deref());
                        }
                        Some(Line::Take(id, event)) => {
                            let to = theirs.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some((take, tx)) = to.as_ref()
                                && *take == id
                            {
                                let _ = tx.send(Msg::Helper(event));
                            }
                        }
                        _ => {}
                    }
                }
                let to = theirs.lock().unwrap_or_else(|e| e.into_inner()).take();
                if let Some((_, tx)) = to {
                    let _ = tx.send(Msg::Helper(Event::Gone));
                }
            })?;
        Ok(Link {
            id: LINKS.fetch_add(1, Ordering::Relaxed),
            child,
            frames,
            listener,
        })
    }

    fn send(&self, kind: u8, body: &[u8]) {
        let _ = self.frames.send(frame(kind, body));
    }

    fn ended(&mut self) -> bool {
        !matches!(self.child.try_wait(), Ok(None))
    }
}

/// A frame as the helper reads it: its kind, its length and its bytes.
fn frame(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len() + 5);
    out.push(kind);
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

enum Line {
    /// How it stands with the recognizers, or with one language.
    State(String, Option<String>),
    Take(u64, Event),
}

fn parse(line: &str) -> Option<Line> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let id = v["id"].as_u64();
    let event = match v["event"].as_str()? {
        "status" => {
            let locale = v["locale"].as_str().map(str::to_string);
            return Some(Line::State(v["state"].as_str()?.to_string(), locale));
        }
        "done" => Event::Done,
        "failed" => Event::Failed(v["message"].as_str().unwrap_or_default().to_string()),
        "heard" => {
            let text = v["text"].as_str()?.to_string();
            let words: Vec<Word> = v["words"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|w| {
                    Some(Word {
                        text: w[0].as_str()?.to_string(),
                        start: w[1].as_f64()? as f32,
                        end: w[2].as_f64()? as f32,
                    })
                })
                .collect();
            let last = v["final"] == true;
            Event::Heard {
                writer: v["by"] == "writer",
                last,
                words: if last { complete(&text, words) } else { words },
                text,
            }
        }
        _ => return None,
    };
    Some(Line::Take(id?, event))
}

/// The words of a final result, all of them: a recognizer may not say when one was heard, and
/// that one is in its text only. Such a word goes between the ones around it.
fn complete(text: &str, words: Vec<Word>) -> Vec<Word> {
    let bare = |s: &str| -> String { s.chars().filter(|c| !c.is_whitespace()).collect() };
    if bare(text) == words.iter().map(|w| bare(&w.text)).collect::<String>() {
        return words;
    }
    let mut all: Vec<Word> = text
        .split_whitespace()
        .map(|t| Word {
            text: format!(" {t}"),
            start: f32::NAN,
            end: f32::NAN,
        })
        .collect();
    for (a, b) in align(&all, &words) {
        (all[a].start, all[a].end) = (words[b].start, words[b].end);
    }
    let mut at = words.first().map_or(0., |w| w.start);
    for i in 0..all.len() {
        if all[i].start.is_nan() {
            let next = all[i..].iter().map(|w| w.start).find(|s| !s.is_nan());
            (all[i].start, all[i].end) = (at, next.unwrap_or(at).max(at));
        }
        at = all[i].end;
    }
    all
}

/// The helper's file: bundled beside Trek, else built once into Trek's data folder where there's
/// a Swift compiler (a Trek run from source). Blocking the first time.
fn find() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundled = exe.parent()?.join(BUNDLED);
    if bundled.exists() {
        return Some(bundled);
    }
    let stamp = {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        SOURCE.hash(&mut h);
        h.finish()
    };
    let bin = crate::data_dir()?.join("bin");
    let out = bin.join(format!("{BUNDLED}-{stamp:016x}"));
    if !out.exists() {
        std::fs::create_dir_all(&bin).ok()?;
        build(&out, None).ok()?;
    }
    Some(out)
}

/// Compile the helper to `out` (also what bundling does). It needs an SDK with the recognizers
/// (macOS 26); with an older one it compiles to a helper that says so, and Trek dictates as it
/// did. `developer`: the Xcode to compile with (its `Contents/Developer`), else the selected one.
pub fn build(out: &Path, developer: Option<&Path>) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("trek-dictate-build-{}", std::process::id()));
    let failed = |e: std::io::Error| format!("Couldn't build the dictation helper: {e}");
    std::fs::create_dir_all(&tmp).map_err(failed)?;
    let main = tmp.join("main.swift");
    std::fs::write(&main, SOURCE).map_err(failed)?;
    let arch = if cfg!(target_arch = "x86_64") {
        "x86_64"
    } else {
        "arm64"
    };
    let mut xcrun = Command::new("/usr/bin/xcrun");
    if let Some(dir) = developer {
        xcrun.env("DEVELOPER_DIR", dir);
    }
    let result = xcrun
        .args(["--sdk", "macosx", "swiftc", "-O", "-suppress-warnings"])
        .args(["-target", &format!("{arch}-apple-macos13.0")])
        .arg(&main)
        .arg("-o")
        .arg(out)
        .output();
    let _ = std::fs::remove_dir_all(&tmp);
    let result = result.map_err(failed)?;
    if result.status.success() {
        return Ok(());
    }
    let err = String::from_utf8_lossy(&result.stderr);
    let line = err.lines().find(|l| l.contains("error:"));
    Err(format!(
        "Couldn't build the dictation helper: {}",
        line.unwrap_or("swiftc failed").trim()
    ))
}

/// Whether the helper at `path` was built with the recognizers: `false` for one that could never
/// run them on any Mac.
pub fn knows_the_recognizers(path: &Path) -> bool {
    Command::new(path) // spawn: macOS only, no trek-core here
        .arg("--probe")
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|o| !String::from_utf8_lossy(&o.stdout).contains(r#""none""#))
}

/// Start the helper, unless it's running, and have it load the models for `locale`, where they're
/// on this Mac: the next take starts at once. Returns at once itself, and fetches nothing.
pub fn warm(locale: &str) {
    let locale = locale.to_string();
    {
        let mut s = shared();
        if s.cannot(&locale) || s.finding {
            return;
        }
        if s.path.is_none() {
            s.finding = true;
            drop(s);
            let spawned = std::thread::Builder::new()
                .name("trek-dictate-find".into())
                .spawn(move || {
                    let found = find();
                    {
                        let mut s = shared();
                        s.finding = false;
                        if found.is_none() {
                            s.state = State::Never;
                        }
                        s.path = found;
                    }
                    if shared().path.is_some() {
                        warm(&locale);
                    }
                });
            if spawned.is_err() {
                shared().finding = false;
            }
            return;
        }
    }
    let mut s = shared();
    if s.link.as_mut().is_some_and(|l| !l.ended()) {
        return;
    }
    if linked(&mut s) {
        let body = serde_json::json!({ "locale": locale }).to_string();
        if let Some(link) = &s.link {
            link.send(b'W', body.as_bytes());
        }
    }
}

/// The helper is running, started now if it can be.
fn linked(s: &mut Shared) -> bool {
    if s.state == State::Never {
        return false;
    }
    if s.link.as_mut().is_some_and(|l| !l.ended()) {
        return true;
    }
    if s.path.is_none() {
        // Bundled, it's a look at one folder; building it waits for `warm`.
        s.path = std::env::current_exe()
            .ok()
            .and_then(|e| Some(e.parent()?.join(BUNDLED)))
            .filter(|p| p.exists());
    }
    s.link = s.path.as_deref().and_then(|p| Link::start(p).ok());
    s.link.is_some()
}

/// One take, as the microphone feeds it. Dropping it gives the take up.
#[derive(Clone)]
pub struct Take {
    to: mpsc::Sender<Msg>,
    told: Arc<Told>,
}

/// How much a take has said, and whether anything has been made of it.
struct Told {
    rate: f64,
    samples: AtomicU64,
    heard: AtomicBool,
}

impl Told {
    fn new(rate: f64) -> Arc<Told> {
        Arc::new(Told {
            rate,
            samples: AtomicU64::new(0),
            heard: AtomicBool::new(false),
        })
    }

    fn length(&self) -> Duration {
        let samples = self.samples.load(Ordering::Relaxed) as f64;
        Duration::from_secs_f64(samples / self.rate.max(1.)).min(LONGEST)
    }

    /// How long ✓ waits for a helper that has said nothing.
    fn silent(&self) -> Duration {
        SILENT + self.length() / 10
    }

    /// How long ✓ waits for the take's text in all. Where nothing has come yet, there's time for
    /// the fallback to hear the whole of it.
    fn grace(&self) -> Duration {
        let length = self.length();
        if self.heard.load(Ordering::Relaxed) {
            SETTLING + length / 10
        } else {
            (self.silent() + SETTLING + length).min(LONGEST)
        }
    }
}

impl Take {
    pub fn grace(&self) -> Duration {
        self.told.grace()
    }
    /// The microphone's sound, one channel.
    pub fn sound(&self, samples: Vec<f32>) {
        self.told
            .samples
            .fetch_add(samples.len() as u64, Ordering::Relaxed);
        let _ = self.to.send(Msg::Sound(samples));
    }
    /// ✓: the take's text follows.
    pub fn finish(&self) {
        let _ = self.to.send(Msg::Finish);
    }
    pub fn cancel(&self) {
        let _ = self.to.send(Msg::Cancel);
    }
}

static TAKES: AtomicU64 = AtomicU64::new(1);
static LINKS: AtomicU64 = AtomicU64::new(1);

/// Open a take of sound at `rate`: what it hears goes to `heard`. `None` where the helper can't
/// run here, and the fallback should be used from the start.
pub fn open(
    locale: &str,
    rate: f64,
    names: Arc<Names>,
    heard: Sender<Heard>,
    fallback: MakeFallback,
) -> Option<Take> {
    let id = TAKES.fetch_add(1, Ordering::Relaxed);
    let (to, inbox) = mpsc::channel();
    let (link, frames, listener) = {
        let mut s = shared();
        if s.cannot(locale) || !linked(&mut s) {
            return None;
        }
        let link = s.link.as_ref()?;
        (link.id, link.frames.clone(), link.listener.clone())
    };
    let told = Told::new(rate);
    *listener.lock().unwrap_or_else(|e| e.into_inner()) = Some((id, to.clone()));
    let start = serde_json::json!({
        "id": id, "locale": locale, "rate": rate, "names": names.hints(),
    });
    let _ = frames.send(frame(b'S', start.to_string().as_bytes()));
    let running = Running {
        link,
        frames,
        heard,
        names,
        told: told.clone(),
        english: locale.starts_with("en"),
        pauses: Pauses::new(rate),
        fusion: Fusion::default(),
        said: String::new(),
        fallback: Some(fallback),
        kept: Some(Vec::new()),
        old: None,
        finished: None,
    };
    std::thread::Builder::new()
        .name("trek-dictate-take".into())
        .spawn(move || running.run(inbox))
        .ok()?;
    Some(Take { to, told })
}

/// A take's thread.
struct Running {
    /// Which helper (`Link::id`).
    link: u64,
    frames: mpsc::Sender<Vec<u8>>,
    heard: Sender<Heard>,
    names: Arc<Names>,
    told: Arc<Told>,
    english: bool,
    pauses: Pauses,
    fusion: Fusion,
    /// The text last sent.
    said: String,
    fallback: Option<MakeFallback>,
    /// The take's sound, until the helper has shown it's hearing it.
    kept: Option<Vec<f32>>,
    /// The fallback, once it has the take.
    old: Option<Box<dyn Fallback>>,
    finished: Option<Instant>,
}

impl Running {
    fn run(mut self, inbox: mpsc::Receiver<Msg>) {
        loop {
            // After ✓, a helper that never said anything isn't waited on for long.
            let wait = match self.finished {
                Some(at) if self.kept.is_some() && self.old.is_none() => {
                    self.told.silent().saturating_sub(at.elapsed())
                }
                _ => Duration::from_secs(3600),
            };
            match inbox.recv_timeout(wait) {
                Ok(Msg::Sound(samples)) => self.sound(samples),
                Ok(Msg::Finish) => {
                    self.finished = Some(Instant::now());
                    match &self.old {
                        Some(old) => old.end(),
                        None => self.send(b'F', &[]),
                    }
                }
                Ok(Msg::Cancel) => {
                    if self.old.is_none() {
                        self.send(b'X', &[]);
                        // Given up on, long after ✓: whatever holds it up, the next take
                        // mustn't wait on it too.
                        if self.finished.is_some_and(|at| at.elapsed() >= SETTLING) {
                            shared().end(self.link);
                        }
                    }
                    return;
                }
                Ok(Msg::Helper(event)) if self.old.is_none() => {
                    if self.event(event) {
                        return;
                    }
                }
                Ok(Msg::Helper(_)) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if self.finished.is_some() && self.old.is_none() {
                        shared().end(self.link);
                        if !self.fall_back() {
                            return self.fail(trek_i18n::said!("dictation-recognizer-silent"));
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.send(b'X', &[]);
                    return;
                }
            }
        }
    }

    fn send(&self, kind: u8, body: &[u8]) {
        let _ = self.frames.send(frame(kind, body));
    }

    fn fail(&self, why: trek_i18n::Said) {
        let _ = self.heard.try_send(Heard::Failed(why));
    }

    fn sound(&mut self, samples: Vec<f32>) {
        if let Some(old) = &self.old {
            return old.sound(&samples);
        }
        self.pauses.push(&samples);
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        self.send(b'A', &bytes);
        if let Some(kept) = &mut self.kept {
            kept.extend(samples);
        }
    }

    /// Something from the helper; whether the take is over.
    fn event(&mut self, event: Event) -> bool {
        match event {
            Event::Heard {
                writer,
                last,
                text,
                words,
            } => {
                self.kept = None;
                self.told.heard.store(true, Ordering::Relaxed);
                match (writer, last) {
                    (true, true) => self.fusion.writer(words),
                    (true, false) => return false,
                    (false, true) => self.fusion.spotter(words),
                    (false, false) => self.fusion.guess(&text),
                }
                let said = self.so_far(false);
                if said.text != self.said {
                    self.said.clone_from(&said.text);
                    let _ = self.heard.try_send(Heard::Partial(said));
                }
                false
            }
            Event::Done => {
                let _ = self.heard.try_send(Heard::Final(self.so_far(true)));
                true
            }
            Event::Failed(why) => {
                if self.fall_back() {
                    return false;
                }
                self.fail(why.into());
                true
            }
            Event::Gone => {
                if self.fall_back() {
                    return false;
                }
                self.fail(trek_i18n::said!("dictation-recognizer-stopped"));
                true
            }
        }
    }

    fn so_far(&self, last: bool) -> Said {
        let words = self.fusion.words(&self.names, last);
        Said {
            foreign: !self.english,
            ..with_pauses(&words, &self.pauses.found())
        }
    }

    /// Give the take to the recognizer Trek used before, from its first sound. `false` where it
    /// can't be: the helper had heard some of it already, or there's none.
    fn fall_back(&mut self) -> bool {
        let Some(kept) = self.kept.take() else {
            return false;
        };
        let Some(old) = self.fallback.take().and_then(|make| make()) else {
            return false;
        };
        self.send(b'X', &[]);
        old.sound(&kept);
        if self.finished.is_some() {
            old.end();
        }
        self.old = Some(old);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_from_the_helper_is_read() {
        let Some(Line::Take(
            7,
            Event::Heard {
                writer,
                last,
                text,
                words,
            },
        )) = parse(
            r#"{"by":"writer","event":"heard","final":true,"id":7,"text":"Open it.","words":[["Open",0.1,0.4],[" it.",0.4,0.6]]}"#,
        )
        else {
            panic!("not read");
        };
        assert!(writer && last);
        assert_eq!(text, "Open it.");
        assert_eq!(words[1].text, " it.");
        assert!(
            matches!(parse(r#"{"event":"status","state":"old"}"#), Some(Line::State(s, None)) if s == "old")
        );
        assert!(parse("not json").is_none());
        assert!(parse(r#"{"event":"heard","text":"x"}"#).is_none(), "whose?");
    }

    #[test]
    fn a_frame_carries_its_length() {
        assert_eq!(frame(b'F', &[]), [b'F', 0, 0, 0, 0]);
        assert_eq!(frame(b'A', &[1, 2]), [b'A', 2, 0, 0, 0, 1, 2]);
    }

    struct Old(mpsc::Sender<String>);
    impl Fallback for Old {
        fn sound(&self, samples: &[f32]) {
            let _ = self.0.send(format!("sound {}", samples.len()));
        }
        fn end(&self) {
            let _ = self.0.send("end".into());
        }
    }

    fn take(fallback: MakeFallback) -> (Running, async_channel::Receiver<Heard>) {
        let (heard, results) = async_channel::unbounded();
        let running = Running {
            link: 0,
            frames: mpsc::channel().0,
            heard,
            names: Arc::default(),
            told: Told::new(16_000.),
            english: true,
            pauses: Pauses::new(16_000.),
            fusion: Fusion::default(),
            said: String::new(),
            fallback: Some(fallback),
            kept: Some(Vec::new()),
            old: None,
            finished: None,
        };
        (running, results)
    }

    /// A model that isn't on this Mac: what was said before that was known isn't lost.
    #[test]
    fn a_take_the_helper_cannot_hear_goes_to_the_old_recognizer_from_its_start() {
        let (seen, log) = mpsc::channel();
        let (running, _results) = take(Box::new(move || Some(Box::new(Old(seen)) as _)));
        let (to, inbox) = mpsc::channel();
        for msg in [
            Msg::Sound(vec![0.; 100]),
            Msg::Sound(vec![0.; 50]),
            Msg::Helper(Event::Failed("no model".into())),
            Msg::Sound(vec![0.; 30]),
            Msg::Finish,
            Msg::Cancel,
        ] {
            to.send(msg).unwrap();
        }
        running.run(inbox);
        assert_eq!(
            log.iter().collect::<Vec<_>>(),
            ["sound 150", "sound 30", "end"]
        );
    }

    /// ✓ waits longer for a longer take: the older recognizer may have all of it to hear.
    #[test]
    fn the_wait_for_the_last_words_grows_with_the_take() {
        let told = Told::new(16_000.);
        let quick = told.grace();
        told.samples.store(16_000 * 60, Ordering::Relaxed);
        assert_eq!(told.silent(), SILENT + Duration::from_secs(6));
        assert!(told.grace() >= quick + Duration::from_secs(60));
        told.heard.store(true, Ordering::Relaxed);
        assert_eq!(told.grace(), SETTLING + Duration::from_secs(6));
        told.heard.store(false, Ordering::Relaxed);
        told.samples.store(16_000 * 3600, Ordering::Relaxed);
        assert_eq!(told.grace(), LONGEST);
    }

    #[test]
    fn a_take_nothing_answers_goes_to_the_old_recognizer() {
        let (seen, log) = mpsc::channel();
        let (mut running, _results) = take(Box::new(move || Some(Box::new(Old(seen)) as _)));
        running.sound(vec![0.; 100]);
        running.finished = Instant::now().checked_sub(SILENT);
        let (to, inbox) = mpsc::channel();
        let run = std::thread::spawn(move || running.run(inbox));
        let next = || log.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!([next(), next()], ["sound 100", "end"]);
        to.send(Msg::Cancel).unwrap();
        run.join().unwrap();
    }

    #[test]
    fn a_helper_that_cannot_be_used_is_not_started_again() {
        for state in ["old", "none", "unavailable"] {
            let mut s = Shared::new();
            s.path = Some("/bin/cat".into());
            s.learn("ready", None);
            assert!(!s.cannot("en-US"));
            s.learn(state, None);
            assert!(s.cannot("en-US") && !linked(&mut s), "{state}");
        }
        let mut s = Shared::new();
        s.learn("language", Some("cy-GB"));
        assert!(s.cannot("cy-GB") && !s.cannot("en-US"));
        s.learn("missing", Some("de-DE"));
        assert!(!s.cannot("de-DE"), "it may be fetched");
    }

    #[test]
    fn a_helper_that_stopped_answering_is_ended() {
        let mut s = Shared::new();
        // It reads what it's sent and says nothing a helper would.
        s.path = Some("/bin/cat".into());
        assert!(linked(&mut s));
        let id = s.link.as_ref().unwrap().id;
        s.end(id + 1);
        assert!(s.link.as_mut().is_some_and(|l| !l.ended()), "another one");
        s.end(id);
        assert!(s.link.is_none());
    }

    /// A word whose time the recognizer doesn't say is still a word of the take.
    #[test]
    fn a_word_without_a_time_stays() {
        let Some(Line::Take(_, Event::Heard { words, .. })) = parse(
            r#"{"by":"writer","event":"heard","final":true,"id":7,"text":"Please open the file now.","words":[[" open",0.4,0.6],[" the",0.6,0.7],[" now",1.2,1.5]]}"#,
        ) else {
            panic!("not read");
        };
        let said: Vec<_> = words.iter().map(|w| w.text.trim()).collect();
        assert_eq!(said, ["Please", "open", "the", "file", "now."]);
        assert!(words.is_sorted_by(|a, b| a.start <= b.start && a.end <= b.end));
        assert_eq!((words[3].start, words[3].end), (0.7, 1.2));
        assert_eq!((words[4].start, words[4].end), (1.2, 1.5));
        let none = complete("Open it.", Vec::new());
        assert_eq!(with_pauses(&none, &[]).text, "Open it.");
    }

    #[test]
    fn a_helper_that_ends_part_of_the_way_says_so() {
        let (running, results) = take(Box::new(|| None));
        let (to, inbox) = mpsc::channel();
        to.send(Msg::Helper(Event::Heard {
            writer: false,
            last: false,
            text: "open the".into(),
            words: Vec::new(),
        }))
        .unwrap();
        to.send(Msg::Helper(Event::Gone)).unwrap();
        running.run(inbox);
        assert!(matches!(results.try_recv(), Ok(Heard::Partial(s)) if s.text == "open the"));
        assert!(matches!(results.try_recv(), Ok(Heard::Failed(_))));
    }
}
