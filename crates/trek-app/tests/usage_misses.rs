//! Claude Code's plan usage when an answer doesn't come, comes without its list of limits, or
//! comes from another login: what was read stays with its age, a warning waits until the numbers
//! are old, and Trek asks less often, never more.

mod common;

use common::{Trek, mock, open, run};
use gpui_kit::TestAppContext;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use trek_agents::{AgentStatus, UsageLimit};
use trek_app::workspace::Clock;
use trek_app::workspace::usage::UsageRow;
use trek_core::AgentId;
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::store::now_ms;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const WEEK: &str = "Weekly limit";
const FABLE: &str = "Weekly · Fable";

type Answer = Result<AgentStatus, String>;

fn limits(all: &[(&str, f32)]) -> AgentStatus {
    AgentStatus {
        account: Some("me@example.com".into()),
        plan: Some("Claude Max".into()),
        logged_in: true,
        limits: (all.iter())
            .map(|(label, percent)| UsageLimit {
                label: (*label).into(),
                percent: *percent,
                resets_at: Some(now_ms() + 90 * HOUR),
                window: "7d".into(),
            })
            .collect(),
        ..Default::default()
    }
}

fn no_list(percent: f32) -> AgentStatus {
    AgentStatus {
        partial: true,
        ..limits(&[(WEEK, percent)])
    }
}

/// Null limits, and an answer that came too late.
fn nothing() -> AgentStatus {
    AgentStatus {
        error: Some(trek_agents::USAGE_LATE.into()),
        ..limits(&[])
    }
}

/// Claude Code on the card, answering each read with `answer`, and how often it was asked.
struct Fake {
    answer: Rc<RefCell<Answer>>,
    /// What it says of itself where its usage isn't asked for.
    account: Rc<RefCell<AgentStatus>>,
    asked: Rc<Cell<usize>>,
}

fn claude(trek: &Trek, cx: &mut TestAppContext) -> Fake {
    let fake = Fake {
        answer: Rc::new(RefCell::new(Ok(nothing()))),
        account: Rc::default(),
        asked: Rc::default(),
    };
    let (answer, asked) = (fake.answer.clone(), fake.asked.clone());
    let account = fake.account.clone();
    trek.update(cx, |ws, _| {
        ws.agents.push(DetectedAgent {
            agent: AgentId::ClaudeCode,
            name: "Claude Code".into(),
            path: None,
            version: None,
            availability: Availability::Ready,
            models: vec![],
            install_hint: None,
        });
        ws.settings.usage.shown = Some(vec![AgentId::ClaudeCode.key()]);
        ws.usage_fetch = Some(Rc::new(move |_, _, with_usage| {
            let (tx, rx) = async_channel::bounded(1);
            let said = match with_usage {
                true => {
                    asked.set(asked.get() + 1);
                    answer.borrow().clone()
                }
                false => Ok(account.borrow().clone()),
            };
            tx.try_send(said).unwrap();
            rx
        }));
    });
    fake
}

impl Fake {
    /// A read at `at`, answered with `answer`: what the card says of it then.
    fn read(&self, trek: &Trek, cx: &mut TestAppContext, at: i64, answer: Answer) -> UsageRow {
        *self.answer.borrow_mut() = answer;
        trek.update(cx, |ws, cx| {
            ws.clock = Clock::new(move || at);
            ws.refresh_usage_now(cx);
        });
        cx.run_until_parked();
        row(trek, cx)
    }
}

/// An added account, "Work".
fn account(trek: &Trek, cx: &mut TestAppContext) -> String {
    trek.update(cx, |ws, cx| {
        let id = ws.add_account(&mock(), cx).expect("an account");
        ws.rename_account(&id, "Work", cx);
        id
    })
}

fn row(trek: &Trek, cx: &TestAppContext) -> UsageRow {
    trek.read(cx, |ws, _| ws.usage_rows().remove(0))
}

fn percents(row: &UsageRow) -> Vec<(&str, f32)> {
    (row.limits.iter())
        .map(|l| (l.label.as_str(), l.percent))
        .collect()
}

/// What was seen on the phone: an answer with no list, then none at all, and Fable's limit gone.
#[test]
fn a_models_limit_stays_when_an_answer_leaves_it_out() {
    run(async |cx| {
        let trek = open(cx);
        let fake = claude(&trek, cx);
        let now = now_ms();
        let full = limits(&[(WEEK, 20.), (FABLE, 7.)]);
        fake.read(&trek, cx, now - 3 * HOUR, Ok(full));
        let some = fake.read(&trek, cx, now - 5 * MINUTE, Ok(no_list(25.)));
        assert_eq!(percents(&some), [(WEEK, 25.), (FABLE, 7.)]);
        let late = fake.read(&trek, cx, now, Ok(nothing()));
        assert_eq!(percents(&late), [(WEEK, 25.), (FABLE, 7.)]);
        assert_eq!(late.error, None, "the week's was read five minutes ago");
        // Each with its own age, here and on a phone.
        assert_eq!(late.older_than_the_rest(FABLE), Some(now - 3 * HOUR));
        assert_eq!(late.older_than_the_rest(WEEK), None);
        let phone = trek.read(cx, |ws, _| ws.usage_now().providers.remove(0));
        let ages: Vec<_> = phone.limits.iter().map(|l| l.as_of).collect();
        assert_eq!(ages, [None, Some(now - 3 * HOUR)]);
        assert_eq!(phone.as_of, Some(now - 3 * HOUR), "for an older phone app");
        // And in the next run, before and after a first answer that's late.
        trek.update(cx, |ws, _| {
            ws.agent_status.clear();
            ws.usage_cached = trek_app::workspace::usage::load_snapshots();
        });
        assert_eq!(percents(&row(&trek, cx)), [(WEEK, 25.), (FABLE, 7.)]);
        let late = fake.read(&trek, cx, now + MINUTE, Ok(nothing()));
        assert_eq!(percents(&late), [(WEEK, 25.), (FABLE, 7.)]);
        assert_eq!(late.older_than_the_rest(FABLE), Some(now - 3 * HOUR));
        // A day later the others are old too, and say so: not only the oldest.
        trek.update(cx, |ws, _| ws.clock = Clock::new(move || now + 24 * HOUR));
        let day = row(&trek, cx);
        assert_eq!(day.limit_as_of(WEEK), Some(now - 5 * MINUTE));
        assert_eq!(day.limit_as_of(FABLE), Some(now - 3 * HOUR));
        // A full answer without it says it's gone.
        let gone = fake.read(&trek, cx, now + 2 * MINUTE, Ok(limits(&[(WEEK, 26.)])));
        assert_eq!(percents(&gone), [(WEEK, 26.)]);
    });
}

/// A failed read of any kind keeps the limits; the card says when they're from, then warns.
#[test]
fn the_warning_waits_until_the_numbers_are_old() {
    run(async |cx| {
        let trek = open(cx);
        let fake = claude(&trek, cx);
        let now = now_ms();
        let full = || limits(&[(WEEK, 20.), (FABLE, 7.)]);
        let error = AgentStatus {
            error: Some("get_usage: no such request".into()),
            ..limits(&[])
        };
        let silent = AgentStatus {
            error: Some("Claude Code didn't answer in time".into()),
            ..Default::default()
        };
        let misses: [(&str, Answer); 4] = [
            ("null or late", Ok(nothing())),
            ("an error", Ok(error)),
            ("not a word", Ok(silent)),
            ("not started", Err("failed to start claude".into())),
        ];
        for (n, (kind, miss)) in misses.into_iter().enumerate() {
            // (One after the other: an answer asked for before the last one changes nothing.)
            let read = now - 3 * HOUR - (3 - n as i64) * 4 * HOUR;
            fake.read(&trek, cx, read, Ok(full()));
            let soon = fake.read(&trek, cx, read + 4 * MINUTE, miss.clone());
            assert_eq!(percents(&soon), [(WEEK, 20.), (FABLE, 7.)], "{kind}");
            assert_eq!((soon.error, soon.as_of), (None, None), "{kind}: nothing");
            let later = fake.read(&trek, cx, read + 12 * MINUTE, miss.clone());
            assert_eq!((later.error, later.as_of), (None, Some(read)), "{kind}");
            let old = fake.read(&trek, cx, read + 3 * HOUR, miss);
            assert_eq!(percents(&old), [(WEEK, 20.), (FABLE, 7.)], "{kind}");
            let said = old.error.expect("a warning");
            assert!(
                said.contains("hours old") || said.contains("h old"),
                "{said}"
            );
            assert_eq!(
                (old.old, old.as_of),
                (Some(read), None),
                "{kind}: said once"
            );
            let back = fake.read(&trek, cx, read + 3 * HOUR + 1, Ok(full()));
            assert_eq!((back.error, back.as_of), (None, None), "{kind}: back");
        }
        // Not asked for a while (the computer slept): old, and nothing went wrong.
        trek.update(cx, |ws, _| ws.clock = Clock::new(move || now + 3 * HOUR));
        let slept = row(&trek, cx);
        assert_eq!((slept.error, slept.as_of), (None, Some(now + 1)));
        // Nor is one miss a reason to warn: the network may not be back yet.
        let woke = fake.read(&trek, cx, now + 3 * HOUR, Ok(nothing()));
        assert_eq!((woke.error, woke.as_of), (None, Some(now + 1)));
        let again = fake.read(&trek, cx, now + 3 * HOUR + 1, Ok(nothing()));
        assert_eq!(again.old, Some(now + 1));
        // One asked for before the newest, and come after it, says nothing over it.
        let full = fake.read(&trek, cx, now + 4 * HOUR, Ok(full()));
        assert_eq!(full.error, None);
        let error = AgentStatus {
            error: Some("get_usage: no such request".into()),
            ..limits(&[])
        };
        let outrun = fake.read(&trek, cx, now + 3 * HOUR + 2, Ok(error));
        assert_eq!(outrun.error, None);
        assert_eq!(percents(&outrun), [(WEEK, 20.), (FABLE, 7.)]);
        // Not signed in is said at once, in the words it had.
        let out = fake.read(&trek, cx, now + 2, Err("Please log in".into()));
        assert!(out.error.is_some_and(|e| e.contains("Not signed in")));
    });
}

/// Another login never gets the last one's limits, whatever its answer leaves out.
#[test]
fn another_login_has_none_of_the_last_ones_limits() {
    run(async |cx| {
        let trek = open(cx);
        let fake = claude(&trek, cx);
        let now = now_ms();
        let other = |st: AgentStatus| AgentStatus {
            account: Some("other@example.com".into()),
            ..st
        };
        let full = || Ok(limits(&[(WEEK, 20.), (FABLE, 7.)]));
        let mut at = now;
        for restarted in [false, true] {
            for (answer, left) in [(no_list(3.), 1), (nothing(), 0)] {
                at += 10;
                fake.read(&trek, cx, at, full());
                if restarted {
                    trek.update(cx, |ws, _| ws.agent_status.clear());
                }
                let theirs = fake.read(&trek, cx, at + 1, Ok(other(answer)));
                assert_eq!(theirs.limits.len(), left, "{restarted}: {theirs:?}");
                let again = fake.read(&trek, cx, at + 2, Ok(other(nothing())));
                assert_eq!(again.limits.len(), left, "{restarted}: {again:?}");
            }
        }
    });
}

/// Claude Code that stops before it says whose it is says nothing of a change of login: an added
/// account's limits stay, here and for the next launch, and so do the normal login's.
#[test]
fn an_answer_that_names_no_login_takes_nothing_away() {
    run(async |cx| {
        let trek = open(cx);
        let work = account(&trek, cx);
        let answer = Rc::new(RefCell::new(limits(&[(WEEK, 20.), (FABLE, 7.)])));
        let now = now_ms();
        let read = |cx: &mut TestAppContext, at: i64| {
            trek.update(cx, |ws, cx| {
                ws.clock = Clock::new(move || at);
                ws.refresh_usage_now(cx);
            });
            cx.run_until_parked();
            trek.read(cx, |ws, _| ws.account_rows(&mock()).remove(0))
        };
        trek.update(cx, |ws, _| {
            let answer = answer.clone();
            ws.accounts.fetch = Some(Rc::new(move |_, _| {
                let (tx, rx) = async_channel::bounded(1);
                tx.try_send(Ok(answer.borrow().clone())).unwrap();
                rx
            }));
        });
        read(cx, now);
        *answer.borrow_mut() = AgentStatus {
            error: Some("Claude Code exited".into()),
            models: vec![],
            ..Default::default()
        };
        for restarted in [false, true] {
            if restarted {
                trek.update(cx, |ws, _| ws.accounts.status.clear());
            }
            let row = read(cx, now + MINUTE);
            assert_eq!(percents(&row), [(WEEK, 20.), (FABLE, 7.)], "{restarted}");
            assert_eq!(row.error, None, "{restarted}: it's still signed in");
        }
        let kept = trek_app::workspace::accounts::AccountState::load();
        assert_eq!(kept.cached[&work].limits.len(), 2);

        // The normal login's, from an answer that had its commands and not its account.
        let fake = claude(&trek, cx);
        fake.read(&trek, cx, now, Ok(limits(&[(WEEK, 20.), (FABLE, 7.)])));
        let review = trek_agents::SlashCommand {
            name: "review".into(),
            description: String::new(),
            kind: trek_agents::CommandKind::Command,
        };
        let some = AgentStatus {
            error: Some("account/read: timed out".into()),
            commands: vec![review],
            ..Default::default()
        };
        let row = fake.read(&trek, cx, now + MINUTE, Ok(some));
        assert_eq!(percents(&row), [(WEEK, 20.), (FABLE, 7.)]);
        assert_eq!(row.plan.as_deref(), Some("Claude Max"));
    });
}

/// Another login's answer with nothing in it: the last one's limits are gone from the file too.
#[test]
fn what_was_kept_of_the_last_login_goes_from_the_file() {
    run(async |cx| {
        let trek = open(cx);
        let fake = claude(&trek, cx);
        let now = now_ms();
        fake.read(&trek, cx, now, Ok(limits(&[(WEEK, 20.)])));
        let kept = || trek_app::workspace::usage::load_snapshots();
        let key = AgentId::ClaudeCode.key();
        assert!(kept().contains_key(&key));
        let other = AgentStatus {
            account: Some("other@example.com".into()),
            plan: None,
            ..nothing()
        };
        fake.read(&trek, cx, now + 1, Ok(other));
        assert!(!kept().contains_key(&key));
    });
}

/// While the normal login is asked less often for its misses, an added account that answers is
/// read as often as ever by the minute's look, not each minute.
#[test]
fn one_logins_misses_dont_make_anothers_reads_more_often() {
    run(async |cx| {
        let trek = open(cx);
        let fake = claude(&trek, cx);
        account(&trek, cx);
        let reads = Rc::new(Cell::new(0));
        let counted = reads.clone();
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![AgentId::ClaudeCode.key(), mock().key()]);
            ws.accounts.fetch = Some(Rc::new(move |_, _| {
                counted.set(counted.get() + 1);
                let (tx, rx) = async_channel::bounded(1);
                tx.try_send(Ok(limits(&[(WEEK, 20.)]))).unwrap();
                rx
            }));
        });
        let mut start = now_ms();
        let mut hours = |cx: &mut TestAppContext, answer: Answer| {
            fake.read(&trek, cx, start, answer);
            let before = reads.get();
            for minute in 1..=180 {
                trek.update(cx, |ws, cx| {
                    ws.clock = Clock::new(move || start + minute * MINUTE);
                    ws.refresh_usage_when_due(cx);
                });
                cx.run_until_parked();
            }
            start += 3 * HOUR;
            reads.get() - before
        };
        let fine = hours(cx, Ok(limits(&[(WEEK, 20.)])));
        let missed = hours(cx, Ok(nothing()));
        assert!((25..=36).contains(&fine), "{fine}");
        assert!(missed <= fine, "{missed} after misses, {fine} without");
    });
}

/// Asked each minute for three hours, as the card, phones and turns may: after a miss Trek waits
/// longer each time, and never asks more often than when every answer comes.
#[test]
fn misses_are_asked_about_less_and_less_often() {
    run(async |cx| {
        let trek = open(cx);
        let fake = claude(&trek, cx);
        let start = now_ms() - 3 * HOUR;
        let count = |trek: &Trek, cx: &mut TestAppContext, from: i64, answer: Answer| {
            fake.read(trek, cx, from, answer);
            let before = fake.asked.get();
            for minute in 1..=180 {
                trek.update(cx, |ws, cx| {
                    ws.clock = Clock::new(move || from + minute * MINUTE);
                    ws.refresh_usage(cx);
                });
                cx.run_until_parked();
            }
            fake.asked.get() - before
        };
        let fine = count(&trek, cx, start, Ok(limits(&[(WEEK, 20.)])));
        let missed = count(&trek, cx, start + 3 * HOUR, Ok(nothing()));
        assert_eq!(fine, 90, "every two minutes");
        assert!((10..=16).contains(&missed), "{missed} times in three hours");
        // One that comes puts it back.
        let again = count(&trek, cx, start + 6 * HOUR, Ok(limits(&[(WEEK, 20.)])));
        assert_eq!(again, fine);
    });
}

/// A model's limit shown from before says nothing of a thread that met it since.
#[test]
fn a_limit_left_out_doesnt_wake_a_thread_that_met_it() {
    use trek_agents::{AgentEvent, LimitScope};
    run(async |cx| {
        let trek = open(cx);
        let now = now_ms();
        let said = |trek: &Trek, cx: &mut TestAppContext, at: i64, st: AgentStatus| {
            trek.update(cx, |ws, cx| {
                ws.clock = Clock::new(move || at);
                ws.settings.usage.shown = Some(vec![mock().key()]);
                ws.usage_fetch = Some(Rc::new(move |_, _, _| {
                    let (tx, rx) = async_channel::bounded(1);
                    tx.try_send(Ok(st.clone())).unwrap();
                    rx
                }));
                ws.refresh_usage_now(cx);
            });
            cx.run_until_parked();
        };
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        said(&trek, cx, now - HOUR, limits(&[(WEEK, 20.), (FABLE, 7.)]));
        trek.update(cx, |ws, cx| {
            ws.clock = Clock::new(move || now - 30 * MINUTE);
            let message = "You've hit your Fable limit".to_string();
            let hit = AgentEvent::LimitReached {
                message: message.clone(),
                resets_at: Some(now + 90 * HOUR),
                scope: LimitScope::Model("Fable".into()),
            };
            let done = AgentEvent::TurnComplete {
                error: Some(message.into()),
            };
            ws.apply_events(&id, vec![hit, done], cx);
        });
        let holds = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.pause(&id).is_some_and(|p| !p.cleared))
        };
        assert!(holds(&trek, cx));
        said(&trek, cx, now, no_list(25.));
        assert!(holds(&trek, cx), "7% is from before it was met");
        said(&trek, cx, now + MINUTE, nothing());
        assert!(holds(&trek, cx));
        said(&trek, cx, now + HOUR, limits(&[(WEEK, 25.), (FABLE, 1.)]));
        assert!(!holds(&trek, cx), "a newer word on it does");
    });
}

/// A model's limit an answer left out is as old as it was: the sentence on the card says nothing
/// of its pace from that. Met by a thread, it's out until a newer word on it shows room, and an
/// answer without it is none.
#[test]
fn a_limit_left_out_is_neither_lately_read_nor_open_again() {
    use trek_agents::limits::Outlook;
    use trek_agents::{AgentEvent, LimitScope};
    run(async |cx| {
        let trek = open(cx);
        let now = now_ms();
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        let answer = Rc::new(RefCell::new(nothing()));
        let gives = answer.clone();
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![mock().key()]);
            ws.usage_fetch = Some(Rc::new(move |_, _, _| {
                let (tx, rx) = async_channel::bounded(1);
                tx.try_send(Ok(gives.borrow().clone())).unwrap();
                rx
            }));
            let thread = ws.threads.iter_mut().find(|t| t.id == id);
            thread.expect("the thread").model = Some("claude-fable-5-2".into());
        });
        let said = |trek: &Trek, cx: &mut TestAppContext, at: i64, st: AgentStatus| {
            *answer.borrow_mut() = st;
            trek.update(cx, |ws, cx| {
                ws.clock = Clock::new(move || at);
                ws.refresh_usage_now(cx);
            });
            cx.run_until_parked();
            trek.read(cx, |ws, _| ws.usage_summary())
                .and_then(|s| s.outlook)
                .map(|(_, outlook)| outlook)
        };
        let full = |fable| limits(&[(WEEK, 20.), (FABLE, fable)]);
        assert_eq!(
            said(&trek, cx, now - 3 * HOUR, full(7.)),
            Some(Outlook::Lasts)
        );
        assert_eq!(said(&trek, cx, now - HOUR, no_list(25.)), None);
        let older = row(&trek, cx).older;
        assert_eq!(older, [(FABLE.to_string(), now - 3 * HOUR)]);

        let reset = now + 80 * HOUR;
        trek.update(cx, |ws, cx| {
            let message = "You've hit your Fable limit".to_string();
            let hit = AgentEvent::LimitReached {
                message: message.clone(),
                resets_at: Some(reset),
                scope: LimitScope::Model("Fable".into()),
            };
            let done = AgentEvent::TurnComplete {
                error: Some(message.into()),
            };
            ws.apply_events(&id, vec![hit, done], cx);
        });
        let out = Some(Outlook::Out(Some(reset)));
        assert_eq!(said(&trek, cx, now, no_list(26.)), out);
        // Nor once nobody waits for it.
        trek.update(cx, |ws, cx| ws.end_pause(&id, false, cx));
        assert_eq!(said(&trek, cx, now + MINUTE, no_list(26.)), out);
        assert_eq!(said(&trek, cx, now + 2 * MINUTE, nothing()), out);
        let read = said(&trek, cx, now + HOUR, full(1.));
        assert_eq!(read, Some(Outlook::Lasts), "a newer word on it");
    });
}

/// A reading asked for at the very moment a thread met the limit is no newer word on it, also once
/// a later answer left that limit out.
#[test]
fn a_reading_from_the_moment_of_a_pause_is_no_newer_word() {
    use trek_agents::LimitScope;
    use trek_agents::limits::Outlook;
    use trek_core::limit::Pause;
    run(async |cx| {
        let trek = open(cx);
        let (now, reset) = (now_ms(), now_ms() + 80 * HOUR);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, trek_core::RunState::Idle).await;
        let answer = Rc::new(RefCell::new(nothing()));
        let gives = answer.clone();
        trek.update(cx, |ws, _| {
            ws.settings.usage.shown = Some(vec![mock().key()]);
            ws.usage_fetch = Some(Rc::new(move |_, _, _| {
                let (tx, rx) = async_channel::bounded(1);
                tx.try_send(Ok(gives.borrow().clone())).unwrap();
                rx
            }));
        });
        let said = |trek: &Trek, cx: &mut TestAppContext, at: i64, st: AgentStatus| {
            *answer.borrow_mut() = st;
            trek.update(cx, |ws, cx| {
                ws.clock = Clock::new(move || at);
                ws.refresh_usage_now(cx);
            });
            cx.run_until_parked();
            trek.read(cx, |ws, _| ws.usage_summary())
                .and_then(|s| s.outlook)
                .map(|(_, outlook)| outlook)
        };
        let full = |fable| limits(&[(WEEK, 20.), (FABLE, fable)]);
        said(&trek, cx, now, full(7.));
        // As one paused in an earlier run is: only its pause says it met the limit.
        trek.update(cx, |ws, _| {
            let thread = ws.threads.iter_mut().find(|t| t.id == id);
            let thread = thread.expect("the thread");
            thread.model = Some("claude-fable-5-2".into());
            let message = "You've hit your Fable limit".to_string();
            let scope = LimitScope::Model("Fable".into());
            thread.paused = Some(Pause::new(message, Some(reset), scope, now, false));
        });
        let later = said(&trek, cx, now + MINUTE, no_list(25.));
        assert_eq!(later, Some(Outlook::Out(Some(reset))));
        // One asked for after it is.
        let newer = said(&trek, cx, now + 2 * MINUTE, full(1.));
        assert_eq!(newer, Some(Outlook::Lasts));
    });
}

/// An account that moves to another plan never shows the last plan's limits as the new one's, also
/// where an answer in between didn't say which plan it's on: that's still the last one it said.
#[test]
fn another_plan_has_none_of_the_last_ones_limits() {
    run(async |cx| {
        let trek = open(cx);
        let fake = claude(&trek, cx);
        let unnamed = |st: AgentStatus| AgentStatus { plan: None, ..st };
        let team = |st: AgentStatus| AgentStatus {
            plan: Some("Claude Team".into()),
            ..st
        };
        let full = || limits(&[(WEEK, 20.), (FABLE, 7.)]);
        let mut at = now_ms();
        for restarted in [false, true] {
            for (kind, between) in [("some", no_list(25.)), ("none", nothing()), ("all", full())] {
                let kind = format!("{kind}, restarted: {restarted}");
                at += 10;
                fake.read(&trek, cx, at, Ok(full()));
                let row = fake.read(&trek, cx, at + 1, Ok(unnamed(between)));
                assert_eq!(row.plan.as_deref(), Some("Claude Max"), "{kind}");
                assert_eq!(row.limits.len(), 2, "{kind}: still the same plan's");
                if restarted {
                    trek.update(cx, |ws, _| {
                        ws.agent_status.clear();
                        ws.usage_cached = trek_app::workspace::usage::load_snapshots();
                    });
                }
                let moved = fake.read(&trek, cx, at + 2, Ok(team(no_list(3.))));
                assert_eq!(moved.plan.as_deref(), Some("Claude Team"), "{kind}");
                assert_eq!(percents(&moved), [(WEEK, 3.)], "{kind}");
            }
        }
        // Nor after a read of its account alone, off the card.
        fake.read(&trek, cx, at + 3, Ok(full()));
        *fake.account.borrow_mut() = unnamed(limits(&[]));
        let show = |on: bool, cx: &mut TestAppContext| {
            let keys = on.then(|| AgentId::ClaudeCode.key());
            trek.update(cx, |ws, cx| {
                ws.settings.usage.shown = Some(keys.into_iter().collect());
                ws.refresh_commands(cx);
            });
            cx.run_until_parked();
        };
        show(false, cx);
        let plan = trek.read(cx, |ws, _| {
            ws.agent_status[&AgentId::ClaudeCode.key()].plan.clone()
        });
        assert_eq!(plan.as_deref(), Some("Claude Max"));
        *fake.answer.borrow_mut() = Ok(team(no_list(3.)));
        trek.update(cx, |ws, _| ws.clock = Clock::new(move || at + 4));
        show(true, cx);
        assert_eq!(percents(&row(&trek, cx)), [(WEEK, 3.)]);

        // Another login that doesn't say its plan isn't on the last one's.
        fake.read(&trek, cx, at + 5, Ok(full()));
        let other = AgentStatus {
            account: Some("other@example.com".into()),
            ..unnamed(no_list(3.))
        };
        let theirs = fake.read(&trek, cx, at + 6, Ok(other));
        assert_eq!((theirs.plan.as_deref(), theirs.limits.len()), (None, 1));
        // Nor does one with no limits any more keep the name of the plan it had.
        fake.read(&trek, cx, at + 7, Ok(full()));
        let left = fake.read(&trek, cx, at + 8, Ok(unnamed(limits(&[]))));
        assert_eq!((left.plan.as_deref(), left.limits.len()), (None, 0));
    });
}

/// The isolated app's `control usage-demo` (built with `shots`: `cargo test --features shots`): each
/// says its own thing, whichever was shown before it.
#[cfg(feature = "shots")]
#[test]
fn a_usage_demo_keeps_nothing_of_the_one_before() {
    use trek_agents::limits::Outlook;
    run(async |cx| {
        let trek = open(cx);
        for before in ["fresh", "aging", "old", "kept"] {
            let demo = |state: &str, cx: &mut TestAppContext| {
                cx.update(|cx| trek_app::shots::control_usage_demo(&trek.ws, state, cx))
                    .unwrap();
                cx.run_until_parked();
            };
            demo(before, cx);
            demo("lasts", cx);
            let outlook = trek.read(cx, |ws, _| ws.usage_summary()).unwrap().outlook;
            let said = outlook.map(|(_, outlook)| outlook);
            assert_eq!(said, Some(Outlook::Lasts), "after {before}");
            assert_eq!(row(&trek, cx).as_of, None, "after {before}");
        }
    });
}
