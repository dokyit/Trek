//! What a thread on another machine leaves out of its transcript, asked for when it's looked at,
//! so it says the same here as it does there: the whole output of a call (its row comes with the
//! end of it alone; feature `tool_output`), read as the row is opened, and what a turn did to one
//! of its files (feature `turn_diff`), for the Git tool. A machine on a Trek from before them
//! gets a plain line that says so.

use super::turns::{needs_newer, refused};
use super::{Mapped, local_id, split_id};
use crate::image_preview::file_size;
use crate::workspace::{Workspace, WorkspaceEvent};
use gpui_kit::{AppContext as _, Context, Task};
use std::collections::HashMap;
use std::sync::Arc;
use trek_core::store::{Item, ToolStatus};
use trek_i18n::{Said, said};
use trek_remote as tr;
use trek_remote::client::{Client, ClientError};

/// A call's output, asked of its machine because its row carries only the end of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    Asking,
    /// What came, and how long all of it is there.
    Got {
        text: String,
        total: u64,
    },
    /// Why nothing did.
    Failed(Said),
}

/// Whether `output`, from a machine that doesn't say when it cuts one, is likely only its end:
/// as long as one gets (less the bytes a character cut in two took).
pub(super) fn likely_cut(output: &str) -> bool {
    output.len() > tr::MAX_TOOL_OUTPUT - 4 && output.len() <= tr::MAX_TOOL_OUTPUT
}

/// Put the outputs read so far in the rows just mapped, and let go of those whose call moved on.
pub(super) fn fill(mapped: &mut Mapped, read: &mut HashMap<String, Output>) {
    if read.is_empty() {
        return;
    }
    let cut = &mapped.parts.cut;
    read.retain(|call, o| match o {
        Output::Got { total, .. } => cut.get(call) == Some(&Some(*total)),
        _ => cut.contains_key(call),
    });
    for (_, item) in &mut mapped.rows {
        if let Item::Tool { id, output, .. } = item
            && let Some(Output::Got { text, .. }) = read.get(id)
        {
            *output = text.clone();
        }
    }
}

impl Workspace {
    /// The line over the output of the call at item `ix` of machine thread `thread`, its row
    /// open, when that isn't all of it. The rest is asked for the first time this is, once the
    /// call is over (until then its end is what's of interest, and moves).
    pub fn machine_output_note(
        &mut self,
        thread: &str,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> Option<Said> {
        let (host, _) = split_id(thread)?;
        let live = self.live.get(thread)?;
        let Item::Tool {
            id, output, status, ..
        } = live.items.get(ix)?
        else {
            return None;
        };
        let cut = *live.machine.cut.get(id)?;
        let m = self.machines.get(host)?;
        let name = m.entry.name.clone();
        let size = file_size(output.len() as u64);
        let Some(total) = cut else {
            let newer = needs_newer(
                &name,
                &said!("machine-do-show-rest"),
                Some(tr::THREAD_TRUTH_SINCE),
            );
            return Some(said!("machine-output-end", size = size).and(" ", newer));
        };
        let total_size = file_size(total);
        if *status == ToolStatus::Running {
            return Some(said!(
                "machine-output-so-far",
                size = size,
                total = total_size
            ));
        }
        let end = said!("machine-output-end-of", size = size, total = total_size);
        match live.machine_outputs.get(id) {
            Some(Output::Got { text, .. }) => {
                return (text.len() < total as usize).then_some(end);
            }
            Some(Output::Failed(why)) => return Some(end.and(" ", why.clone())),
            Some(Output::Asking) => {}
            None => {
                if let Some(why) = self.machine_unavailable_why(host) {
                    return Some(end.and(" ", why));
                }
                let call = id.clone();
                self.machine_read_output(thread, call, cx);
            }
        }
        Some(end.and(" ", said!("machine-output-getting", name = name)))
    }

    fn machine_read_output(&mut self, thread: &str, call: String, cx: &mut Context<Self>) {
        let Some((host, tid)) = split_id(thread) else {
            return;
        };
        let Some(m) = self.machines.get(host) else {
            return;
        };
        let (Some(client), name) = (m.client.clone(), m.entry.name.clone()) else {
            return;
        };
        let Some(live) = self.live.get_mut(thread) else {
            return;
        };
        live.machine_outputs.insert(call.clone(), Output::Asking);
        let msg = tr::ClientMessage::ToolOutput(tr::ToolOutputRequest {
            thread_id: tid.to_string(),
            call_id: call.clone(),
        });
        let (host, tid) = (host.to_string(), tid.to_string());
        cx.spawn(async move |this, cx| {
            let answer = match client.request(msg).await {
                Ok(tr::ServerMessage::ToolOutput(o)) => Ok(o),
                Ok(_) => Err(needs_newer(
                    &name,
                    &said!("machine-do-show-rest"),
                    Some(tr::THREAD_TRUTH_SINCE),
                )),
                Err(e) => Err(refused(
                    &e,
                    &name,
                    &said!("machine-do-read-rest"),
                    Some(tr::THREAD_TRUTH_SINCE),
                )),
            };
            let _ = this.update(cx, |ws, cx| {
                let away = ws.machine_unavailable_why(&host).is_some();
                let thread = local_id(&host, &tid);
                let Some(live) = ws.live.get_mut(&thread) else {
                    return;
                };
                match answer {
                    Ok(o) => {
                        // Never more than was asked for, whatever is sent.
                        let text = tr::last_bytes(&o.output, tr::TOOL_OUTPUT_LIMIT).to_string();
                        let got = Output::Got {
                            text,
                            total: o.total,
                        };
                        live.machine_outputs.insert(call.clone(), got);
                    }
                    // Asked again once it's back.
                    Err(_) if away => {
                        live.machine_outputs.remove(&call);
                    }
                    Err(why) => {
                        live.machine_outputs
                            .insert(call.clone(), Output::Failed(why));
                    }
                }
                ws.machine_live(&host, &tid, cx);
                let row = ws.live.get(&thread).and_then(|l| {
                    let at = (l.items.iter())
                        .position(|i| matches!(i, Item::Tool { id, .. } if *id == call))?;
                    l.items.id_at(at).map(str::to_string)
                });
                if let Some(item) = row {
                    cx.emit(WorkspaceEvent::CardChanged { id: thread, item });
                }
            });
        })
        .detach();
    }

    /// What the turn ending at item `end` of machine thread `thread` did to `path`, as a patch,
    /// and whether there's more of it than was sent; or why it can't be shown, in words.
    pub fn machine_turn_diff(
        &self,
        thread: &str,
        end: &str,
        path: String,
        cx: &mut Context<Self>,
    ) -> Task<Result<(String, bool), Said>> {
        let asked = self.turn_diff_request(thread, end, path);
        cx.background_spawn(async move {
            let (client, msg, name) = asked?;
            match client.request(msg).await {
                Ok(tr::ServerMessage::GitDiff(d)) => Ok((d.diff, d.truncated)),
                Ok(_) => Err(needs_newer(
                    &name,
                    &said!("machine-do-show-turn"),
                    Some(tr::THREAD_TRUTH_SINCE),
                )),
                Err(ClientError::Server { message, .. }) => Err(message.into()),
                Err(e) => Err(said!("machine-turn-unread", name = name, why = e.said())),
            }
        })
    }

    /// Who to ask for a turn's diff, what to ask and what they're called.
    fn turn_diff_request(
        &self,
        thread: &str,
        end: &str,
        path: String,
    ) -> Result<(Arc<Client>, tr::ClientMessage, String), Said> {
        let gone = || said!("sub-agent-no-thread");
        let (host, tid) = split_id(thread).ok_or_else(gone)?;
        if let Some(why) = self.machine_unavailable_why(host) {
            return Err(why);
        }
        let m = self.machines.get(host).ok_or_else(gone)?;
        if !m.entry.paired.serves(tr::feature::TURN_DIFF) {
            return Err(needs_newer(
                &m.entry.name,
                &said!("machine-do-show-turn"),
                Some(tr::THREAD_TRUTH_SINCE),
            ));
        }
        let client = m.client.clone().ok_or_else(gone)?;
        // The turn's `changes` item (`c12`) is named after its end's (`i12`).
        let n = (end.strip_prefix('i')).ok_or_else(|| said!("machine-turn-none"))?;
        let msg = tr::ClientMessage::TurnDiff(tr::TurnDiffRequest {
            thread_id: tid.to_string(),
            item_id: format!("c{n}"),
            path,
        });
        Ok((client, msg, m.entry.name.clone()))
    }
}
