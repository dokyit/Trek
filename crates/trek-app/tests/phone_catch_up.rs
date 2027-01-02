//! What the phones caught up with in Trek 0.4.84, asked for as they ask: the agent's word on a
//! command, fast mode, a sign-in offered where a turn failed for want of one, each account's usage,
//! "Waited on you", and the settings Stay reachable and Last selected.

mod common;

use common::{Trek, mock, open, run};
use gpui_kit::TestAppContext;
use trek_app::workspace::Route;
use trek_core::catalog::ModelInfo;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::store::Item;
use trek_core::{AgentId, Effort, RunState};
use trek_remote as tr;

/// Make a request as the server does, and wait for its reply (in real time: some are worked out
/// off the main thread).
async fn ask<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
    loop {
        cx.run_until_parked();
        if let Ok(done) = rx.try_recv() {
            return done;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(100));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

async fn row(trek: &Trek, cx: &mut TestAppContext, id: &str) -> tr::ThreadSummary {
    let snapshot = ask(trek, cx, |reply| tr::HostRequest::Snapshot { reply }).await;
    let mut threads = snapshot.unwrap().threads.into_iter();
    threads.find(|t| t.id == id).expect("listed")
}

async fn set(
    trek: &Trek,
    cx: &mut TestAppContext,
    change: tr::SettingsChange,
) -> tr::HostResult<tr::MacSettings> {
    ask(trek, cx, |reply| tr::HostRequest::SetSettings {
        change,
        reply,
    })
    .await
}

async fn set_prefs(
    trek: &Trek,
    cx: &mut TestAppContext,
    req: tr::PrefsRequest,
) -> tr::HostResult<()> {
    ask(trek, cx, |reply| tr::HostRequest::SetPrefs { req, reply }).await
}

/// The mock agent with two models, one of which has a fast mode.
fn two_models(trek: &Trek, cx: &mut TestAppContext) {
    let AgentId::Direct(provider) = mock() else {
        panic!("the mock agent is a provider");
    };
    let model = |id: &str, fast: Option<&str>| ModelInfo {
        id: id.into(),
        name: id.into(),
        efforts: vec![Effort::Low, Effort::High],
        tier: 0,
        fast: fast.map(str::to_string),
        context: None,
        caps: None,
        about: None,
        older: false,
    };
    trek.update(cx, |ws, _| {
        ws.direct_models.insert(
            provider,
            vec![model("quick", Some("priority")), model("plain", None)],
        );
    });
}

fn is_fast(trek: &Trek, cx: &TestAppContext, id: &str) -> bool {
    trek.read(cx, |ws, _| ws.live.get(id).is_some_and(|l| l.fast))
}

#[test]
fn an_approval_says_what_its_agent_says_the_command_is_for() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| ws.start_test_remote());
        let about = async |cx: &mut TestAppContext, prompt: &str| {
            let id = trek.send(cx, prompt);
            trek.wait_needs_you(cx, &id).await;
            let thread_id = id.clone();
            let transcript = ask(&trek, cx, |reply| tr::HostRequest::Transcript {
                thread_id,
                after_seq: None,
                limit: None,
                reply,
            })
            .await
            .unwrap();
            let mut items = transcript.items.into_iter();
            let said = items.find_map(|i| match i.body {
                tr::ItemBody::Approval { about, detail, .. } => Some((about, detail)),
                _ => None,
            });
            trek.update(cx, |ws, cx| {
                let request = ws.live[&id].permissions[0].request_id.clone();
                ws.respond(&id, &request, trek_agents::Decision::Deny, cx);
                ws.new_thread(cx);
            });
            said.expect("its card")
        };
        let (said, detail) = about(
            cx,
            "permission mock:run ./deploy.sh --dry-run mock:about Check what the deploy would do",
        )
        .await;
        let said = said.expect("the agent's line");
        // It says whose words they are.
        let english = format!(
            "{} says: Check what the deploy would do",
            mock().display_name()
        );
        assert_eq!(said, english);
        assert_eq!(detail, "./deploy.sh --dry-run", "the command is as it was");
        let (said, _) = about(cx, "permission mock:run ./deploy.sh").await;
        assert_eq!(said, None, "it said nothing");
        // A phone reads English, whatever language this computer is in.
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("it"));
        let (said, _) = about(
            cx,
            "permission mock:run ./deploy.sh --dry-run mock:about Check what the deploy would do",
        )
        .await;
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
        assert_eq!(said.as_deref(), Some(english.as_str()));
    });
}

#[test]
fn a_phone_turns_fast_mode_on_only_where_the_model_has_it() {
    run(async |cx| {
        let trek = open(cx);
        two_models(&trek, cx);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let prefs = || tr::PrefsRequest {
            thread_id: id.clone(),
            ..Default::default()
        };

        let agents = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply })
            .await
            .unwrap()
            .agents;
        let models = &agents
            .iter()
            .find(|a| a.key == mock().key())
            .unwrap()
            .models;
        let fast: Vec<_> = models.iter().map(|m| (m.id.as_str(), m.fast)).collect();
        assert_eq!(fast, [("quick", true), ("plain", false)]);

        // Not on a model without it, and then nothing else of the change is made either.
        let refused = tr::PrefsRequest {
            model: Some("plain".into()),
            effort: Some("low".into()),
            fast: Some(true),
            ..prefs()
        };
        let why = set_prefs(&trek, cx, refused).await.unwrap_err();
        assert_eq!(why.code, tr::ErrorCode::BadRequest);
        assert!(!is_fast(&trek, cx, &id));
        assert_ne!(row(&trek, cx, &id).await.model.as_deref(), Some("plain"));

        let on = tr::PrefsRequest {
            model: Some("quick".into()),
            fast: Some(true),
            ..prefs()
        };
        set_prefs(&trek, cx, on).await.unwrap();
        assert!(is_fast(&trek, cx, &id) && row(&trek, cx, &id).await.fast);
        // A change that says nothing of it leaves it on.
        let effort = tr::PrefsRequest {
            effort: Some("low".into()),
            ..prefs()
        };
        set_prefs(&trek, cx, effort).await.unwrap();
        assert!(row(&trek, cx, &id).await.fast);
        // On a model without one there's none to show, and it can still be turned off.
        let plain = tr::PrefsRequest {
            model: Some("plain".into()),
            ..prefs()
        };
        set_prefs(&trek, cx, plain).await.unwrap();
        assert!(!row(&trek, cx, &id).await.fast);
        let off = tr::PrefsRequest {
            fast: Some(false),
            ..prefs()
        };
        set_prefs(&trek, cx, off).await.unwrap();
        assert!(!is_fast(&trek, cx, &id));

        // Left on for a model since left, it isn't back with the next one that has it: a change
        // that doesn't say fast never turns it on (nor one Muse makes, which goes this way).
        let to = |model: &str, fast: Option<bool>| tr::PrefsRequest {
            model: Some(model.into()),
            fast,
            ..prefs()
        };
        set_prefs(&trek, cx, to("quick", Some(true))).await.unwrap();
        set_prefs(&trek, cx, to("plain", None)).await.unwrap();
        set_prefs(&trek, cx, to("quick", None)).await.unwrap();
        assert!(!is_fast(&trek, cx, &id) && !row(&trek, cx, &id).await.fast);

        // While a move to another agent waits for the next message, fast is that agent's to have,
        // as in the composer here, and the move goes on waiting.
        let scope = trek_app::workspace::Scope::Thread(id.clone());
        trek.update(cx, |ws, cx| {
            let mut prefs = ws.prefs_in(&scope);
            prefs.agent = AgentId::ClaudeCode;
            prefs.model = Some("no-fast-here".into());
            ws.choose_prefs_in(&scope, prefs, cx);
            assert!(ws.pending_switch(&id).is_some());
        });
        let on = tr::PrefsRequest {
            fast: Some(true),
            hold: true,
            ..prefs()
        };
        let refused = set_prefs(&trek, cx, on).await.unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::BadRequest);
        let plan = tr::PrefsRequest {
            plan: Some(true),
            hold: true,
            ..prefs()
        };
        set_prefs(&trek, cx, plan).await.unwrap();
        trek.read(cx, |ws, _| {
            let waits = ws.pending_switch(&id).expect("the switch still waits");
            assert_eq!(waits.agent, AgentId::ClaudeCode);
            assert_eq!(waits.model.as_deref(), Some("no-fast-here"));
            assert!(ws.live[&id].plan);
        });

        // Another model of the agent it waits for is picked with the effort and the account waiting
        // with it, not the thread's own.
        trek.update(cx, |ws, cx| {
            let work = ws.add_account(&mock(), cx).expect("an account");
            let mut prefs = ws.prefs_in(&scope);
            assert_eq!(prefs.effort, Effort::Low);
            (prefs.model, prefs.effort) = (Some("quick".into()), Effort::High);
            prefs.account = Some(work.clone());
            ws.choose_prefs_in(&scope, prefs, cx);
            assert_eq!(ws.pending_switch(&id).unwrap().account, Some(work));
        });
        let model = tr::PrefsRequest {
            agent: Some(mock().key()),
            hold: true,
            ..to("plain", None)
        };
        set_prefs(&trek, cx, model).await.unwrap();
        trek.update(cx, |ws, cx| {
            let waits = ws.pending_switch(&id).expect("the switch still waits");
            assert_eq!(waits.model.as_deref(), Some("plain"));
            assert_eq!(waits.effort, Effort::High);
            assert!(waits.account.is_some());
            let mut prefs = ws.prefs_in(&scope);
            prefs.agent = AgentId::ClaudeCode;
            prefs.model = Some("no-fast-here".into());
            ws.choose_prefs_in(&scope, prefs, cx);
        });

        // Fast on its own model, it stays so while a switch to one without it waits, and when
        // that switch is called off again.
        trek.update(cx, |ws, cx| {
            let mut own = ws.prefs_in(&scope);
            (own.model, own.fast) = (Some("quick".into()), true);
            ws.set_prefs_in(&scope, own, cx);
            assert!(ws.pending_switch(&id).is_some());
        });
        let back = tr::PrefsRequest {
            agent: Some(mock().key()),
            hold: true,
            ..to("quick", None)
        };
        set_prefs(&trek, cx, back).await.unwrap();
        assert!(is_fast(&trek, cx, &id), "it never left its model");
        assert!(trek.read(cx, |ws, _| ws.pending_switch(&id).is_none()));
    });
}

#[test]
fn a_thread_started_from_a_phone_is_fast_only_when_the_phone_says_so() {
    run(async |cx| {
        let trek = open(cx);
        two_models(&trek, cx);
        // This computer's own composer is left on it.
        trek.update(cx, |ws, _| ws.draft_prefs.fast = true);
        let project_id = trek.read(cx, |ws, _| ws.workspace_projects()[0].id.clone());
        let start = |model: &str, fast: bool| tr::NewThreadRequest {
            project_id: project_id.clone(),
            agent: mock().key(),
            model: Some(model.into()),
            text: "hello".into(),
            worktree: false,
            effort: None,
            access: Some(tr::Access::Supervised),
            plan: false,
            fast,
            images: vec![],
            files: vec![],
            study: None,
        };
        for (model, fast) in [("quick", false), ("quick", true)] {
            let req = start(model, fast);
            let id = ask(&trek, cx, |reply| tr::HostRequest::NewThread { req, reply })
                .await
                .unwrap();
            assert_eq!(is_fast(&trek, cx, &id), fast);
            trek.wait_done(cx, &id, RunState::Idle).await;
        }
        let threads = trek.read(cx, |ws, _| ws.threads.len());
        // Refused, it leaves no picture of the message's behind either.
        let mut req = start("plain", true);
        req.images = vec![tr::ImageUpload {
            mime: "image/png".into(),
            data: "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==".into(),
        }];
        let refused = ask(&trek, cx, |reply| tr::HostRequest::NewThread { req, reply }).await;
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::BadRequest);
        trek.read(cx, |ws, _| {
            assert_eq!(ws.threads.len(), threads, "nothing started");
            let pictures = std::fs::read_dir(trek_core::paths::data_dir().join("snapshots"));
            assert_eq!(pictures.map_or(0, |d| d.count()), 0, "no picture kept");
            assert!(ws.draft_prefs.fast, "its own composer is as it was");
        });
    });
}

/// The offer is the row's: it's there while the error is the thread's last word and the agent is
/// signed out, and the sign-in it asks for opens though the agent was found with a login.
#[test]
fn a_turn_that_failed_for_want_of_a_sign_in_offers_it() {
    run(async |cx| {
        let trek = open(cx);
        let opened = common::runs(&trek, cx);
        let claude = AgentId::ClaudeCode;
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(row(&trek, cx, &id).await.sign_in, None);
        let found = |availability| DetectedAgent {
            agent: AgentId::ClaudeCode,
            name: "Claude Code".into(),
            path: None,
            version: None,
            availability,
            models: vec![],
            install_hint: None,
        };
        let says = |cx: &mut TestAppContext, item: Item| {
            trek.update(cx, |ws, cx| {
                let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
                t.agent = AgentId::ClaudeCode;
                t.account = None;
                ws.live.get_mut(&id).unwrap().items.push(item);
                cx.notify();
            })
        };
        let hint = trek_app::workspace::sign_in_hint("Claude Code");
        let error = trek_i18n::Said::from("OAuth token has expired").and("\n\n", hint);
        trek.update(cx, |ws, _| ws.agents = vec![found(Availability::Ready)]);
        says(
            cx,
            Item::Error {
                text: error.clone(),
            },
        );
        let offer = row(&trek, cx, &id).await.sign_in.expect("an offer");
        assert_eq!(
            (offer.agent.as_str(), offer.label.as_str()),
            ("claude-code", "Sign in to Claude Code")
        );
        assert!(error.as_str().ends_with(&offer.hint), "{}", offer.hint);

        let agent = offer.agent.clone();
        ask(&trek, cx, |reply| tr::HostRequest::AgentSignIn {
            agent,
            reply,
        })
        .await
        .unwrap();
        assert_eq!(opened.borrow().len(), 1, "its sign-in opened here");

        // On an account beside the normal login, which this sign-in wouldn't reach.
        let account = |cx: &mut TestAppContext, account: Option<&str>| {
            trek.update(cx, |ws, _| {
                let t = ws.threads.iter_mut().find(|t| t.id == id).unwrap();
                t.account = account.map(str::to_string);
            })
        };
        account(cx, Some("work"));
        assert_eq!(row(&trek, cx, &id).await.sign_in, None);
        account(cx, None);
        assert!(row(&trek, cx, &id).await.sign_in.is_some());
        // Signed in again.
        trek.update(cx, |ws, _| {
            let status = trek_agents::AgentStatus {
                logged_in: true,
                ..Default::default()
            };
            ws.agent_status.insert(claude.key(), status);
        });
        assert_eq!(row(&trek, cx, &id).await.sign_in, None);
        trek.update(cx, |ws, _| ws.agent_status.clear());
        // The thread went on.
        says(
            cx,
            Item::Notice {
                text: "Went on".into(),
            },
        );
        assert_eq!(row(&trek, cx, &id).await.sign_in, None);
        // Any other failure offers nothing.
        says(
            cx,
            Item::Error {
                text: "Overloaded".into(),
            },
        );
        assert_eq!(row(&trek, cx, &id).await.sign_in, None);
    });
}

#[test]
fn usage_lists_an_agents_other_accounts_under_it() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![mock().key()])
        });
        let usage = async |cx: &mut TestAppContext| {
            let all = ask(&trek, cx, |reply| tr::HostRequest::Usage { reply }).await;
            let mut rows = all.unwrap().providers.into_iter();
            let row = rows.next().expect("the mock agent's row");
            assert!(rows.next().is_none(), "still one row an agent");
            row
        };
        let alone = usage(cx).await;
        assert_eq!((alone.account, alone.accounts.len()), (None, 0));

        let ids: Vec<String> = ["Work", "Side projects"]
            .map(|label| {
                trek.update(cx, |ws, cx| {
                    let id = ws.add_account(&mock(), cx).expect("an account");
                    ws.rename_account(&id, label, cx);
                    id
                })
            })
            .to_vec();
        trek.update(cx, |ws, _| {
            let status = trek_agents::AgentStatus {
                account: Some("someone@example.com".into()),
                plan: Some("Team".into()),
                logged_in: true,
                limits: vec![trek_agents::UsageLimit {
                    label: "5-hour limit".into(),
                    percent: 91.,
                    resets_at: None,
                    window: "5h".into(),
                }],
                ..Default::default()
            };
            ws.accounts.status.insert(ids[0].clone(), status);
        });
        let row = usage(cx).await;
        assert_eq!(row.account.as_deref(), Some("Default"));
        let [work, side] = &row.accounts[..] else {
            panic!("{:?}", row.accounts);
        };
        assert_eq!((work.label.as_str(), work.limits.len()), ("Work", 1));
        assert_eq!(work.plan.as_deref(), Some("Team"));
        assert_eq!(side.label, "Side projects");
        assert_eq!(side.error.as_deref(), Some("Not signed in"));
        let sent = serde_json::to_string(&row).unwrap();
        assert!(!sent.contains("example.com"), "who it's signed in as");
        assert!(!sent.contains(&ids[0]), "nor its id here");

        // An agent's own words on why it couldn't say may name both, in its folder's path.
        trek.update(cx, |ws, _| {
            let status = ws.accounts.status.get_mut(&ids[0]).unwrap();
            status.limits.clear();
            status.error = Some(format!("no such file: /Users/me/accounts/{}", ids[0]).into());
        });
        let row = usage(cx).await;
        let sent = serde_json::to_string(&row).unwrap();
        assert!(!sent.contains(&ids[0]) && !sent.contains("/Users/me"));
        let said = row.accounts[0].error.as_deref();
        assert_eq!(said, Some("Couldn't read its usage"));
    });
}

#[test]
fn basecamp_says_how_long_agents_waited_and_in_which_threads() {
    run(async |cx| {
        let trek = open(cx);
        let waits = async |cx: &mut TestAppContext| {
            ask(&trek, cx, |reply| tr::HostRequest::Basecamp {
                range: tr::BasecampRange::Today,
                reply,
            })
            .await
            .unwrap()
            .waits
        };
        let quiet = trek.send(cx, "hello");
        trek.wait_done(cx, &quiet, RunState::Idle).await;
        assert_eq!(waits(cx).await, None, "nobody asked anything");
        let project = Some(trek.project.clone());
        trek.update(cx, |ws, cx| ws.navigate(Route::Draft { project }, cx));
        let id = trek.send(cx, "permission");
        trek.wait_needs_you(cx, &id).await;
        trek.update(cx, |ws, cx| {
            let request = ws.live[&id].permissions[0].request_id.clone();
            ws.respond(&id, &request, trek_agents::Decision::Allow, cx);
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        let waits = waits(cx).await.expect("one ask");
        assert_eq!((waits.asks, waits.more), (1, 0));
        let [thread] = &waits.threads[..] else {
            panic!("{:?}", waits.threads);
        };
        assert_eq!(thread.thread_id, id);
        assert!(thread.project.is_some() && !thread.sub_agent);
        assert!(!thread.waited.is_empty() && !waits.median.is_empty());
    });
}

#[test]
fn a_phone_keeps_the_computer_reachable_and_changes_nothing_else_of_the_connection() {
    run(async |cx| {
        let trek = open(cx);
        let before = trek.read(cx, |ws, _| ws.settings.mobile.clone());
        let s = ask(&trek, cx, |reply| tr::HostRequest::Settings { reply }).await;
        assert_eq!(s.unwrap().stay_reachable, Some(false), "off to begin with");
        let on = tr::SettingsChange {
            stay_reachable: Some(true),
            ..Default::default()
        };
        let s = set(&trek, cx, on).await.unwrap();
        assert_eq!((s.stay_reachable, s.stay_refused), (Some(true), false));
        let after = trek.read(cx, |ws, _| ws.settings.mobile.clone());
        let only = trek_core::settings::Mobile {
            stay_reachable: true,
            ..before
        };
        assert_eq!(after, only);
        // The computer's own terms hold: no phone server running, on battery or not known to be
        // plugged in, it sleeps as it would.
        assert!(!trek.read(cx, |ws, _| ws.stays_reachable()));
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            let power = |plugged_in| trek_app::power::Power {
                plugged_in,
                pauses: false,
            };
            ws.power_is(power(false), cx);
            assert!(!ws.stays_reachable(), "on battery");
            ws.power_is(power(true), cx);
            assert!(ws.stays_reachable());
        });
    });
}

#[test]
fn a_phone_has_new_threads_start_with_what_was_last_selected() {
    run(async |cx| {
        let trek = open(cx);
        two_models(&trek, cx);
        let s = ask(&trek, cx, |reply| tr::HostRequest::Settings { reply }).await;
        assert_eq!(s.unwrap().last_selected, Some(false));
        let on = || tr::SettingsChange {
            last_selected: Some(true),
            ..Default::default()
        };
        // Not both: what's last selected, and one that's fixed.
        let both = tr::SettingsChange {
            default_effort: Some("low".into()),
            ..on()
        };
        let why = set(&trek, cx, both).await.unwrap_err();
        assert_eq!(why.code, tr::ErrorCode::BadRequest);
        assert!(!trek.read(cx, |ws, _| ws.settings.general.last_selected));

        assert_eq!(
            set(&trek, cx, on()).await.unwrap().last_selected,
            Some(true)
        );
        // A pick on a phone is one.
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let pick = tr::PrefsRequest {
            thread_id: id,
            model: Some("plain".into()),
            ..Default::default()
        };
        set_prefs(&trek, cx, pick).await.unwrap();
        let s = ask(&trek, cx, |reply| tr::HostRequest::Settings { reply }).await;
        assert_eq!(s.unwrap().default_model.as_deref(), Some("plain"));

        // Off, it stays at that; and naming one turns it off, as it always has.
        let off = tr::SettingsChange {
            last_selected: Some(false),
            ..Default::default()
        };
        let s = set(&trek, cx, off).await.unwrap();
        assert_eq!(
            (s.last_selected, s.default_model.as_deref()),
            (Some(false), Some("plain"))
        );
        set(&trek, cx, on()).await.unwrap();
        let named = tr::SettingsChange {
            default_model: Some("quick".into()),
            ..Default::default()
        };
        assert_eq!(
            set(&trek, cx, named).await.unwrap().last_selected,
            Some(false)
        );
    });
}
