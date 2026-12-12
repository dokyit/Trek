//! Trek's own rule, in force under the user's: an agent's command never reads or changes the
//! secrets Trek keeps in the system's secret store.
//!
//! On a Mac an MCP connection's sign-ins and tokens live in the shared store
//! (`keychain::SHARED_SERVICE`), whose items belong to `/usr/bin/security`: any program the user
//! runs, an agent's shell included, reads them through that tool without a prompt. This rule
//! refuses the commands that would: `security find-generic-password` (or `add-`, `delete-`, …)
//! naming `dev.trek.Trek*` or one of the shared store's account names, `security dump-keychain
//! -d`, `security -i` (Keychain commands from its input, which Trek can't see), and
//! `secret-tool` naming Trek's service on Linux. Nor does a command read other programs'
//! environments, where Trek hands a password manager's token or a `run_with_secrets` value to the
//! program it runs: `ps -E` (`ps eww`), `/proc/<pid>/environ`; nor reach the folder in Trek's
//! data where Link's sign-in and one-time cards sit while link-cli runs, or change Trek's copy of
//! link-cli. It reads the line through the same shell parse as the user's rules (quoting, flag
//! order, wrappers, `sh -c`, code in a string), and like them sees commands only: a script file
//! the agent wrote and then runs is out of its reach.
//!
//! Unlike a deny the user writes, it doesn't count every line it can't read as a match (that
//! would refuse half of what agents run): only one that is plainly about Trek's items, or whose
//! Keychain command or item names something only known when it runs.

use super::shell::{Line, Part, Word, WordKind, program_name};
use super::{PermissionRule, RuleAction, RuleKind};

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
const ONLY_TEXT: &[&str] = &[
    "echo", "printf", "grep", "egrep", "fgrep", "rg", "ag", "ack", "git", "man", "which", "whatis",
    "apropos", "type", "whereis",
];

/// Programs that put a copy of a file, or a link to it, somewhere else.
const COPIERS: &[&str] = &[
    "ln", "cp", "mv", "install", "ditto", "rsync", "cat", "tee", "dd", "gcp", "gln",
];

/// Whether `text` names one of Trek's items: its services (`dev.trek.Trek`,
/// `dev.trek.Trek.shared`), as a word or inside one (`-sdev.trek.Trek.shared`), or the shared
/// store's account names (`mcp-oauth:…`).
fn names_trek(text: &str) -> bool {
    let text = text.to_lowercase();
    text.contains(&crate::keychain::SERVICE.to_lowercase())
        || crate::keychain::SHARED_PREFIXES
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
    part.code.as_deref().is_some_and(text_reads).then_some(None)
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

fn command_reads(words: &[Word]) -> Option<Caught> {
    let (first, rest) = words.split_first()?;
    if first.kind != WordKind::Fixed {
        // A program only known when it runs (`$S find-generic-password …`): what its words would
        // do to `security` or `secret-tool`. Not its leading flags: `$PAGER -i` is no Keychain.
        let rest = rest.iter().skip_while(|w| w.text.starts_with('-'));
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

/// Whether `path` (`as_path`) is Trek's copy of link-cli (`<data>/tools/link-cli`) or in it.
fn in_link_cli(path: &str) -> bool {
    DATA_FOLDERS
        .iter()
        .any(|d| path.contains(&format!("{d}/tools/link-cli")))
}

/// A line that reaches Link's sign-in or one-time cards in Trek's data folder (any word of it, a
/// script's string included), or changes Trek's copy of link-cli, which then runs with them.
fn reaches_link(line: &Line, raw: &str) -> Option<(Option<String>, Caught)> {
    const FOLDER: &str =
        "It reaches the folder where Link's sign-in and one-time cards sit while Trek uses them.";
    const CLI: &str = "It changes Trek's copy of link-cli, which Trek runs with Link's sign-in.";
    for part in &line.parts {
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
        if writes && paths().any(|p| in_link_cli(&p)) {
            return Some((Some(part.display()), Some(CLI)));
        }
    }
    // A redirect's file (`> …/tools/link-cli/link-cli`) isn't one of the words.
    let raw = as_path(raw);
    if raw.contains('>')
        && raw
            .split('>')
            .skip(1)
            .any(|after| in_link_cli(after.trim_start().split(';').next().unwrap_or_default()))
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
