//! The model menu says what each model is for, in its maker's words, and keeps the older ones under
//! one row: each model once, the one in use always in sight, and nothing but the menu offering the
//! older Claude ones.

mod common;

use accesskit_consumer::{Node, common_filter};
use common::{Trek, mock, open, run};
use gpui_kit::accesskit::{Role, Toggled};
use gpui_kit::{Pixels, Point, TestAppContext, point, px, size};
use serde_json::json;
use trek_app::workspace::bots::NewTrekBot;
use trek_app::workspace::{Prefs, Route, SettingsPage};
use trek_core::catalog::{ModelInfo, OLDER_CLAUDE, mark_older_codex};
use trek_core::detect::{Availability, DetectedAgent};
use trek_core::{AgentId, Effort};
use trek_remote as tr;

/// What Claude Code lists: the current model of each line.
const NOW: &[(&str, &str, &str)] = &[
    (
        "claude-opus-5-6",
        "Opus 5.6",
        "For complex work and everyday tasks",
    ),
    (
        "claude-fable-5-2",
        "Fable 5.2",
        "For your toughest challenges",
    ),
    (
        "claude-sonnet-5-6",
        "Sonnet 5.6",
        "Most efficient for simpler tasks",
    ),
    ("claude-haiku-5-5", "Haiku 5.5", "Fastest for quick answers"),
];

fn model(id: &str, name: &str, about: Option<&str>) -> ModelInfo {
    ModelInfo {
        about: about.map(str::to_string),
        ..ModelInfo::new(id, name, 1, &[Effort::Low, Effort::High, Effort::Max])
    }
}

fn ready(agent: AgentId) -> DetectedAgent {
    DetectedAgent {
        name: agent.display_name(),
        agent,
        path: None,
        version: None,
        availability: Availability::Ready,
        models: vec![],
        install_hint: None,
    }
}

/// Claude Code says what it lists.
fn claude_lists(trek: &Trek, cx: &mut TestAppContext, models: Vec<ModelInfo>) {
    trek.update(cx, |ws, cx| {
        let status = trek_agents::AgentStatus {
            models,
            logged_in: true,
            ..Default::default()
        };
        (ws.agent_status).insert(AgentId::ClaudeCode.key(), status);
        cx.notify();
    });
}

fn now() -> Vec<ModelInfo> {
    (NOW.iter()
        .map(|(id, name, about)| model(id, name, Some(about))))
    .collect()
}

fn choose(trek: &Trek, cx: &mut TestAppContext, agent: AgentId, id: Option<&str>) {
    trek.update(cx, |ws, cx| {
        let prefs = Prefs {
            agent,
            model: id.map(str::to_string),
            ..ws.prefs()
        };
        ws.set_prefs(prefs, cx);
    });
}

fn chosen(trek: &Trek, cx: &TestAppContext) -> Option<String> {
    trek.read(cx, |ws, _| ws.prefs().model)
}

/// A new thread on Claude Code, which has said what it lists. In a window tall enough for it all.
fn on_claude(cx: &mut TestAppContext, id: Option<&str>) -> Trek {
    let trek = open(cx);
    cx.simulate_window_resize(trek.window, size(px(1100.), px(1500.)));
    trek.update(cx, |ws, _| {
        ws.agents.push(ready(AgentId::ClaudeCode));
        ws.agents.push(ready(AgentId::Codex));
    });
    claude_lists(&trek, cx, now());
    choose(&trek, cx, AgentId::ClaudeCode, id);
    trek
}

fn open_list(trek: &Trek, cx: &mut TestAppContext) {
    trek.render(cx);
    trek.click(cx, "model-pill");
    trek.render(cx);
    trek.click(cx, "mm-model");
    // Once to open, once at the scroll it opens on.
    trek.render(cx);
    trek.render(cx);
}

fn close_list(trek: &Trek, cx: &mut TestAppContext) {
    trek.press(cx, "escape");
    trek.render(cx);
    assert!(!trek.visible(cx, "mm-model"), "closed");
}

/// A row of the list, as a screen reader meets it.
#[derive(Debug, PartialEq)]
struct Row {
    name: String,
    about: Option<String>,
    /// It has the tick.
    on: bool,
    /// For a row that opens others: whether it has.
    expanded: Option<bool>,
    place: (usize, usize),
}

fn nodes<'a>(node: Node<'a>, out: &mut Vec<Node<'a>>) {
    for child in node.filtered_children(common_filter) {
        out.push(child);
        nodes(child, out);
    }
}

fn rows(trek: &Trek, cx: &mut TestAppContext) -> Vec<Row> {
    let tree = trek.a11y_tree(cx);
    let mut all = vec![];
    nodes(tree.state().root(), &mut all);
    (all.iter().filter(|n| n.role() == Role::ListBoxOption))
        .map(|n| Row {
            name: n.label().unwrap_or_default(),
            about: n.description(),
            on: n.is_selected() == Some(true) || n.toggled() == Some(Toggled::True),
            expanded: n.data().is_expanded(),
            place: (
                n.data().position_in_set().unwrap_or_default(),
                n.data().size_of_set().unwrap_or_default(),
            ),
        })
        .collect()
}

fn names(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|r| r.name.as_str()).collect()
}

fn ticked(rows: &[Row]) -> Vec<&str> {
    (rows.iter().filter(|r| r.on).map(|r| r.name.as_str())).collect()
}

const CURRENT: [&str; 4] = ["Opus 5.6", "Fable 5.2", "Sonnet 5.6", "Haiku 5.5"];

#[test]
fn older_models_are_one_row_that_opens_in_place() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        open_list(&trek, cx);
        let closed = rows(&trek, cx);
        let mut want = CURRENT.to_vec();
        want.push("Older models, 8");
        assert_eq!(names(&closed), want);
        // What each is for, as its maker says it, on the row and read with it.
        for (row, (id, _, about)) in closed.iter().zip(NOW) {
            assert_eq!(row.about.as_deref(), Some(*about));
            assert!(trek.visible(cx, format!("about-{}-{id}", AgentId::ClaudeCode.key())));
        }
        assert_eq!(closed[4].expanded, Some(false));
        assert_eq!(ticked(&closed), ["Opus 5.6"], "the one it runs on");

        trek.click(cx, "models-older");
        let all = rows(&trek, cx);
        assert_eq!(names(&all)[..5], want, "nothing above it changed places");
        assert_eq!(all[4].expanded, Some(true));
        assert_eq!(all.len(), 5 + OLDER_CLAUDE.len());
        assert_eq!(names(&all)[5..8], ["Opus 5.5", "Sonnet 5.5", "Fable 5.1"]);
        let mut once = names(&all);
        once.sort();
        once.dedup();
        assert_eq!(once.len(), all.len(), "each model once");
        let places: Vec<_> = all.iter().map(|r| r.place).collect();
        assert_eq!(places, (0..13).map(|i| (i, 13)).collect::<Vec<_>>());

        trek.click(cx, "models-older");
        assert_eq!(rows(&trek, cx), closed);
        // It opens closed again.
        trek.click(cx, "models-older");
        close_list(&trek, cx);
        open_list(&trek, cx);
        assert_eq!(rows(&trek, cx), closed);
    });
}

#[test]
fn the_older_model_in_use_stays_in_sight_with_its_tick() {
    run(async |cx| {
        let trek = on_claude(cx, Some("claude-opus-5"));
        open_list(&trek, cx);
        let closed = rows(&trek, cx);
        let mut want = CURRENT.to_vec();
        want.extend(["Opus 5", "Older models, 7"]);
        assert_eq!(names(&closed), want);
        assert_eq!(ticked(&closed), ["Opus 5"]);
        trek.click(cx, "models-older");
        let all = rows(&trek, cx);
        assert_eq!(names(&all).iter().filter(|n| **n == "Opus 5").count(), 1);
        assert_eq!(ticked(&all), ["Opus 5"]);
        close_list(&trek, cx);
        // One that isn't on any list, as another computer or an older Trek may have set.
        choose(&trek, cx, AgentId::ClaudeCode, Some("claude-opus-4-1"));
        open_list(&trek, cx);
        let odd = rows(&trek, cx);
        assert_eq!(ticked(&odd), ["Opus 4.1"]);
        assert_eq!(names(&odd)[5], "Older models, 8");
        // Codex's own older one, the same.
        close_list(&trek, cx);
        codex(&trek, cx);
        choose(&trek, cx, AgentId::Codex, Some("gpt-6.1-sol"));
        open_list(&trek, cx);
        let codex = rows(&trek, cx);
        assert_eq!(
            names(&codex),
            [
                "GPT-6.3 Astra",
                "GPT-6.2 Sol",
                "GPT-6.1 Sol",
                "Older models, 1"
            ]
        );
        assert_eq!(ticked(&codex), ["GPT-6.1 Sol"]);
    });
}

/// Codex's list, its older ones marked as Trek marks them.
fn codex(trek: &Trek, cx: &mut TestAppContext) {
    let mut models = vec![
        model("gpt-6.3-astra", "GPT-6.3 Astra", Some("Our most capable")),
        model("gpt-6.2-astra", "GPT-6.2 Astra", Some("Previous")),
        model("gpt-6.2-sol", "GPT-6.2 Sol", Some("Fast, go-to model")),
        model("gpt-6.1-sol", "GPT-6.1 Sol", Some("Previous")),
    ];
    mark_older_codex(&mut models, Some("gpt-6.3-astra"));
    trek.update(cx, |ws, cx| {
        ws.codex_models = models;
        cx.notify();
    });
}

#[test]
fn nothing_folds_where_nothing_is_older() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        // Claude Code through another provider, whose ids Anthropic's don't stand beside.
        claude_lists(
            &trek,
            cx,
            vec![model("us.anthropic.claude-opus-5-6-v1:0", "Opus 5.6", None)],
        );
        open_list(&trek, cx);
        assert_eq!(names(&rows(&trek, cx)), ["Opus 5.6"]);
        // Nor for an agent whose list doesn't say which are older: it's as it came, and says
        // nothing its maker didn't.
        let rail = format!("rail-{}", mock().key());
        trek.click(cx, rail);
        let listed = rows(&trek, cx);
        let want = trek.read(cx, |ws, _| ws.models_for(&mock()));
        assert_eq!(
            names(&listed),
            want.iter().map(|m| m.name.as_str()).collect::<Vec<_>>()
        );
        assert!(listed.iter().all(|r| r.about.is_none()));
        for m in want {
            assert!(!trek.visible(cx, format!("about-{}-{}", mock().key(), m.id)));
        }
    });
}

#[test]
fn a_search_finds_older_models_too() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        open_list(&trek, cx);
        trek.type_text(cx, "opus");
        let found = rows(&trek, cx);
        assert_eq!(
            names(&found),
            ["Opus 5.6", "Opus 5.5", "Opus 5", "Opus 4.8", "Use \"opus\""]
        );
        // ↩ takes the first one found, not the one in use.
        trek.type_text(cx, " 5.5");
        trek.press(cx, "enter");
        assert_eq!(chosen(&trek, cx).as_deref(), Some("claude-opus-5-5"));
    });
}

/// One the user starred is among the favorites, older or not, with no row to open.
#[test]
fn a_starred_older_model_is_among_the_favorites() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        let key = AgentId::ClaudeCode.key();
        trek.update(cx, |ws, cx| {
            ws.settings.general.favorite_models = vec![
                format!("{key}/claude-opus-5"),
                format!("{key}/claude-haiku-5-5"),
            ];
            cx.notify();
        });
        open_list(&trek, cx);
        trek.click(cx, "rail-fav");
        assert_eq!(names(&rows(&trek, cx)), ["Haiku 5.5", "Opus 5"]);
    });
}

/// One that no list has keeps its star too, once another model is in use, and can be picked there.
#[test]
fn a_starred_claude_model_that_no_list_has_is_among_the_favorites() {
    run(async |cx| {
        let trek = on_claude(cx, Some("claude-opus-4-1"));
        open_list(&trek, cx);
        let row = trek.bounds(cx, "m-claude-code-claude-opus-4-1").unwrap();
        // Its star, before the tick.
        click_at(&trek, cx, point(row.right() - px(35.), row.center().y), 1);
        let stars = trek.read(cx, |ws, _| ws.favorite_models());
        assert_eq!(stars, ["claude-code/claude-opus-4-1"]);
        trek.click(cx, "rail-fav");
        assert_eq!(ticked(&rows(&trek, cx)), ["Opus 4.1"]);
        close_list(&trek, cx);
        choose(&trek, cx, AgentId::ClaudeCode, Some("claude-sonnet-5-6"));
        open_list(&trek, cx);
        // The menu opens where it was left: on the favorites.
        trek.click(cx, format!("rail-{}", AgentId::ClaudeCode.key()));
        let listed = rows(&trek, cx);
        assert!(!names(&listed).contains(&"Opus 4.1"), "{listed:?}");
        trek.click(cx, "rail-fav");
        assert_eq!(names(&rows(&trek, cx)), ["Opus 4.1"]);
        trek.click(cx, "m-claude-code-claude-opus-4-1");
        assert_eq!(chosen(&trek, cx).as_deref(), Some("claude-opus-4-1"));
    });
}

#[test]
fn the_keyboard_opens_the_older_models_and_picks_one() {
    run(async |cx| {
        let trek = on_claude(cx, Some("claude-sonnet-5-6"));
        open_list(&trek, cx);
        // It starts on the one in use: two down is the older ones' row.
        trek.press(cx, "down");
        trek.press(cx, "down");
        trek.press(cx, "enter");
        trek.render(cx);
        assert!(trek.visible(cx, "mm-model"), "the menu is still open");
        assert_eq!(chosen(&trek, cx).as_deref(), Some("claude-sonnet-5-6"));
        assert_eq!(rows(&trek, cx)[4].expanded, Some(true));
        trek.press(cx, "down");
        trek.press(cx, "down");
        trek.press(cx, "enter");
        assert_eq!(chosen(&trek, cx).as_deref(), Some("claude-sonnet-5-5"));
        assert!(!trek.visible(cx, "mm-model"), "and picking closes it");
        // ↩ twice on the row opens it and closes it again.
        open_list(&trek, cx);
        trek.press(cx, "down");
        trek.press(cx, "enter");
        trek.press(cx, "enter");
        trek.render(cx);
        assert_eq!(rows(&trek, cx).last().unwrap().expanded, Some(false));
        // Up from there, and round: the keyboard is never lost.
        trek.press(cx, "up");
        trek.press(cx, "enter");
        assert_eq!(chosen(&trek, cx).as_deref(), Some("claude-sonnet-5-5"));
    });
}

/// Click at `position`, as the `click_count`th click there in a row. The pointer comes there before
/// the first (a row's star is only there once it's over the row), and stays.
fn click_at(trek: &Trek, cx: &mut TestAppContext, position: Point<Pixels>, click_count: usize) {
    use gpui_kit::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    if click_count == 1 {
        trek.window(cx, |window, cx| {
            let to = gpui_kit::MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers,
            };
            window.dispatch_event(PlatformInput::MouseMove(to), cx);
        });
        trek.render(cx);
        trek.render(cx);
    }
    trek.window(cx, |window, cx| {
        let down = MouseDownEvent {
            button,
            position,
            modifiers,
            click_count,
            first_mouse: false,
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        let up = MouseUpEvent {
            button,
            position,
            modifiers,
            click_count,
        };
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
    });
    trek.render(cx);
    trek.render(cx);
}

/// The models move as "Older models" opens or closes, and another row, or its star, comes under the
/// pointer. The second click of a double one is none of theirs.
#[test]
fn a_double_click_on_older_models_picks_and_stars_nothing() {
    run(async |cx| {
        let in_use = "claude-haiku-5-5";
        let trek = on_claude(cx, Some(in_use));
        let stars = |cx: &TestAppContext| trek.read(cx, |ws, _| ws.favorite_models());
        for open_before in [false, true] {
            // Over its name, and over its chevron, which is where a row has its star.
            for from_right in [200., 14.] {
                for down in [3., 9., 14., 19., 25.] {
                    open_list(&trek, cx);
                    if open_before {
                        trek.click(cx, "models-older");
                        trek.render(cx);
                    }
                    let fold = trek.bounds(cx, "models-older").unwrap();
                    let at = point(fold.right() - px(from_right), fold.top() + px(down));
                    click_at(&trek, cx, at, 1);
                    click_at(&trek, cx, at, 2);
                    let case =
                        format!("open: {open_before}, {from_right} from the right, {down} down");
                    assert_eq!(chosen(&trek, cx).as_deref(), Some(in_use), "{case}");
                    assert!(stars(cx).is_empty(), "{case}: {:?}", stars(cx));
                    if trek.visible(cx, "mm-model") {
                        close_list(&trek, cx);
                    }
                }
            }
        }
        // A click of its own on a star there is as good as ever, and so is one on the row.
        open_list(&trek, cx);
        trek.click(cx, "models-older");
        trek.render(cx);
        let row = trek.bounds(cx, "m-claude-code-claude-opus-5-5").unwrap();
        click_at(&trek, cx, point(row.right() - px(14.), row.center().y), 1);
        assert_eq!(stars(cx), ["claude-code/claude-opus-5-5"]);
        click_at(&trek, cx, row.center(), 1);
        assert_eq!(chosen(&trek, cx).as_deref(), Some("claude-opus-5-5"));
    });
}

/// Just after Trek starts, Claude Code hasn't said what it lists: the rows are Trek's own list. Its
/// answer coming in doesn't change them under the pointer, and the choice stays.
#[test]
fn an_open_list_stays_as_it_is_when_claude_code_answers() {
    run(async |cx| {
        let trek = on_claude(cx, Some("claude-opus-5"));
        trek.update(cx, |ws, cx| {
            ws.agent_status.remove(&AgentId::ClaudeCode.key());
            cx.notify();
        });
        open_list(&trek, cx);
        let before = rows(&trek, cx);
        assert_eq!(ticked(&before), ["Opus 5"]);
        assert!(before.iter().all(|r| r.expanded.is_none()));
        claude_lists(&trek, cx, now());
        assert_eq!(rows(&trek, cx), before);
        assert_eq!(chosen(&trek, cx).as_deref(), Some("claude-opus-5"));
        close_list(&trek, cx);
        open_list(&trek, cx);
        let after = rows(&trek, cx);
        assert_eq!(names(&after)[4..], ["Opus 5", "Older models, 7"]);
        assert_eq!(ticked(&after), ["Opus 5"]);
    });
}

/// A maker's line too long for the row takes two lines of it and no more.
#[test]
fn long_words_take_two_lines_at_most() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        let long = "Words that go on and on about what it is for. ".repeat(3);
        let mut models = now();
        models[0].about = Some("Short".into());
        models[1].about = Some(long);
        models[2].about = None;
        claude_lists(&trek, cx, models);
        open_list(&trek, cx);
        let key = AgentId::ClaudeCode.key();
        let about =
            |cx: &mut TestAppContext, id: &str| trek.bounds(cx, format!("about-{key}-claude-{id}"));
        let one = about(cx, "opus-5-6").unwrap();
        let two = about(cx, "fable-5-2").unwrap();
        assert_eq!(two.size.height, one.size.height * 2.);
        let list = trek.bounds(cx, "model-list").unwrap();
        assert!(two.right() <= list.right(), "{two:?} in {list:?}");
        // None: the row is a plain one.
        assert!(about(cx, "sonnet-5-6").is_none());
    });
}

/// In a short window (or with large text, which leaves the same room) the list scrolls, and every
/// row can be reached.
#[test]
fn a_short_window_reaches_every_older_model() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        for height in [480., 640.] {
            cx.simulate_window_resize(trek.window, size(px(900.), px(height)));
            open_list(&trek, cx);
            let inside = |cx: &mut TestAppContext, id: String| {
                let list = trek.bounds(cx, "model-list").expect("the list");
                let row = trek
                    .bounds(cx, id.clone())
                    .unwrap_or_else(|| panic!("{id}"));
                assert!(
                    list.top() >= px(0.) && list.bottom() <= px(height),
                    "at {height}: {list:?}"
                );
                assert!(
                    row.top() >= list.top() - px(1.) && row.bottom() <= list.bottom() + px(1.),
                    "at {height}: {id} {row:?} in {list:?}"
                );
            };
            // ↑ from the first row is the last: the older ones' own.
            trek.press(cx, "up");
            trek.render(cx);
            trek.render(cx);
            inside(cx, "models-older".into());
            trek.press(cx, "enter");
            trek.render(cx);
            trek.render(cx);
            let key = AgentId::ClaudeCode.key();
            inside(cx, format!("m-{key}-{}", OLDER_CLAUDE[0]));
            for id in OLDER_CLAUDE {
                trek.press(cx, "down");
                trek.render(cx);
                trek.render(cx);
                inside(cx, format!("m-{key}-{id}"));
            }
            close_list(&trek, cx);
        }
    });
}

/// A list with no room for all its rows scrolls: it doesn't press them together, one's words over
/// the next one's name.
#[test]
fn rows_keep_their_height_in_a_short_window() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        let row = format!("m-{}-claude-opus-5-6", AgentId::ClaudeCode.key());
        open_list(&trek, cx);
        let tall = trek.bounds(cx, row.clone()).unwrap().size.height;
        close_list(&trek, cx);
        cx.simulate_window_resize(trek.window, size(px(900.), px(560.)));
        open_list(&trek, cx);
        // ↑ from the first row is the older ones' own; once it's opened, back up to the first.
        let back = std::iter::repeat_n("up", NOW.len());
        for key in ["up", "enter"].into_iter().chain(back) {
            trek.press(cx, key);
            trek.render(cx);
            trek.render(cx);
        }
        assert_eq!(trek.bounds(cx, row).unwrap().size.height, tall);
    });
}

fn ask<T>(
    trek: &Trek,
    cx: &mut TestAppContext,
    make: impl FnOnce(tr::Reply<T>) -> tr::HostRequest,
) -> tr::HostResult<T> {
    let (reply, mut rx) = tokio::sync::oneshot::channel();
    trek.update(cx, |ws, cx| ws.remote_request(make(reply), cx));
    cx.run_until_parked();
    rx.try_recv().expect("answered")
}

/// The older Claude models are the menu's alone: what picks a model by itself, what an agent is
/// told it can use and what a phone or another computer is sent are as Claude Code lists them.
#[test]
fn only_the_menu_offers_the_older_claude_models() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        let claude = AgentId::ClaudeCode;
        let listed: Vec<&str> = NOW.iter().map(|(id, ..)| *id).collect();
        let id = trek.quiet_thread(cx);
        trek.read(cx, |ws, _| {
            assert_eq!(ws.older_models_for(&claude).len(), OLDER_CLAUDE.len());
            assert_eq!(ws.default_model_for(&claude).unwrap().id, "claude-opus-5-6");
            let told = ws
                .list_models(&id, &json!({ "agent": claude.key() }))
                .unwrap();
            let told = told["agents"][0]["models"].as_array().unwrap().clone();
            let told: Vec<&str> = told.iter().map(|m| m["id"].as_str().unwrap()).collect();
            assert_eq!(told, listed);
            let arena = trek_app::composer::arena_options(ws);
            assert!(
                !arena
                    .iter()
                    .any(|(_, m)| OLDER_CLAUDE.contains(&m.id.as_str()))
            );
        });
        let seen = ask(&trek, cx, |reply| tr::HostRequest::Snapshot { reply }).unwrap();
        let sent = seen.agents.iter().find(|a| a.key == claude.key()).unwrap();
        let sent: Vec<&str> = sent.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(sent, listed);
    });
}

/// Codex's list has its older models in it, marked. None is taken by itself, nor comes before a
/// current one.
#[test]
fn a_marked_model_is_nobodys_default() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        codex(&trek, cx);
        trek.update(cx, |ws, _| ws.codex_models.rotate_left(1));
        trek.read(cx, |ws, _| {
            let first = &ws.models_for(&AgentId::Codex)[0];
            assert!(first.older, "{first:?}");
            let default = ws.default_model_for(&AgentId::Codex).unwrap();
            assert_eq!(default.id, "gpt-6.2-sol");
            // A model named in part is the current one of that name.
            let named = |q: &str| trek_app::composer::find_model(ws, q).unwrap().1.id;
            assert_eq!(named("astra"), "gpt-6.3-astra");
            assert_eq!(named("gpt-6.2 astra"), "gpt-6.2-astra");
            let arena: Vec<bool> = trek_app::composer::arena_options(ws)
                .iter()
                .map(|(_, m)| m.older)
                .collect();
            assert!(arena.is_sorted() && arena.contains(&true), "{arena:?}");
        });
        // All older: still one to start on.
        trek.update(cx, |ws, _| ws.codex_models.retain(|m| m.older));
        trek.read(cx, |ws, _| {
            assert!(ws.default_model_for(&AgentId::Codex).is_some())
        });
    });
}

/// A thread on an older Claude model is one a phone can go on with: its effort and fast mode are
/// that model's, and naming it again is no mistake.
#[test]
fn a_phone_goes_on_with_a_thread_on_an_older_model() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        let id = trek.quiet_thread(cx);
        choose(&trek, cx, AgentId::ClaudeCode, Some("claude-opus-5"));
        let set = |cx: &mut TestAppContext, req: tr::PrefsRequest| {
            ask(&trek, cx, |reply| tr::HostRequest::SetPrefs {
                req: tr::PrefsRequest {
                    thread_id: id.clone(),
                    ..req
                },
                reply,
            })
        };
        let named = |model: &str| tr::PrefsRequest {
            model: Some(model.into()),
            effort: Some("high".into()),
            ..Default::default()
        };
        set(cx, named("claude-opus-5")).unwrap();
        let t = trek.read(cx, |ws, _| ws.thread(&id).cloned()).unwrap();
        assert_eq!(
            (t.model.as_deref(), t.effort),
            (Some("claude-opus-5"), Effort::High)
        );
        let fast = tr::PrefsRequest {
            fast: Some(true),
            ..Default::default()
        };
        set(cx, fast).unwrap();
        // One it isn't on and wasn't sent is still refused.
        assert!(set(cx, named("claude-opus-4-8")).is_err());
    });
}

/// Everything the window says.
fn words(trek: &Trek, cx: &mut TestAppContext) -> Vec<String> {
    let tree = trek.a11y_tree(cx);
    let mut all = vec![];
    nodes(tree.state().root(), &mut all);
    (all.iter())
        .flat_map(|n| [n.label(), n.value()])
        .flatten()
        .collect()
}

/// An older model set where it isn't offered (a default from before it was older, a bot's) is named
/// there, not passed off as the default or shown as its id.
#[test]
fn settings_and_bots_name_the_older_model_they_run_on() {
    run(async |cx| {
        let trek = on_claude(cx, None);
        let claude = AgentId::ClaudeCode;
        let named = |cx: &mut TestAppContext| words(&trek, cx).iter().any(|w| w == "Opus 5");
        trek.update(cx, |ws, cx| {
            ws.navigate(Route::Settings(SettingsPage::General), cx);
        });
        assert!(!named(cx));
        trek.update(cx, |ws, cx| {
            let general = &mut ws.settings.general;
            general.default_agent = claude.key();
            general.default_model = Some("claude-opus-5".into());
            cx.notify();
        });
        assert!(named(cx), "Settings › General");

        trek.update(cx, |ws, cx| {
            ws.settings.general.default_model = None;
            let prefs = trek_core::settings::ProjectPrefs {
                agent: Some(claude.key()),
                model: Some("claude-opus-5".into()),
                ..Default::default()
            };
            (ws.settings.projects).insert(trek.project.display().to_string(), prefs);
            ws.navigate(Route::Settings(SettingsPage::Project), cx);
        });
        assert!(named(cx), "Settings › Project");

        trek.update(cx, |ws, cx| {
            ws.settings.projects.clear();
            let bot = NewTrekBot {
                name: "Wren".into(),
                role: "Sources and facts".into(),
                agent: Some(claude.clone()),
                ..Default::default()
            };
            let id = ws.bot_add_trek(bot, cx).expect("a bot");
            ws.navigate(Route::Bots, cx);
            ws.select_bot(Some(id), cx);
        });
        assert!(!named(cx));
        trek.update(cx, |ws, cx| {
            ws.bots.bots[0].trek.as_mut().unwrap().model = Some("claude-opus-5".into());
            cx.notify();
        });
        assert!(named(cx), "a bot's");
    });
}
