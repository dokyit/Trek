//! Why dictation couldn't start, or stopped, and what the composer says about it: Windows' own
//! recognizer's reasons, and those of the on-device engine (`local`) on Windows and on Linux. The
//! sentences name the platform's own things (`sentence` for a PC, `sentence_on_linux`), and are
//! plain code every platform's tests run.

use trek_i18n::{Said, said};

/// `SpeechRecognitionResultStatus`, as Windows numbers it.
pub mod status {
    pub const SUCCESS: i32 = 0;
    pub const TOPIC_LANGUAGE_NOT_SUPPORTED: i32 = 1;
    pub const GRAMMAR_LANGUAGE_MISMATCH: i32 = 2;
    pub const GRAMMAR_COMPILATION_FAILURE: i32 = 3;
    pub const AUDIO_QUALITY_FAILURE: i32 = 4;
    pub const USER_CANCELED: i32 = 5;
    pub const UNKNOWN: i32 = 6;
    pub const TIMEOUT_EXCEEDED: i32 = 7;
    pub const PAUSE_LIMIT_EXCEEDED: i32 = 8;
    pub const NETWORK_FAILURE: i32 = 9;
    pub const MICROPHONE_UNAVAILABLE: i32 = 10;
}

/// Why dictation couldn't start, or stopped: each way the system refuses has a sentence that
/// says what to do about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Settings › Privacy & security › Speech › Online speech recognition is off, and Windows
    /// dictates only with it on (`0x80045509`, "the privacy statement was declined").
    OnlineSpeechOff,
    /// An organization turned online speech recognition off for this PC (the
    /// `AllowInputPersonalization` policy).
    OnlineSpeechManaged,
    /// The microphone is off for desktop apps, or for the whole PC, in Settings › Privacy &
    /// security › Microphone (`E_ACCESSDENIED`).
    MicrophoneOff,
    /// No microphone to listen with (`0x80070490`, an unplugged one, or a session that
    /// completed as `MicrophoneUnavailable`).
    NoMicrophone,
    /// Another app has the microphone to itself (`AUDCLNT_E_DEVICE_IN_USE`).
    MicrophoneBusy,
    /// The microphone is muted in Windows (its key, or Sound settings): it would hear only
    /// silence, and the take would end with nothing and no word why.
    MicrophoneMuted,
    /// The speech service couldn't be reached (`NetworkFailure`, or WinINet's errors).
    Offline,
    /// Windows can't dictate in its speech language (named, when Windows said).
    Language(String),
    /// Windows' speech recognition isn't on this PC: its class isn't registered, or this process
    /// can't make one.
    Unavailable,
    /// Windows didn't answer in time.
    NoAnswer,
    /// The sound from the microphone was too poor to make out (`AudioQualityFailure`).
    Unclear,
    /// The session ended for a reason Windows didn't give (`Unknown`).
    Stopped,
    /// Anything else, by its code (an HRESULT, or a status that can't be told apart).
    Code(u32),
    // Trek's on-device engine (`local`):
    /// The speech model has to be downloaded first, and the internet couldn't be reached.
    ModelOffline,
    /// The speech model's download stopped part of the way: why, in a few words.
    ModelDownload(Said),
    /// The download finished but wasn't the model (its checksum), so it was deleted.
    ModelCorrupt,
    /// No room on the disk for the speech model.
    NoRoom,
    /// The speech model is on disk but Whisper couldn't load it, so it was deleted.
    ModelUnusable,
    /// Trek doesn't know its data folder, so there's nowhere to keep the model (the app tells
    /// it at launch: only a build that doesn't would say this).
    NoDataFolder,
    /// Whisper failed on the recording: why, in its words.
    Transcribe(String),
    /// There was speech, and Whisper made no words of it, however it was asked.
    Unmade,
    /// This processor can't run the on-device engine (it needs AVX2), and there's no other.
    CantRun,
    /// The speech model isn't here, and nobody has said yes to downloading it (`crate::agree`).
    NotAgreed,
    // Linux's microphone (`linux::capture`):
    /// Neither PulseAudio nor PipeWire's stand-in for it is there to record through.
    NoSoundServer,
}

/// Windows' settings pages for the two switches dictation needs on.
pub const SPEECH_PAGE: &str = "ms-settings:privacy-speech";
pub const MICROPHONE_PAGE: &str = "ms-settings:privacy-microphone";

impl Problem {
    /// The problem an HRESULT from a WinRT or COM call stands for.
    pub fn from_code(code: i32) -> Problem {
        match code as u32 {
            // SPERR_PRIVACY_STATEMENT_DECLINED (the speech privacy policy wasn't accepted).
            0x8004_5509 => Problem::OnlineSpeechOff,
            // E_ACCESSDENIED: the microphone's privacy switch.
            0x8007_0005 => Problem::MicrophoneOff,
            // E_NOTFOUND (no default capture endpoint), AUDCLNT_E_DEVICE_INVALIDATED (unplugged).
            0x8007_0490 | 0x8889_0004 => Problem::NoMicrophone,
            // AUDCLNT_E_DEVICE_IN_USE: another app opened it in exclusive mode.
            0x8889_000A => Problem::MicrophoneBusy,
            // WinINet: timed out, name not resolved, can't connect, aborted, reset.
            0x8007_2EE2 | 0x8007_2EE7 | 0x8007_2EFD | 0x8007_2EFE | 0x8007_2EFF => Problem::Offline,
            // REGDB_E_CLASSNOTREG, ERROR_MOD_NOT_FOUND (the class's DLL is gone), and
            // APPMODEL_ERROR_NO_PACKAGE (an API that wants package identity, which Trek hasn't).
            0x8004_0154 | 0x8007_007E | 0x8007_3D54 => Problem::Unavailable,
            code => Problem::Code(code),
        }
    }

    /// The problem a completed session's status stands for, if it's one: silence ending the
    /// session, a pause too long, and a session called off aren't, and keep what was heard.
    pub fn ending(status: i32, language: &str) -> Option<Problem> {
        match status {
            status::SUCCESS
            | status::USER_CANCELED
            | status::TIMEOUT_EXCEEDED
            | status::PAUSE_LIMIT_EXCEEDED => None,
            status => Some(Problem::failed(status, language)),
        }
    }

    /// Compiling the dictation constraint: anything but success is a reason not to start.
    pub fn compiling(status: i32, language: &str) -> Option<Problem> {
        (status != status::SUCCESS).then(|| Problem::failed(status, language))
    }

    fn failed(status: i32, language: &str) -> Problem {
        match status {
            status::TOPIC_LANGUAGE_NOT_SUPPORTED | status::GRAMMAR_LANGUAGE_MISMATCH => {
                Problem::Language(language.trim().to_string())
            }
            status::AUDIO_QUALITY_FAILURE => Problem::Unclear,
            status::NETWORK_FAILURE => Problem::Offline,
            status::MICROPHONE_UNAVAILABLE => Problem::NoMicrophone,
            status::UNKNOWN => Problem::Stopped,
            status => Problem::Code(status as u32),
        }
    }

    /// What the composer says (and, when a take stops on its own, after "Dictation stopped:").
    pub fn sentence(&self) -> Said {
        let size = crate::local::model::size(&crate::local::model::BASE);
        match self {
            Problem::OnlineSpeechOff => said!("dictation-online-off"),
            Problem::OnlineSpeechManaged => said!("dictation-online-managed"),
            Problem::MicrophoneOff => said!("dictation-microphone-off"),
            Problem::NoMicrophone => said!("dictation-no-microphone"),
            Problem::MicrophoneBusy => said!("dictation-microphone-busy"),
            Problem::MicrophoneMuted => said!("dictation-microphone-muted"),
            Problem::Offline => said!("dictation-offline"),
            Problem::Language(name) if name.is_empty() => said!("dictation-language-unnamed"),
            Problem::Language(name) => said!("dictation-language", language = name),
            Problem::Unavailable => said!("dictation-unavailable"),
            Problem::NoAnswer => said!("dictation-no-answer"),
            Problem::Unclear => said!("dictation-unclear"),
            Problem::Stopped => said!("dictation-ended-unexplained"),
            Problem::Code(code) => said!("dictation-code", code = format!("0x{code:08X}")),
            Problem::ModelOffline => said!("dictation-model-offline", size = size),
            Problem::ModelDownload(why) => said!("dictation-model-stopped", why = why),
            Problem::ModelCorrupt => said!("dictation-model-corrupt"),
            Problem::NoRoom => said!("dictation-no-room", size = size),
            Problem::ModelUnusable => said!("dictation-model-unusable"),
            Problem::NoDataFolder => said!("dictation-no-folder"),
            Problem::Transcribe(why) => said!("dictation-not-transcribed", why = why),
            Problem::Unmade => said!("dictation-unmade"),
            Problem::CantRun => said!("dictation-cant-run"),
            Problem::NotAgreed => said!("dictation-not-agreed", size = size),
            Problem::NoSoundServer => said!("dictation-no-sound"),
        }
    }

    /// The same on Linux, where the microphone is the desktop's sound server's and there's no
    /// recognizer of the system's: nothing in it names Windows.
    pub fn sentence_on_linux(&self) -> Said {
        let size = crate::local::model::size(&crate::local::model::BASE);
        match self {
            Problem::MicrophoneOff => said!("dictation-linux-microphone-off"),
            Problem::NoMicrophone => said!("dictation-linux-no-microphone"),
            Problem::MicrophoneMuted => said!("dictation-linux-microphone-muted"),
            Problem::NoSoundServer => said!("dictation-linux-no-sound"),
            Problem::ModelOffline => said!("dictation-linux-model-offline", size = size),
            Problem::NoRoom => said!("dictation-linux-no-room", size = size),
            Problem::CantRun => said!("dictation-linux-cant-run"),
            Problem::Code(code) => said!("dictation-linux-code", code = code.to_string()),
            // The model's and Whisper's own, which name no platform.
            Problem::ModelDownload(_)
            | Problem::ModelCorrupt
            | Problem::ModelUnusable
            | Problem::NoDataFolder
            | Problem::Transcribe(_)
            | Problem::Unmade
            | Problem::NotAgreed => self.sentence(),
            // Only Windows' recognizer has the rest.
            Problem::NoAnswer
            | Problem::MicrophoneBusy
            | Problem::OnlineSpeechOff
            | Problem::OnlineSpeechManaged
            | Problem::Offline
            | Problem::Language(_)
            | Problem::Unavailable
            | Problem::Unclear
            | Problem::Stopped => said!("dictation-linux-no-answer"),
        }
    }

    /// What a failed download of the speech model is to the user; `None` for one given up.
    pub fn fetching(failed: &crate::local::model::Fetch) -> Option<Problem> {
        use crate::local::model::Fetch;
        Some(match failed {
            Fetch::Offline => Problem::ModelOffline,
            Fetch::Status(status) => {
                Problem::ModelDownload(said!("dictation-model-status", status = status.to_string()))
            }
            Fetch::Interrupted => Problem::ModelDownload(said!("dictation-model-dropped")),
            Fetch::Corrupt => Problem::ModelCorrupt,
            Fetch::NoRoom => Problem::NoRoom,
            Fetch::Disk(why) => {
                Problem::ModelDownload(said!("dictation-model-not-saved", error = why))
            }
            Fetch::Cancelled => return None,
        })
    }

    /// Nothing the user can do about it in Trek (no recognizer, an organization's policy): the
    /// mic dims for the rest of the session and points to Windows' own dictation.
    pub fn lasting(&self) -> bool {
        matches!(self, Problem::Unavailable | Problem::OnlineSpeechManaged)
    }

    /// The Settings page of a privacy switch that's off, which opens the first time it's in the
    /// way, as macOS shows its prompt once. Other problems only say where to look.
    pub fn switch(&self) -> Option<&'static str> {
        match self {
            Problem::OnlineSpeechOff => Some(SPEECH_PAGE),
            Problem::MicrophoneOff => Some(MICROPHONE_PAGE),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every way the on-device engine and Linux's microphone fail has a whole sentence there, and
    /// none sends a Linux user to Windows' settings or calls the computer a PC.
    #[test]
    fn linux_sentences_name_nothing_of_windows() {
        for problem in [
            Problem::MicrophoneOff,
            Problem::NoMicrophone,
            Problem::MicrophoneBusy,
            Problem::MicrophoneMuted,
            Problem::NoAnswer,
            Problem::Code(6),
            Problem::ModelOffline,
            Problem::ModelDownload("the connection dropped".into()),
            Problem::ModelCorrupt,
            Problem::NoRoom,
            Problem::ModelUnusable,
            Problem::NoDataFolder,
            Problem::Transcribe("failed to encode".into()),
            Problem::Unmade,
            Problem::CantRun,
            Problem::NotAgreed,
            Problem::NoSoundServer,
        ] {
            let s = problem.sentence_on_linux();
            assert!(s.ends_with('.'), "{problem:?}: {s}");
            for theirs in ["Windows", "PC", "Win+H", "Mac", "Settings ›"] {
                assert!(!s.contains(theirs), "{problem:?}: {s}");
            }
        }
        assert_eq!(
            Problem::NotAgreed.sentence_on_linux(),
            "Dictation needs its speech model (141 MB) first. Click the mic in the message box to download it."
        );
    }
}
