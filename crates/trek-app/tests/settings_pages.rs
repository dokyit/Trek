//! Settings pages: the Agents page's Sign in and Install buttons, the agent list's cached keys,
//! the pairing code's lifetime and the scroll container the driver reaches.

mod common;

use common::runs;
use common::{Trek, open, run};
use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;
use std::time::Duration;
use trek_app::workspace::{Route, SettingsPage, SettingsSection};
use trek_core::AgentId;
use trek_core::detect::{Availability, DetectedAgent};

fn detected(agent: AgentId, name: &str, availability: Availability) -> DetectedAgent {
    DetectedAgent {
        agent,
        name: name.into(),
        path: None,
        version: None,
        availability,
        models: vec![],
        install_hint: None,
    }
}

/// The Agents page, drawn: OpenCode installed and not signed in, Droid not installed. A command
/// sent to the terminal leaves Settings, so each visit starts here.
fn agents_page(trek: &Trek, cx: &mut TestAppContext, opencode: Availability) {
    trek.update(cx, |ws, cx| {
        ws.agents = vec![
            detected(AgentId::OpenCode, "OpenCode", opencode),
            detected(AgentId::Droid, "Droid", Availability::NotInstalled),
        ];
        ws.navigate(Route::Settings(SettingsPage::Agents), cx);
    });
    trek.render(cx);
}

#[test]
fn sign_in_and_install_can_be_tried_again_after_an_attempt_that_went_nowhere() {
    run(async |cx| {
        let trek = open(cx);
        let ran = runs(&trek, cx);
        agents_page(&trek, cx, Availability::NeedsLogin);
        for (button, count) in [("login-opencode", 1), ("install-droid", 2)] {
            trek.click(cx, button);
            assert_eq!(ran.borrow().len(), count, "{button} runs its command");
            // The command is in a terminal Trek can't see the end of: the button waits, and
            // clicking it meanwhile does nothing more.
            agents_page(&trek, cx, Availability::NeedsLogin);
            trek.click(cx, button);
            assert_eq!(ran.borrow().len(), count, "{button} waits for the attempt");
        }
        // Scan again forgets the attempts: the buttons work.
        agents_page(&trek, cx, Availability::NeedsLogin);
        trek.click(cx, "rescan");
        for (button, count) in [("login-opencode", 3), ("install-droid", 4)] {
            agents_page(&trek, cx, Availability::NeedsLogin);
            trek.click(cx, button);
            assert_eq!(ran.borrow().len(), count, "{button} after Scan again");
        }
    });
}

#[test]
fn signing_in_is_forgotten_once_the_agent_is_signed_in() {
    run(async |cx| {
        let trek = open(cx);
        let ran = runs(&trek, cx);
        agents_page(&trek, cx, Availability::NeedsLogin);
        trek.click(cx, "login-opencode");
        assert_eq!(ran.borrow().len(), 1);
        // Signed in, then signed out again some time later: Sign in is there to use.
        agents_page(&trek, cx, Availability::Ready);
        assert!(!trek.visible(cx, "login-opencode"));
        agents_page(&trek, cx, Availability::NeedsLogin);
        trek.click(cx, "login-opencode");
        assert_eq!(ran.borrow().len(), 2);
    });
}

#[test]
fn the_agents_a_key_makes_ready_follow_the_keys_saved_and_removed() {
    run(async |cx| {
        let trek = open(cx);
        let openrouter = AgentId::Direct("openrouter".into());
        let ready = |trek: &Trek, cx: &mut TestAppContext| trek.read(cx, |ws, _| ws.ready_agents());
        assert!(!ready(&trek, cx).contains(&openrouter));
        // Saved behind Trek's back: drawing doesn't ask the Keychain, so nothing changes until
        // the agents are looked for again.
        trek_core::settings::secrets::set_api_key("openrouter", "sk-test-ready").unwrap();
        trek.render(cx);
        assert!(!ready(&trek, cx).contains(&openrouter), "never asked here");
        // What Trek saves and removes itself shows at once.
        trek.update(cx, |ws, cx| {
            ws.save_api_key("openrouter", "sk-test-ready", cx).detach()
        });
        cx.run_until_parked();
        assert!(ready(&trek, cx).contains(&openrouter));
        trek.update(cx, |ws, cx| ws.remove_api_key("openrouter", cx).detach());
        cx.run_until_parked();
        assert!(!ready(&trek, cx).contains(&openrouter));
        assert_eq!(trek_core::settings::secrets::api_key("openrouter"), None);
    });
}

/// The Keychain can take seconds to answer (6.6 in one report), so removing a key says so and the
/// window goes on drawing, instead of both waiting for it.
#[test]
fn the_window_never_waits_for_the_keychain() {
    run(async |cx| {
        trek_core::settings::secrets::set_api_key("groq", "sk-test-slow").unwrap();
        let trek = open(cx);
        // Tall enough for every provider's row without scrolling.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(2400.)),
        );
        trek.update(cx, |ws, cx| ws.open_settings(SettingsSection::ApiKeys, cx));
        trek.render(cx);
        assert!(trek.visible(cx, "del-groq"), "the saved key");
        // Not `trek.click` and `trek.render`, which let the background work finish first.
        trek.window(cx, |window, cx| {
            window.click("del-groq", cx);
        });
        trek_app::settings_view::shown::take();
        trek.window(cx, |window, cx| window.render_frame(cx));
        assert!(
            trek_app::settings_view::shown::take()
                .iter()
                .any(|t| t.contains("Removing…")),
            "drawn while the key is being removed"
        );
        trek.render(cx);
        assert!(!trek.visible(cx, "del-groq"));
        assert_eq!(trek_core::settings::secrets::api_key("groq"), None);
    });
}

#[test]
fn a_key_an_earlier_copy_saved_shows_as_locked_until_the_user_allows_access() {
    run(async |cx| {
        // Saved by "another build": macOS would only hand it over with the user's password.
        trek_core::keychain::plant_locked("deepseek", "sk-from-before");
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.open_settings(SettingsSection::ApiKeys, cx));
        trek_app::settings_view::shown::take();
        trek.render(cx);
        // Opening Trek and the page read it quietly: locked, not handed to anything.
        assert_eq!(trek_core::settings::secrets::api_key("deepseek"), None);
        assert!(
            trek.visible(cx, "allow-deepseek"),
            "Allow access is offered"
        );
        assert!(
            trek_app::settings_view::shown::take()
                .iter()
                .any(|t| t.contains("Trek never asks for them on its own")),
            "Trek says what macOS will ask before it asks"
        );
        // Allow access (the isolated store stands for the user allowing it at the prompt).
        trek.click(cx, "allow-deepseek");
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while trek.visible(cx, "allow-deepseek") {
            assert!(std::time::Instant::now() < deadline, "never unlocked");
            cx.background_executor.timer(Duration::from_millis(5)).await;
            trek.render(cx);
        }
        assert_eq!(
            trek_core::settings::secrets::api_key("deepseek").as_deref(),
            Some("sk-from-before")
        );
        assert!(
            trek.visible(cx, "del-deepseek"),
            "now a saved key, Remove offered"
        );
    });
}

#[test]
fn a_pairing_code_goes_from_settings_when_it_expires() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.offer_pairing(cx);
        });
        let offered = |trek: &Trek, cx: &TestAppContext| {
            trek.read(cx, |ws, _| ws.remote.as_ref().unwrap().offer.is_some())
        };
        assert!(offered(&trek, cx));
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        assert!(offered(&trek, cx), "still good a minute on");
        // A new code replaces it, and the first one's timer doesn't take the new one away.
        trek.update(cx, |ws, cx| ws.offer_pairing(cx));
        cx.executor()
            .advance_clock(Duration::from_secs(9 * 60 + 30));
        cx.run_until_parked();
        assert!(offered(&trek, cx), "the new code runs its own time");
        cx.executor().advance_clock(Duration::from_secs(60));
        cx.run_until_parked();
        assert!(!offered(&trek, cx), "expired, so no longer shown as good");
    });
}

/// Scroll Settings' page down by `by` points, as a wheel would.
fn scroll_settings(trek: &Trek, cx: &mut TestAppContext, by: f32) {
    let page = trek.bounds(cx, "settings-content").expect("the page");
    let wheel = gpui_kit::ScrollWheelEvent {
        position: page.center(),
        delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(-by))),
        ..Default::default()
    };
    trek.window(cx, |window, cx| {
        _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
    });
    trek.render(cx);
}

/// No two of the page's hairlines meet: where one list of rows follows another, there's one line
/// between them, as between any two rows.
fn lines_stand_apart(trek: &Trek, cx: &mut TestAppContext, place: &str) {
    let page = trek.bounds(cx, "settings-content").expect("the page");
    let mut lines: Vec<f32> = trek.window(cx, |window, _| {
        let scale = window.scale_factor();
        window
            .painted_quads()
            .iter()
            // A row's or a list's line: not a card's border (it has sides) or the window's own.
            .filter(|q| {
                let (wide, page) = (q.bounds.size.width.0 / scale, f32::from(page.size.width));
                q.border_widths.left.0 == 0. && wide > page / 2. && wide < page - 8.
            })
            .flat_map(|q| {
                let (top, bottom) = (q.bounds.top().0 / scale, q.bounds.bottom().0 / scale);
                let above = (q.border_widths.top.0 > 0.).then_some(top);
                // By its upper edge, as the other is.
                let below = q.border_widths.bottom.0 / scale;
                let below = (below > 0.).then_some(bottom - below);
                above.into_iter().chain(below)
            })
            .collect()
    });
    lines.sort_by(f32::total_cmp);
    // A border with nothing inside it is painted in strips, each with the whole one's bounds.
    lines.dedup();
    assert!(lines.len() > 2, "{place}: the rows' lines are on show");
    for pair in lines.windows(2) {
        let gap = pair[1] - pair[0];
        assert!(gap > 3., "{place}: two lines {gap} apart, of {lines:?}");
    }
}

#[test]
fn the_pairing_codes_fingerprint_stays_inside_its_card() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            ws.offer_pairing(cx);
            // As a server with its certificate has it (the test one has none): a link that long
            // makes the QR code as large as a real one.
            let offer = ws.remote.as_mut().unwrap().offer.as_mut().unwrap();
            offer.code = "GBFV-23F4".into();
            offer.fingerprint = Some("6586-47C9-BF84-93CD".into());
            offer.url = format!(
                "trek://pair?host=127.0.0.1:7431&code=GBFV-23F4&name=Test%E2%80%99s%20MacBook%20Air&hid={}&fp={}",
                "0".repeat(36),
                "0".repeat(64)
            );
            ws.navigate(Route::Settings(SettingsPage::Mobile), cx)
        });
        trek.render(cx);
        scroll_settings(&trek, cx, 500.);
        let card = trek.bounds(cx, "mobile-pairing").expect("the pairing card");
        let fingerprint = trek
            .bounds(cx, "pair-fingerprint")
            .expect("the fingerprint");
        assert!(
            fingerprint.right() <= card.right() && fingerprint.bottom() <= card.bottom(),
            "{fingerprint:?} in {card:?}"
        );
    });
}

#[test]
fn an_isolated_run_shows_no_iphone_install_of_the_users() {
    use trek_app::remote::phone_update;
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Mobile), cx)
        });
        trek.render(cx);
        // Whatever the phone updater of this Mac recorded of the user's iPhone stays out.
        assert_eq!(phone_update::last_attempt(), None);
        assert!(
            !trek.visible(cx, "mobile-update-phone"),
            "no iPhone to speak of"
        );
        // The run's own record, in its data folder, is the one read.
        let dir = trek_core::paths::data_dir().join("phone-update");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("last"),
            "at=1793390000\nresult=ok\nline=Installed Trek 0.4.27 on the iPhone (Test iPhone)\n",
        )
        .unwrap();
        assert_eq!(
            phone_update::last_attempt().map(|a| a.line),
            Some("Installed Trek 0.4.27 on the iPhone (Test iPhone)".into())
        );
        // And it never builds for or installs on the iPhone this Mac reaches.
        assert!(trek.update(cx, |ws, cx| ws.update_phone(None, cx)).is_err());
        assert!(!trek.read(cx, |ws, _| ws.phone_update.running));
    });
}

/// An iPhone's Trek comes from the App Store; "Update phone now" is there only for who already
/// builds it on this Mac.
#[test]
fn an_iphones_updates_come_from_the_app_store_unless_this_mac_builds_them() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.start_test_remote();
            let remote = ws.remote.as_mut().unwrap();
            remote.devices.push(trek_remote::DeviceInfo {
                device_id: "phone".into(),
                name: "Test iPhone".into(),
                paired_at: 0,
                last_seen_at: None,
                app_version: Some("0.4.80 (900)".into()),
                platform: Some("ios".into()),
                can: vec![],
                pair_again: false,
            });
            ws.navigate(Route::Settings(SettingsPage::Mobile), cx)
        });
        trek.render(cx);
        lines_stand_apart(&trek, cx, "at the top");
        scroll_settings(&trek, cx, 2000.);
        lines_stand_apart(&trek, cx, "at the end");
        assert!(trek.visible(cx, "mobile-app-store"));
        assert!(!trek.visible(cx, "mobile-update-phone"));

        let dir = trek_core::paths::data_dir().join("phone-update");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("installed"), "version=0.4.80\ndevice=test\n").unwrap();
        trek.update(cx, |_, cx| cx.notify());
        trek.render(cx);
        let here = cfg!(target_os = "macos");
        assert_eq!(trek.visible(cx, "mobile-update-phone"), here);
        assert_eq!(trek.visible(cx, "mobile-app-store"), !here);
        lines_stand_apart(&trek, cx, "with the phone built here");

        // The updater's own word that the phone's app is the store's.
        std::fs::write(dir.join("store"), "").unwrap();
        trek.update(cx, |_, cx| cx.notify());
        trek.render(cx);
        assert!(trek.visible(cx, "mobile-app-store"));
        assert!(!trek.visible(cx, "mobile-update-phone"));
    });
}

#[test]
fn phone_notifications_say_a_phones_browser_needs_the_phone_server() {
    run(async |cx| {
        let trek = common::open_with(cx, |s| {
            s.mobile.enabled = false;
            s.mobile.push = true;
        });
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Notifications), cx)
        });
        trek.render(cx);
        scroll_settings(&trek, cx, 2000.);
        assert!(trek.visible(cx, "push-web-off"), "says why none gets them");
        assert!(!trek.visible(cx, "push-web-none"));
        // With phones let in, it says how to pair one instead.
        trek.update(cx, |ws, cx| {
            ws.settings.mobile.enabled = true;
            ws.start_test_remote();
            cx.notify();
        });
        trek.render(cx);
        assert!(!trek.visible(cx, "push-web-off"));
        assert!(trek.visible(cx, "push-web-none"));
    });
}

/// With "Let your phone connect" off, the paired phones (and the machines paired with this one)
/// are still listed, and Unpair takes one off the devices file the phone server reads when it
/// starts, so a lost phone can be unpaired without letting phones in first. With none paired, the
/// page says what pairing is and how to start.
#[test]
fn paired_phones_are_listed_and_unpaired_with_the_phone_server_off() {
    run(async |cx| {
        let file = trek_core::paths::data_dir()
            .join("mobile")
            .join("devices.json");
        let _ = std::fs::remove_file(&file);
        let trek = common::open_with(cx, |s| s.mobile.enabled = false);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Mobile), cx)
        });
        trek_app::settings_view::shown::take();
        trek.render(cx);
        let said = trek_app::settings_view::shown::take();
        scroll_settings(&trek, cx, 600.);
        assert!(
            trek.visible(cx, "mobile-paired-none"),
            "says what pairing is"
        );
        assert!(said.iter().any(
            |t| t.contains("None yet. A paired phone shows your threads")
                && t.contains("turn on Let your phone connect above")
        ));

        // Two devices paired while the server ran: a phone, and a Mac that drives this one.
        let mut registry = trek_remote::DeviceRegistry::load(&file).unwrap();
        registry
            .register("lost-phone", "Lost iPhone", 1_700_000_000_000)
            .unwrap();
        registry
            .register("studio", "Studio", 1_700_000_000_000)
            .unwrap();
        drop(registry);
        let mut saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        saved["devices"][0]["platform"] = "ios".into();
        saved["devices"][1]["platform"] = "macos".into();
        std::fs::write(&file, serde_json::to_vec(&saved).unwrap()).unwrap();
        trek.update(cx, |ws, cx| {
            *ws.saved_devices.borrow_mut() = None;
            cx.notify()
        });
        trek.render(cx);
        scroll_settings(&trek, cx, 600.);
        assert!(trek.visible(cx, "mobile-revoke-lost-phone"));
        assert!(trek.visible(cx, "mobile-revoke-studio"), "machines too");
        assert!(
            trek.visible(cx, "mobile-unpair-offline"),
            "says it can't tell it"
        );
        assert!(!trek.visible(cx, "mobile-paired-none"));

        trek.click(cx, "mobile-revoke-lost-phone");
        trek.render(cx);
        let left = trek_remote::DeviceRegistry::load(&file).unwrap().list();
        assert_eq!(
            left.iter()
                .map(|d| d.device_id.as_str())
                .collect::<Vec<_>>(),
            ["studio"],
            "its token is gone from the file the server reads"
        );
        assert!(!trek.visible(cx, "mobile-revoke-lost-phone"));
        assert!(trek.visible(cx, "mobile-revoke-studio"));
    });
}

/// Back to threads returns to the thread or draft Settings was opened from, whatever pages were
/// visited in between.
#[test]
fn leaving_settings_returns_to_where_it_was_opened_from() {
    run(async |cx| {
        let trek = open(cx);
        let id = trek.quiet_thread(cx);
        let draft = Route::Draft {
            project: Some(trek.project.clone()),
        };
        for from in [Route::Thread(id), draft] {
            trek.update(cx, |ws, cx| {
                ws.navigate(from.clone(), cx);
                ws.navigate(Route::Settings(SettingsPage::General), cx);
                ws.navigate(Route::Settings(SettingsPage::Agents), cx);
            });
            trek.render(cx);
            trek.click(cx, "settings-back");
            assert_eq!(trek.read(cx, |ws, _| ws.route.clone()), from);
        }
    });
}

#[test]
fn the_settings_scroll_container_can_be_found_by_the_driver() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Tools), cx)
        });
        trek.render(cx);
        assert!(trek.visible(cx, "settings-content"));
    });
}

/// Settings › Tools › Video says what Trek downloads for the video watcher (no Homebrew or winget
/// needed), how far a download has got, and why one couldn't be made, with a way to try again.
#[test]
fn the_video_tools_say_what_trek_downloads_and_how_far_it_has_got() {
    use trek_app::workspace::MediaSetup;
    use trek_core::media_tools::{Progress, Tool};
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Tools), cx)
        });
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(4000.)),
        );
        trek_app::settings_view::shown::take();
        trek.render(cx);
        trek.render(cx);
        let said = trek_app::settings_view::shown::take();
        let plan = trek_core::media_tools::plan(Tool::Ffmpeg).expect("a build for this computer");
        assert!(
            said.iter().any(|t| t.contains(&format!(
                "Trek downloads ffmpeg ({}) the first time an agent watches a video",
                plan.size_text()
            ))),
            "{said:?}"
        );
        assert!(
            said.iter()
                .any(|t| t.contains("Trek downloads yt-dlp (about"))
        );
        // Downloading: how far, in words.
        trek.update(cx, |ws, cx| {
            ws.media_setup = Some(MediaSetup::Downloading {
                tool: Tool::Ffmpeg,
                progress: Some(Progress::Downloading {
                    done: 42,
                    total: 100,
                }),
            });
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "ffmpeg-media-status"));
        // Failed: why, and again.
        trek.update(cx, |ws, cx| {
            ws.media_setup = Some(MediaSetup::Failed {
                tool: Tool::Ffmpeg,
                error: "Couldn't reach the download.".into(),
            });
            cx.notify();
        });
        trek.render(cx);
        assert!(trek.visible(cx, "ffmpeg-media-status"));
        assert!(trek.visible(cx, "install-ffmpeg"), "Try again");
        assert!(
            !trek.visible(cx, "yt-dlp-media-status"),
            "the other tool says nothing"
        );
    });
}

/// Passwords & Keys has no Passkeys section until one is saved: there's nothing to show, and
/// nothing to wonder about. The switch for making them is with the Browser's settings, and says
/// why the ones in Apple Passwords aren't here.
#[cfg(target_os = "macos")]
#[test]
fn passkeys_show_only_once_there_is_one() {
    use trek_app::settings_view::shown;
    run(async |cx| {
        let store = trek_passkeys::Store::default();
        for old in store.list().unwrap() {
            store.remove(&old.id).unwrap();
        }
        let trek = open(cx);
        let said = |trek: &Trek, cx: &mut TestAppContext, page| {
            trek.update(cx, |ws, cx| ws.open_settings(page, cx));
            trek.render(cx);
            shown::take();
            trek.render(cx);
            shown::take()
        };
        let page = said(&trek, cx, SettingsPage::Passwords);
        for section in ["Your password manager", "Saved in Trek"] {
            assert!(page.iter().any(|s| s == section), "{section}: {page:?}");
        }
        assert!(!page.iter().any(|s| s == "Passkeys"), "{page:?}");
        store
            .add(
                serde_json::from_value(serde_json::json!({
                    "id": "cGFzc2tleQ",
                    "rp_id": "example.com",
                    "user_handle": "dXNlcg",
                    "user_name": "pat@example.com",
                    "public_key": "",
                    "key": "plain:",
                    "created": 1_700_000_000,
                }))
                .unwrap(),
            )
            .unwrap();
        let page = said(&trek, cx, SettingsPage::Passwords);
        assert!(
            page.iter().any(|s| s == "Passkeys") && page.iter().any(|s| s == "example.com"),
            "{page:?}"
        );
        store.remove("cGFzc2tleQ").unwrap();
        assert!(
            !said(&trek, cx, SettingsPage::Passwords)
                .iter()
                .any(|s| s == "Passkeys")
        );
        let tools = said(&trek, cx, SettingsPage::Tools);
        assert!(
            tools.iter().any(|s| s.contains("Apple Passwords")),
            "{tools:?}"
        );
        assert!(
            tools.iter().any(|s| s == "Passkeys made in Trek"),
            "the switch is with the Browser's own: {tools:?}"
        );
    });
}

#[test]
fn a_saved_key_can_be_copied_and_says_where_it_lives() {
    run(async |cx| {
        // Gemini: a provider the other tests here leave alone (the store is shared in-process),
        // and a row near the top, in view without scrolling.
        trek_core::settings::secrets::set_api_key("google", "sk-test-copy").unwrap();
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.open_settings(SettingsSection::ApiKeys, cx));
        trek_app::settings_view::shown::take();
        trek.render(cx);
        assert!(trek.visible(cx, "copy-google"), "Copy is offered");
        assert!(trek.visible(cx, "del-google"), "Remove is offered");
        // The status says which item holds it, so Keychain Access or Credential Manager can find
        // it: the Keychain's service, or the credential's name (`google.dev.trek.Trek`).
        let item = if cfg!(windows) {
            format!("google.{}", trek_core::keychain::SERVICE)
        } else {
            trek_core::keychain::SERVICE.to_string()
        };
        assert!(
            trek_app::settings_view::shown::take()
                .iter()
                .any(|t| t.contains(&item)),
            "the status names the item that holds the key"
        );
        trek.click(cx, "copy-google");
        trek.render(cx);
        assert_eq!(
            cx.read_from_clipboard().and_then(|c| c.text()).as_deref(),
            Some("sk-test-copy")
        );
    });
}

/// Anthropic's workspace ID is asked for under its key only when the key is an organization's
/// (Anthropic says so when asked about the key, or when its models are listed at launch), and
/// shown while one is saved.
#[test]
fn the_workspace_id_shows_only_for_a_key_that_needs_one() {
    run(async |cx| {
        trek_core::settings::secrets::set_api_key("anthropic", "sk-test-org").unwrap();
        let trek = open(cx);
        trek.update(cx, |ws, cx| ws.open_settings(SettingsSection::ApiKeys, cx));
        trek.render(cx);
        let asks = |trek: &Trek, cx: &mut TestAppContext| {
            trek.render(cx);
            trek.visible(cx, "save-anthropic-workspace")
        };
        assert!(trek.visible(cx, "del-anthropic"), "the saved key");
        assert!(!asks(&trek, cx), "a key like most needs no workspace");

        // Anthropic says it needs one: its models couldn't be listed at launch.
        trek.update(cx, |ws, cx| ws.anthropic_needs_workspace(cx));
        assert!(asks(&trek, cx));
        assert_eq!(
            trek.read(cx, |ws, _| ws.key_check_note("anthropic")),
            Some(("Needs a workspace ID. The key is valid.".to_string(), false))
        );

        // Another key saved in its place: nothing to ask until Anthropic says so of that one.
        trek.update(cx, |ws, cx| {
            ws.save_api_key("anthropic", "sk-test-org-2", cx).detach()
        });
        cx.run_until_parked();
        assert!(!asks(&trek, cx));
        trek.update(cx, |ws, cx| {
            ws.key_checks.insert("anthropic".into(), None);
            ws.key_checked("anthropic", trek_agents::KeyCheck::NeedsWorkspace, cx)
        });
        assert!(asks(&trek, cx));

        // Removed with its key.
        trek.click(cx, "del-anthropic");
        cx.run_until_parked();
        assert!(!asks(&trek, cx));
        assert_eq!(trek_core::settings::secrets::api_key("anthropic"), None);

        // One saved shows, whatever Anthropic was last asked, so it can be changed or removed.
        trek_core::settings::secrets::set_api_key("anthropic", "sk-test-org").unwrap();
        trek_core::settings::secrets::set_anthropic_workspace("wrkspc_test").unwrap();
        let again = open(cx);
        again.update(cx, |ws, cx| ws.open_settings(SettingsSection::ApiKeys, cx));
        assert!(asks(&again, cx));
        again.click(cx, "del-anthropic-workspace");
        cx.run_until_parked();
        assert!(!asks(&again, cx));
        assert_eq!(trek_core::settings::secrets::anthropic_workspace(), None);
        trek_core::settings::secrets::delete_api_key("anthropic").unwrap();
    });
}

#[test]
fn a_trek_replaced_on_disk_offers_a_restart_in_place_of_allow() {
    // The Mac's permission rows; Windows asks for none, and Linux has no computer use.
    if !trek_app::words::is_mac() {
        return;
    }
    run(async |cx| {
        use trek_app::permissions::{Permission, Status, fake};
        fake::set(Permission::Accessibility, Status::Replaced);
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Tools), cx)
        });
        // Tall enough for the computer use rows without scrolling.
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(2400.)),
        );
        trek.render(cx);
        trek.render(cx);
        assert!(
            trek.visible(cx, "ax-perm-restart"),
            "a permission macOS set aside offers Restart Trek, not the pane"
        );
        assert!(
            trek.visible(cx, "sr-perm"),
            "one that was never granted still offers Allow"
        );
    });
}

/// Custom… at the foot of the window (where the driver's `reveal` leaves a row it scrolled to)
/// opens its editor under the row in view, not below the page's edge: the page scrolls to it.
/// Both sizes, on whichever platform runs it (Windows' Appearance page is laid out apart).
#[test]
fn custom_opens_its_editor_in_view_from_the_foot_of_the_page() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Appearance), cx)
        });
        trek.render(cx);
        for (control, editor) in [("zoom-size", "zoom-custom"), ("text-size", "text-custom")] {
            scroll_settings(&trek, cx, -100_000.);
            let mut steps = 0;
            while trek.bounds(cx, (control, 4usize)).is_none() {
                scroll_settings(&trek, cx, 250.);
                steps += 1;
                assert!(steps < 60, "{control} never came into view");
            }
            // The control's foot on the page's foot.
            let page = trek.bounds(cx, "settings-content").expect("the page");
            let at = trek.bounds(cx, (control, 4usize)).expect("drawn");
            scroll_settings(&trek, cx, f32::from(at.bottom() - page.bottom()) + 2.);
            assert!(
                trek.bounds(cx, (control, 4usize)).is_some(),
                "{control} still in view"
            );
            trek.click(cx, (control, 4usize));
            trek.render(cx);
            trek.render(cx);
            let shown = trek
                .bounds(cx, editor)
                .unwrap_or_else(|| panic!("{editor} drawn"));
            assert!(
                shown.bottom() <= page.bottom(),
                "{editor} ends at {:?}, the page at {:?}",
                shown.bottom(),
                page.bottom()
            );
        }
    });
}

/// In a short window, the settings list's last pages (Privacy, About) are below the edge: the
/// list scrolls to them under Back to threads, which stays put.
#[test]
fn a_short_windows_settings_list_scrolls_to_its_last_pages() {
    run(async |cx| {
        let trek = open(cx);
        cx.simulate_window_resize(
            trek.window,
            gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(560.)),
        );
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx)
        });
        trek.render(cx);
        let edge = gpui_kit::px(560.);
        let on_screen = |trek: &Trek, cx: &mut TestAppContext, id: &'static str| {
            trek.bounds(cx, id).is_some_and(|b| b.bottom() <= edge)
        };
        assert!(
            !on_screen(&trek, cx, "About"),
            "About starts below the edge"
        );
        let list = trek.bounds(cx, "settings-nav-scroll").expect("the list");
        let wheel = gpui_kit::ScrollWheelEvent {
            position: list.center(),
            delta: gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
                gpui_kit::px(0.),
                gpui_kit::px(-2000.),
            )),
            ..Default::default()
        };
        trek.window(cx, |window, cx| {
            _ = window.dispatch_event(gpui_kit::InputEvent::to_platform_input(wheel), cx)
        });
        trek.render(cx);
        for page in ["Privacy", "About"] {
            assert!(on_screen(&trek, cx, page), "{page} scrolled into view");
        }
        assert_eq!(
            trek.bounds(cx, "settings-nav-scroll"),
            Some(list),
            "the list stays under Back to threads"
        );
        trek.click(cx, "About");
        assert_eq!(
            trek.update(cx, |ws, _| ws.route.clone()),
            Route::Settings(SettingsPage::About)
        );
    });
}

/// General, drawn tall enough for every row, and what its rows say.
fn general_page(trek: &Trek, cx: &mut TestAppContext) -> Vec<String> {
    cx.simulate_window_resize(
        trek.window,
        gpui_kit::size(gpui_kit::px(1280.), gpui_kit::px(3000.)),
    );
    trek.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::General), cx)
    });
    trek.render(cx);
    trek_app::settings_view::shown::take();
    trek.render(cx);
    trek_app::settings_view::shown::take()
}

/// The names of what a tree holds of `role`, in order.
fn named(trek: &Trek, cx: &mut TestAppContext, role: gpui_kit::accesskit::Role) -> Vec<String> {
    fn walk(
        node: accesskit_consumer::Node,
        role: gpui_kit::accesskit::Role,
        out: &mut Vec<String>,
    ) {
        if node.role() == role {
            out.push(node.label().unwrap_or_default());
        }
        for child in node.children() {
            walk(child, role, out);
        }
    }
    let mut out = Vec::new();
    walk(trek.a11y_tree(cx).state().root(), role, &mut out);
    out
}

/// The menu of Dictation language, opened.
fn dictation_languages(trek: &Trek, cx: &mut TestAppContext) -> Vec<String> {
    trek.click(cx, "dictation-language");
    trek.render(cx);
    named(trek, cx, gpui_kit::accesskit::Role::MenuItem)
}

/// Pick the `nth` of the open menu by the keyboard, and draw the page again.
fn pick(trek: &Trek, cx: &mut TestAppContext, nth: usize) {
    for _ in 0..=nth {
        trek.press(cx, "down");
    }
    trek.press(cx, "enter");
    trek.render(cx);
}

/// What Settings has, and what its file has.
fn dictates_in(trek: &Trek, cx: &TestAppContext) -> Option<String> {
    let now = trek.read(cx, |ws, _| ws.settings.general.dictation_language.clone());
    let saved = trek_core::settings::Settings::load()
        .general
        .dictation_language;
    assert_eq!(now, saved, "saved as it's chosen");
    now
}

/// On Windows and Linux the language is worked out unless one is chosen: the row says Detect,
/// lists every language the speech model knows with the computer's own first, and the next take is
/// asked for in the one chosen, without a restart. The speech model's row stands right below.
#[test]
fn dictation_detects_the_language_until_one_is_chosen() {
    use trek_app::dictate::{fake, tongues};
    run(async |cx| {
        let _windows = trek_app::words::pretend(true);
        let dictation = fake::install();
        dictation.keep_model(148_000_000);
        let trek = open(cx);
        let said = general_page(&trek, cx);
        let at = |title: &str| {
            said.iter()
                .position(|s| s == title)
                .unwrap_or_else(|| panic!("no {title} in {said:?}"))
        };
        // Each row says its title and its description.
        assert_eq!(at("Dictation language"), at("Send by voice") + 2);
        assert_eq!(at("Dictation"), at("Dictation language") + 2);
        assert!(trek.visible(cx, "dictation-model-remove"));
        let note = &said[at("Dictation language") + 1];
        assert!(note.contains("Detect") && !note.contains("Apple"), "{note}");

        let listed = dictation_languages(&trek, cx);
        assert_eq!(listed[..3], ["Detect", "English", "Afrikaans"]);
        assert_eq!(listed.len(), 1 + tongues::ALL.len());
        pick(&trek, cx, 2);
        assert_eq!(dictates_in(&trek, cx).as_deref(), Some("af"));
        let ask = |cx: &mut TestAppContext| {
            trek.update(cx, |ws, cx| ws.new_thread(cx));
            trek.render(cx);
            trek.click(cx, "dictate");
            trek.click(cx, "voice-cancel");
            dictation.asked_in()
        };
        assert_eq!(ask(cx).as_deref(), Some("af"), "the next take");

        general_page(&trek, cx);
        dictation_languages(&trek, cx);
        pick(&trek, cx, 0);
        assert_eq!(dictates_in(&trek, cx), None, "Detect again");
        assert_eq!(ask(cx), None);
    });
}

/// Apple's recognizer can't work a language out: unless one is chosen it's the system's, which the
/// menu names, and only the languages Apple has are there to choose.
#[test]
fn on_a_mac_dictation_lists_what_apples_recognizer_knows() {
    use trek_app::dictate::{Recognizer, fake};
    run(async |cx| {
        let _mac = trek_app::words::pretend(false);
        let dictation = fake::install();
        dictation.recognizes(Recognizer::Apple, &["de-AT", "de-DE", "nb-NO", "en-GB"]);
        let trek = open(cx);
        let said = general_page(&trek, cx);
        let row = said.iter().position(|s| s == "Dictation language");
        let note = &said[row.expect("the row") + 1];
        assert!(note.contains("Apple") && !note.contains("Detect"), "{note}");
        assert!(!said.iter().any(|s| s == "Dictation"), "no model to remove");
        assert_eq!(
            dictation_languages(&trek, cx),
            ["Same as system (English)", "English", "Deutsch", "Norsk"]
        );
        pick(&trek, cx, 2);
        assert_eq!(dictates_in(&trek, cx).as_deref(), Some("de"));
    });
}

/// Where Trek can't take dictation there's no language to choose for it.
#[test]
fn without_dictation_there_is_no_language_row() {
    run(async |cx| {
        let trek = open(cx);
        let said = general_page(&trek, cx);
        assert!(said.iter().any(|s| s == "Send by voice"));
        assert!(!said.iter().any(|s| s == "Dictation language"), "{said:?}");
    });
}
