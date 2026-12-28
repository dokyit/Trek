//! Why a request isn't done, as the person reads it: what happened, what they can do about it,
//! and the buttons that do just that. Never one that can't help yet.

use super::moment::Do;
use trek_agents::opencode_free;
use trek_core::designs::chat::{Fault, Why};
use trek_core::recover::{self, Failure};
use trek_i18n::said;

/// How much of an agent's own reason is said on the board.
const SAYS: usize = 160;

/// What an agent's error comes to. `limit`: it says itself that it's a limit.
pub(super) fn of_error(error: &str, limit: bool) -> Fault {
    if error.starts_with(said!("error-no-model").as_str())
        || opencode_free::nothing_to_start_on(error)
    {
        return Fault::NoModel;
    }
    if limit || opencode_free::limit_reached(error) {
        return Fault::Limit;
    }
    if crate::workspace::signed_out(error) {
        return Fault::SignedOut;
    }
    if error.starts_with(said!("error-disk-full").as_str()) {
        return Fault::DiskFull;
    }
    match recover::classify(error) {
        Failure::Network => Fault::Offline,
        Failure::Server => Fault::Busy,
        Failure::Crash => Fault::Crashed,
        Failure::OutputLimit => Fault::TooLong,
        Failure::UserStop => Fault::Stopped,
        Failure::Other if recover::refused(error) => Fault::Refused,
        Failure::Other => Fault::Agent,
    }
}

/// The first line of `text`, or as much of it as fits, without a stop at its end.
pub(super) fn first_words(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim();
    let line = match line.char_indices().nth(SAYS) {
        None => line.to_string(),
        Some((at, _)) => {
            let cut = &line[..at];
            let cut = cut.rsplit_once(' ').map_or(cut, |(whole, _)| whole);
            format!("{}…", cut.trim_end_matches(|c: char| !c.is_alphanumeric()))
        }
    };
    line.trim_end_matches('.').to_string()
}

/// How things stand now, which may be better than they were.
#[derive(Debug, Clone, Default)]
pub(super) struct Now {
    /// Who was at it, by name. Empty: nobody knows any more.
    pub agent: String,
    /// Its thread can go on where it was.
    pub goes_on: bool,
    /// Who'd be asked now, when that's another agent or model than it was.
    pub other: Option<String>,
    /// The agent's sign-in is one Trek can start.
    pub signs_in: bool,
    pub signed_in: bool,
}

/// What happened, in a sentence.
pub(crate) fn what(why: Option<&Why>, agent: &str) -> String {
    let who = if agent.is_empty() { "The agent" } else { agent };
    let Some(Why { fault, said }) = why else {
        return super::work::CLOSED.into();
    };
    let said = first_words(said);
    let because = |what: &str, instead: &str| match said.is_empty() {
        true => format!("{what}{instead}."),
        false if said.ends_with(['!', '?', '…']) => format!("{what}: {said}"),
        false => format!("{what}: {said}."),
    };
    match fault {
        Fault::NoModel => "No model is picked for this agent.".into(),
        Fault::SignedOut => format!("{who} is signed out."),
        Fault::Refused => because(&format!("{who} couldn’t do this"), " with that model"),
        Fault::Offline => "The connection was gone for too long.".into(),
        Fault::Busy => format!("{who}’s service was too busy, or down."),
        Fault::Limit => format!("{who} is at its limit for now."),
        Fault::Crashed => format!("{who} quit before this was done."),
        Fault::TooLong => format!("{who} wrote more than its model can at once."),
        Fault::DiskFull => "This computer’s disk is full.".into(),
        Fault::Unsaved => because("What was made couldn’t be saved", ""),
        Fault::NeverBegan => format!("{who} didn’t start."),
        Fault::Agent => because(&format!("{who} stopped"), " and didn’t say why"),
        Fault::Stopped => "This was stopped in its thread.".into(),
        Fault::ThreadGone => "The thread this was done in is gone.".into(),
        Fault::NoPage => format!("{who} finished and made no page."),
        Fault::Unshown => because("The page it made couldn’t be shown", ""),
        Fault::NoFit => "The new part didn’t fit where the old one was.".into(),
        Fault::PartGone => "That part isn’t on the page any more.".into(),
        Fault::PartTooLarge => "That part is too large to be changed alone.".into(),
        Fault::Other => because("That didn’t work", ""),
    }
}

/// What happened and what to do now, and what does it: the first is the main button, and Return.
pub(super) fn says(why: Option<&Why>, now: &Now) -> (String, Vec<Do>) {
    let what = what(why, &now.agent);
    let fault = why.map(|w| w.fault);
    let (go, on, over) = match now.goes_on {
        true => (
            Do::GoOn,
            "Its agent can go on from where it was.",
            "its agent can go on",
        ),
        false => (Do::Again, "Try again to start it over.", "try again"),
    };
    let say = |to_do: &str| format!("{what} {to_do}");
    // It was for one agent or model, and another one is picked by now: that's what was to do.
    let depends = matches!(
        fault,
        Some(
            Fault::NoModel
                | Fault::SignedOut
                | Fault::Refused
                | Fault::Busy
                | Fault::Limit
                | Fault::NeverBegan
                | Fault::Agent
        )
    );
    if let Some(other) = now.other.as_ref().filter(|_| depends) {
        let what = match fault {
            Some(Fault::NoModel) => "No model was picked for this agent.",
            _ => &what,
        };
        let words = format!("{what} {other} is picked now, so try again.");
        return (words, vec![Do::Again]);
    }
    match fault {
        Some(Fault::NoModel) => (say("Pick one, then try again."), vec![Do::Model]),
        Some(Fault::SignedOut) if now.signed_in => {
            let who = if now.agent.is_empty() {
                "The agent"
            } else {
                &now.agent
            };
            let words = format!("{who} was signed out. It’s signed in now, so {over}.");
            (words, vec![go])
        }
        Some(Fault::SignedOut) if now.signs_in => {
            (say("Sign in, then try again."), vec![Do::SignIn, Do::Model])
        }
        Some(Fault::SignedOut) => (
            say("Sign in or pick another agent in the model menu, then try again."),
            vec![Do::Model, go],
        ),
        Some(Fault::Refused) => (
            say("Pick another model, or put that right and try again."),
            vec![Do::Model, go],
        ),
        Some(Fault::Limit) => (
            say("Pick another agent, or try again later."),
            vec![Do::Model, go],
        ),
        Some(Fault::NeverBegan) => (
            say("Try again, or pick another agent."),
            vec![Do::Again, Do::Model],
        ),
        Some(Fault::Busy) => {
            let or = match now.goes_on {
                true => "Let its agent go on in a while, or pick another one.",
                false => "Try again in a while, or pick another agent.",
            };
            (say(or), vec![go, Do::Model])
        }
        Some(Fault::Agent) => {
            let or = match now.goes_on {
                true => "Let its agent go on, or pick another one.",
                false => "Try again, or pick another agent.",
            };
            (say(or), vec![go, Do::Model])
        }
        Some(Fault::Offline) => (say(&format!("Once it’s back, {over}.")), vec![go]),
        Some(Fault::DiskFull) => (say(&format!("Make some room, then {over}.")), vec![go]),
        Some(Fault::NoPage) => {
            let or = match now.goes_on {
                true => "Its agent can go on, and its thread has what it said.",
                false => "Its thread has what it said. Try again to start it over.",
            };
            (say(or), vec![go, Do::Thread])
        }
        Some(Fault::Unshown) if now.goes_on => (say("Its agent can put that right."), vec![go]),
        Some(Fault::NoFit) => (
            say("Try again, or point at a larger part with this one in it."),
            vec![Do::Again, Do::Point],
        ),
        Some(Fault::PartGone) => (
            say("Point at the one you mean, and say it again."),
            vec![Do::Point],
        ),
        Some(Fault::PartTooLarge) => (
            say("Point at a smaller one, or say what to change on the whole page."),
            vec![Do::Point],
        ),
        Some(Fault::ThreadGone) => (say("Try again to start it over."), vec![Do::Again]),
        _ => (say(on), vec![go]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Fault; 20] = [
        Fault::NoModel,
        Fault::SignedOut,
        Fault::Refused,
        Fault::Offline,
        Fault::Busy,
        Fault::Limit,
        Fault::Crashed,
        Fault::TooLong,
        Fault::DiskFull,
        Fault::Unsaved,
        Fault::NeverBegan,
        Fault::Agent,
        Fault::Stopped,
        Fault::ThreadGone,
        Fault::NoPage,
        Fault::Unshown,
        Fault::NoFit,
        Fault::PartGone,
        Fault::PartTooLarge,
        Fault::Other,
    ];

    fn now() -> Now {
        Now {
            agent: "Claude Code".into(),
            signs_in: true,
            ..Now::default()
        }
    }

    #[test]
    fn an_agents_error_is_what_can_be_done_about_it() {
        let hint = "\n\nSign in to Codex again in Settings › Agents.";
        for (error, fault) in [
            ("Pick a model first", Fault::NoModel),
            ("Not logged in · Please run /login", Fault::SignedOut),
            (&format!("401 Unauthorized{hint}"), Fault::SignedOut),
            ("Free usage limit reached", Fault::Limit),
            ("fetch failed", Fault::Offline),
            ("API Error: 529 Overloaded", Fault::Busy),
            ("API Error: 503 Service Unavailable", Fault::Busy),
            ("Claude Code exited unexpectedly", Fault::Crashed),
            ("API error (status 403 Forbidden): no", Fault::Refused),
            ("Your credits have run out", Fault::Refused),
            ("The model is not supported", Fault::Refused),
            ("Something odd", Fault::Agent),
        ] {
            assert_eq!(of_error(error, false), fault, "{error}");
        }
        assert_eq!(of_error("Something odd", true), Fault::Limit);
    }

    #[test]
    fn no_model_is_picked_before_its_tried_again() {
        let why = Why::said(Fault::NoModel, "Pick a model first");
        let (words, ways) = says(Some(&why), &now());
        assert_eq!(
            words,
            "No model is picked for this agent. Pick one, then try again."
        );
        assert_eq!(ways, [Do::Model]);
        let picked = Now {
            other: Some("Sonnet 5.6".into()),
            ..now()
        };
        let (words, ways) = says(Some(&why), &picked);
        assert_eq!(
            words,
            "No model was picked for this agent. Sonnet 5.6 is picked now, so try again."
        );
        assert_eq!(ways, [Do::Again]);
    }

    #[test]
    fn every_reason_says_what_happened_and_has_a_button_that_helps() {
        for fault in ALL {
            for goes_on in [false, true] {
                for said in ["", "no reply came.", "really?"] {
                    let now = Now { goes_on, ..now() };
                    let why = Why::said(fault, said);
                    let (words, ways) = says(Some(&why), &now);
                    let what = what(Some(&why), &now.agent);
                    let to_do = words.strip_prefix(&what).expect("what happened is first");
                    assert!(
                        to_do.trim().len() > 12,
                        "{fault:?} says what to do: {words}"
                    );
                    for text in [what.as_str(), to_do] {
                        assert!(text.ends_with(['.', '?']), "{text}");
                        assert!(!text.contains("..") && !text.contains(": ."), "{text}");
                    }
                    // Trying again is the main way only where it can work as things are.
                    let first = ways[0];
                    let waits = matches!(
                        fault,
                        Fault::NoModel
                            | Fault::SignedOut
                            | Fault::Refused
                            | Fault::Limit
                            | Fault::PartGone
                            | Fault::PartTooLarge
                    );
                    assert_eq!(!matches!(first, Do::Again | Do::GoOn), waits, "{words}");
                    assert!(goes_on || !ways.contains(&Do::GoOn), "{words}");
                }
            }
        }
    }

    #[test]
    fn once_its_signed_in_theres_nothing_to_sign_in_to() {
        let why = Why::of(Fault::SignedOut);
        let (words, ways) = says(Some(&why), &now());
        assert_eq!(words, "Claude Code is signed out. Sign in, then try again.");
        assert_eq!(ways, [Do::SignIn, Do::Model]);
        let since = Now {
            signed_in: true,
            ..now()
        };
        let (words, ways) = says(Some(&why), &since);
        assert!(
            words.ends_with("It’s signed in now, so try again."),
            "{words}"
        );
        assert_eq!(ways, [Do::Again]);
    }

    #[test]
    fn a_long_reason_is_cut_after_a_word() {
        let long = "word ".repeat(80);
        let cut = first_words(&long);
        assert!(cut.ends_with("word…") && cut.chars().count() <= SAYS + 1);
        assert_eq!(first_words("no login.\nmore"), "no login");
    }
}
