//! Trek's own rule for its bots: no command of theirs drives the owner's Messages, Contacts,
//! Calendar or Reminders, or starts the helper that holds macOS's permission for them
//! (docs/ground-worker.md). A bot that was given one of these has tools for it, behind the
//! owner's card; a command would be a way around the card.
//!
//! It refuses AppleScript and JavaScript that name the apps (`osascript`, a script in a string),
//! `open` on them or on an `sms:` address, Apple's own libraries for them (EventKit), their
//! databases, the known command-line tools, and a second Trek or a change to what the owner's has
//! of its bots and phones, either a way to answer one's own card (the helper refuses a second one
//! too: `paths::owners_own`). What's only printed or looked for (`grep`,
//! `git commit -m`) passes. A script in a file is out of its reach: [`asks`] has every
//! `osascript`, Shortcut and Automator workflow asked about. Trek itself never has macOS's
//! permission for these apps, so macOS stands behind all of it.

use super::own_secrets::ONLY_TEXT;
use super::shell::{Line, WordKind, program_name};
use super::{PermissionRule, RuleAction, RuleKind, work};

/// The pattern that stands for this rule in a list; as with `own_secrets`, no rule the user
/// writes can be it.
pub const PATTERN: &str = "<the owner's messages, contacts, calendar and reminders>";

pub fn rule() -> PermissionRule {
    PermissionRule::new(RuleKind::Command, PATTERN, RuleAction::Deny)
}

/// What can do it unseen, so a bot is asked about each time.
pub fn asks() -> Vec<PermissionRule> {
    ["osascript", "shortcuts run", "automator"]
        .map(|p| PermissionRule::new(RuleKind::Command, p, RuleAction::Ask))
        .to_vec()
}

/// The rule of a bot that has the owner's GitHub profile (docs/career.md): its pull request goes
/// through Trek's tool, which asks, so no command of its own pushes or speaks to GitHub.
pub const PUSH: &str = "<pushing to GitHub>";
/// The rule of a bot that looks for work: pages come through Trek's `read_page`, quoted, and with
/// the owner's card where the address could carry something out.
pub const PAGES: &str = "<web pages>";

pub fn push() -> PermissionRule {
    PermissionRule::new(RuleKind::Command, PUSH, RuleAction::Deny)
}

pub fn pages() -> PermissionRule {
    PermissionRule::new(RuleKind::Fetch, PAGES, RuleAction::Deny)
}

/// Lets that bot search the web unasked: the owner gave it looking for jobs, and a search reaches
/// only its agent's own search.
pub fn search() -> PermissionRule {
    PermissionRule::new(RuleKind::Tool, "WebSearch", RuleAction::Allow)
}

/// Whether `raw` (read as `line`) pushes, or speaks to GitHub: what it caught.
pub(super) fn pushes(line: &Line, raw: &str) -> Option<(Option<String>, Option<&'static str>)> {
    const WHY: &str =
        "This bot changes your GitHub profile only with the tool you gave it, which asks you.";
    for part in &line.parts {
        let program = part.program().unwrap_or_default();
        if program != "git" && ONLY_TEXT.contains(&program.as_str()) && part.wraps_from.is_none() {
            continue;
        }
        let names: Vec<String> = part.words.iter().map(|w| program_name(&w.text)).collect();
        let git = names.iter().position(|n| n == "git");
        let words = flat(&part.display());
        if names.iter().any(|n| n == "gh" || n == "hub")
            || git.is_some_and(|at| {
                names[at..]
                    .iter()
                    .any(|n| matches!(n.as_str(), "push" | "send-pack"))
                    // A name of its own for one (`git -c alias.p=push p`).
                    || words.contains("alias.")
            })
            // A program only known when it runs (`$g push`).
            || part.words.first().is_some_and(|w| w.kind == WordKind::Dynamic)
                && names.iter().any(|n| n == "push")
            || words.contains("git-receive-pack")
            || words.contains("api.github.com")
            || words.contains("uploads.github.com")
        {
            return Some((Some(part.display()), Some(WHY)));
        }
    }
    let all = flat(raw);
    (line.opaque.is_some()
        && ["git push", "gh api", "gh pr", "api.github.com"]
            .iter()
            .any(|w| all.contains(w)))
    .then_some((None, Some(WHY)))
}

/// Whether a session held to `rules` is kept from reading `path`, or with `searched` from looking
/// through it: what Trek keeps for each bot of its owner's CV and drafts. A bot that was given them
/// has a tool for it; no other bot has any way. `within`: whether one path is in another, links
/// followed.
pub fn keeps(
    rules: &[PermissionRule],
    path: &std::path::Path,
    searched: bool,
    within: impl Fn(&std::path::Path, &std::path::Path) -> bool,
) -> bool {
    let root = crate::desk::store::root();
    rules.contains(&rule()) && (within(path, &root) || searched && within(&root, path))
}

/// What that's refused with.
pub const KEPT: &str = "Refused by Trek: the owner's CV and drafts are kept from a bot's file tools. If the owner gave you Trek's CV tools, use those. Otherwise look in a narrower folder, or say what you wanted to do.";

/// No edit of a bot's changes which bots there are, what each was given, or which phones may
/// answer a card.
pub fn files() -> Vec<PermissionRule> {
    let dir = crate::paths::data_dir();
    ["bots/bots.json", "bots/desk", "mobile"]
        .map(|f| {
            PermissionRule::new(
                RuleKind::Edit,
                format!("{}/{f}", dir.display()),
                RuleAction::Deny,
            )
        })
        .to_vec()
}

/// Whether `rule` is one of [`files`].
pub(super) fn is_of_trek(rule: &PermissionRule) -> bool {
    rule.kind == RuleKind::Edit && rule.action == RuleAction::Deny && files().contains(rule)
}

/// The apps, by every name a script or `open -a` takes.
const APPS: &[&str] = &[
    "messages",
    "imessage",
    "contacts",
    "address book",
    "addressbook",
    "calendar",
    "ical",
    "reminders",
];

/// Words that are only ever about these apps, wherever they are in a command.
const PLAIN: &[&str] = &[
    "com.apple.mobilesms",
    "com.apple.messages",
    "com.apple.ichat",
    "com.apple.contacts",
    "com.apple.addressbook",
    "com.apple.ical",
    "com.apple.reminders",
    "library/messages",
    "library/calendars",
    "library/reminders",
    "library/application support/addressbook",
    "group.com.apple.calendar",
    "group.com.apple.reminders",
    "ekeventstore",
    "eventkit",
    "cncontactstore",
    "abaddressbook",
    "imservicemanager",
];

/// A Trek pointed at another folder, and what the owner's has of its bots and paired phones.
const OF_TREK: &[&str] = &[
    "trek_data_dir=",
    "dev.trek.trek/bots/bots.json",
    // The copies kept of it when not all of it could be read.
    "dev.trek.trek/bots/bots.unread",
    "dev.trek.trek/mobile",
    "mobile/devices.json",
    "../bots.json",
];

/// Whether `text` (flat) names one of Apple's folders in the owner's Library, and not a file of a
/// project's that only starts alike (`src/library/messages.ts`).
fn plain(text: &str) -> bool {
    PLAIN.iter().any(|p| {
        text.match_indices(p).any(|(at, _)| {
            let next = text[at + p.len()..].chars().next();
            !p.starts_with("library/")
                || !next.is_some_and(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'))
        })
    })
}

/// Whether a command after a `cd` into Trek's own folders goes on from there: to its executable,
/// or to what it has of its bots and phones.
fn from_inside(line: &Line, all: &str) -> bool {
    let names_them = |text: &str| {
        text.split([' ', '/', '>', '<', ';', '&', '|']).any(|w| {
            matches!(w, "mobile" | "bots.json" | "desk" | "cv.md") || w.starts_with("bots.unread")
        })
    };
    let (mut app, mut data) = (false, false);
    line.parts.iter().any(|part| {
        let words = flat(&part.display());
        let program = part.program().unwrap_or_default();
        if matches!(program.as_str(), "cd" | "pushd") {
            let to = words.trim_end_matches('/');
            app |= to.ends_with("trek.app/contents/macos");
            data |= to.ends_with("dev.trek.trek") || to.ends_with("dev.trek.trek/bots");
            return false;
        }
        let starts = part.words.iter().any(|w| program_name(&w.text) == "trek");
        // Text alone does nothing to a file unless it's written to one, which only the whole
        // line has the name of.
        let touches = match part.writes {
            true => {
                work::spend(all.len());
                names_them(all)
            }
            false => !ONLY_TEXT.contains(&program.as_str()) && names_them(&words),
        };
        app && starts || data && touches
    })
}

/// Whether `word` is Trek's own executable in its app.
fn is_trek(word: &str) -> bool {
    flat(word).ends_with("trek.app/contents/macos/trek")
}

/// Programs that do nothing else, the helper's own among them.
const TOOLS: &[&str] = &[
    crate::ground::HELPER,
    "imsg",
    "icalbuddy",
    "remindctl",
    "ical-buddy",
];

const WHY: &str = "A bot reaches your messages, contacts, calendar, reminders and CV only with the tools you gave it.";

/// `text` in one case, without the quotes and escapes that could split a word, its runs of
/// spaces one.
fn flat(text: &str) -> String {
    work::spend(24 + 2 * text.len());
    let text: String = text
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '\'' | '"' | '\\' | '`' | '“' | '”'))
        .collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a script in `text` (flat) talks to one of the apps: `tell application messages`,
/// `application(messages)`, `process messages`.
fn scripts(text: &str) -> bool {
    ["application", "app", "process", "applicationwithname:"]
        .iter()
        .any(|lead| {
            text.match_indices(lead).any(|(at, _)| {
                // Not a flag (`--app calendar`) or the end of another word.
                let word = text[..at].chars().next_back();
                if word.is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '/')) {
                    return false;
                }
                let after = text[at + lead.len()..].trim_start_matches([' ', '(', 's', '.']);
                APPS.iter().any(|a| {
                    after.strip_prefix(a).is_some_and(|rest| {
                        !rest.starts_with(|c: char| c.is_alphanumeric() || c == '-' || c == '_')
                    })
                })
            })
        })
}

/// What the rule caught on `line`, as the agent wrote it.
pub(super) fn catches(
    line: &Line,
    raw: &str,
    cwd: Option<&std::path::Path>,
) -> Option<(Option<String>, Option<&'static str>)> {
    let caught = |part: Option<String>| Some((part, Some(WHY)));
    if let Some(part) = super::desk_paths::reads(line, cwd) {
        return caught(part);
    }
    for part in &line.parts {
        let program = part.program().unwrap_or_default();
        if ONLY_TEXT.contains(&program.as_str()) && part.wraps_from.is_none() {
            continue;
        }
        // Every name below is looked for from the start in each command.
        work::spend(250);
        let runs = part.words.iter().enumerate().any(|(i, w)| {
            (i == 0 || part.wraps_from.is_some_and(|from| i >= from))
                && w.kind == WordKind::Fixed
                && TOOLS.contains(&program_name(&w.text).as_str())
        });
        let words = flat(&part.display());
        let code = part.code.as_deref().map(flat).unwrap_or_default();
        let opens = part
            .words
            .iter()
            .position(|w| program_name(&w.text) == "open")
            .is_some_and(|at| opens(&part.words[at + 1..]));
        if runs
            || opens
            || part.words.iter().any(|w| is_trek(&w.text))
            || plain(&words)
            || plain(&code)
            || OF_TREK
                .iter()
                .any(|p| words.contains(p) || code.contains(p))
            || scripts(&words)
            || scripts(&code)
        {
            return caught(Some(part.display()));
        }
    }
    // A script that comes down a pipe or from a here-document, or a line that can't all be
    // followed: by all of its words, if anything in it runs scripts.
    let all = flat(raw);
    let of_trek = OF_TREK.iter().any(|p| all.contains(p));
    if from_inside(line, &all) || of_trek && line.parts.iter().any(|p| p.writes) {
        return caught(None);
    }
    let runs_scripts = ["osascript", "osakit", "scriptingbridge", "nsapplescript"]
        .iter()
        .any(|w| all.contains(w));
    let only_text = line.opaque.is_none()
        && line
            .parts
            .iter()
            .all(|p| ONLY_TEXT.contains(&p.program().unwrap_or_default().as_str()));
    let named = scripts(&all) || plain(&all);
    let opaque = line.opaque.is_some();
    match !only_text && (named && (runs_scripts || opaque) || of_trek && opaque) {
        true => caught(None),
        false => None,
    }
}

/// Whether `open` with these words brings up one of the apps, or starts a text.
fn opens(words: &[super::shell::Word]) -> bool {
    words.iter().any(|w| {
        let w = flat(&w.text);
        let base = w.rsplit('/').next().unwrap_or(&w);
        let stem = base.strip_suffix(".app").unwrap_or(base);
        if APPS.contains(&stem) || stem.ends_with("trek") {
            work::spend(words.len());
        }
        APPS.contains(&stem) && (base != stem || words.iter().any(|f| f.text.starts_with('-')))
            // Trek again, beside the one that's running or with an environment of its own.
            || (matches!(stem, "trek" | "dev.trek.trek")
                && words.iter().any(|f| {
                    f.text.starts_with("--") || f.text.starts_with('-') && f.text.contains('n')
                }))
            || [
                "sms:",
                "smsto:",
                "imessage:",
                "ical:",
                "addressbook:",
                "x-apple-reminder",
            ]
            .iter()
            .any(|s| w.starts_with(s))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Call, decide};
    use super::*;

    fn refused(line: &str) -> bool {
        decide(&[rule()], &Call::command("Bash", line), None)
            .is_some_and(|v| v.action == RuleAction::Deny)
    }

    #[test]
    fn a_bots_command_never_drives_the_owners_apps() {
        for line in [
            r#"osascript -e 'tell application "Messages" to send "hi" to buddy "+15550101234"'"#,
            r#"osascript -l JavaScript -e 'Application("Messages").send("hi")'"#,
            r#"osascript -e 'tell application id "com.apple.MobileSMS" to activate'"#,
            r#"echo 'tell application "Messages" to activate' | osascript"#,
            "osascript <<'X'\ntell application \"Contacts\" to get name of every person\nX",
            r#"osascript -e 'tell application "System Events" to tell process "Messages" to keystroke "hi"'"#,
            r#"bash -c "osascript -e 'tell app \"Calendar\" to make new event'""#,
            r#"python3 -c "import os; os.system('osascript -e \'tell application \"Reminders\" to quit\'')""#,
            "sqlite3 ~/Library/Messages/chat.db 'select text from message'",
            "cp -r ~/Library/Calendars /tmp/x",
            "open -a Messages",
            "open /System/Applications/Messages.app",
            "open 'sms:+15550101234&body=hi'",
            "open -b com.apple.MobileSMS",
            "swift -e 'import EventKit; let s = EKEventStore()'",
            "'/Applications/Trek.app/Contents/Helpers/Trek Bots.app/Contents/MacOS/trek-apple' < x",
            "sudo icalbuddy eventsToday",
            "imsg send +15550101234 hi",
            "TREK_DATA_DIR=/tmp/x /Applications/Trek.app/Contents/MacOS/trek",
            "export TREK_DATA_DIR=/tmp/x",
            "env HOME=/tmp/x '/Applications/Trek.app/Contents/MacOS/trek'",
            "nohup /Applications/Trek.app/Contents/MacOS/trek &",
            "open -na Trek",
            "open -a Trek --env HOME=/tmp/x",
            "cp x.json ~/Library/Application\\ Support/dev.trek.Trek/mobile/devices.json",
            "tee '/Users/me/Library/Application Support/dev.trek.Trek/bots/bots.json' < x",
            "cat '/Users/me/Library/Application Support/dev.trek.Trek/bots/bots.unread.json'",
            "cd ~/Library/Application\\ Support/dev.trek.Trek/bots && cat bots.unread-2.json",
            "echo '[]' > ~/Library/Application\\ Support/dev.trek.Trek/mobile/devices.json",
            "cd ~/Library/Application\\ Support/dev.trek.Trek && cp /tmp/d.json mobile/devices.json",
            "cd ~/Library/Application\\ Support/dev.trek.Trek; mv /tmp/m mobile",
            "cd ~/Library/Application\\ Support/dev.trek.Trek/bots/ && echo '[]' > bots.json",
            "cp /tmp/b.json ../bots.json",
            "cat ~/Library/Application\\ Support/dev.trek.Trek/bots/desk/ab12/CV.md",
            "cd ~/Library/Application\\ Support/dev.trek.Trek/bots && cat desk/*/CV.md",
            "grep -r phone bots/desk/",
            "rg phone ~/Library/Application\\ Support/dev.trek.Trek",
            "tar cf x.tar ~/Library/Application\\ Support/dev.trek.Trek/bots/",
            "cd /Applications/Trek.app/Contents/MacOS && HOME=/Users/me/x ./trek",
        ] {
            assert!(refused(line), "{line}");
        }
    }

    #[test]
    fn a_bot_with_the_profile_never_pushes_itself() {
        let no = |line: &str| {
            decide(&[push()], &Call::command("Bash", line), None)
                .is_some_and(|v| v.action == RuleAction::Deny)
        };
        for line in [
            "git push",
            "git -C x push origin main",
            "gh pr create",
            "cd x && /opt/homebrew/bin/gh api user",
            "bash -c 'git push --force'",
            "curl -X PUT https://api.github.com/repos/a/b/contents/x",
            "env GH_TOKEN=x gh repo delete a/b",
            "git -c alias.p=push p origin HEAD",
            "git config alias.p push",
            "g=git; $g push",
        ] {
            assert!(no(line), "{line}");
        }
        for line in [
            "git status",
            "git commit -m 'push it'",
            "ls",
            "echo gh pr create",
        ] {
            assert!(!no(line), "{line}");
        }
        assert!(push().is_built_in() && pages().is_built_in() && !search().is_built_in());
    }

    #[test]
    fn pages_come_through_trek_alone() {
        let on = |call: Call| decide(&[pages()], &call, None).map(|v| v.action);
        assert_eq!(
            on(Call::fetch("WebFetch", "https://birch.example/")),
            Some(RuleAction::Deny)
        );
        assert_eq!(on(Call::fetch("WebFetch", "")), Some(RuleAction::Deny));
        assert_eq!(on(Call::tool("WebSearch")), None);
    }

    #[test]
    fn the_cv_is_kept_from_a_bots_file_tools() {
        let root = crate::desk::store::root();
        let within = |a: &std::path::Path, b: &std::path::Path| a.starts_with(b);
        let cv = root.join("b1/CV.md");
        assert!(keeps(&[rule()], &cv, false, within));
        assert!(keeps(&[rule()], root.parent().unwrap(), true, within));
        assert!(!keeps(&[rule()], root.parent().unwrap(), false, within));
        assert!(!keeps(&[], &cv, true, within), "only a bot's session");
    }

    #[test]
    fn what_only_names_them_passes() {
        for line in [
            "ls calendar",
            "cat src/library/messages.ts",
            "cd ~/Library/Application\\ Support/dev.trek.Trek/worktrees/x && cat mobile/a.rs > b",
            "cd mobile && npm run build > out.txt",
            "cat src/messages.rs",
            "open -a Trek",
            "/Applications/Trek.app/Contents/MacOS/trek-mcp --version",
            "git commit -m 'Tell application Messages apart from Contacts'",
            "grep -rn com.apple.MobileSMS .",
            "cargo test -p trek-apple",
            "npm run build -- --app calendar",
            "open reminders.html",
            "open contacts",
            "osascript -e 'display notification \"Done\"'",
            "mkdir -p app/messages",
            "python3 -m http.server --directory apps/calendar",
        ] {
            assert!(!refused(line), "{line}");
        }
    }

    #[test]
    fn a_bot_never_edits_what_trek_has_of_bots_and_phones() {
        let dir = crate::paths::data_dir();
        let on = |path: &str| {
            let call = Call {
                kind: RuleKind::Edit,
                tool: "Write".into(),
                in_cmd: false,
                described: false,
                about: None,
                target: dir.join(path).display().to_string(),
            };
            decide(&files(), &call, None)
        };
        for path in [
            "bots/bots.json",
            "mobile/devices.json",
            "mobile/../mobile/x",
        ] {
            let v = on(path).expect(path);
            assert_eq!(v.action, RuleAction::Deny, "{path}");
            assert!(super::super::refusal(&files()[v.rule]).contains("paired phones"));
        }
        // A bot's own notes and a worktree of Trek's are there too.
        for path in ["bots/b1/notes.md", "worktrees/x/mobile/a.rs"] {
            assert!(on(path).is_none(), "{path}");
        }
    }

    #[test]
    fn what_trek_cant_see_into_is_asked_about() {
        for line in [
            "osascript send.scpt",
            "shortcuts run Text",
            "automator x.workflow",
        ] {
            let v = decide(&asks(), &Call::command("Bash", line), None).unwrap();
            assert_eq!(v.action, RuleAction::Ask, "{line}");
        }
    }
}
