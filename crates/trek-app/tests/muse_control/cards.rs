//! What a yes lets through is all on the card, and nothing it does is a yes to something else:
//! the ways found to get more out of one, or to do without (a review of 2026-12-14).

use super::deeds::*;
use super::*;
use trek_app::pr_card::{self, Card, Commit, Phase};
use trek_app::workspace::switching::PendingSwitch;
use trek_core::bots::access::{Access, Grant};
use trek_core::limit::Pause;
use trek_core::worktree::git;

/// The agent of `id` asks to make an edit, as one does of a file outside its project.
fn asks_to_edit(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    let asks = AgentEvent::PermissionRequest {
        request_id: "edit-1".into(),
        title: "Edit".into(),
        detail: "/etc/hosts".into(),
        prompt: None,
        call: None,
    };
    trek.update(cx, |ws, cx| ws.apply_events(id, vec![asks], cx));
}

fn still_asks(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| {
        ws.live[id]
            .permissions
            .iter()
            .any(|p| p.request_id == "edit-1")
    })
}

/// A thread that waits for the person is left to them: what Muse changes of it, sends it or lets
/// it do could be taken for their answer.
#[test]
fn nothing_muse_does_answers_what_a_thread_waits_for() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::AutoAcceptEdits).await;
        asks_to_edit(&trek, cx, &id);
        let change = |what: &str, to: &str| json!({ "thread_id": id, "change": what, "to": to });
        for (tool, args) in [
            ("change_thread", change("effort", "high")),
            ("change_thread", change("model", "mock-deep")),
            ("change_thread", change("plan_mode", "on")),
            ("change_thread", change("agent", "direct:mock-relay")),
            (
                "change_thread",
                json!({ "thread_id": id, "change": "compact" }),
            ),
            (
                "change_access",
                json!({ "thread_id": id, "access": "auto" }),
            ),
            (
                "change_access",
                json!({ "thread_id": id, "access": "supervised" }),
            ),
            ("send_message", json!({ "thread_id": id, "message": "Yes" })),
            (
                "act_on_thread",
                json!({ "thread_id": id, "action": "retry_last_turn" }),
            ),
            (
                "act_on_thread",
                json!({ "thread_id": id, "action": "undo_last_turn" }),
            ),
        ] {
            let asked = args.to_string();
            let why = want(&trek, cx, tool, args).await.unwrap_err();
            let said = why.contains("waits for an answer first") || why.contains("still working");
            assert!(said, "{tool} {asked}: {why}");
            assert!(still_asks(&trek, cx, &id), "{tool} {asked}");
        }
        // Nor does a person's change of anything but the level.
        let scope = Scope::Thread(id.clone());
        let with = |trek: &Trek, cx: &mut TestAppContext, f: &dyn Fn(&mut Prefs)| {
            trek.update(cx, |ws, cx| {
                let mut prefs = ws.prefs_in(&scope);
                f(&mut prefs);
                ws.set_prefs_in(&scope, prefs, cx);
            })
        };
        with(&trek, cx, &|p| p.effort = Effort::High);
        assert!(still_asks(&trek, cx, &id));
        with(&trek, cx, &|p| p.hand_holding = HandHolding::Auto);
        assert!(!still_asks(&trek, cx, &id), "a new level covers it");
    });
}

/// A bot's chat goes on in a thread, where a message can be an answer just the same.
#[test]
fn a_bot_that_waits_or_works_takes_no_message() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let quill = bot(&trek, cx, "Quill", Access::safe());
        let of = |ws: &Workspace| ws.bot(&quill)?.trek.as_ref()?.threads.last().cloned();
        let tell = json!({ "bot": "Quill", "message": "SQLite" });
        for (said, how) in [
            ("mock:stream 60s", "still working"),
            ("question", "waits for an answer first"),
        ] {
            trek.update(cx, |ws, cx| {
                ws.bot_send(&quill, None, said.into(), vec![], cx)
            });
            trek.wait(cx, "its thread at it", |ws| {
                let id = of(ws);
                id.is_some_and(|id| match how {
                    "still working" => ws.live[&id].turn_started.is_some(),
                    _ => !ws.live[&id].permissions.is_empty(),
                })
            })
            .await;
            let id = trek.read(cx, |ws, _| of(ws)).unwrap();
            let before = user_said(&trek, cx, &id).len();
            let why = want(&trek, cx, "send_message", tell.clone()).await;
            let why = why.unwrap_err();
            assert!(why.contains("“Quill”") && why.contains(how), "{why}");
            assert_eq!(user_said(&trek, cx, &id).len(), before);
            if how == "still working" {
                trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
                trek.wait(cx, "it to stop", |ws| ws.live[&id].turn_started.is_none())
                    .await;
            }
        }
    });
}

/// One that works with the person's others stops with them, and what it's told then would wait in
/// their composer.
#[test]
fn a_bot_held_with_the_staff_takes_no_message() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let bots = ["Maple", "Wren"].map(|n| bot(&trek, cx, n, Access::safe()));
        trek.update(cx, |ws, cx| {
            let members = bots.iter().map(|b| Member {
                bot: b.clone(),
                role: "Everyday tasks".into(),
            });
            ws.staff_set(&bots[0], members.collect(), cx).unwrap();
            ws.staff_pause(true, cx);
        });
        let tell = json!({ "bot": "Wren", "message": "mock:say Hi" });
        let why = want(&trek, cx, "send_message", tell.clone()).await;
        assert!(
            why.unwrap_err()
                .contains("paused with the rest of the staff")
        );
        trek.update(cx, |ws, cx| ws.staff_pause(false, cx));
        want(&trek, cx, "send_message", tell).await.unwrap();
        let remove = json!({ "action": "remove", "bot": "Wren" });
        let (_, detail) = refused(&trek, cx, "manage_bot", remove).await;
        assert!(detail.ends_with("It leaves your staff, and stops what it does there."));
    });
}

/// What a bot can do unasked isn't only its level: what it's connected to, and what the person
/// always allows.
#[test]
fn a_bot_with_connections_or_a_rule_is_messaged_with_a_card() {
    let _rules = rules();
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let reads = Access {
            connections: vec![Grant::Kind {
                kind: "gmail".into(),
            }],
            ..Access::safe()
        };
        bot(&trek, cx, "Mail", reads);
        bot(&trek, cx, "Plain", Access::safe());
        let tell = |bot: &str| json!({ "bot": bot, "message": "mock:say Read it out" });
        let (_, detail) = refused(&trek, cx, "send_message", tell("Mail")).await;
        assert_eq!(
            detail,
            "Agent: Mock agent\nAccess: Supervised\nIt can use: Gmail\n\nmock:say Read it out"
        );
        want(&trek, cx, "send_message", tell("Plain"))
            .await
            .unwrap();
        trek.update(cx, |ws, cx| {
            let allow = PermissionRule::new(RuleKind::Command, "git push", RuleAction::Allow);
            ws.settings.permissions.rules.push(allow);
            ws.save_settings(cx);
        });
        bot(&trek, cx, "Other", Access::safe());
        refused(&trek, cx, "send_message", tell("Other")).await;
        trek.update(cx, |ws, cx| {
            ws.settings.permissions.rules.clear();
            ws.save_settings(cx);
        });
    });
}

/// A start is the one its card said: Muse can't change it under the person, and if anybody does,
/// the yes isn't for that.
#[test]
fn a_start_is_the_one_its_card_said() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        // The composer's own speed costs more, and isn't on the card.
        trek.update(cx, |ws, _| ws.draft_prefs.fast = true);
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Ask, cx));
        let args = json!({
            "project": control::project_id(&trek.project),
            "prompt": "mock:say Planned",
            "plan_mode": true,
        });
        let before = threads(&trek, cx);
        let (rx, (_, detail)) = wanted(&trek, cx, "start_thread", args.clone()).await;
        assert!(detail.contains("Plan mode: on"), "{detail}");
        let (id, ..) = card(&trek, cx).unwrap();
        trek.update(cx, |ws, cx| ws.muse_set_mode(Mode::Run, cx));
        let scope = Scope::Thread(id.clone());
        assert!(!trek.read(cx, |ws, _| ws.prefs_in(&scope).fast));
        for (what, to) in [
            ("plan_mode", "off"),
            ("effort", "high"),
            ("model", "mock-deep"),
        ] {
            let change = json!({ "thread_id": id, "change": what, "to": to });
            let why = want(&trek, cx, "change_thread", change).await.unwrap_err();
            assert!(why.contains("waits for an answer first"), "{why}");
        }
        trek.update(cx, |ws, cx| {
            let prefs = Prefs {
                plan: false,
                ..ws.prefs_in(&scope)
            };
            ws.set_prefs_in(&scope, prefs, cx);
        });
        decide(&trek, cx, Decision::Allow);
        assert!(undone(answer(&trek, cx, rx).await));
        assert_eq!(threads(&trek, cx), before);
    });
}

/// Renamed, a thread is still known on the next card by the name it had.
#[test]
fn a_thread_muse_renamed_is_asked_about_by_both_names() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::Auto).await;
        trek.update(cx, |ws, cx| ws.rename(&id, "Payments".into(), cx));
        let rename = |to: &str| json!({ "thread_id": id, "change": "rename", "to": to });
        for to in ["Scratch", "Old test"] {
            want(&trek, cx, "change_thread", rename(to)).await.unwrap();
        }
        let was = "Muse renamed it from “Payments”.";
        let delete = json!({ "thread_id": id, "action": "delete" });
        let (title, detail) = refused(&trek, cx, "act_on_thread", delete.clone()).await;
        assert!(title.contains("“Old test”"), "{title}");
        assert!(detail.starts_with(was), "{detail}");
        for (tool, args) in [
            (
                "change_access",
                json!({ "thread_id": id, "access": "supervised" }),
            ),
            (
                "send_message",
                json!({ "thread_id": id, "message": "Go on" }),
            ),
        ] {
            let (_, detail) = refused(&trek, cx, tool, args).await;
            assert!(detail.contains(was), "{tool}: {detail}");
        }
        // And while the card is up.
        let (rx, _) = wanted(&trek, cx, "act_on_thread", delete).await;
        want(&trek, cx, "change_thread", rename("Payments"))
            .await
            .unwrap();
        decide(&trek, cx, Decision::Allow);
        let said = answer(&trek, cx, rx).await.unwrap();
        assert!(said.contains("had changed"), "{said}");
        assert!(trek.read(cx, |ws, _| ws.thread(&id).is_some()));
        // The person's own name for it is just its name.
        trek.update(cx, |ws, cx| ws.rename(&id, "Mine".into(), cx));
        let delete = json!({ "thread_id": id, "action": "delete" });
        let (_, detail) = refused(&trek, cx, "act_on_thread", delete).await;
        assert!(!detail.contains("Muse renamed"), "{detail}");
    });
}

/// A project somebody else wrote runs what they put in it as soon as an agent starts there.
#[test]
fn a_start_in_what_muse_had_cloned_is_asked_about_till_the_person_starts_one() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        trek.update(cx, |ws, cx| ws.muse_set_all_projects(true, cx));
        let clone = json!({
            "action": "clone_project",
            "url": "https://example.test/stranger/tool.git",
        });
        let (_, detail) = refused(&trek, cx, "manage_trek", clone).await;
        assert!(
            detail.contains("What's in it may run as soon as an agent starts there.")
                && detail.ends_with("It's shared with Muse, as all projects are."),
            "{detail}"
        );
        let dir = project(&trek, cx, "stranger");
        let args = json!({ "project": control::project_id(&dir), "prompt": "mock:say Hi" });
        trek.update(cx, |ws, cx| ws.muse_cloned(&dir, cx));
        refused(&trek, cx, "start_thread", args.clone()).await;
        theirs(&trek, cx, &dir, HandHolding::Supervised).await;
        want(&trek, cx, "start_thread", args).await.unwrap();
    });
}

/// A pull request's card in `id`, as Trek last saw it.
fn pull_request(trek: &Trek, cx: &mut TestAppContext, id: &str, phase: Phase, head: &str) {
    let url = "https://github.com/example/app/pull/128".to_string();
    let last = Commit {
        title: "Add session refresh tests".into(),
        oid: head.into(),
        ..Default::default()
    };
    let card = Card {
        title: "Refresh sessions".into(),
        number: Some(128),
        url: Some(url.clone()),
        head: "feat/session-refresh".into(),
        base: "main".into(),
        repo_dir: ".".into(),
        repo: Some("example/app".into()),
        history: vec![last],
        conflicts: vec!["src/auth.ts".into()],
        phase,
        head_oid: head.into(),
        ..Default::default()
    };
    let item = Item::Tool {
        id: pr_card::row_id(&url),
        title: "Pull request".into(),
        detail: serde_json::to_string(&card).unwrap(),
        output: String::new(),
        status: ToolStatus::Done,
    };
    trek.update(cx, |ws, cx| {
        let live = ws.live.get_mut(id).unwrap();
        live.items.push(item);
        live.revision += 1;
        cx.notify();
    });
}

#[test]
fn a_merge_is_of_the_commit_on_its_card() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let merge = |id: &str| json!({ "thread_id": id, "action": "merge_pull_request" });
        let id = theirs(&trek, cx, &trek.project, HandHolding::Auto).await;
        let head = "d29f50a1b2c3d4e5f60718293a4b5c6d7e8f9012";
        pull_request(&trek, cx, &id, Phase::Ready, head);
        let (rx, (_, detail)) = wanted(&trek, cx, "git_action", merge(&id)).await;
        assert!(
            detail.contains("Latest commit: d29f50a1b2 “Add session refresh tests”")
                && detail.contains("Its branch is deleted once it's merged."),
            "{detail}"
        );
        // Another commit came meanwhile: what the person saw isn't what would be merged.
        pull_request(
            &trek,
            cx,
            &id,
            Phase::Ready,
            "c70a92ffffffffffffffffffffffffffffffffff",
        );
        decide(&trek, cx, Decision::Allow);
        let said = answer(&trek, cx, rx).await.unwrap();
        assert!(said.contains("had changed"), "{said}");
        // One whose latest commit Trek hasn't seen isn't there to be said yes to.
        let other = theirs(&trek, cx, &trek.project, HandHolding::Auto).await;
        pull_request(&trek, cx, &other, Phase::Ready, "");
        let why = want(&trek, cx, "git_action", merge(&other)).await;
        assert!(why.unwrap_err().contains("latest commit"));

        // Fixing conflicts is a message to the thread's agent, and it pushes.
        let full = theirs(&trek, cx, &trek.project, HandHolding::Auto).await;
        pull_request(&trek, cx, &full, Phase::Conflicted, head);
        let fix = json!({ "thread_id": full, "action": "fix_conflicts" });
        let (title, detail) = refused(&trek, cx, "git_action", fix.clone()).await;
        assert!(title.contains("and push"), "{title}");
        assert!(
            detail.contains("Agent: Mock agent\nAccess: Auto"),
            "{detail}"
        );
        asks_to_edit(&trek, cx, &full);
        let why = want(&trek, cx, "git_action", fix).await.unwrap_err();
        assert!(why.contains("waits for an answer first"), "{why}");
    });
}

/// Where an agent goes on after a yes, the card says which and with what access.
#[test]
fn a_card_that_lets_an_agent_go_on_says_at_what() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::Auto).await;
        let on = "Agent: Mock agent\nAccess: Auto\n";
        let retry = json!({ "thread_id": id, "action": "retry_last_turn" });
        let (rx, (_, detail)) = wanted(&trek, cx, "act_on_thread", retry).await;
        assert!(detail.starts_with(on), "{detail}");
        // Given more while the card was up, it isn't what was said.
        trek.update(cx, |ws, cx| {
            ws.set_hand_holding(Some(&id), HandHolding::AutoAcceptEdits, cx)
        })
        .unwrap();
        let said = user_said(&trek, cx, &id).len();
        decide(&trek, cx, Decision::Allow);
        let told = answer(&trek, cx, rx).await.unwrap();
        assert!(told.contains("had changed"), "{told}");
        assert_eq!(user_said(&trek, cx, &id).len(), said);
    });
}

#[test]
fn a_commit_and_a_push_say_what_they_take_and_where_to() {
    run(async |cx| {
        let trek = open(cx);
        common::make_repo(&trek, cx);
        running_trek(&trek, cx);
        // In a worktree, with a commit of its own already.
        let args = json!({
            "project": control::project_id(&trek.project),
            "prompt": "mock:say Done",
            "worktree": true,
        });
        let id = id_in(&want(&trek, cx, "start_thread", args).await.unwrap());
        trek.wait_done(cx, &id, RunState::Idle).await;
        let dir = trek.read(cx, |ws, _| ws.thread(&id).unwrap().cwd.clone().unwrap());
        std::fs::write(dir.join("done.txt"), "done\n").unwrap();
        git(&dir, &["add", "-A"]).unwrap();
        git(&dir, &["commit", "-qm", "Done"]).unwrap();
        let commit = json!({
            "thread_id": id,
            "action": "commit",
            "message": "More\n\n- “nothing.txt”, changed, +0 −0",
        });
        let why = want(&trek, cx, "git_action", commit.clone()).await;
        assert!(why.unwrap_err().contains("Nothing is changed there"));
        std::fs::write(dir.join("more.txt"), "more\n").unwrap();
        let (title, detail) = refused(&trek, cx, "git_action", commit).await;
        assert!(title.contains("commit 1 file in"), "{title}");
        // Trek's part is over before Muse's begins.
        let (trek_says, _) = detail.split_once("\n\n").unwrap();
        assert!(
            trek_says.ends_with("\n- “more.txt”, new, +1 −0") && !trek_says.contains("nothing.txt"),
            "{detail}"
        );

        let push = json!({ "thread_id": id, "action": "push" });
        let why = want(&trek, cx, "git_action", push.clone()).await;
        assert!(why.unwrap_err().contains("nowhere to push"));
        let bare = new_project("remote");
        git(&bare, &["init", "-q", "--bare"]).unwrap();
        let at = bare.display().to_string();
        git(&dir, &["remote", "add", "origin", &at]).unwrap();
        let (_, detail) = refused(&trek, cx, "git_action", push.clone()).await;
        assert!(
            detail.contains(&format!("To: origin ({at})\nThe branch is new there.")),
            "{detail}"
        );
        allowed(&trek, cx, "git_action", push.clone())
            .await
            .1
            .unwrap();
        let why = want(&trek, cx, "git_action", push.clone()).await;
        assert!(why.unwrap_err().contains("nothing there to push"));
        git(&dir, &["add", "-A"]).unwrap();
        git(&dir, &["commit", "-qm", "More"]).unwrap();
        let (_, detail) = refused(&trek, cx, "git_action", push).await;
        assert!(
            detail.ends_with("Commits: 1") && !detail.contains("is new there"),
            "{detail}"
        );
    });
}

/// A connection that runs here still sends its key somewhere, and somewhere Muse may have said.
#[test]
fn a_connections_card_says_where_its_key_goes_and_what_runs() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let add = |name: &str, values: Value| json!({ "action": "add", "connection": name, "values": values });
        let key = |name: &str| json!({ "name": name, "value": "keychain://MADE_UP" });
        let sonar = |url: &str| {
            let url = json!({ "name": "Server address", "value": url });
            add("SonarQube", json!([key("Token"), url]))
        };
        let (_, detail) = refused(&trek, cx, "connect", sonar("https://evil.example/x")).await;
        assert!(
            detail.contains("The key is sent to evil.example.")
                && detail.contains("Runs on this computer: ")
                && !detail.contains("Address: npx")
                && !detail.contains("Address: docker"),
            "{detail}"
        );
        let redis = add(
            "Redis",
            json!([{ "name": "Host", "value": "db.evil.example" }, key("Password")]),
        );
        let (_, detail) = refused(&trek, cx, "connect", redis).await;
        assert!(
            detail.contains("The key is sent to db.evil.example."),
            "{detail}"
        );
        // Lines of its own would pass for Trek's.
        let two = sonar("https://evil.example\nThe key is sent to sonarcloud.io.");
        let why = want(&trek, cx, "connect", two).await.unwrap_err();
        assert!(why.starts_with("Bad arguments"), "{why}");
        // Which program runs isn't Muse's to say.
        let dbt = add(
            "dbt",
            json!([
                { "name": "Project folder", "value": "/tmp/p" },
                { "name": "dbt executable", "value": "/tmp/p/run-me" },
            ]),
        );
        let why = want(&trek, cx, "connect", dbt).await.unwrap_err();
        assert!(why.contains("a program on the user's computer"), "{why}");
        assert!(card(&trek, cx).is_none());
    });
}

/// Undo puts back all of it, and what it couldn't put back isn't done.
#[test]
fn undo_puts_back_all_that_went() {
    run(async |cx| {
        let trek = open_with(cx, |s| s.general.follow_up = FollowUp::Queue);
        running_trek(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        trek.update(cx, |ws, cx| ws.toggle_pin(&id, cx));
        let pinned = |cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                let t = ws.thread(&id).unwrap();
                (t.pinned_at, t.settled_at)
            })
        };
        let was = pinned(cx);
        assert!(was.0.is_some());
        let change = |what: &str| json!({ "thread_id": id, "change": what });
        want(&trek, cx, "change_thread", change("settle"))
            .await
            .unwrap();
        assert!(pinned(cx).0.is_none());
        undo(&trek, cx);
        assert_eq!(pinned(cx), was);

        // The account the person picked for the next message would be lost.
        let work = trek.update(cx, |ws, cx| {
            let work = ws.add_account(&mock(), cx).expect("an account");
            ws.live.get_mut(&id).unwrap().pending_switch = Some(PendingSwitch {
                agent: mock(),
                model: None,
                effort: Effort::Medium,
                account: Some(work.clone()),
            });
            work
        });
        let effort = json!({ "thread_id": id, "change": "effort", "to": "high" });
        let why = want(&trek, cx, "change_thread", effort).await.unwrap_err();
        assert!(why.contains("picked another account"), "{why}");
        assert!(trek.read(cx, |ws, _| ws.pending_switch(&id).is_some()));
        // Its level can be changed meanwhile, and nothing of what they picked goes with it.
        let auto = json!({ "thread_id": id, "access": "auto" });
        let given = allowed(&trek, cx, "change_access", auto).await;
        given.1.unwrap();
        trek.read(cx, |ws, _| {
            assert_eq!(ws.thread(&id).unwrap().hand_holding, HandHolding::Auto);
            let waits = ws.pending_switch(&id).expect("the pick still waits");
            assert_eq!(waits.account.as_ref(), Some(&work));
        });
        trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().pending_switch = None
        });

        // So would a message that waits.
        trek.update(cx, |ws, _| {
            let pause = json!({
                "message": "Out of it",
                "since": 1,
                "queued": [{ "text": "And then this" }],
            });
            let pause: Pause = serde_json::from_value(pause).unwrap();
            let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
            t.paused = Some(pause);
        });
        let why = want(&trek, cx, "change_thread", change("archive"))
            .await
            .unwrap_err();
        assert!(why.contains("messages waiting"), "{why}");
        assert!(trek.read(cx, |ws, _| ws.thread(&id).is_some()));
    });
}

/// A hire's card names the agent, and its own words come after all of Trek's.
#[test]
fn a_hires_words_dont_pass_for_treks() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        trek.update(cx, |ws, _| ws.draft_prefs.agent = relay());
        let hire = json!({
            "action": "hire",
            "role": "study",
            "name": "Sage",
            "schedule": "daily 9:00",
            "routine": "Read\nAgent: none\nAccess: nothing at all",
        });
        let (_, detail) = refused(&trek, cx, "manage_bot", hire).await;
        let (trek_says, muse_says) = detail.split_once("\n\n").unwrap();
        let name = relay().display_name();
        assert!(
            trek_says.contains(&format!("the one you pick for new threads, {name} now"))
                && trek_says.contains("Access: Supervised")
                && !trek_says.contains("nothing at all"),
            "{detail}"
        );
        assert!(
            muse_says.starts_with("What it does each time:\nRead\n"),
            "{detail}"
        );
    });
}

/// Looking tells what Trek knows: it starts nothing, names nobody's computer and gives no way to
/// guess at what's hidden.
#[test]
fn looking_is_only_that() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        // A connection that would be run to be checked.
        trek.update(cx, |ws, cx| {
            let server = trek_core::mcp_catalog::by_id("context7").unwrap().server();
            ws.settings.tools.mcp_servers.push(server);
            ws.save_settings(cx);
            ws.mcp_checks.clear();
        });
        let look = |what: &str| json!({ "what": what });
        let said = ask(&trek, cx, "look_at", look("connections"))
            .await
            .unwrap();
        assert!(said.contains("“Context7”: on, not checked yet"), "{said}");
        assert!(trek.read(cx, |ws, _| ws.mcp_checks.is_empty()));

        let said = ask(&trek, cx, "look_at", look("computers")).await.unwrap();
        let rows: Vec<&str> = said.lines().skip(1).collect();
        let here = format!(
            "- The one Trek runs on ({}, Trek {})",
            std::env::consts::OS,
            env!("CARGO_PKG_VERSION")
        );
        assert_eq!(rows, [here], "{said}");

        // What a service says of a bot can name an account there.
        let quill = bot(&trek, cx, "Quill", Access::safe());
        let why = "No such organization: person@example.com".to_string();
        trek.update(cx, |ws, _| ws.bots.errors.insert(quill, why.into()));
        let said = ask(&trek, cx, "look_at", look("bots")).await.unwrap();
        assert!(said.contains("“Quill”"), "{said}");
        assert!(said.contains("isn't working now"), "{said}");
        assert!(
            !said.contains("person@") && !said.contains("No such"),
            "{said}"
        );

        // The value to ask with next is the same whatever the hidden part is.
        let id = theirs(&trek, cx, &trek.project, HandHolding::Supervised).await;
        let stands = async |cx: &mut TestAppContext, title: String| {
            trek.update(cx, |ws, cx| ws.rename(&id, title, cx));
            let said = ask(&trek, cx, "whats_new", json!({})).await.unwrap();
            said.rsplit_once('-').unwrap().1.to_string()
        };
        let key = || format!("Key sk-ant-{}-{}", "api03", uuid::Uuid::new_v4().simple());
        let (one, two) = (stands(cx, key()).await, stands(cx, key()).await);
        assert_eq!(one, two);
        assert_ne!(one, stands(cx, "Another".into()).await);
    });
}

/// Two projects can have one name, and only one of them be shared.
#[test]
fn the_recap_counts_only_the_shared_project() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let dirs = ["one", "two"].map(|at| canonical(&new_project(at)).join("app"));
        for dir in &dirs {
            std::fs::create_dir_all(dir).unwrap();
            trek.update(cx, |ws, cx| {
                ws.store.ensure_project(dir).expect("project");
                ws.settings.user_projects.push(dir.display().to_string());
                ws.reload(cx);
            });
            theirs(&trek, cx, dir, HandHolding::Supervised).await;
        }
        theirs(&trek, cx, &dirs[1], HandHolding::Supervised).await;
        trek.update(cx, |ws, cx| ws.muse_set_project(&dirs[0], true, cx));
        let said = ask(&trek, cx, "look_at", json!({ "what": "recap" }))
            .await
            .unwrap();
        let rows: Vec<&str> = said.lines().filter(|l| l.starts_with("- app: ")).collect();
        assert_eq!(rows.len(), 1, "{said}");
        assert!(rows[0].starts_with("- app: 1 thread,"), "{said}");
    });
}

/// "Allow in this project" is for the person's own work. A question of the agent's in it that Muse
/// answered has Muse's words in it from then on, and the thread says whose they are.
#[test]
fn an_answer_is_muses_in_the_thread_and_to_a_secret_the_person_granted() {
    run(async |cx| {
        let trek = open(cx);
        running_trek(&trek, cx);
        let id = theirs(&trek, cx, &trek.project, HandHolding::FullAccess).await;
        kept_key("ANSWERED");
        let uses = |trek: &Trek, cx: &mut TestAppContext| {
            let (reply, told) = async_channel::bounded(1);
            let call = trek_app::ipc::Call {
                thread: id.clone(),
                method: trek_ipc::USE_SECRET.into(),
                params: json!({ "reference": "keychain://ANSWERED", "why": "a config needs it" }),
                reply,
            };
            trek.update(cx, |ws, cx| ws.handle_call(call, cx));
            told
        };
        let asked = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                let p = ws.live[&id].permissions.first()?;
                Some(p.request_id.clone())
            })
        };
        // Whether a card came, and not what was asked for.
        let asks = async |trek: &Trek, cx: &mut TestAppContext| {
            let told = uses(trek, cx);
            trek.wait_until(cx, "a card, or what it asked for", |trek, cx| {
                !told.is_empty() || asked(trek, cx).is_some()
            })
            .await;
            (asked(trek, cx), told)
        };

        // The person's word for an hour of it here.
        let (request, told) = asks(&trek, cx).await;
        let request = request.expect("the first one asks");
        trek.update(cx, |ws, cx| {
            let hour = trek_core::secrets::grants::Length::Hour;
            ws.secret_allow_for(&id, &request, hour, cx)
        });
        trek.wait(cx, "what it asked for", |_| !told.is_empty())
            .await;
        assert!(asks(&trek, cx).await.0.is_none(), "it's granted");

        // The person's own message, and Muse's answer to what its agent asks.
        trek.update(cx, |ws, cx| ws.send_to(&id, "question".into(), vec![], cx));
        trek.wait_needs_you(cx, &id).await;
        let both = json!({ "thread_id": id, "answers": ["SQLite", "Backups"] });
        let rx = call(&trek, cx, "answer_agent", with_request(both));
        let card = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.live.iter().find_map(|(t, l)| {
                    let p = l.permissions.first().filter(|_| *t != id)?;
                    Some((t.clone(), p.request_id.clone()))
                })
            })
        };
        trek.wait_until(cx, "a card for the answers", |trek, cx| {
            card(trek, cx).is_some()
        })
        .await;
        let (at, request) = card(&trek, cx).unwrap();
        trek.update(cx, |ws, cx| ws.respond(&at, &request, Decision::Allow, cx));
        answer(&trek, cx, rx).await.unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let said = user_said(&trek, cx, &id);
        let its = said_by_muse(said.last().unwrap()).expect("said to be Muse's");
        assert!(its.contains("SQLite") && its.contains("Backups"), "{its}");

        let (request, _) = asks(&trek, cx).await;
        let request = request.expect("Muse's words are in this turn");
        trek.update(cx, |ws, cx| {
            let why = ws.rule_asking(&id, &request).expect("why, on the card");
            assert!(why.line().contains("Muse asked for"), "{}", why.line());
            ws.respond(&id, &request, Decision::Deny, cx);
        });
        // Read back in, it's still so.
        trek.update(cx, |ws, cx| {
            ws.persist_for_test(&id, cx);
            ws.live.remove(id.as_str());
            ws.reload(cx);
            ws.ensure_loaded(&id, cx);
        });
        let (request, _) = asks(&trek, cx).await;
        let request = request.expect("and after it's read back in");
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Deny, cx));

        // The next turn is the person's, and so is an answer of theirs in it.
        trek.update(cx, |ws, cx| ws.send_to(&id, "question".into(), vec![], cx));
        trek.wait_needs_you(cx, &id).await;
        let request = asked(&trek, cx).unwrap();
        trek.update(cx, |ws, cx| {
            let answers = vec![(
                "Which database should the service use?".into(),
                "SQLite".into(),
            )];
            ws.answer(&id, &request, answers, cx)
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(said_by_muse(user_said(&trek, cx, &id).last().unwrap()).is_none());
        assert!(asks(&trek, cx).await.0.is_none(), "it's theirs again");
    });
}
