//! Threads paused at a usage limit: the pause itself (kept on the thread, so it outlives Trek),
//! messages that wait for the reset, resuming at the reset, snoozing until it, and the handoff
//! to another agent.

use super::{Command, Workspace, WorkspaceEvent, follow_ups};
use gpui_kit::{Context, Task};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use trek_agents::{AgentStatus, LimitScope, UsageLimit};
use trek_core::google::Driver;
use trek_core::limit::{Pause, Queued};
use trek_core::settings::OnUsageLimit;
use trek_core::store::{Item, Thread, now_ms};
use trek_core::{AgentId, RunState};
use trek_i18n::{Said, said, t};

/// Wall-clock time (unix ms) for usage limits. Tests run on a clock of their own.
#[derive(Clone)]
pub struct Clock(Arc<dyn Fn() -> i64 + Send + Sync>);

impl Default for Clock {
    fn default() -> Self {
        Clock(Arc::new(now_ms))
    }
}

impl Clock {
    #[cfg(any(test, feature = "test-support", feature = "shots"))]
    pub fn new(f: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        Clock(Arc::new(f))
    }

    pub fn now(&self) -> i64 {
        (self.0)()
    }
}

/// The longest the limit timer sleeps before it looks at the clock again: a Mac asleep through
/// a reset wakes to a timer that knows nothing of the time it lost.
const RECHECK: Duration = Duration::from_secs(30);

/// How long after launch overdue resumes wait: the windows are up and the agents found first.
pub const LAUNCH_DELAY_MS: i64 = 8_000;

/// Between a handoff side's name and its account's label ("Claude Opus 5.5 · Work").
const ACCOUNT_IN_NAME: &str = " · ";

/// A limit the running turn reported, applied when the turn ends.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub message: String,
    pub resets_at: Option<i64>,
    pub scope: LimitScope,
    /// Not the limit itself: the turn stopped ahead of it, as Trek asked (`Workspace::wrap_up`).
    pub wrapped: bool,
}

/// How full one of a plan's usage windows is (0–100), and when it resets (unix ms).
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub scope: LimitScope,
    pub percent: f32,
    pub resets_at: Option<i64>,
}

/// The window a running turn was asked to wrap up ahead of.
pub type WrapUp = Window;

/// How full a window is when Trek starts re-reading an agent's usage more often for the turns
/// running on it (`Workspace::usage_every`).
const FILLING: f32 = 85.0;

/// How often a working agent's usage is re-read while a window fills up.
const FILLING_EVERY_MS: i64 = 2 * 60_000;

/// Of `windows`, the one to wrap up for: close to its limit, and the last of those to reset
/// (the thread waits for that one).
fn due(windows: impl IntoIterator<Item = Window>) -> Option<Window> {
    windows
        .into_iter()
        .filter(|w| trek_core::limit::wrap_up_due(&w.scope, w.percent))
        .max_by_key(|w| w.resets_at)
}

/// A turn that resumes a thread after its usage limit: the message of the user's it sent (sent
/// again if the limit is still there), and how many resumes before it met the limit again.
#[derive(Debug, Clone, Default)]
pub struct Resuming {
    pub sent: Option<Queued>,
    pub tries: u32,
    /// `Pause::for_peers`.
    pub for_peers: bool,
}

/// Asks an agent for its usage windows before a resume, answering on the channel (`None`: it
/// couldn't say). Claude Code and Codex report them; tests answer for any agent.
pub type UsageProbe = Rc<dyn Fn(&AgentId, &Path) -> async_channel::Receiver<Option<AgentStatus>>>;

/// Claude Code's, Codex's, Devin's and Grok's own usage report (`claude_status`,
/// `codex_status`, `devin_status`, `grok_status`), off the main thread, on `account` when one
/// is given.
fn ask_agent(
    agent: &AgentId,
    cwd: &Path,
    account: Option<trek_core::accounts::Account>,
) -> async_channel::Receiver<Option<AgentStatus>> {
    let (tx, rx) = async_channel::bounded(1);
    let (agent, cwd) = (agent.clone(), cwd.to_path_buf());
    trek_core::runtime().spawn(async move {
        let status = trek_agents::on_account(account.as_ref(), async {
            match agent {
                AgentId::ClaudeCode => trek_agents::claude_status(&cwd).await,
                AgentId::Acp(id) if id == "devin" => trek_agents::devin_status().await,
                AgentId::Acp(id) if id == "grok" => trek_agents::grok_status().await,
                _ => trek_agents::codex_status(&cwd).await,
            }
        })
        .await;
        let _ = tx.send(status.ok()).await;
    });
    rx
}

/// A login of `agent` by name: the account's id, or the agent's key for its normal login.
pub(super) fn login_key(agent: &AgentId, account: Option<&str>) -> String {
    account.map_or_else(|| agent.key(), str::to_string)
}

impl Workspace {
    pub fn now(&self) -> i64 {
        self.clock.now()
    }

    /// `id`'s pause, if a usage limit has it paused.
    pub fn pause(&self, id: &str) -> Option<&Pause> {
        self.thread(id).and_then(|t| t.paused.as_ref())
    }

    /// Whether something holds `id` back: a usage limit, or the connection. Not a limit that has
    /// reset since, which the user only hasn't resumed from (`Pause::cleared`).
    pub fn held_back(&self, id: &str) -> bool {
        self.pause(id).is_some_and(|p| !p.cleared)
    }

    /// When the reset is unknown, the agent's usage windows may know it (`AgentStatus::limits`).
    fn reset_from_status(
        &self,
        agent: &AgentId,
        account: Option<&str>,
        model: Option<&str>,
        scope: &LimitScope,
    ) -> Option<i64> {
        let status = self.status_on(agent, account)?;
        trek_agents::limits::reset_from_usage(&status.limits, scope, model, self.now())
    }

    /// The turn of `id` ended at a usage limit: pause the thread until it resets. Messages queued
    /// behind the turn wait for the reset too. A thread that hits the limit again keeps the
    /// user's choices (`Pause::renewed`); one that hit it while resuming resumes again, quietly,
    /// with what it had sent.
    pub(super) fn pause_at_limit(&mut self, id: &str, hit: Hit, cx: &mut Context<Self>) {
        let Some(thread) = self.thread(id).cloned() else {
            return;
        };
        // A side chat has no bar to wait behind: its panel shows the limit row, and what's typed
        // there next goes to the agent as usual.
        if thread.side_of.is_some() {
            if let Some(l) = self.live.get_mut(id) {
                l.resuming = None;
            }
            return;
        }
        let now = self.now();
        self.look_again(id);
        let (resuming, queued) = match self.live.get_mut(id) {
            Some(l) => (l.resuming.take(), follow_ups::take_to_wait(l)),
            None => (None, vec![]),
        };
        let tries = resuming.as_ref().map_or(0, |r| r.tries + 1);
        let reported = hit.resets_at.or_else(|| {
            self.reset_from_status(
                &thread.agent,
                thread.account.as_deref(),
                thread.model.as_deref(),
                &hit.scope,
            )
        });
        let resets_at = trek_core::limit::reset_ahead(reported, now, tries);
        // A Google agent on a personal plan isn't resumed on a schedule: the user sends it
        // themselves once the limit has reset (`trek_core::google`).
        let held = self.held_from_schedules(id);
        // Muse was turned off as this turn of its met the limit: only the person goes on with it.
        let muse_stopped = self.live.get(id).is_some_and(|l| l.muse_stopped.is_some());
        let auto = !held
            && !muse_stopped
            && (self.settings.general.on_usage_limit == OnUsageLimit::Resume
                || resuming.as_ref().is_some_and(|r| !r.for_peers));
        // A limit that named no window is often one of those the agent's usage shows.
        let scope = match hit.scope {
            LimitScope::Other => self
                .status_on(&thread.agent, thread.account.as_deref())
                .and_then(|s| {
                    let model = thread.model.as_deref();
                    trek_agents::limits::window_behind(&s.limits, model, hit.resets_at, now)
                })
                .unwrap_or_default(),
            named => named,
        };
        let mut fresh = Pause::new(hit.message, resets_at, scope.clone(), now, auto);
        fresh.tries = tries;
        fresh.wrapped = hit.wrapped;
        let mut pause = match thread.paused.clone() {
            Some(mut old) => {
                // The agent went on by itself while it waited for the connection. It still has
                // what waits with it.
                if let Some(l) = self.live.get_mut(id) {
                    l.waits_there.splice(0..0, old.take_unsent());
                }
                old.renewed(fresh)
            }
            None => fresh,
        };
        // What the resume sent of the user's met the limit too: it goes again, first.
        pause.queued.extend(
            resuming
                .as_ref()
                .and_then(|r| r.sent.clone())
                .map(|q| Queued { went: true, ..q }),
        );
        pause.queued.extend(queued);
        if muse_stopped {
            (pause.queued)
                .retain(|q| trek_core::bots::muse_control::said_by_muse(&q.text).is_none());
        }
        // Something the user typed waits for the reset: that's asking for the resume. Not for
        // one held from schedules: it goes back to the composer instead.
        let handed_back = if held {
            std::mem::take(&mut pause.queued)
        } else {
            vec![]
        };
        let asked = pause.resume && !pause.for_peers;
        pause.resume |= !pause.queued.is_empty();
        pause.for_peers =
            pause.resume && !asked && pause.queued.iter().all(|q| !q.awaited_by.is_empty());
        let notice = match pause.resets_at {
            Some(at) if pause.resume => said!(
                "limit-paused-until",
                time = crate::time::reset_clock(at, now),
                title = &thread.title
            ),
            Some(at) => said!(
                "limit-reached-resets",
                time = crate::time::reset_clock(at, now),
                title = &thread.title
            ),
            None => said!("limit-reached", title = &thread.title),
        };
        let unknown = pause.resets_at.is_none();
        let news_from = pause.news_from();
        self.mutate_thread(id, cx, |t| {
            t.paused = Some(pause);
            t.run_state = RunState::Idle;
        });
        self.keep_agents_queue();
        self.hand_back(id, handed_back, cx);
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
        }
        self.note_account_limited(&thread, &scope, resets_at, news_from, hit.wrapped);
        // The agent's usage windows may say when it resets: ask them now rather than in minutes.
        // Read whether or not the Usage card shows it.
        if let (true, Some(account)) = (unknown, &thread.account) {
            self.fetch_account(account, true, cx);
        } else if unknown && matches!(thread.agent, AgentId::ClaudeCode | AgentId::Codex) {
            self.fetch_usage(thread.agent.clone(), true, cx);
        } else if unknown && thread.agent == super::devin_agent() {
            self.devin_status_at = 0;
            self.refresh_devin_usage(cx);
        } else if unknown && thread.agent == super::grok_agent() {
            self.grok_status_at = 0;
            self.refresh_grok_usage(cx);
        }
        // Set to carry on by itself, on another account with room. A sub-agent's limit is its
        // parent's to deal with, and a side chat has returned above.
        if self.settings.general.continue_on_other_account
            && !muse_stopped
            && thread.parent_id.is_none()
            && let Some(next) = self.next_account(id)
        {
            self.continue_on_account(id, next.id, cx);
            cx.emit(WorkspaceEvent::Attention {
                message: said!(
                    "limit-continued",
                    account = next.label,
                    title = &thread.title
                ),
                thread: id.to_string(),
                button: None,
            });
            return;
        }
        // A resume that met the limit again moves on without a word: the bar and the card say it,
        // and the alert for the limit went when it was first hit.
        // A sub-agent's limit goes to its parent, as its failure (`task_turn_ended`), not to the user.
        // A turn that wrapped up has its own alert, as any finished turn: its answer says where it stopped.
        if resuming.is_none() && thread.parent_id.is_none() && !hit.wrapped {
            cx.emit(WorkspaceEvent::Attention {
                message: notice.into(),
                thread: id.to_string(),
                button: None,
            });
        }
        self.schedule_limits(cx);
    }

    /// `id`'s agent said how full its plan's windows are (`AgentEvent::LimitUsed`): the usage
    /// Trek shows follows, and a turn running close to a limit is asked to wrap up.
    pub(super) fn windows_used(&mut self, id: &str, windows: Vec<Window>, cx: &mut Context<Self>) {
        let Some((agent, account)) = self
            .thread(id)
            .map(|t| (t.agent.clone(), t.account.clone()))
        else {
            return;
        };
        let mut said = vec![];
        if let Some(status) = self.status_on_mut(&agent, account.as_deref()) {
            for w in &windows {
                let length = match w.scope {
                    LimitScope::Session => "5h",
                    LimitScope::Weekly => "7d",
                    _ => continue,
                };
                // The account's own window of that length, not a model's ("Weekly · Fable").
                if let Some(l) = status.limits.iter_mut().find(|l| {
                    l.window == length && !l.label.contains('·') && !l.label.contains("(scoped)")
                }) {
                    l.percent = w.percent;
                    l.resets_at = w.resets_at.or(l.resets_at);
                    said.push(l.clone());
                }
            }
        }
        let now = self.now();
        let login = login_key(&agent, account.as_deref());
        for l in &said {
            (self.windows_said_at).insert((login.clone(), l.label.clone()), now);
        }
        self.lift_reset_early(&agent, account.as_deref(), &said, now, cx);
        let model = self.thread(id).and_then(|t| t.model.as_deref());
        let applying = windows.into_iter().filter(|w| {
            if trek_agents::limits::is_fable_model(model) {
                matches!(&w.scope, LimitScope::Model(m) if m.to_lowercase().contains("fable"))
            } else if trek_agents::limits::is_swe_model(model) {
                matches!(&w.scope, LimitScope::Model(m) if trek_agents::limits::is_swe_model(Some(m)))
            } else {
                match &w.scope {
                    LimitScope::Model(m) => model.is_some_and(|mod_str| mod_str.to_lowercase().contains(&m.to_lowercase())),
                    _ => true,
                }
            }
        });
        if let Some(w) = due(applying) {
            self.wrap_up(id, w, cx);
        }
    }

    /// `agent`'s usage was just read (`refresh_usage`, `refresh_devin_usage`): the turns running
    /// on it that a window close to its limit applies to are asked to wrap up.
    pub fn wrap_up_where_due(&mut self, agent: &AgentId, cx: &mut Context<Self>) {
        self.wrap_up_due_on(agent, None, cx);
    }

    /// `wrap_up_where_due` for the turns on `account` of `agent` (`None`: its normal login).
    pub(super) fn wrap_up_due_on(
        &mut self,
        agent: &AgentId,
        account: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        let Some(limits) = self
            .status_on(agent, account)
            .map(|s| s.limits.clone())
            .filter(|l| !l.is_empty())
        else {
            return;
        };
        let running: Vec<(String, Option<String>)> = self
            .threads
            .iter()
            .filter(|t| {
                t.agent == *agent && t.account.as_deref() == account && self.turn_running(&t.id)
            })
            .map(|t| (t.id.clone(), t.model.clone()))
            .collect();
        for (id, model) in running {
            let applying = limits
                .iter()
                .filter(|l| trek_agents::limits::applies(l, &LimitScope::Other, model.as_deref()));
            if let Some(w) = due(applying.map(|l| Window {
                scope: trek_agents::limits::window_scope(l),
                percent: l.percent,
                resets_at: l.resets_at,
            })) {
                self.wrap_up(&id, w, cx);
            }
        }
    }

    /// Ask `id`'s running turn to wrap up: window `w` is nearly used up, and the limit would
    /// cut the agent off wherever it happens to be. Once a turn; the message steers the turn
    /// like one the user sent, and a note in the transcript says it went. A turn that then ends
    /// by itself pauses the thread until the reset (`pause_wrapped`).
    pub(super) fn wrap_up(&mut self, id: &str, w: Window, cx: &mut Context<Self>) {
        let now = self.now();
        if !self.settings.general.wrap_up_near_limit
            || !trek_core::limit::wrap_up_due(&w.scope, w.percent)
            || w.resets_at.is_some_and(|at| at <= now)
            // Trek writing to a Google agent on a personal plan by itself is driving it.
            || self.held_from_schedules(id)
        {
            return;
        }
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        if live.turn_started.is_none()
            || live.commands.is_none()
            || live.wrap_up.is_some()
            || live.limit.is_some()
        {
            return;
        }
        let reset = w.resets_at.map(|at| crate::time::reset_clock(at, now));
        let prompt = trek_core::limit::wrap_up_prompt(&w.scope, w.percent, reset.as_deref());
        let (limit, percent) = (w.scope.said(), w.percent.floor() as u32);
        let note = match reset {
            Some(at) => said!(
                "notice-wrap-up-resets",
                limit = limit,
                percent = percent,
                at = at
            ),
            None => said!("notice-wrap-up", limit = limit, percent = percent),
        };
        live.wrap_up = Some(w);
        live.streaming = None;
        live.items.push(Item::Notice { text: note });
        live.revision += 1;
        self.dispatch(
            id,
            Command::Prompt {
                text: prompt,
                images: vec![],
            },
        );
        self.persist_soon(id, cx);
        cx.notify();
    }

    /// `id`'s turn ended by itself after it was asked to wrap up ahead of `w`'s limit: the thread
    /// pauses until the reset, like one the limit stopped (what's queued waits, and it resumes
    /// or asks, as set). Not a sub-agent (its answer goes to its parent as it is) or a side
    /// chat, and not without a reset still ahead to wait for.
    pub(super) fn pause_wrapped(&mut self, id: &str, w: WrapUp, cx: &mut Context<Self>) -> bool {
        let Some(t) = self.thread(id) else {
            return false;
        };
        if t.side_of.is_some()
            || t.parent_id.is_some()
            || !w.resets_at.is_some_and(|at| at > self.now())
        {
            return false;
        }
        let message = trek_core::limit::wrapped_message(&w.scope, w.percent);
        self.pause_at_limit(
            id,
            Hit {
                message,
                resets_at: w.resets_at,
                scope: w.scope,
                wrapped: true,
            },
            cx,
        );
        true
    }

    /// Whether a turn is running on `agent` while one of its windows fills up (wrap-ups on).
    fn filling(&self, agent: &AgentId) -> bool {
        self.filling_on(agent, None)
    }

    /// `filling`, on `account` of `agent` (`None`: its normal login).
    fn filling_on(&self, agent: &AgentId, account: Option<&str>) -> bool {
        self.settings.general.wrap_up_near_limit
            && self.status_on(agent, account).is_some_and(|s| {
                s.limits
                    .iter()
                    .any(|l| (FILLING..100.0).contains(&l.percent))
            })
            && self.threads.iter().any(|t| {
                t.agent == *agent
                    && t.account.as_deref() == account
                    && self.turn_running(&t.id)
                    && !trek_agents::limits::is_fable_model(t.model.as_deref())
                    && !trek_agents::limits::is_swe_model(t.model.as_deref())
            })
    }

    /// How long Claude Code's and Codex's usage is left unread (unix ms): five minutes, or two
    /// while a turn runs on one whose window is filling up, so a wrap-up comes in time.
    pub(super) fn usage_every(&self) -> i64 {
        if self.filling(&AgentId::ClaudeCode)
            || self.filling(&AgentId::Codex)
            || self
                .settings
                .accounts
                .iter()
                .any(|a| self.filling_on(&a.agent(), Some(&a.id)))
        {
            FILLING_EVERY_MS
        } else {
            5 * 60_000
        }
    }

    /// Devin reports no usage as it works, and reading it costs a few seconds of its terminal
    /// UI (`refresh_devin_usage`, at most every ten minutes): worth it only while a turn runs on
    /// it and its quota is filling up, or isn't known yet.
    pub(super) fn watches_devin_usage(&self) -> bool {
        let devin = super::devin_agent();
        self.filling(&devin)
            || (self.settings.general.wrap_up_near_limit
                && self.devin_status_at == 0
                && self.threads.iter().any(|t| {
                    t.agent == devin
                        && self.turn_running(&t.id)
                        && !trek_agents::limits::is_swe_model(t.model.as_deref())
                }))
    }

    /// Grok reports no usage as it works. Reading it opens its dashboard (`refresh_grok_usage`,
    /// at most every ten minutes): while a turn runs on it and its quota is filling up, or
    /// isn't known yet.
    pub(super) fn watches_grok_usage(&self) -> bool {
        let grok = super::grok_agent();
        self.filling(&grok)
            || (self.settings.general.wrap_up_near_limit
                && self.grok_status_at == 0
                && self.threads.iter().any(|t| {
                    t.agent == grok
                        && self.turn_running(&t.id)
                        && !trek_agents::limits::is_swe_model(t.model.as_deref())
                }))
    }

    /// Fill in resets the agents' usage windows now know (after `refresh_usage`).
    pub(super) fn fill_unknown_resets(&mut self, cx: &mut Context<Self>) {
        let unknown: Vec<(String, AgentId, Option<String>, Option<String>, LimitScope)> = self
            .threads
            .iter()
            .filter_map(|t| {
                t.paused
                    .as_ref()
                    .filter(|p| p.resets_at.is_none() && !p.cleared)
                    .map(|p| {
                        (
                            t.id.clone(),
                            t.agent.clone(),
                            t.account.clone(),
                            t.model.clone(),
                            p.scope.clone(),
                        )
                    })
            })
            .collect();
        let mut any = false;
        for (id, agent, account, model, scope) in unknown {
            if let Some(at) =
                self.reset_from_status(&agent, account.as_deref(), model.as_deref(), &scope)
            {
                self.mutate_thread(&id, cx, |t| {
                    if let Some(p) = t.paused.as_mut() {
                        p.resets_at = Some(at);
                    }
                });
                any = true;
            }
        }
        if any {
            self.schedule_limits(cx);
        }
    }

    /// Whether a usage reading of `account` of `agent` asked for after `asked` is in already.
    pub(super) fn read_since(&self, agent: &AgentId, account: Option<&str>, asked: i64) -> bool {
        (self.limits_read_at.get(&login_key(agent, account))).is_some_and(|at| *at > asked)
    }

    /// The usage of `account` of `agent` came in, asked for at `asked`: it's the newest word on
    /// the limits it covers, over what the threads paused at them were told when they stopped.
    pub fn limits_read(
        &mut self,
        agent: &AgentId,
        account: Option<&str>,
        asked: i64,
        cx: &mut Context<Self>,
    ) {
        let limits = self.limits_since(agent, account, asked);
        if limits.is_empty() {
            return;
        }
        if self.read_since(agent, account, asked) {
            return;
        }
        self.limits_read_at.insert(login_key(agent, account), asked);
        // A limit that named no window: the reading may show which one it was.
        let now = self.now();
        let named: Vec<(String, LimitScope)> = self
            .threads
            .iter()
            .filter(|t| t.agent == *agent && t.account.as_deref() == account)
            .filter_map(|t| {
                let p = t.paused.as_ref()?;
                let unnamed = p.scope == LimitScope::Other && !p.offline && !p.cleared;
                let model = t.model.as_deref();
                (unnamed && asked > p.since)
                    .then(|| trek_agents::limits::window_behind(&limits, model, p.resets_at, now))
                    .flatten()
                    .map(|scope| (t.id.clone(), scope))
            })
            .collect();
        for (id, scope) in named {
            self.name_account_limit(agent, account, &scope);
            self.update_pause(&id, cx, |p| p.scope = scope);
        }
        self.lift_reset_early(agent, account, &limits, asked, cx);
    }

    /// What `account` of `agent` says of its limits, without those its answers since `at` left out:
    /// they're shown as they were (`usage::with_last_limits`), and say nothing of a limit met since.
    fn limits_since(&self, agent: &AgentId, account: Option<&str>, at: i64) -> Vec<UsageLimit> {
        let older = self.kept_of(agent, account).map(|s| &s.older);
        let since = |l: &&UsageLimit| {
            (older.and_then(|o| o.get(&l.label))).is_none_or(|read_at| *read_at >= at)
        };
        (self.status_on(agent, account).into_iter())
            .flat_map(|s| s.limits.iter().filter(since).cloned())
            .collect()
    }

    /// Whether a usage reading newer than `t`'s pause shows room in the window it's paused at.
    pub(super) fn pause_outdated(&self, t: &Thread, p: &Pause) -> bool {
        use trek_agents::limits::shows_room;
        let below = trek_core::limit::RESET_BELOW;
        let account = t.account.as_deref();
        let asked = self.limits_read_at.get(&login_key(&t.agent, account));
        p.cleared
            || asked.is_some_and(|at| p.outdated_by(*at))
                && shows_room(
                    &self.limits_since(&t.agent, account, p.news_from()),
                    &p.scope,
                    below,
                )
    }

    /// `said`, windows of `account` of `agent` as they stood at `asked`, may show limits that
    /// reset ahead of time. The threads paused at those go as at any reset: one set to resume
    /// does (after the usual check, `resume_when_clear`), any other offers it.
    fn lift_reset_early(
        &mut self,
        agent: &AgentId,
        account: Option<&str>,
        said: &[UsageLimit],
        asked: i64,
        cx: &mut Context<Self>,
    ) {
        use trek_agents::limits::{applies, shows_room};
        use trek_core::limit::RESET_BELOW;
        if said.is_empty() {
            return;
        }
        self.note_account_reset(agent, account, said, asked);
        let now = self.now();
        let limits = self
            .status_on(agent, account)
            .map(|s| s.limits.clone())
            .unwrap_or_default();
        let lifted: Vec<(String, Option<i64>, bool)> = self
            .threads
            .iter()
            .filter(|t| t.agent == *agent && t.account.as_deref() == account)
            .filter(|t| !self.limit_checks.contains(&t.id))
            .filter_map(|t| {
                let p = t.paused.as_ref().filter(|p| !p.offline && !p.cleared)?;
                let at = p.resets_at;
                // Over already: it's on its way (`limits_due`).
                if at.is_some_and(|at| at <= now) {
                    return None;
                }
                let model = t.model.as_deref();
                // Another of its windows used up holds it as well as the one it stopped at.
                let held = limits.iter().any(|l| {
                    l.percent >= 99.5
                        && applies(l, &p.scope, model)
                        && l.resets_at.is_none_or(|r| r > now)
                });
                (!held && p.outdated_by(asked) && shows_room(said, &p.scope, RESET_BELOW))
                    .then(|| (t.id.clone(), at, p.resume))
            })
            .collect();
        for (id, at, resume) in lifted {
            // Nobody reads a bot's working thread to press Resume there: its pause just ends.
            let bots = !resume && (self.staff().of_thread(&id).is_some() || self.event_thread(&id));
            self.mutate_thread(&id, cx, |t| {
                // Snoozed until the reset: that's now.
                if at.is_some() && t.snoozed_until == at {
                    t.snoozed_until = None;
                }
                if let Some(p) = t.paused.as_mut() {
                    p.resets_at = resume.then_some(now - trek_core::limit::RESUME_GRACE_MS);
                    p.cleared = !resume;
                    p.lifts_at = at.filter(|_| !resume);
                }
                if bots {
                    t.paused = None;
                }
            });
            if let Some(l) = self.live.get_mut(&id) {
                l.revision += 1;
            }
            if !resume {
                // Sub-agents that reported while it was paused wake it now, as at any reset.
                self.deliver_wakes(&id, cx);
            }
        }
        self.schedule_limits(cx);
    }

    /// Change `id`'s pause and save it.
    pub(super) fn update_pause(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
        f: impl FnOnce(&mut Pause),
    ) {
        self.mutate_thread(id, cx, |t| {
            if let Some(p) = t.paused.as_mut() {
                f(p);
            }
        });
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
        }
        self.schedule_limits(cx);
    }

    /// "Resume at reset": send "continue" (or what's queued) shortly after the limit resets. Not
    /// for a Google agent on a personal plan, which only the user may drive: a toast says why.
    pub fn resume_at_reset(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(why) = self.schedule_refusal(id) {
            cx.emit(WorkspaceEvent::Toast {
                message: why.shown().into_owned(),
                undo: None,
            });
            return;
        }
        // It has reset already: there's nothing to wait for.
        if self.pause(id).is_some_and(|p| p.cleared) {
            return self.end_pause(id, true, cx);
        }
        self.update_pause(id, cx, |p| (p.resume, p.for_peers) = (true, false));
    }

    /// Whether `id` runs a Google agent on a personal plan, which no schedule may run.
    pub fn held_from_schedules(&self, id: &str) -> bool {
        self.schedule_refusal(id).is_some()
    }

    /// Why no schedule may run `id` (`trek_core::google`): `None` when one may.
    fn schedule_refusal(&self, id: &str) -> Option<Said> {
        let t = self.thread(id)?;
        trek_core::google::check(&t.agent, t.cwd.as_deref(), Driver::Schedule).err()
    }

    /// Call the scheduled resume off. What was queued for it goes back to the composer (what
    /// agents sent waits above it, as after any stop).
    pub fn cancel_resume(&mut self, id: &str, cx: &mut Context<Self>) {
        // Waiting for the connection, calling it off is a Stop: the wait ends, and so does
        // whatever still runs under the thread, which would wake it otherwise.
        if self.pause(id).is_some_and(|p| p.offline) {
            return self.interrupt(id, cx);
        }
        let queued = self.pause(id).map(|p| p.queued.clone()).unwrap_or_default();
        self.update_pause(id, cx, |p| {
            p.resume = false;
            p.queued.clear();
        });
        self.hand_back(id, queued, cx);
    }

    /// Take one message off the queue for the reset. The user's goes back to the composer; an
    /// agent's is removed, with a toast to take that back.
    pub fn unqueue_for_reset(&mut self, id: &str, ix: usize, cx: &mut Context<Self>) {
        let Some(q) = self.pause(id).and_then(|p| p.queued.get(ix).cloned()) else {
            return;
        };
        self.update_pause(id, cx, |p| {
            p.queued.remove(ix);
        });
        if q.from_agent() {
            return self.say_removed(id, ix, q, cx);
        }
        self.hand_back(id, vec![q], cx);
    }

    /// Move a message waiting for the reset to another place in line.
    pub fn move_queued_for_reset(
        &mut self,
        id: &str,
        ix: usize,
        to: usize,
        cx: &mut Context<Self>,
    ) {
        self.update_pause(id, cx, |p| {
            if ix != to && ix < p.queued.len() && to < p.queued.len() {
                let q = p.queued.remove(ix);
                p.queued.insert(to, q);
            }
        });
    }

    /// "Snooze until reset": out of the inbox until the limit resets.
    pub fn snooze_until_reset(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(at) = self.pause(id).and_then(|p| p.resets_at) else {
            return;
        };
        let time = crate::time::reset_clock(at, self.now());
        self.mutate_thread(id, cx, |t| {
            t.snoozed_until = Some(at);
            t.settled_at = None;
            t.branch = None;
        });
        cx.emit(WorkspaceEvent::Toast {
            message: t!("thread-snoozed-until-time", time = time.shown()),
            undo: None,
        });
    }

    /// The pause is over now (the user switched agents, or tries again by hand): what was queued
    /// goes back to the composer, unless `send` sends it now.
    pub fn end_pause(&mut self, id: &str, send: bool, cx: &mut Context<Self>) {
        let Some(mut pause) = self.pause(id).cloned() else {
            return;
        };
        self.mutate_thread(id, cx, |t| t.paused = None);
        if let Some(l) = self.live.get_mut(id) {
            l.revision += 1;
            // Called off, or tried again by hand: what recovery counted is over.
            if pause.offline {
                l.recovery = None;
            }
        }
        if send {
            self.send_resume(id, &pause, cx);
        } else {
            // What the agent never got goes back too, and what the last run left.
            let mut unsent = pause.take_unsent();
            unsent.extend(self.live.get_mut(id).and_then(|l| l.carry.take()));
            unsent.sort_by_key(|u| u.order);
            let sent = (unsent.into_iter().flat_map(|u| u.said))
                .map(|q| Queued { went: true, ..q })
                .collect();
            let mut back = self.lost(sent);
            back.extend(pause.queued);
            // As rows they've nobody waiting for their answer until the user sends them.
            for q in &mut back {
                if std::mem::take(&mut q.went) {
                    (q.awaited_by.iter()).for_each(|by| self.stop_awaiting_for(id, by));
                }
            }
            self.hand_back(id, back, cx);
        }
        self.schedule_limits(cx);
    }

    /// `text` was typed while `id` is paused. With a reset to wait for, it waits for it, after
    /// what's queued already. With none, the user is trying again: the pause ends and what was
    /// queued goes first. Handed back when it's to go the usual way.
    pub(super) fn send_while_paused(
        &mut self,
        id: &str,
        message: Queued,
        cx: &mut Context<Self>,
    ) -> Option<Queued> {
        let Some(mut pause) = self.pause(id).cloned() else {
            return Some(message);
        };
        // One no schedule may run tries again now, by hand, rather than wait for the reset. One
        // waiting for the connection is the user trying again too.
        if pause.resets_at.is_some() && !pause.offline && !self.held_from_schedules(id) {
            self.update_pause(id, cx, |p| {
                p.for_peers = (p.for_peers || !p.resume) && !message.awaited_by.is_empty();
                p.queued.push(message);
                p.resume = true;
            });
            return None;
        }
        self.mutate_thread(id, cx, |t| t.paused = None);
        self.schedule_limits(cx);
        // Typed while offline: the user's own try starts recovery's count again.
        if pause.offline {
            self.recovery_over(id);
        }
        // What the agent may never have had goes along with it.
        self.carry_along(id, pause.take_unsent());
        if pause.queued.is_empty() {
            return Some(message);
        }
        pause.queued.push(message);
        pause.tries = 0;
        self.send_resume(id, &pause, cx);
        None
    }

    /// Set the timer for the next pause to end (one timer for all threads), or none. A thread whose
    /// agent is being asked about its limit waits for the answer (`resume_when_clear`).
    pub fn schedule_limits(&mut self, cx: &mut Context<Self>) {
        self.watch_network(cx);
        let checking = &self.limit_checks;
        let next = trek_core::limit::next_end(
            self.threads
                .iter()
                .filter(|t| !checking.contains(&t.id))
                .filter_map(|t| t.paused.as_ref()),
        );
        let Some(next) = next else {
            self.limit_timer = None;
            return;
        };
        let wait = (next.max(self.resumes_from) - self.now()).clamp(0, RECHECK.as_millis() as i64);
        self.limit_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(wait as u64))
                .await;
            let _ = this.update(cx, |this, cx| this.limits_due(cx));
        }));
    }

    /// End the pauses whose time has come: resume the ones that asked for it, and simply lift the
    /// rest (the limit has reset; the bar goes, or offers Resume in a thread an agent started).
    fn limits_due(&mut self, cx: &mut Context<Self>) {
        let now = self.now();
        let due: Vec<(String, bool, bool)> = if now < self.resumes_from {
            vec![]
        } else {
            self.threads
                .iter()
                .filter(|t| !self.limit_checks.contains(&t.id))
                .filter_map(|t| {
                    t.paused
                        .as_ref()
                        .filter(|p| p.is_over(now))
                        .map(|p| (t.id.clone(), p.resume, p.offline))
                })
                .collect()
        };
        for (id, resume, offline) in due {
            // Offline: the connection is looked at, and the turn goes again once it's back.
            if resume && offline {
                self.retry_when_online(&id, cx);
            } else if resume {
                self.resume_when_clear(&id, cx);
            } else {
                // One an agent started, on another computer too, stopped there all the same: it says so, and offers
                // Resume, until it goes on. Nobody reads a bot's working thread to press that.
                let stays = (self.thread(&id).is_some_and(super::lineage::agent_started)
                    || self.machine_start_of(&id).is_some())
                    && self.staff().of_thread(&id).is_none()
                    && !self.event_thread(&id);
                self.mutate_thread(&id, cx, |t| {
                    if !stays {
                        t.paused = None;
                    } else if let Some(p) = &mut t.paused {
                        p.cleared = true;
                        p.resets_at = None;
                        p.lifts_at = None;
                    }
                });
                if let Some(l) = self.live.get_mut(&id) {
                    l.revision += 1;
                }
                // Sub-agents that reported while it was paused wake it now.
                self.deliver_wakes(&id, cx);
            }
        }
        self.schedule_limits(cx);
    }

    /// Resume `id`, after making sure the limit has really gone where the agent can say (Claude
    /// Code, Codex, Devin and Grok report their usage windows): still used up, the pause moves
    /// to the new reset.
    fn resume_when_clear(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(t) = self.thread(id).cloned() else {
            return;
        };
        let account = t.account.as_deref().and_then(|a| self.account(a).cloned());
        let probe: Option<UsageProbe> = match &self.usage_probe {
            Some(p) => Some(p.clone()),
            None if (matches!(t.agent, AgentId::ClaudeCode | AgentId::Codex)
                || t.agent == super::devin_agent()
                || t.agent == super::grok_agent())
                && !trek_core::paths::isolated() =>
            {
                Some(Rc::new(move |agent: &AgentId, cwd: &Path| {
                    ask_agent(agent, cwd, account.clone())
                }))
            }
            None => None,
        };
        let Some(probe) = probe else {
            self.resume_now(id, cx);
            return;
        };
        if !self.limit_checks.insert(id.to_string()) {
            return;
        }
        let rx = probe(
            &t.agent,
            &t.cwd.clone().unwrap_or_else(trek_core::paths::home),
        );
        let asked = self.now();
        let id = id.to_string();
        let task: Task<()> = cx.spawn(async move |this, cx| {
            let status = rx.recv().await.ok().flatten();
            let _ = this.update(cx, |this, cx| {
                this.limit_checks.remove(&id);
                let now = this.now();
                // The user called the resume off (or moved on) meanwhile.
                let Some(pause) = this.pause(&id).filter(|p| p.resume).cloned() else {
                    this.schedule_limits(cx);
                    return;
                };
                let model = this.thread(&id).and_then(|t| t.model.clone());
                let still = status.as_ref().and_then(|s| {
                    trek_agents::limits::limited_until(
                        &s.limits,
                        &pause.scope,
                        model.as_deref(),
                        now,
                    )
                });
                let account = t.account.as_deref();
                let newest = !this.read_since(&t.agent, account, asked);
                let came = (status.filter(|_| newest))
                    .map(|s| this.take_usage(&t.agent, account, s, asked, cx));
                let read = came.is_some_and(|came| came != super::usage::Came::Nothing);
                match still {
                    Some(at) => this.update_pause(&id, cx, |p| p.resets_at = Some(at)),
                    None => this.resume_now(&id, cx),
                }
                // What it said goes for the others paused on the same login.
                if read {
                    this.limits_read(&t.agent, t.account.as_deref(), asked, cx);
                }
                this.schedule_limits(cx);
            });
        });
        self.keep(task);
    }

    /// The limit has reset: send what waited for it (or "continue"), in order, and say so (once:
    /// not again for each try after a resume that met the limit again).
    fn resume_now(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(mut pause) = self.pause(id).cloned() else {
            return;
        };
        if self.staff_holds_back(id, cx) {
            return;
        }
        // Never by itself for one no schedule may run: the pause ends, and what waited goes back
        // to the composer for the user to send.
        if self.held_from_schedules(id) {
            self.end_pause(id, false, cx);
            return;
        }
        // A turn running (the user carried on by hand): what's queued follows it.
        self.mutate_thread(id, cx, |t| {
            t.paused = None;
            t.snoozed_until = None;
        });
        self.keep_held(id, &mut pause);
        // It was to go on for messages that are the user's to send now, and for nothing else.
        if pause.for_peers && pause.queued.is_empty() {
            self.keep_agents_queue();
            self.queue_changed(id, cx);
            // What reported while it was paused wakes it, as where a pause just ends.
            self.deliver_wakes(id, cx);
            return;
        }
        self.send_resume(id, &pause, cx);
        let title = self.thread(id).map(|t| t.title.clone()).unwrap_or_default();
        if pause.tries == 0
            && self
                .thread(id)
                .is_some_and(|t| t.side_of.is_none() && t.parent_id.is_none())
        {
            cx.emit(WorkspaceEvent::Attention {
                message: said!("limit-resumed", title = title),
                thread: id.to_string(),
                button: None,
            });
        }
    }

    /// Send what `pause` held for `id`: the first message starts a turn, the rest queue behind it.
    /// The thread's history is read first, so the agent (or the recap it starts from) has it.
    pub(super) fn send_resume(&mut self, id: &str, pause: &Pause, cx: &mut Context<Self>) {
        self.ensure_loaded(id, cx);
        // A sub-agent takes its task back up, before its session starts (an advising one's is
        // read-only).
        self.task_resumed(id, cx);
        let mut pause = pause.clone();
        self.keep_held(id, &mut pause);
        let mut messages = pause.messages().into_iter();
        let Some(first) = messages.next() else { return };
        let running = self.turn_running(id);
        let live = self.live.entry(id.to_string()).or_default();
        if running {
            live.queued.push(first);
        } else {
            live.resuming = Some(Resuming {
                sent: (!pause.queued.is_empty()).then(|| first.clone()),
                tries: pause.tries,
                for_peers: pause.for_peers,
            });
            self.deliver(id, first, None, true, cx);
        }
        (self.live.entry(id.to_string()).or_default().queued).extend(messages);
        self.keep_agents_queue();
        self.queue_changed(id, cx);
    }

    /// At launch: resumes that came due while Trek was closed go once it's up, with a word.
    pub(super) fn resume_overdue(&mut self, cx: &mut Context<Self>) {
        self.drop_lost_resumes(cx);
        let now = self.now();
        let overdue = self
            .threads
            .iter()
            .filter(|t| {
                t.paused
                    .as_ref()
                    .is_some_and(|p| p.resume && !p.offline && p.is_over(now))
            })
            .count();
        if overdue > 0 {
            self.resumes_from = now + LAUNCH_DELAY_MS;
            let message = t!("limit-overdue", count = overdue);
            // Spawned so it lands after the window has subscribed to workspace events.
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |_, cx| {
                    cx.emit(WorkspaceEvent::Toast {
                        message,
                        undo: None,
                    })
                });
            })
            .detach();
        }
        self.schedule_limits(cx);
    }

    /// At launch: a sub-agent paused at its limit when Trek quit has lost its task with the run
    /// that started it. Its parent heard it failed, and nothing would carry an answer back, so it
    /// isn't resumed on its own: at the reset its pause just lifts. What the user queued in its
    /// thread still goes, and "Resume at reset" there still works: that's them carrying on in it.
    fn drop_lost_resumes(&mut self, cx: &mut Context<Self>) {
        let lost: Vec<String> = self
            .threads
            .iter()
            .filter(|t| t.parent_id.is_some() && !self.delegations.contains_key(&t.id))
            .filter(|t| {
                t.paused
                    .as_ref()
                    .is_some_and(|p| p.resume && p.queued.is_empty())
            })
            .map(|t| t.id.clone())
            .collect();
        for id in lost {
            self.mutate_thread(&id, cx, |t| {
                if let Some(p) = t.paused.as_mut() {
                    p.resume = false;
                }
            });
        }
    }

    /// The thread moved from one agent to another mid-conversation: a divider says so (the new
    /// agent starts from a recap). Switching back and forth before sending leaves one divider,
    /// or none once it's back where it started.
    pub(super) fn note_handoff(
        &mut self,
        id: &str,
        from: (&AgentId, Option<String>, Option<&str>),
        to: (&AgentId, Option<String>, Option<&str>),
    ) -> bool {
        // Each side as it is now: the model it ran (the default, if none was picked) and its name,
        // with its account's when the agent has more than one.
        let side = |agent: &AgentId, model: Option<String>, account: Option<&str>| {
            let models = self.models_for(agent);
            let model = model.or_else(|| self.default_model_for(agent).map(|m| m.id));
            let name = crate::thread_view::handoff_name(
                agent,
                model
                    .as_deref()
                    .map(|m| crate::composer::model_name(&models, m))
                    .as_deref(),
            );
            let name = match self.account_label(agent, account) {
                Some(label) => format!("{name}{ACCOUNT_IN_NAME}{label}"),
                None => name,
            };
            (agent.key(), model, name)
        };
        let (mut from, to) = (side(from.0, from.1, from.2), side(to.0, to.1, to.2));
        let Some(live) = self.live.get_mut(id) else {
            return false;
        };
        if !live
            .items
            .iter()
            .any(|i| matches!(i, Item::User { aside: false, .. }))
        {
            return false;
        }
        if let Some(Item::Handoff {
            from: key,
            from_model,
            from_name,
            ..
        }) = live.items.last()
        {
            from = (
                key.clone(),
                from_model.clone(),
                from_name.clone().unwrap_or_default(),
            );
            let last = live.items.len() - 1;
            live.items.truncate(last);
        }
        // Back where it started, whatever model it's on: no divider. Its account is part of that.
        let account = |name: &str| {
            name.rsplit_once(ACCOUNT_IN_NAME)
                .map(|(_, label)| label.to_string())
        };
        if from.0 != to.0 || account(&from.2) != account(&to.2) {
            live.items.push(Item::Handoff {
                from: from.0,
                from_model: from.1,
                to: to.0,
                to_model: to.1,
                from_name: Some(from.2),
                to_name: Some(to.2),
            });
        }
        live.revision += 1;
        true
    }
}
