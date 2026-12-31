//! Why a request isn't done, as the person reads it: what happened, what they can do about it,
//! and the buttons that do just that. Never one that can't help yet.

use super::moment::Do;
use crate::artifact::down::Down;
use trek_agents::opencode_free;
use trek_core::designs::chat::{Fault, Why};
use trek_core::recover::{self, Failure};
use trek_i18n::{Said, said, t};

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

/// The same for a part of one, which is put in by Trek and not by its agent.
pub(super) fn of_part(why: Said) -> Why {
    match Down::of(&why) {
        Some(_) => Why::said(Fault::NoWebView, why),
        None => why.into(),
    }
}

/// What a page that couldn't be shown comes to: `why` is as `live::still` has it.
pub(super) fn of_page(why: Said) -> Why {
    match Down::of(&why) {
        Some(_) => Why::said(Fault::NoWebView, why),
        None => Why::said(Fault::Unshown, why),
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

/// `said` as far as that goes: itself when that's all of it, else the start of its English.
pub(super) fn fitted(said: &Said) -> Said {
    match said.strip_suffix('.').unwrap_or(said) == first_words(said) {
        true => said.clone(),
        false => first_words(said).into(),
    }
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
    /// Something was brought in since, for it to go by.
    pub brought: bool,
}

/// What didn't start, where that's what a page couldn't be shown for.
fn down(why: &Why) -> Down {
    Down::of(&why.said).unwrap_or(Down::WebView)
}

/// Who was at it.
fn who(agent: &str) -> Said {
    match agent {
        "" => said!("designs-the-agent"),
        agent => agent.into(),
    }
}

/// The reason that came with it, if any, ended as a sentence is.
fn ended(why: &Said) -> Option<Said> {
    let said = fitted(why);
    match &*said {
        "" => None,
        ends if ends.ends_with(['.', '!', '?', '…']) => Some(said),
        _ => Some(said.and("", ".")),
    }
}

/// What happened, in a sentence.
pub(crate) fn what(why: Option<&Why>, agent: &str) -> Said {
    let agent = who(agent);
    let Some(given) = why else {
        return super::work::closed();
    };
    if given.fault == Fault::NoWebView {
        return down(given).what();
    }
    if let Some(said) = of_the_real(given) {
        return said;
    }
    let why = ended(&given.said);
    match (given.fault, why) {
        (Fault::NoModel, _) => said!("designs-why-no-model"),
        (Fault::SignedOut, _) => said!("designs-why-signed-out", agent = agent),
        (Fault::Refused, None) => said!("designs-why-refused", agent = agent),
        (Fault::Refused, Some(why)) => said!("designs-why-refused-as", agent = agent, why = why),
        (Fault::Offline, _) => said!("designs-why-offline"),
        (Fault::Busy, _) => said!("designs-why-busy", agent = agent),
        (Fault::Limit, _) => said!("designs-why-limit", agent = agent),
        (Fault::Crashed, _) => said!("designs-why-crashed", agent = agent),
        (Fault::TooLong, _) => said!("designs-why-too-long", agent = agent),
        (Fault::DiskFull, _) => said!("designs-why-disk-full"),
        (Fault::Unsaved, None) => said!("designs-why-unsaved"),
        (Fault::Unsaved, Some(why)) => said!("designs-why-unsaved-as", why = why),
        (Fault::NeverBegan, _) => said!("designs-why-never-began", agent = agent),
        (Fault::Agent, None) => said!("designs-why-agent", agent = agent),
        (Fault::Agent, Some(why)) => said!("designs-why-agent-as", agent = agent, why = why),
        (Fault::Stopped, _) => said!("designs-why-stopped"),
        (Fault::ThreadGone, _) => said!("designs-why-thread-gone"),
        (Fault::NoPage, _) => said!("designs-why-no-page", agent = agent),
        (Fault::Unshown, None) => said!("designs-why-unshown"),
        (Fault::Unshown, Some(why)) => said!("designs-why-unshown-as", why = why),
        (Fault::NoFit, _) => said!("designs-why-no-fit"),
        (Fault::PartGone, _) => said!("designs-why-part-gone"),
        (Fault::PartTooLarge, _) => said!("designs-why-part-large"),
        (_, None) => said!("designs-why-other"),
        (_, Some(why)) => said!("designs-why-other-as", why = why),
    }
}

/// What's said of a request that has to do with what's there already, or with pages still to come.
fn of_the_real(Why { fault, said }: &Why) -> Option<Said> {
    // The page's address, and on a line of its own why it can't be seen.
    let (at, why) = (said.split("\n")).unwrap_or_else(|| (said.clone(), Said::default()));
    // The sentence has its own full stop, also after a name that ends in one.
    let at = at.trim().trim_end_matches('.');
    Some(match fault {
        Fault::WhichOne if at.is_empty() => said!("designs-which-one"),
        Fault::WhichOne => said!("designs-which-one-of", name = at),
        Fault::NotSeen if at.is_empty() => said!("designs-not-seen-any"),
        Fault::NotSeen => match ended(&why) {
            None => said!("designs-not-seen", at = at),
            Some(why) => said!("designs-not-seen-why", at = at, why = why),
        },
        Fault::Behind if at.is_empty() => said!("designs-behind-any"),
        Fault::Behind => said!("designs-behind", at = at),
        Fault::First => {
            let count = 1 + said
                .as_str()
                .split(", ")
                .filter(|n| !n.trim().is_empty())
                .count();
            said!("designs-first", count = count as i64, names = most(said))
        }
        Fault::More => said!("designs-more-pages", names = most(said)),
        _ => return None,
    })
}

/// The first few of these names, and how many more there are.
fn most(names: &str) -> Said {
    const MOST: usize = 6;
    let bare = |n: &str| n.trim().trim_end_matches('.').to_string();
    let all: Vec<String> = names.split(", ").map(bare).collect();
    match all.len() > MOST + 1 {
        true => said!(
            "designs-names-more",
            names = all[..MOST].join(", "),
            count = (all.len() - MOST) as i64
        ),
        false => all.join(", ").into(),
    }
}

/// What happened and what to do now, and what does it: the first is the main button, and Return.
pub(super) fn says(why: Option<&Why>, now: &Now) -> (String, Vec<Do>) {
    let what = what(why, &now.agent).shown().into_owned();
    let fault = why.map(|w| w.fault);
    let go = if now.goes_on { Do::GoOn } else { Do::Again };
    let say = |to_do: String| format!("{what} {to_do}");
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
        let picked = t!("designs-do-other-picked", other = other);
        let words = match fault {
            Some(Fault::NoModel) => format!("{} {picked}", t!("designs-why-no-model-was")),
            _ => say(picked),
        };
        return (words, vec![Do::Again]);
    }
    let brought = |ways: Vec<Do>, to_do: String| match now.brought {
        true => (say(t!("designs-real-brought")), vec![Do::Again, Do::Unseen]),
        false => (say(to_do), ways),
    };
    match fault {
        Some(Fault::WhichOne) => brought(vec![Do::Add, Do::Unseen], t!("designs-which-one-do")),
        Some(Fault::NotSeen) => brought(
            vec![Do::Again, Do::Add, Do::Unseen],
            t!("designs-not-seen-do"),
        ),
        Some(Fault::Behind) => brought(vec![Do::Add, Do::Unseen], t!("designs-behind-do")),
        Some(Fault::First) => (say(t!("designs-first-do")), vec![Do::Rest]),
        Some(Fault::More) => (say(t!("designs-more-do")), vec![Do::Rest]),
        Some(Fault::NoModel) => (say(t!("designs-do-pick-model")), vec![Do::Model]),
        Some(Fault::SignedOut) if now.signed_in => {
            let agent = who(&now.agent);
            let words = match now.goes_on {
                true => t!("designs-do-signed-in-go-on", agent = agent.shown()),
                false => t!("designs-do-signed-in-again", agent = agent.shown()),
            };
            (words, vec![go])
        }
        Some(Fault::SignedOut) if now.signs_in => {
            (say(t!("designs-do-sign-in")), vec![Do::SignIn, Do::Model])
        }
        Some(Fault::SignedOut) => (say(t!("designs-do-sign-in-or-pick")), vec![Do::Model, go]),
        Some(Fault::Refused) => (say(t!("designs-do-refused")), vec![Do::Model, go]),
        Some(Fault::Limit) => (say(t!("designs-do-limit")), vec![Do::Model, go]),
        Some(Fault::NeverBegan) => (
            say(t!("designs-do-never-began")),
            vec![Do::Again, Do::Model],
        ),
        Some(Fault::Busy) => {
            let or = match now.goes_on {
                true => t!("designs-do-busy-go-on"),
                false => t!("designs-do-busy-again"),
            };
            (say(or), vec![go, Do::Model])
        }
        Some(Fault::Agent) => {
            let or = match now.goes_on {
                true => t!("designs-do-agent-go-on"),
                false => t!("designs-do-never-began"),
            };
            (say(or), vec![go, Do::Model])
        }
        Some(Fault::Offline) => {
            let then = match now.goes_on {
                true => t!("designs-do-offline-go-on"),
                false => t!("designs-do-offline-again"),
            };
            (say(then), vec![go])
        }
        Some(Fault::DiskFull) => {
            let then = match now.goes_on {
                true => t!("designs-do-room-go-on"),
                false => t!("designs-do-room-again"),
            };
            (say(then), vec![go])
        }
        Some(Fault::NoPage) => {
            let or = match now.goes_on {
                true => t!("designs-do-no-page-go-on"),
                false => t!("designs-do-no-page-again"),
            };
            (say(or), vec![go, Do::Thread])
        }
        // Nothing its agent can do anything about.
        Some(Fault::NoWebView) => {
            let mend = why.map_or(Down::WebView, down).mend();
            let to_do = match now.goes_on {
                true => t!("artifact-mend-go-on", mend = mend.shown()),
                false => t!("artifact-mend-again", mend = mend.shown()),
            };
            (say(to_do), vec![go])
        }
        Some(Fault::Unshown) if now.goes_on => (say(t!("designs-do-unshown")), vec![go]),
        Some(Fault::NoFit) => (say(t!("designs-do-no-fit")), vec![Do::Again, Do::Point]),
        Some(Fault::PartGone) => (say(t!("designs-do-part-gone")), vec![Do::Point]),
        Some(Fault::PartTooLarge) => (say(t!("designs-do-part-large")), vec![Do::Point]),
        Some(Fault::ThreadGone) => (say(t!("designs-do-again")), vec![Do::Again]),
        _ if now.goes_on => (say(t!("designs-do-go-on")), vec![go]),
        _ => (say(t!("designs-do-again")), vec![go]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Fault; 26] = [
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
        Fault::NoWebView,
        Fault::NoFit,
        Fault::PartGone,
        Fault::PartTooLarge,
        Fault::WhichOne,
        Fault::NotSeen,
        Fault::Behind,
        Fault::First,
        Fault::More,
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
                    if fault.waits() && said.is_empty() {
                        continue; // It's only said of pages that have names.
                    }
                    let now = Now { goes_on, ..now() };
                    let why = Why::said(fault, said);
                    let (words, ways) = says(Some(&why), &now);
                    let what = what(Some(&why), &now.agent);
                    let to_do = words.strip_prefix(&*what).expect("what happened is first");
                    assert!(
                        to_do.trim().len() > 12,
                        "{fault:?} says what to do: {words}"
                    );
                    for text in [&*what, to_do] {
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
                            | Fault::WhichOne
                            | Fault::Behind
                            | Fault::First
                            | Fault::More
                    );
                    assert_eq!(!matches!(first, Do::Again | Do::GoOn), waits, "{words}");
                    assert!(goes_on || !ways.contains(&Do::GoOn), "{words}");
                }
            }
        }
    }

    #[test]
    fn what_couldnt_be_seen_is_said_with_where_it_was_and_goes_on_once_its_brought() {
        let why = Why::said(Fault::NotSeen, "lamps.example\nnobody answers there");
        let (words, ways) = says(Some(&why), &now());
        assert!(words.contains("lamps.example") && words.contains("nobody answers there"));
        assert_eq!(ways, [Do::Again, Do::Add, Do::Unseen]);
        let why = Said::from("lamps.example").and("\n", said!("designs-real-silent"));
        let why = Why::said(Fault::NotSeen, why);
        assert_eq!(says(Some(&why), &now()).0, words);
        trek_i18n::set(trek_i18n::by_code("it").unwrap());
        let (theirs, _) = says(Some(&why), &now());
        trek_i18n::set(trek_i18n::english());
        assert!(
            theirs.contains("lamps.example: nessuna risposta dal server. Non"),
            "{theirs}"
        );
        let brought = Now {
            brought: true,
            ..now()
        };
        let behind = Why::said(Fault::Behind, "lamps.example/me");
        assert_eq!(says(Some(&behind), &brought).1[0], Do::Again);
        assert_eq!(says(Some(&behind), &now()).1[0], Do::Add);
    }

    #[test]
    fn the_first_of_several_pages_names_those_that_wait() {
        let first = Why::said(Fault::First, "Prices, Help");
        let (words, ways) = says(Some(&first), &now());
        assert!(
            words.contains("Prices, Help") && words.contains('3'),
            "{words}"
        );
        assert_eq!(ways, [Do::Rest]);
        let many = (1..=20).map(|n| format!("P{n}")).collect::<Vec<_>>();
        let words = what(Some(&Why::said(Fault::More, many.join(", "))), "");
        assert!(words.contains("P6") && !words.contains("P7"), "{words}");
        assert!(words.contains("14"), "{words}");
    }

    #[test]
    fn a_web_view_that_doesnt_start_isnt_its_agents_to_put_right() {
        let raw = "WebView2 error: WindowsError(Error { code: HRESULT(0x80070002) })";
        let kept = crate::artifact::down::said(raw);
        let why = of_page(kept.clone());
        assert_eq!(why.fault, Fault::NoWebView);
        assert_eq!(of_part(kept), why, "nor where only a part was changed");
        for (goes_on, end, way) in [
            (true, ", then its agent can go on.", Do::GoOn),
            (false, ", then try again.", Do::Again),
        ] {
            let now = Now { goes_on, ..now() };
            let (words, ways) = says(Some(&why), &now);
            let (what, mend) = (Down::WebView.what(), Down::WebView.mend());
            assert_eq!(words, format!("{what} {mend}{end}"));
            assert_eq!(ways, [way]);
        }
        trek_i18n::set(trek_i18n::by_code("it").unwrap());
        let (words, _) = says(Some(&why), &now());
        let read_elsewhere = what(Some(&why), "").to_string();
        trek_i18n::set(trek_i18n::english());
        assert!(words.contains("in Trek, non si è"), "{words}");
        assert!(words.ends_with(", poi riprova."), "{words}");
        assert!(
            read_elsewhere.ends_with("didn’t start."),
            "a phone reads the English"
        );

        // What's the matter with the page itself is.
        let why = of_page("the page didn’t finish loading.".into());
        let now = Now {
            goes_on: true,
            ..now()
        };
        let (words, _) = says(Some(&why), &now);
        assert!(words.ends_with("Its agent can put that right."), "{words}");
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
        trek_i18n::set(trek_i18n::by_code("it").unwrap());
        let kept = fitted(&said!("designs-improved", screen = long));
        trek_i18n::set(trek_i18n::english());
        assert_eq!(kept, cut, "what's cut of Trek's own words is their English");
    }
}
