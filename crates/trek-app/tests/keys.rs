//! Shortcuts through the real window: the keys the table gives are the ones that work, and the
//! Keyboard Shortcuts page shows the table.

mod common;

use common::{open, run};
use gpui_kit::SharedString;
use trek_app::keys::{self, Id};
use trek_app::settings_view::shown;
use trek_app::workspace::{Route, SettingsPage};

/// The platform's own spelling of ⌘K opens the palette (Ctrl+K on Windows), and again closes it.
#[test]
fn the_palette_opens_with_the_platforms_own_keys() {
    run(async |cx| {
        let trek = open(cx);
        trek.press(cx, &keys::keystroke(Id::OpenPalette));
        trek.render(cx);
        assert!(trek.visible(cx, "palette"));
        trek.press(cx, "escape");
        trek.render(cx);
        assert!(!trek.visible(cx, "palette"));
    });
}

/// Ctrl+K itself, as a Windows keyboard sends it (no ⌘ there). Windows' keys are bound on both
/// platforms' runners (`with_mac(false, …)`), so the Mac's CI checks them too.
#[test]
fn ctrl_k_opens_the_palette_on_windows() {
    run(async |cx| {
        let trek = keys::with_mac(false, || open(cx));
        trek.press(cx, "ctrl-k");
        trek.render(cx);
        assert!(trek.visible(cx, "palette"));
        trek.press(cx, "escape");
        // Ctrl+Shift+P too: the way in that the terminal panel lets through.
        trek.press(cx, "ctrl-shift-p");
        trek.render(cx);
        assert!(trek.visible(cx, "palette"));
    });
}

/// On Windows, Alt+Shift+E (not Ctrl+Alt+E, which is AltGr on many layouts) switches Agents and
/// Editor. Bound as Windows binds it, on both platforms' runners.
#[test]
fn alt_shift_e_switches_to_the_editor_on_windows() {
    run(async |cx| {
        let trek = keys::with_mac(false, || open(cx));
        assert!(!trek.read(cx, |ws, _| ws.ide()));
        trek.press(cx, "ctrl-alt-e");
        assert!(
            !trek.read(cx, |ws, _| ws.ide()),
            "Ctrl+Alt+E is AltGr's, not Trek's"
        );
        trek.press(cx, "alt-shift-e");
        assert!(trek.read(cx, |ws, _| ws.ide()));
    });
}

/// Windows has no Hide and no Minimize shortcut: nothing is bound to the Mac's keys for them,
/// and the Mac keeps its own. Read for both platforms on either.
#[test]
fn windows_has_no_hide_or_minimize_keys() {
    assert!(keys::hint_for(Id::HideApp, false).is_empty());
    assert!(keys::hint_for(Id::Minimize, false).is_empty());
    assert!(!keys::hint_for(Id::HideApp, true).is_empty());
    assert!(!keys::hint_for(Id::Minimize, true).is_empty());
}

/// The page draws the table's rows (the ones on the first screen; the rest scroll).
#[test]
fn the_shortcuts_page_shows_the_tables_rows() {
    run(async |cx| {
        let trek = open(cx);
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Shortcuts), cx)
        });
        trek.render(cx);
        let page = keys::page(keys::is_mac(), false, &[]);
        assert_eq!(page[0].0, "Threads");
        for row in &page[0].1 {
            // A command's row is named by its id; one the user can't change, by its title.
            let id = match row {
                keys::Row::Command(c) => c.name.clone(),
                keys::Row::Fixed(title, _) => title.to_string(),
            };
            assert!(
                trek.visible(cx, SharedString::from(format!("shortcut-{id}"))),
                "{id}"
            );
        }
    });
}

/// The search's placeholder, and the answer waiting under a command: why its new keys are refused,
/// or whose they are.
#[test]
fn the_shortcuts_page_follows_a_change_of_language() {
    run(async |cx| {
        let trek = open(cx);
        trek_i18n::test::preview(true);
        trek_i18n::apply(Some("en"));
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::Shortcuts), cx)
        });
        trek.render(cx);
        let mac = keys::is_mac();
        let page = || keys::page(mac, false, &[]);
        // A command of the first section, on screen without scrolling, and the keys of another that
        // works in the same place.
        let (name, taken) = {
            let page = page();
            let all = keys::commands(&page);
            keys::commands(&page[..1])
                .into_iter()
                .find_map(|me| {
                    all.iter()
                        .filter_map(|c| c.keys.clone())
                        .find(|k| {
                            keys::refusal(k, mac, me.plain_ok).is_none()
                                && !keys::conflicts(&all, &me.name, k, mac).is_empty()
                        })
                        .map(|k| (me.name.clone(), k))
                })
                .expect("two commands that can want the same keys")
        };
        for (pressed, refused) in [("a", true), (taken.as_str(), false)] {
            trek_i18n::apply(Some("en"));
            trek.click(cx, SharedString::from(format!("shortcut-keys-{name}")));
            trek.press(cx, pressed);
            for (code, search) in [("en", "Search shortcuts"), ("it", "Cerca scorciatoie")] {
                trek_i18n::apply(Some(code));
                shown::take();
                trek.update(cx, |_, cx| cx.notify());
                trek.render(cx);
                let said = shown::take();
                assert!(said.iter().any(|s| s == search), "{code}: {said:?}");
                let reason = if refused {
                    keys::refusal(pressed, mac, false).unwrap()
                } else {
                    let page = page();
                    keys::conflicts(&keys::commands(&page), &name, pressed, mac)[0]
                        .title
                        .clone()
                };
                assert!(
                    said.iter().any(|s| s.contains(&reason)),
                    "{code}: no {reason:?} in {said:?}"
                );
            }
        }
        trek_i18n::set(trek_i18n::english());
        trek_i18n::test::preview(false);
    });
}
