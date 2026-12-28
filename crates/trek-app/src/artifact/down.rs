//! The system's web view, which every page and artifact runs in, didn't start: what that's called
//! for people, and what they can do about it. What the system said of it goes to the log alone.

use trek_i18n::{Said, said};

/// Trek's own words for a sandbox that didn't start, and for a system that has none in it (Linux:
/// `platform::sandbox_starts`).
pub const NO_SANDBOX: &str = "no sandbox";
pub const BOXED: &str = "in a container";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Down {
    WebView,
    Sandbox,
    /// Trek itself is in a container.
    Boxed,
    /// The window's own place for the view couldn't be made: the view isn't the matter.
    Place,
}

impl Down {
    /// What happened, as a sentence.
    pub fn what(self) -> Said {
        match self {
            Down::Sandbox => said!("artifact-down-sandbox"),
            Down::Boxed => said!("artifact-down-boxed"),
            Down::Place => said!("artifact-no-container"),
            Down::WebView if cfg!(windows) => said!("artifact-down-windows"),
            Down::WebView if cfg!(target_os = "macos") => said!("artifact-down-mac"),
            Down::WebView => said!("artifact-down-linux"),
        }
    }

    /// What to do about it, without a stop: an argument of the messages that say it.
    pub fn mend(self) -> Said {
        match self {
            Down::Sandbox => said!("artifact-mend-sandbox"),
            Down::Boxed => said!("artifact-mend-boxed"),
            Down::Place => said!("artifact-mend-restart"),
            Down::WebView if cfg!(windows) => said!("artifact-mend-windows"),
            Down::WebView if cfg!(target_os = "macos") => said!("artifact-mend-restart"),
            Down::WebView => said!("artifact-mend-linux"),
        }
    }

    pub fn words(self) -> Said {
        (self.what()).and(" ", said!("artifact-mend", mend = self.mend()))
    }

    /// What `words`, in English, are of, if they're of this at all: a page itself may be the
    /// matter too.
    pub fn of(words: &str) -> Option<Down> {
        [Down::WebView, Down::Sandbox, Down::Boxed, Down::Place]
            .into_iter()
            .find(|down| down.words() == words)
    }
}

/// The view didn't start, and the system says `why`: in words for people.
pub fn said(why: &str) -> Said {
    tracing::warn!("web view: didn't start: {why}");
    match why {
        NO_SANDBOX => Down::Sandbox,
        BOXED => Down::Boxed,
        _ if said!("artifact-no-container") == why => Down::Place,
        _ => Down::WebView,
    }
    .words()
}

/// `why` a page couldn't be shown, in the language Trek is in if it's of this.
pub fn shown(why: &str) -> String {
    match Down::of(why) {
        Some(down) => down.words().shown().into_owned(),
        None => why.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_view_that_didnt_start_is_said_without_the_systems_error() {
        let raw = "WebView2 error: WindowsError(Error { code: HRESULT(0x80070002), message: \
                   \"Package dependency criteria could not be resolved.\" })";
        let words = said(raw);
        for theirs in ["HRESULT", "WindowsError", "0x8007", "dependency"] {
            assert!(!words.contains(theirs), "{words}");
        }
        assert_eq!(Down::of(&words), Some(Down::WebView));
        let place = said!("artifact-no-container");
        for (why, down) in [
            (NO_SANDBOX, Down::Sandbox),
            (BOXED, Down::Boxed),
            (place.as_str(), Down::Place),
        ] {
            assert_eq!(Down::of(&said(why)), Some(down));
        }
        assert_eq!(Down::of("the page stopped."), None);
    }

    /// Kept in English, it's known again and shown in the language Trek is in.
    #[test]
    fn its_said_in_the_language_trek_is_in() {
        let kept = said("raw").to_string();
        trek_i18n::set(trek_i18n::by_code("it").unwrap());
        let down = Down::of(&kept);
        let shown = shown(&kept);
        trek_i18n::set(trek_i18n::english());
        assert_eq!(down, Some(Down::WebView));
        assert!(shown.contains("che mostra le pagine in Trek"), "{shown}");
        assert!(shown.ends_with('.') && !shown.contains("didn"), "{shown}");
    }
}
