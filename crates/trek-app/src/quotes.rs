//! A chip emphasizes the selected words. The same short flanks locate them for the agent.
use crate::scale::{radius, text};
use crate::ui::{KeyboardReachable as _, Tip as _};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex};
use gpui_kit::*;
use std::borrow::Cow;
use trek_core::orchestrate::plain_preview;
pub use trek_core::quotes::{Quote, prepend, split};
use trek_core::store::Item;
use unicode_segmentation::UnicodeSegmentation as _;

const PREVIEW: usize = 30;

// All offsets are into the text the participant rendered. In particular, previous
// quotes and Trek's instructions at the end of a user message aren't occurrences.
fn source(item: &Item) -> Option<(&'static str, Cow<'_, str>)> {
    match item {
        Item::Assistant { text } => Some(("assistant", Cow::Borrowed(text))),
        Item::User { text, .. } => {
            let sent = crate::ide::ai::context::split(trek_core::restate::as_written(text));
            let words = split(sent.said).1;
            let words = trek_core::media::split_attached(words, |_| true).0;
            let words = if words.contains('\r') {
                Cow::Owned(words.replace("\r\n", "\n").replace('\r', "\n"))
            } else {
                Cow::Borrowed(words)
            };
            Some(("user", words))
        }
        _ => None,
    }
}

/// The words on one side of a passage of an answer as they read on screen, in one line, with a
/// space at the join where they had one. After the passage, the rest of its line has no mark of
/// a line's start: a `>` there is the text's own.
fn unmarked(s: &str, left: bool) -> String {
    let plain = |s: &str| plain_preview(s, usize::MAX);
    if left {
        let s = s.trim_end_matches(['*', '`']);
        let join = if s.ends_with(char::is_whitespace) {
            " "
        } else {
            ""
        };
        return plain(s) + join;
    }
    let (rest, below) = s.split_once('\n').unwrap_or((s, ""));
    let rest = rest.trim_start_matches(['*', '`']);
    let rest = rest.replace("**", "").replace('`', "");
    format!("{} {}", rest.trim_end(), plain(below))
}

/// What's beside a passage `who` wrote: an answer is Markdown, the user's words are as typed.
fn beside(who: &str, s: &str, left: bool) -> String {
    if who == "assistant" {
        flank(&unmarked(s, left), left)
    } else {
        flank(s, left)
    }
}

/// Take the nearest whole words, including punctuation, without breaking a
/// grapheme or including a huge unbroken URL. Preserve spacing at the join.
fn flank(s: &str, left: bool) -> String {
    let mut parts = s.split_word_bounds();
    let (mut size, mut words) = (0, 0);
    let mut kept = Vec::new();
    let mut cut = false;
    while let Some(piece) = if left {
        parts.next_back()
    } else {
        parts.next()
    } {
        let blank = piece.trim().is_empty();
        let part = if blank { " " } else { piece };
        size += part.graphemes(true).take(20).count();
        if !blank && !part.chars().all(|c| c.is_ascii_punctuation()) {
            words += 1;
        }
        if words > 3 || size > 19 {
            cut = true;
            break;
        }
        kept.push(part);
    }
    if left {
        kept.reverse();
    }
    let line = kept.concat();
    let line = if left {
        line.trim_start()
    } else {
        line.trim_end()
    };
    match (left, cut) {
        (_, false) => line.into(),
        (true, true) => {
            let bare = line.trim_start_matches(['.', '…']);
            // The dots of a name (`.git`, `../src`) stay; a sentence's end or an ellipsis goes.
            let named = matches!(&line[..line.len() - bare.len()], "." | "..")
                && !bare.starts_with(char::is_whitespace);
            format!("…{}", if named { line } else { bare.trim_start() })
        }
        (false, true) => format!("{}…", line.trim_end_matches(['.', '…'])),
    }
}

/// Positions in the transcript, kept locally only until the action is chosen.
#[derive(Clone, Copy)]
pub struct Span {
    pub start: (usize, usize),
    pub end: (usize, usize),
}

pub fn contextual(text: String, span: Option<Span>, items: &[Item]) -> Quote {
    let mut quote = Quote {
        // A block of an answer ends its line, even when the selection stops inside it.
        text: text.trim_end_matches('\n').into(),
        ..Default::default()
    };
    let Some(Span {
        start: (first, lo),
        end: (last, hi),
    }) = span
    else {
        return quote;
    };
    let Some((who, start)) = items.get(first).and_then(source) else {
        return quote;
    };
    quote.from = who.into();
    let short = quote.text.graphemes(true).nth(PREVIEW).is_none();
    if short && let Some(left) = start.get(..lo) {
        quote.before = beside(who, left, true);
    }
    if first != last {
        if let Some((other, end)) = items.get(last).and_then(source) {
            quote.from = format!("{who} to {other}");
            if short && let Some(right) = end.get(hi..) {
                quote.after = beside(other, right, false);
            }
        }
        return quote;
    }
    if short && let Some(right) = start.get(hi..) {
        quote.after = beside(who, right, false);
    }
    // The exact Markdown span can include markup inside the selected words.
    let Some(needle) = start.get(lo..hi).filter(|s| !s.is_empty()) else {
        return quote;
    };
    let count = |s: &str| s.matches(needle).count();
    let in_message = count(&start);
    let here = count(&start[..lo]) + 1;
    let (mut ordinal, mut total) = (here, in_message);
    for (ix, item) in items.iter().enumerate() {
        if ix != first
            && let Some((_, words)) = source(item)
        {
            let n = count(&words);
            total += n;
            if ix < first {
                ordinal += n;
            }
        }
    }
    if in_message > 1 {
        quote
            .from
            .push_str(&format!(", occurrence {here} of {in_message} in message"));
    }
    if total > in_message {
        quote.from.push_str(&format!(
            ", occurrence {ordinal} of {total} in conversation"
        ));
    }
    quote
}

fn preview(quote: &Quote) -> (String, std::ops::Range<usize>) {
    let mut label = String::new();
    let mut length = 0;
    let mut last_space = None;
    for word in quote.text.split_whitespace() {
        if length > 0 {
            if length >= PREVIEW {
                label.push('…');
                return (label.clone(), 0..label.len());
            }
            last_space = Some(label.len());
            label.push(' ');
            length += 1;
        }
        for g in word.graphemes(true) {
            if length >= PREVIEW {
                if let Some(space) = last_space {
                    label.truncate(space);
                }
                label.push('…');
                return (label.clone(), 0..label.len());
            }
            label.push_str(g);
            length += 1;
        }
    }
    let mut full = quote.before.clone();
    if !full.is_empty() && quote.text.starts_with(char::is_whitespace) && !full.ends_with(' ') {
        full.push(' ');
    }
    let range = full.len()..full.len() + label.len();
    full.push_str(&label);
    if !quote.after.is_empty()
        && quote.text.ends_with(char::is_whitespace)
        && !quote.after.starts_with(' ')
    {
        full.push(' ');
    }
    full.push_str(&quote.after);
    (full, range)
}

pub fn chip(
    id: impl Into<ElementId>,
    quote: &Quote,
    remove: Option<AnyElement>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    let (label, selected) = preview(quote);
    let emphasis = HighlightStyle {
        font_weight: Some(FontWeight::SEMIBOLD),
        color: Some(theme.foreground),
        ..Default::default()
    };
    h_flex()
        .id(id.into())
        .test_support()
        .max_w_full()
        .h(px(28.))
        .rounded(px(crate::fluent::control(radius::BUTTON)))
        .bg(crate::composer::look::chip_fill(cx))
        .border_1()
        .border_color(theme.border)
        .pl(px(8.))
        .pr(px(if remove.is_some() { 2. } else { 9. }))
        .gap(px(6.))
        .text_size(px(text::LABEL))
        .text_color(theme.foreground)
        .child(
            Icon::new(crate::assets::Lucide::Quote)
                .size(px(13.))
                .text_color(theme.muted_foreground),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.muted_foreground)
                .child(StyledText::new(label).with_highlights([(selected, emphasis)])),
        )
        .children(remove)
        .tip(quote.text.clone())
        .into_any_element()
}

pub fn remove_button(i: usize, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    h_flex()
        .id(("remove-quote", i))
        .role(Role::Button)
        .aria_label(trek_i18n::t!("quote-remove"))
        .keyboard_reachable(cx)
        .size(px(22.))
        .justify_center()
        .rounded_md()
        .cursor_pointer()
        .text_color(theme.muted_foreground)
        .hover(|s| {
            s.bg(theme.foreground.opacity(0.09))
                .text_color(theme.foreground)
        })
        .child(Icon::new(IconName::Close).size(px(12.)))
}

#[cfg(test)]
mod tests {
    use super::{Quote, Span, beside, contextual, flank, preview};
    use trek_core::store::Item;

    fn answer(text: &str) -> Item {
        Item::Assistant { text: text.into() }
    }

    #[test]
    fn repeated_words_are_located_in_the_message_and_conversation() {
        let s = "Past the bridge, take the bridge on the left.";
        let lo = s.rfind("bridge").unwrap();
        let span = Span {
            start: (1, lo),
            end: (1, lo + 6),
        };
        let q = contextual("bridge".into(), Some(span), &[answer("bridge"), answer(s)]);
        assert_eq!(
            q.from,
            "assistant, occurrence 2 of 2 in message, occurrence 3 of 3 in conversation"
        );
        assert_eq!(q.before, "…bridge, take the ");
        assert_eq!(q.after, " on the left.");
        let (label, strong) = preview(&q);
        assert_eq!(&label[strong], "bridge");
        assert_eq!(label, "…bridge, take the bridge on the left.");
        assert_eq!(
            flank(" to the lookout. Mark the turn.", false),
            " to the lookout…"
        );
        assert_eq!(
            flank("It splits in two. The left bran", true),
            "…The left bran"
        );
        let part = Span {
            start: (0, 0),
            end: (0, 3),
        };
        let q = contextual("Res\n".into(), Some(part), &[answer("Result")]);
        assert_eq!(preview(&q), ("Result".into(), 0..3));
        let part = Span {
            start: (0, 0),
            end: (0, 4),
        };
        let q = contextual("the ".into(), Some(part), &[answer("the bridge")]);
        assert_eq!(preview(&q).0, "the bridge");
        let padded = Quote {
            before: "the".into(),
            text: " bridge\n".into(),
            after: "ahead".into(),
            ..Default::default()
        };
        assert_eq!(preview(&padded), ("the bridge ahead".into(), 4..10));
    }

    #[test]
    fn context_stops_at_the_message_and_a_cross_message_quote_keeps_both_speakers() {
        let items = [
            Item::User {
                text: "First word".into(),
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            },
            answer("Next line"),
        ];
        let q = contextual(
            "First".into(),
            Some(Span {
                start: (0, 0),
                end: (0, 5),
            }),
            &items,
        );
        assert_eq!(preview(&q), ("First word".into(), 0..5));
        let q = contextual(
            "line".into(),
            Some(Span {
                start: (1, 5),
                end: (1, 9),
            }),
            &items,
        );
        assert_eq!(preview(&q), ("Next line".into(), 5..9));
        let q = contextual(
            "word\nNext".into(),
            Some(Span {
                start: (0, 6),
                end: (1, 4),
            }),
            &items,
        );
        assert_eq!(preview(&q), ("First word Next line".into(), 6..15));
        assert_eq!(q.from, "user to assistant");
        assert_eq!(flank("let result = ", true), "let result = ");
        assert_eq!(flank("();\nreturn result", false), "(); return result");
        // A cut drops the end of the sentence before, not the start of a name.
        assert_eq!(flank("Inspect .git/config ", true), "….git/config ");
        assert_eq!(flank("Look in ../src/lib/main ", true), "…../src/lib/main ");
        assert_eq!(flank("It ends here. Then it goes ", true), "…Then it goes ");
        assert_eq!(flank("so wait...what is this ", true), "…what is this ");
    }

    #[test]
    fn the_words_around_an_answers_passage_come_without_markdown_marks() {
        let left = |s| beside("assistant", s, true);
        let right = |s| beside("assistant", s, false);
        assert_eq!(left("- **Settings** come from `"), "Settings come from ");
        assert_eq!(left("fails fast.\n\n```rust\n"), "fails fast. ");
        assert_eq!(left("One.\n\n## "), "One. ");
        assert_eq!(
            right("** fast.\n\n```rust\nfn main() {}\n```"),
            " fast. fn main() {}"
        );
        assert_eq!(right(" > b\n- `c`"), " > b c");
        // What the user typed shows as it is.
        assert_eq!(beside("user", "a **b** ", true), "a **b** ");
    }

    #[test]
    fn previews_keep_graphemes_and_omit_context_for_long_quotes() {
        let show = |s: &str| {
            preview(&Quote {
                text: s.into(),
                ..Default::default()
            })
            .0
        };
        assert_eq!(
            show("The ridge trail stays above the trees"),
            "The ridge trail stays above…"
        );
        assert_eq!(show("one\n two"), "one two");
        for g in ["山", "か\u{3099}", "👩🏽‍💻", "🇨🇦", "👨‍👩‍👧"] {
            let text = g.repeat(31);
            let q = contextual(
                text.clone(),
                Some(Span {
                    start: (0, 1),
                    end: (0, 1 + text.len()),
                }),
                &[answer(&format!("a{text}b"))],
            );
            assert!(q.before.is_empty() && q.after.is_empty());
            assert_eq!(preview(&q).0, format!("{}…", g.repeat(30)));
            assert_eq!(flank(&text, true), format!("…{}", g.repeat(3)));
        }
    }
}
