//! What a thread on another machine shows of the files there: the pictures and videos of its
//! messages and answers, what `watch_video` saw, a Paper card's frames, and the paths and links
//! its text names.
//!
//! Its files are on that machine, so nothing here looks for one on this disk, where something
//! else may be at the same path: a picture or file is asked of the machine (`machines::media`),
//! drawn or opened from the copy that came, and said to be loading, or why it isn't there, until
//! then. What opens is asked about first as an answer's link of this computer's is (`md::click`).

use crate::machines::media::{self, Key, Shown, What};
use crate::machines::parts::Attached;
use crate::machines::{is_remote, local_id, split_id};
use crate::md::{self, Click};
use crate::scale::{radius, text};
use crate::ui::Tip as _;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use trek_i18n::{Said, said, t};

/// Where the files a text names are.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// On this computer: relative paths are resolved against the folder, if there's one.
    Here(Option<PathBuf>),
    There(There),
}

impl From<Option<PathBuf>> for Place {
    fn from(cwd: Option<PathBuf>) -> Self {
        Place::Here(cwd)
    }
}

/// An item of a thread on another machine: the files it names are there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct There {
    /// The thread's id here (`machine:…`).
    pub thread: String,
    pub item: String,
}

impl There {
    pub fn key(&self, what: What) -> Key {
        Key {
            thread: self.thread.clone(),
            item: self.item.clone(),
            what,
        }
    }

    /// The machine's name.
    pub fn machine(&self, cx: &App) -> String {
        cx.try_global::<crate::workspace::GlobalWorkspace>()
            .and_then(|ws| ws.0.read(cx).machines.name_of(&self.thread))
            .map_or_else(|| t!("machine-other"), str::to_string)
    }
}

/// What stands where a picture or file would be, until it's here.
pub(crate) struct Placeholder {
    pub id: SharedString,
    pub icon: crate::assets::Lucide,
    pub text: String,
    pub tip: String,
    pub size: Pixels,
    pub click: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl Placeholder {
    /// How tall one is, its text `size` big.
    pub(crate) fn height(size: Pixels) -> Pixels {
        // scale: ok, in proportion to its text
        (size * 1.6).round() + px(14.)
    }

    pub(crate) fn element(self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let hover = theme.foreground.opacity(0.35);
        h_flex()
            .id(self.id)
            .test_support()
            .aria_label(self.text.clone())
            .my(px(4.))
            .max_w(px(md::IMAGE_MAX.0))
            .px(px(12.))
            .h(Self::height(self.size))
            .gap(px(8.))
            .rounded(px(crate::fluent::control(radius::BUTTON)))
            .border_1()
            .border_dashed()
            .border_color(theme.foreground.opacity(0.2))
            .text_size(self.size)
            .text_color(theme.muted_foreground)
            .child(Icon::new(self.icon).small().flex_none())
            .child(div().min_w_0().truncate().child(self.text))
            .tip(self.tip)
            .when_some(self.click, |el, click| {
                el.cursor_pointer()
                    .hover(move |s| s.border_color(hover))
                    .on_click(move |_, window, cx| click(window, cx))
            })
    }
}

/// How something that isn't here (yet) reads, and whether a click asks for it: its icon, its
/// words. `name`: what it's called.
fn waiting(shown: &Shown, name: &str, machine: &str) -> (crate::assets::Lucide, String, bool) {
    use crate::assets::Lucide;
    let size = crate::attachments::size_label;
    match shown {
        Shown::Loading { got, total } if *total > 0 => (
            Lucide::Download,
            t!(
                "machine-file-coming",
                name = name,
                got = size(*got),
                total = size(*total),
                machine = machine
            ),
            false,
        ),
        Shown::Loading { .. } | Shown::Ready(_) => (
            Lucide::Download,
            t!("machine-file-getting", name = name, machine = machine),
            false,
        ),
        Shown::Held(bytes) => (
            Lucide::Download,
            t!(
                "machine-file-get",
                name = name,
                size = size(*bytes),
                machine = machine
            ),
            true,
        ),
        Shown::Failed(why) => (
            Lucide::RefreshCw,
            format!("{name} · {} · {}", why.shown(), t!("connections-try-again")),
            true,
        ),
        Shown::Away(why) => (Lucide::ImageOff, format!("{name} · {}", why.shown()), false),
    }
}

fn retry(key: &Key) -> Rc<dyn Fn(&mut Window, &mut App)> {
    let key = key.clone();
    Rc::new(move |_, cx| media::load(&key, cx))
}

#[allow(clippy::too_many_arguments)]
fn stand_in(
    id: SharedString,
    key: &Key,
    shown: &Shown,
    name: &str,
    tip: String,
    size: Pixels,
    machine: &str,
    cx: &App,
) -> AnyElement {
    let (icon, text, click) = waiting(shown, name, machine);
    Placeholder {
        id,
        icon,
        text,
        tip,
        size,
        click: click.then(|| retry(key)),
    }
    .element(cx)
    .into_any_element()
}

/// A picture of an answer, linked as `link`: drawn from its copy (or said to be no picture, once
/// that was read), or its placeholder.
#[allow(clippy::too_many_arguments)]
pub(crate) fn answer_picture(
    there: &There,
    link: &str,
    alt: &str,
    within: Option<Pixels>,
    size: Pixels,
    reply: Option<&md::Reply>,
    window: &Window,
    cx: &mut App,
) -> AnyElement {
    let key = there.key(What::Picture(link.to_string()));
    let shown = media::shown(&key, cx);
    if let Shown::Ready(path) = &shown {
        return md::local_image(path, link, alt, within, size, reply, window, cx);
    }
    let machine = there.machine(cx);
    let name = match alt.trim() {
        "" => media::file_name(link),
        alt => alt.to_string(),
    };
    stand_in(
        format!("md-image-there-{link}").into(),
        &key,
        &shown,
        &name,
        t!("answer-on-machine", machine = &machine, path = link),
        size,
        &machine,
        cx,
    )
    .into_any_element()
}

/// What a click on a path an answer names in code does: a picture's is fetched and opened (the
/// machine sends those it names), among the others of its `reply` that are here. Any other only says
/// where it is.
pub(crate) fn path_click(
    there: &There,
    raw: &str,
    reply: Option<md::Reply>,
) -> Option<impl Fn(&mut Window, &mut App) + use<>> {
    crate::mentions::is_image(Path::new(raw)).then(|| {
        let (there, raw) = (there.clone(), raw.to_string());
        move |window: &mut Window, cx: &mut App| {
            let key = there.key(What::Picture(raw.clone()));
            let reply = reply.clone();
            when_here(&there, key, window, cx, move |path, window, cx| {
                md::open_picture(path, reply.as_ref(), window, cx)
            });
        }
    })
}

/// Have `key` fetched, then do `then` with its copy; or say why it isn't here.
fn when_here(
    there: &There,
    key: Key,
    window: &mut Window,
    cx: &mut App,
    then: impl FnOnce(PathBuf, &mut Window, &mut App) + 'static,
) {
    let name = match &key.what {
        What::Attached(_) => t!("machine-image"),
        What::Picture(path) | What::File(path) => media::file_name(path),
    };
    let coming = media::fetched(&key, cx);
    if matches!(media::peek(&key, cx), Some(Shown::Loading { .. })) {
        let machine = there.machine(cx);
        let getting = t!("machine-file-getting", name = &name, machine = machine);
        crate::toast::push(window, getting, cx);
    }
    window
        .spawn(cx, async move |cx| {
            let come = coming.await;
            let _ = cx.update(|window, cx| match come {
                Ok(Ok(path)) => then(path, window, cx),
                Ok(Err(why)) => crate::toast::push(window, format!("{name}: {}", why.shown()), cx),
                // The thread was rewritten, or its machine unpaired, meanwhile.
                Err(_) => {}
            });
        })
        .detach();
}

/// Open a message's `number`th picture whole, fetched first if it isn't here.
pub(crate) fn open_attached(there: &There, number: &str, window: &mut Window, cx: &mut App) {
    let key = picture_key(there, number);
    when_here(there, key, window, cx, |path, window, cx| {
        crate::image_preview::open(vec![path], 0, window, cx)
    });
}

/// Whether a link's target is a path (on the machine) rather than an address.
pub(crate) fn is_path(url: &str) -> bool {
    url.starts_with("file://") || md::drive_prefix(url) || !md::is_url(url)
}

/// Open what a link in the thread's text names. A web address, a mail address or another app's
/// link goes the way it does here, asked about where it is here; a thread is the machine's, and
/// so is a file, which is fetched and then opened as one here would be.
pub(crate) fn follow_link(
    there: &There,
    url: &str,
    reply: Option<&md::Reply>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(rest) = url.strip_prefix("trek://") {
        let thread = rest
            .strip_prefix("thread/")
            .map(|id| id.trim_end_matches('/'))
            .filter(|id| !id.is_empty() && !id.contains(['/', ':', '?', '#']));
        return match (thread, split_id(&there.thread)) {
            (Some(id), Some((host, _))) if cx.has_global::<crate::workspace::GlobalWorkspace>() => {
                let ws = crate::workspace::workspace_global(cx);
                crate::root::reveal_thread(&ws, &local_id(host, id), cx)
            }
            _ => {
                let machine = there.machine(cx);
                crate::toast::push(window, t!("machine-link-elsewhere", machine = machine), cx)
            }
        };
    }
    if !is_path(url) {
        let what = md::click(url, None, |_| false);
        return md::follow(what, url, window, cx);
    }
    let (file, page) = match url.split_once("#page=") {
        Some((file, page)) if file.to_ascii_lowercase().ends_with(".pdf") => {
            (file, page.split('&').next().and_then(|p| p.parse().ok()))
        }
        _ => (url, None::<u32>),
    };
    let what = match crate::mentions::is_image(Path::new(file)) {
        true => What::Picture(file.to_string()),
        false => What::File(file.to_string()),
    };
    let (url, reply) = (url.to_string(), reply.cloned());
    when_here(
        there,
        there.key(what),
        window,
        cx,
        move |path, window, cx| {
            if let Some(page) = page.filter(|p| *p > 0)
                && cx.has_global::<crate::workspace::GlobalWorkspace>()
            {
                let at = format!("{}#page={page}", md::file_url(&path));
                let ws = crate::workspace::workspace_global(cx);
                return ws.update(cx, |_, cx| {
                    cx.emit(crate::workspace::WorkspaceEvent::OpenInBrowser(at))
                });
            }
            match Click::of_file(path) {
                Click::Preview(path) => md::open_picture(path, reply.as_ref(), window, cx),
                what => md::follow(what, &url, window, cx),
            }
        },
    );
}

/// The pictures of a message, drawn as tiles under it, each opening them all from that one.
#[derive(IntoElement)]
pub struct Pictures {
    pub there: There,
    pub ix: usize,
    pub pictures: Vec<Attached>,
}

/// The key of a message's picture that is on the machine still.
fn picture_key(there: &There, number: &str) -> Key {
    there.key(What::Attached(number.parse().unwrap_or(0)))
}

/// The files here of a message's `pictures` (sent from here, or fetched) for a composer to
/// attach, and what to say of those that aren't here.
pub(crate) fn for_composer(
    there: &There,
    pictures: &[Attached],
    cx: &App,
) -> (Vec<PathBuf>, Option<String>) {
    let here: Vec<PathBuf> = pictures
        .iter()
        .filter_map(|p| match p {
            Attached::Here(path) => Some(path.clone()),
            Attached::There(n) => match media::peek(&picture_key(there, n), cx) {
                Some(Shown::Ready(path)) => Some(path),
                _ => None,
            },
        })
        .collect();
    let come = here.len();
    let kept = media::kept(here);
    let missing = match (pictures.len() - come, come - kept.len()) {
        (0, 0) => None,
        (0, _) => Some(t!("machine-images-not-kept")),
        (count, _) => Some(t!("machine-images-not-come", count = count)),
    };
    (kept, missing)
}

impl RenderOnce for Pictures {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let machine = self.there.machine(cx);
        let tiles: Vec<(Key, Shown)> = self
            .pictures
            .iter()
            .map(|p| match p {
                Attached::Here(path) => {
                    let what = What::Picture(path.display().to_string());
                    (self.there.key(what), Shown::Ready(path.clone()))
                }
                Attached::There(n) => {
                    let key = picture_key(&self.there, n);
                    let shown = media::shown(&key, cx);
                    (key, shown)
                }
            })
            .collect();
        let all: Vec<PathBuf> = tiles
            .iter()
            .filter_map(|(_, s)| match s {
                Shown::Ready(path) => Some(path.clone()),
                _ => None,
            })
            .collect();
        let ix = self.ix;
        let mut at = 0;
        let cx: &App = cx;
        h_flex()
            .gap_2()
            .flex_wrap()
            .justify_end()
            .children(tiles.into_iter().enumerate().map(|(i, (key, shown))| {
                let id = ix * 100 + i;
                if let Shown::Ready(path) = shown {
                    at += 1;
                    return crate::image_preview::message_tile(id, &path, &all, at - 1, cx)
                        .into_any_element();
                }
                waiting_tile(id, i, &key, &shown, &machine, cx)
            }))
    }
}

/// A tile where a message's picture will be.
fn waiting_tile(
    id: usize,
    i: usize,
    key: &Key,
    shown: &Shown,
    machine: &str,
    cx: &App,
) -> AnyElement {
    use crate::assets::Lucide;
    let theme = cx.theme();
    let (icon, says, click) = match shown {
        Shown::Failed(why) => {
            let says = format!("{}\n{}", why.shown(), t!("connections-try-again"));
            (Lucide::ImageOff, says, true)
        }
        Shown::Away(why) => (Lucide::ImageOff, why.shown().into_owned(), false),
        _ => (
            Lucide::Image,
            t!("machine-image-from", machine = machine),
            false,
        ),
    };
    let hover = theme.foreground.opacity(0.35);
    let key = key.clone();
    v_flex()
        .id(("user-img", id))
        .test_support()
        .aria_label(format!(
            "{}: {}",
            t!("hub-source-image", number = i + 1),
            says.replace('\n', ". ")
        ))
        .h(px(120.))
        .w(px(160.))
        .p(px(12.))
        .gap(px(6.))
        .items_center()
        .justify_center()
        .rounded(px(crate::fluent::surface(radius::CARD)))
        .border_1()
        .border_color(theme.border)
        .bg(theme.foreground.opacity(0.035))
        .text_size(px(text::META))
        .text_center()
        .text_color(theme.muted_foreground)
        .child(Icon::new(icon).small())
        .children(says.lines().map(|line| {
            div()
                .w_full()
                .line_clamp(2)
                .child(line.to_string())
                .into_any_element()
        }))
        .when(click, |el| {
            el.cursor_pointer()
                .hover(move |s| s.border_color(hover))
                .on_click(move |_, _, cx| media::load(&key, cx))
        })
        .into_any_element()
}

/// A video on the machine (`path` there), played here once it has come: by itself when it's
/// small, a click later when it isn't.
pub(crate) fn video(
    there: &There,
    path: &str,
    title: &str,
    at: usize,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let machine = there.machine(cx);
    // Its copy opens in the default app: what isn't a video, whatever it's sent as, is its name.
    if !media::is_video(path) {
        return sent_file(("not-a-video", at), Path::new(path), &machine, cx);
    }
    let key = there.key(What::File(path.to_string()));
    let shown = media::shown(&key, cx);
    if let Shown::Ready(file) = &shown {
        return crate::video::player(file, title, path, at, window, cx);
    }
    stand_in(
        format!("video-there-{at}-{path}").into(),
        &key,
        &shown,
        title,
        t!("answer-on-machine", machine = &machine, path = path),
        px(text::BODY),
        &machine,
        cx,
    )
    .into_any_element()
}

/// The videos of a message, under it.
#[derive(IntoElement)]
pub struct Videos {
    pub there: There,
    pub ix: usize,
    pub videos: Vec<Attached>,
}

impl RenderOnce for Videos {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut shown = vec![];
        for (i, v) in self.videos.iter().enumerate() {
            let at = self.ix * 64 + i;
            shown.push(match v {
                Attached::Here(path) => {
                    let title = media::file_name(&path.to_string_lossy());
                    let source = path.to_string_lossy().to_string();
                    crate::video::player(path, &title, &source, at, window, cx)
                }
                Attached::There(path) => {
                    video(&self.there, path, &media::file_name(path), at, window, cx)
                }
            });
        }
        v_flex().w_full().gap_2().children(shown)
    }
}

/// Why a small picture (a Paper card's frame, a video's) isn't here, where there's no room to
/// say it: its tooltip does, and a click asks for it again when that can help.
#[derive(Debug, Clone)]
pub(crate) struct Missing {
    why: Said,
    key: Option<Key>,
}

impl Missing {
    fn of(key: &Key, shown: &Shown) -> Option<Self> {
        let (why, key) = match shown {
            Shown::Failed(why) => (why.clone(), Some(key.clone())),
            Shown::Held(_) => (said!("machine-file-held"), Some(key.clone())),
            Shown::Away(why) => (why.clone(), None),
            Shown::Loading { .. } | Shown::Ready(_) => return None,
        };
        Some(Self { why, key })
    }

    pub(crate) fn says(&self) -> String {
        match self.key {
            Some(_) => format!("{} · {}", self.why.shown(), t!("connections-try-again")),
            None => self.why.shown().into_owned(),
        }
    }

    pub(crate) fn try_again(&self, cx: &mut App) {
        if let Some(key) = &self.key {
            media::load(key, cx);
        }
    }
}

/// The picture at `path` on the machine: its copy here, or, when it isn't coming, why.
pub(crate) fn small_picture(
    there: &There,
    path: String,
    cx: &mut App,
) -> (Option<PathBuf>, Option<Missing>) {
    let key = there.key(What::Picture(path));
    let shown = media::shown(&key, cx);
    let missing = Missing::of(&key, &shown);
    match shown {
        Shown::Ready(path) => (Some(path), None),
        _ => (None, missing),
    }
}

/// A Paper card with its frames' pictures fetched as they come.
#[derive(IntoElement)]
pub struct Paper {
    pub there: There,
    pub ix: usize,
    pub card: crate::paper_card::Card,
}

impl RenderOnce for Paper {
    fn render(mut self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut missing = vec![];
        for frame in &mut self.card.frames {
            // Its path there is never this disk's.
            let (here, why) = match frame.shot.take() {
                Some(shot) => small_picture(&self.there, shot, cx),
                None => (None, None),
            };
            frame.shot = here.map(|path| path.display().to_string());
            missing.push(why);
        }
        crate::paper_card::card_missing(self.ix, &self.card, &missing, cx)
    }
}

/// A file sent with a message, on the machine: its name, and where it is. Nothing here opens it.
pub(crate) fn sent_file(
    id: impl Into<ElementId>,
    path: &Path,
    machine: &str,
    cx: &App,
) -> AnyElement {
    let shown = path.to_string_lossy().to_string();
    let name = crate::attachments::middle_cut(&media::file_name(&shown), 40);
    crate::file_icon::chip(id, &shown, name, px(text::LABEL), cx)
        .test_support()
        .tip(t!("answer-on-machine", machine = machine, path = &shown))
        .into_any_element()
}

/// The files a message on a machine ends with, to show as chips: one this computer sent (by its
/// path here), or one its text names in full, as either system writes a path. Never by asking
/// this disk what's there.
pub(crate) fn names_file(
    said: &str,
    path: &str,
    sent: &[crate::machines::files::SentCopy],
) -> bool {
    let full = path.starts_with(['/', '\\']) || md::drive_prefix(path);
    let name = media::file_name(path);
    sent.iter().any(|c| c.here == path)
        || full && Path::new(&name).extension().is_some() && said.contains(path)
}

/// The place of the item `item` of `thread`, in folder `cwd` when it runs here.
pub fn place(thread: &str, item: &str, cwd: Option<PathBuf>) -> Place {
    match is_remote(thread) {
        true => Place::There(There {
            thread: thread.to_string(),
            item: item.to_string(),
        }),
        false => Place::Here(cwd),
    }
}

#[cfg(test)]
mod tests {
    use super::{is_path, names_file, place};
    use crate::machines::files::SentCopy;

    #[test]
    fn a_links_target_is_told_from_an_address_without_looking() {
        for path in [
            "out/shot.png",
            "/etc/passwd",
            "file:///etc/passwd",
            r"C:\Users\me\a.txt",
            "C:/Users/me/a.txt",
            "~/notes.md",
            "a%20b.pdf#page=3",
        ] {
            assert!(is_path(path), "{path}");
        }
        for url in [
            "https://example.com/a.png",
            "mailto:a@example.com",
            "javascript:alert(1)",
            "vscode://file/etc/passwd",
        ] {
            assert!(!is_path(url), "{url}");
        }
    }

    #[test]
    fn a_messages_files_are_known_by_its_words_not_this_disk() {
        let sent = [SentCopy {
            there: "/there/a".into(),
            here: "/here/notes".into(),
        }];
        assert!(names_file("see @/here/notes", "/here/notes", &sent));
        assert!(names_file("see @/x/log.txt", "/x/log.txt", &sent));
        // As the other system writes one, whichever this is.
        let theirs = r"C:\Users\me\log.txt";
        assert!(names_file(&format!("see @{theirs}"), theirs, &sent));
        assert!(!names_file("ping @/all", "/all", &sent));
        assert!(!names_file("see @src/a.rs", "src/a.rs", &sent));
        // `~` there isn't this user's home.
        assert!(!names_file("@~/log.txt", "~/log.txt", &sent));
    }

    #[test]
    fn a_thread_on_a_machine_has_no_folder_here() {
        use super::Place;
        let folder = Some("/work".into());
        assert_eq!(
            place("t1", "i1", folder.clone()),
            Place::Here(folder.clone())
        );
        assert!(matches!(
            place("machine:h:t1", "i1", folder),
            Place::There(t) if t.item == "i1"
        ));
    }
}
