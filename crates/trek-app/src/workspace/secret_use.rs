//! Secrets by reference, the workspace's part (`trek_core::secrets`): `list_secrets`,
//! `run_with_secrets` and `use_secret` from an agent's session come here over Trek's channel.
//!
//! Each use puts a card on the thread (and the phone) naming the reference, what happens to it
//! (the whole command, or "a file for this turn") and the agent's reason, unless a grant the user
//! made for this project covers it. The card is asked at every access level, Full access
//! included: it's about where a secret goes, not how the agent works. Its answers:
//!
//! - **Deny**, **Allow once**.
//! - **Allow in this project…**: for an hour, until Trek quits, or always (one exact reference
//!   only). On the phone and in the editor's card that is "Allow for session", which makes a grant
//!   until Trek quits (the phone asks for Face ID first, and only when the Mac lets phones do it).
//!
//! Only after a yes does Trek fetch the value (a Keychain read, `op read`, `bw get`, `bws secret
//! get`), off the main thread; it is registered for scrubbing, used, and dropped. A command Trek
//! runs is still subject to the user's deny rules, and one that a rule asks about, or that the
//! thread's level would ask about (below Auto), or that Codex's sandbox would have held (below
//! Full access), gets its card even under a grant. Every request, answer and outcome goes to the
//! audit log (`secrets::audit`).

use super::{Item, Workspace};
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use trek_agents::Decision;
use trek_core::secrets::grants::{self, Grant, Length};
use trek_core::secrets::{Mode, Provider, Reference, audit, hosts, providers, run};
use trek_core::{AgentId, HandHolding};
use zeroize::Zeroizing;

/// A secret's card: asked at every access level (the Browser's each-time prefix), and allowed for
/// longer only as a grant.
pub(super) const PREFIX: &str = "trek-browser-ask-each-time-secret-use-";

/// How long a card waits for the user.
const ASK_WAIT: Duration = Duration::from_secs(15 * 60);
/// The most secrets one command may take.
const MAX_SECRETS: usize = 8;
/// The longest command line Trek takes.
const MAX_COMMAND: usize = 8000;
/// The most of an agent's reason a card shows.
const MAX_WHY: usize = 400;

/// Whether approval `request_id` is a secret's card.
pub fn is_card(request_id: &str) -> bool {
    request_id.starts_with(PREFIX)
}

/// The length the user picked on a card's "Allow in this project…" menu, by its request id: the
/// card then answers "allow for session", and the grant lasts this long.
static CHOSEN: LazyLock<Mutex<HashMap<String, Length>>> = LazyLock::new(Default::default);

/// What the card's menu offers for `request_id`'s references.
pub fn lengths(references: &[String]) -> Vec<Length> {
    [Length::Hour, Length::UntilQuit, Length::Always]
        .into_iter()
        .filter(|l| {
            references
                .iter()
                .all(|r| grants::lengths_for(r).contains(l))
        })
        .collect()
}

/// What a secret's card is about, for the card's own menu.
#[derive(Debug, Clone, Default)]
pub struct CardInfo {
    pub references: Vec<String>,
}

/// The references on each open card, by request id.
static CARDS: LazyLock<Mutex<HashMap<String, CardInfo>>> = LazyLock::new(Default::default);

pub fn card_info(request_id: &str) -> Option<CardInfo> {
    CARDS.lock().unwrap().get(request_id).cloned()
}

/// A use being asked about.
struct Ask {
    thread: String,
    title: String,
    project: Option<String>,
    agent: String,
    mode: Mode,
    /// `(variable, reference)`.
    secrets: Vec<(String, Reference)>,
    command: String,
    cwd: std::path::PathBuf,
    timeout: Duration,
    hosts: Result<BTreeSet<String>, String>,
    why: String,
}

impl Ask {
    fn references(&self) -> Vec<String> {
        self.secrets.iter().map(|(_, r)| r.text.clone()).collect()
    }

    fn event(&self, kind: audit::Kind, by: &str, detail: impl Into<String>) -> audit::Event {
        audit::Event {
            kind: Some(kind),
            thread: self.thread.clone(),
            thread_title: self.title.clone(),
            project: self.project.clone().unwrap_or_default(),
            agent: self.agent.clone(),
            machine: crate::remote::computer_name(),
            references: self.references(),
            mode: self.mode.key().into(),
            command: self.command.clone(),
            by: by.into(),
            detail: detail.into(),
            ..Default::default()
        }
    }
}

fn log(event: audit::Event) {
    if let Err(e) = audit::append(event) {
        tracing::warn!("couldn't write the connections audit log: {e}");
    }
}

fn fail(reply: &async_channel::Sender<Reply>, why: impl Into<String>) {
    let _ = reply.try_send(Reply::Done(Err(why.into())));
}

/// The card's words: what happens, to which secrets, and why.
fn card_text(ask: &Ask, new_here: bool) -> (String, String) {
    let title = match ask.secrets.as_slice() {
        [(_, r)] => format!("Use a secret: {}", r.text),
        many => format!("Use {} secrets", many.len()),
    };
    let mut detail = String::new();
    match ask.mode {
        Mode::Run => {
            detail.push_str(&format!("$ {}\n", ask.command));
            for (name, r) in &ask.secrets {
                detail.push_str(&format!("{name} ← {} ({})\n", r.text, r.provider.name()));
            }
            match &ask.hosts {
                Ok(h) if h.is_empty() => detail.push_str("Sends to: no host it names\n"),
                Ok(h) => detail.push_str(&format!(
                    "Sends to: {}\n",
                    h.iter().cloned().collect::<Vec<_>>().join(", ")
                )),
                Err(why) => detail.push_str(&format!("Sends to: can't tell ({why})\n")),
            }
            detail.push_str("Trek runs it; the agent sees its output with the value taken out.\n");
        }
        Mode::File => {
            for (_, r) in &ask.secrets {
                detail.push_str(&format!("{} ({})\n", r.text, r.provider.name()));
            }
            detail.push_str("As a private file the agent reads until this turn ends. A command of the agent's that prints it puts it in what the model sees.\n");
        }
    }
    detail.push_str(&format!("Why: {}", ask.why));
    if new_here {
        detail.push_str("\nNew for this project.");
    }
    (title, detail)
}

impl Workspace {
    /// `list_secrets`, `run_with_secrets` or `use_secret` from `call.thread`'s agent.
    pub(super) fn secret_reference_call(&mut self, call: Call, cx: &mut Context<Self>) {
        match call.method.as_str() {
            trek_ipc::LIST_SECRETS => {
                let text = self.list_secrets(&call.thread);
                let _ = call
                    .reply
                    .try_send(Reply::Done(Ok(json!({ "text": text }))));
            }
            trek_ipc::RUN_WITH_SECRETS | trek_ipc::USE_SECRET => match self.secret_ask(&call) {
                Ok(ask) => self.secret_use(ask, call.reply, cx),
                Err(why) => fail(&call.reply, why),
            },
            _ => fail(&call.reply, "Trek doesn't know that tool."),
        }
    }

    /// What this thread's project may use, as `list_secrets` tells the agent: never a value.
    fn list_secrets(&self, thread: &str) -> String {
        let s = &self.settings.secrets;
        let project = self.thread(thread).and_then(|t| t.project_id.clone());
        let mut out = String::new();
        let on: Vec<Provider> = Provider::ALL.into_iter().filter(|p| s.on(*p)).collect();
        out.push_str("Password managers connected in Trek:\n");
        for p in &on {
            if *p == Provider::Trek && s.keychain.is_empty() {
                continue;
            }
            out.push_str(&format!("- {}: {}\n", p.name(), p.shape()));
        }
        if !s.keychain.is_empty() {
            out.push_str(&format!("\n{}:\n", Provider::Trek.name()));
            for name in &s.keychain {
                out.push_str(&format!("- keychain://{name}\n"));
            }
        }
        let mut known: BTreeSet<String> = BTreeSet::new();
        if let Some(project) = &project {
            let saved = grants::verified(
                &s.grants,
                (!s.grants.is_empty()).then(grants::key).flatten().as_ref(),
            );
            for g in grants::in_memory().iter().chain(saved.iter()) {
                if &g.project == project {
                    known.insert(format!("{} (granted)", g.pattern));
                }
            }
            let (events, _) = audit::read(500);
            for e in events
                .iter()
                .filter(|e| &e.project == project && e.kind == Some(audit::Kind::Used))
            {
                known.extend(e.references.iter().cloned());
            }
        }
        if !known.is_empty() {
            out.push_str("\nUsed or granted in this project before:\n");
            for r in known {
                out.push_str(&format!("- {r}\n"));
            }
        }
        if on.iter().all(|p| *p == Provider::Trek) && s.keychain.is_empty() {
            out = format!(
                "No password manager is connected in Trek yet, and {} holds no secrets. The user connects 1Password or Bitwarden, or adds a secret, in Settings › Connections. Until then, request_secret asks them for one.",
                Provider::Trek.name()
            );
        } else {
            out.push_str("\nUse one with run_with_secrets (Trek runs your command with it) or use_secret (a file for this turn). Each use asks the user unless they granted it for this project.");
        }
        out
    }

    /// The call's arguments, checked, as a use to ask about.
    fn secret_ask(&self, call: &Call) -> Result<Ask, String> {
        let p = &call.params;
        let text = |k: &str| {
            p.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default()
        };
        let thread = self
            .thread(&call.thread)
            .ok_or("This thread isn't in Trek any more.")?;
        let why: String = text("why").split_whitespace().collect::<Vec<_>>().join(" ");
        let why: String = why.chars().take(MAX_WHY).collect();
        if why.is_empty() {
            return Err("why is required: say what it's for, so the user can decide.".into());
        }
        let (mode, secrets, command) = if call.method == trek_ipc::RUN_WITH_SECRETS {
            let command = text("command").to_string();
            if command.is_empty() {
                return Err("command is required.".into());
            }
            if command.len() > MAX_COMMAND {
                return Err(format!("A command is at most {MAX_COMMAND} characters."));
            }
            let env = p
                .get("env")
                .and_then(Value::as_object)
                .filter(|e| !e.is_empty())
                .ok_or("env is required: {\"NAME\": \"op://vault/item/field\"}.")?;
            if env.len() > MAX_SECRETS {
                return Err(format!("At most {MAX_SECRETS} secrets a command."));
            }
            let mut secrets = vec![];
            for (name, r) in env {
                if !trek_core::session_secrets::valid_name(name) {
                    return Err(format!("{name} can't be a variable's name."));
                }
                let r = r
                    .as_str()
                    .ok_or(format!("{name}'s reference isn't text."))?;
                secrets.push((name.clone(), Reference::parse(r)?));
            }
            (Mode::Run, secrets, command)
        } else {
            if p.get("as")
                .and_then(Value::as_str)
                .is_some_and(|a| a != "file")
            {
                return Err("use_secret gives a file (as: \"file\"). To run a command with it, use run_with_secrets.".into());
            }
            let r = Reference::parse(text("reference"))?;
            (Mode::File, vec![(file_name(&r), r)], String::new())
        };
        for (_, r) in &secrets {
            if !self.settings.secrets.on(r.provider) {
                return Err(format!(
                    "{} is off in Trek. The user connects it in Settings › Connections.",
                    r.provider.name()
                ));
            }
        }
        let cwd = match text("cwd") {
            "" => thread.cwd.clone().unwrap_or_else(trek_core::paths::home),
            dir => {
                let dir = std::path::PathBuf::from(dir);
                let dir = if dir.is_absolute() {
                    dir
                } else {
                    thread.cwd.clone().unwrap_or_default().join(dir)
                };
                if !dir.is_dir() {
                    return Err(format!("{} isn't a folder.", dir.display()));
                }
                dir
            }
        };
        let timeout = p
            .get("timeout_seconds")
            .and_then(Value::as_u64)
            .map_or(run::DEFAULT_TIMEOUT, Duration::from_secs)
            .min(run::MAX_TIMEOUT);
        let names: Vec<String> = secrets.iter().map(|(n, _)| n.clone()).collect();
        let hosts = if mode == Mode::Run {
            hosts::of(&command, &names)
        } else {
            Ok(BTreeSet::new())
        };
        Ok(Ask {
            thread: call.thread.clone(),
            title: thread.title.clone(),
            project: thread.project_id.clone(),
            agent: thread.agent.display_name(),
            mode,
            secrets,
            command,
            cwd,
            timeout,
            hosts,
            why,
        })
    }

    /// Whether the user's grants cover all of `ask` without a card, and which grant if so.
    fn secret_granted(&self, ask: &Ask) -> Option<String> {
        let thread = self.thread(&ask.thread)?;
        if ask.mode == Mode::Run {
            // A grant never runs what the thread's level would ask about, or what Codex's
            // sandbox would have held: Trek runs it outside the agent's sandbox.
            let level = thread.hand_holding;
            if !matches!(level, HandHolding::Auto | HandHolding::FullAccess) {
                return None;
            }
            if thread.agent == AgentId::Codex && level != HandHolding::FullAccess {
                return None;
            }
            let call = run::rules_call(&ask.command);
            let rules =
                trek_core::permission_rules::with_built_in(&self.settings.permissions.rules);
            if trek_core::permission_rules::decide(&rules, &call, Some(&ask.cwd))
                .is_some_and(|v| v.action != trek_core::permission_rules::RuleAction::Allow)
            {
                return None;
            }
        }
        let saved = &self.settings.secrets.grants;
        let key = (!saved.is_empty()).then(grants::key).flatten();
        let mut all = grants::in_memory();
        all.extend(grants::verified(saved, key.as_ref()));
        let mut used = vec![];
        for (_, r) in &ask.secrets {
            let g = grants::covering(
                &all,
                &grants::Use {
                    project: ask.project.as_deref(),
                    reference: r,
                    mode: ask.mode,
                    hosts: Some(&ask.hosts),
                },
            )?;
            let how = match g.until {
                Some(_) => "for an hour",
                None if g.seal.is_empty() => "until Trek quits",
                None => "always",
            };
            used.push(format!("grant {} ({how})", g.pattern));
        }
        Some(used.join(", "))
    }

    /// Whether `ask` is new for its project: no grant names any of its references. Saved grants
    /// count only with their seal, as for `secret_granted`: one an agent wrote into the settings
    /// file doesn't take "New for this project" off the card.
    fn secret_new_here(&self, ask: &Ask) -> bool {
        let saved = &self.settings.secrets.grants;
        let key = (!saved.is_empty()).then(grants::key).flatten();
        let references: Vec<&Reference> = ask.secrets.iter().map(|(_, r)| r).collect();
        !grants::names_any(ask.project.as_deref(), &references, saved, key.as_ref())
    }

    fn secret_use(
        &mut self,
        ask: Ask,
        reply: async_channel::Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        // The user's deny rules hold for what Trek runs, as for the agent's own commands.
        if ask.mode == Mode::Run {
            let call = run::rules_call(&ask.command);
            let rules =
                trek_core::permission_rules::with_built_in(&self.settings.permissions.rules);
            if let Some(v) = trek_core::permission_rules::decide(&rules, &call, Some(&ask.cwd))
                && v.action == trek_core::permission_rules::RuleAction::Deny
            {
                let shown = rules[v.rule].shown();
                log(ask.event(audit::Kind::Refused, "a deny rule", shown.clone()));
                return fail(
                    &reply,
                    format!(
                        "A rule of the user's denies this command ({shown}). Don't try another way round."
                    ),
                );
            }
        }
        log(ask.event(audit::Kind::Requested, "", ask.why.clone()));
        if let Some(grant) = self.secret_granted(&ask) {
            log(ask.event(audit::Kind::Allowed, &grant, ""));
            return self.secret_go(ask, grant, reply, cx);
        }
        let (title, detail) = card_text(&ask, self.secret_new_here(&ask));
        let thread = ask.thread.clone();
        let (request, rx) = self.browser_ask_as(PREFIX, &thread, title.clone(), detail, cx);
        CARDS.lock().unwrap().insert(
            request.clone(),
            CardInfo {
                references: ask.references(),
            },
        );
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break Some(Decision::Deny),
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                let pending = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &request))
                    .unwrap_or(false);
                if !pending || started.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &request, cx));
                    break None;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            CARDS.lock().unwrap().remove(&request);
            let chosen = CHOSEN.lock().unwrap().remove(&request);
            let _ = this.update(cx, |ws, cx| {
                let by = if ws
                    .remote
                    .as_ref()
                    .is_some_and(|r| r.answered.contains_key(&(thread.clone(), request.clone())))
                {
                    "a paired device".to_string()
                } else {
                    format!("{} (this computer)", crate::remote::computer_name())
                };
                match decision {
                    Some(Decision::Allow) => {
                        log(ask.event(audit::Kind::Allowed, &by, "once"));
                        ws.secret_go(ask, "allowed once".into(), reply, cx);
                    }
                    Some(Decision::AllowForSession) => {
                        let length = chosen.unwrap_or(Length::UntilQuit);
                        let made = ws.secret_make_grants(&ask, length, &by, cx);
                        log(ask.event(audit::Kind::Allowed, &by, made.clone()));
                        ws.secret_go(ask, made, reply, cx);
                    }
                    Some(Decision::Deny) => {
                        log(ask.event(audit::Kind::Denied, &by, ""));
                        fail(&reply, format!("The user didn't allow it ({title}). Don't try another way round, and don't ask for the value in chat; carry on without it or ask them what to do."));
                    }
                    None => {
                        log(ask.event(audit::Kind::Unanswered, "", ""));
                        fail(&reply, format!("Nobody answered the card ({title}), so nothing was fetched. Ask the user, then try again."));
                    }
                }
            });
        })
        .detach();
    }

    /// Grants for `ask`'s references in its project, lasting `length` (what each length allows:
    /// "always" only for exact references). What the thread's note says.
    fn secret_make_grants(
        &mut self,
        ask: &Ask,
        length: Length,
        by: &str,
        cx: &mut Context<Self>,
    ) -> String {
        let Some(project) = ask.project.clone() else {
            return "allowed once (this thread has no project to grant it in)".into();
        };
        let hosts = match (&ask.mode, &ask.hosts) {
            (Mode::Run, Ok(h)) => Some(h.iter().cloned().collect::<Vec<_>>()),
            // A command whose hosts can't be read: a grant for one that names none.
            (Mode::Run, Err(_)) => Some(vec![]),
            (Mode::File, _) => None,
        };
        let mut saved = false;
        for (_, r) in &ask.secrets {
            let grant = Grant {
                project: project.clone(),
                pattern: r.text.clone(),
                modes: vec![ask.mode],
                hosts: hosts.clone(),
                until: None,
                made: 0,
                seal: String::new(),
            };
            match grants::make(grant, length) {
                Ok(Some(sealed)) => {
                    let list = &mut self.settings.secrets.grants;
                    list.retain(|g| {
                        !(g.project == sealed.project
                            && g.pattern == sealed.pattern
                            && g.modes == sealed.modes)
                    });
                    list.push(sealed);
                    saved = true;
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!("couldn't make a grant: {e}");
                    return "allowed once (the grant couldn't be made)".into();
                }
            }
        }
        if saved {
            self.save_settings(cx);
        }
        let to = match &hosts {
            Some(h) if h.is_empty() => ", to no host a command names".to_string(),
            Some(h) => format!(", to {}", h.join(", ")),
            None => String::new(),
        };
        let note = format!(
            "allowed in this project {}{to}",
            length.label().to_lowercase()
        );
        log(ask.event(audit::Kind::Granted, by, note.clone()));
        note
    }

    /// Fetch `ask`'s values and use them, off the main thread; then tell the agent, and the
    /// thread, what happened.
    fn secret_go(
        &mut self,
        ask: Ask,
        how: String,
        reply: async_channel::Sender<Reply>,
        cx: &mut Context<Self>,
    ) {
        let account = self.settings.secrets.one_password_account.clone();
        // What was run and its notes; for a file, the value, written on the main thread (where
        // the thread's data folder is known, as everything else of the thread's is written).
        type Done = (String, Vec<String>, Option<Zeroizing<String>>);
        let (tx, rx) = async_channel::bounded::<Result<Done, String>>(1);
        let secrets = ask.secrets.clone();
        let (mode, command, cwd, timeout, thread) = (
            ask.mode,
            ask.command.clone(),
            ask.cwd.clone(),
            ask.timeout,
            ask.thread.clone(),
        );
        trek_core::runtime().spawn_blocking(move || {
            let mut values: Vec<(String, Zeroizing<String>)> = vec![];
            let mut notes = vec![];
            for (name, r) in &secrets {
                match providers::fetch(r, account.as_deref()) {
                    Ok(v) => {
                        trek_core::secrets::remember_value(name, &v);
                        if trek_core::secrets::too_short_to_scrub(&v) {
                            notes.push(format!("{} is too short for Trek to take out of what it shows by its value.", r.text));
                        }
                        values.push((name.clone(), v));
                    }
                    Err(e) => {
                        let _ = tx.send_blocking(Err(e));
                        return;
                    }
                }
            }
            let done = match mode {
                Mode::Run => run::run(&command, &values, &cwd, timeout).map(|out| {
                    let code = match (out.timed_out, out.code) {
                        (true, _) => "stopped at the time limit".to_string(),
                        (false, Some(c)) => format!("exit code {c}"),
                        (false, None) => "ended by a signal".to_string(),
                    };
                    (out.report(), vec![code], None)
                }),
                Mode::File => Ok((String::new(), vec![], values.pop().map(|(_, v)| v))),
            };
            let _ = tx.send_blocking(done.map(|(text, mut more, value)| {
                more.extend(notes);
                (text, more, value)
            }));
        });
        cx.spawn(async move |this, cx| {
            let result = rx
                .recv()
                .await
                .unwrap_or_else(|_| Err("Trek stopped before it was done.".into()));
            let _ = this.update(cx, |ws, cx| {
                let refs = ask.references().join(", ");
                let result = result.and_then(|(text, notes, value)| match value {
                    None => Ok((text, notes)),
                    Some(value) => {
                        let (name, r) = &ask.secrets[0];
                        trek_core::session_secrets::save_for_turn(&thread, name, &value)
                            .map(|path| {
                                let path = path.display();
                                (format!("{} is in the file {path} until this turn ends. Read it inside a command, such as `curl -H \"Authorization: Bearer $(cat '{path}')\" …`. Never print or echo it, and never copy it into a file that's kept or shared.", r.text), notes)
                            })
                            .map_err(|e| format!("Trek couldn't write the file ({}).", e.kind()))
                    }
                });
                match result {
                    Ok((text, notes)) => {
                        log(ask.event(audit::Kind::Used, &how, notes.join("; ")));
                        let mut text = text;
                        for n in notes.iter().skip(usize::from(ask.mode == Mode::Run)) {
                            text.push_str(&format!("\n{n}"));
                        }
                        let _ = reply.try_send(Reply::Done(Ok(json!({ "text": text }))));
                        ws.secret_note(&ask.thread, format!("Used {refs} · {how}"), cx);
                    }
                    Err(why) => {
                        log(ask.event(audit::Kind::Failed, &how, why.clone()));
                        fail(&reply, why);
                        ws.secret_note(&ask.thread, format!("Couldn't use {refs}"), cx);
                    }
                }
            });
        })
        .detach();
    }

    /// A quiet line in the thread about a secret's use.
    fn secret_note(&mut self, thread: &str, text: String, cx: &mut Context<Self>) {
        if let Some(live) = self.live.get_mut(thread) {
            live.items.push(Item::Notice { text });
            live.revision += 1;
            cx.notify();
        }
    }

    /// The card's menu: allow `request_id` in this project for `length`.
    pub fn secret_allow_in_project(
        &mut self,
        thread: &str,
        request_id: &str,
        length: Length,
        cx: &mut Context<Self>,
    ) {
        CHOSEN
            .lock()
            .unwrap()
            .insert(request_id.to_string(), length);
        self.respond(thread, request_id, Decision::AllowForSession, cx);
    }

    /// Revoke a grant (Settings › Connections › Activity).
    pub fn secret_revoke(&mut self, grant: &Grant, cx: &mut Context<Self>) {
        if grant.seal.is_empty() {
            grants::revoke_in_memory(grant);
        } else {
            self.settings.secrets.grants.retain(|g| {
                !(g.project == grant.project && g.pattern == grant.pattern && g.made == grant.made)
            });
            self.save_settings(cx);
        }
        log(audit::Event {
            kind: Some(audit::Kind::Revoked),
            project: grant.project.clone(),
            references: vec![grant.pattern.clone()],
            by: format!("{} (this computer)", crate::remote::computer_name()),
            ..Default::default()
        });
        cx.notify();
    }
}

/// The variable a file's secret is named by: what its reference ends with, as a name.
fn file_name(r: &Reference) -> String {
    let last = r
        .rest()
        .split('?')
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or("SECRET");
    let mut name: String = last
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect();
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert_str(0, "SECRET_");
    }
    name.truncate(64);
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secrets_card_is_asked_at_every_level_and_may_be_granted() {
        let id = format!("{PREFIX}1");
        assert!(is_card(&id));
        assert!(
            super::super::browser_use::asks_each_time(&id),
            "Full access doesn't answer it"
        );
        assert!(
            !super::super::browser_use::never_for_session(&id),
            "a grant is its 'for session'"
        );
        assert!(super::super::browser_use::is_ask(&id), "answered in Trek");
    }

    #[test]
    fn a_files_name_comes_from_its_reference() {
        let r = |t: &str| Reference::parse(t).unwrap();
        assert_eq!(file_name(&r("op://Dev/Stripe/test-key")), "TEST_KEY");
        assert_eq!(file_name(&r("keychain://GITHUB_TOKEN")), "GITHUB_TOKEN");
        assert_eq!(
            file_name(&r("op://Dev/GitHub/one-time password?attribute=otp")),
            "ONE_TIME_PASSWORD"
        );
        assert_eq!(
            file_name(&r("bws://be8e0ad8-d545-4017-a55a-b02f014d4158")),
            "BE8E0AD8_D545_4017_A55A_B02F014D4158"
        );
        // A name can't start with a digit.
        assert_eq!(
            file_name(&r("bws://1e8e0ad8-d545-4017-a55a-b02f014d4158")),
            "SECRET_1E8E0AD8_D545_4017_A55A_B02F014D4158"
        );
        assert!(trek_core::session_secrets::valid_name(&file_name(&r(
            "bw://x/9field"
        ))));
    }

    #[test]
    fn always_is_offered_only_when_every_reference_is_exact() {
        assert_eq!(
            lengths(&["op://Dev/Stripe/key".into()]),
            [Length::Hour, Length::UntilQuit, Length::Always]
        );
        assert_eq!(
            lengths(&["op://Dev/Stripe/key".into(), "op://Dev/*".into()]),
            [Length::Hour, Length::UntilQuit]
        );
    }

    #[test]
    fn the_card_names_the_command_its_secrets_and_where_they_go() {
        let ask = Ask {
            thread: "t".into(),
            title: "T".into(),
            project: Some("p".into()),
            agent: "Claude Code".into(),
            mode: Mode::Run,
            secrets: vec![(
                "STRIPE_KEY".into(),
                Reference::parse("op://Dev/Stripe/test-key").unwrap(),
            )],
            command: "curl -u $STRIPE_KEY: https://api.stripe.com/v1/balance".into(),
            cwd: "/".into(),
            timeout: run::DEFAULT_TIMEOUT,
            hosts: hosts::of(
                "curl -u $STRIPE_KEY: https://api.stripe.com/v1/balance",
                &["STRIPE_KEY".into()],
            ),
            why: "Check the test balance".into(),
        };
        let (title, detail) = card_text(&ask, true);
        assert_eq!(title, "Use a secret: op://Dev/Stripe/test-key");
        assert!(
            detail.contains("$ curl -u $STRIPE_KEY: https://api.stripe.com/v1/balance"),
            "{detail}"
        );
        assert!(
            detail.contains("STRIPE_KEY ← op://Dev/Stripe/test-key (1Password)"),
            "{detail}"
        );
        assert!(detail.contains("Sends to: api.stripe.com"), "{detail}");
        assert!(
            detail.contains("Why: Check the test balance")
                && detail.ends_with("New for this project.")
        );
    }
}
