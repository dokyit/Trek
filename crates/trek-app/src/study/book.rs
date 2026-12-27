//! A book the tutor wrote (`books/<slug>/`), read in Trek: its chapters down the side, each with
//! a tick once read, and the open chapter as a page. A chapter is Markdown with the tutor's own
//! blocks in it: `trek-study` questions (graded on the card, since no tutor waits on them here),
//! `trek-cards` recall cards (drawn as cards that turn over), `trek-viz` diagrams and `trek-html`
//! demos. "Ask about this chapter" opens a Learn session with the chapter as material.

use crate::scale::text;
use crate::workspace::{Route, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use trek_core::study::books::{self, Book};
use trek_core::study::{self, Kind};
use trek_i18n::t;

use crate::assets::Lucide as L;
use crate::ui::Tip as _;

/// The chapter list's width.
const SIDE: f32 = 248.;
/// The page's measure.
const PAGE: f32 = 720.;

pub struct BookPage {
    workspace: Entity<Workspace>,
    focus: FocusHandle,
    dir: PathBuf,
    book: Option<Book>,
    /// The open chapter (an index into `book.chapters`) and its text, with its blocks expanded.
    open: Option<usize>,
    body: Option<String>,
    loaded: bool,
    scroll: ScrollHandle,
    _read: Option<Task<()>>,
}

impl BookPage {
    pub fn new(workspace: Entity<Workspace>, dir: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            workspace,
            focus: cx.focus_handle(),
            dir,
            book: None,
            open: None,
            body: None,
            loaded: false,
            scroll: ScrollHandle::new(),
            _read: None,
        };
        this.reload(cx);
        this
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// Read the book, and open the chapter the learner was last on (or the first).
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let dir = self.dir.clone();
        let want = self.open;
        let read = cx.background_spawn(async move {
            let book = books::read(&dir);
            let open = book.as_ref().and_then(|b| {
                want.filter(|i| *i < b.chapters.len()).or_else(|| {
                    let last = books::last(&dir);
                    last.and_then(|l| b.chapters.iter().position(|c| c.file == l))
                        .or_else(|| b.chapters.iter().position(|c| c.exists))
                })
            });
            let body = book
                .as_ref()
                .zip(open)
                .and_then(|(b, i)| chapter_text(&b.chapters[i].path));
            (book, open, body)
        });
        self._read = Some(cx.spawn(async move |this, cx| {
            let (book, open, body) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.book = book;
                this.open = open;
                this.body = body;
                this.loaded = true;
                cx.notify();
            });
        }));
    }

    /// Open chapter `i`: read it, remember it as where the learner is, and go to its top.
    fn open_chapter(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(chapter) = self.book.as_ref().and_then(|b| b.chapters.get(i)).cloned() else {
            return;
        };
        let dir = self.dir.clone();
        let read = cx.background_spawn(async move {
            let _ = books::set_last(&dir, &chapter.file);
            chapter_text(&chapter.path)
        });
        self.open = Some(i);
        self.scroll.set_offset(point(px(0.), px(0.)));
        self._read = Some(cx.spawn(async move |this, cx| {
            let body = read.await;
            let _ = this.update(cx, |this, cx| {
                this.body = body;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Tick chapter `i` read (or not), then, when it was ticked from the page's foot, go on to the
    /// next one.
    fn set_read(&mut self, i: usize, read: bool, then_next: bool, cx: &mut Context<Self>) {
        let Some(book) = self.book.as_mut() else {
            return;
        };
        let Some(chapter) = book.chapters.get_mut(i) else {
            return;
        };
        chapter.read = read;
        let file = chapter.file.clone();
        let _ = books::mark_read(&self.dir, &file, read);
        crate::privacy::count_action("study-book-read");
        let next = (i + 1..book.chapters.len()).find(|j| book.chapters[*j].exists);
        if then_next && let Some(j) = next {
            self.open_chapter(j, cx);
        }
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ws = self.workspace.clone();
        let (title, facts) = match &self.book {
            Some(b) => {
                let read = b.chapters.iter().filter(|c| c.read).count();
                (
                    b.title.clone(),
                    t!("study-book-progress", read = read, total = b.chapters.len()),
                )
            }
            None => (t!("study-kind-book"), String::new()),
        };
        let progress = self.book.as_ref().map(|b| {
            let n = b.chapters.len().max(1) as f32;
            b.chapters.iter().filter(|c| c.read).count() as f32 / n
        });
        let dir = self.dir.clone();
        h_flex()
            .w_full()
            .gap(px(12.))
            .px(px(24.))
            .pt(px(24.))
            .pb(px(12.))
            .border_b_1()
            .border_color(theme.foreground.opacity(0.06))
            .child(
                Button::new("study-book-back")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::ArrowLeft))
                    .tooltip(t!("study-back-tip"))
                    .on_click(move |_, _, cx| {
                        ws.update(cx, |ws, cx| ws.navigate(Route::Study, cx))
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(text::TITLE))
                            .font_semibold()
                            .child(title),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .id("study-book-progress")
                                    .test_support()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(facts),
                            )
                            .children(progress.map(|p| {
                                div()
                                    .w(px(96.))
                                    .h(px(3.))
                                    .rounded_full()
                                    .bg(theme.foreground.opacity(0.08))
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(p))
                                            .rounded_full()
                                            .bg(theme.foreground.opacity(0.6)),
                                    )
                            })),
                    ),
            )
            .child(
                Button::new("study-book-ask")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::MessageSquare))
                    .label(t!("study-book-ask"))
                    .on_click(cx.listener(|this, _, _, cx| this.ask(cx))),
            )
            .child(
                Button::new("study-book-folder")
                    .ghost()
                    .small()
                    .icon(Icon::new(L::FolderOpen))
                    .tooltip(t!("study-book-open-folder"))
                    .on_click(move |_, _, cx| cx.open_with_system(&dir)),
            )
            .into_any_element()
    }

    /// A Learn session on the open chapter, with the chapter's file as its material.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let Some(book) = &self.book else { return };
        let chapter = self.open.and_then(|i| book.chapters.get(i));
        let topic = match chapter {
            Some(c) => format!("{} › {}", book.title, c.title),
            None => book.title.clone(),
        };
        let file = chapter.map(|c| c.path.clone());
        self.workspace.update(cx, |ws, cx| {
            if let Some(f) = file {
                ws.study.picked = vec![f];
            }
            ws.start_study(Kind::Learn, topic, None, cx)
        });
    }

    fn chapters(&self, book: &Book, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let rows = book.chapters.iter().enumerate().map(|(i, c)| {
            let on = self.open == Some(i);
            let (read, exists) = (c.read, c.exists);
            h_flex()
                .id(("study-chapter", i))
                .test_support()
                .w_full()
                .min_h(px(36.))
                .px(px(12.))
                .py(px(6.))
                .gap(px(8.))
                .rounded(px(crate::fluent::control(crate::scale::radius::CONTROL)))
                .text_size(px(text::BODY))
                .when(on, |el| el.bg(crate::ui::chosen_place(cx)))
                .when(!exists, |el| {
                    el.opacity(0.45).tip(t!("study-book-chapter-unwritten"))
                })
                .when(exists, |el| {
                    el.cursor_pointer()
                        .when(!on, |el| el.hover(|s| s.bg(theme.list_hover)))
                        .on_click(cx.listener(move |this, _, _, cx| this.open_chapter(i, cx)))
                })
                .child(
                    div()
                        .id(("study-chapter-read", i))
                        .test_support()
                        .flex_none()
                        .size(px(16.))
                        .rounded_full()
                        .border_1()
                        .border_color(if read {
                            theme.foreground.opacity(0.7)
                        } else {
                            gpui_kit::component::face::mark(cx).rest.edge
                        })
                        .when(read, |el| el.bg(theme.foreground.opacity(0.7)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(read, |el| {
                            el.child(
                                Icon::new(L::Check)
                                    .size(px(10.))
                                    .text_color(theme.background),
                            )
                        })
                        .when(exists, |el| {
                            el.cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.set_read(i, !read, false, cx)
                                }))
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .line_clamp(2)
                        .when(on, |el| el.font_medium())
                        .child(c.title.clone()),
                )
        });
        v_flex()
            .id("study-book-chapters")
            .test_support()
            .flex_none()
            .w(px(SIDE))
            .h_full()
            .overflow_y_scroll()
            .p(px(12.))
            .gap(px(2.))
            .border_r_1()
            .border_color(theme.foreground.opacity(0.06))
            .when(!book.description.is_empty(), |el| {
                el.child(
                    div()
                        .px(px(12.))
                        .pb(px(12.))
                        .text_size(px(text::LABEL))
                        .text_color(theme.muted_foreground)
                        .child(book.description.clone()),
                )
            })
            .children(rows)
            .into_any_element()
    }

    fn page(&self, book: &Book, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(i) = self.open else {
            return div()
                .id("study-book-empty")
                .test_support()
                .flex_1()
                .p(px(32.))
                .text_color(theme.muted_foreground)
                .child(t!("study-book-empty"))
                .into_any_element();
        };
        let chapter = &book.chapters[i];
        let body = self.body.clone().unwrap_or_default();
        let next = (i + 1..book.chapters.len()).find(|j| book.chapters[*j].exists);
        let read = chapter.read;
        let foot = h_flex()
            .pt(px(24.))
            .mt(px(16.))
            .gap(px(8.))
            .border_t_1()
            .border_color(theme.foreground.opacity(0.06))
            .child(div().flex_1())
            .when(!read, |el| {
                el.child(
                    Button::new("study-book-done")
                        .outline()
                        .small()
                        .icon(Icon::new(L::Check))
                        .label(if next.is_some() {
                            t!("study-book-read-next")
                        } else {
                            t!("study-book-mark-read")
                        })
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.set_read(i, true, true, cx)),
                        ),
                )
            })
            .when(read && next.is_some(), |el| {
                let j = next.unwrap_or(i);
                el.child(
                    Button::new("study-book-next")
                        .ghost()
                        .small()
                        .label(t!("study-book-next"))
                        .on_click(cx.listener(move |this, _, _, cx| this.open_chapter(j, cx))),
                )
            });
        div()
            .id("study-book-page")
            .test_support()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(PAGE))
                    .mx_auto()
                    .px(px(32.))
                    .py(px(24.))
                    .child(crate::md::keyed(
                        SharedString::from(format!("study-book-{i}")),
                        body,
                        chapter.path.parent().map(|p| p.to_path_buf()),
                        None,
                        px(text::TITLE),
                        true,
                        false,
                        Some(px(PAGE - 64.)),
                        cx,
                    ))
                    .child(foot),
            )
            .into_any_element()
    }

    pub fn render_page(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let header = self.header(cx);
        let body = match self.book.clone() {
            Some(book) => h_flex()
                .flex_1()
                .min_h_0()
                .w_full()
                .items_start()
                .child(self.chapters(&book, cx))
                .child(self.page(&book, cx))
                .into_any_element(),
            None if !self.loaded => div().flex_1().into_any_element(),
            None => div()
                .id("study-book-missing")
                .test_support()
                .p(px(32.))
                .text_color(cx.theme().muted_foreground)
                .child(t!("study-book-missing"))
                .into_any_element(),
        };
        v_flex()
            .id("study-book")
            .test_support()
            .track_focus(&self.focus)
            .key_context("StudyBook")
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    this.workspace
                        .update(cx, |ws, cx| ws.navigate(Route::Study, cx));
                    cx.stop_propagation();
                }
            }))
            .size_full()
            .child(header)
            .child(body)
            .into_any_element()
    }
}

impl Render for BookPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.render_page(window, cx)
    }
}

/// A chapter's text as the page shows it: its questions as cards and its `trek-cards` blocks as
/// cards that turn over.
fn chapter_text(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let text = study::expand_cards_done(&text).unwrap_or(text);
    Some(expand_flip_cards(&text))
}

/// Each `trek-cards` block in `text`, swapped for a `trek-html` page of its cards.
pub fn expand_flip_cards(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let t = line.trim_start();
        let fence: String = t.chars().take_while(|c| *c == '`' || *c == '~').collect();
        let info = t[fence.len()..].trim();
        if fence.len() >= 3 && info.split_whitespace().next() == Some(books::CARDS_FENCE) {
            let mut body = String::new();
            let mut closed = false;
            for l in lines.by_ref() {
                if l.trim_start().starts_with(&fence) && l.trim() == fence {
                    closed = true;
                    break;
                }
                body.push_str(l);
            }
            let cards = books::cards_block(&body);
            if cards.is_empty() || !closed {
                out.push_str(line);
                out.push_str(&body);
                if closed {
                    out.push_str(&fence);
                    out.push('\n');
                }
                continue;
            }
            out.push_str("```trek-html\n");
            out.push_str(&flip_cards_html(&cards));
            out.push_str("\n```\n");
        } else {
            out.push_str(line);
        }
    }
    out
}

/// `s` as a string of a page's script: quoted, and with no `<` that could end the script.
fn js_string(s: &str) -> String {
    serde_json::Value::from(s)
        .to_string()
        .replace('<', "\\u003c")
}

/// A page of recall cards: each shows its question and turns over to its answer when clicked
/// (or with Space / Enter). Plain and quiet: the ink and paper of the page it sits in.
pub fn flip_cards_html(cards: &[(String, String)]) -> String {
    fn esc(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
    let (front, back) = (t!("study-card-question"), t!("study-card-answer"));
    let items: String = cards
        .iter()
        .enumerate()
        .map(|(i, (q, a))| {
            format!(
                "<button class=\"c\" aria-pressed=\"false\" data-i=\"{i}\"><span class=\"k\">{front}</span>\
                 <span class=\"q\">{}</span><span class=\"a\">{}</span></button>",
                esc(q),
                esc(a)
            )
        })
        .collect();
    format!(
        "<!doctype html><meta charset=\"utf-8\"><meta name=\"trek-bare\" content=\"1\"><style>\
:root{{color-scheme:light dark;--ink:#1b1d22;--muted:#6b6f78;--line:rgba(0,0,0,.1);--bg:transparent}}\
@media (prefers-color-scheme:dark){{:root{{--ink:#e8e9ec;--muted:#9a9ea8;--line:rgba(255,255,255,.12)}}}}\
body{{margin:0;font:14px/1.45 -apple-system,system-ui,'Segoe UI',sans-serif;color:var(--ink);background:var(--bg)}}\
.g{{display:grid;grid-template-columns:repeat(auto-fill,minmax(220px,1fr));gap:8px;padding:2px}}\
.c{{all:unset;box-sizing:border-box;display:flex;flex-direction:column;gap:6px;min-height:96px;padding:12px 14px;\
border:1px solid var(--line);border-radius:10px;cursor:pointer;text-align:left}}\
.c:hover{{border-color:var(--muted)}}.c:focus-visible{{outline:2px solid var(--muted);outline-offset:2px}}\
.k{{font-size:11px;color:var(--muted);letter-spacing:.04em}}.a{{display:none;color:var(--muted)}}\
.c[aria-pressed=true] .q{{display:none}}.c[aria-pressed=true] .a{{display:block;color:var(--ink)}}\
.n{{font-size:12px;color:var(--muted);padding:8px 2px 0}}\
</style><div class=\"g\">{items}</div><div class=\"n\">{note}</div>\
<script>document.querySelectorAll('.c').forEach(function(b){{b.addEventListener('click',function(){{\
var on=b.getAttribute('aria-pressed')!=='true';b.setAttribute('aria-pressed',on);\
b.querySelector('.k').textContent=on?{js_back}:{js_front};}});}});</script>",
        js_back = js_string(&back),
        js_front = js_string(&front),
        note = t!("study-book-cards-note", count = cards.len())
    )
}

#[cfg(test)]
mod tests {
    use super::{expand_flip_cards, flip_cards_html, js_string};

    #[test]
    fn cards_blocks_become_pages_and_the_rest_stays() {
        let text = "# One\n\nBefore.\n\n```trek-cards\n[{\"q\": \"2 + 2?\", \"a\": \"4\"}]\n```\n\nAfter.\n";
        let out = expand_flip_cards(text);
        assert!(out.contains("```trek-html"));
        assert!(out.contains("2 + 2?") && out.contains(">4<"));
        assert!(out.starts_with("# One\n\nBefore.") && out.trim_end().ends_with("After."));
        // Nothing to turn into cards: left as written.
        let plain = "```trek-cards\nnot json\n```\n";
        assert_eq!(expand_flip_cards(plain), plain);
    }

    #[test]
    fn card_text_is_escaped() {
        let html = flip_cards_html(&[("<b>x</b>".into(), "a & b".into())]);
        assert!(html.contains("&lt;b&gt;x&lt;/b&gt;") && html.contains("a &amp; b"));
    }

    #[test]
    fn a_cards_words_are_strings_of_its_script() {
        let html = flip_cards_html(&[("q".into(), "a".into())]);
        assert!(html.contains(r#"textContent=on?"A":"Q";"#), "{html}");
        let words = "l'altra \"faccia\" \\ </script>\n";
        let js = js_string(words);
        assert_eq!(js, r#""l'altra \"faccia\" \\ \u003c/script>\n""#);
        assert_eq!(serde_json::from_str::<String>(&js).unwrap(), words);
    }
}
