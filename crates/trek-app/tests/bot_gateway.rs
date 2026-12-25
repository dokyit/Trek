//! A chat app as a way in to a Trek bot, end to end: a Telegram that lives in memory
//! (`trek_core::bots::fake::Telegram`) on one side, the mock agent on the other, and Trek's own
//! reading, pairing, threads, answers, approvals and files between them. Nothing leaves the
//! process, and no token here was ever a real one.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use trek_agents::Decision;
use trek_app::workspace::ThreadState;
use trek_app::workspace::bot_gateway::Reading;
use trek_app::workspace::bots::NewTrekBot;
use trek_core::bots::{self, Author, Control, Platform, Status, fake};
use trek_core::store::Item;

/// The person who pairs: their Telegram id, which is also their private chat's.
const TOBY: i64 = 4242;

struct Setup {
    tg: fake::Telegram,
    /// The Telegram bot, as Trek knows it.
    helper: String,
    /// The Trek bot that answers for it.
    quill: String,
}

fn chat() -> String {
    TOBY.to_string()
}

/// A Trek bot, and a Telegram bot connected after it (so the Trek bot answers).
fn setup(trek: &Trek, cx: &mut TestAppContext) -> Setup {
    let tg = fake::Telegram::default();
    let (helper, quill) = trek.update(cx, |ws, cx| {
        ws.bots_stand_in(Platform::Telegram, tg.arc());
        let quill = ws
            .bot_add_trek(
                NewTrekBot {
                    name: "Quill".into(),
                    ..Default::default()
                },
                cx,
            )
            .expect("a Trek bot");
        let remote = bots::Remote {
            id: fake::BOT_ID.to_string(),
            name: "Trek Helper".into(),
            detail: "@trek_helper_bot".into(),
            conversation: None,
        };
        let helper = ws
            .bot_add(
                Platform::Telegram,
                &fake::telegram_token(),
                None,
                Some(remote),
                "",
                None,
                cx,
            )
            .expect("a Telegram bot");
        (helper, quill)
    });
    Setup { tg, helper, quill }
}

/// Toby opens the pairing link and presses Start.
async fn pair(trek: &Trek, cx: &mut TestAppContext, s: &Setup) {
    let code = trek.update(cx, |ws, _| ws.bot_pair_code(&s.helper));
    s.tg.says(TOBY, "Toby", &format!("/start {}", code.code));
    let helper = s.helper.clone();
    trek.wait(cx, "Toby to be paired", move |ws| {
        ws.bot(&helper)
            .and_then(|b| b.link.as_ref())
            .is_some_and(|l| l.paired(&chat()))
    })
    .await;
}

/// Wait until the bot has said something containing `text` in Toby's chat.
async fn said(trek: &Trek, cx: &mut TestAppContext, s: &Setup, text: &str) {
    let tg = s.tg.clone();
    let want = text.to_string();
    trek.wait_until(cx, &format!("the bot to say {text:?}"), move |_, _| {
        tg.showing(&chat()).iter().any(|o| o.text.contains(&want))
    })
    .await;
}

/// The thread behind Toby's chat.
fn thread(trek: &Trek, cx: &TestAppContext, s: &Setup) -> Option<String> {
    trek.read(cx, |ws, _| {
        ws.bot(&s.helper)
            .and_then(|b| ws.bot_chat_thread(b, &chat()))
    })
}

#[test]
fn a_stranger_reaches_no_agent_and_a_code_pairs_one_person_once() {
    run(async |cx| {
        let trek = open(cx);
        let s = setup(&trek, cx);
        // Connected after a Trek bot: that bot answers, nobody is paired.
        let (answers, people) = trek.read(cx, |ws, _| {
            let link = ws.bot(&s.helper).and_then(|b| b.link.clone()).unwrap();
            (link.answers, link.people.len())
        });
        assert_eq!(answers.as_deref(), Some(s.quill.as_str()));
        assert_eq!(people, 0);
        let before = trek.read(cx, |ws, _| ws.threads.len());

        // Someone who isn't paired is told it's private, and starts nothing.
        s.tg.says(9, "Mallory", "mock:say pwned");
        let tg = s.tg.clone();
        trek.wait_until(cx, "the private notice", move |_, _| {
            tg.showing("9").iter().any(|o| o.text.contains("private"))
        })
        .await;
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), before);
        // A second message within the hour gets no second notice.
        s.tg.says(9, "Mallory", "hello?");
        let tg = s.tg.clone();
        trek.wait_until(cx, "the second message to be read", move |_, _| {
            tg.pending() == 0
        })
        .await;
        cx.run_until_parked();
        assert_eq!(s.tg.showing("9").len(), 1);

        // The code Trek shows pairs whoever sends it.
        let code = trek.update(cx, |ws, _| ws.bot_pair_code(&s.helper)).code;
        pair(&trek, cx, &s).await;
        said(&trek, cx, &s, "Quill").await;
        let (people, activity) = trek.read(cx, |ws, _| {
            (
                ws.bot(&s.helper).unwrap().link.clone().unwrap().people,
                ws.bots.log(&s.helper).unwrap().activity.clone(),
            )
        });
        assert_eq!(people.len(), 1);
        assert_eq!(people[0].name, "Toby");
        assert!(activity.iter().any(|a| a.text.contains("Paired with Toby")));
        // Its commands show in Telegram's menu.
        let tg = s.tg.clone();
        trek.wait_until(cx, "the commands to be set", move |_, _| {
            tg.commands().iter().any(|(c, _)| c == "new")
        })
        .await;

        // The code worked once: the same one pairs nobody else.
        let used = people[0].clone();
        // Trek's copy of the chat says what Toby did, not the code.
        let old = trek.read(cx, |ws, _| ws.bots.log(&s.helper).unwrap().messages.clone());
        assert!(old.iter().any(|m| m.text == "Opened the pairing link"));
        assert!(old.iter().all(|m| !m.text.contains(&code)));
        s.tg.says(77, "Eve", &format!("/start {code}"));
        let tg = s.tg.clone();
        trek.wait_until(cx, "Eve to be answered", move |_, _| {
            !tg.showing("77").is_empty()
        })
        .await;
        let people = trek.read(cx, |ws, _| {
            ws.bot(&s.helper).unwrap().link.clone().unwrap().people
        });
        assert_eq!(people, vec![used]);

        // Unpaired on the computer: Toby is a stranger again.
        trek.update(cx, |ws, cx| ws.bot_unpair(&s.helper, &chat(), cx));
        let before = trek.read(cx, |ws, _| ws.threads.len());
        s.tg.says(TOBY, "Toby", "mock:say still there?");
        let tg = s.tg.clone();
        trek.wait_until(cx, "the private notice for Toby", move |_, _| {
            tg.showing(&chat())
                .iter()
                .any(|o| o.text.contains("private"))
        })
        .await;
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), before);
    });
}

#[test]
fn a_message_starts_a_thread_and_the_answer_comes_back_to_the_chat() {
    run(async |cx| {
        let trek = open(cx);
        let s = setup(&trek, cx);
        pair(&trek, cx, &s).await;

        s.tg.says(TOBY, "Toby", "mock:say It was the **signing** step.");
        said(&trek, cx, &s, "signing").await;
        // The bot showed as writing before it answered, and the answer went as Telegram's HTML.
        assert!(s.tg.typing() >= 1);
        let answer = s.tg.last().unwrap();
        assert!(answer.html, "markdown goes as HTML: {answer:?}");
        assert_eq!(answer.text, "It was the <b>signing</b> step.");
        let first = thread(&trek, cx, &s).expect("the chat's thread");
        let items = trek.items(cx, &first);
        let opening = items
            .iter()
            .find_map(|i| match i {
                Item::User { text, .. } => Some(text.clone()),
                _ => None,
            })
            .unwrap();
        assert!(opening.starts_with("You are Quill"), "{opening}");
        assert!(opening.contains("Toby is writing to you from Telegram"));
        // It's one of Quill's threads, and nothing in the chat waits on the user.
        let (quills, status, waiting) = trek.read(cx, |ws, _| {
            let helper = ws.bot(&s.helper).unwrap();
            (
                ws.bot(&s.quill).unwrap().trek.clone().unwrap().threads,
                ws.bot_status(helper, &ws.threads_calling()),
                ws.bots.log(&s.helper).unwrap().waiting(),
            )
        });
        assert!(quills.contains(&first));
        assert_ne!(status, Status::NeedsYou);
        assert!(waiting.is_empty(), "{waiting:?}");
        // Trek's page of the bot has both sides of the chat.
        let log = trek.read(cx, |ws, _| {
            ws.bots.log(&s.helper).unwrap().conversation(&chat())
        });
        assert!(
            log.iter()
                .any(|m| m.author == Author::Bot && m.text.contains("signing"))
        );
        assert!(
            log.iter()
                .any(|m| matches!(&m.author, Author::Person(n) if n == "Toby"))
        );

        // The next message goes on in the same thread.
        s.tg.says(TOBY, "Toby", "mock:say Thursday.");
        said(&trek, cx, &s, "Thursday.").await;
        assert_eq!(thread(&trek, cx, &s).as_deref(), Some(first.as_str()));

        // /status says nothing runs; /new starts over.
        s.tg.says(TOBY, "Toby", "/status");
        said(&trek, cx, &s, "Nothing is running").await;
        s.tg.says(TOBY, "Toby", "/new");
        said(&trek, cx, &s, "new thread").await;
        s.tg.says(TOBY, "Toby", "mock:say Fresh.");
        said(&trek, cx, &s, "Fresh.").await;
        let second = thread(&trek, cx, &s).expect("the new thread");
        assert_ne!(second, first);

        // What's typed to Quill in Trek isn't answered on Toby's phone: it gets its own thread.
        trek.update(cx, |ws, cx| {
            ws.bot_send(&s.quill, None, "mock:say Local.".into(), vec![], cx)
        });
        let quill = s.quill.clone();
        trek.wait(cx, "Quill's own thread to finish", move |ws| {
            let threads = &ws.bot(&quill).unwrap().trek.as_ref().unwrap().threads;
            threads.len() == 3
                && threads
                    .last()
                    .is_some_and(|t| ws.thread_state(t) == ThreadState::Finished)
        })
        .await;
        cx.run_until_parked();
        assert!(!s.tg.sent().iter().any(|o| o.text.contains("Local.")));
    });
}

/// The owner lets Quill use a secret unasked. What a chat app's people write to it is still asked
/// about, each time, and so is all that follows in a chat they've written in.
#[test]
fn a_bots_secret_is_asked_about_in_a_chat_apps_thread_whatever_the_owner_granted() {
    use serde_json::json;
    use trek_core::secrets::grants::{self, Grant, Length};
    run(async |cx| {
        let value = format!("k{}", uuid::Uuid::new_v4().simple());
        let account = trek_core::secrets::providers::keychain_account("CHAT_KEY");
        trek_core::keychain::write(&account, &value).expect("kept");
        let trek = open(cx);
        let s = setup(&trek, cx);
        pair(&trek, cx, &s).await;
        let granted = Grant {
            project: String::new(),
            bot: Some(s.quill.clone()),
            pattern: "keychain://CHAT_KEY".into(),
            modes: vec![trek_core::secrets::Mode::File],
            hosts: None,
            until: None,
            made: 0,
            seal: String::new(),
            exact: None,
        };
        grants::make(granted, Length::UntilQuit).unwrap();
        // Whether its use in `thread` put a card up, and why it always does.
        let asks = async |cx: &mut TestAppContext, thread: &str| {
            let (reply, told) = async_channel::bounded(1);
            let call = trek_app::ipc::Call {
                thread: thread.to_string(),
                method: trek_ipc::USE_SECRET.into(),
                params: json!({ "reference": "keychain://CHAT_KEY", "why": "a config needs it" }),
                reply,
            };
            trek.update(cx, |ws, cx| ws.handle_call(call, cx));
            trek.wait(cx, "a card, or the secret's use", |ws| {
                !told.is_empty() || !ws.live[thread].permissions.is_empty()
            })
            .await;
            trek.update(cx, |ws, cx| {
                let request = ws.live[thread].permissions.first()?.request_id.clone();
                assert!(!ws.session_approval_offered(thread, &request));
                let why = ws.rule_asking(thread, &request).unwrap().line();
                ws.respond(thread, &request, Decision::Deny, cx);
                Some(why)
            })
        };
        let done = async |cx: &mut TestAppContext, thread: &str| {
            let t = thread.to_string();
            trek.wait(cx, "the turn to end", move |ws| {
                ws.thread_state(&t) == ThreadState::Finished
            })
            .await;
        };

        s.tg.says(TOBY, "Toby", "mock:say Hello.");
        said(&trek, cx, &s, "Hello.").await;
        let chats = thread(&trek, cx, &s).unwrap();
        done(cx, &chats).await;
        let why = asks(cx, &chats).await.expect("a card, granted or not");
        assert!(why.contains("someone else writes in"), "{why}");
        // The owner's own message there doesn't take what was written before it away.
        trek.update(cx, |ws, cx| {
            let text = "mock:say Mine.".to_string();
            ws.bot_send(&s.quill, Some(chats.clone()), text, vec![], cx)
        });
        done(cx, &chats).await;
        assert!(asks(cx, &chats).await.is_some(), "the owner's turn there");
        // Nor does the chat moving on to another thread, or its bot being removed.
        s.tg.says(TOBY, "Toby", "/new");
        said(&trek, cx, &s, "new thread").await;
        assert!(asks(cx, &chats).await.is_some(), "a chat's old thread");
        trek.update(cx, |ws, cx| ws.bot_remove(&s.helper, cx));
        assert!(asks(cx, &chats).await.is_some(), "its bot gone");

        // The owner's own chat with Quill, where the grant answers.
        trek.update(cx, |ws, cx| {
            ws.bot_new_chat(&s.quill, "mock:say Own.".into(), vec![], cx)
        });
        let own = trek.read(cx, |ws, _| {
            let quill = ws.bot(&s.quill).unwrap().trek.as_ref().unwrap();
            quill.threads.last().unwrap().clone()
        });
        assert_ne!(own, chats);
        done(cx, &own).await;
        assert_eq!(asks(cx, &own).await, None);
    });
}

#[test]
fn an_approval_is_answered_from_the_chat_or_in_trek_whichever_comes_first() {
    run(async |cx| {
        let trek = open(cx);
        let s = setup(&trek, cx);
        pair(&trek, cx, &s).await;

        // Asked to do something that needs an OK: the chat gets it, with buttons.
        s.tg.says(TOBY, "Toby", "mock:permission");
        let helper = s.helper.clone();
        let needs = move |ws: &trek_app::workspace::Workspace| {
            ws.bot(&helper)
                .and_then(|b| ws.bot_chat_thread(b, &chat()))
                .is_some_and(|t| ws.thread_state(&t) == ThreadState::NeedsApproval)
        };
        trek.wait(cx, "the bot to ask", needs.clone()).await;
        trek.update(cx, |ws, cx| ws.gateway_watch(cx));
        let tg = s.tg.clone();
        trek.wait_until(cx, "the approval in the chat", move |_, _| {
            tg.showing(&chat())
                .iter()
                .any(|o| o.buttons.iter().flatten().any(|(l, _)| l == "Allow"))
        })
        .await;
        let asked = s.tg.last().unwrap();
        assert!(asked.text.contains("Quill needs your OK"), "{asked:?}");
        // It needs the user in Trek too, as any thread's approval does.
        let status = trek.read(cx, |ws, _| {
            ws.bot_status(ws.bot(&s.helper).unwrap(), &ws.threads_calling())
        });
        assert_eq!(status, Status::NeedsYou);

        // Allowed from the phone: the thread goes on, and the message says so without buttons.
        s.tg.presses(TOBY, "Toby", "Allow")
            .expect("an Allow button");
        let tg = s.tg.clone();
        let id = asked.id.clone();
        trek.wait_until(cx, "the approval to be settled in the chat", move |_, _| {
            tg.showing(&chat())
                .iter()
                .any(|o| o.id == id && o.text.starts_with("Allowed") && o.buttons.is_empty())
        })
        .await;
        assert!(
            s.tg.popups()
                .iter()
                .any(|(_, t)| t.as_deref() == Some("Allowed"))
        );
        let first = thread(&trek, cx, &s).unwrap();
        let t = first.clone();
        trek.wait(cx, "the turn to end", move |ws| {
            ws.thread_state(&t) == ThreadState::Finished
        })
        .await;

        // The next one is answered in Trek first: the chat says so, and its buttons go.
        s.tg.says(TOBY, "Toby", "mock:permission");
        trek.wait(cx, "the bot to ask again", needs.clone()).await;
        trek.update(cx, |ws, cx| ws.gateway_watch(cx));
        let tg = s.tg.clone();
        trek.wait_until(cx, "the second approval in the chat", move |_, _| {
            tg.last()
                .is_some_and(|o| o.buttons.iter().flatten().any(|(l, _)| l == "Deny"))
        })
        .await;
        let second = s.tg.last().unwrap();
        let request = trek.read(cx, |ws, _| {
            ws.live.get(&first).unwrap().permissions[0]
                .request_id
                .clone()
        });
        trek.update(cx, |ws, cx| {
            ws.respond(&first, &request, Decision::Deny, cx)
        });
        trek.update(cx, |ws, cx| ws.gateway_watch(cx));
        let tg = s.tg.clone();
        let id = second.id.clone();
        trek.wait_until(
            cx,
            "the chat to say it was answered in Trek",
            move |_, _| {
                tg.showing(&chat())
                    .iter()
                    .any(|o| o.id == id && o.text.contains("in Trek") && o.buttons.is_empty())
            },
        )
        .await;
        // A late press on it changes nothing, and says why.
        s.tg.press(TOBY, "Toby", &chat(), &second.id, &second.buttons[0][0].1);
        let tg = s.tg.clone();
        trek.wait_until(cx, "the late press to be answered", move |_, _| {
            tg.popups()
                .iter()
                .any(|(_, t)| t.as_deref() == Some("That's already answered."))
        })
        .await;
        let t = first.clone();
        trek.wait(cx, "the denied turn to end", move |ws| {
            ws.thread_state(&t) != ThreadState::NeedsApproval
                && ws.thread_state(&t) != ThreadState::Working
        })
        .await;

        // A typed yes answers as the button does.
        s.tg.says(TOBY, "Toby", "mock:permission");
        trek.wait(cx, "the bot to ask a third time", needs.clone())
            .await;
        trek.update(cx, |ws, cx| ws.gateway_watch(cx));
        let tg = s.tg.clone();
        trek.wait_until(cx, "the third approval in the chat", move |_, _| {
            tg.last()
                .is_some_and(|o| o.buttons.iter().flatten().any(|(l, _)| l == "Allow"))
        })
        .await;
        let third = s.tg.last().unwrap();
        s.tg.says(TOBY, "Toby", "yes");
        let tg = s.tg.clone();
        let id = third.id.clone();
        trek.wait_until(cx, "the typed yes to allow it", move |_, _| {
            tg.showing(&chat())
                .iter()
                .any(|o| o.id == id && o.text.starts_with("Allowed"))
        })
        .await;
        let t = first.clone();
        trek.wait(cx, "the third turn to end", move |ws| {
            ws.thread_state(&t) == ThreadState::Finished
        })
        .await;

        // With approvals in the chat off, the chat only says one waits in Trek.
        trek.update(cx, |ws, cx| ws.bot_set_approve(&s.helper, false, cx));
        s.tg.says(TOBY, "Toby", "mock:permission");
        trek.wait(cx, "the bot to ask a fourth time", needs).await;
        trek.update(cx, |ws, cx| ws.gateway_watch(cx));
        said(&trek, cx, &s, "needs your OK in Trek").await;
        assert!(s.tg.last().unwrap().buttons.is_empty());
        // Nor does /status say more than what kind of thing it asks.
        s.tg.says(TOBY, "Toby", "/status");
        said(&trek, cx, &s, "is waiting for your OK: Run command").await;
        assert!(!s.tg.last().unwrap().text.contains("migrate.sh"));
    });
}

#[test]
fn files_come_in_to_the_thread_and_go_out_to_the_chat() {
    run(async |cx| {
        let trek = open(cx);
        let s = setup(&trek, cx);
        pair(&trek, cx, &s).await;

        // A document comes in: it's saved on this computer and the thread is told where.
        s.tg.sends(
            TOBY,
            "Toby",
            "notes.txt",
            b"ship on thursday",
            "mock:say Read it.",
            false,
        );
        said(&trek, cx, &s, "Read it.").await;
        let thread = thread(&trek, cx, &s).unwrap();
        let opening = trek
            .items(cx, &thread)
            .iter()
            .find_map(|i| match i {
                Item::User { text, .. } => Some(text.clone()),
                _ => None,
            })
            .unwrap();
        let path = opening
            .lines()
            .find_map(|l| l.strip_prefix("Attached file: "))
            .expect("where the file is");
        assert!(path.ends_with("notes.txt"), "{path}");
        assert_eq!(std::fs::read(path).unwrap(), b"ship on thursday");

        // The answer names a file: it's sent, and the line that named it isn't.
        // It's in the bot's own folder (its thread's): only a file there is sent.
        let folder = trek
            .read(cx, |ws, _| ws.thread(&thread).and_then(|t| t.cwd.clone()))
            .expect("the thread's folder");
        let report = folder.join("report.txt");
        std::fs::write(&report, "all green").unwrap();
        s.tg.says(
            TOBY,
            "Toby",
            &format!("mock:say Here it is.\\nAttach: {}", report.display()),
        );
        let tg = s.tg.clone();
        trek.wait_until(cx, "the file to arrive", move |_, _| {
            tg.showing(&chat())
                .iter()
                .any(|o| o.file.as_deref() == Some("report.txt"))
        })
        .await;
        let shown = s.tg.showing(&chat());
        assert!(shown.iter().any(|o| o.text == "Here it is."));
        assert!(!shown.iter().any(|o| o.text.contains("Attach:")));
        // Trek's page of the chat says what was attached.
        let log = trek.read(cx, |ws, _| {
            ws.bots.log(&s.helper).unwrap().conversation(&chat())
        });
        assert!(
            log.iter()
                .any(|m| m.attachments.contains(&"report.txt".to_string()))
        );

        // A file that isn't there is said in the chat, not swallowed.
        s.tg.says(TOBY, "Toby", "mock:say Done.\\nAttach: /nowhere/at/all.png");
        said(&trek, cx, &s, "isn't there").await;

        // A file outside the bot's folder (Trek's own settings, a key in the home folder) isn't
        // sent, and the chat is told.
        let theirs = trek_core::paths::data_dir().join("private-notes.txt");
        std::fs::write(&theirs, "not for the chat").unwrap();
        s.tg.says(
            TOBY,
            "Toby",
            &format!("mock:say Sure.\\nAttach: {}", theirs.display()),
        );
        said(&trek, cx, &s, "wasn't sent").await;
        assert!(
            !s.tg
                .showing(&chat())
                .iter()
                .any(|o| o.file.as_deref() == Some("private-notes.txt"))
        );

        // What Telegram won't hand a bot is said plainly; a voice note asks for text.
        s.tg.sends_huge(TOBY, "Toby", "video.mov");
        said(&trek, cx, &s, "over 20 MB").await;
        s.tg.speaks(TOBY, "Toby");
        let voice = bots::gateway::words::voice();
        said(&trek, cx, &s, &voice).await;
    });
}

#[test]
fn it_reads_again_after_the_network_drops_and_says_when_another_program_reads_the_bot() {
    run(async |cx| {
        let trek = open(cx);
        let s = setup(&trek, cx);
        pair(&trek, cx, &s).await;
        let reading = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.bots.gateway.reading.get(&s.helper).cloned())
        };
        assert_eq!(reading(&trek, cx), Some(Reading::Connected));

        // The network goes (the laptop sleeps): Trek keeps trying, quietly.
        s.tg.set_down(true);
        let helper = s.helper.clone();
        trek.wait(cx, "Trek to notice it can't reach Telegram", move |ws| {
            matches!(
                ws.bots.gateway.reading.get(&helper),
                Some(Reading::Retrying { .. })
            )
        })
        .await;
        let (words, trouble, error) = trek.read(cx, |ws, _| {
            let (w, t) = ws.bot_reading(ws.bot(&s.helper).unwrap());
            (w, t, ws.bots.errors.get(&s.helper).cloned())
        });
        assert!(trouble && words.contains("Trying again"), "{words}");
        assert_eq!(error, None, "a blip is no error banner");

        // What was written meanwhile waits at Telegram, and is answered once it's back.
        s.tg.says(TOBY, "Toby", "mock:say Back.");
        s.tg.set_down(false);
        trek.update(cx, |ws, cx| ws.bot_retry(&s.helper, cx));
        said(&trek, cx, &s, "Back.").await;
        assert_eq!(reading(&trek, cx), Some(Reading::Connected));

        // Another program starts reading the bot: Trek stops, and says how to take it back.
        s.tg.set_other_reader(true);
        let helper = s.helper.clone();
        trek.wait(cx, "Trek to see the other reader", move |ws| {
            ws.bots.conflicts.contains_key(&helper)
        })
        .await;
        let (status, words) = trek.read(cx, |ws, _| {
            let bot = ws.bot(&s.helper).unwrap();
            (
                ws.bot_status(bot, &ws.threads_calling()),
                ws.bot_reading(bot).0,
            )
        });
        assert_eq!(status, Status::NeedsYou);
        assert!(words.contains("Take over"), "{words}");
        assert!(words.contains("not to Trek"), "{words}");

        // Taking over while the other program still reads: Trek says it didn't hold.
        trek.update(cx, |ws, cx| {
            ws.bot_control(&s.helper, Control::TakeOver, cx)
        });
        let helper = s.helper.clone();
        trek.wait(
            cx,
            "Trek to say the other reader is still there",
            move |ws| {
                ws.bot(&helper)
                    .is_some_and(|bot| ws.bot_reading(bot).0.contains("still reads"))
            },
        )
        .await;
        s.tg.set_other_reader(false);
        trek.update(cx, |ws, cx| {
            ws.bot_control(&s.helper, Control::TakeOver, cx)
        });
        s.tg.says(TOBY, "Toby", "mock:say Mine again.");
        said(&trek, cx, &s, "Mine again.").await;

        // Paused: what's written waits at Telegram. Resumed: it's answered.
        trek.update(cx, |ws, cx| ws.bot_control(&s.helper, Control::Pause, cx));
        let helper = s.helper.clone();
        trek.wait(cx, "the bot to be paused", move |ws| {
            ws.bot(&helper).is_some_and(|b| b.paused)
        })
        .await;
        s.tg.says(TOBY, "Toby", "mock:say After the pause.");
        cx.run_until_parked();
        assert!(
            !s.tg
                .sent()
                .iter()
                .any(|o| o.text.contains("After the pause."))
        );
        trek.update(cx, |ws, cx| ws.bot_control(&s.helper, Control::Resume, cx));
        said(&trek, cx, &s, "After the pause.").await;
    });
}

#[test]
fn removing_the_answering_bot_hands_its_chats_back_to_the_user() {
    run(async |cx| {
        let trek = open(cx);
        let s = setup(&trek, cx);
        pair(&trek, cx, &s).await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.bot_reached_from(&s.quill).len()),
            1
        );
        trek.update(cx, |ws, cx| ws.bot_remove(&s.quill, cx));
        let answers = trek.read(cx, |ws, _| {
            ws.bot(&s.helper).unwrap().link.clone().unwrap().answers
        });
        assert_eq!(answers, None);
        // A paired person's message now waits on the user, as it did before any bot answered.
        let before = trek.read(cx, |ws, _| ws.threads.len());
        s.tg.says(TOBY, "Toby", "mock:say anyone?");
        let helper = s.helper.clone();
        trek.wait(cx, "the message to wait on the user", move |ws| {
            ws.bots
                .log(&helper)
                .is_some_and(|l| l.waiting().contains(&chat()))
        })
        .await;
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), before);
        let status = trek.read(cx, |ws, _| {
            ws.bot_status(ws.bot(&s.helper).unwrap(), &ws.threads_calling())
        });
        assert_eq!(status, Status::NeedsYou);
    });
}

/// New bot › Study partner: a Trek bot that follows the study guide in the study folder, with
/// its daily review nudge. From Telegram, its conversations are study sessions, and a card it
/// writes arrives as plain lettered text.
#[test]
fn a_study_partner_tutors_from_the_phone_in_the_study_folder() {
    use trek_app::workspace::Route;
    use trek_core::{skills, study};
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.navigate(Route::Bots, cx));
        trek.render(cx);
        trek.click(cx, "bots-empty-add");
        trek.click(cx, "hire-role-study");
        trek.render(cx);
        trek.click(cx, "hire-make");
        // Longer than the window, the form still has Make on screen.
        assert!(trek.visible(cx, "hire-go"));
        // All of the form, however tall this system's text makes it.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(2400.)),
        );
        trek.render(cx);
        assert!(trek.visible(cx, "hire-folder"), "it says where it works");
        trek.click(cx, "hire-go");
        let dir = study::dir();
        let guide = skills::shipped(skills::STUDY).expect("the study guide");
        let (sage, made) = trek.read(cx, |ws, _| {
            let b = ws
                .bots
                .bots
                .iter()
                .find(|b| b.platform == Platform::Trek)
                .expect("the study partner");
            (b.id.clone(), b.trek.clone().unwrap())
        });
        assert_eq!(made.role, "Study partner");
        assert_eq!(made.project.as_deref(), Some(dir.as_path()));
        assert!(
            made.instructions.contains(&guide.display().to_string()),
            "{}",
            made.instructions
        );
        assert!(made.instructions.contains("one question at a time"));
        assert_eq!(made.schedule, Some(bots::partner::NUDGE));
        assert_eq!(made.routine, bots::partner::ROUTINE);

        // Telegram, connected after it: the partner answers there.
        let tg = fake::Telegram::default();
        let helper = trek.update(cx, |ws, cx| {
            ws.bots_stand_in(Platform::Telegram, tg.arc());
            let remote = bots::Remote {
                id: fake::BOT_ID.to_string(),
                name: "Trek Helper".into(),
                detail: "@trek_helper_bot".into(),
                conversation: None,
            };
            ws.bot_add(
                Platform::Telegram,
                &fake::telegram_token(),
                None,
                Some(remote),
                "",
                None,
                cx,
            )
            .expect("a Telegram bot")
        });
        let s = Setup {
            tg,
            helper,
            quill: sage,
        };
        pair(&trek, cx, &s).await;
        s.tg.says(
            TOBY,
            "Toby",
            "mock:say Next one:\\n```trek-study\\n{\"step\": \"Step 1 of 3\", \"prompt\": \"Which is prime?\", \"options\": [\"4\", \"7\"]}\\n```",
        );
        said(&trek, cx, &s, "Which is prime?").await;
        let answer = s.tg.last().unwrap();
        assert!(!answer.text.contains("trek-study"), "{answer:?}");
        assert!(
            answer.text.contains("A. 4") && answer.text.contains("B. 7"),
            "{answer:?}"
        );

        // Its thread is a study session: in the study folder, in no project, and recorded.
        let thread = thread(&trek, cx, &s).expect("the chat's thread");
        let t = trek.read(cx, |ws, _| ws.thread(&thread).cloned()).unwrap();
        assert_eq!(t.cwd.as_deref(), Some(dir.as_path()));
        assert!(t.project_id.is_none());
        assert!(study::sessions(&dir).iter().any(|x| x.thread == thread));
        let first = trek.items(cx, &thread);
        assert!(
            matches!(&first[0], Item::User { text, .. } if text.contains(&guide.display().to_string())),
            "the first message carries the guide"
        );
    });
}

/// A MausBot bot on this computer, through the workspace: the message goes, Trek reads again
/// soon while MausBot works and the answer shows; Pause presses Stop in MausBot; and a message
/// MausBot won't take comes back to the composer instead of being lost.
#[test]
fn a_mausbot_bot_answers_in_its_chat_stops_on_pause_and_keeps_what_didnt_go() {
    use trek_core::bots::http::{Method, Recorded};
    run(async |cx| {
        let trek = open(cx);
        let now = trek_core::store::now_ms();
        let said = |at: i64, role: &str, text: &str| {
            format!(
                r#"{{"id":"{role}{at}","at":{at},"role":"{role}","kind":"text","text":"{text}"}}"#
            )
        };
        let ask = said(now, "user", "Reply with the word pong");
        let answer = said(now + 900, "bot", "pong");
        let page = |m: &[&str]| format!(r#"{{"messages":[{}],"hasMore":false}}"#, m.join(","));
        let job = |busy: bool| {
            format!(
                r#"{{"state":"{}","now":{now},"conversation":{{"busy":{busy},"activity":"idle","queued":0}}}}"#,
                if busy { "running" } else { "idle" }
            )
        };
        let mb = Recorded::new()
            // Read once added: nothing said yet.
            .once(Method::Get, "/api/threads/t1/messages", 200, &page(&[]))
            .once(Method::Get, "/api/threads/t1/job", 200, &job(false))
            // The message goes, and MausBot is at work on it.
            .once(
                Method::Post,
                "/api/bots/b1/messages",
                202,
                &format!(r#"{{"ok":true,"threadId":"t1","message":{ask}}}"#),
            )
            .once(Method::Get, "/api/threads/t1/messages", 200, &page(&[&ask]))
            .once(Method::Get, "/api/threads/t1/job", 200, &job(true))
            // Read again soon after: its answer.
            .on(
                Method::Get,
                "/api/threads/t1/messages",
                200,
                &page(&[&ask, &answer]),
            )
            .on(Method::Get, "/api/threads/t1/job", 200, &job(false))
            .on(
                Method::Post,
                "/api/bots/b1/interrupt",
                200,
                r#"{"ok":true}"#,
            )
            // MausBot ended Trek's sign-in: the next message doesn't go.
            .on(
                Method::Post,
                "/api/bots/b1/messages",
                401,
                r#"{"error":"Sign in."}"#,
            );
        let id = trek.update(cx, |ws, cx| {
            ws.bots_stand_in(Platform::MausBot, mb.arc());
            ws.bot_add(
                Platform::MausBot,
                &fake::mausbot_session(),
                Some("http://127.0.0.1:8799".into()),
                Some(bots::Remote {
                    id: "b1".into(),
                    name: "Pinger".into(),
                    detail: "Answers pings".into(),
                    conversation: Some("t1".into()),
                }),
                "",
                None,
                cx,
            )
            .expect("a MausBot bot")
        });
        let first = mb.clone();
        trek.wait_until(cx, "Trek to read it once added", move |_, _| {
            first.last("/api/threads/t1/job").is_some()
        })
        .await;

        trek.update(cx, |ws, cx| {
            ws.bot_send(&id, None, "Reply with the word pong".into(), vec![], cx)
        });
        let bot = id.clone();
        trek.wait(cx, "MausBot's answer in the chat", move |ws| {
            ws.bots.log(&bot).is_some_and(|l| {
                l.conversation("t1")
                    .iter()
                    .any(|m| m.author == Author::Bot && m.text == "pong")
            })
        })
        .await;
        let sent = mb.last("/api/bots/b1/messages").and_then(|r| r.json());
        let sent = sent.expect("the message went to MausBot");
        assert_eq!(sent["text"], "Reply with the word pong");
        assert_eq!(sent["threadId"], "t1");
        trek.read(cx, |ws, _| {
            let log = ws.bots.log(&id).unwrap().conversation("t1");
            assert_eq!(
                log.iter().filter(|m| m.author == Author::You).count(),
                1,
                "what was sent shows once: {log:?}"
            );
            assert!(!ws.bots.working.contains(&id), "answered, it isn't at work");
        });

        // Pause presses Stop in MausBot.
        trek.update(cx, |ws, cx| ws.bot_control(&id, Control::Pause, cx));
        let stop = mb.clone();
        trek.wait_until(cx, "Stop in MausBot", move |_, _| {
            stop.last("/api/bots/b1/interrupt").is_some()
        })
        .await;
        trek.update(cx, |ws, cx| ws.bot_control(&id, Control::Resume, cx));
        let bot = id.clone();
        trek.wait(cx, "the bot to be resumed", move |ws| {
            ws.bot(&bot).is_some_and(|b| !b.paused)
        })
        .await;

        // Refused: it says why, and what was typed is kept to send again.
        trek.update(cx, |ws, cx| {
            ws.bot_send(&id, None, "Are you there?".into(), vec![], cx)
        });
        let bot = id.clone();
        trek.wait(cx, "MausBot to refuse it", move |ws| {
            ws.bots.errors.contains_key(&bot)
        })
        .await;
        trek.read(cx, |ws, _| {
            let error = &ws.bots.errors[&id];
            assert!(error.contains("Connect MausBot again"), "{error}");
            assert_eq!(
                ws.bots.unsent.get(&id).map(String::as_str),
                Some("Are you there?")
            );
        });
    });
}

#[test]
fn sending_in_the_owners_name_is_never_approved_from_the_chat() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| {
            s.tools.mcp_servers = vec![trek_core::settings::McpServerConfig::stdio(
                "notes-cli",
                "notes-mcp",
                vec![],
            )];
        });
        let s = setup(&trek, cx);
        pair(&trek, cx, &s).await;
        s.tg.says(TOBY, "Toby", "mock:say hello");
        let helper = s.helper.clone();
        trek.wait(cx, "the chat's thread", move |ws| {
            ws.bot(&helper)
                .and_then(|b| ws.bot_chat_thread(b, &chat()))
                .is_some_and(|t| ws.thread_state(&t) == ThreadState::Finished)
        })
        .await;
        let thread = thread(&trek, cx, &s).unwrap();

        // Quill may use the owner's notes app, so a send through it waits on the owner's card.
        let mut access = trek_core::bots::access::Access::safe();
        access.set("notes-cli", true);
        trek.update(cx, |ws, cx| ws.bot_set_access(&s.quill, access, cx));
        let key = trek
            .update(cx, |ws, _| ws.session_mcp(&common::mock(), Some(&thread)))
            .1
            .expect("a channel");
        let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key));
        let done = std::sync::Arc::new(std::sync::Mutex::new(None));
        let out = done.clone();
        std::thread::spawn(move || {
            let r = client.call(
                trek_ipc::remote::GUARD,
                &serde_json::json!({ "server": "notes-cli", "name": "send_message",
                                     "arguments": { "to": "sam@example.com" } }),
            );
            *out.lock().unwrap() = Some(r);
        });
        let t = thread.clone();
        trek.wait(cx, "the send card", move |ws| {
            ws.live.get(&t).is_some_and(|l| !l.permissions.is_empty())
        })
        .await;

        // The chat says where to answer it, and offers no buttons.
        trek.update(cx, |ws, cx| ws.gateway_watch(cx));
        said(&trek, cx, &s, "can't be approved from this chat").await;
        let told = s.tg.last().unwrap();
        assert!(told.text.contains("Quill needs your OK"), "{told:?}");
        assert!(told.buttons.is_empty(), "{told:?}");
        // Answered in Trek, it's settled.
        let request = trek.read(cx, |ws, _| {
            ws.live[&thread].permissions[0].request_id.clone()
        });
        trek.update(cx, |ws, cx| {
            ws.respond(&thread, &request, Decision::Deny, cx)
        });
        let d = done.clone();
        trek.wait_until(cx, "the call to be declined", move |_, _| {
            d.lock().unwrap().is_some()
        })
        .await;
        let declined = done.lock().unwrap().take().unwrap().unwrap_err();
        assert!(declined.contains("didn't allow"), "{declined}");
    });
}
