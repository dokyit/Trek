//! The wire format, checked against the literal examples in `docs/MOBILE.md`.

use serde_json::{Value, json};
use trek_remote::*;

fn value(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

/// Parse `line` as a client message, re-serialize it and compare with the original JSON.
fn client_round_trip(line: &str) -> ClientEnvelope {
    let env: ClientEnvelope = serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    assert_eq!(
        serde_json::to_value(&env).unwrap(),
        value(line),
        "client round trip of {line}"
    );
    env
}

fn server_round_trip(line: &str) -> ServerEnvelope {
    let env: ServerEnvelope = serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    assert_eq!(
        serde_json::to_value(&env).unwrap(),
        value(line),
        "server round trip of {line}"
    );
    env
}

fn item_round_trip(line: &str) -> Item {
    let item: Item = serde_json::from_str(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    assert_eq!(
        serde_json::to_value(&item).unwrap(),
        value(line),
        "item round trip of {line}"
    );
    item
}

#[test]
fn spec_handshake_messages() {
    let pair = client_round_trip(
        r#"{"type":"pair","id":"1","protocol":1,"code":"K7Q2-9XMV","device_id":"6F1C…","device_name":"Jordan's iPhone","app_version":"0.1.0"}"#,
    );
    assert_eq!(pair.id.as_deref(), Some("1"));
    assert_eq!(
        pair.msg,
        ClientMessage::Pair {
            protocol: 1,
            code: "K7Q2-9XMV".into(),
            device_id: "6F1C…".into(),
            device_name: "Jordan's iPhone".into(),
            app_version: Some("0.1.0".into()),
            platform: None,
            can: vec![],
        }
    );
    let hello = client_round_trip(
        r#"{"type":"hello","id":"1","protocol":1,"device_id":"6F1C…","token":"q3t…","app_version":"0.1.0"}"#,
    );
    assert!(
        matches!(hello.msg, ClientMessage::Hello { protocol: 1, ref token, .. } if token == "q3t…")
    );

    // What the app can do that an older one couldn't.
    let hello = client_round_trip(
        r#"{"type":"hello","id":"1","protocol":1,"device_id":"6F1C…","token":"q3t…","app_version":"0.1.0","can":["allow_muse"]}"#,
    );
    assert!(
        matches!(hello.msg, ClientMessage::Hello { ref can, .. } if can == &[trek_remote::can::ALLOW_MUSE])
    );

    let paired = server_round_trip(
        r#"{"type":"paired","re":"1","protocol":1,"token":"q3t…","host":{"id":"7f3c…","name":"Jordan's MacBook Pro","version":"0.3.2"}}"#,
    );
    assert_eq!(paired.re.as_deref(), Some("1"));
    server_round_trip(
        r#"{"type":"welcome","re":"1","protocol":1,"host":{"id":"7f3c…","name":"Jordan's MacBook Pro","version":"0.3.2"}}"#,
    );
}

const SPEC_SNAPSHOT: &str = r#"{"type":"snapshot",
 "threads":[{
   "id":"01J…","title":"Fix the flaky auth test",
   "project":{"id":"p1","name":"trek-api","hue":212,"monogram":"TR"},
   "agent":{"key":"claude-code","name":"Claude Code"},
   "model":"claude-opus-5-5","model_label":"Opus 5.5",
   "run_state":"needs-you",
   "needs":{"kind":"approval","text":"Run `cargo test -p auth`"},
   "section":"inbox","unseen":true,"pinned":false,
   "branch":"fix/auth-flake","worktree":true,
   "activity":"Running cargo test","working_since":null,
   "updated_at":1791020400000,"additions":42,"deletions":7}],
 "projects":[{"id":"p1","name":"trek-api","hue":212,"monogram":"TR","branch":"main","is_repo":true}],
 "agents":[{"key":"claude-code","name":"Claude Code","default_model":"claude-opus-5-5",
            "models":[{"id":"claude-opus-5-5","label":"Opus 5.5"},{"id":"claude-sonnet-5-5","label":"Sonnet 5.5"}]}]}"#;

#[test]
fn spec_snapshot() {
    let env = server_round_trip(SPEC_SNAPSHOT);
    let ServerMessage::Snapshot(snapshot) = env.msg else {
        panic!("not a snapshot")
    };
    let t = &snapshot.threads[0];
    assert_eq!(t.run_state, RunState::NeedsYou);
    assert_eq!(t.section, Section::Inbox);
    assert_eq!(t.needs.as_ref().unwrap().kind, NeedsKind::Approval);
    assert_eq!(t.updated_at, 1_791_020_400_000);
    assert_eq!(snapshot.agents[0].models.len(), 2);
    assert!(snapshot.projects[0].is_repo);

    // The thread on its own, as a `thread` upsert.
    let thread_line =
        json!({"type": "thread", "thread": value(SPEC_SNAPSHOT)["threads"][0].clone()}).to_string();
    server_round_trip(&thread_line);
    server_round_trip(r#"{"type":"thread_removed","thread_id":"01J…"}"#);
}

#[test]
fn thread_summary_serializes_like_the_spec() {
    let thread = ThreadSummary {
        id: "01J".into(),
        title: "Fix the flaky auth test".into(),
        project: ProjectRef {
            id: "p1".into(),
            name: "trek-api".into(),
            hue: 212,
            monogram: "TA".into(),
            icon: None,
        },
        agent: AgentRef {
            key: "claude-code".into(),
            name: "Claude Code".into(),
            logo: None,
            icon: None,
        },
        model: Some("claude-opus-5-5".into()),
        model_label: Some("Opus 5.5".into()),
        run_state: RunState::NeedsYou,
        needs: Some(Needs {
            kind: NeedsKind::Approval,
            text: "Run `cargo test -p auth`".into(),
        }),
        section: Section::Inbox,
        unseen: true,
        pinned: false,
        branch: Some("fix/auth-flake".into()),
        worktree: true,
        activity: None,
        working_since: None,
        updated_at: 1_791_020_400_000,
        additions: 42,
        deletions: 7,
        effort: Some("high".into()),
        access: Some(Access::Auto),
        plan: false,
        ..Default::default()
    };
    let v = serde_json::to_value(&thread).unwrap();
    assert_eq!(v["run_state"], "needs-you");
    assert_eq!(
        v["needs"],
        json!({"kind": "approval", "text": "Run `cargo test -p auth`"})
    );
    assert_eq!(v["section"], "inbox");
    assert_eq!(v["working_since"], Value::Null);
    assert_eq!(v["activity"], Value::Null);
    assert_eq!(v["updated_at"], json!(1_791_020_400_000i64));
    assert_eq!(v["project"]["hue"], 212);
    assert_eq!(v["agent"]["key"], "claude-code");

    for (state, text) in [
        (RunState::Idle, "idle"),
        (RunState::Working, "working"),
        (RunState::NeedsYou, "needs-you"),
        (RunState::Failed, "failed"),
    ] {
        assert_eq!(serde_json::to_value(state).unwrap(), text);
    }
    for (section, text) in [
        (Section::Pinned, "pinned"),
        (Section::Inbox, "inbox"),
        (Section::Working, "working"),
        (Section::Snoozed, "snoozed"),
        (Section::Settled, "settled"),
    ] {
        assert_eq!(serde_json::to_value(section).unwrap(), text);
    }
    for kind in ["approval", "question", "plan", "failed", "limit"] {
        let k: NeedsKind = serde_json::from_value(json!(kind)).unwrap();
        assert_eq!(serde_json::to_value(k).unwrap(), kind);
    }

    // Minimal rows from a sloppy peer still parse.
    let minimal: ThreadSummary = serde_json::from_value(json!({
        "id": "t", "title": "T",
        "project": {"id": "p", "name": "P", "hue": 1, "monogram": "P"},
        "agent": {"key": "codex", "name": "Codex"},
        "run_state": "idle", "section": "settled",
    }))
    .unwrap();
    assert_eq!(minimal.model, None);
    assert_eq!(minimal.needs, None);
    assert!(!minimal.unseen);
}

#[test]
fn spec_transcript_messages() {
    let sub =
        client_round_trip(r#"{"type":"subscribe","id":"7","thread_id":"01J…","after_seq":null}"#);
    assert_eq!(
        sub.msg,
        ClientMessage::Subscribe {
            thread_id: "01J…".into(),
            after_seq: None,
            limit: None
        }
    );
    let sub: ClientEnvelope =
        serde_json::from_str(r#"{"type":"subscribe","thread_id":"t","after_seq":5}"#).unwrap();
    assert_eq!(
        sub.msg,
        ClientMessage::Subscribe {
            thread_id: "t".into(),
            after_seq: Some(5),
            limit: None
        }
    );
    let sub: ClientEnvelope =
        serde_json::from_str(r#"{"type":"subscribe","thread_id":"t"}"#).unwrap();
    assert_eq!(
        sub.msg,
        ClientMessage::Subscribe {
            thread_id: "t".into(),
            after_seq: None,
            limit: None
        }
    );
    client_round_trip(r#"{"type":"unsubscribe","thread_id":"01J…"}"#);

    server_round_trip(
        r#"{"type":"transcript","re":"7","thread_id":"01J…","reset":true,"seq":118,"items":[]}"#,
    );
    server_round_trip(
        r#"{"type":"transcript","re":"7","thread_id":"01J…","reset":false,"seq":2,"items":[{"id":"a1","seq":1,"at":1791020000000,"kind":"user","text":"hi","images":0}]}"#,
    );
    server_round_trip(
        r#"{"type":"item","thread_id":"01J…","item":{"id":"a6","seq":6,"at":null,"kind":"assistant","text":"The race is in **`refresh()`**…","streaming":false}}"#,
    );
    server_round_trip(r#"{"type":"transcript_reset","thread_id":"01J…"}"#);
}

#[test]
fn long_transcripts_and_turn_actions() {
    let sub = client_round_trip(
        r#"{"type":"subscribe","id":"7","thread_id":"t","after_seq":null,"limit":200}"#,
    );
    assert_eq!(
        sub.msg,
        ClientMessage::Subscribe {
            thread_id: "t".into(),
            after_seq: None,
            limit: Some(200)
        }
    );
    server_round_trip(
        r#"{"type":"transcript","re":"7","thread_id":"t","reset":true,"seq":118,"items":[],"more":true}"#,
    );
    // `more` is left out when false, and missing reads as false.
    let t = server_round_trip(
        r#"{"type":"transcript","thread_id":"t","reset":true,"seq":1,"items":[]}"#,
    );
    assert!(matches!(
        t.msg,
        ServerMessage::Transcript { more: false, .. }
    ));

    let before = client_round_trip(
        r#"{"type":"transcript_before","id":"8","thread_id":"t","before":"i340","limit":200}"#,
    );
    assert_eq!(
        before.msg,
        ClientMessage::TranscriptBefore {
            thread_id: "t".into(),
            before: "i340".into(),
            limit: 200
        }
    );
    assert!(
        before.msg.is_query(),
        "a read: it doesn't wait behind actions"
    );
    server_round_trip(
        r#"{"type":"transcript_page","re":"8","thread_id":"t","items":[{"id":"i139","seq":4,"at":null,"kind":"notice","text":"Interrupted"}],"more":true}"#,
    );
    server_round_trip(
        r#"{"type":"transcript_page","re":"8","thread_id":"t","items":[],"more":false}"#,
    );

    let undo = client_round_trip(
        r#"{"type":"turn_action","id":"9","thread_id":"t","item_id":"i12","action":"undo","restore_files":true}"#,
    );
    assert_eq!(
        undo.msg,
        ClientMessage::TurnAction(TurnActionRequest {
            thread_id: "t".into(),
            item_id: "i12".into(),
            action: TurnAction::Undo,
            model: None,
            restore_files: true
        })
    );
    client_round_trip(
        r#"{"type":"turn_action","thread_id":"t","item_id":"i12","action":"retry","model":"gpt-6","restore_files":false}"#,
    );
    // Files are restored unless asked not to.
    let fork: ClientEnvelope = serde_json::from_str(
        r#"{"type":"turn_action","thread_id":"t","item_id":"i3","action":"fork"}"#,
    )
    .unwrap();
    assert!(matches!(
        fork.msg,
        ClientMessage::TurnAction(TurnActionRequest {
            action: TurnAction::Fork,
            restore_files: true,
            ..
        })
    ));
    for action in ["undo", "retry", "fork", "rewind"] {
        let line = format!(
            r#"{{"type":"turn_action","thread_id":"t","item_id":"i1","action":"{action}"}}"#
        );
        assert_eq!(
            serde_json::from_str::<ClientEnvelope>(&line)
                .unwrap()
                .msg
                .kind(),
            "turn_action"
        );
    }
    assert!(
        serde_json::from_str::<ClientEnvelope>(
            r#"{"type":"turn_action","thread_id":"t","item_id":"i1","action":"redo"}"#
        )
        .is_err()
    );
    let ack = server_round_trip(r#"{"type":"ack","re":"9","text":"Fix the parser"}"#);
    assert_eq!(
        ack.msg,
        ServerMessage::Ack {
            thread_id: None,
            open: None,
            text: Some("Fix the parser".into()),
            project_id: None
        }
    );
    server_round_trip(r#"{"type":"ack","re":"10","thread_id":"t-fork","text":"Fix the parser"}"#);
}

const SPEC_ITEMS: &[&str] = &[
    r#"{"id":"a1","seq":1,"at":1791020000000,"kind":"user","text":"The auth test is flaky, find out why","images":0}"#,
    r#"{"id":"a2","seq":2,"at":null,"kind":"reasoning","text":"Let me look at the test first…"}"#,
    r#"{"id":"a3","seq":3,"at":null,"kind":"tool","call_id":"toolu_1","tool":"read","title":"Read","detail":"src/auth/session.rs","status":"done","output":"","added":null,"removed":null}"#,
    r#"{"id":"a4","seq":4,"at":null,"kind":"tool","call_id":"toolu_2","tool":"edit","title":"Edit","detail":"src/auth/session.rs","status":"done","output":"","added":12,"removed":3}"#,
    r#"{"id":"a5","seq":5,"at":null,"kind":"tool","call_id":"toolu_3","tool":"command","title":"Run","detail":"cargo test -p auth","status":"running","output":"   Compiling auth v0.1.0…","added":null,"removed":null}"#,
    r#"{"id":"a6","seq":6,"at":null,"kind":"assistant","text":"The race is in **`refresh()`**…","streaming":false}"#,
    r#"{"id":"a7","seq":7,"at":null,"kind":"approval","request_id":"r1","title":"Run command","detail":"rm -rf target/","state":"pending"}"#,
    r#"{"id":"a8","seq":8,"at":null,"kind":"question","request_id":"r2","questions":[{"header":"Scope","question":"Fix only the test, or the session code too?","options":[{"label":"Test only","description":"Smallest change"},{"label":"Both","description":"Fix the race"}],"multi":false,"secret":false}],"state":"pending","answers":null}"#,
    r#"{"id":"a9","seq":9,"at":null,"kind":"plan","request_id":"r3","markdown":"1. …","state":"pending"}"#,
    r#"{"id":"b1","seq":10,"at":1791020400000,"kind":"turn_end","took_secs":95}"#,
    r#"{"id":"b2","seq":11,"at":null,"kind":"notice","text":"Switched to Full access"}"#,
    r#"{"id":"b3","seq":12,"at":null,"kind":"error","text":"Interrupted"}"#,
    r#"{"id":"b4","seq":13,"at":null,"kind":"limit","text":"5-hour limit reached","resets_at":1791030000000}"#,
    r#"{"id":"b5","seq":14,"at":null,"kind":"handoff","from":"Claude Opus 5.5","to":"Codex GPT-6"}"#,
];

#[test]
fn spec_items_round_trip() {
    let items: Vec<Item> = SPEC_ITEMS
        .iter()
        .map(|line| item_round_trip(line))
        .collect();
    let kinds: Vec<&str> = items.iter().map(|i| i.body.kind()).collect();
    assert_eq!(
        kinds,
        [
            "user",
            "reasoning",
            "tool",
            "tool",
            "tool",
            "assistant",
            "approval",
            "question",
            "plan",
            "turn_end",
            "notice",
            "error",
            "limit",
            "handoff"
        ]
    );
    assert!(matches!(
        items[3].body,
        ItemBody::Tool {
            tool: ToolKind::Edit,
            added: Some(12),
            removed: Some(3),
            ..
        }
    ));
    assert!(matches!(
        items[4].body,
        ItemBody::Tool {
            tool: ToolKind::Command,
            status: ToolStatus::Running,
            ..
        }
    ));
    assert_eq!(items[0].at, Some(1_791_020_000_000));
    let ItemBody::Question {
        questions,
        state,
        answers,
        ..
    } = &items[7].body
    else {
        panic!()
    };
    assert_eq!(questions[0].options[1].label, "Both");
    assert_eq!(*state, QuestionState::Pending);
    assert_eq!(*answers, None);
}

#[test]
fn every_item_state_round_trips() {
    let mk = |body: ItemBody| Item {
        id: "x".into(),
        seq: 3,
        at: Some(1),
        body,
    };
    let mut bodies = Vec::new();
    for state in [
        ApprovalState::Pending,
        ApprovalState::Allowed,
        ApprovalState::AllowedForSession,
        ApprovalState::Denied,
        ApprovalState::Resolved,
    ] {
        bodies.push(ItemBody::Approval {
            request_id: "r".into(),
            title: "Run".into(),
            detail: "ls".into(),
            state,
            asked_by: None,
            asked_by_trek: false,
            session_label: None,
            always_allow: None,
            about: None,
        });
    }
    bodies.push(ItemBody::Approval {
        request_id: "r".into(),
        title: "Run".into(),
        detail: "./deploy.sh".into(),
        state: ApprovalState::Pending,
        asked_by: Some("Ask before running ./deploy.sh".into()),
        asked_by_trek: false,
        session_label: None,
        always_allow: None,
        about: None,
    });
    for state in [
        QuestionState::Pending,
        QuestionState::Answered,
        QuestionState::Resolved,
    ] {
        bodies.push(ItemBody::Question {
            request_id: "r".into(),
            questions: vec![Question {
                header: "H".into(),
                question: "Q?".into(),
                options: vec![],
                multi: true,
                secret: true,
            }],
            state,
            answers: Some(vec![QA {
                question: "Q?".into(),
                answer: "A".into(),
            }]),
        });
    }
    for state in [
        PlanState::Pending,
        PlanState::Approved,
        PlanState::Rejected,
        PlanState::Resolved,
    ] {
        bodies.push(ItemBody::Plan {
            request_id: "r".into(),
            markdown: "1.".into(),
            state,
        });
    }
    for status in [
        ToolStatus::Running,
        ToolStatus::Done,
        ToolStatus::Failed,
        ToolStatus::Denied,
    ] {
        for tool in [
            ToolKind::Command,
            ToolKind::Read,
            ToolKind::Edit,
            ToolKind::Search,
            ToolKind::Web,
            ToolKind::Agent,
            ToolKind::Other,
        ] {
            bodies.push(ItemBody::Tool {
                call_id: "c".into(),
                tool,
                title: "T".into(),
                detail: "d".into(),
                status,
                output: "o".into(),
                added: None,
                removed: Some(1),
                watch: None,
                sub_agent: None,
                interrupted: false,
                output_len: None,
            });
        }
    }
    bodies.push(ItemBody::User {
        text: "u".into(),
        images: 2,
        aside: false,
        videos: vec![],
        image_paths: vec![],
        from: None,
    });
    bodies.push(ItemBody::Assistant {
        text: "a".into(),
        streaming: true,
    });
    bodies.push(ItemBody::Limit {
        text: "l".into(),
        resets_at: None,
    });
    for body in bodies {
        let item = mk(body);
        let json = serde_json::to_string(&item).unwrap();
        let back: Item = serde_json::from_str(&json).unwrap();
        assert_eq!(back, item, "{json}");
        let msg = ServerEnvelope::push(ServerMessage::Item {
            thread_id: "t".into(),
            item,
        });
        let back: ServerEnvelope = serde_json::from_str(&msg.to_json()).unwrap();
        assert_eq!(back, msg);
    }
    let v = serde_json::to_value(mk(ItemBody::Approval {
        request_id: "r".into(),
        title: "t".into(),
        detail: String::new(),
        state: ApprovalState::AllowedForSession,
        asked_by: None,
        asked_by_trek: false,
        session_label: None,
        always_allow: None,
        about: None,
    }))
    .unwrap();
    assert_eq!(v["state"], "allowed_for_session");
    assert_eq!(v["kind"], "approval");
    assert!(
        v.get("asked_by").is_none(),
        "no rule, nothing new on the wire"
    );
}

#[test]
fn a_rule_that_always_asks_reaches_phones_old_and_new() {
    // A Mac from before `asked_by`: a phone reads none, and offers "Allow for session" as it did.
    let item: Item = serde_json::from_str(
        r#"{"id":"r1","seq":1,"kind":"approval","request_id":"r1","title":"Run command","detail":"ls","state":"pending"}"#,
    )
    .unwrap();
    assert!(matches!(
        item.body,
        ItemBody::Approval { asked_by: None, .. }
    ));
    // A Mac with it: the rule, under its own key, beside what older phones read.
    let v = serde_json::to_value(Item {
        id: "r1".into(),
        seq: 1,
        at: None,
        body: ItemBody::Approval {
            request_id: "r1".into(),
            title: "Run command".into(),
            detail: "./deploy.sh".into(),
            state: ApprovalState::Pending,
            asked_by: Some("Ask before running ./deploy.sh".into()),
            asked_by_trek: false,
            session_label: None,
            always_allow: None,
            about: None,
        },
    })
    .unwrap();
    assert_eq!(v["asked_by"], "Ask before running ./deploy.sh");
    assert!(v.get("asked_by_trek").is_none(), "a rule of the user's");
    assert_eq!(
        (v["kind"].as_str(), v["state"].as_str()),
        (Some("approval"), Some("pending"))
    );
}

#[test]
fn what_trek_always_asks_about_is_told_apart_from_a_rule() {
    let item: Item = serde_json::from_str(
        r#"{"id":"r1","seq":1,"kind":"approval","request_id":"r1","title":"Muse wants to start this thread","detail":"","state":"pending","asked_by":"what Muse does here","asked_by_trek":true}"#,
    )
    .unwrap();
    let ItemBody::Approval {
        asked_by,
        asked_by_trek,
        ..
    } = &item.body
    else {
        panic!("{item:?}");
    };
    assert!(*asked_by_trek && asked_by.is_some());
    let v = serde_json::to_value(&item).unwrap();
    assert_eq!(v["asked_by_trek"], true);
    assert!(
        v.get("session_label").is_none(),
        "nothing more to say yes to"
    );
}

#[test]
fn a_yes_to_more_is_called_what_it_is() {
    let item: Item = serde_json::from_str(
        r#"{"id":"r1","seq":1,"kind":"approval","request_id":"r1","title":"Muse wants to send this message","detail":"","state":"pending","session_label":"Allow messages to this thread for an hour"}"#,
    )
    .unwrap();
    let ItemBody::Approval { session_label, .. } = &item.body else {
        panic!("{item:?}");
    };
    let label = "Allow messages to this thread for an hour";
    assert_eq!(session_label.as_deref(), Some(label));
    let v = serde_json::to_value(&item).unwrap();
    assert_eq!(v["session_label"], label);
}

/// A notice's message goes beside its English text, which an app that doesn't know it shows.
#[test]
fn a_notice_carries_its_message() {
    let line = r#"{"id":"n","seq":1,"at":null,"kind":"notice","text":"Interrupted","said":{"key":"notice-interrupted"}}"#;
    let item = item_round_trip(line);
    assert!(matches!(item.body, ItemBody::Notice { text, .. } if text == "Interrupted"));
}

#[test]
fn items_tolerate_missing_optional_fields() {
    let item: Item = serde_json::from_str(r#"{"id":"a","seq":1,"kind":"tool","call_id":"c","tool":"read","title":"Read","status":"done","future_field":1}"#).unwrap();
    assert_eq!(item.at, None);
    assert!(
        matches!(item.body, ItemBody::Tool { added: None, removed: None, ref output, .. } if output.is_empty())
    );
    let item: Item =
        serde_json::from_str(r#"{"id":"a","seq":1,"kind":"limit","text":"x"}"#).unwrap();
    assert!(matches!(
        item.body,
        ItemBody::Limit {
            resets_at: None,
            ..
        }
    ));
}

#[test]
fn settings_actions_and_photos() {
    let p = client_round_trip(
        r#"{"type":"set_prefs","id":"1","thread_id":"t","model":"gpt-6","effort":"high","access":"auto-accept-edits","plan":true}"#,
    );
    assert_eq!(
        p.msg,
        ClientMessage::SetPrefs(PrefsRequest {
            thread_id: "t".into(),
            agent: None,
            model: Some("gpt-6".into()),
            effort: Some("high".into()),
            access: Some(Access::AutoAcceptEdits),
            plan: Some(true),
            fast: None,
            hold: false,
        })
    );
    let a = client_round_trip(
        r#"{"type":"thread_action","id":"2","thread_id":"t","action":{"kind":"rename","title":"Login limits"}}"#,
    );
    assert_eq!(
        a.msg,
        ClientMessage::ThreadAction(ThreadActionRequest {
            thread_id: "t".into(),
            action: ThreadAction::Rename {
                title: "Login limits".into()
            }
        })
    );
    let pin: ClientEnvelope =
        serde_json::from_str(r#"{"type":"thread_action","thread_id":"t","action":{"kind":"pin"}}"#)
            .unwrap();
    assert!(matches!(
        pin.msg,
        ClientMessage::ThreadAction(ThreadActionRequest {
            action: ThreadAction::Pin,
            ..
        })
    ));
    let photo: ClientEnvelope = serde_json::from_str(r#"{"type":"send","thread_id":"t","text":"see","images":[{"mime":"image/png","data":"iVBORw0KGgo="}]}"#).unwrap();
    let ClientMessage::Send(req) = photo.msg else {
        panic!()
    };
    assert_eq!(req.images[0].decode().unwrap().1, "png");
    assert!(
        ImageUpload {
            mime: "image/png".into(),
            data: "aGVsbG8=".into()
        }
        .decode()
        .is_err(),
        "not a picture"
    );
    // Older Macs' rows and snapshots, without the new fields, still read.
    let s: Snapshot = serde_json::from_str(r#"{"threads":[],"projects":[],"agents":[{"key":"codex","name":"Codex","models":[{"id":"gpt-6","label":"GPT-6"}]}]}"#).unwrap();
    assert!(!s.full_access && s.agents[0].models[0].efforts.is_empty());
}

#[test]
fn spec_actions() {
    let send = client_round_trip(
        r#"{"type":"send","id":"9","thread_id":"01J…","text":"Also add a regression test","mode":"steer"}"#,
    );
    assert_eq!(
        send.msg,
        ClientMessage::Send(SendRequest {
            thread_id: "01J…".into(),
            text: "Also add a regression test".into(),
            mode: Some(SendMode::Steer),
            images: vec![],
            consult: None,
            files: vec![],
            shows_steers: false,
        })
    );
    let queued: ClientEnvelope =
        serde_json::from_str(r#"{"type":"send","thread_id":"t","text":"x","mode":"queue"}"#)
            .unwrap();
    assert!(matches!(
        queued.msg,
        ClientMessage::Send(SendRequest {
            mode: Some(SendMode::Queue),
            ..
        })
    ));
    let bare: ClientEnvelope =
        serde_json::from_str(r#"{"type":"send","thread_id":"t","text":"x"}"#).unwrap();
    assert!(matches!(
        bare.msg,
        ClientMessage::Send(SendRequest { mode: None, .. })
    ));

    let new = client_round_trip(
        r#"{"type":"new_thread","id":"10","project_id":"p1","agent":"codex","model":"gpt-6","text":"Add rate limiting to /login","worktree":true}"#,
    );
    assert!(matches!(
        new.msg,
        ClientMessage::NewThread(NewThreadRequest { worktree: true, .. })
    ));
    let new: ClientEnvelope = serde_json::from_str(
        r#"{"type":"new_thread","project_id":"p1","agent":"codex","model":null,"text":"x"}"#,
    )
    .unwrap();
    assert!(matches!(
        new.msg,
        ClientMessage::NewThread(NewThreadRequest {
            model: None,
            worktree: false,
            ..
        })
    ));

    let a = client_round_trip(
        r#"{"type":"answer","id":"11","thread_id":"01J…","request_id":"r1","response":{"kind":"approval","decision":"allow"}}"#,
    );
    assert!(matches!(
        a.msg,
        ClientMessage::Answer(AnswerRequest {
            response: AnswerResponse::Approval {
                decision: Decision::Allow,
                read: false
            },
            ..
        })
    ));
    let a = client_round_trip(
        r#"{"type":"answer","id":"11b","thread_id":"01J…","request_id":"r1","response":{"kind":"approval","decision":"allow","read":true}}"#,
    );
    assert!(matches!(
        a.msg,
        ClientMessage::Answer(AnswerRequest {
            response: AnswerResponse::Approval { read: true, .. },
            ..
        })
    ));
    let q = client_round_trip(
        r#"{"type":"answer","id":"12","thread_id":"01J…","request_id":"r2","response":{"kind":"questions","answers":[{"question":"Fix only the test, or the session code too?","answer":"Both"}]}}"#,
    );
    let ClientMessage::Answer(AnswerRequest {
        response: AnswerResponse::Questions { answers },
        ..
    }) = q.msg
    else {
        panic!()
    };
    assert_eq!(answers[0].answer, "Both");
    let p = client_round_trip(
        r#"{"type":"answer","id":"13","thread_id":"01J…","request_id":"r3","response":{"kind":"plan","approve":false,"feedback":"Skip step 3"}}"#,
    );
    assert!(matches!(
        p.msg,
        ClientMessage::Answer(AnswerRequest {
            response: AnswerResponse::Plan {
                approve: false,
                feedback: Some(_)
            },
            ..
        })
    ));
    for decision in ["allow", "allow_for_session", "deny"] {
        let d: Decision = serde_json::from_value(json!(decision)).unwrap();
        assert_eq!(serde_json::to_value(d).unwrap(), decision);
    }
    let plan: AnswerResponse = serde_json::from_str(r#"{"kind":"plan","approve":true}"#).unwrap();
    assert_eq!(
        plan,
        AnswerResponse::Plan {
            approve: true,
            feedback: None
        }
    );

    client_round_trip(r#"{"type":"interrupt","id":"14","thread_id":"01J…"}"#);
    client_round_trip(r#"{"type":"mark_seen","thread_id":"01J…"}"#);
    client_round_trip(r#"{"type":"typing","thread_id":"01J…"}"#);
    let ping = client_round_trip(r#"{"type":"ping","id":"15"}"#);
    assert_eq!(ping.msg, ClientMessage::Ping);
    let ping: ClientEnvelope =
        serde_json::from_str(r#"{"type":"ping","id":"15","extra":{"a":1}}"#).unwrap();
    assert_eq!(ping.msg, ClientMessage::Ping);

    server_round_trip(r#"{"type":"ack","re":"9"}"#);
    let ack = server_round_trip(r#"{"type":"ack","re":"10","thread_id":"01J…"}"#);
    assert_eq!(
        ack.msg,
        ServerMessage::Ack {
            thread_id: Some("01J…".into()),
            open: None,
            text: None,
            project_id: None
        }
    );
    server_round_trip(r#"{"type":"pong","re":"15"}"#);
    let err = server_round_trip(
        r#"{"type":"error","re":"9","code":"not_found","message":"No thread 01J…"}"#,
    );
    assert_eq!(
        err.msg,
        ServerMessage::Error {
            code: ErrorCode::NotFound,
            message: "No thread 01J…".into()
        }
    );
}

#[test]
fn exact_server_json() {
    assert_eq!(
        ServerEnvelope::reply(Some("15".into()), ServerMessage::Pong).to_json(),
        r#"{"type":"pong","re":"15"}"#
    );
    assert_eq!(
        ServerEnvelope::reply(
            Some("9".into()),
            ServerMessage::Ack {
                thread_id: None,
                open: None,
                text: None,
                project_id: None
            }
        )
        .to_json(),
        r#"{"type":"ack","re":"9"}"#
    );
    assert_eq!(
        ServerEnvelope::push(ServerMessage::ThreadRemoved {
            thread_id: "t".into()
        })
        .to_json(),
        r#"{"type":"thread_removed","thread_id":"t"}"#
    );
}

#[test]
fn every_error_code() {
    for code in [
        "bad_request",
        "unauthorized",
        "pairing_failed",
        "rate_limited",
        "unsupported_protocol",
        "not_found",
        "conflict",
        "host_error",
        "clone_failed",
    ] {
        let c: ErrorCode = serde_json::from_value(json!(code)).unwrap();
        assert_eq!(serde_json::to_value(c).unwrap(), code);
        assert_eq!(c.as_str(), code);
    }
}

#[test]
fn unknown_client_types_fail_to_parse() {
    assert!(serde_json::from_str::<ClientEnvelope>(r#"{"type":"rm_rf","id":"1"}"#).is_err());
    assert!(serde_json::from_str::<ClientEnvelope>(r#"{"type":"send","id":"1"}"#).is_err());
}

#[test]
fn tool_kinds_from_titles() {
    let cases = [
        ("Subagent", ToolKind::Agent),
        ("Fetch", ToolKind::Web),
        ("Search the web", ToolKind::Web),
        ("Web search", ToolKind::Web),
        ("Run command", ToolKind::Command),
        ("Run", ToolKind::Command),
        ("Ran 3 commands", ToolKind::Command),
        ("Edit", ToolKind::Edit),
        ("Edited 2 files", ToolKind::Edit),
        ("Write", ToolKind::Edit),
        ("Wrote", ToolKind::Edit),
        ("Read", ToolKind::Read),
        ("Read 4 files", ToolKind::Read),
        ("Search", ToolKind::Search),
        ("Grep Search", ToolKind::Search),
        ("List files", ToolKind::Search),
        ("Fetching", ToolKind::Other),
        ("Todo", ToolKind::Other),
        ("", ToolKind::Other),
    ];
    for (title, kind) in cases {
        assert_eq!(ToolKind::from_title(title), kind, "{title:?}");
    }
}

#[test]
fn monograms() {
    assert_eq!(monogram("trek"), "TR");
    assert_eq!(monogram("trek-api"), "TA");
    assert_eq!(monogram("my cool project"), "MC");
    assert_eq!(monogram("--"), "·");
    assert_eq!(monogram(""), "·");
    assert_eq!(monogram("x"), "X");
    assert_eq!(monogram("élan vital"), "ÉV");
    assert_eq!(monogram("dotfiles.v2"), "DV");
}

#[test]
fn project_hues() {
    assert_eq!(project_hue("anything", Some(212)), 212);
    assert_eq!(project_hue("anything", Some(400)), 40);
    // djb2-xor over the name's bytes picks one of the five hues (the desktop's derivation).
    let hash = "trek-api"
        .bytes()
        .fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32);
    assert_eq!(
        project_hue("trek-api", None),
        PROJECT_HUES[hash as usize % PROJECT_HUES.len()]
    );
    assert_eq!(
        project_hue("", None),
        PROJECT_HUES[5381 % PROJECT_HUES.len()]
    );
    for name in ["a", "trek", "some long project name"] {
        assert!(PROJECT_HUES.contains(&project_hue(name, None)));
        assert_eq!(project_hue(name, None), project_hue(name, None));
    }
    // Never ember's, amber's or red's neighbourhood, nor the working blue's.
    assert!(
        PROJECT_HUES
            .iter()
            .all(|h| !(0..=60).contains(h) && !(200..=230).contains(h) && *h < 345)
    );
}

#[test]
fn output_truncation_keeps_the_tail() {
    let short = "hello";
    assert_eq!(truncate_output(short), short);
    let long = format!("{}{}", "é".repeat(3000), "end");
    let cut = truncate_output(&long);
    assert!(cut.len() <= MAX_TOOL_OUTPUT);
    assert!(cut.ends_with("end"));
}

#[test]
fn thread_details_ride_on_the_row_and_older_rows_still_read() {
    let row = r#"{"id":"t","title":"Dark mode","project":{"id":"p","name":"web","hue":10,"monogram":"WE"},
        "agent":{"key":"claude-code","name":"Claude Code","logo":"claude-code"},"model":"claude-opus-5-5","model_label":"Opus 5.5",
        "run_state":"working","needs":null,"section":"working","unseen":false,"pinned":false,"branch":"trek/dark","worktree":true,
        "activity":"Editing theme.css","working_since":1791020400000,"updated_at":1791020400000,"additions":65,"deletions":8,
        "effort":"xhigh","access":"auto","effort_label":"Extra high",
        "context":{"used":171000,"window":200000,"percent":85},
        "cost":{"label":"≈ $1.84 at API prices","billing":"plan","plan":"Claude Max","detail":"Included in your Claude Max plan"},
        "sub_agents":[{"agent":{"key":"codex","name":"Codex","logo":"codex"},"model":"Sol","title":"Review the tokens","state":"running","since":1791020300000},
                      {"agent":{"key":"claude-code","name":"Claude Code"},"title":"Find hard-coded colours","state":"needs_you"}],
        "background":["pnpm dev"],"base":"main",
        "git":{"changed":5,"ahead":1,"behind":2,"default_branch":"main"}}"#;
    let t: ThreadSummary = serde_json::from_str(row).unwrap();
    assert_eq!(serde_json::to_value(&t).unwrap(), value(row));
    assert_eq!(
        t.context,
        Some(ContextUse {
            used: 171_000,
            window: 200_000,
            percent: 85
        })
    );
    assert_eq!(
        (t.sub_agents[1].state, t.sub_agents[1].since),
        (SubAgentState::NeedsYou, None)
    );
    assert_eq!(t.cost.unwrap().billing, Some(Billing::Plan));
    // Without them: nothing extra on the wire.
    let plain = ThreadSummary {
        id: "t".into(),
        ..Default::default()
    };
    let v = serde_json::to_value(&plain).unwrap();
    for key in [
        "effort_label",
        "context",
        "cost",
        "sub_agents",
        "background",
        "base",
        "git",
        "busy_in_background",
    ] {
        assert!(v.get(key).is_none(), "{key} should be skipped when empty");
    }
    assert!(v["agent"].get("logo").is_none());
    // Waiting on its sub-agents: said either way when the Mac says it, absent from older Macs.
    for busy in [false, true] {
        let row = ThreadSummary {
            id: "t".into(),
            busy_in_background: Some(busy),
            ..Default::default()
        };
        let v = serde_json::to_value(&row).unwrap();
        assert_eq!(v["busy_in_background"], json!(busy));
        assert_eq!(serde_json::from_value::<ThreadSummary>(v).unwrap(), row);
    }
    assert_eq!(t.busy_in_background, None, "an older Mac's row");
}

/// A thread done with its turn while a command it started runs on: the row says what runs, since
/// when, and that nothing waits on a report (the phone's sky dot and strip, not "Waiting"). A row
/// from a Mac before `background_tasks` reads with titles only, and one with nothing running
/// sends none of it.
#[test]
fn a_row_carries_what_runs_after_its_turn() {
    let row = r#"{"id":"t","title":"Start the web app","project":{"id":"p","name":"web","hue":10,"monogram":"WE"},
        "agent":{"key":"claude-code","name":"Claude Code"},"model":null,"model_label":null,"run_state":"idle","needs":null,"section":"inbox","unseen":false,"pinned":false,
        "branch":null,"worktree":false,"activity":null,"working_since":null,"updated_at":1791020400000,"additions":24,"deletions":2,
        "background":["npm run dev"],
        "background_tasks":[{"id":"b1","kind":"shell","title":"npm run dev","line":"ready on :5173","since":1791016740000,"readable":true,"stoppable":true}],
        "busy_in_background":false}"#;
    let t: ThreadSummary = serde_json::from_str(row).unwrap();
    assert_eq!(serde_json::to_value(&t).unwrap(), value(row));
    assert_eq!(t.run_state, RunState::Idle);
    assert_eq!(t.busy_in_background, Some(false));
    assert_eq!(t.background_tasks[0].since, Some(1_791_016_740_000));
    assert!(!t.background_tasks[0].stopping, "absent is false");

    // An older Mac: titles only.
    let old: ThreadSummary = serde_json::from_str(
        r#"{"id":"t","title":"x","project":{"id":"p","name":"web","hue":10,"monogram":"WE"},"agent":{"key":"claude-code","name":"Claude Code"},"run_state":"idle",
            "section":"inbox","updated_at":0,"background":["npm run dev"]}"#,
    )
    .unwrap();
    assert_eq!(old.background, vec!["npm run dev".to_string()]);
    assert!(old.background_tasks.is_empty() && old.busy_in_background.is_none());

    // A task from a newer Mac, of a kind this build doesn't know, still reads.
    let newer: BackgroundTask =
        serde_json::from_str(r#"{"id":"b2","kind":"browser","title":"Chrome","later_field":1}"#)
            .unwrap();
    assert_eq!(newer.kind, BackgroundKind::Other);

    let quiet = serde_json::to_value(ThreadSummary {
        id: "t".into(),
        ..Default::default()
    })
    .unwrap();
    assert!(quiet.get("background_tasks").is_none() && quiet.get("background").is_none());
}

#[test]
fn links_between_threads() {
    let item = item_round_trip(
        r#"{"id":"i7","seq":12,"at":null,"kind":"thread_link","link":"started","thread_id":"t2","title":"Fix the cache","agent":{"key":"codex","name":"Codex","logo":"codex"},"state":"needs_approval","open":true}"#,
    );
    let ItemBody::ThreadLink {
        link,
        thread_id,
        state,
        open,
        ..
    } = &item.body
    else {
        panic!("{:?}", item.body)
    };
    assert_eq!(
        (*link, thread_id.as_str(), *state, *open),
        (
            ThreadLinkKind::Started,
            "t2",
            Some(LinkedThreadState::NeedsApproval),
            true
        )
    );
    assert_eq!(item.body.kind(), "thread_link");
    // One a quit cut off: `finished` to those that know no better, and the flag beside it.
    let item = item_round_trip(
        r#"{"id":"i8","seq":13,"at":null,"kind":"thread_link","link":"started","thread_id":"t3","title":"Fix the cache","state":"finished","interrupted":true,"open":true}"#,
    );
    assert!(matches!(
        item.body,
        ItemBody::ThreadLink {
            state: Some(LinkedThreadState::Finished),
            interrupted: true,
            ..
        }
    ));
    // Where a thread came from: no state, and one archived since doesn't open.
    let item = item_round_trip(
        r#"{"id":"i0","seq":1,"at":null,"kind":"thread_link","link":"continued_from","thread_id":"t1","title":"Old work","open":false}"#,
    );
    assert!(matches!(
        item.body,
        ItemBody::ThreadLink {
            link: ThreadLinkKind::ContinuedFrom,
            state: None,
            agent: None,
            open: false,
            ..
        }
    ));
    let item: Item = serde_json::from_str(r#"{"id":"i0","seq":1,"kind":"thread_link","link":"started_by","thread_id":"t1","title":"x"}"#).unwrap();
    assert!(
        matches!(item.body, ItemBody::ThreadLink { open: true, .. }),
        "open unless it says otherwise"
    );

    // Rows say where an agent-started thread came from, and leave it out when it didn't.
    let row = ThreadSummary {
        id: "t2".into(),
        started_by: Some("t1".into()),
        ..Default::default()
    };
    let v = serde_json::to_value(&row).unwrap();
    assert_eq!(
        (&v["started_by"], v.get("continued_from")),
        (&json!("t1"), None)
    );
    let back: ThreadSummary = serde_json::from_value(v).unwrap();
    assert_eq!(back, row);
}

/// The part of a long picture: asked for by name, said back when it was cut, and nothing on the
/// wire for a Trek from before it.
#[test]
fn the_part_of_a_long_picture() {
    for line in [
        r#"{"type":"attachment","id":"1","thread_id":"t","item_id":"i12","index":0,"max_px":960,"long":"top"}"#,
        r#"{"type":"note_asset","id":"2","note_id":"n","path":"attachments/a.png","max_px":2048,"long":"whole"}"#,
        r#"{"type":"media","id":"3","thread_id":"t","path":"a.png","max_px":960,"long":"top","offset":0}"#,
    ] {
        client_round_trip(line);
    }
    let shown = |cut| NoteAsset {
        note_id: "n".into(),
        path: "attachments/a.png".into(),
        mime: "image/jpeg".into(),
        data: "AAAA".into(),
        width: 960,
        height: 960,
        cut,
    };
    let v = serde_json::to_value(shown(false)).unwrap();
    assert!(v.get("cut").is_none(), "{v}");
    assert_eq!(
        serde_json::from_value::<NoteAsset>(v).unwrap(),
        shown(false)
    );
    let v = serde_json::to_value(shown(true)).unwrap();
    assert_eq!(v["cut"], true);
    assert_eq!(serde_json::from_value::<NoteAsset>(v).unwrap(), shown(true));
}

#[test]
fn notes_pictures() {
    for line in [
        r#"{"type":"note_asset","id":"1","note_id":"0192abc","path":"attachments/3f2a.png","max_px":960}"#,
        r#"{"type":"add_note_image","id":"2","note_id":"0192abc","data":"/9j/","name":"Whiteboard"}"#,
    ] {
        let env = client_round_trip(line);
        assert_eq!(env.msg.kind(), value(line)["type"].as_str().unwrap());
    }
    assert!(
        client_round_trip(r#"{"type":"note_asset","note_id":"n","path":"attachments/a.png"}"#)
            .msg
            .is_query()
    );
    assert!(
        !client_round_trip(r#"{"type":"add_note_image","note_id":"n","data":""}"#)
            .msg
            .is_query(),
        "it writes"
    );
    server_round_trip(
        r#"{"type":"note_asset","re":"1","note_id":"0192abc","path":"attachments/3f2a.png","mime":"image/jpeg","data":"/9j/","width":960,"height":540}"#,
    );
    server_round_trip(
        r#"{"type":"note_image","re":"2","note_id":"0192abc","path":"attachments/3f2a.jpg","markdown":"![Whiteboard](attachments/3f2a.jpg)"}"#,
    );
}

#[test]
fn notes_files_in_pieces() {
    let line = r#"{"type":"note_file","id":"3","path":"attachments/9c1e.pdf","offset":1048576,"length":1048576}"#;
    let env = client_round_trip(line);
    assert_eq!(env.msg.kind(), "note_file");
    assert!(env.msg.is_query());
    let ClientMessage::NoteFile(req) = serde_json::from_str::<ClientEnvelope>(
        r#"{"type":"note_file","path":"attachments/a.mp4"}"#,
    )
    .unwrap()
    .msg
    else {
        panic!()
    };
    assert_eq!(
        (req.offset, req.length),
        (0, None),
        "from the start, a whole piece"
    );
    let reply = r#"{"type":"note_file_chunk","re":"3","path":"attachments/9c1e.pdf","offset":1048576,"total":2500000,"bytes_b64":"JVBERg==","mime":"application/pdf"}"#;
    server_round_trip(reply);
    let ServerMessage::NoteFileChunk(c) =
        serde_json::from_str::<ServerEnvelope>(reply).unwrap().msg
    else {
        panic!()
    };
    assert_eq!(c.bytes().unwrap(), b"%PDF");
}

#[test]
fn a_turn_s_changed_files() {
    let item = item_round_trip(
        r#"{"id":"c12","seq":40,"at":null,"kind":"changes","files":[
            {"path":"README.md","status":"modified","added":31,"removed":54},
            {"path":"docs/quick-start.md","status":"renamed","from":"docs/getting-started.md","added":4,"removed":2},
            {"path":"docs/img/docker.png","status":"deleted","added":0,"removed":0,"binary":true},
            {"path":"src/new.rs","status":"added","added":12,"removed":0}],"added":47,"removed":56}"#,
    );
    let ItemBody::Changes {
        files,
        added,
        removed,
    } = item.body
    else {
        panic!("{:?}", item.body)
    };
    assert_eq!((files.len(), added, removed), (4, 47, 56));
    assert_eq!(files[1].from.as_deref(), Some("docs/getting-started.md"));
    assert!(files[2].binary && files[2].status == FileStatus::Deleted);
    assert_eq!(
        ItemBody::Changes {
            files: vec![],
            added: 0,
            removed: 0
        }
        .kind(),
        "changes"
    );
}

#[test]
fn the_newer_requests() {
    let cases = [
        r#"{"type":"usage","id":"1"}"#,
        r#"{"type":"basecamp","id":"2","range":"all"}"#,
        r#"{"type":"notes","id":"3"}"#,
        r#"{"type":"note","id":"4","note_id":"0192abc"}"#,
        r#"{"type":"create_note","id":"5","body":"Groceries"}"#,
        r#"{"type":"save_note","id":"6","note_id":"0192abc","body":"Groceries\n- milk","modified":1791020400000}"#,
        r#"{"type":"delete_note","id":"7","note_id":"0192abc"}"#,
        r#"{"type":"git_status","id":"8","thread_id":"t"}"#,
        r#"{"type":"git_diff","id":"9","project_id":"p","path":"src/main.rs"}"#,
        r#"{"type":"git_commit","id":"10","thread_id":"t","message":"Fix the race"}"#,
        r#"{"type":"git_push","id":"11","thread_id":"t"}"#,
        r#"{"type":"git_branches","id":"12","project_id":"p"}"#,
        r#"{"type":"git_switch","id":"13","project_id":"p","branch":"develop"}"#,
        r#"{"type":"worktree_merge","id":"14","thread_id":"t"}"#,
        r#"{"type":"worktree_remove","id":"15","thread_id":"t","delete_branch":true,"force":true}"#,
        r#"{"type":"commands","id":"16","thread_id":"t"}"#,
        r#"{"type":"settings","id":"17"}"#,
        r#"{"type":"set_settings","id":"18","default_agent":"codex","default_access":"auto","follow_up":"queue","notifications":"banner_and_sound","push":true,"push_when":"always","new_push_topic":true,"auto_settle_days":7,"theme":"paper"}"#,
    ];
    for line in cases {
        let env = client_round_trip(line);
        assert_eq!(env.msg.kind(), value(line)["type"].as_str().unwrap());
    }
    // Defaults: today's recap; a removal that loses nothing.
    let b: ClientEnvelope = serde_json::from_str(r#"{"type":"basecamp"}"#).unwrap();
    assert_eq!(
        b.msg,
        ClientMessage::Basecamp {
            range: BasecampRange::Today
        }
    );
    let r: ClientEnvelope =
        serde_json::from_str(r#"{"type":"worktree_remove","thread_id":"t"}"#).unwrap();
    assert_eq!(
        r.msg,
        ClientMessage::WorktreeRemove(WorktreeRemoveRequest {
            thread_id: "t".into(),
            delete_branch: false,
            force: false
        })
    );
    let d: ClientEnvelope =
        serde_json::from_str(r#"{"type":"git_diff","thread_id":"t","path":"a"}"#).unwrap();
    assert_eq!(
        d.msg,
        ClientMessage::GitDiff(GitDiffRequest {
            target: GitTarget::thread("t"),
            path: "a".into()
        })
    );
    assert!(d.msg.is_query() && !r.msg.is_query());
}

#[test]
fn the_newer_replies() {
    let cases = [
        r#"{"type":"ack","re":"1","open":{"screen":"new_thread","project_id":"p"}}"#,
        r#"{"type":"usage","re":"2","providers":[{"agent":{"key":"claude-code","name":"Claude Code","logo":"claude-code"},"plan":"Claude Max",
            "limits":[{"label":"5-hour limit","percent":42.5,"resets_at":1791030000000,"window":"5h"},{"label":"Weekly · Opus","percent":64.0}]}],"loading":true}"#,
        r#"{"type":"notes","re":"3","notes":[{"id":"n","title":"Groceries","preview":"milk bread","modified":1}]}"#,
        r#"{"type":"note","re":"4","note":{"id":"n","title":"Groceries","body":"Groceries\n- milk","modified":1}}"#,
        r#"{"type":"git_status","re":"5","is_repo":true,"branch":"trek/fix","default_branch":"main","ahead":2,"behind":0,"has_upstream":false,
            "files":[{"path":"a.rs","status":"untracked","added":9,"removed":0}],
            "worktree":{"branch":"trek/fix","base":"main","uncommitted":1,"merge_blocked":"1 file isn't committed yet. Commit or revert it first.","unmerged":2},
            "can_switch":false,"switch_blocked":"This thread works in a worktree."}"#,
        r#"{"type":"git_diff","re":"6","path":"a.rs","diff":"@@ -1 +1 @@\n-a\n+b","truncated":true}"#,
        r#"{"type":"git_branches","re":"7","current":"main","default_branch":"main","branches":["main","dev"]}"#,
        r#"{"type":"commands","re":"8","thread_id":"t","commands":[{"name":"permissions full","description":"No prompts and no sandbox","kind":"command","trek":true},{"name":"frontend-design","description":"","kind":"skill"}]}"#,
        r#"{"type":"settings","re":"9","default_agent":"claude-code","default_effort":"high","default_access":"auto-accept-edits","follow_up":"steer",
            "notifications":"banner","push":{"enabled":true,"when":"away","server":"https://ntfy.sh","topic":"trek-abc","topic_url":"https://ntfy.sh/trek-abc","subscribe_url":"ntfy://ntfy.sh/trek-abc"},
            "auto_settle_days":3,"theme":"system","full_access":false,"session_approvals":false}"#,
        r#"{"type":"settings","re":"10","default_agent":"claude-code","default_effort":"high","default_access":"auto-accept-edits","follow_up":"steer",
            "notifications":"banner","push":{"enabled":false,"when":"away","server":"https://ntfy.sh","topic":""},
            "auto_settle_days":3,"theme":"system","full_access":false,"session_approvals":false,"resume_interrupted":true,"continue_on_other_account":false}"#,
    ];
    for line in cases {
        server_round_trip(line);
    }
}

#[test]
fn a_basecamp_recap() {
    let line = r#"{"type":"basecamp","re":"1","range":"today","greeting":"Good evening, Monday 5 October","title":"Today's trek","updated_at":1791020400000,
        "review":[{"thread_id":"t","title":"Fix the flaky test","status":"needs_you","label":"Approval","agent":{"key":"codex","name":"Codex","logo":"codex"},
                   "project":{"id":"p","name":"api","hue":212,"monogram":"AP"},"additions":4,"deletions":1,"updated_at":1791020000000,"unseen":true}],
        "narrative":[{"kind":"text","text":"You sent "},{"kind":"strong","text":"18 prompts"},{"kind":"project","text":"api","project":{"id":"p","name":"api","hue":212,"monogram":"AP"}},
                     {"kind":"model","text":"GPT-6","agent":{"key":"codex","name":"Codex"}}],
        "summary":{"prompts":18,"threads":4,"turns":20,"agent_secs":3720,"agent_time":"1h 2m","tokens":182000,"failed":1,
                   "top_project":{"project":{"id":"p","name":"api","hue":212,"monogram":"AP"},"prompts":12,"tokens":90000},
                   "best_model":{"agent":{"key":"codex","name":"Codex"},"label":"GPT-6","tokens":140000,"turns":9,"share":77}},
        "profile":{"buckets":[{"value":0.0,"label":"12–1 AM","line":"12–1 AM · quiet","prompts":0,"agent_secs":0,"tokens":0},
                              {"value":12.5,"label":"2–3 PM","line":"2–3 PM · 4 prompts · 12m of agent time","prompts":4,"agent_secs":750,"tokens":3000}],
                   "summit":1,"now":1,"now_at":0.75,"line":"Peak at 2 PM","total":"18 prompts","ticks":[{"at":0.25,"label":"6 AM"}]},
        "tiles":[{"kind":"tokens","label":"You used","figure":"182K tokens","note":"≈ $1.28 at API prices today","sparkline":[0.0,0.5,1.0]},
                 {"kind":"plan_left","label":"Left on Claude Max","figure":"36%","note":"Weekly limit · resets in 4d","agent":{"key":"claude-code","name":"Claude Code"},"percent":36.0,"resets_at":1791030000000}]}"#;
    let env = server_round_trip(line);
    let ServerMessage::Basecamp(b) = env.msg else {
        panic!()
    };
    assert_eq!(b.profile.unwrap().summit, Some(1));
    assert_eq!(b.tiles[1].kind, TileKind::PlanLeft);
    assert!(!b.empty);
    // An older Mac's: none of `basecamp_v2`.
    assert!(
        b.totals.is_none() && b.chart.is_none() && b.projects.is_empty() && !b.review[0].needs_you
    );
}

#[test]
fn basecamp_as_the_mac_draws_it_now() {
    let line = r#"{"type":"basecamp","re":"1","range":"today","greeting":"Good evening, Monday 5 October","title":"Today's trek","updated_at":1791020400000,
        "review":[{"thread_id":"t","title":"Fix the flaky test","status":"needs_you","label":"Approval","agent":{"key":"codex","name":"Codex"},"additions":0,"deletions":0,"updated_at":1791020000000,"unseen":false,"needs_you":true},
                  {"thread_id":"u","title":"Bump deps","status":"paused","label":"Paused until 3 PM","agent":{"key":"codex","name":"Codex"},"additions":0,"deletions":0,"updated_at":1791020000000,"unseen":true}],
        "narrative":[],"tiles":[],
        "totals":{"threads":4,"turns":20,"tokens":182000,"tokens_label":"182K","cost":"$1.28","failed":1,"agent_secs":3720,"agent_time":"1h 2m"},
        "chart":{"step":"hour","bars":[{"label":"12–1 AM","turns":0,"tokens":0,"line":"12–1 AM · 0 turns"},{"label":"2–3 PM","turns":4,"tokens":12000,"line":"2–3 PM · 4 turns · 12K tokens"}],
                 "ticks":[{"bar":0,"label":"12 AM"}],"turns":4,"total":"4 turns"},
        "projects":[{"label":"api","project":{"id":"p","name":"api","hue":212,"monogram":"AP"},"threads":3,"turns":16,"tokens":150000,"tokens_label":"150K","cost":"$1.02","failed":1},
                    {"label":"No project","threads":1,"turns":4,"tokens":32000,"tokens_label":"32K","cost":"—","failed":0}],
        "models":[{"label":"GPT-6","agent":{"key":"codex","name":"Codex"},"threads":4,"turns":20,"tokens":182000,"tokens_label":"182K","cost":"$1.28","failed":1}]}"#;
    let env = server_round_trip(line);
    let ServerMessage::Basecamp(b) = env.msg else {
        panic!()
    };
    assert_eq!(
        (b.review[0].needs_you, b.review[1].needs_you),
        (true, false)
    );
    assert_eq!(b.totals.unwrap().cost, "$1.28");
    let chart = b.chart.unwrap();
    assert_eq!(
        (chart.step.as_str(), chart.bars[1].turns, chart.ticks[0].bar),
        ("hour", 4, 0)
    );
    assert_eq!(
        (
            b.projects.len(),
            b.projects[1].project.is_none(),
            b.projects[1].failed
        ),
        (2, true, 0)
    );
    assert_eq!(b.models[0].agent.as_ref().unwrap().key, "codex");
    // Old fields the Mac now leaves empty still read.
    assert!(b.narrative.is_empty() && b.tiles.is_empty());
}

#[test]
fn ntfy_links_for_a_topic() {
    assert_eq!(
        ntfy_links("https://ntfy.sh", "trek-abc"),
        (
            Some("https://ntfy.sh/trek-abc".into()),
            Some("ntfy://ntfy.sh/trek-abc".into())
        )
    );
    assert_eq!(
        ntfy_links("http://pi.local:8080/", "t"),
        (
            Some("http://pi.local:8080/t".into()),
            Some("ntfy://pi.local:8080/t?secure=false".into())
        )
    );
    assert_eq!(ntfy_links("https://ntfy.sh", ""), (None, None));
}

#[test]
fn features_sub_agents_the_thread_menu_and_search() {
    // The Mac's list of what it serves; an older Mac's welcome (none) still reads.
    let welcome = server_round_trip(
        r#"{"type":"welcome","re":"1","protocol":1,"host":{"id":"h","name":"Mac","version":"0.4.0"},"features":["search","sub_agents"]}"#,
    );
    assert!(
        matches!(welcome.msg, ServerMessage::Welcome { ref features, .. } if features == &["search", "sub_agents"])
    );
    let old: ServerEnvelope = serde_json::from_str(r#"{"type":"paired","re":"1","protocol":1,"token":"t","host":{"id":"h","name":"Mac","version":"0.3.2"}}"#).unwrap();
    assert!(matches!(old.msg, ServerMessage::Paired { ref features, .. } if features.is_empty()));

    // The thread menu's actions.
    for line in [
        r#"{"type":"thread_action","id":"1","thread_id":"t","action":{"kind":"snooze","preset":"three_hours"}}"#,
        r#"{"type":"thread_action","id":"2","thread_id":"t","action":{"kind":"snooze","until":1791100800000}}"#,
        r#"{"type":"thread_action","id":"3","thread_id":"t","action":{"kind":"wake"}}"#,
        r#"{"type":"thread_action","id":"4","thread_id":"t","action":{"kind":"mark_unread"}}"#,
        r#"{"type":"thread_action","id":"5","thread_id":"t","action":{"kind":"regenerate_title"}}"#,
        r#"{"type":"thread_action","id":"6","thread_id":"t","action":{"kind":"delete"}}"#,
        r#"{"type":"thread_action","id":"7","thread_id":"t","action":{"kind":"delete","confirmed":true}}"#,
        r#"{"type":"search","id":"8","query":"refresh race","limit":20}"#,
        r#"{"type":"search","id":"9","query":"x"}"#,
    ] {
        client_round_trip(line);
    }
    let snooze = client_round_trip(
        r#"{"type":"thread_action","thread_id":"t","action":{"kind":"snooze","preset":"next_week"}}"#,
    );
    assert!(matches!(
        snooze.msg,
        ClientMessage::ThreadAction(ThreadActionRequest {
            action: ThreadAction::Snooze {
                until: None,
                preset: Some(SnoozePreset::NextWeek)
            },
            ..
        })
    ));
    let search = client_round_trip(r#"{"type":"search","query":"race"}"#);
    assert!(search.msg.is_query());
    assert_eq!(search.msg.kind(), "search");

    // Sub-agents: the row's thread, the parent's pointer to the one waiting, unlisted rows.
    let row = server_round_trip(
        r#"{"type":"unlisted","thread":{"id":"kid","title":"Benchmark it","project":{"id":"p","name":"trek","hue":24,"monogram":"TR"},"agent":{"key":"codex","name":"Codex"},"model":null,"model_label":null,"run_state":"needs-you","needs":{"kind":"approval","text":"Run cargo bench"},"section":"inbox","unseen":false,"pinned":false,"branch":null,"worktree":false,"activity":null,"working_since":null,"updated_at":5,"additions":0,"deletions":0,"parent_id":"t"}}"#,
    );
    assert!(
        matches!(row.msg, ServerMessage::Unlisted { ref thread } if thread.parent_id.as_deref() == Some("t"))
    );
    let parent = ThreadSummary {
        id: "t".into(),
        needs: Some(Needs {
            kind: NeedsKind::Approval,
            text: "Sub-agent needs you".into(),
        }),
        needs_thread: Some("kid".into()),
        snoozed_until: Some(9),
        sub_agents: vec![SubAgent {
            agent: AgentRef::new("codex", "Codex", None),
            model: Some("Sol".into()),
            title: "Benchmark it".into(),
            state: SubAgentState::NeedsYou,
            since: None,
            thread_id: Some("kid".into()),
            call_id: None,
        }],
        ..Default::default()
    };
    let v = serde_json::to_value(&parent).unwrap();
    assert_eq!(
        (
            &v["needs_thread"],
            &v["snoozed_until"],
            &v["sub_agents"][0]["thread_id"]
        ),
        (&json!("kid"), &json!(9), &json!("kid"))
    );
    assert_eq!(
        v.get("parent_id"),
        None,
        "left out when there's nothing to say"
    );
    let back: ThreadSummary = serde_json::from_value(v).unwrap();
    assert_eq!(back, parent);
    // An older Mac's snapshot (no unlisted rows) still reads.
    let snapshot: ServerEnvelope =
        serde_json::from_str(r#"{"type":"snapshot","threads":[],"projects":[],"agents":[]}"#)
            .unwrap();
    assert!(matches!(snapshot.msg, ServerMessage::Snapshot(ref s) if s.unlisted.is_empty()));

    let results = server_round_trip(
        r#"{"type":"search_results","re":"8","query":"race","results":[{"thread":{"id":"t","title":"Fix the race","project":{"id":"p","name":"trek","hue":24,"monogram":"TR"},"agent":{"key":"codex","name":"Codex"},"model":null,"model_label":null,"run_state":"idle","needs":null,"section":"settled","unseen":false,"pinned":false,"branch":null,"worktree":false,"activity":null,"working_since":null,"updated_at":5,"additions":0,"deletions":0},"snippet":"two refreshes race","ranges":[[14,18]]}]}"#,
    );
    assert!(
        matches!(results.msg, ServerMessage::SearchResults(ref r) if r.results[0].ranges == [[14, 18]])
    );
}

#[test]
fn parity_requests_and_replies() {
    let requests = [
        r#"{"type":"use_reset","id":"1","credit_id":"rc-1"}"#,
        r#"{"type":"queue_action","id":"2","thread_id":"t","index":1,"text":"and open a PR","action":{"kind":"remove"}}"#,
        r#"{"type":"queue_action","id":"3","thread_id":"t","index":0,"reset":true,"text":"carry on","action":{"kind":"edit","text":"carry on, then stop"}}"#,
        r#"{"type":"queue_action","id":"9","thread_id":"t","index":0,"text":"then the docs","action":{"kind":"send"}}"#,
        r#"{"type":"attachment","id":"4","thread_id":"t","item_id":"i12","index":0,"max_px":480}"#,
        r#"{"type":"background_output","id":"5","thread_id":"t","task_id":"b1"}"#,
        r#"{"type":"stop_background","id":"6","thread_id":"t","task_id":"b1"}"#,
        r#"{"type":"icon","id":"7","agent":"acp:mistral-vibe"}"#,
        r#"{"type":"icon","id":"8","project_id":"p"}"#,
        r#"{"type":"agent_sign_in","id":"10","agent":"claude-code"}"#,
        r#"{"type":"bot_chat","id":"11","bot_id":"b7","conversation":"5f1c","before":"1766400000000-0","limit":50}"#,
        r#"{"type":"bot_send","id":"12","bot_id":"b7","conversation":"5f1c","text":"And yesterday?"}"#,
        r#"{"type":"bot_seen","id":"13","bot_id":"b7","conversation":"5f1c","taken":["u1"]}"#,
        r#"{"type":"bot_page","id":"14","bot_id":"b1"}"#,
    ];
    for line in requests {
        let env = client_round_trip(line);
        assert_eq!(env.msg.kind(), value(line)["type"].as_str().unwrap());
    }
    let reads: Vec<bool> = requests
        .iter()
        .map(|l| {
            serde_json::from_str::<ClientEnvelope>(l)
                .unwrap()
                .msg
                .is_query()
        })
        .collect();
    assert_eq!(
        reads,
        [
            false, false, false, false, true, true, false, true, true, false, true, false, false,
            true
        ],
        "only reads may overtake"
    );

    let replies = [
        r#"{"type":"attachment","re":"4","thread_id":"t","item_id":"i12","index":0,"mime":"image/jpeg","data":"/9j/","width":480,"height":160}"#,
        r#"{"type":"background_output","re":"5","thread_id":"t","task_id":"b1","output":"ready on :5173"}"#,
        r#"{"type":"background_output","re":"5","thread_id":"t","task_id":"b1"}"#,
        r#"{"type":"icon","re":"7","agent":"acp:mistral-vibe","hash":"0f3a","png":"iVBORw0K","template":true}"#,
        r#"{"type":"ack","re":"2","text":"and open a PR"}"#,
        r#"{"type":"welcome","re":"1","protocol":1,"host":{"id":"h","name":"Mac","version":"0.4.0"},"features":["search","sub_agents","snooze","mark_unread","delete","regenerate_title","use_reset","queue_action","attachment","background","icon","basecamp_v2","note_images","machines","note_files","card_actions","update_phone","media","limit_actions","context_card","turn_preview","consult","resume_interrupted","uploads","side_chat","sub_agent_view","failed_checks","rules","continue_on_account","compact_offer","switch_preview","diff_viewed","machine_files","secret_answer","bots","connections","phone_sign_in","study","server_answer","queue_send","long_pictures","agent_threads","agent_sign_in","bot_chats","bot_setup","turn_diff","tool_output","wake","carry","schedules","approval_about","usage_accounts","stay_reachable","turn_sign_in","fast","basecamp_waits","last_selected","designs","typing","pull_requests"]}"#,
        r#"{"type":"usage","re":"9","providers":[{"agent":{"key":"codex","name":"Codex","logo":"codex"},"plan":"ChatGPT Pro","limits":[],
            "resets":[{"id":"rc-1","title":"Full reset (Weekly + 5 hr)","expires_at":1791030000000}]},
            {"agent":{"key":"acp:devin","name":"Devin"},"limits":[],"no_limits":true,"as_of":1791020000000,"today":"Today in Trek: 12K tokens"}],"picked":true}"#,
    ];
    for line in replies {
        server_round_trip(line);
    }
    for line in [
        r#"{"type":"bot_chat","re":"11","bot_id":"b7","conversation":"5f1c","messages":[{"id":"1766400000000-0","from":"you","text":"What changed?","at":1766400000000},{"id":"1766400004000-0","from":"person","name":"Ana","text":"Three things","cut":true,"at":1766400004000,"files":["notes.pdf"]}],"more":true,"working":true,"conversations":[{"id":"5f1c","title":"Ana","at":1766400004000,"waits":true}],"unsent":[{"id":"u1","text":"And yesterday?","why":"It took too long to answer","at":1766400020000}],"cant_send":"This bot is paused: resume it to send."}"#,
        r#"{"type":"bot_chat","re":"11","bot_id":"b7","messages":[]}"#,
        r#"{"type":"bot_page","re":"14","bot_id":"b1","instructions":"List what needs me","threads":[{"thread_id":"t2","title":"Links","at":1766400000000,"words":"It took too long to answer","failed":true},{"thread_id":"t1","title":"Today","at":1766390000000,"words":"Two things need you today."},{"thread_id":"t0","title":"Old","at":1766380000000}],"did":[{"at":1766400000000,"text":"Ran its routine"},{"at":1766390000000,"text":"It took too long to answer","failed":true}],"schedule":"every day at 08:30","next_run":1766478600000,"last_run":1766392200000,"routine":"List what needs me today","may":{"level":"Supervised","words":"Asks before every edit and command.","uses":["Browser"],"starts":["An error happens too often"]},"memory":[{"text":"Prefers short lists","at":1766300000000,"pinned":true}]}"#,
        r#"{"type":"bot_page","re":"14","bot_id":"b7"}"#,
    ] {
        server_round_trip(line);
    }
    let welcome: ServerEnvelope = serde_json::from_str(replies[5]).unwrap();
    let ServerMessage::Welcome { features, .. } = welcome.msg else {
        panic!()
    };
    assert_eq!(features, feature::ALL, "a Mac that does them all says so");
}

#[test]
fn parity_fields_ride_on_rows_and_older_ones_still_read() {
    let row = r#"{"id":"t","title":"x","project":{"id":"p","name":"web","hue":10,"monogram":"WE","icon":"9c1e"},
        "agent":{"key":"acp:mistral-vibe","name":"Mistral Vibe","icon":"0f3a"},"run_state":"working","section":"working",
        "cost":{"label":"≈ $1.84 at API prices","cached":"92% cached","cached_detail":"157K of 171K prompt tokens came from the prompt cache."},
        "queued":[{"text":"then the docs"},{"text":"","images":2},{"text":"carry on","reset":true}],
        "background_tasks":[{"id":"b1","kind":"shell","title":"pnpm dev","line":"ready on :5173","since":1791020000000,"readable":true,"stoppable":true},
                            {"id":"b2","kind":"something_new","title":"x"}]}"#;
    let t: ThreadSummary = serde_json::from_str(row).unwrap();
    assert_eq!(t.project.icon.as_deref(), Some("9c1e"));
    assert_eq!(t.agent.icon.as_deref(), Some("0f3a"));
    assert_eq!(
        t.cost.as_ref().unwrap().cached.as_deref(),
        Some("92% cached")
    );
    assert_eq!((t.queued[1].images, t.queued[2].reset), (2, true));
    assert_eq!(
        t.background_tasks[1].kind,
        BackgroundKind::Other,
        "a kind this phone doesn't know"
    );

    // Nothing new on the wire when there's nothing to say: older phones read what they did.
    let plain = serde_json::to_value(ThreadSummary {
        id: "t".into(),
        ..Default::default()
    })
    .unwrap();
    for key in ["queued", "background_tasks"] {
        assert!(
            plain.get(key).is_none(),
            "{key} should be skipped when empty"
        );
    }
    assert!(plain["project"].get("icon").is_none() && plain["agent"].get("icon").is_none());
    let user = item_round_trip(
        r#"{"id":"i3","seq":4,"at":null,"kind":"user","text":"/model sonnet","images":0,"aside":true}"#,
    );
    assert!(matches!(user.body, ItemBody::User { aside: true, .. }));
    let old =
        item_round_trip(r#"{"id":"i2","seq":3,"at":null,"kind":"user","text":"hi","images":0}"#);
    assert!(
        matches!(old.body, ItemBody::User { aside: false, .. }),
        "an older Mac's message is a prompt"
    );
    let theirs = item_round_trip(
        r#"{"id":"i4","seq":5,"at":null,"kind":"user","text":"From Parser:\n\nRename it","images":0,"from":"Parser"}"#,
    );
    assert!(matches!(theirs.body, ItemBody::User { from: Some(name), .. } if name == "Parser"));
    let welcome: ServerEnvelope = serde_json::from_str(
        r#"{"type":"welcome","protocol":1,"host":{"id":"h","name":"Mac","version":"0.3"}}"#,
    )
    .unwrap();
    assert!(
        matches!(welcome.msg, ServerMessage::Welcome { ref features, .. } if features.is_empty()),
        "an older Mac lists nothing"
    );
}

#[test]
fn live_cards_and_their_buttons() {
    // A pull request checking, with its commits; a run that failed; a release published.
    let pr = item_round_trip(
        r#"{"id":"i40","seq":90,"at":null,"kind":"card","card":{"key":"https://github.com/o/r/pull/128","kind":"pr","phase":"checking","title":"Refresh sessions","number":128,"url":"https://github.com/o/r/pull/128","head":"feat/session-refresh","base":"main","repo":"o/r","commits":3,
            "history":[{"title":"Add session refresh tests","oid":"d29f50a","author":"jordan","committed_ms":1791020000000}],"added":128,"removed":36,
            "checks":[{"name":"build (macos)","state":"pass"},{"name":"build (windows)","state":"running"},{"name":"clippy","state":"queued"}],"created_ms":1791019000000,"phase_at_ms":1791020000000}}"#,
    );
    let ItemBody::Card { card } = &pr.body else {
        panic!("{:?}", pr.body)
    };
    assert_eq!(
        (card.kind, card.phase, card.number),
        (CardKind::Pr, CardPhase::Checking, Some(128))
    );
    assert_eq!(card.checks[1].state, CardCheckState::Running);
    assert_eq!(pr.body.kind(), "card");
    assert!(!pr.body.is_request() && !pr.body.is_attached());
    // Where it isn't drawn (another Trek driving this one): its line, as the Mac words it.
    assert_eq!(card.summary(), "Pull request #128 · Checking");

    let run = item_round_trip(
        r#"{"id":"i41","seq":91,"at":null,"kind":"card","card":{"key":"run-39779843418","kind":"run","phase":"failed","title":"CI","number":39779843418,"head":"main","step":"Failed: Test (Windows)",
            "stages":[{"label":"Clippy","state":"pass","started_ms":1791020000000,"ended_ms":1791020250000},{"label":"Test (Windows)","state":"fail","started_ms":1791020000000,"ended_ms":1791021440000}],
            "subject":"Side chat","event":"push","started_ms":1791020000000,"ended_ms":1791021450000,"actions":["rerun"]}}"#,
    );
    let ItemBody::Card { card } = &run.body else {
        panic!()
    };
    assert_eq!(card.actions, [CardActionKind::Rerun]);
    assert_eq!(card.stages[1].state, CardCheckState::Fail);

    item_round_trip(
        r#"{"id":"i42","seq":92,"at":null,"kind":"card","card":{"key":"release-0.4.28","kind":"release","phase":"published","title":"Release v0.4.28","version":"0.4.28","channel":"stable",
            "stages":[{"label":"macOS app","state":"pass"},{"label":"Publish","state":"pass"}],"notes_url":"https://github.com/o/r/releases/tag/v0.4.28"}}"#,
    );

    // A card from a newer Mac (a kind, phase or check state this build doesn't know, fields it
    // doesn't have) still reads; one with nothing in it is a pull request being created.
    let newer: Item = serde_json::from_str(
        r#"{"id":"i43","seq":93,"kind":"card","card":{"key":"k","kind":"deploy","phase":"rolling_out","checks":[{"name":"x","state":"timed_out"}],"preview":{"url":"https://x"}}}"#,
    )
    .unwrap();
    let ItemBody::Card { card } = newer.body else {
        panic!()
    };
    assert_eq!((card.kind, card.phase), (CardKind::Other, CardPhase::Other));
    assert_eq!(card.checks[0].state, CardCheckState::Skipped);
    let empty: Item =
        serde_json::from_str(r#"{"id":"i44","seq":94,"kind":"card","card":{}}"#).unwrap();
    assert_eq!(
        empty.body,
        ItemBody::Card {
            card: RemoteCard::default()
        }
    );

    // Its buttons: acked, not reads (they wait their turn behind the requests before them).
    for line in [
        r#"{"type":"card_action","id":"1","thread_id":"t","key":"https://github.com/o/r/pull/128","action":"merge"}"#,
        r#"{"type":"card_action","id":"2","thread_id":"t","key":"https://github.com/o/r/pull/128","action":"resolve"}"#,
        r#"{"type":"card_action","id":"3","thread_id":"t","key":"run-39779843418","action":"rerun"}"#,
    ] {
        let env = client_round_trip(line);
        assert_eq!(env.msg.kind(), "card_action");
        assert!(!env.msg.is_query());
    }
    assert!(
        serde_json::from_str::<ClientEnvelope>(
            r#"{"type":"card_action","thread_id":"t","key":"k","action":"force_push"}"#
        )
        .is_err(),
        "only the buttons the card has"
    );
    assert!(feature::ALL.contains(&feature::CARD_ACTIONS));
}

#[test]
fn updating_the_iphone_app() {
    // Asked for, at the release the phone was offered, or at the Mac's own version.
    let asked = client_round_trip(r#"{"type":"update_phone","id":"7","version":"0.4.28"}"#);
    assert_eq!(asked.msg.kind(), "update_phone");
    assert_eq!(
        asked.msg,
        ClientMessage::UpdatePhone(UpdatePhoneRequest {
            version: Some("0.4.28".into())
        })
    );
    let bare: ClientEnvelope = serde_json::from_str(r#"{"type":"update_phone"}"#).unwrap();
    assert_eq!(
        bare.msg,
        ClientMessage::UpdatePhone(UpdatePhoneRequest::default())
    );
    assert!(
        !bare.msg.is_query(),
        "it changes the phone, it doesn't read"
    );

    // How it goes, to every phone; a detail or a reason only when there is one.
    for line in [
        r#"{"type":"phone_update","state":"building","version":"0.4.28"}"#,
        r#"{"type":"phone_update","state":"installing","version":"0.4.28"}"#,
        r#"{"type":"phone_update","state":"installed","version":"0.4.28"}"#,
        r#"{"type":"phone_update","state":"failed","message":"Your Mac couldn't reach the iPhone: plug it in or join the same Wi-Fi"}"#,
    ] {
        server_round_trip(line);
    }
    let failed = ServerEnvelope::push(ServerMessage::PhoneUpdate(PhoneUpdate {
        state: PhoneUpdateState::Failed,
        version: None,
        message: Some("The build failed on your Mac".into()),
    }));
    assert_eq!(
        value(&failed.to_json()),
        json!({"type": "phone_update", "state": "failed", "message": "The build failed on your Mac"})
    );

    // The snapshot names the newest Trek the Mac knows; an older Mac's has no `release`, and one
    // without notes has no `note`.
    let snapshot = server_round_trip(
        r#"{"type":"snapshot","threads":[],"projects":[],"agents":[],"release":{"version":"0.4.28","note":"Phone: Update now"}}"#,
    );
    let ServerMessage::Snapshot(s) = snapshot.msg else {
        panic!()
    };
    assert_eq!(
        s.release,
        Some(TrekRelease {
            version: "0.4.28".into(),
            note: Some("Phone: Update now".into())
        })
    );
    let older: ServerEnvelope =
        serde_json::from_str(r#"{"type":"snapshot","threads":[],"projects":[],"agents":[]}"#)
            .unwrap();
    let ServerMessage::Snapshot(s) = older.msg else {
        panic!()
    };
    assert_eq!(s.release, None);
    server_round_trip(
        r#"{"type":"snapshot","threads":[],"projects":[],"agents":[],"release":{"version":"0.4.27"}}"#,
    );
}

#[test]
fn the_snapshot_carries_the_macs_look() {
    // As docs/MOBILE.md shows it ("The Mac's look").
    let snapshot = server_round_trip(
        r##"{"type":"snapshot","threads":[],"projects":[],"agents":[],
            "look":{"theme":{"id":"journal","name":"Journal","description":"Warm paper, the conversation set in a serif, olive-ink accents.",
                             "mode":"light","ui_font":"sans","conversation_font":"serif","ui_size":15.0,"conversation_size":16.0,
                             "corners":1.25,"density":"roomy","motion":"calm",
                             "dark":{"accent":"#B7C77EFF","window":"#14110EFF","text":"#ECE4D8FF"},
                             "light":{"accent":"#56692AFF","on_accent":"#FFFFFFFF","window":"#FBF8F2FF"}},
                    "background":"builtin:paintings/matterhorn","placement":"chat","dim":0.5}}"##,
    );
    let ServerMessage::Snapshot(s) = snapshot.msg else {
        panic!()
    };
    let look = s.look.unwrap();
    assert_eq!(look.theme.conversation_font, "serif");
    assert_eq!(look.theme.light.accent.as_deref(), Some("#56692AFF"));
    assert_eq!(look.theme.dark.sidebar, None);
    assert_eq!(
        look.background.as_deref(),
        Some("builtin:paintings/matterhorn")
    );
    // Trek's own look sets no colours and may have no art: neither is sent.
    server_round_trip(
        r#"{"type":"snapshot","threads":[],"projects":[],"agents":[],
            "look":{"theme":{"id":"trek","name":"Trek","mode":"any","ui_font":"sans","conversation_font":"sans",
                             "ui_size":14.0,"conversation_size":14.5,"corners":1.0,"density":"regular","motion":"standard"},
                    "placement":"new_thread","dim":0.5}}"#,
    );
    // An older Mac's snapshot has none.
    let older: ServerEnvelope =
        serde_json::from_str(r#"{"type":"snapshot","threads":[],"projects":[],"agents":[]}"#)
            .unwrap();
    let ServerMessage::Snapshot(s) = older.msg else {
        panic!()
    };
    assert_eq!(s.look, None);
}

#[test]
fn a_computer_says_what_its_sleep_does() {
    let snapshot = server_round_trip(
        r#"{"type":"snapshot","threads":[],"projects":[],"agents":[],
            "power":{"pauses":true,"on_battery":true}}"#,
    );
    let ServerMessage::Snapshot(s) = snapshot.msg else {
        panic!()
    };
    let paused = Power {
        pauses: true,
        on_battery: true,
    };
    assert_eq!(s.power, Some(paused));
    let env =
        server_round_trip(r#"{"type":"going_to_sleep","power":{"pauses":true,"on_battery":true}}"#);
    let sleeps = |power| ServerMessage::GoingToSleep { power };
    assert_eq!(env.msg, sleeps(Some(paused)));
    let env = server_round_trip(r#"{"type":"going_to_sleep"}"#);
    assert_eq!(env.msg, sleeps(None));
    // One where it doesn't matter, and an older one, say nothing of it.
    let older: ServerEnvelope =
        serde_json::from_str(r#"{"type":"snapshot","threads":[],"projects":[],"agents":[]}"#)
            .unwrap();
    let ServerMessage::Snapshot(s) = older.msg else {
        panic!()
    };
    assert_eq!(s.power, None);
}

#[test]
fn a_release_says_what_changed_in_its_first_line() {
    let first = |notes: &str| TrekRelease::first_note(notes);
    assert_eq!(
        first("## What's new\n\n- Phone: an Update now button\n- Mac: updates while closed"),
        Some("Phone: an Update now button".into())
    );
    assert_eq!(first("Faster startup."), Some("Faster startup.".into()));
    assert_eq!(first("\n  \n"), None);
    assert_eq!(first("- "), None);
    let long = first(&format!("- {}", "word ".repeat(60))).unwrap();
    assert_eq!(long.chars().count(), 160);
    assert!(long.ends_with('…'));
}

#[test]
fn a_thread_as_the_mac_shows_it_on_items_and_rows() {
    // A turn's verdict, a handoff's agents, a message's videos and what `watch_video` saw.
    for line in [
        r#"{"id":"i9","seq":10,"at":1791020400000,"kind":"turn_end","took_secs":95,"verified":{"passed":true,"commands":["verify-trek check"]}}"#,
        r#"{"id":"i9","seq":10,"at":1791020400000,"kind":"turn_end","took_secs":95,"verified":{"passed":false,"commands":["verify-trek check","verify-trek check --feature compose"]}}"#,
        r#"{"id":"i5","seq":14,"at":null,"kind":"handoff","from":"Claude Opus 5.5","to":"Codex GPT-6","from_agent":{"key":"claude-code","name":"Claude Code","logo":"claude-code"},"to_agent":{"key":"codex","name":"Codex","logo":"codex"}}"#,
        r#"{"id":"i1","seq":1,"at":null,"kind":"user","text":"what happens in @clip.mov","images":0,"videos":["/Users/me/web/clip.mov"]}"#,
        r#"{"id":"i3","seq":3,"at":null,"kind":"tool","call_id":"c1","tool":"other","title":"mcp__trek-video__watch_video","detail":"clip.mov","status":"done","output":"Manifest: /x/manifest.json","added":null,"removed":null,
            "watch":{"source":"/Users/me/web/clip.mov","video":"/Users/me/web/clip.mov","duration":12.5,"frames":[{"t":0.0,"path":"/x/f0.jpg"},{"t":1.5,"path":"/x/f1.jpg"}]}}"#,
        r#"{"id":"i4","seq":4,"at":null,"kind":"tool","call_id":"c2","tool":"other","title":"watch_video","detail":"https://youtu.be/x","status":"done","output":"","added":null,"removed":null,
            "watch":{"source":"https://youtu.be/x","video":null,"duration":null,"frames":[]}}"#,
    ] {
        item_round_trip(line);
    }
    // An older Mac's items still read, with nothing new in them; and nothing new is sent when
    // there's nothing to say.
    let old = item_round_trip(r#"{"id":"i9","seq":10,"at":null,"kind":"turn_end","took_secs":3}"#);
    assert_eq!(
        old.body,
        ItemBody::TurnEnd {
            took_secs: 3,
            verified: None
        }
    );
    let old = item_round_trip(
        r#"{"id":"i5","seq":14,"at":null,"kind":"handoff","from":"Claude Opus 5.5","to":"Codex GPT-6"}"#,
    );
    assert!(matches!(
        old.body,
        ItemBody::Handoff {
            from_agent: None,
            to_agent: None,
            ..
        }
    ));
    let old = item_round_trip(
        r#"{"id":"i3","seq":3,"at":null,"kind":"tool","call_id":"c1","tool":"read","title":"Read","detail":"a.rs","status":"done","output":"","added":null,"removed":null}"#,
    );
    assert!(matches!(
        old.body,
        ItemBody::Tool {
            watch: None,
            sub_agent: None,
            ..
        }
    ));
    let old =
        item_round_trip(r#"{"id":"i2","seq":3,"at":null,"kind":"user","text":"hi","images":0}"#);
    assert!(matches!(old.body, ItemBody::User { ref videos, .. } if videos.is_empty()));

    // Rows: another thread in the folder, and the limit bar.
    let row = r#"{"id":"t","title":"x","project":{"id":"p","name":"web","hue":10,"monogram":"WE"},
        "agent":{"key":"claude-code","name":"Claude Code"},"run_state":"idle","section":"inbox",
        "shares_folder":true,"pause":{"resets_at":1791030000000,"resume":true,"wrapped":false}}"#;
    let t: ThreadSummary = serde_json::from_str(row).unwrap();
    assert!(t.shares_folder);
    assert_eq!(
        t.pause,
        Some(LimitPause {
            resets_at: Some(1791030000000),
            resume: true,
            wrapped: false,
            cleared: false,
            other_account: None,
        })
    );
    let unknown: ThreadSummary = serde_json::from_str(
        r#"{"id":"t","title":"x","project":{"id":"p","name":"web","hue":10,"monogram":"WE"},
        "agent":{"key":"claude-code","name":"Claude Code"},"run_state":"idle","section":"inbox","pause":{}}"#,
    )
    .unwrap();
    assert_eq!(
        unknown.pause,
        Some(LimitPause::default()),
        "a reset not known"
    );
    assert_eq!(
        serde_json::to_value(LimitPause::default()).unwrap(),
        json!({"resets_at": null, "resume": false, "wrapped": false})
    );
    let plain = serde_json::to_value(ThreadSummary {
        id: "t".into(),
        ..Default::default()
    })
    .unwrap();
    for key in ["shares_folder", "pause"] {
        assert!(plain.get(key).is_none(), "{key} should be skipped");
    }
}

#[test]
fn a_thread_s_files_the_limit_bar_the_context_card_and_the_confirm_card() {
    let requests = [
        r#"{"type":"media","id":"1","thread_id":"t","path":"out/shot.png","max_px":1024,"offset":0}"#,
        r#"{"type":"media","id":"2","thread_id":"t","path":"/Users/me/web/clip.mov","offset":1048576,"length":1048576}"#,
        r#"{"type":"context_card","id":"3","thread_id":"t"}"#,
        r#"{"type":"turn_preview","id":"4","thread_id":"t","item_id":"i12","action":"undo"}"#,
        r#"{"type":"turn_preview","id":"5","thread_id":"t","item_id":"i8","action":"rewind"}"#,
        r#"{"type":"thread_action","id":"6","thread_id":"t","action":{"kind":"resume_at_reset"}}"#,
        r#"{"type":"thread_action","id":"7","thread_id":"t","action":{"kind":"cancel_resume"}}"#,
        r#"{"type":"thread_action","id":"8","thread_id":"t","action":{"kind":"try_again"}}"#,
        r#"{"type":"thread_action","id":"9","thread_id":"t","action":{"kind":"snooze_until_reset"}}"#,
        r#"{"type":"thread_action","id":"10","thread_id":"t","action":{"kind":"compact"}}"#,
        r#"{"type":"send","id":"11","thread_id":"t","text":"Which cache is better?","mode":null,"consult":{"with":["codex/gpt-5.6-sol/high","claude-code/claude-opus-5-5/max"],"style":"arena","then":"report","judge":"codex/gpt-6/high"}}"#,
    ];
    for line in requests {
        let env = client_round_trip(line);
        assert_eq!(env.msg.kind(), value(line)["type"].as_str().unwrap());
    }
    let reads: Vec<bool> = requests
        .iter()
        .map(|l| {
            serde_json::from_str::<ClientEnvelope>(l)
                .unwrap()
                .msg
                .is_query()
        })
        .collect();
    assert_eq!(
        reads,
        [
            true, true, true, true, true, false, false, false, false, false, false
        ],
        "only reads may overtake"
    );
    // A bare `media` reads from the start; a bare `consult` advises, then implements.
    let bare: ClientEnvelope =
        serde_json::from_str(r#"{"type":"media","thread_id":"t","path":"a.png"}"#).unwrap();
    assert_eq!(
        bare.msg,
        ClientMessage::Media(MediaRequest {
            thread_id: "t".into(),
            path: "a.png".into(),
            max_px: None,
            long: None,
            offset: 0,
            length: None,
        })
    );
    let sent: ClientEnvelope = serde_json::from_str(
        r#"{"type":"send","thread_id":"t","text":"hi","consult":{"with":["codex/gpt-6/high"]}}"#,
    )
    .unwrap();
    let ClientMessage::Send(SendRequest {
        consult: Some(consult),
        ..
    }) = sent.msg
    else {
        panic!()
    };
    assert_eq!(
        (consult.style, consult.then, consult.judge),
        (ConsultStyle::Advise, ConsultThen::Implement, None)
    );
    let plain: ClientEnvelope =
        serde_json::from_str(r#"{"type":"send","thread_id":"t","text":"hi"}"#).unwrap();
    assert!(matches!(
        plain.msg,
        ClientMessage::Send(SendRequest { consult: None, .. })
    ));

    let replies = [
        r#"{"type":"media","re":"1","thread_id":"t","path":"out/shot.png","mime":"image/jpeg","offset":0,"total":48213,"bytes_b64":"/9j/","width":1024,"height":640}"#,
        r#"{"type":"media","re":"2","thread_id":"t","path":"/Users/me/web/clip.mov","mime":"video/quicktime","offset":1048576,"total":5242880,"bytes_b64":"AAAA"}"#,
        r#"{"type":"context_card","re":"3","thread_id":"t","used":120000,"window":200000,"reserved":10000,
            "parts":[{"kind":"system","label":"System","tokens":14000,"detail":[{"label":"The agent's own prompt and its tools' definitions","value":null}],"note":"Estimated: what the agent counts that isn't a message, skill or server."},
                     {"kind":"mcp","label":"MCP","tokens":9000,"detail":[{"label":"trek-browser, trek-orchestrate","value":"6K"},{"label":"Instructions","value":"3K"}],"note":"Estimated, about 3000 tokens a server."},
                     {"kind":"messages","label":"Messages","tokens":97000,"detail":[{"label":"42 messages and tool results","value":null}],"note":null},
                     {"kind":"free","label":"Free","tokens":70000,"detail":[],"note":null},
                     {"kind":"reserved","label":"Reserved","tokens":10000,"detail":[],"note":"Estimated: no agent reports its reserve."}],
            "compact":"ready"}"#,
        r#"{"type":"turn_preview","re":"4","thread_id":"t","item_id":"i12","recap":false,"files":[{"path":"README.md","change":"revert"},{"path":"new.rs","change":"delete"},{"path":"old.rs","change":"bring_back"},{"path":"vendor/x","change":"nested"},{"path":"big.bin","change":"kept"}],"unavailable":null}"#,
        r#"{"type":"turn_preview","re":"5","thread_id":"t","item_id":"i8","recap":true,"files":null,"unavailable":"This folder isn't a git repository, so Trek keeps no file checkpoints for it."}"#,
    ];
    for line in replies {
        server_round_trip(line);
    }
    for state in ["ready", "running", "busy", "none"] {
        let s: CompactState = serde_json::from_value(json!(state)).unwrap();
        assert_eq!(serde_json::to_value(s).unwrap(), json!(state));
    }
    let media: ServerEnvelope = serde_json::from_str(replies[1]).unwrap();
    let ServerMessage::Media(m) = media.msg else {
        panic!()
    };
    assert_eq!(m.bytes().unwrap(), [0, 0, 0]);
    for f in [
        feature::MEDIA,
        feature::LIMIT_ACTIONS,
        feature::CONTEXT_CARD,
        feature::TURN_PREVIEW,
        feature::CONSULT,
    ] {
        assert!(feature::ALL.contains(&f));
    }
}

#[test]
fn a_row_s_ask_and_cut_off_turn_are_left_out_until_there_is_one() {
    let plain = serde_json::to_value(ThreadSummary::default()).unwrap();
    assert!(plain.get("ask").is_none() && plain.get("cut_short").is_none());
    assert!(plain.get("cut_left").is_none());
    // An older Mac's row has neither.
    let row: ThreadSummary = serde_json::from_value(plain).unwrap();
    assert!(row.ask.is_none() && row.cut_short.is_none() && !row.interrupted);
    assert!(!row.cut_left);

    let row = ThreadSummary {
        ask: Some(RowAsk {
            request_id: "r1".into(),
            detail: "cargo test".into(),
        }),
        cut_short: Some(CutShort {
            state: CutShortState::Failed,
            how: "Reopens its Codex session".into(),
            waiting: false,
            asked: None,
            why: Some("It stopped".into()),
        }),
        ..Default::default()
    };
    let json = serde_json::to_value(&row).unwrap();
    assert_eq!(json["ask"]["request_id"], "r1");
    assert_eq!(json["cut_short"]["state"], "failed");
    assert_eq!(serde_json::from_value::<ThreadSummary>(json).unwrap(), row);

    for (action, kind) in [
        (ThreadAction::ResumeInterrupted, "resume_interrupted"),
        (ThreadAction::DismissInterrupted, "dismiss_interrupted"),
    ] {
        let json = serde_json::to_value(&action).unwrap();
        assert_eq!(json["kind"], kind);
        assert_eq!(
            serde_json::from_value::<ThreadAction>(json).unwrap(),
            action
        );
    }
}

#[test]
fn files_from_the_phone_go_up_in_pieces() {
    let id = "3F2504E0-4F89-11D3-9A0C-0305E82C3301";
    let line = format!(
        r#"{{"type":"upload_part","id":"20","upload_id":"{id}","name":"IMG_0042.MOV","total":10485760,"offset":4194304,"data":"AAEC"}}"#
    );
    let env = client_round_trip(&line);
    assert_eq!(env.msg.kind(), "upload_part");
    assert!(!env.msg.is_query(), "it writes, in order");
    let ClientMessage::UploadPart(part) = env.msg else {
        panic!()
    };
    let piece = part.decode().unwrap();
    assert_eq!(
        (
            piece.upload_id.as_str(),
            piece.name.as_str(),
            piece.offset,
            piece.bytes
        ),
        (
            "3f2504e0-4f89-11d3-9a0c-0305e82c3301",
            "IMG_0042.MOV",
            4194304,
            vec![0, 1, 2]
        )
    );

    // Each piece is answered with how far the file got; the last says it's in.
    for line in [
        format!(
            r#"{{"type":"upload_progress","re":"20","upload_id":"{id}","received":4194307,"total":10485760}}"#
        ),
        format!(
            r#"{{"type":"upload_progress","re":"22","upload_id":"{id}","received":10485760,"total":10485760,"done":true}}"#
        ),
    ] {
        server_round_trip(&line);
    }
    let last: ServerEnvelope = serde_json::from_str(&format!(
        r#"{{"type":"upload_progress","upload_id":"{id}","received":3,"total":3,"done":true}}"#
    ))
    .unwrap();
    assert!(matches!(
        last.msg,
        ServerMessage::UploadProgress(UploadProgress { done: true, .. })
    ));

    // A message takes them by id; one without any reads as before (and older Macs never see it).
    let sent = client_round_trip(&format!(
        r#"{{"type":"send","id":"23","thread_id":"t","text":"What happens at 0:12?","mode":null,"files":["{id}"]}}"#
    ));
    let ClientMessage::Send(SendRequest { files, .. }) = sent.msg else {
        panic!()
    };
    assert_eq!(files, [id]);
    let started = client_round_trip(&format!(
        r#"{{"type":"new_thread","id":"24","project_id":"p1","agent":"codex","model":null,"text":"Summarise this","worktree":false,"files":["{id}"]}}"#
    ));
    let ClientMessage::NewThread(NewThreadRequest { files, .. }) = started.msg else {
        panic!()
    };
    assert_eq!(files, [id]);
    let plain = SendRequest {
        thread_id: "t".into(),
        text: "x".into(),
        mode: None,
        images: vec![],
        consult: None,
        files: vec![],
        shows_steers: false,
    };
    assert!(serde_json::to_value(&plain).unwrap().get("files").is_none());
    assert!(feature::ALL.contains(&feature::UPLOADS));
}

#[test]
fn pieces_that_cannot_be_kept_are_refused() {
    let part = |id: &str, name: &str, total: u64, offset: u64, data: &str| UploadPart {
        upload_id: id.into(),
        name: name.into(),
        total,
        offset,
        data: data.into(),
        from: None,
        image: false,
    };
    let id = "3f2504e0-4f89-11d3-9a0c-0305e82c3301";
    assert!(part(id, "a.txt", 3, 0, "AAEC").decode().is_ok());
    // An empty file is one empty piece.
    assert!(part(id, "empty.txt", 0, 0, "").decode().is_ok());
    for (bad, why) in [
        (
            part("not-a-uuid", "a.txt", 3, 0, "AAEC"),
            "isn't an upload id",
        ),
        (
            part("../../etc/passwd", "a.txt", 3, 0, "AAEC"),
            "isn't an upload id",
        ),
        (part(id, "../..", 3, 0, "AAEC"), "can't be a file's name"),
        (part(id, "\u{7}", 3, 0, "AAEC"), "can't be a file's name"),
        (
            part(id, "huge.mov", MAX_UPLOAD + 1, 0, "AAEC"),
            "too big to send",
        ),
        (part(id, "a.txt", 3, 4, ""), "past the end"),
        (part(id, "a.txt", 2, 0, "AAEC"), "runs past the end"),
        (part(id, "a.txt", 3, 0, ""), "empty"),
        (part(id, "a.txt", 3, 0, "not base64!"), "isn't base64"),
    ] {
        let err = bad.decode().unwrap_err();
        assert!(err.contains(why), "{bad:?}: {err}");
    }
    // Over a piece's most, told from the base64's length before decoding it.
    let big = "A".repeat((MAX_UPLOAD_PART as usize).div_ceil(3) * 4 + 8);
    let err = part(id, "a.bin", MAX_UPLOAD, 0, &big).check().unwrap_err();
    assert!(err.contains("piece is too big"), "{err}");
    // A name that only needs cleaning is kept cleaned, its extension and all.
    assert_eq!(
        part(id, "../../tmp/évil\u{0}.sh", 3, 0, "AAEC")
            .decode()
            .unwrap()
            .name,
        "évil.sh"
    );
}

#[test]
fn a_side_chat_is_found_or_started_and_older_messages_still_read() {
    // Looking for the one a thread has: nothing but the thread.
    let find = client_round_trip(r#"{"type":"side_chat","id":"4","thread_id":"t"}"#);
    let ClientMessage::SideChat(req) = find.msg else {
        panic!()
    };
    assert_eq!((req.thread_id.as_str(), req.text), ("t", None));
    // Starting one: its first message, with photos when there are some.
    let start = client_round_trip(
        r#"{"type":"side_chat","id":"5","thread_id":"t","text":"What does retry() do?","images":[{"mime":"image/png","data":"iVBORw0K"}]}"#,
    );
    let ClientMessage::SideChat(req) = start.msg else {
        panic!()
    };
    assert_eq!(req.text.as_deref(), Some("What does retry() do?"));
    assert_eq!(req.images.len(), 1);
    assert_eq!(
        ClientMessage::SideChat(SideChatRequest::default()).kind(),
        "side_chat"
    );
    // The answer: the side chat's row, or none while the thread has no side chat.
    let found = server_round_trip(
        r#"{"type":"side_chat","re":"5","thread_id":"t","side":{"id":"s","title":"What does retry() do?","project":{"id":"p","name":"trek","hue":24,"monogram":"TR"},"agent":{"key":"codex","name":"Codex"},"model":null,"model_label":null,"run_state":"working","needs":null,"section":"settled","unseen":false,"pinned":false,"branch":null,"worktree":false,"activity":null,"working_since":null,"updated_at":1791000000000,"additions":0,"deletions":0}}"#,
    );
    let ServerMessage::SideChat(SideChat { thread_id, side }) = found.msg else {
        panic!()
    };
    assert_eq!(
        (thread_id.as_str(), side.map(|s| s.id)),
        ("t", Some("s".to_string()))
    );
    let none = server_round_trip(r#"{"type":"side_chat","re":"4","thread_id":"t"}"#);
    let ServerMessage::SideChat(SideChat { side, .. }) = none.msg else {
        panic!()
    };
    assert_eq!(side, None);
    assert!(feature::ALL.contains(&feature::SIDE_CHAT));
}

#[test]
fn a_sub_agent_row_says_which_it_is_and_opens_and_steers_it() {
    // A tool item standing for one of the agent's own; an older phone just ignores `sub_agent`.
    let item = item_round_trip(
        r#"{"id":"i4","seq":4,"at":null,"kind":"tool","call_id":"toolu_a","tool":"agent","title":"Agent","detail":"Survey the tests","status":"running","output":"","added":null,"removed":null,"sub_agent":{"agent":{"key":"claude-code","name":"Claude Code","logo":"claude-code"},"label":"Survey the tests","detail":"Reading tests/a.rs · 2 steps","state":"running","since":1791000000000}}"#,
    );
    let ItemBody::Tool {
        sub_agent: Some(link),
        ..
    } = item.body
    else {
        panic!()
    };
    assert_eq!((link.state, link.thread_id), (SubAgentState::Running, None));
    let read =
        client_round_trip(r#"{"type":"sub_agent","id":"6","thread_id":"t","call_id":"toolu_a"}"#);
    assert!(matches!(read.msg, ClientMessage::SubAgent(ref r) if r.call_id == "toolu_a"));
    let say = client_round_trip(
        r#"{"type":"sub_agent_action","id":"7","thread_id":"t","call_id":"toolu_a","action":"message","text":"Count the doc tests too"}"#,
    );
    let ClientMessage::SubAgentAction(req) = say.msg else {
        panic!()
    };
    assert_eq!(req.action, SubAgentAction::Message);
    let stop = client_round_trip(
        r#"{"type":"sub_agent_action","id":"8","thread_id":"t","call_id":"toolu_a","action":"stop"}"#,
    );
    assert!(
        matches!(stop.msg, ClientMessage::SubAgentAction(ref r) if r.action == SubAgentAction::Stop && r.text.is_none())
    );
    let view = server_round_trip(
        r#"{"type":"sub_agent","re":"6","thread_id":"t","call_id":"toolu_a","link":{"agent":{"key":"claude-code","name":"Claude Code"},"label":"Survey the tests","detail":"Running","state":"running"},"prompt":"Survey the tests.","items":[{"id":"s0","seq":0,"at":null,"kind":"assistant","text":"On it.","streaming":false}],"can_stop":true,"can_message":false,"no_message":"Claude Code doesn't take messages for its sub-agents while they run. Write to the thread, and its agent can pass it on."}"#,
    );
    let ServerMessage::SubAgent(v) = view.msg else {
        panic!()
    };
    assert!(v.can_stop && !v.can_message && !v.gone && v.earlier == 0);
    assert!(feature::ALL.contains(&feature::SUB_AGENT_VIEW));
}

/// Another Trek following a thread draws a sub-agent's row from its link as the Mac draws it:
/// since 0.4.64 the link also carries the calls its row lists opened (`activity`) and, for an
/// earlier run of one woken again, the row it works on now (`continued`). A link from an older
/// Mac has neither and still reads; one with them reads on a Trek that knows them and is the
/// same old link to one that doesn't (anything unknown is skipped, as the phone's decoder does).
#[test]
fn a_sub_agent_link_carries_its_steps_and_where_it_went_and_older_links_still_read() {
    // As a 0.4.63 Mac sends it.
    let old = item_round_trip(
        r#"{"id":"i4","seq":4,"at":null,"kind":"tool","call_id":"toolu_a","tool":"agent","title":"Agent","detail":"Survey the tests","status":"running","output":"","added":null,"removed":null,"sub_agent":{"agent":{"key":"claude-code","name":"Claude Code"},"label":"Survey the tests","detail":"Running","state":"running","since":1791000000000}}"#,
    );
    let ItemBody::Tool {
        sub_agent: Some(link),
        ..
    } = old.body
    else {
        panic!()
    };
    assert_eq!((link.activity, link.continued), (None, None));

    // As a newer one sends it: the latest calls, worded as the Mac's row lists them.
    let new = item_round_trip(
        r#"{"id":"i4","seq":5,"at":null,"kind":"tool","call_id":"toolu_a","tool":"agent","title":"Agent","detail":"Survey the tests","status":"running","output":"","added":null,"removed":null,"sub_agent":{"agent":{"key":"claude-code","name":"Claude Code"},"label":"Survey the tests","detail":"Reading tests/a.rs · 4 steps","state":"running","since":1791000000000,"activity":{"summary":"Read 3 files and ran 1 search","phrase":"Reading tests/a.rs","kind":"read","earlier":2,"steps":[{"verb":"Find","text":"fn test_"},{"verb":"Read","text":"tests/a.rs","file":"tests/a.rs","running":true}]}}}"#,
    );
    let ItemBody::Tool {
        sub_agent: Some(link),
        ..
    } = new.body
    else {
        panic!()
    };
    let activity = link.activity.expect("its steps");
    assert_eq!((activity.kind, activity.earlier), (ToolKind::Read, 2));
    assert_eq!(activity.steps.len(), 2);
    assert!(activity.steps[1].running && !activity.steps[0].running);
    assert_eq!(activity.steps[1].file.as_deref(), Some("tests/a.rs"));

    // An earlier run woken again since: where it works now.
    let woken: SubAgentLink = serde_json::from_value(json!({
        "agent": {"key": "claude-code", "name": "Claude Code"},
        "label": "Survey the tests",
        "detail": "Working again further down",
        "state": "running",
        "continued": "toolu_b"
    }))
    .unwrap();
    assert_eq!(woken.continued.as_deref(), Some("toolu_b"));

    // A link from a Trek newer still: what this one doesn't know is skipped.
    let newer: SubAgentLink = serde_json::from_value(json!({
        "agent": {"key": "claude-code", "name": "Claude Code"},
        "label": "Survey the tests",
        "state": "done",
        "took_secs": 12,
        "activity": {"summary": "Ran 1 command", "steps": [{"verb": "", "text": "cargo test", "lines": 4}], "tint": "sky"},
        "cost": "$0.02"
    }))
    .unwrap();
    assert_eq!(newer.state, SubAgentState::Done);
    assert_eq!(newer.activity.unwrap().steps[0].text, "cargo test");

    // Nothing extra on the wire for a row without them.
    let plain = serde_json::to_value(SubAgentLink {
        agent: AgentRef::default(),
        label: "x".into(),
        detail: String::new(),
        state: SubAgentState::Running,
        since: None,
        took_secs: None,
        thread_id: None,
        activity: None,
        continued: None,
    })
    .unwrap();
    assert!(plain.get("activity").is_none() && plain.get("continued").is_none());
}

/// A row as docs/MOBILE.md writes one, with `extra` fields after its own.
fn row_with(extra: &str) -> ThreadSummary {
    let row = format!(
        r#"{{"id":"t","title":"Fix the login","project":{{"id":"p","name":"web","hue":10,"monogram":"WE"}},"agent":{{"key":"claude-code","name":"Claude Code"}},"run_state":"idle","section":"inbox"{extra}}}"#
    );
    serde_json::from_str(&row).unwrap_or_else(|e| panic!("{row}: {e}"))
}

#[test]
fn the_failing_checks_bar_rides_on_the_row_and_its_buttons_are_thread_actions() {
    // As docs/MOBILE.md shows it ("failed_checks").
    let t = row_with(
        r#","needs":{"kind":"failed","text":"CI failed: clippy and 1 more"},"checks":{"url":"https://github.com/acme/web/pull/128","number":128,"failing":["clippy","test (macos)"],"bar":true}"#,
    );
    let checks = t.checks.clone().expect("the bar");
    assert_eq!(checks.failing, ["clippy", "test (macos)"]);
    assert!(checks.bar && !checks.stopped && !checks.sending && !checks.auto);
    // An older phone reads it as a failure with the Mac's words.
    assert_eq!(t.needs.unwrap().kind, NeedsKind::Failed);
    let v = serde_json::to_value(&checks).unwrap();
    assert_eq!(
        v,
        json!({"url":"https://github.com/acme/web/pull/128","number":128,"failing":["clippy","test (macos)"],"bar":true}),
        "only what's set goes"
    );
    for kind in ["send_failed_checks", "dismiss_failed_checks"] {
        let a = client_round_trip(&format!(
            r#"{{"type":"thread_action","id":"1","thread_id":"t","action":{{"kind":"{kind}"}}}}"#
        ));
        assert!(matches!(
            a.msg,
            ClientMessage::ThreadAction(ThreadActionRequest {
                action: ThreadAction::SendFailedChecks | ThreadAction::DismissFailedChecks,
                ..
            })
        ));
    }
    // The project's sending by itself, in the settings.
    let on = client_round_trip(
        r#"{"type":"set_settings","id":"2","send_failed_checks":{"project_id":"p","on":true}}"#,
    );
    let ClientMessage::SetSettings(change) = on.msg else {
        panic!()
    };
    assert_eq!(
        change.send_failed_checks,
        Some(ProjectSwitch {
            project_id: "p".into(),
            on: true
        })
    );
    assert!(feature::ALL.contains(&feature::FAILED_CHECKS));
}

#[test]
fn rules_are_read_tried_and_written_from_the_phone() {
    // As docs/MOBILE.md shows it ("rules").
    let item = item_round_trip(
        r#"{"id":"r3","seq":9,"at":null,"kind":"approval","request_id":"perm-3","title":"Run command","detail":"cargo test --workspace","state":"pending","always_allow":{"kind":"command","pattern":"cargo test"}}"#,
    );
    let ItemBody::Approval {
        always_allow: Some(draft),
        ..
    } = item.body
    else {
        panic!()
    };
    assert_eq!(
        (draft.kind, draft.pattern.as_str()),
        (RuleKind::Command, "cargo test")
    );
    let read = client_round_trip(r#"{"type":"rules","id":"3"}"#);
    assert!(read.msg.is_query());
    let list = server_round_trip(
        r#"{"type":"rules","re":"3","rules":[{"kind":"command","pattern":"rm","action":"deny"},{"kind":"fetch","pattern":"example.com","action":"allow"}],"editable":false}"#,
    );
    let ServerMessage::Rules(list) = list.msg else {
        panic!()
    };
    assert_eq!(list.rules[0].action, RuleVerdict::Deny);
    assert!(!list.editable);
    let add = client_round_trip(
        r#"{"type":"rule_action","id":"4","action":"add","rule":{"kind":"edit","pattern":"~/.ssh/**","action":"deny"}}"#,
    );
    assert!(matches!(
        add.msg,
        ClientMessage::RuleAction(RuleActionRequest::Add { ref rule }) if rule.kind == RuleKind::Edit
    ));
    let remove = client_round_trip(
        r#"{"type":"rule_action","id":"5","action":"remove","index":0,"rule":{"kind":"command","pattern":"rm","action":"deny"}}"#,
    );
    assert!(matches!(
        remove.msg,
        ClientMessage::RuleAction(RuleActionRequest::Remove { index: 0, .. })
    ));
    let test = client_round_trip(
        r#"{"type":"rule_test","id":"6","kind":"command","text":"rm -rf build; echo done"}"#,
    );
    assert!(test.msg.is_query());
    let tried = server_round_trip(
        r#"{"type":"rule_test","re":"6","kind":"command","text":"rm -rf build; echo done","decided_by":"Deny command “rm” decides, because this line runs “rm -rf build”.","rule":0,"levels":[{"level":"supervised","outcome":"refused"},{"level":"auto-accept-edits","outcome":"refused"},{"level":"auto","outcome":"refused"},{"level":"full-access","outcome":"refused"}]}"#,
    );
    let ServerMessage::RuleTest(tried) = tried.msg else {
        panic!()
    };
    assert_eq!(tried.levels[3].level, Access::FullAccess);
    let always = client_round_trip(
        r#"{"type":"always_allow","id":"7","thread_id":"t","request_id":"perm-3","pattern":"cargo test"}"#,
    );
    assert!(!always.msg.is_query());
    assert_eq!(always.msg.kind(), "always_allow");
    // The Mac's say-so, and an older Mac's settings without it.
    let s: MacSettings = serde_json::from_value(json!({
        "default_agent":"codex","default_effort":"high","default_access":"supervised",
        "follow_up":"steer","notifications":"banner",
        "push":{"enabled":false,"when":"away","server":"https://ntfy.sh"},
        "auto_settle_days":3,"theme":"system","phone_rules":false,"send_failed_checks":["p"]
    }))
    .unwrap();
    assert_eq!(
        (s.phone_rules, s.send_failed_checks),
        (Some(false), Some(vec!["p".into()]))
    );
    let old: MacSettings = serde_json::from_value(json!({
        "default_agent":"codex","default_effort":"high","default_access":"supervised",
        "follow_up":"steer","notifications":"banner",
        "push":{"enabled":false,"when":"away","server":"https://ntfy.sh"},
        "auto_settle_days":3,"theme":"system"
    }))
    .unwrap();
    assert_eq!((old.phone_rules, old.send_failed_checks), (None, None));
    assert!(feature::ALL.contains(&feature::RULES));
}

#[test]
fn the_limit_bar_names_another_account_to_carry_on_with() {
    // As docs/MOBILE.md shows it ("continue_on_account").
    let t = row_with(
        r#","pause":{"resets_at":1791030000000,"resume":false,"wrapped":false,"other_account":{"account":"acct-2","label":"Work"}}"#,
    );
    let other = t.pause.unwrap().other_account.unwrap();
    assert_eq!(
        (other.account.as_deref(), other.label.as_str()),
        (Some("acct-2"), "Work")
    );
    let go = client_round_trip(
        r#"{"type":"thread_action","id":"8","thread_id":"t","action":{"kind":"continue_on_account","account":"acct-2"}}"#,
    );
    assert!(matches!(
        go.msg,
        ClientMessage::ThreadAction(ThreadActionRequest {
            action: ThreadAction::ContinueOnAccount { account: Some(ref a) },
            ..
        }) if a == "acct-2"
    ));
    // The normal login has no id.
    let login = client_round_trip(
        r#"{"type":"thread_action","id":"9","thread_id":"t","action":{"kind":"continue_on_account"}}"#,
    );
    assert!(matches!(
        login.msg,
        ClientMessage::ThreadAction(ThreadActionRequest {
            action: ThreadAction::ContinueOnAccount { account: None },
            ..
        })
    ));
    assert!(feature::ALL.contains(&feature::CONTINUE_ON_ACCOUNT));
}

#[test]
fn a_row_offers_compact_once_its_cache_goes() {
    // As docs/MOBILE.md shows it ("compact_offer").
    let t = row_with(
        r#","compact_offer":{"used":90000,"window":200000,"last_active":1791000000000,"lapses_at":1791000300000,"why":"The prompt cache has expired: it lasts about 5 minutes on an API key."}"#,
    );
    let offer = t.compact_offer.unwrap();
    assert_eq!(offer.lapses_at - offer.last_active, 300_000);
    // An older phone, or a row without one: nothing.
    assert_eq!(row_with("").compact_offer, None);
    assert!(feature::ALL.contains(&feature::COMPACT_OFFER));
}

#[test]
fn a_switch_waits_for_the_next_message_and_says_what_goes_with_it() {
    // As docs/MOBILE.md shows it ("switch_preview").
    let hold = client_round_trip(
        r#"{"type":"set_prefs","id":"10","thread_id":"t","agent":"codex","hold":true}"#,
    );
    let ClientMessage::SetPrefs(req) = hold.msg else {
        panic!()
    };
    assert!(req.hold);
    // Unheld (an older phone's), it says nothing of holding.
    let now = serde_json::to_value(ClientMessage::SetPrefs(PrefsRequest {
        thread_id: "t".into(),
        agent: Some("codex".into()),
        ..Default::default()
    }))
    .unwrap();
    assert_eq!(now.get("hold"), None);
    let t = row_with(
        r#","pending_switch":{"agent":{"key":"codex","name":"Codex","logo":"codex"},"model":"gpt-5.6-sol","model_label":"GPT-5.6 Sol","effort":"high","to":"Codex","from":"Claude Code"}"#,
    );
    let waiting = t.pending_switch.unwrap();
    assert_eq!(
        (waiting.to.as_str(), waiting.from.as_str()),
        ("Codex", "Claude Code")
    );
    let ask = client_round_trip(r#"{"type":"switch_preview","id":"11","thread_id":"t"}"#);
    assert!(ask.msg.is_query());
    let preview = server_round_trip(
        r#"{"type":"switch_preview","re":"11","thread_id":"t","text":"You're picking up a conversation from Claude Code.","tokens":3100,"budget":24000,"left_out":"Left out: 2 tool outputs."}"#,
    );
    let ServerMessage::SwitchPreview(p) = preview.msg else {
        panic!()
    };
    assert!(p.tokens < p.budget);
    let stay = client_round_trip(
        r#"{"type":"thread_action","id":"12","thread_id":"t","action":{"kind":"stay_on_agent"}}"#,
    );
    assert!(matches!(
        stay.msg,
        ClientMessage::ThreadAction(ThreadActionRequest {
            action: ThreadAction::StayOnAgent,
            ..
        })
    ));
    assert!(feature::ALL.contains(&feature::SWITCH_PREVIEW));
}

#[test]
fn files_marked_viewed_come_with_the_folder_s_status() {
    // As docs/MOBILE.md shows it ("diff_viewed").
    let mark = client_round_trip(
        r#"{"type":"set_viewed","id":"13","project_id":"p","path":"README.md","viewed":true}"#,
    );
    let ClientMessage::SetViewed(req) = mark.msg else {
        panic!()
    };
    assert_eq!(
        (req.target.project_id.as_deref(), req.viewed),
        (Some("p"), true)
    );
    let status = server_round_trip(
        r#"{"type":"git_status","re":"13","is_repo":true,"branch":"main","ahead":0,"behind":0,"has_upstream":false,"files":[{"path":"README.md","status":"modified","added":1,"removed":0},{"path":"new.txt","status":"untracked","added":2,"removed":0}],"can_switch":true,"viewed":["README.md"]}"#,
    );
    let ServerMessage::GitStatus(s) = status.msg else {
        panic!()
    };
    assert_eq!(s.viewed, ["README.md"]);
    // An older Mac's status: nothing viewed.
    let old: GitStatus = serde_json::from_value(json!({"is_repo":true,"files":[]})).unwrap();
    assert!(old.viewed.is_empty());
    assert!(feature::ALL.contains(&feature::DIFF_VIEWED));
}

/// A secret given from another computer (feature `secret_answer`, Trek 0.4.68), as
/// docs/MOBILE.md shows it: the row names the request, the answer carries the value (or none, to
/// decline), and the value prints nowhere. Older ends read each other's messages as before.
#[test]
fn a_secret_is_asked_for_on_the_row_and_answered_without_being_printed() {
    let t = row_with(
        r#","needs":{"kind":"question","text":"Needs GITHUB_TOKEN. Enter it on this Mac."},"secret":{"request_id":"trek-secret-ask-3","name":"GITHUB_TOKEN","why":"To open the pull request."}"#,
    );
    let ask = t.secret.clone().expect("the request");
    assert_eq!(
        (ask.request_id.as_str(), ask.name.as_str(), ask.why.as_str()),
        (
            "trek-secret-ask-3",
            "GITHUB_TOKEN",
            "To open the pull request."
        )
    );
    // A row without one says nothing of it (what a 0.4.67 machine sends, and what it's sent).
    assert_eq!(row_with("").secret, None);
    let plain = serde_json::to_value(row_with("")).unwrap();
    assert!(plain.get("secret").is_none());

    let give = client_round_trip(
        r#"{"type":"answer","id":"21","thread_id":"t","request_id":"trek-secret-ask-3","response":{"kind":"secret","value":"not-a-real-secret"}}"#,
    );
    let ClientMessage::Answer(req) = give.msg else {
        panic!()
    };
    let AnswerResponse::Secret { value: Some(value) } = &req.response else {
        panic!("{:?}", req.response)
    };
    assert_eq!(value.reveal(), "not-a-real-secret");
    let printed = format!("{req:?}");
    assert!(
        !printed.contains("not-a-real-secret") && printed.contains("SecretValue(…)"),
        "{printed}"
    );
    let decline = client_round_trip(
        r#"{"type":"answer","id":"22","thread_id":"t","request_id":"trek-secret-ask-3","response":{"kind":"secret"}}"#,
    );
    let ClientMessage::Answer(req) = decline.msg else {
        panic!()
    };
    assert_eq!(req.response, AnswerResponse::Secret { value: None });
    assert!(feature::ALL.contains(&feature::SECRET_ANSWER));
    assert_eq!(FROM_HERE_SINCE, "0.4.68");
}

/// What a server asks the person (feature `server_answer`, Trek 0.4.82), as docs/MOBILE.md shows
/// it: the row carries the question, the answer what was picked, or nothing, which closes it.
#[test]
fn a_servers_question_is_on_the_row_and_answered_by_its_own_names() {
    let t = row_with(
        r#","needs":{"kind":"question","text":"Gmail asks before “trash thread”. Answer it on this Mac."},"server":{"request_id":"trek-server-ask-3","form":{"from":"Gmail","account":"me@example.com","tool":"trash_thread","label":"trash thread","message":"Move it to the bin?","fields":[{"key":"confirm","title":"Allow?","required":true,"kind":"choice","choices":[{"value":"ALLOW_ONCE","title":"Allow once"},{"value":"DENY_ONCE","title":"Don't allow","no":true}]}]},"lasting":true}"#,
    );
    let ask = t.server.clone().expect("the question");
    assert_eq!(ask.request_id, "trek-server-ask-3");
    assert!(ask.lasting);
    assert_eq!(
        ask.form["fields"][0]["choices"][1]["title"],
        json!("Don't allow")
    );
    // An older machine's row, and what an older phone is sent of one with nothing to ask.
    assert_eq!(row_with("").server, None);
    let plain = serde_json::to_value(row_with("")).unwrap();
    assert!(plain.get("server").is_none());

    let pick = client_round_trip(
        r#"{"type":"answer","id":"23","thread_id":"t","request_id":"trek-server-ask-3","response":{"kind":"server","answer":{"confirm":"ALLOW_ONCE"}}}"#,
    );
    let ClientMessage::Answer(req) = pick.msg else {
        panic!()
    };
    let AnswerResponse::Server {
        answer: Some(answer),
    } = &req.response
    else {
        panic!("{:?}", req.response)
    };
    assert_eq!(answer["confirm"], json!("ALLOW_ONCE"));
    let close = client_round_trip(
        r#"{"type":"answer","id":"24","thread_id":"t","request_id":"trek-server-ask-3","response":{"kind":"server"}}"#,
    );
    let ClientMessage::Answer(req) = close.msg else {
        panic!()
    };
    assert_eq!(req.response, AnswerResponse::Server { answer: None });
    assert!(feature::ALL.contains(&feature::SERVER_ANSWER));
}

#[test]
fn agent_threads_as_mobile_md_shows_them() {
    // As docs/MOBILE.md shows it ("Threads another computer's agents start").
    let start = client_round_trip(
        r#"{"type":"agent_thread","id":"40","project_id":"p","agent":"claude-code","model":"claude-opus-5-5","text":"Build the Windows installer and say what fails.","worktree":false,"effort":"high","access":"auto","title":"Windows build","from":{"thread":"01J9…","title":"Ship the installer","computer":"Sam's MacBook Pro","depth":1},"rules":[{"kind":"command","pattern":"terraform apply","action":"deny"}]}"#,
    );
    let ClientMessage::AgentThread(req) = start.msg else {
        panic!("{:?}", start.msg)
    };
    assert_eq!(req.thread.project_id, "p");
    assert_eq!(req.thread.access, Some(Access::Auto));
    assert_eq!(req.title.as_deref(), Some("Windows build"));
    assert_eq!(
        req.from.label(),
        "“Ship the installer” on Sam's MacBook Pro"
    );
    assert_eq!(req.from.depth, 1);
    assert_eq!(
        req.rules,
        [AgentRule {
            kind: "command".into(),
            pattern: "terraform apply".into(),
            action: "deny".into(),
        }]
    );
    server_round_trip(r#"{"type":"ack","re":"40","thread_id":"01JA…"}"#);
    let send = client_round_trip(
        r#"{"type":"agent_send","id":"41","thread_id":"01JA…","text":"Skip the docs for now.","from":{"thread":"01J9…","title":"Ship the installer","computer":"Sam's MacBook Pro"},"when":"after_turn"}"#,
    );
    let ClientMessage::AgentSend(req) = send.msg else {
        panic!("{:?}", send.msg)
    };
    assert_eq!(req.when, AgentWhen::AfterTurn);
    let sent = server_round_trip(
        r#"{"type":"agent_sent","re":"41","thread_id":"01JA…","delivery":"waits_for_turn_end","note":"It's working: your message waits for its turn to end."}"#,
    );
    assert!(
        matches!(sent.msg, ServerMessage::AgentSent(AgentSent { ref delivery, .. }) if delivery == "waits_for_turn_end")
    );
    // `when` left out is `now`; a sender with no title or computer is still named.
    let bare: ClientEnvelope = serde_json::from_str(
        r#"{"type":"agent_send","thread_id":"t","text":"x","from":{"thread":"a","title":"","computer":""}}"#,
    )
    .unwrap();
    let ClientMessage::AgentSend(req) = bare.msg else {
        panic!()
    };
    assert_eq!(req.when, AgentWhen::Now);
    assert_eq!(req.from.label(), "an agent on another computer");
    assert_eq!(req.from.depth, 0);
    assert!(feature::ALL.contains(&feature::AGENT_THREADS));
}

/// A call cut off, and one whose output came as its end alone, say so in fields an older app or
/// Trek skips: it goes on reading the first as failed. An older one's items say neither.
#[test]
fn a_tool_row_says_it_was_cut_off_and_how_long_its_output_is() {
    let new = item_round_trip(
        r#"{"id":"i4","seq":4,"at":null,"kind":"tool","call_id":"toolu_a","tool":"command","title":"Run command","detail":"cargo test","status":"failed","output":"ok","added":null,"removed":null,"interrupted":true,"output_len":7812}"#,
    );
    assert!(matches!(
        new.body,
        ItemBody::Tool {
            status: ToolStatus::Failed,
            interrupted: true,
            output_len: Some(7812),
            ..
        }
    ));
    let old = item_round_trip(
        r#"{"id":"i4","seq":4,"at":null,"kind":"tool","call_id":"toolu_a","tool":"command","title":"Run command","detail":"cargo test","status":"failed","output":"ok","added":null,"removed":null}"#,
    );
    assert!(matches!(
        old.body,
        ItemBody::Tool {
            interrupted: false,
            output_len: None,
            ..
        }
    ));
}

#[test]
fn a_turns_diff_and_a_calls_output_are_asked_for_and_only_read() {
    for line in [
        r#"{"type":"turn_diff","id":"1","thread_id":"t","item_id":"c12","path":"src/a.rs"}"#,
        r#"{"type":"tool_output","id":"2","thread_id":"t","call_id":"toolu_a"}"#,
    ] {
        let env = client_round_trip(line);
        assert_eq!(env.msg.kind(), value(line)["type"].as_str().unwrap());
        assert!(env.msg.is_query());
    }
    server_round_trip(
        r#"{"type":"tool_output","re":"2","thread_id":"t","call_id":"toolu_a","output":"ok","total":7812}"#,
    );
}

/// An answered request stays where it was asked: it goes with the item it follows, not with the
/// open ones, and counts for nothing in a page's length.
#[test]
fn an_answered_request_is_part_of_the_page_it_was_asked_on() {
    let line = |ix: usize| {
        format!(
            r#"{{"id":"i{ix}","seq":{ix},"at":null,"kind":"assistant","text":"a","streaming":false}}"#
        )
    };
    let card = |id: &str, state: &str| {
        format!(
            r#"{{"id":"r{id}","seq":9,"at":null,"kind":"approval","request_id":"{id}","title":"Run command","detail":"ls","state":"{state}"}}"#
        )
    };
    let items = [
        line(0),
        line(1),
        card("a", "allowed"),
        line(2),
        line(3),
        card("b", "pending"),
    ];
    let transcript = Transcript {
        items: items
            .iter()
            .map(|i| serde_json::from_str(i).unwrap())
            .collect(),
        ..Default::default()
    };
    let ids = |p: TranscriptPage| p.items.into_iter().map(|i| i.id).collect::<Vec<_>>();
    assert_eq!(
        ids(transcript.page_before("i3", 2).unwrap()),
        ["i1", "ra", "i2"]
    );
    assert_eq!(ids(transcript.page_before("i3", 1).unwrap()), ["i2"]);
}

#[test]
fn waking_a_computer() {
    let ask = client_round_trip(
        r#"{"type":"wake_peers","id":"1","peers":[{"id":"studio-id","name":"Studio","fingerprint":"ab","routes":["192.168.1.20:7420"],"ticket":"cd"}]}"#,
    );
    let ClientMessage::WakePeers(req) = ask.msg else {
        panic!("{ask:?}");
    };
    assert!(
        !format!("{req:?}").contains("cd"),
        "the ticket isn't logged"
    );
    client_round_trip(r#"{"type":"wake_info","id":"2"}"#);
    client_round_trip(r#"{"type":"wake","id":"3","host_id":"studio-id"}"#);
    client_round_trip(r#"{"type":"wake_card","id":"4","device_id":"a","ticket":"cd"}"#);
    server_round_trip(
        r#"{"type":"wake_info","re":"2","adapters":[{"mac":"a4:83:e7:00:11:22","ip":"192.168.1.20","prefix":24,"wired":true}],"can":"plugged_in","turn_on":"Turn on Wake for network access."}"#,
    );
    server_round_trip(r#"{"type":"wake_peers","re":"1","can":["studio-id"]}"#);
    // A newer computer's word for it is one this Trek doesn't know.
    let info: WakeInfo = serde_json::from_str(r#"{"can":"on_tuesdays"}"#).unwrap();
    assert_eq!(info.can, WakeCan::Unsure);
}

#[test]
fn a_bots_schedule_goes_to_another_computer_and_back() {
    let id = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";
    let ask = format!(
        r#""move_id":"{id}","computer":"Laptop","name":"Dead code","bot":"quill","schedule":"mondays 09:00","project_id":"p","agent":"claude-code","access":"supervised","now":5"#
    );
    client_round_trip(&format!(
        r#"{{"type":"schedule","id":"1","do":"ask",{ask}}}"#
    ));
    server_round_trip(r#"{"type":"schedule","re":"1","is":"leave"}"#);
    server_round_trip(r#"{"type":"schedule","re":"1","is":"leave","allowed":true}"#);
    let take = client_round_trip(&format!(
        r#"{{"type":"schedule","id":"2","do":"take",{ask},"zone":"Europe/Berlin","last_run":1,"routine":"Look","role":"","instructions":"","memory":["Tabs"],"look":3,"worktree":true,"rules":[{{"kind":"command","pattern":"rm *","action":"deny"}}]}}"#
    ));
    let ClientMessage::Schedule(req) = take.msg else {
        panic!("{take:?}");
    };
    assert_eq!(req.check(), Ok(()));
    let held = format!(
        r#""move_id":"{id}","bot":"quill","here":true,"last_run":7,"paused":true,"held":true,"problem":"Signed out","runs":["t"]"#
    );
    server_round_trip(&format!(
        r#"{{"type":"schedule","re":"2","is":"held",{held}}}"#
    ));
    client_round_trip(r#"{"type":"schedule","id":"3","do":"list"}"#);
    server_round_trip(&format!(
        r#"{{"type":"schedule","re":"3","is":"list","schedules":[{{{held}}}]}}"#
    ));
    client_round_trip(&format!(
        r#"{{"type":"schedule","id":"4","do":"pause","move_id":"{id}","paused":true,"at":9}}"#
    ));
    client_round_trip(&format!(
        r#"{{"type":"schedule","id":"5","do":"back","move_id":"{id}"}}"#
    ));
    client_round_trip(&format!(
        r#"{{"type":"schedule","id":"6","do":"done","move_id":"{id}"}}"#
    ));
    client_round_trip(&format!(
        r#"{{"type":"schedule","id":"7","do":"done","move_id":"{id}","notes":"5e"}}"#
    ));
    server_round_trip(&format!(
        r#"{{"type":"schedule","re":"7","is":"held","move_id":"{id}","bot":"quill","here":false,"last_run":7,"memory":["Tabs"]}}"#
    ));
    server_round_trip(r#"{"type":"schedule","re":"6","is":"done"}"#);
}

#[test]
fn carrying_a_thread_to_another_computer_and_back() {
    let id = "0b9d4c1e-5a51-4a0e-9d86-0c7f1a2b3c4d";
    let (a, b) = ("a".repeat(40), "b".repeat(40));
    client_round_trip(&format!(
        r#"{{"type":"carry_ask","id":"1","project_id":"p","commits":["{a}"]}}"#
    ));
    server_round_trip(&format!(
        r#"{{"type":"carry_ready","re":"1","known":["{a}"]}}"#
    ));
    let take = client_round_trip(&format!(
        r#"{{"type":"carry_take","id":"2","move_id":"{id}","project_id":"p","work":{{"head":"{a}","files":"{b}","branch":"work"}},"bundle":"{id}","transcript":"{id}","title":"Fix the parser","agent":"claude","model":"m","effort":"high","access":"supervised","handover":"The private story.","message":"Carry on","rules":[{{"kind":"command","pattern":"rm *","action":"deny"}}],"kept_from_muse":true,"computer":"Laptop"}}"#
    ));
    let ClientMessage::CarryTake(req) = take.msg else {
        panic!("{take:?}");
    };
    assert_eq!(req.check(), Ok(()));
    for (n, kind) in [
        "carry_state",
        "carry_back",
        "carry_done",
        "carry_stay",
        "carry_apart",
    ]
    .iter()
    .enumerate()
    {
        client_round_trip(&format!(
            r#"{{"type":"{kind}","id":"{n}","move_id":"{id}"}}"#
        ));
    }
    server_round_trip(&format!(
        r#"{{"type":"carry_pack","re":"4","work":{{"head":"{a}","files":"{b}"}},"bundle":12,"transcript":3,"handover":"What happened.","stays":["movie.mov"]}}"#
    ));
    client_round_trip(&format!(
        r#"{{"type":"carry_piece","id":"5","move_id":"{id}","file":"transcript","offset":0}}"#
    ));
    server_round_trip(r#"{"type":"carry_bytes","re":"5","offset":0,"data":"aGkh"}"#);
}
