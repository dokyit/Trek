//! The follow-ups a thread holds for the phone: those sent while a turn runs (they go one a
//! finished turn), and those waiting for a usage limit to reset. They ride in the thread's row;
//! the phone drops one (it comes back for its composer) or changes its words in place.

use crate::workspace::Workspace;
use gpui_kit::Context;
use trek_core::queue::Queued;
use trek_core::store::Thread;
use trek_remote as tr;

/// The most of a queued message a row carries.
const MAX_QUEUED_TEXT: usize = 16 << 10;

fn shown(text: &str) -> String {
    super::clip_text_to(text, MAX_QUEUED_TEXT)
}

fn row(q: &Queued, reset: bool) -> tr::QueuedMessage {
    tr::QueuedMessage {
        text: shown(q.words()),
        images: q.images.len() as u32,
        reset,
        from: q.from.as_ref().map(|f| f.name.clone()),
    }
}

impl Workspace {
    /// `t`'s queued follow-ups: after its running turn first, then those for its limit's reset.
    pub(crate) fn remote_queued(&self, t: &Thread) -> Vec<tr::QueuedMessage> {
        let turn = self
            .live
            .get(&t.id)
            .into_iter()
            .flat_map(|l| &l.queued)
            .map(|q| row(q, false));
        let reset = t
            .paused
            .iter()
            .flat_map(|p| &p.queued)
            .map(|q| row(q, true));
        turn.chain(reset).collect()
    }

    /// What was sent into `t`'s running turn and waits there to be read.
    pub(crate) fn remote_steers(&self, t: &Thread) -> Vec<tr::Steer> {
        let mut steers = self.steers(&t.id);
        for s in &mut steers {
            s.text = shown(&s.text);
        }
        steers
    }

    /// Send, drop or change a queued follow-up, if it's still the one the phone shows. A dropped
    /// one's text comes back, unless another thread's agent sent it: that isn't a draft of the
    /// user's, nor theirs to change.
    pub(super) fn remote_queue_action(
        &mut self,
        req: tr::QueueActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<Option<String>> {
        let id = req.thread_id.as_str();
        if self.thread(id).is_none() {
            return Err(tr::HostError::not_found("No such thread"));
        }
        if req.action == tr::QueueAction::ReadNow {
            let waits = (self.steers(id).iter()).any(|s| shown(&s.text) == req.text);
            return match waits {
                true => self.steer_now(id, cx).map(|()| None),
                false => Err("It's been read already.".into()),
            }
            .map_err(tr::HostError::conflict);
        }
        let ix = req.index as usize;
        let queued = match req.reset {
            false => self.live.get(id).and_then(|l| l.queued.get(ix)),
            true => self.pause(id).and_then(|p| p.queued.get(ix)),
        }
        .filter(|q| shown(q.words()) == req.text)
        .cloned()
        .ok_or_else(|| tr::HostError::conflict("That message isn't queued any more"))?;
        let edit = match req.action {
            tr::QueueAction::Send if req.reset => {
                return Err(tr::HostError::conflict(
                    "It goes when the usage limit resets",
                ));
            }
            tr::QueueAction::Send => {
                self.from_phone = true;
                let sent = self.queue_send_now(id, ix, cx);
                self.from_phone = false;
                return sent.map(|()| None).map_err(tr::HostError::conflict);
            }
            tr::QueueAction::Remove | tr::QueueAction::ReadNow => None,
            tr::QueueAction::Edit { .. } if queued.from_agent() => {
                return Err(tr::HostError::conflict(
                    "Another thread's agent wrote that: send it or remove it",
                ));
            }
            tr::QueueAction::Edit { text }
                if text.trim().is_empty() && queued.images.is_empty() =>
            {
                return Err(tr::HostError::bad_request("Write something, or remove it"));
            }
            // What's written may be the secret a card is up for: the queue would keep it and
            // send it on.
            tr::QueueAction::Edit { .. } if self.asks_for_secret(id) => {
                return Err(tr::HostError::conflict(
                    crate::workspace::permission_requests::secret_waits_here(),
                ));
            }
            tr::QueueAction::Edit { text } => Some(text),
        };
        if req.reset {
            let Some(t) = self.threads.iter_mut().find(|t| t.id == id) else {
                return Err(tr::HostError::not_found("No such thread"));
            };
            if let Some(p) = t.paused.as_mut() {
                match &edit {
                    Some(new) => p.queued[ix].text = new.clone(),
                    None => {
                        p.queued.remove(ix);
                    }
                }
            }
            let _ = self.store.save_thread(t);
            if let Some(l) = self.live.get_mut(id) {
                l.revision += 1;
            }
            self.schedule_limits(cx);
        } else if let Some(l) = self.live.get_mut(id) {
            match &edit {
                Some(new) => l.queued[ix].text = new.clone(),
                None => {
                    l.queued.remove(ix);
                }
            }
        }
        if queued.from_agent() {
            self.keep_agents_queue();
        }
        self.threads_gen += 1;
        cx.notify();
        Ok((edit.is_none() && !queued.from_agent()).then_some(queued.text))
    }
}
