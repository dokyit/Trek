//! A command line with the plain values its variables have written in: `P=ls; $P -l` as
//! `P=ls; ls -l`. Trek's own rules read the line this way besides as it was sent, so a line is
//! refused when the same line without the variable would be, and never for the variable itself.
//!
//! Only what the line says plainly: a value of ordinary letters (`P=ls`, `P='ls -l'`), a
//! program's path asked for by name (`$(which ls)`, `` `command -v ls` ``) and a `for` loop's
//! words. A value from anywhere else (a file, another command, `read`) stays the `$P` it was.

use std::collections::HashMap;

use super::shell::{WRAPPERS, is_assignment, program_name};

/// The longest value written in, so a line whose variables hold each other stays short.
const MAX_VALUE: usize = 256;

/// The most readings of a line: a loop's first words, one each.
const MAX_LINES: usize = 8;

/// The longest line read again.
const MAX_LINE: usize = 64 * 1024;

/// How far back from a word its command's start is looked for.
const MAX_BACK: usize = 256;

/// `raw` with its variables' values written in everywhere, a line for each of a loop's first
/// words. None where nothing changes. For what counts wherever it stands in a line (a path).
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
    if raw.len() > MAX_LINE || !raw.contains(['$', '`']) {
        return vec![];
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut out: Vec<String> = vec![];
    let mut most = 1;
    let mut turn = 0;
    while turn < most {
        let (line, words) = written(&chars, turn, is_tool);
        most = most.max(words.min(MAX_LINES));
        if line != raw && !out.contains(&line) {
            out.push(line);
        }
        turn += 1;
    }
    out
}

/// The line at a loop's `turn`th word, and how many words its longest loop has.
fn written(chars: &[char], turn: usize, is_tool: Option<fn(&str) -> bool>) -> (String, usize) {
    let mut values: HashMap<String, String> = HashMap::new();
    let mut out = String::new();
    let mut most = 1;
    // Whether what's read now is written in: always, or in a tool's own command.
    let mut writes = is_tool.is_none();
    let mut at = 0;
    // A value is short, so what's written stays in proportion to the line.
    while at < chars.len() && out.len() <= 2 * MAX_LINE {
        if is_tool.is_some() && matches!(chars[at], ';' | '|' | '&' | '\n' | ')') {
            writes = false;
        }
        if starts_word(chars, at) {
            if let Some((name, from, adds)) = assignment(chars, at) {
                let (value, end) = value(chars, from, &values);
                let value = match adds {
                    true => (values.get(&name).zip(value))
                        .map(|(had, more)| format!("{had}{more}"))
                        .filter(|v| v.len() <= MAX_VALUE),
                    false => value,
                };
                // Where its value isn't plain it may hold a command, which is read on.
                let to = if value.is_some() { end } else { from };
                match value {
                    Some(value) => values.insert(name, value),
                    None => values.remove(&name),
                };
                out.extend(&chars[at..to]);
                at = to;
                continue;
            }
            if let Some((name, words, end)) = loop_words(chars, at) {
                most = most.max(words.len());
                match words.get(turn.min(words.len().saturating_sub(1))) {
                    Some(word) if plain(word) => values.insert(name, word.clone()),
                    _ => values.remove(&name),
                };
                out.extend(&chars[at..end]);
                at = end;
                continue;
            }
            if let Some(is_tool) = is_tool.filter(|_| !writes)
                && let (Some(word), end) = value(chars, at, &values)
                && end > at
                // `"$P -l"` in quotes is one word, or a string a shell runs, read from inside.
                && !(matches!(chars[at], '\'' | '"') && word.contains(' '))
                && names(&word, is_tool)
                && runs(chars, at)
            {
                out.push_str(&word);
                at = end;
                writes = true;
                continue;
            }
        }
        if let Some((value, end)) = expansion(chars, at, &values).filter(|_| writes) {
            out.push_str(&value);
            at = end;
            continue;
        }
        out.push(chars[at]);
        at += 1;
    }
    (out, most)
}

/// Whether the command `text` starts with is one `is_tool` knows, past the wrappers before it
/// (`sudo ls -l`).
fn names(text: &str, is_tool: fn(&str) -> bool) -> bool {
    text.split_whitespace()
        .find(|w| !WRAPPERS.contains(w) && !w.starts_with('-') && !is_assignment(w))
        .is_some_and(|w| is_tool(&program_name(w)))
}

/// Whether the word at `at` is a command's name: nothing before it in its command but words that
/// lead to one (`do`, `sudo -u me`, `timeout 5`, `X=1`), or it starts a shell's `-c` string.
fn runs(chars: &[char], at: usize) -> bool {
    let from = chars[at.saturating_sub(MAX_BACK)..at]
        .iter()
        .rposition(|c| matches!(c, ';' | '|' | '&' | '(' | '{' | '`' | '\n' | '!'))
        .map(|n| at.saturating_sub(MAX_BACK) + n + 1)
        .or((at <= MAX_BACK).then_some(0));
    let Some(from) = from else { return false };
    let before: String = chars[from..at].iter().collect();
    let words: Vec<&str> = before
        .split_whitespace()
        .map(|w| w.trim_matches(['\'', '"']))
        .filter(|w| !w.is_empty())
        .collect();
    if words.last() == Some(&"-c") {
        return true;
    }
    let leads = |w: &str| {
        WRAPPERS.contains(&program_name(w).as_str())
            || is_assignment(w)
            || matches!(
                w,
                "do" | "then" | "else" | "elif" | "if" | "while" | "until" | "eval" | "time"
            )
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
fn value(chars: &[char], from: usize, values: &HashMap<String, String>) -> (Option<String>, usize) {
    let mut out = String::new();
    let mut at = from;
    while let Some(&c) = chars.get(at) {
        if let Some((value, end)) = expansion(chars, at, values) {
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
                    match expansion(chars, inside, values).filter(|(_, to)| c == '"' && *to <= end)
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
    let end = chars[at..]
        .iter()
        .take(MAX_VALUE)
        .position(|c| matches!(c, ';' | '\n'))
        .map(|n| at + n)?;
    let head: String = chars[at..end].iter().collect();
    let mut words = head.split_whitespace().skip(1);
    let name = words.next()?.to_string();
    if words.next() != Some("in") {
        return None;
    }
    let words = words
        .map(|w| w.trim_matches(['\'', '"']).to_string())
        .collect();
    Some((name, words, end))
}

/// What the expansion at `at` stands for, where the line says, and where it ends: `$P`, `${P}`
/// (`\$P` in a string another shell runs), `$(which ps)`, `` `command -v ps` ``.
fn expansion(
    chars: &[char],
    at: usize,
    values: &HashMap<String, String>,
) -> Option<(String, usize)> {
    let dollar = match chars[at] {
        '\\' if chars.get(at + 1) == Some(&'$') => at + 1,
        '$' => at,
        '`' => {
            let end = close(chars, at + 1, '`')?;
            return Some((asked_for(&chars[at + 1..end])?, end + 1));
        }
        _ => return None,
    };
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
            let value = values.get(&name).cloned();
            Some((value.or_else(|| other.map(str::to_string))?, to + 1))
        }
        _ => {
            let (name, end) = name(chars, dollar + 1)?;
            Some((values.get(&name)?.clone(), end))
        }
    }
}

/// The next `with` from `from`, near enough to end a short command.
fn close(chars: &[char], from: usize, with: char) -> Option<usize> {
    chars
        .get(from..)?
        .iter()
        .take(MAX_VALUE)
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

    /// A long line takes no longer than its length.
    #[test]
    fn a_long_line_is_read_once_over() {
        let raw = format!(
            "for x in a b c d e f g h; do $x; done {}",
            "'a' for ".repeat(8000)
        );
        let began = std::time::Instant::now();
        lines(&raw);
        commands(&raw, |name| name == "ls");
        assert!(began.elapsed() < std::time::Duration::from_secs(5));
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
