//! Settings › General › "Delete all Trek data…": the confirmation, which says what goes and what
//! stays, and the deleting, after which Trek quits (the next launch is a first run).
//!
//! What goes is worked out by `trek_core::wipe::plan` from the folders Trek writes, each as the
//! function that writes it resolves it (`paths::data_dir`, `logging::log_dir`, …), never a path
//! put together here; the folders inside them that stay are named the same way. What stays: the
//! user's projects, Trek's worktrees of them (their work, on `trek/…` branches), threads' folders
//! without a project, the agents' own data and sign-ins (an agent's second sign-in Trek keeps
//! included), switched-off skills, and anything of another profile's.
//!
//! Trek quits rather than starting again: what's running would otherwise go on writing what was
//! just deleted, and someone deleting everything is often about to remove the app. Before it
//! deletes, turns are stopped, connected phones are told they're unpaired (as Unpair does) and
//! the phone server stops; after, the process `leave`s its profile, so what is saved on the way
//! out goes to a throwaway folder, and the same plan runs once more as Trek quits.
//!
//! What the system runs for Trek on a schedule is taken off the schedule first (`jobs`): the Mac's
//! iPhone updater (a LaunchAgent, which stays loaded until the next login when only its file
//! goes) and Windows' "Update while closed" task. Linux has neither.
//!
//! Only this page starts it: no MCP tool, remote request or `trek://` link reaches `confirm` or
//! `run` (`tests/wipe.rs` checks every caller).

use crate::workspace::Workspace;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, v_flex};
use gpui_kit::*;
use trek_core::paths;
use trek_core::wipe::{Keep, Plan, Request, Root, Secrets};

/// What the user types to confirm.
pub const CONFIRM_WORD: &str = "delete";

/// The iPhone updater's LaunchAgent, by its label (`ios/scripts/install-phone-update.sh`); its
/// file is `~/Library/LaunchAgents/<label>.plist`.
pub const PHONE_UPDATE_AGENT: &str = "dev.trek.phone-update";

/// Something of Trek's the system runs on a schedule, outside Trek: deleting its files alone
/// leaves it on the schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Job {
    /// macOS: a LaunchAgent loaded for this user, by its label.
    LaunchAgent(String),
    /// Windows: the user's task in Task Scheduler, by its name.
    ScheduledTask(String),
}

impl Job {
    /// What it is, for the confirmation and for what couldn't go.
    pub fn what(&self) -> String {
        match self {
            Job::LaunchAgent(label) => format!("The iPhone updater's schedule ({label})"),
            Job::ScheduledTask(name) => {
                format!("The task that updates Trek while it's closed (Task Scheduler › {name})")
            }
        }
    }
}

/// The scheduled jobs this profile's Trek has, to take off the schedule before its files go.
/// None for a test's or the verify app's profile: the jobs are the user's own Trek's.
pub fn jobs() -> Vec<Job> {
    jobs_of(paths::isolated() || paths::moved())
}

/// `jobs`, for a profile that is the user's own or `elsewhere`.
fn jobs_of(elsewhere: bool) -> Vec<Job> {
    if elsewhere {
        return vec![];
    }
    #[cfg(target_os = "macos")]
    {
        vec![Job::LaunchAgent(PHONE_UPDATE_AGENT.to_string())]
    }
    #[cfg(windows)]
    {
        vec![Job::ScheduledTask(
            crate::workspace::update_task_name().to_string(),
        )]
    }
    // Linux: Trek sets up nothing that runs by itself (no systemd unit, no autostart entry).
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        vec![]
    }
}

/// Take `job` off the system's schedule, ending a run of it under way. One that isn't there is
/// fine; an error is why it's still there.
fn stop(job: &Job) -> Result<(), String> {
    match job {
        #[cfg(target_os = "macos")]
        Job::LaunchAgent(label) => {
            // SAFETY: getuid has no failure and touches nothing.
            let uid = unsafe { libc::getuid() };
            let target = format!("gui/{uid}/{label}");
            let launchctl = |verb: &str| {
                trek_core::procs::command("/bin/launchctl")
                    .args([verb, &target])
                    .output()
            };
            let out = launchctl("bootout").map_err(|e| format!("launchctl didn't run: {e}"))?;
            // It fails for one that isn't loaded, which is all that's wanted: what counts is
            // whether launchd still has it.
            match launchctl("print") {
                Ok(still) if still.status.success() => Err(format!(
                    "launchd still has it: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                )),
                _ => Ok(()),
            }
        }
        #[cfg(windows)]
        Job::ScheduledTask(name) => {
            trek_core::update::closed::task::unregister(name).map_err(|e| format!("{e:#}"))
        }
        // The other platforms' jobs: nothing of this one's to stop.
        #[allow(unreachable_patterns)]
        _ => Ok(()),
    }
}

/// `stop` each of `jobs`; those still there, as `Outcome::left` lists what couldn't go.
fn stop_jobs(jobs: &[Job]) -> Vec<(std::path::PathBuf, String)> {
    jobs.iter()
        .filter_map(|job| {
            let why = stop(job).err()?;
            tracing::warn!("delete all data: {}: {why}", job.what());
            Some((std::path::PathBuf::from(job.what()), why))
        })
        .collect()
}

/// The folders this profile has, what stays in them, and its secrets, as Trek resolves them:
/// those its settings name, and those the store has `listed`.
fn request(ws: &Workspace, listed: Vec<String>) -> Request {
    let root = |path: std::path::PathBuf, what: &str| Root {
        path,
        what: what.to_string(),
    };
    let keep = |path: std::path::PathBuf, what: &str| Keep {
        path,
        what: what.to_string(),
    };
    // A Mac's data folder also holds the passkeys its Browser keeps (`trek_passkeys::Store`):
    // deleted here, their Secure Enclave keys can't be used again. And, as on Linux, its saved
    // passwords (`trek_passkeys::vault`), whose key goes with the secrets.
    // And the Browser's kept tabs (`trek_core::browser_tabs`), and on Linux its cookies and site
    // data (`browser::webview_data_dir`).
    let data = if cfg!(target_os = "macos") {
        "Threads and their transcripts, settings, notes, pictures, uploads from phones, pairings, the Browser's saved passwords, passkeys and kept tabs, plugins and themes, and what Trek downloaded (its Node.js, agents, the browser's extensions)"
    } else if cfg!(target_os = "linux") {
        "Threads and their transcripts, settings, notes, pictures, uploads from phones, pairings, the Browser's saved passwords, kept tabs, cookies and site data, plugins and themes, and what Trek downloaded (its Node.js, agents, the browser's extensions)"
    } else {
        "Threads and their transcripts, settings, notes, pictures, uploads from phones, pairings, the Browser's kept tabs, plugins and themes, and what Trek downloaded (its Node.js, agents, the browser's extensions)"
    };
    let mut roots = vec![root(paths::data_dir(), data)];
    roots.push(root(
        paths::local_data_dir(),
        "Downloads kept on this computer only (the video tools, the speech model)",
    ));
    // Windows keeps its web views' profiles beside the logs (`browser::webview_data_dir`).
    #[cfg(windows)]
    {
        let logs = crate::logging::log_dir();
        if let (false, Some(beside)) = (paths::moved(), logs.parent()) {
            roots.push(root(
                beside.to_path_buf(),
                "Logs, and the Browser's cookies, site data and extensions",
            ));
        }
    }
    roots.push(root(
        crate::logging::log_dir(),
        "Logs, freeze and crash notes",
    ));
    roots.push(root(
        paths::cache_dir(),
        "Caches: videos' frames, pictures' previews, web pages",
    ));
    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut files = vec![];
    // WebKit keeps the Browser's data by the app's bundle id, in folders of the system's naming.
    // Any Trek bundle id counts (a dev or nightly build), not only the release one.
    #[cfg(target_os = "macos")]
    if let (false, Some(id)) = (
        paths::moved(),
        bundle_id().filter(|id| id.to_ascii_lowercase().contains("trek")),
    ) {
        let library = paths::home().join("Library");
        roots.push(root(
            library.join("WebKit").join(&id),
            "The Browser's site data and extensions",
        ));
        roots.push(root(
            library.join("HTTPStorages").join(&id),
            "The Browser's cookies",
        ));
        roots.push(root(
            library
                .join("Saved Application State")
                .join(format!("{id}.savedState")),
            "Where Trek's windows were",
        ));
        files.push(root(
            library
                .join("HTTPStorages")
                .join(format!("{id}.binarycookies")),
            "The Browser's cookies",
        ));
        files.push(root(
            library.join("Preferences").join(format!("{id}.plist")),
            "The system's preferences file for Trek",
        ));
    }
    // The iPhone updater runs from a LaunchAgent of its own, outside the data folder: its
    // folder (a copy of the script, and the iPhone's name and version), the agent, and its log.
    // The agent is unloaded before its file goes (`jobs`).
    #[cfg(target_os = "macos")]
    if !paths::isolated() {
        let home = paths::home();
        roots.push(root(
            home.join("Library/Application Support/dev.trek.phone-update"),
            "The iPhone updater's folder: its copy of the script, and what it last installed",
        ));
        files.push(root(
            home.join(format!("Library/LaunchAgents/{PHONE_UPDATE_AGENT}.plist")),
            "The iPhone updater's schedule",
        ));
        files.push(root(
            home.join("Library/Logs/trek-phone-update.log"),
            "The iPhone updater's log",
        ));
    }
    let mut kept = vec![
        keep(
            trek_core::worktree::worktrees_dir(),
            "Worktrees Trek made for threads: your work, on their trek/… branches. Remove one in the Git tool, or with git worktree remove",
        ),
        keep(
            trek_core::accounts::root(),
            "Second sign-ins to Claude Code or Codex added in Trek: the agents' own logins and history",
        ),
        keep(
            trek_core::skills::disabled_root(),
            "Skills of yours switched off in Trek",
        ),
        keep(
            paths::chats_dir(),
            "Folders of threads without a project, with what the agents made in them",
        ),
        keep(trek_core::study::root(), "Your study folder"),
    ];
    // The mark that this is one of the maintainer's own installs (made by hand, never by Trek):
    // a test install that starts over is still told apart from everyone else's.
    let internal = trek_telemetry::config::internal_file(&paths::data_dir());
    if internal.exists() {
        kept.push(keep(
            internal,
            "The mark that this is one of Trek's maintainer's test installs",
        ));
    }
    let agents_home = paths::agents_home();
    if agents_home.starts_with(paths::data_dir()) {
        kept.push(keep(agents_home, "The agents' own setup, for this profile"));
    }
    Request {
        home: paths::home(),
        roots,
        files,
        keep: kept,
        secrets: secrets(ws, listed),
    }
}

/// The secret store's accounts this profile has: every one under Trek's service where the store
/// lists them (the Keychain; an isolated process's memory), and those its settings name (Windows'
/// and Linux's stores can't list). None for a profile in another folder that uses the user's real
/// store: those keys are the user's own Trek's too.
fn secrets(ws: &Workspace, listed: Vec<String>) -> Secrets {
    if paths::moved() && !paths::isolated() {
        return Secrets::Keep(
            "Its keys stay: this profile's data folder is elsewhere, and it shares the secret store with Trek's usual one.".into(),
        );
    }
    let mut named = named_secrets(&ws.settings);
    let filed = trek_core::bots::store::peek();
    let bots = filed.iter().chain(&ws.bots.bots);
    named.extend(bots.flat_map(|b| b.secret_accounts()));
    named.extend(listed);
    Secrets::Delete(named)
}

/// The names of what the secret store has of Trek's: asked off the window's thread. None in tests,
/// which share one process's memory store: there it's only what this profile's settings name.
fn listed() -> Vec<String> {
    if cfg!(any(test, feature = "test-support")) {
        return vec![];
    }
    trek_core::keychain::accounts().unwrap_or_default()
}

/// The secret store's accounts settings `s` name: all that's deleted where the store can't list
/// what it holds (Windows', Linux's).
fn named_secrets(s: &trek_core::settings::Settings) -> Vec<String> {
    use trek_core::settings::secrets::{mcp_account, mcp_env_account};
    let mut named: Vec<String> = trek_core::catalog::DIRECT_PROVIDERS
        .iter()
        .map(|p| p.id.to_string())
        .collect();
    // The keys of the endpoints the user added: under the id and the place it answers, and under
    // the bare id too, where an earlier build saved them.
    for e in &s.custom_endpoints {
        let address = trek_core::custom_endpoint::normalize(&e.base_url)
            .unwrap_or_else(|_| e.base_url.clone());
        named.push(trek_core::custom_endpoint::key_account(&e.id, &address));
        named.push(e.id.clone());
    }
    // What a sign-in gave, in parts (`secrets::set_mcp_sign_in`): more than any sign-in takes.
    const SIGN_IN_PARTS: usize = 16;
    for server in &s.tools.mcp_servers {
        for key in [&server.name, &server.sign_in] {
            named.extend(
                (0..SIGN_IN_PARTS)
                    .filter(|_| !key.is_empty())
                    .map(|n| trek_core::settings::secrets::mcp_sign_in_account(key, n)),
            );
        }
        named.extend(
            server
                .headers
                .iter()
                .filter(|h| h.secret)
                .map(|h| mcp_account(&server.name, &h.name)),
        );
        named.extend(
            server
                .env
                .iter()
                .filter(|e| e.secret)
                .map(|e| mcp_env_account(&server.name, &e.name)),
        );
    }
    // The secrets of the OAuth clients the user made (Google's), kept apart from their IDs.
    named.extend(
        s.tools
            .oauth_clients
            .iter()
            .map(|c| trek_core::settings::secrets::oauth_client_account(&c.vendor)),
    );
    for agent in &s.added_agents {
        named.extend(
            agent
                .env
                .iter()
                .filter(|e| e.secret)
                .map(|e| trek_core::registry::secret_account(&agent.id, &e.name)),
        );
    }
    named.push(trek_core::plugins::grant::KEY_ACCOUNT.to_string());
    // Password managers (Settings › Passwords & Keys): Trek's own secrets, the tokens it holds for
    // 1Password and Bitwarden Secrets Manager, the grants' seal and the audit log's last hash.
    {
        use trek_core::secrets::{audit, doppler, grants, infisical, providers};
        named.extend(
            s.secrets
                .keychain
                .iter()
                .map(|n| providers::keychain_account(n)),
        );
        named.extend(
            [
                providers::OP_TOKEN,
                providers::BWS_TOKEN,
                doppler::ACCOUNT,
                infisical::ACCOUNT,
                trek_core::payments::link::SESSION,
                grants::KEY_ACCOUNT,
                audit::HEAD_ACCOUNT,
                trek_core::payments::limits::LEDGER_ACCOUNT,
                trek_core::payments::limits::NEWEST_ACCOUNT,
            ]
            .map(String::from),
        );
        named.push(trek_core::staff::trail::head_account());
        named.push(trek_core::staff::bus::seal_account());
    }
    // The key the Browser's saved passwords are sealed under (the list itself is in the data
    // folder): with it gone, a copy of the list left anywhere can't be opened.
    named.push(trek_core::keychain::BROWSER_PASSWORDS_KEY.to_string());
    named
}

#[cfg(target_os = "macos")]
fn bundle_id() -> Option<String> {
    objc2_foundation::NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string())
}

/// The confirmation: what goes, what stays, and a word to type before Delete is offered. Cancel
/// is the first button and Escape closes it; Return in the field does nothing.
pub fn confirm(ws: Entity<Workspace>, window: &mut Window, cx: &mut App) {
    // What's said of the secrets doesn't name them: they're listed when they go.
    let plan = trek_core::wipe::plan(&request(ws.read(cx), vec![]));
    let running = {
        let ws = ws.read(cx);
        ws.live.keys().filter(|id| ws.turn_running(id)).count()
    };
    let input = cx.new(|cx| {
        InputState::new(window, cx).placeholder(format!("Type {CONFIRM_WORD} to confirm"))
    });
    window
        .subscribe(&input, cx, |_, event: &InputEvent, window, _| {
            if matches!(event, InputEvent::Change) {
                window.refresh();
            }
        })
        .detach();
    let focus = input.clone();
    window.defer(cx, move |window, cx| {
        focus.update(cx, |s, cx| s.focus(window, cx))
    });
    // The Mac's updater is listed by its file; Windows' task has none.
    let tasks: Vec<String> = jobs()
        .iter()
        .filter(|job| matches!(job, Job::ScheduledTask(_)))
        .filter(|_| ws.read(cx).settings.updates.while_closed)
        .map(Job::what)
        .collect();
    let lines = Lines::of(&plan, running, &tasks);
    window.open_dialog(cx, move |dialog, _, cx| {
        let typed = input
            .read(cx)
            .value()
            .trim()
            .eq_ignore_ascii_case(CONFIRM_WORD);
        let (ws, input2) = (ws.clone(), input.clone());
        let theme = cx.theme().clone();
        let section = |title: &str, items: &[String]| {
            v_flex()
                .gap(px(4.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.to_string()),
                )
                .children(items.iter().map(|i| {
                    div()
                        .text_color(theme.muted_foreground)
                        .child(format!("• {i}"))
                }))
        };
        dialog
            .title("Delete all Trek data?")
            .w(px(560.))
            .child(
                v_flex()
                    .gap(px(12.))
                    // Room for the field's ring.
                    .pb(px(4.))
                    .text_size(px(crate::scale::text::BODY))
                    .child(
                        v_flex()
                            .id("wipe-confirm")
                            .test_support()
                            .gap(px(12.))
                            .max_h(px(400.))
                            .overflow_y_scroll()
                            .child(div().child(lines.intro.clone()))
                            .child(section("Deleted", &lines.goes))
                            .child(section("Kept", &lines.stays)),
                    )
                    // Under the list, always in view.
                    .child(Input::new(&input).id("wipe-word").small()),
            )
            .footer(
                gpui_kit::component::dialog::DialogFooter::new()
                    .gap_2()
                    .child(
                        gpui_kit::component::dialog::DialogClose::new()
                            .child(Button::new("wipe-cancel").small().ghost().label("Cancel")),
                    )
                    .child(
                        gpui_kit::component::dialog::DialogAction::new().child(
                            Button::new("wipe-delete")
                                .small()
                                .danger()
                                .label("Delete and quit")
                                .disabled(!typed)
                                .on_click(move |_, window, cx| {
                                    let typed = input2
                                        .read(cx)
                                        .value()
                                        .trim()
                                        .eq_ignore_ascii_case(CONFIRM_WORD);
                                    if typed {
                                        run(ws.clone(), window, cx);
                                    }
                                }),
                        ),
                    ),
            )
    });
}

/// The confirmation's words, from the plan.
#[derive(Clone)]
struct Lines {
    intro: String,
    goes: Vec<String>,
    stays: Vec<String>,
}

impl Lines {
    /// `tasks`: the scheduled jobs that go and have no file in the plan to stand for them.
    fn of(plan: &Plan, running: usize, tasks: &[String]) -> Lines {
        let this = crate::words::words().this_computer;
        let mut intro = format!(
            "Trek deletes everything it keeps for you on {this}, then quits. The next time you open it, it starts as new. This can't be undone."
        );
        match running {
            0 => {}
            1 => intro.push_str(" The thread that's running is stopped first."),
            n => intro.push_str(&format!(
                " The {n} threads that are running are stopped first."
            )),
        }
        let mut goes: Vec<String> = plan
            .listed
            .iter()
            .map(|r| format!("{} ({})", r.what, paths::tildify(&r.path)))
            .collect();
        goes.extend(tasks.iter().cloned());
        match &plan.secrets_kept {
            None => goes.push(format!(
                "API keys and tokens Trek saved in {}",
                crate::words::words().your_credential_store
            )),
            Some(_) => {}
        }
        goes.push("Paired phones and machines: a phone connected now is told it's unpaired; any other is turned away when it next connects".into());
        let mut stays = vec![
            "Your projects and every file in them".to_string(),
            "Claude Code's, Codex's and the other agents' own history and sign-ins".to_string(),
            "Trek itself".to_string(),
        ];
        stays.extend(
            plan.kept
                .iter()
                .map(|k| format!("{} ({})", k.what, paths::tildify(&k.path))),
        );
        if let Some(why) = &plan.secrets_kept {
            stays.push(why.clone());
        }
        stays.extend(
            plan.refused
                .iter()
                .map(|(p, why)| format!("{}: not deleted, as {why}", paths::tildify(p))),
        );
        Lines { intro, goes, stays }
    }
}

/// Delete everything the plan lists and quit: running turns stop, phones are told, the phone
/// server stops; then the deleting, off the main thread; then Trek quits (or, when something
/// couldn't go, says what and where first).
pub fn run(ws: Entity<Workspace>, window: &mut Window, cx: &mut App) {
    window.close_dialog(cx);
    ws.update(cx, |ws, cx| ws.wind_down_for_wipe(cx));
    let handle = window.window_handle();
    let ws2 = ws.clone();
    cx.spawn(async move |cx| {
        // Long enough for a stopped agent to end and stop writing.
        cx.background_executor()
            .timer(std::time::Duration::from_millis(1500))
            .await;
        // Nothing on its way to the store lands there after it was emptied.
        let saved = ws2.update(cx, |ws, cx| ws.secrets_saved(cx));
        let listed = cx.background_spawn(async move {
            saved.await;
            listed()
        });
        let listed = listed.await;
        let (plan, jobs, log_end, seals) = ws2.update(cx, |ws, cx| {
            let request = request(ws, listed);
            let plan = trek_core::wipe::plan(&request);
            // Worked out while the profile is still this one.
            let jobs = jobs();
            // Its log's end is this profile's alone, also where the store is shared: kept, the next
            // log would read as one that was taken away.
            let log_end = plan
                .secrets_kept
                .as_ref()
                .map(|_| trek_core::secrets::audit::head_account());
            let seals = ws.seals();
            ws.leave_profile_for_wipe(request, cx);
            (plan, jobs, log_end, seals)
        });
        let kept = plan.clone();
        let outcome = cx
            .background_executor()
            .spawn(async move {
                // Off the schedule before their files go: a LaunchAgent whose file is gone can
                // no longer be found by it, and stays loaded until the next login.
                let still = stop_jobs(&jobs);
                // The profile's secrets are where it had them, not where this process keeps its
                // own since it left.
                paths::before_leaving(|| {
                    // What Trek checks its files by goes with them, and isn't written again.
                    let mut secrets = seals.map(|s| s.forget()).unwrap_or_default();
                    let mut outcome = trek_core::wipe::execute(&kept, forget_secret);
                    if kept.secrets_kept.is_none() {
                        let keys = crate::remote::phone_key_accounts();
                        secrets.extend(trek_core::keychain::forget_guards(&keys));
                    }
                    secrets.retain(|s| !outcome.secrets_left.contains(s));
                    outcome.secrets_left.extend(secrets);
                    outcome.left.extend(still);
                    if let Some(account) = log_end {
                        let _ = trek_core::keychain::delete(&account);
                    }
                    outcome
                })
            })
            .await;
        ws2.update(cx, |ws, cx| {
            ws.wiped = Some((plan, outcome.clone()));
            cx.notify();
        });
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        cx.update(|cx| {
            if outcome.left.is_empty() && outcome.secrets_left.is_empty() {
                cx.quit();
                return;
            }
            let _ = handle.update(cx, |_, window, cx| left_behind(&outcome, window, cx));
        });
    })
    .detach();
}

/// Delete a secret; one that still reads as there (another build of Trek's, which macOS won't let
/// this one delete) is an error.
fn forget_secret(account: &str) -> anyhow::Result<()> {
    trek_core::keychain::delete(account)?;
    anyhow::ensure!(
        trek_core::keychain::read(account) == trek_core::keychain::Lookup::Missing,
        "still saved"
    );
    Ok(())
}

/// What couldn't be deleted, and where, before Trek quits.
fn left_behind(outcome: &trek_core::wipe::Outcome, window: &mut Window, cx: &mut App) {
    let mut items: Vec<String> = outcome
        .left
        .iter()
        .map(|(p, why)| format!("{} ({why})", paths::tildify(p)))
        .collect();
    if !outcome.secrets_left.is_empty() {
        items.push(format!(
            "{} keys another build of Trek saved in {}, which this one may not delete: remove them there (search for dev.trek.Trek)",
            outcome.secrets_left.len(),
            crate::words::words().your_credential_store
        ));
    }
    window.open_alert_dialog(cx, move |alert, _, _| {
        alert
            .title("Some of Trek's data is still there")
            .description(format!(
                "Everything else is deleted. These were in use or not Trek's to delete; Trek tries them again as it quits, and you can delete what's left yourself:\n\n{}",
                items.join("\n")
            ))
            .ok_text("Quit Trek")
            .on_ok(|_, _, cx| {
                cx.quit();
                true
            })
    });
}

impl Workspace {
    /// Before deleting: stop every running turn, tell connected phones they're unpaired (as
    /// Unpair does) and stop the phone server, and let go of the machines this one drives.
    pub fn wind_down_for_wipe(&mut self, cx: &mut Context<Self>) {
        let running: Vec<String> = self
            .live
            .keys()
            .filter(|id| self.turn_running(id))
            .cloned()
            .collect();
        for id in running {
            self.interrupt(&id, cx);
        }
        for device in self.paired_devices() {
            self.revoke_device(&device.device_id, cx);
        }
        self.settings.mobile.enabled = false;
        self.sync_remote(cx);
        let machines: Vec<String> = self
            .machines
            .list
            .iter()
            .map(|m| m.id().to_string())
            .collect();
        for host in machines {
            self.forget_machine(&host, cx);
        }
        cx.notify();
    }

    /// Right before deleting: nothing more is logged to files, counted or kept in the session's
    /// secrets folder, the database file is let go of, and (outside tests) the process leaves its profile
    /// for a throwaway folder, so what's saved on the way out doesn't make it again. As Trek
    /// quits, what `request` says (worked out while the profile was still this one) is planned and
    /// deleted once more, for anything written meanwhile.
    fn leave_profile_for_wipe(&mut self, request: Request, cx: &mut Context<Self>) {
        trek_core::session_secrets::forget_all();
        if cfg!(any(test, feature = "test-support")) {
            return;
        }
        trek_telemetry::stop();
        crate::logging::stop_files();
        crate::logging::freeze::stop();
        let throwaway = std::env::temp_dir().join(format!("trek-deleted-{}", std::process::id()));
        paths::leave(throwaway.clone());
        if let Err(e) = self.store.close() {
            tracing::warn!("delete all data: the database stays open: {e:#}");
        }
        cx.on_app_quit(move |_, _| {
            let plan = trek_core::wipe::plan(&request);
            let throwaway = throwaway.clone();
            async move {
                trek_core::wipe::execute(&plan, |_| Ok(()));
                let _ = std::fs::remove_dir_all(&throwaway);
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: GPUI's `test` attribute would come with it.
    use super::{Job, Lines, PHONE_UPDATE_AGENT, jobs_of, named_secrets};

    /// A store that can't list what it holds (Windows', Linux's) is told every account by name:
    /// the sign-ins to connections (each in parts), the OAuth clients' secrets, and the payment
    /// ledgers' seals, not only the keys typed in.
    #[test]
    fn a_store_that_cant_list_is_told_every_sign_in_by_name() {
        use trek_core::settings::McpServerConfig;
        use trek_core::settings::secrets::{mcp_sign_in_account, oauth_client_account};
        let mut s = trek_core::settings::Settings::default();
        s.tools.mcp_servers = vec![
            McpServerConfig::http("gmail", "https://gmailmcp.googleapis.com/mcp/v1", vec![]),
            McpServerConfig::http("gmail-2", "https://gmailmcp.googleapis.com/mcp/v1", vec![]),
        ];
        s.tools.set_oauth_client("google", "client-id");
        // An endpoint's key is under its id and where it answers, as it is saved.
        let endpoint = trek_core::settings::CustomEndpoint {
            id: "custom-0a1b2c3d".into(),
            name: "Work gateway".into(),
            base_url: "https://llm.example.com/v1".into(),
            models: vec![],
        };
        s.custom_endpoints = vec![endpoint];
        let saved_as = trek_core::custom_endpoint::key_account(
            "custom-0a1b2c3d",
            "https://llm.example.com/v1",
        );
        let named = named_secrets(&s);
        assert!(named.contains(&saved_as), "{saved_as} in {named:?}");
        assert!(
            named.contains(&"custom-0a1b2c3d".to_string()),
            "the bare id"
        );
        for want in [
            mcp_sign_in_account("gmail", 0),
            mcp_sign_in_account("gmail", 1),
            mcp_sign_in_account("gmail-2", 0),
            mcp_sign_in_account("gmail-2", 3),
            oauth_client_account("google"),
            trek_core::payments::limits::LEDGER_ACCOUNT.to_string(),
            trek_core::payments::limits::NEWEST_ACCOUNT.to_string(),
        ] {
            assert!(named.contains(&want), "{want} in {named:?}");
        }
    }

    /// Deleting everything takes Trek's scheduled jobs off the system's schedule, not only
    /// their files: the Mac's iPhone updater, Windows' update task. Never another profile's.
    #[test]
    fn scheduled_jobs_are_stopped_for_the_users_own_profile_only() {
        assert_eq!(jobs_of(true), []);
        let jobs = jobs_of(false);
        #[cfg(target_os = "macos")]
        assert_eq!(jobs, [Job::LaunchAgent("dev.trek.phone-update".into())]);
        #[cfg(windows)]
        assert_eq!(
            jobs,
            [Job::ScheduledTask(
                crate::workspace::update_task_name().to_string()
            )]
        );
        #[cfg(not(any(target_os = "macos", windows)))]
        assert_eq!(jobs, []);
        // The label the installer loads it under, which is also its file's name.
        assert_eq!(PHONE_UPDATE_AGENT, "dev.trek.phone-update");
    }

    /// The confirmation names a scheduled task that goes: it has no file to be listed by.
    #[test]
    fn the_confirmation_lists_a_task_that_goes() {
        let task = Job::ScheduledTask(r"Trek\Update while closed".into()).what();
        let lines = Lines::of(&Default::default(), 0, std::slice::from_ref(&task));
        assert!(lines.goes.contains(&task), "{:?}", lines.goes);
        assert!(task.contains("Update while closed"));
    }
}
