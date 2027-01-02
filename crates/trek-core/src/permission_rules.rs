//! Permission rules: a short list the user writes in Settings › Permissions, each a pattern plus
//! allow, ask or deny, on top of the thread's hand-holding level. A deny holds at every level.
//!
//! Everything here fails closed. A rule that says no matches widely: anywhere on a command line,
//! whatever the quoting, in any flag order, and on anything that can't be read. A rule that says
//! yes matches narrowly: every command on the line, as literally written, with nothing it can't
//! read. A wrong answer then costs a question or a refusal the user can see in the tester, never
//! a command that got past them.
//!
//! The rules are read where Trek answers a permission (`trek_agents`, one place per agent). They
//! see what an agent is about to do, never what a program does once it runs.
//!
//! Trek adds rules of its own under the user's ([`built_in`]), which no one removes: an agent's
//! command never reads Trek's Keychain items ([`own_secrets`]). A bot's threads have one more
//! ([`own_apps`]): no command drives the owner's messages, contacts, calendar or reminders.

mod desk_paths;
mod opaque;
pub mod own_apps;
mod own_secrets;
pub mod shell;
mod work;
mod written_in;

pub use opaque::Opaque;
pub use shell::{Line, Part, Word, WordKind, parse as parse_line, program_name};

use crate::HandHolding;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock, RwLock};
use trek_i18n::{Said, said};

/// What a rule looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleKind {
    /// A command line, by its words.
    Command,
    /// A file an agent's edit tool would change, by its path.
    Edit,
    /// An address an agent would fetch or reach.
    Fetch,
    /// A tool, by the name its agent gives it (`WebSearch`, `mcp__github__*`).
    Tool,
}

impl RuleKind {
    pub const ALL: [RuleKind; 4] = [
        RuleKind::Command,
        RuleKind::Edit,
        RuleKind::Fetch,
        RuleKind::Tool,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RuleKind::Command => "Command",
            RuleKind::Edit => "File edit",
            RuleKind::Fetch => "Web fetch",
            RuleKind::Tool => "Tool",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RuleAction {
    Allow,
    Ask,
    Deny,
}

impl RuleAction {
    /// In the order they're tried.
    pub const ALL: [RuleAction; 3] = [RuleAction::Deny, RuleAction::Ask, RuleAction::Allow];

    pub fn label(self) -> &'static str {
        match self {
            RuleAction::Allow => "Allow",
            RuleAction::Ask => "Ask",
            RuleAction::Deny => "Deny",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionRule {
    pub kind: RuleKind,
    pub pattern: String,
    pub action: RuleAction,
}

impl PermissionRule {
    /// "Deny command “rm”", for where a backtick would show as one.
    pub fn named(&self) -> Said {
        if let Some(own) = self.built_in_said() {
            return own;
        }
        said!(
            "rules-named",
            action = self.action.label(),
            kind = match self.kind {
                RuleKind::Command => "command",
                RuleKind::Edit => "edit",
                RuleKind::Fetch => "fetch",
                RuleKind::Tool => "tool",
            },
            pattern = &self.pattern
        )
    }

    pub fn new(kind: RuleKind, pattern: impl Into<String>, action: RuleAction) -> Self {
        PermissionRule {
            kind,
            pattern: pattern.into(),
            action,
        }
    }

    /// Whether this is one of Trek's own rules ([`built_in`]) rather than one the user wrote.
    pub fn is_built_in(&self) -> bool {
        self.built_in_said().is_some()
    }

    /// What one of Trek's own rules is called wherever a rule is named.
    fn built_in_said(&self) -> Option<Said> {
        if own_apps::is_of_trek(self) {
            return Some(said!("notice-rule-own-files"));
        }
        if *self == own_apps::pages() {
            return Some(said!("notice-rule-own-pages"));
        }
        if self.kind != RuleKind::Command || self.action != RuleAction::Deny {
            return None;
        }
        match self.pattern.as_str() {
            own_apps::PUSH => Some(said!("notice-rule-own-push")),
            own_secrets::PATTERN => Some(said!("notice-rule-own-keychain")),
            own_apps::PATTERN => Some(said!("notice-rule-own-apps")),
            _ => None,
        }
    }

    /// "Deny command `rm`".
    pub fn describe(&self) -> String {
        self.said().into()
    }

    /// `describe`, in a notice.
    pub fn said(&self) -> Said {
        if let Some(own) = self.built_in_said() {
            return own;
        }
        let pattern = &self.pattern;
        let action = self.action.label();
        match self.kind {
            RuleKind::Command => said!("notice-rule-command", action = action, pattern = pattern),
            RuleKind::Edit => said!("notice-rule-edit", action = action, pattern = pattern),
            RuleKind::Fetch => said!("notice-rule-fetch", action = action, pattern = pattern),
            RuleKind::Tool => said!("notice-rule-tool", action = action, pattern = pattern),
        }
    }
}

/// Trek's own rules, in force under the user's at every level and never removed: an agent's
/// command can't read or change the secrets Trek keeps in the Keychain (`own_secrets`).
pub fn built_in() -> Vec<PermissionRule> {
    vec![own_secrets::rule()]
}

/// `rules` with Trek's own after them: the list agents are held to.
pub fn with_built_in(rules: &[PermissionRule]) -> Vec<PermissionRule> {
    let mut all = rules.to_vec();
    for rule in built_in() {
        if !all.contains(&rule) {
            all.push(rule);
        }
    }
    all
}

/// What's wrong with `pattern` as a rule, in words for the page. `None`: it's fine.
pub fn problem(kind: RuleKind, pattern: &str) -> Option<Said> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Some(said!("rules-problem-empty"));
    }
    match kind {
        RuleKind::Command => {
            if pattern.starts_with('-') {
                return Some(said!("rules-problem-option"));
            }
            // A rule names one command; a line is several.
            if pattern.contains([';', '|', '&', '<', '>', '`', '\n']) || pattern.contains("$(") {
                return Some(said!("rules-problem-several"));
            }
            None
        }
        RuleKind::Edit | RuleKind::Fetch | RuleKind::Tool => None,
    }
}

/// What an agent is about to do, as a rule reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub kind: RuleKind,
    /// The command line, the path or the address. Empty: the agent didn't say (a deny matches,
    /// an allow doesn't).
    pub target: String,
    /// The agent's name for the tool (`Bash`, `Write`, `mcp__github__create_issue`).
    pub tool: String,
    /// cmd.exe runs the command line (Trek's own agent on a PC without Git Bash), so it's read as
    /// cmd.exe reads it: `d^el x` runs `del` there.
    pub in_cmd: bool,
    /// A command the agent didn't send: `target` is only what it said about it (a description, a
    /// path). No allow covers it, a deny or an ask may be about it, and nobody is told it's the
    /// command.
    pub described: bool,
    /// What the agent says a command it did send is for. The card shows it beside the command; no
    /// rule reads it.
    pub about: Option<String>,
}

impl Call {
    pub fn command(tool: &str, line: impl Into<String>) -> Call {
        Call {
            kind: RuleKind::Command,
            target: line.into(),
            tool: tool.to_string(),
            in_cmd: false,
            described: false,
            about: None,
        }
    }

    /// A command line cmd.exe runs.
    pub fn command_in_cmd(tool: &str, line: impl Into<String>) -> Call {
        Call {
            in_cmd: true,
            ..Call::command(tool, line)
        }
    }

    pub fn edit(tool: &str, path: impl Into<String>) -> Call {
        Call {
            kind: RuleKind::Edit,
            target: path.into(),
            tool: tool.to_string(),
            in_cmd: false,
            described: false,
            about: None,
        }
    }

    pub fn fetch(tool: &str, address: impl Into<String>) -> Call {
        Call {
            kind: RuleKind::Fetch,
            target: address.into(),
            tool: tool.to_string(),
            in_cmd: false,
            described: false,
            about: None,
        }
    }

    pub fn tool(name: &str) -> Call {
        Call {
            kind: RuleKind::Tool,
            target: String::new(),
            tool: name.to_string(),
            in_cmd: false,
            described: false,
            about: None,
        }
    }
}

/// Which rule decided a call, and how.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub action: RuleAction,
    /// Its place in the list.
    pub rule: usize,
    /// The part of the call it caught (`rm -rf x` of `rm -rf x; echo y`). `None`: all of it.
    pub part: Option<String>,
    /// It counted because this can't be read, not because it's known to match.
    pub unreadable: Option<Said>,
    /// What can't be read is so because Trek stopped at a limit of its own, not for how the line
    /// is written.
    pub too_long: bool,
}

/// The rule that decides `call`: deny first, then ask, then allow, whatever their places in the
/// list (among rules of one action, the first named takes the credit, except that a deny that
/// surely applies goes before one that only might). `None`: the thread's level decides.
///
/// All of it is within one budget of counted work ([`work`]). A rule that couldn't read the whole
/// line within it might apply, for all Trek knows.
pub fn decide(rules: &[PermissionRule], call: &Call, cwd: Option<&Path>) -> Option<Verdict> {
    work::decision(|| decide_within(rules, call, cwd))
}

fn decide_within(rules: &[PermissionRule], call: &Call, cwd: Option<&Path>) -> Option<Verdict> {
    if rules.is_empty() {
        return None;
    }
    let line = (call.kind == RuleKind::Command).then(|| {
        if call.in_cmd {
            shell::parse_cmd(&call.target)
        } else {
            shell::parse(&call.target)
        }
    });
    let line = line.as_ref();
    let caught = |action: RuleAction| {
        rules
            .iter()
            .enumerate()
            .filter(move |(_, r)| r.action == action)
            .filter_map(move |(i, rule)| {
                let limit = |why: Opaque| Verdict {
                    action,
                    rule: i,
                    part: None,
                    unreadable: Some(why.said()),
                    too_long: true,
                };
                let Some(found) = work::whole(|| catches(rule, call, line, cwd)) else {
                    return Some(limit(Opaque::TooLong));
                };
                let Some((part, unreadable)) = found else {
                    // Trek's own rules look for what they know: past a limit it may be there.
                    let own = rule.is_built_in() && rule.kind == RuleKind::Command;
                    return line.filter(|_| own)?.limit().map(limit);
                };
                Some(Verdict {
                    action,
                    rule: i,
                    part,
                    too_long: unreadable == Some(Opaque::TooLong.said()),
                    unreadable,
                })
            })
    };
    // A deny that surely applies takes the credit over one listed before it that only might, so
    // the agent hears what its line does: `$G pr merge 1; rm x` is refused for `rm`.
    let mut first_unsure = None;
    for verdict in caught(RuleAction::Deny) {
        if verdict.unreadable.is_none() {
            return Some(verdict);
        }
        first_unsure.get_or_insert(verdict);
    }
    if first_unsure.is_some() {
        return first_unsure;
    }
    if let Some(verdict) = caught(RuleAction::Ask).next() {
        return Some(verdict);
    }
    // The command itself isn't known, so a deny or an ask may be about it: a person looks.
    if call.described && call.kind == RuleKind::Command {
        let may_be_about = |r: &PermissionRule| {
            r.kind == RuleKind::Command
                && r.action != RuleAction::Allow
                && *r != own_secrets::rule()
        };
        return rules.iter().position(may_be_about).map(|rule| Verdict {
            action: RuleAction::Ask,
            rule,
            part: None,
            unreadable: Some(ONLY_DESCRIBED.into()),
            too_long: false,
        });
    }
    let covered = work::whole(|| covered_by_allow(rules, call, line, cwd)).flatten();
    covered.map(|rule| Verdict {
        action: RuleAction::Allow,
        rule,
        part: None,
        unreadable: None,
        too_long: false,
    })
}

/// Whether a deny or ask `rule` could apply to `call`: what it caught, and if it only counts
/// because something can't be read, why.
fn catches(
    rule: &PermissionRule,
    call: &Call,
    line: Option<&Line>,
    cwd: Option<&Path>,
) -> Option<(Option<String>, Option<Said>)> {
    match rule.kind {
        RuleKind::Tool => (call.tool.is_empty()
            || glob(&rule.pattern.to_lowercase(), &call.tool.to_lowercase()))
        .then_some((None, None)),
        RuleKind::Command if rule.is_built_in() => {
            let (part, why) = match rule.pattern.as_str() {
                own_apps::PATTERN => own_apps::catches(line?, &call.target, cwd),
                own_apps::PUSH => own_apps::pushes(line?, &call.target),
                _ => own_secrets::catches(line?, &call.target),
            }?;
            Some((part, why.map(Into::into)))
        }
        RuleKind::Fetch if rule.is_built_in() => {
            (call.kind == RuleKind::Fetch).then_some((None, None))
        }
        RuleKind::Command => {
            let line = line?;
            let pattern = command_pattern(&rule.pattern);
            let fits: Vec<Fit> = line
                .parts
                .iter()
                .map(|p| counted(p, part_fit(&pattern, p)))
                .collect();
            // A part known to fit names what was caught; one that only might says why.
            for want in [Fit::Yes, Fit::Maybe] {
                if let Some(at) = fits.iter().position(|f| *f == want) {
                    let why = (want == Fit::Maybe).then(|| said!("rules-unread-words"));
                    return Some((Some(line.parts[at].display()), why));
                }
            }
            // What can't be read only in a string that may not run doesn't count.
            if let Some(why) = line.opaque.filter(|_| !line.opaque_guessed) {
                return Some((None, Some(why.said())));
            }
            call.target
                .trim()
                .is_empty()
                .then(|| (None, Some("The agent didn't say what it would run.".into())))
        }
        RuleKind::Edit => {
            if call.kind != RuleKind::Edit {
                return None;
            }
            if call.target.trim().is_empty() {
                return Some((None, Some("The agent didn't say which file.".into())));
            }
            path_matches(&rule.pattern, &call.target, cwd, true).then_some((None, None))
        }
        RuleKind::Fetch => {
            if call.kind != RuleKind::Fetch {
                return None;
            }
            match address(&call.target) {
                Some(address) => {
                    address_matches(&rule.pattern, &address, true).then_some((None, None))
                }
                None => Some((None, Some(said!("rules-unread-address")))),
            }
        }
    }
}

/// The allow rule that covers all of `call`, if one does (for a command: an allow for each of its
/// commands, and nothing on the line that can't be read).
fn covered_by_allow(
    rules: &[PermissionRule],
    call: &Call,
    line: Option<&Line>,
    cwd: Option<&Path>,
) -> Option<usize> {
    let allows = || {
        rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.action == RuleAction::Allow)
    };
    match call.kind {
        RuleKind::Command => {
            let line = line?;
            if line.opaque.is_some() || call.target.trim().is_empty() {
                return None;
            }
            allows().next()?;
            // An allow on the shell tool itself: every command, as the user asked.
            let by_tool = allows().find(|(_, r)| {
                r.kind == RuleKind::Tool
                    && !call.tool.is_empty()
                    && glob(&r.pattern.to_lowercase(), &call.tool.to_lowercase())
            });
            if let Some((i, _)) = by_tool {
                return Some(i);
            }
            let mut first = None;
            for part in line.parts.iter().filter(|p| !p.transparent) {
                work::spend(16 * rules.len());
                let by = allows()
                    .filter(|(_, r)| r.kind == RuleKind::Command)
                    .find(|(_, r)| part_is_literally(&command_pattern(&r.pattern), part))?;
                first.get_or_insert(by.0);
            }
            first
        }
        RuleKind::Edit | RuleKind::Fetch | RuleKind::Tool => {
            let by_tool = allows()
                .find(|(_, r)| {
                    r.kind == RuleKind::Tool
                        && !call.tool.is_empty()
                        && glob(&r.pattern.to_lowercase(), &call.tool.to_lowercase())
                })
                .map(|(i, _)| i);
            let own = allows().find(|(_, r)| {
                r.kind == call.kind
                    && match call.kind {
                        RuleKind::Edit => {
                            !call.target.trim().is_empty()
                                && path_matches(&r.pattern, &call.target, cwd, false)
                        }
                        RuleKind::Fetch => address(&call.target)
                            .is_some_and(|a| address_matches(&r.pattern, &a, false)),
                        _ => false,
                    }
            });
            own.map(|(i, _)| i).or(by_tool)
        }
    }
}

fn command_pattern(pattern: &str) -> Vec<String> {
    pattern.split_whitespace().map(str::to_string).collect()
}

/// Why a person is asked about a command the agent didn't send.
const ONLY_DESCRIBED: &str = "The agent only described what it would run.";

/// How a command fits a deny's or ask's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    No,
    /// Only because a word isn't known until it runs (`$X`, `g[h]`): it could be anything.
    Maybe,
    /// Its words, as written, are the pattern's.
    Yes,
}

/// Whether a deny or ask for `pattern` catches this command: it's that program whatever its path
/// or case, and it has the pattern's other words where the program reads them, with room for
/// what can't be known. `rm -rf` catches `/bin/RM -f -r x`; `git push` catches `git -C y push`
/// but not `git log --grep push`.
fn part_fit(pattern: &[String], part: &Part) -> Fit {
    let mut budget = MAX_JOINED;
    part_fit_within(pattern, part, &mut budget)
}

/// How many lines [`joined_fit`] reads for one command, lines inside lines included (`ssh a ssh
/// b …`), before it calls the rest unsure: a line can't be built to make a decision slow.
const MAX_JOINED: usize = 16;

fn part_fit_within(pattern: &[String], part: &Part, budget: &mut usize) -> Fit {
    let Some(program) = pattern.first() else {
        return Fit::No;
    };
    if part.words.is_empty() {
        return Fit::No;
    }
    work::words(&part.words);
    let mut best = Fit::No;
    for start in program_starts(&part.words, part.wraps_from.is_some(), true) {
        work::spend(16);
        let words = &part.words[start..];
        let mut fit = command_fit(pattern, words, part.more_from_input);
        // A wrapper that hands a shell one line of its words (`ssh host gh "pr merge"`).
        if is_joiner(&words[0]) {
            fit = fit.max(joined_fit(pattern, words, budget));
        }
        best = best.max(fit);
        if best == Fit::Yes {
            return best;
        }
    }
    if let Some(code) = &part.code {
        // Code in a string: a name that's in it counts, however it would run.
        work::spend(code.len() * 4);
        let words: Vec<Word> = code
            .split(|c: char| !(c.is_alphanumeric() || "_-./+".contains(c)))
            .filter(|t| !t.is_empty())
            .map(Word::fixed)
            .collect();
        for start in 0..words.len() {
            // Code isn't a command line: its words count in any order, as before subcommands.
            if program_could_be(program, &words[start])
                && rest_fit(None, &pattern[1..], &words[start + 1..]) == Fit::Yes
            {
                return Fit::Yes;
            }
        }
    }
    best
}

/// How a deny's words fit the command that starts at `words[0]`.
fn command_fit(pattern: &[String], words: &[Word], more_from_input: bool) -> Fit {
    let program = &pattern[0];
    let first = &words[0];
    // Not known yet, it could be the whole command at once: `$X` may hold `gh pr merge`, and
    // `"$X"` may name a wrapper or a shell that runs it from the words after.
    if !first.names_program() {
        return Fit::Maybe;
    }
    if !program_could_be(program, first) {
        return Fit::No;
    }
    if more_from_input {
        // `xargs gh pr` runs `gh pr` with the words it reads after them.
        let mut args = words[1..].to_vec();
        args.push(Word::dynamic("…"));
        return rest_fit(Some(program), &pattern[1..], &args);
    }
    rest_fit(Some(program), &pattern[1..], &words[1..])
}

fn is_joiner(word: &Word) -> bool {
    word.names_program() && shell::JOINERS.contains(&program_name(&word.text).as_str())
}

/// A joiner's command as the shell it hands it to reads it: its words from where the command
/// starts, joined into one line. A word only known when it runs makes that line unknown.
fn joined_fit(pattern: &[String], words: &[Word], budget: &mut usize) -> Fit {
    work::words(words);
    if *budget == 0 || words[1..].iter().any(|w| w.kind != WordKind::Fixed) {
        return Fit::Maybe;
    }
    let mut best = Fit::No;
    for start in program_starts(words, true, false)
        .into_iter()
        .filter(|&s| s > 0)
    {
        if *budget == 0 {
            return Fit::Maybe;
        }
        *budget -= 1;
        // A word it fills in from its input (`parallel gh pr ::: merge`) could be any words.
        let text = words[start..]
            .iter()
            .map(|w| {
                if w.filled_in {
                    "$__FILLED_IN"
                } else {
                    w.text.as_str()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        let line = shell::parse(&text);
        for part in &line.parts {
            best = best.max(counted(part, part_fit_within(pattern, part, budget)));
        }
        if line.opaque.is_some() && !line.opaque_guessed {
            best = best.max(Fit::Maybe);
        }
        if best == Fit::Yes {
            break;
        }
    }
    best
}

/// A part read from a string that may not run at all counts only where it surely fits.
fn counted(part: &Part, fit: Fit) -> Fit {
    if part.guessed && fit != Fit::Yes {
        Fit::No
    } else {
        fit
    }
}

/// Where the command in `words` may start: at its first word, and, if it's a wrapper (`sudo`,
/// `timeout 5`, `nice -n 10`), wherever its command could start after its own flags, their
/// values and its operands, and so on through wrappers it wraps (`nice timeout 5 gh`). Which of
/// a wrapper's flags take a value isn't known, so each could; a word that may be anything makes
/// every word after it a place the command could start. `any_named`: and at any later word that
/// names a program.
fn program_starts(words: &[Word], wraps: bool, any_named: bool) -> Vec<usize> {
    if !wraps || words.is_empty() {
        return vec![0];
    }
    if !is_wrapper(&words[0]) {
        // cmd.exe's `if`, `for`, `call` and `start`: any later word may begin it.
        return std::iter::once(0)
            .chain((1..words.len()).filter(|&i| !words[i].text.starts_with('-')))
            .collect();
    }
    let (mut starts, _) = wrapped(words, &[0]);
    // What it runs may hand on to a program Trek doesn't know runs others (`nice lockf -k f git
    // push`), so any later word that names a program may begin a command too, and a wrapper's
    // command may begin after it (`op run -- env -S '${X}' pr merge 1`), unless it's only the
    // data of a program that runs nothing (`printf %s env …`). Only words that may be anything
    // are held to the places above.
    if any_named {
        let seeds: Vec<usize> = std::iter::once(0)
            .chain((1..words.len()).filter(|&i| {
                is_wrapper(&words[i])
                    && !words[i].text.starts_with('-')
                    && !shell::is_data(words, &starts, i)
            }))
            .collect();
        let (more, _) = wrapped(words, &seeds);
        starts.extend(more);
        starts.extend(
            (1..words.len())
                .filter(|&i| words[i].names_program() && !words[i].text.starts_with('-')),
        );
    }
    starts.into_iter().collect()
}

/// The last of a wrapper's `words` where a string may be a command line it runs: among the own
/// words (flags, their values, operands, the command's place) of a wrapper that runs strings
/// (`sudo -s '…'`, `env -S '…'`, `su -c '…'`, `ssh h '…'`), or of one it wraps. Past that, a
/// string is an argument of the program it runs: under `sudo gh run list --jq '.[] | .id'`
/// it's gh's. `None`: no wrapper among them runs strings.
fn string_reach(words: &[Word]) -> Option<usize> {
    // Every word that names one may be one, for a wrapper Trek doesn't know may run it
    // (`timeout 5 op run -- env -S '…'`).
    let seeds: Vec<usize> = (0..words.len())
        .filter(|&i| {
            is_wrapper(&words[i]) && (i == 0 || shell::runs_strings(&program_name(&words[i].text)))
        })
        .collect();
    wrapped(words, &seeds).1
}

/// Wrappers' words, read from each of `seeds` as [`program_starts`] says: where their commands
/// may start, and [`string_reach`]. A word that may be anything takes both to the end.
fn wrapped(words: &[Word], seeds: &[usize]) -> (std::collections::BTreeSet<usize>, Option<usize>) {
    let mut starts = std::collections::BTreeSet::from([0]);
    let mut reach = None;
    // Wrappers read alike from the same word on find the same starts, so each is read once.
    let mut seen = std::collections::HashSet::new();
    // (a wrapper's place, whether a string among its own words may be a command line)
    let mut wrappers: Vec<(usize, bool)> = seeds.iter().map(|&at| (at, false)).collect();
    let mut queued: std::collections::HashSet<(usize, bool)> = wrappers.iter().copied().collect();
    // From here on, every word may begin it.
    let mut all_from = words.len();
    while let Some((at, inherited)) = wrappers.pop() {
        let name = program_name(&words[at].text);
        let runs = inherited || shell::runs_strings(&name);
        let operands = shell::wrapper_operands(&name);
        let flags = !shell::NO_FLAGS.contains(&name.as_str());
        let mut stack = vec![(at + 1, 0, After::Word)];
        while let Some((i, passed, after)) = stack.pop() {
            let Some(word) = words.get(i).filter(|_| i < all_from) else {
                continue;
            };
            work::spend(40);
            if !seen.insert((i, passed, after, operands, flags, runs, name.clone())) {
                continue;
            }
            if runs {
                reach = reach.max(Some(i));
            }
            if after == After::Value {
                match shape(word) {
                    Shape::Many => all_from = i,
                    _ => stack.push((i + 1, passed, After::Word)),
                }
                continue;
            }
            let mut start = |i: usize| {
                starts.insert(i);
                if is_wrapper(&words[i]) && queued.insert((i, runs)) {
                    wrappers.push((i, runs));
                }
            };
            match shape(word) {
                Shape::Many => all_from = i,
                Shape::One(around) => {
                    let could_flag = if flags {
                        around.before.is_empty() || around.before.starts_with('-')
                    } else {
                        one_could_be("--", around)
                    };
                    if could_flag {
                        stack.push((i + 1, passed, After::Flag));
                    }
                    if after == After::Flag {
                        stack.push((i + 1, passed, After::Word));
                    }
                    if passed < operands {
                        stack.push((i + 1, passed + 1, After::Word));
                    } else {
                        start(i);
                    }
                }
                Shape::Known(text) => {
                    if text.starts_with('-') || (text.starts_with('+') && text.len() > 1) {
                        // A flag Trek knows takes a value or doesn't; any other may.
                        let next = match shell::flag_takes_value(&name, text) {
                            Some(true) => After::Value,
                            Some(false) => After::Word,
                            None => After::Flag,
                        };
                        stack.push((i + 1, passed, next));
                        continue;
                    }
                    let assignment = shell::is_assignment(text);
                    if after == After::Flag || assignment {
                        stack.push((i + 1, passed, After::Word));
                    }
                    // `env A=1 gh`: env and sudo read it as a variable, never as the command.
                    if assignment && shell::assigns(&name) {
                        continue;
                    }
                    if passed < operands {
                        stack.push((i + 1, passed + 1, After::Word));
                    } else {
                        start(i);
                    }
                }
            }
        }
    }
    if all_from < words.len() {
        starts.extend(all_from..words.len());
        reach = Some(words.len() - 1);
    }
    (starts, reach)
}

/// What a wrapper's word follows, as [`wrapped`] reads them.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum After {
    /// A word that's no flag, or a flag that takes no value: it may be anything.
    Word,
    /// A flag that may take a value: it may be that value.
    Flag,
    /// A flag that takes a value: it's that value.
    Value,
}

fn is_wrapper(word: &Word) -> bool {
    word.names_program() && shell::WRAPPERS.contains(&program_name(&word.text).as_str())
}

/// What a word can be when it runs.
enum Shape<'a> {
    /// Exactly this.
    Known(&'a str),
    /// One word, starting and ending with these.
    One(&'a shell::Around),
    /// Any number of words, any text.
    Many,
}

fn shape(word: &Word) -> Shape<'_> {
    if word.filled_in {
        return Shape::Many;
    }
    match (word.kind, &word.one_word) {
        (WordKind::Fixed, _) => Shape::Known(&word.text),
        (WordKind::Dynamic, Some(around)) => Shape::One(around),
        _ => Shape::Many,
    }
}

/// Whether a one-word expansion could be `want` (a deny's word, maybe with `*` or `?`).
fn one_could_be(want: &str, around: &shell::Around) -> bool {
    let (want, before, after) = (
        want.to_lowercase(),
        around.before.to_lowercase(),
        around.after.to_lowercase(),
    );
    if want.contains(['*', '?']) {
        // A word both starts with the pattern's text before its first wildcard and with
        // `before`, so one of them starts the other; and the same at the end.
        let head = &want[..want.find(['*', '?']).unwrap_or(want.len())];
        let tail = &want[want.rfind(['*', '?']).map_or(0, |at| at + 1)..];
        return (head.starts_with(&before) || before.starts_with(head))
            && (tail.ends_with(&after) || after.ends_with(tail));
    }
    want.len() >= before.len() + after.len() && want.starts_with(&before) && want.ends_with(&after)
}

fn program_could_be(pattern: &str, word: &Word) -> bool {
    if !word.names_program() {
        return true;
    }
    let wanted = program_name(pattern);
    glob(&wanted, &program_name(&word.text))
        || word
            .raw
            .as_deref()
            .is_some_and(|raw| glob(&wanted, &program_name(raw)))
}

/// Programs whose first words pick what they do, and how many of a deny's words name those. A
/// deny on `gh pr merge` needs `pr`, then `merge`, as gh's first words that aren't flags or a
/// flag's value: `gh pr view 1 --json merge` isn't it. After the words listed, the program runs
/// commands of its own (`git submodule foreach git push`), so a deny's words count anywhere
/// again. Any other program's words count anywhere after it, in order: `rm /etc` catches
/// `rm -rf /tmp/x /etc`, and `docker rm` catches `docker container rm`.
const SUBCOMMANDS: &[(&str, usize, &[&str])] = &[
    ("gh", 2, &[]),
    (
        "git",
        1,
        &[
            "submodule",
            "bisect",
            "rebase",
            "filter-branch",
            "difftool",
            "mergetool",
        ],
    ),
];

/// The rest of a deny's words against the rest of a command's, for `program`'s subcommands
/// (`None`: in any order). A word that isn't known yet could be any it might hold: then it's
/// `Maybe`, unless the known words fit by themselves, or `No` if nothing it could hold fits.
fn rest_fit(program: Option<&str>, pattern: &[String], words: &[Word]) -> Fit {
    work::copied(words);
    let known: Vec<Word> = words
        .iter()
        .filter(|w| matches!(shape(w), Shape::Known(_)))
        .cloned()
        .collect();
    // Unknown words where they stand can still rule it out: `gh "topic-$id" pr view` isn't `gh
    // pr view`, though `pr view` is among its words.
    if known.len() < words.len() && !words_fit(program, pattern, words) {
        Fit::No
    } else if words_fit(program, pattern, &known) {
        Fit::Yes
    } else if known.len() < words.len() {
        Fit::Maybe
    } else {
        Fit::No
    }
}

/// Whether `words`, after the program, can hold a deny's other words: its subcommands first, as
/// [`SUBCOMMANDS`] says, then the rest in order anywhere after, and its flags anywhere.
fn words_fit(program: Option<&str>, pattern: &[String], words: &[Word]) -> bool {
    let (depth, runners) = program
        .filter(|p| !p.contains(['*', '?']))
        .and_then(|p| {
            let name = program_name(p);
            SUBCOMMANDS.iter().find(|(known, ..)| *known == name)
        })
        .map_or((0, &[][..]), |(_, depth, runners)| (*depth, *runners));
    let named = pattern
        .iter()
        .take(depth)
        .take_while(|p| !p.starts_with('-'))
        .count();
    let (named, rest) = pattern.split_at(named);
    // (word, subcommands found, the word before was a flag)
    let mut stack = vec![(0, 0, false)];
    let mut seen = std::collections::HashSet::new();
    while let Some((i, found, after_flag)) = stack.pop() {
        if !seen.insert((i, found, after_flag)) {
            continue;
        }
        if found == named.len() {
            if loose_fit(rest, &words[i..], words) {
                return true;
            }
            continue;
        }
        let Some(word) = words.get(i) else {
            continue;
        };
        let want = named[found].to_lowercase();
        // One of the program's own runners (`git submodule …`): its words count anywhere after.
        let runs = |could_be: &dyn Fn(&str) -> bool| {
            found == 0
                && runners.iter().any(|r| could_be(r))
                && loose_fit(pattern, &words[i + 1..], words)
        };
        match shape(word) {
            // It could be the rest of the deny's words and anything else.
            Shape::Many => return true,
            Shape::One(around) => {
                if around.before.is_empty() || around.before.starts_with(['-', '+']) {
                    stack.push((i + 1, found, true));
                }
                if after_flag {
                    stack.push((i + 1, found, false));
                }
                if one_could_be(&want, around) {
                    stack.push((i + 1, found + 1, false));
                }
                if runs(&|r| one_could_be(r, around)) {
                    return true;
                }
            }
            Shape::Known(text) => {
                let text = text.to_lowercase();
                if glob(&want, &text) {
                    stack.push((i + 1, found + 1, false));
                }
                // `-R o/r`, `--repo=o/r`, `-C dir`, cargo's `+nightly`: flags, maybe with values.
                if text.starts_with('-') || (text.starts_with('+') && text.len() > 1) {
                    stack.push((i + 1, found, true));
                    continue;
                }
                if after_flag {
                    stack.push((i + 1, found, false));
                }
                if runs(&|r| r == text) {
                    return true;
                }
            }
        }
    }
    false
}

/// A deny's words that may stand anywhere: plain ones in order among `tail`'s, flags anywhere
/// among `all`. A word only known when it runs could be any of them, where it stands.
fn loose_fit(pattern: &[String], tail: &[Word], all: &[Word]) -> bool {
    work::words(tail);
    work::words(all);
    let unknown = |words: &[Word]| words.iter().any(|w| !matches!(shape(w), Shape::Known(_)));
    let (flags, plain): (Vec<&String>, Vec<&String>) =
        pattern.iter().partition(|p| p.starts_with('-'));
    let plain: Vec<String> = plain.iter().map(|p| p.to_lowercase()).collect();
    // Each in turn at the first word that could be it: a word that may be several could be all
    // that are left, and one that's one word only one whose ends it has (`"docs/$id"` isn't
    // `42`).
    let mut wanted = plain.iter().peekable();
    for word in tail {
        let Some(want) = wanted.peek() else {
            break;
        };
        let fits = match shape(word) {
            Shape::Many => {
                wanted.by_ref().for_each(drop);
                break;
            }
            Shape::One(around) => !around.before.starts_with('-') && one_could_be(want, around),
            Shape::Known(text) => !text.starts_with('-') && glob(want, &text.to_lowercase()),
        };
        if fits {
            wanted.next();
        }
    }
    wanted.peek().is_none() && (unknown(all) || flags.iter().all(|flag| flag_present(flag, all)))
}

/// Whether the command has `flag`, the way tools read flags: short ones cluster (`-rf` is `-f
/// -r`), case aside, long ones can be cut short or carry a value, and a short and a long with
/// the same first letter count as the same (`-f` for `--force`: wrong sometimes, on the safe side).
fn flag_present(flag: &str, words: &[Word]) -> bool {
    let flags: Vec<String> = words
        .iter()
        .map(|w| w.text.to_lowercase())
        .filter(|w| w.starts_with('-') && w.len() > 1)
        .collect();
    let flag = flag.to_lowercase();
    if let Some(long) = flag.strip_prefix("--") {
        let initial = long.chars().next();
        return flags.iter().any(|w| match w.strip_prefix("--") {
            Some(have) => {
                let name = have.split('=').next().unwrap_or(have);
                name == long || (name.len() >= 3 && long.starts_with(name))
            }
            None => initial.is_some_and(|i| w[1..].contains(i)),
        });
    }
    let letters = flag.trim_start_matches('-');
    letters.chars().all(|letter| {
        flags.iter().any(|w| match w.strip_prefix("--") {
            Some(have) => have.starts_with(letter),
            None => w[1..].contains(letter),
        })
    })
}

/// Whether an allow for `pattern` covers this command: the pattern's words, literally, at its
/// start, with nothing on it only known when it runs and no file written. `/tmp/git status` and
/// `PATH=/tmp git status` aren't `git status`.
fn part_is_literally(pattern: &[String], part: &Part) -> bool {
    if part.writes
        || part
            .words
            .iter()
            .chain(part.assignments.iter())
            .any(|w| w.kind == WordKind::Dynamic)
        || part.words.first().is_none_or(|w| w.kind != WordKind::Fixed)
    {
        return false;
    }
    let words: Vec<&str> = part
        .assignments
        .iter()
        .chain(part.words.iter())
        .map(|w| w.text.as_str())
        .collect();
    pattern.len() <= words.len() && pattern.iter().zip(&words).all(|(p, w)| glob(p, w))
}

/// `*` for any run of characters, `?` for one.
pub fn glob(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let mut back: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) && p[pi] != '*' {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            back = Some((pi, ti));
            pi += 1;
        } else if let Some((star, at)) = back {
            pi = star + 1;
            ti = at + 1;
            back = Some((star, at + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|c| *c == '*')
}

/// A path's places to compare: as it reads with `..` gone, and with its symlinks followed, which
/// is where a write would really land.
fn path_forms(target: &str, cwd: Option<&Path>) -> Vec<PathBuf> {
    let target = target.trim();
    let expanded = match target.strip_prefix("~/") {
        Some(rest) => crate::paths::home().join(rest),
        None => PathBuf::from(target),
    };
    let absolute = match (expanded.is_absolute(), cwd) {
        (false, Some(cwd)) => cwd.join(&expanded),
        _ => expanded,
    };
    let lexical = clean(&absolute);
    let mut forms = vec![lexical.clone()];
    let mut base = lexical.clone();
    let mut rest = Vec::new();
    loop {
        if let Ok(real) = base.canonicalize() {
            let real = rest
                .iter()
                .rev()
                .fold(real, |acc: PathBuf, part| acc.join(part));
            if !forms.contains(&real) {
                forms.push(real);
            }
            break;
        }
        match (base.file_name().map(|n| n.to_os_string()), base.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                base = parent.to_path_buf();
            }
            _ => break,
        }
    }
    forms
}

fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

fn slashed(path: &Path) -> String {
    // Windows's long form of a real path (`\\?\C:\x`) is the same place as `C:\x`.
    let text = path.to_string_lossy();
    text.strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .replace('\\', "/")
}

/// Whether a file rule's `pattern` applies to `target`. A bare name (`.env`, `*.lock`) means that
/// name anywhere, a pattern with a slash means that path and what's under it: from the project
/// unless it starts at `/` or `~/`. `wide` (deny, ask): any spelling of the path, case aside, and
/// a bare name also matches a folder on the way. Otherwise (allow): every spelling must match.
fn path_matches(pattern: &str, target: &str, cwd: Option<&Path>, wide: bool) -> bool {
    let forms = path_forms(target, cwd);
    let roots: Vec<PathBuf> = cwd
        .map(|cwd| {
            let lexical = clean(cwd);
            let mut roots = vec![lexical.clone()];
            if let Ok(real) = lexical.canonicalize()
                && real != lexical
            {
                roots.push(real);
            }
            roots
        })
        .unwrap_or_default();
    let mut one = forms
        .iter()
        .map(|form| form_matches(pattern, form, &roots, wide));
    if wide { one.any(|m| m) } else { one.all(|m| m) }
}

fn form_matches(pattern: &str, form: &Path, roots: &[PathBuf], wide: bool) -> bool {
    let fold = |s: &str| {
        if wide {
            s.to_lowercase()
        } else {
            s.to_string()
        }
    };
    let mut pattern = fold(pattern.trim()).replace('\\', "/");
    // Windows's long form (`\\?\C:\x`), as `slashed` reads a path: the same place as `C:/x`.
    if let Some(rest) = pattern.strip_prefix("//?/") {
        pattern = rest.to_string();
    }
    if pattern.len() > 1 && pattern.ends_with('/') {
        pattern.pop();
    }
    let path = fold(&slashed(form));
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if !pattern.contains('/') {
        return if wide {
            parts.iter().any(|p| glob(&pattern, p))
        } else {
            parts.last().is_some_and(|p| glob(&pattern, p))
        };
    }
    let whole = if let Some(rest) = pattern.strip_prefix("~/") {
        let home = fold(&slashed(&crate::paths::home()));
        let pattern = format!("{home}/{rest}");
        components_match(&split_path(&pattern), &parts)
    } else if pattern.starts_with('/') || pattern.get(1..3) == Some(":/") {
        components_match(&split_path(&pattern), &parts)
    } else {
        // From the project; with none (the tester, no project open), the path as typed.
        let wanted = split_path(&pattern);
        if roots.is_empty() {
            components_match(&wanted, &parts) || tail_match(&wanted, &parts)
        } else {
            roots.iter().any(|root| {
                let root = fold(&slashed(root));
                let root: Vec<&str> = root.split('/').filter(|p| !p.is_empty()).collect();
                parts.len() >= root.len()
                    && parts[..root.len()] == root[..]
                    && components_match(&wanted, &parts[root.len()..])
            })
        }
    };
    whole
}

fn split_path(pattern: &str) -> Vec<&str> {
    pattern.split('/').filter(|p| !p.is_empty()).collect()
}

fn tail_match(pattern: &[&str], parts: &[&str]) -> bool {
    (0..parts.len()).any(|i| components_match(pattern, &parts[i..]))
}

/// Components against components: `**` for any number of them. Past the pattern's end what's left
/// is what's under it.
fn components_match(pattern: &[&str], parts: &[&str]) -> bool {
    match pattern.first() {
        None => true,
        Some(&"**") => (0..=parts.len()).any(|i| components_match(&pattern[1..], &parts[i..])),
        Some(p) => {
            !parts.is_empty() && glob(p, parts[0]) && components_match(&pattern[1..], &parts[1..])
        }
    }
}

/// An address, split the way a client reads it. `https://good.com@evil.com/` goes to `evil.com`.
struct Address {
    host: String,
    /// From the first slash, or empty.
    path: String,
}

fn address(target: &str) -> Option<Address> {
    let target = target.trim().replace('\\', "/");
    if target.is_empty() || target.chars().any(char::is_whitespace) {
        return None;
    }
    let after_scheme = target.split_once("://").map_or(target.as_str(), |(_, r)| r);
    let (authority, path) = match after_scheme.find(['/', '?', '#']) {
        Some(at) => after_scheme.split_at(at),
        None => (after_scheme, ""),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = match host_port.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(v6),
        None => host_port.split(':').next().unwrap_or(host_port),
    };
    if host.is_empty() {
        return None;
    }
    Some(Address {
        host: host.trim_end_matches('.').to_lowercase(),
        path: path.to_string(),
    })
}

/// Whether a fetch rule's `pattern` applies. A bare host (`example.com`, `*.example.com`) is about
/// the host, wherever on it; a deny or ask for one also covers its subdomains. A pattern with a
/// slash is about the host and path together.
fn address_matches(pattern: &str, address: &Address, wide: bool) -> bool {
    let pattern = pattern.trim().to_lowercase();
    let pattern = pattern
        .split_once("://")
        .map_or(pattern.as_str(), |(_, r)| r);
    if pattern.contains('/') {
        let path = if wide {
            address.path.to_lowercase()
        } else {
            address.path.clone()
        };
        return glob(pattern, &format!("{}{}", address.host, path));
    }
    let pattern = pattern.trim_end_matches('.');
    glob(pattern, &address.host) || (wide && address.host.ends_with(&format!(".{pattern}")))
}

/// What would happen to a call at one level, for the tester.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Refused,
    Asks,
    Runs,
}

impl Outcome {
    pub fn label(self) -> &'static str {
        match self {
            Outcome::Refused => "Refused",
            Outcome::Asks => "Asks",
            Outcome::Runs => "Runs",
        }
    }

    /// `verdict` on top of what the level would do by itself.
    pub fn of(verdict: Option<&Verdict>, level_asks: bool) -> Outcome {
        match verdict.map(|v| v.action) {
            Some(RuleAction::Deny) => Outcome::Refused,
            Some(RuleAction::Ask) => Outcome::Asks,
            Some(RuleAction::Allow) => Outcome::Runs,
            None if level_asks => Outcome::Asks,
            None => Outcome::Runs,
        }
    }
}

/// What a refused agent is told: why, and not to look for a way round.
pub fn refusal(rule: &PermissionRule) -> String {
    if own_apps::is_of_trek(rule) {
        return "Refused by Trek: a bot may not change what Trek has of the owner's bots and paired phones. Say what you wanted to do, and let the owner decide. Don't try another way round.".to_string();
    }
    match rule.pattern.as_str() {
        own_apps::PUSH => return "Refused by Trek: you change the owner's GitHub profile with propose_profile, which shows them the whole change. Commands of yours don't push or speak to GitHub. Don't try another way round.".to_string(),
        own_apps::PAGES => return "Refused by Trek: read a page with read_page instead. It asks the owner where it has to.".to_string(),
        _ => {}
    }
    if rule.is_built_in() && rule.pattern == own_apps::PATTERN {
        return "Refused by Trek: a bot's commands may not use the owner's Messages, Contacts, Calendar or Reminders. If the owner gave you Trek's tools for one of these, use those: they ask the owner when they should. Otherwise say what you wanted to do. Don't try another way round.".to_string();
    }
    if rule.is_built_in() {
        return "Refused by Trek: an agent's commands may not read or change the secrets Trek keeps in the Keychain (its services dev.trek.Trek and dev.trek.Trek.shared), which hold the user's sign-ins and tokens. This holds at every access level and no rule overrides it. Don't try another way to do this: say what you wanted to do, and let the user decide.".to_string();
    }
    format!(
        "Refused by a permission rule the user set in Trek ({}). It holds at every access level. Don't try another way to do this: say what you wanted to do, and let the user decide.",
        rule.describe()
    )
}

/// What a refused agent is told about `verdict`: when the user's rule only might apply, because
/// Trek can't read a word of the line, it says so, so the agent can write the line plainly.
/// Otherwise as [`refusal`].
pub fn refusal_for(rule: &PermissionRule, verdict: &Verdict) -> String {
    if verdict.too_long && rule.kind == RuleKind::Command {
        if !rule.is_built_in() {
            return format!(
                "{UNSURE} as it's too long or too involved to check whole, so the rule the user set in Trek ({}) might apply. Split it into shorter commands, or write long text to a file with your edit tool, and try again. If it does run what the rule names, don't try another way: say what you wanted to do, and let the user decide.",
                rule.describe()
            );
        }
        let may = match rule.pattern.as_str() {
            own_apps::PATTERN => "uses the owner's own apps or files",
            own_apps::PUSH => "pushes or speaks to GitHub",
            _ => "reads the secrets Trek keeps",
        };
        return format!(
            "Refused by Trek: this command is too long or too involved to check whole, so Trek can't tell whether it {may}. Split it into shorter commands, or write long text to a file with your edit tool, and try again. If it does do that, don't try another way: say what you wanted to do, and let the user decide."
        );
    }
    if rule.is_built_in() || rule.kind != RuleKind::Command || verdict.unreadable.is_none() {
        return refusal(rule);
    }
    format!(
        "{UNSURE} so the rule the user set in Trek ({}) might apply. Write each program plainly, not in a variable, a pattern or a string another program runs, and try again. If the line does run what the rule names, don't try another way: say what you wanted to do, and let the user decide.",
        rule.describe()
    )
}

/// How [`refusal_for`] starts when a rule the user set only might apply (and how the call is known
/// for one they said no to: `ToolStatus::ended`).
pub const UNSURE: &str = "Trek can't tell what this line runs,";

/// What the user sees in the transcript when a rule stops something.
pub fn stopped_note(rule: &PermissionRule, verdict: &Verdict, call: &Call) -> Said {
    let target = if call.target.is_empty() {
        call.tool.as_str()
    } else {
        call.target.as_str()
    };
    let one_line: String = target.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut shown: String = one_line.chars().take(120).collect();
    if one_line.chars().count() > 120 {
        shown.push('…');
    }
    if own_apps::is_of_trek(rule) {
        return said!("notice-rule-stopped-own-files", what = shown);
    }
    if rule.is_built_in() && verdict.too_long {
        return said!("notice-rule-stopped-long", what = shown);
    }
    match rule.pattern.as_str() {
        own_apps::PUSH => return said!("notice-rule-stopped-push", what = shown),
        own_apps::PAGES => return said!("notice-rule-stopped-pages", what = shown),
        _ => {}
    }
    if rule.is_built_in() && rule.pattern == own_apps::PATTERN {
        return said!("notice-rule-stopped-own-apps", what = shown);
    }
    if rule.is_built_in() {
        return said!("notice-rule-stopped-keychain", what = shown);
    }
    if verdict.too_long {
        return said!(
            "notice-rule-stopped-unsure",
            what = shown,
            rule = rule.said()
        );
    }
    said!("notice-rule-stopped", what = shown, rule = rule.said())
}

/// The rule "Always allow…" offers for `call`, or `None` when no allow could cover it (more than
/// one command, or something it can't read). As narrow as it can be while still useful: a tool
/// with subcommands by its subcommand, anything else as it was written.
pub fn allow_draft(call: &Call, cwd: Option<&Path>) -> Option<PermissionRule> {
    let pattern = match call.kind {
        RuleKind::Command if call.described => return None,
        RuleKind::Command => command_draft(&call.target)?,
        RuleKind::Edit => {
            if call.target.trim().is_empty() {
                return None;
            }
            let forms = path_forms(&call.target, cwd);
            let form = forms.first()?;
            match cwd.and_then(|cwd| form.strip_prefix(clean(cwd)).ok()) {
                Some(inside) if !inside.as_os_str().is_empty() => slashed(inside),
                _ => crate::paths::tildify(form),
            }
        }
        RuleKind::Fetch => address(&call.target)?.host,
        RuleKind::Tool => {
            if call.tool.is_empty() {
                return None;
            }
            call.tool.clone()
        }
    };
    Some(PermissionRule::new(call.kind, pattern, RuleAction::Allow))
}

/// Tools whose first plain word says what they do, and the ones where two words do.
const SUBCOMMAND_TOOLS: &[&str] = &[
    "git", "cargo", "npm", "pnpm", "yarn", "bun", "deno", "go", "pip", "pip3", "uv", "brew",
    "docker", "kubectl", "gh", "swift", "dotnet", "rustup", "make",
];
const RUN_WORDS: &[&str] = &["run", "exec", "x"];

fn command_draft(line: &str) -> Option<String> {
    let parsed = shell::parse(line);
    if parsed.opaque.is_some() {
        return None;
    }
    let mut own = parsed.parts.iter().filter(|p| !p.transparent);
    let part = own.next()?;
    if own.next().is_some()
        || part.writes
        || !part.assignments.is_empty()
        || part.words.iter().any(|w| w.kind == WordKind::Dynamic)
        || part.words.first().is_none_or(|w| w.kind != WordKind::Fixed)
    {
        return None;
    }
    let words: Vec<&str> = part.words.iter().map(|w| w.text.as_str()).collect();
    let program = *words.first()?;
    if SUBCOMMAND_TOOLS.contains(&program) {
        // Up to the first flag or value: `git push`, `npm run test`.
        let mut take = 1;
        if let Some(sub) = words.get(1).filter(|w| !w.starts_with('-')) {
            take = 2;
            if RUN_WORDS.contains(sub) && words.get(2).is_some_and(|w| !w.starts_with('-')) {
                take = 3;
            }
        }
        return Some(words[..take].join(" "));
    }
    Some(words.join(" "))
}

/// The rules in force in this process: what the agents' permission paths read. Set from
/// Settings, with Trek's own after the user's ([`with_built_in`]); a rule added or removed
/// applies from the next decision, in sessions already running.
static CURRENT: LazyLock<RwLock<Arc<Vec<PermissionRule>>>> =
    LazyLock::new(|| RwLock::new(Arc::new(built_in())));

pub fn set_current(rules: &[PermissionRule]) {
    let rules = with_built_in(rules);
    let mut current = CURRENT.write().unwrap_or_else(|e| e.into_inner());
    if current.as_slice() != rules.as_slice() {
        *current = Arc::new(rules);
    }
}

pub fn current() -> Arc<Vec<PermissionRule>> {
    CURRENT.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether `rules` would stop or question an agent's commands or edits, so a session has to let
/// Trek see each one (Codex, which otherwise runs what its sandbox allows without a word).
pub fn watches_work(rules: &[PermissionRule]) -> bool {
    rules
        .iter()
        .any(|r| r.action != RuleAction::Allow && r.kind != RuleKind::Fetch)
}

/// A short phrase of how a call fared at a level, for tests and logs.
pub fn outcome_at(
    rules: &[PermissionRule],
    call: &Call,
    cwd: Option<&Path>,
    level_asks: impl Fn(HandHolding) -> bool,
) -> Vec<(HandHolding, Outcome)> {
    let verdict = decide(rules, call, cwd);
    HandHolding::ALL
        .into_iter()
        .map(|level| (level, Outcome::of(verdict.as_ref(), level_asks(level))))
        .collect()
}

#[cfg(test)]
mod tests;
