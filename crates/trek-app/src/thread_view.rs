//! The transcript: user turns, streaming markdown answers, collapsible reasoning and tool rows,
//! plus the cards the agent puts to the user (approvals, questions, plans). The working bar above
//! the composer is its own view (`working_bar`).

use crate::activity::{Place, ToolKind, kind_icon, placement, summarize, tool_kind};
use crate::composer::look;
use crate::fluent;
use crate::palette;
use crate::scale::{radius, space, text, to_rems};
use crate::setup::FreeHelp;
use crate::ui::Tip as _;
use crate::workspace::{ForkAt, ItemRef, Scope, Workspace, WorkspaceEvent};
use crate::workspace::{LineageRow, TaskState, ThreadState};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::message_scroller::{MessageScroller, MessageScrollerState};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};
use trek_agents::Decision;
use trek_core::checkpoint::{Change, FileChange};
use trek_core::orchestrate as orch;
use trek_core::secrets::grants::Length;
use trek_core::store::{Item, ToolStatus};

mod moved;
mod permission_cards;
mod said;
mod selection;
use permission_cards::{AlwaysAllow, CardKeys, key_cap};
pub use permission_cards::{CardKey, CardReach, CardRead, CardShown, KEY_GUARD};
pub(crate) use said::first_part;
use trek_i18n::{Said, said, t};

/// How long a message a search result led to stays tinted (it holds, then fades).
const FLASH: std::time::Duration = std::time::Duration::from_millis(2200);

/// A transcript row. Rows point into the thread's items (`ix`, their position when the rows were
/// built); text is read when a row is drawn, so building rows for a long thread copies nothing.
/// Rows that open and close, and answers, carry their item's stable id (`key`): what's expanded
/// and each markdown document follow the item, not its position, which shifts when empty
/// thoughts are dropped at the end of a turn.
#[derive(Clone)]
enum Row {
    /// A message of the user's, or one part of a long one that's open (`said`).
    User {
        ix: usize,
        key: SharedString,
        open: bool,
        part: usize,
        last: bool,
    },
    /// End of a response: copy the whole answer, when it finished, how long it took.
    TurnEnd {
        ix: usize,
    },
    /// An answer, or one part of a long one (`answer_parts`): `part` from 0, `last` the one that
    /// grows while it streams.
    Assistant {
        ix: usize,
        key: SharedString,
        part: usize,
        last: bool,
    },
    /// `toggles`: the key a click opens and closes, its group's for a lone thought.
    Reasoning {
        ix: usize,
        key: SharedString,
        toggles: SharedString,
        open: bool,
    },
    Tool {
        ix: usize,
        key: SharedString,
        open: bool,
        activity: Option<Said>,
    },
    /// Consecutive tool calls folded into one summary line ("Ran 3 commands and edited 2 files").
    ToolGroup {
        ix: usize,
        key: SharedString,
        summary: SharedString,
        /// "1 failed" when a call in it did, so a closed group says so.
        trouble: Option<SharedString>,
        kind: ToolKind,
        running: bool,
        open: bool,
        tools: Vec<Row>,
    },
    /// A sub-agent: one Trek runs as a thread of its own (`delegate_task`), or the agent's own
    /// (Claude's Task, Codex's agents). `open`: its answer shows in full.
    SubAgent {
        ix: usize,
        key: SharedString,
        open: bool,
    },
    /// Trek woke the agent with what its sub-agents came back with (a message the user didn't write).
    Wake {
        ix: usize,
        key: SharedString,
        open: bool,
    },
    Notice {
        ix: usize,
    },
    Error {
        ix: usize,
    },
    /// The agent stopped at a usage limit.
    Limit {
        ix: usize,
    },
    /// The thread moved to another agent, which picks up from a recap.
    Handoff {
        ix: usize,
    },
    /// A link to another thread: one this thread's agent started or handed its work to, or the
    /// one that started this thread or that it continues (`trek_core::lineage`).
    Lineage {
        ix: usize,
    },
    /// A pull request or release the thread's agent pushed out (`pr_card`).
    Pr {
        ix: usize,
    },
    /// What a turn made in Paper: its frames, pictured (`paper_card`).
    Paper {
        ix: usize,
    },
}

impl Row {
    /// The transcript item the row shows (a group's first member).
    fn item(&self) -> usize {
        match self {
            Row::User { ix, .. }
            | Row::TurnEnd { ix }
            | Row::Assistant { ix, .. }
            | Row::Reasoning { ix, .. }
            | Row::Tool { ix, .. }
            | Row::ToolGroup { ix, .. }
            | Row::SubAgent { ix, .. }
            | Row::Wake { ix, .. }
            | Row::Notice { ix }
            | Row::Error { ix }
            | Row::Limit { ix }
            | Row::Handoff { ix }
            | Row::Lineage { ix }
            | Row::Pr { ix }
            | Row::Paper { ix } => *ix,
        }
    }

    /// Which part of its item it is, for one drawn as several rows.
    fn part(&self) -> usize {
        match self {
            Row::User { part, .. } | Row::Assistant { part, .. } => *part,
            _ => 0,
        }
    }
}

/// The transcript as rows, and which row shows each item (items without a row of their own,
/// like a live thought, map to the row after them; a long answer to its first part).
struct Rows {
    rows: Vec<Row>,
    item_row: Vec<usize>,
    /// Answers drawn in more than one part: (item, parts).
    split: Vec<(usize, usize)>,
}

/// An answer at least this long (bytes) is drawn in parts, each a row of its own...
const SPLIT_FROM: usize = 6_000;
/// ...of at least this much each. A row is laid out whole whenever it's drawn, and the list only
/// draws the rows on screen: one row holding a long answer costs a frame in proportion to the
/// whole answer (a 40 KB one took over 100 ms a frame on Windows), parts only those in view.
/// While it streams only the last part grows and is measured again.
const PART_MIN: usize = 2_000;

/// Where a long answer is cut into parts: the offset each part after the first starts at. Cuts
/// fall only where a new block begins at the left margin after a blank line, outside fenced
/// code, so every part is whole markdown, drawn as it would be in one document. A cut depends
/// only on the text before it and the first character after, so cuts made while an answer
/// streams stay where they are as it grows (but for the one case below). Answers shorter than
/// `SPLIT_FROM` aren't cut, nor are those with a link reference definition (`[1]: https://…`):
/// a document resolves `[text][1]` only against the definitions it holds itself, and the
/// definitions come last. One that arrives late takes the cuts made so far back.
pub fn answer_parts(text: &str) -> Vec<usize> {
    let mut cuts = vec![];
    if text.len() < SPLIT_FROM {
        return cuts;
    }
    let (mut start, mut at) = (0, 0);
    let mut open: Option<Raw> = None;
    let mut after_blank = false;
    for line in text.split_inclusive('\n') {
        let here = at;
        at += line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some(Raw::Html(end)) = open {
            if body.to_ascii_lowercase().contains(end) {
                // The block ends with this line.
                open = None;
            }
            after_blank = false;
            continue;
        }
        let first = body.as_bytes().first().copied();
        let indent = body.len() - body.trim_start_matches(' ').len();
        let rest = &body[indent..];
        if open.is_none() {
            if after_blank
                && here - start >= PART_MIN
                && first.is_some_and(|b| !b.is_ascii_whitespace())
            {
                cuts.push(here);
                start = here;
            }
            if indent <= 3 && is_definition(rest) {
                return vec![];
            }
        }
        // A fence opens with three or more backticks or tildes (two dollar signs for math),
        // indented at most three spaces, and closes with at least as many of the same and nothing
        // else on the line. An opening one of backticks or dollar signs has none in what follows.
        let marks = rest.as_bytes();
        let run = |c: u8| marks.iter().take_while(|b| **b == c).count();
        let found = [(b'`', 3), (b'~', 3), (b'$', 2)]
            .into_iter()
            .map(|(c, least)| (c, run(c), least))
            .find(|(_, n, least)| n >= least)
            .filter(|_| indent <= 3)
            .map(|(c, n, _)| (c, n));
        open = match (open, found) {
            (None, Some((c, n)))
                if matches!(c, b'`' | b'$') && rest[n..].as_bytes().contains(&c) =>
            {
                None
            }
            (None, Some((c, n))) => Some(Raw::Fence(c, n)),
            (Some(Raw::Fence(c, n)), Some((d, m)))
                if c == d && m >= n && rest[m..].trim().is_empty() =>
            {
                None
            }
            (open, _) => open,
        };
        if open.is_none() && indent <= 3 {
            open = html_block_end(rest).map(Raw::Html);
        }
        after_blank = open.is_none() && body.trim().is_empty();
    }
    cuts
}

/// What a cut mustn't fall inside, besides a paragraph: fenced code, and raw HTML that goes on
/// past blank lines (up to a line holding the end).
#[derive(Clone, Copy)]
enum Raw {
    Fence(u8, usize),
    Html(&'static str),
}

/// Whether row `ix` is tinted when a search result scrolled to row `at`: that row, and the other
/// parts when it's one of a long answer's.
fn flashes(rows: &[Row], at: usize, ix: usize) -> bool {
    at == ix
        || matches!(
            (rows.get(at), rows.get(ix)),
            (Some(Row::Assistant { ix: a, .. }), Some(Row::Assistant { ix: b, .. }))
                | (Some(Row::User { ix: a, .. }), Some(Row::User { ix: b, .. })) if a == b
        )
}

/// A link reference definition: `[label]: destination`, not a footnote's.
fn is_definition(line: &str) -> bool {
    let Some(inner) = line.strip_prefix('[').filter(|r| !r.starts_with('^')) else {
        return false;
    };
    let Some(close) = inner.find("]:") else {
        return false;
    };
    let label = &inner[..close];
    !label.trim().is_empty() && !label.contains(['[', ']']) && !inner[close + 2..].trim().is_empty()
}

/// The text that ends the raw HTML block `line` opens (a comment, `<pre>`, `<script>`, `<style>`,
/// `<textarea>`, a processing instruction or CDATA: the kinds that blank lines don't end), unless
/// the line ends it itself.
fn html_block_end(line: &str) -> Option<&'static str> {
    if !line.starts_with('<') {
        return None;
    }
    let lower = line.to_ascii_lowercase();
    let (end, from) = if lower.starts_with("<!--") {
        ("-->", 4)
    } else if lower.starts_with("<?") {
        ("?>", 2)
    } else if lower.starts_with("<![cdata[") {
        ("]]>", 9)
    } else {
        let tag = [
            ("pre", "</pre>"),
            ("script", "</script>"),
            ("style", "</style>"),
            ("textarea", "</textarea>"),
        ]
        .into_iter()
        .find(|(name, _)| {
            lower
                .strip_prefix('<')
                .and_then(|r| r.strip_prefix(name))
                .is_some_and(|r| r.is_empty() || r.starts_with([' ', '\t', '>']))
        })?;
        (tag.1, 1 + tag.0.len())
    };
    (!lower[from..].contains(end)).then_some(end)
}

/// `rows` (one per message) with each long answer drawn as its parts, one row each, and
/// `item_row` (rows by item, as built) following them: an item maps to its first part. An open
/// message of the user's is drawn in as many as `message_rows` says, by its item and key.
fn split_long_messages(
    rows: Vec<Row>,
    item_row: Vec<usize>,
    items: &[Item],
    message_rows: impl Fn(usize, &str) -> usize,
) -> Rows {
    let mut out = Vec::with_capacity(rows.len());
    // Where each row as built went: rows after a split answer move down by its extra parts.
    let mut moved = Vec::with_capacity(rows.len() + 1);
    let mut split = vec![];
    for row in rows {
        moved.push(out.len());
        match (&row, items.get(row.item())) {
            (Row::Assistant { ix, key, .. }, Some(Item::Assistant { text }))
                if text.len() >= SPLIT_FROM =>
            {
                let parts = answer_parts(text).len() + 1;
                if parts > 1 {
                    split.push((*ix, parts));
                }
                out.extend((0..parts).map(|part| Row::Assistant {
                    ix: *ix,
                    key: key.clone(),
                    part,
                    last: part + 1 == parts,
                }));
            }
            (
                Row::User {
                    ix,
                    key,
                    open: true,
                    ..
                },
                _,
            ) => {
                let parts = message_rows(*ix, key);
                out.extend((0..parts).map(|part| Row::User {
                    ix: *ix,
                    key: key.clone(),
                    open: true,
                    part,
                    last: part + 1 == parts,
                }));
            }
            _ => out.push(row),
        }
    }
    moved.push(out.len());
    let item_row = item_row
        .into_iter()
        .map(|r| moved.get(r).copied().unwrap_or(out.len()))
        .collect();
    Rows {
        rows: out,
        item_row,
        split,
    }
}

/// Part `n` of `text` cut at `cuts`, or `None` past the last.
pub fn part_of<'a>(text: &'a str, cuts: &[usize], n: usize) -> Option<&'a str> {
    let start = if n == 0 { 0 } else { *cuts.get(n - 1)? };
    let end = cuts.get(n).copied().unwrap_or(text.len());
    text.get(start..end)
}

/// A message's line height, in its font's sizes.
const MESSAGE_LINE: f32 = 1.5;

/// The lines of a long message of the user's on show until "Show all".
const CLAMPED_LINES: f32 = 10.;

/// The key of part `n` of item `key`'s document: the item's own for the first, so an answer that
/// grows long enough to be cut keeps the document it had.
fn part_key(key: &str, n: usize) -> String {
    if n == 0 {
        key.to_string()
    } else {
        format!("{key}/{n}")
    }
}

impl Rows {
    fn row_of(&self, item: usize) -> Option<usize> {
        row_of(&self.item_row, self.rows.len(), item)
    }
}

fn row_of(item_row: &[usize], rows: usize, item: usize) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    Some(item_row.get(item).copied().unwrap_or(last).min(last))
}

/// What a row shows, by item position.
#[derive(Debug, PartialEq)]
enum Slot {
    /// A message, notice or turn end: a row of its own.
    Item(usize),
    /// Consecutive tool calls and finished thoughts, folded into one row.
    Group(Vec<usize>),
}

/// How a transcript lays out as rows, and which row shows each item. A live thought (the
/// working bar shows it) and an empty one have no row: they map to the row after them, the
/// group they sit in, or past the end when nothing follows.
fn layout(items: &[Item], live_reasoning: Option<usize>) -> (Vec<Slot>, Vec<usize>) {
    let mut slots = Vec::new();
    let mut item_row = vec![0; items.len()];
    let mut group: Vec<usize> = Vec::new();
    let flush = |group: &mut Vec<usize>, slots: &mut Vec<Slot>, item_row: &mut [usize]| {
        if group.is_empty() {
            return;
        }
        for &ix in group.iter() {
            item_row[ix] = slots.len();
        }
        slots.push(Slot::Group(std::mem::take(group)));
    };
    // Rows without a row of their own map to the row that comes next (resolved as it comes).
    let mut hidden: Vec<usize> = Vec::new();
    let resolve = |hidden: &mut Vec<usize>, item_row: &mut [usize], row: usize| {
        for h in hidden.drain(..) {
            item_row[h] = row;
        }
    };
    for (ix, item) in items.iter().enumerate() {
        match item {
            // What `watch_video` saw shows under its row, so it has one of its own.
            Item::Tool { title, status, .. } => {
                match if trek_core::media::is_watch_call(title) && *status == ToolStatus::Done {
                    Place::Own
                } else {
                    placement(item)
                } {
                    Place::Group => {
                        // The group's row is the next one pushed.
                        resolve(&mut hidden, &mut item_row, slots.len());
                        group.push(ix);
                    }
                    Place::Hidden => hidden.push(ix),
                    Place::Own => {
                        flush(&mut group, &mut slots, &mut item_row);
                        resolve(&mut hidden, &mut item_row, slots.len());
                        item_row[ix] = slots.len();
                        slots.push(Slot::Item(ix));
                    }
                }
            }
            Item::Reasoning { text } => {
                item_row[ix] = slots.len();
                if live_reasoning != Some(ix) && !text.trim().is_empty() {
                    group.push(ix);
                }
            }
            _ => {
                flush(&mut group, &mut slots, &mut item_row);
                resolve(&mut hidden, &mut item_row, slots.len());
                item_row[ix] = slots.len();
                slots.push(Slot::Item(ix));
            }
        }
    }
    flush(&mut group, &mut slots, &mut item_row);
    resolve(&mut hidden, &mut item_row, slots.len());
    (slots, item_row)
}

/// What a board of designs draws with its thread, by the id of a message or of a turn's end.
#[derive(Clone)]
pub struct Around {
    /// Over what was asked (when, too): the frame it's for.
    pub over: Rc<dyn Fn(&str, Option<i64>, &App) -> Option<AnyElement>>,
    /// Under what was answered: what came of it.
    pub end: Rc<dyn Fn(&str, &App) -> Option<AnyElement>>,
}

pub struct ThreadView {
    /// The board's own parts (`Scope::Design`).
    pub around: Option<Around>,
    composer: Entity<crate::composer::Composer>,
    selection: selection::Selection,
    workspace: Entity<Workspace>,
    /// A study session's trail, and what it was read from: (thread, items, the last item's
    /// length), so it's read again only when the thread changes.
    study_trail: Option<(
        (String, usize, usize),
        Option<trek_core::study::plan::Trail>,
    )>,
    /// The thread this view last saw a turn running in, so a screen reader hears when it ends
    /// (`turn_announcer`), and doesn't hear "finished" for a thread only opened.
    heard_turn: Option<String>,
    /// The main window's transcript follows its route; a thread window's shows one thread.
    scope: Scope,
    scroller: Entity<MessageScrollerState>,
    current: Option<String>,
    revision: u64,
    /// The rows the scroller was last told of (`moved::row_id`): what has come or gone since,
    /// wherever it did, is put to it as that, so what's on screen stays where it is.
    row_ids: Vec<u64>,
    /// The thread's transcript was let go while it was out of sight (`idle_transcripts`) and is
    /// being read again: what it was left with here waits for it.
    coming_back: bool,
    /// `LiveThread::replaced` as last seen: when it moves (a thread on another machine was
    /// rewritten there), what's kept by item id is let go of.
    replaced: u64,
    /// Markdown documents by item id. Built when a row is first drawn, so opening a long thread
    /// doesn't parse all of it; kept by what they weigh (`MD_BUDGET`).
    md: Documents,
    /// How many times the transcript has been drawn (`Markdown::drawn`).
    draws: u64,
    /// The thread's agent was at work when this last looked.
    working: bool,
    /// `picture_size::news` as of the last frame.
    picture_news: usize,
    /// Items (by id) opened by the user: long messages, thoughts, tool groups, tool output.
    expanded: HashSet<String>,
    /// What a thread off screen kept: documents, expansion, scroll. Cycling back to it restores
    /// this instead of parsing and measuring again. `stash_order` is oldest first, capped.
    stashed: HashMap<String, Stashed>,
    stash_order: std::collections::VecDeque<String>,
    /// Masked fields for the question card's secret questions, in order, each with what it
    /// listens to, and the request they were last shown for (a new card starts them empty).
    secrets: (Option<String>, Vec<(Entity<InputState>, Subscription)>),
    /// Rendered plan for the plan card on screen (request id, markdown, redraw when it's parsed).
    plan_md: Option<(String, Entity<TextViewState>, Subscription)>,
    /// The rule being written on the approval card (its "Always allow…").
    always_allow: Option<AlwaysAllow>,
    /// Rows built for (thread, transcript revision, expansion state, where the transcript stops);
    /// rebuilt only when one changes.
    rows_cache:
        std::cell::RefCell<Option<((Option<String>, u64, u64, Option<usize>), std::rc::Rc<Rows>)>>,
    /// Where the transcript stops for now: the live group of tool calls (and anything after it)
    /// shows in the working bar instead (`activity::transcript_end`).
    end: Option<usize>,
    /// The live group last opened from the working bar (`Workspace::open_live_group`), once its
    /// row here is open.
    opened: Option<crate::activity::Opened>,
    /// The sub-agent row last asked to be shown (`Workspace::reveal_sub_agent`), and when.
    sub_revealed: Option<(String, u64)>,
    /// Where the transcript's last row ends on screen, as last laid out (`None` when it's out of
    /// view): the working bar sits just under it when the transcript doesn't reach the bar.
    pub tail: std::rc::Rc<std::cell::Cell<Option<Pixels>>>,
    /// The same while a card waits on the user under the transcript (`tail` is `None` then), a
    /// gap below it: the card is drawn up there (`working_bar::lifted`).
    card_tail: std::rc::Rc<std::cell::Cell<Option<Pixels>>>,
    /// The view's height, as last laid out (zero before the first): the footer cards size against
    /// it, not the window's — chrome and the composer take their share first. The whole view, not
    /// the transcript: a taller card shrinks the transcript, so that measure would chase itself.
    room: std::rc::Rc<std::cell::Cell<Pixels>>,
    expanded_gen: u64,
    /// What the thread's long messages say, by item id (`said`).
    said: std::cell::RefCell<HashMap<String, Rc<said::Said>>>,
    /// The last `Workspace::reveal` request handled.
    revealed: u64,
    /// The row a reveal scrolled to, tinted for a moment: (row, request).
    flash: Option<(usize, u64)>,
    /// Where in a long message the match a search led to is, until that's drawn and scrolled to:
    /// (row, byte of its text).
    found: Option<(usize, usize)>,
    /// Clears `flash` once its fade is over (a row scrolled back into view would replay it).
    _flash_timer: Option<Task<()>>,
    /// (transcript, UI) font sizes the rows were measured at; a change remeasures every row.
    fonts: (f32, f32),
    /// The window is frontmost. The search-result tint fades only then.
    active: bool,
    /// What the last render showed, to skip workspace changes that don't touch the transcript.
    shown: Option<Shown>,
    /// The confirmation open over a message or a turn's footer (rewind, undo, retry).
    confirm: Option<Confirm>,
    /// How often the rows drawn last want the transcript drawn again, the briskest of them: a
    /// time that counts, a sub-agent's steps. None of those in sight, it's drawn only when it
    /// changes (what merely moves, a dot or a shimmer, paints itself: `Window::paint_live`).
    redraw: Rc<Cell<Option<Duration>>>,
    /// The pull request cards drawn last that GitHub may still have news for (their rows).
    open_prs: Rc<RefCell<Vec<String>>>,
    /// Drawn since the ticker last asked for it: out of sight, the ticker stops.
    drawn: bool,
    /// The ticker `redraw` keeps, and how often it ticks.
    _ticker: Option<(Duration, Task<()>)>,
    /// Lines each opened sub-agent's live activity showed when last measured, by its row's key:
    /// its row is measured again when that changes.
    activity_lines: HashMap<String, usize>,
    /// The field under a sub-agent's row for a message to it (one of the agent's own, whose agent
    /// takes one mid-run): its row's transcript index and item id.
    sub_message: Option<(usize, String, Entity<InputState>, Subscription)>,
    /// Repaints on scroll activity of the scroller on screen; replaced when another one is.
    _scroller_sub: Subscription,
    /// The approval card the keyboard answers, as last drawn (`answer_card`).
    card_keys: Option<CardKeys>,
    /// The approval card last drawn here and when it first was: keys answer it only once it's
    /// been on screen a moment (`KEY_GUARD`).
    card_seen: Option<(String, std::time::Instant)>,
    /// How much of its text has been in view.
    card_read: Option<CardRead>,
    /// What a server asks, as last drawn: its fields, filled in so far.
    server_card: Option<Entity<crate::server_card::ServerCard>>,
    /// On the approval card's buttons: Tab from the composer lands there (`card_reach`), and it
    /// says whether the card is in the frame on screen.
    card_focus: FocusHandle,
    /// Whether an approval card is up here, for the composer's Tab.
    card_up: std::rc::Rc<std::cell::Cell<bool>>,
    _subscriptions: Vec<Subscription>,
}

/// What a confirmation asks to do.
#[derive(Debug, Clone, PartialEq)]
enum Ask {
    /// Rewind to just before a message.
    Rewind,
    /// Undo a turn.
    Undo,
    /// Retry a turn, with another model when given.
    Retry(Option<String>),
}

struct Confirm {
    ask: Ask,
    /// The item it hangs from: the message (rewind), or the turn's footer.
    anchor: String,
    /// The message whose checkpoint the files go back to (a turn's first).
    message: String,
    files: Files,
    /// Also put the files back.
    restore: bool,
    /// On another machine: whether its agent carries on from a recap, as the machine says once
    /// asked (`None`: a thread of this computer, worked out here).
    recap: Option<bool>,
    _check: Option<Task<()>>,
}

/// What restoring the files would do.
enum Files {
    Checking,
    Changes(Vec<FileChange>),
    /// There's nothing to restore them from, and why.
    Unavailable(Said),
    Failed(String),
}

/// Files a confirmation lists before "and N more".
const FILES_SHOWN: usize = 8;

/// A transcript's parsed markdown documents, by item (and part): `MD_BUDGET`.
type Documents = crate::budget::ByteLru<String, Markdown>;

/// What a parsed document is reckoned to weigh for each byte of its source. A document is an
/// entity holding its text parsed into blocks, each block's text again as it's drawn, and for
/// code a style for every highlighted token: measured, about 150 bytes a byte of source for
/// answers that are half code (`docs/PERFORMANCE.md`, "Memory over a session"), less for prose.
const MD_WEIGHT_PER_BYTE: usize = 150;
/// ...and what one weighs before its first byte: the entity, its list and its styles.
const MD_WEIGHT_BASE: usize = 8 << 10;

/// What `text`'s document is reckoned to weigh.
fn md_weight(text: &str) -> usize {
    MD_WEIGHT_BASE + text.len() * MD_WEIGHT_PER_BYTE
}

/// Parsed documents the thread on screen keeps, by what they're reckoned to weigh: 48 MiB, about
/// 320 KB of answers. That's the last seventy long answers' parts with their code, or several
/// hundred short ones: some thirty screens back in a thread of long answers, further in most.
/// Scrolled further than that, a document is dropped and parsed again when its row next comes
/// into view, as it was when first scrolled to. It was a count, 400 whatever they held: 240 MB
/// for a thread of long answers read through, and as much for each of up to twelve parked.
const MD_BUDGET: usize = 48 << 20;
/// One document's most to be kept past its time on screen: 4 MiB, 27 KB of source. A part of an
/// answer is 2 to 6 KB and tool output is clipped at 8; only a very long thought or sub-agent's
/// answer passes it. It's drawn like any other, and parsed again if scrolled back to.
const MD_CAP: usize = 4 << 20;
/// Documents kept with the threads off screen, all of them together. A thread is parked with
/// what it was showing (`park`), a few documents, so it's back at once; past this, the threads
/// left longest ago give theirs up and parse what they show when they're next opened.
const PARKED_BUDGET: usize = 24 << 20;
/// A document drawn in the latest draw or the one before is on screen: it stays whatever it
/// weighs, and goes with its thread when that's parked.
const MD_ON_SCREEN: u64 = 2;

/// The most threads whose view state is parked at once.
const STASH_KEPT: usize = 12;

/// What a thread's view is parked with while another is on screen.
struct Stashed {
    md: Documents,
    /// Its text as it was shaped for the screen, kept with those documents so it's drawn
    /// again without being shaped again. `None` once they've been given up.
    layouts: Option<LayoutHold>,
    expanded: HashSet<String>,
    expanded_gen: u64,
    row_ids: Vec<u64>,
    replaced: u64,
    revision: u64,
    end: Option<usize>,
    scroller: Entity<MessageScrollerState>,
    rows_cache: Option<((Option<String>, u64, u64, Option<usize>), std::rc::Rc<Rows>)>,
    activity_lines: HashMap<String, usize>,
}

/// Text shaped for what was on screen, kept until this goes (the kit lets go of shaped text
/// that isn't drawn: `hold_layouts`).
struct LayoutHold(u64);

impl LayoutHold {
    /// What was drawn in the latest frames.
    fn take() -> Self {
        Self(gpui_kit::base::text::hold_layouts())
    }
}

impl Drop for LayoutHold {
    fn drop(&mut self) {
        gpui_kit::base::text::release_layouts(self.0);
    }
}

struct Markdown {
    state: Entity<TextViewState>,
    /// The item it shows (by id), and which part of it: a long answer is drawn in parts
    /// (`answer_parts`), everything else whole (part 0).
    item: String,
    part: usize,
    /// The text the document holds. Text that extends it is appended (parsed incrementally, as
    /// it streams); anything else replaces it.
    text: String,
    /// Where the item was last seen, to find it again without a search.
    ix: usize,
    /// The draw (`ThreadView::draws`) its row was last part of: the documents drawn longest
    /// ago go first when there are too many (`MD_KEPT`).
    drawn: u64,
    /// Parsing finishes in the background and streamed text fades in; this view is cached, so it
    /// re-renders when the document says so.
    _changed: Subscription,
}

/// The workspace state the transcript is drawn from.
#[derive(Clone, PartialEq)]
struct Shown {
    thread: Option<String>,
    /// The main window is on a new thread (its backdrop may show behind an empty transcript).
    draft: bool,
    revision: u64,
    agent: Option<trek_core::AgentId>,
    loading: bool,
    /// The question card's picks, which change without a new transcript revision.
    picks: HashMap<(String, usize), Vec<String>>,
    /// Where the transcript stops (`ThreadView::end`), which moves without a new revision too.
    end: Option<usize>,
    appearance: trek_core::settings::Appearance,
    /// Where its sub-agents stand: they move on without a new transcript revision.
    tasks: Vec<(String, TaskState)>,
    /// Its project's colour (path chips' folders), which can change in another window.
    folder: Option<Hsla>,
}

/// One side of a handoff divider: the model with its agent's name ("Claude Opus 5.5", "Codex
/// Sol"), as a model's name alone can be ambiguous; the agent's alone without one.
pub fn handoff_name(agent: &trek_core::AgentId, model: Option<&str>) -> String {
    let agent_name = match agent {
        trek_core::AgentId::ClaudeCode => "Claude".to_string(),
        other => other.display_name(),
    };
    let Some(model) = model.filter(|m| !m.trim().is_empty()) else {
        return agent_name;
    };
    let lower = model.to_lowercase();
    // "Mock Swift" from the Mock agent, "GPT-5.6-Sol" from Codex: the model says whose it is.
    let named = agent_name
        .split_whitespace()
        .any(|w| w.len() > 2 && lower.contains(&w.to_lowercase()))
        || (*agent == trek_core::AgentId::Codex && lower.starts_with("gpt"));
    if named {
        model.to_string()
    } else {
        format!("{agent_name} {model}")
    }
}

/// What a usage-limit row says after "Usage limit reached": "5-hour limit resets 3:27 PM".
pub fn limit_when(
    scope: &trek_core::limit::LimitScope,
    resets_at: Option<i64>,
    now: i64,
) -> String {
    let limit = scope.said().shown().into_owned();
    let at = |r| crate::time::reset_clock(r, now).shown().into_owned();
    match resets_at {
        Some(r) if r > now => t!("limit-row-resets", limit = limit, at = at(r)),
        Some(r) => t!("limit-row-reset", limit = limit, at = at(r)),
        None => limit,
    }
}

impl ThreadView {
    /// Where study session `thread` is on its plan (`trek_core::study::plan::trail`), read again
    /// only when its items change.
    fn study_trail(&mut self, thread: &str, cx: &App) -> Option<trek_core::study::plan::Trail> {
        let ws = self.workspace.read(cx);
        let items = &ws.live.get(thread)?.items;
        let last = items.last().map_or(0, |i| match i {
            Item::Assistant { text } => text.len(),
            _ => 0,
        });
        let key = (thread.to_string(), items.len(), last);
        if let Some((k, t)) = &self.study_trail
            && *k == key
        {
            return t.clone();
        }
        let answers: Vec<&str> = items
            .iter()
            .filter_map(|i| match i {
                Item::Assistant { text } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        let trail = trek_core::study::plan::trail(&answers);
        self.study_trail = Some((key, trail.clone()));
        trail
    }

    /// What a screen reader announces as a turn starts, waits on the user and ends ("Claude Code
    /// is working", "Claude Code needs you. Waiting: run cargo test?", "Claude Code finished"): a
    /// live region with nothing on screen, its words changing as the turn does. Only a turn seen
    /// running in this thread is announced as finished.
    fn turn_announcer(&mut self, at: &RowContext, cx: &App) -> impl IntoElement {
        let name = at.agent.display_name();
        let ws = self.workspace.read(cx);
        // The request whose card is up (`live_footer_card`): its own, or else a sub-agent's.
        let asker = match ws.pending_request(&at.thread) {
            Some(_) => Some(at.thread.clone()),
            None => ws.sub_agent_asking(&at.thread),
        };
        let waits = asker.and_then(|id| {
            let why = crate::workspace::attention::Why::of_request(ws.pending_request(&id)?);
            let more = ws.live.get(&id)?.permissions.len() - 1;
            let name = ws.thread(&id)?.agent.display_name();
            Some(needs_you(&name, &why.shown(), more))
        });
        let words = if waits.is_some() {
            waits
        } else if at.busy {
            self.heard_turn = Some(at.thread.clone());
            Some(t!("turn-working", name = name))
        } else if self.heard_turn.as_deref() == Some(at.thread.as_str()) {
            Some(t!("turn-finished", name = name))
        } else {
            None
        };
        div()
            .id("turn-announcer")
            .absolute()
            .size_0()
            .overflow_hidden()
            .role(Role::Status)
            .aria_live(gpui_kit::accesskit::Live::Polite)
            .when_some(words, |el, words| el.aria_value(words))
    }

    /// What the board draws in its thread isn't what it was, nor maybe as tall.
    pub fn around_changed(&mut self, cx: &mut Context<Self>) {
        self.scroller.update(cx, |s, cx| s.remeasure(cx));
        cx.notify();
    }

    pub fn new(
        composer: Entity<crate::composer::Composer>,
        workspace: Entity<Workspace>,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let scroller = cx.new(|cx| MessageScrollerState::new(0, cx));
        let view = cx.entity_id();
        let subscriptions = vec![
            // Closed (its window was): what it showed isn't in sight there any more.
            cx.on_release(move |this: &mut Self, cx| {
                this.workspace.update(cx, |ws, _| ws.pr_checks.closed(view));
            }),
            cx.observe(&workspace, |this, _, cx| this.sync(false, cx)),
            cx.subscribe(
                &workspace,
                |this, _, event: &WorkspaceEvent, cx| match event {
                    WorkspaceEvent::Transcript { id, appended }
                        if this.current.as_ref() == Some(id) =>
                    {
                        this.sync(*appended, cx)
                    }
                    WorkspaceEvent::TurnChanges { id, end }
                        if this.current.as_ref() == Some(id) =>
                    {
                        this.changes_in(end, cx)
                    }
                    WorkspaceEvent::CardChanged { id, item }
                        if this.current.as_ref() == Some(id) =>
                    {
                        this.card_changed_in(item, cx)
                    }
                    WorkspaceEvent::PromptSent(scope) if *scope == this.scope => {
                        this.scroller.update(cx, |s, cx| s.scroll_to_end(cx))
                    }
                    _ => {}
                },
            ),
            // A visualization in an answer settled to a new height: measure the rows again.
            cx.observe_global::<crate::visualization::Relayout>(|this, cx| {
                this.scroller.update(cx, |s, cx| s.remeasure(cx))
            }),
            // An answer started or stopped being read aloud: its button changes.
            cx.observe_global::<crate::speech::Speech>(|_, cx| cx.notify()),
            cx.observe_window_activation(window, |this, window, cx| {
                this.active = window.is_window_active() || crate::mascot::force_active();
                if window.is_window_active() {
                    crate::picture_size::look_again();
                    if let Some(thread) = this.current.clone() {
                        this.workspace
                            .update(cx, |ws, cx| ws.pr_came_back(&thread, cx));
                    }
                }
                if this.flash.is_some() || window.is_window_active() {
                    cx.notify();
                }
            }),
        ];
        let scroller_sub = cx.observe(&scroller, |_, _, cx| cx.notify());
        let mut this = Self {
            around: None,
            composer,
            selection: Default::default(),
            workspace,
            scope,
            scroller,
            current: None,
            revision: 0,
            row_ids: vec![],
            coming_back: false,
            replaced: 0,
            md: Documents::new(MD_BUDGET, MD_CAP),
            draws: 0,
            working: false,
            picture_news: crate::picture_size::news(),
            expanded: HashSet::new(),
            stashed: HashMap::new(),
            stash_order: Default::default(),
            secrets: (None, vec![]),
            plan_md: None,
            always_allow: None,
            rows_cache: Default::default(),
            end: None,
            opened: None,
            sub_revealed: None,
            tail: Default::default(),
            card_tail: Default::default(),
            room: Default::default(),
            expanded_gen: 0,
            said: Default::default(),
            revealed: 0,
            flash: None,
            found: None,
            heard_turn: None,
            study_trail: None,
            _flash_timer: None,
            fonts: (0., 0.),
            active: window.is_window_active() || crate::mascot::force_active(),
            shown: None,
            confirm: None,
            redraw: Default::default(),
            open_prs: Default::default(),
            drawn: false,
            _ticker: None,
            activity_lines: HashMap::new(),
            sub_message: None,
            _scroller_sub: scroller_sub,
            card_keys: None,
            card_seen: None,
            card_read: None,
            server_card: None,
            card_focus: cx.focus_handle(),
            card_up: Default::default(),
            _subscriptions: subscriptions,
        };
        this.sync(false, cx);
        this
    }

    fn animate(&self, _: &Window, cx: &App) -> bool {
        self.active && self.workspace.read(cx).motion(cx)
    }

    /// Park the thread leaving the screen: its parsed documents, expansion, measured rows and
    /// scroll position go into `stashed` (the few most recent), so cycling back doesn't rebuild.
    fn park(&mut self, cx: &mut Context<Self>) {
        self.said.borrow_mut().clear();
        self.found = None;
        let Some(old) = self.current.clone() else {
            return;
        };
        if self.workspace.read(cx).thread(&old).is_none() {
            return;
        }
        self.stash_order.retain(|id| *id != old);
        // Off screen it keeps the documents it was showing, so it's drawn at once when it's
        // back; those scrolled past are parsed again if they're scrolled to again.
        let mut md = std::mem::replace(&mut self.md, Documents::new(MD_BUDGET, MD_CAP));
        let draws = self.draws;
        drop(md.retain(|_, m| m.drawn + MD_ON_SCREEN > draws));
        self.stashed.insert(
            old.clone(),
            Stashed {
                md,
                layouts: Some(LayoutHold::take()),
                expanded: std::mem::take(&mut self.expanded),
                expanded_gen: self.expanded_gen,
                row_ids: std::mem::take(&mut self.row_ids),
                replaced: self.replaced,
                revision: self.revision,
                end: self.end,
                scroller: self.scroller.clone(),
                rows_cache: self.rows_cache.borrow_mut().take(),
                activity_lines: std::mem::take(&mut self.activity_lines),
            },
        );
        self.stash_order.push_back(old);
        while self.stash_order.len() > STASH_KEPT {
            if let Some(evict) = self.stash_order.pop_front() {
                self.stashed.remove(&evict);
            }
        }
        // The threads left longest ago give up their documents while all the parked ones
        // together weigh too much. Where they were and what was open stays.
        let mut parked: usize = self.stashed.values().map(|s| s.md.bytes()).sum();
        for id in &self.stash_order {
            if parked <= PARKED_BUDGET {
                break;
            }
            if let Some(s) = self.stashed.get_mut(id) {
                parked -= s.md.bytes();
                drop(s.md.clear());
                s.layouts = None;
            }
        }
        self.watch_scroller(cx);
    }

    /// The thread `id` moves to the view `to` (a split closing: the right pane's thread goes to
    /// the window's own views), with its place in the transcript, what's open and its measured
    /// rows. It left this view already, so it's in the stash; `to` has it on screen, built afresh.
    pub fn hand_over(&mut self, id: &str, to: &Entity<ThreadView>, cx: &mut Context<Self>) {
        let Some(stashed) = self.stashed.remove(id) else {
            return;
        };
        self.stash_order.retain(|t| t != id);
        to.update(cx, |v, cx| {
            v.stashed.insert(id.to_string(), stashed);
            if v.restore(id, cx) {
                v.sync(false, cx);
                cx.notify();
            }
        });
    }

    /// Scroll activity on the current scroller repaints this view (the jump-to-latest tail).
    fn watch_scroller(&mut self, cx: &mut Context<Self>) {
        self.scroller = cx.new(|cx| MessageScrollerState::new(0, cx));
        self._scroller_sub = cx.observe(&self.scroller, |_, _, cx| cx.notify());
    }

    /// Bring back what `id` was parked with. False when it was never parked (or was evicted).
    fn restore(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(s) = self.stashed.remove(id) else {
            return false;
        };
        self.stash_order.retain(|t| t != id);
        self.md = s.md;
        self.expanded = s.expanded;
        self.expanded_gen = s.expanded_gen;
        self.row_ids = s.row_ids;
        self.replaced = s.replaced;
        self.revision = s.revision;
        self.end = s.end;
        self.scroller = s.scroller;
        *self.rows_cache.borrow_mut() = s.rows_cache;
        self.activity_lines = s.activity_lines;
        self.shown = None;
        self._scroller_sub = cx.observe(&self.scroller, |_, _, cx| cx.notify());
        true
    }

    /// Bring row state in line with the workspace transcript without rebuilding everything.
    /// `appended`: only text was added to the messages already streaming. Their documents redraw
    /// this view once the new text is parsed, so it doesn't redraw before that (it would show the
    /// same text again).
    fn sync(&mut self, appended: bool, cx: &mut Context<Self>) {
        let id = self
            .workspace
            .read(cx)
            .thread_id_in(&self.scope)
            .map(str::to_string);
        let switched = id != self.current;
        // What the thread leaving the screen was parked with comes out of the way first, so a
        // restored thread's documents diff and re-measure like a thread still on screen.
        let mut restored = false;
        if switched {
            // The end of its turn was announced: coming back to it is no other.
            if self.heard_turn.is_some()
                && self.heard_turn == self.current
                && !(self.heard_turn.as_deref())
                    .is_some_and(|heard| self.workspace.read(cx).turn_running(heard))
            {
                self.heard_turn = None;
            }
            self.selection = Default::default();
            crate::picture_size::look_again();
            self.park(cx);
            restored = id.as_ref().is_some_and(|id| self.restore(id, cx));
        }
        let switched = switched && !restored;
        let ws = self.workspace.read(cx);
        // The rows of a transcript that was let go went with it; they're built again with it.
        for (id, parked) in &mut self.stashed {
            if ws.live.get(id).is_none_or(|l| !l.loaded) {
                parked.rows_cache = None;
            }
        }
        let live = id.as_ref().and_then(|id| ws.live.get(id));
        let revision = live.map_or(0, |l| l.revision);
        let coming_back = !switched
            && !self.row_ids.is_empty()
            && live.is_some_and(|l| l.loading && !l.loaded)
            && !id.as_deref().is_some_and(crate::machines::is_remote);
        let replaced = live.map_or(0, |l| l.replaced);
        let opened = live.and_then(|l| l.opened.clone());
        // A sub-agent's row asked for (from the working bar's list, the hub): where it is.
        let revealed = live.and_then(|l| l.revealed.clone());
        let revealed_at = revealed.as_ref().zip(live).and_then(|((row, _), l)| {
            let ix = l
                .items
                .iter()
                .rposition(|i| matches!(i, Item::Tool { id, .. } if id == row))?;
            Some((ix, l.item_ids().get(ix)?.clone()))
        });
        let shown = Shown {
            thread: id.clone(),
            draft: ws.is_draft_in(&self.scope),
            revision,
            agent: id
                .as_ref()
                .and_then(|id| ws.thread(id))
                .map(|t| t.agent.clone()),
            loading: live.is_some_and(|l| l.loading),
            picks: live.map(|l| l.picks.clone()).unwrap_or_default(),
            end: id
                .as_ref()
                .and_then(|id| crate::activity::transcript_end(ws, id)),
            appearance: ws.settings.appearance.clone(),
            tasks: id
                .as_ref()
                .map(|id| {
                    ws.children(id)
                        .into_iter()
                        .map(|t| (t.id.clone(), ws.task_state(&t.id)))
                        .collect()
                })
                .unwrap_or_default(),
            folder: id
                .as_ref()
                .and_then(|id| ws.thread(id))
                .and_then(|t| ws.thread_project_tint(t, cx)),
        };
        let end = shown.end;
        let working = (id.as_ref().and_then(|id| ws.thread(id)))
            .is_some_and(|t| t.run_state == trek_core::RunState::Working);
        // Text added to messages already streaming moves no row: the rows built for the last
        // revision stand for this one (building them reads every item, and this runs for each
        // batch of tokens).
        // Unless the answer streaming in has just grown a part (`answer_parts`): that's a row.
        // Where the latest answer is cut, worked out once here for both.
        let tail_cuts: Option<(usize, Vec<usize>)> = live
            .filter(|_| !switched && revision != self.revision)
            .and_then(|l| {
                let ix = l
                    .items
                    .iter()
                    .rposition(|i| matches!(i, Item::Assistant { .. }))?;
                match &l.items[ix] {
                    Item::Assistant { text } => Some((ix, answer_parts(text))),
                    _ => None,
                }
            });
        if appended && !switched && end == self.end {
            if let Some((key, rows)) = self.rows_cache.borrow_mut().as_mut() {
                let same_parts = tail_cuts.as_ref().is_none_or(|(ix, cuts)| {
                    cuts.len() + 1
                        == rows
                            .split
                            .iter()
                            .find(|(i, _)| i == ix)
                            .map_or(1, |(_, n)| *n)
                });
                if key.0 == self.current
                    && key.1 == self.revision
                    && same_parts
                    && live.is_some_and(|l| l.items.len() == rows.item_row.len())
                {
                    key.1 = revision;
                }
            }
        }
        // Only the documents already built need updating: they follow their item to where it moved
        // and to its new text (while streaming, a longer tail). Those whose item left the
        // transcript go (`None`).
        // A long answer's parts each have a document of their own, holding their part.
        let mut docs: Vec<(String, Option<(usize, Option<String>)>)> = Vec::new();
        if let Some(l) = live.filter(|_| !switched && revision != self.revision) {
            // Each answer is cut once, however many of its parts have documents.
            let mut cuts: HashMap<usize, Vec<usize>> = tail_cuts.into_iter().collect();
            for (key, m) in self.md.iter() {
                let ix = if l.items.id_at(m.ix) == Some(m.item.as_str()) {
                    Some(m.ix)
                } else {
                    l.items.position(&m.item)
                };
                let now = ix.and_then(|ix| match &l.items[ix] {
                    Item::Assistant { text } => part_of(
                        text,
                        cuts.entry(ix).or_insert_with(|| answer_parts(text)),
                        m.part,
                    )
                    .map(|t| (ix, t)),
                    Item::Reasoning { text } | Item::Tool { output: text, .. } if m.part == 0 => {
                        Some((ix, text.as_str()))
                    }
                    _ => None,
                });
                match now {
                    None => docs.push((key.clone(), None)),
                    Some((ix, text)) if ix != m.ix || text != m.text => docs.push((
                        key.clone(),
                        Some((ix, (text != m.text).then(|| text.to_string()))),
                    )),
                    Some(_) => {}
                }
            }
        }
        let fonts = (
            ws.settings.appearance.transcript_font_size(),
            ws.settings.appearance.ui_font_size(),
        );
        if fonts != self.fonts {
            self.fonts = fonts;
            let count = self.row_ids.len();
            if count > 0 {
                self.scroller
                    .update(cx, |s, cx| _ = s.remeasure_items(0..count, cx));
            }
        }
        // What the turn wrote after the answer named it is there now.
        if std::mem::replace(&mut self.working, working) && !working {
            crate::picture_size::look_again();
            cx.notify();
        }
        if switched {
            self.current = id;
            self.confirm = None;
            drop(self.md.clear());
            self.expanded.clear();
            self.expanded_gen += 1;
            self.row_ids.clear();
            self.revision = 0;
            self.flash = None;
            self.scroller.update(cx, |s, cx| s.reset(0, cx));
        } else if restored {
            self.current = id;
            self.confirm = None;
            self.flash = None;
        }
        // Its place, what's open in it and its documents stay as they are until its rows are back:
        // counted against none, they'd all go.
        self.coming_back = coming_back;
        if coming_back {
            self.shown = Some(shown);
            cx.notify();
            return;
        }
        // A thread on another machine was rewritten there (a rewind, an edit) since this last
        // looked: its item ids are positions, so the ones kept here may name other items now.
        // Nothing stays open on their strength, and no confirmation waits to act on one.
        let mut folded = false;
        if replaced != self.replaced {
            self.replaced = replaced;
            if !switched {
                folded = self.expanded.iter().next().is_some();
                self.confirm = None;
                self.expanded.clear();
                self.expanded_gen += 1;
            }
        }
        let quiet = appended
            && !switched
            && self.shown.as_ref().is_some_and(|s| {
                Shown {
                    revision,
                    ..s.clone()
                } == shown
            });
        // A sub-agent that moved on may have changed its row's height (its answer's preview).
        let tasks_moved = !switched
            && (revision != self.revision
                || self.shown.as_ref().is_some_and(|s| s.tasks != shown.tasks));
        if self.shown.as_ref() != Some(&shown) {
            self.shown = Some(shown);
            if !quiet {
                cx.notify();
            }
        }
        if revealed != self.sub_revealed {
            self.sub_revealed = revealed;
            // Opened, with what it's doing or its answer, and scrolled to.
            if let Some((ix, key)) = revealed_at {
                self.expanded.insert(key);
                self.expanded_gen += 1;
                if let Some(row) = self.rows(cx).row_of(ix) {
                    self.scroller
                        .update(cx, |s, cx| _ = s.scroll_to_item(row, cx));
                }
                cx.notify();
            }
        }
        if revision == self.revision && !switched && end == self.end {
            if tasks_moved {
                self.remeasure_sub_agents(cx);
            }
            self.come_back(cx);
            self.reveal(cx);
            return;
        }
        self.revision = revision;
        self.end = end;
        // A live group opened from the bar: its row opens here, with the call clicked.
        let mut follow = false;
        if opened != self.opened {
            self.opened = opened.clone();
            if let Some(o) = opened {
                let rows = self.rows(cx);
                let group = self
                    .workspace
                    .read(cx)
                    .live
                    .get(self.current.as_deref().unwrap_or_default())
                    .and_then(|l| l.items.position(&o.first));
                if let Some(Row::ToolGroup { key, .. }) = group
                    .and_then(|ix| rows.row_of(ix))
                    .and_then(|r| rows.rows.get(r))
                {
                    self.expanded.insert(key.to_string());
                }
                self.expanded.extend(o.call);
                self.expanded_gen += 1;
                follow = true;
            }
        }
        for (key, now) in docs {
            let Some((ix, text)) = now else {
                self.md.remove(&key);
                continue;
            };
            // Following its item isn't a use: only being drawn is.
            let Some(m) = self.md.peek_mut(&key) else {
                continue;
            };
            m.ix = ix;
            if let Some(text) = text {
                // Streaming appends (parsed incrementally); anything else replaces the document.
                match text.strip_prefix(m.text.as_str()) {
                    Some(tail) => m.state.update(cx, |s, cx| s.push_str(tail, cx)),
                    None => m.state.update(cx, |s, cx| s.set_text(&text, cx)),
                }
                let weight = md_weight(&text);
                m.text = text;
                self.md.set_bytes(&key, weight);
            }
        }
        let new_count = self.rows(cx).rows.len();
        let old = self.row_ids.len();
        if quiet && new_count == old {
            return;
        }
        let row_ids = self.ids_of_rows(cx);
        let was = std::mem::replace(&mut self.row_ids, row_ids);
        let changes = match switched {
            true => vec![],
            false => moved::changes(&was, &self.row_ids),
        };
        self.scroller.update(cx, |s, cx| {
            if switched {
                s.reset(new_count, cx);
                s.scroll_to_end(cx);
            }
            // Last to first, so the places of those before stay as they were. A row that took
            // another's place is that row changed: the list keeps its place on it.
            for (was, now) in changes.into_iter().rev() {
                let same = was.len().min(now.len());
                if was.len() != now.len()
                    && !s.splice(was.start + same..was.end, now.len() - same, cx)
                {
                    s.reset(new_count, cx);
                    break;
                }
                if same > 0 {
                    let _ = s.remeasure_items(was.start..was.start + same, cx);
                }
            }
            // Streaming only ever changes the tail; remeasure the last couple of rows (a few
            // more where rows went: what's left at the end may have regrouped).
            if new_count > 0 {
                let from = new_count.saturating_sub(if new_count < old { 6 } else { 2 });
                // What was open anywhere folded: a message's parts went from the middle.
                let from = if folded { 0 } else { from };
                let _ = s.remeasure_items(from..new_count, cx);
            }
            if follow {
                s.scroll_to_end(cx);
            }
        });
        if tasks_moved {
            self.remeasure_sub_agents(cx);
        }
        self.come_back(cx);
        self.reveal(cx);
        cx.notify();
    }

    /// The rows as they are now, for the scroller (`row_ids`).
    fn ids_of_rows(&self, cx: &App) -> Vec<u64> {
        let rows = self.rows(cx);
        let ws = self.workspace.read(cx);
        let items = self
            .current
            .as_ref()
            .and_then(|id| ws.live.get(id))
            .map(|l| &l.items);
        rows.rows
            .iter()
            .map(|row| moved::row_id(items.and_then(|i| i.id_at(row.item())), row.part()))
            .collect()
    }

    /// Which open pull requests are in sight now, for the workspace to keep up with GitHub
    /// (`Workspace::pr_cards_shown`). Said when that changes, once the frame is done.
    fn tell_open_prs(&mut self, cx: &mut Context<Self>) {
        let mut rows = self.open_prs.borrow().clone();
        rows.sort();
        rows.dedup();
        let thread = self.current.clone().unwrap_or_default();
        let view = cx.entity_id();
        if self
            .workspace
            .read(cx)
            .pr_checks
            .shows(view, &thread, &rows)
        {
            return;
        }
        let workspace = self.workspace.downgrade();
        cx.defer(move |cx| {
            let _ = workspace.update(cx, |ws, cx| ws.pr_cards_shown(view, thread, rows, cx));
        });
    }

    /// Draw the transcript again as often as the rows just drawn want (`redraw`), or stop.
    fn keep_ticking(&mut self, cx: &mut Context<Self>) {
        // Behind another window, or with motion reduced, once a second is enough for its times.
        let still = !(self.active && self.workspace.read(cx).motion(cx));
        let every = self
            .redraw
            .get()
            .map(|every| if still { every.max(COUNTS) } else { every });
        if self._ticker.as_ref().map(|(every, _)| *every) == every {
            return;
        }
        self._ticker = every.map(|every| {
            let task = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(every).await;
                    let drawn = this.update(cx, |this, cx| {
                        if !std::mem::take(&mut this.drawn) {
                            this._ticker = None;
                            return false;
                        }
                        this.remeasure_activity(cx);
                        cx.notify();
                        true
                    });
                    if !matches!(drawn, Ok(true)) {
                        break;
                    }
                }
            });
            (every, task)
        });
    }

    /// What the turn ending at item `end` (by id) changed is in, or may have moved: its footer's
    /// row is measured again, with or without its card.
    fn changes_in(&mut self, end: &str, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let Some(ix) = self
            .current
            .as_ref()
            .and_then(|id| ws.live.get(id))
            .and_then(|l| l.items.position(end))
        else {
            return;
        };
        let rows = self.rows(cx);
        if let Some(row) = rows
            .row_of(ix)
            .filter(|r| matches!(rows.rows.get(*r), Some(Row::TurnEnd { ix: i }) if *i == ix))
        {
            self.scroller
                .update(cx, |s, cx| _ = s.remeasure_items(row..row + 1, cx));
        }
        cx.notify();
    }

    /// A card row (PR, release) moved in place: the transcript item `item`'s row is measured
    /// and drawn again.
    fn card_changed_in(&mut self, item: &str, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let Some(ix) = self
            .current
            .as_ref()
            .and_then(|id| ws.live.get(id))
            .and_then(|l| l.items.position(item))
        else {
            return;
        };
        let rows = self.rows(cx);
        if let Some(row) = rows.row_of(ix) {
            self.scroller
                .update(cx, |s, cx| _ = s.remeasure_items(row..row + 1, cx));
        }
        cx.notify();
    }

    /// Opened sub-agent rows showing what their sub-agent is doing: (row, key, lines shown).
    fn open_activity(&self, cx: &App) -> Vec<(usize, String, usize)> {
        let ws = self.workspace.read(cx);
        let Some((thread, live)) = self
            .current
            .as_ref()
            .and_then(|t| Some((t, ws.live.get(t)?)))
        else {
            return vec![];
        };
        let agent = ws
            .thread(thread)
            .map(|t| t.agent.clone())
            .unwrap_or(trek_core::AgentId::ClaudeCode);
        self.rows(cx)
            .rows
            .iter()
            .enumerate()
            .filter_map(|(r, row)| match (row, row.item()) {
                (
                    Row::SubAgent {
                        key, open: true, ..
                    },
                    ix,
                ) => match live.items.get(ix)? {
                    Item::Tool {
                        id,
                        detail,
                        output,
                        status,
                        ..
                    } => SubAgentRow::read(ws, thread, &agent, id, detail, output, *status)
                        .activity
                        .map(|g| (r, key.to_string(), g.lines())),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// Measure again the opened sub-agent rows whose activity grew or shrank since last time.
    fn remeasure_activity(&mut self, cx: &mut Context<Self>) {
        let open = self.open_activity(cx);
        let changed: Vec<usize> = open
            .iter()
            .filter(|(_, key, n)| self.activity_lines.get(key) != Some(n))
            .map(|(r, ..)| *r)
            .collect();
        self.activity_lines = open.into_iter().map(|(_, key, n)| (key, n)).collect();
        if changed.is_empty() {
            return;
        }
        self.scroller.update(cx, |s, cx| {
            for r in changed {
                let _ = s.remeasure_items(r..r + 1, cx);
            }
        });
    }

    /// Open the field for a message to the sub-agent on item `ix` (`row`, its id), or close it.
    fn toggle_sub_message(
        &mut self,
        ix: usize,
        row: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.sub_message.take().is_some_and(|(at, ..)| at == ix) {
            self.remeasure_sub_agents(cx);
            return;
        }
        let field = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("sub-agent-message-placeholder")));
        let sub = cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.send_sub_message(window, cx);
            }
        });
        field.update(cx, |f, cx| f.focus(window, cx));
        self.sub_message = Some((ix, row, field, sub));
        self.remeasure_sub_agents(cx);
    }

    /// Send what's in the sub-agent's message field; it closes once the message is on its way.
    fn send_sub_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(thread), Some((_, row, field, _))) = (self.current.clone(), &self.sub_message)
        else {
            return;
        };
        let text = field.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let row = row.clone();
        let sent = self
            .workspace
            .update(cx, |ws, cx| ws.message_sub_agent(&thread, &row, &text, cx));
        match sent {
            Ok(()) => {
                self.sub_message = None;
                self.remeasure_sub_agents(cx);
            }
            Err(why) => {
                field.update(cx, |f, cx| f.set_value("", window, cx));
                self.workspace.update(cx, |_, cx| {
                    cx.emit(WorkspaceEvent::Toast {
                        message: why.shown().into_owned(),
                        undo: None,
                    })
                });
            }
        }
    }

    /// Measure the sub-agent rows again (their answers' previews come and go).
    fn remeasure_sub_agents(&mut self, cx: &mut Context<Self>) {
        let rows: Vec<usize> = self
            .rows(cx)
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r, Row::SubAgent { .. }))
            .map(|(i, _)| i)
            .collect();
        if rows.is_empty() {
            return;
        }
        self.scroller.update(cx, |s, cx| {
            for r in rows {
                let _ = s.remeasure_items(r..r + 1, cx);
            }
        });
        cx.notify();
    }

    /// Pictures whose size came since the last frame are drawn at it in this one: what's read
    /// further down stays where it is on screen (at the thread's end, the end does), and rows out
    /// of view are measured again. A wheel or a flick goes on from there; what a drag of the
    /// scroll bar stands for would move, so it all waits until that ends.
    fn make_room_for_pictures(&mut self, window: &Window, cx: &mut Context<Self>) {
        let list = self.scroller.read(cx).list_state().clone();
        let dragged = list.is_scrollbar_dragging();
        let by = crate::md::grown(list.viewport_bounds(), dragged, window, cx);
        let mut top = list.logical_scroll_top();
        if by != px(0.) && !list.is_following_tail() && top.item_ix < list.item_count() {
            // Measured again, so that the offset is kept within its new height, not the old one.
            list.remeasure_items(top.item_ix..top.item_ix + 1);
            top.offset_in_item = (top.offset_in_item + by).max(px(0.));
            list.scroll_to(top);
        }
        let news = crate::picture_size::news();
        if dragged || std::mem::replace(&mut self.picture_news, news) == news {
            return;
        }
        let rows = self.rows(cx);
        let ws = self.workspace.read(cx);
        let Some(live) = self.current.as_ref().and_then(|id| ws.live.get(id)) else {
            return;
        };
        let named = |row: &Row| matches!(live.items.get(row.item()), Some(Item::Assistant { text }) if text.contains("!["));
        let rows: Vec<usize> = (rows.rows.iter().enumerate())
            .filter(|(_, row)| named(row))
            .map(|(ix, _)| ix)
            .collect();
        rows.into_iter()
            .for_each(|row| list.remeasure_items(row..row + 1));
    }

    /// The markdown document for part `part` of item `key` (at `ix`; a long answer is drawn in
    /// parts, anything else whole), built the first time its row is drawn.
    fn markdown(
        &mut self,
        key: &str,
        part: usize,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> Option<Entity<TextViewState>> {
        let drawn = self.draws;
        let doc = part_key(key, part);
        if let Some(m) = self.md.get_mut(&doc) {
            m.drawn = drawn;
            return Some(m.state.clone());
        }
        let ws = self.workspace.read(cx);
        let items = &ws.live.get(self.current.as_ref()?)?.items;
        let text = match (items.id_at(ix) == Some(key))
            .then(|| items.get(ix))
            .flatten()?
        {
            Item::Assistant { text } => part_of(text, &answer_parts(text), part)?.to_string(),
            // A sub-agent's answer is markdown too.
            Item::Reasoning { text } | Item::Tool { output: text, .. } if part == 0 => text.clone(),
            _ => return None,
        };
        let state = cx.new(|cx| TextViewState::markdown(&text, cx));
        let changed = cx.observe(&state, |_, _, cx| cx.notify());
        let weight = md_weight(&text);
        self.md.insert(
            doc,
            Markdown {
                state: state.clone(),
                item: key.to_string(),
                part,
                text,
                ix,
                drawn,
                _changed: changed,
            },
            weight,
        );
        // The documents drawn longest ago make room. What's on screen stays whatever it weighs.
        drop(self.md.trim(|_, m| m.drawn + MD_ON_SCREEN > drawn));
        Some(state)
    }

    /// Scroll to the message `Workspace::reveal` asks for, once its thread is on screen and loaded.
    /// Search results open in the main window; a thread window on the same thread keeps its place.
    /// What was asked of one view (`Workspace::reveal_in`) is that view's alone.
    fn reveal(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        let Some(r) = ws.reveal.clone().filter(|r| r.seq > self.revealed) else {
            return;
        };
        let asked = match &r.scope {
            Some(scope) => *scope == self.scope,
            None => self.scope.in_main_window(),
        };
        if !asked {
            return;
        }
        // Asked for another thread: the user has moved on before it loaded.
        if self.current.as_ref() != Some(&r.thread) {
            self.revealed = r.seq;
            return;
        }
        let Some(live) = ws.live.get(&r.thread).filter(|l| l.loaded && !l.loading) else {
            return;
        };
        let item = match &r.item {
            ItemRef::Id(id) => live.items.position(id),
            ItemRef::Position(p) => Some(*p),
        };
        // A long message of yours shows ten lines until opened; the match may lie further down.
        let open = item
            .filter(|ix| matches!(live.items.get(*ix), Some(Item::User { .. })))
            .and_then(|ix| live.item_ids().get(ix).cloned());
        self.revealed = r.seq;
        self.found = None;
        if let Some((ix, key)) = item.zip(open) {
            if !self.expanded.contains(&key) {
                self.open_message(ix, &key, true, cx);
            }
            self.found = r
                .hit
                .as_ref()
                .and_then(|hit| self.found_at(ix, &key, hit, cx));
        }
        let found = self.found.map(|(row, _)| row);
        let Some(row) = found.or_else(|| self.rows(cx).row_of(item?)) else {
            return;
        };
        self.flash = Some((row, r.seq));
        let seq = r.seq;
        self._flash_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FLASH).await;
            let _ = this.update(cx, |this, cx| {
                if this.flash.is_some_and(|(_, s)| s == seq) {
                    this.flash = None;
                    this.found = None;
                    cx.notify();
                }
            });
        }));
        self.scroller.update(cx, |s, cx| {
            let _ = s.remeasure_items(row..row + 1, cx);
            let _ = s.scroll_to_item(row, cx);
        });
        cx.notify();
    }

    /// Where the transcript is scrolled to, for after an update's restart (`come_back`). `None`
    /// at its end, where it opens anyway.
    pub fn place(&self, cx: &App) -> Option<crate::come_back::note::Place> {
        let thread = self.current.clone()?;
        if !self.scroller.read(cx).is_scrolled_up() {
            return None;
        }
        let top = self.scroller.read(cx).list_state().logical_scroll_top();
        let rows = self.rows(cx);
        let row = rows.rows.get(top.item_ix)?;
        let index = row.item();
        let items = &self.workspace.read(cx).live.get(&thread)?.items;
        let mut open: Vec<String> = self.expanded.iter().cloned().collect();
        open.sort();
        Some(crate::come_back::note::Place {
            item: items.id_at(index)?.to_string(),
            index,
            part: row.part(),
            offset: top.offset_in_item.as_f32(),
            open,
            thread,
        })
    }

    /// The thread on screen is one the user was reading when an update restarted Trek: back to
    /// that row, once it's loaded. Nothing is tinted: it's where they were, not something found.
    fn come_back(&mut self, cx: &mut Context<Self>) {
        let ws = self.workspace.read(cx);
        if ws.came_back.places.borrow().is_empty() {
            return;
        }
        let Some(live) = (self.current.as_ref())
            .and_then(|id| ws.live.get(id))
            .filter(|l| l.loaded && !l.loading && !l.items.is_empty())
        else {
            return;
        };
        let Some(place) = ws.came_back.place_for(self.current.as_deref(), &self.scope) else {
            return;
        };
        let by_id = live.items.position(&place.item);
        let Some(item) = by_id.or(Some(place.index).filter(|ix| *ix < live.items.len())) else {
            return;
        };
        if by_id.is_some() {
            self.expanded.extend(place.open);
            self.expanded_gen += 1;
        }
        let rows = self.rows(cx);
        let row = (rows.rows.iter())
            .position(|r| r.item() == item && r.part() == place.part)
            .or_else(|| rows.row_of(item));
        let Some(row) = row else {
            return;
        };
        self.row_ids = self.ids_of_rows(cx);
        let count = self.row_ids.len();
        self.scroller.update(cx, |s, cx| {
            s.reset(count, cx);
            s.list_state().scroll_to(gpui_kit::ListOffset {
                item_ix: row,
                offset_in_item: px(place.offset.clamp(0., 1e6)),
            });
            cx.notify();
        });
        cx.notify();
    }

    fn rows(&self, cx: &App) -> std::rc::Rc<Rows> {
        let revision = self
            .current
            .as_ref()
            .and_then(|id| self.workspace.read(cx).live.get(id))
            .map(|l| l.revision)
            .unwrap_or(0);
        // As of the last sync, so the rows match the count the scroller was given.
        let end = self.end;
        let key = (self.current.clone(), revision, self.expanded_gen, end);
        if let Some((k, rows)) = self.rows_cache.borrow().as_ref() {
            if *k == key {
                return rows.clone();
            }
        }
        let mut rows = self.build_rows(cx);
        if let Some(end) = end {
            let keep = rows
                .rows
                .iter()
                .position(|r| r.item() >= end)
                .unwrap_or(rows.rows.len());
            rows.rows.truncate(keep);
        }
        let rows = std::rc::Rc::new(rows);
        *self.rows_cache.borrow_mut() = Some((key, rows.clone()));
        rows
    }

    fn build_rows(&self, cx: &App) -> Rows {
        let ws = self.workspace.read(cx);
        let Some(live) = self.current.as_ref().and_then(|id| ws.live.get(id)) else {
            return Rows {
                rows: vec![],
                item_row: vec![],
                split: vec![],
            };
        };
        let ids = live.item_ids();
        let (slots, item_row) = layout(&live.items, live.reasoning);
        let rows = slots
            .into_iter()
            .map(|slot| match slot {
                Slot::Group(members) => {
                    let ix = members[0];
                    // Its own key, not its first member's: each opens and closes alone. A lone
                    // thought opens and closes with it, as the group would only name it twice;
                    // what joins them later finds the group as it was.
                    let group: SharedString = format!("group:{}", ids[ix]).into();
                    let lone = members.len() == 1;
                    let mut kinds = Vec::with_capacity(members.len());
                    let mut running = false;
                    let trouble =
                        crate::activity::trouble(members.iter().filter_map(
                            |&m| match &live.items[m] {
                                Item::Tool { status, .. } => Some(*status),
                                _ => None,
                            },
                        ));
                    let tools: Vec<Row> = members
                        .into_iter()
                        .map(|ix| {
                            let key = &ids[ix];
                            match &live.items[ix] {
                                Item::Tool {
                                    id: tool_id,
                                    title,
                                    status,
                                    ..
                                } => {
                                    // A running sub-agent shows what it's doing right now.
                                    let activity = live
                                        .tasks
                                        .iter()
                                        .find(|t| &t.id == tool_id && t.done.is_none())
                                        .map(|t| {
                                            let steps =
                                                said!("sub-agent-steps", count = t.tool_uses);
                                            if t.activity.is_empty() {
                                                steps
                                            } else {
                                                Said::from(&t.activity).and(" · ", steps)
                                            }
                                        });
                                    kinds.push(tool_kind(title));
                                    running |= *status == ToolStatus::Running;
                                    Row::Tool {
                                        ix,
                                        key: key.clone().into(),
                                        open: self.expanded.contains(key),
                                        activity,
                                    }
                                }
                                // Finished thoughts fold into the group; live thinking has no row
                                // (the working bar above the composer is the one "working" indicator).
                                _ => {
                                    kinds.push(ToolKind::Thought);
                                    let key: SharedString = key.clone().into();
                                    let toggles = if lone { &group } else { &key }.clone();
                                    Row::Reasoning {
                                        ix,
                                        open: self.expanded.contains(toggles.as_ref()),
                                        toggles,
                                        key,
                                    }
                                }
                            }
                        })
                        .collect();
                    let tool_kinds: Vec<ToolKind> = kinds
                        .into_iter()
                        .filter(|k| *k != ToolKind::Thought)
                        .collect();
                    Row::ToolGroup {
                        ix,
                        open: self.expanded.contains(group.as_ref()),
                        key: group,
                        summary: summarize(&tool_kinds).shown().into_owned().into(),
                        trouble: trouble.map(Into::into),
                        kind: tool_kinds.last().copied().unwrap_or(ToolKind::Thought),
                        running,
                        tools,
                    }
                }
                Slot::Item(ix) => {
                    let key = &ids[ix];
                    match &live.items[ix] {
                        Item::User { text, .. } if orch::is_wake(text) => Row::Wake {
                            ix,
                            key: key.clone().into(),
                            open: self.expanded.contains(key),
                        },
                        Item::User { .. } => Row::User {
                            ix,
                            key: key.clone().into(),
                            open: self.expanded.contains(key),
                            part: 0,
                            last: true,
                        },
                        Item::Tool { id, .. } if trek_core::lineage::of_row(id).is_some() => {
                            Row::Lineage { ix }
                        }
                        Item::Tool { id, .. } if crate::pr_card::of_row(id).is_some() => {
                            Row::Pr { ix }
                        }
                        Item::Tool { id, .. } if crate::paper_card::of_row(id).is_some() => {
                            Row::Paper { ix }
                        }
                        Item::Tool { id, title, .. }
                            if trek_core::media::is_watch_call(title)
                                || id.starts_with(crate::workspace::carry::ROW) =>
                        {
                            Row::Tool {
                                ix,
                                key: key.clone().into(),
                                open: self.expanded.contains(key),
                                activity: None,
                            }
                        }
                        // `TREK_OPEN_BACKGROUND=1` (design review) opens them all.
                        Item::Tool { .. } => Row::SubAgent {
                            ix,
                            key: key.clone().into(),
                            open: self.expanded.contains(key) || review_open(),
                        },
                        Item::TurnEnd { .. } => Row::TurnEnd { ix },
                        Item::Assistant { .. } => Row::Assistant {
                            ix,
                            key: key.clone().into(),
                            part: 0,
                            last: true,
                        },
                        Item::Notice { .. } => Row::Notice { ix },
                        Item::Error { .. } => Row::Error { ix },
                        Item::Limit { .. } => Row::Limit { ix },
                        Item::Handoff { .. } => Row::Handoff { ix },
                        Item::Reasoning { .. } => unreachable!("grouped by layout()"),
                    }
                }
            })
            .collect();
        split_long_messages(rows, item_row, &live.items, |ix, key| {
            self.message_rows(ix, key, cx)
        })
    }

    /// Everything the agent said between the user's message before `ix` and `ix`.
    fn response_text(items: &[Item], ix: usize) -> String {
        let ix = ix.min(items.len());
        // With the turn's end at `ix`: a message the agent hadn't read stands just before it.
        let start = trek_core::rewind::answer_start(&items[..items.len().min(ix + 1)], |i| {
            matches!(i, Item::User { .. })
        });
        items[start.min(ix)..ix]
            .iter()
            .filter_map(|i| {
                if let Item::Assistant { text } = i {
                    Some(text.trim())
                } else {
                    None
                }
            })
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// One transcript row. `row_ix` is its place in the list (tool rows inside a group pass the
    /// group's); `flash` tints it for a moment after a search result scrolled to it.
    /// A group of tool calls as one summary line, open or closed, drawn apart from `render_row`
    /// to keep that function's frame small (see `tool_row`).
    fn closed_group(
        g: ClosedGroup,
        children: Vec<AnyElement>,
        view: &WeakEntity<ThreadView>,
        row_ix: usize,
        cx: &App,
    ) -> Div {
        let ClosedGroup {
            ix,
            key,
            summary,
            trouble,
            kind,
            running,
            open,
        } = g;
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        v_flex()
            .py(px(4.))
            .child(
                h_flex()
                    .id(("tool-group", ix))
                    .test_support()
                    .gap_2()
                    .py_1()
                    .text_size(to_rems(text::LABEL))
                    .text_color(muted)
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme.foreground))
                    .child(crate::activity::group_icon(kind).small())
                    .child(
                        div()
                            .when(running, |el| el.text_color(theme.foreground.opacity(0.85)))
                            .child(summary),
                    )
                    // A closed group still says when a call in it went wrong.
                    .children(trouble.map(|t| {
                        div()
                            .id(("tool-group-trouble", ix))
                            .test_support()
                            .text_color(palette::red(cx))
                            .child(format!("· {t}"))
                    }))
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall()
                        .opacity(CHEVRON),
                    )
                    .on_click(toggle_row(view.clone(), key.clone(), row_ix)),
            )
            .when(open, |el| {
                el.child(
                    v_flex()
                        .ml(px(7.)) // scale: ok, the rule stands under the mark's middle
                        .pl_4()
                        .border_l_1()
                        .border_color(theme.border)
                        .children(children),
                )
            })
    }

    /// A tool call's row, drawn apart from `render_row` so that function's frame stays small
    /// enough for a test thread's stack (and Windows' main thread) in an unoptimized build. The
    /// caller puts a watched video's card under it.
    fn tool_row(
        t: ToolRow,
        view: &WeakEntity<ThreadView>,
        row_ix: usize,
        cx: &App,
    ) -> (Div, Option<crate::video::WatchedVideo>) {
        let ToolRow {
            ix,
            key,
            open,
            activity,
            title,
            detail,
            output,
            status,
            lines,
            there,
            elsewhere,
            note,
            cut,
        } = t;
        let theme = cx.theme();
        let kind = tool_kind(&title);
        let icon = kind_icon(kind);
        // Files read or changed get their type's badge; changes, the lines they touched.
        let file = matches!(kind, ToolKind::Read | ToolKind::Edit)
            .then(|| detail.split(", ").next().unwrap_or_default().to_string())
            .filter(|f| !f.is_empty());
        let status_el = match status {
            ToolStatus::Running => Icon::new(crate::assets::Lucide::LoaderCircle)
                .xsmall()
                .text_color(theme.muted_foreground)
                .into_any_element(),
            ToolStatus::Done => Icon::new(IconName::Check)
                .xsmall()
                .text_color(theme.muted_foreground)
                .into_any_element(),
            ToolStatus::Failed | ToolStatus::Denied | ToolStatus::Interrupted => {
                Icon::new(IconName::CircleX)
                    .xsmall()
                    .text_color(crate::activity::cross_color(status, cx))
                    .into_any_element()
            }
        };
        let has_output = !output.is_empty();
        // A finished `watch_video` row has the video and its frames under it.
        let watched = (trek_core::media::is_watch_call(&title) && status == ToolStatus::Done)
            .then(|| crate::video::WatchedVideo {
                output: output.clone(),
                ix,
                there,
            })
            // Another machine's manifest isn't here: with nothing said of it, there's no card.
            .filter(|w| !elsewhere || w.there.is_some());
        let subagent = title == "Subagent";
        // Trek's own orchestration tools read as what they did; their arguments are noise.
        let ours = orch::tool_label(&title).or_else(|| orch::spawn_failed_label(&title));
        // Paper's tools read as what they did in Paper, then the name or text they were given
        // (never ids or the HTML they drew with).
        // A call for tools the agent held by name reads as which it loaded, never as JSON.
        let worded = crate::activity::worded(&title, &detail);
        let code = activity.is_none() && worded.is_none() && !note;
        let (label, detail) = match (ours, worded) {
            (Some(l), _) => (l, SharedString::default()),
            (None, _) if subagent => (detail.into(), SharedString::default()),
            (None, Some((label, about))) => (label, about.into()),
            (None, None) if note => {
                let (label, detail) = crate::workspace::carry::home_words(&title, &detail);
                (label, detail.shown().into_owned().into())
            }
            (None, None) => (crate::activity::title_label(&title), detail.into()),
        };
        let label = SharedString::from(label.shown().into_owned());
        let detail = activity.unwrap_or(detail);
        let whole = note.then(|| whole_note(&label, &detail));
        let row = v_flex()
            .py(px(1.)) // scale: ok, rows of one list, close together
            .child(
                h_flex()
                    .id(("tool", ix))
                    .test_support()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(theme.radius)
                    .text_size(to_rems(text::LABEL))
                    .when(has_output, |el| {
                        el.cursor_pointer()
                            .hover(|s| s.bg(theme.list_hover))
                            .on_click(toggle_row(view.clone(), key.clone(), row_ix))
                    })
                    .when_some(whole, |el, whole| el.tip(whole))
                    .child(icon.small().text_color(theme.muted_foreground))
                    .child(
                        div()
                            .font_medium()
                            .flex_none()
                            .max_w(relative(0.5))
                            .truncate()
                            .child(label),
                    )
                    // A file read or changed is in its type's colour, after its badge.
                    .map(|el| match file {
                        Some(f) => el.child(div().flex_1().min_w_0().flex().child(
                            crate::file_icon::chip(
                                ("tool-file", ix),
                                &f,
                                detail.clone(),
                                px(text::META),
                                cx,
                            ),
                        )),
                        None => el.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .when(code, |el| el.font_family(theme.mono_font_family.clone()))
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(detail),
                        ),
                    })
                    .when_some(lines, |el, (a, r)| {
                        el.child(crate::working_bar::lines_chip(a, r, cx))
                    })
                    // A row with output opens: its chevron says so, as a group's does.
                    .when(has_output, |el| {
                        el.child(
                            div().id(("tool-chevron", ix)).test_support().child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .xsmall()
                                .opacity(CHEVRON),
                            ),
                        )
                    })
                    .child(status_el),
            )
            .when_some(cut.filter(|_| open && has_output), |el, cut| {
                el.child(
                    div()
                        .id(("tool-cut", ix))
                        .test_support()
                        .mt_1()
                        .ml_8()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .child(cut),
                )
            })
            .when(open && has_output, |el| {
                el.child(
                    div()
                        .id(("tool-out", ix))
                        .test_support()
                        .mt_1()
                        .ml_8()
                        .max_h(px(260.))
                        .overflow_y_scroll()
                        .p_3()
                        .rounded(theme.radius)
                        .bg(theme.muted)
                        .font_family(theme.mono_font_family.clone())
                        .text_size(to_rems(text::META))
                        .whitespace_normal()
                        .child(output),
                )
            });
        (row, watched)
    }

    fn render_row(
        row: Row,
        row_ix: usize,
        flash: Option<u64>,
        view: &WeakEntity<ThreadView>,
        at: &RowContext,
        cx: &mut App,
    ) -> AnyElement {
        // Documents and nested rows need the app mutably; everything else only reads it.
        let md = match &row {
            Row::Assistant { ix, key, part, .. } => view
                .update(cx, |this, cx| this.markdown(key, *part, *ix, cx))
                .ok()
                .flatten(),
            Row::Reasoning {
                ix,
                key,
                open: true,
                ..
            }
            | Row::SubAgent {
                ix,
                key,
                open: true,
            } => view
                .update(cx, |this, cx| this.markdown(key, 0, *ix, cx))
                .ok()
                .flatten(),
            _ => None,
        };
        let children: Vec<AnyElement> = match &row {
            Row::ToolGroup {
                open: true, tools, ..
            } => tools
                .iter()
                .map(|t| Self::render_row(t.clone(), row_ix, None, view, at, cx))
                .collect(),
            _ => vec![],
        };
        // What a finished turn changed, worked out (off the main thread) the first time its
        // footer is drawn.
        let changes = match &row {
            Row::TurnEnd { ix } => at
                .workspace
                .update(cx, |ws, cx| ws.load_turn_changes(&at.thread, *ix, cx)),
            _ => None,
        };
        // Another machine's call opened, its output here only the end of it: the rest is asked for.
        let cut = match &row {
            Row::Tool { ix, open: true, .. } | Row::SubAgent { ix, open: true, .. }
                if crate::machines::is_remote(&at.thread) =>
            {
                at.workspace
                    .update(cx, |ws, cx| ws.machine_output_note(&at.thread, *ix, cx))
                    .map(|note| note.shown().into_owned())
            }
            _ => None,
        };
        Self::draw_row(row, row_ix, flash, view, at, md, children, changes, cut, cx)
    }

    /// The row itself, once `render_row` has its nested rows: apart from it because this
    /// function's frame is large in an unoptimized build (hundreds of KB), and a group's rows
    /// are drawn by `render_row` again, so only one of these frames is on the stack at a time,
    /// not one per level: a test thread's stack, and Windows' main thread, hold one.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn draw_row(
        row: Row,
        row_ix: usize,
        flash: Option<u64>,
        view: &WeakEntity<ThreadView>,
        at: &RowContext,
        md: Option<Entity<TextViewState>>,
        children: Vec<AnyElement>,
        changes: Option<std::sync::Arc<trek_core::changes::TurnChanges>>,
        cut: Option<String>,
        cx: &App,
    ) -> AnyElement {
        // An answer's row draws its document, not the item's text: that isn't copied each frame
        // (a long answer's is megabytes, and each of its parts on screen would copy all of it).
        // A thought's row draws its document too, and a group's row only its summary, so neither
        // copies its item (a group's first tool call, output and all) either.
        let Some(item) = at
            .workspace
            .read(cx)
            .live
            .get(&at.thread)
            .and_then(|l| l.items.get(row.item()))
            .map(|i| match (&row, i) {
                (_, Item::Assistant { .. }) => Item::Assistant {
                    text: String::new(),
                },
                (_, Item::Reasoning { .. }) | (Row::ToolGroup { .. }, _) => Item::Reasoning {
                    text: String::new(),
                },
                // A message of the user's reads its words where they are, and draws a part.
                (
                    Row::User { .. },
                    Item::User {
                        images, at, aside, ..
                    },
                ) => Item::User {
                    text: String::new(),
                    images: images.clone(),
                    at: *at,
                    resume: None,
                    aside: *aside,
                },
                (_, i) => i.clone(),
            })
        else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let text_size = at.text_size;
        let tint = theme.foreground.opacity(0.07);
        let animate = at.animate;
        let width = at.column;
        // The parts of a long message flash together, one band down them: it reaches past a part's
        // edge only where the message starts or ends.
        let (reaches_up, reaches_down) = match &row {
            Row::Assistant { part, last, .. } | Row::User { part, last, .. } => (*part == 0, *last),
            _ => (true, true),
        };
        let column = |el: Div| {
            let el = el.w_full().max_w(width);
            let el = match flash {
                // A soft band behind the message that holds briefly, then fades.
                Some(seq) => {
                    let band = div()
                        .absolute()
                        .top(px(if reaches_up { -2. } else { 0. }))
                        .bottom(px(if reaches_down { -2. } else { 0. }))
                        .left(px(-12.))
                        .right(px(-12.))
                        .bg(tint);
                    let band = band
                        .rounded_t(px(if reaches_up {
                            fluent::surface(radius::CARD)
                        } else {
                            0.
                        }))
                        .rounded_b(px(if reaches_down {
                            fluent::surface(radius::CARD)
                        } else {
                            0.
                        }));
                    let band = if animate {
                        band.with_animation(
                            ("reveal", seq),
                            crate::motion::timed(FLASH).with_easing(|t| t),
                            |el, t| el.opacity(1. - ((t - 0.45) / 0.55).clamp(0., 1.)),
                        )
                        .into_any_element()
                    } else {
                        band.into_any_element()
                    };
                    div().relative().w_full().max_w(width).child(band).child(el)
                }
                None => el,
            };
            let row = h_flex().w_full().justify_center();
            // The panel beside a board is narrow, and its message box has less room beside it too.
            match at.scope {
                Scope::Design => row.px(px(space::L)),
                _ => row.px_6(),
            }
            .child(el)
        };
        let toggle = move |key: SharedString| toggle_row(view.clone(), key, row_ix);
        let ends_turn = trek_core::rewind::ends_turn(&item);
        // The confirmation open on this row, if any.
        let asking = view.upgrade().and_then(|v| {
            v.read(cx)
                .confirm
                .as_ref()
                .map(|c| (c.anchor.clone(), c.ask.clone()))
        });
        let muted = theme.muted_foreground;
        let action = |id: (&'static str, usize), icon: Icon, tooltip: SharedString| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(icon.text_color(muted))
                .tooltip(tooltip)
                .map(control_button)
        };
        let live = at.workspace.read(cx).live.get(&at.thread);
        // A tooltip, with why the files won't be restored when they won't (message `pos`).
        let with_files = |tooltip: String, pos: Option<usize>| -> SharedString {
            match live.zip(pos).and_then(|(l, pos)| {
                crate::workspace::NoCheckpoint::now(l, pos, at.in_repo, at.worktree_missing)
            }) {
                Some(why) => format!("{tooltip} ({})", why.short()).into(),
                None => tooltip.into(),
            }
        };
        // The popover a rewind, undo or retry asks for confirmation in.
        let confirm_popover = |id: (&'static str, usize),
                               anchor: Anchor,
                               ask: Ask,
                               item: &str,
                               open: bool,
                               trigger: Button| {
            let (v1, v2, item) = (view.clone(), view.clone(), item.to_string());
            Popover::new(id)
                .anchor(anchor)
                .offset(px(4.))
                .appearance(false)
                .open(open)
                .on_open_change(move |open, _, cx| {
                    let (ask, item) = (ask.clone(), item.clone());
                    let _ = v1.update(cx, |this, cx| {
                        if *open {
                            this.open_confirm(ask, item, cx)
                        } else {
                            this.close_confirm(cx)
                        }
                    });
                })
                .trigger(trigger)
                .content(move |_, _, cx| {
                    v2.update(cx, |this, cx| this.confirm_card(cx))
                        .unwrap_or_else(|_| div().into_any_element())
                })
        };
        // A free model that didn't answer, on the thread's last row: another one, or another way to
        // start.
        let free_help = |ix: usize, turn: bool, why: FreeHelp| -> Option<AnyElement> {
            if !turn || at.busy || !live.is_some_and(|l| l.items.len() == ix + 1) {
                return None;
            }
            (at.workspace.read(cx).thread(&at.thread)).filter(|t| match why {
                FreeHelp::NoModel => crate::workspace::on_no_model(t),
                _ => crate::workspace::on_free_model(t),
            })?;
            let end = live?.items.id_at(ix)?.to_string();
            let view = view.clone();
            let retry = move |model: String, cx: &mut App| {
                let end = end.clone();
                let _ = view.update(cx, |this, cx| {
                    this.open_confirm(Ask::Retry(Some(model)), end, cx)
                });
            };
            let current = at.model.as_deref();
            Some(crate::setup::free_help(
                &at.workspace,
                ix,
                current,
                why,
                retry,
                cx,
            ))
        };
        // Undo, retry (or with another model) and fork for the turn ending at item `ix` (its
        // footer, its error, or its interruption). The latest turn's are always there; earlier
        // ones show on hover.
        let turn_actions = |ix: usize| -> AnyElement {
            // Beside a board, a request's thread is looked at: the board has its undo.
            if at.scope == Scope::Design {
                return div().into_any_element();
            }
            let end = live
                .and_then(|l| l.items.id_at(ix))
                .unwrap_or_default()
                .to_string();
            // A turn the agent started itself (a sub-agent reporting back) has no message to take back.
            let start = live.and_then(|l| trek_core::rewind::turn_start(&l.items, ix));
            let ask = asking
                .as_ref()
                .filter(|(a, _)| *a == end)
                .map(|(_, ask)| ask.clone());
            let busy = at.busy;
            // `running`: what it says while a turn runs.
            let tip = |running: String, label: String| -> SharedString {
                if busy {
                    running.into()
                } else if start.is_none() {
                    t!("turn-not-yours").into()
                } else {
                    with_files(label, start)
                }
            };
            let off = busy || start.is_none();
            // These open below the row: above it is the answer they act on. A row near the
            // window's bottom has no room there, so the popover flips above the trigger rather
            // than clamping back over it.
            let undo = confirm_popover(
                ("undo-pop", ix),
                Anchor::TopLeft,
                Ask::Undo,
                &end,
                ask == Some(Ask::Undo),
                action(
                    ("undo-turn", ix),
                    Icon::new(crate::assets::Lucide::Undo2),
                    tip(t!("turn-undo-running"), t!("turn-undo")),
                )
                .disabled(off),
            );
            let retry_with = ask.as_ref().and_then(|a| {
                if let Ask::Retry(m) = a {
                    Some(m.clone())
                } else {
                    None
                }
            });
            let retry = confirm_popover(
                ("retry-pop", ix),
                Anchor::TopLeft,
                Ask::Retry(retry_with.clone().flatten()),
                &end,
                retry_with.is_some(),
                action(
                    ("retry-turn", ix),
                    Icon::new(crate::assets::Lucide::RefreshCw),
                    tip(t!("turn-retry-running"), t!("sidebar-retry")),
                )
                .disabled(off),
            );
            let models = {
                let (ws, view, end, agent, current) = (
                    at.workspace.clone(),
                    view.clone(),
                    end.clone(),
                    at.agent.clone(),
                    at.model.clone(),
                );
                let tooltip = if off {
                    tip(t!("turn-retry-running"), String::new())
                } else {
                    t!("turn-retry-model").into()
                };
                action(
                    ("retry-with", ix),
                    Icon::new(IconName::ChevronDown),
                    tooltip,
                )
                .disabled(off)
                .dropdown_menu_with_anchor(
                    Anchor::BottomLeft,
                    move |mut menu, _, cx| {
                        menu = menu
                            .min_w(px(220.))
                            .max_h(px(320.))
                            .scrollable(true)
                            .label(t!("turn-retry-with"));
                        let models = ws.read(cx).models_for(&agent);
                        // The model it ran with: the thread's, else the agent's default (as the composer shows it).
                        let current = current
                            .clone()
                            .or_else(|| ws.read(cx).default_model_for(&agent).map(|m| m.id));
                        for m in models
                            .iter()
                            .filter(|m| {
                                current
                                    .as_deref()
                                    .is_none_or(|c| !crate::composer::same_model(c, &m.id))
                            })
                            .cloned()
                        {
                            let (view, end) = (view.clone(), end.clone());
                            menu = menu.item(PopupMenuItem::new(m.name.clone()).on_click(
                                move |_, _, cx| {
                                    let (id, end) = (m.id.clone(), end.clone());
                                    let _ = view.update(cx, |this, cx| {
                                        this.open_confirm(Ask::Retry(Some(id)), end, cx)
                                    });
                                },
                            ));
                        }
                        menu
                    },
                )
            };
            let fork = {
                let (ws, thread, scope, end) = (
                    at.workspace.clone(),
                    at.thread.clone(),
                    at.scope.clone(),
                    end.clone(),
                );
                action(
                    ("fork-turn", ix),
                    Icon::new(crate::assets::Lucide::GitFork),
                    t!("turn-fork").into(),
                )
                .on_click(move |_, _, cx| {
                    let (thread, scope, end) = (thread.clone(), scope.clone(), end.clone());
                    ws.update(cx, |ws, cx| {
                        _ = ws.fork_thread(&thread, ForkAt::After(end), &scope, cx)
                    });
                })
            };
            let shown = at.last_end == Some(ix) || ask.is_some();
            h_flex()
                .gap(px(2.))
                .when(!shown, |el| {
                    el.invisible().group_hover("turn-end", |s| s.visible())
                })
                .child(undo)
                .child(h_flex().child(retry).child(models))
                .child(fork)
                .into_any_element()
        };
        match (row, item) {
            (
                Row::User {
                    ix,
                    key,
                    open,
                    part,
                    last,
                },
                Item::User {
                    images,
                    at: sent,
                    aside,
                    ..
                },
            ) => {
                let full = match live.and_then(|l| l.items.get(ix)) {
                    Some(Item::User { text, .. }) => text.as_str(),
                    _ => "",
                };
                let Some(message) = view.upgrade().map(|v| v.read(cx).said(ix, &key, cx)) else {
                    return div().into_any_element();
                };
                let said = message.words(full);
                let own = message.own();
                let (consult, restated) = (message.consult.as_ref(), message.restated);
                let consulting = consult.map(|c| {
                    let ws = at.workspace.read(cx);
                    let name = |k: &orch::Consultant| {
                        let models = ws.models_for(&k.agent);
                        let name = models
                            .iter()
                            .find(|m| crate::composer::same_model(&k.model, &m.id))
                            .map(|m| m.name.clone())
                            .unwrap_or_else(|| k.model.clone());
                        let effort = crate::composer::pickers::effort_name(k.effort);
                        format!("{name} · {effort}")
                    };
                    let who: Vec<String> = c.consultants.iter().map(name).collect();
                    let models = who.join(", ");
                    let then = if c.implement { "implement" } else { "report" };
                    let line = match c.style {
                        orch::Style::Advise => {
                            t!("consult-advise", models = models, then = then)
                        }
                        orch::Style::Discuss => {
                            t!("consult-discuss", models = models, then = then)
                        }
                        orch::Style::Arena => match &c.judge {
                            Some(j) => t!(
                                "consult-arena-judged",
                                models = models,
                                judge = name(j),
                                then = then
                            ),
                            None => t!("consult-arena", models = models, then = then),
                        },
                    };
                    (
                        c.consultants
                            .iter()
                            .chain(c.judge.iter())
                            .map(|k| k.agent.clone())
                            .collect::<Vec<_>>(),
                        line,
                    )
                });
                // Videos attached to it (`@path`) play under it. Files sent with it (mentioned
                // after its words, as the composer sends them) are chips under it rather than
                // paths in it: the bubble has the words.
                // Of a thread on another machine they're there: its own item says which it has,
                // and nothing is looked for here.
                let sent_there = at.sent_there(ix, if own { said } else { "" }, cx);
                let (videos, (words, sent_files)) = match own && sent_there.is_none() {
                    true => (
                        message.videos.clone(),
                        trek_core::media::split_attached(said, std::path::Path::exists),
                    ),
                    false => (vec![], (said, vec![])),
                };
                let words = match &sent_there {
                    Some(s) if own => s.words,
                    _ => words,
                };
                let counted = sent_there.as_ref().map(|s| s.message.counted(words));
                let words = counted.as_deref().unwrap_or(words);
                let sent_files: Vec<std::path::PathBuf> = sent_files
                    .into_iter()
                    .filter(|f| !videos.contains(f))
                    .collect();
                // A Trek theme may set the user's words as a line, flush with the answers, after
                // a mark of its own, rather than in a bubble.
                let look = crate::themes::look(cx);
                let line = !look.user_bubble;
                let user_mark = look.user_mark.clone();
                // A study session's first message shows what the learner asked for and what came
                // with it, not the instructions Trek wrote the tutor.
                let intro = (own && !message.plain)
                    .then(|| trek_core::study::intro(said))
                    .flatten();
                // What a question card sent reads as the card's answer, typeset (its options
                // carry the tutor's maths).
                let card_sent = (own && !message.plain && intro.is_none())
                    .then(|| trek_core::study::submission(&said::one_break_each(words)))
                    .flatten();
                let long = intro.is_none()
                    && card_sent.is_none()
                    && (words.len() > 700 || words.lines().nth(10).is_some());
                let has_text = !words.trim().is_empty() || intro.is_some();
                // Folded, only its first lines are laid out; open and very long, only the parts
                // in view, each in a row of its own.
                let whole = part == 0 && last;
                let (text, goes_on) = match (long, open, whole) {
                    (true, false, _) => (said::one_break_each(said::first_part(words)), false),
                    (_, _, true) => (said::one_break_each(words), false),
                    _ => said::message_part(words, message.cuts(full), part),
                };
                // The ids of a part's own elements; the first's are the message's.
                let nth = |id: &'static str| match part {
                    0 => ElementId::from((id, ix)),
                    _ => ElementId::NamedInteger(
                        format!("{id}-part").into(),
                        ((ix as u64) << 20) | part as u64,
                    ),
                };
                // Selectable as the answers are, in one selection with them.
                let user_text = gpui_kit::base::SelectableText::new(nth("user-text-run"), text)
                    .continues(goes_on)
                    .selection_color(cx.theme().selection);
                let found = view.upgrade().and_then(|v| v.read(cx).found);
                let user_text = match found.filter(|(row, _)| *row == row_ix) {
                    Some((row, at)) => {
                        let view = view.clone();
                        user_text.on_placed(at, move |down, cx| {
                            cx.defer(move |cx| {
                                _ = view.update(cx, |this, cx| this.show_found(row, down, cx));
                            });
                        })
                    }
                    None => user_text,
                };
                let fold = |id: &'static str| {
                    let (view, key) = (view.clone(), key.clone());
                    let label = match open {
                        true => t!("sidebar-show-less"),
                        false => t!("settings-keys-show-all"),
                    };
                    div()
                        .id((id, ix))
                        .role(Role::Button)
                        .aria_label(label.clone())
                        .test_support()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        .cursor_pointer()
                        .hover(|s| s.text_color(theme.foreground))
                        .child(label)
                        .on_click(move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| this.toggle_message(ix, &key, cx));
                        })
                };
                // The message as it was sent, read when it's copied or edited: a long one isn't
                // copied for every frame that draws its buttons.
                let as_sent = {
                    let (ws, thread, item) = (at.workspace.clone(), at.thread.clone(), key.clone());
                    move |cx: &App| {
                        let items = &ws.read(cx).live.get(&thread)?.items;
                        match items.get(items.position(&item)?)? {
                            Item::User { text, .. } => Some(text.clone()),
                            _ => None,
                        }
                    }
                };
                let rewinding = asking
                    .as_ref()
                    .is_some_and(|(a, ask)| *a == *key && *ask == Ask::Rewind);
                let busy = at.busy;
                let (ws, thread, scope, item) = (
                    at.workspace.clone(),
                    at.thread.clone(),
                    at.scope.clone(),
                    key.to_string(),
                );
                let edit = {
                    let (ws, thread, scope, item, as_sent) = (
                        ws.clone(),
                        thread.clone(),
                        scope.clone(),
                        item.clone(),
                        as_sent.clone(),
                    );
                    let images: Vec<std::path::PathBuf> =
                        images.iter().map(std::path::PathBuf::from).collect();
                    let there = sent_there
                        .as_ref()
                        .map(|s| (s.there.clone(), s.message.pictures.clone()));
                    action(
                        ("edit-user", ix),
                        Icon::new(crate::assets::Lucide::Pencil),
                        if busy {
                            t!("message-edit-running").into()
                        } else {
                            with_files(t!("message-edit"), Some(ix))
                        },
                    )
                    .disabled(busy)
                    .on_click(move |_, window, cx| {
                        let Some(sent) = as_sent(cx) else {
                            return;
                        };
                        // What Muse or another thread's agent wrote goes back as words for the
                        // user to send.
                        let text = trek_core::queue::to_compose(&sent);
                        let (thread, scope, item, mut images) =
                            (thread.clone(), scope.clone(), item.clone(), images.clone());
                        // On another machine, its pictures come along from their copies here.
                        if let Some((there, pictures)) = &there {
                            let missing;
                            (images, missing) = crate::there::for_composer(there, pictures, cx);
                            if let Some(missing) = missing {
                                crate::toast::push(window, missing, cx);
                            }
                        }
                        ws.update(cx, |_, cx| {
                            cx.emit(WorkspaceEvent::ComposeIn {
                                scope,
                                thread,
                                text,
                                images,
                                edit: Some(item),
                            })
                        });
                    })
                };
                let rewind = confirm_popover(
                    ("rewind-pop", ix),
                    Anchor::BottomRight,
                    Ask::Rewind,
                    &item,
                    rewinding,
                    action(
                        ("rewind-user", ix),
                        // Not Undo's arrow: rewinding takes back this message and all after it.
                        Icon::new(crate::assets::Lucide::RotateCcwClock),
                        if busy {
                            t!("message-rewind-running").into()
                        } else {
                            with_files(t!("message-rewind"), Some(ix))
                        },
                    )
                    .disabled(busy),
                );
                let fork = action(
                    ("fork-user", ix),
                    Icon::new(crate::assets::Lucide::GitFork),
                    t!("message-fork").into(),
                )
                .on_click(move |_, _, cx| {
                    let (thread, scope, item) = (thread.clone(), scope.clone(), item.clone());
                    ws.update(cx, |ws, cx| {
                        _ = ws.fork_thread(&thread, ForkAt::Before(item), &scope, cx)
                    });
                });
                // Time sent and the message's actions, shown while the pointer is over it.
                let meta = h_flex()
                    .h(px(20.))
                    .gap(px(6.))
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .when(!rewinding, |el| {
                        el.invisible().group_hover("user-msg", |s| s.visible())
                    })
                    .children(sent.filter(|_| at.around.is_none()).map(crate::time::clock))
                    // A command Trek answered or an answer to the agent's question isn't somewhere
                    // to go back to: it only gets copy.
                    .child(
                        h_flex()
                            .gap(px(2.))
                            .when(!aside && at.scope != Scope::Design, |el| {
                                el.child(edit).child(rewind).child(fork)
                            })
                            .child(
                                Button::new(("copy-user", ix))
                                    .ghost()
                                    .xsmall()
                                    .map(control_button)
                                    .icon(Icon::new(IconName::Copy).text_color(muted))
                                    .tooltip(t!("message-copy"))
                                    .on_click(move |_, window, cx| {
                                        // All of it, files and all, however much is on show.
                                        let Some(sent) = as_sent(cx) else {
                                            return;
                                        };
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            said::copied(&sent),
                                        ));
                                        crate::toast::push(window, t!("connections-copied"), cx);
                                    }),
                            ),
                    );
                // On a board it's only Copy, on the line that says which frame it was for.
                let (beside, meta) = match &at.around {
                    Some(_) => (Some(meta), None),
                    None => (None, Some(meta)),
                };
                // What stands over the words is on the first part's row, what stands under them
                // on the last's.
                let first = part == 0;
                column(
                    div().w_full().child(
                        v_flex()
                            .id(nth("user-msg"))
                            // A screen reader reads each message as a group named for who sent it.
                            .role(Role::Group)
                            .aria_label(match &message.thread {
                                Some(name) => t!("composer-queued-from", name = name),
                                None if own => t!("message-from-you"),
                                None => "Muse".to_string(),
                            })
                            .test_support()
                            .w_full()
                            .group("user-msg")
                            .map(|el| {
                                if line {
                                    el.items_start()
                                } else {
                                    el.items_end()
                                }
                            })
                            .when(first, |el| el.pt_4())
                            .gap(px(4.))
                            .children(at.around.as_ref().filter(|_| first).map(|a| {
                                h_flex()
                                    .max_w_full()
                                    .gap(px(space::S))
                                    .children(beside)
                                    .children((a.over)(&key, sent, cx))
                            }))
                            .when(first && !own, |el| match &message.thread {
                                // As a row of the queue names its sender.
                                Some(name) => el.child(div().text_size(px(text::LABEL)).child(
                                    crate::composer::sender_label(
                                        ("message-from", ix),
                                        name,
                                        muted,
                                    ),
                                )),
                                None => {
                                    el.child(crate::bots::from_muse(at.workspace.read(cx), ix, cx))
                                }
                            })
                            .map(|el| match &sent_there {
                                Some(s) => el.when(first && !s.message.pictures.is_empty(), |el| {
                                    el.child(crate::there::Pictures {
                                        there: s.there.clone(),
                                        ix,
                                        pictures: s.message.pictures.clone(),
                                    })
                                }),
                                None => el.when(first && !images.is_empty(), |el| {
                                    // A click previews them here, from that one.
                                    let all: Vec<std::path::PathBuf> =
                                        images.iter().map(std::path::PathBuf::from).collect();
                                    el.child(h_flex().gap_2().flex_wrap().justify_end().children(
                                        all.iter().enumerate().map(|(i, path)| {
                                            crate::image_preview::message_tile(
                                                ix * 100 + i,
                                                path,
                                                &all,
                                                i,
                                                cx,
                                            )
                                        }),
                                    ))
                                }),
                            })
                            .when(first && !message.quotes.is_empty(), |el| {
                                el.child(h_flex().gap(px(6.)).flex_wrap().justify_end().children(
                                    message.quotes.iter().enumerate().map(|(i, quote)| {
                                        crate::quotes::chip(
                                            ("sent-quote", ix * 1000 + i),
                                            quote,
                                            None,
                                            cx,
                                        )
                                    }),
                                ))
                            })
                            .when(has_text, |el| {
                                el.child(
                                    v_flex()
                                        .map(|el| {
                                            if line {
                                                el.max_w_full()
                                                    .when(first, |el| el.pt(px(2.)))
                                                    .when(last, |el| el.pb(px(2.)))
                                            } else {
                                                let corner = px(fluent::surface(radius::CARD));
                                                el.max_w(relative(0.78))
                                                    // Its parts are one bubble: as wide as each
                                                    // other, whatever their lines are.
                                                    .when(!whole, |el| el.w_full())
                                                    .px(px(look::PAD))
                                                    .when(first, |el| {
                                                        el.pt(px(look::PAD_Y)).rounded_t(corner)
                                                    })
                                                    .when(last, |el| {
                                                        el.pb(px(look::PAD_Y)).rounded_b(corner)
                                                    })
                                                    .bg(theme.secondary)
                                            }
                                        })
                                        .gap_1()
                                        .when(fluent::WINDOWS && !line, |el| {
                                            el.border_x_1()
                                                .when(first, |el| el.border_t_1())
                                                .when(last, |el| el.border_b_1())
                                                .border_color(fluent::stroke(theme.border, cx))
                                        })
                                        .text_size(text_size)
                                        .line_height(relative(MESSAGE_LINE))
                                        // A Trek theme's conversation font, as the answers have.
                                        .when_some(crate::themes::conversation_font(cx), |el, f| {
                                            el.font_family(f)
                                        })
                                        // Far from its end, a very long one folds from its top too.
                                        .when(first && !last, |el| el.child(fold("user-less")))
                                        .map(|el| match (&intro, &card_sent) {
                                            (Some(intro), _) => {
                                                el.child(crate::study::intro_bubble(intro, cx))
                                            }
                                            (None, Some(sent)) => {
                                                el.child(crate::study::submission_bubble(
                                                    sent, ix, text_size, cx,
                                                ))
                                            }
                                            (None, None) => el.child(
                                                h_flex()
                                                    .items_start()
                                                    .gap(px(8.))
                                                    .when_some(user_mark.clone(), |el, mark| {
                                                        el.child(
                                                            div()
                                                                .flex_none()
                                                                .text_color(palette::accent(cx))
                                                                .font_weight(FontWeight::SEMIBOLD)
                                                                .when(!first, |el| el.invisible())
                                                                .child(mark),
                                                        )
                                                    })
                                                    .child(
                                                        div()
                                                            .id(nth("user-text"))
                                                            .test_support()
                                                            .flex_1()
                                                            .min_w_0()
                                                            // Cut by height, not by a line
                                                            // clamp: clamped, the paragraphs
                                                            // past the clamp's lines were
                                                            // still drawn, each as one line
                                                            // that ran off the bubble's edge.
                                                            .when(long && !open, |el| {
                                                                el.max_h(at.line * CLAMPED_LINES)
                                                                    .overflow_hidden()
                                                            })
                                                            .child(user_text),
                                                    ),
                                            ),
                                        })
                                        .when(long && last, |el| el.child(fold("user-more"))),
                                )
                            })
                            .when(last && !sent_files.is_empty(), |el| {
                                el.child(
                                    h_flex()
                                        .max_w(relative(0.78))
                                        .gap(px(6.))
                                        .flex_wrap()
                                        .justify_end()
                                        .children(sent_files.into_iter().enumerate().map(
                                            |(i, f)| {
                                                crate::attachments::sent_file_chip(
                                                    ("user-file", ix * 100 + i),
                                                    &f,
                                                    cx,
                                                )
                                            },
                                        )),
                                )
                            })
                            .when(last && !videos.is_empty(), |el| {
                                el.child(crate::video::AttachedVideos { paths: videos, ix })
                            })
                            .when_some(sent_there.filter(|_| last), |el, sent| {
                                el.children(sent.element(ix, cx))
                            })
                            .when_some(consulting.filter(|_| last), |el, (agents, line)| {
                                el.child(
                                    h_flex()
                                        .id(("consulting", ix))
                                        .test_support()
                                        .gap(px(6.))
                                        .max_w(relative(0.78))
                                        .text_size(px(text::LABEL))
                                        .text_color(muted)
                                        .child(h_flex().children(
                                            agents.iter().take(4).enumerate().map(|(i, a)| {
                                                div()
                                                    .when(i > 0, |el| el.ml(px(-4.)))
                                                    .child(crate::ui::agent_logo(a, px(13.), cx))
                                            }),
                                        ))
                                        .child(div().min_w_0().truncate().child(line)),
                                )
                            })
                            .when(last && restated, |el| {
                                el.child(
                                    h_flex()
                                        .id(("restating", ix))
                                        .test_support()
                                        .gap(px(6.))
                                        .text_size(px(text::LABEL))
                                        .text_color(muted)
                                        .child(
                                            Icon::new(crate::assets::Lucide::MessageSquareQuote)
                                                .xsmall(),
                                        )
                                        .child(t!("message-restate")),
                                )
                            })
                            .children(meta.filter(|_| last)),
                    ),
                )
                .into_any_element()
            }
            (
                Row::TurnEnd { ix },
                Item::TurnEnd {
                    at: finished,
                    took_secs,
                },
            ) => {
                if let Some(around) = &at.around {
                    let item = live.and_then(|l| l.items.id_at(ix)).unwrap_or_default();
                    let came = (around.end)(item, cx);
                    return column(div().w_full().pb(px(space::S)).children(came))
                        .into_any_element();
                }
                let (workspace, thread) = (at.workspace.clone(), at.thread.clone());
                // In a study session, an answer worth keeping goes to the learner's notebook.
                let save_note = at.study.then(|| {
                    let (workspace, thread) = (workspace.clone(), thread.clone());
                    Button::new(("save-to-notebook", ix))
                        .ghost()
                        .xsmall()
                        .map(control_button)
                        .icon(Icon::new(crate::assets::Lucide::Bookmark).text_color(muted))
                        .tooltip(t!("answer-save-note"))
                        .on_click(move |_, _, cx| {
                            let text = workspace
                                .read(cx)
                                .live
                                .get(&thread)
                                .map(|l| Self::response_text(&l.items, ix))
                                .unwrap_or_default();
                            if !text.trim().is_empty() {
                                workspace
                                    .update(cx, |ws, cx| ws.save_to_notebook(&thread, &text, cx));
                            }
                        })
                });
                let items = live.map(|l| &l.items[..]).unwrap_or_default();
                let from = items[..ix.min(items.len())]
                    .iter()
                    .rposition(trek_core::rewind::ends_turn)
                    .map_or(0, |b| b + 1);
                let turn = &items[from.min(ix)..ix.min(items.len())];
                // Did the turn run the project's verification CLI, and did its last run pass?
                let verdict = match at.there(ix, cx) {
                    // On another machine, it says.
                    Some(there) => live.and_then(|l| l.machine.verified.get(&there.item).cloned()),
                    None => at
                        .verify_probe
                        .as_ref()
                        .and_then(|p| trek_core::verification::verdict(turn, p)),
                };
                let verified = verdict.map(|v| {
                    let color = if v.passed {
                        palette::emerald(cx)
                    } else {
                        palette::red(cx)
                    };
                    let tip = format!(
                        "{}\n{}",
                        if v.passed {
                            t!("verify-passed", count = v.commands.len())
                        } else {
                            t!("verify-failed")
                        },
                        v.commands
                            .iter()
                            .rev()
                            .take(3)
                            .map(|c| format!("$ {}", orch::preview(c, 90)))
                            .collect::<Vec<_>>()
                            .join("\n")
                    );
                    h_flex()
                        .id((
                            if v.passed {
                                "verified"
                            } else {
                                "verify-failed"
                            },
                            ix,
                        ))
                        .test_support()
                        .gap(px(4.))
                        .text_color(color)
                        .child(
                            Icon::new(if v.passed {
                                crate::assets::Lucide::BadgeCheck
                            } else {
                                crate::assets::Lucide::TriangleAlert
                            })
                            .xsmall(),
                        )
                        .child(if v.passed {
                            t!("verify-passed-label")
                        } else {
                            t!("verify-failed-label")
                        })
                        .tip(tip.clone())
                });
                // The agent said back what it was asked: the user confirms or corrects it.
                let restated = trek_core::restate::asked_in_turn(items, ix);
                let confirm = (restated && at.last_end == Some(ix) && !at.busy).then(|| {
                    let (ws, ws2, thread, thread2, scope) = (
                        at.workspace.clone(),
                        at.workspace.clone(),
                        at.thread.clone(),
                        at.thread.clone(),
                        at.scope.clone(),
                    );
                    h_flex()
                        .id(("restate-check", ix))
                        .test_support()
                        .pt(px(6.))
                        .pb(px(4.))
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w_0()
                                .pr(px(4.))
                                .text_size(px(text::BODY))
                                .text_color(muted)
                                .child(t!("restate-ask")),
                        )
                        .child(
                            Button::new(("restate-yes", ix))
                                .small()
                                .map(|b| go_button(b, false, cx))
                                .label(t!("restate-yes"))
                                .on_click(move |_, _, cx| {
                                    let thread = thread2.clone();
                                    ws2.update(cx, |ws, cx| ws.go_ahead(&thread, cx));
                                }),
                        )
                        .child(
                            Button::new(("restate-no", ix))
                                .small()
                                .ghost()
                                .map(control_button)
                                .label(t!("restate-no"))
                                .on_click(move |_, _, cx| {
                                    let (scope, thread) = (scope.clone(), thread.clone());
                                    ws.update(cx, |_, cx| {
                                        cx.emit(WorkspaceEvent::CorrectRestatement {
                                            scope,
                                            thread,
                                        })
                                    });
                                }),
                        )
                });
                let card = changes.map(|c| {
                    let end = live
                        .and_then(|l| l.items.id_at(ix))
                        .unwrap_or_default()
                        .to_string();
                    // The card's "Show N more" is an expanded key like the rows'.
                    let more_key = format!("changes:{end}:more");
                    let shown_all = view
                        .upgrade()
                        .is_some_and(|v| v.read(cx).expanded.contains(&more_key));
                    let show_more = {
                        let (view, more_key) = (view.clone(), more_key.clone());
                        std::rc::Rc::new(move |all: bool, cx: &mut App| {
                            let _ = view.update(cx, |this, cx| {
                                match all {
                                    true => this.expanded.insert(more_key.clone()),
                                    false => this.expanded.remove(&more_key),
                                };
                                this.expanded_gen += 1;
                                this.scroller.update(cx, |s, cx| {
                                    _ = s.remeasure_items(row_ix..row_ix + 1, cx)
                                });
                                cx.notify();
                            });
                        }) as std::rc::Rc<dyn Fn(bool, &mut App)>
                    };
                    // The diff shows in the Git tool, which only the main window has; another
                    // machine is asked for it.
                    let elsewhere = crate::machines::is_remote(&at.thread);
                    let view_diff = (c.counted == trek_core::changes::Counted::Checkpoints
                        && at.scope.in_main_window())
                    .then(|| {
                        let (ws, thread, end) =
                            (at.workspace.clone(), at.thread.clone(), end.clone());
                        std::rc::Rc::new(
                            move |path: Option<String>, _: &mut Window, cx: &mut App| {
                                let (thread, end) = (thread.clone(), end.clone());
                                ws.update(cx, |_, cx| {
                                    cx.emit(WorkspaceEvent::ShowTurnDiff { thread, end, path })
                                });
                            },
                        )
                            as std::rc::Rc<dyn Fn(Option<String>, &mut Window, &mut App)>
                    });
                    // Undo asks the same confirmation the turn-end controls do; its popover
                    // opens on the row's undo button.
                    let undo = (!at.busy
                        && live.is_some_and(|l| {
                            trek_core::rewind::turn_start(&l.items, ix).is_some()
                        }))
                    .then(|| {
                        let (view, end) = (view.clone(), end.clone());
                        std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                            let _ = view.update(cx, |this, cx| {
                                this.open_confirm(Ask::Undo, end.clone(), cx)
                            });
                        }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
                    });
                    let root = c.root.clone();
                    let actions = crate::changes_card::Actions {
                        view_diff,
                        reveal: (!elsewhere).then(|| {
                            std::rc::Rc::new(
                                move |f: &trek_core::changes::FileChange,
                                      _: &mut Window,
                                      cx: &mut App| {
                                    let path = root.join(&f.path);
                                    match path.exists() {
                                        true => cx.reveal_path(&path),
                                        false => {
                                            if let Some(dir) = path.parent().filter(|d| d.is_dir())
                                            {
                                                cx.open_with_system(dir);
                                            }
                                        }
                                    }
                                },
                            )
                                as std::rc::Rc<
                                    dyn Fn(&trek_core::changes::FileChange, &mut Window, &mut App),
                                >
                        }),
                        undo,
                        show_more,
                    };
                    crate::changes_card::card(ix, &c, shown_all, actions, cx)
                });
                // Read the answer aloud with the system's voice (where it has one); Stop while
                // it's being read.
                let read_aloud = crate::speech::available(cx).then(|| {
                    let (ws, thread) = (at.workspace.clone(), at.thread.clone());
                    let on = crate::speech::is_playing(&thread, ix, cx);
                    Button::new(("read-aloud", ix))
                        .ghost()
                        .xsmall()
                        .map(control_button)
                        .icon(
                            Icon::new(if on {
                                crate::assets::Lucide::Square
                            } else {
                                crate::assets::Lucide::Volume2
                            })
                            .text_color(muted),
                        )
                        .tooltip(if on {
                            t!("answer-read-stop")
                        } else {
                            t!("answer-read-aloud")
                        })
                        .on_click(move |_, window, cx| {
                            let text = ws
                                .read(cx)
                                .live
                                .get(&thread)
                                .map(|l| Self::response_text(&l.items, ix))
                                .unwrap_or_default();
                            crate::speech::toggle(&thread, ix, &text, window, cx);
                        })
                });
                column(
                    v_flex().children(card).children(confirm).child(
                        h_flex()
                            .group("turn-end")
                            .pt(px(2.))
                            .pb(px(8.))
                            .gap(px(6.))
                            .text_size(to_rems(text::META))
                            .text_color(muted)
                            .child(
                                Button::new(("copy-turn", ix))
                                    .ghost()
                                    .xsmall()
                                    .map(control_button)
                                    .icon(Icon::new(IconName::Copy).text_color(muted))
                                    .tooltip(t!("answer-copy"))
                                    .on_click(move |_, window, cx| {
                                        let text = workspace
                                            .read(cx)
                                            .live
                                            .get(&thread)
                                            .map(|l| Self::response_text(&l.items, ix))
                                            .unwrap_or_default();
                                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                                        crate::toast::push(window, t!("connections-copied"), cx);
                                    }),
                            )
                            .when_some(read_aloud, |el, b| el.child(b))
                            .children(save_note)
                            .child(crate::time::clock(finished))
                            .when(took_secs >= 1, |el| {
                                el.child(
                                    div()
                                        .text_color(muted)
                                        .child(format!("· {}", crate::time::took(took_secs))),
                                )
                            })
                            .children(verified)
                            .child(turn_actions(ix)),
                    ),
                )
                .into_any_element()
            }
            (
                Row::Assistant {
                    ix, part: 0, last, ..
                },
                _,
            ) => match md {
                Some(md) => column(
                    div().pt_2().when(last, |el| el.pb_2()).child(
                        div().id(("answer-text", ix)).test_support().child(
                            crate::md::answer(
                                &md,
                                at.place(ix, cx),
                                at.folder,
                                text_size,
                                last && at.streaming == Some(ix),
                                reply_at(&at.workspace, &at.thread, at.cwd.clone(), ix),
                                cx,
                            )
                            .motion(crate::md::streaming()),
                        ),
                    ),
                )
                .id(("answer", ix))
                .role(Role::Group)
                .aria_label(at.agent.display_name())
                .test_support()
                .into_any_element(),
                None => div().into_any_element(),
            },
            // A long answer's later parts follow on as its next blocks would: a paragraph's gap
            // above, the answer's padding below the last.
            (Row::Assistant { ix, part, last, .. }, _) => match md {
                Some(md) => column(
                    div()
                        .pt(crate::md::Metrics::at(text_size).paragraph_gap)
                        .when(last, |el| el.pb_2())
                        .child(
                            crate::md::answer(
                                &md,
                                at.place(ix, cx),
                                at.folder,
                                text_size,
                                last && at.streaming == Some(ix),
                                reply_at(&at.workspace, &at.thread, at.cwd.clone(), ix),
                                cx,
                            )
                            .motion(crate::md::streaming()),
                        ),
                )
                .id(ElementId::NamedInteger(
                    "answer-part".into(),
                    ((ix as u64) << 20) | part as u64,
                ))
                .test_support()
                .into_any_element(),
                None => div().into_any_element(),
            },
            (
                Row::Reasoning {
                    ix, toggles, open, ..
                },
                _,
            ) => column(
                v_flex()
                    .py_1()
                    .child(
                        h_flex()
                            .id(("reasoning", ix))
                            .test_support()
                            .gap_1()
                            .text_size(to_rems(text::LABEL))
                            .text_color(theme.muted_foreground)
                            .cursor_pointer()
                            .child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .xsmall(),
                            )
                            .child(div().child(t!("thought-title")))
                            .on_click(toggle(toggles)),
                    )
                    .when_some(md.filter(|_| open), |el, md| {
                        el.child(
                            div()
                                .ml_2()
                                .pl_3()
                                .py_1()
                                .border_l_2()
                                .border_color(theme.border)
                                .child(crate::md::thought(
                                    &md,
                                    at.place(ix, cx),
                                    at.folder,
                                    text_size * 0.93,
                                    cx,
                                )),
                        )
                    }),
            )
            .into_any_element(),
            (
                Row::ToolGroup {
                    ix,
                    key,
                    summary,
                    trouble,
                    kind,
                    running,
                    open,
                    ..
                },
                _,
            ) => column(Self::closed_group(
                ClosedGroup {
                    ix,
                    key,
                    summary,
                    trouble,
                    kind,
                    running,
                    open,
                },
                children,
                view,
                row_ix,
                cx,
            ))
            .into_any_element(),
            (
                Row::Tool {
                    ix,
                    key,
                    open,
                    activity,
                },
                Item::Tool {
                    id: tool_id,
                    title,
                    detail,
                    output,
                    status,
                },
            ) => {
                let lines = live
                    .and_then(|l| l.lines.get(&tool_id))
                    .copied()
                    .filter(|_| !status.fell_short());
                let (row, watched) = Self::tool_row(
                    ToolRow {
                        ix,
                        key,
                        open,
                        activity: activity.map(|a| a.shown().into_owned().into()),
                        title,
                        detail,
                        output,
                        status,
                        lines,
                        there: at.there(ix, cx).and_then(|there| {
                            let watch = live?.machine.watched.get(&tool_id)?.clone();
                            Some((there, watch))
                        }),
                        elsewhere: crate::machines::is_remote(&at.thread),
                        note: tool_id.starts_with(crate::workspace::carry::ROW),
                        cut,
                    },
                    view,
                    row_ix,
                    cx,
                );
                match watched {
                    Some(video) => column(row.child(video)).into_any_element(),
                    // In line with the linked threads' rows, which it stands among.
                    None if tool_id.starts_with(crate::workspace::carry::ROW) => {
                        column(div().child(row.mx(px(-8.)))).into_any_element()
                    }
                    None => row.into_any_element(),
                }
            }
            (
                Row::SubAgent { ix, key, open },
                Item::Tool {
                    id: row_id,
                    detail,
                    output,
                    status,
                    ..
                },
            ) => {
                let ws = at.workspace.read(cx);
                let sub =
                    SubAgentRow::read(ws, &at.thread, &at.agent, &row_id, &detail, &output, status);
                let finished = !sub.state.live();
                let has_result =
                    finished && !output.trim().is_empty() && sub.state != TaskState::Failed;
                // Open, it shows what it's doing while it works, and its answer once it's done.
                let expandable = has_result || sub.activity.is_some();
                let dot = match sub.state {
                    TaskState::Running => palette::working(cx),
                    TaskState::NeedsYou => palette::needs_you(cx),
                    TaskState::Done => palette::emerald(cx),
                    TaskState::Failed => palette::red(cx),
                    TaskState::Cancelled => muted.opacity(0.7),
                };
                // While it works its time counts, and what it's doing moves on.
                if sub.state.live() {
                    at.redraw_every(if open && sub.activity.is_some() {
                        FOLLOWS
                    } else {
                        GLANCES
                    });
                }
                let breathes = sub.state == TaskState::Running && at.pulse;
                let logo = div()
                    .relative()
                    .flex_none()
                    .size(px(22.))
                    .child(match &sub.agent {
                        Some(a) => crate::ui::agent_logo(a, px(22.), cx),
                        None => Icon::new(crate::assets::Lucide::Users)
                            .size(px(18.))
                            .text_color(muted)
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .absolute()
                            .right(px(-2.))
                            .bottom(px(-2.))
                            .size(px(9.))
                            .child(state_dot(dot, theme.background, breathes, at.clock)),
                    );
                // Steering it from here: Stop while it works (Trek's own, or the agent's where its
                // agent lets Trek), and a message for the agent's own where its agent takes one.
                let control = trek_agents::SubAgentControl::of(&at.agent);
                // On another machine, its session is there: steered through it, where it serves
                // that (`sub_agent_view`) and can be reached.
                let session = if crate::machines::is_remote(&at.thread) {
                    ws.machines.reachable_row(&at.thread).is_some()
                        && ws
                            .machines
                            .serves(&at.thread, trek_remote::feature::SUB_AGENT_VIEW)
                } else {
                    ws.live
                        .get(&at.thread)
                        .is_some_and(|l| l.commands.is_some())
                };
                let in_background = ws.live.get(&at.thread).is_some_and(|l| {
                    l.background_agents().any(|b| {
                        b.task.call.as_deref() == Some(row_id.as_str()) && b.task.stoppable
                    })
                });
                let stoppable = sub.state.live()
                    && sub.continued.is_none()
                    && (sub.child.is_some() || session && (control.stop || in_background));
                let messageable = sub.child.is_none()
                    && sub.continued.is_none()
                    && sub.state == TaskState::Running
                    && session
                    && control.message;
                let stop = stoppable.then(|| {
                    let ws = at.workspace.clone();
                    let (thread, row) = (at.thread.clone(), row_id.clone());
                    Button::new(("subagent-stop", ix))
                        .ghost()
                        .xsmall()
                        .map(control_button)
                        .icon(Icon::new(crate::assets::Lucide::Square).text_color(muted))
                        .tooltip(t!("sub-agent-stop"))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            ws.update(cx, |ws, cx| {
                                if let Err(why) = ws.stop_sub_agent(&thread, &row, cx) {
                                    cx.emit(WorkspaceEvent::Toast {
                                        message: why.shown().into_owned(),
                                        undo: None,
                                    });
                                }
                            });
                        })
                });
                let message = messageable.then(|| {
                    let (view, row) = (view.clone(), row_id.clone());
                    Button::new(("subagent-message", ix))
                        .ghost()
                        .xsmall()
                        .map(control_button)
                        .icon(Icon::new(crate::assets::Lucide::MessageSquare).text_color(muted))
                        .tooltip(t!("sub-agent-message"))
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            let row = row.clone();
                            let _ = view.update(cx, |this, cx| {
                                this.toggle_sub_message(ix, row, window, cx)
                            });
                        })
                });
                let field = view
                    .upgrade()
                    .and_then(|v| {
                        v.read(cx)
                            .sub_message
                            .as_ref()
                            .filter(|(at, ..)| *at == ix)
                            .map(|(_, _, f, _)| f.clone())
                    })
                    .filter(|_| messageable);
                // An earlier run's row takes the user to where it works now.
                let onward = sub.continued.clone().map(|row| {
                    let (ws, thread) = (at.workspace.clone(), at.thread.clone());
                    Button::new(("subagent-onward", ix))
                        .ghost()
                        .xsmall()
                        .map(control_button)
                        .icon(Icon::new(crate::assets::Lucide::ArrowDown).text_color(muted))
                        .tooltip(t!("sub-agent-onward"))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            ws.update(cx, |ws, cx| ws.reveal_sub_agent(&thread, &row, cx));
                        })
                });
                let opener = sub.child.clone().map(|child| {
                    let ws = at.workspace.clone();
                    Button::new(("subagent-open", ix))
                        .ghost()
                        .xsmall()
                        .map(control_button)
                        .icon(
                            Icon::new(crate::assets::Lucide::SquareArrowOutUpRight)
                                .text_color(muted),
                        )
                        .tooltip(t!("sub-agent-open-window"))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            crate::thread_window::open(ws.clone(), &child, cx);
                        })
                });
                let chevron = expandable.then(|| {
                    Icon::new(if open {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .xsmall()
                    .text_color(muted)
                });
                let activity = sub
                    .activity
                    .clone()
                    .filter(|_| open)
                    .map(|g| g.element(at.clock, !at.pulse, cx));
                let preview = (has_result && !open).then(|| orch::plain_preview(&output, 240));
                column(
                    v_flex()
                        .py(px(4.))
                        .child(
                            h_flex()
                                .id(("subagent", ix))
                                .test_support()
                                .gap(px(8.))
                                .px(px(8.))
                                .py(px(6.))
                                .mx(px(-8.))
                                .rounded(px(fluent::control(radius::BUTTON)))
                                .when(expandable, |el| {
                                    el.cursor_pointer()
                                        .hover(|s| s.bg(theme.list_hover))
                                        .on_click(toggle(key.clone()))
                                })
                                .child(logo)
                                .child(
                                    v_flex()
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            div()
                                                .text_size(px(text::TITLE))
                                                .font_medium()
                                                .truncate()
                                                .child(sub.label.shown().into_owned()),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(text::BODY))
                                                .text_color(muted)
                                                .truncate()
                                                .child(sub.detail.shown().into_owned()),
                                        ),
                                )
                                .when_some(sub.elapsed, |el, d| {
                                    el.child(
                                        div()
                                            .flex_none()
                                            .text_size(to_rems(text::META))
                                            .text_color(muted)
                                            .child(crate::time::elapsed(d)),
                                    )
                                })
                                .children(stop)
                                .children(message)
                                .children(onward)
                                .children(opener)
                                .children(chevron),
                        )
                        .when_some(field, |el, f| {
                            el.child(
                                div()
                                    .id(("subagent-message-field", ix))
                                    .test_support()
                                    .pl(px(32.))
                                    .pr(px(28.)) // scale: ok, clear of the row's button
                                    .pb(px(4.))
                                    .child(Input::new(&f).small().when(fluent::WINDOWS, |i| {
                                        i.rounded(px(fluent::CONTROL_RADIUS))
                                    })),
                            )
                        })
                        .when_some(activity, |el, a| {
                            el.child(
                                div()
                                    .id(("subagent-activity", ix))
                                    .test_support()
                                    .pl(px(32.))
                                    .pr(px(28.)) // scale: ok, clear of the row's button
                                    .pb(px(2.))
                                    .child(a),
                            )
                        })
                        .when_some(preview, |el, p| {
                            el.child(
                                div()
                                    .pl(px(32.))
                                    .pr(px(28.)) // scale: ok, clear of the row's button
                                    .pb(px(2.))
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.45))
                                    .text_color(muted)
                                    .line_clamp(2)
                                    .child(p),
                            )
                        })
                        .when_some(cut.filter(|_| open && has_result), |el, cut| {
                            el.child(
                                div()
                                    .id(("subagent-cut", ix))
                                    .test_support()
                                    .pl(px(32.))
                                    .pr(px(28.)) // scale: ok, clear of the row's button
                                    .text_size(to_rems(text::META))
                                    .text_color(muted)
                                    .child(cut),
                            )
                        })
                        .when_some(md.filter(|_| open && has_result), |el, md| {
                            el.child(
                                div()
                                    .ml(px(10.)) // scale: ok, the rule stands under the mark's middle
                                    .mt_1()
                                    .pl(px(21.)) // scale: ok, under the words, past the mark
                                    .border_l_1()
                                    .border_color(theme.foreground.opacity(0.07))
                                    .child(crate::md::view(
                                        &md,
                                        at.place(ix, cx),
                                        at.folder,
                                        text_size * 0.93,
                                        cx,
                                    )),
                            )
                        }),
                )
                .into_any_element()
            }
            (Row::Wake { ix, key, open }, Item::User { text, .. }) => column(
                v_flex()
                    .py_1()
                    .child(
                        h_flex()
                            .id(("wake", ix))
                            .test_support()
                            .gap(px(8.))
                            .text_size(px(text::BODY))
                            .text_color(muted)
                            .cursor_pointer()
                            .hover(|s| s.text_color(theme.foreground))
                            .child(Icon::new(crate::assets::Lucide::CornerDownRight).xsmall())
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(orch::wake_summary(&text).shown().into_owned()),
                            )
                            .child(
                                Icon::new(if open {
                                    IconName::ChevronDown
                                } else {
                                    IconName::ChevronRight
                                })
                                .xsmall()
                                .opacity(CHEVRON),
                            )
                            .on_click(toggle(key.clone())),
                    )
                    .when(open, |el| {
                        el.child(
                            div()
                                .id(("wake-text", ix))
                                .mt_1()
                                .ml(px(6.))
                                .pl(px(15.)) // scale: ok, under the words, past the mark
                                .border_l_1()
                                .border_color(theme.foreground.opacity(0.07))
                                .max_h(px(320.))
                                .overflow_y_scroll()
                                .text_size(px(text::BODY))
                                .line_height(relative(1.5))
                                .text_color(muted)
                                .whitespace_normal()
                                .child(text),
                        )
                    }),
            )
            .into_any_element(),
            // Notices are plain text; drop the light markdown the built-in commands use.
            (Row::Notice { ix }, Item::Notice { text }) => {
                // An interrupted turn can be taken back or tried again from here.
                let turn = ends_turn
                    && live.is_some_and(|l| trek_core::rewind::turn_start(&l.items, ix).is_some());
                let setup = notice_fix(text.as_str())
                    // It sets up the machine the thread runs on.
                    .filter(|_| !crate::machines::is_remote(&at.thread))
                    .map(|(label, command)| {
                        let v = view.clone();
                        Button::new(("notice-fix", ix))
                            .small()
                            .outline()
                            .label(label)
                            .on_click(move |_, _, cx| {
                                let _ = v.update(cx, |this, cx| {
                                    this.workspace.update(cx, |_, cx| {
                                        cx.emit(WorkspaceEvent::RunInTerminal {
                                            command: command.into(),
                                            cwd: None,
                                        })
                                    })
                                });
                            })
                    });
                column(
                    h_flex()
                        .group("turn-end")
                        .flex_wrap()
                        .justify_center()
                        .gap(px(6.))
                        .py_1()
                        .text_size(to_rems(text::META))
                        .text_color(theme.muted_foreground)
                        // A long notice wraps, centred, with its button under it, rather than
                        // running off both sides of the transcript (its button out of reach).
                        .child(
                            div()
                                .id(("notice", ix))
                                .min_w_0()
                                .max_w_full()
                                .text_center()
                                .child(text.shown().replace("**", "").replace('`', "")),
                        )
                        .when_some(setup, |el, button| el.child(button))
                        .when(turn, |el| el.child(turn_actions(ix))),
                )
                .into_any_element()
            }
            (Row::Error { ix }, Item::Error { text }) => {
                let turn =
                    live.is_some_and(|l| trek_core::rewind::turn_start(&l.items, ix).is_some());
                let copy_text = text.shown().into_owned();
                let why = match () {
                    _ if trek_agents::opencode_free::limit_reached(&text) => FreeHelp::Limited,
                    _ if trek_agents::opencode_free::nothing_to_start_on(&text) => {
                        FreeHelp::NoModel
                    }
                    _ => FreeHelp::Stopped,
                };
                // The agent's login is gone: the thread's last word offers its sign-in, in place
                // of the line that sends the user to Settings for it.
                let sign_in = (live.is_some_and(|l| l.items.len() == ix + 1)
                    && (at.workspace.read(cx)).sign_in_offered(&at.thread, &at.agent, &text))
                .then(|| at.agent.clone());
                let text = match &sign_in {
                    Some(agent) => crate::workspace::without_hint(&text, &agent.display_name()),
                    None => text.shown().into_owned(),
                };
                let free_help = free_help(ix, turn, why);
                let sign_in = sign_in.map(|agent| {
                    let ws = at.workspace.clone();
                    Button::new(("error-sign-in", ix))
                        .small()
                        .primary()
                        .label(t!("error-sign-in-to", agent = agent.display_name()))
                        .on_click(move |_, _, cx| {
                            ws.update(cx, |ws, cx| ws.sign_in_again(&agent, cx))
                        })
                });
                column(
                    v_flex()
                        .group("turn-end")
                        .my_2()
                        .gap(px(2.))
                        .child(
                            div()
                                .id(("error-text", ix))
                                .test_support()
                                // A long error (a provider's JSON, a stack) scrolls in its box.
                                .max_h(px(ERROR_MAX))
                                .overflow_y_scroll()
                                .px_3()
                                .py_2()
                                .rounded(px(fluent::surface(radius::CARD)))
                                .border_1()
                                .border_color(fluent::stroke(palette::red(cx).opacity(0.5), cx))
                                .bg(if fluent::WINDOWS {
                                    fluent::verdict(fluent::Verdict::Critical, cx).1
                                } else {
                                    palette::red(cx).opacity(0.08)
                                })
                                .text_size(to_rems(text::LABEL))
                                .child(text),
                        )
                        .children(free_help)
                        .child(
                            h_flex()
                                .gap(px(2.))
                                .when_some(sign_in, |el, button| {
                                    el.child(div().pr(px(6.)).child(button))
                                })
                                .child(
                                    Button::new(("copy-error", ix))
                                        .ghost()
                                        .xsmall()
                                        .map(control_button)
                                        .icon(Icon::new(IconName::Copy).text_color(muted))
                                        .tooltip(t!("error-copy"))
                                        .on_click(move |_, window, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                copy_text.to_string(),
                                            ));
                                            crate::toast::push(
                                                window,
                                                t!("connections-copied"),
                                                cx,
                                            );
                                        }),
                                )
                                .when(turn, |el| el.child(turn_actions(ix))),
                        ),
                )
                .into_any_element()
            }
            (
                Row::Limit { ix },
                Item::Limit {
                    text,
                    resets_at,
                    scope,
                },
            ) => {
                let turn =
                    live.is_some_and(|l| trek_core::rewind::turn_start(&l.items, ix).is_some());
                let tone = palette::caution(cx);
                let when = limit_when(&scope, resets_at, at.workspace.read(cx).now());
                let words = SharedString::from(text);
                column(
                    v_flex()
                        .group("turn-end")
                        .my_1()
                        .gap(px(2.))
                        .child(
                            h_flex()
                                .id(("limit-row", ix))
                                .test_support()
                                .min_w_0()
                                .gap(px(8.))
                                .py_1()
                                .text_size(to_rems(text::LABEL))
                                // What the agent said, in its words.
                                .tip(words.clone())
                                .child(
                                    Icon::new(crate::assets::Lucide::Gauge)
                                        .small()
                                        .text_color(tone),
                                )
                                .child(
                                    div()
                                        .flex_none()
                                        .font_medium()
                                        .text_color(tone)
                                        .child(t!("composer-limit-reached")),
                                )
                                .child(div().min_w_0().truncate().text_color(muted).child(when)),
                        )
                        .children(free_help(ix, turn, FreeHelp::Limited))
                        .when(turn, |el| el.child(turn_actions(ix))),
                )
                .into_any_element()
            }
            (
                Row::Handoff { ix },
                Item::Handoff {
                    from,
                    from_model,
                    to,
                    to_model,
                    from_name,
                    to_name,
                },
            ) => {
                let ws = at.workspace.read(cx);
                let side = |agent: &str, model: &Option<String>, name: Option<String>| {
                    let agent = trek_core::AgentId::from_key(agent);
                    // Named when it was written; else by its model, or today's default.
                    let name = name.filter(|n| !n.is_empty()).unwrap_or_else(|| {
                        let models = ws.models_for(&agent);
                        let model = model
                            .as_deref()
                            .map(|m| crate::composer::model_name(&models, m))
                            .or_else(|| ws.default_model_for(&agent).map(|m| m.name));
                        handoff_name(&agent, model.as_deref())
                    });
                    h_flex()
                        .gap(px(6.))
                        .text_color(theme.foreground.opacity(0.8))
                        .child(crate::ui::agent_glyph(&agent, cx))
                        .child(name)
                };
                column(
                    h_flex().justify_center().child(
                        h_flex()
                            .id(("handoff-row", ix))
                            .test_support()
                            .gap(px(8.))
                            .py_2()
                            .text_size(to_rems(text::META))
                            .text_color(muted)
                            .tip(t!("handoff-tip"))
                            .child(
                                Icon::new(crate::assets::Lucide::ArrowLeftRight)
                                    .xsmall()
                                    .text_color(muted),
                            )
                            .child(t!("handoff-title"))
                            .child(side(&from, &from_model, from_name))
                            .child(Icon::new(IconName::ArrowRight).xsmall().text_color(muted))
                            .child(side(&to, &to_model, to_name)),
                    ),
                )
                .into_any_element()
            }
            (
                Row::Lineage { ix },
                Item::Tool {
                    id: row_id, detail, ..
                },
            ) => {
                let Some(link) = LineageRow::read(at.workspace.read(cx), &row_id, &detail) else {
                    return div().into_any_element();
                };
                use trek_core::lineage::Link;
                // It opens its thread: in the main window, from a thread's own window too.
                let from_window = matches!(at.scope, Scope::Thread(_));
                let go = link.open.then(|| {
                    let (ws, thread) = (at.workspace.clone(), link.thread.clone());
                    move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                        cx.stop_propagation();
                        ws.update(cx, |ws, cx| LineageRow::go(ws, &thread, from_window, cx));
                    }
                });
                let icon = match link.link {
                    Link::Started => Icon::new(crate::icons::Mark::NewThread),
                    Link::StartedBy => Icon::new(crate::assets::Lucide::CornerDownRight),
                    Link::ContinuedIn | Link::ContinuedFrom => {
                        Icon::new(crate::assets::Lucide::ArrowLeftRight)
                    }
                };
                let elsewhere = crate::workspace::sent_from_another_computer(&link.thread);
                let tip = match (link.open, link.link) {
                    (false, Link::StartedBy) if elsewhere => {
                        t!("lineage-tip-elsewhere")
                    }
                    (false, Link::ContinuedFrom) if elsewhere => {
                        t!("lineage-tip-sent-here")
                    }
                    (false, _) => t!("lineage-tip-gone"),
                    (true, Link::Started) => t!("lineage-tip-started"),
                    (true, Link::ContinuedIn) => t!("lineage-tip-continued-in"),
                    (true, Link::StartedBy) => t!("lineage-tip-started-by"),
                    (true, Link::ContinuedFrom) => t!("lineage-tip-continued-from"),
                };
                match link.state {
                    // A thread this one started (or handed off to): who runs it and how it's doing.
                    Some(state) => {
                        let ended = matches!(state, ThreadState::Finished | ThreadState::Failed);
                        let stopped = ended && link.stopped;
                        let said = match stopped {
                            true => said!("notice-stopped"),
                            false => state.label(),
                        };
                        let dot = match state {
                            _ if stopped => palette::caution(cx),
                            ThreadState::Working => palette::working(cx),
                            ThreadState::NeedsApproval => palette::needs_you(cx),
                            ThreadState::Paused | ThreadState::Interrupted => palette::caution(cx),
                            ThreadState::Finished => palette::emerald(cx),
                            ThreadState::Failed => palette::red(cx),
                        };
                        let breathes = state == ThreadState::Working && at.pulse;
                        let logo = div()
                            .relative()
                            .flex_none()
                            .size(px(22.))
                            .child(match &link.agent {
                                Some(a) => crate::ui::agent_logo(a, px(22.), cx),
                                None => icon.size(px(18.)).text_color(muted).into_any_element(),
                            })
                            .child(
                                div()
                                    .absolute()
                                    .right(px(-2.))
                                    .bottom(px(-2.))
                                    .size(px(9.))
                                    .child(state_dot(dot, theme.background, breathes, at.clock)),
                            );
                        column(
                            v_flex().py(px(4.)).child(
                                h_flex()
                                    .id(("lineage", ix))
                                    .test_support()
                                    .gap(px(8.))
                                    .px(px(8.))
                                    .py(px(6.))
                                    .mx(px(-8.))
                                    .rounded(px(fluent::control(radius::BUTTON)))
                                    .tip(tip)
                                    .when_some(go, |el, go| {
                                        el.cursor_pointer()
                                            .hover(|s| s.bg(theme.list_hover))
                                            .on_click(go)
                                    })
                                    .child(logo)
                                    .child(
                                        v_flex()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                h_flex()
                                                    .gap(px(6.))
                                                    .text_size(px(text::TITLE))
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .flex_none()
                                                            .text_color(muted)
                                                            .child(link.label.shown().into_owned()),
                                                    )
                                                    .child(
                                                        div()
                                                            .min_w_0()
                                                            .font_medium()
                                                            .truncate()
                                                            .child(link.title.clone()),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(text::BODY))
                                                    .text_color(muted)
                                                    .truncate()
                                                    .child(said.shown().into_owned()),
                                            ),
                                    )
                                    .when(link.open, |el| {
                                        el.child(
                                            Icon::new(IconName::ArrowRight)
                                                .xsmall()
                                                .text_color(muted),
                                        )
                                    }),
                            ),
                        )
                        .into_any_element()
                    }
                    // Where this thread came from: a line across the top, like a handoff's.
                    None => column(
                        h_flex().justify_center().child(
                            h_flex()
                                .id(("lineage", ix))
                                .test_support()
                                .gap(px(8.))
                                .px_2()
                                .py_2()
                                .rounded(px(fluent::control(radius::CONTROL)))
                                .text_size(to_rems(text::META))
                                .text_color(muted)
                                .tip(tip)
                                .when_some(go, |el, go| {
                                    el.cursor_pointer()
                                        .hover(|s| s.bg(theme.list_hover))
                                        .on_click(go)
                                })
                                .child(icon.xsmall().text_color(muted))
                                .child(link.label.shown().into_owned())
                                .child(
                                    div()
                                        .max_w(px(360.))
                                        .truncate()
                                        .font_medium()
                                        .text_color(theme.foreground.opacity(0.85))
                                        .child(link.title.clone()),
                                )
                                .when(link.open, |el| {
                                    el.child(
                                        Icon::new(IconName::ArrowRight).xsmall().text_color(muted),
                                    )
                                }),
                        ),
                    )
                    .into_any_element(),
                }
            }
            (
                Row::Pr { ix },
                Item::Tool {
                    id: row_id, detail, ..
                },
            ) => {
                let Some(card) = crate::pr_card::read(&row_id, &detail) else {
                    return div().into_any_element();
                };
                let thread = at.thread.clone();
                let ws = at.workspace.clone();
                let row = row_id.clone();
                // On another machine the card's buttons are the ones it offers, pressed there.
                let elsewhere = crate::machines::is_remote(&thread);
                // Rows are built past the edges too, to be measured: it's in sight once some of it
                // is painted inside them.
                let in_sight = (!elsewhere && crate::pr_card::can_have_news(&card)).then(|| {
                    let (open_prs, row) = (at.open_prs.clone(), row.clone());
                    canvas(
                        |_, _, _| {},
                        move |bounds, _, window, _| {
                            if bounds.intersects(&window.content_mask().bounds) {
                                open_prs.borrow_mut().push(row);
                            }
                        },
                    )
                    .absolute()
                    .inset_0()
                });
                let offers = |action| {
                    !elsewhere
                        || at
                            .workspace
                            .read(cx)
                            .machine_card_offers(&thread, &row, action)
                };
                let merge = (card.url.is_some() || card.number.is_some())
                    && offers(trek_remote::CardActionKind::Merge);
                let merge = merge.then(|| {
                    let (ws, thread, row) = (ws.clone(), thread.clone(), row.clone());
                    std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        ws.update(cx, |ws, cx| ws.pr_merge(&thread, &row, None, cx));
                    }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
                });
                let resolve = offers(trek_remote::CardActionKind::Resolve).then(|| {
                    let (ws, thread, row) = (ws.clone(), thread.clone(), row.clone());
                    std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        ws.update(cx, |ws, cx| ws.pr_resolve(&thread, &row, cx));
                    }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
                });
                let open = card.url.clone().map(|url| {
                    std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        cx.open_url(&url);
                    }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
                });
                let rerun = match elsewhere {
                    true => offers(trek_remote::CardActionKind::Rerun),
                    false => !crate::pr_card::rerun_runs(&card).is_empty(),
                };
                let rerun = rerun.then(|| {
                    let (ws, thread, row) = (ws.clone(), thread.clone(), row.clone());
                    std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        ws.update(cx, |ws, cx| ws.pr_rerun(&thread, &row, cx));
                    }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
                });
                let notes = crate::pr_card::notes_url(&card).map(|url| {
                    std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                        cx.open_url(&url);
                    }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
                });
                let send_failure = at
                    .workspace
                    .read(cx)
                    .pr_checks_offered(&thread, card.url.as_deref())
                    .then(|| {
                        let (ws, thread) = (ws.clone(), thread.clone());
                        std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                            ws.update(cx, |ws, cx| ws.pr_checks_send(&thread, cx));
                        }) as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
                    });
                if let Some(every) = crate::pr_card::words_change(&card) {
                    at.redraw_every(every);
                }
                let fold = SharedString::from(format!("checks:{row}"));
                let passed = SharedString::from(format!("passed:{row}"));
                let checks = Some(crate::pr_card::checks::Fold {
                    passed: view
                        .upgrade()
                        .is_some_and(|v| v.read(cx).expanded.contains(passed.as_ref())),
                    toggle_passed: std::rc::Rc::new(toggle_row(view.clone(), passed, row_ix)),
                    open: view
                        .upgrade()
                        .is_some_and(|v| v.read(cx).expanded.contains(fold.as_ref())),
                    toggle: std::rc::Rc::new(toggle_row(view.clone(), fold, row_ix)),
                });
                let actions = crate::pr_card::Actions {
                    checks,
                    merge,
                    resolve,
                    open,
                    rerun,
                    notes,
                    send_failure,
                };
                column(
                    div()
                        .relative()
                        .w_full()
                        .child(crate::pr_card::card(ix, &card, actions, at.clock, cx))
                        .children(in_sight),
                )
                .into_any_element()
            }
            (
                Row::Paper { ix },
                Item::Tool {
                    id: row_id, detail, ..
                },
            ) => match crate::paper_card::read(&row_id, &detail) {
                Some(card) => column(div().w_full().map(|el| match at.there(ix, cx) {
                    Some(there) => el.child(crate::there::Paper { there, ix, card }),
                    None => el.child(crate::paper_card::card(ix, &card, cx)),
                }))
                .into_any_element(),
                None => div().into_any_element(),
            },
            // The transcript changed under the row (it's rebuilt on the next render).
            _ => div().into_any_element(),
        }
    }

    /// Ask before `ask` on `anchor` (a message for a rewind, a turn's footer otherwise), and
    /// find out, off the main thread, which files restoring its checkpoint would change.
    fn open_confirm(&mut self, ask: Ask, anchor: String, cx: &mut Context<Self>) {
        let Some(thread) = self.current.clone() else {
            return;
        };
        let ws = self.workspace.read(cx);
        if ws.turn_running(&thread) {
            return;
        }
        let message = match ask {
            Ask::Rewind => Some(anchor.clone()),
            _ => ws.turn_start_item(&thread, &anchor),
        };
        let Some(message) = message else { return };
        // On another machine: it says what restoring would put back there (`turn_preview`).
        if crate::machines::is_remote(&thread) {
            let action = match ask {
                Ask::Rewind => trek_remote::TurnAction::Rewind,
                Ask::Undo => trek_remote::TurnAction::Undo,
                Ask::Retry(_) => trek_remote::TurnAction::Retry,
            };
            let preview = ws.machine_turn_preview(&thread, &anchor, action);
            let check = preview.map(|preview| {
                cx.spawn(async move |this, cx| {
                    let said = preview.await;
                    let _ = this.update(cx, |this, cx| {
                        if let Some(c) = this.confirm.as_mut() {
                            c.recap = Some(said.recap);
                            c.restore = said.files.is_ok();
                            c.files = match said.files {
                                Ok(changes) => Files::Changes(changes),
                                Err(why) => Files::Unavailable(why),
                            };
                            cx.notify();
                        }
                    });
                })
            });
            self.confirm = Some(Confirm {
                ask,
                anchor,
                message,
                files: match &check {
                    Some(_) => Files::Checking,
                    None => Files::Unavailable(said!("composer-restore-machine-away")),
                },
                restore: false,
                recap: Some(false),
                _check: check,
            });
            cx.notify();
            return;
        }
        // What restoring puts back: the files the turns taken back changed, and no others.
        let checkpoint = ws.rewind_files(&thread, &message);
        let files = match &checkpoint {
            Some(_) => Files::Checking,
            None => Files::Unavailable(
                ws.no_checkpoint(&thread, &message)
                    .unwrap_or(crate::workspace::NoCheckpoint::Missing)
                    .explain()
                    .into(),
            ),
        };
        let restore = checkpoint.is_some();
        let check = checkpoint.map(|files| {
            cx.spawn(async move |this, cx| {
                let result = cx
                    .background_executor()
                    .spawn(async move { files.changes() })
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(c) = this.confirm.as_mut() {
                        c.files = match result {
                            Ok(changes) => Files::Changes(changes),
                            Err(e) => Files::Failed(format!("{e:#}")),
                        };
                        cx.notify();
                    }
                });
            })
        });
        self.confirm = Some(Confirm {
            ask,
            anchor,
            message,
            files,
            restore,
            recap: None,
            _check: check,
        });
        cx.notify();
    }

    fn close_confirm(&mut self, cx: &mut Context<Self>) {
        if self.confirm.take().is_some() {
            cx.notify();
        }
    }

    /// Do what the open confirmation asked. A rewound message goes back into this composer.
    fn run_confirm(&mut self, cx: &mut Context<Self>) {
        let (Some(c), Some(thread)) = (self.confirm.take(), self.current.clone()) else {
            return;
        };
        // Nothing to put back when the files are as they were (or when there's no checkpoint).
        let nothing = match &c.files {
            Files::Unavailable(_) => true,
            Files::Changes(changes) => changes.is_empty(),
            Files::Checking | Files::Failed(_) => false,
        };
        let restore = c.restore && !nothing;
        let scope = self.scope.clone();
        self.workspace.update(cx, |ws, cx| {
            // On another machine: it does it, and the message comes back here once it has.
            if crate::machines::is_remote(&thread) {
                match c.ask {
                    Ask::Rewind => {
                        ws.machine_take_back(&thread, &c.message, false, restore, scope, cx)
                    }
                    Ask::Undo => ws.machine_take_back(&thread, &c.anchor, true, restore, scope, cx),
                    Ask::Retry(model) => ws.machine_retry(&thread, &c.anchor, model, restore, cx),
                }
                return;
            }
            let back = match c.ask {
                Ask::Rewind => ws.rewind(&thread, &c.message, restore, cx),
                Ask::Undo => ws.undo_turn(&thread, &c.anchor, restore, cx),
                Ask::Retry(model) => {
                    ws.retry(&thread, &c.anchor, model, restore, cx);
                    None
                }
            };
            if let Some((text, images)) = back {
                cx.emit(WorkspaceEvent::ComposeIn {
                    scope,
                    thread,
                    text,
                    images,
                    edit: None,
                });
            }
        });
        cx.notify();
    }

    /// The open confirmation: what will happen, the files restoring would change, and the go-ahead.
    fn confirm_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some(c) = &self.confirm else {
            return div().into_any_element();
        };
        let ws = self.workspace.read(cx);
        let Some(thread) = self.current.as_ref().and_then(|id| ws.thread(id)) else {
            return div().into_any_element();
        };
        let agent = thread.agent.display_name();
        let recap = c.recap.unwrap_or_else(|| {
            ws.rewind_plan(&thread.id, &c.message) == Some(trek_core::rewind::Reopen::Recap)
        });
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let (title, action) = match &c.ask {
            Ask::Rewind => (t!("confirm-rewind-title"), t!("confirm-rewind")),
            Ask::Undo => (t!("confirm-undo-title"), t!("confirm-undo")),
            Ask::Retry(None) => (t!("confirm-retry-title"), t!("sidebar-retry")),
            Ask::Retry(Some(m)) => {
                let name = ws
                    .models_for(&thread.agent)
                    .into_iter()
                    .find(|i| crate::composer::same_model(m, &i.id))
                    .map(|i| i.name)
                    .unwrap_or_else(|| m.clone());
                (
                    t!("confirm-retry-with-title", name = name),
                    t!("sidebar-retry"),
                )
            }
        };
        let mut body = match &c.ask {
            Ask::Rewind => t!("confirm-rewind-note", agent = &agent),
            Ask::Undo => t!("confirm-undo-note", agent = &agent),
            Ask::Retry(_) => t!("confirm-retry-note", agent = &agent),
        };
        if recap {
            body = format!("{body} {}", t!("confirm-recap", agent = &agent));
        }
        let restore = c.restore;
        let toggle = cx.listener(|this, _: &ClickEvent, _, cx| {
            if let Some(c) = this.confirm.as_mut() {
                c.restore = !c.restore;
                cx.notify();
            }
        });
        let note = |text: String| {
            div()
                .text_size(px(text::BODY))
                .line_height(relative(1.45))
                .text_color(muted)
                .child(text)
                .into_any_element()
        };
        let files: AnyElement = match &c.files {
            Files::Checking => h_flex()
                .gap(px(8.))
                .text_size(px(text::BODY))
                .text_color(muted)
                .child(Spinner::new().xsmall())
                .child(t!("composer-restore-checking"))
                .into_any_element(),
            Files::Changes(changes) if changes.is_empty() => note(t!("confirm-files-unchanged")),
            Files::Changes(changes) => v_flex()
                .gap(px(6.))
                .child(
                    crate::ui::check_row(
                        "restore-files",
                        t!("confirm-restore-files"),
                        restore,
                        false,
                        cx,
                    )
                    .on_click(toggle)
                    .test_support(),
                )
                .child(
                    v_flex()
                        .pl(px(22.)) // scale: ok, under the words, past the mark
                        .gap(px(2.))
                        .when(!restore, |el| el.opacity(0.5))
                        .children(changes.iter().take(FILES_SHOWN).map(|f| {
                            let what = match f.change {
                                Change::Modified => t!("confirm-file-revert"),
                                Change::Added => t!("confirm-file-delete"),
                                Change::Deleted => t!("confirm-file-bring-back"),
                                Change::Nested => t!("confirm-file-left"),
                                Change::Kept => t!("confirm-file-kept"),
                            };
                            h_flex()
                                .gap(px(8.))
                                .text_size(to_rems(text::META))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(theme.mono_font_family.clone())
                                        .child(f.path.clone()),
                                )
                                .child(div().flex_none().text_color(muted).child(what))
                        }))
                        .when(changes.len() > FILES_SHOWN, |el| {
                            el.child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(muted)
                                    .child(t!(
                                        "composer-restore-more",
                                        count = changes.len() - FILES_SHOWN
                                    )),
                            )
                        }),
                )
                .into_any_element(),
            Files::Unavailable(why) => v_flex()
                .gap(px(6.))
                .child(crate::ui::check_row(
                    "restore-files",
                    t!("confirm-restore-files"),
                    false,
                    true,
                    cx,
                ))
                .child(note(why.shown().into_owned()))
                .into_any_element(),
            Files::Failed(e) => note(t!("composer-restore-unchecked", why = e)),
        };
        crate::ui::menu_surface(cx)
            .id("confirm-card")
            .test_support()
            .w(px(340.))
            .p(px(12.))
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(text::TITLE))
                    .font_medium()
                    .text_color(theme.foreground)
                    .child(title),
            )
            .child(note(body))
            .child(
                div()
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(theme.foreground.opacity(0.07))
                    .child(files),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("confirm-cancel")
                            .small()
                            .ghost()
                            .map(control_button)
                            .label(t!("connections-cancel"))
                            .on_click(cx.listener(|this, _, _, cx| this.close_confirm(cx))),
                    )
                    .child(
                        Button::new("confirm-go")
                            .small()
                            .map(|b| go_button(b, false, cx))
                            .label(action)
                            .on_click(cx.listener(|this, _, _, cx| this.run_confirm(cx))),
                    ),
            )
            .into_any_element()
    }

    /// Answers from the question card: picked options, and the masked fields for secrets. `None`
    /// until every question has one.
    fn card_answers(
        &self,
        request_id: &str,
        questions: &[trek_agents::Question],
        cx: &App,
    ) -> Option<Vec<(String, String)>> {
        let ws = self.workspace.read(cx);
        let picks = &ws.live.get(self.current.as_ref()?)?.picks;
        let mut fields = self.secrets.1.iter();
        questions
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let picked = picks
                    .get(&(request_id.to_string(), i))
                    .filter(|v| !v.is_empty())
                    .map(|v| v.join(", "));
                let typed = q
                    .secret
                    .then(|| fields.next())
                    .flatten()
                    .map(|(f, _)| f.read(cx).value().trim().to_string())
                    .filter(|v| !v.is_empty());
                typed.or(picked).map(|a| (q.question.clone(), a))
            })
            .collect()
    }

    /// One masked field per secret question, empty for each new card.
    fn secret_fields(
        &mut self,
        request_id: &str,
        questions: &[trek_agents::Question],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.secrets.0.as_deref() != Some(request_id) {
            self.secrets.0 = Some(request_id.to_string());
            self.clear_secrets(window, cx);
        }
        while self.secrets.1.len() < questions.iter().filter(|q| q.secret).count() {
            let field = cx.new(|cx| InputState::new(window, cx).masked(true));
            let sub = cx.subscribe_in(&field, window, |this, _, event: &InputEvent, window, cx| {
                match event {
                    InputEvent::PressEnter { .. } => this.submit_answers(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                }
            });
            self.secrets.1.push((field, sub));
        }
        for (field, _) in &self.secrets.1 {
            crate::ui::keep_placeholder(field, t!("question-secret-placeholder"), window, cx);
        }
    }

    fn clear_secrets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (f, _) in &self.secrets.1 {
            f.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Send the question card's answers, if it's complete.
    fn submit_answers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.current.clone() else {
            return;
        };
        let pending = self
            .workspace
            .read(cx)
            .live
            .get(&id)
            .and_then(|l| l.permissions.first())
            .and_then(|p| match &p.prompt {
                Some(trek_agents::Prompt::Questions(q)) => Some((p.request_id.clone(), q.clone())),
                Some(trek_agents::Prompt::Secret { name, why }) => Some((
                    p.request_id.clone(),
                    vec![trek_agents::Prompt::secret_question(name, why)],
                )),
                _ => None,
            });
        let Some((request_id, questions)) = pending else {
            return;
        };
        let Some(answers) = self.card_answers(&request_id, &questions, cx) else {
            return;
        };
        self.clear_secrets(window, cx);
        self.workspace
            .update(cx, |ws, cx| ws.answer(&id, &request_id, answers, cx));
    }

    /// The agent asked something only a person can answer: multiple-choice questions, or a secret.
    fn question_card(
        &mut self,
        id: String,
        request_id: String,
        questions: Vec<trek_agents::Question>,
        agent: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.secret_fields(&request_id, &questions, window, cx);
        let mut fields = self
            .secrets
            .1
            .iter()
            .map(|(f, _)| f.clone())
            .collect::<Vec<_>>()
            .into_iter();
        let theme = cx.theme().clone();
        let complete = self.card_answers(&request_id, &questions, cx).is_some();
        let picks = self
            .workspace
            .read(cx)
            .live
            .get(&id)
            .map(|l| l.picks.clone())
            .unwrap_or_default();
        let (id2, rid2) = (id.clone(), request_id.clone());
        let width = self.workspace.read(cx).column();
        let hint = if questions.len() > 1 {
            t!("question-hint-several")
        } else {
            t!("question-hint")
        };
        let body = v_flex()
            .gap(px(12.))
            .children(questions.iter().enumerate().map(|(qi, q)| {
                let picked = picks
                    .get(&(request_id.clone(), qi))
                    .cloned()
                    .unwrap_or_default();
                v_flex()
                    // A screen reader says the question on the way to its options.
                    .id(("question", qi))
                    .role(Role::Group)
                    .aria_label(q.question.clone())
                    .gap(px(6.))
                    .child(
                        div()
                            .text_size(px(text::TITLE))
                            .font_medium()
                            .child(q.question.clone()),
                    )
                    .when(q.multi, |el| {
                        el.child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(t!("question-multi")),
                        )
                    })
                    .children(q.options.iter().enumerate().map(|(oi, (label, desc))| {
                        let on = picked.contains(label);
                        let (ws, id, rid, label2, multi) = (
                            self.workspace.clone(),
                            id.clone(),
                            request_id.clone(),
                            label.clone(),
                            q.multi,
                        );
                        h_flex()
                            .id(SharedString::from(format!("q-{request_id}-{qi}-{oi}")))
                            .test_support()
                            .role(match multi {
                                true => Role::CheckBox,
                                false => Role::RadioButton,
                            })
                            .aria_toggled(on.into())
                            .relative()
                            .px(px(8.))
                            .py(px(6.))
                            .gap(px(8.))
                            .items_start()
                            .rounded(px(fluent::control(radius::CONTROL)))
                            // A row of a list, as a menu's are: filled when chosen.
                            .when(on, |el| el.bg(crate::ui::chosen_place(cx)))
                            .when(!on, |el| el.hover(|s| s.bg(theme.foreground.opacity(0.05))))
                            .cursor_pointer()
                            .children(fluent::selection_bar(on, cx))
                            .child(crate::ui::pick_mark(on, multi, cx).mt(px(2.)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_size(px(text::BODY)).child(label.clone()))
                                    .when(!desc.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_size(to_rems(text::META))
                                                .line_height(relative(1.45))
                                                .text_color(crate::ui::muted_in(on, cx))
                                                .child(desc.clone()),
                                        )
                                    }),
                            )
                            .on_click(move |_, _, cx| {
                                ws.update(cx, |ws, cx| {
                                    let Some(live) = ws.live.get_mut(&id) else {
                                        return;
                                    };
                                    let entry = live.picks.entry((rid.clone(), qi)).or_default();
                                    if multi {
                                        if let Some(pos) = entry.iter().position(|l| *l == label2) {
                                            entry.remove(pos);
                                        } else {
                                            entry.push(label2.clone());
                                        }
                                    } else {
                                        *entry = vec![label2.clone()];
                                    }
                                    cx.notify();
                                })
                            })
                    }))
                    .when_some(q.secret.then(|| fields.next()).flatten(), |el, field| {
                        el.child(
                            Input::new(&field)
                                .small()
                                .mask_toggle()
                                .when(fluent::WINDOWS, |i| i.rounded(px(fluent::CONTROL_RADIUS))),
                        )
                        .child(
                            div()
                                .text_size(to_rems(text::META))
                                .text_color(theme.muted_foreground)
                                .child(t!("question-secret-note")),
                        )
                    })
            }));
        // Tall enough that a few questions show their options whole; a longer card scrolls.
        // The room is the transcript's (last layout; the list's top padding comes off), not the
        // window's: chrome and the composer already took theirs. Before the first layout, guess.
        let room = self.room.get() - px(20.);
        let tall = (if room > px(0.) {
            room
        } else {
            window.viewport_size().height * 0.6
        })
        .max(px(240.))
        .min(px(640.));
        v_flex()
            .w_full()
            .max_w(width)
            .max_h(tall)
            .gap(px(12.))
            .p(px(12.))
            .rounded(px(fluent::surface(radius::CARD)))
            .map(|el| crate::ui::needs_you_card(el, cx))
            .id("question-card")
            .role(Role::Group)
            .aria_label(t!("question-title", agent = &agent))
            .child(
                h_flex()
                    .gap_2()
                    .text_size(to_rems(text::LABEL))
                    .child(
                        Icon::new(crate::assets::Lucide::MessageCircleQuestionMark)
                            .small()
                            .text_color(palette::needs_you_text(cx)),
                    )
                    .child(crate::ui::card_heading().child(t!("question-title", agent = agent))),
            )
            .child(
                div()
                    .id("question-scroll")
                    .test_support()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(body),
            )
            .child(
                h_flex()
                    .gap_2()
                    // It wraps, so the buttons keep their place in a narrow card.
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(hint),
                    )
                    .child(
                        Button::new("q-skip")
                            .small()
                            .ghost()
                            .map(control_button)
                            .label(t!("question-skip"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.clear_secrets(window, cx);
                                this.workspace.update(cx, |ws, cx| {
                                    ws.respond(&id2, &rid2, Decision::Deny, cx)
                                });
                            })),
                    )
                    .child(
                        Button::new("q-send")
                            .small()
                            .map(|b| go_button(b, !complete, cx))
                            .label(t!("server-answer"))
                            .disabled(!complete)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.submit_answers(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The agent finished planning and wants a go-ahead before changing anything.
    fn plan_card(
        &mut self,
        id: String,
        request_id: String,
        plan: String,
        agent: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        if self
            .plan_md
            .as_ref()
            .is_none_or(|(rid, _, _)| *rid != request_id)
        {
            let text = plan.clone();
            let md = cx.new(|cx| TextViewState::markdown(&text, cx));
            let parsed = cx.observe(&md, |_, _, cx| cx.notify());
            self.plan_md = Some((request_id.clone(), md, parsed));
        }
        let md = self.plan_md.as_ref().map(|(_, m, _)| m.clone());
        let cwd = self.workspace.read(cx).cwd_in(&self.scope);
        let place = crate::there::place(&id, &format!("plan:{request_id}"), cwd);
        let folder = self
            .workspace
            .read(cx)
            .thread_in(&self.scope)
            .and_then(|t| self.workspace.read(cx).thread_project_tint(t, cx));
        let (ws, ws2) = (self.workspace.clone(), self.workspace.clone());
        let (id2, rid2, id3, rid3) = (id.clone(), request_id.clone(), id, request_id);
        let width = self.workspace.read(cx).column();
        v_flex()
            .w_full()
            .max_w(width)
            .max_h(px(440.))
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(fluent::surface(radius::CARD)))
            .map(|el| crate::ui::needs_you_card(el, cx))
            .id("plan-card")
            .role(Role::Group)
            .aria_label(t!("plan-title", agent = &agent))
            .child(
                h_flex()
                    .gap_2()
                    .text_size(to_rems(text::LABEL))
                    .child(
                        Icon::new(crate::assets::Lucide::ListChecks)
                            .small()
                            .text_color(palette::needs_you_text(cx)),
                    )
                    .child(crate::ui::card_heading().child(t!("plan-title", agent = agent))),
            )
            .child(
                div()
                    .id("plan-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(md.map(|m| crate::md::view(&m, place, folder, px(13.5), cx))),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .text_size(to_rems(text::META))
                            .text_color(theme.muted_foreground)
                            .child(t!("plan-untouched")),
                    )
                    .child(
                        Button::new("plan-revise")
                            .small()
                            .map(|b| chip_button(b, cx))
                            .label(t!("plan-keep"))
                            .on_click(move |_, _, cx| {
                                ws.update(cx, |ws, cx| ws.respond(&id2, &rid2, Decision::Deny, cx))
                            }),
                    )
                    .child(
                        Button::new("plan-approve")
                            .small()
                            .map(|b| go_button(b, false, cx))
                            .label(t!("plan-approve"))
                            .on_click(move |_, _, cx| {
                                ws2.update(cx, |ws, cx| ws.approve_plan(&id3, &rid3, cx))
                            }),
                    ),
            )
            .into_any_element()
    }

    /// An approval, question or plan waiting on the user, in place of the working bar: the
    /// thread's own, or else one of its sub-agents' (answered from here, with a line naming the
    /// sub-agent and opening it).
    fn live_footer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // The approval card drawn below says what the keyboard answers; none drawn, none.
        self.card_keys = None;
        let server = self.server_card.take();
        let footer = self.live_footer_card(server, window, cx);
        self.card_up
            .set(self.card_keys.is_some() || self.server_card.is_some());
        footer
    }

    /// `server`: the server's card as last drawn, kept when it's still the one to draw.
    fn live_footer_card(
        &mut self,
        server: Option<Entity<crate::server_card::ServerCard>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let own = self.current.clone()?;
        let kid = {
            let ws = self.workspace.read(cx);
            let mine = ws.live.get(&own).is_some_and(|l| !l.permissions.is_empty());
            (!mine).then(|| ws.sub_agent_asking(&own)).flatten()
        };
        let Some(kid) = kid else {
            return self.request_footer(own, server, window, cx);
        };
        let card = self.request_footer(kid.clone(), server, window, cx)?;
        let ws = self.workspace.read(cx);
        let name = ws.thread(&kid).map(|t| t.title.clone()).unwrap_or_default();
        let theme = cx.theme().clone();
        let width = ws.column();
        let handle = self.workspace.clone();
        let open = kid.clone();
        Some(
            v_flex()
                .w_full()
                .items_center()
                .child(
                    h_flex()
                        .id("sub-agent-asking")
                        .test_support()
                        .w_full()
                        .max_w(width)
                        .px_6()
                        .pb_1()
                        .gap_2()
                        .items_center()
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(t!("sub-agent-asking", name = name)),
                        )
                        .child(
                            gpui_kit::component::button::Button::new("sub-agent-asking-open")
                                .label(t!("sub-agent-asking-open"))
                                .ghost()
                                .xsmall()
                                .on_click(move |_, _, cx| {
                                    handle.update(cx, |ws, cx| {
                                        ws.navigate(
                                            crate::workspace::Route::Thread(open.clone()),
                                            cx,
                                        )
                                    })
                                }),
                        ),
                )
                .child(card)
                .into_any_element(),
        )
    }

    /// The card for what's waiting on the user in thread `id`.
    fn request_footer(
        &mut self,
        id: String,
        mut server: Option<Entity<crate::server_card::ServerCard>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        // Questions and plans get their own cards.
        let special = {
            let ws = self.workspace.read(cx);
            let live = ws.live.get(&id)?;
            let agent = ws.thread(&id)?.agent.display_name();
            live.permissions.first().and_then(|p| {
                p.prompt
                    .clone()
                    .map(|prompt| (p.request_id.clone(), prompt, agent))
            })
        };
        if let Some((request_id, prompt, agent)) = special {
            let card = match prompt {
                trek_agents::Prompt::Questions(q) => {
                    self.question_card(id.clone(), request_id, q, agent, window, cx)
                }
                trek_agents::Prompt::Plan(plan) => {
                    self.plan_card(id.clone(), request_id, plan, agent, cx)
                }
                trek_agents::Prompt::Secret { name, why } => {
                    self.secret_card(id.clone(), request_id, name, why, agent, window, cx)
                }
                trek_agents::Prompt::Server(form) => {
                    let card = crate::server_card::ServerCard::of(
                        &mut server,
                        &self.workspace,
                        &id,
                        &request_id,
                        form,
                        Some(self.room.clone()),
                        self.card_focus.clone(),
                        window,
                        cx,
                    );
                    self.server_card = server;
                    let ws = self.workspace.read(cx);
                    let (rise, width) = (ws.motion(cx), ws.column());
                    let held = div().w_full().max_w(width).child(card);
                    crate::server_card::coming_in(&request_id, rise, held)
                }
            };
            return Some(
                h_flex()
                    .w_full()
                    .justify_center()
                    .px_6()
                    .pb_2()
                    .child(card)
                    .into_any_element(),
            );
        }
        let first = (self.workspace.read(cx).live.get(&id))
            .and_then(|l| l.permissions.first())
            .map(|p| (p.request_id.clone(), !p.detail.is_empty()));
        let shown = first
            .map(|(request, text)| CardRead::look(&mut self.card_read, &request, text, window, cx));
        let ws = self.workspace.read(cx);
        let live = ws.live.get(&id)?;
        let thread = ws.thread(&id)?;
        let width = ws.column();
        let theme = cx.theme().clone();
        if let Some((p, seen)) = live.permissions.first().cloned().zip(shown) {
            let agent = thread.agent.display_name();
            // More than one waiting: this is the first, the others come after it.
            let waiting = live.permissions.len();
            let rid_anim = p.request_id.clone();
            let rise = ws.motion(cx);
            let ws_handle = self.workspace.clone();
            // What the user's rules have to do with this card, and the one it could add.
            let cwd = thread.cwd.clone();
            // (A bot's own rules and what Trek asks about on every call count too.)
            let asked_by = ws.rule_asking(&id, &p.request_id);
            let draft = p
                .call
                .as_ref()
                .filter(|_| asked_by.is_none())
                .and_then(|call| trek_core::permission_rules::allow_draft(call, cwd.as_deref()));
            // The keyboard answers this card when it's the one in front of the keys: this view's
            // pane has them (or it's a thread window's own), and it's been up a moment.
            let keyed = self.keys_reach_here(ws);
            let writing = self.always_allow_row(&p, cwd.as_deref(), cx);
            let open_id = p.request_id.clone();
            let unread = crate::workspace::muse_control::is_card(&p.request_id) && !seen.to_the_end;
            let since = match &self.card_seen {
                Some((rid, at)) if *rid == p.request_id => *at,
                _ => {
                    let now = std::time::Instant::now();
                    self.card_seen = Some((p.request_id.clone(), now));
                    now
                }
            };
            if keyed {
                self.card_keys = Some(CardKeys {
                    thread: id.clone(),
                    request: p.request_id.clone(),
                    since,
                    session: asked_by.is_none(),
                    always: draft.clone().filter(|_| self.always_allow.is_none()),
                    unread,
                });
            }
            let hint = move |key: crate::keys::Id, cx: &App| keyed.then(|| key_cap(key, cx));
            let about = crate::workspace::permission_requests::about_line(&agent, &p);
            // A purchase's card: Deny, or approve with the user's presence; never for the session.
            let purchase_card = crate::workspace::purchase::is_card(&p.request_id);
            // A checkout to open: Deny or open it; the paying is on the shop's page.
            let shop_card = crate::workspace::shop::is_card(&p.request_id);
            let hour = crate::workspace::muse_control::offers_hour(&p.request_id);
            let more = crate::workspace::muse_control::more_label(&p.request_id);
            let secret_card = crate::workspace::secret_use::is_card(&p.request_id)
                .then(|| crate::workspace::secret_use::card_info(&p.request_id))
                .flatten();
            let (ws_grant, id_grant, rid_grant) =
                (ws_handle.clone(), id.clone(), p.request_id.clone());
            let heading = crate::workspace::permission_requests::card_heading(
                &agent,
                &p.request_id,
                &trek_core::approval_text::shown(&p.title.shown()),
            );
            let spoken = spoken_request(
                &heading,
                &trek_core::approval_text::shown(&p.detail.shown()),
            );
            let respond = move |decision: Decision| {
                let ws = ws_handle.clone();
                let id = id.clone();
                let rid = p.request_id.clone();
                move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    ws.update(cx, |ws, cx| ws.respond(&id, &rid, decision, cx));
                }
            };
            // An approval needs the user: ember, on every platform and in every theme.
            let ink = palette::needs_you_text(cx);
            return Some(
                h_flex()
                    .w_full()
                    .justify_center()
                    .px_6()
                    .pb_2()
                    .child(
                        v_flex()
                            .w_full()
                            .max_w(width)
                            .gap_2()
                            .p_3()
                            .rounded(px(fluent::surface(theme.radius_lg.as_f32())))
                            .map(|el| crate::ui::needs_you_card(el, cx))
                            // Named for what it asks, so a screen reader on Allow says what it
                            // would allow.
                            .id("permission-card")
                            .role(Role::Group)
                            .aria_label(spoken)
                            .child(
                                h_flex()
                                    .gap_2()
                                    .text_size(to_rems(text::LABEL))
                                    .child(
                                        Icon::new(crate::assets::Lucide::ShieldCheck)
                                            .small()
                                            .text_color(ink),
                                    )
                                    .child(crate::ui::card_heading().child(heading))
                                    .when(waiting > 1, |el| {
                                        el.child(
                                            div()
                                                .id("permission-count")
                                                .test_support()
                                                .text_color(theme.muted_foreground)
                                                .child(t!("ask-count", waiting = waiting)),
                                        )
                                    }),
                            )
                            .when(!p.detail.is_empty(), |el| {
                                // What runs, drawn so nothing in it reads as something else
                                // (`approval_text`). A long command scrolls here: the buttons
                                // stay in reach, and a line under it says there's more.
                                let shown = trek_core::approval_text::shown(&p.detail.shown());
                                let lines = shown.lines().count();
                                el.child(
                                    div()
                                        .id("permission-detail")
                                        .test_support()
                                        .max_h(px(PERMISSION_DETAIL_MAX))
                                        .overflow_y_scroll()
                                        .track_scroll(&seen.scroll)
                                        .px_2()
                                        .py_1()
                                        .rounded(px(fluent::control(theme.radius.as_f32())))
                                        .bg(theme.muted)
                                        .font_family(theme.mono_font_family.clone())
                                        .text_size(to_rems(text::META))
                                        .child(shown),
                                )
                                .when(
                                    seen.more,
                                    |el| {
                                        el.child(
                                            div()
                                                .id("permission-detail-lines")
                                                .test_support()
                                                .text_size(to_rems(text::META))
                                                .text_color(theme.muted_foreground)
                                                .child(match lines > PERMISSION_DETAIL_LINES {
                                                    true => t!("approval-lines", lines = lines),
                                                    false => t!("server-more"),
                                                }),
                                        )
                                    },
                                )
                            })
                            .when_some(about, |el, about| {
                                el.child(
                                    div()
                                        .id("permission-about")
                                        .test_support()
                                        .text_size(to_rems(text::META))
                                        .text_color(theme.muted_foreground)
                                        .child(about),
                                )
                            })
                            .when_some(asked_by.clone(), |el, why| {
                                el.child(
                                    div()
                                        .text_size(to_rems(text::META))
                                        .text_color(theme.muted_foreground)
                                        .child(why.line()),
                                )
                            })
                            // What a longer yes gives a bot: always in view, and not at the end
                            // of what scrolls.
                            .children(secret_card.as_ref().and_then(|i| i.longer.clone()).map(
                                |words| {
                                    div()
                                        .id("secret-for-bot")
                                        .test_support()
                                        .text_size(to_rems(text::META))
                                        .text_color(theme.muted_foreground)
                                        .child(trek_core::approval_text::shown(&words.shown()))
                                },
                            ))
                            .children(writing)
                            .child(
                                h_flex()
                                    .gap_2()
                                    .justify_end()
                                    .flex_wrap()
                                    .child(
                                        Button::new("deny")
                                            .small()
                                            .ghost()
                                            .map(control_button)
                                            .label(t!("rules-deny"))
                                            .children(hint(crate::keys::Id::DenyRequest, cx))
                                            .on_click(respond(Decision::Deny)),
                                    )
                                    // A secret's card: allowed for a while in this project, or
                                    // for the bot whose thread it is, as a grant, rather than
                                    // for the session.
                                    .when_some(secret_card.clone().filter(|i| i.grants), |el, info| {
                                        let lengths = crate::workspace::secret_use::lengths(&info.references);
                                        let (ws, thread, rid) = (ws_grant.clone(), id_grant.clone(), rid_grant.clone());
                                        let (button, label, menu_label) = match &info.bot {
                                            Some(bot) => ("allow-bot", t!("approval-for-this-bot"), t!("approval-for-bot", bot = bot)),
                                            None => ("allow-project", t!("approval-in-project-ask"), t!("approval-in-project")),
                                        };
                                        el.child(
                                            Button::new(button)
                                                .small()
                                                .map(|b| chip_button(b, cx))
                                                .label(label)
                                                .dropdown_menu_with_anchor(Anchor::BottomRight, move |mut menu, _, _| {
                                                    menu = menu.min_w(px(200.)).label(menu_label.clone());
                                                    for length in lengths.clone() {
                                                        let (ws, thread, rid) = (ws.clone(), thread.clone(), rid.clone());
                                                        let label = match length {
                                                            Length::Hour => t!("approval-hour"),
                                                            Length::UntilQuit => t!("approval-until-quit"),
                                                            Length::Always => t!("approval-always-reference"),
                                                        };
                                                        menu = menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                                                            ws.update(cx, |ws, cx| ws.secret_allow_for(&thread, &rid, length, cx));
                                                        }));
                                                    }
                                                    menu
                                                }),
                                        )
                                    })
                                    .when(asked_by.is_none() && secret_card.is_none() && !purchase_card && !shop_card, |el| {
                                        el.child(
                                            Button::new("allow-session")
                                                .small()
                                                .map(|b| chip_button(b, cx))
                                                .label(more.shown().into_owned())
                                                .children(hint(
                                                    crate::keys::Id::AllowRequestForSession,
                                                    cx,
                                                ))
                                                .disabled(unread)
                                                .on_click(respond(Decision::AllowForSession)),
                                        )
                                    })
                                    .when_some(
                                        draft.filter(|_| self.always_allow.is_none()),
                                        |el, draft| {
                                            el.child(
                                                Button::new("always-allow")
                                                    .small()
                                                    .map(|b| chip_button(b, cx))
                                                    .label(t!("keys-allow-always"))
                                                    .children(hint(
                                                        crate::keys::Id::AlwaysAllowRequest,
                                                        cx,
                                                    ))
                                                    .on_click(cx.listener(
                                                        move |this, _, window, cx| {
                                                            this.open_always_allow(
                                                                open_id.clone(),
                                                                draft.clone(),
                                                                window,
                                                                cx,
                                                            )
                                                        },
                                                    )),
                                            )
                                        },
                                    )
                                    .child(
                                        Button::new("allow")
                                            .small()
                                            .map(|b| {
                                                if self.always_allow.is_some() {
                                                    chip_button(b, cx)
                                                } else {
                                                    go_button(b, false, cx)
                                                }
                                            })
                                            .label(if purchase_card {
                                                t!("approval-with-presence")
                                            } else if shop_card {
                                                t!("approval-checkout")
                                            } else if secret_card.is_some() || hour {
                                                t!("approval-once")
                                            } else {
                                                t!("rules-allow")
                                            })
                                            .children(hint(crate::keys::Id::AllowRequest, cx))
                                            .disabled(unread)
                                            .on_click(respond(Decision::Allow)),
                                    )
                                    // Tab from the composer lands on the first of these.
                                    .track_focus(&self.card_focus),
                            ),
                    )
                    // Keyed on the request, not the transcript revision, so streaming doesn't replay it.
                    // With reduced motion it fades in where it stands.
                    .with_animation(
                        SharedString::from(format!("perm-in-{rid_anim}")),
                        crate::motion::timed(crate::motion::ENTER),
                        move |el, t| {
                            el.opacity(t).mt(px(if rise {
                                crate::motion::RISE * (1. - t)
                            } else {
                                0.
                            }))
                        },
                    )
                    .into_any_element(),
            );
        }
        None
    }

    fn empty_state(&self, cx: &mut Context<Self>) -> AnyElement {
        let ws = self.workspace.read(cx);
        let loading = self
            .current
            .as_ref()
            .and_then(|id| ws.live.get(id))
            .is_some_and(|l| l.loading);
        if loading {
            return v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(Spinner::new())
                .into_any_element();
        }
        let a = &ws.settings.appearance;
        let show = crate::backgrounds::placement(a)
            == trek_core::settings::BackgroundPlacement::NewThread
            && ws.is_draft_in(&self.scope);
        let spec = if show { a.background.clone() } else { None };
        div()
            .relative()
            .size_full()
            .child(crate::ui::hero_background(
                spec.as_deref(),
                a.background_dim,
                cx,
            ))
            .into_any_element()
    }
}

/// What a click on an opening row does: opens or closes `key`, and measures its row (`row_ix` in
/// the list) again.
/// What `ThreadView::closed_group` draws a group's summary line from.
struct ClosedGroup {
    ix: usize,
    key: SharedString,
    summary: SharedString,
    trouble: Option<SharedString>,
    kind: ToolKind,
    running: bool,
    open: bool,
}

/// What `ThreadView::tool_row` draws a tool call's row from.
struct ToolRow {
    ix: usize,
    key: SharedString,
    open: bool,
    activity: Option<SharedString>,
    title: String,
    detail: String,
    output: String,
    status: ToolStatus,
    lines: Option<(u32, u32)>,
    /// The thread runs on another machine, and what that said a `watch_video` call saw.
    elsewhere: bool,
    there: Option<(crate::there::There, trek_remote::WatchedVideo)>,
    /// It says in sentences what became of work done on another computer: no code font, and all of
    /// it under the pointer.
    note: bool,
    /// `output` is only the end of what it printed: the line that says so.
    cut: Option<String>,
}

/// A note's title and what it says, as one text: "Worked on Studio in trek/tides", or a sentence each.
fn whole_note(title: &str, detail: &str) -> SharedString {
    match detail {
        "" => title.to_string(),
        _ if detail.starts_with(char::is_lowercase) => format!("{title} {detail}"),
        _ => format!("{title}. {detail}"),
    }
    .into()
}

fn toggle_row(
    view: WeakEntity<ThreadView>,
    key: SharedString,
    row_ix: usize,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| {
        let _ = view.update(cx, |this, cx| {
            let opened = !this.expanded.remove(key.as_ref());
            if opened {
                this.expanded.insert(key.to_string());
            }
            this.expanded_gen += 1;
            this.scroller.update(cx, |s, cx| {
                s.remeasure_items(row_ix..row_ix + 1, cx);
                // Pinned to the bottom, a row opening grows upward, and a group is tall enough
                // to take what was just clicked off the top; so it grows down from the top instead.
                // (Made for Windows' timeline at first; the Mac's grows the same way.)
                if opened && s.is_following_tail() {
                    s.scroll_to_item(row_ix, cx);
                }
            });
            cx.notify();
        });
    }
}

/// A notice the user can act on from its row: the button's label and what it runs in Trek's
/// terminal. Codex's Windows sandbox is set up by Codex itself, which asks once when it's run.
fn notice_fix(text: &str) -> Option<(String, &'static str)> {
    (text == trek_agents::CODEX_SANDBOX_SETUP_NOTICE).then(|| (t!("notice-codex-set-up"), "codex"))
}

/// The tallest a failed turn's error grows before it scrolls.
const ERROR_MAX: f32 = 160.;
/// The tallest an approval card's command grows before it scrolls.
const PERMISSION_DETAIL_MAX: f32 = 160.;
/// Lines of a command the card's box holds at once, about: more, and a line under it says so.
const PERMISSION_DETAIL_LINES: usize = 8;
/// How strong a row's chevron is: on Windows' opaque window the Mac's falls under 3:1 on Paper.
const CHEVRON: f32 = fluent::pick(0.8, 0.6);

/// A transcript button's corners: the kit draws the theme's radius, which the Mac keeps.
fn control_button(button: Button) -> Button {
    if fluent::WINDOWS {
        button.rounded(px(fluent::CONTROL_RADIUS))
    } else {
        button
    }
}

/// A card's second choice: outlined on the Mac, a chip fill and a stroke on Windows.
fn chip_button(button: Button, cx: &App) -> Button {
    let button = button.outline();
    if fluent::WINDOWS {
        let theme = cx.theme();
        control_button(button)
            .bg(theme.foreground.opacity(0.06))
            .border_color(fluent::stroke(theme.border, cx))
    } else {
        button
    }
}

/// A card's main action ("Approve and start", Allow, Submit): ember on every platform and in
/// every theme, as Send is. While `off`, the kit's disabled look stands.
fn go_button(button: Button, _off: bool, cx: &App) -> Button {
    crate::ui::ember_button(button, cx)
}

/// A sub-agent's step as the working bar words it ("Read src/auth.rs"), the start of a long one.
fn step_words(op: crate::activity::Op) -> Said {
    const MAX: usize = 90;
    let room = MAX.saturating_sub(op.verb.len() + 1);
    if op.verb.is_empty() {
        orch::preview(&op.text, MAX).into()
    } else if room == 0 {
        orch::preview(&format!("{} {}", op.verb, op.text), MAX).into()
    } else if op.text.is_empty() {
        op.verb
    } else {
        op.verb.and(" ", orch::preview(&op.text, room))
    }
}

/// What a sub-agent row shows, a phone's too.
pub struct SubAgentRow {
    /// Whose logo it wears: the agent running it.
    pub agent: Option<trek_core::AgentId>,
    /// "Sol: Review the cache design"
    pub label: Said,
    /// Where it stands, and what it's doing or why it failed.
    pub detail: Said,
    pub state: TaskState,
    pub elapsed: Option<std::time::Duration>,
    /// The thread it runs in, for one Trek runs.
    pub child: Option<String>,
    /// What it's doing, while it works: its latest calls, as the working bar shows its parent's.
    pub activity: Option<crate::working_bar::Group>,
    /// The row it works on now, for an earlier run of one of the agent's own woken again since
    /// (`SendMessage`): this row says so, and takes the user there.
    pub continued: Option<String>,
}

impl SubAgentRow {
    /// The row for transcript item `row_id` of `thread` (whose agent is `agent`).
    pub fn read(
        ws: &Workspace,
        thread: &str,
        agent: &trek_core::AgentId,
        row_id: &str,
        detail: &str,
        output: &str,
        status: ToolStatus,
    ) -> SubAgentRow {
        let by_status = match status {
            ToolStatus::Running => TaskState::Running,
            ToolStatus::Done => TaskState::Done,
            ToolStatus::Failed => TaskState::Failed,
            ToolStatus::Denied | ToolStatus::Interrupted => TaskState::Cancelled,
        };
        let with_error = |state: TaskState| match state {
            TaskState::Failed if !output.trim().is_empty() => {
                state.label().and(" · ", orch::preview(output, 140))
            }
            _ => state.label(),
        };
        // What it was asked, else only what it is.
        let asked = || match detail.trim().is_empty() {
            true => said!("workers-one"),
            false => detail.into(),
        };
        // A thread on another machine: the row as that machine reads it.
        if let Some((host, _)) = crate::machines::split_id(thread)
            && crate::machines::is_remote(thread)
        {
            if let Some(link) = ws.live.get(thread).and_then(|l| l.machine_subs.get(row_id)) {
                return SubAgentRow::of_machine(host, link);
            }
            // A machine too old to say more than the call: what the row has.
            let child = orch::task_of_row(row_id)
                .map(|c| crate::machines::local_id(host, c))
                .filter(|c| ws.thread(c).is_some());
            return SubAgentRow {
                agent: child
                    .as_ref()
                    .and_then(|c| ws.thread(c))
                    .map(|t| t.agent.clone()),
                label: asked(),
                detail: with_error(by_status),
                state: by_status,
                elapsed: None,
                child,
                activity: None,
                continued: None,
            };
        }
        if let Some(child) = orch::task_of_row(row_id) {
            let Some(t) = ws.thread(child) else {
                // Its thread is gone (deleted, or archived on its own): what the row kept.
                let state = if by_status == TaskState::Running {
                    TaskState::Cancelled
                } else {
                    by_status
                };
                return SubAgentRow {
                    agent: None,
                    label: detail.into(),
                    detail: with_error(state),
                    state,
                    elapsed: None,
                    child: None,
                    activity: None,
                    continued: None,
                };
            };
            let state = ws.task_state(child);
            let detail = match state {
                TaskState::Running => {
                    // Its latest step, worded as the working bar words it ("Read src/auth.rs").
                    let step = ws.live.get(child).and_then(|l| {
                        l.items.iter().rev().find_map(|i| match i {
                            Item::Tool { title, detail, .. } => Some(step_words(
                                crate::activity::op(title, detail, t.cwd.as_deref()),
                            )),
                            _ => None,
                        })
                    });
                    match step {
                        Some(step) => state.label().and(" · ", step),
                        None => state.label(),
                    }
                }
                other => with_error(other),
            };
            return SubAgentRow {
                agent: Some(t.agent.clone()),
                label: format!("{}: {}", ws.model_label(t), t.title).into(),
                detail,
                state,
                elapsed: Some(ws.task_elapsed(child)),
                child: Some(child.to_string()),
                activity: state
                    .live()
                    .then(|| crate::working_bar::child_group(ws, child))
                    .flatten(),
                continued: None,
            };
        }
        // One of the agent's own.
        let live = ws.live.get(thread);
        let task = live.and_then(|l| l.tasks.iter().find(|t| t.id == row_id));
        // Woken again since: where it stands is its latest run's, on the row that run has.
        let latest = task.filter(|t| t.resumed_by.is_some()).and_then(|t| {
            let l = live?;
            let mut at = t;
            for _ in 0..64 {
                match at
                    .resumed_by
                    .as_deref()
                    .and_then(|n| l.tasks.iter().find(|k| k.id == n))
                {
                    Some(next) => at = next,
                    None => break,
                }
            }
            (at.id != t.id).then_some(at)
        });
        if let (Some(t), Some(now)) = (task, latest) {
            let state = now.state();
            return SubAgentRow {
                agent: Some(agent.clone()),
                label: asked(),
                detail: if state.live() {
                    said!("sub-agent-woken-working")
                } else {
                    said!("sub-agent-woken", state = state.label())
                },
                state,
                elapsed: Some(
                    t.ended
                        .unwrap_or_else(std::time::Instant::now)
                        .saturating_duration_since(t.started),
                ),
                child: None,
                activity: None,
                continued: Some(now.id.clone()),
            };
        }
        let state = match task {
            Some(t) => t.state(),
            None => by_status,
        };
        let line = match task {
            Some(t) if state == TaskState::Running && !t.activity.is_empty() => {
                Said::from(&t.activity).and(" · ", said!("sub-agent-steps", count = t.tool_uses))
            }
            Some(t) if t.tool_uses > 0 => state
                .label()
                .and(" · ", said!("sub-agent-steps", count = t.tool_uses)),
            _ => with_error(state),
        };
        let cwd = ws.thread(thread).and_then(|t| t.cwd.clone());
        SubAgentRow {
            agent: Some(agent.clone()),
            label: asked(),
            detail: line,
            state,
            elapsed: task.map(|t| {
                t.ended
                    .unwrap_or_else(std::time::Instant::now)
                    .saturating_duration_since(t.started)
            }),
            child: None,
            activity: task.filter(|_| state.live()).and_then(|t| {
                crate::working_bar::steps_group(
                    &t.steps,
                    t.stepped.saturating_sub(t.steps.len()),
                    true,
                    cwd.as_deref(),
                )
            }),
            continued: None,
        }
    }
}

impl SubAgentRow {
    /// The row of a sub-agent of a thread on machine `host`, from what the machine says of it
    /// (`trek_remote::SubAgentLink`, worded there as `read` words it).
    fn of_machine(host: &str, link: &trek_remote::SubAgentLink) -> SubAgentRow {
        use trek_remote::SubAgentState as S;
        let state = match link.state {
            S::Running => TaskState::Running,
            S::NeedsYou => TaskState::NeedsYou,
            S::Done => TaskState::Done,
            S::Failed => TaskState::Failed,
            S::Stopped => TaskState::Cancelled,
        };
        let elapsed = match (link.since, link.took_secs) {
            (Some(since), _) if state.live() => Some(std::time::Duration::from_millis(
                (trek_core::store::now_ms() - since).max(0) as u64,
            )),
            (_, Some(secs)) => Some(std::time::Duration::from_secs(secs.into())),
            _ => None,
        };
        SubAgentRow {
            agent: Some(trek_core::AgentId::from_key(&link.agent.key)),
            label: Said::from(&link.label),
            detail: if link.detail.is_empty() {
                state.label()
            } else {
                Said::from(&link.detail)
            },
            state,
            elapsed,
            child: link
                .thread_id
                .as_deref()
                .map(|c| crate::machines::local_id(host, c)),
            activity: link
                .activity
                .as_ref()
                .filter(|_| state.live())
                .map(crate::working_bar::Group::from_wire),
            continued: link.continued.clone(),
        }
    }
}

/// Frames a second for a working sub-agent's breathing dot.
const PULSE_FPS: u64 = 5;
/// How often the transcript is drawn again for a row on screen that changes by itself
/// (`RowContext::redraw_every`): an opened sub-agent whose steps are followed as they come, a
/// closed one that says what it's doing, a time that counts seconds.
const FOLLOWS: Duration = Duration::from_millis(200);
const GLANCES: Duration = Duration::from_millis(500);
const COUNTS: Duration = Duration::from_secs(1);

/// The dot on a sub-agent's or a thread's logo, in a ring of the window's colour, as big as what
/// it's put in. While it `breathes` it fades slowly in and out by itself (`Window::paint_live`),
/// from `clock` (seconds) on.
fn state_dot(color: Hsla, ring: Hsla, breathes: bool, clock: f32) -> impl IntoElement {
    let paint = move |b: Bounds<Pixels>, opacity: f32, window: &mut Window| {
        window.paint_quad(gpui_kit::quad(
            b,
            b.size.width / 2.,
            color.opacity(opacity),
            px(2.),
            ring,
            Default::default(),
        ));
    };
    canvas(
        |_, _, _| {},
        move |b, _, window, cx| {
            if !breathes {
                return paint(b, 1., window);
            }
            let since = Instant::now();
            let every = Duration::from_millis(1000 / PULSE_FPS);
            window.paint_live(b, every, cx, move |b, window, _| {
                let at = clock + since.elapsed().as_secs_f32();
                let breath = 0.5 - 0.5 * (at * std::f32::consts::TAU / 2.4).cos();
                paint(b, 0.45 + 0.55 * breath, window)
            });
        },
    )
    .size_full()
}

/// `TREK_OPEN_BACKGROUND=1`: sub-agents' rows (and the background strip) open at launch, for
/// design review.
fn review_open() -> bool {
    static OPEN: std::sync::LazyLock<bool> =
        std::sync::LazyLock::new(|| std::env::var("TREK_OPEN_BACKGROUND").is_ok_and(|v| v == "1"));
    *OPEN
}

/// What a message of a thread on another machine carries (`RowContext::sent_there`).
struct SentThere<'a> {
    there: crate::there::There,
    /// Its text without the files it ends with.
    words: &'a str,
    files: Vec<crate::machines::parts::Attached>,
    message: crate::machines::parts::Message,
}

/// What's announced as an agent waits on the user, with `more` requests behind this one. A
/// region is announced only when its words change, so the count also tells the next request from
/// one that reads the same.
fn needs_you(name: &str, why: &str, more: usize) -> String {
    match more {
        0 => t!("turn-needs-you", name = name, why = why),
        _ => t!("turn-needs-you-more", name = name, why = why, more = more),
    }
}

/// The most of a request's own text in its card's spoken name; the card has the rest.
const SPOKEN_REQUEST_MAX: usize = 400;

/// An approval card's name for a screen reader: what's asked and what it would act on. A long
/// command is cut, and says so.
fn spoken_request(heading: &str, detail: &str) -> String {
    let detail = detail.trim();
    if detail.is_empty() {
        return heading.to_string();
    }
    match detail.char_indices().nth(SPOKEN_REQUEST_MAX) {
        Some((end, _)) => t!(
            "approval-spoken-cut",
            heading = heading,
            start = &detail[..end]
        ),
        None => format!("{heading}. {detail}"),
    }
}

/// What every row of one render shares.
struct RowContext {
    workspace: Entity<Workspace>,
    thread: String,
    scope: Scope,
    agent: trek_core::AgentId,
    model: Option<String>,
    /// A turn is running: nothing can be taken back yet.
    busy: bool,
    /// Where the last turn ended (its actions stay in view).
    last_end: Option<usize>,
    /// The thread's folder is in a git repository (it gets file checkpoints).
    in_repo: bool,
    /// The thread's worktree is missing: no files can be restored until it's back.
    worktree_missing: bool,
    text_size: Pixels,
    /// A line of a message at that size, as the window draws it (on whole device pixels).
    line: Pixels,
    /// The column's widest (`Workspace::column`).
    column: Pixels,
    cwd: Option<std::path::PathBuf>,
    /// Folder icons' tint in path chips: the thread's project colour.
    folder: Option<Hsla>,
    /// The search-result tint fades (the window is in front and motion isn't reduced).
    animate: bool,
    /// Working sub-agents' dots breathe, at `clock` (seconds).
    pulse: bool,
    clock: f32,
    /// `ThreadView::redraw`, for the rows of this render to ask (`redraw_every`).
    redraw: Rc<Cell<Option<Duration>>>,
    /// `ThreadView::open_prs`, for the rows of this render to add to.
    open_prs: Rc<RefCell<Vec<String>>>,
    /// How to tell a turn ran the project's verification CLI, when it has one.
    verify_probe: Option<trek_core::verification::Probe>,
    /// The answer still streaming in, by item index.
    streaming: Option<usize>,
    /// The thread is a study session (it works in a learner's study folder).
    study: bool,
    /// The thread is a board's own: Trek writes it, so there's no turn to undo, retry or fork.
    around: Option<Around>,
}

impl SentThere<'_> {
    /// Its files, as chips, and its videos, under the message.
    fn element(self, ix: usize, cx: &App) -> Vec<AnyElement> {
        use crate::machines::parts::Attached;
        let mut out = vec![];
        if !self.files.is_empty() {
            let machine = self.there.machine(cx);
            let chips = self.files.iter().enumerate().map(|(i, f)| {
                let id = ("user-file", ix * 100 + i);
                match f {
                    Attached::Here(path) => crate::attachments::sent_file_chip(id, path, cx),
                    Attached::There(path) => {
                        crate::there::sent_file(id, std::path::Path::new(path), &machine, cx)
                    }
                }
            });
            out.push(
                h_flex()
                    .max_w(relative(0.78))
                    .gap(px(6.))
                    .flex_wrap()
                    .justify_end()
                    .children(chips)
                    .into_any_element(),
            );
        }
        if !self.message.videos.is_empty() {
            let videos = crate::there::Videos {
                there: self.there,
                ix,
                videos: self.message.videos,
            };
            out.push(videos.into_any_element());
        }
        out
    }
}

/// All the agent says in the reply the item at `ix` of `thread` is part of: from the message it
/// answers to the next one, or the end of its turn.
pub(crate) fn reply_at(
    workspace: &Entity<Workspace>,
    thread: &str,
    cwd: Option<std::path::PathBuf>,
    ix: usize,
) -> crate::md::Reply {
    let (workspace, thread) = (workspace.downgrade(), thread.to_string());
    crate::md::Reply::new(move |cx| {
        let Some(ws) = workspace.upgrade() else {
            return vec![];
        };
        let ws = ws.read(cx);
        let Some(live) = ws.live.get(&thread) else {
            return vec![];
        };
        let remote = crate::machines::is_remote(&thread);
        trek_core::rewind::reply_around(&live.items, ix)
            .filter_map(|at| match &live.items[at] {
                Item::Assistant { text } => Some((at, SharedString::from(text.clone()))),
                _ => None,
            })
            .map(|(at, text)| {
                let place = match remote {
                    true => crate::there::Place::There(crate::there::There {
                        thread: thread.clone(),
                        item: live.items.id_at(at).unwrap_or_default().to_string(),
                    }),
                    false => crate::there::Place::Here(cwd.clone()),
                };
                (place, text)
            })
            .collect()
    })
}

impl RowContext {
    /// The item at `ix`, when the thread runs on another machine: its files are there.
    fn there(&self, ix: usize, cx: &App) -> Option<crate::there::There> {
        if !crate::machines::is_remote(&self.thread) {
            return None;
        }
        let live = self.workspace.read(cx).live.get(&self.thread);
        Some(crate::there::There {
            thread: self.thread.clone(),
            item: live
                .and_then(|l| l.items.id_at(ix))
                .unwrap_or_default()
                .to_string(),
        })
    }

    /// Where the files the item at `ix` names are.
    fn place(&self, ix: usize, cx: &App) -> crate::there::Place {
        match self.there(ix, cx) {
            Some(there) => crate::there::Place::There(there),
            None => crate::there::Place::Here(self.cwd.clone()),
        }
    }

    /// The pictures and videos of the message at `ix`, and the files it ends with, when the
    /// thread runs on another machine; and what of `said` is its words.
    fn sent_there<'a>(&self, ix: usize, said: &'a str, cx: &App) -> Option<SentThere<'a>> {
        use crate::machines::parts::Attached;
        let there = self.there(ix, cx)?;
        let ws = self.workspace.read(cx);
        let message = ws
            .live
            .get(&self.thread)
            .and_then(|l| l.machine.messages.get(&there.item))
            .cloned()
            .unwrap_or_default();
        let sent = crate::machines::split_id(&self.thread)
            .and_then(|(host, _)| ws.machines.get(host))
            .map(|m| &m.entry.sent[..])
            .unwrap_or_default();
        let (words, files) = trek_core::media::split_attached_by(said, |raw| {
            crate::there::names_file(said, raw, sent).then(|| raw.into())
        });
        let video = |f: &std::path::Path| {
            message.videos.iter().any(|v| match v {
                Attached::Here(path) => path == f,
                Attached::There(path) => std::path::Path::new(path) == f,
            })
        };
        Some(SentThere {
            words,
            files: files
                .into_iter()
                .filter(|f| !video(f))
                .map(|f| {
                    let here = sent.iter().any(|c| std::path::Path::new(&c.here) == f);
                    match here {
                        true => Attached::Here(f),
                        false => Attached::There(f.to_string_lossy().into_owned()),
                    }
                })
                .collect(),
            message,
            there,
        })
    }

    /// A row on screen changes by itself this often: the transcript is drawn again for it, while
    /// it's in sight.
    fn redraw_every(&self, every: Duration) {
        let sooner = self.redraw.get().map_or(every, |asked| asked.min(every));
        self.redraw.set(Some(sooner));
    }
}

impl Render for ThreadView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered(if self.scope == Scope::Beside {
            "ThreadView:beside"
        } else {
            "ThreadView"
        });
        self.draws += 1;
        if let Some((.., field, _)) = &self.sub_message {
            let words = t!("sub-agent-message-placeholder");
            crate::ui::keep_placeholder(field, words, window, cx);
        }
        self.make_room_for_pictures(window, cx);
        // The rows about to be drawn say how soon they want it again.
        self.drawn = true;
        self.redraw.set(None);
        self.open_prs.borrow_mut().clear();
        let ticks = {
            let view = cx.entity().downgrade();
            canvas(
                |_, _, _| {},
                move |_, _, window, cx| {
                    crate::md::laid_out(window, cx);
                    let _ = view.update(cx, |this, cx| {
                        this.keep_ticking(cx);
                        this.tell_open_prs(cx);
                    });
                },
            )
            .absolute()
            .size_0()
        };
        // A document too big to keep goes once it's off screen, not only when another is built.
        let draws = self.draws;
        drop(self.md.trim(|_, m| m.drawn + MD_ON_SCREEN > draws));
        let rows = self.rows(cx);
        let footer = self.live_footer(window, cx);
        // Where the last row ends is noted as it's laid out below; until then (and when it's out
        // of view, or a card sits under it) there's no tail.
        let (tail, card_tail) = (self.tail.clone(), self.card_tail.clone());
        let forget = canvas(
            move |_, _, _| {
                tail.set(None);
                card_tail.set(None);
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        let room = {
            let room = self.room.clone();
            canvas(move |b, _, _| room.set(b.size.height), |_, _, _, _| {})
                .absolute()
                .inset_0()
        };
        let nothing = rows.rows.is_empty() || self.coming_back;
        let (Some(thread), false) = (self.current.clone(), nothing) else {
            return v_flex()
                .size_full()
                .relative()
                .child(forget)
                .child(room)
                .child(self.empty_state(cx))
                .children(footer)
                .child(ticks);
        };
        // Where the last row's end is noted: for the working bar, or with a card up, for it.
        let tail = if footer.is_none() {
            (self.tail.clone(), px(0.))
        } else {
            (self.card_tail.clone(), px(CARD_GAP))
        };
        let footer = footer.map(|f| crate::working_bar::lifted(self.card_tail.clone(), f));
        let last = rows.rows.len() - 1;
        let view = cx.entity().downgrade();
        let ws = self.workspace.read(cx);
        let t = ws.thread(&thread);
        let streaming = ws.live.get(&thread).and_then(|l| l.streaming);
        let cwd = ws
            .cwd_in(&self.scope)
            // A thread on another machine runs in a folder there.
            .filter(|_| !crate::machines::is_remote(&thread));
        let at = RowContext {
            workspace: self.workspace.clone(),
            scope: self.scope.clone(),
            agent: t
                .map(|t| t.agent.clone())
                .unwrap_or(trek_core::AgentId::ClaudeCode),
            model: t.and_then(|t| t.model.clone()),
            busy: ws.turn_running(&thread),
            last_end: ws
                .live
                .get(&thread)
                .and_then(|l| l.items.iter().rposition(trek_core::rewind::ends_turn)),
            in_repo: crate::system::lately::in_repo(t.and_then(|t| t.cwd.as_deref()), cx),
            worktree_missing: t
                .and_then(|t| t.worktree.as_ref())
                .is_some_and(|w| crate::system::lately::worktree_missing(w, cx)),
            thread,
            text_size: px(ws.settings.appearance.transcript_font_size()),
            line: window
                .pixel_snap(px(ws.settings.appearance.transcript_font_size()) * MESSAGE_LINE),
            column: ws.column(),
            cwd,
            folder: t.and_then(|t| ws.thread_project_tint(t, cx)),
            animate: self.animate(window, cx),
            pulse: self.animate(window, cx),
            redraw: self.redraw.clone(),
            open_prs: self.open_prs.clone(),
            clock: (std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() % 1_000_000)
                .unwrap_or(0) as f32)
                / 1000.,
            verify_probe: t.and_then(|t| ws.verify_probe(t)),
            streaming,
            study: ws.is_study_session_in(&self.scope),
            around: (self.around.clone())
                .filter(|_| self.scope == Scope::Design && t.is_some_and(|t| t.editor_chat)),
        };
        // While the turn runs (text streaming in, the bar's hiker, tool rows), the window draws
        // what it brings at most 33 times a second: half the frames of a 60 Hz display, the
        // same words on screen. Scrolling or typing meanwhile draws at once (`pace_frames`).
        if at.busy {
            window.pace_frames(TURN_FRAME_PACE);
        }
        let flash = self.flash;
        let jump = self.jump_to_latest(window, cx);
        let trail = if at.study {
            let thread = at.thread.clone();
            self.study_trail(&thread, cx)
                .map(|t| crate::study::trail_strip(&t, at.column, cx))
        } else {
            None
        };
        let selection = self.selection_bar(&at.thread, cx);
        let announcer = self.turn_announcer(&at, cx);
        v_flex()
            .size_full()
            .relative()
            .child(forget)
            .child(room)
            .child(announcer)
            .children(trail)
            .child(
                div()
                    .id("transcript-scroll")
                    .test_support()
                    .capture_action(cx.listener(
                        |this, _: &gpui_kit::base::input::SelectAll, window, cx| {
                            this.listen_for_selection_keys(window, cx);
                            this.selection_finished(cx);
                        },
                    ))
                    .relative()
                    .flex_1()
                    .min_h_0()
                    // The right button offers what can be done with the selected text and the
                    // link under it, and nothing elsewhere. Both are read as the menu opens: the
                    // press on an item clears the selection before the item acts.
                    .context_menu(|menu, window, cx| {
                        let text = gpui_kit::base::TextSelection::selected_text(window, cx)
                            .trim()
                            .to_string();
                        let link = gpui_kit::base::GlobalState::right_pressed_link(window, cx);
                        menu.when(!text.is_empty(), |menu| {
                            menu.item(
                                PopupMenuItem::new(t!("connections-copy"))
                                    .action(Box::new(gpui_kit::base::input::Copy))
                                    .on_click(move |_, _, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            text.clone(),
                                        ))
                                    }),
                            )
                        })
                        .when_some(link, |menu, link| {
                            menu.item(PopupMenuItem::new(t!("connections-copy-link")).on_click(
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        link.to_string(),
                                    ))
                                },
                            ))
                        })
                    })
                    // Register before MessageScroller's mask consumes wheel
                    // events in capture. The menu itself paints deferred.
                    .children(selection)
                    .child(
                        MessageScroller::new(
                            "transcript",
                            self.scroller.clone(),
                            move |ix, _, cx| match rows.rows.get(ix).cloned() {
                                Some(row) => {
                                    // An answer in parts flashes all of them.
                                    let flash = flash
                                        .filter(|(at, _)| flashes(&rows.rows, *at, ix))
                                        .map(|(_, seq)| seq);
                                    let el = ThreadView::render_row(row, ix, flash, &view, &at, cx);
                                    match Some(tail.clone()).filter(|_| ix == last) {
                                        Some((tail, gap)) => v_flex()
                                            .w_full()
                                            .child(el)
                                            .child(
                                                canvas(
                                                    move |b, _, _| tail.set(Some(b.bottom() + gap)),
                                                    |_, _, _, _| {},
                                                )
                                                .w_full()
                                                .h(px(0.)),
                                            )
                                            .into_any_element(),
                                        None => el,
                                    }
                                }
                                None => div().into_any_element(),
                            },
                        )
                        .with_list_style(StyleRefinement::default().pt_4().pb(px(TAIL_ROOM)))
                        // A row's column has the pane's room beside it, as the composer's has.
                        .with_row_style(StyleRefinement::default().px_0().pb_0())
                        .jump_button(false),
                    )
                    .children(jump),
            )
            .children(footer)
            .child(ticks)
    }
}

/// The longest a frame the running turn brings waits (`Window::pace_frames`): every second tick
/// of a 60 Hz display, every fourth of a 120 Hz one (a hair under their 33.3 ms, so a tick's
/// jitter doesn't push the frame to the tick after).
pub const TURN_FRAME_PACE: std::time::Duration = std::time::Duration::from_millis(30);

/// Between the transcript's last row and a card lifted up under it.
const CARD_GAP: f32 = 12.;

/// Room under the transcript's last line, so it ends clear of the working bar and composer. As
/// tall as the "Jump to latest" band: scrolling up a little shows the band in that room, under
/// the last line rather than over it.
const TAIL_ROOM: f32 = JUMP_FADE + JUMP_BAND;
/// The band "Jump to latest" sits in while the reader is scrolled up: the text above fades into
/// it over `JUMP_FADE`, and the button has the solid rest to itself, never lying over a line.
pub const JUMP_FADE: f32 = 16.;
const JUMP_BAND: f32 = 36.;
const JUMP_IN: std::time::Duration = std::time::Duration::from_millis(200);

impl ThreadView {
    /// While the reader is scrolled up, a band across the transcript's foot with the button that
    /// brings them back down. It eases in and out (at once with reduced motion).
    fn jump_to_latest(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let away = self.scroller.read(cx).is_scrolled_up();
        let pace = if self.animate(window, cx) {
            crate::motion::scaled(JUMP_IN)
        } else {
            std::time::Duration::ZERO
        };
        let shown: f32 = gpui_kit::base::motion::transition(
            "transcript-jump",
            if away { 1. } else { 0. },
            gpui_kit::base::motion::Transition::new(pace),
            window,
            cx,
        );
        if shown <= 0. {
            return None;
        }
        let theme = cx.theme();
        let bg = theme.background;
        let scroller = self.scroller.clone();
        let button = Button::new("jump-to-latest")
            .secondary()
            .small()
            .icon(IconName::ArrowDown)
            .tooltip(t!("thread-jump-latest"))
            .rounded(px(fluent::control(theme.radius_full().as_f32())))
            .border_1()
            .border_color(theme.border)
            .bg(bg)
            .disabled(!away)
            .on_click(move |_, _, cx| scroller.update(cx, |s, cx| s.scroll_to_end(cx)));
        Some(
            v_flex()
                .id("transcript-foot")
                .test_support()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(JUMP_FADE + JUMP_BAND))
                .opacity(shown)
                // It covers the rows under it: clicks and hovers stop here (a hidden path chip
                // mustn't open), the wheel still scrolls the transcript.
                .block_mouse_except_scroll()
                .child(div().w_full().h(px(JUMP_FADE)).bg(linear_gradient(
                    180.,
                    linear_color_stop(bg.opacity(0.), 0.),
                    linear_color_stop(bg, 1.),
                )))
                .child(
                    h_flex()
                        .w_full()
                        .flex_1()
                        .justify_center()
                        .items_center()
                        .bg(bg)
                        .pb(px(4. * (1. - shown))) // scale: ok, eased into place
                        .child(button),
                )
                .into_any_element(),
        )
    }
}

#[cfg(any(test, feature = "test-support", feature = "shots"))]
impl ThreadView {
    /// The parsed answers this view holds, as `perf mem` logs them: the thread on screen's
    /// documents and their source text, and those parked with threads off screen.
    pub fn held(&self, _: &App) -> String {
        let text = |md: &Documents| md.values().map(|m| m.text.len()).sum::<usize>();
        let parked: usize = self.stashed.values().map(|s| s.md.len()).sum();
        let parked_text: usize = self.stashed.values().map(|s| text(&s.md)).sum();
        let parked_weight: usize = self.stashed.values().map(|s| s.md.bytes()).sum();
        format!(
            "md_docs={} md_text_kb={} md_weight_kb={} md_parked_threads={} md_parked_docs={parked} md_parked_text_kb={} md_parked_weight_kb={}",
            self.md.len(),
            text(&self.md) / 1024,
            self.md.bytes() / 1024,
            self.stashed.len(),
            parked_text / 1024,
            parked_weight / 1024
        )
    }
}

/// The parsed documents a view holds, for tests: how many and what they're reckoned to weigh.
#[cfg(any(test, feature = "test-support"))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownHeld {
    /// The thread on screen's: (documents, weight).
    pub on_screen: (usize, usize),
    /// Each parked thread's, the one left longest ago first: (thread, documents, weight).
    pub parked: Vec<(String, usize, usize)>,
    /// What the thread on screen may keep, one document's most, and what the parked ones may
    /// keep together.
    pub budget: usize,
    pub cap: usize,
    pub parked_budget: usize,
}

#[cfg(any(test, feature = "test-support"))]
impl ThreadView {
    pub fn markdown_held(&self) -> MarkdownHeld {
        MarkdownHeld {
            on_screen: (self.md.len(), self.md.bytes()),
            parked: (self.stash_order.iter())
                .filter_map(|id| Some((id.clone(), self.stashed.get(id)?)))
                .map(|(id, s)| (id, s.md.len(), s.md.bytes()))
                .collect(),
            budget: MD_BUDGET,
            cap: MD_CAP,
            parked_budget: PARKED_BUDGET,
        }
    }

    /// Scroll the transcript to row `row`, as a reader going up or down to it would.
    pub fn scroll_to_row(&mut self, row: usize, cx: &mut Context<Self>) {
        self.scroller
            .update(cx, |s, cx| _ = s.scroll_to_item(row, cx));
    }

    /// The transcript's list, to scroll it as its bar does.
    #[cfg(any(test, feature = "test-support"))]
    pub fn list(&self, cx: &App) -> gpui_kit::ListState {
        self.scroller.read(cx).list_state().clone()
    }

    /// Scroll the transcript to its first row, as a reader going back up would.
    pub fn scroll_to_top(&mut self, cx: &mut Context<Self>) {
        self.scroller
            .update(cx, |s, cx| _ = s.scroll_to_item(0, cx));
    }

    /// How often the transcript is drawn again for what's on screen, while anything there asks.
    pub fn ticker(&self) -> Option<Duration> {
        self._ticker.as_ref().map(|(every, _)| *every)
    }

    /// The question card's masked field for its `n`th secret question.
    pub fn secret_field(&self, n: usize) -> Entity<InputState> {
        self.secrets.1[n].0.clone()
    }

    /// Subscriptions this view holds besides its scroller's and its secret fields' own: the same
    /// however many threads it has shown.
    pub fn subscription_count(&self) -> usize {
        self._subscriptions.len()
    }

    /// The scroller on screen, to check what observes it.
    pub fn scroller(&self) -> Entity<MessageScrollerState> {
        self.scroller.clone()
    }

    /// The open confirmation's files: "checking", "changes: <paths>", "unavailable" or
    /// "failed"; `None` when none is open.
    pub fn confirm_files(&self) -> Option<String> {
        self.confirm.as_ref().map(|c| match &c.files {
            Files::Checking => "checking".to_string(),
            Files::Changes(v) => format!(
                "changes: {}",
                v.iter()
                    .map(|f| f.path.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            Files::Unavailable(_) => "unavailable".to_string(),
            Files::Failed(e) => format!("failed: {e}"),
        })
    }

    /// Markdown documents built so far.
    pub fn markdown_states(&self) -> usize {
        self.md.len()
    }

    /// The markdown documents built so far, by where their item is in the transcript now (a long
    /// answer's parts in order).
    pub fn markdown_documents(&self, cx: &App) -> Vec<(usize, Entity<TextViewState>)> {
        let ws = self.workspace.read(cx);
        let Some(l) = self.current.as_ref().and_then(|id| ws.live.get(id)) else {
            return vec![];
        };
        let mut docs: Vec<_> = self
            .md
            .values()
            .filter_map(|m| Some((l.items.position(&m.item)?, m.part, m.state.clone())))
            .collect();
        docs.sort_by_key(|(ix, part, _)| (*ix, *part));
        docs.into_iter().map(|(ix, _, state)| (ix, state)).collect()
    }

    /// The turns' changes as their cards list them, in order: "changes (2): +3 −1", then
    /// "  NOTES.md new +3 −0" per file. Only what has been worked out (cards drawn).
    pub fn describe_changes(&self, cx: &App) -> Vec<String> {
        let ws = self.workspace.read(cx);
        let thread = self.current.clone().unwrap_or_default();
        let Some(live) = ws.live.get(&thread) else {
            return vec![];
        };
        let mut out = vec![];
        for (ix, item) in live.items.iter().enumerate() {
            let (Item::TurnEnd { .. }, Some(c)) = (item, ws.turn_changes(&thread, ix)) else {
                continue;
            };
            let (a, r) = c.totals();
            out.push(format!("changes ({}): +{a} −{r}", c.files.len()));
            for f in &c.files {
                let status = match &f.status {
                    trek_core::changes::FileStatus::Added => "new".to_string(),
                    trek_core::changes::FileStatus::Modified => "changed".to_string(),
                    trek_core::changes::FileStatus::Deleted => "deleted".to_string(),
                    trek_core::changes::FileStatus::Renamed { from } => format!("from {from}"),
                };
                let lines = match (f.binary, f.lines_known) {
                    (true, _) => "binary".to_string(),
                    (false, true) => format!("+{} −{}", f.added, f.removed),
                    (false, false) => "?".to_string(),
                };
                out.push(format!("  {} {status} {lines}", f.path));
            }
        }
        out
    }

    /// The sub-agents the transcript shows at work, by the row each stands for (the call it works
    /// under, or `orchestrate::task_row` of Trek's): its live rows, an earlier run's row of one
    /// woken since (which points onward) aside. What `Workspace::sub_agents_at_work` lists.
    pub fn working_sub_agent_rows(&self, cx: &App) -> Vec<String> {
        let ws = self.workspace.read(cx);
        let thread = self.current.clone().unwrap_or_default();
        let (Some(live), Some(t)) = (ws.live.get(&thread), ws.thread(&thread)) else {
            return vec![];
        };
        self.rows(cx)
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::SubAgent { ix, .. } => match live.items.get(*ix) {
                    Some(Item::Tool {
                        id,
                        detail,
                        output,
                        status,
                        ..
                    }) => {
                        let sub =
                            SubAgentRow::read(ws, &thread, &t.agent, id, detail, output, *status);
                        (sub.state.live() && sub.continued.is_none()).then(|| id.clone())
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// The rows as text: "user", "assistant", "group: Ran 1 command" (with "  tool: Read" lines
    /// under an open group), "subagent: Sol: Review (Running)" (with "  Read src/main.rs" lines
    /// of its activity, opened), "wake", "end", "notice", "error".
    pub fn describe(&self, cx: &App) -> Vec<String> {
        let ws = self.workspace.read(cx);
        let thread = self.current.clone().unwrap_or_default();
        let agent = ws
            .thread(&thread)
            .map(|t| t.agent.clone())
            .unwrap_or(trek_core::AgentId::ClaudeCode);
        let items = ws
            .live
            .get(&thread)
            .map(|l| l.items.to_vec())
            .unwrap_or_default();
        let line = |row: &Row, out: &mut Vec<String>, indent: &str| {
            out.push(match row {
                Row::SubAgent { ix, .. } => match items.get(*ix) {
                    Some(Item::Tool {
                        id,
                        detail,
                        output,
                        status,
                        ..
                    }) => {
                        let sub =
                            SubAgentRow::read(ws, &thread, &agent, id, detail, output, *status);
                        format!("{indent}subagent: {} ({})", sub.label, sub.detail)
                    }
                    _ => format!("{indent}subagent"),
                },
                Row::Wake { .. } => format!("{indent}wake"),
                Row::User { .. } => format!("{indent}user"),
                Row::TurnEnd { .. } => format!("{indent}end"),
                Row::Assistant {
                    part: 0,
                    last: true,
                    ..
                } => format!("{indent}assistant"),
                Row::Assistant { part, .. } => format!("{indent}assistant part {}", part + 1),
                Row::Reasoning { .. } => format!("{indent}thought"),
                Row::Tool { activity, .. } => format!(
                    "{indent}tool{}",
                    activity
                        .as_ref()
                        .map(|a| format!(" ({a})"))
                        .unwrap_or_default()
                ),
                Row::ToolGroup {
                    summary,
                    trouble,
                    running,
                    ..
                } => format!(
                    "{indent}group: {summary}{}{}",
                    trouble
                        .as_ref()
                        .map(|t| format!(" · {t}"))
                        .unwrap_or_default(),
                    if *running { " (running)" } else { "" }
                ),
                Row::Notice { .. } => format!("{indent}notice"),
                Row::Error { .. } => format!("{indent}error"),
                Row::Limit { .. } => format!("{indent}limit"),
                Row::Handoff { .. } => format!("{indent}handoff"),
                Row::Pr { .. } => format!("{indent}pr-card"),
                Row::Paper { .. } => format!("{indent}paper-card"),
                Row::Lineage { ix } => match items.get(*ix) {
                    Some(Item::Tool { id, detail, .. }) => match LineageRow::read(ws, id, detail) {
                        Some(l) => format!(
                            "{indent}lineage: {}: {}{}",
                            l.label,
                            l.title,
                            l.state
                                .map(|s| format!(" ({})", s.label()))
                                .unwrap_or_default()
                        ),
                        None => format!("{indent}lineage"),
                    },
                    _ => format!("{indent}lineage"),
                },
            });
        };
        let mut out = vec![];
        for row in self.rows(cx).rows.iter() {
            line(row, &mut out, "");
            if let Row::ToolGroup {
                open: true, tools, ..
            } = row
            {
                for t in tools {
                    line(t, &mut out, "  ");
                }
            }
            if let (
                Row::SubAgent { open: true, .. },
                Some(Item::Tool {
                    id,
                    detail,
                    output,
                    status,
                    ..
                }),
            ) = (row, items.get(row.item()))
            {
                let sub = SubAgentRow::read(ws, &thread, &agent, id, detail, output, *status);
                out.extend(
                    sub.activity
                        .iter()
                        .flat_map(|g| g.describe())
                        .map(|l| format!("  {l}")),
                );
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{
        PART_MIN, Row, SPLIT_FROM, Slot, answer_parts, handoff_name, layout, notice_fix, part_of,
        row_of, split_long_messages, whole_note,
    };

    /// Two requests in a row that read the same are announced apart.
    #[test]
    fn the_next_request_is_announced_too() {
        let said = |more| super::needs_you("Mock", "Waiting: edit mod.rs?", more);
        assert_eq!(said(0), "Mock needs you. Waiting: edit mod.rs?");
        assert_eq!(
            said(1),
            "Mock needs you. Waiting: edit mod.rs? 1 more after it."
        );
        assert_ne!(said(1), said(2));
    }

    /// An approval card says its command in full, and that there's more of one too long to say.
    #[test]
    fn a_card_is_named_by_its_request() {
        assert_eq!(
            super::spoken_request("Mock wants to: Edit", " "),
            "Mock wants to: Edit"
        );
        assert_eq!(
            super::spoken_request("Mock wants to: Run command", "cargo test"),
            "Mock wants to: Run command. cargo test"
        );
        let long = super::spoken_request("Mock wants to: Run command", &"é".repeat(5000));
        assert!(long.ends_with("… There's more in the card.") && long.chars().count() < 500);
    }

    /// Codex's notice that its Windows sandbox needs setting up carries the way to do it: run
    /// codex in Trek's terminal, where it asks. Other notices carry nothing.
    #[test]
    fn a_note_reads_as_one_text() {
        let said = |detail| whole_note("Worked on Studio", detail).to_string();
        assert_eq!(said(""), "Worked on Studio");
        assert_eq!(said("in trek/tides"), "Worked on Studio in trek/tides");
        assert_eq!(said("Stayed there: a"), "Worked on Studio. Stayed there: a");
    }

    #[test]
    fn the_sandbox_notice_offers_to_run_codex() {
        assert_eq!(
            notice_fix(trek_agents::CODEX_SANDBOX_SETUP_NOTICE),
            Some(("Set up in Terminal".to_string(), "codex"))
        );
        assert!(trek_agents::CODEX_SANDBOX_SETUP_NOTICE.contains("Set up in Terminal"));
        assert_eq!(notice_fix("Interrupted."), None);
    }
    use trek_core::AgentId;
    use trek_core::store::{Item, ToolStatus};

    #[test]
    fn handoff_sides_name_the_agent_with_its_model() {
        assert_eq!(
            handoff_name(&AgentId::ClaudeCode, Some("Opus 5.5")),
            "Claude Opus 5.5"
        );
        assert_eq!(handoff_name(&AgentId::Codex, Some("Sol")), "Codex Sol");
        assert_eq!(
            handoff_name(&AgentId::Codex, Some("GPT-5.6-Sol")),
            "GPT-5.6-Sol"
        );
        assert_eq!(
            handoff_name(&AgentId::Direct("mock".into()), Some("Mock Swift")),
            "Mock Swift"
        );
        assert_eq!(
            handoff_name(&AgentId::Direct("mock-relay".into()), Some("Relay Swift")),
            "Relay Swift"
        );
        assert_eq!(handoff_name(&AgentId::Codex, None), "Codex");
    }

    fn user(t: &str) -> Item {
        Item::User {
            text: t.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        }
    }
    fn said(t: &str) -> Item {
        Item::Assistant { text: t.into() }
    }
    fn thought(t: &str) -> Item {
        Item::Reasoning { text: t.into() }
    }
    fn tool(id: &str) -> Item {
        Item::Tool {
            id: id.into(),
            title: "Ran ls".into(),
            detail: String::new(),
            output: String::new(),
            status: ToolStatus::Done,
        }
    }

    #[test]
    fn tool_calls_and_finished_thoughts_fold_into_one_row() {
        let items = [
            user("go"),
            thought("plan"),
            tool("a"),
            tool("b"),
            said("done"),
            Item::TurnEnd {
                at: 1,
                took_secs: 2,
            },
        ];
        let (slots, item_row) = layout(&items, None);
        assert_eq!(
            slots,
            [
                Slot::Item(0),
                Slot::Group(vec![1, 2, 3]),
                Slot::Item(4),
                Slot::Item(5)
            ]
        );
        assert_eq!(item_row, [0, 1, 1, 1, 2, 3]);
        // A message hit on the answer lands on its own row, past the folded group.
        assert_eq!(row_of(&item_row, slots.len(), 4), Some(2));
    }

    #[test]
    fn empty_and_live_thoughts_point_at_the_next_row() {
        // An empty thought between two messages; a live one at the tail.
        let items = [
            user("go"),
            thought(" "),
            said("answer"),
            tool("a"),
            thought("still thinking"),
        ];
        let (slots, item_row) = layout(&items, Some(4));
        assert_eq!(slots, [Slot::Item(0), Slot::Item(2), Slot::Group(vec![3])]);
        assert_eq!(item_row[1], 1);
        // The live thought sits inside the open group (it isn't flushed yet), so it maps there.
        assert_eq!(item_row[4], 2);
        // Nothing after it: clamped to the last row.
        let items = [user("go"), thought("live")];
        let (slots, item_row) = layout(&items, Some(1));
        assert_eq!(slots, [Slot::Item(0)]);
        assert_eq!(row_of(&item_row, slots.len(), 1), Some(0));
        assert_eq!(row_of(&item_row, slots.len(), 9), Some(0));
        assert_eq!(row_of(&[], 0, 0), None);
    }

    #[test]
    fn sub_agents_get_rows_of_their_own_and_stand_for_the_call_that_started_them() {
        let call = |status| Item::Tool {
            id: "c".into(),
            title: "mcp__trek-orchestrate__delegate_task".into(),
            detail: String::new(),
            output: String::new(),
            status,
        };
        let task = Item::Tool {
            id: trek_core::orchestrate::task_row("child"),
            title: "Sub-agent".into(),
            detail: "Review".into(),
            output: String::new(),
            status: ToolStatus::Running,
        };
        let native = Item::Tool {
            id: "n".into(),
            title: "Subagent".into(),
            detail: "Scout".into(),
            output: String::new(),
            status: ToolStatus::Running,
        };
        let items = [
            user("go"),
            tool("a"),
            call(ToolStatus::Running),
            task,
            tool("b"),
            native,
            said("done"),
        ];
        let (slots, item_row) = layout(&items, None);
        assert_eq!(
            slots,
            [
                Slot::Item(0),
                Slot::Group(vec![1]),
                Slot::Item(3),
                Slot::Group(vec![4]),
                Slot::Item(5),
                Slot::Item(6)
            ]
        );
        assert_eq!(
            item_row[2], 2,
            "the hidden call maps to the sub-agent's row"
        );
        // A call that failed started nothing: it shows, with why.
        let (slots, _) = layout(&[call(ToolStatus::Failed)], None);
        assert_eq!(slots, [Slot::Group(vec![0])]);
    }

    #[test]
    fn groups_split_at_messages() {
        let items = [
            tool("a"),
            said("between"),
            thought("t"),
            tool("b"),
            user("next"),
        ];
        let (slots, item_row) = layout(&items, None);
        assert_eq!(
            slots,
            [
                Slot::Group(vec![0]),
                Slot::Item(1),
                Slot::Group(vec![2, 3]),
                Slot::Item(4)
            ]
        );
        assert_eq!(item_row, [0, 1, 2, 2, 3]);
    }

    /// `n` paragraphs of about 300 bytes, numbered.
    fn paragraphs(n: usize) -> String {
        (0..n)
            .map(|i| {
                format!(
                    "Paragraph {i}: {}\n\n",
                    "the retry loop backs off and the log lines up. ".repeat(6)
                )
            })
            .collect()
    }

    #[test]
    fn a_short_answer_is_one_part() {
        assert_eq!(answer_parts(&paragraphs(3)), Vec::<usize>::new());
        // Just under the line, however many paragraphs it has.
        let text = paragraphs(40);
        assert_eq!(answer_parts(&text[..SPLIT_FROM - 1]), Vec::<usize>::new());
    }

    #[test]
    fn a_long_answer_is_cut_at_paragraphs_into_parts_of_at_least_the_minimum() {
        let text = paragraphs(60);
        let cuts = answer_parts(&text);
        assert!(cuts.len() >= 5, "{} parts", cuts.len() + 1);
        let mut start = 0;
        for (n, &cut) in cuts.iter().enumerate() {
            assert!(cut - start >= PART_MIN, "part {n} is {} bytes", cut - start);
            assert!(
                text[..cut].ends_with("\n\n") && text[cut..].starts_with("Paragraph"),
                "cut {n} isn't between paragraphs"
            );
            start = cut;
        }
        // The parts put back together are the answer.
        let parts: String = (0..=cuts.len())
            .map(|n| part_of(&text, &cuts, n).unwrap())
            .collect();
        assert_eq!(parts, text);
        assert_eq!(part_of(&text, &cuts, cuts.len() + 1), None);
    }

    #[test]
    fn fenced_code_is_never_cut() {
        // A code block with blank lines in it, long enough that a cut would fall inside.
        let code: String = (0..400)
            .map(|i| {
                if i % 4 == 0 {
                    "\n".to_string()
                } else {
                    format!("let x{i} = compute({i});\n")
                }
            })
            .collect();
        for fence in ["```", "~~~~"] {
            let text = format!(
                "{}{fence}rust\n{code}{fence}\n\nAfter the code.\n\n{}",
                paragraphs(8),
                paragraphs(20)
            );
            let open = text.find(fence).unwrap();
            let close = open
                + fence.len()
                + text[open + fence.len()..]
                    .find(&format!("\n{fence}\n"))
                    .unwrap()
                + 1;
            for cut in answer_parts(&text) {
                assert!(
                    cut <= open || cut > close,
                    "{fence}: cut at {cut} inside the block ({open}..{close})"
                );
            }
        }
        // A fence closes only with as many of its own marks: ``` doesn't close ~~~~.
        let text = format!("~~~~\n{}```\n\n{}~~~~\n", paragraphs(30), paragraphs(2));
        assert_eq!(
            answer_parts(&text),
            Vec::<usize>::new(),
            "all of it is one code block"
        );
    }

    #[test]
    fn indented_lines_and_list_continuations_are_never_where_a_part_starts() {
        let item = format!(
            "- an item\n\n    {}\n\n",
            "a continuation of the item, indented under it. ".repeat(8)
        );
        let text = format!("{}{}", paragraphs(10), item.repeat(30));
        for cut in answer_parts(&text) {
            let first = text[cut..].as_bytes()[0];
            assert!(
                !first.is_ascii_whitespace(),
                "a part starts with {:?}",
                &text[cut..cut + 12]
            );
        }
    }

    #[test]
    fn cuts_made_while_an_answer_streams_stay_put_as_it_grows() {
        let full = format!(
            "{}```\ncode\n\nmore code\n```\n\n{}",
            paragraphs(30),
            paragraphs(30)
        );
        let mut seen: Vec<usize> = vec![];
        // Every few bytes, as tokens arrive: earlier cuts never move or go.
        for end in (0..=full.len()).step_by(7).chain([full.len()]) {
            let cuts = answer_parts(&full[..end]);
            if end >= SPLIT_FROM {
                assert!(
                    cuts.starts_with(&seen) || seen.is_empty(),
                    "at {end}: {cuts:?} lost {seen:?}"
                );
                seen = cuts;
            }
        }
        assert_eq!(seen, answer_parts(&full));
    }

    #[test]
    fn rows_after_a_long_answer_move_down_by_its_extra_parts() {
        let long = paragraphs(60);
        let items = [
            user("go"),
            said(&long),
            Item::TurnEnd {
                at: 1,
                took_secs: 2,
            },
            user("next"),
            said("short"),
        ];
        let (slots, item_row) = layout(&items, None);
        let key = |s: &str| gpui_kit::SharedString::from(s.to_string());
        let rows: Vec<Row> = slots
            .iter()
            .map(|s| {
                match (
                    s,
                    &items[match s {
                        Slot::Item(i) => *i,
                        Slot::Group(g) => g[0],
                    }],
                ) {
                    (Slot::Item(ix), Item::Assistant { .. }) => Row::Assistant {
                        ix: *ix,
                        key: key("a"),
                        part: 0,
                        last: true,
                    },
                    (Slot::Item(ix), Item::TurnEnd { .. }) => Row::TurnEnd { ix: *ix },
                    (Slot::Item(ix), _) => Row::User {
                        ix: *ix,
                        key: key("u"),
                        open: false,
                        part: 0,
                        last: true,
                    },
                    _ => unreachable!(),
                }
            })
            .collect();
        let rows = split_long_messages(rows, item_row, &items, |_, _| 1);
        let parts = answer_parts(&long).len() + 1;
        assert!(parts > 1);
        assert_eq!(rows.split, [(1, parts)]);
        assert_eq!(rows.rows.len(), 4 + parts);
        let shape: Vec<(usize, usize, bool)> = rows
            .rows
            .iter()
            .filter_map(|r| match r {
                Row::Assistant { ix, part, last, .. } => Some((*ix, *part, *last)),
                _ => None,
            })
            .collect();
        assert_eq!(shape.len(), parts + 1);
        assert_eq!(shape[0], (1, 0, false));
        assert_eq!(shape[parts - 1], (1, parts - 1, true));
        assert_eq!(shape[parts], (4, 0, true), "the short answer stays whole");
        // The long answer maps to its first part; what follows to where it went.
        assert_eq!(rows.item_row, [0, 1, 1 + parts, 2 + parts, 3 + parts]);
    }

    /// `block` among enough paragraphs to be cut on either side of it.
    fn around(block: &str) -> (String, std::ops::Range<usize>) {
        let before = paragraphs(10);
        let text = format!("{before}{block}\n\n{}", paragraphs(20));
        (text, before.len()..before.len() + block.len())
    }

    #[test]
    fn raw_blocks_that_run_on_past_blank_lines_are_never_cut() {
        // Blank lines and unindented lines inside; none of it is ever where a part starts.
        let inside = paragraphs(10);
        for (open, close) in [
            ("<!--\n", "-->"),
            ("<pre>\n", "</pre>"),
            ("<SCRIPT type=\"x\">\n", "</Script>"),
            ("<style>", "</style>"),
            ("$$\n", "$$"),
            ("<?php\n", "?>"),
        ] {
            let (text, block) = around(&format!("{open}{inside}{close}"));
            let cuts = answer_parts(&text);
            assert!(!cuts.is_empty(), "{open}: nothing cut at all");
            for cut in &cuts {
                assert!(
                    *cut <= block.start || *cut > block.end,
                    "{open}: cut at {cut} inside the block {block:?}"
                );
            }
            assert!(
                cuts.iter().any(|c| *c > block.end),
                "{open}: nothing cut after the block ends"
            );
        }
        // One that ends on its own line (or isn't one: `<pre-x>`) holds nothing back.
        for line in ["<!-- a note -->", "<pre>x</pre>", "<pre-x>", "<premium>"] {
            let (text, block) = around(line);
            assert!(
                answer_parts(&text).iter().any(|c| *c > block.end),
                "{line}: held the cuts back"
            );
        }
    }

    #[test]
    fn code_marks_in_a_line_of_prose_are_not_a_fence() {
        // Inline code starting a line: backticks in what follows the first three.
        let (text, block) = around("```inline``` starts this paragraph, and `more`.");
        assert!(answer_parts(&text).iter().any(|c| *c > block.end));
        // A fence indented four spaces is code, not a fence; its blank lines are indented too.
        let (text, block) = around("- item\n\n      ```\n      code\n\n      more\n      ```");
        for cut in answer_parts(&text) {
            assert!(
                cut <= block.start || cut > block.end,
                "cut at {cut} inside {block:?}"
            );
        }
        // Indented three, a fence holds its unindented lines and blank ones to the closing mark.
        let (text, block) = around(&format!("   ```\n{}   ```", paragraphs(10)));
        for cut in answer_parts(&text) {
            assert!(
                cut <= block.start || cut > block.end,
                "cut at {cut} inside {block:?}"
            );
        }
    }

    #[test]
    fn link_reference_definitions_keep_an_answer_whole_footnotes_and_code_do_not() {
        let prose = format!(
            "{}See [the docs][1] and a note.[^1]\n\n{}",
            paragraphs(15),
            paragraphs(15)
        );
        assert!(!answer_parts(&prose).is_empty());
        // A definition at the end (as they're written) takes every cut back, however many were made.
        assert_eq!(
            answer_parts(&format!("{prose}[1]: https://example.com/docs \"Docs\"\n")),
            Vec::<usize>::new()
        );
        assert_eq!(
            answer_parts(&format!("{prose}   [a b]:<https://example.com/>\n")),
            Vec::<usize>::new()
        );
        // Not one: a footnote's, a task, an indented line (code), and one inside a fence.
        for line in [
            "[^1]: A footnote, and what it says.",
            "[x] done: yes",
            "    [1]: https://example.com",
            "[1]:",
        ] {
            assert!(
                !answer_parts(&format!("{prose}{line}\n\n{}", paragraphs(10))).is_empty(),
                "{line}"
            );
        }
        assert!(
            !answer_parts(&format!(
                "{prose}```\n[1]: https://example.com\n```\n\n{}",
                paragraphs(10)
            ))
            .is_empty()
        );
    }

    #[test]
    fn a_crlf_answer_is_cut_where_an_lf_one_is() {
        let lf = paragraphs(60);
        let crlf = lf.replace('\n', "\r\n");
        let (a, b) = (answer_parts(&lf), answer_parts(&crlf));
        assert!(a.len() >= 5);
        // Cut after the same paragraph, once the \r that each line gained is counted (a part has
        // to hold 2 KB, which a gained byte per line can satisfy sooner).
        for cut in &b {
            assert!(
                crlf[..*cut].ends_with("\r\n\r\n") && crlf[*cut..].starts_with("Paragraph"),
                "{:?}",
                &crlf[cut - 6..cut + 6]
            );
        }
        assert!(b.len() >= a.len());
    }

    #[test]
    fn the_threshold_is_exact() {
        let text = paragraphs(60);
        assert!(answer_parts(&text[..SPLIT_FROM - 1]).is_empty());
        assert!(
            !answer_parts(&text[..SPLIT_FROM]).is_empty(),
            "6,000 bytes are cut"
        );
        // The same text, a byte either side: the parts are the same (the first cut is the same).
        assert_eq!(
            answer_parts(&text[..SPLIT_FROM])[0],
            answer_parts(&text[..SPLIT_FROM + 1])[0]
        );
    }

    #[test]
    fn every_part_of_a_long_answer_flashes_for_a_search_result_in_it() {
        let key = || gpui_kit::SharedString::from("a");
        let rows: Vec<Row> = vec![
            Row::TurnEnd { ix: 0 },
            Row::Assistant {
                ix: 1,
                key: key(),
                part: 0,
                last: false,
            },
            Row::Assistant {
                ix: 1,
                key: key(),
                part: 1,
                last: true,
            },
            Row::Assistant {
                ix: 4,
                key: key(),
                part: 0,
                last: true,
            },
        ];
        // The result scrolled to the first part: both are tinted; the other answer, and what's before, aren't.
        assert_eq!(
            [0, 1, 2, 3].map(|ix| super::flashes(&rows, 1, ix)),
            [false, true, true, false]
        );
        assert_eq!(
            [0, 1, 2, 3].map(|ix| super::flashes(&rows, 3, ix)),
            [false, false, false, true]
        );
        assert_eq!(
            [0, 1, 2, 3].map(|ix| super::flashes(&rows, 0, ix)),
            [true, false, false, false]
        );
    }
}
