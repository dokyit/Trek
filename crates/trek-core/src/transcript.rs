//! A thread's transcript in memory: every item with its stable row id, plus what changed since the
//! last save, so saving writes only new, changed and removed rows (`Store::save_transcript`).
//!
//! Mutate through these methods, not by index juggling: removing items shifts positions, and the
//! ids are what keeps rows, search hits and views pointing at the right message.

use crate::rewind::ends_turn;
use crate::store::{Item, ToolStatus};
use std::collections::HashSet;

#[derive(Debug, Clone)]
pub struct Transcript {
    items: Vec<Item>,
    ids: Vec<String>,
    /// Ids whose rows aren't in the store yet.
    unsaved: HashSet<String>,
    /// Ids of stored rows whose item changed.
    changed: HashSet<String>,
    /// Ids of stored rows that left the transcript.
    removed: Vec<String>,
    /// The first position anything changed at (an edit, an item added or removed) since
    /// `take_edited_from` last asked; a new transcript has changed from the start.
    edited_from: Option<usize>,
    /// Where Trek's own rows are (`own_rows`), in order.
    own: Vec<usize>,
    /// The item handed out to be edited last: what it is now is only known once the edit is
    /// over, so `own` learns of it at the next change, and `own_rows` looks at it until then.
    lent: Option<usize>,
}

impl Default for Transcript {
    fn default() -> Self {
        Transcript {
            items: vec![],
            ids: vec![],
            unsaved: HashSet::new(),
            changed: HashSet::new(),
            removed: vec![],
            edited_from: Some(0),
            own: vec![],
            lent: None,
        }
    }
}

/// The ids of rows Trek writes itself start so (`trek-pr:`, `trek-task:`, `trek-lineage:`).
const OWN_ROW: &str = "trek-";

fn is_own(item: &Item) -> bool {
    matches!(item, Item::Tool { id, .. } if id.starts_with(OWN_ROW))
}

/// Where the rows of Trek's own are in `items`.
fn own_of(items: &[Item]) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(ix, i)| is_own(i).then_some(ix))
        .collect()
}

/// What a save has to write.
#[derive(Debug, Default, PartialEq)]
pub struct Changes<'a> {
    pub removed: &'a [String],
    pub changed: Vec<(&'a str, &'a Item)>,
    /// New rows, in transcript order (they always follow the stored ones).
    pub appended: Vec<(&'a str, &'a Item)>,
}

impl Changes<'_> {
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.changed.is_empty() && self.appended.is_empty()
    }
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

impl std::ops::Deref for Transcript {
    type Target = [Item];
    fn deref(&self) -> &[Item] {
        &self.items
    }
}

impl Transcript {
    /// Rows as loaded from the store: nothing to save.
    pub fn stored(rows: Vec<(String, Item)>) -> Self {
        let (ids, items): (Vec<String>, Vec<Item>) = rows.into_iter().unzip();
        Transcript {
            own: own_of(&items),
            items,
            ids,
            ..Default::default()
        }
    }

    /// Items that aren't in the store (history read from another agent): each gets a fresh id
    /// and is written on the first save.
    pub fn unsaved(items: Vec<Item>) -> Self {
        let ids: Vec<String> = items.iter().map(|_| new_id()).collect();
        Transcript {
            unsaved: ids.iter().cloned().collect(),
            own: own_of(&items),
            items,
            ids,
            ..Default::default()
        }
    }

    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    pub fn id_at(&self, ix: usize) -> Option<&str> {
        self.ids.get(ix).map(String::as_str)
    }

    /// Where the item with this id is now.
    pub fn position(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|i| i == id)
    }

    /// Trek's own rows (pull request cards, sub-agents, where a thread came from), first to last,
    /// with where each is. A long thread has tens of thousands of rows and a few hundred of
    /// these, and what's drawn around it asks for them on every frame: they're kept, not looked
    /// for.
    pub fn own_rows(&self) -> impl DoubleEndedIterator<Item = (usize, &Item)> {
        // The one being edited belongs among the others, wherever that is.
        let lent = self.lent.filter(|ix| self.own.binary_search(ix).is_err());
        let at = lent.map_or(self.own.len(), |ix| self.own.partition_point(|o| *o < ix));
        let (before, after) = self.own.split_at(at);
        before
            .iter()
            .copied()
            .chain(lent)
            .chain(after.iter().copied())
            .filter_map(|ix| Some((ix, self.items.get(ix)?)))
            .filter(|(_, item)| is_own(item))
    }

    /// Put the item handed out last where it belongs, in `own` or out of it.
    fn settle(&mut self) {
        let Some(ix) = self.lent.take() else {
            return;
        };
        let own = self.items.get(ix).is_some_and(is_own);
        match self.own.binary_search(&ix) {
            Ok(at) if !own => {
                self.own.remove(at);
            }
            Err(at) if own => self.own.insert(at, ix),
            _ => {}
        }
    }

    /// Put history that isn't in the store (read from another agent while this transcript was
    /// collecting items) in front of everything here. Only for transcripts with nothing stored
    /// yet: rows are appended in transcript order, after the thread's last stored one.
    pub fn prepend_unsaved(&mut self, history: Vec<Item>) {
        self.edited(0);
        debug_assert!(
            self.ids.iter().all(|id| self.unsaved.contains(id)) && self.removed.is_empty(),
            "stored rows would end up out of order"
        );
        let ids: Vec<String> = history.iter().map(|_| new_id()).collect();
        self.unsaved.extend(ids.iter().cloned());
        self.ids.splice(0..0, ids);
        self.items.splice(0..0, history);
        self.lent = None;
        self.own = own_of(&self.items);
    }

    /// Nothing here is still to be written to the store.
    pub fn is_saved(&self) -> bool {
        self.unsaved.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }

    /// None of it is in the store (history read from another agent's files).
    pub fn is_all_unsaved(&self) -> bool {
        !self.items.is_empty() && self.unsaved.len() == self.items.len()
    }

    /// Put what `arrived` before this history was read after it: the rows the store doesn't have
    /// yet. Those saved meanwhile were read with the history, and one that says a sub-agent in the
    /// history is at work again is that row's: how many of `arrived` got no row of their own.
    pub fn follow(&mut self, arrived: Transcript) -> usize {
        let mut read = 0;
        for (id, item) in arrived.ids.into_iter().zip(arrived.items) {
            if !arrived.unsaved.contains(&id) || self.works_again(&item) {
                read += 1;
            } else {
                self.push(item);
            }
        }
        read
    }

    /// `item` is the bare row an agent's report of what it has running gets when its call isn't in
    /// the transcript, and here it is: that row is at work.
    fn works_again(&mut self, item: &Item) -> bool {
        let Item::Tool {
            id: call,
            title: kind,
            output,
            status: ToolStatus::Running,
            ..
        } = item
        else {
            return false;
        };
        if kind != "Subagent" || !output.is_empty() {
            return false;
        }
        let row = self.rfind_mut(
            |i| matches!(i, Item::Tool { id, title, .. } if id == call && title == kind),
        );
        let Some(Item::Tool { status, .. }) = row else {
            return false;
        };
        *status = ToolStatus::Running;
        true
    }

    /// Append an item; returns its index.
    pub fn push(&mut self, item: Item) -> usize {
        self.settle();
        self.edited(self.items.len());
        if is_own(&item) {
            self.own.push(self.items.len());
        }
        let id = new_id();
        self.unsaved.insert(id.clone());
        self.ids.push(id);
        self.items.push(item);
        self.items.len() - 1
    }

    /// Put an item at `ix`, ahead of the ones there. A new row is saved behind the stored ones, so
    /// those it goes ahead of become new rows too.
    pub fn insert(&mut self, ix: usize, item: Item) {
        self.insert_as(new_id(), ix, item);
    }

    /// [`Self::insert`], as the row `id` (`new_id`), which isn't in it yet.
    pub fn insert_as(&mut self, id: String, ix: usize, item: Item) {
        self.settle();
        self.edited(ix);
        let later = self.ids.split_off(ix);
        self.unsaved.insert(id.clone());
        self.ids.push(id);
        for id in later {
            let id = match self.unsaved.contains(&id) {
                true => id,
                false => {
                    self.forget(id);
                    new_id()
                }
            };
            self.unsaved.insert(id.clone());
            self.ids.push(id);
        }
        self.items.insert(ix, item);
        self.own = own_of(&self.items);
    }

    /// Where a message goes that its turn ended without reading: ahead of what the turn ended on
    /// (its footer, a failure, a usage limit, a stop, and what Trek says of it), which stays last,
    /// and after `after`, the last row as it was sent.
    pub fn before_end(&self, after: Option<&str>) -> usize {
        let first = after
            .and_then(|id| self.position(id))
            .map_or(0, |ix| ix + 1);
        let mut ix = self.items.len();
        let mut passed = false;
        while ix > first {
            let item = &self.items[ix - 1];
            let end = ends_turn(item);
            // Past one end, a footer is the turn before's: this one had nothing to show.
            if matches!(item, Item::TurnEnd { .. }) && passed
                || !(end || matches!(item, Item::Notice { .. }))
            {
                break;
            }
            passed |= end;
            ix -= 1;
        }
        ix
    }

    fn edited(&mut self, ix: usize) {
        self.edited_from = Some(self.edited_from.map_or(ix, |e| e.min(ix)));
    }

    /// The item at `ix` looks different though it didn't change (something shown with it did,
    /// like the lines a tool call changed): `take_edited_from` reports it; nothing is saved.
    pub fn mark_edited(&mut self, ix: usize) {
        self.edited(ix);
    }

    /// The first position that may have changed since the last call (`None`: nothing did), for
    /// the one follower that keeps a copy of its own (the phone bridge). Every change goes
    /// through this type's methods, so nothing before it changed.
    pub fn take_edited_from(&mut self) -> Option<usize> {
        self.edited_from.take()
    }

    fn touch(&mut self, ix: usize) {
        self.edited(ix);
        let id = &self.ids[ix];
        if !self.unsaved.contains(id) {
            self.changed.insert(id.clone());
        }
    }

    /// Edit the item at `ix`; its row is rewritten on the next save.
    pub fn get_mut(&mut self, ix: usize) -> Option<&mut Item> {
        if ix >= self.items.len() {
            return None;
        }
        self.settle();
        self.lent = Some(ix);
        self.touch(ix);
        self.items.get_mut(ix)
    }

    pub fn last_mut(&mut self) -> Option<&mut Item> {
        let ix = self.items.len().checked_sub(1)?;
        self.get_mut(ix)
    }

    /// Edit the last item matching `f` (a tool call by id, say).
    pub fn rfind_mut(&mut self, f: impl Fn(&Item) -> bool) -> Option<&mut Item> {
        let ix = self.items.iter().rposition(f)?;
        self.get_mut(ix)
    }

    fn forget(&mut self, id: String) {
        self.changed.remove(&id);
        if !self.unsaved.remove(&id) {
            self.removed.push(id);
        }
    }

    /// Take the item at `ix` out; its row is deleted on the next save.
    pub fn remove(&mut self, ix: usize) {
        if ix >= self.items.len() {
            return;
        }
        self.settle();
        self.edited(ix);
        self.items.remove(ix);
        let id = self.ids.remove(ix);
        self.forget(id);
        self.own.retain(|o| *o != ix);
        for o in &mut self.own {
            *o -= usize::from(*o > ix);
        }
    }

    /// Keep only the items `keep` accepts; the rest are deleted on the next save.
    pub fn retain(&mut self, mut keep: impl FnMut(&Item) -> bool) {
        let mut kept_items = Vec::with_capacity(self.items.len());
        let mut kept_ids = Vec::with_capacity(self.ids.len());
        for (item, id) in std::mem::take(&mut self.items)
            .into_iter()
            .zip(std::mem::take(&mut self.ids))
        {
            if keep(&item) {
                kept_items.push(item);
                kept_ids.push(id);
            } else {
                self.edited(kept_items.len());
                self.forget(id);
            }
        }
        self.items = kept_items;
        self.ids = kept_ids;
        self.lent = None;
        self.own = own_of(&self.items);
    }

    /// Keep the first `len` items.
    pub fn truncate(&mut self, len: usize) {
        if len >= self.items.len() {
            return;
        }
        self.settle();
        self.edited(len);
        self.own.truncate(self.own.partition_point(|ix| *ix < len));
        self.items.truncate(len);
        for id in self.ids.split_off(len) {
            self.forget(id);
        }
    }

    /// Drop everything after the item with this id (it stays). False if there's no such item.
    pub fn truncate_after(&mut self, id: &str) -> bool {
        match self.position(id) {
            Some(ix) => {
                self.truncate(ix + 1);
                true
            }
            None => false,
        }
    }

    pub fn is_dirty(&self) -> bool {
        !self.unsaved.is_empty() || !self.changed.is_empty() || !self.removed.is_empty()
    }

    pub fn changes(&self) -> Changes<'_> {
        let mut out = Changes {
            removed: &self.removed,
            ..Default::default()
        };
        for (id, item) in self.ids.iter().zip(&self.items) {
            if self.unsaved.contains(id) {
                out.appended.push((id, item));
            } else if self.changed.contains(id) {
                out.changed.push((id, item));
            }
        }
        out
    }

    /// Everything is in the store now.
    pub fn mark_saved(&mut self) {
        self.unsaved.clear();
        self.changed.clear();
        self.removed.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &str) -> Item {
        Item::Assistant { text: t.into() }
    }

    fn appended(t: &Transcript) -> Vec<Item> {
        t.changes()
            .appended
            .into_iter()
            .map(|(_, i)| i.clone())
            .collect()
    }

    fn tool(id: &str) -> Item {
        Item::Tool {
            id: id.into(),
            title: "Read".into(),
            detail: String::new(),
            output: String::new(),
            status: ToolStatus::Done,
        }
    }

    /// `own_rows` says what reading every item would, front to back and back to front.
    fn own_rows_agree(t: &Transcript) {
        let all: Vec<(usize, &Item)> = t.iter().enumerate().filter(|(_, i)| is_own(i)).collect();
        assert_eq!(t.own_rows().collect::<Vec<_>>(), all);
        let mut back: Vec<_> = t.own_rows().rev().collect();
        back.reverse();
        assert_eq!(back, all);
    }

    #[test]
    fn an_item_put_ahead_of_stored_ones_is_saved_ahead_of_them() {
        let mut t = Transcript::stored(vec![
            ("a".into(), text("first")),
            ("b".into(), tool("trek-pr:1")),
        ]);
        t.push(text("last"));
        t.take_edited_from();
        t.insert(1, text("between"));
        let between = [text("between"), tool("trek-pr:1"), text("last")];
        assert_eq!(t.iter().skip(1).cloned().collect::<Vec<_>>(), between);
        assert_eq!(appended(&t), between);
        assert_eq!(t.take_edited_from(), Some(1));
        own_rows_agree(&t);
        // The row it went ahead of leaves the store: it's a new one now.
        assert_eq!(t.changes().removed, ["b"]);
    }

    #[test]
    fn an_unread_message_goes_ahead_of_what_its_turn_ended_on() {
        let user = |t: &str| Item::User {
            text: t.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        };
        let error = || Item::Error { text: "x".into() };
        let notice = |t: &str| Item::Notice { text: t.into() };
        let end = Item::TurnEnd {
            at: 1,
            took_secs: 1,
        };
        let stop = || Item::Notice {
            text: crate::store::interrupted(),
        };
        for (items, at) in [
            (vec![], 0),
            (vec![user("a"), text("b")], 2),
            (vec![user("a"), text("b"), end.clone()], 2),
            (
                vec![user("a"), text("b"), error(), notice("Trying again")],
                2,
            ),
            (vec![user("a"), text("b"), error(), stop()], 2),
            // The turn had nothing to show: the footer is the one before's.
            (vec![user("a"), text("b"), end.clone(), stop()], 3),
        ] {
            assert_eq!(
                Transcript::unsaved(items.clone()).before_end(None),
                at,
                "{items:?}"
            );
        }
        // And never ahead of what was there as it was sent.
        let mut t = Transcript::unsaved(vec![user("a"), text("b"), error()]);
        let last = t.id_at(2).unwrap().to_string();
        t.push(stop());
        assert_eq!((t.before_end(Some(&last)), t.before_end(Some("?"))), (3, 2));
    }

    #[test]
    fn treks_own_rows_are_known_after_any_change() {
        let mut t = Transcript::stored(vec![
            ("a".into(), tool("trek-pr:1")),
            ("b".into(), text("words")),
            ("c".into(), tool("call-1")),
            ("d".into(), tool("trek-task:x")),
        ]);
        own_rows_agree(&t);
        assert_eq!(t.own_rows().map(|(ix, _)| ix).collect::<Vec<_>>(), [0, 3]);
        t.push(text("more"));
        t.push(tool("trek-pr:2"));
        own_rows_agree(&t);
        // A row that becomes one of Trek's, between two that are, and one that stops being one:
        // known while the edit is the last thing that happened, and after the next change.
        *t.get_mut(2).unwrap() = tool("trek-lineage:started:y");
        own_rows_agree(&t);
        *t.get_mut(0).unwrap() = text("gone");
        own_rows_agree(&t);
        let _ = t.last_mut();
        own_rows_agree(&t);
        assert_eq!(
            t.own_rows().map(|(ix, _)| ix).collect::<Vec<_>>(),
            [2, 3, 5]
        );
        // Editing an ordinary row changes nothing.
        let _ = t.rfind_mut(|i| matches!(i, Item::Assistant { .. }));
        own_rows_agree(&t);
        // One edited and cut off before anything else happened.
        *t.get_mut(4).unwrap() = tool("trek-pr:3");
        t.truncate(4);
        own_rows_agree(&t);
        assert_eq!(t.own_rows().count(), 2);
        t.retain(|i| !matches!(i, Item::Assistant { .. }));
        own_rows_agree(&t);
        t.push(tool("trek-pr:4"));
        own_rows_agree(&t);
        let mut fresh = Transcript::unsaved(vec![tool("trek-pr:5"), text("a")]);
        own_rows_agree(&fresh);
        fresh.prepend_unsaved(vec![text("older"), tool("trek-pr:6")]);
        own_rows_agree(&fresh);
        assert_eq!(fresh.own_rows().count(), 2);
    }

    #[test]
    fn pushes_are_appended_once() {
        let mut t = Transcript::default();
        t.push(text("a"));
        t.push(text("b"));
        assert_eq!(appended(&t), vec![text("a"), text("b")]);
        t.mark_saved();
        assert!(!t.is_dirty());
        t.push(text("c"));
        assert_eq!(appended(&t), vec![text("c")]);
    }

    #[test]
    fn edits_to_stored_rows_are_updates_and_to_new_rows_stay_appends() {
        let mut t = Transcript::stored(vec![("x".into(), text("old"))]);
        let ix = t.push(text("stream"));
        if let Some(Item::Assistant { text }) = t.get_mut(ix) {
            text.push_str("ing");
        }
        if let Some(Item::Assistant { text }) = t.get_mut(0) {
            *text = "new".into();
        }
        let c = t.changes();
        assert_eq!(c.changed, vec![("x", &text("new"))]);
        assert_eq!(c.appended.len(), 1);
        assert_eq!(c.appended[0].1, &text("streaming"));
    }

    #[test]
    fn retain_keeps_ids_aligned_and_records_removed_rows() {
        let mut t = Transcript::stored(vec![
            (
                "u".into(),
                Item::User {
                    text: "hi".into(),
                    images: vec![],
                    at: None,
                    resume: None,
                    aside: false,
                },
            ),
            ("r".into(), Item::Reasoning { text: " ".into() }),
            ("a".into(), text("answer")),
        ]);
        t.push(Item::Reasoning {
            text: String::new(),
        });
        let tail = t.push(text("more"));
        let tail_id = t.id_at(tail).unwrap().to_string();
        t.retain(|i| !matches!(i, Item::Reasoning { text } if text.trim().is_empty()));
        assert_eq!(t.len(), 3);
        assert_eq!(t.ids()[..2], ["u".to_string(), "a".to_string()]);
        assert_eq!(t.position(&tail_id), Some(2));
        let c = t.changes();
        // The stored empty row is deleted; the unsaved one simply never gets written.
        assert_eq!(c.removed, ["r".to_string()]);
        assert_eq!(c.appended, vec![(tail_id.as_str(), &text("more"))]);
    }

    #[test]
    fn remove_takes_one_row_out_and_moves_the_rest_up() {
        let mut t = Transcript::stored(vec![
            ("a".into(), text("1")),
            ("b".into(), text("2")),
            ("own".into(), tool("trek-pr:1")),
        ]);
        t.push(tool("trek-task:2"));
        let _ = t.take_edited_from();
        t.remove(1);
        t.remove(9);
        assert_eq!(t.len(), 3);
        assert_eq!(t.ids()[..2], ["a".to_string(), "own".to_string()]);
        assert_eq!(t.own_rows().map(|(ix, _)| ix).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(t.take_edited_from(), Some(1));
        assert_eq!(t.changes().removed, ["b".to_string()]);
    }

    #[test]
    fn truncate_after_drops_later_rows() {
        let mut t = Transcript::stored(vec![
            ("a".into(), text("1")),
            ("b".into(), text("2")),
            ("c".into(), text("3")),
        ]);
        let _ = t.get_mut(2);
        t.push(text("4"));
        assert!(t.truncate_after("a"));
        assert!(!t.truncate_after("zzz"));
        assert_eq!(t.len(), 1);
        let c = t.changes();
        assert_eq!(c.removed, ["b".to_string(), "c".to_string()]);
        assert!(c.changed.is_empty() && c.appended.is_empty());
    }

    #[test]
    fn the_first_position_changed_is_told_once() {
        let mut t = Transcript::stored(vec![
            ("a".into(), text("1")),
            ("b".into(), text("2")),
            ("c".into(), text("3")),
        ]);
        assert_eq!(t.take_edited_from(), Some(0), "new: all of it");
        assert_eq!(t.take_edited_from(), None);
        let _ = t.get_mut(1);
        t.push(text("4"));
        assert_eq!(t.take_edited_from(), Some(1));
        t.mark_edited(3);
        assert_eq!(t.take_edited_from(), Some(3));
        assert_eq!(t.changes().changed.len(), 1, "marking saves nothing");
        t.retain(|i| *i != text("3"));
        assert_eq!(t.take_edited_from(), Some(2));
        t.truncate(1);
        assert_eq!(t.take_edited_from(), Some(1));
        let _ = &t[0];
        assert_eq!(t.take_edited_from(), None, "reading changes nothing");
    }

    #[test]
    fn unsaved_transcripts_are_written_in_full() {
        let t = Transcript::unsaved(vec![text("1"), text("2")]);
        assert_eq!(t.ids().len(), 2);
        assert_ne!(t.ids()[0], t.ids()[1]);
        assert_eq!(appended(&t), vec![text("1"), text("2")]);
    }

    #[test]
    fn what_arrived_before_the_history_was_read_follows_it() {
        let row = |id: &str, title: &str, output: &str, status: ToolStatus| Item::Tool {
            id: id.into(),
            title: title.into(),
            detail: "look around".into(),
            output: output.into(),
            status,
        };
        let done = row("s", "Subagent", "Round one.", ToolStatus::Done);
        let ran = row("1", "Run command", "ok", ToolStatus::Done);
        let ids = ["a", "b", "c"].map(String::from);
        let history = ids.into_iter().zip([text("hi"), done, ran]).collect();
        let mut t = Transcript::stored(history);
        let mut arrived = Transcript::default();
        arrived.push(row("s", "Subagent", "", ToolStatus::Running));
        // Agents number their calls again in each session: this one isn't the history's.
        arrived.push(row("1", "Run command", "", ToolStatus::Running));
        arrived.push(text("more"));
        assert_eq!(t.follow(arrived), 1);
        let want = [
            text("hi"),
            row("s", "Subagent", "Round one.", ToolStatus::Running),
            row("1", "Run command", "ok", ToolStatus::Done),
            row("1", "Run command", "", ToolStatus::Running),
            text("more"),
        ];
        assert_eq!(t.to_vec(), want);
        assert_eq!(appended(&t), want[3..]);
    }

    #[test]
    fn history_read_late_goes_before_what_arrived_meanwhile() {
        let mut t = Transcript::default();
        let ix = t.push(text("arrived while loading"));
        let id = t.ids()[ix].clone();
        t.prepend_unsaved(vec![text("old 1"), text("old 2")]);
        assert_eq!(t.position(&id), Some(2));
        assert_eq!(t.ids().len(), 3);
        assert_eq!(
            appended(&t),
            vec![text("old 1"), text("old 2"), text("arrived while loading")]
        );
    }
}
