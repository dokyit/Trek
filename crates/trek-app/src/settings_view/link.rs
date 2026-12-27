//! Settings › Connections › Payments › Link (`trek_core::payments`): the row, and the sheet that
//! downloads Stripe's `link-cli` (only when the user presses Connect), signs in with Link's device
//! phrase, and sets Trek's spending limits.
//!
//! The row shows only in the US and Canada, where Link's agent payments are (the owner's decision
//! 6), or when a Link session is already kept. Trek has no card form: cards are added in Link's own
//! wallet, which the sheet opens.

use super::connections::Tone;
use super::{Probe, SettingsView};
use crate::scale::text;
use crate::workspace::Workspace;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, WindowExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use trek_core::payments::link::{self, Session};
use trek_core::payments::{self, limits, region};
use trek_core::permission_rules::{PermissionRule, RuleAction, RuleKind};

/// The ask rules Trek adds while Link is connected (decision 4), so an agent that runs the CLI
/// on its own still meets a card.
pub const ASK_RULES: [&str; 4] = [
    "link-cli spend-request*",
    "link-cli mpp*",
    "link-cli --mcp*",
    "link-cli serve*",
];

pub(crate) const HOW_IT_WORKS: &str = "Trek runs Stripe's link-cli itself; agents never get it, your sign-in or a card number. Each purchase shows you Link's own merchant and amount on the thread's card, checks Trek's limits, and needs your OK there, then in the Link app. The one-time card goes straight from Link into the checkout in Trek's Browser. Trek never asks for card details: you add cards in Link's own wallet.";

/// What the row reads off the main thread.
#[derive(Debug, Clone)]
pub(crate) struct LinkProbe {
    pub installed: bool,
    pub session: Session,
    pub account: Option<link::Account>,
    pub methods: Option<Vec<link::Method>>,
    /// Link signed Trek out (a refresh was refused).
    pub signed_out: bool,
    /// What Trek approved today and in 30 days, in its limits' currency.
    pub spent: (i64, i64),
}

impl LinkProbe {
    /// `set`: the limits in settings, which are checked here for what the page shows of them.
    fn read(set: Option<limits::Limits>) -> Self {
        let currency =
            limits::verified(set.as_ref()).map_or(home_currency().to_string(), |l| l.currency);
        let installed = link::installed();
        let mut session = link::session();
        let (mut account, mut methods, mut signed_out) = (None, None, false);
        if installed && session == Session::Kept {
            match link::account() {
                Ok(a) => account = Some(a),
                Err(e) if e.signed_out() => signed_out = true,
                Err(_) => {}
            }
            if !signed_out {
                methods = link::methods().ok();
            }
            session = link::session();
        }
        // Trek's own record, as purchases are counted; the audit log's lines if it can't be read.
        let spent = limits::spent_now(&currency).unwrap_or_else(|_| {
            let now = chrono::Utc::now().timestamp_millis();
            let (events, _) = trek_core::secrets::audit::since(now - 30 * 86_400_000);
            limits::spent(&events, &currency, now)
        });
        LinkProbe {
            installed,
            session,
            account,
            methods,
            signed_out,
            spent,
        }
    }
}

/// A sign-in under way.
pub(crate) struct SignIn {
    pub phrase: Option<link::Phrase>,
    pub cancel: Arc<AtomicBool>,
}

#[derive(Default)]
pub(crate) struct LinkRow {
    pub(super) probe: Probe<LinkProbe>,
    /// The download's progress line, while it runs.
    pub(crate) installing: Option<String>,
    pub(crate) sign_in: Option<SignIn>,
    pub(crate) error: Option<String>,
}

/// Whether the row shows: US or Canada, or a session already kept; and only where the Browser
/// can fill a checkout (macOS; the parity ledger's `link-payments` row), so it never offers what
/// agents then can't use.
pub(crate) fn shown() -> bool {
    (cfg!(target_os = "macos") || trek_core::paths::isolated())
        && (region::link_offered() || link::session_seen().is_some_and(|s| s != Session::None))
}

/// The currency Trek's limits are set in here.
pub(crate) fn home_currency() -> &'static str {
    if region::code().as_deref() == Some("CA") {
        "CAD"
    } else {
        "USD"
    }
}

/// The row's status line and what to do next (its words, for the button).
pub(crate) fn status(
    probe: Option<&LinkProbe>,
    row: &LinkRow,
    limits: Option<&limits::Limits>,
) -> (Tone, String, Option<String>, Next) {
    if let Some(line) = &row.installing {
        return (Tone::Quiet, line.clone(), None, Next::Busy);
    }
    if row.sign_in.is_some() {
        return (
            Tone::NeedsYou,
            "Waiting for you in Link".into(),
            None,
            Next::SignIn,
        );
    }
    let Some(p) = probe else {
        return (Tone::Quiet, "Checking…".into(), None, Next::Busy);
    };
    if !p.installed {
        return (
            Tone::Quiet,
            "Not installed".into(),
            Some(format!(
                "Connect downloads Stripe's link-cli ({})",
                link::download_size()
            )),
            Next::Connect,
        );
    }
    match p.session {
        Session::Locked => {
            return (
                Tone::NeedsYou,
                "Locked".into(),
                Some("Another build of Trek signed in to Link".into()),
                Next::SignIn,
            );
        }
        Session::None if p.signed_out => {
            return (
                Tone::NeedsYou,
                "Signed out by Link".into(),
                None,
                Next::SignIn,
            );
        }
        Session::None => return (Tone::Quiet, "Not signed in".into(), None, Next::SignIn),
        Session::Kept => {}
    }
    let email = p.account.as_ref().and_then(|a| a.email.clone());
    let connected = match &email {
        Some(e) => format!("Connected · {e}"),
        None => "Connected".into(),
    };
    if let Some(url) = p.account.as_ref().and_then(|a| a.verify_url.clone()) {
        return (
            Tone::NeedsYou,
            "Link needs you to verify".into(),
            email,
            Next::Open(url),
        );
    }
    if p.methods.as_ref().is_some_and(Vec::is_empty) {
        return (
            Tone::NeedsYou,
            "No card in Link".into(),
            Some("Add one in Link's wallet; Trek has no card form".into()),
            Next::Open(link::WALLET_URL.into()),
        );
    }
    let Some(l) = limits else {
        return (
            Tone::NeedsYou,
            format!("{connected} · Set limits first"),
            None,
            Next::Limits,
        );
    };
    let m = |n| payments::money(n, &l.currency);
    let mut detail = vec![format!("Trek: {} of {} today", m(p.spent.0), m(l.per_day))];
    if let Some(a) = &p.account
        && let Some(limit) = a.daily.limit
    {
        detail.push(format!(
            "Link: {} of {} today",
            payments::money(a.daily.used.unwrap_or(0), "usd"),
            payments::money(limit, "usd")
        ));
    }
    (
        Tone::Good,
        connected,
        Some(detail.join(" · ")),
        Next::Limits,
    )
}

/// The row's next step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Next {
    Busy,
    Connect,
    SignIn,
    Limits,
    Open(String),
}

impl SettingsView {
    /// Read where Link stands, unless that's fresh or being read.
    pub(super) fn probe_link(&mut self, cx: &mut Context<Self>) {
        let p = &mut self.link.probe;
        if p.fresh || p.task.is_some() {
            return;
        }
        let set = (self.workspace.read(cx).settings.payments)
            .link_limits
            .clone();
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn_blocking(move || {
            let _ = tx.send_blocking(LinkProbe::read(set));
        });
        p.task = Some(cx.spawn(async move |this, cx| {
            let Ok(probe) = rx.recv().await else { return };
            let _ = this.update(cx, |this, cx| {
                let p = &mut this.link.probe;
                p.value = Some(probe);
                p.fresh = true;
                p.task = None;
                cx.notify();
            });
        }));
    }

    fn link_reprobe(&mut self, cx: &mut Context<Self>) {
        self.link.probe.invalidate();
        self.probe_link(cx);
        cx.notify();
    }

    /// Download link-cli, then start the sign-in.
    pub(crate) fn link_connect(&mut self, cx: &mut Context<Self>) {
        if self.link.installing.is_some() {
            return;
        }
        if link::installed() {
            return self.link_sign_in(cx);
        }
        self.link.error = None;
        self.link.installing = Some("Downloading Link…".into());
        let (tx, rx) = async_channel::unbounded::<Result<Option<String>, String>>();
        trek_core::runtime().spawn(async move {
            let progress_tx = tx.clone();
            let done = link::install(&move |p| {
                let _ = progress_tx.try_send(Ok(Some(p.label())));
            })
            .await;
            let _ = tx.try_send(done.map(|()| None));
        });
        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                let finished = !matches!(msg, Ok(Some(_)));
                let _ = this.update(cx, |this, cx| {
                    match msg {
                        Ok(Some(line)) => this.link.installing = Some(line),
                        Ok(None) => {
                            this.link.installing = None;
                            this.link_reprobe(cx);
                            this.link_sign_in(cx);
                        }
                        Err(e) => {
                            this.link.installing = None;
                            this.link.error = Some(e);
                        }
                    }
                    cx.notify();
                });
                if finished {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    /// Sign in with Link's device flow: the phrase shows on the sheet until the user approves it
    /// in the Link app.
    pub(crate) fn link_sign_in(&mut self, cx: &mut Context<Self>) {
        if self.link.sign_in.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.link.error = None;
        self.link.sign_in = Some(SignIn {
            phrase: None,
            cancel: cancel.clone(),
        });
        let (tx, rx) = async_channel::unbounded::<Result<Option<link::Phrase>, String>>();
        trek_core::runtime().spawn_blocking(move || {
            if link::session() == Session::Locked {
                link::forget_session();
            }
            let shown_tx = tx.clone();
            let done = link::sign_in(&cancel, &mut |p| {
                let _ = shown_tx.try_send(Ok(Some(p)));
            });
            let _ = tx.try_send(done.map(|()| None).map_err(|e| e.message));
        });
        cx.spawn(async move |this, cx| {
            while let Ok(msg) = rx.recv().await {
                let finished = !matches!(msg, Ok(Some(_)));
                let _ = this.update(cx, |this, cx| {
                    match msg {
                        Ok(Some(p)) => {
                            if let Some(s) = this.link.sign_in.as_mut() {
                                s.phrase = Some(p);
                            }
                        }
                        Ok(None) => {
                            this.link.sign_in = None;
                            this.workspace.update(cx, |ws, cx| link_connected(ws, cx));
                            this.link_reprobe(cx);
                        }
                        Err(e) => {
                            let cancelled = this
                                .link
                                .sign_in
                                .as_ref()
                                .is_some_and(|s| s.cancel.load(Ordering::Relaxed));
                            this.link.sign_in = None;
                            if !cancelled {
                                this.link.error = Some(e);
                            }
                            this.link_reprobe(cx);
                        }
                    }
                    cx.notify();
                });
                if finished {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn link_cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &self.link.sign_in {
            s.cancel.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// Sign out at Link, forget the session, and take away Trek's ask rules.
    pub(crate) fn link_disconnect(&mut self, cx: &mut Context<Self>) {
        self.workspace.update(cx, |ws, cx| {
            let added = std::mem::take(&mut ws.settings.payments.link_rules);
            ws.settings.permissions.rules.retain(|r| {
                !(r.kind == RuleKind::Command
                    && r.action == RuleAction::Ask
                    && added.contains(&r.pattern))
            });
            ws.settings.payments.link = false;
            ws.save_settings(cx);
        });
        let (tx, rx) = async_channel::bounded(1);
        trek_core::runtime().spawn_blocking(move || {
            link::sign_out();
            let _ = tx.send_blocking(());
        });
        cx.spawn(async move |this, cx| {
            let _ = rx.recv().await;
            let _ = this.update(cx, |this, cx| this.link_reprobe(cx));
        })
        .detach();
    }

    /// The Payments section: Link where it's offered, and Shop.
    pub(super) fn payments_section(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![];
        let mut note = "You pay on the shop's own page: agents can't buy anything.".to_string();
        // Where Link isn't offered, whether Trek is signed in to it decides: asked once, off the
        // window's thread.
        if !shown() && link::session_seen().is_none() {
            self.probe_link(cx);
        }
        if shown() {
            rows.push(self.link_row(cx));
            note = format!(
                "Every purchase needs your yes, with {}. Trek never keeps card details.",
                crate::presence::method()
            );
        }
        rows.push(self.shop_row(cx));
        vec![
            self.section(None, "Payments", &note, cx),
            crate::ui::group(rows, cx),
        ]
    }

    fn link_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        self.probe_link(cx);
        let ws = self.workspace.read(cx);
        let limits = ws.link_limits();
        let on = ws.settings.payments.link;
        let probe = self.link.probe.value.clone();
        let (tone, words, detail, next) = status(probe.as_ref(), &self.link, limits.as_ref());
        let ready = probe
            .as_ref()
            .is_some_and(|p| p.installed && p.session == Session::Kept);
        let controls = h_flex()
            .gap_2()
            .child(match &next {
                Next::Connect => Button::new("link-connect")
                    .small()
                    .outline()
                    .icon(crate::assets::Lucide::Download)
                    .label(format!("Connect · {}", link::download_size()))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.link_connect(cx);
                        this.open_link_sheet(window, cx);
                    }))
                    .into_any_element(),
                Next::SignIn => Button::new("link-sign-in")
                    .small()
                    .outline()
                    .label(if self.link.sign_in.is_some() {
                        "Show phrase"
                    } else {
                        "Sign in…"
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.link_sign_in(cx);
                        this.open_link_sheet(window, cx);
                    }))
                    .into_any_element(),
                Next::Open(url) => {
                    let url = url.clone();
                    Button::new("link-open")
                        .small()
                        .outline()
                        .label(if url == link::WALLET_URL {
                            "Open Link wallet"
                        } else {
                            "Open Link"
                        })
                        .on_click(move |_, _, cx| cx.open_url(&url))
                        .into_any_element()
                }
                Next::Limits | Next::Busy => Button::new("link-details")
                    .small()
                    .ghost()
                    .label(if limits.is_some() {
                        "Limits…"
                    } else {
                        "Set limits…"
                    })
                    .disabled(next == Next::Busy)
                    .on_click(cx.listener(|this, _, window, cx| this.open_link_sheet(window, cx)))
                    .into_any_element(),
            })
            .when(ready, |el| {
                el.child(
                    Button::new("link-activity")
                        .small()
                        .ghost()
                        .label("Activity")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_secrets_activity(window, cx)
                        })),
                )
                .child(div().pl_1().child(self.switch(
                    "link-switch",
                    on,
                    |s, v| s.payments.link = v,
                )))
            });
        Self::integration(
            Self::picture_mark("integrations/stripe.svg", cx),
            "Link",
            "Agents pay with your Link wallet, within limits you set.",
            Self::status_line("link-status", tone, words, detail, cx),
            controls,
            cx,
        )
    }

    /// The sheet: download, sign in, limits.
    pub(crate) fn open_link_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity();
        let workspace = self.workspace.clone();
        let sheet = cx.new(|cx| LinkSheet::new(view.clone(), workspace, window, cx));
        window.open_dialog(cx, move |dialog, _, cx| {
            let signed_in = link::session_seen() == Some(Session::Kept);
            let view = view.clone();
            let mut footer = gpui_kit::component::dialog::DialogFooter::new()
                .gap_2()
                .child(
                    Button::new("link-sheet-docs")
                        .small()
                        .ghost()
                        .label("Link's docs")
                        .on_click(|_, _, cx| {
                            cx.open_url("https://docs.stripe.com/agentic-commerce/link-cli")
                        }),
                );
            if signed_in {
                footer = footer.child(
                    Button::new("link-disconnect")
                        .small()
                        .ghost()
                        .label("Disconnect")
                        .on_click(move |_, window, cx| {
                            view.update(cx, |s, cx| s.link_disconnect(cx));
                            window.close_dialog(cx);
                        }),
                );
            }
            let _ = cx;
            dialog
                .title("Connect Link")
                .w(px(600.))
                .child(sheet.clone())
                .footer(
                    footer.child(
                        Button::new("link-sheet-done")
                            .small()
                            .primary()
                            .label("Done")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    ),
                )
        });
    }
}

/// After a sign-in: agents get Link, and Trek's ask rules for its CLI go in (visible and
/// removable in Settings › Permissions).
fn link_connected(ws: &mut Workspace, cx: &mut Context<Workspace>) {
    ws.settings.payments.link = true;
    for pattern in ASK_RULES {
        let there = ws
            .settings
            .permissions
            .rules
            .iter()
            .any(|r| r.kind == RuleKind::Command && r.pattern == pattern);
        if !there {
            ws.settings.permissions.rules.push(PermissionRule::new(
                RuleKind::Command,
                pattern,
                RuleAction::Ask,
            ));
            ws.settings.payments.link_rules.push(pattern.to_string());
        }
    }
    ws.save_settings(cx);
}

/// An amount the user typed ("25", "25.50", "$1,000") in minor units.
pub(crate) fn parse_amount(s: &str) -> Option<i64> {
    let s: String = s
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let (whole, frac) = s.split_once('.').unwrap_or((&s, ""));
    if whole.is_empty() && frac.is_empty() || frac.len() > 2 || frac.contains('.') {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let frac: i64 = format!("{frac:0<2}").parse().ok()?;
    whole.checked_mul(100)?.checked_add(frac).filter(|n| *n > 0)
}

pub(crate) struct LinkSheet {
    settings: Entity<SettingsView>,
    workspace: Entity<Workspace>,
    per_purchase: Entity<InputState>,
    per_day: Entity<InputState>,
    per_month: Entity<InputState>,
    saving: bool,
    saved: bool,
    _subs: Vec<Subscription>,
}

impl LinkSheet {
    fn new(
        settings: Entity<SettingsView>,
        workspace: Entity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let have = workspace.read(cx).link_limits();
        let input =
            |hint: &str, value: Option<i64>, window: &mut Window, cx: &mut Context<Self>| {
                let hint = hint.to_string();
                cx.new(|cx| {
                    let mut s = InputState::new(window, cx).placeholder(hint);
                    if let Some(v) = value {
                        s.set_value(format!("{}.{:02}", v / 100, v % 100), window, cx);
                    }
                    s
                })
            };
        let per_purchase = input(
            "A purchase, like 50",
            have.as_ref().map(|l| l.per_purchase),
            window,
            cx,
        );
        let per_day = input(
            "A day, like 100",
            have.as_ref().map(|l| l.per_day),
            window,
            cx,
        );
        let per_month = input(
            "30 days, like 300",
            have.as_ref().map(|l| l.per_30_days),
            window,
            cx,
        );
        let subs = vec![
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
            cx.subscribe(&per_purchase, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&per_day, |_, _, _: &InputEvent, cx| cx.notify()),
            cx.subscribe(&per_month, |_, _, _: &InputEvent, cx| cx.notify()),
        ];
        LinkSheet {
            settings,
            workspace,
            per_purchase,
            per_day,
            per_month,
            saving: false,
            saved: false,
            _subs: subs,
        }
    }

    fn save_limits(&mut self, cx: &mut Context<Self>) {
        let read = |i: &Entity<InputState>| parse_amount(&i.read(cx).value());
        let (a, b, c) = (
            read(&self.per_purchase),
            read(&self.per_day),
            read(&self.per_month),
        );
        let (Some(a), Some(b), Some(c)) = (a, b, c) else {
            return self.limits_made(Err("Type an amount for each limit.".into()), cx);
        };
        if std::mem::replace(&mut self.saving, true) {
            return;
        }
        // Their seal and when they were made go in the Keychain, which can take seconds.
        let made = cx.background_spawn(async move { limits::make(home_currency(), a, b, c) });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.limits_made(made, cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn limits_made(&mut self, made: Result<limits::Limits, String>, cx: &mut Context<Self>) {
        match made {
            Ok(l) => {
                self.workspace.update(cx, |ws, cx| {
                    ws.settings.payments.link_limits = Some(l);
                    ws.save_settings(cx);
                });
                self.saved = true;
                self.settings.update(cx, |s, cx| {
                    s.link.error = None;
                    s.link_reprobe(cx);
                });
            }
            Err(e) => self.settings.update(cx, |s, cx| {
                s.link.error = Some(e);
                cx.notify();
            }),
        }
        cx.notify();
    }

    fn step(n: &str, title: &str, done: bool, body: AnyElement, cx: &App) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        h_flex()
            .items_start()
            .gap_3()
            .child(
                div()
                    .size(px(22.))
                    .flex_none()
                    .rounded_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(text::META))
                    .text_color(muted)
                    .child(if done {
                        "✓".to_string()
                    } else {
                        n.to_string()
                    }),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(text::BODY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title.to_string()),
                    )
                    .child(body),
            )
            .into_any_element()
    }
}

impl Render for LinkSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.settings.read(cx);
        let probe = settings.link.probe.value.clone();
        let installing = settings.link.installing.clone();
        let phrase = settings.link.sign_in.as_ref().map(|s| s.phrase.clone());
        let error = settings.link.error.clone();
        let limits = self.workspace.read(cx).link_limits();
        let (tone, words, detail, _) = status(probe.as_ref(), &settings.link, limits.as_ref());
        let muted = cx.theme().muted_foreground;
        let installed = probe.as_ref().is_some_and(|p| p.installed);
        let signed_in = probe.as_ref().is_some_and(|p| p.session == Session::Kept);
        let small = |s: &str| {
            div()
                .text_size(px(text::LABEL))
                .line_height(relative(1.5))
                .text_color(muted)
                .child(s.to_string())
                .into_any_element()
        };
        #[cfg(any(test, feature = "test-support"))]
        super::shown::text(HOW_IT_WORKS);
        let download = match (&installing, installed) {
            (Some(line), _) => small(line),
            (None, true) => small(&format!("link-cli {} is installed, checked against its SHA-256.", link::VERSION)),
            (None, false) => v_flex()
                .gap_2()
                .child(small(&format!(
                    "Stripe's link-cli {}, checked against the SHA-256 Trek pins. Nothing is downloaded until you press it.",
                    link::VERSION
                )))
                .child(
                    Button::new("link-sheet-download")
                        .small()
                        .outline()
                        .icon(crate::assets::Lucide::Download)
                        .label(format!("Download · {}", link::download_size()))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.update(cx, |s, cx| s.link_connect(cx))
                        })),
                )
                .into_any_element(),
        };
        let sign_in = match (&phrase, signed_in) {
            (Some(Some(p)), _) => {
                let url = p.url.clone();
                v_flex()
                    .gap_2()
                    .child(small(
                        "Open Link, check the phrase matches, and approve Trek.",
                    ))
                    .child(
                        div()
                            .id("link-phrase")
                            .test_support()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .bg(cx.theme().muted)
                            .font_family(cx.theme().mono_font_family.clone())
                            .text_size(px(text::HEADING))
                            .child(p.phrase.clone()),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new("link-open-approve")
                                    .small()
                                    .primary()
                                    .label("Open Link")
                                    .on_click(move |_, _, cx| cx.open_url(&url)),
                            )
                            .child(
                                Button::new("link-cancel-sign-in")
                                    .small()
                                    .ghost()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.settings.update(cx, |s, cx| s.link_cancel_sign_in(cx))
                                    })),
                            ),
                    )
                    .into_any_element()
            }
            (Some(None), _) => small("Asking Link for a phrase…"),
            (None, true) => small(&match probe
                .as_ref()
                .and_then(|p| p.account.as_ref())
                .and_then(|a| a.email.clone())
            {
                Some(e) => format!(
                    "Signed in as {e}. Trek keeps the sign-in in {} and writes it out only while one Link call runs.",
                    crate::words::words().your_credential_store
                ),
                None => format!(
                    "Signed in. Trek keeps the sign-in in {} and writes it out only while one Link call runs.",
                    crate::words::words().your_credential_store
                ),
            }),
            (None, false) => v_flex()
                .gap_2()
                .child(small(
                    "Link shows Trek by name in its app when you approve the phrase.",
                ))
                .child(
                    Button::new("link-sheet-sign-in")
                        .small()
                        .outline()
                        .label("Sign in…")
                        .disabled(!installed)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.update(cx, |s, cx| s.link_sign_in(cx))
                        })),
                )
                .into_any_element(),
        };
        let field = |id: &'static str, label: &str, input: &Entity<InputState>| {
            v_flex()
                .gap_1()
                .flex_1()
                .child(
                    div()
                        .text_size(px(text::META))
                        .text_color(muted)
                        .child(label.to_string()),
                )
                .child(Input::new(input).id(id).small())
        };
        let limits_body = v_flex()
            .gap_2()
            .child(small(&format!(
                "In {}. Checked before Link is asked; no purchase can be made until they're set, and only you can raise them, here.",
                home_currency()
            )))
            .child(
                h_flex()
                    .gap_2()
                    .child(field("link-limit-purchase", "Each purchase", &self.per_purchase))
                    .child(field("link-limit-day", "Each day", &self.per_day))
                    .child(field("link-limit-month", "Each 30 days", &self.per_month)),
            )
            .child(
                h_flex().gap_2().child(
                    Button::new("link-save-limits")
                        .small()
                        .outline()
                        .label(match (self.saving, self.saved) {
                            (true, _) => "Saving…",
                            (_, true) => "Saved",
                            _ => "Save limits",
                        })
                        .disabled(self.saving)
                        .on_click(cx.listener(|this, _, _, cx| this.save_limits(cx))),
                ),
            )
            .into_any_element();
        let room = (window.viewport_size().height - px(220.)).max(px(240.));
        v_flex()
            .id("link-sheet")
            .test_support()
            .max_h(room)
            .overflow_y_scroll()
            .gap_4()
            .child(SettingsView::status_line(
                "link-sheet-status",
                tone,
                words,
                detail,
                cx,
            ))
            .child(Self::step(
                "1",
                "Download Link's CLI",
                installed,
                download,
                cx,
            ))
            .child(Self::step("2", "Sign in to Link", signed_in, sign_in, cx))
            .child(Self::step(
                "3",
                "Set Trek's spending limits",
                limits.is_some(),
                limits_body,
                cx,
            ))
            .when_some(error, |el, e| {
                el.child(
                    div()
                        .id("link-sheet-error")
                        .test_support()
                        .text_size(px(text::LABEL))
                        .text_color(crate::palette::red(cx))
                        .child(e),
                )
            })
            .child(small(HOW_IT_WORKS))
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: the gpui glob import brings its own `test` attribute.
    use super::{LinkProbe, LinkRow, Next, Tone, parse_amount, status};
    use trek_core::payments::limits;
    use trek_core::payments::link::{self, Session};

    #[test]
    fn amounts_are_typed_in_dollars() {
        assert_eq!(parse_amount("25"), Some(2500));
        assert_eq!(parse_amount("$1,000.5"), Some(100_050));
        assert_eq!(parse_amount("0.99"), Some(99));
        assert_eq!(parse_amount("1.999"), None);
        assert_eq!(parse_amount(""), None);
        assert_eq!(parse_amount("0"), None);
    }

    fn probe(installed: bool, session: Session) -> LinkProbe {
        LinkProbe {
            installed,
            session,
            account: Some(link::Account {
                email: Some("pat@example.com".into()),
                ..Default::default()
            }),
            methods: Some(vec![link::Method {
                id: "pm_1".into(),
                brand: "visa".into(),
                last4: "4242".into(),
                default: true,
            }]),
            signed_out: false,
            spent: (1000, 2000),
        }
    }

    #[test]
    fn the_row_says_where_link_stands_and_what_to_do_next() {
        let row = LinkRow::default();
        let (_, w, _, n) = status(Some(&probe(false, Session::None)), &row, None);
        assert_eq!((w.as_str(), n), ("Not installed", Next::Connect));
        let (_, w, _, n) = status(Some(&probe(true, Session::None)), &row, None);
        assert_eq!((w.as_str(), n), ("Not signed in", Next::SignIn));
        let (t, w, _, n) = status(Some(&probe(true, Session::Kept)), &row, None);
        assert_eq!(w, "Connected · pat@example.com · Set limits first");
        assert_eq!((t, n), (Tone::NeedsYou, Next::Limits));
        let l = limits::make_with(Some(&[2; 32]), "USD", 5000, 10000, 30000).unwrap();
        let (t, w, d, _) = status(Some(&probe(true, Session::Kept)), &row, Some(&l));
        assert_eq!((t, w.as_str()), (Tone::Good, "Connected · pat@example.com"));
        assert_eq!(d.as_deref(), Some("Trek: $10.00 of $100.00 today"));
        let mut empty = probe(true, Session::Kept);
        empty.methods = Some(vec![]);
        let (_, w, _, n) = status(Some(&empty), &row, Some(&l));
        assert_eq!(
            (w.as_str(), n),
            ("No card in Link", Next::Open(link::WALLET_URL.into()))
        );
        let (_, w, _, _) = status(Some(&probe(true, Session::Locked)), &row, None);
        assert_eq!(w, "Locked");
    }
}
