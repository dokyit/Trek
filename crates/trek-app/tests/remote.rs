//! The phone's requests, answered by the workspace as the server hands them over.

mod common;

use common::{Trek, open, run};
use trek_app::workspace::Route;
use trek_core::{HandHolding, RunState};
use trek_remote as tr;

/// Make a request the way the server does and take the reply.
fn ask<T>(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

/// `ask` for requests answered off the main thread (git, Basecamp, usage): waits, in real time.
async fn ask_later<T>(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
    loop {
        cx.run_until_parked();
        if let Ok(answer) = rx.try_recv() {
            return answer;
        }
        assert!(std::time::Instant::now() < deadline, "no answer");
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
}

#[test]
fn tailscale_reach_requires_and_points_at_its_address() {
    let none = trek_app::remote::Addresses {
        lan: Some("192.168.1.2".parse().unwrap()),
        tailscale: None,
        tailnet: None,
    };
    assert_eq!(
        trek_app::remote::remote_endpoint(&none, trek_core::settings::Reach::Tailscale, 7420)
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::AddrNotAvailable
    );
    let addresses = trek_app::remote::Addresses {
        lan: none.lan,
        tailscale: Some("100.64.1.2".parse().unwrap()),
        tailnet: None,
    };
    let (bind, advertise) =
        trek_app::remote::remote_endpoint(&addresses, trek_core::settings::Reach::Tailscale, 7420)
            .unwrap();
    assert_eq!(
        (bind.to_string(), advertise.as_str()),
        ("100.64.1.2:7420".into(), "100.64.1.2:7420")
    );
    // Chosen, the tailnet is all phones are told of: not the Wi-Fi it's on as well.
    assert_eq!(
        trek_app::remote::other_endpoint(&addresses, trek_core::settings::Reach::Tailscale, 7420),
        None
    );
    assert_eq!(
        trek_app::remote::remote_routes(&addresses, trek_core::settings::Reach::Tailscale, 7420)
            .unwrap(),
        ["100.64.1.2:7420"]
    );
}

#[test]
fn on_wifi_the_tailnet_is_a_second_way_in() {
    use trek_app::remote::{Addresses, other_endpoint, remote_routes};
    use trek_core::settings::Reach;
    let lan = Some("192.168.1.2".parse().unwrap());
    let tailscale = Some("100.101.1.2".parse().unwrap());
    // Both up: phones are told both, the Wi-Fi first.
    let both = Addresses {
        lan,
        tailscale,
        tailnet: None,
    };
    assert_eq!(
        other_endpoint(&both, Reach::Wifi, 7420)
            .map(|a| a.to_string())
            .as_deref(),
        Some("100.101.1.2:7420")
    );
    assert_eq!(
        remote_routes(&both, Reach::Wifi, 7420).unwrap(),
        ["192.168.1.2:7420", "100.101.1.2:7420"]
    );
    // One of them: just that one, never the same address twice.
    assert_eq!(
        remote_routes(
            &Addresses {
                lan: None,
                tailscale,
                tailnet: None
            },
            Reach::Wifi,
            7420
        )
        .unwrap(),
        ["100.101.1.2:7420"]
    );
    assert_eq!(
        remote_routes(
            &Addresses {
                lan,
                tailscale: None,
                tailnet: None
            },
            Reach::Wifi,
            7420
        )
        .unwrap(),
        ["192.168.1.2:7420"]
    );
}

#[test]
fn the_tailnet_says_whether_an_iphone_is_in_it() {
    use trek_app::remote::Tailnet;
    let status = |peers: &str| {
        format!(
            r#"{{"Self":{{"UserID":7,"OS":"macOS"}},"User":{{"7":{{"LoginName":"dokyit@"}}}},"Peer":{{{peers}}}}}"#
        )
    };
    let alone = Tailnet::parse(&status("")).unwrap();
    assert_eq!(
        alone,
        Tailnet {
            account: Some("dokyit@".into()),
            phones: 0,
            phones_online: 0,
            peers: vec![],
        }
    );
    let asleep = Tailnet::parse(&status(
        r#""a":{"OS":"iOS","Online":false},"b":{"OS":"linux","Online":true}"#,
    ))
    .unwrap();
    assert_eq!((asleep.phones, asleep.phones_online), (1, 0));
    let on = Tailnet::parse(&status(r#""a":{"OS":"iOS","Online":true}"#)).unwrap();
    assert_eq!((on.phones, on.phones_online), (1, 1));
    assert_eq!(Tailnet::parse("not json"), None);
}

#[test]
fn the_pairing_code_points_at_the_wifi_then_the_tailnet_then_this_mac() {
    use trek_app::remote::{Addresses, remote_endpoint};
    let wifi = |addresses: &Addresses| {
        let (bind, advertise) =
            remote_endpoint(addresses, trek_core::settings::Reach::Wifi, 7420).unwrap();
        assert_eq!(bind.to_string(), advertise);
        advertise
    };
    let lan = Some("192.168.1.2".parse().unwrap());
    let tailscale = Some("100.101.1.2".parse().unwrap());
    assert_eq!(
        wifi(&Addresses {
            lan,
            tailscale,
            tailnet: None
        }),
        "192.168.1.2:7420"
    );
    // Without Wi-Fi, the tailnet address; with neither, only this Mac.
    assert_eq!(
        wifi(&Addresses {
            lan: None,
            tailscale,
            tailnet: None
        }),
        "100.101.1.2:7420"
    );
    assert_eq!(wifi(&Addresses::default()), "127.0.0.1:7420");
}

#[test]
fn tailscale_is_the_tunnel_it_names_not_any_shared_address() {
    use trek_app::remote::Addresses;
    let ifs = |list: &[(&str, &str)]| -> Vec<(String, std::net::Ipv4Addr)> {
        list.iter()
            .map(|(n, ip)| (n.to_string(), ip.parse().unwrap()))
            .collect()
    };
    // Carrier-grade NAT on Wi-Fi (a hotspot) is neither the LAN nor Tailscale.
    let hotspot = ifs(&[("en0", "100.72.3.4")]);
    assert_eq!(
        Addresses::from_interfaces(&hotspot, None),
        Addresses::default()
    );
    // An IPv6-only hotspot leaves the Mac only macOS's own 192.0.0.2: nothing a phone can dial.
    assert_eq!(
        Addresses::from_interfaces(&ifs(&[("en0", "192.0.0.2")]), None),
        Addresses::default()
    );
    // A tunnel in that range is; a VPN's private tunnel address isn't the LAN.
    let tailnet = ifs(&[
        ("utun3", "10.8.0.2"),
        ("en0", "192.168.1.2"),
        ("utun4", "100.101.1.2"),
    ]);
    let found = Addresses::from_interfaces(&tailnet, None);
    assert_eq!(
        (found.lan, found.tailscale),
        (
            Some("192.168.1.2".parse().unwrap()),
            Some("100.101.1.2".parse().unwrap())
        )
    );
    // What Tailscale says wins, when this Mac has that address.
    let two = ifs(&[("utun2", "100.64.0.9"), ("utun4", "100.101.1.2")]);
    assert_eq!(
        Addresses::from_interfaces(&two, Some("100.101.1.2".parse().unwrap())).tailscale,
        Some("100.101.1.2".parse().unwrap())
    );
    assert_eq!(
        Addresses::from_interfaces(&two, Some("100.99.9.9".parse().unwrap())).tailscale,
        Some("100.64.0.9".parse().unwrap())
    );
}

#[test]
fn windows_adapters_are_told_apart_by_their_friendly_names() {
    use trek_app::remote::Addresses;
    let ifs = |list: &[(&str, &str)]| -> Vec<(String, std::net::Ipv4Addr)> {
        list.iter()
            .map(|(n, ip)| (n.to_string(), ip.parse().unwrap()))
            .collect()
    };
    let pc = ifs(&[
        ("Ethernet", "169.254.3.4"),
        ("Wi-Fi", "192.168.1.20"),
        ("Tailscale", "100.101.1.2"),
        ("Local Area Connection* 9", "192.168.137.1"),
    ]);
    let found = Addresses::from_interfaces(&pc, None);
    // The Wi-Fi is the first private address that isn't a tunnel; the adapter's own name makes
    // the tailnet address Tailscale's (case aside), whatever the CLI said or couldn't.
    assert_eq!(
        (found.lan, found.tailscale),
        (
            Some("192.168.1.20".parse().unwrap()),
            Some("100.101.1.2".parse().unwrap())
        )
    );
    assert_eq!(
        Addresses::from_interfaces(&ifs(&[("tailscale0", "100.101.1.2")]), None).tailscale,
        Some("100.101.1.2".parse().unwrap())
    );
    // Tailscale's adapter is never taken for the LAN, even with a private address on it, and a
    // 100.x on the Wi-Fi (a hotspot's carrier-grade NAT) is not a tailnet.
    let tunnel_only = ifs(&[("Tailscale", "192.168.99.1")]);
    assert_eq!(
        Addresses::from_interfaces(&tunnel_only, None),
        Addresses::default()
    );
    assert_eq!(
        Addresses::from_interfaces(&ifs(&[("Wi-Fi", "100.72.3.4")]), None),
        Addresses::default()
    );
    // A localised name whose ninth byte falls inside a character doesn't trip the prefix check.
    assert_eq!(
        Addresses::from_interfaces(&ifs(&[("Локальная сеть", "192.168.1.30")]), None).lan,
        Some("192.168.1.30".parse().unwrap())
    );
}

#[test]
fn the_default_route_wins_over_a_virtual_machine_adapter() {
    use trek_app::remote::Addresses;
    let ifs = |list: &[(&str, &str)]| -> Vec<(String, std::net::Ipv4Addr)> {
        list.iter()
            .map(|(n, ip)| (n.to_string(), ip.parse().unwrap()))
            .collect()
    };
    // if_addrs does not consistently expose Windows' friendly adapter name. Even when the
    // host-only adapter is simply called Ethernet and enumerated first, the address Windows uses
    // for its default route is the one another computer on the LAN can reach.
    let pc = ifs(&[("Ethernet", "192.168.56.1"), ("Wi-Fi", "192.168.1.20")]);
    let found =
        Addresses::from_interfaces_preferring(&pc, None, Some("192.168.1.20".parse().unwrap()));
    assert_eq!(found.lan, Some("192.168.1.20".parse().unwrap()));

    // Friendly names are useful when the operating system does expose them, even without a
    // usable default route. The full snapshot stays intact so Tailscale can still be found.
    let named = ifs(&[
        ("VirtualBox Host-Only Ethernet Adapter", "192.168.56.1"),
        ("Wi-Fi", "192.168.1.20"),
        ("Tailscale", "100.101.1.2"),
    ]);
    let found = Addresses::from_interfaces_preferring(&named, None, None);
    assert_eq!(
        (found.lan, found.tailscale),
        (
            Some("192.168.1.20".parse().unwrap()),
            Some("100.101.1.2".parse().unwrap())
        )
    );

    // A full-tunnel VPN's default route is not mistaken for the LAN; the physical adapter stays
    // the advertised route.
    for tunnel in [
        "utun4",
        "OpenVPN Data Channel Offload",
        "wg0",
        "WireGuard Tunnel",
    ] {
        let vpn = ifs(&[(tunnel, "10.8.0.2"), ("Wi-Fi", "192.168.1.20")]);
        let found =
            Addresses::from_interfaces_preferring(&vpn, None, Some("10.8.0.2".parse().unwrap()));
        assert_eq!(found.lan, Some("192.168.1.20".parse().unwrap()), "{tunnel}");
    }
}

#[test]
fn tailscales_answer_is_the_first_address_it_prints() {
    use trek_app::remote::first_ipv4;
    assert_eq!(
        first_ipv4("100.101.1.2\r\n"),
        Some("100.101.1.2".parse().unwrap())
    );
    assert_eq!(
        first_ipv4("\n  100.64.0.7 \n100.64.0.8\n"),
        Some("100.64.0.7".parse().unwrap())
    );
    // The CLI says why it can't, on stdout or stderr, when it's stopped or logged out.
    assert_eq!(first_ipv4("Tailscale is stopped.\n"), None);
    assert_eq!(first_ipv4("fd7a:115c:a1e0::1\n"), None);
    assert_eq!(first_ipv4(""), None);
}

fn send(id: &str, text: &str) -> impl FnOnce(tr::Reply<Option<tr::Open>>) -> tr::HostRequest {
    let req = tr::SendRequest {
        thread_id: id.to_string(),
        text: text.to_string(),
        mode: None,
        images: vec![],
        consult: None,
        files: vec![],
        shows_steers: false,
    };
    move |reply| tr::HostRequest::Send { req, reply }
}

/// A notice kept in a thread, and as a paired Trek gets it, reads in the language Trek is in then;
/// its English is what's saved beside it, for phones and earlier builds.
#[test]
fn a_notice_reads_in_the_language_of_whoever_shows_it() {
    use trek_core::store::Item;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        ask(&trek, cx, send(&id, "/permissions auto")).unwrap();
        let english =
            "Hand-holding set to **Auto**. Works on its own. Checks with you before risky actions.";
        let stored = trek.read(cx, |ws, _| ws.store.items(&id).unwrap());
        let Some(Item::Notice { text: kept }) = stored.last() else {
            panic!("{stored:?}");
        };
        let sent = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        let sent = serde_json::to_string(sent.items.last().unwrap()).unwrap();
        let sent: tr::Item = serde_json::from_str(&sent).unwrap();
        let tr::ItemBody::Notice { text: sent, .. } = sent.body else {
            panic!("{sent:?}");
        };
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("it"));
        for text in [kept, &sent] {
            assert_eq!(*text, english);
            assert_eq!(
                text.shown(),
                "Livello di autonomia impostato su **Automatico**. Lavora da solo. Ti chiede conferma prima delle azioni rischiose."
            );
        }
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
    });
}

/// The last notice in `id`: how Trek answered one of its own commands.
fn last_notice(trek: &common::Trek, cx: &gpui_kit::TestAppContext, id: &str) -> String {
    trek.items(cx, id)
        .into_iter()
        .rev()
        .find_map(|i| {
            if let trek_core::store::Item::Notice { text } = i {
                Some(text.into())
            } else {
                None
            }
        })
        .unwrap_or_default()
}

#[test]
fn a_phone_reads_sends_and_answers() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;

        let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        let row = snapshot
            .threads
            .iter()
            .find(|t| t.id == id)
            .expect("listed");
        assert_eq!(row.section, tr::Section::Inbox);
        assert!(
            snapshot
                .agents
                .iter()
                .any(|a| a.key == common::mock().key()),
            "the mock agent can start threads"
        );

        // Full access stays locked, asked for from the phone like anywhere else.
        let before = trek.read(cx, |ws, _| ws.thread(&id).unwrap().hand_holding);
        ask(&trek, cx, send(&id, "/permissions full")).unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().hand_holding),
            before
        );
        assert_ne!(before, HandHolding::FullAccess);
        assert!(
            last_notice(&trek, cx, &id).contains("Full access is off"),
            "{}",
            last_notice(&trek, cx, &id)
        );

        // A follow-up that makes the agent ask first; the phone answers it, once.
        ask(&trek, cx, |reply| tr::HostRequest::Send {
            req: tr::SendRequest {
                thread_id: id.clone(),
                text: "ask permission first".into(),
                mode: None,
                images: vec![],
                consult: None,
                files: vec![],
                shows_steers: false,
            },
            reply,
        })
        .unwrap();
        trek.wait_needs_you(cx, &id).await;
        let request_id = trek.read(cx, |ws, _| ws.live[&id].permissions[0].request_id.clone());
        let allow = |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: request_id.clone(),
                response: tr::AnswerResponse::Approval {
                    decision: tr::Decision::Allow,
                    read: false,
                },
            },
            reply,
        };
        ask(&trek, cx, allow).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let again = ask(&trek, cx, |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: request_id.clone(),
                response: tr::AnswerResponse::Approval {
                    decision: tr::Decision::Deny,
                    read: false,
                },
            },
            reply,
        });
        assert_eq!(
            again.unwrap_err().code,
            tr::ErrorCode::Conflict,
            "answered already"
        );
    });
}

#[test]
fn a_thread_started_on_the_phone_leaves_the_mac_where_it_was() {
    run(async |cx| {
        let trek = open(cx);
        let project_id = trek.read(cx, |ws, _| {
            ws.projects
                .iter()
                .find(|p| p.path == trek.project)
                .unwrap()
                .id
                .clone()
        });
        let route = trek.read(cx, |ws, _| ws.route.clone());
        let became = trek.read(cx, |ws, _| ws.draft_became.clone());
        let (reply, mut rx) = tokio::sync::oneshot::channel();
        // Looked at before anything else runs: the terminal dock hears the workspace change and
        // would take `draft_became` (the Mac's draft didn't become the thread, or the dock would
        // hand it the draft's shells).
        let during = trek.update(cx, |ws, cx| {
            ws.remote_request(
                tr::HostRequest::NewThread {
                    req: tr::NewThreadRequest {
                        project_id,
                        agent: common::mock().key(),
                        model: None,
                        text: "from the phone".into(),
                        worktree: false,
                        effort: Some("low".into()),
                        access: None,
                        plan: false,
                        fast: false,
                        images: vec![],
                        files: vec![],
                        study: None,
                    },
                    reply,
                },
                cx,
            );
            ws.draft_became.clone()
        });
        assert_eq!(during, became, "the Mac's draft didn't become the thread");
        cx.run_until_parked();
        let id = rx.try_recv().expect("answered").unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            route,
            "the Mac's screen didn't move"
        );
        assert!(
            trek.read(cx, |ws, _| !ws.tabs.contains(&id)),
            "nor did a tab open for it"
        );
        assert!(trek.items(cx, &id).iter().any(
            |i| matches!(i, trek_core::store::Item::User { text, .. } if text == "from the phone")
        ));
        let _ = Route::Basecamp;
    });
}

#[test]
fn a_phone_changes_a_thread_s_settings_but_not_past_what_the_mac_allows() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let set = |req: tr::PrefsRequest| move |reply| tr::HostRequest::SetPrefs { req, reply };
        ask(
            &trek,
            cx,
            set(tr::PrefsRequest {
                thread_id: id.clone(),
                effort: Some("low".into()),
                access: Some(tr::Access::Supervised),
                plan: Some(true),
                ..Default::default()
            }),
        )
        .unwrap();
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned().unwrap());
        assert_eq!(
            (t.effort, t.hand_holding),
            (trek_core::Effort::Low, HandHolding::Supervised)
        );
        let row = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply })
            .unwrap()
            .threads
            .into_iter()
            .find(|r| r.id == id)
            .unwrap();
        assert_eq!(
            (row.effort.as_deref(), row.access, row.plan),
            (Some("low"), Some(tr::Access::Supervised), true),
            "the row says so"
        );

        // Full access stays locked until the Mac unlocks it.
        let refused = ask(
            &trek,
            cx,
            set(tr::PrefsRequest {
                thread_id: id.clone(),
                access: Some(tr::Access::FullAccess),
                ..Default::default()
            }),
        );
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::BadRequest);
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().hand_holding),
            HandHolding::Supervised
        );
        assert!(
            !ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply })
                .unwrap()
                .full_access
        );
        trek.update(cx, |ws, _| {
            ws.settings.permissions.full_access_unlocked = true
        });
        ask(
            &trek,
            cx,
            set(tr::PrefsRequest {
                thread_id: id.clone(),
                access: Some(tr::Access::FullAccess),
                ..Default::default()
            }),
        )
        .unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().hand_holding),
            HandHolding::FullAccess
        );
        let bad = ask(
            &trek,
            cx,
            set(tr::PrefsRequest {
                thread_id: id.clone(),
                effort: Some("ludicrous".into()),
                ..Default::default()
            }),
        );
        assert_eq!(bad.unwrap_err().code, tr::ErrorCode::BadRequest);
    });
}

/// With "Last selected", what's picked on a phone for one of this computer's threads is what new
/// threads start with too. A thread started there says nothing: it names what it runs on whether
/// that was picked or not.
#[test]
fn a_pick_on_a_phone_is_what_was_last_selected() {
    use trek_core::Effort;
    run(async |cx| {
        let trek = common::open_with(cx, |s| s.general.last_selected = true);
        let id = trek.quiet_thread(cx);
        let defaults = |cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| {
                let g = &ws.settings.general;
                (
                    g.default_agent.clone(),
                    g.default_model.clone(),
                    g.default_effort,
                )
            })
        };
        let (mock, relay) = (
            common::mock().key(),
            trek_core::AgentId::Direct(trek_core::catalog::MOCK_RELAY_PROVIDER.into()).key(),
        );
        let (_, _, effort) = defaults(cx);
        let start = |agent: &str, model: Option<&str>, effort: Option<&str>| {
            let req = tr::NewThreadRequest {
                project_id: String::new(),
                agent: agent.into(),
                model: model.map(str::to_string),
                text: "hello".into(),
                worktree: false,
                effort: effort.map(str::to_string),
                access: None,
                plan: false,
                fast: false,
                images: vec![],
                files: vec![],
                study: None,
            };
            move |reply| tr::HostRequest::NewThread { req, reply }
        };
        ask(&trek, cx, start(&relay, Some("relay-swift"), Some("low"))).unwrap();
        assert_eq!(defaults(cx), (mock.clone(), None, effort));

        let set = |req: tr::PrefsRequest| move |reply| tr::HostRequest::SetPrefs { req, reply };
        let low = tr::PrefsRequest {
            thread_id: id.clone(),
            effort: Some("low".into()),
            hold: true,
            ..Default::default()
        };
        ask(&trek, cx, set(low)).unwrap();
        assert_eq!(defaults(cx), (mock, None, Effort::Low), "the effort alone");
        let moved = tr::PrefsRequest {
            thread_id: id,
            agent: Some(relay.clone()),
            hold: true,
            ..Default::default()
        };
        ask(&trek, cx, set(moved)).unwrap();
        let (agent, model, _) = defaults(cx);
        assert_eq!(
            (agent, model.as_deref()),
            (relay.clone(), Some("relay-swift"))
        );

        // A phone that knows of no switch waiting picks for the thread as it is.
        let said = trek.send(cx, "hello");
        trek.wait_done(cx, &said, RunState::Idle).await;
        let other = match trek.read(cx, |ws, _| ws.thread(&said).unwrap().agent.key()) {
            a if a == relay => common::mock().key(),
            _ => relay,
        };
        let waiting = tr::PrefsRequest {
            thread_id: said.clone(),
            agent: Some(other),
            hold: true,
            ..Default::default()
        };
        ask(&trek, cx, set(waiting)).unwrap();
        assert!(trek.read(cx, |ws, _| ws.pending_switch(&said).is_some()));
        let (.., before) = defaults(cx);
        assert_ne!(before, Effort::High);
        let high = tr::PrefsRequest {
            thread_id: said,
            effort: Some("high".into()),
            ..Default::default()
        };
        ask(&trek, cx, set(high)).unwrap();
        assert_eq!(defaults(cx).2, Effort::High);
    });
}

#[test]
fn a_phone_pins_settles_renames_and_sends_photos() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let act = |action: tr::ThreadAction| {
            let id = id.clone();
            move |reply| tr::HostRequest::ThreadAction {
                req: tr::ThreadActionRequest {
                    thread_id: id,
                    action,
                },
                reply,
            }
        };
        ask(&trek, cx, act(tr::ThreadAction::Pin)).unwrap();
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().pinned_at.is_some()));
        ask(&trek, cx, act(tr::ThreadAction::Pin)).unwrap();
        assert!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().pinned_at.is_some()),
            "pinning twice keeps it pinned"
        );
        ask(
            &trek,
            cx,
            act(tr::ThreadAction::Rename {
                title: "From the phone".into(),
            }),
        )
        .unwrap();
        ask(&trek, cx, act(tr::ThreadAction::Settle)).unwrap();
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned().unwrap());
        assert_eq!(t.title, "From the phone");
        assert!(t.settled_at.is_some());

        // A photo: a 1×1 PNG, base64.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==";
        let image = tr::ImageUpload {
            mime: "image/png".into(),
            data: png.into(),
        };
        ask(&trek, cx, |reply| tr::HostRequest::Send {
            req: tr::SendRequest {
                thread_id: id.clone(),
                text: "look at this".into(),
                mode: None,
                images: vec![image],
                consult: None,
                files: vec![],
                shows_steers: false,
            },
            reply,
        })
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let sent = trek.items(cx, &id).into_iter().rev().find_map(|i| match i {
            trek_core::store::Item::User { text, images, .. } if text == "look at this" => {
                Some(images)
            }
            _ => None,
        });
        let images = sent.expect("the message");
        assert_eq!(images.len(), 1);
        assert!(
            std::path::Path::new(&images[0]).exists() && images[0].ends_with(".png"),
            "{images:?}"
        );
        // Two photos sent in the same second are kept apart.
        for text in ["photo one", "photo two"] {
            let image = tr::ImageUpload {
                mime: "image/png".into(),
                data: png.into(),
            };
            ask(&trek, cx, |reply| tr::HostRequest::Send {
                req: tr::SendRequest {
                    thread_id: id.clone(),
                    text: text.into(),
                    mode: None,
                    images: vec![image],
                    consult: None,
                    files: vec![],
                    shows_steers: false,
                },
                reply,
            })
            .unwrap();
        }
        trek.wait_done(cx, &id, RunState::Idle).await;
        let kept: Vec<String> = trek
            .items(cx, &id)
            .into_iter()
            .filter_map(|i| match i {
                trek_core::store::Item::User { text, images, .. } if text.starts_with("photo ") => {
                    images.into_iter().next()
                }
                _ => None,
            })
            .collect();
        assert_eq!(kept.len(), 2, "{kept:?}");
        assert_ne!(kept[0], kept[1], "one photo replaced the other");
        // Not a photo: refused.
        let junk = tr::ImageUpload {
            mime: "image/png".into(),
            data: "aGVsbG8=".into(),
        };
        let refused = ask(&trek, cx, |reply| tr::HostRequest::Send {
            req: tr::SendRequest {
                thread_id: id.clone(),
                text: "x".into(),
                mode: None,
                images: vec![junk],
                consult: None,
                files: vec![],
                shows_steers: false,
            },
            reply,
        });
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::BadRequest);
    });
}

#[test]
fn a_photo_that_cannot_be_kept_leaves_the_macs_follow_up_setting_alone() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let mac = trek.read(cx, |ws, _| ws.settings.general.follow_up);
        let (other, mode) = match mac {
            trek_core::settings::FollowUp::Queue => {
                (trek_core::settings::FollowUp::Steer, tr::SendMode::Steer)
            }
            trek_core::settings::FollowUp::Steer => {
                (trek_core::settings::FollowUp::Queue, tr::SendMode::Queue)
            }
        };
        assert_ne!(mac, other);
        let junk = tr::ImageUpload {
            mime: "image/png".into(),
            data: "aGVsbG8=".into(),
        };
        let refused = ask(&trek, cx, |reply| tr::HostRequest::Send {
            req: tr::SendRequest {
                thread_id: id.clone(),
                text: "x".into(),
                mode: Some(mode),
                images: vec![junk],
                consult: None,
                files: vec![],
                shows_steers: false,
            },
            reply,
        });
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::BadRequest);
        assert_eq!(trek.read(cx, |ws, _| ws.settings.general.follow_up), mac);
    });
}

#[test]
fn trek_s_own_commands_run_from_the_phone_but_full_access_waits_for_the_mac() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let route = trek.read(cx, |ws, _| ws.route.clone());

        // Answered in the thread, as typed on the Mac.
        ask(&trek, cx, send(&id, "/permissions auto")).unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().hand_holding),
            HandHolding::Auto
        );
        ask(&trek, cx, send(&id, "/model")).unwrap();
        assert!(
            last_notice(&trek, cx, &id).contains("Mock"),
            "{}",
            last_notice(&trek, cx, &id)
        );
        // Every way of asking for Full access needs the Mac's unlock.
        for ask_for in ["/permissions full", "/access full", "/mode yolo"] {
            ask(&trek, cx, send(&id, ask_for)).unwrap();
            assert_eq!(
                trek.read(cx, |ws, _| ws.thread(&id).unwrap().hand_holding),
                HandHolding::Auto,
                "{ask_for}"
            );
        }
        trek.update(cx, |ws, _| {
            ws.settings.permissions.full_access_unlocked = true
        });
        ask(&trek, cx, send(&id, "/permissions full")).unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().hand_holding),
            HandHolding::FullAccess
        );

        // `/new` opens the phone's sheet, in the thread's project; the Mac stays where it was.
        let project_id = trek.read(cx, |ws, _| ws.thread(&id).unwrap().project_id.clone());
        let open = ask(&trek, cx, send(&id, "/new")).unwrap();
        assert_eq!(open, Some(tr::Open::NewThread { project_id }));
        assert_eq!(
            trek.read(cx, |ws, _| ws.route.clone()),
            route,
            "the Mac's screen didn't move"
        );

        // `/restate` sends the message asking for a restatement, as the composer does.
        ask(&trek, cx, send(&id, "/restate fix the login page")).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let asked = trek
            .items(cx, &id)
            .into_iter()
            .rev()
            .find_map(|i| {
                if let trek_core::store::Item::User { text, .. } = i {
                    Some(text)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(
            asked,
            trek_core::restate::with_restate("fix the login page")
        );
        // A consultant the Mac doesn't have is refused with why.
        let refused = ask(&trek, cx, send(&id, "/consult nosuchmodel: hi")).unwrap_err();
        assert_eq!(
            refused.code,
            tr::ErrorCode::BadRequest,
            "{}",
            refused.message
        );

        // A thread can't start with a command about one under way.
        let project_id = trek.read(cx, |ws, _| {
            ws.projects
                .iter()
                .find(|p| p.path == trek.project)
                .unwrap()
                .id
                .clone()
        });
        let refused = ask(&trek, cx, |reply| tr::HostRequest::NewThread {
            req: tr::NewThreadRequest {
                project_id,
                agent: common::mock().key(),
                model: None,
                text: "/usage".into(),
                worktree: false,
                effort: None,
                access: None,
                plan: false,
                fast: false,
                images: vec![],
                files: vec![],
                study: None,
            },
            reply,
        });
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::BadRequest);

        // The `/` picker's list: Trek's own first, marked so.
        let commands = ask(&trek, cx, |reply| tr::HostRequest::Commands {
            thread_id: id.clone(),
            reply,
        })
        .unwrap();
        let full = commands
            .iter()
            .find(|c| c.name == "permissions full")
            .expect("listed");
        assert!(full.trek && full.kind == tr::CommandKind::Command);
        assert_eq!(commands[0].name, "new");
    });
}

#[test]
fn rows_carry_the_thread_s_details_and_switching_agent_picks_its_default_model() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let row = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            ask(trek, cx, |reply| tr::HostRequest::Snapshot { reply })
                .unwrap()
                .threads
                .into_iter()
                .find(|r| r.id == id)
                .unwrap()
        };
        let r = row(&trek, cx);
        assert_eq!(r.effort_label.as_deref(), Some("Medium"));
        assert!(r.model_label.is_some(), "the default model is named too");
        assert_eq!(r.agent.key, common::mock().key());

        // What its session reported shows: the context ring and the cost line.
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.context = Some((50_000, 200_000));
        });
        let r = row(&trek, cx);
        assert_eq!(
            r.context,
            Some(tr::ContextUse {
                used: 50_000,
                window: 200_000,
                percent: 25
            })
        );

        // Another agent: its default model, and an effort it takes.
        let relay = trek_core::AgentId::Direct(trek_core::catalog::MOCK_RELAY_PROVIDER.into());
        ask(&trek, cx, |reply| tr::HostRequest::SetPrefs {
            req: tr::PrefsRequest {
                thread_id: id.clone(),
                agent: Some(relay.key()),
                ..Default::default()
            },
            reply,
        })
        .unwrap();
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned().unwrap());
        let models = trek.read(cx, |ws, _| ws.models_for(&relay));
        assert_eq!(t.agent, relay);
        assert_eq!(
            t.model,
            trek_app::composer::default_model(&models).map(|m| m.id.clone())
        );
        let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        let offered = snapshot
            .agents
            .iter()
            .find(|a| a.key == relay.key())
            .expect("offered");
        assert_eq!(
            offered.default_model, t.model,
            "the phone's model list starts where the Mac's does"
        );
        let r = snapshot.threads.into_iter().find(|r| r.id == id).unwrap();
        assert_eq!(r.agent.key, relay.key());
        // Logos are the Mac's own keys.
        assert_eq!(
            trek_app::remote::agent_ref(&trek_core::AgentId::ClaudeCode)
                .logo
                .as_deref(),
            Some("claude-code")
        );
        assert_eq!(
            trek_app::remote::agent_ref(&trek_core::AgentId::Acp("kimi".into()))
                .logo
                .as_deref(),
            Some("kimi")
        );
    });
}

#[test]
fn a_turn_s_changed_files_follow_its_end() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let end = trek.item_ix(cx, &id, |i| {
            matches!(i, trek_core::store::Item::TurnEnd { .. })
        });
        let file = tr::ChangedFile {
            path: "src/a.rs".into(),
            status: tr::FileStatus::Modified,
            from: None,
            added: 3,
            removed: 1,
            binary: false,
        };
        trek_app::remote::tests::TURN_FILES.with(|f| {
            f.borrow_mut().insert(
                (id.clone(), end),
                vec![
                    file.clone(),
                    tr::ChangedFile {
                        path: "b.png".into(),
                        status: tr::FileStatus::Added,
                        binary: true,
                        added: 0,
                        removed: 0,
                        from: None,
                    },
                ],
            )
        });
        let transcript = ask_later(&trek, cx, |reply| tr::HostRequest::Transcript {
            thread_id: id.clone(),
            after_seq: None,
            limit: None,
            reply,
        })
        .await
        .unwrap();
        let at = transcript
            .items
            .iter()
            .position(|i| i.id == format!("i{end}"))
            .expect("the turn end");
        let changes = &transcript.items[at + 1];
        assert_eq!(changes.id, format!("c{end}"));
        let tr::ItemBody::Changes {
            files,
            added,
            removed,
        } = &changes.body
        else {
            panic!("{:?}", changes.body)
        };
        assert_eq!(
            (files[0].clone(), files.len(), *added, *removed),
            (file, 2, 3, 1)
        );
        assert!(changes.seq > transcript.items[at].seq);
    });
}

#[test]
fn a_turn_s_changed_files_reach_the_phone_once_a_late_checkpoint_is_in() {
    run(async |cx| {
        let trek = open(cx);
        common::make_repo(&trek, cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.wait(cx, "the git work", |ws| ws.live[&id].git_jobs_idle())
            .await;
        // The checkpoint the turn starts from is heard of only after it ends.
        let hold = trek.update(cx, |ws, _| {
            ws.start_test_remote();
            ws.live.get_mut(&id).unwrap().hold_git()
        });
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:write".into(), vec![], cx)
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        let first = ask_later(&trek, cx, transcript_req(&id, None, None))
            .await
            .unwrap();
        let changes = |t: &tr::Transcript| {
            t.items.iter().find_map(|i| match &i.body {
                tr::ItemBody::Changes { files, .. } => Some(files.clone()),
                _ => None,
            })
        };
        assert_eq!(changes(&first), None, "not counted yet");

        drop(hold);
        trek.wait_until(cx, "the turn's files on the phone", |trek, cx| {
            trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
            let since = ask(trek, cx, transcript_req(&id, Some(first.seq), None)).unwrap();
            changes(&since).is_some_and(|f| {
                f.len() == 1 && f[0].path == "NOTES.md" && f[0].status == tr::FileStatus::Added
            })
        })
        .await;
    });
}

#[test]
fn notes_from_the_phone_are_the_mac_s_notes() {
    run(async |cx| {
        let trek = open(cx);
        let note = ask(&trek, cx, |reply| tr::HostRequest::CreateNote {
            body: "Groceries\n- milk".into(),
            reply,
        })
        .unwrap();
        assert_eq!(note.title, "Groceries");
        let dir = trek_core::notes::notes_dir();
        assert!(
            dir.join(format!("{}.md", note.id)).exists(),
            "a markdown file in the notes folder"
        );
        assert_eq!(
            trek.read(cx, |ws, _| ws.notes_epoch),
            1,
            "the Notes screen reads them again"
        );
        let list = ask(&trek, cx, |reply| tr::HostRequest::Notes { reply }).unwrap();
        assert_eq!(
            list.iter()
                .map(|n| (n.title.as_str(), n.preview.as_str()))
                .collect::<Vec<_>>(),
            [("Groceries", "milk")]
        );

        let saved = ask(&trek, cx, |reply| tr::HostRequest::SaveNote {
            req: tr::SaveNoteRequest {
                note_id: note.id.clone(),
                body: "Groceries\n- milk\n- bread".into(),
                modified: Some(note.modified),
            },
            reply,
        })
        .unwrap();
        assert!(saved.body.ends_with("bread"));
        // Changed on the Mac since the phone read it: refused, and nothing written.
        std::thread::sleep(std::time::Duration::from_millis(5));
        std::fs::write(dir.join(format!("{}.md", note.id)), "Groceries\n- eggs").unwrap();
        let stale = ask(&trek, cx, |reply| tr::HostRequest::SaveNote {
            req: tr::SaveNoteRequest {
                note_id: note.id.clone(),
                body: "Groceries".into(),
                modified: Some(saved.modified),
            },
            reply,
        });
        assert_eq!(stale.unwrap_err().code, tr::ErrorCode::Conflict);
        assert_eq!(
            ask(&trek, cx, |reply| tr::HostRequest::Note {
                note_id: note.id.clone(),
                reply
            })
            .unwrap()
            .body,
            "Groceries\n- eggs"
        );
        // An id is never a path.
        let sneaky = ask(&trek, cx, |reply| tr::HostRequest::Note {
            note_id: "../settings".into(),
            reply,
        });
        assert_eq!(sneaky.unwrap_err().code, tr::ErrorCode::NotFound);

        ask(&trek, cx, |reply| tr::HostRequest::DeleteNote {
            note_id: note.id.clone(),
            reply,
        })
        .unwrap();
        assert!(
            dir.join("Deleted").join(format!("{}.md", note.id)).exists(),
            "kept in Deleted, as on the Mac"
        );
        assert!(
            ask(&trek, cx, |reply| tr::HostRequest::Notes { reply })
                .unwrap()
                .is_empty()
        );
    });
}

#[test]
fn a_phone_changes_only_the_settings_it_may() {
    run(async |cx| {
        let trek = open(cx);
        let s = ask(&trek, cx, |reply| tr::HostRequest::Settings { reply }).unwrap();
        assert_eq!(
            (s.default_agent.as_str(), s.default_access, s.full_access),
            (common::mock().key().as_str(), tr::Access::Supervised, false)
        );
        let set = |change: tr::SettingsChange| {
            move |reply| tr::HostRequest::SetSettings { change, reply }
        };
        trek.update(cx, |ws, _| ws.settings.general.last_selected = true);
        let s = ask(
            &trek,
            cx,
            set(tr::SettingsChange {
                default_effort: Some("low".into()),
                default_access: Some(tr::Access::Auto),
                follow_up: Some(tr::SendMode::Queue),
                notifications: Some(tr::NotifyMode::Banner),
                push: Some(true),
                push_when: Some(tr::PushWhen::Always),
                auto_settle_days: Some(7),
                theme: Some(tr::Theme::Paper),
                resume_interrupted: Some(true),
                continue_on_other_account: Some(true),
                ..Default::default()
            }),
        )
        .unwrap();
        assert_eq!(
            (s.resume_interrupted, s.continue_on_other_account),
            (Some(true), Some(true))
        );
        assert!(
            s.push.enabled && s.push.topic.starts_with("trek-"),
            "turning push on makes a topic"
        );
        assert_eq!(
            s.push.subscribe_url,
            Some(format!("ntfy://ntfy.sh/{}", s.push.topic))
        );
        let mac = trek.read(cx, |ws, _| ws.settings.clone());
        assert!(
            !mac.general.last_selected,
            "a default set there no longer follows the composer"
        );
        assert_eq!(
            (
                mac.general.default_effort,
                mac.general.hand_holding,
                mac.general.follow_up
            ),
            (
                trek_core::Effort::Low,
                HandHolding::Auto,
                trek_core::settings::FollowUp::Queue
            )
        );
        assert_eq!(
            (mac.inbox.auto_settle_days, mac.appearance.theme),
            (7, trek_core::settings::ThemeChoice::Paper)
        );
        assert!(mac.general.resume_interrupted && mac.general.continue_on_other_account);
        assert_eq!(
            trek.read(cx, |ws, _| ws.draft_prefs.hand_holding),
            HandHolding::Auto,
            "new threads start with it"
        );

        // Full access as the default needs the Mac's unlock; nothing else changes with a refusal.
        let refused = ask(
            &trek,
            cx,
            set(tr::SettingsChange {
                default_access: Some(tr::Access::FullAccess),
                auto_settle_days: Some(1),
                ..Default::default()
            }),
        );
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::BadRequest);
        assert_eq!(
            trek.read(cx, |ws, _| (
                ws.settings.general.hand_holding,
                ws.settings.inbox.auto_settle_days
            )),
            (HandHolding::Auto, 7)
        );
        let bad = ask(
            &trek,
            cx,
            set(tr::SettingsChange {
                push_server: Some("javascript:alert(1)".into()),
                ..Default::default()
            }),
        );
        assert_eq!(bad.unwrap_err().code, tr::ErrorCode::BadRequest);
        // Only https: what goes to ntfy says what the agents are doing.
        for plain in [
            "http://ntfy.example.com",
            "https://",
            "ftp://ntfy.example.com",
            "https://ntfy.example.com/a b",
        ] {
            let refused = ask(
                &trek,
                cx,
                set(tr::SettingsChange {
                    push_server: Some(plain.into()),
                    ..Default::default()
                }),
            )
            .unwrap_err();
            assert_eq!(refused.code, tr::ErrorCode::BadRequest, "{plain}");
            assert!(refused.message.contains("https://"), "{}", refused.message);
        }
        assert_eq!(
            trek.read(cx, |ws, _| ws.settings.mobile.push_server.clone()),
            trek_core::settings::Settings::default().mobile.push_server
        );
        let own = ask(
            &trek,
            cx,
            set(tr::SettingsChange {
                push_server: Some("HTTPS://ntfy.example.com/".into()),
                ..Default::default()
            }),
        )
        .unwrap();
        assert_eq!(own.push.server, "HTTPS://ntfy.example.com");
        let unknown = ask(
            &trek,
            cx,
            set(tr::SettingsChange {
                default_agent: Some("acp:nobody".into()),
                ..Default::default()
            }),
        );
        assert_eq!(unknown.unwrap_err().code, tr::ErrorCode::NotFound);
        let topic = trek.read(cx, |ws, _| ws.settings.mobile.push_topic.clone());
        let fresh = ask(
            &trek,
            cx,
            set(tr::SettingsChange {
                new_push_topic: true,
                ..Default::default()
            }),
        )
        .unwrap();
        assert_ne!(fresh.push.topic, topic);
        // A test notification needs notifications on (with them on it goes out to ntfy).
        let off = ask(
            &trek,
            cx,
            set(tr::SettingsChange {
                push: Some(false),
                push_test: true,
                ..Default::default()
            }),
        );
        assert_eq!(off.unwrap_err().code, tr::ErrorCode::BadRequest);
        assert!(
            trek.read(cx, |ws, _| ws.settings.mobile.push),
            "a failed test changes nothing"
        );
        // What a phone can't touch, it can't even say: the change has no field for it.
        assert!(!trek.read(cx, |ws, _| ws.settings.permissions.full_access_unlocked));
    });
}

#[test]
fn a_follow_up_sent_on_the_mac_reaches_a_phone_that_follows_the_thread() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.push_remote_changes(cx);
        });
        // The phone opens the thread: its last page.
        let first = ask(&trek, cx, transcript_req(&id, None, Some(50))).unwrap();
        let users = |t: &tr::Transcript| -> Vec<String> {
            t.items
                .iter()
                .filter_map(|i| match &i.body {
                    tr::ItemBody::User { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(users(&first), ["first thread"]);
        // The user goes on from the Mac while the phone looks on.
        trek.send(cx, "and a follow-up");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
        // What the phone gets, asking for what came after what it has.
        let since = ask(&trek, cx, transcript_req(&id, Some(first.seq), Some(50))).unwrap();
        assert_eq!(users(&since), ["and a follow-up"], "{since:#?}");
        let user_at = since
            .items
            .iter()
            .position(|i| matches!(i.body, tr::ItemBody::User { .. }))
            .unwrap();
        assert!(
            since.items[user_at + 1..]
                .iter()
                .any(|i| !matches!(i.body, tr::ItemBody::User { .. })),
            "the turn's work comes after its message: {since:#?}"
        );
        assert!(
            since.items.iter().all(|i| i.seq > first.seq),
            "only what's newer: {since:#?}"
        );
        // And the whole thread, read afresh, has both.
        let whole = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        assert_eq!(users(&whole), ["first thread", "and a follow-up"]);
    });
}

/// A model that hides its reasoning thinks before every step. A phone that follows its turn is
/// sent each step, and is never told to read the thread again because the thoughts went.
#[test]
fn a_turn_of_hidden_thoughts_never_resets_a_phone_that_follows_it() {
    use trek_agents::AgentEvent;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.push_remote_changes(cx);
        });
        for (turn, error) in [(0, None), (1, Some("Interrupted".to_string()))] {
            let mut seq = ask(&trek, cx, transcript_req(&id, None, Some(50)))
                .unwrap()
                .seq;
            let mut catch_up = |cx: &mut gpui_kit::TestAppContext, what: &str| {
                trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
                let got = ask(&trek, cx, transcript_req(&id, Some(seq), Some(50))).unwrap();
                assert!(
                    got.base <= seq,
                    "read again from the start after {what} of turn {turn}: {got:#?}"
                );
                seq = got.seq;
            };
            for step in 0..5 {
                for events in [
                    vec![AgentEvent::ReasoningDelta(String::new())],
                    vec![AgentEvent::ToolStarted {
                        id: format!("call-{turn}-{step}"),
                        title: "Bash".into(),
                        detail: "cargo test".into(),
                    }],
                    vec![AgentEvent::ToolFinished {
                        id: format!("call-{turn}-{step}"),
                        output: "ok".into(),
                        ok: true,
                    }],
                    vec![
                        AgentEvent::ReasoningDelta(String::new()),
                        AgentEvent::TextDelta(format!("Step {step} of {turn} is done.")),
                        AgentEvent::TextDone(format!("Step {step} of {turn} is done.")),
                    ],
                ] {
                    trek.update(cx, |ws, cx| ws.apply_events(&id, events, cx));
                    catch_up(cx, &format!("step {step}"));
                }
            }
            let blank = trek.read(cx, |ws, _| {
                (ws.live[&id].items.iter())
                    .filter(|i| matches!(i, trek_core::store::Item::Reasoning { text } if text.trim().is_empty()))
                    .count()
            });
            assert_eq!(blank, 0, "each went as the next step came");
            // Stopped while it thinks, the last of them is still there.
            if error.is_some() {
                let thinks = vec![AgentEvent::ReasoningDelta(String::new())];
                trek.update(cx, |ws, cx| ws.apply_events(&id, thinks, cx));
                catch_up(cx, "the last thought");
            }
            trek.update(cx, |ws, cx| {
                ws.apply_events(
                    &id,
                    vec![AgentEvent::TurnComplete {
                        error: error.map(Into::into),
                    }],
                    cx,
                )
            });
            catch_up(cx, "the end");
        }
    });
}

/// A message sent while a model thinks in hiding: a phone has been sent the empty thought and the
/// message after it. What comes next adds no row, and the thought isn't taken out for it: the
/// transcript would be shorter than what the phone has.
#[test]
fn a_message_sent_during_a_hidden_thought_never_resets_a_phone() {
    use trek_agents::AgentEvent;
    use trek_core::store::Item;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.push_remote_changes(cx);
            ws.apply_events(&id, vec![AgentEvent::ReasoningDelta(String::new())], cx);
            // As sending does while a turn runs.
            let live = ws.live.get_mut(&id).unwrap();
            live.items.push(Item::User {
                text: "Mind the tests too".into(),
                images: vec![],
                at: Some(1),
                resume: None,
                aside: false,
            });
            live.reasoning = None;
            ws.push_remote_changes(cx);
        });
        let blank = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| {
                (ws.live[&id].items.iter())
                    .filter(|i| matches!(i, Item::Reasoning { text } if text.trim().is_empty()))
                    .count()
            })
        };
        let mut seq = ask(&trek, cx, transcript_req(&id, None, Some(50)))
            .unwrap()
            .seq;
        for (events, left) in [
            (
                vec![AgentEvent::Context {
                    used: 10,
                    window: 100,
                }],
                1,
            ),
            (vec![AgentEvent::TextDelta("I will.".into())], 0),
        ] {
            trek.update(cx, |ws, cx| {
                ws.apply_events(&id, events, cx);
                ws.push_remote_changes(cx);
            });
            assert_eq!(blank(&trek, cx), left, "it goes once a row takes its place");
            let got = ask(&trek, cx, transcript_req(&id, Some(seq), Some(50))).unwrap();
            assert!(got.base <= seq, "read again from the start: {got:#?}");
            seq = got.seq;
        }
    });
}

#[test]
fn a_row_says_what_it_waits_on_and_which_request_answers_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.permissions
                .push(trek_app::workspace::PendingPermission {
                    request_id: "r1".into(),
                    title: "Run command".into(),
                    detail: "cargo test -p auth\nrm -rf target".into(),
                    prompt: None,
                    after_turn: false,
                    call: None,
                });
            live.revision += 1;
            ws.start_test_remote();
        });
        let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        let row = snapshot.threads.iter().find(|t| t.id == id).unwrap();
        assert_eq!(
            row.needs.as_ref().map(|n| n.text.as_str()),
            Some("Run cargo test -p auth?"),
            "the words the Mac's own row says"
        );
        let ask_row = row
            .ask
            .as_ref()
            .expect("its request, to answer it from outside the thread");
        assert_eq!(ask_row.request_id, "r1");
        assert!(
            ask_row.detail.contains("rm -rf target"),
            "all of it, so what's further down can be judged too: {ask_row:?}"
        );
    });
}

#[test]
fn a_turn_cut_off_by_a_quit_is_offered_back_on_the_phone() {
    use trek_app::workspace::resume::{Offer, ResumeState};
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let offer = Offer {
            turn: trek_core::interrupted::Interrupted {
                thread: id.clone(),
                waiting: false,
                asked: None,
                at: 1,
                tries: 0,
            },
            state: ResumeState::Offered,
        };
        trek.update(cx, |ws, _| {
            ws.interrupted.insert(id.clone(), offer.clone());
            ws.start_test_remote();
        });
        let row = |cx: &mut gpui_kit::TestAppContext| {
            let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
            snapshot.threads.into_iter().find(|t| t.id == id).unwrap()
        };
        let action = |action: tr::ThreadAction| {
            let id = id.clone();
            move |reply| tr::HostRequest::ThreadAction {
                req: tr::ThreadActionRequest {
                    thread_id: id,
                    action,
                },
                reply,
            }
        };
        let cut = row(cx).cut_short.expect("the offer rides in its row");
        assert_eq!(cut.state, tr::CutShortState::Offered);
        assert!(!cut.waiting && cut.why.is_none());
        assert!(!cut.how.is_empty(), "how its agent comes back");

        // Leave it: the offer goes, and asking again is refused rather than sent to the agent.
        ask(&trek, cx, action(tr::ThreadAction::DismissInterrupted)).unwrap();
        assert_eq!(row(cx).cut_short, None);
        let refused = ask(&trek, cx, action(tr::ThreadAction::ResumeInterrupted)).unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::Conflict);

        // Resume: the agent is sent the message, and once it's back the row has nothing to offer.
        trek.update(cx, |ws, _| {
            ws.interrupted.insert(id.clone(), offer.clone());
        });
        ask(&trek, cx, action(tr::ThreadAction::ResumeInterrupted)).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(row(cx).cut_short, None);
        assert!(
            trek.read(cx, |ws, _| ws.interrupted_offer(&id).is_none()),
            "over once its turn ended"
        );
    });
}

#[test]
fn another_phone_connecting_keeps_the_rows_already_sent() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.push_remote_changes(cx);
        });
        let before = trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().sent.clone());
        assert!(!before.is_empty());
        trek.update(cx, |ws, cx| {
            ws.remote_notice(
                tr::ServerNotice::Connected {
                    device_id: "second-phone".into(),
                },
                cx,
            )
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().sent.clone()),
            before
        );
    });
}

#[test]
fn git_from_the_phone_reviews_commits_and_switches_as_the_panel_does() {
    run(async |cx| {
        let trek = open(cx);
        common::make_repo(&trek, cx);
        let project_id = trek.read(cx, |ws, _| {
            ws.projects
                .iter()
                .find(|p| p.path == trek.project)
                .unwrap()
                .id
                .clone()
        });
        let target = tr::GitTarget::project(project_id.clone());
        std::fs::write(trek.project.join("README.md"), "hello\nworld\n").unwrap();
        std::fs::write(trek.project.join("new.txt"), "one\ntwo\n").unwrap();
        let status = ask_later(&trek, cx, |reply| tr::HostRequest::GitStatus {
            target: target.clone(),
            reply,
        })
        .await
        .unwrap();
        assert_eq!(
            (status.is_repo, status.branch.as_deref(), status.can_switch),
            (true, Some("main"), true)
        );
        // A thread in no project works in a chat folder git doesn't serve: its row has no branch
        // or git state (phones offer no Git sheet), even where a repo above it has a branch.
        let chat = trek.update(cx, |ws, cx| {
            let mut t = ws
                .store
                .create_thread(
                    None,
                    common::mock(),
                    None,
                    trek_core::Effort::Medium,
                    HandHolding::Auto,
                )
                .expect("thread");
            let folder = trek_core::paths::chats_dir().join("no-git-here");
            std::fs::create_dir_all(&folder).unwrap();
            t.cwd = Some(folder.clone());
            ws.store.save_thread(&t).expect("save");
            ws.reload(cx);
            ws.git_info.insert(
                folder,
                trek_app::workspace::GitInfo {
                    is_repo: true,
                    branch: Some("main".into()),
                    ..Default::default()
                },
            );
            t.id
        });
        let r = row(&trek, cx, &chat);
        assert_eq!((r.branch, r.git), (None, None));
        assert_eq!(r.busy_in_background, Some(false), "said either way");
        assert_eq!(
            ask_later(&trek, cx, |reply| tr::HostRequest::GitStatus {
                target: tr::GitTarget::thread(chat.clone()),
                reply,
            })
            .await
            .unwrap_err()
            .code,
            tr::ErrorCode::BadRequest
        );
        let files: Vec<(&str, tr::FileStatus, u32)> = status
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.status, f.added))
            .collect();
        assert!(
            files.contains(&("README.md", tr::FileStatus::Modified, 1))
                && files.contains(&("new.txt", tr::FileStatus::Untracked, 2)),
            "{files:?}"
        );

        let diff = ask_later(&trek, cx, |reply| tr::HostRequest::GitDiff {
            req: tr::GitDiffRequest {
                target: target.clone(),
                path: "README.md".into(),
            },
            reply,
        })
        .await
        .unwrap();
        assert!(diff.diff.contains("+world"), "{}", diff.diff);
        // Only changed files: a phone reads changes, not the disk.
        let refused = ask_later(&trek, cx, |reply| tr::HostRequest::GitDiff {
            req: tr::GitDiffRequest {
                target: target.clone(),
                path: ".env".into(),
            },
            reply,
        })
        .await;
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::NotFound);

        ask_later(&trek, cx, |reply| tr::HostRequest::GitCommit {
            req: tr::GitCommitRequest {
                target: target.clone(),
                message: "From the phone".into(),
            },
            reply,
        })
        .await
        .unwrap();
        assert_eq!(
            trek_core::worktree::git(&trek.project, &["log", "-1", "--format=%s"])
                .unwrap()
                .trim(),
            "From the phone"
        );
        let status = ask_later(&trek, cx, |reply| tr::HostRequest::GitStatus {
            target: target.clone(),
            reply,
        })
        .await
        .unwrap();
        assert!(status.files.is_empty());

        // Branches, and switching to one (only a local branch, never an option).
        trek_core::worktree::git(&trek.project, &["branch", "dev"]).unwrap();
        let branches = ask_later(&trek, cx, |reply| tr::HostRequest::GitBranches {
            target: target.clone(),
            reply,
        })
        .await
        .unwrap();
        assert!(
            branches.branches.contains(&"dev".to_string())
                && branches.current.as_deref() == Some("main")
        );
        let switch = |branch: &str| {
            let req = tr::GitSwitchRequest {
                target: target.clone(),
                branch: branch.into(),
            };
            move |reply| tr::HostRequest::GitSwitch { req, reply }
        };
        assert_eq!(
            ask_later(&trek, cx, switch("--orphan=x"))
                .await
                .unwrap_err()
                .code,
            tr::ErrorCode::NotFound
        );
        assert!(
            trek.read(cx, |ws, _| ws.switch_blocked(&trek.project))
                .is_none(),
            "a refused switch lets go"
        );

        // While the phone's switch runs, the checkout is switching: nothing else switches it (nor
        // starts a turn in it, `switch_blocked`); once done it's free again.
        let (reply, mut switched) = tokio::sync::oneshot::channel();
        let (second, mut refused) = tokio::sync::oneshot::channel();
        let blocked = trek.update(cx, |ws, cx| {
            ws.remote_request(switch("dev")(reply), cx);
            ws.remote_request(switch("main")(second), cx);
            ws.switch_blocked(&trek.project)
        });
        assert_eq!(blocked.as_deref(), Some("Switching branches…"));
        assert_eq!(
            refused.try_recv().unwrap().unwrap_err().code,
            tr::ErrorCode::Conflict
        );
        let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
        let done = loop {
            cx.run_until_parked();
            if let Ok(done) = switched.try_recv() {
                break done;
            }
            assert!(std::time::Instant::now() < deadline, "no answer");
            cx.background_executor
                .timer(std::time::Duration::from_millis(5))
                .await;
        };
        done.unwrap();
        assert!(
            trek.read(cx, |ws, _| ws.switch_blocked(&trek.project))
                .is_none()
        );
        assert_eq!(
            trek_core::worktree::git(&trek.project, &["branch", "--show-current"])
                .unwrap()
                .trim(),
            "dev"
        );
    });
}

#[test]
fn a_worktree_thread_merges_and_is_removed_from_the_phone_only_when_nothing_is_lost_unasked() {
    run(async |cx| {
        let trek = open(cx);
        common::make_repo(&trek, cx);
        common::use_worktree(&trek, cx);
        let id = trek.send(cx, "mock:write");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let wt = trek
            .read(cx, |ws, _| ws.thread(&id).and_then(|t| t.worktree.clone()))
            .expect("a worktree");
        let target = tr::GitTarget::thread(id.clone());

        let status = ask_later(&trek, cx, |reply| tr::HostRequest::GitStatus {
            target: target.clone(),
            reply,
        })
        .await
        .unwrap();
        let w = status.worktree.clone().expect("a worktree's review");
        assert_eq!(
            (w.branch.as_str(), w.base.as_str(), w.uncommitted),
            (wt.branch.as_str(), "main", 1)
        );
        assert!(w.merge_blocked.is_some() && !status.can_switch && status.switch_blocked.is_some());
        assert!(status.files.iter().any(|f| f.path == "NOTES.md"));
        // Its branch is the point of it: no switching here.
        let refused = ask_later(&trek, cx, |reply| tr::HostRequest::GitSwitch {
            req: tr::GitSwitchRequest {
                target: target.clone(),
                branch: "main".into(),
            },
            reply,
        })
        .await;
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::Conflict);
        // Uncommitted work blocks the merge, saying why.
        let blocked = ask_later(&trek, cx, |reply| tr::HostRequest::WorktreeMerge {
            thread_id: id.clone(),
            reply,
        })
        .await
        .unwrap_err();
        assert_eq!(blocked.code, tr::ErrorCode::Conflict);
        assert!(
            blocked.message.contains("isn't committed"),
            "{}",
            blocked.message
        );
        // Removing it would lose that work: refused, saying so, until the phone insists.
        let remove = |force: bool| {
            let req = tr::WorktreeRemoveRequest {
                thread_id: id.clone(),
                delete_branch: false,
                force,
            };
            move |reply| tr::HostRequest::WorktreeRemove { req, reply }
        };
        let asked = ask_later(&trek, cx, remove(false)).await.unwrap_err();
        assert_eq!(asked.code, tr::ErrorCode::Conflict);
        assert!(
            asked
                .message
                .contains("1 uncommitted change in the worktree would be lost"),
            "{}",
            asked.message
        );
        assert!(wt.path.exists());

        // Committed and merged, it goes with nothing to ask.
        ask_later(&trek, cx, |reply| tr::HostRequest::GitCommit {
            req: tr::GitCommitRequest {
                target: target.clone(),
                message: "Add a note".into(),
            },
            reply,
        })
        .await
        .unwrap();
        ask_later(&trek, cx, |reply| tr::HostRequest::WorktreeMerge {
            thread_id: id.clone(),
            reply,
        })
        .await
        .unwrap();
        assert!(
            trek.project.join("NOTES.md").exists(),
            "merged into the project folder"
        );
        ask_later(&trek, cx, remove(false)).await.unwrap();
        assert!(!wt.path.exists());
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().worktree.is_none()));
    });
}

#[test]
fn basecamp_and_usage_for_the_phone() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // Finished and not looked at yet.
        trek.update(cx, |ws, _| {
            ws.threads
                .iter_mut()
                .find(|t| t.id == id)
                .unwrap()
                .last_seen_at = 0
        });
        let b = ask_later(&trek, cx, |reply| tr::HostRequest::Basecamp {
            range: tr::BasecampRange::Today,
            reply,
        })
        .await
        .unwrap();
        assert_eq!(
            (b.range, b.title.as_str(), b.empty),
            (tr::BasecampRange::Today, "Today's trek", false)
        );
        let summary = b.summary.expect("a recap");
        assert_eq!((summary.prompts, summary.threads), (1, 1));
        assert!(
            matches!(&b.narrative[..2], [tr::Span::Text { text }, tr::Span::Strong { text: n }] if text == "You sent " && n == "1 prompt"),
            "{:?}",
            b.narrative
        );
        let profile = b.profile.expect("a profile");
        // An hour a stretch: 24 on most days, 23 or 25 when the clocks change.
        let hours_today = {
            let today = chrono::Local::now().date_naive();
            let start = today
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_local_timezone(chrono::Local)
                .single()
                .unwrap();
            let end = (today + chrono::Days::new(1))
                .and_hms_opt(0, 0, 0)
                .unwrap()
                .and_local_timezone(chrono::Local)
                .single()
                .unwrap();
            (end - start).num_hours() as usize
        };
        assert_eq!(profile.buckets.len(), hours_today, "an hour a stretch");
        assert!(profile.summit.is_some() && profile.total == "1 prompt");
        assert!(
            b.review.iter().any(|r| r.thread_id == id && !r.needs_you),
            "unread, so in Needs review"
        );
        // As the Mac's Basecamp draws it now: totals, turns by the hour, and the tables.
        let totals = b.totals.as_ref().expect("totals");
        assert_eq!((totals.threads, totals.turns, totals.failed), (1, 1, 0));
        assert!(
            !totals.cost.is_empty()
                && !totals.agent_time.is_empty()
                && !totals.tokens_label.is_empty()
        );
        let chart = b.chart.as_ref().expect("a chart");
        assert_eq!(
            (
                chart.step.as_str(),
                chart.bars.len(),
                chart.turns,
                chart.total.as_str()
            ),
            ("hour", 24, 1, "1 turn")
        );
        assert_eq!(
            chart
                .ticks
                .iter()
                .map(|t| t.label.as_str())
                .collect::<Vec<_>>(),
            ["12 AM", "6 AM", "Noon", "6 PM"]
        );
        let busy = chart
            .bars
            .iter()
            .find(|b| b.turns == 1)
            .expect("the hour it ran in");
        assert_eq!(
            busy.line,
            format!("{} · 1 turn · {} tokens", busy.label, totals.tokens_label)
        );
        assert_eq!(busy.tokens, totals.tokens);
        assert_eq!(
            (b.projects.len(), b.projects[0].threads, b.projects[0].turns),
            (1, 1, 1)
        );
        assert!(b.projects[0].project.is_some(), "{:?}", b.projects);
        assert_eq!((b.models.len(), b.models[0].turns), (1, 1));
        assert!(b.models[0].agent.is_some());
        // The mock's turn took no time and reported no tokens: the tiles say what's known.
        assert!(
            b.tiles
                .iter()
                .all(|t| !t.label.is_empty() && !t.figure.is_empty()),
            "{:?}",
            b.tiles
        );
        let all = ask_later(&trek, cx, |reply| tr::HostRequest::Basecamp {
            range: tr::BasecampRange::All,
            reply,
        })
        .await
        .unwrap();
        assert!(
            all.greeting.contains("on the trail since"),
            "{}",
            all.greeting
        );

        // No agent here reports a plan: nothing to show, nothing pending.
        let usage = ask_later(&trek, cx, |reply| tr::HostRequest::Usage { reply })
            .await
            .unwrap();
        assert!(!usage.loading);
    });
}

#[test]
fn a_note_s_pictures_go_to_the_phone_and_its_photos_come_back() {
    run(async |cx| {
        let trek = open(cx);
        let note = ask(&trek, cx, |reply| tr::HostRequest::CreateNote {
            body: "Whiteboard".into(),
            reply,
        })
        .unwrap();
        // A photo from the phone is kept with the notes, and the phone is told how to link it.
        let mut png = vec![];
        image::RgbImage::from_pixel(40, 20, image::Rgb([200, 80, 30]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let add = |data: String, note_id: String| {
            move |reply| tr::HostRequest::AddNoteImage {
                req: tr::AddNoteImageRequest {
                    note_id,
                    data,
                    name: Some("The [board]".into()),
                },
                reply,
            }
        };
        let added = ask(&trek, cx, add(tr::base64(&png), note.id.clone())).unwrap();
        assert!(
            added.path.starts_with("attachments/") && added.path.ends_with(".png"),
            "{}",
            added.path
        );
        assert_eq!(added.markdown, format!("![The board]({})", added.path));
        assert!(trek_core::notes::notes_dir().join(&added.path).is_file());
        assert_eq!(
            ask(&trek, cx, add("aGVsbG8=".into(), note.id.clone()))
                .unwrap_err()
                .code,
            tr::ErrorCode::BadRequest,
            "not a photo"
        );
        assert_eq!(
            ask(&trek, cx, add(tr::base64(&png), "nope".into()))
                .unwrap_err()
                .code,
            tr::ErrorCode::NotFound
        );

        // The phone draws it from there, scaled as asked.
        let asset = |path: &str, note_id: &str| {
            let req = tr::NoteAssetRequest {
                note_id: note_id.into(),
                path: path.into(),
                max_px: Some(64),
                long: None,
            };
            move |reply| tr::HostRequest::NoteAsset { req, reply }
        };
        let got = ask_later(&trek, cx, asset(&added.path, &note.id))
            .await
            .unwrap();
        assert_eq!(
            (got.mime.as_str(), got.width, got.height, got.path.as_str()),
            ("image/jpeg", 40, 20, added.path.as_str())
        );
        // Nothing but the notes' own pictures.
        std::fs::write(trek_core::notes::notes_dir().join("private.png"), &png).unwrap();
        for path in [
            "attachments/../private.png",
            "/etc/hosts",
            "../notes/private.png",
            "private.png",
        ] {
            assert_eq!(
                ask_later(&trek, cx, asset(path, &note.id))
                    .await
                    .unwrap_err()
                    .code,
                tr::ErrorCode::BadRequest,
                "{path}"
            );
        }
        assert_eq!(
            ask_later(&trek, cx, asset(&added.path, "../settings"))
                .await
                .unwrap_err()
                .code,
            tr::ErrorCode::NotFound
        );
    });
}

#[test]
fn a_note_s_pdfs_and_videos_go_to_the_phone_in_pieces_byte_for_byte() {
    run(async |cx| {
        let trek = open(cx);
        let dir = trek_core::notes::notes_dir();
        let kept = trek_core::notes::attachments_dir(&dir);
        std::fs::create_dir_all(&kept).unwrap();
        // Bigger than a piece, and not a whole number of them.
        let pattern = |len: usize, seed: u8| {
            (0..len)
                .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed) ^ (i >> 11) as u8)
                .collect::<Vec<u8>>()
        };
        let mut pdf = b"%PDF-1.4\n".to_vec();
        pdf.extend(pattern(2_500_000, 7));
        let mp4 = pattern(1_048_576 + 3, 91);
        std::fs::write(kept.join("report.pdf"), &pdf).unwrap();
        std::fs::write(kept.join("clip.mp4"), &mp4).unwrap();
        let piece = |path: &str, offset: u64, length: Option<u64>| {
            let req = tr::NoteFileRequest {
                path: path.into(),
                offset,
                length,
            };
            move |reply| tr::HostRequest::NoteFile { req, reply }
        };
        for (path, bytes, mime, pieces) in [
            ("attachments/report.pdf", &pdf, "application/pdf", 3),
            ("./attachments/clip.mp4", &mp4, "video/mp4", 2),
        ] {
            let mut got = vec![];
            let mut asked = 0;
            loop {
                let c = ask_later(&trek, cx, piece(path, got.len() as u64, None))
                    .await
                    .unwrap();
                asked += 1;
                assert_eq!(
                    (c.path.as_str(), c.offset, c.total, c.mime.as_str()),
                    (path, got.len() as u64, bytes.len() as u64, mime)
                );
                let data = c.bytes().unwrap();
                assert!(
                    !data.is_empty() && data.len() as u64 <= tr::MAX_NOTE_FILE_CHUNK,
                    "{}",
                    data.len()
                );
                got.extend(data);
                if got.len() as u64 >= c.total {
                    break;
                }
            }
            assert_eq!(asked, pieces, "{path}");
            assert!(got == *bytes, "{path} came back different");
        }
        // A piece asked for too big is cut to the most one carries; past the end is refused.
        let c = ask_later(
            &trek,
            cx,
            piece("attachments/report.pdf", 10, Some(50 << 20)),
        )
        .await
        .unwrap();
        assert_eq!(
            c.bytes_b64.len(),
            tr::base64(&pdf[10..10 + (1 << 20)]).len()
        );
        let c = ask_later(
            &trek,
            cx,
            piece("attachments/clip.mp4", mp4.len() as u64, None),
        )
        .await
        .unwrap();
        assert!(c.bytes_b64.is_empty());
        let past = ask_later(
            &trek,
            cx,
            piece("attachments/clip.mp4", mp4.len() as u64 + 1, None),
        )
        .await
        .unwrap_err();
        assert_eq!(past.code, tr::ErrorCode::BadRequest);
        // Nothing but the notes' own files.
        std::fs::write(dir.join("private.pdf"), &pdf).unwrap();
        for path in [
            "attachments/../private.pdf",
            "/etc/hosts",
            "../notes/private.pdf",
            "private.pdf",
            "attachments/sub/clip.mp4",
        ] {
            assert_eq!(
                ask_later(&trek, cx, piece(path, 0, None))
                    .await
                    .unwrap_err()
                    .code,
                tr::ErrorCode::BadRequest,
                "{path}"
            );
        }
        assert_eq!(
            ask_later(&trek, cx, piece("attachments/gone.pdf", 0, None))
                .await
                .unwrap_err()
                .code,
            tr::ErrorCode::NotFound
        );
    });
}

#[test]
fn links_between_threads_open_on_the_phone_with_how_they_re_doing() {
    use trek_agents::AgentEvent;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:start-thread explain the startup");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let new = trek.read(cx, |ws, _| ws.started_threads(&id)[0].id.clone());
        let done = new.clone();
        trek.wait(cx, "the new thread to finish", move |ws| {
            ws.thread_state(&done) == trek_app::workspace::ThreadState::Finished
        })
        .await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let links = |t: tr::Transcript| {
            t.items
                .into_iter()
                .filter(|i| i.body.kind() == "thread_link")
                .map(|i| i.body)
                .collect::<Vec<_>>()
        };
        let starter = links(
            ask_later(&trek, cx, transcript_req(&id, None, None))
                .await
                .unwrap(),
        );
        let [
            tr::ItemBody::ThreadLink {
                link,
                thread_id,
                title,
                agent,
                state,
                open,
                interrupted: false,
            },
        ] = &starter[..]
        else {
            panic!("{starter:?}")
        };
        assert_eq!(
            (*link, thread_id, title.as_str(), *state, *open),
            (
                tr::ThreadLinkKind::Started,
                &new,
                "Speed up the slow tests",
                Some(tr::LinkedThreadState::Finished),
                true
            )
        );
        assert_eq!(
            agent.as_ref().map(|a| a.key.clone()),
            Some(common::mock().key())
        );
        // The started thread's row says where it came from, with no state of its own.
        let title_of_id = trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone());
        let kid = links(
            ask_later(&trek, cx, transcript_req(&new, None, None))
                .await
                .unwrap(),
        );
        assert!(
            matches!(&kid[..], [tr::ItemBody::ThreadLink { link: tr::ThreadLinkKind::StartedBy, thread_id, title, state: None, open: true, .. }] if *thread_id == id && *title == title_of_id),
            "{kid:?}"
        );
        let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        let row = snapshot
            .threads
            .iter()
            .find(|t| t.id == new)
            .expect("listed");
        assert_eq!(
            (row.started_by.as_deref(), row.continued_from.as_deref()),
            (Some(id.as_str()), None)
        );
        // What the thread it started is now reaches a phone that follows this one when a turn
        // ends here, which writes nothing to that row.
        let seq = ask(&trek, cx, transcript_req(&id, None, None)).unwrap().seq;
        trek.update(cx, |ws, cx| {
            ws.rename(&new, "Startup, explained".into(), cx);
            let events = vec![
                AgentEvent::TextDelta("It's done.".into()),
                AgentEvent::TextDone("It's done.".into()),
                AgentEvent::TurnComplete { error: None },
            ];
            ws.apply_events(&id, events, cx);
            ws.push_remote_changes(cx);
        });
        let since = links(ask(&trek, cx, transcript_req(&id, Some(seq), None)).unwrap());
        assert!(
            matches!(&since[..], [tr::ItemBody::ThreadLink { title, .. }] if title == "Startup, explained"),
            "{since:?}"
        );
    });
}

fn transcript_req(
    id: &str,
    after_seq: Option<u64>,
    limit: Option<u32>,
) -> impl FnOnce(tr::Reply<tr::Transcript>) -> tr::HostRequest {
    let thread_id = id.to_string();
    move |reply| tr::HostRequest::Transcript {
        thread_id,
        after_seq,
        limit,
        reply,
    }
}

fn page_req(
    id: &str,
    before: &str,
    limit: u32,
) -> impl FnOnce(tr::Reply<tr::TranscriptPage>) -> tr::HostRequest {
    let (thread_id, before) = (id.to_string(), before.to_string());
    move |reply| tr::HostRequest::TranscriptBefore {
        thread_id,
        before,
        limit,
        reply,
    }
}

fn turn_action(
    id: &str,
    item_id: String,
    action: tr::TurnAction,
    model: Option<&str>,
) -> impl FnOnce(tr::Reply<tr::TurnActionDone>) -> tr::HostRequest {
    let req = tr::TurnActionRequest {
        thread_id: id.to_string(),
        item_id,
        action,
        model: model.map(str::to_string),
        restore_files: true,
    };
    move |reply| tr::HostRequest::TurnAction { req, reply }
}

/// A thread whose transcript is `turns` made-up turns (five items each), and a request open.
async fn long_thread(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    turns: usize,
) -> String {
    let id = trek.send(cx, "first thread");
    trek.wait_done(cx, &id, RunState::Idle).await;
    trek.update(cx, |ws, _| {
        let live = ws.live.get_mut(&id).unwrap();
        live.items = trek_core::transcript::Transcript::unsaved(common::transcript(turns));
        live.permissions
            .push(trek_app::workspace::PendingPermission {
                request_id: "req-1".into(),
                title: "Run command".into(),
                detail: "rm -rf build".into(),
                prompt: None,
                after_turn: false,
                call: None,
            });
        live.revision += 1;
        ws.start_test_remote();
    });
    id
}

#[test]
fn answers_are_matched_by_thread_and_request_id() {
    run(async |cx| {
        let trek = open(cx);
        let a = trek.send(cx, "first thread");
        trek.wait_done(cx, &a, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.new_thread(cx));
        let b = trek.send(cx, "second thread");
        trek.wait_done(cx, &b, RunState::Idle).await;
        trek.update(cx, |ws, _| {
            for id in [&a, &b] {
                let live = ws.live.get_mut(id).unwrap();
                live.permissions
                    .push(trek_app::workspace::PendingPermission {
                        request_id: "same-id".into(),
                        title: "Run command".into(),
                        detail: "make".into(),
                        prompt: None,
                        after_turn: false,
                        call: None,
                    });
                live.revision += 1;
            }
            ws.start_test_remote();
        });
        _ = ask(&trek, cx, transcript_req(&a, None, None)).unwrap();
        _ = ask(&trek, cx, transcript_req(&b, None, None)).unwrap();
        ask(&trek, cx, |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: a.clone(),
                request_id: "same-id".into(),
                response: tr::AnswerResponse::Approval {
                    decision: tr::Decision::Allow,
                    read: false,
                },
            },
            reply,
        })
        .unwrap();
        trek.read(cx, |ws, _| {
            let answered = &ws.remote.as_ref().unwrap().answered;
            assert_eq!(
                answered.get(&(a.clone(), "same-id".into())),
                Some(&tr::AnswerResponse::Approval {
                    decision: tr::Decision::Allow,
                    read: false,
                })
            );
            assert_eq!(answered.get(&(b.clone(), "same-id".into())), None);
        });
    });
}

#[test]
fn oversized_transcript_text_is_clipped_at_char_boundaries() {
    run(async |cx| {
        let trek = open(cx);
        let id = long_thread(&trek, cx, 1).await;
        let text = format!("é{}TAIL", "\"".repeat(1_100_000));
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            *live.items.get_mut(0).unwrap() = trek_core::store::Item::User {
                text,
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            };
            live.revision += 1;
        });
        let transcript = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        let item = transcript.items.iter().find(|i| i.id == "i0").unwrap();
        let tr::ItemBody::User { text, .. } = &item.body else {
            panic!()
        };
        assert!(text.contains("bytes omitted") && text.starts_with('é') && text.ends_with("TAIL"));
        assert!(serde_json::to_vec(item).unwrap().len() < 2 << 20);
    });
}

#[test]
fn clipped_secret_questions_are_restored_before_they_are_answered() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let question = format!("Secret? {}", "q".repeat(2_200_000));
        let secret_label = format!("token-{}", "x".repeat(700_000));
        let public_label = format!("account-{}", "y".repeat(700_000));
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.permissions
                .push(trek_app::workspace::PendingPermission {
                    request_id: "secret".into(),
                    title: Default::default(),
                    detail: Default::default(),
                    prompt: Some(trek_agents::Prompt::Questions(vec![
                        trek_agents::Question {
                            question: question.clone(),
                            header: "Credentials".into(),
                            options: vec![(secret_label.clone(), "Use the saved token".into())],
                            multi: false,
                            secret: true,
                        },
                        trek_agents::Question {
                            question: "Which account?".into(),
                            header: "Account".into(),
                            options: vec![(public_label.clone(), "Use this account".into())],
                            multi: false,
                            secret: false,
                        },
                    ])),
                    after_turn: false,
                    call: None,
                });
            live.revision += 1;
            ws.start_test_remote();
        });
        let transcript = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        let item = transcript.items.iter().find(|i| i.id == "rsecret").unwrap();
        let tr::ItemBody::Question { questions, .. } = &item.body else {
            panic!()
        };
        let shown_question = questions[0].question.clone();
        let shown_secret_label = questions[0].options[0].label.clone();
        let shown_public_label = questions[1].options[0].label.clone();
        assert!(shown_question.contains("bytes omitted") && shown_question != question);
        assert!(shown_secret_label.contains("bytes omitted") && shown_secret_label != secret_label);
        assert!(shown_public_label.contains("bytes omitted") && shown_public_label != public_label);
        assert!(serde_json::to_vec(item).unwrap().len() < 2 << 20);
        ask(&trek, cx, |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: "secret".into(),
                response: tr::AnswerResponse::Questions {
                    answers: vec![
                        tr::QA {
                            question: shown_question.clone(),
                            answer: shown_secret_label.clone(),
                        },
                        tr::QA {
                            question: "Which account?".into(),
                            answer: shown_public_label.clone(),
                        },
                    ],
                },
            },
            reply,
        })
        .unwrap();
        trek.read(cx, |ws, _| {
            let live = &ws.live[&id];
            assert!(live.items.iter().any(|item| matches!(item, trek_core::store::Item::User { text, aside: true, .. } if text == &format!("Account: {public_label}"))), "the option sent to the agent uses its original label");
            assert!(!live.items.iter().any(|item| matches!(item, trek_core::store::Item::User { text, .. } if text.contains(&secret_label))), "the secret was not kept as a user message");
            assert!(live.items.iter().any(|item| matches!(item, trek_core::store::Item::Notice { text } if text == "Private answer sent")));
            let tr::AnswerResponse::Questions { answers } = &ws.remote.as_ref().unwrap().answered[&(id.clone(), "secret".into())] else { panic!() };
            assert_eq!((answers[0].question.as_str(), answers[0].answer.as_str()), (shown_question.as_str(), shown_secret_label.as_str()));
            assert_eq!(answers[1].answer, shown_public_label);
        });
    });
}

#[test]
fn a_request_for_a_secret_only_tells_the_phone_where_to_answer_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let (tx, rx) = async_channel::bounded(1);
        trek.update(cx, |ws, cx| {
            ws.ask_for_secret(&id, "GITHUB_TOKEN", "a private reason", tx, cx);
            ws.start_test_remote();
        });
        let request = trek.request(cx, &id);
        let transcript = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        let item = transcript
            .items
            .iter()
            .find(|i| i.id == format!("r{request}"))
            .expect("the phone hears of it");
        let tr::ItemBody::Notice { text, .. } = &item.body else {
            panic!("nothing to answer there: {:?}", item.body);
        };
        assert!(text.contains("GITHUB_TOKEN"), "{text}");
        assert!(!text.contains("a private reason"), "{text}");
        // A phone that answers anyway gets nowhere: not with a yes, and not with a value.
        for response in [
            tr::AnswerResponse::Approval {
                decision: tr::Decision::Allow,
                read: false,
            },
            tr::AnswerResponse::Questions {
                answers: vec![tr::QA {
                    question: "a private reason".into(),
                    answer: "ghp_from-the-phone".into(),
                }],
            },
        ] {
            let answer = ask(&trek, cx, |reply| tr::HostRequest::Answer {
                req: tr::AnswerRequest {
                    thread_id: id.clone(),
                    request_id: request.clone(),
                    response,
                },
                reply,
            });
            assert!(answer.is_err(), "{answer:?}");
            assert!(rx.try_recv().is_err(), "nothing went to the agent");
            assert_eq!(trek.request(cx, &id), request, "the card is still up");
        }
        let items = trek.read(cx, |ws, _| format!("{:?}", ws.live[&id].items.to_vec()));
        assert!(!items.contains("ghp_from-the-phone"), "{items}");
    });
}

#[test]
fn a_secret_that_could_not_be_saved_is_not_said_to_be_given() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let (tx, _rx) = async_channel::bounded(1);
        trek.update(cx, |ws, cx| {
            ws.ask_for_secret(&id, "HUT_KEY", "To read the forecast.", tx, cx);
            ws.start_test_remote();
        });
        let request = trek.request(cx, &id);
        // A file where the thread's private folder goes: nothing can be saved in it.
        let root = trek_core::paths::data_dir().join("session-secrets");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(&id), "").unwrap();
        let answer = ask(&trek, cx, |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: request,
                response: tr::AnswerResponse::Secret {
                    value: Some(tr::SecretValue::new("made-up-value".to_string())),
                },
            },
            reply,
        });
        let said = format!(
            "{:?}",
            answer.expect_err("the device hears it wasn't saved")
        );
        assert!(said.contains("couldn't save it"), "{said}");
        assert!(!said.contains("made-up-value"), "{said}");
    });
}

#[test]
fn a_long_thread_opens_at_its_end_and_pages_back_to_its_start() {
    run(async |cx| {
        let trek = open(cx);
        let id = long_thread(&trek, cx, 100).await;
        let end = trek.read(cx, |ws, _| ws.live[&id].items.len()) - 1;
        trek_app::remote::tests::TURN_FILES.with(|f| {
            f.borrow_mut().insert(
                (id.clone(), end),
                vec![tr::ChangedFile {
                    path: "src/parser.rs".into(),
                    status: tr::FileStatus::Modified,
                    from: None,
                    added: 2,
                    removed: 1,
                    binary: false,
                }],
            )
        });

        // The last 50 items, the changed files after the last turn end, and the open request.
        let t = ask(&trek, cx, transcript_req(&id, None, Some(50))).unwrap();
        assert!(t.more, "earlier items were left out");
        let ids: Vec<&str> = t.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids.iter().filter(|i| i.starts_with('i')).count(), 50);
        assert_eq!(ids[0], format!("i{}", end - 49));
        assert_eq!(
            &ids[ids.len() - 3..],
            [format!("i{end}").as_str(), &format!("c{end}"), "rreq-1"]
        );
        assert!(t.items.iter().all(|i| i.seq <= t.seq && i.seq >= t.base));

        // Nothing changed since: an incremental subscribe brings nothing.
        let again = ask(&trek, cx, transcript_req(&id, Some(t.seq), Some(50))).unwrap();
        assert!(
            again.items.is_empty() && !again.more,
            "{:?}",
            again.items.len()
        );
        assert_eq!(again.seq, t.seq);

        // Paging back to the start, 200 at a time (and never more than the Mac's cap).
        let mut first = ids[0].to_string();
        let mut all: Vec<String> = vec![];
        loop {
            let page = ask(&trek, cx, page_req(&id, &first, 200)).unwrap();
            assert!(page.items.iter().filter(|i| i.id.starts_with('i')).count() <= 200);
            let mut ids: Vec<String> = page.items.iter().map(|i| i.id.clone()).collect();
            first = ids.first().cloned().unwrap();
            ids.append(&mut all);
            all = ids;
            if !page.more {
                break;
            }
        }
        // Every earlier item, once, in order, each turn's edits (counted from its edit tools)
        // right after its end.
        let expected: Vec<String> = (0..end - 49)
            .flat_map(|ix| {
                if ix % 5 == 4 {
                    vec![format!("i{ix}"), format!("c{ix}")]
                } else {
                    vec![format!("i{ix}")]
                }
            })
            .collect();
        assert_eq!(all, expected);
        let big = ask(&trek, cx, page_req(&id, &format!("c{end}"), 10_000)).unwrap();
        assert_eq!(
            big.items.iter().filter(|i| i.id.starts_with('i')).count(),
            tr::MAX_PAGE as usize
        );
        // Before a turn's changed files: up to and with its end.
        let page = ask(&trek, cx, page_req(&id, &format!("c{end}"), 1)).unwrap();
        assert_eq!(
            page.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            [format!("i{end}")]
        );
        assert_eq!(
            ask(&trek, cx, page_req(&id, "i99999", 10))
                .unwrap_err()
                .code,
            tr::ErrorCode::NotFound
        );
        assert_eq!(
            ask(&trek, cx, page_req(&id, "rreq-1", 10))
                .unwrap_err()
                .code,
            tr::ErrorCode::NotFound
        );

        // Without a limit (an older phone): all of it.
        let whole = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        assert!(!whole.more);
        assert_eq!(
            whole.items.iter().filter(|i| i.id.starts_with('i')).count(),
            end + 1
        );
    });
}

/// The mock agent's long history, end to end: over 2000 items, opened at its end and paged in.
#[test]
fn a_thread_of_thousands_of_items_from_the_mock_agent() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:history 450");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let n = trek.read(cx, |ws, _| ws.live[&id].items.len());
        assert!(n > 2250, "{n} items");
        let t = ask(&trek, cx, transcript_req(&id, None, Some(200))).unwrap();
        assert!(t.more);
        assert_eq!(
            t.items.iter().filter(|i| i.id.starts_with('i')).count(),
            200
        );
        let mut before = t.items[0].id.clone();
        let mut seen = 200;
        loop {
            let page = ask(&trek, cx, page_req(&id, &before, 500)).unwrap();
            seen += page.items.iter().filter(|i| i.id.starts_with('i')).count();
            before = page.items[0].id.clone();
            if !page.more {
                break;
            }
        }
        assert_eq!((seen, before.as_str()), (n, "i0"));
        let edits = t
            .items
            .iter()
            .filter(|i| matches!(&i.body, tr::ItemBody::Tool { added: Some(_), .. }))
            .count();
        assert!(edits > 30, "edits carry their lines: {edits}");
    });
}

#[test]
fn the_mac_follows_only_threads_a_phone_has_open() {
    run(async |cx| {
        let trek = open(cx);
        let id = long_thread(&trek, cx, 20).await;
        let t = ask(&trek, cx, transcript_req(&id, None, Some(10))).unwrap();
        let following = |trek: &common::Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.remote
                    .as_ref()
                    .map(|r| (r.watched.contains_key(&id), r.dormant.contains_key(&id)))
                    .unwrap()
            })
        };
        assert_eq!(following(&trek, cx), (true, false));

        // An answer arrives on the Mac: the tick takes it in.
        trek.update(cx, |ws, cx| {
            ws.live
                .get_mut(&id)
                .unwrap()
                .items
                .push(trek_core::store::Item::Notice {
                    text: "Seen on the Mac".into(),
                });
            ws.live.get_mut(&id).unwrap().revision += 1;
            ws.push_remote_changes(cx);
        });
        let seq = trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().watched[&id].seq);
        assert_eq!(seq, t.seq + 1, "one item changed, one seq");

        // The last phone let go: not followed any more.
        trek.update(cx, |ws, cx| {
            ws.remote_request(
                tr::HostRequest::Unwatch {
                    thread_id: id.clone(),
                },
                cx,
            )
        });
        assert_eq!(following(&trek, cx), (false, true));
        trek.update(cx, |ws, cx| {
            ws.live
                .get_mut(&id)
                .unwrap()
                .items
                .push(trek_core::store::Item::Notice {
                    text: "While nobody looked".into(),
                });
            ws.live.get_mut(&id).unwrap().revision += 1;
            ws.push_remote_changes(cx);
        });
        assert_eq!(
            trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().dormant[&id].seq),
            seq,
            "nothing done for it"
        );

        // Opened again: numbering carries on, and a phone that saw up to `seq` gets just what's new.
        let back = ask(&trek, cx, transcript_req(&id, Some(seq), Some(10))).unwrap();
        assert_eq!(following(&trek, cx), (true, false));
        assert!(back.seq > seq);
        let n = trek.read(cx, |ws, _| ws.live[&id].items.len());
        assert_eq!(
            back.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>(),
            [format!("i{}", n - 1)]
        );
        // A phone from before (or another run of Trek) gets it whole.
        let stale = ask(&trek, cx, transcript_req(&id, Some(3), Some(10))).unwrap();
        assert!(stale.items.len() > 10 && stale.more);

        // A rewind: shorter, so phones read it again, and earlier seqs can't be brought up to date.
        trek.update(cx, |ws, cx| {
            ws.live.get_mut(&id).unwrap().items.truncate(5);
            ws.live.get_mut(&id).unwrap().revision += 1;
            ws.push_remote_changes(cx);
        });
        let after = ask(&trek, cx, transcript_req(&id, Some(back.seq), Some(10))).unwrap();
        assert!(after.base > back.seq && after.seq >= after.base);
        assert_eq!(
            after.items.iter().filter(|i| i.id.starts_with('i')).count(),
            5,
            "whole again"
        );
    });
}

#[test]
fn a_phone_undoes_retries_forks_and_rewinds_turns_without_moving_the_mac() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "apple");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.send_to(&id, "banana".into(), vec![], cx));
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| ws.navigate(Route::Basecamp, cx));
        let (route, tabs) = trek.read(cx, |ws, _| (ws.route.clone(), ws.tabs.clone()));
        let said = |trek: &common::Trek, cx: &gpui_kit::TestAppContext, id: &str| -> Vec<String> {
            trek.items(cx, id)
                .into_iter()
                .filter_map(|i| {
                    if let trek_core::store::Item::User { text, .. } = i {
                        Some(text)
                    } else {
                        None
                    }
                })
                .collect()
        };
        let last_end = |trek: &common::Trek, cx: &gpui_kit::TestAppContext| {
            format!(
                "i{}",
                trek.items(cx, &id)
                    .iter()
                    .rposition(|i| matches!(i, trek_core::store::Item::TurnEnd { .. }))
                    .unwrap()
            )
        };
        let user = |trek: &common::Trek, cx: &gpui_kit::TestAppContext, text: &str| {
            format!(
                "i{}",
                trek.item_ix(
                    cx,
                    &id,
                    |i| matches!(i, trek_core::store::Item::User { text: t, .. } if t == text)
                )
            )
        };

        // Unknown items, and items that aren't what the action takes.
        assert_eq!(
            ask(
                &trek,
                cx,
                turn_action(&id, "i9999".into(), tr::TurnAction::Undo, None)
            )
            .unwrap_err()
            .code,
            tr::ErrorCode::NotFound
        );
        assert_eq!(
            ask(
                &trek,
                cx,
                turn_action(&id, "x".into(), tr::TurnAction::Undo, None)
            )
            .unwrap_err()
            .code,
            tr::ErrorCode::NotFound
        );
        assert_eq!(
            ask(
                &trek,
                cx,
                turn_action(&id, user(&trek, cx, "apple"), tr::TurnAction::Undo, None)
            )
            .unwrap_err()
            .code,
            tr::ErrorCode::BadRequest
        );
        assert_eq!(
            ask(
                &trek,
                cx,
                turn_action(&id, last_end(&trek, cx), tr::TurnAction::Rewind, None)
            )
            .unwrap_err()
            .code,
            tr::ErrorCode::BadRequest
        );
        assert_eq!(
            ask(
                &trek,
                cx,
                turn_action(
                    &id,
                    last_end(&trek, cx),
                    tr::TurnAction::Retry,
                    Some("no-such-model")
                )
            )
            .unwrap_err()
            .code,
            tr::ErrorCode::NotFound
        );

        // Fork after the first turn, and from before the second message.
        let first_end = format!(
            "i{}",
            trek.item_ix(cx, &id, |i| matches!(
                i,
                trek_core::store::Item::TurnEnd { .. }
            ))
        );
        let fork = ask(
            &trek,
            cx,
            turn_action(&id, first_end, tr::TurnAction::Fork, None),
        )
        .unwrap();
        let fork_id = fork.thread_id.expect("the new thread");
        assert_eq!(
            (said(&trek, cx, &fork_id), fork.text),
            (vec!["apple".to_string()], None)
        );
        let before = ask(
            &trek,
            cx,
            turn_action(&id, user(&trek, cx, "banana"), tr::TurnAction::Fork, None),
        )
        .unwrap();
        assert_eq!(
            before.text.as_deref(),
            Some("banana"),
            "the message, for the phone's composer"
        );
        assert_eq!(said(&trek, cx, &before.thread_id.unwrap()), ["apple"]);

        // Retry the last turn: the same message, answered again.
        ask(
            &trek,
            cx,
            turn_action(&id, last_end(&trek, cx), tr::TurnAction::Retry, None),
        )
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(said(&trek, cx, &id), ["apple", "banana"]);

        // Undo it: the message comes back for the composer.
        let undone = ask(
            &trek,
            cx,
            turn_action(&id, last_end(&trek, cx), tr::TurnAction::Undo, None),
        )
        .unwrap();
        assert_eq!(
            (undone.thread_id, undone.text.as_deref()),
            (None, Some("banana"))
        );
        assert_eq!(said(&trek, cx, &id), ["apple"]);

        // While a turn runs, nothing is taken back.
        trek.update(cx, |ws, cx| {
            ws.send_to(&id, "mock:long 20s".into(), vec![], cx)
        });
        trek.wait(cx, "the turn to start", |ws| ws.turn_running(&id))
            .await;
        let busy = ask(
            &trek,
            cx,
            turn_action(&id, last_end(&trek, cx), tr::TurnAction::Undo, None),
        )
        .unwrap_err();
        assert_eq!(
            (busy.code, busy.message.as_str()),
            (tr::ErrorCode::BadRequest, "Stop the running turn to undo")
        );
        let busy = ask(
            &trek,
            cx,
            turn_action(&id, user(&trek, cx, "apple"), tr::TurnAction::Rewind, None),
        )
        .unwrap_err();
        assert_eq!(busy.message, "Stop the running turn to rewind");
        trek.update(cx, |ws, cx| ws.interrupt(&id, cx));
        trek.wait(cx, "the turn to stop", |ws| !ws.turn_running(&id))
            .await;

        // A turn no message of the user's started can't be undone.
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.items.push(trek_core::store::Item::Assistant {
                text: "A sub-agent reported back.".into(),
            });
            live.items.push(trek_core::store::Item::TurnEnd {
                at: 1,
                took_secs: 1,
            });
        });
        let refused = ask(
            &trek,
            cx,
            turn_action(&id, last_end(&trek, cx), tr::TurnAction::Undo, None),
        )
        .unwrap_err();
        assert_eq!(
            refused.message,
            "This turn didn't start from a message of yours"
        );

        // Rewind to before the first message (how "Edit" works on the phone).
        let rewound = ask(
            &trek,
            cx,
            turn_action(&id, user(&trek, cx, "apple"), tr::TurnAction::Rewind, None),
        )
        .unwrap();
        assert_eq!(rewound.text.as_deref(), Some("apple"));
        assert!(said(&trek, cx, &id).is_empty());

        assert_eq!(
            trek.read(cx, |ws, _| (ws.route.clone(), ws.tabs.clone())),
            (route, tabs),
            "the Mac's screen didn't move"
        );
    });
}

/// How long serving and following a 3000-item thread takes (run with `--ignored --nocapture`).
#[test]
#[ignore]
fn timing_of_a_long_thread() {
    run(async |cx| {
        let trek = open(cx);
        let id = long_thread(&trek, cx, 600).await;
        let n = trek.read(cx, |ws, _| ws.live[&id].items.len());
        type Step<'a> = &'a dyn Fn(
            &mut trek_app::workspace::Workspace,
            &mut gpui_kit::Context<trek_app::workspace::Workspace>,
        );
        let time = |label: &str, runs: u32, cx: &mut gpui_kit::TestAppContext, f: Step| {
            let t = std::time::Instant::now();
            for _ in 0..runs {
                trek.update(cx, |ws, cx| f(ws, cx));
            }
            eprintln!("{n} items: {label}: {:?}", t.elapsed() / runs);
        };
        time("subscribe, whole transcript", 1, cx, &|ws, cx| {
            _ = ws.remote_transcript(&id, None, None, cx)
        });
        trek.update(cx, |ws, _| {
            let r = ws.remote.as_mut().unwrap();
            r.watched.clear();
            r.dormant.clear();
        });
        time("subscribe, last 200", 1, cx, &|ws, cx| {
            _ = ws.remote_transcript(&id, None, Some(200), cx)
        });
        time(
            "subscribe again, nothing new (after_seq)",
            1,
            cx,
            &|ws, cx| {
                let seq = ws.remote.as_ref().unwrap().watched[&id].seq;
                _ = ws.remote_transcript(&id, Some(seq), Some(200), cx)
            },
        );
        time("page of 200", 1, cx, &|ws, cx| {
            _ = ws.remote_transcript_before(&id, &format!("i{}", n - 200), 200, cx)
        });
        time("tick, idle", 50, cx, &|ws, cx| ws.push_remote_changes(cx));
        trek.update(cx, |ws, _| {
            let l = ws.live.get_mut(&id).unwrap();
            let ix = l.items.push(trek_core::store::Item::Assistant {
                text: "streaming".into(),
            });
            l.streaming = Some(ix);
            l.revision += 1;
        });
        time("tick, streaming", 50, cx, &|ws, cx| {
            let l = ws.live.get_mut(&id).unwrap();
            if let Some(trek_core::store::Item::Assistant { text }) = l.items.last_mut() {
                text.push_str(" more words");
            }
            l.revision += 1;
            ws.push_remote_changes(cx)
        });
    });
}

#[test]
fn the_phone_allows_for_a_whole_session_only_where_the_mac_lets_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "ask permission first");
        trek.wait_needs_you(cx, &id).await;
        let request_id = trek.read(cx, |ws, _| ws.live[&id].permissions[0].request_id.clone());
        let for_session = |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: request_id.clone(),
                response: tr::AnswerResponse::Approval {
                    decision: tr::Decision::AllowForSession,
                    read: false,
                },
            },
            reply,
        };
        // Off (as it starts): refused, whatever the phone's own check was. The card stays, and
        // nothing is remembered as answered.
        let settings = ask(&trek, cx, |reply| tr::HostRequest::Settings { reply }).unwrap();
        assert!(!settings.session_approvals);
        let refused = ask(&trek, cx, for_session).unwrap_err();
        assert!(
            refused.message.contains(&format!(
                "off on {}",
                trek_app::words::words().this_computer
            )),
            "{refused:?}"
        );
        assert_eq!(trek.run_state(cx, &id), RunState::NeedsYou);
        assert!(trek.read(cx, |ws, _| ws.live[&id].permissions.len() == 1
            && ws.remote.as_ref().is_none_or(|r| r.answered.is_empty())));
        // Turned on at the Mac, the same answer goes through.
        trek.update(cx, |ws, cx| {
            ws.settings.mobile.session_approvals = true;
            ws.save_settings(cx);
        });
        assert!(
            ask(&trek, cx, |reply| tr::HostRequest::Settings { reply })
                .unwrap()
                .session_approvals
        );
        ask(&trek, cx, for_session).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
    });
}

#[test]
fn a_long_answer_still_streaming_goes_less_often_and_whole_when_it_ends() {
    run(async |cx| {
        let trek = open(cx);
        let id = long_thread(&trek, cx, 3).await;
        ask(&trek, cx, transcript_req(&id, None, Some(10))).unwrap();
        let seq = |trek: &common::Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().watched[&id].seq)
        };
        // An answer streams in: `more` is added to it and the tick run.
        let grow = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, more: &str| {
            trek.update(cx, |ws, cx| {
                let l = ws.live.get_mut(&id).unwrap();
                match l.streaming {
                    Some(ix) => {
                        if let Some(trek_core::store::Item::Assistant { text }) =
                            l.items.get_mut(ix)
                        {
                            text.push_str(more)
                        }
                    }
                    None => {
                        l.streaming = Some(
                            l.items
                                .push(trek_core::store::Item::Assistant { text: more.into() }),
                        )
                    }
                }
                l.revision += 1;
                ws.push_remote_changes(cx);
            })
        };
        // Short, it goes with every tick it grew in.
        let start = seq(&trek, cx);
        grow(&trek, cx, "The parser");
        grow(&trek, cx, " reads flags");
        assert_eq!(seq(&trek, cx), start + 2);
        // Long (a megabyte), it's held back between sends: the ticks right after one send nothing.
        grow(&trek, cx, &"x".repeat(1 << 20));
        let long = seq(&trek, cx);
        grow(&trek, cx, " and more");
        grow(&trek, cx, " and more");
        assert_eq!(seq(&trek, cx), long, "held back");
        // It ends: the phone gets it as it ended, at once, though nothing more was added.
        trek.update(cx, |ws, cx| {
            let l = ws.live.get_mut(&id).unwrap();
            l.streaming = None;
            l.revision += 1;
            ws.push_remote_changes(cx);
        });
        assert_eq!(seq(&trek, cx), long + 1);
        let back = ask(&trek, cx, transcript_req(&id, Some(long), Some(10))).unwrap();
        assert!(back.items.iter().any(|i| matches!(&i.body, tr::ItemBody::Assistant { text, streaming: false } if text.ends_with(" and more and more"))), "whole, as it ended");
    });
}

#[test]
fn thread_rows_are_built_only_when_something_of_the_threads_changed() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let row = |trek: &common::Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| {
                ws.remote
                    .as_ref()
                    .unwrap()
                    .sent
                    .get(&id)
                    .map(|r| r.title.clone())
            })
        };
        trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
        assert_eq!(
            row(&trek, cx).as_deref(),
            Some(
                trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone())
                    .as_str()
            )
        );
        // A change made the usual way is in the rows at the next tick.
        trek.update(cx, |ws, cx| {
            ws.rename(&id, "Renamed on the Mac".into(), cx);
            ws.push_remote_changes(cx);
        });
        assert_eq!(row(&trek, cx).as_deref(), Some("Renamed on the Mac"));
    });
}

#[test]
fn a_phone_server_that_cant_start_stays_on_and_says_why() {
    use trek_app::settings_view::shown;
    use trek_app::workspace::SettingsPage;
    common::run(async |cx| {
        let trek = common::open(cx);
        trek.update(cx, |ws, cx| {
            ws.settings.mobile.enabled = true;
            // What start_remote leaves when binding failed: the switch as it was, and why.
            ws.remote_error =
                Some("Tailscale isn't connected; choose Wi-Fi or connect Tailscale".into());
            ws.navigate(Route::Settings(SettingsPage::Mobile), cx);
        });
        shown::take();
        trek.render(cx);
        let said = shown::take();
        let why = format!(
            "Couldn't start: Tailscale isn't connected; choose Wi-Fi or connect Tailscale. Trying again every {} seconds.",
            trek_app::remote::RETRY.as_secs()
        );
        assert!(said.iter().any(|s| *s == why), "{said:?}");
        assert!(!said.iter().any(|s| s == "Starting…"), "{said:?}");
        assert!(trek.read(cx, |ws, _| ws.settings.mobile.enabled));
        // Turned off, the failure is forgotten.
        trek.update(cx, |ws, cx| {
            ws.settings.mobile.enabled = false;
            ws.sync_remote(cx);
        });
        assert!(trek.read(cx, |ws, _| ws.remote_error.is_none()));
    });
}

fn thread_action(
    id: &str,
    action: tr::ThreadAction,
) -> impl FnOnce(tr::Reply<()>) -> tr::HostRequest {
    let req = tr::ThreadActionRequest {
        thread_id: id.to_string(),
        action,
    };
    move |reply| tr::HostRequest::ThreadAction { req, reply }
}

#[test]
fn a_phone_opens_a_sub_agent_answers_it_and_stops_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let kid = trek.update(cx, |ws, cx| ws.delegate(&id, &serde_json::json!({ "title": "Write it", "prompt": "mock:permission", "mode": "implement" }), cx)).unwrap();
        let k = kid.clone();
        trek.wait(cx, "the sub-agent to ask", move |ws| {
            ws.task_state(&k) == trek_app::workspace::TaskState::NeedsYou
        })
        .await;
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.push_remote_changes(cx);
        });
        // Not listed, as on the Mac: an unlisted row, named by its parent's, which carries its request.
        let (parent, row) = trek.read(cx, |ws, _| {
            let r = ws.remote.as_ref().unwrap();
            (r.sent[&id].clone(), r.unlisted.get(&kid).cloned())
        });
        let row = row.expect("the sub-agent's row");
        assert_eq!(
            (row.parent_id.as_deref(), row.run_state),
            (Some(id.as_str()), tr::RunState::NeedsYou)
        );
        assert_eq!(
            parent
                .sub_agents
                .iter()
                .map(|s| s.thread_id.clone())
                .collect::<Vec<_>>(),
            [Some(kid.clone())]
        );
        assert_eq!(
            (
                parent.needs_thread.as_deref(),
                parent.needs.as_ref().map(|n| n.text.as_str())
            ),
            (Some(kid.as_str()), Some("Sub-agent needs you"))
        );
        assert_eq!(
            parent.section,
            tr::Section::Inbox,
            "in the inbox for it, as on the Mac"
        );
        let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        assert!(
            snapshot.unlisted.iter().any(|t| t.id == kid)
                && !snapshot.threads.iter().any(|t| t.id == kid)
        );

        // Opened: its transcript, its request, answered from the phone.
        let k = kid.clone();
        let transcript = ask_later(&trek, cx, move |reply| tr::HostRequest::Transcript {
            thread_id: k,
            after_seq: None,
            limit: Some(50),
            reply,
        })
        .await
        .unwrap();
        let request_id = transcript.items.iter().find_map(|i| match &i.body {
            tr::ItemBody::Approval {
                request_id,
                state: tr::ApprovalState::Pending,
                ..
            } => Some(request_id.clone()),
            _ => None,
        });
        let request_id = request_id.expect("its approval");
        let allow = tr::AnswerRequest {
            thread_id: kid.clone(),
            request_id,
            response: tr::AnswerResponse::Approval {
                decision: tr::Decision::Allow,
                read: false,
            },
        };
        ask(&trek, cx, |reply| tr::HostRequest::Answer {
            req: allow,
            reply,
        })
        .unwrap();
        let k = kid.clone();
        trek.wait(cx, "the sub-agent to finish", move |ws| {
            !ws.task_state(&k).live()
        })
        .await;
        trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
        let parent = trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().sent[&id].clone());
        assert_eq!(parent.needs_thread, None);
        assert!(
            trek.read(cx, |ws, _| ws
                .remote
                .as_ref()
                .unwrap()
                .unlisted
                .contains_key(&kid)),
            "a done sub-agent still opens"
        );

        // Another, stopped from the phone as its own Stop does: its parent hears it was stopped.
        let other = trek.update(cx, |ws, cx| ws.delegate(&id, &serde_json::json!({ "title": "Write more", "prompt": "mock:permission", "mode": "implement" }), cx)).unwrap();
        let o = other.clone();
        trek.wait(cx, "the other to ask", move |ws| {
            ws.task_state(&o) == trek_app::workspace::TaskState::NeedsYou
        })
        .await;
        let o = other.clone();
        ask(&trek, cx, |reply| tr::HostRequest::Interrupt {
            thread_id: o,
            reply,
        })
        .unwrap();
        let o = other.clone();
        trek.wait(cx, "it to stop", move |ws| {
            ws.task_state(&o) == trek_app::workspace::TaskState::Cancelled
        })
        .await;
    });
}

/// A phone says a message is being typed: the thread's agent, ended for being idle, starts again
/// here before the message comes, and no turn begins.
#[test]
fn typing_on_a_phone_starts_the_threads_agent_and_no_turn() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let alive = |trek: &Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| ws.live[&id].commands.is_some())
        };
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(95));
        trek.update(cx, |ws, cx| {
            ws.reap_idle_sessions(cx.background_executor().now())
        });
        assert!(!alive(&trek, cx), "ended for being idle");
        let turns = |trek: &Trek, cx: &mut gpui_kit::TestAppContext| {
            let items = trek.items(cx, &id);
            let users = items
                .iter()
                .filter(|i| matches!(i, trek_core::store::Item::User { .. }));
            users.count()
        };
        ask(&trek, cx, |reply| tr::HostRequest::Typing {
            thread_id: id.clone(),
            reply,
        })
        .unwrap();
        assert!(alive(&trek, cx), "started as the phone types");
        assert!(trek.read(cx, |ws, _| ws.live[&id].turn_started.is_none()));
        assert_eq!(turns(&trek, cx), 1);
    });
}

#[test]
fn a_phone_snoozes_wakes_marks_unread_retitles_and_deletes_as_the_menu_does() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "tidy the readme");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let now = trek_core::store::now_ms();
        let snoozed = |trek: &common::Trek, cx: &gpui_kit::TestAppContext| {
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().snoozed_until)
        };

        ask(
            &trek,
            cx,
            thread_action(
                &id,
                tr::ThreadAction::Snooze {
                    until: None,
                    preset: Some(tr::SnoozePreset::Hour),
                },
            ),
        )
        .unwrap();
        let until = snoozed(&trek, cx).unwrap();
        assert!((until - now - 3_600_000).abs() < 60_000, "{until}");
        let row = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply })
            .unwrap()
            .threads
            .into_iter()
            .find(|t| t.id == id)
            .unwrap();
        assert_eq!(
            (row.section, row.snoozed_until),
            (tr::Section::Snoozed, Some(until))
        );
        ask(
            &trek,
            cx,
            thread_action(
                &id,
                tr::ThreadAction::Snooze {
                    until: None,
                    preset: Some(tr::SnoozePreset::Tomorrow),
                },
            ),
        )
        .unwrap();
        assert_eq!(
            snoozed(&trek, cx),
            trek_app::time::morning(&chrono::Local::now(), 1).map(|t| t.timestamp_millis()),
            "the Mac's morning"
        );
        let at = now + 5 * 3_600_000;
        ask(
            &trek,
            cx,
            thread_action(
                &id,
                tr::ThreadAction::Snooze {
                    until: Some(at),
                    preset: None,
                },
            ),
        )
        .unwrap();
        assert_eq!(snoozed(&trek, cx), Some(at));
        let past = ask(
            &trek,
            cx,
            thread_action(
                &id,
                tr::ThreadAction::Snooze {
                    until: Some(now - 1000),
                    preset: None,
                },
            ),
        );
        assert_eq!(past.unwrap_err().code, tr::ErrorCode::BadRequest);
        ask(&trek, cx, thread_action(&id, tr::ThreadAction::Wake)).unwrap();
        assert!(
            trek.read(cx, |ws, _| ws
                .thread(&id)
                .unwrap()
                .section(trek_core::store::now_ms() + 1))
                == Some(trek_core::store::Section::Inbox)
        );

        ask(&trek, cx, thread_action(&id, tr::ThreadAction::MarkUnread)).unwrap();
        assert!(trek.read(cx, |ws, _| ws.thread(&id).unwrap().is_unseen()));

        // The mock agent names its threads itself.
        trek.update(cx, |ws, cx| ws.rename(&id, "Something else".into(), cx));
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::RegenerateTitle),
        )
        .unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).unwrap().title.clone()),
            trek_agents::mock::title("tidy the readme")
        );
        let empty = trek.quiet_thread(cx);
        assert_eq!(
            ask(
                &trek,
                cx,
                thread_action(&empty, tr::ThreadAction::RegenerateTitle)
            )
            .unwrap_err()
            .code,
            tr::ErrorCode::BadRequest
        );

        // Delete asks first, in the Mac's words (sub-agents named), and deletes once confirmed.
        let kid = trek
            .update(cx, |ws, cx| {
                ws.delegate(
                    &id,
                    &serde_json::json!({ "title": "Check it", "prompt": "hello" }),
                    cx,
                )
            })
            .unwrap();
        let k = kid.clone();
        trek.wait(cx, "the sub-agent to finish", move |ws| {
            !ws.task_state(&k).live()
        })
        .await;
        let asked = ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::Delete { confirmed: false }),
        )
        .unwrap_err();
        assert_eq!(asked.code, tr::ErrorCode::Conflict);
        assert!(
            asked.message.contains("can't be undone")
                && asked.message.contains("Its sub-agent is deleted with it"),
            "{}",
            asked.message
        );
        assert!(
            trek.read(cx, |ws, _| ws.thread(&id).is_some()),
            "nothing happened yet"
        );
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::Delete { confirmed: true }),
        )
        .unwrap();
        assert!(trek.read(cx, |ws, _| ws.thread(&id).is_none()
            && ws.thread(&kid).is_none()));
        assert_eq!(
            ask(
                &trek,
                cx,
                thread_action(&id, tr::ThreadAction::Delete { confirmed: true })
            )
            .unwrap_err()
            .code,
            tr::ErrorCode::NotFound
        );
    });
}

#[test]
fn a_phone_searches_titles_and_messages_beyond_its_list() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "look at the flag parser");
        trek.wait_done(cx, &id, RunState::Idle).await;
        ask(
            &trek,
            cx,
            send(&id, "where does the zanzibar flag get parsed"),
        )
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.navigate(
                Route::Draft {
                    project: Some(trek.project.clone()),
                },
                cx,
            )
        });
        let titled = trek.send(cx, "Zanzibar release checklist");
        assert_ne!(titled, id);
        trek.wait_done(cx, &titled, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            ws.rename(&titled, "Zanzibar release checklist".into(), cx)
        });
        let kid = trek
            .update(cx, |ws, cx| {
                ws.delegate(
                    &titled,
                    &serde_json::json!({ "title": "Zanzibar notes", "prompt": "hello" }),
                    cx,
                )
            })
            .unwrap();
        let search = |query: &str| {
            let req = tr::SearchRequest {
                query: query.into(),
                limit: None,
            };
            move |reply| tr::HostRequest::Search { req, reply }
        };
        let found = ask_later(&trek, cx, search("zanzib")).await.unwrap();
        let ids: Vec<&str> = found.results.iter().map(|r| r.thread.id.as_str()).collect();
        assert_eq!(found.query, "zanzib");
        // Titles first (a sub-agent's too, with its parent), then the message match with its words.
        assert!(
            ids.contains(&titled.as_str()) && ids.contains(&kid.as_str()),
            "{ids:?}"
        );
        let message = found
            .results
            .iter()
            .position(|r| r.thread.id == id)
            .expect("the message match");
        assert!(
            found.results[..message].iter().all(|r| r.snippet.is_none()),
            "titles first"
        );
        let hit = &found.results[message];
        let snippet = hit.snippet.clone().expect("an excerpt");
        let words: Vec<String> = hit
            .ranges
            .iter()
            .map(|[a, b]| {
                snippet
                    .chars()
                    .skip(*a as usize)
                    .take((b - a) as usize)
                    .collect()
            })
            .collect();
        assert!(
            words.iter().any(|w| w.eq_ignore_ascii_case("zanzibar")),
            "{snippet} {words:?}"
        );
        assert_eq!(
            found
                .results
                .iter()
                .find(|r| r.thread.id == kid)
                .and_then(|r| r.thread.parent_id.clone()),
            Some(titled.clone())
        );
        // Nothing to look for: nothing found.
        assert!(
            ask_later(&trek, cx, search("  "))
                .await
                .unwrap()
                .results
                .is_empty()
        );
        let one = tr::SearchRequest {
            query: "zanzibar".into(),
            limit: Some(1),
        };
        assert_eq!(
            ask_later(&trek, cx, move |reply| tr::HostRequest::Search {
                req: one,
                reply
            })
            .await
            .unwrap()
            .results
            .len(),
            1
        );
    });
}

#[test]
fn search_ranges_count_characters() {
    let text = "café — zanzibar";
    let start = text.find("zanzibar").unwrap();
    assert_eq!(
        trek_app::remote::search::char_ranges(text, std::slice::from_ref(&(start..start + 8))),
        [[7, 15]]
    );
    assert!(
        trek_app::remote::search::char_ranges(text, std::slice::from_ref(&(3..99))).is_empty(),
        "out of the text"
    );
}

// ---- parity with the Mac (`tr::feature`) ----

fn row(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, id: &str) -> tr::ThreadSummary {
    ask(trek, cx, |reply| tr::HostRequest::Snapshot { reply })
        .unwrap()
        .threads
        .into_iter()
        .find(|t| t.id == id)
        .expect("listed")
}

fn queue_action(
    id: &str,
    index: u32,
    reset: bool,
    text: &str,
    action: tr::QueueAction,
) -> impl FnOnce(tr::Reply<Option<String>>) -> tr::HostRequest {
    let req = tr::QueueActionRequest {
        thread_id: id.to_string(),
        index,
        reset,
        text: text.to_string(),
        action,
    };
    move |reply| tr::HostRequest::QueueAction { req, reply }
}

#[test]
fn usage_for_the_phone_is_the_usage_card_s_with_its_resets_to_spend() {
    run(async |cx| {
        let trek = open(cx);
        let spent = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        trek.update(cx, |ws, _| {
            let now = ws.now();
            let credit = |id: &str| trek_agents::ResetCredit {
                id: id.into(),
                title: "Full reset (Weekly + 5 hr)".into(),
                description: None,
                expires_at: Some(now + 86_400_000),
            };
            let limit = trek_agents::UsageLimit {
                label: "5-hour limit".into(),
                percent: 91.,
                resets_at: Some(now + 3_600_000),
                window: "5h".into(),
            };
            ws.agent_status.insert(
                trek_core::AgentId::Codex.key(),
                trek_agents::AgentStatus {
                    plan: Some("ChatGPT Pro".into()),
                    limits: vec![limit],
                    resets: vec![credit("rc-1"), credit("rc-2")],
                    ..Default::default()
                },
            );
            let spent = spent.clone();
            ws.reset_consumer = Some(std::sync::Arc::new(move |id| {
                let spent = spent.clone();
                Box::pin(async move {
                    spent.lock().unwrap().push(id.clone());
                    if id == "rc-2" {
                        Err(anyhow::anyhow!("it lapsed"))
                    } else {
                        Ok(())
                    }
                })
            }));
        });
        let usage = trek.read(cx, |ws, _| ws.usage_now());
        assert_eq!(
            usage.picked,
            Some(false),
            "Trek picked the providers, the user didn't"
        );
        let codex = usage
            .providers
            .iter()
            .find(|p| p.agent.key == "codex")
            .expect("on the card");
        assert_eq!(
            codex
                .resets
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["rc-1", "rc-2"]
        );
        assert!(
            !codex.no_limits && codex.today.is_none(),
            "limits to show: no line about today"
        );
        let shown = trek.read(cx, |ws, _| ws.usage_shown().len());
        assert_eq!(
            usage.providers.len(),
            shown,
            "the card's providers, no more"
        );

        ask_later(&trek, cx, |reply| tr::HostRequest::UseReset {
            credit_id: "rc-1".into(),
            reply,
        })
        .await
        .unwrap();
        let left: Vec<String> = trek.read(cx, |ws, _| {
            ws.usage_now()
                .providers
                .into_iter()
                .flat_map(|p| p.resets)
                .map(|r| r.id)
                .collect()
        });
        assert_eq!(left, ["rc-2"], "spent, and gone from the list");
        let failed = ask_later(&trek, cx, |reply| tr::HostRequest::UseReset {
            credit_id: "rc-2".into(),
            reply,
        })
        .await;
        assert!(
            failed.unwrap_err().message.contains("it lapsed"),
            "the phone hears why"
        );
        let gone = ask(&trek, cx, |reply| tr::HostRequest::UseReset {
            credit_id: "rc-1".into(),
            reply,
        });
        assert_eq!(gone.unwrap_err().code, tr::ErrorCode::NotFound);
        assert_eq!(*spent.lock().unwrap(), ["rc-1", "rc-2"]);
    });
}

#[test]
fn queued_follow_ups_ride_in_the_row_and_the_phone_changes_or_drops_them() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.queued
                .push(trek_core::queue::Queued::new("then write the docs", vec![]));
            live.queued.push(trek_core::queue::Queued::new(
                "and open a PR",
                vec!["/tmp/shot.png".into()],
            ));
            let mut pause = trek_core::limit::Pause::new(
                "limit".into(),
                Some(ws.now() + 60_000),
                trek_core::limit::LimitScope::Session,
                0,
                true,
            );
            pause
                .queued
                .push(trek_core::limit::Queued::new("carry on", vec![]));
            ws.threads.iter_mut().find(|t| t.id == id).unwrap().paused = Some(pause);
            ws.threads_gen += 1;
        });
        let queued = row(&trek, cx, &id).queued;
        assert_eq!(
            queued
                .iter()
                .map(|q| (q.text.as_str(), q.images, q.reset))
                .collect::<Vec<_>>(),
            [
                ("then write the docs", 0, false),
                ("and open a PR", 1, false),
                ("carry on", 0, true)
            ]
        );

        ask(
            &trek,
            cx,
            queue_action(
                &id,
                1,
                false,
                "and open a PR",
                tr::QueueAction::Edit {
                    text: "and open a draft PR".into(),
                },
            ),
        )
        .unwrap();
        let taken = ask(
            &trek,
            cx,
            queue_action(
                &id,
                0,
                false,
                "then write the docs",
                tr::QueueAction::Remove,
            ),
        )
        .unwrap();
        assert_eq!(
            taken.as_deref(),
            Some("then write the docs"),
            "a dropped message comes back for the composer"
        );
        let live: Vec<(String, usize)> = trek.read(cx, |ws, _| {
            ws.live[&id]
                .queued
                .iter()
                .map(|q| (q.text.clone(), q.images.len()))
                .collect()
        });
        assert_eq!(
            live,
            [("and open a draft PR".to_string(), 1)],
            "changed in place, its photo kept"
        );
        // The queue moved on: what the phone showed at that place isn't there any more.
        let stale = ask(
            &trek,
            cx,
            queue_action(
                &id,
                0,
                false,
                "then write the docs",
                tr::QueueAction::Remove,
            ),
        );
        assert_eq!(stale.unwrap_err().code, tr::ErrorCode::Conflict);

        // The one waiting for the reset: words can't go, there's nothing else to send.
        let empty = ask(
            &trek,
            cx,
            queue_action(
                &id,
                0,
                true,
                "carry on",
                tr::QueueAction::Edit { text: " ".into() },
            ),
        );
        assert_eq!(empty.unwrap_err().code, tr::ErrorCode::BadRequest);
        ask(
            &trek,
            cx,
            queue_action(
                &id,
                0,
                true,
                "carry on",
                tr::QueueAction::Edit {
                    text: "carry on, then summarise".into(),
                },
            ),
        )
        .unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.pause(&id).unwrap().queued[0].text.clone()),
            "carry on, then summarise"
        );
        ask(
            &trek,
            cx,
            queue_action(
                &id,
                0,
                true,
                "carry on, then summarise",
                tr::QueueAction::Remove,
            ),
        )
        .unwrap();
        assert!(trek.read(cx, |ws, _| ws.pause(&id).unwrap().queued.is_empty()));
        assert_eq!(row(&trek, cx, &id).queued.len(), 1);
    });
}

#[test]
fn the_phone_sends_a_queued_message_now_and_sees_which_an_agent_sent() {
    use common::Trek;
    use gpui_kit::TestAppContext;
    use trek_core::queue::{Queued, Sender};
    use trek_core::store::Item;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:long 600s");
        let tid = id.clone();
        trek.wait(cx, "the turn to be under way", move |ws| {
            ws.turn_running(&tid)
                && ws.live[&tid]
                    .items
                    .iter()
                    .any(|i| matches!(i, Item::Tool { .. }))
        })
        .await;
        let from = Sender {
            thread: "another".into(),
            name: "Plan the release".into(),
        };
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.queued
                .push(Queued::sent_by(from.clone(), "Skip the docs."));
            live.queued.push(Queued::new("then open a PR", vec![]));
            live.queued
                .push(Queued::from_peer(from, "Keep the old parser."));
            ws.threads_gen += 1;
        });
        let rows = |trek: &Trek, cx: &mut TestAppContext| -> Vec<(String, Option<String>)> {
            (row(trek, cx, &id).queued.into_iter())
                .map(|q| (q.text, q.from))
                .collect()
        };
        let theirs = |text: &str| (text.to_string(), Some("Plan the release".to_string()));
        assert_eq!(
            rows(&trek, cx),
            [
                theirs("Skip the docs."),
                ("then open a PR".to_string(), None),
                theirs("Keep the old parser.")
            ]
        );
        // An agent's words aren't the phone's to change.
        let edit = tr::QueueAction::Edit {
            text: "Do the docs.".into(),
        };
        let refused = ask(
            &trek,
            cx,
            queue_action(&id, 0, false, "Skip the docs.", edit),
        );
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::Conflict);
        // Sent into the running turn, the others left in line.
        ask(
            &trek,
            cx,
            queue_action(&id, 1, false, "then open a PR", tr::QueueAction::Send),
        )
        .unwrap();
        assert_eq!(
            rows(&trek, cx),
            [theirs("Skip the docs."), theirs("Keep the old parser.")]
        );
        assert!(
            (trek.items(cx, &id).iter())
                .any(|i| matches!(i, Item::User { text, .. } if text == "then open a PR"))
        );
        // Sent twice (a slow network), it isn't there the second time.
        let again = ask(
            &trek,
            cx,
            queue_action(&id, 1, false, "then open a PR", tr::QueueAction::Send),
        );
        assert_eq!(again.unwrap_err().code, tr::ErrorCode::Conflict);
        // Dropped, an agent's doesn't come back for the phone's composer.
        let dropped = ask(
            &trek,
            cx,
            queue_action(&id, 0, false, "Skip the docs.", tr::QueueAction::Remove),
        );
        assert_eq!(dropped.unwrap(), None);
        assert_eq!(rows(&trek, cx), [theirs("Keep the old parser.")]);
        // One from a thread that didn't start this one goes by the words the phone shows too.
        let dropped = ask(
            &trek,
            cx,
            queue_action(
                &id,
                0,
                false,
                "Keep the old parser.",
                tr::QueueAction::Remove,
            ),
        );
        assert_eq!(dropped.unwrap(), None);
        assert!(rows(&trek, cx).is_empty());
    });
}

#[test]
fn a_message_s_images_go_to_the_phone_scaled_down() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // A wide screenshot, with a transparent corner.
        let mut image = image::RgbaImage::from_pixel(3000, 1000, image::Rgba([40, 90, 200, 255]));
        image.put_pixel(0, 0, image::Rgba([0, 0, 0, 0]));
        let mut png = std::io::Cursor::new(vec![]);
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let upload = tr::ImageUpload {
            mime: "image/png".into(),
            data: tr::base64(&png.into_inner()),
        };
        ask(&trek, cx, |reply| tr::HostRequest::Send {
            req: tr::SendRequest {
                thread_id: id.clone(),
                text: "look".into(),
                mode: None,
                images: vec![upload],
                consult: None,
                files: vec![],
                shows_steers: false,
            },
            reply,
        })
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let ix = trek
            .items(cx, &id)
            .iter()
            .rposition(|i| matches!(i, trek_core::store::Item::User { text, .. } if text == "look"))
            .unwrap();
        let get = |index: u32, max_px: Option<u32>| {
            let req = tr::AttachmentRequest {
                thread_id: id.clone(),
                item_id: format!("i{ix}"),
                index,
                max_px,
                long: Some(tr::LongPicture::Top),
            };
            move |reply| tr::HostRequest::Attachment { req, reply }
        };
        let thumb = ask_later(&trek, cx, get(0, Some(512))).await.unwrap();
        assert_eq!(
            (thumb.width, thumb.height, thumb.mime.as_str()),
            (512, 171, "image/jpeg")
        );
        let bytes = base64_decode(&thumb.data);
        assert!(bytes.starts_with(&[0xFF, 0xD8, 0xFF]), "a JPEG");
        let full = ask_later(&trek, cx, get(0, Some(100_000))).await.unwrap();
        assert_eq!(full.width, tr::MAX_ATTACHMENT_PX, "capped");
        let missing = ask_later(&trek, cx, get(3, None)).await;
        assert_eq!(missing.unwrap_err().code, tr::ErrorCode::NotFound);
        let not_a_message = ask_later(&trek, cx, |reply| tr::HostRequest::Attachment {
            req: tr::AttachmentRequest {
                thread_id: id.clone(),
                item_id: format!("i{}", ix + 1),
                index: 0,
                max_px: None,
                long: None,
            },
            reply,
        })
        .await;
        assert_eq!(not_a_message.unwrap_err().code, tr::ErrorCode::NotFound);
    });
}

fn base64_decode(s: &str) -> Vec<u8> {
    tr::ImageUpload {
        mime: String::new(),
        data: s.into(),
    }
    .decode()
    .map(|(b, _)| b)
    .unwrap_or_default()
}

#[test]
fn background_tasks_show_their_output_and_stop_from_the_phone() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:server");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let tasks = row(&trek, cx, &id).background_tasks;
        assert_eq!(tasks.len(), 1, "{tasks:?}");
        let task = tasks[0].clone();
        assert!(
            task.readable && task.stoppable && !task.stopping && task.since.is_some(),
            "{task:?}"
        );
        assert_eq!(task.kind, tr::BackgroundKind::Shell);

        let (thread_id, task_id) = (id.clone(), task.id.clone());
        let out = ask_later(&trek, cx, move |reply| tr::HostRequest::BackgroundOutput {
            thread_id,
            task_id,
            reply,
        })
        .await
        .unwrap();
        assert!(
            out.output.as_deref().is_some_and(|o| !o.trim().is_empty()),
            "the end of what it printed: {out:?}"
        );

        let (thread_id, task_id) = (id.clone(), task.id.clone());
        ask(&trek, cx, move |reply| tr::HostRequest::StopBackground {
            thread_id,
            task_id,
            reply,
        })
        .unwrap();
        trek.wait(cx, "the server to stop", |ws| {
            ws.live
                .values()
                .all(|l| l.background_work().next().is_none())
        })
        .await;
        assert!(row(&trek, cx, &id).background_tasks.is_empty());
        let (thread_id, task_id) = (id.clone(), task.id.clone());
        let gone = ask(&trek, cx, move |reply| tr::HostRequest::StopBackground {
            thread_id,
            task_id,
            reply,
        });
        assert_eq!(gone.unwrap_err().code, tr::ErrorCode::NotFound);
    });
}

/// An answer streaming had every thread's row built again at each tick. Now its own is, and those of
/// the threads above it, which tell of their sub-agents.
#[test]
fn an_answer_streaming_has_only_its_own_row_and_its_parents_built() {
    use trek_app::remote::tests::ROWS_BUILT;
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| ws.start_test_remote());
        let mut ids = vec![];
        for text in ["parent", "child", "another"] {
            trek.update(cx, |ws, cx| ws.new_thread(cx));
            let id = trek.send(cx, text);
            trek.wait_done(cx, &id, RunState::Idle).await;
            ids.push(id);
        }
        trek.update(cx, |ws, _| {
            let child = ws.threads.iter_mut().find(|t| t.id == ids[1]).unwrap();
            child.parent_id = Some(ids[0].clone());
            ws.threads_gen += 1;
        });
        let built = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            ROWS_BUILT.with(|r| r.borrow_mut().clear());
            trek.update(cx, |ws, cx| ws.push_remote(false, cx));
            ROWS_BUILT.with(|r| r.borrow().clone())
        };
        let more = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, id: &str| {
            trek.update(cx, |ws, _| ws.live.get_mut(id).unwrap().revision += 1);
        };
        // Every row is built again every four seconds: one of two tries is between those.
        let between = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, id: &str| {
            (0..2)
                .map(|_| {
                    built(trek, cx);
                    more(trek, cx, id);
                    built(trek, cx)
                })
                .min_by_key(Vec::len)
                .unwrap()
        };
        assert_eq!(between(&trek, cx, &ids[2]), [ids[2].clone()]);
        assert_eq!(
            between(&trek, cx, &ids[1]),
            [ids[1].clone(), ids[0].clone()]
        );
        // A phone that leaves one transcript and opens another between two ticks has them all built:
        // the one it opened may be in no list.
        let watch = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, id: &str| {
            trek.update(cx, |ws, cx| {
                ws.remote.as_mut().unwrap().watched.clear();
                _ = ws.remote_transcript(id, None, None, cx);
            });
        };
        watch(&trek, cx, &ids[0]);
        built(&trek, cx);
        watch(&trek, cx, &ids[1]);
        assert!(built(&trek, cx).len() >= ids.len());
        // What it says still goes: the parent's row tells of a child that asks.
        built(&trek, cx);
        trek.update(cx, |ws, _| {
            let child = ws.threads.iter_mut().find(|t| t.id == ids[1]).unwrap();
            child.run_state = RunState::NeedsYou;
        });
        more(&trek, cx, &ids[1]);
        built(&trek, cx);
        let row = trek.read(cx, |ws, _| {
            ws.remote.as_ref().unwrap().sent[&ids[0]].clone()
        });
        assert_eq!(row.needs_thread.as_ref(), Some(&ids[1]));
    });
}

/// How long a tick takes with many threads and a phone connected (run with `--ignored --nocapture`).
#[test]
#[ignore]
fn timing_of_a_tick_with_many_threads() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, cx| {
            for n in 0..200 {
                let agent =
                    [trek_core::AgentId::ClaudeCode, trek_core::AgentId::Codex][n % 2].clone();
                let level = trek_core::HandHolding::Supervised;
                let mut t = (ws.store)
                    .create_thread(None, agent, None, trek_core::Effort::Medium, level)
                    .unwrap();
                t.title = format!("Thread {n}");
                ws.store.save_thread(&t).unwrap();
            }
            ws.reload(cx);
            ws.start_test_remote();
        });
        for (label, streams) in [("idle", false), ("an answer streaming", true)] {
            let mut took = std::time::Duration::ZERO;
            for _ in 0..200 {
                trek.update(cx, |ws, cx| {
                    ws.live.get_mut(&id).unwrap().revision += u64::from(streams);
                    let t = std::time::Instant::now();
                    ws.push_remote_changes(cx);
                    took += t.elapsed();
                });
            }
            eprintln!("200 threads, {label}: {:?} a tick", took / 200);
        }
        let mut took = std::time::Duration::ZERO;
        for _ in 0..200 {
            trek.update(cx, |ws, cx| {
                let t = std::time::Instant::now();
                ws.push_remote(false, cx);
                took += t.elapsed();
            });
        }
        eprintln!("200 threads, idle, three ticks of four: {:?}", took / 200);
    });
}

/// A thread whose turn is over while a command it started still runs: its row says so at once,
/// the Stop pressed on the phone shows within a tick, and the row lets go once the task ends.
#[test]
fn a_command_running_after_the_turn_rides_on_the_row_until_it_ends() {
    use trek_app::remote::tests::ROWS_PUSHED;
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| ws.start_test_remote());
        let id = trek.send(cx, "mock:server");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let pushed = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            ROWS_PUSHED.with(|r| r.borrow_mut().clear());
            trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
            ROWS_PUSHED.with(|r| r.borrow().iter().rfind(|r| r.id == id).cloned())
        };
        let row = pushed(&trek, cx).expect("the row went to the phone");
        // Its turn is over, and nothing waits on a report: not "Waiting", but still running.
        assert_eq!(row.run_state, tr::RunState::Idle);
        assert_eq!(row.busy_in_background, Some(false));
        assert_eq!(row.background, vec!["npm run dev".to_string()]);
        let task = row
            .background_tasks
            .first()
            .expect("the task in full")
            .clone();
        assert_eq!(task.title, "npm run dev");
        assert!(
            task.since
                .is_some_and(|s| (s - trek_core::store::now_ms()).abs() < 60_000),
            "when it started: {task:?}"
        );
        assert!(task.stoppable && !task.stopping);

        // Stop, from the phone: the next tick says it's stopping, without waiting for the
        // every-few-seconds refresh.
        let (thread_id, task_id) = (id.clone(), task.id.clone());
        trek.update(cx, move |ws, cx| {
            ws.stop_background(&thread_id, &task_id, cx)
        });
        let stopping = pushed(&trek, cx).expect("the row again, at once");
        assert!(stopping.background_tasks[0].stopping, "{stopping:?}");

        trek.wait(cx, "the server to stop", |ws| {
            ws.live
                .values()
                .all(|l| l.background_work().next().is_none())
        })
        .await;
        let after = pushed(&trek, cx).expect("the row once it ended");
        assert!(after.background.is_empty() && after.background_tasks.is_empty());
        assert_eq!(after.busy_in_background, Some(false));
    });
}

#[test]
fn project_icons_go_to_the_phone_by_hash() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(row(&trek, cx, &id).project.icon, None, "a monogram");
        let (project_id, key) = trek.read(cx, |ws, _| {
            let p = ws.projects.iter().find(|p| p.path == trek.project).unwrap();
            (p.id.clone(), p.path.display().to_string())
        });
        let set_icon = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, icon: &str| {
            let (key, icon) = (key.clone(), icon.to_string());
            trek.update(cx, move |ws, _| {
                ws.settings.projects.entry(key).or_default().icon = Some(icon);
                ws.threads_gen += 1;
            });
        };
        let fetch = |project_id: &str| {
            let req = tr::IconRequest {
                agent: None,
                project_id: Some(project_id.to_string()),
                ..Default::default()
            };
            move |reply| tr::HostRequest::Icon { req, reply }
        };

        set_icon(&trek, cx, "lucide:rocket");
        let row_icon = row(&trek, cx, &id).project.icon.expect("an icon");
        let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        assert_eq!(
            snapshot
                .projects
                .iter()
                .find(|p| p.id == project_id)
                .unwrap()
                .icon
                .as_ref(),
            Some(&row_icon)
        );
        let icon = ask_later(&trek, cx, fetch(&project_id)).await.unwrap();
        assert_eq!(
            (icon.hash.as_str(), icon.template),
            (row_icon.as_str(), true),
            "a shape, drawn in the project's ink"
        );
        let png = image::load_from_memory(&base64_decode(&icon.png)).unwrap();
        assert_eq!((png.width(), png.height()), (96, 96));
        assert!(
            png.to_rgba8().pixels().any(|p| p.0[3] > 0),
            "something drawn"
        );

        // A picture of the user's own.
        let file = std::env::temp_dir().join(format!("trek-phone-icon-{}.png", std::process::id()));
        image::RgbaImage::from_pixel(300, 200, image::Rgba([200, 30, 30, 255]))
            .save(&file)
            .unwrap();
        set_icon(&trek, cx, &format!("file:{}", file.display()));
        let picture = row(&trek, cx, &id).project.icon.expect("an icon");
        assert_ne!(picture, row_icon, "another icon, another hash");
        let icon = ask_later(&trek, cx, fetch(&project_id)).await.unwrap();
        assert!(!icon.template);
        let png = image::load_from_memory(&base64_decode(&icon.png))
            .unwrap()
            .to_rgba8();
        assert_eq!(
            (png.width(), png.height(), png.get_pixel(48, 48).0),
            (96, 96, [200, 30, 30, 255]),
            "cropped to fill"
        );
        let _ = std::fs::remove_file(&file);

        // Agents the phone has logos for get none.
        let none = ask(&trek, cx, |reply| tr::HostRequest::Icon {
            req: tr::IconRequest {
                agent: Some("codex".into()),
                project_id: None,
                ..Default::default()
            },
            reply,
        });
        assert_eq!(none.unwrap_err().code, tr::ErrorCode::NotFound);
    });
}

#[test]
fn asides_are_marked_so_the_phone_offers_nothing_to_rewind_to() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        ask(&trek, cx, send(&id, "/permissions full")).unwrap();
        trek.update(cx, |ws, _| ws.start_test_remote());
        let t = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        let users: Vec<(String, bool)> = t
            .items
            .iter()
            .filter_map(|i| match &i.body {
                tr::ItemBody::User { aside, .. } => Some((i.id.clone(), *aside)),
                _ => None,
            })
            .collect();
        assert_eq!(
            users.iter().map(|(_, a)| *a).collect::<Vec<_>>(),
            [false, true],
            "the command Trek answered is an aside"
        );
        let refused = ask(
            &trek,
            cx,
            turn_action(&id, users[1].0.clone(), tr::TurnAction::Rewind, None),
        );
        assert_eq!(refused.unwrap_err().code, tr::ErrorCode::BadRequest);
        let wire = serde_json::to_value(&t.items.iter().find(|i| i.id == users[0].0).unwrap().body)
            .unwrap();
        assert!(
            wire.get("aside").is_none(),
            "a prompt says nothing more than before"
        );
    });
}

#[test]
fn projects_agents_and_full_access_reach_a_phone_connected_before_they_changed() {
    use trek_app::remote::tests::SNAPSHOTS_PUSHED;
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, _| ws.start_test_remote());
        let pushed = || SNAPSHOTS_PUSHED.with(|n| n.get());
        let tick = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            trek.update(cx, |ws, cx| ws.push_remote_changes(cx))
        };
        // The phone connected and read its snapshot: a tick has nothing more of it to send.
        let first = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        let start = pushed();
        tick(&trek, cx);
        assert_eq!(pushed(), start, "nothing changed");

        // Claude Code is found after the phone connected (Trek just launched): a new snapshot, once.
        assert!(
            !first
                .agents
                .iter()
                .any(|a| a.key == trek_core::AgentId::ClaudeCode.key())
        );
        trek.update(cx, |ws, _| {
            ws.agents.push(trek_core::detect::DetectedAgent {
                agent: trek_core::AgentId::ClaudeCode,
                name: "Claude Code".into(),
                path: None,
                version: None,
                availability: trek_core::detect::Availability::Ready,
                models: vec![],
                install_hint: None,
            })
        });
        // Looked at once a second: the ticks between leave it.
        trek.update(cx, |ws, cx| ws.push_remote(false, cx));
        assert_eq!(pushed(), start, "a tick that doesn't look");
        tick(&trek, cx);
        assert_eq!(pushed(), start + 1, "agents found");
        tick(&trek, cx);
        assert_eq!(pushed(), start + 1, "once");

        // A project added on the Mac, then Full access unlocked there.
        let project = common::new_project("added-later");
        trek.update(cx, |ws, cx| ws.add_project(project, cx));
        tick(&trek, cx);
        assert_eq!(pushed(), start + 2, "a project added");
        trek.update(cx, |ws, _| {
            ws.settings.permissions.full_access_unlocked = true
        });
        tick(&trek, cx);
        assert_eq!(pushed(), start + 3, "full access unlocked");

        let now = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        assert!(
            now.full_access
                && now
                    .agents
                    .iter()
                    .any(|a| a.key == trek_core::AgentId::ClaudeCode.key())
        );
        assert_eq!(now.projects.len(), first.projects.len() + 1);
        // A second phone reading its snapshot hides nothing from the first.
        tick(&trek, cx);
        assert_eq!(pushed(), start + 3);
    });
}

#[test]
fn a_phone_that_connected_before_the_mac_listened_is_sent_changes() {
    use std::sync::Arc;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        // A server as `start_remote` makes one (over TLS), and a phone pairing with it as soon as
        // it listens, before the Mac has subscribed to its notices.
        let rt = trek_core::runtime();
        let identity =
            tr::TlsIdentity::load_or_create(&common::new_project("phone-tls"), "Test Mac").unwrap();
        let fingerprint = identity.fingerprint.clone();
        let mut config = tr::ServerConfig::new(tr::HostInfo {
            id: "test".into(),
            name: "Test Mac".into(),
            version: "0".into(),
        });
        config.bind = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
        config.tls = Some(identity);
        let (host, requests) = tr::ChannelHost::new();
        rt.spawn(async move {
            while let Ok(req) = requests.recv().await {
                if let tr::HostRequest::Snapshot { reply } = req {
                    let _ = reply.send(Ok(tr::Snapshot::default()));
                }
            }
        });
        let handle = rt
            .block_on(tr::RemoteServer::start(config, Arc::new(host)))
            .unwrap();
        let code = handle.pairing_offer().code;
        let route = handle.local_addr().to_string();
        let phone = {
            let _rt = rt.enter();
            tr::client::Client::connect(
                vec![route],
                &fingerprint,
                tr::client::Auth::Pair {
                    code,
                    device_id: "early-phone".into(),
                    device_name: "iPhone".into(),
                },
            )
            .unwrap()
        };
        let deadline = std::time::Instant::now() + common::REAL_TIME_LIMIT;
        while handle.connected_devices().is_empty() {
            assert!(
                std::time::Instant::now() < deadline,
                "the phone never connected"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // Its `Connected` notice went to no one; the server knows it's there.
        let remote = trek_app::remote::Remote::new(
            handle,
            Default::default(),
            String::new(),
            vec![],
            (0, trek_core::settings::Reach::Wifi),
            None,
            vec![],
        );
        assert!(
            remote.connected.contains("early-phone"),
            "{:?}",
            remote.connected
        );
        trek.update(cx, |ws, cx| {
            ws.remote = Some(remote);
            ws.push_remote_changes(cx);
        });
        assert!(
            trek.read(cx, |ws, _| ws
                .remote
                .as_ref()
                .unwrap()
                .sent
                .contains_key(&id)),
            "rows go to it"
        );
        phone.close();
        trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().handle.shutdown());
    });
}

#[test]
fn the_reach_setting_decides_per_connection() {
    use trek_app::remote::link::{LinkPolicy, Via, via};
    use trek_core::settings::Reach;
    let ip = |s: &str| -> std::net::IpAddr { s.parse().unwrap() };
    let tailscale = Some("100.101.1.2".parse().unwrap());
    let (lan_mac, ts_mac) = (ip("192.168.1.2"), ip("100.101.1.2"));
    // Which network a connection came over, from both ends.
    assert_eq!(via(ip("192.168.1.30"), lan_mac, tailscale), Via::Wifi);
    assert_eq!(
        via(
            ip("::ffff:192.168.1.30"),
            ip("::ffff:192.168.1.2"),
            tailscale
        ),
        Via::Wifi,
        "as a dual-stack socket sees IPv4"
    );
    assert_eq!(via(ip("100.88.7.6"), ts_mac, tailscale), Via::Tailnet);
    assert_eq!(
        via(ip("fd7a:115c:a1e0::5"), ip("fd7a:115c:a1e0::9"), tailscale),
        Via::Tailnet
    );
    assert_eq!(via(ip("127.0.0.1"), ip("127.0.0.1"), None), Via::ThisMac);
    assert_eq!(via(ip("fe80::1c2b"), ip("fe80::1"), None), Via::Wifi);
    assert_eq!(
        via(ip("2a02:1:2:3::99"), ip("2a02:1:2:3::5"), None),
        Via::Wifi,
        "IPv6 on this Mac's own /64"
    );
    assert_eq!(
        via(ip("2a02:9:9:9::99"), ip("2a02:1:2:3::5"), None),
        Via::Elsewhere,
        "IPv6 from another network"
    );
    assert_eq!(via(ip("8.8.8.8"), lan_mac, tailscale), Via::Elsewhere);
    // A carrier's shared addresses (a hotspot, an ISP) aren't the tailnet: only Tailscale's own is.
    assert_eq!(
        via(ip("100.72.3.9"), ip("100.72.3.4"), tailscale),
        Via::Elsewhere
    );
    assert_eq!(
        via(ip("100.88.7.6"), ts_mac, None),
        Via::Elsewhere,
        "Tailscale gone: its old address is no one's"
    );
    // Reaching the tailnet address from the Wi-Fi isn't coming over the tailnet.
    assert_eq!(via(ip("192.168.1.30"), ts_mac, tailscale), Via::Elsewhere);

    // "Wi-Fi": the local network and the tailnet (a phone paired at home finds the Mac away
    // from it), never the internet.
    let wifi = LinkPolicy {
        reach: Reach::Wifi,
        tailscale,
    };
    assert!(
        wifi.admits(ip("192.168.1.30"), lan_mac)
            && wifi.admits(ip("100.88.7.6"), ts_mac)
            && wifi.admits(ip("127.0.0.1"), ip("127.0.0.1"))
    );
    assert!(
        !wifi.admits(ip("8.8.8.8"), lan_mac) && !wifi.admits(ip("100.72.3.9"), ip("100.72.3.4"))
    );
    // "Tailscale": the tailnet alone. A phone on the same Wi-Fi is refused.
    let tailnet = LinkPolicy {
        reach: Reach::Tailscale,
        tailscale,
    };
    assert!(
        tailnet.admits(ip("100.88.7.6"), ts_mac)
            && tailnet.admits(ip("127.0.0.1"), ip("127.0.0.1"))
    );
    assert!(
        !tailnet.admits(ip("192.168.1.30"), lan_mac)
            && !tailnet.admits(ip("fe80::1c2b"), ip("fe80::1"))
            && !tailnet.admits(ip("8.8.8.8"), lan_mac)
    );
}

#[test]
fn a_phone_on_the_usb_cable_is_let_in_and_said_to_come_by_link_local() {
    use trek_app::remote::link::{LinkPolicy, Via, describe, via};
    use trek_core::settings::Reach;
    let ip = |s: &str| -> std::net::IpAddr { s.parse().unwrap() };
    // The iPhone USB link on this Mac (`en7`): fe80::8bd:468e:5454:604a and 169.254.209.17.
    let (mac6, mac4) = (ip("fe80::8bd:468e:5454:604a"), ip("169.254.209.17"));
    let (phone6, phone4) = (ip("fe80::1c:42ff:fe8a:1234"), ip("169.254.40.9"));
    assert_eq!(via(phone6, mac6, None), Via::Wifi);
    assert_eq!(via(phone4, mac4, None), Via::Wifi);
    let wifi = LinkPolicy {
        reach: Reach::Wifi,
        tailscale: Some("100.120.68.5".parse().unwrap()),
    };
    assert!(wifi.admits(phone6, mac6) && wifi.admits(phone4, mac4));
    assert_eq!(
        describe(phone6, mac6, None, Some("en7")),
        "link-local (USB cable or Wi-Fi) on en7"
    );
    assert_eq!(
        describe(ip("10.220.61.40"), ip("10.220.61.2"), None, Some("en0")),
        "local network on en0"
    );
    assert_eq!(
        describe(
            ip("100.88.7.6"),
            ip("100.120.68.5"),
            Some("100.120.68.5".parse().unwrap()),
            Some("utun4")
        ),
        "Tailscale on utun4"
    );
    assert_eq!(
        describe(ip("8.8.8.8"), ip("10.220.61.2"), None, None),
        "elsewhere"
    );
}

#[test]
fn the_tailnet_lists_its_other_devices() {
    let status = r#"{"Self":{"UserID":7,"OS":"macOS"},"User":{"7":{"LoginName":"dokyit@"}},"Peer":{
        "k1":{"HostName":"W-Desk","DNSName":"w-desk.tail1234.ts.net.","OS":"windows","Online":true,
              "TailscaleIPs":["100.77.1.2","fd7a:115c:a1e0::4"]}}}"#;
    let tailnet = trek_app::remote::Tailnet::parse(status).unwrap();
    assert_eq!(tailnet.peers.len(), 1);
    let peer = &tailnet.peers[0];
    assert_eq!(
        (peer.host_name.as_str(), peer.dns_name.as_str(), peer.online),
        ("W-Desk", "w-desk.tail1234.ts.net.", true)
    );
    assert_eq!(
        peer.ips,
        vec![
            "100.77.1.2".parse::<std::net::IpAddr>().unwrap(),
            "fd7a:115c:a1e0::4".parse().unwrap()
        ]
    );
}

/// A server as `start_remote` makes one (over TLS, its reach policy in front), on the loopback,
/// told to give phones `addresses`' routes; its fingerprint.
fn tls_remote(
    addresses: trek_app::remote::Addresses,
    answer: impl Fn(tr::HostRequest) + Send + 'static,
) -> (trek_app::remote::Remote, String) {
    use std::sync::{Arc, Mutex};
    let rt = trek_core::runtime();
    let identity =
        tr::TlsIdentity::load_or_create(&common::new_project("link-tls"), "Test Mac").unwrap();
    let fingerprint = identity.fingerprint.clone();
    let reach = trek_core::settings::Reach::Wifi;
    let policy = Arc::new(Mutex::new(trek_app::remote::link::LinkPolicy {
        reach,
        tailscale: addresses.tailscale,
    }));
    let (host, requests) = tr::ChannelHost::new();
    let host = Arc::new(host);
    rt.spawn(async move {
        while let Ok(req) = requests.recv().await {
            answer(req);
        }
    });
    // A free port, found by binding and letting go of it: another test may take it in between,
    // so a server that can't bind it tries another.
    let mut tries = 0;
    let (handle, port, routes) = loop {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let routes = trek_app::remote::remote_routes(&addresses, reach, port).unwrap();
        let mut config = tr::ServerConfig::new(tr::HostInfo {
            id: "test".into(),
            name: "Test Mac".into(),
            version: "0".into(),
        });
        config.bind = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        config.tls = Some(identity.clone());
        config.advertise = Some(routes[0].clone());
        config.routes = routes.clone();
        config.admit = Some({
            let policy = policy.clone();
            tr::Admission::new(move |peer, local| {
                policy.lock().unwrap().admits(peer.ip(), local.ip())
            })
        });
        match rt.block_on(tr::RemoteServer::start(config, host.clone())) {
            Ok(handle) => break (handle, port, routes),
            Err(e) if tries < 5 => {
                tries += 1;
                eprintln!("port {port} taken meanwhile ({e}); another");
            }
            Err(e) => panic!("no port to serve on: {e}"),
        }
    };
    let mut remote = trek_app::remote::Remote::new(
        handle,
        addresses,
        routes[0].clone(),
        routes,
        (port, reach),
        None,
        vec![],
    );
    remote.policy = policy;
    (remote, fingerprint)
}

/// The next event from a phone, waiting in real time.
fn next_event(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<tr::client::Event>,
) -> tr::client::Event {
    trek_core::runtime()
        .block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(10), events.recv()).await
        })
        .expect("an event in time")
        .expect("the phone's events")
}

#[test]
fn the_mac_moving_networks_keeps_its_phones_and_tells_them_the_new_address() {
    use trek_app::remote::{Addresses, link::Via};
    run(async |cx| {
        let trek = open(cx);
        let home = Addresses {
            lan: Some("192.168.1.2".parse().unwrap()),
            tailscale: None,
            tailnet: None,
        };
        let (remote, fingerprint) = tls_remote(home, |req| {
            if let tr::HostRequest::Snapshot { reply } = req {
                let _ = reply.send(Ok(tr::Snapshot::default()));
            }
        });
        let handle = remote.handle.clone();
        let port = handle.local_addr().port();
        assert_eq!(handle.routes(), [format!("192.168.1.2:{port}")]);
        trek.update(cx, |ws, _| ws.remote = Some(remote));

        let rt = trek_core::runtime();
        let code = handle.pairing_offer().code;
        let phone = {
            let _rt = rt.enter();
            tr::client::Client::connect(
                vec![handle.local_addr().to_string()],
                &fingerprint,
                tr::client::Auth::Pair {
                    code,
                    device_id: "phone".into(),
                    device_name: "iPhone".into(),
                },
            )
            .unwrap()
        };
        let mut events = phone.events().unwrap();
        let paired = match next_event(&mut events) {
            tr::client::Event::Connected { paired, .. } => paired,
            other => panic!("expected the phone to pair, got {other:?}"),
        };
        assert!(
            paired.routes.contains(&format!("192.168.1.2:{port}")),
            "{:?}",
            paired.routes
        );
        trek.update(cx, |ws, cx| {
            ws.remote_notice(
                tr::ServerNotice::Paired {
                    device_id: "phone".into(),
                    name: "iPhone".into(),
                },
                cx,
            )
        });

        // Another Wi-Fi, and Tailscale came up.
        let away = Addresses {
            lan: Some("10.0.0.7".parse().unwrap()),
            tailscale: Some("100.101.1.2".parse().unwrap()),
            tailnet: None,
        };
        trek.update(cx, |ws, cx| ws.remote_addresses_changed(away, cx));
        let told = vec![format!("10.0.0.7:{port}"), format!("100.101.1.2:{port}")];
        assert_eq!(handle.routes(), told, "the next welcome's");
        trek.read(cx, |ws, _| {
            let remote = ws.remote.as_ref().unwrap();
            assert_eq!(
                (remote.routes.clone(), remote.advertise.clone()),
                (told.clone(), told[0].clone())
            );
            assert_eq!(
                remote.handle.local_addr(),
                handle.local_addr(),
                "the same server"
            );
            assert_eq!(
                remote.policy.lock().unwrap().tailscale,
                Some("100.101.1.2".parse().unwrap()),
                "the tailnet is let in"
            );
        });

        // The phone that was connected still is: it's answered, and never heard it drop.
        let pong = rt.block_on(async {
            tokio::time::timeout(
                std::time::Duration::from_secs(10),
                phone.request(tr::ClientMessage::Ping),
            )
            .await
        });
        assert!(matches!(pong, Ok(Ok(tr::ServerMessage::Pong))), "{pong:?}");
        assert_eq!(*phone.state().borrow(), tr::client::State::Connected);
        assert!(
            events
                .try_recv()
                .into_iter()
                .all(|e| !matches!(e, tr::client::Event::Disconnected { .. }))
        );

        // One connecting now hears the new routes.
        let again = {
            let _rt = rt.enter();
            tr::client::Client::resume(&paired).unwrap()
        };
        let mut again_events = again.events().unwrap();
        match next_event(&mut again_events) {
            tr::client::Event::Connected { paired, .. } => assert!(
                told.iter().all(|r| paired.routes.contains(r)),
                "{:?}",
                paired.routes
            ),
            other => panic!("expected the phone to connect again, got {other:?}"),
        }

        // Settings › Phone can say how the link stands.
        let link = trek
            .read(cx, |ws, _| ws.phone_link())
            .expect("the server runs");
        assert_eq!(
            (link.listening, link.routes),
            (vec![handle.local_addr()], told)
        );
        assert_eq!(link.advertised_name, None, "a test server isn't announced");
        let last = link.last_connection.expect("a phone connected");
        assert_eq!(
            (
                last.device_id.as_str(),
                last.device_name.as_deref(),
                last.route,
                last.via
            ),
            (
                "phone",
                Some("iPhone"),
                handle.local_addr().to_string(),
                Via::ThisMac
            )
        );
        phone.close();
        again.close();
        handle.shutdown();
    });
}

#[test]
fn machine_info_says_what_this_machine_is() {
    run(async |cx| {
        let trek = open(cx);
        let info = ask_later(&trek, cx, |reply| tr::HostRequest::MachineInfo { reply })
            .await
            .unwrap();
        assert!(!info.name.trim().is_empty());
        assert_eq!(
            (info.platform.as_str(), info.trek_version.as_str()),
            (std::env::consts::OS, env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(info.home, trek_core::paths::home().display().to_string());
    });
}

/// A bare repo with one commit (`README.md`, "hello"), to clone from.
fn bare_repo() -> std::path::PathBuf {
    let work = common::new_project("clone-source");
    let git = |dir: &std::path::Path, args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(dir)
            .output()
            .expect("git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&work, &["init", "-q", "-b", "main"]);
    for (k, v) in [
        ("user.name", "t"),
        ("user.email", "t@t"),
        ("commit.gpgSign", "false"),
    ] {
        git(&work, &["config", k, v]);
    }
    std::fs::write(work.join("README.md"), "hello\n").unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "init"]);
    let bare = work.with_extension("git");
    git(
        &work,
        &["clone", "-q", "--bare", ".", bare.to_str().unwrap()],
    );
    bare
}

fn clone_request(
    url: &std::path::Path,
    folder: &std::path::Path,
    name: &str,
) -> tr::CloneProjectRequest {
    tr::CloneProjectRequest {
        url: url.display().to_string(),
        folder: folder.display().to_string(),
        name: name.into(),
    }
}

#[test]
fn a_clone_is_registered_as_a_project() {
    use std::sync::{Arc, Mutex};
    run(async |cx| {
        let trek = open(cx);
        let source = bare_repo();
        let folder = common::new_project("clones").join("nested").join("cloned");
        let lines = Arc::new(Mutex::new(Vec::new()));
        let progress = {
            let lines = lines.clone();
            tr::CloneProgress::new(folder.display().to_string(), move |msg| {
                lines.lock().unwrap().push(msg)
            })
        };
        let req = clone_request(&source, &folder, "From another Mac");
        let route = trek.read(cx, |ws, _| ws.route.clone());
        let id = ask_later(&trek, cx, |reply| tr::HostRequest::CloneProject {
            req,
            progress,
            reply,
        })
        .await
        .unwrap();
        // git on Windows checks the file out with CRLF line endings by default.
        assert_eq!(
            std::fs::read_to_string(folder.join("README.md"))
                .unwrap()
                .replace("\r\n", "\n"),
            "hello\n"
        );
        trek.read(cx, |ws, _| {
            let project = ws.project(&id).expect("registered");
            assert_eq!(
                (project.path.clone(), project.name.as_str()),
                (common::canonical(&folder), "From another Mac")
            );
            assert!(
                ws.workspace_projects().iter().any(|p| p.id == id),
                "among the user's projects, offered to phones"
            );
            assert_eq!(ws.route, route, "this Mac's window stays where it was");
        });
        let lines = lines.lock().unwrap();
        assert!(
            lines.iter().any(|m| matches!(m, tr::ServerMessage::CloneProgress { line, .. } if line.starts_with("Cloning into"))),
            "git's output goes to the machine that asked: {lines:?}"
        );
    });
}

#[test]
fn a_clone_into_a_folder_with_files_in_it_is_refused() {
    run(async |cx| {
        let trek = open(cx);
        let source = bare_repo();
        let folder = common::new_project("occupied");
        std::fs::write(folder.join("notes.txt"), "mine\n").unwrap();
        let before = trek.read(cx, |ws, _| ws.projects.len());
        let req = clone_request(&source, &folder, "occupied");
        let progress = tr::CloneProgress::new(folder.display().to_string(), |_| {});
        let err = ask_later(&trek, cx, |reply| tr::HostRequest::CloneProject {
            req,
            progress,
            reply,
        })
        .await
        .unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::Conflict, "{err}");
        assert_eq!(
            std::fs::read_to_string(folder.join("notes.txt")).unwrap(),
            "mine\n",
            "left as it was"
        );
        assert!(!folder.join("README.md").exists());
        assert_eq!(
            trek.read(cx, |ws, _| ws.projects.len()),
            before,
            "nothing registered"
        );

        // A clone git can't make says what git said.
        let missing = common::new_project("nowhere").join("missing.git");
        let into = common::new_project("failed").join("x");
        let req = clone_request(&missing, &into, "x");
        let progress = tr::CloneProgress::new(into.display().to_string(), |_| {});
        let err = ask_later(&trek, cx, |reply| tr::HostRequest::CloneProject {
            req,
            progress,
            reply,
        })
        .await
        .unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::CloneFailed, "{err}");
        assert!(err.message.contains("fatal:"), "{err}");
    });
}

#[test]
fn put_files_writes_inside_the_project_and_never_through_a_symlink() {
    run(async |cx| {
        let trek = open(cx);
        let root = common::new_project("uploads");
        let id = trek
            .update(cx, |ws, cx| {
                ws.register_remote_project(&root, "Uploads", cx)
            })
            .unwrap();
        let file = |path: &str, bytes: &[u8], mode: u32| tr::FileUpload {
            path: path.into(),
            bytes: bytes.to_vec(),
            mode,
        };
        let files = vec![
            file(".env", b"KEY=1\n", 0o600),
            file("config/dev/local.toml", b"port = 1\n", 0o644),
        ];
        let project_id = id.clone();
        ask_later(&trek, cx, |reply| tr::HostRequest::PutFiles {
            project_id,
            files,
            reply,
        })
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join(".env")).unwrap(),
            "KEY=1\n"
        );
        assert_eq!(
            std::fs::read_to_string(common::join(&root, "config/dev/local.toml")).unwrap(),
            "port = 1\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(root.join(".env"))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        // The user's alone on both platforms (Windows has no mode to carry over).
        assert!(trek_private::is_private(&root.join(".env")).unwrap());
        // Again: replaced.
        let (project_id, files) = (id.clone(), vec![file(".env", b"KEY=2\n", 0o600)]);
        ask_later(&trek, cx, |reply| tr::HostRequest::PutFiles {
            project_id,
            files,
            reply,
        })
        .await
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join(".env")).unwrap(),
            "KEY=2\n"
        );

        // A path out of the project, or an unknown project, is refused whatever the server checked.
        let (project_id, files) = (id.clone(), vec![file("../escaped", b"x", 0o644)]);
        let err = ask_later(&trek, cx, |reply| tr::HostRequest::PutFiles {
            project_id,
            files,
            reply,
        })
        .await
        .unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::BadRequest, "{err}");
        assert!(!root.parent().unwrap().join("escaped").exists());
        let files = vec![file("a", b"x", 0o644)];
        let err = ask_later(&trek, cx, |reply| tr::HostRequest::PutFiles {
            project_id: "nope".into(),
            files,
            reply,
        })
        .await
        .unwrap_err();
        assert_eq!(err.code, tr::ErrorCode::NotFound);

        // A link to a file and one to a folder, inside the project, leading out of it. On Windows
        // the folder's is a junction, which needs no privilege; a file's symlink needs Developer
        // Mode or an elevated process (CI's is one), and that case is left out without either.
        let outside = common::new_project("outside");
        std::fs::write(outside.join("secret"), "untouched\n").unwrap();
        #[cfg(unix)]
        let file_linked = {
            std::os::unix::fs::symlink(outside.join("secret"), root.join("linked")).unwrap();
            std::os::unix::fs::symlink(&outside, root.join("out")).unwrap();
            true
        };
        #[cfg(windows)]
        let file_linked = {
            let windows = |p: &std::path::Path| p.to_string_lossy().replace('/', "\\");
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(windows(&root.join("out")))
                .arg(windows(&outside))
                .output()
                .unwrap();
            assert!(made.status.success(), "mklink /J: {made:?}");
            std::os::windows::fs::symlink_file(outside.join("secret"), root.join("linked")).is_ok()
        };
        {
            let paths = ["linked", "out/new", "out/secret"];
            for path in paths.into_iter().filter(|p| file_linked || *p != "linked") {
                // With a good file first: nothing is written when one can't be.
                let (project_id, files) = (
                    id.clone(),
                    vec![
                        file("first.txt", b"1", 0o644),
                        file(path, b"overwritten\n", 0o644),
                    ],
                );
                let err = ask_later(&trek, cx, |reply| tr::HostRequest::PutFiles {
                    project_id,
                    files,
                    reply,
                })
                .await
                .unwrap_err();
                assert_eq!(err.code, tr::ErrorCode::Conflict, "{path}: {err}");
                assert!(err.message.contains("symbolic link"), "{path}: {err}");
                assert!(!root.join("first.txt").exists(), "{path}");
            }
            assert_eq!(
                std::fs::read_to_string(outside.join("secret")).unwrap(),
                "untouched\n"
            );
            assert!(!outside.join("new").exists());
            assert!(
                !file_linked
                    || std::fs::symlink_metadata(root.join("linked"))
                        .unwrap()
                        .file_type()
                        .is_symlink(),
                "the link itself stays"
            );
        }
    });
}

fn media_req(
    id: &str,
    path: &str,
    max_px: Option<u32>,
    offset: u64,
) -> impl FnOnce(tr::Reply<tr::Media>) -> tr::HostRequest {
    let req = tr::MediaRequest {
        thread_id: id.to_string(),
        path: path.to_string(),
        max_px,
        long: None,
        offset,
        length: None,
    };
    move |reply| tr::HostRequest::Media { req, reply }
}

/// A page's full-length screenshot goes to the phone as the part it asks for: its top at the
/// width an answer shows, and all of it, no narrower, to be opened. A phone's screen, and a phone
/// that doesn't ask, get what they always did.
#[test]
fn a_long_picture_goes_to_the_phone_readable() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let picture = |name: &str, w, h| {
            image::RgbImage::from_pixel(w, h, image::Rgb([200, 40, 40]))
                .save(trek.project.join(name))
                .unwrap();
        };
        picture("page.png", 390, 4000);
        picture("screen.png", 590, 1278);
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.items.push(trek_core::store::Item::Assistant {
                text: "![page](page.png) and ![screen](screen.png)".into(),
            });
            live.revision += 1;
            ws.start_test_remote();
        });
        let get = async |cx: &mut gpui_kit::TestAppContext, path: &str, long| {
            let req = tr::MediaRequest {
                thread_id: id.clone(),
                path: path.into(),
                max_px: Some(1000),
                long,
                offset: 0,
                length: None,
            };
            let got = ask_later(&trek, cx, move |reply| tr::HostRequest::Media {
                req,
                reply,
            })
            .await
            .unwrap();
            (got.width.unwrap(), got.height.unwrap(), got.cut)
        };
        let (top, whole) = (tr::LongPicture::Top, tr::LongPicture::Whole);
        assert_eq!(get(cx, "page.png", Some(top)).await, (390, 390, true));
        assert_eq!(get(cx, "page.png", Some(whole)).await, (390, 4000, false));
        assert_eq!(get(cx, "page.png", None).await, (98, 1000, false));
        for long in [None, Some(top), Some(whole)] {
            let (w, h, cut) = get(cx, "screen.png", long).await;
            assert!((461..=462).contains(&w) && h == 1000 && !cut, "{w}×{h}");
        }
    });
}

#[test]
fn a_thread_s_files_go_to_the_phone_and_no_others() {
    use trek_core::store::{Item, ToolStatus};
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let project = trek.project.clone();
        std::fs::create_dir_all(project.join("out")).unwrap();
        image::RgbaImage::from_pixel(300, 100, image::Rgba([200, 40, 40, 255]))
            .save(project.join("out/shot.png"))
            .unwrap();
        let clip: Vec<u8> = (0..1_500_000u32).map(|n| (n % 251) as u8).collect();
        std::fs::write(project.join("clip.mov"), &clip).unwrap();
        std::fs::write(project.parent().unwrap().join("secret.txt"), b"no").unwrap();
        // What `watch_video` leaves: a manifest with a frame beside it.
        let scratch = project.join("watched");
        std::fs::create_dir_all(&scratch).unwrap();
        std::fs::write(scratch.join("f0.jpg"), b"frame").unwrap();
        let manifest = scratch.join(trek_core::media::MANIFEST);
        std::fs::write(
            &manifest,
            serde_json::json!({
                "source": "clip.mov",
                "video": project.join("clip.mov"),
                "duration": 12.5,
                "frames": [{"t": 0.0, "file": "f0.jpg"}, {"t": 1.0, "file": "gone.jpg"}],
            })
            .to_string(),
        )
        .unwrap();
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.items.push(Item::User {
                text: "what happens in @clip.mov".into(),
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            });
            // Another thread's agent names it too: only the user attaches one that way.
            let sender = trek_core::queue::Sender {
                thread: "t-9".into(),
                name: "Parser".into(),
            };
            live.items.push(Item::User {
                text: trek_core::queue::Queued::from_peer(sender, "Rename @clip.mov").text,
                images: vec![],
                at: None,
                resume: None,
                aside: false,
            });
            live.items.push(Item::Tool {
                id: "watch-1".into(),
                title: "mcp__trek-video__watch_video".into(),
                detail: "clip.mov".into(),
                output: format!("Watched clip.mov.\nManifest: {}", manifest.display()),
                status: ToolStatus::Done,
            });
            live.items.push(Item::Assistant {
                text: "Here it is: ![shot](out/shot.png), and [the clip](clip.mov).".into(),
            });
            live.revision += 1;
        });
        trek.update(cx, |ws, _| ws.start_test_remote());
        let t = ask_later(&trek, cx, transcript_req(&id, None, None))
            .await
            .unwrap();
        let videos = t
            .items
            .iter()
            .find_map(|i| match &i.body {
                tr::ItemBody::User { videos, .. } if !videos.is_empty() => Some(videos.clone()),
                _ => None,
            })
            .expect("the message's video");
        let theirs = t.items.iter().find_map(|i| match &i.body {
            tr::ItemBody::User {
                from: Some(name),
                text,
                videos,
                ..
            } => Some((name.as_str(), text.as_str(), videos.len())),
            _ => None,
        });
        assert_eq!(
            theirs,
            Some(("Parser", "From Parser:\n\nRename @clip.mov", 0))
        );
        assert!(
            videos.len() == 1
                && std::path::Path::new(&videos[0])
                    .file_name()
                    .and_then(|n| n.to_str())
                    == Some("clip.mov"),
            "{videos:?}"
        );
        let watch = t
            .items
            .iter()
            .find_map(|i| match &i.body {
                tr::ItemBody::Tool { watch: Some(w), .. } => Some(w.clone()),
                _ => None,
            })
            .expect("what it watched");
        assert_eq!(watch.duration, Some(12.5));
        assert_eq!(watch.frames.len(), 1, "a frame that's gone is left out");
        assert!(watch.video.as_deref().is_some_and(|v| {
            std::path::Path::new(&v)
                .file_name()
                .and_then(|n| n.to_str())
                == Some("clip.mov")
        }));

        // The answer's image, scaled down whole.
        let shot = ask_later(&trek, cx, media_req(&id, "out/shot.png", Some(120), 0))
            .await
            .unwrap();
        assert_eq!(
            (shot.mime.as_str(), shot.width, shot.height, shot.offset),
            ("image/jpeg", Some(120), Some(40), 0)
        );
        assert_eq!(shot.total, shot.bytes().unwrap().len() as u64);
        assert_eq!(shot.path, "out/shot.png", "as asked");
        // The message's video, in pieces, byte for byte.
        let first = ask_later(&trek, cx, media_req(&id, &videos[0], None, 0))
            .await
            .unwrap();
        assert_eq!(
            (first.mime.as_str(), first.total, first.width),
            ("video/quicktime", clip.len() as u64, None)
        );
        let mut got = first.bytes().unwrap();
        assert_eq!(got.len() as u64, tr::MAX_NOTE_FILE_CHUNK);
        let rest = ask_later(
            &trek,
            cx,
            media_req(&id, "clip.mov", None, got.len() as u64),
        )
        .await
        .unwrap();
        got.extend(rest.bytes().unwrap());
        assert_eq!(got, clip);
        // A frame the model saw.
        let frame = ask_later(&trek, cx, media_req(&id, &watch.frames[0].path, None, 0))
            .await
            .unwrap();
        assert_eq!(frame.bytes().unwrap(), b"frame");

        // Nothing else, however it's asked for.
        let secret = project.parent().unwrap().join("secret.txt");
        for path in [
            "/etc/hosts",
            "../secret.txt",
            secret.to_str().unwrap(),
            "out",
            "out/missing.png",
            &manifest.display().to_string(),
        ] {
            let refused = ask_later(&trek, cx, media_req(&id, path, None, 0))
                .await
                .unwrap_err();
            assert_eq!(
                (refused.code, refused.message.as_str()),
                (
                    tr::ErrorCode::NotFound,
                    "That file isn't part of this thread"
                ),
                "{path}"
            );
        }
        let elsewhere = ask_later(&trek, cx, media_req("no-such-thread", "clip.mov", None, 0))
            .await
            .unwrap_err();
        assert_eq!(elsewhere.code, tr::ErrorCode::NotFound);
    });
}

#[test]
fn the_limit_bar_the_context_card_and_the_confirm_card_from_the_phone() {
    use trek_core::store::Item;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());

        // Not paused: the limit bar's buttons have nothing to act on.
        for action in [
            tr::ThreadAction::ResumeAtReset,
            tr::ThreadAction::CancelResume,
            tr::ThreadAction::TryAgain,
            tr::ThreadAction::SnoozeUntilReset,
        ] {
            let refused = ask(&trek, cx, thread_action(&id, action)).unwrap_err();
            assert_eq!(refused.code, tr::ErrorCode::Conflict);
        }
        let r = row(&trek, cx, &id);
        assert!(r.pause.is_none() && !r.shares_folder);

        // The context card: no report yet, then the Mac's bar, whole.
        let card = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            let thread_id = id.clone();
            ask(trek, cx, |reply| tr::HostRequest::ContextCard {
                thread_id,
                reply,
            })
        };
        trek.update(cx, |ws, _| ws.live.get_mut(&id).unwrap().context = None);
        assert_eq!(card(&trek, cx).unwrap_err().code, tr::ErrorCode::NotFound);
        trek.update(cx, |ws, _| {
            ws.live.get_mut(&id).unwrap().context = Some((50_000, 200_000))
        });
        let c = card(&trek, cx).unwrap();
        assert_eq!((c.used, c.window), (50_000, 200_000));
        assert_eq!(
            c.parts.iter().map(|p| p.tokens).sum::<u64>(),
            c.window,
            "the segments fill the window"
        );
        let kinds: Vec<&str> = c.parts.iter().map(|p| p.kind.as_str()).collect();
        assert_eq!(kinds[kinds.len() - 2..], ["free", "reserved"]);
        assert_eq!(c.parts.last().unwrap().tokens, c.reserved);
        assert!(c.parts.iter().all(|p| !p.label.is_empty()));
        assert_eq!(c.compact, tr::CompactState::Ready);

        // The confirm card: no git here, so nothing to restore, in the Mac's words.
        let items = trek.items(cx, &id);
        let message = items
            .iter()
            .position(|i| matches!(i, Item::User { .. }))
            .unwrap();
        let end = items
            .iter()
            .position(|i| matches!(i, Item::TurnEnd { .. }))
            .unwrap();
        let preview = |item: usize, action: tr::TurnAction| {
            let req = tr::TurnPreviewRequest {
                thread_id: id.clone(),
                item_id: format!("i{item}"),
                action,
            };
            move |reply| tr::HostRequest::TurnPreview { req, reply }
        };
        let rewind = ask_later(&trek, cx, preview(message, tr::TurnAction::Rewind))
            .await
            .unwrap();
        assert_eq!(rewind.item_id, format!("i{message}"));
        assert_eq!(rewind.files, None);
        assert!(
            rewind
                .unavailable
                .as_deref()
                .is_some_and(|w| w.contains("isn't a git repository")),
            "{rewind:?}"
        );
        let undo = ask_later(&trek, cx, preview(end, tr::TurnAction::Undo))
            .await
            .unwrap();
        assert_eq!((undo.files, undo.recap), (None, rewind.recap));
        for (item, action, code) in [
            (end, tr::TurnAction::Rewind, tr::ErrorCode::BadRequest),
            (message, tr::TurnAction::Undo, tr::ErrorCode::BadRequest),
            (end, tr::TurnAction::Fork, tr::ErrorCode::BadRequest),
            (
                items.len() + 5,
                tr::TurnAction::Retry,
                tr::ErrorCode::NotFound,
            ),
        ] {
            let refused = ask_later(&trek, cx, preview(item, action))
                .await
                .unwrap_err();
            assert_eq!(refused.code, code, "{action:?} on i{item}");
        }

        // Compact now sends the agent's own `/compact`.
        ask(&trek, cx, thread_action(&id, tr::ThreadAction::Compact)).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(
            trek.items(cx, &id)
                .iter()
                .any(|i| matches!(i, Item::User { text, .. } if text == "/compact"))
        );

        // Paused at a limit: the bar's state rides in the row, and its buttons work.
        trek.send(cx, "mock:limit 5s");
        let thread = id.clone();
        trek.wait(cx, "the limit to pause the thread", move |ws| {
            ws.pause(&thread).is_some() && !ws.turn_running(&thread)
        })
        .await;
        let pause = row(&trek, cx, &id).pause.expect("the limit bar");
        assert!(pause.resets_at.is_some() && !pause.resume && !pause.wrapped);
        assert_eq!(card(&trek, cx).unwrap().compact, tr::CompactState::Busy);
        let refused = ask(&trek, cx, thread_action(&id, tr::ThreadAction::Compact)).unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::Conflict);
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::ResumeAtReset),
        )
        .unwrap();
        assert!(row(&trek, cx, &id).pause.unwrap().resume);
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::CancelResume),
        )
        .unwrap();
        assert!(!row(&trek, cx, &id).pause.unwrap().resume);
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::SnoozeUntilReset),
        )
        .unwrap();
        assert_eq!(row(&trek, cx, &id).snoozed_until, pause.resets_at);
        ask(&trek, cx, thread_action(&id, tr::ThreadAction::TryAgain)).unwrap();
        assert!(trek.read(cx, |ws, _| ws.pause(&id).is_none()));
    });
}

async fn wait_for_the_network(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, id: &str) {
    let thread = id.to_string();
    trek.wait(cx, "the thread to wait offline", move |ws| {
        ws.pause(&thread).is_some_and(|p| p.offline) && !ws.turn_running(&thread)
    })
    .await;
}

#[test]
fn a_phone_sees_a_thread_wait_for_the_network_and_can_try_or_stop() {
    run(async |cx| {
        let trek = common::open(cx);
        trek.update(cx, |ws, _| {
            ws.online_probe = Some(std::rc::Rc::new(|_| {
                let (tx, rx) = async_channel::bounded(1);
                let _ = tx.try_send(false);
                rx
            }))
        });
        let id = trek.send(cx, "mock:offline fix the parser");
        wait_for_the_network(&trek, cx, &id).await;
        // Its own words: not a usage limit, and nothing needed of the user.
        let r = row(&trek, cx, &id);
        assert!(r.offline_wait.is_some_and(|w| w.retries_at.is_some()));
        assert!(r.pause.is_none() && r.needs.is_none(), "{:?}", r.needs);

        // "Try now" goes at once (and fails: still no network).
        ask(&trek, cx, thread_action(&id, tr::ThreadAction::TryAgain)).unwrap();
        wait_for_the_network(&trek, cx, &id).await;
        let sent = trek
            .items(cx, &id)
            .iter()
            .filter(|i| matches!(i, trek_core::store::Item::User { .. }))
            .count();
        assert_eq!(sent, 1, "a retry adds no message");

        // "Stop" ends the wait.
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::CancelResume),
        )
        .unwrap();
        assert!(row(&trek, cx, &id).offline_wait.is_none());
        assert!(trek.read(cx, |ws, _| ws.pause(&id).is_none()));
    });
}

#[test]
fn a_phones_stop_on_an_offline_wait_stops_the_sub_agents_too() {
    use trek_app::workspace::TaskState;
    run(async |cx| {
        let trek = common::open(cx);
        trek.update(cx, |ws, _| {
            ws.online_probe = Some(std::rc::Rc::new(|_| {
                let (tx, rx) = async_channel::bounded(1);
                let _ = tx.try_send(false);
                rx
            }))
        });
        let id = trek.send(cx, "mock:delegate mock:long 600s");
        let parent = id.clone();
        trek.wait(
            cx,
            "a sub-agent at work, its parent's turn over",
            move |ws| {
                !ws.turn_running(&parent)
                    && ws
                        .children(&parent)
                        .first()
                        .is_some_and(|c| ws.task_state(&c.id) == TaskState::Running)
            },
        )
        .await;
        let child = trek.read(cx, |ws, _| ws.children(&id)[0].id.clone());
        trek.send(cx, "mock:offline fix the parser");
        wait_for_the_network(&trek, cx, &id).await;

        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::CancelResume),
        )
        .unwrap();
        let task = child.clone();
        trek.wait(cx, "the sub-agent to stop with it", move |ws| {
            ws.task_state(&task) == TaskState::Cancelled
        })
        .await;
    });
}

#[test]
fn a_message_goes_with_consultants_as_the_composer_sends_it() {
    use trek_core::store::Item;
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let consult = |with: Vec<String>| {
            let req = tr::SendRequest {
                thread_id: id.clone(),
                text: "Which cache is better?".into(),
                mode: None,
                images: vec![],
                consult: Some(tr::ConsultRequest {
                    with,
                    style: tr::ConsultStyle::Advise,
                    then: tr::ConsultThen::Report,
                    judge: None,
                }),
                files: vec![],
                shows_steers: false,
            };
            move |reply| tr::HostRequest::Send { req, reply }
        };
        for bad in [
            vec![],
            vec!["nonsense".into()],
            vec!["codex/no-such-model/high".into()],
        ] {
            let refused = ask(&trek, cx, consult(bad.clone())).unwrap_err();
            assert_eq!(refused.code, tr::ErrorCode::BadRequest, "{bad:?}");
        }
        let mock = common::mock();
        let (available, model) = trek.read(cx, |ws, _| {
            (
                ws.consult_unavailable(&mock).is_none(),
                ws.models_for(&mock).first().map(|m| m.id.clone()),
            )
        });
        assert!(available, "the mock agent consults");
        let model = model.expect("the mock agent's models");
        let key = format!("{}/{model}/high", mock.key());
        ask(&trek, cx, consult(vec![key])).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let sent = trek
            .items(cx, &id)
            .into_iter()
            .rev()
            .find_map(|i| match i {
                Item::User { text, .. } => Some(text),
                _ => None,
            })
            .unwrap();
        assert!(sent.contains("Which cache is better?"), "{sent}");
        assert!(
            sent.contains(&format!("agent \"{}\", model \"{model}\"", mock.key())),
            "{sent}"
        );
    });
}

/// One `upload_part` of `bytes` at `offset` of a `total`-byte file, answered off the main thread.
async fn upload_piece(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    id: &str,
    name: &str,
    total: u64,
    offset: u64,
    bytes: &[u8],
) -> tr::HostResult<tr::UploadProgress> {
    let req = tr::UploadPart {
        upload_id: id.into(),
        name: name.into(),
        total,
        offset,
        data: tr::base64(bytes),
        from: None,
        image: false,
    };
    ask_later(trek, cx, move |reply| tr::HostRequest::UploadPart {
        req,
        reply,
    })
    .await
}

/// `bytes` sent up as `name` in pieces of at most `piece` bytes; its upload id.
async fn upload(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    name: &str,
    bytes: &[u8],
    piece: usize,
) -> String {
    let id = uuid::Uuid::new_v4().to_string().to_uppercase();
    let total = bytes.len() as u64;
    if bytes.is_empty() {
        let got = upload_piece(trek, cx, &id, name, 0, 0, b"").await.unwrap();
        assert!(got.done);
        return id;
    }
    let mut offset = 0;
    for chunk in bytes.chunks(piece) {
        let got = upload_piece(trek, cx, &id, name, total, offset, chunk)
            .await
            .unwrap();
        offset += chunk.len() as u64;
        assert_eq!((got.received, got.done), (offset, offset == total));
    }
    id
}

/// The last message in thread `id`.
fn last_message(trek: &common::Trek, cx: &gpui_kit::TestAppContext, id: &str) -> String {
    trek.items(cx, id)
        .into_iter()
        .rev()
        .find_map(|i| match i {
            trek_core::store::Item::User { text, .. } => Some(text),
            _ => None,
        })
        .unwrap_or_default()
}

fn send_with_files(
    id: &str,
    text: &str,
    files: Vec<String>,
) -> impl FnOnce(tr::Reply<Option<tr::Open>>) -> tr::HostRequest {
    let req = tr::SendRequest {
        thread_id: id.to_string(),
        text: text.into(),
        mode: None,
        images: vec![],
        consult: None,
        files,
        shows_steers: false,
    };
    move |reply| tr::HostRequest::Send { req, reply }
}

#[test]
fn a_phone_s_file_comes_in_pieces_and_goes_with_the_message_as_a_mention() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;

        // Three pieces, the last one short; each answered with how far it got.
        let clip: Vec<u8> = (0..10u8).collect();
        let upload_id = upload(&trek, cx, "Clip of the bug.mov", &clip, 4).await;
        let dir = trek_app::remote::uploads::uploads_dir();
        assert!(
            !dir.join(format!("{}.part", upload_id.to_lowercase()))
                .exists(),
            "the part file became the file"
        );

        ask(
            &trek,
            cx,
            send_with_files(&id, "What breaks at 0:03?", vec![upload_id.clone()]),
        )
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let sent = last_message(&trek, cx, &id);
        let (said, mention) = sent
            .split_once(" @\"")
            .expect("a quoted mention: the path has spaces");
        assert_eq!(said, "What breaks at 0:03?");
        let path = std::path::PathBuf::from(mention.strip_suffix('"').unwrap());
        assert_eq!(path.parent(), Some(dir.as_path()));
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        assert!(
            name.starts_with("iPhone ") && name.ends_with(" Clip of the bug.mov"),
            "{name}"
        );
        assert_eq!(std::fs::read(&path).unwrap(), clip);
        // The Mac plays it under the message, as it does a video the composer mentions.
        assert_eq!(
            trek_core::media::mentioned_videos(&sent, None),
            vec![path.clone()]
        );

        // The same name again is kept apart; a new thread takes files too, after its words.
        let again = upload(&trek, cx, "Clip of the bug.mov", b"other", 4096).await;
        let empty = upload(&trek, cx, "empty.txt", b"", 4096).await;
        let project_id = trek.read(cx, |ws, _| {
            ws.projects
                .iter()
                .find(|p| p.path == trek.project)
                .unwrap()
                .id
                .clone()
        });
        let req = tr::NewThreadRequest {
            project_id,
            agent: common::mock().key(),
            model: None,
            text: "Read these".into(),
            worktree: false,
            effort: None,
            access: None,
            plan: false,
            fast: false,
            images: vec![],
            files: vec![again, empty.to_lowercase()],
            study: None,
        };
        let started = ask(&trek, cx, |reply| tr::HostRequest::NewThread { req, reply }).unwrap();
        trek.wait_done(cx, &started, RunState::Idle).await;
        let first = last_message(&trek, cx, &started);
        assert!(first.starts_with("Read these @\""), "{first}");
        let files = trek_core::media::mentioned_files(&first, None);
        assert_eq!(files.len(), 2, "{first}");
        assert_ne!(
            files[0].file_name(),
            path.file_name(),
            "a second file of the same name doesn't replace the first"
        );
        assert_eq!(std::fs::read(&files[0]).unwrap(), b"other");
        assert_eq!(std::fs::read(&files[1]).unwrap(), b"");
        // The ids stay good: a message that failed and is sent again finds them still.
        ask(&trek, cx, send_with_files(&id, "", vec![upload_id])).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(
            trek_core::media::mentioned_files(&last_message(&trek, cx, &id), None),
            vec![path]
        );
    });
}

async fn machine_piece(
    trek: &common::Trek,
    cx: &mut gpui_kit::TestAppContext,
    req: tr::UploadPart,
) -> tr::HostResult<tr::UploadProgress> {
    ask_later(trek, cx, move |reply| tr::HostRequest::UploadPart {
        req,
        reply,
    })
    .await
}

/// Another Trek's file (feature `machine_files`): kept under the machine's name, made safe, in
/// `uploads/`; the last piece's reply says where; a picture it sends as an image goes with the
/// message as one, and something sent as an image that isn't one is mentioned instead.
#[test]
fn another_machines_files_are_kept_under_its_name_and_its_pictures_go_as_images() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let dir = trek_app::remote::uploads::uploads_dir();
        let piece = |name: &str, from: &str, image: bool, bytes: &[u8]| {
            tr::UploadPart::piece(
                &tr::new_upload_id(),
                name,
                bytes.len() as u64,
                0,
                bytes,
                Some(from),
                image,
            )
        };
        // A name that tries to climb out, from a machine whose name does too.
        let clip = piece(
            "../../../../etc/724640981761510973.mov",
            "../W-Desk",
            false,
            b"movie",
        );
        let clip_id = clip.upload_id.clone();
        let got = machine_piece(&trek, cx, clip).await.unwrap();
        assert!(got.done);
        let kept = std::path::PathBuf::from(got.path.expect("where it's kept"));
        assert_eq!(kept.parent(), Some(dir.as_path()));
        let name = kept.file_name().unwrap().to_string_lossy().to_string();
        assert!(
            name.starts_with("W-Desk ") && name.ends_with(" 724640981761510973.mov"),
            "{name}"
        );
        assert_eq!(std::fs::read(&kept).unwrap(), b"movie");

        let mut png = vec![];
        image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            3,
            2,
            image::Rgba([1, 2, 3, 255]),
        ))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
        let shot = piece("shot.png", "W-Desk", true, &png);
        let shot_id = shot.upload_id.clone();
        let shot_at =
            std::path::PathBuf::from(machine_piece(&trek, cx, shot).await.unwrap().path.unwrap());
        // Says it's a picture, isn't one: mentioned like any file.
        let fake = piece("fake.png", "W-Desk", true, b"not a picture");
        let fake_id = fake.upload_id.clone();
        let fake_at =
            std::path::PathBuf::from(machine_piece(&trek, cx, fake).await.unwrap().path.unwrap());

        ask(
            &trek,
            cx,
            send_with_files(&id, "look", vec![clip_id, shot_id, fake_id]),
        )
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let (text, images) = trek
            .items(cx, &id)
            .into_iter()
            .rev()
            .find_map(|i| match i {
                trek_core::store::Item::User { text, images, .. } => Some((text, images)),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            trek_core::media::mentioned_files(&text, None),
            vec![kept, fake_at]
        );
        assert_eq!(images, [shot_at.display().to_string()]);
    });
}

#[test]
fn pieces_out_of_order_too_big_or_badly_named_are_refused() {
    run(async |cx| {
        let trek = open(cx);
        let id = uuid::Uuid::new_v4().to_string();
        let dir = trek_app::remote::uploads::uploads_dir();
        let part = dir.join(format!("{id}.part"));
        upload_piece(&trek, cx, &id, "a.txt", 12, 0, b"abcd")
            .await
            .unwrap();
        assert!(part.is_file());

        // A gap: refused, and the upload ends (the phone sends the file again).
        let gap = upload_piece(&trek, cx, &id, "a.txt", 12, 8, b"ijkl")
            .await
            .unwrap_err();
        assert_eq!(gap.code, tr::ErrorCode::BadRequest);
        assert!(
            gap.message.contains("next one starts at byte 4"),
            "{}",
            gap.message
        );
        assert!(!part.exists(), "what came of it is gone");
        let after = upload_piece(&trek, cx, &id, "a.txt", 12, 4, b"efgh")
            .await
            .unwrap_err();
        assert!(
            after.message.contains("send the file again"),
            "{}",
            after.message
        );

        // Over the size it said, over the most a file may be, a piece of another file.
        let id = uuid::Uuid::new_v4().to_string();
        let over = upload_piece(&trek, cx, &id, "a.txt", 3, 0, b"abcd")
            .await
            .unwrap_err();
        assert!(over.message.contains("past the end"), "{}", over.message);
        let huge = upload_piece(&trek, cx, &id, "a.mov", tr::MAX_UPLOAD + 1, 0, b"abcd")
            .await
            .unwrap_err();
        assert!(huge.message.contains("too big"), "{}", huge.message);
        upload_piece(&trek, cx, &id, "a.txt", 8, 0, b"abcd")
            .await
            .unwrap();
        let other = upload_piece(&trek, cx, &id, "b.txt", 8, 4, b"efgh")
            .await
            .unwrap_err();
        assert!(other.message.contains("another file"), "{}", other.message);

        // Names: nothing usable is refused; the rest is kept inside the folder, cleaned.
        for bad in ["../..", "\u{7}", " . ", ""] {
            let fresh = uuid::Uuid::new_v4().to_string();
            let refused = upload_piece(&trek, cx, &fresh, bad, 1, 0, b"x")
                .await
                .unwrap_err();
            assert_eq!(refused.code, tr::ErrorCode::BadRequest, "{bad:?}");
        }
        let refused = upload_piece(&trek, cx, "../../../etc/passwd", "a.txt", 1, 0, b"x")
            .await
            .unwrap_err();
        assert!(
            refused.message.contains("isn't an upload id"),
            "{}",
            refused.message
        );
        let sneaky = upload(&trek, cx, "../../.ssh/évil\u{0}\u{202E}hs.txt", b"x", 1).await;
        let thread = trek.send(cx, "a thread");
        trek.wait_done(cx, &thread, RunState::Idle).await;
        ask(&trek, cx, send_with_files(&thread, "see", vec![sneaky])).unwrap();
        trek.wait_done(cx, &thread, RunState::Idle).await;
        let kept = trek_core::media::mentioned_files(&last_message(&trek, cx, &thread), None);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].parent(), Some(dir.as_path()), "{kept:?}");
        assert!(
            kept[0].to_string_lossy().ends_with(" évilhs.txt"),
            "{kept:?}"
        );
    });
}

#[test]
fn a_message_naming_a_file_that_never_came_is_refused_and_not_sent() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let before = trek.items(cx, &id).len();
        let unknown = ask(
            &trek,
            cx,
            send_with_files(&id, "with a file", vec![uuid::Uuid::new_v4().to_string()]),
        )
        .unwrap_err();
        assert_eq!(unknown.code, tr::ErrorCode::BadRequest);
        assert!(
            unknown.message.contains("attach it again"),
            "{}",
            unknown.message
        );
        let junk = ask(
            &trek,
            cx,
            send_with_files(&id, "with a file", vec!["../../etc/passwd".into()]),
        )
        .unwrap_err();
        assert_eq!(junk.code, tr::ErrorCode::BadRequest);
        // Part-way up isn't finished.
        let partial = uuid::Uuid::new_v4().to_string();
        upload_piece(&trek, cx, &partial, "a.txt", 8, 0, b"abcd")
            .await
            .unwrap();
        let early = ask(
            &trek,
            cx,
            send_with_files(&id, "with a file", vec![partial]),
        )
        .unwrap_err();
        assert!(
            early.message.contains("hasn't finished"),
            "{}",
            early.message
        );
        assert_eq!(trek.items(cx, &id).len(), before, "nothing went");
    });
}

#[test]
fn part_files_a_day_old_are_swept_when_the_server_starts() {
    let dir = std::env::temp_dir().join(format!("trek-uploads-sweep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let old = dir.join("3f2504e0-4f89-11d3-9a0c-0305e82c3301.part");
    let fresh = dir.join("3f2504e0-4f89-11d3-9a0c-0305e82c3302.part");
    let kept = dir.join("iPhone 2026-11-08 at 10.00.00 clip.mov");
    for f in [&old, &fresh, &kept] {
        std::fs::write(f, b"x").unwrap();
    }
    let day_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 60 * 60);
    for f in [&old, &kept] {
        std::fs::File::options()
            .write(true)
            .open(f)
            .unwrap()
            .set_modified(day_ago)
            .unwrap();
    }
    assert_eq!(
        trek_app::remote::uploads::sweep_stale(&dir, trek_app::remote::uploads::STALE),
        1
    );
    assert!(!old.exists() && fresh.exists(), "only the stale part went");
    assert!(kept.exists(), "a finished file stays: a message names it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A question pending on the Mac, as a card, for `id`.
fn ask_a_question(ws: &mut trek_app::workspace::Workspace, id: &str, request_id: &str) {
    let live = ws.live.get_mut(id).unwrap();
    live.permissions
        .push(trek_app::workspace::PendingPermission {
            request_id: request_id.into(),
            title: Default::default(),
            detail: Default::default(),
            prompt: Some(trek_agents::Prompt::Questions(vec![
                trek_agents::Question {
                    question: "Skip postings for other graduation windows?".into(),
                    header: "Grad window".into(),
                    options: vec![("Skip those".into(), "Saves applications".into())],
                    multi: false,
                    secret: false,
                },
            ])),
            after_turn: false,
            call: None,
        });
    live.revision += 1;
}

fn question_state(t: &tr::Transcript, item_id: &str) -> Option<tr::QuestionState> {
    t.items
        .iter()
        .rev()
        .find(|i| i.id == item_id)
        .map(|i| match &i.body {
            tr::ItemBody::Question { state, .. } => *state,
            other => panic!("{item_id} isn't a question: {other:?}"),
        })
}

/// A question answered on the Mac while the phone was away reaches the phone as answered when it
/// catches up, whether the thread went unfollowed meanwhile (the close is noticed as it
/// subscribes) or was still followed (the close was pushed to a phone no longer listening).
#[test]
fn a_question_answered_on_the_mac_while_the_phone_was_away_closes_on_the_phone() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| {
            ask_a_question(ws, &id, "away");
            ws.start_test_remote();
        });
        let seen = ask(&trek, cx, transcript_req(&id, None, Some(10))).unwrap();
        assert_eq!(
            question_state(&seen, "raway"),
            Some(tr::QuestionState::Pending)
        );

        // The phone goes; the question is answered on the Mac.
        trek.update(cx, |ws, cx| {
            ws.remote_request(
                tr::HostRequest::Unwatch {
                    thread_id: id.clone(),
                },
                cx,
            )
        });
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.permissions.clear();
            live.revision += 1;
        });
        let back = ask(&trek, cx, transcript_req(&id, Some(seen.seq), Some(10))).unwrap();
        assert!(back.seq > seen.seq);
        assert_eq!(
            question_state(&back, "raway"),
            Some(tr::QuestionState::Resolved),
            "the card closes: {:?}",
            back.items.iter().map(|i| &i.id).collect::<Vec<_>>()
        );

        // Still followed (the phone was suspended, its socket not yet closed): the close goes
        // out on a tick that never reaches it, and its catch-up brings it.
        trek.update(cx, |ws, _| ask_a_question(ws, &id, "suspended"));
        trek.update(cx, |ws, cx| ws.push_remote_changes(cx));
        let open = ask(&trek, cx, transcript_req(&id, Some(back.seq), Some(10))).unwrap();
        assert_eq!(
            question_state(&open, "rsuspended"),
            Some(tr::QuestionState::Pending)
        );
        trek.update(cx, |ws, cx| {
            let live = ws.live.get_mut(&id).unwrap();
            live.permissions.clear();
            live.revision += 1;
            ws.push_remote_changes(cx);
        });
        let caught_up = ask(&trek, cx, transcript_req(&id, Some(open.seq), Some(10))).unwrap();
        assert_eq!(
            question_state(&caught_up, "rsuspended"),
            Some(tr::QuestionState::Resolved)
        );
        // Up to date already: nothing closed again.
        let again = ask(
            &trek,
            cx,
            transcript_req(&id, Some(caught_up.seq), Some(10)),
        )
        .unwrap();
        assert!(again.items.iter().all(|i| !i.id.starts_with('r')));
    });
}

fn side_chat(
    id: &str,
    text: Option<&str>,
) -> impl FnOnce(tr::Reply<tr::SideChat>) -> tr::HostRequest {
    let req = tr::SideChatRequest {
        thread_id: id.to_string(),
        text: text.map(str::to_string),
        images: vec![],
    };
    move |reply| tr::HostRequest::SideChat { req, reply }
}

#[test]
fn a_phone_starts_a_side_chat_beside_a_thread_and_finds_it_again() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let before = trek.read(cx, |ws, _| {
            (
                ws.route.clone(),
                ws.side_chat.tabs.len(),
                ws.side_chat.is_draft(),
                ws.live[&id].items.len(),
            )
        });

        // None yet: the answer names the thread and no side chat.
        let none = ask(&trek, cx, side_chat(&id, None)).unwrap();
        assert_eq!((none.thread_id.as_str(), none.side), (id.as_str(), None));

        // Started with its first message: beside the thread, on its agent, asking first, named
        // for the message. The Mac's window and its Side Chat panel stay as they were.
        let question = "What does retry() do?";
        let started = ask(&trek, cx, side_chat(&id, Some(question))).unwrap();
        let row = started.side.expect("the new side chat's row");
        let side = row.id.clone();
        assert_ne!(side, id);
        assert_eq!(row.title, trek_core::import_title(question));
        assert_eq!(row.access, Some(tr::Access::Supervised));
        let (side_of, agent, parent_agent, cwd, parent_cwd) = trek.read(cx, |ws, _| {
            let (s, p) = (ws.thread(&side).unwrap(), ws.thread(&id).unwrap());
            (
                s.side_of.clone(),
                s.agent.clone(),
                p.agent.clone(),
                s.cwd.clone(),
                p.cwd.clone(),
            )
        });
        assert_eq!(side_of.as_deref(), Some(id.as_str()));
        assert_eq!((agent, cwd), (parent_agent, parent_cwd));
        trek.wait_done(cx, &side, RunState::Idle).await;
        let after = trek.read(cx, |ws, _| {
            (
                ws.route.clone(),
                ws.side_chat.tabs.len(),
                ws.side_chat.is_draft(),
                ws.live[&id].items.len(),
            )
        });
        assert_eq!(
            after, before,
            "the thread and the Mac's screen are left alone"
        );
        assert!(
            trek.items(cx, &side).iter().any(
                |i| matches!(i, trek_core::store::Item::User { text, .. } if text == question)
            ),
            "its first message is in it"
        );

        // No list holds it: not the threads, and not the unlisted rows until a phone has it open.
        let snapshot = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        assert!(
            snapshot
                .threads
                .iter()
                .chain(&snapshot.unlisted)
                .all(|t| t.id != side)
        );
        // Found again from the thread.
        let found = ask(&trek, cx, side_chat(&id, None)).unwrap();
        assert_eq!(found.side.map(|s| s.id), Some(side.clone()));

        // Opened, it's a thread like any other: read, followed as an unlisted row, sent to.
        let t = ask_later(&trek, cx, transcript_req(&side, None, Some(50)))
            .await
            .unwrap();
        assert!(
            t.items
                .iter()
                .any(|i| matches!(&i.body, tr::ItemBody::User { text, .. } if text == question))
        );
        let followed = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            trek.update(cx, |ws, cx| {
                ws.threads_gen += 1;
                ws.push_remote_changes(cx);
                ws.remote.as_ref().unwrap().unlisted.contains_key(&side)
            })
        };
        assert!(
            followed(&trek, cx),
            "its row goes while a phone has it open"
        );
        let items = trek.items(cx, &side).len();
        ask(&trek, cx, send(&side, "And backoff()?")).unwrap();
        let s = side.clone();
        trek.wait(cx, "the side chat to answer", move |ws| {
            ws.live[&s].items.len() > items
                && ws.thread(&s).is_some_and(|t| t.run_state == RunState::Idle)
        })
        .await;
        assert_eq!(
            trek.read(cx, |ws, _| ws.live[&id].items.len()),
            before.3,
            "the thread heard none of it"
        );
        // Closed on the phone: not followed any more, and still there.
        trek.update(cx, |ws, cx| {
            ws.remote_request(
                tr::HostRequest::Unwatch {
                    thread_id: side.clone(),
                },
                cx,
            )
        });
        assert!(!followed(&trek, cx));
        assert!(trek.read(cx, |ws, _| ws.thread(&side).is_some()));

        // Another one: the newest is the one found.
        let second = ask(&trek, cx, side_chat(&id, Some("And one more thing")))
            .unwrap()
            .side
            .unwrap()
            .id;
        assert_ne!(second, side);
        trek.wait_done(cx, &second, RunState::Idle).await;
        let found = ask(&trek, cx, side_chat(&id, None)).unwrap();
        assert_eq!(found.side.map(|s| s.id), Some(second));
    });
}

#[test]
fn a_side_chat_is_refused_where_there_is_nothing_to_put_it_beside() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let threads = trek.read(cx, |ws, _| ws.threads.len());
        // Nothing to ask.
        let empty = ask(&trek, cx, side_chat(&id, Some("  "))).unwrap_err();
        assert_eq!(empty.code, tr::ErrorCode::BadRequest);
        // No such thread.
        let gone = ask(&trek, cx, side_chat("nope", Some("hello"))).unwrap_err();
        assert_eq!(gone.code, tr::ErrorCode::NotFound);
        assert_eq!(
            trek.read(cx, |ws, _| ws.threads.len()),
            threads,
            "neither started anything"
        );
        // A side chat has none of its own.
        let side = ask(&trek, cx, side_chat(&id, Some("What's in here?")))
            .unwrap()
            .side
            .unwrap()
            .id;
        trek.wait_done(cx, &side, RunState::Idle).await;
        for text in [None, Some("And beside this?")] {
            let nested = ask(&trek, cx, side_chat(&side, text)).unwrap_err();
            assert_eq!(nested.code, tr::ErrorCode::BadRequest);
        }
    });
}

/// A sub-agent row on the phone: the tool item says which sub-agent it stands for (Trek's own by
/// its thread, the agent's own by its call), and `sub_agent` reads the agent's own as a transcript
/// of its own, live; `sub_agent_action` sends it a message and stops it, as its row on the Mac
/// does. The Mac lists the feature.
#[test]
fn a_phone_opens_a_sub_agent_from_its_row_and_steers_it() {
    run(async |cx| {
        let trek = open(cx);
        assert!(
            trek_remote::feature::ALL.contains(&tr::feature::SUB_AGENT_VIEW),
            "advertised"
        );
        trek.update(cx, |ws, _| ws.start_test_remote());
        let id = trek.send(cx, "mock:task 6s");
        let p = id.clone();
        trek.wait(cx, "the sub-agent's first call", move |ws| {
            ws.live.get(&p).is_some_and(|l| {
                l.sub_logs.values().any(|s| {
                    s.items
                        .iter()
                        .any(|i| matches!(i, trek_core::store::Item::Tool { .. }))
                })
            })
        })
        .await;
        let transcript = ask_later(&trek, cx, transcript_req(&id, None, None))
            .await
            .unwrap();
        let link = transcript
            .items
            .iter()
            .find_map(|i| match &i.body {
                tr::ItemBody::Tool {
                    call_id,
                    sub_agent: Some(link),
                    ..
                } => Some((call_id.clone(), link.clone())),
                _ => None,
            })
            .expect("the sub-agent's row carries its link");
        let (call, link) = link;
        assert_eq!(link.label, "Survey the test suite");
        assert_eq!(link.state, tr::SubAgentState::Running);
        assert!(link.thread_id.is_none() && link.since.is_some());
        // Every other tool row carries none.
        assert!(transcript.items.iter().all(|i| match &i.body {
            tr::ItemBody::Tool {
                call_id, sub_agent, ..
            } => (*call_id == call) == sub_agent.is_some(),
            _ => true,
        }));
        let view = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            let req = tr::SubAgentRequest {
                thread_id: id.clone(),
                call_id: call.clone(),
            };
            ask(trek, cx, move |reply| tr::HostRequest::SubAgent {
                req,
                reply,
            })
            .unwrap()
        };
        let v = view(&trek, cx);
        assert!(
            v.prompt
                .as_deref()
                .unwrap()
                .starts_with("Survey the test suite")
        );
        assert!(
            matches!(&v.items[1].body, tr::ItemBody::Tool { title, detail, .. } if title == "Read" && detail == "tests/routes.rs"),
            "{:?}",
            v.items
        );
        assert_eq!(v.items[0].id, "s0");
        assert!(v.can_stop && v.can_message && v.no_message.is_none() && !v.gone);
        // A message, from the phone.
        let req = tr::SubAgentActionRequest {
            thread_id: id.clone(),
            call_id: call.clone(),
            action: tr::SubAgentAction::Message,
            text: Some("Count the doc tests too.".into()),
        };
        let after = ask(&trek, cx, move |reply| tr::HostRequest::SubAgentAction {
            req,
            reply,
        })
        .unwrap();
        assert!(after.items.iter().any(
            |i| matches!(&i.body, tr::ItemBody::User { text, .. } if text == "Count the doc tests too.")
        ));
        // Stop, from the phone: it ends, and says so on its row.
        let req = tr::SubAgentActionRequest {
            thread_id: id.clone(),
            call_id: call.clone(),
            action: tr::SubAgentAction::Stop,
            text: None,
        };
        ask(&trek, cx, move |reply| tr::HostRequest::SubAgentAction {
            req,
            reply,
        })
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let v = view(&trek, cx);
        assert_eq!(v.link.state, tr::SubAgentState::Stopped);
        assert!(!v.can_stop && !v.can_message);
        // Trek's own open as threads; a row that isn't one is no sub-agent.
        let req = tr::SubAgentRequest {
            thread_id: id.clone(),
            call_id: "nothing".into(),
        };
        assert!(
            ask(&trek, cx, move |reply| tr::HostRequest::SubAgent {
                req,
                reply
            })
            .is_err()
        );
    });
}

/// An agent that can't take a message for its sub-agents says so, in place of a way to send one.
#[test]
fn a_sub_agent_whose_agent_takes_no_message_says_so() {
    assert_eq!(
        trek_agents::SubAgentControl::of(&trek_core::AgentId::ClaudeCode),
        trek_agents::SubAgentControl {
            stop: true,
            message: false
        }
    );
    assert_eq!(
        trek_agents::SubAgentControl::no_message(&trek_core::AgentId::ClaudeCode),
        "Claude Code doesn't take messages for its sub-agents while they run. Write to the thread, and its agent can pass it on."
    );
    assert!(trek_agents::SubAgentControl::of(&trek_core::AgentId::Codex).message);
    assert_eq!(
        trek_agents::SubAgentControl::of(&trek_core::AgentId::Acp("cursor".into())),
        trek_agents::SubAgentControl::default()
    );
}

// ---- the bars over the Mac's composer, rules and viewed files (`tr::feature`) ----

/// A pull request `id` opened, failing `clippy` on `oid`, as the slow watch sees it. `gh` is one
/// that isn't there: a send names what failed without asking GitHub for the log.
fn failing_pr(trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, id: &str, oid: &str) {
    let (id, oid) = (id.to_string(), oid.to_string());
    let gh = trek.project.join("no-gh-here");
    trek.update(cx, move |ws, cx| {
        ws.pr_checks.set_gh_path(Some(gh));
        let card = trek_app::pr_card::Card {
            kind: trek_app::pr_card::Kind::Pr,
            url: Some("https://github.com/acme/web/pull/128".into()),
            number: Some(128),
            phase: trek_app::pr_card::Phase::Open,
            opened: true,
            head_oid: oid,
            checks: vec![trek_app::pr_card::Check {
                name: "clippy".into(),
                state: trek_app::pr_card::CheckState::Fail,
                ..Default::default()
            }],
            ..Default::default()
        };
        ws.pr_checks_saw(&id, "", &card, cx);
    });
}

fn settings_change(
    change: tr::SettingsChange,
) -> impl FnOnce(tr::Reply<tr::MacSettings>) -> tr::HostRequest {
    move |reply| tr::HostRequest::SetSettings { change, reply }
}

#[test]
fn the_failing_checks_bar_from_the_phone() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        assert_eq!(row(&trek, cx, &id).checks, None);
        let refused = ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::SendFailedChecks),
        )
        .unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::Conflict, "nothing is failing");

        // Failing: the bar's state rides in the row, and the row waits on the user with the Mac's
        // words (an older phone shows them as a failure).
        failing_pr(&trek, cx, &id, "a1");
        let r = row(&trek, cx, &id);
        let checks = r.checks.expect("the bar");
        assert_eq!(checks.failing, ["clippy"]);
        assert_eq!(checks.number, Some(128));
        assert!(checks.bar && !checks.stopped && !checks.sending && !checks.auto);
        let needs = r.needs.expect("in Needs you");
        assert_eq!(
            (needs.kind, needs.text.as_str()),
            (tr::NeedsKind::Failed, "CI failed: clippy")
        );

        // Sending by itself is the project's, off unless turned on; the phone turns it on and off.
        let project_id = r.project.id.clone();
        let s = ask(&trek, cx, |reply| tr::HostRequest::Settings { reply }).unwrap();
        assert_eq!(s.send_failed_checks, Some(vec![]));
        let on = |on: bool| tr::SettingsChange {
            send_failed_checks: Some(tr::ProjectSwitch {
                project_id: project_id.clone(),
                on,
            }),
            ..Default::default()
        };
        let s = ask(&trek, cx, settings_change(on(true))).unwrap();
        assert_eq!(s.send_failed_checks, Some(vec![project_id.clone()]));
        assert!(row(&trek, cx, &id).checks.unwrap().auto);
        let s = ask(&trek, cx, settings_change(on(false))).unwrap();
        assert_eq!(s.send_failed_checks, Some(vec![]));
        assert!(!trek.read(cx, |ws, _| ws.pr_checks_auto_on(&id)));
        let elsewhere = ask(
            &trek,
            cx,
            settings_change(tr::SettingsChange {
                send_failed_checks: Some(tr::ProjectSwitch {
                    project_id: "no-such-project".into(),
                    on: true,
                }),
                ..Default::default()
            }),
        )
        .unwrap_err();
        assert_eq!(elsewhere.code, tr::ErrorCode::NotFound);

        // Dismissed: quiet, until a new commit fails.
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::DismissFailedChecks),
        )
        .unwrap();
        let r = row(&trek, cx, &id);
        assert_eq!((r.checks, r.needs), (None, None));
        let again = ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::DismissFailedChecks),
        )
        .unwrap_err();
        assert_eq!(again.code, tr::ErrorCode::Conflict);
        failing_pr(&trek, cx, &id, "a2");
        assert!(
            row(&trek, cx, &id).checks.is_some(),
            "a new commit failing is news"
        );

        // Send to agent: what failed goes to the thread, and the bar goes.
        ask(
            &trek,
            cx,
            thread_action(&id, tr::ThreadAction::SendFailedChecks),
        )
        .unwrap();
        let thread = id.clone();
        trek.wait(cx, "the failing checks to go", move |ws| {
            ws.live.get(&thread).is_some_and(|l| {
                l.items.iter().any(|i| {
                    matches!(i, trek_core::store::Item::User { text, .. } if text.contains("clippy"))
                })
            })
        })
        .await;
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(row(&trek, cx, &id).checks, None);

        // Still at it, waiting on a sub-agent: a new commit that fails waits until it's free.
        let sub_agent = |done: Option<bool>| {
            let out = trek_agents::BackgroundTask {
                id: "task-1".into(),
                kind: trek_agents::BackgroundKind::Agent,
                title: "Fix clippy".into(),
                call: Some("toolu_bg".into()),
                readable: false,
                stoppable: true,
            };
            vec![
                trek_agents::AgentEvent::Task {
                    id: "toolu_bg".into(),
                    description: Some("Fix clippy".into()),
                    activity: None,
                    tool_uses: None,
                    done,
                },
                trek_agents::AgentEvent::Background(
                    done.is_none().then_some(out).into_iter().collect(),
                ),
            ]
        };
        trek.update(cx, |ws, cx| ws.apply_events(&id, sub_agent(None), cx));
        failing_pr(&trek, cx, &id, "a3");
        let r = row(&trek, cx, &id);
        assert_eq!((r.checks, r.needs), (None, None));
        trek.update(cx, |ws, cx| ws.apply_events(&id, sub_agent(Some(true)), cx));
        assert!(row(&trek, cx, &id).checks.is_some_and(|c| c.bar));
    });
}

#[test]
fn the_phone_reads_and_tries_the_rules_and_writes_them_only_where_the_mac_lets_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "permission mock:run ./scripts/phone-rule.sh --go");
        trek.wait_needs_you(cx, &id).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        // The card says what "Always allow…" would write.
        let transcript = ask_later(&trek, cx, transcript_req(&id, None, Some(50)))
            .await
            .unwrap();
        let (request_id, draft) = transcript
            .items
            .iter()
            .find_map(|i| match &i.body {
                tr::ItemBody::Approval {
                    request_id,
                    state: tr::ApprovalState::Pending,
                    always_allow,
                    ..
                } => Some((request_id.clone(), always_allow.clone())),
                _ => None,
            })
            .expect("its approval");
        assert_eq!(
            draft,
            Some(tr::RuleDraft {
                kind: tr::RuleKind::Command,
                pattern: "./scripts/phone-rule.sh --go".into()
            })
        );

        // Off, as it starts: the list and the tester are open, writing isn't.
        let s = ask(&trek, cx, |reply| tr::HostRequest::Settings { reply }).unwrap();
        assert_eq!(s.phone_rules, Some(false));
        let list = ask(&trek, cx, |reply| tr::HostRequest::Rules { reply }).unwrap();
        assert_eq!(list, tr::RulesList::default());
        let deny = tr::Rule {
            kind: tr::RuleKind::Command,
            pattern: "rm".into(),
            action: tr::RuleVerdict::Deny,
        };
        let add = |rule: tr::Rule| {
            move |reply| tr::HostRequest::RuleAction {
                req: tr::RuleActionRequest::Add { rule },
                reply,
            }
        };
        let refused = ask(&trek, cx, add(deny.clone())).unwrap_err();
        assert!(refused.message.contains("Settings › Phone"), "{refused:?}");
        let always = |pattern: &str| {
            let req = tr::AlwaysAllowRequest {
                thread_id: id.clone(),
                request_id: request_id.clone(),
                pattern: pattern.into(),
            };
            move |reply| tr::HostRequest::AlwaysAllow { req, reply }
        };
        let refused = ask(&trek, cx, always("./scripts/phone-rule.sh --go")).unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::BadRequest);
        assert_eq!(
            trek.run_state(cx, &id),
            RunState::NeedsYou,
            "the card stays"
        );
        assert!(trek.read(cx, |ws, _| ws.settings.permissions.rules.is_empty()));

        // Turned on at the Mac: rules are added and removed, and the tester says which decides.
        trek.update(cx, |ws, cx| {
            ws.settings.mobile.phone_rules = true;
            ws.save_settings(cx);
        });
        let list = ask(&trek, cx, add(deny.clone())).unwrap();
        assert_eq!(
            (list.rules.clone(), list.editable),
            (vec![deny.clone()], true)
        );
        let empty = tr::Rule {
            pattern: " ".into(),
            ..deny.clone()
        };
        assert_eq!(
            ask(&trek, cx, add(empty)).unwrap_err().code,
            tr::ErrorCode::BadRequest
        );
        let tried = ask(&trek, cx, |reply| tr::HostRequest::RuleTest {
            req: tr::RuleTestRequest {
                kind: tr::RuleKind::Command,
                text: "rm -rf build; echo done".into(),
            },
            reply,
        })
        .unwrap();
        assert_eq!(tried.rule, Some(0));
        assert!(
            tried
                .decided_by
                .as_deref()
                .is_some_and(|w| w.contains("rm -rf build")),
            "{tried:?}"
        );
        assert_eq!(tried.levels.len(), 4);
        assert!(
            tried
                .levels
                .iter()
                .all(|l| l.outcome == tr::RuleOutcome::Refused)
        );
        let remove = |index: u32, rule: tr::Rule| {
            move |reply| tr::HostRequest::RuleAction {
                req: tr::RuleActionRequest::Remove { index, rule },
                reply,
            }
        };
        let moved = tr::Rule {
            pattern: "mv".into(),
            ..deny.clone()
        };
        assert_eq!(
            ask(&trek, cx, remove(0, moved)).unwrap_err().code,
            tr::ErrorCode::Conflict
        );
        assert!(ask(&trek, cx, remove(0, deny)).unwrap().rules.is_empty());

        // "Add rule and allow": not a rule that wouldn't cover the card, then the card's own.
        let refused = ask(&trek, cx, always("./scripts/other.sh")).unwrap_err();
        assert!(refused.message.contains("wouldn't cover"), "{refused:?}");
        ask(&trek, cx, always("./scripts/phone-rule.sh --go")).unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        let rules = trek.read(cx, |ws, _| ws.settings.permissions.rules.clone());
        assert_eq!(
            rules,
            vec![trek_core::permission_rules::PermissionRule::new(
                trek_core::permission_rules::RuleKind::Command,
                "./scripts/phone-rule.sh --go",
                trek_core::permission_rules::RuleAction::Allow
            )]
        );
        trek.update(cx, |ws, cx| ws.remove_permission_rule(0, cx));
    });
}

#[test]
fn the_limit_bar_offers_another_account_and_the_phone_goes_there() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "mock:limit 2m");
        let thread = id.clone();
        trek.wait(cx, "the limit to pause the thread", move |ws| {
            ws.pause(&thread).is_some() && !ws.turn_running(&thread)
        })
        .await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let continue_on = |account: Option<String>| {
            thread_action(&id, tr::ThreadAction::ContinueOnAccount { account })
        };
        // One account: nowhere to go.
        assert_eq!(row(&trek, cx, &id).pause.unwrap().other_account, None);
        let refused = ask(&trek, cx, continue_on(None)).unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::Conflict);

        // Another, signed in with room: the bar offers it by name, and only it.
        let work = trek.update(cx, |ws, cx| {
            let id = ws.add_account(&common::mock(), cx).expect("an account");
            ws.rename_account(&id, "Work", cx);
            ws.accounts.status.insert(
                id.clone(),
                trek_agents::AgentStatus {
                    account: Some("work@example.com".into()),
                    logged_in: true,
                    ..Default::default()
                },
            );
            id
        });
        let other = row(&trek, cx, &id)
            .pause
            .unwrap()
            .other_account
            .expect("offered");
        assert_eq!(
            (other.account.as_deref(), other.label.as_str()),
            (Some(work.as_str()), "Work")
        );
        let wrong = ask(&trek, cx, continue_on(Some("not-that-one".into()))).unwrap_err();
        assert!(wrong.message.contains("Work has"), "{wrong:?}");
        ask(&trek, cx, continue_on(Some(work.clone()))).unwrap();
        assert_eq!(
            trek.read(cx, |ws, _| ws.thread(&id).and_then(|t| t.account.clone())),
            Some(work)
        );
        assert!(trek.read(cx, |ws, _| ws.pause(&id).is_none()));
        trek.wait_done(cx, &id, RunState::Idle).await;
        let refused = ask(&trek, cx, continue_on(None)).unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::Conflict, "not paused now");
    });
}

#[test]
fn a_large_idle_thread_offers_compact_in_its_row() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let set = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext, used: u64| {
            let id = id.clone();
            trek.update(cx, move |ws, _| {
                let live = ws.live.get_mut(&id).unwrap();
                live.context = Some((used, 200_000));
                live.billing = Some(trek_agents::Billing::Metered);
            })
        };
        // Small: re-reading it costs little, so nothing's offered.
        set(&trek, cx, 20_000);
        assert_eq!(row(&trek, cx, &id).compact_offer, None);
        // Large: offered, from when an API key's cache goes (five minutes after it last did
        // anything), with the Mac's words for why.
        set(&trek, cx, 90_000);
        let offer = row(&trek, cx, &id).compact_offer.expect("offered");
        assert_eq!((offer.used, offer.window), (90_000, 200_000));
        assert_eq!(offer.lapses_at - offer.last_active, 5 * 60 * 1000);
        assert!(
            offer.why.contains("5 minutes on an API key"),
            "{}",
            offer.why
        );
        // At work: nothing to offer while it is.
        trek.send(cx, "mock:long 5s");
        assert_eq!(row(&trek, cx, &id).compact_offer, None);
    });
}

#[test]
fn a_phone_holds_a_switch_for_the_next_message_and_previews_it() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "remember APPLE");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let relay = trek_core::AgentId::Direct(trek_core::catalog::MOCK_RELAY_PROVIDER.into());
        let hold = |id: &str| {
            let req = tr::PrefsRequest {
                thread_id: id.to_string(),
                agent: Some(relay.key()),
                hold: true,
                ..Default::default()
            };
            move |reply| tr::HostRequest::SetPrefs { req, reply }
        };
        let agent = |trek: &common::Trek, cx: &gpui_kit::TestAppContext, id: &str| {
            trek.read(cx, |ws, _| ws.thread(id).unwrap().agent.clone())
        };
        let preview = |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            let thread_id = id.clone();
            ask(trek, cx, |reply| tr::HostRequest::SwitchPreview {
                thread_id,
                reply,
            })
        };
        assert_eq!(
            preview(&trek, cx).unwrap_err().code,
            tr::ErrorCode::NotFound
        );

        // Held: the thread stays where it is, and its row says where the next message goes.
        ask(&trek, cx, hold(&id)).unwrap();
        assert_eq!(agent(&trek, cx, &id), common::mock());
        let waiting = row(&trek, cx, &id).pending_switch.expect("the bar");
        assert_eq!(waiting.agent.key, relay.key());
        assert_eq!(waiting.to, relay.display_name());
        assert_eq!(waiting.from, common::mock().display_name());
        // What goes with it: the conversation so far.
        let p = preview(&trek, cx).unwrap();
        assert!(p.text.contains("APPLE"), "{}", p.text);
        assert!(p.tokens > 0 && p.tokens <= p.budget);

        // "Stay on": nothing changed.
        ask(&trek, cx, thread_action(&id, tr::ThreadAction::StayOnAgent)).unwrap();
        assert_eq!(row(&trek, cx, &id).pending_switch, None);
        let again = ask(&trek, cx, thread_action(&id, tr::ThreadAction::StayOnAgent)).unwrap_err();
        assert_eq!(again.code, tr::ErrorCode::Conflict);

        // Held again, the phone's next message makes the move, and goes to the new agent.
        ask(&trek, cx, hold(&id)).unwrap();
        ask(&trek, cx, |reply| tr::HostRequest::Send {
            req: tr::SendRequest {
                thread_id: id.clone(),
                text: "carry on".into(),
                mode: None,
                images: vec![],
                consult: None,
                files: vec![],
                shows_steers: false,
            },
            reply,
        })
        .unwrap();
        assert_eq!(agent(&trek, cx, &id), relay);
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert_eq!(row(&trek, cx, &id).pending_switch, None);
        assert!(
            trek.items(cx, &id)
                .iter()
                .any(|i| matches!(i, trek_core::store::Item::Handoff { .. }))
        );

        // A thread nothing was said in has nothing to carry: it moves now.
        let quiet = trek.quiet_thread(cx);
        ask(&trek, cx, hold(&quiet)).unwrap();
        assert_eq!(agent(&trek, cx, &quiet), relay);
    });
}

#[test]
fn files_marked_viewed_from_the_phone_are_the_panels_and_come_back_when_they_change() {
    run(async |cx| {
        let trek = open(cx);
        common::make_repo(&trek, cx);
        let project_id = trek.read(cx, |ws, _| {
            ws.projects
                .iter()
                .find(|p| p.path == trek.project)
                .unwrap()
                .id
                .clone()
        });
        let target = tr::GitTarget::project(project_id);
        let key = trek_app::diff_review::folder_key(&trek.project);
        std::fs::write(trek.project.join("README.md"), "hello\nworld\n").unwrap();
        std::fs::write(trek.project.join("new.txt"), "one\ntwo\n").unwrap();
        let status = async |trek: &common::Trek, cx: &mut gpui_kit::TestAppContext| {
            let target = target.clone();
            ask_later(trek, cx, move |reply| tr::HostRequest::GitStatus {
                target,
                reply,
            })
            .await
        };
        let mark = |path: &str, viewed: bool| {
            let req = tr::SetViewedRequest {
                target: target.clone(),
                path: path.into(),
                viewed,
            };
            move |reply| tr::HostRequest::SetViewed { req, reply }
        };
        assert!(status(&trek, cx).await.unwrap().viewed.is_empty());

        // Marked from the phone: the Mac's panel has it, at the diff it has now.
        let s = ask_later(&trek, cx, mark("README.md", true)).await.unwrap();
        assert_eq!(s.viewed, ["README.md"]);
        let sig = trek.read(cx, |ws, _| {
            ws.viewed_sig(&key, "README.md").map(str::to_string)
        });
        assert!(sig.is_some_and(|s| s != trek_app::diff_review::SIG_UNKNOWN));
        // One the Mac's list marked before it read the diff is viewed too, and learns it.
        let k = key.clone();
        trek.update(cx, move |ws, cx| {
            ws.set_viewed(
                &k,
                "new.txt",
                Some(trek_app::diff_review::SIG_UNKNOWN.into()),
                cx,
            )
        });
        let s = status(&trek, cx).await.unwrap();
        assert_eq!(s.viewed, ["README.md", "new.txt"]);
        assert!(trek.read(cx, |ws, _| ws.viewed_sig(&key, "new.txt")
            != Some(trek_app::diff_review::SIG_UNKNOWN)));

        // Changed again, it comes back unviewed, here and on the Mac.
        std::fs::write(trek.project.join("README.md"), "hello\nthere\n").unwrap();
        assert_eq!(status(&trek, cx).await.unwrap().viewed, ["new.txt"]);
        assert!(!trek.read(cx, |ws, _| ws.is_viewed(&key, "README.md")));
        // Unmarked from the phone.
        assert!(
            ask_later(&trek, cx, mark("new.txt", false))
                .await
                .unwrap()
                .viewed
                .is_empty()
        );
        // A file with no change isn't one to mark.
        let refused = ask_later(&trek, cx, mark("Cargo.toml", true))
            .await
            .unwrap_err();
        assert_eq!(refused.code, tr::ErrorCode::NotFound);
    });
}

/// A subscription's sign-in asked for from the phone: the agent's own login, in a terminal here.
#[test]
fn a_phone_opens_an_agents_own_sign_in_on_this_computer() {
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};
    run(async |cx| {
        let trek = open(cx);
        let opened = common::runs(&trek, cx);
        let sign_in = |agent: &str| {
            let agent = agent.to_string();
            move |reply| tr::HostRequest::AgentSignIn { agent, reply }
        };
        let found = |availability| DetectedAgent {
            agent: AgentId::ClaudeCode,
            name: "Claude Code".into(),
            path: None,
            version: None,
            availability,
            models: vec![],
            install_hint: None,
        };
        trek.update(cx, |ws, _| {
            ws.agents = vec![found(Availability::NotInstalled)]
        });
        assert!(ask(&trek, cx, sign_in("claude-code")).is_err());
        assert!(opened.borrow().is_empty(), "nothing to sign in with");

        trek.update(cx, |ws, _| {
            ws.agents = vec![found(Availability::NeedsLogin)]
        });
        ask(&trek, cx, sign_in("claude-code")).unwrap();
        let login = trek_core::catalog::agent_setup("claude-code")
            .unwrap()
            .login;
        assert_eq!(*opened.borrow(), [(login.to_string(), None)]);
        assert!(ask(&trek, cx, sign_in("rm -rf ~")).is_err());

        assert!(ask(&trek, cx, sign_in("claude-code")).is_err(), "it's open");
        assert_eq!(opened.borrow().len(), 1, "one terminal, however often");
        // Closed without signing in: it can be opened again.
        trek.update(cx, |ws, cx| ws.setup_finished(login, "", cx));
        ask(&trek, cx, sign_in("claude-code")).unwrap();
        assert_eq!(opened.borrow().len(), 2);
        // Opened here, in onboarding: the phone doesn't open a second one.
        trek.update(cx, |ws, cx| {
            ws.setup_finished(login, "", cx);
            ws.setup_started(login, cx);
        });
        assert!(ask(&trek, cx, sign_in("claude-code")).is_err());
        assert_eq!(opened.borrow().len(), 2);

        trek.update(cx, |ws, cx| {
            ws.setup_finished(login, "", cx);
            ws.settings.disabled_agents.push("claude-code".into());
        });
        assert!(ask(&trek, cx, sign_in("claude-code")).is_err());
        assert_eq!(opened.borrow().len(), 2, "off here is off from the phone");
    });
}

/// An agent found signed in, however Trek finds it, ends the sign-in a phone opened: if its login
/// goes later, the phone can open it again. Asking the agent again meanwhile ends nothing.
#[test]
fn a_sign_in_from_the_phone_can_be_opened_again_once_the_login_goes() {
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};
    run(async |cx| {
        let trek = open(cx);
        let opened = common::runs(&trek, cx);
        let sign_in = |agent: &AgentId| {
            let agent = agent.key();
            move |reply| tr::HostRequest::AgentSignIn { agent, reply }
        };
        let found = |agent: &AgentId, availability| DetectedAgent {
            agent: agent.clone(),
            name: agent.display_name(),
            path: None,
            version: None,
            availability,
            models: vec![],
            install_hint: None,
        };

        // Read by asking it to start a session.
        let opencode = AgentId::OpenCode;
        let says = |cx: &mut gpui_kit::TestAppContext, needs_auth: Option<bool>| {
            trek.update(cx, |ws, cx| {
                ws.agents = vec![found(&opencode, Availability::Ready)];
                ws.acp_info.clear();
                if let Some(needs_auth) = needs_auth {
                    let info = trek_agents::AcpInfo {
                        needs_auth,
                        ..Default::default()
                    };
                    ws.acp_info.insert(opencode.key(), Ok(info));
                }
                cx.notify();
            })
        };
        says(cx, Some(true));
        ask(&trek, cx, sign_in(&opencode)).unwrap();
        assert_eq!(opened.borrow().len(), 1);
        says(cx, None);
        assert!(ask(&trek, cx, sign_in(&opencode)).is_err(), "still open");
        says(cx, Some(false));
        ask(&trek, cx, sign_in(&opencode)).unwrap();
        assert_eq!(opened.borrow().len(), 1, "signed in: nothing to open");
        says(cx, Some(true));
        ask(&trek, cx, sign_in(&opencode)).unwrap();
        assert_eq!(opened.borrow().len(), 2);

        // Read by looking for it.
        let claude = AgentId::ClaudeCode;
        let is = |cx: &mut gpui_kit::TestAppContext, availability| {
            trek.update(cx, |ws, cx| {
                ws.agents = vec![found(&claude, availability)];
                cx.notify();
            })
        };
        is(cx, Availability::NeedsLogin);
        ask(&trek, cx, sign_in(&claude)).unwrap();
        assert_eq!(opened.borrow().len(), 3);
        is(cx, Availability::Ready);
        is(cx, Availability::NeedsLogin);
        ask(&trek, cx, sign_in(&claude)).unwrap();
        assert_eq!(opened.borrow().len(), 4);
    });
}

/// The terminal is the main window's: with that closed, the window opens first, and the phone
/// hears that the sign-in is open only then.
#[test]
fn a_sign_in_from_the_phone_opens_the_closed_main_window_first() {
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};
    run(async |cx| {
        let trek = open(cx);
        let had_window = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let seen = had_window.clone();
        cx.update(|cx| {
            cx.subscribe(
                &trek.ws,
                move |ws, event: &trek_app::workspace::WorkspaceEvent, cx| {
                    if let trek_app::workspace::WorkspaceEvent::RunInTerminal { .. } = event {
                        seen.borrow_mut().push(ws.read(cx).main_window.is_some());
                    }
                },
            )
            .detach()
        });
        trek.update(cx, |ws, _| {
            ws.agents = vec![DetectedAgent {
                agent: AgentId::ClaudeCode,
                name: "Claude Code".into(),
                path: None,
                version: None,
                availability: Availability::NeedsLogin,
                models: vec![],
                install_hint: None,
            }]
        });
        trek.window(cx, |window, _| window.remove_window());
        trek.update(cx, |ws, cx| ws.main_window_closed(trek.window, cx));
        // Nothing here opens a window: the phone is told so, not that the sign-in is open.
        let sign_in = |reply| tr::HostRequest::AgentSignIn {
            agent: "claude-code".into(),
            reply,
        };
        assert!(ask_later(&trek, cx, sign_in).await.is_err());
        assert!(had_window.borrow().is_empty());

        cx.update(|cx| trek_app::root::init(trek.ws.clone(), cx));
        ask_later(&trek, cx, sign_in).await.unwrap();
        cx.run_until_parked();
        assert_eq!(*had_window.borrow(), [true]);
    });
}

/// A sign-in in the browser whose page was closed says nothing: asked for again, it starts over
/// rather than being refused until the first gives up.
#[cfg(unix)]
#[test]
fn a_browser_sign_in_from_the_phone_can_be_opened_again() {
    use std::os::unix::fs::PermissionsExt;
    use trek_core::AgentId;
    use trek_core::detect::{Availability, DetectedAgent};
    run(async |cx| {
        let trek = open(cx);
        // An agent that starts and never says anything.
        let dir = std::env::temp_dir().join(format!("trek-slow-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (bin, starts) = (dir.join("agent"), dir.join("starts"));
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\necho $$ >> '{}'\nexec sleep 120\n",
                starts.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        trek_core::catalog::set_added_agents(&[trek_core::registry::AddedAgent {
            id: "slow-page".into(),
            name: "Slow Page".into(),
            command: bin.display().to_string(),
            ..Default::default()
        }]);
        let agent = AgentId::Acp("slow-page".into());
        trek.update(cx, |ws, _| {
            ws.agents = vec![DetectedAgent {
                agent: agent.clone(),
                name: "Slow Page".into(),
                path: None,
                version: None,
                availability: Availability::NeedsLogin,
                models: vec![],
                install_hint: None,
            }]
        });
        let pids = move || -> Vec<String> {
            let text = std::fs::read_to_string(&starts).unwrap_or_default();
            text.lines().map(String::from).collect()
        };
        for n in 1..=2 {
            ask(&trek, cx, |reply| tr::HostRequest::AgentSignIn {
                agent: agent.key(),
                reply,
            })
            .expect("it opens");
            let pids = pids.clone();
            trek.wait(cx, "the agent to start", move |_| pids().len() == n)
                .await;
        }
        let first = pids()[0].clone();
        trek.wait(cx, "the first to stop", move |_| {
            !std::process::Command::new("/bin/kill")
                .args(["-0", &first])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        })
        .await;
        trek.read(cx, |ws, _| {
            assert!(
                ws.authenticating_agents.contains(&agent.key()),
                "the second is still under way"
            )
        });
        trek_core::catalog::set_added_agents(&[]);
        let _ = std::fs::remove_dir_all(&dir);
    });
}

/// What a transcript says of request `request_id`, and the ids of the items around it.
fn approval_state(items: &[tr::Item], request_id: &str) -> Option<(tr::ApprovalState, usize)> {
    items.iter().enumerate().find_map(|(at, i)| match &i.body {
        tr::ItemBody::Approval {
            request_id: r,
            state,
            ..
        } if r == request_id => Some((*state, at)),
        _ => None,
    })
}

/// An approval answered from a phone still says so when the thread is read afresh (another phone,
/// a paired computer, this phone after its copy went), where it was answered: before what the
/// agent did next, and on the page it belongs to.
#[test]
fn a_thread_read_again_says_what_was_allowed_from_the_phone() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "ask permission first");
        trek.wait_needs_you(cx, &id).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let request = trek.request(cx, &id);
        let asked = trek.items(cx, &id).len();
        // Answered from a notification: the phone hasn't opened the thread.
        ask(&trek, cx, |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: request.clone(),
                response: tr::AnswerResponse::Approval {
                    decision: tr::Decision::Allow,
                    read: true,
                },
            },
            reply,
        })
        .unwrap();
        trek.wait_done(cx, &id, RunState::Idle).await;
        assert!(trek.items(cx, &id).len() > asked, "the agent carried on");

        for limit in [None, Some(100)] {
            let read = ask(&trek, cx, transcript_req(&id, None, limit)).unwrap();
            let (state, at) = approval_state(&read.items, &request).expect("the answered request");
            assert_eq!(state, tr::ApprovalState::Allowed);
            assert_eq!(
                read.items[at + 1].id,
                format!("i{asked}"),
                "before what came after it: {:?}",
                read.items.iter().map(|i| &i.id).collect::<Vec<_>>()
            );
        }
        // The last item alone doesn't bring it; the page before does, once.
        let last = ask(&trek, cx, transcript_req(&id, None, Some(1))).unwrap();
        assert_eq!(approval_state(&last.items, &request), None);
        let page = ask(&trek, cx, page_req(&id, &last.items[0].id, 100)).unwrap();
        assert_eq!(
            approval_state(&page.items, &request).map(|(s, _)| s),
            Some(tr::ApprovalState::Allowed)
        );
    });
}

/// What the person chose at the computer itself is what a phone says, whether it had the thread
/// open or reads it afresh: "Settled by the agent" is for what nobody answered.
#[test]
fn a_phone_says_what_was_chosen_on_the_computer() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "ask permission first");
        trek.wait_needs_you(cx, &id).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let request = trek.request(cx, &id);
        let open = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        assert_eq!(
            approval_state(&open.items, &request).map(|(s, _)| s),
            Some(tr::ApprovalState::Pending)
        );
        trek.update(cx, |ws, cx| {
            ws.respond(&id, &request, trek_agents::Decision::Allow, cx)
        });
        trek.wait_done(cx, &id, RunState::Idle).await;
        let caught_up = ask(&trek, cx, transcript_req(&id, Some(open.seq), None)).unwrap();
        let afresh = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        for read in [&caught_up, &afresh] {
            assert_eq!(
                approval_state(&read.items, &request).map(|(s, _)| s),
                Some(tr::ApprovalState::Allowed)
            );
        }

        // A plan sent back, a question answered, and an approval its agent took back.
        let card = |rid: &str, prompt| trek_app::workspace::PendingPermission {
            request_id: rid.into(),
            title: "Bash".into(),
            detail: "ls".into(),
            prompt,
            after_turn: false,
            call: None,
        };
        let question = |text: &str, secret| trek_agents::Question {
            question: text.into(),
            header: String::new(),
            options: vec![("One".into(), String::new()), ("Two".into(), String::new())],
            multi: false,
            secret,
        };
        // Longer than a phone is sent of it.
        let long = format!("Password? {}", "x".repeat(2 << 20));
        let typed = "hunter2";
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.ask(card(
                "plan",
                Some(trek_agents::Prompt::Plan("Do it".into())),
            ));
            live.ask(card(
                "question",
                Some(trek_agents::Prompt::Questions(vec![
                    question("Which account?", false),
                    question(&long, true),
                ])),
            ));
            live.ask(card("dropped", None));
            live.revision += 1;
        });
        let open = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        trek.update(cx, |ws, cx| {
            ws.respond(&id, "plan", trek_agents::Decision::Deny, cx);
            let answers = vec![
                ("Which account?".to_string(), "work".to_string()),
                (long.clone(), typed.to_string()),
            ];
            ws.answer(&id, "question", answers, cx);
            let live = ws.live.get_mut(&id).unwrap();
            live.permissions.retain(|p| p.request_id != "dropped");
            live.revision += 1;
        });
        let caught_up = ask(&trek, cx, transcript_req(&id, Some(open.seq), None)).unwrap();
        let afresh = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        for read in [&caught_up, &afresh] {
            assert!(read.items.iter().any(|i| matches!(&i.body,
                tr::ItemBody::Plan { request_id, state: tr::PlanState::Rejected, .. }
                    if request_id == "plan")));
            assert!(read.items.iter().any(|i| matches!(&i.body,
                tr::ItemBody::Question { request_id, state: tr::QuestionState::Answered, answers: Some(a), .. }
                    if request_id == "question" && a[0].answer == "work")));
            assert!(!serde_json::to_string(read).unwrap().contains(typed));
        }
        assert_eq!(
            approval_state(&caught_up.items, "dropped").map(|(s, _)| s),
            Some(tr::ApprovalState::Resolved)
        );
        assert_eq!(approval_state(&afresh.items, "dropped"), None);
    });
}

/// A secret typed as an answer on one device isn't read by the next.
#[test]
fn a_secret_answer_is_not_in_the_card_another_device_reads() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let question = |text: &str, secret| trek_agents::Question {
            question: text.into(),
            header: text.into(),
            options: vec![],
            multi: false,
            secret,
        };
        let asked = trek_agents::Prompt::Questions(vec![
            question("Password?", true),
            question("Which account?", false),
        ]);
        trek.update(cx, |ws, _| {
            let live = ws.live.get_mut(&id).unwrap();
            live.permissions
                .push(trek_app::workspace::PendingPermission {
                    request_id: "q".into(),
                    title: Default::default(),
                    detail: Default::default(),
                    prompt: Some(asked),
                    after_turn: false,
                    call: None,
                });
            live.revision += 1;
            ws.start_test_remote();
        });
        let typed = "hunter2";
        let qa = |question: &str, answer: &str| tr::QA {
            question: question.into(),
            answer: answer.into(),
        };
        ask(&trek, cx, |reply| tr::HostRequest::Answer {
            req: tr::AnswerRequest {
                thread_id: id.clone(),
                request_id: "q".into(),
                response: tr::AnswerResponse::Questions {
                    answers: vec![qa("Password?", typed), qa("Which account?", "work")],
                },
            },
            reply,
        })
        .unwrap();
        let read = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        assert!(!serde_json::to_string(&read).unwrap().contains(typed));
        let card = read.items.iter().find(|i| i.id == "rq").expect("its card");
        let tr::ItemBody::Question { answers, state, .. } = &card.body else {
            panic!("{:?}", card.body)
        };
        assert_eq!(*state, tr::QuestionState::Answered);
        assert_eq!(answers.as_ref().unwrap()[1], qa("Which account?", "work"));
    });
}

/// `turn_diff` reads what the turn changed, as it left it, and nothing else on the disk.
#[test]
fn a_turns_diff_is_of_its_own_files_alone() {
    run(async |cx| {
        let trek = open(cx);
        common::make_repo(&trek, cx);
        let id = trek.send(cx, "mock:write");
        trek.wait_done(cx, &id, RunState::Idle).await;
        trek.update(cx, |ws, _| ws.start_test_remote());
        let end = trek.item_ix(cx, &id, |i| {
            matches!(i, trek_core::store::Item::TurnEnd { .. })
        });
        let diff = |item: String, path: &str| {
            let req = tr::TurnDiffRequest {
                thread_id: id.clone(),
                item_id: item,
                path: path.into(),
            };
            move |reply| tr::HostRequest::TurnDiff { req, reply }
        };
        let read = ask_later(&trek, cx, diff(format!("c{end}"), "NOTES.md"))
            .await
            .unwrap();
        assert!(read.diff.contains("+++ b/NOTES.md"), "{}", read.diff);
        // Something else in the folder, changed since, and paths out of it.
        std::fs::write(trek.project.join("other.txt"), "private\n").unwrap();
        for path in ["other.txt", "../secret", "/etc/hosts", ":/", "."] {
            let refused = ask_later(&trek, cx, diff(format!("c{end}"), path)).await;
            assert_eq!(refused.unwrap_err().code, tr::ErrorCode::NotFound, "{path}");
        }
        for item in [format!("i{end}"), "c0".into(), "c999".into(), "c".into()] {
            let refused = ask_later(&trek, cx, diff(item.clone(), "NOTES.md")).await;
            assert_eq!(refused.unwrap_err().code, tr::ErrorCode::NotFound, "{item}");
        }
    });
}

/// `tool_output` has all of a call's output up to a limit, then its end, and says how long it is.
#[test]
fn a_calls_output_is_sent_up_to_a_limit() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.send(cx, "first thread");
        trek.wait_done(cx, &id, RunState::Idle).await;
        let long = format!(
            "{}é{}",
            "a".repeat(300_000),
            "z".repeat(tr::TOOL_OUTPUT_LIMIT - 1)
        );
        trek.update(cx, |ws, _| {
            ws.start_test_remote();
            let live = ws.live.get_mut(&id).unwrap();
            for (call, output) in [("short", "b".repeat(5000)), ("long", long.clone())] {
                live.items.push(trek_core::store::Item::Tool {
                    id: call.into(),
                    title: "Run command".into(),
                    detail: "ls".into(),
                    output,
                    status: trek_core::store::ToolStatus::Done,
                });
            }
            live.revision += 1;
        });
        let read = |call: &str| {
            let req = tr::ToolOutputRequest {
                thread_id: id.clone(),
                call_id: call.into(),
            };
            move |reply| tr::HostRequest::ToolOutput { req, reply }
        };
        let short = ask(&trek, cx, read("short")).unwrap();
        assert_eq!((short.output.len(), short.total), (5000, 5000));
        let cut = ask(&trek, cx, read("long")).unwrap();
        assert_eq!(cut.output, "z".repeat(tr::TOOL_OUTPUT_LIMIT - 1));
        assert_eq!(cut.total, long.len() as u64);
        assert!(ask(&trek, cx, read("none")).is_err());
        // And the row itself says it's cut.
        let rows = ask(&trek, cx, transcript_req(&id, None, None)).unwrap();
        let lens: Vec<Option<u64>> = (rows.items.iter())
            .filter_map(|i| match &i.body {
                tr::ItemBody::Tool { output_len, .. } => Some(*output_len),
                _ => None,
            })
            .collect();
        assert!(
            lens.ends_with(&[Some(5000), Some(long.len() as u64)]),
            "{lens:?}"
        );
    });
}
