//! What a take's sound becomes, for the on-device engine (`local`): when the user is speaking
//! (`Speech`: the sound's loudness against the room's own noise, which also ends a take that
//! goes quiet), which part of the take each of Whisper's passes decodes and how the passes add up
//! to the take's text (`Transcript`), and which of Whisper's output is words (`clean`). Plain code
//! every platform's tests run; `local` runs Whisper over what these choose.

use super::audio::RATE;
use crate::segments::unspaced;
use std::ops::Range;

/// A frame of loudness: 20 ms.
pub const FRAME: usize = RATE as usize / 50;
/// A minute without a word ends a take, as Windows' recognizer was set to (`winrt::SILENCE`):
/// waiting for the first words, and after the last ones.
pub const FIRST_WORDS: usize = 60 * RATE as usize;
pub const SILENCE: usize = 60 * RATE as usize;
/// The open part of a take settles once a pass over it runs past this: everything before its
/// last phrase stays as heard, and later passes decode only from there, so a long take costs no
/// more per pass than a short one.
pub const SETTLE_AFTER: usize = 20 * RATE as usize;
/// Sound kept either side of the speech a pass decodes: a long silence is where Whisper makes up
/// words ("Thank you."), and these are enough for a soft first or last syllable.
pub const PAD: usize = RATE as usize * 3 / 10;

/// Where speech starts in a room: the room's own noise starts here and settles to what it is.
const FLOOR_START: f32 = -60.;
/// Speech is this much louder than the room…
const MARGIN: f32 = 10.;
/// …and at least this loud (dBFS): quieter is never a voice into a microphone.
const QUIETEST: f32 = -52.;
/// Frames in a row (60 ms) before loud sound counts as speech, so a click doesn't.
const RUN: usize = 3;
/// How fast the room's level rises to louder sound, per frame (it falls to quieter sound at
/// once): about 7 s to settle, so a voice, which keeps pausing, never becomes the room.
const RISE: f32 = 0.003;

/// When the user is speaking, frame by frame: louder than the room by `MARGIN` (and than
/// `QUIETEST`) for `RUN` frames in a row. Samples go in as the take records them.
#[derive(Debug)]
pub struct Speech {
    /// The room's own level, dBFS.
    floor: f32,
    /// Loud frames in a row, and the sample their run started at.
    run: usize,
    run_start: usize,
    frames: usize,
    /// The part of a frame not yet whole.
    pending: Vec<f32>,
    /// From the first sample of speech to one past the last, once there's been some.
    heard: Option<Range<usize>>,
}

impl Default for Speech {
    fn default() -> Self {
        Speech {
            floor: FLOOR_START,
            run: 0,
            run_start: 0,
            frames: 0,
            pending: Vec::with_capacity(FRAME),
            heard: None,
        }
    }
}

impl Speech {
    /// The take's next samples.
    pub fn push(&mut self, mut samples: &[f32]) {
        while !samples.is_empty() {
            let take = (FRAME - self.pending.len()).min(samples.len());
            self.pending.extend_from_slice(&samples[..take]);
            samples = &samples[take..];
            if self.pending.len() == FRAME {
                let frame = std::mem::take(&mut self.pending);
                self.frame(&frame);
                self.pending = frame;
                self.pending.clear();
            }
        }
    }

    fn frame(&mut self, frame: &[f32]) {
        let power = frame.iter().map(|s| s * s).sum::<f32>() / frame.len() as f32;
        let db = (10. * power.max(1e-10).log10()).max(-100.);
        let start = self.frames * FRAME;
        if db > (self.floor + MARGIN).max(QUIETEST) {
            if self.run == 0 {
                self.run_start = start;
            }
            self.run += 1;
            if self.run >= RUN {
                let end = start + FRAME;
                self.heard = Some(match self.heard.take() {
                    Some(h) => h.start..end,
                    None => self.run_start..end,
                });
            }
        } else {
            self.run = 0;
        }
        if db < self.floor {
            self.floor = db;
        } else {
            self.floor += (db - self.floor) * RISE;
        }
        self.frames += 1;
    }

    /// Samples taken so far.
    pub fn samples(&self) -> usize {
        self.frames * FRAME + self.pending.len()
    }

    /// From the first speech to the end of the last, if any.
    pub fn heard(&self) -> Option<Range<usize>> {
        self.heard.clone()
    }
}

/// A take `recorded` this far, with speech where it was `heard`, should end on its own: a minute
/// with nothing said, from its start or since the last words.
pub fn unspoken(recorded: usize, heard: Option<&Range<usize>>) -> bool {
    match heard {
        None => recorded >= FIRST_WORDS,
        Some(h) => recorded.saturating_sub(h.end) >= SILENCE,
    }
}

/// A phrase Whisper heard, and where it is in the take, in samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub span: Range<usize>,
    pub text: String,
}

/// A take's text as Whisper's passes make it. A pass decodes the open part of the take (from
/// `from` to as far as it's been recorded) and replaces what the last pass made of it; once the
/// open part is long, its phrases but the last settle and the open part starts after them.
#[derive(Debug, Default)]
pub struct Transcript {
    settled: Vec<String>,
    from: usize,
    /// The latest pass's phrases over the open part.
    open: Vec<String>,
}

impl Transcript {
    /// Where the open part starts.
    pub fn from(&self) -> usize {
        self.from
    }

    /// What a pass over the take recorded up to `to` decodes, given where speech was `heard`:
    /// the open part, less the silence before its first speech and after its last but for
    /// `PAD` either side. `None` when there's been no speech in it to decode.
    pub fn window(&self, to: usize, heard: Option<&Range<usize>>) -> Option<Range<usize>> {
        let heard = heard?;
        if heard.end <= self.from {
            return None;
        }
        let start = heard
            .start
            .max(self.from)
            .saturating_sub(PAD)
            .max(self.from);
        let end = heard.end.saturating_add(PAD).min(to);
        (end > start).then_some(start..end)
    }

    /// A pass over `window` heard `segments`: the take's text so far. A pass that ran past
    /// `SETTLE_AFTER` from the open part's start settles its phrases but the last.
    pub fn heard(&mut self, window: Range<usize>, segments: Vec<Segment>) -> String {
        let phrases: Vec<Segment> = segments
            .into_iter()
            .filter_map(|s| {
                let text = clean(&s.text);
                (!text.is_empty()).then_some(Segment { text, ..s })
            })
            .collect();
        if window.end.saturating_sub(self.from) > SETTLE_AFTER && phrases.len() >= 2 {
            let (done, last) = phrases.split_at(phrases.len() - 1);
            self.settled.extend(done.iter().map(|s| s.text.clone()));
            if let Some(end) = done.last().map(|s| s.span.end) {
                self.from = end.clamp(self.from, window.end);
            }
            self.open = last.iter().map(|s| s.text.clone()).collect();
        } else {
            self.open = phrases.into_iter().map(|s| s.text).collect();
        }
        self.text()
    }

    /// Everything heard so far.
    pub fn text(&self) -> String {
        join(self.settled.iter().chain(&self.open))
    }
}

/// Phrases one after another: a space between them, except where both sides are written
/// without spaces (Chinese and Japanese).
fn join<'a>(phrases: impl Iterator<Item = &'a String>) -> String {
    let mut text = String::new();
    for phrase in phrases {
        let joins = text
            .chars()
            .last()
            .zip(phrase.chars().next())
            .is_some_and(|(left, right)| !unspaced(left) && !unspaced(right));
        if joins {
            text.push(' ');
        }
        text.push_str(phrase);
    }
    text
}

/// A phrase of Whisper's as words: what it marks as no speech at all goes (`[BLANK_AUDIO]`,
/// `[Music]`, a phrase that's all `(sighs)`, ♪), spaces are tidied, and a phrase with no letter
/// or digit left is nothing.
pub fn clean(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut depth = 0usize;
    for c in text.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            '♪' | '♫' | '♬' => {}
            c if depth == 0 => kept.push(c),
            _ => {}
        }
    }
    let mut text = kept.split_whitespace().collect::<Vec<_>>().join(" ");
    let whole = |open: char, close: char, t: &str| {
        t.starts_with(open) && t.ends_with(close) && t[1..].find(close) == Some(t.len() - 2)
    };
    if whole('(', ')', &text) || whole('*', '*', &text) && text.len() > 1 {
        text.clear();
    }
    if !text.chars().any(char::is_alphanumeric) {
        text.clear();
    }
    text
}

/// A take's text as it goes in, in `language` (Whisper's short name): English starts with a
/// capital and ends with a stop, as the Mac's recognizer writes every take; Whisper now and then
/// leaves the last stop off ("…of x squared"). One that ends in a quote or a bracket, or another
/// language, goes in as Whisper wrote it.
pub fn finished(text: &str, language: Option<&str>) -> String {
    let text = text.trim();
    if language != Some("en") {
        return text.to_string();
    }
    let mut chars = text.chars();
    let mut out: String = chars
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    out.push_str(chars.as_str());
    if out.chars().last().is_some_and(char::is_alphanumeric) {
        out.push('.');
    }
    out
}

/// More words a second than anyone says (a fast talker manages four or five).
pub const WORDS_A_SECOND: f32 = 7.;

/// A pass over `samples` of sound heard more words than anyone could say in that time: Whisper
/// went round and round. A quick pass over the first words, cut off mid-sentence, does ("Use the
/// chain rule to use the chain rule to …", forty times over a second and a half), as its greedy
/// search has no second try. Phrases said again and again by a person ("Hello? Hello? Hello?")
/// stay within it.
pub fn babbled(samples: usize, segments: &[Segment]) -> bool {
    let words: usize = segments
        .iter()
        .map(|s| clean(&s.text).split_whitespace().count())
        .sum();
    words as f32 > WORDS_A_SECOND * samples as f32 / RATE as f32 + 4.
}

/// Any of `segments` has a word in it ([`clean`]).
pub fn worded(segments: &[Segment]) -> bool {
    segments.iter().any(|s| !clean(&s.text).is_empty())
}

/// What Whisper reads before decoding a pass again, for the style it writes in. Left to itself
/// Whisper sometimes writes English plainly, all lowercase and without stops ("use the chain
/// rule to find the derivative of sine of x squared"), where the Mac's recognizer punctuates
/// every take. Tried beside others on Windows' voices, this one gets the capitals and stops back
/// and never comes back itself; one that did ("Hi. Okay, so.") heard noise as "Thank you very
/// much".
pub const WRITTEN: &str = "Hello, how are you?";

/// A pass in `language` (Whisper's short name) came back as English written plainly: letters,
/// not one of them a capital. Only such a pass is decoded again with [`WRITTEN`]: the prompt is
/// English, and given to every English pass it changes takes that were right ("Hello? Hello?"
/// comes back "Hello Hello", now and then with a "Hello" too many).
pub fn plain_english(language: Option<&str>, text: &str) -> bool {
    language == Some("en")
        && text.chars().any(char::is_alphabetic)
        && !text.chars().any(char::is_uppercase)
}

/// The take's language: the one chosen in Settings, else Whisper's guess. One it's sure of is kept,
/// so later passes skip guessing (it costs a pass of the encoder) and a short pause can't flip it.
/// Until then it guesses again in a pass with more speech to go on, up to the take's last, and its
/// guesses are weighed together, so no single one decides.
#[derive(Debug, Default)]
pub struct Language {
    kept: Option<i32>,
    /// What the guesses so far come to, kept or not.
    last: Option<i32>,
    /// Each language's chances in them, added up.
    chances: Vec<f32>,
    /// The speech the latest went on, and whether Whisper was sure of it.
    on: usize,
    sure: bool,
    /// The languages this computer is set to.
    own: Vec<i32>,
}

/// Speech to go on before a guess is kept: 2 s…
pub const ENOUGH: usize = 2 * RATE as usize;
/// …and how sure of it Whisper must be, 0 to 1.
const SURE: f32 = 0.8;
/// A sure guess at less than `ENOUGH` is checked once there's this much: 4 s.
const LONG: usize = 2 * ENOUGH;
/// Where Whisper gives no language this much of a chance, one this computer is set to counts for
/// `OWN` times its own. It settles what Whisper can't ("No." is "Não." as likely as not).
const LIKELY: f32 = 0.5;
const OWN: f32 = 2.;

/// The languages of the speech model (Whisper base), by id: 0 to 98. whisper.cpp guesses among
/// one more, Cantonese (99, "yue"), which only large-v3 has. For base, that one's chance is
/// another token's (the one that asks for a translation), and on a quick pass over the first
/// seconds it can come out on top: plain English was kept as Cantonese, and the take's last
/// pass decoded as Cantonese lost its stops.
pub const LANGUAGES: usize = 99;

impl Language {
    /// `chosen` in Settings, by Whisper's id for it, or to be guessed on a computer set to the
    /// languages `own`.
    pub fn new(chosen: Option<i32>, own: Vec<i32>) -> Language {
        Language {
            kept: chosen,
            own,
            ..Language::default()
        }
    }

    /// The language to decode in, once kept (Whisper's id for it).
    pub fn kept(&self) -> Option<i32> {
        self.kept
    }

    /// The take's language as well as it's known: kept, else the best guess so far.
    pub fn best(&self) -> Option<i32> {
        self.kept.or(self.last)
    }

    /// Whether to guess (again) in a pass over `speech` samples of speech: not once it's kept, nor
    /// over less than the guess there is (when a take's first phrases are settled, a pass covers
    /// its last words alone). A sure guess at little speech is checked once there's `LONG`, and an
    /// unsure one that had enough to go on once there's half as much again. The `last` pass, which
    /// someone waits for, guesses only where the latest guess wasn't sure.
    pub fn due(&self, speech: usize, last: bool) -> bool {
        let from = match (self.sure, self.on < ENOUGH) {
            (true, _) => LONG,
            (false, true) => 0,
            (false, false) => self.on / 2 * 3,
        };
        let more = if last { !self.sure } else { speech >= from };
        self.kept.is_none() && speech > self.on && more
    }

    /// Whisper settled on a language by itself, in a pass it was given none for: the take's until
    /// there's a guess to go by.
    pub fn told(&mut self, id: i32) {
        if self.best().is_none() && (0..LANGUAGES as i32).contains(&id) {
            self.last = Some(id);
        }
    }

    /// Guess in a pass over `speech` samples of speech, where one is [`due`](Self::due): `ask` is
    /// Whisper's chances. A guess that fails costs the take nothing: it goes on with what it knows
    /// of its language so far, and a later pass asks again.
    pub fn listen(
        &mut self,
        speech: usize,
        last: bool,
        ask: impl FnOnce() -> Result<Vec<f32>, String>,
    ) {
        if !self.due(speech, last) {
            return;
        }
        match ask() {
            Ok(chances) => self.guessed(&chances, speech),
            Err(e) => tracing::warn!("dictation: no guess at the language: {e}"),
        }
    }

    /// Whisper gave each language these `chances` (by its id) after `speech` samples of speech.
    /// Those outside the model's languages are no guess.
    pub fn guessed(&mut self, chances: &[f32], speech: usize) {
        if self.kept.is_some() || speech < self.on {
            return;
        }
        let known = &chances[..chances.len().min(LANGUAGES)];
        let all = known.iter().sum::<f32>().max(f32::MIN_POSITIVE);
        // A guess at less than it takes to keep one counts for less.
        let worth = speech.min(ENOUGH) as f32 / ENOUGH as f32;
        self.chances.resize(known.len(), 0.);
        for (sum, chance) in self.chances.iter_mut().zip(known) {
            *sum += chance / all * worth;
        }
        self.on = speech;
        let sure = (0..known.len()).find(|id| known[*id] / all >= SURE);
        self.sure = sure.is_some();
        if speech >= ENOUGH && self.sure {
            self.kept = sure.map(|id| id as i32);
        }
        let together = &self.chances;
        let likeliest = |own: f32| {
            let weight = |id: usize| match self.own.contains(&(id as i32)) {
                true => together[id] * own,
                false => together[id],
            };
            (0..together.len()).max_by(|a, b| weight(*a).total_cmp(&weight(*b)))
        };
        let clear = |id: &usize| together[*id] >= LIKELY * together.iter().sum::<f32>();
        let best = likeliest(1.).filter(clear).or_else(|| likeliest(OWN));
        self.last = best.map(|id| id as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: usize = RATE as usize;

    /// `seconds` of a tone at `db` dBFS (RMS), or of silence below -100.
    fn sound(db: f32, seconds: f32) -> Vec<f32> {
        let n = (seconds * RATE as f32) as usize;
        if db <= -100. {
            return vec![0.; n];
        }
        let amp = 10f32.powf(db / 20.) * std::f32::consts::SQRT_2;
        (0..n)
            .map(|i| amp * (i as f32 * 2. * std::f32::consts::PI * 220. / RATE as f32).sin())
            .collect()
    }

    fn seg(from: f32, to: f32, text: &str) -> Segment {
        Segment {
            span: (from * SECOND as f32) as usize..(to * SECOND as f32) as usize,
            text: text.into(),
        }
    }

    #[test]
    fn speech_is_what_rises_above_the_room() {
        let mut s = Speech::default();
        s.push(&sound(-70., 1.));
        assert_eq!(s.heard(), None, "a quiet room");
        s.push(&sound(-30., 0.5));
        let heard = s.heard().expect("a voice");
        assert_eq!(heard, SECOND..SECOND + SECOND / 2);
        s.push(&sound(-70., 0.4));
        assert_eq!(s.heard(), Some(heard), "the pause after isn't speech");
        assert_eq!(s.samples(), SECOND * 19 / 10);
    }

    #[test]
    fn a_click_isnt_speech_and_packets_can_split_frames() {
        let mut s = Speech::default();
        s.push(&sound(-70., 0.5));
        // 40 ms of loud: two frames, short of a run.
        s.push(&sound(-20., 0.04));
        s.push(&sound(-70., 0.5));
        assert_eq!(s.heard(), None);
        // The same speech in odd packets is found where it is.
        let mut s = Speech::default();
        let all = [sound(-70., 0.5), sound(-25., 0.3), sound(-70., 0.2)].concat();
        for chunk in all.chunks(77) {
            s.push(chunk);
        }
        assert_eq!(s.heard(), Some(SECOND / 2..SECOND / 2 + SECOND * 3 / 10));
    }

    #[test]
    fn a_noisy_room_becomes_the_floor_and_speech_still_stands_out() {
        let mut s = Speech::default();
        // A fan at -45 dB: loud enough to pass for speech while the floor finds it…
        s.push(&sound(-45., 15.));
        let early = s.heard();
        // …but not once it has: ten seconds more of it are the room.
        s.push(&sound(-45., 10.));
        assert_eq!(s.heard(), early, "the fan stopped counting as speech");
        assert!(
            early.as_ref().is_some_and(|h| h.end < 10 * SECOND),
            "{early:?}"
        );
        s.push(&sound(-25., 1.));
        assert_eq!(s.heard().map(|h| h.end), Some(26 * SECOND));
    }

    #[test]
    fn digital_silence_doesnt_make_everything_speech() {
        let mut s = Speech::default();
        s.push(&vec![0.; SECOND]);
        s.push(&sound(-56., 2.));
        assert_eq!(s.heard(), None, "below QUIETEST whatever the floor");
    }

    #[test]
    fn a_minute_with_nothing_said_ends_the_take() {
        let over = |s: &Speech| unspoken(s.samples(), s.heard().as_ref());
        let mut s = Speech::default();
        s.push(&sound(-70., 59.9));
        assert!(!over(&s));
        s.push(&sound(-70., 0.2));
        assert!(over(&s), "no first words in a minute");

        let mut s = Speech::default();
        s.push(&sound(-70., 30.));
        s.push(&sound(-25., 2.));
        s.push(&sound(-70., 59.));
        assert!(!over(&s), "a long pause to think");
        s.push(&sound(-70., 1.5));
        assert!(over(&s), "a minute since the last words");
    }

    #[test]
    fn a_pass_decodes_the_speech_in_the_open_part() {
        let t = Transcript::default();
        assert_eq!(t.window(10 * SECOND, None), None, "nothing said yet");
        let heard = 2 * SECOND..5 * SECOND;
        assert_eq!(
            t.window(10 * SECOND, Some(&heard)),
            Some(2 * SECOND - PAD..5 * SECOND + PAD),
            "the silence either side goes, but for a pad"
        );
        assert_eq!(
            t.window(5 * SECOND, Some(&(0..5 * SECOND))),
            Some(0..5 * SECOND),
            "the pad never runs past either end"
        );
    }

    #[test]
    fn passes_revise_the_text_and_a_long_take_settles() {
        let mut t = Transcript::default();
        assert_eq!(
            t.heard(0..3 * SECOND, vec![seg(0.2, 2.8, " Make the")]),
            "Make the"
        );
        assert_eq!(
            t.heard(
                0..6 * SECOND,
                vec![
                    seg(0.2, 3.1, " Make the buttons bigger."),
                    seg(3.4, 5.8, " But")
                ]
            ),
            "Make the buttons bigger. But",
            "each pass replaces the last"
        );
        assert_eq!(t.from(), 0, "short: nothing settles");
        // Past 20 s, all but the last phrase settle, and the open part starts after them.
        let said = t.heard(
            0..21 * SECOND,
            vec![
                seg(0.2, 3.1, " Make the buttons bigger."),
                seg(3.4, 12.0, " But keep the padding."),
                seg(12.5, 20.9, " And the font"),
            ],
        );
        assert_eq!(
            said,
            "Make the buttons bigger. But keep the padding. And the font"
        );
        assert_eq!(t.from(), 12 * SECOND);
        // The next pass decodes from there, and its phrases follow the settled ones.
        let heard = 0..23 * SECOND;
        assert_eq!(
            t.window(24 * SECOND, Some(&heard)),
            Some(12 * SECOND..23 * SECOND + PAD)
        );
        assert_eq!(
            t.heard(
                12 * SECOND..23 * SECOND,
                vec![seg(12.5, 22.8, " And the font size too.")]
            ),
            "Make the buttons bigger. But keep the padding. And the font size too."
        );
    }

    #[test]
    fn a_long_single_phrase_waits_to_settle() {
        let mut t = Transcript::default();
        t.heard(0..25 * SECOND, vec![seg(0., 25., " On and on")]);
        assert_eq!(t.from(), 0, "one phrase: nowhere to cut");
        assert_eq!(t.text(), "On and on");
    }

    #[test]
    fn whispers_marks_for_no_speech_are_dropped() {
        assert_eq!(clean(" [BLANK_AUDIO]"), "");
        assert_eq!(clean("[Music] ♪ la la ♪"), "la la");
        assert_eq!(clean(" (sighs)"), "");
        assert_eq!(clean("*laughs*"), "");
        assert_eq!(clean(" ..."), "");
        assert_eq!(clean("  Hello,   world.  "), "Hello, world.");
        assert_eq!(
            clean("Call it (the new one) Trek."),
            "Call it (the new one) Trek.",
            "brackets inside a phrase are words"
        );
        assert_eq!(clean("(one) and (two)"), "(one) and (two)");
        let mut t = Transcript::default();
        assert_eq!(
            t.heard(
                0..4 * SECOND,
                vec![seg(0., 1., "[BLANK_AUDIO]"), seg(1., 3., " Hello.")]
            ),
            "Hello."
        );
    }

    #[test]
    fn phrases_join_with_a_space_except_in_scripts_without_them() {
        let mut t = Transcript::default();
        t.heard(
            0..4 * SECOND,
            vec![
                seg(0., 1., "今日は晴れです。"),
                seg(1., 2., "散歩に行きます。"),
            ],
        );
        assert_eq!(t.text(), "今日は晴れです。散歩に行きます。");
        t.heard(
            0..4 * SECOND,
            vec![seg(0., 1., "안녕하세요."), seg(1., 2., "반갑습니다.")],
        );
        assert_eq!(t.text(), "안녕하세요. 반갑습니다.");
    }

    /// What Whisper makes of a sound, for `guessed`: `chances` of some languages, by id.
    fn chances(of: &[(usize, f32)]) -> Vec<f32> {
        let mut all = vec![0.001; LANGUAGES + 1];
        for (id, chance) in of {
            all[*id] = *chance;
        }
        all
    }

    #[test]
    fn a_guess_that_fails_doesnt_end_the_take() {
        let fails = || Err("the encoder failed".to_string());
        let mut l = Language::new(None, vec![]);
        l.listen(SECOND, false, fails);
        assert_eq!(l.best(), None, "left to Whisper's own pass");
        l.told(LANGUAGES as i32);
        assert_eq!(l.best(), None, "Cantonese isn't one of them");
        l.told(0);
        assert_eq!(l.best(), Some(0), "and what that heard it as");
        let mut german = vec![0.; LANGUAGES];
        german[2] = 1.;
        l.listen(SECOND, false, || Ok(german));
        assert_eq!(l.best(), Some(2), "asked again in the next pass");
        l.listen(3 * LONG, false, fails);
        assert_eq!(l.best(), Some(2), "what was heard before stands");
        l.listen(SECOND, false, || panic!("nothing new to go on"));
    }

    /// The fault: whatever two seconds of speech sounded like was the take's language to its end,
    /// and a take in German came back as English.
    #[test]
    fn an_unsure_guess_doesnt_bind_the_take() {
        let (english, german) = (0, 2);
        let mut l = Language::default();
        l.guessed(&chances(&[(english, 0.4), (german, 0.3)]), ENOUGH);
        assert_eq!(l.best(), Some(0), "the best there is for that pass");
        assert_eq!(l.kept(), None, "but not for the take");
        l.guessed(&chances(&[(english, 0.1), (german, 0.8)]), 2 * ENOUGH);
        assert_eq!(l.kept(), Some(2), "more speech told");
    }

    #[test]
    fn the_language_is_kept_once_whisper_is_sure_of_it() {
        let sure = |id| chances(&[(id, 0.9)]);
        let mut l = Language::default();
        assert_eq!(l.best(), None);
        l.guessed(&sure(3), ENOUGH - 1);
        assert_eq!(l.kept(), None, "too little speech to trust");
        assert_eq!(l.best(), Some(3), "but it's the best guess so far");
        // Cantonese, which the base model doesn't have: its "guess" is another token's chance.
        l.guessed(&chances(&[(3, 0.3), (LANGUAGES, 0.6)]), ENOUGH);
        assert_eq!(l.best(), Some(3), "no guess either");
        l.guessed(&sure(0), ENOUGH);
        assert_eq!(l.kept(), Some(0));
        l.guessed(&sure(5), 10 * ENOUGH);
        assert_eq!(l.kept(), Some(0), "kept for the rest of the take");
    }

    /// Once a take's first phrases are settled, a pass covers its last words alone.
    #[test]
    fn a_guess_from_less_speech_doesnt_replace_one_from_more() {
        let (english, portuguese) = (0, 8);
        let mut l = Language::new(None, vec![0]);
        l.guessed(&chances(&[(english, 0.1), (portuguese, 0.7)]), 9 * ENOUGH);
        l.guessed(&chances(&[(english, 0.9), (portuguese, 0.05)]), ENOUGH);
        assert_eq!(l.best(), Some(8));
        assert_eq!(l.kept(), None);
    }

    /// Three guesses at English, then one at Welsh: an English take with an accent came back in
    /// Welsh, by its last guess alone.
    #[test]
    fn one_guess_doesnt_outweigh_all_the_others() {
        let (english, welsh) = (0, 38);
        let mut l = Language::default();
        for (speech, english_chance) in [(1, 0.6), (2, 0.53), (3, 0.62)] {
            let of = [(english, english_chance), (welsh, 0.2)];
            l.guessed(&chances(&of), speech * ENOUGH / 2);
        }
        l.guessed(&chances(&[(english, 0.2), (welsh, 0.7)]), 3 * ENOUGH);
        assert_eq!(l.best(), Some(0));
    }

    /// ✓ waits for a guess that's being made, so a short take whose first was sure makes no other.
    #[test]
    fn a_short_take_isnt_guessed_at_again_where_the_first_guess_was_sure() {
        let mut l = Language::default();
        l.guessed(&chances(&[(0, 0.95)]), ENOUGH / 2);
        assert!(!l.due(LONG - 1, false));
        assert!(l.due(LONG, false), "a longer one is, to be surer");
        assert!(!l.due(LONG, true), "but not while someone waits");
    }

    /// Guessing costs a pass of the encoder, so an unsure take isn't guessed at in every pass.
    #[test]
    fn another_guess_waits_for_more_speech_to_go_on() {
        let unsure = chances(&[(0, 0.4), (2, 0.3)]);
        let mut l = Language::default();
        assert!(l.due(ENOUGH / 2, false));
        l.guessed(&unsure, ENOUGH / 2);
        assert!(!l.due(ENOUGH / 2, true), "nothing more was said");
        assert!(l.due(ENOUGH, false), "the first that may be kept");
        l.guessed(&unsure, ENOUGH);
        assert!(!l.due(ENOUGH * 5 / 4, false));
        assert!(
            l.due(ENOUGH * 5 / 4, true),
            "the last pass has the last say"
        );
        assert!(l.due(ENOUGH * 3 / 2, false));
        assert!(!l.due(ENOUGH / 2, true), "only the take's last words");
        l.guessed(&chances(&[(2, 0.9)]), ENOUGH * 3 / 2);
        assert!(!l.due(9 * ENOUGH, true), "kept");
    }

    #[test]
    fn a_chosen_language_isnt_guessed_at() {
        let mut l = Language::new(Some(7), vec![0]);
        assert_eq!(l.kept(), Some(7), "from the first pass");
        l.guessed(&chances(&[(0, 0.99)]), 10 * ENOUGH);
        assert_eq!(l.kept(), Some(7));
    }

    /// "No." from someone with an English computer isn't "Não.", nor the other way round; what
    /// they plainly speak goes before what the computer is set to.
    #[test]
    fn the_computers_own_languages_settle_a_close_guess() {
        let (english, portuguese) = (0, 8);
        let close = chances(&[(english, 0.19), (portuguese, 0.2)]);
        let guess = |own: i32, chances: &[f32]| {
            let mut l = Language::new(None, vec![own]);
            l.guessed(chances, ENOUGH / 2);
            l.best()
        };
        assert_eq!(guess(0, &close), Some(0));
        assert_eq!(guess(8, &close), Some(8));
        let plain = chances(&[(english, 0.35), (portuguese, 0.6)]);
        assert_eq!(guess(0, &plain), Some(8));
    }

    #[test]
    fn an_english_take_goes_in_with_a_capital_and_a_stop() {
        let en = Some("en");
        assert_eq!(
            finished(
                "Use the chain rule to find the derivative of sine of x squared",
                en
            ),
            "Use the chain rule to find the derivative of sine of x squared."
        );
        assert_eq!(finished(" fix it ", en), "Fix it.");
        // Written already, or ending in what a stop shouldn't follow: as it is.
        assert_eq!(finished("Can you hear me?", en), "Can you hear me?");
        assert_eq!(finished("Done.", en), "Done.");
        assert_eq!(finished("Call it \"done\"", en), "Call it \"done\"");
        assert_eq!(finished("Run it (twice)", en), "Run it (twice)");
        assert_eq!(finished("Use version 2", en), "Use version 2.");
        assert_eq!(finished("", en), "");
        // Another language, or one not known: as Whisper wrote it.
        assert_eq!(finished("usa la regla", Some("es")), "usa la regla");
        assert_eq!(finished("今日は晴れです", Some("ja")), "今日は晴れです");
        assert_eq!(finished("use the chain rule", None), "use the chain rule");
    }

    #[test]
    fn a_pass_that_went_round_and_round_is_told_from_speech() {
        let looped = "Use the chain rule to ".repeat(40);
        assert!(babbled(SECOND * 3 / 2, &[seg(0., 1.5, &looped)]));
        // What people say, quickly or again and again, isn't.
        let said = [seg(0., 3.6, "Trek can now take dictation on Windows.")];
        assert!(!babbled(SECOND * 36 / 10, &said));
        let again = [
            seg(0., 1., "Hello."),
            seg(3., 4., "Hello."),
            seg(6., 7., "Hello."),
        ];
        assert!(!babbled(7 * SECOND, &again));
        assert!(!babbled(
            SECOND / 2,
            &[seg(0., 0.5, "Yes, go ahead and do it")]
        ));
        assert!(!babbled(SECOND, &[]));
        // Whisper's marks for what isn't speech aren't words.
        assert!(!babbled(
            SECOND,
            &[seg(0., 1., "[BLANK_AUDIO] (music) ♪ ♪ ♪ ♪ ♪ ♪ ♪ ♪ ♪ ♪ ♪ ♪")]
        ));
    }

    #[test]
    fn only_english_written_plainly_is_decoded_again() {
        // Plain: decoded again, prompted to write as written.
        let plain = "use the chain rule to find the derivative of sine of x squared";
        assert!(plain_english(Some("en"), plain));
        // As written, another language's (the prompt is English), or no words: kept.
        assert!(!plain_english(Some("en"), "Use the chain rule."));
        assert!(!plain_english(Some("en"), "Hello Hello Hello"));
        assert!(!plain_english(Some("en"), "fix the bug in iOS"));
        assert!(!plain_english(Some("es"), "usa la regla de la cadena"));
        assert!(!plain_english(None, plain));
        assert!(!plain_english(Some("en"), ""));
        assert!(!plain_english(Some("en"), " 42 "));
    }
}
