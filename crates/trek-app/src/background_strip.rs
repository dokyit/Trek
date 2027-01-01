//! What a thread's agent left running in the background, above the composer: a dev server, a
//! browser session, a test watcher, a `Monitor`. One quiet row (each task's own row when opened):
//! what it is, the last line it printed, how long it has run, and Stop where the agent can stop
//! it. Clicking a row shows the end of its output in a popover. The agent's own sub-agents aren't
//! here: they have rows in the transcript, and the thread waits on them.
//!
//! It can be put away to one slim "Background" line, per thread, for when the user knows.
//!
//! A view of its own, cached at its height: its once-every-two-seconds tick (the clocks, and
//! reading the tasks' output from the agent) redraws only the strip.

use crate::fluent;
use crate::scale::{radius, text, to_rems};
use crate::workspace::{Scope, Workspace, WorkspaceEvent};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::popover::Popover;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::time::{Duration, Instant};
use trek_agents::BackgroundKind;
use trek_i18n::t;

const ROW: f32 = 28.;
/// The slim line the strip folds to when put away.
const SLIM: f32 = 24.;
/// Space under the rows, above the composer.
const PAD: f32 = 4.;
/// How often the strip reads its tasks' output and moves its clocks on.
const TICK: Duration = Duration::from_secs(2);
/// The most of a task's output the popover shows: its last lines.
const OUTPUT_LINES: usize = 400;
/// A row's Stop slot, there or not, so the columns before it line up.
const STOP_W: f32 = 20.;
/// The first row's controls (open the rest, put the strip away); the rows under it keep the
/// space empty, so their times and Stop buttons sit under the first's.
const CONTROLS_W: f32 = 64.;

pub struct BackgroundStrip {
    workspace: Entity<Workspace>,
    scope: Scope,
    shown: Option<Shown>,
    /// A row per task, rather than the first with a count.
    expanded: bool,
    /// Threads whose strip is put away (one slim line), as the user left it.
    hidden: std::collections::HashSet<String>,
    /// The task whose output is open in a popover.
    output: Option<String>,
    /// The window is in front: the strip reads output and ticks only then.
    active: bool,
    /// `TREK_OPEN_BACKGROUND=1` (design review): the rows open, and the first task's output.
    review: bool,
    _ticker: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

#[derive(Clone, PartialEq)]
struct Shown {
    thread: String,
    agent: trek_core::AgentId,
    rows: Vec<TaskRow>,
    /// The transcript column's widest (`Workspace::column`), which the strip lines up with.
    width: Pixels,
}

#[derive(Clone, PartialEq)]
struct TaskRow {
    id: String,
    kind: BackgroundKind,
    title: String,
    /// The last line it printed, as last read.
    line: Option<String>,
    /// Its output has been read (the popover reads it from the workspace, `Background::output`).
    read: bool,
    output_rev: u64,
    started: Instant,
    readable: bool,
    stoppable: bool,
    stopping: bool,
    /// Where the agent writes its whole output (the popover shows the end of it), if it says.
    file: Option<std::path::PathBuf>,
}

impl BackgroundStrip {
    pub fn new(
        workspace: Entity<Workspace>,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscriptions = vec![
            cx.observe(&workspace, |this, _, cx| this.sync(cx)),
            cx.subscribe(&workspace, |this, ws, event: &WorkspaceEvent, cx| {
                if let WorkspaceEvent::Background { id } = event
                    && ws.read(cx).thread_id_in(&this.scope) == Some(id.as_str())
                {
                    this.sync(cx);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                this.active = window.is_window_active() || crate::mascot::force_active();
                this._ticker = None;
                this.sync(cx);
            }),
        ];
        let mut this = Self {
            workspace,
            scope,
            shown: None,
            expanded: false,
            hidden: std::collections::HashSet::new(),
            output: None,
            active: window.is_window_active() || crate::mascot::force_active(),
            review: std::env::var("TREK_OPEN_BACKGROUND").is_ok_and(|v| v == "1"),
            _ticker: None,
            _subscriptions: subscriptions,
        };
        this.sync(cx);
        this
    }

    fn read(&self, cx: &App) -> Option<Shown> {
        let ws = self.workspace.read(cx);
        let id = ws.thread_id_in(&self.scope)?;
        let live = ws.live.get(id)?;
        let rows: Vec<TaskRow> = live
            .background_work()
            .map(|b| TaskRow {
                id: b.task.id.clone(),
                kind: b.task.kind,
                title: b.task.title.clone(),
                line: b.last_line().map(str::to_string),
                read: b.output.is_some(),
                output_rev: b.output_rev,
                started: b.started,
                readable: b.task.readable,
                stoppable: b.task.stoppable,
                stopping: b.stopping,
                file: b.task.call.as_ref().and_then(|call| {
                    live.items.iter().rev().find_map(|i| match i {
                        trek_core::store::Item::Tool { id, output, .. } if id == call => {
                            output_file(output)
                        }
                        _ => None,
                    })
                }),
            })
            .collect();
        (!rows.is_empty()).then(|| Shown {
            thread: id.to_string(),
            agent: ws
                .thread(id)
                .map(|t| t.agent.clone())
                .unwrap_or(trek_core::AgentId::ClaudeCode),
            rows,
            width: ws.column(),
        })
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        let shown = self.read(cx);
        // Tasks just started have their output read at once, not at the next tick.
        let new: Vec<(String, String)> = match (&shown, &self.shown) {
            (Some(s), old) => s
                .rows
                .iter()
                .filter(|r| {
                    r.readable
                        && old.as_ref().is_none_or(|o| {
                            o.thread != s.thread || !o.rows.iter().any(|x| x.id == r.id)
                        })
                })
                .map(|r| (s.thread.clone(), r.id.clone()))
                .collect(),
            (None, _) => vec![],
        };
        let had_output = self.output.is_some();
        if shown.as_ref().map(|s| &s.thread) != self.shown.as_ref().map(|s| &s.thread) {
            self.expanded = false;
            self.output = None;
        }
        if let Some(open) = &self.output
            && shown
                .as_ref()
                .is_none_or(|s| !s.rows.iter().any(|r| r.id == *open))
        {
            self.output = None;
        }
        // The popover goes with its output, and so does the hold it took on the native views.
        if had_output && self.output.is_none() {
            self.overlay(false, cx);
        }
        if self.review && self.output.is_none() {
            self.expanded = true;
            self.output = shown
                .as_ref()
                .and_then(|s| s.rows.first())
                .map(|r| r.id.clone());
        }
        if shown != self.shown {
            self.shown = shown;
            cx.notify();
        }
        if !new.is_empty() {
            self.workspace.update(cx, |ws, cx| {
                for (thread, task) in new {
                    ws.read_background(&thread, &task, cx);
                }
            });
        }
        self.tick(cx);
    }

    /// Tick while there's something on show (not put away) and the window is in front.
    fn tick(&mut self, cx: &mut Context<Self>) {
        if self
            .shown
            .as_ref()
            .is_none_or(|s| self.hidden.contains(&s.thread))
            || !self.active
        {
            self._ticker = None;
            return;
        }
        if self._ticker.is_some() {
            return;
        }
        self._ticker = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;
                let Ok(()) = this.update(cx, |this, cx| {
                    cx.notify();
                    this.poll(cx);
                }) else {
                    break;
                };
            }
        }));
    }

    /// Ask the agent for the end of each task's output.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let Some(s) = &self.shown else { return };
        let (thread, tasks): (String, Vec<String>) = (
            s.thread.clone(),
            s.rows
                .iter()
                .filter(|r| r.readable)
                .map(|r| r.id.clone())
                .collect(),
        );
        self.workspace.update(cx, |ws, cx| {
            for task in tasks {
                ws.read_background(&thread, &task, cx);
            }
        });
    }

    /// Its height as laid out: a row (or a row per task, opened), and the space under it.
    pub fn height(&self) -> f32 {
        match &self.shown {
            Some(s) if self.hidden.contains(&s.thread) => SLIM + PAD,
            Some(s) => (if self.expanded { s.rows.len() } else { 1 }) as f32 * ROW + PAD,
            None => 0.,
        }
    }

    /// Put the strip away to its slim line, or bring it back.
    fn set_hidden(&mut self, hidden: bool, cx: &mut Context<Self>) {
        let Some(thread) = self.shown.as_ref().map(|s| s.thread.clone()) else {
            return;
        };
        if hidden {
            self.hidden.insert(thread);
            if self.output.is_some() {
                self.set_output(None, cx);
            }
        } else {
            self.hidden.remove(&thread);
            self.poll(cx);
        }
        self.tick(cx);
        cx.notify();
    }

    /// The strip put away: "Background · 2 running", which brings it back.
    fn slim(&self, n: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        h_flex()
            .id("bg-show")
            .test_support()
            .w_full()
            .h(px(SLIM))
            .px(px(8.))
            .gap(px(8.))
            .rounded(px(fluent::control(radius::BUTTON)))
            .text_size(px(text::BODY))
            .text_color(muted)
            .cursor_pointer()
            .hover(|s| {
                s.bg(theme.foreground.opacity(0.05))
                    .text_color(theme.foreground)
            })
            .child(Icon::new(crate::assets::Lucide::Activity).size(px(14.)))
            .child(t!("background-strip"))
            .child(
                div()
                    .text_size(to_rems(text::META))
                    .child(t!("background-strip-count", count = n)),
            )
            .child(div().flex_1())
            .child(Icon::new(IconName::ChevronUp).xsmall())
            .on_click(cx.listener(|this, _, _, cx| this.set_hidden(false, cx)))
            .into_any_element()
    }

    fn set_output(&mut self, task: Option<String>, cx: &mut Context<Self>) {
        let open = task.is_some();
        self.output = task;
        self.overlay(open, cx);
        if open {
            self.poll(cx);
        }
        cx.notify();
    }

    /// A popover is open over the main window: native views (the browser) hide so they don't
    /// cover it.
    fn overlay(&self, open: bool, cx: &mut Context<Self>) {
        if !self.scope.in_main_window() {
            return;
        }
        self.workspace.update(cx, |ws, cx| {
            if ws.overlay_open != open {
                ws.overlay_open = open;
                cx.notify();
            }
        });
    }

    fn stop(&mut self, task: &str, cx: &mut Context<Self>) {
        let Some(thread) = self.shown.as_ref().map(|s| s.thread.clone()) else {
            return;
        };
        self.workspace
            .update(cx, |ws, cx| ws.stop_background(&thread, task, cx));
    }

    /// What a row shows of a task: its icon, what it is, its last line, how long it has run.
    fn row(&self, ix: usize, r: &TaskRow, more: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let open = self.output.as_deref() == Some(r.id.as_str());
        let id = r.id.clone();
        let stop = r.stoppable.then(|| {
            let id = id.clone();
            Button::new(("bg-stop", ix))
                .ghost()
                .xsmall()
                .icon(Icon::new(crate::assets::Lucide::Square).text_color(muted))
                .tooltip(if r.stopping {
                    t!("background-strip-stopping")
                } else {
                    t!("background-strip-stop-tip")
                })
                .disabled(r.stopping)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.stop(&id, cx);
                }))
        });
        // The first row opens the rest (or folds them back).
        let toggle = (ix == 0 && more > 0).then(|| {
            h_flex()
                .id("bg-toggle")
                .test_support()
                .flex_none()
                .gap(px(4.))
                .px(px(6.))
                .h(px(20.))
                .rounded(px(fluent::control(radius::CONTROL)))
                .text_size(to_rems(text::META))
                .text_color(muted)
                .cursor_pointer()
                .hover(|s| {
                    s.bg(theme.foreground.opacity(0.07))
                        .text_color(theme.foreground)
                })
                .when(!self.expanded, |el| el.child(format!("+{more}")))
                .child(
                    Icon::new(if self.expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronUp
                    })
                    .xsmall(),
                )
                // The row opens its popover on the press, not the click.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.expanded = !this.expanded;
                    cx.notify();
                }))
        });
        // The first row puts the strip away.
        let hide = (ix == 0).then(|| {
            Button::new("bg-hide")
                .ghost()
                .xsmall()
                .icon(Icon::new(crate::assets::Lucide::ChevronsDownUp).text_color(muted))
                .tooltip(t!("background-strip-hide"))
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_hidden(true, cx);
                }))
        });
        let line = r.line.clone().unwrap_or_else(|| {
            if r.readable {
                String::new()
            } else {
                t!("background-strip-running")
            }
        });
        let trigger = Trigger {
            open,
            el: h_flex()
                .id(("bg-task", ix))
                .test_support()
                .w_full()
                .h(px(ROW))
                .px(px(8.))
                .gap(px(8.))
                .rounded(px(fluent::control(radius::BUTTON)))
                .text_size(px(text::BODY))
                .cursor_pointer()
                .when(open, |el| el.bg(crate::ui::chosen_place(cx)))
                .when(!open, |el| {
                    el.hover(|s| s.bg(theme.foreground.opacity(0.05)))
                })
                .child(
                    kind_icon(r.kind)
                        .size(px(14.))
                        .text_color(crate::ui::muted_in(open, cx)),
                )
                .child(
                    crate::ui::cut_text(("bg-name", ix), r.title.clone())
                        .test_support()
                        .flex_none()
                        .max_w(relative(0.42))
                        .font_family(theme.mono_font_family.clone())
                        .text_color(theme.foreground.opacity(0.85)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(theme.mono_font_family.clone())
                        .text_size(to_rems(text::META))
                        .text_color(crate::ui::muted_in(open, cx))
                        .child(line),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(to_rems(text::META))
                        .text_color(crate::ui::muted_in(open, cx))
                        .child(crate::time::elapsed(r.started.elapsed())),
                )
                .child(div().flex_none().w(px(STOP_W)).children(stop))
                .child(
                    h_flex()
                        .flex_none()
                        .w(px(CONTROLS_W))
                        .justify_end()
                        .gap(px(4.))
                        .children(toggle)
                        .children(hide),
                )
                .into_any_element(),
        };
        let entity = cx.entity();
        let task = r.id.clone();
        Popover::new(("bg-output", ix))
            .anchor(Anchor::BottomLeft)
            .appearance(false)
            .open(open)
            .on_open_change(cx.listener(move |this, open: &bool, _, cx| {
                this.set_output(open.then(|| task.clone()), cx)
            }))
            .trigger(trigger)
            .content(move |_, _, cx| entity.update(cx, |this, cx| this.output_card(cx)))
            .into_any_element()
    }

    /// The popover over a task: what it is, the end of what it printed, and Stop.
    fn output_card(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let Some((r, agent, thread)) = self.shown.as_ref().and_then(|s| {
            Some((
                s.rows
                    .iter()
                    .find(|r| Some(&r.id) == self.output.as_ref())?
                    .clone(),
                s.agent.clone(),
                s.thread.clone(),
            ))
        }) else {
            return div().into_any_element();
        };
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let text = r.read.then(|| {
            let ws = self.workspace.read(cx);
            let output = ws
                .live
                .get(&thread)
                .and_then(|l| l.background.iter().find(|b| b.task.id == r.id))
                .and_then(|b| b.output.as_deref())
                .unwrap_or_default();
            let lines: Vec<&str> = output.lines().collect();
            lines[lines.len().saturating_sub(OUTPUT_LINES)..].join("\n")
        });
        let id = r.id.clone();
        let stop = r.stoppable.then(|| {
            Button::new("bg-output-stop")
                .small()
                .outline()
                .icon(Icon::new(crate::assets::Lucide::Square))
                .label(if r.stopping {
                    t!("background-strip-stopping")
                } else {
                    t!("composer-stop")
                })
                .disabled(r.stopping)
                .on_click(cx.listener(move |this, _, _, cx| this.stop(&id, cx)))
        });
        // All of it, in a text editor: the popover only keeps the end.
        let full = r.file.clone().map(|file| {
            Button::new("bg-output-full")
                .small()
                .ghost()
                .icon(Icon::new(IconName::ExternalLink))
                .label(t!("background-strip-full-output"))
                .tooltip(file.display().to_string())
                .on_click(move |_, _, _| open_in_text_editor(&file))
        });
        let note = if !r.readable {
            t!("background-strip-not-shared", agent = agent.display_name())
        } else if text.as_deref().is_some_and(|t| !t.trim().is_empty()) {
            t!("background-strip-output-note")
        } else if text.is_some() {
            t!("background-strip-no-output")
        } else {
            t!("background-strip-reading")
        };
        crate::ui::menu_surface(cx)
            .id("bg-output-card")
            .test_support()
            .w(px(560.))
            .p(px(12.))
            .gap(px(8.))
            .child(
                h_flex()
                    .gap(px(8.))
                    .text_size(px(text::BODY))
                    .child(kind_icon(r.kind).size(px(15.)).text_color(muted))
                    .child(
                        crate::ui::cut_text("bg-output-name", r.title.clone())
                            .flex_1()
                            .font_family(theme.mono_font_family.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_size(to_rems(text::META))
                            .text_color(muted)
                            .child(format!(
                                "{} · {}",
                                kind_label(r.kind),
                                crate::time::elapsed(r.started.elapsed())
                            )),
                    )
                    .children(full)
                    .children(stop),
            )
            .when_some(text.filter(|t| !t.trim().is_empty()), |el, t| {
                el.child(
                    div()
                        .id("bg-output-text")
                        .test_support()
                        .max_h(px(300.))
                        .overflow_y_scroll()
                        .p(px(12.))
                        .rounded(px(fluent::control(radius::BUTTON)))
                        .bg(theme.foreground.opacity(0.045))
                        .font_family(theme.mono_font_family.clone())
                        .text_size(to_rems(text::META))
                        .line_height(relative(1.45))
                        .child(t),
                )
            })
            .child(
                div()
                    .text_size(to_rems(text::META))
                    .text_color(muted)
                    .child(note),
            )
            .into_any_element()
    }
}

/// `file` in the user's text editor, as the Mac's `open -t` does. Output files have no extension
/// Windows knows, so there it's opened as a `.txt` would be (whatever opens those: Notepad,
/// Notepad++, VS Code), and in Notepad if the shell can't. There it's done on a thread of its
/// own: the shell pumps window messages while it works, and a window procedure entered from the
/// UI thread's click handler finds the app still borrowed and panics where it can't unwind.
fn open_in_text_editor(file: &std::path::Path) {
    #[cfg(windows)]
    {
        let file = file.to_path_buf();
        let _ = std::thread::Builder::new()
            .name("trek-open-output".into())
            .spawn(move || {
                use std::os::windows::ffi::OsStrExt as _;
                use windows::Win32::System::Com::{
                    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
                    CoUninitialize,
                };
                use windows_sys::Win32::UI::Shell::{
                    SEE_MASK_CLASSNAME, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
                };
                use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
                // SAFETY: the first COM call on this new thread (the shell's extensions want a
                // single-threaded apartment), undone below once it's done.
                let joined = unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
                }
                .is_ok();
                let wide = |s: &std::ffi::OsStr| s.encode_wide().chain([0]).collect::<Vec<u16>>();
                let (path, class, verb) = (
                    wide(file.as_os_str()),
                    wide(".txt".as_ref()),
                    wide("open".as_ref()),
                );
                // SAFETY: all zeroes is a valid SHELLEXECUTEINFOW (integers, null pointers and
                // handles).
                let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
                info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
                // NOASYNC: this thread has no message loop and ends right after, which would cut the
                // opening short where the shell hands the file over in its own time.
                info.fMask = SEE_MASK_CLASSNAME | SEE_MASK_NOASYNC;
                info.lpVerb = verb.as_ptr();
                info.lpFile = path.as_ptr();
                info.lpClass = class.as_ptr();
                info.nShow = SW_SHOWNORMAL;
                // SAFETY: the strings it points at outlive the call.
                if unsafe { ShellExecuteExW(&mut info) } == 0 {
                    let _ = trek_core::procs::command("notepad.exe").arg(&file).spawn();
                }
                if joined {
                    // SAFETY: balances the successful CoInitializeEx above, on the same thread.
                    unsafe { CoUninitialize() };
                }
            });
    }
    #[cfg(not(windows))]
    {
        let _ = trek_core::procs::command("/usr/bin/open")
            .arg("-t")
            .arg(file)
            .spawn();
    }
}

/// Where an agent writes a background command's whole output, as the call's result says
/// (Claude Code: "Command running in background with ID: b1x2. Output is being written to:
/// /private/tmp/claude-501/…/tasks/b1x2.output"; Trek's mock agent says it the same way).
fn output_file(result: &str) -> Option<std::path::PathBuf> {
    let path = output_path(result, cfg!(windows))?;
    (path.starts_with('/') || std::path::Path::new(path).is_absolute())
        .then(|| std::path::PathBuf::from(path))
}

/// The path the sentence "Output is being written to[:] <path>[.|;…]" names. It runs to a `;` or
/// the end of the line; the path itself ends at the first space, except that a Windows one
/// (`C:\Users\Alex J\…`, `\\server\share\…`) may hold spaces and ends where the sentence does,
/// at its closing ". " or the end. `windows` is whether to read paths that way.
fn output_path(result: &str, windows: bool) -> Option<&str> {
    const MARK: &str = "Output is being written to";
    let rest = result
        .split(MARK)
        .nth(1)?
        .trim_start_matches(':')
        .trim_start();
    let sentence = rest.lines().next()?.split(';').next()?;
    let path = if windows && is_windows_path(sentence) {
        // A folder may be called "J. Smith": a ". " ends the path only where nothing after it
        // reads as more of one (no separator), else it is the sentence's own full stop.
        sentence
            .match_indices(". ")
            .find(|(i, _)| !sentence[i + 2..].contains(['\\', '/']))
            .map_or(sentence, |(i, _)| &sentence[..i])
    } else {
        sentence.split_whitespace().next()?
    };
    Some(path.trim_end().trim_end_matches('.'))
}

/// `C:\…`, `C:/…` or `\\server\…`.
fn is_windows_path(s: &str) -> bool {
    let b = s.as_bytes();
    s.starts_with(r"\\")
        || (b.len() >= 3
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && matches!(b[2], b'\\' | b'/'))
}

/// The icon a task's kind wears.
pub fn kind_icon(kind: BackgroundKind) -> Icon {
    match kind {
        BackgroundKind::Shell => Icon::new(crate::assets::Lucide::Terminal),
        BackgroundKind::Monitor => Icon::new(crate::assets::Lucide::Radar),
        BackgroundKind::Agent => Icon::new(crate::assets::Lucide::Users),
        BackgroundKind::Other => Icon::new(crate::assets::Lucide::Activity),
    }
}

fn kind_label(kind: BackgroundKind) -> String {
    match kind {
        BackgroundKind::Shell => t!("rules-kind-command"),
        BackgroundKind::Monitor => t!("background-strip-watching"),
        BackgroundKind::Agent => t!("workers-one"),
        BackgroundKind::Other => t!("background-strip-task"),
    }
}

/// An element as a popover's trigger (which must say whether it's open).
#[derive(IntoElement)]
pub(crate) struct Trigger {
    pub(crate) open: bool,
    pub(crate) el: AnyElement,
}

impl Selectable for Trigger {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }
    fn is_selected(&self) -> bool {
        self.open
    }
}

impl RenderOnce for Trigger {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.el
    }
}

impl Render for BackgroundStrip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(any(test, feature = "test-support", feature = "shots"))]
        crate::test_support::rendered("BackgroundStrip");
        let Some(shown) = self.shown.clone() else {
            return div().into_any_element();
        };
        let more = shown.rows.len() - 1;
        let rows: Vec<AnyElement> = if self.hidden.contains(&shown.thread) {
            vec![self.slim(shown.rows.len(), cx)]
        } else {
            shown
                .rows
                .iter()
                .enumerate()
                .take(if self.expanded { shown.rows.len() } else { 1 })
                .map(|(ix, r)| self.row(ix, r, more, cx))
                .collect()
        };
        h_flex()
            .id("background-strip")
            .test_support()
            .w_full()
            .justify_center()
            .px_6()
            .pb(px(PAD))
            .child(v_flex().w_full().max_w(shown.width).children(rows))
            .into_any_element()
    }
}

/// The strip as a window lays it out: cached at its height (zero while there's nothing to show).
pub fn cached(strip: &Entity<BackgroundStrip>, cx: &App) -> AnyElement {
    let h = strip.read(cx).height();
    strip
        .clone()
        .cached(StyleRefinement::default().w_full().flex_none().h(px(h)))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{output_file, output_path};
    use std::path::PathBuf;

    #[test]
    fn where_a_command_s_whole_output_goes() {
        let claude = "Command running in background with ID: b1x2. Output is being written to: /private/tmp/claude-501/-Users-me-app/9f/tasks/b1x2.output.";
        assert_eq!(
            output_file(claude),
            Some(PathBuf::from(
                "/private/tmp/claude-501/-Users-me-app/9f/tasks/b1x2.output"
            ))
        );
        let monitor = "Monitor started. Output is being written to /tmp/claude-501/x/tasks/m7.output; use Read on that path for interim output.";
        assert_eq!(
            output_file(monitor),
            Some(PathBuf::from("/tmp/claude-501/x/tasks/m7.output"))
        );
        assert_eq!(
            output_file("Command running in background with ID: b1x2."),
            None
        );
        assert_eq!(
            output_file("Output is being written to: somewhere"),
            None,
            "only a path"
        );
    }

    #[test]
    fn a_unix_path_stops_at_its_first_space_or_semicolon() {
        let said = "Output is being written to: /tmp/claude-501/x/tasks/b1.output. Read it later.";
        assert_eq!(
            output_path(said, false),
            Some("/tmp/claude-501/x/tasks/b1.output")
        );
        assert_eq!(
            output_path(
                "Output is being written to /tmp/a b/c.output; see it",
                false
            ),
            Some("/tmp/a")
        );
        // Where a Windows path can't be one, nothing about it changes.
        assert_eq!(
            output_path(r"Output is being written to: C:\Temp\a b\c.output.", false),
            Some(r"C:\Temp\a")
        );
    }

    #[test]
    fn a_windows_path_keeps_its_spaces() {
        let said = r"Command running in background with ID: b1x2. Output is being written to: C:\Users\Alex J\AppData\Local\Temp\claude\tasks\b1x2.output.";
        assert_eq!(
            output_path(said, true),
            Some(r"C:\Users\Alex J\AppData\Local\Temp\claude\tasks\b1x2.output")
        );
        let monitor = r"Monitor started. Output is being written to D:/My Tasks/m7.output; use Read on that path for interim output.";
        assert_eq!(output_path(monitor, true), Some("D:/My Tasks/m7.output"));
        let unc =
            r"Output is being written to: \\nas\team share\tasks\b.output. It is still running.";
        assert_eq!(
            output_path(unc, true),
            Some(r"\\nas\team share\tasks\b.output")
        );
        assert_eq!(
            output_path(r"Output is being written to C:\a b.output", true),
            Some(r"C:\a b.output"),
            "the end of the line ends it"
        );
        // A Unix path on Windows is still cut at the first space, and a bare word isn't a drive.
        assert_eq!(
            output_path("Output is being written to: /tmp/x.output. Done.", true),
            Some("/tmp/x.output")
        );
        assert_eq!(
            output_path("Output is being written to: c:foo bar", true),
            Some("c:foo")
        );
    }

    #[test]
    fn a_windows_folder_name_may_hold_a_full_stop_and_space() {
        let said = r"Output is being written to: C:\Users\J. Smith\AppData\Local\Temp\claude\tasks\b1.output.";
        assert_eq!(
            output_path(said, true),
            Some(r"C:\Users\J. Smith\AppData\Local\Temp\claude\tasks\b1.output")
        );
        let then_more =
            r"Output is being written to: C:\Users\J. Smith\tasks\b1.output. It is still running.";
        assert_eq!(
            output_path(then_more, true),
            Some(r"C:\Users\J. Smith\tasks\b1.output")
        );
    }

    #[cfg(windows)]
    #[test]
    fn on_windows_a_spaced_path_comes_back_whole() {
        let said = r"Output is being written to: C:\Users\Alex J\Temp\b1x2.output.";
        assert_eq!(
            output_file(said),
            Some(PathBuf::from(r"C:\Users\Alex J\Temp\b1x2.output"))
        );
    }
}

#[cfg(any(test, feature = "test-support"))]
impl BackgroundStrip {
    /// The task whose output is open.
    pub fn output_open(&self) -> Option<String> {
        self.output.clone()
    }

    /// The rows as shown: "npm run dev — ➜ Local: http://localhost:5173/", with "(stop)" where
    /// it can be stopped.
    pub fn rows(&self) -> Vec<String> {
        let Some(s) = &self.shown else { return vec![] };
        if self.hidden.contains(&s.thread) {
            return vec![format!("Background · {} running", s.rows.len())];
        }
        s.rows
            .iter()
            .take(if self.expanded { s.rows.len() } else { 1 })
            .map(|r| {
                format!(
                    "{} — {}{}",
                    r.title,
                    r.line.clone().unwrap_or_default(),
                    if r.stoppable { " (stop)" } else { "" }
                )
            })
            .collect()
    }
}
