//! Read aloud in the app: an answer spoken with the computer's own voice (`trek_core::speech`),
//! one at a time. Which answer is being read is a global, so its button (in every window's
//! transcript) shows Stop while it is, and goes back when it's done.

use gpui_kit::{App, Global, Task, Window};
use std::time::Duration;
use trek_core::speech::{Reading, Voice, speakable, speaker};
use trek_i18n::said;

/// How often a reading is checked for having finished.
const POLL: Duration = Duration::from_millis(250);

#[derive(Default)]
pub struct Speech {
    /// What's being read: its thread, and the item its turn ends at.
    playing: Option<(String, usize)>,
    /// Counts readings, so a finished one's check can't end the next.
    serial: u64,
    /// Tests: what would have been said, instead of a voice.
    stand_in: Option<Vec<String>>,
    _watch: Option<Task<()>>,
}

impl Global for Speech {}

/// Whether there's a voice to read with (else there's no button).
pub fn available(cx: &App) -> bool {
    cx.try_global::<Speech>()
        .is_some_and(|s| s.stand_in.is_some())
        || trek_core::speech::available()
}

/// Whether the turn of `thread` ending at item `ix` is being read.
pub fn is_playing(thread: &str, ix: usize, cx: &App) -> bool {
    cx.try_global::<Speech>()
        .and_then(|s| s.playing.as_ref())
        .is_some_and(|(t, i)| t == thread && *i == ix)
}

/// What's being read, if anything.
pub fn playing(cx: &App) -> Option<(String, usize)> {
    cx.try_global::<Speech>().and_then(|s| s.playing.clone())
}

/// Read the turn of `thread` ending at `ix` (its answer, `markdown`) aloud, or stop it if it's
/// the one being read. Whatever else was being read stops.
pub fn toggle(thread: &str, ix: usize, markdown: &str, window: &mut Window, cx: &mut App) {
    if is_playing(thread, ix, cx) {
        stop(cx);
        return;
    }
    let stand_in = cx.default_global::<Speech>().stand_in.is_some();
    let started = if stand_in {
        let said = speakable(markdown);
        match said.trim().is_empty() {
            true => Err(said!("speech-nothing")),
            false => {
                if let Some(s) = cx.global_mut::<Speech>().stand_in.as_mut() {
                    s.push(said);
                }
                Ok(())
            }
        }
    } else {
        Ok(())
    };
    if let Err(e) = started {
        stop(cx);
        crate::toast::push(window, e.shown().into_owned(), cx);
        return;
    }
    // What was being read stops now; this one starts on a thread, once that has gone quiet.
    let turn = if stand_in { 0 } else { speaker().turn() };
    let serial = {
        let s = cx.global_mut::<Speech>();
        s.serial += 1;
        s.playing = Some((thread.to_string(), ix));
        s.serial
    };
    if stand_in {
        return;
    }
    let handle = window.window_handle();
    let markdown = markdown.to_string();
    let started = cx
        .background_executor()
        .spawn(async move { speaker().speak(turn, &markdown, &Voice::default()) });
    let watch = cx.spawn(async move |cx| {
        let mut started = started.await.err().map(Reading::Failed);
        loop {
            let reading = match started.take() {
                Some(failed) => failed,
                None => {
                    cx.background_executor().timer(POLL).await;
                    speaker().poll()
                }
            };
            if reading == Reading::Speaking {
                continue;
            }
            cx.update(|cx| {
                if cx.global::<Speech>().serial != serial {
                    return;
                }
                if let Reading::Failed(why) = reading {
                    let _ = handle.update(cx, |_, window, cx| {
                        crate::toast::push(
                            window,
                            crate::toast::Toast::error(why.shown().into_owned()),
                            cx,
                        )
                    });
                }
                let s = cx.global_mut::<Speech>();
                s.playing = None;
                s._watch = None;
            });
            break;
        }
    });
    cx.global_mut::<Speech>()._watch = Some(watch);
}

/// Stop reading, if it is.
pub fn stop(cx: &mut App) {
    speaker().stop();
    let s = cx.default_global::<Speech>();
    if s.playing.is_some() {
        s.serial += 1;
        s.playing = None;
        s._watch = None;
    }
}

/// Tests: readings are kept as text (see [`said`]) instead of spoken, and the button shows as
/// it would with a voice.
pub fn stand_in(cx: &mut App) {
    cx.default_global::<Speech>().stand_in = Some(vec![]);
}

/// Tests: what was read aloud, in order (with [`stand_in`]).
pub fn said(cx: &App) -> Vec<String> {
    cx.try_global::<Speech>()
        .and_then(|s| s.stand_in.clone())
        .unwrap_or_default()
}
