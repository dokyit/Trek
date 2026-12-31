//! Bots and Connections from a phone (features `bots` and `connections`): what sidebar › Bots and
//! Settings › Connections show and do, through the same workspace calls the pages make, so a row
//! says on the phone what it says here.
//!
//! What the phone types for a credential arrives once and goes where the page would put it: a
//! bot's key into the keychain (`Workspace::bot_set_key`), a server's into the Keychain by
//! `McpServerConfig::stash_secrets`, an OAuth client's secret by `save_oauth_client`. A bot's
//! credential is checked first and held here, in memory only, under the check's id until the bot
//! is added or [`CHECK_LIFE`] passes; MausBot's session is made and kept here and never sent.
//!
//! Sign-ins: a code to enter (Microsoft's) is left for the phone to show and open; a browser
//! sign-in opens in this computer's browser, since its page comes back to this computer.

use crate::bots::Character;
use crate::settings_view::connections::Tone;
use crate::settings_view::mcp_groups::{
    Fix, account_status, other_client_label, sign_in_words, tools_words,
};
use crate::workspace::bots::NewTrekBot;
use crate::workspace::{McpCheck, McpSignIn, Workspace};
use gpui_kit::{AssetSource as _, Context, Task};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use trek_core::AgentId;
use trek_core::bots::{self, Avatar, Control, Platform, Schedule, Status};
use trek_core::mcp_accounts::{self, AppState, Family};
use trek_core::mcp_catalog::{self, Access, Category};
use trek_remote as tr;

/// How long a checked credential waits here for `bot_add`.
const CHECK_LIFE: Duration = Duration::from_secs(10 * 60);
/// How long MausBot is given for the person to press Allow.
const MAUSBOT_WAIT: Duration = Duration::from_secs(5 * 60);
/// How often MausBot is asked whether Allow was pressed.
const MAUSBOT_EVERY: Duration = Duration::from_secs(2);

/// A credential checked for a phone, while it waits to be added.
struct Check {
    platform: Platform,
    secret: String,
    endpoint: Option<String>,
    at: Instant,
    /// MausBot's code, while Allow waits.
    code: Option<String>,
    account: Option<bots::Account>,
    error: Option<String>,
}

static CHECKS: Mutex<Option<HashMap<String, Check>>> = Mutex::new(None);

/// The checks, the stale ones gone.
fn checks<T>(f: impl FnOnce(&mut HashMap<String, Check>) -> T) -> T {
    let mut all = CHECKS.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    all.retain(|_, c| c.at.elapsed() < CHECK_LIFE);
    f(all)
}

/// A platform's key on the wire: its name in `bots.json`.
pub(super) fn platform_key(p: Platform) -> String {
    serde_json::to_value(p)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn platform_of(key: &str) -> Option<Platform> {
    Platform::ALL.into_iter().find(|p| platform_key(*p) == key)
}

/// A category's key on the wire.
fn category_key(c: Category) -> String {
    format!("{c:?}").to_lowercase()
}

/// Phones, including older versions, already request these as PNGs.
pub(super) enum Picture {
    Character(Character),
    File(String, Vec<u8>, bool),
}

/// What a bot without its key says on the phone.
pub(super) fn missing_key_words(platform: Platform) -> &'static str {
    match platform {
        Platform::Telegram => "Needs its bot token from @BotFather",
        Platform::Openai => "Needs its OpenAI API key",
        Platform::Xai => "Needs its xAI API key",
        Platform::Manus => "Needs its Manus API key",
        Platform::GrokBot => "Needs the routine's webhook key",
        Platform::Custom => "Needs its bearer token",
        Platform::Trek | Platform::MausBot | Platform::Muse => "Needs its sign-in",
    }
}

/// The hash a phone keeps one of Trek's characters by.
fn pal_hash(n: u8) -> String {
    super::icons::hash_of(&Character::of(n).key())
}

pub(super) fn avatar_hash(a: &Avatar) -> String {
    match a {
        Avatar::Pal(n) => pal_hash(*n),
        Avatar::Image(path) => super::icons::hash_of(&format!("file:{}", path.display())),
    }
}

/// The hash of listed server `id`'s logo, if Trek has one.
fn logo_hash(id: &str) -> Option<String> {
    crate::settings_view::marketplace::logo_path(id)
        .map(|_| super::icons::hash_of(&format!("integration:{id}")))
}

/// Where a sign-in under way is finished, once it's got that far.
fn sign_in_step(at: &McpSignIn) -> Option<tr::SignInStep> {
    match at {
        McpSignIn::Waiting { url, .. } => Some(tr::SignInStep {
            url: url.clone(),
            code: None,
        }),
        McpSignIn::Code { url, code, .. } => Some(tr::SignInStep {
            url: url.clone(),
            code: Some(code.clone()),
        }),
        McpSignIn::Starting(_) | McpSignIn::OnPhone(_) | McpSignIn::Failed(_) => None,
    }
}

/// The check `id` as the phone sees it.
fn wire_check(id: &str, c: &Check, ws: &Workspace) -> tr::BotCheck {
    tr::BotCheck {
        check_id: id.to_string(),
        code: c.code.clone(),
        account: c.account.as_ref().map(|a| tr::BotAccount {
            name: a.name.to_string(),
            bots: a
                .bots
                .iter()
                .map(|r| tr::BotRemote {
                    id: r.id.clone(),
                    name: r.name.clone(),
                    detail: r.detail.clone(),
                    added: ws.bots.bots.iter().any(|b| {
                        b.platform == c.platform && b.remote_id.as_deref() == Some(r.id.as_str())
                    }),
                })
                .collect(),
            note: a.note.clone().map(String::from),
            models: a.models.clone(),
        }),
        error: c.error.clone(),
    }
}

pub(super) fn bad(e: impl std::fmt::Display) -> tr::HostError {
    tr::HostError::bad_request(e.to_string())
}

impl Workspace {
    // ---------- Bots ----------

    pub(super) fn remote_bots(&mut self, cx: &mut Context<Self>) -> tr::BotsList {
        self.bots_ensure(cx);
        let needing = self.threads_calling();
        let bots = self
            .bots
            .bots
            .iter()
            // Muse goes by itself (`muse.rs`): an iPhone app that doesn't know it lists none.
            .filter(|b| b.platform != Platform::Muse)
            .map(|b| {
                let caps = b.platform.capabilities();
                let missing = self.bots.missing_keys.contains(&b.id);
                let conflict = self.bot_conflict_words(&b.id);
                let status = self.bot_status(b, &needing);
                let (state, words) = if missing && b.platform == Platform::MausBot {
                    (
                        tr::BotState::SignedOut,
                        "MausBot ended Trek's sign-in".to_string(),
                    )
                } else if missing {
                    (
                        tr::BotState::NeedsKey,
                        missing_key_words(b.platform).to_string(),
                    )
                } else if let Some(words) = conflict.clone() {
                    (tr::BotState::Error, words.into())
                } else if let Some(e) = self.bots.errors.get(&b.id) {
                    (tr::BotState::Error, e.to_string())
                } else {
                    let state = match status {
                        Status::Paused => tr::BotState::Paused,
                        Status::Working => tr::BotState::Working,
                        Status::NeedsYou => tr::BotState::NeedsYou,
                        Status::Idle | Status::Done | Status::Scheduled => tr::BotState::Connected,
                    };
                    let working = self.bots.working.contains(&b.id);
                    match (state, working) {
                        (tr::BotState::Connected, true) => {
                            (tr::BotState::Working, Status::Working.label().to_string())
                        }
                        (tr::BotState::Connected, false) if status == Status::Idle => {
                            (state, "Ready".to_string())
                        }
                        _ => (state, status.label().to_string()),
                    }
                };
                tr::BotRow {
                    id: b.id.clone(),
                    name: b.name.clone(),
                    platform: platform_key(b.platform),
                    detail: b.detail.clone(),
                    state,
                    words,
                    on: !b.paused,
                    can_pause: caps.pause.yes(),
                    can_take_over: conflict.is_some(),
                    busy: self.bots.busy.contains(&b.id),
                    avatar: Some(avatar_hash(&b.avatar())),
                    answer: (b.platform == Platform::GrokBot)
                        .then(|| {
                            self.bots.log(&b.id).and_then(|log| {
                                log.messages
                                    .iter()
                                    .rev()
                                    .find(|m| {
                                        m.author == bots::Author::Bot
                                            && bots::reply::event_of(&m.id).is_some()
                                    })
                                    .map(|m| m.text.clone())
                            })
                        })
                        .flatten(),
                    glance: self.bot_glance(b, status, &needing),
                }
            })
            .collect();
        let platforms = Platform::ALL
            .into_iter()
            .filter(|p| *p != Platform::Muse)
            .map(|p| tr::BotPlatform {
                key: platform_key(p),
                name: p.label().to_string(),
                blurb: p.blurb().to_string(),
                credential: p
                    .credential()
                    .filter(|_| p != Platform::MausBot)
                    .map(String::from),
                credential_page: p.credential_page().map(str::to_string),
                credential_optional: p == Platform::Custom,
                endpoint: p.endpoint().map(String::from),
                signs_in: p == Platform::MausBot,
                picks_model: p.capabilities().edit_model.yes(),
                remote_id: (p == Platform::GrokBot)
                    .then(|| "Bot ID (for Open in Grok Bot)".to_string()),
                names_bot: p != Platform::MausBot,
            })
            .collect();
        let roles = bots::plain_roles()
            .map(|r| tr::BotRole {
                key: r.key.to_string(),
                title: r.title().into(),
                blurb: r.blurb().into(),
                name: r.name.to_string(),
                pal: r.pal,
                instructions: r.instructions.to_string(),
            })
            .collect();
        let agents = self
            .bot_agents()
            .into_iter()
            .map(|a| tr::BotAgent {
                key: a.key(),
                name: a.display_name(),
            })
            .collect();
        tr::BotsList {
            bots,
            platforms,
            roles,
            agents,
            pals: (1..=bots::PALS).map(pal_hash).collect(),
            muse: self.remote_muse(),
        }
    }

    pub(super) fn remote_bot_action(
        &mut self,
        req: tr::BotActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::BotsList> {
        self.bots_ensure(cx);
        let id = match &req {
            tr::BotActionRequest::Pause { bot_id }
            | tr::BotActionRequest::Resume { bot_id }
            | tr::BotActionRequest::Remove { bot_id }
            | tr::BotActionRequest::SetKey { bot_id, .. }
            | tr::BotActionRequest::TakeOver { bot_id }
            | tr::BotActionRequest::TurnOff { bot_id } => bot_id.clone(),
        };
        let Some(bot) = self.bot(&id).cloned() else {
            return Err(tr::HostError::not_found("That bot isn't here any more."));
        };
        if bot.platform == Platform::Muse {
            self.remote_muse_action(&req, cx)?;
            return Ok(self.remote_bots(cx));
        }
        match req {
            tr::BotActionRequest::Pause { .. } | tr::BotActionRequest::Resume { .. } => {
                if let Some(why) = bot.platform.capabilities().pause.why_not() {
                    return Err(bad(why));
                }
                let pause = matches!(req, tr::BotActionRequest::Pause { .. });
                if bot.paused != pause {
                    let control = if pause {
                        Control::Pause
                    } else {
                        Control::Resume
                    };
                    self.bot_control(&id, control, cx);
                }
            }
            tr::BotActionRequest::Remove { .. } => self.bot_remove(&id, cx),
            tr::BotActionRequest::SetKey { secret, .. } => {
                self.bot_set_key(&id, secret.expose(), cx).map_err(bad)?;
            }
            tr::BotActionRequest::TakeOver { .. } => self.bot_control(&id, Control::TakeOver, cx),
            tr::BotActionRequest::TurnOff { .. } => return Err(bad("Only Muse is turned off.")),
        }
        Ok(self.remote_bots(cx))
    }

    pub(super) fn remote_bot_check(
        &mut self,
        req: tr::BotCheckRequest,
        reply: tr::Reply<tr::BotCheck>,
        cx: &mut Context<Self>,
    ) {
        // How a check under way stands.
        if let Some(id) = req.check_id.as_deref().filter(|_| req.platform.is_empty()) {
            let found = checks(|all| all.get(id).map(|c| wire_check(id, c, self)));
            let _ = reply.send(found.ok_or_else(|| {
                tr::HostError::not_found("That check ended. Start again from Add.")
            }));
            return;
        }
        let Some(platform) =
            platform_of(&req.platform).filter(|p| !matches!(p, Platform::Trek | Platform::Muse))
        else {
            let _ = reply.send(Err(bad("Pick where the bot lives first.")));
            return;
        };
        let id = uuid::Uuid::new_v4().simple().to_string();
        let secret = req
            .secret
            .as_ref()
            .map(|s| s.expose().trim().to_string())
            .unwrap_or_default();
        let endpoint = req
            .endpoint
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty());
        checks(|all| {
            all.insert(
                id.clone(),
                Check {
                    platform,
                    secret: secret.clone(),
                    endpoint: endpoint.clone(),
                    at: Instant::now(),
                    code: None,
                    account: None,
                    error: None,
                },
            )
        });
        if platform == Platform::MausBot {
            return self.remote_mausbot_check(id, reply, cx);
        }
        if secret.is_empty() && platform != Platform::Custom {
            checks(|all| all.remove(&id));
            let what = platform.credential().unwrap_or_else(|| "credential".into());
            let _ = reply.send(Err(bad(format!(
                "Paste the {} first.",
                what.to_lowercase()
            ))));
            return;
        }
        let task = self.bot_validate(platform, secret, endpoint, cx);
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |ws, _| {
                let out = checks(|all| {
                    let c = all.get_mut(&id)?;
                    match result {
                        Ok(account) => c.account = Some(account),
                        Err(e) => c.error = Some(e.to_string()),
                    }
                    Some(wire_check(&id, c, ws))
                });
                let _ = reply.send(out.ok_or_else(|| {
                    tr::HostError::not_found("That check ended. Start again from Add.")
                }));
            });
        })
        .detach();
    }

    /// MausBot: ask it to let Trek in, answer with the code it shows beside Allow, then wait here
    /// for Allow (the phone asks how it stands with `check_id`) and list its bots.
    fn remote_mausbot_check(
        &mut self,
        id: String,
        reply: tr::Reply<tr::BotCheck>,
        cx: &mut Context<Self>,
    ) {
        let task = self.mausbot_sign_in(cx);
        cx.spawn(async move |this, cx| {
            let set = |f: &dyn Fn(&mut Check)| {
                checks(|all| {
                    if let Some(c) = all.get_mut(&id) {
                        f(c)
                    }
                })
            };
            let sign_in = match task.await {
                Ok(s) => s,
                Err(e) => {
                    let why = e.to_string();
                    set(&|c| c.error = Some(why.clone()));
                    let _ = reply.send(Ok(tr::BotCheck {
                        check_id: id.clone(),
                        error: Some(why),
                        ..Default::default()
                    }));
                    return;
                }
            };
            let code = sign_in.code.clone();
            set(&|c| c.code = Some(code.clone()));
            let _ = reply.send(Ok(tr::BotCheck {
                check_id: id.clone(),
                code: Some(code),
                ..Default::default()
            }));
            let started = Instant::now();
            let token = loop {
                cx.background_executor().timer(MAUSBOT_EVERY).await;
                if started.elapsed() > MAUSBOT_WAIT {
                    set(&|c| {
                        c.code = None;
                        c.error = Some(
                            "MausBot wasn't allowed in time. Start again, then press Allow in MausBot."
                                .into(),
                        )
                    });
                    return;
                }
                // Given up (the check is gone): stop asking.
                if !checks(|all| all.contains_key(&id)) {
                    return;
                }
                let Ok(asked) =
                    this.update(cx, |ws, cx| ws.mausbot_signed_in(sign_in.clone(), cx))
                else {
                    return;
                };
                match asked.await {
                    Ok(None) => continue,
                    Ok(Some(token)) => break token,
                    Err(e) => {
                        let why = e.to_string();
                        set(&|c| {
                            c.code = None;
                            c.error = Some(why.clone())
                        });
                        return;
                    }
                }
            };
            let base = sign_in.base.clone();
            let (t, b) = (token.clone(), base.clone());
            set(&move |c| {
                c.secret = t.clone();
                c.endpoint = Some(b.clone());
            });
            let Ok(task) = this.update(cx, |ws, cx| {
                ws.bot_validate(Platform::MausBot, token, Some(base), cx)
            }) else {
                return;
            };
            let result = task.await;
            set(&|c| {
                c.code = None;
                match &result {
                    Ok(account) => c.account = Some(account.clone()),
                    Err(e) => c.error = Some(e.to_string()),
                }
            });
        })
        .detach();
    }

    pub(super) fn remote_bot_add(
        &mut self,
        req: tr::BotAddRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::BotsList> {
        let Some((platform, secret, endpoint, account)) = checks(|all| {
            all.get(&req.check_id).and_then(|c| {
                Some((
                    c.platform,
                    c.secret.clone(),
                    c.endpoint.clone(),
                    c.account.clone()?,
                ))
            })
        }) else {
            return Err(tr::HostError::not_found(
                "That check ended. Check the credential again.",
            ));
        };
        let model = req.model.filter(|m| !m.trim().is_empty());
        let picked: Vec<bots::Remote> = account
            .bots
            .iter()
            .filter(|r| req.remote_ids.contains(&r.id))
            .cloned()
            .collect();
        if !account.bots.is_empty() && picked.is_empty() {
            return Err(bad("Pick a bot to add."));
        }
        if account.bots.is_empty() && platform == Platform::MausBot {
            return Err(bad(
                "MausBot has no bots yet. Make one in MausBot, then connect again.",
            ));
        }
        if picked.is_empty() {
            let remote = req
                .remote_id
                .map(|r| r.trim().to_string())
                .filter(|r| !r.is_empty())
                .map(|id| bots::Remote {
                    id,
                    name: req.name.clone(),
                    detail: String::new(),
                    conversation: None,
                });
            self.bot_add(platform, &secret, endpoint, remote, &req.name, model, cx)
                .map_err(bad)?;
        } else {
            for r in picked {
                // Each bot keeps its own copy of the credential, and its platform's name.
                self.bot_add(
                    platform,
                    &secret,
                    endpoint.clone(),
                    Some(r),
                    "",
                    model.clone(),
                    cx,
                )
                .map_err(bad)?;
            }
        }
        checks(|all| all.remove(&req.check_id));
        Ok(self.remote_bots(cx))
    }

    pub(super) fn remote_bot_hire(
        &mut self,
        req: tr::BotHireRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::BotsList> {
        let role = bots::role(&req.role_key);
        let (mut instructions, mut schedule, mut routine, mut project) = (
            req.instructions.trim().to_string(),
            req.schedule.trim().to_string(),
            req.routine.trim().to_string(),
            None,
        );
        // A kind that has to be given something is given what was picked, and nothing else.
        let given = role.map_or(Ok(Default::default()), |r| self.phone_gives(r, &req))?;
        project = given.project.or(project);
        // A Study partner starts from its guide and the study folder, with its daily nudge, as
        // New bot fills them in; what the phone wrote instead wins. One that says what it does
        // each time and not when has had its schedule cleared.
        if role.is_some_and(|r| r.key == bots::partner::KEY) {
            let t = crate::study_partner::template()
                .map_err(|e| bad(format!("Couldn't set up the study folder: {e}")))?;
            if instructions.is_empty() {
                instructions = t.instructions;
            }
            if schedule.is_empty() && routine.is_empty() {
                schedule = t.schedule;
            }
            if routine.is_empty() {
                routine = t.routine;
            }
            project = Some(t.folder);
        }
        // Its schedule isn't taken from the role: the phone says that left empty, the bot works
        // when it's messaged. What it does when it runs is kept for when one is set.
        if let Some(r) = role {
            if routine.is_empty() {
                routine = r.routine.to_string();
            }
        }
        let schedule = match schedule.is_empty() {
            true => None,
            false => Some(Schedule::parse(&schedule).map_err(bad)?),
        };
        let pal = req.pal.or(role.map(|r| r.pal));
        let new = NewTrekBot {
            name: req.name,
            role: match role {
                Some(r) if req.role.trim().is_empty() && r.key != "own" => r.title().into(),
                _ => req.role,
            },
            instructions,
            agent: req
                .agent
                .filter(|a| !a.trim().is_empty())
                .map(|a| AgentId::from_key(&a)),
            model: None,
            effort: None,
            schedule,
            routine,
            // A phone sends a kind's suggestion even without a user choice, and says when it's one;
            // another bot may have been given it since the phone was told.
            avatar: pal.map(|n| {
                if !req.picked && role.is_some() {
                    Avatar::available(&self.bots.bots, n)
                } else {
                    Avatar::pal(n)
                }
            }),
            project,
            worktree: role.is_some_and(|r| r.uses == bots::Uses::Project),
            access: given.access,
            career: role.is_some_and(|r| r.uses == bots::Uses::Career),
        };
        let id = self.bot_add_trek(new, cx).map_err(bad)?;
        if role.is_some_and(|r| r.uses == bots::Uses::Mail) {
            self.bot_starts_on_mail(&id, &req.people, &req.about, cx);
        }
        Ok(self.remote_bots(cx))
    }

    // ---------- Connections ----------

    pub(crate) fn remote_connections(&mut self, cx: &mut Context<Self>) -> tr::ConnectionsList {
        self.find_out_accounts(cx);
        // As the page does: each server that's on and not known yet is checked, so its row says
        // what the check finds rather than that nobody asked.
        let unchecked: Vec<String> = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .filter(|s| {
                s.enabled
                    && !self.mcp_checks.contains_key(&s.name)
                    && !self.mcp_sign_ins.contains_key(&s.name)
            })
            .map(|s| s.name.clone())
            .collect();
        for name in &unchecked {
            self.check_mcp_server(name, cx);
        }
        self.remote_connections_known()
    }

    /// The connections as Trek knows them now, with nothing checked for it.
    pub(crate) fn remote_connections_known(&self) -> tr::ConnectionsList {
        use crate::settings_view::mcp_servers::{NextStep, next_step, server_status};
        let servers = self
            .settings
            .tools
            .mcp_servers
            .iter()
            .map(|m| {
                let check = self.mcp_checks.get(&m.name);
                let sign_in = self.mcp_sign_ins.get(&m.name);
                let (_, words, detail) = server_status(m, check, sign_in);
                let entry = mcp_catalog::of(m);
                let token = matches!(entry.map(|e| e.access), Some(Access::Token { .. }));
                let state = match (sign_in, check) {
                    (Some(McpSignIn::Failed(_)), _) => tr::ConnectionState::Error,
                    (Some(_), _) => tr::ConnectionState::SigningIn,
                    (None, Some(McpCheck::Checking(_))) => tr::ConnectionState::Checking,
                    (None, Some(McpCheck::Works(_))) if m.enabled => tr::ConnectionState::Connected,
                    (None, Some(McpCheck::Works(_))) => tr::ConnectionState::Off,
                    (None, Some(McpCheck::NeedsSignIn(_))) if token && !m.signed_in => {
                        tr::ConnectionState::NeedsKey
                    }
                    (None, Some(McpCheck::NeedsSignIn(_))) => tr::ConnectionState::NeedsSignIn,
                    (None, Some(McpCheck::Failed(_))) => tr::ConnectionState::Error,
                    (None, None) if m.enabled => tr::ConnectionState::Checking,
                    (None, None) => tr::ConnectionState::Off,
                };
                let next = match next_step(m, check, sign_in) {
                    NextStep::Nothing => tr::ConnectionStep::None,
                    NextStep::SignIn => tr::ConnectionStep::SignIn,
                    NextStep::Cancel => tr::ConnectionStep::Cancel,
                    NextStep::SignOut => tr::ConnectionStep::SignOut,
                    NextStep::AddToken { from } => tr::ConnectionStep::AddKey {
                        from: from.to_string(),
                    },
                };
                let step = sign_in.and_then(sign_in_step);
                tr::ConnectionRow {
                    name: m.name.clone(),
                    entry: entry.map(|e| e.id.to_string()),
                    title: entry.map_or_else(|| m.name.clone(), |e| e.name.to_string()),
                    summary: m.summary(),
                    remote: m.is_http(),
                    on: m.enabled,
                    state,
                    words: words.into(),
                    detail: detail.map(String::from),
                    next,
                    sign_in: step,
                    logo: entry.and_then(|e| logo_hash(e.id)),
                    // As the Mac's row does: once the first one is signed in to.
                    another: (entry.filter(|e| m.signed_in && e.takes_accounts()))
                        .and_then(Family::of_entry)
                        .map(|f| f.id().to_string()),
                }
            })
            .collect();
        let groups = (self.connection_rows().into_iter())
            .filter_map(|row| match row {
                mcp_accounts::Row::Group(group) => Some(self.remote_connection_group(&group)),
                mcp_accounts::Row::One(_) => None,
            })
            .collect();
        tr::ConnectionsList { servers, groups }
    }

    /// A family of connections by account, as the Mac's page shows it.
    fn remote_connection_group(&self, group: &mcp_accounts::Group) -> tr::ConnectionGroup {
        let family = group.family;
        let adding = (self.new_account_sign_ins(family).into_iter())
            .filter_map(|(key, _)| {
                let at = self.mcp_sign_ins.get(&key)?;
                let (_, words, _, _) = sign_in_words(at);
                Some(tr::ConnectionAdding {
                    words: words.into(),
                    failed: matches!(at, McpSignIn::Failed(_)),
                    sign_in: sign_in_step(at),
                    other_client: self.remote_other_client(&key),
                    key,
                })
            })
            .collect();
        tr::ConnectionGroup {
            id: family.id().to_string(),
            name: family.name().to_string(),
            logo: logo_hash(family.id()),
            accounts: (group.accounts.iter())
                .map(|a| self.remote_connection_account(family, a))
                .collect(),
            adding,
            finding: family.setup().is_some() && self.finding_accounts(),
            can_add: self.can_sign_in_to(family),
        }
    }

    /// What starting sign-in `key` over as the other client is called, as the Mac's row has it.
    fn remote_other_client(&self, key: &str) -> Option<String> {
        self.other_client(key)
            .map(|own| other_client_label(own).into())
    }

    fn remote_connection_account(
        &self,
        family: Family,
        account: &mcp_accounts::Account,
    ) -> tr::ConnectionAccount {
        let servers = &self.settings.tools.mcp_servers;
        let sign_in = self.account_sign_in(account);
        let status = account_status(
            family,
            account,
            servers,
            |n| self.mcp_checks.get(n).cloned(),
            sign_in.as_ref().map(|(_, s)| s),
        );
        let on: Vec<&str> = (servers.iter())
            .filter(|s| s.enabled && account.has(&s.name))
            .map(|s| s.name.as_str())
            .collect();
        let checking = on
            .iter()
            .any(|n| matches!(self.mcp_checks.get(*n), None | Some(McpCheck::Checking(_))));
        let calm = match (on.is_empty(), checking) {
            (true, _) => tr::ConnectionState::Off,
            (false, true) => tr::ConnectionState::Checking,
            (false, false) => tr::ConnectionState::Connected,
        };
        let (state, words, next) = match status {
            None => (calm, String::new(), tr::ConnectionStep::None),
            Some((tone, words, _, fix)) => {
                let next = match fix {
                    Fix::Nothing => tr::ConnectionStep::None,
                    Fix::SignIn(_) | Fix::SignInTo(_) | Fix::AskAgain(_) | Fix::Retry => {
                        tr::ConnectionStep::SignIn
                    }
                    Fix::Wait { .. } => tr::ConnectionStep::Cancel,
                };
                let state = match (tone, &next) {
                    (_, tr::ConnectionStep::Cancel) => tr::ConnectionState::SigningIn,
                    (Tone::NeedsYou, _) => tr::ConnectionState::NeedsSignIn,
                    (Tone::Bad, _) => tr::ConnectionState::Error,
                    (Tone::Good | Tone::Quiet, _) => calm,
                };
                (state, String::from(words), next)
            }
        };
        let apps = match family.has_apps() {
            // One app: its switch is the account's.
            false => vec![],
            true => (account.apps.iter())
                .map(|a| {
                    let refused = a.state == AppState::Refused;
                    tr::ConnectionApp {
                        entry: a.entry.id.to_string(),
                        title: mcp_accounts::short_name(a.entry).to_string(),
                        logo: logo_hash(a.entry.id),
                        on: a.state == AppState::On,
                        words: match refused {
                            true => trek_i18n::said!("mcp-unticked-app").into(),
                            false => (a.lead().filter(|_| a.state == AppState::On))
                                .and_then(|n| {
                                    let m = servers.iter().find(|s| s.name == n)?;
                                    match self.mcp_checks.get(n)? {
                                        McpCheck::Works(tools) => {
                                            Some(tools_words(m, tools).into())
                                        }
                                        _ => None,
                                    }
                                })
                                .unwrap_or_default(),
                        },
                        refused,
                    }
                })
                .collect(),
        };
        tr::ConnectionAccount {
            name: account.lead().to_string(),
            title: account.label(),
            on: account.on(),
            state,
            words,
            next,
            sign_in: sign_in.as_ref().and_then(|(_, s)| sign_in_step(s)),
            other_client: (sign_in.as_ref()).and_then(|(k, _)| self.remote_other_client(k)),
            key: sign_in.map(|(k, _)| k),
            apps,
            connections: account.connections.clone(),
        }
    }

    pub(super) fn remote_connection_catalog(&self) -> tr::ConnectionCatalog {
        let servers = &self.settings.tools.mcp_servers;
        let entries = mcp_catalog::ENTRIES
            .iter()
            .map(|e| tr::CatalogEntry {
                id: e.id.to_string(),
                name: e.name.to_string(),
                about: e.about().to_string(),
                category: category_key(e.category),
                url: e.url.to_string(),
                note: e.note().map(|n| n.to_string()),
                docs: e.docs.to_string(),
                access: match e.access {
                    Access::SignIn => tr::CatalogAccess::SignIn,
                    Access::Open => tr::CatalogAccess::Open,
                    Access::Token { from } => tr::CatalogAccess::Token {
                        from: from.to_string(),
                    },
                    Access::OwnClient { setup, .. } => tr::CatalogAccess::OwnClient {
                        vendor: setup.vendor.to_string(),
                        vendor_name: setup.name.to_string(),
                        console: setup.console.to_string(),
                        steps: setup.steps.iter().map(|s| s.to_string()).collect(),
                        otherwise: setup.otherwise.to_string(),
                        // Trek's own client counts: the phone then adds and signs in at once.
                        has_client: self.settings.tools.sign_in_client(setup).is_some(),
                    },
                    Access::DeviceCode => tr::CatalogAccess::DeviceCode,
                    Access::Cli { login } => tr::CatalogAccess::Cli {
                        login: login.to_string(),
                    },
                    // In the words every iPhone app already has: "It uses the sign-in of Google
                    // in your browser on …".
                    Access::Browser { account } => tr::CatalogAccess::Cli {
                        login: format!("{account} in your browser"),
                    },
                },
                asks: e
                    .asks
                    .iter()
                    .map(|a| tr::CatalogAsk {
                        label: a.label().to_string(),
                        hint: a.hint.to_string(),
                        secret: a.secret,
                        optional: a.optional,
                    })
                    .collect(),
                added: e.added(servers),
                runtime: e.runtime().map(|r| r.name.to_string()),
                logo: logo_hash(e.id),
                group: (Family::of_entry(e).filter(|f| f.setup().is_some()))
                    .map(|f| f.id().to_string()),
            })
            .collect();
        tr::ConnectionCatalog {
            categories: Category::ALL
                .into_iter()
                .filter(|c| c.entries().next().is_some())
                .map(|c| tr::CatalogCategory {
                    key: category_key(c),
                    name: c.name().to_string(),
                })
                .collect(),
            entries,
            featured: mcp_catalog::FEATURED
                .iter()
                .map(|s| s.to_string())
                .collect(),
        }
    }

    /// What a phone (or Muse) asks of a connection, answered with the connections after it. New
    /// values are answered for once they're kept: the phone says "Saved" at that.
    pub(super) fn remote_connection_action(
        &mut self,
        req: tr::ConnectionActionRequest,
        reply: tr::Reply<tr::ConnectionsList>,
        cx: &mut Context<Self>,
    ) {
        let saved = match self.start_connection_action(req, &mut None, cx) {
            Ok(Some(saved)) => saved,
            Ok(None) => {
                let _ = reply.send(Ok(self.remote_connections(cx)));
                return;
            }
            Err(e) => {
                let _ = reply.send(Err(e));
                return;
            }
        };
        let task = cx.spawn(async move |this, cx| {
            let after = match saved.await {
                Ok(()) => this.update(cx, |this, cx| this.remote_connections(cx)),
                Err(e) => Err(anyhow::anyhow!("Not saved: {e}.")),
            };
            let _ = reply.send(after.map_err(bad));
        });
        self.keep(task);
    }

    /// Do `ask` for a phone that opens the sign-in's page itself, and give it the page.
    pub(crate) fn start_phone_sign_in(
        &mut self,
        ask: tr::ConnectionActionRequest,
        reply: tr::Reply<tr::PhoneSignIn>,
        cx: &mut Context<Self>,
    ) {
        let mut waits = Some(reply);
        let mut did = Ok(None);
        let began = self.sign_in_started_by(cx, |this, cx| {
            did = this.start_connection_action(ask, &mut waits, cx);
        });
        // Taken by what saves something first, which answers when its sign-in begins.
        let Some(reply) = waits else {
            return;
        };
        match did {
            Ok(_) => self.page_for_phone(Ok(began), reply, cx),
            Err(e) => {
                let _ = reply.send(Err(e));
            }
        }
    }

    /// Do it, or start to: what's returned is what there is to wait for. `phone` waits for the
    /// page of the sign-in that follows; what only starts one once something is saved takes it.
    fn start_connection_action(
        &mut self,
        req: tr::ConnectionActionRequest,
        phone: &mut Option<tr::Reply<tr::PhoneSignIn>>,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<Option<Task<anyhow::Result<()>>>> {
        use tr::ConnectionActionRequest as A;
        let there =
            |ws: &Self, name: &str| ws.settings.tools.mcp_servers.iter().any(|s| s.name == name);
        let gone = || tr::HostError::not_found("That connection isn't there any more.");
        match req {
            A::Add { entry_id, values } => {
                let entry = mcp_catalog::by_id(&entry_id)
                    .ok_or_else(|| tr::HostError::not_found("Trek doesn't list that one."))?;
                if entry.added(&self.mcp_servers_and_saving()) {
                    return Err(tr::HostError::conflict(format!(
                        "{} is added already.",
                        entry.name
                    )));
                }
                let values: Vec<String> = values
                    .iter()
                    .map(|v| v.expose().trim().to_string())
                    .collect();
                if let Some(ask) = entry
                    .asks
                    .iter()
                    .enumerate()
                    .find(|(i, a)| !a.optional && values.get(*i).is_none_or(String::is_empty))
                    .map(|(_, a)| a)
                {
                    return Err(bad(format!("Fill in {} first.", ask.label())));
                }
                if values.iter().any(|v| !v.is_empty()) {
                    let phone = phone.take();
                    self.add_listed_mcp_server_with(entry, values, cx, |this, began, cx| {
                        if let Some(reply) = phone {
                            this.page_for_phone(began, reply, cx);
                        }
                    });
                } else {
                    self.add_listed_mcp_server(entry, cx);
                }
            }
            A::Remove { name } => {
                if !there(self, &name) {
                    return Err(gone());
                }
                self.remove_mcp_server(&name, cx);
            }
            A::SetOn { name, on } => {
                if !there(self, &name) {
                    return Err(gone());
                }
                self.set_mcp_enabled(&name, on, cx);
            }
            A::SignIn { name } => {
                if !there(self, &name) {
                    return Err(gone());
                }
                self.sign_in_mcp_server_from_phone(&name, cx);
            }
            A::CancelSignIn { name } => self.cancel_mcp_sign_in(&name, cx),
            A::SignOut { name } => {
                if !there(self, &name) {
                    return Err(gone());
                }
                self.sign_out_mcp_server(&name, cx);
            }
            A::Check { name } => {
                if !there(self, &name) {
                    return Err(gone());
                }
                self.check_mcp_server(&name, cx);
            }
            A::SetClient {
                vendor,
                entry_id,
                client_id,
                client_secret,
            } => {
                let entry = mcp_catalog::by_id(&entry_id)
                    .ok_or_else(|| tr::HostError::not_found("Trek doesn't list that one."))?;
                let Access::OwnClient { setup, .. } = entry.access else {
                    return Err(bad(format!(
                        "{} signs in without a client of yours.",
                        entry.name
                    )));
                };
                if setup.vendor != vendor {
                    return Err(bad(format!(
                        "{} signs in with a {} client.",
                        entry.name, setup.name
                    )));
                }
                if client_id.trim().is_empty() {
                    return Err(bad("Paste the client's ID first."));
                }
                let phone = phone.take();
                let secret = client_secret.expose();
                self.save_oauth_client(
                    setup.vendor,
                    &client_id,
                    secret,
                    entry,
                    cx,
                    |this, began, cx| {
                        if let Some(reply) = phone {
                            this.page_for_phone(began, reply, cx);
                        }
                    },
                );
            }
            A::SetValues { name, values } => {
                if !there(self, &name) {
                    return Err(gone());
                }
                let values = values
                    .iter()
                    .map(|v| v.expose().trim().to_string())
                    .collect();
                return Ok(Some(self.set_listed_mcp_values(&name, values, cx)));
            }
            A::AddAccount { group, apps } => {
                let family = Family::by_id(&group)
                    .ok_or_else(|| tr::HostError::not_found("Trek doesn't list that one."))?;
                let all = family.apps();
                let apps: Vec<_> = (apps.iter())
                    .map(|id| {
                        (all.iter().copied().find(|e| e.id == id))
                            .ok_or_else(|| bad(format!("{} has no such app.", family.name())))
                    })
                    .collect::<Result<_, _>>()?;
                if !self.can_sign_in_to(family) {
                    return Err(bad(format!("Add your {} client first.", family.name())));
                }
                self.add_connected_account(family, &apps, cx);
            }
            A::RetryAccount { key } => {
                if !self.mcp_asks.contains_key(&key) {
                    return Err(tr::HostError::not_found("That sign-in is over."));
                }
                self.retry_account_sign_in(&key, None, cx);
            }
            A::OtherClient { key } => {
                if !self.mcp_asks.contains_key(&key) {
                    return Err(tr::HostError::not_found("That sign-in is over."));
                }
                if self.other_client(&key).is_none() {
                    return Err(bad("There's no other client to sign in as."));
                }
                self.sign_in_as_other_client(&key, None, cx);
            }
            A::CancelAccount { key } => self.cancel_account_sign_in(&key, cx),
            A::AccountOn { name, on } => {
                self.account_of(&name).ok_or_else(gone)?;
                self.set_account_on(&name, on, cx);
            }
            A::AppOn { name, entry_id, on } => {
                let (_, account) = self.account_of(&name).ok_or_else(gone)?;
                let entry = (account.apps.iter().map(|a| a.entry))
                    .find(|e| e.id == entry_id)
                    .ok_or_else(|| tr::HostError::not_found("Trek doesn't list that one."))?;
                self.set_account_app(&name, entry, on, cx);
            }
            A::AccountSignIn { name } => {
                let (family, account) = self.account_of(&name).ok_or_else(gone)?;
                match self.account_sign_in(&account) {
                    Some((_, at)) if at.busy() => {}
                    // What failed is what's tried again.
                    Some((key, _)) if self.mcp_asks.contains_key(&key) => {
                        self.retry_account_sign_in(&key, None, cx)
                    }
                    _ if family.setup().is_some() => {
                        let refused: Vec<_> = account.refused().map(|a| a.entry).collect();
                        self.sign_in_connected_account(&name, &refused, cx);
                    }
                    // Each of these signs in itself: the one that needs it.
                    _ => {
                        let needs = (account.connections.iter())
                            .find(|c| {
                                matches!(self.mcp_checks.get(*c), Some(McpCheck::NeedsSignIn(_)))
                            })
                            .cloned()
                            .unwrap_or(name);
                        self.sign_in_mcp_server_from_phone(&needs, cx);
                    }
                }
            }
            A::CheckAccount { name } => {
                self.account_of(&name).ok_or_else(gone)?;
                self.check_account(&name, cx);
            }
            A::RemoveAccount { name } => {
                self.account_of(&name).ok_or_else(gone)?;
                self.remove_connected_account(&name, cx);
            }
        }
        Ok(None)
    }

    /// `icon {integration}`, `{pal}` or `{bot}`: a listed server's logo, a character, a bot's
    /// picture; `None` when the request names none of them.
    pub(super) fn remote_integration_icon(
        &self,
        req: &tr::IconRequest,
    ) -> Option<tr::HostResult<Picture>> {
        if let Some(id) = &req.integration {
            return Some((|| {
                let path = crate::settings_view::marketplace::logo_path(id)
                    .ok_or_else(|| tr::HostError::not_found("No logo for that"))?;
                let bytes = crate::assets::Assets
                    .load(&path)
                    .ok()
                    .flatten()
                    .ok_or_else(|| tr::HostError::not_found("No logo for that"))?;
                Ok(Picture::File(
                    format!("integration:{id}"),
                    bytes.into_owned(),
                    path.ends_with(".svg"),
                ))
            })());
        }
        if let Some(n) = req.pal {
            return Some(Ok(Picture::Character(Character::of(
                n.clamp(1, bots::PALS),
            ))));
        }
        let id = req.bot.as_ref()?;
        let Some(bot) = self.bot(id) else {
            return Some(Err(tr::HostError::not_found(
                "That bot isn't here any more.",
            )));
        };
        Some(match bot.avatar() {
            Avatar::Pal(n) => Ok(Picture::Character(Character::of(n))),
            Avatar::Image(path) => std::fs::read(&path)
                .map(|bytes| {
                    let svg = path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                    Picture::File(format!("file:{}", path.display()), bytes, svg)
                })
                .map_err(|_| tr::HostError::not_found("Its picture isn't there any more.")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_keys_are_bots_json_names_and_round_trip() {
        for p in Platform::ALL {
            let key = platform_key(p);
            assert!(!key.is_empty(), "{p:?}");
            assert_eq!(platform_of(&key), Some(p), "{key}");
        }
        assert_eq!(platform_key(Platform::GrokBot), "grok-bot");
        assert_eq!(platform_key(Platform::MausBot), "mausbot");
    }

    #[test]
    fn category_keys_are_distinct() {
        let keys: std::collections::HashSet<String> =
            Category::ALL.into_iter().map(category_key).collect();
        assert_eq!(keys.len(), Category::ALL.len());
    }

    #[test]
    fn stale_checks_are_dropped() {
        let id = "test-check".to_string();
        checks(|all| {
            all.insert(
                id.clone(),
                Check {
                    platform: Platform::Openai,
                    secret: "x".repeat(8),
                    endpoint: None,
                    at: Instant::now() - CHECK_LIFE - Duration::from_secs(1),
                    code: None,
                    account: None,
                    error: None,
                },
            )
        });
        assert!(
            !checks(|all| all.contains_key(&id)),
            "a stale check is dropped"
        );
    }
}
