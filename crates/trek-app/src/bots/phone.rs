//! What a phone's list says of a bot, in the words and with the character its row has here.
use super::cast::Character;
use super::portrait::{Mood, mood};
use super::*;

/// `bot`'s character and how it looks now (none: it has a picture of its own).
pub(crate) fn look(bot: &Bot, status: Status, ws: &Workspace) -> Option<trek_remote::BotLook> {
    let Avatar::Pal(n) = bot.avatar() else {
        return None;
    };
    let (_, dressed) = Avatar::look(n);
    let who = Character::of(n).who();
    Some(trek_remote::BotLook {
        character: who.key.into(),
        dressed,
        wears: dressed.then(|| who.wears().to_string()),
        mood: match mood(bot, status, ws) {
            Mood::Idle => "idle",
            Mood::Thinking => "thinking",
            Mood::Working => "working",
            Mood::Alert => "alert",
            Mood::Happy => "happy",
            Mood::Sad => "sad",
            Mood::Resting => "resting",
        }
        .into(),
    })
}

/// What `thread` is at: the step running, else thinking or writing its answer. In English, as all
/// a phone is told.
pub(crate) fn step(thread: &str, ws: &Workspace) -> String {
    let items = ws.bot_transcript(thread);
    // Its last task alone: a thread can be long.
    let from = (items.iter())
        .rposition(|i| matches!(i, Item::User { aside: false, .. }))
        .unwrap_or(0);
    now::doing(turns(&items[from..]).last()).to_string()
}

/// What `bot` needs the user for, where its threads say.
pub(crate) fn wants(bot: &Bot, ws: &Workspace) -> Option<String> {
    let threads = &bot.trek.as_ref()?.threads;
    match (threads.iter().rev()).find_map(|t| ws.bot_thread_asks_phone(t)) {
        Some(asks) => Some(one_line(&asks, 80)),
        None => now::failed(bot, ws).then(|| said!("bot-now-failed").to_string()),
    }
}

/// `text` as a row previews it: one line, without markdown's marks, `most` characters at most.
pub(crate) fn preview(text: &str, most: usize) -> String {
    one_line(&plain(text), most)
}

/// What starts bot `id` by itself, by the names its settings have.
pub(crate) fn starts(id: &str, ws: &Workspace) -> Vec<String> {
    let events = ws.bot_events(id);
    (ws.bot_events_offered(id).into_iter())
        .filter(|on| events.watch(*on).ready(*on))
        .map(|on| events::title(on).to_string())
        .collect()
}
