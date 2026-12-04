//! Paper in a thread: its calls read as what they did, and what a turn drew gets a card of its
//! frames once the agent says it's done (`paper_card`).

mod common;

use common::{open, run};
use trek_core::RunState;
use trek_core::store::{Item, ToolStatus};

#[test]
fn a_turn_in_paper_leaves_a_card_of_its_frames() {
    run(async |cx| {
        let trek = open(cx);
        assert!(
            !trek_app::paper::reachable(),
            "an isolated run never talks to the Paper on this computer"
        );
        let id = trek.send(cx, "mock:paper");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.render(cx);

        let items = trek.items(cx, &id);
        let cards: Vec<trek_app::paper_card::Card> = items
            .iter()
            .filter_map(|i| match i {
                Item::Tool { id, detail, .. } => trek_app::paper_card::read(id, detail),
                _ => None,
            })
            .collect();
        assert_eq!(cards.len(), 1, "one card for the turn: {items:?}");
        let card = &cards[0];
        assert_eq!(card.file, "Scratchpad");
        assert_eq!(card.file_id.as_deref(), Some("01MOCKPAPERFILE"));
        let frames: Vec<(&str, u32, u32)> = card
            .frames
            .iter()
            .map(|f| (f.name.as_str(), f.width, f.height))
            .collect();
        assert_eq!(frames, [("Hello World", 480, 320), ("Mobile", 390, 844)]);
        assert_eq!(
            trek_app::paper_card::summary(card),
            "2 frames in Paper, Scratchpad: Hello World, Mobile"
        );
        // This run can't reach Paper: the card stops waiting and keeps what the calls said.
        trek.wait_until(cx, "the card to settle", |trek, cx| {
            trek.items(cx, &id).iter().any(|i| match i {
                Item::Tool { id, detail, .. } => {
                    trek_app::paper_card::read(id, detail).is_some_and(|c| !c.loading)
                }
                _ => false,
            })
        })
        .await;

        // The card comes right after the agent says it's done, before its closing words.
        let card_at = items
            .iter()
            .position(|i| matches!(i, Item::Tool { id, .. } if trek_app::paper_card::of_row(id).is_some()))
            .expect("the card");
        assert!(
            matches!(&items[card_at - 1], Item::Tool { title, status: ToolStatus::Done, .. }
                if title == "mcp__paper__finish_working_on_nodes"),
            "{items:?}"
        );
        assert!(
            matches!(&items[card_at + 1], Item::Assistant { .. }),
            "{items:?}"
        );
        assert!(
            trek.visible(cx, ("paper-card", card_at)),
            "the card is drawn"
        );
        assert!(
            trek.rows(cx).iter().any(|r| r.trim() == "paper-card"),
            "{:?}",
            trek.rows(cx)
        );

        // The call that loaded Paper's tools says so, in words.
        let loaded = items
            .iter()
            .find_map(|i| match i {
                Item::Tool { title, detail, .. } if title == "ToolSearch" => {
                    Some(trek_app::activity::op(title, detail, None))
                }
                _ => None,
            })
            .expect("the call for Paper's tools");
        assert_eq!(loaded.verb, "Loaded Paper's tools");
        assert!(
            loaded.text.starts_with("get_guide, get_basic_info"),
            "{}",
            loaded.text
        );

        // Its calls read as what they did in Paper, not as raw tool names.
        let op = |tool: &str, detail: &str| {
            trek_app::activity::op(&format!("mcp__paper__{tool}"), detail, None)
        };
        let made = op(
            "create_artboard",
            r#"{"fileId":"01M","name":"Hello World"}"#,
        );
        assert_eq!(
            (made.verb.as_str(), made.text.as_str()),
            ("Created an artboard in Paper", "Hello World")
        );
        assert_eq!(op("write_html", r#"{"html":"<h1>Hi</h1>"}"#).text, "");
        assert_eq!(
            trek_app::activity::phrase("mcp__paper__write_html", "{}", None),
            "Designing in Paper"
        );
    });
}
