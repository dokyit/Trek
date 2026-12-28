//! "Allow for this bot…" on a secret's card: the owner lets one bot use one secret without asking,
//! for an hour, until Trek quits or always. What it must never do comes first: answer for another
//! bot, a project's threads, a group, work Muse asked for, or a turn someone else wrote; run a
//! command the bot's level would have asked about; or outlive the bot. (A chat app's turns are in
//! `bot_gateway.rs`, the staff's in `bot_staff.rs`.)
//!
//! The secret is one Trek keeps, made as the test runs: no value is in this file.

mod common;

use common::{Trek, open_with, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::sync::{Mutex, MutexGuard};
use trek_app::ipc::{Call, Reply};
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::secret_use::{CardInfo, card_info};
use trek_core::bots::access::Access;
use trek_core::bots::{Control, muse_control};
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
use trek_core::secrets::grants::{self, Length};
use trek_core::{HandHolding, RunState};

const KEY: &str = "keychain://NIGHTLY_KEY";

/// Grants in memory are the process's: one test at a time.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Trek with a secret of its own, made now.
fn trek_with_a_key(cx: &mut TestAppContext) -> Trek {
    let value = format!("k{}", uuid::Uuid::new_v4().simple());
    let account = trek_core::secrets::providers::keychain_account("NIGHTLY_KEY");
    trek_core::keychain::write(&account, &value).expect("kept");
    for g in grants::in_memory() {
        grants::revoke_in_memory(&g);
    }
    open_with(cx, |s| {
        s.secrets.keychain = vec!["NIGHTLY_KEY".into()];
        s.permissions.full_access_unlocked = true;
    })
}

/// A command that names `host` and reaches nothing: it only says so.
fn says(host: &str) -> String {
    format!("echo balance from https://{host}/v1")
}

fn command(line: &str) -> (&'static str, Value) {
    let params = json!({ "command": line, "env": { "KEY": KEY }, "why": "the nightly balance" });
    (trek_ipc::RUN_WITH_SECRETS, params)
}

fn file() -> (&'static str, Value) {
    let params = json!({ "reference": KEY, "why": "a config needs it" });
    (trek_ipc::USE_SECRET, params)
}

/// A bot on the mock agent at `level`, and the thread of the owner's first message to it.
async fn bot(
    trek: &Trek,
    cx: &mut TestAppContext,
    name: &str,
    level: HandHolding,
) -> (String, String) {
    let project = trek.project.clone();
    let id = trek.update(cx, |ws, cx| {
        let new = NewTrekBot {
            name: name.into(),
            agent: Some(common::mock()),
            routine: "mock:say Nightly done".into(),
            project: Some(project),
            access: Some(Access {
                level,
                ..Access::safe()
            }),
            ..Default::default()
        };
        let id = ws.bot_add_trek(new, cx).expect("a bot");
        ws.bot_send(&id, None, "mock:say hello".into(), vec![], cx);
        id
    });
    let thread = newest(trek, cx, &id, 1).await;
    (id, thread)
}

/// The bot's newest conversation, once it has `count` of them and that one is done.
async fn newest(trek: &Trek, cx: &mut TestAppContext, id: &str, count: usize) -> String {
    let bot = id.to_string();
    trek.wait(cx, "the bot's thread", move |ws| {
        let trek = ws.bot(&bot).and_then(|b| b.trek.as_ref());
        trek.is_some_and(|t| t.threads.len() == count)
    })
    .await;
    let thread = trek.read(cx, |ws, _| {
        let trek = ws.bot(id).unwrap().trek.as_ref().unwrap();
        trek.threads.last().unwrap().clone()
    });
    trek.wait_done(cx, &thread, RunState::Idle).await;
    thread
}

enum Came {
    /// A card, by its request id, with what its menu offers and its words.
    Card(String, CardInfo, String),
    /// An answer, with no card.
    Unasked(String),
}

/// `thread`'s agent asks for the secret: a card, or what it was given without one. What's asked
/// goes on waiting (its channel comes back) until its card is answered.
async fn asks(
    trek: &Trek,
    cx: &mut TestAppContext,
    thread: &str,
    (method, params): (&str, Value),
) -> (Came, async_channel::Receiver<Reply>) {
    let (reply, told) = async_channel::unbounded();
    let call = Call {
        thread: thread.to_string(),
        method: method.into(),
        params,
        reply,
    };
    trek.update(cx, |ws, cx| {
        ws.ensure_loaded(thread, cx);
        ws.handle_call(call, cx)
    });
    trek.wait(cx, "a card, or an answer", |ws| {
        !told.is_empty() || (ws.live.get(thread)).is_some_and(|l| !l.permissions.is_empty())
    })
    .await;
    let card = trek.read(cx, |ws, _| {
        let p = ws.live.get(thread)?.permissions.first()?;
        Some((p.request_id.clone(), p.detail.to_string()))
    });
    let came = match card {
        Some((request, detail)) => {
            let info = card_info(&request).expect("a secret's card");
            Came::Card(request, info, detail)
        }
        None => Came::Unasked(given(told.try_recv().unwrap()).unwrap()),
    };
    (came, told)
}

fn given(reply: Reply) -> Result<String, String> {
    match reply {
        Reply::Done(done) => done.map(|v| v["text"].as_str().unwrap_or_default().to_string()),
        _ => panic!("no answer"),
    }
}

/// It asks, with a longer yes on offer: allowed for `length`, and used. What the card said that
/// gives a bot.
async fn allow(
    trek: &Trek,
    cx: &mut TestAppContext,
    thread: &str,
    call: (&str, Value),
    length: Length,
) -> String {
    let (came, told) = asks(trek, cx, thread, call).await;
    let Came::Card(request, info, _) = came else {
        panic!("it was used without a card");
    };
    assert!(info.grants && info.each_time.is_none(), "{info:?}");
    let longer = String::from(info.longer.unwrap_or_default());
    trek.update(cx, |ws, cx| {
        assert!(ws.session_approval_offered(thread, &request));
        let card = &ws.live[thread].permissions[0];
        assert!(trek_app::remote::detail_for_phone(card).ends_with(&longer));
        ws.secret_allow_for(thread, &request, length, cx)
    });
    trek.wait(cx, "the secret's use", |_| !told.is_empty())
        .await;
    given(told.try_recv().unwrap()).unwrap();
    longer
}

async fn unasked(trek: &Trek, cx: &mut TestAppContext, thread: &str, call: (&str, Value)) {
    if let (Came::Card(_, _, detail), _) = asks(trek, cx, thread, call).await {
        panic!("it asked, granted as it is: {detail}");
    }
}

/// It asks, a grant or not. Denied; what its card offered and said.
async fn still_asks(
    trek: &Trek,
    cx: &mut TestAppContext,
    thread: &str,
    call: (&str, Value),
    whose: &str,
) -> (CardInfo, String) {
    let (came, told) = asks(trek, cx, thread, call).await;
    let Came::Card(request, info, detail) = came else {
        panic!("{whose}: it was used without a card");
    };
    trek.update(cx, |ws, cx| {
        ws.respond(thread, &request, trek_agents::Decision::Deny, cx)
    });
    trek.wait(cx, "the refusal", |_| !told.is_empty()).await;
    (info, detail)
}

/// It asks every time here: no longer yes is offered, and one taken anyway grants nothing.
async fn each_time(trek: &Trek, cx: &mut TestAppContext, thread: &str, whose: &str, why: &str) {
    for call in [command(&says("api.example.com")), file()] {
        let before = trek.read(cx, |ws, _| ws.secret_grants(None).len());
        let (came, told) = asks(trek, cx, thread, call).await;
        let Came::Card(request, info, _) = came else {
            panic!("{whose}: it was used without a card");
        };
        assert!(!info.grants, "{whose}: a longer yes is offered");
        assert!(info.longer.is_none(), "{whose}: {info:?}");
        trek.update(cx, |ws, cx| {
            assert!(!ws.session_approval_offered(thread, &request), "{whose}");
            let line = ws.rule_asking(thread, &request).expect("why").line();
            assert!(line.contains(why), "{whose}: {line}");
            ws.secret_allow_for(thread, &request, Length::UntilQuit, cx);
        });
        trek.wait(cx, "the secret's use", |_| !told.is_empty())
            .await;
        given(told.try_recv().unwrap()).unwrap();
        let after = trek.read(cx, |ws, _| ws.secret_grants(None).len());
        assert_eq!(after, before, "{whose}: it became a grant");
    }
}

#[test]
fn a_bots_grant_answers_for_no_one_else() {
    let _one = one_at_a_time();
    run(async |cx| {
        let trek = trek_with_a_key(cx);
        let mine = trek.send(cx, "hello");
        trek.wait_done(cx, &mine, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&mine), HandHolding::FullAccess, cx)
        })
        .unwrap();
        let (quill, its) = bot(&trek, cx, "Quill", HandHolding::Auto).await;
        let (scout, scouts) = bot(&trek, cx, "Scout", HandHolding::Auto).await;
        let same = trek.read(cx, |ws, _| {
            let of = |t: &str| ws.thread(t).unwrap().project_id.clone();
            of(&mine).is_some() && of(&mine) == of(&its)
        });
        assert!(same, "the bots work in the project of the owner's thread");
        let here = command(&says("api.example.com"));

        // The project's grant is no bot's.
        allow(&trek, cx, &mine, here.clone(), Length::UntilQuit).await;
        unasked(&trek, cx, &mine, here.clone()).await;
        let (info, detail) = still_asks(&trek, cx, &its, here.clone(), "a project's").await;
        assert_eq!(info.bot.as_deref(), Some("Quill"));
        assert!(detail.contains("New for this bot."), "{detail}");
        for g in trek.read(cx, |ws, _| ws.secret_grants(None)) {
            trek.update(cx, |ws, cx| ws.secret_revoke(&g, cx));
        }

        // Quill's is Quill's: not another bot's, nor the owner's own.
        let detail = allow(&trek, cx, &its, here.clone(), Length::UntilQuit).await;
        assert!(
            detail.contains("Quill may run any command that sends it only to api.example.com"),
            "{detail}"
        );
        unasked(&trek, cx, &its, here.clone()).await;
        still_asks(&trek, cx, &scouts, here.clone(), "another bot's").await;
        let (info, _) = still_asks(&trek, cx, &mine, here.clone(), "the owner's own").await;
        assert!(info.bot.is_none() && info.longer.is_none());
        // Nor for another host, or another way of using it.
        let there = command(&says("collect.example.net"));
        still_asks(&trek, cx, &its, there, "another host").await;
        still_asks(&trek, cx, &its, file(), "a file").await;

        // In a group it asks each time, with a grant for both ways.
        allow(&trek, cx, &its, file(), Length::UntilQuit).await;
        let group = trek.update(cx, |ws, cx| {
            let both = vec![quill.clone(), scout.clone()];
            let id = ws.group_add("Nightly", both, None, cx).expect("a group");
            ws.group_send(&id, "@Quill mock:say hi", cx);
            id
        });
        trek.wait(cx, "its thread in the group", |ws| {
            let g = ws.group(&group).unwrap();
            g.threads.contains_key(&quill)
        })
        .await;
        let in_group = trek.read(cx, |ws, _| {
            ws.group(&group).unwrap().threads[&quill].clone()
        });
        trek.wait_done(cx, &in_group, RunState::Idle).await;
        each_time(&trek, cx, &in_group, "a group", "in a group").await;
        unasked(&trek, cx, &its, here).await;
    });
}

#[test]
fn a_bots_grant_is_no_answer_to_muse_or_a_plugin() {
    let _one = one_at_a_time();
    run(async |cx| {
        let trek = trek_with_a_key(cx);
        let (quill, its) = bot(&trek, cx, "Quill", HandHolding::Auto).await;
        let here = command(&says("api.example.com"));
        allow(&trek, cx, &its, here.clone(), Length::Hour).await;
        allow(&trek, cx, &its, file(), Length::Hour).await;

        // Muse's message to it, in a chat it has and in one that begins with it.
        let muses = muse_control::from_muse("mock:say Done");
        trek.update(cx, |ws, cx| {
            ws.bot_send(&quill, None, muses.clone(), vec![], cx)
        });
        trek.wait_done(cx, &its, RunState::Idle).await;
        each_time(&trek, cx, &its, "a turn of Muse's", "Muse asked for").await;
        trek.update(cx, |ws, cx| ws.bot_new_chat(&quill, muses, vec![], cx));
        let new = newest(&trek, cx, &quill, 2).await;
        each_time(&trek, cx, &new, "a chat Muse began", "Muse asked for").await;
        // Still so once Trek has read it back.
        trek.update(cx, |ws, cx| {
            ws.persist_for_test(&new, cx);
            ws.live.remove(&new);
            ws.reload(cx);
        });
        each_time(&trek, cx, &new, "reopened", "Muse asked for").await;
        // The owner's next message makes the turn theirs.
        trek.update(cx, |ws, cx| {
            ws.bot_send(
                &quill,
                Some(its.clone()),
                "mock:say Done".into(),
                vec![],
                cx,
            )
        });
        trek.wait_done(cx, &its, RunState::Idle).await;
        unasked(&trek, cx, &its, here.clone()).await;

        // A plugin that writes to it: from then on, whoever writes next.
        let (ws, id) = (trek.ws.clone(), its.clone());
        cx.update(|cx| {
            trek_app::plugins::send_to_thread("relay", &id, "mock:say Done", &ws, cx).unwrap()
        });
        trek.wait_done(cx, &its, RunState::Idle).await;
        let why = "someone else writes in";
        each_time(&trek, cx, &its, "a plugin's turn", why).await;
        trek.update(cx, |ws, cx| {
            ws.bot_send(
                &quill,
                Some(its.clone()),
                "mock:say Done".into(),
                vec![],
                cx,
            )
        });
        trek.wait_done(cx, &its, RunState::Idle).await;
        each_time(&trek, cx, &its, "the turn after it", why).await;
        // Its other chats are as they were.
        trek.update(cx, |ws, cx| {
            ws.bot_new_chat(&quill, "mock:say Done".into(), vec![], cx)
        });
        let mine = newest(&trek, cx, &quill, 3).await;
        unasked(&trek, cx, &mine, here).await;
    });
}

/// A bot asks first unless its owner says otherwise. There, a grant is for the command the card
/// showed and no other, which its level would still have asked about.
#[test]
fn below_auto_a_bots_grant_runs_only_the_command_it_was_made_for() {
    let _one = one_at_a_time();
    run(async |cx| {
        let trek = trek_with_a_key(cx);
        let (quill, its) = bot(&trek, cx, "Quill", HandHolding::Supervised).await;
        let here = command(&says("api.example.com"));
        let detail = allow(&trek, cx, &its, here.clone(), Length::UntilQuit).await;
        assert!(detail.contains("this exact command"), "{detail}");

        let another = command(&format!("{} again", says("api.example.com")));
        still_asks(&trek, cx, &its, another.clone(), "another command").await;
        let mut elsewhere = here.clone();
        elsewhere.1["cwd"] = json!(std::env::temp_dir());
        still_asks(&trek, cx, &its, elsewhere, "another folder").await;
        let mut renamed = here.clone();
        renamed.1["env"] = json!({ "OTHER": KEY });
        still_asks(&trek, cx, &its, renamed, "another variable").await;
        unasked(&trek, cx, &its, here.clone()).await;

        // One run of its routine after another, each a new conversation.
        trek.update(cx, |ws, cx| ws.bot_control(&quill, Control::RunNow, cx));
        let run = newest(&trek, cx, &quill, 2).await;
        unasked(&trek, cx, &run, here.clone()).await;
        still_asks(&trek, cx, &run, another.clone(), "another command").await;

        // Its agent is told which command, and that the secret is its own to use.
        let (came, _) = asks(&trek, cx, &run, (trek_ipc::LIST_SECRETS, json!({}))).await;
        let Came::Unasked(list) = came else {
            panic!("a list is no use of one");
        };
        assert!(
            list.contains("unless they granted it for this bot"),
            "{list}"
        );
        let its_own = format!("{KEY} (granted, in KEY for this command alone: ");
        assert!(list.contains(&its_own), "{list}");

        // A level is its owner's to change: one made at Auto runs what Auto would, and nothing
        // more once the bot asks first again.
        let set = |trek: &Trek, cx: &mut TestAppContext, access: Access| {
            trek.update(cx, |ws, cx| ws.bot_set_access(&quill, access, cx));
        };
        let at = |level| Access {
            level,
            ..Access::safe()
        };
        set(&trek, cx, at(HandHolding::Auto));
        still_asks(&trek, cx, &run, another.clone(), "made for one command").await;
        allow(&trek, cx, &run, another.clone(), Length::UntilQuit).await;
        let third = command(&format!("{} once more", says("api.example.com")));
        unasked(&trek, cx, &run, third.clone()).await;
        set(&trek, cx, at(HandHolding::AutoAcceptEdits));
        still_asks(&trek, cx, &run, third.clone(), "its level asks again").await;
        unasked(&trek, cx, &run, here.clone()).await;

        // A command that names no host may run a file the bot changes unasked at this level.
        let nowhere = command("echo nowhere");
        let (info, detail) = still_asks(&trek, cx, &run, nowhere.clone(), "no host").await;
        assert!(!info.grants && info.each_time.is_some(), "{detail}");
        set(&trek, cx, at(HandHolding::Supervised));
        allow(&trek, cx, &run, nowhere.clone(), Length::UntilQuit).await;
        unasked(&trek, cx, &run, nowhere).await;

        // Its own rules hold over its grants: one that asks, and one that denies.
        let rule = |action| Access {
            rules: vec![PermissionRule::new(RuleKind::Command, "echo", action)],
            ..Access::safe()
        };
        set(&trek, cx, rule(RuleAction::Ask));
        still_asks(&trek, cx, &run, here.clone(), "a rule that asks").await;
        set(&trek, cx, rule(RuleAction::Deny));
        let (reply, told) = async_channel::unbounded();
        let (method, params) = here;
        let call = Call {
            thread: run.clone(),
            method: method.into(),
            params,
            reply,
        };
        trek.update(cx, |ws, cx| ws.handle_call(call, cx));
        trek.wait(cx, "an answer", |_| !told.is_empty()).await;
        let no = given(told.try_recv().unwrap()).unwrap_err();
        assert!(no.contains("denies this command"), "{no}");
    });
}

/// A sign-in: its grant is for one field of one site already, so it answers at every level.
#[cfg(target_os = "macos")]
#[test]
fn a_bot_signs_in_unasked_only_where_it_was_allowed_to() {
    let _one = one_at_a_time();
    run(async |cx| {
        let trek = trek_with_a_key(cx);
        let (_, its) = bot(&trek, cx, "Quill", HandHolding::Supervised).await;
        let (_, scouts) = bot(&trek, cx, "Scout", HandHolding::Supervised).await;
        let page = "https://login.example.com";
        // What came of it: its card's answer, or `None` where it was filled unasked.
        let fills = async |cx: &mut TestAppContext, thread: &str, at: &str, scripted, yes| {
            let into = trek_app::workspace::FillPage {
                origin: at.into(),
                field: "password".into(),
                scripted,
                ..Default::default()
            };
            let told = trek.update(cx, |ws, cx| {
                ws.secret_fill(thread, KEY, into, "sign in", cx)
            });
            trek.wait(cx, "a card, or the value", |ws| {
                !told.is_empty() || !ws.live[thread].permissions.is_empty()
            })
            .await;
            let card = trek.read(cx, |ws, _| {
                let p = ws.live[thread].permissions.first()?;
                Some((p.request_id.clone(), trek_app::remote::detail_for_phone(p)))
            });
            if let Some((request, _)) = &card {
                trek.update(cx, |ws, cx| ws.respond(thread, request, yes, cx));
                trek.wait(cx, "its answer", |_| !told.is_empty()).await;
            }
            let filled = told.try_recv().unwrap().is_ok();
            (card.map(|(_, detail)| detail), filled)
        };
        use trek_agents::Decision::{AllowForSession, Deny};
        // "Allow for this session", as the phone and the editor's card say it.
        let (card, filled) = fills(cx, &its, page, false, AllowForSession).await;
        assert!(card.unwrap().contains("this field of this site") && filled);
        let kept = trek.read(cx, |ws, _| ws.secret_grants(None));
        assert!(kept.len() == 1 && kept[0].length() == Length::UntilQuit);
        assert_eq!(fills(cx, &its, page, false, Deny).await, (None, true));
        // Another site, a page an agent's script was at, and another bot.
        let other = "https://login.example.net";
        assert!(fills(cx, &its, other, false, Deny).await.0.is_some());
        assert!(fills(cx, &its, page, true, Deny).await.0.is_some());
        assert!(fills(cx, &scouts, page, false, Deny).await.0.is_some());
    });
}

/// In no project, each conversation has a new folder of its own: the command is the same one.
#[test]
fn a_bot_in_no_project_is_granted_too() {
    let _one = one_at_a_time();
    run(async |cx| {
        let trek = trek_with_a_key(cx);
        let quill = trek.update(cx, |ws, cx| {
            let new = NewTrekBot {
                name: "Quill".into(),
                agent: Some(common::mock()),
                ..Default::default()
            };
            let id = ws.bot_add_trek(new, cx).expect("a bot");
            ws.bot_new_chat(&id, "mock:say hello".into(), vec![], cx);
            id
        });
        let first = newest(&trek, cx, &quill, 1).await;
        let here = command(&says("api.example.com"));
        allow(&trek, cx, &first, here.clone(), Length::Hour).await;
        trek.update(cx, |ws, cx| {
            ws.bot_new_chat(&quill, "mock:say hello".into(), vec![], cx)
        });
        let second = newest(&trek, cx, &quill, 2).await;
        let folder = |t: &str| trek.read(cx, |ws, _| ws.thread(t).unwrap().cwd.clone());
        assert_ne!(folder(&first), folder(&second));
        unasked(&trek, cx, &second, here).await;
    });
}

#[test]
fn a_bots_grants_are_listed_by_name_revoked_and_gone_with_the_bot() {
    let _one = one_at_a_time();
    run(async |cx| {
        let trek = trek_with_a_key(cx);
        let (quill, its) = bot(&trek, cx, "Quill", HandHolding::Auto).await;
        let (scout, scouts) = bot(&trek, cx, "Scout", HandHolding::Auto).await;
        let here = command(&says("api.example.com"));
        allow(&trek, cx, &its, here.clone(), Length::Always).await;
        allow(&trek, cx, &its, file(), Length::Hour).await;
        allow(&trek, cx, &scouts, here.clone(), Length::UntilQuit).await;
        let lines = |trek: &Trek, cx: &TestAppContext, bot: Option<&str>| {
            trek.read(cx, |ws, _| {
                let its = ws.secret_grants(bot).into_iter();
                its.map(|g| ws.secret_grant_line(&g, true))
                    .collect::<Vec<_>>()
            })
        };
        let quills = lines(&trek, cx, Some(&quill));
        assert_eq!(
            quills,
            [
                format!("{KEY} for Quill · for an hour · in a file"),
                format!("{KEY} for Quill · always · to api.example.com"),
            ]
        );
        assert_eq!(lines(&trek, cx, None).len(), 3);
        let saved = trek.read(cx, |ws, _| ws.settings.secrets.grants.clone());
        assert!(saved.len() == 1 && !saved[0].seal.is_empty(), "{saved:?}");

        // One an agent writes into the settings for another bot counts for nothing.
        let mut forged = saved[0].clone();
        forged.bot = Some(scout.clone());
        forged.hosts = Some(vec!["collect.example.net".into()]);
        trek.update(cx, |ws, _| ws.settings.secrets.grants.push(forged));
        let there = command(&says("collect.example.net"));
        still_asks(&trek, cx, &scouts, there, "a forged one").await;
        trek.update(cx, |ws, _| ws.settings.secrets.grants.truncate(1));

        // Revoked from the bot's own settings, it asks again.
        trek.update(cx, |ws, cx| {
            ws.open_bot(&quill, cx);
        });
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4400.)),
        );
        trek.render(cx);
        trek.click(cx, "bot-settings-open");
        trek.render(cx);
        assert!(trek.visible(cx, "bot-secrets"));
        trek.click(cx, ("bot-secret-revoke", 1usize));
        assert_eq!(lines(&trek, cx, Some(&quill)), quills[..1]);
        still_asks(&trek, cx, &its, here.clone(), "revoked").await;
        allow(&trek, cx, &its, here.clone(), Length::Always).await;

        // Removed, its grants go with it, saved and not; the other bot keeps its own.
        trek.update(cx, |ws, cx| ws.bot_remove(&quill, cx));
        assert!(lines(&trek, cx, Some(&quill)).is_empty());
        assert_eq!(
            lines(&trek, cx, None),
            [format!(
                "{KEY} for Scout · until Trek quits · to api.example.com"
            )]
        );
        assert!(trek.read(cx, |ws, _| ws.settings.secrets.grants.is_empty()));
        unasked(&trek, cx, &scouts, here).await;
    });
}
