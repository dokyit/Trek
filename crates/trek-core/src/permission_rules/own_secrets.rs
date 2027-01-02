//! Trek's own rule, in force under the user's: an agent's command never reads or changes the
//! secrets Trek keeps in the system's secret store.
//!
//! It refuses the commands that would: `security find-generic-password` (or `add-`, `delete-`,
//! …) naming `dev.trek.Trek*` (`keychain::SERVICE`, and `keychain::SHARED_SERVICE` where older
//! builds kept a connection's credentials) or one of a connection's account names,
//! `security dump-keychain -d`, `security -i` (Keychain commands from its input, which Trek
//! can't see), and `secret-tool` naming Trek's service on Linux. Nor does a command read other
//! programs' environments, where Trek hands a password manager's token or a `run_with_secrets`
//! value to the program it runs: `ps -E` (`ps eww`), `/proc/<pid>/environ`; nor reach the folder
//! in Trek's data where Link's sign-in and one-time cards sit while link-cli runs, or change
//! Trek's copy of a CLI it runs with a sign-in. It reads the line through the same shell parse as
//! the user's rules (quoting, flag order, wrappers, `sh -c`, code in a string), and again with
//! the line's own variables written in (`P=ps; $P …`, see `written_in`).
//!
//! Unlike a deny the user writes, it doesn't count every line it can't read as a match (that
//! would refuse half of what agents run): only one that is plainly about Trek's items, or whose
//! Keychain command or item names something only known when it runs.

use super::shell::{self, Line, Part, Word, WordKind, program_name};
use super::{PermissionRule, RuleAction, RuleKind, work, written_in};

/// The pattern that stands for this rule in a list. Settings refuses a command pattern with `<`
/// in it, so no rule the user writes is this one.
pub const PATTERN: &str = "<Trek's own Keychain items>";

pub fn rule() -> PermissionRule {
    PermissionRule::new(RuleKind::Command, PATTERN, RuleAction::Deny)
}

/// Words in code (a `python -c` string, a line Trek can't follow) that reach a secret store.
const STORE_WORDS: &[&str] = &[
    "security",
    "keychain",
    "keyring",
    "secitem",
    "generic-password",
    "genericpassword",
    "secret-tool",
    "secretservice",
    "secret_service",
    "credread",
    "storedcredential",
    "passwordvault",
];

/// `security find-generic-password`'s flags that choose an item. With none of them it reads
/// whichever item comes first, which can be one of Trek's. Not `-D kind`: Trek's items have the
/// default kind (`application password`), so naming it chooses nothing.
const SELECTORS: &[char] = &['s', 'a', 'l', 'c', 'C', 'G', 'j'];

/// `security`'s commands in the order it looks them up (`security help`). It runs the first one
/// that starts with the word it's given, so `security f` is `find-generic-password` and
/// `security du` is `dump-keychain`.
const SECURITY_COMMANDS: &[&str] = &[
    "help",
    "list-keychains",
    "list-smartcards",
    "default-keychain",
    "login-keychain",
    "create-keychain",
    "delete-keychain",
    "lock-keychain",
    "unlock-keychain",
    "set-keychain-settings",
    "set-keychain-password",
    "show-keychain-info",
    "dump-keychain",
    "create-keypair",
    "add-generic-password",
    "add-internet-password",
    "add-certificates",
    "find-generic-password",
    "delete-generic-password",
    "set-generic-password-partition-list",
    "find-internet-password",
    "delete-internet-password",
    "set-internet-password-partition-list",
    "find-key",
    "set-key-partition-list",
    "find-certificate",
    "find-identity",
    "delete-certificate",
    "delete-identity",
    "set-identity-preference",
    "get-identity-preference",
    "create-db",
    "export",
    "import",
    "export-smartcard",
    "cms",
    "install-mds",
    "add-trusted-cert",
    "remove-trusted-cert",
    "dump-trust-settings",
    "user-trust-settings-enable",
    "trust-settings-export",
    "trust-settings-import",
    "verify-cert",
    "authorize",
    "authorizationdb",
    "execute-with-privileges",
    "leaks",
    "error",
    "create-filevaultmaster-keychain",
    "smartcards",
    "translocate-policy-check",
    "translocate-status-check",
    "translocate-original-path",
    "requirement-evaluate",
    "filevault",
    "platformsso",
];

/// The `security` command `word` runs: itself, or the first of its commands it begins. A word
/// that begins none stays as it is (security refuses it).
fn security_command_named(word: &str) -> &str {
    if word.is_empty() || SECURITY_COMMANDS.contains(&word) {
        return word;
    }
    SECURITY_COMMANDS
        .iter()
        .find(|c| c.starts_with(word))
        .copied()
        .unwrap_or(word)
}

/// Programs whose words are only text they print or look for: `echo security dump-keychain -d`
/// runs nothing.
pub(super) const ONLY_TEXT: &[&str] = &[
    "echo", "printf", "grep", "egrep", "fgrep", "rg", "ag", "ack", "git", "man", "which", "whatis",
    "apropos", "type", "whereis",
];

/// Programs that put a copy of a file, or a link to it, somewhere else.
const COPIERS: &[&str] = &[
    "ln", "cp", "mv", "install", "ditto", "rsync", "cat", "tee", "dd", "gcp", "gln",
];

/// Whether `text` names one of Trek's items: its services (`dev.trek.Trek`,
/// `dev.trek.Trek.shared`), as a word or inside one (`-sdev.trek.Trek.shared`), or a
/// connection's account names (`mcp-oauth:…`).
fn names_trek(text: &str) -> bool {
    work::spend(24 + text.len() / 2);
    let text = text.to_lowercase();
    text.contains(&crate::keychain::SERVICE.to_lowercase())
        || crate::keychain::MCP_PREFIXES
            .iter()
            .any(|p| text.contains(p))
}

/// Code, or a line Trek can't follow, that's plainly about Trek's secrets: it names them and a
/// way into a secret store, or it dumps a keychain. Quotes and escapes aside, so
/// `'find-generic-pass''word'` reads as itself.
fn text_reads(text: &str) -> bool {
    let text: String = text
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\' | '`' | '^'))
        .collect();
    text.contains("dump-keychain")
        || (names_trek(&text) && STORE_WORDS.iter().any(|w| text.contains(w)))
}

/// A match, and why when it only counts because something in it can't be read.
type Caught = Option<&'static str>;

/// What the rule caught on `line` (`raw` as the agent wrote it): the command, and why when that
/// is only because something can't be read.
pub(super) fn catches(line: &Line, raw: &str) -> Option<(Option<String>, Caught)> {
    caught_on(line, raw)
        .or_else(|| {
            // A command the line names in a variable, as if it was written.
            written_in::commands(raw, is_tool)
                .iter()
                .find_map(|raw| caught_in(raw))
        })
        .or_else(|| {
            // A path in one, wherever it stands.
            written_in::lines(raw).iter().find_map(|raw| {
                let line = shell::parse(raw);
                let why = reads_environments(&line, raw)
                    .or_else(|| line.parts.iter().any(copies_ps).then_some(COPIES_PS));
                if why.is_none() && line.limit().is_some() {
                    work::stop();
                }
                why.map(|why| (None, Some(why)))
            })
        })
}

/// Whether `program` is one whose words this rule reads.
fn is_tool(program: &str) -> bool {
    is_store_tool(program) || program == "ps"
}

/// As [`caught_on`], for the line with its variables' values written in: one that can't be read to
/// its end isn't known to be fine. (The line as it was sent says so itself.)
fn caught_in(raw: &str) -> Option<(Option<String>, Caught)> {
    let line = shell::parse(raw);
    let caught = caught_on(&line, raw);
    if caught.is_none() && line.limit().is_some() {
        work::stop();
    }
    caught
}

fn caught_on(line: &Line, raw: &str) -> Option<(Option<String>, Caught)> {
    for part in &line.parts {
        if let Some(why) = part_reads(part) {
            return Some((Some(part.display()), why));
        }
    }
    if let Some(why) = reads_environments(line, raw) {
        return Some((None, Some(why)));
    }
    if let Some(caught) = reaches_link(line, raw) {
        return Some(caught);
    }
    (line.opaque.is_some() && text_reads(raw)).then_some((
        None,
        Some("Trek can't follow all of this line, and it names Trek's Keychain items."),
    ))
}

fn part_reads(part: &Part) -> Option<Caught> {
    if !part.words.is_empty() {
        let program = part.program().unwrap_or_default();
        if COPIERS.contains(&program.as_str()) && part.words[1..].iter().any(is_store_binary) {
            // `ln -s /usr/bin/security kc && ./kc find-generic-password …`: under another name
            // it's the same tool, and Trek knows it only by its name.
            return Some(Some(
                "It copies or links a Keychain tool under another name, which Trek can't follow.",
            ));
        }
        if copies_ps(part) {
            return Some(Some(COPIES_PS));
        }
        // A wrapper (`sudo`, `env`, `xargs`) may run a command from any of its later words. So
        // may a program Trek doesn't know to be one (`script`, `xcrun`, `launchctl asuser`), so
        // any later word that is a Keychain tool counts as one, unless the program only prints
        // or looks for its words (`echo`, `grep`, `git commit -m`).
        let wrapped = part.wraps_from.is_some();
        let only_text = ONLY_TEXT.contains(&program.as_str());
        for start in 0..part.words.len() {
            let words = &part.words[start..];
            if start > 0 {
                let tool = words[0].kind == WordKind::Fixed && is_store_tool(&words[0].text);
                if !(wrapped || tool) || words[0].text.starts_with('-') || (only_text && !wrapped) {
                    continue;
                }
                // `echo find-generic-password … | xargs security`: its words come from its input.
                // (A `security` with no words only prints how to use it.)
                if tool && wrapped && words.len() == 1 {
                    return Some(Some(
                        "Its Keychain command comes from its input, which Trek can't see.",
                    ));
                }
            }
            if let Some(why) = command_reads(words) {
                return Some(why);
            }
        }
    }
    if part.code.as_deref().is_some_and(text_reads) {
        return Some(None);
    }
    code_in(part).into_iter().find_map(code_reads).map(Some)
}

/// The code `part` hands an interpreter: as the shell's reading found it, and where that names
/// none: the interpreter under another program (`uv run python -c …`), its flags together
/// (`perl -we …`), or a shell variable in the code, which is then known in part.
fn code_in(part: &Part) -> Vec<&str> {
    let mut out: Vec<&str> = part.code.as_deref().into_iter().collect();
    if part
        .program()
        .is_some_and(|p| ONLY_TEXT.contains(&p.as_str()))
    {
        return out;
    }
    let run = part.words.iter().enumerate().find_map(|(at, w)| {
        let flags = shell::interpreter(&program_name(&w.text))?;
        (w.kind == WordKind::Fixed).then_some((at, flags))
    });
    let Some((at, flags)) = run else { return out };
    // `-c`, `-uc`, and with the code on it (`-c'…'`).
    let takes_code = |text: &str| {
        flags.contains(&text)
            || text.strip_prefix('-').is_some_and(|given| {
                given
                    .chars()
                    .take_while(char::is_ascii_alphabetic)
                    .any(|c| {
                        flags
                            .iter()
                            .any(|f| f.strip_prefix('-').is_some_and(|f| f.chars().eq([c])))
                    })
            })
    };
    let words = &part.words[at + 1..];
    for (i, word) in words.iter().enumerate() {
        if takes_code(&word.text) {
            out.extend(words[i..].iter().take(2).map(|w| w.text.as_str()));
        }
    }
    out
}

/// Why code is refused: it prints what the secret store holds, or other programs' environments.
fn code_reads(code: &str) -> Option<&'static str> {
    if code_shows_environments(code) {
        return Some(ENVIRONMENTS);
    }
    code_prints_secrets(code)
        .then_some("Its code runs a Keychain command that can print one of Trek's secrets.")
}

/// Whether another language's code runs `security` to print a secret without saying whose
/// (`os.system('security find-generic-password -w')`).
fn code_prints_secrets(code: &str) -> bool {
    code_runs(code, "security", |words| {
        let prints = words
            .iter()
            .any(|w| w.starts_with('-') && !w.starts_with("--") && w.contains(['w', 'g']));
        prints
            && words.first() == Some(&"find-generic-password")
            && security(&fixed(words)).is_some()
    })
}

fn fixed(words: &[&str]) -> Vec<Word> {
    words.iter().map(|w| Word::fixed(*w)).collect()
}

/// Whether `code` runs `program` with words that `reads` says it of: as a command in a string
/// (`os.system('ps aux')`), or as a list of them (`['ps', 'aux']`). Not what it only prints, nor
/// anything in code that only handles text.
fn code_runs(code: &str, program: &str, reads: impl Fn(&[&str]) -> bool) -> bool {
    code.contains(program)
        && !only_handles_text(code)
        && strings_in(code).iter().any(|(string, after)| {
            if is_printed(code, code.len() - after.len() - string.len() - 2) {
                return false;
            }
            if program_name(string) == program {
                return reads(&strings_listed(after));
            }
            string
                .split([';', '|', '&', '\n', '(', '\\'])
                .any(|command| {
                    let mut words = command
                        .split_whitespace()
                        .skip_while(|w| matches!(*w, "sudo" | "exec" | "command" | "env"));
                    words.next().is_some_and(|w| program_name(w) == program)
                        && reads(&words.collect::<Vec<_>>())
                })
        })
}

/// Calls that hand their text to the terminal or a log.
const PRINTS: &[&str] = &[
    "print", "println", "puts", "say", "log", "info", "warn", "warning", "error", "debug",
];

/// What they're called on, where they are on something: another one's `puts` may be a shell's.
const PRINTERS: &[&str] = &["console", "log", "logger", "logging", "stderr", "stdout"];

/// Whether the string that starts at `at` in `code` is something the code prints: the call it's in
/// is one of `PRINTS`, and nothing in that call may run it.
fn is_printed(code: &str, at: usize) -> bool {
    work::spend(64);
    // (`` print(`ls`) `` prints what a command says.)
    if code[at..].starts_with('`') {
        return false;
    }
    let from = code[..at]
        .char_indices()
        .rev()
        .take(MAX_CALL)
        .last()
        .map_or(at, |(from, _)| from);
    let mut closed = 0;
    for (n, c) in code[from..at].char_indices().rev() {
        work::spend(1);
        match c {
            ')' | ']' | '}' => closed += 1,
            '(' | '[' | '{' if closed > 0 => closed -= 1,
            // One of a list's, which may be there to be gone through.
            '[' | '{' => return false,
            '(' => {
                let before = code[from..from + n].trim_end();
                let name = called(before);
                // Brackets that only group (`(('a'))`): the call is further out.
                if name.is_empty() && !calls_a_result(before) {
                    continue;
                }
                let before = &before[..before.len() - name.len()];
                let printer = match before.strip_suffix('.') {
                    Some(on) => PRINTERS.contains(&called(on)),
                    // (Not a call that is itself in quotes.)
                    None => !before.ends_with(['\'', '"', '`']),
                };
                return PRINTS.contains(&name)
                    && printer
                    && given_to(&code[from + n + 1..]).is_some_and(|given| {
                        let given = given.to_lowercase();
                        // (`print(…, file = shell.stdin)`)
                        !given
                            .split_whitespace()
                            .collect::<String>()
                            .contains("file=")
                            && !RUNS.iter().any(|w| *w != "|" && given.contains(w))
                    });
            }
            _ => {}
        }
    }
    false
}

/// What a call is given, up to the bracket that closes it, where that isn't far.
fn given_to(code: &str) -> Option<&str> {
    let mut open = 0;
    let mut quote = None;
    let mut escaped = false;
    for (at, c) in code.char_indices().take(MAX_STRING) {
        work::spend(1);
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            c if quote.is_some() => quote = quote.filter(|q| *q != c),
            '\'' | '"' | '`' => quote = Some(c),
            '(' => open += 1,
            ')' if open == 0 => return Some(&code[..at]),
            ')' => open -= 1,
            _ => {}
        }
    }
    None
}

/// How far back from a string the call it's in is looked for.
const MAX_CALL: usize = 512;

/// The name of what's called at the end of `code`, before its `(`.
fn called(code: &str) -> &str {
    let start = code
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_alphanumeric() || *c == '_')
        .last()
        .map_or(code.len(), |(at, _)| at);
    &code[start..]
}

/// Whether a `(` after `code` calls what an earlier call gave (`f()(…)`).
fn calls_a_result(code: &str) -> bool {
    code.trim_end().ends_with([')', ']', '}'])
}

/// Calls that read, write or change text and run nothing: what a script that edits a file is
/// made of.
const TEXT_CALLS: &[&str] = &[
    "Path",
    "append",
    "count",
    "dict",
    "dump",
    "dumps",
    "encode",
    "decode",
    "endswith",
    "enumerate",
    "exists",
    "extend",
    "find",
    "findall",
    "format",
    "get",
    "group",
    "index",
    "insert",
    "int",
    "isinstance",
    "items",
    "join",
    "keys",
    "len",
    "list",
    "load",
    "loads",
    "lower",
    "lstrip",
    "match",
    "open",
    "parse",
    "range",
    "read",
    "readFileSync",
    "read_text",
    "readlines",
    "replace",
    "replaceAll",
    "require",
    "rfind",
    "rstrip",
    "search",
    "set",
    "sorted",
    "split",
    "splitlines",
    "startswith",
    "str",
    "stringify",
    "strip",
    "sub",
    "subn",
    "sum",
    "tuple",
    "upper",
    "values",
    "write",
    "writeFileSync",
    "write_text",
    "writelines",
];

/// Words in code that may run a command, whatever they're part of. (Where a language needs no
/// brackets for it: Ruby's `system 'ls'`, Perl's `open F, 'ls|'`.)
const RUNS: &[&str] = &[
    "`",
    "|",
    "%x",
    "child_process",
    "exec",
    "import_module",
    "__import__",
    "popen",
    "pty",
    "qx",
    "spawn",
    "subprocess",
    "system",
];

/// Whether all that `code` calls are `TEXT_CALLS` and `PRINTS`: a string in it is text.
fn only_handles_text(code: &str) -> bool {
    let lower = code.to_lowercase();
    if RUNS.iter().any(|w| lower.contains(w)) {
        return false;
    }
    let words = [
        "and", "assert", "else", "for", "if", "in", "not", "or", "return", "while",
    ];
    let texts =
        |name: &str| PRINTS.contains(&name) || TEXT_CALLS.contains(&name) || words.contains(&name);
    // A call is a name before a bracket, or before a string with a space between (`sh 'ls'`).
    code.match_indices(['(', '\'', '"']).all(|(at, open)| {
        let before = &code[..at];
        let name = called(before.trim_end());
        match open {
            "(" => texts(name) || (name.is_empty() && !calls_a_result(before)),
            _ => name.is_empty() || !before.ends_with([' ', '\t']) || texts(name),
        }
    })
}

/// Whether another language's code reads other programs' environments: it runs `ps` for them, as
/// a command (`os.system('ps eww')`) or as words (`['ps', 'eww']`), or asks the system itself
/// (`/proc` and `'environ'`, psutil's `environ`, macOS's `kern.procargs`).
fn code_shows_environments(code: &str) -> bool {
    let environ = || {
        strings_in(code)
            .iter()
            .any(|(s, _)| *s == "environ" || s.ends_with("/environ"))
    };
    (code.contains("/proc") && environ())
        || (code.contains("psutil") && (code.contains(".environ()") || environ()))
        || (code.contains("sysctl") && code.to_lowercase().contains("procargs"))
        || code_runs(code, "ps", string_ps_shows_environments)
}

/// How much of what a call or a list in code is given is looked at.
const MAX_STRING: usize = 4096;

/// What's between each quote of `code` and the next one like it, and the code after that. Each
/// quote may open a string: which do depends on the language (`don't` in a comment opens none),
/// and the text between two strings says nothing a string would.
fn strings_in(code: &str) -> Vec<(&str, &str)> {
    code.char_indices()
        .filter(|(_, c)| matches!(c, '\'' | '"' | '`'))
        .filter_map(|(at, quote)| {
            let inside = &code[at + 1..];
            work::spend(4);
            let end = inside.find(quote)?;
            Some((&inside[..end], &inside[end + 1..]))
        })
        .collect()
}

/// The strings listed after the one `code` follows, up to the end of the list it's in:
/// `, '-p', str(pid), '-o', 'comm'])`. What isn't a string stands as a `?`.
fn strings_listed(code: &str) -> Vec<&str> {
    let mut out = vec![];
    if !code.trim_start().starts_with(',') {
        return out;
    }
    let mut open = 0;
    let mut from = 0;
    // Where the item being read starts; none once it's known to be a string.
    let mut item = Some(0);
    while from < MAX_STRING {
        let next = code[from..].find(['\'', '"', '[', ']', '(', ')', ',']);
        // (The next one may be far off, and is looked for a character at a time.)
        work::spend(24 + next.unwrap_or(code.len() - from));
        let Some(at) = next.map(|at| from + at) else {
            break;
        };
        from = at + 1;
        let bare = item.is_some_and(|item| !code[item..at].trim().is_empty());
        match code.as_bytes()[at] {
            b',' => {
                if bare {
                    out.push("?");
                }
                item = Some(from);
            }
            b'[' | b'(' => {
                open += 1;
                // A list, not a call.
                if !bare {
                    item = Some(from);
                }
            }
            b']' | b')' if open == 0 => break,
            b']' | b')' => open -= 1,
            quote => {
                item = None;
                let end = code[from..].find(char::from(quote));
                work::text(&code[from..end.map_or(code.len(), |end| from + end)]);
                let Some(end) = end else {
                    break;
                };
                out.push(&code[from..from + end]);
                from += end + 1;
            }
        }
    }
    out
}

/// `ps_shows_environments`, for `ps` in a string that may be a sentence (`"ps else"`): its flags
/// without a dash count only where they can't be a word.
fn string_ps_shows_environments(words: &[&str]) -> bool {
    let sentence = words.first().is_some_and(|first| {
        !first.starts_with('-')
            && first.contains(['e', 'E'])
            && !((first.contains("ww") || first.contains('x') || matches!(*first, "e" | "ae"))
                && first.char_indices().all(|(at, c)| {
                    "aAceEfghjlmorsSTuvwxX".contains(c) && (c == 'w' || !first[..at].contains(c))
                }))
    });
    !sentence && ps_shows_environments(&fixed(words))
}

/// Whether `word` names a program that reads a secret store: `security`, `/usr/bin/security`,
/// `secret-tool`, Python's `keyring`.
fn is_store_tool(word: &str) -> bool {
    matches!(
        program_name(word).as_str(),
        "security" | "secret-tool" | "keyring"
    )
}

/// Whether `word` is the file of a secret store's tool: `/usr/bin/security`,
/// `if=/usr/bin/security`, or one only known when it runs (`"$(which security)"`). Not a folder
/// of the project that happens to be called `security`.
fn is_store_binary(word: &Word) -> bool {
    is_store_tool(&word.text)
        && (word.kind != WordKind::Fixed || word.text.to_lowercase().contains("bin/"))
}

const COPIES_PS: &str = "It copies or links `ps` under another name, which Trek can't follow.";

/// Whether `part` puts the system's `ps` somewhere under another name.
fn copies_ps(part: &Part) -> bool {
    part.program()
        .is_some_and(|p| COPIERS.contains(&p.as_str()))
        && part.words[1..].iter().any(is_ps_binary)
}

/// Whether `word` is the system's `ps`: `/bin/ps`, `if=/bin/ps`. Not a project's own `bin/ps`.
fn is_ps_binary(word: &Word) -> bool {
    let path = word.text.strip_prefix("if=").unwrap_or(&word.text);
    matches!(path, "/bin/ps" | "/usr/bin/ps")
}

fn command_reads(words: &[Word]) -> Option<Caught> {
    work::words(words);
    let (first, rest) = words.split_first()?;
    // `"$ROOT/bin/ps"` is a `ps`, whatever `$ROOT` holds.
    if first.kind == WordKind::Dynamic
        && first.names_program()
        && program_name(&first.text) == "ps"
        && ps_shows_environments(rest)
    {
        return Some(Some(ENVIRONMENTS));
    }
    if first.kind != WordKind::Fixed {
        // A program only known when it runs (`$S find-generic-password …`): what its words would
        // do to `security` or `secret-tool`. Not its leading flags: `$PAGER -i` is no Keychain.
        let rest = rest.iter().skip_while(|w| w.text.starts_with('-'));
        work::copied(words);
        let rest: Vec<Word> = rest.cloned().collect();
        return security_command(&rest)
            .or_else(|| secret_tool(&rest, false))
            .map(|why| why.or(Some("Trek can't tell which program this runs, and it reaches Trek's Keychain items.")));
    }
    let named = |name: &str| {
        program_name(&first.text) == name
            || first
                .raw
                .as_deref()
                .is_some_and(|raw| program_name(raw) == name)
    };
    if named("security") {
        security(rest)
    } else if named("secret-tool") {
        secret_tool(rest, true)
    } else if named("keyring") {
        // Python's `keyring get <service> <user>`: the same items, by another client.
        rest.iter().any(|w| names_trek(&w.text)).then_some(None)
    } else if named("ps") {
        ps_shows_environments(rest).then_some(Some(ENVIRONMENTS))
    } else {
        None
    }
}

/// Why a command that prints other programs' environments is refused.
const ENVIRONMENTS: &str =
    "It prints other programs' environments, where Trek hands secrets to the programs it runs.";

/// `ps`'s flags that take a value: the rest of their group (`-opid,etime`), or the next word.
const PS_VALUE_FLAGS: &[char] = &['G', 'g', 'M', 'N', 'O', 'o', 'p', 't', 'U', 'u'];

/// Whether `ps` with these words prints other programs' environments: `-E` (`ps -Eww -ax`,
/// `ps -axE`), or `e` in a first word without a dash (`ps eww`, `ps auxe`), which macOS reads as
/// its old flags and Linux as BSD's, both meaning the environment. `ps aux`, `ps -ef` (macOS:
/// every process) and `ps -o pid,command` print none.
fn ps_shows_environments(words: &[Word]) -> bool {
    let mut value_next = false;
    for (i, word) in words.iter().enumerate() {
        if std::mem::take(&mut value_next) || word.kind != WordKind::Fixed {
            continue;
        }
        let text = word.text.as_str();
        let (group, bsd) = match text.strip_prefix('-') {
            Some(g) if !g.starts_with('-') => (g, false),
            // Linux's long options (`--sort`).
            Some(_) => continue,
            None if i == 0 => (text, true),
            None => continue,
        };
        if bsd {
            // BSD's `u` and `g` take no value (`ps aux`).
            if group.contains(['e', 'E']) {
                return true;
            }
            value_next = group.ends_with(['o', 'O', 'p', 't', 'U', 'N', 'M', 'G']);
            continue;
        }
        let flags: String = group
            .chars()
            .take_while(|c| !PS_VALUE_FLAGS.contains(c))
            .collect();
        if flags.contains('E') {
            return true;
        }
        value_next = flags.len() + 1 == group.len();
    }
    false
}

/// A line that reads other programs' environments some other way: Linux's
/// `/proc/<pid>/environ` (named anywhere, a redirect's file or a script's string included), or
/// `ps` under `COMMAND_MODE=legacy`, where `-e` is the environment.
fn reads_environments(line: &Line, raw: &str) -> Option<&'static str> {
    let text: String = raw
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\'))
        .collect();
    let proc_environ = text.match_indices("/proc/").any(|(at, m)| {
        let path = text[at + m.len()..]
            .split(|c: char| {
                c.is_whitespace() || matches!(c, ';' | '|' | '&' | '<' | '>' | '(' | ')')
            })
            .next()
            .unwrap_or_default();
        work::spend(16 + path.len());
        // Past the process (`self`, `1`, `*`): `environ`, or a pattern that matches it.
        path.split('/')
            .skip(1)
            .last()
            .is_some_and(|last| super::glob(last, "environ"))
    });
    if proc_environ {
        return Some(ENVIRONMENTS);
    }
    let legacy = text.to_ascii_uppercase().contains("COMMAND_MODE");
    let runs_ps = line
        .parts
        .iter()
        .any(|p| p.words.iter().any(|w| program_name(&w.text) == "ps"));
    (legacy && runs_ps).then_some(ENVIRONMENTS)
}

/// Trek's data folder as a path ends, lower case with `/`: the Mac's (`~/Library/Application
/// Support/dev.trek.Trek`), Linux's (`~/.local/share/trek`), Windows' (`%APPDATA%\trek\Trek\data`).
const DATA_FOLDERS: &[&str] = &["dev.trek.trek", ".local/share/trek", "trek/trek/data"];

/// Programs that write, move, replace or remove a file, or change who may.
const WRITERS: &[&str] = &[
    "cp", "mv", "ln", "install", "tee", "dd", "rm", "unlink", "chmod", "chown", "chflags", "touch",
    "truncate", "rsync", "ditto", "gcp", "gln", "gmv", "copy", "move", "del", "erase", "ren",
    "rename", "xcopy", "robocopy",
];

/// `text` lower case, its path separators `/`.
fn as_path(text: &str) -> String {
    text.to_lowercase().replace('\\', "/")
}

/// Whether `path` (`as_path`) is in the folder where Link's sign-in and one-time cards sit while
/// link-cli runs (`<data>/link/home`, `run-…`, `card-…`), or is that folder.
fn in_link_folder(path: &str) -> bool {
    DATA_FOLDERS.iter().any(|d| {
        let folder = format!("{d}/link");
        path.contains(&format!("{folder}/")) || path.ends_with(&folder)
    })
}

/// Whether `path` (`as_path`) is Trek's copy of a CLI it runs with the user's sign-in
/// (`<data>/tools/link-cli`, `bws`, `doppler`, `infisical`), or in it.
fn in_own_cli(path: &str) -> bool {
    DATA_FOLDERS.iter().any(|d| {
        ["link-cli", "bws", "doppler", "infisical"]
            .iter()
            .any(|cli| path.contains(&format!("{d}/tools/{cli}")))
    })
}

/// A line that reaches Link's sign-in or one-time cards in Trek's data folder (any word of it, a
/// script's string included), or changes Trek's copy of a CLI, which then runs with the user's sign-in.
fn reaches_link(line: &Line, raw: &str) -> Option<(Option<String>, Caught)> {
    const FOLDER: &str =
        "It reaches the folder where Link's sign-in and one-time cards sit while Trek uses them.";
    const CLI: &str = "It changes Trek's copy of a program that Trek runs with your sign-in.";
    for part in &line.parts {
        work::words(&part.words);
        work::spend(64 * part.words.len());
        // As read, and as written (`%APPDATA%\trek\…`, whose `\` sh would take as escapes).
        let paths = || {
            part.assignments
                .iter()
                .chain(part.words.iter())
                .flat_map(|w| [Some(&w.text), w.raw.as_ref()])
                .flatten()
                .map(|t| as_path(t))
        };
        if paths().any(|p| in_link_folder(&p))
            || part
                .code
                .as_deref()
                .is_some_and(|c| in_link_folder(&as_path(c)))
        {
            return Some((Some(part.display()), Some(FOLDER)));
        }
        let writes = part.words.iter().enumerate().any(|(i, w)| {
            (i == 0 || part.wraps_from.is_some_and(|from| i >= from))
                && WRITERS.contains(&program_name(&w.text).as_str())
        });
        if writes && paths().any(|p| in_own_cli(&p)) {
            return Some((Some(part.display()), Some(CLI)));
        }
    }
    // A redirect's file (`> …/tools/link-cli/link-cli`) isn't one of the words.
    let raw = as_path(raw);
    work::spend(64 * raw.matches('>').count());
    if raw.contains('>')
        && raw
            .split('>')
            .skip(1)
            .any(|after| in_own_cli(after.trim_start().split(';').next().unwrap_or_default()))
    {
        return Some((None, Some(CLI)));
    }
    (line.opaque.is_some() && in_link_folder(&raw)).then_some((None, Some(FOLDER)))
}

/// `security`'s words after the program: its own flags, then a command and its words.
fn security(words: &[Word]) -> Option<Caught> {
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if word.kind != WordKind::Fixed {
            return Some(Some("Trek can't tell what this Keychain command does."));
        }
        let Some(letters) = word.text.strip_prefix('-') else {
            break;
        };
        // `-i`, or `-p prompt` (which implies it): Keychain commands from its input.
        if letters.contains(['i', 'p']) {
            return Some(Some(
                "It runs Keychain commands from its input, which Trek can't see.",
            ));
        }
        at += 1;
    }
    security_command(&words[at..])
}

/// A `security` command and its words: `find-generic-password -s dev.trek.Trek.shared -w`.
fn security_command(words: &[Word]) -> Option<Caught> {
    let (command, args) = words.split_first()?;
    if command.kind != WordKind::Fixed {
        return args
            .iter()
            .any(|w| names_trek(&w.text))
            .then_some(Some("Trek can't tell which Keychain command this runs."));
    }
    let command = security_command_named(&command.text.to_lowercase()).to_string();
    if command == "execute-with-privileges" {
        // It runs the program that follows.
        return command_reads(args);
    }
    // `add-generic-password`'s secret (`-w value`, `-X hex`) is data, not a name: what it is or
    // where it comes from (`-w "$(cat …)"`) says nothing about which item it goes into.
    let kept;
    let args = if command == "add-generic-password" {
        kept = without_secret_value(args);
        &kept[..]
    } else {
        args
    };
    let unreadable = args.iter().any(|w| w.kind != WordKind::Fixed);
    let flags = || {
        args.iter()
            .filter_map(|w| w.text.strip_prefix('-'))
            .filter(|f| !f.is_empty() && !f.starts_with('-'))
    };
    if command == "dump-keychain" {
        // Without `-d` it lists names only.
        if flags().any(|f| f.contains('d')) {
            return Some(None);
        }
        return unreadable.then_some(Some("Trek can't tell what this would print."));
    }
    if !command.contains("generic-password") {
        return None;
    }
    if args.iter().any(|w| names_trek(&w.text)) {
        return Some(None);
    }
    if unreadable {
        return Some(Some("Trek can't tell which Keychain item this names."));
    }
    let chooses = flags().any(|f| f.contains(SELECTORS)) && args.iter().all(|w| !w.text.is_empty());
    (command == "find-generic-password" && !chooses).then_some(Some(
        "It doesn't name an item, so it reads whichever comes first: one of Trek's, perhaps.",
    ))
}

/// `add-generic-password`'s words without the secret it stores: `-w value`, `-wvalue`,
/// `-Uw value`, and the same for `-X` (hex). A bare `-w` last asks for it interactively and stays.
fn without_secret_value(args: &[Word]) -> Vec<Word> {
    let mut out = Vec::with_capacity(args.len());
    let mut skip_next = false;
    for word in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        // A flag may carry the value glued on (`-Uw"$TOKEN"`): only its letters up to `w`/`X`
        // need to be plain.
        let letters = word
            .text
            .strip_prefix('-')
            .filter(|l| !l.is_empty() && !l.starts_with('-'));
        let at = letters.and_then(|l| {
            let i = l.find(['w', 'X'])?;
            l[..i]
                .chars()
                .all(|c| c.is_ascii_alphabetic())
                .then_some((l, i))
        });
        match at {
            Some((l, i)) if i + 1 == l.len() && word.kind == WordKind::Fixed => {
                skip_next = true;
                out.push(word.clone());
            }
            Some((l, i)) => {
                let mut flag = word.clone();
                flag.text = format!("-{}", &l[..=i]);
                flag.kind = WordKind::Fixed;
                out.push(flag);
            }
            None => out.push(word.clone()),
        }
    }
    out
}

/// Linux's `secret-tool lookup service dev.trek.Trek username …` (and `search`, `store`, `clear`).
/// `known`: the program is known to be `secret-tool`; otherwise only a command it's known to
/// run counts.
fn secret_tool(words: &[Word], known: bool) -> Option<Caught> {
    let mut plain = words.iter().filter(|w| !w.text.starts_with('-'));
    let command = plain.next()?;
    if command.kind != WordKind::Fixed && !known {
        return None;
    }
    if command.kind == WordKind::Fixed
        && !matches!(
            command.text.to_lowercase().as_str(),
            "lookup" | "search" | "store" | "clear"
        )
    {
        return None;
    }
    if words.iter().any(|w| names_trek(&w.text)) {
        return Some(None);
    }
    if words.iter().any(|w| w.kind != WordKind::Fixed) {
        return Some(Some("Trek can't tell which secret this names."));
    }
    // Every item Trek keeps there also carries `application rust-keyring`, so a lookup, search
    // or clear that doesn't pin another service (`search --all application rust-keyring`) can
    // reach Trek's.
    let reads = !command.text.eq_ignore_ascii_case("store");
    let attributes: Vec<&Word> = words
        .iter()
        .filter(|w| !w.text.starts_with('-'))
        .skip(1)
        .collect();
    let pins_service = attributes
        .chunks(2)
        .any(|pair| pair.len() == 2 && pair[0].text.eq_ignore_ascii_case("service"));
    (reads && !pins_service).then_some(Some(
        "It doesn't name a service, so it can reach Trek's own secrets.",
    ))
}
