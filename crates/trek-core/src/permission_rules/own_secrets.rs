//! Trek's own rule, in force under the user's: an agent's command never reads or changes the
//! secrets Trek keeps in the system's secret store.
//!
//! On a Mac an MCP connection's sign-ins and tokens live in the shared store
//! (`keychain::SHARED_SERVICE`), whose items belong to `/usr/bin/security`: any program the user
//! runs, an agent's shell included, reads them through that tool without a prompt. This rule
//! refuses the commands that would: `security find-generic-password` (or `add-`, `delete-`, …)
//! naming `dev.trek.Trek*` or one of the shared store's account names, `security dump-keychain
//! -d`, `security -i` (Keychain commands from its input, which Trek can't see), and
//! `secret-tool` naming Trek's service on Linux. It reads the line through the same shell parse as
//! the user's rules (quoting, flag order, wrappers, `sh -c`, code in a string), and like them
//! sees commands only: a script file the agent wrote and then runs is out of its reach.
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
/// whichever item comes first, which can be one of Trek's.
const SELECTORS: &[char] = &['s', 'a', 'l', 'c', 'C', 'D', 'G', 'j'];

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
    (line.opaque.is_some() && text_reads(raw)).then_some((
        None,
        Some("Trek can't follow all of this line, and it names Trek's Keychain items."),
    ))
}

fn part_reads(part: &Part) -> Option<Caught> {
    if !part.words.is_empty() {
        // A wrapper (`sudo`, `env`, `xargs`) may run a command from any of its later words.
        let starts = 0..part.wraps_from.map_or(1, |_| part.words.len());
        for start in starts {
            let words = &part.words[start..];
            if start > 0 && words[0].text.starts_with('-') {
                continue;
            }
            if let Some(why) = command_reads(words) {
                return Some(why);
            }
        }
    }
    part.code.as_deref().is_some_and(text_reads).then_some(None)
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
    } else {
        None
    }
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
    let command = command.text.to_lowercase();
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
    words
        .iter()
        .any(|w| w.kind != WordKind::Fixed)
        .then_some(Some("Trek can't tell which secret this names."))
}
