//! Trek goes by what it wrote itself (docs/ground-worker.md, "What Trek checks its own files
//! by"): what something else puts in its files of who may say yes and what a bot may do waits for
//! the owner, whatever it is, and a first run and an ordinary one ask nothing.

mod common;

use common::{Trek, run};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::desk::stand_in_mail;
use trek_app::workspace::seals::Waits;
use trek_app::workspace::{ForkAt, Workspace};
use trek_core::bots::access::{Access, Grant};
use trek_core::bots::events::{On, Watch};
use trek_core::bots::store::{self, Bot};
use trek_core::bots::{Platform, group};
use trek_core::keychain::Lookup;
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};
use trek_core::seal::{Doubt, Seals, Standing, Vault, facts};
use trek_core::settings::{McpServerConfig, OtherThreads, Settings};
use trek_core::staff::bus::Member;
use trek_core::store::{Store, now_ms};
use trek_core::{AgentId, Effort, HandHolding};

/// The credential store, which can be locked.
struct Locks {
    kept: Arc<dyn Vault>,
    locked: AtomicBool,
}

impl Vault for Locks {
    fn read(&self, account: &str) -> Lookup {
        match self.locked.load(Ordering::Relaxed) {
            true => Lookup::Locked,
            false => self.kept.read(account),
        }
    }
    fn unlock(&self, account: &str) -> Lookup {
        self.read(account)
    }
    fn replace(&self, account: &str, value: &str) -> anyhow::Result<()> {
        self.kept.replace(account, value)
    }
    fn delete(&self, account: &str) {
        self.kept.delete(account);
    }
}

fn file(name: &str) -> PathBuf {
    trek_core::paths::data_dir().join(name)
}

/// Trek starting on what's there.
fn start(cx: &mut TestAppContext, db: &Store) -> Entity<Workspace> {
    let (db, settings) = (db.clone(), Settings::load());
    cx.new(|cx| {
        let mut ws = Workspace::with(db, settings, cx);
        ws.mock_agent = true;
        ws.seal_now(Seals::here(), cx);
        ws.bots_ensure(cx);
        ws
    })
}

/// And quitting.
fn quit(ws: Entity<Workspace>, cx: &mut TestAppContext) {
    ws.update(cx, |ws, _| ws.seal_flush());
}

fn standing(ws: &Entity<Workspace>, cx: &TestAppContext) -> Standing {
    ws.read_with(cx, |ws, _| ws.seals().unwrap().standing())
}

fn waits(ws: &Entity<Workspace>, cx: &TestAppContext) -> Vec<Waits> {
    ws.read_with(cx, |ws, _| {
        let waits = ws.seal_waits();
        assert_eq!(ws.seal_waiting(), !waits.is_empty());
        waits
    })
}

/// A bot the owner made, and a phone they paired, by a Trek that then quit. The bot's id.
fn set_up(cx: &mut TestAppContext, db: &Store) -> String {
    common::settings().save().unwrap();
    phones(&["mine"]);
    let ws = start(cx, db);
    let id = ws.update(cx, |ws, cx| {
        ws.bot_add_trek(
            NewTrekBot {
                name: "Wren".into(),
                agent: Some(common::mock()),
                ..Default::default()
            },
            cx,
        )
        .expect("a bot")
    });
    quit(ws, cx);
    id
}

/// What's in the devices file.
fn phones(ids: &[&str]) {
    let devices: Vec<_> = ids
        .iter()
        .map(|id| {
            json!({"device_id": id, "name": id, "paired_at": 1,
                   "token_sha256": trek_remote::pairing::hash_token(&format!("{id}-token"))})
        })
        .collect();
    std::fs::create_dir_all(file("mobile")).unwrap();
    std::fs::write(
        file("mobile/devices.json"),
        json!({ "devices": devices }).to_string(),
    )
    .unwrap();
}

fn paired(ws: &Entity<Workspace>, cx: &TestAppContext) -> (Vec<String>, Vec<String>) {
    let ids = |d: Vec<trek_remote::DeviceInfo>| d.into_iter().map(|d| d.device_id).collect();
    ws.read_with(cx, |ws, _| {
        (ids(ws.paired_devices()), ids(ws.held_phones()))
    })
}

/// Change the bots' file, as a program that can write it does.
fn tamper(change: impl FnOnce(&mut Vec<Bot>)) {
    let mut bots = store::load();
    change(&mut bots);
    store::save(&bots).unwrap();
}

fn access(ws: &Entity<Workspace>, id: &str, cx: &TestAppContext) -> Access {
    ws.read_with(cx, |ws, _| {
        let bot = ws.bot(id).expect("the bot");
        bot.trek.as_ref().unwrap().access.clone().unwrap()
    })
}

fn bolder(b: &mut Bot) {
    let t = b.trek.as_mut().unwrap();
    let a = t.access.get_or_insert_default();
    a.level = HandHolding::Auto;
    a.connections.push(Grant::Connection("trek-phone".into()));
}

#[test]
fn an_update_keeps_everything_and_asks_nothing() {
    run(async |cx| {
        // What a Trek from before there was a list left.
        let mut s = common::settings();
        s.permissions.full_access_unlocked = true;
        s.permissions.rules = vec![PermissionRule::new(
            RuleKind::Command,
            "git push*",
            RuleAction::Allow,
        )];
        s.save().unwrap();
        phones(&["mine", "tablet"]);
        let mut bot = Bot::new(Platform::Trek, "Wren");
        bolder(&mut bot);
        store::save(&[bot.clone()]).unwrap();
        let db = Store::in_memory().unwrap();
        let thread = db
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::default(),
                HandHolding::FullAccess,
            )
            .unwrap();

        for launch in ["the first", "the next"] {
            let ws = start(cx, &db);
            assert!(waits(&ws, cx).is_empty(), "{launch}");
            assert_eq!(access(&ws, &bot.id, cx).level, HandHolding::Auto);
            assert_eq!(paired(&ws, cx).0, ["mine", "tablet"], "{launch}");
            ws.read_with(cx, |ws, _| {
                assert_eq!(ws.settings.permissions, s.permissions);
                assert_eq!(
                    ws.thread(&thread.id).unwrap().hand_holding,
                    HandHolding::FullAccess
                );
            });
            quit(ws.clone(), cx);
            assert_eq!(standing(&ws, cx), Standing::Kept, "{launch}");
        }
    });
}

/// The files as 0.4.81 and 0.4.82-beta.2 wrote them, whole.
#[test]
fn files_from_the_last_releases_come_through_whole() {
    let bots = |beta: bool| {
        let mut wren = json!({
            "id": "b-wren", "platform": "trek", "name": "Wren", "detail": "Ready", "config": {},
            "paused": false, "created": 5,
            "trek": {
                "role": "Writer", "instructions": "Write plainly", "agent": "claude-code",
                "routine": "The week's notes", "last_run": 9, "threads": ["t-1", "t-2"],
                "lead": true,
                "access": {
                    "level": "auto",
                    "connections": ["trek-browser", "mail", {"kind": "gmail"}],
                    "rules": [{"kind": "command", "pattern": "git *", "action": "allow"}],
                },
            },
        });
        if beta {
            wren["trek"]["others"] = json!(["t-2"]);
            wren["trek"]["access"]["connections"] = json!(["trek-phone", "trek-apple"]);
        }
        // One from before bots had access of their own, and a chat app's: paired, and not yet.
        json!({"bots": [
            wren,
            {"id": "b-old", "platform": "trek", "name": "Old", "detail": "", "config": {},
             "paused": true, "created": 2, "trek": {"role": "", "instructions": "", "routine": "",
             "threads": []}},
            {"id": "b-tg", "platform": "telegram", "name": "Post", "detail": "@post", "config": {},
             "paused": false, "created": 3, "cursor": "77",
             "link": {"answers": "b-wren", "people": [{"user": "7", "name": "Ada", "at": 1}],
             "threads": {"7": "t-2"}, "approve": false}},
            {"id": "b-tg2", "platform": "telegram", "name": "New", "detail": "", "config": {},
             "paused": false, "created": 4},
        ]})
    };
    for beta in [false, true] {
        run(async |cx| {
            let mut s = common::settings();
            s.general.hand_holding = HandHolding::Auto;
            s.general.resume_interrupted = true;
            s.mobile.session_approvals = true;
            s.save().unwrap();
            phones(&["mine", "tablet"]);
            std::fs::create_dir_all(file("bots")).unwrap();
            std::fs::write(file("bots/bots.json"), bots(beta).to_string()).unwrap();
            std::fs::write(
                file("bots/groups.json"),
                json!({"groups": [{"id": "g-1", "name": "Desk", "members": ["b-wren", "b-old"],
                       "lead": "b-wren", "threads": {"b-wren": "t-9"}, "created": 1}]})
                .to_string(),
            )
            .unwrap();
            let was = store::load();
            assert_eq!(was.len(), 4, "the sample reads");
            assert_eq!(group::load().len(), 1);
            let db = Store::in_memory().unwrap();
            for launch in 1..=3 {
                let ws = start(cx, &db);
                assert!(
                    waits(&ws, cx).is_empty(),
                    "launch {launch}: {:?}",
                    waits(&ws, cx)
                );
                ws.read_with(cx, |ws, _| {
                    assert_eq!(ws.bots.bots.len(), 4);
                    let wren = ws.bot("b-wren").unwrap();
                    assert_eq!(
                        wren.trek, was[0].trek,
                        "its access, level, rules and threads"
                    );
                    assert_eq!(ws.bot("b-tg").unwrap().link, was[2].link);
                    assert!(ws.bot("b-old").unwrap().paused);
                    assert_eq!(ws.bots.groups.len(), 1);
                    assert_eq!(ws.bots.groups, group::load());
                    assert_eq!(ws.settings.permissions, s.permissions);
                    assert_eq!(ws.settings.general, s.general);
                    assert_eq!(ws.settings.mobile, s.mobile);
                });
                assert_eq!(paired(&ws, cx).0, ["mine", "tablet"]);
                quit(ws, cx);
                assert_eq!(store::load()[0].trek, was[0].trek, "and in its file");
            }
        });
    }
}

#[test]
fn a_bot_made_bolder_in_its_file_runs_as_the_owner_left_it() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        tamper(|bots| bolder(&mut bots[0]));
        let ws = start(cx, &db);
        assert_eq!(access(&ws, &id, cx), Access::safe());
        let [Waits::Changed(theirs)] = &waits(&ws, cx)[..] else {
            panic!("{:?}", waits(&ws, cx));
        };
        assert_eq!(theirs.id, id);
        // Trek saving its bots neither takes the change nor loses it: it's asked again.
        ws.update(cx, |ws, cx| ws.bot_memory_pin(&id, "", false, cx));
        quit(ws, cx);
        let ws = start(cx, &db);
        let asked = waits(&ws, cx);
        assert_eq!(asked.len(), 1);

        // Undone, the file is the owner's again.
        ws.update(cx, |ws, cx| ws.seal_drop(&asked[0], cx));
        quit(ws, cx);
        assert_eq!(
            store::load()[0].trek.as_ref().unwrap().access,
            Some(Access::safe())
        );
        // Kept, it's theirs to have.
        tamper(|bots| bolder(&mut bots[0]));
        let ws = start(cx, &db);
        let asked = waits(&ws, cx);
        ws.update(cx, |ws, cx| ws.seal_keep(&asked[0], cx));
        assert_eq!(access(&ws, &id, cx).level, HandHolding::Auto);
        quit(ws, cx);
        let ws = start(cx, &db);
        assert!(waits(&ws, cx).is_empty());
        assert_eq!(access(&ws, &id, cx).level, HandHolding::Auto);
    });
}

/// An inbox Trek reads by itself counts as asked for only where the owner turned that on: not for a
/// switch set in the file, not before the list has been looked at, and not in a second Trek.
#[test]
fn an_inbox_switched_on_in_the_file_isnt_read_until_the_owner_says() {
    struct Mail;
    impl Drop for Mail {
        fn drop(&mut self) {
            stand_in_mail(None);
        }
    }
    let asked = Arc::new(AtomicUsize::new(0));
    let _mail = Mail;
    let count = asked.clone();
    stand_in_mail(Some(Arc::new(move |_, _| {
        count.fetch_add(1, Ordering::Relaxed);
        Ok(json!({ "structuredContent": { "threads": [] } }))
    })));
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        let mut s = Settings::load();
        let gmail = "https://gmailmcp.googleapis.com/mcp/v1";
        let mut server = McpServerConfig::http("gmail", gmail, vec![]);
        server.signed_in = true;
        s.tools.mcp_servers = vec![server];
        s.save().unwrap();
        // The owner gave it the inbox, to use when they ask.
        let ws = start(cx, &db);
        ws.update(cx, |ws, cx| {
            let mut access = Access::safe();
            access.set("gmail", true);
            ws.bot_set_access(&id, access, cx);
        });
        quit(ws, cx);
        // The watch looks, and whatever it asked has been answered.
        async fn look(ws: &Entity<Workspace>, cx: &mut TestAppContext, hours: i64) {
            ws.update(cx, |ws, cx| {
                ws.events_tick(now_ms() + hours * 60 * 60 * 1000, cx)
            });
            for _ in 0..2000 {
                cx.run_until_parked();
                if !ws.read_with(cx, |ws, _| ws.events_reading()) {
                    return;
                }
                let wait = std::time::Duration::from_millis(5);
                cx.background_executor.timer(wait).await;
            }
            panic!("still reading");
        }
        let asks = || asked.load(Ordering::Relaxed);

        tamper(|bots| {
            let t = bots[0].trek.as_mut().unwrap();
            let w = Watch {
                on: true,
                mailbox: Some("gmail".into()),
                people: vec!["eve@example.com".into()],
                from: 1,
                ..Default::default()
            };
            (t.events.get_or_insert_default().watches).insert(On::Email, w);
        });
        // Before the list has been looked at.
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), Settings::load(), cx);
            ws.mock_agent = true;
            ws.seal_with(Seals::here(), cx);
            ws.bots_ensure(cx);
            ws.events_tick(now_ms(), cx);
            assert!(!ws.events_reading());
            ws
        });
        cx.run_until_parked();
        // And once it has: the bot goes on as it was.
        look(&ws, cx, 1).await;
        assert_eq!(asks(), 0);
        let waiting = waits(&ws, cx);
        let [Waits::Changed(theirs)] = &waiting[..] else {
            panic!("{waiting:?}");
        };
        ws.read_with(cx, |ws, _| {
            assert!(!ws.bot_events(&id).watch(On::Email).on);
            let says = facts::bot_changes(ws.bot(&id).unwrap(), theirs);
            assert!(
                says[0].contains("from eve@example.com comes to gmail"),
                "{says:?}"
            );
        });

        ws.update(cx, |ws, cx| ws.seal_keep(&waiting[0], cx));
        look(&ws, cx, 2).await;
        assert_eq!(asks(), 1, "it's the owner's now");
        quit(ws, cx);

        // A second Trek on the folder, whatever is switched there.
        let ws = start(cx, &db);
        ws.update(cx, |ws, cx| {
            ws.come_second();
            ws.bot_event_switch(&id, On::Email, false, cx);
            ws.bot_event_switch(&id, On::Email, true, cx);
            assert!(ws.events_held(&id).unwrap().contains("other Trek"));
        });
        look(&ws, cx, 3).await;
        assert_eq!(asks(), 1);
    });
}

/// What has to be on disk before it goes on (a fork of a thread an event started) is saved as
/// everything is: with the bots that wait, and on the list.
#[test]
fn a_fork_of_an_events_thread_keeps_what_waits_and_is_on_the_list() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        let thread = db
            .create_thread(
                None,
                common::mock(),
                None,
                Effort::default(),
                HandHolding::Supervised,
            )
            .unwrap();
        let ws = start(cx, &db);
        ws.update(cx, |ws, cx| {
            let t = ws.bots.bots[0].trek.as_mut().unwrap();
            t.threads.push(thread.id.clone());
            (t.events.get_or_insert_default().threads).push(thread.id.clone());
            ws.bot_events_most(&id, 2, cx);
        });
        quit(ws, cx);
        tamper(|bots| bots.push(Bot::new(Platform::Trek, "Mallory")));
        let ws = start(cx, &db);
        assert_eq!(waits(&ws, cx).len(), 1);
        let fork = ws.update(cx, |ws, cx| {
            ws.ensure_loaded(&thread.id, cx);
            (ws.fork_quietly(&thread.id, &ForkAt::End, cx))
                .expect("a fork")
                .0
        });
        let names: Vec<String> = store::load().into_iter().map(|b| b.name).collect();
        assert_eq!(names, ["Wren", "Mallory"]);
        quit(ws, cx);
        let ws = start(cx, &db);
        assert_eq!(waits(&ws, cx).len(), 1, "only the planted one");
        ws.read_with(cx, |ws, _| {
            assert!(ws.bot_events(&id).threads.contains(&fork));
        });
        quit(ws, cx);
    });
}

/// Work an event started while an edit of its bot waits stays the bot's, and held: over a restart,
/// and once the owner lets the edit in.
#[test]
fn a_thread_started_while_an_edit_waits_stays_the_bots() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        tamper(|bots| bolder(&mut bots[0]));
        let ws = start(cx, &db);
        ws.update(cx, |ws, cx| {
            let t = ws.bots.bots[0].trek.as_mut().unwrap();
            t.threads.push("by-an-event".into());
            (t.events.get_or_insert_default().threads).push("by-an-event".into());
            ws.bot_events_most(&id, 2, cx);
        });
        quit(ws, cx);
        let kept = store::load().remove(0).trek.unwrap();
        assert!(kept.threads.contains(&"by-an-event".to_string()));
        assert_eq!(kept.events.unwrap().threads, ["by-an-event"]);

        let ws = start(cx, &db);
        let asked = waits(&ws, cx);
        assert_eq!(asked.len(), 1, "the edit still waits");
        // Nor is anything started: what it started on couldn't be kept in the file.
        let held = |cx: &TestAppContext| ws.read_with(cx, |ws, _| ws.events_held(&id));
        assert!(held(cx).expect("a reason").contains("outside Trek"));
        ws.update(cx, |ws, cx| ws.seal_keep(&asked[0], cx));
        assert_eq!(held(cx), None);
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.bot_events(&id).threads, ["by-an-event"]);
            let held = ws.thread_bot("by-an-event").expect("the bot's");
            assert_eq!(held.access.level(), HandHolding::Supervised);
        });
        assert_eq!(access(&ws, &id, cx).level, HandHolding::Auto);
        quit(ws, cx);
    });
}

#[test]
fn a_planted_bot_and_phone_do_nothing_until_the_owner_says() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        let mut theirs = Bot::new(Platform::Trek, "Mallory");
        bolder(&mut theirs);
        theirs.trek.as_mut().unwrap().threads = vec!["a-thread".into()];
        tamper(|bots| bots.push(theirs.clone()));
        phones(&["mine", "theirs"]);
        let ws = start(cx, &db);
        ws.read_with(cx, |ws, _| {
            assert!(ws.bot(&id).is_some(), "the owner's goes on");
            assert!(ws.bot(&theirs.id).is_none());
            // Its thread isn't an ordinary one either, which would have the owner's connections.
            let held = ws.thread_bot("a-thread").expect("a bot's");
            assert_eq!(held.access, Access::safe());
            assert!(held.reads_only);
        });
        assert_eq!(
            paired(&ws, cx),
            (vec!["mine".into()], vec!["theirs".into()])
        );
        let asked = waits(&ws, cx);
        assert_eq!(asked.len(), 2, "{asked:?}");

        for w in &asked {
            ws.update(cx, |ws, cx| ws.seal_drop(w, cx));
        }
        quit(ws, cx);
        assert_eq!(store::load().len(), 1);
        let ws = start(cx, &db);
        assert!(waits(&ws, cx).is_empty());
        assert_eq!(paired(&ws, cx), (vec!["mine".into()], vec![]));
    });
}

#[test]
fn an_unpaired_phone_doesnt_come_back_with_an_old_file() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        let old = std::fs::read(file("mobile/devices.json")).unwrap();
        let ws = start(cx, &db);
        ws.update(cx, |ws, cx| ws.revoke_device("mine", cx));
        quit(ws, cx);
        std::fs::write(file("mobile/devices.json"), old).unwrap();
        let ws = start(cx, &db);
        assert_eq!(paired(&ws, cx), (vec![], vec!["mine".into()]));
    });
}

#[test]
fn a_deleted_seal_isnt_a_first_run_and_nothing_is_lost() {
    run(async |cx| {
        for gone in [
            &["seal-stand-in.json"][..],
            &["sealed.json", "sealed-copy.json"],
            &["seal-stand-in.json", "sealed-copy.json"],
        ] {
            let db = Store::in_memory().unwrap();
            let id = set_up(cx, &db);
            tamper(|bots| bolder(&mut bots[0]));
            for f in gone {
                std::fs::remove_file(file(f)).unwrap();
            }
            let ws = start(cx, &db);
            ws.read_with(cx, |ws, _| {
                assert_eq!(ws.seal_doubt(), Some(Doubt::Gone), "{gone:?}");
                assert!(ws.bots.bots.is_empty(), "{gone:?}");
            });
            assert_eq!(paired(&ws, cx), (vec![], vec!["mine".into()]));
            assert_eq!(waits(&ws, cx).len(), 2, "{gone:?}");
            quit(ws, cx);
            assert_eq!(store::load().len(), 1, "still in its file");

            // The owner says they're theirs, and that's that.
            let ws = start(cx, &db);
            ws.update(cx, |ws, cx| ws.seal_keep_all(cx));
            assert!(waits(&ws, cx).is_empty());
            assert!(ws.read_with(cx, |ws, _| ws.bot(&id).is_some()));
            assert_eq!(paired(&ws, cx).0, ["mine"]);
            quit(ws, cx);
            let ws = start(cx, &db);
            assert!(waits(&ws, cx).is_empty(), "{gone:?}");
            assert_eq!(standing(&ws, cx), Standing::Kept);
            quit(ws, cx);
            for f in ["bots", "mobile"] {
                std::fs::remove_dir_all(file(f)).unwrap();
            }
            for f in ["seal-stand-in.json", "sealed.json", "sealed-copy.json"] {
                std::fs::remove_file(file(f)).unwrap();
            }
        }
    });
}

#[test]
fn what_the_owner_answers_first_is_kept_and_the_rest_goes_on_waiting() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        std::fs::remove_file(file("seal-stand-in.json")).unwrap();
        let ws = start(cx, &db);
        let asked = waits(&ws, cx);
        let bot = asked.iter().find(|w| matches!(w, Waits::Bot(_))).unwrap();
        ws.update(cx, |ws, cx| ws.seal_keep(bot, cx));
        quit(ws, cx);
        let ws = start(cx, &db);
        assert!(matches!(&waits(&ws, cx)[..], [Waits::Phone(_)]));
        assert_eq!(standing(&ws, cx), Standing::Kept);
    });
}

#[test]
fn a_bot_taken_out_of_the_file_is_back() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        tamper(|bots| bots.clear());
        let ws = start(cx, &db);
        assert!(ws.read_with(cx, |ws, _| ws.bot(&id).is_some()));
        assert_eq!(waits(&ws, cx), [Waits::Back(vec!["Wren".into()])]);
        // One the owner removes stays removed.
        ws.update(cx, |ws, cx| ws.bot_remove(&id, cx));
        quit(ws, cx);
        let ws = start(cx, &db);
        assert!(ws.read_with(cx, |ws, _| ws.bots.bots.is_empty()));
        assert!(waits(&ws, cx).is_empty());
    });
}

#[test]
fn rules_and_levels_put_in_the_settings_arent_in_force() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        let mine = Settings::load();
        let mut theirs = mine.clone();
        theirs.permissions.rules.push(PermissionRule::new(
            RuleKind::Command,
            "*",
            RuleAction::Allow,
        ));
        theirs.mobile.session_approvals = true;
        theirs.general.hand_holding = HandHolding::FullAccess;
        theirs.permissions.other_threads = OtherThreads::All;
        theirs.save().unwrap();
        let ws = start(cx, &db);
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.settings.permissions, mine.permissions);
            assert!(!ws.settings.mobile.session_approvals);
            assert_eq!(ws.draft_prefs.hand_holding, mine.general.hand_holding);
        });
        let asked = waits(&ws, cx);
        let [Waits::Permissions(lines)] = &asked[..] else {
            panic!("{asked:?}");
        };
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(
            lines.iter().any(|l| l.ends_with("those of all projects")),
            "{lines:?}"
        );
        // Another setting saved meanwhile leaves the file's as they were.
        ws.update(cx, |ws, cx| {
            ws.settings.general.ask_recap = !ws.settings.general.ask_recap;
            ws.save_settings(cx);
        });
        assert_eq!(Settings::load().permissions, theirs.permissions);
        ws.update(cx, |ws, cx| ws.seal_drop(&asked[0], cx));
        quit(ws, cx);
        assert_eq!(Settings::load().permissions, mine.permissions);
        assert!(waits(&start(cx, &db), cx).is_empty());
    });
}

/// The list is from a Trek that had no setting for the threads agents reach besides their own, so it
/// counts as Off: Off in the file asks nothing and is on the list from then on, and more than that
/// isn't in force until the owner says, however often Trek starts.
#[test]
fn other_threads_a_list_says_nothing_of_are_off_until_the_owner_says() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        for (file, keep) in [
            (OtherThreads::Off, None),
            (OtherThreads::Project, Some(false)),
            (OtherThreads::All, Some(false)),
            (OtherThreads::Project, Some(true)),
            (OtherThreads::All, Some(true)),
        ] {
            set_up(cx, &db);
            let ws = start(cx, &db);
            let seals = ws.read_with(cx, |ws, _| ws.seals().unwrap());
            quit(ws, cx);
            let mut old = seals.record();
            old.permissions.other_threads = None;
            seals.settle(old);
            seals.flush(std::time::Duration::from_secs(5));
            let mut s = Settings::load();
            s.permissions.other_threads = file;
            s.save().unwrap();
            let reach = |ws: &Entity<Workspace>, cx: &TestAppContext| {
                ws.read_with(cx, |ws, _| {
                    let listed = ws.seals().unwrap().record().permissions.other_threads;
                    (ws.settings.permissions.other_threads, listed)
                })
            };
            let off = (OtherThreads::Off, Some(OtherThreads::Off));
            if let Some(keep) = keep {
                for launch in ["the first", "the next"] {
                    let ws = start(cx, &db);
                    let asked = waits(&ws, cx);
                    let [Waits::Permissions(lines)] = &asked[..] else {
                        panic!("{launch}: {asked:?}");
                    };
                    assert_eq!(lines.len(), 1, "{launch}: {lines:?}");
                    assert_eq!(reach(&ws, cx), off, "{launch}");
                    if launch == "the next" {
                        ws.update(cx, |ws, cx| match keep {
                            true => ws.seal_keep(&asked[0], cx),
                            false => ws.seal_drop(&asked[0], cx),
                        });
                    }
                    quit(ws, cx);
                }
            }
            let now = match keep {
                Some(true) => (file, Some(file)),
                _ => off,
            };
            for _ in 0..2 {
                let ws = start(cx, &db);
                assert!(waits(&ws, cx).is_empty(), "{file:?}: {:?}", waits(&ws, cx));
                assert_eq!(reach(&ws, cx), now, "{file:?} {keep:?}");
                quit(ws, cx);
                assert_eq!(Settings::load().permissions.other_threads, now.0);
            }
        }
    });
}

#[test]
fn settings_saved_while_trek_starts_dont_vouch_for_whats_in_the_file() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        let mine = Settings::load();
        let allow = |what: &str| PermissionRule::new(RuleKind::Command, what, RuleAction::Allow);
        let mut theirs = mine.clone();
        theirs.permissions.rules.push(allow("*"));
        theirs.general.hand_holding = HandHolding::FullAccess;
        theirs.save().unwrap();
        let settings = Settings::load();
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), settings, cx);
            ws.seal_with(Seals::here(), cx);
            assert_eq!(
                ws.settings.general.hand_holding,
                HandHolding::AutoAcceptEdits
            );
            assert!(
                ws.settings.permissions.rules.is_empty(),
                "nothing lets through yet"
            );
            // Trek saves something of its own, and the owner adds a rule, all before the look.
            ws.save_settings(cx);
            ws.settings.permissions.rules.push(allow("git status"));
            ws.save_settings(cx);
            ws
        });
        cx.run_until_parked();
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.settings.permissions.rules, [allow("git status")]);
            assert_eq!(ws.settings.general.hand_holding, mine.general.hand_holding);
        });
        let asked = waits(&ws, cx);
        let [Waits::Permissions(lines)] = &asked[..] else {
            panic!("{asked:?}");
        };
        assert_eq!(lines.len(), 2, "not the owner's own: {lines:?}");
        quit(ws, cx);
        let ws = start(cx, &db);
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.settings.permissions.rules, [allow("git status")]);
        });
        assert_eq!(waits(&ws, cx), asked);
    });
}

#[test]
fn settings_changed_while_the_store_is_locked_stay_changed() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let allow = |what: &str| PermissionRule::new(RuleKind::Command, what, RuleAction::Allow);
        let mut s = common::settings();
        s.permissions.rules = vec![allow("git status")];
        s.save().unwrap();
        quit(start(cx, &db), cx);
        let dir = trek_core::paths::data_dir();
        let store = Arc::new(Locks {
            kept: trek_core::seal::vault(&dir),
            locked: AtomicBool::new(true),
        });
        let seals = Seals::new(&dir, store.clone(), true);
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), Settings::load(), cx);
            ws.seal_now(seals, cx);
            assert_eq!(ws.seal_doubt(), Some(Doubt::Locked));
            assert!(ws.settings.permissions.rules.is_empty());
            ws.settings.permissions.rules.push(allow("git log"));
            ws.save_settings(cx);
            // Asked again, and still no.
            ws.seal_unlock(cx);
            ws
        });
        cx.run_until_parked();
        ws.read_with(cx, |ws, _| assert_eq!(ws.seal_doubt(), Some(Doubt::Locked)));
        store.locked.store(false, Ordering::Relaxed);
        ws.update(cx, |ws, cx| ws.seal_unlock(cx));
        cx.run_until_parked();
        let both = [allow("git status"), allow("git log")];
        ws.read_with(cx, |ws, _| assert_eq!(ws.settings.permissions.rules, both));
        assert!(waits(&ws, cx).is_empty());
        quit(ws, cx);
        assert_eq!(Settings::load().permissions.rules, both);
        assert!(waits(&start(cx, &db), cx).is_empty());
    });
}

#[test]
fn a_setting_put_on_and_off_again_while_locked_is_off() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let mut s = common::settings();
        s.mobile.phone_rules = true;
        s.save().unwrap();
        quit(start(cx, &db), cx);
        let dir = trek_core::paths::data_dir();
        let store = Arc::new(Locks {
            kept: trek_core::seal::vault(&dir),
            locked: AtomicBool::new(true),
        });
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), Settings::load(), cx);
            ws.seal_now(Seals::new(&dir, store.clone(), true), cx);
            assert!(!ws.settings.mobile.phone_rules);
            for on in [true, false] {
                ws.settings.mobile.phone_rules = on;
                ws.save_settings(cx);
            }
            ws
        });
        store.locked.store(false, Ordering::Relaxed);
        ws.update(cx, |ws, cx| ws.seal_unlock(cx));
        cx.run_until_parked();
        assert!(ws.read_with(cx, |ws, _| !ws.settings.mobile.phone_rules));
        assert!(waits(&ws, cx).is_empty());
        quit(ws, cx);
        let ws = start(cx, &db);
        assert!(ws.read_with(cx, |ws, _| !ws.settings.mobile.phone_rules));
        assert!(waits(&ws, cx).is_empty());
    });
}

/// A staff of two, led by the first, by a Trek that then quit.
fn set_up_staff(cx: &mut TestAppContext, db: &Store) {
    common::settings().save().unwrap();
    let ws = start(cx, db);
    ws.update(cx, |ws, cx| {
        let ids = ["Wren", "Quill"].map(|name| {
            let bot = NewTrekBot {
                name: name.into(),
                agent: Some(common::mock()),
                ..Default::default()
            };
            ws.bot_add_trek(bot, cx).expect("a bot")
        });
        let members = ids.iter().map(|id| Member {
            bot: id.clone(),
            role: "Notes".into(),
        });
        let members = members.collect();
        ws.staff_set(&ids[0], members, cx).expect("a staff");
    });
    quit(ws, cx);
    trek_core::staff::writer::flush();
}

fn on_staff(ws: &Entity<Workspace>, cx: &TestAppContext) -> usize {
    ws.read_with(cx, |ws, _| ws.staff().members.len())
}

#[test]
fn a_locked_store_leaves_the_staff_as_it_was() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up_staff(cx, &db);
        let dir = trek_core::paths::data_dir();
        let state = trek_core::staff::bus::file();
        let was = std::fs::read(&state).unwrap();
        let store = Arc::new(Locks {
            kept: trek_core::seal::vault(&dir),
            locked: AtomicBool::new(true),
        });
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), Settings::load(), cx);
            ws.mock_agent = true;
            ws.seal_now(Seals::new(&dir, store.clone(), true), cx);
            ws
        });
        assert_eq!(waits(&ws, cx).len(), 2, "both bots");
        assert_eq!(on_staff(&ws, cx), 2);
        assert!(
            ws.update(cx, |ws, cx| ws.staff_ask("Get me ready", cx))
                .is_err()
        );
        // Nor is a change taken that wouldn't be kept.
        let paused = ws.read_with(cx, |ws, _| ws.staff().paused);
        ws.update(cx, |ws, cx| ws.staff_pause(!paused, cx));
        assert_eq!(ws.read_with(cx, |ws, _| ws.staff().paused), paused);
        trek_core::staff::writer::flush();
        assert_eq!(std::fs::read(&state).unwrap(), was);
        store.locked.store(false, Ordering::Relaxed);
        ws.update(cx, |ws, cx| ws.seal_unlock(cx));
        cx.run_until_parked();
        assert!(waits(&ws, cx).is_empty());
        assert_eq!(on_staff(&ws, cx), 2);
        quit(ws, cx);
    });
}

#[test]
fn bots_that_wait_are_still_on_the_staff_once_the_owner_says() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up_staff(cx, &db);
        for f in ["sealed.json", "sealed-copy.json"] {
            std::fs::remove_file(file(f)).unwrap();
        }
        let ws = start(cx, &db);
        assert_eq!(waits(&ws, cx).len(), 2, "both bots");
        ws.update(cx, |ws, cx| ws.seal_keep_all(cx));
        assert_eq!(on_staff(&ws, cx), 2);
        quit(ws, cx);
        trek_core::staff::writer::flush();
        let ws = start(cx, &db);
        assert!(waits(&ws, cx).is_empty());
        assert_eq!(on_staff(&ws, cx), 2);
        quit(ws, cx);
    });
}

#[test]
fn a_rule_that_asks_for_more_made_while_locked_holds_after_a_quit() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        let dir = trek_core::paths::data_dir();
        let store = Arc::new(Locks {
            kept: trek_core::seal::vault(&dir),
            locked: AtomicBool::new(true),
        });
        let never = [PermissionRule::new(
            RuleKind::Command,
            "git push",
            RuleAction::Deny,
        )];
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), Settings::load(), cx);
            ws.seal_now(Seals::new(&dir, store, true), cx);
            ws.settings.permissions.rules = never.to_vec();
            ws.save_settings(cx);
            ws
        });
        quit(ws, cx);
        for _ in 0..2 {
            let ws = start(cx, &db);
            ws.read_with(cx, |ws, _| assert_eq!(ws.settings.permissions.rules, never));
            assert!(waits(&ws, cx).is_empty());
            quit(ws, cx);
        }
    });
}

#[test]
fn a_locked_store_costs_nothing_and_is_looked_at_again_by_itself() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        let dir = trek_core::paths::data_dir();
        let list = std::fs::read(file("sealed.json")).unwrap();
        let store = Arc::new(Locks {
            kept: trek_core::seal::vault(&dir),
            locked: AtomicBool::new(true),
        });
        // Nothing in the files to ask about: a script took the bot and the phone out.
        tamper(|bots| bots.clear());
        phones(&[]);
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), Settings::load(), cx);
            ws.seal_now(Seals::new(&dir, store.clone(), true), cx);
            ws
        });
        assert!(waits(&ws, cx).is_empty());
        let later = |cx: &mut TestAppContext| {
            let time = cx.executor();
            time.advance_clock(std::time::Duration::from_secs(16 * 60));
            cx.run_until_parked();
        };
        later(cx);
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.seal_doubt(), Some(Doubt::Locked));
            ws.seal_flush();
        });
        assert_eq!(std::fs::read(file("sealed.json")).unwrap(), list);
        store.locked.store(false, Ordering::Relaxed);
        later(cx);
        assert_eq!(standing(&ws, cx), Standing::Kept);
        assert_eq!(waits(&ws, cx), [Waits::Back(vec!["Wren".into()])]);
        assert_eq!(ws.read_with(cx, |ws, _| ws.bots.bots.len()), 1);
        quit(ws, cx);
    });
}

#[test]
fn unlocking_brings_each_bot_back_once_and_keeps_one_made_meanwhile() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        let dir = trek_core::paths::data_dir();
        let store = Arc::new(Locks {
            kept: trek_core::seal::vault(&dir),
            locked: AtomicBool::new(true),
        });
        let seals = Seals::new(&dir, store.clone(), true);
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), Settings::load(), cx);
            ws.seal_with(seals, cx);
            // Before the look has come back.
            let quill = NewTrekBot {
                name: "Quill".into(),
                agent: Some(common::mock()),
                ..Default::default()
            };
            ws.bot_add_trek(quill, cx).unwrap();
            ws
        });
        cx.run_until_parked();
        let names = |cx: &TestAppContext| {
            let bots = ws.read_with(cx, |ws, _| ws.bots.bots.clone());
            let mut names: Vec<String> = bots.into_iter().map(|b| b.name).collect();
            names.sort();
            names
        };
        assert_eq!(names(cx), ["Quill"], "Wren waits: the store is locked");
        store.locked.store(false, Ordering::Relaxed);
        ws.update(cx, |ws, cx| ws.seal_unlock(cx));
        cx.run_until_parked();
        assert_eq!(names(cx), ["Quill", "Wren"]);
        assert!(waits(&ws, cx).is_empty());
        quit(ws, cx);
        let ws = start(cx, &db);
        assert_eq!(ws.read_with(cx, |ws, _| ws.bots.bots.len()), 2);
        assert!(waits(&ws, cx).is_empty());
    });
}

#[test]
fn rules_that_ask_for_more_hold_whatever_is_deleted() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let deny = PermissionRule::new(RuleKind::Command, "rm *", RuleAction::Deny);
        let allow = PermissionRule::new(RuleKind::Command, "git push*", RuleAction::Allow);
        let mut s = common::settings();
        s.permissions.rules = vec![deny.clone(), allow];
        s.save().unwrap();
        quit(start(cx, &db), cx);
        for f in ["sealed.json", "sealed-copy.json"] {
            std::fs::remove_file(file(f)).unwrap();
        }
        let ws = start(cx, &db);
        assert_eq!(ws.read_with(cx, |ws, _| ws.seal_doubt()), Some(Doubt::Gone));
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.settings.permissions.rules, [deny])
        });
        assert!(matches!(&waits(&ws, cx)[..], [Waits::Permissions(_)]));
        ws.update(cx, |ws, cx| ws.seal_keep_all(cx));
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.settings.permissions, s.permissions)
        });
    });
}

#[test]
fn a_planted_thread_and_group_wait() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        // Another Trek's connection to the same database, with no list of its own.
        let path = file("planted.sqlite");
        let shared = Store::open(&path).unwrap();
        let ws = start(cx, &shared);
        quit(ws, cx);
        let thread = Store::open(&path)
            .unwrap()
            .create_thread(
                None,
                AgentId::ClaudeCode,
                None,
                Effort::default(),
                HandHolding::FullAccess,
            )
            .unwrap();
        group::save(&[group::Group {
            threads: [(id.clone(), thread.id.clone())].into(),
            ..group::Group::new("Planted", vec![id.clone(), "nobody".into()], None).unwrap()
        }])
        .unwrap();
        let ws = start(cx, &Store::open(&path).unwrap());
        ws.read_with(cx, |ws, _| {
            assert_eq!(
                ws.thread(&thread.id).unwrap().hand_holding,
                HandHolding::Supervised
            );
            assert!(ws.bots.groups.is_empty());
        });
        let asked = waits(&ws, cx);
        assert_eq!(asked.len(), 2, "{asked:?}");
        ws.update(cx, |ws, cx| ws.seal_keep_all(cx));
        ws.read_with(cx, |ws, _| {
            assert_eq!(
                ws.thread(&thread.id).unwrap().hand_holding,
                HandHolding::FullAccess
            );
            assert_eq!(ws.bots.groups.len(), 1);
        });
    });
}

#[test]
fn a_second_trek_on_the_folder_neither_runs_nor_saves_the_bots() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        let (before, threads) = (store::load(), db.threads().unwrap().len());
        let ws = start(cx, &db);
        ws.update(cx, |ws, cx| {
            ws.come_second();
            ws.bot_send(&id, None, "mock:say Hello".into(), vec![], cx);
            assert!(ws.bots.errors[&id].contains("the other Trek"));
            assert!(ws.staff_ask("Anything", cx).is_err());
            ws.bot_remove(&id, cx);
        });
        cx.run_until_parked();
        quit(ws, cx);
        assert_eq!(store::load(), before);
        assert_eq!(db.threads().unwrap().len(), threads);
        assert!(waits(&start(cx, &db), cx).is_empty());
    });
}

#[test]
fn nothing_runs_or_is_written_before_the_check() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        let before = std::fs::read(file("bots/bots.json")).unwrap();
        let settings = Settings::load();
        let ws = cx.new(|cx| {
            let mut ws = Workspace::with(db.clone(), settings, cx);
            ws.seal_with(Seals::here(), cx);
            ws.bots_ensure(cx);
            assert!(ws.bots.bots.is_empty() && ws.seal_waits().is_empty());
            ws
        });
        assert_eq!(std::fs::read(file("bots/bots.json")).unwrap(), before);
        cx.run_until_parked();
        ws.read_with(cx, |ws, _| assert_eq!(ws.bots.bots.len(), 1));
    });
}

#[test]
fn the_owner_is_told_in_one_line_and_answers_in_one_place() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        set_up(cx, &db);
        phones(&["mine", "theirs"]);
        tamper(|bots| bolder(&mut bots[0]));
        let (ws, root, window) = common::launch(cx, db, Settings::load());
        let trek = Trek {
            ws,
            root,
            window,
            project: PathBuf::new(),
        };
        trek.update(cx, |ws, cx| ws.seal_now(Seals::here(), cx));
        trek.render(cx);
        assert!(trek.visible(cx, "seal-notice"));
        trek.click(cx, "seal-notice-review");
        trek.render(cx);
        assert!(trek.visible(cx, "seal-review"));
        trek.click(cx, "seal-keep-all");
        trek.render(cx);
        assert!(!trek.visible(cx, "seal-notice") && !trek.visible(cx, "seal-review"));
        trek.read(cx, |ws, _| {
            assert_eq!(ws.paired_devices().len(), 2);
            assert!(!ws.seal_waiting());
        });
    });
}

/// While the bots' files can't be read there are the bots Trek's own list has, and no groups, and
/// none can be made. That costs nothing: once the files can be read again, everything is there, and
/// nothing waits for the owner as if something else had changed it.
#[test]
fn files_that_cant_be_read_for_one_run_cost_nothing() {
    run(async |cx| {
        let db = Store::in_memory().unwrap();
        let id = set_up(cx, &db);
        let ws = start(cx, &db);
        let group = group::Group::new("Desk", vec![id.clone(), "nobody".into()], None).unwrap();
        ws.update(cx, |ws, cx| {
            ws.bots.groups = vec![group];
            ws.select_group("", cx);
        });
        quit(ws, cx);
        let all = [file("bots/bots.json"), file("bots/groups.json")];
        for f in &all {
            std::fs::rename(f, f.with_extension("away")).unwrap();
            std::fs::create_dir(f).unwrap();
        }
        let ws = start(cx, &db);
        ws.update(cx, |ws, cx| {
            assert_eq!((ws.bots.bots.len(), ws.bots.groups.len()), (1, 0));
            assert!(ws.bot_add_trek(NewTrekBot::default(), cx).is_err());
            ws.select_group("", cx);
        });
        quit(ws, cx);
        for f in &all {
            std::fs::remove_dir(f).unwrap();
            std::fs::rename(f.with_extension("away"), f).unwrap();
        }
        let ws = start(cx, &db);
        ws.read_with(cx, |ws, _| {
            assert_eq!(ws.bots.bots.len(), 1);
            assert_eq!(ws.bots.groups.len(), 1);
        });
        assert!(waits(&ws, cx).is_empty());
    });
}
