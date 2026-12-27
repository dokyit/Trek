//! Elements as an outline: what an accessibility tree (a Mac window's for computer use, an iOS
//! Simulator's screen, the iPhone's) reads as for an agent, in the style of the Browser tools'
//! `browser_snapshot`: one line per element with its role, name, value, state and frame, and a
//! ref (`e12`) on each one that can be acted on.
//!
//! ```text
//! - window "Untitled":
//!   - text field "Name" [ref=e1] [focused] [frame=20,40,200,22]: Ada
//!   - checkbox "Remember me" [ref=e2] [unchecked] [frame=20,70,120,18]
//!   - button "Save" [ref=e3] [disabled] [frame=240,100,80,24]
//! ```
//!
//! The platform reads its tree into [`Node`]s (each with its `place`: the child indices that lead
//! to it from the roots); [`Refs::outline`] writes them out and gives out the refs. An element
//! keeps its ref while it stays: the same object where the platform can tell (`identity`), else
//! the same role and name at the same place among the same neighbours. Before a ref is acted on
//! the element is found again and proven the same ([`Refs::prove`] for a platform that looks one
//! place up, [`Refs::find`] for one that reads the whole tree again): the same role and name, at
//! the same place in the tree, about where it was, and the same object or among the same
//! neighbours. Anything else is refused, with what changed and the advice to read the elements
//! again.
//!
//! To use it for another target (as the iPhone's tools do, in `phone.rs`): read the tree into
//! `Node`s (`role_words` for an iOS type's name), with `number` for their places when the tree is
//! read whole each time; keep one `Refs::new("<the tool that lists>")` per target; answer the
//! listing tool with `Refs::outline` (a `View` says how frames map to the screenshot's pixels and
//! what's shown); before acting on a ref, read again and take the node from `Refs::find`; wait
//! with `has_text` and `has_element`, or for one element by its ref with `Refs::has`.
//!
//! A target whose elements have accessibility identifiers (what an app's developer named them)
//! gives them beside the tree, as [`Ids`], to `Refs::outline_with`: each is written as `[id=…]`.
//! The others give none and read as they did.
// Off macOS some helpers go unused (Windows reads elements through UI Automation, `desktop::uia`).
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use serde_json::Value;

/// How many elements an outline shows unless asked for more or fewer, and the most it will.
pub const DEFAULT_MAX: usize = 150;
pub const MOST: usize = 1000;

/// The longest name, value and identifier shown, in characters.
const NAME_MAX: usize = 120;
const VALUE_MAX: usize = 200;
const ID_MAX: usize = 80;

/// How many refs are remembered: past it, those listed longest ago are forgotten.
const KEPT_MAX: usize = 4000;

/// A rectangle in the source's own units (window points, device points), origin top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Frame {
    pub fn centre(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Whether `(x, y)` is in it.
    pub fn holds(self, (x, y): (f64, f64)) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    /// What it shares with `other`; of no size when that's nothing.
    fn and(self, other: Frame) -> Frame {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        Frame {
            x,
            y,
            w: ((self.x + self.w).min(other.x + other.w) - x).max(0.0),
            h: ((self.y + self.h).min(other.y + other.h) - y).max(0.0),
        }
    }

    fn overlaps(self, other: Frame) -> bool {
        self.x < other.x + other.w
            && other.x < self.x + self.w
            && self.y < other.y + other.h
            && other.y < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checked {
    Yes,
    No,
    Mixed,
}

impl Checked {
    /// What a switch's value says of it, as iOS gives one: `1` or `0`.
    pub fn of(value: Option<&str>) -> Option<Self> {
        match value {
            Some("1" | "true" | "on") => Some(Checked::Yes),
            Some("0" | "false" | "off") => Some(Checked::No),
            _ => None,
        }
    }
}

/// What an element can be asked to do itself, through accessibility: no pointer, no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Press,
    ShowMenu,
    Increment,
    Decrement,
    Confirm,
    Cancel,
}

impl Action {
    pub const ALL: [Action; 6] = [
        Action::Press,
        Action::ShowMenu,
        Action::Increment,
        Action::Decrement,
        Action::Confirm,
        Action::Cancel,
    ];

    /// As a tool argument and in an outline's `[actions=…]`.
    pub fn name(self) -> &'static str {
        match self {
            Action::Press => "press",
            Action::ShowMenu => "show_menu",
            Action::Increment => "increment",
            Action::Decrement => "decrement",
            Action::Confirm => "confirm",
            Action::Cancel => "cancel",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().to_lowercase().replace([' ', '-'], "_");
        Self::ALL.into_iter().find(|a| a.name() == s)
    }

    /// How a reply says it was done: "Pressed", before the element.
    pub fn did(self) -> &'static str {
        match self {
            Action::Press => "Pressed",
            Action::ShowMenu => "Opened the menu of",
            Action::Increment => "Incremented",
            Action::Decrement => "Decremented",
            Action::Confirm => "Confirmed",
            Action::Cancel => "Cancelled",
        }
    }
}

/// One element of a tree, as its platform read it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Node {
    /// What it is, in plain words: `button`, `text field`, `text` for a run of static text.
    pub role: String,
    /// Its title, label or description; a `text`'s own words. Empty when it has none.
    pub name: String,
    /// What it holds. Never a secure field's: the platform doesn't read that.
    pub value: Option<String>,
    /// A password field.
    pub secure: bool,
    pub disabled: bool,
    pub focused: bool,
    pub selected: bool,
    pub checked: Option<Checked>,
    pub expanded: Option<bool>,
    /// Where it is, in the source's units; `None` when it doesn't say.
    pub frame: Option<Frame>,
    /// It can be acted on, so it gets a ref.
    pub acts: bool,
    /// What it can be asked to do itself (`press`), where the platform has such a thing.
    pub actions: Vec<Action>,
    /// The same number whenever the platform reads the same object; `None` where it can't tell.
    pub identity: Option<u64>,
    /// Its place in the platform's tree: the child indices that lead to it from the roots.
    pub place: Vec<usize>,
    /// Something to know about it that the app doesn't say (rows of a list that don't show): only
    /// for the outline, never matched by a filter or a wait.
    pub hint: Option<String>,
    /// A list's row: its number among all the list's rows, those that don't show too, where the
    /// platform says.
    pub nth: Option<usize>,
    pub children: Vec<Node>,
}

impl Node {
    /// `button "Save"`, as replies and refusals name it.
    pub fn describe(&self) -> String {
        described(&self.role, &self.name)
    }

    fn is_text(&self) -> bool {
        self.role == "text" && self.children.is_empty() && !self.acts
    }

    /// A container that says nothing about itself: its children are shown in its place. One
    /// that can be acted on is kept for what it holds (a card that's clickable as a whole); with
    /// nothing in it, there's nothing to say what it is.
    fn is_plain(&self) -> bool {
        let says_nothing = self.name.is_empty() && self.value.as_deref().is_none_or(str::is_empty);
        // A table's cell is only where its row keeps what it holds.
        let holder = match self.role.as_str() {
            "group" | "generic" | "unknown" | "other" | "" => true,
            "cell" => !self.acts,
            _ => false,
        };
        says_nothing
            && ((holder && (!self.acts || self.children.is_empty())) || self.takes_no_room())
    }

    /// It says where it is, and that's nowhere: no width or no height (a list's separator row, a
    /// pane folded away). With no name or value either there's nothing of it to read or to act
    /// on, so only what it holds is shown.
    fn takes_no_room(&self) -> bool {
        self.frame.is_some_and(|f| f.w <= 0.0 || f.h <= 0.0) && !self.focused
    }

    /// Whether its role or name contains `needle` (lower case).
    fn matches(&self, needle: &str) -> bool {
        self.role.to_lowercase().contains(needle) || self.name.to_lowercase().contains(needle)
    }
}

/// An iOS element type in plain words, as a `Node`'s role: `StaticText` is `text`,
/// `NavigationBar` a `navigation bar`. (A secure text field is a `text field`: `Node::secure`
/// says the rest.)
pub fn role_words(kind: &str) -> String {
    match kind {
        "StaticText" | "Text" => return "text".into(),
        "SecureTextField" => return "text field".into(),
        "" => return "unknown".into(),
        _ => {}
    }
    let mut words = String::new();
    let mut after_lower = false;
    for c in kind.chars() {
        if c.is_uppercase() && after_lower {
            words.push(' ');
        }
        after_lower = c.is_lowercase();
        words.extend(c.to_lowercase());
    }
    words
}

/// The accessibility identifiers of a tree's elements (what an app's developer named them:
/// `com.apple.settings.general`), where a platform reads them, by each element's `place`. An
/// outline given them (`Refs::outline_with`) writes `[id=…]` on the element's line, its filter
/// finds them, and an element with nothing but one still says something. They sit beside the
/// tree, not in `Node`, so a platform without them builds its nodes as it did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ids(HashMap<Vec<usize>, String>);

impl Ids {
    /// The element at `place` goes by `id` (an empty one is none).
    pub fn set(&mut self, place: &[usize], id: &str) {
        let id = id.trim();
        if !id.is_empty() {
            self.0.insert(place.to_vec(), id.to_string());
        }
    }

    /// `n`'s identifier; empty when it has none.
    pub fn of(&self, n: &Node) -> &str {
        self.0.get(&n.place).map_or("", String::as_str)
    }

    /// Whether any identifier contains `text`, whatever its case: beside `has_text`, for a wait.
    pub fn has_text(&self, text: &str) -> bool {
        let needle = text.trim().to_lowercase();
        self.0
            .values()
            .any(|id| id.to_lowercase().contains(&needle))
    }
}

fn described(role: &str, name: &str) -> String {
    let role = if role.is_empty() { "element" } else { role };
    if name.is_empty() {
        role.to_string()
    } else {
        format!("{role} {}", Value::from(clip(name, 60)))
    }
}

/// Give every node its `place` from where it sits in `roots`: for a platform that reads its whole
/// tree at once and has no numbering of its own.
pub fn number(roots: &mut [Node]) {
    fn walk(nodes: &mut [Node], at: &mut Vec<usize>) {
        for (i, n) in nodes.iter_mut().enumerate() {
            at.push(i);
            n.place = at.clone();
            walk(&mut n.children, at);
            at.pop();
        }
    }
    walk(roots, &mut vec![]);
}

/// The node at `place`, in a tree numbered by position (`number`).
pub fn at<'a>(roots: &'a [Node], place: &[usize]) -> Option<&'a Node> {
    let (first, rest) = place.split_first()?;
    let mut node = roots.get(*first)?;
    for i in rest {
        node = node.children.get(*i)?;
    }
    Some(node)
}

/// The element whose place is `place`, in a tree where some were left out as it was read.
fn placed<'a>(roots: &'a [Node], place: &[usize]) -> Option<&'a Node> {
    let mut nodes = roots;
    let mut found = None;
    for depth in 1..=place.len() {
        let node = nodes.iter().find(|n| n.place == place[..depth])?;
        nodes = &node.children;
        found = Some(node);
    }
    found
}

/// The elements beside the one at `place`, itself among them, in a tree numbered by position.
fn siblings<'a>(roots: &'a [Node], place: &[usize]) -> &'a [Node] {
    match place.split_last() {
        Some((_, parent)) if !parent.is_empty() => {
            at(roots, parent).map_or(&[][..], |p| p.children.as_slice())
        }
        _ => roots,
    }
}

/// A question asked over the rest of a window: its buttons are about what it says.
const QUESTIONS: [&str; 4] = ["sheet", "popover", "dialog", "alert dialog"];

/// Something an element is in that says which one it is, as it was read: a list's row, a question
/// (`QUESTIONS`), or for one of several alike outside any row, the part of the window that's its
/// own or else what's beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    /// How many levels up from the element it is.
    pub up: usize,
    /// Its role: `row`, `sheet`, `group`.
    pub what: String,
    says: Arc<str>,
    /// It has others like the element in it: only what's right beside the element counts.
    beside: bool,
    /// A row's number in its list, where the list has rows that don't show: one of those may say
    /// the same.
    nth: Option<usize>,
    /// Of a question: what the lists in it show counts too. Not for what's in a row of one, which
    /// goes by that row while the list scrolls.
    pub lists: bool,
    /// Which of those like the element in it that is, and how many there are.
    among: (usize, usize),
}

impl Held {
    fn asks(&self) -> bool {
        QUESTIONS.contains(&self.what.as_str())
    }

    /// What it says of the element at `place`, given it with what's in it as it is now.
    fn said_by(&self, now: &Node, place: &[usize]) -> String {
        match place.last() {
            _ if now.role == "row" => row_says(now),
            _ if self.asks() => asked_in(now, self.lists),
            Some(i) if self.beside => says_beside(now, *i),
            _ => says_in(now),
        }
    }

    /// Why the element at `place`, that `was` this before, may be another one now that this is
    /// `now`.
    fn changed(&self, was: &Seen, now: Option<&Node>, place: &[usize]) -> Option<String> {
        let Some(now) = now else {
            return Some(format!("The {} it was in isn't there any more.", self.what));
        };
        if now.role != self.what {
            return Some("What it's in has changed, so it may be another one.".into());
        }
        let says = self.said_by(now, place);
        let what = match (self.up, self.beside) {
            (0, _) => "It".into(),
            (_, true) => "What's beside it".into(),
            _ => format!("The {} it's in", self.what),
        };
        if *says != *self.says {
            return Some(format!("{what} reads {} now.", quoted(&spoken(&says))));
        }
        if self.nth.is_some() && self.nth != now.nth {
            return Some("Its list has other rows before it now, and more than show.".into());
        }
        (!self.beside && among(now, &was.role, &was.name, place) != self.among).then(|| {
            format!(
                "The {} it's in has others like it, and not where they were.",
                self.what
            )
        })
    }
}

/// Which of those with this role and name in `n` the one at `place` is, and how many there are:
/// none that are in rows, unless `n` is one.
fn among(n: &Node, role: &str, name: &str, place: &[usize]) -> (usize, usize) {
    fn walk(n: &Node, rows: bool, test: &mut dyn FnMut(&Node)) {
        for child in n.children.iter().filter(|c| rows || c.role != "row") {
            test(child);
            walk(child, rows, test);
        }
    }
    let name = steady(name);
    let (mut at, mut count) = (0, 0);
    walk(n, n.role == "row", &mut |x| {
        if x.role == role && steady(&x.name) == name {
            if x.place == place {
                at = count;
            }
            count += 1;
        }
    });
    (at, count)
}

/// What a row or a part of a window says, as it's quoted: without its empty cells.
fn spoken(says: &str) -> String {
    let said: Vec<&str> = says.split(BETWEEN).filter(|s| !s.is_empty()).collect();
    said.join(BETWEEN)
}

/// The elements of one reading, to tell one from others like it.
struct Around<'a> {
    /// How many there are of each role and name.
    named: HashMap<(&'a str, Cow<'a, str>), usize>,
    /// What each that can be acted on is inside of, outermost first.
    inside: HashMap<*const Node, Vec<&'a Node>>,
    /// What each that has others in it says, and how many say the same.
    says: HashMap<*const Node, Arc<str>>,
    saying: HashMap<Arc<str>, usize>,
    /// How many of each role and name have the same said beside them, of those outside rows that
    /// aren't the only one.
    beside: HashMap<(&'a str, Cow<'a, str>, String), usize>,
    /// All that's said, rows and the rest, with what fields hold and how far it's scrolled, as
    /// one number.
    all: u64,
    /// Not all of the window was read.
    cut: bool,
}

impl<'a> Around<'a> {
    fn of(roots: &'a [Node], cut: bool) -> Self {
        let mut all = Self {
            named: HashMap::new(),
            inside: HashMap::new(),
            says: HashMap::new(),
            saying: HashMap::new(),
            beside: HashMap::new(),
            all: 0,
            cut,
        };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut acting = vec![];
        for root in roots {
            all.walk(root, &mut vec![], &mut acting, &mut h);
            says_in(root).hash(&mut h);
        }
        all.all = h.finish();
        for n in acting {
            let inside = &all.inside[&std::ptr::from_ref(n)];
            let named = (n.role.as_str(), steady(&n.name));
            if all.named[&named] > 1
                && !inside.iter().any(|x| x.role == "row")
                && let (Some(up), Some(i)) = (inside.last(), n.place.last())
            {
                let beside = (named.0, named.1, says_beside(up, *i));
                *all.beside.entry(beside).or_insert(0) += 1;
            }
        }
        all
    }

    fn walk(
        &mut self,
        n: &'a Node,
        inside: &mut Vec<&'a Node>,
        acting: &mut Vec<&'a Node>,
        h: &mut impl Hasher,
    ) {
        *self
            .named
            .entry((n.role.as_str(), steady(&n.name)))
            .or_insert(0) += 1;
        if n.acts {
            self.inside.insert(std::ptr::from_ref(n), inside.clone());
            acting.push(n);
        }
        if let Some(value) = n.value.as_deref().filter(|v| !n.secure && !v.is_empty()) {
            value.hash(h);
        }
        let row = n.role == "row";
        if row || !n.children.is_empty() {
            let says: Arc<str> = if row { row_says(n) } else { says_in(n) }.into();
            if row {
                says.hash(h);
            }
            // Something with nothing else in it says no more than that does.
            let again = inside
                .last()
                .is_some_and(|up| !row && self.says.get(&std::ptr::from_ref(*up)) == Some(&says));
            if !again {
                *self.saying.entry(says.clone()).or_insert(0) += 1;
            }
            self.says.insert(std::ptr::from_ref(n), says);
        }
        inside.push(n);
        for child in &n.children {
            self.walk(child, inside, acting, h);
        }
        inside.pop();
    }

    fn says(&self, n: &Node) -> Arc<str> {
        self.says
            .get(&std::ptr::from_ref(n))
            .cloned()
            .unwrap_or_default()
    }

    /// Whether nothing else says what `n` does.
    fn only(&self, n: &Node) -> bool {
        let says = self.says(n);
        !says.is_empty() && self.saying.get(&says) == Some(&1)
    }

    /// What tells `n` from others like it.
    fn tells(&self, n: &Node) -> Tells {
        let like = |x: &Node| x.role == n.role && steady(&x.name) == steady(&n.name);
        let inside = self
            .inside
            .get(&std::ptr::from_ref(n))
            .map(Vec::as_slice)
            .unwrap_or_default();
        let holds = |at: &Node| Held {
            up: n.place.len().saturating_sub(at.place.len()),
            what: at.role.clone(),
            says: self.says(at),
            beside: false,
            nth: None,
            lists: at.role == "row",
            among: among(at, &n.role, &n.name, &n.place),
        };
        let alone = self.named.get(&(n.role.as_str(), steady(&n.name))) == Some(&1);
        let mut tells = Tells {
            alone,
            sure: true,
            held: vec![],
            about: inside
                .iter()
                .rev()
                .find(|x| tells_something(x))
                .map(|x| self.says(x))
                .unwrap_or_default(),
            all: self.all,
            cut: self.cut,
        };
        // It and what it's in, nearest first, each with what that is in.
        let chain: Vec<(&Node, Option<&Node>)> = std::iter::once(n)
            .chain(inside.iter().rev().copied())
            .zip(inside.iter().rev().copied().map(Some).chain([None]))
            .collect();
        for (row, list) in chain.iter().filter(|(x, _)| x.role == "row") {
            let more = list.is_some_and(|list| list.hint.is_some());
            let nth = row.nth.filter(|_| more);
            // The one nearest is the one it goes by; those that one is in are to stay the same.
            if tells.held.is_empty() {
                tells.sure = self.only(row) && (!more || nth.is_some());
            }
            tells.held.push(Held { nth, ..holds(row) });
        }
        if tells.held.is_empty() {
            // One of several cards, as a page shows a list.
            let card = chain[1..].iter().find(|(x, list)| {
                list.is_some_and(|list| {
                    let alike = list.children.iter().filter(|c| c.role == x.role).count();
                    alike > 2 || matches!(list.role.as_str(), "list" | "grid")
                }) && tells_something(x)
            });
            tells.held.extend(card.map(|(card, _)| holds(card)));
            if !alone {
                self.tells_from(n, inside, &like, &holds, &mut tells);
            }
        }
        if let Some(question) = inside
            .iter()
            .rev()
            .find(|x| QUESTIONS.contains(&x.role.as_str()))
        {
            let lists = !tells.held.iter().any(|h| h.what == "row");
            tells.holds(Held {
                says: asked_in(question, lists).into(),
                lists,
                ..holds(question)
            });
        }
        tells
    }

    /// What tells `n` from the others `like` it, where it's in no row: the part of the window
    /// that's its own, or else what's beside it.
    fn tells_from(
        &self,
        n: &Node,
        inside: &[&Node],
        like: &dyn Fn(&Node) -> bool,
        holds: &dyn Fn(&Node) -> Held,
        tells: &mut Tells,
    ) {
        // The parts of the window that are its own, none of the others in them.
        let own: Vec<&Node> = inside
            .iter()
            .rev()
            .copied()
            .take_while(|x| {
                let mut count = 0;
                !any(std::slice::from_ref(*x), &mut |x| {
                    count += usize::from(like(x));
                    count > 1
                })
            })
            .collect();
        let telling = own.iter().copied().find(|x| self.only(x));
        if let Some(at) = telling.or(own.last().copied()) {
            tells.sure = telling.is_some();
            tells.holds(holds(at));
        } else if let (Some(up), Some(i)) = (inside.last(), n.place.last()) {
            let says = says_beside(up, *i);
            let beside = (n.role.as_str(), steady(&n.name), says.clone());
            tells.sure = says != BETWEEN && self.beside.get(&beside) == Some(&1);
            if !tells.sure
                && let Some(part) = inside[1..].iter().rev().find(|x| self.only(x))
            {
                tells.holds(holds(part));
            }
            tells.held.push(Held {
                says: says.into(),
                beside: true,
                ..holds(up)
            });
        }
    }
}

/// What tells an element from others like it, where a platform's objects are used again for
/// something else (`Refs::wary`).
#[derive(Debug, Clone, PartialEq, Default)]
struct Tells {
    /// It was the only one of its role and name.
    alone: bool,
    /// Nothing else read as it did, with what it's in.
    sure: bool,
    held: Vec<Held>,
    /// What's said around it, by the nearest thing it's in with words of its own.
    about: Arc<str>,
    /// All that was said in the window (`Around::all`).
    all: u64,
    /// Not all of the window was read: there may be others like it.
    cut: bool,
}

impl Tells {
    /// Hold it to `one` too, unless it's held to that already.
    fn holds(&mut self, one: Held) {
        let same = |h: &Held| (h.up, h.beside, &h.what) == (one.up, one.beside, &one.what);
        if !self.held.iter().any(same) {
            self.held.push(one);
        }
    }
}

const ALIKE: &str = "Others read the same, so which one was meant can't be told.";

/// Why `now` in `roots`, the same object as `was` in an earlier reading, may stand for something
/// else: an app shows other things in the objects it has (a list's rows, a question's buttons).
/// `None` where there's no doubt that it's the one that was read.
fn doubt(was: &Seen, now: &Seen, roots: &[Node]) -> Option<String> {
    if was.role != now.role || was.name != now.name {
        return Some(format!("It's {} now.", now.describe()));
    }
    for held in &was.tells.held {
        let at = now.place.len().checked_sub(held.up);
        let holds = at.and_then(|at| placed(roots, &now.place[..at]));
        if let Some(why) = held.changed(was, holds, &now.place) {
            return Some(why);
        }
    }
    let count = |s: &Seen, test: fn(&Held) -> bool| s.tells.held.iter().filter(|h| test(h)).count();
    let row = |h: &Held| h.what == "row";
    if count(was, row) != count(now, row) || count(was, Held::asks) != count(now, Held::asks) {
        return Some("What it's in has changed, so it may be another one.".into());
    }
    let moved = was.place != now.place
        || match (was.frame, now.frame) {
            (Some(a), Some(b)) => moved(a, b),
            (a, b) => a.is_some() != b.is_some(),
        };
    let (then, today) = (&was.tells, &now.tells);
    if moved && (then.cut || today.cut) {
        return Some("Not all of the window was read, so there may be others like it.".into());
    }
    // Those that read the same are told apart by where they are among the others.
    if !(then.sure && today.sure) && (moved || then.all != today.all) {
        return Some(ALIKE.into());
    }
    if !moved || !then.held.is_empty() {
        return None;
    }
    if !today.alone {
        return Some("There are others like it now, so which one was meant can't be told.".into());
    }
    (then.about != today.about)
        .then(|| format!("What's around it reads {} now.", quoted(&today.about)))
}

/// Ref `r` (`e12`, or as an outline writes it, `[ref=e12]`) without what's around it, and its
/// number.
fn bare(r: &str) -> &str {
    r.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_start_matches("ref=")
}

fn numbered(r: &str) -> Option<u32> {
    bare(r).strip_prefix('e')?.parse().ok()
}

fn quoted(s: &str) -> String {
    Value::from(clip(s, 80)).to_string()
}

/// A list's rows that don't show are numbered from here on in an element's place, by their number
/// among all its rows: the rows that show come and go from those numbered before it.
pub const UNSEEN: usize = 1 << 32;

fn any(roots: &[Node], test: &mut dyn FnMut(&Node) -> bool) -> bool {
    roots.iter().any(|n| test(n) || any(&n.children, test))
}

/// Whether any element's name or value contains `text`, whatever its case.
pub fn has_text(roots: &[Node], text: &str) -> bool {
    let needle = text.trim().to_lowercase();
    any(roots, &mut |n| {
        n.name.to_lowercase().contains(&needle)
            || n.value
                .as_deref()
                .is_some_and(|v| v.to_lowercase().contains(&needle))
    })
}

/// Whether any element's role or name contains `what`, as an outline's `filter` matches.
pub fn has_element(roots: &[Node], what: &str) -> bool {
    let needle = what.trim().to_lowercase();
    any(roots, &mut |n| n.matches(&needle))
}

/// How an outline is written.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// Only elements whose role or name (or identifier, given `Ids`) contains this, listed flat.
    pub filter: Option<&'a str>,
    /// Only elements that can be acted on (and headings), listed flat.
    pub interactive_only: bool,
    /// The most elements shown; the rest are counted.
    pub max: usize,
    /// Source units per screenshot pixel, and where the tree's origin is in the screenshot (in
    /// source units): frames are written in the screenshot's pixels.
    pub scale: f64,
    pub origin: (f64, f64),
    /// The part that shows, in source units: an element wholly outside it is `[offscreen]`.
    pub shows: Option<Frame>,
}

impl Default for View<'_> {
    fn default() -> Self {
        Self {
            filter: None,
            interactive_only: false,
            max: DEFAULT_MAX,
            scale: 1.0,
            origin: (0.0, 0.0),
            shows: None,
        }
    }
}

impl View<'_> {
    /// A frame in the screenshot's pixels: x, y, width, height.
    pub fn pixels(&self, f: Frame) -> (i64, i64, i64, i64) {
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        (
            ((self.origin.0 + f.x) / s).round() as i64,
            ((self.origin.1 + f.y) / s).round() as i64,
            (f.w / s).round() as i64,
            (f.h / s).round() as i64,
        )
    }
}

/// An outline as written.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    /// One line per element shown; ends with how many more there are when capped.
    pub text: String,
    pub shown: usize,
    /// Elements that matched but weren't shown (`View::max`).
    pub more: usize,
    /// The element with the keyboard focus, as a line of the header says it.
    pub focused: Option<String>,
}

/// What an element was when its ref was last listed.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    pub role: String,
    pub name: String,
    pub place: Vec<usize>,
    pub frame: Option<Frame>,
    pub identity: Option<u64>,
    pub secure: bool,
    pub actions: Vec<Action>,
    /// Its neighbours' roles and names, where there's no `identity` to go by.
    around: Option<u64>,
    tells: Tells,
    /// Why its object has another ref now (`Refs::give`): this one is good for nothing more.
    spent: Option<String>,
    /// The part of the window it can show in: the scroll areas it's inside, where there are any.
    pub within: Option<Frame>,
    /// The outline that last listed it.
    round: u64,
}

impl Seen {
    /// Its role and name; a row with none goes by the first of what it says.
    pub fn describe(&self) -> String {
        match self.tells.held.first() {
            Some(row) if self.role == "row" && self.name.is_empty() => described(
                &self.role,
                row.says
                    .split(BETWEEN)
                    .find(|s| !s.is_empty())
                    .unwrap_or_default(),
            ),
            _ => described(&self.role, &self.name),
        }
    }

    /// It's what `was` was: what that was held to it still is, also when it's now the only one
    /// of its kind.
    fn still_held(&mut self, was: &Seen) {
        for held in &was.tells.held {
            self.tells.holds(held.clone());
        }
    }

    /// What it was in that says which one it is, nearest first.
    pub fn held(&self) -> &[Held] {
        &self.tells.held
    }
}

/// The refs given out for one target (a window, a simulator), across its outlines.
pub struct Refs {
    /// The tool that lists elements, for refusals: `elements`, `sim_elements`.
    tool: &'static str,
    /// The objects read may stand for something else by the next reading (`wary`).
    wary: bool,
    next: u32,
    round: u64,
    kept: HashMap<u32, Seen>,
    by_identity: HashMap<u64, u32>,
    by_place: HashMap<(String, String, Vec<usize>, u64), u32>,
    /// What's outlined next was read only in part.
    pub cut: bool,
}

/// One line to be: a node, how deep, and what its children add to it.
struct Line<'a> {
    depth: usize,
    node: &'a Node,
    /// Its one child's words, shown after it instead of on a line of their own; listed flat, all
    /// the words in a row that has no name.
    words: Option<Cow<'a, str>>,
    /// The part of the window it can show in (`Seen::within`), whatever else the view shows.
    within: Option<Frame>,
    /// Lines of its children follow.
    parent: bool,
    around: u64,
    /// Its identifier, where the platform gave one (`Ids`); else empty.
    id: &'a str,
}

/// What's between two cells' words in what a row says.
const BETWEEN: &str = " | ";

/// The part of the window that what's inside `n` can show in, given `n`'s own part: a scroll area
/// shows no more than its frame has room for, and a menu isn't held in by what it opened from.
pub fn inside(n: &Node, within: Option<Frame>) -> Option<Frame> {
    match (n.role.as_str(), n.frame) {
        ("scroll area", Some(f)) => Some(within.map_or(f, |w| w.and(f))),
        ("menu", _) => None,
        ("group", _) if n.children.iter().any(|c| c.role == "menu item") => None,
        _ => within,
    }
}

/// All the text in `n`, for a row with no name: its cells' words, in their order.
fn words_in(n: &Node) -> String {
    fn walk<'a>(nodes: &'a [Node], out: &mut Vec<&'a str>) {
        for n in nodes {
            if !n.name.trim().is_empty() {
                out.push(n.name.trim());
            }
            walk(&n.children, out);
        }
    }
    let mut out = vec![];
    walk(&n.children, &mut out);
    out.join(BETWEEN)
}

/// What a row says, to know it again by (`Held`): its name, its cells' words (an empty one is
/// said too), and what its fields hold (never a secure one's).
fn row_says(row: &Node) -> String {
    fn walk<'a>(n: &'a Node, out: &mut Vec<&'a str>) {
        let name = n.name.trim();
        let value = n.value.as_deref().filter(|_| !n.secure).map(str::trim);
        let said = [Some(name), value.filter(|v| *v != name)];
        let before = out.len();
        out.extend(said.into_iter().flatten().filter(|s| !s.is_empty()));
        if out.len() == before
            && n.children.is_empty()
            && matches!(n.role.as_str(), "cell" | "text")
        {
            out.push("");
        }
        for child in &n.children {
            walk(child, out);
        }
    }
    let mut out = vec![];
    walk(row, &mut out);
    out.join(BETWEEN)
}

/// What's said in `n`, a part of a window: the names of what's in it and its own. Not what a
/// list's rows say, nor what its fields hold, which is for the agent to fill in.
fn says_in(n: &Node) -> String {
    fn walk<'a>(n: &'a Node, out: &mut Vec<&'a str>) {
        if !n.name.trim().is_empty() && n.role != "scroll bar" {
            out.push(n.name.trim());
        }
        for child in n.children.iter().filter(|c| c.role != "row") {
            walk(child, out);
        }
    }
    let mut out = vec![];
    walk(n, &mut out);
    out.join(BETWEEN)
}

/// What question `n` says: the names of all that's in it, what's chosen there, and with `lists` what
/// its lists' rows show. Not what its fields hold, which is for the agent to fill in, nor how far
/// along something is.
fn asked_in(n: &Node, lists: bool) -> String {
    fn walk<'a>(n: &'a Node, lists: bool, out: &mut Vec<&'a str>) {
        const MOVES: [&str; 10] = [
            "text field",
            "text area",
            "search field",
            "combo box",
            "scroll bar",
            "progress indicator",
            "busy indicator",
            "value indicator",
            "stepper",
            "slider",
        ];
        let still = !MOVES.contains(&n.role.as_str());
        let name = Some(n.name.as_str()).filter(|_| n.role != "scroll bar");
        let value = n.value.as_deref().filter(|_| still && !n.secure);
        let said = [name, value].into_iter().flatten().map(str::trim);
        out.extend(said.filter(|s| !s.is_empty()));
        for child in n.children.iter().filter(|c| lists || c.role != "row") {
            walk(child, lists, out);
        }
    }
    let mut out = vec![];
    walk(n, lists, &mut out);
    out.join(BETWEEN)
}

/// What's said right before and right after the child of `n` numbered `i`.
fn says_beside(n: &Node, i: usize) -> String {
    let says = |x: &&Node| Some(says_in(x)).filter(|s| !s.is_empty());
    let at = |x: &&Node| x.place.last().copied().unwrap_or_default();
    // They're in the order of their places.
    let here = n.children.partition_point(|x| at(&x) < i);
    let past = n.children.partition_point(|x| at(&x) <= i);
    [
        n.children[..here].iter().rev().find_map(|x| says(&x)),
        n.children[past..].iter().find_map(|x| says(&x)),
    ]
    .map(Option::unwrap_or_default)
    .join(BETWEEN)
}

/// Whether there are words in `n` besides those of its controls.
fn tells_something(n: &Node) -> bool {
    !n.name.trim().is_empty() && n.role != "scroll bar"
        || n.children
            .iter()
            .any(|c| !c.acts && c.role != "row" && tells_something(c))
}

/// The roles and names of `siblings`, as one number (a running clock in a name doesn't change
/// it: `steady`).
fn around(siblings: &[Node]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for s in siblings {
        s.role.hash(&mut h);
        steady(&s.name).hash(&mut h);
    }
    h.finish()
}

/// `name` with the numbers of any running time in it set to 0: "Working 21m 38s" a second later
/// says "Working 21m 39s" and is the same element, which a ref must outlive (seen on a real
/// iPhone: a thread row with its elapsed time in its label could never be tapped by its ref).
/// Only a number with a unit of time straight after it counts (`s`, `sec`, `m`, `min`, `h`, `hr`,
/// `d`, with their plurals); "Item 2", "14" and "7:00" stay what they are, since another element
/// may differ from this one by just that.
pub fn steady(name: &str) -> Cow<'_, str> {
    const UNITS: [&str; 12] = [
        "secs", "sec", "mins", "min", "hrs", "hr", "days", "day", "s", "m", "h", "d",
    ];
    let bytes = name.as_bytes();
    let mut out: Option<String> = None;
    let mut i = 0;
    let mut copied = 0;
    while i < bytes.len() {
        let starts_number = bytes[i].is_ascii_digit()
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'.'));
        if !starts_number {
            i += 1;
            continue;
        }
        let digits = bytes[i..].iter().take_while(|b| b.is_ascii_digit()).count();
        let after = i + digits;
        let unit_at = after + usize::from(bytes.get(after) == Some(&b' '));
        let rest = &name[unit_at.min(name.len())..];
        let timed = UNITS.iter().any(|unit| {
            rest.strip_prefix(unit)
                .is_some_and(|tail| !tail.chars().next().is_some_and(|c| c.is_alphanumeric()))
        });
        if timed {
            let out = out.get_or_insert_with(String::new);
            out.push_str(&name[copied..i]);
            out.push('0');
            copied = after;
        }
        i = after;
    }
    match out {
        Some(mut out) => {
            out.push_str(&name[copied..]);
            Cow::Owned(out)
        }
        None => Cow::Borrowed(name),
    }
}

fn collect<'a>(
    nodes: &'a [Node],
    depth: usize,
    parent: Option<&'a Node>,
    within: Option<Frame>,
    ids: &'a Ids,
    wary: bool,
    lines: &mut Vec<Line<'a>>,
) {
    let around = around(nodes);
    for n in nodes {
        // An identifier is something said: what has one is listed, whatever else it lacks.
        let id = ids.of(n);
        let shows = inside(n, within).filter(|_| wary);
        if n.is_plain() && id.is_empty() {
            collect(&n.children, depth, parent, shows, ids, wary, lines);
            continue;
        }
        // Its parent's own label said again inside it (in whole, or for a control whose label
        // is put together from its parts, in part), and a picture with nothing to say.
        let says_again = parent.is_some_and(|p| {
            let (mine, theirs) = (n.name.trim(), p.name.trim());
            mine == theirs || (p.acts && theirs.contains(mine))
        });
        let mute =
            n.name.is_empty() && n.value.as_deref().is_none_or(str::is_empty) && id.is_empty();
        if (n.is_text() && (mute || says_again))
            || (n.role == "image" && mute && !n.acts && n.children.is_empty())
        {
            continue;
        }
        let words = match n.children.as_slice() {
            [only]
                if only.is_text()
                    && n.name.is_empty()
                    && n.value.as_deref().is_none_or(str::is_empty)
                    && ids.of(only).is_empty() =>
            {
                Some(Cow::Borrowed(only.name.as_str()))
            }
            _ => None,
        };
        let at = lines.len();
        lines.push(Line {
            depth,
            node: n,
            words,
            within,
            parent: false,
            around,
            id,
        });
        if lines[at].words.is_none() {
            collect(&n.children, depth + 1, Some(n), shows, ids, wary, lines);
            lines[at].parent = lines.len() > at + 1;
        }
    }
}

fn collect_flat<'a>(
    nodes: &'a [Node],
    view: &View,
    needle: Option<&str>,
    within: Option<Frame>,
    ids: &'a Ids,
    wary: bool,
    lines: &mut Vec<Line<'a>>,
) {
    let around = around(nodes);
    for n in nodes {
        let id = ids.of(n);
        let shows = inside(n, within).filter(|_| wary);
        // A row with no name goes by its words, on one line: that's what has the ref.
        let words = (wary && n.role == "row" && n.acts && n.name.is_empty())
            .then(|| words_in(n))
            .filter(|w| !w.is_empty());
        let row = words.is_some();
        let said = needle.is_some_and(|needle| {
            words
                .as_ref()
                .is_some_and(|w| w.to_lowercase().contains(needle))
        });
        let wanted = (!view.interactive_only || n.acts || n.role == "heading")
            && match needle {
                Some(needle) => said || n.matches(needle) || id.to_lowercase().contains(needle),
                None => !(n.is_plain() && id.is_empty()),
            };
        if wanted {
            lines.push(Line {
                depth: 0,
                node: n,
                words: words.map(Cow::Owned),
                within,
                parent: false,
                around,
                id,
            });
        }
        let first = lines.len();
        collect_flat(&n.children, view, needle, shows, ids, wary, lines);
        // Its words are on its own line: only what can be acted on in it is listed besides.
        if row && wanted {
            let mut i = first;
            while i < lines.len() {
                if lines[i].node.acts {
                    i += 1;
                } else {
                    lines.remove(i);
                }
            }
        }
    }
}

impl Refs {
    pub fn new(tool: &'static str) -> Self {
        Self {
            tool,
            wary: false,
            next: 0,
            round: 0,
            kept: HashMap::new(),
            by_identity: HashMap::new(),
            by_place: HashMap::new(),
            cut: false,
        }
    }

    /// With `on`, an object read again keeps its ref only where there's no doubt that it still
    /// stands for the same thing (`doubt`): what macOS apps need, whose lists show other rows in
    /// the objects they have.
    pub fn wary(mut self, on: bool) -> Self {
        self.wary = on;
        self
    }

    /// Forget every ref (the target changed). Numbering goes on, so an old ref never comes to
    /// name a new element.
    pub fn clear(&mut self) {
        self.kept.clear();
        self.by_identity.clear();
        self.by_place.clear();
    }

    /// Write `roots` out, giving each element shown that can be acted on its ref: the one it had
    /// if it was listed before, else a new one.
    pub fn outline(&mut self, roots: &[Node], view: &View) -> Outline {
        self.outline_with(roots, view, &Ids::default())
    }

    /// `outline`, for a tree whose elements have identifiers: each is written after the ref, as
    /// `[id=…]` (unless it only repeats the name), and `view`'s filter finds them too.
    pub fn outline_with(&mut self, roots: &[Node], view: &View, ids: &Ids) -> Outline {
        self.round += 1;
        let needle = view
            .filter
            .map(|f| f.trim().to_lowercase())
            .filter(|f| !f.is_empty());
        let mut lines = vec![];
        if needle.is_some() || view.interactive_only {
            collect_flat(
                roots,
                view,
                needle.as_deref(),
                None,
                ids,
                self.wary,
                &mut lines,
            );
        } else {
            collect(roots, 0, None, None, ids, self.wary, &mut lines);
        }
        let all = self.wary.then(|| Around::of(roots, self.cut));
        let shown = lines.len().min(view.max.max(1));
        let more = lines.len() - shown;
        let mut text = String::new();
        let mut focused = None;
        for line in &lines[..shown] {
            let n = line.node;
            let mut s = format!(
                "{}- {}",
                "  ".repeat(line.depth),
                if n.role.is_empty() {
                    "element"
                } else {
                    &n.role
                }
            );
            if !n.name.is_empty() {
                s.push_str(&format!(" {}", Value::from(clip(&n.name, NAME_MAX))));
            }
            let id = n.acts.then(|| {
                let tells = all.as_ref().map(|all| all.tells(n)).unwrap_or_default();
                self.give(n, line, tells, roots)
            });
            if let Some(id) = id {
                s.push_str(&format!(" [ref=e{id}]"));
            }
            if !line.id.is_empty() && line.id != n.name.trim() {
                s.push_str(&format!(" [id={}]", clip(line.id, ID_MAX)));
            }
            if n.focused {
                focused = Some(match id {
                    Some(id) => format!("{} [ref=e{id}]", n.describe()),
                    None => n.describe(),
                });
            }
            for (on, flag) in [
                (n.disabled, "disabled"),
                (n.selected, "selected"),
                (n.focused, "focused"),
            ] {
                if on {
                    s.push_str(&format!(" [{flag}]"));
                }
            }
            match n.checked {
                Some(Checked::Yes) => s.push_str(" [checked]"),
                Some(Checked::No) => s.push_str(" [unchecked]"),
                Some(Checked::Mixed) => s.push_str(" [checked=mixed]"),
                None => {}
            }
            match n.expanded {
                Some(true) => s.push_str(" [expanded]"),
                Some(false) => s.push_str(" [collapsed]"),
                None => {}
            }
            if n.secure {
                s.push_str(" [secure]");
            }
            // What it can do besides the usual: nearly every control can be pressed or asked
            // for its menu, so those two go unsaid.
            let names: Vec<&str> = n
                .actions
                .iter()
                .filter(|a| !matches!(a, Action::Press | Action::ShowMenu))
                .map(|a| a.name())
                .collect();
            if !names.is_empty() {
                s.push_str(&format!(" [actions={}]", names.join(",")));
            }
            if let Some(f) = n.frame {
                if [view.shows, line.within]
                    .iter()
                    .flatten()
                    .any(|shows| !f.overlaps(*shows))
                {
                    s.push_str(" [offscreen]");
                }
                let (x, y, w, h) = view.pixels(f);
                s.push_str(&format!(" [frame={x},{y},{w},{h}]"));
            }
            if let Some(hint) = &n.hint {
                s.push_str(&format!(" ({hint})"));
            }
            // A field that only repeats its name (a placeholder) holds nothing worth saying twice.
            let value = n
                .value
                .as_deref()
                .filter(|v| !v.is_empty() && !n.secure && v.trim() != n.name.trim());
            match (value, line.words.as_deref()) {
                (Some(v), _) => s.push_str(&format!(": {}", clip(v, VALUE_MAX))),
                (None, Some(words)) => s.push_str(&format!(": {}", clip(words, VALUE_MAX))),
                (None, None) if line.parent => s.push(':'),
                (None, None) => {}
            }
            text.push_str(&s);
            text.push('\n');
        }
        if more > 0 {
            text.push_str(&format!(
                "… ({more} more not shown: raise max, or narrow it with filter or interactive_only.)\n"
            ));
        }
        self.forget_old();
        Outline {
            text,
            shown,
            more,
            focused,
        }
    }

    /// The ref of `n` in `roots`: the one it had, brought up to date, or a new one.
    fn give(&mut self, n: &Node, line: &Line, tells: Tells, roots: &[Node]) -> u32 {
        let around = line.around;
        let key = || {
            (
                n.role.clone(),
                steady(&n.name).into_owned(),
                n.place.clone(),
                around,
            )
        };
        let mut seen = Seen {
            around: n.identity.is_none().then_some(around),
            ..self.seen(n, line.within, tells)
        };
        let had = match n.identity {
            Some(identity) => self.by_identity.get(&identity).copied(),
            None => self.by_place.get(&key()).copied(),
        };
        // The ref of what an object stood for before isn't moved on to what it stands for now.
        let had = had.filter(|id| {
            let was = self.kept.get_mut(id).filter(|_| self.wary);
            let Some(was) = was else { return true };
            was.spent = was.spent.take().or_else(|| doubt(was, &seen, roots));
            if was.spent.is_none() {
                seen.still_held(was);
            }
            was.spent.is_none()
        });
        let id = had.unwrap_or_else(|| {
            self.next += 1;
            self.next
        });
        match n.identity {
            Some(identity) => {
                self.by_identity.insert(identity, id);
            }
            None => {
                self.by_place.insert(key(), id);
            }
        }
        self.kept.insert(id, seen);
        id
    }

    /// `n` as this reading has it.
    fn seen(&self, n: &Node, within: Option<Frame>, tells: Tells) -> Seen {
        Seen {
            role: n.role.clone(),
            name: n.name.clone(),
            place: n.place.clone(),
            frame: n.frame,
            identity: n.identity,
            secure: n.secure,
            actions: n.actions.clone(),
            around: None,
            tells,
            spent: None,
            within,
            round: self.round,
        }
    }

    fn forget_old(&mut self) {
        if self.kept.len() <= KEPT_MAX {
            return;
        }
        let mut rounds: Vec<u64> = self.kept.values().map(|s| s.round).collect();
        rounds.sort_unstable();
        let oldest_kept = rounds[rounds.len() - KEPT_MAX * 3 / 4];
        self.kept.retain(|_, s| s.round >= oldest_kept);
        let kept = &self.kept;
        self.by_identity.retain(|_, id| kept.contains_key(id));
        self.by_place.retain(|_, id| kept.contains_key(id));
    }

    /// What ref `r` (`e12`, or as an outline writes it, `[ref=e12]`) was when last listed.
    pub fn get(&self, r: &str) -> Result<&Seen, String> {
        numbered(r)
            .and_then(|id| self.kept.get(&id))
            .ok_or_else(|| {
                format!(
                    "No element with ref {:?} in what you've read here. Refs come from {}: read the elements again and use a ref from that.",
                    bare(r),
                    self.tool
                )
            })
    }

    /// Whether `now`, what the platform found at the place ref `r` was listed at (`None`: nothing
    /// is there), is the element the ref names: the same object where the platform can tell, the
    /// same role and name, about where it was. `Err` says what changed.
    pub fn prove(&self, r: &str, now: Option<&Node>) -> Result<&Seen, String> {
        let seen = self.get(r)?;
        let what = seen.describe();
        let again = format!(
            "Nothing was done. Read the elements again ({}) and use the ref it has now.",
            self.tool
        );
        let Some(now) = now else {
            return Err(format!(
                "{what} isn't where it was any more: what's there has changed. {again}"
            ));
        };
        // A number that only counts time is let be where an object stands for one thing.
        let named = match self.wary {
            true => now.name == seen.name,
            false => steady(&now.name) == steady(&seen.name),
        };
        if now.role != seen.role || !named {
            return Err(format!(
                "Where {what} was there's now {}. {again}",
                now.describe()
            ));
        }
        if let Some(was) = seen.identity
            && now.identity.map_or(self.wary, |is| was != is)
        {
            return Err(format!(
                "Another {what} is where the one you read was (things have moved). {again}"
            ));
        }
        match (seen.frame, now.frame) {
            (Some(was), Some(is)) if moved(was, is) => {
                Err(format!("{what} has moved since you read it. {again}"))
            }
            (Some(_), None) => Err(format!("{what} no longer says where it is. {again}")),
            _ => Ok(seen),
        }
    }

    /// The element ref `r` names, looked for in the whole of `roots` (a fresh reading) when
    /// `prove` didn't find it at its place: it moved, or what's before it came or went. It's
    /// followed only where there's no doubt which it is (`doubt`): the same object, in a row or a
    /// question that says what it said, or the only one of its role and name with the same said
    /// around it. From then on the ref names it where it is now. `None`: there's nothing of that
    /// role and name. `Err`: why it can't be told.
    pub fn follow(&mut self, r: &str, roots: &[Node]) -> Result<Option<Node>, String> {
        fn find<'a>(
            nodes: &'a [Node],
            within: Option<Frame>,
            is: &mut dyn FnMut(&Node) -> bool,
        ) -> Option<(&'a Node, Option<Frame>)> {
            nodes.iter().find_map(|n| {
                if is(n) {
                    return Some((n, within));
                }
                find(&n.children, inside(n, within), is)
            })
        }
        let was = self.get(r)?.clone();
        let mut like = 0;
        let same = find(roots, None, &mut |n| {
            let alike = n.role == was.role && steady(&n.name) == steady(&was.name);
            like += usize::from(alike);
            alike && was.identity.is_some() && n.identity == was.identity
        });
        let Some((found, within)) = same else {
            return match like {
                0 => Ok(None),
                1 => Err("The one there now is another, so it may not be the one meant.".into()),
                _ => Err(format!(
                    "There are {like} like it now, so which one was meant can't be told."
                )),
            };
        };
        let mut now = self.seen(found, within, Around::of(roots, false).tells(found));
        if let Some(why) = doubt(&was, &now, roots) {
            return Err(why);
        }
        now.still_held(&was);
        if let Some(id) = numbered(r) {
            self.kept.insert(id, now);
        }
        Ok(Some(found.clone()))
    }

    /// Whether `held`, what ref `r`'s element was in, still says what it said, given it as it is
    /// now with what's in it: an app can show something else in the same objects, in place.
    /// Everything counts, a number too: one row can differ from another by just that.
    pub fn prove_held(&self, r: &str, held: &Held, now: Option<&Node>) -> Result<(), String> {
        let seen = self.get(r)?;
        self.sure(seen, held.changed(seen, now, &seen.place))
    }

    /// Whether ref `r` is still its object's: `Err` when that has come to stand for something
    /// else, and been given another.
    pub fn good(&self, r: &str) -> Result<(), String> {
        let seen = self.get(r)?;
        self.sure(seen, seen.spent.clone())
    }

    /// Whether ref `r`'s element is only good while its row says the same.
    pub fn in_row(&self, r: &str) -> bool {
        self.wary
            && self
                .get(r)
                .is_ok_and(|seen| seen.tells.held.iter().any(|h| h.what == "row"))
    }

    /// `text` was typed in ref `r`'s field, which held `before`. The row it's in says something else
    /// for that, and is the same row: where that text is all that has changed in it, and no other
    /// row of its list says the same now, what's in it is held to what it says now. `look` reads the
    /// element at a place, with what's in it.
    pub fn typed(
        &mut self,
        r: &str,
        before: Option<&str>,
        text: &str,
        look: &mut dyn FnMut(&[usize]) -> Option<Node>,
    ) {
        /// Put `value` back in the field, answering what it held.
        fn put(n: &mut Node, identity: Option<u64>, value: Option<&str>) -> Option<String> {
            if n.identity == identity {
                return std::mem::replace(&mut n.value, value.map(str::to_string));
            }
            let mut within = n.children.iter_mut();
            within.find_map(|child| put(child, identity, value))
        }
        let old = before.unwrap_or_default();
        let typed_in = |now: &str| {
            let at = |i: usize| now[..i].len() + now[i + text.len()..].len() == old.len();
            now == text
                || now.match_indices(text).any(|(i, _)| {
                    at(i) && old.starts_with(&now[..i]) && old.ends_with(&now[i + text.len()..])
                })
        };
        let Ok(seen) = self.get(r).cloned() else {
            return;
        };
        // A Return or a Tab does more than type: it can put the list in another order.
        if !self.wary || seen.identity.is_none() || text.chars().any(char::is_control) {
            return;
        }
        for held in seen.tells.held.iter().filter(|h| h.what == "row") {
            let at = &seen.place[..seen.place.len().saturating_sub(held.up)];
            let Some(now) = look(at).filter(|n| n.role == "row") else {
                continue;
            };
            let mut was = now.clone();
            let holds = put(&mut was, seen.identity, before);
            if !holds.is_some_and(|now| typed_in(&now)) || row_says(&was) != *held.says {
                continue;
            }
            let says: Arc<str> = row_says(&now).into();
            let list = at.split_last().and_then(|(_, list)| look(list));
            let mut alike = 0;
            let mut count = |n: &Node| {
                alike += usize::from(n.role == "row" && row_says(n) == *says);
                false
            };
            any(list.as_ref().map_or(&[], std::slice::from_ref), &mut count);
            if alike != 1 {
                continue;
            }
            for other in self.kept.values_mut().filter(|s| s.place.starts_with(at)) {
                let up = other.place.len() - at.len();
                for h in &mut other.tells.held {
                    if h.up == up && h.what == "row" && h.says == held.says {
                        h.says = says.clone();
                    }
                }
            }
        }
    }

    /// Whether others read as ref `r`'s element does, so that only the whole window says which
    /// one it is (`follow`).
    pub fn alike(&self, r: &str) -> bool {
        self.wary && self.get(r).is_ok_and(|seen| !seen.tells.sure)
    }

    /// The window was scrolled, or may have been. Which of several that read the same is which
    /// can't be told from then on: all that shows may read as it did.
    pub fn scrolled(&mut self) {
        if self.wary {
            for seen in self.kept.values_mut().filter(|s| !s.tells.sure) {
                seen.spent.get_or_insert_with(|| ALIKE.into());
            }
        }
    }

    fn sure(&self, seen: &Seen, doubt: Option<String>) -> Result<(), String> {
        match doubt {
            None => Ok(()),
            Some(why) => Err(self.may_not_be(seen, &why)),
        }
    }

    fn may_not_be(&self, seen: &Seen, why: &str) -> String {
        format!(
            "{} may not be the one you read. {why} Nothing was done. Read the elements again ({}) and use the ref it has now.",
            seen.describe(),
            self.tool
        )
    }

    /// Why nothing is done to ref `r`'s element; `why` it may be another, where that's known.
    pub fn doubted(&self, r: &str, why: &str) -> String {
        let why = if why.is_empty() { ALIKE } else { why };
        self.get(r)
            .map_or_else(|e| e, |seen| self.may_not_be(seen, why))
    }

    /// The element ref `r` names in `roots`, a fresh reading of the whole tree numbered by
    /// position: found at its place and proven the same (`prove`), among the same neighbours.
    pub fn find<'a>(&self, r: &str, roots: &'a [Node]) -> Result<(&Seen, &'a Node), String> {
        let seen = self.get(r)?;
        let now = at(roots, &seen.place);
        self.prove(r, now)?;
        let now = now.expect("proven to be there");
        if seen
            .around
            .is_some_and(|was| was != around(siblings(roots, &seen.place)))
        {
            return Err(format!(
                "What's around {} has changed since you read it, so it may not be the same one. Nothing was done. Read the elements again ({}) and use the ref it has now.",
                seen.describe(),
                self.tool
            ));
        }
        Ok((seen, now))
    }

    /// Whether the element ref `r` names is in `roots`, a fresh reading of the whole tree
    /// numbered by position: the one a new outline would give the same ref, wherever on the
    /// screen it is now (the same object where the platform can tell, else the same role and
    /// name at its place among the same neighbours). For waiting on an element to show or go:
    /// before acting on one, `find` also wants it where it was. `Err`: no such ref.
    pub fn has(&self, r: &str, roots: &[Node]) -> Result<bool, String> {
        let seen = self.get(r)?;
        Ok(match seen.identity {
            Some(identity) => any(roots, &mut |n| n.identity == Some(identity)),
            None => at(roots, &seen.place).is_some_and(|now| {
                now.role == seen.role
                    && steady(&now.name) == steady(&seen.name)
                    && seen.around == Some(around(siblings(roots, &seen.place)))
            }),
        })
    }
}

/// Whether an element that was at `was` and is at `is` has moved: its centre is off by more than
/// half its smaller side (at least 4 units, at most 24), so a click where it was could miss it.
fn moved(was: Frame, is: Frame) -> bool {
    let (ax, ay) = was.centre();
    let (bx, by) = is.centre();
    let allowed = (was.w.min(was.h).min(is.w.min(is.h)) / 2.0).clamp(4.0, 24.0);
    (ax - bx).abs() > allowed || (ay - by).abs() > allowed
}

/// `s` on one line, at most `max` characters.
pub fn clip(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut space = false;
    for c in s.trim().chars() {
        if c.is_whitespace() || c.is_control() {
            space = true;
            continue;
        }
        if space && !out.is_empty() {
            out.push(' ');
        }
        space = false;
        out.push(c);
    }
    if out.chars().count() > max {
        out = out.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(role: &str, name: &str) -> Node {
        Node {
            role: role.into(),
            name: name.into(),
            ..Node::default()
        }
    }

    fn framed(mut n: Node, x: f64, y: f64, w: f64, h: f64) -> Node {
        n.frame = Some(Frame { x, y, w, h });
        n
    }

    /// Something to act on.
    fn control(role: &str, name: &str, x: f64, y: f64, w: f64, h: f64) -> Node {
        let mut n = framed(node(role, name), x, y, w, h);
        n.acts = true;
        n.actions = vec![Action::Press];
        n
    }

    fn with(mut n: Node, children: Vec<Node>) -> Node {
        n.children = children;
        n
    }

    #[test]
    fn a_lists_empty_cells_and_rows_that_take_no_room_are_left_out() {
        // A sidebar as System Settings reads: each row a cell with a button in it, and between
        // groups a separator row of no height.
        let row = |name: &str, y: f64| {
            with(
                control("row", "", 0.0, y, 232.0, 32.0),
                vec![with(
                    framed(node("cell", ""), 10.0, y, 212.0, 32.0),
                    vec![control("button", name, 17.0, y + 4.0, 80.0, 24.0)],
                )],
            )
        };
        let separator = with(
            control("row", "", 0.0, 64.0, 232.0, 0.0),
            vec![framed(node("cell", ""), 10.0, 64.0, 212.0, 0.0)],
        );
        // A cell that says something, or can be acted on with something in it, stays.
        let named = framed(node("cell", "Total"), 0.0, 100.0, 80.0, 20.0);
        let card = with(
            control("cell", "", 0.0, 130.0, 80.0, 20.0),
            vec![framed(node("text", "Open"), 0.0, 130.0, 40.0, 20.0)],
        );
        let mut roots = vec![with(
            node("outline", "Sidebar"),
            vec![
                row("Wi-Fi", 0.0),
                row("Bluetooth", 32.0),
                separator,
                named,
                card,
            ],
        )];
        number(&mut roots);
        let mut refs = Refs::new("elements");
        let out = refs.outline(&roots, &View::default());
        assert_eq!(
            out.text,
            "- outline \"Sidebar\":
  - row [ref=e1] [frame=0,0,232,32]:
    - button \"Wi-Fi\" [ref=e2] [frame=17,4,80,24]
  - row [ref=e3] [frame=0,32,232,32]:
    - button \"Bluetooth\" [ref=e4] [frame=17,36,80,24]
  - cell \"Total\" [frame=0,100,80,20]
  - cell [ref=e5] [frame=0,130,80,20]: Open
"
        );
    }

    #[test]
    fn a_long_lists_rows_go_by_their_words_and_say_when_the_list_doesnt_show_them() {
        // A window 400 high whose list shows 100 of it: the second row is in the window's frame
        // but past the list's edge.
        let row = |name: &str, y: f64| {
            with(
                control("row", "", 0.0, y, 200.0, 20.0),
                vec![
                    with(
                        framed(node("cell", ""), 0.0, y, 100.0, 20.0),
                        vec![framed(node("text", name), 0.0, y, 100.0, 20.0)],
                    ),
                    with(
                        framed(node("cell", ""), 100.0, y, 100.0, 20.0),
                        vec![framed(node("text", "Capital"), 100.0, y, 100.0, 20.0)],
                    ),
                ],
            )
        };
        let mut roots = vec![with(
            framed(node("scroll area", ""), 0.0, 0.0, 200.0, 100.0),
            vec![with(
                node("table", "Cities"),
                vec![row("Oslo", 40.0), row("Reykjavik", 140.0)],
            )],
        )];
        number(&mut roots);
        let mut refs = Refs::new("elements").wary(true);
        let view = View {
            filter: Some("reykjavik"),
            ..View::default()
        };
        let out = refs.outline(&roots, &view);
        assert_eq!(
            out.text,
            "- row [ref=e1] [offscreen] [frame=0,140,200,20]: Reykjavik | Capital\n"
        );
        let within = refs.get("e1").unwrap().within.unwrap();
        assert!(!within.holds((100.0, 150.0)) && within.holds((100.0, 50.0)));
        // What's said about a list that the app doesn't say is only for the reader.
        roots[0].children[0].hint = Some("2 of 9 rows show".into());
        let out = refs.outline(&roots, &View::default());
        assert!(
            out.text.contains("table \"Cities\" (2 of 9 rows show):"),
            "{}",
            out.text
        );
        assert!(!has_text(&roots, "9 rows") && has_text(&roots, "Oslo"));
    }

    /// A sign-in window, as a platform would read it.
    fn sign_in() -> Vec<Node> {
        let mut email = control("text field", "Email", 20.0, 40.0, 200.0, 22.0);
        email.actions = vec![Action::Confirm];
        email.focused = true;
        email.value = Some("ada@example.com".into());
        let mut password = control("text field", "Password", 20.0, 70.0, 200.0, 22.0);
        password.actions = vec![];
        password.secure = true;
        let mut remember = control("checkbox", "Remember me", 20.0, 100.0, 120.0, 18.0);
        remember.checked = Some(Checked::No);
        let mut sign_in = control("button", "Sign in", 240.0, 130.0, 80.0, 24.0);
        sign_in.disabled = true;
        let mut more = control("button", "More", 20.0, 130.0, 60.0, 24.0);
        more.expanded = Some(false);
        more.actions = vec![Action::Press, Action::ShowMenu];
        let mut roots = vec![with(
            framed(node("window", "Sign in"), 0.0, 0.0, 400.0, 300.0),
            vec![
                framed(node("heading", "Welcome back"), 20.0, 10.0, 200.0, 20.0),
                // A group that says nothing: its children are shown in its place.
                with(node("group", ""), vec![email, password, remember]),
                with(
                    control("button", "Help", 340.0, 10.0, 40.0, 20.0),
                    // Its own label again, and a row that only holds words.
                    vec![node("text", "Help")],
                ),
                with(
                    framed(node("row", ""), 20.0, 160.0, 360.0, 20.0),
                    vec![node("text", "Signed out 2 minutes ago")],
                ),
                more,
                sign_in,
                node("group", ""),
            ],
        )];
        number(&mut roots);
        roots
    }

    #[test]
    fn the_outline_reads_like_the_window() {
        let mut refs = Refs::new("elements");
        let out = refs.outline(&sign_in(), &View::default());
        let expected = "\
- window \"Sign in\" [frame=0,0,400,300]:
  - heading \"Welcome back\" [frame=20,10,200,20]
  - text field \"Email\" [ref=e1] [focused] [actions=confirm] [frame=20,40,200,22]: ada@example.com
  - text field \"Password\" [ref=e2] [secure] [frame=20,70,200,22]
  - checkbox \"Remember me\" [ref=e3] [unchecked] [frame=20,100,120,18]
  - button \"Help\" [ref=e4] [frame=340,10,40,20]
  - row [frame=20,160,360,20]: Signed out 2 minutes ago
  - button \"More\" [ref=e5] [collapsed] [frame=20,130,60,24]
  - button \"Sign in\" [ref=e6] [disabled] [frame=240,130,80,24]
";
        assert_eq!(out.text, expected);
        assert_eq!((out.shown, out.more), (9, 0));
        assert_eq!(
            out.focused.as_deref(),
            Some("text field \"Email\" [ref=e1]")
        );
    }

    #[test]
    fn what_says_nothing_isnt_listed() {
        let card =
            |children: Vec<Node>| with(control("group", "", 0.0, 0.0, 100.0, 100.0), children);
        let mut repeats = control("button", "Wi-Fi, On", 0.0, 0.0, 100.0, 40.0);
        repeats.children = vec![node("text", "Wi-Fi"), node("text", "On"), node("image", "")];
        let mut search = control("search field", "Search", 0.0, 0.0, 100.0, 20.0);
        search.value = Some("Search".into());
        let roots = vec![
            // A clickable container is kept for what it holds; an empty one has nothing to say
            // what it is.
            card(vec![node("text", "Web Store")]),
            card(vec![]),
            // A control's label put together from its parts, a picture with no name, and a
            // field holding only its own name again.
            repeats,
            search,
            framed(node("image", ""), 0.0, 0.0, 10.0, 10.0),
            node("image", "Logo"),
        ];
        let out = Refs::new("elements").outline(&roots, &View::default());
        assert_eq!(
            out.text,
            "\
- group [ref=e1] [frame=0,0,100,100]: Web Store
- button \"Wi-Fi, On\" [ref=e2] [frame=0,0,100,40]
- search field \"Search\" [ref=e3] [frame=0,0,100,20]
- image \"Logo\"
"
        );
    }

    #[test]
    fn a_secure_fields_value_is_never_written() {
        let mut roots = sign_in();
        // Even if a platform did read it.
        roots[0].children[1].children[1].value = Some("hunter2".into());
        let out = Refs::new("elements").outline(&roots, &View::default());
        assert!(!out.text.contains("hunter2"), "{}", out.text);
        assert!(out.text.contains("\"Password\" [ref=e2] [secure]"));
    }

    #[test]
    fn frames_are_written_in_the_screenshots_pixels() {
        // A window 3136 points wide, pictured 1568 px wide: two points to a pixel.
        let roots = sign_in();
        let half = View {
            scale: 2.0,
            ..View::default()
        };
        let out = Refs::new("elements").outline(&roots, &half);
        assert!(
            out.text
                .contains("button \"Sign in\" [ref=e6] [disabled] [frame=120,65,40,12]"),
            "{}",
            out.text
        );
        // Working in front, the screenshot is of the whole screen: the window's own place on it
        // is added first.
        let on_screen = View {
            origin: (100.0, 50.0),
            ..View::default()
        };
        assert_eq!(
            on_screen.pixels(Frame {
                x: 240.0,
                y: 130.0,
                w: 80.0,
                h: 24.0
            }),
            (340, 180, 80, 24)
        );
        let both = View {
            origin: (100.0, 50.0),
            scale: 2.0,
            ..View::default()
        };
        assert_eq!(
            both.pixels(Frame {
                x: 240.0,
                y: 130.0,
                w: 80.0,
                h: 24.0
            }),
            (170, 90, 40, 12)
        );
        // An element scrolled out of what shows says so.
        let small = View {
            shows: Some(Frame {
                x: 0.0,
                y: 0.0,
                w: 400.0,
                h: 120.0,
            }),
            ..View::default()
        };
        let out = Refs::new("elements").outline(&roots, &small);
        assert!(
            out.text
                .contains("\"Sign in\" [ref=e6] [disabled] [offscreen] [frame=240,130,80,24]")
        );
        assert!(
            out.text
                .contains("\"Remember me\" [ref=e3] [unchecked] [frame=")
        );
    }

    #[test]
    fn an_element_keeps_its_ref_while_it_stays() {
        let mut refs = Refs::new("elements");
        let first = refs.outline(&sign_in(), &View::default());
        // The same window read again: every ref as it was.
        let again = refs.outline(&sign_in(), &View::default());
        assert_eq!(first.text, again.text);
        // A value changes (typing into a field): nothing about who is who.
        let mut roots = sign_in();
        roots[0].children[1].children[0].value = Some("grace@example.com".into());
        let typed = refs.outline(&roots, &View::default());
        assert!(
            typed.text.contains("\"Email\" [ref=e1]")
                && typed.text.contains("\"Sign in\" [ref=e6]")
        );
        // A control goes and one is new. With no identity to go by, an element is the same one
        // while it has its role and name, at its place, among the same neighbours: the fields,
        // whose group is as it was, keep their refs; the window's own controls, among other
        // neighbours now, are new elements with refs never used before.
        roots[0].children.remove(4);
        roots[0].children.push(control(
            "button",
            "Create account",
            20.0,
            200.0,
            120.0,
            24.0,
        ));
        number(&mut roots);
        let out = refs.outline(&roots, &View::default());
        assert!(out.text.contains("\"Email\" [ref=e1]"), "{}", out.text);
        assert!(out.text.contains("\"Remember me\" [ref=e3]"));
        assert!(out.text.contains("\"Help\" [ref=e7]"), "{}", out.text);
        assert!(out.text.contains("\"Sign in\" [ref=e8]"));
        assert!(out.text.contains("\"Create account\" [ref=e9]"));
        for old in ["[ref=e4]", "[ref=e5]", "[ref=e6]"] {
            assert!(!out.text.contains(old), "{old} names what was there before");
        }
        // The old refs are still refused for what they were, not passed on to what's there now.
        assert!(refs.find("e6", &roots).is_err() && refs.find("e8", &roots).is_ok());
        // A filtered listing gives the same refs as the full one.
        let filtered = refs.outline(
            &roots,
            &View {
                filter: Some("EMAIL"),
                ..View::default()
            },
        );
        assert_eq!(
            filtered.text,
            "- text field \"Email\" [ref=e1] [focused] [actions=confirm] [frame=20,40,200,22]: grace@example.com\n"
        );
    }

    #[test]
    fn with_an_identity_an_element_keeps_its_ref_wherever_it_goes() {
        let mut refs = Refs::new("elements");
        let mut roots = sign_in();
        roots[0].children[5].identity = Some(77);
        refs.outline(&roots, &View::default());
        // It moves down a place and is renamed; the platform says it's the same object.
        let mut moved = sign_in();
        moved[0].children.insert(0, node("heading", "New"));
        number(&mut moved);
        moved[0].children[6].identity = Some(77);
        moved[0].children[6].name = "Signing in…".into();
        let out = refs.outline(&moved, &View::default());
        assert!(
            out.text.contains("button \"Signing in…\" [ref=e6]"),
            "{}",
            out.text
        );
        // …and what the ref names is what was listed last.
        let seen = refs.get("e6").unwrap();
        assert_eq!(
            (seen.name.as_str(), seen.place.as_slice()),
            ("Signing in…", &[0, 6][..])
        );
        // Another object at its old place, looking just like it did: not the same.
        let mut twin = control("button", "Signing in…", 240.0, 130.0, 80.0, 24.0);
        twin.identity = Some(78);
        let err = refs.prove("e6", Some(&twin)).unwrap_err();
        assert!(err.contains("Another button \"Signing in…\""), "{err}");
    }

    /// A button with an identity, and beside or around it what says which one it is.
    fn delete(identity: u64) -> Node {
        let mut n = control("button", "Delete", 200.0, 0.0, 60.0, 20.0);
        n.identity = Some(identity);
        n
    }

    #[test]
    fn one_of_several_alike_goes_by_what_is_its_own_or_beside_it() {
        // A web page's list: each item is a group with a link that says which one it is, and its
        // buttons in a group of their own that says the same in each.
        let item = |name: &str, id: u64| {
            let edit = control("button", "Edit", 100.0, 0.0, 60.0, 20.0);
            with(
                node("group", ""),
                vec![
                    control("link", name, 0.0, 0.0, 90.0, 20.0),
                    with(node("group", ""), vec![edit, delete(id)]),
                ],
            )
        };
        let page = |items: Vec<Node>| {
            let mut roots = vec![with(node("window", "Drafts"), items)];
            number(&mut roots);
            roots
        };
        let grouped = page(vec![item("Ada", 1), item("Grace", 2)]);
        let next = page(vec![item("Grace", 1), item("Alan", 2)]);
        // The same with nothing but the order to tell whose is whose.
        let flat = |names: [&str; 2]| {
            page(vec![
                node("text", names[0]),
                delete(1),
                node("text", names[1]),
                delete(2),
            ])
        };
        for (was, now, says) in [
            (grouped, next, "Grace | Edit | Delete"),
            (flat(["Ada", "Grace"]), flat(["Grace", "Alan"]), "Grace | "),
        ] {
            let mut refs = Refs::new("elements").wary(true);
            let out = refs.outline(&was, &View::default());
            let first = out.text.lines().find(|l| l.contains("Delete")).unwrap();
            let r = &first[first.find("[ref=").unwrap()..first.find("] [frame").unwrap() + 1];
            let (seen, held) = (refs.get(r).unwrap(), refs.get(r).unwrap().held().to_vec());
            assert_eq!(held.len(), 1);
            let whole = |roots: &[Node]| {
                placed(roots, &seen.place[..seen.place.len() - held[0].up]).cloned()
            };
            // In place, as it was and then as it is.
            assert_eq!(refs.prove_held(r, &held[0], whole(&was).as_ref()), Ok(()));
            let err = refs.prove_held(r, &held[0], whole(&now).as_ref());
            assert!(err.unwrap_err().contains(says));
            // Read again, the same object gets another ref, and the old one is good no more.
            let again = refs.outline(&now, &View::default());
            assert!(!again.text.contains(r), "{}", again.text);
            assert!(refs.good(r).unwrap_err().contains("Nothing was done."));
            // One read twice with nothing changed keeps its ref.
            assert_eq!(refs.outline(&now, &View::default()).text, again.text);
        }
    }

    #[test]
    fn what_holds_an_element_is_all_that_tells_it_from_the_next() {
        fn wary(roots: &mut [Node]) -> (Refs, String) {
            number(roots);
            let mut refs = Refs::new("elements").wary(true);
            let said = refs.outline(roots, &View::default()).text;
            (refs, said)
        }
        fn follows(refs: &mut Refs, r: &str, roots: &mut [Node]) -> bool {
            number(roots);
            refs.follow(r, roots).is_ok_and(|n| n.is_some())
        }
        let icon = |id: u64| Node {
            identity: Some(id),
            ..control("button", "", 0.0, 0.0, 9.0, 9.0)
        };
        let words = |s: &str| node("text", s);
        let group = |inside: Vec<Node>| with(node("group", ""), inside);

        // Two buttons with no name in one row: they've changed places.
        let row = |a: u64, b: u64| {
            let inside = vec![words("Ann"), icon(a), icon(b)];
            vec![with(node("table", ""), vec![with(node("row", ""), inside)])]
        };
        let (mut refs, _) = wary(&mut row(1, 2));
        assert!(follows(&mut refs, "e1", &mut row(1, 2)));
        assert!(!follows(&mut refs, "e1", &mut row(2, 1)));

        // Which cell is empty says something too.
        let cells = |a: &str, b: &str| {
            let row = with(node("row", ""), vec![words(a), words(b), icon(1)]);
            vec![with(node("table", ""), vec![row])]
        };
        let (mut refs, _) = wary(&mut cells("", "Paid"));
        assert!(!follows(&mut refs, "e1", &mut cells("Paid", "")));

        // A row in a row is in both.
        let nested = |outer: &str| {
            let inner = with(node("row", ""), vec![words("Monday"), icon(1)]);
            let outer = with(node("row", ""), vec![words(outer), inner]);
            vec![with(node("outline", ""), vec![outer])]
        };
        let (mut refs, _) = wary(&mut nested("Work"));
        assert!(!follows(&mut refs, "e1", &mut nested("Home")));

        // The only one, on one card of several, as a list with no rows of its own has them.
        let cards = |name: &str| {
            let card = |s: &str, more: Vec<Node>| {
                let mut inside = vec![node("text", s)];
                inside.extend(more);
                with(node("group", ""), inside)
            };
            let all = vec![
                card("Ann", vec![]),
                card(name, vec![icon(1)]),
                card("Cy", vec![]),
            ];
            vec![with(node("window", "Docs"), all)]
        };
        let mut before = cards("Bob");
        let (refs, _) = wary(&mut before);
        let mut after = cards("Dee");
        number(&mut after);
        let held = refs.get("e1").unwrap().held().to_vec();
        assert!(!held.is_empty());
        let now = held.iter().any(|h| {
            let at = at(&after, &[0, 1, 1][..3 - h.up]);
            refs.prove_held("e1", h, at).is_err()
        });
        assert!(now);

        // Once one of several, held to what it was in, it still is when it's the only one left.
        let two = |a: &str, b: Option<&str>| {
            let mut all = vec![group(vec![words(a), icon(1)])];
            all.extend(b.map(|b| group(vec![words(b), icon(2)])));
            vec![with(node("window", "Docs"), all)]
        };
        let (mut refs, _) = wary(&mut two("Ann", Some("Bob")));
        let mut one = two("Ann", None);
        number(&mut one);
        assert!(
            refs.outline(&one, &View::default())
                .text
                .contains("[ref=e1]")
        );
        assert!(!refs.get("e1").unwrap().held().is_empty());

        // The same beside it as beside another, in another part of the window.
        let teams = |ids: [u64; 4]| {
            let team = |a: u64, b: u64| group(vec![words("Ann"), icon(a), words("Bob"), icon(b)]);
            let [a, b, c, d] = ids;
            vec![with(node("window", "Docs"), vec![team(a, b), team(c, d)])]
        };
        let (mut refs, _) = wary(&mut teams([1, 2, 3, 4]));
        assert!(!follows(&mut refs, "e1", &mut teams([3, 4, 1, 2])));

        // A reading that stopped early can't say that it's the only one.
        let far = |y: f64| {
            let mut only = icon(1);
            only.name = "Send".into();
            only.frame.as_mut().unwrap().y = y;
            vec![with(node("window", "Docs"), vec![only])]
        };
        for cut in [false, true] {
            let mut refs = Refs::new("elements").wary(true);
            for y in [0.0, 90.0] {
                let mut roots = far(y);
                number(&mut roots);
                refs.cut = cut;
                let said = refs.outline(&roots, &View::default()).text;
                assert_eq!(said.contains("[ref=e1]"), !cut || y == 0.0, "{said}");
            }
        }

        // An object that no longer says which it is isn't taken for it.
        let mut now = icon(1);
        now.identity = None;
        let (refs, _) = wary(&mut far(0.0));
        now.name = "Send".into();
        assert!(refs.prove("e1", Some(&now)).is_err());
    }

    #[test]
    fn an_only_ones_ref_outlives_what_changes_around_it_in_place() {
        // A calculator's display changes with every key; its keys stay where they are.
        let calculator = |shows: &str, down: f64| {
            let mut five = control("button", "5", 0.0, 100.0 + down, 40.0, 40.0);
            five.identity = Some(5);
            let mut roots = vec![with(
                node("window", "Calculator"),
                vec![
                    with(node("group", ""), vec![node("text", shows)]),
                    with(node("group", ""), vec![five]),
                ],
            )];
            number(&mut roots);
            roots
        };
        let mut refs = Refs::new("elements").wary(true);
        let refs = &mut refs;
        let mut read = |shows, down| {
            refs.outline(&calculator(shows, down), &View::default())
                .text
        };
        assert!(read("0", 0.0).contains("\"5\" [ref=e1]"));
        assert!(read("5", 0.0).contains("\"5\" [ref=e1]"));
        // Moved with the same said around it, and then with something else said.
        assert!(read("5", 60.0).contains("\"5\" [ref=e1]"));
        assert!(read("55", 0.0).contains("\"5\" [ref=e2]"));
    }

    #[test]
    fn a_running_clock_in_a_name_doesnt_change_the_element() {
        assert_eq!(steady("Working 21m 38s"), "Working 0m 0s");
        assert_eq!(
            steady("Ship it, 2 sub-agents at work, Working 1h 2m"),
            "Ship it, 2 sub-agents at work, Working 0h 0m"
        );
        assert_eq!(steady("On the Mac, 8m"), steady("On the Mac, 9m"));
        assert_eq!(steady("Running 3 min"), "Running 0 min");
        assert_eq!(steady("12 secs left"), "0 secs left");
        // Not a time: another element may differ by just this.
        for same in [
            "Item 2",
            "14",
            "7:00",
            "v0.4.67",
            "3 more",
            "5 stars",
            "H2s",
            "2 sub-agents",
        ] {
            assert_eq!(steady(same), same, "{same}");
        }
        assert!(matches!(steady("Settings"), Cow::Borrowed(_)));

        // A thread row whose label counts the seconds keeps its ref and can be acted on.
        let row = |elapsed: &str| {
            vec![with(
                node("list", ""),
                vec![
                    control(
                        "button",
                        &format!("Fix the build, Working {elapsed}"),
                        0.,
                        100.,
                        300.,
                        40.,
                    ),
                    control(
                        "button",
                        &format!("Write the docs, Working {elapsed}"),
                        0.,
                        140.,
                        300.,
                        40.,
                    ),
                    control("button", "Item 2", 0., 180., 300., 40.),
                ],
            )]
        };
        let mut refs = Refs::new("elements");
        let mut first = row("21m 38s");
        number(&mut first);
        let listed = refs.outline(&first, &View::default()).text;
        assert!(
            listed.contains("button \"Fix the build, Working 21m 38s\" [ref=e1]"),
            "{listed}"
        );
        let mut later = row("21m 44s");
        number(&mut later);
        let (seen, now) = refs
            .find("e1", &later)
            .expect("the same row, six seconds on");
        assert_eq!(seen.name, "Fix the build, Working 21m 38s");
        assert_eq!(now.name, "Fix the build, Working 21m 44s");
        assert!(refs.has("e1", &later).unwrap());
        let again = refs.outline(&later, &View::default()).text;
        assert!(again.contains("Working 21m 44s\" [ref=e1]"), "{again}");
        // A different row there is still refused, and so is a name that differs by a plain number.
        let mut other = row("21m 50s");
        other[0].children[0].name = "Ship the fix, Working 21m 50s".into();
        other[0].children[2].name = "Item 3".into();
        number(&mut other);
        assert!(refs.find("e1", &other).unwrap_err().contains("there's now"));
        assert!(refs.find("e3", &other).unwrap_err().contains("there's now"));
    }

    #[test]
    fn a_changed_element_is_refused() {
        let mut refs = Refs::new("elements");
        let roots = sign_in();
        refs.outline(&roots, &View::default());
        // As it was: found.
        let (seen, now) = refs.find("e3", &roots).unwrap();
        assert_eq!(seen.describe(), "checkbox \"Remember me\"");
        assert_eq!(now.frame.unwrap().centre(), (80.0, 109.0));
        // Refs are read however they're written.
        assert!(refs.find("[ref=e3]", &roots).is_ok() && refs.find(" ref=e3 ", &roots).is_ok());
        // One never given.
        let err = refs.find("e99", &roots).unwrap_err();
        assert!(
            err.contains("No element with ref \"e99\"") && err.contains("elements"),
            "{err}"
        );
        assert!(refs.find("save", &roots).is_err());

        let again = "Read the elements again (elements)";
        // Renamed.
        let mut renamed = roots.clone();
        renamed[0].children[1].children[2].name = "Stay signed in".into();
        let err = refs.find("e3", &renamed).unwrap_err();
        assert!(
            err.contains(
                "Where checkbox \"Remember me\" was there's now checkbox \"Stay signed in\""
            ) && err.contains(again),
            "{err}"
        );
        // Another role at its place.
        let mut other = roots.clone();
        other[0].children[1].children[2].role = "radio button".into();
        assert!(
            refs.find("e3", &other)
                .unwrap_err()
                .contains("there's now radio button")
        );
        // Gone, with what followed it.
        let mut gone = roots.clone();
        gone[0].children[1].children.truncate(2);
        let err = refs.find("e3", &gone).unwrap_err();
        assert!(
            err.contains("isn't where it was any more") && err.contains(again),
            "{err}"
        );
        // Moved: a row's height down.
        let mut lower = roots.clone();
        lower[0].children[1].children[2].frame.as_mut().unwrap().y += 30.0;
        assert!(
            refs.find("e3", &lower)
                .unwrap_err()
                .contains("has moved since you read it")
        );
        // A few points' shift is the same place.
        let mut nudged = roots.clone();
        nudged[0].children[1].children[2].frame.as_mut().unwrap().y += 3.0;
        assert!(refs.find("e3", &nudged).is_ok());
        // The same role, name, place and position, but a neighbour is another: a list that moved
        // up a row under a control that looks like every other row's.
        let mut shifted = roots.clone();
        shifted[0].children[1].children[0].name = "Phone".into();
        let err = refs.find("e3", &shifted).unwrap_err();
        assert!(
            err.contains("What's around checkbox \"Remember me\" has changed"),
            "{err}"
        );
        // A neighbour's value changing (typing into the field beside it) changes nothing.
        let mut typed = roots.clone();
        typed[0].children[1].children[0].value = Some("grace@example.com".into());
        assert!(refs.find("e3", &typed).is_ok());
        // After a fresh outline the ref names the element as it is now.
        refs.outline(&lower, &View::default());
        assert!(refs.find("e3", &lower).is_ok());
        assert!(refs.find("e3", &roots).unwrap_err().contains("has moved"));
    }

    #[test]
    fn refs_start_again_from_where_they_were_when_the_target_changes() {
        let mut refs = Refs::new("sim_elements");
        refs.outline(&sign_in(), &View::default());
        refs.clear();
        let err = refs.get("e3").unwrap_err();
        assert!(err.contains("sim_elements"), "{err}");
        // No old ref comes to name a new element.
        let out = refs.outline(&sign_in(), &View::default());
        assert!(out.text.contains("\"Email\" [ref=e7]"), "{}", out.text);
    }

    #[test]
    fn a_long_outline_is_capped_and_says_how_much_is_left() {
        let mut roots = vec![with(
            node("list", "Songs"),
            (0..40)
                .map(|i| {
                    control(
                        "button",
                        &format!("Song {i}"),
                        0.0,
                        i as f64 * 20.0,
                        100.0,
                        20.0,
                    )
                })
                .collect(),
        )];
        number(&mut roots);
        let mut refs = Refs::new("elements");
        let out = refs.outline(
            &roots,
            &View {
                max: 10,
                ..View::default()
            },
        );
        assert_eq!((out.shown, out.more), (10, 31));
        assert_eq!(out.text.lines().count(), 11);
        assert!(
            out.text.ends_with(
                "… (31 more not shown: raise max, or narrow it with filter or interactive_only.)\n"
            ),
            "{}",
            out.text
        );
        // Only what was shown has a ref.
        assert!(refs.get("e9").is_ok() && refs.get("e10").is_err());
        // A filter narrows it, flat, on role or name.
        let out = refs.outline(
            &roots,
            &View {
                filter: Some("song 3"),
                ..View::default()
            },
        );
        assert_eq!((out.shown, out.more), (11, 0));
        assert!(
            out.text.starts_with("- button \"Song 3\" [ref=e4]"),
            "{}",
            out.text
        );
        let out = refs.outline(
            &roots,
            &View {
                filter: Some("LIST"),
                ..View::default()
            },
        );
        assert_eq!(out.text, "- list \"Songs\"\n");
        // Only what can be acted on (and headings).
        let out = refs.outline(
            &sign_in(),
            &View {
                interactive_only: true,
                ..View::default()
            },
        );
        assert_eq!(out.shown, 7, "{}", out.text);
        assert!(out.text.starts_with("- heading \"Welcome back\""));
        assert!(!out.text.contains("window") && !out.text.contains("- row"));
        // What a control can do besides being pressed or asked for its menu is said.
        let mut stepper = control("stepper", "Copies", 0.0, 0.0, 20.0, 20.0);
        stepper.actions = vec![Action::ShowMenu, Action::Increment, Action::Decrement];
        let out = refs.outline(&[stepper], &View::default());
        assert!(
            out.text.contains("[actions=increment,decrement] [frame="),
            "{}",
            out.text
        );
        // Long names and values are cut, on one line.
        let mut long = control("text area", &"n".repeat(300), 0.0, 0.0, 10.0, 10.0);
        long.value = Some(format!("line one\nline\ttwo {}", "v".repeat(400)));
        let out = refs.outline(&[long], &View::default());
        assert_eq!(out.text.lines().count(), 1);
        assert!(out.text.contains(": line one line two vvv") && out.text.ends_with("…\n"));
        assert!(out.text.chars().count() < 120 + 200 + 80);
    }

    #[test]
    fn old_refs_are_forgotten_when_there_are_too_many() {
        let mut refs = Refs::new("elements");
        let page = |n: usize| -> Vec<Node> {
            let mut roots: Vec<Node> = (0..MOST)
                .map(|i| control("link", &format!("p{n} l{i}"), 0.0, 0.0, 10.0, 10.0))
                .collect();
            number(&mut roots);
            roots
        };
        let all = View {
            max: MOST,
            ..View::default()
        };
        for n in 0..6 {
            refs.outline(&page(n), &all);
        }
        assert!(refs.kept.len() <= KEPT_MAX, "{}", refs.kept.len());
        assert_eq!(refs.by_place.len(), refs.kept.len());
        // The first page's are gone, the last page's are all there.
        assert!(refs.get("e1").is_err());
        assert!(refs.find(&format!("e{}", 6 * MOST), &page(5)).is_ok());
    }

    #[test]
    fn text_and_elements_are_found_for_waiting() {
        let roots = sign_in();
        assert!(has_text(&roots, "signed out 2 MINUTES"));
        assert!(has_text(&roots, "ada@example"), "a value counts");
        assert!(!has_text(&roots, "hunter2") && !has_text(&roots, "Welcome home"));
        assert!(has_element(&roots, "sign in") && has_element(&roots, "Checkbox"));
        assert!(!has_element(&roots, "ada@example"), "a value isn't a name");
    }

    #[test]
    fn identifiers_are_written_and_found_where_a_platform_has_them() {
        let mut roots = sign_in();
        // An app's own names for its things: on a field, on the group that says nothing else
        // (so it's listed now), on a row's only words, and one that only repeats a name.
        roots[0]
            .children
            .insert(0, with(node("group", ""), vec![node("text", "Beta")]));
        number(&mut roots);
        let mut ids = Ids::default();
        ids.set(&[0, 2, 0], "login.email");
        ids.set(&[0, 2], "login.form");
        ids.set(&[0, 4, 0], "login.status");
        ids.set(&[0, 3], " Help ");
        ids.set(&[0, 0], "");
        let mut refs = Refs::new("elements");
        let out = refs.outline_with(&roots, &View::default(), &ids);
        let expected = "\
- window \"Sign in\" [frame=0,0,400,300]:
  - text \"Beta\"
  - heading \"Welcome back\" [frame=20,10,200,20]
  - group [id=login.form]:
    - text field \"Email\" [ref=e1] [id=login.email] [focused] [actions=confirm] [frame=20,40,200,22]: ada@example.com
    - text field \"Password\" [ref=e2] [secure] [frame=20,70,200,22]
    - checkbox \"Remember me\" [ref=e3] [unchecked] [frame=20,100,120,18]
  - button \"Help\" [ref=e4] [frame=340,10,40,20]
  - row [frame=20,160,360,20]:
    - text \"Signed out 2 minutes ago\" [id=login.status]
  - button \"More\" [ref=e5] [collapsed] [frame=20,130,60,24]
  - button \"Sign in\" [ref=e6] [disabled] [frame=240,130,80,24]
";
        assert_eq!(out.text, expected);
        // A filter finds an identifier as it finds a role or a name, and a wait's text does.
        let filtered = refs.outline_with(
            &roots,
            &View {
                filter: Some("LOGIN.E"),
                ..View::default()
            },
            &ids,
        );
        assert_eq!(
            filtered.text,
            "- text field \"Email\" [ref=e1] [id=login.email] [focused] [actions=confirm] [frame=20,40,200,22]: ada@example.com\n"
        );
        assert!(ids.has_text("Login.Status") && !ids.has_text("logout"));
        assert!(!has_text(&roots, "login.status"), "not a name or a value");
        assert_eq!(ids.of(&roots[0].children[2]), "login.form");
        assert_eq!(ids.of(&roots[0]), "");
        // Without them the same tree reads as it always did, with the same refs.
        let plain = refs.outline(&roots, &View::default());
        assert!(!plain.text.contains("[id=") && !plain.text.contains("- group"));
        assert!(
            plain
                .text
                .contains("  - text field \"Email\" [ref=e1] [focused]"),
            "{}",
            plain.text
        );
        assert!(
            plain
                .text
                .contains("  - row [frame=20,160,360,20]: Signed out 2 minutes ago\n")
        );
    }

    #[test]
    fn an_element_is_waited_on_by_its_ref_wherever_it_is() {
        let mut refs = Refs::new("elements");
        let mut roots = sign_in();
        roots[0].children[5].identity = Some(77);
        refs.outline(&roots, &View::default());
        // As read: both there, to act on and to wait for.
        assert_eq!(refs.has("e3", &roots), Ok(true));
        assert_eq!(refs.has("[ref=e6]", &roots), Ok(true));
        assert!(refs.has("e99", &roots).unwrap_err().contains("No element"));
        // Moved down the window: not to be acted on unseen, but it hasn't gone.
        let mut lower = roots.clone();
        lower[0].children[1].children[2].frame.as_mut().unwrap().y += 30.0;
        lower[0].children[5].frame.as_mut().unwrap().y += 30.0;
        assert!(refs.find("e3", &lower).is_err() && refs.find("e6", &lower).is_err());
        assert_eq!(refs.has("e3", &lower), Ok(true));
        assert_eq!(refs.has("e6", &lower), Ok(true));
        // The same object at another place in the tree is still it. One known only by its place
        // and neighbours is there while a new outline would give it the same ref: not at
        // another place, nor beside another neighbour.
        let mut shifted = roots.clone();
        shifted[0].children.insert(0, node("heading", "New"));
        number(&mut shifted);
        assert_eq!(refs.has("e6", &shifted), Ok(true));
        assert_eq!(refs.has("e3", &shifted), Ok(false));
        let mut renamed = roots.clone();
        renamed[0].children[1].children[0].name = "Phone".into();
        assert_eq!(refs.has("e3", &renamed), Ok(false));
        let out = refs.outline(&renamed, &View::default());
        assert!(
            out.text.contains("\"Remember me\" [ref=e9]") && out.text.contains("[ref=e6]"),
            "{}",
            out.text
        );
        // Gone.
        let mut gone = roots.clone();
        gone[0].children.truncate(1);
        assert_eq!(refs.has("e3", &gone), Ok(false));
        assert_eq!(refs.has("e6", &gone), Ok(false));
    }

    #[test]
    fn ios_types_read_in_plain_words() {
        for (kind, words) in [
            ("StaticText", "text"),
            ("Button", "button"),
            ("NavigationBar", "navigation bar"),
            ("CollectionView", "collection view"),
            ("SecureTextField", "text field"),
            ("ActivityIndicator", "activity indicator"),
            ("", "unknown"),
        ] {
            assert_eq!(role_words(kind), words);
        }
        assert_eq!(Checked::of(Some("1")), Some(Checked::Yes));
        assert_eq!(Checked::of(Some("0")), Some(Checked::No));
        assert_eq!(Checked::of(Some("50%")), None);
        assert_eq!(Checked::of(None), None);
    }

    #[test]
    fn actions_are_named_as_the_tool_takes_them() {
        for a in Action::ALL {
            assert_eq!(Action::parse(a.name()), Some(a));
        }
        assert_eq!(Action::parse("Show Menu"), Some(Action::ShowMenu));
        assert_eq!(Action::parse("show-menu"), Some(Action::ShowMenu));
        assert_eq!(Action::parse("delete"), None);
    }
}
