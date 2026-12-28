//! Voice mode: the mic swaps the composer's toolbar row for a live waveform, a ✕ and a ✓. What
//! the recognizer hears so far shows at the cursor in italic, muted text and is revised as it
//! goes; ✓ (↩) puts it in as typed text, ✕ (esc) drops it. The textarea itself is untouched
//! until ✓, so a draft put away mid-take never holds words that weren't confirmed.
//!
//! What shows and goes in is what was said as it would be written (`dictate::written`): without
//! the "um"s, with the project's own names, and with what was asked for in words ("new line",
//! "scratch that") done. The words as they were heard go in first, so undo brings them back. A
//! take that ends with a sentence, a pause and "send it" goes in, and the message is sent a
//! moment later unless it's stopped (`Phase::Sending`).
//!
//! Where dictation needs a download first (the speech model of Windows' and Linux's on-device
//! engine), the same row asks (`Phase::Offering`): what dictation needs, its size on the button,
//! and ✕. While it downloads the row says what's happening and how far it's got, over a dotted
//! line that fills as it goes, with ✕ to give up.
//!
//! The state machine, the preview and the level smoothing here are pure, so tests drive them
//! without a microphone; `composer.rs` does the effects and `trek-dictate` the audio (macOS's
//! Speech framework, or Whisper on Windows and Linux).

use crate::dictate::names::Names;
use crate::dictate::said::Said;
use crate::dictate::{Progress, written};
use gpui_kit::*;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};
use trek_i18n::{said, t};

/// Where the toolbar row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The usual toolbar, with the mic.
    Idle,
    /// The mic was pressed and the system is asked for the mic and speech recognition (macOS's
    /// prompts; elsewhere, the speech model loaded and the mic opened); the mic spins.
    Asking,
    /// Dictation needs a speech model that isn't on this computer, and asks before downloading it
    /// (`dictate::offer`): the voice row says so, with a button to download it, and ✕.
    Offering,
    /// The ask waits for dictation to get ready (the on-device engine downloading its speech
    /// model, the first time): the voice row shows how far it's got, and ✕ gives up.
    Preparing,
    /// The waveform, ✕ and ✓: the take is open and partial text comes in.
    Listening,
    /// ✓ was pressed: the mic is off and the last words are being settled (the ✓ spins).
    Finishing,
    /// The take ended with "send it": its text is in the composer, and the message goes in
    /// [`SENDING`] unless it's stopped (esc, ✕, any typing, a click in the text).
    Sending,
}

/// What happens to voice mode.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// The mic button (or the shots harness's `dictate`): start a take, or confirm the open one.
    Mic,
    /// The take is recording. `live`: partial text will come (the Mac's audio-buffer request, and
    /// Windows and Linux always); else the text arrives once, after ✓ (the Mac's recorded-file fallback).
    /// `value` and `cursor` are the composer's text and caret at that moment: the preview
    /// splices into them.
    Started {
        live: bool,
        value: String,
        cursor: usize,
    },
    /// While asking: there's a speech model of so many bytes to say yes to first.
    Offer(u64),
    /// While asking: dictation is getting ready, this far along (`dictate::getting_ready`).
    Preparing(Progress),
    /// The recognizer's best text for the whole take so far.
    Partial(Said),
    /// The recognizer is done; this is its text.
    Final(Said),
    /// Permission refused, no recognizer, the audio failed: why.
    Failed(trek_i18n::Said),
    /// ✓ or ↩.
    Confirm,
    /// ✕ or esc, or the composer moved to another thread's draft.
    Cancel,
    /// Trek went to the background.
    Background,
    /// The wait for the final text after ✓ ran out ([`GRACE`]); what was shown goes in.
    GraceOver,
    /// The wait before a message asked for with "send it" goes ([`SENDING`]) ran out.
    SendingOver,
}

/// What the composer does about an [`Event`].
#[derive(Debug, Default, PartialEq)]
pub struct Effect {
    /// Ask for the mic and speech recognition, then start a take (`Started`) or say why not
    /// (`Failed`).
    pub ask: bool,
    /// Before that: the user said yes to downloading the speech model (`dictate::agree`).
    pub agree: bool,
    /// Stop the mic; the final text follows (and, for a live take, arm [`GRACE`]).
    pub finish: bool,
    /// The take is over: mic off, recognizer cancelled, the waveform gone.
    pub end: bool,
    /// The ask was given up while dictation got ready: stop that now (`dictate::abandon`), as
    /// its answer may never come.
    pub abandon: bool,
    /// Text to put in at the cursor, as if typed.
    pub commit: Option<String>,
    /// The words as they were heard, where `commit` isn't just those: undo goes back to them.
    pub heard: Option<String>,
    /// The take ended with "send it": send the message after [`SENDING`] (`SendingOver`).
    pub count_down: bool,
    /// Send the message now.
    pub send: bool,
    /// A note for the user.
    pub toast: Option<trek_i18n::Said>,
}

/// The privacy pane that turns on what a [toast](Effect::toast) says is off.
pub fn privacy_pane(toast: &str) -> Option<crate::permissions::Permission> {
    use crate::permissions::Permission;
    if *toast == *crate::dictate::mic_refused() {
        Some(Permission::Microphone)
    } else if *toast == *crate::dictate::speech_refused() {
        Some(Permission::SpeechRecognition)
    } else {
        None
    }
}

/// How long ✓ waits for the recognizer's final text before it puts in what was on screen.
pub const GRACE: Duration = Duration::from_millis(1500);

/// How often the waveform takes a level and redraws while listening (20 fps).
pub const TICK: Duration = Duration::from_millis(50);

/// How long a message asked for with "send it" can still be stopped.
pub const SENDING: Duration = Duration::from_millis(1800);

/// Ticks of quiet after "send it", with nothing more heard, before the take ends by itself (a
/// second).
const DONE: u32 = 20;

/// What a take's names come from (`Composer::dictation_names`): the last so many items of the
/// thread, and at most so many of the folder's folders and files.
pub const TALK: usize = 24;
pub const FOLDERS: usize = 60;
pub const FILES: usize = 4000;

/// How often an ask looks at what dictation is getting ready while it waits.
pub const PREPARING: Duration = Duration::from_millis(200);

/// Voice mode's state: the phase, the text heard so far, and the levels for the waveform.
pub struct Voice {
    pub phase: Phase,
    /// Partial text keeps coming (else the text only arrives after ✓).
    pub live: bool,
    /// What's been said so far, as written: shown in italic until it's committed.
    pub interim: String,
    /// The same as the recognizer heard it.
    said: Said,
    /// The names to write as the project does.
    pub names: Arc<Names>,
    /// There's a message to send here, so "send it" sends it; else those are words.
    pub sends: bool,
    /// What's been said so far ends with "send it".
    pub asks_send: bool,
    /// The window went to the back while the text settled: whoever asked isn't looking.
    away: bool,
    /// Ticks since the text last changed, and since a voice was last heard.
    unchanged: u32,
    quiet: u32,
    /// When the take opened, or the wait to send started.
    pub since: Option<Instant>,
    /// How long the microphone has been listening: it stops with ✓.
    length: Duration,
    /// The composer's text and caret when the take started.
    value: String,
    cursor: usize,
    pub levels: Levels,
    /// Counts takes, so a permission answer for one already abandoned starts nothing.
    pub take: u64,
    /// While preparing: how far it's got.
    pub progress: Option<Progress>,
    /// While offering: the speech model's size, in bytes.
    offered: u64,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            live: false,
            interim: String::new(),
            said: Said::default(),
            names: Arc::default(),
            sends: false,
            asks_send: false,
            away: false,
            unchanged: 0,
            quiet: 0,
            since: None,
            length: Duration::ZERO,
            value: String::new(),
            cursor: 0,
            levels: Levels::default(),
            take: 0,
            progress: None,
            offered: 0,
        }
    }
}

impl Voice {
    /// A take is open: the waveform row is up and the text shows what's heard (rather than the
    /// toolbar and the editable text).
    pub fn active(&self) -> bool {
        matches!(self.phase, Phase::Listening | Phase::Finishing)
    }

    /// The voice row is up in place of the toolbar: a take is open, or getting ready.
    pub fn row(&self) -> bool {
        self.active()
            || matches!(
                self.phase,
                Phase::Offering | Phase::Preparing | Phase::Sending
            )
    }

    /// Take one reading of the microphone. True when the take is over by itself: it ended with
    /// "send it", and nothing was said since.
    pub fn tick(&mut self, level: f32) -> bool {
        // After ✓ nothing is heard: the strip and the clock stay as they were.
        if self.phase != Phase::Listening {
            return false;
        }
        self.length = self.since.map_or(Duration::ZERO, |at| at.elapsed());
        self.levels.push(level);
        self.unchanged = self.unchanged.saturating_add(1);
        self.quiet = if self.levels.now > 0.12 {
            0
        } else {
            self.quiet.saturating_add(1)
        };
        self.asks_send && self.unchanged.min(self.quiet) >= DONE
    }

    fn hear(&mut self, said: Said) {
        if said.text != self.said.text {
            self.unchanged = 0;
        }
        let asked = self
            .sends
            .then(|| written::write(&said, &self.names))
            .filter(|w| !w.send || self.may_send(&w.text));
        (self.interim, self.asks_send) = match asked {
            Some(w) => (w.text, w.send),
            None => (written::write_words(&said, &self.names), false),
        };
        self.said = said;
    }

    /// The message with `text` in it may go: it's all before the caret, and what's typed there
    /// doesn't hold it back ("Write it but don't").
    fn may_send(&self, text: &str) -> bool {
        let (before, after) = self.value.split_at(self.cursor);
        let text = fitted(&self.value, self.cursor, text);
        after.trim().is_empty() && written::may_send(&format!("{before}{text}"))
    }

    /// While preparing, what the row says: "Getting dictation ready: 31 of 141 MB".
    pub fn preparing(&self) -> Option<String> {
        let progress = self.progress.filter(|_| self.phase == Phase::Preparing)?;
        Some(if progress.done >= progress.total {
            t!("composer-dictation-preparing")
        } else {
            t!(
                "composer-dictation-downloading",
                progress = progress.said().shown()
            )
        })
    }

    /// While offering, what the row says and what its button does.
    pub fn offering(&self) -> Option<(String, String)> {
        (self.phase == Phase::Offering).then(|| {
            (
                t!("composer-dictation-offer"),
                t!(
                    "composer-dictation-download",
                    size = crate::dictate::megabytes(self.offered, false)
                ),
            )
        })
    }

    pub fn step(&mut self, event: Event) -> Effect {
        use Phase::*;
        match (self.phase, event) {
            (Idle, Event::Mic) => {
                self.phase = Asking;
                self.take += 1;
                Effect {
                    ask: true,
                    ..Default::default()
                }
            }
            // There's a model to ask about first; nothing is downloading, or listening.
            (Asking, Event::Offer(bytes)) => {
                self.phase = Offering;
                self.offered = bytes;
                Effect::default()
            }
            // Yes: ask again, and this time the model comes. Only the row's own button says it: a
            // second click of what asked (Study's Talk chip) isn't one.
            (Offering, Event::Confirm) => {
                self.phase = Asking;
                self.take += 1;
                Effect {
                    agree: true,
                    ask: true,
                    ..Default::default()
                }
            }
            // The ask waits for a download: the row shows it.
            (Asking | Preparing, Event::Preparing(progress)) => {
                self.phase = Preparing;
                self.progress = Some(progress);
                Effect::default()
            }
            (
                Idle | Asking | Preparing,
                Event::Started {
                    live,
                    value,
                    cursor,
                },
            ) => {
                self.phase = Listening;
                self.progress = None;
                self.live = live;
                self.clear();
                self.since = Some(Instant::now());
                self.cursor = cursor.min(value.len());
                while !value.is_char_boundary(self.cursor) {
                    self.cursor -= 1;
                }
                self.value = value;
                self.levels = Levels::default();
                Effect::default()
            }
            (Asking | Preparing, Event::Failed(why)) => {
                self.phase = Idle;
                self.progress = None;
                Effect {
                    end: true,
                    toast: Some(why),
                    ..Default::default()
                }
            }
            (Asking | Offering, Event::Cancel) => {
                self.phase = Idle;
                Effect {
                    end: true,
                    ..Default::default()
                }
            }
            // ✕ while getting ready: the download stops (what came stays for next time).
            (Preparing, Event::Cancel) => {
                self.phase = Idle;
                self.progress = None;
                Effect {
                    end: true,
                    abandon: true,
                    ..Default::default()
                }
            }
            (Listening | Finishing, Event::Partial(said)) => {
                self.hear(said);
                // Still being said: the stop it's written with comes with the end of it.
                if !self.said.text.trim_end().ends_with(['.', '?', '!'])
                    && self.interim.ends_with(['.', '?'])
                {
                    self.interim.pop();
                }
                Effect::default()
            }
            (Listening, Event::Mic | Event::Confirm) => {
                self.phase = Finishing;
                Effect {
                    finish: true,
                    ..Default::default()
                }
            }
            (Listening | Finishing, Event::Cancel) => {
                self.clear();
                self.phase = Idle;
                Effect {
                    end: true,
                    ..Default::default()
                }
            }
            // The recognizer ended on its own, or settled after ✓: its text goes in.
            (Listening | Finishing, Event::Final(said)) => {
                if !said.text.trim().is_empty() {
                    self.hear(said);
                }
                self.close(None, true)
            }
            // Not the recognizer's last word, so it goes in but isn't sent.
            (Finishing, Event::GraceOver) if self.live => self.close(None, false),
            // The words still go in; "send it" waits for someone to be looking.
            (Finishing, Event::Background) => {
                self.away = true;
                Effect::default()
            }
            // After ✓ a failure (often "no speech detected" once the audio ends) keeps what
            // was shown, and only says so when there's nothing.
            (Finishing, Event::Failed(why)) => {
                let nothing = self.said.text.trim().is_empty();
                self.close(nothing.then_some(why), false)
            }
            // Not chosen by the user: what was heard stays, and a toast says why it stopped.
            (Listening, Event::Failed(why)) => {
                self.close(Some(said!("composer-dictation-stopped", why = why)), false)
            }
            (Listening, Event::Background) => {
                self.close(Some(said!("composer-dictation-background")), false)
            }
            (Sending, Event::Confirm | Event::SendingOver) => {
                self.phase = Idle;
                Effect {
                    send: true,
                    ..Default::default()
                }
            }
            // Stopped, or out of sight: the text stays in the composer.
            (Sending, Event::Cancel | Event::Background) => {
                self.phase = Idle;
                Effect::default()
            }
            _ => Effect::default(),
        }
    }

    /// End the take with what was heard going in, and the message sent where that was asked and
    /// `settled`. With nothing heard it says "Nothing heard." unless `toast` says something.
    fn close(&mut self, toast: Option<trek_i18n::Said>, settled: bool) -> Effect {
        let heard = self.said.text.trim().to_string();
        let text = self.interim.trim().to_string();
        // A take of only "send it" sends what's typed.
        let count_down = settled && self.asks_send && !self.away;
        // "Scratch that" can leave nothing: undo still brings back what was said.
        let commits = !text.is_empty() || !heard.is_empty() && !count_down;
        self.clear();
        self.phase = if count_down {
            Phase::Sending
        } else {
            Phase::Idle
        };
        self.since = count_down.then(Instant::now);
        Effect {
            end: true,
            toast: toast.or_else(|| {
                heard
                    .is_empty()
                    .then(|| said!("composer-dictation-nothing"))
            }),
            heard: (commits && heard != text).then_some(heard),
            commit: commits.then_some(text),
            count_down,
            ..Default::default()
        }
    }

    fn clear(&mut self) {
        self.interim.clear();
        self.said = Said::default();
        (self.asks_send, self.away) = (false, false);
        (self.unchanged, self.quiet) = (0, 0);
        self.since = None;
        self.length = Duration::ZERO;
    }

    /// How long the take has been going: "0:07".
    pub fn clock(&self) -> String {
        let secs = self.length.as_secs();
        format!("{}:{:02}", secs / 60, secs % 60)
    }

    /// How much of the wait to send is left, 1 to 0.
    pub fn left(&self) -> f32 {
        let gone = self.since.map_or(0., |at| at.elapsed().as_secs_f32());
        (1. - gone / SENDING.as_secs_f32()).clamp(0., 1.)
    }

    /// The wait to send in words, for reduced motion: "Sending in 2…".
    pub fn sending_in(&self) -> String {
        let secs = (self.left() * SENDING.as_secs_f32()).ceil().max(1.);
        t!("composer-dictation-sending-in", seconds = secs as u32)
    }

    /// The text area while listening: the composer's text with what's heard so far at the
    /// caret, and that part's range (styled as interim).
    pub fn preview(&self) -> (String, Range<usize>) {
        let (before, after) = self.value.split_at(self.cursor);
        if self.interim.trim().is_empty() {
            return (self.value.clone(), self.cursor..self.cursor);
        }
        let padded = fitted(&self.value, self.cursor, &self.interim);
        let lead = padded.len() - padded.trim_start().len();
        let start = before.len() + lead;
        let end = start + padded.trim().len();
        (format!("{before}{padded}{after}"), start..end)
    }
}

/// Words that start a sentence and are written small inside one: any other may be a name.
const SMALL: &[&str] = &[
    "A", "After", "All", "Also", "An", "And", "As", "At", "Because", "Before", "But", "By", "Can",
    "Do", "For", "From", "How", "If", "In", "Into", "Is", "It", "Its", "Just", "Make", "Not", "On",
    "Only", "Or", "Please", "So", "Some", "Than", "That", "The", "Their", "Then", "There", "These",
    "They", "This", "Those", "To", "Use", "We", "What", "When", "Where", "Which", "While", "Who",
    "Why", "With", "Without", "You", "Your",
];

/// What was said as it goes in at `cursor` of `value` (`spaced`): inside a sentence, without the
/// capital and the stop it would have as one of its own.
pub fn fitted(value: &str, cursor: usize, text: &str) -> String {
    if text.trim().is_empty() {
        return String::new();
    }
    let cursor = cursor.min(value.len());
    let before = value[..cursor].trim_end_matches(' ');
    let inside = before
        .chars()
        .next_back()
        .is_some_and(|c| c.is_alphanumeric() || matches!(c, ',' | ';' | '(' | '`' | '"' | '\''));
    let goes_on = value[cursor..]
        .trim_start_matches(' ')
        .starts_with(char::is_lowercase);
    let mut text = text.trim().to_string();
    let first = text.split_whitespace().next().unwrap_or_default();
    if inside && SMALL.contains(&first) {
        text = format!("{}{}", first.to_lowercase(), &text[first.len()..]);
    }
    if goes_on && text.ends_with('.') && !text.ends_with("..") {
        text.pop();
    }
    spaced(value, cursor, &text)
}

/// Dictated `text` as it goes in at `cursor` of `value`: trimmed, with a space either side
/// where it would otherwise run into a word, and a list on a line of its own.
pub fn spaced(value: &str, cursor: usize, text: &str) -> String {
    let cursor = cursor.min(value.len());
    let left = cursor > 0 && !value[..cursor].ends_with(char::is_whitespace);
    let right = cursor < value.len() && !value[cursor..].starts_with(char::is_whitespace);
    let list = text.trim_start().starts_with("- ") || text.trim_start().starts_with("1. ");
    format!(
        "{}{}{}",
        match (left, list) {
            (true, true) => "\n",
            (true, false) => " ",
            _ => "",
        },
        text.trim(),
        if right { " " } else { "" }
    )
}

/// The waveform's history: one smoothed level per tick, newest last, each 0 (silence, a dot)
/// to 1 (loud, a full bar). Readings are taken against the room, so a fan isn't speech, and
/// a loud voice fills the strip while a quiet one stays lower: the bars say how well it's heard.
pub struct Levels {
    bars: VecDeque<f32>,
    /// The smoothed level, between ticks.
    now: f32,
    /// How loud the room is, and the voice.
    room: f32,
    voice: f32,
    /// The last half second's level, taken five times a second (`steady`).
    steady: f32,
    /// Readings so far.
    count: u32,
    /// When the last reading came: the strip moves between them (`drift`).
    at: Option<Instant>,
}

/// Bars kept: more than the widest strip shows at [`PITCH`].
pub const KEPT: usize = 400;
/// A bar and its gap, in px: at 20 ticks a second the strip scrolls 80 px/s.
pub const PITCH: f32 = 4.;
/// The bars of the meter that stands still (reduced motion).
const STILL: usize = 24;
/// A voice at an ordinary distance, which fills the strip: a louder one is measured against
/// itself, a quieter one against this.
const ORDINARY: f32 = 0.65;

impl Default for Levels {
    fn default() -> Self {
        Self {
            bars: VecDeque::with_capacity(KEPT),
            now: 0.,
            room: 0.,
            voice: ORDINARY,
            steady: 0.,
            count: 0,
            at: None,
        }
    }
}

impl Levels {
    /// Take one reading (0 to 1, the loudest since the last tick). Rises quickly and falls
    /// back more slowly, so syllables read as bursts rather than flicker.
    pub fn push(&mut self, raw: f32) {
        let raw = if raw.is_finite() {
            raw.clamp(0., 1.)
        } else {
            0.
        };
        // The room is the quietest it's been, let up slowly; words have gaps, a fan doesn't.
        self.room = if raw < self.room {
            raw
        } else {
            (self.room + (raw - self.room) * 0.01).min(0.45)
        };
        self.voice = if raw > self.voice {
            self.voice + (raw - self.voice) * 0.5
        } else {
            (self.voice - 0.001).max(ORDINARY)
        };
        let span = (self.voice - self.room).max(0.2);
        let level = ((raw - self.room) / span * 0.95).clamp(0., 1.);
        let level = if level < 0.08 { 0. } else { level };
        let rate = if level > self.now { 0.8 } else { 0.35 };
        self.now += (level - self.now) * rate;
        if self.now < 0.02 {
            self.now = 0.;
        }
        if self.bars.len() == KEPT {
            self.bars.pop_front();
        }
        self.bars.push_back(self.now);
        self.at = Some(Instant::now());
        self.count = self.count.wrapping_add(1);
        if self.count.is_multiple_of(4) {
            let last = self.bars.iter().rev().take(10);
            self.steady = last.clone().sum::<f32>() / last.count().max(1) as f32;
        }
    }

    /// The level for a meter that stands still: the last half second's, five times a second, so
    /// it follows the voice without flickering.
    pub fn steady(&self) -> f32 {
        self.steady
    }

    /// Oldest first.
    pub fn bars(&self) -> impl DoubleEndedIterator<Item = f32> + ExactSizeIterator + '_ {
        self.bars.iter().copied()
    }

    /// How far the strip is between the last reading and the next, 0 to 1.
    pub fn drift(&self) -> f32 {
        self.at.map_or(0., |at| {
            (at.elapsed().as_secs_f32() / TICK.as_secs_f32()).min(1.)
        })
    }
}

/// The waveform's dotted line as a progress bar, while dictation gets ready: solid as far as
/// it's got (`fraction`, 0 to 1), the waveform's dots after.
pub fn progress_line(fraction: f32, color: Hsla) -> impl IntoElement {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0., 1.)
    } else {
        0.
    };
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let h = f32::from(bounds.size.height);
            let w = f32::from(bounds.size.width);
            let left = f32::from(bounds.origin.x);
            let mid = f32::from(bounds.origin.y) + h / 2.;
            let done = (w * fraction / PITCH).floor() * PITCH;
            if done > 0. {
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(left), px(mid - 1.)), size(px(done), px(2.))),
                        color,
                    )
                    // scale: ok, the progress line's ends
                    .corner_radii(px(1.)),
                );
            }
            // As `waveform` shades a silent slot's dot.
            let dot = color.opacity(0.45);
            let mut x = left + done;
            while x + 2. <= left + w {
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(x), px(mid - 1.)), size(px(2.), px(2.))),
                        dot,
                    )
                    // scale: ok, the waveform's dots
                    .corner_radii(px(1.)),
                );
                x += PITCH;
            }
        },
    )
    .flex_1()
    .min_w_0()
    .h(px(22.))
}

/// The bar strip: the newest at the right edge, silence as dots, the left end faded. The voice
/// now is drawn in `strong`, and settles into `color` as it moves away.
///
/// `drift`: how far it has moved since the last reading (`Levels::drift`), so it glides. `None`
/// (reduced motion): nothing travels; [`STILL`] bars stand in the middle and rise to `steady`.
pub fn waveform(
    levels: Vec<f32>,
    drift: Option<f32>,
    steady: f32,
    strong: Hsla,
    color: Hsla,
) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let h = f32::from(bounds.size.height);
            let w = f32::from(bounds.size.width);
            let left = f32::from(bounds.origin.x);
            let mid = f32::from(bounds.origin.y) + h / 2.;
            let right = left + w;
            let slots = (w / PITCH).floor() as usize;
            let mut bar = |x: f32, level: f32, shade: Hsla| {
                let tall = (2. + level * (h - 2.)).min(h);
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(x), px(mid - tall / 2.)), size(px(2.), px(tall))),
                        shade,
                    )
                    // scale: ok, the waveform's bars
                    .corner_radii(px(1.)),
                );
            };
            // A silent slot's dot is 0.45 of the colour, as the design draws it.
            let dot = color.opacity(0.45);
            let Some(drift) = drift else {
                let from = slots.saturating_sub(STILL) / 2;
                for i in 0..slots {
                    let x = left + i as f32 * PITCH;
                    // Tallest in the middle, down to a third at either end.
                    let level = if (from..from + STILL).contains(&i) {
                        let at = ((i - from) as f32 + 0.5) / STILL as f32;
                        steady * (0.33 + 0.67 * (at * std::f32::consts::PI).sin())
                    } else {
                        0.
                    };
                    bar(x, level, if level > 0. { color } else { dot });
                }
                return;
            };
            let fade = 48f32.min(w / 3.);
            // Every slot has a dot; slots with sound rise into bars.
            let heard = levels.iter().rev().copied().chain(std::iter::repeat(0.));
            for (i, level) in heard.take(slots + 1).enumerate() {
                let x = right - (i as f32 + drift) * PITCH - 2.;
                if x < left {
                    break;
                }
                let alpha = if fade > 0. {
                    ((x - left) / fade).clamp(0., 1.)
                } else {
                    1.
                };
                // The newest grows from a dot as it comes in.
                let level = if i == 0 { level * drift } else { level };
                let near = (1. - (i as f32 + drift) / 14.).max(0.);
                let shade = if level > 0. {
                    color.blend(strong.opacity(near))
                } else {
                    dot
                };
                bar(x, level, shade.opacity(alpha));
            }
        },
    )
    .flex_1()
    .min_w_0()
    .h(px(22.))
}
