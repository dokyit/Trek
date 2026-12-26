//! How agent answers render: Trek's markdown style and file-path chips — `src/main.rs` becomes a
//! small bordered chip with a file icon that opens the file, like T3 Code and Codex do.
//!
//! The style reads like T3 Code's: soft grey body text with bold in the theme's full foreground,
//! running text across the transcript's whole column (`column`), and sizes, gaps and list
//! spacing that all follow the transcript's text size (`Metrics`). Inline code stays quiet, and
//! folders in path chips take the project's colour.

use crate::fluent;
use crate::picture_size::Known;
use crate::scale::{radius, text};
pub use crate::there::Place;
use crate::there::Placeholder;
use crate::ui::Tip as _;
use gpui_kit::base::Easing;
use gpui_kit::base::text::{TextView, TextViewMotion, TextViewStyle};
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::text::{
    InlineElement, InlineRenderContext, MarkdownNode, MarkdownParseContext, MarkdownPlugin,
    TextViewState, markdown_ast,
};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex};
use gpui_kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// The transcript column's widest, in multiples of the text size: 870 pt at the default 14.5 pt,
/// so answers use a big window instead of leaving half of it empty, and a larger text size
/// widens it in step. Prose, code, tables, cards, the working bar and the composer all share it;
/// a narrower window takes the column down with it.
pub const COLUMN: f32 = 60.;

/// Line height of running text.
pub const LINE_HEIGHT: f32 = 1.65;

/// The transcript column's widest at text size `size`.
pub fn column(size: Pixels) -> Pixels {
    size * COLUMN
}

/// Sizes and spacing of markdown set at `size`, the transcript's text size: all of it scales with
/// the text-size setting, so a larger size keeps the same rhythm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub size: Pixels,
    /// Between paragraphs, code blocks and tables.
    pub paragraph_gap: Pixels,
    /// Between list items.
    pub list_gap: Pixels,
    /// How far a nested list sits in from its parent's text.
    pub list_indent: Pixels,
    /// Above a heading (it starts a section) and below it (it belongs to what follows).
    pub heading_above: Pixels,
    pub heading_below: Pixels,
    /// Code blocks.
    pub code: Pixels,
    /// Table cells' vertical padding.
    pub cell_y: Pixels,
}

impl Metrics {
    pub fn at(size: Pixels) -> Self {
        Self {
            size,
            paragraph_gap: size * 0.8,
            list_gap: size * 0.3,
            list_indent: size * 1.25,
            heading_above: size * 1.1,
            heading_below: size * 0.4,
            code: size * 0.86,
            cell_y: size * 0.5,
        }
    }

    /// A calm scale: answers use headings as section labels, not posters.
    pub fn heading(&self, level: u8) -> Pixels {
        self.size
            * match level {
                1 => 1.3,
                2 => 1.17,
                3 => 1.05,
                _ => 1.,
            }
    }
}

/// The voice a markdown view speaks in: an answer, or the quieter one of the agent's reasoning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tone {
    Prose,
    Muted,
}

/// The colours of markdown text. Body text is a soft grey and bold the theme's full foreground,
/// so emphasis stands out by colour as well as weight (dimming the body alone flattens it,
/// brightening bold alone has nowhere to go).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    pub body: Hsla,
    pub strong: Hsla,
    /// List bullets and numbers.
    pub marker: Hsla,
}

/// How much of the foreground body text keeps. Paper's foreground is near-black on white, so it
/// takes a little more off for the same softness.
fn body_share(dark: bool) -> f32 {
    if dark { 0.86 } else { 0.82 }
}

impl Ink {
    pub fn new(foreground: Hsla, muted: Hsla, dark: bool, tone: Tone) -> Self {
        let body = foreground.opacity(body_share(dark));
        // Night's foreground is a soft white: bold goes the rest of the way to white.
        let strong = if dark {
            Hsla {
                l: foreground.l + (1. - foreground.l) * 0.5,
                ..foreground
            }
        } else {
            foreground
        };
        match tone {
            Tone::Prose => Self {
                body,
                strong,
                marker: muted,
            },
            // Reasoning reads a step quieter throughout: its bold is the answer's body.
            Tone::Muted => Self {
                body: muted,
                strong: body,
                marker: muted,
            },
        }
    }
}

/// Trek's markdown style at `size`, in `tone`: body, bold and heading colours from the theme,
/// quiet inline code, bordered code blocks and hairline tables.
pub fn style(size: Pixels, tone: Tone, cx: &App) -> TextViewStyle {
    let theme = cx.theme();
    let m = Metrics::at(size);
    let ink = Ink::new(
        theme.foreground,
        theme.muted_foreground,
        theme.mode.is_dark(),
        tone,
    );
    // The base style counts its gaps in rems; Trek's follow the transcript's text size instead.
    let rem = |p: Pixels| rems(p / theme.font_size);
    let line = theme.foreground.opacity(0.08);
    let code_block = StyleRefinement::default()
        .bg(theme.foreground.opacity(0.035))
        .border_1()
        .border_color(line)
        .rounded(px(fluent::surface(radius::CARD)))
        .px(px(12.))
        .py(px(12.))
        .text_size(m.code)
        .line_height(relative(1.55))
        .text_color(theme.foreground.opacity(0.92));
    let table = StyleRefinement::default()
        .border_1()
        .border_color(line)
        .rounded(px(fluent::control(radius::BUTTON)));
    let table_head = StyleRefinement::default()
        .bg(theme.foreground.opacity(0.035))
        .text_color(ink.strong)
        .font_weight(FontWeight::MEDIUM);
    let table_cell = StyleRefinement::default().px(px(12.)).py(m.cell_y);
    TextViewStyle::default()
        .with_foreground(ink.body)
        .with_strong(ink.strong)
        .with_muted_foreground(theme.muted_foreground)
        .with_link(crate::palette::link(cx))
        .with_selection(theme.selection)
        .with_code_background(theme.foreground.opacity(0.035))
        .with_border(line)
        .with_dark(theme.mode.is_dark())
        .with_paragraph_gap(rem(m.paragraph_gap))
        .with_list_gap(rem(m.list_gap))
        .with_list_indent(rem(m.list_indent))
        .with_list_marker(ink.marker)
        .with_heading(move |level| {
            StyleRefinement::default()
                .text_size(m.heading(level))
                .line_height(relative(1.3))
                .text_color(ink.strong)
                .pt(m.heading_above)
                .pb(m.heading_below)
        })
        .with_code_block(code_block)
        .with_table(table)
        .with_table_head(table_head)
        .with_table_cell(table_cell)
        .with_inline_code(HighlightStyle {
            background_color: Some(theme.foreground.opacity(0.075)),
            color: Some(theme.foreground.opacity(0.92)),
            ..Default::default()
        })
}

/// A markdown view of an agent's answer in `place` (its folder here, or the thread on another
/// machine whose files it names), set at `size`, with Trek's style and path
/// chips. `folder`: the tint of folder icons in the chips (the project's colour).
pub fn view(
    state: &Entity<TextViewState>,
    place: impl Into<Place>,
    folder: Option<Hsla>,
    size: Pixels,
    cx: &App,
) -> TextView {
    dress(
        TextView::new(state),
        place.into(),
        folder,
        size,
        Tone::Prose,
        None,
        None,
        None,
        None,
        cx,
    )
}

/// `view`, with Trek's native visualization blocks and live pages enabled. Assistant answers use
/// this; tool output, reasoning and secondary previews keep treating the same fences as ordinary
/// code.
/// `live`: the answer is still streaming in, so a visualization block it hasn't closed yet is
/// drawn as far as it's written (in a finished answer one left open can't be drawn).
/// `reply`: all the agent said in this reply, for the viewer to step through its pictures.
pub fn answer(
    state: &Entity<TextViewState>,
    place: impl Into<Place>,
    folder: Option<Hsla>,
    size: Pixels,
    live: bool,
    reply: Reply,
    cx: &App,
) -> TextView {
    dress(
        TextView::new(state),
        place.into(),
        folder,
        size,
        Tone::Prose,
        Some(live),
        None,
        None,
        Some(reply),
        cx,
    )
}

/// `view`, for the agent's reasoning: the same markdown, a step quieter.
pub fn thought(
    state: &Entity<TextViewState>,
    place: impl Into<Place>,
    folder: Option<Hsla>,
    size: Pixels,
    cx: &App,
) -> TextView {
    dress(
        TextView::new(state),
        place.into(),
        folder,
        size,
        Tone::Muted,
        None,
        None,
        None,
        None,
        cx,
    )
}

/// `view` of `text` with its state kept by the window under `id`, for answers shown outside the
/// transcript (the side chat, which gets visualization blocks; notes have `note`). `live` as
/// for `answer`. `images_within`: the column's width, for a column narrower than the widest an
/// image is drawn; images are drawn no wider than it.
#[allow(clippy::too_many_arguments)]
pub fn keyed(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    place: impl Into<Place>,
    folder: Option<Hsla>,
    size: Pixels,
    visualizations: bool,
    live: bool,
    images_within: Option<Pixels>,
    cx: &App,
) -> TextView {
    let (text, place) = (text.into(), place.into());
    let reply = Reply::of(place.clone(), text.clone());
    dress(
        TextView::markdown(id, text),
        place,
        folder,
        size,
        Tone::Prose,
        visualizations.then_some(live),
        None,
        images_within,
        Some(reply),
        cx,
    )
}

/// `view` with an answer's images: a file on disk drawn, and one on the web, missing or that
/// Trek can't draw a placeholder (`LocalImages`), never handed to GPUI's loader, which has no
/// HTTP client. For markdown that isn't an answer (a release's notes).
pub fn with_images(
    view: gpui_kit::component::text::TextView,
) -> gpui_kit::component::text::TextView {
    view.plugin(LocalImages {
        place: Place::Here(None),
        within: None,
        reply: None,
    })
}

/// A note as it reads (its id keys the view's state): links and images relative to the notes
/// folder, pictures fit to the preview and opened in the viewer (see `note_images`).
pub fn note(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    images: crate::note_images::NoteImages,
    size: Pixels,
    cx: &App,
) -> TextView {
    let dir = images.dir.clone();
    dress(
        TextView::markdown(id, text),
        Some(dir).into(),
        None,
        size,
        Tone::Prose,
        None,
        Some(images),
        None,
        None,
        cx,
    )
}

/// Text streaming in fades in, as it arrives.
pub fn streaming() -> TextViewMotion {
    TextViewMotion::default()
        .with_stream_fade(Duration::from_millis(280))
        .with_stream_fade_stagger(Duration::from_millis(10))
        .with_stream_fade_easing(Easing::EaseOut)
}

/// `visualizations`: draw `trek-viz` blocks and run `trek-html` ones, and whether the text is
/// still streaming in. `note_images`: a note's pictures, instead of an answer's. `images_within`:
/// as for `keyed`. `reply`: as for `answer`; without one a picture opens by itself.
#[allow(clippy::too_many_arguments)]
fn dress(
    view: TextView,
    place: Place,
    folder: Option<Hsla>,
    size: Pixels,
    tone: Tone,
    visualizations: Option<bool>,
    note_images: Option<crate::note_images::NoteImages>,
    images_within: Option<Pixels>,
    reply: Option<Reply>,
    cx: &App,
) -> TextView {
    let link_place = place.clone();
    let link_reply = reply.clone();
    let theme = cx.theme();
    let ink = Ink::new(
        theme.foreground,
        theme.muted_foreground,
        theme.mode.is_dark(),
        tone,
    )
    .body;
    let view = view
        .selectable(true)
        .style(style(size, tone, cx))
        .text_size(size)
        .line_height(relative(LINE_HEIGHT))
        // A Trek theme may set the conversation in another family than the interface.
        .when_some(crate::themes::conversation_font(cx), |view, family| {
            view.font_family(family)
        });
    let view = match note_images {
        Some(images) => view
            .plugin(crate::note_images::NoteVideos {
                dir: images.dir.clone(),
            })
            .plugin(images),
        None => view.plugin(LocalImages {
            place: place.clone(),
            within: images_within,
            reply: reply.clone(),
        }),
    };
    let view = view
        .plugin(PathChips {
            place: place.clone(),
            folder,
            reply,
        })
        // TeX math: `$…$` and `\(…\)` inline, `$$…$$` and `\[…\]` on their own, typeset.
        .plugin(crate::math::InlineMath)
        .plugin(crate::math::DisplayMath { size, ink })
        .on_link_click(move |url, event, window, cx| {
            // The right button is the transcript's menu's, which copies the link.
            if event.is_right_click() {
                return;
            }
            // A trek:// link is Trek's own to open (a thread an agent handed work to, a file);
            // a link to an image on disk previews it here; to another file or folder, opens it
            // with the system; a web or mail address opens in the browser or the mail app. What
            // an agent writes can name anything, so a file that runs a program when it's opened,
            // or a link another app takes (ssh:, smb:, vscode:), asks first, showing where it
            // goes; javascript: and data: links open nowhere.
            // In a thread on another machine, its files are fetched from there first.
            let cwd = match &link_place {
                Place::Here(cwd) => cwd.as_deref(),
                Place::There(there) => {
                    let reply = link_reply.as_ref();
                    return crate::there::follow_link(there, url, reply, window, cx);
                }
            };
            // A page of a PDF (`notes.pdf#page=12`, a tutor's citation) opens beside the
            // thread at that page.
            if let Some(page) = pdf_page(url, cwd)
                && cx.has_global::<crate::workspace::GlobalWorkspace>()
            {
                let ws = crate::workspace::workspace_global(cx);
                return ws.update(cx, |_, cx| {
                    cx.emit(crate::workspace::WorkspaceEvent::OpenInBrowser(page))
                });
            }
            match click(url, cwd, Path::exists) {
                Click::Preview(path) => open_picture(path, link_reply.as_ref(), window, cx),
                what => follow(what, url, window, cx),
            }
        });
    // Liveness is read only when rendering, so the answer finishing doesn't reparse it.
    // Interactive artifacts (`trek-html`) go where visualizations do: answers and the side chat,
    // never reasoning, tool output or notes. So do videos an answer links (`video`).
    let view = match visualizations {
        Some(live) => view
            .plugin(crate::video::AnswerVideos {
                place: place.clone(),
            })
            .plugin(crate::visualization::VisualizationPlugin {
                live,
                size,
                place: place.clone(),
            })
            .plugin(crate::artifact::ArtifactPlugin { live, size, place }),
        None => view,
    };
    view.code_block_actions(|block, _, cx| {
        // Language label and a copy button in the block's corner.
        let code = block.code().to_string();
        let lang = block.lang().map(|l| l.to_string()).unwrap_or_default();
        // A split's panes are narrow enough for code to run under the corner: the label steps
        // aside there, and the button stays.
        let split = cx
            .try_global::<crate::workspace::GlobalWorkspace>()
            .is_some_and(|ws| ws.0.read(cx).split_live().is_some());
        let lang = if split { String::new() } else { lang };
        let muted = cx.theme().muted_foreground;
        h_flex()
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .gap(px(6.))
            .text_size(px(text::LABEL))
            .text_color(muted)
            .when(!lang.is_empty(), |el| el.child(lang))
            .child(
                gpui_kit::component::button::Button::new("copy")
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::Copy).text_color(muted))
                    .tooltip("Copy")
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                        crate::toast::push(window, "Copied", cx);
                    }),
            )
    })
}

struct PathRef {
    /// What the agent wrote.
    raw: String,
    /// Where to look on disk, if safe to check.
    at: Option<PathBuf>,
}

struct PathChip {
    resolved: Option<PathBuf>,
    dir: bool,
    tip: String,
    /// The disk hasn't said yet.
    waiting: bool,
}

impl PathRef {
    /// Look up the path when drawing: the file can change without the answer changing.
    fn inspect(&self, is_dir: impl FnOnce(&Path) -> Result<bool, std::io::ErrorKind>) -> PathChip {
        use std::io::ErrorKind::{NotADirectory, NotFound, WouldBlock};

        // Normalizing the separators in locate drops a trailing separator.
        let folder_only = path_part(&self.raw).ends_with(['/', '\\']);
        let Some(at) = &self.at else {
            return PathChip {
                resolved: None,
                dir: folder_only,
                tip: self.raw.clone(),
                waiting: false,
            };
        };
        let mut shown = trek_core::paths::tildify(at);
        if folder_only && !shown.ends_with(std::path::MAIN_SEPARATOR) {
            shown.push(std::path::MAIN_SEPARATOR);
        }
        let said = is_dir(at);
        let tip = match said {
            Ok(dir) if dir || !folder_only => {
                return PathChip {
                    resolved: Some(at.clone()),
                    dir,
                    tip: shown,
                    waiting: false,
                };
            }
            Ok(_) | Err(NotFound | NotADirectory) => format!("Not found: {shown}"),
            Err(WouldBlock) => shown,
            Err(_) => format!("Unavailable: {shown}"),
        };
        PathChip {
            resolved: None,
            dir: folder_only,
            tip,
            waiting: said == Err(WouldBlock),
        }
    }
}

/// What an agent said in one reply, and where the files it names are. A long answer is drawn in
/// parts, and a reply may be several answers with work between them, so a picture's own text
/// doesn't have them all. It's read when a picture is clicked: more may have come since it was
/// drawn.
#[derive(Clone)]
pub struct Reply(Said);

type Said = Arc<dyn Fn(&App) -> Vec<(Place, SharedString)> + Send + Sync>;

impl Reply {
    pub fn new(said: impl Fn(&App) -> Vec<(Place, SharedString)> + Send + Sync + 'static) -> Self {
        Self(Arc::new(said))
    }

    /// A reply that is `text` alone.
    pub fn of(place: Place, text: SharedString) -> Self {
        Self::new(move |_| vec![(place.clone(), text.clone())])
    }

    /// The pictures it shows, links or names that can be drawn here, each once, as they come. A
    /// disk that doesn't answer isn't waited for: a picture on one is left out.
    fn pictures(&self, cx: &App) -> Vec<PathBuf> {
        use crate::image_preview::at_hand;
        let mut all: Vec<PathBuf> = vec![];
        for (place, text) in (self.0)(cx) {
            for name in pictures_named(&text) {
                let path = match &place {
                    Place::Here(cwd) => match &name {
                        // As it's drawn (`LocalImages`), so it's found by the same path.
                        Named::Linked(url) => picture_path(url, cwd.as_deref(), |p| at_hand(p, cx)),
                        Named::Written(raw) => locate(raw, cwd.as_deref()),
                    },
                    Place::There(there) => {
                        use crate::machines::media::{Shown, What, peek};
                        let (Named::Linked(link) | Named::Written(link)) = name;
                        match peek(&there.key(What::Picture(link)), cx) {
                            Some(Shown::Ready(path)) => Some(path),
                            _ => None,
                        }
                    }
                };
                if let Some(path) = path
                    && crate::mentions::is_image(&path)
                    && !all.contains(&path)
                {
                    // All of them are being read before the first is waited for.
                    crate::picture_size::expect(&path);
                    all.push(path);
                }
            }
        }
        all.retain(|path| at_hand(path, cx));
        all
    }
}

/// How a text names a picture.
#[derive(Debug, Clone, PartialEq)]
enum Named {
    /// As an image or a link.
    Linked(String),
    /// As a path in code.
    Written(String),
}

/// The pictures `text` names, in order: its images, links to one and paths of one in code (never
/// what a code block says).
fn pictures_named(text: &str) -> Vec<Named> {
    use markdown_ast::Node;
    fn walk(node: &Node, out: &mut Vec<Named>) {
        let is_image = |s: &str| crate::mentions::is_image(Path::new(s.trim()));
        match node {
            Node::Image(image) => out.push(Named::Linked(image.url.trim().to_string())),
            Node::Link(link) if is_image(&link.url) => {
                out.push(Named::Linked(link.url.trim().to_string()))
            }
            Node::InlineCode(code) if looks_like_path(&code.value) && is_image(&code.value) => {
                out.push(Named::Written(code.value.trim().to_string()))
            }
            _ => {}
        }
        for child in node.children().into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = vec![];
    let options = markdown::ParseOptions::gfm();
    if let Ok(tree) = gpui_kit::base::text::markdown_to_mdast(text, &options) {
        walk(&tree, &mut out);
    }
    out
}

/// Open the picture at `path` in the viewer, among the others of the `reply` it's in.
pub(crate) fn open_picture(
    path: PathBuf,
    reply: Option<&Reply>,
    window: &mut Window,
    cx: &mut App,
) {
    let all = reply.map(|r| r.pictures(cx)).unwrap_or_default();
    match all.iter().position(|p| *p == path) {
        Some(at) => crate::image_preview::open(all, at, window, cx),
        None => crate::image_preview::open(vec![path], 0, window, cx),
    }
}

/// What clicking a link in an answer, a note or a message does ([`click`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Click {
    /// `trek://`: Trek's own (`deep_link`).
    Trek,
    /// A picture on disk, previewed here.
    Preview(PathBuf),
    /// Another file or a folder, opened with the system.
    Open(PathBuf),
    /// A file that runs a program when it's opened (`runs_when_opened`): asked about first.
    AskOpen(PathBuf),
    /// `http:`, `https:` or `mailto:`, opened in the browser or the mail app.
    Web,
    /// Any other scheme (`ssh:`, `smb:`, `vscode:`, `ms-settings:`): another app takes it, so
    /// it's asked about first. Carries the scheme.
    AskUrl(String),
    /// `javascript:`, `data:` and the like, and a `file:` address that names no file here:
    /// nothing to open. Carries the scheme.
    Refuse(String),
    /// Neither a file here nor an address.
    Nothing,
}

impl Click {
    /// What clicking a link to the file at `path` does.
    pub(crate) fn of_file(path: PathBuf) -> Self {
        if crate::image_preview::showable(&path) {
            Click::Preview(path)
        } else if runs_when_opened(&path) {
            Click::AskOpen(path)
        } else {
            Click::Open(path)
        }
    }
}

/// What clicking `url` does, for a link in text an agent wrote (or anyone it read): `exists`
/// asks the disk.
pub(crate) fn click(url: &str, cwd: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Click {
    if url.starts_with("trek://") {
        return Click::Trek;
    }
    if let Some(path) = link_path_by(url, cwd, &exists) {
        return Click::of_file(path);
    }
    if !is_url(url) {
        return Click::Nothing;
    }
    let scheme = url
        .split_once(':')
        .map(|(s, _)| s.to_ascii_lowercase())
        .unwrap_or_default();
    match scheme.as_str() {
        "http" | "https" | "mailto" => Click::Web,
        "javascript" | "vbscript" | "data" | "blob" | "about" | "file" => Click::Refuse(scheme),
        _ => Click::AskUrl(scheme),
    }
}

/// Do what clicking the link `url` does (`click`).
pub(crate) fn follow(what: Click, url: &str, window: &mut Window, cx: &mut App) {
    match what {
        Click::Trek => crate::deep_link::open(url, cx),
        Click::Preview(path) => crate::image_preview::open(vec![path], 0, window, cx),
        Click::Open(path) => cx.open_with_system(&path),
        Click::Web => cx.open_url(url),
        Click::AskOpen(path) => {
            let detail = format!(
                "{}\n\nOpening it runs a program. Only open it if you know what it does.",
                path.display()
            );
            ask_then(
                window,
                cx,
                "Open a file that runs a program?",
                &detail,
                move |cx| cx.open_with_system(&path),
            );
        }
        Click::AskUrl(scheme) => {
            let detail = format!(
                "{url}\n\nThis link opens in the app that takes {scheme}: links. Only open it if you know where it goes."
            );
            let url = url.to_string();
            ask_then(
                window,
                cx,
                "Open a link in another app?",
                &detail,
                move |cx| cx.open_url(&url),
            );
        }
        Click::Refuse(scheme) => {
            crate::toast::push(window, format!("Trek doesn't open {scheme}: links"), cx)
        }
        Click::Nothing => crate::toast::push(window, format!("No file or URL at {url}"), cx),
    }
}

/// Ask `title` (with `detail`, which names what opens) before `then`.
fn ask_then(
    window: &mut Window,
    cx: &mut App,
    title: &str,
    detail: &str,
    then: impl FnOnce(&mut App) + 'static,
) {
    let answer = window.prompt(
        PromptLevel::Warning,
        title,
        Some(detail),
        &["Open", "Cancel"],
        cx,
    );
    cx.spawn(async move |cx| {
        if answer.await == Ok(0) {
            cx.update(then);
        }
    })
    .detach();
}

/// Whether opening `path` with the system runs a program rather than showing a document: an app
/// or installer, a script or shortcut the system runs (`.command`, `.sh`, `.bat`, `.ps1`, `.lnk`,
/// `.webloc`…), or, on a Mac or Linux, a file marked executable.
fn runs_when_opened(path: &Path) -> bool {
    const RUN: &[&str] = &[
        "app",
        "command",
        "tool",
        "terminal",
        "sh",
        "bash",
        "zsh",
        "csh",
        "ksh",
        "fish",
        "py",
        "pl",
        "rb",
        "workflow",
        "action",
        "scpt",
        "scptd",
        "applescript",
        "pkg",
        "mpkg",
        "dmg",
        "jar",
        "webloc",
        "inetloc",
        "fileloc",
        "url",
        "lnk",
        "exe",
        "msi",
        "msix",
        "appx",
        "appinstaller",
        "bat",
        "cmd",
        "com",
        "ps1",
        "psm1",
        "vbs",
        "vbe",
        "js",
        "jse",
        "wsf",
        "wsh",
        "hta",
        "scr",
        "cpl",
        "msc",
        "reg",
        "appref-ms",
        "library-ms",
        "search-ms",
        "searchconnector-ms",
        "application",
        "desktop",
        "appimage",
        "run",
        "bin",
        // Linux's packages: opening one starts an installer.
        "deb",
        "rpm",
        "snap",
        "flatpak",
        "flatpakref",
        "flatpakrepo",
    ];
    let by_name = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| RUN.contains(&e.to_ascii_lowercase().as_str()));
    #[cfg(unix)]
    let marked = {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    #[cfg(not(unix))]
    let marked = false;
    by_name || marked
}

/// The file a link points at on disk, if it does: absolute and `~` paths as written, `file://`
/// unwrapped, and relative links resolved against the answer's folder. Only real paths count.
pub fn link_path(url: &str, cwd: Option<&Path>) -> Option<PathBuf> {
    link_path_by(url, cwd, |p| p.exists())
}

/// A link to a page of a PDF on disk (`book.pdf#page=12`, `p.12` style citations written as
/// links), as the address the Browser opens it at; `None` for any other link.
pub fn pdf_page(url: &str, cwd: Option<&Path>) -> Option<String> {
    let (file, fragment) = url.split_once('#')?;
    let page: u32 = fragment
        .strip_prefix("page=")?
        .split('&')
        .next()?
        .trim()
        .parse()
        .ok()?;
    let path = link_path(file, cwd)?;
    let pdf = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if !pdf || page == 0 {
        return None;
    }
    Some(format!("{}#page={page}", file_url(&path)))
}

/// `path` as a `file://` address: forward slashes, a slash before a Windows drive, and every
/// byte but the safe ones percent-encoded.
pub(crate) fn file_url(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let lead = if text.starts_with('/') { "" } else { "/" };
    let encoded: String = text
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~/:".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("file://{lead}{encoded}")
}

/// [`link_path`], asking `exists` of the disk.
fn link_path_by(url: &str, cwd: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let raw = url.strip_prefix("file://").unwrap_or(url);
    // `file:///C:/x.png`: a drive after the slash that starts a file URL's path.
    let raw = match raw.strip_prefix('/') {
        Some(rest) if drive_prefix(rest) => rest,
        _ => raw,
    };
    // A file on another computer (`\\server\share\…`) isn't looked at: an answer's link or picture
    // is read as it's drawn, and looking would connect there (on Windows, offering the user's
    // sign-in), whoever wrote the link.
    let here = |p: PathBuf| (!trek_core::paths::reaches_out(&p, cwd)).then_some(p);
    let path = here(resolve_link(raw, cwd)?)?;
    if exists(&path) {
        return Some(path);
    }
    // Markdown writes a space in a link as `%20`; the literal path wins when it exists.
    if raw.contains('%') {
        let path = here(resolve_link(&crate::note_images::percent_decode(raw), cwd)?)?;
        return exists(&path).then_some(path);
    }
    None
}

fn resolve_link(raw: &str, cwd: Option<&Path>) -> Option<PathBuf> {
    if let Some(rest) = raw.strip_prefix("~/") {
        Some(trek_core::paths::home().join(rest))
    } else if raw.starts_with('/') || Path::new(raw).is_absolute() {
        Some(PathBuf::from(raw))
    } else if raw.contains(':') {
        None
    } else {
        Some(cwd?.join(raw))
    }
}

/// `url` has a scheme — https:, mailto:, vscode: — so the system can open it.
pub(crate) fn is_url(s: &str) -> bool {
    let Some((scheme, _)) = s.split_once(':') else {
        return false;
    };
    scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Inline code that names a file or folder.
fn looks_like_path(s: &str) -> bool {
    looks_like_path_on(s, cfg!(windows))
}

/// A path as Windows writes it, on any platform: a drive (`C:\`, `C:/`), a share (`\\server`),
/// or a start of `~\`, `.\` or `..\`. Its `\` separates as `/` does.
fn windows_style(s: &str) -> bool {
    drive_prefix(s)
        || [r"\\", r"~\", r".\", r"..\"]
            .iter()
            .any(|p| s.starts_with(p))
}

/// `C:\` or `C:/` at the start.
pub(crate) fn drive_prefix(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/')
}

/// The separators of `s`: `/`, and `\` in a Windows-style path, or anywhere on Windows
/// (`windows`), where `src\main.rs` is a path; elsewhere a `\` is text (`\d+`).
fn separators(s: &str, windows: bool) -> &'static [char] {
    if windows || windows_style(s) {
        &['/', '\\']
    } else {
        &['/']
    }
}

/// `looks_like_path` on Windows (`windows`) or elsewhere: a value, so either platform's tests
/// check both.
fn looks_like_path_on(s: &str, windows: bool) -> bool {
    let s = s.trim();
    let rooted =
        s.starts_with('/') || s.starts_with('~') || drive_prefix(s) || s.starts_with(r"\\");
    if s.is_empty() || s.len() > 260 || s.contains(char::is_whitespace) && !rooted {
        return false;
    }
    let seps = separators(s, windows);
    if s.contains("://")
        || s.starts_with('-')
        || s.contains(['(', ')', '{', '}', '=', ';', '<', '>', '|', '`', '"', '\''])
        // A `\` that doesn't separate is text: a regex, an escape.
        || (s.contains('\\') && !seps.contains(&'\\'))
    {
        return false;
    }
    let has_sep = s.contains(seps);
    let file = s.trim_end_matches(seps).rsplit(seps).next().unwrap_or(s);
    let has_ext = file.rsplit_once('.').is_some_and(|(stem, ext)| {
        !stem.is_empty()
            && (1..=6).contains(&ext.len())
            && ext.starts_with(|c: char| c.is_ascii_alphabetic())
            && ext.chars().all(|c| c.is_ascii_alphanumeric())
    });
    let dotfile = file.starts_with('.')
        && file.len() > 1
        && file[1..]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_');
    (has_sep
        && (has_ext || s.ends_with(seps) || rooted || s.starts_with("./") || s.starts_with(r".\")))
        || (has_ext && !file.contains(".."))
        || dotfile
}

/// The path in a chip's text, without a `:line[:col]` after it (a drive's `C:` stays).
fn path_part(raw: &str) -> &str {
    let raw = raw.trim();
    let skip = if drive_prefix(raw) { 2 } else { 0 };
    match raw[skip..].find(':') {
        Some(i) => &raw[..skip + i],
        None => raw,
    }
}

/// Where a path an answer names would be on disk, without looking. `None` where it isn't looked
/// for: relative with no folder to be in, or on another computer.
fn locate(raw: &str, cwd: Option<&Path>) -> Option<PathBuf> {
    // The whole text first: a GVFS mount's name has colons in it (`smb-share:server=…`), which
    // `path_part` would take for a line number's and cut the server off.
    if trek_core::paths::reaches_out(Path::new(raw.trim()), cwd) {
        return None;
    }
    let raw = path_part(raw);
    let p = if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix(r"~\")) {
        trek_core::paths::home().join(rest)
    } else if raw.starts_with('/') || Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        cwd?.join(raw)
    };
    // Rebuilt from its parts, so it's written with the platform's separators: `src/x.rs` joined
    // to a Windows folder mixes them, and the tooltip shows it.
    let p: PathBuf = p.components().collect();
    // Another computer's (`\\server\share`): looking would connect there as the chip is drawn.
    (!trek_core::paths::reaches_out(&p, cwd)).then_some(p)
}

/// A path that stays in the thread's folder `cwd`: relative ones that don't climb out of it, and
/// absolute ones under it. Only these folders wear the project's colour; `~/` or `/tmp/` aren't
/// the project's.
fn in_folder(raw: &str, cwd: Option<&Path>) -> bool {
    let raw = path_part(raw);
    let path = match raw.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            trek_core::paths::home().join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(raw),
    };
    if path
        .components()
        .any(|c| c == std::path::Component::ParentDir)
    {
        return false;
    }
    path.is_relative() || cwd.is_some_and(|cwd| path.starts_with(cwd))
}

struct PathChips {
    place: Place,
    /// Folder icons' tint: the project's colour.
    folder: Option<Hsla>,
    reply: Option<Reply>,
}

impl MarkdownPlugin for PathChips {
    fn name(&self) -> &str {
        "trek-path"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::InlineCode(code) = node else {
            return None;
        };
        if !looks_like_path(&code.value) {
            return None;
        }
        let raw = code.value.trim().to_string();
        let at = match &self.place {
            Place::Here(cwd) => locate(&raw, cwd.as_deref()),
            Place::There(_) => None,
        };
        Some(
            MarkdownNode::new(
                "trek-path",
                PathRef {
                    raw: raw.clone(),
                    at,
                },
            )
            .text(raw),
        )
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        let data = node.data::<PathRef>()?;
        let theme = cx.theme();
        // `\` separates here too: a chip is only made of a `\` path where it does.
        let seps: &[char] = &['/', '\\'];
        let PathChip {
            resolved,
            dir,
            tip,
            waiting,
        } = data.inspect(|path| {
            let said = crate::system::lately::is_dir(path, cx);
            said.unwrap_or(Err(std::io::ErrorKind::WouldBlock))
        });
        // On another machine it isn't looked for: it's drawn as there, which it was when the
        // agent wrote it.
        let there = match &self.place {
            Place::Here(_) => None,
            Place::There(there) => Some(there),
        };
        let real = resolved.is_some() || there.is_some();
        let trimmed = data.raw.trim_end_matches(seps);
        let label = trimmed
            .rsplit(seps)
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(trimmed)
            .to_string();
        // scale: ok, in proportion to the answer's text
        let size = context.font_size() * 0.88;
        let height = context.line_height().min(context.font_size() * 1.5);
        let id = SharedString::from(format!("path-{}", data.raw));
        // Files wear their type's colour, folders the project's (others' folders stay neutral). A
        // path that isn't there wears none, its name muted and its icon dimmed: it opens nothing.
        let tint = if !real {
            crate::file_icon::Tint {
                fill: transparent_black(),
                ink: theme.muted_foreground,
            }
        } else if dir {
            match self.folder.filter(|_| match &self.place {
                Place::Here(cwd) => in_folder(&data.raw, cwd.as_deref()),
                // Its folder there isn't known, so only a relative path is surely in it.
                Place::There(_) => {
                    let raw = data.raw.as_str();
                    !raw.starts_with(['~', '/', '\\']) && !drive_prefix(raw) && in_folder(raw, None)
                }
            }) {
                Some(c) => crate::file_icon::tint_of(c, cx),
                None => crate::file_icon::tint("", cx),
            }
        } else {
            crate::file_icon::tint(path_part(trimmed), cx)
        };
        let hover = tint.fill;
        let chip = h_flex()
            .id(id)
            .test_support()
            .h(height)
            // Room for the wash under the pointer; a name that opens nothing has none.
            .px(px(if real || waiting { 2. } else { 0. }))
            .gap(px(4.))
            .rounded(px(radius::TAG))
            .text_size(size)
            .font_family(theme.mono_font_family.clone())
            .text_color(tint.ink)
            .child(
                div()
                    .flex_none()
                    .when(!real, |el| el.opacity(0.5))
                    .child(if dir {
                        crate::file_icon::folder(path_part(trimmed), false, size, cx)
                    } else {
                        crate::file_icon::badge(path_part(trimmed), size, cx)
                    }),
            )
            .child(label);
        let raw = path_part(&data.raw);
        let tip = match there {
            Some(there) => format!("On {}: {raw}", there.machine(cx)).into(),
            None => tip,
        };
        let ask = there.and_then(|there| crate::there::path_click(there, raw, self.reply.clone()));
        let reply = self.reply.clone();
        let chip = chip
            .tip(tip)
            .when_some(ask, |el, ask| {
                el.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(move |_, window, cx| ask(window, cx))
            })
            .when_some(resolved, |el, path| {
                el.cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .on_click(move |_, window, cx| {
                        // A folder that is really a program (an app bundle) is shown in
                        // its folder, not started: a link to one asks first (`click`).
                        if path.is_dir() && runs_when_opened(&path) {
                            cx.reveal_path(&path)
                        } else if path.is_dir() {
                            cx.open_with_system(&path)
                        } else if crate::image_preview::showable(&path) {
                            open_picture(path.clone(), reply.as_ref(), window, cx)
                        } else {
                            cx.reveal_path(&path)
                        }
                    })
            });
        // Sit on the text baseline: the chip is a little taller than the glyphs around it.
        let baseline = (height + context.font_size() * 0.7) / 2.;
        Some(InlineElement::new(chip).with_baseline(baseline))
    }
}

/// An image an answer shows from disk (`![shot](out/shot.png)`). Whether it's there and how big it
/// is, is asked as it's drawn: neither may be known yet, and the answer is read only once.
struct LocalImage {
    path: PathBuf,
    /// The link as written.
    link: String,
    /// The alt text, as written (empty when there's none).
    alt: String,
}

/// An image an answer shows from the disk of the machine its thread runs on.
struct ThereImage {
    /// The link as written.
    link: String,
    alt: String,
}

/// An image in an answer Trek doesn't draw, and why: shown as a placeholder naming it.
#[derive(Debug, Clone, PartialEq)]
struct UnshownImage {
    /// The link as written.
    link: String,
    /// The alt text, as written (empty when there's none).
    alt: String,
    why: Unshown,
}

/// Why an answer's image isn't drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unshown {
    /// On the web: an answer doesn't fetch pictures by itself (a note does, `note_images`).
    Web,
    /// Not on disk where it says (or on another computer, which isn't looked at).
    Missing,
    /// On disk, but not something Trek draws.
    Unreadable,
}

/// What an answer does with an image linked as `url`.
#[derive(Debug, Clone, PartialEq)]
enum AnswerImage {
    /// A file on disk that may be drawn (if its size can be read).
    Local(PathBuf),
    /// A placeholder, for why.
    Unshown(Unshown),
    /// The markdown view's own: a `data:` picture, decoded from the text itself.
    Inline,
}

/// The picture on this disk that `url` names, by its name alone: `exists` is asked only which of
/// the two ways to read a `%` is there.
fn picture_path(url: &str, cwd: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let named = |url: &str, exists: &dyn Fn(&Path) -> bool| {
        link_path_by(url, cwd, exists).filter(|p| crate::mentions::is_image(p))
    };
    let url = url.trim();
    if !url.contains('%') {
        return named(url, &|_| true);
    }
    named(url, &exists).or_else(|| named(&crate::note_images::percent_decode(url), &|_| true))
}

/// What an answer does with an image linked as `url` (`exists` and `showable` ask the disk).
/// Nothing reaches GPUI's own loader as a web address: Trek gives it no HTTP client on any
/// platform, so it failed there with "No HttpClient available" (TREK-DESKTOP-9).
fn answer_image(
    url: &str,
    cwd: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
    showable: impl Fn(&Path) -> bool,
) -> AnswerImage {
    let url = url.trim();
    if url
        .get(..5)
        .is_some_and(|s| s.eq_ignore_ascii_case("data:"))
    {
        return AnswerImage::Inline;
    }
    if let Some(path) = link_path_by(url, cwd, exists) {
        return if showable(&path) {
            AnswerImage::Local(path)
        } else {
            AnswerImage::Unshown(Unshown::Unreadable)
        };
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("https://") || lower.starts_with("http://") {
        AnswerImage::Unshown(Unshown::Web)
    } else {
        AnswerImage::Unshown(Unshown::Missing)
    }
}

/// What a placeholder calls an image: the web site it's on, or its file's name.
fn unshown_label(link: &str, why: Unshown) -> String {
    let named = match why {
        Unshown::Web => link
            .split_once("://")
            .map(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap_or(rest)),
        Unshown::Missing | Unshown::Unreadable => link
            .trim_end_matches(['/', '\\'])
            .rsplit(['/', '\\'])
            .next(),
    };
    named.filter(|s| !s.is_empty()).unwrap_or(link).to_string()
}

/// Images in answers: a file on disk is drawn at a sensible size and, clicked, previewed here;
/// one on the web, missing or that Trek can't draw is a placeholder saying so (a web one opens
/// in the browser when clicked). A `data:` picture renders as the markdown view does.
struct LocalImages {
    place: Place,
    /// The column's width, when it may be narrower than `IMAGE_MAX` (a note's preview beside
    /// its text). The text layer measures an inline image at its own size, before it knows the
    /// line's width, so the bound has to come from the view that knows it.
    within: Option<Pixels>,
    reply: Option<Reply>,
}

/// The widest and tallest an answer's image is drawn; the preview shows it whole. A long one
/// shows its top at this height (`long_picture`).
pub(crate) const IMAGE_MAX: (f32, f32) = (480., 320.);

/// An image `pixels` big drawn in an answer: a point a pixel, down to fit `IMAGE_MAX`, and no
/// wider than `within` when the column is narrower than that.
fn image_size(pixels: (u32, u32), within: Option<f32>) -> Size<Pixels> {
    let widest = within
        .filter(|c| *c > 0.)
        .map_or(IMAGE_MAX.0, |c| c.min(IMAGE_MAX.0));
    if crate::long_picture::is_long(pixels) {
        return crate::long_picture::shown(pixels, widest, IMAGE_MAX.1);
    }
    let (w, h) = (pixels.0.max(1) as f32, pixels.1.max(1) as f32);
    let k = (widest / w).min(IMAGE_MAX.1 / h).min(1.);
    size(px(w * k), px(h * k))
}

impl MarkdownPlugin for LocalImages {
    fn name(&self) -> &str {
        "trek-image"
    }

    fn parse(
        &self,
        node: &markdown_ast::Node,
        _: &MarkdownParseContext<'_>,
    ) -> Option<MarkdownNode> {
        let markdown_ast::Node::Image(image) = node else {
            return None;
        };
        let unshown = |why| {
            let data = UnshownImage {
                link: image.url.to_string(),
                alt: image.alt.to_string(),
                why,
            };
            // The plugin's own name: the view hands a node to the renderer named as it is.
            Some(MarkdownNode::new("trek-image", data).text(image.alt.clone()))
        };
        let what = match &self.place {
            Place::Here(cwd) => match picture_path(&image.url, cwd.as_deref(), Path::exists) {
                Some(path) => AnswerImage::Local(path),
                None => answer_image(
                    &image.url,
                    cwd.as_deref(),
                    Path::exists,
                    crate::image_preview::showable,
                ),
            },
            // A file of that machine's: fetched as it's drawn, never looked for here.
            Place::There(_) if crate::there::is_path(image.url.trim()) => {
                let data = ThereImage {
                    link: image.url.trim().to_string(),
                    alt: image.alt.to_string(),
                };
                return Some(MarkdownNode::new("trek-image", data).text(image.alt.clone()));
            }
            Place::There(_) => answer_image(&image.url, None, |_| false, |_| false),
        };
        match what {
            AnswerImage::Inline => None,
            AnswerImage::Unshown(why) => unshown(why),
            AnswerImage::Local(path) => {
                crate::picture_size::expect(&path);
                let data = LocalImage {
                    path,
                    link: image.url.to_string(),
                    alt: image.alt.to_string(),
                };
                Some(MarkdownNode::new("trek-image", data).text(image.alt.clone()))
            }
        }
    }

    fn render_inline(
        &self,
        node: &MarkdownNode,
        context: &InlineRenderContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<InlineElement> {
        // scale: ok, in proportion to the answer's text
        let size = context.font_size() * 0.88;
        if let Some(data) = node.data::<UnshownImage>() {
            let el = unshown_image(&data.link, &data.alt, data.why, size, cx);
            return Some(InlineElement::new(el));
        }
        if let (Some(data), Place::There(there)) = (node.data::<ThereImage>(), &self.place) {
            let (link, alt) = (&data.link, &data.alt);
            let el = crate::there::answer_picture(
                there,
                link,
                alt,
                self.within,
                size,
                self.reply.as_ref(),
                window,
                cx,
            );
            return Some(InlineElement::new(el));
        }
        let data = node.data::<LocalImage>()?;
        let (path, link, alt) = (&data.path, &data.link, &data.alt);
        let reply = self.reply.as_ref();
        let el = local_image(path, link, alt, self.within, size, reply, window, cx);
        Some(InlineElement::new(el))
    }
}

/// The picture at `path`, linked as `link`: drawn once its size is known, its place left empty
/// until then, or a placeholder saying why it isn't. `size`: a placeholder's text. `reply`: what
/// it's one of the pictures of.
#[allow(clippy::too_many_arguments)]
pub(crate) fn local_image(
    path: &Path,
    link: &str,
    alt: &str,
    within: Option<Pixels>,
    size: Pixels,
    reply: Option<&Reply>,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let known = crate::picture_size::known(path, cx);
    let known = as_counted(path, window, cx).unwrap_or(known);
    let note = |height| {
        noted(Room {
            path: path.to_path_buf(),
            known,
            height,
            within,
            size,
        })
    };
    let why = match known {
        Known::Picture(header) => {
            return drawn_image(path, alt, header.pixels, within, reply, cx).into_any_element();
        }
        Known::NotYet => {
            let room = image_size((960, 640), within.map(f32::from));
            let tile = waiting_image(path, alt, room, cx);
            return tile.child(note(room.height)).into_any_element();
        }
        Known::NotAPicture => Unshown::Unreadable,
        Known::Missing => Unshown::Missing,
    };
    // Not there yet, or cut short: it may be a picture later.
    (div().relative())
        .child(unshown_image(link, alt, why, size, cx))
        .child(note(Placeholder::height(size)))
        .into_any_element()
}

/// What stands for an answer's picture until it's known to be one, as it was last drawn.
struct Room {
    path: PathBuf,
    known: Known,
    /// How tall it is, without its margins.
    height: Pixels,
    within: Option<Pixels>,
    /// A placeholder's text.
    size: Pixels,
}

#[derive(Default)]
struct Rooms {
    /// Those of the frame on screen, by where they are.
    drawn: HashMap<(i32, i32), (Bounds<Pixels>, Room)>,
    /// What they are in the frame being drawn: what `grown` went by, as the disk may answer
    /// before they're drawn.
    now: HashMap<PathBuf, Known>,
}

/// Each window's.
#[derive(Default)]
struct AllRooms(HashMap<WindowId, Rooms>);

impl Global for AllRooms {}

/// Goes over what stands for a picture (which must be `relative`): notes where that is, for
/// `grown`.
fn noted(room: Room) -> impl IntoElement {
    canvas(
        move |at, window, cx| {
            let id = window.window_handle().window_id();
            let rooms = cx.default_global::<AllRooms>().0.entry(id).or_default();
            // What isn't a thread's never asks for them.
            if rooms.drawn.len() > 256 {
                rooms.drawn.clear();
            }
            let corner = (at.left().as_f32() as i32, at.top().as_f32() as i32);
            rooms.drawn.insert(corner, (at, room));
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// What `grown` took the picture at `path` to be, for the frame being drawn.
fn as_counted(path: &Path, window: &Window, cx: &App) -> Option<Known> {
    let rooms = cx.try_global::<AllRooms>()?;
    let rooms = rooms.0.get(&window.window_handle().window_id())?;
    rooms.now.get(path).copied()
}

/// The frame that `grown` counted for is laid out.
pub(crate) fn laid_out(window: &Window, cx: &mut App) {
    if cx.try_global::<AllRooms>().is_some() {
        let id = window.window_handle().window_id();
        if let Some(rooms) = cx.global_mut::<AllRooms>().0.get_mut(&id) {
            rooms.now.clear();
        }
    }
}

/// How much taller what's above the top of `view` is about to be, for the pictures there (or half
/// there) whose size came since the last frame. Called once before each frame of what's in `view`:
/// what isn't drawn in it is forgotten. While its scroll bar is `dragged`, the pictures on screen
/// stay as they are: the bar's place stands for one in a thread as tall as it was.
pub(crate) fn grown(view: Bounds<Pixels>, dragged: bool, window: &Window, cx: &mut App) -> Pixels {
    let id = window.window_handle().window_id();
    let Some(rooms) = (cx.try_global::<AllRooms>().is_some())
        .then(|| cx.global_mut::<AllRooms>().0.get_mut(&id))
        .flatten()
    else {
        return px(0.);
    };
    let (mut by, now) = (px(0.), &mut rooms.now);
    rooms.drawn.retain(|_, (at, room)| {
        if at.center().x < view.left() || at.center().x > view.right() {
            return true;
        }
        let known = match dragged {
            true => room.known,
            false => crate::picture_size::so_far(&room.path),
        };
        now.insert(room.path.clone(), known);
        if at.top() < view.top() && known != room.known {
            by += match known {
                Known::Picture(header) => {
                    image_size(header.pixels, room.within.map(f32::from)).height
                }
                Known::NotYet => room.height,
                Known::NotAPicture | Known::Missing => Placeholder::height(room.size),
            } - room.height;
        }
        false
    });
    by
}

/// Where a picture will be, `room` big, while the disk hasn't said what it is: nothing to read,
/// as it's mostly gone within a second.
pub(crate) fn waiting_image(
    path: &Path,
    alt: &str,
    room: Size<Pixels>,
    cx: &App,
) -> impl ParentElement + IntoElement + use<> {
    let theme = cx.theme();
    h_flex()
        .id(SharedString::from(format!(
            "md-image-waiting-{}",
            path.display()
        )))
        .test_support()
        .aria_label(match alt.trim() {
            "" => "Image, loading".to_string(),
            alt => format!("{alt}, loading"),
        })
        .relative()
        .w(room.width)
        .h(room.height)
        .my(px(4.))
        .justify_center()
        .rounded(px(fluent::control(radius::BUTTON)))
        .border_1()
        .border_color(theme.border)
        .bg(theme.foreground.opacity(0.03))
        .child(
            Icon::new(crate::assets::Lucide::Image)
                .size(px(20.))
                .text_color(theme.muted_foreground.opacity(0.6)),
        )
}

/// An answer's image, `pixels` big, from the file at `path`: clicked, it opens in the preview,
/// which steps through the reply's others.
fn drawn_image(
    path: &Path,
    alt: &str,
    pixels: (u32, u32),
    within: Option<Pixels>,
    reply: Option<&Reply>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let path = path.to_path_buf();
    let reply = reply.cloned();
    let shown = image_size(pixels, within.map(f32::from));
    let long = crate::long_picture::is_long(pixels);
    let picture = crate::pictures::picture(&path, crate::pictures::Fit::Answer);
    div()
        .id(SharedString::from(format!("md-image-{}", path.display())))
        .test_support()
        .relative()
        .w(shown.width)
        .h(shown.height)
        .my(px(4.))
        .rounded(px(fluent::control(radius::BUTTON)))
        .overflow_hidden()
        .border_1()
        .border_color(theme.border)
        .cursor_pointer()
        .hover(|s| s.border_color(theme.foreground.opacity(0.35)))
        .aria_label(crate::long_picture::label(alt, long))
        .child(if long {
            // The copy is its top, as tall as it's wide.
            crate::long_picture::top(picture, 1., shown, theme.background, cx).into_any_element()
        } else {
            (picture.size_full().rounded(crate::long_picture::CORNER)).into_any_element()
        })
        .child(crate::image_preview::thumb(path.clone()))
        .on_click(move |_, window, cx| open_picture(path.clone(), reply.as_ref(), window, cx))
}

/// A placeholder where an answer's image would be, saying why it isn't: its alt text and the
/// site or file it names, the link in full as its tip.
fn unshown_image(
    link: &str,
    alt: &str,
    why: Unshown,
    size: Pixels,
    cx: &App,
) -> impl IntoElement + use<> {
    let headline = match why {
        Unshown::Web => "Web image not loaded",
        Unshown::Missing => "Image not found",
        Unshown::Unreadable => "Can't show this image here",
    };
    let label = unshown_label(link, why);
    let name = match alt.trim() {
        "" => label,
        alt => format!("{alt} · {label}"),
    };
    let link = link.to_string();
    Placeholder {
        id: format!("md-image-unshown-{link}").into(),
        icon: crate::assets::Lucide::ImageOff,
        text: format!("{headline} · {name}"),
        tip: link.clone(),
        size,
        click: (why == Unshown::Web).then(|| {
            std::rc::Rc::new(move |_: &mut Window, cx: &mut App| cx.open_url(&link))
                as std::rc::Rc<dyn Fn(&mut Window, &mut App)>
        }),
    }
    .element(cx)
}

use gpui_kit::prelude::FluentBuilder as _;

#[cfg(test)]
mod tests {
    use super::{
        COLUMN, Click, IMAGE_MAX, Ink, LINE_HEIGHT, Metrics, PathRef, Tone, click, column,
        image_size, in_folder, is_url, link_path, link_path_by, locate, looks_like_path,
        looks_like_path_on, path_part,
    };
    use gpui_kit::{Hsla, px, rgb};
    use std::path::{Path, PathBuf};

    /// TREK-DESKTOP-9: an answer's image that isn't a drawable file went to GPUI's own loader as
    /// a web address, and Trek gives GPUI no HTTP client ("No HttpClient available", logged as
    /// an error from a Windows path). Every such image is now a placeholder of Trek's own.
    #[test]
    fn answer_images_never_reach_gpuis_loader() {
        use super::{AnswerImage, Unshown, answer_image, unshown_label};
        let cwd = Path::new("/work/proj");
        let on_disk = |p: &Path| {
            p == Path::new("/work/proj/out/shot.png") || p == Path::new("/work/proj/notes.txt")
        };
        let any = |_: &Path| true;
        let image = |p: &Path| p.extension().is_some_and(|e| e == "png");
        let classify = |url: &str| answer_image(url, Some(cwd), on_disk, image);
        assert_eq!(
            classify("out/shot.png"),
            AnswerImage::Local(PathBuf::from("/work/proj/out/shot.png"))
        );
        assert_eq!(
            classify("notes.txt"),
            AnswerImage::Unshown(Unshown::Unreadable)
        );
        // TREK-DESKTOP-A (macOS): a pull request's screenshot an answer showed.
        let shot = "https://raw.githubusercontent.com/dokyit/Trek/main/docs/assets/shot.png";
        assert_eq!(classify(shot), AnswerImage::Unshown(Unshown::Web));
        assert_eq!(
            unshown_label(shot, Unshown::Web),
            "raw.githubusercontent.com"
        );
        for web in ["https://example.com/a.png", "HTTP://example.com/a.png?x=1"] {
            assert_eq!(classify(web), AnswerImage::Unshown(Unshown::Web), "{web}");
        }
        // A file that isn't there, as the Sentry event's Windows path was, and other schemes.
        for missing in [
            r"C:\Users\me\Pictures\shot.png",
            "out/gone.png",
            "/elsewhere/shot.png",
            "ftp://example.com/a.png",
            r"\\server\share\a.png",
        ] {
            assert_eq!(
                classify(missing),
                AnswerImage::Unshown(Unshown::Missing),
                "{missing}"
            );
        }
        assert_eq!(
            answer_image("data:image/png;base64,AAAA", Some(cwd), any, any),
            AnswerImage::Inline
        );
        assert_eq!(
            unshown_label("https://example.com/img/a.png?s=2", Unshown::Web),
            "example.com"
        );
        assert_eq!(
            unshown_label(r"C:\Users\me\shot.png", Unshown::Missing),
            "shot.png"
        );
        assert_eq!(unshown_label("out/gone.png", Unshown::Missing), "gone.png");
    }

    #[test]
    fn spacing_and_sizes_scale_with_the_text() {
        let base = Metrics::at(px(14.5));
        let big = Metrics::at(px(18.));
        let k = 18. / 14.5;
        let close = |a: gpui_kit::Pixels, b: gpui_kit::Pixels| (a - b).abs() < px(0.01);
        for (a, b) in [
            (column(base.size), column(big.size)),
            (base.paragraph_gap, big.paragraph_gap),
            (base.list_gap, big.list_gap),
            (base.list_indent, big.list_indent),
            (base.heading_above, big.heading_above),
            (base.heading_below, big.heading_below),
            (base.code, big.code),
            (base.cell_y, big.cell_y),
        ] {
            assert!(close(a * k, b), "{a:?} × {k} vs {b:?}");
        }
        for level in 1..=6 {
            assert!(close(base.heading(level) * k, big.heading(level)));
        }
        // Headings: modest, from the largest down to body size, with more room above than below.
        assert!(
            base.heading(1) > base.heading(2)
                && base.heading(2) > base.heading(3)
                && base.heading(3) >= base.heading(4)
        );
        assert!(
            base.heading(1) <= base.size * 1.35,
            "a section label, not a poster"
        );
        assert_eq!(base.heading(6), base.size);
        assert!(base.heading_above > base.heading_below * 2.);
        // Lists breathe a little, less than paragraphs; code sits a size below the prose.
        assert!(base.list_gap > px(0.) && base.list_gap < base.paragraph_gap);
        assert!(
            base.code < base.size && (base.code - px(12.5)).abs() < px(0.1),
            "{:?}",
            base.code
        );
        assert!((1.6..=1.7).contains(&LINE_HEIGHT));
    }

    #[test]
    fn the_column_is_wide_and_follows_the_text_size() {
        assert_eq!(column(px(14.5)), px(14.5 * COLUMN));
        // Wide on a big window at the default size, the old 760 pt cap left well behind.
        assert!(
            column(px(14.5)) >= px(860.) && column(px(14.5)) <= px(900.),
            "{:?}",
            column(px(14.5))
        );
        // Every size the setting offers widens it in step.
        let sizes = [13.5, 14.5, 16., 17.5].map(px);
        assert!(sizes.windows(2).all(|w| column(w[0]) < column(w[1])));
        assert!(column(px(13.5)) > px(760.));
    }

    // WCAG 2 contrast, with translucent colours composited over the surface they sit on.

    fn srgb(c: Hsla) -> [f32; 4] {
        let r = gpui_kit::Rgba::from(c);
        [r.r, r.g, r.b, r.a]
    }

    fn over(top: Hsla, under: [f32; 3]) -> [f32; 3] {
        let [r, g, b, a] = srgb(top);
        [
            r * a + under[0] * (1. - a),
            g * a + under[1] * (1. - a),
            b * a + under[2] * (1. - a),
        ]
    }

    fn luminance(c: [f32; 3]) -> f32 {
        let lin = |v: f32| {
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
    }

    fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    struct Colors {
        dark: bool,
        background: Hsla,
        foreground: Hsla,
        muted: Hsla,
    }

    fn theme(name: &str) -> Colors {
        let themes: serde_json::Value =
            serde_json::from_str(include_str!("../../trek-assets/assets/themes/trek.json"))
                .unwrap();
        let t = themes["themes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .expect(name);
        let color = |k: &str| -> Hsla {
            rgb(
                u32::from_str_radix(t["colors"][k].as_str().unwrap().trim_start_matches('#'), 16)
                    .unwrap(),
            )
            .into()
        };
        Colors {
            dark: t["mode"] == "dark",
            background: color("background"),
            foreground: color("foreground"),
            muted: color("muted.foreground"),
        }
    }

    #[test]
    fn file_chips_read_in_their_colours_in_both_themes() {
        const AA: f32 = 4.5;
        for name in ["Trek Night", "Trek Paper"] {
            let t = theme(name);
            let bg = over(t.background, [0.; 3]);
            for path in [
                "a.rs", "a.ts", "a.js", "a.py", "a.go", "a.swift", "a.kt", "a.java", "a.rb",
                "a.md", "a.json", "a.toml", "a.yml", "a.html", "a.css", "a.sh", "a.sql", "a.png",
            ] {
                let Some(fill) = crate::file_icon::type_colour(path) else {
                    continue;
                };
                let tint = crate::file_icon::tint_in(rgb(fill).into(), t.dark);
                let chip = over(tint.fill, bg);
                let ratio = contrast(over(tint.ink, chip), chip);
                assert!(ratio >= AA, "{path} in {name}: {ratio:.2}");
            }
        }
    }

    #[test]
    fn answers_are_readable_in_both_themes() {
        // Body-size text (14.5 pt, not "large") needs 4.5:1.
        const AA: f32 = 4.5;
        for (name, link) in [
            ("Trek Night", crate::palette::LINK.0),
            ("Trek Paper", crate::palette::LINK.1),
        ] {
            let t = theme(name);
            let bg = over(t.background, [0.; 3]);
            let on = |c: Hsla, surface: [f32; 3]| contrast(over(c, surface), surface);
            let ink = Ink::new(t.foreground, t.muted, t.dark, Tone::Prose);
            let quiet = Ink::new(t.foreground, t.muted, t.dark, Tone::Muted);
            // What the inline code and path chips sit on, as `style` and `PathChips` draw them.
            let code_bg = over(t.foreground.opacity(0.075), bg);
            let chip_bg = over(t.foreground.opacity(0.045), bg);
            for (what, ratio) in [
                ("body", on(ink.body, bg)),
                ("bold", on(ink.strong, bg)),
                ("muted", on(t.muted, bg)),
                ("list marker", on(ink.marker, bg)),
                ("reasoning", on(quiet.body, bg)),
                ("reasoning bold", on(quiet.strong, bg)),
                ("inline code", on(t.foreground.opacity(0.92), code_bg)),
                ("path chip", on(t.foreground.opacity(0.9), chip_bg)),
                ("link", on(rgb(link).into(), bg)),
            ] {
                assert!(ratio >= AA, "{name}: {what} {ratio:.2}:1");
            }
            // Soft body, bright bold: emphasis stands out by colour as well as weight.
            let (body, strong) = (
                luminance(over(ink.body, bg)),
                luminance(over(ink.strong, bg)),
            );
            if t.dark {
                assert!(strong > body * 1.25, "{name}: bold {strong} vs body {body}");
            } else {
                assert!(strong < body * 0.6, "{name}: bold {strong} vs body {body}");
            }
            // Body keeps 80–88% of the foreground; reasoning is quieter than the answer.
            assert!((0.8..=0.88).contains(&ink.body.a), "{name}: {}", ink.body.a);
            assert!(on(quiet.body, bg) < on(ink.body, bg));
            assert!(
                on(quiet.strong, bg) > on(quiet.body, bg),
                "{name}: reasoning's bold still stands out"
            );
        }
    }

    #[test]
    #[cfg_attr(
        windows,
        ignore = "the cases are Unix absolute paths (/Users/me, /tmp); windows_paths_resolve_and_belong_to_the_threads_folder is the Windows twin"
    )]
    fn only_the_threads_own_folders_are_the_projects() {
        let cwd = Some(Path::new("/Users/me/code/app"));
        for inside in [
            "src/",
            "./src/",
            "src/ui/",
            "/Users/me/code/app/src/",
            "src/main.rs:12",
        ] {
            assert!(in_folder(inside, cwd), "{inside}");
        }
        for outside in [
            "~/",
            "~/Downloads/",
            "/tmp/",
            "/usr/local/",
            "../other-repo/",
            "src/../../x/",
            "/Users/me/code/application/",
        ] {
            assert!(!in_folder(outside, cwd), "{outside}");
        }
        // Without a folder only relative paths can be its.
        assert!(in_folder("src/", None) && !in_folder("/Users/me/code/app/src/", None));
    }

    #[test]
    fn spots_paths() {
        for p in [
            "src/main.rs",
            "crates/trek-agents/src/codex.rs",
            "settings.local.json",
            "~/.codex/config.toml",
            "/Users/x/Trek/",
            "research_notes/",
            ".gitignore",
            "README.md",
        ] {
            assert!(looks_like_path(p), "{p}");
        }
        for p in [
            "turn/start",
            "cargo build",
            "foo()",
            "x = 1",
            "https://a.com/b.js",
            "v1.2",
            "--flag",
            "a..b",
        ] {
            assert!(!looks_like_path(p), "{p}");
        }
    }

    /// Paths as agents write them on a PC are chips too: a drive, a share, `~\`, `.\`, and on
    /// Windows a relative `src\main.rs`. Elsewhere a `\` that isn't a Windows path's is text (a
    /// regex, an escape), so it never makes a chip. A value, so the Mac's CI checks Windows' too.
    #[test]
    fn spots_windows_paths() {
        for p in [
            r"C:\Users\me\app\src\main.rs",
            "C:/Users/me/app/src/main.rs",
            r"C:\Program Files\Trek\trek.exe",
            r"\\server\share\report.pdf",
            r"~\Documents\notes.md",
            r".\src\main.rs",
            r"C:\Users\me\app\",
            r"C:\Users\me\app\src\main.rs:42",
        ] {
            assert!(looks_like_path_on(p, true), "{p} on Windows");
            assert!(
                looks_like_path_on(p, false),
                "{p} elsewhere: still Windows' own"
            );
        }
        assert!(
            looks_like_path_on(r"src\main.rs", true),
            "relative, on Windows"
        );
        for text in [r"src\main.rs", r"\d+\.txt", r"a\nb.c"] {
            assert!(!looks_like_path_on(text, false), "{text} on a Mac is text");
        }
        for not in ["C: drive", r"\d+", "C:"] {
            assert!(!looks_like_path_on(not, true), "{not}");
        }
        // A drive's colon isn't a line number.
        assert_eq!(path_part(r"C:\app\src\main.rs:42"), r"C:\app\src\main.rs");
        assert_eq!(path_part("C:/app/lib.rs:7:3"), "C:/app/lib.rs");
        assert_eq!(path_part(r"C:\app\"), r"C:\app\");
    }

    /// On Windows a drive path resolves, its folders are the project's when they're the thread's,
    /// and a `file:///C:/…` link is the file it names.
    #[cfg(windows)]
    #[test]
    fn windows_paths_resolve_and_belong_to_the_threads_folder() {
        let dir = std::env::temp_dir().join(format!("trek-md-win-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let file = dir.join("src").join("main.rs");
        std::fs::write(&file, b"fn main() {}").unwrap();
        let shown = file.display().to_string();
        assert_eq!(locate(&shown, None).as_deref(), Some(file.as_path()));
        assert_eq!(
            locate(&format!("{shown}:12"), None).as_deref(),
            Some(file.as_path()),
            "the line number goes"
        );
        assert_eq!(
            locate(r"src\main.rs", Some(&dir)).as_deref(),
            Some(file.as_path())
        );
        // Written as Windows writes it, whatever the answer's separators: the tooltip shows it.
        assert_eq!(
            locate("src/main.rs", Some(&dir)).map(|p| p.display().to_string()),
            Some(shown.clone())
        );
        let url = format!("file:///{}", shown.replace('\\', "/"));
        assert_eq!(link_path(&url, None).as_deref(), Some(file.as_path()));

        let cwd = Some(Path::new(r"C:\Users\me\code\app"));
        for inside in [
            r"src\",
            r".\src\",
            r"C:\Users\me\code\app\src\",
            r"src\main.rs:12",
        ] {
            assert!(in_folder(inside, cwd), "{inside}");
        }
        for outside in [
            r"~\",
            r"C:\Temp\",
            r"..\other-repo\",
            r"src\..\..\x\",
            r"C:\Users\me\code\application\",
        ] {
            assert!(!in_folder(outside, cwd), "{outside}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn line_numbers_are_not_part_of_the_path() {
        assert_eq!(
            path_part("/Users/me/app/src/main.rs:42"),
            "/Users/me/app/src/main.rs"
        );
        assert_eq!(path_part("src/lib.rs:7:3"), "src/lib.rs");
        assert_eq!(path_part(" README.md "), "README.md");
        assert_eq!(
            crate::file_icon::icon_name(path_part("src/main.rs:42")),
            crate::file_icon::icon_name("main.rs")
        );
    }

    // 0.4.73: an answer's image at an iCloud Drive path (spaces, `com~apple~CloudDocs`,
    // `(shipped)`) rendered as text with `~apple~` struck through.
    const ICLOUD: &str =
        "/Users/me/Library/Mobile Documents/com~apple~CloudDocs/Drawings/A wood (shipped).png";

    /// The URLs of the images and links in `source` as answers read it, and whether any of it is
    /// struck through.
    fn read(source: &str) -> (Vec<String>, bool) {
        use markdown::mdast::Node;
        fn walk(node: &Node, urls: &mut Vec<String>) -> bool {
            match node {
                Node::Image(i) => urls.push(i.url.clone()),
                Node::Link(l) => urls.push(l.url.clone()),
                _ => {}
            }
            let mut struck = matches!(node, Node::Delete(_));
            for child in node.children().into_iter().flatten() {
                struck |= walk(child, urls);
            }
            struck
        }
        let tree = gpui_kit::base::text::markdown_to_mdast(source, &markdown::ParseOptions::gfm())
            .unwrap();
        let mut urls = vec![];
        let struck = walk(&tree, &mut urls);
        (urls, struck)
    }

    /// The tree of `source` from the parser itself, not through gpui-base's `to_mdast`, which
    /// catches a panic: one here fails the test.
    fn mdast(source: &str) -> markdown::mdast::Node {
        let mut options = markdown::ParseOptions::gfm();
        options.constructs.math_text = true;
        options.constructs.math_flow = true;
        markdown::to_mdast(source, &options).unwrap()
    }

    fn kinds(node: &markdown::mdast::Node) -> String {
        let kind = match node {
            markdown::mdast::Node::Root(_) => "root",
            markdown::mdast::Node::Heading(_) => "heading",
            markdown::mdast::Node::Paragraph(_) => "paragraph",
            markdown::mdast::Node::List(_) => "list",
            markdown::mdast::Node::ListItem(_) => "item",
            markdown::mdast::Node::Code(_) => "code",
            markdown::mdast::Node::Table(_) => "table",
            markdown::mdast::Node::Definition(_) => "definition",
            _ => return String::new(),
        };
        let inside: Vec<_> = node
            .children()
            .into_iter()
            .flatten()
            .map(kinds)
            .filter(|k| !k.is_empty())
            .collect();
        if inside.is_empty() {
            kind.into()
        } else {
            format!("{kind}({})", inside.join(" "))
        }
    }

    /// Each of these panicked in markdown 1.0.0: a line of a link's title that ends in a space, and
    /// a mail address on one of a picture's.
    #[test]
    fn a_title_on_two_lines_is_read() {
        use markdown::mdast::Node;
        for (source, want) in [
            ("[](s \"a \n\")", "a\n"),
            ("[x](s \"a \nb\t\nc\") d", "a\nb\nc"),
            // Two spaces make no line break in a title.
            ("> [x](s 'a  \n> b')", "a\nb"),
            ("![x](s \"a \nb\")", "a\nb"),
            ("![x](s \"to a@b.com now\nb\")", "to a@b.com now\nb"),
            ("[x](s \"a\nb\")", "a\nb"),
            ("[x]\n\n[x]: s \"a \nb\"", "a\nb"),
        ] {
            fn title(node: &Node) -> Option<String> {
                match node {
                    Node::Link(l) => l.title.clone(),
                    Node::Image(i) => i.title.clone(),
                    Node::Definition(d) => d.title.clone(),
                    _ => node.children()?.iter().find_map(title),
                }
            }
            assert_eq!(title(&mdast(source)).as_deref(), Some(want), "{source:?}");
        }
    }

    /// Each of these panicked in markdown 1.0.0, which ended Trek on Windows (2026-12-22).
    #[test]
    fn text_that_panicked_the_parser_is_read() {
        for (source, want) in [
            // An underline after a heading or a definition joins the text after it, which is a
            // heading itself: `grep`'s "--" between matches does this.
            ("a\n-\n--\nb\n-", "root(heading heading)"),
            ("[a]: b\n---\n'\n===\n", "root(definition heading)"),
            // An item after one whose fence is still open, as an answer streams in.
            (
                "1. ```\n* a",
                "root(list(item(code)) list(item(paragraph)))",
            ),
            ("- ```\n- a", "root(list(item(code) item(paragraph)))"),
            // An item after a table, cut off at a tag's start.
            ("|a|\n|-|\n* <", "root(table list(item(paragraph)))"),
        ] {
            assert_eq!(kinds(&mdast(source)), want, "{source:?}");
        }
    }

    #[test]
    fn a_heading_that_took_in_an_underline_starts_at_it() {
        let markdown::mdast::Node::Root(root) = mdast("a\n-\n--\nb\n-") else {
            unreachable!()
        };
        let position = root.children[1].position().unwrap();
        assert_eq!((position.start.offset, position.end.offset), (4, 10));
        assert_eq!(root.children[1].to_string(), "--\nb");
    }

    #[test]
    fn text_the_parser_panics_on_is_shown_as_it_is() {
        use markdown::mdast::Node;
        let text = "# one\n*two* é";
        let tree =
            gpui_kit::base::text::markdown_or_plain::<()>(text, || panic!("a parser bug")).unwrap();
        assert_eq!(kinds(&tree), "root(paragraph)");
        let words = &tree.children().unwrap()[0].children().unwrap()[0];
        assert!(matches!(words, Node::Text(t) if t.value == text));
        let end = &words.position().unwrap().end;
        assert_eq!((end.line, end.column, end.offset), (2, 8, text.len()));
    }

    #[test]
    fn an_icloud_image_path_with_spaces_is_an_image() {
        let (urls, struck) = read(&format!("Here:\n\n![Wooden toys]({ICLOUD})\n"));
        assert_eq!(urls, [ICLOUD]);
        assert!(!struck, "`~apple~` struck through");
        // And the image resolves to the file, as `LocalImages` looks it up.
        let dir = std::env::temp_dir().join(format!("trek-icloud-{}", std::process::id()));
        let folder = dir.join("Mobile Documents/com~apple~CloudDocs/Drawings");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("A wood (shipped).png");
        std::fs::write(&file, b"png").unwrap();
        let (urls, _) = read(&format!("![Wooden toys]({})", file.display()));
        assert_eq!(link_path(&urls[0], None), Some(file.clone()));
        let encoded = file.to_string_lossy().replace(' ', "%20");
        let (urls, _) = read(&format!("![Wooden toys]({encoded})"));
        assert_eq!(link_path(&urls[0], None), Some(file.clone()));
        let (urls, _) = read(&format!("![Wooden toys](<{}>)", file.display()));
        assert_eq!(link_path(&urls[0], None), Some(file));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn links_to_spaced_paths_titles_and_urls_read_as_written() {
        let source = format!(
            "[the toys]({ICLOUD} \"Toys\") and ![a](</a/b c.png>) and ![b](/a/b%20c.png) and \
             [site](https://example.com/x) and ![c](/a/b.png) and [home](~/My Notes/a b.md) and \
             [![x](/in a/link.png)](/out er.md)"
        );
        let (urls, struck) = read(&source);
        assert!(!struck);
        assert_eq!(
            urls,
            [
                ICLOUD,
                "/a/b c.png",
                "/a/b%20c.png",
                "https://example.com/x",
                "/a/b.png",
                "~/My Notes/a b.md",
                "/out er.md",
                "/in a/link.png",
            ]
        );
        // URLs with spaces stay CommonMark's: no link to `a b` (GFM still autolinks the URL).
        assert_eq!(
            read("[x](https://example.com/a b)").0,
            ["https://example.com/a"]
        );
        // A path that holds the first fill byte, and one that isn't ASCII.
        assert_eq!(read("![x](/a^b/c d.png)").0, ["/a^b/c d.png"]);
        assert_eq!(
            read("![x](/Café Photos/ü 1.png)").0,
            ["/Café Photos/ü 1.png"]
        );
    }

    #[test]
    fn strikethrough_still_strikes_and_code_keeps_its_spaces() {
        assert!(read("~~gone~~ and kept").1);
        assert!(read("~gone~ too").1);
        let source = format!("`![x]({ICLOUD})` then ![y]({ICLOUD})\n\n```\n![z](/a b.png)\n```\n");
        let tree = gpui_kit::base::text::markdown_to_mdast(&source, &markdown::ParseOptions::gfm())
            .unwrap();
        fn code(node: &markdown::mdast::Node, out: &mut Vec<String>) {
            use markdown::mdast::Node;
            match node {
                Node::InlineCode(c) => out.push(c.value.clone()),
                Node::Code(c) => out.push(c.value.clone()),
                _ => {}
            }
            node.children()
                .into_iter()
                .flatten()
                .for_each(|c| code(c, out));
        }
        let mut codes = vec![];
        code(&tree, &mut codes);
        assert_eq!(codes, [format!("![x]({ICLOUD})"), "![z](/a b.png)".into()]);
        assert_eq!(read(&source).0, [ICLOUD]);
    }

    /// Eight ways text posts a script, as an answer, a note or a message from a phone could carry
    /// them. Trek draws Markdown natively (no HTML engine): handlers (`onerror`, `ontoggle`,
    /// `onclick`) are never run, frames, `<svg>` and `<details>` aren't drawn as such, and of the
    /// raw HTML only `<a href>` becomes a link. What's left is the links a click follows: none of
    /// them runs anything, and another app's scheme or a program asks first.
    #[test]
    fn script_shaped_links_open_nothing() {
        let payloads = [
            r#"<img src=x onerror="alert(1)">"#,
            "[click](javascript:alert(1))",
            "[click](&#106;avascript&#58;alert(1))",
            "[click](data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==)",
            r#"<svg><a xlink:href="javascript:alert(1)"><text>click</text></a></svg>"#,
            r#"<details open ontoggle="alert(1)">x</details>"#,
            r#"<iframe src="javascript:alert(1)"></iframe>"#,
            r#"<a href="javascript:alert(1)" onclick="alert(1)">click</a>"#,
        ];
        // The links Markdown makes of them, decoded as the parser decodes them.
        fn links(node: &markdown::mdast::Node, out: &mut Vec<String>) {
            if let markdown::mdast::Node::Link(l) = node {
                out.push(l.url.clone());
            }
            for child in node.children().into_iter().flatten() {
                links(child, out);
            }
        }
        let mut found = Vec::new();
        for p in payloads {
            let tree = markdown::to_mdast(p, &markdown::ParseOptions::gfm()).unwrap();
            links(&tree, &mut found);
        }
        assert_eq!(
            found,
            [
                "javascript:alert(1)",
                "javascript:alert(1)",
                "data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg=="
            ],
            "the entity-encoded one decodes to the plain one"
        );
        // An `<a href>` in raw HTML becomes a link to its href; `xlink:href` and `src` don't.
        found.push("javascript:alert(1)".into());
        let nowhere = |_: &Path| false;
        for url in &found {
            assert!(
                matches!(click(url, None, nowhere), Click::Refuse(_)),
                "{url}"
            );
        }
        for (url, scheme) in [
            ("JavaScript:alert(1)", "javascript"),
            ("vbscript:msgbox(1)", "vbscript"),
            ("file://attacker.example/share/x", "file"),
        ] {
            assert_eq!(
                click(url, None, nowhere),
                Click::Refuse(scheme.into()),
                "{url}"
            );
        }
        for (url, scheme) in [
            ("ssh://attacker.example", "ssh"),
            ("smb://attacker.example/share", "smb"),
            ("vscode://vscode.git/clone?url=x", "vscode"),
            ("search-ms:query=x", "search-ms"),
            (
                "x-apple.systempreferences:com.apple.preference.security",
                "x-apple.systempreferences",
            ),
        ] {
            assert_eq!(
                click(url, None, nowhere),
                Click::AskUrl(scheme.into()),
                "{url}"
            );
        }
        assert_eq!(click("https://example.com/a", None, nowhere), Click::Web);
        assert_eq!(click("mailto:a@b.co", None, nowhere), Click::Web);
        assert_eq!(click("trek://thread/x", None, nowhere), Click::Trek);
        assert_eq!(click("not a link", None, nowhere), Click::Nothing);
    }

    /// A file the system runs when it's opened asks first; a document opens.
    #[test]
    fn a_link_to_a_program_asks_before_it_runs() {
        let dir = std::env::temp_dir().join(format!("trek-md-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Tool.app")).unwrap();
        let linux = [
            "Trek.AppImage",
            "trek.desktop",
            "trek_0.4.1_amd64.deb",
            "app.flatpakref",
        ];
        for name in ["run.command", "setup.sh", "report.pdf", "notes.md"]
            .into_iter()
            .chain(linux)
        {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let at = |name: &str| click(name, Some(&dir), Path::exists);
        assert_eq!(at("run.command"), Click::AskOpen(dir.join("run.command")));
        assert_eq!(at("setup.sh"), Click::AskOpen(dir.join("setup.sh")));
        assert_eq!(at("Tool.app"), Click::AskOpen(dir.join("Tool.app")));
        // Linux's: an AppImage, a desktop entry, a package whose installer opening it starts.
        for name in linux {
            assert_eq!(at(name), Click::AskOpen(dir.join(name)), "{name}");
        }
        assert_eq!(at("report.pdf"), Click::Open(dir.join("report.pdf")));
        assert_eq!(at("notes.md"), Click::Open(dir.join("notes.md")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let tool = dir.join("tool");
            std::fs::write(&tool, b"#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(at("tool"), Click::AskOpen(tool));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_chip_tells_where_it_looked() {
        use std::io::ErrorKind::{NotFound, PermissionDenied};
        let at = std::env::temp_dir().join("trek-md-tip").join("main.rs");
        let shown = trek_core::paths::tildify(&at);
        let mut chip = PathRef {
            raw: "src/main.rs".into(),
            at: Some(at.clone()),
        };
        let file = chip.inspect(|_| Ok(false));
        assert_eq!(file.tip, shown);
        assert_eq!(file.resolved, Some(at));
        for (error, label) in [(NotFound, "Not found"), (PermissionDenied, "Unavailable")] {
            let dead = chip.inspect(|_| Err(error));
            assert_eq!(dead.tip, format!("{label}: {shown}"));
            assert!(dead.resolved.is_none());
        }
        chip.at = None;
        let skipped = chip.inspect(|_| panic!("must not inspect a remote path"));
        assert_eq!(skipped.tip, chip.raw);
        assert!(skipped.resolved.is_none());
    }

    #[test]
    fn a_path_chip_requires_a_directory_after_a_trailing_separator() {
        let cwd = std::env::temp_dir();
        let native = format!("report.txt{}", std::path::MAIN_SEPARATOR);
        for raw in ["report.txt/", &native, "report.txt/:12"] {
            let chip = PathRef {
                raw: raw.into(),
                at: locate(raw, Some(&cwd)),
            };
            let file = chip.inspect(|_| Ok(false));
            assert!(file.resolved.is_none());
            assert!(file.tip.starts_with("Not found: "));
            let folder = chip.inspect(|_| Ok(true));
            assert!(folder.dir);
            assert_eq!(folder.resolved, Some(cwd.join("report.txt")));
        }
    }

    #[test]
    fn a_path_chip_follows_changes_on_disk_without_reparsing() {
        let is_dir = |p: &Path| p.metadata().map(|m| m.is_dir()).map_err(|e| e.kind());
        let path = std::env::temp_dir().join(format!("trek-md-chip-{}.txt", std::process::id()));
        let chip = PathRef {
            raw: path.display().to_string(),
            at: Some(path.clone()),
        };
        assert!(chip.inspect(is_dir).resolved.is_none());
        std::fs::File::create_new(&path).unwrap();
        let found = chip.inspect(is_dir);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(found.resolved, Some(path));
        assert!(chip.inspect(is_dir).resolved.is_none());
    }

    /// A picture, link or path chip an answer names on another computer isn't looked up as the
    /// answer is drawn: asking the disk would connect to that server (on Windows, offering it the
    /// user's sign-in). A project kept on a share still finds its own files.
    #[test]
    fn paths_on_another_computer_are_not_looked_at() {
        let asked = std::cell::RefCell::new(Vec::<PathBuf>::new());
        let exists = |p: &Path| {
            asked.borrow_mut().push(p.to_path_buf());
            true
        };
        // Another computer as each platform writes one: a share on Windows, `/net` elsewhere.
        let (far, far_url, share, here) = if cfg!(windows) {
            (
                r"\\attacker.example\share\x.png",
                "file:////attacker.example/share/x.png",
                Path::new(r"\\nas\code\app"),
                Path::new(r"C:\code\app"),
            )
        } else {
            (
                "/net/attacker.example/share/x.png",
                "file:///net/attacker.example/share/x.png",
                Path::new("/net/nas/code/app"),
                Path::new("/code/app"),
            )
        };
        assert!(link_path_by(far, Some(here), exists).is_none());
        assert!(link_path_by(far_url, None, exists).is_none());
        assert!(link_path_by(&far.replace("x.png", "x%20y.png"), None, exists).is_none());
        assert!(locate(far, Some(here)).is_none());
        assert!(locate(far, None).is_none());
        // Linux's file manager's mounts (GVFS) of another computer's share.
        if !cfg!(windows) {
            let gvfs = "/run/user/1000/gvfs/smb-share:server=attacker.example,share=s/x.png";
            assert!(link_path_by(gvfs, Some(here), exists).is_none());
            assert!(locate(gvfs, Some(here)).is_none());
        }
        assert!(asked.borrow().is_empty(), "looked at {:?}", asked.borrow());
        // The thread's own share is looked at, as any project's folder is.
        assert_eq!(
            locate("src/main.rs", Some(share)),
            Some(share.join("src/main.rs"))
        );
        assert_eq!(
            link_path_by("shot.png", Some(share), exists),
            Some(share.join("shot.png"))
        );
    }

    #[test]
    fn a_link_to_a_file_on_disk_beats_a_url() {
        let dir = std::env::temp_dir().join(format!("trek-md-links-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("shot.png");
        std::fs::write(&file, b"x").unwrap();
        let abs = file.to_string_lossy().to_string();
        assert_eq!(link_path(&abs, Some(&dir)).as_deref(), Some(file.as_path()));
        assert_eq!(
            link_path("shot.png", Some(&dir)).as_deref(),
            Some(file.as_path())
        );
        #[cfg(unix)]
        assert_eq!(
            link_path("file:///tmp", None).as_deref(),
            Some(Path::new("/tmp"))
        );
        assert!(link_path("https://example.com", Some(&dir)).is_none());
        assert!(link_path("mailto:a@b.co", Some(&dir)).is_none());
        assert!(link_path("nope.txt", Some(&dir)).is_none());
        let spaced = dir.join("My Report.md");
        std::fs::write(&spaced, b"x").unwrap();
        assert_eq!(
            link_path("My%20Report.md", Some(&dir)).as_deref(),
            Some(spaced.as_path())
        );
        let abs_spaced = spaced.to_string_lossy().replace(' ', "%20");
        assert_eq!(
            link_path(&abs_spaced, None).as_deref(),
            Some(spaced.as_path())
        );
        assert!(link_path("Not%20There.md", Some(&dir)).is_none());
        assert!(is_url("https://x.y") && is_url("mailto:a@b") && is_url("file:///x"));
        assert!(!is_url("/tmp/x") && !is_url("a b") && !is_url("x"));
    }

    #[test]
    fn answer_images_are_a_point_a_pixel_up_to_a_bound() {
        assert_eq!(image_size((64, 32), None), gpui_kit::size(px(64.), px(32.)));
        let shot = image_size((2880, 1800), None);
        assert!(
            (shot.width.as_f32() - IMAGE_MAX.0).abs() < 0.01 && shot.height.as_f32() <= IMAGE_MAX.1
        );
        // A phone's screen is whole, however tall...
        let phone = image_size((1179, 2556), None);
        assert!(
            (phone.height.as_f32() - IMAGE_MAX.1).abs() < 0.01
                && (phone.width.as_f32() - 147.6).abs() < 0.1
        );
        // ...and a page's full-length screenshot is its top, as wide as may be, not a strip.
        let page = image_size((1440, 8686), None);
        assert_eq!(page, gpui_kit::size(px(IMAGE_MAX.0), px(IMAGE_MAX.1)));
        assert_eq!(
            image_size((390, 11716), None),
            gpui_kit::size(px(390.), px(IMAGE_MAX.1))
        );
        assert_eq!(
            image_size((1440, 8686), Some(300.)),
            gpui_kit::size(px(300.), px(300.))
        );
        // A narrow column (a note's preview beside its text) bounds the width; a wide one, or
        // none known yet, changes nothing.
        let narrow = image_size((2880, 1800), Some(300.));
        assert!(
            (narrow.width.as_f32() - 300.).abs() < 0.01
                && (narrow.height.as_f32() - 187.5).abs() < 0.01
        );
        assert_eq!(
            image_size((64, 32), Some(300.)),
            gpui_kit::size(px(64.), px(32.)),
            "never scaled up"
        );
        assert_eq!(image_size((2880, 1800), Some(900.)), shot);
        assert_eq!(image_size((2880, 1800), Some(0.)), shot, "unmeasured yet");
    }
}
