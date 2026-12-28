//! What each of Trek's bots remembers (`trek_core::bots::memory`), kept on this computer only:
//! read once, changed from the bot's settings (pin, edit, forget, add), learned from the
//! `Remember:` lines of its answers when a turn of one of its threads ends, and given to it at the
//! start of each new thread, whatever agent or model it runs on then.

use super::Workspace;
use gpui_kit::Context;
use trek_core::bots::memory::{self, Memory};
use trek_i18n::said;

impl Workspace {
    /// Bot `id`'s memory (empty for one that remembers nothing yet).
    pub fn bot_memory(&self, id: &str) -> Memory {
        if let Some(m) = self.bots.memories.borrow().get(id) {
            return m.clone();
        }
        let m = memory::load(id);
        self.bots
            .memories
            .borrow_mut()
            .insert(id.to_string(), m.clone());
        m
    }

    /// Bot `id`'s memory, unless some of it couldn't be read (reading it is what tells).
    pub(super) fn bot_memory_whole(&self, id: &str) -> Option<Memory> {
        let m = self.bot_memory(id);
        memory::whole(id).then_some(m)
    }

    /// Change bot `id`'s memory with `f` and keep it.
    fn bot_memory_change(&mut self, id: &str, cx: &mut Context<Self>, f: impl FnOnce(&mut Memory)) {
        let mut m = self.bot_memory(id);
        f(&mut m);
        if let Err(e) = memory::save(id, &m) {
            tracing::warn!("couldn't save a bot's memory: {e}");
        }
        self.bots.memories.borrow_mut().insert(id.to_string(), m);
        cx.notify();
    }

    /// Take in the notes bot `id` has on the computer that ran its schedule (`Memory::come_home`).
    /// On the disk when this returns: that computer forgets them then.
    pub(super) fn bot_memory_come_home(
        &mut self,
        id: &str,
        theirs: &[String],
        same: bool,
    ) -> std::io::Result<()> {
        let mut m = self.bot_memory(id);
        m.come_home(theirs, same);
        memory::save(id, &m)?;
        self.bots.memories.borrow_mut().insert(id.to_string(), m);
        Ok(())
    }

    pub fn bot_memory_add(&mut self, id: &str, text: &str, cx: &mut Context<Self>) -> bool {
        let mut added = false;
        self.bot_memory_change(id, cx, |m| added = m.add(text, None));
        added
    }

    pub fn bot_memory_pin(&mut self, id: &str, note: &str, pinned: bool, cx: &mut Context<Self>) {
        self.bot_memory_change(id, cx, |m| m.pin(note, pinned));
    }

    pub fn bot_memory_edit(&mut self, id: &str, note: &str, text: &str, cx: &mut Context<Self>) {
        self.bot_memory_change(id, cx, |m| {
            m.edit(note, text);
        });
    }

    pub fn bot_memory_forget(&mut self, id: &str, note: &str, cx: &mut Context<Self>) {
        self.bot_memory_change(id, cx, |m| m.forget(note));
    }

    /// What bot `id` is given of its memory at a thread's start.
    pub(super) fn bot_memory_brief(&self, id: &str) -> String {
        self.bot_memory(id).brief()
    }

    /// The Trek bot whose thread (its own, or its thread in a group) `thread` is.
    pub(crate) fn bot_of_thread(&self, thread: &str) -> Option<String> {
        self.bots
            .bots
            .iter()
            .find(|b| {
                b.trek
                    .as_ref()
                    .is_some_and(|t| t.threads.iter().any(|x| x == thread))
            })
            .map(|b| b.id.clone())
            .or_else(|| {
                self.bots.groups.iter().find_map(|g| {
                    g.threads
                        .iter()
                        .find(|(_, t)| *t == thread)
                        .map(|(b, _)| b.clone())
                })
            })
            .or_else(|| self.staff().whose(thread).map(|(b, _)| b.to_string()))
            .or_else(|| self.seal.bot_of_thread(thread))
    }

    /// A turn of `thread` ended: if it's a bot's, what its answer says to remember is kept.
    pub(super) fn bot_memory_turn_ended(&mut self, thread: &str, cx: &mut Context<Self>) {
        let Some(bot) = self.bot_of_thread(thread) else {
            return;
        };
        // Nothing is learned on the staff's work: an answer from outside could say what to
        // remember, and every later thread of the bot's would start from it. Nor where an event
        // started it.
        if self.staff().whose(thread).is_some() || self.event_thread(thread) {
            return;
        }
        let items = self.bot_transcript(thread);
        let Some((_, answer)) = super::bot_groups::last_answer(&items) else {
            return;
        };
        let notes = memory::learned(&answer);
        if notes.is_empty() {
            return;
        }
        let mut kept = vec![];
        self.bot_memory_change(&bot, cx, |m| {
            for n in &notes {
                if m.add(n, Some(thread)) {
                    kept.push(n.clone());
                }
            }
        });
        for n in kept {
            self.bot_note(&bot, said!("bot-log-remembered", note = n), false);
        }
    }

    /// The demo's memory (`bots demo`): Quill remembers three things, one pinned, one learned in
    /// its thread.
    #[cfg(feature = "shots")]
    pub(super) fn memory_demo(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.bots.bots.iter().find(|b| b.name == "Quill").cloned() else {
            return;
        };
        let thread = b.trek.as_ref().and_then(|t| t.threads.first().cloned());
        let mut m = Memory::default();
        m.add("Release notes stay under 200 words, grouped by area", None);
        m.add(
            "The site's changelog page is site/changelog.md, published by the release workflow",
            thread.as_deref(),
        );
        m.add(
            "The user wants pull request numbers on every line",
            thread.as_deref(),
        );
        if let Some(id) = m.notes.first().map(|n| n.id.clone()) {
            m.pin(&id, true);
        }
        let _ = memory::save(&b.id, &m);
        self.bots.memories.borrow_mut().insert(b.id.clone(), m);
        cx.notify();
    }
}
