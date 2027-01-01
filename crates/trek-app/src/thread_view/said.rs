//! What a message of the user's says, apart from what Trek added to it, and how a very long one
//! (a pasted log) is drawn: folded to its first lines, of which only those are laid out, and
//! opened as parts, each a row of its own, as a long answer is (`answer_parts`).

use super::*;
use std::cell::OnceCell;
use std::ops::Range;
use std::path::PathBuf;

/// A message at least this long (bytes) is read once and what was found kept, not looked for
/// again in all of it for every frame.
const KEPT_FROM: usize = 6_000;
/// What a folded message lays out, at most: more than the lines it shows (`CLAMPED_LINES`) hold
/// in the narrowest letters.
const FIRST_LINES: usize = CLAMPED_LINES as usize + 2;
const FIRST_BYTES: usize = 6_000;
/// An opened message this long, in bytes or lines, is drawn in parts...
const PARTS_FROM: usize = 16_000;
const PARTS_FROM_LINES: usize = 400;
/// ...of at most this much each.
const PART: usize = 3_000;
const PART_LINES: usize = 40;

/// What a message says, read from its text as sent.
pub(super) struct Said {
    /// Whose text this was read from: where it lies, its length, how often the transcript was
    /// rewritten, and the thread's folder.
    of: (usize, usize, u64, Option<PathBuf>),
    /// Muse's words, when it's Muse's message.
    pub muse: Option<String>,
    /// The thread it's from, by its name then, when an agent there wrote it.
    pub thread: Option<String>,
    /// Where the words of whoever wrote it lie in the text as sent (not for Muse's).
    start: usize,
    end: usize,
    pub quotes: Vec<trek_core::quotes::Quote>,
    pub consult: Option<orch::Consult>,
    pub restated: bool,
    /// Videos it names, on this computer.
    pub videos: Vec<PathBuf>,
    /// Known to be neither a study session's first message nor a question card's answer.
    pub plain: bool,
    cuts: OnceCell<Vec<usize>>,
}

impl Said {
    fn read(full: &str, of: (usize, usize, u64, Option<PathBuf>), elsewhere: bool) -> Said {
        // Muse's message is only its words, said to be Muse's: nothing in it is read as what the
        // composer adds to the user's.
        if let Some(said) = trek_core::bots::muse_control::said_by_muse(full) {
            return Said {
                of,
                start: 0,
                end: said.len(),
                quotes: vec![],
                muse: Some(said),
                thread: None,
                consult: None,
                restated: false,
                videos: vec![],
                plain: true,
                cuts: OnceCell::new(),
            };
        }
        // Nor is anything in what another thread's agent wrote.
        if let Some(peer) = trek_core::queue::said_by_peer(full) {
            return Said {
                of,
                start: full.len() - peer.words.len(),
                end: full.len(),
                quotes: vec![],
                muse: None,
                thread: Some(peer.thread.to_string()),
                consult: None,
                restated: false,
                videos: vec![],
                plain: true,
                cuts: OnceCell::new(),
            };
        }
        // A message sent with consultants shows as written, with who it consults under it.
        let (said, consult) = orch::split_consult(full);
        let (said, restated) = trek_core::restate::split_restate(said);
        // What the editor's AI side bar added to it (its context chips, Ask mode) stays off.
        let said = crate::ide::ai::context::split(said).said;
        let end = said.len();
        let (quotes, said) = crate::quotes::split(said);
        Said {
            quotes,
            start: end - said.len(),
            videos: match elsewhere {
                true => vec![],
                false => trek_core::media::mentioned_videos(said, of.3.as_deref()),
            },
            plain: full.len() >= KEPT_FROM
                && trek_core::study::intro(said).is_none()
                && trek_core::study::submission(said).is_none(),
            of,
            muse: None,
            thread: None,
            end,
            consult,
            restated,
            cuts: OnceCell::new(),
        }
    }

    /// The user wrote it.
    pub fn own(&self) -> bool {
        self.muse.is_none() && self.thread.is_none()
    }

    /// The words of the message whose text as sent is `full`.
    pub fn words<'a>(&'a self, full: &'a str) -> &'a str {
        match &self.muse {
            Some(said) => said,
            None => full.get(self.start..self.end).unwrap_or(full),
        }
    }

    /// Where the opened message is cut into parts: the offset each after the first starts at.
    pub fn cuts(&self, full: &str) -> &[usize] {
        self.cuts.get_or_init(|| match self.plain {
            true => message_parts(self.words(full)),
            false => vec![],
        })
    }
}

/// A message as copied: its words, files and all, without what Trek added.
pub(super) fn copied(full: &str) -> String {
    let said = Said::read(full, (0, 0, 0, None), true);
    if said.thread.is_some() {
        return said.words(full).to_string();
    }
    said.muse
        .unwrap_or_else(|| trek_core::quotes::readable(&full[..said.end]).into_owned())
}

impl ThreadView {
    /// What the message at `ix` (item `key`) says.
    pub(super) fn said(&self, ix: usize, key: &str, cx: &App) -> Rc<Said> {
        let ws = self.workspace.read(cx);
        let thread = self.current.as_deref().unwrap_or_default();
        let live = ws.live.get(thread);
        let full = match live.and_then(|l| l.items.get(ix)) {
            Some(Item::User { text, .. }) => text.as_str(),
            _ => "",
        };
        let elsewhere = crate::machines::is_remote(thread);
        let cwd = ws.cwd_in(&self.scope).filter(|_| !elsewhere);
        let of = (
            full.as_ptr() as usize,
            full.len(),
            live.map_or(0, |l| l.replaced),
            cwd,
        );
        if full.len() < KEPT_FROM {
            return Rc::new(Said::read(full, of, elsewhere));
        }
        if let Some(said) = self.said.borrow().get(key).filter(|s| s.of == of) {
            return said.clone();
        }
        let said = Rc::new(Said::read(full, of, elsewhere));
        self.said.borrow_mut().insert(key.to_string(), said.clone());
        said
    }

    /// How many rows the message at `ix` is drawn in once opened.
    pub(super) fn message_rows(&self, ix: usize, key: &str, cx: &App) -> usize {
        let live = self
            .current
            .as_ref()
            .and_then(|id| self.workspace.read(cx).live.get(id));
        match live.and_then(|l| l.items.get(ix)) {
            Some(Item::User { text, .. }) if text.len() >= KEPT_FROM => {
                self.said(ix, key, cx).cuts(text).len() + 1
            }
            _ => 1,
        }
    }

    /// Open or fold the message at `ix` (item `key`): its one row becomes its parts' and back.
    pub(super) fn open_message(
        &mut self,
        ix: usize,
        key: &str,
        open: bool,
        cx: &mut Context<Self>,
    ) {
        let was = self.rows(cx).rows_of(ix);
        match open {
            true => self.expanded.insert(key.to_string()),
            false => self.expanded.remove(key),
        };
        self.expanded_gen += 1;
        let rows = self.rows(cx);
        let now = rows.rows_of(ix);
        if was.len() == 1 && now.len() == 1 {
            self.scroller
                .update(cx, |s, cx| _ = s.remeasure_items(was, cx));
        } else {
            // The rows after it moved.
            self.flash = None;
            self.row_ids = self.ids_of_rows(cx);
            let height = self.row_line(cx) * PART_LINES as f32;
            self.scroller.update(cx, |s, cx| {
                _ = s.splice_with_height(was, now.len(), height, cx);
            });
        }
        cx.notify();
    }

    /// A click on the message's "Show all" or "Show less".
    pub(super) fn toggle_message(&mut self, ix: usize, key: &str, cx: &mut Context<Self>) {
        let open = !self.expanded.contains(key);
        self.open_message(ix, key, open, cx);
        // Pinned to the bottom, it would grow upward and take its first lines off the top, as an
        // opening row would (`toggle_row`).
        let top = self.rows(cx).rows_of(ix).start;
        self.scroller.update(cx, |s, cx| {
            if open && s.is_following_tail() {
                s.scroll_to_item(top, cx);
            }
        });
    }

    /// Where a search's `hit` in the message at `ix` (item `key`) lies once it's opened: its row,
    /// and the byte of that row's text.
    pub(super) fn found_at(
        &self,
        ix: usize,
        key: &str,
        hit: &trek_core::store::SearchHit,
        cx: &App,
    ) -> Option<(usize, usize)> {
        let live = self.workspace.read(cx).live.get(self.current.as_ref()?)?;
        let Item::User { text: full, .. } = live.items.get(ix)? else {
            return None;
        };
        let said = self.said(ix, key, cx);
        let words = said.words(full);
        let at = hit.find_in(words)?;
        let cuts = said.cuts(full);
        let part = cuts.partition_point(|c| *c <= at);
        let start = part.checked_sub(1).map_or(0, |p| cuts[p]);
        let row = self.rows(cx).rows_of(ix).start + part;
        Some((row, one_break_each(&words[start..at]).len()))
    }

    /// The match a search led to is `down` its row's text, now that's laid out: scroll to it, with
    /// a few lines left above.
    pub(super) fn show_found(&mut self, row: usize, down: Pixels, cx: &mut Context<Self>) {
        if self.found.take_if(|(r, _)| *r == row).is_none() {
            return;
        }
        let down = (down - self.row_line(cx) * 4.).max(px(0.));
        self.scroller
            .update(cx, |s, cx| _ = s.scroll_into_item(row, down, cx));
    }

    /// A message's line, near enough to place a row that hasn't been drawn.
    fn row_line(&self, cx: &App) -> Pixels {
        px(self
            .workspace
            .read(cx)
            .settings
            .appearance
            .transcript_font_size())
            * MESSAGE_LINE
    }
}

impl Rows {
    /// The rows of the message at `ix`: one, or one for each part of an opened long one.
    fn rows_of(&self, ix: usize) -> Range<usize> {
        let start = self.row_of(ix).unwrap_or(0);
        let parts = self.rows[start..]
            .iter()
            .take_while(|r| matches!(r, Row::User { ix: i, .. } if *i == ix))
            .count();
        start..start + parts
    }
}

/// The start of `text` that a folded message lays out.
pub(crate) fn first_part(text: &str) -> &str {
    let head = &text[..text.floor_char_boundary(FIRST_BYTES)];
    match head.match_indices('\n').nth(FIRST_LINES - 1) {
        Some((end, _)) => &head[..end],
        None => head,
    }
}

/// Where a message is cut into parts. A cut falls after a line's end; inside a line only where
/// one is longer than a part, then between words where it can.
fn message_parts(text: &str) -> Vec<usize> {
    let long =
        text.len() >= PARTS_FROM || text.match_indices('\n').nth(PARTS_FROM_LINES - 1).is_some();
    let mut cuts = vec![];
    let mut start = 0;
    while let Some(end) = Some(&text[start..]).filter(|_| long).and_then(end_of_part) {
        start += end;
        cuts.push(start);
    }
    cuts
}

/// Where the first part of `rest` ends, unless it's all of it.
fn end_of_part(rest: &str) -> Option<usize> {
    let mut most = rest.floor_char_boundary(PART);
    // Not between the two halves of a Windows line end.
    if rest[..most].ends_with('\r') && rest[most..].starts_with('\n') {
        most += 1;
    }
    let head = &rest[..most];
    let end = head
        .match_indices('\n')
        .nth(PART_LINES - 1)
        .map(|(i, _)| i + 1)
        .or_else(|| (most == rest.len()).then_some(most))
        .or_else(|| head.rfind('\n').map(|i| i + 1))
        .or_else(|| {
            head.char_indices()
                .rfind(|(_, c)| c.is_whitespace())
                .map(|(i, c)| i + c.len_utf8())
        })
        .unwrap_or(most);
    (end < rest.len()).then_some(end)
}

/// Part `n` of `words` cut at `cuts`, as drawn, and whether its last line goes on in the next.
pub(super) fn message_part(words: &str, cuts: &[usize], n: usize) -> (SharedString, bool) {
    // `words` can end before a cut: the files sent with a message aren't among them.
    let at = |n: usize| cuts.get(n).map_or(words.len(), |c| (*c).min(words.len()));
    let start = n.checked_sub(1).map_or(0, at);
    let end = at(n);
    let last = n >= cuts.len();
    let part = one_break_each(&words[start..end]);
    if last {
        return (part, false);
    }
    match part.strip_suffix('\n') {
        // The next row starts on a line of its own.
        Some(line) => (SharedString::from(line.to_string()), false),
        None => (part, true),
    }
}

/// Line ends as Windows writes them (a paste on a PC, a thread that runs on one) are one break
/// each: GPUI splits lines at `\n` alone, so a `\r` left in would be shaped as part of its line.
pub(super) fn one_break_each(text: &str) -> SharedString {
    match text.contains('\r') {
        true => text.replace("\r\n", "\n").replace('\r', "\n").into(),
        false => text.to_string().into(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn copied_messages_keep_old_and_new_quotes_and_omit_their_context() {
        let message = "<conversation-quote>\n> first\n</conversation-quote>\n\n<conversation-quote>\n>From: assistant\n>Before: earlier\n> second\n</conversation-quote>\n\nWhy?";
        assert_eq!(super::copied(message), "> first\n\n> second\n\nWhy?");
    }

    #[test]
    fn a_message_from_another_thread_is_its_words_under_that_threads_name() {
        let from = trek_core::queue::Sender {
            thread: "p".into(),
            name: "Parser".into(),
        };
        let sent = trek_core::queue::Queued::from_peer(from, "Rename @clip.mp4\nthen test").text;
        let said = super::Said::read(&sent, (0, 0, 0, None), false);
        assert!(!said.own() && said.videos.is_empty());
        assert_eq!(said.thread.as_deref(), Some("Parser"));
        assert_eq!(said.words(&sent), "Rename @clip.mp4\nthen test");
        assert_eq!(super::copied(&sent), said.words(&sent));
        assert!(super::Said::read("Rename it", (0, 0, 0, None), false).own());
    }

    // By name: with all of GPUI's, `#[test]` would be GPUI's own.
    use super::{
        FIRST_BYTES, FIRST_LINES, PART, PART_LINES, first_part, message_part, message_parts,
    };

    /// The parts, put together again as a selection over them is copied.
    fn together(text: &str) -> String {
        let cuts = message_parts(text);
        let mut out = String::new();
        for n in 0..=cuts.len() {
            let (part, goes_on) = message_part(text, &cuts, n);
            assert!(part.len() <= PART && part.matches('\n').count() <= PART_LINES);
            out.push_str(&part);
            if n < cuts.len() && !goes_on {
                out.push('\n');
            }
        }
        out
    }

    #[test]
    fn a_long_message_in_parts_is_the_message() {
        let log: String = (0..2_000)
            .map(|n| format!("line {n}: rows copied\n"))
            .collect();
        let short_lines = "a\n\nb\n".repeat(400);
        let one_word = "é0123456789".repeat(3_000);
        let one_line = "some words go on ".repeat(3_000);
        for text in [log, short_lines, one_word, one_line] {
            assert!(!message_parts(&text).is_empty());
            assert_eq!(together(&text), text);
        }
        let windows = "line one\r\nline two\r\n".repeat(2_000);
        assert_eq!(together(&windows), windows.replace("\r\n", "\n"));
    }

    #[test]
    fn a_message_that_isnt_very_long_is_one_part() {
        for text in ["", "Go on.", &"word ".repeat(3_000), &"a\n".repeat(399)] {
            assert_eq!(message_parts(text), [0; 0]);
        }
    }

    #[test]
    fn a_folded_message_lays_out_its_first_lines_only() {
        let log = "a line\n".repeat(100_000);
        assert_eq!(first_part(&log).lines().count(), FIRST_LINES);
        assert_eq!(first_part(&"é".repeat(100_000)).len(), FIRST_BYTES);
        assert_eq!(first_part("two\nlines"), "two\nlines");
    }
}
