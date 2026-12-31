//! Which model OpenCode runs on when nobody named one: the one the user chose for it in Trek, then
//! the default in their own OpenCode config, then a free one Trek has checked. Never a paid one by
//! itself, nor a free one whose terms nobody has read: with none of the three, the user is asked.
//!
//! A file of its own: these write OpenCode's config in the home folder a test run shares.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use trek_app::workspace::{Route, Scope};
use trek_core::catalog::ModelInfo;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::store::{Item, Thread};
use trek_core::{AgentId, Effort, HandHolding};
use trek_remote as tr;

/// First in OpenCode's list, and it costs money.
const PAID: &str = "opencode/gpt-5";
/// Costs money too: what the user has in their OpenCode config here.
const CONFIGURED: &str = "openai/gpt-6-astra";
/// What the user picked in Trek.
const PICKED: &str = "anthropic/claude-sonnet-5-6";
/// Free, and nobody has read its terms.
const UNREAD: &str = "opencode/deepseek-v5-free";
/// Free, and it may be trained on.
const TRAINS: &str = "opencode/big-pickle";
/// Free, and Trek has checked it.
const CHECKED: &str = "opencode/hy4-flash-free";

/// All OpenCode lists, the paid ones first.
const ALL: &[&str] = &[PAID, UNREAD, TRAINS, CONFIGURED, PICKED, CHECKED];
/// As `ALL`, on a computer with nothing Trek starts on by itself.
const NONE_CHECKED: &[&str] = &[PAID, UNREAD, TRAINS];

/// The user's own OpenCode config, for one test at a time. Gone when dropped.
struct OwnConfig {
    file: PathBuf,
    _turn: MutexGuard<'static, ()>,
}

impl OwnConfig {
    fn none() -> OwnConfig {
        static TURN: Mutex<()> = Mutex::new(());
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = trek_core::paths::home().join(".config").join("opencode");
        assert!(dir.starts_with(common::data_dir()), "never the user's own");
        std::fs::create_dir_all(&dir).unwrap();
        let own = OwnConfig {
            file: dir.join("opencode.json"),
            _turn: turn,
        };
        own.clear();
        own
    }

    fn names(&self, model: &str) {
        std::fs::write(&self.file, json!({ "model": model }).to_string()).unwrap();
    }

    fn clear(&self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

impl Drop for OwnConfig {
    fn drop(&mut self) {
        self.clear();
    }
}

/// OpenCode is on this computer, signed in, and lists `models`.
fn opencode_lists(trek: &Trek, cx: &mut TestAppContext, models: &[&str]) {
    let info = trek_agents::AcpInfo {
        models: (models.iter())
            .map(|id| ModelInfo::new(id, id, 0, &[]))
            .collect(),
        ..Default::default()
    };
    trek.update(cx, |ws, cx| {
        ws.agents = vec![DetectedAgent {
            agent: AgentId::OpenCode,
            name: "OpenCode".into(),
            path: Some("/nowhere/opencode".into()),
            version: None,
            availability: Availability::Ready,
            models: vec![],
            install_hint: None,
        }];
        ws.acp_info.insert(AgentId::OpenCode.key(), Ok(info));
        cx.notify();
    });
}

fn chose(trek: &Trek, cx: &mut TestAppContext, model: Option<&str>) {
    let model = model.map(str::to_string);
    trek.update(cx, |ws, _| ws.settings.general.opencode_model = model);
}

/// The thread `id` is now on `agent` and `model`.
fn is_on(trek: &Trek, cx: &mut TestAppContext, id: &str, agent: AgentId, model: &str) {
    let mut t = thread(trek, cx, id);
    (t.agent, t.model) = (agent, Some(model.to_string()));
    trek.update(cx, |ws, cx| {
        ws.store.save_thread(&t).unwrap();
        ws.reload(cx);
    });
}

fn thread(trek: &Trek, cx: &TestAppContext, id: &str) -> Thread {
    trek.read(cx, |ws, _| ws.thread(id).cloned()).unwrap()
}

/// Make a phone's request the way the server does and take the reply.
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

/// The phone moves a thread to OpenCode, naming `model` or none: the model it's on then.
fn phone_switches(trek: &Trek, cx: &mut TestAppContext, model: Option<&str>) -> Option<String> {
    let id = trek.quiet_thread(cx);
    ask(trek, cx, |reply| tr::HostRequest::SetPrefs {
        req: tr::PrefsRequest {
            thread_id: id.clone(),
            agent: Some(AgentId::OpenCode.key()),
            model: model.map(str::to_string),
            ..Default::default()
        },
        reply,
    })
    .unwrap();
    let t = thread(trek, cx, &id);
    assert_eq!(t.agent, AgentId::OpenCode);
    t.model
}

/// The model a phone is told OpenCode starts on.
fn phone_is_told(trek: &Trek, cx: &mut TestAppContext) -> Option<String> {
    let seen = ask(trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
    let opencode = (seen.agents.into_iter()).find(|a| a.key == AgentId::OpenCode.key());
    opencode.expect("OpenCode is offered").default_model
}

/// An agent hands work to OpenCode without naming a model: the model it's given.
fn sub_agent(trek: &Trek, cx: &mut TestAppContext) -> Result<Option<String>, String> {
    let parent = trek.quiet_thread(cx);
    let task = json!({ "title": "Look", "prompt": "Look around.", "agent": "opencode" });
    let child = trek.update(cx, |ws, cx| ws.delegate(&parent, &task, cx))?;
    Ok(thread(trek, cx, &child).model)
}

/// A new thread on OpenCode with no model picked, as a bot's or a phone's first message makes one.
fn new_thread(trek: &Trek, cx: &mut TestAppContext) -> Option<String> {
    let project = trek.project.clone();
    let id = trek.update(cx, |ws, cx| {
        let prefs = trek_app::workspace::Prefs {
            agent: AgentId::OpenCode,
            model: None,
            ..ws.draft_prefs.clone()
        };
        ws.make_thread(Some(project), prefs, "Look around", false, |_| {}, cx)
            .unwrap_or_else(|_| panic!("no thread"))
    });
    thread(trek, cx, &id).model
}

/// Every way in, in the order the model is looked for.
#[test]
fn a_model_nobody_named_is_the_users_choice_then_their_configs_then_a_checked_free_one() {
    let own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        opencode_lists(&trek, cx, ALL);
        let all_start_on = |cx: &mut TestAppContext, want: &str, why: &str| {
            let want = Some(want.to_string());
            assert_eq!(phone_switches(&trek, cx, None), want, "phone: {why}");
            assert_eq!(phone_is_told(&trek, cx), want, "phone's menu: {why}");
            assert_eq!(sub_agent(&trek, cx), Ok(want.clone()), "sub-agent: {why}");
            assert_eq!(new_thread(&trek, cx), want, "new thread: {why}");
        };

        all_start_on(cx, CHECKED, "nothing chosen anywhere");
        own.names(CONFIGURED);
        all_start_on(cx, CONFIGURED, "their OpenCode config names one");
        chose(&trek, cx, Some(PICKED));
        all_start_on(cx, PICKED, "they chose one in Trek");
        // A choice OpenCode doesn't offer any more gives way to the next, not to its first.
        chose(&trek, cx, Some("opencode/retired"));
        all_start_on(cx, CONFIGURED, "their choice is gone");
        own.names("openai/retired");
        all_start_on(cx, CHECKED, "their config's is gone too");
        // The model new threads start on, in Settings, is a choice for OpenCode when it's theirs.
        chose(&trek, cx, Some(CONFIGURED));
        trek.update(cx, |ws, _| {
            ws.settings.general.default_agent = AgentId::OpenCode.key();
            ws.settings.general.default_model = Some(PICKED.into());
        });
        all_start_on(cx, PICKED, "Settings' default");
    });
}

/// None of the three: nothing is started on a paid model or an unread free one. A sub-agent's
/// caller is told to ask the user, and a phone's thread is left without a model.
#[test]
fn with_nothing_to_start_on_the_user_is_asked_and_no_model_is_picked() {
    let own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        opencode_lists(&trek, cx, NONE_CHECKED);
        own.names("openai/not-listed");
        assert_eq!(phone_switches(&trek, cx, None), None);
        assert_eq!(phone_is_told(&trek, cx), None);
        assert_eq!(new_thread(&trek, cx), None);
        let before = trek.read(cx, |ws, _| ws.threads.len());
        let told = sub_agent(&trek, cx).unwrap_err();
        assert_eq!(told, trek_core::orchestrate::ASK_WHICH_MODEL);
        let after = trek.read(cx, |ws, _| ws.threads.len());
        assert_eq!(after, before + 1, "only the thread that asked");
        // Once they've chosen, that's what the next one runs on, paid or not.
        chose(&trek, cx, Some(PAID));
        assert_eq!(sub_agent(&trek, cx), Ok(Some(PAID.into())));
        assert_eq!(phone_switches(&trek, cx, None).as_deref(), Some(PAID));
    });
}

/// A sub-agent of a thread on OpenCode runs on that thread's model, whatever it is: it was named.
#[test]
fn a_sub_agent_of_opencodes_own_keeps_its_parents_model() {
    let _own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        opencode_lists(&trek, cx, ALL);
        let parent = trek.quiet_thread(cx);
        is_on(&trek, cx, &parent, AgentId::OpenCode, PAID);
        let task = json!({ "title": "Look", "prompt": "Look around." });
        let child = trek.update(cx, |ws, cx| ws.delegate(&parent, &task, cx));
        assert_eq!(
            thread(&trek, cx, &child.unwrap()).model.as_deref(),
            Some(PAID)
        );
    });
}

/// A model named from the phone is a choice for OpenCode: the next thread nobody names one for
/// runs on it. Another agent's model isn't.
#[test]
fn a_model_named_on_the_phone_is_remembered_for_opencode() {
    let _own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        opencode_lists(&trek, cx, ALL);
        let id = trek.quiet_thread(cx);
        ask(&trek, cx, |reply| tr::HostRequest::SetPrefs {
            req: tr::PrefsRequest {
                thread_id: id.clone(),
                model: Some("mock-deep".into()),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        let kept =
            |cx: &TestAppContext| trek.read(cx, |ws, _| ws.settings.general.opencode_model.clone());
        assert_eq!(kept(cx), None);
        assert_eq!(
            phone_switches(&trek, cx, Some(PICKED)).as_deref(),
            Some(PICKED)
        );
        assert_eq!(kept(cx).as_deref(), Some(PICKED));
        assert_eq!(phone_switches(&trek, cx, None).as_deref(), Some(PICKED));
        assert_eq!(sub_agent(&trek, cx), Ok(Some(PICKED.into())));
    });
}

/// What a phone fills in isn't the user's choice: the default it sends with a new thread, or the
/// first listed one an older phone sends when there's no default. What they pick there is, and so
/// is the model they set in the phone's settings.
#[test]
fn only_what_the_user_picked_on_the_phone_counts_as_their_choice() {
    let _own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        let kept =
            |cx: &TestAppContext| trek.read(cx, |ws, _| ws.settings.general.opencode_model.clone());
        let start = |cx: &mut TestAppContext, model: &str| {
            let project_id = trek.read(cx, |ws, _| ws.workspace_projects()[0].id.clone());
            let id = ask(&trek, cx, |reply| tr::HostRequest::NewThread {
                req: tr::NewThreadRequest {
                    project_id,
                    agent: AgentId::OpenCode.key(),
                    model: Some(model.into()),
                    text: "Look around".into(),
                    worktree: false,
                    effort: None,
                    access: None,
                    plan: false,
                    fast: false,
                    images: vec![],
                    files: vec![],
                    study: None,
                },
                reply,
            })
            .unwrap();
            assert_eq!(thread(&trek, cx, &id).model.as_deref(), Some(model));
        };
        opencode_lists(&trek, cx, NONE_CHECKED);
        assert_eq!(phone_switches(&trek, cx, Some(PAID)).as_deref(), Some(PAID));
        assert_eq!(kept(cx), None, "the first listed, filled in");
        opencode_lists(&trek, cx, ALL);
        start(cx, CHECKED);
        assert_eq!(kept(cx), None, "the default, filled in");
        start(cx, PICKED);
        assert_eq!(kept(cx).as_deref(), Some(PICKED));

        trek.update(cx, |ws, _| {
            ws.settings.general.default_agent = AgentId::OpenCode.key();
        });
        ask(&trek, cx, |reply| tr::HostRequest::SetSettings {
            change: tr::SettingsChange {
                default_model: Some(CONFIGURED.into()),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        assert_eq!(kept(cx).as_deref(), Some(CONFIGURED));
    });
}

/// A thread put back on its agent's default (a bot set to "Its default model") goes on the model
/// that is, rather than staying on the paid one it had while it shows another.
#[test]
fn back_on_the_default_a_thread_is_given_that_model() {
    let _own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        opencode_lists(&trek, cx, ALL);
        let id = trek.quiet_thread(cx);
        let back = |cx: &mut TestAppContext| {
            is_on(&trek, cx, &id, AgentId::OpenCode, PAID);
            let scope = Scope::Thread(id.clone());
            trek.update(cx, |ws, cx| {
                let mut prefs = ws.prefs_in(&scope);
                prefs.model = None;
                ws.set_prefs_in(&scope, prefs, cx);
            });
            thread(&trek, cx, &id).model
        };
        assert_eq!(back(cx).as_deref(), Some(CHECKED));
        opencode_lists(&trek, cx, NONE_CHECKED);
        assert_eq!(back(cx), None);
    });
}

/// A new thread's model stays unnamed until it starts, whatever else is set for it: it may go to
/// another machine, where this one's default (a paid one, say) would pass for the user's pick.
#[test]
fn a_draft_nobody_named_a_model_for_carries_none_to_another_machine() {
    let own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        opencode_lists(&trek, cx, ALL);
        own.names(CONFIGURED);
        let set = |cx: &mut TestAppContext, model: Option<&str>| {
            trek.update(cx, |ws, cx| {
                ws.navigate(
                    Route::Draft {
                        project: Some(trek.project.clone()),
                    },
                    cx,
                );
                let mut prefs = ws.prefs_in(&Scope::Main);
                (prefs.agent, prefs.model) = (AgentId::OpenCode, model.map(str::to_string));
                prefs.effort = Effort::High;
                ws.set_prefs_in(&Scope::Main, prefs, cx);
                ws.prefs_in(&Scope::Main).model
            })
        };
        assert_eq!(set(cx, None), None);
        assert_eq!(new_thread(&trek, cx).as_deref(), Some(CONFIGURED));
        assert_eq!(set(cx, Some(PICKED)).as_deref(), Some(PICKED));
    });
}

/// Another computer's agent that sends work to OpenCode here is told to ask the user too, when
/// there's nothing to start on, and nothing is started.
#[test]
fn another_computers_agent_is_told_to_ask_as_well() {
    let _own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| ws.settings.mobile.agent_threads = true);
        let start = |cx: &mut TestAppContext| {
            let req = tr::AgentThreadRequest {
                thread: tr::NewThreadRequest {
                    project_id: String::new(),
                    agent: AgentId::OpenCode.key(),
                    model: None,
                    text: "Look around".into(),
                    worktree: false,
                    effort: None,
                    access: None,
                    plan: false,
                    fast: false,
                    images: vec![],
                    files: vec![],
                    study: None,
                },
                title: None,
                from: tr::AgentFrom::default(),
                rules: vec![],
            };
            trek.update(cx, |ws, cx| ws.agent_thread_from_machine(req, None, cx))
        };
        opencode_lists(&trek, cx, NONE_CHECKED);
        let before = trek.read(cx, |ws, _| ws.threads.len());
        let told = start(cx).unwrap_err();
        assert_eq!(told.message, trek_core::orchestrate::ASK_WHICH_MODEL);
        assert_eq!(trek.read(cx, |ws, _| ws.threads.len()), before);
        opencode_lists(&trek, cx, ALL);
        let id = start(cx).unwrap();
        assert_eq!(thread(&trek, cx, &id).model.as_deref(), Some(CHECKED));
    });
}

/// An arena Trek fills by itself takes of OpenCode's models only the one it starts on, and those
/// the user picked for it.
#[test]
fn an_arena_never_adds_opencodes_other_models_by_itself() {
    use trek_core::orchestrate::Consultant;
    let _own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        let of_opencode = |cx: &TestAppContext, picked: &[Consultant]| {
            trek.read(cx, |ws, _| {
                trek_app::composer::arena_own_picks(ws, picked)
                    .into_iter()
                    .filter(|(a, _)| *a == AgentId::OpenCode)
                    .map(|(_, m)| m.id)
                    .collect::<Vec<_>>()
            })
        };
        opencode_lists(&trek, cx, NONE_CHECKED);
        assert!(of_opencode(cx, &[]).is_empty());
        opencode_lists(&trek, cx, ALL);
        assert_eq!(of_opencode(cx, &[]), [CHECKED]);
        let picked = Consultant {
            agent: AgentId::OpenCode,
            model: PAID.into(),
            effort: Effort::Medium,
        };
        let mut with = of_opencode(cx, &[picked]);
        with.sort();
        assert_eq!(with, [PAID, CHECKED]);
    });
}

/// The thread whose message wasn't sent says so, and offers the free models there are.
#[test]
fn a_message_that_had_no_model_to_go_to_offers_a_choice() {
    let _own = OwnConfig::none();
    run(async |cx| {
        let trek = open(cx);
        opencode_lists(&trek, cx, NONE_CHECKED);
        let said = trek_i18n::said!("error-no-model-to-start-on");
        assert!(trek_agents::opencode_free::nothing_to_start_on(&said));
        let id = trek.update(cx, |ws, cx| {
            let project = Some(trek.project.as_path());
            let t = (ws.store)
                .create_thread(
                    project,
                    AgentId::OpenCode,
                    None,
                    Effort::Medium,
                    HandHolding::Auto,
                )
                .unwrap();
            let items = vec![
                Item::User {
                    text: "Look around".into(),
                    images: vec![],
                    at: None,
                    resume: None,
                    aside: false,
                },
                Item::Error { text: said.clone() },
            ];
            common::store_items(&ws.store, &t.id, items);
            ws.reload(cx);
            ws.navigate(Route::Thread(t.id.clone()), cx);
            t.id
        });
        trek.wait(cx, "the thread's history", |ws| {
            ws.live.get(&id).is_some_and(|l| l.items.len() == 2)
        })
        .await;
        trek.render(cx);
        assert!(trek.visible(cx, ("free-another", 1usize)));
        // With a model named since, there's nothing left to ask.
        is_on(&trek, cx, &id, AgentId::OpenCode, PICKED);
        trek.render(cx);
        assert!(!trek.visible(cx, ("free-another", 1usize)));
    });
}
