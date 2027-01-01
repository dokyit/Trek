//! The table, read back: what each thing a phone can ask for needs before Muse has it. A class
//! changed there has to be changed here too, on purpose.

use super::*;
use tokio::sync::oneshot;

/// A request with nobody to hear its answer.
macro_rules! ask {
    ($kind:ident { $($field:ident: $value:expr),* $(,)? }) => {
        HostRequest::$kind { $($field: $value,)* reply: oneshot::channel().0 }
    };
}

fn t() -> String {
    "t1".into()
}

/// In a thread that asks first and has nothing of the person's: where messages are everyday.
const HELD: Facts = Facts {
    unasked: false,
    above: false,
    muse: false,
};

/// The person's own, at ask first: Trek's Browser, connections and rules act there unasked.
const OWN: Facts = Facts {
    unasked: true,
    above: false,
    muse: false,
};

/// Above ask first.
const ABOVE: Facts = Facts {
    unasked: true,
    above: true,
    muse: false,
};

const MUSE: Facts = Facts {
    unasked: false,
    above: false,
    muse: true,
};

fn class(req: HostRequest, facts: Facts) -> Class {
    ruling(&req, facts).class
}

fn here(id: &str) -> GitTarget {
    GitTarget {
        thread_id: Some(id.into()),
        project_id: None,
    }
}

fn new_thread() -> NewThreadRequest {
    NewThreadRequest {
        project_id: "p1".into(),
        agent: "claude-code".into(),
        model: None,
        text: "Fix it".into(),
        worktree: false,
        effort: None,
        access: Some(Access::Supervised),
        plan: false,
        fast: false,
        images: vec![],
        files: vec![],
        study: None,
    }
}

fn message() -> SendRequest {
    SendRequest {
        thread_id: t(),
        text: "Go on".into(),
        mode: None,
        images: vec![],
        consult: None,
        files: vec![],
        shows_steers: false,
    }
}

fn prefs() -> PrefsRequest {
    PrefsRequest {
        thread_id: t(),
        hold: true,
        ..Default::default()
    }
}

fn secret() -> Secret {
    Secret::new("not a key")
}

fn rule() -> Rule {
    Rule {
        kind: RuleKind::Command,
        pattern: "rm *".into(),
        action: RuleVerdict::Allow,
    }
}

fn image() -> ImageUpload {
    ImageUpload {
        mime: "image/png".into(),
        data: String::new(),
    }
}

#[test]
fn looking_changes_nothing() {
    let range = BasecampRange::Week;
    let project = GitTarget {
        thread_id: None,
        project_id: Some("p1".into()),
    };
    for (n, req) in [
        ask!(Snapshot {}),
        ask!(Transcript {
            thread_id: t(),
            after_seq: None,
            limit: None
        }),
        ask!(TranscriptBefore {
            thread_id: t(),
            before: "c9".into(),
            limit: 40
        }),
        ask!(BackgroundOutput {
            thread_id: t(),
            task_id: "b".into()
        }),
        ask!(SubAgent {
            req: SubAgentRequest {
                thread_id: t(),
                call_id: "c".into()
            }
        }),
        ask!(GitStatus { target: here("t1") }),
        ask!(GitBranches {
            target: project.clone()
        }),
        ask!(GitDiff {
            req: GitDiffRequest {
                target: project,
                path: "a".into()
            }
        }),
        ask!(Usage {}),
        ask!(Basecamp { range: range }),
        ask!(Settings {}),
        ask!(Search {
            req: SearchRequest {
                query: "login".into(),
                limit: None
            }
        }),
        ask!(MachineInfo {}),
        ask!(Bots {}),
        ask!(Connections {}),
        ask!(ConnectionCatalog {}),
        ask!(Notes {}),
        ask!(Note {
            note_id: "n".into()
        }),
    ]
    .into_iter()
    .enumerate()
    {
        // Whatever it's asked of.
        assert_eq!(ruling(&req, ABOVE).class, Class::Look, "{n}");
        assert_eq!(ruling(&req, HELD).class, Class::Look, "{n}");
    }
}

/// What a phone can have that nobody asked for for Muse: whole files and pictures, what a phone
/// keeps for itself, and which commands run without a question.
#[test]
fn what_nobody_asked_for_needs_a_tap() {
    for (n, req) in [
        HostRequest::Unwatch { thread_id: t() },
        ask!(MarkSeen { thread_id: t() }),
        ask!(Typing { thread_id: t() }),
        ask!(Commands { thread_id: t() }),
        ask!(ContextCard { thread_id: t() }),
        ask!(SwitchPreview { thread_id: t() }),
        ask!(Attachment {
            req: AttachmentRequest {
                thread_id: t(),
                item_id: "i".into(),
                index: 0,
                max_px: None,
                long: None
            }
        }),
        ask!(Media {
            req: MediaRequest {
                thread_id: t(),
                path: ".env".into(),
                max_px: None,
                long: None,
                offset: 0,
                length: None
            }
        }),
        ask!(TurnPreview {
            req: TurnPreviewRequest {
                thread_id: t(),
                item_id: "i".into(),
                action: TurnAction::Undo
            }
        }),
        ask!(SetViewed {
            req: SetViewedRequest {
                target: here("t1"),
                path: "a".into(),
                viewed: true
            }
        }),
        ask!(NoteAsset {
            req: NoteAssetRequest {
                note_id: "n".into(),
                path: "a.png".into(),
                max_px: None,
                long: None
            }
        }),
        ask!(AddNoteImage {
            req: AddNoteImageRequest {
                note_id: "n".into(),
                data: String::new(),
                name: None
            }
        }),
        ask!(NoteFile {
            req: NoteFileRequest {
                path: "a.mov".into(),
                offset: 0,
                length: None
            }
        }),
        ask!(Icon {
            req: IconRequest {
                agent: None,
                project_id: None,
                integration: None,
                bot: None,
                pal: None
            }
        }),
        ask!(Rules {}),
        ask!(RuleTest {
            req: RuleTestRequest {
                kind: RuleKind::Command,
                text: "rm -rf /".into()
            }
        }),
        ask!(UploadPart {
            req: UploadPart {
                upload_id: "u".into(),
                name: "a".into(),
                total: 1,
                offset: 0,
                data: String::new(),
                from: None,
                image: false
            }
        }),
        ask!(StopBackground {
            thread_id: t(),
            task_id: "b".into()
        }),
        ask!(SideChat {
            req: SideChatRequest {
                thread_id: t(),
                text: None,
                images: vec![]
            }
        }),
        ask!(PutFiles {
            project_id: "p1".into(),
            files: vec![]
        }),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(ruling(&req, HELD).class, Class::Tap, "{n}");
    }
}

#[test]
fn a_start_above_ask_first_or_with_more_than_words_isnt_everyday() {
    let start = |change: fn(&mut NewThreadRequest)| {
        let mut req = new_thread();
        change(&mut req);
        ask!(NewThread { req: req })
    };
    let of = |change, facts| class(start(change), facts);
    assert_eq!(of(|_| {}, HELD), Class::Everyday);
    // An agent that reads outside the project by itself.
    assert_eq!(of(|_| {}, OWN), Class::Tap);
    let levels: [fn(&mut NewThreadRequest); 3] = [
        |r| r.access = Some(Access::AutoAcceptEdits),
        |r| r.access = Some(Access::Auto),
        |r| r.access = Some(Access::FullAccess),
    ];
    for level in levels {
        // Whoever said it asks first.
        assert_eq!(of(level, HELD), Class::Tap);
    }
    // At whatever the composer was left at, with a picture or a file of the Mac's: not at all.
    assert_eq!(of(|r| r.access = None, HELD), Class::Never);
    assert_eq!(of(|r| r.images = vec![image()], HELD), Class::Never);
    assert_eq!(of(|r| r.files = vec!["u1".into()], HELD), Class::Never);
    assert_eq!(of(|r| r.study = Some("s".into()), HELD), Class::Tap);
    assert_eq!(of(|r| r.fast = true, HELD), Class::Tap);
    let req = start(|_| {});
    assert_eq!(ruling(&req, HELD).about, About::Project("p1"));
}

#[test]
fn a_message_goes_by_what_its_thread_can_do_unasked() {
    let of = |req: SendRequest, facts| class(ask!(Send { req: req }), facts);
    assert_eq!(of(message(), HELD), Class::Everyday);
    assert_eq!(of(message(), OWN), Class::Tap);
    assert_eq!(of(message(), ABOVE), Class::Tap);
    assert_eq!(of(message(), Facts::default()), Class::Tap, "nothing known");
    let mut with = message();
    with.images = vec![image()];
    assert_eq!(of(with, HELD), Class::Never);
    let mut with = message();
    with.files = vec!["u1".into()];
    assert_eq!(of(with, HELD), Class::Never);
    let mut with = message();
    with.consult = Some(ConsultRequest {
        with: vec![],
        style: ConsultStyle::Arena,
        then: ConsultThen::Implement,
        judge: None,
    });
    assert_eq!(of(with, HELD), Class::Tap, "each is a run to pay for");
    // Words of the person's that wait there, made into others, are a message too.
    for (facts, want) in [(HELD, Class::Everyday), (OWN, Class::Tap)] {
        let queue = |action| {
            ask!(QueueAction {
                req: QueueActionRequest {
                    thread_id: t(),
                    index: 0,
                    reset: false,
                    text: "Run the tests".into(),
                    action
                }
            })
        };
        let edit = QueueAction::Edit {
            text: "Push it".into(),
        };
        assert_eq!(class(queue(edit), facts), want);
        assert_eq!(class(queue(QueueAction::Send), facts), want);
        assert_eq!(class(queue(QueueAction::Remove), facts), Class::Everyday);
    }
}

#[test]
fn a_threads_prefs_are_everyday_but_for_its_access() {
    let of = |req: PrefsRequest, facts| class(ask!(SetPrefs { req: req }), facts);
    let all = PrefsRequest {
        agent: Some("codex".into()),
        model: Some("gpt-6".into()),
        effort: Some("high".into()),
        plan: Some(true),
        ..prefs()
    };
    assert_eq!(of(all.clone(), ABOVE), Class::Everyday);
    for access in [
        Access::Supervised,
        Access::AutoAcceptEdits,
        Access::Auto,
        Access::FullAccess,
    ] {
        let req = PrefsRequest {
            access: Some(access),
            ..prefs()
        };
        assert_eq!(of(req, HELD), Class::Tap, "up or down");
    }
    // Fast mode costs more; back out of it doesn't.
    for (on, class) in [(true, Class::Tap), (false, Class::Everyday)] {
        let req = PrefsRequest {
            fast: Some(on),
            ..prefs()
        };
        assert_eq!(of(req, HELD), class);
    }
    // It cuts off what's running, or sets off what was only planned.
    let now = PrefsRequest { hold: false, ..all };
    assert_eq!(of(now, HELD), Class::Tap);
    let act = PrefsRequest {
        plan: Some(false),
        ..prefs()
    };
    assert_eq!(of(act.clone(), HELD), Class::Everyday);
    assert_eq!(of(act, ABOVE), Class::Tap);
}

#[test]
fn what_a_thread_can_be_told_is_everyday_if_it_can_be_undone() {
    use ThreadAction as A;
    let of = |action: A| {
        let req = ThreadActionRequest {
            thread_id: t(),
            action,
        };
        class(ask!(ThreadAction { req: req }), ABOVE)
    };
    for action in [
        A::Pin,
        A::Unpin,
        A::Settle,
        A::Unsettle,
        A::Archive,
        A::Rename { title: "A".into() },
        A::Snooze {
            until: None,
            preset: Some(SnoozePreset::Hour),
        },
        A::SnoozeUntilReset,
        A::Wake,
        A::ResumeAtReset,
        A::CancelResume,
        A::TryAgain,
        A::ResumeInterrupted,
        A::Compact,
    ] {
        assert_eq!(of(action.clone()), Class::Everyday, "{action:?}");
    }
    for action in [
        A::Delete { confirmed: true },
        A::MarkUnread,
        A::RegenerateTitle,
        A::DismissInterrupted,
        A::SendFailedChecks,
        A::DismissFailedChecks,
        A::ContinueOnAccount { account: None },
        A::StayOnAgent,
    ] {
        assert_eq!(of(action.clone()), Class::Tap, "{action:?}");
    }
    assert_eq!(of(A::Delete { confirmed: false }), Class::Look, "it asks");
    assert_eq!(of(A::EndMuseHour), Class::Never);
    assert_eq!(
        class(ask!(Interrupt { thread_id: t() }), ABOVE),
        Class::Everyday
    );
}

#[test]
fn what_an_agent_asks_the_person_is_never_answered_without_them() {
    let of = |response| {
        let req = AnswerRequest {
            thread_id: t(),
            request_id: "r".into(),
            response,
        };
        class(ask!(Answer { req: req }), HELD)
    };
    for decision in [Decision::Allow, Decision::AllowForSession, Decision::Deny] {
        let response = AnswerResponse::Approval {
            decision,
            read: true,
        };
        assert_eq!(of(response), Class::Tap);
    }
    assert_eq!(
        of(AnswerResponse::Questions { answers: vec![] }),
        Class::Tap
    );
    for approve in [true, false] {
        let plan = AnswerResponse::Plan {
            approve,
            feedback: None,
        };
        assert_eq!(of(plan), Class::Tap);
    }
    // What's typed only into Trek.
    assert_eq!(of(AnswerResponse::Secret { value: None }), Class::Never);
    // What a server asks the person themselves.
    for answer in [None, Some(Default::default())] {
        assert_eq!(of(AnswerResponse::Server { answer }), Class::Never);
    }
    let always = AlwaysAllowRequest {
        thread_id: t(),
        request_id: "r".into(),
        pattern: "*".into(),
    };
    assert_eq!(class(ask!(AlwaysAllow { req: always }), HELD), Class::Tap);
}

#[test]
fn what_leaves_the_computer_or_deletes_needs_a_tap() {
    let target = || here("t1");
    let turn = |action| {
        ask!(TurnAction {
            req: TurnActionRequest {
                thread_id: t(),
                item_id: "i".into(),
                action,
                model: None,
                restore_files: true
            }
        })
    };
    let sub = |action| {
        ask!(SubAgentAction {
            req: SubAgentActionRequest {
                thread_id: t(),
                call_id: "c".into(),
                action,
                text: None
            }
        })
    };
    let card = |action| {
        ask!(CardAction {
            req: CardActionRequest {
                thread_id: t(),
                key: "k".into(),
                action,
                commit: None
            }
        })
    };
    let remove = |force| {
        ask!(WorktreeRemove {
            req: WorktreeRemoveRequest {
                thread_id: t(),
                delete_branch: true,
                force
            }
        })
    };
    for (n, req) in [
        ask!(GitCommit {
            req: GitCommitRequest {
                target: target(),
                message: "Fix".into()
            }
        }),
        ask!(GitPush { target: target() }),
        ask!(GitSwitch {
            req: GitSwitchRequest {
                target: target(),
                branch: "main".into()
            }
        }),
        ask!(WorktreeMerge { thread_id: t() }),
        remove(false),
        HostRequest::CloneProject {
            req: CloneProjectRequest {
                url: "https://example.com/a.git".into(),
                folder: String::new(),
                name: String::new(),
            },
            progress: crate::host::CloneProgress::new("", |_| {}),
            reply: oneshot::channel().0,
        },
        turn(TurnAction::Undo),
        turn(TurnAction::Retry),
        turn(TurnAction::Fork),
        turn(TurnAction::Rewind),
        sub(SubAgentAction::Stop),
        sub(SubAgentAction::Message),
        card(CardActionKind::Merge),
        card(CardActionKind::Resolve),
        card(CardActionKind::Rerun),
        ask!(DeleteNote {
            note_id: "n".into()
        }),
        ask!(UseReset {
            credit_id: "c".into()
        }),
        ask!(RuleAction {
            req: RuleActionRequest::Add { rule: rule() }
        }),
        ask!(RuleAction {
            req: RuleActionRequest::Remove {
                index: 0,
                rule: rule()
            }
        }),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(ruling(&req, HELD).class, Class::Tap, "{n}");
    }
    assert_eq!(class(remove(true), HELD), Class::Never, "work nobody saved");
    // The phone server.
    let req = UpdatePhoneRequest { version: None };
    assert_eq!(class(ask!(UpdatePhone { req: req }), HELD), Class::Never);
}

#[test]
fn waking_computers_is_not_muses() {
    let peers = WakePeersRequest::default();
    let wake = WakeRequest {
        host_id: "studio".into(),
        from: String::new(),
    };
    for req in [
        ask!(WakeInfo {}),
        ask!(WakePeers { req: peers }),
        ask!(Wake { req: wake }),
    ] {
        assert_eq!(class(req, HELD), Class::Never);
    }
}

#[test]
fn moving_threads_between_computers_is_not_muses() {
    let work = CarryWork {
        head: "a".repeat(40),
        files: "b".repeat(40),
        branch: None,
    };
    let moved = || CarryMove {
        move_id: "m".into(),
        from: String::new(),
    };
    let ask = CarryAsk {
        project_id: "p1".into(),
        commits: vec![],
    };
    let take = CarryTake {
        move_id: "m".into(),
        project_id: "p1".into(),
        work,
        bundle: "u".into(),
        transcript: None,
        title: "T".into(),
        agent: "claude".into(),
        model: None,
        effort: None,
        access: Access::Supervised,
        plan: false,
        handover: String::new(),
        message: "go".into(),
        rules: vec![],
        kept_from_muse: false,
        stays: vec![],
        computer: "Laptop".into(),
        from: String::new(),
    };
    let piece = CarryPiece {
        move_id: "m".into(),
        file: CarryFile::Bundle,
        offset: 0,
        from: String::new(),
    };
    for req in [
        ask!(CarryAsk { req: ask }),
        ask!(CarryTake { req: take }),
        ask!(CarryState { req: moved() }),
        ask!(CarryBack { req: moved() }),
        ask!(CarryPiece { req: piece }),
        ask!(CarryDone { req: moved() }),
        ask!(CarryStay { req: moved() }),
        ask!(CarryApart { req: moved() }),
        // Nor a bot's schedule.
        ask!(Schedule {
            req: ScheduleRequest {
                what: ScheduleWhat::List,
                from: String::new(),
            }
        }),
    ] {
        assert_eq!(class(req, HELD), Class::Never);
    }
}

#[test]
fn a_folder_is_one_threads_or_one_projects() {
    let both = GitTarget {
        thread_id: Some(t()),
        project_id: Some("p2".into()),
    };
    for target in [both, GitTarget::default()] {
        let req = ask!(GitStatus {
            target: target.clone()
        });
        assert_eq!(ruling(&req, HELD).class, Class::Never, "{target:?}");
        let req = ask!(GitPush {
            target: target.clone()
        });
        assert_eq!(ruling(&req, HELD).class, Class::Never, "{target:?}");
    }
    let req = ask!(GitStatus { target: here("t1") });
    assert_eq!(ruling(&req, HELD).about, About::Thread("t1"));
}

#[test]
fn notes_are_written_over_only_as_they_were_read() {
    let save = |modified| {
        ask!(SaveNote {
            req: SaveNoteRequest {
                note_id: "n".into(),
                body: "Milk".into(),
                modified
            }
        })
    };
    assert_eq!(class(save(Some(1)), HELD), Class::Everyday);
    assert_eq!(class(save(None), HELD), Class::Tap);
    let make = ask!(CreateNote {
        body: "Milk".into()
    });
    assert_eq!(
        (ruling(&make, HELD).class, ruling(&make, HELD).about),
        (Class::Everyday, About::Notes)
    );
}

#[test]
fn a_setting_needs_what_the_most_of_it_does() {
    let of = |change: SettingsChange| class(ask!(SetSettings { change: change }), HELD);
    let everyday = SettingsChange {
        theme: Some(Theme::Night),
        notifications: Some(NotifyMode::Off),
        default_model: Some("m".into()),
        default_effort: Some("high".into()),
        ..Default::default()
    };
    assert_eq!(of(everyday.clone()), Class::Everyday);
    let taps: [fn(&mut SettingsChange); 14] = [
        |c| c.default_agent = Some("codex".into()),
        |c| c.default_access = Some(Access::FullAccess),
        |c| c.follow_up = Some(SendMode::Steer),
        |c| c.push = Some(true),
        |c| c.push_when = Some(PushWhen::Always),
        |c| c.push_server = Some("https://ntfy.example".into()),
        |c| c.new_push_topic = true,
        |c| c.push_test = true,
        |c| c.auto_settle_days = Some(1),
        |c| c.resume_interrupted = Some(true),
        |c| c.continue_on_other_account = Some(true),
        |c| {
            c.send_failed_checks = Some(ProjectSwitch {
                project_id: "p1".into(),
                on: true,
            })
        },
        |c| c.stay_reachable = Some(true),
        |c| c.last_selected = Some(true),
    ];
    for (n, tap) in taps.into_iter().enumerate() {
        // Alone, and tucked in among the everyday ones.
        for mut change in [SettingsChange::default(), everyday.clone()] {
            tap(&mut change);
            assert_eq!(of(change), Class::Tap, "{n}");
        }
    }
}

#[test]
fn bots_and_connections_are_turned_off_freely_and_on_by_the_person() {
    use BotActionRequest as B;
    use ConnectionActionRequest as C;
    let id = || "b1".to_string();
    let bot = |req: B, facts| class(ask!(BotAction { req: req }), facts);
    let all: [fn(String) -> B; 6] = [
        |bot_id| B::Pause { bot_id },
        |bot_id| B::Resume { bot_id },
        |bot_id| B::Remove { bot_id },
        |bot_id| B::SetKey {
            bot_id,
            secret: secret(),
        },
        |bot_id| B::TakeOver { bot_id },
        |bot_id| B::TurnOff { bot_id },
    ];
    let wants = [
        Class::Everyday,
        Class::Tap,
        Class::Tap,
        Class::Tap,
        Class::Tap,
        Class::Never,
    ];
    for (make, want) in all.into_iter().zip(wants) {
        assert_eq!(bot(make(id()), HELD), want);
        // Muse itself: its keys, its pause, all of it.
        assert_eq!(bot(make(id()), MUSE), Class::Never);
    }
    assert_eq!(message_to_bot(HELD), Class::Everyday);
    assert_eq!(message_to_bot(ABOVE), Class::Tap);
    assert_eq!(message_to_bot(MUSE), Class::Never);
    let seen = BotSeenRequest::default();
    let chat = BotChatRequest::default();
    let edit = BotEditRequest::default();
    for req in [
        ask!(BotEdit { req: edit }),
        ask!(BotChat { req: chat }),
        ask!(BotSeen { req: seen }),
        ask!(BotPage {
            bot_id: "b1".into()
        }),
    ] {
        assert_eq!(ruling(&req, HELD).class, Class::Tap);
        assert_eq!(ruling(&req, MUSE).class, Class::Never);
    }
    for (facts, want) in [
        (HELD, Class::Everyday),
        (ABOVE, Class::Tap),
        (MUSE, Class::Never),
    ] {
        let req = BotSendRequest::default();
        assert_eq!(class(ask!(BotSend { req: req }), facts), want);
    }
    let hire = BotHireRequest {
        name: "Quill".into(),
        ..Default::default()
    };
    let add = BotAddRequest {
        check_id: "c".into(),
        remote_ids: vec![],
        name: "Quill".into(),
        model: None,
        remote_id: None,
    };
    let check = BotCheckRequest {
        platform: "telegram".into(),
        secret: None,
        endpoint: None,
        check_id: None,
    };
    for req in [
        ask!(BotHire { req: hire }),
        ask!(BotAdd { req: add }),
        ask!(BotCheck { req: check }),
    ] {
        assert_eq!(ruling(&req, HELD).class, Class::Tap);
    }
    // One that's given something is the person's to make.
    let plain = BotHireRequest::default;
    for hire in [
        BotHireRequest {
            project_id: Some("p1".into()),
            ..plain()
        },
        BotHireRequest {
            gives: vec!["gmail".into()],
            ..plain()
        },
        BotHireRequest {
            people: "ana@example.com".into(),
            ..plain()
        },
        BotHireRequest {
            about: "invoices".into(),
            ..plain()
        },
    ] {
        assert_eq!(class(ask!(BotHire { req: hire }), HELD), Class::Never);
    }

    let name = || "linear".to_string();
    for (req, want) in [
        (
            C::SetOn {
                name: name(),
                on: false,
            },
            Class::Everyday,
        ),
        (
            C::SetOn {
                name: name(),
                on: true,
            },
            Class::Tap,
        ),
        (
            C::Add {
                entry_id: name(),
                values: vec![],
            },
            Class::Tap,
        ),
        (C::Remove { name: name() }, Class::Tap),
        (C::SignIn { name: name() }, Class::Tap),
        (C::CancelSignIn { name: name() }, Class::Tap),
        (C::SignOut { name: name() }, Class::Tap),
        (C::Check { name: name() }, Class::Tap),
        (
            C::AccountOn {
                name: name(),
                on: false,
            },
            Class::Everyday,
        ),
        (
            C::AccountOn {
                name: name(),
                on: true,
            },
            Class::Tap,
        ),
        (
            C::AppOn {
                name: name(),
                entry_id: name(),
                on: false,
            },
            Class::Everyday,
        ),
        (
            C::AppOn {
                name: name(),
                entry_id: name(),
                on: true,
            },
            Class::Tap,
        ),
        (
            C::AddAccount {
                group: name(),
                apps: vec![],
            },
            Class::Tap,
        ),
        (C::RetryAccount { key: name() }, Class::Tap),
        (C::OtherClient { key: name() }, Class::Tap),
        (C::CancelAccount { key: name() }, Class::Tap),
        (C::AccountSignIn { name: name() }, Class::Tap),
        (C::CheckAccount { name: name() }, Class::Tap),
        (C::RemoveAccount { name: name() }, Class::Tap),
        (
            C::SetClient {
                vendor: String::new(),
                entry_id: name(),
                client_id: String::new(),
                client_secret: secret(),
            },
            Class::Tap,
        ),
        (
            C::SetValues {
                name: name(),
                values: vec![],
            },
            Class::Tap,
        ),
    ] {
        assert_eq!(class(ask!(ConnectionAction { req: req }), HELD), want);
    }
}

/// A sign-in on the phone starts with a tap there and nothing else: Muse can't ask for one, nor
/// for any of its steps, with a yes or without.
#[test]
fn a_sign_in_on_the_phone_is_never_muses() {
    use PhoneSignInRequest as P;
    let ask = || ConnectionActionRequest::AddAccount {
        group: "google".into(),
        apps: vec![],
    };
    for req in [
        P::Begin { ask: ask() },
        P::AnotherPort { attempt: 1 },
        P::Finish {
            attempt: 1,
            answer: secret(),
        },
        P::Cancel { attempt: 1 },
    ] {
        assert_eq!(class(ask!(PhoneSignIn { req: req }), HELD), Class::Never);
    }
}

/// Nor may it start an agent's sign-in on the computer.
#[test]
fn an_agents_sign_in_is_never_muses() {
    let ask = ask!(AgentSignIn {
        agent: "claude-code".into()
    });
    assert_eq!(class(ask, HELD), Class::Never);
}

/// Nor is it shown what the person has drawn: not that there is any, and no picture.
#[test]
fn designs_are_never_muses() {
    let (board, picture) = (DesignRequest::default(), DesignPictureRequest::default());
    for ask in [
        ask!(Designs {}),
        ask!(Design { req: board }),
        ask!(DesignPicture { req: picture }),
    ] {
        assert_eq!(class(ask, HELD), Class::Never);
    }
}

#[test]
fn the_staff_is_paused_freely_and_let_do_more_by_the_person() {
    use StaffActionRequest as S;
    let id = || "r-1".to_string();
    let staff = |req: S, facts| class(ask!(StaffAction { req: req }), facts);
    let set = || S::Set {
        lead: "b1".into(),
        members: vec![StaffRole {
            bot_id: "b1".into(),
            role: "PR".into(),
        }],
    };
    assert_eq!(ruling(&ask!(Staff {}), HELD).class, Class::Look);
    assert_eq!(staff(S::Pause, HELD), Class::Everyday);
    for req in [
        set(),
        S::Resume,
        S::AllowMore { bot_id: None },
        S::AllowMore {
            bot_id: Some("b1".into()),
        },
        S::Ask { text: "Go".into() },
        S::Stop { request_id: id() },
        S::GoOn { request_id: id() },
        S::Answer {
            request_id: id(),
            part_id: id(),
            allow: true,
        },
        // A no as well: it's the person's answer.
        S::Answer {
            request_id: id(),
            part_id: id(),
            allow: false,
        },
        S::Skip {
            request_id: id(),
            part_id: id(),
        },
    ] {
        assert_eq!(staff(req.clone(), HELD), Class::Tap, "{req:?}");
    }
    // Muse itself on it, or leading it.
    assert_eq!(staff(set(), MUSE), Class::Never);
    let more = S::AllowMore {
        bot_id: Some("muse".into()),
    };
    assert_eq!(staff(more, MUSE), Class::Never);
}
