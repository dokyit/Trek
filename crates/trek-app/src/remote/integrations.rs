//! Bots and Connections from a phone (features `bots` and `connections`): what sidebar › Bots and
//! Settings › Connections show and do, through the same workspace calls the pages make, so a row
//! says on the phone what it says here.
//!
//! What the phone types for a credential arrives once and goes where the page would put it: a
//! bot's key into the keychain (`bots::save_secret`), a server's into the Keychain by
//! `McpServerConfig::stash_secrets`, an OAuth client's secret by `save_oauth_client`. A bot's
//! credential is checked first and held here, in memory only, under the check's id until the bot
//! is added or [`CHECK_LIFE`] passes; MausBot's session is made and kept here and never sent.
//!
//! Sign-ins: a code to enter (Microsoft's) is left for the phone to show and open; a browser
//! sign-in opens in this computer's browser, since its page comes back to this computer.

use crate::workspace::bots::NewTrekBot;
use crate::workspace::{McpCheck, McpSignIn, Workspace};
use gpui_kit::{AssetSource as _, Context};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use trek_core::AgentId;
use trek_core::bots::{self, Avatar, Control, Platform, ROLES, Schedule, Status};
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

/// The hash a phone keeps one of Trek's characters by.
fn pal_hash(n: u8) -> String {
    super::icons::hash_of(&format!("pal:{n}"))
}

fn avatar_hash(a: &Avatar) -> String {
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

/// The check `id` as the phone sees it.
fn wire_check(id: &str, c: &Check, ws: &Workspace) -> tr::BotCheck {
    tr::BotCheck {
        check_id: id.to_string(),
        code: c.code.clone(),
        account: c.account.as_ref().map(|a| tr::BotAccount {
            name: a.name.clone(),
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
            note: a.note.clone(),
            models: a.models.clone(),
        }),
        error: c.error.clone(),
    }
}

fn bad(e: impl std::fmt::Display) -> tr::HostError {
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
                        format!(
                            "Needs its {}",
                            b.platform
                                .credential()
                                .unwrap_or("credential")
                                .to_lowercase()
                        ),
                    )
                } else if let Some(words) = conflict.clone() {
                    (tr::BotState::Error, words)
                } else if let Some(e) = self.bots.errors.get(&b.id) {
                    (tr::BotState::Error, e.clone())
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
                }
            })
            .collect();
        let platforms = Platform::ALL
            .into_iter()
            .map(|p| tr::BotPlatform {
                key: platform_key(p),
                name: p.label().to_string(),
                blurb: p.blurb().to_string(),
                credential: p
                    .credential()
                    .filter(|_| p != Platform::MausBot)
                    .map(str::to_string),
                credential_page: p.credential_page().map(str::to_string),
                credential_optional: p == Platform::Custom,
                endpoint: p.endpoint().map(str::to_string),
                signs_in: p == Platform::MausBot,
                picks_model: p.capabilities().edit_model.yes(),
                remote_id: (p == Platform::GrokBot)
                    .then(|| "Bot ID (for Open in Grok Bot)".to_string()),
                names_bot: p != Platform::MausBot,
            })
            .collect();
        let roles = ROLES
            .iter()
            .map(|r| tr::BotRole {
                key: r.key.to_string(),
                title: r.title.to_string(),
                blurb: r.blurb.to_string(),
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
            | tr::BotActionRequest::TakeOver { bot_id } => bot_id.clone(),
        };
        let Some(bot) = self.bot(&id).cloned() else {
            return Err(tr::HostError::not_found("That bot isn't here any more."));
        };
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
        let Some(platform) = platform_of(&req.platform).filter(|p| *p != Platform::Trek) else {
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
            let what = platform.credential().unwrap_or("credential");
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
        // A Study partner starts from its guide and the study folder, with its daily nudge, as
        // New bot fills them in; what the phone wrote instead wins.
        if role.is_some_and(|r| r.key == bots::partner::KEY) {
            let t = crate::study_partner::template()
                .map_err(|e| bad(format!("Couldn't set up the study folder: {e}")))?;
            if instructions.is_empty() {
                instructions = t.instructions;
            }
            if schedule.is_empty() {
                schedule = t.schedule;
            }
            if routine.is_empty() {
                routine = t.routine;
            }
            project = Some(t.folder);
        }
        let schedule = match schedule.is_empty() {
            true => None,
            false => Some(Schedule::parse(&schedule).map_err(bad)?),
        };
        let pal = req.pal.or(role.map(|r| r.pal));
        let new = NewTrekBot {
            name: req.name,
            role: match role {
                Some(r) if req.role.trim().is_empty() && r.key != "own" => r.title.to_string(),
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
            avatar: pal.map(Avatar::pal),
            project,
            access: None,
        };
        self.bot_add_trek(new, cx).map_err(bad)?;
        Ok(self.remote_bots(cx))
    }

    // ---------- Connections ----------

    pub(super) fn remote_connections(&mut self, cx: &mut Context<Self>) -> tr::ConnectionsList {
        use crate::settings_view::mcp_servers::{NextStep, next_step, server_status};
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
                let step = match sign_in {
                    Some(McpSignIn::Waiting { url, .. }) => Some(tr::SignInStep {
                        url: url.clone(),
                        code: None,
                    }),
                    Some(McpSignIn::Code { url, code, .. }) => Some(tr::SignInStep {
                        url: url.clone(),
                        code: Some(code.clone()),
                    }),
                    _ => None,
                };
                tr::ConnectionRow {
                    name: m.name.clone(),
                    entry: entry.map(|e| e.id.to_string()),
                    title: entry.map_or_else(|| m.name.clone(), |e| e.name.to_string()),
                    summary: m.summary(),
                    remote: m.is_http(),
                    on: m.enabled,
                    state,
                    words,
                    detail,
                    next,
                    sign_in: step,
                    logo: entry.and_then(|e| logo_hash(e.id)),
                }
            })
            .collect();
        tr::ConnectionsList { servers }
    }

    pub(super) fn remote_connection_catalog(&self) -> tr::ConnectionCatalog {
        let servers = &self.settings.tools.mcp_servers;
        let entries = mcp_catalog::ENTRIES
            .iter()
            .map(|e| tr::CatalogEntry {
                id: e.id.to_string(),
                name: e.name.to_string(),
                about: e.about.to_string(),
                category: category_key(e.category),
                url: e.url.to_string(),
                note: e.note.map(str::to_string),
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
                },
                asks: e
                    .asks
                    .iter()
                    .map(|a| tr::CatalogAsk {
                        label: a.label.to_string(),
                        hint: a.hint.to_string(),
                        secret: a.secret,
                        optional: a.optional,
                    })
                    .collect(),
                added: e.added(servers),
                runtime: e.runtime().map(|r| r.name.to_string()),
                logo: logo_hash(e.id),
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

    pub(super) fn remote_connection_action(
        &mut self,
        req: tr::ConnectionActionRequest,
        cx: &mut Context<Self>,
    ) -> tr::HostResult<tr::ConnectionsList> {
        use tr::ConnectionActionRequest as A;
        let there =
            |ws: &Self, name: &str| ws.settings.tools.mcp_servers.iter().any(|s| s.name == name);
        let gone = || tr::HostError::not_found("That connection isn't there any more.");
        match req {
            A::Add { entry_id, values } => {
                let entry = mcp_catalog::by_id(&entry_id)
                    .ok_or_else(|| tr::HostError::not_found("Trek doesn't list that one."))?;
                if entry.added(&self.settings.tools.mcp_servers) {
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
                    return Err(bad(format!("Fill in {} first.", ask.label)));
                }
                if values.iter().any(|v| !v.is_empty()) {
                    self.add_listed_mcp_server_with(entry, values, cx);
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
                self.save_oauth_client(setup.vendor, &client_id, client_secret.expose(), entry, cx);
            }
            A::SetValues { name, values } => {
                if !there(self, &name) {
                    return Err(gone());
                }
                let values = values
                    .iter()
                    .map(|v| v.expose().trim().to_string())
                    .collect();
                self.set_listed_mcp_values(&name, values, cx)
                    .map_err(|e| bad(format!("Not saved: {e}")))?;
            }
        }
        Ok(self.remote_connections(cx))
    }

    /// `icon {integration}`, `{pal}` or `{bot}`: a listed server's logo, a character, a bot's
    /// picture; `None` when the request names none of them.
    pub(super) fn remote_integration_icon(
        &self,
        req: &tr::IconRequest,
    ) -> Option<tr::HostResult<(String, Vec<u8>, bool)>> {
        let pal = |n: u8| -> tr::HostResult<(String, Vec<u8>, bool)> {
            let n = n.clamp(1, bots::PALS);
            let bytes = crate::assets::Assets
                .load(&format!("bots/pal-{n}-128.png"))
                .ok()
                .flatten()
                .ok_or_else(|| tr::HostError::not_found("No such character"))?;
            Ok((format!("pal:{n}"), bytes.into_owned(), false))
        };
        if let Some(id) = &req.integration {
            return Some((|| {
                let path = crate::settings_view::marketplace::logo_path(id)
                    .ok_or_else(|| tr::HostError::not_found("No logo for that"))?;
                let bytes = crate::assets::Assets
                    .load(&path)
                    .ok()
                    .flatten()
                    .ok_or_else(|| tr::HostError::not_found("No logo for that"))?;
                Ok((
                    format!("integration:{id}"),
                    bytes.into_owned(),
                    path.ends_with(".svg"),
                ))
            })());
        }
        if let Some(n) = req.pal {
            return Some(pal(n));
        }
        let id = req.bot.as_ref()?;
        let Some(bot) = self.bot(id) else {
            return Some(Err(tr::HostError::not_found(
                "That bot isn't here any more.",
            )));
        };
        Some(match bot.avatar() {
            Avatar::Pal(n) => pal(n),
            Avatar::Image(path) => std::fs::read(&path)
                .map(|bytes| {
                    let svg = path
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
                    (format!("file:{}", path.display()), bytes, svg)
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
