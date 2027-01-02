//! Interactive artifacts: a `trek-html` block in an answer runs, live, in a card in the answer.
//!
//! The block is the agent's own HTML document (`trek_core::artifact` has the format, the sandbox's
//! rules and what agents are told). Closed, it becomes a card: a header with its title and Reload,
//! Copy source and Expand, over a web view as wide as the answer and as tall as the document says
//! it is (160–720 px; it scrolls inside past that). While the agent is still writing it, the card
//! is a placeholder ("Building…"), and nothing runs.
//!
//! The web view is a native view over the window (`native.rs`), so the card does by hand what GPUI
//! does for everything else (`surface.rs`): each frame it is placed where the card is, cut to what
//! the transcript shows of it, and hidden when anything of Trek's lies over it — a menu, a dialog, a
//! toast — while a snapshot of the page stands in, drawn by GPUI under the overlay. Views are made
//! only for cards near the screen while the window is in front (making one brings the app
//! forward), at most `MAX_LIVE` a window; one scrolled far away is let go, its snapshot kept.
//!
//! Each window's root draws `layer_start` first and `layer_end` last: the start numbers the frame,
//! the end places every card's view from what its card recorded as it was laid out (cached views
//! replay their last frame without laying out again, so the end runs each frame regardless).

// Tests use stand-in views (`fake_web`): the native one is never made there.
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
pub mod down;
pub mod native;
pub mod surface;
pub mod weight;

pub use native::page_has_keys;

use crate::assets::Lucide;
use crate::scale::{radius, text};
use crate::visualization::{Look, header, shell, summary_text, title_text, written};
use gpui_kit::component::text::{MarkdownNode, MarkdownParseContext, MarkdownPlugin, markdown_ast};
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use surface::{Coverage, Placement, Surface};
use trek_core::artifact as core;
use trek_i18n::{Said, t};

const PLUGIN: &str = "trek-artifact";
/// Live web views a window keeps at once; past this, the one farthest off screen is let go (and
/// one that wouldn't be among the nearest isn't made).
pub const MAX_LIVE: usize = 4;
/// Snapshots kept for cards whose views have gone (by document), by what they weigh. A snapshot
/// is its card's page at the window's pixels: 5 MB for a card of the default height (360 pt) on
/// the answer column (880 pt) at 2×, 10 MB for the tallest (720 pt). 64 MiB is the last thirteen
/// of the first or six of the second: the cards of the answers just read, there at once when
/// scrolled back to. It was the last 24 whatever their size: 243 MB of the tallest.
const SHOTS_BUDGET: usize = 64 << 20;
/// One snapshot's most to be kept: above the largest a card in an answer makes (the widest
/// column, 720 pt tall, at 2×: 12.2 MB). A larger one (a card expanded over a big window) still
/// stands in for its page while its card is drawn; it isn't kept for the card's next time.
const SHOT_CAP: usize = 16 << 20;
/// The card's corner radius, less its 1 px edge: the bottom corners of what's drawn in it.
// scale: ok, inside the card's 1 px edge
const RADIUS: f32 = radius::CARD - 1.;
/// How long a video's page is waited on to say its picture is up, after it loaded, before its
/// view shows anyway.
const VIDEO_WAIT: Duration = Duration::from_millis(1500);
/// How long after a video's page says its frame is ready the view shows: time for the engine to
/// draw it.
const VIDEO_DRAWN: Duration = Duration::from_millis(180);
/// Video cards whose places are kept (`Registry::places`).
const MAX_PLACES: usize = 512;
/// How long after a load (or a theme switch) the page is pictured, for its snapshot.
const SETTLE: Duration = Duration::from_millis(700);
/// A page that keeps changing its height is let be at this many changes.
const MAX_HEIGHT_CHANGES: u32 = 60;
/// A video from the web that hasn't been allowed to load: its card's body is this tall.
const HELD_HEIGHT: f32 = 96.;

// ---------- the block ----------

/// A closed `trek-html` block: the document and what the card shows of it.
pub struct Doc {
    pub html: Arc<str>,
    pub hash: u64,
    pub title: Option<String>,
    /// Where it loads from, for the header ("Loads from cdn.jsdelivr.net").
    pub hosts: Vec<String>,
    /// The block as written, fences and all (shown as code when artifacts are off).
    pub source: Arc<str>,
    /// What's inside the fences as written, by which the answer holding it is found: `html`,
    /// except for a tutor's question (`trek-study`) Trek drew as a card here, whose answer
    /// holds only the question.
    pub written: Arc<str>,
    /// A video file this plays (`html` is the player's page, `core::VIDEO_HTML`): a note's, one
    /// an answer links, one a message attached, one `watch_video` watched.
    pub media: Option<std::path::PathBuf>,
    /// A video from the web this plays (`html` is `core::remote_video_html`).
    pub remote: Option<String>,
}

impl Doc {
    /// The policy it's served under, `hosts` being the sites its page may load from besides
    /// the open ones (`allowed_hosts`). A video's page is Trek's own and runs nothing.
    fn csp(&self, hosts: &[String]) -> String {
        if self.media.is_some() {
            core::VIDEO_CSP.to_string()
        } else if self.remote.is_some() {
            core::REMOTE_VIDEO_CSP.to_string()
        } else {
            core::csp_for(&self.html, hosts)
        }
    }

    /// The `Connection-Allowlist` header it's served with: everything its page may connect to
    /// (`core::net::connection_allowlist`). A file's player reaches only its own origin; a
    /// video from the web goes wherever its one address leads, once the user asked for it.
    fn connections(&self, hosts: &[String]) -> String {
        if self.media.is_some() {
            "(response-origin)".to_string()
        } else if self.remote.is_some() {
            String::new()
        } else {
            core::net::connection_allowlist(hosts)
        }
    }

    /// A video from the web may load: the user said so for this card, or allowed its site for
    /// good. Until then nothing is asked of the site: the address is the agent's, and may carry
    /// anything.
    fn may_load(&self, cx: &App) -> bool {
        let Some(url) = &self.remote else {
            return true;
        };
        cx.try_global::<Registry>()
            .is_some_and(|r| r.loaded.contains(&self.hash))
            || core::net::host_of(url).is_some_and(|host| always_hosts(cx).contains(&host))
    }

    /// A page an agent wrote; `written` is the block's own text, which finds its thread.
    fn page(html: &str, title: Option<String>, source: Arc<str>, written: Arc<str>) -> Self {
        Self {
            html: html.into(),
            hash: core::content_hash(html),
            title,
            hosts: core::hosts(html, 3),
            source,
            written,
            media: None,
            remote: None,
        }
    }

    /// The player for the video file at `path`, titled `title`; `source` is what named it.
    pub fn video(path: std::path::PathBuf, title: String, source: &str) -> Self {
        Self {
            html: core::VIDEO_HTML.into(),
            hash: core::content_hash(&path.to_string_lossy()),
            title: Some(title),
            hosts: Vec::new(),
            source: source.into(),
            written: core::VIDEO_HTML.into(),
            media: Some(path),
            remote: None,
        }
    }

    /// The player for a video on the web (`url`, from `trek_core::media::remote_video`).
    pub fn remote_video(url: String, title: String) -> Self {
        let html = core::remote_video_html(&url);
        let hosts = core::hosts(&html, 1);
        Self {
            hash: core::content_hash(&html),
            written: html.as_str().into(),
            html: html.into(),
            title: Some(title),
            hosts,
            source: url.as_str().into(),
            media: None,
            remote: Some(url),
        }
    }

    fn is_video(&self) -> bool {
        self.media.is_some() || self.remote.is_some()
    }
}

#[derive(Clone)]
enum Block {
    Ready(Arc<Doc>),
    /// Its fence hasn't closed: the title so far, how much is written, the block as written.
    Building {
        title: Option<String>,
        bytes: usize,
        source: Arc<str>,
        written: Arc<str>,
        /// A tutor's question, not a page.
        question: bool,
        /// The page as far as it got, for an answer that ended before it did: `None` when
        /// there's nothing on it yet, or it's too big to run.
        ended: OnceLock<Option<Arc<Doc>>>,
    },
    /// Closed, with nothing to put on the page: a blank card, if it ran.
    Blank {
        source: Arc<str>,
        empty: bool,
    },
    /// Closed, but too big to run.
    TooBig {
        bytes: usize,
        source: Arc<str>,
    },
    /// A tutor's question (`trek-study`) that isn't one Trek can draw: what it says, as text.
    Unreadable {
        words: Arc<str>,
    },
}

/// Claims every `trek-html` fence in an answer. `live`: the answer is still being written, so a
/// fence still open is on its way. `size`: the answer's text size, for a block shown as code.
/// `place`: where the files a question's words name are.
#[derive(Clone)]
pub struct ArtifactPlugin {
    pub live: bool,
    pub size: Pixels,
    pub place: crate::md::Place,
}

impl MarkdownPlugin for ArtifactPlugin {
    fn is_block(&self) -> bool {
        true
    }

    fn name(&self) -> &str {
        PLUGIN
    }

    // Runs on each delta while the block is the answer's last: a title scan and a hash, off the
    // main thread.
    fn parse(
        &self,
        node: &markdown_ast::Node,
        cx: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Code(code) = node else {
            return None;
        };
        // A tutor's question (`trek-study`) is drawn as the question card: Trek does that as the
        // answer comes in (`study::expand_cards`), so one still here came from elsewhere (another
        // Mac's thread) or is being written.
        let question = code
            .lang
            .as_deref()
            .is_some_and(trek_core::study::is_question_fence);
        if code.lang.as_deref() != Some(core::FENCE) && !question {
            return None;
        }
        let source = cx.node_source(node)?;
        let card = question
            .then(|| trek_core::study::card(&code.value))
            .flatten();
        let html = card
            .as_deref()
            .unwrap_or_else(|| core::unfenced(&code.value));
        let title = if question {
            Some(t!("mark-study"))
        } else {
            core::title(html)
        };
        let block = if question && card.is_none() && core::fence_closed(source) {
            Block::Unreadable {
                words: question_words(&code.value),
            }
        } else if !core::fence_closed(source) {
            Block::Building {
                title: title.clone(),
                bytes: html.len(),
                source: source.into(),
                written: code.value.as_str().into(),
                question,
                ended: OnceLock::new(),
            }
        } else if !core::shows(html) {
            Block::Blank {
                source: source.into(),
                empty: html.trim().is_empty(),
            }
        } else if html.len() > core::MAX_BYTES {
            Block::TooBig {
                bytes: html.len(),
                source: source.into(),
            }
        } else {
            Block::Ready(Arc::new(Doc::page(
                html,
                title.clone(),
                source.into(),
                code.value.as_str().into(),
            )))
        };
        let text = match title {
            Some(title) => t!("artifact-titled", title = title),
            None => t!("artifact-title"),
        };
        Some(
            MarkdownNode::new(PLUGIN, block)
                .text(text.clone())
                .markdown(source.to_string())
                .accessibility_label(text),
        )
    }

    fn render(&self, node: &MarkdownNode, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = node.source_range().map(|range| range.start).unwrap_or(0);
        let on = enabled(cx);
        let shown = match node.data::<Block>() {
            Some(Block::Ready(doc)) if on => card(doc, key, window, cx),
            // Nothing to run and nothing to read: no card, rather than an empty one.
            Some(Block::Blank { empty: true, .. }) => return div().into_any_element(),
            Some(Block::Blank { source, .. }) if on => {
                folded(&t!("artifact-blank"), source, key, window, cx)
            }
            Some(Block::Blank { source, .. }) => as_code(source, key, self.size, cx),
            Some(Block::Ready(doc)) => as_code(&doc.source, key, self.size, cx),
            // A question the answer ended inside, from elsewhere: as far as it got.
            Some(Block::Building {
                question: true,
                written,
                ..
            }) if !self.live => {
                question_text(&question_words(written), key, self.size, &self.place, cx)
            }
            Some(Block::Building { source, .. }) if !on => as_code(source, key, self.size, cx),
            Some(Block::Building { title, bytes, .. }) if self.live => {
                building(title.as_deref(), *bytes, key, window, cx)
            }
            // The answer ended before the page did: the browser closes what was left open, so
            // it runs as far as it got, and says so.
            Some(Block::Building {
                title,
                source,
                written,
                ended,
                ..
            }) => {
                let doc = ended.get_or_init(|| {
                    let html = core::unfenced(written);
                    (html.len() <= core::MAX_BYTES && core::shows(html)).then(|| {
                        Arc::new(Doc::page(
                            html,
                            title.clone(),
                            source.clone(),
                            written.clone(),
                        ))
                    })
                });
                let shown = match doc {
                    Some(doc) => card(doc, key, window, cx),
                    None => as_code(source, key, self.size, cx),
                };
                let text = t!("artifact-cut");
                v_flex()
                    .w_full()
                    .gap(px(6.))
                    .child(shown)
                    .child(
                        div()
                            .id(SharedString::from(format!("artifact-ended-{key}")))
                            .test_support()
                            .aria_label(text.clone())
                            .text_size(px(text::LABEL))
                            .text_color(Look::of(cx).muted)
                            .child(text),
                    )
                    .into_any_element()
            }
            Some(Block::TooBig { source, .. }) if !on => as_code(source, key, self.size, cx),
            Some(Block::TooBig { bytes, source }) => {
                folded(&too_big(*bytes), source, key, window, cx)
            }
            Some(Block::Unreadable { words }) => {
                question_text(words, key, self.size, &self.place, cx)
            }
            None => return div().into_any_element(),
        };
        // Padding, not margin: a margin here collapses through the Markdown block it sits in.
        div().py_2().child(shown).into_any_element()
    }
}

/// While a page has the keys, GPUI's focus is on its card (the `Artifact` context): these are the
/// page's there, not Trek's. A Mac sends ⌘-keys (and some others) to the window's views before the
/// web view that has the keys, so without this ⌘C would copy Trek's text selection and Esc would
/// stop the agent rather than close the page's own popup. Trek's other shortcuts (⌘W, ⌘K, ⌘N…)
/// still reach Trek; Esc that the page doesn't use gives the keys back (`Message::Escape`).
pub fn key_bindings() -> Vec<KeyBinding> {
    let editing: &[&str] = if cfg!(target_os = "macos") {
        &[
            "cmd-c",
            "cmd-v",
            "cmd-x",
            "cmd-a",
            "cmd-z",
            "cmd-shift-z",
            "cmd-f",
            "cmd-g",
            "cmd-shift-g",
        ]
    } else {
        &[
            "ctrl-c",
            "ctrl-v",
            "ctrl-x",
            "ctrl-a",
            "ctrl-z",
            "ctrl-y",
            "ctrl-shift-z",
            "ctrl-f",
        ]
    };
    let plain = [
        "escape",
        "enter",
        "space",
        "tab",
        "shift-tab",
        "backspace",
        "delete",
        "up",
        "down",
        "left",
        "right",
        "home",
        "end",
        "pageup",
        "pagedown",
    ];
    editing
        .iter()
        .copied()
        .chain(plain)
        .map(|k| KeyBinding::new(k, NoAction {}, Some("Artifact")))
        .collect()
}

/// Interactive artifacts are on (Settings › General).
fn enabled(cx: &App) -> bool {
    cx.try_global::<crate::workspace::GlobalWorkspace>()
        .is_none_or(|ws| ws.0.read(cx).settings.general.interactive_artifacts)
}

fn as_code(source: &str, key: usize, size: Pixels, cx: &App) -> AnyElement {
    crate::md::keyed(
        SharedString::from(format!("artifact-code-{key}")),
        source.to_string(),
        None,
        None,
        size,
        false,
        false,
        None,
        cx,
    )
    .into_any_element()
}

/// "This page is too big to run here (3.1 MB; Trek runs pages up to 2 MB)."
fn too_big(bytes: usize) -> String {
    // Never "2.0 MB, up to 2 MB".
    let size = (bytes as f64 / (1024. * 1024.) * 10.).ceil() / 10.;
    t!(
        "artifact-too-big",
        size = format!("{size:.1}"),
        most = core::MAX_BYTES / (1024 * 1024)
    )
}

/// The words of a tutor's question Trek can't ask, or that there was one.
fn question_words(data: &str) -> Arc<str> {
    use trek_core::study::words;
    words::words(data)
        .unwrap_or_else(|| words::UNREADABLE.to_string())
        .into()
}

/// A question as the text it is, like the answer around it.
fn question_text(
    words: &str,
    key: usize,
    size: Pixels,
    place: &crate::md::Place,
    cx: &App,
) -> AnyElement {
    crate::md::keyed(
        SharedString::from(format!("artifact-question-{key}")),
        words.to_string(),
        place.clone(),
        None,
        size,
        false,
        false,
        None,
        cx,
    )
    .into_any_element()
}

/// The most of a block's code shown under its line; "Copy code" has all of it.
const SHOWN_CODE: usize = 64 * 1024;

/// A block there's nothing to run of: one quiet line saying why, and its code a click away.
fn folded(
    text: &str,
    source: &Arc<str>,
    key: usize,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let look = Look::of(cx);
    let open = window.use_keyed_state(
        SharedString::from(format!("artifact-code-open-{key}")),
        cx,
        |_, _| false,
    );
    let shown = *open.read(cx);
    let whole = source.clone();
    // Enough to see what it is: a block of megabytes takes seconds to draw.
    let html = core::unfenced(source);
    let first = (0..=html.len().min(SHOWN_CODE))
        .rev()
        .find(|i| html.is_char_boundary(*i))
        .unwrap_or(0);
    let part = if !shown {
        String::new()
    } else if first < html.len() {
        format!("{}\n…", &html[..first])
    } else {
        html.to_string()
    };
    v_flex()
        .w_full()
        .gap(px(6.))
        .child(
            h_flex()
                .id(SharedString::from(format!("artifact-note-{key}")))
                .aria_label(text.to_string())
                .test_support()
                .w_full()
                .flex_wrap()
                .gap_x(px(8.))
                .gap_y(px(2.))
                .text_size(px(text::LABEL))
                .line_height(relative(1.45))
                .text_color(look.muted)
                .child(div().child(text.to_string()))
                .child(quiet_button(
                    SharedString::from(format!("artifact-copy-code-{key}")),
                    t!("artifact-copy-code"),
                    &look,
                    move |window, cx| {
                        let html = core::unfenced(&whole).to_string();
                        cx.write_to_clipboard(ClipboardItem::new_string(html));
                        crate::toast::push(window, t!("artifact-code-copied"), cx);
                    },
                ))
                .child(quiet_button(
                    SharedString::from(format!("artifact-show-code-{key}")),
                    if shown {
                        t!("artifact-hide-code")
                    } else {
                        t!("artifact-show-code")
                    },
                    &look,
                    move |_, cx| {
                        open.update(cx, |open, cx| {
                            *open = !*open;
                            cx.notify();
                        });
                        crate::visualization::relayout(cx);
                        cx.refresh_windows();
                    },
                )),
        )
        .when(shown, |el| {
            // In a box that scrolls: at the thread's end, its full length would push this line
            // and its button off the screen.
            el.child(written(
                SharedString::from(format!("artifact-shown-code-{key}")).into(),
                &part,
                &look,
            ))
        })
        .into_any_element()
}

/// A word to click in a quiet line: no box, its ink a step up from the line's.
fn quiet_button(
    id: SharedString,
    label: String,
    look: &Look,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = SharedString::from(label);
    let (fg, hover) = (look.fg, look.fg.opacity(0.06));
    h_flex()
        .id(id)
        .test_support()
        .aria_label(label.clone())
        .flex_none()
        .h(px(24.))
        .px(px(6.))
        .rounded(px(crate::fluent::control(radius::CONTROL)))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .text_size(px(text::LABEL))
        .text_color(fg.opacity(0.85))
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
        .into_any_element()
}

// ---------- the cards ----------

/// "Building…", breathing: the corner of a card still being written.
fn building_label(phase: f32, look: &Look) -> AnyElement {
    let breath = 0.55 + 0.45 * (phase * std::f32::consts::TAU).cos().abs();
    h_flex()
        .flex_none()
        .h(px(24.))
        .pr_1()
        .text_size(px(text::META))
        .text_color(look.muted)
        .opacity(breath)
        .child(t!("artifact-building"))
        .into_any_element()
}

/// The card while the agent is still writing the document: nothing runs until it's whole.
fn building(
    title: Option<&str>,
    bytes: usize,
    key: usize,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let look = Look::of(cx);
    let motion = crate::visualization::motion(cx);
    let phase = crate::visualization::shimmer(motion, window);
    let stub = look.fg.opacity(if look.dark { 0.07 } else { 0.06 });
    let bar = |w: f32, h: f32| div().w(relative(w)).h(px(h)).rounded_full().bg(stub);
    let title_el = match title {
        Some(t) => title_text(t.to_string(), &look),
        None => div()
            .h(px(17.))
            .flex()
            .items_center()
            .child(bar(0.42, 10.))
            .into_any_element(),
    };
    let summary = t!("artifact-written", size = bytes.div_ceil(1024));
    let band = look.fg.opacity(if look.dark { 0.05 } else { 0.055 });
    const SLICES: usize = 16;
    let sweep = h_flex()
        .absolute()
        .top_0()
        .bottom_0()
        .left(relative(phase * 1.6 - 0.4))
        .w(relative(0.4))
        .children((0..SLICES).map(|i| {
            let k = ((i as f32 + 0.5) / SLICES as f32 * std::f32::consts::PI).sin();
            div().flex_1().h_full().bg(band.opacity(k * k))
        }));
    shell(
        SharedString::from(format!("artifact-building-{key}")),
        &look,
        cx,
    )
    .aria_label(match title {
        Some(title) => t!("artifact-writing-titled", title = title),
        None => t!("artifact-writing"),
    })
    .test_support()
    .child(header(
        crate::icons::Mark::Artifact,
        title_el,
        building_label(phase, &look),
        summary_text(summary, &look),
        &look,
    ))
    .child(
        div().w_full().px_4().pb_4().child(
            crate::visualization::inset(&look)
                .relative()
                .overflow_hidden()
                .w_full()
                .h(px(200.))
                .when(motion, |el| el.child(sweep)),
        ),
    )
    .into_any_element()
}

/// What the header says under the title: that it's live, and where it loads from: of the hosts
/// its document names, the ones it may load from (the open ones, and `allowed`, the user's).
/// A host it may not load from isn't named here: the card asks about it if the page tries.
fn summary_of(doc: &Doc, allowed: &[String]) -> String {
    if let Some(file) = &doc.media {
        let kind = file
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default();
        let size = std::fs::metadata(file)
            .ok()
            .map(|m| crate::image_preview::file_size(m.len()));
        return [t!("settings-video"), kind]
            .into_iter()
            .filter(|p| !p.is_empty())
            .chain(size)
            .collect::<Vec<_>>()
            .join(" · ");
    }
    if doc.remote.is_some() {
        return match doc.hosts.first() {
            Some(host) => t!("artifact-video-from", host = host),
            None => t!("artifact-video-from-web"),
        };
    }
    let loads: Vec<&str> = doc
        .hosts
        .iter()
        .filter(|h| core::net::open_host(h) || allowed.iter().any(|a| a == *h))
        .map(String::as_str)
        .collect();
    match (loads.as_slice(), doc.hosts.is_empty()) {
        ([], true) => t!("artifact-self-contained"),
        ([], false) => t!("artifact-in-sandbox"),
        (hosts, _) => t!("artifact-loads-from", hosts = hosts.join(", ")),
    }
}

// ---------- what a page may reach ----------

/// The sites the user allowed every page ("Always allow"), from Settings.
fn always_hosts(cx: &App) -> Vec<String> {
    cx.try_global::<crate::workspace::GlobalWorkspace>()
        .map(|ws| core::net::clean_hosts(&ws.0.read(cx).settings.general.artifact_hosts))
        .unwrap_or_default()
}

/// The sites the page of document `hash` may load from besides the open ones: the user's
/// "Always allow" list, and what they allowed this page once (until Trek quits).
fn allowed_hosts(hash: u64, cx: &App) -> Vec<String> {
    let mut hosts = always_hosts(cx);
    if let Some(once) = cx.try_global::<Registry>().and_then(|r| r.once.get(&hash)) {
        for host in once {
            if !hosts.contains(host) {
                hosts.push(host.clone());
            }
        }
    }
    hosts
}

/// How long after the hosts a card's strip names change a click on it is ignored.
const ASK_SETTLE: Duration = Duration::from_millis(300);

/// Change document `hash`'s asks; when the hosts its strip names differ after, note when, on the
/// executor's clock (the wall's in the app; in tests the clock the test moves, so how busy the
/// machine is doesn't decide whether a click counts).
fn change_asks<R>(hash: u64, cx: &mut App, change: impl FnOnce(&mut core::net::Asks) -> R) -> R {
    let now = cx.background_executor().now();
    let registry = cx.default_global::<Registry>();
    let asks = registry.asks.entry(hash).or_default();
    let before = asks.shown().to_vec();
    let out = change(asks);
    if asks.shown() != before.as_slice() {
        registry.asks_changed.insert(hash, now);
    }
    out
}

/// How `answer_ask` looks up a host's addresses: the system's resolver; under stand-in views
/// (tests), the addresses the test gave (`FakeLog::addresses`) and none for any other host, so
/// no test waits on or depends on the network.
type Resolver = Box<dyn Fn(&str) -> Vec<std::net::IpAddr> + Send>;

fn resolver() -> Resolver {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(log) = FAKE.with(|f| f.borrow().clone()) {
        let addresses = log.borrow().addresses.clone();
        return Box::new(move |host| addresses.get(host).cloned().unwrap_or_default());
    }
    Box::new(core::net::resolve)
}

/// What the user said to a card's question.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Answer {
    Once,
    Always,
    No,
}

/// The user answered the card of document `hash` about `hosts` — the hosts its strip drew, not
/// whatever the queue holds now: the page may have had more stopped while the click was on its
/// way, and those were never shown.
fn answer_ask(hash: u64, answer: Answer, hosts: Vec<String>, cx: &mut App) {
    // The strip's list changed under the click (a redraw is on its way): a click this soon
    // after may be for hosts the user hasn't read. Ignore it.
    let now = cx.background_executor().now();
    if cx
        .default_global::<Registry>()
        .asks_changed
        .get(&hash)
        .is_some_and(|at| now.saturating_duration_since(*at) < ASK_SETTLE)
    {
        return;
    }
    let hosts = change_asks(hash, cx, |asks| {
        asks.answer_shown(answer != Answer::No, &hosts)
    });
    if answer == Answer::No || hosts.is_empty() {
        crate::visualization::relayout(cx);
        cx.refresh_windows();
        return;
    }
    // The page reaches a host by whatever address its name has, which Trek doesn't see: a name
    // that leads to this machine or its network isn't allowed (`local_hosts`), looked up off the
    // main thread before any is. The strip goes meanwhile.
    let resolve = resolver();
    let looked_up = cx.background_spawn(async move {
        let local = core::net::local_hosts(&hosts, resolve);
        (hosts, local)
    });
    cx.spawn(async move |cx| {
        let (hosts, local) = looked_up.await;
        cx.update(|cx| allow_hosts(hash, answer, hosts, &local, cx));
    })
    .detach();
    crate::visualization::relayout(cx);
    cx.refresh_windows();
}

/// Let the page of document `hash` reach `hosts` as the user `answer`ed, but for those that lead
/// to this machine or its network (`local`), which the user is told about instead.
fn allow_hosts(hash: u64, answer: Answer, hosts: Vec<String>, local: &[String], cx: &mut App) {
    if !local.is_empty() {
        tracing::warn!(
            "artifact: {} lead to a local address; not allowed",
            local.join(", ")
        );
        if let Some(ws) = cx.try_global::<crate::workspace::GlobalWorkspace>() {
            let message = t!("artifact-local-refused", hosts = local.join(", "));
            ws.0.clone().update(cx, |_, cx| {
                cx.emit(crate::workspace::WorkspaceEvent::Toast {
                    message,
                    undo: None,
                })
            });
        }
    }
    let hosts: Vec<String> = hosts.into_iter().filter(|h| !local.contains(h)).collect();
    if !local.is_empty() {
        change_asks(hash, cx, |asks| asks.refuse(local));
    }
    let registry = cx.default_global::<Registry>();
    match answer {
        Answer::No => {}
        Answer::Once => registry.once.entry(hash).or_default().extend(hosts),
        Answer::Always => {
            if let Some(ws) = cx.try_global::<crate::workspace::GlobalWorkspace>() {
                let ws = ws.0.clone();
                ws.update(cx, |ws, cx| {
                    let mut all = ws.settings.general.artifact_hosts.clone();
                    all.extend(hosts);
                    ws.settings.general.artifact_hosts = core::net::clean_hosts(&all);
                    ws.save_settings(cx);
                    cx.notify();
                });
            }
        }
    }
    // The strip goes (or names the next hosts), and each card of the document takes its new
    // policy as it's next drawn (`sync_doc`).
    crate::visualization::relayout(cx);
    cx.refresh_windows();
}

/// The user said a video from the web may load (`always`: its site, for good).
fn answer_video(doc: &Doc, always: bool, cx: &mut App) {
    cx.default_global::<Registry>().loaded.insert(doc.hash);
    let host = doc.remote.as_deref().and_then(core::net::host_of);
    if let (true, Some(host), Some(ws)) = (
        always,
        host,
        cx.try_global::<crate::workspace::GlobalWorkspace>(),
    ) {
        let ws = ws.0.clone();
        ws.update(cx, |ws, cx| {
            let mut all = ws.settings.general.artifact_hosts.clone();
            all.push(host);
            ws.settings.general.artifact_hosts = core::net::clean_hosts(&all);
            ws.save_settings(cx);
            cx.notify();
        });
    }
    crate::visualization::relayout(cx);
    cx.refresh_windows();
}

/// A button in a card's question: a word or two, the first one filled.
fn ask_button(
    id: SharedString,
    label: String,
    primary: bool,
    look: &Look,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let label = SharedString::from(label);
    let (fg, edge) = (look.fg, look.hairline);
    let fill = if primary {
        look.fg.opacity(0.09)
    } else {
        look.fg.opacity(0.)
    };
    let hover = look.fg.opacity(if primary { 0.14 } else { 0.06 });
    h_flex()
        .id(id)
        .test_support()
        .aria_label(label.clone())
        .flex_none()
        .h(px(24.))
        .px(px(8.))
        .justify_center()
        .rounded(px(crate::fluent::control(radius::CONTROL)))
        .border_1()
        .border_color(edge)
        .bg(fill)
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .text_size(px(text::LABEL))
        .text_color(fg)
        .child(label)
        .on_click(move |_, window, cx| on_click(window, cx))
        .into_any_element()
}

/// The card's question about the hosts its page tried to load from and the policy stopped:
/// "This page wants to load from cdn.jsdelivr.net." Allow once / Always allow / Don't allow.
/// Trek draws it, above the page and outside it: nothing in the page can cover or word it.
/// `None` when there's nothing to ask.
fn ask_strip(doc: &Doc, key: usize, look: &Look, cx: &App) -> Option<AnyElement> {
    let hosts = cx
        .try_global::<Registry>()
        .and_then(|r| r.asks.get(&doc.hash))
        .map(|a| a.shown().to_vec())
        .filter(|h| !h.is_empty())?;
    let hash = doc.hash;
    let button = |name: &str, label: String, primary: bool, answer: Answer| {
        // The answer is for the hosts this strip drew, however the queue moves before the click.
        let drawn = hosts.clone();
        ask_button(
            SharedString::from(format!("artifact-{name}-{key}")),
            label,
            primary,
            look,
            move |_, cx| answer_ask(hash, answer, drawn.clone(), cx),
        )
    };
    Some(
        h_flex()
            .id(("artifact-ask", key))
            .test_support()
            .w_full()
            .flex_wrap()
            .gap_x(px(8.))
            .gap_y(px(6.))
            .px_4()
            .py(px(8.))
            .border_t_1()
            .border_color(look.hairline)
            .bg(look.fg.opacity(0.03))
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.45))
                    .text_color(look.fg)
                    .child({
                        let named = core::net::host_list(&hosts);
                        // A host that publishes what was asked of it can be read back later:
                        // the path a page asks for can spell out what it knows.
                        if hosts.iter().any(|h| core::net::leak_host(h)) {
                            t!("artifact-ask-public", hosts = named.shown())
                        } else {
                            t!("artifact-ask", hosts = named.shown())
                        }
                    }),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(6.))
                    .child(button(
                        "allow-once",
                        t!("approval-once"),
                        true,
                        Answer::Once,
                    ))
                    .child(button(
                        "allow-always",
                        t!("artifact-allow-always"),
                        false,
                        Answer::Always,
                    ))
                    .child(button(
                        "deny",
                        t!("browser-extension-deny"),
                        false,
                        Answer::No,
                    )),
            )
            .into_any_element(),
    )
}

/// The card's confirm for a link its page wants opened in the user's browser where no page may
/// load from and the user hasn't allowed the host: "Open evil.example?" Open / Cancel. Trek
/// draws it, outside the page, so nothing in the page can word or cover it; the host is shown
/// as written (punycode stays punycode). `None` when no link waits.
fn link_ask_strip(doc: &Doc, key: usize, look: &Look, cx: &App) -> Option<AnyElement> {
    let (url, host) = cx
        .try_global::<Registry>()
        .and_then(|r| r.link_asks.get(&doc.hash).cloned())?;
    let hash = doc.hash;
    let button = |name: &str, label: String, primary: bool, open: bool| {
        // The answer is for the address this strip drew: the page may have asked for another
        // while the click was on its way, and that one keeps its own confirm.
        let drawn = url.clone();
        ask_button(
            SharedString::from(format!("artifact-link-{name}-{key}")),
            label,
            primary,
            look,
            move |_, cx| {
                let registry = cx.default_global::<Registry>();
                if registry
                    .link_asks
                    .get(&hash)
                    .is_some_and(|(pending, _)| *pending == drawn)
                {
                    registry.link_asks.remove(&hash);
                    if open {
                        cx.open_url(&drawn);
                    }
                }
                crate::visualization::relayout(cx);
                cx.refresh_windows();
            },
        )
    };
    Some(
        h_flex()
            .id(("artifact-link-ask", key))
            .test_support()
            .w_full()
            .flex_wrap()
            .gap_x(px(8.))
            .gap_y(px(6.))
            .px_4()
            .py(px(8.))
            .border_t_1()
            .border_color(look.hairline)
            .bg(look.fg.opacity(0.03))
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.45))
                    .text_color(look.fg)
                    .child(t!("artifact-open-link", host = host)),
            )
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(6.))
                    .child(button("open", t!("settings-open"), true, true))
                    .child(button("cancel", t!("connections-cancel"), false, false)),
            )
            .into_any_element(),
    )
}

/// The body of a video from the web that hasn't been allowed to load: where it is, and the
/// buttons that load it. Nothing has been asked of its site.
fn held_video(doc: &Arc<Doc>, key: usize, look: &Look) -> AnyElement {
    let host = doc.remote.as_deref().and_then(core::net::host_of);
    let place = match host.as_ref().or(doc.hosts.first()) {
        Some(host) => t!("artifact-video-held", host = host),
        None => t!("artifact-video-held-web"),
    };
    let (once, always) = (doc.clone(), doc.clone());
    h_flex()
        .id(("artifact-held", key))
        .test_support()
        .w_full()
        .h(px(HELD_HEIGHT))
        .flex_wrap()
        .items_center()
        .justify_center()
        .gap_x(px(12.))
        .gap_y(px(6.))
        .px_4()
        .border_t_1()
        .border_color(look.hairline)
        .child(
            div()
                .text_size(px(text::LABEL))
                .text_color(look.muted)
                .child(place),
        )
        .child(
            h_flex()
                .flex_none()
                .gap(px(6.))
                .child(ask_button(
                    SharedString::from(format!("artifact-load-video-{key}")),
                    t!("artifact-load-video"),
                    true,
                    look,
                    move |_, cx| answer_video(&once, false, cx),
                ))
                // A site that isn't a public one by name can't be allowed for good.
                .when(host.is_some(), |el| {
                    el.child(ask_button(
                        SharedString::from(format!("artifact-load-always-{key}")),
                        t!("artifact-load-always"),
                        false,
                        look,
                        move |_, cx| answer_video(&always, true, cx),
                    ))
                }),
        )
        .into_any_element()
}

/// A video in a note, played in place in a card; `None` when interactive artifacts are off (the
/// note shows its file chip instead).
pub fn video_card(
    doc: &Arc<Doc>,
    key: usize,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    enabled(cx).then(|| card(doc, key, window, cx))
}

fn card(doc: &Arc<Doc>, key: usize, window: &mut Window, cx: &mut App) -> AnyElement {
    let state = window.use_keyed_state(
        SharedString::from(format!("trek-artifact-state-{key}")),
        cx,
        |window, cx| ArtifactState::new(doc.clone(), Mode::Inline, window, cx),
    );
    let css = theme_css(cx);
    let background = card_rgb(cx);
    let hosts = allowed_hosts(doc.hash, cx);
    let summary = summary_of(doc, &hosts);
    let held = !doc.may_load(cx);
    state.update(cx, |s, cx| {
        s.slot = key;
        s.held = held;
        s.sync_doc(doc, css, hosts, background, cx)
    });
    let look = Look::of(cx);
    let s = state.read(cx);
    let height = s.height;
    let status = s.status();
    let focus = s.focus.clone();
    let video = doc.media.clone();
    let remote = doc.remote.clone();
    // A study card or a book's flip cards: the card is the whole thing, with no frame's title,
    // summary or tools over it.
    let bare = is_bare(&doc.html);
    let title = doc.title.clone().unwrap_or_else(|| {
        if doc.is_video() {
            t!("settings-video")
        } else {
            t!("artifact-title")
        }
    });
    let group = SharedString::from(format!("artifact-group-{key}"));
    let actions = {
        let (reload, expand, html) = (state.clone(), doc.clone(), doc.html.clone());
        let bar = h_flex()
            .flex_none()
            .gap(px(2.))
            .opacity(0.72)
            .group_hover(group.clone(), |s| s.opacity(1.));
        let expand_button = action(
            SharedString::from(format!("artifact-expand-{key}")),
            Lucide::Maximize2,
            t!("artifact-expand"),
            &look,
            move |window, cx| expand_artifact(&expand, window, cx),
        );
        match (video, remote) {
            // A video: open it in its own app, or expand it. No reload or source to copy.
            (Some(file), _) => bar
                .child(action(
                    SharedString::from(format!("artifact-open-{key}")),
                    Lucide::SquareArrowOutUpRight,
                    t!("artifact-open-default"),
                    &look,
                    move |_, cx| cx.open_with_system(&file),
                ))
                .child(expand_button)
                .into_any_element(),
            (None, Some(url)) => bar
                .child(action(
                    SharedString::from(format!("artifact-open-{key}")),
                    Lucide::SquareArrowOutUpRight,
                    t!("artifact-open-browser"),
                    &look,
                    move |_, cx| cx.open_url(&url),
                ))
                // Expanded, it would load: not before the user said it may.
                .when(!held, |bar| bar.child(expand_button))
                .into_any_element(),
            (None, None) => bar
                .child(action(
                    SharedString::from(format!("artifact-reload-{key}")),
                    Lucide::RefreshCw,
                    t!("plugins-reload"),
                    &look,
                    move |_, cx| reload.update(cx, |s, cx| s.reload(cx)),
                ))
                .child(action(
                    SharedString::from(format!("artifact-copy-{key}")),
                    Lucide::Copy,
                    t!("artifact-copy-source"),
                    &look,
                    move |window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(html.to_string()));
                        crate::toast::push(window, t!("artifact-source-copied"), cx);
                    },
                ))
                .child(expand_button)
                .into_any_element(),
        }
    };
    let body = div()
        .id(("artifact-body", key))
        .test_support()
        .track_focus(&focus)
        .key_context("Artifact")
        .relative()
        .w_full()
        // The page's height, and the hairline over it.
        .h(px(height + 1.))
        .when(!bare, |b| b.border_t_1().border_color(look.hairline))
        .child(status_layer(status, &look))
        .child(SurfaceElement {
            state: state.clone(),
        });
    let body = if held {
        held_video(doc, key, &look)
    } else {
        body.into_any_element()
    };
    let ask = ask_strip(doc, key, &look, cx);
    let link = link_ask_strip(doc, key, &look, cx);
    let health = health_line(&state, key, ask.is_some() || held, &look, cx);
    let foot = health.is_some();
    state.update(cx, |s, _| s.foot = foot);
    shell(
        SharedString::from(format!("trek-artifact-{key}")),
        &look,
        cx,
    )
    .aria_label(if doc.is_video() {
        t!("artifact-video-titled", title = &title)
    } else {
        t!("artifact-titled", title = &title)
    })
    .test_support()
    .group(group)
    .when(!bare, |shell| {
        shell.child(header(
            if doc.is_video() {
                Icon::new(Lucide::Play)
            } else {
                Icon::new(crate::icons::Mark::Artifact)
            },
            title_text(title, &look),
            actions,
            summary_text(summary, &look),
            &look,
        ))
    })
    .children(ask)
    .children(link)
    .child(body)
    .children(health)
    .into_any_element()
}

/// The line under a page that failed, or that has nothing to see yet: what's the matter in Trek's
/// own words (`core::watch::Health::line`), a way to run it again, and the page's own words folded
/// away behind "Details". Nothing of the page's is in the line itself. `None` for a page that's
/// fine, and while the card asks about a site (`asking`): that's the word then.
fn health_line(
    state: &Entity<ArtifactState>,
    key: usize,
    asking: bool,
    look: &Look,
    cx: &App,
) -> Option<AnyElement> {
    let s = state.read(cx);
    if asking {
        return None;
    }
    let line = match s.health.line()? {
        // A video's player says what's wrong with its file itself.
        core::watch::Line::Stopped if s.doc.is_video() => core::watch::Line::VideoStopped,
        _ if s.doc.is_video() => return None,
        line => line,
    };
    let line = SharedString::from(line.said().shown().into_owned());
    let details: Vec<String> = s
        .health
        .details()
        .iter()
        .map(|d| d.shown().into_owned())
        .collect();
    let open = s.details;
    let (again, fold) = (state.clone(), state.clone());
    Some(
        v_flex()
            .id(SharedString::from(format!("artifact-health-{key}")))
            .test_support()
            .aria_label(line.clone())
            .w_full()
            .px_4()
            .py(px(6.))
            .gap(px(4.))
            .border_t_1()
            .border_color(look.hairline)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_x(px(4.))
                    .child(
                        div()
                            .mr(px(6.))
                            .text_size(px(text::LABEL))
                            .line_height(relative(1.45))
                            .text_color(look.muted)
                            .child(line),
                    )
                    .child(quiet_button(
                        SharedString::from(format!("artifact-again-{key}")),
                        t!("artifact-run-again"),
                        look,
                        move |_, cx| again.update(cx, |s, cx| s.reload(cx)),
                    ))
                    .when(!details.is_empty(), |row| {
                        row.child(quiet_button(
                            SharedString::from(format!("artifact-details-{key}")),
                            if open {
                                t!("artifact-hide-details")
                            } else {
                                t!("connections-details")
                            },
                            look,
                            move |_, cx| {
                                fold.update(cx, |s, cx| {
                                    s.details = !s.details;
                                    s.resized(cx);
                                })
                            },
                        ))
                    }),
            )
            .when(open && !details.is_empty(), |el| {
                el.child(
                    v_flex()
                        .id(SharedString::from(format!("artifact-said-{key}")))
                        .test_support()
                        .aria_label(details.join("\n"))
                        .w_full()
                        .pb(px(4.))
                        .gap(px(2.))
                        .font_family(look.mono.clone())
                        .text_size(px(text::META))
                        .line_height(relative(1.45))
                        .text_color(look.muted)
                        .children(details.iter().map(|d| div().w_full().child(d.clone()))),
                )
            })
            .into_any_element(),
    )
}

/// A page that asks to be drawn without the card's frame (`<meta name="trek-bare">` in its head):
/// Trek's own study cards and recall cards.
fn is_bare(html: &str) -> bool {
    let end = (0..=html.len().min(512))
        .rev()
        .find(|i| html.is_char_boundary(*i))
        .unwrap_or(0);
    html[..end].contains("<meta name=\"trek-bare\"")
}

/// What a card shows under its page: a word while it starts, or why it can't.
#[derive(Clone, PartialEq)]
enum Status {
    Starting,
    Running,
    Unavailable(String),
}

fn status_layer(status: Status, look: &Look) -> AnyElement {
    let text = match status {
        Status::Starting => t!("connections-starting"),
        Status::Running => return div().into_any_element(),
        Status::Unavailable(why) => why,
    };
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .px_6()
        .text_size(px(text::LABEL))
        .text_color(look.muted)
        .text_center()
        .child(text)
        .into_any_element()
}

/// A header button. Its tooltip blocks the mouse, as every overlay does, so a card's web view
/// steps aside for it (`surface::analyze`) rather than covering it.
fn action(
    id: SharedString,
    icon: Lucide,
    tip: String,
    look: &Look,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let tip = SharedString::from(tip);
    let (muted, hover) = (look.muted, look.fg.opacity(0.06));
    h_flex()
        .id(id)
        .test_support()
        .aria_label(tip.clone())
        .h(px(24.))
        .min_w(px(24.))
        .px(px(6.))
        .justify_center()
        .rounded(px(crate::fluent::control(radius::CONTROL)))
        .cursor_pointer()
        .hover(|s| s.bg(hover))
        .child(Icon::new(icon).size(px(13.)).text_color(muted))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
        .on_click(move |_, window, cx| on_click(window, cx))
        .into_any_element()
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .occlude()
            .mt(px(4.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(crate::fluent::control(radius::CONTROL)))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_size(px(text::LABEL))
            .child(self.0.clone())
    }
}

/// The artifact large, over the window, in a view of its own (it starts afresh). Esc, the page's
/// Esc or the close button puts it away.
fn expand_artifact(doc: &Arc<Doc>, window: &mut Window, cx: &mut App) {
    let state = cx.new(|cx| ArtifactState::new(doc.clone(), Mode::Expanded, window, cx));
    let css = theme_css(cx);
    let background = card_rgb(cx);
    let hosts = allowed_hosts(doc.hash, cx);
    state.update(cx, |s, cx| s.sync_doc(doc, css, hosts, background, cx));
    let title = doc.title.clone().unwrap_or_else(|| {
        if doc.is_video() {
            t!("settings-video")
        } else {
            t!("artifact-title")
        }
    });
    window.open_dialog(cx, move |dialog, window, cx| {
        let size = window.viewport_size();
        let (w, h) = (
            (size.width - px(96.)).max(px(420.)),
            (size.height - px(220.)).max(px(280.)),
        );
        let css = theme_css(cx);
        let background = card_rgb(cx);
        let doc = state.read(cx).doc.clone();
        let hosts = allowed_hosts(doc.hash, cx);
        state.update(cx, |s, cx| s.sync_doc(&doc, css, hosts, background, cx));
        let status = state.read(cx).status();
        let look = Look::of(cx);
        // What the page asks about is asked here too: the card in the answer is under the
        // dialog.
        let ask = ask_strip(&doc, usize::MAX, &look, cx);
        let link = link_ask_strip(&doc, usize::MAX, &look, cx);
        let health = health_line(&state, usize::MAX, ask.is_some(), &look, cx);
        dialog
            .w(w)
            .margin_top(px(56.))
            .title(
                div()
                    .text_size(px(text::TITLE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.clone()),
            )
            .when_some(ask, |dialog, ask| dialog.child(ask))
            .when_some(link, |dialog, link| dialog.child(link))
            .child(
                div()
                    .id("artifact-expanded")
                    .test_support()
                    .track_focus(&state.read(cx).focus.clone())
                    .key_context("Artifact")
                    .relative()
                    .w_full()
                    .h(h)
                    .rounded(px(crate::fluent::control(radius::BUTTON)))
                    .overflow_hidden()
                    .child(status_layer(status, &look))
                    .child(SurfaceElement {
                        state: state.clone(),
                    }),
            )
            .children(health)
    });
}

// ---------- theme ----------

fn css_color(c: Hsla) -> String {
    let c = c.to_rgb();
    format!(
        "rgba({:.0},{:.0},{:.0},{:.3})",
        c.r * 255.,
        c.g * 255.,
        c.b * 255.,
        c.a
    )
}

/// A font as CSS: the system's UI font for GPUI's (`.SystemUIFont`), else the named one, then the
/// system's as fallbacks (a font Trek embeds isn't one the web view knows). WebView2 passes over the
/// Mac's names, and knows the variable Segoe only by its "Text" name, not as "Segoe UI Variable".
fn font_stack(name: &str, mono: bool) -> String {
    let fallback = if mono {
        "ui-monospace, SFMono-Regular, Menlo, Consolas, monospace"
    } else {
        "-apple-system, BlinkMacSystemFont, \"Segoe UI Variable Text\", \"Segoe UI\", system-ui, sans-serif"
    };
    let name = name.trim();
    if name.is_empty()
        || name.starts_with('.')
        || name.eq_ignore_ascii_case("system-ui")
        || name.contains(['"', ';', '{', '}', '<', '\\'])
    {
        fallback.to_string()
    } else {
        format!("\"{name}\", {fallback}")
    }
}

/// A verdict's colour in the document: Windows' status ink there, Trek's own elsewhere.
fn verdict_css(kind: crate::fluent::Verdict, mac: Hsla, cx: &App) -> String {
    css_color(if crate::fluent::WINDOWS {
        crate::fluent::verdict(kind, cx).0
    } else {
        mac
    })
}

/// Trek's theme as the document sees it.
pub fn theme(cx: &App) -> core::Theme {
    use crate::fluent::Verdict;
    let t = cx.theme();
    let dark = t.mode.is_dark();
    let size = cx
        .try_global::<crate::workspace::GlobalWorkspace>()
        .map(|ws| ws.0.read(cx).settings.appearance.transcript_font_size())
        .unwrap_or(14.5);
    core::Theme {
        dark,
        background: css_color(t.background),
        foreground: css_color(t.foreground),
        muted: css_color(t.muted_foreground),
        accent: css_color(crate::palette::link(cx)),
        border: css_color(t.foreground.opacity(if dark { 0.12 } else { 0.13 })),
        surface: css_color(t.foreground.opacity(if dark { 0.045 } else { 0.035 })),
        positive: verdict_css(Verdict::Success, crate::palette::emerald(cx), cx),
        warning: verdict_css(Verdict::Caution, crate::palette::caution(cx), cx),
        negative: verdict_css(Verdict::Critical, crate::palette::red(cx), cx),
        info: verdict_css(Verdict::Informational, crate::palette::sky(cx), cx),
        font: font_stack(&t.font_family, false),
        mono: font_stack(&t.mono_font_family, true),
        // scale: ok, in proportion to the answer's text
        font_size: (size * 0.93 * 2.).round() / 2.,
        radius: radius::BUTTON,
    }
}

fn theme_css(cx: &App) -> String {
    core::theme_css(&theme(cx))
}

/// The card's colour, opaque: what a page shows through to where WebView2 can't be see-through.
fn card_rgb(cx: &App) -> (u8, u8, u8) {
    let t = cx.theme();
    let c = if t.mode.is_dark() {
        t.background.blend(t.foreground.opacity(0.022))
    } else {
        t.background
    }
    .to_rgb();
    (
        (c.r * 255.).round() as u8,
        (c.g * 255.).round() as u8,
        (c.b * 255.).round() as u8,
    )
}

// ---------- state ----------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    /// In an answer, in the transcript.
    Inline,
    /// Over the window (Expand).
    Expanded,
}

/// A snapshot standing in for a page: at `size` (window px), in the theme `css` was.
#[derive(Clone)]
struct Snap {
    image: Arc<RenderImage>,
    size: Size<Pixels>,
    css: String,
}

/// Where the card was laid out, and the hit boxes it left, to read what covers it.
#[derive(Clone)]
struct Geom {
    body: Bounds<Pixels>,
    /// What the transcript shows (the content mask it was drawn in).
    mask: Bounds<Pixels>,
    /// The hit box before `cur`, and `cur`, inserted in frame `cur_frame`.
    prev: Option<Hitbox>,
    cur: Option<Hitbox>,
    cur_frame: u64,
}

/// One artifact card's page: its view while it has one, its snapshot, its height. Kept by the
/// window for as long as the card is drawn (`use_keyed_state`), so a card that's no longer drawn
/// (scrolled out of the transcript's rows, another thread shown) takes its view with it.
pub struct ArtifactState {
    doc: Arc<Doc>,
    mode: Mode,
    /// The theme's stylesheet in the document now.
    css: String,
    background: (u8, u8, u8),
    /// The document as the view is served it, and the policy it's served under: made from
    /// `hosts`, the sites the user allowed its page.
    served: Rc<RefCell<String>>,
    policy: Rc<RefCell<String>>,
    connections: Rc<RefCell<String>>,
    hosts: Vec<String>,
    /// A video from the web the user hasn't said may load: it has no view (`Doc::may_load`).
    held: bool,
    /// The view's secret, which its bootstrap tags messages with.
    nonce: String,
    surface: Option<Box<dyn Surface>>,
    /// No view could be made: why.
    unavailable: Option<String>,
    loaded: bool,
    /// How its page is getting on, which the line under it says (`health_line`).
    health: core::watch::Health,
    /// The page's own words are folded out under that line.
    details: bool,
    /// The page has said something since it was last started.
    heard: bool,
    /// Waits for its first word (`await_word`).
    waiting: Option<Task<()>>,
    /// There's a line under the page, so its bottom corners aren't the card's.
    foot: bool,
    pub height: f32,
    shot: Option<Snap>,
    snapping: bool,
    geom: Option<Geom>,
    /// Its view is on screen.
    live: bool,
    focus: FocusHandle,
    /// The page has the keys; what GPUI had focused before it took them.
    has_keys: bool,
    had_focus: Option<FocusHandle>,
    /// Opens the page's links on the user's own clicks alone (`core::net::LinkGate`).
    links: core::net::LinkGate,
    /// When the engine last vouched for a user gesture (Windows): the gesture's first instant,
    /// kept so every request it makes spends the same click.
    engine_gesture: Option<Instant>,
    /// The page's `trek.send` calls, one a second at most (`core::SendGate`).
    sends: core::SendGate,
    height_changes: u32,
    /// A video's page goes here (seconds) once it has loaded: a frame clicked before it had.
    pending_seek: Option<f64>,
    /// Which card of the transcript this is (`card`'s key), which a video's place is kept under
    /// (`Registry::places`); the expanded card has a place of its own.
    slot: usize,
    /// A video's page has its picture up, back where the video was (`core::Message::VideoReady`,
    /// or `VIDEO_WAIT` after the load). Until then the view stays hidden and the snapshot shows:
    /// a view made again as its card scrolls back is black, then the video's first frame, before
    /// it is the picture the card had.
    video_ready: bool,
    /// Dictation the page asked for (`trek.dictate`): the composer's voice mode without its row,
    /// what's heard going to the page instead (`core::dictation_event`).
    voice: crate::composer::voice::Voice,
    dictation: Option<crate::dictate::Dictation>,
    voice_tasks: Vec<Task<()>>,
    _events: Option<Task<()>>,
    /// The view being made, outside any update (see `make`).
    making: Option<Task<()>>,
    /// Gives the keys back if the card goes while its page has them (`let_go_of_keys`).
    _release: Subscription,
}

impl ArtifactState {
    fn new(doc: Arc<Doc>, mode: Mode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let id = window.window_handle().window_id();
        let me = cx.weak_entity();
        let handle = window.window_handle();
        let _release =
            cx.on_release(move |this: &mut Self, cx: &mut App| this.let_go_of_keys(handle, cx));
        let registry = cx.default_global::<Registry>();
        registry.windows.entry(id).or_default().states.push(me);
        let height = registry
            .heights
            .get(&doc.hash)
            .copied()
            .unwrap_or(core::DEFAULT_HEIGHT);
        // What was last said of it, until its page speaks again: the answer doesn't jump.
        let mut health = registry.health.get(&doc.hash).cloned().unwrap_or_default();
        health.restarted();
        // Used again: it's the last to go.
        let shot = registry.shots.get(&doc.hash).cloned();
        Self {
            served: Rc::new(RefCell::new(String::new())),
            policy: Rc::new(RefCell::new(String::new())),
            connections: Rc::new(RefCell::new(String::new())),
            hosts: Vec::new(),
            held: false,
            doc,
            mode,
            css: String::new(),
            background: (0, 0, 0),
            nonce: nonce(),
            surface: None,
            unavailable: None,
            loaded: false,
            health,
            details: false,
            heard: false,
            waiting: None,
            foot: false,
            height,
            shot,
            snapping: false,
            geom: None,
            live: false,
            focus: cx.focus_handle(),
            has_keys: false,
            had_focus: None,
            links: core::net::LinkGate::default(),
            engine_gesture: None,
            sends: core::SendGate::default(),
            height_changes: 0,
            pending_seek: None,
            slot: usize::MAX,
            video_ready: false,
            voice: Default::default(),
            dictation: None,
            voice_tasks: Vec::new(),
            _events: None,
            making: None,
            _release,
        }
    }

    /// The card is going (no longer drawn: another thread, its rows scrolled away) while its
    /// page has the keys. Its view goes with it, and a native view hidden or taken out of the
    /// window while it has the keys leaves them with nothing that types: on a Mac the window
    /// itself, which beeps at every key, and a click in Trek doesn't take them back (GPUI's view
    /// never asks for them). So they go back to Trek first, and GPUI's focus to where it was
    /// before the page took it, once the window is free.
    fn let_go_of_keys(&mut self, window: AnyWindowHandle, cx: &mut App) {
        if !std::mem::take(&mut self.has_keys) {
            return;
        }
        if let Some(surface) = &self.surface {
            surface.release_keys();
        }
        let (card, had) = (self.focus.clone(), self.had_focus.take());
        if let Some(had) = had {
            cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| {
                    if card.is_focused(window) || window.focused(cx).is_none() {
                        window.focus(&had, cx);
                    }
                });
            });
        }
    }

    fn status(&self) -> Status {
        match (&self.unavailable, self.loaded) {
            (Some(why), _) => Status::Unavailable(why.clone()),
            (None, false) if self.shot.is_none() => Status::Starting,
            _ => Status::Running,
        }
    }

    /// Keep the document, its theme and the sites it may load from (`hosts`) as the card has
    /// them: a new document (the same place in an answer that changed) loads afresh, and so
    /// does one the user just allowed a host (its policy changed); a theme switch reaches the
    /// page in place.
    fn sync_doc(
        &mut self,
        doc: &Arc<Doc>,
        css: String,
        hosts: Vec<String>,
        background: (u8, u8, u8),
        cx: &mut Context<Self>,
    ) {
        let new_doc = doc.hash != self.doc.hash;
        let new_policy = hosts != self.hosts || self.policy.borrow().is_empty();
        if !new_doc && !new_policy && css == self.css {
            return;
        }
        if new_doc {
            self.doc = doc.clone();
            self.height = cx
                .try_global::<Registry>()
                .and_then(|r| r.heights.get(&doc.hash).copied())
                .unwrap_or(core::DEFAULT_HEIGHT);
            self.shot = None;
            self.height_changes = 0;
            self.health = Default::default();
            self.details = false;
        }
        let restyle = !new_doc && !self.css.is_empty() && css != self.css;
        // The first policy is the one the view is made with: nothing to load again.
        let reload = new_doc || new_policy && !self.policy.borrow().is_empty();
        self.css = css;
        if new_doc || new_policy {
            *self.policy.borrow_mut() = self.doc.csp(&hosts);
            *self.connections.borrow_mut() = self.doc.connections(&hosts);
            self.hosts = hosts;
            let hash = self.doc.hash;
            if cx.default_global::<Registry>().asks.contains_key(&hash) {
                let hosts = self.hosts.clone();
                change_asks(hash, cx, |asks| asks.settle(&hosts));
            }
        }
        *self.served.borrow_mut() =
            core::document_with(&self.doc.html, &self.css, &self.policy.borrow());
        if let Some(surface) = &self.surface {
            if reload {
                self.loaded = false;
                self.video_ready = false;
                self.height_changes = 0;
                surface.reload();
                self.started_again(cx);
            } else if restyle {
                surface.eval(&core::theme_update_script(&self.css));
                if self.background != background {
                    surface.set_background(background);
                }
                self.settle_then_snap(cx);
            }
        }
        self.background = background;
    }

    /// Take a video's page to `secs` and play it: now, or once it has loaded.
    fn seek(&mut self, secs: f64) {
        match &self.surface {
            Some(surface) if self.loaded => surface.eval(&core::seek_script(secs)),
            _ => self.pending_seek = Some(secs),
        }
    }

    /// Load the document again (Reload).
    fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(surface) = &self.surface {
            self.loaded = false;
            self.video_ready = false;
            self.height_changes = 0;
            surface.reload();
            self.started_again(cx);
        }
    }

    /// The page was told to load again: what was said of its last run goes.
    fn started_again(&mut self, cx: &mut Context<Self>) {
        self.health = Default::default();
        self.details = false;
        self.await_word(cx);
        self.resized(cx);
    }

    /// The card is taller or shorter by what's under its page.
    fn resized(&mut self, cx: &mut Context<Self>) {
        let health = &mut cx.default_global::<Registry>().health;
        if self.health.line().is_some() {
            health.insert(self.doc.hash, self.health.clone());
        } else {
            health.remove(&self.doc.hash);
        }
        cx.notify();
        crate::visualization::relayout(cx);
        // The expanded card's dialog redraws with the window.
        cx.refresh_windows();
    }

    /// A page whose script never lets go says nothing at all, not even that it's loading: after
    /// a while with its view on screen, the card says so. A page that's only slow is heard from
    /// (`core::watch::WATCH_JS`).
    fn await_word(&mut self, cx: &mut Context<Self>) {
        self.heard = false;
        if self.doc.is_video() {
            return;
        }
        self.waiting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(core::watch::SILENT_AFTER)
                .await;
            while this
                .update(cx, |this, cx| {
                    if !this.heard && this.surface.is_some() && this.live {
                        if this.health.unanswered() {
                            this.resized(cx);
                        }
                        return false;
                    }
                    !this.heard && this.surface.is_some()
                })
                .unwrap_or(false)
            {
                cx.background_executor().timer(SETTLE).await;
            }
        }));
    }

    /// Make the view (the card is near the screen and the window is in front).
    fn make(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = async_channel::unbounded();
        // A page in a thread is handed what was sent after it, and Trek's dictation where there
        // is some (a video plays; it has no use for either).
        self.video_ready = false;
        let extras = if self.doc.is_video() {
            core::Extras {
                video_at: cx
                    .try_global::<Registry>()
                    .and_then(|r| r.places.get(&(self.doc.hash, self.slot)).copied()),
                ..Default::default()
            }
        } else {
            let ws = cx.try_global::<crate::workspace::GlobalWorkspace>();
            core::Extras {
                replies: ws
                    .map(|ws| ws.0.read(cx).card_replies(&self.doc.written))
                    .unwrap_or_default(),
                can_dictate: crate::dictate::available(),
                video_at: None,
                kept: cx
                    .try_global::<Registry>()
                    .and_then(|r| r.kept.get(&self.doc.hash).cloned()),
                // Where `trek.send` goes (`send`): a card on a page of its own has nowhere.
                in_thread: ws
                    .is_some_and(|ws| ws.0.read(cx).card_thread(&self.doc.written).is_some()),
            }
        };
        let spec = native::Spec {
            origin: core::origin(self.doc.hash, cfg!(windows)),
            document: self.served.clone(),
            csp: self.policy.clone(),
            connections: self.connections.clone(),
            media: self.doc.media.clone(),
            bootstrap: core::bootstrap_with(&self.nonce, &extras),
            background: self.background,
            events: tx,
        };
        match make_surface(spec, window) {
            Making::Now(made) => self.install(made, rx, window, cx),
            // On Windows wry waits for WebView2 in a message loop of its own, which runs whatever
            // GPUI work falls due meanwhile; inside an update (this is called while the window
            // paints) that work finds the app taken, panics where it can't unwind, and Trek
            // closes. So the view is made in a task, between updates.
            Making::Later(build) => {
                self.making = Some(cx.spawn_in(window, async move |this, cx| {
                    let made = build();
                    let _ = this.update_in(cx, |this, window, cx| {
                        this.making = None;
                        this.install(made, rx, window, cx);
                        // Placed at the next frame.
                        cx.notify();
                    });
                }));
            }
        }
    }

    /// Take the view `make` made, or say why there's none.
    fn install(
        &mut self,
        made: Result<Box<dyn Surface>, Said>,
        rx: async_channel::Receiver<native::Event>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match made {
            Ok(surface) => {
                #[cfg(any(test, feature = "test-support", feature = "shots"))]
                {
                    cx.default_global::<Registry>().made += 1;
                }
                self.surface = Some(surface);
                self.loaded = false;
                self.health.restarted();
                self.await_word(cx);
                self._events = Some(cx.spawn_in(window, async move |this, cx| {
                    while let Ok(event) = rx.recv().await {
                        if this
                            .update_in(cx, |this, window, cx| this.on_event(event, window, cx))
                            .is_err()
                        {
                            break;
                        }
                    }
                }));
            }
            Err(why) => {
                self.unavailable = Some(why.shown().into_owned());
                cx.notify();
            }
        }
    }

    /// Let go of the view (far off screen, or past `MAX_LIVE`); its snapshot stays.
    fn drop_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A take the page started has nowhere to go: the mic is let go.
        if self.voice.phase != crate::composer::voice::Phase::Idle {
            self.voice_step(crate::composer::voice::Event::Cancel, window, cx);
        }
        // The keys back first, while there's a view to take them from: the view goes next, and
        // one that goes with them leaves them with the window (see `let_go_of_keys`).
        if self.surface.is_some() {
            self.release_keys(window, cx);
        }
        if let Some(mut surface) = self.surface.take() {
            surface.place(None, window);
            self._events = None;
            self.loaded = false;
            self.video_ready = false;
            if self.live {
                self.live = false;
                cx.notify();
            }
        }
    }

    fn on_event(&mut self, event: native::Event, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            native::Event::Loaded => {
                self.loaded = true;
                if let (Some(t), Some(surface)) = (self.pending_seek.take(), &self.surface) {
                    surface.eval(&core::seek_script(t));
                }
                cx.notify();
                self.settle_then_snap(cx);
                if self.doc.is_video() && !self.video_ready {
                    // A page that never says its picture is up (a file that won't play) shows
                    // anyway, with the player's own word on why.
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(VIDEO_WAIT).await;
                        let _ = this.update_in(cx, |this, window, cx| {
                            if this.loaded && !this.video_ready {
                                this.video_shown(window, cx);
                            }
                        });
                    })
                    .detach();
                }
            }
            native::Event::Wants { url, engine } => self.open_link(&url, engine, cx),
            // A frame's page's alone: a card has its own word for it.
            native::Event::Escape => {}
            native::Event::Ended => {
                self.heard = true;
                // By itself a few times, then the user is asked (`core::watch::RUNS_AGAIN`).
                let again = self.health.ended();
                tracing::warn!("artifact: the page's process ended; run again: {again}");
                if again && let Some(surface) = &self.surface {
                    self.loaded = false;
                    self.video_ready = false;
                    self.height_changes = 0;
                    self.details = false;
                    surface.run_again();
                    self.await_word(cx);
                }
                self.resized(cx);
            }
            native::Event::Message(body) => match core::parse_message(&body, &self.nonce) {
                Some(core::Message::Health(report)) => {
                    self.heard = true;
                    if !self.doc.is_video() && self.health.heard(report) {
                        self.resized(cx);
                    }
                }
                Some(core::Message::Height(h)) => {
                    self.heard = true;
                    if self.health.answered() {
                        self.resized(cx);
                    }
                    self.set_height(h, cx)
                }
                Some(core::Message::Focus) => {
                    if !self.has_keys {
                        self.has_keys = true;
                        self.had_focus = window.focused(cx).filter(|f| *f != self.focus);
                        // GPUI's focus moves to the card, where nothing is bound: the editing
                        // keys (⌘C, ⌘V, ⌘A…) reach the page, and Trek's own shortcuts still work.
                        window.focus(&self.focus, cx);
                    }
                }
                Some(core::Message::Escape) => {
                    if self.mode == Mode::Expanded {
                        window.close_dialog(cx);
                    } else {
                        self.release_keys(window, cx);
                    }
                }
                Some(core::Message::Blocked(url)) => self.stopped(&url, cx),
                Some(core::Message::Wheel(dx, dy)) => self.scroll_around(dx, dy, window, cx),
                Some(core::Message::Dictate(on)) => self.dictate(on, window, cx),
                Some(core::Message::VideoAt(t)) => {
                    if self.doc.is_video() {
                        cx.default_global::<Registry>()
                            .keep_place((self.doc.hash, self.slot), t);
                    }
                }
                Some(core::Message::Keep(text)) => {
                    cx.default_global::<Registry>()
                        .keep_text(self.doc.hash, text);
                }
                Some(core::Message::VideoReady) => {
                    if self.doc.is_video() && !self.video_ready {
                        // The frame is decoded; a moment more and it's drawn.
                        cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor().timer(VIDEO_DRAWN).await;
                            let _ = this.update_in(cx, |this, window, cx| {
                                if this.loaded && !this.video_ready {
                                    this.video_shown(window, cx);
                                }
                            });
                        })
                        .detach();
                    }
                }
                None => match core::parse_action(&body, &self.nonce) {
                    Some(core::Action::Send(text)) => self.send(text, window, cx),
                    Some(core::Action::Copy(text)) => {
                        cx.write_to_clipboard(ClipboardItem::new_string(text));
                        crate::toast::push(window, t!("connections-copied"), cx);
                    }
                    None => tracing::debug!("artifact: message ignored"),
                },
            },
        }
    }

    /// A video's picture is up: the view may show, and is pictured once it has.
    fn video_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.video_ready = true;
        cx.notify();
        // The view is placed as the window's next frame ends (`sync_window`).
        window.refresh();
        self.settle_then_snap(cx);
    }

    /// The view has something to show: a video's, its picture (see `video_ready`).
    fn ready(&self) -> bool {
        !self.doc.is_video() || (self.loaded && self.video_ready)
    }

    /// `trek.dictate(on)`: start a take (the composer's dictation: permission, then the mic and
    /// the recognizer), or end the one that's open, its words kept. A page where Trek can't
    /// dictate hears why.
    fn dictate(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        use crate::composer::voice::{Event, Phase};
        if !crate::dictate::available() {
            self.tell_page(&core::dictation_event(
                "idle",
                "",
                Some(&trek_i18n::t!("artifact-no-dictation")),
            ));
            return;
        }
        let event = match (on, self.voice.phase) {
            (true, Phase::Idle) => Event::Mic,
            (false, Phase::Listening) => Event::Confirm,
            (false, Phase::Asking | Phase::Preparing) => Event::Cancel,
            _ => return,
        };
        self.voice_step(event, window, cx);
    }

    /// Move the take on (`voice::Voice::step`), do what that calls for, and tell the page.
    fn voice_step(
        &mut self,
        event: crate::composer::voice::Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        use crate::composer::voice::{Event, GRACE, Phase};
        let effect = self.voice.step(event);
        if effect.ask {
            self.ask_to_dictate(window, cx);
        }
        if effect.abandon {
            crate::dictate::abandon();
        }
        if effect.finish {
            if let Some(d) = self.dictation.as_mut() {
                d.finish();
            }
            // As in the composer: a live take's words are on the page already, and go in as
            // shown if the recognizer is slow to settle them.
            if self.voice.live {
                let grace = self.dictation.as_ref().map_or(GRACE, |d| d.grace());
                self.voice_tasks
                    .push(cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(grace).await;
                        let _ = this.update_in(cx, |s, window, cx| {
                            s.voice_step(Event::GraceOver, window, cx)
                        });
                    }));
            }
        }
        let script = if effect.end {
            self.dictation = None;
            // Not dropped here: this can run inside one of them.
            let tasks = std::mem::take(&mut self.voice_tasks);
            cx.spawn(async move |_, _| drop(tasks)).detach();
            match &effect.commit {
                Some(text) => core::dictation_event("done", text, None),
                None => {
                    let why = effect.toast.as_ref().map(|why| why.shown());
                    core::dictation_event("idle", "", why.as_deref())
                }
            }
        } else {
            match self.voice.phase {
                Phase::Asking | Phase::Preparing => core::dictation_event("asking", "", None),
                Phase::Listening => core::dictation_event("listening", &self.voice.interim, None),
                Phase::Finishing => core::dictation_event("finishing", &self.voice.interim, None),
                // A page has no message to send, and never asks about a download: its ask fails
                // with where to do that (`dictate::offer`).
                Phase::Idle | Phase::Offering | Phase::Sending => String::new(),
            }
        };
        if !script.is_empty() {
            self.tell_page(&script);
        }
        // Why the mic or Speech is off, with the way to turn it on, as the composer says it.
        if let Some(message) = effect.toast {
            let pane = crate::composer::voice::privacy_pane(&message);
            let message = message.shown().into_owned();
            if let Some(ws) = cx.try_global::<crate::workspace::GlobalWorkspace>() {
                ws.0.clone().update(cx, |_, cx| {
                    cx.emit(crate::workspace::WorkspaceEvent::Toast {
                        message,
                        undo: pane.map(crate::workspace::UndoAction::OpenPrivacy),
                    })
                });
            }
        }
    }

    /// Ask for the mic and speech recognition; once allowed, open the take (as the composer's
    /// `ask_to_dictate`). A take given up meanwhile is abandoned, so the mic is let go.
    fn ask_to_dictate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use crate::composer::voice::{Event, Phase};
        let take = self.voice.take;
        let (tx, rx) = async_channel::bounded(1);
        if let Some(ws) = cx.try_global::<crate::workspace::GlobalWorkspace>() {
            let general = &ws.0.read(cx).settings.general;
            crate::dictate::speak_in(general.dictation_language.as_deref());
        }
        crate::dictate::ensure_permission(tx);
        cx.spawn_in(window, async move |this, cx| {
            let allowed = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err(trek_i18n::said!("composer-dictation-ended")));
            let opened = allowed.is_ok();
            let started = this.update_in(cx, |s, window, cx| {
                if s.voice.take != take
                    || !matches!(s.voice.phase, Phase::Asking | Phase::Preparing)
                {
                    return false;
                }
                let (heard, results) = async_channel::unbounded();
                match allowed.and_then(|()| crate::dictate::start(heard, Default::default())) {
                    Ok(d) => {
                        let live = d.live();
                        s.dictation = Some(d);
                        s.voice_step(
                            Event::Started {
                                live,
                                value: String::new(),
                                cursor: 0,
                            },
                            window,
                            cx,
                        );
                        s.voice_tasks
                            .push(cx.spawn_in(window, async move |this, cx| {
                                while let Ok(heard) = results.recv().await {
                                    let event = match heard {
                                        crate::dictate::Heard::Partial(t) => Event::Partial(t),
                                        crate::dictate::Heard::Final(t) => Event::Final(t),
                                        crate::dictate::Heard::Failed(e) => Event::Failed(e),
                                    };
                                    if this
                                        .update_in(cx, |s, window, cx| {
                                            s.voice_step(event, window, cx)
                                        })
                                        .is_err()
                                    {
                                        break;
                                    }
                                }
                            }));
                        true
                    }
                    Err(e) => {
                        s.voice_step(Event::Failed(e), window, cx);
                        false
                    }
                }
            });
            if opened && !started.unwrap_or(false) {
                crate::dictate::abandon();
            }
        })
        .detach();
    }

    /// Run `script` in the page, if it has one.
    fn tell_page(&self, script: &str) {
        if let Some(surface) = &self.surface {
            surface.eval(script);
        }
    }

    /// `trek.send(text)`: `text` goes to the thread whose answer holds this card, as the user's own
    /// next message (steered or queued as the follow-up setting says). One a second at most; a card
    /// in no thread (a note) or an archived one says why instead.
    fn send(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sends.allow(Instant::now()) {
            return;
        }
        let title = self
            .doc
            .title
            .clone()
            .unwrap_or_else(|| t!("artifact-page"));
        let ws = crate::workspace::workspace_global(cx);
        let thread = ws.read(cx).card_thread(&self.doc.written);
        match thread {
            // The user's own words, so what's typed in the page may be the secret a card is up for.
            Some((id, false)) if ws.read(cx).asks_for_secret(&id) => {
                crate::toast::push(window, t!("artifact-send-secret"), cx)
            }
            Some((id, false)) => {
                ws.update(cx, |ws, cx| ws.send_as(&id, text, Vec::new(), None, cx));
                crate::toast::push(window, t!("artifact-sent", title = title), cx);
            }
            Some((_, true)) => crate::toast::push(window, t!("artifact-send-archived"), cx),
            None => crate::toast::push(window, t!("artifact-send-nowhere"), cx),
        }
    }

    /// A wheel the page didn't use: the transcript under the card scrolls, as GPUI would scroll it
    /// for a wheel over its own content (the web view takes the wheel from GPUI).
    fn scroll_around(&mut self, dx: f32, dy: f32, window: &mut Window, cx: &mut App) {
        if self.mode != Mode::Inline {
            return;
        }
        let Some(g) = &self.geom else { return };
        let visible = g.body.intersect(&g.mask);
        if visible.size.height <= px(0.) {
            return;
        }
        let event = ScrollWheelEvent {
            position: visible.center(),
            delta: ScrollDelta::Pixels(point(px(-dx), px(-dy))),
            ..Default::default()
        };
        window.dispatch_event(event.to_platform_input(), cx);
    }

    /// The page asked to go to `url` (a link, a new window, a script sending it away), and
    /// went nowhere. It opens in the user's browser if it's web or mail and the user clicked
    /// for it just now, as the app saw it, not as the page says: `engine` is the engine's own
    /// word on a user gesture (Windows); elsewhere the view says when the user last pressed a
    /// button or key in it (`Surface::clicked`). One address a click (`core::net::LinkGate`).
    fn open_link(&mut self, url: &str, engine: Option<bool>, cx: &mut Context<Self>) {
        let Some(url) = core::external(url) else {
            return;
        };
        let now = Instant::now();
        let clicked = match engine {
            // The engine's word stays "a gesture" for all of it: its first instant is kept, so
            // every address it asks for spends the same click and opens one (`LinkGate`).
            Some(true) => match self.engine_gesture {
                Some(at) if now.saturating_duration_since(at) <= core::net::LINK_GESTURE => {
                    Some(at)
                }
                _ => {
                    self.engine_gesture = Some(now);
                    Some(now)
                }
            },
            Some(false) => None,
            None => self.surface.as_ref().and_then(|s| s.clicked()),
        };
        if !self.links.allow(now, clicked) {
            tracing::debug!("artifact: a link no click of the user's asked for wasn't opened");
            return;
        }
        // A capture run opens nothing on the user's desktop: it notes what would have opened.
        #[cfg(feature = "shots")]
        if std::env::var_os("TREK_SHOT_DIR").is_some() {
            cx.default_global::<Registry>().opened.push(url);
            return;
        }
        // A real click is still only a click: the page's own script can spend it on an address
        // the click wasn't on (`a.click()` in a `pointerdown` handler). So a web address to a
        // host no page may load from and the user hasn't allowed opens only on the card's own
        // confirm, drawn by Trek outside the page (`link_ask_strip`).
        if let Some(host) = core::net::link_host(&url) {
            let allowed = core::net::open_host(&host)
                || self.hosts.iter().any(|h| h.eq_ignore_ascii_case(&host));
            if !allowed {
                cx.default_global::<Registry>()
                    .link_asks
                    .insert(self.doc.hash, (url, host));
                cx.notify();
                crate::visualization::relayout(cx);
                return;
            }
        }
        cx.open_url(&url);
    }

    /// The page's policy stopped a load from `url`: the card asks about its host, once.
    fn stopped(&mut self, url: &str, cx: &mut Context<Self>) {
        let hosts = self.hosts.clone();
        let asked = change_asks(self.doc.hash, cx, |asks| asks.stopped(url, &hosts));
        if asked {
            cx.notify();
            crate::visualization::relayout(cx);
        }
    }

    fn set_height(&mut self, h: f32, cx: &mut Context<Self>) {
        if self.mode == Mode::Expanded {
            return;
        }
        let h = core::clamp_height(h);
        if (h - self.height).abs() < 1. || self.height_changes >= MAX_HEIGHT_CHANGES {
            return;
        }
        self.height_changes += 1;
        self.height = h;
        cx.default_global::<Registry>()
            .heights
            .insert(self.doc.hash, h);
        cx.notify();
        crate::visualization::relayout(cx);
        self.settle_then_snap(cx);
    }

    /// The keys back to Trek, and its focus where it was before the page took them.
    fn release_keys(&mut self, window: &mut Window, cx: &mut App) {
        if !self.has_keys {
            return;
        }
        self.has_keys = false;
        if let Some(surface) = &self.surface {
            surface.release_keys();
        }
        if let Some(had) = self.had_focus.take() {
            window.focus(&had, cx);
        }
    }

    /// Picture the page once it has settled (a load, a new height, a theme), so a snapshot is
    /// ready before it's needed.
    fn settle_then_snap(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let _ = this.update(cx, |this, cx| {
                if this.live {
                    this.snap(cx);
                }
            });
        })
        .detach();
    }

    /// Picture the page now.
    fn snap(&mut self, cx: &mut Context<Self>) {
        if self.snapping || !self.loaded {
            return;
        }
        let (Some(surface), Some(geom)) = (&self.surface, &self.geom) else {
            return;
        };
        let Some(rx) = surface.snapshot() else { return };
        self.snapping = true;
        let (size, css, hash) = (geom.body.size, self.css.clone(), self.doc.hash);
        cx.spawn(async move |this, cx| {
            let shot = match rx.recv().await {
                Ok(Ok(bytes)) => {
                    cx.background_executor()
                        .spawn(async move { native::decode(&bytes) })
                        .await
                }
                Ok(Err(e)) => Err(e),
                Err(_) => Err("the view went".to_string()),
            };
            let snap = match shot.and_then(|s| {
                image::RgbaImage::from_raw(s.width, s.height, s.bgra)
                    .ok_or_else(|| "a short picture".to_string())
            }) {
                Ok(pixels) => Some(Snap {
                    image: Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
                    size,
                    css,
                }),
                Err(e) => {
                    tracing::debug!("artifact: no snapshot: {e}");
                    None
                }
            };
            // Kept for the document whether or not the card is still drawn: one pictured as it
            // scrolled out of the transcript's rows has gone by now, and the card made in its
            // place when it scrolls back opens on this picture.
            if let Some(snap) = &snap {
                let snap = snap.clone();
                let _ = cx.update(|cx| cx.default_global::<Registry>().keep_shot(hash, snap));
            }
            let _ = this.update(cx, |this, cx| {
                this.snapping = false;
                if let Some(snap) = snap {
                    this.shot = Some(snap);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// How far the card is from what the transcript shows, in px: 0 while any of it shows, never
    /// near (infinity) while it hasn't been laid out.
    fn distance(&self) -> f32 {
        let Some(g) = &self.geom else {
            return f32::INFINITY;
        };
        if g.body.intersect(&g.mask).size.height > px(0.) {
            0.
        } else {
            surface::gap(g.body, g.mask)
        }
    }

    /// Place the view for this frame, `frame`, from where the card was laid out and what covers
    /// it. `overlay`: a Trek surface over the window that hides native views (the palette).
    /// `kept`: the card is among the ones a window keeps views for (`sync_window`), so it may
    /// have one; a card that isn't has none, rather than one made and let go again every frame.
    fn sync(
        &mut self,
        frame: u64,
        overlay: bool,
        on: bool,
        kept: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Trek moved its focus elsewhere while the page had the keys (⌘K's palette, ⌘L): the
        // keys follow it, or what's typed into the palette would go to the page.
        if self.has_keys && !self.focus.is_focused(window) {
            self.had_focus = None;
            self.release_keys(window, cx);
        }
        // A video the user hasn't said may load has no view: nothing is asked of its site.
        if self.held {
            if self.surface.is_some() {
                self.drop_surface(window, cx);
            }
            self.geom = None;
            return;
        }
        let Some(g) = self.geom.clone() else {
            self.show(None, window, cx);
            return;
        };
        let visible = g.body.intersect(&g.mask);
        let gap = surface::gap(g.body, g.mask);
        let viewport = f32::from(g.mask.size.height).max(200.);
        // The hit box that's in the frame on screen: this frame's isn't, yet.
        let probe = if g.cur_frame == frame {
            g.prev.clone()
        } else {
            g.cur.clone()
        };
        let coverage = match &probe {
            Some(hb) if visible.size.width > px(0.) && visible.size.height > px(0.) => {
                let known = hb.bounds.intersect(&hb.content_mask.bounds);
                // Where it wasn't last frame (scrolled in since), nothing is known to cover it.
                surface::analyze(visible, |p| {
                    !known.contains(&p) || hb.is_hovered_at(p, window)
                })
            }
            _ => Coverage {
                clip: None,
                covered: false,
            },
        };
        if on
            && self.surface.is_none()
            && self.making.is_none()
            && self.unavailable.is_none()
            && gap <= viewport
            && kept
            // A capture run's window, kept behind the user's, counts as in front.
            && (window.is_window_active() || crate::mascot::force_active())
        {
            self.make(window, cx);
        }
        if self.surface.is_some() && (gap > viewport * 2. || !on || !kept) {
            self.drop_surface(window, cx);
        }
        let placement = match coverage {
            Coverage {
                clip: Some(clip),
                covered: false,
            } if on && !overlay => Some(Placement {
                body: g.body,
                clip,
                round_bottom: self.mode == Mode::Inline
                    && !self.foot
                    && clip.bottom() >= g.body.bottom() - px(0.5),
            }),
            _ => None,
        };
        self.show(placement, window, cx);
    }

    fn show(&mut self, placement: Option<Placement>, window: &mut Window, cx: &mut Context<Self>) {
        // Hidden (covered, an overlay, scrolled out of the transcript) while its page has the
        // keys: they come back to Trek first, as for a card that goes (`let_go_of_keys`).
        if placement.is_none() && self.has_keys {
            self.release_keys(window, cx);
        }
        // A video's view waits for its picture: until then the snapshot shows, and the view is on
        // screen as a single pixel of itself. Hidden outright, the engine draws nothing, and the
        // view's first frames once shown are black.
        let ready = self.ready();
        let live = placement.is_some() && self.surface.is_some() && ready;
        if self.live && !live {
            // Pictured as it goes: the snapshot is what stands in for it.
            self.snap(cx);
        }
        let placed = if ready {
            placement
        } else {
            placement.map(|p| Placement {
                clip: Bounds::new(p.clip.origin, size(px(1.), px(1.))),
                round_bottom: false,
                ..p
            })
        };
        if let Some(surface) = self.surface.as_mut() {
            surface.place(placed, window);
        }
        if live != self.live {
            self.live = live;
            cx.notify();
            // The expanded card's dialog redraws with the window.
            window.request_animation_frame();
        }
    }
}

impl Drop for ArtifactState {
    fn drop(&mut self) {
        // The native view hides as it goes (`NativeSurface`'s drop): not one frame left over the
        // route that replaced the card.
        self.surface.take();
    }
}

/// A view's secret: 128 random bits, hex.
fn nonce() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

// ---------- the element ----------

/// Records where the card's page is each time it's laid out, leaves a hit box there (what covers
/// it is read from the next frame's hit test), and draws the snapshot while the view isn't live.
struct SurfaceElement {
    state: Entity<ArtifactState>,
}

impl IntoElement for SurfaceElement {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for SurfaceElement {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let inset = Edges::<Length> {
            top: px(0.).into(),
            left: px(0.).into(),
            ..Default::default()
        };
        let style = Style {
            position: Position::Absolute,
            inset,
            size: Size::full(),
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let mask = window.content_mask().bounds;
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let frame = cx
            .default_global::<Registry>()
            .windows
            .get(&window.window_handle().window_id())
            .map_or(0, |w| w.frame);
        self.state.update(cx, |s, _| {
            let (prev, cur) = match s.geom.take() {
                // Laid out twice in a frame: the earlier one never reached the screen.
                Some(g) if g.cur_frame == frame => (g.prev, Some(hitbox)),
                Some(g) => (g.cur, Some(hitbox)),
                None => (None, Some(hitbox)),
            };
            s.geom = Some(Geom {
                body: bounds,
                mask,
                prev,
                cur,
                cur_frame: frame,
            });
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let s = self.state.read(cx);
        if !s.live
            && let Some(shot) = s.shot.as_ref().filter(|shot| {
                shot.css == s.css && (shot.size.width - bounds.size.width).abs() < px(1.5)
            })
        {
            let image = Bounds::new(bounds.origin, shot.size);
            let r = if s.mode == Mode::Inline {
                px(RADIUS)
            } else {
                px(0.)
            };
            let corners = Corners {
                top_left: px(0.),
                top_right: px(0.),
                bottom_left: r,
                bottom_right: r,
            };
            let _ = window.paint_image(bounds, image, corners, shot.image.clone(), 0, false);
        }
        // A click anywhere else in Trek takes the keys back from the page (GPUI's view doesn't
        // take them by itself when it's clicked).
        let state = self.state.clone();
        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture
                && !bounds.contains(&e.position)
                && state.read(cx).has_keys
            {
                state.update(cx, |s, cx| {
                    s.had_focus = None;
                    s.release_keys(window, cx);
                });
            }
        });
    }
}

// ---------- the window layer ----------

/// Each window's cards, and the frame it's on.
#[derive(Default)]
struct WindowArtifacts {
    states: Vec<WeakEntity<ArtifactState>>,
    frame: u64,
    /// This frame was asked for by the last one, to see what it drew.
    followup: bool,
}

struct Registry {
    windows: HashMap<WindowId, WindowArtifacts>,
    /// Documents' heights as they last said, so a card made again (scrolled back, the thread
    /// shown again) takes its height at once and the transcript doesn't jump.
    heights: HashMap<u64, f32>,
    /// What was last said under each document's page (`ArtifactState::health`), while something
    /// was: a card made again says it until its page speaks.
    health: HashMap<u64, core::watch::Health>,
    /// Snapshots by document, the least recently taken or used going first (`SHOTS_BUDGET`).
    shots: crate::budget::ByteLru<u64, Snap>,
    /// Snapshots no longer kept, to take out of the sprite atlas at the next frame.
    retired: Vec<Arc<RenderImage>>,
    /// Where each video card's video was (seconds), by document and card (`ArtifactState::slot`),
    /// as its page last said: a view made again for the card starts there (`Extras::video_at`).
    places: HashMap<(u64, usize), f64>,
    /// What each page asked to be kept (`trek.keep`), by document: handed back to the page when
    /// its view is made again (`Extras::kept`).
    kept: HashMap<u64, String>,
    /// What each document's page tried to load from and the policy stopped, for its card to
    /// ask about (`core::net::Asks`); what was refused stays refused while Trek runs.
    asks: HashMap<u64, core::net::Asks>,
    /// When the hosts each document's strip names last changed (`change_asks`).
    asks_changed: HashMap<u64, std::time::Instant>,
    /// The hosts the user allowed a document's page once: until Trek quits.
    once: HashMap<u64, Vec<String>>,
    /// A link a document's page wants opened in the user's browser, waiting on the card's own
    /// confirm (`link_ask`): (the address, its host as written).
    link_asks: HashMap<u64, (String, String)>,
    /// The videos from the web the user said may load, by document: until Trek quits.
    loaded: std::collections::HashSet<u64>,
    /// The capture build: the links that would have opened in the user's browser, in order.
    #[cfg(feature = "shots")]
    opened: Vec<String>,
    /// Web views made so far, which the capture build reports (`views_made`): one a frame is a
    /// card made and let go of over and over.
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    made: u64,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            windows: HashMap::new(),
            health: HashMap::new(),
            heights: HashMap::new(),
            shots: crate::budget::ByteLru::new(SHOTS_BUDGET, SHOT_CAP),
            retired: Vec::new(),
            places: HashMap::new(),
            kept: HashMap::new(),
            asks: HashMap::new(),
            asks_changed: HashMap::new(),
            once: HashMap::new(),
            link_asks: HashMap::new(),
            loaded: std::collections::HashSet::new(),
            #[cfg(feature = "shots")]
            opened: Vec::new(),
            #[cfg(any(test, feature = "test-support", feature = "shots"))]
            made: 0,
        }
    }
}

impl Global for Registry {}

impl Registry {
    fn keep_place(&mut self, card: (u64, usize), secs: f64) {
        // A few numbers a card; a long day's worth of cards is still let go of.
        if self.places.len() >= MAX_PLACES && !self.places.contains_key(&card) {
            self.places.clear();
        }
        self.places.insert(card, secs);
    }

    fn keep_text(&mut self, doc: u64, text: String) {
        if text.is_empty() {
            self.kept.remove(&doc);
            return;
        }
        if self.kept.len() >= MAX_PLACES && !self.kept.contains_key(&doc) {
            self.kept.clear();
        }
        self.kept.insert(doc, text);
    }

    fn keep_shot(&mut self, hash: u64, snap: Snap) {
        let bytes = crate::pictures::weight(&snap.image);
        // Too big to keep: the card that took it has it for as long as it's drawn, and what's
        // kept of the document already (its card in the answer's) stays.
        if bytes > SHOT_CAP {
            return;
        }
        if let Some(old) = self.shots.insert(hash, snap, bytes) {
            self.retired.push(old.image);
        }
        // A card holds its own snapshot: nothing here is in use.
        for (_, old) in self.shots.trim(|_, _| false) {
            self.retired.push(old.image);
        }
    }
}

/// The snapshots kept, as `perf mem` logs them.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn held(cx: &App) -> String {
    let (shots, kb) = cx
        .try_global::<Registry>()
        .map_or((0, 0), |r| (r.shots.len(), r.shots.bytes() / 1024));
    format!("page_shots={shots} page_shot_kb={kb}")
}

/// Drawn first in a window's root: numbers the frame.
pub fn layer_start() -> impl IntoElement {
    Layer { end: false }
}

/// Drawn last in a window's root: places every card's view in the window.
pub fn layer_end() -> impl IntoElement {
    Layer { end: true }
}

struct Layer {
    end: bool,
}

impl IntoElement for Layer {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Layer {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            position: Position::Absolute,
            size: size(px(0.).into(), px(0.).into()),
            ..Default::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let id = window.window_handle().window_id();
        if !self.end {
            cx.default_global::<Registry>()
                .windows
                .entry(id)
                .or_default()
                .frame += 1;
            return;
        }
        sync_window(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }
}

fn sync_window(window: &mut Window, cx: &mut App) {
    let id = window.window_handle().window_id();
    let registry = cx.default_global::<Registry>();
    for image in std::mem::take(&mut registry.retired) {
        // Still on a card (or kept): it stays in the atlas.
        if Arc::strong_count(&image) == 1 {
            let _ = window.drop_image(image);
        }
    }
    let Some(entry) = registry.windows.get_mut(&id) else {
        return;
    };
    entry.states.retain(|s| s.upgrade().is_some());
    if entry.states.is_empty() {
        registry.windows.remove(&id);
        return;
    }
    let frame = entry.frame;
    // An overlay drawn this frame shows in the hit test only next frame: ask for one, once.
    entry.followup = !entry.followup;
    if entry.followup {
        window.request_animation_frame();
    }
    let states: Vec<Entity<ArtifactState>> =
        entry.states.iter().filter_map(|s| s.upgrade()).collect();
    let overlay = cx
        .try_global::<crate::workspace::GlobalWorkspace>()
        .is_some_and(|ws| {
            let ws = ws.0.read(cx);
            ws.overlay_open && ws.main_window == Some(window.window_handle())
        });
    let on = enabled(cx);
    let distances: Vec<f32> = states.iter().map(|s| s.read(cx).distance()).collect();
    let kept = views_kept(&distances);
    for (state, kept) in states.into_iter().zip(kept) {
        state.update(cx, |s, cx| s.sync(frame, overlay, on, kept, window, cx));
    }
}

/// Which of the cards (by how far each is from what the transcript shows, `distance`) a window
/// keeps views for: all that show any of themselves, and the nearest of the rest while that's
/// fewer than [`MAX_LIVE`] in all. A card that isn't kept has no view, and isn't made one: a card
/// made one only to lose it in the same frame (it was past the most) would be made again in the
/// next, a new web view every frame, flashing white and black over the transcript as it scrolls.
fn views_kept(distances: &[f32]) -> Vec<bool> {
    let mut order: Vec<usize> = (0..distances.len()).collect();
    order.sort_by(|a, b| distances[*a].total_cmp(&distances[*b]));
    let showing = distances.iter().filter(|d| **d == 0.).count();
    let mut kept = vec![false; distances.len()];
    for i in order.into_iter().take(MAX_LIVE.max(showing)) {
        kept[i] = true;
    }
    kept
}

/// Take the video playing `hash` in `window` (its card in the transcript) to `secs`. False when no
/// card plays it there.
pub fn seek(hash: u64, secs: f64, window: &Window, cx: &mut App) -> bool {
    let Some(entry) = cx
        .try_global::<Registry>()
        .and_then(|r| r.windows.get(&window.window_handle().window_id()))
    else {
        return false;
    };
    let states: Vec<_> = entry.states.iter().filter_map(|s| s.upgrade()).collect();
    let mut found = false;
    for state in states {
        state.update(cx, |s, _| {
            if s.doc.hash == hash && s.mode == Mode::Inline && s.doc.media.is_some() {
                s.seek(secs);
                found = true;
            }
        });
    }
    found
}

// ---------- making views ----------

/// A card's view: made already, or to be made outside any update (see `ArtifactState::make`).
enum Making {
    Now(Result<Box<dyn Surface>, Said>),
    #[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
    Later(Box<dyn FnOnce() -> Result<Box<dyn Surface>, Said>>),
}

fn make_surface(spec: native::Spec, window: &mut Window) -> Making {
    #[cfg(any(test, feature = "test-support"))]
    {
        let _ = window;
        Making::Now(match FAKE.with(|f| f.borrow().clone()) {
            Some(log) => {
                {
                    let mut log = log.borrow_mut();
                    log.made += 1;
                    log.bootstraps.push(spec.bootstrap.clone());
                    log.policies.push(spec.csp.borrow().clone());
                }
                Ok(Box::new(FakeSurface {
                    log,
                    spec,
                    placed: None,
                }))
            }
            None => Err("no web view in tests".into()),
        })
    }
    #[cfg(not(any(test, feature = "test-support")))]
    {
        match raw_window_handle::HasWindowHandle::window_handle(window) {
            Ok(handle) => {
                let parent = handle.as_raw();
                Making::Later(Box::new(move || {
                    native::NativeSurface::new(spec, parent)
                        .map(|s| Box::new(s) as Box<dyn Surface>)
                        .map_err(|why| down::said(&why))
                }))
            }
            Err(e) => {
                tracing::warn!("web view: no window to put it in: {e}");
                Making::Now(Err(down::Down::Place.words()))
            }
        }
    }
}

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static FAKE: RefCell<Option<Rc<RefCell<FakeLog>>>> = const { RefCell::new(None) };
}

/// What stand-in views were asked to do, in a test.
#[cfg(any(test, feature = "test-support"))]
#[derive(Default)]
pub struct FakeLog {
    pub made: usize,
    pub scripts: Vec<String>,
    pub reloads: usize,
    /// Times a page was loaded anew after its process ended.
    pub runs_again: usize,
    /// The bootstrap each view was made with.
    pub bootstraps: Vec<String>,
    /// A page has the keys, as the platform has it (a click in it gave them; giving them back
    /// takes them away).
    pub page_has_keys: bool,
    /// Times the keys were given back to Trek.
    pub keys_back: usize,
    /// Times a view was hidden, or went, while its page still had the keys: on a Mac the window
    /// is left with them (every key beeps, and a click in Trek doesn't take them back); on
    /// Windows they're left with a hidden window, or none.
    pub hidden_with_keys: usize,
    pub gone_with_keys: usize,
    /// When the user last clicked in a page, as the platform saw it (`click`).
    pub clicked: Option<Instant>,
    /// The policy each view was last served under.
    pub policies: Vec<String>,
    /// What a host's name leads to, for the check that it isn't this machine or its network;
    /// a host not here has no address.
    pub addresses: HashMap<String, Vec<std::net::IpAddr>>,
}

#[cfg(any(test, feature = "test-support"))]
impl FakeLog {
    /// The user clicks in a page: the platform sees it, as AppKit's monitor does.
    pub fn click(&mut self) {
        self.clicked = Some(Instant::now());
    }
}

/// Tests on this thread get stand-in views, which log to what this returns (`None`: no views at
/// all, as without WebView2).
#[cfg(any(test, feature = "test-support"))]
pub fn fake_web(on: bool) -> Option<Rc<RefCell<FakeLog>>> {
    let log = on.then(|| Rc::new(RefCell::new(FakeLog::default())));
    FAKE.with(|f| *f.borrow_mut() = log.clone());
    log
}

#[cfg(any(test, feature = "test-support"))]
struct FakeSurface {
    log: Rc<RefCell<FakeLog>>,
    #[allow(dead_code)]
    spec: native::Spec,
    placed: Option<Placement>,
}

#[cfg(any(test, feature = "test-support"))]
impl Surface for FakeSurface {
    fn place(&mut self, at: Option<Placement>, _: &Window) {
        if at.is_none() && self.placed.is_some() && self.log.borrow().page_has_keys {
            self.log.borrow_mut().hidden_with_keys += 1;
        }
        self.placed = at;
    }
    fn eval(&self, js: &str) {
        self.log.borrow_mut().scripts.push(js.to_string());
    }
    fn reload(&self) {
        let mut log = self.log.borrow_mut();
        log.reloads += 1;
        log.policies.push(self.spec.csp.borrow().clone());
    }
    fn run_again(&self) {
        self.log.borrow_mut().runs_again += 1;
    }
    fn clicked(&self) -> Option<Instant> {
        self.log.borrow().clicked
    }
    fn snapshot(&self) -> Option<async_channel::Receiver<Result<Vec<u8>, String>>> {
        None
    }
    fn release_keys(&self) {
        let mut log = self.log.borrow_mut();
        log.page_has_keys = false;
        log.keys_back += 1;
    }
    fn set_background(&self, _: (u8, u8, u8)) {}
    fn placed(&self) -> Option<Placement> {
        self.placed
    }
    fn take_keys(&self) {
        self.log.borrow_mut().page_has_keys = true;
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Drop for FakeSurface {
    fn drop(&mut self) {
        let mut log = self.log.borrow_mut();
        if log.page_has_keys {
            log.gone_with_keys += 1;
        }
    }
}

/// The first live card's page in `window` takes the keys, as a click in it does: the platform
/// gives its view the keys, and the page says so (its bootstrap's `focus`).
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn page_takes_keys(window: &mut Window, cx: &mut App) -> anyhow::Result<()> {
    let state = cx
        .try_global::<Registry>()
        .and_then(|r| r.windows.get(&window.window_handle().window_id()))
        .and_then(|entry| {
            entry
                .states
                .iter()
                .filter_map(|s| s.upgrade())
                .find(|s| s.read(cx).live && s.read(cx).surface.is_some())
        })
        .ok_or_else(|| anyhow::anyhow!("no card's page is on screen"))?;
    state.update(cx, |s, cx| {
        if let Some(surface) = &s.surface {
            surface.take_keys();
        }
        let message = format!(r#"{{"n":"{}","t":"focus"}}"#, s.nonce);
        s.on_event(native::Event::Message(message), window, cx);
    });
    Ok(())
}

/// Web views made since Trek started (the capture build's `artifacts` reports it).
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn views_made(cx: &App) -> u64 {
    cx.try_global::<Registry>().map_or(0, |r| r.made)
}

/// Who has the keys in `window`, as the platform has it (`native::keys_holder`).
#[cfg(feature = "shots")]
pub fn keys_holder(window: &Window) -> String {
    native::keys_holder(window)
}

/// The capture build's `artifacts lose-keys` and `artifacts press-trek` (`native::shots_keys`).
#[cfg(feature = "shots")]
pub fn shots_keys(window: &Window, what: &str) -> anyhow::Result<()> {
    native::shots_keys(window, what).map_err(|e| anyhow::anyhow!(e))
}

/// The cards in `window` as the layer last placed them: whether each is live, and where.
#[cfg(any(test, feature = "test-support", feature = "shots"))]
pub fn placements(window: &Window, cx: &App) -> Vec<ArtifactReport> {
    let Some(entry) = cx
        .try_global::<Registry>()
        .and_then(|r| r.windows.get(&window.window_handle().window_id()))
    else {
        return Vec::new();
    };
    entry
        .states
        .iter()
        .filter_map(|s| s.upgrade())
        .map(|s| {
            let s = s.read(cx);
            ArtifactReport {
                title: s.doc.title.clone(),
                expanded: s.mode == Mode::Expanded,
                has_view: s.surface.is_some(),
                live: s.live,
                loaded: s.loaded,
                height: s.height,
                body: s.geom.as_ref().map(|g| g.body),
                mask: s.geom.as_ref().map(|g| g.mask),
                #[cfg(any(test, feature = "test-support"))]
                placed: s.surface.as_ref().and_then(|v| v.placed()),
                has_snapshot: s.shot.is_some(),
                has_keys: s.has_keys,
            }
        })
        .collect()
}

#[cfg(any(test, feature = "test-support", feature = "shots"))]
#[derive(Debug, Clone)]
#[cfg_attr(any(test, feature = "test-support"), allow(dead_code))]
pub struct ArtifactReport {
    pub title: Option<String>,
    pub expanded: bool,
    pub has_view: bool,
    pub live: bool,
    pub loaded: bool,
    pub height: f32,
    pub body: Option<Bounds<Pixels>>,
    pub mask: Option<Bounds<Pixels>>,
    #[cfg(any(test, feature = "test-support"))]
    pub placed: Option<Placement>,
    pub has_snapshot: bool,
    /// The page has the keyboard.
    pub has_keys: bool,
}

/// Feed a test's stand-in view the page's message `body` (as its bootstrap would send it), for
/// every card in the window. `{nonce}` in `body` is replaced by each view's secret.
#[cfg(any(test, feature = "test-support"))]
pub fn post(window: &mut Window, body: &str, cx: &mut App) {
    let Some(entry) = cx
        .try_global::<Registry>()
        .and_then(|r| r.windows.get(&window.window_handle().window_id()))
    else {
        return;
    };
    let states: Vec<_> = entry.states.iter().filter_map(|s| s.upgrade()).collect();
    for state in states {
        state.update(cx, |s, cx| {
            if s.surface.is_some() {
                let message = body.replace("{nonce}", &s.nonce);
                s.on_event(native::Event::Message(message), window, cx);
            }
        });
    }
}

/// Every test view's page in the window asks to go to `url` (a link, a window, a script's own
/// idea), as the engine would report it; `engine`: its word on a user gesture, where it gives
/// one (Windows).
#[cfg(any(test, feature = "test-support"))]
pub fn wants(window: &mut Window, url: &str, engine: Option<bool>, cx: &mut App) {
    let Some(entry) = cx
        .try_global::<Registry>()
        .and_then(|r| r.windows.get(&window.window_handle().window_id()))
    else {
        return;
    };
    let states: Vec<_> = entry.states.iter().filter_map(|s| s.upgrade()).collect();
    for state in states {
        state.update(cx, |s, cx| {
            if s.surface.is_some() {
                let event = native::Event::Wants {
                    url: url.to_string(),
                    engine,
                };
                s.on_event(event, window, cx);
            }
        });
    }
}

/// The capture build's `browser click-page x y`: the same click, at (`x`, `y`) of web view `web`.
#[cfg(feature = "shots")]
pub fn click_web_view(web: &wry::WebView, x: f64, y: f64) -> Result<(), String> {
    native::click_web_view(web, x, y)
}

/// `keys` pressed in web view `web` as the user's own (the capture build's `browser press`).
#[cfg(all(feature = "shots", target_os = "linux"))]
pub fn press_in_web_view(web: &wry::WebView, keys: &str) -> Result<(), String> {
    native::press_in_web_view(web, keys)
}

/// The capture build's `artifacts click-page x y`: a click of the user's own, as the system
/// delivers one, at (`x`, `y`) of the first live card's page.
#[cfg(feature = "shots")]
pub fn click_page(window: &Window, x: f64, y: f64, cx: &App) -> anyhow::Result<()> {
    let state = first_live(window, cx)?;
    let s = state.read(cx);
    match &s.surface {
        Some(surface) => surface.click_at(x, y).map_err(|e| anyhow::anyhow!(e)),
        None => Ok(()),
    }
}

/// The first live card's page and what the line under it says, for the capture build's `artifacts
/// crash` (which ends the process the page runs in, as a crash would) and `artifacts says`.
#[cfg(feature = "shots")]
fn first_live(window: &Window, cx: &App) -> anyhow::Result<Entity<ArtifactState>> {
    cx.try_global::<Registry>()
        .and_then(|r| r.windows.get(&window.window_handle().window_id()))
        .and_then(|entry| {
            entry
                .states
                .iter()
                .filter_map(|s| s.upgrade())
                .find(|s| s.read(cx).live && s.read(cx).surface.is_some())
        })
        .ok_or_else(|| anyhow::anyhow!("no card's page is on screen"))
}

#[cfg(feature = "shots")]
pub fn crash_page(window: &Window, cx: &App) -> anyhow::Result<()> {
    let state = first_live(window, cx)?;
    let ended = match &state.read(cx).surface {
        Some(surface) => surface.end_process().map_err(|e| anyhow::anyhow!(e))?,
        None => 0,
    };
    anyhow::ensure!(ended > 0, "no page process to end");
    Ok(())
}

/// Whether the first live card's page has loaded, and the line under it (empty: none).
#[cfg(feature = "shots")]
pub fn page_says(window: &Window, cx: &App) -> anyhow::Result<(bool, String)> {
    let state = first_live(window, cx)?;
    let s = state.read(cx);
    let line = s.health.line().map(|l| l.said().into());
    Ok((s.loaded, line.unwrap_or_default()))
}

/// What's behind "Details" under the first live card's page: the page's own words on what failed.
#[cfg(feature = "shots")]
pub fn page_details(window: &Window, cx: &App) -> anyhow::Result<Vec<String>> {
    let details = first_live(window, cx)?.read(cx).health.details();
    Ok(details.into_iter().map(String::from).collect())
}

/// The capture build: the links that would have opened in the user's browser (it opens none),
/// and the hosts each card is asking about.
#[cfg(feature = "shots")]
pub fn outbound(cx: &App) -> (Vec<String>, Vec<String>) {
    cx.try_global::<Registry>()
        .map(|r| {
            let mut asking: Vec<String> =
                r.asks.values().flat_map(|a| a.shown().to_vec()).collect();
            asking.sort();
            (r.opened.clone(), asking)
        })
        .unwrap_or_default()
}

/// Every test view's page in the window loses its process, as the engine would report it.
#[cfg(any(test, feature = "test-support"))]
pub fn end_all(window: &mut Window, cx: &mut App) {
    tell_all(window, || native::Event::Ended, cx);
}

/// Tell every test view in the window that its page has loaded, as the engine would.
#[cfg(any(test, feature = "test-support"))]
pub fn load_all(window: &mut Window, cx: &mut App) {
    tell_all(window, || native::Event::Loaded, cx);
}

#[cfg(any(test, feature = "test-support"))]
fn tell_all(window: &mut Window, event: impl Fn() -> native::Event, cx: &mut App) {
    let Some(entry) = cx
        .try_global::<Registry>()
        .and_then(|r| r.windows.get(&window.window_handle().window_id()))
    else {
        return;
    };
    let states: Vec<_> = entry.states.iter().filter_map(|s| s.upgrade()).collect();
    for state in states {
        state.update(cx, |s, cx| {
            if s.surface.is_some() {
                s.on_event(event(), window, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_LIVE, Registry, SHOT_CAP, SHOTS_BUDGET, Snap, font_stack, views_kept};
    use gpui_kit::{RenderImage, px, size};
    use std::sync::Arc;

    /// A snapshot `w`×`h` pixels: 4 bytes each.
    fn snap(w: u32, h: u32) -> Snap {
        Snap {
            image: Arc::new(RenderImage::new(vec![image::Frame::new(
                image::RgbaImage::new(w, h),
            )])),
            size: size(px(w as f32 / 2.), px(h as f32 / 2.)),
            css: String::new(),
        }
    }

    #[test]
    fn views_are_kept_for_the_cards_on_screen_and_the_nearest_few_and_for_no_more() {
        let inf = f32::INFINITY;
        // Three on screen, two next to it, one far, one not laid out: the nearest of the rest
        // takes the one place there is, and the others get no view to be made and lost.
        let kept = views_kept(&[300., 0., 0., 120., 0., 900., inf]);
        assert_eq!(kept, [false, true, true, true, true, false, false]);
        assert_eq!(kept.iter().filter(|k| **k).count(), MAX_LIVE);
        // More on screen than the most: all keep theirs, and none beyond them.
        let kept = views_kept(&[0., 0., 0., 0., 0., 10.]);
        assert_eq!(kept, [true, true, true, true, true, false]);
        // Few cards: all kept, as far as they are.
        assert_eq!(views_kept(&[0., 500., inf]), [true, true, true]);
        assert!(views_kept(&[]).is_empty());
    }

    #[test]
    fn snapshots_are_kept_by_what_they_weigh_and_the_oldest_go_first() {
        // The tallest card on the default column at 2×: 1760×1440, 10.1 MB.
        let tall = || snap(1760, 1440);
        let each = 1760 * 1440 * 4;
        let fit = SHOTS_BUDGET / each;
        assert!(
            (5..=8).contains(&fit),
            "{fit} of the tallest fit, not the 24 there were"
        );
        let mut registry = Registry::default();
        for doc in 0..24u64 {
            registry.keep_shot(doc, tall());
        }
        // 24 of them would be 243 MB: the budget's worth stay, the latest.
        assert_eq!(registry.shots.len(), fit);
        assert!(registry.shots.bytes() <= SHOTS_BUDGET);
        assert_eq!(registry.retired.len(), 24 - fit, "the rest leave the atlas");
        assert!((24 - fit as u64..24).all(|doc| registry.shots.contains(&doc)));
        // Small cards are light: far more of those are kept than the 24 there were.
        let mut registry = Registry::default();
        for doc in 0..60u64 {
            registry.keep_shot(doc, snap(1760, 320));
        }
        assert!(registry.shots.len() > 24, "{}", registry.shots.len());
    }

    #[test]
    fn a_snapshot_used_again_is_the_last_to_go_and_a_new_one_replaces_its_documents() {
        let each = 1760 * 1440 * 4;
        let fit = (SHOTS_BUDGET / each) as u64;
        let mut registry = Registry::default();
        for doc in 0..fit {
            registry.keep_shot(doc, snap(1760, 1440));
        }
        // The oldest is shown again (its card is made again): it's used, so the next one in
        // pushes out the second oldest instead.
        assert!(registry.shots.get(&0).is_some());
        registry.keep_shot(100, snap(1760, 1440));
        assert!(registry.shots.contains(&0) && !registry.shots.contains(&1));
        // The page pictured again (a theme change): one snapshot for the document, the new one.
        let before = registry.shots.len();
        registry.keep_shot(0, snap(1760, 800));
        assert_eq!(registry.shots.len(), before);
        assert_eq!(registry.shots.peek(&0).unwrap().image.size(0).height.0, 800);
    }

    #[test]
    fn a_snapshot_too_big_to_keep_leaves_what_is_kept_alone() {
        let mut registry = Registry::default();
        registry.keep_shot(1, snap(1760, 720));
        registry.keep_shot(2, snap(1760, 720));
        // A card expanded over a 4K window: 33 MB, over the most one may weigh. Its card holds
        // it while it's drawn; here the document's earlier snapshot stays, with the others.
        let huge = snap(3840, 2160);
        assert!(crate::pictures::weight(&huge.image) > SHOT_CAP);
        registry.keep_shot(2, huge);
        assert_eq!(registry.shots.len(), 2);
        assert_eq!(registry.shots.peek(&2).unwrap().image.size(0).height.0, 720);
        assert!(registry.retired.is_empty());
    }

    #[test]
    fn fonts_fall_back_to_the_systems() {
        assert!(font_stack(".SystemUIFont", false).starts_with("-apple-system"));
        assert!(font_stack("Inter", false).starts_with("\"Inter\", -apple-system"));
        assert!(font_stack("Lilex", true).starts_with("\"Lilex\", ui-monospace"));
        assert!(font_stack("Inter", false).contains("\"Segoe UI Variable Text\", \"Segoe UI\""));
        assert!(
            font_stack("x\"; } body { color: red", false).starts_with("-apple-system"),
            "nothing that breaks out of the stylesheet"
        );
    }
}
