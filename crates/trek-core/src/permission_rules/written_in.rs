//! A command line with the plain values its variables have written in: `P=ls; $P -l` as
//! `P=ls; ls -l`. Trek's own rules read the line this way besides as it was sent, so a line is
//! refused when the same line without the variable would be, and never for the variable itself.
//!
//! Only what the line says plainly: a value of ordinary letters (`P=ls`, `P='ls -l'`), a
//! program's path asked for by name (`$(which ls)`, `` `command -v ls` ``) and a `for` loop's
//! words. A value from anywhere else (a file, another command, `read`) stays the `$P` it was.
//!
//! A variable holds what the shell would have in it there: `P=ls cmd` sets it for that command
//! alone, one set in a subshell or in a string another shell runs is gone after it, and in a
//! tool's own words `'$P'` and `\$P` are text. Where the line is unclear about it, the value is
//! written in.

use std::collections::HashMap;

use super::own_secrets::ONLY_TEXT;
use super::shell::{WRAPPERS, is_assignment, program_name};
use super::work;

/// The longest value written in, so a line whose variables hold each other stays short.
const MAX_VALUE: usize = 256;

/// A line up to this long, or twice any longer one's length, is the most one may come to with its
/// values written in. Past it the line isn't read.
const MAX_WRITTEN: usize = 128 * 1024;

/// The longest word whose end is looked for.
const MAX_WORD: usize = 1024;

/// How far back from a word its command's start is looked for.
const MAX_BACK: usize = 256;

/// `raw` with its variables' values written in everywhere, a line for each of a loop's words.
/// None where nothing changes. For what counts wherever it stands in a line (a path).
pub(super) fn lines(raw: &str) -> Vec<String> {
    readings(raw, None)
}

/// `raw` with the values written in only where they make a command `is_tool` knows: its name and
/// what follows it, up to the next command. A tool's name as another command's word
/// (`for c in core ls; do cargo test -p $c; done`) stays the variable it was.
pub(super) fn commands(raw: &str, is_tool: fn(&str) -> bool) -> Vec<String> {
    readings(raw, Some(is_tool))
}

fn readings(raw: &str, is_tool: Option<fn(&str) -> bool>) -> Vec<String> {
    if !raw.contains(['$', '`']) {
        return vec![];
    }
    let chars: Vec<char> = raw.chars().collect();
    let places = places(&chars);
    let mut out: Vec<String> = vec![];
    let mut add = |line: String| {
        work::spend(out.len() * (1 + line.len() / 16));
        if line != raw && !out.contains(&line) {
            out.push(line);
        }
    };
    let mut most = 1;
    let mut turn = 0;
    let mut maybe = false;
    while turn < most {
        let read = written(&chars, &places, turn, Held::Last, is_tool);
        most = most.max(read.words);
        maybe |= read.maybe;
        add(read.line);
        turn += 1;
    }
    if maybe {
        add(written(&chars, &places, 0, Held::First, is_tool).line);
    }
    // A here-document's text isn't told from the commands around it.
    if raw.contains("<<") {
        add(written(&chars, &unclear(chars.len()), 0, Held::Any, is_tool).line);
    }
    out
}

/// Where a character stands in its line.
#[derive(Clone, Copy, Default)]
struct Place {
    /// The string it's in, by where that starts; 0 for none.
    string: usize,
    /// That string is in single quotes.
    single: bool,
    /// A backslash before it takes its meaning.
    escaped: bool,
}

/// The line can't be told into strings.
const UNCLEAR: usize = usize::MAX;

/// Where each of `chars` stands. A quote that isn't closed says the line was read wrong (a note
/// with an apostrophe in it): then none of it is told apart.
fn places(chars: &[char]) -> Vec<Place> {
    let mut out = Vec::with_capacity(chars.len());
    let mut now = Place::default();
    let mut quote = None;
    let mut comment = false;
    for (at, &c) in chars.iter().enumerate() {
        if comment {
            comment = c != '\n';
            out.push(now);
            continue;
        }
        if now.escaped || (quote == Some('\'') && c != '\'') {
            out.push(now);
            now.escaped = false;
            continue;
        }
        match c {
            '\\' => {
                out.push(now);
                now.escaped = true;
                continue;
            }
            '\'' | '"' if quote.is_none() => {
                out.push(now);
                quote = Some(c);
                (now.string, now.single) = (at + 1, c == '\'');
                continue;
            }
            c if quote == Some(c) => (quote, now) = (None, Place::default()),
            '#' if quote.is_none() && (at == 0 || chars[at - 1].is_whitespace()) => comment = true,
            _ => {}
        }
        out.push(now);
    }
    if quote.is_some() {
        return unclear(chars.len());
    }
    out
}

fn unclear(len: usize) -> Vec<Place> {
    let unclear = Place {
        string: UNCLEAR,
        ..Default::default()
    };
    vec![unclear; len]
}

/// What a line's variables hold, as far as it's read.
#[derive(Default)]
struct Values {
    /// For what comes after.
    lasting: HashMap<String, String>,
    /// For one command, by its number (`P=ls cmd`, `env P=ls cmd`): what a shell it starts finds.
    /// After it, only where the line says nothing else of the variable.
    passing: HashMap<String, (String, usize)>,
    /// What was lasting before each change, for where a subshell ends.
    before: Vec<(String, String)>,
    command: usize,
}

impl Values {
    /// What `name` holds; `inner`, for a shell the command starts.
    fn get(&self, name: &str, inner: bool) -> Option<&String> {
        let passing = self.passing.get(name);
        (passing.filter(|(_, of)| inner && *of == self.command))
            .map(|(value, _)| value)
            .or_else(|| self.lasting.get(name))
            .or(passing.map(|(value, _)| value))
    }

    fn last(&mut self, name: String, value: Option<String>) {
        self.passing.remove(&name);
        let had = match value {
            Some(value) => self.lasting.insert(name.clone(), value),
            None => self.lasting.remove(&name),
        };
        self.before.extend(had.map(|had| (name, had)));
    }

    fn pass(&mut self, name: String, value: Option<String>) {
        match value {
            Some(value) => _ = self.passing.insert(name, (value, self.command)),
            None => _ = self.passing.remove(&name),
        }
    }

    /// Back to what lasted when `before` was `mark` long. What had no value then keeps the one it
    /// got since: a line that names it means that one, or nothing.
    fn back_to(&mut self, mark: usize) {
        while self.before.len() > mark {
            self.lasting.extend(self.before.pop());
        }
    }
}

/// One reading of a line.
struct Read {
    line: String,
    /// How many words its longest loop has.
    words: usize,
    /// A variable that had a value was given another that may not hold (`maybe`).
    maybe: bool,
}

/// What a variable holds once it's been given a value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Held {
    /// That value, for as long as the shell keeps it.
    Last,
    /// The same, but the value it had before where the new one may not hold.
    First,
    /// That value from then on, whatever it was given for.
    Any,
}

/// The line at a loop's `turn`th word.
fn written(
    chars: &[char],
    places: &[Place],
    turn: usize,
    held: Held,
    is_tool: Option<fn(&str) -> bool>,
) -> Read {
    let mut values = Values::default();
    // The subshells and strings that are open: the string each is in or is, whether it's a
    // subshell, and `Values::before` as it started.
    let mut open: Vec<(usize, bool, usize)> = vec![];
    let mut string = 0;
    let mut out = String::new();
    let mut most = 1;
    let mut any_maybe = false;
    // Whether what's read now is written in: always, or in a tool's own command. The string that
    // command is in.
    let mut writes = is_tool.is_none();
    let mut tool_in = None;
    let mut at = 0;
    // A value is short, so what's written stays in proportion to the line.
    while at < chars.len() {
        work::spend(2);
        if out.len() > MAX_WRITTEN.max(2 * chars.len()) {
            work::stop();
        }
        let place = places[at];
        if place.string != string {
            // (Out of one string into the next, at least a quote is between them.)
            if let Some(n) = open
                .iter()
                .rposition(|(of, ..)| string != 0 && *of == string)
            {
                values.back_to(open[n].2);
                open.truncate(n);
            }
            string = place.string;
            // What `eval` or `export` is given lasts, a string or not.
            if string != 0 && !declares(chars, places, at.saturating_sub(1)) {
                open.push((string, false, values.before.len()));
            }
        }
        if !place.escaped {
            match chars[at] {
                '(' => {
                    open.push((string, true, values.before.len()));
                    // (What's in quotes in a `$(…)` may be another shell's.)
                    tool_in = None;
                }
                '`' => tool_in = None,
                ')' if held == Held::Any => {}
                ')' if open.last().is_some_and(|o| (o.0, o.1) == (string, true)) => {
                    values.back_to(open.pop().map_or(0, |o| o.2));
                }
                ';' | '|' | '&' | '\n' if string == 0 => values.command += 1,
                _ => {}
            }
        }
        if is_tool.is_some() && matches!(chars[at], ';' | '|' | '&' | '\n' | ')') {
            writes = false;
        }
        if starts_word(chars, at) {
            if let Some((name, from, adds)) = assignment(chars, at) {
                let (value, end) = value(chars, from, &values, place.single);
                let value = match adds {
                    true => (values.get(&name, false).cloned().zip(value))
                        .map(|(had, more)| format!("{had}{more}"))
                        .filter(|v| v.len() <= MAX_VALUE),
                    false => value,
                };
                // Where its value isn't plain it may hold a command, which is read on.
                let to = if value.is_some() { end } else { from };
                let lasts = held == Held::Any
                    || (string != 0 && at == string)
                    || lasts(chars, places, at, from);
                let maybe =
                    lasts && values.lasting.contains_key(&name) && maybe(chars, places, at, from);
                any_maybe |= maybe;
                match lasts {
                    true if maybe && held == Held::First => {}
                    true => values.last(name, value),
                    false => values.pass(name, value),
                }
                out.extend(&chars[at..to]);
                at = to;
                continue;
            }
            if let Some((name, words, end)) = loop_words(chars, at) {
                most = most.max(words.len());
                let word = words.get(turn.min(words.len().saturating_sub(1)));
                values.last(name, word.filter(|w| plain(w)).cloned());
                out.extend(&chars[at..end]);
                at = end;
                continue;
            }
            if let Some(is_tool) = is_tool.filter(|_| !writes)
                && let (Some(word), end) = value(chars, at, &values, place.single)
                && end > at
                // `"$P -l"` in quotes is one word, or a string a shell runs, read from inside.
                && !(matches!(chars[at], '\'' | '"') && word.contains(' '))
                && names(&word, is_tool)
                && runs(chars, places, at)
            {
                out.push_str(&word);
                // (These read their words once more, quotes off.)
                let twice = words_before(chars, places, at).is_none_or(|words| {
                    let again = ["eval", "parallel", "ssh", "su", "watch"];
                    words
                        .iter()
                        .any(|w| again.contains(&program_name(w).as_str()))
                });
                at = end;
                writes = true;
                tool_in = (!twice).then_some(string);
                continue;
            }
        }
        // Among a tool's own words, not in a string that a shell runs, these are text.
        let escaped = place.escaped || (chars[at] == '\\' && chars.get(at + 1) == Some(&'$'));
        let text = tool_in == Some(0) && writes && (place.single || escaped);
        if let Some((value, end)) =
            expansion(chars, at, &values, place.single).filter(|_| writes && !text)
        {
            out.push_str(&value);
            at = end;
            continue;
        }
        if text && escaped && !place.escaped {
            // The `$` goes with its backslash.
            out.extend(&chars[at..at + 2]);
            at += 2;
            continue;
        }
        out.push(chars[at]);
        at += 1;
    }
    Read {
        line: out,
        words: most,
        maybe: any_maybe,
    }
}

/// Whether the assignment at `at`, its value from `from`, may not hold for what comes after: it's
/// made only if something failed (`cmd || P=ls`), or on one side of a pipe.
fn maybe(chars: &[char], places: &[Place], at: usize, from: usize) -> bool {
    let back = at.saturating_sub(MAX_BACK);
    let before = chars[back..at]
        .iter()
        .rfind(|c| matches!(c, ';' | '|' | '&' | '\n'));
    let end = word_end(chars, places, from);
    let after = chars[end..]
        .iter()
        .take(MAX_BACK)
        .position(|c| matches!(c, ';' | '|' | '&' | '\n'))
        .map(|n| end + n);
    before == Some(&'|') || after.is_some_and(|n| chars[n] == '|' && chars.get(n + 1) != Some(&'|'))
}

/// The words before `at` in its command, quotes off; none where its start is too far back. What
/// another string holds is all one word.
fn words_before(chars: &[char], places: &[Place], at: usize) -> Option<Vec<String>> {
    let own = places[at].string;
    // (Outside the string `at` is in, as outside any.)
    let level = |n: usize| match own {
        0 | UNCLEAR => own,
        _ if n < own => 0,
        _ => own,
    };
    let back = at.saturating_sub(MAX_BACK);
    work::spend(32 + (at - back) / 4);
    let from = (back..at)
        .rev()
        .find(|n| {
            let ends = matches!(chars[*n], ';' | '|' | '&' | '(' | '{' | '`' | '\n' | '!');
            ends && places[*n].string == level(*n)
        })
        .map(|n| n + 1)
        .or((at <= MAX_BACK).then_some(0))?;
    let mut words = vec![String::new()];
    for n in from..at {
        match chars[n].is_whitespace() && places[n].string == level(n) {
            true => words.push(String::new()),
            false => words.last_mut()?.push(chars[n]),
        }
    }
    work::spend(6 * words.len());
    Some(
        words
            .iter()
            .map(|w| w.trim_matches(['\'', '"']).to_string())
            .filter(|w| !w.is_empty())
            .collect(),
    )
}

/// Words a command can come after without being one's argument.
const LEADS: &[&str] = &["do", "then", "else", "elif", "if", "while", "until", "time"];

/// Whether what's at `at` is given to a command that sets variables with it, for good.
fn declares(chars: &[char], places: &[Place], at: usize) -> bool {
    let leads = |w: &str| LEADS.contains(&w) || matches!(w, "builtin" | "command");
    words_before(chars, places, at).is_none_or(|words| {
        (words.iter().find(|w| !leads(w))).is_some_and(|w| {
            matches!(
                w.as_str(),
                "eval" | "export" | "declare" | "typeset" | "local" | "readonly"
            )
        })
    })
}

/// Whether the assignment at `at`, its value from `from`, holds for what comes after its command:
/// it's all of the command (`P=ls;`, `A=l B=s;`), or `export`'s.
fn lasts(chars: &[char], places: &[Place], at: usize, from: usize) -> bool {
    if declares(chars, places, at) {
        return true;
    }
    let sets = |w: &String| LEADS.contains(&w.as_str()) || is_assignment(w);
    let first = words_before(chars, places, at).is_some_and(|words| {
        // (`a)` is a `case`'s, whose commands come after it.)
        words.iter().all(sets) || words.last().is_some_and(|w| w.ends_with(')'))
    });
    if !first {
        return false;
    }
    // Past the assignments after it, up to where the command ends or its program is.
    let mut next = word_end(chars, places, from);
    let far = (next + MAX_BACK).min(chars.len());
    while next < far {
        match chars[next] {
            ' ' | '\t' => next += 1,
            // (`2>/dev/null`)
            c if c.is_ascii_digit() => {
                next += 1;
                if !matches!(chars.get(next), Some('0'..='9' | '<' | '>')) {
                    return false;
                }
            }
            '\\' if chars.get(next + 1) == Some(&'\n') => next += 2,
            _ => match assignment(chars, next) {
                Some((_, from, _)) => next = word_end(chars, places, from),
                None => break,
            },
        }
    }
    // (With a redirect it's still the whole command, or near enough.)
    next >= far
        || matches!(
            chars[next],
            ';' | '|' | '&' | '\n' | '\r' | ')' | '}' | '`' | '\'' | '"' | '#' | '<' | '>'
        )
}

/// Where the word that `from` is in ends, its strings and `$(…)` with it.
fn word_end(chars: &[char], places: &[Place], from: usize) -> usize {
    let own = places[from - 1].string;
    let to = (from + MAX_WORD).min(chars.len());
    let mut depth = 0;
    let mut quote = None;
    for at in from..to {
        work::spend(1);
        let (c, place) = (chars[at], places[at]);
        if own != 0 && place.string != own {
            return at;
        }
        if place.string != own || place.escaped {
            continue;
        }
        match c {
            c if quote.is_some() => quote = quote.filter(|q| *q != c),
            '`' => quote = Some(c),
            '\'' | '"' if own != 0 => quote = Some(c),
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            ';' | '&' | '|' | ')' | '<' | '>' => return at,
            c if c.is_whitespace() => return at,
            _ => {}
        }
    }
    to
}

/// Whether the command `text` starts with is one `is_tool` knows, past the wrappers before it
/// (`sudo ls -l`).
fn names(text: &str, is_tool: fn(&str) -> bool) -> bool {
    work::spend(8 + text.len());
    text.split_whitespace()
        .find(|w| !WRAPPERS.contains(w) && !w.starts_with('-') && !is_assignment(w))
        .is_some_and(|w| is_tool(&program_name(w)))
}

/// Whether the word at `at` is a command's name: nothing before it in its command but words that
/// lead to one (`do`, `sudo -u me`, `timeout 5`, `X=1`), or it starts a shell's `-c` string.
fn runs(chars: &[char], places: &[Place], at: usize) -> bool {
    let Some(words) = words_before(chars, places, at) else {
        return false;
    };
    if words.last().is_some_and(|w| w == "-c") {
        // (`grep -c` counts.)
        return !ONLY_TEXT.contains(&program_name(&words[0]).as_str());
    }
    let leads = |w: &str| {
        WRAPPERS.contains(&program_name(w).as_str())
            || is_assignment(w)
            || LEADS.contains(&w)
            || w == "eval"
    };
    words.iter().enumerate().all(|(i, w)| {
        leads(w)
            // A wrapper's own flags, their values and its numbers.
            || (i > 0
                && (w.starts_with('-')
                    || words[i - 1].starts_with('-')
                    || w.starts_with(|c: char| c.is_ascii_digit())))
    })
}

/// Whether a word can start at `at`: a string another shell runs starts one too.
fn starts_word(chars: &[char], at: usize) -> bool {
    at == 0
        || chars[at - 1].is_whitespace()
        || matches!(
            chars[at - 1],
            ';' | '&' | '|' | '(' | '{' | '`' | '\'' | '"'
        )
}

/// A value the shell takes as it's written, quoted or not: nothing in it opens a quote, a
/// substitution or another command.
fn plain(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_VALUE
        && value
            .chars()
            .all(|c| c.is_alphanumeric() || " _-./:=,+@%".contains(c))
}

fn name(chars: &[char], from: usize) -> Option<(String, usize)> {
    let end = chars[from..]
        .iter()
        .position(|c| !(c.is_ascii_alphanumeric() || *c == '_'))
        .map_or(chars.len(), |n| from + n);
    work::spend(4 + end - from);
    (end > from && !chars[from].is_ascii_digit()).then(|| (chars[from..end].iter().collect(), end))
}

/// `NAME=` at `at`: the name, where its value starts, and whether that's added (`NAME+=`).
fn assignment(chars: &[char], at: usize) -> Option<(String, usize, bool)> {
    let (name, end) = name(chars, at)?;
    match chars.get(end..)? {
        ['=', ..] => Some((name, end + 1, false)),
        ['+', '=', ..] => Some((name, end + 2, true)),
        _ => None,
    }
}

/// The value written at `from`, if it's plain once `values` are written in, and where it ends.
/// `inner`: it's in a string that another shell runs.
fn value(chars: &[char], from: usize, values: &Values, inner: bool) -> (Option<String>, usize) {
    let mut out = String::new();
    let mut at = from;
    while let Some(&c) = chars.get(at) {
        work::spend(4);
        if let Some((value, end)) = expansion(chars, at, values, inner) {
            out.push_str(&value);
            at = end;
            continue;
        }
        match c {
            '\'' | '"' => {
                // Its other quote; with none before the line's end it closes a string the whole
                // assignment is in (`sh -c 'P=ps'`).
                let close = chars[at + 1..]
                    .iter()
                    .take(MAX_VALUE)
                    .position(|n| *n == c || *n == '\n')
                    .map(|n| at + 1 + n)
                    .filter(|end| chars[*end] == c);
                let Some(end) = close else { break };
                let mut inside = at + 1;
                while inside < end {
                    match expansion(chars, inside, values, inner)
                        .filter(|(_, to)| c == '"' && *to <= end)
                    {
                        Some((value, to)) => {
                            out.push_str(&value);
                            inside = to;
                        }
                        None => {
                            out.push(chars[inside]);
                            inside += 1;
                        }
                    }
                }
                at = end + 1;
            }
            c if c.is_whitespace() || matches!(c, ';' | '&' | '|' | ')' | '<' | '>') => break,
            c => {
                out.push(c);
                at += 1;
            }
        }
        if out.len() > MAX_VALUE {
            return (None, at);
        }
    }
    (plain(&out).then_some(out), at)
}

/// `for NAME in a b c` at `at`: the name, its words, and where they end.
fn loop_words(chars: &[char], at: usize) -> Option<(String, Vec<String>, usize)> {
    if !chars[at..].starts_with(&['f', 'o', 'r', ' ']) {
        return None;
    }
    let len = chars[at..]
        .iter()
        .take(MAX_VALUE)
        .position(|c| matches!(c, ';' | '\n'));
    work::spend(8 + len.unwrap_or(MAX_VALUE) / 4);
    let end = at + len?;
    let head: String = chars[at..end].iter().collect();
    let mut words = head.split_whitespace().skip(1);
    let name = words.next()?.to_string();
    if words.next() != Some("in") {
        return None;
    }
    let words: Vec<String> = words
        .map(|w| w.trim_matches(['\'', '"']).to_string())
        .collect();
    // (A head is read again at each of the line's turns.)
    work::spend(6 * words.len());
    Some((name, words, end))
}

/// What the expansion at `at` stands for, where the line says, and where it ends: `$P`, `${P}`
/// (`\$P` in a string another shell runs), `$(which ps)`, `` `command -v ps` ``.
fn expansion(chars: &[char], at: usize, values: &Values, inner: bool) -> Option<(String, usize)> {
    let dollar = match chars[at] {
        '\\' if chars.get(at + 1) == Some(&'$') => at + 1,
        '$' => at,
        '`' => {
            let end = close(chars, at + 1, '`')?;
            return Some((asked_for(&chars[at + 1..end])?, end + 1));
        }
        _ => return None,
    };
    let inner = inner || dollar > at;
    match chars.get(dollar + 1)? {
        '(' => {
            let end = close(chars, dollar + 2, ')')?;
            Some((asked_for(&chars[dollar + 2..end])?, end + 1))
        }
        '{' => {
            let (name, end) = name(chars, dollar + 2)?;
            let to = close(chars, end, '}')?;
            let inside: String = chars[end..to].iter().collect();
            // `${P:-ls}`: its own value, or the one written there.
            let other = inside
                .strip_prefix(":-")
                .or_else(|| inside.strip_prefix('-'))
                .filter(|o| plain(o));
            if !inside.is_empty() && other.is_none() {
                return None;
            }
            let value = values.get(&name, inner).cloned();
            Some((value.or_else(|| other.map(str::to_string))?, to + 1))
        }
        _ => {
            let (name, end) = name(chars, dollar + 1)?;
            Some((values.get(&name, inner)?.clone(), end))
        }
    }
}

/// The next `with` from `from`, near enough to end a short command.
fn close(chars: &[char], from: usize, with: char) -> Option<usize> {
    chars
        .get(from..)?
        .iter()
        .take(MAX_VALUE)
        .inspect(|_| work::spend(1))
        .position(|c| *c == with)
        .map(|n| from + n)
}

/// The program a command only asks the path of (`which ps`, `command -v ps`), as a path.
fn asked_for(command: &[char]) -> Option<String> {
    let command: String = command.iter().collect();
    let words: Vec<&str> = command.split_whitespace().collect();
    let program = match words[..] {
        ["which", program] => program,
        ["command", "-v", program] => program,
        ["type" | "whence", "-p", program] => program,
        _ => return None,
    };
    let program = program.trim_matches(['\'', '"']);
    if !plain(program) || program.starts_with('-') {
        return None;
    }
    Some(match program.contains('/') {
        true => program.to_string(),
        false => format!("/usr/bin/{program}"),
    })
}

#[cfg(test)]
mod tests {
    use super::{commands, lines};

    #[test]
    fn a_lines_own_plain_values_are_written_in() {
        for (raw, want) in [
            ("P=ls; $P -l", "P=ls; ls -l"),
            ("P='ls -l' && \"${P}\" x", "P='ls -l' && \"ls -l\" x"),
            ("A=l B=s; $A$B", "A=l B=s; ls"),
            ("A=l; B=\"$A\"s; $B", "A=l; B=\"$A\"s; ls"),
            ("P=$(which ls); $P", "P=$(which ls); /usr/bin/ls"),
            ("`command -v ls` -l", "/usr/bin/ls -l"),
            ("sh -c 'P=ls; $P -l'", "sh -c 'P=ls; ls -l'"),
            ("P=ls sh -c \"\\$P -l\"", "P=ls sh -c \"ls -l\""),
            ("P=a; P=b; $P", "P=a; P=b; b"),
            ("P=l; P+=s; $P", "P=l; P+=s; ls"),
            ("${P:-ls} -l", "ls -l"),
        ] {
            assert_eq!(lines(raw), [want], "{raw}");
        }
        assert_eq!(
            lines("for f in a 'b'; do $f; done"),
            ["for f in a 'b'; do a; done", "for f in a 'b'; do b; done"]
        );
    }

    #[test]
    fn a_tool_is_written_in_only_where_its_the_command() {
        let commands = |raw: &str| commands(raw, |name| name == "ls");
        for (raw, want) in [
            ("P=ls; $P -l", "P=ls; ls -l"),
            ("P=ls F=-l; $P $F; x $F", "P=ls F=-l; ls -l; x $F"),
            ("F=-l; ls $F", "F=-l; ls -l"),
            ("P=ls; sudo -u me \"$P\" x", "P=ls; sudo -u me ls x"),
            (
                "P=ls; if true; then X=1 $P; fi",
                "P=ls; if true; then X=1 ls; fi",
            ),
            ("P=ls; timeout 5 $P", "P=ls; timeout 5 ls"),
            ("A=l B=s; x | $A$B", "A=l B=s; x | ls"),
            ("P='sudo ls'; $P", "P='sudo ls'; sudo ls"),
            ("P=ls bash -c '$P -l'", "P=ls bash -c 'ls -l'"),
            ("P=ls; bash -c \"$P -l\"", "P=ls; bash -c \"ls -l\""),
            (
                "for f in a ls; do $f -l; done",
                "for f in a ls; do ls -l; done",
            ),
        ] {
            assert_eq!(commands(raw), [want], "{raw}");
        }
        for raw in [
            "for c in core ls; do cargo test -p $c --lib; done",
            "for c in core ls; do timeout 300 cargo test -p $c; done",
            "D=ls; npx eslint src/$D --fix",
            "D='sudo docker compose'; $D ls web",
            "C=cargo; $C ls",
            "S=ls; echo $S; git commit -m \"$S\"",
        ] {
            assert_eq!(commands(raw), Vec::<String>::new(), "{raw}");
        }
    }

    /// A variable holds what the shell would have in it at that point of the line.
    #[test]
    fn a_value_holds_as_long_as_the_shell_keeps_it() {
        let commands = |raw: &str| commands(raw, |name| name == "ls");
        for (raw, want) in [
            // Set for one command, or handed to one.
            ("P=x; P=ls true; $P -l", None),
            ("P=x; env P=ls true; $P -l", None),
            ("P=x; make P=ls; $P -l", None),
            ("P=x; P=ls $P -l", None),
            // In a subshell, or in a string another shell runs.
            ("P=x; (P=ls); $P -l", None),
            ("P=x; a=\"$(P=ls; echo b)\"; $P -l", None),
            ("P=x; sh -c 'P=ls'; $P -l", None),
            // That shell and that subshell have it.
            ("P=x; P=ls sh -c '$P -l'", Some("P=x; P=ls sh -c 'ls -l'")),
            (
                "P=x; P=ls sh -c \"\\$P -l\"",
                Some("P=x; P=ls sh -c \"ls -l\""),
            ),
            ("P=x; (P=ls; $P -l); $P", Some("P=x; (P=ls; ls -l); $P")),
            (
                "P=x; bash -lc 'P=ls; $P -l'",
                Some("P=x; bash -lc 'P=ls; ls -l'"),
            ),
            // Set for good.
            ("P=x; P=ls; $P -l", Some("P=x; P=ls; ls -l")),
            ("P=x; export P=ls; $P", Some("P=x; export P=ls; ls")),
            ("P=x; export \"P=ls\"; $P", Some("P=x; export \"P=ls\"; ls")),
            ("P=x; eval 'P=ls'; $P", Some("P=x; eval 'P=ls'; ls")),
            ("P=x; P=ls A=b; $P", Some("P=x; P=ls A=b; ls")),
            (
                "P=x; if true; then P=ls; fi; $P",
                Some("P=x; if true; then P=ls; fi; ls"),
            ),
            ("P=x; { P=ls; }; $P", Some("P=x; { P=ls; }; ls")),
            (
                "P=x; case a in a) P=ls;; esac; $P",
                Some("P=x; case a in a) P=ls;; esac; ls"),
            ),
            // An apostrophe in a note is no string's start.
            (
                "# don't\nP=x; P=ls; $P -l",
                Some("# don't\nP=x; P=ls; ls -l"),
            ),
            (
                "cat <<E\ndon't\nE\nP=ls; $P -l",
                Some("cat <<E\ndon't\nE\nP=ls; ls -l"),
            ),
        ] {
            let want: Vec<String> = want.into_iter().map(String::from).collect();
            assert_eq!(commands(raw), want, "{raw}");
        }
    }

    /// `'$F'` and `\$F` are text to the tool they're given to, and variables to a shell.
    #[test]
    fn a_quoted_reference_stays_as_it_is() {
        let commands = |raw: &str| commands(raw, |name| name == "ls");
        for raw in [
            "F=-l; ls '$F'",
            "F=-l; ls \\$F",
            "F=-l; ls \"\\$F\"",
            "P=ls F=-l; grep -c '$P $F' x",
        ] {
            assert_eq!(commands(raw), Vec::<String>::new(), "{raw}");
        }
        for (raw, want) in [
            ("F=-l; ls \"$F\" '$F'", "F=-l; ls \"-l\" '$F'"),
            ("F=-l; sh -c 'ls $F'", "F=-l; sh -c 'ls -l'"),
            ("F=-l; sh -c \"ls \\$F\"", "F=-l; sh -c \"ls -l\""),
            ("F=-l; sh -c 'ls \"$F\"'", "F=-l; sh -c 'ls \"-l\"'"),
        ] {
            assert_eq!(commands(raw), [want], "{raw}");
        }
    }

    /// Compare growth on this runner. Eight times the input takes about eight times
    /// the work in a single pass, but about 64 times with a quadratic scan.
    #[test]
    fn a_long_line_is_read_once_over() {
        use std::time::{Duration, Instant};

        let input = |repeats| {
            format!(
                "for x in a b c d e f g h; do $x; done {}",
                "'a' for ".repeat(repeats)
            )
        };
        let short = input(1000);
        let long = input(8000);
        let check = |label: &str, read: fn(&str) -> Vec<String>| {
            let elapsed = |raw: &str| {
                let start = Instant::now();
                let result = std::hint::black_box(read(raw));
                assert!(!result.is_empty(), "{label} returned no readings");
                start.elapsed()
            };
            // Interleave the two sizes and take the best of three to discount scheduling delays.
            let (mut small, mut large) = (Duration::MAX, Duration::MAX);
            for _ in 0..3 {
                small = small.min(elapsed(&short));
                large = large.min(elapsed(&long));
            }
            assert!(large < small * 32, "{label}: {small:?} vs {large:?}");
        };
        check("lines", lines);
        check("commands", |raw| commands(raw, |name| name == "a"));
    }

    /// Text that would read as something else once written in, and what the line doesn't say.
    #[test]
    fn a_value_that_isnt_plain_stays_a_variable() {
        for raw in [
            "echo hi",
            "echo $HOME $1 $? ${x:-$y} ${x%y}",
            "M='a; rm b'; echo $M",
            "M=\"it's $(date)\"; echo \"$M\"",
            "P=ls; P=$(pick); $P",
            "P=ls; P=$(pick one \"or two\"); $P",
            "P=ls; P=\"$(pick one)\"; $P",
            "P=$(cat name); $P",
            "echo '$' `date`",
            "P=",
            "for x in $(ls); do $x; done",
        ] {
            assert_eq!(lines(raw), Vec::<String>::new(), "{raw}");
        }
        // Variables that hold each other stay short.
        let mut raw = String::from("A=aaaaaaaaaa;");
        for _ in 0..200 {
            raw.push_str("A=$A$A;");
        }
        assert!(lines(&raw).iter().all(|l| l.len() < 200_000));
    }
}
