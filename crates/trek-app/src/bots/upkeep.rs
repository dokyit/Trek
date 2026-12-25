//! What an upkeep job is given in New bot (`trek_core::bots::upkeep`): the project it works in,
//! the day and time it runs, and what it may do, all of it in sight before it's made.

use super::{BotsView, caption, field_row};
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::PathBuf;
use trek_core::bots::access::LEVELS;
use trek_core::bots::{Schedule, Uses, upkeep};

const DAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// What a job does with its work, whatever its level.
const ENDS: &str = "Has its own copy of the project, and opens one draft pull request at most. Never merges, releases or comments.";

/// The projects a job can work in: a worktree needs a repository.
fn repositories(ws: &Workspace) -> Vec<(String, PathBuf)> {
    ws.workspace_projects()
        .into_iter()
        .filter(|p| p.is_repo)
        .map(|p| (p.name.clone(), p.path.clone()))
        .collect()
}

impl BotsView {
    /// Pick the project the job being made works in.
    fn hire_in(&mut self, project: PathBuf, cx: &mut Context<Self>) {
        let picked =
            upkeep::works_in(&project).and_then(
                |root| match crate::study_partner::is_study_folder(&root) {
                    true => Err("That's your study folder. Choose a code project.".to_string()),
                    false => Ok(root),
                },
            );
        // The folder dialog can answer after another kind was picked.
        if let Some(h) =
            (self.hiring.as_mut()).filter(|h| h.role.is_some_and(|r| r.uses == Uses::Project))
        {
            match picked {
                Ok(root) => (h.folder, h.error) = (Some(root), None),
                Err(why) => h.error = Some(why),
            }
        }
        cx.notify();
    }

    fn hire_in_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Choose project".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| this.hire_in(path, cx));
            }
        })
        .detach();
    }

    /// The project, when it runs and what it may do.
    pub(super) fn hire_upkeep(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(hiring) = self.hiring.as_ref() else {
            return vec![];
        };
        vec![
            field_row("Project", self.project_menu(hiring.folder.clone(), cx), cx),
            field_row("When it runs", self.week_menus(cx), cx),
            field_row("What it may do", self.may_do(hiring.access.level(), cx), cx),
        ]
    }

    fn project_menu(&self, picked: Option<PathBuf>, cx: &mut Context<Self>) -> AnyElement {
        let projects = repositories(self.workspace.read(cx));
        let label = match &picked {
            Some(p) => (projects.iter().find(|(_, path)| path == p))
                .map_or_else(|| trek_core::paths::tildify(p), |(name, _)| name.clone()),
            None => "Choose a project".to_string(),
        };
        let me = cx.entity().downgrade();
        h_flex()
            .child(
                Button::new("hire-project")
                    .small()
                    .outline()
                    .icon(Icon::new(crate::assets::Lucide::Folder))
                    .label(label)
                    .dropdown_menu(move |mut menu, _, _| {
                        menu = menu.max_h(px(320.)).scrollable(true);
                        for (name, path) in projects.clone() {
                            let me = me.clone();
                            menu = menu.item(
                                PopupMenuItem::new(name)
                                    .checked(picked.as_ref() == Some(&path))
                                    .on_click(move |_, _, cx| {
                                        let _ = me
                                            .update(cx, |this, cx| this.hire_in(path.clone(), cx));
                                    }),
                            );
                        }
                        let me = me.clone();
                        menu.when(!projects.is_empty(), |m| m.separator()).item(
                            PopupMenuItem::new("Another folder…").on_click(move |_, _, cx| {
                                let _ = me.update(cx, |this, cx| this.hire_in_folder(cx));
                            }),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The day and the hour, written to the schedule field as its settings show it later.
    fn week_menus(&self, cx: &mut Context<Self>) -> AnyElement {
        let (day, hour, minute) = match Schedule::parse(&self.fields.schedule.value(cx)) {
            Ok(Schedule::Week { day, hour, minute }) => (day, hour, minute),
            _ => (0, 9, 0),
        };
        let set = |me: WeakEntity<Self>, day: u32, hour: u32, minute: u32| {
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |this, cx| {
                    let text = Schedule::Week { day, hour, minute }.text();
                    this.fields.schedule.set(&text, window, cx);
                    cx.notify();
                });
            }
        };
        let (days, hours) = (cx.entity().downgrade(), cx.entity().downgrade());
        h_flex()
            .gap(px(6.))
            .child(
                Button::new("hire-day")
                    .small()
                    .outline()
                    .label(format!("Every {}", DAYS[day.min(6) as usize]))
                    .dropdown_menu(move |mut menu, _, _| {
                        for (i, name) in DAYS.into_iter().enumerate() {
                            let i = i as u32;
                            menu = menu.item(
                                PopupMenuItem::new(name).checked(i == day).on_click(set(
                                    days.clone(),
                                    i,
                                    hour,
                                    minute,
                                )),
                            );
                        }
                        menu
                    }),
            )
            .child(
                Button::new("hire-hour")
                    .small()
                    .outline()
                    .label(format!("At {hour:02}:{minute:02}"))
                    .dropdown_menu(move |mut menu, _, _| {
                        menu = menu.max_h(px(320.)).scrollable(true);
                        for h in 0..24 {
                            menu = menu.item(
                                PopupMenuItem::new(format!("{h:02}:00"))
                                    .checked(h == hour && minute == 0)
                                    .on_click(set(hours.clone(), day, h, 0)),
                            );
                        }
                        menu
                    }),
            )
            .into_any_element()
    }

    fn may_do(&self, now: trek_core::HandHolding, cx: &mut Context<Self>) -> AnyElement {
        let mut levels = h_flex()
            .id("hire-level")
            .test_support()
            .flex_wrap()
            .gap(px(6.));
        for (i, level) in LEVELS.into_iter().enumerate() {
            levels = levels.child(
                Button::new(("hire-level", i))
                    .small()
                    .map(|b| match level == now {
                        true => b.primary(),
                        false => b.outline(),
                    })
                    .label(level.label())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(h) = this.hiring.as_mut() {
                            h.access.level = level;
                        }
                        cx.notify();
                    })),
            );
        }
        v_flex()
            .gap(px(5.))
            .child(levels)
            .child(caption(format!("{} {ENDS}", now.description()), cx))
            .into_any_element()
    }
}
