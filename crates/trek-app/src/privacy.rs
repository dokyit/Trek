//! Telemetry in the app (`trek_telemetry`): started at launch, the card that asks everyone once
//! for each list of what's shared (`trek_telemetry::should_ask`: after onboarding, once Trek is
//! quiet, never in a test or the verify profile, never with `DO_NOT_TRACK`), and
//! the names agents and tools are counted under. Settings › Privacy changes the answer
//! (`settings_view::privacy`); Help › Send Feedback… is `feedback`.

use crate::scale::text;
use crate::workspace::{Route, SettingsPage, Workspace};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, IconName, Sizable as _, StyledExt as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use trek_core::AgentId;
use trek_telemetry::Consent;

/// Wide enough for the card's question on one line, beside the ×.
const CARD_WIDTH: f32 = 470.;

/// What the card asks: one answer covers both.
pub const QUESTION: &str = "Share anonymous usage data and crash reports?";
/// What each answer does, right above the two buttons.
pub const ONE_ANSWER: &str = "Yes shares the usage data and crash reports listed here. No stops both and deletes anything not sent yet. You can change this in Settings › Privacy.";
/// What's shared, as the card and Settings › Privacy say it.
pub const SHARED: &str = "Anonymous usage counts (how often Trek opens, which agents and tools you use), crash and error reports, the app version, OS and architecture.";
/// What usage totals add, which have a yes of their own.
pub const TOTALS: &str = "Each day's token counts and their cost at API prices, by agent and model; which of Trek's features you use, how far setting up an agent got, and why a turn failed, in a word; how many projects, threads and agents you have, and your theme.";
/// `TOTALS` as an earlier yes covers it: without what this list added (`ADDED`).
pub const TOTALS_BEFORE: &str = "Each day's token counts and their cost at API prices, by agent and model; which of Trek's features you use; how many projects, threads and agents you have, and your theme.";
/// What this list of what's shared added to the one before.
pub const ADDED: &str =
    "How far setting up an agent got, step by step, and why a turn failed, in a word.";
/// The same, under the totals' switch in Settings › Privacy for someone with such a yes.
pub const TOTALS_NEW: &str = "Trek can now also count how far setting up an agent got and why a turn failed, in a word: turn this off and on again to add them.";
/// The privacy policy, where every event and what it carries is listed.
pub const DETAILS: &str = "https://trekdesktop.com/privacy/";
/// What never is.
pub const NEVER: &str = "Prompts, code, file names, paths, transcripts, keys or account emails.";

/// Start telemetry for this run, once the workspace has read the settings. A send that
/// finishes redraws the windows (Settings › Privacy shows what went).
pub fn start(ws: &Entity<Workspace>, cx: &mut App) {
    let (channel, set_up_before) = {
        let s = &ws.read(cx).settings;
        (
            format!("{:?}", s.updates.channel).to_lowercase(),
            s.onboarding.completed,
        )
    };
    trek_telemetry::start(trek_telemetry::Start {
        data_dir: trek_core::paths::data_dir(),
        channel,
        set_up_before,
        os_version,
        scrubber: scrubber(ws.read(cx)),
    });
    // Sentry's reports, too, now the projects' folders are known.
    trek_telemetry::crashes::set_scrubber(scrubber(ws.read(cx)));
    // The day's `setup` waits for the agents to be looked for (`tell_setup`).
    if let Some(changes) = trek_telemetry::changes() {
        cx.spawn(async move |cx| {
            while changes.recv().await.is_ok() {
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
    ask_when_ready(ws, cx);
}

/// What takes paths, emails and secrets out of a report, knowing this user's projects.
pub fn scrubber(ws: &Workspace) -> trek_telemetry::Scrubber {
    let home = trek_core::paths::home();
    let data = trek_core::paths::data_dir();
    let logs = crate::logging::log_dir();
    let mut folders: Vec<std::path::PathBuf> = ws
        .settings
        .user_projects
        .iter()
        .chain(ws.settings.projects.keys())
        .map(std::path::PathBuf::from)
        .chain(ws.projects.iter().map(|p| p.path.clone()))
        .chain(ws.threads.iter().filter_map(|t| t.cwd.clone()))
        // Never the home folder itself, or a folder Trek's own are in: they'd hide everything.
        .filter(|p| *p != home && !data.starts_with(p) && !logs.starts_with(p))
        .collect();
    folders.sort();
    folders.dedup();
    let folders: Vec<String> = folders.iter().map(|p| p.display().to_string()).collect();
    trek_telemetry::Scrubber::new(
        Some(home.display().to_string()),
        vec![
            (logs.display().to_string(), "[Trek logs]"),
            (data.display().to_string(), "[Trek data]"),
        ],
        &folders,
        // None of its own: made once at launch, it reads them as it scrubs, so a value an
        // agent is given later in the run is taken out too.
        vec![],
        crate::share::render::redact_secrets,
    )
    .with_live_secrets()
    // The phone server logs who connects by name ("Toby's iPhone"), and the machines' names are
    // often their owners'.
    .with_names(
        ws.paired_devices()
            .into_iter()
            .map(|d| d.name)
            .chain(ws.machines.list.iter().map(|m| m.entry.name.clone())),
    )
}

/// The setup as it is now, for the day's `setup` event (with a yes to usage totals): once the
/// agents have been looked for, and each that answers over ACP has said whether it's signed in,
/// so the count is of agents that can answer.
pub fn tell_setup(ws: &Workspace) {
    if !ws.acp_probes_pending() {
        trek_telemetry::set_setup(setup(ws));
    }
}

/// The setup's few numbers.
fn setup(ws: &Workspace) -> trek_telemetry::Setup {
    use trek_core::settings::ThemeChoice;
    trek_telemetry::Setup {
        projects: ws.projects.len() as u32,
        threads: ws.threads.len() as u32,
        agents: ready_agents(ws),
        look: match ws.settings.appearance.theme {
            ThemeChoice::System => "system",
            ThemeChoice::Night => "night",
            ThemeChoice::Paper => "paper",
        }
        .to_string(),
        glass: ws.settings.appearance.glass,
        phone: ws.settings.mobile.enabled,
    }
}

/// The agents that can answer now: what's found ready (`ready_agents_found`), not the model
/// menu's list, which names Claude Code when nothing is, nor one the menu hides behind its
/// maker's CLI.
pub fn ready_agents(ws: &Workspace) -> u32 {
    ws.ready_agents_found()
        .iter()
        .filter(|a| !ws.shadowed_by_cli(a))
        .count() as u32
}

/// Trek is quitting: today's counts start on their way (`trek_telemetry::quit`). First of the
/// quit hooks, so they go while the rest are done; a first session is often the only one, and
/// what it counted would otherwise wait for a launch that may never come. The day's setup goes
/// with them if the agents were looked for, even with an ACP agent yet to answer (not ready yet).
pub fn quitting(cx: &App) {
    if let Some(global) = cx.try_global::<crate::workspace::GlobalWorkspace>() {
        let ws = global.0.read(cx);
        if !ws.agents.is_empty() {
            trek_telemetry::set_setup(setup(ws));
        }
    }
    trek_telemetry::quit();
}

/// The end of the workspace's quit: wait for today's counts to go, until `QUIT_SEND` after the
/// quit began (`trek_telemetry::quit_wait`). What hasn't gone by then goes at the next launch.
pub fn quit_wait() {
    trek_telemetry::quit_wait(QUIT_SEND);
}

/// How long a quit gives today's counts, from its start. Offline, a send fails at once; this is
/// for a slow connection.
const QUIT_SEND: std::time::Duration = std::time::Duration::from_millis(1500);

/// The OS version alone (`26.1`; on Windows `11 (26100)`), off the UI thread.
fn os_version() -> Option<String> {
    #[cfg(windows)]
    {
        let v = crate::system::windows_version();
        Some(v.strip_prefix("Windows ").map(str::to_string).unwrap_or(v))
    }
    #[cfg(target_os = "macos")]
    {
        trek_core::procs::command("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|v| !v.is_empty())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

/// How often a launch that has to ask looks whether it may, and how many looks in a row must
/// find Trek quiet.
const LOOK: Duration = Duration::from_secs(1);
const QUIET_LOOKS: u32 = 3;
/// No key pressed for this long: the card never comes up under someone's typing.
const KEYS_QUIET: Duration = Duration::from_secs(3);

/// Put the card up once, when the main window is in front and nothing goes on in it.
fn ask_when_ready(ws: &Entity<Workspace>, cx: &mut App) {
    if !trek_telemetry::should_ask() {
        return;
    }
    // Answered in Settings meanwhile, it isn't due.
    when_quiet(
        ws,
        |_, _| trek_telemetry::should_ask(),
        |_, window, cx| open_card(window, cx),
        cx,
    )
    .detach();
}

/// `open` a question once, when the main window is in front and nothing goes on in it. Nothing if
/// it isn't `due` any more by then.
pub(crate) fn when_quiet(
    ws: &Entity<Workspace>,
    due: impl Fn(&Entity<Workspace>, &App) -> bool + 'static,
    open: impl Fn(&Entity<Workspace>, &mut Window, &mut App) + 'static,
    cx: &mut App,
) -> Task<()> {
    let ws = ws.downgrade();
    let typed = Rc::new(Cell::new(Instant::now()));
    let last = typed.clone();
    let keys = cx.observe_keystrokes(move |_, _, _| last.set(Instant::now()));
    cx.spawn(async move |cx| {
        let _keys = keys;
        let mut quiet = 0;
        loop {
            cx.background_executor().timer(LOOK).await;
            let done = cx.update(|cx| {
                let Some(ws) = ws.upgrade().filter(|ws| due(ws, cx)) else {
                    return true;
                };
                let Some(main) = ws.read(cx).main_window else {
                    return false;
                };
                main.update(cx, |_, window, cx| {
                    let now = window.is_window_active()
                        && typed.get().elapsed() >= KEYS_QUIET
                        && may_ask(&ws, window, cx);
                    quiet = if now { quiet + 1 } else { 0 };
                    if quiet < QUIET_LOOKS {
                        return false;
                    }
                    open(&ws, window, cx);
                    true
                })
                .unwrap_or(false)
            });
            if done {
                break;
            }
        }
    })
}

/// Nothing the card would cover: onboarding's steps, an install or sign-in on the new-thread
/// screen, a request waiting for an answer, or another card, sheet or menu.
pub fn may_ask(ws: &Entity<Workspace>, window: &mut Window, cx: &mut App) -> bool {
    let w = ws.read(cx);
    let busy = w.route == Route::Onboarding
        || w.settings.onboarding.due()
        || w.connecting()
        || w.overlay_open
        || w.request_waiting();
    !busy && !window.has_active_dialog(cx) && !window.has_active_sheet(cx)
}

/// Why the card is up, by what they said to an earlier list, and what holds until they answer.
fn why(earlier: Consent) -> &'static str {
    match earlier {
        Consent::Unasked => {
            "It shows what breaks and how Trek is used. Nothing is shared unless you say yes."
        }
        Consent::Yes => {
            "The list of what Trek can share has grown, so everyone is asked again, once. Until you answer, only what you said yes to before is shared."
        }
        Consent::No => {
            "The list of what Trek can share has grown, so everyone is asked again, once. You said no before, and nothing is shared unless you say yes."
        }
    }
}

/// The card's parts in order, each a label and what it says. Whoever answered an earlier list
/// has what was added first, on a line of its own: it's why they're asked again, and in a small
/// window the rest is a scroll away.
fn parts(earlier: Consent) -> Vec<(&'static str, &'static str)> {
    let new_here = earlier == Consent::Unasked;
    let mut parts = vec![
        ("Shared", SHARED),
        (
            "And usage totals",
            if new_here { TOTALS } else { TOTALS_BEFORE },
        ),
        ("Never shared", NEVER),
    ];
    if !new_here {
        parts.insert(0, ("New in usage totals", ADDED));
    }
    parts
}

/// How tall the fade at the list's lower edge is, and how near its end it starts to go.
const FADE: f32 = 48.;
const FADE_ENDS: f32 = 24.;

/// Over the whole list, inside what scrolls: a fade into `bg` along the lower edge of what's in
/// sight while there's more below, as the tabs fade where they're cut off. Nothing when it all
/// fits. Measured as it's drawn, so it keeps up with the scroll and the window's size. `round`: the
/// lower corners' radius, where the edge is a card's own.
pub(crate) fn more_below(bg: Hsla, round: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |list, _, window, _| {
            let seen = window.content_mask().bounds;
            let below = (list.bottom() - seen.bottom()).as_f32();
            if below < 1. {
                return;
            }
            let height = px(FADE).min(seen.size.height);
            let edge = Bounds::new(
                point(seen.left(), seen.bottom() - height),
                size(seen.size.width, height),
            );
            let fade = linear_gradient(
                180.,
                linear_color_stop(bg.opacity(0.), 0.),
                linear_color_stop(bg.opacity((below / FADE_ENDS).min(1.)), 1.),
            );
            window.paint_quad(fill(edge, fade).corner_radii(Corners {
                bottom_left: round,
                bottom_right: round,
                ..Default::default()
            }));
        },
    )
    .absolute()
    .inset_0()
}

/// The card, for whoever this is.
pub fn open_card(window: &mut Window, cx: &mut App) {
    let earlier = trek_telemetry::consent().unwrap_or_default();
    open_card_for(earlier, window, cx);
}

/// The card: what's shared and what never is, No or Yes, neither chosen for them. Closing it
/// (×, Esc) is no answer and changes nothing; Enter does nothing. Either answer is changed in
/// Settings › Privacy.
pub fn open_card_for(earlier: Consent, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, cx| {
        let muted = cx.theme().muted_foreground;
        let line = |label: &'static str, text: &'static str| {
            v_flex()
                .gap(px(2.))
                .child(div().text_size(px(text::BODY)).font_medium().child(label))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .line_height(relative(1.5))
                        .text_color(muted)
                        .child(text),
                )
        };
        // Two choices of one size and one weight.
        let choice = |id: &'static str, label: &'static str, yes: bool| {
            div().flex_1().child(
                Button::new(id)
                    .small()
                    .outline()
                    .w_full()
                    .label(label)
                    .on_click(move |_, window, cx| answer(yes, window, cx)),
            )
        };
        dialog
            .w(px(CARD_WIDTH))
            .overlay_closable(false)
            .on_ok(|_, _, _| false)
            .on_close(|_, _, cx| {
                trek_telemetry::close_ask();
                cx.refresh_windows();
            })
            .child(
                v_flex()
                    .id("consent-card")
                    .test_support()
                    .relative()
                    .gap(px(12.))
                    .child(
                        v_flex()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(text::HEADING))
                                    .font_semibold()
                                    .child(QUESTION),
                            )
                            .child(
                                div()
                                    .text_size(px(text::BODY))
                                    .line_height(relative(1.5))
                                    .text_color(muted)
                                    .child(why(earlier)),
                            ),
                    )
                    .children(parts(earlier).into_iter().map(|(l, t)| line(l, t)))
                    .child(
                        h_flex().child(
                            Button::new("consent-details")
                                .small()
                                .ghost()
                                // Its words line up with the text above.
                                .ml(px(-8.))
                                .icon(IconName::ExternalLink)
                                .label("Privacy: every event and what it carries")
                                .on_click(|_, _, cx| cx.open_url(DETAILS)),
                        ),
                    )
                    // Last, so it's drawn over the rest.
                    .child(more_below(cx.theme().background, px(0.))),
            )
            // Outside what scrolls: in a small window the choice stays in sight.
            .footer(
                v_flex()
                    .gap(px(12.))
                    // Beside the choice, in plain words: one answer for both.
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .line_height(relative(1.5))
                            .child(ONE_ANSWER),
                    )
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(choice("consent-no", "No", false))
                            .child(choice("consent-yes", "Yes", true)),
                    ),
            )
    });
}

fn answer(yes: bool, window: &mut Window, cx: &mut App) {
    trek_telemetry::set_consent(yes);
    window.close_dialog(cx);
    cx.refresh_windows();
}

/// Go to Settings › Privacy in the main window.
pub fn open_settings(ws: &Entity<Workspace>, cx: &mut App) {
    ws.update(cx, |ws, cx| {
        ws.navigate(Route::Settings(SettingsPage::Privacy), cx)
    });
}

/// The name an agent is counted under: the built-in agents' and the registry's own ids, and a
/// provider Trek knows. One the user named (their own command, a custom endpoint) is `other`.
pub fn agent_name(agent: &AgentId, ws: &Workspace) -> String {
    match agent {
        AgentId::Acp(id) => {
            let known =
                trek_core::catalog::ACP_AGENTS
                    .iter()
                    .any(|a| a.id == id.as_str())
                    || ws.settings.added_agents.iter().any(|a| {
                        a.id == *id && a.source == trek_core::registry::AgentSource::Registry
                    });
            if known {
                agent.key()
            } else {
                "acp:other".into()
            }
        }
        AgentId::Direct(id) => {
            let known = id == "mock"
                || trek_core::catalog::DIRECT_PROVIDERS
                    .iter()
                    .any(|p| p.id == id.as_str());
            if known {
                agent.key()
            } else {
                "direct:other".into()
            }
        }
        _ => agent.key(),
    }
}

/// One more message to `thread`'s agent today (with the user's yes).
pub fn count_agent(ws: &Workspace, thread: &str) {
    if let Some(t) = ws.thread(thread) {
        trek_telemetry::count(trek_telemetry::Feature::Agent, &agent_name(&t.agent, ws));
    }
}

/// One more of something done in Trek today, by Trek's own name for it (with a yes to usage
/// totals): `thread-started`, `note-created`…
pub fn count_action(name: &str) {
    trek_telemetry::count(trek_telemetry::Feature::Action, name);
}

/// A turn failed (with a yes to usage totals): `turn-failed`, and `turn-failed:<why>` with the
/// rough reason (`failure_reason`). What it ended on is read here and never sent.
pub fn count_failed_turn(ended_on: Option<&str>) {
    count_action("turn-failed");
    count_action(&format!("turn-failed:{}", failure_reason(ended_on)));
}

/// What kind of failure `ended_on` (the turn's last error) says, by Trek's own word:
/// `not_signed_in` (the agent's sign-in is gone), `network` (the provider couldn't be reached)
/// or `other`.
pub fn failure_reason(ended_on: Option<&str>) -> &'static str {
    use trek_core::recover::{Failure, classify};
    match ended_on {
        Some(text) if crate::workspace::signed_out(text) => "not_signed_in",
        Some(text) if classify(text) == Failure::Network => "network",
        _ => "other",
    }
}

/// A step of the new-thread screen's setup, when no agent can answer yet (with a yes to usage
/// totals): `setup-<step>` (`setup-shown`, `setup-start:free`, `setup-ready:codex`…), so where a
/// first session stops can be seen. Whether it was counted.
pub fn count_setup_step(step: &str) -> bool {
    trek_telemetry::count(trek_telemetry::Feature::Action, &format!("setup-{step}"))
}

/// A setup step about `agent` (`setup_step_of`).
pub fn count_setup_step_of(step: &str, agent: &AgentId) {
    count_setup_step(&setup_step_of(step, agent));
}

/// `<step>:<agent>`, the agent by Trek's own key, and the free start as `free`.
fn setup_step_of(step: &str, agent: &AgentId) -> String {
    let name = if *agent == crate::setup::free_agent() {
        "free".to_string()
    } else {
        agent.key()
    };
    format!("{step}:{name}")
}

/// The name a model's tokens are summed under: the provider's own id for a model Trek has a
/// price for, else `other` (a model the user named, or one on their own computer, is never sent).
pub fn model_name(model: Option<&str>, agent: &AgentId) -> String {
    model
        .and_then(|m| trek_core::pricing::price(m, agent))
        .map(|(p, _)| p.model.to_ascii_lowercase())
        .filter(|m| {
            m.len() <= 48
                && m.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.:".contains(c))
        })
        .unwrap_or_else(|| "other".into())
}

/// What a turn used, for the day's totals (with a yes to usage totals): the tokens, and their
/// cost at API prices where one is known. Never the thread, its project or anything said in it.
pub fn count_tokens(
    ws: &Workspace,
    agent: &AgentId,
    model: Option<&str>,
    tokens: &trek_core::TokenUsage,
    cost: Option<trek_core::UsageCost>,
) {
    let used = trek_telemetry::Tokens {
        input: tokens.input,
        output: tokens.output,
        cache_read: tokens.cache_read,
        cache_write: tokens.cache_write,
        cost_micros: cost
            .map(|c| (c.usd.max(0.) * 1_000_000.).round() as u64)
            .unwrap_or(0),
        ..Default::default()
    };
    trek_telemetry::tokens(
        &agent_name(agent, ws),
        &model_name(model, agent),
        &used,
        cost.is_some(),
    );
}

/// One more opening of `tool` today (with the user's yes).
pub fn count_tool(tool: crate::workspace::PanelTool) {
    use crate::workspace::PanelTool;
    let name = match tool {
        PanelTool::Git => "git",
        PanelTool::Explorer => "explorer",
        PanelTool::Terminal => "terminal",
        PanelTool::Browser => "browser",
        PanelTool::SideChat => "side-chat",
        PanelTool::Simulator => "simulator",
        PanelTool::Android => "android",
        PanelTool::Phone => "iphone",
        PanelTool::Plugin => "plugin",
    };
    trek_telemetry::count(trek_telemetry::Feature::Tool, name);
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's `test` attribute would come with it.
    use super::{NEVER, SHARED};
    use trek_telemetry::Consent;

    #[test]
    fn the_card_names_what_never_leaves() {
        for never in [
            "Prompts",
            "code",
            "file names",
            "paths",
            "transcripts",
            "keys",
            "account emails",
        ] {
            assert!(NEVER.contains(never), "{never}");
        }
        for totals in ["token counts", "cost at API prices", "features"] {
            assert!(super::TOTALS.contains(totals), "{totals}");
        }
        for said in [super::QUESTION, super::ONE_ANSWER] {
            assert!(said.contains("usage data and crash reports"), "{said}");
        }
        // The card names what this list added on a line of its own.
        for added in ["etting up an agent got", "why a turn failed"] {
            assert!(super::ADDED.contains(added) && super::TOTALS.contains(added));
            assert!(!super::TOTALS_BEFORE.contains(added), "{added}");
        }
        // First for whoever answered before, so they see why they're asked again without
        // scrolling; someone new has it among the totals.
        let labels =
            |earlier| -> Vec<&str> { super::parts(earlier).into_iter().map(|(l, _)| l).collect() };
        for earlier in [Consent::Yes, Consent::No] {
            assert_eq!(super::parts(earlier)[0].1, super::ADDED);
            assert_eq!(
                labels(earlier),
                [
                    "New in usage totals",
                    "Shared",
                    "And usage totals",
                    "Never shared"
                ]
            );
        }
        assert_eq!(
            labels(Consent::Unasked),
            ["Shared", "And usage totals", "Never shared"]
        );
        for shared in [
            "usage counts",
            "crash",
            "error reports",
            "version",
            "OS",
            "architecture",
        ] {
            assert!(SHARED.contains(shared), "{shared}");
        }
    }

    #[test]
    fn the_setup_steps_are_named_by_trek_never_by_the_user() {
        use super::setup_step_of;
        use trek_core::AgentId;
        assert_eq!(
            setup_step_of("start", &crate::setup::free_agent()),
            "start:free"
        );
        assert_eq!(
            setup_step_of("ready", &AgentId::ClaudeCode),
            "ready:claude-code"
        );
        assert_eq!(
            setup_step_of("installed", &AgentId::Codex),
            "installed:codex"
        );
        // The longest still fits the totals' names (48 plain characters).
        for step in [
            "start",
            "installed",
            "ready",
            "cancelled",
            "terminal",
            "failed",
        ] {
            for agent in [
                AgentId::ClaudeCode,
                AgentId::Codex,
                crate::setup::free_agent(),
            ] {
                let name = format!("setup-{}", setup_step_of(step, &agent));
                assert!(
                    name.len() <= 48
                        && name.chars().all(|c| c.is_ascii_lowercase()
                            || c.is_ascii_digit()
                            || "-_.:".contains(c)),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn a_failed_turn_is_counted_by_a_rough_reason_never_its_words() {
        use super::failure_reason;
        assert_eq!(
            failure_reason(Some(
                "Not logged in · Please run /login\n\nSign in to Claude Code in Settings › Agents."
            )),
            "not_signed_in"
        );
        assert_eq!(
            failure_reason(Some("API Error: Connection error. getaddrinfo ENOTFOUND")),
            "network"
        );
        for other in [
            Some("Your credit balance is too low to access the Anthropic API."),
            Some("The agent stopped unexpectedly."),
            None,
        ] {
            assert_eq!(failure_reason(other), "other", "{other:?}");
        }
    }
}
