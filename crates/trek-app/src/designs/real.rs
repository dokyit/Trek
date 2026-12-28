//! The real thing before a drawing of it. When a request's words name a site, an address or a
//! project, or the board has pages of it, those are looked at first: Trek opens them itself, out
//! of sight and signed in nowhere, puts their pictures on the board where the person sees them
//! come, and hands the agent what's on them (`trek_core::designs::real`). The agent has no
//! browser for it, and nothing it draws reaches back.
//!
//! What can't be seen is said before anything is drawn (`Fault::NotSeen` and its like), with what
//! to do about it: nobody gets a new version of something nobody looked at without knowing.

use super::{Area, Cam, DesignsView, bring, live};
use crate::workspace::Workspace;
use gpui_kit::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use trek_core::designs::chat::{Fault, Why};
use trek_core::designs::page::Files;
use trek_core::designs::real::{self, REAL, REAL_JS, Real};
use trek_core::designs::seek::{self, At, Named};
use trek_core::designs::work::{Ask, Sight, Start};
use trek_core::designs::{self, Frame, Kind};

/// How wide a real page is looked at.
const WIDE: f32 = 1440.;
/// How long its pictures and fonts are fetched for.
const FETCH: Duration = Duration::from_secs(12);
/// How many of a site's pages are looked at beside the first, when more of it is wanted.
const OTHERS: usize = 5;
/// How many real pages an agent is given that were on the board, when the words say nothing of
/// them.
const FEW: usize = 3;
/// How many pieces of a page's picture an agent gets: of the first page, and of each other.
const PIECES: (u32, u32) = (6, 3);

/// Why a page can't be seen.
pub(super) enum Stop {
    Behind,
    Not(String),
}

impl Stop {
    fn why(self, address: &str) -> Why {
        let at = seek::shown(address);
        match self {
            Stop::Behind => Why::said(Fault::Behind, at),
            // One line each: `why::what` says them apart.
            Stop::Not(why) => Why::said(Fault::NotSeen, format!("{at}\n{why}")),
        }
    }
}

/// What a request starts from: the frames that show it, in order, by what they're called.
#[derive(Default)]
pub(super) struct Seen {
    pub frames: Vec<(String, String)>,
    pub theirs: bool,
    pub unseen: bool,
}

/// A frame of the board that shows something as it is, as far as it matters here.
struct There {
    id: String,
    name: String,
    from: Option<String>,
    seen_for: Option<String>,
    page: bool,
    added: i64,
    example: bool,
}

impl There {
    fn of(f: &Frame) -> There {
        There {
            id: f.id.clone(),
            name: f.name.clone(),
            from: f.from.clone(),
            seen_for: f.seen_for.clone(),
            page: f.page,
            added: f.added,
            example: f.example,
        }
    }

    /// The person brought it in since the request of `then` was made.
    fn brought(&self, then: i64) -> bool {
        self.added > then && self.seen_for.is_none()
    }

    /// Whether it's the page at `address`.
    fn is_at(&self, address: &str) -> bool {
        let from = bring::where_from(address).unwrap_or_default();
        let same = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
        let is = |f: &String| same(f, &from) || same(f, &from.replace("://", "://www."));
        self.from.as_ref().is_some_and(is) || self.seen_for.as_deref() == Some(address)
    }

    /// Whether it's of the project called `name`, by its own name or its address.
    fn is_of(&self, name: &str) -> bool {
        let letters = |s: &str| -> String {
            let all = s.to_lowercase();
            all.chars().filter(|c| c.is_alphanumeric()).collect()
        };
        let host = self.from.as_deref().map(seek::shown).unwrap_or_default();
        let host = host.split('/').next().unwrap_or_default();
        let of = letters(name);
        !of.is_empty() && (letters(host).contains(&of) || letters(&self.name).contains(&of))
    }
}

/// The ids of those whose real page is being kept: it's there in a moment.
static KEEPING: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);

/// Keep what's on a page that was brought in, for the frame `id` of the board in `board`, once its
/// pictures are fetched: until then it names where they are, which nobody else needs to know.
pub(super) fn keep_later(mut real: Real, board: PathBuf, id: String) {
    let keeping = || KEEPING.lock().unwrap_or_else(|e| e.into_inner());
    keeping().push(id.clone());
    trek_core::runtime().spawn(async move {
        let came = designs::fetch::fetch(&mut real, FETCH).await;
        let kept = real
            .take(&board, &came)
            .map_err(anyhow::Error::from)
            .and_then(|()| real.keep(&board, &id));
        if let Err(why) = kept {
            tracing::warn!("designs: what’s on a page couldn’t be kept: {why:#}");
        }
        keeping().retain(|k| *k != id);
    });
}

/// When the request `id` was made, in milliseconds since the epoch: its id says so.
fn asked_at(id: &str) -> i64 {
    let at = uuid::Uuid::parse_str(id)
        .ok()
        .and_then(|id| id.get_timestamp());
    at.map_or(i64::MAX, |t| {
        let (secs, nanos) = t.to_unix();
        secs as i64 * 1000 + i64::from(nanos / 1_000_000)
    })
}

/// The page at `address`, opened out of sight, and what's on it.
async fn open(
    address: &str,
    workspace: &Entity<Workspace>,
    cx: &AsyncApp,
) -> Result<(live::Site, Real), Stop> {
    let there = |address: &str| {
        let address = address.to_string();
        trek_core::runtime().spawn(async move { designs::fetch::there(&address).await })
    };
    match there(address).await {
        Ok(Ok(())) => {}
        Ok(Err(why)) => return Err(Stop::Not(no_way(why))),
        Err(_) => return Err(Stop::Not(super::work::GONE.into())),
    }
    let window = live::window(workspace, cx).map_err(Stop::Not)?;
    let site = live::site(address, (WIDE, live::TALL), window, cx)
        .await
        .map_err(Stop::Not)?;
    // It may have been sent on, to a name that leads into this network: nothing of that is kept.
    if let Ok(Err(why @ designs::fetch::No::Inside)) = there(&site.at).await {
        return Err(Stop::Not(no_way(why)));
    }
    let mut real =
        Real::read(&site.said).ok_or_else(|| Stop::Not(trek_i18n::t!("designs-real-silent")))?;
    if real.status >= 400 {
        let why = trek_i18n::t!("designs-real-status", status = real.status as i64);
        return Err(Stop::Not(why));
    }
    // A page for signing in is what's wanted only by someone who named that page.
    if (real.only_signs() || seek::signs_in(&site.at)) && !seek::signs_in(address) {
        return Err(Stop::Behind);
    }
    real.address = bring::where_from(&site.at).unwrap_or_default();
    real.style = site.style.clone();
    Ok((site, real))
}

/// The page at `address`, on the board in `board` as a picture with what's on it, and what the page
/// is called. On the board it has its address, as the drawing beside it has the page's name.
async fn visit(
    address: &str,
    name: Option<&str>,
    board: &Path,
    workspace: &Entity<Workspace>,
    cx: &AsyncApp,
) -> Result<(Frame, Real, String), Stop> {
    let (site, real) = open(address, workspace, cx).await?;
    let name = match name {
        Some(name) => name.to_string(),
        None => seek::page_name(&real.address, &real.title),
    };
    let label = Some(seek::shown(&real.address)).filter(|a| !a.is_empty());
    let label = label.unwrap_or_else(|| name.clone());
    let (board, kept, asked) = (board.to_path_buf(), real.clone(), address.to_string());
    let frame = cx.background_spawn(async move {
        let k = site.pixels.width() as f32 / WIDE;
        let size = (WIDE, (site.pixels.height() as f32 / k).round());
        let mut ready = bring::ready(&label, Kind::Web, size, vec![], site.pixels)?;
        ready.frame.from = Some(kept.address.clone()).filter(|a| !a.is_empty());
        ready.frame.seen_for = Some(asked);
        designs::keep_pictures(&board, &ready.frame.id, &ready.base, &ready.small)?;
        kept.keep(&board, &ready.frame.id)?;
        super::pics::free(ready.base);
        anyhow::Ok(ready.frame)
    });
    let frame = frame.await.map_err(|e| Stop::Not(e.to_string()))?;
    Ok((frame, real, name))
}

fn no_way(why: designs::fetch::No) -> String {
    use designs::fetch::No;
    use trek_i18n::t;
    match why {
        No::Nowhere => t!("designs-real-nowhere"),
        No::Inside => t!("designs-real-inside"),
        No::Silent => t!("designs-real-silent"),
    }
}

/// The page of the project's own at `html`, on the board as it is: a page, with what's on it.
async fn file(
    html: &Path,
    name: &str,
    board: &Path,
    workspace: &Entity<Workspace>,
    cx: &AsyncApp,
) -> Result<(Frame, Real), Stop> {
    let made = bring::page_file(html.into(), WIDE, board.into(), workspace, cx).await;
    let (mut frame, style, _) = made.map_err(|e| Stop::Not(e.to_string()))?;
    frame.name = name.to_string();
    frame.seen_for = html.file_name().map(|n| n.to_string_lossy().into_owned());
    let real = read_file(board, &frame.id, style, workspace, cx).await?;
    Ok((frame, real))
}

/// What's on the page kept in the folder of the frame `id`, read and kept beside it.
async fn read_file(
    board: &Path,
    id: &str,
    style: Option<trek_core::designs::style::Measured>,
    workspace: &Entity<Workspace>,
    cx: &AsyncApp,
) -> Result<Real, Stop> {
    let not = |why: String| Stop::Not(why);
    let files = cx.background_spawn({
        let (board, id) = (board.to_path_buf(), id.to_string());
        async move { Files::kept(&board, &id) }
    });
    let files = files.await.map_err(|e| not(e.to_string()))?;
    let window = live::window(workspace, cx).map_err(not)?;
    let size = (WIDE, live::TALL);
    let said = live::said(std::rc::Rc::new(files.clone()), size, REAL_JS, window, cx).await;
    let mut real = said.ok().and_then(|s| Real::read(&s)).unwrap_or_default();
    real.style = style;
    // Its pictures came with it.
    let shapes = real.drawings.iter().flat_map(|d| &d.borrows);
    let came: BTreeMap<String, Vec<u8>> = (real.pictures.iter().map(|p| &p.from))
        .chain(shapes)
        .filter_map(|from| {
            let bytes = files.bytes(from.strip_prefix(real::OWN)?)?;
            Some((from.clone(), bytes.to_vec()))
        })
        .collect();
    let (board, id) = (board.to_path_buf(), id.to_string());
    let keep = cx.background_spawn(async move {
        real.take(&board, &came)?;
        real.keep(&board, &id)?;
        anyhow::Ok(real)
    });
    keep.await.map_err(|e| Stop::Not(e.to_string()))
}

/// The pictures and fonts of the real page kept for `id`, fetched if they haven't been. What
/// doesn't come is left out: its picture shows it all the same. `named`: the addresses the person
/// gave (`seek::may_open`).
async fn gather(board: &Path, id: &str, named: &[String], cx: &AsyncApp) {
    let (dir, frame) = (board.to_path_buf(), id.to_string());
    let kept = cx.background_spawn({
        let (dir, frame) = (dir.clone(), frame.clone());
        async move { Real::kept(&dir, &frame) }
    });
    let mut real = match kept.await {
        Some(real) if real.fetched => return,
        Some(real) => real,
        None => return,
    };
    if !real.address.is_empty() && !seek::may_open(&real.address, named) {
        return;
    }
    let fetched = trek_core::runtime().spawn(async move {
        let came = designs::fetch::fetch(&mut real, FETCH).await;
        (real, came)
    });
    let Ok((mut real, came)) = fetched.await else {
        return;
    };
    let kept = cx.background_spawn(async move {
        real.take(&dir, &came)?;
        real.keep(&dir, &frame)
    });
    if let Err(why) = kept.await {
        tracing::warn!("designs: a real page’s pictures couldn’t be kept: {why:#}");
    }
}

/// A frame that was brought in before Trek kept what's on a page: looked at once more where it's
/// from, for its words and pictures. Its own picture stays as it is.
async fn look_again(
    board: &Path,
    there: &There,
    named: &[String],
    workspace: &Entity<Workspace>,
    cx: &AsyncApp,
) -> bool {
    let begun = std::time::Instant::now();
    let coming = || {
        let keeping = KEEPING.lock().unwrap_or_else(|e| e.into_inner());
        keeping.contains(&there.id)
    };
    while coming() && begun.elapsed() < FETCH {
        let wait = cx.background_executor().timer(Duration::from_millis(200));
        wait.await;
    }
    let (dir, id) = (board.to_path_buf(), there.id.clone());
    let known = cx.background_spawn(async move { Real::kept(&dir, &id).is_some() });
    if known.await {
        return true;
    }
    let Some(from) = &there.from else {
        // A page of the person's own that they brought in as a file.
        return there.page
            && read_file(board, &there.id, None, workspace, cx)
                .await
                .is_ok();
    };
    if !seek::may_open(from, named) {
        return false;
    }
    let Ok((_, mut real)) = open(from, workspace, cx).await else {
        return false;
    };
    real.address.clone_from(from);
    let (dir, id) = (board.to_path_buf(), there.id.clone());
    let kept = cx.background_spawn(async move { real.keep(&dir, &id) });
    kept.await.is_ok()
}

/// See to it that there's something real under what the job `id` is asked for, where there is
/// something, and say which frames of its board show it.
pub(super) async fn see(
    this: &WeakEntity<DesignsView>,
    id: &str,
    cx: &mut AsyncApp,
) -> Result<Seen, Why> {
    let gone = |_| Why::from(super::work::GONE);
    let known = this
        .update(cx, |this, cx| {
            let job = this.jobs.iter().find(|j| j.id == id)?;
            let board = &this.kept.as_ref().filter(|k| k.dir == job.board)?.board;
            let there: Vec<There> = (board.frames.iter())
                .filter(|f| f.is_real() && f.id != job.frame && !super::work::is_waiting(&f.id))
                .map(There::of)
                .collect();
            let projects: Vec<(String, PathBuf)> = (this.workspace.read(cx).workspace_projects())
                .into_iter()
                .map(|p| (p.name.clone(), p.path.clone()))
                .collect();
            let words = match &job.ask {
                Ask::New { words, .. } => words.clone(),
                _ => return None,
            };
            let ws = this.workspace.clone();
            let (dir, frame) = (job.board.clone(), job.frame.clone());
            Some((
                words,
                job.unseen,
                job.with.clone(),
                there,
                projects,
                ws,
                dir,
                frame,
            ))
        })
        .map_err(gone)?;
    let Some((words, unseen, with, there, projects, ws, board, place)) = known else {
        return Ok(Seen::default());
    };
    if unseen {
        return Ok(Seen {
            unseen: true,
            ..Seen::default()
        });
    }
    // A file they attached names no site, whatever it's called.
    let words = designs::given::said(&words);
    let named = seek::addresses(&words);
    let theirs =
        !named.is_empty() && (named.iter()).all(|n| matches!(n, Named::Address { like: true, .. }));
    let project = match named.is_empty() || theirs {
        true => seek::project(&words, &projects),
        false => None,
    };
    let several = seek::several(&words);
    // What's looked at, and what it's called where the person said it.
    let mut addresses: Vec<String> = vec![];
    let mut own_file = None;
    if let Some(Named::Project { name, path }) = &project {
        this.update(cx, |this, cx| this.seeing(id, Some(name.clone()), cx))
            .map_err(gone)?;
        let path = path.clone();
        let at = cx.background_spawn(async move {
            let runs = designs::fetch::runs_in(&path);
            seek::of_project(&path, runs)
        });
        match at.await {
            Some(At::Address(at)) => addresses.push(at),
            Some(At::File(html)) => own_file = Some((html, name.clone())),
            None => {}
        }
    }
    let theirs = theirs && addresses.is_empty() && own_file.is_none();
    if addresses.is_empty() && own_file.is_none() {
        for n in &named {
            if let Named::Address { at, like } = n
                && *like == theirs
            {
                addresses.push(at.clone());
            }
        }
    }

    // Where Trek may go in this computer's own network: where the person says.
    let mut mine = addresses.clone();
    let then = asked_at(id);
    let mut seen = Seen {
        theirs,
        ..Seen::default()
    };
    if let Some((html, name)) = own_file {
        if let Some(t) = there.iter().find(|t| t.page && t.name == name) {
            seen.frames.push((t.id.clone(), t.name.clone()));
            return Ok(seen);
        }
        let (frame, real) =
            (file(&html, &name, &board, &ws, cx).await).map_err(|stop| stop.why(&name))?;
        seen.frames.push((frame.id.clone(), frame.name.clone()));
        this.update(cx, |this, cx| {
            this.real_came(id, frame, &place, real.style, cx)
        })
        .map_err(gone)?;
        return Ok(seen);
    }
    if addresses.is_empty() {
        // What the board has of it already.
        let existing = seek::existing(&words);
        // What another request only learned from isn't what this one is about.
        let known = || there.iter().filter(|t| !t.example);
        let mut on_board: Vec<&There> = there.iter().filter(|t| t.brought(then)).collect();
        if on_board.is_empty() {
            on_board = match &project {
                // Another site's page says nothing of it.
                Some(Named::Project { name, .. }) => known().filter(|t| t.is_of(name)).collect(),
                _ => known().filter(|t| t.from.is_some()).collect(),
            };
        }
        if on_board.is_empty() && existing && project.is_none() {
            on_board = known().filter(|t| !t.page).collect();
        }
        if on_board.is_empty() {
            let pictured = with.iter().any(|p| is_picture(p));
            if existing && !pictured {
                let of = project.map_or(String::new(), |p| match p {
                    Named::Project { name, .. } => name,
                    Named::Address { at, .. } => at,
                });
                return Err(Why::said(Fault::WhichOne, of));
            }
            return Ok(seen);
        }
        let most = if several || existing { 1 + OTHERS } else { FEW };
        for t in on_board.into_iter().take(most) {
            look_again(&board, t, &mine, &ws, cx).await;
            gather(&board, &t.id, &mine, cx).await;
            seen.frames.push((t.id.clone(), t.name.clone()));
        }
        return Ok(seen);
    }

    // The first page, then what else of the site is wanted: all at once, as each takes seconds.
    let mut leads = vec![];
    for (n, address) in addresses.iter().enumerate() {
        if let Some(t) = there.iter().find(|t| t.is_at(address)) {
            look_again(&board, t, &mine, &ws, cx).await;
            seen.frames.push((t.id.clone(), t.name.clone()));
            if t.example && !theirs {
                let (dir, of) = (board.clone(), t.id.clone());
                this.update(cx, |this, cx| {
                    this.on_board(&dir, id, cx, |b| {
                        for f in b.frames.iter_mut().filter(|f| f.id == of) {
                            f.example = false;
                        }
                    })
                })
                .map_err(gone)?;
            }
            if n == 0 {
                let (dir, id) = (board.clone(), t.id.clone());
                let kept = cx.background_spawn(async move { Real::kept(&dir, &id) });
                leads = kept.await.map(|r| r.leads).unwrap_or_default();
                let from = t.from.as_deref().unwrap_or(address);
                let its = |to: &str| seek::same_server(from, to) && seek::may_open(to, &mine);
                leads.retain(|l| its(&l.to));
            }
            continue;
        }
        this.update(cx, |this, cx| {
            this.seeing(id, Some(seek::shown(address)), cx)
        })
        .map_err(gone)?;
        let (mut frame, real, name) = match visit(address, None, &board, &ws, cx).await {
            Ok(seen) => seen,
            Err(stop) => {
                // Brought in since it was asked for, a page or a picture stands for it. The page
                // of another address that was named stands for that one.
                let since: Vec<&There> = (there.iter())
                    .filter(|t| t.brought(then) && !addresses.iter().any(|a| t.is_at(a)))
                    .collect();
                if since.is_empty() {
                    return Err(stop.why(address));
                }
                for t in since {
                    look_again(&board, t, &mine, &ws, cx).await;
                    seen.frames.push((t.id.clone(), t.name.clone()));
                }
                break;
            }
        };
        if n == 0 {
            leads.clone_from(&real.leads);
            leads.retain(|l| seek::same_server(&real.address, &l.to));
        }
        mine.push(real.address.clone());
        frame.example = theirs;
        seen.frames.push((frame.id.clone(), name));
        let style = real.style.filter(|_| !theirs);
        this.update(cx, |this, cx| this.real_came(id, frame, &place, style, cx))
            .map_err(gone)?;
    }
    if several && addresses.len() == 1 && !theirs {
        let first = seen.frames[0].0.clone();
        let others = seek::others(&leads, OTHERS);
        let visits = others.iter().map(|(name, to)| {
            let known = there.iter().find(|t| t.is_at(to));
            let (board, ws, cx) = (&board, &ws, &*cx);
            async move {
                match known {
                    Some(t) => Ok((None, t.id.clone(), t.name.clone())),
                    None => {
                        let (frame, _, name) = visit(to, Some(name), board, ws, cx).await?;
                        Ok::<_, Stop>((Some(frame.clone()), frame.id, name))
                    }
                }
            }
        });
        // A page's picture is a hundred megabytes while it's made: two at a time.
        use futures::StreamExt as _;
        let all: Vec<_> = futures::stream::iter(visits).buffered(2).collect().await;
        for came in all {
            match came {
                Ok((frame, id_there, name)) => {
                    if let Some(frame) = frame {
                        this.update(cx, |this, cx| this.real_came(id, frame, &first, None, cx))
                            .map_err(gone)?;
                    }
                    seen.frames.push((id_there, name));
                }
                // The others say enough without it.
                Err(Stop::Behind) => tracing::info!("designs: a page asks for a sign-in"),
                Err(Stop::Not(why)) => tracing::info!("designs: a page wasn’t seen: {why}"),
            }
        }
    }
    let gathers = (seen.frames.iter()).map(|(id, _)| gather(&board, id, &mine, cx));
    futures::future::join_all(gathers).await;
    Ok(seen)
}

/// Whether `path` is a picture someone attached.
fn is_picture(path: &Path) -> bool {
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase());
    end.is_some_and(|e| ["png", "jpg", "jpeg", "webp", "gif", "avif", "heic"].contains(&&*e))
}

/// What's known of the frame `id`, a picture: for an agent that draws a page from it.
pub(super) async fn of_picture(
    this: &WeakEntity<DesignsView>,
    board: &Path,
    id: &str,
    cx: &mut AsyncApp,
) -> Seen {
    let known = this.read_with(cx, |this, _| {
        let kept = this.kept.as_ref()?;
        let f = kept.board.shown(id)?;
        Some((There::of(&f), this.workspace.clone()))
    });
    let Ok(Some((there, ws))) = known else {
        return Seen::default();
    };
    look_again(board, &there, &[], &ws, cx).await;
    gather(board, id, &[], cx).await;
    Seen {
        frames: vec![(there.id, there.name)],
        ..Seen::default()
    }
}

/// Put what was `seen` in the folder `of`, where an agent draws from it, and say what's there.
/// Reads and writes pictures: never on the main thread.
pub(super) fn lay(board: &Path, of: &Path, seen: &Seen, with: &[PathBuf]) -> anyhow::Result<Start> {
    let reals: Vec<(String, Real)> = (seen.frames.iter())
        .map(|(id, name)| (name.clone(), Real::kept(board, id).unwrap_or_default()))
        .collect();
    let pages: Vec<real::Laid> = (reals.iter())
        .map(|(name, real)| real::Laid {
            name: name.clone(),
            real,
        })
        .collect();
    real::lay(board, of, &pages, seen.theirs)?;
    let mut sights = vec![];
    for (n, (id, name)) in seen.frames.iter().enumerate() {
        let stem = real::stem(n, name);
        let most = if n == 0 { PIECES.0 } else { PIECES.1 };
        for (k, png) in pieces(&designs::base(board, id), most)?.iter().enumerate() {
            designs::put(of, &format!("{REAL}/{stem}-{}.png", k + 1), png)?;
        }
        let known = &reals[n].1;
        sights.push(Sight {
            words: !known.words.is_empty() || !known.pictures.is_empty(),
            style: known.style.is_some(),
            stem,
        });
    }
    Ok(Start {
        real: sights,
        theirs: seen.theirs,
        unseen: seen.unseen,
        given: real::lay_given(of, with),
        picture: false,
    })
}

/// A page's picture in pieces from the top down, each as large as an agent still sees whole:
/// given one that's ten times as long as it's wide, it's shown a stripe.
fn pieces(path: &Path, most: u32) -> anyhow::Result<Vec<Vec<u8>>> {
    use image::imageops;
    let whole = image::open(path)?.into_rgba8();
    let (w, h) = whole.dimensions();
    let wide = w.min(1440);
    let tall = wide + wide / 4;
    let cut = (tall as f32 * w as f32 / wide as f32).round().max(1.) as u32;
    let mut out = vec![];
    let mut y = 0;
    while y < h && (out.len() as u32) < most {
        // What's left under the last whole piece, when it's only a sliver, says nothing.
        let rows = cut.min(h - y);
        if y > 0 && rows < cut / 12 {
            break;
        }
        let part = imageops::crop_imm(&whole, 0, y, w, rows).to_image();
        let to = ((rows as f32 * wide as f32 / w as f32).round() as u32).max(1);
        let part = match wide == w {
            true => part,
            false => imageops::resize(&part, wide, to, imageops::FilterType::Triangle),
        };
        let mut png = std::io::Cursor::new(vec![]);
        image::DynamicImage::ImageRgba8(part)
            .into_rgb8()
            .write_to(&mut png, image::ImageFormat::Png)?;
        out.push(png.into_inner());
        y += cut;
    }
    super::pics::free(whole.into_raw());
    Ok(out)
}

impl DesignsView {
    /// Whether something was brought in since the request `id` was made, for it to go by.
    pub(super) fn brought_since(&self, id: &str) -> bool {
        let then = asked_at(id);
        (self.frames().iter())
            .filter(|f| f.is_real() && !super::work::is_waiting(&f.id))
            .any(|f| There::of(f).brought(then))
    }

    /// The job `id` looks at the real thing called `what`; none: it's done with that.
    pub(super) fn seeing(&mut self, id: &str, what: Option<String>, cx: &mut Context<Self>) {
        let Some(job) = self.job(id) else { return };
        job.seeing = what.map(SharedString::from);
        if let Some(what) = job.seeing.clone() {
            self.say(
                trek_i18n::t!("designs-real-looking", what = what.to_string()),
                cx,
            );
        }
        self.changed(cx);
    }

    /// What stood at `x` and right of it is `by` further right now: whoever looks at that goes on
    /// looking at it, wherever a glide is.
    fn moved_along(&mut self, x: f32, by: f32) {
        let middle = |cam: &Cam, room: (f32, f32)| cam.x + room.0 / 2. / cam.z;
        if middle(&self.heading(), self.room) < x {
            return;
        }
        self.cam.x += by;
        if let Some(g) = &mut self.glide {
            (g.from.x, g.to.x) = (g.from.x + by, g.to.x + by);
        }
    }

    /// A real page is there for the job `id`: on its board, before the frame `before`. The board's
    /// style is its `style`, if it has none yet.
    fn real_came(
        &mut self,
        id: &str,
        frame: Frame,
        before: &str,
        style: Option<trek_core::designs::style::Measured>,
        cx: &mut Context<Self>,
    ) {
        let Some(job) = self.job(id) else { return };
        let (dir, place) = (job.board.clone(), job.frame.clone());
        let (real, name) = (frame.id.clone(), frame.name.clone());
        let was = self.frame(before).map(|f| f.x);
        self.on_board(&dir, id, cx, |b| b.put_before(before, frame.clone()));
        if self.kept.as_ref().is_none_or(|k| k.dir != dir) {
            return;
        }
        if let Some(style) = style {
            self.learned_from(&real, &name, style, cx);
        }
        self.read_pictures(cx);
        // It, and the place beside it where what's drawn will be: that's what's looked at now.
        if self.picked.last() == Some(&place) && self.open.is_none() && before == place {
            let both = self.frame(&real).zip(self.frame(&place));
            if let Some((a, b)) = both {
                let area = Area {
                    x: a.x,
                    y: a.y,
                    w: b.x + b.w - a.x,
                    h: b.h,
                };
                self.go(Cam::fit(area, self.room, super::WHOLE, 1.), cx);
            }
        } else if let Some((was, now)) = was.zip(self.frame(before).map(|f| f.x)) {
            self.moved_along(was, now - was);
        }
        self.changed(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::There;

    #[test]
    fn a_frame_stands_for_the_address_or_the_project_its_of() {
        let mut t = There {
            id: "a".into(),
            name: "Home".into(),
            from: Some("https://www.lamps.example/en".into()),
            seen_for: Some("https://lamps.example".into()),
            page: false,
            added: 10,
            example: false,
        };
        // Where it was asked for led elsewhere: it's the page of both.
        assert!(t.is_at("https://lamps.example") && t.is_at("https://lamps.example/en/"));
        assert!(!t.is_at("https://other.example"));
        assert!(t.is_of("Lamps") && !t.is_of("Lantern"));
        // What Trek opened itself wasn't brought in by anyone.
        assert!(!t.brought(5));
        t.seen_for = None;
        assert!(t.brought(5) && !t.brought(10));
    }
}
