//! Dictation on Linux: Whisper on the computer itself (`crate::local`), over the desktop's default
//! microphone as its sound server records it (`capture`: PipeWire's or PulseAudio's). There's no
//! recognizer of the system's to turn to, and no switch to read: a desktop asks nothing of an app
//! that isn't sandboxed, so what's in the way (no microphone, a muted one, no sound server) is
//! said when the mic opens.
//!
//! The speech model is a download the user is asked about first, with its size (`offer`): the
//! composer's mic asks in its own row, and whoever else wants a take without it (a Study card) is
//! told to click that.

pub mod capture;
pub mod http;

use crate::local::engine;
use crate::names::Names;
use crate::problem::Problem;
use crate::{Access, Heard};
use async_channel::Sender;
use std::sync::Arc;
use trek_i18n::{Said, said};

pub use engine::Take as Dictation;
pub use engine::{abandon, agree, getting_ready, remove_model, warm};

/// What the composer says of a problem here.
pub(crate) fn say(problem: &Problem) -> Said {
    problem.sentence_on_linux()
}

/// No problem here calls for more than its sentence: there's no settings page to open.
pub(crate) fn settle(_: &Problem) {}

/// Whether the mic button shows: this computer's processor can run Whisper as Trek builds it.
pub fn available() -> bool {
    engine::can_run()
}

pub fn recognizer() -> Option<crate::Recognizer> {
    available().then_some(crate::Recognizer::Whisper)
}

pub fn languages() -> Vec<crate::tongues::Tongue> {
    crate::tongues::ALL.to_vec()
}

/// Where it can't, a dimmed mic stays, and clicking it says why.
pub fn fallback() -> Option<Said> {
    (!available()).then(|| said!("dictation-linux-none"))
}

pub fn tip() -> Said {
    crate::dictate()
}

pub fn open_system_dictation() -> bool {
    false
}

/// `reply` hears `Ok` once the model is loaded and the mic is open, or why not.
pub fn ensure_permission(reply: Sender<Result<(), Said>>) {
    if available() {
        engine::open(reply);
    } else {
        let _ = reply.try_send(Err(say(&Problem::CantRun)));
    }
}

/// The take: it takes the recording `ensure_permission` opened.
pub fn start(heard: Sender<Heard>, _: Arc<Names>) -> Result<Dictation, Said> {
    if available() {
        engine::claim(heard)
    } else {
        Err(say(&Problem::CantRun))
    }
}

/// The model to ask about: never where it couldn't be used.
pub fn offer() -> Option<crate::Model> {
    engine::offer().filter(|_| available())
}

pub fn model() -> Option<crate::Model> {
    available().then(engine::model)
}

/// Nothing to allow: a desktop asks an app outside a sandbox for neither.
pub fn mic_access() -> Access {
    Access::Granted
}

pub fn speech_access() -> Access {
    if available() {
        Access::Granted
    } else {
        Access::Unavailable
    }
}

pub fn ask_mic(done: impl Fn(bool) + Send + Sync + 'static) {
    done(true)
}

pub fn ask_speech(done: impl Fn(bool) + Send + Sync + 'static) {
    done(available())
}

/// A recording decoded on this computer as a take.
#[cfg(feature = "shots")]
pub fn transcribe_file(file: std::path::PathBuf, heard: Sender<Heard>) -> Result<Dictation, Said> {
    if available() {
        engine::transcribe_file(file, heard)
    } else {
        Err(say(&Problem::CantRun))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Linux's backend as Trek calls it, before the model is there: the mic shows where the
    /// processor runs Whisper, the model is offered with its size, and until it's agreed to an ask
    /// is told what's missing and downloads nothing.
    #[test]
    fn the_model_is_asked_about_before_it_is_downloaded() {
        if !available() {
            assert!(fallback().is_some() && model().is_none() && offer().is_none());
            return;
        }
        let dir = std::env::temp_dir().join(format!("trek-dictate-ask-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        crate::keep_data_in(|| {
            std::env::temp_dir().join(format!("trek-dictate-ask-{}", std::process::id()))
        });
        assert_eq!(fallback(), None);
        let offered = offer().expect("the model to ask about");
        assert_eq!(offered.bytes, crate::local::model::BASE.bytes);
        assert!(!offered.on_disk);
        let (reply, answer) = async_channel::bounded(1);
        ensure_permission(reply);
        assert_eq!(
            answer.recv_blocking().expect("an answer"),
            Err(say(&Problem::NotAgreed))
        );
        assert_eq!(getting_ready(), None);
        assert!(!dir.exists(), "nothing was downloaded, or made for it");
    }
}
