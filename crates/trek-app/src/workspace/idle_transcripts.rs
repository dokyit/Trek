//! Long transcripts nobody is reading give their memory back. A thread's transcript was read in
//! when it was first opened, sent to or resumed, and stayed for as long as Trek ran: one of
//! 38,000 rows holds about 65 MB, so a day of moving between a dozen of them held most of a
//! gigabyte. Now one that has been out of sight and at rest for `AWAY` goes, the one left longest
//! ago first, while those waiting so hold more than `KEPT_ROWS` rows between them. Every row is in
//! the store: the thread is as one not opened yet, and is read again when it's opened or anything
//! needs it (`load_for_view`, `ensure_loaded`), in the place it was left.
//!
//! What keeps one (`Workspace::transcript_in_use`): being on screen or behind what is, a phone or
//! another Trek following it, a session, a turn or work in the background, a question, messages or
//! git work waiting, sub-agents at work for it, a failure still to be read, a card being followed,
//! and anything of it that isn't saved.

use super::ide::IdeTab;
use super::{LiveThread, Route, Workspace};
use gpui_kit::Context;
use std::time::{Duration, Instant};
use trek_core::RunState;
use trek_core::orchestrate::task_of_row;
use trek_core::store::Item;

/// How long a thread is left alone before its transcript may go: moving back and forth between
/// threads finds them as they were.
pub const AWAY: Duration = Duration::from_secs(10 * 60);

/// Rows that transcripts at rest may hold between them (about 30 MB): below it none goes.
pub const KEPT_ROWS: usize = 20_000;

/// A transcript shorter than this stays: letting it go gives nothing back worth reading it for.
pub const SHORT: usize = 1_000;

impl LiveThread {
    /// Everything of the transcript and of its sub-agents' steps is in the store.
    fn all_saved(&self) -> bool {
        self.items.is_saved() && !self.sub_logs.values().any(|l| l.unsaved())
    }

    /// Its transcript was let go, and hasn't been read again.
    pub(super) fn is_let_go(&self) -> bool {
        !self.rest.is_empty()
    }

    /// What's known of the transcript without reading it: all of it, or of one that was let go
    /// its sub-agents' rows, the last message, the last turn's end and the last row, in order.
    /// Enough for how sub-agents ended, whether the thread was stopped and when it last did
    /// anything.
    pub(crate) fn known(&self) -> impl DoubleEndedIterator<Item = &Item> {
        self.rest.iter().chain(self.items.iter())
    }

    /// What `known` keeps of the transcript once it's let go.
    fn digest(&self) -> Vec<Item> {
        let last = |f: fn(&Item) -> bool| self.items.iter().rposition(f);
        let mut keep: Vec<usize> = (self.items.own_rows())
            .filter(|(_, i)| matches!(i, Item::Tool { id, .. } if task_of_row(id).is_some()))
            .map(|(ix, _)| ix)
            .chain(last(|i| matches!(i, Item::User { .. })))
            .chain(last(|i| matches!(i, Item::TurnEnd { .. })))
            .chain(self.items.len().checked_sub(1))
            .collect();
        keep.sort_unstable();
        keep.dedup();
        keep.into_iter().map(|ix| self.items[ix].clone()).collect()
    }
}

impl Workspace {
    /// Something shows `id`'s transcript, writes to it or waits on it.
    fn transcript_in_use(&self, id: &str) -> bool {
        let Some(live) = self.live.get(id) else {
            return false;
        };
        let Some(thread) = self.thread(id) else {
            return true;
        };
        let q = self.quiet(id);
        let tab = |t: &IdeTab| matches!(t, IdeTab::Thread(t) if t == id);
        // On screen, or behind what is: the side bars' tabs, the harness under the editor.
        self.on_screen(id)
            || matches!(&self.route, Route::Thread(t) if t == id)
            // (A split keeps its panes while something else is shown in their place.)
            || (self.split.as_ref()).is_some_and(|s| s.pane_of(id).is_some())
            || self.thread_windows.contains_key(id)
            || self.side_chat.tabs.iter().any(tab)
            || self.ide_chat.tabs.iter().any(tab)
            || self.bot_chat_shows(id)
            || (self.remote.as_ref()).is_some_and(|r| r.watched.contains_key(id))
            // At work, or something is on its way to it.
            || thread.run_state != RunState::Idle
            || live.commands.is_some()
            || q.turn
            || q.background
            || q.sub_agents
            || q.asking
            || q.delegated
            || q.held
            || live.removing
            || !live.git_jobs.is_empty()
            || !live.queued.is_empty()
            || !live.steers.is_empty()
            || !live.left_over.is_empty()
            || !live.pending_rows.is_empty()
            || live.recovery.is_some()
            || !live.pr_watching.is_empty()
            // Another agent's history, only read here: it isn't ours to store for this.
            || live.items.is_all_unsaved()
            || self.pr_checks.asks_of(id)
    }

    /// Let the transcripts go that nobody has needed for `AWAY`, while those at rest hold more
    /// than `KEPT_ROWS` rows. `now` is the executor's clock (a test's own).
    pub fn let_idle_transcripts_go(&mut self, now: Instant, cx: &mut Context<Self>) {
        let long: Vec<String> = self
            .live
            .iter()
            .filter(|(id, l)| {
                l.loaded && !l.loading && l.items.len() >= SHORT && !crate::machines::is_remote(id)
            })
            .map(|(id, _)| id.clone())
            .collect();
        let mut resting: Vec<(Instant, String, usize)> = vec![];
        for id in long {
            let used = self.transcript_in_use(&id);
            let Some(live) = self.live.get_mut(&id) else {
                continue;
            };
            match live.rested.filter(|_| !used) {
                Some(since) => resting.push((since, id, live.items.len())),
                None => live.rested = (!used).then_some(now),
            }
        }
        let mut rows: usize = resting.iter().map(|(.., n)| n).sum();
        resting.sort();
        let mut went = vec![];
        for (since, id, n) in resting {
            if rows <= KEPT_ROWS || now.saturating_duration_since(since) < AWAY {
                break;
            }
            // Most of them have nothing left to save; a line said between turns may.
            self.persist_items(&id, cx);
            let Some(live) = self.live.get_mut(&id).filter(|l| l.all_saved()) else {
                continue;
            };
            rows -= n;
            tracing::info!("transcript of thread {id} let go ({n} rows); it's read again on use");
            live.rest = live.digest();
            live.loaded = false;
            live.rested = None;
            (live.streaming, live.reasoning) = (None, None);
            live.fold = None;
            live.opened = None;
            live.revision += 1;
            went.push((
                id,
                std::mem::take(&mut live.items),
                std::mem::take(&mut live.sub_logs),
                std::mem::take(&mut live.lines),
                std::mem::take(&mut live.checkpointed),
            ));
        }
        if went.is_empty() {
            return;
        }
        let store = self.store.clone();
        // Tens of thousands of strings: freed off the main thread, with what the store kept to
        // read and log them.
        cx.background_executor()
            .spawn(async move {
                for (id, ..) in &went {
                    store.close_transcript_log(id);
                }
                drop(went);
                store.shrink_memory();
            })
            .detach();
        cx.notify();
    }
}
