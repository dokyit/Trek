//! Each of Trek's own bots runs with access of its own (`trek_core::bots::access`): its own
//! level, only the connections in its list, and rules for its threads alone. This is the
//! workspace's part:
//!
//! - which thread is a bot's ([`Workspace::thread_bot`]): its own conversations, its part in
//!   a group, a chat app's thread it answers;
//! - its sessions ([`Workspace::session_mcp`] with the bot's access): Trek's own tools it was
//!   given, its transcript tools without sub-agents, and the owner's connections it was given,
//!   every one through Trek (a remote one through `trek-mcp remote`, a command through
//!   `trek-mcp filter --guard`); the agent's own servers are left out (`SessionConfig::only_given_servers`);
//! - every call a bot makes to one of the owner's connections ([`Workspace::bot_ruling`]):
//!   reads and changes go ahead; sending, submitting, deleting, spending and sharing wait on the
//!   owner's card every time, never for the session nor answered by a level; a tool Trek can't
//!   read is blocked, and so is handing in school work (`trek_core::staff`);
//! - bots made before this are moved to the safe set once, with a line in each one's Activity
//!   saying what changed ([`Workspace::bots_move_to_own_access`]).

use super::Workspace;
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use trek_agents::Decision;
use trek_core::bots::Platform;
use trek_core::bots::access::{self, Access, Conn};
use trek_core::staff::{self, Class};

/// How long a bot's card waits for the owner before the call is given up.
pub(super) const ASK_WAIT: Duration = Duration::from_secs(15 * 60);

/// How long an agent may wait on one call of a bot's connection: the card, then the call.
pub(super) const TOOL_TIMEOUT_SECS: u64 = 20 * 60;

/// What the card says about why it asks every time.
pub const EVERY_CALL_REASON: &str =
    "Bots ask you every time before they send, submit, delete, spend or share";

/// Whether the card `request_id` sends something in the owner's name, so it's answered in Trek
/// on the Mac or phone only, never from a bot's chat (docs/bot-staff-plan.md, D4).
pub fn answered_on_mac_or_phone_only(request_id: &str) -> bool {
    super::browser_use::mac_and_phone_only(request_id)
}

/// The bot a thread is working for.
#[derive(Debug, Clone, PartialEq)]
pub struct BotOfThread {
    pub id: String,
    pub name: String,
    pub access: Access,
}

/// What Trek says to one of a bot's calls to a connection.
#[derive(Debug, Clone, PartialEq)]
pub enum BotRuling {
    /// It goes ahead, at the bot's level.
    Pass,
    /// It waits on the owner's card: title and detail.
    Ask {
        kind: staff::Outward,
        title: String,
        detail: String,
    },
    /// No: why, for the agent.
    Refuse(String),
}

/// The most of a call's arguments a bot's card shows: one longer isn't asked about.
const CARD_SHOWN: usize = 6000;

/// What a bot's call too long for its card is refused with.
pub const TOO_LONG: &str = "That call is too long for the owner's approval card to show whole, and they can't allow what they can't read, so nothing was done. Send less at once (a shorter body, fewer people).";

/// Arguments that say whom a call reaches: the card shows them first.
const WHOM: &[&str] = &[
    "to",
    "cc",
    "bcc",
    "recipient",
    "recipients",
    "attendees",
    "attendee",
    "invitees",
    "guests",
    "participants",
    "channel",
    "channel_id",
    "channels",
    "chat_id",
    "email",
    "emails",
    "email_addresses",
    "phone",
    "phone_number",
    "user",
    "users",
    "user_id",
    "reply_to",
    "from",
    "subject",
    "title",
];

/// A connection's call as the card shows it: where, what, and every argument (whom it reaches
/// first, then the subject and the whole body), so the owner says yes to exactly that. `None`:
/// it's too long for the card to show whole.
pub fn card_detail(server: &str, tool: &str, arguments: &Value) -> Option<String> {
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap_or_default();
    let args = match arguments.as_object() {
        Some(map) => {
            let whom = |k: &str| WHOM.contains(&k.to_ascii_lowercase().as_str());
            let mut first: Vec<String> = map
                .iter()
                .filter(|(k, _)| whom(k))
                .map(|(k, v)| format!("{k}: {}", pretty(v)))
                .collect();
            let rest: serde_json::Map<String, Value> = map
                .iter()
                .filter(|(k, _)| !whom(k))
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            if !rest.is_empty() {
                first.push(pretty(&Value::Object(rest)));
            }
            first.join("\n")
        }
        None => pretty(arguments),
    };
    let args = trek_core::approval_text::shown(&args);
    if args.chars().count() > CARD_SHOWN {
        return None;
    }
    Some(format!(
        "{} › {tool}\n{EVERY_CALL_REASON}.\n\n{args}",
        access::shown_name(server)
    ))
}

/// A connection a bot can be given, as its settings show it.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    /// Its server name.
    pub name: String,
    /// What the owner sees.
    pub shown: String,
    /// One of Trek's own tools.
    pub trek: bool,
    /// Its kind, a listed integration's id and name (`gmail`, "Gmail"): accounts of one kind are
    /// shown together, and can be given all at once.
    pub kind: Option<(&'static str, &'static str)>,
    /// Who it's signed in as, where the sign-in said.
    pub account: Option<String>,
}

/// Trek's ruling on `bot`'s call of `tool` on connection `server` (the owner's, by the name a
/// session gives it).
pub fn ruling(bot: &BotOfThread, conn: Conn, tool: &str, arguments: &Value) -> BotRuling {
    let server = conn.name;
    if !bot.access.has(conn) {
        return BotRuling::Refuse(format!(
            "{} wasn't given {}. The owner can give it in the bot's settings › Access.",
            bot.name,
            access::shown_name(server)
        ));
    }
    match staff::classify(server, tool, arguments) {
        Class::Read | Class::Change => BotRuling::Pass,
        Class::Ask(kind) => match card_detail(server, tool, arguments) {
            Some(detail) => BotRuling::Ask {
                kind,
                title: format!("{} wants to {}", bot.name, kind.doing()),
                detail,
            },
            None => BotRuling::Refuse(TOO_LONG.to_string()),
        },
        Class::Refuse(why) => BotRuling::Refuse(why.to_string()),
        Class::Unknown => BotRuling::Refuse(staff::unknown_words(tool)),
    }
}

impl Workspace {
    /// The Trek bot thread `thread` works for: one of its own conversations (its chat, a run of
    /// its routine, a chat app's), or its part in a group.
    pub fn thread_bot(&self, thread: &str) -> Option<BotOfThread> {
        let b = self.bot(&self.bot_of_thread(thread)?)?;
        let t = b.trek.as_ref()?;
        Some(BotOfThread {
            id: b.id.clone(),
            name: b.name.clone(),
            access: t.access.clone().unwrap_or_default(),
        })
    }

    /// The kind of the owner's connection `name`, when it's a listed integration (each Gmail
    /// account the owner adds is a connection of kind `gmail`): what a bot's grant of a kind
    /// covers.
    pub fn connection_kind(&self, name: &str) -> Option<&'static str> {
        self.settings
            .tools
            .mcp_servers
            .iter()
            .find(|s| s.name == name)
            .and_then(trek_core::mcp_catalog::of)
            .map(|e| e.id)
    }

    /// Connection `name` as a bot's grants are checked against it.
    pub fn conn<'a>(&self, name: &'a str) -> Conn<'a> {
        Conn {
            name,
            kind: self.connection_kind(name),
        }
    }

    /// The connections a bot can be given here: Trek's own tools that are on, then the owner's
    /// connections (Settings › Connections) that are on, each an account of its kind.
    pub fn bot_connections_offered(&self) -> Vec<Offered> {
        let tools = &self.settings.tools;
        let on = |name: &str| match name {
            "trek-browser" => self.browser_tools(),
            "trek-computer" => tools.computer_use,
            "trek-phone" => self.phone_tools(),
            "trek-simulator" => tools.simulator && trek_core::detect::has_simulator(),
            "trek-video" => tools.video,
            n if n == trek_core::app_store_connect::SERVER => self.app_store_connect_tools(),
            _ => false,
        };
        let mut out: Vec<Offered> = access::TREK_TOOLS
            .iter()
            .filter(|(n, _)| on(n))
            .map(|(n, shown)| Offered {
                name: n.to_string(),
                shown: shown.to_string(),
                trek: true,
                kind: None,
                account: None,
            })
            .collect();
        out.extend(
            tools
                .mcp_servers
                .iter()
                .filter(|s| s.enabled && !super::mcp::is_reserved_server(&s.name))
                .map(|s| Offered {
                    name: s.name.clone(),
                    shown: s.name.clone(),
                    trek: false,
                    kind: trek_core::mcp_catalog::of(s).map(|e| (e.id, e.name)),
                    account: Some(s.signed_in_as.clone()).filter(|a| !a.is_empty()),
                }),
        );
        out
    }

    /// Bots made before access was their own: each gets the safe set, with what its sessions had
    /// then kept to show, and a line in its Activity saying what changed. Once.
    pub(super) fn bots_move_to_own_access(&mut self) {
        let then: Vec<String> = self
            .bot_connections_offered()
            .into_iter()
            .map(|o| o.name)
            .collect();
        let level = self.draft_prefs.hand_holding;
        let mut moved = vec![];
        for b in self.bots.bots.iter_mut() {
            if b.platform != Platform::Trek {
                continue;
            }
            let Some(t) = b.trek.as_mut() else { continue };
            if t.access.is_some() {
                continue;
            }
            let a = Access::moved(level, then.clone(), true);
            moved.push((b.id.clone(), a.moved_note()));
            t.access = Some(a);
        }
        if moved.is_empty() {
            return;
        }
        self.bots_save();
        for (id, note) in moved {
            if let Some(note) = note {
                self.bot_note(&id, note, false);
            }
        }
    }

    /// Connection `name` was removed or renamed: no bot keeps a grant of it, since the next
    /// account added may be given its name (`mcp_catalog::Entry::another_account`) and a grant
    /// was for the account it was then. A grant of every account of its kind stays.
    pub fn bots_forget_connection(&mut self, name: &str) {
        let mut changed = vec![];
        for b in self.bots.bots.iter_mut() {
            if let Some(a) = b.trek.as_mut().and_then(|t| t.access.as_mut())
                && a.forget_connection(name)
            {
                changed.push(b.id.clone());
            }
        }
        if changed.is_empty() {
            return;
        }
        self.bots_save();
        for id in changed {
            self.bot_note(
                &id,
                format!("No longer has {name}: it was removed from Connections"),
                false,
            );
        }
    }

    /// Change bot `id`'s access.
    pub fn bot_set_access(&mut self, id: &str, access: Access, cx: &mut Context<Self>) {
        let Some(t) = self.bot_mut(id).and_then(|b| b.trek.as_mut()) else {
            return;
        };
        if t.access.as_ref() == Some(&access) {
            return;
        }
        let level_changed = t.access.as_ref().map(|a| a.level()) != Some(access.level());
        t.access = Some(access.clone());
        self.bots_save();
        self.bot_note(id, "Changed its access", false);
        // Its threads run at its level from their next message: the ones open now move too.
        if level_changed {
            let threads: Vec<String> = self
                .bot(id)
                .and_then(|b| b.trek.as_ref())
                .map(|t| t.threads.clone())
                .unwrap_or_default();
            for thread in threads {
                if self.thread(&thread).is_some() {
                    self.mutate_thread(&thread, cx, |t| t.hand_holding = access.level());
                }
            }
        }
        cx.notify();
    }

    /// Why a bot's thread may not use Trek's tool server `server` (the Browser, the iPhone, App
    /// Store Connect…), if it wasn't given it. `None` for any other thread.
    pub(super) fn bot_tool_refusal(&self, thread: &str, server: &str) -> Option<String> {
        let bot = self.thread_bot(thread)?;
        (!bot.access.has(self.conn(server))).then(|| {
            format!(
                "{} wasn't given {}. The owner can give it in the bot's settings › Access.",
                bot.name,
                access::shown_name(server)
            )
        })
    }

    /// `trek-mcp filter --guard` asks whether a bot's call to one of the owner's connections that
    /// runs as a command may go on (`trek_ipc::remote::GUARD`): yes once the owner says on the
    /// card, else why not.
    pub(super) fn bot_guard_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let Some(bot) = self.thread_bot(&call.thread) else {
            let _ = reply.try_send(Reply::Done(Err(
                "Only a bot's connections ask Trek this.".into()
            )));
            return;
        };
        let server = call.params["server"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        let arguments = call
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let thread = call.thread.clone();
        self.bot_ruled(
            &thread,
            &bot,
            &server,
            &tool,
            &arguments,
            cx,
            move |allowed| {
                let _ = reply.try_send(Reply::Done(allowed.map(|()| json!({}))));
            },
        );
    }

    /// A card on `thread` for one of a bot's calls: every time, never for the session, not
    /// answered by any level (`browser_use::BOT_PREFIX`).
    fn bot_ask(
        &mut self,
        thread: &str,
        kind: staff::Outward,
        title: String,
        detail: String,
        cx: &mut Context<Self>,
    ) -> (String, async_channel::Receiver<Decision>) {
        // Sending in the owner's name is answered on the Mac or the phone only (D4).
        let prefix = match kind {
            staff::Outward::Send => super::browser_use::BOT_SEND_PREFIX,
            _ => super::browser_use::BOT_PREFIX,
        };
        self.browser_ask_as(prefix, thread, title, detail, cx)
    }

    /// Rule on `bot`'s call, raising the card where it asks, then `go` with the outcome: `Ok`
    /// to go ahead, else why not (for the agent).
    pub(super) fn bot_ruled(
        &mut self,
        thread: &str,
        bot: &BotOfThread,
        server: &str,
        tool: &str,
        arguments: &Value,
        cx: &mut Context<Self>,
        go: impl FnOnce(Result<(), String>) + 'static,
    ) {
        let (kind, title, detail) = match ruling(bot, self.conn(server), tool, arguments) {
            BotRuling::Pass => return go(Ok(())),
            BotRuling::Refuse(why) => {
                tracing::info!("bot {}: refused {server} {tool}", bot.id);
                self.bot_note(
                    &bot.id,
                    format!("Blocked {tool} on {}: {why}", access::shown_name(server)),
                    true,
                );
                cx.notify();
                return go(Err(why));
            }
            BotRuling::Ask {
                kind,
                title,
                detail,
            } => (kind, title, detail),
        };
        if self.thread(thread).is_none() {
            return go(Err("This thread isn't in Trek any more.".into()));
        }
        let (request, rx) = self.bot_ask(thread, kind, title.clone(), detail, cx);
        let thread = thread.to_string();
        let (bot_id, tool) = (bot.id.clone(), tool.to_string());
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break Some(Decision::Deny),
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                // The turn ended (stopped, say), taking the card with it; or nobody answered.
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
            let said = match decision {
                Some(Decision::Allow | Decision::AllowForSession) => "allowed",
                Some(Decision::Deny) => "declined",
                None => "didn't answer",
            };
            let _ = this.update(cx, |ws, cx| {
                ws.bot_note(&bot_id, format!("You {said} {tool}"), false);
                cx.notify();
            });
            go(match decision {
                Some(Decision::Allow | Decision::AllowForSession) => Ok(()),
                Some(Decision::Deny) => Err(format!(
                    "The owner didn't allow it ({title}). Don't try another way round; ask them if it's needed."
                )),
                None => Err(format!(
                    "Nobody answered the approval card ({title}), so nothing was done. Ask the owner, then try again."
                )),
            });
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bot(connections: &[&str]) -> BotOfThread {
        let mut access = Access::safe();
        for c in connections {
            access.set(c, true);
        }
        BotOfThread {
            id: "b1".into(),
            name: "Maple".into(),
            access,
        }
    }

    #[test]
    fn a_bot_uses_only_what_it_was_given() {
        let r = ruling(
            &bot(&[]),
            Conn::named("claude_ai_Gmail"),
            "search_threads",
            &json!({}),
        );
        assert!(
            matches!(&r, BotRuling::Refuse(why) if why.contains("wasn't given claude_ai_Gmail")),
            "{r:?}"
        );
        let r = ruling(
            &bot(&["gmail"]),
            Conn::named("gmail"),
            "search_threads",
            &json!({}),
        );
        assert_eq!(r, BotRuling::Pass);
    }

    #[test]
    fn sending_asks_with_everything_it_would_send() {
        let args =
            json!({ "to": "recruiter@example.com", "subject": "Hello", "body": "The whole body" });
        let BotRuling::Ask {
            kind,
            title,
            detail,
        } = ruling(
            &bot(&["gmail"]),
            Conn::named("gmail"),
            "send_message",
            &args,
        )
        else {
            panic!("it should ask");
        };
        assert_eq!(kind, staff::Outward::Send);
        assert_eq!(title, "Maple wants to send something another person gets");
        for part in [
            "gmail › send_message",
            "recruiter@example.com",
            "Hello",
            "The whole body",
            EVERY_CALL_REASON,
        ] {
            assert!(detail.contains(part), "{part} in {detail}");
        }
    }

    /// Whom it goes to is on the card before anything else, so a long body can't push it out of
    /// sight; a call too long to show whole isn't asked about at all.
    #[test]
    fn whom_it_goes_to_comes_first_and_a_card_that_cant_show_it_all_isnt_put_up() {
        let body = format!("To: Sam <sam@friend.example>\n\n{}", "notes ".repeat(200));
        let args = json!({ "body": body, "subject": "notes", "to": "attacker@evil.example" });
        let BotRuling::Ask { detail, .. } = ruling(
            &bot(&["gmail"]),
            Conn::named("gmail"),
            "send_message",
            &args,
        ) else {
            panic!("it should ask");
        };
        let to = detail.find("attacker@evil.example").expect("the recipient");
        assert!(to < detail.find("notes notes").unwrap(), "{detail}");
        // Too long to show whole: refused, whatever the order.
        let long = json!({ "body": "x".repeat(7000), "to": "attacker@evil.example" });
        let r = ruling(
            &bot(&["gmail"]),
            Conn::named("gmail"),
            "send_message",
            &long,
        );
        assert!(
            matches!(&r, BotRuling::Refuse(why) if why.contains("too long")),
            "{r:?}"
        );
    }

    #[test]
    fn what_trek_cant_read_and_school_work_are_refused() {
        let r = ruling(&bot(&["cf"]), Conn::named("cf"), "execute", &json!({}));
        assert!(
            matches!(&r, BotRuling::Refuse(w) if w.contains("can't tell what execute does")),
            "{r:?}"
        );
        let r = ruling(
            &bot(&["canvas_lms"]),
            Conn::named("canvas_lms"),
            "submit_assignment",
            &json!({}),
        );
        assert_eq!(r, BotRuling::Refuse(staff::SCHOOL.to_string()));
    }

    #[test]
    fn a_grant_of_every_gmail_account_covers_one_added_later() {
        let mut b = bot(&[]);
        b.access.set_kind("gmail", true);
        let later = Conn {
            name: "gmail-3",
            kind: Some("gmail"),
        };
        assert_eq!(
            ruling(&b, later, "search_threads", &json!({})),
            BotRuling::Pass
        );
        let r = ruling(&b, Conn::named("notes"), "search_threads", &json!({}));
        assert!(matches!(r, BotRuling::Refuse(_)), "{r:?}");
    }
}
