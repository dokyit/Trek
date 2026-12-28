//! What needs the user, and why, in one place: the list behind the sidebar's Inbox, the keys
//! that jump through it, and the words a waiting row says, which are the words its alert says.

use super::{PendingPermission, Scope, Workspace};
use std::cmp::Reverse;
use std::collections::HashSet;
use trek_agents::Prompt;
use trek_core::RunState;
use trek_core::store::{Item, Section, Thread, now_ms};
use trek_i18n::{Said, said, t};

/// What the jump key says when there's nowhere to go.
const NOTHING_NEEDS_YOU: &str = "Nothing needs you.";
const ONLY_THIS_ONE: &str = "Only this thread needs you.";
/// What the key back to the last prompt says when it can't go anywhere.
const NO_PROMPT_YET: &str = "No prompt sent since Trek opened.";
const PROMPT_THREAD_GONE: &str = "The thread you last sent a prompt to is gone.";
const ALREADY_THERE: &str = "You last sent a prompt here.";

/// Long enough for any row and most banners; the rest of a long command is on the transcript's card.
const MOST_WORDS: usize = 120;

/// Why a thread is in "Needs you".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// An approval, in words ("run cargo test", "create an empty file").
    Approval(Said),
    /// A question, as the agent put it.
    Question(Said),
    Plan,
    /// A sub-agent of its own waits on an approval (sub-agents have no rows of their own).
    SubAgent,
    /// It waits on the user, as a machine's row put it; none: what for isn't known here.
    Waiting(Option<Said>),
    /// Its turn failed; the error, when its transcript is at hand.
    Failed(Option<Said>),
    /// Trek closed in the middle of its turn, or while it waited on a card.
    CutShort,
    /// Its pull request has failing checks, in words (`pr_checks`).
    Checks(Said),
    /// Its turn is over and the user hasn't looked.
    Finished,
    /// The network stopped its turn, and Trek waits for the connection to send it again
    /// (`workspace::recover`): news, not a failure, and nothing the user has to do.
    Offline,
}

impl Why {
    /// What a thread that's asking for something is asking for.
    pub fn asking(title: &str, detail: &str, prompt: Option<&Prompt>) -> Why {
        match prompt {
            Some(Prompt::Questions(questions)) => Why::Question(
                questions
                    .first()
                    .map(|q| clip(one_line(&q.question)).into())
                    .unwrap_or_default(),
            ),
            Some(Prompt::Plan(_)) => Why::Plan,
            // The name alone, after "Waiting:": this can reach a banner and the phone, and a row
            // has room for little more.
            Some(Prompt::Secret { name, .. }) => Why::Question(clip(name).into()),
            // Who asks, and before what: the server's own words wait for the card.
            Some(Prompt::Server(form)) => Why::Question(clip(&form.title()).into()),
            None => Why::Approval(approval_words(title, detail)),
        }
    }

    pub(crate) fn of_request(request: &PendingPermission) -> Why {
        Why::asking(&request.title, &request.detail, request.prompt.as_ref())
    }

    /// What it asks the user ("run cargo test?"), when that's known.
    pub fn asks(&self) -> Option<Said> {
        Some(match self {
            Why::Approval(what) if what.ends_with('?') => what.clone(),
            Why::Approval(what) => said!("waiting-approval", what = what),
            Why::Question(question) if question.is_empty() => said!("waiting-question"),
            Why::Question(question) => question.clone(),
            Why::Plan => said!("waiting-plan"),
            Why::Waiting(Some(what)) => what.clone(),
            _ => return None,
        })
    }

    /// What a row says, and (with the thread's name, `alert`) what the banner said.
    pub fn words(&self) -> Said {
        if let Some(what) = self.asks() {
            return said!("waiting-for", what = what);
        }
        match self {
            Why::SubAgent => said!("waiting-sub-agent"),
            Why::Failed(Some(error)) => said!("waiting-failed", error = clipped(error)),
            Why::Failed(None) => said!("mark-failed"),
            Why::CutShort => said!("waiting-cut-short"),
            Why::Checks(words) => words.clone(),
            Why::Finished => said!("thread-finished"),
            Why::Offline => trek_core::recover::OFFLINE_TITLE.into(),
            _ => said!("mark-needs-you"),
        }
    }

    /// `words` in Trek's language, with an error cut to a row in that language.
    pub fn shown(&self) -> String {
        match self {
            Why::Failed(Some(error)) => {
                t!("waiting-failed", error = clip(one_line(&error.shown())))
            }
            _ => self.words().shown().into_owned(),
        }
    }

    /// The banner for a thread that just started waiting: the row's words, then which thread. In
    /// English like every banner: the note for the phone is told by its words (`push`).
    pub fn alert(&self, title: &str) -> String {
        format!("{} · {title}", self.words().as_str())
    }

    /// It can't go on without the user, or it failed. What the Dock badge counts; what's merely
    /// unread isn't called for.
    pub fn calls_for_you(&self) -> bool {
        !matches!(self, Why::CutShort | Why::Finished | Why::Offline)
    }

    /// Asked first, then failures, then what's only news: a turn cut short (the sidebar's Inbox
    /// lists it with what needs the user), then what finished.
    fn rank(&self) -> u8 {
        match self {
            Why::Approval(_) | Why::Question(_) | Why::Plan | Why::SubAgent | Why::Waiting(_) => 0,
            Why::Failed(_) | Why::Checks(_) => 1,
            Why::CutShort | Why::Offline => 2,
            Why::Finished => 3,
        }
    }
}

/// An approval in a few plain words, to follow "Waiting:": "run cargo test", "edit main.rs". The
/// agents give a tool's name and what it would act on (`tool_title` and its like), or their own
/// words for the call when they have them (Claude Code does for a command), which read best.
pub fn approval_words(title: &str, detail: &str) -> Said {
    let title = title.trim();
    let detail = one_line(detail);
    if detail.is_empty() {
        return tool_words(title);
    }
    let said = is_sentence(detail);
    match title {
        "Run command" if said => clip(lower_first(detail)).into(),
        "Run command" => cut_to_fit(without_cd(detail), |c| said!("asks-run", command = c)),
        "Read" | "Edit" | "Write" if said && !detail.contains(['/', '\\']) => {
            clip(lower_first(detail)).into()
        }
        action @ ("Read" | "Edit" | "Write") => {
            let mut files = detail.split(", ");
            let first = files.next().unwrap_or(detail);
            let name = first
                .rsplit(['/', '\\'])
                .find(|p| !p.is_empty())
                .unwrap_or(first);
            let more = files.count();
            cut_to_fit(name, |name| {
                said!(
                    "asks-file",
                    action = action.to_lowercase(),
                    files = match more {
                        0 => Said::from(name),
                        more => said!("asks-files-more", file = name, count = more),
                    }
                )
            })
        }
        "Search" => cut_to_fit(detail, |d| said!("asks-search", query = d)),
        "Fetch" => cut_to_fit(detail, |d| said!("asks-fetch", url = d)),
        "List files" => cut_to_fit(detail, |d| said!("asks-list", pattern = d)),
        "Search the web" => cut_to_fit(detail, |d| said!("asks-web", query = d)),
        "Network access" => cut_to_fit(detail, |d| said!("asks-network", host = d)),
        "" => clip(detail).into(),
        // Anything else names itself; its detail is whatever the tool took (JSON, often).
        _ => tool_words(title),
    }
}

/// A tool's name as words: an MCP tool without its server's prefix, anything else as it reads.
fn tool_words(title: &str) -> Said {
    match title.rsplit_once("__") {
        Some((_, tool)) if title.starts_with("mcp__") => {
            cut_to_fit(tool, |tool| said!("asks-tool", tool = tool))
        }
        // It opens with a name: whose wish it is ("Muse wants to start this thread").
        _ if title.contains(" wants to ") => clip(title).into(),
        _ => match title {
            "Run command" => said!("asks-unnamed", action = "run"),
            "Grant permissions" => said!("asks-unnamed", action = "permissions"),
            "Read" | "Edit" | "Write" => said!("asks-unnamed", action = title.to_lowercase()),
            _ => clip(lower_first(title)).into(),
        },
    }
}

/// What `say` makes of `text`, cut so the whole fits a row.
fn cut_to_fit(text: &str, say: impl Fn(&str) -> Said) -> Said {
    let said = say(text);
    let over = said.chars().count().saturating_sub(MOST_WORDS);
    if over == 0 {
        return said;
    }
    let kept: String = (text.chars())
        .take(text.chars().count().saturating_sub(over))
        .collect();
    say(&format!("{}…", kept.trim_end()))
}

/// `text` to go mid-sentence. Left as it is when it opens with an acronym ("URL…").
fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if !second.is_uppercase() => first
            .to_lowercase()
            .chain(text[first.len_utf8()..].chars())
            .collect(),
        _ => text.to_string(),
    }
}

/// The agent's own words for a call ("Create an empty file"), not a command or a path: a
/// capitalized word, and more after it.
pub(crate) fn is_sentence(detail: &str) -> bool {
    let Some((first, _)) = detail.split_once(' ') else {
        return false;
    };
    let mut letters = first.chars();
    letters.next().is_some_and(char::is_uppercase) && letters.all(char::is_lowercase)
}

/// `cd /some/where && cargo test` is about `cargo test`: the folder would fill the row.
pub(super) fn without_cd(command: &str) -> &str {
    command
        .strip_prefix("cd ")
        .and_then(|rest| rest.split_once(" && "))
        .map_or(command, |(_, rest)| rest.trim_start())
}

fn one_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("")
}

fn clip(text: impl Into<String>) -> String {
    let text = text.into();
    match text.char_indices().nth(MOST_WORDS) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text,
    }
}

/// `text` as it is when it fits a row on one line, else the start of its English.
fn clipped(text: &Said) -> Said {
    if text.trim().contains('\n') || text.chars().count() > MOST_WORDS {
        clip(one_line(text)).into()
    } else {
        text.clone()
    }
}

impl Workspace {
    /// Everything that needs the user, in the order the sidebar lists it and the jump key goes
    /// through it: what's asking first, then failures, then what finished unread; newest first
    /// within each. Snoozed threads count once they raise their hand; settled, archived, side and
    /// editor chats don't (nothing in the sidebar could clear them), nor do sub-agents, which
    /// count as their parent.
    pub fn needing_you(&self) -> Vec<(&Thread, Why)> {
        let now = now_ms();
        let sub_agents = self.waiting_on_sub_agents();
        let waiting = self.waiting_threads();
        let mut out: Vec<(&Thread, Why)> = self
            .threads
            .iter()
            .filter_map(|t| {
                let section = t.section(now)?;
                let why = self.why_needed(t, section, &sub_agents, &waiting)?;
                Some((t, why))
            })
            .collect();
        out.extend(self.machines_needing_you());
        out.sort_by_key(|(t, why)| (why.rank(), Reverse(t.updated_at)));
        out
    }

    fn why_needed(
        &self,
        t: &Thread,
        section: Section,
        sub_agents: &HashSet<String>,
        waiting: &HashSet<String>,
    ) -> Option<Why> {
        if t.run_state == RunState::NeedsYou {
            return Some(match self.pending_request(&t.id) {
                Some(request) => Why::of_request(request),
                None => Why::Waiting(None),
            });
        }
        if sub_agents.contains(&t.id) {
            return Some(Why::SubAgent);
        }
        if t.needs_you() {
            return Some(Why::Failed(self.last_error(&t.id)));
        }
        // A pull request it opened is failing, unless it's at work on that or something else now.
        if self.checks_failing(t) {
            if let Some(offer) = self.pr_checks_offer(&t.id) {
                return Some(Why::Checks(offer.row_words()));
            }
        }
        // Idle and unread: unless it's only between turns (its sub-agents are out), or paused at a
        // usage limit with nothing to do yet.
        let finished = t.run_state == RunState::Idle
            && t.is_unseen()
            && matches!(section, Section::Inbox | Section::Pinned)
            && !waiting.contains(&t.id);
        // Waiting for the connection: it says so, where it would have said it finished.
        if finished && t.paused.as_ref().is_some_and(|p| p.offline) {
            return Some(Why::Offline);
        }
        let finished = finished && t.paused.is_none();
        finished.then(|| match self.cut_short.get(&t.id) {
            // Cut off while it waited on the user: it still does (its offer only runs it again
            // when they say so), and that's what calls for them, not news.
            Some(_) if self.cut_off_waiting(t) => Why::Waiting(
                self.interrupted_offer(&t.id)
                    .and_then(|o| o.turn.asked.as_deref())
                    .map(one_line)
                    .map(clip)
                    .map(Said::from),
            ),
            Some(at) if *at == t.updated_at => Why::CutShort,
            _ => Why::Finished,
        })
    }

    /// `t` was cut off by Trek closing while it waited on the user, and waits on them still: its
    /// offer is open and it hasn't been looked at. It calls for them (the Dock badge counts it).
    pub fn cut_off_waiting(&self, t: &Thread) -> bool {
        t.run_state == RunState::Idle
            && t.is_unseen()
            && self.cut_short.get(&t.id) == Some(&t.updated_at)
            && self
                .interrupted_offer(&t.id)
                .is_some_and(|o| o.turn.waiting)
    }

    fn last_error(&self, id: &str) -> Option<Said> {
        self.live.get(id)?.items.iter().rev().find_map(|i| match i {
            Item::Error { text } => Some(text.clone()).filter(|e| !one_line(e).is_empty()),
            _ => None,
        })
    }

    /// What waits on the user on the machines that can be reached, by what their rows say. One
    /// that can't be reached can't say, and nothing there could be answered from here. Only what
    /// calls for the user: opening a thread there isn't sure to mark it read at once, and an
    /// unread row would stay on the list it was just opened from.
    pub(super) fn machines_needing_you(&self) -> Vec<(&Thread, Why)> {
        let sub_agents = self.machines.sub_agents_need_you();
        self.machines
            .list
            .iter()
            .filter(|m| m.reachable())
            .flat_map(|m| m.listed())
            .filter_map(|t| {
                let said = || {
                    (self.machines.needs_text(&t.id))
                        .map(one_line)
                        .map(clip)
                        .map(Said::from)
                };
                let why = match t.run_state {
                    RunState::NeedsYou => Why::Waiting(said()),
                    _ if sub_agents.contains(&t.id) => Why::SubAgent,
                    _ if t.needs_you() => Why::Failed(said()),
                    _ => return None,
                };
                Some((t, why))
            })
            .collect()
    }

    /// A request waits for the user's answer (an approval, a question, a plan, a secret, a
    /// purchase), here or on a machine that can be reached. A turn that failed isn't one.
    pub fn request_waiting(&self) -> bool {
        self.live.values().any(|l| !l.permissions.is_empty())
            || self
                .machines_needing_you()
                .iter()
                .any(|(_, why)| !matches!(why, Why::Failed(_)))
    }

    /// Mark `ids` read, as opening each would: the sidebar Inbox's "Mark all read", for the
    /// finished threads it lists. Another machine's threads are read there, not from here.
    pub fn mark_read(&mut self, ids: &[String], cx: &mut gpui_kit::Context<Self>) {
        let now = now_ms();
        for id in ids.iter().filter(|id| !crate::machines::is_remote(id)) {
            self.mutate_thread(id, cx, |t| t.last_seen_at = now.max(t.updated_at));
        }
    }

    /// What a waiting thread's row and alert say, for one thread.
    pub fn why_needs_you(&self, id: &str) -> Option<Why> {
        self.needing_you()
            .into_iter()
            .find(|(t, _)| t.id == id)
            .map(|(_, why)| why)
    }

    /// The thread the jump key goes to from `from`: the one after it in `needing_you`, round to the
    /// first. A finished thread leaves the list as it's opened, so the next press carries on from
    /// where it was (`jumped_to`) rather than from the top. `Err`: what to say instead.
    pub fn next_needing_you(&mut self, from: Option<&str>) -> Result<String, &'static str> {
        let list: Vec<String> = self
            .needing_you()
            .into_iter()
            .map(|(t, _)| t.id.clone())
            .collect();
        if list.is_empty() {
            return Err(NOTHING_NEEDS_YOU);
        }
        let at = match from.and_then(|id| list.iter().position(|t| t == id)) {
            Some(_) if list.len() == 1 => return Err(ONLY_THIS_ONE),
            Some(at) => (at + 1) % list.len(),
            None => self
                .jumped_to
                .as_ref()
                .filter(|(id, _)| from == Some(id.as_str()))
                .map_or(0, |(_, at)| at % list.len()),
        };
        self.jumped_to = Some((list[at].clone(), at));
        Ok(list[at].clone())
    }

    /// A turn is under way on the thread `scope` shows. Ask before sending: sending starts one.
    pub fn turn_running_in(&self, scope: &Scope) -> bool {
        self.thread_id_in(scope)
            .is_some_and(|id| self.turn_running(id))
    }

    /// The user sent a prompt from `scope`'s composer: the key back to it goes there, and its
    /// transcript goes to its end, unless `was_running`: the message joined a turn under way (or
    /// waits in the queue), and the reader stays where they are, perhaps commenting on something
    /// above. A reader already at the end keeps following either way. A side chat answers beside
    /// its thread, which is what's on screen anyway, and a board of designs beside itself.
    pub fn note_prompt_sent(
        &mut self,
        scope: &Scope,
        was_running: bool,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        if !was_running {
            cx.emit(super::WorkspaceEvent::PromptSent(scope.clone()));
        }
        if matches!(scope, Scope::Side | Scope::Design) {
            return;
        }
        if let Some(id) = self.thread_id_in(scope).map(str::to_string) {
            self.last_prompt = Some(id);
        }
    }

    /// The thread the user last sent a prompt to, unless it's gone or `from` is it. `Err`: what to
    /// say instead.
    pub fn last_prompt_thread(&self, from: Option<&str>) -> Result<String, &'static str> {
        let id = self.last_prompt.as_deref().ok_or(NO_PROMPT_YET)?;
        if self.thread(id).is_none_or(|t| t.archived_at.is_some()) {
            return Err(PROMPT_THREAD_GONE);
        }
        if from == Some(id) {
            return Err(ALREADY_THERE);
        }
        Ok(id.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use trek_agents::Question;

    #[test]
    fn approvals_read_as_a_few_plain_words() {
        for (title, detail, words) in [
            ("Run command", "cargo test", "run cargo test"),
            (
                "Run command",
                "cd /Users/me/project && cargo test -p app\necho done",
                "run cargo test -p app",
            ),
            // Claude Code's own words for a command, when it has them.
            (
                "Run command",
                "Create an empty file named cancel.txt",
                "create an empty file named cancel.txt",
            ),
            ("Run command", "Run the test suite", "run the test suite"),
            ("Run command", "FOO=1 make test", "run FOO=1 make test"),
            ("Run command", "Makefile", "run Makefile"),
            ("Edit", "/a/b/main.rs", "edit main.rs"),
            ("Edit", "/My Work/main.rs", "edit main.rs"),
            ("Edit", "Update the config", "update the config"),
            ("Edit", "src/a.rs, src/b.rs, c.rs", "edit a.rs and 2 more"),
            ("Write", "C:\\work\\notes.md", "write notes.md"),
            ("Fetch", "https://example.com", "fetch https://example.com"),
            ("Search the web", "ratatui", "search the web for ratatui"),
            (
                "Network access",
                "github.com",
                "network access to github.com",
            ),
            ("Grant permissions", "write: /etc", "grant permissions"),
            ("mcp__github__create_issue", "{\"a\":1}", "use create_issue"),
            ("Run the tests", "Runs them", "run the tests"),
            ("URL check", "", "URL check"),
            (
                "Muse wants to start this thread",
                "Project: acorn",
                "Muse wants to start this thread",
            ),
            ("Run command", "", "run command"),
            ("", "something odd", "something odd"),
        ] {
            assert_eq!(approval_words(title, detail), words);
        }
    }

    #[test]
    fn a_long_command_is_clipped_for_the_row() {
        let words = approval_words("Run command", &"x".repeat(500));
        assert_eq!(words.chars().count(), MOST_WORDS + 1);
        assert!(words.ends_with('…'));
    }

    #[test]
    fn what_a_thread_waits_for_is_said_the_same_way_on_the_row_and_in_the_alert() {
        let approval = Why::asking("Run command", "cargo test", None);
        assert_eq!(approval.words(), "Waiting: run cargo test?");
        assert_eq!(
            Why::asking("Allow this?", "", None).words(),
            "Waiting: allow this?",
            "one question mark"
        );
        assert_eq!(
            approval.alert("Fix the login bug"),
            "Waiting: run cargo test? · Fix the login bug"
        );
        let question = Prompt::Questions(vec![Question {
            question: "Which region first?".into(),
            header: String::new(),
            options: vec![],
            multi: false,
            secret: false,
        }]);
        assert_eq!(
            Why::asking("Question", "", Some(&question)).words(),
            "Waiting: Which region first?"
        );
        let plan = Prompt::Plan("Do it".into());
        assert_eq!(
            Why::asking("Plan", "", Some(&plan)).words(),
            "Waiting: a plan to review"
        );
        let secret = Prompt::Secret {
            name: "GITHUB_TOKEN".into(),
            why: "To open the pull request.".into(),
        };
        assert_eq!(
            Why::asking("Secret", "", Some(&secret)).words(),
            "Waiting: GITHUB_TOKEN",
            "the name, never why it's wanted"
        );
    }

    /// The row reads in the user's language; the agent's own words and the banner stay as they are.
    #[test]
    fn a_row_says_what_it_waits_for_in_the_users_language() {
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("it"));
        let approval = Why::asking("Run command", "cargo test", None);
        assert_eq!(approval.words().shown(), "In attesa: eseguire cargo test?");
        assert_eq!(
            approval.alert("Login"),
            "Waiting: run cargo test? · Login",
            "the phone's note is told by these"
        );
        let edits = Why::asking("Edit", "src/a.rs, src/b.rs, c.rs", None);
        assert_eq!(
            edits.words().shown(),
            "In attesa: modificare a.rs e altri 2?"
        );
        let own = Why::asking("Run command", "Run the test suite", None);
        assert_eq!(own.words().shown(), "In attesa: run the test suite?");
        // An error too long for a row is cut in each one's own language.
        let error = said!(
            "error-empty-turn-opencode",
            agent = "OpenCode",
            command = "opencode run hi"
        );
        let failed = Why::Failed(Some(error));
        assert!(
            failed
                .shown()
                .starts_with("Non riuscito: OpenCode ha chiuso il turno"),
            "{}",
            failed.shown()
        );
        assert!(failed.shown().ends_with('…'));
        let alert = failed.alert("Login");
        assert!(
            alert.starts_with("Failed: OpenCode ended the turn") && alert.ends_with("… · Login"),
            "{alert}"
        );
        assert_eq!(
            Why::SubAgent.words().shown(),
            "Un subagente richiede il tuo intervento"
        );
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
    }

    #[test]
    fn asking_comes_first_then_failures_then_news() {
        let order = [
            Why::Finished,
            Why::Failed(None),
            Why::Approval("run x".into()),
            Why::CutShort,
            Why::SubAgent,
        ];
        let mut ranked = order.clone();
        ranked.sort_by_key(Why::rank);
        assert_eq!(ranked[0], Why::Approval("run x".into()));
        assert_eq!(ranked[1], Why::SubAgent);
        assert_eq!(ranked[2], Why::Failed(None));
        assert_eq!(ranked[3..], [Why::CutShort, Why::Finished]);
        assert!(!Why::Finished.calls_for_you() && !Why::CutShort.calls_for_you());
        assert!(
            !Why::Offline.calls_for_you(),
            "Trek waits for the connection, not the user"
        );
        assert_eq!(Why::Offline.words(), "Offline");
        assert!(Why::Failed(None).calls_for_you() && Why::SubAgent.calls_for_you());
    }
}
