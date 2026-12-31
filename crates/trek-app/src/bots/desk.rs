//! A Trek bot and its owner's career (docs/career.md), for one made from that template: the
//! switches in its settings' Access (`bot-desk`), and its CV and drafts page: the CV, what work the owner is looking for, what the bot drafted and the jobs it found. The bot
//! drafts; what's here is for the owner to copy, send and post themselves.

use super::{BotsView, caption, field_row, section};
use crate::scale::{radius, text, to_rems};
use crate::ui;
use crate::workspace::desk::Seen;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::path::Path;
use trek_core::bots::Bot;
use trek_core::bots::access::{self, Access, Conn};
use trek_core::desk::store::{self, Kind};
use trek_core::desk::{self, Draft, Job};
use trek_core::store::now_ms;
use trek_i18n::{Said, said, t};

/// The owner's own profile: LinkedIn sends whoever is signed in there.
const LINKEDIN: &str = "https://www.linkedin.com/in/me/";
/// How much of a draft is shown before it's opened.
const PREVIEW: usize = 420;

/// The CV and drafts page of the bot picked, while it's open.
#[derive(Default)]
pub(super) struct DeskPage {
    pub open: bool,
    /// What went wrong with the last thing done here.
    error: Option<Said>,
    /// The bot whose words are in the field for what the owner is looking for.
    criteria_for: Option<String>,
    /// Those words were just saved.
    saved: bool,
}

/// What each one does, under its name.
pub(crate) fn what(server: &str) -> Said {
    match server {
        desk::CV => {
            said!("bot-desk-cv")
        }
        desk::PROFILE => {
            said!("bot-desk-profile")
        }
        _ => {
            said!("bot-desk-jobs")
        }
    }
}

/// How long `text` is, in words.
fn words(text: &str) -> String {
    t!("bot-desk-words", count = text.split_whitespace().count())
}

/// What a draft is, as the page names it.
fn kind_name(kind: Kind) -> String {
    match kind {
        Kind::LinkedInHeadline => t!("bot-draft-headline"),
        Kind::LinkedInAbout => t!("bot-draft-about"),
        Kind::LinkedInExperience => t!("bot-draft-experience"),
        Kind::GithubReadme => t!("bot-draft-readme"),
        Kind::CoverLetter => t!("bot-draft-letter"),
        Kind::EmailReply => t!("bot-draft-email"),
        Kind::CvLine => t!("bot-draft-cv"),
        Kind::Application => t!("bot-draft-application"),
    }
}

/// The start of a draft.
fn preview(text: &str) -> String {
    match text.char_indices().nth(PREVIEW) {
        Some((at, _)) => format!("{}…", text[..at].trim_end()),
        None => text.to_string(),
    }
}

/// The CV in the file at `path`, if Trek can read one there.
fn cv_in(path: &Path) -> Result<String, Said> {
    let ext = (path.extension()).map(|e| e.to_string_lossy().to_ascii_lowercase());
    if !matches!(ext.as_deref(), Some("md" | "markdown" | "txt") | None) {
        return Err(said!("bot-cv-not-text"));
    }
    let size = std::fs::metadata(path).map_or(0, |m| m.len());
    if size > 4 * store::LONGEST_CV as u64 {
        return Err(said!("bot-cv-too-long"));
    }
    std::fs::read_to_string(path).map_err(|_| said!("bot-cv-unread"))
}

impl BotsView {
    fn desk_has(bot: &Bot, server: &str) -> bool {
        (bot.trek.as_ref())
            .and_then(|t| t.access.as_ref())
            .is_some_and(|a| a.has(Conn::named(server)))
    }

    /// Whether `bot` has a CV and drafts page.
    pub(super) fn has_desk(bot: &Bot) -> bool {
        Self::desk_has(bot, desk::CV) || Self::desk_has(bot, desk::JOBS)
    }

    pub(super) fn desk_open(&mut self, bot: &str, cx: &mut Context<Self>) {
        self.settings = false;
        self.desk = DeskPage {
            open: true,
            ..Default::default()
        };
        self.workspace.update(cx, |ws, cx| ws.desk_look(bot, cx));
        cx.notify();
    }

    /// The switches, after the bot's connections.
    pub(super) fn desk_section(
        &mut self,
        bot: &Bot,
        a: &Access,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        // Nothing of it for a bot that has nothing to do with it.
        if !bot.trek.as_ref().is_some_and(|t| t.has_career()) {
            return vec![];
        }
        let theme = cx.theme().clone();
        let (github, weekly) = {
            let ws = self.workspace.read(cx);
            (ws.github_ready(), ws.bot_weekly(&bot.id))
        };
        let row = |id: (&'static str, usize),
                   first: bool,
                   title: String,
                   note: String,
                   more: Option<AnyElement>,
                   switch: Switch| {
            h_flex()
                .id(id)
                .test_support()
                .items_start()
                .gap(px(12.))
                .px(px(12.))
                .py(px(8.))
                .when(!first, |el| {
                    el.border_t_1().border_color(theme.foreground.opacity(0.06))
                })
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(div().text_size(px(text::BODY)).child(title))
                        .child(
                            div()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(note),
                        )
                        .children(more),
                )
                .child(switch)
                .into_any_element()
        };
        let mut rows: Vec<AnyElement> = vec![];
        for (i, server) in desk::SERVERS.into_iter().enumerate() {
            let on = a.has(Conn::named(server));
            // What can't work here isn't shown, unless it's on and there to be turned off.
            if server == desk::PROFILE && !github && !on {
                continue;
            }
            let bid = bot.id.clone();
            let open = (on
                && server != desk::PROFILE
                && (server == desk::CV || !Self::desk_has(bot, desk::CV)))
            .then(|| {
                let bid = bot.id.clone();
                h_flex()
                    .pt(px(6.))
                    .child(
                        Button::new("bot-desk-open-row")
                            .xsmall()
                            .outline()
                            .label(t!("bot-desk-open"))
                            .on_click(cx.listener(move |this, _, _, cx| this.desk_open(&bid, cx))),
                    )
                    .into_any_element()
            });
            rows.push(row(
                ("bot-desk-row", i),
                rows.is_empty(),
                access::shown_name(server).shown().into_owned(),
                what(server).shown().into_owned().into(),
                open,
                Switch::new(("bot-desk", i))
                    .checked(on)
                    .small()
                    .on_click(cx.listener(move |this, on: &bool, _, cx| {
                        let on = *on;
                        this.change_access(&bid, cx, move |a| a.set(server, on));
                    })),
            ));
            // It compares with the CV, so it's there with it (or to be turned off).
            if server == desk::CV && (on || weekly.is_some()) {
                let bid = bot.id.clone();
                let note = match weekly.and_then(|w| w.schedule.next_ms(w.last)) {
                    Some(at) if on && !bot.paused => {
                        t!("bot-weekly-next", next = super::next_words(at))
                    }
                    _ => t!("bot-weekly-note").into(),
                };
                rows.push(row(
                    ("bot-desk-weekly-row", 0),
                    false,
                    t!("bot-weekly").into(),
                    note,
                    None,
                    Switch::new("bot-desk-weekly")
                        .checked(weekly.is_some())
                        .small()
                        .on_click(cx.listener(move |this, on: &bool, _, cx| {
                            let on = *on;
                            this.workspace
                                .update(cx, |ws, cx| ws.bot_set_weekly(&bid, on, cx));
                        })),
                ));
            }
        }
        vec![
            section(t!("bot-role-career"), cx),
            v_flex()
                .id("bot-desk-list")
                .test_support()
                .rounded(px(crate::fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.foreground.opacity(0.08))
                .children(rows)
                .into_any_element(),
        ]
    }

    // ---------- the CV and drafts page ----------

    /// Do `act` to `bot`'s desk, and say here what went wrong.
    fn desk_do(
        &mut self,
        bot: &str,
        cx: &mut Context<Self>,
        act: impl FnOnce(&str) -> Result<(), Said> + Send + 'static,
    ) {
        self.desk.error = None;
        self.desk.saved = false;
        let view = cx.weak_entity();
        self.workspace.update(cx, |ws, cx| {
            ws.desk_change(bot, cx, act, move |_, said, cx| {
                // After this change to the workspace: the page reads it as it draws.
                cx.defer(move |cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.desk.error = said.err();
                        cx.notify();
                    });
                });
            })
        });
        cx.notify();
    }

    fn pick_cv(&mut self, bot: String, window: &mut Window, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t!("bot-cv-pick").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.desk_do(&bot, cx, move |bot| store::set_cv(bot, &cv_in(&path)?));
            });
        })
        .detach();
    }

    fn paste_cv(&mut self, bot: &str, cx: &mut Context<Self>) {
        let bot = bot.to_string();
        crate::clipboard::text(self, cx, move |this, pasted, cx| {
            this.desk_do(&bot, cx, move |bot| match pasted {
                Some(t) if !t.trim().is_empty() => store::set_cv(bot, &t),
                _ => Err(said!("bot-cv-clipboard-empty")),
            });
        });
    }

    pub(super) fn desk_sheet(
        &mut self,
        bot: &Bot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let seen = self.workspace.read(cx).desk_seen(&bot.id);
        let mut body: Vec<AnyElement> = vec![];
        if let Some(e) =
            (self.desk.error.clone()).or_else(|| seen.as_ref().and_then(|s| s.problem.clone()))
        {
            body.push(
                div()
                    .id("bot-desk-error")
                    .test_support()
                    .text_size(px(text::LABEL))
                    .text_color(crate::palette::failed(cx))
                    .child(e.shown().into_owned())
                    .into_any_element(),
            );
        }
        if let Some(seen) = seen {
            if Self::desk_has(bot, desk::CV) {
                body.extend(self.cv_rows(bot, seen.cv.as_deref(), cx));
            }
            if Self::desk_has(bot, desk::JOBS) {
                if self.desk.criteria_for.as_deref() != Some(&bot.id) {
                    self.desk.criteria_for = Some(bot.id.clone());
                    self.fields.criteria.set(&seen.desk.criteria, window, cx);
                }
                body.extend(self.criteria_rows(bot, cx));
            }
            body.extend(self.draft_rows(bot, &seen, cx));
            if Self::desk_has(bot, desk::JOBS) || !seen.desk.jobs.is_empty() {
                body.extend(self.job_rows(bot, &seen, cx));
            }
        }
        div()
            .id("bot-desk-layer")
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("bot-desk-scrim")
                    .absolute()
                    .inset_0()
                    .bg(black().opacity(0.18))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.desk.open = false;
                        cx.notify();
                    })),
            )
            .child(
                v_flex()
                    .id("bot-desk-page")
                    .test_support()
                    .occlude()
                    .absolute()
                    .top_0()
                    .right_0()
                    .bottom_0()
                    .w(px(520.))
                    .max_w_full()
                    .bg(theme.background)
                    .border_l_1()
                    .border_color(theme.foreground.opacity(0.08))
                    .shadow_lg()
                    .child(
                        h_flex()
                            .flex_none()
                            .h(px(48.))
                            .px(px(16.))
                            .border_b_1()
                            .border_color(theme.foreground.opacity(0.06))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(text::TITLE))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(t!("bot-tool-cv")),
                            )
                            .child(
                                ui::icon_button(
                                    "bot-desk-close",
                                    crate::assets::Lucide::X,
                                    t!("palette-close"),
                                )
                                .on_click(cx.listener(
                                    |this, _, _, cx| {
                                        this.desk.open = false;
                                        cx.notify();
                                    },
                                )),
                            ),
                    )
                    .child(
                        v_flex()
                            .id("bot-desk-body")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(16.))
                            .py(px(16.))
                            .gap(px(12.))
                            .children(body),
                    ),
            )
            .into_any_element()
    }

    fn card(
        &self,
        id: (&'static str, usize),
        cx: &App,
    ) -> impl IntoElement + ParentElement + gpui_kit::prelude::FluentBuilder + use<> {
        v_flex()
            .id(id)
            .test_support()
            .flex_none()
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(crate::fluent::surface(radius::CARD)))
            .border_1()
            .border_color(cx.theme().foreground.opacity(0.08))
    }

    fn cv_rows(&self, bot: &Bot, cv: Option<&str>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let (pick, paste) = (bot.id.clone(), bot.id.clone());
        let has = cv.is_some();
        let choose = Button::new("bot-cv-choose")
            .xsmall()
            .outline()
            .label(if has {
                t!("bot-cv-replace")
            } else {
                t!("bot-cv-choose")
            })
            .on_click(
                cx.listener(move |this, _, window, cx| this.pick_cv(pick.clone(), window, cx)),
            );
        let paste = Button::new("bot-cv-paste")
            .xsmall()
            .outline()
            .label(t!("bot-cv-paste"))
            .on_click(cx.listener(move |this, _, _, cx| this.paste_cv(&paste, cx)));
        let mut buttons = h_flex().flex_wrap().gap(px(6.));
        if let Some(text) = cv {
            let path = self.workspace.read(cx).desk_cv_path(&bot.id);
            let text = text.to_string();
            buttons = buttons
                .child(
                    Button::new("bot-cv-open")
                        .xsmall()
                        .outline()
                        .label(t!("settings-open"))
                        .on_click(move |_, _, cx| open_file(&path, cx)),
                )
                .child(
                    Button::new("bot-cv-copy")
                        .xsmall()
                        .outline()
                        .label(t!("connections-copy"))
                        .on_click(move |_, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                        }),
                );
        }
        let untitled = t!("bot-cv");
        let said = match cv {
            Some(t) => {
                let first = (t.lines())
                    .map(|l| l.trim_start_matches('#').trim())
                    .find(|l| !l.is_empty())
                    .unwrap_or(&untitled);
                (super::one_line(first, 80), words(t))
            }
            None => (t!("bot-cv-none").into(), t!("bot-cv-none-note").into()),
        };
        vec![
            section(t!("bot-cv"), cx),
            self.card(("bot-cv", 0), cx)
                .child(
                    v_flex()
                        .gap(px(2.))
                        .child(div().text_size(px(text::BODY)).child(said.0))
                        .child(
                            div()
                                .text_size(px(text::LABEL))
                                .text_color(theme.muted_foreground)
                                .child(said.1),
                        ),
                )
                .child(buttons.child(choose).child(paste))
                .into_any_element(),
        ]
    }

    fn criteria_rows(&self, bot: &Bot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let bid = bot.id.clone();
        let saved = self.desk.saved;
        vec![
            field_row(
                t!("bot-criteria"),
                self.fields.criteria.view(t!("bot-criteria")),
                cx,
            ),
            h_flex()
                .gap(px(8.))
                .child(
                    Button::new("bot-criteria-save")
                        .xsmall()
                        .outline()
                        .label(t!("connections-save"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let said = this.fields.criteria.value(cx).trim().to_string();
                            this.desk_do(&bid, cx, move |bot| {
                                store::change(bot, |d| d.criteria = said)
                            });
                            this.desk.saved = true;
                        })),
                )
                .when(saved, |el| el.child(caption(t!("link-saved"), cx)))
                .into_any_element(),
        ]
    }

    fn draft_rows(&self, bot: &Bot, seen: &Seen, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let drafts = &seen.desk.drafts;
        let mut out = vec![section(t!("bot-drafts", count = drafts.len()), cx)];
        if drafts.is_empty() {
            out.push(caption(t!("bot-drafts-none", bot = &bot.name), cx));
        }
        for (i, d) in drafts.iter().rev().enumerate() {
            let text = seen.texts.get(&d.id).cloned().unwrap_or_default();
            out.push(self.draft_card(bot, i, d, text, cx));
        }
        out
    }

    fn draft_card(
        &self,
        bot: &Bot,
        i: usize,
        d: &Draft,
        text: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let short = preview(&text);
        let (use_, gone) = (
            (bot.id.clone(), d.id.clone()),
            (bot.id.clone(), d.id.clone()),
        );
        let path = store::draft_path(&bot.id, d);
        let used = d.used;
        let mut check: Vec<String> = vec![];
        if !d.unsaid.is_empty() {
            check.push(t!("bot-draft-unsaid", facts = d.unsaid.join(", ")));
        }
        check.extend(d.unsure.iter().cloned());
        self.card(("bot-draft", i), cx)
            .child(
                h_flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(div().text_size(px(text::BODY)).child(d.title.clone()))
                            .child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(match used {
                                        Some(at) => t!(
                                            "bot-draft-used",
                                            kind = kind_name(d.kind),
                                            made = super::clock(d.at),
                                            used = super::clock(at)
                                        ),
                                        None => {
                                            format!(
                                                "{} · {}",
                                                kind_name(d.kind),
                                                super::clock(d.at)
                                            )
                                        }
                                    }),
                            ),
                    )
                    .child(
                        ui::icon_button(
                            ("bot-draft-remove", i),
                            crate::assets::Lucide::X,
                            t!("settings-remove"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = gone.1.clone();
                            this.desk_do(&gone.0, cx, move |b| store::remove_draft(b, &id));
                        })),
                    ),
            )
            .child(
                div()
                    .text_size(px(text::LABEL))
                    .line_height(relative(1.45))
                    .child(SharedString::from(short)),
            )
            .when(!check.is_empty(), |el| {
                el.child(
                    v_flex()
                        .id(("bot-draft-check", i))
                        .test_support()
                        .gap(px(2.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(crate::fluent::control(radius::CONTROL)))
                        .bg(theme.foreground.opacity(0.04))
                        .text_size(px(text::LABEL))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child(t!("bot-draft-check")),
                        )
                        .children(check),
                )
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        Button::new(("bot-draft-copy", i))
                            .xsmall()
                            .outline()
                            .label(t!("connections-copy"))
                            .on_click(move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
                            }),
                    )
                    .child(
                        Button::new(("bot-draft-open", i))
                            .xsmall()
                            .outline()
                            .label(t!("settings-open"))
                            .on_click(move |_, _, cx| open_file(&path, cx)),
                    )
                    .when(d.kind.is_linkedin(), |el| {
                        el.child(
                            Button::new(("bot-draft-linkedin", i))
                                .xsmall()
                                .outline()
                                .label(t!("bot-open-linkedin"))
                                .on_click(|_, _, cx| open_page(LINKEDIN, cx)),
                        )
                    })
                    .child(
                        Button::new(("bot-draft-used", i))
                            .xsmall()
                            .ghost()
                            .label(if used.is_some() {
                                t!("bot-draft-unmark")
                            } else {
                                t!("bot-draft-mark")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let id = use_.1.clone();
                                this.desk_do(&use_.0, cx, move |b| {
                                    store::change(b, |d| {
                                        if let Some(d) = d.drafts.iter_mut().find(|d| d.id == id) {
                                            d.used = used.is_none().then(now_ms);
                                        }
                                    })
                                });
                            })),
                    ),
            )
            .into_any_element()
    }

    fn job_rows(&self, bot: &Bot, seen: &Seen, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let jobs = &seen.desk.jobs;
        let mut out = vec![section(t!("bot-jobs", count = jobs.len()), cx)];
        if jobs.is_empty() {
            out.push(caption(t!("bot-jobs-none", bot = &bot.name), cx));
        }
        for (i, j) in jobs.iter().rev().enumerate() {
            out.push(self.job_card(bot, i, j, cx));
        }
        out
    }

    fn job_card(&self, bot: &Bot, i: usize, j: &Job, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let line = [&j.employer, &j.place, &j.pay]
            .into_iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" · ");
        let (apply, gone) = (
            (bot.id.clone(), j.id.clone()),
            (bot.id.clone(), j.id.clone()),
        );
        let (link, applied) = (j.link.clone(), j.applied);
        self.card(("bot-job", i), cx)
            .child(
                h_flex()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(div().text_size(px(text::BODY)).child(j.title.clone()))
                            .child(
                                div()
                                    .text_size(px(text::LABEL))
                                    .text_color(theme.muted_foreground)
                                    .child(line),
                            )
                            // Where the button goes, all of it: the bot found it, not Trek.
                            .child(
                                div()
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(match applied {
                                        Some(at) => t!(
                                            "bot-job-applied",
                                            site = desk::page::shown(&j.link),
                                            when = super::clock(at)
                                        ),
                                        None => desk::page::shown(&j.link),
                                    }),
                            ),
                    )
                    .child(
                        ui::icon_button(
                            ("bot-job-remove", i),
                            crate::assets::Lucide::X,
                            t!("settings-remove"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = gone.1.clone();
                            this.desk_do(&gone.0, cx, move |b| {
                                store::change(b, |d| d.jobs.retain(|j| j.id != id))
                            });
                        })),
                    ),
            )
            .when(!j.why.is_empty(), |el| {
                el.child(div().text_size(px(text::LABEL)).child(j.why.clone()))
            })
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        Button::new(("bot-job-open", i))
                            .xsmall()
                            .outline()
                            .label(t!("bot-job-open"))
                            .on_click(move |_, _, cx| open_page(&link, cx)),
                    )
                    .child(
                        Button::new(("bot-job-applied", i))
                            .xsmall()
                            .ghost()
                            .label(if applied.is_some() {
                                t!("bot-job-unmark")
                            } else {
                                t!("bot-job-mark")
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let id = apply.1.clone();
                                this.desk_do(&apply.0, cx, move |b| {
                                    store::change(b, |d| {
                                        if let Some(j) = d.jobs.iter_mut().find(|j| j.id == id) {
                                            j.applied = applied.is_none().then(now_ms);
                                        }
                                    })
                                });
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// Open the file at `path` in the owner's editor, as [`open_page`] does a page.
fn open_file(path: &Path, cx: &mut App) {
    if !cfg!(feature = "shots") {
        cx.open_with_system(path);
    }
}

/// Open `address` in the owner's browser. A capture build leaves the computer it runs on alone.
fn open_page(address: &str, cx: &mut App) {
    if !cfg!(feature = "shots") {
        cx.open_url(address);
    }
}

#[cfg(test)]
mod tests {
    // By name: all of `super` brings in gpui's own `test`.
    use super::{cv_in, preview, words};

    #[test]
    fn a_cv_is_text_and_a_long_draft_is_shown_by_its_start() {
        let dir = std::env::temp_dir().join(format!("trek-cv-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let (md, pdf) = (dir.join("cv.md"), dir.join("cv.pdf"));
        std::fs::write(&md, "# Robin Vale").unwrap();
        std::fs::write(&pdf, "%PDF").unwrap();
        assert_eq!(cv_in(&md).as_deref(), Ok("# Robin Vale"));
        assert!(cv_in(&pdf).unwrap_err().contains("Paste"));
        std::fs::remove_dir_all(dir).unwrap();

        assert_eq!(words("one"), "1 word");
        assert_eq!(preview("short"), "short");
        assert!(preview(&"é ".repeat(600)).ends_with('…'));
    }
}
