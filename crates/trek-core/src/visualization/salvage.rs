//! What a `trek-viz` block draws when the strict reader says no. Something always does.
//!
//! The ladder, top first: repair what is only presentation, draw the marks that can be drawn,
//! use another picture when the asked-for one can't hold the data, list any other JSON as its
//! own keys and values, and show what can't be read at all as plain text.
//!
//! The rule over all of it: a picture never misleads. No value is invented, rounded, moved or
//! guessed, a missing number is never drawn as zero, and whatever is left out is said in
//! `notes`, the quiet line under the picture.
//!
//! The web remote has the same code in `viz-read.js`, which the iPhone app runs too.
//! `fixtures/viz-broken.json` holds both to the same answers.

use super::lenient::{self, Node, Reading, trim};
use super::*;
use trek_i18n::{Said, said};

/// Most notes shown under one picture.
const MAX_NOTES: usize = 6;
const MAX_PLAIN_CHARS: usize = 2000;
const MAX_PLAIN_LINES: usize = 40;
/// Most marks, points, rows or events looked at: past it they're only counted.
const MAX_READ: usize = 2000;
const MAX_READ_COLUMNS: usize = 64;

use VisualizationContent as Content;

pub(super) struct Salvaged {
    pub visualization: Visualization,
    pub notes: Vec<Said>,
    pub whole: Vec<(String, String)>,
    pub as_asked: bool,
}

/// A key or a name as it's compared: "X Labels", "xLabels" and "x_labels" are one.
pub(super) fn squash(text: &str) -> String {
    trim(text)
        .chars()
        .filter(|c| !matches!(c, '_' | '-' | ' '))
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// A key the schema has, or one models write for it: what a block without its own braces may
/// begin with.
pub(super) fn is_known_key(key: &str) -> bool {
    KNOWN_KEYS.iter().any(|known| squash(known) == squash(key))
}

/// `name` under one of `aliases`, (as written, as meant).
fn alias(aliases: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    let name = squash(name);
    aliases
        .iter()
        .find(|(from, to)| squash(from) == name || squash(to) == name)
        .map(|(_, to)| *to)
}

/// `name`, squashed, only says how something should look.
fn is_style(name: &str) -> bool {
    STYLE.iter().any(|style| squash(style) == name)
        || name.ends_with("color")
        || name.ends_with("colour")
}

/// Keys that only say how something should look; Trek decides that, so nothing is missing.
const STYLE: &[&str] = &[
    "color",
    "colour",
    "colors",
    "colours",
    "tone",
    "background",
    "width",
    "height",
    "style",
    "class",
    "class_name",
    "font",
    "legend",
    "show_legend",
    "theme",
    "palette",
    "options",
    "config",
    "stroke",
    "fill",
    "radius",
    "id",
    "key",
    "index",
    "order",
    "align",
    "padding",
    "margin",
    "gap",
    "orientation",
    "direction",
    "version",
    "schema",
    "$schema",
    "variant",
];

const LABEL: &[&str] = &[
    "label", "name", "title", "x", "category", "text", "key", "id",
];
const VALUE: &[&str] = &[
    "value",
    "y",
    "weight",
    "size",
    "count",
    "amount",
    "total",
    "percent",
    "percentage",
    "v",
];
const TONE: &[&str] = &["tone", "color", "colour"];

struct Obj<'a> {
    members: Vec<(String, &'a str, &'a Node)>,
    used: Vec<bool>,
}

impl<'a> Obj<'a> {
    fn new(members: &'a [(String, Node)]) -> Self {
        let members: Vec<_> = members
            .iter()
            .filter(|(_, value)| *value != Node::Null)
            .map(|(key, value)| (squash(key), key.as_str(), value))
            .collect();
        let used = vec![false; members.len()];
        Self { members, used }
    }

    /// The member under the first of `names` there is. One that says the same again counts as
    /// read too; one that says something else is left for `unused`.
    fn take(&mut self, names: &[&str]) -> Option<&'a Node> {
        self.take_if(names, |_| true)
    }

    fn take_if(&mut self, names: &[&str], fits: impl Fn(&Node) -> bool) -> Option<&'a Node> {
        for name in names {
            let name = squash(name);
            let Some(at) = self
                .members
                .iter()
                .enumerate()
                .position(|(i, (key, _, value))| !self.used[i] && *key == name && fits(value))
            else {
                continue;
            };
            let found = self.members[at].2;
            self.used[at] = true;
            for (i, (key, _, value)) in self.members.iter().enumerate() {
                if *value == found && names.iter().any(|name| squash(name) == *key) {
                    self.used[i] = true;
                }
            }
            return Some(found);
        }
        None
    }

    fn has(&self, names: &[&str]) -> bool {
        names
            .iter()
            .any(|name| self.members.iter().any(|(key, _, _)| *key == squash(name)))
    }

    /// The members nothing read.
    fn rest(&self) -> impl Iterator<Item = (&'a str, &'a Node)> + '_ {
        self.members
            .iter()
            .zip(&self.used)
            .filter(|(_, used)| !**used)
            .map(|((_, key, value), _)| (*key, *value))
    }
}

/// A number someone dressed up, and what it was dressed in.
#[derive(Debug, Clone, PartialEq)]
struct Measure {
    value: f64,
    /// "$", "%", "ms", "$/mo": empty for a plain number.
    unit: String,
}

const CURRENCY: &[char] = &['$', '€', '£', '¥', '₹', '₩', '₦', '₺', '₽', '₫', '₱'];

/// `text` as one number and its unit, where that is all it says: "1,200", "$4.2M", "12%",
/// "340 ms". Anything looser ("~5", "3 of 5", "1,2") isn't a number to draw.
fn measure(text: &str) -> Option<Measure> {
    let mut rest = trim(text);
    let mut negative = false;
    let mut currency = String::new();
    // The sign and the currency, either first.
    for _ in 0..2 {
        if let Some(after) = rest.strip_prefix(['-', '\u{2212}']) {
            if negative {
                return None;
            }
            negative = true;
            rest = after;
        } else if let Some(after) = rest.strip_prefix('+') {
            rest = after;
        }
        if let Some(c) = rest.chars().next().filter(|c| CURRENCY.contains(c)) {
            if !currency.is_empty() {
                return None;
            }
            currency.push(c);
            rest = rest[c.len_utf8()..].trim_start_matches(lenient::is_space);
        }
    }
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let mut number = String::new();
    let n = digits(rest);
    number.push_str(&rest[..n]);
    rest = &rest[n..];
    if rest.starts_with(',') && n > 0 {
        if n > 3 {
            return None;
        }
        while let Some(group) = rest.strip_prefix(',') {
            if digits(group) != 3 {
                return None;
            }
            number.push_str(&group[..3]);
            rest = &group[3..];
        }
    }
    if let Some(fraction) = rest.strip_prefix('.') {
        let n = digits(fraction);
        if n == 0 {
            return None;
        }
        number.push('.');
        number.push_str(&fraction[..n]);
        rest = &fraction[n..];
    }
    if number.is_empty() {
        return None;
    }
    if number.starts_with('.') {
        number.insert(0, '0');
    }
    let mut exponent = 0i32;
    if let Some(power) = rest.strip_prefix(['e', 'E']) {
        let (sign, power) = match power.as_bytes().first() {
            Some(b'-') => (-1, &power[1..]),
            Some(b'+') => (1, &power[1..]),
            _ => (1, power),
        };
        let n = digits(power);
        if n > 3 {
            return None;
        }
        if n > 0 {
            exponent = sign * power[..n].parse::<i32>().ok()?;
            rest = &power[n..];
        }
    }
    rest = trim(rest);
    // Lowercase k and uppercase M/B only: "m" and "b" mean too many other things.
    const SCALES: &[(&str, i32)] = &[
        ("thousand", 3),
        ("million", 6),
        ("billion", 9),
        ("trillion", 12),
        ("bn", 9),
        ("k", 3),
        ("K", 3),
        ("M", 6),
        ("B", 9),
    ];
    for (word, power) in SCALES {
        if let Some(after) = rest.strip_prefix(word)
            && !after.starts_with(|c: char| c.is_alphanumeric())
        {
            exponent += power;
            rest = trim(after);
            break;
        }
    }
    if rest.chars().count() > 12 || rest.chars().any(|c| c.is_numeric() || c.is_control()) {
        return None;
    }
    let value: f64 = format!("{number}e{exponent}").parse().ok()?;
    if !value.is_finite() || value > MAX_ABS_VALUE {
        return None;
    }
    Some(Measure {
        value: if negative { -value } else { value },
        unit: format!("{currency}{rest}"),
    })
}

/// Units under the one name they're compared by.
fn same_unit(a: &str, b: &str) -> bool {
    const SAME: &[(&str, &str)] = &[
        ("percent", "%"),
        ("pct", "%"),
        ("percentage", "%"),
        ("usd", "$"),
        ("us$", "$"),
        ("dollars", "$"),
        ("eur", "€"),
        ("euros", "€"),
        ("gbp", "£"),
        ("pounds", "£"),
    ];
    let name = |unit: &str| {
        let unit = trim(unit).to_ascii_lowercase();
        SAME.iter()
            .find(|(from, _)| *from == unit)
            .map_or(unit, |(_, to)| (*to).to_string())
    };
    name(a) == name(b)
}

/// A value as it was written, to be drawn as a number or listed as text.
#[derive(Debug, Clone, Default)]
struct Given {
    text: Option<String>,
    number: Option<Measure>,
}

/// What units a set of values is in.
enum Units {
    /// One, or none.
    One(Option<String>),
    /// More than one: they can't share an axis.
    Mixed,
}

fn units<'g>(given: &Option<String>, values: impl Iterator<Item = &'g Given>) -> Units {
    let (mut worn, mut plain): (Option<&str>, bool) = (None, false);
    for measure in values.filter_map(|given| given.number.as_ref()) {
        if measure.unit.is_empty() {
            // Nothing is nothing in any unit.
            plain |= measure.value != 0.0;
        } else if let Some(worn) = worn {
            if !same_unit(worn, &measure.unit) {
                return Units::Mixed;
            }
        } else {
            worn = Some(&measure.unit);
        }
    }
    match (worn, given) {
        (Some(worn), Some(given)) if !same_unit(worn, given) => Units::Mixed,
        (_, Some(given)) => Units::One(Some(given.clone())),
        (Some(_), None) if plain => Units::Mixed,
        (worn, None) => Units::One(worn.map(str::to_string)),
    }
}

/// A label and its value: a bar, a part, an item, a tile.
struct Pair {
    label: String,
    value: Given,
    tone: Option<SemanticTone>,
}

#[derive(Default)]
struct Salvage {
    notes: Vec<Said>,
    whole: Vec<(String, String)>,
    /// Keys that were read by nothing, in order.
    unused: Vec<String>,
    /// Drawn as something other than what was asked for, or padded out.
    changed: bool,
}

fn brief(text: &str) -> String {
    let text = trim(text);
    if text.chars().count() > 40 {
        let cut: String = text.chars().take(39).collect();
        format!("{}…", cut.trim_end())
    } else {
        text.to_string()
    }
}

fn scalar(node: &Node) -> Option<String> {
    match node {
        Node::Null => None,
        Node::Bool(b) => Some(b.to_string()),
        Node::Number(_, raw) => Some(raw.clone()),
        Node::Text(text) => Some(trim(text).to_string()),
        Node::List(_) | Node::Object(_) => None,
    }
}

/// Any value as text: its own words, with nothing but punctuation added. `budget` bounds what
/// a deep one costs.
fn words(node: &Node, glue: &str, budget: &mut usize) -> String {
    if *budget == 0 {
        return String::new();
    }
    let text = match node {
        Node::List(items) => {
            let mut out: Vec<String> = Vec::new();
            for item in items {
                if *budget == 0 {
                    break;
                }
                let text = words(item, ", ", budget);
                if !text.is_empty() {
                    out.push(text);
                }
            }
            return out.join(glue);
        }
        Node::Object(members) => {
            let mut out: Vec<String> = Vec::new();
            for (key, value) in members {
                if *budget == 0 {
                    break;
                }
                let text = words(value, ", ", budget);
                if !text.is_empty() {
                    let own = ["label", "name", "text", "title", "value"];
                    if members.len() == 1 && own.contains(&squash(key).as_str()) {
                        out.push(text);
                    } else {
                        out.push(format!("{}: {text}", trim(key)));
                    }
                }
            }
            return out.join(", ");
        }
        _ => scalar(node).unwrap_or_default(),
    };
    *budget = budget.saturating_sub(text.chars().count() + 1);
    text
}

fn said(node: &Node) -> String {
    words(node, " ", &mut 4000)
}

fn is_list(node: &Node) -> bool {
    matches!(node, Node::List(_))
}

fn is_scalar(node: &Node) -> bool {
    !matches!(node, Node::List(_) | Node::Object(_))
}

fn is_nested(node: &Node) -> bool {
    !is_scalar(node)
}

/// A list's items; anything else is a list of itself.
fn items(node: &Node) -> &[Node] {
    match node {
        Node::List(items) => items,
        other => std::slice::from_ref(other),
    }
}

impl Salvage {
    fn note(&mut self, note: impl Into<Said>) {
        let note = note.into();
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }

    /// `text` fit for one line of at most `max` characters; the whole of a cut one is kept.
    fn fit(&mut self, text: &str, max: usize) -> String {
        let text: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let text = trim(&text);
        if text.chars().count() <= max {
            return text.to_string();
        }
        let cut: String = text.chars().take(max - 1).collect();
        let cut = format!("{}…", cut.trim_end_matches(lenient::is_space));
        if self.whole.len() < MAX_TABLE_CELLS {
            self.whole.push((cut.clone(), text.to_string()));
        }
        cut
    }

    fn line(&mut self, node: &Node) -> String {
        self.fit(&said(node), MAX_TEXT_CHARS)
    }

    fn short(&mut self, node: &Node) -> String {
        self.fit(&said(node), MAX_SHORT_CHARS)
    }

    /// `node` as text, None when it's blank.
    fn opt(&mut self, node: Option<&Node>, max: usize) -> Option<String> {
        let text = self.fit(&said(node?), max);
        (!text.is_empty()).then_some(text)
    }

    fn tone(&mut self, obj: &mut Obj) -> Option<SemanticTone> {
        let name = scalar(obj.take_if(
            TONE,
            |node| matches!(node, Node::Text(name) if tone_named(name).is_some()),
        )?)?;
        tone_named(&name)
    }

    /// Remember what `obj` said that nothing read.
    fn leave(&mut self, obj: &Obj) {
        for (key, value) in obj.rest() {
            let blank = match value {
                Node::Text(text) => trim(text).is_empty(),
                Node::List(items) => items.is_empty(),
                Node::Object(members) => members.is_empty(),
                Node::Bool(_) | Node::Null => true,
                Node::Number(..) => false,
            };
            let key = trim(key);
            if blank
                || self.unused.len() >= 64
                || is_style(&squash(key))
                || self.unused.iter().any(|seen| seen == key)
            {
                continue;
            }
            self.unused.push(key.to_string());
        }
    }

    fn given(&self, node: Option<&Node>, unit: Option<&Node>) -> Given {
        let Some(node) = node else {
            return Given::default();
        };
        let mut number = match node {
            Node::Number(value, _) if value.is_finite() && value.abs() <= MAX_ABS_VALUE => {
                Some(Measure {
                    value: *value,
                    unit: String::new(),
                })
            }
            Node::Text(text) => measure(text),
            _ => None,
        };
        let mut text = said(node);
        // A unit of the mark's own.
        if let Some(unit) = unit.and_then(scalar).filter(|unit| !unit.is_empty()) {
            match &mut number {
                Some(number) if number.unit.is_empty() => {
                    text = with_unit(&text, &unit);
                    number.unit = unit;
                }
                Some(number) if same_unit(&number.unit, &unit) => {}
                _ => text = with_unit(&text, &unit),
            }
        }
        Given {
            text: (!text.is_empty()).then_some(text),
            number,
        }
    }

    /// Say which of `marks` couldn't be drawn.
    fn missing(&mut self, what: &str, marks: &[&Pair]) {
        match marks {
            [] => {}
            [mark] if !mark.label.is_empty() => {
                let name = brief(&mark.label);
                match &mark.value.text {
                    Some(text) => self.note(said!(
                        "viz-note-not-a-number",
                        name = name,
                        text = brief(text)
                    )),
                    None => self.note(said!("viz-note-no-value", name = name)),
                }
            }
            _ => self.note(match what {
                "parts" => said!("viz-note-unusable-parts", count = marks.len()),
                "items" => said!("viz-note-unusable-items", count = marks.len()),
                _ => said!("viz-note-unusable-bars", count = marks.len()),
            }),
        }
    }

    fn showing(&mut self, shown: usize, of: usize, what: &str) {
        if shown < of {
            self.note(said!(
                "viz-note-showing",
                shown = shown,
                total = of,
                what = what
            ));
        }
    }

    /// Marks of a label and a value, however they're written: objects, `[label, value]` pairs,
    /// a map, or a list of values beside a list of labels.
    fn pairs(&mut self, obj: &mut Obj, names: &[&str]) -> Option<(Vec<Pair>, usize)> {
        let source = obj.take_if(names, is_nested)?;
        let mut pairs = Vec::new();
        let total;
        match source {
            Node::Object(members) if !looks_like_mark(members) => {
                total = members.len();
                for (key, value) in members.iter().take(MAX_READ) {
                    let label = self.fit(key, MAX_TEXT_CHARS);
                    let mut pair = Pair {
                        label,
                        value: Given::default(),
                        tone: None,
                    };
                    match value {
                        Node::Object(members) => {
                            let mut mark = Obj::new(members);
                            let value = mark.take_if(VALUE, is_scalar);
                            let unit = mark.take(&["unit", "units"]);
                            pair.value = self.given(value, unit);
                            pair.tone = self.tone(&mut mark);
                            self.leave(&mark);
                        }
                        value => pair.value = self.given(Some(value), None),
                    }
                    pairs.push(pair);
                }
            }
            _ => {
                let marks = items(source);
                total = marks.len();
                let labels = marks
                    .iter()
                    .all(is_scalar)
                    .then(|| {
                        obj.take_if(&["x_labels", "labels", "categories", "names", "x"], is_list)
                    })
                    .flatten();
                if marks.iter().all(is_scalar) && labels.is_none() {
                    return None;
                }
                let labels = labels.map(items).unwrap_or_default();
                for (i, mark) in marks.iter().take(MAX_READ).enumerate() {
                    let pair = match mark {
                        Node::Object(members) => {
                            let mut mark = Obj::new(members);
                            let label = mark
                                .take(LABEL)
                                .map(|label| self.line(label))
                                .unwrap_or_default();
                            let value = mark.take_if(VALUE, is_scalar);
                            let unit = mark.take(&["unit", "units"]);
                            let tone = self.tone(&mut mark);
                            self.leave(&mark);
                            Pair {
                                label,
                                value: self.given(value, unit),
                                tone,
                            }
                        }
                        Node::List(pair) => Pair {
                            label: pair.first().map(|l| self.line(l)).unwrap_or_default(),
                            value: self.given(pair.get(1), None),
                            tone: None,
                        },
                        value => Pair {
                            label: labels.get(i).map(|l| self.line(l)).unwrap_or_default(),
                            value: self.given(Some(value), None),
                            tone: None,
                        },
                    };
                    pairs.push(pair);
                }
                for label in labels.iter().skip(marks.len()).take(MAX_READ) {
                    pairs.push(Pair {
                        label: self.line(label),
                        value: Given::default(),
                        tone: None,
                    });
                }
            }
        }
        if pairs.iter().all(|pair| pair.value.text.is_none()) {
            return None;
        }
        let total = total.max(pairs.len());
        Some((pairs, total))
    }

    /// Pairs whose values can't share an axis, as they were written.
    fn listed(&mut self, pairs: Vec<Pair>, total: usize, heads: [Option<String>; 2]) -> Content {
        self.changed = true;
        self.showing(pairs.len().min(MAX_ROWS), total, "rows");
        let rows = pairs
            .into_iter()
            .take(MAX_ROWS)
            .map(|pair| {
                let value = pair.value.text.unwrap_or_default();
                let cells = vec![
                    TableCell::Text(pair.label),
                    TableCell::Text(self.fit(&value, MAX_TEXT_CHARS)),
                ];
                row(cells, pair.tone)
            })
            .collect();
        Content::Table {
            columns: heads.map(Option::unwrap_or_default).into(),
            rows,
        }
    }

    /// Bars, donut parts and treemap items.
    fn amounts(&mut self, obj: &mut Obj, kind: &str) -> Option<Content> {
        let heads = |s: &mut Self, obj: &mut Obj| {
            let x = obj.take_if(&["x_label", "x_axis", "x_title"], is_scalar);
            let y = obj.take_if(&["y_label", "y_axis", "y_title"], is_scalar);
            [s.opt(x, MAX_TEXT_CHARS), s.opt(y, MAX_TEXT_CHARS)]
        };
        // Bars given the way a line is: one series is bars, more are a table.
        if obj.has(&["series", "datasets"]) && !obj.has(&["bars"]) {
            let line = self.line_parts(obj)?;
            if line.series.len() > 1 || kind != "bar" {
                return Some(self.line_table(line));
            }
            let mut series = line.series;
            let (label, values, tone) = series.pop()?;
            let pairs = line
                .x_labels
                .into_iter()
                .zip(values)
                .map(|(label, value)| Pair { label, value, tone })
                .collect::<Vec<_>>();
            let total = pairs.len();
            let y = line.y_label.or((!label.is_empty()).then_some(label));
            return self.drawn_amounts(kind, pairs, total, [line.x_label, y], line.unit);
        }
        let names: &[&str] = match kind {
            "donut" => &[
                "parts", "part", "slices", "slice", "segments", "data", "bars", "items", "values",
            ],
            "treemap" => &[
                "items", "item", "data", "nodes", "parts", "bars", "values", "children",
            ],
            _ => &[
                "bars", "bar", "data", "items", "parts", "values", "columns", "series",
            ],
        };
        let (pairs, total) = self.pairs(obj, names)?;
        let heads = heads(self, obj);
        let unit = obj.take_if(&["unit", "units"], is_scalar);
        let unit = self.opt(unit, MAX_SHORT_CHARS);
        self.drawn_amounts(kind, pairs, total, heads, unit)
    }

    fn drawn_amounts(
        &mut self,
        kind: &str,
        pairs: Vec<Pair>,
        total: usize,
        heads: [Option<String>; 2],
        unit: Option<String>,
    ) -> Option<Content> {
        let usable = pairs.iter().filter(|p| p.value.number.is_some()).count();
        if usable * 2 < pairs.len() {
            return Some(self.listed(pairs, total, heads));
        }
        let unit = match units(&unit, pairs.iter().map(|pair| &pair.value)) {
            Units::One(unit) => unit.map(|unit| self.fit(&unit, MAX_SHORT_CHARS)),
            Units::Mixed => {
                self.note(said!("viz-note-listed-units"));
                return Some(self.listed(pairs, total, heads));
            }
        };
        let what = match kind {
            "donut" => "parts",
            "treemap" => "items",
            _ => "bars",
        };
        let (pairs, lost): (Vec<Pair>, Vec<Pair>) =
            pairs.into_iter().partition(|p| p.value.number.is_some());
        self.missing(what, &lost.iter().collect::<Vec<_>>());
        let value = |pair: &Pair| pair.value.number.as_ref().map_or(0.0, |n| n.value);
        let below = pairs.iter().any(|pair| value(pair) < 0.0);
        let nothing = pairs.iter().all(|pair| value(pair) == 0.0);
        let kind = match kind {
            "donut" if below || nothing || pairs.len() > MAX_PARTS => "bar",
            "treemap" if below || nothing => "bar",
            kind => kind,
        };
        let zeros: Vec<&Pair> = pairs.iter().filter(|pair| value(pair) == 0.0).collect();
        if kind == "treemap" && !zeros.is_empty() {
            match zeros.as_slice() {
                [zero] => self.note(said!("viz-note-zero", name = brief(&zero.label))),
                _ => self.note(said!("viz-note-zeros", count = zeros.len())),
            }
        }
        let shown: Vec<&Pair> = pairs
            .iter()
            .filter(|pair| kind != "treemap" || value(pair) != 0.0)
            .collect();
        let left = pairs.len() - shown.len() + lost.len();
        if shown.len() > MAX_MARKS || total > pairs.len() + lost.len() {
            self.showing(shown.len().min(MAX_MARKS), total - left, what);
        }
        let shown = shown.into_iter().take(MAX_MARKS);
        Some(match kind {
            "donut" => Content::Donut {
                parts: shown
                    .map(|pair| DonutPart {
                        label: pair.label.clone(),
                        value: value(pair),
                        tone: pair.tone,
                    })
                    .collect(),
                unit,
            },
            "treemap" => Content::Treemap {
                items: shown
                    .map(|pair| TreemapItem {
                        label: pair.label.clone(),
                        weight: value(pair),
                        tone: pair.tone,
                    })
                    .collect(),
                unit,
            },
            _ => {
                let bars = shown
                    .map(|pair| BarMark {
                        label: pair.label.clone(),
                        value: value(pair),
                        tone: pair.tone,
                    })
                    .collect();
                let [x_label, y_label] = heads;
                self.changed |= what != "bars";
                Content::Bar {
                    bars,
                    x_label,
                    y_label,
                    unit,
                }
            }
        })
    }

    fn stats(&mut self, obj: &mut Obj) -> Option<Content> {
        let source = obj.take_if(
            &[
                "tiles", "tile", "metrics", "cards", "kpis", "stats", "data", "items", "values",
                "parts", "bars",
            ],
            is_nested,
        )?;
        let mut tiles = Vec::new();
        let mut blank: Vec<String> = Vec::new();
        let mut given: Vec<(Option<&str>, &Node)> = Vec::new();
        match source {
            Node::Object(members) if !looks_like_mark(members) => {
                given.extend(
                    members
                        .iter()
                        .map(|(key, value)| (Some(key.as_str()), value)),
                );
            }
            source => given.extend(items(source).iter().map(|value| (None, value))),
        }
        let given: Vec<_> = given
            .into_iter()
            .filter(|(key, value)| key.is_some() || **value != Node::Null)
            .collect();
        for (key, value) in given.iter().take(MAX_TILES) {
            let mut tile = StatTile {
                label: key
                    .map(|key| self.fit(key, MAX_TEXT_CHARS))
                    .unwrap_or_default(),
                value: String::new(),
                delta: None,
                trend: None,
                tone: None,
            };
            match value {
                Node::Object(members) => {
                    let mut mark = Obj::new(members);
                    if key.is_none()
                        && let Some(label) = mark.take(LABEL)
                    {
                        tile.label = self.line(label);
                    }
                    let value = mark.take_if(VALUE, is_scalar);
                    let unit = mark.take_if(&["unit", "units"], is_scalar);
                    let text = self.given(value, unit).text.unwrap_or_default();
                    tile.value = self.fit(&text, MAX_SHORT_CHARS);
                    let delta = mark.take(&["delta", "change", "diff"]);
                    tile.delta = self.opt(delta, MAX_SHORT_CHARS);
                    if let Some(trend) = mark.take_if(
                        &["trend", "sparkline", "data", "history", "values"],
                        is_list,
                    ) {
                        tile.trend = self.trend(trend, &tile.label);
                    }
                    tile.tone = self.tone(&mut mark);
                    self.leave(&mark);
                }
                Node::List(pair) => {
                    tile.label = pair.first().map(|l| self.line(l)).unwrap_or_default();
                    tile.value = pair.get(1).map(|v| self.short(v)).unwrap_or_default();
                }
                value => tile.value = self.short(value),
            }
            if tile.value.is_empty() {
                blank.push(tile.label.clone());
                tile.value = "—".into();
            }
            tiles.push(tile);
        }
        if blank.len() == tiles.len() {
            return None;
        }
        match blank.as_slice() {
            [] => {}
            [label] if !label.is_empty() => {
                self.note(said!("viz-note-no-value", name = brief(label)));
            }
            more => self.note(said!("viz-note-figures-no-value", count = more.len())),
        }
        self.showing(tiles.len(), given.len(), "figures");
        Some(Content::Stats { tiles })
    }

    fn trend(&mut self, node: &Node, label: &str) -> Option<Vec<f64>> {
        let given: Vec<Given> = items(node)
            .iter()
            .take(MAX_READ)
            .map(|value| self.given(Some(value), None))
            .collect();
        let whole = given.len() >= 2
            && given.iter().all(|given| given.number.is_some())
            && matches!(units(&None, given.iter()), Units::One(_));
        let name = brief(label);
        if !whole {
            if !given.is_empty() {
                self.note(said!("viz-note-trend-not-drawn", name = name));
            }
            return None;
        }
        let values: Vec<f64> = given
            .iter()
            .filter_map(|given| given.number.as_ref().map(|n| n.value))
            .collect();
        if values.len() > MAX_TREND_POINTS {
            // The latest say where it is now.
            self.note(said!(
                "viz-note-trend-last",
                name = name,
                count = MAX_TREND_POINTS
            ));
            return Some(values[values.len() - MAX_TREND_POINTS..].to_vec());
        }
        Some(values)
    }

    fn cell(&mut self, node: &Node) -> TableCell {
        match node {
            Node::Number(value, _) if value.is_finite() && value.abs() <= MAX_ABS_VALUE => {
                TableCell::Number(*value)
            }
            Node::Object(members) => {
                let mut obj = Obj::new(members);
                match obj.take_if(&["text", "value", "label", "name"], is_scalar) {
                    Some(inner) => {
                        self.tone(&mut obj);
                        obj.take(&["unit", "units"]);
                        if obj.rest().next().is_none() {
                            return self.cell(inner);
                        }
                        TableCell::Text(self.line(node))
                    }
                    None => TableCell::Text(self.line(node)),
                }
            }
            Node::List(_) => {
                let text = words(node, ", ", &mut 4000);
                TableCell::Text(self.fit(&text, MAX_TEXT_CHARS))
            }
            _ => TableCell::Text(self.line(node)),
        }
    }

    /// A table's columns: each heading, and the names a row may have its cell under.
    fn columns(&mut self, node: &Node) -> Vec<(String, Vec<String>)> {
        let heads: Vec<&Node> = match node {
            // `{"Plan": "plan"}`: the headings are the keys.
            Node::Object(members) if !looks_like_mark(members) => {
                return members
                    .iter()
                    .take(MAX_READ_COLUMNS)
                    .map(|(key, value)| {
                        let names = scalar(value).map(|v| squash(&v));
                        (
                            self.fit(key, MAX_TEXT_CHARS),
                            [squash(key)].into_iter().chain(names).collect(),
                        )
                    })
                    .collect();
            }
            node => items(node).iter().collect(),
        };
        heads
            .into_iter()
            .take(MAX_READ_COLUMNS)
            .map(|head| {
                let names = match head {
                    Node::Object(members) => members
                        .iter()
                        .filter_map(|(_, value)| scalar(value))
                        .map(|name| squash(&name))
                        .collect(),
                    head => vec![squash(&said(head))],
                };
                (self.heading(head), names)
            })
            .collect()
    }

    /// A label that may come as an object of its own.
    fn heading(&mut self, node: &Node) -> String {
        let text = match node {
            Node::Object(members) => Obj::new(members)
                .take(&[
                    "label", "name", "title", "header", "text", "key", "id", "field",
                ])
                .map_or_else(|| said(node), said),
            node => said(node),
        };
        self.fit(&text, MAX_TEXT_CHARS)
    }

    fn headings(&mut self, node: &Node) -> Vec<String> {
        items(node)
            .iter()
            .take(MAX_READ)
            .map(|label| self.heading(label))
            .collect()
    }

    fn table(&mut self, obj: &mut Obj) -> Option<Content> {
        let heads = obj.take(&["columns", "headers", "column", "header", "cols", "head"]);
        let source = obj.take_if(
            &["rows", "row", "data", "items", "body", "values", "cells"],
            is_nested,
        )?;
        let mut columns = heads.map(|heads| self.columns(heads)).unwrap_or_default();
        let given = columns.len();
        let entries: Vec<(Option<&str>, &Node)> = match source {
            Node::Object(members) => members
                .iter()
                .map(|(key, row)| (Some(key.as_str()), row))
                .collect(),
            // One row, written without brackets of its own.
            Node::List(cells)
                if given > 1 && cells.len() == given && cells.iter().all(is_scalar) =>
            {
                vec![(None, source)]
            }
            source => items(source).iter().map(|row| (None, row)).collect(),
        };
        let entries: Vec<_> = entries
            .into_iter()
            .filter(|(_, row)| **row != Node::Null)
            .collect();
        let mut rows: Vec<(Vec<Option<Node>>, Option<SemanticTone>)> = Vec::new();
        for (label, entry) in entries.iter().take(MAX_READ) {
            let mut tone = None;
            let mut cells: Vec<Option<Node>> = label
                .map(|label| Some(Node::Text(label.to_string())))
                .into_iter()
                .collect();
            match entry {
                Node::List(list) => cells.extend(list.iter().cloned().map(Some)),
                Node::Object(members) => {
                    let mut row = Obj::new(members);
                    if let Some(list) = row.take_if(&["cells", "values", "data", "row"], is_list) {
                        tone = self.tone(&mut row);
                        cells.extend(
                            row.take_if(&["label", "name"], is_scalar)
                                .cloned()
                                .map(Some),
                        );
                        cells.extend(items(list).iter().cloned().map(Some));
                        self.leave(&row);
                    } else {
                        if !columns
                            .iter()
                            .any(|(head, _)| TONE.contains(&squash(head).as_str()))
                        {
                            tone = self.tone(&mut row);
                        }
                        self.named_cells(&row, &mut columns, &mut cells);
                    }
                }
                value => cells.push(Some((*value).clone())),
            }
            rows.push((cells, tone));
        }
        let widest = rows.iter().map(|(cells, _)| cells.len()).max()?;
        if given > 0 {
            match rows.iter().filter(|(cells, _)| cells.len() < given).count() {
                0 => {}
                n => self.note(said!("viz-note-short-rows", count = n)),
            }
            self.changed |= widest > given;
        }
        let total = widest.max(columns.len());
        if total == 0 {
            return None;
        }
        columns.resize(total.min(MAX_COLUMNS), Default::default());
        let n = columns.len();
        self.showing(n, total, "columns");
        let most = MAX_ROWS.min(MAX_TABLE_CELLS / n);
        self.showing(rows.len().min(most), entries.len(), "rows");
        let rows = rows
            .into_iter()
            .take(most)
            .map(|(cells, tone)| {
                let mut out: Vec<TableCell> = cells
                    .iter()
                    .take(n)
                    .map(|cell| self.cell(cell.as_ref().unwrap_or(&Node::Null)))
                    .collect();
                out.resize(n, TableCell::Text(String::new()));
                row(out, tone)
            })
            .collect();
        Some(Content::Table {
            columns: columns.into_iter().map(|(head, _)| head).collect(),
            rows,
        })
    }

    /// Put a row's cells under the columns they name; a name no column has becomes one.
    fn named_cells(
        &mut self,
        row: &Obj,
        columns: &mut Vec<(String, Vec<String>)>,
        cells: &mut Vec<Option<Node>>,
    ) {
        let first = cells.len();
        if columns.len() < first {
            columns.resize(first, Default::default());
        }
        let members: Vec<(&str, &Node)> = row.rest().take(MAX_READ_COLUMNS).collect();
        let at = |columns: &[(String, Vec<String>)], key: &str| {
            let key = squash(key);
            columns
                .iter()
                .skip(first)
                .position(|(_, names)| names.contains(&key))
                .map(|at| at + first)
        };
        if members.len() == columns.len() - first
            && members.iter().all(|(key, _)| at(columns, key).is_none())
        {
            // As many cells under other names: in the order written.
            cells.extend(members.into_iter().map(|(_, value)| Some(value.clone())));
            return;
        }
        cells.resize(columns.len(), None);
        for (key, value) in members {
            let at = at(columns, key).filter(|at| cells[*at].is_none());
            if at.is_none() && columns.len() >= MAX_READ_COLUMNS {
                continue;
            }
            let at = at.unwrap_or_else(|| {
                columns.push((self.fit(key, MAX_TEXT_CHARS), vec![squash(key)]));
                cells.push(None);
                columns.len() - 1
            });
            cells[at] = Some(value.clone());
        }
    }

    fn heatmap(&mut self, obj: &mut Obj) -> Option<Content> {
        let x = obj.take_if(&["x_labels", "columns", "x", "x_label", "labels"], |_| true);
        let y = obj.take_if(&["y_labels", "y", "y_label"], |_| true);
        let source = obj.take_if(
            &["values", "data", "rows", "matrix", "cells", "value"],
            is_nested,
        )?;
        let unit = obj.take_if(&["unit", "units"], is_scalar);
        let unit = self.opt(unit, MAX_SHORT_CHARS);
        let mut x_labels = x.map(|x| self.headings(x)).unwrap_or_default();
        let mut y_labels = y.map(|y| self.headings(y)).unwrap_or_default();
        let mut grid: Vec<Vec<Given>> = Vec::new();
        let mut named = Vec::new();
        let mut read = |s: &mut Self, label: Option<String>, node: &Node| {
            let mut cells = node;
            let mut label = label;
            if let Node::Object(members) = node {
                let mut row = Obj::new(members);
                let Some(list) = row.take_if(&["values", "data", "cells"], is_list) else {
                    return false;
                };
                label = row
                    .take(&["label", "name", "y", "title"])
                    .map(|l| s.line(l));
                s.leave(&row);
                cells = list;
            }
            named.extend(label);
            grid.push(
                items(cells)
                    .iter()
                    .take(MAX_READ_COLUMNS)
                    .map(|cell| s.given(Some(cell), None))
                    .collect(),
            );
            true
        };
        let rows = match source {
            Node::Object(members) if !looks_like_mark(members) => members
                .iter()
                .take(MAX_READ)
                .map(|(key, row)| (Some(key.clone()), row))
                .collect::<Vec<_>>(),
            source => items(source)
                .iter()
                .take(MAX_READ)
                .map(|row| (None, row))
                .collect(),
        };
        for (label, row) in rows {
            if !read(self, label, row) {
                return None;
            }
        }
        if y_labels.is_empty() && named.len() == grid.len() {
            y_labels = named
                .iter()
                .map(|label| self.fit(label, MAX_TEXT_CHARS))
                .collect();
        }
        let (w, h) = (x_labels.len(), y_labels.len());
        let fits = |grid: &[Vec<Given>], w: usize, h: usize| {
            grid.len() == h && grid.iter().all(|row| row.len() == w)
        };
        if w > 0 && h > 0 && !fits(&grid, w, h) {
            if fits(&grid, h, w) {
                // One row per x label: turned to one per y label.
                let mut turned = vec![Vec::with_capacity(w); h];
                for row in grid {
                    for (at, cell) in row.into_iter().enumerate() {
                        turned[at].push(cell);
                    }
                }
                grid = turned;
            } else if w > 1 && grid.len() == w * h && grid.iter().all(|row| row.len() == 1) {
                // A flat list, row by row.
                let flat: Vec<Given> = grid.into_iter().flatten().collect();
                grid = flat.chunks(w).map(<[Given]>::to_vec).collect();
            }
        }
        let w = grid.iter().map(Vec::len).max().unwrap_or(0).max(w);
        let h = grid.len().max(h);
        let cells = || grid.iter().flatten();
        let numbers = cells().filter(|cell| cell.number.is_some()).count();
        let texts = cells().filter(|cell| cell.text.is_some()).count();
        if texts == 0 {
            return None;
        }
        self.changed |= (w > x_labels.len() && !x_labels.is_empty()) || h > y_labels.len();
        x_labels.resize(w, String::new());
        y_labels.resize(h, String::new());
        let mixed = match units(&unit, cells()) {
            Units::One(unit) if numbers * 2 >= texts => Ok(unit),
            Units::One(_) => Err(false),
            Units::Mixed => Err(true),
        };
        let unit = match mixed {
            Ok(unit) => unit.map(|unit| self.fit(&unit, MAX_SHORT_CHARS)),
            Err(mixed) => {
                if mixed {
                    self.note(said!("viz-note-listed-units"));
                }
                let series = y_labels
                    .into_iter()
                    .enumerate()
                    .map(|(at, label)| (label, grid.get(at).cloned().unwrap_or_default(), None))
                    .collect();
                return Some(self.line_table(LineParts {
                    x_labels,
                    series,
                    ..LineParts::default()
                }));
            }
        };
        let across = w.min(MAX_HEAT_COLUMNS);
        let down = h.min(MAX_HEAT_CELLS / across);
        self.showing(across, w, "columns");
        self.showing(down, h, "rows");
        x_labels.truncate(across);
        y_labels.truncate(down);
        let values: Vec<Vec<Option<f64>>> = (0..down)
            .map(|y| {
                (0..across)
                    .map(|x| Some(grid.get(y)?.get(x)?.number.as_ref()?.value))
                    .collect()
            })
            .collect();
        match values
            .iter()
            .flatten()
            .filter(|cell| cell.is_none())
            .count()
        {
            0 => {}
            n if n == across * down => return None,
            n => self.note(said!("viz-note-cells-no-value", count = n)),
        }
        Some(Content::Heatmap {
            x_labels,
            y_labels,
            values,
            unit,
        })
    }

    /// Everything a line is drawn from, however the series are written.
    fn line_parts(&mut self, obj: &mut Obj) -> Option<LineParts> {
        let x = obj.take_if(
            &["x_labels", "labels", "categories", "x", "x_label"],
            is_list,
        );
        let mut line = LineParts {
            x_labels: x.map(|x| self.headings(x)).unwrap_or_default(),
            ..LineParts::default()
        };
        let node = obj.take(&["x_label", "x_axis", "x_title"]);
        line.x_label = self.opt(node, MAX_TEXT_CHARS);
        let node = obj.take(&["y_label", "y_axis", "y_title"]);
        line.y_label = self.opt(node, MAX_TEXT_CHARS);
        let node = obj.take_if(&["unit", "units"], is_scalar);
        line.unit = self.opt(node, MAX_SHORT_CHARS);
        let source = obj.take_if(
            &[
                "series", "datasets", "lines", "line", "data", "values", "points",
            ],
            is_nested,
        )?;
        const POINTS: &[&str] = &["values", "data", "points", "value", "y"];
        let mut given: Vec<(String, &[Node], Option<SemanticTone>)> = Vec::new();
        let columns: Vec<Node>;
        match source {
            Node::Object(members) if !looks_like_mark(members) && !has_list(members, POINTS) => {
                if members.iter().all(|(_, value)| is_list(value)) {
                    for (key, value) in members.iter().take(MAX_READ_COLUMNS) {
                        given.push((self.fit(key, MAX_TEXT_CHARS), items(value), None));
                    }
                } else {
                    // One line, as a map from each x label to its value.
                    let values = members.iter().map(|(key, value)| {
                        Node::List(vec![Node::Text(key.clone()), value.clone()])
                    });
                    columns = values.collect();
                    given.push((String::new(), &columns, None));
                }
            }
            source => {
                let list = items(source);
                let series = list.iter().all(|item| match item {
                    Node::Object(members) => has_list(members, POINTS),
                    Node::List(values) => {
                        values.len() == line.x_labels.len() && values.iter().all(is_scalar)
                    }
                    _ => false,
                });
                if !series {
                    given.push((String::new(), list, None));
                } else {
                    for item in list.iter().take(MAX_READ_COLUMNS) {
                        let Node::Object(members) = item else {
                            given.push((String::new(), items(item), None));
                            continue;
                        };
                        let mut mark = Obj::new(members);
                        let values = mark.take_if(POINTS, is_list).map(items).unwrap_or_default();
                        let label = mark.take(LABEL).map(|l| self.line(l)).unwrap_or_default();
                        let tone = self.tone(&mut mark);
                        self.leave(&mark);
                        given.push((label, values, tone));
                    }
                    self.showing(given.len(), list.len(), "lines");
                }
            }
        }
        let total = given.iter().map(|(_, values, _)| values.len()).max()?;
        self.showing(total.min(MAX_READ), total, "points");
        // Points that carry their own x.
        let placed = given
            .iter()
            .any(|(_, values, _)| values.iter().any(is_nested));
        if !placed {
            for (label, values, tone) in given {
                let values = values
                    .iter()
                    .take(MAX_READ)
                    .map(|value| self.given(Some(value), None))
                    .collect();
                line.series.push((label, values, tone));
            }
            return Some(line);
        }
        let one = given.len() == 1 && line.x_labels.is_empty();
        let mut crowded = 0;
        for (label, points, tone) in given {
            let mut values: Vec<Given> = Vec::new();
            for point in points.iter().take(MAX_READ) {
                let (x, value) = match point {
                    Node::Object(members) => {
                        let mut mark = Obj::new(members);
                        let x = mark.take(&[
                            "x", "label", "name", "date", "time", "month", "day", "week", "year",
                            "quarter", "category", "t",
                        ]);
                        let value = mark.take_if(VALUE, is_scalar)?;
                        self.leave(&mark);
                        (x, value)
                    }
                    Node::List(pair) => (pair.first(), pair.get(1)?),
                    _ => return None,
                };
                let x = x.map(|x| self.line(x)).unwrap_or_default();
                let value = self.given(Some(value), None);
                let at = if one {
                    None
                } else {
                    line.x_labels.iter().position(|label| *label == x)
                };
                let at = at.unwrap_or_else(|| {
                    line.x_labels.push(x);
                    line.x_labels.len() - 1
                });
                if values.len() <= at {
                    values.resize(at + 1, Given::default());
                }
                if values[at].text.is_some() {
                    crowded += 1;
                } else {
                    values[at] = value;
                }
            }
            line.series.push((label, values, tone));
        }
        match crowded {
            0 => {}
            n => self.note(said!("viz-note-points-share-place", count = n)),
        }
        if !one && x.is_none() {
            // Lines that start at different places: their axis in its own order, where it
            // has one.
            let n = line.x_labels.len();
            for (_, values, _) in &mut line.series {
                values.resize(n, Given::default());
            }
            if let Some(order) = order_of(&line.x_labels) {
                line.x_labels = order.iter().map(|&at| line.x_labels[at].clone()).collect();
                for (_, values, _) in &mut line.series {
                    *values = order.iter().map(|&at| values[at].clone()).collect();
                }
            }
        }
        Some(line)
    }

    fn draw_line(&mut self, obj: &mut Obj) -> Option<Content> {
        let area = obj.take_if(&["area", "filled"], |node| matches!(node, Node::Bool(_)));
        let area = area == Some(&Node::Bool(true));
        let mut line = self.line_parts(obj)?;
        let n = line.width();
        let cells = || line.series.iter().flat_map(|(_, values, _)| values);
        let numbers = cells().filter(|value| value.number.is_some()).count();
        let texts = cells().filter(|value| value.text.is_some()).count();
        if texts == 0 || n == 0 {
            return None;
        }
        if numbers * 2 < texts {
            return Some(self.line_table(line));
        }
        let Units::One(unit) = units(&line.unit, cells()) else {
            self.note(said!("viz-note-listed-units"));
            return Some(self.line_table(line));
        };
        let unit = unit.map(|unit| self.fit(&unit, MAX_SHORT_CHARS));
        let drawable = |values: &[Given]| values.iter().any(|value| value.number.is_some());
        let (series, empty): (Vec<_>, Vec<_>) = std::mem::take(&mut line.series)
            .into_iter()
            .partition(|(_, values, _)| drawable(values));
        match empty.as_slice() {
            [] => {}
            [(label, _, _)] if !label.is_empty() => {
                self.note(said!("viz-note-no-values", name = brief(label)));
            }
            more => self.note(said!("viz-note-lines-no-values", count = more.len())),
        }
        if n == 1 {
            // One point makes no line: its figures.
            self.changed = true;
            self.showing(series.len().min(MAX_TILES), series.len(), "figures");
            let x = line.x_labels.first().cloned().unwrap_or_default();
            let tiles = series
                .into_iter()
                .take(MAX_TILES)
                .map(|(label, values, tone)| {
                    let value = &values[0];
                    let text = value.text.clone().unwrap_or_default();
                    let text = match (&unit, &value.number) {
                        (Some(unit), Some(number)) if number.unit.is_empty() => {
                            with_unit(&text, unit)
                        }
                        _ => text,
                    };
                    let label = [label.as_str(), x.as_str()]
                        .into_iter()
                        .filter(|text| !text.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");
                    StatTile {
                        label: self.fit(&label, MAX_TEXT_CHARS),
                        value: self.fit(&text, MAX_SHORT_CHARS),
                        delta: None,
                        trend: None,
                        tone,
                    }
                })
                .collect();
            return Some(Content::Stats { tiles });
        }
        if n > line.x_labels.len() && !line.x_labels.is_empty() {
            match n - line.x_labels.len() {
                more => self.note(said!("viz-note-points-no-label", count = more)),
            }
        }
        self.changed |= n > line.x_labels.len();
        line.x_labels.resize(n, String::new());
        line.x_labels.truncate(MAX_LINE_POINTS);
        self.showing(n.min(MAX_LINE_POINTS), n, "points");
        let n = n.min(MAX_LINE_POINTS);
        self.showing(series.len().min(MAX_SERIES), series.len(), "lines");
        let series: Vec<LineSeries> = series
            .into_iter()
            .take(MAX_SERIES)
            .map(|(label, values, tone)| LineSeries {
                label,
                values: (0..n)
                    .map(|at| Some(values.get(at)?.number.as_ref()?.value))
                    .collect(),
                tone,
            })
            .collect();
        match series
            .iter()
            .flat_map(|line| &line.values)
            .filter(|value| value.is_none())
            .count()
        {
            0 => {}
            gaps => self.note(said!("viz-note-points-no-value", count = gaps)),
        }
        if series
            .iter()
            .all(|line| line.values.iter().all(Option::is_none))
        {
            return None;
        }
        Some(Content::Line {
            x_labels: line.x_labels,
            series,
            area,
            x_label: line.x_label,
            y_label: line.y_label,
            unit,
        })
    }

    /// Lines as the table behind them, each value as it was written.
    fn line_table(&mut self, mut line: LineParts) -> Content {
        self.changed = true;
        // What the values are of, which the axis would have said.
        if let Some(values) = line.y_label.take() {
            match line.series.as_mut_slice() {
                [(label, _, _)] if label.is_empty() => *label = values,
                _ => self.note(said!("viz-note-values", what = values)),
            }
        }
        let n = line.width();
        let across = line.series.len().min(MAX_COLUMNS - 1);
        self.showing(across + 1, line.series.len() + 1, "columns");
        let down = n.min(MAX_ROWS).min(MAX_TABLE_CELLS / (across + 1));
        self.showing(down, n, "rows");
        let mut columns = vec![line.x_label.unwrap_or_default()];
        columns.extend(line.series.iter().take(across).map(|(label, _, _)| {
            match (&line.unit, label.is_empty()) {
                (Some(unit), false) => format!("{label} ({unit})"),
                (Some(unit), true) => unit.clone(),
                (None, _) => label.clone(),
            }
        }));
        let columns = columns
            .iter()
            .map(|c| self.fit(c, MAX_TEXT_CHARS))
            .collect();
        let rows = (0..down)
            .map(|at| {
                let mut cells = vec![TableCell::Text(
                    line.x_labels.get(at).cloned().unwrap_or_default(),
                )];
                for (_, values, _) in line.series.iter().take(across) {
                    cells.push(match values.get(at) {
                        Some(Given {
                            number: Some(Measure { value, unit }),
                            ..
                        }) if unit.is_empty() => TableCell::Number(*value),
                        Some(Given {
                            text: Some(text), ..
                        }) => TableCell::Text(self.fit(text, MAX_TEXT_CHARS)),
                        _ => TableCell::Text(String::new()),
                    });
                }
                TableRow::Cells(cells)
            })
            .collect();
        Content::Table { columns, rows }
    }

    fn timeline(&mut self, obj: &mut Obj) -> Option<Content> {
        let source = obj.take_if(
            &[
                "events",
                "event",
                "phases",
                "milestones",
                "milestone",
                "tasks",
                "items",
                "data",
            ],
            is_nested,
        )?;
        let unit = obj.take_if(&["unit", "units"], is_scalar);
        let mut unit = self.opt(unit, MAX_SHORT_CHARS);
        struct Event {
            label: String,
            start: Option<Given>,
            end: Option<Given>,
            lane: Option<String>,
            tone: Option<SemanticTone>,
        }
        let mut events: Vec<Event> = Vec::new();
        let entries: Vec<(Option<&str>, &Node)> = match source {
            Node::Object(members) if !looks_like_mark(members) && !has_start(members) => members
                .iter()
                .map(|(key, value)| (Some(key.as_str()), value))
                .collect(),
            source => items(source).iter().map(|event| (None, event)).collect(),
        };
        let total = entries.len();
        for (key, entry) in entries.into_iter().take(MAX_READ) {
            let mut event = Event {
                label: key
                    .map(|key| self.fit(key, MAX_TEXT_CHARS))
                    .unwrap_or_default(),
                start: None,
                end: None,
                lane: None,
                tone: None,
            };
            let point = |s: &Self, node: Option<&Node>| {
                node.map(|node| s.given(Some(node), None))
                    .filter(|given| given.text.is_some())
            };
            match entry {
                Node::Object(members) => {
                    let mut mark = Obj::new(members);
                    if key.is_none() {
                        let label = mark.take(&[
                            "label",
                            "name",
                            "title",
                            "event",
                            "task",
                            "phase",
                            "milestone",
                            "text",
                        ]);
                        event.label = label.map(|l| self.line(l)).unwrap_or_default();
                    }
                    event.start = point(
                        self,
                        mark.take_if(
                            &[
                                "start",
                                "begin",
                                "from",
                                "date",
                                "time",
                                "at",
                                "when",
                                "start_date",
                                "day",
                            ],
                            is_scalar,
                        ),
                    );
                    event.end = point(
                        self,
                        mark.take_if(
                            &["end", "until", "through", "to", "finish", "end_date"],
                            is_scalar,
                        ),
                    );
                    if event.end.is_none()
                        && let Some(length) = mark.take_if(&["duration", "length"], is_scalar)
                    {
                        let length = self.given(Some(length), None);
                        event.end = after(event.start.as_ref(), &length);
                        if event.end.is_none() {
                            self.unused.push("duration".into());
                        }
                    }
                    let lane = mark.take(&["lane", "track", "swimlane", "group"]);
                    event.lane = self.opt(lane, MAX_SHORT_CHARS);
                    event.tone = self.tone(&mut mark);
                    self.leave(&mark);
                }
                Node::List(list) => {
                    let mut list = list.iter();
                    if key.is_none() {
                        event.label = list.next().map(|l| self.line(l)).unwrap_or_default();
                    }
                    event.start = point(self, list.next());
                    event.end = point(self, list.next());
                }
                value if key.is_some() => event.start = point(self, Some(value)),
                value => event.label = self.line(value),
            }
            events.push(event);
        }
        let (mut events, lost): (Vec<Event>, Vec<Event>) =
            events.into_iter().partition(|event| event.start.is_some());
        if events.is_empty() {
            return None;
        }
        match lost.as_slice() {
            [] => {}
            [event] if !event.label.is_empty() => {
                self.note(said!("viz-note-event-no-start", name = brief(&event.label)));
            }
            more => self.note(said!("viz-note-events-no-start", count = more.len())),
        }
        self.showing(events.len().min(MAX_EVENTS), total - lost.len(), "events");
        events.truncate(MAX_EVENTS);
        let mut lanes: Vec<&String> = Vec::new();
        for lane in events.iter().filter_map(|event| event.lane.as_ref()) {
            if !lanes.contains(&lane) {
                lanes.push(lane);
            }
        }
        if lanes.len() > MAX_LANES {
            self.note(said!("viz-note-lanes", count = lanes.len()));
            for event in &mut events {
                event.lane = None;
            }
        }
        let points = || {
            events
                .iter()
                .flat_map(|event| [event.start.as_ref(), event.end.as_ref()])
                .flatten()
        };
        let listed = |s: &mut Self, events: Vec<Event>, unit: Option<String>| {
            s.changed = true;
            let ends = events.iter().any(|event| event.end.is_some());
            let lanes = events.iter().any(|event| event.lane.is_some());
            let mut columns = vec!["Event", "Start"];
            columns.extend(ends.then_some("End"));
            columns.extend(lanes.then_some("Lane"));
            let mut text = |given: Option<&Given>| {
                let text = given
                    .and_then(|given| given.text.clone())
                    .unwrap_or_default();
                let text = match &unit {
                    Some(unit) if !text.is_empty() => with_unit(&text, unit),
                    _ => text,
                };
                TableCell::Text(s.fit(&text, MAX_TEXT_CHARS))
            };
            let rows = events
                .iter()
                .map(|event| {
                    let mut cells = vec![TableCell::Text(event.label.clone())];
                    cells.push(text(event.start.as_ref()));
                    if ends {
                        cells.push(text(event.end.as_ref()));
                    }
                    if lanes {
                        cells.push(TableCell::Text(event.lane.clone().unwrap_or_default()));
                    }
                    row(cells, event.tone)
                })
                .collect();
            Content::Table {
                columns: columns.into_iter().map(str::to_string).collect(),
                rows,
            }
        };
        let numeric = points().all(|given| given.number.is_some());
        let mut ticks: Vec<String> = Vec::new();
        let written = obj.take(&["ticks", "tick"]);
        match written {
            // A unit in the wrong field.
            Some(Node::Text(text)) if numeric && unit.is_none() => {
                unit = Some(self.fit(text, MAX_SHORT_CHARS)).filter(|unit| !unit.is_empty());
            }
            Some(Node::Text(text)) if unit.as_deref().is_some_and(|unit| same_unit(unit, text)) => {
            }
            Some(node) if is_list(node) => {
                for tick in items(node).iter().take(MAX_READ) {
                    let tick = self.heading(tick);
                    let tick = self.fit(&tick, MAX_SHORT_CHARS);
                    if !ticks.contains(&tick) {
                        ticks.push(tick);
                    }
                }
            }
            Some(_) => self.unused.push("ticks".into()),
            None => {}
        }
        let mut names: Vec<String> = Vec::new();
        for given in points() {
            let name = self.fit(given.text.as_deref().unwrap_or_default(), MAX_SHORT_CHARS);
            names.push(name);
        }
        let ordinal = !ticks.is_empty() && names.iter().any(|name| ticks.contains(name));
        if numeric && !ordinal {
            if !ticks.is_empty() {
                self.unused.push("ticks".into());
            }
            let Units::One(unit) = units(&unit, points()) else {
                self.note(said!("viz-note-listed-times"));
                return Some(listed(self, events, None));
            };
            let unit = unit.map(|unit| self.fit(&unit, MAX_SHORT_CHARS));
            let at = |given: &Given| given.number.as_ref().map(|number| number.value);
            let mut out = Vec::new();
            for event in events {
                let (start, end) = (
                    event.start.as_ref().and_then(at)?,
                    event.end.as_ref().and_then(at),
                );
                let (start, end) = self.in_order(&event.label, start, end);
                out.push(TimelineEvent {
                    label: event.label,
                    start: TimePoint::Number(start),
                    end: end.map(TimePoint::Number),
                    lane: event.lane,
                    tone: event.tone,
                });
            }
            return Some(Content::Timeline {
                events: out,
                ticks: None,
                unit,
            });
        }
        // Named places on an axis: the ticks', or the endpoints themselves in their order.
        let place = |ticks: &[String], name: &str| {
            ticks
                .iter()
                .position(|tick| tick == name)
                .or_else(|| ticks.iter().position(|tick| squash(tick) == squash(name)))
        };
        if ticks.is_empty() {
            for name in &names {
                if !ticks.contains(name) {
                    ticks.push(name.clone());
                }
            }
            if let Some(order) = order_of(&ticks) {
                let sorted: Vec<String> = order.iter().map(|&at| ticks[at].clone()).collect();
                // "Nov" to "Feb" crosses a year; its events say so by how they're written.
                let backwards = events.iter().any(|event| {
                    let mut at = |given: &Option<Given>| {
                        let name = given.as_ref()?.text.as_deref()?;
                        place(&sorted, &self.fit(name, MAX_SHORT_CHARS))
                    };
                    matches!((at(&event.start), at(&event.end)), (Some(start), Some(end)) if end < start)
                });
                if !backwards {
                    ticks = sorted;
                }
            }
        } else if names.iter().any(|name| place(&ticks, name).is_none()) {
            // Dates the axis left out still have their place on it.
            let mut all = ticks.clone();
            for name in &names {
                if place(&all, name).is_none() {
                    all.push(name.clone());
                }
            }
            if let Some(order) = order_of(&all) {
                ticks = order.iter().map(|&at| all[at].clone()).collect();
            }
        }
        let unplaced = |s: &mut Self| {
            if written.is_some() {
                s.unused.push("ticks".into());
            }
        };
        if ticks.len() > MAX_TICKS {
            unplaced(self);
            return Some(listed(self, events, unit));
        }
        let mut out = Vec::new();
        let mut off: Vec<(String, String)> = Vec::new();
        for event in &events {
            let name = |s: &mut Self, given: &Option<Given>| {
                let text = given.as_ref()?.text.as_deref()?;
                Some(s.fit(text, MAX_SHORT_CHARS))
            };
            let start = name(self, &event.start)?;
            let end = name(self, &event.end);
            let Some(from) = place(&ticks, &start) else {
                off.push((event.label.clone(), start));
                continue;
            };
            let to = match end {
                None => None,
                Some(end) => match place(&ticks, &end) {
                    Some(to) => Some(to),
                    None => {
                        off.push((event.label.clone(), end));
                        continue;
                    }
                },
            };
            let (from, to) = self.in_order(&event.label, from, to);
            out.push(TimelineEvent {
                label: event.label.clone(),
                start: TimePoint::Tick(ticks[from].clone()),
                end: to.map(|to| TimePoint::Tick(ticks[to].clone())),
                lane: event.lane.clone(),
                tone: event.tone,
            });
        }
        if out.len() * 2 < events.len() || out.is_empty() {
            unplaced(self);
            return Some(listed(self, events, unit));
        }
        match off.as_slice() {
            [] => {}
            [(label, name)] => self.note(said!(
                "viz-note-event-off-axis",
                name = brief(label),
                time = brief(name)
            )),
            more => self.note(said!("viz-note-events-off-axis", count = more.len())),
        }
        Some(Content::Timeline {
            events: out,
            ticks: Some(ticks),
            unit,
        })
    }

    /// An event's two ends, first one first.
    fn in_order<T: PartialOrd>(&mut self, label: &str, start: T, end: Option<T>) -> (T, Option<T>) {
        match end {
            Some(end) if end < start => {
                self.note(said!("viz-note-end-first", name = brief(label)));
                (end, Some(start))
            }
            end => (start, end),
        }
    }

    fn flow(&mut self, obj: &mut Obj) -> Option<Content> {
        struct Box_ {
            /// What arrows call it.
            name: String,
            node: FlowNode,
        }
        let nodes = obj.take_if(&["nodes", "node", "steps", "boxes", "states"], |node| {
            !matches!(node, Node::Number(..) | Node::Bool(_))
        });
        let edges = obj.take_if(
            &[
                "edges",
                "edge",
                "links",
                "connections",
                "arrows",
                "transitions",
            ],
            |node| !matches!(node, Node::Number(..) | Node::Bool(_)),
        );
        let mut boxes: Vec<Box_> = Vec::new();
        let mut add = |s: &mut Self, name: String, node: FlowNode| {
            if let Some(twin) = boxes.iter().find(|other| other.name == name) {
                if twin.node.label == node.label && twin.node.detail == node.detail {
                    return;
                }
                s.note(said!(
                    "viz-note-same-name",
                    name = brief(&name),
                    label = brief(&twin.node.label)
                ));
            }
            boxes.push(Box_ { name, node });
        };
        let blank = FlowNode {
            id: String::new(),
            label: String::new(),
            detail: None,
            tone: None,
            group: None,
        };
        let entries: Vec<(Option<&str>, &Node)> = match nodes {
            None => Vec::new(),
            Some(Node::Object(members))
                if !looks_like_mark(members) && !Obj::new(members).has(&["id"]) =>
            {
                members
                    .iter()
                    .map(|(key, value)| (Some(key.as_str()), value))
                    .collect()
            }
            Some(nodes) => items(nodes).iter().map(|node| (None, node)).collect(),
        };
        let mut listed = entries.len();
        for (key, entry) in entries.into_iter().take(MAX_READ) {
            let mut node = blank.clone();
            let mut name = key.map(|key| trim(key).to_string());
            match entry {
                Node::Object(members) => {
                    let mut mark = Obj::new(members);
                    name = name.or_else(|| mark.take_if(&["id", "key"], is_scalar).map(said));
                    let label = mark.take(&["label", "name", "title", "text"]);
                    node.label = label.map(|l| self.line(l)).unwrap_or_default();
                    let detail = mark.take(&["detail", "description", "subtitle", "summary"]);
                    node.detail = self.opt(detail, MAX_TEXT_CHARS);
                    let group = mark.take(&["group", "cluster", "lane"]);
                    node.group = self.opt(group, MAX_SHORT_CHARS);
                    node.tone = self.tone(&mut mark);
                    self.leave(&mark);
                }
                Node::Null => {
                    listed -= 1;
                    continue;
                }
                value => node.label = self.line(value),
            }
            if node.label.is_empty() {
                node.label = self.fit(name.as_deref().unwrap_or_default(), MAX_TEXT_CHARS);
            }
            add(self, name.unwrap_or_else(|| node.label.clone()), node);
        }
        // Arrows as (from, to, label), whatever they were written as.
        let mut arrows: Vec<(String, String, Option<String>)> = Vec::new();
        let mut loose: Vec<String> = Vec::new();
        let entries: Vec<(Option<&str>, &Node)> = match edges {
            None => Vec::new(),
            Some(Node::Object(members))
                if !Obj::new(members).has(&["from", "to", "source", "target"]) =>
            {
                members
                    .iter()
                    .map(|(key, value)| (Some(key.as_str()), value))
                    .collect()
            }
            Some(edges) => items(edges).iter().map(|edge| (None, edge)).collect(),
        };
        for (key, entry) in entries.into_iter().take(MAX_READ) {
            let (mut from, mut to, mut label) =
                (key.map(|k| trim(k).to_string()), Vec::new(), None);
            match entry {
                Node::Object(members) => {
                    let mut mark = Obj::new(members);
                    if key.is_none() {
                        from = mark.take(&["from", "source", "src", "start"]).map(said);
                    }
                    if let Some(node) = mark.take(&["to", "target", "dst", "dest", "end"]) {
                        to.extend(items(node).iter().map(said));
                    }
                    let text = mark.take(&["label", "text", "name", "title"]);
                    label = self.opt(text, MAX_SHORT_CHARS);
                    self.leave(&mark);
                }
                Node::List(list) if key.is_none() => {
                    from = list.first().map(said);
                    to.extend(list.get(1).map(said));
                    label = self.opt(list.get(2), MAX_SHORT_CHARS);
                }
                Node::Null => continue,
                value if key.is_some() => to.extend(items(value).iter().map(said)),
                value => {
                    // "a -> b -> c"
                    let text = said(value)
                        .replace("-->", "→")
                        .replace("->", "→")
                        .replace("=>", "→");
                    let ends: Vec<&str> = text.split('→').map(trim).collect();
                    for pair in ends.windows(2) {
                        arrows.push((pair[0].into(), pair[1].into(), None));
                    }
                    if ends.len() < 2 {
                        loose.push(text.clone());
                    }
                    continue;
                }
            }
            let from = from.unwrap_or_default();
            to.retain(|to| !to.is_empty());
            if from.is_empty() || to.is_empty() {
                let end = to.into_iter().next().unwrap_or(from);
                loose.push(end);
                continue;
            }
            for to in to {
                arrows.push((from.clone(), to, label.clone()));
            }
        }
        match loose.as_slice() {
            [] => {}
            [end] if !end.is_empty() => {
                self.note(said!("viz-note-arrow-one-end", name = brief(end)));
            }
            more => self.note(said!("viz-note-arrows-one-end", count = more.len())),
        }
        arrows.truncate(MAX_READ);
        let mut joined: Vec<(usize, usize, Option<String>)> = Vec::new();
        let mut lost = 0;
        for (from, to, label) in arrows {
            let mut find = |s: &mut Self, name: &str| {
                let name = trim(name);
                boxes
                    .iter()
                    .position(|b| b.name == name)
                    .or_else(|| boxes.iter().position(|b| b.node.label == name))
                    .unwrap_or_else(|| {
                        // It's named, so it's drawn.
                        listed += 1;
                        let mut node = blank.clone();
                        node.label = s.fit(name, MAX_TEXT_CHARS);
                        boxes.push(Box_ {
                            name: name.to_string(),
                            node,
                        });
                        boxes.len() - 1
                    })
            };
            let (from, to) = (find(self, &from), find(self, &to));
            if from == to {
                let name = brief(&boxes[from].node.label);
                self.note(said!("viz-note-to-itself", name = name));
                continue;
            }
            if from.max(to) >= MAX_FLOW_NODES {
                lost += 1;
                continue;
            }
            if let Some((_, _, said)) = joined.iter_mut().find(|(f, t, _)| (*f, *t) == (from, to)) {
                // The same arrow again: one arrow, with all that was said on it.
                match (&mut *said, label) {
                    (Some(said), Some(label)) if *said != label => {
                        *said = self.fit(&format!("{said}, {label}"), MAX_SHORT_CHARS);
                    }
                    (said @ None, label) => *said = label,
                    _ => {}
                }
                continue;
            }
            joined.push((from, to, label));
        }
        if boxes.is_empty() {
            return None;
        }
        self.showing(
            boxes.len().min(MAX_FLOW_NODES),
            listed.max(boxes.len()),
            "boxes",
        );
        let all = joined.len() + lost;
        joined.truncate(MAX_FLOW_EDGES);
        self.showing(joined.len(), all, "arrows");
        boxes.truncate(MAX_FLOW_NODES);
        // Ids are never shown: kept where they can be, made up where they can't.
        let mut ids: Vec<String> = Vec::new();
        for (at, b) in boxes.iter().enumerate() {
            let usable = !b.name.is_empty()
                && b.name.len() <= MAX_SHORT_CHARS
                && b.name
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
                && !ids.contains(&b.name);
            let mut id = if usable {
                b.name.clone()
            } else {
                format!("n{}", at + 1)
            };
            while !usable && (ids.contains(&id) || boxes.iter().any(|b| b.name == id)) {
                id.push('_');
            }
            ids.push(id);
        }
        let edges = joined
            .into_iter()
            .map(|(from, to, label)| FlowEdge {
                from: ids[from].clone(),
                to: ids[to].clone(),
                label,
            })
            .collect();
        let nodes = boxes
            .into_iter()
            .zip(ids)
            .map(|(b, id)| FlowNode { id, ..b.node })
            .collect();
        Some(Content::Flow { nodes, edges })
    }

    fn layers(&mut self, obj: &mut Obj) -> Option<Content> {
        let source = obj.take_if(
            &[
                "layers", "layer", "tiers", "stack", "levels", "items", "data",
            ],
            is_nested,
        )?;
        let entries: Vec<(Option<&str>, &Node)> = match source {
            Node::Object(members) if !looks_like_mark(members) => members
                .iter()
                .map(|(key, value)| (Some(key.as_str()), value))
                .collect(),
            source => items(source).iter().map(|layer| (None, layer)).collect(),
        };
        let entries: Vec<_> = entries
            .into_iter()
            .filter(|(key, entry)| key.is_some() || **entry != Node::Null)
            .collect();
        let mut layers = Vec::new();
        for (key, entry) in entries.iter().take(MAX_LAYERS) {
            let mut layer = Layer {
                label: key
                    .map(|key| self.fit(key, MAX_TEXT_CHARS))
                    .unwrap_or_default(),
                detail: None,
                items: Vec::new(),
                tone: None,
            };
            let mut inside = None;
            match entry {
                Node::Object(members) => {
                    let mut mark = Obj::new(members);
                    if key.is_none() {
                        let label = mark.take(&["label", "name", "title", "text", "layer"]);
                        layer.label = label.map(|l| self.line(l)).unwrap_or_default();
                    }
                    let detail = mark.take(&["detail", "description", "subtitle", "summary"]);
                    layer.detail = self.opt(detail, MAX_TEXT_CHARS);
                    inside = mark.take(&[
                        "items",
                        "item",
                        "contents",
                        "components",
                        "includes",
                        "children",
                        "parts",
                    ]);
                    layer.tone = self.tone(&mut mark);
                    self.leave(&mark);
                }
                Node::List(_) if key.is_some() => inside = Some(*entry),
                value if key.is_some() => layer.detail = self.opt(Some(value), MAX_TEXT_CHARS),
                value => layer.label = self.line(value),
            }
            if let Some(inside) = inside {
                let given: Vec<&Node> = items(inside)
                    .iter()
                    .filter(|item| **item != Node::Null)
                    .collect();
                for item in given.iter().take(MAX_LAYER_ITEMS) {
                    let text = self.heading(item);
                    layer.items.push(self.fit(&text, MAX_SHORT_CHARS));
                }
                if given.len() > MAX_LAYER_ITEMS {
                    self.note(said!(
                        "viz-note-showing-in",
                        shown = MAX_LAYER_ITEMS,
                        total = given.len(),
                        name = brief(&layer.label)
                    ));
                }
            }
            layers.push(layer);
        }
        self.showing(layers.len(), entries.len(), "layers");
        (!layers.is_empty()).then_some(Content::Layers { layers })
    }

    fn mockup(&mut self, obj: &mut Obj) -> Option<Content> {
        let mut mock = Mock::default();
        let mut nodes = Vec::new();
        let source = obj.take_if(
            &[
                "nodes", "node", "children", "root", "screen", "layout", "content", "items",
            ],
            |node| *node != Node::Bool(true),
        );
        match source {
            Some(source) => {
                for node in items(source) {
                    self.mock(node, 1, false, &mut mock, &mut nodes);
                }
            }
            None => return None,
        }
        if nodes.is_empty() {
            return None;
        }
        self.showing(mock.drawn, mock.drawn + mock.over, "pieces");
        if mock.flat {
            self.note(said!("viz-note-flat"));
        }
        Some(Content::Mockup { nodes })
    }

    /// Draw one node of a mockup into `out`: what it is, or the nearest thing that can hold
    /// what it says.
    fn mock(
        &mut self,
        node: &Node,
        depth: usize,
        framed: bool,
        mock: &mut Mock,
        out: &mut Vec<MockNode>,
    ) {
        use MockNodeKind as K;
        let leaf = |kind: K, text: Option<String>, value: Option<String>| MockNode {
            kind,
            text,
            value,
            tone: None,
            device: None,
            children: Vec::new(),
        };
        let push = |mock: &mut Mock, node: MockNode, out: &mut Vec<MockNode>| {
            if mock.drawn >= MAX_MARKS {
                mock.over += 1;
                return false;
            }
            mock.drawn += 1;
            out.push(node);
            true
        };
        let members = match node {
            Node::Object(members) => members,
            Node::List(nodes) => {
                for node in nodes {
                    self.mock(node, depth, framed, mock, out);
                }
                return;
            }
            Node::Null => return,
            node => {
                let text = self.line(node);
                push(mock, leaf(K::Text, Some(text), None), out);
                return;
            }
        };
        let mut obj = Obj::new(members);
        let written = obj.take_if(&["kind", "type"], is_scalar).map(said);
        let device = obj.take_if(&["device"], is_scalar).map(said);
        let children = obj
            .take_if(
                &[
                    "children", "child", "items", "nodes", "tabs", "rows", "options",
                ],
                is_nested,
            )
            .or_else(|| obj.take_if(&["content", "body"], is_nested));
        let text = obj.take_if(
            &[
                "text",
                "label",
                "name",
                "title",
                "body",
                "content",
                "placeholder",
            ],
            |node| !is_nested(node) || is_list(node),
        );
        let text = self.opt(text, MAX_TEXT_CHARS);
        let value = obj.take_if(
            &["value", "state", "checked", "active", "selected"],
            |node| !is_nested(node) || is_list(node),
        );
        let value = self.opt(value, MAX_TEXT_CHARS);
        let tone = self.tone(&mut obj);
        self.leave(&obj);
        let children: &[Node] = children.map(items).unwrap_or_default();
        let named = written.as_deref().and_then(mock_kind);
        // A frame's device said as its value is still its device, and not words to draw.
        let (value, device) = match value {
            Some(name)
                if device.is_none()
                    && named == Some(K::Frame)
                    && alias(MOCK_DEVICES, &name).is_some() =>
            {
                (None, Some(name))
            }
            value => (value, device),
        };
        let shape = device
            .as_deref()
            .or(written.as_deref())
            .and_then(|name| alias(MOCK_DEVICES, name));
        let kind = match named {
            Some(kind) => kind,
            None if device.is_some() || shape.is_some() => K::Frame,
            None if !children.is_empty() => K::Column,
            None if text.is_some() || value.is_some() => K::Text,
            // Something to look at that Trek has no drawing of: a place for it, by its name.
            None => {
                let Some(name) = written else { return };
                let name = self.fit(&name, MAX_TEXT_CHARS);
                push(mock, leaf(K::Image, Some(name), None), out);
                return;
            }
        };
        let kind = if kind == K::Frame && framed {
            K::Card
        } else {
            kind
        };
        let mut made = leaf(kind, text, value);
        made.tone = tone;
        if kind == K::Tabs {
            if let Some(text) = made.text.take() {
                push(mock, leaf(K::Text, Some(text), None), out);
            }
            let mut inside = Vec::new();
            for child in children.iter().take(MAX_TABS) {
                let (mut label, mut within) = (None, None);
                if let Node::Object(members) = child {
                    let mut tab = Obj::new(members);
                    label = tab
                        .take_if(&["text", "label", "name", "title"], is_scalar)
                        .map(said);
                    within = tab.take_if(&["children", "content", "nodes", "items"], is_nested);
                    if label.is_none() {
                        label = tab.take_if(&["value"], is_scalar).map(said);
                    }
                }
                let label = label.unwrap_or_else(|| {
                    if within.is_some() {
                        String::new()
                    } else {
                        said(child)
                    }
                });
                made.children
                    .push(leaf(K::Text, Some(self.fit(&label, MAX_TEXT_CHARS)), None));
                inside.extend(within);
            }
            self.showing(made.children.len(), children.len(), "tabs");
            if let Some(active) = made.value.take() {
                made.value = made
                    .children
                    .iter()
                    .filter_map(|tab| tab.text.clone())
                    .find(|tab| *tab == active || squash(tab) == squash(&active));
                if made.value.is_none() {
                    self.note(said!("viz-note-no-such-tab", name = brief(&active)));
                }
            }
            let n = made.children.len();
            if n > 0 {
                if mock.drawn + n + 1 > MAX_MARKS || depth >= MAX_MOCK_DEPTH {
                    mock.over += n + 1;
                } else {
                    mock.drawn += n + 1;
                    out.push(made);
                }
            }
            for node in inside {
                self.mock(node, depth, framed, mock, out);
            }
            return;
        }
        if kind.is_container() {
            let mut first: Vec<String> = Vec::new();
            if matches!(kind, K::Row | K::Column) {
                first.extend(made.text.take());
            }
            // Of a list of places, the one that's open. Anything else is words in the box.
            let open = made.value.take_if(|_| kind == K::Nav);
            first.extend(made.value.take());
            if kind == K::Frame {
                made.device = Some(match shape {
                    Some("phone") => MockDevice::Phone,
                    Some("browser") => MockDevice::Browser,
                    Some("tablet") => MockDevice::Tablet,
                    _ => MockDevice::Window,
                });
            }
            let bare = children.is_empty() && first.is_empty() && open.is_none();
            if depth >= MAX_MOCK_DEPTH && !bare {
                // Too deep for another box: what's in it, without it.
                mock.flat = true;
                for text in made.text.into_iter().chain(first).chain(open) {
                    push(mock, leaf(K::Text, Some(text), None), out);
                }
                for child in children {
                    self.mock(child, depth, framed, mock, out);
                }
                return;
            }
            let mut inside = Vec::new();
            let fits = mock.drawn < MAX_MARKS;
            mock.drawn += usize::from(fits);
            mock.over += usize::from(!fits);
            for text in first {
                push(mock, leaf(K::Text, Some(text), None), &mut inside);
            }
            for child in children {
                self.mock(
                    child,
                    depth + 1,
                    framed || kind == K::Frame,
                    mock,
                    &mut inside,
                );
            }
            if let Some(open) = open {
                made.value = inside
                    .iter()
                    .filter(|place| place.kind == K::Text)
                    .filter_map(|place| place.text.clone())
                    .find(|place| *place == open || squash(place) == squash(&open));
                if made.value.is_none() {
                    let mut words = Vec::new();
                    push(mock, leaf(K::Text, Some(open), None), &mut words);
                    inside.splice(0..0, words);
                }
            }
            made.children = inside;
            if fits {
                out.push(made);
            }
            return;
        }
        match kind {
            K::Text | K::Button | K::Badge | K::Input | K::Avatar => {
                if made.text.is_none() {
                    made.text = made.value.take();
                }
                made.text.get_or_insert_default();
                if kind == K::Avatar && made.value.take().is_some() {
                    self.unused.push("value".into());
                }
            }
            K::Metric => {
                made.text.get_or_insert_default();
                if made.value.is_none() {
                    let name = brief(made.text.as_deref().unwrap_or_default());
                    self.note(said!("viz-note-no-value", name = name));
                    made.value = Some("—".into());
                }
            }
            K::Toggle => {
                made.text.get_or_insert_default();
                if let Some(value) = made.value.take() {
                    made.value = match squash(&value).as_str() {
                        "on" | "true" | "yes" | "checked" | "1" | "enabled" => Some("on".into()),
                        "off" | "false" | "no" | "unchecked" | "0" | "disabled" => {
                            Some("off".into())
                        }
                        _ => {
                            let name = brief(made.text.as_deref().unwrap_or_default());
                            self.note(said!("viz-note-toggle", name = name, text = brief(&value)));
                            None
                        }
                    };
                }
            }
            K::Progress if made.value.as_deref().and_then(progress_fraction).is_none() => {
                // No share of a whole to fill: its words.
                let words: Vec<String> = [made.text.take(), made.value.take()]
                    .into_iter()
                    .flatten()
                    .collect();
                self.note(said!("viz-note-progress"));
                made.kind = K::Text;
                made.text = Some(self.fit(&words.join(": "), MAX_TEXT_CHARS));
            }
            K::Image => {
                if let Some(value) = made.value.take() {
                    made.value = IMAGE_SHAPES
                        .iter()
                        .find(|shape| **shape == squash(&value))
                        .map(|shape| (*shape).to_string());
                    if made.value.is_none() {
                        self.note(said!("viz-note-placeholders"));
                    }
                }
            }
            K::Divider => {
                let said = [made.text.take(), made.value.take()];
                push(mock, made, out);
                for text in said.into_iter().flatten() {
                    push(mock, leaf(K::Text, Some(text), None), out);
                }
                made = match children {
                    [] => return,
                    _ => leaf(K::Divider, None, None),
                };
                for child in children {
                    self.mock(child, depth, framed, mock, out);
                }
                drop(made);
                return;
            }
            _ => {}
        }
        push(mock, made, out);
        // A leaf holds nothing: what was put in it comes after it.
        for child in children {
            self.mock(child, depth, framed, mock, out);
        }
    }

    /// Any other JSON: a table of its own keys and values.
    fn outline(&mut self, members: &[(String, &Node)]) -> Option<Content> {
        self.changed = true;
        let objects = |node: &Node| {
            matches!(node, Node::List(list) if !list.is_empty()
                && list.iter().all(|item| matches!(item, Node::Object(_) | Node::List(_))))
        };
        let lists: Vec<&(String, &Node)> =
            members.iter().filter(|(_, node)| objects(node)).collect();
        let plain: Vec<&(String, &Node)> =
            members.iter().filter(|(_, node)| !objects(node)).collect();
        // One list of records is a table, with what else there is said beside it.
        if let [(_, records)] = lists.as_slice()
            && plain.len() <= 3
            && plain
                .iter()
                .all(|(_, node)| is_scalar(node) && said(node).chars().count() <= MAX_SHORT_CHARS)
        {
            let rows = [("rows".to_string(), (*records).clone())];
            let unused = std::mem::take(&mut self.unused);
            let table = self.table(&mut Obj::new(&rows));
            self.unused = unused;
            if table.is_some() {
                for (key, node) in plain {
                    let text = said(node);
                    if !text.is_empty() {
                        self.note(format!("{}: {text}", trim(key)));
                    }
                }
                return table;
            }
        }
        // Records under names of their own.
        if members.len() > 1
            && members.iter().all(|(_, node)| {
                matches!(node, Node::Object(inner) if !inner.is_empty()
                    && inner.iter().all(|(_, value)| is_scalar(value)))
            })
        {
            let records = members
                .iter()
                .map(|(key, node)| (key.clone(), (*node).clone()))
                .collect();
            let rows = [("rows".to_string(), Node::Object(records))];
            let unused = std::mem::take(&mut self.unused);
            let table = self.table(&mut Obj::new(&rows));
            self.unused = unused;
            if table.is_some() {
                return table;
            }
        }
        let mut rows: Vec<(String, String)> = Vec::new();
        let mut total = 0;
        for (key, node) in members {
            entries(trim(key).to_string(), node, 0, &mut rows, &mut total);
        }
        if rows.iter().all(|(_, value)| value.is_empty()) {
            return None;
        }
        self.showing(rows.len(), total, "entries");
        // Values with no names of their own take one column.
        let named = rows.iter().any(|(key, _)| !key.is_empty());
        let rows = rows
            .into_iter()
            .map(|(key, value)| {
                let value = if value.is_empty() {
                    "none".into()
                } else {
                    value
                };
                let cells = named.then_some(key).into_iter().chain([value]);
                TableRow::Cells(
                    cells
                        .map(|cell| TableCell::Text(self.fit(&cell, MAX_TEXT_CHARS)))
                        .collect(),
                )
            })
            .collect();
        Some(Content::Table {
            columns: vec![String::new(); if named { 2 } else { 1 }],
            rows,
        })
    }

    fn plain(&mut self, text: &str) -> Content {
        self.changed = true;
        let text: String = trim(text)
            .chars()
            .take(MAX_PLAIN_CHARS + 1)
            .map(|c| if c.is_control() && c != '\n' { ' ' } else { c })
            .collect();
        let lines: Vec<&str> = text.split('\n').collect();
        let mut out = lines[..lines.len().min(MAX_PLAIN_LINES)].join("\n");
        if lines.len() > MAX_PLAIN_LINES || out.chars().count() > MAX_PLAIN_CHARS {
            out = out.chars().take(MAX_PLAIN_CHARS).collect();
            self.note(said!("viz-note-beginning"));
        }
        Content::Plain { text: out }
    }

    fn build(&mut self, kind: &str, obj: &mut Obj) -> Option<Content> {
        match kind {
            "bar" | "donut" | "treemap" => self.amounts(obj, kind),
            "line" => self.draw_line(obj),
            "stats" => self.stats(obj),
            "table" => self.table(obj),
            "heatmap" => self.heatmap(obj),
            "timeline" => self.timeline(obj),
            "flow" => self.flow(obj),
            "layers" => self.layers(obj),
            "mockup" => self.mockup(obj),
            _ => None,
        }
    }
}

#[derive(Default)]
struct Mock {
    drawn: usize,
    over: usize,
    flat: bool,
}

/// A line as written: its label, its values, its tone.
type Series = (String, Vec<Given>, Option<SemanticTone>);

#[derive(Default)]
struct LineParts {
    x_labels: Vec<String>,
    series: Vec<Series>,
    x_label: Option<String>,
    y_label: Option<String>,
    unit: Option<String>,
}

impl LineParts {
    fn width(&self) -> usize {
        let longest = self.series.iter().map(|(_, values, _)| values.len()).max();
        longest.unwrap_or(0).max(self.x_labels.len())
    }
}

fn row(cells: Vec<TableCell>, tone: Option<SemanticTone>) -> TableRow {
    match tone {
        Some(_) => TableRow::Toned(TonedRow { cells, tone }),
        None => TableRow::Cells(cells),
    }
}

/// "12" and "ms" as they're read: "12 ms", "$12", "12%".
fn with_unit(text: &str, unit: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    match unit {
        "%" => format!("{text}%"),
        "$" | "€" | "£" | "¥" => match text.strip_prefix('-') {
            Some(rest) => format!("-{unit}{rest}"),
            None => format!("{unit}{text}"),
        },
        _ => format!("{text} {unit}"),
    }
}

/// An object that is one mark rather than a map of them: it names its label or its value.
fn looks_like_mark(members: &[(String, Node)]) -> bool {
    let has = |names: &[&str]| {
        members
            .iter()
            .any(|(key, _)| names.iter().any(|name| squash(name) == squash(key)))
    };
    has(&["label", "name", "title"])
        || (has(&["value", "weight", "values", "cells"]) && members.len() <= 4)
}

fn has_list(members: &[(String, Node)], names: &[&str]) -> bool {
    members
        .iter()
        .any(|(key, value)| is_list(value) && names.iter().any(|name| squash(name) == squash(key)))
}

fn has_start(members: &[(String, Node)]) -> bool {
    Obj::new(members).has(&["start", "begin", "from", "date", "time"])
}

/// `start` and a length of the same unit.
fn after(start: Option<&Given>, length: &Given) -> Option<Given> {
    let (start, length) = (start?.number.as_ref()?, length.number.as_ref()?);
    let unit = if start.unit.is_empty()
        || length.unit.is_empty()
        || same_unit(&start.unit, &length.unit)
    {
        start.unit.clone()
    } else {
        return None;
    };
    let value = start.value + length.value;
    Some(Given {
        text: Some(with_unit(&value.to_string(), &unit)),
        number: Some(Measure { value, unit }),
    })
}

/// The order labels have of their own: all numbers, all dates, all months, all weekdays, all
/// quarters. None when they have none.
fn order_of(labels: &[String]) -> Option<Vec<usize>> {
    let ranks: Vec<(u8, f64)> = labels
        .iter()
        .map(|label| {
            time_rank(label)
                .map(|(class, rank)| (class, rank as f64))
                .or_else(|| {
                    measure(label)
                        .filter(|number| number.unit.is_empty())
                        .map(|number| (9, number.value))
                })
        })
        .collect::<Option<_>>()?;
    let class = ranks.first()?.0;
    // Months and quarters sort only when all of them name their year, or none does.
    let dated = |rank: f64| matches!(class, 1 | 3) && rank >= 100.0;
    let first = dated(ranks[0].1);
    if ranks
        .iter()
        .any(|(other, rank)| *other != class || dated(*rank) != first)
    {
        return None;
    }
    let mut order: Vec<usize> = (0..labels.len()).collect();
    order.sort_by(|a, b| ranks[*a].1.total_cmp(&ranks[*b].1));
    Some(order)
}

fn tone_named(name: &str) -> Option<SemanticTone> {
    Some(match alias(TONE_ALIASES, name)? {
        "neutral" => SemanticTone::Neutral,
        "accent" => SemanticTone::Accent,
        "positive" => SemanticTone::Positive,
        "warning" => SemanticTone::Warning,
        "negative" => SemanticTone::Negative,
        _ => SemanticTone::Info,
    })
}

fn mock_kind(name: &str) -> Option<MockNodeKind> {
    use MockNodeKind as K;
    Some(match alias(MOCK_KINDS, name)? {
        "row" => K::Row,
        "column" => K::Column,
        "card" => K::Card,
        "text" => K::Text,
        "metric" => K::Metric,
        "button" => K::Button,
        "badge" => K::Badge,
        "divider" => K::Divider,
        "input" => K::Input,
        "toggle" => K::Toggle,
        "progress" => K::Progress,
        "avatar" => K::Avatar,
        "image" => K::Image,
        "list" => K::List,
        "tabs" => K::Tabs,
        "nav" => K::Nav,
        _ => K::Frame,
    })
}

/// The leaves under `node`, each with the path of keys to it.
fn entries(
    path: String,
    node: &Node,
    depth: usize,
    out: &mut Vec<(String, String)>,
    total: &mut usize,
) {
    let join = |key: &str| match (path.is_empty(), key.is_empty()) {
        (true, _) => key.to_string(),
        (_, true) => path.clone(),
        _ => format!("{path} › {key}"),
    };
    let nested: Vec<(String, &Node)> = match node {
        Node::Object(members) if !members.is_empty() => members
            .iter()
            .map(|(key, value)| (join(trim(key)), value))
            .collect(),
        Node::List(list) if list.iter().any(is_nested) => list
            .iter()
            .enumerate()
            .map(|(at, value)| (join(&(at + 1).to_string()), value))
            .collect(),
        _ => Vec::new(),
    };
    if nested.is_empty() || depth >= 8 {
        *total += 1;
        if out.len() < MAX_ROWS {
            let text = words(node, ", ", &mut 4000);
            out.push((path, text));
        }
        return;
    }
    for (path, value) in nested {
        entries(path, value, depth + 1, out, total);
    }
}

/// The kinds `obj`'s own fields fit, most telling first.
fn kinds_that_fit(obj: &Obj) -> Vec<&'static str> {
    let mut kinds = Vec::new();
    let mut fits = |yes: bool, kind: &'static str| {
        if yes && !kinds.contains(&kind) {
            kinds.push(kind);
        }
    };
    let node = |names: &[&str]| {
        obj.members
            .iter()
            .find(|(key, _, _)| names.iter().any(|name| squash(name) == *key))
            .map(|(_, _, node)| *node)
    };
    let mark_has = |names: &[&str], keys: &[&str]| {
        node(names).is_some_and(|node| {
            items(node)
                .iter()
                .any(|mark| matches!(mark, Node::Object(members) if Obj::new(members).has(keys)))
        })
    };
    let edges = obj.has(&["edges", "links", "connections", "arrows"]);
    let mockup = !edges && mark_has(&["nodes"], &["kind"]);
    fits(mockup, "mockup");
    fits(edges || (obj.has(&["nodes"]) && !mockup), "flow");
    fits(obj.has(&["bars"]), "bar");
    fits(obj.has(&["parts", "slices", "segments"]), "donut");
    fits(obj.has(&["tiles", "tile", "kpis", "metrics"]), "stats");
    fits(
        obj.has(&["y_labels"]) && obj.has(&["values", "data"]),
        "heatmap",
    );
    fits(obj.has(&["series", "datasets"]), "line");
    fits(obj.has(&["columns", "rows", "headers"]), "table");
    fits(
        obj.has(&["events", "event", "phases", "milestones"]),
        "timeline",
    );
    fits(obj.has(&["layers", "tiers"]), "layers");
    fits(
        mark_has(&["items"], &["weight", "value", "size"]),
        "treemap",
    );
    fits(
        obj.has(&["x_labels", "labels", "categories"]) && obj.has(&["values", "data"]),
        "bar",
    );
    kinds
}

/// Names that only a picture's own object has.
const COLLECTIONS: &[&str] = &[
    "bars", "series", "datasets", "parts", "slices", "tiles", "columns", "rows", "events", "nodes",
    "edges", "layers", "labels", "x_labels", "values", "items",
];

/// What `payload` draws. Always something.
pub(super) fn salvage(payload: &str, reading: Reading) -> Salvaged {
    let mut s = Salvage::default();
    let (mut title, mut summary) = (String::new(), String::new());
    let content = draw(&mut s, &reading, payload, &mut title, &mut summary);
    if reading.cut {
        s.note(said!("viz-note-cut-off"));
    }
    if reading.deep {
        s.note(said!("viz-note-too-deep"));
    }
    if reading.extra && !matches!(content, Content::Plain { .. }) {
        s.note(said!("viz-note-more-text"));
    }
    let names = s.unused.iter().take(4);
    let names = names.map(|key| said!("viz-note-name", name = brief(key)));
    if let Some(mut names) = names.reduce(|names, name| names.and(", ", name)) {
        if s.unused.len() > 4 {
            names = names.and(", ", said!("viz-note-more", count = s.unused.len() - 4));
        }
        s.note(said!("viz-note-not-shown", names = names));
    }
    if s.notes.len() > MAX_NOTES {
        let more = s.notes.len() - (MAX_NOTES - 1);
        s.notes.truncate(MAX_NOTES - 1);
        s.note(said!("viz-note-left-out", count = more));
    }
    Salvaged {
        visualization: Visualization {
            version: VERSION,
            title,
            summary,
            content,
        },
        as_asked: !s.changed && s.notes.is_empty() && s.whole.is_empty(),
        notes: s.notes,
        whole: s.whole,
    }
}

fn draw(
    s: &mut Salvage,
    reading: &Reading,
    payload: &str,
    title: &mut String,
    summary: &mut String,
) -> Content {
    // The object that is the picture: alone in a list, or under one name of its own.
    let mut root = reading.root.as_ref();
    for _ in 0..4 {
        root = match root {
            Some(Node::List(list)) if list.len() == 1 && is_nested(&list[0]) => list.first(),
            Some(Node::Object(members)) => match members.as_slice() {
                [(key, inner @ Node::Object(members))]
                    if !COLLECTIONS.iter().any(|name| squash(name) == squash(key))
                        && (Obj::new(members).has(&["type"])
                            || Obj::new(members).has(COLLECTIONS)) =>
                {
                    Some(inner)
                }
                _ => break,
            },
            _ => break,
        };
        s.changed = true;
    }
    let members: Vec<(String, Node)> = match root {
        Some(Node::Object(members)) => {
            // `data` around the picture's own fields, as chart libraries have it.
            let mut flat = Vec::with_capacity(members.len());
            for (key, value) in members {
                match value {
                    Node::Object(inner)
                        if ["data", "chart", "spec"].contains(&squash(key).as_str())
                            && Obj::new(inner).has(COLLECTIONS)
                            && !looks_like_mark(inner) =>
                    {
                        flat.extend(inner.iter().cloned());
                    }
                    value => flat.push((key.clone(), value.clone())),
                }
            }
            flat
        }
        Some(node @ Node::List(list)) if !list.is_empty() => {
            s.changed = true;
            vec![(String::new(), node.clone())]
        }
        _ => {
            if trim(payload).is_empty() {
                s.note(said!("viz-note-empty"));
            }
            return s.plain(payload);
        }
    };
    let mut obj = Obj::new(&members);
    if obj.members.is_empty() {
        if reading.extra {
            return s.plain(payload);
        }
        if !reading.cut {
            s.note(said!("viz-note-no-data"));
        }
        return s.plain("");
    }
    if let Some(version) = obj.take_if(&["version"], is_scalar) {
        s.changed |= !matches!(version, Node::Number(value, _) if *value == 1.0)
            && scalar(version).is_none_or(|text| text != "1");
    }
    // Words, or a list of them: an object there is data, which is listed with the rest.
    let says = |node: &Node| {
        !said(node).is_empty()
            && match node {
                Node::Object(_) => false,
                Node::List(list) => !list.iter().any(is_nested),
                _ => true,
            }
    };
    let node = obj.take_if(&["title", "name", "heading"], says);
    *title = node.map(|node| s.line(node)).unwrap_or_default();
    let node = obj.take_if(&["summary", "description", "subtitle", "caption"], says);
    *summary = node.map(|node| s.line(node)).unwrap_or_default();
    // Reuse what was given; a title is never made up.
    match (title.is_empty(), summary.is_empty()) {
        (true, false) => title.clone_from(summary),
        (false, true) => summary.clone_from(title),
        (true, true) => s.changed = true,
        _ => {}
    }
    let asked = obj.take_if(&["type"], is_scalar).map(said);
    let asked = asked.or_else(|| {
        obj.take_if(
            &["kind", "chart", "chart_type"],
            |node| matches!(node, Node::Text(name) if alias(TYPE_ALIASES, name).is_some()),
        )
        .map(said)
    });
    let asked = asked.filter(|name| !name.is_empty());
    let kind = asked.as_deref().and_then(|name| alias(TYPE_ALIASES, name));
    let fitting = kinds_that_fit(&obj);
    s.changed |= match kind {
        Some(_) => false,
        None => asked.is_some() || fitting.len() != 1,
    };
    let tries = kind
        .into_iter()
        .chain(fitting.into_iter().filter(|k| Some(*k) != kind));
    for (at, kind) in tries.enumerate() {
        let mut attempt = Salvage {
            notes: s.notes.clone(),
            whole: s.whole.clone(),
            unused: s.unused.clone(),
            changed: s.changed || at > 0,
        };
        let mut fields = Obj {
            members: obj.members.clone(),
            used: obj.used.clone(),
        };
        if let Some(mut content) = attempt.build(kind, &mut fields) {
            attempt.leave(&fields);
            if let (Content::Line { area, .. }, Some(name)) = (&mut content, &asked) {
                *area |= squash(name).starts_with("area");
            }
            *s = attempt;
            return content;
        }
    }
    let rest: Vec<(String, &Node)> = obj
        .rest()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    if let Some(content) = s.outline(&rest) {
        if let (Some(name), None) = (&asked, kind) {
            s.note(said!("viz-note-no-such-kind", name = brief(name)));
        }
        return content;
    }
    if reading.extra && title.is_empty() {
        return s.plain(payload);
    }
    if !reading.cut {
        s.note(said!("viz-note-no-data"));
    }
    s.plain("")
}
