//! How a bot's chat feels to use: its character on the composer says what it's doing and ends in
//! what came of it, new rows arrive while old ones stand still, what's typed waits with its bot,
//! and the first bot is two presses away.

mod common;

use common::{Trek, open, run};
use gpui_kit::{SharedString, TestAppContext};
use std::time::Duration;
use trek_app::workspace::Route;
use trek_app::workspace::bots::NewTrekBot;
use trek_core::RunState;
use trek_core::store::Item;

fn bot(trek: &Trek, cx: &mut TestAppContext, name: &str) -> String {
    trek.update(cx, |ws, cx| {
        ws.bot_add_trek(
            NewTrekBot {
                name: name.into(),
                role: "Sources and facts".into(),
                agent: Some(common::mock()),
                ..Default::default()
            },
            cx,
        )
        .expect("a bot")
    })
}

fn show(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    let id = id.to_string();
    trek.update(cx, |ws, cx| {
        ws.navigate(Route::Bots, cx);
        ws.select_bot(Some(id), cx);
    });
    trek.render(cx);
}

/// Ask `bot` in its composer, and its thread.
fn ask(trek: &Trek, cx: &mut TestAppContext, bot: &str, words: &str) -> String {
    trek.click(cx, "bot-message-input");
    trek.type_text(cx, words);
    trek.press(cx, "enter");
    trek.render(cx);
    trek.read(cx, |ws, _| {
        let t = ws
            .bot(bot)
            .and_then(|b| b.trek.clone())
            .expect("a Trek bot");
        t.threads.last().cloned().expect("its thread")
    })
}

/// What the thread was last sent.
fn asked(trek: &Trek, cx: &TestAppContext, thread: &str) -> String {
    (trek.items(cx, thread).iter().rev())
        .find_map(|i| match i {
            Item::User { text, .. } => Some(text.clone()),
            _ => None,
        })
        .expect("a message")
}

fn id(s: String) -> SharedString {
    SharedString::from(s)
}

#[test]
fn the_first_bot_is_two_presses_away_and_offers_what_to_ask() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Bots, cx));
        trek.render(cx);
        // A morning check runs by itself. Another kind picked instead doesn't.
        trek.click(cx, "bots-start-brief");
        trek.render(cx);
        // Its form is in the cards' place, with Make on screen.
        assert!(!trek.visible(cx, "hire-role-docs"));
        assert!(trek.visible(cx, "hire-go"));
        trek.click(cx, "hire-roles-all");
        trek.render(cx);
        assert!(trek.visible(cx, "hire-role-docs"));
        trek.click(cx, "hire-role-researcher");
        trek.render(cx);
        trek.click(cx, "hire-make");
        trek.render(cx);
        trek.click(cx, "hire-go");
        trek.render(cx);

        let made = trek.read(cx, |ws, _| ws.bots.bots[0].trek.clone().unwrap());
        assert_eq!(made.role, "Sources and facts");
        assert!(made.schedule.is_none() && made.routine.is_empty());

        // An empty chat offers what to ask; a press only starts writing it.
        assert!(trek.visible(cx, "bot-hello"));
        assert!(!trek.visible(cx, "bot-now"), "the character is there once");
        trek.click(cx, ("bot-first-ask", 0usize));
        trek.type_text(cx, "bees");
        trek.render(cx);
        let bots = trek.read(cx, |ws, _| ws.bots.bots.clone());
        assert!(
            bots[0].trek.as_ref().unwrap().threads.is_empty(),
            "not sent"
        );
        trek.press(cx, "enter");
        let thread = trek.read(cx, |ws, _| {
            ws.bots.bots[0].trek.as_ref().unwrap().threads[0].clone()
        });
        let sent = asked(&trek, cx, &thread);
        assert!(sent.contains("Find three good sources on bees"), "{sent}");
    });
}

#[test]
fn its_character_says_what_its_doing_then_how_it_went() {
    run(async |cx| {
        let trek = open(cx);
        let wren = bot(&trek, cx, "Wren");
        show(&trek, cx, &wren);
        let thread = ask(&trek, cx, &wren, "mock:long 60s");
        trek.wait(cx, "it to be at work", |ws| {
            ws.live
                .get(&thread)
                .is_some_and(|l| l.turn_started.is_some())
        })
        .await;
        trek.render(cx);
        assert!(trek.visible(cx, "bot-now"));
        // Stop is there for as long as it works, and stops it.
        trek.click(cx, "bot-stop");
        trek.wait(cx, "it to stop", |ws| {
            ws.live
                .get(&thread)
                .is_some_and(|l| l.turn_started.is_none())
        })
        .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "bot-stop"));
        // It says it stopped, not that it finished or couldn't, with its thread a press away and
        // nothing that would send the task again.
        assert!(trek.visible(cx, "bot-now-stopped"));
        assert!(!trek.visible(cx, "bot-now-told"));
        assert!(!trek.visible(cx, "bot-again"));
        assert!(trek.visible(cx, id(format!("bot-open-{thread}"))));

        ask(&trek, cx, &wren, "mock:say Bees see ultraviolet.");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        trek.render(cx);
        assert!(trek.visible(cx, id(format!("bot-result-{thread}"))));
        assert!(trek.visible(cx, "bot-now-told"));
        assert!(!trek.visible(cx, "bot-now-stopped"));
        // The answer, ready to use.
        trek.click(cx, id(format!("bot-copy-{thread}#1")));
        let copied = cx.update(|cx| cx.read_from_clipboard().and_then(|c| c.text()));
        assert!(
            copied.as_deref().is_some_and(|c| c.contains("Bees see")),
            "{copied:?}"
        );
    });
}

#[test]
fn a_new_bot_takes_the_keys_and_its_chat_shows_what_it_asks_for() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Bots, cx));
        trek.render(cx);
        trek.click(cx, "bots-start-researcher");
        trek.render(cx);
        trek.click(cx, "hire-go");
        trek.render(cx);
        // Made, it's ready to be written to: no press on the composer first.
        trek.type_text(cx, "permission");
        trek.press(cx, "enter");
        trek.render(cx);
        let thread = trek.read(cx, |ws, _| {
            let made = ws.bots.bots[0].trek.as_ref().unwrap();
            made.threads.first().cloned().expect("it was asked")
        });
        trek.wait(cx, "it to ask", |ws| ws.bot_thread_asks(&thread).is_some())
            .await;
        trek.render(cx);
        let asks = trek.read(cx, |ws, _| ws.bot_thread_asks(&thread).unwrap());
        assert!(asks.contains("migrate.sh"), "{asks}");
        // The whole command is there, so it's answered there.
        assert!(trek.visible(cx, "bot-now-command"));
        assert!(trek.visible(cx, "bot-allow"));
        // It's all there, so no alert pops up over the composer. From another page, one does.
        assert!(trek.read(cx, |ws, _| ws.viewing(&thread, None)));
        trek.update(cx, |ws, cx| ws.navigate(Route::Notes, cx));
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.viewing(&thread, None)));
        trek.update(cx, |ws, cx| ws.navigate(Route::Bots, cx));
        trek.render(cx);
        // Settings stand over the character, so an alert does again.
        trek.click(cx, "bot-settings-open");
        trek.render(cx);
        assert!(!trek.read(cx, |ws, _| ws.viewing(&thread, None)));
        trek.click(cx, "bot-settings-close");
        trek.render(cx);
        trek.click(cx, "bot-deny");
        trek.wait(cx, "it to hear no", |ws| {
            ws.bot_thread_asks(&thread).is_none()
        })
        .await;
        trek.render(cx);
        assert!(!trek.visible(cx, "bot-allow"));
        // Asked again: a press that was on its way when it asked allows nothing.
        let before = trek.items(cx, &thread).len();
        trek.click(cx, "bot-message-input");
        trek.type_text(cx, "permission");
        trek.press(cx, "enter");
        trek.wait(cx, "it to ask again", |ws| {
            ws.bot_thread_asks(&thread).is_some()
        })
        .await;
        trek.render(cx);
        trek.click(cx, "bot-allow");
        trek.render(cx);
        assert!(trek.read(cx, |ws, _| ws.bot_thread_asks(&thread).is_some()));
        there_to_read(cx);
        // What opens its thread stays where it is, clear of a second press.
        let opens = |cx: &mut TestAppContext| trek.bounds(cx, id(format!("bot-open-{thread}")));
        let was = opens(cx).expect("Open thread");
        let allow = trek.bounds(cx, "bot-allow").expect("Allow");
        assert!(allow.right() <= was.left());
        trek.click(cx, "bot-allow");
        trek.wait(cx, "it to hear yes", |ws| {
            ws.bot_thread_asks(&thread).is_none()
        })
        .await;
        trek.render(cx);
        assert_eq!(opens(cx).map(|b| b.origin.x), Some(was.origin.x));
        assert!(trek.items(cx, &thread).len() > before);
    });
}

/// What's beside the character has been there long enough to be read. The clock stands still
/// otherwise, so a press before this is early however slow the computer is.
fn there_to_read(cx: &TestAppContext) {
    cx.executor()
        .advance_clock(trek_app::thread_view::KEY_GUARD);
}

/// Press `what` as the second half of a double click does.
fn second_press(trek: &Trek, cx: &mut TestAppContext, what: &'static str) {
    use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
    let position = trek.bounds(cx, what).expect(what).center();
    trek.window(cx, |window, cx| {
        window.dispatch_event(
            PlatformInput::MouseDown(MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::default(),
                click_count: 2,
                first_mouse: false,
            }),
            cx,
        );
        window.dispatch_event(
            PlatformInput::MouseUp(MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::default(),
                click_count: 2,
            }),
            cx,
        );
    });
    cx.run_until_parked();
}

/// Ask `bot` for something it needs an OK for, in a thread of its own, and wait until it asks.
async fn asks_first(trek: &Trek, cx: &mut TestAppContext, bot: &str) -> String {
    trek.click(cx, "bot-new-chat");
    trek.render(cx);
    let thread = ask(trek, cx, bot, "permission");
    trek.wait(cx, "it to ask", |ws| ws.bot_thread_may(&thread).is_some())
        .await;
    trek.render(cx);
    thread
}

/// What `thread` asks to be allowed, by its request's id.
fn request(trek: &Trek, cx: &TestAppContext, thread: &str) -> Option<String> {
    trek.read(cx, |ws, _| {
        let live = ws.live.get(thread)?;
        live.permissions.first().map(|p| p.request_id.clone())
    })
}

#[test]
fn a_press_allows_only_what_was_there_to_read() {
    run(async |cx| {
        let trek = open(cx);
        let (wren, quill) = (bot(&trek, cx, "Wren"), bot(&trek, cx, "Quill"));
        show(&trek, cx, &quill);
        let other = asks_first(&trek, cx, &quill).await;
        show(&trek, cx, &wren);
        let one = asks_first(&trek, cx, &wren).await;
        let two = asks_first(&trek, cx, &wren).await;
        // Each session numbers its requests from the start.
        let same = request(&trek, cx, &one).expect("a request");
        for thread in [&two, &other] {
            assert_eq!(request(&trek, cx, thread).as_ref(), Some(&same));
        }

        // Read, the first is allowed. The next press falls on the other thread's request, which
        // has only just come up.
        there_to_read(cx);
        trek.click(cx, "bot-allow");
        trek.render(cx);
        let mut left: Vec<&String> = vec![&one, &two];
        left.retain(|t| request(&trek, cx, t).is_some());
        assert_eq!(left.len(), 1, "one is allowed");
        assert!(trek.visible(cx, "bot-allow"));
        trek.click(cx, "bot-allow");
        trek.render(cx);
        assert!(
            request(&trek, cx, left[0]).is_some(),
            "nobody read this one yet"
        );
        // However slow a double click is, its second half allows nothing.
        there_to_read(cx);
        second_press(&trek, cx, "bot-allow");
        trek.render(cx);
        assert!(request(&trek, cx, left[0]).is_some());

        // Another bot's, picked just now, wasn't read either.
        trek.click(cx, id(format!("bot-row-{quill}")));
        trek.render(cx);
        trek.click(cx, "bot-allow");
        trek.render(cx);
        assert!(request(&trek, cx, &other).is_some());
        there_to_read(cx);
        trek.click(cx, "bot-allow");
        trek.render(cx);
        assert!(request(&trek, cx, &other).is_none());
    });
}

#[test]
fn a_command_its_agent_only_described_is_answered_in_its_thread() {
    run(async |cx| {
        let trek = open(cx);
        let wren = bot(&trek, cx, "Wren");
        show(&trek, cx, &wren);
        let thread = asks_first(&trek, cx, &wren).await;
        assert!(trek.visible(cx, "bot-allow"));
        trek.update(cx, |ws, cx| {
            let live = ws.live.get_mut(&thread).expect("its thread");
            live.permissions[0].call.as_mut().expect("a call").described = true;
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "bot-allow"));
        assert!(!trek.visible(cx, "bot-now-command"));
        assert!(trek.visible(cx, id(format!("bot-open-{thread}"))), "Review");
    });
}

#[test]
fn try_again_sends_nothing_for_a_press_meant_for_stop() {
    run(async |cx| {
        let trek = open(cx);
        let wren = bot(&trek, cx, "Wren");
        show(&trek, cx, &wren);
        let thread = ask(&trek, cx, &wren, "mock:error");
        trek.wait(cx, "it to fail", |ws| {
            ws.thread_state(&thread) == trek_app::workspace::ThreadState::Failed
        })
        .await;
        trek.render(cx);
        let sent = |cx: &TestAppContext| {
            (trek.items(cx, &thread).iter())
                .filter(|i| matches!(i, Item::User { .. }))
                .count()
        };
        assert_eq!(sent(cx), 1);
        // It ended as Stop was about to be pressed.
        trek.click(cx, "bot-again");
        trek.render(cx);
        assert_eq!(sent(cx), 1);
        there_to_read(cx);
        second_press(&trek, cx, "bot-again");
        trek.render(cx);
        assert_eq!(sent(cx), 1);
        trek.click(cx, "bot-again");
        trek.render(cx);
        assert_eq!(sent(cx), 2);
    });
}

#[test]
fn a_file_under_an_answer_goes_when_the_file_does() {
    run(async |cx| {
        let trek = open(cx);
        let wren = bot(&trek, cx, "Wren");
        show(&trek, cx, &wren);
        let thread = ask(&trek, cx, &wren, "mock:write bees.md");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        trek.render(cx);
        let file = || id(format!("bot-file-{thread}#0-0"));
        trek.wait_until(cx, "the file it wrote", |trek, cx| {
            trek.render(cx);
            trek.visible(cx, file())
        })
        .await;
        let cwd = trek.read(cx, |ws, _| ws.thread(&thread).and_then(|t| t.cwd.clone()));
        std::fs::remove_file(cwd.expect("its folder").join("bees.md")).expect("it's there");
        cx.executor().advance_clock(Duration::from_secs(3));
        trek.render(cx);
        trek.render(cx);
        assert!(!trek.visible(cx, file()));
    });
}

#[test]
fn what_you_typed_waits_with_its_bot() {
    run(async |cx| {
        let trek = open(cx);
        let (wren, quill) = (bot(&trek, cx, "Wren"), bot(&trek, cx, "Quill"));
        show(&trek, cx, &wren);
        trek.click(cx, "bot-message-input");
        trek.type_text(cx, "mock:say half a tho");
        trek.click(cx, id(format!("bot-row-{quill}")));
        trek.render(cx);
        // The other bot isn't sent the first one's words.
        let thread = ask(&trek, cx, &quill, "mock:say hello");
        let sent = asked(&trek, cx, &thread);
        assert!(sent.contains("mock:say hello"), "{sent}");
        assert!(!sent.contains("half a tho"), "{sent}");

        trek.click(cx, id(format!("bot-row-{wren}")));
        trek.render(cx);
        let thread = ask(&trek, cx, &wren, "ught");
        let sent = asked(&trek, cx, &thread);
        assert!(sent.contains("half a thought"), "{sent}");
    });
}

#[test]
fn a_chat_opens_still_and_the_one_that_was_asked_slides_up() {
    run(async |cx| {
        let trek = open(cx);
        let (wren, quill) = (bot(&trek, cx, "Wren"), bot(&trek, cx, "Quill"));
        show(&trek, cx, &wren);
        let thread = ask(&trek, cx, &wren, "mock:say one");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        show(&trek, cx, &quill);
        let thread = ask(&trek, cx, &quill, "mock:say two");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        cx.update(|cx| cx.set_reduce_motion(false));
        trek.render(cx);
        cx.executor().advance_clock(Duration::from_secs(1));
        trek.render(cx);
        let row = |cx: &mut TestAppContext, b: &str| {
            trek.bounds(cx, id(format!("bot-row-{b}")))
                .expect("its row")
                .origin
                .y
        };
        let (top, under) = (row(cx, &quill), row(cx, &wren));
        assert!(top < under, "the newest is first");

        // Asked again, the lower one goes up past the other, from where it was.
        trek.update(cx, |ws, cx| {
            ws.bot_send(&wren, None, "mock:say three".into(), vec![], cx)
        });
        trek.render(cx);
        cx.executor().advance_clock(Duration::from_millis(50));
        trek.render(cx);
        let part_way = row(cx, &wren);
        assert!(part_way > top && part_way <= under, "{part_way:?}");
        cx.executor().advance_clock(Duration::from_secs(1));
        trek.render(cx);
        assert_eq!(row(cx, &wren), top);

        // With Reduce motion it's there at once.
        cx.update(|cx| cx.set_reduce_motion(true));
        trek.update(cx, |ws, cx| {
            ws.bot_send(&quill, None, "mock:say four".into(), vec![], cx)
        });
        trek.render(cx);
        assert_eq!(row(cx, &quill), top);
    });
}

#[test]
fn a_bot_that_needs_you_stays_over_the_ones_that_dont() {
    run(async |cx| {
        let trek = open(cx);
        let (wren, quill) = (bot(&trek, cx, "Wren"), bot(&trek, cx, "Quill"));
        show(&trek, cx, &wren);
        let thread = ask(&trek, cx, &wren, "permission");
        trek.wait(cx, "it to ask", |ws| ws.bot_thread_asks(&thread).is_some())
            .await;
        show(&trek, cx, &quill);
        let later = ask(&trek, cx, &quill, "mock:say two");
        trek.wait_done(cx, &later, RunState::Idle).await;
        trek.render(cx);
        let row = |cx: &mut TestAppContext, b: &str| {
            trek.bounds(cx, id(format!("bot-row-{b}")))
                .expect("its row")
                .origin
                .y
        };
        assert!(row(cx, &wren) < row(cx, &quill), "it waits, so it's first");
        // Answered, it goes by when it last said anything.
        show(&trek, cx, &wren);
        trek.click(cx, "bot-deny");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        show(&trek, cx, &quill);
        let last = ask(&trek, cx, &quill, "mock:say three");
        trek.wait_done(cx, &last, RunState::Idle).await;
        trek.render(cx);
        assert!(row(cx, &quill) < row(cx, &wren));
    });
}

#[test]
fn a_long_chat_slides_up_for_what_comes_and_unfolds_in_place() {
    run(async |cx| {
        let trek = open(cx);
        let wren = bot(&trek, cx, "Wren");
        show(&trek, cx, &wren);
        for n in 0..12 {
            let thread = ask(&trek, cx, &wren, &format!("mock:say {n}"));
            trek.wait_done(cx, &thread, RunState::Idle).await;
        }
        let thread = ask(&trek, cx, &wren, "mock:explore 1s");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        cx.update(|cx| cx.set_reduce_motion(false));
        let y = |cx: &mut TestAppContext, what: &str| {
            trek.bounds(cx, id(format!("{what}-{thread}#12")))
                .expect("its row")
                .origin
                .y
        };
        let later = |cx: &mut TestAppContext, ms: u64| {
            cx.executor().advance_clock(Duration::from_millis(ms));
            trek.render(cx);
        };
        trek.render(cx);
        later(cx, 1000);
        later(cx, 0);

        // Its steps are one line, which opens downward from where it was pressed.
        let line = y(cx, "bot-steps");
        trek.click(cx, id(format!("bot-steps-{thread}#12")));
        trek.render(cx);
        assert_eq!(y(cx, "bot-steps"), line);
        later(cx, 1000);
        assert_eq!(y(cx, "bot-steps"), line);
        trek.click(cx, id(format!("bot-steps-{thread}#12")));
        trek.render(cx);
        later(cx, 1000);
        later(cx, 0);

        // What comes in is under it, and it goes up from where it was seen.
        let answer = y(cx, "bot-answer");
        trek.update(cx, |ws, cx| {
            ws.bot_send(&wren, None, "mock:long 60s".into(), vec![], cx)
        });
        trek.render(cx);
        assert!((y(cx, "bot-answer") - answer).abs() < gpui_kit::px(3.));
        later(cx, 60);
        let part_way = y(cx, "bot-answer");
        later(cx, 1000);
        assert!(y(cx, "bot-answer") < part_way && part_way < answer);
    });
}
