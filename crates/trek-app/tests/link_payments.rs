//! Link (Settings › Connections › Payments): Trek runs Stripe's `link-cli` itself, one call at a
//! time, with the session kept in the Keychain and written out only for each call (Link rotates
//! its refresh token on every refresh, so the file it leaves is read back). Agents get Trek's own
//! purchase tools: Trek's limits first, then a card that shows what Link reports, the user's
//! presence, then Link's own approval; the card number never reaches the agent, the thread or the
//! audit log, and its file is gone once read.
//!
//! The CLI here is a stand-in (`TREK_SECRETS_BIN`) written at run time: it checks it was handed
//! the session it last issued, rotates it on every call, logs every command line, and notes any
//! two calls that overlap. Its tokens and card number are made at run time: none is in this file.
#![cfg(unix)]

mod common;

use common::{Trek, open_with, run};
use gpui_kit::TestAppContext;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};
use trek_agents::{Decision, McpTransport};
use trek_core::RunState;
use trek_core::payments::limits;
use trek_core::payments::link::{self, Session};
use trek_core::secrets::audit;

/// The stand-in CLI, the Keychain's session and the presence stand-in are the process's.
fn one_at_a_time() -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Digits nobody wrote down: the process, the time, and a counter.
fn made_up_digits(n: usize) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(1);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    let seed = format!(
        "{}{}{}",
        nanos,
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    );
    seed.chars().rev().cycle().take(n).collect()
}

struct StandIn {
    dir: PathBuf,
    /// The card number Link "issues", made at run time.
    number: String,
    /// What Link's tokens start with (made from parts, so no token-shaped literal is here).
    refresh_prefix: String,
}

impl StandIn {
    fn calls(&self) -> String {
        std::fs::read_to_string(self.dir.join("calls.log")).unwrap_or_default()
    }

    fn overlapped(&self) -> bool {
        self.dir.join("overlaps").exists()
    }

    /// What `request-approval` turns the next request into.
    fn link_answers(&self, status: &str) {
        std::fs::write(self.dir.join("after"), status).unwrap();
    }

    /// The buffer Link adds to the next requests.
    fn buffer(&self, minor: i64) {
        std::fs::write(self.dir.join("buffer"), minor.to_string()).unwrap();
    }

    /// Link refuses every cancel from now on (the request was used already).
    fn refuse_cancels(&self) {
        std::fs::write(self.dir.join("refuse-cancel"), "").unwrap();
    }

    /// How many calls started with `command`.
    fn count(&self, command: &str) -> usize {
        self.calls()
            .lines()
            .filter(|l| l.starts_with(command))
            .count()
    }

    /// The refresh token Link last issued.
    fn last_refresh(&self) -> String {
        std::fs::read_to_string(self.dir.join("refresh"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }
}

/// Write the stand-in `link-cli` in a folder of its own that Trek looks in first.
fn stand_in_link() -> StandIn {
    let dir = common::data_dir().join(format!("link-bin-{}", made_up_digits(12)));
    std::fs::create_dir_all(&dir).unwrap();
    let number = format!("4{}", made_up_digits(15));
    let cvc = made_up_digits(3);
    let access_prefix = ["liwl", "access", "_"].concat();
    let refresh_prefix = ["liwl", "refresh", "_"].concat();
    std::fs::write(dir.join("number"), &number).unwrap();
    std::fs::write(dir.join("cvc"), &cvc).unwrap();
    std::fs::write(dir.join("after"), "approved").unwrap();
    std::fs::write(dir.join("buffer"), "0").unwrap();
    let script = format!(
        r#"#!/bin/sh
D='{dir}'
echo "$*" >> "$D/calls.log"
if ! mkdir "$D/busy" 2>/dev/null; then echo overlap >> "$D/overlaps"; fi
sleep 0.05
AUTH=""; OUT=""; AMOUNT=""; CUR=""; MERCHANT=""; URL=""; prev=""
for a in "$@"; do
  case "$prev" in
    --auth) AUTH="$a" ;;
    --output-file) OUT="$a" ;;
    --amount) AMOUNT="$a" ;;
    --currency) CUR="$a" ;;
    --merchant-name) MERCHANT="$a" ;;
    --merchant-url) URL="$a" ;;
  esac
  prev="$a"
done
finish() {{ rmdir "$D/busy"; exit "${{1:-0}}"; }}
n=$(cat "$D/n" 2>/dev/null || echo 0)
rotate() {{
  n=$((n+1)); echo "$n" > "$D/n"
  r="{refresh_prefix}$n$$"; echo "$r" > "$D/refresh"
  printf '{{"auth":{{"access_token":"{access_prefix}%s","refresh_token":"%s","token_type":"Bearer"}},"pendingDeviceAuth":null}}' "$n" "$r" > "$AUTH"
}}
if [ "$1 $2" = "auth login" ]; then
  echo '{{"type":"chunk","data":{{"phrase":"amber-river-stone","verification_url":"https://app.link.com/device/setup","user_code":"QWER"}}}}'
  rotate
  echo '{{"type":"chunk","data":{{"authenticated":true,"access_token":"liwl..."}}}}'
  echo '{{"type":"done","ok":true}}'
  finish
fi
have=$(sed -n 's/.*"refresh_token":"\([^"]*\)".*/\1/p' "$AUTH")
want=$(cat "$D/refresh" 2>/dev/null)
if [ -z "$have" ] || [ "$have" != "$want" ]; then
  printf '{{"auth":null,"pendingDeviceAuth":null}}' > "$AUTH"
  echo '{{"code":"NOT_AUTHENTICATED","message":"Not signed in to Link."}}'
  finish 1
fi
rotate
request() {{
  id="$1"; st=$(cat "$D/status-$id")
  a=$(cat "$D/amount-$id"); m=$(cat "$D/merchant-$id"); u=$(cat "$D/url-$id"); b=$(cat "$D/buffer")
  extra=""
  case "$st" in
    approved) extra=',"card_brand":"visa","card_last4":"'$(cut -c13-16 "$D/number")'"' ;;
    requires_action) extra=',"next_action":{{"resolution":"re_authorize","display_message":"Your bank wants you to sign in again.","action_url":"https://app.link.com/action"}}' ;;
    failed) extra=',"payment_status_details":{{"code":"card_declined","decline_code":"insufficient_funds"}}' ;;
  esac
  printf '{{"id":"%s","status":"%s","amount":%s,"buffer_amount":%s,"currency":"usd","merchant_name":"%s","merchant_url":"%s","credential_type":"card","line_items":[{{"name":"Trail map","unit_amount":%s,"quantity":1}}],"approval_url":"https://app.link.com/approve/%s"%s}}\n' "$id" "$st" "$a" "$b" "$m" "$u" "$a" "$id" "$extra"
}}
case "$1 $2" in
  "auth logout") printf '{{"auth":null,"pendingDeviceAuth":null}}' > "$AUTH"; echo '{{"ok":true}}' ;;
  "user-info retrieve") echo '{{"email":"pat@example.com","agent_wallet_spend_limits":{{"daily":{{"limit":50000,"used":1200,"remaining":48800}}}}}}' ;;
  "payment-methods list") echo '[{{"id":"pm_1","type":"card","card_details":{{"brand":"visa","last4":"4242"}},"is_default":true}}]' ;;
  "spend-request create")
    id="lsrq_test$n"
    echo created > "$D/status-$id"; echo "$AMOUNT" > "$D/amount-$id"; echo "$MERCHANT" > "$D/merchant-$id"; echo "$URL" > "$D/url-$id"
    request "$id" ;;
  "spend-request retrieve")
    if [ -n "$OUT" ]; then
      printf '{{"card":{{"number":"%s","cvc":"%s","exp_month":12,"exp_year":2031,"brand":"visa","billing_address":{{"name":"Pat Example","postal_code":"94107"}}}}}}' "$(cat "$D/number")" "$(cat "$D/cvc")" > "$OUT"
    fi
    request "$3" ;;
  "spend-request request-approval") cp "$D/after" "$D/status-$3"; request "$3" ;;
  "spend-request cancel")
    if [ -f "$D/refuse-cancel" ]; then
      echo '{{"code":"spend_request_not_cancelable","message":"This spend request was used already."}}'; finish 1
    fi
    echo canceled > "$D/status-$3"; request "$3" ;;
  *) echo '{{"code":"UNKNOWN_COMMAND","message":"unknown"}}'; finish 1 ;;
esac
finish
"#,
        dir = dir.display(),
    );
    let exe = dir.join("link-cli");
    std::fs::write(&exe, script).unwrap();
    std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
    // SAFETY: tests here run one at a time (`one_at_a_time`), and nothing reads it elsewhere.
    unsafe { std::env::set_var(trek_core::secrets::providers::TEST_BIN_ENV, &dir) };
    StandIn {
        dir,
        number,
        refresh_prefix,
    }
}

/// The session Trek keeps in the Keychain, as text.
fn kept() -> String {
    match trek_core::keychain::read(link::SESSION) {
        trek_core::keychain::Lookup::Found(s) => s,
        _ => String::new(),
    }
}

fn sign_in(stand_in: &StandIn) {
    let mut phrases = vec![];
    link::sign_in(&AtomicBool::new(false), &mut |p| phrases.push(p)).unwrap();
    assert_eq!(phrases.len(), 1);
    assert_eq!(phrases[0].phrase, "amber-river-stone");
    assert!(phrases[0].url.starts_with("https://app.link.com/"));
    assert!(kept().contains(&stand_in.last_refresh()));
}

/// Nothing of Link's is left in Trek's private folder after a call: no session file, no card.
fn nothing_left_on_disk() -> Vec<PathBuf> {
    let root = trek_core::paths::data_dir().join("link");
    std::fs::read_dir(&root)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.file_name().is_some_and(|n| n != "home"))
                .collect()
        })
        .unwrap_or_default()
}

fn never_ran_what_trek_never_runs(calls: &str) {
    for line in calls.lines() {
        assert!(!line.starts_with("auth status"), "{line}");
        for bad in [
            "--mcp",
            "--approve",
            "--use-approval-policy",
            "--approval-detail",
            "--test",
        ] {
            assert!(!line.split(' ').any(|w| w == bad), "{line}");
        }
        assert!(
            !line.starts_with("mpp") && !line.starts_with("serve"),
            "{line}"
        );
        if line.starts_with("spend-request create") {
            assert!(line.contains("--no-request-approval"), "{line}");
        }
        if line.contains("--include card") {
            assert!(line.contains("--output-file"), "{line}");
        }
    }
}

#[test]
fn the_session_is_kept_in_the_keychain_rotated_every_call_one_call_at_a_time() {
    let _one = one_at_a_time();
    let stand_in = stand_in_link();
    link::forget_session();
    assert_eq!(link::session(), Session::None);
    assert!(link::installed());

    // Without a session nothing runs but the sign-in.
    let e = link::account().unwrap_err();
    assert!(e.signed_out(), "{e:?}");
    assert!(stand_in.calls().is_empty());

    sign_in(&stand_in);
    assert_eq!(link::session(), Session::Kept);
    let first = kept();
    assert!(first.contains(&stand_in.refresh_prefix));

    // Each call hands the CLI the session Trek kept and keeps the one it leaves.
    let account = link::account().unwrap();
    assert_eq!(account.email.as_deref(), Some("pat@example.com"));
    assert_eq!(account.daily.limit, Some(50_000));
    let second = kept();
    assert_ne!(first, second, "the rotated token was kept");
    assert!(second.contains(&stand_in.last_refresh()));
    let methods = link::methods().unwrap();
    assert_eq!(
        (methods[0].brand.as_str(), methods[0].last4.as_str()),
        ("visa", "4242")
    );

    // Calls from many threads never overlap (a rotated token would be lost).
    let threads: Vec<_> = (0..6)
        .map(|_| std::thread::spawn(|| link::account().map(|_| ())))
        .collect();
    for t in threads {
        t.join().unwrap().unwrap();
    }
    assert!(!stand_in.overlapped(), "two link-cli calls ran at once");
    assert!(kept().contains(&stand_in.last_refresh()));
    assert!(
        nothing_left_on_disk().is_empty(),
        "{:?}",
        nothing_left_on_disk()
    );

    // Trek refuses what it never runs, before anything starts.
    let calls = stand_in.calls().lines().count();
    assert!(link::retrieve("not-a-request").is_err());
    assert_eq!(stand_in.calls().lines().count(), calls);

    // A session Link no longer knows (an older token) signs Trek out, and it is forgotten.
    let stale = first.clone();
    trek_core::keychain::write(link::SESSION, &stale).unwrap();
    let e = link::account().unwrap_err();
    assert!(e.signed_out(), "{e:?}");
    assert_eq!(link::session(), Session::None);

    // Signed in again, then out: Link revokes, Trek forgets.
    sign_in(&stand_in);
    link::sign_out();
    assert_eq!(link::session(), Session::None);
    assert!(
        stand_in
            .calls()
            .lines()
            .any(|l| l.starts_with("auth logout"))
    );

    never_ran_what_trek_never_runs(&stand_in.calls());
}

/// A tool call to Trek's Link server, over the session's channel, on a thread of its own.
async fn tool(
    cx: &mut TestAppContext,
    client: &trek_ipc::Client,
    name: &str,
    arguments: Value,
) -> Result<Value, String> {
    let client = client.clone();
    let params = json!({ "server": link::SERVER, "name": name, "arguments": arguments });
    common_off_thread(cx, move || client.call("remote_call", &params)).await
}

/// Start a tool call and leave it running (one that waits on the card).
fn start_tool(
    client: &trek_ipc::Client,
    name: &str,
    arguments: Value,
) -> std::thread::JoinHandle<Result<Value, String>> {
    let client = client.clone();
    let params = json!({ "server": link::SERVER, "name": name, "arguments": arguments });
    std::thread::spawn(move || client.call("remote_call", &params))
}

async fn common_off_thread<T: Send + 'static>(
    cx: &mut TestAppContext,
    work: impl FnOnce() -> T + Send + 'static,
) -> T {
    let work = std::thread::spawn(work);
    finished(cx, work).await
}

async fn finished<T: Send + 'static>(
    cx: &mut TestAppContext,
    work: std::thread::JoinHandle<T>,
) -> T {
    let started = std::time::Instant::now();
    loop {
        cx.run_until_parked();
        if work.is_finished() {
            return work.join().unwrap();
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(60),
            "no answer"
        );
        cx.background_executor
            .timer(std::time::Duration::from_millis(5))
            .await;
    }
}

/// A tool call still running on a thread of its own (`start_tool`).
type Waiting = std::thread::JoinHandle<Result<Value, String>>;

/// The card `waiting`'s call puts up on `id`: its request, title and detail. A call that ends
/// without one fails the test there, with its answer: why there's no card.
async fn card(
    trek: &Trek,
    cx: &mut TestAppContext,
    id: &str,
    waiting: &mut Option<Waiting>,
) -> (String, String, String) {
    trek.wait_until(cx, "the purchase card", |trek, cx| {
        let up = trek.read(cx, |ws, _| {
            ws.live.get(id).is_some_and(|l| !l.permissions.is_empty())
        });
        if !up && waiting.as_ref().is_some_and(|w| w.is_finished()) {
            let answer = waiting.take().unwrap().join().unwrap();
            panic!("the call ended without its card: {answer:?}");
        }
        up
    })
    .await;
    trek.read(cx, |ws, _| {
        let p = &ws.live[id].permissions[0];
        (
            p.request_id.clone(),
            p.title.to_string(),
            p.detail.to_string(),
        )
    })
}

fn purchase(amount: i64) -> Value {
    json!({
        "merchant_name": "Trailhead Maps",
        "merchant_url": "https://shop.example.com/checkout",
        "amount": amount,
        "currency": "usd",
        "line_items": [{ "name": "Trail map", "unit_amount": amount, "quantity": 1 }],
        "why": "the printed trail map the user asked for",
    })
}

fn text_of(v: &Value) -> String {
    v["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

fn audit_kinds() -> Vec<audit::Kind> {
    audit::read(audit::MAX_READ)
        .0
        .into_iter()
        .filter_map(|e| e.kind)
        .collect()
}

fn audit_text() -> String {
    format!("{:?}", audit::read(audit::MAX_READ).0)
}

/// A test's own books: the Keychain stand-in is the process's, and the audit log's last hash and
/// Trek's record of what it approved would otherwise carry over from the test before.
fn fresh_books() {
    let _ = trek_core::keychain::delete(&audit::head_account());
    let _ = trek_core::keychain::delete(limits::LEDGER_ACCOUNT);
}

#[test]
fn a_purchase_needs_trek_s_limits_the_card_presence_and_link_and_the_number_never_shows() {
    let _one = one_at_a_time();
    run(async |cx| {
        fresh_books();
        let stand_in = stand_in_link();
        link::forget_session();
        sign_in(&stand_in);
        trek_app::presence::set_stand_in(true);
        let limits = limits::make("USD", 5_000, 10_000, 30_000).unwrap();
        let trek = open_with(cx, |s| {
            s.payments.link = true;
            s.payments.link_limits = Some(limits);
            s.permissions.full_access_unlocked = true;
        });
        let id = trek.send(cx, "hello");
        trek.wait_done(cx, &id, RunState::Idle).await;

        // The session gets `trek-mcp remote trek-link`, and nothing of Link's session.
        let mock = common::mock();
        let (servers, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(&id)));
        let server = servers
            .iter()
            .find(|s| s.name == link::SERVER)
            .expect("handed over");
        let McpTransport::Stdio { args, .. } = &server.transport else {
            panic!("{server:?}");
        };
        assert_eq!(args, &["remote".to_string(), link::SERVER.to_string()]);
        assert!(!format!("{servers:?}").contains(&stand_in.refresh_prefix));
        let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key.unwrap()));

        let listed = {
            let client = client.clone();
            common_off_thread(cx, move || {
                client.call("remote_tools", &json!({ "server": link::SERVER }))
            })
            .await
            .unwrap()
        };
        let names: Vec<&str> = listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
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

        let status = tool(cx, &client, "link_status", json!({})).await.unwrap();
        let status = text_of(&status);
        assert!(
            status.contains("Trek's limits: $50.00 a purchase"),
            "{status}"
        );
        assert!(status.contains("visa ····4242"), "{status}");

        // Over Trek's limit: refused before Link is asked.
        let creates = |s: &StandIn| {
            s.calls()
                .lines()
                .filter(|l| l.starts_with("spend-request create"))
                .count()
        };
        let no = tool(cx, &client, "purchase_request", purchase(6_000))
            .await
            .unwrap_err();
        assert!(no.contains("$50.00"), "{no}");
        assert_eq!(creates(&stand_in), 0);

        // Approved: the card shows Link's merchant and amount; Allow, presence, then Link.
        let mut waiting = Some(start_tool(&client, "purchase_request", purchase(1_234)));
        let (request, title, detail) = card(&trek, cx, &id, &mut waiting).await;
        assert_eq!(title, "Pay $12.34 to Trailhead Maps");
        assert!(detail.contains("Site: shop.example.com"), "{detail}");
        assert!(detail.contains("Trail map"), "{detail}");
        assert!(detail.contains("the printed trail map"), "{detail}");
        assert_eq!(trek.run_state(cx, &id), RunState::NeedsYou);
        assert!(
            !trek.read(cx, |ws, _| ws.session_approval_offered(&id, &request)),
            "a purchase is never allowed for the session"
        );
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
        let done = finished(cx, waiting.unwrap()).await.unwrap();
        let said = text_of(&done);
        let last4 = &stand_in.number[12..];
        assert!(said.contains(&format!("····{last4}")), "{said}");
        assert!(said.contains("browser_fill_payment"), "{said}");
        assert!(!said.contains(&stand_in.number));
        let calls = stand_in.calls();
        assert!(calls.contains("spend-request request-approval"), "{calls}");
        let thread = format!("{:?}", trek.items(cx, &id));
        assert!(thread.contains("Approve it in Link too"), "{thread}");
        assert!(!thread.contains(&stand_in.number));
        let kinds = audit_kinds();
        for k in [
            audit::Kind::PurchaseRequested,
            audit::Kind::PurchaseApproved,
            audit::Kind::ProviderApproved,
            audit::Kind::CredentialIssued,
        ] {
            assert!(kinds.contains(&k), "{k:?} in {kinds:?}");
        }
        assert!(!audit_text().contains(&stand_in.number));
        assert!(audit_text().contains("Trailhead Maps"));
        assert!(
            nothing_left_on_disk().is_empty(),
            "{:?}",
            nothing_left_on_disk()
        );

        // Declined on the card: canceled at Link, and the agent is told not to go round it.
        let cancels = |s: &StandIn| {
            s.calls()
                .lines()
                .filter(|l| l.starts_with("spend-request cancel"))
                .count()
        };
        let before = cancels(&stand_in);
        let mut waiting = Some(start_tool(&client, "purchase_request", purchase(1_000)));
        let (request, ..) = card(&trek, cx, &id, &mut waiting).await;
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Deny, cx));
        let no = finished(cx, waiting.unwrap()).await.unwrap_err();
        assert!(
            no.contains("didn't approve") && no.contains("another way"),
            "{no}"
        );
        trek.wait(cx, "the cancel", |_| cancels(&stand_in) > before)
            .await;

        // Allowed on the card, but the presence check said no: canceled too.
        trek_app::presence::set_stand_in(false);
        let before = cancels(&stand_in);
        let mut waiting = Some(start_tool(&client, "purchase_request", purchase(1_000)));
        let (request, ..) = card(&trek, cx, &id, &mut waiting).await;
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
        let no = finished(cx, waiting.unwrap()).await.unwrap_err();
        assert!(no.contains("wasn't approved"), "{no}");
        trek.wait(cx, "the cancel", |_| cancels(&stand_in) > before)
            .await;
        trek_app::presence::set_stand_in(true);

        // Link's buffer takes it over Trek's limit: canceled before the card.
        stand_in.buffer(4_500);
        let no = tool(cx, &client, "purchase_request", purchase(1_000))
            .await
            .unwrap_err();
        assert!(no.contains("$50.00"), "{no}");
        stand_in.buffer(0);

        // Link's own answers: denied in the app, or the bank wants something.
        for (status, words) in [
            ("denied", "denied"),
            ("requires_action", "Your bank wants you to sign in again."),
            ("failed", "insufficient_funds"),
        ] {
            stand_in.link_answers(status);
            let mut waiting = Some(start_tool(&client, "purchase_request", purchase(500)));
            let (request, ..) = card(&trek, cx, &id, &mut waiting).await;
            trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
            let said = text_of(&finished(cx, waiting.unwrap()).await.unwrap());
            assert!(said.contains(words), "{status}: {said}");
            assert!(!said.contains("browser_fill_payment"), "{said}");
        }

        // The day's limit counts what was approved and not ended at Link: the $12.34 alone.
        let status = text_of(&tool(cx, &client, "link_status", json!({})).await.unwrap());
        assert!(status.contains("$12.34 of $100.00 used today"), "{status}");

        never_ran_what_trek_never_runs(&stand_in.calls());
        assert!(!stand_in.overlapped(), "two link-cli calls ran at once");
        assert!(kept().contains(&stand_in.last_refresh()));
    });
}

/// Trek open with Link connected and `limits` set, a thread that has run once, and the channel its
/// session reaches Trek's Link tools by.
async fn connected(
    cx: &mut TestAppContext,
    limits: limits::Limits,
) -> (Trek, String, trek_ipc::Client, StandIn) {
    fresh_books();
    let stand_in = stand_in_link();
    link::forget_session();
    sign_in(&stand_in);
    trek_app::presence::set_stand_in(true);
    let trek = open_with(cx, |s| {
        s.payments.link = true;
        s.payments.link_limits = Some(limits);
        s.permissions.full_access_unlocked = true;
    });
    let id = trek.send(cx, "hello");
    trek.wait_done(cx, &id, RunState::Idle).await;
    let mock = common::mock();
    let (_, key) = trek.update(cx, |ws, _| ws.session_mcp(&mock, Some(&id)));
    let client = trek.read(cx, |ws, _| ws.ipc.as_ref().unwrap().client(&key.unwrap()));
    (trek, id, client, stand_in)
}

/// A purchase of `amount` the user approves: Trek's id for it.
async fn approved(
    cx: &mut TestAppContext,
    trek: &Trek,
    id: &str,
    client: &trek_ipc::Client,
    amount: i64,
) -> String {
    let mut waiting = Some(start_tool(client, "purchase_request", purchase(amount)));
    let (request, ..) = card(trek, cx, id, &mut waiting).await;
    trek.update(cx, |ws, cx| ws.respond(id, &request, Decision::Allow, cx));
    let said = text_of(&finished(cx, waiting.unwrap()).await.unwrap());
    let at = said.find("trek_").expect(&said);
    said[at..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}

#[test]
fn what_trek_approved_counts_past_any_number_of_refused_requests() {
    let _one = one_at_a_time();
    run(async |cx| {
        let limits = limits::make("USD", 5_000, 6_000, 30_000).unwrap();
        let (trek, id, client, _stand_in) = connected(cx, limits).await;
        approved(cx, &trek, &id, &client, 4_000).await;
        // A thousand refused requests' worth of lines (each adds two), past what a read hands back.
        for _ in 0..audit::MAX_READ + 100 {
            audit::append(audit::Event {
                kind: Some(audit::Kind::Refused),
                detail: "over Trek's limit".into(),
                ..Default::default()
            })
            .unwrap();
        }
        let no = tool(cx, &client, "purchase_request", purchase(4_000))
            .await
            .unwrap_err();
        assert!(no.contains("daily limit"), "{no}");
        let status = text_of(&tool(cx, &client, "link_status", json!({})).await.unwrap());
        assert!(status.contains("$40.00 of $60.00 used today"), "{status}");
    });
}

#[test]
fn a_deleted_or_edited_audit_log_gives_no_spend_back() {
    let _one = one_at_a_time();
    run(async |cx| {
        let limits = limits::make("USD", 5_000, 6_000, 30_000).unwrap();
        let (trek, id, client, _stand_in) = connected(cx, limits).await;
        let purchase_id = approved(cx, &trek, &id, &client, 4_000).await;

        // Deleted: Trek's limits still count the $40.00.
        std::fs::remove_file(audit::file()).unwrap();
        let no = tool(cx, &client, "purchase_request", purchase(4_000))
            .await
            .unwrap_err();
        assert!(no.contains("daily limit"), "{no}");

        // A line written outside Trek saying Link denied it: nothing given back either.
        let forged = json!({ "at": chrono::Utc::now().timestamp_millis(), "kind": "purchase-outcome",
            "detail": "denied", "purchase": { "id": purchase_id } });
        let mut log = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(audit::file())
            .unwrap();
        std::io::Write::write_all(&mut log, format!("{forged}\n").as_bytes()).unwrap();
        let no = tool(cx, &client, "purchase_request", purchase(4_000))
            .await
            .unwrap_err();
        assert!(no.contains("daily limit"), "{no}");
    });
}

#[test]
fn purchases_waiting_on_their_card_count_and_the_limits_hold_when_the_user_approves() {
    let _one = one_at_a_time();
    run(async |cx| {
        let limits = limits::make("USD", 5_000, 6_000, 30_000).unwrap();
        let (trek, id, client, stand_in) = connected(cx, limits).await;

        // One card up: a second purchase that would take the day over the limit isn't asked.
        let mut first = Some(start_tool(&client, "purchase_request", purchase(4_000)));
        let (request, ..) = card(&trek, cx, &id, &mut first).await;
        let creates = stand_in.count("spend-request create");
        let no = tool(cx, &client, "purchase_request", purchase(4_000))
            .await
            .unwrap_err();
        assert!(no.contains("daily limit"), "{no}");
        assert_eq!(stand_in.count("spend-request create"), creates);

        // The user lowers the limits while the card waits: approving it then doesn't spend.
        let lower = limits::make("USD", 3_000, 3_000, 30_000).unwrap();
        trek.update(cx, |ws, _| ws.settings.payments.link_limits = Some(lower));
        let cancels = stand_in.count("spend-request cancel");
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
        let no = finished(cx, first.unwrap()).await.unwrap_err();
        assert!(no.contains("Trek's limit"), "{no}");
        assert!(!audit_kinds().contains(&audit::Kind::PurchaseApproved));
        assert_eq!(stand_in.count("spend-request request-approval"), 0);
        trek.wait(cx, "the cancel", |_| {
            stand_in.count("spend-request cancel") > cancels
        })
        .await;

        // Within them, it goes through.
        approved(cx, &trek, &id, &client, 2_500).await;
    });
}

#[test]
fn a_cancel_link_refuses_gives_nothing_back() {
    let _one = one_at_a_time();
    run(async |cx| {
        let limits = limits::make("USD", 5_000, 6_000, 30_000).unwrap();
        let (trek, id, client, stand_in) = connected(cx, limits).await;
        let purchase_id = approved(cx, &trek, &id, &client, 4_000).await;
        stand_in.refuse_cancels();
        let mut canceling = Some(start_tool(
            &client,
            "purchase_cancel",
            json!({ "purchase": purchase_id }),
        ));
        let (request, title, _) = card(&trek, cx, &id, &mut canceling).await;
        assert!(title.starts_with("Cancel the purchase"), "{title}");
        trek.update(cx, |ws, cx| ws.respond(&id, &request, Decision::Allow, cx));
        let no = finished(cx, canceling.unwrap()).await.unwrap_err();
        assert!(no.contains("didn't cancel"), "{no}");
        let status = text_of(&tool(cx, &client, "link_status", json!({})).await.unwrap());
        assert!(status.contains("$40.00 of $60.00 used today"), "{status}");
        assert!(
            !audit_text().contains("canceled"),
            "no outcome Link didn't give"
        );
    });
}

#[test]
fn limits_saved_before_count_for_nothing_once_newer_ones_are_saved() {
    let _one = one_at_a_time();
    run(async |_| {
        let higher = limits::make("USD", 50_000, 100_000, 300_000).unwrap();
        assert_eq!(limits::verified(Some(&higher)), Some(higher.clone()));
        let lower = limits::make("USD", 5_000, 10_000, 30_000).unwrap();
        assert_eq!(limits::verified(Some(&lower)), Some(lower.clone()));
        assert!(lower.made > higher.made, "each save is newer than the last");
        // The higher ones, copied back into the settings file: not Trek's any more.
        assert_eq!(limits::verified(Some(&higher)), None);
        assert_eq!(limits::verified(Some(&lower)), Some(lower.clone()));
    });
}

#[test]
fn link_runs_only_when_needed_in_a_folder_only_trek_reads() {
    let _one = one_at_a_time();
    run(async |cx| {
        let limits = limits::make("USD", 5_000, 6_000, 30_000).unwrap();
        let (_trek, _id, client, stand_in) = connected(cx, limits).await;

        // Link's folder is Trek's alone, even if something opened it up.
        let root = trek_core::paths::data_dir().join("link");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o755)).unwrap();
        link::account().unwrap();
        let mode = std::fs::metadata(&root).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "{mode:o}");
        assert!(
            nothing_left_on_disk().is_empty(),
            "{:?}",
            nothing_left_on_disk()
        );

        // An agent asking again and again doesn't make Trek write its sign-in out each time.
        let before = stand_in.count("user-info retrieve");
        for _ in 0..3 {
            let status = text_of(&tool(cx, &client, "link_status", json!({})).await.unwrap());
            assert!(status.contains("visa ····4242"), "{status}");
        }
        assert_eq!(stand_in.count("user-info retrieve"), before + 1);
        assert_eq!(stand_in.count("payment-methods list"), 1);
    });
}
