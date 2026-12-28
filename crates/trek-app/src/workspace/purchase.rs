//! Link, the workspace's part (`trek_core::payments`): sessions get `trek-mcp remote trek-link`,
//! whose `tools/list` and `tools/call` come here over Trek's local channel. Trek runs `link-cli`
//! itself behind these tools; no agent ever gets the CLI, its sign-in, or a card number.
//!
//! - `link_status`, `purchase_status`: reads, free.
//! - `purchase_request`: Trek checks its own limits, creates the spend request at Link without
//!   asking Link's approval yet, reads it back, and shows the purchase card with what *Link*
//!   reports (merchant, its domain on its own line, amount and Link's ceiling, items, totals,
//!   the card it'll use). The card has Deny and "Approve with Touch ID" only: no "for this
//!   session", asked at every access level. After the user's yes the system checks their
//!   presence, and only then Trek asks Link, whose own approval in the Link app follows. Once
//!   approved, Trek fetches the credential into its own memory (the card's file deleted at
//!   once) and tells the agent the brand and last four.
//! - `browser_fill_payment`: Trek fills the card (or the Link Pay Token) into the checkout in its
//!   Browser, only on the approved merchant's page and its payment processors' frames
//!   (`panels::browser::payments`), then drops it.
//! - `purchase_cancel`: asks, then cancels at Link.
//!
//! Every step goes to the audit log, with the merchant, amount and Link's ids, never card data.

use super::{Item, Workspace};
use crate::ipc::{Call, Reply};
use gpui_kit::Context;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use trek_agents::{Decision, McpServer};
use trek_core::payments::link::{self, Ask, Credential, SpendRequest, Stage};
use trek_core::payments::{self, AuditPurchase, limits};
use trek_core::secrets::audit;
use trek_i18n::{Said, said, t};
use zeroize::Zeroizing;

/// A purchase's card: asked every time, never for the session (the each-time, no-session prefix
/// the Browser's cards use), and drawn as a purchase (`is_card`).
pub(super) const PREFIX: &str = "trek-browser-ask-each-time-no-session-purchase-";

/// Whether approval `request_id` is a purchase's card.
pub fn is_card(request_id: &str) -> bool {
    request_id.starts_with(PREFIX)
}

/// How long the card waits for the user.
const ASK_WAIT: Duration = Duration::from_secs(15 * 60);
/// How long one tool call waits on Link's approval before saying "still waiting".
const LINK_WAIT: Duration = Duration::from_secs(4 * 60);
/// How often Trek reads the request while it waits.
const POLL: Duration = Duration::from_secs(4);
/// How long an approved credential stays in Trek's memory.
const CREDENTIAL_KEPT: Duration = Duration::from_secs(30 * 60);
/// How long an agent may wait on one call: the card, the presence check, then Link.
const TOOL_TIMEOUT_SECS: u64 = 25 * 60;

/// The session's server: `trek-mcp remote trek-link`, with the session's channel and never
/// anything of Link's.
pub(super) fn server(trek_mcp: &str, env: Vec<(String, String)>) -> McpServer {
    McpServer {
        tool_timeout_secs: Some(TOOL_TIMEOUT_SECS),
        ..McpServer::stdio(
            link::SERVER,
            trek_mcp,
            vec!["remote".into(), link::SERVER.to_string()],
            env,
        )
    }
}

/// The tools agents get.
pub fn tools() -> Value {
    json!({ "tools": [
        {
            "name": "link_status",
            "description": "Whether Trek is connected to the user's Link wallet, Trek's and Link's spending limits with what's used, and the payment methods (brand and last four only).",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "purchase_request",
            "description": "Ask to pay a merchant with the user's Link wallet. Trek checks its limits, shows the user a card with what Link reports, and the user approves with their presence and then in the Link app. Waits a few minutes for that; you get the purchase id and, once approved, the card's brand and last four. You never see card details: fill the checkout with browser_fill_payment.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "merchant_name": { "type": "string" },
                    "merchant_url": { "type": "string", "description": "The checkout page's https address, open in Trek's Browser." },
                    "amount": { "type": "integer", "description": "The total, in minor units (cents)." },
                    "currency": { "type": "string", "description": "Three letters, e.g. usd." },
                    "line_items": { "type": "array", "items": { "type": "object", "properties": {
                        "name": { "type": "string" }, "unit_amount": { "type": "integer" }, "quantity": { "type": "integer" } }, "required": ["name"] } },
                    "totals": { "type": "array", "items": { "type": "object", "properties": {
                        "type": { "type": "string", "enum": ["subtotal", "tax", "total", "shipping", "discount", "fee", "tip", "fulfillment"] },
                        "display_text": { "type": "string" }, "amount": { "type": "integer" } }, "required": ["type", "amount"] } },
                    "credential": { "type": "string", "enum": ["card", "link_pay_token"], "description": "card (default) for card fields; link_pay_token for a Stripe checkout that offers Link." },
                    "merchant_account_id": { "type": "string", "description": "For link_pay_token: the page's data-stripe-merchant-account." },
                    "why": { "type": "string", "description": "What it's for, for the user." }
                },
                "required": ["merchant_name", "merchant_url", "amount", "currency", "why"],
                "additionalProperties": false
            }
        },
        {
            "name": "purchase_status",
            "description": "Where a purchase stands (Trek's and Link's), waiting up to wait_seconds for it to move on.",
            "inputSchema": { "type": "object", "properties": {
                "purchase": { "type": "string" },
                "wait_seconds": { "type": "integer", "minimum": 0, "maximum": 240 } },
                "required": ["purchase"], "additionalProperties": false }
        },
        {
            "name": "browser_fill_payment",
            "description": "Fill an approved purchase's card (or Link Pay Token) into the checkout open in Trek's Browser: only on the merchant's own page and its payment processor's card fields. Give the refs of fields in the page itself if any (from browser_snapshot); fields inside the processor's frame are found by Trek. Then submit the order yourself.",
            "inputSchema": { "type": "object", "properties": {
                "purchase": { "type": "string" },
                "fields": { "type": "object", "properties": {
                    "number": { "type": "string" }, "exp": { "type": "string" }, "cvc": { "type": "string" },
                    "name": { "type": "string" }, "postal": { "type": "string" } }, "additionalProperties": false } },
                "required": ["purchase"], "additionalProperties": false }
        },
        {
            "name": "purchase_cancel",
            "description": "Cancel a purchase at Link (asks the user first). Its card stops working.",
            "inputSchema": { "type": "object", "properties": { "purchase": { "type": "string" } },
                "required": ["purchase"], "additionalProperties": false }
        }
    ]})
}

/// How a tool is treated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Read,
    Purchase,
    Fill,
    /// A write that asks each time.
    Ask,
    Unknown,
}

pub fn classify(tool: &str) -> Class {
    match tool {
        "link_status" | "purchase_status" => Class::Read,
        "purchase_request" => Class::Purchase,
        "browser_fill_payment" => Class::Fill,
        "purchase_cancel" => Class::Ask,
        _ => Class::Unknown,
    }
}

/// Trek's own record of a purchase.
#[derive(Clone)]
struct Purchase {
    thread: String,
    title: String,
    project: String,
    agent: String,
    ask: Ask,
    request: SpendRequest,
    approved: Option<Instant>,
    card: Option<Arc<link::Card>>,
    token: Option<Arc<Zeroizing<String>>>,
    done: bool,
    /// Waiting on the user (its card, their presence): counted against Trek's limits until it's
    /// approved (then Trek's record counts it) or ends.
    held: bool,
}

impl Purchase {
    fn audit(&self, id: &str) -> AuditPurchase {
        AuditPurchase {
            id: id.to_string(),
            merchant: self.request_or_ask_merchant(),
            merchant_url: if self.request.merchant_url.is_empty() {
                self.ask.merchant_url.clone()
            } else {
                self.request.merchant_url.clone()
            },
            amount: if self.request.ceiling > 0 {
                self.request.ceiling
            } else {
                self.ask.amount
            },
            currency: if self.request.currency.is_empty() {
                self.ask.currency.to_ascii_uppercase()
            } else {
                self.request.currency.to_ascii_uppercase()
            },
            provider_request_id: self.request.id.clone(),
            card_brand: self
                .card
                .as_ref()
                .map(|c| c.brand.clone())
                .unwrap_or_else(|| self.request.card_brand.clone()),
            card_last4: self
                .card
                .as_ref()
                .map(|c| c.last4.clone())
                .unwrap_or_else(|| self.request.card_last4.clone()),
        }
    }

    fn request_or_ask_merchant(&self) -> String {
        if self.request.merchant_name.is_empty() {
            self.ask.merchant_name.clone()
        } else {
            self.request.merchant_name.clone()
        }
    }

    fn event(
        &self,
        id: &str,
        kind: audit::Kind,
        by: &str,
        detail: impl Into<String>,
    ) -> audit::Event {
        audit::Event {
            kind: Some(kind),
            thread: self.thread.clone(),
            thread_title: self.title.clone(),
            project: self.project.clone(),
            agent: self.agent.clone(),
            machine: crate::remote::computer_name(),
            mode: "purchase".into(),
            by: by.into(),
            detail: detail.into(),
            purchase: Some(self.audit(id)),
            ..Default::default()
        }
    }

    /// The credential, while it's fresh.
    fn credential_fresh(&self) -> bool {
        self.approved.is_some_and(|t| t.elapsed() < CREDENTIAL_KEPT)
            && (self.card.is_some() || self.token.is_some())
    }
}

/// Every purchase of this run, by Trek's id. Credentials live here, in memory alone.
static PURCHASES: LazyLock<Mutex<HashMap<String, Purchase>>> = LazyLock::new(Default::default);

fn get(id: &str) -> Option<Purchase> {
    PURCHASES.lock().unwrap().get(id).cloned()
}

fn put(id: &str, p: Purchase) {
    PURCHASES.lock().unwrap().insert(id.to_string(), p);
}

fn update(id: &str, f: impl FnOnce(&mut Purchase)) {
    if let Some(p) = PURCHASES.lock().unwrap().get_mut(id) {
        f(p);
    }
}

/// What purchases still waiting on the user would add in `currency`, but `except`: counted as
/// though approved, so several cards up at once can't pass Trek's limits together.
fn waiting(currency: &str, except: &str) -> i64 {
    PURCHASES
        .lock()
        .unwrap()
        .iter()
        .filter(|(id, p)| p.held && id.as_str() != except)
        .map(|(id, p)| p.audit(id))
        .filter(|a| a.currency.eq_ignore_ascii_case(currency))
        .map(|a| a.amount)
        .sum()
}

/// Whether a purchase of `amount` fits the limits the user `set`, as they stand now: their seal,
/// and what counts against them, which is what Trek approved, from its own record, and what's
/// `waiting` on the user in their currency. When it does: the limits and that, for the card. It
/// asks the Keychain, so off the main thread.
fn fits(
    set: Option<&limits::Limits>,
    amount: i64,
    currency: &str,
    waiting: impl FnOnce(&str) -> i64,
) -> Result<(Option<limits::Limits>, (i64, i64)), String> {
    let good = limits::verified(set);
    let spent = match &good {
        Some(l) => {
            let (day, month) = limits::spent_now(&l.currency)?;
            let more = waiting(&l.currency);
            (day + more, month + more)
        }
        None => (0, 0),
    };
    limits::check(good.as_ref(), amount, currency, spent).map(|_| (good, spent))
}

/// A change to Trek's record of what's spent, kept once this is done; one it couldn't keep is
/// noted.
async fn record(change: impl FnOnce(&mut limits::Ledger) + Send + 'static) {
    if let Ok(Err(e)) = off_main(move || limits::record(change)).recv().await {
        tracing::warn!("couldn't keep Trek's record of Link spending: {e}");
    }
}

const STOPPED: &str = "Trek stopped first.";

/// A purchase's hold on Trek's limits, let go when its task ends, however it ends.
struct Hold(String);

impl Drop for Hold {
    fn drop(&mut self) {
        update(&self.0, |p| p.held = false);
    }
}

/// `f` off the main thread: its answer comes on the channel.
fn off_main<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> async_channel::Receiver<T> {
    let (tx, rx) = async_channel::bounded(1);
    let here = trek_core::paths::here();
    trek_core::runtime().spawn_blocking(move || {
        let _ = tx.send_blocking(here.run(f));
    });
    rx
}

fn text(s: impl Into<String>) -> Result<Value, String> {
    Ok(json!({ "content": [{ "type": "text", "text": s.into() }] }))
}

/// What the card says: its title, and the lines under it. Everything here is Link's own
/// report, except the agent's reason, which is labelled as theirs.
pub fn card_text(
    request: &SpendRequest,
    why: &str,
    limits: Option<&limits::Limits>,
    spent: (i64, i64),
    account: Option<&link::Account>,
    method: Option<&link::Method>,
) -> (Said, Said) {
    let cur = request.currency.to_ascii_uppercase();
    let m = |n: i64| payments::money(n, &cur);
    let merchant = if request.merchant_name.is_empty() {
        said!("purchase-stripe-checkout")
    } else {
        Said::from(&request.merchant_name)
    };
    let title = said!(
        "purchase-title",
        amount = m(request.ceiling.max(request.amount)),
        merchant = &merchant
    );
    let mut lines = vec![said!("purchase-merchant", merchant = merchant)];
    if let Some(d) = payments::domain(&request.merchant_url) {
        lines.push(said!("purchase-site", site = d));
    }
    if request.ceiling > request.amount {
        lines.push(said!(
            "purchase-amount-up-to",
            amount = m(request.amount),
            most = m(request.ceiling)
        ));
    } else {
        lines.push(said!("purchase-amount", amount = m(request.amount)));
    }
    if !request.items.is_empty() {
        lines.push(said!("purchase-items"));
        for i in &request.items {
            let price = m(i.unit_amount * i.quantity);
            lines.push(format!("  {} × {} · {price}", i.quantity, i.name).into());
        }
    }
    for (kind, shown, amount) in &request.totals {
        if kind != "total" || request.items.is_empty() {
            let name = if shown.is_empty() { kind } else { shown };
            lines.push(format!("{name}: {}", m(*amount)).into());
        }
    }
    let pay_with = match (
        request.card_brand.as_str(),
        request.card_last4.as_str(),
        method,
    ) {
        (b, l, _) if !l.is_empty() => Some(format!("{b} ····{l}")),
        (_, _, Some(pm)) if !pm.last4.is_empty() => Some(format!("{} ····{}", pm.brand, pm.last4)),
        _ => None,
    };
    if let Some(p) = pay_with {
        lines.push(said!("purchase-pays-with", card = p.trim()));
    } else if request.credential_type == "link_pay_token" {
        lines.push(said!("purchase-pays-token"));
    }
    lines.push(said!("purchase-agent-says", why = why));
    if let Some(l) = limits {
        let lm = |n| payments::money(n, &l.currency);
        lines.push(said!(
            "purchase-trek-limits",
            today = lm(spent.0),
            daily = lm(l.per_day),
            month = lm(spent.1),
            monthly = lm(l.per_30_days),
            each = lm(l.per_purchase)
        ));
    }
    if let Some(a) = account
        && let Some(limit) = a.daily.limit
    {
        lines.push(said!(
            "purchase-link-limit",
            used = m(a.daily.used.unwrap_or(0)),
            limit = m(limit)
        ));
    }
    lines.push(said!("purchase-then-link"));
    (title, trek_core::approval_text::lines(lines))
}

impl Workspace {
    /// Whether sessions get Link: switched on, signed in, and where the Browser can fill a
    /// checkout (macOS for now; the parity ledger's `browser-passwords` row).
    pub(super) fn link_tools(&self) -> bool {
        self.settings.payments.link
            && (cfg!(target_os = "macos") || trek_core::paths::isolated())
            // Not asked yet, as Trek has just opened: it was signed in when it was switched on,
            // and Link's own calls say if it isn't any more.
            && link::session_seen().is_none_or(|s| s == link::Session::Kept)
            && link::installed()
    }

    /// Trek's limits for Link, if their seal holds: as last checked, for what's shown. A purchase
    /// is held to what's checked for it ([`fits`]).
    pub fn link_limits(&self) -> Option<limits::Limits> {
        limits::verified_at_hand(self.settings.payments.link_limits.as_ref())
    }

    /// An agent's request to Trek's Link tools (`trek_ipc::remote`, server [`link::SERVER`]).
    pub(super) fn link_call(&mut self, call: Call, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = move |e: String| {
            let _ = reply.try_send(Reply::Done(Err(e)));
        };
        if !self.settings.payments.link {
            return fail("Link is off in Trek (Settings › Connections).".into());
        }
        if call.method == trek_ipc::remote::TOOLS {
            let _ = call.reply.try_send(Reply::Done(Ok(tools())));
            return;
        }
        let tool = call.params["name"].as_str().unwrap_or_default().to_string();
        let args = call
            .params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        if self.thread(&call.thread).is_none() {
            return fail("This thread isn't in Trek any more.".into());
        }
        match (classify(&tool), tool.as_str()) {
            (Class::Read, "link_status") => self.link_status(call, cx),
            (Class::Read, _) => self.purchase_status(call, args, cx),
            (Class::Purchase, _) => self.purchase_request(call, args, cx),
            (Class::Fill, _) => self.purchase_fill(call, args, cx),
            (Class::Ask, _) => self.purchase_cancel(call, args, cx),
            (Class::Unknown, _) => fail(format!("Trek's Link has no tool {tool}.")),
        }
    }

    fn link_status(&mut self, call: Call, cx: &mut Context<Self>) {
        let set = self.settings.payments.link_limits.clone();
        let reply = call.reply;
        let rx = off_main(move || {
            let limits = limits::verified(set.as_ref());
            // Trek's own record, as `purchase_request` counts it.
            let spent = limits.as_ref().map(|l| limits::spent_now(&l.currency));
            let (account, methods) = link::status();
            (limits, spent, account, methods)
        });
        cx.spawn(async move |_, _| {
            let Ok((limits, spent, account, methods)) = rx.recv().await else {
                return;
            };
            let mut out = String::from("Link is connected in Trek.\n");
            match (&limits, spent) {
                (Some(l), Some(Ok(spent))) => {
                    let m = |n| payments::money(n, &l.currency);
                    out.push_str(&format!(
                        "Trek's limits: {} a purchase; {} of {} used today; {} of {} in 30 days.\n",
                        m(l.per_purchase),
                        m(spent.0),
                        m(l.per_day),
                        m(spent.1),
                        m(l.per_30_days)
                    ));
                }
                (Some(l), Some(Err(why))) => out.push_str(&format!(
                    "Trek's limits: {} a purchase. {why}\n",
                    payments::money(l.per_purchase, &l.currency)
                )),
                _ => out.push_str("Trek's limits aren't set: no purchase can be made until the user sets them.\n"),
            }
            match account {
                Ok(a) => {
                    if let Some(limit) = a.daily.limit {
                        out.push_str(&format!(
                            "Link's daily limit: {} of {} used.\n",
                            payments::money(a.daily.used.unwrap_or(0), "usd"),
                            payments::money(limit, "usd")
                        ));
                    }
                    if a.verify_url.is_some() {
                        out.push_str("Link wants the user to verify their identity first.\n");
                    }
                }
                Err(e) => out.push_str(&format!("Link didn't say its limits: {e}\n")),
            }
            match methods {
                Ok(m) if m.is_empty() => out.push_str("No payment method in Link: the user adds one in the Link app (Trek has no card form).\n"),
                Ok(m) => {
                    for pm in m {
                        out.push_str(&format!(
                            "Payment method: {} ····{}{}\n",
                            pm.brand,
                            pm.last4,
                            if pm.default { " (default)" } else { "" }
                        ));
                    }
                }
                Err(e) => out.push_str(&format!("Link didn't list payment methods: {e}\n")),
            }
            let _ = reply.try_send(Reply::Done(text(out)));
        })
        .detach();
    }

    fn purchase_request(&mut self, call: Call, args: Value, cx: &mut Context<Self>) {
        let reply = call.reply.clone();
        let fail = |e: String| {
            let _ = call.reply.try_send(Reply::Done(Err(e)));
        };
        if !self.link_tools() {
            return fail("Link isn't connected in Trek. The user connects it in Settings › Connections › Link.".into());
        }
        let ask = match Ask::from_args(&args) {
            Ok(a) => a,
            Err(e) => return fail(e),
        };
        let Some(thread) = self.thread(&call.thread) else {
            return fail("This thread isn't in Trek any more.".into());
        };
        let id = format!("trek_{}", uuid::Uuid::new_v4().simple());
        let purchase = Purchase {
            thread: call.thread.clone(),
            title: thread.title.clone(),
            project: thread.project_id.clone().unwrap_or_default(),
            agent: thread.agent.display_name(),
            ask: ask.clone(),
            request: SpendRequest::default(),
            approved: None,
            card: None,
            token: None,
            done: false,
            held: true,
        };
        audit::note(purchase.event(&id, audit::Kind::PurchaseRequested, "", ask.why.clone()));
        let set = self.settings.payments.link_limits.clone();
        // What waits on the cards before this one; those after it count this one.
        let ahead = set.as_ref().map_or(0, |l| waiting(&l.currency, &id));
        put(&id, purchase.clone());
        let thread = call.thread.clone();
        cx.spawn(async move |this, cx| {
            let _hold = Hold(id.clone());
            // Trek's limits first, counting what waits on other cards: Link isn't asked about a
            // purchase over them.
            let (limits, amount, currency) = (set.clone(), ask.amount, ask.currency.clone());
            let fit = off_main(move || fits(limits.as_ref(), amount, &currency, |_| ahead))
                .recv()
                .await
                .unwrap_or_else(|_| Err(STOPPED.into()));
            if let Err(why) = fit {
                PURCHASES.lock().unwrap().remove(&id);
                audit::note(purchase.event(&id, audit::Kind::Refused, "Trek's limits", why.clone()));
                let _ = reply.try_send(Reply::Done(Err(why)));
                return;
            }
            // Create it at Link (no approval asked yet), then read it back: the card shows that.
            let (create_id, create_ask) = (id.clone(), ask.clone());
            let made = off_main(move || {
                let made = link::create(&create_ask, &create_id)?;
                let request = link::retrieve(&made.id)?;
                let account = link::account().ok();
                let methods = link::methods().unwrap_or_default();
                Ok::<_, link::LinkError>((request, account, methods))
            })
            .recv()
            .await
            .unwrap_or_else(|_| Err(link::LinkError { code: "FAILED".into(), message: STOPPED.into() }));
            let (request, account, methods) = match made {
                Ok(x) => x,
                Err(e) => {
                    if let Some(p) = get(&id) {
                        audit::note(p.event(&id, audit::Kind::Failed, "Link", e.message.clone()));
                    }
                    let _ = reply.try_send(Reply::Done(Err(format!("Link didn't take the request: {e}"))));
                    return;
                }
            };
            update(&id, |p| p.request = request.clone());
            // Link's numbers may differ from the agent's (a buffer): the limits hold for Link's.
            let (amount, currency, its) = (request.ceiling.max(request.amount), request.currency.clone(), id.clone());
            let fit = off_main(move || fits(set.as_ref(), amount, &currency, |c| waiting(c, &its)))
                .recv()
                .await
                .unwrap_or_else(|_| Err(STOPPED.into()));
            let (limits, spent) = match fit {
                Ok(fit) => fit,
                Err(why) => {
                    let rid = request.id.clone();
                    let _ = off_main(move || link::cancel(&rid)).recv().await;
                    update(&id, |p| p.done = true);
                    if let Some(p) = get(&id) {
                        audit::note(p.event(&id, audit::Kind::Refused, "Trek's limits", why.clone()));
                    }
                    let _ = reply.try_send(Reply::Done(Err(why)));
                    return;
                }
            };
            let method = methods.iter().find(|m| m.default).or(methods.first()).cloned();
            let (title, detail) = card_text(&request, &ask.why, limits.as_ref(), spent, account.as_ref(), method.as_ref());
            let Ok((request_id, rx)) = this.update(cx, |ws, cx| {
                ws.browser_ask_as(PREFIX, &thread, title.clone(), detail, cx)
            }) else {
                return;
            };
            let started = Instant::now();
            let decision = loop {
                match rx.try_recv() {
                    Ok(d) => break Some(d),
                    Err(async_channel::TryRecvError::Closed) => break Some(Decision::Deny),
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                let pending = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &request_id))
                    .unwrap_or(false);
                if !pending || started.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &request_id, cx));
                    break None;
                }
                cx.background_executor().timer(Duration::from_millis(200)).await;
            };
            let by = this
                .update(cx, |ws, _| {
                    if ws.remote.as_ref().is_some_and(|r| r.answered.contains_key(&(thread.clone(), request_id.clone()))) {
                        "a paired device".to_string()
                    } else {
                        format!("{} (this computer)", crate::remote::computer_name())
                    }
                })
                .unwrap_or_default();
            let no = |kind: audit::Kind, by: &str, why: String| {
                let rid = request.id.clone();
                let _ = off_main(move || link::cancel(&rid));
                if let Some(p) = get(&id) {
                    audit::note(p.event(&id, kind, by, why.clone()));
                }
                update(&id, |p| p.done = true);
                let _ = reply.try_send(Reply::Done(Err(why)));
            };
            match decision {
                Some(Decision::Allow | Decision::AllowForSession) => {}
                Some(Decision::Deny) => {
                    return no(audit::Kind::Denied, &by, format!("The user didn't approve it ({title}). Don't try another way round; ask them what to do."));
                }
                None => {
                    return no(audit::Kind::Unanswered, &by, format!("Nobody answered the purchase card ({title}), so Trek canceled the request at Link."));
                }
            }
            // The user's presence, every time, on the computer that pays.
            let reason = t!(
                "purchase-confirm",
                amount = payments::money(request.ceiling.max(request.amount), &request.currency),
                merchant = &request.merchant_name
            );
            let present = off_main(move || crate::presence::confirm(&reason))
                .recv()
                .await
                .unwrap_or_else(|_| Err(STOPPED.into()));
            if let Err(why) = present {
                return no(audit::Kind::Denied, &by, format!("The purchase wasn't approved: {why}"));
            }
            // Trek's limits again, as they stand now: the user may have changed them, or
            // approved other purchases, while this card waited.
            let set = this.update(cx, |ws, _| ws.settings.payments.link_limits.clone()).ok().flatten();
            let Some(p) = get(&id) else { return };
            let (approved, its) = (p.audit(&id), id.clone());
            let counted = off_main(move || {
                fits(set.as_ref(), approved.amount, &approved.currency, |c| waiting(c, &its))
                    .map_err(|why| (audit::Kind::Refused, why))?;
                let at = chrono::Utc::now().timestamp_millis();
                limits::record(|l| l.approve(&its, at, approved.amount, &approved.currency))
                    .map_err(|why| (audit::Kind::Failed, format!("Trek couldn't count the purchase against its limits, so it canceled it: {why}")))
            })
            .recv()
            .await
            .unwrap_or_else(|_| Err((audit::Kind::Failed, STOPPED.into())));
            if let Err((kind, why)) = counted {
                return no(kind, "Trek's limits", why);
            }
            update(&id, |p| p.held = false);
            audit::note(p.event(&id, audit::Kind::PurchaseApproved, &by, format!("with {}", crate::presence::method())));
            // Now Link's own approval, in its app.
            let rid = request.id.clone();
            let asked = off_main(move || link::request_approval(&rid))
                .recv()
                .await
                .unwrap_or_else(|_| Err(link::LinkError { code: "FAILED".into(), message: STOPPED.into() }));
            match asked {
                Ok(url) => {
                    let note = match url {
                        Some(url) => said!("notice-purchase-approved-link", url = url),
                        None => said!("notice-purchase-approved"),
                    };
                    let _ = this.update(cx, |ws, cx| ws.purchase_note(&thread, note, cx));
                }
                Err(e) => {
                    return no(audit::Kind::Failed, &by, format!("Link didn't ask for its approval: {e}"));
                }
            }
            let answer = wait_on_link(&id, LINK_WAIT, cx).await;
            let _ = reply.try_send(Reply::Done(answer));
        })
        .detach();
    }

    /// A quiet line in the thread about a purchase.
    fn purchase_note(&mut self, thread: &str, text: Said, cx: &mut Context<Self>) {
        if let Some(live) = self.live.get_mut(thread) {
            live.items.push(Item::Notice { text });
            live.revision += 1;
            cx.notify();
        }
    }

    fn purchase_status(&mut self, call: Call, args: Value, cx: &mut Context<Self>) {
        let reply = call.reply;
        let id = args["purchase"].as_str().unwrap_or_default().to_string();
        let Some(p) = get(&id).filter(|p| p.thread == call.thread) else {
            let _ = reply.try_send(Reply::Done(Err("No such purchase in this thread.".into())));
            return;
        };
        let wait = Duration::from_secs(args["wait_seconds"].as_u64().unwrap_or(0).min(240));
        if p.done || p.credential_fresh() || p.request.id.is_empty() {
            let _ = reply.try_send(Reply::Done(text(state_words(&id, &p))));
            return;
        }
        cx.spawn(async move |_, cx| {
            let answer = wait_on_link(&id, wait, cx).await;
            let _ = reply.try_send(Reply::Done(answer));
        })
        .detach();
    }

    fn purchase_cancel(&mut self, call: Call, args: Value, cx: &mut Context<Self>) {
        let reply = call.reply;
        let id = args["purchase"].as_str().unwrap_or_default().to_string();
        let Some(p) = get(&id).filter(|p| p.thread == call.thread && !p.request.id.is_empty())
        else {
            let _ = reply.try_send(Reply::Done(Err("No such purchase in this thread.".into())));
            return;
        };
        let title = said!("purchase-cancel", merchant = p.request_or_ask_merchant());
        let (request, rx) = self.browser_ask_every_call(&call.thread, title, Said::default(), cx);
        let thread = call.thread.clone();
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let yes = loop {
                match rx.try_recv() {
                    Ok(d) => break d != Decision::Deny,
                    Err(async_channel::TryRecvError::Closed) => break false,
                    Err(async_channel::TryRecvError::Empty) => {}
                }
                let pending = this
                    .update(cx, |ws, _| ws.browser_ask_pending(&thread, &request))
                    .unwrap_or(false);
                if !pending || started.elapsed() > ASK_WAIT {
                    let _ = this.update(cx, |ws, cx| ws.browser_withdraw(&thread, &request, cx));
                    break false;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
            };
            if !yes {
                let _ = reply.try_send(Reply::Done(Err("The user didn't cancel it.".into())));
                return;
            }
            let rid = p.request.id.clone();
            let done = off_main(move || link::cancel(&rid))
                .recv()
                .await
                .unwrap_or_else(|_| {
                    Err(link::LinkError {
                        code: "FAILED".into(),
                        message: STOPPED.into(),
                    })
                });
            // Trek lets go of the card either way; what's logged is what Link said.
            update(&id, |p| {
                p.card = None;
                p.token = None;
                p.done |= done.is_ok();
            });
            let Some(p) = get(&id) else { return };
            if done.is_ok() {
                let its = id.clone();
                record(move |l| l.ended(&its, "canceled")).await;
            }
            let _ = reply.try_send(Reply::Done(match done {
                Ok(()) => {
                    audit::note(p.event(&id, audit::Kind::PurchaseOutcome, "", "canceled"));
                    text("Canceled at Link: its card no longer works.")
                }
                Err(e) => {
                    let why = format!("Link didn't cancel it: {e}");
                    audit::note(p.event(&id, audit::Kind::Failed, "Link", why.clone()));
                    Err(why)
                }
            }));
        })
        .detach();
    }

    fn purchase_fill(&mut self, call: Call, args: Value, cx: &mut Context<Self>) {
        let reply = call.reply;
        let fail = |e: &str| {
            let _ = reply.try_send(Reply::Done(Err(e.to_string())));
        };
        let id = args["purchase"].as_str().unwrap_or_default().to_string();
        let Some(p) = get(&id).filter(|p| p.thread == call.thread) else {
            return fail("No such purchase in this thread.");
        };
        if p.done || !p.credential_fresh() {
            return fail(
                "This purchase has no approved card in Trek now (not approved yet, used, canceled, or older than 30 minutes). Check purchase_status.",
            );
        }
        let Some(origin) = payments::origin(&p.ask.merchant_url) else {
            return fail("The purchase's merchant address isn't https.");
        };
        if self.main_window.is_none() {
            return fail("Trek's main window is closed, and the Browser is in it.");
        }
        let (tx, rx) = async_channel::bounded(1);
        let fill = PaymentFill {
            thread: call.thread.clone(),
            origin,
            card: p.card.clone(),
            token: p.token.clone(),
            refs: args.get("fields").cloned().unwrap_or(Value::Null),
            reply: tx,
        };
        cx.emit(super::WorkspaceEvent::PaymentFill(std::rc::Rc::new(
            std::cell::RefCell::new(Some(fill)),
        )));
        cx.spawn(async move |_, _| {
            let answer = rx.recv().await.unwrap_or_else(|_| {
                Err("Trek's Browser didn't take the fill (is it open?).".into())
            });
            match &answer {
                Ok(said) => {
                    // Filled: the card leaves Trek's memory.
                    update(&id, |p| {
                        p.card = None;
                        p.token = None;
                    });
                    // In a checkout now: it counts against the limits whatever Link says next.
                    let its = id.clone();
                    record(move |l| l.filled(&its)).await;
                    if let Some(p) = get(&id) {
                        audit::note(p.event(&id, audit::Kind::Filled, "", said.clone()));
                    }
                }
                Err(e) => {
                    if let Some(p) = get(&id) {
                        audit::note(p.event(&id, audit::Kind::Failed, "the Browser", e.clone()));
                    }
                }
            }
            let _ = reply.try_send(Reply::Done(answer.and_then(text)));
        })
        .detach();
    }
}

/// A fill on its way to the main window's Browser: the approved origin, the credential (in
/// memory only), the agent's field refs for the top page, and where the answer goes.
pub struct PaymentFill {
    pub thread: String,
    pub origin: String,
    pub card: Option<Arc<link::Card>>,
    pub token: Option<Arc<Zeroizing<String>>>,
    pub refs: Value,
    pub reply: async_channel::Sender<Result<String, String>>,
}

pub type PaymentFillSlot = std::rc::Rc<std::cell::RefCell<Option<PaymentFill>>>;

/// What an agent is told about purchase `id`.
fn state_words(id: &str, p: &Purchase) -> String {
    let cur = p.request.currency.clone();
    let m = |n| payments::money(n, &cur);
    if p.credential_fresh() {
        return match (&p.card, &p.token) {
            (Some(c), _) => format!(
                "Purchase {id} is approved in Trek and in Link: a one-time {} card ····{} for up to {}. Fill it into the checkout with browser_fill_payment {{\"purchase\": \"{id}\"}}, then place the order.",
                c.brand,
                c.last4,
                m(p.request.ceiling.max(p.request.amount))
            ),
            _ => format!(
                "Purchase {id} is approved: fill its Link Pay Token with browser_fill_payment {{\"purchase\": \"{id}\"}}, then place the order."
            ),
        };
    }
    match p.request.stage() {
        Stage::Created => format!("Purchase {id} waits on the user's card in Trek."),
        Stage::InLink { .. } => format!(
            "Purchase {id} is approved in Trek and waits on the user in the Link app. Call purchase_status {{\"purchase\": \"{id}\", \"wait_seconds\": 240}} to keep waiting; don't ask again."
        ),
        Stage::BankCheck { .. } => {
            format!("Purchase {id}: the user's bank wants a check (3-D Secure). Waiting.")
        }
        Stage::NeedsAction { message, .. } => format!(
            "Purchase {id} can't go on: {message} This request is over; a new one needs the user's yes again."
        ),
        Stage::Approved if p.done => format!(
            "Purchase {id} was filled and its card is gone from Trek. Place the order if you haven't."
        ),
        Stage::Approved => {
            format!("Purchase {id} was approved, but its card isn't in Trek any more.")
        }
        Stage::Done => format!("Purchase {id} went through."),
        Stage::Failed { code, decline } => {
            format!("Purchase {id} failed at Link ({code} {decline}).")
        }
        Stage::Ended(s) => format!("Purchase {id} is {s}. Nothing more will happen with it."),
    }
}

/// Read the request until Link's approval comes (then fetch the credential), it ends, or `wait`
/// passes: what to tell the agent.
async fn wait_on_link(
    id: &str,
    wait: Duration,
    cx: &mut gpui_kit::AsyncApp,
) -> Result<Value, String> {
    let started = Instant::now();
    let Some(p) = get(id) else {
        return Err("No such purchase.".into());
    };
    let rid = p.request.id.clone();
    loop {
        let r = rid.clone();
        let read = off_main(move || link::retrieve(&r))
            .recv()
            .await
            .unwrap_or_else(|_| {
                Err(link::LinkError {
                    code: "FAILED".into(),
                    message: STOPPED.into(),
                })
            });
        let request = match read {
            Ok(r) => r,
            Err(e) => return Err(format!("Link didn't say where the purchase stands: {e}")),
        };
        update(id, |p| p.request = request.clone());
        let stage = request.stage();
        if stage == Stage::Approved {
            if let Some(p) = get(id) {
                audit::note(p.event(id, audit::Kind::ProviderApproved, "Link", ""));
            }
            let (r, credential) = (rid.clone(), p.ask.credential);
            let fetched = off_main(move || match credential {
                Credential::Card => link::card(&r).map(|c| (Some(Arc::new(c)), None)),
                Credential::LinkPayToken => link::pay_token(&r).map(|t| (None, Some(Arc::new(t)))),
            })
            .recv()
            .await
            .unwrap_or_else(|_| {
                Err(link::LinkError {
                    code: "FAILED".into(),
                    message: STOPPED.into(),
                })
            });
            return match fetched {
                Ok((card, token)) => {
                    update(id, |p| {
                        p.card = card;
                        p.token = token;
                        p.approved = Some(Instant::now());
                    });
                    let p = get(id).ok_or("No such purchase.")?;
                    audit::note(p.event(id, audit::Kind::CredentialIssued, "Link", ""));
                    text(state_words(id, &p))
                }
                Err(e) => Err(format!(
                    "Link approved it, but Trek couldn't get its card: {e}"
                )),
            };
        }
        if stage.finished() {
            update(id, |p| p.done = true);
            let (its, status) = (id.to_string(), request.status.clone());
            record(move |l| l.ended(&its, &status)).await;
            if let Some(p) = get(id) {
                audit::note(p.event(
                    id,
                    audit::Kind::PurchaseOutcome,
                    "Link",
                    request.status.clone(),
                ));
                return text(state_words(id, &p));
            }
        }
        if started.elapsed() >= wait {
            let p = get(id).ok_or("No such purchase.")?;
            return text(state_words(id, &p));
        }
        cx.background_executor().timer(POLL).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_shows_what_link_reports() {
        let request = SpendRequest::from_value(&json!({
            "id": "lsrq_1", "status": "created", "amount": 2598, "buffer_amount": 200, "currency": "usd",
            "merchant_name": "Paper Co", "merchant_url": "https://paper.example/checkout",
            "line_items": [{"name": "Notebook", "unit_amount": 1299, "quantity": 2}],
            "totals": [{"type": "total", "display_text": "Total", "amount": 2598}],
            "card_brand": "visa", "card_last4": "4242"
        }));
        let l = limits::make_with(Some(&[1; 32]), "USD", 5000, 10000, 50000).unwrap();
        let (title, detail) = card_text(
            &request,
            "Notebooks for the offsite",
            Some(&l),
            (1000, 3000),
            None,
            None,
        );
        assert_eq!(
            title, "Pay $27.98 to Paper Co",
            "Link's ceiling, not the agent's word"
        );
        for line in [
            "Site: paper.example",
            "Amount: $25.98 (Link may charge up to $27.98)",
            "2 × Notebook · $25.98",
            "Pays with: visa ····4242",
            "The agent says: Notebooks for the offsite",
            "Trek's limits: $10.00 of $100.00 today",
            "Link asks you in its app too",
        ] {
            assert!(detail.contains(line), "{line} in {detail}");
        }
    }

    #[test]
    fn a_purchase_card_is_never_for_the_session() {
        let id = format!("{PREFIX}1");
        assert!(is_card(&id));
        assert!(super::super::browser_use::asks_each_time(&id));
        assert!(super::super::browser_use::never_for_session(&id));
        assert_eq!(classify("purchase_request"), Class::Purchase);
        assert_eq!(classify("browser_fill_payment"), Class::Fill);
        assert_eq!(classify("link_mcp_anything"), Class::Unknown);
    }

    #[test]
    fn the_session_gets_trek_mcp_remote_and_nothing_of_links() {
        let s = server("/x/trek-mcp", vec![("TREK_IPC_SESSION".into(), "k".into())]);
        assert_eq!(s.name, "trek-link");
        match &s.transport {
            trek_agents::McpTransport::Stdio { args, env, .. } => {
                assert_eq!(args, &["remote", "trek-link"]);
                assert_eq!(env.len(), 1);
            }
            other => panic!("{other:?}"),
        }
        let names: Vec<String> = tools()["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(
            names,
            [
                "link_status",
                "purchase_request",
                "purchase_status",
                "browser_fill_payment",
                "purchase_cancel"
            ]
        );
    }
}
