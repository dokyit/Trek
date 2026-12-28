//! What an agent makes of a frame: what it's asked, the folder it's given to do it in, and what
//! becomes of the board when it's done.
//!
//! ```text
//! page.html, files/                   the page and what it loads, as the page has them
//! look/                               how it looks: page.png, style.md, style.png (for takes),
//!                                     and version-1.png … once they're drawn, to be looked at
//! out.html                            what the agent makes: a page, or
//! ideas.json, version-1.html … version-5.html, or
//! pages.json, page-1.html …           pages that weren't there, asked for in words, or
//! new-part.html, new-part.css         one part of the page, which part.html is now (`part`)
//! ```
//!
//! It's the folder of a thread in no project (`paths::new_chat_dir`), so it's kept and cleared as
//! those are. The agent writes there and nowhere else. The board's own files are Trek's: what comes back is
//! read as any page from outside is (`page::Files::beside`), pictured and measured, and kept as
//! new files under a new id. So what a frame was before is always still there to undo to.

use super::part::{NEW, NEW_CSS, PART, PART_CSS};
use super::style::Learned;
use super::{Board, Frame, GAP};
use serde::{Deserialize, Serialize};
use std::path::Path;
use trek_i18n::{Said, said, t};

/// The page an agent makes.
pub const OUT: &str = "out.html";
const IDEAS: &str = "ideas.json";
const PAGES: &str = "pages.json";
const LOOK: &str = "look";
/// How many takes are made at once.
pub const TAKES: usize = 5;
/// Points between two takes: 40 on screen, where five phones fill the pane.
pub const TAKE_GAP: f32 = 67.;

const NAME: usize = 40;
const LINE: usize = 140;
/// A sentence of an agent's about its page: read on the page's own place until that's there.
const SENTENCE: usize = 220;
const FILE_CAP: u64 = 1 << 20;

/// What it asks to read outside its folder, the person is asked about: a page that was asked for
/// with one key would wait for them.
const LEAVE: &str = "Leave page.html as it is. All you need is in this folder: use only your file \
     tools, and only here. No commands, no browser, no skills.";
/// The same, where there's no page yet.
const HERE: &str = "Use only your file tools, and only in this folder. No commands, no browser, no \
     skills.";
/// What the person reads of it in the board's chat is the last thing that's said.
const SAY: &str = "End by telling the person, in one or two short plain sentences, what's \
     different now. Name no file and no code, and don't say what you did or didn't check.";

/// One way a page could be, to choose from: pictures and page under its own id, as a frame's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Take {
    pub id: String,
    /// Named for its idea, never numbered.
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub idea: String,
    pub w: f32,
    pub h: f32,
    /// Those drawn together have the same number, and five more the next one.
    #[serde(default, skip_serializing_if = "is_none")]
    pub set: u32,
    /// It came while nobody looked, and nobody has yet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
}

fn is_none(set: &u32) -> bool {
    *set == 0
}

/// What's asked of an agent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// A better copy of the page. Asked plainly: told more, agents did worse at it.
    Improve,
    /// This change, in the person's own words.
    Change(String),
    /// This change to one part of it, and nothing else (`part`). `size`: the part's, in points.
    Part {
        name: String,
        size: (f32, f32),
        words: String,
    },
    /// Five ways it could be, unlike each other and unlike those shown before.
    Takes { shown: Vec<Idea> },
    /// What isn't there yet, in the person's own words: a page, or as many as `TAKES`. `style`:
    /// the board has one to go by.
    New { words: String, style: bool },
}

/// One take's idea, in a name and a line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Idea {
    pub name: String,
    pub idea: String,
}

/// `words` on one line, `most` characters of it.
fn line(words: &str, most: usize) -> String {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(most).collect()
}

/// `words` on one line, cut after a whole word where they're longer than `most`.
fn whole(words: &str, most: usize) -> String {
    let all = line(words, usize::MAX);
    let mut short = line(words, most);
    if short.len() < all.len() {
        // Its last word may be only a part of one.
        if !all[short.len()..].starts_with(' ')
            && let Some(end) = short.rfind(' ')
        {
            short.truncate(end);
        }
        let end = short.trim_end_matches(|c: char| !c.is_alphanumeric()).len();
        short.truncate(end);
        short.push('…');
    }
    short
}

/// What a board is called that has no name yet, after the first thing that's asked for on it:
/// what it is, without what it's to be like.
pub fn board_name(words: &str) -> String {
    const MOST: usize = 48;
    let first = words.trim().lines().next().unwrap_or_default();
    let ends = |(at, c): &(usize, char)| {
        // A stop inside a number or an address isn't the end of anything.
        let after = first[at + c.len_utf8()..].chars().next();
        matches!(c, ',' | '.' | ';' | ':' | '!' | '?') && after.is_none_or(char::is_whitespace)
    };
    let end = first.char_indices().find(ends).map_or(first.len(), |e| e.0);
    typed(&whole(&first[..end], MOST), usize::MAX)
}

/// What was asked for, short enough for a title and never cut inside a word.
fn about(words: &str) -> String {
    let short = whole(words, NAME);
    // It follows a word: an article that began the sentence doesn't any more.
    for (first, then) in [("A ", "a "), ("An ", "an "), ("The ", "the ")] {
        if let Some(rest) = short.strip_prefix(first) {
            return format!("{then}{rest}");
        }
    }
    short
}

/// What an agent is told that stopped before it was done, and is to go on.
pub const GO_ON: &str = "You stopped before this was done. Look at what's in this folder now, and \
     go on from there until it's done, as it was asked for.";

/// The same, where there was a page and it couldn't be shown for this reason.
pub fn go_on_unshown(why: &str) -> String {
    let why = why.trim().trim_end_matches('.');
    format!("The page you made couldn't be shown: {why}. Put that right. {GO_ON}")
}

/// An agent's words for people: in a line, and with the apostrophes the rest of Trek has.
fn typed(words: &str, most: usize) -> String {
    line(words, most).replace('\'', "’")
}

impl Ask {
    /// More was said about it since.
    pub fn more(&mut self, more: &str) {
        match self {
            Ask::Change(words) | Ask::Part { words, .. } | Ask::New { words, .. } => {
                *words = format!("{}\n\n{}", words.trim_end(), more.trim());
            }
            // Those are asked for with a key: what's said beside them is for that turn.
            Ask::Improve | Ask::Takes { .. } => {}
        }
    }

    pub fn words(&self) -> String {
        match self {
            Ask::Improve => format!(
                "page.html is a screen of our product. Make an improved copy of it in {OUT}, in \
                 this folder. {LEAVE} {SAY}"
            ),
            Ask::Change(words) => format!(
                "page.html is a screen of our product. Make a copy of it in {OUT}, in this \
                 folder, with one change:\n\n{}\n\nEverything else on the page stays the same. \
                 {LEAVE} {SAY}",
                words.trim()
            ),
            Ask::Part { name, size, words } => format!(
                "page.html is a screen of our product, {LOOK}/page.png is how it looks and \
                 {LOOK}/style.md is its style, measured. One part of it is to change: {name}. \
                 {PART} is that part as it is now, and {PART_CSS}, if it's there, the rules it \
                 has for itself. The change:\n\n{}\n\nLook at {LOOK}/page.png first. Then \
                 write only that part: {NEW}, the one element with the same tag, id and class as \
                 now, and {NEW_CSS}, the rules for it, if it needs any. They're applied inside \
                 the part alone, on top of the page's own, with :scope for the part itself. The \
                 part has {} × {} points on the page: nothing else on it may move or be covered, \
                 so change what's in the part to make room. What the change doesn't speak of \
                 stays as it is. Trek puts the part in. {LEAVE} {SAY}",
                words.trim(),
                size.0.round(),
                size.1.round()
            ),
            Ask::Takes { shown } => {
                let mut out = format!(
                    "page.html is a screen of our product, {LOOK}/page.png is how it looks \
                     and {LOOK}/style.md is its style, measured. We want five different versions \
                     of it, each good enough to ship as it is. Look at {LOOK}/page.png \
                     first.\n\nBefore you draw, write {IDEAS}: a list of eight ideas, each \
                     with \"name\" (two to four words, what we'd call it), \"idea\" (what it \
                     does for the person using it, twelve words at most), \"comes_for\" (what \
                     someone opens this screen to do or find out, and why this gets them \
                     there sooner), \"layout\" (what stands where, and what each part of the \
                     width is for), \"different_from\" (which other idea is nearest and how \
                     this one isn't it) and \"sent_back_for\" (what a careful designer would \
                     send it back for). An idea changes what comes first, what stands \
                     together, or how one gets from one thing to the next. The same facts in \
                     a louder shape are no idea. In the five you'll draw, the ones with the \
                     least to send back, \"draw\" is the file: \"version-1.html\" to \
                     \"version-5.html\". No two of those may share a layout.\n\nThen make them, \
                     one after the other, each finished before the next. Each is still this \
                     product: the colours, type and corners in style.md, and nothing made up; \
                     the facts on the screen stay. In each:\n- One thing is clearly the most \
                     important, and one button is the main one. The rest is quiet: a status \
                     is a word with a little colour.\n- A bar, a tile or a colour is there \
                     only if it says what the words beside it don't.\n- A part is as large as \
                     what's in it needs. When there's less to show, things stand closer; no \
                     part is left empty to fill the window.\n- Names, dates, amounts and \
                     labels stand on one line, and a field shows all of what's in it.\n- \
                     Words are easy to read on what's behind them.\n\n{LEAVE}"
                );
                if !shown.is_empty() {
                    out += "\n\nThese we've seen. None of the eight may be one of them again:\n";
                    for idea in shown {
                        out += &format!("- {}: {}\n", idea.name, idea.idea);
                    }
                }
                out
            }
            Ask::New { words, style } => {
                let style = match style {
                    true => format!(
                        "It belongs with screens we have. {LOOK}/style.md is their style, \
                         measured, and {LOOK}/style.png, if it's there, a sample of it: look at \
                         them first, and keep to their colours, type and corners."
                    ),
                    false => "There's no style to go by, so choose one that fits this subject and \
                              these people: a ground, an ink and one colour with a job; one \
                              family for text and, if it helps, one for the largest words, from \
                              what computers have, with others to fall back on."
                        .to_string(),
                };
                format!(
                    "We want this designed:\n\n{}\n\nMake it as a finished page, good enough \
                     to ship. One page, unless the words ask for more; {TAKES} at most, the ones \
                     that matter most. When they ask for one thing three ways, or for some \
                     designs of it, that's as many pages: each the whole thing, with an idea and \
                     a look the others don't have.\n\n{style}\n\nWrite {PAGES} straight away, before you \
                     work anything else out: someone is watching. It's a list of the pages, in the order someone meets them, each with \"file\" \
                     (\"page-1.html\" to \"page-{TAKES}.html\"), \"name\" (what kind of \
                     screen it is, one to three words: Home, Sign up, Prices), \"on\" (\"phone\", 390 points wide, for a \
                     phone's screen or when the words say so; otherwise \"web\", 1440 wide), \
                     \"for\" (what someone opens it to do or find out) and \"first\" (what they \
                     see first because of that).\n\nThen make them, one after the other, each \
                     finished before the next: a whole page with its styles in it, that loads \
                     nothing from elsewhere. It's watched as it \
                     grows, so make it in steps, and write each step down as soon as you have \
                     it:\n1. Its ground, its type and its largest words, where they'll stay, and nothing else yet. \
                     Choose them quickly; you may change them later.\n2. The rest of what a \
                     window shows of it.\n3. What comes below, a section at a time, with an \
                     edit each: its styles first, then the section.\nAfter every step the file is a page that's right as far as it \
                     goes.\n\nIn each page:\n- One thing is clearly the most \
                     important, and one button is the main one. The rest is quiet.\n- It's made \
                     for this subject. Were its name swapped for another's, it would look wrong: \
                     no row of three alike cards with an icon each, no gradients for show, no \
                     little label in capitals over every heading.\n- What's written is what such \
                     a place would really say: true to what we told you, plain, with names, \
                     prices and times that fit together. Nothing that praises itself.\n- Where a \
                     photograph would stand and there's none, do without: type, colour and space \
                     carry it, or a drawing you can do well. No grey boxes and no emoji.\n- A \
                     part is as large as what's in it needs; none is left empty to fill the \
                     window.\n- Names, dates, amounts and labels stand on one line, and words \
                     are easy to read on what's behind them.\n- What the pages share is the same \
                     in all of them.\n\n{HERE}",
                    words.trim()
                )
            }
        }
    }

    /// The thread's title.
    pub fn title(&self, frame: &str) -> Said {
        match self {
            Ask::New { words, .. } => said!("designs-title-new", what = about(words)),
            Ask::Improve => said!("designs-title-improve", screen = frame),
            Ask::Change(_) => said!("designs-title-change", screen = frame),
            Ask::Part { name, .. } => {
                said!("designs-title-change", screen = super::part::said(name))
            }
            Ask::Takes { .. } => said!("designs-title-versions", screen = frame),
        }
    }
}

/// What was measured in what it made (`Faults::told`), to be put right.
pub fn back(faults: &str) -> String {
    format!(
        "{}\n\nPut that right, in the same files, and change nothing else. {LEAVE} \
         End as before: what's different now from the page we had, not what you just put right.",
        faults.trim()
    )
}

/// The page with the new part in it, where that didn't fit.
pub const PART_NOW: &str = "look/page-now.png";

/// Why the new part can't be put in, to be put right. `shown`: `PART_NOW` is there.
pub fn part_back(why: &[String], shown: bool) -> String {
    let picture = match shown {
        true => format!(" {PART_NOW} shows how it came out."),
        false => String::new(),
    };
    format!(
        "Trek couldn't put the part in:\n- {}\n\n{}Change {NEW} and {NEW_CSS} so that it fits. {LEAVE} \
         End as before: what's different now from the part we had, not what you just put right.",
        why.join("\n- "),
        picture.trim_start().to_string() + if shown { " " } else { "" }
    )
}

/// The takes are drawn, and `look_at` has put their pictures in the folder: one look at each, and
/// one repair. `measured`: what `Faults::seen` says of them.
pub fn look(measured: &str) -> String {
    let measured = match measured.trim() {
        "" => String::new(),
        said => {
            format!("Measured, to help you look. Some of it may be right as it is:\n{said}\n\n")
        }
    };
    format!(
        "{LOOK}/version-1.png to {LOOK}/version-5.png show what you made, as it's drawn. Look at \
         each one the way a careful designer does before putting their name to it, and \
         ask:\n- Is a large part of it empty, with nothing won by that?\n- Is there a shape \
         or a colour that says nothing the words beside it don't?\n- Is anything squeezed, \
         cut off, or on two lines that belongs on one?\n- Would you ship it?\n\n{measured}Put \
         right what you find, in the same files, once. Fix the cause: a part that's too large \
         gets smaller or something that belongs there, it isn't filled up. Keep the idea, \
         unless the idea is what's wrong: then draw one you left out in its place, in the \
         same file, and move its \"draw\" in {IDEAS}. What's good stays as it is. End by \
         telling the person, in one or two short plain sentences, how the five differ. Name no \
         file and no code, and don't list them.\n\n{LEAVE}"
    )
}

/// The same for `n` pages that weren't there before.
pub fn look_new(measured: &str, n: usize) -> String {
    let (shows, them) = match n {
        1 => (
            format!("{LOOK}/page-1.png shows what you made, as it's drawn"),
            "it",
        ),
        n => (
            format!("{LOOK}/page-1.png to {LOOK}/page-{n}.png show what you made, as it's drawn"),
            "each one",
        ),
    };
    let measured = match measured.trim() {
        "" => String::new(),
        said => {
            format!("Measured, to help you look. Some of it may be right as it is:\n{said}\n\n")
        }
    };
    format!(
        "{shows}. Look at {them} the way a careful designer does before putting their name to it, \
         and ask:\n- Is a large part of it empty, with nothing won by that?\n- Is there a shape \
         or a colour that says nothing the words beside it don't?\n- Is anything squeezed, cut \
         off, or on two lines that belongs on one?\n- Does it look like any other page of its \
         kind?\n- Would you ship it?\n\n{measured}Put right what you find, in the same files, \
         once. Fix the cause: a part that's too large gets smaller or something that belongs \
         there, it isn't filled up. What's good stays as it is. End by telling the person, in one \
         or two short plain sentences, what you made. Name no file and no code, and don't say what \
         you did or didn't check.\n\n{HERE}"
    )
}

/// Put the pictures of the takes, or the pages, `here` by their ids on the board in `dir`, in the
/// folder `of`: each under the name `file` gives it.
pub fn look_at(
    dir: &Path,
    of: &Path,
    here: &[Option<String>; TAKES],
    file: fn(usize) -> String,
) -> std::io::Result<()> {
    for (n, id) in here.iter().enumerate() {
        if let Some(id) = id {
            let name = Path::new(LOOK).join(file(n)).with_extension("png");
            let name = name.to_string_lossy().replace('\\', "/");
            super::put(of, &name, &std::fs::read(super::base(dir, id))?)?;
        }
    }
    Ok(())
}

/// The nth take's file, from 0.
pub fn take_file(n: usize) -> String {
    format!("version-{}.html", n + 1)
}

/// The nth new page's file, from 0.
pub fn page_file(n: usize) -> String {
    format!("page-{}.html", n + 1)
}

/// The folder `of` made ready for a piece of work on the frame `frame` of the board in `dir`.
pub fn lay(
    dir: &Path,
    frame: &str,
    of: &Path,
    ask: &Ask,
    style: Option<&Learned>,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(of)?;
    let new = matches!(ask, Ask::New { .. });
    if !new {
        super::page::lay(dir, frame, of)?;
    }
    if new || matches!(ask, Ask::Takes { .. } | Ask::Part { .. }) {
        let put = |name: &str, bytes: &[u8]| super::put(of, &format!("{LOOK}/{name}"), bytes);
        if !new {
            put("page.png", &std::fs::read(super::base(dir, frame))?)?;
        }
        if let Some(style) = style {
            put("style.md", style.given().as_bytes())?;
            let picture = super::style::picture(dir);
            if picture.is_file() {
                put("style.png", &std::fs::read(picture)?)?;
            }
        }
    }
    Ok(())
}

/// What a list the agent writes says, unless there's none yet, or half of one.
fn list<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<Vec<T>> {
    let there = std::fs::symlink_metadata(path).ok()?;
    if !there.is_file() || there.len() > FILE_CAP {
        return None;
    }
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// An agent's words as a sentence.
fn sentence(words: &str) -> String {
    let words = typed(&whole(words, SENTENCE), usize::MAX);
    match words.is_empty() || words.ends_with(['.', '!', '?', '…']) {
        true => words,
        false => format!("{words}."),
    }
}

/// A page that's to be made, from the agent's list of them.
#[derive(Debug, Clone, PartialEq)]
pub struct Fresh {
    pub name: String,
    pub phone: bool,
    /// What's seen first on it, in a sentence of the agent's.
    pub first: String,
}

/// The new pages to be made, by their file; none while there's no list yet.
pub fn pages(work: &Path) -> Option<[Option<Fresh>; TAKES]> {
    #[derive(Deserialize)]
    struct Said {
        #[serde(default)]
        name: String,
        #[serde(default)]
        on: String,
        #[serde(default)]
        file: String,
        #[serde(default)]
        first: String,
    }
    let said: Vec<Said> = list(&work.join(PAGES))?;
    let mut out: [Option<Fresh>; TAKES] = Default::default();
    for said in &said {
        if let Some(n) = (0..TAKES).find(|n| said.file == page_file(*n)) {
            out[n] = Some(Fresh {
                name: match typed(&said.name, NAME) {
                    name if name.is_empty() => t!("designs-a-page"),
                    name => name,
                },
                phone: said.on.trim().eq_ignore_ascii_case("phone"),
                first: sentence(&said.first),
            });
        }
    }
    Some(out)
}

/// The ideas of the five to be drawn, by their file; none while there's no list yet, or half
/// of one.
pub fn ideas(work: &Path) -> Option<[Option<Idea>; TAKES]> {
    #[derive(Deserialize)]
    struct Said {
        #[serde(default)]
        name: String,
        #[serde(default)]
        idea: String,
        #[serde(default)]
        draw: serde_json::Value,
    }
    let said: Vec<Said> = list(&work.join(IDEAS))?;
    let mut out: [Option<Idea>; TAKES] = Default::default();
    for said in &said {
        let n = (0..TAKES).find(|n| said.draw.as_str() == Some(&take_file(*n)));
        if let Some(n) = n
            && !said.name.trim().is_empty()
        {
            out[n] = Some(Idea {
                name: typed(&said.name, NAME),
                idea: typed(&said.idea, LINE),
            });
        }
    }
    Some(out)
}

impl Board {
    /// `frame` goes right beside the one called `from`. What stands there moves along, only as
    /// far as it must.
    pub fn put_beside(&mut self, from: &str, mut frame: Frame) {
        let Some(at) = self.frame(from) else {
            (frame.x, frame.y) = self.place(None, (frame.w, frame.h));
            return self.frames.push(frame);
        };
        (frame.x, frame.y) = (at.x + at.w + GAP, at.y);
        let mut along: Vec<usize> = (0..self.frames.len())
            .filter(|i| self.frames[*i].id != from && self.frames[*i].x + self.frames[*i].w > at.x)
            .collect();
        along.sort_by(|a, b| self.frames[*a].x.total_cmp(&self.frames[*b].x));
        let mut placed = vec![(frame.x, frame.y, frame.w, frame.h)];
        for i in along {
            let f = &mut self.frames[i];
            let x = (placed.iter())
                .filter(|(x, y, w, h)| {
                    f.y < y + h && *y < f.y + f.h && f.x < x + w + GAP - 0.5 && *x < f.x + f.w
                })
                .map(|(x, _, w, _)| x + w + GAP)
                .fold(f.x, f32::max);
            if x > f.x {
                f.x = x;
                placed.push((f.x, f.y, f.w, f.h));
            }
        }
        self.frames.push(frame);
    }

    /// `frame` is one more page of a request that made `of` before it, in that order: it goes beside
    /// the last of those that's still here, or at the end when they were all put away. False: the
    /// board knows nothing of the request, as one from before it was made doesn't.
    pub fn put_after(&mut self, of: &[String], frame: Frame) -> bool {
        let here = |id: &&String| self.frame(id).is_some();
        let away = |id: &String| self.archived.iter().any(|f| f.id == *id);
        match of.iter().rev().find(here).cloned() {
            Some(beside) => self.put_beside(&beside, frame),
            None if of.iter().any(away) => self.put_beside("", frame),
            None => return false,
        }
        true
    }

    /// The frame `id` shows another page from now on, kept under `to`: its place, its name and
    /// its takes stay. Rows below make room for a longer one. False: it isn't on the board.
    pub fn turn(&mut self, id: &str, to: &str, (w, h): (f32, f32)) -> bool {
        // One that was put away meanwhile turns too, for when it comes back.
        let all = self.frames.iter_mut().chain(&mut self.archived);
        let Some(f) = all.into_iter().find(|f| f.id == id) else {
            // A take has no place of its own: nothing makes room for it.
            let all = self.frames.iter_mut().chain(&mut self.archived);
            let Some(t) = (all.flat_map(|f| &mut f.takes)).find(|t| t.id == id) else {
                return false;
            };
            (t.id, t.w, t.h) = (to.to_string(), w, h);
            return true;
        };
        let (x, y, was) = (f.x, f.y, f.h);
        f.id = to.to_string();
        (f.w, f.h) = (w, h);
        f.page = true;
        let under = |f: &Frame| f.y >= y + was;
        let covered = (self.frames.iter())
            .any(|f| f.id != to && under(f) && f.y < y + h && f.x < x + w && x < f.x + f.w);
        if covered {
            for f in self.frames.iter_mut().filter(|f| f.id != to && under(f)) {
                f.y += h - was;
            }
        }
        true
    }

    /// The number of the set of takes that was drawn last for the frame `id`; 0 with none.
    pub fn newest(&self, id: &str) -> u32 {
        let takes = self.frame(id).into_iter().flat_map(|f| &f.takes);
        takes.map(|t| t.set).max().unwrap_or_default()
    }

    /// What came to the frame `id` has been looked at. False: nothing was new.
    pub fn seen(&mut self, id: &str) -> bool {
        let Some(f) = self.frames.iter_mut().find(|f| f.id == id) else {
            return false;
        };
        let mut new = std::mem::take(&mut f.fresh);
        for take in &mut f.takes {
            new |= std::mem::take(&mut take.fresh);
        }
        new
    }

    /// Of the frame `id`, this take is the page now. The page it was is one of its takes, so
    /// it can be had again.
    pub fn keep_take(&mut self, id: &str, take: &str) -> bool {
        let Some(f) = self.frames.iter_mut().find(|f| f.id == id) else {
            return false;
        };
        let Some(n) = f.takes.iter().position(|t| t.id == take) else {
            return false;
        };
        let kept = f.takes.remove(n);
        f.takes.push(Take {
            id: f.id.clone(),
            name: match f.kept.take() {
                Some(name) => name,
                None => t!("designs-as-it-was"),
            },
            idea: String::new(),
            w: f.w,
            h: f.h,
            set: kept.set,
            fresh: false,
        });
        f.kept = Some(kept.name);
        f.fresh = false;
        self.turn(id, &kept.id, (kept.w, kept.h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::designs::{Kind, ROW_GAP, tests::temp};

    /// One of several pages was put away while the next was drawn: that one is on the board all
    /// the same, and it's nowhere on a board from before any was asked for.
    #[test]
    fn a_page_that_comes_has_a_place_whatever_was_put_away_before_it() {
        let size = (100., 100.);
        let row = |ids: &[&str]| Board {
            frames: (ids.iter().enumerate())
                .map(|(n, id)| frame(id, n as f32 * (100. + GAP), 0., size))
                .collect(),
            ..Board::default()
        };
        let of = ["one".to_string(), "two".to_string()];
        let mut board = row(&["old", "one", "two"]);
        let away = board.frames.pop().unwrap();
        board.archived.push(away);
        assert!(board.put_after(&of, frame("three", 0., 0., size)));
        let (one, three) = (board.frame("one").unwrap(), board.frame("three").unwrap());
        assert_eq!((three.x, three.y), (one.x + 100. + GAP, 0.));
        // Both were.
        let mut board = row(&["old"]);
        board.archived = row(&["one", "two"]).frames;
        assert!(board.put_after(&of, frame("three", 0., 0., size)));
        assert_eq!(board.frame("three").unwrap().x, 100. + GAP);
        let mut before = row(&["old"]);
        assert!(!before.put_after(&of, frame("three", 0., 0., size)));
        assert_eq!(before, row(&["old"]));
    }

    fn frame(id: &str, x: f32, y: f32, (w, h): (f32, f32)) -> Frame {
        let mut f = Frame::new(id.into(), id, Kind::of_width(w), (w, h));
        (f.x, f.y) = (x, y);
        f
    }

    /// A phone, a page and a page in a row, three phones under them.
    fn board() -> Board {
        const PHONE: (f32, f32) = (390., 844.);
        const WEB: (f32, f32) = (1440., 900.);
        let low = 900. + ROW_GAP;
        Board {
            frames: vec![
                frame("today", 0., 0., PHONE),
                frame("home", 525., 0., WEB),
                frame("views", 2100., 0., WEB),
                frame("visit", 0., low, PHONE),
                frame("room", 525., low, PHONE),
                frame("print", 1050., low, PHONE),
            ],
            ..Board::default()
        }
    }

    fn at(b: &Board, id: &str) -> (f32, f32) {
        let f = b.frame(id).unwrap();
        (f.x, f.y)
    }

    #[test]
    fn a_copy_stands_beside_its_page_and_only_what_must_moves() {
        let mut b = board();
        b.put_beside("home", frame("copy", 0., 0., (1440., 900.)));
        assert_eq!(at(&b, "copy"), (2100., 0.));
        assert_eq!(at(&b, "views"), (3675., 0.));
        for (id, was) in [
            ("today", 0.),
            ("home", 525.),
            ("visit", 0.),
            ("print", 1050.),
        ] {
            assert_eq!(at(&b, id).0, was, "{id}");
        }
        // At the end of a row nothing moves.
        let before = b.clone();
        b.put_beside("views", frame("last", 0., 0., (1440., 900.)));
        assert_eq!(b.frames[..before.frames.len()], before.frames[..]);
        assert_eq!(at(&b, "last"), (3675. + 1440. + GAP, 0.));
    }

    #[test]
    fn a_gap_that_is_wide_enough_already_stays() {
        let mut b = board();
        b.frames.retain(|f| f.id != "views");
        b.frames.push(frame("far", 9000., 0., (390., 844.)));
        b.put_beside("home", frame("copy", 0., 0., (1440., 900.)));
        assert_eq!(at(&b, "far"), (9000., 0.));
    }

    #[test]
    fn a_longer_page_pushes_the_rows_below_it_down_together() {
        let mut b = board();
        assert!(b.turn("home", "home2", (1440., 1000.)));
        assert_eq!(at(&b, "home2"), (525., 0.));
        assert_eq!(b.frame("home2").unwrap().name, "home");
        assert_eq!(at(&b, "room").1, 1200., "there is room for that much");
        assert!(b.turn("home2", "home3", (1440., 1600.)));
        for id in ["visit", "room", "print"] {
            assert_eq!(at(&b, id).1, 1800., "{id}");
        }
        assert_eq!(at(&b, "views").1, 0.);
        assert!(!b.turn("home", "x", (1., 1.)));
    }

    #[test]
    fn the_kept_take_is_the_page_and_the_page_is_a_take() {
        let mut b = board();
        let take = |id: &str, name: &str| Take {
            id: id.into(),
            name: name.into(),
            idea: "One line.".into(),
            w: 390.,
            h: 844.,
            set: 1,
            fresh: true,
        };
        b.frames[3].takes = vec![take("t1", "The red label"), take("t2", "In the rain")];
        b.frames[3].fresh = true;
        assert!(b.seen("visit"));
        assert!(!b.seen("visit") && b.frames[3].takes.iter().all(|t| !t.fresh));
        assert!(b.keep_take("visit", "t2"));
        let f = b.frame("t2").unwrap();
        assert_eq!((f.name.as_str(), f.x, f.fresh), ("visit", 0., false));
        let names = |f: &Frame| f.takes.iter().map(|t| t.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(f), ["The red label", "As it was"]);
        assert_eq!(b.newest("t2"), 1);
        assert!(b.keep_take("t2", "t1"));
        assert_eq!(names(b.frame("t1").unwrap()), ["As it was", "In the rain"]);
        assert!(!b.keep_take("t1", "gone"));
    }

    #[test]
    fn the_folder_has_the_page_and_for_takes_how_it_looks() {
        let dir = temp();
        let files = crate::designs::page::Files::only("<h1>Home</h1>".into())
            .with("files/a.css", b"h1 { color: red }".to_vec());
        files.keep(dir.path(), "home").unwrap();
        crate::designs::keep_pictures(dir.path(), "home", b"base", b"small").unwrap();
        let of = dir.path().join("w1");
        lay(dir.path(), "home", &of, &Ask::Improve, None).unwrap();
        assert_eq!(
            std::fs::read(of.join("page.html")).unwrap(),
            b"<h1>Home</h1>"
        );
        assert!(of.join("files/a.css").is_file());
        assert!(!of.join(LOOK).exists(), "asked plainly");
        let ask = Ask::Takes { shown: vec![] };
        let of = dir.path().join("w2");
        lay(dir.path(), "home", &of, &ask, None).unwrap();
        assert_eq!(std::fs::read(of.join("look/page.png")).unwrap(), b"base");
    }

    #[test]
    fn one_part_is_asked_for_alone() {
        let ask = Ask::Part {
            name: "Button · Book a time".into(),
            size: (100.4, 44.),
            words: " Put the price on it ".into(),
        };
        assert_eq!(ask.title("Home"), "Change Button · Book a time");
        let words = ask.words();
        assert!(
            words.contains("to change: Button · Book a time. part.html"),
            "{words}"
        );
        assert!(words.contains("\n\nPut the price on it\n\n") && words.contains("100 × 44 points"));
        let back = part_back(&["One.".into(), "Two.".into()], true);
        assert!(
            back.contains("\n- One.\n- Two.\n\nlook/page-now.png shows"),
            "{back}"
        );
        assert!(!part_back(&["One.".into()], false).contains("page-now"));
    }

    #[test]
    fn the_takes_are_looked_at_in_their_pictures() {
        let dir = temp();
        crate::designs::keep_pictures(dir.path(), "t2", b"second", b"small").unwrap();
        let of = dir.path().join("w1");
        std::fs::create_dir_all(&of).unwrap();
        let here = [None, Some("t2".into()), None, None, None];
        look_at(dir.path(), &of, &here, take_file).unwrap();
        assert_eq!(
            std::fs::read(of.join("look/version-2.png")).unwrap(),
            b"second"
        );
        assert!(!of.join("look/version-1.png").exists());
        assert!(
            look("In version-2.html, \"Due\" is cut off.\n").contains("is cut off.\n\nPut right")
        );
        assert!(!look("").contains("Measured"));
    }

    #[test]
    fn the_ideas_are_read_by_the_file_each_will_be() {
        let dir = temp();
        assert!(ideas(dir.path()).is_none());
        std::fs::write(dir.path().join(IDEAS), r#"[{"name": "The red la"#).unwrap();
        assert!(ideas(dir.path()).is_none(), "half written");
        let long = "very ".repeat(100);
        let list = serde_json::json!([
            {"name": "Left out", "idea": "No.", "draw": false},
            {"name": "In the\nrain", "idea": long, "draw": "version-2.html"},
            {"name": "The print, whole", "idea": "One print.", "draw": "version-1.html"},
            {"name": "Elsewhere", "idea": "x", "draw": "../../version-3.html"},
        ]);
        std::fs::write(dir.path().join(IDEAS), list.to_string()).unwrap();
        let got = ideas(dir.path()).unwrap();
        assert_eq!(got[0].as_ref().unwrap().name, "The print, whole");
        let rain = got[1].as_ref().unwrap();
        assert_eq!(
            (rain.name.as_str(), rain.idea.chars().count()),
            ("In the rain", LINE)
        );
        assert!(got[2..].iter().all(Option::is_none));
    }

    #[test]
    fn a_board_is_called_what_was_first_asked_for() {
        for (words, name) in [
            (
                "A bakery's home page, with today's bread",
                "A bakery’s home page",
            ),
            (
                "A phone screen to sign up for Saturday’s run",
                "A phone screen to sign up for Saturday’s run",
            ),
            (
                "Prices for an invoice tool, as three designs",
                "Prices for an invoice tool",
            ),
            (
                "The shop at example.com\nwith a basket",
                "The shop at example.com",
            ),
            (
                "A page where a night bus company says when the next one leaves",
                "A page where a night bus company says when the…",
            ),
            ("  ", ""),
        ] {
            assert_eq!(board_name(words), name);
        }
    }

    #[test]
    fn five_more_are_told_what_was_shown() {
        let ask = Ask::Takes {
            shown: vec![Idea {
                name: "In the rain".into(),
                idea: "The print at full height.".into(),
            }],
        };
        assert!(
            ask.words()
                .contains("- In the rain: The print at full height.")
        );
        assert!(!Ask::Takes { shown: vec![] }.words().contains("seen. None"));
        assert_eq!(ask.title("Exhibition"), "Five versions of Exhibition");
    }

    #[test]
    fn new_pages_come_from_a_list_and_a_name_leads_nowhere_else() {
        let tmp = crate::designs::tests::temp();
        assert!(pages(tmp.path()).is_none(), "no list yet");
        std::fs::write(tmp.path().join(PAGES), "[{").unwrap();
        assert!(pages(tmp.path()).is_none(), "half of one");
        let list = r#"[{"file":"page-1.html","name":" The  shop ","on":"web",
              "first":"Today's prints,  with a price each"},
            {"file":"page-2.html","on":"Phone"},{"file":"../page-3.html","name":"Out"},
            {"file":"page-9.html","name":"Too many"}]"#;
        std::fs::write(tmp.path().join(PAGES), list).unwrap();
        let all = pages(tmp.path()).unwrap();
        let of = |name: &str, phone, first: &str| {
            Some(Fresh {
                name: name.into(),
                phone,
                first: first.into(),
            })
        };
        let first = "Today’s prints, with a price each.";
        assert_eq!(all[0], of("The shop", false, first));
        assert_eq!(all[1], of("A page", true, ""));
        assert!(all[2..].iter().all(Option::is_none));
        let ask = Ask::New {
            words: "A bakery's shop".into(),
            style: false,
        };
        assert_eq!(ask.title("New page"), "Design a bakery's shop");
        let long = Ask::New {
            words: "A page for a night bus company: the timetable for tonight, and tickets".into(),
            style: false,
        };
        let title = long.title("New page");
        assert_eq!(title, "Design a page for a night bus company: the…");
        assert!(ask.words().contains("A bakery's shop") && !ask.words().contains("style.md"));
        assert!(!ask.words().contains("page.html is"));
    }
}
