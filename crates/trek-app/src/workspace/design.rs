//! The thread of a board of designs: the words of what's asked there and what came of it, each
//! request done in a thread of its own (`crate::designs::work`). No agent runs in it: Trek writes
//! it. It's in no list, as the editor's chats aren't.

use super::{Route, Scope, Workspace, WorkspaceEvent};
use gpui_kit::Context;
use std::path::{Path, PathBuf};
use trek_core::designs::chat::{Left, Note};
use trek_core::store::{Item, Thread};
use trek_i18n::said;

/// A request an agent is at, for whoever isn't looking at its board.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardWork {
    /// Its note's in the board's chat (`trek_core::designs::chat`).
    pub job: String,
    /// The thread it's done in, once that's begun.
    pub thread: Option<String>,
    /// Who's at it, by name.
    pub agent: String,
    /// Since when, in milliseconds since the epoch.
    pub since: i64,
}

impl Workspace {
    /// A new thread for the board called `name`, whose folder is `dir`.
    pub fn board_thread(
        &mut self,
        name: &str,
        dir: &Path,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let prefs = super::Prefs {
            plan: false,
            worktree: false,
            ..self.prefs_in(&Scope::Design)
        };
        let shape = |t: &mut Thread| {
            in_folder(t, dir);
            t.title = name.to_string();
            t.editor_chat = true;
        };
        (self.make_thread(None, prefs, name, false, shape, cx)).map_err(|e| e.to_string())
    }

    /// Put `items` at the end of a thread that no agent is in, and say which they are there.
    pub fn write_in(&mut self, id: &str, items: Vec<Item>, cx: &mut Context<Self>) -> Vec<String> {
        self.ensure_loaded(id, cx);
        let live = self.live.entry(id.to_string()).or_default();
        let mut ids = vec![];
        for item in items {
            let n = live.items.push(item);
            ids.extend(live.items.id_at(n).map(str::to_string));
        }
        live.revision += 1;
        self.persist_items(id, cx);
        cx.emit(WorkspaceEvent::Transcript {
            id: id.to_string(),
            appended: true,
        });
        cx.notify();
        ids
    }

    /// What's being done on the boards, which say when each is done (`board_done`): a turn that's
    /// over may not be the end of it there, as what it made is looked at first.
    pub fn board_works(&mut self, works: Vec<BoardWork>) {
        self.board_work = works;
    }

    pub(crate) fn board_work(&self) -> &[BoardWork] {
        &self.board_work
    }

    pub(super) fn told_by_a_board(&self, id: &str) -> bool {
        (self.board_work.iter()).any(|w| w.thread.as_deref() == Some(id))
    }

    /// The thread a request that isn't done can go on in, and the folder it was done in: one whose
    /// agent had begun on it, and is still the one that would be asked.
    pub(crate) fn board_goes_on(&self, note: &Note, left: &Left) -> Option<(String, PathBuf)> {
        // A part is put into the page as that is now.
        if !left.on.is_empty() {
            return None;
        }
        let id = note.worker.as_ref()?;
        let thread = self.thread(id)?;
        let folder = thread.cwd.clone().filter(|f| f.is_dir())?;
        (thread.agent == self.prefs_in(&Scope::Design).agent && self.has_worked(thread))
            .then_some((id.clone(), folder))
    }

    /// Whether an agent has done anything in `thread`. Asked each time a board is drawn, so a
    /// thread that isn't loaded is read from the disk once for as long as nothing happens in it.
    fn has_worked(&self, thread: &Thread) -> bool {
        let worked = |i: &Item| {
            matches!(
                i,
                Item::Assistant { .. } | Item::Reasoning { .. } | Item::Tool { .. }
            )
        };
        if let Some(live) = self.live.get(&thread.id).filter(|l| l.loaded) {
            return live.items.iter().any(worked);
        }
        let mut known = self.board_worked.borrow_mut();
        if let Some((_, has)) = known
            .get(&thread.id)
            .filter(|(at, _)| *at == thread.updated_at)
        {
            return *has;
        }
        let items = self.store.items(&thread.id).unwrap_or_default();
        let has = items.iter().any(worked);
        known.insert(thread.id.clone(), (thread.updated_at, has));
        has
    }

    /// The last thing in the thread `id`, without the rest of it when it's loaded, as one that's
    /// at work is.
    pub(crate) fn last_item(&self, id: &str) -> Option<Item> {
        match self.live.get(id).filter(|l| l.loaded) {
            Some(live) => live.items.last().cloned(),
            None => self.store.last_items(id, 1).ok()?.pop(),
        }
    }

    /// Whether the last turn in the thread `id` came to its own end: nobody stopped it, nothing
    /// went wrong, and it wasn't cut off with Trek.
    pub(crate) fn ended_well(&self, id: &str) -> bool {
        use trek_core::store::INTERRUPTED;
        let idle = (self.thread(id))
            .is_some_and(|t| t.run_state == trek_core::RunState::Idle && t.paused.is_none());
        idle && self.interrupted_offer(id).is_none()
            && !matches!(
                self.last_item(id),
                None | Some(Item::User { .. } | Item::Error { .. } | Item::Limit { .. })
            )
            && !matches!(self.last_item(id), Some(Item::Notice { text }) if text == INTERRUPTED)
    }

    /// The thread `id` is done with what a board asked of it. Whoever has that board in front of
    /// them (`open`: it's the one that's shown) sees it there; anyone else is told.
    pub fn board_done(&mut self, id: &str, failed: bool, open: bool, cx: &mut Context<Self>) {
        let front = self.main_window.is_some() && cx.active_window() == self.main_window;
        if front && open && self.route == Route::Designs {
            return;
        }
        let Some(title) = self.thread(id).map(|t| t.title.clone()) else {
            return;
        };
        cx.emit(WorkspaceEvent::Attention {
            message: match failed {
                true => said!("alert-failed", title = &title),
                false => said!("alert-finished", title = &title),
            },
            thread: id.to_string(),
            button: None,
        });
    }

    /// The thread the panel beside a board shows: the board's own, or one that a request is done in.
    pub fn show_design_thread(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.design.thread == id {
            return;
        }
        self.design.thread = id.clone();
        if let Some(id) = id {
            self.ensure_loaded(&id, cx);
        }
        cx.notify();
    }
}

/// `t` works in `folder`, not in the new one that a thread in no project is given.
pub fn in_folder(t: &mut Thread, folder: &Path) {
    use trek_core::paths::{chats_dir, is_chat_dir};
    let given = (t.cwd.take()).filter(|c| is_chat_dir(c) && *c != chats_dir());
    if let Some(given) = given {
        let _ = std::fs::remove_dir_all(given);
    }
    t.cwd = Some(folder.to_path_buf());
}
