//! What a remote server asks the person before it does something an agent called it for
//! (`trek_agents::mcp_remote`: Google's servers do, before they bin, send or share): a card in the
//! thread with the server's own words and its own choices (`trek_core::server_form`), and what
//! becomes of the call behind it.
//!
//! The answer is the person's alone. It comes by [`Workspace::server_answer`], which the card
//! calls, and a paired device's (`remote_answer`); no access level, rule, bot, other thread or
//! tool has a way to it, and a plain decision on such a card ([`Workspace::respond`]) is only ever
//! a no. A no sends nothing: closing the card, a typed reply, Stop, deleting the thread and
//! quitting all leave the thing undone, and the agent is told so.
//!
//! The wait is nobody's timeout. Where the agent's own limit can be lengthened
//! ([`waits_out`]) the call stays open; where it can't, the call comes back after
//! [`ANSWER_WITHIN`] saying that it waits, the card stays, and once it's answered Trek makes the
//! call, once, and tells the agent in a message what came of it. What the agent has to hear is in
//! the store from the moment the card goes up, so it hears it after a quit or a crash too.

use super::{Item, PendingPermission, Workspace, WorkspaceEvent};
use crate::ipc::Reply;
use gpui_kit::Context;
use serde_json::{Map, Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use trek_agents::Prompt;
use trek_agents::mcp_remote::{self, Answer, Asks, Failed, Target};
use trek_core::orchestrate::{Outcome, Report};
use trek_core::server_form::{self, ServerForm};
use trek_core::settings::McpServerConfig;
use trek_core::store::{WaitKind, WaitOutcome};
use trek_core::{AgentId, RunState};
use trek_i18n::{Said, said};

/// A server's questions: their ids start so, which keeps them apart from an agent's own.
const ASK_PREFIX: &str = "trek-server-ask-";

/// How long an agent that can be told may wait on one call: as long as Google keeps a question,
/// and the call itself.
pub(super) const TOOL_TIMEOUT_SECS: u64 = 7 * 24 * 3600 + mcp_remote::CALL_TIMEOUT.as_secs() + 30;

/// How soon the rest hear something, from when they called: most give up after a minute.
const ANSWER_WITHIN: Duration = Duration::from_secs(if cfg!(any(test, feature = "test-support")) {
    2
} else {
    45
});

/// How often one call may come back with more to ask.
const ROUNDS: usize = 5;

/// What the agent hears of a call that goes no further: nothing had gone to the server.
const UNDONE: &str = "Nothing was done.";

/// The same, once the person had said yes to an earlier question of it: that the server asks more
/// doesn't say what it has done so far.
const PERHAPS: &str = "They had said yes to an earlier question about it, so some of it may have \
                       been done: look before you say which.";

/// Whether `request_id` is a server's question, which only the person answers.
pub(crate) fn is_ask(request_id: &str) -> bool {
    request_id.starts_with(ASK_PREFIX)
}

/// Whether `agent` keeps to the limit Trek gives a server's calls (`McpServer::tool_timeout_secs`).
/// The agents that come over ACP have no place to say one.
fn waits_out(agent: &AgentId) -> bool {
    matches!(
        agent,
        AgentId::ClaudeCode | AgentId::Codex | AgentId::Direct(_)
    )
}

/// The account a connection is signed in to, as its card names it.
fn account_of(config: &McpServerConfig) -> Option<String> {
    Some(config.signed_in_as.trim().to_string()).filter(|a| !a.is_empty())
}

/// Something for the workspace to do, from a call on its way.
pub(super) type Then = Box<dyn FnOnce(&mut Workspace, &mut Context<Workspace>) + Send>;

/// Who can be asked while a call is made: the person, by a card in the thread whose agent made it.
#[derive(Clone)]
pub(super) struct Person {
    /// This call's own number.
    call: u64,
    thread: String,
    /// The connection's name in Settings.
    server: String,
    tool: String,
    /// The tool in words, for people; the agent is told its name.
    label: String,
    arguments: Value,
    /// As the card names it: what it is, and the account.
    from: String,
    account: Option<String>,
    /// The connection's address, which the call goes to.
    url: Option<String>,
    /// How often the thread had been stopped when the call came in.
    stops: u64,
    began: Instant,
    waits_out: bool,
    reply: async_channel::Sender<Reply>,
    then: async_channel::Sender<Then>,
    /// A card went up for it.
    asked: std::sync::Arc<AtomicBool>,
    /// A yes of the person's went to the server.
    said_yes: std::sync::Arc<AtomicBool>,
}

/// How a question ended.
#[derive(Debug, Clone, PartialEq)]
enum Told {
    Answer(Map<String, Value>),
    /// The person closed the card, or wrote something else.
    No,
    /// The turn was stopped, or the thread, the agent or the connection went.
    Gone,
}

/// A call that has asked something, on the workspace's side.
pub(super) struct ServerCall {
    person: Person,
    /// The card that's up, and where its answer goes.
    card: Option<(String, async_channel::Sender<Told>)>,
    /// The agent has been told that it waits: what comes of it goes in a message.
    late: bool,
    /// Its answer is on its way back by the call.
    over: bool,
}

/// What a call came to, by whose words say it.
pub(super) enum Came {
    Server(Result<Value, String>),
    Trek(String),
}

impl Person {
    /// Have the workspace do `what`, and wait for what it gives back.
    async fn main<T: Send + 'static>(
        &self,
        what: impl FnOnce(&mut Workspace, &mut Context<Workspace>) -> T + Send + 'static,
    ) -> Option<T> {
        let (tx, rx) = async_channel::bounded(1);
        let then: Then = Box::new(move |ws, cx| {
            let _ = tx.try_send(what(ws, cx));
        });
        self.then.send(then).await.ok()?;
        rx.recv().await.ok()
    }

    /// Call the tool, asking the person whatever its server wants to know first. The server gets
    /// the same call again with each answer, and a yes is sent once.
    pub(super) async fn call(&self, target: &Target) -> Came {
        let begin = mcp_remote::begin(target, &self.tool, self.arguments.clone());
        let mut answer = match begin.await {
            Ok(answer) => answer,
            Err(failed) => return Came::Server(Err(failed.words.into())),
        };
        for round in 0.. {
            let asks = match answer {
                Answer::Done(result) => return Came::Server(Ok(result)),
                Answer::Asks(_) if round == ROUNDS => break,
                Answer::Asks(asks) => asks,
            };
            let earlier = |words: String| match round {
                0 => words,
                _ => words.replace(UNDONE, PERHAPS),
            };
            let said = match self.ask(&asks, round > 0).await {
                Ok(said) => said,
                Err(words) => return Came::Trek(earlier(words)),
            };
            // From here on it may be done: that's written down before it's sent.
            let call = self.call;
            match self.main(move |ws, _| ws.server_call_goes(call)).await {
                Some(Ok(())) => {}
                Some(Err(why)) => return Came::Trek(earlier(why)),
                None => return Came::Trek(earlier(self.undone("Trek is closing"))),
            }
            let again =
                mcp_remote::resume(target, &self.tool, self.arguments.clone(), &asks, said).await;
            answer = match again {
                Ok(answer) => answer,
                Err(Failed {
                    words,
                    unsure: true,
                }) => {
                    return Came::Trek(format!(
                        "The person said yes, and then no answer Trek could read came from {} \
                         ({}). It may have been done or not: look before you say which, and don't \
                         call {} again for it unless it's clear that it wasn't.",
                        self.from,
                        words.as_str().trim_end_matches('.'),
                        self.tool
                    ));
                }
                Err(failed) => return Came::Server(Err(failed.words.into())),
            };
        }
        Came::Trek(format!("{} kept asking. {PERHAPS}", self.from))
    }

    /// Put each of `asks` to the person: what they said to all of them, or the words for the
    /// agent when it goes no further.
    async fn ask(
        &self,
        asks: &Asks,
        again: bool,
    ) -> Result<Vec<(String, Map<String, Value>)>, String> {
        // All of them can be shown, or none is.
        let mut forms = vec![];
        for (name, params) in &asks.questions {
            let (message, fields) = server_form::read(params).map_err(|why| {
                format!(
                    "{} wants to ask the person something before it does this, and Trek doesn't \
                     put it to them: {why}. Nothing was done.",
                    self.from
                )
            })?;
            let form = ServerForm {
                from: self.from.clone(),
                account: self.account.clone(),
                tool: self.tool.clone(),
                label: self.label.clone(),
                message,
                fields,
                again,
            };
            forms.push((name.clone(), form));
        }
        let mut said = vec![];
        for (name, form) in forms {
            let (tx, rx) = async_channel::bounded(1);
            let person = self.clone();
            let up = self.main(move |ws, cx| ws.server_asks(person, form, tx, cx));
            if let Some(Err(why)) = up.await {
                return Err(why);
            }
            match rx.recv().await {
                Ok(Told::Answer(answer)) => said.push((name, answer)),
                Ok(Told::No) => {
                    return Err(format!(
                        "The person didn't allow it: they closed {}'s question. Nothing was done. \
                         Don't try it another way; ask them what they'd like instead.",
                        self.from
                    ));
                }
                Ok(Told::Gone) | Err(_) => {
                    return Err(self.undone(&format!(
                        "{}'s question went before the person answered it",
                        self.from
                    )));
                }
            }
        }
        Ok(said)
    }

    fn undone(&self, why: &str) -> String {
        format!("{why}. {UNDONE}")
    }

    /// The call is over: its answer goes back by the call if that's still open, else in a
    /// message. With no question asked, it's an answer like any other.
    pub(super) async fn finish(self, answer: Result<Value, String>) {
        let Person { call, reply, .. } = &self;
        let asked = self.asked.load(Ordering::Relaxed);
        let open = match asked {
            false => true,
            true => {
                let call = *call;
                (self.main(move |ws, _| {
                    (ws.server_calls.get_mut(&call)).is_some_and(|c| {
                        c.over = true;
                        !c.late
                    })
                }))
                .await
                .unwrap_or(false)
            }
        };
        let mut heard = false;
        if open && !reply.is_closed() {
            let mut whole = true;
            let packed = match answer.clone() {
                Ok(answer) => tokio::task::spawn_blocking(move || {
                    trek_ipc::remote::pack(answer, &super::mcp::answers_dir())
                })
                .await
                .unwrap_or_else(|e| Err(e.to_string()))
                .map_err(|e| {
                    whole = !asked;
                    match asked {
                        // It's done, whatever became of the words for it.
                        true => format!(
                            "{} answered, and Trek couldn't pass its answer on here ({e}). Don't \
                             call {} again for it: Trek tells you in a message what came of it.",
                            self.from, self.tool
                        ),
                        false => e,
                    }
                }),
                Err(e) => Err(e),
            };
            heard = match asked {
                true => Reply::done_for_sure(reply, packed).await && whole,
                false => reply.try_send(Reply::Done(packed)).is_ok(),
            };
        }
        if asked {
            let call = *call;
            self.main(move |ws, cx| ws.server_call_over(call, answer, heard, cx))
                .await;
        }
    }
}

/// A tool's result in words, for a message: its text, and what else there is in it.
fn in_words(answer: &Result<Value, String>) -> String {
    let result = match answer {
        Ok(result) => result,
        Err(words) => return words.clone(),
    };
    let parts = result["content"].as_array().cloned().unwrap_or_default();
    let mut said: Vec<String> = (parts.iter())
        .map(|p| match (p["text"].as_str(), p["type"].as_str()) {
            (Some(text), _) => text.to_string(),
            (None, kind) => format!("[{}]", kind.unwrap_or("something else")),
        })
        .collect();
    if said.is_empty() && !result["structuredContent"].is_null() {
        said.push(result["structuredContent"].to_string());
    }
    match said.is_empty() {
        true => "It gave no answer in words.".into(),
        false => said.join("\n"),
    }
}

impl Workspace {
    /// Do what calls on their way ask of the workspace, for as long as it's there.
    pub(super) fn start_server_asks(&mut self, cx: &mut Context<Self>) {
        let (tx, rx) = async_channel::unbounded::<Then>();
        self.server_then = Some(tx);
        let doing = cx.spawn(async move |this, cx| {
            while let Ok(then) = rx.recv().await {
                if this.update(cx, |ws, cx| then(ws, cx)).is_err() {
                    break;
                }
            }
        });
        self.keep(doing);
        // Whatever takes a card away (a turn that ends, a switch of agent, a rewind, the thread
        // deleted) ends its question.
        cx.observe_self(|ws, cx| ws.lost_server_asks(cx)).detach();
    }

    /// The person behind `thread`, for a call of `tool` at the connection `config`; `None` when
    /// there's nobody to put a card before.
    pub(super) fn person_for(
        &self,
        thread: &str,
        config: &McpServerConfig,
        tool: &str,
        arguments: &Value,
        reply: async_channel::Sender<Reply>,
    ) -> Option<Person> {
        static N: AtomicU64 = AtomicU64::new(1);
        let agent = &self.thread(thread)?.agent;
        let listed = trek_core::mcp_catalog::of(config).map(|e| e.name.to_string());
        let account = account_of(config);
        Some(Person {
            call: N.fetch_add(1, Ordering::Relaxed),
            thread: thread.to_string(),
            server: config.name.clone(),
            tool: tool.to_string(),
            label: server_form::tool_words(tool, mcp_remote::title(&config.name, tool).as_deref()),
            arguments: arguments.clone(),
            from: listed.unwrap_or_else(|| config.name.clone()),
            account,
            url: config.url.clone(),
            stops: self.server_stops.get(thread).copied().unwrap_or(0),
            began: Instant::now(),
            waits_out: waits_out(agent),
            reply,
            then: self.server_then.clone()?,
            asked: Default::default(),
            said_yes: Default::default(),
        })
    }

    /// Why a call isn't made, when the very same one already waits for the person: the agent
    /// asked again, or twice at once, and one yes is for one time.
    pub(super) fn already_asked(
        &self,
        thread: &str,
        server: &str,
        url: &Option<String>,
        tool: &str,
        arguments: &Value,
    ) -> Option<String> {
        self.server_calls
            .values()
            // One whose answer is on its way back asks nothing more: its agent may have that.
            .filter(|c| c.late || !c.over)
            .map(|c| (&c.person, c))
            .find(|(p, _)| {
                p.thread == thread
                    && p.server == server
                    && p.url == *url
                    && p.tool == tool
                    && p.arguments == *arguments
            })
            .map(|(p, c)| {
                let how = match c.late {
                    true => "Trek will tell you in a message what comes of it.",
                    false => "Its answer is on its way to the call you made first.",
                };
                format!(
                    "{} already waits for the person's answer about this very call, so it wasn't \
                     made a second time. {how}",
                    p.from
                )
            })
    }

    /// Whether what comes of a call in thread `id` is still to reach it in a message.
    pub(super) fn server_call_reports(&self, id: &str) -> bool {
        (self.server_calls.values())
            .any(|c| c.person.thread == id && c.late && !self.stopped(&c.person))
    }

    /// Put `form` up in its thread. `told` hears how it ended. `Err`: it isn't put up, as the very
    /// same call came in with this one, and its question is up already.
    fn server_asks(
        &mut self,
        person: Person,
        form: ServerForm,
        told: async_channel::Sender<Told>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let (call, thread) = (person.call, person.thread.clone());
        let before = self.server_calls.get(&call);
        let late = before.is_some_and(|c| c.late);
        let here = self.live.contains_key(&thread) && !self.thread_gone(&thread);
        // Stopped, or the agent gave up on the call meanwhile.
        if !here || self.stopped(&person) || (!late && person.reply.is_closed()) {
            let _ = told.try_send(Told::Gone);
            return Ok(());
        }
        if before.is_none()
            && let Some(why) = self.already_asked(
                &thread,
                &person.server,
                &person.url,
                &person.tool,
                &person.arguments,
            )
        {
            return Err(why);
        }
        let request_id = super::permission_requests::new_id(ASK_PREFIX);
        let first = !person.asked.swap(true, Ordering::Relaxed);
        // What the agent hears if Trek closes now.
        let after = match person.said_yes.load(Ordering::Relaxed) {
            true => PERHAPS,
            false => UNDONE,
        };
        let closed = format!("Trek closed before the person answered. {after}");
        let _ = self.hold_word(&person, &closed);
        if first {
            let _ = person.reply.try_send(Reply::WaitingOnPerson);
            self.watch_caller(&person, cx);
        }
        let title = form.title();
        self.server_calls
            .entry(call)
            .or_insert_with(|| ServerCall {
                person,
                card: None,
                late: false,
                over: false,
            })
            .card = Some((request_id.clone(), told));
        let prompt = Prompt::Server(form);
        let why = super::attention::Why::asking(title.clone(), "", Some(&prompt));
        if let Some(live) = self.live.get_mut(&thread) {
            live.ask(PendingPermission {
                request_id,
                title,
                detail: Said::default(),
                prompt: Some(prompt),
                after_turn: late,
                call: None,
            });
            live.revision += 1;
        }
        self.mutate_thread(&thread, cx, |t| t.run_state = RunState::NeedsYou);
        let name = (self.thread(&thread))
            .map(|t| t.title.as_str())
            .unwrap_or_default();
        let message = why.alert(name);
        cx.emit(WorkspaceEvent::Attention {
            message: message.into(),
            thread,
            button: None,
        });
        cx.notify();
        Ok(())
    }

    /// Whether the thread was stopped since the call came in.
    fn stopped(&self, person: &Person) -> bool {
        self.server_stops.get(&person.thread).copied().unwrap_or(0) != person.stops
    }

    fn thread_gone(&self, id: &str) -> bool {
        (self.thread(id)).is_none_or(|t| t.archived_at.is_some())
    }

    /// `server-ask-demo`: `form`'s card in `thread`, with no server behind it.
    #[cfg(feature = "shots")]
    pub(crate) fn show_server_ask(
        &mut self,
        thread: &str,
        form: ServerForm,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        let config = serde_json::from_value(json!({ "name": form.from }))?;
        let (reply, agent) = async_channel::unbounded();
        let person = (self.person_for(thread, &config, &form.tool, &Value::Null, reply))
            .ok_or_else(|| anyhow::anyhow!("no thread to ask in"))?;
        let person = Person {
            waits_out: true,
            ..person
        };
        let (told, answer) = async_channel::bounded(1);
        (self.server_asks(person.clone(), form, told, cx)).map_err(anyhow::Error::msg)?;
        trek_core::runtime().spawn(async move {
            while let Ok(said) = agent.recv().await {
                if let Reply::DoneForSure(_, written) = said {
                    written.yes();
                }
            }
        });
        trek_core::runtime().spawn(async move {
            let words = match answer.recv().await {
                Ok(Told::Answer(_)) => "The person answered.",
                _ => "The person didn't allow it.",
            };
            let said = json!({ "content": [{ "type": "text", "text": words }] });
            person.finish(Ok(said)).await;
        });
        Ok(())
    }

    /// Notice when the agent gives the call up, and tell one that can't wait long that it waits.
    fn watch_caller(&self, person: &Person, cx: &mut Context<Self>) {
        let (call, reply) = (person.call, person.reply.clone());
        let left = cx.spawn(async move |this, cx| {
            reply.closed().await;
            let _ = this.update(cx, |ws, cx| {
                if ws.server_calls.get(&call).is_some_and(|c| !c.late) {
                    ws.end_server_ask(call, Told::Gone, cx);
                }
            });
        });
        left.detach();
        if person.waits_out {
            return;
        }
        let soon = ANSWER_WITHIN.saturating_sub(person.began.elapsed());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(soon).await;
            let _ = this.update(cx, |ws, cx| ws.say_it_waits(call, cx));
        })
        .detach();
    }

    /// The agent of `call` can't wait any longer: it hears that the person is being asked, and
    /// what happens then. The card stays, past the end of the turn too.
    fn say_it_waits(&mut self, call: u64, cx: &mut Context<Self>) {
        let Some(c) = (self.server_calls.get_mut(&call)).filter(|c| !c.late && !c.over) else {
            return;
        };
        let p = &c.person;
        let words = match p.said_yes.load(Ordering::Relaxed) {
            true => format!(
                "The person said yes to {}, and it hasn't answered yet. Don't call {} again for \
                 it: Trek tells you in a message what came of it.",
                p.from, p.tool
            ),
            false => format!(
                "{} asks the person before it does this, and they haven't answered yet. Nothing \
                 is done so far. Don't call {} again for it, and don't try it another way: once \
                 they answer, Trek makes this call itself, once, and tells you in a message what \
                 came of it. Carry on with something else, or say that it waits for them and end \
                 your turn.",
                p.from, p.tool
            ),
        };
        let said = json!({ "content": [{ "type": "text", "text": words }], "isError": false });
        let heard = p.reply.try_send(Reply::Done(Ok(said))).is_ok();
        if !heard {
            return;
        }
        c.late = true;
        let (thread, card) = (p.thread.clone(), c.card.as_ref().map(|(id, _)| id.clone()));
        if let Some(live) = self.live.get_mut(&thread)
            && let Some(p) =
                (live.permissions.iter_mut()).find(|p| Some(&p.request_id) == card.as_ref())
        {
            p.after_turn = true;
            live.revision += 1;
        }
        cx.notify();
    }

    /// The person's answer to the card `request_id`, by the card itself or a device of theirs:
    /// what they picked or filled in, by the server's names for it. `Err` says what's wrong with
    /// it, and the card stays.
    pub(crate) fn server_answer(
        &mut self,
        id: &str,
        request_id: &str,
        given: &Map<String, Value>,
        cx: &mut Context<Self>,
    ) -> Result<(), Said> {
        let form = self.server_form(id, request_id);
        let Some(form) = form else {
            return Err(said!("server-over"));
        };
        let answer = form.check(given)?;
        if crate::machines::is_remote(id) {
            let response = trek_remote::AnswerResponse::Server {
                answer: Some(answer),
            };
            self.machine_answer(id, request_id, response, cx);
            return Ok(());
        }
        let no = form.says_no(&answer);
        let told = (self.server_calls.values_mut())
            .find(|c| c.card.as_ref().is_some_and(|(rid, _)| rid == request_id))
            .and_then(|c| c.card.take());
        let Some((_, told)) = told else {
            return Err(said!("server-over"));
        };
        // What was picked, when that's all there was to it: what's typed stays out of the chat.
        let picked = form.buttons().and_then(|(field, choices)| {
            let value = answer.get(&field.key)?.as_str()?;
            choices.iter().find(|c| c.value == value)
        });
        let what = match picked {
            Some(choice) => (&choice.title).into(),
            None => said!("notice-server-answered"),
        };
        let said = form.over().and(": ", what);
        self.settle_server_card(id, request_id, Some(said), no, cx);
        let _ = told.try_send(Told::Answer(answer));
        Ok(())
    }

    /// Whether the card in thread `id` takes a choice the server keeps: always here, and for
    /// another computer's thread when that computer lets a paired one pick it.
    pub(crate) fn takes_lasting(&self, id: &str) -> bool {
        !crate::machines::is_remote(id) || self.machine_takes_lasting(id)
    }

    /// What the card `request_id` of `id` asks, if it's a server's and still up.
    pub(crate) fn server_form(&self, id: &str, request_id: &str) -> Option<ServerForm> {
        let live = self.live.get(id)?;
        let card = live
            .permissions
            .iter()
            .find(|p| p.request_id == request_id)?;
        match &card.prompt {
            Some(Prompt::Server(form)) => Some(form.clone()),
            _ => None,
        }
    }

    /// The person closed the card `request_id`, or wrote something else instead: a no.
    pub(super) fn close_server_ask(&mut self, request_id: &str, cx: &mut Context<Self>) {
        let call = (self.server_calls.iter())
            .find(|(_, c)| c.card.as_ref().is_some_and(|(rid, _)| rid == request_id))
            .map(|(call, _)| *call);
        if let Some(call) = call {
            self.end_server_ask(call, Told::No, cx);
        }
    }

    /// Thread `id` is stopped: what servers ask in it goes, and nothing is done. What was already
    /// said yes to is on its way and can't be called back; its answer wakes nobody.
    pub(super) fn stop_server_asks(&mut self, id: &str, cx: &mut Context<Self>) {
        // A call still with its server for the first time is stopped too.
        *self.server_stops.entry(id.to_string()).or_default() += 1;
        let calls: Vec<u64> = (self.server_calls.iter())
            .filter(|(_, c)| c.person.thread == id)
            .map(|(call, _)| *call)
            .collect();
        for call in calls {
            self.end_server_ask(call, Told::Gone, cx);
        }
    }

    /// End the questions whose cards were taken away.
    fn lost_server_asks(&mut self, cx: &mut Context<Self>) {
        if self.server_calls.is_empty() {
            return;
        }
        let up = |c: &ServerCall| {
            let Some((rid, _)) = &c.card else {
                return true;
            };
            (self.live.get(&c.person.thread))
                .is_some_and(|l| l.permissions.iter().any(|p| p.request_id == *rid))
        };
        let lost: Vec<u64> = (self.server_calls.iter())
            .filter(|(_, c)| !up(c))
            .map(|(call, _)| *call)
            .collect();
        for call in lost {
            self.end_server_ask(call, Told::Gone, cx);
        }
    }

    fn end_server_ask(&mut self, call: u64, how: Told, cx: &mut Context<Self>) {
        let Some(c) = self.server_calls.get_mut(&call) else {
            return;
        };
        let Some((request_id, told)) = c.card.take() else {
            return;
        };
        let (thread, from, tool) = (
            c.person.thread.clone(),
            c.person.from.clone(),
            c.person.label.clone(),
        );
        let unanswered = match c.person.said_yes.load(Ordering::Relaxed) {
            true => said!("notice-server-unanswered"),
            false => said!("notice-server-unanswered-undone"),
        };
        let said = match how {
            Told::No => Some(server_form::asked_before(&from, &tool).and(": ", unanswered)),
            _ => None,
        };
        self.settle_server_card(&thread, &request_id, said, true, cx);
        let _ = told.try_send(how);
    }

    /// Take the card down, with what came of it in the transcript.
    fn settle_server_card(
        &mut self,
        id: &str,
        request_id: &str,
        said: Option<Said>,
        no: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(live) = self.live.get_mut(id) else {
            return;
        };
        let Some((_, asked)) = live.settle_prompt(request_id) else {
            return;
        };
        if let Some(text) = said {
            live.items.push(Item::Notice { text });
        }
        live.revision += 1;
        let (waiting, running) = (!live.permissions.is_empty(), live.turn_started.is_some());
        let outcome = match no {
            true => WaitOutcome::Denied,
            false => WaitOutcome::Allowed,
        };
        self.record_wait(id, asked, WaitKind::Approval, outcome);
        if !waiting {
            let state = match running {
                true => RunState::Working,
                false => RunState::Idle,
            };
            self.mutate_thread(id, cx, |t| t.run_state = state);
        }
        self.persist_items(id, cx);
        if !waiting && !running {
            self.deliver_wakes(id, cx);
        }
        cx.notify();
    }

    /// The person's yes is about to be sent. `Err`: it isn't, as the thread was stopped or went
    /// since, or the connection, its address, its account or what it may be used for did while
    /// the card was up; or as Trek can't write down that it may be done.
    fn server_call_goes(&mut self, call: u64) -> Result<(), String> {
        let Some(c) = self.server_calls.get(&call) else {
            return Err("Nothing was done.".into());
        };
        let person = c.person.clone();
        let Person {
            thread,
            server,
            tool,
            from,
            account,
            url,
            ..
        } = &person;
        if self.stopped(&person) || self.thread_gone(thread) {
            return Err(format!(
                "The person stopped it before their answer went to {from}. Nothing was done."
            ));
        }
        let on = (self.settings.tools.mcp_servers.iter())
            .find(|s| s.name == *server)
            .filter(|s| self.for_agents(s) && s.tool_on(tool));
        let Some(on) = on else {
            return Err(format!(
                "{from}, or its {tool}, was switched off while the question waited. Nothing was done."
            ));
        };
        if on.url != *url {
            return Err(format!(
                "{from}'s address was changed while the question waited, and the yes was for the \
                 one that asked. Nothing was done."
            ));
        }
        // Its token is looked up as it's sent: the yes was for the account the card named.
        let now = account_of(on);
        let same = |a: &Option<String>| a.as_deref().map(str::to_lowercase);
        if same(&now) != same(account) {
            let named = |a: &Option<String>, none: &str| a.clone().unwrap_or_else(|| none.into());
            return Err(format!(
                "The person said yes for {}, and {from} is now signed in to {}. Nothing was done.",
                named(account, "an account Trek couldn't name"),
                named(&now, "one Trek can't name"),
            ));
        }
        if let Some(b) = self.thread_bot(thread)
            && !b.access.has(self.conn(server))
        {
            return Err(format!(
                "{} isn't given {from} any more. Nothing was done.",
                b.name
            ));
        }
        let maybe = "The person answered, and Trek closed before the server did. It may have been \
                     done or not: look before you say which.";
        if let (_, Err(e)) = self.hold_word(&person, maybe) {
            return Err(format!(
                "The person said yes, and it wasn't sent to {from}: Trek couldn't write down that \
                 it was about to be ({e}). Nothing was done."
            ));
        }
        person.said_yes.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// `call` is over. `heard`: its answer went back by the call itself; else the agent gets it
    /// in a message.
    fn server_call_over(
        &mut self,
        call: u64,
        answer: Result<Value, String>,
        heard: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(c) = self.server_calls.remove(&call) else {
            return;
        };
        let thread = c.person.thread.clone();
        if heard || self.thread_gone(&thread) {
            let _ = self.store.drop_report(&thread, &c.person.word_id());
            return;
        }
        let (report, _) = self.hold_word(&c.person, &in_words(&answer));
        match self.stopped(&c.person) {
            // They stopped it: it hears once they've written to it again.
            true => self.parked.entry(thread).or_default().push(report),
            false => {
                self.wakes.entry(thread.clone()).or_default().push(report);
                self.gather_wakes(&thread, cx);
            }
        }
        cx.notify();
    }

    /// Keep `words` for the agent whose call it was, in the store until it has heard; and whether
    /// they could be.
    fn hold_word(&self, person: &Person, words: &str) -> (Report, anyhow::Result<()>) {
        let report = Report {
            id: person.word_id(),
            title: person.tool.clone(),
            model: match &person.account {
                Some(account) => format!("{} ({account})", person.from),
                None => person.from.clone(),
            },
            outcome: Outcome::Done(words.to_string()),
            thread: Some(trek_core::orchestrate::A_SERVER.into()),
        };
        let kept = self.store.hold_report(&person.thread, &report);
        if let Err(e) = &kept {
            tracing::warn!("keep word of a server's question: {e:#}");
        }
        (report, kept)
    }
}

impl Person {
    /// What its report goes by: no other call's, in this run or an earlier one.
    fn word_id(&self) -> String {
        static RUN: std::sync::LazyLock<String> =
            std::sync::LazyLock::new(|| uuid::Uuid::new_v4().simple().to_string()[..12].into());
        format!("server-ask-{}-{}", *RUN, self.call)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_is_told_in_words() {
        let words = |v: Value| in_words(&Ok(v));
        assert_eq!(
            words(
                json!({ "content": [{ "type": "text", "text": "Binned" }, { "type": "image" }] })
            ),
            "Binned\n[image]"
        );
        assert_eq!(
            words(json!({ "structuredContent": { "id": 1 } })),
            "{\"id\":1}"
        );
        assert_eq!(words(json!({})), "It gave no answer in words.");
        assert_eq!(in_words(&Err("No.".into())), "No.");
    }

    #[test]
    fn only_agents_that_take_a_limit_wait_it_out() {
        assert!(waits_out(&AgentId::ClaudeCode) && waits_out(&AgentId::Codex));
        assert!(waits_out(&AgentId::Direct("openai".into())));
        assert!(!waits_out(&AgentId::OpenCode) && !waits_out(&AgentId::Droid));
        assert!(!waits_out(&AgentId::Acp("cursor".into())));
    }
}
