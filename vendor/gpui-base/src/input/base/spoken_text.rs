//! Trek: a field's text and caret as assistive technology walks them.
//!
//! A field's value alone is enough for a screen reader to read the whole of it, and not for the
//! rest: which letter an arrow key passed, what Backspace took, the word or line the caret is on.
//! Those are read from text runs under the field (`Role::TextRun`), a line on screen each, and
//! the selection on it. AccessKit's adapters turn them into UI Automation's text pattern, AT-SPI's
//! text interface and macOS's text attributes.

use std::ops::Range;

use gpui::accesskit::{Node, NodeId, TextPosition, TextSelection};
use gpui::{A11ySubtreeBuilder, Context, Role};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::input::{InputBaseState, InputModeKind, RopeExt as _};

/// The characters in one run: a run's words are told by their place in it, in a byte. A longer
/// line is several runs, each saying which comes next on the line.
const RUN: usize = 200;

/// The most text given as runs. They're made anew each frame a screen reader is on, so a very
/// long document keeps its value alone.
pub const SPOKEN_TEXT_MAX: usize = 128 * 1024;

/// A stretch of one line: a run's text, by the lengths of its characters in bytes.
#[derive(Debug, PartialEq)]
struct Run {
    /// Where it starts in the field's text, in bytes.
    start: usize,
    text: String,
    /// The bytes in each character, as a reader steps through them (a letter with its accents, a
    /// whole emoji); a line's break is one of its characters.
    lengths: Vec<u8>,
    /// The characters words start at.
    words: Vec<u8>,
    /// It carries on the line of the run before it.
    carries_on: bool,
}

/// The characters of `text`, each no longer than a byte can say.
fn characters(text: &str) -> impl Iterator<Item = &str> {
    text.graphemes(true).flat_map(|whole| {
        // A heap of accents on one letter: its code points, one by one.
        let apart = whole.len() > u8::MAX as usize;
        let ends = whole.char_indices().map(|(at, c)| at..at + c.len_utf8());
        let parts: Vec<Range<usize>> = match apart {
            true => ends.collect(),
            false => vec![0..whole.len()],
        };
        parts.into_iter().map(move |part| &whole[part])
    })
}

/// Where a field's caret is, and how its text lies on screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpokenCaret {
    /// What's selected, in bytes.
    selected: Range<usize>,
    /// The end of it the caret is at.
    caret: usize,
    /// The caret stands at the end of a wrapped row, not at the start of the next: the same
    /// place in the text.
    row_end: bool,
    /// Where a line too long for the field goes on in the next row, in bytes.
    wraps: Vec<usize>,
}

impl<M: InputModeKind> InputBaseState<M> {
    /// Trek: what [`speak_text`] needs beside the text. While an input method composes, the caret
    /// is the one it set, which `cursor` isn't.
    pub fn spoken_caret(&self) -> SpokenCaret {
        let caret = self.active_selection().cursor_offset();
        let mut wraps = vec![];
        if self.soft_wrap && !self.is_single_line() {
            for row in 0..self.text.lines_len() {
                let Some(line) = self.display_map.line(row) else {
                    break;
                };
                let rows = line.wrapped_lines.iter().skip(1);
                if rows.len() > 0 {
                    let start = self.text.line_start_offset(row);
                    wraps.extend(rows.map(|range| start + range.start));
                }
            }
        }
        SpokenCaret {
            selected: self.selected_range(),
            caret,
            row_end: self.line_end_affinity_at(caret),
            wraps,
        }
    }

    /// Trek: put the caret, or a selection, where a screen reader asks for it in the `spoken` runs.
    pub fn select_spoken(
        &mut self,
        spoken: &SpokenRuns,
        selection: &TextSelection,
        cx: &mut Context<Self>,
    ) {
        let (Some((anchor, _)), Some((focus, row_end))) = (
            spoken.offset(&selection.anchor),
            spoken.offset(&selection.focus),
        ) else {
            return;
        };
        self.selected_word_range = None;
        if anchor == focus {
            self.move_to_with_affinity(focus, None, row_end, cx);
        } else {
            self.move_to(anchor, None, cx);
            self.active_selection_mut().reversed = false;
            self.select_to_with_affinity(focus, row_end, cx);
        }
    }
}

/// The runs a field's text was last given in: where each starts in it, the lengths of its
/// characters, and whether the row it ends goes on in the next.
#[derive(Debug, Default)]
pub struct SpokenRuns(Vec<(NodeId, usize, Vec<u8>, bool)>);

impl SpokenRuns {
    fn new(ids: &[NodeId], runs: &[Run]) -> Self {
        let wraps = |ix: usize| {
            !runs[ix].text.ends_with('\n') && runs.get(ix + 1).is_some_and(|next| !next.carries_on)
        };
        let runs = runs.iter().enumerate();
        Self(
            runs.map(|(ix, run)| (ids[ix], run.start, run.lengths.clone(), wraps(ix)))
                .collect(),
        )
    }

    /// Where `at` is in the text, in bytes, and whether that's the end of a wrapped row.
    fn offset(&self, at: &TextPosition) -> Option<(usize, bool)> {
        let (_, start, lengths, wraps) = self.0.iter().find(|(id, ..)| *id == at.node)?;
        let before = lengths.get(..at.character_index)?;
        let passed: usize = before.iter().map(|length| *length as usize).sum();
        Some((start + passed, *wraps && before.len() == lengths.len()))
    }
}

/// `text` in runs: one at least, and one for the empty line after a last line break. A line
/// wrapped at `wraps` is a line for each row, as the arrow keys go through it.
fn runs(text: &str, wraps: &[usize]) -> Vec<Run> {
    let mut out = vec![];
    let mut wraps = wraps.iter().copied().peekable();
    let mut start = 0;
    let last = match text.is_empty() || text.ends_with('\n') {
        true => Some(""),
        false => None,
    };
    for line in text.split_inclusive('\n').chain(last) {
        let words: Vec<usize> = line.unicode_word_indices().map(|(at, _)| at).collect();
        let empty = |start, carries_on| Run {
            start,
            text: String::new(),
            lengths: vec![],
            words: vec![],
            carries_on,
        };
        let mut run = empty(start, false);
        let mut at = 0;
        for character in characters(line) {
            let mut wrapped = false;
            while wraps.next_if(|wrap| *wrap <= start + at).is_some() {
                wrapped = at > 0;
            }
            if wrapped || run.lengths.len() == RUN {
                let next = empty(start + at, !wrapped);
                out.push(std::mem::replace(&mut run, next));
            }
            if words.binary_search(&at).is_ok() {
                run.words.push(run.lengths.len() as u8);
            }
            run.text.push_str(character);
            run.lengths.push(character.len() as u8);
            at += character.len();
        }
        out.push(run);
        start += line.len();
    }
    out
}

/// The run byte `offset` of the text is in, and which of its characters is there.
fn place(runs: &[Run], offset: usize) -> (usize, usize) {
    let ix = runs.partition_point(|run| run.start <= offset).max(1) - 1;
    let mut left = offset.saturating_sub(runs[ix].start);
    let passed = runs[ix].lengths.iter().take_while(|length| {
        let whole = left >= **length as usize;
        left = left.saturating_sub(**length as usize);
        whole
    });
    (ix, passed.count())
}

/// Where the caret is: as `place`, or after the last character of the row it stands at the end of.
fn caret_place(runs: &[Run], caret: &SpokenCaret) -> (usize, usize) {
    match place(runs, caret.caret) {
        (ix, 0) if caret.row_end && ix > 0 && !runs[ix - 1].text.ends_with('\n') => {
            (ix - 1, runs[ix - 1].lengths.len())
        }
        at => at,
    }
}

/// Give the field being built its text in runs, and its selection and caret.
pub fn speak_text(
    builder: &mut A11ySubtreeBuilder,
    text: &str,
    spoken: &SpokenCaret,
) -> SpokenRuns {
    let runs = runs(text, &spoken.wraps);
    let ids: Vec<NodeId> = (0..runs.len())
        .map(|ix| builder.synthetic_node_id(("spoken-text", ix)))
        .collect();
    let at = |(ix, character_index): (usize, usize)| TextPosition {
        node: ids[ix],
        character_index,
    };
    // The end the caret isn't at stays put as the selection grows.
    let selected = &spoken.selected;
    let focus = caret_place(&runs, spoken);
    let anchor = match (selected.is_empty(), spoken.caret == selected.start) {
        (true, _) => focus,
        (false, true) => place(&runs, selected.end),
        (false, false) => place(&runs, selected.start),
    };
    let selection = TextSelection {
        anchor: at(anchor),
        focus: at(focus),
    };
    let given = SpokenRuns::new(&ids, &runs);
    let carries_on: Vec<bool> = runs.iter().map(|run| run.carries_on).collect();
    for (ix, run) in runs.into_iter().enumerate() {
        let mut node = Node::new(Role::TextRun);
        node.set_value(run.text);
        node.set_character_lengths(run.lengths);
        node.set_word_starts(run.words);
        if run.carries_on {
            node.set_previous_on_line(ids[ix - 1]);
        }
        if carries_on.get(ix + 1) == Some(&true) {
            node.set_next_on_line(ids[ix + 1]);
        }
        builder.push_child(ids[ix], node);
    }
    builder.parent_node().set_text_selection(selection);
    given
}

#[cfg(test)]
mod tests {
    use super::{RUN, SpokenCaret, SpokenRuns, caret_place, place};
    use gpui::accesskit::{NodeId, TextPosition};

    fn runs(text: &str) -> Vec<super::Run> {
        super::runs(text, &[])
    }

    fn texts(text: &str) -> Vec<String> {
        runs(text).into_iter().map(|run| run.text).collect()
    }

    #[test]
    fn a_line_is_a_run_with_its_break() {
        assert_eq!(texts("one two\nthree"), ["one two\n", "three"]);
        assert_eq!(runs("one two\nthree")[0].words, [0, 4]);
        assert_eq!(
            texts(""),
            [""],
            "an empty field still has a place for the caret"
        );
        assert_eq!(
            texts("one\n"),
            ["one\n", ""],
            "and so has the line after a break"
        );
    }

    /// A place a screen reader names is the one it was told of, each way.
    #[test]
    fn a_place_in_the_runs_is_one_in_the_text() {
        let text = "one two\nh\u{e9} said";
        let runs = super::runs(text, &[4]);
        let ids: Vec<NodeId> = (0..runs.len() as u64).map(NodeId).collect();
        let spoken = SpokenRuns::new(&ids, &runs);
        let offset = |run: usize, character_index| {
            spoken.offset(&TextPosition {
                node: NodeId(run as u64),
                character_index,
            })
        };
        for (at, _) in text.char_indices() {
            let (run, character) = place(&runs, at);
            assert_eq!(offset(run, character), Some((at, false)), "{at}");
        }
        assert_eq!(offset(0, 4), Some((4, true)), "the end of the wrapped row");
        assert_eq!(offset(1, 0), Some((4, false)), "the start of the next");
        assert_eq!(offset(1, 4), Some((8, false)), "past a break");
        assert_eq!(offset(2, 7), Some((text.len(), false)));
        assert_eq!(offset(2, 8), None);
        assert_eq!(offset(9, 0), None, "a run that has gone");
    }

    #[test]
    fn a_character_is_what_a_person_would_call_one() {
        let accents = runs("e\u{301}a👩‍💻");
        assert_eq!(accents[0].lengths, [3, 1, 11]);
        assert_eq!(place(&accents, 4), (0, 2), "before the emoji");
        let heap = format!("e{}", "\u{301}".repeat(200));
        let runs = runs(&heap);
        let lengths = runs.iter().flat_map(|run| &run.lengths);
        assert_eq!(lengths.map(|l| *l as usize).sum::<usize>(), heap.len());
    }

    #[test]
    fn a_long_line_carries_on_in_the_next_run() {
        let long = format!("{}end\nnext", "word ".repeat(100));
        let runs = runs(&long);
        assert!(runs.iter().all(|run| run.lengths.len() <= RUN));
        let carries: Vec<bool> = runs.iter().map(|run| run.carries_on).collect();
        assert_eq!(carries, [false, true, true, false]);
        assert_eq!(place(&runs, 200), (1, 0));
        assert_eq!(
            runs.iter().map(|run| run.text.as_str()).collect::<String>(),
            long
        );
    }

    /// A line that wraps is read a row at a time, as Up and Down go through it, and the caret at
    /// a row's end is on that row, not on the next.
    #[test]
    fn a_wrapped_line_is_a_line_for_each_row() {
        let runs = super::runs("one two three\nfour", &[4, 8]);
        let texts: Vec<&str> = runs.iter().map(|run| run.text.as_str()).collect();
        assert_eq!(texts, ["one ", "two ", "three\n", "four"]);
        assert!(runs.iter().all(|run| !run.carries_on));
        let caret = |caret, row_end| {
            let spoken = SpokenCaret {
                selected: caret..caret,
                caret,
                row_end,
                wraps: vec![4, 8],
            };
            caret_place(&runs, &spoken)
        };
        assert_eq!(caret(4, false), (1, 0), "Home on the second row");
        assert_eq!(caret(4, true), (0, 4), "End on the first");
        assert_eq!(caret(14, true), (3, 0), "a real line's start is its own");
    }

    #[test]
    fn the_caret_is_found_by_line() {
        let runs = runs("ab\ncd");
        assert_eq!(place(&runs, 0), (0, 0));
        assert_eq!(place(&runs, 2), (0, 2), "before the break");
        assert_eq!(place(&runs, 3), (1, 0), "after it");
        assert_eq!(place(&runs, 5), (1, 2), "at the end");
        assert_eq!(place(&runs, 99), (1, 2), "never past it");
    }
}
