//! Speak instead of type: the composer's mic opens a take that streams the microphone into the
//! system's speech recognizer, so partial text arrives while the user speaks.
//!
//! On macOS the take streams through an `AVAudioEngine` input tap to Apple's newer recognizers
//! (`listen`: macOS 26 and later, always on the Mac). Before those, or for a language whose model
//! isn't on the Mac yet, it goes into an `SFSpeechAudioBufferRecognitionRequest` (on-device where
//! the recognizer supports it); Speech hears a long take a segment at a time, and `segments`
//! joins them into the take's text. Where that can't start, the take records to a temp `.caf` with `AVAudioRecorder` and the Speech
//! framework transcribes the file once it stops. macOS asks for the microphone and Speech
//! permissions the first time each is needed; a build without the usage descriptions in its
//! Info.plist — a bare `cargo run` binary — hides the button instead of asking (TCC ends
//! processes that ask without declaring).
//!
//! On Windows it's Whisper on the PC itself (whisper.cpp over the microphone as WASAPI records
//! it); a Trek with package identity uses Windows' own online speech recognition instead, which
//! Windows answers only there (`windows`). Where neither can run, the mic offers Windows' voice
//! typing (Win+H).
//!
//! On Linux it's the same Whisper on the computer itself (`local`), over the desktop's default
//! microphone as PipeWire or PulseAudio records it (`linux`). On both, its speech model is
//! downloaded only once the user has said yes to that (`offer`, `agree`).
//!
//! What any of them hears is the raw words. `written` makes of them what the speaker would have
//! typed, with the project's `names`.
//!
//! Under `test-support` a fake stands in for all of it (`fake`), so no test reaches a real
//! microphone; with none installed there's no dictation.

use async_channel::Sender;
pub use said::Said;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use trek_i18n::said;

#[cfg(feature = "test-support")]
pub mod fake;
pub mod fuse;
#[cfg(target_os = "linux")]
#[doc(hidden)]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod listen;
#[cfg(any(windows, target_os = "linux", test))]
#[doc(hidden)]
pub mod local;
pub mod names;
#[cfg(any(windows, target_os = "linux", test))]
#[doc(hidden)]
pub mod problem;
pub mod said;
pub mod segments;
pub mod tongues;
#[cfg(any(windows, test))]
#[doc(hidden)]
pub mod windows;
pub mod written;
#[cfg(all(any(windows, target_os = "linux"), not(feature = "test-support")))]
use self::host as imp;
/// The platform's side of the on-device engine (`local`): its microphone (`capture`), the model's
/// request (`http`), and what a problem says and calls for.
#[cfg(target_os = "linux")]
pub(crate) use self::linux as host;
#[cfg(windows)]
pub(crate) use self::windows as host;

/// Under `test-support` each call goes to the fake, otherwise to the platform's backend.
macro_rules! backend {
    ($($call:tt)*) => {{
        #[cfg(feature = "test-support")]
        let answer = fake::$($call)*;
        #[cfg(not(feature = "test-support"))]
        let answer = imp::$($call)*;
        answer
    }};
}

/// Whether the mic button shows: Trek can take dictation here.
pub fn available() -> bool {
    backend!(available())
}

/// What turns speech into text here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recognizer {
    /// Trek's own engine, on Windows and Linux: it knows every language of [`tongues::ALL`], and
    /// works out which one is spoken.
    Whisper,
    /// Apple's. It listens for one language: the system's, unless one is chosen.
    Apple,
    /// Windows' own, in a packaged Trek. One language too.
    Windows,
}

/// What hears a take started now; `None` where Trek can't take dictation.
pub fn recognizer() -> Option<Recognizer> {
    backend!(recognizer())
}

/// The languages [`recognizer`] can be asked for, in no order that matters. Apple's and Windows'
/// are asked what they have, which can take a moment: not for the main thread.
pub fn languages() -> Vec<tongues::Tongue> {
    backend!(languages())
}

/// Dictate in the language `tag` names from the next take on, or leave it to the recognizer
/// (`None`).
pub fn speak_in(tag: Option<&str>) {
    #[cfg(feature = "test-support")]
    fake::speak_in(tag);
    #[cfg(not(feature = "test-support"))]
    tongues::speak_in(tag);
}

/// The mic button's tip: "Dictate", except where what's said goes online (a packaged Trek on
/// Windows, whose dictation is Windows' online recognizer), which says so.
pub fn tip() -> trek_i18n::Said {
    backend!(tip())
}

/// The tip where dictation runs on the computer itself.
fn dictate() -> trek_i18n::Said {
    said!("composer-dictate")
}

/// Where Trek keeps what it can download again (the app passes `trek_core::paths::local_data_dir`
/// at launch: `%LOCALAPPDATA%`'s data folder on Windows, not the roaming one). Dictation that
/// needs a speech model of its own (the on-device engine of Windows and Linux) keeps it in
/// `dictation/` there.
pub fn keep_data_in(dir: fn() -> PathBuf) {
    let _ = DATA.set(dir);
}

static DATA: OnceLock<fn() -> PathBuf> = OnceLock::new();

/// Trek's local data folder, once the app has said where it is.
#[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
pub(crate) fn data_dir() -> Option<PathBuf> {
    DATA.get().map(|dir| dir())
}

/// What asking for dictation says when macOS has the microphone, or Speech Recognition, turned
/// off for Trek, however it was refused (before, or at the system's prompt). The composer puts
/// a button for the matching Privacy pane beside them.
pub fn mic_refused() -> trek_i18n::Said {
    said!("dictation-microphone-refused")
}
pub fn speech_refused() -> trek_i18n::Said {
    said!("dictation-speech-refused")
}

/// Dictation's one-time setup while it's under way (the on-device engine downloading its speech
/// model, which the first ask waits for): how far it has got. `None` when there's nothing
/// to wait for.
pub fn getting_ready() -> Option<Progress> {
    backend!(getting_ready())
}

/// How far a download has got, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

impl Progress {
    /// 0 to 1.
    pub fn fraction(&self) -> f32 {
        if self.total == 0 {
            0.
        } else {
            (self.done.min(self.total) as f64 / self.total as f64) as f32
        }
    }

    /// "31 of 141 MB", in Windows Explorer's megabytes (1,048,576 bytes), the part done rounded
    /// down so it reads the total only once it's all there.
    pub fn said(&self) -> trek_i18n::Said {
        said!(
            "dictation-progress",
            done = megabytes(self.done.min(self.total), true),
            total = megabytes(self.total, false)
        )
    }
}

/// Whole megabytes (1,048,576 bytes): rounded down for a part `done`, to the nearest otherwise.
pub fn megabytes(bytes: u64, done: bool) -> u64 {
    const MB: u64 = 1 << 20;
    if done {
        bytes / MB
    } else {
        (bytes + MB / 2) / MB
    }
}

/// The speech model dictation runs on this computer, where it needs one of its own (Windows' and
/// Linux's on-device engine; `None` on a Mac, or where Windows' own recognizer listens).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    /// What it's called: "Whisper base (multilingual)".
    pub name: trek_i18n::Said,
    pub bytes: u64,
    /// Downloaded and in place.
    pub on_disk: bool,
    /// The folder it's kept in.
    pub folder: Option<PathBuf>,
}

/// The speech model, as it stands now.
pub fn model() -> Option<Model> {
    backend!(model())
}

/// The speech model the user has to say yes to before a take can start: dictation here needs one
/// (Windows, Linux), and it isn't on disk. `None` where nothing has to be asked. Until
/// [`agree`], an ask ([`ensure_permission`]) is answered with what's missing and downloads nothing.
pub fn offer() -> Option<Model> {
    backend!(offer())
}

/// The user said yes to the download [`offer`] named: the next ask starts it.
pub fn agree() {
    backend!(agree())
}

/// Delete the downloaded speech model (and any half-finished download of it); the next take
/// downloads it again. A take under way keeps the copy it loaded.
pub fn remove_model() -> Result<(), trek_i18n::Said> {
    backend!(remove_model())
}

/// How long ✓ waits for a take's text before what was shown goes in, unless the take says
/// otherwise (`Dictation::grace`).
pub const GRACE: Duration = Duration::from_millis(1500);

/// A phrase heard in a recording: where it starts and ends, in seconds, and its words.
#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

/// The folder dictation's own speech model is kept in, given Trek's local data folder, where
/// dictation has an engine of its own (Whisper, on Windows and Linux); `None` on a Mac. Trek tells
/// `watch_video` (trek-mcp) about it, so a video's audio is transcribed with the same model.
pub fn model_dir_in(local_data: &Path) -> Option<PathBuf> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        Some(local_data.join(local::model::FOLDER))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = local_data;
        None
    }
}

/// Whether a recording can be transcribed here with the speech model in `models`: why not if it
/// can't (no engine on this computer, the model not downloaded yet). Nothing is downloaded for it.
pub fn can_transcribe(models: &Path) -> Result<(), String> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        local::engine::ready(models).map(|_| ())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = models;
        Err("Trek has no speech engine of its own on this computer".into())
    }
}

/// The speech in a WAV recording, decoded on this computer by dictation's engine with the speech
/// model in `models` (for `watch_video`): its phrases, in order. Nothing is downloaded; `Err` says
/// why there's no transcript.
pub fn transcribe_wav(models: &Path, wav: &Path) -> Result<Vec<Phrase>, String> {
    #[cfg(any(windows, target_os = "linux"))]
    {
        local::engine::transcribe_wav(models, wav)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = (models, wav);
        Err("Trek has no speech engine of its own on this computer".into())
    }
}

/// Where Trek can't take dictation but the system's own dictation can (Windows' Win+H): what a
/// dimmed mic says instead; or that it can't here (a Linux computer whose processor is too old for
/// the engine). `None` where Trek can, or where there's nothing to say.
pub fn fallback() -> Option<trek_i18n::Said> {
    backend!(fallback())
}

/// Open the system's own dictation into the text field with the focus, where Trek's can't
/// take it ([`fallback`]): Windows' voice typing (Win+H). False where there's none to open, or
/// it couldn't be.
pub fn open_system_dictation() -> bool {
    backend!(open_system_dictation())
}

/// `reply` hears `Ok` once dictation may start (the system's permissions are in, and on Windows
/// the mic is open and listening), or why it may not. It can answer a while after it's called.
pub fn ensure_permission(reply: Sender<Result<(), trek_i18n::Said>>) {
    backend!(ensure_permission(reply))
}

/// The mic is about to be asked for (the pointer is on it): get what's slow ready, so the first
/// words don't wait. Opens no microphone, downloads nothing on Windows, and returns at once.
pub fn warm() {
    backend!(warm())
}

/// Open a take, once [`ensure_permission`] said yes: what it hears goes to `heard`. `names`: what
/// the project calls things, for a recognizer that can listen for them.
pub fn start(heard: Sender<Heard>, names: Arc<names::Names>) -> Result<Dictation, trek_i18n::Said> {
    backend!(start(heard, names)).map(Dictation)
}

/// A take [`ensure_permission`] said yes to but the composer gave up before it started (✕ or
/// another draft while the mic was starting): whatever was opened for it lets go of the mic.
/// macOS opens nothing until [`start`].
pub fn abandon() {
    backend!(abandon())
}

/// The microphone permission, without asking.
pub fn mic_access() -> Access {
    backend!(mic_access())
}

/// Speech recognition's permission (online speech recognition, on Windows), without asking.
pub fn speech_access() -> Access {
    backend!(speech_access())
}

/// The system's way to allow the microphone: its prompt on macOS (`done` hears the answer, on
/// another thread), its Settings page on Windows (`done` hears where it stands now).
pub fn ask_mic(done: impl Fn(bool) + Send + Sync + 'static) {
    #[cfg(feature = "test-support")]
    fake::ask(done);
    #[cfg(not(feature = "test-support"))]
    imp::ask_mic(done);
}

/// The same for speech recognition.
pub fn ask_speech(done: impl Fn(bool) + Send + Sync + 'static) {
    #[cfg(feature = "test-support")]
    fake::ask(done);
    #[cfg(not(feature = "test-support"))]
    imp::ask_speech(done);
}

/// A take over an existing audio file — no mic, but Speech permission still applies. The shots
/// harness drives this (`dictate-file`) to prove the transcription path without a clickable
/// permission dialog.
#[cfg(feature = "shots")]
pub fn transcribe_file(
    file: std::path::PathBuf,
    heard: Sender<Heard>,
) -> Result<Dictation, trek_i18n::Said> {
    #[cfg(feature = "test-support")]
    let take = {
        let _ = (file, heard);
        Err("No recordings in a test.".into())
    };
    #[cfg(not(feature = "test-support"))]
    let take = imp::transcribe_file(file, heard);
    take.map(Dictation)
}

/// One take: the mic open while it lives, and the recognizer turning it into text. Dropping it
/// ends the take at the mic.
pub struct Dictation(
    #[cfg(not(feature = "test-support"))] imp::Dictation,
    #[cfg(feature = "test-support")] fake::Take,
);

impl Dictation {
    /// Partial text comes while the user speaks (else the text arrives once, after ✓).
    pub fn live(&self) -> bool {
        self.0.live()
    }

    /// How loud the mic has been since the last call, 0 to 1 (0 once it's off).
    pub fn level(&self) -> f32 {
        self.0.level()
    }

    /// Stop the mic; the take's text follows as [`Heard::Final`] (or `Failed`).
    pub fn finish(&mut self) {
        self.0.finish()
    }

    /// How long, after [`finish`](Self::finish), the take's text may take before what was shown
    /// goes in instead: [`GRACE`], or longer for a recognizer that decodes the take once more on
    /// this PC (Windows' on-device engine, as long as its passes have been taking).
    pub fn grace(&self) -> Duration {
        self.0.grace()
    }
}

/// What a take says to the composer.
#[derive(Clone, Debug, PartialEq)]
pub enum Heard {
    /// The best text for the whole take so far (live takes only); later ones revise it. A
    /// backend whose recognizer hears a take in segments joins them first (`segments`).
    Partial(Said),
    /// The recognizer is done: the whole take's text, from the mic to ✓.
    Final(Said),
    /// Why it stopped.
    Failed(trek_i18n::Said),
}

/// Where one of dictation's privacy permissions stands (onboarding's permissions step).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Granted,
    /// Never asked: asking shows the system's prompt.
    NotAsked,
    /// Turned down (or restricted): only the system's settings can change it now.
    Denied,
    /// This build can't ask: no usage descriptions in its Info.plist (a bare `cargo run`), or a
    /// system without the API.
    Unavailable,
}

/// A meter reading in dBFS (-160 silent to 0 full scale) as the waveform's 0 to 1: speech sits
/// around -40 to -10 dB, so -50 dB and below is silence and -8 dB a full bar.
pub fn loudness_db(db: f32) -> f32 {
    if !db.is_finite() {
        return 0.;
    }
    ((db + 50.) / 42.).clamp(0., 1.)
}

/// The root-mean-square of a buffer's samples as [`loudness_db`].
pub fn loudness(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    loudness_db(20. * rms.max(1e-9).log10())
}

#[cfg(target_os = "macos")]
// Under `test-support` the fake answers every call instead.
#[cfg_attr(feature = "test-support", allow(dead_code))]
mod imp {
    use super::*;
    use crate::listen;
    use crate::names::Names;
    use crate::segments::{Kind, Segments};
    use block2::RcBlock;
    use objc2::AllocAnyThread as _;
    use objc2::rc::Retained;
    use objc2::runtime::Bool;
    use objc2_avf_audio::{
        AVAudioApplication, AVAudioApplicationRecordPermission, AVAudioCommonFormat, AVAudioEngine,
        AVAudioFormat, AVAudioPCMBuffer, AVAudioRecorder, AVAudioTime,
    };
    use objc2_foundation::{NSArray, NSBundle, NSError, NSLocale, NSString, NSURL, ns_string};
    use objc2_speech::{
        SFSpeechAudioBufferRecognitionRequest, SFSpeechRecognitionRequest,
        SFSpeechRecognitionResult, SFSpeechRecognitionTask, SFSpeechRecognizer,
        SFSpeechRecognizerAuthorizationStatus, SFSpeechURLRecognitionRequest,
    };
    use std::path::PathBuf;
    use std::ptr::NonNull;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use trek_i18n::Said as Why;
    /// Whether the mic button shows at all: both privacy keys must be in the bundle's
    /// Info.plist, or macOS ends the process when recording is asked for. `TREK_DICTATE=1`
    /// shows it anyway in unbundled builds (the button says so when it's tapped).
    pub fn available() -> bool {
        packaged() || std::env::var_os("TREK_DICTATE").is_some_and(|v| v == "1")
    }

    pub fn recognizer() -> Option<Recognizer> {
        available().then_some(Recognizer::Apple)
    }

    /// What Speech has, and so what every take here can be heard in: macOS 26's recognizers, which
    /// go first, hand a language they lack to Speech.
    pub fn languages() -> Vec<tongues::Tongue> {
        // SAFETY: a class method that only reads, and asks for no permission.
        let locales = unsafe { SFSpeechRecognizer::supportedLocales() };
        let tags: Vec<String> = locales
            .iter()
            .map(|locale| locale.localeIdentifier().to_string())
            .collect();
        tongues::named(&tags)
    }

    /// A build that can't ask hides the mic rather than pointing to macOS's own dictation.
    pub fn fallback() -> Option<trek_i18n::Said> {
        None
    }

    pub fn tip() -> Why {
        crate::dictate()
    }

    pub fn open_system_dictation() -> bool {
        false
    }

    /// The Speech framework has its models already: nothing to download, nothing to keep.
    pub fn getting_ready() -> Option<Progress> {
        None
    }

    pub fn model() -> Option<Model> {
        None
    }

    pub fn offer() -> Option<Model> {
        None
    }

    pub fn agree() {}

    pub fn remove_model() -> Result<(), trek_i18n::Said> {
        Ok(())
    }

    /// Nothing is opened before `start`, so a take given up while asking holds nothing.
    pub fn abandon() {}

    /// The language a take is heard in, as macOS names it ("en-US"): the one chosen for dictation,
    /// else the one the user reads and speaks first. The current locale isn't asked: in an app
    /// without translations its language is the app's, not theirs.
    fn locale() -> String {
        let preferred = NSLocale::preferredLanguages();
        if let Some(chosen) = tongues::chosen() {
            let system: Vec<String> = preferred.iter().map(|tag| tag.to_string()).collect();
            return tongues::regional(&chosen, &system);
        }
        match preferred.firstObject() {
            Some(first) => first.to_string(),
            None => {
                let id = NSLocale::currentLocale().localeIdentifier().to_string();
                id.split('@').next().unwrap_or_default().to_string()
            }
        }
    }

    pub fn warm() {
        if packaged() {
            listen::warm(&locale());
        }
    }

    /// The bundle declares microphone and speech use — and AVAudioApplication asks for them,
    /// so macOS 13 and older never show the button.
    fn packaged() -> bool {
        if objc2::runtime::AnyClass::get(c"AVAudioApplication").is_none() {
            return false;
        }
        let info = NSBundle::mainBundle();
        info.objectForInfoDictionaryKey(ns_string!("NSMicrophoneUsageDescription"))
            .is_some()
            && info
                .objectForInfoDictionaryKey(ns_string!("NSSpeechRecognitionUsageDescription"))
                .is_some()
    }

    /// `reply` hears `Ok` once the mic and Speech are both allowed, or why they aren't. The
    /// permission blocks run on other threads, so this can answer a while after it's called.
    pub fn ensure_permission(reply: Sender<Result<(), trek_i18n::Said>>) {
        if !packaged() {
            let _ = reply.try_send(Err(said!("dictation-unbundled")));
            return;
        }
        unsafe {
            match AVAudioApplication::sharedInstance().recordPermission() {
                p if p == AVAudioApplicationRecordPermission::Granted => speech_permission(reply),
                p if p == AVAudioApplicationRecordPermission::Denied => {
                    let _ = reply.try_send(Err(super::mic_refused()));
                }
                _ => {
                    let again = reply.clone();
                    let block = RcBlock::new(move |granted: Bool| {
                        if granted.as_bool() {
                            speech_permission(again.clone());
                        } else {
                            let _ = again.try_send(Err(super::mic_refused()));
                        }
                    });
                    AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block);
                }
            }
        }
    }

    /// The microphone permission, without asking.
    pub fn mic_access() -> Access {
        if !packaged() {
            return Access::Unavailable;
        }
        match unsafe { AVAudioApplication::sharedInstance().recordPermission() } {
            p if p == AVAudioApplicationRecordPermission::Granted => Access::Granted,
            p if p == AVAudioApplicationRecordPermission::Denied => Access::Denied,
            _ => Access::NotAsked,
        }
    }

    /// The Speech Recognition permission, without asking.
    pub fn speech_access() -> Access {
        if !packaged() {
            return Access::Unavailable;
        }
        match unsafe { SFSpeechRecognizer::authorizationStatus() } {
            s if s == SFSpeechRecognizerAuthorizationStatus::Authorized => Access::Granted,
            s if s == SFSpeechRecognizerAuthorizationStatus::NotDetermined => Access::NotAsked,
            _ => Access::Denied,
        }
    }

    /// Show macOS's microphone prompt (only a build that declares the mic can: see `packaged`).
    /// `done` hears whether it was allowed, on another thread.
    pub fn ask_mic(done: impl Fn(bool) + Send + Sync + 'static) {
        if !packaged() {
            return done(false);
        }
        let block = RcBlock::new(move |granted: Bool| done(granted.as_bool()));
        unsafe { AVAudioApplication::requestRecordPermissionWithCompletionHandler(&block) };
    }

    /// Show macOS's Speech Recognition prompt; `done` hears whether it was allowed.
    pub fn ask_speech(done: impl Fn(bool) + Send + Sync + 'static) {
        if !packaged() {
            return done(false);
        }
        let block = RcBlock::new(move |status| {
            done(status == SFSpeechRecognizerAuthorizationStatus::Authorized)
        });
        unsafe { SFSpeechRecognizer::requestAuthorization(&block) };
    }

    fn speech_permission(reply: Sender<Result<(), trek_i18n::Said>>) {
        unsafe {
            match SFSpeechRecognizer::authorizationStatus() {
                s if s == SFSpeechRecognizerAuthorizationStatus::Authorized => {
                    let _ = reply.try_send(Ok(()));
                }
                s if s == SFSpeechRecognizerAuthorizationStatus::NotDetermined => {
                    let block = RcBlock::new(move |status| {
                        let _ = reply.try_send(
                            if status == SFSpeechRecognizerAuthorizationStatus::Authorized {
                                Ok(())
                            } else {
                                Err(super::speech_refused())
                            },
                        );
                    });
                    SFSpeechRecognizer::requestAuthorization(&block);
                }
                _ => {
                    let _ = reply.try_send(Err(super::speech_refused()));
                }
            }
        }
    }

    /// One take: the mic open while it lives (live, or recording to a file), and the Speech
    /// task that turns it into text.
    pub struct Dictation {
        source: Source,
        ears: Ears,
    }

    /// Who hears a take: Apple's newer recognizers, or the Speech framework's older one.
    enum Ears {
        Helper(listen::Take),
        Speech(Arc<Speech>),
    }

    impl Ears {
        /// The sound is over.
        fn end(&self) {
            match self {
                Ears::Helper(take) => take.finish(),
                Ears::Speech(speech) => speech.end_audio(),
            }
        }
    }

    /// What a take's Speech tasks share with it (and, live, with the engine's input tap): the
    /// segments heard so far, which every result adds to (`crate::segments`: Speech starts a
    /// new segment after each pause, and its results hold only that segment's words), the task
    /// hearing it now, and for a live take the request the mic feeds.
    struct Speech {
        segments: Mutex<Segments>,
        heard: Sender<Heard>,
        /// The Speech task; keeping it alive keeps the results coming. The file path hands it
        /// one once the recording stops.
        task: Mutex<Option<Retained<SFSpeechRecognitionTask>>>,
        /// A live take's recognizer, and the request the tap feeds: a request Speech ends while
        /// the mic is still open (a server recognizer's limit of about a minute) is replaced by
        /// a new one, and the take carries on.
        live: Option<(
            Retained<SFSpeechRecognizer>,
            Mutex<Retained<SFSpeechAudioBufferRecognitionRequest>>,
        )>,
        /// ✓ hasn't been pressed: a request that ends now isn't the take ending.
        listening: AtomicBool,
        /// The project's names, for each request to listen for.
        names: Arc<Names>,
        /// The user's language isn't English.
        foreign: bool,
    }

    impl Speech {
        // The Speech objects in it are used on the main queue (results, a request replaced,
        // ✓) and the audio thread (the tap appends buffers, which the buffer request is made
        // for); the mutexes keep a request's swap and the tap's append apart.
        #[allow(clippy::arc_with_non_send_sync)]
        fn new(
            heard: Sender<Heard>,
            live: Option<(
                Retained<SFSpeechRecognizer>,
                Retained<SFSpeechAudioBufferRecognitionRequest>,
            )>,
            names: Arc<Names>,
        ) -> Arc<Speech> {
            Arc::new(Speech {
                segments: Mutex::new(Segments::default()),
                heard,
                task: Mutex::new(None),
                listening: AtomicBool::new(live.is_some()),
                live: live.map(|(recognizer, request)| (recognizer, Mutex::new(request))),
                names,
                foreign: !locale().starts_with("en"),
            })
        }

        /// Hear the microphone on `recognizer`.
        fn listen(
            recognizer: Retained<SFSpeechRecognizer>,
            heard: Sender<Heard>,
            names: Arc<Names>,
        ) -> Arc<Speech> {
            let request = live_request(&recognizer, &names);
            let speech = Speech::new(heard, Some((recognizer.clone(), request.clone())), names);
            speech.keep(recognize(&recognizer, &request, &speech));
            speech
        }

        fn keep(&self, task: Retained<SFSpeechRecognitionTask>) {
            if let Ok(mut slot) = self.task.lock() {
                *slot = Some(task);
            }
        }

        /// The take is over, whatever Speech still has to say. The task is taken out, so its
        /// handler (which holds this) is all that's left.
        fn cancel(&self) {
            self.listening.store(false, Ordering::Relaxed);
            if let Some(task) = self.task.lock().ok().and_then(|mut t| t.take()) {
                unsafe { task.cancel() };
            }
        }

        /// ✓: the mic is off, so the request's last result is the take's text.
        fn end_audio(&self) {
            self.listening.store(false, Ordering::Relaxed);
            if let Some((_, request)) = &self.live
                && let Ok(request) = request.lock()
            {
                unsafe { request.endAudio() };
            }
        }
    }

    enum Source {
        /// The engine's input tap feeds the take's request; `level` is the loudest since last
        /// read, as f32 bits (non-negative floats order as their bits do, so `fetch_max`
        /// works).
        Live {
            engine: Retained<AVAudioEngine>,
            level: Arc<AtomicU32>,
            open: bool,
        },
        /// The fallback: a recording to `file`, transcribed once it stops. `ours`: `start`
        /// made the file and Drop removes it (`transcribe_file` borrows the caller's).
        File {
            recorder: Option<Retained<AVAudioRecorder>>,
            file: PathBuf,
            ours: bool,
        },
    }

    impl Dictation {
        /// Partial text comes while the user speaks (the audio-buffer request).
        pub fn live(&self) -> bool {
            matches!(self.source, Source::Live { .. })
        }

        /// How loud the mic has been since the last call, 0 to 1 (0 once it's off).
        pub fn level(&self) -> f32 {
            match &self.source {
                Source::Live {
                    level, open: true, ..
                } => f32::from_bits(level.swap(0, Ordering::Relaxed)),
                Source::File {
                    recorder: Some(r), ..
                } => unsafe {
                    r.updateMeters();
                    loudness_db(r.averagePowerForChannel(0))
                },
                _ => 0.,
            }
        }

        /// Speech settles a take's text quickly once its audio ends; the newer recognizers too,
        /// except in a take ended before their models were loaded (`listen::Take::grace`).
        pub fn grace(&self) -> std::time::Duration {
            match &self.ears {
                Ears::Helper(take) => take.grace(),
                Ears::Speech(_) => GRACE,
            }
        }

        /// Stop the mic; the take's text follows as [`Heard::Final`] (or `Failed`).
        pub fn finish(&mut self) {
            match &mut self.source {
                Source::Live { engine, open, .. } => {
                    if std::mem::take(open) {
                        unsafe {
                            engine.inputNode().removeTapOnBus(0);
                            engine.stop();
                        }
                        self.ears.end();
                    }
                }
                Source::File { recorder, file, .. } => {
                    let (Some(recorder), Ears::Speech(speech)) = (recorder.take(), &self.ears)
                    else {
                        return;
                    };
                    unsafe { recorder.stop() };
                    match transcribe_task(file, speech) {
                        Ok(task) => speech.keep(task),
                        Err(e) => {
                            let _ = speech.heard.try_send(Heard::Failed(e));
                        }
                    }
                }
            }
        }
    }

    /// A take abandoned (✕, the composer closed, the app is quitting) ends at the mic and
    /// leaves nothing in tmp.
    impl Drop for Dictation {
        fn drop(&mut self) {
            match &self.ears {
                Ears::Helper(take) => take.cancel(),
                Ears::Speech(speech) => speech.cancel(),
            }
            match &mut self.source {
                Source::Live { engine, open, .. } => {
                    if std::mem::take(open) {
                        unsafe {
                            engine.inputNode().removeTapOnBus(0);
                            engine.stop();
                        }
                        self.ears.end();
                    }
                }
                Source::File {
                    recorder,
                    file,
                    ours,
                } => {
                    if let Some(recorder) = recorder.take() {
                        unsafe { recorder.stop() };
                    }
                    if *ours {
                        let _ = std::fs::remove_file(&*file);
                    }
                }
            }
        }
    }

    /// A take over an existing audio file — no mic, but Speech permission still applies. The
    /// shots harness drives this (`dictate-file`) to prove the transcription path without a
    /// clickable permission dialog.
    #[cfg(feature = "shots")]
    pub fn transcribe_file(file: PathBuf, heard: Sender<Heard>) -> Result<Dictation, Why> {
        let speech = Speech::new(heard, None, Arc::default());
        let task = transcribe_task(&file, &speech)?;
        speech.keep(task);
        Ok(Dictation {
            source: Source::File {
                recorder: None,
                file,
                ours: false,
            },
            ears: Ears::Speech(speech),
        })
    }

    /// The recognizer for the user's language, if Speech has one ready.
    fn speech_recognizer() -> Result<Retained<SFSpeechRecognizer>, Why> {
        let missing = || said!("dictation-no-recognizer");
        unsafe {
            // `init` is failable (no supported locale); `new` would hand nil to Retained.
            let recognizer = match tongues::chosen() {
                Some(_) => SFSpeechRecognizer::initWithLocale(
                    SFSpeechRecognizer::alloc(),
                    &NSLocale::localeWithLocaleIdentifier(&NSString::from_str(&locale())),
                ),
                None => SFSpeechRecognizer::init(SFSpeechRecognizer::alloc()),
            }
            .ok_or_else(missing)?;
            if !recognizer.isAvailable() {
                return Err(missing());
            }
            Ok(recognizer)
        }
    }

    /// Start `request` on `recognizer`; every result adds to the take's segments, and the whole
    /// take so far goes to its `heard` (or the failure does).
    fn recognize(
        recognizer: &SFSpeechRecognizer,
        request: &SFSpeechRecognitionRequest,
        speech: &Arc<Speech>,
    ) -> Retained<SFSpeechRecognitionTask> {
        let speech = speech.clone();
        unsafe {
            request.setAddsPunctuation(true);
            let block = RcBlock::new(
                move |result: *mut SFSpeechRecognitionResult, error: *mut NSError| {
                    if !result.is_null() {
                        let result = &*result;
                        let text = result.bestTranscription().formattedString().to_string();
                        // A pause closes a segment with a result that carries its metadata; the
                        // request's last result is final.
                        let kind = if result.isFinal() {
                            Kind::Done
                        } else if result.speechRecognitionMetadata().is_some() {
                            Kind::Segment
                        } else {
                            Kind::Partial
                        };
                        let listening =
                            speech.live.is_some() && speech.listening.load(Ordering::Relaxed);
                        let Ok(next) = speech
                            .segments
                            .lock()
                            .map(|mut s| s.result(kind, &text, listening))
                        else {
                            return;
                        };
                        if next.restart {
                            listen_again(&speech);
                        }
                        let mut heard = next.heard;
                        if let Heard::Partial(said) | Heard::Final(said) = &mut heard {
                            said.foreign = speech.foreign;
                        }
                        let _ = speech.heard.try_send(heard);
                    } else if !error.is_null() {
                        let _ = speech.heard.try_send(Heard::Failed(
                            (*error).localizedDescription().to_string().into(),
                        ));
                    }
                },
            );
            recognizer.recognitionTaskWithRequest_resultHandler(request, &block)
        }
    }

    /// Speech ended a live take's request while the mic is still open: a new request takes
    /// the tap's buffers from here, and its words follow the ones already heard.
    fn listen_again(speech: &Arc<Speech>) {
        let Some((recognizer, request)) = &speech.live else {
            return;
        };
        let fresh = live_request(recognizer, &speech.names);
        if let Ok(mut request) = request.lock() {
            *request = fresh.clone();
        }
        let task = recognize(recognizer, &fresh, speech);
        speech.keep(task);
    }

    /// A request for the mic's buffers, with partial results, on this Mac where it can be.
    fn live_request(
        recognizer: &SFSpeechRecognizer,
        names: &Names,
    ) -> Retained<SFSpeechAudioBufferRecognitionRequest> {
        unsafe {
            let request = SFSpeechAudioBufferRecognitionRequest::new();
            request.setShouldReportPartialResults(true);
            // The project's names stay on this Mac: a request Apple's servers would hear gets
            // none.
            if recognizer.supportsOnDeviceRecognition() {
                request.setRequiresOnDeviceRecognition(true);
                let hints: Vec<_> = names
                    .hints()
                    .iter()
                    .map(|n| NSString::from_str(n))
                    .collect();
                request.setContextualStrings(&NSArray::from_retained_slice(&hints));
            }
            request
        }
    }

    /// Speech over `file`: the take's `heard` gets the transcription, or why it failed.
    fn transcribe_task(
        file: &std::path::Path,
        speech: &Arc<Speech>,
    ) -> Result<Retained<SFSpeechRecognitionTask>, Why> {
        let recognizer = speech_recognizer()?;
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
            let request = SFSpeechURLRecognitionRequest::initWithURL(
                SFSpeechURLRecognitionRequest::alloc(),
                &url,
            );
            request.setShouldReportPartialResults(false);
            Ok(recognize(&recognizer, &request, speech))
        }
    }

    /// Open a take: live through the audio engine where it starts, else recording to a file.
    /// Both permissions must be granted first — see [`ensure_permission`].
    pub fn start(heard: Sender<Heard>, names: Arc<Names>) -> Result<Dictation, Why> {
        match start_live(heard.clone(), names)? {
            Some(take) => Ok(take),
            None => start_file(heard),
        }
    }

    /// The older recognizer, taking over a take from the newer ones.
    struct Older {
        speech: Arc<Speech>,
        rate: f64,
    }

    // SAFETY: the Speech objects in it are used as `Speech` says they are, from whichever thread
    // feeds the request (behind its mutex) and the main queue; none belongs to a thread.
    unsafe impl Send for Older {}

    impl Drop for Older {
        fn drop(&mut self) {
            self.speech.cancel();
        }
    }

    impl listen::Fallback for Older {
        fn sound(&self, samples: &[f32]) {
            let Some((_, request)) = &self.speech.live else {
                return;
            };
            // Half a second at a time: a take handed over late can be long.
            for part in samples.chunks((self.rate / 2.) as usize + 1) {
                if let Some(buffer) = buffer(part, self.rate)
                    && let Ok(request) = request.lock()
                {
                    unsafe { request.appendAudioPCMBuffer(&buffer) };
                }
            }
        }

        fn end(&self) {
            self.speech.end_audio();
        }
    }

    /// `samples`, one channel at `rate`, as the audio frameworks take them.
    fn buffer(samples: &[f32], rate: f64) -> Option<Retained<AVAudioPCMBuffer>> {
        unsafe {
            let format = AVAudioFormat::initStandardFormatWithSampleRate_channels(
                AVAudioFormat::alloc(),
                rate,
                1,
            )?;
            let count = samples.len() as u32;
            let buffer = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
                AVAudioPCMBuffer::alloc(),
                &format,
                count,
            )?;
            buffer.setFrameLength(count);
            let channels = buffer.floatChannelData();
            if channels.is_null() {
                return None;
            }
            let to = (*channels).as_ptr();
            std::ptr::copy_nonoverlapping(samples.as_ptr(), to, samples.len());
            Some(buffer)
        }
    }

    /// The live take: an input tap on the engine streams buffers into the recognizer and
    /// meters them. `None` when the machine can't (no buffer request, no input, the engine
    /// won't start), so the file path takes over.
    fn start_live(heard: Sender<Heard>, names: Arc<Names>) -> Result<Option<Dictation>, Why> {
        let has = |class| objc2::runtime::AnyClass::get(class).is_some();
        if !has(c"SFSpeechAudioBufferRecognitionRequest") || !has(c"AVAudioEngine") {
            return Ok(None);
        }
        unsafe {
            let engine = AVAudioEngine::new();
            let input = engine.inputNode();
            let format = input.outputFormatForBus(0);
            let rate = format.sampleRate();
            if rate <= 0. || format.channelCount() == 0 {
                return Ok(None);
            }
            let fallback: listen::MakeFallback = {
                let (heard, names) = (heard.clone(), names.clone());
                Box::new(move || {
                    let speech = Speech::listen(speech_recognizer().ok()?, heard, names);
                    Some(Box::new(Older { speech, rate }) as Box<dyn listen::Fallback>)
                })
            };
            let ears = match listen::open(&locale(), rate, names.clone(), heard.clone(), fallback) {
                Some(take) => Ears::Helper(take),
                None => Ears::Speech(Speech::listen(speech_recognizer()?, heard, names)),
            };
            let level = Arc::new(AtomicU32::new(0));
            let tap = {
                let level = level.clone();
                // The request now: Speech may replace the one the take began with.
                let feed: Box<dyn Fn(&AVAudioPCMBuffer, &[f32])> = match &ears {
                    Ears::Helper(take) => {
                        let take = take.clone();
                        Box::new(move |_, samples| take.sound(samples.to_vec()))
                    }
                    Ears::Speech(speech) => {
                        let speech = speech.clone();
                        Box::new(move |buffer, _| {
                            if let Some((_, request)) = &speech.live
                                && let Ok(request) = request.lock()
                            {
                                request.appendAudioPCMBuffer(buffer);
                            }
                        })
                    }
                };
                RcBlock::new(
                    move |buffer: NonNull<AVAudioPCMBuffer>, _: NonNull<AVAudioTime>| {
                        let buffer = buffer.as_ref();
                        let channels = buffer.floatChannelData();
                        if channels.is_null() {
                            return feed(buffer, &[]);
                        }
                        let frames = buffer.frameLength() as usize;
                        let stride = buffer.stride().max(1);
                        let first = (*channels).as_ptr();
                        // The first channel: in place, unless the channels are interleaved.
                        let apart: Vec<f32>;
                        let samples = if stride == 1 {
                            std::slice::from_raw_parts(first, frames)
                        } else {
                            apart = (0..frames).map(|i| *first.add(i * stride)).collect();
                            &apart
                        };
                        feed(buffer, samples);
                        level.fetch_max(loudness(samples).to_bits(), Ordering::Relaxed);
                    },
                )
            };
            input.installTapOnBus_bufferSize_format_block(
                0,
                1024,
                Some(&format),
                RcBlock::as_ptr(&tap),
            );
            engine.prepare();
            let take = Dictation {
                source: Source::Live {
                    engine: engine.clone(),
                    level,
                    open: true,
                },
                ears,
            };
            // Dropped, it lets go of the tap and gives the recognizer up.
            Ok(engine.startAndReturnError().is_ok().then_some(take))
        }
    }

    /// The fallback take: record to a temp `.caf`, metered for the waveform.
    fn start_file(heard: Sender<Heard>) -> Result<Dictation, Why> {
        unsafe {
            let file =
                std::env::temp_dir().join(format!("trek-dictate-{}.caf", std::process::id()));
            let Some(format) = AVAudioFormat::initWithCommonFormat_sampleRate_channels_interleaved(
                AVAudioFormat::alloc(),
                AVAudioCommonFormat::PCMFormatFloat32,
                44_100.,
                1,
                false,
            ) else {
                return Err(said!("dictation-no-setup"));
            };
            let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
            let recorder =
                AVAudioRecorder::initWithURL_format_error(AVAudioRecorder::alloc(), &url, &format)
                    .map_err(|e| e.localizedDescription().to_string())?;
            recorder.setMeteringEnabled(true);
            if !recorder.record() {
                return Err(said!("dictation-no-start"));
            }
            Ok(Dictation {
                source: Source::File {
                    recorder: Some(recorder),
                    file,
                    ours: true,
                },
                ears: Ears::Speech(Speech::new(heard, None, Arc::default())),
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use objc2_avf_audio::AVAudioFile;
        use objc2_foundation::NSOperationQueue;

        /// A live take against Speech itself, no mic: the recording in `TREK_DICTATE_FILE` (a
        /// take with pauses: `say -o take.aiff "The first sentence. [[slnc 3000]] The second
        /// one. [[slnc 3000]] And the third."`) goes to the take's request in real time, as the
        /// tap would hand it over, then ✓. The take's text has every word in
        /// `TREK_DICTATE_EXPECT` (default: first, second, third), in order. Ignored: it needs
        /// Speech already allowed for whatever runs it (it never asks), and a binary that
        /// declares it (an Info.plist linked into its `__TEXT,__info_plist`).
        #[test]
        #[ignore]
        fn a_take_with_pauses_keeps_every_segment() {
            let Some(path) = std::env::var_os("TREK_DICTATE_FILE") else {
                return;
            };
            let expect = std::env::var("TREK_DICTATE_EXPECT")
                .unwrap_or_else(|_| "first,second,third".into());
            assert_eq!(
                unsafe { SFSpeechRecognizer::authorizationStatus() },
                SFSpeechRecognizerAuthorizationStatus::Authorized,
                "Speech isn't allowed for this process"
            );
            let recognizer = speech_recognizer().expect("a recognizer");
            // Results on a queue of their own: nothing runs the main queue under the harness.
            unsafe { recognizer.setQueue(&NSOperationQueue::new()) };
            let (heard, results) = async_channel::unbounded();
            let speech = Speech::listen(recognizer, heard, Arc::default());
            unsafe {
                let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
                let file = AVAudioFile::initForReading_error(AVAudioFile::alloc(), &url)
                    .expect("the recording");
                let format = file.processingFormat();
                loop {
                    let buffer = AVAudioPCMBuffer::initWithPCMFormat_frameCapacity(
                        AVAudioPCMBuffer::alloc(),
                        &format,
                        1024,
                    )
                    .expect("a buffer");
                    if file.readIntoBuffer_frameCount_error(&buffer, 1024).is_err()
                        || buffer.frameLength() == 0
                    {
                        break;
                    }
                    if let Some((_, request)) = &speech.live
                        && let Ok(request) = request.lock()
                    {
                        request.appendAudioPCMBuffer(&buffer);
                    }
                    std::thread::sleep(Duration::from_secs_f64(
                        buffer.frameLength() as f64 / format.sampleRate(),
                    ));
                }
            }
            speech.end_audio();
            let until = std::time::Instant::now() + Duration::from_secs(20);
            let text = loop {
                match results.try_recv() {
                    Ok(Heard::Partial(t)) => eprintln!("partial: {t}"),
                    Ok(Heard::Final(t)) => break t.text,
                    Ok(Heard::Failed(why)) => panic!("the take failed: {why}"),
                    Err(_) if std::time::Instant::now() > until => panic!("no final text"),
                    Err(_) => std::thread::sleep(Duration::from_millis(20)),
                }
            };
            eprintln!("final: {text}");
            let lower = text.to_lowercase();
            let mut from = 0;
            for word in expect.split(',') {
                let at = lower[from..]
                    .find(&word.to_lowercase())
                    .unwrap_or_else(|| panic!("{word:?} missing from {text:?}"));
                from += at + word.len();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    /// Windows' backend, as Trek calls it, without opening anything: a test runs without package
    /// identity, which Windows' own recognizer never answers, so Trek dictates on this PC
    /// wherever its processor runs Whisper; Windows' voice typing is offered only where it
    /// can't, and never opens while Trek's own mic is there. Nothing online to allow, either.
    #[cfg(windows)]
    #[test]
    fn windows_dictates_on_this_pc_without_package_identity() {
        use crate::Access;
        use crate::windows as backend;
        assert!(!backend::packaged(), "a test runs without package identity");
        let ours = crate::local::engine::can_run();
        let engine = if ours {
            backend::Engine::Local
        } else {
            backend::Engine::None
        };
        assert_eq!(backend::engine(), engine);
        assert_eq!(backend::available(), ours);
        assert_eq!(
            backend::fallback().as_deref(),
            (!ours).then_some("Press Win+H to dictate")
        );
        assert_eq!(backend::tip(), "Dictate");
        if ours {
            assert!(
                !backend::open_system_dictation(),
                "Win+H never opens by itself"
            );
            assert_eq!(backend::speech_access(), Access::Granted);
            let model = backend::model().expect("the engine's model");
            assert_eq!(model.bytes, crate::local::model::BASE.bytes);
            // Until the model is there it's asked about, unless the microphone's switch is off.
            assert!(backend::offer().is_none_or(|m| m.bytes == model.bytes));
        }
    }

    #[test]
    fn levels_map_from_dbfs_and_samples() {
        assert_eq!(crate::loudness_db(-160.), 0.);
        assert_eq!(crate::loudness_db(0.), 1.);
        assert_eq!(crate::loudness_db(f32::NAN), 0.);
        assert_eq!(crate::loudness(&[]), 0.);
        assert!(crate::loudness(&[0.5, -0.5]) > 0.9);
    }
}
