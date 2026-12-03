//! Paper's cards in a thread (`paper_card`): filling one from Paper once the turn has drawn.

use super::{Workspace, WorkspaceEvent};
use gpui_kit::Context;
use trek_core::store::Item;

impl Workspace {
    /// Ask Paper for the frames card `row` of thread `id` is about and a picture of each, off
    /// the main thread, and put them on the card. A run that can't reach Paper (a test, the
    /// isolated app) keeps what the calls themselves said: each new frame's name and size.
    pub(crate) fn paper_refresh(&mut self, id: &str, row: &str, cx: &mut Context<Self>) {
        let Some(card) = self.live.get(id).and_then(|l| {
            l.items.iter().find_map(|i| match i {
                Item::Tool { id, detail, .. } if id == row => crate::paper_card::read(id, detail),
                _ => None,
            })
        }) else {
            return;
        };
        let dir = crate::paper::pictures_dir(id);
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let found = if crate::paper::reachable() {
                Some(crate::paper::frames(card.file_id.clone(), &card.nodes, &dir).await)
            } else {
                None
            };
            let _ = tx.send(found).await;
        });
        let (tid, row) = (id.to_string(), row.to_string());
        let task = cx.spawn(async move |this, cx| {
            let Ok(found) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                let Some(live) = this.live.get_mut(&tid) else {
                    return;
                };
                let Some(ix) = live
                    .items
                    .iter()
                    .position(|i| matches!(i, Item::Tool { id, .. } if *id == row))
                else {
                    return;
                };
                crate::paper_card::edit(live, ix, |card| {
                    card.loading = false;
                    match found {
                        Some(Ok(now)) => {
                            card.file_id = Some(now.file_id);
                            if !now.file.is_empty() {
                                card.file = now.file;
                            }
                            card.page = now.page.or(card.page.take());
                            // Nothing Paper could place keeps the frames the calls named.
                            if !now.frames.is_empty() {
                                card.frames = now.frames;
                            }
                            card.problem = None;
                        }
                        Some(Err(why)) => card.problem = Some(why),
                        None => {}
                    }
                });
                live.revision += 1;
                if let Some(item) = live.items.id_at(ix).map(str::to_string) {
                    cx.emit(WorkspaceEvent::CardChanged {
                        id: tid.clone(),
                        item,
                    });
                }
                cx.emit(WorkspaceEvent::Transcript {
                    id: tid.clone(),
                    appended: false,
                });
                cx.notify();
                this.persist_soon(&tid, cx);
            });
        });
        self.keep(task);
    }
}
