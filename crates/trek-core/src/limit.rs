//! Usage limits: which window an agent's limit is, and a thread paused by one until it resets
//! (with what to send then). The pause is kept on the thread, so a scheduled resume survives
//! quitting Trek.

use serde::{Deserialize, Serialize};
use trek_i18n::{Said, said};

/// Which of an agent's limits was reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "kind", content = "name", rename_all = "kebab-case")]
pub enum LimitScope {
    /// A rolling session window (Claude's and Codex's 5-hour limit).
    Session,
    Weekly,
    /// A limit on one model or model family ("Opus", "Fable", "gpt-reserve").
    Model(String),
    /// A provider's rate limit or quota with no named window.
    #[default]
    Other,
}

impl LimitScope {
    /// "5-hour limit", "Weekly limit", "Opus limit", "Usage limit".
    pub fn said(&self) -> Said {
        match self {
            LimitScope::Session => said!("limit-session"),
            LimitScope::Weekly => said!("limit-weekly"),
            LimitScope::Model(name) => said!("limit-model", model = name),
            LimitScope::Other => said!("limit-other"),
        }
    }

    pub fn label(&self) -> String {
        self.said().into()
    }

    /// The same in running text: "5-hour limit", "weekly limit", "Opus limit", "usage limit".
    pub fn words(&self) -> String {
        match self {
            LimitScope::Weekly => "weekly limit".into(),
            LimitScope::Other => "usage limit".into(),
            named => named.label(),
        }
    }
}

/// How long after a reset Trek waits before it resumes: the provider's clock and its own may
/// differ by a little, and a message sent a second early hits the limit again.
pub const RESUME_GRACE_MS: i64 = 60_000;

/// How long to wait before trying again when the agent says its limit resets at a time already
/// gone (its clock and the Mac's disagree, or the reset is running late): soon, but no loop.
pub const LATE_RESET_RETRY_MS: i64 = 5 * 60_000;

/// The longest wait between tries at a reset that keeps being late.
pub const MAX_LATE_RETRY_MS: i64 = 60 * 60_000;

/// How long to wait before trying again at a reset already gone, after `tries` resumes in a row
/// met the limit again: twice as long each time, up to an hour.
pub fn late_retry(tries: u32) -> i64 {
    (LATE_RESET_RETRY_MS << tries.min(8)).min(MAX_LATE_RETRY_MS)
}

/// When to count on a limit having reset, as of `now`: as reported, unless that's already past
/// (then in a while; longer after `tries` resumes that met the limit again).
pub fn reset_ahead(resets_at: Option<i64>, now: i64, tries: u32) -> Option<i64> {
    resets_at.map(|at| {
        if at <= now {
            now + late_retry(tries)
        } else {
            at
        }
    })
}

/// How full a window may be (percent) for a reading to show that a limit met since has reset.
/// Nearer the limit it may only be a reading that lags behind, or the turn that wrapped up early.
pub const RESET_BELOW: f32 = 90.0;

/// What a resume sends when the user queued nothing of their own.
pub const CONTINUE: &str = "Continue where you left off.";

/// How full a 5-hour window is (percent) when Trek asks a running agent to wrap up: late enough
/// that most of the window got used, early enough that an edit in hand can still be finished.
pub const WRAP_UP_SESSION: f32 = 95.0;

/// The same for the longer windows (weekly, a model's, a quota): a point of a week is a lot more
/// work than a point of five hours.
pub const WRAP_UP_LONG: f32 = 98.0;

/// Whether a window in `scope` that is `percent` used is close enough to its limit to wrap up
/// for. One already used up isn't: the agent's next request is the one that fails.
pub fn wrap_up_due(scope: &LimitScope, percent: f32) -> bool {
    let at = if *scope == LimitScope::Session {
        WRAP_UP_SESSION
    } else {
        WRAP_UP_LONG
    };
    (at..100.0).contains(&percent)
}

/// How Trek's wrap-up message to an agent starts: what tells it from something the user typed.
pub const WRAP_UP_TAG: &str = "[Trek: usage limit]";

/// What Trek tells an agent whose usage window is nearly used up mid-turn (`reset`: when the
/// window resets, in words): stop somewhere clean, rather than be cut off mid-edit.
pub fn wrap_up_prompt(scope: &LimitScope, percent: f32, reset: Option<&str>) -> String {
    let resets = reset
        .map(|r| format!(" (it resets {r})"))
        .unwrap_or_default();
    format!(
        "{WRAP_UP_TAG} Your {} is {}% used{resets} and is about to cut this turn off. Wrap up now: finish the edit you're in the middle of, leave the code in a consistent state with nothing half-written, and start nothing new. Then end your turn with a short note: what's done, what's left, and the next step, so the work can be picked up from there once the limit resets.",
        scope.words(),
        percent.floor() as u32,
    )
}

/// What the thread says of a turn that wrapped up ahead of its limit (`Pause::message`).
pub fn wrapped_message(scope: &LimitScope, percent: f32) -> String {
    format!(
        "Wrapped up before the {} ({}% used)",
        scope.words(),
        percent.floor() as u32
    )
}

pub use crate::queue::{Queued, Unheard};

/// A thread its agent's usage limit stopped, until the limit resets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pause {
    /// What the agent said, as it said it.
    pub message: String,
    /// When the limit resets (unix ms), when that's known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resets_at: Option<i64>,
    #[serde(default)]
    pub scope: LimitScope,
    /// When the limit was hit.
    pub since: i64,
    /// Send `queued` (or `CONTINUE`) once the limit has reset.
    #[serde(default)]
    pub resume: bool,
    /// `resume` is only for messages from threads that didn't start this one (`Queued::from_peer`):
    /// nobody asked for this one's own work to go on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub for_peers: bool,
    /// Messages sent while the thread was paused, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub queued: Vec<Queued>,
    /// How many resumes in a row met the limit again: the first resume is news, the later ones
    /// aren't, and a reset that keeps being late is tried less often (`reset_ahead`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tries: u32,
    /// The agent stopped by itself, asked to ahead of the limit (`wrap_up_prompt`), rather than
    /// being cut off at it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wrapped: bool,
    /// Not a usage limit: the network failed the turn (`crate::recover`). `resets_at` is when
    /// Trek tries next, `since` when it first failed, and `tries` how many tries have failed
    /// since (a look that found no connection, or a resend that failed again).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub offline: bool,
    /// Offline: the message of the failed turn the agent showed no sign of having. It goes
    /// again in place of "continue".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unheard: Option<Unheard>,
    /// Offline: messages that waited behind the failed turn, oldest first. The agent goes on to
    /// them by itself if it can. Each is kept here until it's in its session for good
    /// (`AgentEvent::Kept`), and goes again, after `unheard`, if it never is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub behind: Vec<Unheard>,
    /// Offline: how many times in this outage the provider's server answered that it can't.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub served: u32,
    /// The agent's usage, read since, shows the limit reset ahead of time, and no resume was
    /// asked for: the thread can go on whenever the user says. `resets_at` is gone then.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cleared: bool,
    /// Cleared: when the limit was to reset. The pause ends then by itself, as it would have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifts_at: Option<i64>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Pause {
    pub fn new(
        message: String,
        resets_at: Option<i64>,
        scope: LimitScope,
        since: i64,
        resume: bool,
    ) -> Pause {
        Pause {
            message,
            resets_at,
            scope,
            since,
            resume,
            for_peers: false,
            queued: vec![],
            tries: 0,
            wrapped: false,
            offline: false,
            unheard: None,
            behind: vec![],
            served: 0,
            cleared: false,
            lifts_at: None,
        }
    }

    /// A thread whose turn the network failed at `since`, to be looked at again at `next`.
    pub fn offline(message: String, since: i64, next: i64, tries: u32) -> Pause {
        Pause {
            tries,
            offline: true,
            ..Pause::new(message, Some(next), LimitScope::Other, since, true)
        }
    }

    /// When the resume goes out: shortly after the reset. `None` without a reset time or a resume.
    pub fn resume_at(&self) -> Option<i64> {
        let grace = if self.offline { 0 } else { RESUME_GRACE_MS };
        self.resets_at.filter(|_| self.resume).map(|r| r + grace)
    }

    /// When the pause is over: at its resume, or (nothing scheduled) once the limit has reset.
    pub fn ends_at(&self) -> Option<i64> {
        self.resume_at().or(self.resets_at).or(self.lifts_at)
    }

    /// The limit has reset by `now` (a pause with no reset time lasts until the user acts).
    pub fn is_over(&self, now: i64) -> bool {
        self.ends_at().is_some_and(|at| at <= now)
    }

    /// Whether a usage reading asked for at `asked` is news of this limit: asked for after it was
    /// hit, and, where resumes met the limit again though a reading showed room, a while after.
    pub fn outdated_by(&self, asked: i64) -> bool {
        asked > self.news_from()
    }

    /// Only a usage reading asked for after this is news of the limit (`outdated_by`).
    pub fn news_from(&self) -> i64 {
        let wait = match self.tries {
            0 => 0,
            n => late_retry(n - 1),
        };
        self.since + wait
    }

    /// What goes out at the resume, in order: what was queued (what agents sent as one message,
    /// `crate::queue::together`), or a plain "continue".
    pub fn messages(&self) -> Vec<Queued> {
        if self.queued.is_empty() {
            vec![Queued::new(CONTINUE, vec![])]
        } else {
            crate::queue::together(self.queued.clone())
        }
    }

    /// What goes again of what the agent was sent before, oldest first, taken out.
    pub fn take_unsent(&mut self) -> Vec<Unheard> {
        let first = self.unheard.take();
        first.into_iter().chain(self.behind.drain(..)).collect()
    }

    /// `messages` go again, in the order they were sent.
    pub fn send_again(&mut self, mut messages: Vec<Unheard>) {
        messages.sort_by_key(|m| m.order);
        let mut messages = messages.into_iter();
        self.unheard = messages.next();
        self.behind = messages.collect();
    }

    /// The agent has the message it calls `text` for good: it doesn't go again.
    pub fn kept(&mut self, text: &str) {
        let mut messages = self.take_unsent();
        if let Some(ix) = messages.iter().position(|m| m.is(text)) {
            messages.remove(ix);
        }
        self.send_again(messages);
    }

    /// The same limit hit again: the newer report wins, but the user's choices and messages stay.
    pub fn renewed(self, next: Pause) -> Pause {
        Pause {
            resume: self.resume || next.resume,
            for_peers: self.for_peers && !next.resume,
            queued: self.queued,
            ..next
        }
    }
}

/// The earliest moment any of `pauses` ends (see `Pause::ends_at`).
pub fn next_end<'a>(pauses: impl IntoIterator<Item = &'a Pause>) -> Option<i64> {
    pauses.into_iter().filter_map(Pause::ends_at).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pause(resets_at: Option<i64>, resume: bool) -> Pause {
        Pause::new(
            "You've hit your session limit · resets 7:40pm".into(),
            resets_at,
            LimitScope::Session,
            0,
            resume,
        )
    }

    #[test]
    fn a_resume_goes_a_minute_after_the_reset() {
        let p = pause(Some(10_000_000), true);
        assert_eq!(p.resume_at(), Some(10_060_000));
        assert!(!p.is_over(10_059_999) && p.is_over(10_060_000));
        // Nothing scheduled: the pause is over at the reset itself.
        let ask = pause(Some(10_000_000), false);
        assert_eq!((ask.resume_at(), ask.ends_at()), (None, Some(10_000_000)));
        // No reset time: only the user ends it.
        let unknown = pause(None, true);
        assert_eq!(unknown.ends_at(), None);
        assert!(!unknown.is_over(i64::MAX));
        assert_eq!(next_end([&p, &ask, &unknown]), Some(10_000_000));
        assert_eq!(next_end([&unknown]), None);
    }

    /// What's to go again is dropped message by message, as the agent has each for good: of two in
    /// the same words, the first first. It's saved with the pause; 0.4.83 kept one at most, and
    /// what it saved still opens.
    #[test]
    fn a_pause_keeps_what_the_agent_may_not_have() {
        let old = r#"{"message":"API Error: Connection dropped","resets_at":90,"scope":{"kind":"other"},"since":5,"resume":true,"tries":2,"offline":true,"unheard":{"said":[{"text":"continue"}],"sent":{"text":"[Trek: a note.]\ncontinue","images":["/tmp/a.png"]}}}"#;
        let mut p: Pause = serde_json::from_str(old).unwrap();
        assert!(p.behind.is_empty());
        assert_eq!(serde_json::to_string(&p).unwrap(), old);

        let first = p.take_unsent().remove(0);
        assert_eq!(first.said[0].text, "continue");
        let message = |text: &str, image: &str| {
            let q = Queued::new(text, vec![image.into()]);
            Unheard::new(vec![q.clone()], q)
        };
        let behind = [message("continue", "b.png"), message("continue", "c.png")];
        let [second, third] = behind.clone();
        p.send_again(vec![third, second, first]);
        let mut p: Pause = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        p.kept("Something else");
        p.kept(" continue\n");
        assert_eq!(p.behind, [behind[1].clone()], "it's the second that's kept");
        assert!(p.unheard.is_some(), "the first had a note with it");
        p.kept("[Trek: a note.]\ncontinue");
        assert_eq!(p.take_unsent(), [behind[1].clone()]);
        assert!(p.unheard.is_none() && p.behind.is_empty());
    }

    #[test]
    fn a_reset_already_past_is_tried_again_in_a_while() {
        assert_eq!(reset_ahead(Some(10_000), 5_000, 3), Some(10_000));
        assert_eq!(
            reset_ahead(Some(5_000), 5_000, 0),
            Some(5_000 + LATE_RESET_RETRY_MS)
        );
        assert_eq!(reset_ahead(None, 5_000, 2), None);
        // Late again and again: twice as long each time, up to an hour.
        let waits: Vec<i64> = (0..6)
            .map(|tries| reset_ahead(Some(0), 0, tries).unwrap() / 60_000)
            .collect();
        assert_eq!(waits, [5, 10, 20, 40, 60, 60]);
        assert_eq!(late_retry(u32::MAX), MAX_LATE_RETRY_MS);
    }

    #[test]
    fn a_resume_sends_what_was_queued_in_order_or_continue() {
        let mut p = pause(Some(1), true);
        assert_eq!(p.messages(), vec![Queued::new(CONTINUE, vec![])]);
        p.queued.push(Queued::new("first", vec![]));
        p.queued
            .push(Queued::new("second", vec!["/tmp/a.png".into()]));
        let texts: Vec<String> = p.messages().into_iter().map(|q| q.text).collect();
        assert_eq!(texts, ["first", "second"]);
    }

    #[test]
    fn a_reading_counts_when_asked_for_after_the_limit() {
        let mut p = pause(Some(10_000_000), true);
        p.since = 1_000;
        assert!(!p.outdated_by(999) && !p.outdated_by(1_000) && p.outdated_by(1_001));
        // A resume that met the limit again: readings showed room that wasn't there.
        p.tries = 1;
        assert!(!p.outdated_by(1_001) && p.outdated_by(1_001 + LATE_RESET_RETRY_MS));
        assert!(!serde_json::to_string(&p).unwrap().contains("cleared"));
    }

    #[test]
    fn hitting_the_limit_again_keeps_the_users_choices() {
        let mut p = pause(Some(1_000), true);
        p.queued.push(Queued::new("go on", vec![]));
        let again = p.clone().renewed(Pause::new(
            "still limited".into(),
            Some(9_000),
            LimitScope::Weekly,
            5,
            false,
        ));
        assert_eq!(
            (
                again.resets_at,
                again.resume,
                again.scope.clone(),
                again.message.as_str()
            ),
            (Some(9_000), true, LimitScope::Weekly, "still limited")
        );
        // A thread that wrapped up and then met the limit itself is simply at its limit.
        let wrapped = Pause {
            wrapped: true,
            ..p.clone()
        };
        assert!(
            !wrapped
                .renewed(Pause::new(
                    "limit".into(),
                    Some(9_000),
                    LimitScope::Session,
                    5,
                    false
                ))
                .wrapped
        );
        assert_eq!(again.queued, p.queued);
    }

    #[test]
    fn wrapping_up_starts_near_the_limit_and_not_at_it() {
        assert!(!wrap_up_due(&LimitScope::Session, 94.9));
        assert!(wrap_up_due(&LimitScope::Session, 95.0) && wrap_up_due(&LimitScope::Session, 99.0));
        // Used up: the limit itself says so next.
        assert!(!wrap_up_due(&LimitScope::Session, 100.0));
        // A week's last points are worth more work than five hours' are.
        assert!(!wrap_up_due(&LimitScope::Weekly, 97.0) && wrap_up_due(&LimitScope::Weekly, 98.0));
        assert!(
            !wrap_up_due(&LimitScope::Model("Opus".into()), 96.0)
                && wrap_up_due(&LimitScope::Other, 98.5)
        );
        let prompt = wrap_up_prompt(&LimitScope::Session, 96.4, Some("7:40 PM"));
        assert!(prompt.starts_with(WRAP_UP_TAG), "{prompt}");
        assert!(prompt.contains("Your 5-hour limit is 96% used (it resets 7:40 PM) and is about to cut this turn off."), "{prompt}");
        assert!(wrap_up_prompt(&LimitScope::Weekly, 98.0, None).contains(
            "Your weekly limit is 98% used and is about to cut this turn off. Wrap up now"
        ));
        assert_eq!(
            wrapped_message(&LimitScope::Model("Opus".into()), 98.7),
            "Wrapped up before the Opus limit (98% used)"
        );
    }

    #[test]
    fn pauses_round_trip_and_read_older_shapes() {
        let mut p = pause(Some(42), true);
        p.scope = LimitScope::Model("Opus".into());
        p.queued.push(Queued::new("hi", vec![]));
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(serde_json::from_str::<Pause>(&json).unwrap(), p);
        let minimal: Pause = serde_json::from_str(r#"{"message":"limit","since":3}"#).unwrap();
        assert_eq!(
            (
                minimal.resets_at,
                minimal.scope,
                minimal.resume,
                minimal.queued.len()
            ),
            (None, LimitScope::Other, false, 0)
        );
        assert!(!minimal.wrapped && !json.contains("wrapped"));
        assert!(!minimal.offline && !json.contains("offline"));
        let offline = Pause::offline("ENOTFOUND".into(), 5, 10, 2);
        let json = serde_json::to_string(&offline).unwrap();
        assert_eq!(serde_json::from_str::<Pause>(&json).unwrap(), offline);
        // Looked at again on time: no grace as at a limit's reset.
        assert_eq!((offline.resume_at(), offline.tries), (Some(10), 2));
        assert!(offline.is_over(10) && !offline.is_over(9));
        assert_eq!(LimitScope::Model("Opus".into()).label(), "Opus limit");
    }
}
