//! A card in the transcript for what a turn made in Paper: each frame it created or changed,
//! with a picture Trek asks Paper for itself, its name and size, and Open in Paper. Where the
//! tool rows above it say what the agent did ("Drew in Paper"), the card shows what's there.
//!
//! The card goes in when the agent says it's done with its frames (`finish_working_on_nodes`,
//! which Paper asks of every agent), or when the turn ends without that. Like a pull request's
//! card (`pr_card`) it is a transcript `Item::Tool` whose id starts [`ROW`], with the card as
//! JSON in its `detail`: it persists like any row, and its pictures are files in Trek's data
//! folder, so the card still shows them when Paper is closed.

use crate::paper::Frame;
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use trek_core::paper::{self, Does};
use trek_core::store::{Item, ToolStatus};

use crate::fluent;
use trek_i18n::{Said, t};

/// `Item::Tool` ids of this form are Paper cards.
pub const ROW: &str = "trek-paper:";

/// Whether a transcript row is a Paper card.
pub fn of_row(id: &str) -> Option<&str> {
    id.strip_prefix(ROW).filter(|k| !k.is_empty())
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Card {
    /// The Paper file the turn worked in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    #[serde(default)]
    pub file: String,
    /// The page its first frame is on, for Open in Paper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    #[serde(default)]
    pub frames: Vec<Frame>,
    /// The layers the turn touched, which Paper is asked about (`Workspace::paper_refresh`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// Paper is being asked for the frames and their pictures.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub loading: bool,
    /// Why Paper couldn't be asked (it was closed by then, say).
    #[serde(flatten, with = "saved_problem")]
    pub problem: Option<Said>,
    #[serde(default)]
    pub created_ms: i64,
}

/// [`Card::problem`] in the card's JSON: its English as `problem`, all an earlier build writes
/// and reads, and the message it came from beside it.
mod saved_problem {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use trek_i18n::Said;

    #[derive(Serialize, Deserialize)]
    struct Saved {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        problem_said: Option<Said>,
    }

    pub fn serialize<S: Serializer>(problem: &Option<Said>, s: S) -> Result<S::Ok, S::Error> {
        Saved {
            problem: problem.as_ref().map(ToString::to_string),
            problem_said: problem.clone(),
        }
        .serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Said>, D::Error> {
        let saved = Saved::deserialize(d)?;
        Ok(saved.problem_said.or(saved.problem.map(Said::from)))
    }
}

impl Card {
    /// Still waiting on Paper. A card whose asking was cut short (Trek quit) stops saying so.
    pub fn waiting(&self, now_ms: i64) -> bool {
        self.loading && now_ms - self.created_ms < 60_000
    }
}

/// The card a row holds.
pub fn read(id: &str, detail: &str) -> Option<Card> {
    of_row(id)?;
    serde_json::from_str(detail).ok()
}

/// The card at `ix`, rewritten by `f`; `true` when there was one.
pub fn edit(live: &mut crate::workspace::LiveThread, ix: usize, f: impl FnOnce(&mut Card)) -> bool {
    let Some(mut card) = live.items.get(ix).and_then(|i| match i {
        Item::Tool { id, detail, .. } => read(id, detail),
        _ => None,
    }) else {
        return false;
    };
    f(&mut card);
    if let Some(Item::Tool { detail, .. }) = live.items.get_mut(ix) {
        if let Ok(json) = serde_json::to_string(&card) {
            *detail = json;
        }
    }
    true
}

/// What the Paper calls in `items` since the last card (or the last message of the user's) made
/// or changed: the file, the layers by id, and the artboards whose creation said their name and
/// size. `None` when they drew nothing.
fn drawn(items: &[Item]) -> Option<Card> {
    let from = items
        .iter()
        .rposition(|i| match i {
            Item::User { aside, .. } => !aside,
            Item::Tool { id, .. } => of_row(id).is_some(),
            _ => false,
        })
        .map_or(0, |ix| ix + 1);
    let mut card = Card::default();
    let mut gone: Vec<String> = vec![];
    for item in &items[from..] {
        let Item::Tool {
            title,
            detail,
            output,
            status: ToolStatus::Done,
            ..
        } = item
        else {
            continue;
        };
        let does = paper::does(title);
        if !matches!(does, Some(Does::Draws | Does::Deletes)) {
            continue;
        }
        if let Some((id, name)) = paper::file_of(output) {
            card.file_id = Some(id);
            card.file = name;
        } else if card.file_id.is_none() {
            card.file_id = paper::file_asked(detail);
        }
        let touched = paper::touched(title, detail, output);
        if does == Some(Does::Deletes) {
            gone.extend(touched);
            continue;
        }
        if paper::tool(title) == Some("create_artboard") {
            card.frames.extend(created(output));
        }
        for id in touched {
            if !card.nodes.contains(&id) {
                card.nodes.push(id);
            }
        }
    }
    card.nodes.retain(|id| !gone.contains(id));
    card.frames.retain(|f| !gone.contains(&f.id));
    card.frames.truncate(crate::paper::MOST_FRAMES);
    (!card.nodes.is_empty()).then_some(card)
}

/// The artboard a `create_artboard` result says it made.
fn created(output: &str) -> Option<Frame> {
    serde_json::Deserializer::from_str(output)
        .into_iter::<Value>()
        .map_while(Result::ok)
        .find(|v| v.get("file").is_none() && v["id"].is_string())
        .map(|v| Frame {
            id: v["id"].as_str().unwrap_or_default().to_string(),
            name: v["name"].as_str().unwrap_or_default().to_string(),
            width: v["width"].as_f64().map_or(0, |n| n.round().max(0.) as u32),
            height: v["height"].as_f64().map_or(0, |n| n.round().max(0.) as u32),
            shot: None,
        })
}

/// Put the card in for what the turn has drawn so far, if anything: the new row's id.
fn settle(live: &mut crate::workspace::LiveThread, now_ms: i64) -> Option<String> {
    let mut card = drawn(&live.items)?;
    card.loading = true;
    card.created_ms = now_ms;
    let taken = |row: &str| {
        live.items
            .iter()
            .any(|i| matches!(i, Item::Tool { id, .. } if id == row))
    };
    let mut row = format!("{ROW}{now_ms}");
    let mut n = 1;
    while taken(&row) {
        n += 1;
        row = format!("{ROW}{now_ms}~{n}");
    }
    live.streaming = None;
    live.items.push(Item::Tool {
        id: row.clone(),
        title: "Paper".into(),
        detail: serde_json::to_string(&card).unwrap_or_default(),
        output: String::new(),
        status: ToolStatus::Done,
    });
    Some(row)
}

/// A call finished: when it's the agent saying it's done in Paper, the card for what it drew
/// goes in after it. The new card's row id, for `Workspace::paper_refresh`.
pub fn tool_finished(
    live: &mut crate::workspace::LiveThread,
    call_id: &str,
    ok: bool,
) -> Option<String> {
    let done = ok
        && live.items.iter().rev().any(|i| {
            matches!(i, Item::Tool { id, title, .. }
                if id == call_id && paper::does(title) == Some(Does::Finishes))
        });
    done.then(|| settle(live, crate::pr_card::now_ms()))
        .flatten()
}

/// The turn ended: what it drew in Paper without saying it was done gets its card now.
pub fn turn_ended(live: &mut crate::workspace::LiveThread) -> Option<String> {
    settle(live, crate::pr_card::now_ms())
}

/// What the card says in a line (a phone, a plain list): "2 frames in Scratchpad: Landing, Card".
pub fn summary(card: &Card) -> String {
    let names: Vec<&str> = card
        .frames
        .iter()
        .map(|f| f.name.as_str())
        .filter(|n| !n.is_empty())
        .collect();
    let what = match card.frames.len() {
        0 => "Worked".to_string(),
        1 => "1 frame".to_string(),
        n => format!("{n} frames"),
    };
    let place = if card.file.is_empty() {
        "in Paper".to_string()
    } else {
        format!("in Paper, {}", card.file)
    };
    if names.is_empty() {
        format!("{what} {place}")
    } else {
        format!("{what} {place}: {}", names.join(", "))
    }
}

/// "1440 × 900", or nothing for a frame Paper hasn't measured.
fn size_label(frame: &Frame) -> String {
    match (frame.width, frame.height) {
        (0, _) | (_, 0) => String::new(),
        (w, h) => format!("{w} × {h}"),
    }
}

const CARD_W: f32 = 600.;
/// A frame's picture: this tall, as wide as its shape asks within these.
const SHOT_H: f32 = 132.;
const SHOT_W: (f32, f32) = (96., 264.);

/// How wide a frame's tile is, from its shape.
fn tile_width(frame: &Frame) -> f32 {
    if frame.width == 0 || frame.height == 0 {
        return 176.;
    }
    (SHOT_H * frame.width as f32 / frame.height as f32).clamp(SHOT_W.0, SHOT_W.1)
}

/// Paper's mark, for the card and Settings.
pub fn logo(size: f32, cx: &App) -> AnyElement {
    img(crate::ui::logo_file(cx.theme().mode.is_dark(), "paper"))
        .size(px(size))
        .flex_none()
        .into_any_element()
}

/// The card for transcript item `ix`.
pub fn card(ix: usize, card: &Card, cx: &App) -> AnyElement {
    card_missing(ix, card, &[], cx)
}

/// `card`, with why each frame's picture isn't here, for one on another machine.
pub(crate) fn card_missing(
    ix: usize,
    card: &Card,
    missing: &[Option<crate::there::Missing>],
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let dark = theme.mode.is_dark();
    let fg = theme.foreground;
    let muted = theme.muted_foreground;
    let fill = if dark {
        theme.background.blend(fg.opacity(0.03))
    } else {
        theme.background
    };
    let hair = fluent::stroke(fg.opacity(if dark { 0.12 } else { 0.105 }), cx);
    let band = fg.opacity(if dark { 0.045 } else { 0.034 });
    let waiting = card.waiting(crate::pr_card::now_ms());
    let link = card
        .file_id
        .as_deref()
        .map(|file| paper::link(file, card.page.as_deref()));
    let shots: Vec<PathBuf> = card
        .frames
        .iter()
        .filter_map(|f| f.shot.as_ref().map(PathBuf::from))
        .filter(|p| p.exists())
        .collect();
    let head = h_flex()
        .w_full()
        .gap(px(8.))
        .px(px(12.))
        .pt(px(8.))
        .pb(px(8.))
        .child(logo(16., cx))
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(6.))
                .text_size(px(text::LABEL))
                .child(div().font_medium().child("Paper"))
                .when(!card.file.is_empty(), |el| {
                    el.child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(muted)
                            .child(card.file.clone()),
                    )
                }),
        )
        .when_some(link, |el, link| {
            el.child(
                Button::new(("paper-open", ix))
                    .small()
                    .ghost()
                    .label(t!("paper-card-open"))
                    .icon(Icon::new(crate::assets::Lucide::ArrowUpRight))
                    .on_click(move |_, _, cx| cx.open_url(&link)),
            )
        });
    let tiles = card.frames.iter().enumerate().map(|(n, frame)| {
        let width = tile_width(frame);
        let shot = frame
            .shot
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.exists());
        let at = shot
            .as_ref()
            .and_then(|s| shots.iter().position(|p| p == s))
            .unwrap_or(0);
        let all = shots.clone();
        let missing = missing.get(n).cloned().flatten();
        let picture = div()
            .id(SharedString::from(format!("paper-frame-{ix}-{n}")))
            .test_support()
            .w(px(width))
            .h(px(SHOT_H))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(fluent::control(radius::CONTROL)))
            .border_1()
            .border_color(hair)
            .bg(band)
            .overflow_hidden()
            .map(|el| match shot {
                Some(path) => el
                    .cursor_pointer()
                    .child(
                        img(path)
                            .w(px(width))
                            .h(px(SHOT_H))
                            .object_fit(ObjectFit::Contain),
                    )
                    .on_click(move |_, window, cx| {
                        crate::image_preview::open(all.clone(), at, window, cx)
                    }),
                // No picture (yet): the frame's own shape, empty.
                None => el
                    .child(
                        Icon::new(match missing {
                            Some(_) => crate::assets::Lucide::ImageOff,
                            None => crate::assets::Lucide::Image,
                        })
                        .size(px(16.))
                        .text_color(muted.opacity(if waiting { 0.9 } else { 0.5 })),
                    )
                    .when_some(missing, |el, missing| {
                        el.cursor_pointer()
                            .tip(missing.says())
                            .on_click(move |_, _, cx| missing.try_again(cx))
                    }),
            });
        v_flex()
            .w(px(width))
            .flex_none()
            .gap(px(4.))
            .child(picture)
            .child(
                v_flex()
                    .w_full()
                    .child(div().truncate().text_size(px(text::LABEL)).child(
                        if frame.name.is_empty() {
                            t!("paper-card-frame")
                        } else {
                            frame.name.clone()
                        },
                    ))
                    .child(
                        div()
                            .text_size(px(text::META))
                            .text_color(muted)
                            .child(size_label(frame)),
                    ),
            )
    });
    // What the card has to say when it has no frames to show, or couldn't get their pictures.
    let line = if waiting && card.frames.is_empty() {
        Some(t!("paper-card-loading"))
    } else if card.frames.is_empty() {
        Some(match &card.problem {
            Some(why) => t!("paper-card-not-said", why = why.shown()),
            None => t!("paper-card-no-frame"),
        })
    } else if shots.is_empty() && !waiting {
        card.problem
            .as_ref()
            .map(|why| t!("paper-card-no-pictures", why = why.shown()))
    } else {
        None
    };
    v_flex()
        .id(("paper-card", ix))
        .test_support()
        .w_full()
        .max_w(px(CARD_W))
        .mt(px(2.))
        .mb(px(8.))
        .rounded(px(fluent::surface(radius::CARD)))
        .border_1()
        .border_color(hair)
        .bg(fill)
        .overflow_hidden()
        .child(head)
        .when(!card.frames.is_empty(), |el| {
            el.child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .items_start()
                    .gap(px(12.))
                    .px(px(12.))
                    .pb(px(12.))
                    .children(tiles),
            )
        })
        .when_some(line, |el, line| {
            el.child(
                div()
                    .id(("paper-card-note", ix))
                    .test_support()
                    .px(px(12.))
                    .pb(px(12.))
                    .text_size(px(text::LABEL))
                    .text_color(muted)
                    .child(line),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{Card, ROW, created, drawn, of_row, read, summary, tile_width};
    use crate::paper::Frame;
    use trek_core::store::{Item, ToolStatus};

    const FILE: &str = r#"{"file":{"id":"01M8","name":"Scratchpad"},"contentHash":{}}"#;

    fn call(tool: &str, detail: &str, output: &str) -> Item {
        Item::Tool {
            id: format!("call-{tool}"),
            title: format!("mcp__paper__{tool}"),
            detail: detail.into(),
            output: output.into(),
            status: ToolStatus::Done,
        }
    }

    fn user(text: &str) -> Item {
        Item::User {
            text: text.into(),
            images: vec![],
            at: None,
            resume: None,
            aside: false,
        }
    }

    #[test]
    fn a_turns_drawing_becomes_one_card_of_its_frames() {
        let made = format!(
            "{FILE}\n{}",
            r#"{"id":"6-0","name":"Hello","width":320,"height":200}"#
        );
        let wrote = format!(
            "{FILE}\n{}",
            r#"{"createdNodes":[{"id":"7-0","name":"Text"}]}"#
        );
        let mut items = vec![
            user("Make a hello frame in Paper"),
            call("get_guide", r#"{"topic":"paper-mcp-instructions"}"#, "…"),
            call("get_basic_info", "{}", FILE),
            call(
                "create_artboard",
                r#"{"fileId":"01M8","name":"Hello"}"#,
                &made,
            ),
            call(
                "write_html",
                r#"{"fileId":"01M8","targetNodeId":"6-0","mode":"insert-children","html":"<p>Hi</p>"}"#,
                &wrote,
            ),
        ];
        let card = drawn(&items).expect("it drew");
        assert_eq!(card.file_id.as_deref(), Some("01M8"));
        assert_eq!(card.file, "Scratchpad");
        assert_eq!(card.nodes, ["6-0", "7-0"]);
        assert_eq!(
            card.frames,
            [Frame {
                id: "6-0".into(),
                name: "Hello".into(),
                width: 320,
                height: 200,
                shot: None
            }]
        );
        assert_eq!(summary(&card), "1 frame in Paper, Scratchpad: Hello");
        // Reading alone makes no card; nor does what was drawn and then deleted.
        assert_eq!(drawn(&items[..3]), None);
        items.push(call(
            "delete_nodes",
            r#"{"fileId":"01M8","nodeIds":["6-0","7-0"]}"#,
            FILE,
        ));
        assert_eq!(drawn(&items), None);
        // A card already in the transcript, or the user's next message, starts the count again.
        items.pop();
        items.push(Item::Tool {
            id: format!("{ROW}1"),
            title: "Paper".into(),
            detail: serde_json::to_string(&card).unwrap(),
            output: String::new(),
            status: ToolStatus::Done,
        });
        assert_eq!(drawn(&items), None);
        assert_eq!(
            read(&format!("{ROW}1"), &serde_json::to_string(&card).unwrap()),
            Some(card)
        );
    }

    /// A card an earlier build saved is read, and what's saved now has the words it reads.
    #[test]
    fn a_problem_is_read_by_earlier_builds_and_from_them() {
        let row = format!("{ROW}1");
        let earlier = read(
            &row,
            r#"{"file":"Scratchpad","problem":"Paper is closed."}"#,
        )
        .unwrap();
        assert_eq!(earlier.problem, Some("Paper is closed.".into()));
        assert_eq!(read(&row, "{}").unwrap().problem, None);
        let card = Card {
            problem: Some(trek_i18n::said!("paper-not-reached")),
            ..Card::default()
        };
        let saved = serde_json::to_string(&card).unwrap();
        let json: serde_json::Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(json["problem"], "Paper isn't reached from this run.");
        assert_eq!(read(&row, &saved), Some(card));
    }

    #[test]
    fn rows_and_shapes() {
        assert_eq!(of_row("trek-paper:1796"), Some("1796"));
        assert_eq!(of_row("trek-pr:1"), None);
        assert_eq!(of_row(ROW), None);
        assert_eq!(created("OK"), None);
        let wide = Frame {
            width: 1440,
            height: 300,
            ..Frame::default()
        };
        let tall = Frame {
            width: 390,
            height: 844,
            ..Frame::default()
        };
        assert_eq!(tile_width(&wide), 264.);
        assert_eq!(tile_width(&tall), 96.);
        assert_eq!(tile_width(&Frame::default()), 176.);
        // A card left asking when Trek quit stops saying so.
        let stale = Card {
            loading: true,
            created_ms: 0,
            ..Card::default()
        };
        assert!(!stale.waiting(120_000) && stale.waiting(5_000));
    }
}
