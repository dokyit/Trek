//! An agent's own sign-in, run in a terminal Trek opens for it (Settings › Agents › Sign in,
//! "Switch account…", onboarding).
//!
//! Some logins end when they're done (`claude auth login`); others are the agent's whole TUI
//! (`droid`, `qwen`, `pi`), which stays open after it has signed in and never exits. So Trek
//! doesn't wait for the terminal: while one is open for an agent that wasn't signed in, it asks
//! that agent every few seconds, and the moment it is, Settings says so and tells the user the
//! terminal can be closed (in a toast, on the terminal's tab and in the dock, and on the agent's
//! row). When the terminal does end, what Trek knows of that agent is read again at once,
//! whatever was read a moment ago: it isn't left to the next launch.

use super::{Workspace, WorkspaceEvent};
use std::time::{Duration, Instant};
use trek_agents::AgentEvent;
use trek_core::AgentId;
use trek_core::detect::Availability;
use trek_i18n::{Said, said};

/// How often an agent whose login terminal is open is asked whether it's signed in.
pub const RECHECK: Duration = Duration::from_secs(4);
/// How long it's asked at most: a login that takes longer than this is the user's to finish.
const WATCH_FOR: Duration = Duration::from_secs(20 * 60);
/// How long after the terminal ended it's still asked (its last read is on its way).
const AFTER_EXIT: Duration = Duration::from_secs(30);
/// How long a sign-in handed to a terminal counts as open when its command isn't seen to end; then
/// it can be opened again.
pub const OPEN_FOR: Duration = Duration::from_secs(120);
/// How long Settings keeps saying "Signed in".
pub const SAID_FOR: Duration = Duration::from_secs(10 * 60);

/// A login terminal that's open (or just ended) for an agent that wasn't signed in.
#[derive(Debug, Clone)]
pub struct LoginWatch {
    /// The terminal's command (its sign-in line).
    pub command: String,
    since: Instant,
    /// When the terminal ended, if it has.
    ended: Option<Instant>,
}

/// A sign-in that was handed to a terminal, from Settings, onboarding or a phone.
#[derive(Debug)]
pub(super) struct LoginOpened {
    at: Instant,
    /// What was last known of it: signed in or not, where it has been read, and whether it was
    /// found ready.
    signed_in: Option<bool>,
    ready: bool,
}

/// An agent that's signed in now, after Trek opened its login terminal.
#[derive(Debug, Clone)]
pub struct SignedIn {
    pub command: String,
    pub at: Instant,
    /// Whether the terminal had ended by then (nothing to close).
    pub ended: bool,
}

impl SignedIn {
    /// Settings' and the terminal's words, plain: it worked, and what's left to do.
    pub fn words(&self, name: &str) -> String {
        if self.ended {
            format!("Signed in to {name}.")
        } else {
            format!("Signed in to {name}. You can close the terminal.")
        }
    }
}

impl Workspace {
    /// The sign-in of `key` (an agent's, or an account's id) was handed to a terminal, from
    /// Settings or from a phone: it counts as open for a while (`login_open`).
    pub fn login_opened(&mut self, key: &str, cx: &mut gpui_kit::Context<Self>) {
        let (signed_in, ready) = self.login_known(key);
        self.logins_opened.insert(
            key.to_string(),
            LoginOpened {
                at: Instant::now(),
                signed_in,
                ready,
            },
        );
        cx.notify();
        // Drawn again once it stops counting.
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(OPEN_FOR).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// Whether the sign-in of `key` was opened a moment ago and `command`, where it's given,
    /// hasn't been seen to end since (`setup_ended`), however it ended.
    pub fn login_open(&self, key: &str, command: Option<&str>) -> bool {
        self.logins_opened.get(key).is_some_and(|opened| {
            opened.at.elapsed() < OPEN_FOR
                && command
                    .and_then(|c| self.setup_ended.get(c.trim()))
                    .is_none_or(|end| *end < opened.at)
        })
    }

    /// The sign-in of `key` isn't waited on any more: it ended, or never opened. All of them
    /// without one.
    pub fn login_over(&mut self, key: Option<&str>) {
        match key {
            Some(key) => drop(self.logins_opened.remove(key)),
            None => self.logins_opened.clear(),
        }
    }

    /// Whether `key` (an agent's, or an account's id) is signed in, where that has been read, and
    /// whether the agent was found ready.
    fn login_known(&self, key: &str) -> (Option<bool>, bool) {
        if let Some(status) = self.accounts.status.get(key) {
            return (Some(status.logged_in || status.account.is_some()), false);
        }
        let ready = self
            .agents
            .iter()
            .any(|a| a.agent.key() == key && a.availability == Availability::Ready);
        (self.agent_signed_in(key), ready)
    }

    /// Forgets each opened sign-in once its agent or account is signed in, so that it can be
    /// opened again if the login goes later. Looked at whenever the workspace changes: a scan, a
    /// probe, a usage reading and a browser sign-in can each be the one to find it.
    pub(super) fn forget_logins_that_worked(&mut self, cx: &mut gpui_kit::Context<Self>) {
        cx.observe_self(|ws, _| {
            let mut opened = std::mem::take(&mut ws.logins_opened);
            opened.retain(|key, was| {
                let (signed_in, ready) = ws.login_known(key);
                let worked = match signed_in {
                    Some(now) => now && was.signed_in != Some(true),
                    // Not read since: being asked again isn't an answer, being found ready is.
                    None => ready && !was.ready,
                };
                was.signed_in = signed_in.or(was.signed_in);
                was.ready = ready;
                !worked
            });
            ws.logins_opened = opened;
        })
        .detach();
    }

    /// Whether the agent keyed `key` is signed in as far as Trek knows (the same reading as
    /// Settings › Agents' account line): `None` before it's been read.
    pub fn agent_signed_in(&self, key: &str) -> Option<bool> {
        // Claude Code and Codex are asked whether they're signed in when they're looked for
        // (`detect`): a "no" there is the agent's own word, and newer than an account read
        // before its login went.
        if matches!(AgentId::from_key(key), AgentId::ClaudeCode | AgentId::Codex)
            && self
                .agents
                .iter()
                .any(|a| a.agent.key() == key && a.availability == Availability::NeedsLogin)
        {
            return Some(false);
        }
        let status = self.agent_status.get(key);
        match (status, self.acp_info.get(key)) {
            (Some(st), _) => Some(st.logged_in || st.account.is_some()),
            (None, Some(Ok(info))) => Some(!info.needs_auth),
            (None, Some(Err(_))) => Some(false),
            (None, None) => self
                .agents
                .iter()
                .find(|a| a.agent.key() == key)
                .filter(|a| a.availability == Availability::NeedsLogin)
                .map(|_| false),
        }
    }

    /// The key of the agent whose sign-in `command` is, among the ones Trek found.
    fn login_agent(&self, command: &str) -> Option<String> {
        let keys: Vec<String> = trek_core::catalog::login_keys(command)
            .into_iter()
            .map(|k| AgentId::from_key(k).key())
            .collect();
        keys.iter()
            .find(|k| self.agents.iter().any(|a| a.agent.key() == **k))
            .or(keys.first())
            .map(|k| self.shown_key(k))
    }

    /// A Trek command is about to run in a terminal. When it's the sign-in of an agent that isn't
    /// signed in, the agent is asked every few seconds until it is (its terminal may never end).
    pub fn setup_started(&mut self, command: &str, cx: &mut gpui_kit::Context<Self>) {
        let Some(key) = self.login_agent(command) else {
            return;
        };
        self.signed_in.remove(&key);
        // Already signed in (this is "Switch account…") or not read yet: nothing to wait for.
        if self.agent_signed_in(&key) != Some(false) {
            cx.notify();
            return;
        }
        // Open wherever it was started from: onboarding's counts too.
        self.login_opened(&key, cx);
        let running = self.login_watch.contains_key(&key);
        self.login_watch.insert(
            key.clone(),
            LoginWatch {
                command: command.trim().to_string(),
                since: Instant::now(),
                ended: None,
            },
        );
        cx.notify();
        if running {
            return;
        }
        let every = self.login_recheck;
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(every).await;
                let Ok(again) = this.update(cx, |this, cx| this.check_login(&key, cx)) else {
                    return;
                };
                if !again {
                    return;
                }
            }
        });
        self.keep(task);
    }

    /// One tick of a login's watch: signed in now (said so, and done), or asked again. `false`
    /// once there's nothing left to watch.
    fn check_login(&mut self, key: &str, cx: &mut gpui_kit::Context<Self>) -> bool {
        let Some(watch) = self.login_watch.get(key).cloned() else {
            return false;
        };
        if self.agent_signed_in(key) == Some(true) {
            self.login_watch.remove(key);
            let done = SignedIn {
                command: watch.command,
                at: Instant::now(),
                ended: watch.ended.is_some(),
            };
            let said = done.words(&AgentId::from_key(key).display_name());
            self.signed_in.insert(key.to_string(), done);
            cx.emit(WorkspaceEvent::Toast {
                message: said,
                undo: None,
            });
            cx.notify();
            return false;
        }
        let over = watch.since.elapsed() > WATCH_FOR
            || watch.ended.is_some_and(|at| at.elapsed() > AFTER_EXIT);
        if over {
            self.login_watch.remove(key);
            return false;
        }
        self.recheck_sign_in(key, cx);
        true
    }

    /// Ask the agent keyed `key` again whether it's signed in, whatever was read a moment ago.
    fn recheck_sign_in(&mut self, key: &str, cx: &mut gpui_kit::Context<Self>) {
        let agent = AgentId::from_key(key);
        match agent {
            // Its sign-in is part of finding it (`detect`).
            AgentId::Codex => {
                self.commands_read.remove(key);
                self.usage_fetched.remove(key);
                self.detect_agents(cx);
            }
            // Whether it's signed in is part of finding it too, asked of it alone here; its
            // account is read again for Settings.
            AgentId::ClaudeCode => {
                self.reread_claude_sign_in(cx);
                self.recheck_status(agent, cx);
            }
            // OpenCode, Droid and the ACP agents say it when asked to start a session; what they
            // said before the login (another account's models) isn't kept.
            _ => self.reprobe_acp_agent(key, cx),
        }
    }

    /// Ask the Claude Code Trek found whether it's signed in (`detect::claude_signed_in`), and
    /// mark it ready or not by what it says, without looking for every other agent again.
    fn reread_claude_sign_in(&mut self, cx: &mut gpui_kit::Context<Self>) {
        if !trek_core::paths::real_agents() {
            return;
        }
        // A scan under way may have asked before the sign-in ended, and would land after this
        // answer: it goes again once it's done instead, and that answer is the newer.
        if self.detecting {
            self.detect_agents(cx);
            return;
        }
        let Some(path) = self
            .agents
            .iter()
            .find(|a| a.agent == AgentId::ClaudeCode)
            .and_then(|a| a.path.clone())
        else {
            // Not found when last looked: it may have just been installed.
            self.detect_agents(cx);
            return;
        };
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn(async move {
            let _ = tx
                .send(trek_core::detect::claude_signed_in(&path).await)
                .await;
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(said) = rx.recv().await {
                let _ = this.update(cx, |this, cx| this.claude_said_sign_in(said, cx));
            }
        });
        self.keep(task);
    }

    /// What Claude Code said of its sign-in (`None`: it couldn't be told, taken as signed in, as
    /// when it's looked for).
    pub(super) fn claude_said_sign_in(
        &mut self,
        said: Option<bool>,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let Some(found) = self.agents.iter_mut().find(|a| {
            a.agent == AgentId::ClaudeCode && a.availability != Availability::NotInstalled
        }) else {
            return;
        };
        found.availability = if said == Some(false) {
            Availability::NeedsLogin
        } else {
            Availability::Ready
        };
        self.claude_on_added_accounts();
        cx.notify();
    }

    /// Claude Code is asked about the user's normal login alone (`detect::claude_signed_in`). With
    /// an account added beside it, a "no" doesn't mean Claude Code can't answer: it stays ready,
    /// and a thread on a login that's gone says so itself.
    pub(super) fn claude_on_added_accounts(&mut self) {
        if !self.has_accounts(&AgentId::ClaudeCode) {
            return;
        }
        for found in &mut self.agents {
            if found.agent == AgentId::ClaudeCode && found.availability == Availability::NeedsLogin
            {
                found.availability = Availability::Ready;
            }
        }
    }

    /// A failed turn's **Sign in**: the agent's own sign-in, in a terminal as Settings runs it,
    /// and watched until it's signed in (`setup_started`), which a toast then says. The isolated
    /// app and tests sign in to nothing: they only say what would run.
    pub fn sign_in_again(&mut self, agent: &AgentId, cx: &mut gpui_kit::Context<Self>) {
        let Some(setup) = trek_core::catalog::agent_setup(&agent.key()) else {
            return;
        };
        if trek_core::paths::isolated() || cfg!(any(test, feature = "test-support")) {
            cx.emit(WorkspaceEvent::Toast {
                message: format!(
                    "The isolated app signs in to nothing: Trek would run {} in a terminal.",
                    setup.login
                ),
                undo: None,
            });
            return;
        }
        cx.emit(WorkspaceEvent::RunInTerminal {
            command: setup.login.to_string(),
            cwd: None,
        });
        cx.notify();
    }

    /// Screenshots of a failed sign-in (`sign-in-demo`): a thread on `agent` whose first turn
    /// failed as a signed-out Claude Code's or Codex's does, opened. Nothing is sent to an agent.
    #[cfg(feature = "shots")]
    pub fn sign_in_demo(
        &mut self,
        agent: &AgentId,
        cx: &mut gpui_kit::Context<Self>,
    ) -> anyhow::Result<()> {
        use trek_core::store::Item;
        let said = match agent {
            AgentId::ClaudeCode => "Not logged in · Please run /login",
            AgentId::Codex => "You're not signed in. Run codex login to sign in.",
            other => anyhow::bail!(
                "sign-in-demo start|done|claude-code|codex, not {}",
                other.key()
            ),
        };
        let error = Said::from(said).and("\n\n", sign_in_hint(&agent.display_name()));
        self.failed_turn_demo(agent, None, Item::Error { text: error }, cx)
    }

    /// A turn on one of OpenCode's free models that OpenCode doesn't offer any more
    /// (`free-model-demo`), whose limit is reached (`limit`), or that has no model to start on
    /// (`none`), with what's free instead.
    /// Nothing is sent to an agent.
    #[cfg(feature = "shots")]
    pub fn free_model_demo(
        &mut self,
        why: crate::setup::FreeHelp,
        cx: &mut gpui_kit::Context<Self>,
    ) -> anyhow::Result<()> {
        use crate::setup::FreeHelp;
        use trek_core::store::Item;
        let gone = "opencode/deepseek-v4.1-flash-free";
        let free = [
            "opencode/hy4-flash-free",
            "opencode/muse-ember-1.1-free",
            "opencode/big-pickle",
            "opencode/deepseek-v5-free",
        ];
        let free = free.map(trek_agents::opencode_free::FreeModel::of);
        self.free_models = super::FreeList::Listed(free.to_vec());
        let ended = match why {
            // A limit pauses the turn: its row says so, not an error.
            FreeHelp::Limited => Item::Limit {
                text: said!("error-free-limit-wait", minutes = 70).to_string(),
                resets_at: Some(self.now() + 70 * 60_000),
                scope: trek_core::limit::LimitScope::Other,
            },
            FreeHelp::Stopped => Item::Error {
                text: said!("error-free-model-gone", model = gone),
            },
            FreeHelp::NoModel => Item::Error {
                text: said!("error-no-model-to-start-on"),
            },
        };
        let model = (why != FreeHelp::NoModel).then(|| gone.to_string());
        self.failed_turn_demo(&AgentId::OpenCode, model, ended, cx)
    }

    /// A thread on `agent` whose first turn stopped with the row `ended`, opened.
    #[cfg(feature = "shots")]
    fn failed_turn_demo(
        &mut self,
        agent: &AgentId,
        model: Option<String>,
        ended: trek_core::store::Item,
        cx: &mut gpui_kit::Context<Self>,
    ) -> anyhow::Result<()> {
        use trek_core::store::Item;
        let mut prefs = self.draft_prefs.clone();
        prefs.agent = agent.clone();
        prefs.model = model;
        prefs.worktree = false;
        prefs.plan = false;
        let first = "Why does the parser test fail?".to_string();
        let thread = self
            .make_thread(
                None,
                prefs,
                &first,
                false,
                |t| t.title = "Parser test".into(),
                cx,
            )
            .map_err(|e| anyhow::anyhow!("a failed turn: {e:?}"))?;
        let at = Some(self.now());
        let live = self.live.entry(thread.clone()).or_default();
        live.items = trek_core::transcript::Transcript::unsaved(vec![
            Item::User {
                text: first,
                images: vec![],
                at,
                resume: None,
                aside: false,
            },
            ended,
        ]);
        live.loaded = true;
        self.navigate(super::Route::Thread(thread), cx);
        cx.notify();
        Ok(())
    }

    /// A Trek command finished in a terminal: when it was an agent's sign-in, that agent is read
    /// again at once, and a login that took is said as soon as it shows.
    pub(super) fn login_finished(&mut self, command: &str, cx: &mut gpui_kit::Context<Self>) {
        let Some(key) = self.login_agent(command) else {
            return;
        };
        if let Some(watch) = self.login_watch.get_mut(&key) {
            watch.ended = Some(Instant::now());
        }
        self.recheck_sign_in(&key, cx);
        cx.notify();
    }

    /// What Settings says under an agent's row, and the dock beside its terminal, once Trek has
    /// seen it sign in: for a few minutes.
    pub fn signed_in_now(&self, key: &str) -> Option<&SignedIn> {
        self.signed_in
            .get(key)
            .filter(|s| s.at.elapsed() < SAID_FOR)
    }

    /// What to say beside the terminal running `command`, if it signed an agent in.
    pub fn login_note(&self, command: &str) -> Option<String> {
        let command = command.trim();
        let (key, done) = self
            .signed_in
            .iter()
            .find(|(_, s)| s.command == command && s.at.elapsed() < SAID_FOR)?;
        Some(done.words(&AgentId::from_key(key).display_name()))
    }

    /// A Claude Code or Codex error that says the login is gone says where to sign in again (the
    /// thread shows a Sign in button in place of that line: `offers_sign_in`), and what Trek
    /// knows of the agent is read again, so Settings and the new-thread screen offer its sign-in.
    pub(super) fn screen_sign_in(
        &mut self,
        id: &str,
        events: Vec<AgentEvent>,
        cx: &mut gpui_kit::Context<Self>,
    ) -> Vec<AgentEvent> {
        let Some(agent) = self
            .thread(id)
            .map(|t| t.agent.clone())
            .filter(|a| matches!(a, AgentId::ClaudeCode | AgentId::Codex))
        else {
            return events;
        };
        let hint = sign_in_hint(&agent.display_name());
        let mut seen = false;
        let mut add = |text: Said| {
            if signed_out(&text) && !text.contains(hint.as_str()) {
                seen = true;
                text.and("\n\n", hint.clone())
            } else {
                text
            }
        };
        let events = events
            .into_iter()
            .map(|e| match e {
                AgentEvent::Error(text) => AgentEvent::Error(add(text)),
                AgentEvent::TurnComplete { error: Some(text) } => AgentEvent::TurnComplete {
                    error: Some(add(text)),
                },
                e => e,
            })
            .collect();
        if seen {
            self.detect_agents(cx);
        }
        events
    }
}

impl Workspace {
    /// Whether the error `text`, the last word of `thread` on `agent`, offers **Sign in**: not
    /// once the agent is signed in again (from Settings, say), nor on an account added beside the
    /// normal login, which this sign-in wouldn't reach: Settings has that one's.
    pub fn sign_in_offered(&self, thread: &str, agent: &AgentId, text: &str) -> bool {
        offers_sign_in(agent, text)
            && self.thread(thread).is_none_or(|t| t.account.is_none())
            && self.agent_signed_in(&agent.key()) != Some(true)
    }
}

/// Whether an agent's error says its login is gone (signed out, a key or token revoked or
/// expired), in Claude Code's and Codex's words. They tell the user to run their own command
/// (`/login`, `codex login`), which in Trek means its Sign in.
pub fn signed_out(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "/login",
        "codex login",
        "not logged in",
        "not signed in",
        "invalid api key",
        "oauth token has expired",
        "oauth token revoked",
        "authentication_error",
        "401 unauthorized",
    ]
    .iter()
    .any(|said| lower.contains(said))
}

/// What a sign-in error of `name`'s adds: where Trek signs it in again.
pub fn sign_in_hint(name: &str) -> Said {
    said!("error-sign-in-again", agent = name)
}

/// Whether a failed turn of `agent`'s with this error offers **Sign in**: it's Claude Code or
/// Codex, and the error says its login is gone.
pub fn offers_sign_in(agent: &AgentId, error: &str) -> bool {
    matches!(agent, AgentId::ClaudeCode | AgentId::Codex) && signed_out(error)
}

/// The error as shown above its **Sign in** button: without the line that says where Trek signs
/// the agent in, which the button does. The line stays in what's kept, for where there's no
/// button (a bot, a phone app that doesn't know of it).
pub fn without_hint(error: &Said, name: &str) -> String {
    let (shown, hint) = (error.shown(), sign_in_hint(name));
    // An error an earlier Trek kept is in English whatever language Trek is in.
    [&*hint.shown(), hint.as_str()]
        .into_iter()
        .find_map(|hint| shown.strip_suffix(hint))
        .map_or(&*shown, str::trim_end)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::{offers_sign_in, sign_in_hint, signed_out, without_hint};
    use trek_core::AgentId;
    use trek_i18n::Said;

    /// A Claude Code or Codex turn that failed on its login offers Sign in, and the line that
    /// sends the user to Settings isn't shown above the button that does it; other agents and
    /// other failures keep their words as they are.
    #[test]
    fn a_failed_sign_in_offers_the_button_in_place_of_the_hint() {
        let said = Said::from("Not logged in · Please run /login")
            .and("\n\n", sign_in_hint("Claude Code"));
        assert!(offers_sign_in(&AgentId::ClaudeCode, &said));
        assert!(offers_sign_in(
            &AgentId::Codex,
            "You're not signed in. Run codex login to sign in."
        ));
        assert!(!offers_sign_in(&AgentId::ClaudeCode, "Usage limit reached"));
        assert!(!offers_sign_in(&AgentId::OpenCode, &said));
        assert!(!offers_sign_in(
            &AgentId::Direct("openrouter".into()),
            &said
        ));
        assert_eq!(
            without_hint(&said, "Claude Code"),
            "Not logged in · Please run /login"
        );
        assert_eq!(
            without_hint(&"Invalid API key · Please run /login".into(), "Claude Code"),
            "Invalid API key · Please run /login"
        );
    }

    /// Claude Code's and Codex's own ways of saying the login has gone are read as such; other
    /// failures aren't.
    #[test]
    fn a_gone_login_is_read_from_the_agent_s_words() {
        for said in [
            "Invalid API key · Please run /login",
            "Not logged in · Please run /login",
            "OAuth token has expired. Please obtain a new token or refresh your existing token.",
            "API Error: 401 {\"type\":\"error\",\"error\":{\"type\":\"authentication_error\"}}",
            "You're not signed in. Run codex login to sign in.",
            "unexpected status 401 Unauthorized: Missing bearer",
        ] {
            assert!(signed_out(said), "{said}");
        }
        for said in [
            "The mock agent hit an error: the build failed",
            "Claude Code exited unexpectedly",
            "Usage limit reached",
        ] {
            assert!(!signed_out(said), "{said}");
        }
        assert_eq!(
            sign_in_hint("Claude Code"),
            "Sign in to Claude Code again in Settings › Agents & Subscriptions."
        );
    }
}
