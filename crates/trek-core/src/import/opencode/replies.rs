//! Replies missing from chats Trek already keeps. Until Trek read the parts OpenCode 2 stores apart
//! (`parts_v2`), a chat imported from it had only the user's messages, and opening one to write in
//! it saved it that way. Those chats get their replies from OpenCode when they're next read.

use super::load;
use crate::store::{Item, Store};
use crate::types::ThreadSource;
use std::collections::HashSet;

fn is_user(item: &Item) -> bool {
    matches!(item, Item::User { .. })
}

fn is_reply(item: &Item) -> bool {
    matches!(
        item,
        Item::Assistant { .. } | Item::Reasoning { .. } | Item::Tool { .. }
    )
}

/// How many of a chat's first messages have nothing said to them.
fn unanswered(stored: &[(String, Item)]) -> usize {
    let first_reply = stored.iter().position(|(_, i)| is_reply(i));
    let users = |rows: &[(String, Item)]| rows.iter().filter(|(_, i)| is_user(i)).count();
    match first_reply {
        // The last message before a reply is the one it answers.
        Some(at) => users(&stored[..at]).saturating_sub(1),
        None => users(stored),
    }
}

/// Whether a chat's first message has no reply stored, as an incomplete import's hasn't.
pub fn lacks_replies(source: ThreadSource, stored: &[(String, Item)]) -> bool {
    source == ThreadSource::OpenCode && unanswered(stored) > 0
}

/// `stored`, with what `read` (OpenCode's own copy) has between the messages nothing was said to.
/// The user's messages keep their ids, and everything from the first reply stored on stays as it
/// is. `None` when there's nothing to add, or the two aren't the same chat.
fn restored(stored: Vec<(String, Item)>, read: &[Item]) -> Option<Vec<(String, Item)>> {
    let text = |item: &Item| match item {
        Item::User { text, .. } => Some(text.clone()),
        _ => None,
    };
    let starts: Vec<usize> = (0..read.len()).filter(|&i| is_user(&read[i])).collect();
    let mine: Vec<usize> = (0..stored.len())
        .filter(|&i| is_user(&stored[i].1))
        .collect();
    let same = (mine.iter().zip(&starts))
        .take(unanswered(&stored))
        .take_while(|(m, r)| text(&stored[**m].1) == text(&read[**r]))
        .count();
    let upto = starts.get(same).copied().unwrap_or(read.len());
    if same == 0 || !read[..upto].iter().any(is_reply) {
        return None;
    }
    // Where what's kept begins: the next message, or what follows the last one's own end.
    let last = mine[same - 1] + 1;
    let ended = stored[last..]
        .iter()
        .take_while(|(_, i)| matches!(i, Item::TurnEnd { .. }))
        .count();
    let mut kept = stored;
    let tail = kept.split_off(last + ended);
    let mut messages = kept.into_iter().filter(|(_, i)| is_user(i));
    let mut out: Vec<(String, Item)> = vec![];
    for item in &read[..upto] {
        out.push(match is_user(item) {
            true => messages.next()?,
            false => (uuid::Uuid::new_v4().to_string(), item.clone()),
        });
    }
    out.extend(tail);
    Some(out)
}

/// Give chat `thread_id` the replies its import missed, if OpenCode still has them. Reads
/// OpenCode's database: run it off the main thread, before the chat is read.
pub fn restore(store: &Store, thread_id: &str) -> anyhow::Result<bool> {
    let Some(thread) = store.thread(thread_id)? else {
        return Ok(false);
    };
    if thread.source != ThreadSource::OpenCode {
        return Ok(false);
    }
    let Some(session) = thread.native_id else {
        return Ok(false);
    };
    let stored = store.items_with_ids(thread_id)?;
    if !lacks_replies(thread.source, &stored) {
        return Ok(false);
    }
    let had: HashSet<String> = stored.iter().map(|(id, _)| id.clone()).collect();
    match restored(stored, &load(&session)?) {
        Some(rows) => store.replace_items(thread_id, &had, &rows),
        None => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(text: &str) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: Some(1),
            resume: None,
            aside: false,
        }
    }

    fn said(text: &str) -> Item {
        Item::Assistant { text: text.into() }
    }

    fn end() -> Item {
        Item::TurnEnd {
            at: 2,
            took_secs: 1,
        }
    }

    fn rows(items: Vec<Item>) -> Vec<(String, Item)> {
        (items.into_iter().enumerate())
            .map(|(i, item)| (format!("s{i}"), item))
            .collect()
    }

    fn items(rows: &[(String, Item)]) -> Vec<Item> {
        rows.iter().map(|(_, i)| i.clone()).collect()
    }

    fn whole() -> Vec<Item> {
        vec![user("one"), said("1"), end(), user("two"), said("2"), end()]
    }

    #[test]
    fn a_chat_saved_with_no_replies_gets_them_all() {
        let stored = rows(vec![user("one"), end(), user("two"), end()]);
        assert!(lacks_replies(ThreadSource::OpenCode, &stored));
        assert!(!lacks_replies(ThreadSource::Codex, &stored));
        let got = restored(stored, &whole()).unwrap();
        assert_eq!(items(&got), whole());
        // What points at a message still finds it.
        assert_eq!((got[0].0.as_str(), got[3].0.as_str()), ("s0", "s2"));
        assert!(!lacks_replies(ThreadSource::OpenCode, &got));
    }

    #[test]
    fn what_was_said_in_trek_since_stays_as_it_is() {
        let mut read = whole();
        read.extend([user("three, as sent"), said("3, shorter"), end()]);
        let stored = rows(vec![
            user("one"),
            end(),
            user("two"),
            end(),
            user("three"),
            said("3"),
            end(),
        ]);
        let got = restored(stored, &read).unwrap();
        let mut want = whole();
        want.extend([user("three"), said("3"), end()]);
        assert_eq!(items(&got), want);
        assert_eq!(got[6].0, "s4");
        // A message OpenCode never got, and a notice, stay too.
        let notice = Item::Error { text: "no".into() };
        let stored = rows(vec![user("one"), user("two"), user("lost"), notice.clone()]);
        let got = restored(stored, &whole()).unwrap();
        let mut want = whole();
        want.extend([user("lost"), notice]);
        assert_eq!(items(&got), want);
    }

    #[test]
    fn a_whole_chat_or_another_one_is_left_alone() {
        assert!(!lacks_replies(ThreadSource::OpenCode, &rows(whole())));
        assert!(restored(rows(whole()), &whole()).is_none());
        assert!(restored(rows(vec![user("else")]), &whole()).is_none());
        assert!(restored(rows(vec![user("one")]), &[]).is_none());
        assert!(restored(rows(vec![user("one")]), &[user("one")]).is_none());
    }

    #[test]
    fn a_chat_s_rows_are_replaced_only_when_they_are_the_ones_read() {
        let s = Store::in_memory().unwrap();
        let stored = rows(vec![user("one"), user("two")]);
        s.append_items("t", stored.iter().map(|(id, i)| (id.as_str(), i)))
            .unwrap();
        let had: HashSet<String> = stored.iter().map(|(id, _)| id.clone()).collect();
        let got = restored(stored, &whole()).unwrap();
        let fewer = HashSet::from(["s0".to_string()]);
        assert!(!s.replace_items("t", &fewer, &got).unwrap());
        assert_eq!(s.items("t").unwrap().len(), 2);
        assert!(s.replace_items("t", &had, &got).unwrap());
        assert_eq!(s.items_with_ids("t").unwrap(), got);
    }
}
