//! A very long thread and a phone that was away: what it's answered when it comes back has to get
//! through, however much of the thread changed meanwhile.

mod common;

use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use trek_agents::AgentEvent;
use trek_app::pr_card::{self, Card, Kind, Phase};
use trek_core::store::{Item, ToolStatus};
use trek_remote as tr;

/// What an iPhone's or another Trek's socket takes in one message. One over it ends the
/// connection.
const SOCKET_LIMIT: usize = tr::client::MAX_INBOUND;

fn ask<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> T {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered").expect("not refused")
}

fn subscribe(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    after_seq: Option<u64>,
    limit: Option<u32>,
) -> tr::Transcript {
    let thread_id = id.to_string();
    ask(trek, cx, |reply| tr::HostRequest::Transcript {
        thread_id,
        after_seq,
        limit,
        reply,
    })
}

/// How many bytes `items` are on the wire, as the answer to a `subscribe`.
fn on_the_wire(id: &str, seq: u64, items: Vec<tr::Item>) -> usize {
    tr::ServerEnvelope::reply(
        Some("7".into()),
        tr::ServerMessage::Transcript {
            thread_id: id.into(),
            reset: false,
            seq,
            items,
            more: false,
        },
    )
    .to_json()
    .len()
}

/// A command's output of `len` bytes, as a build or a test run prints it.
fn log(len: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    while out.len() < len {
        out.push_str(&format!(
            "test parser::tests::case_{n} ... ok\n\twarning: unused variable: `token` at \"src/parser.rs\":{n}\n"
        ));
        n += 1;
    }
    out.truncate(len);
    out
}

/// A thread an agent worked in for days: turns of a message, fourteen calls and an answer. The
/// outputs' lengths are spread as real ones are (half are short, one in six is longer than an item
/// carries). The card of a pull request long merged is near its start.
fn long_thread(trek: &Trek, cx: &mut TestAppContext, items: usize) -> String {
    let id = trek.quiet_thread(cx);
    let lengths = [
        60, 150, 300, 450, 600, 700, 900, 2_600, 6_000, 12_000, 80, 400, 700, 1_200,
    ];
    let mut all = Vec::with_capacity(items + 20);
    let mut turn = 0;
    while all.len() < items {
        all.push(Item::User {
            text: format!("Step {turn}: tighten the error handling in the parser, with a test."),
            images: vec![],
            at: Some(1_759_400_000_000 + turn * 60_000),
            resume: None,
            aside: false,
        });
        for (n, len) in lengths.iter().enumerate() {
            all.push(Item::Tool {
                id: format!("call-{turn}-{n}"),
                title: "Run command".into(),
                detail: format!("cargo test -p parser --test requests case_{n} -- --nocapture"),
                output: log(*len),
                status: ToolStatus::Done,
            });
        }
        all.push(Item::Assistant {
            text: format!(
                "Step {turn} is in: the parser returns typed errors now.\n\n{}",
                "- `ParseError::Truncated` when the body ends early, with the line it ended on\n"
                    .repeat(6)
            ),
        });
        all.push(Item::TurnEnd {
            at: 1_759_400_000_000 + turn * 60_000 + 30_000,
            took_secs: 30,
        });
        turn += 1;
    }
    let card = Card {
        kind: Kind::Pr,
        title: "Typed errors".into(),
        number: Some(43),
        phase: Phase::Merged,
        ..Default::default()
    };
    all.insert(
        300,
        Item::Tool {
            id: pr_card::row_id("pr-43"),
            title: "Pull request".into(),
            detail: serde_json::to_string(&card).unwrap(),
            output: String::new(),
            status: ToolStatus::Done,
        },
    );
    trek.update(cx, |ws, _| {
        let live = ws.live.get_mut(&id).unwrap();
        live.items = trek_core::transcript::Transcript::unsaved(all);
        live.revision += 1;
        ws.start_test_remote();
    });
    id
}

/// The agent looks at the old pull request again: its card comes down to the end, and every item
/// after where it was has another place, which is its id on a phone.
fn look_at_the_old_pull_request(trek: &Trek, cx: &mut TestAppContext, id: &str) {
    trek.update(cx, |ws, cx| {
        let look = AgentEvent::ToolStarted {
            id: "look".into(),
            title: "Run command".into(),
            detail: "gh pr view 43".into(),
        };
        ws.apply_events(id, vec![look], cx);
    });
    let last = trek.read(cx, |ws, _| {
        let items = &ws.live[id].items;
        items
            .iter()
            .rposition(|i| matches!(i, Item::Tool { id, .. } if *id == pr_card::row_id("pr-43")))
            .map(|at| items.len() - at)
    });
    assert!(last.is_some_and(|n| n <= 2), "the card came down: {last:?}");
}

#[test]
fn a_phone_that_was_away_catches_up_with_a_long_thread_in_an_answer_that_gets_through() {
    run(async |cx| {
        let trek = open(cx);
        let id = long_thread(&trek, cx, 13_000);
        // Another computer has the whole thread open, so all of it is followed; the phone has its
        // end, and goes away.
        let whole = subscribe(&trek, cx, &id, None, None);
        let seen = subscribe(&trek, cx, &id, None, Some(60)).seq;
        let everything = on_the_wire(&id, whole.seq, whole.items.clone());
        eprintln!("{} items whole: {everything} bytes", whole.items.len());

        look_at_the_old_pull_request(&trek, cx, &id);
        let back = subscribe(&trek, cx, &id, Some(seen), Some(60));
        let (items, size) = (
            back.items.len(),
            on_the_wire(&id, back.seq, back.items.clone()),
        );
        eprintln!("catching up: {items} items, {size} bytes (a socket takes {SOCKET_LIMIT})");
        assert!(size < SOCKET_LIMIT / 4, "{items} items, {size} bytes");
        // It's the thread's end, whole: the phone can't be told only what changed.
        assert!(
            back.base > seen && back.more,
            "base {} seen {seen}",
            back.base
        );
        let len = trek.read(cx, |ws, _| ws.live[&id].items.len());
        assert_eq!(back.items.last().unwrap().id, format!("i{}", len - 1));
        assert!(items <= 65, "{items}");

        // From there on, only what's new.
        let again = subscribe(&trek, cx, &id, Some(back.seq), Some(60));
        assert!(again.base <= back.seq && again.items.is_empty());
    });
}

#[test]
fn many_items_changed_at_once_are_one_word_to_read_the_thread_again() {
    use trek_app::remote::tests::EVENTS_PUSHED;
    run(async |cx| {
        let trek = open(cx);
        let id = long_thread(&trek, cx, 13_000);
        subscribe(&trek, cx, &id, None, None);
        look_at_the_old_pull_request(&trek, cx, &id);
        EVENTS_PUSHED.with(|e| e.borrow_mut().clear());
        trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
        let sent = EVENTS_PUSHED.with(|e| e.take());
        eprintln!("one sync sent {} events", sent.len());
        assert!(
            matches!(&sent[..], [tr::HostEvent::ManyItems { thread_id, .. }] if *thread_id == id),
            "{} events",
            sent.len()
        );
        // A few changes still go as what they are.
        trek.update(cx, |ws, cx| {
            let said = AgentEvent::TextDelta("It was merged.".into());
            ws.apply_events(&id, vec![said], cx);
            ws.push_remote_changes(cx);
        });
        let sent = EVENTS_PUSHED.with(|e| e.take());
        assert!(
            !sent.is_empty() && sent.iter().all(|e| matches!(e, tr::HostEvent::Item { .. })),
            "{sent:?}"
        );
    });
}
