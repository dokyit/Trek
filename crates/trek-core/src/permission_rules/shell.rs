//! A command line as a shell would see it, for permission rules: which programs it would run,
//! whatever the quoting. `rm -rf x; echo y`, `FOO=1 rm x`, `\rm x`, `$(rm x)` and
//! `sh -c 'rm x'` all run `rm`.
//!
//! This isn't a shell. It reads the shapes that decide what runs (quotes, escapes, separators,
//! substitutions, redirects, here-documents, the programs that run other programs) and says
//! `opaque` about anything it can't follow, so a rule can fail closed: an opaque line counts as
//! matching a deny and as not matching an allow. Windows's `cmd` and PowerShell lines go through
//! the same reading; what they do differently (PowerShell's backtick escape, say) reads as
//! substitution or as unclosed, which fails closed too.

use super::opaque::Opaque;
use super::work;

/// How far nested commands are followed (`sh -c "sh -c '…'"`) before the line counts as opaque.
const MAX_DEPTH: usize = 8;

/// How many brackets may stand open at once.
const MAX_BRACKETS: usize = 64;

/// How many times one line, its nested commands' lines included, may be read again as zsh reads
/// it (see [`Parser::read_again`]) before it counts as opaque. Each reading reads all that follows
/// a place, and a reading's commands are followed as the line's are: unbounded, a line built of
/// many such places, or of a few in each of many nested `sh -c`, would take without end.
const MAX_READINGS: usize = 64;

/// How many `$((…))` one line, its nested commands' lines included, may try as arithmetic and
/// find aren't (see [`Parser::whole_arithmetic`]). Each is read again as commands, the arithmetic
/// in it tried again: unbounded, a line of them nested in backticks would take minutes. Past it
/// the line is opaque: Trek can no longer tell arithmetic from commands.
const MAX_ARITHMETIC_FAILS: usize = 8;

/// How many characters one line, its nested commands' lines included, may be searched past the
/// end of bash's here-document for zsh's (see [`Parser::zsh_runs_on`]). Each search may run to
/// the line's end: unbounded, a line of many such here-documents would take minutes.
const MAX_SEARCHED: usize = 1 << 22;

thread_local! {
    /// The readings the line being decided has left (see [`MAX_READINGS`]).
    static READINGS_LEFT: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_READINGS) };
    /// The arithmetic it may yet find isn't (see [`MAX_ARITHMETIC_FAILS`]).
    static ARITHMETIC_FAILS_LEFT: std::cell::Cell<usize> =
        const { std::cell::Cell::new(MAX_ARITHMETIC_FAILS) };
    /// The characters it may yet search (see [`MAX_SEARCHED`]).
    static SEARCH_LEFT: std::cell::Cell<usize> = const { std::cell::Cell::new(MAX_SEARCHED) };
}

/// Starts deciding a line: [`parse`] and [`parse_cmd`] give it all its readings and tries.
fn start_line() {
    READINGS_LEFT.set(MAX_READINGS);
    ARITHMETIC_FAILS_LEFT.set(MAX_ARITHMETIC_FAILS);
    SEARCH_LEFT.set(MAX_SEARCHED);
}

/// A here-document waiting for the end of its line: (delimiter, strip tabs, quoted, slot, whether
/// the delimiter's last `}` is written plainly: see [`Parser::read_heredocs`]). A place read
/// again keeps a copy of those waiting there, so the delimiter is shared.
type Pending = (std::rc::Rc<str>, bool, bool, usize, bool);

/// The most here-documents a line may have waiting at once (bash and zsh take more).
const MAX_PENDING: usize = 64;

/// The most places to read again one reading may note (see `Parser::places_left`). Each keeps
/// a copy of the here-documents waiting there.
const MAX_PLACES: usize = 4 * MAX_READINGS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WordKind {
    /// Exactly this text.
    Fixed,
    /// Has an unquoted glob or brace pattern: the shell turns it into other words.
    Glob,
    /// Holds something only known when it runs (`$X`, `$(…)`), which may split into several words.
    Dynamic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub kind: WordKind,
    /// As written, where that held a backslash: on Windows `C:\\bin\\rm.exe` is a path, not escapes.
    pub raw: Option<String>,
    /// A `Dynamic` word that is still exactly one word, because its expansions are all in double
    /// quotes (`"$X"`, `"repos/$id/jobs"`): what's written around them. `None`: it may be any
    /// number of words (`$X`, `$(…)`, a pattern), or it's known.
    pub one_word: Option<Around>,
    /// Another program puts text here when it runs (`{}` of `find -exec` or `xargs -I{}`), so a
    /// deny reads it as any words at all. Its kind stays as written, for Trek's other rules.
    pub filled_in: bool,
    /// A `$` or backtick in it is text, quoted or escaped (`'a[$'`, `\$`, `$'\x24'`): text that
    /// runs as code where the shell evaluates the variable it's stored in (see [`Seen::evals`]).
    pub held: bool,
}

/// The text written before a one-word expansion's first expansion and after its last:
/// `"repos/$id/jobs"` starts `repos/` and ends `/jobs`, whatever `$id` holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Around {
    pub before: String,
    pub after: String,
}

impl Word {
    pub(super) fn fixed(text: impl Into<String>) -> Word {
        Word {
            text: text.into(),
            kind: WordKind::Fixed,
            raw: None,
            one_word: None,
            filled_in: false,
            held: false,
        }
    }

    pub(super) fn dynamic(text: impl Into<String>) -> Word {
        Word {
            text: text.into(),
            kind: WordKind::Dynamic,
            raw: None,
            one_word: None,
            filled_in: false,
            held: false,
        }
    }

    /// Whether all its text is known before it runs: written plainly, and not filled in by
    /// another program (`sh -c {}` under `find -exec` runs each path found as code).
    pub(super) fn known(&self) -> bool {
        self.kind == WordKind::Fixed && !self.filled_in
    }

    /// Whether the program it names is known: it's known itself, or it's one word whose end is a
    /// path (`"$HOME/bin/gh"` runs a `gh`, whatever `$HOME` holds).
    pub fn names_program(&self) -> bool {
        !self.filled_in
            && match self.kind {
                WordKind::Fixed => true,
                WordKind::Glob => false,
                WordKind::Dynamic => self
                    .one_word
                    .as_ref()
                    .is_some_and(|around| around.after.contains(['/', '\\'])),
            }
    }
}

/// One simple command of a line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    /// `FOO=1` before the command.
    pub assignments: Vec<Word>,
    pub words: Vec<Word>,
    /// Its output goes to a file (`> x`), not just the terminal or `/dev/null`.
    pub writes: bool,
    /// A shell that only runs what's in a string (`sh -c '…'`, `eval '…'`), whose contents are
    /// parts of their own: an allow needs to cover those, not this.
    pub transparent: bool,
    /// Words after this index may be a command it runs (`sudo`, `xargs`, `timeout 5`). Where the
    /// wrapped command starts isn't known without knowing each tool's flags, so a deny tries each
    /// place it could.
    pub wraps_from: Option<usize>,
    /// Code it runs that Trek can't read as a command line (`python -c '…'`): a deny looks for
    /// its words anywhere in it.
    pub code: Option<String>,
    /// Files it reads from a redirect (`< x`, `<> x`).
    pub reads: Vec<Word>,
    /// Read from a string that may not be a command at all: a word with spaces after a program
    /// that runs another one but not a string (`timeout 30 gh api x --jq '.a[] | .b'`). A deny
    /// counts it only where its words, as written, are the deny's.
    pub guessed: bool,
    /// Words from its input go after its own when it runs (`xargs gh pr`).
    pub more_from_input: bool,
    /// Text its standard input gets, from a here-document or here-string.
    stdin: Option<Word>,
    /// The here-document that will fill `stdin`, while the parser hasn't reached it.
    heredoc: Option<usize>,
}

impl Part {
    /// The command as words, for showing what a rule caught.
    pub fn display(&self) -> String {
        self.assignments
            .iter()
            .chain(self.words.iter())
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The program's own name: `/bin/RM.exe` is `rm` (macOS and Windows find programs whatever
    /// their case).
    pub fn program(&self) -> Option<String> {
        self.words.first().map(|w| program_name(&w.text))
    }
}

/// A line's commands, including the ones inside it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub parts: Vec<Part>,
    /// Why some of it can't be read (an unclosed quote, a shell fed from a pipe). `None`: all of
    /// it could.
    pub opaque: Option<Opaque>,
    /// `opaque` only because of a string that may not be a command at all (see
    /// [`Part::guessed`]).
    pub opaque_guessed: bool,
    seen: Seen,
}

/// What reading a line noticed that its commands alone don't show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Seen {
    /// Something in it evaluates text a variable holds (arithmetic, `${!x}`, `${x@P}`), so a
    /// `$(…)` written in quotes may run: `x='a[$(rm y)]'; (( x ))` runs `rm y`.
    evals: bool,
    /// A `for` loop's value or an array's element holds a quoted `$` or backtick that may be
    /// code Trek doesn't read (see [`holds_dollar`]).
    held_value: bool,
    /// A `for` loop's value or an array's element holds a backslash, which some commands turn
    /// into any text (see [`holds_unread`]).
    held_escape: bool,
    /// Something in it turns escapes in a value into text: bash's `${x@E}`, zsh's `${(g::)x}`
    /// (Trek counts any of zsh's flags).
    decodes: bool,
    /// A `for` loop's values that hold a `$(` or backtick, which no command's words keep: read
    /// again where the line evaluates (see [`with_held_code`]).
    loop_values: Vec<String>,
    /// The text of each `((…))` Trek read as commands, or of a `for ((…))`, where it holds a
    /// `$(` or backtick. bash and zsh may read it as arithmetic, which runs every `$(…)` in it as
    /// if in double quotes: a `#`, a quote or a redirect hides none (`$(( "1" #$(…)⏎))`,
    /// `$(( "1" > '$(…)' ))`). Read again that way (see [`with_held_code`]).
    arithmetic_text: Vec<String>,
    /// The names it defines as functions or aliases, which may store any word they're given in
    /// a variable.
    functions: Vec<String>,
    /// It defines a function or alias whose name Trek can't tell, or one the shell may run in
    /// another command's place (`command_not_found_handle`), so any command may be one.
    any_function: bool,
}

impl Seen {
    fn add(&mut self, other: Seen) {
        self.evals |= other.evals;
        self.held_value |= other.held_value;
        self.held_escape |= other.held_escape;
        self.decodes |= other.decodes;
        self.loop_values.extend(other.loop_values);
        self.arithmetic_text.extend(other.arithmetic_text);
        self.functions.extend(other.functions);
        self.any_function |= other.any_function;
    }

    /// `name` is defined as a function or an alias.
    fn define(&mut self, name: &Word) {
        // Functions the shell runs by itself, given another command's words (or, in zsh, on a
        // signal or a hook), and zsh's `TRAP…` functions.
        const RUN_BY_THE_SHELL: &[&str] = &[
            "command_not_found_handle",
            "command_not_found_handler",
            "preexec",
            "precmd",
            "chpwd",
            "periodic",
            "zshexit",
            "zshaddhistory",
        ];
        if !name.known()
            || RUN_BY_THE_SHELL.contains(&name.text.as_str())
            || name.text.starts_with("TRAP")
        {
            self.any_function = true;
        } else {
            self.functions.push(name.text.clone());
        }
    }

    /// Whether `word`, as a command's name, may be a function or alias it defines.
    fn may_define(&self, word: &Word) -> bool {
        work::spend(self.functions.len());
        self.any_function || self.functions.contains(&word.text)
    }
}

impl Line {
    /// One that takes more work to read than a decision has.
    fn too_long() -> Line {
        Line {
            opaque: Some(Opaque::TooLong),
            ..Line::default()
        }
    }

    /// Why some of it wasn't read, where that's a limit of Trek's own.
    pub(super) fn limit(&self) -> Option<Opaque> {
        (self.opaque).filter(|why| why.is_limit() && !self.opaque_guessed)
    }

    /// Some of it can't be read, for `why`; `guessed`: only in a string that may not run.
    fn not_read(&mut self, why: Opaque, guessed: bool) {
        // A reason that surely counts goes before one that only might.
        if self.opaque.is_none() || (self.opaque_guessed && !guessed) {
            self.opaque = Some(why);
            self.opaque_guessed = guessed;
        }
    }

    /// `inner`'s commands, read from a string this line runs (or, `guessed`, may run).
    fn absorb(&mut self, inner: Line, guessed: bool) {
        if let Some(why) = inner.opaque {
            self.not_read(why, guessed || inner.opaque_guessed);
        }
        self.seen.add(inner.seen);
        self.parts.extend(inner.parts.into_iter().map(|mut part| {
            part.guessed |= guessed;
            part
        }));
    }
}

/// `/usr/bin/GIT.EXE` → `git`. zsh's `=git` is git's own path.
pub fn program_name(word: &str) -> String {
    let word = word.strip_prefix('=').unwrap_or(word);
    let base = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let lower = base.to_lowercase();
    for ext in [".exe", ".cmd", ".bat", ".com", ".ps1"] {
        if let Some(stem) = lower.strip_suffix(ext) {
            return stem.to_string();
        }
    }
    lower
}

pub fn parse(line: &str) -> Line {
    work::whole(|| parse_whole(line)).unwrap_or_else(Line::too_long)
}

fn parse_whole(line: &str) -> Line {
    start_line();
    let mut out = with_held_code(parse_at(line, 0));
    if out.parts.iter().any(sets_glob_subst) {
        out.not_read(Opaque::HeldPattern, false);
    }
    out
}

/// Whether `part` turns on zsh's `GLOB_SUBST`, which reads every variable's value as a pattern:
/// `setopt globsubst`, `set -o GLOB_SUBST`, `zsh -o globsubst`, and `emulate sh` or `ksh`, which
/// set it too.
fn sets_glob_subst(part: &Part) -> bool {
    let at = part
        .words
        .iter()
        .position(|w| {
            !(w.kind == WordKind::Fixed && matches!(w.text.as_str(), "builtin" | "command"))
        })
        .unwrap_or(part.words.len());
    let Some(program) = part.words.get(at).filter(|w| w.kind == WordKind::Fixed) else {
        return false;
    };
    let rest = &part.words[at + 1..];
    let names_it = |w: &Word| {
        let text = w.text.to_lowercase().replace('_', "");
        w.kind == WordKind::Fixed && (text.contains("globsubst") || text == "--emulate")
    };
    match program_name(&program.text).as_str() {
        "emulate" => true,
        // An option only known when it runs (`setopt "$o"`) may be it.
        "setopt" | "unsetopt" => rest
            .iter()
            .any(|w| w.kind != WordKind::Fixed || names_it(w)),
        // Their options, up to `--` or the first operand: `set -- GLOB_SUBST` only sets `$1`. A
        // word only known when it runs may be one (`set "$O" globsubst`, `O=-oglobsubst`),
        // unless it starts with written text (`"x$y"`) or ends in a path (`"$S/x.zsh"`). For
        // `zsh`, only where the code Trek reads after it (see [`follow_shell`]) expands
        // something: `GLOB_SUBST` reads what a `$…` or a backtick gives as a pattern.
        "set" | "zsh" => {
            let zsh = program_name(&program.text) == "zsh";
            let mut i = 0;
            while let Some(word) = rest.get(i) {
                let text = word.text.as_str();
                if word.kind != WordKind::Fixed || word.filled_in {
                    let operand = word.kind == WordKind::Dynamic
                        && !word.filled_in
                        && word.one_word.as_ref().is_some_and(|around| {
                            around.after.contains(['/', '\\'])
                                || around
                                    .before
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c != '-' && c != '+')
                        });
                    let expands = |w: &Word| w.text.contains(['$', '`']);
                    let code_expands = rest[i + 1..].iter().any(expands)
                        || part.stdin.as_ref().is_some_and(expands);
                    return !operand && (!zsh || code_expands);
                }
                let option = text.starts_with(['-', '+']) && !matches!(text, "--" | "-");
                if !option {
                    return false;
                }
                if names_it(word) {
                    return true;
                }
                if matches!(text, "-o" | "+o") {
                    if rest
                        .get(i + 1)
                        .is_some_and(|v| v.kind != WordKind::Fixed || names_it(v))
                    {
                        return true;
                    }
                    i += 1;
                }
                i += 1;
            }
            false
        }
        _ => false,
    }
}

/// Whether a `${…}` holding `inside` reads the value as a pattern: `${~x}`, after zsh's other
/// prefixes too (`${=~x}`), or with a `~` among its flags (`${(~)x}`).
fn braced_pattern(inside: &str) -> bool {
    let mut rest = inside;
    loop {
        if let Some(flags) = rest.strip_prefix('(') {
            match flags.split_once(')') {
                Some((flags, after)) => {
                    if flags.contains('~') {
                        return true;
                    }
                    rest = after;
                }
                None => return false,
            }
            continue;
        }
        match rest.chars().next() {
            Some('~') => return true,
            Some(c @ ('=' | '^' | '+')) => rest = &rest[c.len_utf8()..],
            _ => return false,
        }
    }
}

/// A command line as cmd.exe reads it: what `cmd /c` runs, and a line Trek runs in cmd.exe (its
/// own agent, on a PC without Git Bash). Its commands are followed as any line's are.
pub fn parse_cmd(line: &str) -> Line {
    work::whole(|| {
        start_line();
        with_held_code(parse_cmd_at(line, 0))
    })
    .unwrap_or_else(Line::too_long)
}

/// Builtins that evaluate text a variable holds, as arithmetic or as a name with a subscript
/// (`declare -i x='a[$(…)]'`, `read 'a[$(…)]'`, `[[ x -eq 1 ]]`), where a `$(…)` runs: bash's and
/// zsh's, the zsh ones that store into a name too. `test` and `[` take only numbers, in bash and
/// zsh alike, but for bash's `-v name`; `printf` and `print` evaluate a name given with `-v`, and
/// zsh's an argument to a format that takes a number (see [`evaluates`]).
const EVALUATORS: &[&str] = &[
    "let",
    "declare",
    "typeset",
    "local",
    "readonly",
    "export",
    "integer",
    "float",
    "unset",
    "read",
    "mapfile",
    "readarray",
    "printf",
    "print",
    "getopts",
    "wait",
    "[[",
    "vared",
    "zparseopts",
    "zstyle",
    "zformat",
    "strftime",
    "getln",
    "sysread",
    "zstat",
    "zselect",
    "zsocket",
    "ztcp",
    "zregexparse",
    "compadd",
];

/// bash's variables whose value is read as arithmetic when it's set (`OPTIND='a[$(…)]'` runs
/// what the subscript holds), on the safe side.
const INTEGERS: &[&str] = &[
    "OPTIND",
    "OPTERR",
    "RANDOM",
    "SRANDOM",
    "SECONDS",
    "LINENO",
    "HISTCMD",
    "EPOCHSECONDS",
];

/// Whether `text`, a name or an assignment (`OPTIND=2`, `OPTIND+=1`), sets one of [`INTEGERS`].
fn sets_integer(text: &str) -> bool {
    let name = text.split_once('=').map_or(text, |(name, _)| name);
    INTEGERS.contains(&name.strip_suffix('+').unwrap_or(name))
}

/// Builtins that may store a word they're given in a variable: as a value (`declare x='…'`,
/// `read x <<< '…'`, `set -- '…'`) or as code they run (`eval`, `source`). A program's arguments
/// otherwise stay its own: no program but the shell sets its variables.
const STORERS: &[&str] = &[
    "let",
    "declare",
    "typeset",
    "local",
    "readonly",
    "export",
    "integer",
    "float",
    "read",
    "mapfile",
    "readarray",
    "getopts",
    "wait",
    "set",
    "eval",
    "source",
    ".",
    "cd",
    "pushd",
    "popd",
    "vared",
    "zparseopts",
    "zstyle",
    "zformat",
    "strftime",
    "getln",
    "sysread",
    "zstat",
    "zselect",
    "zsocket",
    "ztcp",
    "zregexparse",
    "compadd",
];

/// The line, with the commands it would run from text it holds in quotes when something on it
/// evaluates that text: arithmetic reads a variable's value as an expression, and a subscript in
/// it runs its `$(…)` (`x='a[$(gh pr merge 1)]'; (( x ))`), and so do `${!x}`, `${x@P}`, zsh's
/// `${(e)x}`, builtins that take a name with a subscript, and xtrace's `PS4`. (`a[x]=1` does too,
/// but Trek reads such a word as a command whose name is a pattern, which it can't tell.) A
/// value that holds a quoted `$` that isn't a whole `$(…)` may become one, joined to another
/// (`a='a[$'; b='(…)]'; x=$a$b`), so Trek can't tell what such a line runs. Arithmetic that
/// Trek read as commands is read again here too, as the shells may read it (see
/// `Seen::arithmetic_text`).
fn with_held_code(mut line: Line) -> Line {
    let named = |part: &Part| {
        evaluates(&part.words)
            || part.assignments.iter().any(|w| sets_integer(&w.text))
            || part.assignments.iter().chain(part.words.iter()).any(|w| {
                ["PS0=", "PS1=", "PS2=", "PS3=", "PS4="]
                    .iter()
                    .any(|p| w.text.starts_with(p))
            })
    };
    if !(line.seen.evals || line.parts.iter().any(named)) {
        return line;
    }
    let mut texts: Vec<String> = line
        .parts
        .iter()
        .flat_map(|p| {
            p.assignments
                .iter()
                .chain(p.words.iter())
                .chain(p.reads.iter())
                .chain(p.stdin.iter())
        })
        .map(|w| w.text.clone())
        .chain(line.seen.loop_values.iter().cloned())
        .chain(line.seen.arithmetic_text.iter().cloned())
        .filter(|text| text.contains("$(") || text.contains('`'))
        .collect();
    // zsh's readings of a line read some of it more than once.
    let mut once = std::collections::HashSet::new();
    texts.retain(|text| once.insert(text.clone()));
    for text in texts {
        let held = substituted(&text);
        line.absorb(held, false);
    }
    // A function, or an alias, may store what it's given. zsh's `functions` and `autoload` make
    // ones whose body Trek doesn't see, and an alias's flags (`-g`, `-s`) let it stand anywhere.
    for part in &line.parts {
        match part.program().as_deref() {
            Some("alias") => {
                for word in &part.words[1..] {
                    if !word.known() || word.text.starts_with('-') {
                        line.seen.any_function = true;
                    } else if let Some((name, _)) = word.text.split_once('=') {
                        line.seen.define(&Word::fixed(name));
                    }
                }
            }
            Some("functions" | "autoload") => line.seen.any_function = true,
            _ => {}
        }
    }
    // `printf -v`, `print -v`, and any command Trek can't name, may turn `\x24` into `$`.
    let decodes = line.seen.decodes
        || line.parts.iter().any(|p| {
            let at = after_builtin(&p.words);
            p.words.get(at).is_some_and(|w| {
                w.kind != WordKind::Fixed
                    || line.seen.may_define(w)
                    || (matches!(w.text.as_str(), "printf" | "print")
                        && may_store(&w.text, &p.words[at + 1..]))
            })
        });
    if line.seen.held_value
        || (line.seen.held_escape && decodes)
        || line
            .parts
            .iter()
            .any(|p| stores_held(p, &line.seen, decodes))
    {
        line.not_read(Opaque::HeldValue, false);
    }
    line
}

/// Whether `word`, as a value, holds a quoted `$` or backtick that may become code Trek doesn't
/// read: one that doesn't start a whole `$(…)` (any at all, in a word that holds expansions too).
fn holds_dollar(word: &Word) -> bool {
    word.held
        && !(word.kind == WordKind::Fixed
            && word
                .text
                .match_indices('$')
                .all(|(at, _)| word.text[at + 1..].starts_with('(')))
}

/// Whether `word`, as a value, may hold code Trek doesn't read: see [`holds_dollar`]; and, where
/// the line `decodes` escapes (`printf -v`, bash's `${x@E}`, zsh's `${(g::)x}`), a backslash,
/// which they turn into any text (`\x24` is `$`).
fn holds_unread(word: &Word, decodes: bool) -> bool {
    holds_dollar(word) || (decodes && word.text.contains('\\'))
}

/// Whether `part` may store a word that [`holds_unread`] in a variable: as an assignment, or
/// given to a builtin of [`STORERS`] (or `printf -v`), a function or alias the line defines, or a
/// command only known when it runs.
fn stores_held(part: &Part, seen: &Seen, decodes: bool) -> bool {
    let unread = |w: &Word| holds_unread(w, decodes);
    if part.assignments.iter().any(unread) {
        return true;
    }
    let at = after_builtin(&part.words);
    let stores = part.words.get(at).is_some_and(|w| {
        w.kind != WordKind::Fixed
            || seen.may_define(w)
            || STORERS.contains(&w.text.as_str())
            || (matches!(w.text.as_str(), "printf" | "print")
                && may_store(&w.text, &part.words[at + 1..]))
    });
    stores && part.words.iter().chain(part.stdin.iter()).any(unread)
}

/// Where the command is in `words`: past `builtin` and `command`, and zsh's precommand modifiers,
/// which run a builtin as well (`noglob let …`, `repeat 1 printf …`, and `exec printf …`): `noglob`,
/// `nocorrect`, `-`, `exec` and `command` with their flags (`exec -a name`), and `repeat N`.
/// `command -v` and `command -V` only look a name up, in bash and zsh: the command is then
/// `command` itself, as [`follow`] reads it.
fn after_builtin(words: &[Word]) -> usize {
    let mut i = 0;
    while let Some(word) = words.get(i).filter(|w| w.kind == WordKind::Fixed) {
        match word.text.as_str() {
            "builtin" | "noglob" | "nocorrect" | "-" => i += 1,
            "repeat" => i += 2,
            "command"
                if words
                    .get(i + 1)
                    .is_some_and(|w| w.known() && matches!(w.text.as_str(), "-v" | "-V")) =>
            {
                break;
            }
            "command" | "exec" => {
                i += 1;
                while let Some(flag) = words
                    .get(i)
                    .filter(|w| w.kind == WordKind::Fixed && w.text.starts_with('-'))
                {
                    i += 1 + usize::from(flag.text == "-a");
                    if flag.text == "--" {
                        break;
                    }
                }
            }
            _ => break,
        }
    }
    i.min(words.len())
}

/// Whether `command` (`printf` or `print`) with these words may store into a name (`-v name`),
/// which bash and zsh evaluate: among its options, before its format, a flag with `v` in it, or a
/// word only known when it runs (`printf "$V" …`, `printf ${V:--v} …`). zsh's `print -f fmt`
/// takes a value and reads on.
fn may_store(command: &str, words: &[Word]) -> bool {
    let mut i = 0;
    while let Some(word) = words.get(i) {
        let text = word.text.as_str();
        if !word.known() {
            // One word in double quotes that starts with written text (`"%s\t$x"`) is an option
            // only if that text starts with `-`.
            let written = (word.kind == WordKind::Dynamic && !word.filled_in)
                .then_some(word.one_word.as_ref())
                .flatten()
                .and_then(|around| around.before.chars().next());
            // `printf` stores nothing given one quoted word alone, `-vNAME` included; zsh's
            // `print "-vNAME"` sets NAME.
            let alone = command == "printf" && word.one_word.is_some() && i + 1 == words.len();
            return written.is_none_or(|c| c == '-') && !alone;
        }
        if text == "--" || text == "-" || !text.starts_with('-') {
            return false;
        }
        if text.contains('v') {
            return true;
        }
        i += 1 + usize::from(text.ends_with(['f', 'C', 'u', 'x', 'X']));
    }
    false
}

/// Whether zsh's `printf`, or `print -f`, given these words may read an argument as arithmetic,
/// where a subscript runs its `$(…)` (`printf %d 'path[$(…)]'`, and `printf %d x` with x's
/// value): it has arguments, and its format has a conversion that takes a number (`%d`, `%x`,
/// `%f`…), a `*` width, or `%n`, which stores into a name; or the format is only known when it
/// runs. bash's take only numbers. A `%` an escape spells (`\x25d`) is text.
fn formats_numbers(command: &str, words: &[Word]) -> bool {
    let mut i = 0;
    // Where the format is, and, for `print -f%d`, the format written on the flag.
    let (at, written) = loop {
        let Some(word) = words.get(i) else {
            return false;
        };
        let text = word.text.as_str();
        if command == "print" {
            // `print` reads a format only after `-f`: a word only known when it runs may be one
            // of its flags only if it may start with `-` (see [`may_store`]).
            if !word.known() {
                return may_store(command, &words[i..=i]) && words.len() > i + 1;
            }
            if text == "--" || text == "-" || !text.starts_with('-') {
                return false;
            }
            // `-f fmt`, `-rf fmt`, `-f%d`.
            if let Some((_, attached)) = text.split_once('f') {
                if attached.is_empty() {
                    break (i + 1, None);
                }
                break (i, Some(attached));
            }
            i += 1 + usize::from(text.ends_with(['C', 'u', 'x', 'X']));
        } else {
            // `printf -v name fmt …`, `printf -- fmt …`.
            match text {
                _ if !word.known() => break (i, None),
                "--" => break (i + 1, None),
                "-v" => i += 2,
                _ if text.starts_with("-v") => i += 1,
                _ => break (i, None),
            }
        }
    };
    // With no arguments, nothing is read as a number.
    if words.len() <= at + 1 {
        return false;
    }
    match written {
        Some(format) => converts_numbers(format),
        None => !words[at].known() || converts_numbers(&words[at].text),
    }
}

/// Whether a `printf` format has a conversion other than `%s`, `%b`, `%q`, `%c` and `%%`, or a
/// `*` width or precision.
fn converts_numbers(format: &str) -> bool {
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            continue;
        }
        let mut first = true;
        loop {
            match chars.next() {
                None => return false,
                Some('%') if first => break,
                Some('*') => return true,
                Some('-' | '+' | ' ' | '#' | '0'..='9' | '\'' | '.' | '$' | 'h' | 'l' | 'L') => {}
                Some('s' | 'b' | 'q' | 'c') => break,
                Some(_) => return true,
            }
            first = false;
        }
    }
    false
}

/// Whether `words` run a builtin of [`EVALUATORS`] (in the command's place, maybe after
/// `builtin`, `command` or another of [`after_builtin`]'s) in a way that evaluates: `printf` and
/// `print` only where they may store (see [`may_store`]) or format numbers (see
/// [`formats_numbers`]), `declare` and its kin, `read` and `[[` only where a word may be a name
/// with a subscript or an arithmetic test, and `test` with `-v`. zsh reads a count as arithmetic:
/// `repeat`'s, and what `shift`, `exit`, `return`, `break`, `continue` and `logout` are given,
/// unless it's surely a number (see [`is_number`]).
fn evaluates(words: &[Word]) -> bool {
    let at = after_builtin(words);
    let repeats = words[..at].windows(2).any(|pair| {
        pair[0].kind == WordKind::Fixed && pair[0].text == "repeat" && !is_number(&pair[1])
    });
    if repeats {
        return true;
    }
    let Some(command) = words.get(at).filter(|w| w.kind == WordKind::Fixed) else {
        return false;
    };
    let rest = &words[at + 1..];
    let unread = |w: &Word| !w.known() || w.text.contains('[');
    match command.text.as_str() {
        "printf" | "print" => {
            may_store(&command.text, rest) || formats_numbers(&command.text, rest)
        }
        "shift" | "exit" | "return" | "break" | "continue" | "logout" | "bye" => {
            rest.iter().any(|w| !is_number(w))
        }
        // A name with a subscript (`export 'a[$(…)]=1'`), a value read as an array's
        // (`declare -a 'x=([$(…)]=1)'`), or a flag that makes values arithmetic (`-i`, zsh's `-E`
        // and `-F`) or names (`-n`). `export X=$v` is one word, in bash and zsh, but not after
        // `command` or `builtin`, where bash splits it.
        "declare" | "typeset" | "local" | "readonly" | "export" => rest.iter().any(|w| {
            let plain = at == 0 && !w.filled_in && is_assignment(&w.text);
            !(w.known() || plain)
                || sets_integer(&w.text)
                || w.text.contains('[')
                || w.text
                    .split_once('=')
                    .is_some_and(|(_, v)| v.starts_with('('))
                || (w.text.starts_with(['-', '+']) && w.text.contains(['i', 'E', 'F', 'n']))
        }),
        // Names with a subscript.
        "read" | "mapfile" | "readarray" => rest.iter().any(|w| unread(w) || sets_integer(&w.text)),
        // Arithmetic tests and names, and a descriptor of `-t` that isn't surely a number (zsh
        // reads it as arithmetic: `[[ -t 'a[$(…)]' ]]`): and, where it doesn't end in `]]` (one
        // that never closes, or one after an assignment, where bash's `&&` ends it: `x=1 [[ a &&
        // b ]]`), anything.
        "[[" => {
            rest.last().is_none_or(|w| w.text != "]]")
                || rest.iter().any(|w| {
                    matches!(
                        w.text.as_str(),
                        "-eq" | "-ne" | "-lt" | "-le" | "-gt" | "-ge" | "-v" | "-R"
                    )
                })
                || tests_descriptor(rest)
        }
        // bash's `test -v 'a[$(…)]'` evaluates the subscript, and zsh's `test -t 'a[$(…)]'`; the
        // rest takes only numbers. A word only known when it runs may be `-v` (`V=-v; test "$V"
        // 'a[…]'`), where the word after it may be a name with a subscript.
        "test" | "[" => {
            tests_descriptor(rest)
                || rest.iter().enumerate().any(|(i, w)| {
                    matches!(w.text.as_str(), "-v" | "-R")
                        || (!w.known() && rest.get(i + 1).is_some_and(unread))
                })
        }
        name => EVALUATORS.contains(&name),
    }
}

/// Whether a test's words give `-t` a descriptor that isn't surely a number (`[ -t 1 ]` is):
/// zsh reads it as arithmetic, whose subscript runs its `$(…)` (`-t 'a[$(…)]'`).
fn tests_descriptor(rest: &[Word]) -> bool {
    rest.windows(2).any(|pair| {
        pair[0].text == "-t" && !is_number(&pair[1]) && !matches!(pair[1].text.as_str(), "]]" | "]")
    })
}

/// Whether `word` is surely a number, whose value as arithmetic is itself: digits, maybe after
/// `-`, or what only ever holds one (`$?`, `$#`, `$$`, `$!`, `$((…))`).
fn is_number(word: &Word) -> bool {
    let digits = word.text.strip_prefix('-').unwrap_or(&word.text);
    if word.known() {
        return !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit());
    }
    word.kind == WordKind::Dynamic
        && !word.filled_in
        && matches!(word.text.as_str(), "$?" | "$#" | "$$" | "$!" | "$((…))")
}

/// The commands that the substitutions written in `text` run when the shell expands it again.
/// Text that isn't whole code (an unclosed `$(`) is just text: only a reason Trek can't read it
/// other than that counts.
fn substituted(text: &str) -> Line {
    const SYNTAX: &[Opaque] = &[
        Opaque::OpenBracket,
        Opaque::OpenQuote,
        Opaque::OpenBacktick,
        Opaque::LoneBackslash,
        Opaque::OpenHeredoc,
    ];
    let chars: Vec<char> = text.chars().collect();
    let mut p = Parser::new(&chars, 1);
    // `$((…))` read as commands, then as text: each reads the rest of the text again, so only
    // so many are.
    let mut read_as_text = 0;
    while let Some(c) = p.peek(0) {
        let mut ignored = String::new();
        match c {
            // As the shell reads it again, in a subscript: as in double quotes, so a `$'` is just
            // text and a `$(` after it runs.
            '$' => {
                let at = p.pos;
                let kept = p.seen.arithmetic_text.len();
                let _ = p.dollar(&mut ignored, true);
                // A `$((…))` read as commands, with a substitution in it, may be arithmetic, which
                // a `#` or a quote doesn't hide it from (see `Seen::arithmetic_text`): what it
                // holds is read as text too.
                let opened = p.chars.get(at + 1..at + 3) == Some(&['(', '('][..]);
                if opened && p.seen.arithmetic_text.len() > kept {
                    read_as_text += 1;
                    if read_as_text > MAX_BRACKETS {
                        p.fail(Opaque::TooDeep);
                        break;
                    }
                    p.pos = at + 3;
                }
            }
            '`' => p.backtick(&mut ignored),
            _ => p.pos += 1,
        }
    }
    let mut out = Line::default();
    if let Some(why) = p.opaque.filter(|why| !SYNTAX.contains(why)) {
        out.not_read(why, false);
    }
    for part in std::mem::take(&mut p.parts) {
        follow(part, &mut out, 1);
    }
    out
}

fn parse_cmd_at(line: &str, depth: usize) -> Line {
    let mut out = Line::default();
    if depth > MAX_DEPTH {
        out.opaque = Some(Opaque::TooDeep);
        return out;
    }
    for part in read_cmd(line) {
        follow(part, &mut out, depth);
    }
    out
}

/// A cmd.exe line's simple commands. cmd.exe joins commands with `&`, `&&`, `||` and `|`, and
/// groups them in brackets; outside quotes `^` keeps the next character as it is (`d^el` is
/// `del`, `^&` an ampersand); `%NAME%`, and `!NAME!` with delayed expansion, is only known when
/// it runs, in quotes too; a command's name ends at `/`, `,`, `;` and `=` as well as a space
/// (`del/q x` runs `del`); a leading `@` only keeps it from being echoed. `if`, `for`, `call` and
/// `start` run a command given in their words, and `do` and `else` begin one.
fn read_cmd(line: &str) -> Vec<Part> {
    struct Reader {
        parts: Vec<Part>,
        part: Part,
        text: String,
        kind: WordKind,
        /// A word has begun (`""` is one, empty).
        open: bool,
        /// The word being read is a redirect's file (`true`: output), not an argument.
        redirect: Option<bool>,
    }
    impl Reader {
        fn end_word(&mut self) {
            if !self.open {
                return;
            }
            self.open = false;
            let word = Word {
                text: std::mem::take(&mut self.text),
                kind: std::mem::replace(&mut self.kind, WordKind::Fixed),
                raw: None,
                one_word: None,
                filled_in: false,
                held: false,
            };
            match self.redirect.take() {
                Some(true) if word.text.eq_ignore_ascii_case("nul") => {}
                Some(true) => self.part.writes = true,
                Some(false) => self.part.reads.push(word),
                None => self.part.words.push(word),
            }
        }
        fn end_part(&mut self) {
            self.end_word();
            let mut done = std::mem::take(&mut self.part);
            while let Some(first) = done.words.first_mut() {
                if let Some(rest) = first.text.strip_prefix('@') {
                    first.text = rest.to_string();
                }
                let opens = matches!(first.text.to_ascii_lowercase().as_str(), "do" | "else");
                if first.text.is_empty() || opens {
                    work::spend(done.words.len());
                    done.words.remove(0);
                    continue;
                }
                break;
            }
            if done
                .program()
                .is_some_and(|p| matches!(p.as_str(), "if" | "for" | "call" | "start"))
            {
                done.wraps_from = Some(1);
            }
            if !done.words.is_empty() {
                self.parts.push(done);
            }
        }
    }
    let chars: Vec<char> = line.chars().collect();
    let mut r = Reader {
        parts: vec![],
        part: Part::default(),
        text: String::new(),
        kind: WordKind::Fixed,
        open: false,
        redirect: None,
    };
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        work::spend(if matches!(c, '%' | '!') { 16 } else { 2 });
        // A variable is put in before cmd.exe reads anything else, in quotes too.
        if matches!(c, '%' | '!')
            && let Some(len) = cmd_variable(&chars[i..])
        {
            r.text.extend(&chars[i..i + len]);
            r.kind = WordKind::Dynamic;
            r.open = true;
            i += len;
            continue;
        }
        if quoted {
            if c == '"' {
                quoted = false;
            } else {
                r.text.push(c);
            }
            i += 1;
            continue;
        }
        // Still reading the command's own name.
        let in_name = r.part.words.is_empty() && r.redirect.is_none();
        match c {
            '"' => {
                quoted = true;
                r.open = true;
                i += 1;
            }
            '^' => {
                if let Some(&next) = chars.get(i + 1).filter(|n| !matches!(n, '\n' | '\r')) {
                    r.text.push(next);
                    r.open = true;
                }
                i += 2;
            }
            '&' | '|' => {
                r.end_part();
                i += if chars.get(i + 1) == Some(&c) { 2 } else { 1 };
            }
            '(' | ')' | '\n' | '\r' => {
                r.end_part();
                i += 1;
            }
            '>' | '<' => {
                // `2>`: the digits before it name a stream, not an argument.
                if r.open && r.kind == WordKind::Fixed && r.text.chars().all(|d| d.is_ascii_digit())
                {
                    r.text.clear();
                    r.open = false;
                } else {
                    r.end_word();
                }
                i += 1;
                if c == '>' && chars.get(i) == Some(&'>') {
                    i += 1;
                }
                // `>&2` goes to another stream, not a file.
                if chars.get(i) == Some(&'&') {
                    i += 1;
                    while chars.get(i).is_some_and(|d| d.is_ascii_digit()) {
                        i += 1;
                    }
                    continue;
                }
                r.redirect = Some(c == '>');
            }
            c if c.is_whitespace() => {
                r.end_word();
                i += 1;
            }
            ',' | ';' | '=' if in_name => {
                r.end_word();
                i += 1;
            }
            '/' if in_name && r.open => {
                r.end_word();
                r.text.push('/');
                r.open = true;
                i += 1;
            }
            _ => {
                r.text.push(c);
                r.open = true;
                i += 1;
            }
        }
    }
    r.end_part();
    r.parts
}

/// How long the variable at the start of `chars` is, if one is: `%NAME%` (any name), or
/// `!NAME!` (a plain one, as delayed expansion reads it). `%%` and a lone `%` aren't.
fn cmd_variable(chars: &[char]) -> Option<usize> {
    let mark = *chars.first()?;
    let len = chars[1..]
        .iter()
        .take(128)
        .position(|&c| c == mark || c == '\n')?;
    let name = &chars[1..1 + len];
    let plain = name
        .iter()
        .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '~'));
    (chars.get(1 + len) == Some(&mark) && !name.is_empty() && (mark == '%' || plain))
        .then_some(len + 2)
}

fn parse_at(line: &str, depth: usize) -> Line {
    let mut out = Line::default();
    if depth > MAX_DEPTH {
        out.opaque = Some(Opaque::TooDeep);
        return out;
    }
    let (parts, opaque, seen) = read_all(line, depth, 0);
    if let Some(why) = opaque {
        out.not_read(why, false);
    }
    out.seen = seen;
    for part in parts {
        follow(part, &mut out, depth);
    }
    out
}

/// A line's simple commands, as written (what they run inside them is `follow`'s), and what
/// reading it noticed. `waiting`: the here-documents waiting outside it, as outside a
/// backtick's text (see [`Parser::waiting_outside`]).
fn read_all(line: &str, depth: usize, waiting: usize) -> (Vec<Part>, Option<Opaque>, Seen) {
    let (mut parts, mut opaque, mut seen) = read_all_chars(line.chars().collect(), depth, waiting);
    // bash and zsh read a carriage return as a character of a word (`if\r[[ a || cmd ]]` and
    // `cat <<EOF x\r; cmd` run cmd), and PowerShell as a line's end: read the line both ways,
    // the second with `␍` for it.
    if line.contains('\r') {
        let chars = line.chars().map(|c| if c == '\r' { '␍' } else { c });
        let (more, why, also) = read_all_chars(chars.collect(), depth, waiting);
        parts.extend(more);
        opaque = opaque.or(why);
        seen.add(also);
    }
    (parts, opaque, seen)
}

fn read_all_chars(
    chars: Vec<char>,
    depth: usize,
    waiting: usize,
) -> (Vec<Part>, Option<Opaque>, Seen) {
    let mut p = Parser::new(&chars, depth);
    p.waiting_outside = waiting;
    p.list(None);
    if !p.pending.is_empty() {
        p.fail(Opaque::OpenHeredoc);
    }
    let bodies = std::mem::take(&mut p.bodies);
    let mut parts = std::mem::take(&mut p.parts);
    for part in &mut parts {
        if let Some(body) = part.heredoc.take().and_then(|i| bodies.get(i).cloned()) {
            part.stdin = body;
        }
    }
    (parts, p.opaque, p.seen)
}

struct Parser<'a> {
    chars: &'a [char],
    pos: usize,
    depth: usize,
    /// Brackets open right now: a line built to run the stack out reads as opaque instead.
    nesting: usize,
    parts: Vec<Part>,
    opaque: Option<Opaque>,
    /// Here-documents waiting for the end of their line.
    pending: Vec<Pending>,
    bodies: Vec<Option<Word>>,
    /// `case` commands open in the list being read.
    cases: usize,
    /// A `case` pattern comes next (after `case x in`, or after `;;`), not a command.
    pattern_next: bool,
    /// The command being read began with the reserved word `time`, whose flags come next.
    after_time: bool,
    /// What reading it noticed.
    seen: Seen,
    /// `$((…))` read as arithmetic, one inside another, right now (see [`Parser::arithmetic`]).
    arithmetic_open: usize,
    /// `$((…))` or `((…))` read as commands, one inside another, right now: only the outermost
    /// one's text is kept, and it holds the others' (see `Seen::arithmetic_text`). A
    /// here-document opened in one leaves the line unread (see [`Parser::heredoc`]).
    arithmetic_as_commands_open: usize,
    /// Arrays being written (`a=(…)`), one inside another, right now.
    arrays_open: usize,
    /// Of those, the ones whose own brackets are being read: not inside a substitution in one,
    /// where commands are a list of their own (see [`Parser::redirect`]).
    arrays_here: usize,
    /// The command being read began with the reserved word `function`: its names come next.
    function_head: bool,
    /// The command being read is a `[[ … ]]` test that has closed. A word after it, past any
    /// redirects, starts a command: zsh's short `if [[ a ]] >f cmd` runs cmd (bash rejects it).
    test_closed: bool,
    /// Something before the command's first word makes bash read no word there as reserved:
    /// a redirect (`>f [[ a || cmd ]]` and `>f for x || cmd` run cmd), a flag of `time`
    /// (`time -p`, which zsh reads as a program), or `coproc`, a program in bash 3.2. (So does
    /// an assignment, in both shells.) zsh still reads a test, a loop or braces after a
    /// redirect: a `[[` there starts a command of zsh's (see `zsh_from`).
    prefixed: bool,
    /// The word just read ends in a `}` that zsh may take as a brace's close (see
    /// [`Parser::word`]).
    closed_brace: bool,
    /// Where, in the command being read, zsh starts a command that bash doesn't, and the
    /// here-documents waiting there: at a `[[` that zsh reads as a test and bash as a program's
    /// name (see `prefixed`, and zsh's `repeat 3 [[ a ]]`), after a `]]` that closes zsh's test
    /// (`]]}` in [`Parser::test`]), or after a `}` that closes zsh's braces (see
    /// [`Parser::word`]). The command is read as bash reads it, its words all its own
    /// (`eval : a} '; cmd'` runs cmd in bash), and the text from there to the end of its list
    /// again as zsh reads it (see `zsh_starts` and [`Parser::read_again`]).
    zsh_from: Option<(usize, Vec<Pending>)>,
    /// Those places, in the list being read, to read again once it ends; and the places where
    /// bash and zsh may end arithmetic that Trek reads as commands (see [`Parser::skip_comment`]).
    zsh_starts: Vec<(usize, Vec<Pending>)>,
    /// Where `chars` starts in the text the reading began with: a reading again (see
    /// [`Parser::read_again`]) reads part of it.
    base: usize,
    /// The readings again done so far of that text, from where to where, with which
    /// here-documents waiting: a reading inside one finds the places the line did.
    readings_done: std::collections::HashSet<(usize, usize, Vec<Pending>)>,
    /// How many more places to read again this reading may note (see [`MAX_PLACES`]).
    places_left: usize,
    /// Whether the text ends before the line does: a reading again of a list in brackets, which
    /// ends at their `)`. What runs on past that end isn't in it.
    cut: bool,
    /// The here-documents waiting outside the text being read: set aside until a substitution
    /// ends (see [`Parser::bracketed`]), outside a backtick's or a here-document's text, or
    /// outside a part of the line read again. They count against [`MAX_PENDING`] too.
    waiting_outside: usize,
}

/// What a `$…` stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expansion {
    /// Not an expansion: a lone `$` is a dollar.
    None,
    /// Text only known when it runs that is never split: `$'…'`, `$"…"`.
    One,
    /// Text only known when it runs: one word in double quotes, any number outside them.
    Text,
    /// Maybe several words even in double quotes: `"$@"`, `"${a[@]}"`, zsh's `"${(f)x}"`.
    Words,
}

/// What ends a word written plainly (see [`Parser::word`]).
const WORD_ENDS: &[char] = &[' ', '\t', '\n', '\r', ';', '&', '|', '(', ')', '<', '>'];

/// Words that open or join a compound command rather than name a program.
const RESERVED: &[&str] = &[
    "if", "then", "elif", "else", "fi", "do", "done", "while", "until", "esac", "!", "time",
    "coproc",
];

impl<'a> Parser<'a> {
    fn new(chars: &'a [char], depth: usize) -> Parser<'a> {
        Parser {
            chars,
            pos: 0,
            depth,
            nesting: 0,
            parts: vec![],
            opaque: None,
            pending: vec![],
            bodies: vec![],
            cases: 0,
            pattern_next: false,
            after_time: false,
            seen: Seen::default(),
            arithmetic_open: 0,
            arithmetic_as_commands_open: 0,
            arrays_open: 0,
            arrays_here: 0,
            function_head: false,
            test_closed: false,
            prefixed: false,
            closed_brace: false,
            zsh_from: None,
            zsh_starts: vec![],
            base: 0,
            readings_done: std::collections::HashSet::new(),
            places_left: MAX_PLACES,
            cut: false,
            waiting_outside: 0,
        }
    }

    /// The here-documents waiting here and outside, which [`MAX_PENDING`] limits.
    fn waiting(&self) -> usize {
        self.pending.len() + self.waiting_outside
    }

    fn peek(&self, ahead: usize) -> Option<char> {
        work::spend(1);
        self.chars.get(self.pos + ahead).copied()
    }

    fn fail(&mut self, why: Opaque) {
        self.opaque.get_or_insert(why);
    }

    /// Commands, up to `close` (`$(…)`, a subshell) or the end.
    fn list(&mut self, close: Option<char>) {
        if self.nesting >= MAX_BRACKETS {
            self.fail(Opaque::TooDeep);
            self.pos = self.chars.len();
            return;
        }
        self.nesting += 1;
        // A bracket's commands are a list of their own: a `case` in it ends in it.
        let cases = std::mem::replace(&mut self.cases, 0);
        let pattern_next = std::mem::replace(&mut self.pattern_next, false);
        // A test closed out here still is when the bracket ends: `if [[ a ]] >$(b) cmd`. So is
        // a redirect read here (`>$(b) [[ a`), and a place where zsh starts a command.
        let test_closed = std::mem::replace(&mut self.test_closed, false);
        let prefixed = std::mem::replace(&mut self.prefixed, false);
        let zsh_from = self.zsh_from.take();
        let zsh_starts = std::mem::take(&mut self.zsh_starts);
        self.list_inside(close);
        self.cases = cases;
        self.pattern_next = pattern_next;
        self.test_closed = test_closed;
        self.prefixed = prefixed;
        self.zsh_from = zsh_from;
        // zsh's reading from a place where it starts a command goes on past bash's end of it
        // (`if >f [[ a ]] if [[ b && c ]] cmd`): to the end of the list, before its `)`.
        let end = if close.is_some() && self.pos > 0 && self.chars[self.pos - 1] == ')' {
            self.pos - 1
        } else {
            self.pos
        };
        for (from, pending) in std::mem::replace(&mut self.zsh_starts, zsh_starts) {
            self.read_again(from, end, pending);
        }
        self.nesting -= 1;
    }

    /// The commands of a substitution (`$(…)`, `<(…)`, zsh's `=(…)`), or of arithmetic Trek
    /// reads as commands, up to its `)`. A here-document that starts in one ends in it: bash and
    /// zsh don't take its text from the lines after it (`echo $(cat <<EOF)` runs the next line,
    /// and in `$(( 1<<EOF ))` the `<<` is a shift). One that doesn't end leaves the line unread,
    /// and the lines after it are read as commands. (A subshell's here-document does take the
    /// lines after it: `(cat <<EOF)`.)
    ///
    /// The shells read a substitution whole before the here-documents waiting from before it:
    /// those take their text from the lines after the one it ends on (`cat <<EOF; x=$(a` …
    /// `)`), not from its own.
    fn substitution(&mut self) {
        self.bracketed(true);
    }

    /// The commands up to a `)`, as [`Parser::substitution`] reads them; where `waits` is false,
    /// a subshell's (a `((` command that isn't arithmetic), where the here-documents waiting from
    /// before it take their text from its first line's end, as they would from a line's.
    fn bracketed(&mut self, waits: bool) {
        let first = self.bodies.len();
        let arrays_here = std::mem::replace(&mut self.arrays_here, 0);
        let waiting = if waits {
            std::mem::take(&mut self.pending)
        } else {
            vec![]
        };
        self.waiting_outside += waiting.len();
        self.list(Some(')'));
        self.waiting_outside -= waiting.len();
        self.arrays_here = arrays_here;
        let inside = |&(_, _, _, slot, _): &Pending| slot >= first;
        if self.pending.iter().any(inside) {
            self.fail(Opaque::HeredocLeavesBrackets);
            self.pending.retain(|pending| !inside(pending));
        }
        if waits {
            self.pending = waiting;
        }
    }

    fn list_inside(&mut self, close: Option<char>) {
        let mut cur = Part::default();
        // The command being read began with the reserved word `case`, written plainly.
        let mut case_head = false;
        // The command being read began with zsh's reserved word `repeat`, written plainly.
        let mut repeat_head = false;
        loop {
            self.skip_blanks();
            let Some(c) = self.peek(0) else {
                if close.is_some() {
                    self.fail(Opaque::OpenBracket);
                }
                self.finish(&mut cur);
                return;
            };
            if self.pattern_next && !matches!(c, '\n' | '\r' | '#') && self.case_pattern() {
                continue;
            }
            match c {
                '#' => self.skip_comment(),
                '\n' | '\r' => {
                    self.finish(&mut cur);
                    self.pos += 1;
                    self.read_heredocs();
                }
                ';' => {
                    self.finish(&mut cur);
                    // `;;`, `;&`, `;;&` and zsh's `;|` end a `case` item: a pattern comes next.
                    let ends_item = matches!(self.peek(1), Some(';' | '&' | '|'));
                    while self.peek(0).is_some_and(|c| c == ';' || c == '&') {
                        self.pos += 1;
                    }
                    if ends_item && self.cases > 0 {
                        if self.peek(0) == Some('|') {
                            self.pos += 1;
                        }
                        self.pattern_next = true;
                    }
                }
                '&' if self.peek(1) == Some('>') => self.redirect(&mut cur),
                '&' | '|' => {
                    self.finish(&mut cur);
                    while self.peek(0).is_some_and(|c| c == '&' || c == '|') {
                        self.pos += 1;
                    }
                }
                '(' => {
                    // `(( x ))` evaluates x's value as arithmetic.
                    self.seen.evals |= self.peek(1) == Some('(');
                    if self.qualifier_runs_code() {
                        self.fail(Opaque::GlobQualifier);
                    }
                    // `f() …` defines a function; `a=(…)` writes an array, whose elements may be
                    // read as commands, but are values.
                    let array = self.pos > 0 && self.chars[self.pos - 1] == '=';
                    // `(( … ))` as a command is arithmetic, where `<<` is a shift; read as
                    // commands where `$(( … ))` would be (see [`Parser::arithmetic`]).
                    if !array
                        && self.peek(1) == Some('(')
                        && cur.words.is_empty()
                        && cur.assignments.is_empty()
                    {
                        self.finish(&mut cur);
                        if !self.arithmetic_command() {
                            self.arithmetic_as_commands(2);
                        }
                        continue;
                    }
                    let mut after = self.pos + 1;
                    while matches!(self.chars.get(after), Some(' ' | '\t')) {
                        after += 1;
                    }
                    if !array && self.chars.get(after) == Some(&')') && cur.assignments.is_empty() {
                        if cur.words.is_empty() {
                            // zsh's `() { … } a b`: a function with no name, run at once.
                            self.seen.any_function = true;
                        } else if !self.function_head {
                            // zsh's `f g () { … }` defines both.
                            for word in &cur.words {
                                self.seen.define(word);
                            }
                        }
                    }
                    self.finish(&mut cur);
                    self.pos += 1;
                    self.arrays_open += usize::from(array);
                    self.arrays_here += usize::from(array);
                    self.list(Some(')'));
                    self.arrays_open -= usize::from(array);
                    self.arrays_here -= usize::from(array);
                }
                ')' => {
                    self.finish(&mut cur);
                    self.pos += 1;
                    if close == Some(')') {
                        return;
                    }
                }
                // Process substitution, and zsh's `=(…)`, which names a file of its output (a word
                // reaches here only at its start: `a=(…)` is an array).
                '<' | '>' | '=' if self.peek(1) == Some('(') => {
                    self.pos += 2;
                    self.substitution();
                    cur.words.push(Word::dynamic(format!("{c}(…)")));
                }
                '<' | '>' => self.redirect(&mut cur),
                _ if self.starts_with_fd() => self.redirect(&mut cur),
                _ => {
                    if self.test_closed {
                        self.finish(&mut cur);
                    }
                    let at = self.pos;
                    let word = self.word();
                    let closes_brace = self.closed_brace;
                    // Reserved words are only reserved when written plainly: `'case'` is a program.
                    // A backslash-newline may be in one (see [`Parser::plain_at`]).
                    let plain = |text: &str| {
                        self.plain_at(at, text)
                            .is_some_and(|end| self.past_joins(end) == self.pos)
                    };
                    let plainly = plain(&word.text);
                    // A `}` by itself closes braces in both shells, or is a word in bash and
                    // starts a command in zsh (see [`Parser::take_word`]).
                    let brace = plainly && word.text == "}";
                    let (is_case, is_in) = (plain("case"), plain("in"));
                    let (is_test, is_repeat) = (plain("[["), plain("repeat"));
                    let began = cur.words.is_empty();
                    self.take_word(word, plainly, &mut cur);
                    if began && cur.words.len() == 1 {
                        // After an assignment bash and zsh read `[[` and `case` as programs'
                        // names, and an `||` after them as their own (`x=1 [[ a || cmd ]]` runs
                        // cmd in bash). After a redirect, a flag of `time` or `coproc`, bash does,
                        // and zsh reads a test (`if >f [[ a || b ]] cmd` runs cmd): read as bash
                        // reads it, and from the `[[` again as zsh does (see `zsh_from`). A
                        // `case`'s items are commands to both.
                        let reserved = cur.assignments.is_empty() && !self.prefixed;
                        case_head = is_case && reserved;
                        repeat_head = is_repeat && cur.assignments.is_empty();
                        if is_test && reserved {
                            self.test(&mut cur);
                        } else if is_test && cur.assignments.is_empty() {
                            self.zsh_starts_at(at);
                        }
                    } else if case_head && cur.words.len() == 3 {
                        case_head = false;
                        // `case x in`: what follows is a pattern, not a command.
                        if is_in {
                            self.finish(&mut cur);
                            self.cases += 1;
                            self.pattern_next = true;
                        }
                    } else if repeat_head && cur.words.len() == 3 {
                        // zsh's `repeat 3 cmd` runs cmd, a test or braces too (`if repeat 1
                        // [[ a || b ]] cmd`), where bash reads the words of a program's.
                        repeat_head = false;
                        self.zsh_starts_at(at);
                    }
                    // zsh's `if { echo a} cmd` runs cmd: the `}` closed the braces, and the
                    // command with them. bash reads on.
                    if closes_brace && !brace {
                        self.zsh_starts_at(self.pos);
                    }
                }
            }
        }
    }

    /// Whether the cursor starts a word: nothing is written right before it.
    fn starts_word(&self) -> bool {
        self.pos == 0
            || matches!(
                self.chars[self.pos - 1],
                ' ' | '\t' | '\n' | '\r' | ';' | '&' | '|' | '(' | ')'
            )
    }

    /// Whether the bracket at the cursor is zsh's glob qualifiers that run code: written right
    /// after a word (`*(e:'rm x':)`, `*(+f)`), not after `=` (an array) and with no `|` in it (a
    /// pattern's alternatives).
    fn qualifier_runs_code(&self) -> bool {
        if self.starts_word() || self.chars[self.pos - 1] == '=' {
            return false;
        }
        // `if(true)`, `while(…)`: a reserved word before a subshell.
        let before: String = self.chars[..self.pos]
            .iter()
            .rev()
            .take_while(|c| !c.is_whitespace() && !matches!(c, ';' | '&' | '|' | '(' | ')'))
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        if RESERVED.contains(&before.as_str()) {
            return false;
        }
        let mut depth = 0usize;
        let mut quote = None;
        let mut code = false;
        for (i, &c) in self.chars[self.pos..].iter().enumerate() {
            work::spend(1);
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), _) => {}
                (None, '\'' | '"') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        return code;
                    }
                }
                (None, '|') if depth == 1 => return false,
                (None, 'e' | '+') if depth == 1 => code = true,
                _ => {}
            }
            if i > 4096 {
                break;
            }
        }
        code
    }

    /// A `case` item's patterns, up to their `)`: `a|b)`, `(*)`. They're matched, not run, though
    /// a substitution in one runs, and its commands are read as any others. `esac` ends the case.
    /// `false`: what's here isn't a pattern after all, and is read as commands.
    fn case_pattern(&mut self) -> bool {
        self.pattern_next = false;
        let start = self.pos;
        if self.peek(0) == Some('(') {
            self.pos += 1;
            self.skip_blanks();
        }
        loop {
            let at = self.pos;
            let _ = self.word();
            if self.pos == at {
                break;
            }
            if at == start && self.chars[at..self.pos].iter().copied().eq("esac".chars()) {
                self.cases = self.cases.saturating_sub(1);
                return true;
            }
            self.skip_blanks();
            match self.peek(0) {
                Some('|') => {
                    self.pos += 1;
                    self.skip_blanks();
                }
                Some(')') => {
                    self.pos += 1;
                    return true;
                }
                _ => break,
            }
        }
        // Not a pattern: read it again as commands.
        self.pos = start;
        false
    }

    /// A word of the command being read, `plain` if it's written with no quote or escape: only
    /// then is a reserved word or a brace one (`'if' [[ a || cmd ]]` and `\{ a || cmd` run cmd).
    fn take_word(&mut self, word: Word, plain: bool, cur: &mut Part) {
        let bare = word.kind == WordKind::Fixed;
        // `{ a; }` and `function f { a; }`: the brace starts a new command. After anything else
        // in a command but a function's name, bash reads it as a word (`eval : } '; cmd'` and
        // `>f { a || cmd; }` run cmd), and zsh may not (`if { true } cmd` runs cmd): the command
        // goes on, and what follows it is read again as zsh reads it (see `zsh_from`).
        if plain && (word.text == "{" || word.text == "}") {
            let begun = !cur.words.is_empty() || !cur.assignments.is_empty() || self.prefixed;
            if begun && !self.function_head {
                cur.words.push(word);
                self.zsh_starts_at(self.pos);
                return;
            }
            // zsh's `function { … } a b`: a function with no name, run at once.
            self.seen.any_function |= self.function_head && cur.words.len() == 1;
            self.finish(cur);
            return;
        }
        if cur.words.is_empty() {
            // bash's `time -p gh …`: the flag is time's, and the command comes after it. zsh
            // reads it as the command, and bash any flag but `-p`: a `[[` after it is a
            // program's name (see `prefixed`).
            let timed = std::mem::take(&mut self.after_time);
            if timed && bare && word.text.starts_with('-') {
                self.after_time = true;
                self.prefixed = true;
                return;
            }
            if is_assignment(&word.text) {
                cur.assignments.push(word);
                return;
            }
            if plain && RESERVED.contains(&word.text.as_str()) {
                if word.text == "esac" {
                    self.cases = self.cases.saturating_sub(1);
                }
                self.after_time = word.text == "time";
                // bash 3.2 has no `coproc`: it runs a program of that name.
                self.prefixed |= word.text == "coproc";
                return;
            }
            // `for x in a b`, up to its `do`: names and values, no command. After an assignment,
            // a redirect, a flag of `time` or `coproc`, bash reads `for` as a program's name
            // (`>f for x || cmd` runs cmd): its words are read as any command's, a loop's
            // values and body too.
            let reserved = cur.assignments.is_empty() && !self.prefixed;
            if plain && reserved && (word.text == "for" || word.text == "select") {
                self.loop_head();
                return;
            }
            self.function_head = plain && word.text == "function";
        } else if self.function_head {
            // `function f g { … }`: zsh defines both.
            self.seen.define(&word);
        }
        // An array's element is a value, as an assignment's is.
        if self.arrays_open > 0 {
            self.seen.held_value |= holds_dollar(&word);
            self.seen.held_escape |= word.text.contains('\\');
        }
        cur.words.push(word);
    }

    /// A `for` or `select` loop's head, up to its `do` (or, in zsh's `for x (a b) cmd`, its
    /// command, which follows at once): names and values, and no command but what a substitution
    /// in a value runs (`for x in $(…)`, `for x in <(…)`). A value that holds a quoted `$` is
    /// noted (see [`Word::held`]). `for ((…))` is arithmetic. With no `in`, the loop's body may
    /// follow its names at once: `for x do …; done`, zsh's `for x y do …` and `for x { … }`.
    fn loop_head(&mut self) {
        loop {
            self.skip_blanks();
            match self.peek(0) {
                None | Some(';' | '\n' | '(') => break,
                _ => {}
            }
            let at = self.pos;
            let word = self.word();
            // zsh ends a head with no `in` at `&&`, `|`, `&` or a redirect, and runs what follows
            // (`for x && cmd`; bash rejects it): read as commands.
            if self.pos == at {
                return;
            }
            // In braces zsh takes a name's last `}`, or a `}` by itself, as their close (`if { for
            // x} cmd`, `{ for x } && cmd`): read again from there as zsh does (see `zsh_from`).
            if self.closed_brace {
                self.zsh_starts_at(self.pos);
            }
            let plain = |text: &str| self.chars[at..self.pos].iter().copied().eq(text.chars());
            if plain("do") || plain("{") {
                self.pos = at;
                return;
            }
            if plain("in") {
                break;
            }
            self.seen.evals |= sets_integer(&word.text);
        }
        // Inside zsh's bracket of values, where a line may end.
        let mut values = false;
        while let Some(c) = self.peek(0) {
            match c {
                ';' | '\n' if !values => return,
                // Its quotes hide no `$(…)` from zsh: `for (( i='$(…)'; … ))`.
                '(' if !values && self.peek(1) == Some('(') => {
                    self.seen.evals = true;
                    let from = self.pos;
                    self.skip_brackets();
                    self.keep_arithmetic_text(from);
                    return;
                }
                '(' if !values => {
                    values = true;
                    self.pos += 1;
                }
                ')' if values => {
                    self.pos += 1;
                    return;
                }
                // zsh takes a here-document's text from the line after this one (`sh <<EOF; for
                // x (a` ⏎ `cmd`), as at a line's end.
                '\n' => {
                    self.pos += 1;
                    self.read_heredocs();
                }
                '<' | '>' if self.peek(1) == Some('(') => {
                    self.pos += 2;
                    self.substitution();
                }
                '=' if self.peek(1) == Some('(') && self.starts_word() => {
                    self.pos += 2;
                    self.substitution();
                }
                // Quotes and substitutions read whole: `for x in "a;b"`, `for x in $(…)`.
                '$' | '`' | '\'' | '"' | '\\' => {
                    let at = self.pos;
                    let word = self.word();
                    self.seen.held_value |= holds_dollar(&word);
                    self.seen.held_escape |= word.text.contains('\\');
                    if word.text.contains("$(") || word.text.contains('`') {
                        self.seen.loop_values.push(word.text);
                    }
                    if self.pos == at {
                        self.pos += 1;
                    }
                }
                _ => self.pos += 1,
            }
        }
        if values {
            self.fail(Opaque::OpenBracket);
        }
    }

    /// Past the brackets that open here, and what's between them, quotes and substitutions read
    /// whole: a bracket in quotes (`for x ("(") …`) neither opens nor closes one. One that never
    /// closes leaves the line unread.
    fn skip_brackets(&mut self) {
        let mut depth = 0usize;
        while let Some(c) = self.peek(0) {
            match c {
                '$' | '`' | '\'' | '"' | '\\' => {
                    let _ = self.word();
                    continue;
                }
                '(' => depth += 1,
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.pos += 1;
                        return;
                    }
                }
                _ => {}
            }
            self.pos += 1;
        }
        self.fail(Opaque::OpenBracket);
    }

    /// The rest of a `[[ … ]]` test, its `[[` read where both shells read a test (nothing but
    /// reserved words before it: see `prefixed`): its words, up to its first `]]` written
    /// plainly. In it `&&`, `||`, brackets, `<` and `>` are the test's own and end nothing
    /// (`[[ a && b ]]`, `[[ ( a ) ]]`), and a quoted or escaped `]]` (`']]'`, `\]\]`) doesn't end
    /// it. A word after its `]]`, past any redirects, is zsh's short form (`if [[ a ]] cmd`,
    /// `if [[ a ]] >f cmd`, and another test there: `if [[ a ]] if [[ b ]] cmd`): a command,
    /// read as one (see `test_closed`). bash rejects the line.
    ///
    /// A `)` that no `(` in the test opened ends it, as `;` does: bash reads `((…))`, `$((…))`,
    /// and in 3.2 `$(…)`, `<(…)` and `a=(…)` too, by counting brackets, so it closes the one the
    /// test is in, and the lines after it run (`$( [[ a )` + newline + `cmd`).
    fn test(&mut self, cur: &mut Part) {
        // The brackets the test opened, still open.
        let mut open = 0usize;
        loop {
            self.skip_blanks();
            let Some(c) = self.peek(0) else {
                return;
            };
            match c {
                // A test may go on over lines (`[[ a &&` … `b ]]`).
                '\n' | '\r' => {
                    self.pos += 1;
                    self.read_heredocs();
                    continue;
                }
                // bash reads a comment here. zsh may read the `#` as part of a pattern
                // (after `(` or `|`), end the test at its `]]` and run what follows.
                // Trek can't tell which.
                '#' if self.starts_word() => {
                    self.fail(Opaque::HashInTest);
                    self.skip_comment();
                    continue;
                }
                // `&&`, `||`, and a regex's `|` (`[[ $x =~ ^(a|b)$ ]]`).
                '&' | '|' => {
                    let two = self.peek(1) == Some(c);
                    let text = if two {
                        format!("{c}{c}")
                    } else {
                        c.to_string()
                    };
                    cur.words.push(Word::fixed(text));
                    self.pos += 1 + usize::from(two);
                    continue;
                }
                // bash runs a process substitution in a test: `[[ -e >(cmd) ]]`.
                '<' | '>' if self.peek(1) == Some('(') => {
                    self.pos += 2;
                    self.substitution();
                    cur.words.push(Word::dynamic(format!("{c}(…)")));
                    continue;
                }
                ')' if open == 0 => return,
                '<' | '>' | '(' | ')' => {
                    if c == '(' {
                        open += 1;
                    } else if c == ')' {
                        open -= 1;
                    }
                    cur.words.push(Word::fixed(c.to_string()));
                    self.pos += 1;
                    continue;
                }
                // Not in a test: where the shell stops, the list goes on.
                ';' => return,
                _ => {}
            }
            // Its first `]]` written plainly ends it, with a backslash-newline in it or not (`]\`
            // + newline + `]`). One with more after it is a word. In braces zsh splits a `}`
            // off it as their close (`{ [[ a ]]}`, see [`Parser::word`]), and the test ends
            // there, though not in bash: what follows is read again as zsh reads it (see
            // `zsh_from`), and here as bash does.
            if let Some(end) = self.plain_at(self.pos, "]]") {
                let after = self.chars.get(self.past_joins(end)).copied();
                if after.is_none_or(|c| WORD_ENDS.contains(&c)) {
                    self.pos = end;
                    cur.words.push(Word::fixed("]]"));
                    self.test_closed = true;
                    return;
                }
                if after == Some('}') {
                    self.zsh_starts_at(end);
                }
            }
            let at = self.pos;
            let word = self.word();
            if self.pos == at {
                self.pos += 1;
                continue;
            }
            cur.words.push(word);
        }
    }

    /// Past any backslash-newlines at `at`: bash and zsh take them out before they read words.
    fn past_joins(&self, mut at: usize) -> usize {
        while self.chars.get(at) == Some(&'\\') && self.chars.get(at + 1) == Some(&'\n') {
            at += 2;
        }
        at
    }

    /// Where `text` ends if it's written plainly at `at`: no quotes or escapes, though maybe with
    /// backslash-newlines in it, which the shells take out (`]\` + newline + `]` is `]]`).
    fn plain_at(&self, mut at: usize, text: &str) -> Option<usize> {
        for c in text.chars() {
            at = self.past_joins(at);
            if self.chars.get(at) != Some(&c) {
                return None;
            }
            at += 1;
        }
        Some(at)
    }

    fn finish(&mut self, cur: &mut Part) {
        self.after_time = false;
        self.function_head = false;
        self.test_closed = false;
        self.prefixed = false;
        work::spend(40);
        let done = std::mem::take(cur);
        if !(done.words.is_empty() && done.assignments.is_empty() && done.reads.is_empty()) {
            self.parts.push(done);
        }
        if let Some(start) = self.zsh_from.take() {
            self.zsh_starts.push(start);
        }
    }

    /// Past the comment at the cursor, to its line's end. In arithmetic Trek reads as commands
    /// (see `arithmetic_as_commands_open`) bash and zsh read no comment: they may end the
    /// arithmetic at a `))` in it and run what follows (`(( "1" #)); cmd`). What follows each is
    /// read again, to the end of the list, as a line of its own (see [`Parser::read_again`]).
    fn skip_comment(&mut self) {
        let in_arithmetic = self.arithmetic_as_commands_open > 0;
        while let Some(c) = self.peek(0).filter(|&c| c != '\n') {
            self.pos += 1;
            if in_arithmetic && c == ')' && self.peek(0) == Some(')') && self.take_place() {
                self.zsh_starts.push((self.pos + 1, self.pending.clone()));
            }
        }
    }

    /// Notes that zsh starts a command at `at` that bash doesn't, unless it has earlier in the
    /// command being read (see `zsh_from`).
    fn zsh_starts_at(&mut self, at: usize) {
        if self.zsh_from.is_none() && self.take_place() {
            self.zsh_from = Some((at, self.pending.clone()));
        }
    }

    /// Whether this reading may note one more place to read again (see [`MAX_PLACES`]). Past
    /// that the line is opaque: it would have more readings than a line may.
    fn take_place(&mut self) -> bool {
        if self.places_left == 0 {
            self.fail(Opaque::TooManyReadings);
            return false;
        }
        self.places_left -= 1;
        work::spend(16 * self.pending.len());
        true
    }

    /// The text from `from`, where zsh starts a command that bash doesn't (see `zsh_from`) or
    /// the shells may end arithmetic (see [`Parser::skip_comment`]), to `end`, the end of its
    /// list, read as a line of its own: what they run of it. The
    /// here-documents waiting at `from` (`pending`) take their text from the lines after it, as
    /// they do in the line, and so do those it opens, whose text is its commands' input (`if {
    /// a} sh <<EOF`). A reading inside it of what the line already read again isn't done twice,
    /// and a line with too many readings in all is opaque (see [`MAX_READINGS`]).
    fn read_again(&mut self, from: usize, end: usize, pending: Vec<Pending>) {
        let chars: &'a [char] = self.chars;
        let Some(text) = chars.get(from..end) else {
            // zsh's text of a here-document in brackets runs on past their `)`.
            self.fail(Opaque::HeredocPastBrackets);
            return;
        };
        if text.iter().all(|c| c.is_whitespace()) {
            return;
        }
        let waiting = pending
            .iter()
            .map(|(delim, strip, quoted, _, brace)| (delim.clone(), *strip, *quoted, 0, *brace));
        let key = (self.base + from, self.base + end, waiting.collect());
        if self.readings_done.contains(&key) {
            return;
        }
        let left = READINGS_LEFT.get();
        if left == 0 {
            self.fail(Opaque::TooManyReadings);
            return;
        }
        READINGS_LEFT.set(left - 1);
        self.readings_done.insert(key);
        work::spend(text.len() + 16 * pending.len());
        let mut p = Parser::new(text, self.depth);
        p.nesting = self.nesting + 1;
        p.waiting_outside = self.waiting_outside;
        p.base = self.base + from;
        p.cut = self.cut || end < chars.len();
        p.readings_done = std::mem::take(&mut self.readings_done);
        for (delim, strip, quoted, _, brace) in pending {
            p.pending
                .push((delim, strip, quoted, p.bodies.len(), brace));
            p.bodies.push(None);
        }
        p.list(None);
        // Their text would come from past the end, after the brackets' `)`.
        if p.cut && !p.pending.is_empty() {
            p.fail(Opaque::HeredocPastBrackets);
        }
        self.readings_done = std::mem::take(&mut p.readings_done);
        if let Some(why) = p.opaque {
            self.fail(why);
        }
        self.seen.add(std::mem::take(&mut p.seen));
        let bodies = std::mem::take(&mut p.bodies);
        for mut part in std::mem::take(&mut p.parts) {
            if let Some(body) = part.heredoc.take().and_then(|i| bodies.get(i).cloned()) {
                part.stdin = body;
            }
            self.parts.push(part);
        }
    }

    fn skip_blanks(&mut self) {
        while let Some(c) = self.peek(0) {
            if c == ' ' || c == '\t' {
                self.pos += 1;
            } else if c == '\\' && self.peek(1) == Some('\n') {
                self.pos += 2;
            } else {
                break;
            }
        }
    }

    /// `2>` and friends: digits right before a redirect, at a word's start.
    fn starts_with_fd(&self) -> bool {
        let mut i = 0;
        while self.peek(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        i > 0 && matches!(self.peek(i), Some('<' | '>'))
    }

    /// A redirect, and its file or here-document. One before a command's first word makes bash
    /// read no word there as reserved (see `prefixed`). In zsh, one whose word ends in a `}`
    /// that closes a brace (see [`Parser::word`]) ends the command: `if { a >f} cmd` (see
    /// `zsh_from`).
    fn redirect(&mut self, cur: &mut Part) {
        self.prefixed = true;
        self.closed_brace = false;
        self.redirect_word(cur);
        if self.closed_brace {
            self.zsh_starts_at(self.pos);
        }
    }

    fn redirect_word(&mut self, cur: &mut Part) {
        while self.peek(0).is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        let mut op = String::new();
        while let Some(c) = self.peek(0).filter(|c| matches!(c, '<' | '>' | '&' | '|')) {
            op.push(c);
            self.pos += 1;
        }
        if op == "<<" {
            let strip = self.peek(0) == Some('-');
            self.pos += usize::from(strip);
            // In an array's brackets (`a=(1 <<EOF)`, a subshell in them too) bash rejects the
            // line and runs the lines after it, and zsh rejects it all: neither takes their text
            // as a here-document's. A substitution in an array is a list of its own, where one
            // is a here-document (`a=( $(cat <<EOF` … `EOF` … `) )`).
            if self.arrays_here > 0 {
                self.skip_blanks();
                let _ = self.word();
                return;
            }
            return self.heredoc(strip, cur);
        }
        // `2>&-` closes a descriptor.
        if op.ends_with('&') && self.peek(0) == Some('-') {
            self.pos += 1;
            return;
        }
        self.skip_blanks();
        // `>&2`, `2>&1`: another descriptor, no file.
        let duplicate = op.ends_with('&') && op != "&>";
        let target = self.word();
        let writes_file = op.contains('>')
            && !(duplicate && target.text.chars().all(|c| c.is_ascii_digit()))
            && target.text != "/dev/null";
        if target.text.is_empty() {
            self.fail(Opaque::NoRedirectTarget);
        }
        cur.writes |= writes_file;
        if op == "<<<" {
            cur.stdin = Some(target);
        } else if op.starts_with('<') && !duplicate {
            cur.reads.push(target);
        }
    }

    fn heredoc(&mut self, strip: bool, cur: &mut Part) {
        self.skip_blanks();
        let start = self.pos;
        self.closed_brace = false;
        let word = self.word();
        let brace = self.closed_brace;
        // A quote or an escape in the word, not a backslash-newline: the shells take that out
        // first (`<<EO\` + newline + `F` is `<<EOF`).
        let written = &self.chars[start..self.pos];
        let quoted = written.iter().enumerate().any(|(i, c)| match c {
            '\'' | '"' => true,
            '\\' => written.get(i + 1) != Some(&'\n'),
            _ => false,
        });
        // In arithmetic read as commands, bash and zsh may read the `<<` as a shift all the
        // same: no here-document, and its lines run (`(( "1" <<EOF ))` + newline + `cmd`). Or
        // bash ends the arithmetic at a `))` in its text, and runs what follows.
        if self.arithmetic_as_commands_open > 0 {
            self.fail(Opaque::HeredocInArithmetic);
        }
        if self.waiting() >= MAX_PENDING {
            self.fail(Opaque::TooManyHeredocs);
            return;
        }
        let slot = self.bodies.len();
        self.bodies.push(None);
        cur.heredoc = Some(slot);
        self.pending
            .push((word.text.into(), strip, quoted, slot, brace));
    }

    /// The bodies of the here-documents this line opened. In braces zsh takes a delimiter's last
    /// `}`, written plainly, as their close (`{ cat <<EOF}`, `<<'EOF'}` too), and the word without
    /// it as the delimiter; bash takes the whole word. A reading again may start in braces it
    /// doesn't see, so any such `}` counts. A body is bash's, up to the whole word, or zsh's where
    /// that runs on past it: the program's input either way, and expanded unless quoted. zsh
    /// reads on as commands after its delimiter, before bash's or after it: what follows is read
    /// again as a line of its own (see [`Parser::read_again`]), the here-documents after this one
    /// waiting.
    fn read_heredocs(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        for (at, (delim, strip, quoted, slot, brace)) in pending.iter().cloned().enumerate() {
            let zsh_delim = delim
                .strip_suffix('}')
                .filter(|zsh| brace && !zsh.is_empty());
            // Where zsh reads on: the newline after its delimiter's line.
            let mut zsh_end = None;
            let mut body = String::new();
            let mut closed = false;
            while let Some((line, next)) = self.heredoc_line(self.pos, strip, !quoted, usize::MAX) {
                self.pos = next;
                if line == *delim {
                    closed = true;
                    break;
                }
                if zsh_end.is_none() && zsh_delim == Some(line.as_str()) {
                    zsh_end = self.newline_before(next);
                }
                body.push_str(&line);
                body.push('\n');
            }
            if !closed {
                self.fail(Opaque::OpenHeredoc);
            }
            if let Some(zsh) = zsh_delim.filter(|_| closed && zsh_end.is_none()) {
                let (more, end) = self.zsh_runs_on(zsh, strip, !quoted);
                body.push_str(&delim);
                body.push('\n');
                body.push_str(&more);
                zsh_end = end;
            }
            if let Some(end) = zsh_end.filter(|_| self.take_place()) {
                self.zsh_starts.push((end, pending[at + 1..].to_vec()));
            }
            if !quoted {
                // The ones after it on the line wait while it is expanded.
                self.expand_body(&body, pending.len() - at - 1);
            }
            // Unquoted, the shell expands it first, and what it runs is only known then.
            let dynamic = !quoted && (body.contains('$') || body.contains('`'));
            let held = !dynamic && (body.contains('$') || body.contains('`'));
            self.bodies[slot] = Some(if dynamic {
                Word::dynamic(body)
            } else {
                Word {
                    held,
                    ..Word::fixed(body)
                }
            });
        }
    }

    /// The line of a here-document's text at `at`, as the shells match it with the delimiter and
    /// keep it, and where the next starts; None at the text's end. With `strip` (`<<-`) its
    /// leading tabs go. With `joins` (an unquoted delimiter) a backslash-newline is taken out and
    /// the line runs on, the tabs after it kept: `E\` + newline + `OF` is `EOF`. In a text that
    /// ends before the line does (see `cut`), a last line with no newline after it goes on past
    /// that end (`EOF)`), so it is None too. Past `limit` characters it stops, where the next
    /// would start one past `limit`.
    fn heredoc_line(
        &self,
        mut at: usize,
        strip: bool,
        joins: bool,
        limit: usize,
    ) -> Option<(String, usize)> {
        let start = at;
        if at >= self.chars.len() {
            return None;
        }
        if strip {
            while self.chars.get(at) == Some(&'\t') && at - start <= limit {
                at += 1;
            }
        }
        let mut line = String::new();
        // The backslashes the line ends with: after an odd number, the last escapes a newline.
        let mut backslashes = 0usize;
        let mut ended = false;
        while let Some(&c) = self.chars.get(at) {
            if at - start > limit {
                break;
            }
            at += 1;
            if c == '\n' {
                if joins && backslashes % 2 == 1 {
                    line.pop();
                    backslashes -= 1;
                    continue;
                }
                ended = true;
                break;
            }
            backslashes = if c == '\\' { backslashes + 1 } else { 0 };
            line.push(c);
        }
        work::spend(at - start);
        if self.cut && !ended {
            return None;
        }
        Some((line, at))
    }

    /// The newline right before `at`, if the text has one there.
    fn newline_before(&self, at: usize) -> Option<usize> {
        at.checked_sub(1).filter(|&nl| self.chars[nl] == '\n')
    }

    /// zsh's text of a here-document from here, where bash's ended first, to its first line that
    /// is `delim` or the text's end; and the newline after that line, where zsh reads on as
    /// commands. Past [`MAX_SEARCHED`], or with no such line in a text that ends before the line
    /// does (see `cut`), the line is opaque.
    fn zsh_runs_on(&mut self, delim: &str, strip: bool, joins: bool) -> (String, Option<usize>) {
        let mut text = String::new();
        let mut at = self.pos;
        loop {
            let left = SEARCH_LEFT.get();
            if left == 0 {
                self.fail(Opaque::TooManyReadings);
                return (text, None);
            }
            let Some((line, next)) = self.heredoc_line(at, strip, joins, left) else {
                // In a cut text, a last line with no newline was read for nothing, and the line
                // is opaque below: what is left of the search goes too.
                if self.cut {
                    SEARCH_LEFT.set(0);
                }
                break;
            };
            let Some(left) = left.checked_sub(next - at) else {
                SEARCH_LEFT.set(0);
                self.fail(Opaque::TooManyReadings);
                return (text, None);
            };
            SEARCH_LEFT.set(left);
            if line == delim {
                return (text, self.newline_before(next));
            }
            text.push_str(&line);
            text.push('\n');
            at = next;
        }
        if self.cut {
            self.fail(Opaque::HeredocPastBrackets);
        }
        (text, None)
    }

    /// The substitutions in an unquoted here-document's `body`, which the shell expands as in
    /// double quotes (`cat <<EOF` … `$(…)` … `EOF`): their commands become parts. A backslash
    /// keeps the character after it as it is. `waiting`: the line's here-documents still to read
    /// after this one.
    fn expand_body(&mut self, body: &str, waiting: usize) {
        if self.nesting >= MAX_BRACKETS {
            self.fail(Opaque::TooDeep);
            return;
        }
        let chars: Vec<char> = body.chars().collect();
        let mut p = Parser::new(&chars, self.depth);
        p.nesting = self.nesting + 1;
        p.waiting_outside = self.waiting() + waiting;
        while let Some(c) = p.peek(0) {
            let mut ignored = String::new();
            match c {
                '\\' => p.pos += 2,
                '$' => {
                    let _ = p.dollar(&mut ignored, true);
                }
                '`' => p.backtick(&mut ignored),
                _ => p.pos += 1,
            }
        }
        if let Some(why) = p.opaque {
            self.fail(why);
        }
        self.seen.add(std::mem::take(&mut p.seen));
        self.parts.append(&mut p.parts);
    }

    /// One word, quotes and escapes gone.
    fn word(&mut self) -> Word {
        work::spend(16);
        let start = self.pos;
        let mut text = String::new();
        let mut kind = WordKind::Fixed;
        // Where the first unquoted `[` is in `text`.
        let mut bracket = None;
        // An unquoted glob or brace: the shell makes any number of words of it.
        let mut pattern = false;
        // Where in `text` the first expansion starts and the last ends, and whether one of them
        // may split into several words (unquoted, or `"$@"`).
        let mut first: Option<usize> = None;
        let mut last = 0;
        let mut splits = false;
        // A `$` or backtick in it is text (see [`Word::held`]).
        let mut held = false;
        let raise = |kind: &mut WordKind, to: WordKind| {
            if *kind != WordKind::Dynamic {
                *kind = to;
            }
        };
        // An expansion read from `at` in `text` to its end now.
        let mut expanded = |text: &str, at: usize, how: Expansion, quoted: bool| -> bool {
            let one = match how {
                Expansion::None => return false,
                Expansion::One => true,
                Expansion::Text => quoted,
                Expansion::Words => false,
            };
            first.get_or_insert(at);
            last = text.len();
            splits |= !one;
            true
        };
        // The `{`s written plainly in it that no `}` has closed yet, and whether the last thing
        // in it is a `}` written plainly that closes none of its own. In braces, zsh takes such a
        // `}` as their close, and ends the command there: `if { echo a} cmd` runs cmd. Not a `}`
        // of `${…}` or `{a,b}`, nor a quoted or escaped one.
        let mut braces = 0usize;
        let mut closes_brace = false;
        while let Some(c) = self.peek(0) {
            if WORD_ENDS.contains(&c) {
                break;
            }
            // A backslash-newline leaves what came before it last.
            if !(c == '\\' && self.peek(1) == Some('\n')) {
                closes_brace = c == '}' && braces == 0;
            }
            match c {
                '\\' => match self.peek(1) {
                    Some('\n') => self.pos += 2,
                    Some(next) => {
                        held |= matches!(next, '$' | '`');
                        text.push(next);
                        self.pos += 2;
                    }
                    None => {
                        self.fail(Opaque::LoneBackslash);
                        self.pos += 1;
                    }
                },
                '\'' => {
                    self.pos += 1;
                    let mut closed = false;
                    while let Some(c) = self.peek(0) {
                        self.pos += 1;
                        if c == '\'' {
                            closed = true;
                            break;
                        }
                        held |= matches!(c, '$' | '`');
                        text.push(c);
                    }
                    if !closed {
                        self.fail(Opaque::OpenQuote);
                    }
                }
                '"' => {
                    self.pos += 1;
                    let mut closed = false;
                    while let Some(c) = self.peek(0) {
                        match c {
                            '"' => {
                                self.pos += 1;
                                closed = true;
                                break;
                            }
                            '\\' => {
                                match self.peek(1) {
                                    Some('\n') => {}
                                    Some(next @ ('"' | '\\' | '$' | '`')) => {
                                        held |= matches!(next, '$' | '`');
                                        text.push(next);
                                    }
                                    Some(next) => {
                                        text.push('\\');
                                        text.push(next);
                                    }
                                    None => self.fail(Opaque::OpenQuote),
                                }
                                self.pos = (self.pos + 2).min(self.chars.len());
                            }
                            '$' => {
                                let at = text.len();
                                let how = self.dollar(&mut text, true);
                                held |= holds_text(&text[at..], how);
                                if expanded(&text, at, how, true) {
                                    kind = WordKind::Dynamic;
                                }
                            }
                            '`' => {
                                let at = text.len();
                                self.backtick(&mut text);
                                expanded(&text, at, Expansion::Text, true);
                                kind = WordKind::Dynamic;
                            }
                            other => {
                                text.push(other);
                                self.pos += 1;
                            }
                        }
                    }
                    if !closed {
                        self.fail(Opaque::OpenQuote);
                    }
                }
                '$' => {
                    let at = text.len();
                    let how = self.dollar(&mut text, false);
                    held |= holds_text(&text[at..], how);
                    if expanded(&text, at, how, false) {
                        kind = WordKind::Dynamic;
                    }
                }
                '`' => {
                    let at = text.len();
                    self.backtick(&mut text);
                    expanded(&text, at, Expansion::Text, false);
                    kind = WordKind::Dynamic;
                }
                '*' | '?' => {
                    raise(&mut kind, WordKind::Glob);
                    pattern = true;
                    text.push(c);
                    self.pos += 1;
                }
                // Whether it opens a pattern is known at the word's end.
                '[' => {
                    bracket.get_or_insert(text.len());
                    text.push(c);
                    self.pos += 1;
                }
                '{' if self.is_brace_expansion() => {
                    raise(&mut kind, WordKind::Glob);
                    pattern = true;
                    braces += 1;
                    text.push(c);
                    self.pos += 1;
                }
                other => {
                    match other {
                        '{' => braces += 1,
                        '}' => braces = braces.saturating_sub(1),
                        _ => {}
                    }
                    text.push(other);
                    self.pos += 1;
                }
            }
        }
        self.closed_brace = closes_brace;
        // A `[` is a pattern only with a `]` after it in the word (`g[h]` can be `gh`); a lone `[`
        // or `[[` is the test command, and `a[` is text. A quoted or escaped `]` counts too, which
        // bash wouldn't: on the safe side.
        if bracket.is_some_and(|at| text[at + 1..].contains(']')) {
            raise(&mut kind, WordKind::Glob);
            pattern = true;
        }
        let written = &self.chars[start..self.pos];
        work::spend(written.len() / 4);
        let raw = written.contains(&'\\').then(|| {
            work::spend(written.len());
            written.iter().collect::<String>()
        });
        // Every expansion in double quotes, and no pattern: one word, whatever it holds.
        let one_word = match first {
            Some(at) if kind == WordKind::Dynamic && !splits && !pattern => Some(Around {
                before: text[..at].to_string(),
                after: text[last..].to_string(),
            }),
            _ => None,
        };
        Word {
            text,
            kind,
            raw,
            one_word,
            filled_in: false,
            held,
        }
    }

    /// `{a,b}` or `{1..3}`: the shell makes words of it. (`{` alone is just a brace.) What's
    /// quoted or escaped inside is text: it doesn't end the word (`{rm,"x y"}` is `rm` and
    /// `x y`), and a comma or brace there doesn't count (`{a\,b}` is just text).
    fn is_brace_expansion(&self) -> bool {
        let mut i = 1;
        let mut found = false;
        while let Some(c) = self.peek(i) {
            match c {
                '}' => return found,
                ',' => found = true,
                '.' if self.peek(i + 1) == Some('.') => found = true,
                ' ' | '\t' | '\n' | ';' | '|' | '&' => return false,
                '\\' => i += 1,
                '\'' => {
                    i += 1;
                    while self.peek(i).is_some_and(|c| c != '\'') {
                        i += 1;
                    }
                }
                '"' => {
                    i += 1;
                    while let Some(c) = self.peek(i).filter(|c| *c != '"') {
                        if c == '\\' {
                            i += 1;
                        }
                        i += 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        false
    }

    /// `$…` at the cursor, `quoted` in double quotes. Commands inside become parts; what it
    /// stands for, if anything.
    fn dollar(&mut self, text: &mut String, quoted: bool) -> Expansion {
        match self.peek(1) {
            // In double quotes `$'` and `$"` aren't special: `"$'"` is a dollar and a quote, and
            // `"a[$"` ends in a dollar.
            Some('\'' | '"') if quoted => {
                text.push('$');
                self.pos += 1;
                Expansion::None
            }
            Some('(') if self.peek(2) == Some('(') => self.arithmetic(text),
            Some('(') => {
                self.pos += 2;
                text.push_str("$(…)");
                self.substitution();
                Expansion::Text
            }
            Some('{') => {
                self.pos += 1;
                text.push_str("${…}");
                let inside = self.braced(quoted);
                if braced_pattern(&inside) {
                    self.fail(Opaque::HeldPattern);
                }
                self.seen.evals |= braced_evaluates(&inside);
                self.seen.decodes |= inside.starts_with('(') || inside.contains("@E");
                if braced_is_one(&inside) {
                    Expansion::Text
                } else {
                    Expansion::Words
                }
            }
            // `$'\x72m'` spells text with escapes: read as bash and zsh both read them, or, where
            // they differ, as unknown.
            Some('\'') => {
                self.pos += 2;
                match self.ansi_c() {
                    Some(spelled) => {
                        text.push_str(&spelled);
                        Expansion::None
                    }
                    None => {
                        text.push_str("$'…'");
                        Expansion::One
                    }
                }
            }
            Some('"') => {
                self.pos += 1;
                Expansion::One
            }
            // zsh's `$=x` (split), `$~x` (a pattern) and `$^x`: x's value, as several words.
            Some('=' | '~' | '^')
                if self.peek(2).is_some_and(|c| {
                    c.is_alphanumeric() || matches!(c, '_' | '{' | '=' | '~' | '^')
                }) =>
            {
                text.push('$');
                self.pos += 1;
                let mut pattern = false;
                while let Some(op) = self.peek(0).filter(|c| matches!(c, '=' | '~' | '^')) {
                    pattern |= op == '~';
                    text.push(op);
                    self.pos += 1;
                }
                if pattern {
                    self.fail(Opaque::HeldPattern);
                }
                if self.peek(0) == Some('{') {
                    text.push_str("{…}");
                    if braced_pattern(&self.braced(quoted)) {
                        self.fail(Opaque::HeldPattern);
                    }
                } else {
                    while let Some(c) = self.peek(0).filter(|c| c.is_alphanumeric() || *c == '_') {
                        text.push(c);
                        self.pos += 1;
                    }
                }
                Expansion::Words
            }
            Some(c) if c.is_alphanumeric() || c == '_' => {
                text.push('$');
                self.pos += 1;
                while let Some(c) = self.peek(0).filter(|c| c.is_alphanumeric() || *c == '_') {
                    text.push(c);
                    self.pos += 1;
                }
                // zsh reads `$a[@]` as a's words and `$a:h` as a changed, in quotes too. A
                // subscript is arithmetic.
                self.seen.evals |= self.peek(0) == Some('[');
                let zsh = match self.peek(0) {
                    Some('[') => true,
                    Some(':') => self.peek(1).is_some_and(|c| c.is_ascii_alphabetic()),
                    _ => false,
                };
                if zsh {
                    Expansion::Words
                } else {
                    Expansion::Text
                }
            }
            Some('@') => {
                text.push_str("$@");
                self.pos += 2;
                Expansion::Words
            }
            Some('?' | '$' | '!' | '#' | '*' | '-') => {
                text.push('$');
                text.push(self.peek(1).unwrap_or('$'));
                self.pos += 2;
                Expansion::Text
            }
            // `$[…]` is arithmetic: no command or redirect is in it (`$[ 1<<2 ]` is a shift).
            Some('[') => {
                self.seen.evals = true;
                self.pos += 2;
                text.push_str("$[…]");
                if self.nesting >= MAX_BRACKETS {
                    self.fail(Opaque::TooDeep);
                    self.pos = self.chars.len();
                } else {
                    self.nesting += 1;
                    self.bracket_arithmetic();
                    self.nesting -= 1;
                }
                Expansion::Text
            }
            // A lone dollar is a dollar.
            _ => {
                text.push('$');
                self.pos += 1;
                Expansion::None
            }
        }
    }

    /// The rest of a `$[…]` from the cursor, past its `]`, substitutions inside read. Where it
    /// holds a quote or backslash, Trek can't tell where bash and zsh end it.
    fn bracket_arithmetic(&mut self) {
        let mut depth = 1usize;
        while let Some(c) = self.peek(0) {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        self.pos += 1;
                        return;
                    }
                }
                '\'' | '"' | '\\' => self.fail(Opaque::QuoteInArithmetic),
                '$' => {
                    let mut inner = String::new();
                    self.dollar(&mut inner, false);
                    continue;
                }
                '`' => {
                    let mut inner = String::new();
                    self.backtick(&mut inner);
                    continue;
                }
                _ => {}
            }
            self.pos += 1;
        }
        self.fail(Opaque::OpenBracket);
    }

    /// `$((…))` at the cursor. It's arithmetic, read past, only if its brackets close with `))`
    /// and it holds no quote or backslash of its own. Otherwise bash and zsh read a command
    /// substitution whose first command is a subshell (`$(( a ) ; b )` runs `a` and `b`), and so
    /// does Trek: as commands, the arithmetic's text too, on the safe side. Where they read it as
    /// arithmetic all the same (`$(( "1" #$(…)⏎))`), a `#`, a quote or a redirect hides no
    /// `$(…)`: Trek reads its text again so (see `Seen::arithmetic_text`). A `$((` read as
    /// arithmetic inside another is read once more as commands if it turns out not to be, so
    /// only a few are tried as arithmetic at once: past that, or past the line's tries (see
    /// [`MAX_ARITHMETIC_FAILS`]), the line is opaque.
    fn arithmetic(&mut self, text: &mut String) -> Expansion {
        if self.whole_arithmetic(3) {
            text.push_str("$((…))");
            return Expansion::Text;
        }
        text.push_str("$(…)");
        self.arithmetic_as_commands(3);
        Expansion::Text
    }

    /// The `$((…))` or `((…))` at the cursor, opened by `open` characters, that Trek doesn't read
    /// as whole arithmetic: read as commands, a command substitution or subshell whose first
    /// command is a subshell (see [`Parser::arithmetic`]). Its text is kept as well: bash and zsh
    /// may read it as arithmetic all the same (see `Seen::arithmetic_text`).
    fn arithmetic_as_commands(&mut self, open: usize) {
        let from = self.pos + open - 2;
        self.pos += open - 1;
        self.arithmetic_as_commands_open += 1;
        // `$((` is a substitution; a `((` command is a subshell in a subshell (`(( a ) )`).
        self.bracketed(open == 3);
        self.arithmetic_as_commands_open -= 1;
        self.keep_arithmetic_text(from);
    }

    /// The text from `from` to the cursor, arithmetic that bash and zsh may read otherwise than
    /// Trek did, kept where it holds a substitution (see `Seen::arithmetic_text`). Not in another
    /// such text, which holds it.
    fn keep_arithmetic_text(&mut self, from: usize) {
        if self.arithmetic_as_commands_open > 0 {
            return;
        }
        let to = self.pos.min(self.chars.len());
        work::spend(to.saturating_sub(from));
        let text = String::from_iter(self.chars.get(from..to).unwrap_or_default());
        if text.contains("$(") || text.contains('`') {
            self.seen.arithmetic_text.push(text);
        }
    }

    /// `((…))` at the cursor, a command: past it, as arithmetic, where `$((…))` would be (see
    /// [`Parser::arithmetic`]). Whether it was.
    fn arithmetic_command(&mut self) -> bool {
        self.whole_arithmetic(2)
    }

    /// Whether the arithmetic at the cursor, opened by `open` characters (`$((`, `((`), is whole
    /// (see [`Parser::arithmetic`]): past it if so, where it was, and as it was, if not.
    fn whole_arithmetic(&mut self, open: usize) -> bool {
        const MAX_TRIED: usize = 4;
        self.seen.evals = true;
        // Past these Trek can't tell: read as commands, what bash and zsh take as arithmetic
        // may hide one (`(( 1; [[ a ))` + newline + `cmd`).
        if self.arithmetic_open >= MAX_TRIED || ARITHMETIC_FAILS_LEFT.get() == 0 {
            self.fail(Opaque::TooMuchArithmetic);
            return false;
        }
        let start = self.pos;
        let saved = (
            self.parts.len(),
            self.opaque,
            self.pending.len(),
            self.bodies.len(),
            self.seen.arithmetic_text.len(),
        );
        // What it reads again as zsh reads it is thrown away with the rest if it isn't
        // arithmetic: read as commands, it's read again then.
        work::spend(16 * self.readings_done.len());
        let readings_done = self.readings_done.clone();
        self.arithmetic_open += 1;
        let whole = self.arithmetic_body(open);
        self.arithmetic_open -= 1;
        if !whole {
            ARITHMETIC_FAILS_LEFT.set(ARITHMETIC_FAILS_LEFT.get().saturating_sub(1));
            self.pos = start;
            self.parts.truncate(saved.0);
            self.opaque = saved.1;
            self.pending.truncate(saved.2);
            self.bodies.truncate(saved.3);
            self.seen.arithmetic_text.truncate(saved.4);
            self.readings_done = readings_done;
        }
        whole
    }

    /// Past the arithmetic at the cursor, opened by `open` characters (`$((`, `((`), its
    /// substitutions read: whether it's whole arithmetic (see [`Parser::arithmetic`]).
    fn arithmetic_body(&mut self, open: usize) -> bool {
        self.pos += open;
        // Brackets open, the two of `$((` among them.
        let mut depth = 2usize;
        while let Some(c) = self.peek(0) {
            match c {
                '\'' | '"' | '\\' => return false,
                '$' if matches!(self.peek(1), Some('\'' | '"')) => return false,
                '$' => {
                    let mut inner = String::new();
                    self.dollar(&mut inner, false);
                    continue;
                }
                '`' => {
                    let mut inner = String::new();
                    self.backtick(&mut inner);
                    continue;
                }
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 1 {
                        // The bracket `$((` opened second closes: arithmetic only with the
                        // first's right after it.
                        if self.peek(1) != Some(')') {
                            return false;
                        }
                        self.pos += 2;
                        return true;
                    }
                }
                _ => {}
            }
            self.pos += 1;
        }
        false
    }

    /// The rest of a `$'…'` from the cursor, past its closing quote, its escapes read as bash and
    /// zsh both read them. `None` where one of them reads an escape differently or it spells a
    /// NUL (`\u…`, `\c…`, `\0`, an escape neither knows): what it spells is then unknown.
    fn ansi_c(&mut self) -> Option<String> {
        let mut spelled = String::new();
        let mut sure = true;
        loop {
            let Some(c) = self.peek(0) else {
                self.fail(Opaque::OpenQuote);
                return None;
            };
            self.pos += 1;
            if c == '\'' {
                break;
            }
            if c != '\\' {
                spelled.push(c);
                continue;
            }
            let Some(escape) = self.peek(0) else {
                continue;
            };
            self.pos += 1;
            let simple = match escape {
                'a' => Some('\x07'),
                'b' => Some('\x08'),
                'e' | 'E' => Some('\x1b'),
                'f' => Some('\x0c'),
                'n' => Some('\n'),
                'r' => Some('\r'),
                't' => Some('\t'),
                'v' => Some('\x0b'),
                '\\' | '\'' | '"' | '?' => Some(escape),
                _ => None,
            };
            if let Some(c) = simple {
                spelled.push(c);
                continue;
            }
            // `\xHH`, up to two hex digits; `\NNN`, up to three octal ones.
            let (radix, most, mut digits) = match escape {
                'x' => (16, 2, String::new()),
                '0'..='7' => (8, 3, escape.to_string()),
                _ => {
                    sure = false;
                    continue;
                }
            };
            while digits.len() < most {
                match self.peek(0).filter(|d| d.is_digit(radix)) {
                    Some(d) => {
                        digits.push(d);
                        self.pos += 1;
                    }
                    None => break,
                }
            }
            match u32::from_str_radix(&digits, radix)
                .ok()
                .filter(|code| (1..0x80).contains(code))
                .and_then(char::from_u32)
            {
                Some(c) => spelled.push(c),
                None => sure = false,
            }
        }
        sure.then_some(spelled)
    }

    /// `{…}` at the cursor, `quoted` in double quotes, past its closing brace, substitutions
    /// inside read: what's between. Quotes and escapes in it keep a brace from closing it, as
    /// bash and zsh read them. Where those two end it in different places Trek can't tell what
    /// follows: a single quote in a quoted one (`"${x:-'}'}"`), and a bare `{` in one that isn't,
    /// which zsh pairs with a `}` and bash doesn't.
    fn braced(&mut self, quoted: bool) -> String {
        // Each `${…}` in one is read again for what it holds: past Trek's nesting limit, a line
        // built of them would take seconds.
        if self.nesting >= MAX_BRACKETS {
            self.fail(Opaque::TooDeep);
            self.pos = self.chars.len();
            return String::new();
        }
        self.nesting += 1;
        let inside = self.braced_inside(quoted);
        self.nesting -= 1;
        inside
    }

    /// [`Parser::braced`], within Trek's nesting limit.
    fn braced_inside(&mut self, quoted: bool) -> String {
        self.pos += 1;
        let start = self.pos;
        while let Some(c) = self.peek(0) {
            match c {
                '}' => {
                    let inside = self.chars[start..self.pos].iter().collect();
                    self.pos += 1;
                    return inside;
                }
                '\\' => {
                    self.pos += 2;
                    continue;
                }
                '$' => {
                    let mut inner = String::new();
                    self.dollar(&mut inner, quoted);
                    continue;
                }
                '`' => {
                    let mut inner = String::new();
                    self.backtick(&mut inner);
                    continue;
                }
                '"' => {
                    self.skip_double_quoted();
                    continue;
                }
                '\'' if quoted => self.fail(Opaque::UnsureBrace),
                '\'' => {
                    self.pos += 1;
                    while self.peek(0).is_some_and(|c| c != '\'') {
                        self.pos += 1;
                    }
                }
                '{' if !quoted => self.fail(Opaque::UnsureBrace),
                _ => {}
            }
            self.pos += 1;
        }
        self.pos = self.pos.min(self.chars.len());
        self.fail(Opaque::OpenBracket);
        self.chars[start.min(self.chars.len())..].iter().collect()
    }

    /// Past the `"…"` at the cursor, substitutions inside read.
    fn skip_double_quoted(&mut self) {
        self.pos += 1;
        while let Some(c) = self.peek(0) {
            match c {
                '"' => {
                    self.pos += 1;
                    return;
                }
                '\\' => self.pos += 2,
                '$' => {
                    let mut inner = String::new();
                    self.dollar(&mut inner, true);
                }
                '`' => {
                    let mut inner = String::new();
                    self.backtick(&mut inner);
                }
                _ => self.pos += 1,
            }
        }
        self.pos = self.pos.min(self.chars.len());
        self.fail(Opaque::OpenQuote);
    }

    /// `` `…` `` at the cursor: its commands become parts.
    fn backtick(&mut self, text: &mut String) {
        self.pos += 1;
        text.push_str("`…`");
        let mut inner = String::new();
        let mut closed = false;
        while let Some(c) = self.peek(0) {
            self.pos += 1;
            match c {
                '`' => {
                    closed = true;
                    break;
                }
                '\\' => {
                    if let Some(next) = self.peek(0) {
                        if !matches!(next, '`' | '\\' | '$') {
                            inner.push('\\');
                        }
                        inner.push(next);
                        self.pos += 1;
                    }
                }
                other => inner.push(other),
            }
        }
        if !closed {
            self.fail(Opaque::OpenBacktick);
        }
        if self.depth >= MAX_DEPTH {
            self.fail(Opaque::TooDeep);
            return;
        }
        let (parts, opaque, seen) = read_all(&inner, self.depth + 1, self.waiting());
        if let Some(why) = opaque {
            self.fail(why);
        }
        self.seen.add(seen);
        self.parts.extend(parts);
    }
}

/// Whether what a `$…` put in a word (`text`, read as `how`) has a `$` or backtick as text: a
/// lone `$`, a `$'…'` that spells one, or a `$'…'` Trek can't read, which may.
fn holds_text(text: &str, how: Expansion) -> bool {
    match how {
        Expansion::None => text.contains(['$', '`']),
        Expansion::One => text == "$'…'",
        Expansion::Text | Expansion::Words => false,
    }
}

/// Whether `${…}`, with `inside` between its braces, is one word in double quotes whatever it
/// holds: a name (`x`, `1`, `#`), its length (`#x`), or a name with one of these operators and
/// only written text after it: a default (`x:-a`, `x-a`, `x:=a`, `x::=a`, `x:+a`, `x:?a`), a
/// removed or replaced pattern (`x%.*`, `x#*/`, `x/a/b`), a case change (`x^^`, `x,`), an offset
/// (`x:0:3`, `x: -1`), and a subscript before any of them (`a[0]`, `a[0]:-x`, not zsh's zip
/// `a[0]:^b`). Anything else may make several: an indirect name
/// (`!n`, which may be `a[@]`), anything nested (`y:-$=x`, `y:-${(f)x}`), `@` (`a[@]`, `x@Q`),
/// zsh's flags (`(f)x`, `=x`, `~x`), and zsh's operators (`a:^b` zips two arrays into words).
fn braced_is_one(inside: &str) -> bool {
    if inside.contains(['$', '`', '@']) {
        return false;
    }
    let body = inside
        .strip_prefix('#')
        .filter(|rest| !rest.is_empty())
        .unwrap_or(inside);
    let name = if body.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
        body.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
    } else if body.starts_with(|c: char| c.is_ascii_digit()) {
        body.find(|c: char| !c.is_ascii_digit())
    } else if body.starts_with(['#', '?', '-', '*', '!']) {
        Some(1)
    } else {
        return false;
    };
    operator_is_one(&body[name.unwrap_or(body.len())..])
}

/// Whether `rest`, what follows a name in `${…}`, keeps it one word: nothing, one of
/// [`braced_is_one`]'s operators, or a subscript followed by one of those (`a[1]`, `a[1]:-x`,
/// zsh's `a[1][2]`; `a[1]:^b` zips two arrays into words).
fn operator_is_one(rest: &str) -> bool {
    if let Some(subscript) = rest.strip_prefix('[') {
        let mut depth = 1usize;
        for (at, c) in subscript.char_indices() {
            match c {
                '[' => depth += 1,
                ']' => {
                    depth -= 1;
                    if depth == 0 {
                        return operator_is_one(&subscript[at + 1..]);
                    }
                }
                _ => {}
            }
        }
        return false;
    }
    rest.is_empty()
        || rest.starts_with(['-', '=', '+', '?', '#', '%', '/', '^', ','])
        || ["::=", ":-", ":=", ":+", ":?"]
            .iter()
            .any(|op| rest.starts_with(op))
        || rest
            .strip_prefix(':')
            .is_some_and(|offset| offset.starts_with(|c: char| c.is_ascii_digit() || c == ' '))
}

/// Whether `${…}` evaluates text a variable holds: a subscript or an offset is arithmetic
/// (`${a[x]}`, `${s:x}`), `${!x}` reads the name x holds, `${x@P}` expands it as a prompt, and
/// zsh's flags can evaluate it (`${(e)x}`). `[@]` and `[*]` (`${#a[@]}`) are all of an array's
/// elements, not arithmetic.
fn braced_evaluates(inside: &str) -> bool {
    let inside = &inside.replace("[@]", "").replace("[*]", "");
    inside.contains('[')
        || inside.starts_with(['!', '('])
        || inside.contains("@P")
        || inside
            .split_once(':')
            .is_some_and(|(_, rest)| !rest.starts_with(['-', '=', '+', '?']))
}

pub(super) fn is_assignment(word: &str) -> bool {
    let Some((name, _)) = word.split_once('=') else {
        return false;
    };
    let name = name.strip_suffix('+').unwrap_or(name);
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Programs that run the command they're given.
pub(super) const WRAPPERS: &[&str] = &[
    "sudo",
    "doas",
    "env",
    "command",
    "builtin",
    "exec",
    "nohup",
    "nice",
    "ionice",
    "timeout",
    "gtimeout",
    "stdbuf",
    "setsid",
    "caffeinate",
    "watch",
    "xargs",
    "parallel",
    "flock",
    "unbuffer",
    "chronic",
    "busybox",
    "toybox",
    "ssh",
    "rsh",
    "su",
    "arch",
    "time",
    "lockf",
    // zsh's precommand modifiers, and its `repeat 3 cmd`.
    "noglob",
    "nocorrect",
    "-",
    "repeat",
];

/// Wrappers that can run a string as a command line (`sudo -s`, `env -S`, `flock -c`, `su -c`):
/// a string among their words may be one.
const RUNS_STRINGS: &[&str] = &[
    "sudo", "doas", "env", "flock", "chronic", "unbuffer", "busybox", "toybox", "su",
];

/// Wrappers that join the words of what they run into one line for a shell: `ssh host gh
/// "pr merge" 1` runs `gh pr merge 1`.
pub(super) const JOINERS: &[&str] = &["ssh", "rsh", "watch", "parallel"];

/// Programs that never run what they're given: a word after one of them is its data. After a
/// program Trek doesn't know, a word may be a command it runs (`op run -- env -S '${X}'`). (`ag`
/// and `rg` aren't ones: `ag --pager` runs a command line, and `rg --pre` a program on each
/// file.)
const RUNS_NOTHING: &[&str] = &[
    "echo", "printf", "grep", "egrep", "fgrep", "jq", "yq", "cat", "head", "tail", "wc", "cut",
    "tr", "ls", "base64",
];

/// Whether the command at `words[at]` surely runs nothing it's given: it's one of
/// [`RUNS_NOTHING`], named plainly (`./echo` may be any script). `printf -v` isn't, nor a
/// `printf` with a word only known when it runs, which may be `-v` (see [`may_store`]): bash and
/// zsh evaluate the name it's given, and a subscript in it runs its `$(…)`. Nor is a `printf`
/// whose format takes numbers, which zsh reads as arithmetic (see [`formats_numbers`]).
fn runs_nothing(words: &[Word], at: usize) -> bool {
    let word = &words[at];
    let rest = &words[at + 1..];
    work::spend(if word.text == "printf" { rest.len() } else { 4 });
    word.kind == WordKind::Fixed
        && RUNS_NOTHING.contains(&word.text.as_str())
        && !(word.text == "printf"
            && (may_store("printf", rest) || formats_numbers("printf", rest)))
}

/// Whether the word at `at` is surely data. Every program that may receive it, at each place
/// before it where the wrapper's command may start, has to either run nothing (`timeout 5
/// printf %s env '$x'`) or read it as data (gh's `--jq '…'`): a program Trek doesn't know may
/// run it (`op run -- env …`, `caffeinate -i hyperfine echo '…'`). A place where a command may
/// start is never data.
pub(super) fn is_data(words: &[Word], sure: &std::collections::BTreeSet<usize>, at: usize) -> bool {
    if at < 2 {
        return false;
    }
    let mut receivers = sure.range(1..at).peekable();
    receivers.peek().is_some()
        && !sure.contains(&at)
        && receivers
            .all(|&program| runs_nothing(words, program) || is_data_value(words, program, at))
}

/// Flags whose value a program reads as data, never as a command line: gh's jq filter and Go
/// template (`gh run list --jq '.[] | .id'`), which can't run anything, and its title.
const DATA_FLAGS: &[(&str, &[&str])] = &[("gh", &["--jq", "-q", "--template", "-t"])];

/// Whether the word at `at` is the value of one of [`DATA_FLAGS`] of the program at `program`:
/// after the flag (`--jq '…'`) or on it (`--jq='…'`, `-q'…'`).
fn is_data_value(words: &[Word], program: usize, at: usize) -> bool {
    let name = &words[program];
    let Some((_, flags)) = DATA_FLAGS
        .iter()
        .find(|(p, _)| name.kind == WordKind::Fixed && *p == program_name(&name.text))
    else {
        return false;
    };
    let word = &words[at].text;
    flags.iter().any(|flag| {
        let after = at > program + 1
            && words[at - 1].kind == WordKind::Fixed
            && words[at - 1].text == *flag;
        let on = word.strip_prefix(flag).is_some_and(|rest| {
            if flag.starts_with("--") {
                rest.starts_with('=')
            } else {
                !rest.is_empty()
            }
        });
        after || on
    })
}

/// Whether the wrapper `name` may run a string among its words as a command line.
pub(super) fn runs_strings(name: &str) -> bool {
    RUNS_STRINGS.contains(&name) || JOINERS.contains(&name)
}

/// Wrappers that take no flags of their own, only `--`: their first word is the command.
pub(super) const NO_FLAGS: &[&str] = &["nohup", "builtin", "noglob", "nocorrect", "-", "repeat"];

/// How many words a wrapper takes before the command it runs: `timeout 5`, `ssh host`.
pub(super) fn wrapper_operands(name: &str) -> usize {
    match name {
        "timeout" | "gtimeout" | "flock" | "lockf" | "ssh" | "rsh" | "su" | "repeat" => 1,
        _ => 0,
    }
}

/// A wrapper's flags: (wrapper, short flags that take no value, short flags that take one, long
/// flags that take none, long flags that take one).
type WrapperFlags = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);

/// The flags of wrappers Trek knows, from their manuals on macOS, Linux and BSD. A flag not
/// listed may take a value, as sudo's `-h` may (`-h host`, or help). A short flag that takes a
/// value takes the rest of its word, or the next word.
const WRAPPER_FLAGS: &[WrapperFlags] = &[
    ("nice", "", "n", &[], &["--adjustment"]),
    (
        "timeout",
        "fpv",
        "ks",
        &["--foreground", "--preserve-status", "--verbose"],
        &["--kill-after", "--signal"],
    ),
    (
        "gtimeout",
        "fpv",
        "ks",
        &["--foreground", "--preserve-status", "--verbose"],
        &["--kill-after", "--signal"],
    ),
    ("caffeinate", "dimsu", "tw", &[], &[]),
    (
        "env",
        "0iv",
        "aCLPSUu",
        &[
            "--null",
            "--ignore-environment",
            "--debug",
            "--list-signal-handling",
        ],
        &["--unset", "--chdir", "--split-string", "--argv0"],
    ),
    (
        "sudo",
        "AbBEeHiKklNnPSsVv",
        "aCcDgpRrTtUu",
        &[
            "--askpass",
            "--background",
            "--bell",
            "--preserve-env",
            "--edit",
            "--set-home",
            "--login",
            "--remove-timestamp",
            "--reset-timestamp",
            "--list",
            "--non-interactive",
            "--no-update",
            "--preserve-groups",
            "--stdin",
            "--shell",
            "--validate",
        ],
        &[
            "--auth-type",
            "--close-from",
            "--login-class",
            "--chdir",
            "--group",
            "--host",
            "--prompt",
            "--chroot",
            "--role",
            "--command-timeout",
            "--type",
            "--other-user",
            "--user",
        ],
    ),
    ("doas", "Lns", "Cu", &[], &[]),
    (
        "ionice",
        "t",
        "cnpPu",
        &["--ignore"],
        &["--class", "--classdata", "--pid", "--pgid", "--uid"],
    ),
    (
        "stdbuf",
        "",
        "eio",
        &[],
        &["--input", "--output", "--error"],
    ),
    ("setsid", "cfw", "", &["--ctty", "--fork", "--wait"], &[]),
    (
        "flock",
        "eFnosux",
        "cEw",
        &[
            "--shared",
            "--exclusive",
            "--unlock",
            "--nonblock",
            "--nb",
            "--close",
            "--no-fork",
            "--verbose",
        ],
        &["--timeout", "--wait", "--conflict-exit-code", "--command"],
    ),
    ("lockf", "knpsTw", "t", &[], &[]),
    ("command", "pVv", "", &[], &[]),
    ("exec", "cl", "a", &[], &[]),
    (
        "time",
        "ahlpqVv",
        "fo",
        &["--append", "--portability", "--quiet", "--verbose"],
        &["--format", "--output"],
    ),
    ("unbuffer", "p", "", &[], &[]),
    ("chronic", "ev", "", &[], &[]),
];

/// Whether the wrapper `name`'s flag word `flag` takes the next word as its value: `None` where
/// Trek doesn't know.
pub(super) fn flag_takes_value(name: &str, flag: &str) -> Option<bool> {
    let (_, none, value, long_none, long_value) = WRAPPER_FLAGS
        .iter()
        .find(|(wrapper, ..)| *wrapper == name)?;
    if let Some(long) = flag.strip_prefix("--").filter(|long| !long.is_empty()) {
        let (long, attached) = match long.split_once('=') {
            Some((long, _)) => (long, true),
            None => (long, false),
        };
        let long = format!("--{long}");
        let known = long_none.contains(&long.as_str()) || long_value.contains(&long.as_str());
        return known.then(|| !attached && long_value.contains(&long.as_str()));
    }
    let cluster = flag
        .strip_prefix('-')
        .filter(|cluster| !cluster.is_empty())?;
    for (at, letter) in cluster.char_indices() {
        if value.contains(letter) {
            return Some(cluster[at + letter.len_utf8()..].is_empty());
        }
        if !none.contains(letter) {
            return None;
        }
    }
    Some(false)
}

/// Wrappers that read every `NAME=value` before their command as a variable to set, never as
/// the command: `env A=1 gh …`, `sudo A=1 gh …`.
pub(super) fn assigns(name: &str) -> bool {
    matches!(name, "env" | "sudo")
}

const SHELLS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "ash", "fish", "csh", "tcsh",
];

/// Programs that take code in a flag, and the flags.
const INTERPRETERS: &[(&str, &[&str])] = &[
    ("python", &["-c"]),
    ("python2", &["-c"]),
    ("python3", &["-c"]),
    ("node", &["-e", "-p", "--eval", "--print"]),
    ("deno", &["eval"]),
    ("bun", &["-e", "--eval"]),
    ("perl", &["-e", "-E"]),
    ("ruby", &["-e"]),
    ("php", &["-r"]),
    ("lua", &["-e"]),
    ("osascript", &["-e"]),
    ("tclsh", &["-c"]),
];

/// The flags that hand the interpreter `name` its code, if it's one.
pub(super) fn interpreter(name: &str) -> Option<&'static [&'static str]> {
    INTERPRETERS
        .iter()
        .find(|(n, _)| *n == name || (*n == "python" && name.starts_with("python")))
        .map(|(_, flags)| *flags)
}

/// What a string needs in it to be read as a command line: where it may run, anything a shell
/// reads (`su -c '$X'`, `op run -- env -S '${X}'`); as data, a space or `;|&`, as before.
const WIDE: &[char] = &[
    ' ', '\t', '\n', ';', '|', '&', '$', '`', '(', ')', '<', '>', '\'', '"', '\\', '*', '?', '[',
    '{',
];
const NARROW: &[char] = &[' ', '\t', '\n', ';', '|', '&'];

/// Add `part` to `out`, with the commands it runs inside it.
fn follow(mut part: Part, out: &mut Line, depth: usize) {
    work::spend(40);
    // `git bisect run git bisect run …`, `xargs xargs …`: each runs the next.
    if depth > MAX_DEPTH {
        out.not_read(Opaque::TooDeep, part.guessed);
        return;
    }
    let Some(name) = part.program() else {
        out.parts.push(part);
        return;
    };
    // `"$HOME/bin/sh"` is a shell as much as `sh` is.
    if !part.words[0].names_program() {
        out.parts.push(part);
        return;
    }
    if SHELLS.contains(&name.as_str()) {
        follow_shell(part, out, depth);
        return;
    }
    // `command -v rm` only asks where `rm` is.
    let asks_only = name == "command"
        && part
            .words
            .get(1)
            .is_some_and(|w| w.text == "-v" || w.text == "-V");
    let wraps = WRAPPERS.contains(&name.as_str()) && !asks_only;
    if wraps {
        part.wraps_from = Some(1);
        split_env_strings(&mut part.words);
    }
    if let Some(flags) = interpreter(&name) {
        follow_interpreter(&mut part, flags, out, false);
    } else {
        follow_program(&mut part, 0, out, depth, false, true);
    }
    if wraps {
        follow_wrapped(&mut part, out, depth);
    }
    out.parts.push(part);
}

/// What a program Trek knows does with the words of the command that starts at `words[at]`, at
/// a line's start or wrapped (`nice find …`, `builtin trap …`): the commands it runs (`find
/// -exec`, `trap '…'`, `alias x='…'`, `eval`, `source /dev/stdin`), the code it holds (`awk`,
/// `git -c`), and the words it fills in (`xargs`, `parallel`). `guessed`: the command may not
/// run at all, being only another program's data. `sure`: a command surely may start here, so
/// what its name alone does counts (`fc`, a bare `cmd`); elsewhere only what its words say does
/// (`go build ./cmd` runs no cmd.exe).
fn follow_program(
    part: &mut Part,
    at: usize,
    out: &mut Line,
    depth: usize,
    guessed: bool,
    sure: bool,
) {
    let first = &part.words[at];
    if !first.names_program() {
        return;
    }
    let name = program_name(&first.text);
    // zsh's `r` runs the last command again.
    let zsh_r = first.text == "r";
    let args = &part.words[at + 1..];
    work::words(args);
    let nested = |text: &str, out: &mut Line| out.absorb(parse_at(text, depth + 1), guessed);
    let unreadable = |why: Opaque, out: &mut Line| out.not_read(why, guessed);
    // `eval -- '…'`, `trap -- '…' EXIT`, `source -- f`: what follows `--`.
    let after_dashes = |args: &[Word]| -> usize {
        usize::from(
            args.first()
                .is_some_and(|w| w.kind == WordKind::Fixed && w.text == "--"),
        )
    };
    match name.as_str() {
        "eval" => {
            let args = &args[after_dashes(args)..];
            if args.iter().any(|w| !w.known()) {
                unreadable(Opaque::KnownAtRun, out);
            } else {
                let text = join(args);
                nested(&text, out);
            }
            part.transparent = at == 0;
        }
        "cmd" => {
            // `//c` is how Git Bash users write `/c` (its path conversion would turn `/c` into
            // `C:/`).
            let flag = args.iter().position(|w| {
                let flag = w.text.to_ascii_lowercase();
                matches!(flag.trim_start_matches('/'), "c" | "k" | "r") && flag.starts_with('/')
            });
            match flag {
                Some(c) if args[c + 1..].iter().all(Word::known) => {
                    // What follows is read as cmd.exe reads it: `cmd /c d^el x` runs `del`.
                    let text = join(&args[c + 1..]);
                    out.absorb(parse_cmd_at(&text, depth + 1), guessed);
                    part.transparent = at == 0;
                }
                Some(_) => unreadable(Opaque::KnownAtRun, out),
                None if sure => unreadable(Opaque::KnownAtRun, out),
                None => {}
            }
        }
        "powershell" | "pwsh" => {
            let flag = |w: &Word| w.text.to_ascii_lowercase();
            let code = args.iter().position(|w| {
                let f = flag(w);
                f.len() > 1 && f.starts_with('-') && "-command".starts_with(&f)
            });
            let encoded = args.iter().any(|w| {
                let f = flag(w);
                f.len() > 2 && f.starts_with("-e") && "-encodedcommand".starts_with(&f)
            });
            let file = args.iter().any(|w| {
                let f = flag(w);
                f.len() > 1 && f.starts_with('-') && "-file".starts_with(&f)
            });
            if encoded {
                unreadable(Opaque::Encoded, out);
            } else if let Some(c) = code {
                if args[c + 1..].iter().all(Word::known) {
                    let text = join(&args[c + 1..]);
                    nested(&text, out);
                    part.transparent = at == 0;
                } else {
                    unreadable(Opaque::KnownAtRun, out);
                }
            } else if !file && args.is_empty() && sure {
                unreadable(Opaque::UnseenSource, out);
            }
        }
        "find" => {
            let mut i = 0;
            while i < args.len() {
                if matches!(
                    args[i].text.as_str(),
                    "-exec" | "-execdir" | "-ok" | "-okdir"
                ) {
                    let end = args[i + 1..]
                        .iter()
                        .position(|w| w.text == ";" || w.text == "+")
                        .map_or(args.len(), |e| e + i + 1);
                    let mut words = args[i + 1..end].to_vec();
                    // `{}` is each file found: any name at all.
                    for word in &mut words {
                        word.filled_in |= word.text.contains("{}");
                    }
                    let inner = Part {
                        words,
                        ..Part::default()
                    };
                    let mut runs = Line::default();
                    follow(inner, &mut runs, depth + 1);
                    out.absorb(runs, guessed);
                    i = end;
                }
                i += 1;
            }
        }
        "fd" | "fdfind" => {
            let exec = args
                .iter()
                .position(|w| matches!(w.text.as_str(), "-x" | "-X" | "--exec" | "--exec-batch"));
            if let Some(x) = exec {
                let mut words = args[x + 1..].to_vec();
                // `{}`, `{/}`, `{.}`…: each file found. With none, fd puts it last.
                let mut placeholder = false;
                for word in &mut words {
                    if word.text.contains('{') && word.text.contains('}') {
                        word.filled_in = true;
                        placeholder = true;
                    }
                }
                let inner = Part {
                    words,
                    more_from_input: !placeholder,
                    ..Part::default()
                };
                let mut runs = Line::default();
                follow(inner, &mut runs, depth + 1);
                out.absorb(runs, guessed);
            }
        }
        "git" => {
            // `git -c alias.x='!rm y' x` and `-c core.sshCommand=…`: a value can be a command.
            let values: Vec<String> = args
                .iter()
                .zip(args.iter().skip(1))
                .filter(|(flag, _)| flag.text == "-c")
                .map(|(_, value)| value.text.clone())
                .collect();
            git_runs(args, out, depth, guessed);
            if !values.is_empty() {
                add_code(part, values.join("\n"));
            }
        }
        // `rg --pre cmd` runs `cmd FILE` for each file it searches, standard input among them.
        // The last `--pre` wins: each is read, and a line with many is left unread.
        "rg" => {
            let mut pres: Vec<Word> = args
                .iter()
                .enumerate()
                .filter_map(|(i, w)| {
                    if w.text == "--pre" {
                        args.get(i + 1).cloned()
                    } else {
                        w.text.strip_prefix("--pre=").map(|program| Word {
                            text: program.to_string(),
                            ..w.clone()
                        })
                    }
                })
                .collect();
            let mut named = std::collections::BTreeSet::new();
            pres.retain(|w| named.insert(w.text.clone()));
            if pres.len() > 4 {
                unreadable(Opaque::TooManyPreprocessors, out);
                pres.clear();
            }
            for program in pres {
                let stdin = Word::fixed("/dev/stdin");
                for file in args
                    .iter()
                    .filter(|w| !w.text.starts_with('-'))
                    .chain(std::iter::once(&stdin))
                {
                    work::text(part.stdin.as_ref().map_or("", |body| &body.text));
                    let inner = Part {
                        words: vec![program.clone(), file.clone()],
                        stdin: part.stdin.clone(),
                        ..Part::default()
                    };
                    let mut runs = Line::default();
                    follow(inner, &mut runs, depth + 1);
                    out.absorb(runs, guessed);
                }
            }
        }
        // `ag --pager cmd` runs a command line.
        "ag" => {
            for (i, w) in args.iter().enumerate() {
                let pager = if w.text == "--pager" {
                    args.get(i + 1).cloned()
                } else {
                    w.text.strip_prefix("--pager=").map(|line| Word {
                        text: line.to_string(),
                        ..w.clone()
                    })
                };
                match pager {
                    Some(line) if line.known() => nested(&line.text, out),
                    Some(_) => unreadable(Opaque::KnownAtRun, out),
                    None => {}
                }
            }
        }
        // bash's `hash -p path name` and zsh's `hash name=path` make a name run another program.
        "hash"
            if args.iter().any(|w| {
                !w.known()
                    || w.text.contains('=')
                    || (w.text.starts_with('-')
                        && !w.text.starts_with("--")
                        && w.text.contains('p'))
            }) =>
        {
            unreadable(Opaque::RenamedProgram, out);
        }
        "alias" => {
            let values: Vec<String> = args
                .iter()
                .filter_map(|w| w.text.split_once('=').map(|(_, v)| v.to_string()))
                .collect();
            for value in values {
                nested(&value, out);
            }
            if args.iter().any(|w| w.filled_in) {
                unreadable(Opaque::KnownAtRun, out);
            }
        }
        "trap" => {
            // `trap -p` and `trap -l` only list.
            let args = &args[after_dashes(args)..];
            let code = args.first().filter(|w| {
                !(w.kind == WordKind::Fixed && w.text.starts_with('-') && w.text.len() > 1)
            });
            match code {
                Some(code) if code.known() => {
                    let text = code.text.clone();
                    nested(&text, out);
                }
                Some(_) => unreadable(Opaque::KnownAtRun, out),
                None => {}
            }
        }
        "awk" | "gawk" | "nawk" | "mawk" => {
            // Its first plain word is its program, and `system()` runs commands from it.
            let code = args
                .iter()
                .find(|w| !w.text.starts_with('-'))
                .map(|w| w.text.clone());
            if let Some(code) = code {
                add_code(part, code);
            }
        }
        // History: `fc -s old=new` runs an earlier command again, changed; `fc -l` only lists.
        "fc" if sure
            && !args.iter().any(|w| {
                w.text.starts_with('-') && !w.text.starts_with("--") && w.text.contains('l')
            }) =>
        {
            unreadable(Opaque::History, out);
        }
        "r" if zsh_r && sure => unreadable(Opaque::History, out),
        "source" | "." => {
            let args = &args[after_dashes(args)..];
            if let Some(file) = args.first() {
                read_script(file, part.stdin.as_ref(), out, depth, guessed);
            }
        }
        // Filling words in only changes how a deny reads them: where they're only data, as
        // before.
        "xargs" if !guessed => {
            let more = fill_xargs(&mut part.words[at..]);
            part.more_from_input |= more;
        }
        "parallel" if !guessed => {
            let more = fill_parallel(&mut part.words[at..]);
            part.more_from_input |= more;
        }
        _ => {}
    }
}

/// A wrapper's words (`nice`, `timeout 5`, `sudo`): what runs at each place its command could
/// start (`nice xargs gh pr`, `builtin trap '…' EXIT`, `timeout 5 sh -c '…'`), and strings among
/// them that may be command lines.
fn follow_wrapped(part: &mut Part, out: &mut Line, depth: usize) {
    // Where this wrapper, or one it surely wraps, may start its command; how far it may run
    // strings (`sudo -s '…'`); and how far a string may still run under a word that only names
    // such a wrapper (`nice foo sudo -s 'a; b'`, `rg -n sudo -g '*.rs'`).
    let (sure_starts, sure_to) = super::wrapped(&part.words, &[0]);
    let runs_to = super::string_reach(&part.words);
    let reaches = |to: Option<usize>, i: usize| to.is_some_and(|to| i <= to);
    for i in 1..part.words.len() {
        let data = is_data(&part.words, &sure_starts, i);
        work::copied(&part.words[i..=i]);
        let word = part.words[i].clone();
        let name = program_name(&word.text);
        let runs_strings = reaches(runs_to, i);
        if word.names_program() && !word.text.starts_with('-') {
            let copies = SHELLS.contains(&name.as_str()) || interpreter(&name).is_some();
            if copies || name == "eval" {
                work::copied(&part.words[i..]);
                work::text(part.stdin.as_ref().map_or("", |body| &body.text));
            }
            if SHELLS.contains(&name.as_str()) || name == "eval" {
                let inner = Part {
                    words: part.words[i..].to_vec(),
                    stdin: part.stdin.clone(),
                    ..Part::default()
                };
                let mut runs = Line::default();
                follow(inner, &mut runs, depth + 1);
                out.absorb(runs, data);
                if data {
                    continue;
                }
                break;
            }
            // `timeout 30 python3 -c '…'`: the code is this part's to look in. Where the name is
            // only another program's data (`timeout 5 printf %s python3 -c "$x"`), code Trek
            // can't read may not run at all.
            if let Some(flags) = interpreter(&name) {
                let mut inner = Part {
                    words: part.words[i..].to_vec(),
                    stdin: part.stdin.clone(),
                    ..Part::default()
                };
                follow_interpreter(&mut inner, flags, out, data);
                if let Some(code) = inner.code {
                    add_code(part, code);
                }
            } else {
                follow_program(part, i, out, depth, data, sure_starts.contains(&i));
            }
        }
        // A string runs only under a wrapper that runs strings, or a program among its words
        // that may, and only among that wrapper's own words (`sudo -s '…'`, `env -S '…'`).
        // Past them it's an argument of the program the wrapper runs, read as commands in case
        // that program runs it; only where that program surely doesn't (`timeout 5 printf %s
        // '…'`), or reads it as data (gh's `--jq '.[] | .id'`), does a command found in it
        // count just where it surely is one.
        let line_in_it = if reaches(sure_to, i) || (runs_strings && !data) {
            WIDE
        } else {
            NARROW
        };
        if word.kind == WordKind::Fixed && word.text.contains(line_in_it) {
            let guessed = !runs_strings && data;
            out.absorb(parse_at(&word.text, depth + 1), guessed);
            // A flag's value written onto it: `su -c'…'`, `--command=…`.
            let value = match word.text.strip_prefix("--") {
                Some(long) => long.split_once('=').map(|(_, v)| v),
                None => word.text.strip_prefix('-').and_then(|f| f.get(1..)),
            };
            if let Some(value) = value.filter(|v| !v.is_empty()) {
                out.absorb(parse_at(value, depth + 1), guessed);
            }
        }
    }
}

/// What git runs of its words, besides `-c`'s values: the command line a subcommand is given to
/// run in a shell (`submodule foreach '…'`, `rebase --exec '…'`, `filter-branch --tree-filter
/// '…'`, `difftool --extcmd '…'`, a transport's `--upload-pack '…'`), and the program `bisect
/// run` runs. A flag's word is read as code wherever it stands, on the safe side.
fn git_runs(args: &[Word], out: &mut Line, depth: usize, guessed: bool) {
    // Flags that take a command line, as `--flag line` or `--flag=line`.
    const LONG: &[&str] = &[
        "--exec",
        "--upload-pack",
        "--receive-pack",
        "--extcmd",
        "--setup",
        "--env-filter",
        "--tree-filter",
        "--index-filter",
        "--parent-filter",
        "--msg-filter",
        "--commit-filter",
        "--tag-name-filter",
        "--open-files-in-pager",
        "--sendmail-cmd",
        "--smtp-server",
        "--to-cmd",
        "--cc-cmd",
        "--header-cmd",
        "--httpd",
        "--browser",
    ];
    // Short ones, each with the subcommand it's one of: `rebase -x '…'`, `clone -u '…'`.
    const SHORT: &[(&str, char)] = &[
        ("rebase", 'x'),
        ("difftool", 'x'),
        ("clone", 'u'),
        ("ls-remote", 'u'),
        ("grep", 'O'),
    ];
    let named = |name: &str| {
        work::spend(2 * args.len());
        args.iter()
            .any(|w| w.kind == WordKind::Fixed && w.text == name)
    };
    let mut code: Vec<Word> = vec![];
    for (i, word) in args.iter().enumerate() {
        let text = word.text.as_str();
        let next = args.get(i + 1);
        if LONG.contains(&text) {
            code.extend(next.cloned());
        } else if let Some((_, value)) = text.split_once('=').filter(|(f, _)| LONG.contains(f)) {
            code.push(Word {
                text: value.to_string(),
                ..word.clone()
            });
        } else if let Some(cluster) = text
            .strip_prefix('-')
            .filter(|c| !c.is_empty() && !c.starts_with('-'))
        {
            for (subcommand, letter) in SHORT {
                let Some(at) = cluster.find(*letter).filter(|_| named(subcommand)) else {
                    continue;
                };
                let rest = &cluster[at + 1..];
                if rest.is_empty() {
                    code.extend(next.cloned());
                } else {
                    code.push(Word {
                        text: rest.to_string(),
                        ..word.clone()
                    });
                }
            }
        }
    }
    // `submodule foreach [--recursive] '…'`: its words, joined, are a command line.
    if let Some(sub) = args.iter().position(|w| w.text == "submodule")
        && let Some(each) = args[sub..].iter().position(|w| w.text == "foreach")
    {
        let words: Vec<Word> = args[sub + each + 1..]
            .iter()
            .skip_while(|w| matches!(w.text.as_str(), "--recursive" | "--quiet" | "-q" | "--"))
            .cloned()
            .collect();
        if !words.is_empty() {
            code.push(Word {
                kind: if words.iter().all(Word::known) {
                    WordKind::Fixed
                } else {
                    WordKind::Dynamic
                },
                ..Word::fixed(join(&words))
            });
        }
    }
    for line in code {
        if line.known() {
            out.absorb(parse_at(&line.text, depth + 1), guessed);
        } else {
            out.not_read(Opaque::KnownAtRun, guessed);
        }
    }
    // `bisect run cmd …` runs a program.
    if let Some(bisect) = args.iter().position(|w| w.text == "bisect")
        && let Some(run) = args[bisect..].iter().position(|w| w.text == "run")
    {
        let words = args[bisect + run + 1..].to_vec();
        if !words.is_empty() {
            let mut runs = Line::default();
            follow(
                Part {
                    words,
                    ..Part::default()
                },
                &mut runs,
                depth + 1,
            );
            out.absorb(runs, guessed);
        }
    }
}

/// More code for a deny to look in.
fn add_code(part: &mut Part, code: String) {
    work::text(part.code.as_deref().unwrap_or_default());
    part.code = Some(match part.code.take() {
        Some(earlier) => format!("{earlier}\n{code}"),
        None => code,
    });
}

/// `sh -c '…'` is what's in the string; `sh` fed from a pipe could be anything; `sh x.sh` is a
/// program like any other. Its options are read as bash, zsh and sh read them, up to `--`, `-`
/// or its first operand, which `-c` makes its code: `bash -c -x '…'` runs the string. fish and
/// csh take the word right after `-c`, so each word from there to the first operand is read as
/// code. A word only known when it runs may be an option, `-c` even (`bash "$F" '…'`): every
/// word after it may then be code.
fn follow_shell(mut part: Part, out: &mut Line, depth: usize) {
    let words = &part.words;
    let mut i = 1;
    // Where its code may begin: right after the flags that hold `c`.
    let mut code_from = None;
    let mut simple = true;
    let mut from_stdin = false;
    let mut operand = None;
    // A word only known when it runs, where an option may be.
    let mut unsure = None;
    while let Some(word) = words.get(i) {
        let w = word.text.as_str();
        if !word.known() {
            // A path (`"$S/x.sh"`), or text that can't start a flag, is its script.
            let operand_like = is_process_substitution(word)
                || word.one_word.as_ref().is_some_and(|around| {
                    around.after.contains(['/', '\\'])
                        || (!around.before.is_empty() && !around.before.starts_with(['-', '+']))
                });
            if operand_like {
                operand = Some(i);
            } else {
                unsure = Some(i);
            }
            simple = false;
            break;
        }
        if w == "--" || w == "-" {
            from_stdin |= w == "-";
            simple = false;
            operand = (i + 1 < words.len()).then_some(i + 1);
            break;
        }
        if let Some(long) = w.strip_prefix("--") {
            simple = false;
            i += 1 + usize::from(matches!(long, "rcfile" | "init-file" | "emulate"));
            continue;
        }
        if let Some(cluster) = w.strip_prefix('-').or_else(|| w.strip_prefix('+')) {
            if w.starts_with('-') && cluster.contains('c') && code_from.is_none() {
                code_from = Some(i + 1);
                simple &= cluster.chars().all(|c| "cleiux".contains(c));
            } else {
                simple = false;
            }
            from_stdin |= cluster.contains('s');
            // Each `o` (and bash's `O`) takes the next word as its value, wherever it stands in
            // the cluster: `bash -oc xtrace '…'` runs '…'. zsh's `O` takes none (`zsh -Oc '…'`),
            // but the words read as code begin right after the cluster either way.
            i += 1 + cluster.chars().filter(|c| matches!(c, 'o' | 'O')).count();
            continue;
        }
        operand = Some(i);
        break;
    }
    let run = |at: usize, out: &mut Line| match words.get(at) {
        Some(code) if code.known() => {
            out.absorb(parse_at(&code.text, depth + 1), false);
        }
        Some(_) => out.not_read(Opaque::KnownAtRun, false),
        None => {}
    };
    if let Some(from) = code_from {
        let to = match (operand, unsure) {
            (Some(at), None) => at,
            _ => words.len().saturating_sub(1),
        };
        if from > to || from >= words.len() {
            out.not_read(Opaque::UnseenSource, false);
        }
        for at in from..=to.min(words.len().saturating_sub(1)) {
            run(at, out);
        }
        part.transparent = simple && operand == Some(from);
    } else if let Some(at) = unsure {
        for at in at + 1..words.len() {
            run(at, out);
        }
        match &part.stdin {
            Some(body) if body.kind == WordKind::Fixed => {
                out.absorb(parse_at(&body.text, depth + 1), false)
            }
            Some(_) => out.not_read(Opaque::KnownAtRun, false),
            None => {}
        }
    } else if operand.is_none() || from_stdin {
        match &part.stdin {
            Some(body) if body.kind == WordKind::Fixed => {
                out.absorb(parse_at(&body.text, depth + 1), false)
            }
            _ => out.not_read(Opaque::UnseenSource, false),
        }
    } else if let Some(at) = operand {
        read_script(&words[at], part.stdin.as_ref(), out, depth, false);
    }
    out.parts.push(part);
}

/// `<(…)`, `>(…)` or zsh's `=(…)`: a name for a command's output.
fn is_process_substitution(word: &Word) -> bool {
    word.kind == WordKind::Dynamic && matches!(word.text.as_str(), "<(…)" | ">(…)" | "=(…)")
}

/// A script that a shell or `source` runs: a file is a program like any other, but standard
/// input (`/dev/stdin`, `/dev/fd/0`, a name only known when it runs that may be one) is the
/// here-document or here-string it's given, and a process substitution (`<(…)`) is text Trek
/// can't see.
fn read_script(file: &Word, stdin: Option<&Word>, out: &mut Line, depth: usize, guessed: bool) {
    if is_process_substitution(file) {
        out.not_read(Opaque::UnseenSource, guessed);
        return;
    }
    let surely = file.kind == WordKind::Fixed && reads_stdin(&file.text);
    let maybe = match (&file.kind, &file.one_word) {
        (WordKind::Fixed, _) => false,
        (_, None) => true,
        (_, Some(around)) => {
            let end = around.after.trim_end_matches(|c: char| c.is_ascii_digit());
            "/dev/stdin".ends_with(&around.after)
                || ["/dev/fd/", "/proc/self/fd/"]
                    .iter()
                    .any(|path| path.ends_with(end) || end.ends_with("/fd/"))
        }
    };
    if !(surely || maybe) {
        // Any other path may lead there too (a link to it, `cd /dev; bash stdin`): text it's
        // given there may be its script, and counts where it surely names a deny's words.
        if let Some(body) = stdin.filter(|body| body.kind == WordKind::Fixed) {
            out.absorb(parse_at(&body.text, depth + 1), true);
        }
        return;
    }
    match stdin {
        Some(body) if body.kind == WordKind::Fixed => {
            out.absorb(parse_at(&body.text, depth + 1), guessed);
        }
        Some(_) => out.not_read(Opaque::KnownAtRun, guessed),
        None if surely => out.not_read(Opaque::UnseenSource, guessed),
        None => {}
    }
}

/// Whether the file at `path` is standard input, or one of the shell's descriptors (a
/// here-string on descriptor 3 is `/dev/fd/3`), however it's spelled (`/dev//stdin`,
/// `/dev/./fd/0`, `/tmp/../dev/stdin`).
fn reads_stdin(path: &str) -> bool {
    let mut names: Vec<&str> = vec![];
    for name in path.split('/') {
        match name {
            "" | "." => {}
            ".." => {
                names.pop();
            }
            name => names.push(name),
        }
    }
    let path = format!("/{}", names.join("/"));
    path == "/dev/stdin"
        || path.starts_with("/dev/fd/")
        || (path.starts_with("/proc/") && path.contains("/fd/"))
}

/// `python -c '…'`: code a deny can look in, and an opaque line if it's only known when it runs
/// (`guessed`: if this may not be the interpreter running at all).
fn follow_interpreter(part: &mut Part, flags: &[&str], out: &mut Line, guessed: bool) {
    let code = part
        .words
        .iter()
        .position(|w| flags.contains(&w.text.as_str()))
        .and_then(|at| part.words.get(at + 1))
        .or(part.stdin.as_ref());
    if let Some(code) = code {
        if code.known() {
            part.code = Some(code.text.clone());
        } else {
            out.not_read(Opaque::KnownAtRun, guessed);
        }
    }
}

/// xargs (`words[0]`) puts the words it reads where its replace string is (`-I{}`), or else
/// after the command's own: whether some may go there.
fn fill_xargs(words: &mut [Word]) -> bool {
    let (replaces, mut only_there) = xargs_flags(words);
    for (replace, from, whole) in replaces {
        work::words(words);
        // BSD's `-J %` puts them in place of a word that is just `%`, or else at the end.
        let mut found = !whole;
        for word in words.iter_mut().skip(from) {
            // A replace string only known when it runs (`-I "$R"`) could be in any word.
            word.filled_in |= replace.as_deref().is_none_or(|r| word.text.contains(r));
            found |= replace.as_deref().is_some_and(|r| word.text == r);
        }
        only_there &= found;
    }
    !only_there
}

/// xargs's own flags, read as GNU and BSD xargs read them, up to its command: the replace strings
/// they set (`-I{}`, `-J %`, `-0rtI%`, `-i`, `--replace=%`), each with the word after it (`None`:
/// only known when it runs) and whether it must be a word of its own (`-J`), and whether what it
/// reads surely goes only there. A count (`-n`, `-L`, `-l`, `--max-args`, `--max-lines`) has GNU
/// xargs add it at the end again. A flag it doesn't know could take the next word or not: past
/// one nothing is sure, and the search for replace strings goes on as if the next word were its
/// value. A word only known when it runs may be a flag that sets one.
#[allow(clippy::type_complexity)]
fn xargs_flags(words: &[Word]) -> (Vec<(Option<String>, usize, bool)>, bool) {
    // Short flags that take a value, written on them or as the next word; that may carry one
    // written on them; that take none.
    const VALUE: &str = "adEIJLnPRSs";
    const MAYBE_VALUE: &str = "eil";
    const NONE: &str = "0oprtx";
    const COUNTS: &str = "nLl";
    let mut replaces = vec![];
    let mut sure = true;
    // The word at `i` may be the value of a flag it doesn't know.
    let mut maybe_value = false;
    let mut i = 1;
    while let Some(word) = words.get(i) {
        let text = word.text.as_str();
        let after_unknown = std::mem::take(&mut maybe_value);
        if word.kind != WordKind::Fixed {
            // A flag, a flag's value or the command: only known when it runs.
            sure = false;
            maybe_value = true;
            replaces.push((None, i + 1, false));
        } else if text == "--" {
            break;
        } else if let Some(long) = text.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (long, None),
            };
            match name {
                "replace" => replaces.push((Some(value.unwrap_or("{}").to_string()), i + 1, false)),
                "max-args" | "max-lines" => sure = false,
                "null" | "verbose" | "interactive" | "exit" | "no-run-if-empty" | "open-tty"
                | "show-limits" | "eof" => {}
                "arg-file" | "delimiter" | "max-procs" | "max-chars" | "process-slot-var" => {
                    i += usize::from(value.is_none());
                }
                _ => {
                    sure = false;
                    maybe_value = value.is_none();
                }
            }
        } else if let Some(cluster) = text.strip_prefix('-').filter(|c| !c.is_empty()) {
            for (at, letter) in cluster.char_indices() {
                let rest = &cluster[at + letter.len_utf8()..];
                if VALUE.contains(letter) || MAYBE_VALUE.contains(letter) {
                    sure &= !COUNTS.contains(letter);
                    let next = VALUE.contains(letter) && rest.is_empty();
                    let value = if next {
                        // The next word, as written, or `None` if it's only known when it runs.
                        words
                            .get(i + 1)
                            .map(|w| (w.kind == WordKind::Fixed).then_some(w.text.as_str()))
                    } else {
                        Some(Some(rest))
                    };
                    let value = match (letter, value) {
                        ('i', Some(Some(""))) => Some(Some("{}")),
                        ('I' | 'J' | 'i', value) => value,
                        _ => None,
                    };
                    if let Some(value) = value {
                        if value.is_none() {
                            sure = false;
                        }
                        replaces.push((
                            value.map(str::to_string),
                            i + 1 + usize::from(next),
                            letter == 'J',
                        ));
                    }
                    i += usize::from(next);
                    break;
                }
                if !NONE.contains(letter) {
                    // It may take the rest of the word, or the next one.
                    sure = false;
                    maybe_value = true;
                }
            }
        } else if !after_unknown {
            // The command's first word (or `-`, which no xargs reads as a flag).
            sure &= text != "-";
            break;
        }
        i += 1;
    }
    replaces.retain(|(replace, ..)| replace.as_deref() != Some(""));
    let only_there = sure && !replaces.is_empty();
    (replaces, only_there)
}

/// GNU parallel (`words[0]`) puts its inputs (from `:::` on, or read) where its replacement
/// strings are (`{}`, `{.}`, `-I @@`'s `@@`), or else last. Where it can't be told which strings
/// those are, any word may be one.
fn fill_parallel(words: &mut [Word]) -> bool {
    let strings = parallel_strings(words);
    let mut inputs = false;
    for word in words.iter_mut().skip(1) {
        work::spend(4 * strings.as_ref().map_or(0, Vec::len));
        inputs |= matches!(word.text.as_str(), ":::" | "::::" | ":::+" | "::::+");
        let named = strings
            .as_ref()
            .is_none_or(|s| s.iter().any(|s| word.text.contains(s.as_str())));
        word.filled_in |= inputs || named || (word.text.contains('{') && word.text.contains('}'));
    }
    true
}

/// The replacement strings GNU parallel's flags set besides `{}` and its kin (`-I @@`, `--er
/// x`), read up to its command; `None` if that can't be told: a flag Trek doesn't know (or a
/// shortened one), one that defines them another way (`--rpl`, `--parens`, `--arg-sep`), or a
/// word only known when it runs.
fn parallel_strings(words: &[Word]) -> Option<Vec<String>> {
    // Flags that take no value; that take one; that take a replacement string.
    const NONE: &[&str] = &[
        "0",
        "null",
        "k",
        "keep-order",
        "u",
        "ungroup",
        "v",
        "verbose",
        "q",
        "quote",
        "tag",
        "lb",
        "line-buffer",
        "bar",
        "progress",
        "eta",
        "dry-run",
        "dryrun",
        "X",
        "m",
        "xargs",
        "will-cite",
        "no-notice",
        "files",
        "shuf",
        "group",
        "t",
        "plus",
        "pipe",
    ];
    const VALUE: &[&str] = &[
        "j",
        "jobs",
        "P",
        "max-procs",
        "n",
        "max-args",
        "N",
        "L",
        "max-lines",
        "l",
        "d",
        "delimiter",
        "a",
        "arg-file",
        "C",
        "colsep",
        "halt",
        "joblog",
        "results",
        "res",
        "delay",
        "timeout",
        "retries",
        "nice",
        "memfree",
        "load",
        "block",
        "tmpdir",
        "workdir",
        "wd",
        "S",
        "sshlogin",
        "sshloginfile",
        "slf",
        "env",
        "header",
        "return",
        "basefile",
        "bf",
        "transferfile",
        "tf",
        "s",
        "max-chars",
        "E",
        "eof",
        "tagstring",
    ];
    const STRING: &[&str] = &[
        "I",
        "er",
        "extensionreplace",
        "bnr",
        "basenamereplace",
        "dnr",
        "dirnamereplace",
        "bner",
        "basenameextensionreplace",
        "seqreplace",
        "slotreplace",
    ];
    let mut strings = vec![];
    let mut i = 1;
    // The word after `i`, as a flag's value.
    let next = |i: &mut usize| -> Option<String> {
        *i += 1;
        let word = words.get(*i)?;
        (word.kind == WordKind::Fixed).then(|| word.text.clone())
    };
    while let Some(word) = words.get(i) {
        if word.kind != WordKind::Fixed {
            return None;
        }
        let text = word.text.as_str();
        if text == "--" || !text.starts_with('-') || text == "-" {
            break;
        }
        if let Some(long) = text.strip_prefix("--") {
            let (name, value) = match long.split_once('=') {
                Some((name, value)) => (name, Some(value.to_string())),
                None => (long, None),
            };
            if name == "replace" {
                strings.push(value.unwrap_or_else(|| "{}".to_string()));
            } else if VALUE.contains(&name) || STRING.contains(&name) {
                let value = match value {
                    Some(value) => value,
                    None => next(&mut i)?,
                };
                if STRING.contains(&name) {
                    strings.push(value);
                }
            } else if !NONE.contains(&name) {
                return None;
            }
        } else {
            let cluster = &text[1..];
            for (at, letter) in cluster.char_indices() {
                let rest = &cluster[at + letter.len_utf8()..];
                let flag = &cluster[at..at + letter.len_utf8()];
                if letter == 'i' {
                    strings.push(if rest.is_empty() { "{}" } else { rest }.to_string());
                    break;
                }
                if NONE.contains(&flag) {
                    continue;
                }
                if VALUE.contains(&flag) || STRING.contains(&flag) {
                    let value = if rest.is_empty() {
                        next(&mut i)?
                    } else {
                        rest.to_string()
                    };
                    if STRING.contains(&flag) {
                        strings.push(value);
                    }
                    break;
                }
                return None;
            }
        }
        i += 1;
    }
    Some(strings)
}

/// `env -S '…'` splits its string into words and reads them as its own, in the string's place:
/// `env -S 'gh pr' merge 1` runs `gh pr merge 1`, and `env -S '-u X gh'` unsets X first. Every
/// env among a wrapper's words gets its strings put in so.
fn split_env_strings(words: &mut Vec<Word>) {
    // env's short flags that take a value.
    const VALUE: &str = "aCLPSu";
    let mut budget = MAX_BRACKETS;
    let mut i = 0;
    while i < words.len() {
        if !(words[i].names_program() && program_name(&words[i].text) == "env") {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while let Some(word) = words.get(j) {
            if word.kind != WordKind::Fixed || budget == 0 {
                break;
            }
            work::words(&words[j..=j]);
            let text = word.text.clone();
            // An attached string keeps the mark of text another program fills in (`find -exec
            // env -S'sh -c {}'`).
            let attached = |value: &str| Word {
                filled_in: word.filled_in,
                ..Word::fixed(value)
            };
            // Its string, and how many words it and its flag take.
            let split = if let Some(rest) = text.strip_prefix("--split-string") {
                match rest.strip_prefix('=') {
                    Some(value) => Some((attached(value), 1)),
                    None if rest.is_empty() => words.get(j + 1).map(|w| (w.clone(), 2)),
                    None => None,
                }
            } else if text == "--" {
                None
            } else if text.starts_with("--") {
                // `--unset X`, `--chdir D` and `--argv0 A` take the next word.
                j += 1 + usize::from(matches!(text.as_str(), "--unset" | "--chdir" | "--argv0"));
                continue;
            } else if text == "-" {
                j += 1;
                continue;
            } else if let Some(cluster) = text.strip_prefix('-') {
                // The first letter that takes a value takes the rest, or the next word.
                match cluster.char_indices().find(|(_, c)| VALUE.contains(*c)) {
                    Some((at, 'S')) => {
                        let rest = &cluster[at + 1..];
                        if rest.is_empty() {
                            words.get(j + 1).map(|w| (w.clone(), 2))
                        } else {
                            Some((attached(rest), 1))
                        }
                    }
                    Some((at, _)) => {
                        j += 1 + usize::from(cluster[at + 1..].is_empty());
                        continue;
                    }
                    None => {
                        j += 1;
                        continue;
                    }
                }
            } else {
                None
            };
            let Some((value, used)) = split else {
                break;
            };
            budget -= 1;
            let end = (j + used).min(words.len());
            work::spend(words.len());
            // What it's split into is env's next words: flags, maybe, or its command.
            words.splice(j..end, env_split(&value));
        }
        i += 1;
    }
}

/// The words `env -S` makes of its string: split at blanks, with quotes and backslashes read; a
/// `#` that starts a word begins a comment, and `\c` ends the string. `${X}` is only known when
/// it runs.
fn env_split(value: &Word) -> Vec<Word> {
    if !value.known() {
        return vec![Word::dynamic(value.text.clone())];
    }
    let mut out = vec![];
    let mut text = String::new();
    let (mut open, mut dynamic) = (false, false);
    let mut quote: Option<char> = None;
    let mut chars = value.text.chars();
    let mut end = |text: &mut String, open: &mut bool, dynamic: &mut bool| {
        if std::mem::take(open) {
            let text = std::mem::take(text);
            out.push(if std::mem::take(dynamic) {
                Word::dynamic(text)
            } else {
                Word::fixed(text)
            });
        }
    };
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c') => {
                end(&mut text, &mut open, &mut dynamic);
            }
            (None, '#') if !open => break,
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => text.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                open = true;
            }
            (_, '\\') => {
                open = true;
                match chars.next() {
                    Some('c') | None => break,
                    Some('_') => text.push(' '),
                    Some('t') => text.push('\t'),
                    Some('n') => text.push('\n'),
                    Some('r') => text.push('\r'),
                    Some('f') => text.push('\x0c'),
                    Some('v') => text.push('\x0b'),
                    Some(other) => text.push(other),
                }
            }
            (_, '$') => {
                dynamic = true;
                open = true;
                text.push('$');
            }
            (_, c) => {
                open = true;
                text.push(c);
            }
        }
    }
    end(&mut text, &mut open, &mut dynamic);
    out
}

fn join(words: &[Word]) -> String {
    words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}
