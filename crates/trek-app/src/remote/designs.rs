//! Designs on a phone (feature `designs`, `trek_remote::protocol::designs`): the boards, one
//! board, and its pictures, as they're kept on disk, with what agents are doing on them now.
//!
//! Only ids go out that a phone may ask with, and what it asks with is looked up among those there
//! are: nothing it sends becomes part of a path. No page, no address and no path goes to it, and
//! what an agent wrote goes as plain words of a certain length. Nothing here moves anything on the
//! computer's own screen.

use super::attachments::jpeg;
use crate::designs::why;
use crate::workspace::design::BoardWork;
use crate::workspace::{Scope, Unready, Workspace};
use gpui_kit::{AppContext as _, Context};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use trek_core::RunState;
use trek_core::artifact::net;
use trek_core::designs::chat::{Chat, Left, Note, What};
use trek_core::designs::work::{Ask, TAKES};
use trek_core::designs::{self, Board, Frame, Kept, walk};
use trek_core::store::Thread;
use trek_i18n::Said;
use trek_remote as tr;
use trek_remote::{DesignAsked, DesignState};

/// The most of a name, of what was asked or planned, and of a reason that's sent, in characters.
const NAME: usize = 80;
const WORDS: usize = 280;
/// The most screens of a board, and boards, that are sent.
const MOST: usize = 500;

/// A board as it's on disk.
struct Read {
    id: String,
    board: Board,
    chat: Chat,
    changed_at: i64,
}

/// The id of the board kept in `dir`: its folder's name.
fn id_of(dir: &Path) -> Option<String> {
    Some(dir.file_name()?.to_str()?.to_string())
}

fn read(kept: Kept) -> Option<Read> {
    Some(Read {
        id: id_of(&kept.dir)?,
        chat: Chat::open(&kept.dir),
        changed_at: designs::changed_at(&kept.dir),
        board: kept.board,
    })
}

/// The board a phone means by `id`: one of those there are.
fn find(dir: &Path, id: &str) -> tr::HostResult<Kept> {
    let folder = (std::fs::read_dir(dir).into_iter().flatten().flatten())
        .find(|e| e.file_name().to_str() == Some(id));
    folder
        .and_then(|e| designs::open(&e.path()).ok())
        .ok_or_else(|| {
            tr::HostError::not_found(format!(
                "That board isn't on {} any more",
                crate::words::words().this_computer
            ))
        })
}

/// The file of the picture a phone means by `id`: a screen's or a version's on this board.
fn picture_file(kept: &Kept, id: &str, max: u32) -> Option<PathBuf> {
    let screens = kept.board.frames.iter();
    let ids = screens.flat_map(|f| std::iter::once(&f.id).chain(f.takes.iter().map(|t| &t.id)));
    let id = ids.into_iter().find(|there| *there == id)?;
    if !drawn(id) {
        return None;
    }
    let small = designs::small(&kept.dir, id);
    if max <= designs::SMALL_PX && small.is_file() {
        return Some(small);
    }
    Some(designs::base(&kept.dir, id))
}

/// `words` as plain text on one line, `most` characters of it: an agent may have written them.
pub(super) fn plain(words: &str, most: usize) -> String {
    let unseen = |c: &char| {
        // Marks that turn text around, join it unseen or take no room.
        matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
            || (c.is_control() && !c.is_whitespace())
    };
    let words: String = words.chars().filter(|c| !unseen(c)).collect();
    let mut line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((at, _)) = line.char_indices().nth(most) {
        line.truncate(at);
        line.truncate(line.trim_end().len());
        line.push('…');
    }
    line
}

/// `words`, which an agent wrote, with each file and address in them as `…`: a phone is told what
/// was made, never where on this computer. A word such as `/month` or `and/or` is no place.
fn placeless(words: &str) -> String {
    const OPENS: &[char] = &[
        '"', '\'', '`', '(', '[', '{', '<', '“', '‘', '„', '«', '=', ',', ':', ';',
    ];
    /// The first folder of a path that's known by it alone.
    const ROOTS: &[&str] = &[
        "users",
        "home",
        "root",
        "tmp",
        "private",
        "var",
        "etc",
        "opt",
        "usr",
        "volumes",
        "applications",
        "library",
        "mnt",
        "media",
        "srv",
        "system",
    ];
    let slash = |c: char| matches!(c, '/' | '\\');
    let place = |at: &str| {
        let mut c = at.chars();
        let first = c.next();
        let rest = c.as_str();
        let name = |s: &str| {
            let end = s.find(|c: char| !c.is_alphanumeric()).unwrap_or(s.len());
            s[..end].to_lowercase()
        };
        match first {
            Some('~') => rest.starts_with(slash),
            Some('\\') => rest.starts_with('\\'),
            Some('/') => {
                let word = rest.split(char::is_whitespace).next().unwrap_or_default();
                word.trim_end_matches(slash).contains('/') || ROOTS.contains(&name(rest).as_str())
            }
            Some(c) if c.is_ascii_alphabetic() => {
                let drive = rest.strip_prefix(':').is_some_and(|r| r.starts_with(slash));
                let word = at.split(char::is_whitespace).next().unwrap_or_default();
                let scheme = word.find("://").is_some_and(|n| {
                    word[..n]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
                });
                drive || scheme
            }
            _ => false,
        }
    };
    let mut out = String::new();
    let mut before: Option<char> = None;
    let mut at = 0;
    while let Some(c) = words[at..].chars().next() {
        let begins = before.is_none_or(|b| b.is_whitespace() || OPENS.contains(&b));
        if !begins || !place(&words[at..]) {
            out.push(c);
            before = Some(c);
            at += c.len_utf8();
            continue;
        }
        let rest = &words[at..];
        let closes = match before {
            Some('"') => Some('"'),
            Some('\'') => Some('\''),
            Some('`') => Some('`'),
            Some('“' | '„') => Some('”'),
            Some('‘') => Some('’'),
            Some('«') => Some('»'),
            Some('<') => Some('>'),
            _ => None,
        };
        let quoted = closes.and_then(|q| rest.find(q));
        let len = quoted.unwrap_or_else(|| {
            // A folder's name may have a space in it: what goes on after one is the same path as
            // long as it goes on down.
            let mut end = 0;
            loop {
                let word = rest[end..].trim_start();
                let from = rest.len() - word.len();
                let to = from + word.find(char::is_whitespace).unwrap_or(word.len());
                if end > 0 && !rest[from..to].contains(slash) {
                    break end;
                }
                end = to;
                if end == rest.len() {
                    break end;
                }
            }
        });
        let stop = |c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}');
        let len = rest[..len].trim_end_matches(stop).len().max(1);
        out.push('…');
        before = Some('…');
        at += len;
    }
    out
}

/// `placeless` words as `plain` text.
fn told(words: &str, most: usize) -> String {
    plain(&placeless(words), most)
}

/// Whether the screen `id` has a picture: the place that's kept for a new one has none.
fn drawn(id: &str) -> bool {
    !crate::designs::is_waiting(id)
}

/// How things stand around the boards now.
struct Around<'a> {
    works: &'a [BoardWork],
    thread: &'a dyn Fn(&str) -> Option<&'a Thread>,
    goes_on: &'a dyn Fn(&Note, &Left) -> bool,
}

fn asked(ask: &Ask) -> (DesignAsked, &str, Option<&str>) {
    match ask {
        Ask::Redraw { words } if !words.trim().is_empty() => (DesignAsked::Change, words, None),
        Ask::Improve | Ask::Redraw { .. } => (DesignAsked::Improve, "", None),
        Ask::Change(words) => (DesignAsked::Change, words, None),
        Ask::Part { name, words, .. } => (DesignAsked::Part, words, Some(name)),
        Ask::Takes { .. } => (DesignAsked::Versions, "", None),
        Ask::New { words, .. } => (DesignAsked::New, words, None),
    }
}

impl Around<'_> {
    fn on(&self, note: &Note) -> Option<&BoardWork> {
        self.works.iter().find(|w| w.job == note.id)
    }

    /// What's being done to the screen `f`.
    fn works(&self, chat: &Chat, f: &Frame) -> Vec<tr::DesignWork> {
        let of = chat.notes.iter().filter(|n| n.frames.contains(&f.id));
        of.filter_map(|note| {
            let (work, left) = (self.on(note)?, note.left.as_ref()?);
            let (what, words, part) = asked(&left.ask);
            let thread = work.thread.as_deref().and_then(self.thread);
            let landed = left.here.iter().flatten().count() as u32;
            Some(tr::DesignWork {
                asked: what,
                words: plain(words, WORDS),
                part: part.map(|p| told(p, NAME)),
                plan: told(&left.plan, WORDS),
                agent: plain(&work.agent, NAME),
                since: work.since,
                needs_you: thread.is_some_and(|t| t.run_state == RunState::NeedsYou),
                thread_id: thread.map(|t| t.id.clone()),
                waits: (thread.and_then(|t| t.paused.as_ref())).map(|p| match p.offline {
                    true => tr::DesignWaits::Connection,
                    false => tr::DesignWaits::Limit,
                }),
                landed: matches!(note.what, What::Versions(_)).then_some([landed, TAKES as u32]),
            })
        })
        .collect()
    }

    /// What was asked for on the screen `f` last and isn't done, with nobody at it.
    fn left(&self, chat: &Chat, f: &Frame) -> Option<tr::DesignLeft> {
        let (note, left) = chat.left_on(&f.id)?;
        // What came is there, and the rest waits for a yes on this computer.
        let waits = left.wrong.as_ref().is_some_and(|w| w.fault.waits());
        if self.on(note).is_some() || waits {
            return None;
        }
        let (what, words, part) = asked(&left.ask);
        let thread = note.worker.as_deref().and_then(self.thread);
        let agent = thread.map(|t| t.agent.display_name()).unwrap_or_default();
        let mut wrong = left.wrong.clone();
        if let Some(wrong) = wrong.as_mut().filter(|w| w.said != placeless(&w.said)) {
            wrong.said = Said::default();
        }
        Some(tr::DesignLeft {
            asked: what,
            words: plain(words, WORDS),
            part: part.map(|p| told(p, NAME)),
            why: plain(&why::what(wrong.as_ref(), &agent), WORDS),
            goes_on: (self.goes_on)(note, left),
            thread_id: thread.map(|t| t.id.clone()),
        })
    }

    fn screen(&self, chat: &Chat, f: &Frame) -> tr::DesignScreen {
        let (works, left) = (self.works(chat, f), self.left(chat, f));
        let fresh = f.fresh || f.takes.iter().any(|t| t.fresh);
        let state = if works.iter().any(|w| w.needs_you) {
            Some(DesignState::NeedsYou)
        } else if !works.is_empty() {
            Some(DesignState::Working)
        } else if left.is_some() {
            Some(DesignState::NotDone)
        } else {
            fresh.then_some(DesignState::Ready)
        };
        let version = |t: &designs::work::Take| tr::DesignVersion {
            picture: tr::DesignPictureRef {
                picture: t.id.clone(),
                width: t.w,
                height: t.h,
            },
            name: told(&t.name, NAME),
            idea: told(&t.idea, WORDS),
            kept: f.kept.as_ref() == Some(&t.name),
            fresh: t.fresh,
        };
        tr::DesignScreen {
            screen_id: f.id.clone(),
            name: told(&f.name, NAME),
            kind: kind(&f.kind),
            x: f.x,
            y: f.y,
            width: f.w,
            height: f.h,
            picture: drawn(&f.id).then(|| f.id.clone()),
            site: (f.from.as_deref())
                .and_then(net::link_host)
                .map(|s| plain(&s, NAME)),
            versions: f.takes.iter().map(version).collect(),
            state,
            drawn_in: chat.drawn_in(&f.id),
            works,
            left,
        }
    }

    fn screens(&self, board: &Board, chat: &Chat) -> Vec<tr::DesignScreen> {
        let order = walk::reading(&board.frames);
        let frames = order.iter().filter_map(|id| board.frame(id));
        frames.take(MOST).map(|f| self.screen(chat, f)).collect()
    }

    fn row(&self, b: &Read) -> tr::DesignBoardRow {
        let screens = self.screens(&b.board, &b.chat);
        let cover = screens.iter().find_map(|s| {
            Some(tr::DesignPictureRef {
                picture: s.picture.clone()?,
                width: s.width,
                height: s.height,
            })
        });
        tr::DesignBoardRow {
            board_id: b.id.clone(),
            name: plain(&b.board.name, NAME),
            screens: b.board.frames.len() as u32,
            cover,
            changed_at: b.changed_at,
            state: screens.iter().filter_map(|s| s.state).min(),
        }
    }

    /// The board as a phone that has `rev` of it is told of it.
    fn board(&self, b: &Read, rev: Option<&str>) -> tr::DesignBoard {
        let chat = b.chat.thread.as_deref().and_then(self.thread);
        let mut board = tr::DesignBoard {
            board_id: b.id.clone(),
            rev: String::new(),
            same: false,
            name: plain(&b.board.name, NAME),
            screens: self.screens(&b.board, &b.chat),
            chat_thread_id: chat.map(|t| t.id.clone()),
        };
        let mut hash = std::hash::DefaultHasher::new();
        serde_json::to_string(&board)
            .unwrap_or_default()
            .hash(&mut hash);
        board.rev = format!("{:016x}", hash.finish());
        if rev == Some(board.rev.as_str()) {
            return tr::DesignBoard {
                board_id: board.board_id,
                rev: board.rev,
                same: true,
                ..Default::default()
            };
        }
        board
    }
}

fn kind(kind: &designs::Kind) -> String {
    use designs::Kind::*;
    match kind {
        Web => "web".into(),
        Tablet => "tablet".into(),
        Phone => "phone".into(),
        Part => "part".into(),
        Picture => "picture".into(),
        Other(name) => plain(name, NAME),
    }
}

impl Workspace {
    /// Reads the boards off the main thread, then answers with what `made` makes of them.
    fn with_boards<R: Send + 'static, T: Send + 'static>(
        &mut self,
        reply: tr::Reply<T>,
        cx: &mut Context<Self>,
        read: impl FnOnce(&Path) -> tr::HostResult<R> + Send + 'static,
        made: impl FnOnce(&mut Self, R, &mut Context<Self>) -> T + 'static,
    ) {
        let read = cx.background_spawn(async move { read(&designs::designs_dir()) });
        cx.spawn(async move |this, cx| {
            let answer = match read.await {
                Ok(read) => (this.update(cx, |ws, cx| made(ws, read, cx)))
                    .map_err(|_| tr::HostError::other("Trek is closing")),
                Err(e) => Err(e),
            };
            let _ = reply.send(answer);
        })
        .detach();
    }

    fn around_boards<R>(&self, then: impl FnOnce(&Around) -> R) -> R {
        then(&Around {
            works: self.board_work(),
            thread: &|id| self.thread(id),
            goes_on: &|note, left| self.board_goes_on(note, left).is_some(),
        })
    }

    /// `designs`.
    pub(super) fn remote_designs(
        &mut self,
        reply: tr::Reply<tr::DesignBoards>,
        cx: &mut Context<Self>,
    ) {
        let every = |dir: &Path| {
            let mut boards: Vec<_> = designs::list_in(dir).into_iter().filter_map(read).collect();
            boards.sort_by_key(|b| std::cmp::Reverse(b.changed_at));
            boards.truncate(MOST);
            Ok(boards)
        };
        self.with_boards(reply, cx, every, |ws, boards, _| tr::DesignBoards {
            boards: ws.around_boards(|at| boards.iter().map(|b| at.row(b)).collect()),
            agent: Some(ws.remote_design_agent()),
        });
    }

    /// Who'd be asked for a design now, and why they can't be.
    fn remote_design_agent(&self) -> tr::DesignAgent {
        let agent = self.prefs_in(&Scope::Design).agent;
        let unready = self.unready_agents().into_iter().find(|a| a.0 == agent);
        let not_ready = unready.map(|(_, name, why)| {
            let to_do = match why {
                Unready::SignedOut => {
                    "Sign in to it on your computer, or pick another agent there."
                }
                Unready::NotRunning => "Start it on your computer, or pick another agent there.",
                Unready::NotInstalled => "Pick another agent on your computer.",
            };
            format!("{} {to_do}", why.says(&name))
        });
        tr::DesignAgent {
            agent: agent.key(),
            name: agent.display_name(),
            not_ready,
        }
    }

    /// `design`.
    pub(super) fn remote_design(
        &mut self,
        req: tr::DesignRequest,
        reply: tr::Reply<tr::DesignBoard>,
        cx: &mut Context<Self>,
    ) {
        let one = move |dir: &Path| {
            let gone = || tr::HostError::not_found("No such board");
            Ok((read(find(dir, &req.board_id)?).ok_or_else(gone)?, req.rev))
        };
        self.with_boards(reply, cx, one, |ws, (board, rev), cx| {
            // Whether its agent can go on is in its thread, which may not be read in yet: the next
            // answer has it.
            let left = board.chat.notes.iter().filter(|n| n.left.is_some());
            for worker in left.filter_map(|n| n.worker.as_ref()) {
                if ws.thread(worker).is_some() {
                    ws.ensure_loaded(worker, cx);
                }
            }
            ws.around_boards(|at| at.board(&board, rev.as_deref()))
        });
    }

    /// `design_picture`: made off the main thread, as a message's pictures are.
    pub(super) fn remote_design_picture(
        &mut self,
        req: tr::DesignPictureRequest,
        reply: tr::Reply<tr::DesignPicture>,
        cx: &mut Context<Self>,
    ) {
        let picture = move |dir: &Path| {
            let max = req.max_px.unwrap_or(tr::MAX_ATTACHMENT_PX);
            let max = max.clamp(64, tr::MAX_ATTACHMENT_PX);
            let kept = find(dir, &req.board_id)?;
            let file = picture_file(&kept, &req.picture, max)
                .ok_or_else(|| tr::HostError::not_found("That picture isn't on this board"))?;
            let made = jpeg(&file, max, req.long)?;
            Ok(tr::DesignPicture {
                board_id: req.board_id,
                picture: req.picture,
                mime: "image/jpeg".into(),
                data: tr::base64(&made.bytes),
                width: made.width,
                height: made.height,
                cut: made.cut,
            })
        };
        self.with_boards(reply, cx, picture, |_, made, _| made);
    }

    /// The thread `id` is what a board's chat is written in: nobody is in it to be told anything.
    pub(super) fn is_board_chat(&self, t: &Thread) -> bool {
        let dir = designs::designs_dir();
        t.editor_chat && t.cwd.as_deref().and_then(Path::parent) == Some(dir.as_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trek_core::designs::chat::{Fault, Why};
    use trek_core::designs::work::Take;

    fn note(id: &str, frame: &str, what: What, ask: Ask, wrong: Option<Why>) -> Note {
        let left = Left {
            ask,
            on: vec![],
            with: vec!["/Users/someone/private.png".into()],
            set: 1,
            here: [Some("v1".into()), None, None, None, None],
            came: false,
            unseen: false,
            plan: "One\u{202e} calm\n page.".into(),
            wrong,
        };
        Note {
            id: id.into(),
            what,
            frames: vec![frame.into()],
            name: "Home".into(),
            asked: vec![],
            worker: None,
            ended: None,
            took: None,
            left: Some(left),
        }
    }

    fn told(board: &Board, chat: &Chat, works: &[BoardWork]) -> Vec<tr::DesignScreen> {
        let around = Around {
            works,
            thread: &|_| None,
            goes_on: &|_, _| false,
        };
        around.screens(board, chat)
    }

    #[test]
    fn a_screen_says_whats_being_done_and_what_isnt_done() {
        let mut board = Board::default();
        for (n, id) in ["a", "b", "c", "waits-1"].into_iter().enumerate() {
            let mut f = Frame::new(id.into(), "Home", designs::Kind::Web, (1440., 900.));
            f.x = n as f32 * 2000.;
            board.frames.push(f);
        }
        let take = Take {
            id: "v1".into(),
            name: "Calendar first".into(),
            idea: "The dates come first.".into(),
            w: 1440.,
            h: 900.,
            set: 1,
            fresh: true,
            picture: false,
            real: false,
        };
        board.frames[0].takes = vec![take];
        board.frames[0].kept = Some("Calendar first".into());
        board.frames[2].fresh = true;
        let words = |w: &str| Ask::Change(w.into());
        let new = Ask::New {
            words: "A page".into(),
            style: false,
        };
        let gone = Why::said(
            Fault::Agent,
            "ENOENT: no such file: /Users/someone/private.png",
        );
        let chat = Chat {
            thread: None,
            notes: vec![
                note(
                    "1",
                    "a",
                    What::Versions(1),
                    Ask::Takes { shown: vec![] },
                    None,
                ),
                note(
                    "2",
                    "b",
                    What::Change,
                    words(&"wide ".repeat(200)),
                    Some(gone),
                ),
                note("3", "waits-1", What::New, new, None),
            ],
        };
        let work = |job: &str| BoardWork {
            job: job.into(),
            thread: None,
            agent: "Claude Code".into(),
            since: 5,
        };
        let screens = told(&board, &chat, &[work("1"), work("3")]);
        let states: Vec<_> = screens.iter().map(|s| s.state).collect();
        use DesignState::*;
        assert_eq!(
            states,
            [Some(Working), Some(NotDone), Some(Ready), Some(Working)]
        );
        let [a, b, _, new] = screens.try_into().unwrap();
        assert_eq!(a.works[0].landed, Some([1, 5]));
        assert_eq!(a.works[0].plan, "One calm page.", "plain words on one line");
        assert!(a.versions[0].kept && a.versions[0].fresh);
        let left = b.left.unwrap();
        assert_eq!(
            left.why, "The agent stopped and didn’t say why.",
            "no file is named"
        );
        assert_eq!(left.words.chars().count(), WORDS, "cut, and says so");
        assert!(left.words.ends_with('…'));
        assert_eq!((new.picture, new.works[0].since), (None, 5));
        // Nobody is at any of it: Trek was closed.
        let screens = told(&board, &chat, &[]);
        assert_eq!(screens[0].state, Some(NotDone));
        assert_eq!(screens[3].left.as_ref().unwrap().words, "A page");
    }

    /// Whatever an agent writes, a phone isn't told where anything is on this computer.
    #[test]
    fn no_place_on_this_computer_is_told() {
        for (said, told) in [
            ("open /tmp/x failed", "open … failed"),
            (
                "no such file: '/Users/ann/My files/a.png'.",
                "no such file: '…'.",
            ),
            ("I read “/Users/ann/notes.txt” first.", "I read “…” first."),
            ("(~/Desktop/a.png)", "(…)"),
            ("in /Users/ann/Application Support/dev/x now", "in … now"),
            (r"C:\Users\ann\a.png, then", "…, then"),
            (r"\\server\share", "…"),
            ("GET https://example.com/a?token=1", "GET …"),
            ("path=/home/ann", "path=…"),
        ] {
            assert_eq!(placeless(said), told, "{said}");
        }
        for plain in [
            "$8 /month, or $80 /year",
            "The model is overloaded",
            "Error: 529 and/or busy",
            "a: b",
            "5 / 6",
            "Tickets/Visit",
            "Ready? Go: 10:30",
        ] {
            assert_eq!(placeless(plain), plain);
        }
        let mut board = Board::default();
        let name = "Notes of /Users/ann/private.txt";
        let mut f = Frame::new("a".into(), name, designs::Kind::Web, (1440., 900.));
        f.takes = vec![Take {
            id: "v1".into(),
            name: name.into(),
            idea: name.into(),
            w: 1440.,
            h: 900.,
            set: 1,
            fresh: true,
            picture: false,
            real: false,
        }];
        board.frames.push(f);
        let mut asked = note("1", "a", What::Improve, Ask::Improve, None);
        if let Some(left) = &mut asked.left {
            left.plan = name.into();
        }
        let chat = Chat {
            thread: None,
            notes: vec![asked],
        };
        let work = BoardWork {
            job: "1".into(),
            thread: None,
            agent: "Claude Code".into(),
            since: 5,
        };
        let sent = serde_json::to_string(&self::told(&board, &chat, &[work])).unwrap();
        assert!(!sent.contains("ann"), "{sent}");
        assert_eq!(sent.matches("Notes of …").count(), 4, "{sent}");
    }
}
