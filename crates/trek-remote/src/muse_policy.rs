//! What Muse may have done here: every [`HostRequest`], and every part of one, in a class
//! (docs/muse.md, "What Muse can do").
//!
//! Muse is a second caller of what a phone calls. A phone is the person's own hand; a call of
//! Muse's may be anyone's words, out of an email or a web page. So each of its calls is made into
//! the request a phone would send and looked up here before it goes any further, whoever wrote
//! the code that made it.
//!
//! **Nothing here has a catch-all.** Every `match` names each variant and every request is taken
//! apart field by field, so a request, an action or a setting added later doesn't compile until
//! someone has said here what Muse may do with it. What nobody asked for is [`Class::Tap`].

use crate::host::HostRequest;
use crate::protocol::*;
use crate::staff::*;

/// How a request of Muse's is let through. Ordered: the most any part of it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// It changes nothing.
    Look,
    /// Easily undone, and it takes nothing further than it was.
    Everyday,
    /// The person's yes on a card in Trek, every time.
    Tap,
    /// Not Muse's to ask for, with a yes or without.
    Never,
}

/// What a request is about, and so what has to be shared with Muse for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum About<'a> {
    Thread(&'a str),
    Project(&'a str),
    /// The person's notes.
    Notes,
    /// Trek itself: its settings, bots, connections and figures. An answer with more than the
    /// shared projects in it is cut to them by whoever gives it to Muse.
    Trek,
}

/// What the table can't see in the request itself. The default is the careful one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// A message to the thread (or a start on the agent) can lead to something done, or read
    /// outside its project, that nobody is asked about.
    pub unasked: bool,
    /// The thread runs above asking first.
    pub above: bool,
    /// The bot, or one of them, is Muse itself.
    pub muse: bool,
}

impl Default for Facts {
    fn default() -> Self {
        Facts {
            unasked: true,
            above: true,
            muse: false,
        }
    }
}

/// What the table says of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ruling<'a> {
    pub class: Class,
    pub about: About<'a>,
}

fn thread(class: Class, id: &str) -> Ruling<'_> {
    Ruling {
        class,
        about: About::Thread(id),
    }
}

fn project(class: Class, id: &str) -> Ruling<'_> {
    Ruling {
        class,
        about: About::Project(id),
    }
}

fn notes(class: Class) -> Ruling<'static> {
    Ruling {
        class,
        about: About::Notes,
    }
}

fn trek(class: Class) -> Ruling<'static> {
    Ruling {
        class,
        about: About::Trek,
    }
}

fn folder(class: Class, target: &GitTarget) -> Ruling<'_> {
    let GitTarget {
        thread_id,
        project_id,
    } = target;
    match (thread_id, project_id) {
        (Some(id), None) => thread(class, id),
        (None, Some(id)) => project(class, id),
        // One of them is looked at and the other one acted in, or neither is said.
        (Some(_), Some(_)) | (None, None) => trek(Class::Never),
    }
}

/// `then`, when it's `so`: one part of a request.
fn when(so: bool, then: Class) -> Class {
    if so { then } else { Class::Look }
}

/// A bot's message isn't a request of a phone's. Trek's own bot that asks first is what
/// [`Facts::unasked`] says of a thread; one on another service, or given more, is the person's.
pub fn message_to_bot(facts: Facts) -> Class {
    match facts {
        Facts { muse: true, .. } => Class::Never,
        Facts { unasked: true, .. } => Class::Tap,
        _ => Class::Everyday,
    }
}

/// What Muse may do with `req`.
pub fn ruling<'a>(req: &'a HostRequest, facts: Facts) -> Ruling<'a> {
    use Class::{Everyday, Look, Never, Tap};
    let message = when(true, if facts.unasked { Tap } else { Everyday });
    match req {
        // ---- looking ----
        HostRequest::Snapshot { reply: _ } => trek(Look),
        HostRequest::Transcript {
            thread_id,
            after_seq: _,
            limit: _,
            reply: _,
        }
        | HostRequest::TranscriptBefore {
            thread_id,
            before: _,
            limit: _,
            reply: _,
        }
        | HostRequest::BackgroundOutput {
            thread_id,
            task_id: _,
            reply: _,
        } => thread(Look, thread_id),
        HostRequest::SubAgent { req, reply: _ } => {
            let SubAgentRequest {
                thread_id,
                call_id: _,
            } = req;
            thread(Look, thread_id)
        }
        HostRequest::GitStatus { target, reply: _ }
        | HostRequest::GitBranches { target, reply: _ } => folder(Look, target),
        HostRequest::GitDiff { req, reply: _ } => {
            let GitDiffRequest { target, path: _ } = req;
            folder(Look, target)
        }
        HostRequest::Usage { reply: _ }
        | HostRequest::Basecamp { range: _, reply: _ }
        | HostRequest::Settings { reply: _ }
        | HostRequest::Search { req: _, reply: _ }
        | HostRequest::MachineInfo { reply: _ }
        | HostRequest::Bots { reply: _ }
        | HostRequest::BotKinds { reply: _ }
        | HostRequest::Staff { reply: _ }
        | HostRequest::Connections { reply: _ }
        | HostRequest::ConnectionCatalog { reply: _ } => trek(Look),
        HostRequest::Notes { reply: _ }
        | HostRequest::Note {
            note_id: _,
            reply: _,
        } => notes(Look),

        // ---- looking that nobody asked for: whole files and pictures, what a phone keeps for
        // itself, and which commands run without a question ----
        HostRequest::Unwatch { thread_id }
        | HostRequest::Commands {
            thread_id,
            reply: _,
        }
        | HostRequest::ContextCard {
            thread_id,
            reply: _,
        }
        | HostRequest::SwitchPreview {
            thread_id,
            reply: _,
        }
        | HostRequest::MarkSeen {
            thread_id,
            reply: _,
        }
        | HostRequest::Typing {
            thread_id,
            reply: _,
        } => thread(Tap, thread_id),
        HostRequest::Attachment { req, reply: _ } => {
            let AttachmentRequest {
                thread_id,
                item_id: _,
                index: _,
                max_px: _,
                long: _,
            } = req;
            thread(Tap, thread_id)
        }
        HostRequest::Media { req, reply: _ } => {
            let MediaRequest {
                thread_id,
                path: _,
                max_px: _,
                long: _,
                offset: _,
                length: _,
            } = req;
            thread(Tap, thread_id)
        }
        HostRequest::TurnPreview { req, reply: _ } => {
            let TurnPreviewRequest {
                thread_id,
                item_id: _,
                action: _,
            } = req;
            thread(Tap, thread_id)
        }
        HostRequest::TurnDiff { req, reply: _ } => {
            let TurnDiffRequest {
                thread_id,
                item_id: _,
                path: _,
            } = req;
            thread(Tap, thread_id)
        }
        HostRequest::ToolOutput { req, reply: _ } => {
            let ToolOutputRequest {
                thread_id,
                call_id: _,
            } = req;
            thread(Tap, thread_id)
        }
        HostRequest::SetViewed { req, reply: _ } => {
            let SetViewedRequest {
                target,
                path: _,
                viewed: _,
            } = req;
            folder(Tap, target)
        }
        HostRequest::NoteAsset { req: _, reply: _ }
        | HostRequest::AddNoteImage { req: _, reply: _ }
        | HostRequest::NoteFile { req: _, reply: _ } => notes(Tap),
        HostRequest::Icon { req: _, reply: _ }
        | HostRequest::Rules { reply: _ }
        | HostRequest::RuleTest { req: _, reply: _ }
        | HostRequest::UploadPart { req: _, reply: _ }
        | HostRequest::PullRequests { req: _, reply: _ } => trek(Tap),

        // ---- work ----
        HostRequest::NewThread { req, reply: _ } => {
            let NewThreadRequest {
                project_id,
                agent: _,
                model: _,
                text: _,
                worktree: _,
                effort: _,
                access,
                plan: _,
                fast,
                images,
                files,
                study,
            } = req;
            let level = match access {
                // It would run at whatever the composer was left at.
                None => Never,
                Some(Access::Supervised) => message,
                Some(Access::AutoAcceptEdits | Access::Auto | Access::FullAccess) => Tap,
            };
            let brings = when(!images.is_empty() || !files.is_empty(), Never);
            let study = when(study.is_some(), Tap);
            // The same work, at a higher price.
            let fast = when(*fast, Tap);
            project(level.max(brings).max(study).max(fast), project_id)
        }
        HostRequest::Send { req, reply: _ } => {
            let SendRequest {
                thread_id,
                text: _,
                mode: _,
                images,
                consult,
                files,
                shows_steers: _,
            } = req;
            let brings = when(!images.is_empty() || !files.is_empty(), Never);
            // Each of them is a run of its own to pay for.
            let consult = when(consult.is_some(), Tap);
            thread(message.max(brings).max(consult), thread_id)
        }
        HostRequest::Interrupt {
            thread_id,
            reply: _,
        } => thread(Everyday, thread_id),
        HostRequest::SetPrefs { req, reply: _ } => {
            let PrefsRequest {
                thread_id,
                agent,
                model: _,
                effort: _,
                access,
                plan,
                fast,
                hold,
            } = req;
            // Unheld, another agent takes over now, and cuts off the turn that's running.
            let moves = when(agent.is_some() && !hold, Tap);
            // Out of plan mode, a thread above asking first does what it had only planned.
            let acts = when(*plan == Some(false) && facts.above, Tap);
            let access = when(access.is_some(), Tap);
            // The same work, at a higher price.
            let fast = when(*fast == Some(true), Tap);
            thread(
                Everyday.max(moves).max(acts).max(access).max(fast),
                thread_id,
            )
        }
        HostRequest::ThreadAction { req, reply: _ } => {
            let ThreadActionRequest { thread_id, action } = req;
            let class = match action {
                ThreadAction::Pin
                | ThreadAction::Unpin
                | ThreadAction::Settle
                | ThreadAction::Unsettle
                | ThreadAction::Archive
                | ThreadAction::Rename { title: _ }
                | ThreadAction::Snooze {
                    until: _,
                    preset: _,
                }
                | ThreadAction::SnoozeUntilReset
                | ThreadAction::Wake
                // The agent goes on with what the person had it at, where a limit or a quit cut it
                // off: at any access, as nothing it's told is Muse's.
                | ThreadAction::ResumeAtReset
                | ThreadAction::CancelResume
                | ThreadAction::TryAgain
                | ThreadAction::ResumeInterrupted
                | ThreadAction::Compact => Everyday,
                // Without the yes it only says what would go (`remote_delete`).
                ThreadAction::Delete { confirmed: false } => Look,
                ThreadAction::Delete { confirmed: true }
                | ThreadAction::MarkUnread
                | ThreadAction::RegenerateTitle
                | ThreadAction::DismissInterrupted
                | ThreadAction::SendFailedChecks
                | ThreadAction::DismissFailedChecks
                | ThreadAction::ContinueOnAccount { account: _ }
                | ThreadAction::StayOnAgent => Tap,
                // What the person let Muse do is theirs, its end too.
                ThreadAction::EndMuseHour => Never,
            };
            thread(class, thread_id)
        }
        HostRequest::QueueAction { req, reply: _ } => {
            let QueueActionRequest {
                thread_id,
                index: _,
                reset: _,
                text: _,
                action,
            } = req;
            let class = match action {
                QueueAction::Remove => Everyday,
                // The person's own words made into others, and sent as theirs.
                QueueAction::Edit { text: _ } => message,
                // What waits for the turn's end sent into it.
                QueueAction::Send => message,
                // As that, and it may stop what the agent is on.
                QueueAction::ReadNow => message,
            };
            thread(class, thread_id)
        }
        HostRequest::Answer { req, reply: _ } => {
            let AnswerRequest {
                thread_id,
                request_id: _,
                response,
            } = req;
            let class = match response {
                AnswerResponse::Approval {
                    decision: _,
                    read: _,
                }
                | AnswerResponse::Questions { answers: _ }
                | AnswerResponse::Plan {
                    approve: _,
                    feedback: _,
                } => Tap,
                // It's typed only into Trek.
                AnswerResponse::Secret { value: _ } => Never,
                // A server asks the person, by name: nobody answers it for them.
                AnswerResponse::Server { answer: _ } => Never,
            };
            thread(class, thread_id)
        }
        HostRequest::TurnAction { req, reply: _ } => {
            let TurnActionRequest {
                thread_id,
                item_id: _,
                action,
                model: _,
                restore_files: _,
            } = req;
            let class = match action {
                TurnAction::Undo | TurnAction::Retry | TurnAction::Fork | TurnAction::Rewind => Tap,
            };
            thread(class, thread_id)
        }
        HostRequest::AlwaysAllow { req, reply: _ } => {
            let AlwaysAllowRequest {
                thread_id,
                request_id: _,
                pattern: _,
            } = req;
            thread(Tap, thread_id)
        }
        HostRequest::StopBackground {
            thread_id,
            task_id: _,
            reply: _,
        } => thread(Tap, thread_id),
        HostRequest::SideChat { req, reply: _ } => {
            let SideChatRequest {
                thread_id,
                text: _,
                images: _,
            } = req;
            thread(Tap, thread_id)
        }
        HostRequest::SubAgentAction { req, reply: _ } => {
            let SubAgentActionRequest {
                thread_id,
                call_id: _,
                action,
                text: _,
            } = req;
            let class = match action {
                SubAgentAction::Stop | SubAgentAction::Message => Tap,
            };
            thread(class, thread_id)
        }
        HostRequest::CardAction { req, reply: _ } => {
            let CardActionRequest {
                thread_id,
                key: _,
                action,
                commit: _,
            } = req;
            let class = match action {
                CardActionKind::Merge | CardActionKind::Resolve | CardActionKind::Rerun => Tap,
            };
            thread(class, thread_id)
        }

        // ---- files and git ----
        HostRequest::GitCommit { req, reply: _ } => {
            let GitCommitRequest { target, message: _ } = req;
            folder(Tap, target)
        }
        HostRequest::GitPush { target, reply: _ } => folder(Tap, target),
        HostRequest::GitSwitch { req, reply: _ } => {
            let GitSwitchRequest { target, branch: _ } = req;
            folder(Tap, target)
        }
        HostRequest::WorktreeMerge {
            thread_id,
            reply: _,
        } => thread(Tap, thread_id),
        HostRequest::WorktreeRemove { req, reply: _ } => {
            let WorktreeRemoveRequest {
                thread_id,
                delete_branch: _,
                force,
            } = req;
            // Forced, it takes changes nobody has saved anywhere, and a card can't list them.
            thread(Tap.max(when(*force, Never)), thread_id)
        }
        HostRequest::PutFiles {
            project_id,
            files: _,
            reply: _,
        } => project(Tap, project_id),
        HostRequest::CloneProject {
            req: _,
            progress: _,
            reply: _,
        } => trek(Tap),

        // ---- notes ----
        HostRequest::CreateNote { body: _, reply: _ } => notes(Everyday),
        HostRequest::SaveNote { req, reply: _ } => {
            let SaveNoteRequest {
                note_id: _,
                body: _,
                modified,
            } = req;
            // Without it, what the person wrote since goes.
            notes(Everyday.max(when(modified.is_none(), Tap)))
        }
        HostRequest::DeleteNote {
            note_id: _,
            reply: _,
        } => notes(Tap),

        // ---- Trek itself ----
        HostRequest::SetSettings { change, reply: _ } => trek(setting(change)),
        HostRequest::UseReset {
            credit_id: _,
            reply: _,
        } => trek(Tap),
        HostRequest::RuleAction { req, reply: _ } => match req {
            RuleActionRequest::Add { rule: _ }
            | RuleActionRequest::Remove { index: _, rule: _ } => trek(Tap),
        },
        HostRequest::UpdatePhone { req: _, reply: _ } => trek(Never),
        HostRequest::BotAction { req, reply: _ } => {
            let class = match req {
                BotActionRequest::Pause { bot_id: _ } => Everyday,
                BotActionRequest::Resume { bot_id: _ }
                | BotActionRequest::Remove { bot_id: _ }
                | BotActionRequest::SetKey {
                    bot_id: _,
                    secret: _,
                }
                | BotActionRequest::TakeOver { bot_id: _ } => Tap,
                // Only Muse is turned off.
                BotActionRequest::TurnOff { bot_id: _ } => Never,
            };
            trek(class.max(when(facts.muse, Never)))
        }
        HostRequest::BotCheck { req: _, reply: _ } | HostRequest::BotAdd { req: _, reply: _ } => {
            trek(Tap)
        }
        HostRequest::BotHire { req, reply: _ } => {
            let BotHireRequest {
                role_key: _,
                name: _,
                role: _,
                instructions: _,
                agent: _,
                schedule: _,
                routine: _,
                pal: _,
                picked: _,
                project_id,
                gives,
                people,
                about,
            } = req;
            // A kind that's given something (a project to work in, a mailbox) is the person's to
            // make: Muse's own have the safe set and nothing more.
            let given = project_id.is_some()
                || !gives.is_empty()
                || !people.is_empty()
                || !about.is_empty();
            trek(Tap.max(when(given, Never)))
        }
        // What a bot was told and remembers, and what the person has seen of it, is theirs.
        HostRequest::BotChat { req: _, reply: _ }
        | HostRequest::BotPage {
            bot_id: _,
            reply: _,
        }
        | HostRequest::BotSeen { req: _, reply: _ } => trek(Tap.max(when(facts.muse, Never))),
        HostRequest::BotEdit { req, reply: _ } => {
            // What it is and does; nothing here changes what it may do.
            let BotEditRequest {
                bot_id: _,
                name: _,
                role: _,
                instructions: _,
                agent: _,
                schedule: _,
                routine: _,
                pal: _,
                memory: _,
            } = req;
            trek(Tap.max(when(facts.muse, Never)))
        }
        HostRequest::BotSend { req: _, reply: _ } => trek(message_to_bot(facts)),
        HostRequest::StaffAction { req, reply: _ } => {
            let class = match req {
                // What was under way waits, and goes on when the person resumes it.
                StaffActionRequest::Pause => Everyday,
                // Who works for whom, what that may cost, what they're set to do and what leaves
                // this computer for it.
                StaffActionRequest::Set {
                    lead: _,
                    members: _,
                }
                | StaffActionRequest::Resume
                | StaffActionRequest::AllowMore { bot_id: _ }
                | StaffActionRequest::Ask { text: _ }
                | StaffActionRequest::GoOn { request_id: _ }
                | StaffActionRequest::Answer {
                    request_id: _,
                    part_id: _,
                    allow: _,
                }
                // Neither can be taken back.
                | StaffActionRequest::Stop { request_id: _ }
                | StaffActionRequest::Skip {
                    request_id: _,
                    part_id: _,
                } => Tap,
            };
            trek(class.max(when(facts.muse, Never)))
        }
        HostRequest::ConnectionAction { req, reply: _ } => trek(match req {
            // Off is always free; on, an agent gets something.
            ConnectionActionRequest::SetOn { name: _, on }
            | ConnectionActionRequest::AccountOn { name: _, on }
            | ConnectionActionRequest::AppOn {
                name: _,
                entry_id: _,
                on,
            } => {
                if *on {
                    Tap
                } else {
                    Everyday
                }
            }
            ConnectionActionRequest::Add {
                entry_id: _,
                values: _,
            }
            | ConnectionActionRequest::Remove { name: _ }
            | ConnectionActionRequest::SignIn { name: _ }
            | ConnectionActionRequest::CancelSignIn { name: _ }
            | ConnectionActionRequest::SignOut { name: _ }
            | ConnectionActionRequest::Check { name: _ }
            | ConnectionActionRequest::SetClient {
                vendor: _,
                entry_id: _,
                client_id: _,
                client_secret: _,
            }
            | ConnectionActionRequest::SetValues { name: _, values: _ }
            | ConnectionActionRequest::AddAccount { group: _, apps: _ }
            | ConnectionActionRequest::RetryAccount { key: _ }
            | ConnectionActionRequest::OtherClient { key: _ }
            | ConnectionActionRequest::CancelAccount { key: _ }
            | ConnectionActionRequest::AccountSignIn { name: _ }
            | ConnectionActionRequest::CheckAccount { name: _ }
            | ConnectionActionRequest::RemoveAccount { name: _ } => Tap,
        }),
        // A phone's own: the page's address and what the person's browser came back with would be
        // in Muse's hands. Its own way to an account is `AddAccount`, with their yes.
        HostRequest::PhoneSignIn { req, reply: _ } => trek(match req {
            PhoneSignInRequest::Begin { ask: _ }
            | PhoneSignInRequest::AnotherPort { attempt: _ }
            | PhoneSignInRequest::Finish {
                attempt: _,
                answer: _,
            }
            | PhoneSignInRequest::Cancel { attempt: _ } => Never,
        }),
        // Another Trek's agents': a start or a message in an agent's name, whose words would be
        // Muse's. Muse starts and messages threads as the person does, with `new_thread` and
        // `send`, which the table above holds to their classes.
        HostRequest::AgentThread { req, reply: _ } => {
            let AgentThreadRequest {
                thread,
                title: _,
                from: _,
                rules: _,
            } = req;
            project(Never, &thread.project_id)
        }
        HostRequest::AgentSend { req, reply: _ } => {
            let AgentSendRequest {
                thread_id,
                text: _,
                from: _,
                when: _,
            } = req;
            thread(Never, thread_id)
        }
        // Hardware addresses, and packets sent to the person's other computers: between their
        // computers only.
        HostRequest::WakeInfo { reply: _ }
        | HostRequest::WakePeers { req: _, reply: _ }
        | HostRequest::Wake { req: _, reply: _ } => trek(Never),
        // Which computer works on a thread is the person's to say, and only their other computers
        // ask for its files.
        HostRequest::CarryAsk { req: _, reply: _ }
        | HostRequest::CarryTake { req: _, reply: _ }
        | HostRequest::CarryState { req: _, reply: _ }
        | HostRequest::CarryBack { req: _, reply: _ }
        | HostRequest::CarryPiece { req: _, reply: _ }
        | HostRequest::CarryDone { req: _, reply: _ }
        | HostRequest::CarryStay { req: _, reply: _ }
        | HostRequest::CarryApart { req: _, reply: _ } => trek(Never),
        // So is where a bot runs.
        HostRequest::Schedule { req: _, reply: _ } => trek(Never),
        // Whose account the computer's agents run on is the person's to say.
        HostRequest::AgentSignIn { agent: _, reply: _ } => trek(Never),
        // What the person has drawn, before they've shown it to anyone.
        HostRequest::Designs { reply: _ }
        | HostRequest::Design { req: _, reply: _ }
        | HostRequest::DesignPicture { req: _, reply: _ } => trek(Never),
    }
}

/// The most any setting in `change` needs.
fn setting(change: &SettingsChange) -> Class {
    use Class::{Everyday, Tap};
    let SettingsChange {
        default_agent,
        default_model,
        default_effort,
        default_access,
        follow_up,
        notifications,
        push,
        push_when,
        push_server,
        new_push_topic,
        push_test,
        auto_settle_days,
        theme,
        resume_interrupted,
        continue_on_other_account,
        send_failed_checks,
        stay_reachable,
        last_selected,
    } = change;
    [
        when(theme.is_some(), Everyday),
        when(notifications.is_some(), Everyday),
        when(default_model.is_some(), Everyday),
        when(default_effort.is_some(), Everyday),
        // What the next thread runs on, and what it may do by itself.
        when(default_agent.is_some(), Tap),
        when(default_access.is_some(), Tap),
        when(follow_up.is_some(), Tap),
        // Where what the agents do is told.
        when(push.is_some(), Tap),
        when(push_when.is_some(), Tap),
        when(push_server.is_some(), Tap),
        when(*new_push_topic, Tap),
        when(*push_test, Tap),
        when(auto_settle_days.is_some(), Tap),
        // Work that goes on by itself, and on whose account.
        when(resume_interrupted.is_some(), Tap),
        when(continue_on_other_account.is_some(), Tap),
        when(send_failed_checks.is_some(), Tap),
        // Whether the computer sleeps.
        when(stay_reachable.is_some(), Tap),
        when(last_selected.is_some(), Tap),
    ]
    .into_iter()
    .max()
    .unwrap_or(Tap)
}

#[cfg(test)]
mod tests;
