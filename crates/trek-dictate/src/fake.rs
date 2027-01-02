//! Dictation without a microphone, for the UI tests. Under `test-support` every call lands here
//! instead of on the platform's recognizer: with no fake installed there's no dictation at all
//! (no mic, and asking says so), so no test ever opens a real microphone, and the layouts tests
//! check are the ones without a mic. `install` puts a fake on this thread (each GPUI test runs
//! on its own), and the test says what it allows and what it hears.
//!
//! The fake opens the mic as Windows does: on an ask that's allowed (`ensure_permission`), so a
//! take given up before it starts must be abandoned (`abandon`), and `mic_open` tells whether
//! anything still holds it. An ask can wait the way Windows' on-device engine's first one waits
//! for its speech model (`hold`, with `getting_ready` saying how far the download has got), and
//! abandoning it gives it up, as the engine stops the download.

use crate::names::Names;
use crate::tongues::{self, Tongue};
use crate::{Access, Heard, Progress, Recognizer};
use async_channel::Sender;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use trek_i18n::{Said, said};

thread_local! {
    static FAKE: RefCell<Option<Rc<RefCell<State>>>> = const { RefCell::new(None) };
}

struct State {
    available: bool,
    /// With `available` off: the system's own dictation is there (`fallback`).
    fallback: bool,
    /// What asking answers instead of `Ok`.
    refusal: Option<Said>,
    /// Asks wait for `answer` instead of being answered at once.
    holding: bool,
    pending: Vec<Sender<Result<(), Said>>>,
    /// What `start` fails with.
    start_error: Option<Said>,
    /// Asks allowed whose mic no take has claimed (or abandoned) yet.
    readied: usize,
    asked: usize,
    takes: usize,
    abandoned: usize,
    /// Times the system's own dictation was asked to open.
    system_opened: usize,
    /// The take alive now, and whether ✓ stopped its mic.
    alive: bool,
    finished: bool,
    heard: Option<Sender<Heard>>,
    /// What the last take was told to listen for.
    names: Arc<Names>,
    /// Times it was told to get ready.
    warmed: usize,
    level: f32,
    /// A download the asks wait for, and how far it has got.
    progress: Option<Progress>,
    /// A model to say yes to first, and whether the test's user has.
    offer: Option<crate::Model>,
    agreed: bool,
    /// The speech model kept here (`model`).
    model: Option<crate::Model>,
    recognizer: Recognizer,
    languages: Vec<Tongue>,
    /// The language chosen, as the app last said, and as the last ask found it.
    language: Option<String>,
    asked_in: Option<String>,
}

/// The fake for this thread, while it lives.
pub struct Fake(Rc<RefCell<State>>);

/// Put a fake in for this thread's dictation: the mic shows, asking allows it, and a take opens
/// live, hearing what the test says (`hear`).
pub fn install() -> Fake {
    let state = Rc::new(RefCell::new(State {
        available: true,
        fallback: false,
        refusal: None,
        holding: false,
        pending: Vec::new(),
        start_error: None,
        readied: 0,
        asked: 0,
        takes: 0,
        abandoned: 0,
        system_opened: 0,
        alive: false,
        finished: false,
        heard: None,
        names: Arc::default(),
        warmed: 0,
        level: 0.,
        progress: None,
        offer: None,
        agreed: false,
        model: None,
        recognizer: Recognizer::Whisper,
        languages: tongues::ALL.to_vec(),
        language: None,
        asked_in: None,
    }));
    FAKE.with(|f| *f.borrow_mut() = Some(state.clone()));
    Fake(state)
}

impl Drop for Fake {
    fn drop(&mut self) {
        FAKE.with(|f| {
            let mut f = f.borrow_mut();
            if f.as_ref().is_some_and(|s| Rc::ptr_eq(s, &self.0)) {
                *f = None;
            }
        });
    }
}

impl Fake {
    /// Asking is turned down: `why` is what the composer says.
    pub fn refuse(&self, why: impl Into<Said>) {
        self.0.borrow_mut().refusal = Some(why.into());
    }

    /// Trek can't dictate here (no recognizer): no mic, except a dimmed one pointing to the
    /// system's own dictation where the platform the test pretends to be has one. Asking says
    /// `why`.
    pub fn unavailable(&self, why: impl Into<Said>) {
        let mut s = self.0.borrow_mut();
        s.available = false;
        s.fallback = true;
        s.refusal = Some(why.into());
    }

    /// Dictation needs a speech model of `bytes` that has to be said yes to first, as on
    /// Windows and Linux.
    pub fn offer_model(&self, bytes: u64) {
        self.0.borrow_mut().offer = Some(crate::Model {
            name: said!("dictation-model"),
            bytes,
            on_disk: false,
            folder: None,
        });
    }

    /// Dictation runs a speech model of `bytes`, downloaded already.
    pub fn keep_model(&self, bytes: u64) {
        self.0.borrow_mut().model = Some(crate::Model {
            name: said!("dictation-model"),
            bytes,
            on_disk: true,
            folder: None,
        });
    }

    /// `recognizer` hears the takes, and knows the languages `tags` name.
    pub fn recognizes(&self, recognizer: Recognizer, tags: &[&str]) {
        let mut s = self.0.borrow_mut();
        s.recognizer = recognizer;
        s.languages = tongues::named(&tags.iter().map(|t| t.to_string()).collect::<Vec<_>>());
    }

    /// The language the last ask was to be heard in (`None`: the recognizer's to settle).
    pub fn asked_in(&self) -> Option<String> {
        self.0.borrow().asked_in.clone()
    }

    /// The model's download was said yes to.
    pub fn agreed(&self) -> bool {
        self.0.borrow().agreed
    }

    /// Asks wait, as the system's prompt (or Windows readying its recognizer) does, until `answer`.
    pub fn hold(&self) {
        self.0.borrow_mut().holding = true;
    }

    /// Answer the asks waiting, and those to come at once.
    pub fn answer(&self) {
        let pending = {
            let mut s = self.0.borrow_mut();
            s.holding = false;
            std::mem::take(&mut s.pending)
        };
        for reply in pending {
            answer(&self.0, reply);
        }
    }

    /// The take fails to start, saying `why`.
    pub fn fail_start(&self, why: impl Into<Said>) {
        self.0.borrow_mut().start_error = Some(why.into());
    }

    /// What the take hears, as the recognizer would say it.
    pub fn hear(&self, heard: Heard) {
        if let Some(tx) = self.0.borrow().heard.as_ref() {
            let _ = tx.try_send(heard);
        }
    }

    /// How loud the mic is, for the waveform.
    pub fn set_level(&self, level: f32) {
        self.0.borrow_mut().level = level;
    }

    /// A download the held asks wait for has got this far (`None`: there's none).
    pub fn downloading(&self, progress: Option<Progress>) {
        self.0.borrow_mut().progress = progress;
    }

    /// Asks waiting to be answered.
    pub fn waiting(&self) -> usize {
        self.0.borrow().pending.len()
    }

    /// A take is open and its mic hasn't been stopped by ✓.
    pub fn listening(&self) -> bool {
        let s = self.0.borrow();
        s.alive && !s.finished
    }

    /// Anything holds the mic: a take listening, or an allowed ask no take has claimed.
    pub fn mic_open(&self) -> bool {
        self.listening() || self.0.borrow().readied > 0
    }

    /// ✓ stopped the take's mic.
    pub fn finished(&self) -> bool {
        self.0.borrow().finished
    }

    /// Asks so far.
    pub fn asked(&self) -> usize {
        self.0.borrow().asked
    }

    /// Takes started so far.
    pub fn takes(&self) -> usize {
        self.0.borrow().takes
    }

    /// The names the last take was given.
    pub fn names(&self) -> Arc<Names> {
        self.0.borrow().names.clone()
    }

    /// Times it was told a take may be coming.
    pub fn warmed(&self) -> usize {
        self.0.borrow().warmed
    }

    /// Asks given up before their take started.
    pub fn abandoned(&self) -> usize {
        self.0.borrow().abandoned
    }

    /// Times the mic asked for the system's own dictation (Windows' voice typing) to open.
    pub fn system_opened(&self) -> usize {
        self.0.borrow().system_opened
    }
}

fn installed() -> Option<Rc<RefCell<State>>> {
    FAKE.with(|f| f.borrow().clone())
}

fn answer(state: &Rc<RefCell<State>>, reply: Sender<Result<(), Said>>) {
    let refusal = state.borrow().refusal.clone();
    let answer = match refusal {
        Some(why) => Err(why),
        None => {
            state.borrow_mut().readied += 1;
            Ok(())
        }
    };
    let _ = reply.try_send(answer);
}

/// What asking says in a test that installed no fake.
const NONE_HERE: &str = "No dictation in this test.";

pub(crate) fn available() -> bool {
    installed().is_some_and(|s| s.borrow().available)
}

pub(crate) fn recognizer() -> Option<Recognizer> {
    let state = installed()?;
    let s = state.borrow();
    s.available.then_some(s.recognizer)
}

pub(crate) fn languages() -> Vec<Tongue> {
    installed().map_or(Vec::new(), |s| s.borrow().languages.clone())
}

pub(crate) fn speak_in(tag: Option<&str>) {
    if let Some(state) = installed() {
        state.borrow_mut().language = tag.map(String::from);
    }
}

pub(crate) fn fallback() -> Option<Said> {
    let s = installed()?;
    let s = s.borrow();
    if !s.available && s.fallback {
        trek_words::words()
            .dictate_fallback
            .map(|_| said!("composer-dictate-system"))
    } else {
        None
    }
}

pub(crate) fn ensure_permission(reply: Sender<Result<(), Said>>) {
    let Some(state) = installed() else {
        let _ = reply.try_send(Err(NONE_HERE.into()));
        return;
    };
    let holding = {
        let mut s = state.borrow_mut();
        s.asked += 1;
        s.asked_in = s.language.clone();
        s.holding
    };
    if holding {
        state.borrow_mut().pending.push(reply);
    } else {
        answer(&state, reply);
    }
}

pub(crate) fn start(heard: Sender<Heard>, names: Arc<Names>) -> Result<Take, Said> {
    let state = installed().ok_or(NONE_HERE)?;
    let mut s = state.borrow_mut();
    if let Some(why) = s.start_error.clone() {
        return Err(why);
    }
    s.readied = s.readied.saturating_sub(1);
    s.takes += 1;
    s.alive = true;
    s.finished = false;
    s.heard = Some(heard);
    s.names = names;
    drop(s);
    Ok(Take(state))
}

pub(crate) fn open_system_dictation() -> bool {
    if let Some(state) = installed() {
        state.borrow_mut().system_opened += 1;
    }
    false
}

pub(crate) fn warm() {
    if let Some(state) = installed() {
        state.borrow_mut().warmed += 1;
    }
}

/// An ask still waiting is given up (its answer never comes, and with none left waiting the
/// download stops); otherwise the mic an allowed ask opened is let go of.
pub(crate) fn abandon() {
    if let Some(state) = installed() {
        let mut s = state.borrow_mut();
        s.abandoned += 1;
        if s.pending.is_empty() {
            s.readied = s.readied.saturating_sub(1);
        } else {
            s.pending.remove(0);
            if s.pending.is_empty() {
                s.progress = None;
            }
        }
    }
}

pub(crate) fn tip() -> Said {
    crate::dictate()
}

pub(crate) fn getting_ready() -> Option<Progress> {
    installed().and_then(|s| s.borrow().progress)
}

pub(crate) fn model() -> Option<crate::Model> {
    installed()?.borrow().model.clone()
}

pub(crate) fn offer() -> Option<crate::Model> {
    let state = installed()?;
    let s = state.borrow();
    s.offer.clone().filter(|_| !s.agreed)
}

pub(crate) fn agree() {
    if let Some(state) = installed() {
        state.borrow_mut().agreed = true;
    }
}

pub(crate) fn remove_model() -> Result<(), Said> {
    Ok(())
}

pub(crate) fn mic_access() -> Access {
    if installed().is_some() {
        Access::Granted
    } else {
        Access::Unavailable
    }
}

pub(crate) fn speech_access() -> Access {
    mic_access()
}

pub(crate) fn ask(done: impl Fn(bool)) {
    done(installed().is_some())
}

/// A fake take: alive until it drops, as a real one holds the mic.
pub struct Take(Rc<RefCell<State>>);

impl Take {
    pub fn live(&self) -> bool {
        true
    }

    pub fn level(&self) -> f32 {
        let s = self.0.borrow();
        if s.finished { 0. } else { s.level }
    }

    pub fn finish(&mut self) {
        self.0.borrow_mut().finished = true;
    }

    pub fn grace(&self) -> std::time::Duration {
        crate::GRACE
    }
}

impl Drop for Take {
    fn drop(&mut self) {
        let mut s = self.0.borrow_mut();
        s.alive = false;
        s.heard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_fake_there_is_no_dictation() {
        assert!(!crate::available());
        assert_eq!(crate::fallback(), None);
        let (reply, answer) = async_channel::bounded(1);
        crate::ensure_permission(reply);
        assert_eq!(answer.try_recv().unwrap(), Err(NONE_HERE.into()));
        let (heard, _) = async_channel::unbounded();
        assert!(crate::start(heard, Default::default()).is_err());
        assert_eq!(crate::mic_access(), Access::Unavailable);
    }

    #[test]
    fn a_take_hears_what_the_test_says_and_lets_go_when_dropped() {
        let fake = install();
        assert!(crate::available());
        let (reply, answer) = async_channel::bounded(1);
        crate::ensure_permission(reply);
        assert_eq!(answer.try_recv().unwrap(), Ok(()));
        assert!(fake.mic_open(), "allowed: the mic is open for the take");
        let (heard, results) = async_channel::unbounded();
        let mut take = crate::start(heard, Default::default()).unwrap();
        assert!(take.live() && fake.listening());
        fake.set_level(0.5);
        assert_eq!(take.level(), 0.5);
        fake.hear(Heard::Partial("hello".into()));
        assert_eq!(results.try_recv().unwrap(), Heard::Partial("hello".into()));
        take.finish();
        assert!(fake.finished() && !fake.listening());
        assert_eq!(take.level(), 0., "the mic is off");
        drop(take);
        assert!(!fake.mic_open());
        assert_eq!((fake.asked(), fake.takes()), (1, 1));
    }

    #[test]
    fn held_asks_wait_and_abandoning_one_lets_go_of_its_mic() {
        let fake = install();
        fake.hold();
        let (reply, answer) = async_channel::bounded(1);
        crate::ensure_permission(reply);
        assert!(answer.try_recv().is_err(), "still asking");
        fake.answer();
        assert_eq!(answer.try_recv().unwrap(), Ok(()));
        assert!(fake.mic_open());
        crate::abandon();
        assert!(!fake.mic_open());
        assert_eq!(fake.abandoned(), 1);
    }

    #[test]
    fn an_ask_waiting_on_a_download_is_given_up_by_abandoning_it() {
        let fake = install();
        fake.hold();
        let ten = Progress {
            done: 10,
            total: 100,
        };
        fake.downloading(Some(ten));
        let (reply, answer) = async_channel::bounded(1);
        crate::ensure_permission(reply);
        assert_eq!(crate::getting_ready(), Some(ten));
        assert_eq!(fake.waiting(), 1);
        crate::abandon();
        assert_eq!(fake.waiting(), 0);
        assert_eq!(
            crate::getting_ready(),
            None,
            "nothing waits: the download stops"
        );
        assert!(
            answer.try_recv().is_err() && answer.is_closed(),
            "its answer never comes"
        );
        assert!(!fake.mic_open());
        assert_eq!(fake.abandoned(), 1);
    }

    #[test]
    fn a_refusal_or_a_failed_start_says_why() {
        let fake = install();
        fake.refuse("No.");
        let (reply, answer) = async_channel::bounded(1);
        crate::ensure_permission(reply);
        assert_eq!(answer.try_recv().unwrap(), Err("No.".into()));
        assert!(!fake.mic_open());
        fake.fail_start("Busy.");
        let (heard, _) = async_channel::unbounded();
        assert_eq!(
            crate::start(heard, Default::default()).err(),
            Some("Busy.".into())
        );
        fake.unavailable("Not here.");
        assert!(!crate::available());
        // Dropping the fake puts things back as they were: no dictation.
        drop(fake);
        assert!(!crate::available());
        assert_eq!(crate::fallback(), None);
    }
}
