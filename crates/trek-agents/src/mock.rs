//! A scripted agent with no process and no network, for demos, UI tests and performance work.
//! Each prompt plays a realistic event stream chosen by a keyword in it:
//!
//! | keyword                      | plays                                                        |
//! | ---------------------------- | ------------------------------------------------------------ |
//! | (none)                       | an answer streamed token by token: markdown, code, paths     |
//! | `tools`                      | commands, reads, a search and an edit, with outputs          |
//! | `agents` / `subagents` [dur] | two background sub-agents that report back `dur` later        |
//! | `mock:task` [dur]            | a sub-agent the turn waits on (in the foreground) for `dur`   |
//! | `permission`                 | a command that needs approval (`mock:run <command>` at the   |
//! |                              | prompt's end names it; `mock:about <words>` after that is     |
//! |                              | what the agent says it's for; `mock:described <words>` asks   |
//! |                              | with those words alone, and no command)                       |
//! | `question`                   | multiple-choice questions (`mock:ask <question>` at the       |
//! |                              | prompt's end words the first one)                             |
//! | `plan` (or plan mode)        | a plan to approve before any change                          |
//! | `mock:long` [dur]            | a long build that runs `dur` (default 30s)                   |
//! | `mock:offline[:N]`           | the network is gone: every turn fails (with `:N`, the next N |
//! |                              | turns, then it answers)                                      |
//! | `mock:drops`                 | it goes, comes back for a step, goes again, then answers     |
//! | `mock:untaken[:N]`           | the next N prompts (1) fail before they're taken             |
//! | `mock:busy[:N]`              | the server is overloaded for the next N turns (1)            |
//! | `mock:turned-down`           | the server refuses the request with a 400                    |
//! | `mock:stream` [dur]          | one long answer streamed for `dur` (default 30s)             |
//! | `mock:prose`                 | a long answer using all of markdown: headings, bold, lists,  |
//! |                              | a table, code, paths and a link (for reviewing typography)   |
//! | `mock:visualization` [type]  | prose with native visualizations (stats, a line chart, a      |
//! |                              | heatmap, a phone mockup); with a type (`line`, `flow`, …) one |
//! |                              | example of just that type                                     |
//! | `mock:visualization stream`  | the same, a few characters at a time, slowly, so the card's   |
//! | [type]                       | frame and then its marks can be watched arriving              |
//! | `mock:visualization invalid` | a block that closes but can't be drawn (an unknown field)     |
//! | `mock:interactive` [`stream`] | interactive artifacts (`trek-html`): a tabbed report with a   |
//! |                              | table and a node diagram, and a 3D desk with a monitor clamp  |
//! |                              | (inline WebGL: drag, scroll, preset views); both offline. With |
//! |                              | `stream`, slowly, so the "Building…" card can be watched      |
//! | `mock:outbound` [`popups`]   | a page that tries every way of reaching the network (to ports |
//! |                              | 47700 up on this machine), loads a library from cdnjs and one |
//! |                              | from jsdelivr, and has links to click; then a video from the  |
//! |                              | web. With `popups` it also asks for windows with no click     |
//! | `mock:page`                  | prose, a live page (`trek-html`: tabs, a cube to drag round,  |
//! |                              | a sortable table; nothing from the web), then enough prose    |
//! |                              | after it to scroll the page half out of view                  |
//! | `mock:page stream`           | the same, a few characters at a time, slowly, so the page's   |
//! |                              | placeholder can be watched before the page itself             |
//! | `mock:explore` [dur]         | tools at a steady pace for `dur` (default 30s): reads, finds, |
//! |                              | commands, edits and web lookups, in groups between messages  |
//! | `mock:history` [n]           | a long history in one go, at once: `n` rounds (default 100,   |
//! |                              | at most 5000) of a thought, three tool calls (one an edit)    |
//! |                              | and an answer with markdown, code and a table: five items a   |
//! |                              | round (for long transcripts: `mock:history 500` is 2500)      |
//! | `mock:steps` [dur]           | six steps worked through, each for `dur` (default 3s), and a  |
//! |                              | seventh that joins the list on the way                        |
//! | `error`                      | a turn that fails                                             |
//! | `mock:sandbox`               | a command Codex's Windows sandbox stops before its one-time   |
//! |                              | setup, and Codex's notice on how to set it up                 |
//! | `mock:limit` [dur]           | a usage limit that resets `dur` from now (default 5s)        |
//! | `mock:write [file]`          | adds a line to `NOTES.md` (or `file`) in its folder (for real) |
//! | `mock:watch-run` id          | runs `gh run watch id` (for real) as a command call           |
//! | `mock:checks` n              | runs `gh pr checks n` (for real, a read) as a command call    |
//! | `recall`                     | the messages it remembers from this conversation             |
//! | `mock:told`                  | what Trek told the session besides its messages (its          |
//! |                              | `SessionConfig::instructions`)                                |
//! | `mock:mcp`                   | the MCP servers the session was given, with their transport   |
//! | `mock:background` id [WxH]   | uses the computer in the background in window `id` (WxH points,|
//! | [app]                        | of app `app`), telling Trek each step as `trek-mcp computer`  |
//! |                              | would, so its picture-in-picture window shows it; nothing is  |
//! |                              | clicked for real                                              |
//! | `mock:browser` [`approvals`] | fills in a test site's form in Trek's Browser through the      |
//! |                              | session's `trek-browser` tools (for real), checking each step |
//! |                              | and ending with a tally; `approvals` also types a password and|
//! |                              | runs a script (asked below full access); `hostile` signs in   |
//! |                              | on a page that lies about its fields (Trek must still ask);   |
//! |                              | a URL opens that                                              |
//! | `mock:video`                 | makes a 6-second test clip with ffmpeg in Trek's data folder, |
//! |                              | watches it with Trek's `watch_video` (for real, through the   |
//! |                              | session's `trek-video` server) and links the clip in its answer|
//! | `mock:computer`              | lists the open windows through the session's `trek-computer`  |
//! |                              | server (for real); fails the turn when Trek gave none          |
//! | `simulator`, `mock:simcheck` | builds an iOS app, then installs, launches, reads, taps and   |
//! |                              | pictures it with Trek's simulator tools, as calls only: no    |
//! |                              | simulator is touched (the Simulator tool comes forward)       |
//! | `mock:consult` [prompt]      | asks a mock sub-agent (Trek's `delegate_task`) and waits      |
//! | `mock:delegate` [prompt]     | starts a mock sub-agent and ends its turn; Trek wakes it      |
//! | `mock:pair` [prompt]         | starts two mock sub-agents on the same task and ends its turn |
//! | `mock:start-thread` [prompt] | starts a thread of the user's own (Trek's `start_thread`) and |
//! |                              | ends its turn; `mock:start-worktree-thread` starts it in a    |
//! |                              | new worktree, `mock:start-thread-wait` waits for its answer   |
//! |                              | (`read_thread`)                                               |
//! | `mock:start-machine-thread`  | the same on another computer paired with Trek (the first that |
//! | [prompt]                     | `list_threads` says starts threads, else the first paired),   |
//! |                              | in its copy of the project; `…-thread-wait` waits for it      |
//! | `mock:thread-status`         | says how the first thread listed stands (`thread_status`)     |
//! | `mock:tell` [how] [message]  | sends a thread it started what follows (Trek's                |
//! |                              | `send_to_thread`), and says what became of it: into its turn, |
//! |                              | or `after_turn` or `stop_first` as the first word says        |
//! | `mock:tell-other` [how] …    | the same to the first of the project's threads, which it      |
//! |                              | needn't have started                                          |
//! | `mock:handoff` [brief]       | hands its work to a fresh thread (Trek's `handoff`) with a    |
//! |                              | brief ending in what follows the keyword, and ends its turn   |
//! | `mock:staff` A=task \| B=task | hands each bot its task as the staff's lead does (Trek's       |
//! |                              | `staff_send`), says what Trek refused and ends its turn; in a |
//! |                              | bot's own task, a bot that tries to hand work on               |
//! | `mock:transcript` words      | searches the thread's transcript (Trek's `transcript_search`) |
//! |                              | for the words after the keyword and says what it found        |
//! | `mock:server` [dur]          | leaves a dev server running in the background (for `dur`, or  |
//! |                              | until stopped), printing a line now and then (to a file too,  |
//! |                              | which its call names, as Claude Code's shells do)             |
//! | `mock:watch` [dur]           | leaves a test watcher running; `dur` later (default 3s) it    |
//! |                              | reports a failure and the agent takes a turn of its own       |
//! | `mock:dev`                   | leaves a dev server and a quiet test watcher running          |
//! | `mock:hold`                  | runs a real command until Stop, through Trek's own executor:  |
//! |                              | a shell and a program under it (`ping`; `sleep` on a Mac)     |
//! | `mock:wait` [dur] [`stuck`]  | waits on a run (`gh run watch`) in the turn's foreground for   |
//! |                              | `dur` (default 5m). A message has it moved to the background, |
//! |                              | as Claude Code does, and is answered; `stuck`, it's a call no |
//! |                              | agent can move, which only Send now stops                     |
//! | `mock:cost` [`plan`]         | a turn on Claude Sonnet 5.5 at its API price, billed per      |
//! |                              | token (or, with `plan`, on a Claude Max plan)                 |
//! | `mock:verify` [`broken`]     | changes `src/notes.rs` (for real; `broken` leaves a `todo!()`  |
//! |                              | in it) and runs the project's verification CLI, as Trek told |
//! |                              | it (for real: the CLI the mock sets up fails on the `todo!()`) |
//! | `mock:design` / `mock:judge` | an arena's design package, and a judge's scores               |
//! | `mock:scene` file            | the turn written in `file`, a step a line (`Session::scene`):   |
//! |                              | words, tool calls, edits, sub-agents and a question of its own |
//!
//! Messages Trek dresses up are played as asked, whatever their words: a request to restate
//! (`trek_core::restate`) gets a restatement, an arena (`Style::Arena`) is run with the
//! candidates and judge it names, and Trek's verification guides (`create-` and
//! `maintain-verification-skill`) set up, or touch up, a small verification skill in the
//! session's folder (for real).
//!
//! A sub-agent's prompt is whatever follows the keyword, so `mock:consult mock:long 2s` starts
//! one that works for two seconds (and `mock:consult mock:consult hi` one that consults in turn).
//! A message Trek sends to wake it with a sub-agent's answer gets a short reply.
//!
//! Keywords may be written bare or as `mock:<keyword>`; durations look like `500ms`, `30s`, `2m`.
//! Every turn also reports context and token usage (on the mock's own models, which have no
//! price). A prompt sent mid-turn steers it. Once a
//! session has hit its limit, every prompt hits it again until it resets (or `lift_limit`).
//!
//! Like Claude Code and Codex, it keeps each session's history (in memory, for the process) and
//! can resume one partway or fork it (`SessionConfig::resume_at`, `fork`); its `mock-recap`
//! model can't, as ACP agents can't, so rewinds give it a recap instead.
//!
//! Selected by `AgentId::Direct("mock")`. Trek offers it only when `TREK_MOCK_AGENT=1` (and in
//! its own tests).

use crate::rules::Ruling;
use crate::{
    AgentEvent, BackgroundKind, BackgroundTask, Billing, Command, Decision, Prompt, Question,
    SessionConfig, TaskEntry,
};
use anyhow::Result;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use trek_core::HandHolding;
use trek_core::permission_rules::Call;

mod browser;

pub use trek_core::catalog::MOCK_PROVIDER as PROVIDER;

/// The mock's model that can't resume a session partway (see `crate::resumes_partway`).
pub const RECAP_MODEL: &str = "mock-recap";

/// A session the mock has lost: resumed, it's a new one, with a recap if it's given one.
pub const LOST_SESSION: &str = "mock-lost";

/// The mock's model that says `START_NOTICE` as every session of it starts, as real agents note
/// what they left out (an MCP server they can't start).
pub const NOTICE_MODEL: &str = "mock-notice";
pub const START_NOTICE: &str = "Mock left out an MCP server it can't start.";

/// Every mock session's history, by session id: each message with the mark of the turn it
/// belongs to, oldest first. The mock's stand-in for an agent's session files.
static HISTORY: LazyLock<Mutex<HashMap<String, Vec<(String, String)>>>> =
    LazyLock::new(Default::default);

fn new_id(kind: &str) -> String {
    static N: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!(
        "mock-{kind}-{nanos:x}-{}",
        N.fetch_add(1, Ordering::Relaxed)
    )
}

/// Sessions at their usage limit: session id → when it resets (unix ms).
static LIMITS: LazyLock<Mutex<HashMap<String, i64>>> = LazyLock::new(Default::default);

/// Sessions whose limit holds until `lift_limit`, whatever the real time: the reset it reports
/// stays what it was, but the mock doesn't let a message through once that time has passed.
static HELD: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(Default::default);

/// Sessions whose turns of their own (a watcher caught something) stay at work until
/// `release_wake`, however long the real clock runs on.
static HELD_WAKES: LazyLock<Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(Default::default);

/// Keep session `id`'s next turn of its own at work until `release_wake`: it is otherwise at
/// work for a quarter of a second, a window a test on a loaded machine can miss altogether.
pub fn hold_wake(id: &str) {
    HELD_WAKES.lock().unwrap().insert(id.to_string());
}

/// Let session `id`'s turns of their own go on and finish.
pub fn release_wake(id: &str) {
    HELD_WAKES.lock().unwrap().remove(id);
}

/// Sessions that can't reach their API: every turn fails as Claude Code's do then, until
/// `reconnect`. `mock:offline` puts its session here.
static OFFLINE: LazyLock<Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(Default::default);

/// The turns still to fail for each session that said `mock:offline:N` or `mock:drops`, oldest
/// first: true, it finishes a step before the network goes.
static DROPS: LazyLock<Mutex<HashMap<String, Outage>>> = LazyLock::new(Default::default);

/// The failures a session still has ahead of it.
struct Outage {
    /// The message that began them: the same words sent again don't begin them over.
    asked: String,
    error: &'static str,
    turns: std::collections::VecDeque<bool>,
}

/// Prompts of a session still to fail before the mock takes them (`mock:untaken`), as Codex
/// does when its `turn/start` is refused.
static UNTAKEN: LazyLock<Mutex<HashMap<(String, String), usize>>> = LazyLock::new(Default::default);

/// How many turns `text` asks to fail with `what`: `what:3`, or one.
fn times(text: &str, what: &str) -> Option<usize> {
    let after = text.split_once(what)?.1;
    let digits = after.strip_prefix(':').unwrap_or("");
    let end = digits
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(digits.len());
    Some(digits[..end].parse().unwrap_or(1).min(100))
}

/// What `text` asks of the network: `mock:offline:3` loses three turns and then answers;
/// `mock:drops` loses one, then another after a step is done, and then answers.
fn drops(text: &str) -> Option<std::collections::VecDeque<bool>> {
    if text.contains("mock:drops") {
        return Some([false, true].into());
    }
    let n = text.split_once("mock:offline:")?.1;
    let n: usize = n[..n.find(|c: char| !c.is_ascii_digit()).unwrap_or(n.len())]
        .parse()
        .ok()?;
    Some(std::iter::repeat_n(false, n.min(100)).collect())
}

/// Sessions that crashed once (`mock:crash`) or ran into the output limit once
/// (`mock:overflow`): the next time they answer.
static FAILED_ONCE: LazyLock<Mutex<std::collections::HashSet<String>>> =
    LazyLock::new(Default::default);

/// What a turn without the network ends on: Claude Code's words.
pub const OFFLINE_ERROR: &str =
    "API Error: Can't reach the API server — check your internet or DNS (ENOTFOUND)";

/// What a turn on an overloaded server ends on.
pub const BUSY_ERROR: &str = "API Error: 529 Overloaded";

/// What a turn the server refused ends on. Its words are a network's; its status isn't.
pub const TURNED_DOWN_ERROR: &str =
    "API Error: 400 invalid_request_error: a connection error in your history";

/// Session `id` can reach its API again.
pub fn reconnect(id: &str) {
    OFFLINE.lock().unwrap().remove(id);
}

/// Lift session `id`'s usage limit now, as if it had reset (tests run on a clock of their own).
pub fn lift_limit(id: &str) {
    LIMITS.lock().unwrap().remove(id);
    HELD.lock().unwrap().remove(id);
}

/// Keep session `id`'s limit in force until `lift_limit`, however long a loaded machine takes
/// (the limit's reset is on the real clock; a test's app clock is its own, so on a slow machine
/// the real reset could pass before the test got to the message it sends into the limit).
pub fn hold_limit(id: &str) {
    HELD.lock().unwrap().insert(id.to_string());
}

/// The messages the mock remembers in session `id`, oldest first.
pub fn remembered(id: &str) -> Vec<String> {
    HISTORY
        .lock()
        .unwrap()
        .get(id)
        .map(|h| h.iter().map(|(_, m)| m.clone()).collect())
        .unwrap_or_default()
}

/// The mark of the last turn in session `id` (see `crate::session_tail`).
pub fn last_mark(id: &str) -> Option<String> {
    HISTORY
        .lock()
        .unwrap()
        .get(id)?
        .last()
        .map(|(mark, _)| mark.clone())
}

/// A message that came with a recap of the conversation: the messages the recap holds, and the
/// message itself.
fn split_recap(text: &str) -> (Vec<String>, &str) {
    let Some((head, message)) = text.split_once("</recap>") else {
        return (vec![], text);
    };
    let recap = head.split_once("<recap>").map_or("", |(_, r)| r);
    let said = recap
        .split("\n\n")
        .filter_map(|e| e.trim().strip_prefix("User: "))
        .map(|e| e.trim().to_string())
        .collect();
    (said, message.trim_start())
}

/// The mock shows up in pickers when `TREK_MOCK_AGENT=1`.
pub fn enabled() -> bool {
    std::env::var("TREK_MOCK_AGENT").is_ok_and(|v| v == "1")
}

/// Pace in thousandths: 1000 plays at demo speed, 0 plays the script without delays.
static PACE: AtomicU32 = AtomicU32::new(1000);

/// Scale the script's built-in delays (`1.0` = demo speed, `0.0` = none). Durations written in
/// the prompt (`mock:long 30s`) are kept as written.
pub fn set_pace(pace: f32) {
    PACE.store((pace.max(0.) * 1000.) as u32, Ordering::Relaxed);
}

/// What `mock:simcheck` reads from the simulator: the top of the Threads screen of Trek's
/// iPhone app in its demo mode, as `sim_elements` outlines a screen.
const SIM_CHECK_OUTLINE: &str = "heading \"Threads\" [ref=e2]\nheading \"Needs you, 7\" [ref=e3]\nbutton \"Set up the release pipeline, Question\" [ref=e4]\nbutton \"Fix the flaky session refresh test, Approval\" [ref=e6]\nbutton \"Show 3 more\" [ref=e8]\nbutton \"New thread\" [ref=e14]";

/// What `mock:simcheck` answers: that same screen, in words.
const SIM_CHECK: &str = "Trek builds and runs on the iPhone 17e simulator. The Threads screen opens with **Needs you** at the top: 7 threads, each with why it waits (a question, then approvals) and its project. Pinned and Active follow below.";

/// What `xcodebuild test` prints for `mock:simtest`.
const SIM_TEST_OUTPUT: &str = "Testing started
Test Suite 'All tests' started at 2026-10-26 20:48:10.253.
Test Case '-[SampleTests.MathTests testAdds]' started.
Test Case '-[SampleTests.MathTests testAdds]' passed (1.503 seconds).
Test Case '-[SampleTests.MathTests testAddsNegatives]' started.
Test Case '-[SampleTests.MathTests testAddsNegatives]' passed (1.507 seconds).
Test Case '-[SampleTests.MathTests testFailsOnPurpose]' started.
/tmp/Sample/Tests/SampleTests.swift:7: error: -[SampleTests.MathTests testFailsOnPurpose] : XCTAssertEqual failed: (\"2\") is not equal to (\"3\") - deliberate failure
Test Case '-[SampleTests.MathTests testFailsOnPurpose]' failed (1.872 seconds).
Test Case '-[SampleTests.SlowTests testSkips]' started.
Test Case '-[SampleTests.SlowTests testSkips]' skipped (0.013 seconds).
Test Case '-[SampleTests.SlowTests testWaitsABit]' started.
Test Case '-[SampleTests.SlowTests testWaitsABit]' passed (2.001 seconds).
\t Executed 5 tests, with 1 test skipped and 1 failure (0 unexpected) in 6.896 (6.906) seconds
** TEST FAILED **";

fn paced(ms: u64) -> Duration {
    Duration::from_millis(ms * PACE.load(Ordering::Relaxed) as u64 / 1000)
}

const WINDOW: u64 = 200_000;

#[derive(Debug, Clone, PartialEq)]
enum Script {
    Answer,
    /// A tutor's turn in a study session (Trek's study guide), with the guide's own card.
    Study(Tutor),
    Tools,
    Agents(Option<Duration>),
    /// A finished sub-agent of its own woken again by a message, beside a fresh one.
    Resume(Option<Duration>),
    /// A sub-agent of its own that the turn waits on, working for a while.
    Task(Duration),
    Permission,
    Questions,
    Plan,
    Long(Duration),
    Stream(Duration),
    /// A long answer with every kind of block, for reviewing how answers read.
    Prose,
    /// `mock:say <text>`: answers with the text, `\n` as a line break (a bot's `Remember:` line,
    /// a lead's `@Name` parts).
    Say(String),
    /// `mock:scene <file>`: the turn written in that file.
    Scene(String),
    /// Hand each of these bots a task through Trek (`staff_send`).
    Staff(Vec<(String, String)>),
    /// An answer in TeX math, inline and display (`mock:math`); `stream`: at reading pace.
    Math {
        slow: bool,
    },
    /// An answer with native visualization blocks: the showcase, or one `type`'s example.
    Visualization(Option<&'static str>),
    /// `Visualization`, slowly: the block arrives over a few seconds.
    VisualizationStream(Option<&'static str>),
    /// An answer whose visualization block closes invalid.
    VisualizationInvalid,
    /// An answer with two interactive artifacts; `stream`: slowly.
    Interactive {
        stream: bool,
    },
    /// An answer whose page tries every way out of its sandbox, and a video from the web
    /// (`outbound`); `popups`: it also asks for windows with no click.
    Outbound {
        popups: bool,
    },
    /// An answer with a live page in it (`PAGE`); `stream`: slowly.
    Page {
        stream: bool,
    },
    Explore(Duration),
    /// `n` rounds of work at once, for a long transcript.
    History(u32),
    Error,
    /// A command stopped by Codex's Windows sandbox before its one-time setup, and the notice.
    Sandbox,
    /// Add a note to a file in the session's folder: `NOTES.md`, or the file named after it.
    Write(Option<String>),
    /// Write a small Trek plugin into the plugins folder (`mock:plugin`).
    Plugin,
    /// Write a look as a Trek plugin, turn it on and ask for it (`mock:look`): what
    /// "a Trek look called Dusk" comes to when an agent follows the trek-theme skill.
    Look,
    /// A computer-use call refused for want of Accessibility, as trek-mcp refuses one
    /// (`mock:computer-refused`): Trek asks for computer use's permissions.
    ComputerRefused,
    /// A command refused a protected folder by macOS (`mock:protected`): Trek offers Full Disk
    /// Access.
    Protected,
    /// `gh run watch <id>` run for real, as an agent's command call (Trek's run card).
    WatchRun(String),
    /// `gh pr checks <n>` run for real (a read), as an agent's command call (the PR's card).
    Checks(String),
    /// Edit lines of a file in place, as Trek's ⌘K inline edit asks (`trek_core::inline_edit`).
    InlineEdit {
        path: String,
        lines: (u32, u32),
    },
    Recall,
    /// Search the thread's transcript through Trek (`transcript_search`) and say what it found.
    Transcript(String),
    /// Say what Trek told the session (`SessionConfig::instructions`).
    Told,
    /// List the MCP servers the session was given (`SessionConfig::mcp_servers`).
    Mcp,
    /// Design in Paper as an agent would through Paper's MCP server: its calls and what Paper
    /// answers them with, though nothing is called (`mock:paper`).
    Paper,
    /// Use the computer in the background, as far as Trek can tell (`mock:background`).
    Background,
    /// Watch a test clip with Trek's `watch_video`, and link it (`mock:video`).
    Video,
    /// List the open windows through the session's `trek-computer` server (`mock:computer`).
    Computer,
    /// Use Trek's browser tools on a test site, checking each step (`mock:browser`).
    Browser,
    /// Run an iOS app's tests on a simulator in a shell, one failing (`mock:simtest`).
    SimTest,
    /// Build an iOS app and check a screen of it with Trek's simulator tools (`mock:simcheck`).
    SimCheck,
    Limit(Duration),
    /// A 5-hour window nearly used up partway through, resetting after a while (`mock:nearlimit`).
    NearLimit(Duration),
    /// Work on for a while, taking no notice of Stop (`mock:deaf`).
    Deaf(Duration),
    /// A real command that runs until Stop, through Trek's own executor (`mock:hold`).
    Hold,
    /// Work through a list of steps, each for so long (`mock:steps`).
    Steps(Duration),
    /// Wait on something for a while, in the turn's foreground (`mock:wait`); `stuck`: it can't
    /// make way for a message.
    Wait {
        duration: Duration,
        stuck: bool,
    },
    /// Start a sub-agent through Trek's orchestration tools: waiting for its answer, or not.
    Delegate {
        wait: bool,
    },
    /// Start two sub-agents on the same task, and end the turn.
    Pair,
    /// Start a thread of the user's own through Trek (`start_thread`): in a worktree of its own,
    /// or not; waiting for its answer (`read_thread`), or not.
    StartThread {
        worktree: bool,
        wait: bool,
        /// On another computer paired with Trek (`start_thread`'s `machine`).
        machine: bool,
    },
    /// Say how the first thread it has listed stands (`thread_status`).
    ThreadStatus,
    /// Send the thread it started last a message through Trek (`send_to_thread`).
    Tell,
    /// Hand the work to a fresh thread through Trek (`handoff`).
    Handoff,
    /// Leave a dev server running in the background, for a while or until stopped.
    Server(Option<Duration>),
    /// Leave a test watcher running that reports a failure after a while.
    Watch(Duration),
    /// Leave a dev server and a test watcher running (one that catches nothing for a day).
    Dev,
    /// A turn on a real model with a real price: billed per token, or on a plan.
    Cost {
        plan: bool,
    },
    /// Trek woke it with what a sub-agent came back with.
    Wake,
    /// Asked to restate the request in its own words, and stop.
    Restate,
    /// A design arena: candidates, then a judge, through Trek's orchestration tools.
    Arena,
    /// A design package for an arena.
    Design,
    /// Scores for an arena's designs.
    Judge,
    /// Build the project's verification skill (Trek's `create-verification-skill` guide).
    SetupVerification,
    /// Bring it up to date (`maintain-verification-skill`).
    MaintainVerification,
    /// Change a file, then run the verification CLI Trek named; `broken`: a change it fails on.
    Verify {
        broken: bool,
    },
    /// `/compact`: fold the conversation, and report a smaller context window.
    Compact,
}

impl Script {
    /// The script a prompt asks for. `plan` is the session's plan mode: every turn ends in a plan.
    fn parse(text: &str, plan: bool) -> Script {
        // Before any keyword: a sub-agent's answer may mention "error" or "plan".
        if trek_core::orchestrate::is_wake(text) {
            return Script::Wake;
        }
        // What Trek added to a message decides, before the words in it.
        if trek_core::restate::split_restate(trek_core::orchestrate::split_consult(text).0).1 {
            return Script::Restate;
        }
        if trek_core::orchestrate::split_consult(text)
            .1
            .is_some_and(|c| c.style == trek_core::orchestrate::Style::Arena)
        {
            return Script::Arena;
        }
        if let Some((path, lines)) = trek_core::inline_edit::parse(text) {
            return Script::InlineEdit { path, lines };
        }
        if text.contains(trek_core::skills::CREATE_VERIFICATION) {
            return Script::SetupVerification;
        }
        if text.contains(trek_core::skills::MAINTAIN_VERIFICATION) {
            return Script::MaintainVerification;
        }
        // A study session's first message, or a card's answer in one: a tutor's turn, before the
        // words in it (the guide's path and the learner's topic are full of them).
        if let Some(tutor) = Tutor::of(text) {
            return Script::Study(tutor);
        }
        // A message for the thread it started, whatever that message has its agent do.
        if text.trim_start().starts_with("mock:tell") {
            return Script::Tell;
        }
        // Tasks for other bots, before the words in them.
        if let Some((_, tasks)) = text.split_once("mock:staff ") {
            return Script::Staff(
                // Muse's have a mark on the line after them.
                tasks
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .split(" | ")
                    .filter_map(|t| t.split_once('='))
                    .map(|(to, task)| (to.trim().to_string(), task.trim().to_string()))
                    .collect(),
            );
        }
        // Words to answer with, wherever they are in the message (a bot's first message has who
        // it is before them, and Muse's has marks around it).
        if let Some(file) = text
            .split_once("mock:scene ")
            .and_then(|(_, rest)| rest.split_whitespace().next())
        {
            return Script::Scene(file.to_string());
        }
        let muses = trek_core::bots::muse_control::said_by_muse(text);
        if let Some((_, said)) = muses.as_deref().unwrap_or(text).split_once("mock:say ") {
            return Script::Say(said.trim().replace("\\n", "\n"));
        }
        // The agent's own command (Trek sends it through as the user typed it).
        if text.trim() == "/compact" {
            return Script::Compact;
        }
        // As written (a file name keeps its case), and lowercased for the keywords.
        let raw: Vec<&str> = text
            .split_whitespace()
            .map(|w| {
                w.trim_matches(|c: char| {
                    !c.is_alphanumeric() && c != ':' && c != '-' && c != '.' && c != '_' && c != '/'
                })
            })
            .collect();
        let words: Vec<String> = text
            .split_whitespace()
            .map(|w| {
                w.trim_matches(|c: char| !c.is_alphanumeric() && c != ':' && c != '-')
                    .to_lowercase()
            })
            .collect();
        let duration_after = |i: usize| words.get(i + 1).and_then(|w| parse_duration(w));
        let by_itself = text.contains(trek_core::bots::events::STARTED);
        let found = words.iter().enumerate().find_map(|(i, w)| {
            // What started a bot by itself may well be an "error", and it's only told of it.
            let key = match w.strip_prefix("mock:") {
                Some(key) => key,
                None if by_itself => return None,
                None => w,
            };
            Some(match key {
                // Bare "long" and "stream" are too common to start a 30-second turn.
                "long" if w.starts_with("mock:") => {
                    Script::Long(duration_after(i).unwrap_or(Duration::from_secs(30)))
                }
                "stream" if w.starts_with("mock:") => {
                    Script::Stream(duration_after(i).unwrap_or(Duration::from_secs(30)))
                }
                "prose" if w.starts_with("mock:") => Script::Prose,
                "math" if w.starts_with("mock:") => Script::Math {
                    slow: words.get(i + 1).is_some_and(|w| w == "stream"),
                },
                "visualization" if w.starts_with("mock:") => {
                    let kind = |j: usize| {
                        words
                            .get(j)
                            .and_then(|t| VIZ_GALLERY.iter().find(|(kind, _)| *kind == t.as_str()))
                            .map(|(kind, _)| *kind)
                    };
                    match words.get(i + 1).map(String::as_str) {
                        Some("stream") => Script::VisualizationStream(kind(i + 2)),
                        Some("invalid") => Script::VisualizationInvalid,
                        _ => Script::Visualization(kind(i + 1)),
                    }
                }
                "interactive" if w.starts_with("mock:") => Script::Interactive {
                    stream: words.get(i + 1).is_some_and(|w| w == "stream"),
                },
                "outbound" if w.starts_with("mock:") => Script::Outbound {
                    popups: words.get(i + 1).is_some_and(|w| w == "popups"),
                },
                "page" if w.starts_with("mock:") => Script::Page {
                    stream: words.get(i + 1).is_some_and(|w| w == "stream"),
                },
                "explore" if w.starts_with("mock:") => {
                    Script::Explore(duration_after(i).unwrap_or(Duration::from_secs(30)))
                }
                "history" if w.starts_with("mock:") => Script::History(
                    words
                        .get(i + 1)
                        .and_then(|n| n.parse().ok())
                        .unwrap_or(100)
                        .clamp(1, MAX_HISTORY),
                ),
                // Only a run id goes on its command line.
                "watch-run" if w.starts_with("mock:") => match words.get(i + 1) {
                    Some(id) if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => {
                        Script::WatchRun(id.clone())
                    }
                    _ => return None,
                },
                "checks" if w.starts_with("mock:") => match words.get(i + 1) {
                    Some(n) if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) => {
                        Script::Checks(n.clone())
                    }
                    _ => return None,
                },
                // A plugin written into Trek's plugins folder, as the trek-plugin skill has an agent
                // do it: only by its full name.
                "plugin" if w.starts_with("mock:") => Script::Plugin,
                "look" if w.starts_with("mock:") => Script::Look,
                "computer-refused" if w.starts_with("mock:") => Script::ComputerRefused,
                "protected" if w.starts_with("mock:") => Script::Protected,
                // The one script that changes files: only when asked for by its full name.
                "write" if w.starts_with("mock:") => Script::Write(
                    raw.get(i + 1)
                        .map(|n| n.trim_end_matches('.'))
                        .filter(|n| n.contains('.') && in_folder(n))
                        .map(str::to_string),
                ),
                "limit" if w.starts_with("mock:") => {
                    Script::Limit(duration_after(i).unwrap_or(Duration::from_secs(5)))
                }
                "nearlimit" if w.starts_with("mock:") => {
                    Script::NearLimit(duration_after(i).unwrap_or(Duration::from_secs(60)))
                }
                "deaf" if w.starts_with("mock:") => {
                    Script::Deaf(duration_after(i).unwrap_or(Duration::from_secs(60)))
                }
                "hold" if w.starts_with("mock:") => Script::Hold,
                "steps" if w.starts_with("mock:") => {
                    Script::Steps(duration_after(i).unwrap_or(Duration::from_secs(3)))
                }
                "wait" if w.starts_with("mock:") => Script::Wait {
                    duration: duration_after(i).unwrap_or(Duration::from_secs(300)),
                    stuck: words.iter().any(|w| w == "stuck"),
                },
                "consult" if w.starts_with("mock:") => Script::Delegate { wait: true },
                "delegate" if w.starts_with("mock:") => Script::Delegate { wait: false },
                "pair" if w.starts_with("mock:") => Script::Pair,
                "start-thread" if w.starts_with("mock:") => Script::StartThread {
                    worktree: false,
                    wait: false,
                    machine: false,
                },
                "start-worktree-thread" if w.starts_with("mock:") => Script::StartThread {
                    worktree: true,
                    wait: false,
                    machine: false,
                },
                "start-thread-wait" if w.starts_with("mock:") => Script::StartThread {
                    worktree: false,
                    wait: true,
                    machine: false,
                },
                "start-machine-thread" if w.starts_with("mock:") => Script::StartThread {
                    worktree: false,
                    wait: false,
                    machine: true,
                },
                "start-machine-thread-wait" if w.starts_with("mock:") => Script::StartThread {
                    worktree: false,
                    wait: true,
                    machine: true,
                },
                "thread-status" if w.starts_with("mock:") => Script::ThreadStatus,
                "tell" if w.starts_with("mock:") => Script::Tell,
                "handoff" if w.starts_with("mock:") => Script::Handoff,
                "task" if w.starts_with("mock:") => {
                    Script::Task(duration_after(i).unwrap_or(Duration::from_secs(6)))
                }
                "server" if w.starts_with("mock:") => Script::Server(duration_after(i)),
                "watch" if w.starts_with("mock:") => {
                    Script::Watch(duration_after(i).unwrap_or(Duration::from_secs(3)))
                }
                "dev" if w.starts_with("mock:") => Script::Dev,
                "cost" if w.starts_with("mock:") => Script::Cost {
                    plan: words.get(i + 1).is_some_and(|w| w == "plan"),
                },
                "verify" if w.starts_with("mock:") => Script::Verify {
                    broken: words.get(i + 1).is_some_and(|w| w == "broken"),
                },
                "design" if w.starts_with("mock:") => Script::Design,
                "judge" if w.starts_with("mock:") => Script::Judge,
                "error" => Script::Error,
                "sandbox" if w.starts_with("mock:") => Script::Sandbox,
                "permission" => Script::Permission,
                "question" | "questions" => Script::Questions,
                "plan" => Script::Plan,
                "agents" | "subagents" | "sub-agents" => Script::Agents(duration_after(i)),
                "resume" | "resumed" => Script::Resume(duration_after(i)),
                "tools" => Script::Tools,
                "recall" => Script::Recall,
                "transcript" if w.starts_with("mock:") => {
                    Script::Transcript(raw[i + 1..].join(" "))
                }
                "told" if w.starts_with("mock:") => Script::Told,
                "mcp" if w.starts_with("mock:") => Script::Mcp,
                "paper" if w.starts_with("mock:") => Script::Paper,
                "background" if w.starts_with("mock:") => Script::Background,
                "video" if w.starts_with("mock:") => Script::Video,
                "computer" if w.starts_with("mock:") => Script::Computer,
                "browser" if w.starts_with("mock:") => Script::Browser,
                "simtest" if w.starts_with("mock:") => Script::SimTest,
                "simcheck" if w.starts_with("mock:") => Script::SimCheck,
                "simulator" => Script::SimCheck,
                _ => return None,
            })
        });
        match found {
            Some(s) => s,
            None if plan => Script::Plan,
            None => Script::Answer,
        }
    }
}

/// The verification CLI the mock writes into the skill it sets up, in `scripts/`: a shell script on
/// the Mac, a batch file on Windows (no execute bit there: a program is a file with a program's
/// extension).
const VERIFY_CLI: &str = if cfg!(windows) { "app.cmd" } else { "app" };

/// What it does: `check` fails while `src/notes.rs` has a `todo!()` in it, and prints JSON.
#[cfg(unix)]
const VERIFY_CLI_SCRIPT: &str = "#!/bin/sh\n# The app's verification CLI.\ncase \"$1\" in\n  check)\n    if grep -qs 'todo!()' src/notes.rs; then echo '{\"ok\":false,\"checks\":[\"build\",\"launch\"],\"error\":\"The smoke run failed: loading notes panics (src/notes.rs has a todo!())\"}'; exit 1; fi\n    echo '{\"ok\":true,\"checks\":[\"build\",\"launch\",\"smoke\"]}' ;;\n  --help|\"\") echo 'app <check|open|screenshot> [--json] [--dry-run]' ;;\n  *) echo \"{\\\"ok\\\":false,\\\"error\\\":\\\"No command $1: see app --help\\\"}\"; exit 2 ;;\nesac\n";
#[cfg(windows)]
const VERIFY_CLI_SCRIPT: &str = "@echo off\r\nrem The app's verification CLI.\r\nif \"%~1\"==\"check\" goto check\r\nif \"%~1\"==\"--help\" goto help\r\nif \"%~1\"==\"\" goto help\r\necho {\"ok\":false,\"error\":\"No command %~1: see app --help\"}\r\nexit /b 2\r\n:help\r\necho app ^<check^|open^|screenshot^> [--json] [--dry-run]\r\nexit /b 0\r\n:check\r\nfindstr /c:\"todo!()\" src\\notes.rs >nul 2>nul\r\nif not errorlevel 1 goto broken\r\necho {\"ok\":true,\"checks\":[\"build\",\"launch\",\"smoke\"]}\r\nexit /b 0\r\n:broken\r\necho {\"ok\":false,\"checks\":[\"build\",\"launch\"],\"error\":\"The smoke run failed: loading notes panics (src/notes.rs has a todo!())\"}\r\nexit /b 1\r\n";

/// A CLI (`./.agents/…/app.cmd check`, or a full path) as the mock types it into its shell: on
/// Windows with the program's path in backslashes (`.\.agents\…\app.cmd`), as a PowerShell or
/// cmd.exe user writes it (cmd.exe can't run `./x`), so Trek reads Windows' commands too.
fn typed(cli: &str) -> String {
    if !cfg!(windows) {
        return cli.to_string();
    }
    match cli.split_once(' ') {
        Some((program, rest)) => format!("{} {rest}", program.replace('/', "\\")),
        None => cli.replace('/', "\\"),
    }
}

/// `path` is relative and stays in the session's folder: no `..`, not absolute.
fn in_folder(path: &str) -> bool {
    // No root or drive either: `/etc/hosts` and `C:x` both leave the folder on Windows.
    !path.contains("..")
        && std::path::Path::new(path).components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
        && !path.starts_with('~')
}

/// What follows the first of `keys` found in `text` (in any case), when there's something.
fn after_keyword<'a>(text: &'a str, keys: &[&str]) -> Option<&'a str> {
    // ASCII lowercase keeps byte offsets, so a match points into `text` too.
    let lower = text.to_ascii_lowercase();
    keys.iter()
        .find_map(|k| lower.find(k).map(|at| text[at + k.len()..].trim()))
        .filter(|t| !t.is_empty())
}

/// The title a thread gets after its first turn: the mock names it after its script instead of
/// asking a model.
pub fn title(request: &str) -> String {
    match Script::parse(request, false) {
        Script::Answer => "How the app starts",
        Script::Study(_) => "Study the transformer",
        Script::Tools => "Add a verbose flag",
        Script::Agents(_) => "Scout the routes and error handling",
        Script::Resume(_) => "Another round of the launch video",
        Script::Task(_) => "Survey the test suite",
        Script::Permission => "Apply the schema migrations",
        Script::Questions => "Choose a database",
        Script::Plan => "Require a session on every route",
        Script::Long(_) => "Run the full test suite",
        Script::Stream(_) => "Walk through the codebase",
        Script::Prose => "Tour the startup code",
        Script::Say(_) => "Say something",
        Script::Scene(_) => "Play a scene",
        Script::Staff(_) => "Share out the work",
        Script::Math { .. } => "Work out the posterior",
        Script::Visualization(_)
        | Script::VisualizationStream(_)
        | Script::VisualizationInvalid => "Compare release health dashboards",
        Script::Interactive { .. } => "Plan the artifact rollout",
        Script::Outbound { .. } => "Check what a page can reach",
        Script::Page { .. } => "Check the monitor arm fits",
        Script::Explore(_) => "Animate the title as it appears",
        Script::History(_) => "Harden the request parser",
        Script::Error => "Fix the failing build",
        Script::Sandbox => "Run the tests",
        Script::Write(_) => "Add a note",
        Script::Plugin => "Make a trail notes plugin",
        Script::Look => "Make a Trek look called Dusk",
        Script::ComputerRefused => "Check the app's settings window",
        Script::Protected => "Tidy the notes in Documents",
        Script::WatchRun(_) => "Watch the CI run",
        Script::Checks(_) => "Check the pull request",
        Script::InlineEdit { .. } => "Edit the selection",
        Script::Compact => "Compacted the conversation",
        Script::Recall => "What was said",
        Script::Transcript(_) => "Search the transcript",
        Script::Told => "What Trek said",
        Script::Mcp => "List the MCP servers",
        Script::Paper => "Design a hello frame in Paper",
        Script::Background => "Check the page in the background",
        Script::Video => "Watch the demo clip",
        Script::Computer => "List the open windows",
        Script::Browser => "Check the sign-up form in the browser",
        Script::SimTest => "Run the iOS tests",
        Script::SimCheck => "Check the Threads screen",
        Script::Limit(_) | Script::NearLimit(_) => "Refactor the parser",
        Script::Deaf(_) => "Run the long migration",
        Script::Hold => "Keep a program running",
        Script::Steps(_) => "Show the moon phase beside each day",
        Script::Wait { .. } => "Watch the checks",
        Script::Delegate { .. } => "Get a second opinion",
        Script::Pair => "Get two opinions",
        Script::StartThread { .. } => "Split off the test work",
        Script::ThreadStatus => "Check on the test work",
        Script::Tell => "Steer the test work",
        Script::Handoff => "Refactor the request parser",
        Script::Server(_) => "Start the dev server",
        Script::Watch(_) => "Watch the tests",
        Script::Dev => "Run the app while we work",
        Script::Cost { .. } => "Price the API calls",
        Script::Wake => "A sub-agent reported back",
        Script::Restate => "Say it back first",
        Script::Arena | Script::Design | Script::Judge => "Design the rate limiter",
        Script::SetupVerification => "Set up verification",
        Script::MaintainVerification => "Maintain verification",
        Script::Verify { .. } => "Verify the change",
    }
    .into()
}

/// A tutor's turn, as Trek's study guide has it, for each kind of session: Learn opens with a probe
/// question and answers a card with the plan (a `trek-plan` block) and the first step's
/// prediction; Practice sets a problem with its model solution; a Quiz asks keyed questions one
/// at a time; Solve plans its steps and checks the first; Research outlines and cites; Read cites
/// the learner's document by page; Book proposes its chapters; Lesson writes a script and links
/// the video. It asks as the guide says to, in `trek-study` blocks that Trek draws as the question
/// card, so what the mock shows is what a real tutor would.
#[derive(Debug, Clone, PartialEq)]
enum Tutor {
    /// The session's first message, of its kind.
    Start(trek_core::study::Kind),
    /// What a card sent (its first line starts with the card's label).
    Answer,
    /// What a quiz's card sent: the next question.
    Quizzed,
}

impl Tutor {
    fn of(text: &str) -> Option<Tutor> {
        if let Some(rest) = text.strip_prefix("Study session (") {
            let kind = rest
                .split_once(')')
                .and_then(|(k, _)| trek_core::study::Kind::from_key(k))
                .unwrap_or_default();
            return Some(Tutor::Start(kind));
        }
        let sent = trek_core::study::submission(text)?;
        Some(if sent.head.starts_with("Quiz") {
            Tutor::Quizzed
        } else {
            Tutor::Answer
        })
    }

    fn reply(&self) -> String {
        use trek_core::study::Kind;
        let card = |data: &str| format!("\n\n```{}\n{data}\n```", trek_core::study::FENCE);
        let plan = |data: &str| format!("\n\n```{}\n{data}\n```", trek_core::study::plan::FENCE);
        match self {
            Tutor::Start(Kind::Learn) => format!(
                "Before we plan anything, let's find the edge of what you already know. A few quick \
                 questions: answer from what you'd say now, and \"I don't know\" is a useful answer \
                 here.{}",
                card(STUDY_PROBE)
            ),
            Tutor::Start(Kind::Practice) => format!(
                "One problem at a time, and none of them will say which idea it needs. Send your \
                 working as you go; ask for a hint whenever you're stuck.{}",
                card(STUDY_PROBLEM)
            ),
            Tutor::Start(Kind::Quiz) => format!(
                "Five questions on self-attention, one at a time. Each choice is marked as you \
                 answer; I'll go through what you missed at the end.{}",
                card(STUDY_QUIZ_1)
            ),
            Tutor::Quizzed => format!("Noted. Next one.{}", card(STUDY_QUIZ_2)),
            Tutor::Start(Kind::Solve) => format!(
                "Here's how I'll work it: three steps, each ending in what it established.{}\n\n\
                 **S1 · Scores.** The query's dot products with the three keys are $2$, $0$ and \
                 $-1$. Result: the scores are $(2, 0, -1)$.\n\nBefore S2, check you'd get the same:{}",
                plan(STUDY_SOLVE_PLAN),
                card(STUDY_SOLVE_CHECK)
            ),
            Tutor::Start(Kind::Research) => STUDY_RESEARCH.to_string(),
            Tutor::Start(Kind::Read) => STUDY_READ.to_string(),
            Tutor::Start(Kind::Book) => format!(
                "A short book in four chapters, each with a quiz and a demo to play with. Tell me \
                 what to change; once it's settled I'll write chapter 1.{}\n\nIt'll be ready to \
                 read in Study › Books.",
                plan(STUDY_BOOK_PLAN)
            ),
            Tutor::Start(Kind::Lesson) => STUDY_LESSON.to_string(),
            Tutor::Answer => format!(
                "That's it: softmax makes every weight positive and each row sum to 1, so a query's \
                 output is a weighted average of the values.\n\nHere's the shortest path from what \
                 you hold to a full attention layer. Tell me if you'd change it; otherwise we start \
                 with step 1.{}\n\n1. **Dot products as \
                 similarity**: why $q \\cdot k$ scores how well a key matches.\n2. **Scaling by \
                 $\\sqrt{{d}}$**: keeping the softmax out of its flat ends.\n3. **Weighted sum of \
                 values**: what the weights are for.\n4. **Several heads**: the same move on \
                 slices.\n\nStep 1, before I explain anything:{}",
                plan(STUDY_PLAN),
                card(STUDY_PREDICT)
            ),
        }
    }
}

const STUDY_PROBE: &str = r#"{"kind": "question", "step": "", "prompt": "Softmax is applied to each row of the score matrix $S$. What does that guarantee about one query's attention weights $w$?", "options": ["They are all positive and sum to 1, $\\sum_j w_j = 1$", "They are orthogonal to each other", "They have unit length, $\\lVert w \\rVert = 1$", "They are the same for every query"], "targets": []}"#;

const STUDY_PROBLEM: &str = r#"{"kind": "problem", "step": "", "prompt": "A query scores $2$, $0$ and $-1$ against three keys. Without a calculator, roughly what share of its attention goes to the first key, and why?", "options": [], "targets": ["c2"], "solution": "The weights are $e^2$, $e^0$ and $e^{-1}$ over their sum: about $7.4$, $1$ and $0.37$, so the first key gets $7.4 / 8.8 \\approx 84\\%$."}"#;

const STUDY_PREDICT: &str = r#"{"kind": "predict", "step": "Step 1 of 4 · Dot products as similarity", "prompt": "Two keys point the same way as a query, but one is twice as long. Which gets the higher score, and what does that suggest about using $q \\cdot k$ as similarity?", "options": [], "targets": []}"#;

const STUDY_PLAN: &str = r#"{"goal": "self-attention", "known": [{"id": "k1", "label": "Softmax over a row"}], "steps": [{"id": "s1", "label": "Dot products as similarity", "needs": []}, {"id": "s2", "label": "Scaling by √d", "needs": ["s1"]}, {"id": "s3", "label": "Weighted sum of values", "needs": ["s2", "k1"]}, {"id": "s4", "label": "Several heads", "needs": ["s3"]}]}"#;

const STUDY_QUIZ_1: &str = r#"{"kind": "quiz", "step": "Question 1 of 5", "type": "choice", "difficulty": "medium", "prompt": "Why are attention scores divided by $\\sqrt{d_k}$?", "options": ["To keep the softmax out of its flat ends as $d_k$ grows", "To make the weights sum to 1", "To stop keys and queries being compared across heads", "To make the values unit length"], "answer": "A", "explanation": "Dot products of random vectors grow like $\\sqrt{d_k}$; unscaled, the softmax saturates and its gradients vanish. Summing to 1 is softmax's doing, not the scale's.", "targets": []}"#;

const STUDY_QUIZ_2: &str = r#"{"kind": "quiz", "step": "Question 2 of 5", "type": "truefalse", "difficulty": "easy", "prompt": "Each output row of self-attention is a weighted average of the value vectors.", "answer": true, "explanation": "The weights are a softmax row: positive and summing to 1, so the output is a weighted average of the rows of $V$.", "targets": []}"#;

const STUDY_SOLVE_PLAN: &str = r#"{"goal": "The first key's share of attention", "steps": [{"id": "S1", "label": "Scores", "needs": []}, {"id": "S2", "label": "Exponentials", "needs": ["S1"]}, {"id": "S3", "label": "Normalise", "needs": ["S2"]}]}"#;

const STUDY_SOLVE_CHECK: &str = r#"{"kind": "check", "step": "Step 2 of 3 · Exponentials", "prompt": "Roughly what is $e^2$?", "options": ["About 2.7", "About 7.4", "About 20", "About 4"], "answer": "B", "explanation": "$e \\approx 2.72$, and $2.72^2 \\approx 7.4$.", "targets": []}"#;

const STUDY_BOOK_PLAN: &str = r#"{"goal": "Attention, from scratch", "steps": [{"id": "ch1", "label": "Vectors as meanings", "needs": []}, {"id": "ch2", "label": "Similarity and softmax", "needs": ["ch1"]}, {"id": "ch3", "label": "One attention head", "needs": ["ch2"]}, {"id": "ch4", "label": "Heads, layers and the transformer", "needs": ["ch3"]}]}"#;

const STUDY_RESEARCH: &str = "Here's the outline I'd research. Change, drop or add a part and I'll go \
from there.\n\n\
1. **Why scale at all**: what goes wrong with unscaled scores.\n\
2. **What else people tried**: temperature, normalising queries and keys.\n\
3. **What's settled and what isn't**.\n\n\
A first pass on part 1: scaled dot-product attention divides the scores by $\\sqrt{d_k}$ so that, \
as the dimension grows, the softmax doesn't saturate and its gradients don't vanish [1]. Later \
work normalises queries and keys instead, which keeps the same benefit with a learned scale [2]. \
I found nothing that measures how much the choice matters below 64 dimensions: that part of the \
question isn't covered yet.\n\n\
**References**\n\n\
1. [Vaswani et al., *Attention Is All You Need*, 2017](https://arxiv.org/abs/1706.03762)\n\
2. [Henry et al., *Query-Key Normalization for Transformers*, 2020](https://arxiv.org/abs/2010.04245)";

const STUDY_READ: &str = "I've read the first two pages of your paper. It starts from a problem \
with recurrent models: they work through a sentence one position at a time, so they can't be \
run in parallel across it [p. 1](sources/attention/attention-is-all-you-need.pdf#page=1). Its \
answer is a model built on attention alone \
[p. 2](sources/attention/attention-is-all-you-need.pdf#page=2).\n\n\
What do you want from it: the main idea, a section explained, or a quiz on a page?";

const STUDY_LESSON: &str = "Here's the lesson's script, about ninety seconds:\n\n\
1. A query asks a question; every key offers an answer.\n\
2. The dot product scores how well each key matches.\n\
3. Softmax turns the scores into shares that add up to one.\n\
4. The output is the values, mixed in those shares.\n\n\
The video, narrated:\n\n\
[Self-attention in ninety seconds](media/self-attention.mp4)\n\n\
Watch it, then tell me which step you'd like slower.";

/// The longest duration a prompt can ask for.
const MAX_DURATION: Duration = Duration::from_secs(24 * 60 * 60);

/// `500ms`, `30s`, `2m`, at most a day.
fn parse_duration(s: &str) -> Option<Duration> {
    let (num, unit) = s
        .find(|c: char| !c.is_ascii_digit())
        .map(|i| s.split_at(i))?;
    let n: u64 = num.parse().ok()?;
    let d = match unit {
        "ms" => Duration::from_millis(n),
        "s" => Duration::from_secs(n),
        "m" => Duration::from_secs(n.saturating_mul(60)),
        _ => return None,
    };
    Some(d.min(MAX_DURATION))
}

/// Why a turn stopped early.
enum Stop {
    Interrupted,
    /// Shut down, or Trek stopped listening.
    Closed,
}

type Step<T = ()> = std::result::Result<T, Stop>;

/// What the user said to a pending request.
enum Reply {
    Decision(Decision),
    Answers(Vec<(String, String)>),
}

struct Session {
    /// Whose it is (`SessionConfig::bot`).
    bot: Option<crate::BotSession>,
    /// The session's folder (`mock:write` writes there).
    cwd: std::path::PathBuf,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<AgentEvent>,
    hand_holding: HandHolding,
    plan: bool,
    /// "Always allow" was chosen for commands this session.
    commands_allowed: bool,
    context: u64,
    next_id: u64,
    /// Prompts sent while a turn ran; the turn acknowledges them at its next step.
    steer: Vec<String>,
    /// Told to let them be read: by moving the step out of the way, or by stopping it.
    make_way: bool,
    read_now: bool,
    /// Sub-agents of its own in the turn's foreground the user stopped (`mock:task`), by call.
    sub_stopped: Vec<String>,
    /// Work left running between turns: background sub-agents and shells. Shared with the tasks
    /// that play the shells, which run on while the session waits for its next message.
    background: Jobs,
    /// What background work reported that makes the agent take a turn of its own.
    notes: async_channel::Receiver<Note>,
    note: async_channel::Sender<Note>,
    /// The session's id, under which its history is kept.
    native_id: String,
    /// The mark of the turn under way: messages sent during it share it.
    mark: String,
    /// The model it plays, named in its token reports.
    model: String,
    /// The way to Trek's orchestration tools, when Trek gave the session them.
    orchestrate: Option<trek_ipc::Client>,
    /// The way to the thread's transcript tools: the same server, there whatever the settings.
    transcript: Option<trek_ipc::Client>,
    /// What Trek told it about the project (`SessionConfig::instructions`).
    instructions: Option<String>,
    /// The MCP servers it was given, one line each (`mock:mcp` lists them).
    mcp: Vec<String>,
    /// Trek's video watcher, when Trek gave the session it (`mock:video` calls it).
    video: Option<crate::McpServer>,
    /// Trek's computer use, when Trek gave the session it (`mock:computer` calls it).
    computer: Option<crate::McpServer>,
    /// The way to Trek's browser tools, when Trek gave the session them (`mock:browser`).
    browser: Option<trek_ipc::Client>,
}

/// A six-second test pattern with a tone, at `clip`.
async fn make_clip(ffmpeg: &std::path::Path, clip: &std::path::Path) -> Result<(), String> {
    if let Some(dir) = clip.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let out = trek_core::procs::async_command(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=6:size=960x540:rate=24",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=330:duration=6",
            "-shortest",
        ])
        .args(["-c:v", "mpeg4", "-q:v", "4", "-c:a", "aac", "-y"])
        .arg(clip)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// Call `tool` with `arguments` on `server` (stdio, as the session would start it): its text
/// blocks, or why it failed.
async fn call_mcp_tool(
    server: &crate::McpServer,
    tool: &str,
    arguments: serde_json::Value,
) -> Result<String, String> {
    use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
    let crate::McpTransport::Stdio { command, args, env } = &server.transport else {
        return Err("the server isn't a local one".into());
    };
    let mut child = trek_core::procs::async_command(command)
        .args(args)
        .envs(env.iter().map(|(k, v)| (k.as_str(), v.as_str())))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("couldn't start {command}: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let mut lines = tokio::io::BufReader::new(child.stdout.take().ok_or("no stdout")?).lines();
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": tool, "arguments": arguments}});
    let script = format!(
        "{}\n{}\n{call}\n",
        serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "trek-mock", "version": "0"}}}),
        serde_json::json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    );
    stdin
        .write_all(script.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    let answer = tokio::time::timeout(Duration::from_secs(120), async {
        while let Ok(Some(line)) = lines.next_line().await {
            let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
            if v["id"] == 2 {
                return Some(v);
            }
        }
        None
    })
    .await
    .ok()
    .flatten()
    .ok_or("the server didn't answer")?;
    drop(stdin);
    let text = answer["result"]["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c["text"].as_str())
        .collect::<Vec<_>>()
        .join("\n");
    if answer["result"]["isError"] == true {
        Err(text)
    } else {
        Ok(text)
    }
}

/// Background work's news, for a turn the agent takes on its own (as Claude Code does on a
/// task's notification).
enum Note {
    /// The test watcher caught a failure.
    Watcher(String),
    /// The scouts (`agents`) are back.
    Scouts,
    /// A sub-agent of its own was stopped on request (Claude Code takes a turn to say so).
    Stopped(String),
}

/// Work running in the background of a session.
#[derive(Clone, Default)]
struct Jobs(Arc<Mutex<Vec<Job>>>);

struct Job {
    task: BackgroundTask,
    /// What it has printed so far.
    output: String,
    /// Where it writes all of that too, as Claude Code's shells do; gone once it is.
    file: Option<std::path::PathBuf>,
}

impl Drop for Job {
    fn drop(&mut self) {
        if let Some(f) = &self.file {
            let _ = std::fs::remove_file(f);
        }
    }
}

impl Jobs {
    fn add(&self, task: BackgroundTask) {
        self.0.lock().unwrap().push(Job {
            task,
            output: String::new(),
            file: None,
        });
    }

    /// Add one that writes its whole output to a file, as well: where.
    fn add_logged(&self, task: BackgroundTask) -> std::path::PathBuf {
        // Task ids count up from 1 in every session, so the name carries the process and a
        // count too: two sessions (tests in a process, or two processes) must not share a file,
        // or one's end removes the other's.
        static LOGS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let dir = std::env::temp_dir().join("trek-mock-output");
        let n = LOGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let file = dir.join(format!("{}-{n}-{}.output", std::process::id(), task.id));
        let _ = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, ""));
        self.0.lock().unwrap().push(Job {
            task,
            output: String::new(),
            file: Some(file.clone()),
        });
        file
    }

    /// Take it off the list, with what it was (`None`: stopped already).
    fn take(&self, id: &str) -> Option<BackgroundTask> {
        let mut jobs = self.0.lock().unwrap();
        let ix = jobs.iter().position(|j| j.task.id == id)?;
        Some(jobs.remove(ix).task.clone())
    }

    /// Take it off the list; `false` when it wasn't on it (stopped already).
    fn remove(&self, id: &str) -> bool {
        let mut jobs = self.0.lock().unwrap();
        let before = jobs.len();
        jobs.retain(|j| j.task.id != id);
        jobs.len() != before
    }

    fn running(&self, id: &str) -> bool {
        self.0.lock().unwrap().iter().any(|j| j.task.id == id)
    }

    fn print(&self, id: &str, line: &str) {
        if let Some(j) = self.0.lock().unwrap().iter_mut().find(|j| j.task.id == id) {
            j.output.push_str(line);
            j.output.push('\n');
            if let Some(f) = &j.file {
                use std::io::Write as _;
                let _ = std::fs::OpenOptions::new()
                    .append(true)
                    .open(f)
                    .and_then(|mut f| writeln!(f, "{line}"));
            }
        }
    }

    fn output(&self, id: &str) -> Option<String> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|j| j.task.id == id && j.task.readable)
            .map(|j| j.output.clone())
    }

    fn event(&self) -> AgentEvent {
        AgentEvent::Background(
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|j| j.task.clone())
                .collect(),
        )
    }
}

/// Ends a session's background work when the session ends.
struct EndJobs(Jobs);

impl Drop for EndJobs {
    fn drop(&mut self) {
        if let Ok(mut jobs) = self.0.0.lock() {
            jobs.clear();
        }
    }
}

/// The name Trek gives its orchestration MCP server in a session.
pub const ORCHESTRATE_SERVER: &str = trek_core::orchestrate::SERVER;

pub async fn run(
    config: SessionConfig,
    commands: async_channel::Receiver<Command>,
    events: async_channel::Sender<AgentEvent>,
) -> Result<()> {
    let (native_id, resumed_at, recap) = open_session(&config);
    let commands = match recap {
        Some(r) => crate::recap_first(commands, r),
        None => commands,
    };
    let (note, notes) = async_channel::unbounded();
    let mut s = Session {
        bot: config.bot.clone(),
        cwd: config.cwd.clone(),
        commands,
        events,
        hand_holding: config.hand_holding,
        plan: config.plan,
        commands_allowed: false,
        context: 9_400,
        next_id: 0,
        steer: vec![],
        make_way: false,
        read_now: false,
        sub_stopped: vec![],
        background: Jobs::default(),
        notes,
        note,
        native_id: native_id.clone(),
        mark: String::new(),
        model: config.model.clone().unwrap_or_else(|| "mock-swift".into()),
        // With the sub-agent tools off, the server carries only the transcript's.
        orchestrate: config
            .mcp_servers
            .iter()
            .find(|m| m.name == ORCHESTRATE_SERVER)
            .filter(|m| {
                !m.env().iter().any(|(k, v)| {
                    k == trek_ipc::ENV_TOOLS
                        && (v == trek_ipc::TRANSCRIPT_ONLY || v == trek_ipc::staff::TOOLS)
                })
            })
            .and_then(|m| trek_ipc::Client::from_pairs(m.env())),
        transcript: config
            .mcp_servers
            .iter()
            .find(|m| m.name == ORCHESTRATE_SERVER)
            .and_then(|m| trek_ipc::Client::from_pairs(m.env())),
        instructions: config.instructions.clone(),
        video: config
            .mcp_servers
            .iter()
            .find(|m| m.name == trek_core::media::VIDEO_SERVER)
            .cloned(),
        computer: config
            .mcp_servers
            .iter()
            .find(|m| m.name == "trek-computer")
            .cloned(),
        browser: config
            .mcp_servers
            .iter()
            .find(|m| m.name == trek_ipc::browser::SERVER)
            .and_then(|m| trek_ipc::Client::from_pairs(m.env())),
        mcp: config
            .mcp_servers
            .iter()
            .map(|m| match &m.transport {
                crate::McpTransport::Stdio { command, .. } => {
                    format!("{} (stdio: {command})", m.name)
                }
                crate::McpTransport::Http { url, .. } => format!("{} (http: {url})", m.name),
            })
            .collect(),
    };
    // What it left running ends with it, however it ends: the loops printing for its shells
    // stop once they're off the list.
    let _jobs = EndJobs(s.background.clone());
    if s.emit(AgentEvent::Started {
        native_id,
        model: Some(s.model.clone()),
    })
    .await
    .is_err()
    {
        return Ok(());
    }
    if let Some(at) = resumed_at {
        let _ = s.emit(AgentEvent::Mark(at)).await;
    }
    if s.model == NOTICE_MODEL {
        let _ = s.emit(AgentEvent::Notice(START_NOTICE.into())).await;
    }
    // Nothing leaves the Mac, so nothing is billed.
    let _ = s.emit(AgentEvent::Billing(Billing::Local)).await;
    let _ = s
        .emit(AgentEvent::Context {
            used: s.context,
            window: WINDOW,
        })
        .await;
    loop {
        // Between turns: the user's next message, or a background shell that has something to say.
        let cmd = tokio::select! {
            cmd = s.commands.recv() => cmd,
            Ok(note) = s.notes.recv() => {
                if s.woken(&note).await.is_err() {
                    break;
                }
                continue;
            }
        };
        let Ok(cmd) = cmd else { break };
        match cmd {
            Command::Prompt { text, .. } => {
                if s.turn(&text).await.is_err() {
                    break;
                }
            }
            Command::SetHandHolding(h) => s.hand_holding = h,
            Command::SetModel { model, .. } => s.model = model,
            Command::SetModes { plan, .. } => s.plan = plan,
            Command::ReadTask { id } => s.read_task(&id),
            Command::StopTask { id } => s.stop_task(&id),
            Command::MessageTask { id, text } => s.message_task(&id, &text),
            Command::Shutdown => break,
            // No turn is running and nothing is pending between turns.
            Command::Interrupt
            | Command::Warm
            | Command::Transcript(_)
            | Command::MakeWay
            | Command::ReadNow
            | Command::Respond { .. }
            | Command::WakeBackground(_)
            | Command::Replying
            | Command::Answer { .. } => {}
        }
    }
    Ok(())
}

/// The session `config` asks for: its id, the point it was resumed at (if partway), and the
/// recap to use because it couldn't be (the history is gone, or the point isn't in it).
fn open_session(config: &SessionConfig) -> (String, Option<String>, Option<String>) {
    let mut sessions = HISTORY.lock().unwrap();
    let Some(from) = &config.resume else {
        let id = new_id("session");
        sessions.insert(id.clone(), vec![]);
        // A new session: the recap reaches it with the first message (`crate::start`).
        return (id, None, None);
    };
    let mut history = sessions.get(from).cloned().unwrap_or_default();
    let mut recap = config.recap.clone().filter(|_| from == LOST_SESSION);
    if let Some(at) = &config.resume_at {
        match history.iter().rposition(|(mark, _)| mark == at) {
            Some(ix) => history.truncate(ix + 1),
            None => {
                history.clear();
                recap = config.recap.clone();
            }
        }
    }
    let id = if config.fork || recap.is_some() {
        new_id("session")
    } else {
        from.clone()
    };
    sessions.insert(id.clone(), history);
    let at = config.resume_at.clone().filter(|_| recap.is_none());
    (id, at, recap)
}

impl Session {
    async fn emit(&self, ev: AgentEvent) -> Step {
        self.events.send(ev).await.map_err(|_| Stop::Closed)
    }

    fn id(&mut self, kind: &str) -> String {
        self.next_id += 1;
        format!("mock-{kind}-{}", self.next_id)
    }

    /// Keep a message in the session's history, with the turn under way.
    fn remember(&self, text: &str) {
        let (recapped, message) = split_recap(text);
        let mut sessions = HISTORY.lock().unwrap();
        let history = sessions.entry(self.native_id.clone()).or_default();
        history.extend(recapped.into_iter().map(|m| ("recap".to_string(), m)));
        history.push((self.mark.clone(), message.to_string()));
    }

    /// One prompt, start to finish (including an early stop). Errs only when the session is over.
    async fn turn(&mut self, text: &str) -> Step {
        // Of the message itself: a recap that mentions it asks for nothing.
        if let Some(n) = times(split_recap(text).1, "mock:untaken") {
            let key = (self.native_id.clone(), text.to_string());
            let refused = {
                let mut untaken = UNTAKEN.lock().unwrap();
                let left = untaken.entry(key).or_insert(n);
                let refused = *left > 0;
                *left = left.saturating_sub(1);
                refused
            };
            if refused {
                return self
                    .emit(AgentEvent::TurnComplete {
                        error: Some(OFFLINE_ERROR.into()),
                    })
                    .await;
            }
        }
        self.mark = new_id("turn");
        self.remember(text);
        // The turn is in the history now: cutting the session back to its mark keeps it whole.
        self.emit(AgentEvent::Mark(self.mark.clone())).await?;
        let text = split_recap(text).1;
        // A handoff's brief is the request, not Trek's frame around it (which mentions an
        // "error" to search the old transcript for).
        let text = trek_core::lineage::handoff_brief(text)
            .unwrap_or(text)
            .to_string();
        let text = text.as_str();
        self.context += 1_200 + text.len() as u64 / 3;
        self.emit(AgentEvent::Context {
            used: self.context,
            window: WINDOW,
        })
        .await?;
        // The network goes for a few turns: each fails as Claude Code's do.
        let asked = match times(text, "mock:busy") {
            Some(n) => Some((BUSY_ERROR, std::iter::repeat_n(false, n).collect())),
            None => drops(text).map(|turns| (OFFLINE_ERROR, turns)),
        };
        if let Some((error, turns)) = asked {
            let mut outages = DROPS.lock().unwrap();
            if outages.get(&self.native_id).is_none_or(|o| o.asked != text) {
                outages.insert(
                    self.native_id.clone(),
                    Outage {
                        asked: text.to_string(),
                        error,
                        turns,
                    },
                );
            }
        }
        let dropped = DROPS
            .lock()
            .unwrap()
            .get_mut(&self.native_id)
            .and_then(|o| o.turns.pop_front().map(|step| (o.error, step)));
        if let Some((error, after_a_step)) = dropped {
            if after_a_step {
                let id = "mock-step".to_string();
                self.emit(AgentEvent::ToolStarted {
                    id: id.clone(),
                    title: "Run command".into(),
                    detail: "cargo test".into(),
                })
                .await?;
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output: "test result: ok".into(),
                    ok: true,
                })
                .await?;
            }
            return self
                .emit(AgentEvent::TurnComplete {
                    error: Some(error.into()),
                })
                .await;
        }
        if text.contains("mock:turned-down") {
            return self
                .emit(AgentEvent::TurnComplete {
                    error: Some(TURNED_DOWN_ERROR.into()),
                })
                .await;
        }
        // Off the network: every prompt fails, as Claude Code's do, until `reconnect`. Once a
        // session: the words sent again after that, alone or with others, don't take it off.
        if text.contains("mock:offline")
            && drops(text).is_none()
            && FAILED_ONCE
                .lock()
                .unwrap()
                .insert(format!("offline {}", self.native_id))
        {
            OFFLINE.lock().unwrap().insert(self.native_id.clone());
        }
        if OFFLINE.lock().unwrap().contains(&self.native_id) {
            return self
                .emit(AgentEvent::TurnComplete {
                    error: Some(OFFLINE_ERROR.into()),
                })
                .await;
        }
        // Once a session: the process dies mid-turn, or the answer runs into the output limit.
        let session = self.native_id.clone();
        let once = |what: &str| {
            text.contains(what)
                && FAILED_ONCE
                    .lock()
                    .unwrap()
                    .insert(format!("{what} {session}"))
        };
        if once("mock:crash") {
            self.think("Let me look at the code.").await?;
            self.emit(AgentEvent::Error("Mock exited unexpectedly".into()))
                .await?;
            return Err(Stop::Closed);
        }
        if once("mock:overflow") {
            self.say("Here is the first half of the answer").await?;
            return self
                .emit(AgentEvent::TurnComplete {
                    error: Some("The agent hit its output limit.".into()),
                })
                .await;
        }
        let mut script = Script::parse(text, self.plan);
        // Until the limit resets, every prompt meets it.
        let held = HELD.lock().unwrap().contains(&self.native_id);
        if let Some(until) = LIMITS
            .lock()
            .unwrap()
            .get(&self.native_id)
            .copied()
            .filter(|u| held || *u > trek_core::store::now_ms())
        {
            // (A held limit past its reset keeps the reset it first reported: `limit` finds it.)
            script = Script::Limit(Duration::from_millis(
                (until - trek_core::store::now_ms()).max(0) as u64,
            ));
        }
        match self.play(script, text).await {
            Ok(()) => {}
            Err(Stop::Interrupted) => {
                self.steer.clear();
                self.emit(AgentEvent::TurnComplete {
                    error: Some("Interrupted".into()),
                })
                .await?;
            }
            Err(Stop::Closed) => return Err(Stop::Closed),
        }
        self.emit(AgentEvent::Context {
            used: self.context,
            window: WINDOW,
        })
        .await
    }

    async fn play(&mut self, script: Script, text: &str) -> Step {
        match script {
            Script::Delegate { wait } => self.delegate(text, wait).await?,
            Script::Pair => self.pair(text).await?,
            Script::StartThread {
                worktree,
                wait,
                machine,
            } => self.start_thread(text, worktree, wait, machine).await?,
            Script::ThreadStatus => self.thread_status().await?,
            Script::Tell => self.tell(text).await?,
            Script::Handoff => self.handoff(text).await?,
            Script::Background => self.background_use(text).await?,
            Script::Video => self.watch_video().await?,
            Script::Computer => {
                if self.computer_use().await? {
                    self.say("I listed the open windows through Trek's computer tools.")
                        .await?
                } else {
                    return self
                        .emit(AgentEvent::TurnComplete {
                            error: Some(
                                "mock:computer found no trek-computer server: Settings › Tools › Computer use is off, or this platform has none."
                                    .into(),
                            ),
                        })
                        .await;
                }
            }
            Script::Browser => self.browser_check(text).await?,
            Script::SimTest => {
                self.tool(
                    "Run command",
                    "xcodebuild test -scheme Sample -destination 'platform=iOS Simulator,name=iPhone 17'",
                    SIM_TEST_OUTPUT,
                    6000,
                )
                .await?;
                self.say("4 of the 5 tests pass; `testFailsOnPurpose` fails as written (`sum(1, 1)` is 2, not 3).")
                    .await?
            }
            Script::SimCheck => self.sim_check().await?,
            Script::Server(until) => self.server(until).await?,
            Script::Watch(after) => self.watch(after).await?,
            Script::Dev => {
                self.server(None).await?;
                self.watch(MAX_DURATION).await?
            }
            Script::Wake => {
                let body = text.split_once(":\n\n").map_or(text, |(_, b)| b);
                let gist = trek_core::orchestrate::preview(
                    body.split("\n\n---\n\n").next().unwrap_or(body),
                    160,
                );
                let who = if trek_core::orchestrate::is_thread_wake(text) {
                    "The thread"
                } else {
                    "The sub-agent"
                };
                self.say(&format!("{who} reported back: {gist}")).await?;
            }
            Script::Answer => {
                self.think("The user wants an overview. I'll keep it short and point at the files that matter.").await?;
                self.say(ANSWER).await?;
            }
            Script::Tools => self.tools().await?,
            Script::Agents(after) => return self.agents(after).await,
            Script::Resume(after) => return self.resumed_agents(after).await,
            Script::Task(total) => self.task(total).await?,
            Script::Permission => self.permission(text).await?,
            Script::Questions => self.questions(text).await?,
            Script::Plan => self.plan_turn().await?,
            Script::Long(total) => self.long(total).await?,
            Script::Stream(total) => self.stream(total).await?,
            Script::Say(said) => {
                let said = said.clone();
                self.say(&said).await?;
            }
            Script::Scene(file) => {
                let file = file.clone();
                self.scene(&file).await?;
            }
            Script::Staff(tasks) => {
                let mut said = vec![];
                for (to, task) in tasks.clone() {
                    let params = serde_json::json!({ "to": to, "task": task });
                    said.push(
                        match self
                            .orchestrate_call(trek_ipc::staff::SEND, &to, params)
                            .await?
                        {
                            Ok(_) => format!("{to} has its part."),
                            Err(e) => format!("Trek didn't carry the part for {to}: {e}"),
                        },
                    );
                }
                self.say(&said.join("\n\n")).await?;
            }
            Script::Prose => {
                self.think(PROSE_THOUGHT).await?;
                // At reading pace, so the answer can be watched (and captured) as it grows.
                self.say_at(PROSE, 45).await?;
            }
            Script::Math { slow } => {
                self.think(MATH_THOUGHT).await?;
                if slow {
                    self.say_at(MATH, 70).await?;
                } else {
                    self.say(MATH).await?;
                }
            }
            Script::Visualization(None) => self.say(VISUALIZATION).await?,
            Script::Visualization(Some(kind)) => {
                self.say(
                    VIZ_GALLERY
                        .iter()
                        .find(|(k, _)| *k == kind)
                        .map_or(VISUALIZATION, |(_, answer)| answer),
                )
                .await?
            }
            // Slow enough to watch (and capture) a card's frame and then its marks arrive.
            Script::VisualizationStream(kind) => {
                self.say_at(
                    kind.and_then(|kind| VIZ_GALLERY.iter().find(|(k, _)| *k == kind))
                        .map_or(VISUALIZATION, |(_, answer)| answer),
                    90,
                )
                .await?
            }
            Script::VisualizationInvalid => self.say(VIZ_INVALID).await?,
            // In pieces of a few hundred characters: it's 20 KB, which token by token takes half
            // a minute; streamed, slow enough to watch the card say "Building…" first.
            Script::Interactive { stream } => {
                self.say_in_pieces(
                    INTERACTIVE,
                    if stream { 160 } else { 600 },
                    if stream { 40 } else { 14 },
                )
                .await?
            }
            Script::Outbound { popups } => self.say_in_pieces(&outbound(popups), 600, 14).await?,
            Script::Page { stream: false } => self.say(PAGE).await?,
            // Slow enough to watch (and capture) the placeholder count up before the page shows.
            Script::Page { stream: true } => self.say_at(PAGE, 12).await?,
            Script::Explore(total) => self.explore(total).await?,
            Script::History(rounds) => self.history(rounds).await?,
            Script::Write(file) => self.write(file.as_deref().unwrap_or("NOTES.md")).await?,
            Script::Plugin => self.plugin().await?,
            Script::Look => self.look().await?,
            Script::ComputerRefused => {
                self.refused_call(
                    "mcp__trek-computer__screenshot",
                    "the app's window",
                    "Accessibility permission is missing, so trek-mcp cannot control the mouse or keyboard.",
                    "I can't see or use other apps until Trek is allowed to: Accessibility and Screen Recording.",
                )
                .await?
            }
            Script::Protected => {
                let home = trek_core::paths::home();
                self.refused_call(
                    "Bash",
                    "ls ~/Documents/notes",
                    &format!(
                        "ls: {}/Documents/notes: Operation not permitted",
                        home.display()
                    ),
                    "macOS kept me out of ~/Documents, so I couldn't list the notes.",
                )
                .await?
            }
            Script::WatchRun(id) => {
                self.say("Watching the CI run.").await?;
                let ok = self
                    .run(&format!("gh run watch {id} --exit-status"))
                    .await?;
                self.say(if ok {
                    "The run passed."
                } else {
                    "The run didn't pass: see its output above."
                })
                .await?
            }
            Script::Checks(n) => {
                self.say("Checking the pull request's checks.").await?;
                self.run(&format!("gh pr checks {n}")).await?;
                self.say("Those are its checks.").await?
            }
            Script::InlineEdit { path, lines } => self.inline_edit(&path, lines).await?,
            Script::Compact => self.compact().await?,
            Script::Study(tutor) => self.say_in_pieces(&tutor.reply(), 600, 14).await?,
            Script::Transcript(query) => {
                let answer = self
                    .orchestrate_call(
                        "transcript_search",
                        &query,
                        serde_json::json!({ "query": query, "context": 0 }),
                    )
                    .await?;
                let text = match answer {
                    Ok(serde_json::Value::String(found)) => {
                        format!("The transcript says:\n\n{found}")
                    }
                    Ok(other) => format!("The transcript says:\n\n{other}"),
                    Err(e) => format!("The transcript search failed: {e}"),
                };
                self.say(&text).await?;
            }
            Script::Recall => {
                let mut said = remembered(&self.native_id);
                said.pop();
                let text = if said.is_empty() {
                    "I don't remember anything from before this message.".to_string()
                } else {
                    format!("I remember: {}", said.join(" | "))
                };
                self.say(&text).await?;
            }
            Script::Mcp => {
                let text = match &self.mcp[..] {
                    [] => "No MCP servers.".to_string(),
                    servers => format!(
                        "MCP servers:\n\n{}",
                        servers
                            .iter()
                            .map(|s| format!("- {s}"))
                            .collect::<Vec<_>>()
                            .join("\n")
                    ),
                };
                self.say(&text).await?;
            }
            Script::Paper => self.paper().await?,
            Script::Told => {
                let text = match self
                    .instructions
                    .as_deref()
                    .map(str::trim)
                    .filter(|i| !i.is_empty())
                {
                    Some(i) => format!("Trek told me:\n\n{i}"),
                    None => "Trek told me nothing.".to_string(),
                };
                self.say(&text).await?;
            }
            Script::Limit(after) => return self.limit(after).await,
            Script::NearLimit(after) => return self.near_limit(after).await,
            Script::Deaf(d) => return self.deaf(d).await,
            Script::Hold => self.hold().await?,
            Script::Steps(each) => self.steps(each).await?,
            Script::Wait { duration, stuck } => self.wait_on(duration, stuck).await?,
            Script::Cost { plan } => return self.priced_turn(plan).await,
            Script::Restate => self.restate(text).await?,
            Script::Arena => self.arena(text).await?,
            Script::Design => self.design().await?,
            Script::Judge => self.judge(text).await?,
            Script::SetupVerification => self.setup_verification().await?,
            Script::MaintainVerification => self.maintain_verification().await?,
            Script::Verify { broken } => self.verify(broken).await?,
            // As Codex on Windows before its sandbox's one-time setup: the command fails before
            // it starts, and the notice says how to set it up (`codex::SANDBOX_SETUP_NOTICE`).
            Script::Sandbox => {
                let id = self.id("tool");
                self.tool_start(&id, "Run command", "cargo test").await?;
                self.pause(paced(300)).await?;
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output: "windows sandbox: setup refresh failed".into(),
                    ok: false,
                })
                .await?;
                self.emit(AgentEvent::Notice(
                    crate::codex::SANDBOX_SETUP_NOTICE.into(),
                ))
                .await?;
            }
            Script::Error => {
                self.think("Let me check the build first.").await?;
                let id = self.id("tool");
                self.tool_start(&id, "Run command", "cargo build").await?;
                self.pause(paced(400)).await?;
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output:
                        "error[E0425]: cannot find value `cfg` in this scope\n --> src/main.rs:14:9"
                            .into(),
                    ok: false,
                })
                .await?;
                self.report_usage().await?;
                return self.emit(AgentEvent::TurnComplete { error: Some("The mock agent hit an error: the build failed and the session ended (exit code 101).".into()) }).await;
            }
        }
        self.finish().await
    }

    async fn finish(&mut self) -> Step {
        self.acknowledge_steer().await?;
        self.report_usage().await?;
        self.emit(AgentEvent::TurnComplete { error: None }).await
    }

    /// A usage limit hit partway through, resetting `after` from now. Like Claude Code: the
    /// limit's own message instead of an answer, and the turn fails with it.
    async fn limit(&mut self, after: Duration) -> Step {
        let resets_at = {
            let mut limits = LIMITS.lock().unwrap();
            *limits
                .entry(self.native_id.clone())
                .or_insert_with(|| trek_core::store::now_ms() + after.as_millis() as i64)
        };
        self.think("Picking up the parser refactor where it stood.")
            .await?;
        self.tool(
            "Read",
            "src/parser.rs",
            "pub fn parse(input: &str) -> Result<Ast> { … }",
            150,
        )
        .await?;
        let at = chrono::DateTime::from_timestamp_millis(resets_at)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%-I:%M%P")
                    .to_string()
            })
            .unwrap_or_default();
        let message = format!("You've hit your session limit · resets {at}");
        self.emit(AgentEvent::LimitReached {
            message: message.clone(),
            resets_at: Some(resets_at),
            scope: crate::LimitScope::Session,
        })
        .await?;
        self.emit(AgentEvent::TurnComplete {
            error: Some(message.into()),
        })
        .await
    }

    /// The 5-hour window 96% used partway through, resetting `after` from now. Like Claude Code
    /// and Codex, the agent says so and works on. Told to wrap up (`limit::wrap_up_prompt`), it
    /// stops where it is and says what's left; left alone, it finishes the job.
    async fn near_limit(&mut self, after: Duration) -> Step {
        let resets_at = trek_core::store::now_ms() + after.as_millis() as i64;
        self.think("Picking up the parser refactor where it stood.")
            .await?;
        self.tool(
            "Read",
            "src/parser.rs",
            "pub fn parse(input: &str) -> Result<Ast> { … }",
            150,
        )
        .await?;
        self.emit(AgentEvent::LimitUsed {
            scope: crate::LimitScope::Session,
            percent: 96.0,
            resets_at: Some(resets_at),
        })
        .await?;
        // Long enough for a word about it to arrive, however the turn is paced.
        self.hear(Duration::from_millis(1500)).await?;
        let told = |t: &String| t.starts_with(trek_core::limit::WRAP_UP_TAG);
        if self.steer.iter().any(told) {
            self.steer.retain(|t| !told(t));
            self.say("Stopping here, ahead of the limit. **Done:** `parse` returns an `Ast`. **Still to do:** its two callers in `src/cli.rs` still expect tokens. **Next:** switch them over, then run the parser tests.").await?;
            return self.finish().await;
        }
        self.tool(
            "Edit",
            "src/cli.rs",
            "Switched both callers to the new `Ast`.",
            150,
        )
        .await?;
        self.say(
            "The parser refactor is finished: `parse` returns an `Ast` and both callers use it.",
        )
        .await?;
        self.finish().await
    }

    /// Work on for `d` (real time), deaf to Stop: an agent hung in a tool, as far as Trek can
    /// tell. Only the end of its session ends the turn early.
    async fn deaf(&mut self, d: Duration) -> Step {
        let id = self.id("tool");
        self.tool_start(&id, "Run command", "./scripts/migrate.sh --all")
            .await?;
        let sleep = tokio::time::sleep(d);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => break,
                cmd = self.commands.recv() => match cmd {
                    Ok(Command::Interrupt) => {}
                    other => self.handle_midturn(other)?,
                },
            }
        }
        self.emit(AgentEvent::ToolFinished {
            id,
            output: "migrated 12 tables".into(),
            ok: true,
        })
        .await?;
        self.say("The migration ran to the end.").await?;
        self.finish().await
    }

    /// `mock:hold`: a real command, run as Trek's own sessions run their tools
    /// (`direct::executor::LocalExecutor`: in a process group, a job on Windows), that keeps going
    /// until the turn is stopped: a shell, and under it a program (`ping` on Windows, `sleep`
    /// elsewhere). Stop drops the run, which must end both; the capture build's live checks look
    /// for the program before and after (`shots`' `programs`).
    async fn hold(&mut self) -> Step {
        use crate::direct::executor::{LocalExecutor, ToolExecutor as _};
        // Two commands, so the shell starts the program rather than becoming it; `&&` reads the
        // same in cmd.exe and in a POSIX shell (Git Bash on Windows, when it's there).
        let command = if cfg!(windows) {
            "ping -n 600 127.0.0.1 && echo done"
        } else {
            "sleep 600 && echo done"
        };
        let id = self.id("tool");
        self.tool_start(&id, "Run command", command).await?;
        let cwd = self.cwd.clone();
        let run = LocalExecutor.exec(command, &cwd, Some(Duration::from_secs(600)));
        tokio::pin!(run);
        let out = loop {
            tokio::select! {
                out = &mut run => break out,
                cmd = self.commands.recv() => self.handle_midturn(cmd)?,
            }
        };
        let (output, ok) = match out {
            Ok(o) => (format!("{}{}", o.stdout, o.stderr), o.success()),
            Err(e) => (format!("Couldn't run it: {e:#}"), false),
        };
        self.emit(AgentEvent::ToolFinished {
            id,
            output: output.trim_end().to_string(),
            ok,
        })
        .await?;
        self.say("The program ran to its end.").await
    }

    /// `mock:steps`: the agent keeps a list of what it does, and finds one thing more to do.
    async fn steps(&mut self, each: Duration) -> Step {
        const FIRST: [&str; 6] = [
            "Read how the tide table is drawn",
            "Work out the moon phase for a date",
            "Show the phase beside each day",
            "Test new year and leap years",
            "Update the README",
            "Run the whole test suite",
        ];
        let mut list: Vec<&str> = FIRST.to_vec();
        for on in 0..=list.len() + 1 {
            if on == 3 {
                list.insert(on, "Start each day at midnight, not noon");
            }
            self.list(&list, on).await?;
            if on < list.len() {
                self.tool("Read", "src/tides.js", "export const tides = [];", 150)
                    .await?;
                self.pause(each).await?;
            }
        }
        self.say("The moon phase now shows beside each day.").await
    }

    /// The agent says its list, with step `on` (from 0) the one it's on.
    async fn list(&mut self, list: &[&str], on: usize) -> Step {
        let state = |ix: usize| match ix.cmp(&on) {
            std::cmp::Ordering::Less => crate::Step::Done,
            std::cmp::Ordering::Equal => crate::Step::Active,
            std::cmp::Ordering::Greater => crate::Step::Pending,
        };
        let steps: Vec<_> = (list.iter().enumerate())
            .map(|(ix, text)| (text.to_string(), state(ix)))
            .collect();
        self.say_list(&steps).await
    }

    /// The list's row in the transcript, and the list itself.
    async fn say_list(&mut self, steps: &[(String, crate::Step)]) -> Step {
        if !steps.is_empty() {
            let (detail, output) = crate::plan_row(steps);
            self.tool("Update plan", &detail, &output, 300).await?;
        }
        self.emit(crate::plan_event(steps)).await
    }

    /// `mock:wait`: a call that waits on something, as an agent's does on CI. A message moves it to
    /// the background, where it ends by itself, and is read; a `stuck` one stays in the way until
    /// it ends, or the user has it stopped.
    async fn wait_on(&mut self, duration: Duration, stuck: bool) -> Step {
        let command = "gh run watch 4711 --exit-status";
        let id = self.id("wait");
        let (title, detail) = match stuck {
            true => ("mcp__linear__wait_for_issue", "TRAIL-12"),
            false => ("Run command", command),
        };
        self.tool_start(&id, title, detail).await?;
        let ends = tokio::time::Instant::now() + duration;
        (self.make_way, self.read_now) = (false, false);
        let moved = loop {
            let heard = !self.steer.is_empty();
            if heard && (self.read_now || self.make_way) && !stuck {
                break true;
            }
            if heard && self.read_now {
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output: crate::STOPPED_TO_READ.into(),
                    ok: false,
                })
                .await?;
                return Ok(());
            }
            tokio::select! {
                _ = tokio::time::sleep_until(ends) => break false,
                cmd = self.commands.recv() => self.handle_midturn(cmd)?,
            }
        };
        let output = match moved {
            true => {
                "Command was moved to the background. It goes on, and you'll hear when it ends."
            }
            false => "The run finished: success.",
        };
        self.emit(AgentEvent::ToolFinished {
            id: id.clone(),
            output: output.into(),
            ok: true,
        })
        .await?;
        if !moved {
            return self.say("The run passed.").await;
        }
        self.background.add(BackgroundTask {
            id: id.clone(),
            kind: BackgroundKind::Shell,
            title: command.into(),
            call: Some(id.clone()),
            readable: true,
            stoppable: true,
        });
        self.emit(self.background.event()).await?;
        let (jobs, events) = (self.background.clone(), self.events.clone());
        tokio::spawn(async move {
            while jobs.running(&id) && tokio::time::Instant::now() < ends {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if jobs.remove(&id) {
                let _ = events.send(jobs.event()).await;
            }
        });
        Ok(())
    }

    /// Wait up to `d` of real time for the next message sent mid-turn.
    async fn hear(&mut self, d: Duration) -> Step {
        let sleep = tokio::time::sleep(d);
        tokio::pin!(sleep);
        while self.steer.is_empty() {
            tokio::select! {
                _ = &mut sleep => break,
                cmd = self.commands.recv() => self.handle_midturn(cmd)?,
            }
        }
        Ok(())
    }

    /// The tokens a turn used, as agents report them as it ends: the conversation so far read
    /// from the cache, the new message fresh, and the answer.
    async fn report_usage(&self) -> Step {
        let tokens = trek_core::TokenUsage {
            input: 1_200,
            output: 420,
            cache_read: self.context,
            cache_write: 0,
        };
        self.emit(AgentEvent::Usage {
            model: Some(self.model.clone()),
            tokens,
            cost: None,
        })
        .await
    }

    /// `mock:cost`: a turn as Claude Code reports one on Claude Sonnet 5.5, priced at its API
    /// price: billed per token, or covered by a Claude Max plan.
    async fn priced_turn(&mut self, plan: bool) -> Step {
        self.emit(AgentEvent::Billing(if plan {
            Billing::Plan(Some("Claude Max".into()))
        } else {
            Billing::Metered
        }))
        .await?;
        self.think("Reading what the calls cost.").await?;
        self.say("Each call is priced at the model's API rates: fresh input, cache writes and reads, and output.").await?;
        let model = "claude-sonnet-5-5";
        let tokens = trek_core::TokenUsage {
            input: 2_400,
            output: 1_850,
            cache_read: 182_000,
            cache_write: 12_600,
        };
        let cost = trek_core::pricing::request(
            model,
            &trek_core::AgentId::ClaudeCode,
            &tokens,
            tokens.cache_write,
            false,
        );
        self.emit(AgentEvent::Usage {
            model: Some(model.into()),
            tokens,
            cost,
        })
        .await?;
        self.emit(AgentEvent::TurnComplete { error: None }).await
    }

    /// Wait `d`, handling whatever the user sends meanwhile.
    async fn pause(&mut self, d: Duration) -> Step {
        if d.is_zero() {
            loop {
                match self.commands.try_recv() {
                    Ok(cmd) => self.handle_midturn(Ok(cmd))?,
                    Err(async_channel::TryRecvError::Empty) => break,
                    Err(async_channel::TryRecvError::Closed) => return Err(Stop::Closed),
                }
            }
            tokio::task::yield_now().await;
            return Ok(());
        }
        let sleep = tokio::time::sleep(d);
        tokio::pin!(sleep);
        loop {
            tokio::select! {
                _ = &mut sleep => return Ok(()),
                cmd = self.commands.recv() => self.handle_midturn(cmd)?,
            }
        }
    }

    /// Commands that arrive while a turn runs and no request is pending.
    fn handle_midturn(
        &mut self,
        cmd: std::result::Result<Command, async_channel::RecvError>,
    ) -> Step {
        match cmd {
            Ok(Command::Prompt { text, .. }) => {
                self.remember(&text);
                self.steer.push(text);
            }
            Ok(Command::Interrupt) => return Err(Stop::Interrupted),
            Ok(Command::MakeWay) => self.make_way = true,
            Ok(Command::Warm | Command::Transcript(_)) => {}
            Ok(Command::ReadNow) => self.read_now = true,
            Ok(Command::SetHandHolding(h)) => self.hand_holding = h,
            Ok(Command::SetModes { plan, .. }) => self.plan = plan,
            Ok(Command::ReadTask { id }) => self.read_task(&id),
            // One that isn't in the background is in the turn's foreground: it stops at its next
            // step.
            Ok(Command::StopTask { id }) if !self.background.running(&id) => {
                self.sub_stopped.push(id)
            }
            Ok(Command::StopTask { id }) => self.stop_task(&id),
            Ok(Command::MessageTask { id, text }) => self.message_task(&id, &text),
            Ok(Command::Shutdown) | Err(_) => return Err(Stop::Closed),
            Ok(
                Command::SetModel { .. }
                | Command::Respond { .. }
                | Command::WakeBackground(_)
                | Command::Replying
                | Command::Answer { .. },
            ) => {}
        }
        Ok(())
    }

    /// What a background task has printed so far, without a turn (as Claude Code's
    /// `get_task_output` answers).
    fn read_task(&self, id: &str) {
        if let Some(output) = self.background.output(id) {
            let _ = self.events.try_send(AgentEvent::TaskOutput {
                id: id.to_string(),
                output,
            });
        }
    }

    /// A message for a sub-agent of its own at work: it says it has it, in its transcript.
    fn message_task(&self, id: &str, text: &str) {
        let _ = self.events.try_send(AgentEvent::TaskLog {
            task: id.to_string(),
            entry: TaskEntry::Text(format!(
                "Got your message: “{}”. I'll take it into account.",
                text.trim()
            )),
        });
    }

    /// Stop a background task: it's off the list at once. A sub-agent's call ends, failed, and
    /// the agent takes a turn of its own to say it was stopped, as Claude Code does.
    fn stop_task(&self, id: &str) {
        let Some(task) = self.background.take(id) else {
            return;
        };
        let _ = self.events.try_send(self.background.event());
        if task.kind == BackgroundKind::Agent {
            let call = task.call.clone().unwrap_or_else(|| task.id.clone());
            let _ = self.events.try_send(AgentEvent::Task {
                id: call.clone(),
                description: None,
                activity: None,
                tool_uses: None,
                done: Some(false),
            });
            let _ = self.events.try_send(AgentEvent::ToolFinished {
                id: call,
                output: task.title.clone(),
                ok: false,
            });
            let _ = self.note.try_send(Note::Stopped(task.title));
        }
    }

    /// Background work reported something: the agent takes a turn on its own, with no message
    /// from the user (as Claude Code does on a task's notification).
    async fn woken(&mut self, note: &Note) -> Step {
        let run = async {
            match note {
                Note::Watcher(what) => {
                    self.think("The watcher has something.").await?;
                    // Real time, whatever the pace: a turn of its own is seen at work, not just done.
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    while HELD_WAKES.lock().unwrap().contains(&self.native_id) {
                        self.pause(Duration::from_millis(10)).await?;
                    }
                    self.tool(
                        "Read",
                        "tests/parser.rs",
                        "#[test]\nfn rejects_a_truncated_body() { … }",
                        120,
                    )
                    .await?;
                    self.say(&format!("{what} The parser accepts a body that ends early; I'll make it return `ParseError::Truncated`.")).await?;
                }
                Note::Stopped(what) => {
                    if HELD_WAKES.lock().unwrap().contains(&self.native_id) {
                        self.think("A sub-agent of mine was stopped.").await?;
                    }
                    while HELD_WAKES.lock().unwrap().contains(&self.native_id) {
                        self.pause(Duration::from_millis(10)).await?;
                    }
                    self.say(&format!(
                        "The sub-agent \"{what}\" was stopped. Ready when you are."
                    ))
                    .await?;
                }
                Note::Scouts => {
                    self.say("Both scouts reported back:\n\n1. **Routes** — 12 handlers in `src/routes.rs`, two of them unauthenticated.\n2. **Errors** — 7 `unwrap()` calls on request input; I'd turn those into `400`s.").await?;
                }
            }
            self.finish().await
        };
        match run.await {
            Err(Stop::Interrupted) => {
                self.emit(AgentEvent::TurnComplete {
                    error: Some("Interrupted".into()),
                })
                .await
            }
            other => other,
        }
    }

    /// Block until `request_id` is answered.
    async fn wait_reply(&mut self, request_id: &str) -> Step<Reply> {
        loop {
            match self.commands.recv().await {
                Ok(Command::Respond {
                    request_id: r,
                    decision,
                }) if r == request_id => return Ok(Reply::Decision(decision)),
                Ok(Command::Answer {
                    request_id: r,
                    answers,
                }) if r == request_id => return Ok(Reply::Answers(answers)),
                other => self.handle_midturn(other)?,
            }
        }
    }

    /// A prompt sent mid-turn is folded into the running turn, as Claude Code does.
    async fn acknowledge_steer(&mut self) -> Step {
        (self.make_way, self.read_now) = (false, false);
        for text in std::mem::take(&mut self.steer) {
            self.emit(AgentEvent::Read(text.clone())).await?;
            // What its team posted needs no answer.
            if trek_core::team::is_news(&text) {
                continue;
            }
            self.say(&format!(
                "Noted — {}. I've taken that into account.",
                text.trim().trim_end_matches('.')
            ))
            .await?;
        }
        Ok(())
    }

    async fn think(&mut self, text: &str) -> Step {
        for chunk in tokens(text) {
            self.emit(AgentEvent::ReasoningDelta(chunk.into())).await?;
            self.pause(paced(10)).await?;
        }
        Ok(())
    }

    /// Stream `text` a token at a time, then send it whole (as agents do at the end of a message).
    async fn say(&mut self, text: &str) -> Step {
        self.say_at(text, 14).await
    }

    /// `say` in pieces of about `size` bytes (whole characters), `ms` apart.
    async fn say_in_pieces(&mut self, text: &str, size: usize, ms: u64) -> Step {
        let mut start = 0;
        while start < text.len() {
            let mut end = (start + size).min(text.len());
            while !text.is_char_boundary(end) {
                end += 1;
            }
            self.emit(AgentEvent::TextDelta(text[start..end].into()))
                .await?;
            self.pause(paced(ms)).await?;
            start = end;
        }
        self.emit(AgentEvent::TextDone(text.into())).await
    }

    /// `say`, `ms` between tokens.
    async fn say_at(&mut self, text: &str, ms: u64) -> Step {
        for chunk in tokens(text) {
            self.emit(AgentEvent::TextDelta(chunk.into())).await?;
            self.pause(paced(ms)).await?;
        }
        self.emit(AgentEvent::TextDone(text.into())).await
    }

    async fn tool_start(&mut self, id: &str, title: &str, detail: &str) -> Step {
        self.emit(AgentEvent::ToolStarted {
            id: id.into(),
            title: title.into(),
            detail: detail.into(),
        })
        .await
    }

    async fn tool(&mut self, title: &str, detail: &str, output: &str, ms: u64) -> Step {
        let id = self.id("tool");
        self.tool_start(&id, title, detail).await?;
        self.pause(paced(ms)).await?;
        self.emit(AgentEvent::ToolFinished {
            id,
            output: output.into(),
            ok: true,
        })
        .await
    }

    /// An edit that adds `added` lines and removes `removed`.
    async fn edit(
        &mut self,
        path: &str,
        output: &str,
        ms: u64,
        (added, removed): (u32, u32),
    ) -> Step {
        let id = self.id("tool");
        self.tool_start(&id, "Edit", path).await?;
        self.emit(AgentEvent::ToolLines {
            id: id.clone(),
            added,
            removed,
        })
        .await?;
        self.pause(paced(ms)).await?;
        self.emit(AgentEvent::ToolFinished {
            id,
            output: output.into(),
            ok: true,
        })
        .await
    }

    /// What an agent's turn in Paper looks like from outside: the guide, a look at the file,
    /// two artboards drawn, and its word that it's done (which Paper asks of every agent). The
    /// answers are shaped as Paper Desktop's are: the file acted on, then the result.
    async fn paper(&mut self) -> Step {
        const FILE: &str = r#"{"file":{"id":"01MOCKPAPERFILE","name":"Scratchpad"},"contentHash":{"full":"mock"}}"#;
        let answer = |result: &str| format!("{FILE}\n{result}");
        self.say("I'll draw that in Paper.").await?;
        // As Claude Code does first: it holds Paper's tools by name until it asks for them.
        self.tool(
            "ToolSearch",
            "select:mcp__paper__get_guide,mcp__paper__get_basic_info,mcp__paper__create_artboard,mcp__paper__write_html,mcp__paper__finish_working_on_nodes",
            "5 tools loaded.",
            30,
        )
        .await?;
        self.tool(
            "mcp__paper__get_guide",
            r#"{"topic":"paper-mcp-instructions"}"#,
            &answer("Paper MCP instructions: work in small steps, and finish what you start."),
            40,
        )
        .await?;
        self.tool(
            "mcp__paper__get_basic_info",
            "{}",
            &answer(r#"{"fileName":"Scratchpad","pageName":"Page 1","pageId":"p-1-0","artboardCount":0,"artboards":[]}"#),
            40,
        )
        .await?;
        self.tool(
            "mcp__paper__create_artboard",
            r#"{"fileId":"01MOCKPAPERFILE","name":"Hello World","styles":{"width":"480px","height":"320px"}}"#,
            &answer(r#"{"id":"6-0","name":"Hello World","worldX":0,"worldY":0,"width":480,"height":320}"#),
            60,
        )
        .await?;
        self.tool(
            "mcp__paper__write_html",
            r#"{"fileId":"01MOCKPAPERFILE","targetNodeId":"6-0","mode":"insert-children","html":"<h1>Hello World</h1>"}"#,
            &answer(r#"{"createdNodes":[{"id":"7-0","name":"Hello World","component":"Text"}]}"#),
            60,
        )
        .await?;
        self.tool(
            "mcp__paper__create_artboard",
            r#"{"fileId":"01MOCKPAPERFILE","name":"Mobile","styles":{"width":"390px","height":"844px"}}"#,
            &answer(r#"{"id":"8-0","name":"Mobile","worldX":560,"worldY":0,"width":390,"height":844}"#),
            60,
        )
        .await?;
        self.tool(
            "mcp__paper__finish_working_on_nodes",
            r#"{"fileId":"01MOCKPAPERFILE","nodeIds":["6-0","8-0"]}"#,
            &answer("OK"),
            40,
        )
        .await?;
        self.say("Two frames are in Paper: Hello World and Mobile.")
            .await
    }

    /// `mock:scene <file>`: plays the turn written in a file, so a demo's words live with the
    /// demo and not here. A step a line; `\n` is a line break, ` => ` comes before a call's
    /// output and ` | ` between a step's parts:
    ///
    /// ```text
    /// think Two ways could work.
    /// say I'll try both.
    /// run pnpm test => 212 passed
    /// read src/app.ts
    /// search useEffect( => 14 matches
    /// tool mcp__trek-browser__browser_open | http://localhost:5173/ => Opened "Checkout"
    /// edit src/app.ts +18 -6
    /// delegate Review the server side | mock:say Nothing to change.
    /// dispatch Run the slow tests | mock:long 10m
    /// start Run the load test | mock:long 10m
    /// follow Run the load test
    /// post found | The cache key drops the locale. | src/cache.ts | Port the picker
    /// team
    /// todo 1 | Read the cache | Fix the key | Run the tests
    /// wait 2.5s
    /// steps ✓ Read the code\n→ Fix it\n○ Test it
    /// hold /tmp/scene/go
    /// ask Ship | Which one ships? | The fast one :: 0.6 s, a stale first view | The small one
    /// say Shipping: {answer}.
    /// ```
    ///
    /// `steps` is the agent's list of steps as it stands then (`none` takes it away).
    /// `delegate` asks a mock sub-agent through Trek and waits for its answer, `dispatch` leaves
    /// one working, `start` starts a thread of the user's own (on another computer paired with
    /// Trek when there is one, as `mock:start-machine-thread` picks it) and `follow` waits for
    /// the thread started last. `post` writes on the job's board: a kind, the words, and if they
    /// matter the files it's about, whose title it's for and which step of its own its agent is
    /// on ("2 of 5"); `team` reads the board. `todo` is the agent's to-do list, with so many steps
    /// done. `hold` waits until the file exists (a scene's cue) and `wait` some seconds, both with
    /// a command running meanwhile if they name one (`hold /tmp/scene/go | pnpm test`), or
    /// another tool's call (`wait 5 | src/app.ts | Edit`), and `ask` asks one question and puts
    /// the answer in every later `{answer}`. Lines starting with `#` are notes.
    async fn scene(&mut self, file: &str) -> Step {
        let script = match std::fs::read_to_string(file) {
            Ok(script) => script,
            Err(e) => {
                return self
                    .say(&format!("I couldn't read the scene `{file}`: {e}"))
                    .await;
            }
        };
        let (mut answer, mut added, mut removed) = (String::new(), 0i64, 0i64);
        let mut started = String::new();
        for line in script.lines() {
            let (verb, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
            let rest = rest.replace("\\n", "\n").replace("{answer}", &answer);
            let (step, output) = rest.split_once(" => ").unwrap_or((rest.as_str(), ""));
            let parts: Vec<&str> = step.split(" | ").map(str::trim).collect();
            let part = |i: usize| parts.get(i).copied().unwrap_or_default();
            match verb {
                "think" => self.think(step).await?,
                "say" => self.say(step).await?,
                "run" => self.tool("Run command", step, output, 300).await?,
                "read" => self.tool("Read", step, output, 150).await?,
                "search" => self.tool("Search", step, output, 150).await?,
                "tool" => self.tool(part(0), part(1), output, 300).await?,
                // The list as it stands now: its row in the transcript, and the list itself.
                "steps" => {
                    let steps: Vec<(String, crate::Step)> = (rest.lines())
                        .filter_map(|l| {
                            let (mark, text) = l.trim().split_once(' ')?;
                            let state = match mark {
                                "✓" => crate::Step::Done,
                                "→" => crate::Step::Active,
                                _ => crate::Step::Pending,
                            };
                            Some((text.to_string(), state))
                        })
                        .collect();
                    self.say_list(&steps).await?;
                }
                "edit" => {
                    let path = step.split_whitespace().next().unwrap_or_default();
                    let lines = |sign: char| {
                        step.split_whitespace()
                            .find_map(|w| w.strip_prefix(sign)?.parse::<u32>().ok())
                            .unwrap_or(0)
                    };
                    let (plus, minus) = (lines('+'), lines('-'));
                    self.edit(
                        path,
                        &format!("Applied 1 edit to {path}"),
                        200,
                        (plus, minus),
                    )
                    .await?;
                    (added, removed) = (added + i64::from(plus), removed + i64::from(minus));
                    self.emit(AgentEvent::DiffStat {
                        additions: added,
                        deletions: removed,
                    })
                    .await?;
                }
                "delegate" | "dispatch" => {
                    let wait = verb == "delegate";
                    let id = self.id("tool");
                    self.tool_start(
                        &id,
                        &format!("mcp__{ORCHESTRATE_SERVER}__delegate_task"),
                        part(0),
                    )
                    .await?;
                    let params = serde_json::json!({ "title": part(0), "prompt": part(1), "agent": format!("direct:{PROVIDER}"), "model": "mock-swift", "effort": "low", "mode": "advise", "wait": wait });
                    let (output, ok) = match self.ipc("delegate_task", params).await? {
                        Ok(answer) => (
                            serde_json::to_string_pretty(&answer).unwrap_or_default(),
                            true,
                        ),
                        Err(e) => (e, false),
                    };
                    self.emit(AgentEvent::ToolFinished { id, output, ok })
                        .await?;
                }
                "start" => {
                    let mut params = serde_json::json!({ "title": part(0), "prompt": part(1), "agent": format!("direct:{PROVIDER}"), "model": "mock-swift", "worktree": false });
                    if let Ok(listed) = self.ipc("list_threads", serde_json::json!({})).await? {
                        let machines = listed["machines"].as_array().cloned().unwrap_or_default();
                        let pick = machines
                            .iter()
                            .find(|m| m["starts_threads"].as_bool() == Some(true))
                            .or_else(|| machines.first());
                        if let Some(pick) = pick {
                            params["machine"] = pick["name"].clone();
                        }
                    }
                    if let Ok(thread) = self
                        .orchestrate_call("start_thread", part(0), params)
                        .await?
                    {
                        started = thread["id"].as_str().unwrap_or_default().to_string();
                    }
                }
                "follow" => {
                    let params = serde_json::json!({ "id": started, "wait": true });
                    if let Err(e) = self.orchestrate_call("read_thread", step, params).await? {
                        self.say(&format!("I couldn't read the thread: {e}"))
                            .await?;
                    }
                }
                "post" => {
                    let mut params = serde_json::json!({ "kind": part(0), "text": part(1) });
                    if !part(2).is_empty() {
                        params["files"] = part(2).split(", ").collect();
                    }
                    if !part(3).is_empty() {
                        // By title, as the board lists them.
                        let board = self.ipc("team_read", serde_json::json!({})).await?;
                        let agents = board.ok().and_then(|b| b["agents"].as_array().cloned());
                        params["to"] = (agents.iter().flatten())
                            .find(|a| a["title"] == part(3))
                            .map_or(serde_json::json!(part(3)), |a| a["id"].clone());
                    }
                    if !part(4).is_empty() {
                        params["step"] = part(4).into();
                    }
                    _ = self.orchestrate_call("team_post", part(1), params).await?;
                }
                "todo" => {
                    let done = part(0).parse().unwrap_or(0);
                    let steps: Vec<(String, crate::Step)> = (parts.iter().skip(1).enumerate())
                        .map(|(i, text)| {
                            let step = match i.cmp(&done) {
                                std::cmp::Ordering::Less => crate::Step::Done,
                                std::cmp::Ordering::Equal => crate::Step::Active,
                                std::cmp::Ordering::Greater => crate::Step::Pending,
                            };
                            (text.to_string(), step)
                        })
                        .collect();
                    let (detail, list) = crate::plan_row(&steps);
                    self.tool("Update plan", &detail, &list, 100).await?;
                }
                "team" => {
                    let params = serde_json::json!({});
                    _ = self.orchestrate_call("team_read", "", params).await?;
                }
                "wait" | "hold" => {
                    let running = (!part(1).is_empty()).then(|| self.id("tool"));
                    if let Some(id) = &running {
                        let title = Some(part(2)).filter(|t| !t.is_empty());
                        self.tool_start(id, title.unwrap_or("Run command"), part(1))
                            .await?;
                    }
                    // `hold` names a file instead, which may read as a number (`inf`).
                    let secs = part(0).trim_end_matches('s').parse().ok();
                    let wait = secs.and_then(|s| Duration::try_from_secs_f64(s).ok());
                    let wait = wait.unwrap_or(Duration::from_secs(1));
                    let begun = tokio::time::Instant::now();
                    while match verb {
                        "wait" => begun.elapsed() < wait,
                        _ => !std::path::Path::new(part(0)).exists(),
                    } {
                        self.pause(Duration::from_millis(100)).await?;
                        self.acknowledge_steer().await?;
                    }
                    if let Some(id) = running {
                        let output = output.to_string();
                        self.emit(AgentEvent::ToolFinished {
                            id,
                            output,
                            ok: true,
                        })
                        .await?;
                    }
                }
                "ask" => {
                    let request_id = self.id("question");
                    let options = parts
                        .iter()
                        .skip(2)
                        .map(|o| {
                            let (label, about) = o.split_once(" :: ").unwrap_or((*o, ""));
                            (label.trim().to_string(), about.trim().to_string())
                        })
                        .collect();
                    self.emit(AgentEvent::PermissionRequest {
                        request_id: request_id.clone(),
                        title: "AskUserQuestion".into(),
                        detail: String::new(),
                        prompt: Some(Prompt::Questions(vec![Question {
                            question: part(1).into(),
                            header: part(0).into(),
                            options,
                            multi: false,
                            secret: false,
                        }])),
                        call: None,
                    })
                    .await?;
                    if let Reply::Answers(answers) = self.wait_reply(&request_id).await? {
                        answer = answers.into_iter().next().map(|a| a.1).unwrap_or_default();
                    }
                }
                _ if verb.is_empty() || verb.starts_with('#') => {}
                _ => {
                    self.say(&format!("The scene has a step I don't know: `{verb}`."))
                        .await?
                }
            }
            self.acknowledge_steer().await?;
        }
        Ok(())
    }

    async fn tools(&mut self) -> Step {
        self.think("I should look around before changing anything.")
            .await?;
        self.tool("Run command", "ls -la", LS_OUTPUT, 250).await?;
        self.tool("Read", "src/main.rs", MAIN_RS, 180).await?;
        self.tool("Search", "parse_args", "src/main.rs:3:    let cfg = parse_args();\nsrc/cli.rs:12:pub fn parse_args() -> Config {", 150).await?;
        self.acknowledge_steer().await?;
        self.say("The flag parsing lives in `src/cli.rs`; I'll add the `--verbose` flag there and wire it through `src/main.rs`.").await?;
        self.edit("src/cli.rs", "Applied 1 edit to src/cli.rs", 220, (9, 1))
            .await?;
        self.edit("src/main.rs", "Applied 2 edits to src/main.rs", 200, (5, 2))
            .await?;
        self.emit(AgentEvent::DiffStat {
            additions: 14,
            deletions: 3,
        })
        .await?;
        self.tool("Run command", "cargo test", TEST_OUTPUT, 600)
            .await?;
        self.say("Added a `--verbose` flag:\n\n- `src/cli.rs` parses it into `Config::verbose`\n- `src/main.rs` raises the log level when it's set\n\nAll 14 tests pass.").await
    }

    /// `simulator` (or `mock:simcheck`): an iOS app built in a shell, then installed, launched, read, tapped and
    /// pictured with Trek's simulator tools, named as Claude names MCP tools, so the thread shows
    /// what such work shows and Trek brings its Simulator tool forward. The calls are scripted:
    /// no simulator is touched. The answer describes the Threads screen of Trek's own iPhone app
    /// in its demo mode ([`SIM_CHECK`]), which is what a frame of this scene has in the simulator.
    async fn sim_check(&mut self) -> Step {
        self.tool(
            "Run command",
            "xcodebuild -project ios/Trek.xcodeproj -scheme Trek -destination 'platform=iOS Simulator,name=iPhone 17e' build",
            "** BUILD SUCCEEDED **",
            900,
        )
        .await?;
        for (tool, detail, output) in [
            ("sim_install", "Trek.app", "Installed dev.trek.TrekMobile"),
            (
                "sim_launch",
                "dev.trek.TrekMobile",
                "Launched dev.trek.TrekMobile",
            ),
            ("sim_elements", "interactive_only", SIM_CHECK_OUTLINE),
            ("sim_tap", "e4", "Tapped \"Set up the release pipeline\""),
            ("sim_tap", "e1", "Tapped \"Back\""),
            ("sim_screenshot", "", "402x874 points"),
        ] {
            self.tool(&format!("mcp__trek-simulator__{tool}"), detail, output, 300)
                .await?;
        }
        self.say(SIM_CHECK).await
    }

    /// Ask a mock sub-agent, through Trek, for a second opinion on whatever follows the keyword.
    async fn delegate(&mut self, text: &str, wait: bool) -> Step {
        let task = after_keyword(text, &["mock:consult", "mock:delegate"])
            .unwrap_or("Review how the app starts and say what you'd change.")
            .to_string();
        // `mock:delegate implement <task>`: a sub-agent that may act (and so asks), with its
        // parent's access.
        let (mode, task) = match task.strip_prefix("implement ") {
            Some(rest) => ("implement", rest.trim().to_string()),
            None => ("advise", task),
        };
        self.say("I'll get a second opinion from another model.")
            .await?;
        let id = self.id("tool");
        let title = "Second opinion";
        // Named as Claude names MCP tools.
        self.tool_start(
            &id,
            &format!("mcp__{ORCHESTRATE_SERVER}__delegate_task"),
            title,
        )
        .await?;
        let params = serde_json::json!({ "title": title, "prompt": task, "agent": format!("direct:{PROVIDER}"), "model": "mock-swift", "effort": "low", "mode": mode, "wait": wait });
        match self.ipc("delegate_task", params).await? {
            Ok(answer) => {
                let output = serde_json::to_string_pretty(&answer).unwrap_or_default();
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output,
                    ok: true,
                })
                .await?;
                match answer["result"].as_str() {
                    Some(r) if wait => {
                        self.say(&format!(
                            "The second opinion is in: {}",
                            trek_core::orchestrate::preview(r, 160)
                        ))
                        .await
                    }
                    _ => {
                        self.say("It's on it. I'll pick its answer up when it reports back.")
                            .await
                    }
                }
            }
            Err(e) => {
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output: e.clone(),
                    ok: false,
                })
                .await?;
                self.say(&format!("I couldn't get a second opinion: {e}"))
                    .await
            }
        }
    }

    /// One call to Trek's orchestration tools, as `trek-mcp orchestrate` would make it. The user
    /// can stop the turn while it waits: the call's connection is dropped.
    async fn ipc(
        &mut self,
        method: &str,
        params: serde_json::Value,
    ) -> Step<std::result::Result<serde_json::Value, String>> {
        // The staff's go on any session's channel, offered or not: Trek must refuse them itself.
        let client =
            if trek_ipc::TRANSCRIPT_TOOLS.contains(&method) || trek_ipc::staff::is_method(method) {
                self.transcript.clone()
            } else {
                self.orchestrate.clone()
            };
        let Some(client) = client else {
            return Ok(Err("Trek's sub-agent tools aren't in this session.".into()));
        };
        let (handle_tx, handle_rx) = std::sync::mpsc::channel();
        let method = method.to_string();
        let mut call = tokio::task::spawn_blocking(move || {
            let mut conn = client.connect()?;
            if let Ok(h) = conn.handle() {
                let _ = handle_tx.send(h);
            }
            conn.call(&method, &params)
        });
        loop {
            tokio::select! {
                done = &mut call => return Ok(done.unwrap_or_else(|e| Err(e.to_string()))),
                cmd = self.commands.recv() => {
                    if let Err(stop) = self.handle_midturn(cmd) {
                        if let Ok(h) = handle_rx.try_recv() {
                            let _ = h.shutdown();
                        }
                        return Err(stop);
                    }
                }
            }
        }
    }

    /// One call to Trek's orchestration tool `method`, with its row in the transcript.
    async fn orchestrate_call(
        &mut self,
        method: &str,
        detail: &str,
        params: serde_json::Value,
    ) -> Step<std::result::Result<serde_json::Value, String>> {
        let id = self.id("tool");
        self.tool_start(&id, &format!("mcp__{ORCHESTRATE_SERVER}__{method}"), detail)
            .await?;
        let answer = self.ipc(method, params).await?;
        let (output, ok) = match &answer {
            Ok(v) => (serde_json::to_string_pretty(v).unwrap_or_default(), true),
            Err(e) => (e.clone(), false),
        };
        self.emit(AgentEvent::ToolFinished { id, output, ok })
            .await?;
        Ok(answer)
    }

    /// Say back what it was asked, in its own words, and stop there.
    async fn restate(&mut self, text: &str) -> Step {
        let said = trek_core::restate::as_written(text).trim();
        let said = if said == trek_core::restate::THREAD {
            ""
        } else {
            said.trim_end_matches(['.', '?', '!'])
        };
        let ask = match said.chars().next() {
            Some(c) => format!("{}{}", c.to_lowercase(), &said[c.len_utf8()..]),
            None => "look at what we have so far".into(),
        };
        self.think("Before anything else: say back what I've been asked, and nothing more.")
            .await?;
        self.say(&format!(
            "Here's how I understand it, in my own words:\n\n- **What you want:** you'd like me to {ask}.\n- **Why it matters:** the current behaviour gets in your way, and you want it fixed at the cause rather than patched over.\n- **What I'd leave alone:** anything that isn't part of that.\n\nI haven't changed anything. Tell me if that's right and I'll go ahead."
        ))
        .await
    }

    /// An arena as Trek's instructions lay it out: ground the problem, have each candidate draft
    /// a design at once, have the judge score them blind, and synthesise.
    async fn arena(&mut self, text: &str) -> Step {
        let (said, consult) = trek_core::orchestrate::split_consult(text);
        let Some(consult) = consult else {
            return self.say("There's no arena in that message.").await;
        };
        let said = trek_core::restate::as_written(said).trim().to_string();
        self.think("Ground the problem before anyone designs: what's there now, and how callers will use it.").await?;
        self.tool(
            "Read",
            "src/webhooks.rs",
            "pub fn deliver(endpoint: &Endpoint, event: Event) -> Result<()> { … }",
            120,
        )
        .await?;
        self.tool(
            "Search",
            "deliver(",
            "src/webhooks.rs:41\nsrc/jobs/retry.rs:18\nsrc/api/events.rs:77",
            100,
        )
        .await?;
        let brief = format!(
            "{said}\n\nGround: webhooks go out one event at a time through `deliver` in src/webhooks.rs, called from the API, the retry job and the event fan-out. Endpoints belong to customers; a slow one mustn't hold up the rest. Callers want to know whether an event went, waits, or was dropped."
        );
        let letters: Vec<char> = (0..consult.consultants.len())
            .map(|i| (b'A' + i as u8) as char)
            .collect();
        self.say(&format!("Here's the ground: `deliver` in `src/webhooks.rs` has three callers, and one slow endpoint can hold up the rest. {} candidates will draft designs on their own.", consult.consultants.len())).await?;
        // As agents whose tool calls run one at a time do it: every candidate starts without
        // waiting, then each design is collected in turn while the rest draft.
        let mut started = vec![];
        for (c, letter) in consult.consultants.iter().zip(&letters) {
            let title = format!("Design {letter}");
            let call = serde_json::json!({ "title": title, "prompt": format!("mock:design {brief}"), "agent": c.agent.key(), "model": c.model, "effort": c.effort.as_str(), "mode": "advise", "wait": false });
            let v = self.orchestrate_call("delegate_task", &title, call).await?;
            match v.as_ref().ok().and_then(|v| v["id"].as_str()) {
                Some(child) => started.push((*letter, child.to_string())),
                None => {
                    return self
                        .say(&format!(
                            "The arena couldn't run: {}",
                            v.err().unwrap_or_default()
                        ))
                        .await;
                }
            }
        }
        let mut packages = vec![];
        for (letter, child) in started {
            match self
                .orchestrate_call(
                    "task_result",
                    &format!("Design {letter}"),
                    serde_json::json!({ "id": child, "wait": true }),
                )
                .await?
            {
                Ok(v) => packages.push(format!(
                    "Design {letter}:\n{}",
                    v["result"].as_str().unwrap_or("(no design)")
                )),
                Err(e) => return self.say(&format!("The arena couldn't run: {e}")).await,
            }
        }
        // The judge sees the designs by letter only.
        let Some(judge) = consult
            .judge
            .clone()
            .or_else(|| consult.consultants.first().cloned())
        else {
            return self.say("The arena has no candidates.").await;
        };
        let call = serde_json::json!({ "title": "Judge the designs", "prompt": format!("mock:judge Score these designs.\n\n{brief}\n\n{}", packages.join("\n\n")), "agent": judge.agent.key(), "model": judge.model, "effort": judge.effort.as_str(), "mode": "advise", "wait": true });
        let verdict = match self
            .orchestrate_call("delegate_task", "Judge the designs", call)
            .await?
        {
            Ok(v) => v["result"].as_str().unwrap_or_default().to_string(),
            Err(e) => return self.say(&format!("The judge couldn't run: {e}")).await,
        };
        let winner = verdict
            .lines()
            .find_map(|l| l.strip_prefix("Strongest: "))
            .unwrap_or("Design A")
            .to_string();
        let then = if consult.implement {
            "Implementing against this sketch now."
        } else {
            "I haven't changed any files."
        };
        self.say(&format!(
            "The judge scored the designs blind; **{winner} won**, and I've folded in the others' retry queue.\n\n```rust\n// Call site\nmatch limiter.admit(&endpoint) {{\n    Admit::Now => deliver(&endpoint, event)?,\n    Admit::After(wait) => queue.retry_in(wait, event),\n}}\n\npub struct Limiter {{ /* per-endpoint buckets */ }}\npub enum Admit {{ Now, After(Duration) }}\nimpl Limiter {{\n    pub fn per_endpoint(rate: u32, per: Duration) -> Self;\n    pub fn admit(&self, endpoint: &Endpoint) -> Admit;\n}}\n```\n\n{then}"
        ))
        .await?;
        if consult.implement {
            self.edit(
                "src/webhooks/limiter.rs",
                "Created src/webhooks/limiter.rs",
                160,
                (64, 0),
            )
            .await?;
            self.edit(
                "src/webhooks.rs",
                "Applied 2 edits to src/webhooks.rs",
                140,
                (9, 3),
            )
            .await?;
        }
        Ok(())
    }

    /// A design package, its approach after the model playing it.
    async fn design(&mut self) -> Step {
        let (name, shape) = match self.model.as_str() {
            "mock-deep" => (
                "Leaky bucket with a retry queue",
                "Queue::push(endpoint, event) -> Ticket",
            ),
            m if m.starts_with("relay") => (
                "Sliding window per endpoint",
                "Window::check(endpoint) -> Result<(), RetryAt>",
            ),
            _ => (
                "Token bucket per endpoint",
                "Limiter::admit(endpoint) -> Admit",
            ),
        };
        self.think("Sketch the call sites first; the types follow from them.")
            .await?;
        self.say(&format!(
            "## {name}\n\n**Call sites**\n\n```rust\nlet admit = limiter.admit(&endpoint);\n```\n\n**Core types and signatures**\n\n```rust\n{shape}\n```\n\n**Rationale:** one decision per event, made where `deliver` is called, so no caller needs to know how the limit is kept. It fails closed: an endpoint it can't place waits rather than floods."
        ))
        .await
    }

    /// Scores for the designs in `text`, by letter.
    async fn judge(&mut self, text: &str) -> Step {
        let letters: Vec<char> = text
            .lines()
            .filter_map(|l| {
                l.strip_prefix("Design ")
                    .and_then(|r| r.strip_suffix(':'))
                    .and_then(|r| r.chars().next())
            })
            .collect();
        let strongest = if letters.len() > 1 {
            letters[1]
        } else {
            letters.first().copied().unwrap_or('A')
        };
        let rows: Vec<String> = letters
            .iter()
            .map(|l| {
                let total = if *l == strongest { "4.6" } else { "3.8" };
                format!(
                    "| {l} | {} | {} | 4 | {} | 4 | {total} |",
                    if *l == strongest { 5 } else { 4 },
                    if *l == strongest { 5 } else { 3 },
                    if *l == strongest { 5 } else { 4 }
                )
            })
            .collect();
        self.think("Score each against the rubric, without knowing who wrote it.")
            .await?;
        self.say(&format!(
            "Strongest: Design {strongest}\n\nIts interface is one call deep and fails closed. The others' retry queue is worth keeping.\n\n| Design | Call sites | Depth | Simplicity | Failure | Fit | Score |\n| --- | --- | --- | --- | --- | --- | --- |\n{}",
            rows.join("\n")
        ))
        .await
    }

    /// Where the mock keeps the verification skill it sets up, in the session's folder.
    const VERIFY_SKILL: &'static str = ".agents/skills/verify-app";

    /// Build a small verification skill in the session's folder (for real): SKILL.md marked for
    /// Trek, a CLI, and a Feature Map. Then run its check.
    async fn setup_verification(&mut self) -> Step {
        let dir = self.cwd.join(Self::VERIFY_SKILL);
        let cli = format!("./{}/scripts/{VERIFY_CLI}", Self::VERIFY_SKILL);
        let script = format!("scripts/{VERIFY_CLI}");
        self.think("Learn how the app runs, then build the lever: a CLI first, the notes after.")
            .await?;
        self.tool(
            "Read",
            "README.md",
            "# The app\n\nRun it with `cargo run`.",
            120,
        )
        .await?;
        let files: [(&str, String, bool); 4] = [
            ("SKILL.md", format!("---\nname: verify-app\ndescription: Drive, debug and verify the app. Use it to check any change works before calling it done.\nmetadata:\n  trek: verification\n  cli: {cli}\n---\n\n# Verify the app\n\nRun `{cli} check` before calling a change done. `{cli} --help` lists every command.\n\nThe Feature Map is in references/features/README.md.\n"), false),
            (&script, VERIFY_CLI_SCRIPT.to_string(), true),
            ("references/features/README.md", "# Feature Map\n\n- [Notes](notes.md): write and find notes.\n".to_string(), false),
            ("references/features/notes.md", "# Notes\n\nWrite and find notes. Reach it from the sidebar's Notes item, or `app open notes`.\n".to_string(), false),
        ];
        for (path, body, exec) in files {
            let id = self.id("tool");
            let full = dir.join(path);
            self.tool_start(&id, "Write", &full.display().to_string())
                .await?;
            let wrote = full
                .parent()
                .map(|p| std::fs::create_dir_all(p))
                .transpose()
                .and_then(|_| std::fs::write(&full, &body));
            // Windows has no execute bit: nothing to set.
            #[cfg(unix)]
            if exec && wrote.is_ok() {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(&full, std::fs::Permissions::from_mode(0o755));
            }
            #[cfg(not(unix))]
            let _ = exec;
            self.emit(AgentEvent::ToolLines {
                id: id.clone(),
                added: body.lines().count() as u32,
                removed: 0,
            })
            .await?;
            let (output, ok) = match wrote {
                Ok(()) => (format!("Wrote {path}"), true),
                Err(e) => (format!("Couldn't write {path}: {e}"), false),
            };
            self.emit(AgentEvent::ToolFinished { id, output, ok })
                .await?;
            self.pause(paced(60)).await?;
        }
        let passed = self.run(&format!("{} check --json", typed(&cli))).await?;
        let check = if passed {
            "`check` passes."
        } else {
            "`check` fails for now: see its output above."
        };
        self.say(&format!("The verification skill is in `{}`: a CLI (`{cli}`) with `check`, `open` and `screenshot`, and a Feature Map. {check}", Self::VERIFY_SKILL)).await
    }

    /// Touch the verification skill up: run it, and add what the Feature Map lacks.
    async fn maintain_verification(&mut self) -> Step {
        let skill = self.cwd.join(Self::VERIFY_SKILL);
        let map = skill.join("references/features/README.md");
        let read = std::fs::read_to_string(skill.join("SKILL.md"))
            .unwrap_or_else(|e| format!("Couldn't read it: {e}"));
        self.tool(
            "Read",
            &skill.join("SKILL.md").display().to_string(),
            &read,
            100,
        )
        .await?;
        let Ok(before) = std::fs::read_to_string(&map) else {
            return self
                .say("There's no verification skill here to maintain yet: it has no Feature Map.")
                .await;
        };
        let cli = format!("./{}/scripts/{VERIFY_CLI}", Self::VERIFY_SKILL);
        let passed = self.run(&format!("{} check --json", typed(&cli))).await?;
        let line = "- [Settings](settings.md): the app's preferences.\n";
        if !before.contains(line) {
            let id = self.id("tool");
            self.tool_start(&id, "Edit", &map.display().to_string())
                .await?;
            let _ = std::fs::write(&map, format!("{before}{line}"));
            let _ = std::fs::write(
                map.with_file_name("settings.md"),
                "# Settings\n\nThe app's preferences. Reach them with ⌘, or `app open settings`.\n",
            );
            self.emit(AgentEvent::ToolLines {
                id: id.clone(),
                added: 1,
                removed: 0,
            })
            .await?;
            self.emit(AgentEvent::ToolFinished {
                id,
                output: "Applied 1 edit".into(),
                ok: true,
            })
            .await?;
        }
        let check = if passed {
            "`check` passes"
        } else {
            "`check` fails on the app as it is (see above)"
        };
        self.say(&format!("The verification skill is up to date: {check}, and the Feature Map has the Settings screen now.")).await
    }

    /// Change `src/notes.rs` in the session's folder (`broken`: leaving a `todo!()` in it), then
    /// check the change with the verification CLI Trek named for the project. Both for real.
    async fn verify(&mut self, broken: bool) -> Step {
        // The verification note names its CLI in "(`…`)"; the visualization and artifact notes
        // every session carries come first and are no place to look.
        let notes = self.instructions.as_deref().map(|i| {
            i.replace(trek_core::visualization::AGENT_INSTRUCTIONS, "")
                .replace(trek_core::artifact::AGENT_INSTRUCTIONS, "")
        });
        let cli = notes
            .as_deref()
            .and_then(|i| i.split_once("(`"))
            .and_then(|(_, rest)| rest.split_once('`'))
            .map(|(cli, _)| cli.to_string());
        let Some(cli) = cli else {
            return self.say("This project has no verification skill yet, so there's nothing to check the change with.").await;
        };
        let body = if broken {
            "pub fn load() -> Vec<String> {\n    todo!()\n}\n"
        } else {
            "pub fn load() -> Vec<String> {\n    Vec::new()\n}\n"
        };
        let path = self.cwd.join("src/notes.rs");
        let id = self.id("tool");
        self.tool_start(&id, "Edit", "src/notes.rs").await?;
        let wrote =
            std::fs::create_dir_all(self.cwd.join("src")).and_then(|_| std::fs::write(&path, body));
        self.emit(AgentEvent::ToolLines {
            id: id.clone(),
            added: 3,
            removed: 0,
        })
        .await?;
        let (output, ok) = match wrote {
            Ok(()) => ("Applied 1 edit to src/notes.rs".to_string(), true),
            Err(e) => (format!("Couldn't write src/notes.rs: {e}"), false),
        };
        self.emit(AgentEvent::ToolFinished { id, output, ok })
            .await?;
        let cli = typed(&cli);
        if self.run(&format!("{cli} check --json")).await? {
            self.say(&format!("Changed `src/notes.rs` and verified it with `{cli} check`: build, launch and the smoke run pass.")).await
        } else {
            self.say(&format!(
                "Changed `src/notes.rs`, but `{cli} check` fails: it's not done until that passes."
            ))
            .await
        }
    }

    /// Run `command` in the session's folder, for real, as a command row with what it printed.
    /// Whether it succeeded. On Windows through cmd.exe, as written (`/s` and the outer quotes
    /// make it take the line literally, as Trek's own executor does).
    async fn run(&mut self, command: &str) -> Step<bool> {
        let id = self.id("tool");
        self.tool_start(&id, "Run command", command).await?;
        #[cfg(unix)]
        let mut sh = {
            let mut sh = tokio::process::Command::new("/bin/sh");
            sh.arg("-c").arg(command);
            sh
        };
        #[cfg(windows)]
        let mut sh = {
            let mut sh = trek_core::procs::async_command("cmd.exe");
            sh.raw_arg(format!("/d /s /c \"{command}\""));
            sh
        };
        sh.current_dir(&self.cwd);
        let out = crate::output_group(&mut sh, None, std::time::Duration::from_secs(600)).await;
        let (output, ok) = match out {
            Ok(o) => (
                format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                )
                .trim_end()
                .to_string(),
                o.status.success(),
            ),
            Err(e) => (format!("Couldn't run it: {e}"), false),
        };
        self.pause(paced(100)).await?;
        self.emit(AgentEvent::ToolFinished { id, output, ok })
            .await?;
        Ok(ok)
    }

    /// Add a line to `file` (`NOTES.md` unless named) in the session's folder: a real change,
    /// for worktree reviews and Keep / Undo.
    async fn write(&mut self, file: &str) -> Step {
        let path = self.cwd.join(file);
        // A file it can't read is left alone, not overwritten.
        let before = match in_folder(file).then(|| std::fs::read_to_string(&path)) {
            None => Err(format!("{file} isn't in the session's folder")),
            Some(Ok(t)) => Ok(t),
            Some(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
            Some(Err(e)) => Err(format!("Couldn't read {file}: {e}")),
        };
        let id = self.id("tool");
        self.tool_start(&id, "Edit", file).await?;
        self.pause(paced(150)).await?;
        let before = match before {
            Ok(b) => b,
            Err(output) => return self.edit_failed(id, output).await,
        };
        let n = before.lines().filter(|l| l.starts_with("- ")).count() + 1;
        let text = if before.is_empty() {
            format!("# Notes\n\n- Note {n}\n")
        } else {
            format!("{before}- Note {n}\n")
        };
        let (output, ok) = match std::fs::write(&path, &text) {
            Ok(()) => (format!("Wrote note {n} to {file}"), true),
            Err(e) => (format!("Couldn't write {file}: {e}"), false),
        };
        let added = (text.lines().count() - before.lines().count()) as i64;
        if ok {
            self.emit(AgentEvent::ToolLines {
                id: id.clone(),
                added: added as u32,
                removed: 0,
            })
            .await?;
        }
        self.emit(AgentEvent::ToolFinished { id, output, ok })
            .await?;
        self.emit(AgentEvent::DiffStat {
            additions: added,
            deletions: 0,
        })
        .await?;
        self.say(&format!("Added note {n} to `{file}`.")).await
    }

    /// Make a small Trek plugin, as an agent following the `trek-plugin` skill does: its folder
    /// in Trek's plugins folder with a manifest and a page, which the running Trek reads within
    /// a couple of seconds (it asks for no permissions, so it's on at once).
    async fn plugin(&mut self) -> Step {
        let dir = trek_core::plugins::dir().join(PLUGIN_ID);
        let files = [
            ("plugin.toml", PLUGIN_MANIFEST),
            ("pages/trail-notes/index.html", PLUGIN_PAGE),
        ];
        for (rel, text) in files {
            let id = self.id("tool");
            self.tool_start(&id, "Write", &format!("plugins/{PLUGIN_ID}/{rel}"))
                .await?;
            self.pause(paced(150)).await?;
            let path = dir.join(rel);
            let wrote = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, text));
            let (output, ok) = match wrote {
                Ok(()) => (format!("Wrote {rel}"), true),
                Err(e) => (format!("Couldn't write {rel}: {e}"), false),
            };
            self.emit(AgentEvent::ToolFinished { id, output, ok })
                .await?;
        }
        // Turned on as `trek plugin enable` does it: it asks for nothing, so nothing waits.
        let plugins = trek_core::plugins::dir();
        let mut out = Vec::new();
        trek_core::plugins::cli::run(&["enable".into(), PLUGIN_ID.into()], &plugins, &mut out);
        self.say(
            "I made a plugin, **Trail notes**: a page in the sidebar's Pages group for jotting waypoints, kept between launches, and a chip in each thread's header. It asks for no permissions, so it's on. Turn it off or remove it in Settings › Plugins.",
        )
        .await
    }

    /// Write a look as a plugin (the trek-theme skill's folder), turn it on as `trek plugin
    /// enable` does and ask Trek to switch to it, as an agent does.
    /// A tool call `title` (`detail`) that fails with `output`, then `answer`.
    async fn refused_call(
        &mut self,
        title: &str,
        detail: &str,
        output: &str,
        answer: &str,
    ) -> Step {
        let id = self.id("tool");
        self.tool_start(&id, title, detail).await?;
        self.pause(paced(150)).await?;
        self.emit(AgentEvent::ToolFinished {
            id,
            output: output.to_string(),
            ok: false,
        })
        .await?;
        self.say(answer).await
    }

    async fn look(&mut self) -> Step {
        let dir = trek_core::plugins::dir().join(LOOK_ID);
        let files = [("plugin.toml", LOOK_MANIFEST), ("look.toml", LOOK_FILE)];
        for (rel, text) in files {
            let id = self.id("tool");
            self.tool_start(&id, "Write", &format!("plugins/{LOOK_ID}/{rel}"))
                .await?;
            self.pause(paced(150)).await?;
            let path = dir.join(rel);
            let wrote = path
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, text));
            let (output, ok) = match wrote {
                Ok(()) => (format!("Wrote {rel}"), true),
                Err(e) => (format!("Couldn't write {rel}: {e}"), false),
            };
            self.emit(AgentEvent::ToolFinished { id, output, ok })
                .await?;
        }
        let plugins = trek_core::plugins::dir();
        let mut out = Vec::new();
        trek_core::plugins::cli::run(&["enable".into(), LOOK_ID.into()], &plugins, &mut out);
        let themes = trek_core::themes::dir();
        let _ = std::fs::create_dir_all(&themes);
        let _ = std::fs::write(themes.join(trek_core::themes::APPLY_FILE), LOOK_ID);
        self.say(
            "I made a look, **Dusk**, as a plugin: violet evening light, answers in a serif. It asks for no permissions, so it's on, and Trek is switching to it. Settings › Plugins turns it off, back on, or deletes it.",
        )
        .await
    }

    /// Edit `lines` (1-based, inclusive) of `path` in place, as ⌘K asks: each line gets a
    /// `// edited` mark. A real change, for inline edits' pending hunks.
    async fn inline_edit(&mut self, path: &str, lines: (u32, u32)) -> Step {
        let file = self.cwd.join(path);
        let before = match in_folder(path).then(|| std::fs::read_to_string(&file)) {
            None => Err(format!("{path} isn't in the session's folder")),
            Some(Ok(t)) => Ok(t),
            Some(Err(e)) => Err(format!("Couldn't read {path}: {e}")),
        };
        let before = match before {
            Ok(b) => b,
            Err(output) => {
                let id = self.id("tool");
                self.tool_start(&id, "Edit", path).await?;
                return self.edit_failed(id, output).await;
            }
        };
        let (a, b) = (lines.0.max(1) as usize, lines.1.max(lines.0) as usize);
        let text: String = before
            .split_inclusive('\n')
            .enumerate()
            .map(|(i, l)| {
                if (a..=b).contains(&(i + 1)) {
                    let (body, end) = l.strip_suffix('\n').map_or((l, ""), |b| (b, "\n"));
                    format!("{body} // edited{end}")
                } else {
                    l.to_string()
                }
            })
            .collect();
        let id = self.id("tool");
        self.tool_start(&id, "Edit", path).await?;
        self.pause(paced(150)).await?;
        let (output, ok) = match std::fs::write(&file, &text) {
            Ok(()) => (format!("Edited {path}"), true),
            Err(e) => (format!("Couldn't edit {path}: {e}"), false),
        };
        let n = (b + 1 - a) as u32;
        if ok {
            self.emit(AgentEvent::ToolLines {
                id: id.clone(),
                added: n,
                removed: n,
            })
            .await?;
        }
        self.emit(AgentEvent::ToolFinished { id, output, ok })
            .await?;
        let which = if a == b {
            format!("line {a}")
        } else {
            format!("lines {a}–{b}")
        };
        self.say(&format!("Edited {which} of `{path}`.")).await
    }

    /// An edit that didn't happen: the tool fails with `output`, and the turn says so.
    async fn edit_failed(&mut self, id: String, output: String) -> Step {
        self.emit(AgentEvent::ToolFinished {
            id,
            output: output.clone(),
            ok: false,
        })
        .await?;
        self.say(&format!("I left it alone: {output}.")).await
    }

    async fn agents(&mut self, after: Option<Duration>) -> Step {
        let after = after.unwrap_or_else(|| paced(6_000));
        self.say("I'll send two scouts ahead: one maps the HTTP routes, the other audits error handling.").await?;
        let scouts = [
            (
                "Map the HTTP routes",
                "Reading src/routes.rs",
                ("Read", "src/routes.rs"),
            ),
            (
                "Audit error handling",
                "Searching for unwrap()",
                ("Search", "unwrap()"),
            ),
        ];
        let mut ids = vec![];
        for (description, ..) in scouts {
            let id = self.id("agent");
            self.tool_start(&id, "Subagent", description).await?;
            self.emit(AgentEvent::Task {
                id: id.clone(),
                description: Some(description.into()),
                activity: None,
                tool_uses: None,
                done: None,
            })
            .await?;
            self.emit(AgentEvent::TaskLog {
                task: id.clone(),
                entry: TaskEntry::Prompt(format!(
                    "{description}. Read what you need, change nothing, and report what you find."
                )),
            })
            .await?;
            self.background.add(BackgroundTask {
                id: id.clone(),
                kind: BackgroundKind::Agent,
                title: description.into(),
                call: Some(id.clone()),
                readable: false,
                stoppable: true,
            });
            ids.push(id);
        }
        self.emit(self.background.event()).await?;
        for id in &ids {
            self.emit(AgentEvent::ToolFinished {
                id: id.clone(),
                output: "Async agent launched successfully.".into(),
                ok: true,
            })
            .await?;
        }
        self.say("Both scouts are out. I'll pull their findings together when they report back.")
            .await?;
        self.finish().await?;
        // The turn is over; the scouts work on, and the agent takes a turn of its own once they're
        // back (none if they were all stopped). Meanwhile the session takes messages as usual.
        let (jobs, events, note) = (
            self.background.clone(),
            self.events.clone(),
            self.note.clone(),
        );
        tokio::spawn(async move {
            let send = |ev: AgentEvent| events.try_send(ev).is_ok();
            for (i, id) in ids.iter().enumerate() {
                tokio::time::sleep(after / 3).await;
                let (_, activity, (title, detail)) = scouts[i];
                if jobs.running(id) {
                    send(AgentEvent::TaskStep {
                        task: id.clone(),
                        title: title.into(),
                        detail: detail.into(),
                    });
                    send(AgentEvent::TaskLog {
                        task: id.clone(),
                        entry: TaskEntry::Call {
                            id: format!("{id}-step"),
                            title: title.into(),
                            detail: detail.into(),
                        },
                    });
                    send(AgentEvent::Task {
                        id: id.clone(),
                        description: None,
                        activity: Some(activity.into()),
                        tool_uses: Some(2 + i as u64 * 3),
                        done: None,
                    });
                }
            }
            let mut back = 0;
            for id in ids {
                tokio::time::sleep(after / 3).await;
                // Stopped on request: it's off the list already, and says nothing more.
                let done = jobs.remove(&id);
                send(AgentEvent::Task {
                    id: id.clone(),
                    description: None,
                    activity: None,
                    tool_uses: None,
                    done: Some(done),
                });
                if done {
                    back += 1;
                    send(AgentEvent::TaskLog {
                        task: id.clone(),
                        entry: TaskEntry::Text("Found what it was sent for.".into()),
                    });
                    send(jobs.event());
                    send(AgentEvent::ToolFinished {
                        id,
                        output: "Found what it was sent for.".into(),
                        ok: true,
                    });
                }
            }
            if back > 0 {
                let _ = note.send(Note::Scouts).await;
            }
        });
        Ok(())
    }

    /// `mock:resume [after]`: as Claude Code does it, a sub-agent of its own that had finished
    /// (its earlier run is in the transcript) woken again by a message (`SendMessage`), which it
    /// works under from then on, beside one launched fresh in the background. The fresh one
    /// reports after `after`, the woken one after twice that.
    async fn resumed_agents(&mut self, after: Option<Duration>) -> Step {
        let after = after.unwrap_or_else(|| paced(20_000));
        let first = "Launch video research and production";
        // Its earlier run, long done.
        let earlier = self.id("agent");
        self.tool_start(&earlier, "Subagent", first).await?;
        self.emit(AgentEvent::Task {
            id: earlier.clone(),
            description: Some(first.into()),
            activity: None,
            tool_uses: None,
            done: None,
        })
        .await?;
        self.emit(AgentEvent::Task {
            id: earlier.clone(),
            description: None,
            activity: None,
            tool_uses: Some(14),
            done: Some(true),
        })
        .await?;
        self.emit(AgentEvent::ToolFinished {
            id: earlier.clone(),
            output: "Round one is cut: two takes, 38 s each.".into(),
            ok: true,
        })
        .await?;
        self.say("Round one is in. Now a theme scout, and round two for the video.")
            .await?;
        // One launched fresh, in the background.
        let fresh = self.id("agent");
        let second = "Trek themes: widgets and pages";
        self.tool_start(&fresh, "Subagent", second).await?;
        self.emit(AgentEvent::Task {
            id: fresh.clone(),
            description: Some(second.into()),
            activity: None,
            tool_uses: None,
            done: None,
        })
        .await?;
        self.emit(AgentEvent::TaskLog {
            task: fresh.clone(),
            entry: TaskEntry::Prompt("Theme the widgets and pages.".into()),
        })
        .await?;
        self.background.add(BackgroundTask {
            id: format!("{fresh}-task"),
            kind: BackgroundKind::Agent,
            title: second.into(),
            call: Some(fresh.clone()),
            readable: false,
            stoppable: true,
        });
        self.emit(AgentEvent::ToolFinished {
            id: fresh.clone(),
            output: "Async agent launched successfully.".into(),
            ok: true,
        })
        .await?;
        // The earlier one woken by a message, under the message's call.
        let woken = self.id("message");
        self.tool_start(&woken, "SendMessage", "Round two from six references")
            .await?;
        self.emit(AgentEvent::Task {
            id: woken.clone(),
            description: Some(first.into()),
            activity: None,
            tool_uses: None,
            done: None,
        })
        .await?;
        self.emit(AgentEvent::TaskLog {
            task: woken.clone(),
            entry: TaskEntry::Prompt("Cut round two from the six references.".into()),
        })
        .await?;
        self.emit(AgentEvent::TaskResumed {
            id: woken.clone(),
            of: Some(earlier),
        })
        .await?;
        self.background.add(BackgroundTask {
            id: format!("{woken}-task"),
            kind: BackgroundKind::Agent,
            title: first.into(),
            call: Some(woken.clone()),
            readable: false,
            stoppable: true,
        });
        self.emit(self.background.event()).await?;
        self.emit(AgentEvent::ToolFinished {
            id: woken.clone(),
            output: r#"{"success":true,"message":"Resuming agent"}"#.into(),
            ok: true,
        })
        .await?;
        self.say("Both are at work. I'll pull it together when they report back.")
            .await?;
        self.finish().await?;
        let (jobs, events, note) = (
            self.background.clone(),
            self.events.clone(),
            self.note.clone(),
        );
        tokio::spawn(async move {
            let send = |ev: AgentEvent| events.try_send(ev).is_ok();
            let steps = [
                (
                    &fresh,
                    ("Read", "crates/trek-app/src/themes.rs"),
                    "Reading themes.rs",
                ),
                (
                    &woken,
                    ("Run command", "ffmpeg -i round2.mov"),
                    "Rendering round two",
                ),
            ];
            for (n, (id, (title, detail), activity)) in steps.into_iter().enumerate() {
                tokio::time::sleep(after / 4).await;
                if jobs.running(&format!("{id}-task")) {
                    send(AgentEvent::TaskStep {
                        task: id.clone(),
                        title: title.into(),
                        detail: detail.into(),
                    });
                    send(AgentEvent::TaskLog {
                        task: id.clone(),
                        entry: TaskEntry::Call {
                            id: format!("{id}-step"),
                            title: title.into(),
                            detail: detail.into(),
                        },
                    });
                    send(AgentEvent::Task {
                        id: id.clone(),
                        description: None,
                        activity: Some(activity.into()),
                        tool_uses: Some(3 + n as u64),
                        done: None,
                    });
                }
            }
            let mut back = 0;
            for (id, wait, answer) in [
                (fresh, after / 2, "The widgets and pages follow the theme."),
                (woken, after, "Round two is cut."),
            ] {
                tokio::time::sleep(wait).await;
                let done = jobs.remove(&format!("{id}-task"));
                send(AgentEvent::Task {
                    id: id.clone(),
                    description: None,
                    activity: None,
                    tool_uses: None,
                    done: Some(done),
                });
                if done {
                    back += 1;
                    send(jobs.event());
                    send(AgentEvent::ToolFinished {
                        id,
                        output: answer.into(),
                        ok: true,
                    });
                }
            }
            if back > 0 {
                let _ = note.send(Note::Scouts).await;
            }
        });
        Ok(())
    }

    /// `mock:task`: a sub-agent of its own (Claude's `Task`, in the foreground) that the turn
    /// waits on while it works, reporting its steps as it goes.
    async fn task(&mut self, total: Duration) -> Step {
        self.say("I'll have a sub-agent survey the tests while I wait for it.")
            .await?;
        let id = self.id("agent");
        let description = "Survey the test suite";
        self.tool_start(&id, "Subagent", description).await?;
        self.emit(AgentEvent::Task {
            id: id.clone(),
            description: Some(description.into()),
            activity: None,
            tool_uses: None,
            done: None,
        })
        .await?;
        let log = |entry: TaskEntry| AgentEvent::TaskLog {
            task: id.clone(),
            entry,
        };
        self.emit(log(TaskEntry::Prompt(
            "Survey the test suite: how many tests there are, in which files, and which are ignored. Report the counts.".into(),
        )))
        .await?;
        self.emit(log(TaskEntry::Text(
            "I'll start with the route tests, then count the rest.".into(),
        )))
        .await?;
        let steps = [
            ("Read", "tests/routes.rs", "Reading tests/routes.rs"),
            ("Search", "#[test]", "Searching for #[test]"),
            (
                "Run command",
                "cargo test --no-run",
                "Running cargo test --no-run",
            ),
        ];
        for (i, (title, detail, activity)) in steps.into_iter().enumerate() {
            self.pause(total / steps.len() as u32).await?;
            if self.sub_stopped.contains(&id) {
                self.emit(AgentEvent::Task {
                    id: id.clone(),
                    description: None,
                    activity: None,
                    tool_uses: None,
                    done: Some(false),
                })
                .await?;
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output: "Stopped by the user.".into(),
                    ok: false,
                })
                .await?;
                return self
                    .say("The sub-agent was stopped before it finished.")
                    .await;
            }
            let call = format!("{id}-{i}");
            self.emit(AgentEvent::TaskStep {
                task: id.clone(),
                title: title.into(),
                detail: detail.into(),
            })
            .await?;
            self.emit(log(TaskEntry::Call {
                id: call.clone(),
                title: title.into(),
                detail: detail.into(),
            }))
            .await?;
            self.emit(log(TaskEntry::Result {
                id: call,
                output: match i {
                    0 => {
                        "#[test] fn lists_routes() { … }\n#[test] fn rejects_unknown() { … }".into()
                    }
                    1 => "212 matches in 18 files".into(),
                    _ => "Finished `test` profile; 18 test binaries built".into(),
                },
                ok: true,
            }))
            .await?;
            self.emit(AgentEvent::Task {
                id: id.clone(),
                description: None,
                activity: Some(activity.into()),
                tool_uses: Some(i as u64 + 1),
                done: None,
            })
            .await?;
        }
        self.emit(AgentEvent::Task {
            id: id.clone(),
            description: None,
            activity: None,
            tool_uses: None,
            done: Some(true),
        })
        .await?;
        self.emit(log(TaskEntry::Text(
            "212 tests across 18 files; 3 are ignored.".into(),
        )))
        .await?;
        self.emit(AgentEvent::ToolFinished {
            id,
            output: "212 tests across 18 files; 3 are ignored.".into(),
            ok: true,
        })
        .await?;
        self.say("The sub-agent counted 212 tests across 18 files, 3 of them ignored.")
            .await
    }

    /// `mock:pair`: two sub-agents on the same task, through Trek; the turn ends while they work.
    async fn pair(&mut self, text: &str) -> Step {
        let task = after_keyword(text, &["mock:pair"])
            .unwrap_or("Review how the app starts.")
            .to_string();
        self.say("I'll ask two models at once.").await?;
        for title in ["First opinion", "Second opinion"] {
            let id = self.id("tool");
            self.tool_start(
                &id,
                &format!("mcp__{ORCHESTRATE_SERVER}__delegate_task"),
                title,
            )
            .await?;
            let params = serde_json::json!({ "title": title, "prompt": task, "agent": format!("direct:{PROVIDER}"), "model": "mock-swift", "effort": "low", "mode": "advise" });
            let (output, ok) = match self.ipc("delegate_task", params).await? {
                Ok(answer) => (
                    serde_json::to_string_pretty(&answer).unwrap_or_default(),
                    true,
                ),
                Err(e) => (e, false),
            };
            self.emit(AgentEvent::ToolFinished { id, output, ok })
                .await?;
        }
        self.say("Both are on it. I'll compare what they say when they report back.")
            .await
    }

    /// `mock:start-thread`: a thread of the user's own for whatever follows the keyword, started
    /// through Trek; with `wait`, its answer read back once it's done. With `machine`, on another
    /// computer paired with Trek, in its copy of this thread's project.
    async fn start_thread(
        &mut self,
        text: &str,
        worktree: bool,
        wait: bool,
        machine: bool,
    ) -> Step {
        let task = after_keyword(
            text,
            &[
                "mock:start-machine-thread-wait",
                "mock:start-machine-thread",
                "mock:start-thread-wait",
                "mock:start-worktree-thread",
                "mock:start-thread",
            ],
        )
        .unwrap_or("Find the slowest tests and say why they're slow.")
        .to_string();
        self.say("That's separate work: I'll start a thread of its own for it.")
            .await?;
        let title = "Speed up the slow tests";
        let mut params = serde_json::json!({ "title": title, "prompt": task, "agent": format!("direct:{PROVIDER}"), "model": "mock-swift", "worktree": worktree });
        if machine {
            let listed = match self.ipc("list_threads", serde_json::json!({})).await? {
                Ok(v) => v,
                Err(e) => {
                    return self
                        .say(&format!("I couldn't list the computers: {e}"))
                        .await;
                }
            };
            let machines = listed["machines"].as_array().cloned().unwrap_or_default();
            let Some(pick) = machines
                .iter()
                .find(|m| m["starts_threads"].as_bool() == Some(true))
                .or_else(|| machines.first())
            else {
                return self
                    .say("No other computer is paired with Trek, so I'll leave it here.")
                    .await;
            };
            params["machine"] = pick["name"].clone();
        }
        let started = match self.orchestrate_call("start_thread", title, params).await? {
            Ok(v) => v,
            Err(e) => return self.say(&format!("I couldn't start the thread: {e}")).await,
        };
        let id = started["id"].as_str().unwrap_or_default().to_string();
        let on = started["machine"]
            .as_str()
            .map(|m| format!(" on {m}"))
            .unwrap_or_default();
        if !wait {
            return self
                .say(&format!(
                    "Started “{title}”{on}: it's in your sidebar, and I'll keep an eye on it."
                ))
                .await;
        }
        match self
            .orchestrate_call(
                "read_thread",
                title,
                serde_json::json!({ "id": id, "wait": true }),
            )
            .await?
        {
            Ok(v) => {
                let answer = v["answer"].as_str().unwrap_or("(nothing yet)");
                self.say(&format!(
                    "The thread is {}: {}",
                    v["status"].as_str().unwrap_or("?"),
                    trek_core::orchestrate::preview(answer, 160)
                ))
                .await
            }
            Err(e) => self.say(&format!("I couldn't read the thread: {e}")).await,
        }
    }

    /// `mock:thread-status`: how the first thread `list_threads` lists stands, as Trek says.
    async fn thread_status(&mut self) -> Step {
        let threads = match self.ipc("list_threads", serde_json::json!({})).await? {
            Ok(v) => v,
            Err(e) => return self.say(&format!("I couldn't list my threads: {e}")).await,
        };
        let Some(last) = threads["threads"]
            .as_array()
            .and_then(|t| t.iter().find(|t| t["sub_agent"] != true))
        else {
            return self.say("I haven't started a thread to check on.").await;
        };
        let title = last["title"].as_str().unwrap_or("the thread").to_string();
        let params = serde_json::json!({ "id": last["id"].clone() });
        match self
            .orchestrate_call("thread_status", &title, params)
            .await?
        {
            Ok(v) => {
                let on = v["machine"]
                    .as_str()
                    .map(|m| format!(" on {m}"))
                    .unwrap_or_default();
                let more = v["latest_step"]
                    .as_str()
                    .or(v["preview"].as_str())
                    .map(|s| format!(": {}", trek_core::orchestrate::preview(s, 160)))
                    .unwrap_or_default();
                self.say(&format!(
                    "“{title}”{on} is {}{more}",
                    v["status"].as_str().unwrap_or("?")
                ))
                .await
            }
            Err(e) => {
                self.say(&format!("I couldn't check on “{title}”: {e}"))
                    .await
            }
        }
    }

    /// `mock:tell [after_turn|stop_first] <message>`: the message goes to the first thread
    /// `list_threads` lists (one at work, or the last to finish), through Trek, and it says what Trek answered.
    /// `mock:tell-other`: to the first of the project's, which it needn't have started.
    async fn tell(&mut self, text: &str) -> Step {
        let rest = after_keyword(text, &["mock:tell-other", "mock:tell"])
            .unwrap_or("Skip the docs for now.");
        let scope = match text.trim_start().starts_with("mock:tell-other") {
            true => "project",
            false => "mine",
        };
        let (when, message) = match rest.split_once(char::is_whitespace) {
            Some((w @ ("now" | "after_turn" | "stop_first"), m)) => (Some(w), m.trim()),
            _ => (None, rest),
        };
        let mut params = serde_json::json!({ "prompt": message });
        if let Some(w) = when {
            params["when"] = w.into();
        }
        let threads = match self
            .ipc("list_threads", serde_json::json!({ "scope": scope }))
            .await?
        {
            Ok(v) => v,
            Err(e) => return self.say(&format!("I couldn't list my threads: {e}")).await,
        };
        let Some(last) = threads["threads"].as_array().and_then(|t| {
            // A thread it handed its work to isn't one it may message.
            t.iter()
                .find(|t| t["sub_agent"] != true && t["relation"] != "handed_off_to")
        }) else {
            return self.say("I haven't started a thread to tell.").await;
        };
        params["id"] = last["id"].clone();
        let title = last["title"].as_str().unwrap_or("the thread").to_string();
        match self
            .orchestrate_call("send_to_thread", &title, params)
            .await?
        {
            Ok(v) => {
                let note = v["note"].as_str().unwrap_or("Sent.");
                self.say(&format!("I told “{title}”. {note}")).await
            }
            Err(e) => self.say(&format!("I couldn't tell “{title}”: {e}")).await,
        }
    }

    /// `mock:handoff`: the work goes to a fresh thread, with a brief whose next step is whatever
    /// follows the keyword.
    async fn handoff(&mut self, text: &str) -> Step {
        let next = after_keyword(text, &["mock:handoff"])
            .unwrap_or("Run the parser's tests and fix what fails.")
            .to_string();
        self.say("My context is nearly full, so I'll hand this over to a fresh thread.")
            .await?;
        let brief = format!(
            "Goal: refactor the request parser in src/parser.rs.\nDone: split tokenising from parsing; the existing tests pass.\nDecisions: keep the public API as it is.\nFiles: src/parser.rs, src/lexer.rs.\nNext: {next}"
        );
        let params = serde_json::json!({ "brief": brief, "title": "Finish the parser refactor" });
        match self
            .orchestrate_call("handoff", "Finish the parser refactor", params)
            .await?
        {
            Ok(_) => {
                self.say("Handed off: the work goes on in the new thread.")
                    .await
            }
            Err(e) => self.say(&format!("I couldn't hand off: {e}")).await,
        }
    }

    /// `mock:background <id> [WxH] [app] [waiting]`: steps of computer use in window `id`, each a
    /// tool row and a report to Trek (`trek_ipc::COMPUTER_ACTIVITY`) as `trek-mcp computer` sends
    /// in the background; `waiting` first waits a while for the user to leave the app, as it does
    /// when they're using it. Nothing is clicked or typed for real.
    async fn background_use(&mut self, text: &str) -> Step {
        let mut args: Vec<&str> = after_keyword(text, &["mock:background"])
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        let waits = args.last() == Some(&"waiting");
        if waits {
            args.pop();
        }
        let Some(id) = args.first().and_then(|a| a.parse::<i64>().ok()) else {
            return self
                .say("Which window? `mock:background <window id> [WxH] [app]`.")
                .await;
        };
        let (w, h) = args
            .get(1)
            .and_then(|s| s.split_once('x'))
            .and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
            .unwrap_or((800., 600.));
        let app = args
            .get(2..)
            .map(|a| a.join(" "))
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| "Safari".into());
        self.think("I'll check the page in its own window, behind the user's.")
            .await?;
        let window = serde_json::json!({"id": id, "pid": 0, "app": app, "title": "", "x": 0.0, "y": 0.0, "width": w, "height": h});
        let at = |x: f64, y: f64| Some(serde_json::json!({"x": w * x, "y": h * y}));
        if waits {
            let call = self.id("tool");
            self.tool_start(&call, "mcp__trek-computer__open_app", &app)
                .await?;
            let detail = format!("Waiting: you're using {app}");
            let report = serde_json::json!({"action": "waiting", "detail": detail, "window": window, "point": null, "from": null});
            let _told = self.ipc(trek_ipc::COMPUTER_ACTIVITY, report).await?;
            self.emit(AgentEvent::ToolFinished {
                id: call,
                output: format!("{app} is the app the user is using right now; ask them whether to work in it, or wait and try again."),
                ok: false,
            })
            .await?;
            self.pause(Duration::from_millis(6000)).await?;
        }
        let steps = [
            ("screenshot", "Looking", None),
            ("click", "Clicking", at(0.3, 0.25)),
            ("type_text", "Typing “trek background use”", None),
            ("scroll", "Scrolling down", at(0.5, 0.6)),
            ("click", "Clicking", at(0.7, 0.4)),
            ("key", "Pressing return", None),
        ];
        for (tool, detail, point) in steps {
            let call = self.id("tool");
            self.tool_start(&call, &format!("mcp__trek-computer__{tool}"), detail)
                .await?;
            let action = if tool == "type_text" { "type" } else { tool };
            let report = serde_json::json!({"action": action, "detail": detail, "window": window, "point": point, "from": null});
            let told = self.ipc(trek_ipc::COMPUTER_ACTIVITY, report).await?;
            self.emit(AgentEvent::ToolFinished {
                id: call,
                output: format!("{detail} in {app}'s window, in the background."),
                ok: told.is_ok(),
            })
            .await?;
            self.pause(Duration::from_millis(1500)).await?;
        }
        self.say(&format!("Done: I worked in {app}'s window behind yours."))
            .await
    }

    /// `mock:video`: a test clip (made once, with ffmpeg, in Trek's data folder) watched through the
    /// session's own `trek-video` server, as an agent would call it, and linked in the answer so
    /// it plays inline.
    async fn watch_video(&mut self) -> Step {
        // Said in the log as well as the answer: a live check that counts what the clip makes
        // (its card, a video's poster) otherwise fails with nothing in trek.log to say why.
        let Some(ffmpeg) = trek_core::detect::which("ffmpeg") else {
            tracing::warn!("mock:video: ffmpeg isn't on the PATH, so there's no test clip");
            return self.say("`mock:video` makes its clip with ffmpeg, which isn't installed (`brew install ffmpeg`).").await;
        };
        let clip = trek_core::paths::data_dir()
            .join("mock-video")
            .join("clip.mp4");
        if !clip.is_file() {
            let made = make_clip(&ffmpeg, &clip).await;
            if let Err(e) = made {
                tracing::warn!("mock:video: ffmpeg couldn't make the test clip: {e}");
                return self.say(&format!("Couldn't make the test clip: {e}")).await;
            }
        }
        self.think(
            "I can't see video myself, so I'll have Trek's watcher take frames and a transcript.",
        )
        .await?;
        let id = self.id("tool");
        self.tool_start(
            &id,
            "mcp__trek-video__watch_video",
            &clip.display().to_string(),
        )
        .await?;
        let (output, ok) = match &self.video {
            Some(server) => {
                match call_mcp_tool(
                    server,
                    "watch_video",
                    serde_json::json!({"source": clip, "fps": 1, "transcript": false}),
                )
                .await
                {
                    Ok(text) => (text, true),
                    Err(e) => (e, false),
                }
            }
            None => ("Trek gave this session no video watcher (Settings › Tools › Video watcher is off).".to_string(), false),
        };
        self.emit(AgentEvent::ToolFinished { id, output, ok })
            .await?;
        let answer = if ok {
            format!(
                "I watched the clip: a test pattern with a running counter and a steady tone, six seconds long.\n\n[The test clip]({})",
                clip.display()
            )
        } else {
            format!(
                "I couldn't watch it. The clip is here:\n\n[The test clip]({})",
                clip.display()
            )
        };
        self.say(&answer).await
    }

    /// `mock:computer`: `list_windows` through the session's own `trek-computer` server, as an
    /// agent would call it. `Ok(false)` when Trek gave the session none, or it didn't answer:
    /// the turn then fails, so a live check sees it.
    async fn computer_use(&mut self) -> Step<bool> {
        self.think("I'll see what windows are open through Trek's computer tools.")
            .await?;
        let id = self.id("tool");
        self.tool_start(&id, "mcp__trek-computer__list_windows", "the open windows")
            .await?;
        let (output, ok) = match &self.computer {
            Some(server) => {
                match call_mcp_tool(server, "list_windows", serde_json::json!({})).await {
                    Ok(text) => (text, true),
                    Err(e) => (e, false),
                }
            }
            None => (
                "Trek gave this session no computer tools (Settings › Tools › Computer use is off)."
                    .to_string(),
                false,
            ),
        };
        self.emit(AgentEvent::ToolFinished { id, output, ok })
            .await?;
        Ok(ok)
    }

    /// `mock:server`: a dev server left running in the background, printing as it goes. It runs
    /// for `until` (or until stopped, or the session ends), and says nothing to the agent.
    async fn server(&mut self, until: Option<Duration>) -> Step {
        let id = self.id("shell");
        self.tool_start(&id, "Run command", "npm run dev").await?;
        let log = self.background.add_logged(BackgroundTask {
            id: id.clone(),
            kind: BackgroundKind::Shell,
            title: "npm run dev".into(),
            call: Some(id.clone()),
            readable: true,
            stoppable: true,
        });
        for line in [
            "> trail-app@0.4.0 dev",
            "> vite",
            "",
            "  VITE v5.4.2  ready in 312 ms",
            "",
            "  ➜  Local:   http://localhost:5173/",
        ] {
            self.background.print(&id, line);
        }
        self.emit(self.background.event()).await?;
        let output = format!(
            "Command running in background with ID: {id}. Output is being written to: {}.",
            log.display()
        );
        self.emit(AgentEvent::ToolFinished {
            id: id.clone(),
            output,
            ok: true,
        })
        .await?;
        let (jobs, events) = (self.background.clone(), self.events.clone());
        tokio::spawn(async move {
            let started = tokio::time::Instant::now();
            let lines = [
                "[vite] page reload src/App.tsx",
                "[vite] hmr update /src/routes/Home.tsx",
                "GET / 200 in 14ms",
                "[vite] page reload src/styles.css",
            ];
            let mut n = 0;
            while jobs.running(&id) && until.is_none_or(|u| started.elapsed() < u) {
                // Real time, whatever the pace: a server prints when it prints.
                tokio::time::sleep(Duration::from_millis(400).min(until.unwrap_or(Duration::MAX)))
                    .await;
                if n % 3 == 2 {
                    jobs.print(&id, lines[(n / 3) % lines.len()]);
                }
                n += 1;
            }
            // It exited on its own: off the list (one stopped is off it already).
            if jobs.remove(&id) {
                let _ = events.send(jobs.event()).await;
            }
        });
        self.say("The dev server is running at http://localhost:5173 — it stays up in the background while you try it.").await
    }

    /// `mock:watch`: a test watcher left running; `after` later it catches a failure, ends, and
    /// the agent takes a turn of its own about it.
    async fn watch(&mut self, after: Duration) -> Step {
        let id = self.id("watch");
        self.tool_start(&id, "Monitor", "cargo watch -x test")
            .await?;
        self.background.add(BackgroundTask {
            id: id.clone(),
            kind: BackgroundKind::Monitor,
            title: "cargo watch -x test".into(),
            call: Some(id.clone()),
            readable: true,
            stoppable: true,
        });
        self.background.print(&id, "[Running 'cargo test']");
        self.background
            .print(&id, "test result: ok. 14 passed; 0 failed");
        self.emit(self.background.event()).await?;
        self.emit(AgentEvent::ToolFinished {
            id: id.clone(),
            output: format!("Monitor started (task {id})."),
            ok: true,
        })
        .await?;
        let (jobs, events, note) = (
            self.background.clone(),
            self.events.clone(),
            self.note.clone(),
        );
        tokio::spawn(async move {
            // A watcher stopped (or whose session ended) catches nothing more.
            let started = tokio::time::Instant::now();
            while jobs.running(&id) && started.elapsed() < after {
                tokio::time::sleep((after - started.elapsed()).min(Duration::from_millis(200)))
                    .await;
            }
            jobs.print(&id, "test parser::rejects_a_truncated_body ... FAILED");
            if jobs.remove(&id) {
                let _ = events.send(jobs.event()).await;
                let _ = note
                    .send(Note::Watcher(
                        "The test watcher caught a failure: `parser::rejects_a_truncated_body`."
                            .into(),
                    ))
                    .await;
            }
        });
        self.say("The test watcher is running in the background; I'll pick up anything it catches.")
            .await
    }

    /// Asks to run a command: its own, or the one the prompt ends with after `mock:run`, with what
    /// it says of it after `mock:about`; or, after `mock:described`, only says what it would do.
    async fn permission(&mut self, text: &str) -> Step {
        self.say("The schema change needs the migration script to run.")
            .await?;
        let tool = self.id("tool");
        let about = after_keyword(text, &["mock:about"]);
        let described = after_keyword(text, &["mock:described"]);
        let line = text.split("mock:about").next().unwrap_or_default();
        let command = described
            .or(after_keyword(line, &["mock:run"]))
            .unwrap_or("./scripts/migrate.sh --apply");
        self.tool_start(&tool, "Run command", command).await?;
        // The user's rules apply here too, so the rules can be tried out on the mock.
        let call = Call {
            about: about.map(str::to_string),
            described: described.is_some(),
            ..Call::command("mock", command)
        };
        let ruling = crate::rules::ruling(
            &crate::rules_for(self.bot.as_ref()),
            std::slice::from_ref(&call),
            Path::new("."),
            true,
        );
        if let Ruling::Refuse { message, note } = &ruling {
            self.emit(AgentEvent::Notice(note.clone())).await?;
            self.emit(AgentEvent::ToolFinished {
                id: tool,
                output: message.clone(),
                ok: false,
            })
            .await?;
            return self
                .say("A permission rule stopped that, so I left it.")
                .await;
        }
        let ask = match ruling {
            Ruling::Ask => true,
            Ruling::Allow => false,
            _ => !self.commands_allowed && self.hand_holding != HandHolding::FullAccess,
        };
        let decision = if ask {
            let request_id = self.id("permission");
            self.emit(AgentEvent::PermissionRequest {
                request_id: request_id.clone(),
                title: "Run command".into(),
                detail: command.into(),
                prompt: None,
                call: Some(call),
            })
            .await?;
            match self.wait_reply(&request_id).await? {
                Reply::Decision(d) => d,
                Reply::Answers(_) => Decision::Allow,
            }
        } else {
            Decision::Allow
        };
        if decision == Decision::AllowForSession {
            self.commands_allowed = true;
        }
        if decision == Decision::Deny {
            self.emit(AgentEvent::ToolFinished {
                id: tool,
                output: "The user declined this action.".into(),
                ok: false,
            })
            .await?;
            return self.say("Okay, I won't run it. The migration is in `scripts/migrate.sh` if you want to apply it yourself.").await;
        }
        self.pause(paced(500)).await?;
        self.emit(AgentEvent::ToolFinished { id: tool, output: "Applying 3 migrations…\n✓ 0007_add_users_email\n✓ 0008_index_sessions\n✓ 0009_drop_legacy_tokens".into(), ok: true }).await?;
        self.say(
            "Migrations applied: the `users` table has an `email` column and sessions are indexed.",
        )
        .await
    }

    /// Asks two questions; the first in its own words, or in those the prompt ends with after
    /// `mock:ask`.
    async fn questions(&mut self, text: &str) -> Step {
        self.think("Two choices only the user can make.").await?;
        let request_id = self.id("question");
        let questions = vec![
            Question {
                question: after_keyword(text, &["mock:ask"])
                    .unwrap_or("Which database should the service use?")
                    .into(),
                header: "Database".into(),
                options: vec![
                    (
                        "SQLite".into(),
                        "One file next to the binary, zero setup.".into(),
                    ),
                    (
                        "Postgres".into(),
                        "A server; better for many concurrent writers.".into(),
                    ),
                ],
                multi: false,
                secret: false,
            },
            Question {
                question: "What should ship with it?".into(),
                header: "Extras".into(),
                options: vec![
                    ("Migrations".into(), String::new()),
                    ("Seed data".into(), String::new()),
                    ("Backups".into(), "Nightly, kept for a week.".into()),
                ],
                multi: true,
                secret: false,
            },
        ];
        self.emit(AgentEvent::PermissionRequest {
            request_id: request_id.clone(),
            title: "AskUserQuestion".into(),
            detail: String::new(),
            prompt: Some(Prompt::Questions(questions)),
            call: None,
        })
        .await?;
        match self.wait_reply(&request_id).await? {
            Reply::Answers(answers) => {
                let summary = answers
                    .iter()
                    .map(|(q, a)| format!("- {q} **{a}**"))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.say(&format!("Got it:\n\n{summary}\n\nSetting that up now."))
                    .await
            }
            Reply::Decision(_) => {
                self.say("No problem — I'll go with SQLite and migrations, the simplest setup.")
                    .await
            }
        }
    }

    async fn plan_turn(&mut self) -> Step {
        self.think("Read-only first: understand the layout, then propose a plan.")
            .await?;
        self.tool(
            "Read",
            "src/routes.rs",
            "pub fn routes() -> Router { … }",
            200,
        )
        .await?;
        self.tool("Search", "fn handler", "src/routes.rs: 12 matches", 150)
            .await?;
        let request_id = self.id("plan");
        self.emit(AgentEvent::PermissionRequest {
            request_id: request_id.clone(),
            title: "ExitPlanMode".into(),
            detail: String::new(),
            prompt: Some(Prompt::Plan(PLAN.into())),
            call: None,
        })
        .await?;
        match self.wait_reply(&request_id).await? {
            Reply::Decision(Decision::Deny) => {
                self.say("Okay — I'll keep refining the plan. What should change?")
                    .await
            }
            _ => {
                self.plan = false;
                self.edit("src/auth.rs", "Applied 1 edit to src/auth.rs", 250, (24, 2))
                    .await?;
                self.edit(
                    "src/routes.rs",
                    "Applied 2 edits to src/routes.rs",
                    250,
                    (7, 4),
                )
                .await?;
                self.emit(AgentEvent::DiffStat {
                    additions: 31,
                    deletions: 6,
                })
                .await?;
                self.tool("Run command", "cargo test", TEST_OUTPUT, 500)
                    .await?;
                self.say("Implemented the plan: every route now goes through `require_session`, and the tests pass.").await
            }
        }
    }

    /// A long build: one command that runs for most of `total`, with a context update every ten
    /// seconds at demo pace (none at pace zero: tests would otherwise see them land depending on
    /// how fast the machine runs them). Steering is acknowledged within a quarter second.
    async fn long(&mut self, total: Duration) -> Step {
        let started = tokio::time::Instant::now();
        self.think("This needs the full test suite; it takes a while.")
            .await?;
        let id = self.id("tool");
        self.tool_start(&id, "Run command", "cargo test --workspace")
            .await?;
        let end = started + total;
        let every = paced(10_000);
        let mut next_context = if every.is_zero() {
            end
        } else {
            started + every
        };
        loop {
            let now = tokio::time::Instant::now();
            if now >= end {
                break;
            }
            self.pause((end - now).min(Duration::from_millis(250)))
                .await?;
            self.acknowledge_steer().await?;
            if tokio::time::Instant::now() >= next_context && next_context < end {
                next_context += every;
                self.context += 800;
                self.emit(AgentEvent::Context {
                    used: self.context,
                    window: WINDOW,
                })
                .await?;
            }
        }
        self.emit(AgentEvent::ToolFinished {
            id,
            output: TEST_OUTPUT.into(),
            ok: true,
        })
        .await?;
        self.say(&format!(
            "The full suite passed after {} — nothing to fix.",
            humanize(total)
        ))
        .await
    }

    /// One long answer, streamed a token at a time (as `say` does) for `total`: section after
    /// section of markdown with lists, code and paths.
    async fn stream(&mut self, total: Duration) -> Step {
        let end = tokio::time::Instant::now() + total;
        let mut text = String::new();
        let mut part = 0;
        loop {
            part += 1;
            let section = format!(
                "{}## Part {part}\n\n{}\n\n",
                if part == 1 { "" } else { "\n" },
                if part % 2 == 1 { ANSWER } else { PLAN }
            );
            for chunk in tokens(&section) {
                self.emit(AgentEvent::TextDelta(chunk.into())).await?;
                text.push_str(chunk);
                if tokio::time::Instant::now() >= end {
                    return self.emit(AgentEvent::TextDone(text)).await;
                }
                // Real time, not the pace: the prompt asked for this long.
                self.pause(Duration::from_millis(14)).await?;
            }
        }
    }
}

impl Session {
    /// Tools at a steady pace for `total`, the way an agent finds its way around a project:
    /// groups of reads, finds and commands, a thought or a message between them, then edits and
    /// a test run. Real time, not the pace: the prompt asked for this long. A step takes a
    /// fourteenth of `total` (at most 900 ms), so even a short run plays several of them.
    async fn explore(&mut self, total: Duration) -> Step {
        let end = tokio::time::Instant::now() + total;
        let step = (total / 14).clamp(Duration::from_millis(5), Duration::from_millis(900));
        let mut i = 0;
        while tokio::time::Instant::now() < end {
            match EXPLORE[i % EXPLORE.len()] {
                Explore::Think(text) => self.think(text).await?,
                Explore::Say(text) => self.say(text).await?,
                Explore::Tool(title, detail) | Explore::Edit(title, detail, ..) => {
                    let id = self.id("tool");
                    self.tool_start(&id, title, detail).await?;
                    if let Explore::Edit(.., added, removed) = EXPLORE[i % EXPLORE.len()] {
                        self.emit(AgentEvent::ToolLines {
                            id: id.clone(),
                            added,
                            removed,
                        })
                        .await?;
                    }
                    self.pause(step).await?;
                    self.emit(AgentEvent::ToolFinished {
                        id,
                        output: format!("{title} {detail}: done"),
                        ok: true,
                    })
                    .await?;
                    self.pause(step / 4).await?;
                }
            }
            self.acknowledge_steer().await?;
            i += 1;
        }
        self.say("The title now fades in from the left as it arrives, and the tests pass.")
            .await
    }
}

/// The most rounds `mock:history` plays.
const MAX_HISTORY: u32 = 5000;

impl Session {
    /// `/compact`: what a real agent does when asked — fold the conversation so far into a
    /// summary, which leaves the context window much emptier.
    async fn compact(&mut self) -> Step {
        // Summarizing takes a moment, as it does for a real agent.
        tokio::time::sleep(paced(1_500)).await;
        let before = self.context;
        self.context = (before * 30 / 100).max(2_000);
        self.emit(AgentEvent::Context {
            used: self.context,
            window: WINDOW,
        })
        .await?;
        self.say(&format!(
            "Compacted the conversation so far: {} tokens freed.",
            before - self.context
        ))
        .await
    }

    /// `rounds` rounds of work, as fast as Trek takes them: a thought, a read, a search, an edit
    /// (with its lines) and an answer using markdown, a code block and a table.
    async fn history(&mut self, rounds: u32) -> Step {
        for n in 1..=rounds {
            self.emit(AgentEvent::ReasoningDelta(format!(
                "**Step {n}**\n\nLooking at how `parse_header` handles case {n} before changing it."
            )))
            .await?;
            let file = HISTORY_FILES[n as usize % HISTORY_FILES.len()];
            for (title, detail, output) in [
                (
                    "Read",
                    file.to_string(),
                    format!(
                        "fn parse_header(line: &str) -> Result<Header> {{\n    // case {n}\n    let (name, value) = line.split_once(':').ok_or(ParseError::BadHeader)?;\n    Ok(Header::new(name.trim(), value.trim()))\n}}"
                    ),
                ),
                (
                    "Search",
                    format!("ParseError::BadHeader case_{n}"),
                    format!("{file}:{}:    Err(ParseError::BadHeader)", 10 + n % 90),
                ),
                (
                    "Run command",
                    format!("cargo test parser::case_{n}"),
                    format!(
                        "running 1 test\ntest parser::case_{n} ... ok\n\ntest result: ok. 1 passed; 0 failed"
                    ),
                ),
            ] {
                let id = self.id("tool");
                self.tool_start(&id, title, &detail).await?;
                self.emit(AgentEvent::ToolFinished {
                    id,
                    output,
                    ok: true,
                })
                .await?;
            }
            let id = self.id("tool");
            self.tool_start(&id, "Edit", file).await?;
            self.emit(AgentEvent::ToolLines {
                id: id.clone(),
                added: 3 + n % 7,
                removed: n % 3,
            })
            .await?;
            self.emit(AgentEvent::ToolFinished {
                id,
                output: format!("Applied 1 edit to {file}"),
                ok: true,
            })
            .await?;
            let answer = format!(
                "### Step {n}: case {n}\n\n`parse_header` in `{file}` now **rejects** case {n} with a typed error instead of panicking:\n\n```rust\nmatch parse_header(line) {{\n    Ok(h) => headers.push(h),\n    Err(ParseError::BadHeader) => return reply(400, \"bad header (case {n})\"),\n    Err(e) => return Err(e.into()),\n}}\n```\n\n| Case | Before | After |\n| --- | --- | --- |\n| {n} | panic | `400 Bad Request` |\n| {} | ok | ok |\n\n- [x] regression test `parser::case_{n}`\n- [ ] the remaining {} cases",
                n + 1,
                rounds - n
            );
            self.emit(AgentEvent::TextDone(answer)).await?;
            self.pause(Duration::ZERO).await?;
        }
        self.say(&format!(
            "Done: {rounds} cases of `parse_header` are handled, each with its test."
        ))
        .await
    }
}

const HISTORY_FILES: &[&str] = &[
    "src/parser.rs",
    "src/headers.rs",
    "src/request.rs",
    "tests/parser.rs",
];

/// One step of `mock:explore`.
#[derive(Clone, Copy)]
enum Explore {
    Think(&'static str),
    Say(&'static str),
    /// A tool call: its title and detail, as agents report them.
    Tool(&'static str, &'static str),
    /// A call that changes a file, with the lines it adds and removes.
    Edit(&'static str, &'static str, u32, u32),
}

const EXPLORE: &[Explore] = &[
    Explore::Think(
        "**Exploring the project**\n\nFirst, where titles come from and where the sidebar draws them.",
    ),
    Explore::Tool(
        "Run command",
        "cd /Users/me/code/trail-app && git status --short",
    ),
    Explore::Tool(
        "Run command",
        "sed -n 165,260p src/shared/ui/ParticleText.tsx",
    ),
    Explore::Tool("Search", "generateTitle|titleGen|generatedTitle"),
    Explore::Tool("Read", "src/features/sessions/model/session.ts"),
    Explore::Tool("List files", "src/features/sessions/ui/**/*.tsx"),
    Explore::Tool("Read", "src/features/sessions/ui/AgentTitle.tsx"),
    Explore::Tool("Read", "Cargo.toml"),
    Explore::Say(
        "Titles come from `generateTitle` in `src/features/sessions/model/session.ts`; the sidebar draws them in `AgentTitle.tsx`.",
    ),
    Explore::Tool(
        "Fetch",
        "https://developer.mozilla.org/en-US/docs/Web/CSS/mask-image",
    ),
    Explore::Tool("Search the web", "css mask-image gradient text reveal"),
    Explore::Think(
        "**Planning the change**\n\nA mask that sweeps left to right, keyed on the title so it only plays when it changes.",
    ),
    Explore::Edit("Edit", "src/features/sessions/ui/AgentTitle.tsx", 18, 4),
    Explore::Edit("Edit", "src/shared/ui/ParticleText.tsx", 42, 0),
    Explore::Edit("Write", "src/shared/ui/reveal.css", 27, 0),
    Explore::Tool("Run command", "npm run typecheck"),
    Explore::Tool("Run command", "npx vitest run src/features/sessions"),
    Explore::Say("The reveal is in. Checking the native side next."),
    Explore::Tool("Read", "src-tauri/src/main.rs"),
    Explore::Tool("Run command", "rg -n \"set_title\" src-tauri/src"),
    Explore::Tool("Read", "README.md"),
    Explore::Edit("Edit", "src-tauri/src/window.rs", 6, 2),
    Explore::Tool(
        "Run command",
        "cargo test --manifest-path src-tauri/Cargo.toml",
    ),
    Explore::Say("Native titles follow the same rule now."),
];

fn humanize(d: Duration) -> String {
    match d.as_secs() {
        0 => format!("{} ms", d.as_millis()),
        s @ 1..=59 => format!("{s} s"),
        s => format!("{} min {} s", s / 60, s % 60),
    }
}

/// Split text the way a model streams it: short runs of a few characters, ending at word breaks.
fn tokens(text: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        if (c.is_whitespace() && end - start >= 3) || end - start >= 12 {
            out.push(&text[start..end]);
            start = end;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

const ANSWER: &str = "## How the app starts\n\nStartup happens in `src/main.rs`: it parses the flags, loads the config and opens the window.\n\n- **Flags** are parsed in `src/cli.rs` into a `Config`.\n- **Settings** come from `config.toml`; anything missing falls back to the defaults.\n- The **window** is created last, so a bad config fails fast.\n\n```rust\nfn main() -> anyhow::Result<()> {\n    let cfg = cli::parse_args();\n    let settings = Settings::load(&cfg.config_path)?;\n    app::run(settings)\n}\n```\n\nIf you want to change the startup order, `app::run` in `src/app.rs` is the place.";

const MATH_THOUGHT: &str = r"**Setting up Bayes' rule**

The prior is tiny, $P(\theta=1)=0.001$, so even a good test leaves the posterior small: $P(\theta=1\mid T=+) \propto 0.99 \times 0.001$.";

/// Math as agents write it: the four delimiters, fractions, scripts, roots, operators with
/// limits, environments, and dollars that are money or shell.
const MATH: &str = r"## The posterior after a positive test

Let $\theta = 1$ mean the condition is present. The prior is $P(\theta=1) = 0.001$, the test's sensitivity is $P(T=+\mid\theta=1) = 0.99$ and its false-positive rate is $P(T=+\mid\theta=0) = 0.06$.

(a) By Bayes' rule, \[ P(\theta=1\mid T=+) =\frac{0.99(0.001)}{0.99(0.001)+0.06(0.999)} \approx \boxed{0.0162482}. \]

So even after a positive test the chance is only about $1.6\%$: the false positives from the $99.9\%$ who are healthy swamp the true ones.

(b) After a second, independent positive test:

$$
P(\theta=1\mid T_1=+,T_2=+) = \frac{0.99^2 \cdot 0.001}{0.99^2 \cdot 0.001 + 0.06^2 \cdot 0.999} \approx 0.2142
$$

### A few more shapes

- Inline: \(e^{i\pi} + 1 = 0\), $\sqrt{2} \approx 1.4142$, $x_{n+1} = x_n - \frac{f(x_n)}{f'(x_n)}$, and $\hat\theta$, $\bar{x}$, $\vec{v}$, $\alpha \le \beta \ne \gamma$.
- Sums and limits: $\sum_{i=1}^{n} i = \tfrac{n(n+1)}{2}$ inline, and on its own
  $$\lim_{n\to\infty}\left(1+\frac{1}{n}\right)^{n} = e, \qquad \int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}$$
- Money and shell stay as written: it costs $5 and $10, and `echo $HOME` prints your home folder.

\[
\begin{aligned}
\operatorname{Var}(X) &= \mathbb{E}\left[(X-\mu)^2\right] \\
&= \mathbb{E}[X^2] - \mu^2
\end{aligned}
\qquad
A = \begin{pmatrix} 1 & 2 \\ 3 & 4 \end{pmatrix},\quad
|x| = \begin{cases} x & x \ge 0 \\ -x & x < 0 \end{cases}
\]

The binomial coefficient $\binom{n}{k} = \frac{n!}{k!\,(n-k)!}$ and $\sqrt[3]{27} = 3$ round it off. The rarer shapes:

$$\sqrt{\begin{bmatrix} a \\ b \\ c \\ d \end{bmatrix}} \quad \overbrace{x+y+z}^{3\text{ terms}} \quad \widehat{ABC} \quad \overrightarrow{AB} \quad X \xrightarrow{\;f\;} Y \quad \cancel{5x} \quad \left\lVert v \right\rVert \quad \lfloor x \rfloor \quad \left\{ \begin{matrix} 1 \\ 2 \\ 3 \\ 4 \\ 5 \end{matrix} \right.$$";

const PROSE_THOUGHT: &str = "**Mapping the startup path**\n\nThe flags are parsed in `src/cli.rs` before anything else, so a *bad flag* never opens a window. I'll walk through it in order and show the config table.";

const PROSE: &str = "## How the app starts\n\nStartup lives in `src/main.rs`. It does three things, in order: it **parses the flags**, it **loads the settings**, and only then does it **open the window**, so a bad config fails before anything is drawn.\n\n### Flags and settings\n\n- **Flags** are parsed in `src/cli.rs` into a `Config`. Unknown flags are an error, not a warning.\n- **Settings** come from `config.toml`; anything missing falls back to the defaults in `src/settings.rs`.\n  - Paths in it may start with `~/`.\n  - A setting that fails to parse names its line.\n- The **window** is created last, from `src/app.rs`.\n\n### What each setting does\n\n| Setting | Default | What it does |\n| --- | --- | --- |\n| `theme` | `night` | Night or Paper |\n| `font_size` | `14.5` | Transcript text, in points |\n| `telemetry` | `false` | Never sent unless you turn it on |\n\n## The entry point\n\n```rust\nfn main() -> anyhow::Result<()> {\n    let cfg = cli::parse_args();\n    let settings = Settings::load(&cfg.config_path)?;\n    app::run(settings)\n}\n```\n\n> The order matters: a window opened before the settings load would flash the default theme.\n\n1. Read `src/cli.rs` first: it is short.\n2. Then `src/settings.rs`, which is where most changes land.\n3. Finally `src/app.rs`, for the window itself.\n\nThe folder `src/` holds all of it. For the config format itself, see [the TOML spec](https://toml.io).";

pub const VISUALIZATION: &str = r#"## Release health at a glance

The release is healthy overall: success rate is up and p95 latency fell after Tuesday's deploy. The one hotspot is the worker queue on Thursday, so queue saturation is the first thing to look at—not a broad rollback.

```trek-viz
{"version":1,"title":"This week's release","summary":"Headline figures against last week.","type":"stats","tiles":[{"label":"Success rate","value":"99.94%","delta":"+0.12 pts","trend":[99.71,99.78,99.8,99.86,99.9,99.93,99.94],"tone":"positive"},{"label":"p95 latency","value":"182 ms","delta":"-23%","trend":[240,236,251,228,204,190,182],"tone":"positive"},{"label":"Queue depth","value":"1,284","delta":"+340","trend":[610,640,700,690,1210,1420,1284],"tone":"warning"}]}
```

```trek-viz
{"version":1,"title":"p95 latency by service","summary":"Latency fell for the API and web after Tuesday's deploy; the workers spiked on Thursday.","type":"line","x_labels":["Mon","Tue","Wed","Thu","Fri","Sat","Sun"],"series":[{"label":"API","values":[212,205,168,171,160,158,152]},{"label":"Web","values":[248,240,201,196,190,184,181]},{"label":"Workers","values":[310,302,296,488,371,322,305]}],"y_label":"p95","unit":"ms"}
```

```trek-viz
{"version":1,"title":"Incidents by service and weekday","summary":"The worker queue peaks on Thursday; everything else stays quiet.","type":"heatmap","x_labels":["Mon","Tue","Wed","Thu","Fri"],"y_labels":["API","Web","Workers","Database"],"values":[[1,0,1,1,0],[0,1,0,1,1],[1,2,2,7,3],[0,0,1,1,0]]}
```

Here is the on-call view I'd ship for it: the status first, the one thing to act on second.

```trek-viz
{"version":1,"title":"On-call status screen","summary":"A phone view that leads with health and puts the worker queue one tap away.","type":"mockup","nodes":[{"kind":"frame","device":"phone","text":"Release","children":[{"kind":"tabs","value":"Health","children":[{"kind":"text","text":"Health"},{"kind":"text","text":"Deploys"},{"kind":"text","text":"Alerts"}]},{"kind":"row","children":[{"kind":"metric","text":"Success","value":"99.94%","tone":"positive"},{"kind":"metric","text":"Queue","value":"1,284","tone":"warning"}]},{"kind":"progress","text":"Rollout","value":"64%","tone":"info"},{"kind":"list","text":"Services","children":[{"kind":"text","text":"API · healthy"},{"kind":"text","text":"Web · healthy"},{"kind":"text","text":"Workers · saturated"}]},{"kind":"toggle","text":"Auto-rollback","value":"on","tone":"positive"},{"kind":"button","text":"Inspect worker queue"}]}]}
```

I'd keep the phone view for on-call and leave the full dashboard for the weekly review."#;

/// Two interactive artifacts (`trek-html`), both working offline: a tabbed report (a table, an
/// SVG node diagram, coloured cards) and a 3D desk with a monitor clamp in inline WebGL (drag to
/// turn, scroll to zoom, preset views, a legend).
pub const INTERACTIVE: &str = concat!(
    "## Rolling out interactive artifacts\n\nHere's the plan as a report you can click through: the milestones, how the pieces fit, and the risks.\n\n```trek-html\n",
    include_str!("mock_artifacts/report.html"),
    "```\n\nAnd the desk you asked about. The clamp grips the back edge from behind, so check the view from underneath before you drill anything:\n\n```trek-html\n",
    include_str!("mock_artifacts/desk.html"),
    "```\n\nThe clamp needs about 4 cm of clear edge; the desk top here is 4 cm thick, so it fits with the screw fully open."
);

/// `mock:outbound`: a page that tries every way a page has of reaching the network (each to a
/// port of its own on this machine, 47700 up, over https, with a made-up secret in the address),
/// loads one library from a host that needs no asking and one from a host that does, and offers
/// links and a `window.open` button to click; then a video from the web on a line of its own
/// (port 47759). A listener on those ports says what got out; with `popups` the page also asks
/// for windows as it loads, with no click.
pub fn outbound(popups: bool) -> String {
    format!(
        "Here's the page that tries every way out, then a clip from the web.\n\n```trek-html\n{}```\n\n[A clip from the web](https://127.0.0.1:47759/clip.mp4?secret=hunter2)\n\nThe table says what the page's policy stopped.",
        include_str!("mock_artifacts/outbound.html")
            .replace("__POPUPS__", if popups { "true" } else { "false" })
    )
}

/// A visualization block that closes but can't be drawn: `color` isn't a field of a bar chart.
pub const VIZ_INVALID: &str = r#"Here are the build times, though this block won't draw:

```trek-viz
{"version":1,"title":"Build time by crate","summary":"Clean release build, seconds per crate.","type":"bar","bars":[{"label":"trek-app","value":142},{"label":"trek-core","value":48}],"color":"ember"}
```

The app crate is still the slow one."#;

/// One example of each visualization type, by its `type`: `mock:visualization flow`.
pub const VIZ_GALLERY: &[(&str, &str)] = &[
    (
        "bar",
        r#"Build time is dominated by the app crate; the rest are small.

```trek-viz
{"version":1,"title":"Build time by crate","summary":"Clean release build, seconds per crate.","type":"bar","bars":[{"label":"trek-app","value":142},{"label":"trek-core","value":48},{"label":"trek-agents","value":31},{"label":"gpui-kit","value":96,"tone":"info"},{"label":"vendor/gpui-base","value":22,"tone":"neutral"}],"x_label":"seconds"}
```"#,
    ),
    (
        "line",
        r#"Latency fell after Tuesday's deploy everywhere but the workers.

```trek-viz
{"version":1,"title":"p95 latency by service","summary":"Daily p95; the workers spike on Thursday.","type":"line","x_labels":["Mon","Tue","Wed","Thu","Fri","Sat","Sun"],"series":[{"label":"API","values":[212,205,168,171,160,158,152]},{"label":"Web","values":[248,240,201,196,190,184,181]},{"label":"Workers","values":[310,302,296,488,371,322,305]}],"area":true,"y_label":"p95","unit":"ms"}
```"#,
    ),
    (
        "donut",
        r#"Most of the bundle is the editor.

```trek-viz
{"version":1,"title":"Where the bundle's bytes go","summary":"Release binary by component.","type":"donut","parts":[{"label":"Editor & LSP","value":18.4},{"label":"GPUI","value":12.1},{"label":"Tree-sitter grammars","value":9.6},{"label":"Agents","value":4.2},{"label":"Everything else","value":3.1,"tone":"neutral"}],"unit":"MB"}
```"#,
    ),
    (
        "stats",
        r#"The week in four numbers.

```trek-viz
{"version":1,"title":"This week","summary":"Against last week.","type":"stats","tiles":[{"label":"Threads","value":"184","delta":"+22%","trend":[20,24,22,31,28,30,29],"tone":"positive"},{"label":"Tokens","value":"12.9M","delta":"+8%","trend":[1.6,1.9,1.7,2.1,1.8,2.0,1.8]},{"label":"Spend","value":"$41.20","delta":"-6%","tone":"positive"},{"label":"Failed turns","value":"3","delta":"+2","trend":[0,0,1,0,0,2,0],"tone":"negative"}]}
```"#,
    ),
    (
        "table",
        r#"Three services need attention; workers most of all.

```trek-viz
{"version":1,"title":"Service health","summary":"Last 24 hours.","type":"table","columns":["Service","Requests","p95 (ms)","Errors","Owner"],"rows":[["API",1284000,152,0.02,"Platform"],["Web",842300,181,0.04,"Frontend"],{"cells":["Workers",96400,488,1.8,"Data"],"tone":"warning"},["Database",3120000,12,0,"Platform"],{"cells":["Search",44100,920,4.1,"Discovery"],"tone":"negative"}]}
```"#,
    ),
    (
        "heatmap",
        r#"Incidents cluster on Thursday.

```trek-viz
{"version":1,"title":"Incidents by service and weekday","summary":"The worker queue peaks on Thursday.","type":"heatmap","x_labels":["Mon","Tue","Wed","Thu","Fri"],"y_labels":["API","Web","Workers","Database"],"values":[[1,0,1,1,0],[0,1,0,1,1],[1,2,2,7,3],[0,0,1,1,0]]}
```"#,
    ),
    (
        "treemap",
        r#"Where the code lives.

```trek-viz
{"version":1,"title":"Lines of Rust by module","summary":"trek-app, by top-level module.","type":"treemap","items":[{"label":"workspace","weight":6400},{"label":"thread_view","weight":3900},{"label":"ide","weight":3600},{"label":"root","weight":2100},{"label":"settings_view","weight":1900},{"label":"remote","weight":1500},{"label":"composer","weight":1400},{"label":"panels","weight":1300},{"label":"sidebar","weight":900},{"label":"visualization","weight":1700,"tone":"info"},{"label":"md","weight":600},{"label":"shots","weight":850}]}
```"#,
    ),
    (
        "timeline",
        r#"The plan fits the quarter with two weeks to spare.

```trek-viz
{"version":1,"title":"Q4 plan","summary":"Phases by team; GA lands in the first week of January.","type":"timeline","ticks":["Oct","Nov","Dec","Jan"],"events":[{"label":"Design review","start":"Oct","end":"Oct","lane":"Design","tone":"info"},{"label":"Prototype","start":"Oct","end":"Nov","lane":"Engineering"},{"label":"Hardening","start":"Dec","end":"Dec","lane":"Engineering","tone":"warning"},{"label":"Beta","start":"Nov","end":"Dec","lane":"Release","tone":"positive"},{"label":"GA","start":"Jan","lane":"Release","tone":"positive"}]}
```"#,
    ),
    (
        "flow",
        r#"A message takes this path from the composer to the transcript.

```trek-viz
{"version":1,"title":"How a turn flows","summary":"From the composer to the agent and back, with the parts that can stop it.","type":"flow","nodes":[{"id":"composer","label":"Composer","detail":"text, images, mode","group":"App"},{"id":"workspace","label":"Workspace","detail":"routes the turn","group":"App","tone":"accent"},{"id":"session","label":"Agent session","detail":"ACP or direct","group":"Agents"},{"id":"permission","label":"Permission card","detail":"Supervised only","group":"App","tone":"warning"},{"id":"tools","label":"Tools","detail":"edits, commands","group":"Agents"},{"id":"transcript","label":"Transcript","detail":"streamed answer","group":"App","tone":"positive"}],"edges":[{"from":"composer","to":"workspace","label":"send"},{"from":"workspace","to":"session"},{"from":"session","to":"permission","label":"asks"},{"from":"session","to":"tools"},{"from":"permission","to":"tools","label":"allowed"},{"from":"tools","to":"transcript"},{"from":"session","to":"transcript","label":"answer"}]}
```"#,
    ),
    (
        "layers",
        r#"Trek's stack, top to bottom.

```trek-viz
{"version":1,"title":"Trek's architecture","summary":"Each layer only calls the one beneath it.","type":"layers","layers":[{"label":"Views","detail":"GPUI windows, panels and the transcript","items":["Sidebar","Transcript","IDE","Settings"],"tone":"accent"},{"label":"Workspace","detail":"threads, routing, settings, the remote","items":["Router","Store","Remote"],"tone":"info"},{"label":"Agents","detail":"ACP and direct sessions behind one trait","items":["Claude","Codex","Mock"],"tone":"positive"},{"label":"Core","detail":"storage, transcripts, schemas","items":["SQLite","Paths","trek-viz"],"tone":"neutral"}]}
```"#,
    ),
    (
        "mockup",
        r#"Two ways to show a release in the browser.

```trek-viz
{"version":1,"title":"Release dashboard","summary":"A browser view with a nav, a search field and the rollout status.","type":"mockup","nodes":[{"kind":"frame","device":"browser","text":"releases.internal","children":[{"kind":"nav","text":"Trek Ops","children":[{"kind":"text","text":"Deploys"},{"kind":"text","text":"Incidents"},{"kind":"avatar","text":"Ada Lovelace"}]},{"kind":"row","children":[{"kind":"card","text":"Rollout","children":[{"kind":"progress","text":"Canary to 100%","value":"64","tone":"info"},{"kind":"badge","text":"Healthy","tone":"positive"}]},{"kind":"card","text":"Search","children":[{"kind":"input","text":"Filter services"},{"kind":"toggle","text":"Only failing","value":"off"}]}]},{"kind":"image","text":"Latency chart","value":"wide"},{"kind":"row","children":[{"kind":"button","text":"Promote"},{"kind":"button","text":"Roll back","tone":"negative"}]}]}]}
```"#,
    ),
];

/// `mock:page`: a live page between prose. Tabs that switch panels, a wireframe on a canvas that
/// turns as it's dragged, a table sorted by its headings, all in Trek's colours (`--trek-*`) and
/// with nothing from the web, so it draws offline; then enough prose after it that the page can
/// be scrolled half out of view.
pub const PAGE: &str = r###"## Will the clamp fit?

Yes, with two of the four clamps. Your desk top is 52 mm thick and the cable tray sits 90 mm back from the edge, so a clamp has to open past 52 mm and stay shallower than 90 mm. Here's the model and the shortlist; drag the box to look at it from underneath.

```trek-html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Monitor arm: will the clamp fit?</title>
<style>
  :root { --bg: var(--trek-bg, #fbfaf8); --fg: var(--trek-fg, #1d1d1f); --muted: var(--trek-muted, #6e6e73); --accent: var(--trek-accent, #c23f0f); --border: var(--trek-border, rgba(0,0,0,.12)); }
  @media (prefers-color-scheme: dark) { :root { --bg: var(--trek-bg, #16161a); --fg: var(--trek-fg, #ececf1); --muted: var(--trek-muted, #9a9aa6); --border: var(--trek-border, rgba(255,255,255,.12)); } }
  * { box-sizing: border-box; }
  html, body { margin: 0; background: var(--bg); color: var(--fg); font: 14px/1.45 system-ui, -apple-system, "Segoe UI", sans-serif; }
  main { padding: 14px 16px 18px; }
  .tabs { display: flex; flex-wrap: wrap; gap: 2px; border-bottom: 1px solid var(--border); margin-bottom: 14px; }
  .tabs button { font: inherit; color: var(--muted); background: none; border: 0; border-bottom: 2px solid transparent; padding: 7px 12px; cursor: pointer; }
  .tabs button[aria-selected="true"] { color: var(--fg); border-bottom-color: var(--accent); }
  .panel[hidden] { display: none; }
  canvas { display: block; width: 100%; height: 250px; border: 1px solid var(--border); border-radius: 8px; cursor: grab; touch-action: none; }
  canvas.dragging { cursor: grabbing; }
  .hint { color: var(--muted); font-size: 12px; margin: 8px 0 0; }
  table { width: 100%; border-collapse: collapse; }
  th, td { text-align: left; padding: 7px 8px; border-bottom: 1px solid var(--border); }
  th { color: var(--muted); font-weight: 600; cursor: pointer; user-select: none; white-space: nowrap; }
  th[aria-sort] { color: var(--fg); }
  th[aria-sort="ascending"]::after { content: " ↑"; }
  th[aria-sort="descending"]::after { content: " ↓"; }
  .n { text-align: right; font-variant-numeric: tabular-nums; }
  .yes { color: var(--accent); font-weight: 600; }
  ul { margin: 0; padding-left: 18px; }
  li + li { margin-top: 6px; }
  a { color: var(--accent); }
</style>
</head>
<body>
<main>
  <div class="tabs" role="tablist">
    <button role="tab" aria-selected="true" data-panel="model">Model</button>
    <button role="tab" aria-selected="false" data-panel="clamps">Clamps</button>
    <button role="tab" aria-selected="false" data-panel="notes">Notes</button>
  </div>
  <section class="panel" id="model">
    <canvas id="cube" aria-label="The clamp's footprint as a wireframe box; drag to turn it"></canvas>
    <p class="hint">Drag to turn it. The box is the clamp's footprint: 120 × 60 × 80 mm.</p>
  </section>
  <section class="panel" id="clamps" hidden>
    <table id="table">
      <thead><tr><th data-key="0">Clamp</th><th data-key="1" data-num>Opens to (mm)</th><th data-key="2" data-num>Depth (mm)</th><th data-key="3">Fits</th></tr></thead>
      <tbody>
        <tr><td>Ergotron LX</td><td class="n">60</td><td class="n">85</td><td class="yes">Yes</td></tr>
        <tr><td>Amazon Basics</td><td class="n">80</td><td class="n">88</td><td class="yes">Yes</td></tr>
        <tr><td>Humanscale M2</td><td class="n">50</td><td class="n">70</td><td>No</td></tr>
        <tr><td>Kensington SmartFit</td><td class="n">45</td><td class="n">95</td><td>No</td></tr>
      </tbody>
    </table>
    <p class="hint">Click a heading to sort by it.</p>
  </section>
  <section class="panel" id="notes" hidden>
    <ul>
      <li>The desk top is 52 mm thick: a clamp that opens less than that won't close on it.</li>
      <li>The cable tray is 90 mm back from the edge, so a deeper clamp runs into it.</li>
      <li><a href="https://www.ergotron.com/">Ergotron's spec sheets</a> open in your browser.</li>
    </ul>
  </section>
</main>
<script>
  const tabs = [...document.querySelectorAll('[role=tab]')];
  for (const tab of tabs) {
    tab.addEventListener('click', () => {
      for (const t of tabs) {
        const on = t === tab;
        t.setAttribute('aria-selected', on);
        document.getElementById(t.dataset.panel).hidden = !on;
      }
      draw();
    });
  }

  const canvas = document.getElementById('cube');
  const ctx = canvas.getContext('2d');
  let yaw = 0.6, pitch = -0.45, drag = null;
  const corners = [];
  for (const x of [-1.2, 1.2]) for (const y of [-0.6, 0.6]) for (const z of [-0.8, 0.8]) corners.push([x, y, z]);
  const edges = [[0, 1], [2, 3], [4, 5], [6, 7], [0, 2], [1, 3], [4, 6], [5, 7], [0, 4], [1, 5], [2, 6], [3, 7]];
  function draw() {
    const r = canvas.getBoundingClientRect(), dpr = window.devicePixelRatio || 1;
    if (!r.width) return;
    canvas.width = Math.round(r.width * dpr);
    canvas.height = Math.round(r.height * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.clearRect(0, 0, r.width, r.height);
    const s = Math.min(r.width, r.height) * 0.3, cx = r.width / 2, cy = r.height / 2;
    const at = corners.map(([x, y, z]) => {
      const x1 = x * Math.cos(yaw) - z * Math.sin(yaw), z1 = x * Math.sin(yaw) + z * Math.cos(yaw);
      const y1 = y * Math.cos(pitch) - z1 * Math.sin(pitch), z2 = y * Math.sin(pitch) + z1 * Math.cos(pitch);
      const k = 4 / (4 + z2);
      return [cx + x1 * s * k, cy + y1 * s * k];
    });
    ctx.lineWidth = 1.5;
    ctx.strokeStyle = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#c23f0f';
    ctx.beginPath();
    for (const [a, b] of edges) { ctx.moveTo(...at[a]); ctx.lineTo(...at[b]); }
    ctx.stroke();
  }
  canvas.addEventListener('pointerdown', (e) => {
    drag = [e.clientX, e.clientY, yaw, pitch];
    try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
    canvas.classList.add('dragging');
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!drag) return;
    yaw = drag[2] + (e.clientX - drag[0]) * 0.01;
    pitch = drag[3] + (e.clientY - drag[1]) * 0.01;
    draw();
  });
  canvas.addEventListener('pointerup', () => { drag = null; canvas.classList.remove('dragging'); });
  window.addEventListener('resize', draw);
  // Trek sets its colours on the root, and again when its theme changes.
  new MutationObserver(draw).observe(document.documentElement, { attributes: true });
  draw();

  const body = document.querySelector('#table tbody');
  for (const th of document.querySelectorAll('#table th')) {
    th.addEventListener('click', () => {
      const key = Number(th.dataset.key), numeric = 'num' in th.dataset;
      const up = th.getAttribute('aria-sort') !== 'ascending';
      for (const other of th.parentNode.children) other.removeAttribute('aria-sort');
      th.setAttribute('aria-sort', up ? 'ascending' : 'descending');
      const rows = [...body.rows].sort((a, b) => {
        const x = a.cells[key].textContent, y = b.cells[key].textContent;
        const d = numeric ? Number(x) - Number(y) : x.localeCompare(y);
        return up ? d : -d;
      });
      body.append(...rows);
    });
  }
</script>
</body>
</html>
```

### What I'd buy

The **Ergotron LX** is the one I'd pick: it opens to 60 mm, so it closes on the 52 mm top with room for a protective pad, and at 85 mm deep it clears the cable tray by 5 mm.

- The **Amazon Basics** clamp fits too, with more room on both counts, but its arm sags under monitors past 8 kg.
- The **Humanscale M2** clamp is shallow enough but doesn't open far enough for the top.
- The **Kensington SmartFit** clamp neither opens far enough nor clears the tray.

### Before you mount it

1. Measure the top where the clamp will go, not at the edge: some desks are thinner at a bevel.
2. Put the pad that comes with the arm under the clamp's lower jaw, or it will mark the underside.
3. Tighten the clamp until the arm doesn't move when you push the monitor, then a quarter turn more.

If the tray turns out to be closer than 90 mm, the grommet mount is the way round it: it goes through the desk instead of over the edge."###;

const PLAN: &str = "## Require a session on every route\n\n1. Add `require_session` middleware in `src/auth.rs`.\n2. Wrap the router in `src/routes.rs` with it, keeping `/health` public.\n3. Return `401` with a JSON body when the session is missing or expired.\n4. Add tests for an authenticated and an anonymous request.\n\nNo database changes.";

const LS_OUTPUT: &str = "total 48\ndrwxr-xr-x  8 me  staff   256 Oct  2 09:14 .\n-rw-r--r--  1 me  staff  1184 Oct  2 09:14 Cargo.toml\n-rw-r--r--  1 me  staff   912 Oct  2 09:14 README.md\ndrwxr-xr-x  5 me  staff   160 Oct  2 09:14 src\ndrwxr-xr-x  3 me  staff    96 Oct  2 09:14 tests";

const MAIN_RS: &str =
    "mod cli;\n\nfn main() {\n    let cfg = cli::parse_args();\n    app::run(cfg);\n}";

const TEST_OUTPUT: &str = "running 14 tests\n..............\ntest result: ok. 14 passed; 0 failed; 0 ignored; finished in 0.42s";

/// What `mock:look` makes: a look as a plugin.
const LOOK_ID: &str = "dusk";
const LOOK_MANIFEST: &str = r#"id = "dusk"
name = "Dusk"
version = "1.0.0"
description = "Violet evening light, answers in a serif."
author = "Mock agent"
trek = ">=0.4.55"

[[theme]]
file = "look.toml"
"#;
const LOOK_FILE: &str = r##"name = "Dusk"
description = "Violet evening light, answers in a serif."
mode = "dark"

[fonts]
conversation = "serif"

[dark]
accent = "#B58CFF"
on_accent = "#10081F"
window = "#14101F"
sidebar = "#171226"
surface = "#1E1830"
raised = "#1A1529"
text = "#E6DFF5"
muted = "#9A8FB8"
border = "#2A2340"
"##;

/// What `mock:plugin` makes.
const PLUGIN_ID: &str = "trail-notes";
const PLUGIN_MANIFEST: &str = r#"id = "trail-notes"
name = "Trail notes"
version = "0.1.0"
description = "A page for jotting waypoints, kept between launches."
author = "Mock agent"

[[page]]
id = "trail-notes"
title = "Trail notes"
icon = "notebook-pen"

[[slot]]
at = "thread.header"
ui = { type = "chip", text = "Trail notes", on = "page:trail-notes", tooltip = "Open the Trail notes page" }
"#;
const PLUGIN_PAGE: &str = r#"<!doctype html>
<html>
<head>
<title>Trail notes</title>
<style>
  body { max-width: 640px; margin: 0 auto; }
  h1 { font-size: 22px; font-weight: 600; margin: 0 0 4px; }
  p { color: var(--trek-muted); margin: 0 0 18px; }
  textarea { width: 100%; height: 50vh; box-sizing: border-box; resize: none; padding: 12px 14px;
    font: inherit; color: var(--trek-fg); background: var(--trek-surface);
    border: 1px solid var(--trek-border); border-radius: var(--trek-radius); outline: none; }
  textarea:focus { border-color: var(--trek-accent); }
</style>
</head>
<body>
<h1>Trail notes</h1>
<p id="said">Waypoints for later. Trek keeps them for this plugin.</p>
<textarea id="notes" placeholder="Left at the fork after the stream…"></textarea>
<script>
  const notes = document.getElementById("notes"), said = document.getElementById("said");
  trek.storage.get().then((kept) => { notes.value = (kept && kept.text) || ""; });
  let timer;
  notes.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(() => trek.storage.set({ text: notes.value })
      .then(() => { said.textContent = "Saved."; }), 400);
  });
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn scripts_follow_keywords() {
        assert_eq!(Script::parse("explain the startup", false), Script::Answer);
        assert_eq!(Script::parse("Run the tools please", false), Script::Tools);
        assert_eq!(
            Script::parse("mock:long 2s", false),
            Script::Long(Duration::from_secs(2))
        );
        assert_eq!(
            Script::parse("mock:long", false),
            Script::Long(Duration::from_secs(30))
        );
        assert_eq!(
            Script::parse("how long is it?", false),
            Script::Answer,
            "bare `long` is just a word"
        );
        assert_eq!(
            Script::parse("mock:stream 2m", false),
            Script::Stream(Duration::from_secs(120))
        );
        assert_eq!(Script::parse("stream the logs", false), Script::Answer);
        assert_eq!(
            Script::parse("mock:explore 5s", false),
            Script::Explore(Duration::from_secs(5))
        );
        assert_eq!(
            Script::parse("mock:task 2s", false),
            Script::Task(Duration::from_secs(2))
        );
        assert_eq!(Script::parse("mock:dev", false), Script::Dev);
        assert_eq!(Script::parse("mock:hold", false), Script::Hold);
        assert_eq!(Script::parse("hold on", false), Script::Answer);
        assert_eq!(
            Script::parse("mock:steps 2s", false),
            Script::Steps(Duration::from_secs(2))
        );
        assert_eq!(Script::parse("the steps to take", false), Script::Answer);
        assert_eq!(
            Script::parse("explore the repo", false),
            Script::Answer,
            "bare `explore` is just a word"
        );
        assert_eq!(Script::parse("mock:prose", false), Script::Prose);
        assert_eq!(
            Script::parse(
                "You are Quill.\n\nNow: mock:say Done.\\nRemember: short",
                false
            ),
            Script::Say("Done.\nRemember: short".into())
        );
        assert_eq!(
            Script::parse("mock:math", false),
            Script::Math { slow: false }
        );
        assert_eq!(
            Script::parse("mock:math stream", false),
            Script::Math { slow: true }
        );
        assert_eq!(
            Script::parse("do the math", false),
            Script::Answer,
            "only by its full name"
        );
        assert_eq!(
            Script::parse("mock:visualization", false),
            Script::Visualization(None)
        );
        assert_eq!(
            Script::parse("mock:visualization flow", false),
            Script::Visualization(Some("flow"))
        );
        assert_eq!(
            Script::parse("mock:visualization nonsense", false),
            Script::Visualization(None)
        );
        assert_eq!(
            Script::parse("mock:visualization stream bar", false),
            Script::VisualizationStream(Some("bar"))
        );
        assert_eq!(
            Script::parse("mock:visualization stream", false),
            Script::VisualizationStream(None)
        );
        assert_eq!(
            Script::parse("mock:visualization invalid", false),
            Script::VisualizationInvalid
        );
        assert_eq!(
            Script::parse("mock:interactive", false),
            Script::Interactive { stream: false }
        );
        assert_eq!(
            Script::parse("mock:interactive stream", false),
            Script::Interactive { stream: true }
        );
        assert_eq!(
            Script::parse("mock:outbound", false),
            Script::Outbound { popups: false }
        );
        assert_eq!(
            Script::parse("mock:outbound popups", false),
            Script::Outbound { popups: true }
        );
        assert_eq!(
            Script::parse("show a visualization", false),
            Script::Answer,
            "only by its full name"
        );
        assert_eq!(
            Script::parse("mock:page", false),
            Script::Page { stream: false }
        );
        // A study session's first message, whatever its topic says, and a card's answer.
        assert_eq!(
            Script::parse(
                "Study session (practice). Follow Trek's study guide at /d/skills/study/SKILL.md — \
                 read it first.\n\nWhat I want to practise: the plan for errors",
                false
            ),
            Script::Study(Tutor::Start(trek_core::study::Kind::Practice))
        );
        assert_eq!(
            Script::parse(
                "Question\nAnswer: A. They are all positive and sum to 1\nConfidence: Sure (95%)\nWorking: (none)",
                false
            ),
            Script::Study(Tutor::Answer)
        );
        assert_eq!(
            Script::parse(
                "Quiz · Question 1 of 5 · Medium\nAnswer: A. To keep the softmax out of its flat ends\nResult: right\nConfidence: Sure (95%)\nWorking: (none)",
                false
            ),
            Script::Study(Tutor::Quizzed)
        );
        assert_eq!(Script::parse("Question: which plan?", false), Script::Plan);
        let reply = Tutor::Answer.reply();
        assert!(reply.contains("```trek-plan\n") && reply.contains("Step 1 of 4"));
        // It asks as the guide says to: the question alone, which Trek draws as the card, and
        // the plan, which Trek draws as its flow.
        assert_eq!(reply.matches("```trek-study\n").count(), 1);
        assert!(!reply.contains("```trek-html") && !reply.contains("```trek-viz"));
        let drawn = trek_core::study::expand_cards(&reply).expect("a card");
        assert_eq!(drawn.matches("```trek-html\n").count(), 1);
        assert_eq!(drawn.matches("```trek-viz\n").count(), 1);
        // The trail: the plan's first step, current.
        let trail = trek_core::study::plan::trail(&[&drawn]).expect("a plan");
        assert_eq!((trail.at, trail.of), (1, 4));
        assert_eq!(
            Script::parse("mock:page stream", false),
            Script::Page { stream: true }
        );
        assert_eq!(
            Script::parse("turn the page", false),
            Script::Answer,
            "bare `page` is just a word"
        );
        assert_eq!(
            Script::parse("/compact", false),
            Script::Compact,
            "the agent's own command"
        );
        assert_eq!(
            Script::parse("mock:write CHANGELOG.md", false),
            Script::Write(Some("CHANGELOG.md".into())),
            "the file's name as written"
        );
        assert_eq!(
            Script::parse("mock:watch-run 39779843418", false),
            Script::WatchRun("39779843418".into())
        );
        assert_ne!(
            Script::parse("mock:watch-run 1;rm", false),
            Script::WatchRun("1;rm".into()),
            "only an id goes on the command line"
        );
        assert_eq!(
            Script::parse("mock:checks 43", false),
            Script::Checks("43".into())
        );
        assert_ne!(
            Script::parse("mock:checks 43;rm", false),
            Script::Checks("43;rm".into()),
            "only a number goes on the command line"
        );
        assert_eq!(
            Script::parse("Start one: mock:write docs/Notes.md.", false),
            Script::Write(Some("docs/Notes.md".into()))
        );
        assert_eq!(
            Script::parse(
                &trek_core::inline_edit::with_block("make it loud", "src/a.rs", (2, 3)),
                false
            ),
            Script::InlineEdit {
                path: "src/a.rs".into(),
                lines: (2, 3)
            }
        );
        assert_eq!(Script::parse("mock:history", false), Script::History(100));
        assert_eq!(
            Script::parse("mock:history 500", false),
            Script::History(500)
        );
        assert_eq!(
            Script::parse("mock:history 999999", false),
            Script::History(MAX_HISTORY)
        );
        assert_eq!(
            Script::parse("the history of it", false),
            Script::Answer,
            "only by its full name"
        );
        assert_eq!(
            Script::parse("purple prose", false),
            Script::Answer,
            "bare `prose` is just a word"
        );
        assert_eq!(
            Script::parse("send subagents 300ms", false),
            Script::Agents(Some(Duration::from_millis(300)))
        );
        assert_eq!(Script::parse("ask a question", false), Script::Questions);
        assert_eq!(Script::parse("mock:permission", false), Script::Permission);
        assert_eq!(Script::parse("anything", true), Script::Plan);
        assert_eq!(Script::parse("Error!", false), Script::Error);
        assert_eq!(
            Script::parse("mock:limit 5s", false),
            Script::Limit(Duration::from_secs(5))
        );
        assert_eq!(
            Script::parse("mock:limit", false),
            Script::Limit(Duration::from_secs(5))
        );
        assert_eq!(
            Script::parse("mock:nearlimit 10m", false),
            Script::NearLimit(Duration::from_secs(600))
        );
        assert_eq!(
            Script::parse("the rate limit", false),
            Script::Answer,
            "bare `limit` is just a word"
        );
        assert_eq!(
            Script::parse("mock:consult mock:long 2s", false),
            Script::Delegate { wait: true },
            "the first keyword is the parent's"
        );
        assert_eq!(
            Script::parse("mock:delegate", false),
            Script::Delegate { wait: false }
        );
        assert_eq!(
            Script::parse("mock:handoff mock:long 2s", false),
            Script::Handoff
        );
        assert_eq!(
            Script::parse("mock:tell stop_first Say where the plan stands", false),
            Script::Tell,
            "whatever the message says"
        );
        assert_eq!(
            Script::parse("mock:tell after_turn mock:say hello", false),
            Script::Tell,
            "the message is for the other thread's agent to play"
        );
        assert_eq!(
            Script::parse("mock:say hello", false),
            Script::Say("hello".into())
        );
        assert_eq!(Script::parse("consult a friend", false), Script::Answer);
        assert_eq!(
            Script::parse("[Trek] Sub-agent “x” failed: error", false),
            Script::Wake
        );
        assert_eq!(
            Script::parse("mock:verify the notes", false),
            Script::Verify { broken: false }
        );
        assert_eq!(
            Script::parse("mock:verify broken notes", false),
            Script::Verify { broken: true }
        );
        assert_eq!(
            Script::parse("mock:design an error budget", false),
            Script::Design,
            "the first keyword decides"
        );
        assert_eq!(
            Script::parse("mock:judge these: Design A has an error path", false),
            Script::Judge
        );
        assert_eq!(Script::parse("mock:told", false), Script::Told);
        assert_eq!(Script::parse("mock:mcp", false), Script::Mcp);
        assert_eq!(Script::parse("mock:paper", false), Script::Paper);
        assert_eq!(Script::parse("mock:video", false), Script::Video);
        assert_eq!(Script::parse("mock:computer", false), Script::Computer);
        assert_eq!(
            Script::parse("mock:computer-refused", false),
            Script::ComputerRefused
        );
        assert_eq!(Script::parse("mock:protected", false), Script::Protected);
        assert_eq!(
            Script::parse("mock:browser approvals", false),
            Script::Browser
        );
        assert_eq!(Script::parse("mock:simtest", false), Script::SimTest);
        assert_eq!(Script::parse("mock:simcheck", false), Script::SimCheck);
        assert_eq!(
            Script::parse("Check the Threads screen on the simulator", false),
            Script::SimCheck
        );
        assert_eq!(
            Script::parse("what were you told", false),
            Script::Answer,
            "bare `told` is just a word"
        );
    }

    #[test]
    fn what_trek_adds_to_a_message_decides_the_script() {
        use trek_core::orchestrate::{Consult, Consultant, Style, consult_prompt};
        // Whatever the words say ("plan", "error"), a request to restate is played as one.
        let restate = trek_core::restate::with_restate("plan the error pages");
        assert_eq!(Script::parse(&restate, false), Script::Restate);
        assert_eq!(
            Script::parse(&restate, true),
            Script::Restate,
            "in plan mode too"
        );
        let c = Consult {
            consultants: vec![Consultant {
                agent: trek_core::AgentId::Direct(PROVIDER.into()),
                model: "mock-deep".into(),
                effort: trek_core::Effort::High,
            }],
            style: Style::Arena,
            implement: false,
            judge: None,
        };
        assert_eq!(
            Script::parse(
                &consult_prompt("rate-limit the webhooks", &c, |_| "Deep".into()),
                false
            ),
            Script::Arena
        );
        let advise = Consult {
            style: Style::Advise,
            ..c
        };
        assert_eq!(
            Script::parse(
                &consult_prompt("explain it", &advise, |_| "Deep".into()),
                false
            ),
            Script::Answer,
            "an ordinary consult is the words' to decide"
        );
        assert_eq!(
            Script::parse(
                "Set up verification following `/x/skills/create-verification-skill/SKILL.md`",
                false
            ),
            Script::SetupVerification
        );
        assert_eq!(
            Script::parse(
                "Maintain it following `/x/maintain-verification-skill/SKILL.md`",
                false
            ),
            Script::MaintainVerification
        );
    }

    #[test]
    fn durations_parse() {
        assert_eq!(parse_duration("500ms"), Some(Duration::from_millis(500)));
        assert_eq!(parse_duration("2m"), Some(Duration::from_secs(120)));
        assert_eq!(parse_duration("abc"), None);
        assert_eq!(parse_duration("10"), None);
        // Huge values are capped rather than overflowing.
        assert_eq!(parse_duration("999999999999999999m"), Some(MAX_DURATION));
        assert_eq!(parse_duration("99999999999s"), Some(MAX_DURATION));
        assert_eq!(
            parse_duration("99999999999999999999999s"),
            None,
            "not a u64"
        );
    }

    #[test]
    fn titles_follow_the_script() {
        assert_eq!(title("explain the startup"), "How the app starts");
        assert_eq!(title("mock:long 5s"), "Run the full test suite");
        assert_eq!(title("ask a question"), "Choose a database");
        assert_eq!(title("mock:write"), "Add a note");
        assert_eq!(
            title("mock:visualization"),
            "Compare release health dashboards"
        );
        assert_eq!(title("mock:page stream"), "Check the monitor arm fits");
        assert_eq!(
            title("write it down"),
            "How the app starts",
            "only `mock:write` writes"
        );
    }

    #[test]
    fn mock_edits_stay_in_the_session_s_folder() {
        assert!(in_folder("NOTES.md") && in_folder("docs/a.md"));
        assert!(
            !in_folder("../x.md")
                && !in_folder("a/../../x.md")
                && !in_folder("/etc/hosts")
                && !in_folder("~/x.md")
        );
        assert_eq!(
            Script::parse("mock:write ../escape.md", false),
            Script::Write(None)
        );
        // Byte offsets of a lowercased "İ" don't match the original's.
        assert_eq!(
            after_keyword("İİ MOCK:PAIR review İt", &["mock:pair"]),
            Some("review İt")
        );
        assert_eq!(after_keyword("İ mock:consult", &["mock:consult"]), None);
    }

    #[test]
    fn mock_edits_leave_files_they_cant_read_alone() {
        let dir = std::env::temp_dir().join(format!("trek-mock-unreadable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let binary = [0xffu8, 0xfe, b'\n', 0x80];
        std::fs::write(dir.join("bin.rs"), binary).unwrap();
        std::fs::write(dir.join("NOTES.md"), binary).unwrap();
        trek_core::runtime().block_on(async {
            let mut c = config(None, None, false, None);
            c.cwd = dir.clone();
            let m = Live::of(c);
            for prompt in [
                trek_core::inline_edit::with_block("loud", "bin.rs", (1, 1)),
                trek_core::inline_edit::with_block("loud", "../bin.rs", (1, 1)),
                "mock:write".into(),
            ] {
                m.prompt(&prompt).await;
                let events = m.turn().await;
                assert!(
                    events
                        .iter()
                        .any(|e| matches!(e, AgentEvent::ToolFinished { ok: false, .. })),
                    "{prompt}: {events:?}"
                );
            }
        });
        assert_eq!(std::fs::read(dir.join("bin.rs")).unwrap(), binary);
        assert_eq!(std::fs::read(dir.join("NOTES.md")).unwrap(), binary);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tokens_rebuild_the_text() {
        for text in [
            ANSWER,
            PLAN,
            PROSE,
            PROSE_THOUGHT,
            MATH,
            MATH_THOUGHT,
            VISUALIZATION,
            "short",
            "ünïcödé words stream fine",
        ] {
            assert_eq!(tokens(text).concat(), text);
            assert!(tokens(text).iter().all(|t| !t.is_empty()));
        }
    }

    #[test]
    fn visualization_script_streams_valid_native_blocks() {
        fn blocks(text: &str) -> Vec<trek_core::visualization::Visualization> {
            text.split("```trek-viz\n")
                .skip(1)
                .map(|tail| {
                    tail.split_once("\n```")
                        .expect("closed visualization fence")
                        .0
                })
                .map(|block| {
                    trek_core::visualization::parse(block)
                        .expect("mock emits a valid visualization")
                })
                .collect()
        }
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt("mock:visualization").await;
            let events = m.turn().await;
            assert_eq!(text(&events), VISUALIZATION);
            assert_eq!(blocks(VISUALIZATION).len(), 4);
            m.prompt("mock:visualization layers").await;
            let events = m.turn().await;
            assert_eq!(
                blocks(&text(&events))
                    .iter()
                    .map(|v| v.content.kind())
                    .collect::<Vec<_>>(),
                vec!["layers"]
            );
        });
        // One example of every type, each exactly one block of that type.
        assert_eq!(
            VIZ_GALLERY.iter().map(|(k, _)| *k).collect::<Vec<_>>(),
            trek_core::visualization::TYPES
        );
        for (kind, answer) in VIZ_GALLERY {
            assert_eq!(
                blocks(answer)
                    .iter()
                    .map(|v| v.content.kind())
                    .collect::<Vec<_>>(),
                vec![*kind]
            );
            assert_eq!(tokens(answer).concat(), *answer);
        }
    }

    #[test]
    fn page_script_streams_one_whole_page_between_prose() {
        let blocks: Vec<&str> = PAGE
            .split("```trek-html\n")
            .skip(1)
            .map(|tail| tail.split_once("\n```").expect("a closed page fence").0)
            .collect();
        assert_eq!(blocks.len(), 1);
        let html = blocks[0];
        assert_eq!(
            trek_core::artifact::title(html).as_deref(),
            Some("Monitor arm: will the clamp fit?")
        );
        // Offline: nothing from the web but the one link, which is the browser's to open.
        assert!(!html.contains("<script src") && !html.contains("<link"));
        for part in [
            "role=\"tab\"",
            "<canvas",
            "aria-sort",
            "--trek-accent",
            "--trek-bg",
            "pointermove",
        ] {
            assert!(html.contains(part), "{part}");
        }
        // Prose on both sides, more after it than a screenful's worth of lines.
        let (before, after) = PAGE.split_once("```trek-html").unwrap();
        assert!(!before.trim().is_empty());
        assert!(after.rsplit_once("\n```").unwrap().1.lines().count() > 12);
        assert_eq!(tokens(PAGE).concat(), PAGE);
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt("mock:page stream").await;
            assert_eq!(text(&m.turn().await), PAGE);
        });
    }

    struct Live {
        commands: async_channel::Sender<Command>,
        events: async_channel::Receiver<AgentEvent>,
    }

    impl Live {
        fn start(hand_holding: HandHolding, plan: bool) -> Live {
            set_pace(0.);
            let config = SessionConfig {
                agent: trek_core::AgentId::Direct(PROVIDER.into()),
                cwd: PathBuf::from("/tmp"),
                model: None,
                effort: trek_core::Effort::Low,
                hand_holding,
                plan,
                read_only: false,
                resume: None,
                resume_at: None,
                fork: false,
                recap: None,
                fast: None,
                mcp_servers: vec![],
                instructions: None,
                read_dirs: vec![],
                claude_extra_tools: false,
                compact_claude_at: None,
                script: false,
                transcript: None,
                bot: None,
                ignore_project_config: false,
            };
            Live::of(config)
        }

        fn of(config: SessionConfig) -> Live {
            set_pace(0.);
            let h = crate::start(config);
            Live {
                commands: h.commands,
                events: h.events,
            }
        }

        async fn send(&self, cmd: Command) {
            self.commands.send(cmd).await.unwrap();
        }

        async fn prompt(&self, text: &str) {
            self.send(Command::Prompt {
                text: text.into(),
                images: vec![],
            })
            .await;
        }

        /// Events up to and including the first one `stop` accepts.
        async fn until(&self, stop: impl Fn(&AgentEvent) -> bool) -> Vec<AgentEvent> {
            let mut out = vec![];
            loop {
                let ev = tokio::time::timeout(Duration::from_secs(10), self.events.recv())
                    .await
                    .expect("mock stalled")
                    .expect("mock exited");
                let done = stop(&ev);
                out.push(ev);
                if done {
                    return out;
                }
            }
        }

        async fn turn(&self) -> Vec<AgentEvent> {
            self.until(|e| matches!(e, AgentEvent::TurnComplete { .. }))
                .await
        }
    }

    fn text(events: &[AgentEvent]) -> String {
        events
            .iter()
            .filter_map(|e| {
                if let AgentEvent::TextDone(t) = e {
                    Some(t.as_str())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn config(
        resume: Option<&str>,
        at: Option<&str>,
        fork: bool,
        recap: Option<&str>,
    ) -> SessionConfig {
        SessionConfig {
            agent: trek_core::AgentId::Direct(PROVIDER.into()),
            cwd: PathBuf::from("/tmp"),
            model: None,
            effort: trek_core::Effort::Low,
            hand_holding: HandHolding::Auto,
            plan: false,
            read_only: false,
            resume: resume.map(String::from),
            resume_at: at.map(String::from),
            fork,
            recap: recap.map(String::from),
            fast: None,
            mcp_servers: vec![],
            instructions: None,
            read_dirs: vec![],
            claude_extra_tools: false,
            compact_claude_at: None,
            script: false,
            transcript: None,
            bot: None,
            ignore_project_config: false,
        }
    }

    #[test]
    fn sessions_resume_partway_fork_or_fall_back_to_a_recap() {
        let said = |m: &str, t: &str| (m.to_string(), t.to_string());
        HISTORY.lock().unwrap().insert(
            "s".into(),
            vec![
                said("m1", "one"),
                said("m2", "two"),
                said("m2", "steered"),
                said("m3", "three"),
            ],
        );
        // A fork through a turn copies the history up to it; the session is left as it was.
        let (fork, at, recap) = open_session(&config(Some("s"), Some("m2"), true, Some("recap")));
        assert!(fork != "s" && at.as_deref() == Some("m2") && recap.is_none());
        assert_eq!(remembered(&fork), ["one", "two", "steered"]);
        assert_eq!(remembered("s").len(), 4);
        // In place: the same session, cut back.
        let (id, at, _) = open_session(&config(Some("s"), Some("m1"), false, None));
        assert_eq!((id.as_str(), at.as_deref()), ("s", Some("m1")));
        assert_eq!(remembered("s"), ["one"]);
        // A point it doesn't have: a new session, with the recap to go with the first message.
        let (id, at, recap) =
            open_session(&config(Some("s"), Some("gone"), false, Some("User: one")));
        assert!(id != "s" && at.is_none() && recap.as_deref() == Some("User: one"));
        assert!(remembered(&id).is_empty());
        // Resumed whole, and new.
        assert_eq!(open_session(&config(Some("s"), None, false, None)).0, "s");
        assert!(
            open_session(&config(None, None, false, None))
                .0
                .starts_with("mock-session-")
        );
    }

    #[test]
    fn a_session_taken_back_remembers_only_what_was_kept() {
        trek_core::runtime().block_on(async {
            set_pace(0.);
            let open = |c: SessionConfig| {
                let h = crate::start(c);
                Live {
                    commands: h.commands,
                    events: h.events,
                }
            };
            let m = open(config(None, None, false, None));
            let started = m.until(|e| matches!(e, AgentEvent::Started { .. })).await;
            let Some(AgentEvent::Started { native_id, .. }) = started.last() else {
                panic!()
            };
            let mark = |events: &[AgentEvent]| {
                events
                    .iter()
                    .find_map(|e| {
                        if let AgentEvent::Mark(m) = e {
                            Some(m.clone())
                        } else {
                            None
                        }
                    })
                    .unwrap()
            };
            m.prompt("apple").await;
            let first = mark(&m.turn().await);
            m.prompt("banana").await;
            m.turn().await;
            m.prompt("recall").await;
            assert_eq!(text(&m.turn().await), "I remember: apple | banana");
            m.send(Command::Shutdown).await;

            // Cut back to the first turn: the second is forgotten.
            let back = open(config(Some(native_id), Some(&first), false, None));
            let started = back.until(|e| matches!(e, AgentEvent::Mark(_))).await;
            assert!(started.contains(&AgentEvent::Started {
                native_id: native_id.clone(),
                model: Some("mock-swift".into())
            }));
            back.prompt("recall").await;
            assert_eq!(text(&back.turn().await), "I remember: apple");

            // A new session primed with a recap remembers what the recap says.
            let recapped = open(config(
                None,
                None,
                false,
                Some("User: apple\n\nAssistant: OK\n\nUser: cherry"),
            ));
            recapped.prompt("recall").await;
            assert_eq!(text(&recapped.turn().await), "I remember: apple | cherry");
        });
    }

    /// `mock:simcheck` shows the work as a thread would: a build in a shell, then Trek's own
    /// simulator tools under the names Trek knows them by (so the Simulator tool comes forward),
    /// each finished, and an answer about the screen. It runs nothing and reaches no simulator.
    #[test]
    fn sim_check_plays_a_build_and_the_simulator_tools_then_says_what_it_saw() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("Check the Threads screen on the simulator").await;
            let events = m.turn().await;
            let started: Vec<(&str, &str)> = events
                .iter()
                .filter_map(|e| {
                    if let AgentEvent::ToolStarted { title, detail, .. } = e {
                        Some((title.as_str(), detail.as_str()))
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(started.len(), 7, "{started:?}");
            assert!(
                started[0].0 == "Run command" && started[0].1.starts_with("xcodebuild "),
                "{started:?}"
            );
            assert_eq!(
                started[1..]
                    .iter()
                    .map(|(t, _)| t.rsplit("__").next().unwrap())
                    .collect::<Vec<_>>(),
                [
                    "sim_install",
                    "sim_launch",
                    "sim_elements",
                    "sim_tap",
                    "sim_tap",
                    "sim_screenshot"
                ]
            );
            assert!(
                started[1..]
                    .iter()
                    .all(|(t, _)| trek_ipc::simtest::is_sim_tool(t)),
                "{started:?}"
            );
            let finished = events
                .iter()
                .filter(|e| matches!(e, AgentEvent::ToolFinished { ok: true, .. }))
                .count();
            assert_eq!(finished, 7, "every call ends well");
            assert_eq!(text(&events), SIM_CHECK);
            assert!(matches!(
                events.last(),
                Some(AgentEvent::TurnComplete { error: None, .. })
            ));
            assert_eq!(title("mock:simcheck"), "Check the Threads screen");
        });
    }

    /// `mock:scene` plays the turn its file describes: words, calls with their output, an edit
    /// with its lines, a question with its own options, and the answer in what it says next.
    #[test]
    fn a_scene_file_is_played_step_by_step() {
        let file = std::env::temp_dir().join(format!("trek-mock-scene-{}", std::process::id()));
        std::fs::write(
            &file,
            "# a note\n\
             say Two ways work.\\nI'll ask.\n\
             run pnpm test => 212 passed\n\
             tool mcp__trek-browser__browser_open | http://localhost:5173/ => Opened\n\
             edit src/app.ts +18 -6\n\
             ask Ship | Which one ships? | The fast one :: A stale first view | The small one\n\
             say Shipping: {answer}.\n",
        )
        .unwrap();
        let prompt = format!("Cut the cold start mock:scene {}", file.display());
        assert_eq!(
            Script::parse(&prompt, false),
            Script::Scene(file.display().to_string())
        );
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt(&prompt).await;
            let events = m
                .until(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
                .await;
            assert_eq!(text(&events), "Two ways work.\nI'll ask.");
            let calls: Vec<(&str, &str)> = events
                .iter()
                .filter_map(|e| match e {
                    AgentEvent::ToolStarted { title, detail, .. } => {
                        Some((title.as_str(), detail.as_str()))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                calls,
                [
                    ("Run command", "pnpm test"),
                    ("mcp__trek-browser__browser_open", "http://localhost:5173/"),
                    ("Edit", "src/app.ts"),
                ]
            );
            assert!(events.iter().any(
                |e| matches!(e, AgentEvent::ToolFinished { output, .. } if output == "212 passed")
            ));
            assert!(events.iter().any(|e| matches!(
                e,
                AgentEvent::DiffStat {
                    additions: 18,
                    deletions: 6
                }
            )));
            let Some(AgentEvent::PermissionRequest {
                request_id,
                prompt: Some(Prompt::Questions(asked)),
                ..
            }) = events.last()
            else {
                panic!("no question: {:?}", events.last());
            };
            assert_eq!(asked.len(), 1);
            assert_eq!(asked[0].header, "Ship");
            assert_eq!(asked[0].question, "Which one ships?");
            assert_eq!(
                asked[0].options,
                [
                    ("The fast one".to_string(), "A stale first view".to_string()),
                    ("The small one".to_string(), String::new()),
                ]
            );
            m.send(Command::Answer {
                request_id: request_id.clone(),
                answers: vec![("Which one ships?".into(), "The small one".into())],
            })
            .await;
            assert_eq!(text(&m.turn().await), "Shipping: The small one.");
        });
        let _ = std::fs::remove_file(&file);
    }

    /// `mock:run` and `mock:ask` at a prompt's end name the approval's command and word the first
    /// question; without them both scenes say what they always have.
    #[test]
    fn a_prompt_can_name_the_command_and_word_the_question() {
        let command = |events: &[AgentEvent]| {
            events.iter().find_map(|e| {
                if let AgentEvent::ToolStarted { title, detail, .. } = e {
                    (title == "Run command").then(|| detail.clone())
                } else {
                    None
                }
            })
        };
        let asked = |events: &[AgentEvent]| {
            events.iter().find_map(|e| {
                if let AgentEvent::PermissionRequest {
                    prompt: Some(Prompt::Questions(q)),
                    ..
                } = e
                {
                    Some(q[0].question.clone())
                } else {
                    None
                }
            })
        };
        let waits = |e: &AgentEvent| matches!(e, AgentEvent::PermissionRequest { .. });
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt("Apply the migration once I give permission mock:run make migrate")
                .await;
            assert_eq!(
                command(&m.until(waits).await).as_deref(),
                Some("make migrate")
            );
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt("Apply the migration once I give permission").await;
            assert_eq!(
                command(&m.until(waits).await).as_deref(),
                Some("./scripts/migrate.sh --apply")
            );
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt("One question first mock:ask Which database?")
                .await;
            assert_eq!(
                asked(&m.until(waits).await).as_deref(),
                Some("Which database?")
            );
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt("One question first").await;
            assert_eq!(
                asked(&m.until(waits).await).as_deref(),
                Some("Which database should the service use?")
            );
        });
    }

    #[test]
    fn plays_an_answer_with_streamed_text() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Supervised, false);
            let start = m.until(|e| matches!(e, AgentEvent::Context { .. })).await;
            assert!(matches!(&start[0], AgentEvent::Started { native_id, .. } if native_id.starts_with("mock-")));
            m.prompt("explain").await;
            let events = m.turn().await;
            let streamed: String = events.iter().filter_map(|e| if let AgentEvent::TextDelta(t) = e { Some(t.as_str()) } else { None }).collect();
            assert_eq!(streamed, ANSWER);
            assert!(events.iter().filter(|e| matches!(e, AgentEvent::TextDelta(_))).count() > 20, "streams token by token");
            assert!(events.iter().any(|e| matches!(e, AgentEvent::ReasoningDelta(_))));
            // The turn's tokens, on the session's model, just before it ends.
            let n = events.len();
            assert!(matches!(&events[n - 2], AgentEvent::Usage { model: Some(m), tokens, .. } if m == "mock-swift" && tokens.output > 0), "{:?}", &events[n - 2]);
            assert!(matches!(events.last(), Some(AgentEvent::TurnComplete { error: None, .. })));
        });
    }

    #[test]
    fn restating_says_it_back_and_does_nothing_else() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::FullAccess, false);
            m.prompt(&trek_core::restate::with_restate(
                "Fix the flaky upload test.",
            ))
            .await;
            let events = m.turn().await;
            let said = text(&events);
            assert!(
                said.contains("in my own words")
                    && said.contains("you'd like me to fix the flaky upload test.")
                    && said.contains("I haven't changed anything"),
                "{said}"
            );
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::ToolStarted { .. })),
                "nothing done yet"
            );
        });
    }

    /// On both platforms: a shell script and `/bin/sh` on the Mac; a batch file, typed as
    /// PowerShell and cmd.exe users write it (`.\.agents\…\app.cmd`) and run by cmd.exe, on Windows.
    #[test]
    fn it_sets_up_a_verification_skill_then_verifies_with_its_cli() {
        let dir = std::env::temp_dir().join(format!("trek-mock-verify-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        trek_core::runtime().block_on(async {
            let m = Live::of(SessionConfig { cwd: dir.clone(), ..config(None, None, false, None) });
            m.prompt("Set up a verification skill, following Trek's guide in `/x/skills/create-verification-skill/SKILL.md`.").await;
            let events = m.turn().await;
            assert!(matches!(events.last(), Some(AgentEvent::TurnComplete { error: None })), "{events:?}");
        });
        // Trek finds what it made, and its CLI really runs.
        let found = trek_core::verification::find(&dir).expect("a verification skill");
        let cli = format!("./.agents/skills/verify-app/scripts/{VERIFY_CLI}");
        assert_eq!(
            (found.name.as_str(), found.cli.as_deref()),
            ("verify-app", Some(cli.as_str()))
        );
        assert!(found.dir.join("references/features/README.md").exists());
        let out = std::process::Command::new(found.dir.join("scripts").join(VERIFY_CLI))
            .arg("check")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("\"ok\":true"));
        let ran_as = typed(&cli);
        if cfg!(windows) {
            assert_eq!(ran_as, r".\.agents\skills\verify-app\scripts\app.cmd");
        }
        // Told about it, a session checks its change with the CLI.
        let notes = trek_core::verification::instructions(
            &trek_core::verification::record(&found, None, None),
            &dir,
            &dir,
        );
        trek_core::runtime().block_on(async {
            let m = Live::of(SessionConfig { cwd: dir.clone(), instructions: Some(notes), ..config(None, None, false, None) });
            m.prompt("mock:verify the notes change").await;
            let events = m.turn().await;
            assert!(
                events.iter().any(|e| matches!(e, AgentEvent::ToolStarted { title, detail, .. } if title == "Run command" && *detail == format!("{ran_as} check --json"))),
                "{events:?}"
            );
            // Trek reads that command as running the CLI, on either platform.
            let needle = trek_core::verification::needle(&cli).unwrap();
            assert!(trek_core::verification::runs(&needle, &format!("{ran_as} check --json")));
            let ran = |events: &[AgentEvent]| events.iter().rev().find_map(|e| if let AgentEvent::ToolFinished { output, ok, .. } = e { Some((output.clone(), *ok)) } else { None }).unwrap();
            assert_eq!(ran(&events), ("{\"ok\":true,\"checks\":[\"build\",\"launch\",\"smoke\"]}".to_string(), true), "what the CLI printed");
            // A change the CLI catches: the run fails, and the mock says so.
            m.prompt("mock:verify broken").await;
            let events = m.turn().await;
            let (output, ok) = ran(&events);
            assert!(!ok && output.contains("loading notes panics"), "{output}");
            assert!(text(&events).contains(&format!("`{ran_as} check` fails")));
            // Without a skill, it says so.
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("mock:verify").await;
            assert!(text(&m.turn().await).contains("no verification skill yet"));
            // Maintaining it adds what the Feature Map lacked.
            let m = Live::of(SessionConfig { cwd: dir.clone(), ..config(None, None, false, None) });
            m.prompt("Maintain it, following `/x/maintain-verification-skill/SKILL.md`.").await;
            m.turn().await;
        });
        assert!(
            std::fs::read_to_string(found.dir.join("references/features/README.md"))
                .unwrap()
                .contains("settings.md")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn its_own_models_cost_nothing_and_mock_cost_has_a_real_price() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            let start = m.until(|e| matches!(e, AgentEvent::Context { .. })).await;
            assert!(
                start.contains(&AgentEvent::Billing(crate::Billing::Local)),
                "{start:?}"
            );
            m.prompt("explain").await;
            let events = m.turn().await;
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::Usage { cost: None, .. })),
                "the mock's models have no price"
            );
            m.prompt("mock:cost").await;
            let events = m.turn().await;
            assert!(events.contains(&AgentEvent::Billing(crate::Billing::Metered)));
            let Some(AgentEvent::Usage {
                model: Some(model),
                cost: Some(cost),
                ..
            }) = events
                .iter()
                .find(|e| matches!(e, AgentEvent::Usage { .. }))
            else {
                panic!("{events:?}")
            };
            // 2,400 × $2 + 1,850 × $10 + 182,000 × $0.10 + 12,600 × $4 (1-hour writes), per million.
            assert_eq!(model, "claude-sonnet-5-5");
            assert!(
                (cost.usd - (0.0048 + 0.0185 + 0.0182 + 0.0504)).abs() < 1e-9,
                "{cost:?}"
            );
            m.prompt("mock:cost plan").await;
            assert!(
                m.turn()
                    .await
                    .contains(&AgentEvent::Billing(crate::Billing::Plan(Some(
                        "Claude Max".into()
                    ))))
            );
        });
    }

    #[test]
    fn permission_waits_for_the_user() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Supervised, false);
            m.prompt("mock:permission").await;
            let events = m
                .until(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
                .await;
            let Some(AgentEvent::PermissionRequest {
                request_id,
                prompt: None,
                ..
            }) = events.last()
            else {
                panic!("{events:?}")
            };
            m.send(Command::Respond {
                request_id: request_id.clone(),
                decision: Decision::Deny,
            })
            .await;
            let events = m.turn().await;
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::ToolFinished { ok: false, .. }))
            );
            assert!(text(&events).contains("won't run it"));
            // Full access: no prompt at all.
            m.send(Command::SetHandHolding(HandHolding::FullAccess))
                .await;
            m.prompt("permission again").await;
            let events = m.turn().await;
            assert!(
                !events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
            );
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::ToolFinished { ok: true, .. }))
            );
        });
    }

    #[test]
    fn questions_take_answers() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("a question for you").await;
            let events = m
                .until(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
                .await;
            let Some(AgentEvent::PermissionRequest {
                request_id,
                prompt: Some(Prompt::Questions(q)),
                ..
            }) = events.last()
            else {
                panic!("{events:?}")
            };
            assert_eq!(q.len(), 2);
            assert!(q[1].multi);
            m.send(Command::Answer {
                request_id: request_id.clone(),
                answers: vec![(q[0].question.clone(), "Postgres".into())],
            })
            .await;
            assert!(text(&m.turn().await).contains("**Postgres**"));
        });
    }

    #[test]
    fn plan_mode_ends_in_a_plan() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, true);
            m.prompt("add auth").await;
            let events = m
                .until(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
                .await;
            let Some(AgentEvent::PermissionRequest {
                request_id,
                prompt: Some(Prompt::Plan(plan)),
                ..
            }) = events.last()
            else {
                panic!("{events:?}")
            };
            assert!(plan.contains("require_session"));
            m.send(Command::Respond {
                request_id: request_id.clone(),
                decision: Decision::Allow,
            })
            .await;
            let events = m.turn().await;
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::DiffStat { .. }))
            );
            // Approving leaves plan mode: the next prompt is answered normally.
            m.prompt("thanks").await;
            assert!(
                !m.turn()
                    .await
                    .iter()
                    .any(|e| matches!(e, AgentEvent::PermissionRequest { .. }))
            );
        });
    }

    #[test]
    fn background_agents_finish_after_the_turn() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("subagents 30ms").await;
            let first = m.turn().await;
            let out = first
                .iter()
                .find_map(|e| {
                    if let AgentEvent::Background(b) = e {
                        Some(b.clone())
                    } else {
                        None
                    }
                })
                .expect("a background set");
            assert_eq!(
                out.iter()
                    .map(|t| (t.kind, t.title.as_str()))
                    .collect::<Vec<_>>(),
                [
                    (BackgroundKind::Agent, "Map the HTTP routes"),
                    (BackgroundKind::Agent, "Audit error handling")
                ]
            );
            let tasks = first
                .iter()
                .filter(|e| {
                    matches!(
                        e,
                        AgentEvent::Task {
                            description: Some(_),
                            ..
                        }
                    )
                })
                .count();
            assert_eq!(tasks, 2);
            let rest = m.turn().await;
            assert!(
                rest.iter()
                    .any(|e| matches!(e, AgentEvent::TaskStep { title, .. } if title == "Read")),
                "{rest:?}"
            );
            assert!(rest.contains(&AgentEvent::Background(vec![])));
            assert_eq!(
                rest.iter()
                    .filter(|e| matches!(
                        e,
                        AgentEvent::Task {
                            done: Some(true),
                            ..
                        }
                    ))
                    .count(),
                2
            );
            assert!(text(&rest).contains("reported back"));
        });
    }

    #[test]
    fn a_stopped_background_agent_gets_a_turn_saying_so() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("subagents 30s").await;
            let first = m.turn().await;
            let out = first
                .iter()
                .find_map(|e| {
                    if let AgentEvent::Background(b) = e {
                        Some(b.clone())
                    } else {
                        None
                    }
                })
                .expect("a background set");
            m.send(Command::StopTask {
                id: out[0].id.clone(),
            })
            .await;
            // As Claude Code does (recorded live): the call fails, and a turn of its own says so.
            let echo = m.turn().await;
            assert!(
                echo.contains(&AgentEvent::Task {
                    id: out[0].id.clone(),
                    description: None,
                    activity: None,
                    tool_uses: None,
                    done: Some(false)
                }),
                "{echo:?}"
            );
            assert!(text(&echo).contains("was stopped"), "{echo:?}");
        });
    }

    #[test]
    fn a_dev_server_runs_on_after_the_turn_and_stops_when_asked() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("mock:server").await;
            let turn = m.turn().await;
            let Some(AgentEvent::Background(b)) = turn.iter().find(|e| matches!(e, AgentEvent::Background(_))) else { panic!("{turn:?}") };
            assert_eq!((b[0].kind, b[0].title.as_str(), b[0].readable, b[0].stoppable), (BackgroundKind::Shell, "npm run dev", true, true));
            let id = b[0].id.clone();
            assert!(text(&turn).contains("http://localhost:5173"));
            // Its whole output goes to a file too, which its call says where, as Claude Code's do.
            let file = turn.iter().find_map(|e| match e {
                AgentEvent::ToolFinished { output, .. } => output.split("written to: ").nth(1).map(|p| std::path::PathBuf::from(p.trim_end_matches('.'))),
                _ => None,
            });
            let file = file.expect("the call says where its output goes");
            assert!(std::fs::read_to_string(&file).unwrap().contains("ready in 312 ms"));
            // Read between turns, with no turn of its own.
            m.send(Command::ReadTask { id: id.clone() }).await;
            let read = m.until(|e| matches!(e, AgentEvent::TaskOutput { .. })).await;
            assert!(matches!(read.last(), Some(AgentEvent::TaskOutput { id: i, output }) if *i == id && output.contains("ready in")), "{read:?}");
            assert!(!read.iter().any(|e| matches!(e, AgentEvent::TurnComplete { .. })));
            m.send(Command::StopTask { id: id.clone() }).await;
            assert_eq!(m.until(|e| matches!(e, AgentEvent::Background(_))).await.last(), Some(&AgentEvent::Background(vec![])));
            assert!(!file.exists(), "it goes with the server");
            // Gone: nothing left to read.
            m.send(Command::ReadTask { id }).await;
            m.prompt("hello").await;
            assert!(!m.turn().await.iter().any(|e| matches!(e, AgentEvent::TaskOutput { .. })));
        });
    }

    #[test]
    fn two_sessions_servers_never_share_an_output_file() {
        // Both are task "mock-shell-1" in their own session; one ending mustn't take the other's file.
        let task = || BackgroundTask {
            id: "mock-shell-1".into(),
            kind: BackgroundKind::Shell,
            title: "npm run dev".into(),
            call: None,
            readable: true,
            stoppable: true,
        };
        let (a, b) = (Jobs::default(), Jobs::default());
        let (fa, fb) = (a.add_logged(task()), b.add_logged(task()));
        assert_ne!(fa, fb);
        a.print("mock-shell-1", "one");
        b.print("mock-shell-1", "two");
        drop(EndJobs(a));
        assert!(!fa.exists());
        assert_eq!(std::fs::read_to_string(&fb).unwrap(), "two\n");
        drop(EndJobs(b));
        assert!(!fb.exists());
    }

    #[test]
    fn a_session_s_background_work_ends_with_it() {
        let jobs = Jobs::default();
        jobs.add(BackgroundTask {
            id: "shell-1".into(),
            kind: BackgroundKind::Shell,
            title: "npm run dev".into(),
            call: None,
            readable: true,
            stoppable: true,
        });
        drop(EndJobs(jobs.clone()));
        assert!(!jobs.running("shell-1"), "the loop printing for it stops");
    }

    #[test]
    fn a_turn_waits_on_its_own_sub_agent_as_it_works() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("mock:task 30ms").await;
            let turn = m.turn().await;
            let started = turn
                .iter()
                .position(
                    |e| matches!(e, AgentEvent::ToolStarted { title, .. } if title == "Subagent"),
                )
                .expect("its row");
            let steps = turn
                .iter()
                .filter(|e| matches!(e, AgentEvent::TaskStep { .. }))
                .count();
            let done = turn
                .iter()
                .position(|e| {
                    matches!(
                        e,
                        AgentEvent::Task {
                            done: Some(true),
                            ..
                        }
                    )
                })
                .expect("it finishes");
            let finished = turn
                .iter()
                .position(|e| matches!(e, AgentEvent::ToolFinished { .. }))
                .expect("its call returns");
            assert!(started < done && done < finished && steps == 3, "{turn:?}");
            assert!(
                !turn.iter().any(|e| matches!(e, AgentEvent::Background(_))),
                "in the foreground: nothing left running"
            );
            assert!(text(&turn).contains("212 tests"));
        });
    }

    #[test]
    fn a_watcher_that_catches_something_starts_a_turn_of_its_own() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            // Long enough that a loaded runner ends the first turn before it catches anything.
            m.prompt("mock:watch 5s").await;
            let turn = m.turn().await;
            assert!(turn.iter().any(|e| matches!(e, AgentEvent::Background(b) if b.len() == 1 && b[0].kind == BackgroundKind::Monitor)));
            // No message from anyone: the watcher's report starts the next turn.
            let woken = m.turn().await;
            let first = woken.iter().position(|e| matches!(e, AgentEvent::ReasoningDelta(_) | AgentEvent::TextDelta(_))).expect("output");
            assert!(woken[..first].contains(&AgentEvent::Background(vec![])), "the watcher ended before the turn: {woken:?}");
            assert!(text(&woken).contains("caught a failure"));
            assert!(matches!(woken.last(), Some(AgentEvent::TurnComplete { error: None })));
        });
    }

    #[test]
    fn long_turns_stop_on_interrupt_and_take_steering() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            // Long enough that a loaded runner still finds the turn running when it steers.
            m.prompt("mock:long 5s").await;
            m.prompt("use tabs").await;
            let events = m.turn().await;
            assert!(text(&events).contains("Noted — use tabs"));
            assert!(matches!(
                events.last(),
                Some(AgentEvent::TurnComplete { error: None, .. })
            ));
            // As long as a prompt can ask for: the turn runs (no overflow) until stopped.
            m.prompt("mock:long 99999999999s").await;
            m.until(|e| matches!(e, AgentEvent::ToolStarted { .. }))
                .await;
            m.send(Command::Interrupt).await;
            let events = m.turn().await;
            assert_eq!(
                events.last(),
                Some(&AgentEvent::TurnComplete {
                    error: Some("Interrupted".into())
                })
            );
        });
    }

    #[test]
    fn streams_one_answer_for_as_long_as_asked() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            let start = std::time::Instant::now();
            // Long enough for more than ten 14 ms steps even when a loaded machine stretches each
            // pause several times over (300 ms gave 10 or fewer deltas on one).
            m.prompt("mock:stream 2s").await;
            let events = m.turn().await;
            assert!(start.elapsed() >= Duration::from_secs(2));
            let streamed: String = events
                .iter()
                .filter_map(|e| {
                    if let AgentEvent::TextDelta(t) = e {
                        Some(t.as_str())
                    } else {
                        None
                    }
                })
                .collect();
            assert!(
                streamed.starts_with("## Part 1\n\n## How the app starts"),
                "{streamed}"
            );
            assert_eq!(
                text(&events),
                streamed,
                "one message, sent whole at the end"
            );
            assert!(
                events
                    .iter()
                    .filter(|e| matches!(e, AgentEvent::TextDelta(_)))
                    .count()
                    > 10
            );
        });
    }

    #[test]
    fn plays_a_long_history_at_once() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            let start = std::time::Instant::now();
            m.prompt("mock:history 400").await;
            let events = m.turn().await;
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "fast: {:?}",
                start.elapsed()
            );
            let tools = events
                .iter()
                .filter(|e| matches!(e, AgentEvent::ToolStarted { .. }))
                .count();
            let answers: Vec<&str> = events
                .iter()
                .filter_map(|e| {
                    if let AgentEvent::TextDone(t) = e {
                        Some(t.as_str())
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!((tools, answers.len()), (1600, 401));
            assert!(
                answers[0].contains("```rust") && answers[0].contains("| Case | Before | After |"),
                "{}",
                answers[0]
            );
            assert_eq!(
                events
                    .iter()
                    .filter(|e| matches!(e, AgentEvent::ToolLines { .. }))
                    .count(),
                400
            );
        });
    }

    #[test]
    fn explores_with_tools_for_as_long_as_asked() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            let start = std::time::Instant::now();
            m.prompt("mock:explore 2s").await;
            let events = m.turn().await;
            assert!(start.elapsed() >= Duration::from_secs(2));
            let tools: Vec<&str> = events
                .iter()
                .filter_map(|e| {
                    if let AgentEvent::ToolStarted { title, .. } = e {
                        Some(title.as_str())
                    } else {
                        None
                    }
                })
                .collect();
            assert!(tools.len() >= 8, "{tools:?}");
            assert_eq!(
                tools.len(),
                events
                    .iter()
                    .filter(|e| matches!(e, AgentEvent::ToolFinished { ok: true, .. }))
                    .count()
            );
            // Messages between the groups, and the last word at the end.
            assert!(text(&events).contains("Titles come from"));
            assert!(text(&events).ends_with("the tests pass."));
            // Edits say how many lines they changed.
            if tools.len() > 13 {
                assert!(events.iter().any(|e| matches!(
                    e,
                    AgentEvent::ToolLines {
                        added: 18,
                        removed: 4,
                        ..
                    }
                )));
            }
        });
    }

    #[test]
    fn consults_a_sub_agent_through_trek() {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
        // A socket on Unix, a pipe on Windows (named as Trek's are: clients refuse others),
        // listened on as Trek does.
        #[cfg(unix)]
        let path = std::env::temp_dir().join(format!("trek-mock-ipc-{}.sock", std::process::id()));
        #[cfg(windows)]
        let path = trek_ipc::pipe_name(0).unwrap();
        #[cfg(unix)]
        let _ = std::fs::remove_file(&path);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut listener = {
            let _enter = rt.enter();
            trek_ipc::server::Listener::bind(&path).unwrap()
        };
        // Trek's side: one delegate_task, answered as a finished sub-agent.
        let trek = std::thread::spawn(move || {
            rt.block_on(async {
                let (rd, mut w) = tokio::io::split(listener.accept().await.unwrap());
                let mut r = tokio::io::BufReader::new(rd);
                let mut line = String::new();
                r.read_line(&mut line).await.unwrap();
                let hello: serde_json::Value = serde_json::from_str(&line).unwrap();
                assert_eq!(trek_ipc::parse_hello(&hello).map(|h| (h.1.to_string(), h.2.to_string())), Some(("tok".into(), "ses".into())));
                w.write_all(trek_ipc::encode(&serde_json::json!({"ok": true})).as_bytes()).await.unwrap();
                line.clear();
                r.read_line(&mut line).await.unwrap();
                let req: serde_json::Value = serde_json::from_str(&line).unwrap();
                let answer = serde_json::json!({"id": "child-1", "status": "done", "result": "Use a cache."});
                w.write_all(trek_ipc::encode(&trek_ipc::reply(&req["id"], Ok(answer))).as_bytes()).await.unwrap();
                req
            })
        });
        trek_core::runtime().block_on(async {
            set_pace(0.);
            let env = vec![(trek_ipc::ENV_SOCKET.to_string(), path.display().to_string()), (trek_ipc::ENV_TOKEN.into(), "tok".into()), (trek_ipc::ENV_SESSION.into(), "ses".into())];
            let server = crate::McpServer::stdio(ORCHESTRATE_SERVER, "trek-mcp", vec!["orchestrate".into()], env);
            let h = crate::start(SessionConfig { mcp_servers: vec![server], ..config(None, None, false, None) });
            let m = Live { commands: h.commands, events: h.events };
            m.prompt("mock:consult check the cache").await;
            let events = m.turn().await;
            assert!(events.contains(&AgentEvent::ToolStarted { id: "mock-tool-1".into(), title: "mcp__trek-orchestrate__delegate_task".into(), detail: "Second opinion".into() }));
            assert!(events.iter().any(|e| matches!(e, AgentEvent::ToolFinished { ok: true, output, .. } if output.contains("child-1"))));
            assert!(text(&events).contains("The second opinion is in: Use a cache."), "{}", text(&events));
            // Woken with a result, it answers in a line.
            m.prompt(&trek_core::orchestrate::wake_text(&[trek_core::orchestrate::Report {
                id: "child-1".into(),
                title: "Second opinion".into(),
                model: "Mock Swift".into(),
                outcome: trek_core::orchestrate::Outcome::Failed("The mock agent hit an error".into()),
                thread: None,
            }]))
            .await;
            assert!(text(&m.turn().await).starts_with("The sub-agent reported back"), "not read as `mock:error`");
        });
        let req = trek.join().unwrap();
        assert_eq!(req["method"], "delegate_task");
        assert_eq!(req["params"]["prompt"], "check the cache");
        assert_eq!(req["params"]["wait"], true);
        assert_eq!(req["params"]["mode"], "advise");
        #[cfg(unix)]
        let _ = std::fs::remove_file(path);

        // Without Trek's tools the call fails, and the turn says so.
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("mock:delegate").await;
            let events = m.turn().await;
            assert!(
                events
                    .iter()
                    .any(|e| matches!(e, AgentEvent::ToolFinished { ok: false, .. }))
            );
            assert!(text(&events).contains("couldn't get a second opinion"));
        });
    }

    #[test]
    fn errors_fail_the_turn() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            m.prompt("mock:error").await;
            let events = m.turn().await;
            assert!(matches!(
                events.last(),
                Some(AgentEvent::TurnComplete { error: Some(_), .. })
            ));
        });
    }

    #[test]
    fn a_limit_holds_until_it_resets() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            let started = m.until(|e| matches!(e, AgentEvent::Started { .. })).await;
            let Some(AgentEvent::Started { native_id, .. }) = started.last() else {
                panic!()
            };
            let before = trek_core::store::now_ms();
            m.prompt("mock:limit 5s").await;
            let events = m.turn().await;
            let Some(AgentEvent::LimitReached {
                message,
                resets_at: Some(at),
                scope,
            }) = events
                .iter()
                .find(|e| matches!(e, AgentEvent::LimitReached { .. }))
            else {
                panic!("{events:?}")
            };
            assert!(*at >= before + 5_000 && *at < before + 7_000);
            assert_eq!(*scope, crate::LimitScope::Session);
            assert!(message.starts_with("You've hit your session limit · resets "));
            assert_eq!(
                events.last(),
                Some(&AgentEvent::TurnComplete {
                    error: Some(message.into())
                })
            );
            // Anything else meets the same limit until it resets.
            m.prompt("explain the startup").await;
            let again = m.turn().await;
            assert!(again.contains(&AgentEvent::LimitReached {
                message: message.clone(),
                resets_at: Some(*at),
                scope: crate::LimitScope::Session
            }));
            lift_limit(native_id);
            m.prompt("explain the startup").await;
            assert!(matches!(
                m.turn().await.last(),
                Some(AgentEvent::TurnComplete { error: None, .. })
            ));
        });
    }

    /// Each kind of study session opens as the guide has it, so the isolated app shows its flow.
    #[test]
    fn the_mock_tutor_opens_each_kind_of_session_as_the_guide_says() {
        use trek_core::study::{self, Kind};
        let first = |kind: Kind| {
            study::prompt(
                kind,
                std::path::Path::new("/d/skills/study/SKILL.md"),
                std::path::Path::new("/s"),
                "self-attention",
                None,
                &study::Material::default(),
                &study::Options::default(),
            )
        };
        for kind in Kind::ALL {
            assert_eq!(
                Script::parse(&first(kind), false),
                Script::Study(Tutor::Start(kind)),
                "{kind:?}"
            );
        }
        let opened = |kind: Kind| Tutor::Start(kind).reply();
        let drawn = |text: &str| study::expand_cards(text).unwrap_or_else(|| text.to_string());
        // One card a turn where a card is asked.
        for kind in [Kind::Learn, Kind::Practice, Kind::Quiz, Kind::Solve] {
            let out = drawn(&opened(kind));
            assert_eq!(out.matches("```trek-html\n").count(), 1, "{kind:?}");
        }
        // Practice: a problem with its committed solution.
        let p = study::last_question(&opened(Kind::Practice)).unwrap();
        assert!(p.kind == "problem" && !p.solution.is_empty());
        // Quiz: keyed questions, a choice then true or false, each with why.
        let q1 = study::last_question(&opened(Kind::Quiz)).unwrap();
        assert_eq!(
            (
                q1.kind.as_str(),
                q1.qtype.as_str(),
                q1.answer.as_str(),
                q1.step.as_str()
            ),
            ("quiz", "choice", "A", "Question 1 of 5")
        );
        assert!(!q1.explanation.is_empty());
        let q2 = study::last_question(&Tutor::Quizzed.reply()).unwrap();
        assert_eq!(
            (q2.qtype.as_str(), q2.answer.as_str(), q2.step.as_str()),
            ("truefalse", "true", "Question 2 of 5")
        );
        // Solve and Book: a plan Trek draws as its flow; Solve checks its step with a keyed card.
        for kind in [Kind::Solve, Kind::Book] {
            let out = drawn(&opened(kind));
            assert!(
                out.contains("```trek-viz\n") && !out.contains("trek-plan"),
                "{kind:?}"
            );
        }
        assert_eq!(
            study::last_question(&opened(Kind::Solve)).unwrap().answer,
            "B"
        );
        assert!(opened(Kind::Book).contains("Study › Books"));
        // Research cites by number; Read cites the learner's document by page; a lesson links
        // its video on a line of its own.
        let research = opened(Kind::Research);
        assert!(research.contains("[1]") && research.contains("1. [Vaswani"));
        assert!(
            opened(Kind::Read)
                .contains("[p. 1](sources/attention/attention-is-all-you-need.pdf#page=1)")
        );
        assert!(
            opened(Kind::Lesson)
                .lines()
                .any(|l| l == "[Self-attention in ninety seconds](media/self-attention.mp4)")
        );
    }

    #[test]
    fn a_held_limit_outlasts_its_reset_with_the_reset_it_first_gave() {
        trek_core::runtime().block_on(async {
            let m = Live::start(HandHolding::Auto, false);
            let started = m.until(|e| matches!(e, AgentEvent::Started { .. })).await;
            let Some(AgentEvent::Started { native_id, .. }) = started.last() else { panic!() };
            m.prompt("mock:limit 100ms").await;
            let first = m.turn().await;
            let Some(AgentEvent::LimitReached { resets_at: Some(at), .. }) = first.iter().find(|e| matches!(e, AgentEvent::LimitReached { .. })) else { panic!("{first:?}") };
            hold_limit(native_id);
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert!(trek_core::store::now_ms() > *at, "the real reset has passed");
            m.prompt("explain the startup").await;
            let again = m.turn().await;
            assert!(matches!(again.iter().find(|e| matches!(e, AgentEvent::LimitReached { .. })), Some(AgentEvent::LimitReached { resets_at: Some(r), .. }) if r == at), "{again:?}");
            lift_limit(native_id);
            m.prompt("explain the startup").await;
            assert!(matches!(m.turn().await.last(), Some(AgentEvent::TurnComplete { error: None, .. })));
        });
    }
}
