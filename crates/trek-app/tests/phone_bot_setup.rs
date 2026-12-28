//! A bot set up from a phone, asked for as a phone asks (`remote/bot_setup.rs`): the kinds New bot
//! offers with what each needs, one made with what was picked and nothing more, and one of Trek's
//! own changed, all of the change or none of it.

mod common;

use common::{Trek, make_repo, mock, open, open_with, run};
use gpui_kit::TestAppContext;
use std::sync::Arc;
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::desk::stand_in_mail;
use trek_core::bots::access::Access;
use trek_core::bots::events::On;
use trek_core::bots::{Avatar, Schedule, TrekBot, upkeep};
use trek_core::settings::McpServerConfig;
use trek_core::{HandHolding, desk};
use trek_remote as tr;

fn ask<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

fn kinds(trek: &Trek, cx: &mut TestAppContext) -> Vec<tr::BotKind> {
    let kinds = ask(trek, cx, |reply| tr::HostRequest::BotKinds { reply });
    kinds.unwrap().kinds
}

fn hire(
    trek: &Trek,
    cx: &mut TestAppContext,
    req: tr::BotHireRequest,
) -> tr::HostResult<tr::BotsList> {
    ask(trek, cx, |reply| tr::HostRequest::BotHire { req, reply })
}

fn edit(
    trek: &Trek,
    cx: &mut TestAppContext,
    req: tr::BotEditRequest,
) -> tr::HostResult<tr::BotPage> {
    ask(trek, cx, |reply| tr::HostRequest::BotEdit { req, reply })
}

fn remember(id: &str, memory: tr::BotMemoryEdit) -> tr::BotEditRequest {
    tr::BotEditRequest {
        bot_id: id.into(),
        memory: Some(memory),
        ..Default::default()
    }
}

/// The bot called `name`: its id and its record.
fn bot(trek: &Trek, cx: &TestAppContext, name: &str) -> (String, TrekBot) {
    trek.read(cx, |ws, _| {
        let b = (ws.bots.bots.iter().find(|b| b.name == name)).expect("made");
        (b.id.clone(), b.trek.clone().expect("one of Trek's own"))
    })
}

fn look(trek: &Trek, cx: &TestAppContext, id: &str) -> Avatar {
    trek.read(cx, |ws, _| {
        let b = (ws.bots.bots.iter().find(|b| b.id == id)).expect("a bot");
        b.avatar()
    })
}

fn count(trek: &Trek, cx: &TestAppContext) -> usize {
    trek.read(cx, |ws, _| ws.bots.bots.len())
}

#[test]
fn a_phone_is_offered_every_kind_new_bot_has_with_what_it_needs() {
    run(async |cx| {
        let trek = open(cx);
        let kinds = kinds(&trek, cx);
        assert_eq!(kinds.len(), trek_core::bots::ROLES.len());
        // Grouped as New bot groups them, Your own last with nothing over it.
        let mut groups: Vec<_> = kinds.iter().map(|k| k.when.as_deref()).collect();
        groups.dedup();
        assert_eq!(
            groups,
            [
                Some("On a schedule"),
                Some("When an email comes in"),
                Some("When you ask"),
                None
            ]
        );
        let kind = |key: &str| kinds.iter().find(|k| k.role.key == key).expect("offered");
        let flaky = kind("flaky");
        assert_eq!(flaky.needs, Some(tr::BotNeeds::Project));
        assert_eq!(flaky.runs, "Mondays at 09:00");
        assert_eq!(flaky.schedule, "mondays 09:00");
        // Every schedule is as a form's own picker writes it, however the kind puts it.
        assert_eq!(kind("weekly").schedule, "fridays 16:00");
        for k in kinds.iter().filter(|k| !k.schedule.is_empty()) {
            let read = Schedule::parse(&k.schedule).expect(&k.schedule);
            assert_eq!(read.text(), k.schedule);
        }
        assert_eq!(flaky.may.as_ref().unwrap().level, HandHolding::Auto.label());
        assert!(flaky.ends.is_some() && flaky.gives.is_empty());
        // A Study partner's form starts with its daily review, which `runs` promises.
        let partner = kind(trek_core::bots::partner::KEY);
        assert_eq!(partner.schedule, "daily 18:00");
        assert!(!partner.routine.is_empty() && partner.runs.contains("18:00"));
        // There's no inbox to give yet, and it says so.
        let inbox = kind("inbox");
        assert!(inbox.gives.is_empty() && inbox.missing.is_some());
        let career = kind("career");
        let on: Vec<_> = (career.gives.iter())
            .map(|g| (g.key.as_str(), g.on))
            .collect();
        assert_eq!(on, [(desk::CV, true), (desk::JOBS, true)]);
        assert_eq!(career.may.as_ref().unwrap().level, "Supervised");
        // A phone from before is still offered only what it can make.
        let old = ask(&trek, cx, |reply| tr::HostRequest::Bots { reply }).unwrap();
        for key in ["flaky", "inbox", "career"] {
            assert!(old.roles.iter().all(|r| r.key != key), "{key}");
        }
    });
}

#[test]
fn a_study_partner_has_its_review_unless_the_phone_cleared_it() {
    run(async |cx| {
        let trek = open(cx);
        let partner = |name: &str, routine: &str| tr::BotHireRequest {
            role_key: trek_core::bots::partner::KEY.into(),
            name: name.into(),
            routine: routine.into(),
            ..Default::default()
        };
        // An app from before says neither; one whose form started with both, when it was cleared.
        hire(&trek, cx, partner("Moss", "")).unwrap();
        let review = Some(trek_core::bots::partner::NUDGE);
        assert_eq!(bot(&trek, cx, "Moss").1.schedule, review);
        hire(&trek, cx, partner("Fern", "Ask me one card.")).unwrap();
        let fern = bot(&trek, cx, "Fern").1;
        assert_eq!(fern.schedule, None);
        assert_eq!(fern.routine, "Ask me one card.");
    });
}

#[test]
fn an_upkeep_job_needs_a_project_and_keeps_its_own_limits() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.read(cx, |ws, _| ws.workspace_projects()[0].id.clone());
        let job = |project: Option<&str>| tr::BotHireRequest {
            role_key: "flaky".into(),
            name: "Cedar".into(),
            instructions: upkeep::FLAKY_TESTS.into(),
            schedule: "tuesdays 07:00".into(),
            project_id: project.map(str::to_string),
            ..Default::default()
        };
        // Without one, with one that isn't there, and with one that's no repository yet.
        for project in [None, Some(""), Some("nowhere"), Some(id.as_str())] {
            hire(&trek, cx, job(project)).expect_err("nothing is made");
        }
        // It has no connections, so none can be slipped in with it.
        make_repo(&trek, cx);
        let mut more = job(Some(&id));
        more.gives = vec!["trek-phone".into()];
        hire(&trek, cx, more).expect_err("not offered");
        assert_eq!(count(&trek, cx), 0);

        hire(&trek, cx, job(Some(&id))).unwrap();
        let (_, cedar) = bot(&trek, cx, "Cedar");
        assert!(cedar.worktree);
        assert_eq!(cedar.project, Some(trek.project.clone()));
        assert_eq!(
            cedar.schedule,
            Some(Schedule::parse("tuesdays 07:00").unwrap())
        );
        assert_eq!(cedar.access, Some(upkeep::access()));
    });
}

#[test]
fn a_bot_is_given_only_what_was_picked_of_what_its_kind_offers() {
    run(async |cx| {
        let trek = open_with(cx, |s| {
            let gmail = "https://gmailmcp.googleapis.com/mcp/v1";
            let signed_in = |name: &str| McpServerConfig {
                signed_in: true,
                signed_in_as: format!("{name}@example.com"),
                ..McpServerConfig::http(name, gmail, vec![])
            };
            s.tools.mcp_servers = vec![signed_in("gmail"), signed_in("gmail-2")];
        });
        // Nobody's mail is read here.
        stand_in_mail(Some(Arc::new(|_, _| Err("nothing here".into()))));
        let kinds = kinds(&trek, cx);
        let inbox = kinds.iter().find(|k| k.role.key == "inbox").unwrap();
        let titles: Vec<_> = inbox.gives.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["gmail@example.com", "gmail-2@example.com"]);
        assert!(inbox.missing.is_none() && inbox.gives.iter().all(|g| !g.on));

        let ask_for = |name: &str, gives: &[&str], people: &str| tr::BotHireRequest {
            role_key: "inbox".into(),
            name: name.into(),
            gives: gives.iter().map(|g| g.to_string()).collect(),
            people: people.into(),
            ..Default::default()
        };
        // Named but nowhere to look, two inboxes, and what an Inbox helper is never offered.
        for (gives, people) in [
            (&[][..], "ben@example.com"),
            (&["gmail", "gmail-2"][..], ""),
            (&["gmail", "trek-phone"][..], ""),
            (&[desk::CV][..], ""),
        ] {
            hire(&trek, cx, ask_for("Briar", gives, people)).expect_err("nothing is made");
        }
        assert_eq!(count(&trek, cx), 0);

        hire(&trek, cx, ask_for("Briar", &["gmail-2"], "ben@example.com")).unwrap();
        let (id, briar) = bot(&trek, cx, "Briar");
        let mut want = Access::safe();
        want.set("gmail-2", true);
        assert_eq!(briar.access, Some(want));
        trek.read(cx, |ws, _| {
            let watch = ws.bot_events(&id).watch(On::Email);
            assert!(watch.on);
            assert_eq!(watch.people, ["ben@example.com"]);
            assert_eq!(watch.mailbox.as_deref(), Some("gmail-2"));
        });
        // With nobody named it's made, and starts on nothing by itself.
        hire(&trek, cx, ask_for("Fern", &["gmail"], "")).unwrap();
        let (id, _) = bot(&trek, cx, "Fern");
        assert!(!trek.read(cx, |ws, _| ws.bot_events(&id).watch(On::Email).on));

        // Career: what's left off stays off.
        let req = tr::BotHireRequest {
            role_key: "career".into(),
            name: "Rowan".into(),
            gives: vec![desk::JOBS.into()],
            ..Default::default()
        };
        hire(&trek, cx, req).unwrap();
        let (_, rowan) = bot(&trek, cx, "Rowan");
        let mut want = Access::safe();
        want.set(desk::JOBS, true);
        assert!(rowan.career);
        assert_eq!(rowan.access, Some(want));
        stand_in_mail(None);
    });
}

#[test]
fn a_new_bot_is_the_character_that_was_picked_and_else_one_no_bot_has() {
    run(async |cx| {
        let trek = open(cx);
        let kind = |trek: &Trek, cx: &mut TestAppContext| {
            let kinds = kinds(trek, cx);
            let k = kinds.iter().find(|k| k.role.key == "docs").unwrap();
            (k.role.pal, k.free)
        };
        let (own, free) = kind(&trek, cx);
        assert_eq!(free, None, "nobody has it");
        let mut make = |name: &str, pal: Option<u8>, picked: bool| {
            let req = tr::BotHireRequest {
                role_key: "docs".into(),
                name: name.into(),
                pal,
                picked,
                ..Default::default()
            };
            hire(&trek, cx, req).unwrap();
            let (id, _) = bot(&trek, cx, name);
            (look(&trek, cx, &id), kind(&trek, cx).1)
        };
        // The kind's own, sent without a word as every app did before: the next one gets another,
        // which its form was told of.
        let (first, told) = make("Quill", Some(own), false);
        assert_eq!(first, Avatar::Pal(own));
        let told = told.expect("another has it now");
        assert_eq!(make("Fern", Some(own), false).0, Avatar::Pal(told));
        // A form that still shows what it was told before that one was made.
        let (late, _) = make("Wren", Some(told), false);
        assert!(late != Avatar::Pal(told) && late != Avatar::Pal(own));
        // Picked, it's that one, though another bot has it; and any other, dressed or plain.
        assert_eq!(make("Moss", Some(own), true).0, Avatar::Pal(own));
        assert_eq!(make("Sedge", Some(13), true).0, Avatar::Pal(13));
    });
}

/// One of Trek's own bots, with a level, a connection and a model of its own.
fn quill(trek: &Trek, cx: &mut TestAppContext) -> String {
    trek.update(cx, |ws, cx| {
        let mut access = Access::safe();
        access.level = HandHolding::AutoAcceptEdits;
        access.set("trek-browser", true);
        let new = NewTrekBot {
            name: "Quill".into(),
            role: "Docs".into(),
            instructions: "Keep the README current.".into(),
            agent: Some(mock()),
            model: Some("mock-1".into()),
            routine: "Look for what changed.".into(),
            access: Some(access),
            ..Default::default()
        };
        ws.bot_add_trek(new, cx).expect("a bot")
    })
}

#[test]
fn a_bot_is_changed_from_a_phone_and_what_it_may_do_is_not() {
    run(async |cx| {
        let trek = open(cx);
        let id = quill(&trek, cx);
        let (_, before) = bot(&trek, cx, "Quill");
        let page = edit(
            &trek,
            cx,
            tr::BotEditRequest {
                bot_id: id.clone(),
                name: Some(" Fern ".into()),
                role: Some("Notes".into()),
                instructions: Some("Keep it short.".into()),
                schedule: Some("daily 09:00".into()),
                routine: Some("Say what changed.".into()),
                agent: Some(mock().key()),
                pal: Some(13),
                memory: Some(tr::BotMemoryEdit::Add {
                    text: "Short lists".into(),
                }),
            },
        )
        .unwrap();
        let form = page.edit.expect("a form to change it");
        assert_eq!((form.name.as_str(), form.role.as_str()), ("Fern", "Notes"));
        assert_eq!(form.agent, Some(mock().key()));
        assert_eq!(form.schedule, "daily 09:00");
        assert_eq!(form.pal, Some(13), "the frog, plain");
        assert!(form.cut.is_empty() && form.fixed.is_none());
        assert_eq!(page.instructions, "Keep it short.");
        assert_eq!(page.schedule.as_deref(), Some("every day at 09:00"));
        assert_eq!(page.memory[0].text, "Short lists");
        let (_, now) = bot(&trek, cx, "Fern");
        assert_eq!(now.access, before.access, "its access is the computer's");
        assert_eq!(
            now.model.as_deref(),
            Some("mock-1"),
            "the same agent keeps its model"
        );
        assert_eq!(now.routine, "Say what changed.");

        // What isn't said stays, and an empty schedule is none.
        let req = tr::BotEditRequest {
            bot_id: id.clone(),
            schedule: Some(String::new()),
            ..Default::default()
        };
        edit(&trek, cx, req).unwrap();
        let (_, now) = bot(&trek, cx, "Fern");
        assert!(now.schedule.is_none());
        assert_eq!(
            (now.role.as_str(), now.instructions.as_str()),
            ("Notes", "Keep it short.")
        );
        assert_eq!(look(&trek, cx, &id), Avatar::Pal(13), "its character stays");

        // Another agent starts on its own default model.
        let req = tr::BotEditRequest {
            bot_id: id.clone(),
            agent: Some(String::new()),
            ..Default::default()
        };
        edit(&trek, cx, req).unwrap();
        let (_, now) = bot(&trek, cx, "Fern");
        assert_eq!((now.agent, now.model), (None, None));
    });
}

#[test]
fn a_change_that_cant_be_made_whole_changes_nothing() {
    run(async |cx| {
        let trek = open(cx);
        let id = quill(&trek, cx);
        let before = bot(&trek, cx, "Quill");
        let stood = look(&trek, cx, &id);
        let change = || tr::BotEditRequest {
            bot_id: id.clone(),
            role: Some("Something else".into()),
            ..Default::default()
        };
        let wrong = [
            tr::BotEditRequest {
                name: Some("  ".into()),
                ..change()
            },
            tr::BotEditRequest {
                schedule: Some("whenever".into()),
                ..change()
            },
            tr::BotEditRequest {
                pal: Some(17),
                ..change()
            },
            tr::BotEditRequest {
                pal: Some(2),
                memory: Some(tr::BotMemoryEdit::Add { text: " ".into() }),
                ..change()
            },
            tr::BotEditRequest {
                agent: Some("nobody".into()),
                ..change()
            },
            tr::BotEditRequest {
                instructions: Some("x".repeat(17 << 10)),
                ..change()
            },
            tr::BotEditRequest {
                memory: Some(tr::BotMemoryEdit::Forget {
                    note_id: "gone".into(),
                }),
                ..change()
            },
            tr::BotEditRequest {
                memory: Some(tr::BotMemoryEdit::Add { text: " ".into() }),
                ..change()
            },
            // Nothing would be kept of it.
            tr::BotEditRequest {
                name: Some("Quinn".into()),
                memory: Some(tr::BotMemoryEdit::Add { text: "...".into() }),
                ..change()
            },
            tr::BotEditRequest {
                bot_id: "gone".into(),
                ..change()
            },
        ];
        for req in wrong {
            edit(&trek, cx, req.clone()).expect_err(&format!("{req:?}"));
            assert_eq!(bot(&trek, cx, "Quill"), before, "{req:?}");
            assert_eq!(look(&trek, cx, &id), stood, "{req:?}");
        }

        // Instructions a phone has only the start of would lose their end.
        trek.update(cx, |ws, _| {
            let b = ws.bots.bots.iter_mut().find(|b| b.id == id).unwrap();
            b.trek.as_mut().unwrap().instructions = "x".repeat(17 << 10);
        });
        let long = bot(&trek, cx, "Quill");
        let req = tr::BotEditRequest {
            instructions: Some("x".into()),
            ..change()
        };
        edit(&trek, cx, req).expect_err("changed on the computer");
        assert_eq!(bot(&trek, cx, "Quill"), long);
        let page = edit(&trek, cx, change()).expect("the rest can be changed");
        assert_eq!(page.edit.unwrap().cut, ["instructions"]);
    });
}

#[test]
fn what_a_bot_remembers_is_added_to_changed_pinned_and_forgotten() {
    run(async |cx| {
        let trek = open(cx);
        let id = quill(&trek, cx);
        let add = |text: &str| tr::BotMemoryEdit::Add { text: text.into() };
        edit(&trek, cx, remember(&id, add("Short lists"))).unwrap();
        let page = edit(&trek, cx, remember(&id, add("Releases on Thursdays"))).unwrap();
        assert_eq!(page.memory.len(), 2);
        let note = |page: &tr::BotPage, text: &str| {
            let n = page.memory.iter().find(|n| n.text == text).expect("kept");
            n.id.clone().expect("named")
        };
        let short = note(&page, "Short lists");
        let pin = tr::BotMemoryEdit::Pin {
            note_id: short.clone(),
            pinned: true,
        };
        let page = edit(&trek, cx, remember(&id, pin)).unwrap();
        assert!(page.memory[0].pinned && page.memory[0].text == "Short lists");
        let change = tr::BotMemoryEdit::Change {
            note_id: short.clone(),
            text: "Shorter lists".into(),
        };
        let page = edit(&trek, cx, remember(&id, change)).unwrap();
        assert_eq!(page.memory[0].text, "Shorter lists");
        let forget = tr::BotMemoryEdit::Forget { note_id: short };
        let page = edit(&trek, cx, remember(&id, forget)).unwrap();
        assert_eq!(page.memory.len(), 1);
        assert_eq!(page.memory[0].text, "Releases on Thursdays");
        // The longest note is there whole, whatever it's written in: a phone sends it back.
        let long = "語".repeat(trek_core::bots::memory::NOTE_CHARS);
        let page = edit(&trek, cx, remember(&id, add(&long))).unwrap();
        assert!(page.memory.iter().any(|n| n.text == long));
    });
}
