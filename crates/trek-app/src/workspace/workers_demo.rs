//! Made-up sub-agents and background work for a thread, for tests and the capture build
//! (`workers-demo <state>`): the states of the sidebar's card (`sidebar::workers_card`) that a
//! scripted turn can't hold still. Nothing runs.

use super::{Background, SubTask, Workspace};
use gpui_kit::Context;
use std::time::{Duration, Instant};
use trek_agents::{BackgroundKind, BackgroundTask};
use trek_core::orchestrate as orch;
use trek_core::store::{Item, ToolStatus, now_ms};
use trek_core::{AgentId, Effort, HandHolding, RunState};

/// The states `Workspace::workers_demo` makes.
pub const STATES: [&str; 11] = [
    "one",
    "three",
    "twenty",
    "needs-you",
    "failed",
    "finished",
    "long-names",
    "background",
    "one-command",
    "busy",
    "clear",
];

/// One sub-agent of Trek's: the agent and model it runs on, its title, for how long, how it is.
struct Child(AgentId, &'static str, &'static str, u64, RunState);

const JOBS: [&str; 20] = [
    "Review the cache",
    "Map the settings pages",
    "Check the Windows build",
    "Write the migration tests",
    "Trace the slow scroll",
    "Compare the two parsers",
    "Audit the error messages",
    "Update the changelog",
    "Find unused icons",
    "Test the sign-in flow",
    "Measure startup time",
    "Tidy the release script",
    "Read the crash reports",
    "Check contrast in dark mode",
    "Port the date picker",
    "Review keyboard focus",
    "Summarize open issues",
    "Verify the backups",
    "Rename the old module",
    "Draft the help page",
];

const COMMANDS: [(&str, BackgroundKind); 6] = [
    (
        "cd ~/work/app && PORT=5173 npm run dev -- --host 127.0.0.1 2>&1 | tee /tmp/dev-server.log",
        BackgroundKind::Shell,
    ),
    (
        "until gh pr checks 412 --watch --interval 20; do sleep 30; done; echo finished",
        BackgroundKind::Shell,
    ),
    (
        "lockf -k /tmp/build.lock cargo test --workspace --no-fail-fast > /tmp/tests.txt 2>&1",
        BackgroundKind::Shell,
    ),
    ("cargo watch -x test", BackgroundKind::Monitor),
    (
        "for i in $(seq 1 40); do curl -s localhost:5173/health | jq -r .status; sleep 15; done",
        BackgroundKind::Shell,
    ),
    ("tail -f /tmp/dev-server.log", BackgroundKind::Shell),
];

impl Workspace {
    /// Put thread `id` in `state` (one of [`STATES`]). `false`: no such state, or thread.
    pub fn workers_demo(&mut self, id: &str, state: &str, cx: &mut Context<Self>) -> bool {
        use RunState::{Failed, NeedsYou, Working};
        if self.thread(id).is_none() || !STATES.contains(&state) {
            return false;
        }
        let sol = |title, secs, state| Child(AgentId::Codex, "Sol", title, secs, state);
        let opus = |title, secs, state| Child(AgentId::ClaudeCode, "Opus 5.5", title, secs, state);
        let glm = |title, secs, state| Child(AgentId::OpenCode, "GLM 5", title, secs, state);
        // The agent's own: what each was sent to do, for how long, and how it ended.
        let mut own: Vec<(&str, u64, Option<bool>)> = vec![];
        let mut children: Vec<Child> = vec![];
        let mut commands = 0..0;
        match state {
            "one" => children.push(sol("Review the cache", 252, Working)),
            "three" => {
                children.push(sol("Review the cache", 252, Working));
                children.push(glm("Map the settings pages", 48, Working));
                own.push(("Trace the slow scroll", 731, None));
                commands = 0..1;
            }
            "twenty" | "busy" => {
                let n = if state == "busy" { 15 } else { 20 };
                for (i, title) in JOBS.iter().take(n).enumerate() {
                    let secs = 4_000 - i as u64 * 190;
                    match i % 4 {
                        0 => children.push(sol(title, secs, Working)),
                        1 => children.push(glm(title, secs, Working)),
                        2 => children.push(opus(title, secs, Working)),
                        _ => own.push((title, secs, None)),
                    }
                }
                commands = 0..if state == "busy" { 6 } else { 0 };
            }
            "needs-you" => {
                children.push(sol("Review the cache", 252, Working));
                children.push(glm("Map the settings pages", 48, NeedsYou));
                children.push(opus("Check the Windows build", 1_310, Working));
                own.push(("Trace the slow scroll", 731, None));
                commands = 0..2;
            }
            "failed" => {
                children.push(sol("Review the cache", 252, Working));
                children.push(glm("Map the settings pages", 48, Failed));
                own.push(("Trace the slow scroll", 731, Some(false)));
                own.push(("Find unused icons", 90, Some(true)));
            }
            "finished" => {
                own.push(("Trace the slow scroll", 731, Some(true)));
                own.push(("Find unused icons", 90, Some(true)));
            }
            "long-names" => {
                children.push(sol(
                    "Review every place the cache is read or written and say which of them can return a stale entry after a restart",
                    252,
                    Working,
                ));
                children.push(glm(
                    "https://example.com/a/very/long/address/with/no/spaces/that/cannot/wrap/anywhere/at/all/index.html",
                    48,
                    Working,
                ));
                own.push((
                    "You are checking the settings pages.\n\nRead each page, then report:\n1. what is out of date\n2. what is missing",
                    7_310,
                    None,
                ));
                commands = 0..1;
            }
            "background" => commands = 0..6,
            "one-command" => commands = 0..1,
            _ => {}
        }
        // What an earlier state left.
        let old: Vec<String> = self.children(id).iter().map(|t| t.id.clone()).collect();
        self.threads.retain(|t| !old.contains(&t.id));
        for child in &old {
            self.live.remove(child);
            let _ = self.store.delete_thread(child);
        }
        if let Some(live) = self.live.get_mut(id) {
            live.items.retain(|i| match i {
                Item::Tool { id, .. } => {
                    !id.starts_with("workers-demo-")
                        && !orch::task_of_row(id).is_some_and(|c| old.iter().any(|o| o == c))
                }
                _ => true,
            });
        }
        let ago = |secs: u64| {
            let now = Instant::now();
            now.checked_sub(Duration::from_secs(secs)).unwrap_or(now)
        };
        let mut rows = vec![];
        for Child(agent, model, title, secs, run_state) in children {
            let Ok(mut t) = self.store.create_thread(
                None,
                agent,
                Some(model.into()),
                Effort::Medium,
                HandHolding::Auto,
            ) else {
                return false;
            };
            t.title = title.into();
            t.parent_id = Some(id.to_string());
            t.run_state = run_state;
            t.created_at = now_ms() - secs as i64 * 1_000;
            t.updated_at = now_ms();
            let _ = self.store.save_thread(&t);
            let live = self.live.entry(t.id.clone()).or_default();
            live.loaded = true;
            live.turn_started = (run_state == Working).then(|| ago(secs));
            if run_state == NeedsYou {
                live.permissions.push(super::PendingPermission {
                    request_id: "workers-demo".into(),
                    title: "Run cargo test".into(),
                    detail: "cargo test --workspace".into(),
                    prompt: None,
                    after_turn: false,
                    call: None,
                });
            }
            rows.push(Item::Tool {
                id: orch::task_row(&t.id),
                title: "Sub-agent".into(),
                detail: title.into(),
                output: String::new(),
                status: ToolStatus::Running,
            });
            self.threads.push(t);
        }
        self.threads_gen += 1;
        let live = self.live.entry(id.to_string()).or_default();
        live.tasks.clear();
        for (i, (title, secs, done)) in own.into_iter().enumerate() {
            let call = format!("workers-demo-{state}-{i}");
            rows.push(Item::Tool {
                id: call.clone(),
                title: "Subagent".into(),
                detail: title.into(),
                output: String::new(),
                status: match done {
                    None => ToolStatus::Running,
                    Some(true) => ToolStatus::Done,
                    Some(false) => ToolStatus::Failed,
                },
            });
            let mut task = SubTask::new(&call, title);
            task.started = ago(secs);
            task.done = done;
            task.ended = done.map(|_| Instant::now());
            live.tasks.push(task);
        }
        live.background = COMMANDS[commands]
            .iter()
            .enumerate()
            .map(|(i, (title, kind))| Background {
                task: BackgroundTask {
                    id: format!("workers-demo-command-{i}"),
                    kind: *kind,
                    title: (*title).into(),
                    call: None,
                    readable: false,
                    stoppable: false,
                },
                started: ago(5_400 - i as u64 * 600),
                output: None,
                output_rev: 0,
                serves: false,
                stopping: false,
                muse: false,
            })
            .collect();
        for row in rows {
            live.items.push(row);
        }
        live.revision += 1;
        cx.notify();
        true
    }
}
