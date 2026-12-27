//! Saved passwords in the Browser (macOS and Linux): Trek offers to fill the passwords it keeps
//! (`trek_passkeys::vault`) and to save the ones the user signs in with.
//!
//! `passwords.js` runs in a content world of Trek's own (`TrekPasswords`), the only place its
//! native handler (`trekPasswords`) exists, in every frame: it says when the page, or a frame in
//! it, has a sign-in's fields (in its open shadow roots too), and what the user sent. The origin
//! of every message is WebKit's (`WKFrameInfo`), never the page's word. A frame's sign-in (Apple's
//! inside App Store Connect) is its own origin's: saved under it, and offered only what
//! `vault::fills` lets that origin take, never the page's around it. A frame names its document
//! by a key of its own making, kept with WebKit's frame, and a fill goes into that document alone.
//!
//! Nothing is filled by itself. When Trek keeps a password the page or a frame may take
//! (`vault::fills`: the exact origin, or the same site over https), a key shows in the toolbar
//! (`browser-password-offer`); pressing it opens Trek's bar with the accounts (for a frame, naming
//! the frame's site and the page it sits on), and the one picked is filled after Touch ID or the
//! account password confirms it, and only if the page (and the frame's document) is still the one
//! it was offered for. The toolbar and the bar are Trek's own: a page can't see or press them, and
//! neither can an agent's browser tools. While a password Trek filled is in a page (or a frame
//! of it), an agent's `browser_eval` there asks the user every time, whatever the thread's access
//! (`agent.rs`).
//!
//! An agent may ask Trek to fill one field (`browser_fill_secret`, `agent_fill` here): a login of
//! this vault, or a password manager's reference (`workspace::secret_use`). It goes the same way,
//! after the user's yes, and the agent never reads it.
//!
//! A script an agent ran in a page could leave a listener for what Trek fills in later, or reach
//! from its tab into a window of the same site that the page opened (or was opened by). So a page
//! is filled only when no agent's script has run in it, nor in another tab of its site since it
//! loaded ([`State::reached_by_script`]). A window the page opened is reached through it for as
//! long as it's open, so while a script has run in any of them, only one left alone and loaded
//! afresh is filled ([`Taint`]). What a script left in the site's own storage Trek can't see: the
//! card for an agent's fill says that one ran there ([`script_ran_at`]), and no grant covers it.
//!
//! After the user sends a password Trek doesn't keep (or keeps another for that account), the
//! bar offers to save or update it, under the origin of the page or frame it was sent from. Not
//! while an agent is driving the Browser: what it types is the agent's, not the user's to keep.
//!
//! What is kept, offered, asked and refused is here. How Trek reaches a page is the system's own
//! part, `native` (`passwords/macos.rs`, `passwords/linux.rs`; `passwords/none.rs` where there's
//! none yet).
//!
//! Linux: the user confirms a fill with their computer's password (polkit), which then holds for
//! [`CONFIRMED_FOR`]; showing, copying, changing and exporting a password ask each time. Where the computer has no keyring to keep the
//! passwords' key in, or no way to ask, nothing is kept, offered or filled, and Settings says why
//! ([`why_off`]). A locked keyring is opened by the user's own click alone, never for a page
//! ([`is_shut`]).

// Elsewhere only the tests build this: it is the Mac's and Linux's.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

#[cfg(any(target_os = "macos", target_os = "linux"))]
use super::asks::{Above, BAR_HEIGHT, BAR_SETTLES};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use super::{BrowserPanel, bar};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use crate::assets::Lucide;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use crate::scale::to_rems;
#[cfg(any(target_os = "macos", target_os = "linux"))]
use gpui_kit::component::button::{Button, ButtonVariants as _};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use gpui_kit::*;
use serde_json::Value;
#[cfg(all(any(target_os = "macos", target_os = "linux"), feature = "shots"))]
use serde_json::json;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use trek_i18n::{Said, said, t};
use trek_passkeys::vault::{Entry, Fill};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use trek_passkeys::vault::{Saved, Vault};
use zeroize::Zeroizing;

// How each system reaches a page: Trek's script in, what it says out, and a line run there.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod none;
#[cfg(target_os = "linux")]
use linux as native;
#[cfg(target_os = "macos")]
use macos as native;
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
use none as native;

const JS: &str = include_str!("passwords.js");
const WORLD: &str = "TrekPasswords";
const HANDLER: &str = "trekPasswords";

/// How long a sign-in's first step (the account alone) is remembered for its second.
const USERNAME_KEPT: Duration = Duration::from_secs(300);

/// Whether new views offer to save and fill passwords: the user's setting.
static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
    if !on {
        confirmations().take();
    }
}

/// How long the user's own password, given for one fill, holds for the next (Linux, where giving it
/// means typing it).
const CONFIRMED_FOR: Duration = Duration::from_secs(300);

/// When the user last confirmed a fill, by the clock that never goes back and by the day's: the
/// first may stand still while the computer sleeps.
type Confirmed = (Instant, std::time::SystemTime);

fn confirmations() -> std::sync::MutexGuard<'static, Option<Confirmed>> {
    static AT: std::sync::Mutex<Option<Confirmed>> = std::sync::Mutex::new(None);
    AT.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Whether a confirmation given `at` still holds at `now`.
fn holds_still(at: Confirmed, now: Confirmed) -> bool {
    now.0.saturating_duration_since(at.0) < CONFIRMED_FOR
        && now.1.duration_since(at.1).is_ok_and(|d| d < CONFIRMED_FOR)
}

/// Whether a fill now asks for nothing more (never on a Mac, where Touch ID is a touch).
fn confirmed_lately() -> bool {
    cfg!(target_os = "linux")
        && confirmations()
            .is_some_and(|at| holds_still(at, (Instant::now(), std::time::SystemTime::now())))
}

/// Have the user confirm a fill, for `reason`. Waits on them: never on the main thread.
fn confirm_fill(reason: &str) -> Result<(), trek_passkeys::KeyError> {
    if confirmed_lately() {
        return Ok(());
    }
    let auth = trek_passkeys::platform()
        .ok_or_else(|| trek_passkeys::KeyError::Failed(said!("passwords-cannot-ask")))?;
    auth.verify(reason)?;
    if cfg!(target_os = "linux") && ENABLED.load(Ordering::Relaxed) {
        *confirmations() = Some((Instant::now(), std::time::SystemTime::now()));
    }
    Ok(())
}

/// How the bar says the user confirms a fill.
fn confirms() -> String {
    if confirmed_lately() {
        t!("browser-password-fill-lately")
    } else if asks_an_administrator() {
        t!("browser-password-fill-admin")
    } else {
        t!("browser-password-fill-note")
    }
}

/// Whether it's an administrator's password that confirms it (Linux, for a Trek that wasn't
/// installed as a package).
pub(crate) fn asks_an_administrator() -> bool {
    #[cfg(target_os = "linux")]
    return trek_passkeys::polkit::asks_an_administrator();
    #[cfg(not(target_os = "linux"))]
    false
}

/// Run `f`, which may wait for the user (the desktop asking for the keyring's password), on a
/// thread of its own: the shared ones are for work that ends by itself.
pub(crate) fn waits<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> async_channel::Receiver<T> {
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(f());
    });
    rx
}

/// A check's locked keyring.
#[cfg(feature = "shots")]
static SHUT: AtomicBool = AtomicBool::new(false);

/// Whether reading the kept passwords now would have the desktop ask for the keyring's password: a
/// page never brings that up, the user's own click does. Not for the main thread.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(crate) fn is_shut() -> bool {
    #[cfg(feature = "shots")]
    if SHUT.load(Ordering::Relaxed) {
        return true;
    }
    Vault::default().is_shut()
}

/// What a check has [`why_off`] say.
#[cfg(feature = "shots")]
static NOWHERE: std::sync::Mutex<Option<Said>> = std::sync::Mutex::new(None);

/// Why this computer can't have saved passwords, in plain words; `None` where it can. Asks the
/// keyring and polkit (never anything on the screen), so not on the main thread.
pub(crate) fn why_off() -> Option<Said> {
    #[cfg(feature = "shots")]
    if let Some(why) = NOWHERE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
    {
        return Some(why);
    }
    #[cfg(target_os = "linux")]
    {
        /// Fine once is fine for this run; what's missing may be started meanwhile.
        static KNOWN: std::sync::Mutex<Option<(Instant, Option<Said>)>> =
            std::sync::Mutex::new(None);
        if let Some(why) = trek_passkeys::polkit::found_nothing_to_ask_with() {
            return Some(said!("passwords-off-here", why = why));
        }
        let mut known = KNOWN
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, why)) = known.as_ref()
            && (why.is_none() || at.elapsed() < Duration::from_secs(20))
        {
            return why.clone();
        }
        let why = if !trek_core::keychain::has_place() {
            Some(said!(
                "passwords-off-here",
                why = said!("passwords-no-keyring")
            ))
        } else if trek_core::paths::isolated() {
            None
        } else {
            trek_passkeys::polkit::can_ask()
                .err()
                .map(|why| said!("passwords-off-here", why = why))
        };
        *known = Some((Instant::now(), why.clone()));
        why
    }
    #[cfg(not(target_os = "linux"))]
    None
}

/// Whether the page at `address` is at `origin`.
#[cfg(any(target_os = "linux", test))]
fn tab_is_at(address: &str, origin: &str) -> bool {
    trek_passkeys::text::web_origin(address).as_deref() == Some(origin)
}

/// Which of the pages sharing a handler (by their addresses, "" where that isn't known) a frame
/// could be in, whose page is at `origin` by the frame's script. A page with no site of its own
/// (`blob:`, or blank) may have its maker's origin, so it could be any.
#[cfg(any(target_os = "linux", test))]
fn pages_around(origin: &str, addresses: &[&str]) -> Vec<usize> {
    let could = addresses.iter().enumerate().filter(|(_, address)| {
        trek_passkeys::text::web_origin(address).is_none_or(|its| its == origin)
    });
    could.map(|(i, _)| i).collect()
}

/// A document's key as Trek's script says it: 32 hex digits, or nothing.
fn document_key(said: &Value) -> Option<String> {
    let key = said.as_str()?;
    (key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit())).then(|| key.to_string())
}

/// A frame's document key in a message from Trek's script there.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn frame_key(body: &str) -> Option<String> {
    let msg: Value = serde_json::from_str(body).ok()?;
    document_key(&msg["frame"])
}

/// Give view `wv` (tab `tab`) Trek's saved passwords, before it loads its first page.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub fn install(wv: &wry::WebView, tab: u64, tx: async_channel::Sender<super::Msg>) {
    // Off: Trek keeps and offers nothing, and the script reads nothing the user sends. It is there
    // all the same, for what an agent asks Trek to fill, and to say what Trek filled.
    let keep = format!(
        "globalThis.__trekKeep = {};",
        ENABLED.load(Ordering::Relaxed)
    );
    native::install(wv, tab, [keep.as_str(), JS], tx);
}

/// Fill `username` and `password` into the page `wv` shows, in Trek's world, if it is still at
/// `origin`: or into frame `at` (the engine's frame and its document's key), if that frame still holds
/// that document at `origin`. The script's answer: `filled`, `username` (a first step: the
/// account only), `moved` (the page or frame went elsewhere) or `none` (no field to fill).
fn fill(
    wv: &wry::WebView,
    at: Option<(&native::Frame, &str)>,
    origin: &str,
    username: &str,
    password: &str,
) -> async_channel::Receiver<String> {
    // The values go as the call's arguments, never into the script's text.
    native::in_world(
        wv,
        at.map(|(info, _)| info),
        "return globalThis.__trekFill ? globalThis.__trekFill(o, u, p, k) : 'none';",
        &[
            ("o", origin),
            ("u", username),
            ("p", password),
            ("k", at.map_or("", |(_, key)| key)),
        ],
    )
}

/// Fill the field `r` names for an agent with `value` (and where else the form may be sent, as the
/// user was told), or (with none) ask whether Trek could: the script's answer (`passwords.js`,
/// `__trekFillRef`). `frame`: the frame from another site the field is in, where the script then
/// runs, held to that frame's own `origin` and `document`.
fn fill_ref(
    wv: &wry::WebView,
    frame: Option<&super::frames::Frame>,
    origin: &str,
    r: &str,
    field: &str,
    value: Option<(&str, &str)>,
    document: &str,
) -> async_channel::Receiver<String> {
    let (value, sends) = value.unzip();
    let script = "return globalThis.__trekFillRef ? globalThis.__trekFillRef(o, r, k, go === 'yes' ? v : null, s, d, f) : 'none';";
    let args = [
        ("s", sends.unwrap_or_default()),
        ("d", document),
        ("o", origin),
        ("r", r),
        ("k", field),
        ("go", if value.is_some() { "yes" } else { "no" }),
        ("v", value.unwrap_or_default()),
        ("f", if frame.is_some() { "yes" } else { "no" }),
    ];
    match frame {
        None => native::in_world(wv, None, script, &args),
        Some(frame) => native::in_agents_frame(wv, frame, script, &args),
    }
}

/// Where an agent's fill goes: the front tab's page (its tab, origin and document), and the frame
/// from another site in it that holds the field, if one does, with the document that frame had
/// when Trek asked whether it could fill there.
pub(super) struct FillAt {
    pub page: (u64, String, u64),
    pub frame: Option<super::frames::Frame>,
    pub born: String,
}

impl FillAt {
    /// The origin the value goes to: the frame's, or the page's.
    pub fn origin(&self) -> &str {
        self.frame
            .as_ref()
            .map_or(self.page.1.as_str(), |f| f.origin.as_str())
    }
}

/// Tell tab `wv`'s page script that an agent ran a script in this document. Its answer is `filled`
/// when the document holds something Trek filled in.
fn mark_scripted(wv: &wry::WebView) -> async_channel::Receiver<String> {
    native::in_world(
        wv,
        None,
        "return globalThis.__trekScripted ? globalThis.__trekScripted() : 'none';",
        &[],
    )
}

/// Whether the document `wv` shows holds something Trek filled in (`filled`), by its own account: a
/// page the back/forward cache brings back says so before the panel has heard.
fn holds(wv: &wry::WebView) -> async_channel::Receiver<String> {
    native::in_world(
        wv,
        None,
        "return globalThis.__trekHolds ? globalThis.__trekHolds() : 'none';",
        &[],
    )
}

/// What a tab's page said about its fields, and what Trek could fill there.
#[derive(Default)]
pub(super) struct TabPasswords {
    /// The page's origin, as WebKit gave it with the last message.
    origin: String,
    password_field: bool,
    username_field: bool,
    /// Trek keeps passwords, and the keyring with their key is locked: whether one is for this
    /// page is known once the user unlocks it.
    shut: bool,
    /// The passwords Trek keeps that this page may take.
    pub(super) offers: Vec<(Entry, Fill)>,
    /// Sign-ins' first steps, the page's and its frames': each origin's last account alone, and
    /// when (the newest last).
    usernames: Vec<(String, String, Instant)>,
    /// Trek filled a password into this page (until it navigates): an agent's script there
    /// asks the user every time.
    pub(super) filled: bool,
    /// What Trek filled is a purchase the user approved (`payments`): placing that order doesn't
    /// ask again, if it's the next thing the agent does here.
    pub(super) paid: bool,
    /// The user names Trek filled for an agent: kept out of its answers while this page is here.
    /// (Not for longer, as passwords are: a user name is in half of a site's addresses.)
    names: Vec<Zeroizing<String>>,
    /// An agent ran a script in this page: it could have left a listener for what Trek fills
    /// in, so Trek fills only after a reload.
    scripted: bool,
    /// When the page's document began (its own clock, in Trek's world; ms since 1970).
    born: u64,
    /// The fields Trek filled for an agent: each one's ref, and the reference it came from.
    agent_fields: Vec<(String, String)>,
    /// Pages in other tabs an agent ran a script in while this page was there, whose records
    /// went since (`MAX_SCRIPTS`): the tab and origin of each ("": any site). A frame of that
    /// site in this page is one such a script could have reached (`scripted_beside_frame`).
    beside: Vec<(u64, String)>,
    /// The origins of the frames from other sites in this page that Trek filled a sign-in into:
    /// a page of such a frame's site in another tab can reach into the frame, as it could into
    /// a page of its own site (`filled_within_reach`).
    filled_frames: Vec<String>,
    /// The frames in this page that have a sign-in's fields, by what each one's own script said
    /// (the newest last).
    frames: Vec<FrameSignIn>,
}

impl TabPasswords {
    /// What frame `key`'s script said of its sign-in's fields, kept unless the frame is the page
    /// before's (it began before this page did). Whether that's news: a frame Trek didn't know,
    /// or fields it didn't have.
    fn frame_said(
        &mut self,
        key: &str,
        origin: String,
        info: Option<native::Frame>,
        (password_field, username_field): (bool, bool),
        born: u64,
    ) -> bool {
        if born < self.born {
            return false;
        }
        match self.frames.iter_mut().find(|f| f.key == key) {
            Some(f) => {
                if info.is_some() {
                    f.info = info;
                }
                if (f.password_field, f.username_field) == (password_field, username_field) {
                    return false;
                }
                f.password_field = password_field;
                f.username_field = username_field;
            }
            None => {
                self.frames.push(FrameSignIn {
                    key: key.to_string(),
                    origin,
                    info,
                    password_field,
                    username_field,
                    born,
                    offers: vec![],
                });
                if self.frames.len() > MAX_FRAMES {
                    let at = self.frames.iter().position(|f| !f.password_field);
                    self.frames.remove(at.unwrap_or(0));
                }
            }
        }
        true
    }

    /// Whether frame `key`, at `origin`, told Trek of its sign-in in this page.
    fn knows_frame(&self, key: &str, origin: &str) -> bool {
        self.frames
            .iter()
            .any(|f| f.key == key && f.origin == origin)
    }

    /// What Trek reads offers for: the page's origin, when it has a sign-in's field, and each
    /// frame's that has one (its key and origin). The rest offer nothing from now.
    fn wants_offers(&mut self, on: bool) -> (Option<String>, Vec<(String, String)>) {
        let page =
            (on && (self.password_field || self.username_field)).then(|| self.origin.clone());
        if page.is_none() {
            self.offers.clear();
        }
        let mut frames = vec![];
        for f in &mut self.frames {
            match on && (f.password_field || f.username_field) {
                true => frames.push((f.key.clone(), f.origin.clone())),
                false => f.offers.clear(),
            }
        }
        (page, frames)
    }

    /// The offers read for what `wants_offers` named, in its order: each to the page or frame it
    /// was read for, if that is still at the same origin.
    fn take_offers(
        &mut self,
        page: Option<String>,
        frames: Vec<(String, String)>,
        found: Vec<Vec<(Entry, Fill)>>,
    ) {
        let mut found = found.into_iter();
        if let Some(origin) = page {
            let offers = found.next().unwrap_or_default();
            if self.origin == origin {
                self.offers = offers;
            }
        }
        for (key, origin) in frames {
            let offers = found.next().unwrap_or_default();
            if let Some(f) = self
                .frames
                .iter_mut()
                .find(|f| f.key == key && f.origin == origin)
            {
                f.offers = offers;
            }
        }
    }

    /// Offer nothing more here, in the page or its frames, until Trek reads again.
    #[cfg(feature = "shots")]
    pub(super) fn forget_offers(&mut self) {
        self.offers.clear();
        for f in &mut self.frames {
            f.offers.clear();
        }
    }
}

/// A sign-in in a frame of a tab's page: Apple's inside App Store Connect, a shop's provider. Its
/// passwords are its own origin's, never the page's around it.
pub(super) struct FrameSignIn {
    /// Its document's key (`passwords.js`): a fill names it, and no other document takes it.
    key: String,
    /// Its origin, as WebKit gave it.
    origin: String,
    /// The engine's frame, to fill in (none in tests).
    info: Option<native::Frame>,
    password_field: bool,
    username_field: bool,
    /// When its document began (its own clock, ms since 1970).
    born: u64,
    /// The passwords Trek keeps that it may take (`vault::fills`, with the frame's origin).
    offers: Vec<(Entry, Fill)>,
}

/// The most frames with a sign-in a page keeps: past that the oldest goes, one with no password
/// field (a newsletter's email box) first.
const MAX_FRAMES: usize = 8;

/// Where the toolbar's key offers to fill: the page's own sign-in, or a frame's.
pub(super) struct Offered {
    /// The origin the passwords are for.
    pub origin: String,
    /// For a frame: its key, and the page around it.
    pub frame: Option<(String, String)>,
    pub offers: Vec<(Entry, Fill)>,
}

/// A page an agent ran a script in.
struct Script {
    tab: u64,
    /// The page's origin ("" when Trek didn't know it: it counts for every site).
    origin: String,
    /// When that page went (ms since 1970); `None` while it's open.
    until: Option<u64>,
}

impl Script {
    /// Whether it was in another tab while tab `tab`'s page `t` was there.
    fn beside(&self, tab: u64, t: &TabPasswords) -> bool {
        self.tab != tab && self.until.is_none_or(|u| t.born <= u)
    }

    /// Whether it could have left something in tab `tab`'s page `t`: a page of the same site that
    /// was there while this one was.
    fn reached(&self, tab: u64, t: &TabPasswords) -> bool {
        self.beside(tab, t) && (self.origin.is_empty() || same_site(&self.origin, &t.origin))
    }
}

/// The most origins a page keeps of scripts that ran beside it and were forgotten since: past
/// that, one counts for every site.
const MAX_BESIDE: usize = 32;

/// A script ran in a window of `group`: a window that opened another can reach into it whatever
/// either loads since, if they're of the same site by then. So what it left may be in any of them.
struct Taint {
    group: u64,
    /// The origin it ran at ("": unknown, so any).
    origin: String,
}

/// The sites an agent ran a script at since Trek opened, by origin.
static SCRIPT_SITES: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// Whether an agent ran a script at `origin`, or another of its site, since Trek opened: it could
/// have left something in what the site keeps in the browser, which a reload doesn't clear.
fn script_ran_at(origin: &str) -> bool {
    SCRIPT_SITES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|o| same_site(o, origin))
}

fn same_site(a: &str, b: &str) -> bool {
    a == b || trek_passkeys::vault::fills(a, b).is_some()
}

/// The most pages with a script Trek remembers after they went.
const MAX_SCRIPTS: usize = 400;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The bar's question. `origin` is the sign-in's: the page's, or a frame's; `within`, for a frame,
/// is the page around it.
pub(super) enum BarAsk {
    /// Which account to fill (`offers`, as the tab had them when the key was pressed); `frame`:
    /// the key of the frame's document it goes into.
    Fill {
        tab: u64,
        origin: String,
        within: Option<String>,
        frame: Option<String>,
        offers: Vec<(Entry, Fill)>,
    },
    /// Save the password the user just sent (`update`: Trek keeps another for that account).
    Save {
        tab: u64,
        origin: String,
        within: Option<String>,
        username: String,
        password: Zeroizing<String>,
        update: bool,
    },
    /// The user said yes: Touch ID is up (filling), or the save is under way.
    Busy {
        tab: u64,
        origin: String,
        within: Option<String>,
    },
    /// An agent ran a script in the page (or, for a frame, at the frame's site in another tab):
    /// fill after a reload. `windows`: or in one that it opened, or that opened it, still open;
    /// those have to close first.
    Reload {
        tab: u64,
        origin: String,
        within: Option<String>,
        windows: bool,
    },
}

impl BarAsk {
    fn tab(&self) -> u64 {
        match self {
            BarAsk::Fill { tab, .. }
            | BarAsk::Save { tab, .. }
            | BarAsk::Busy { tab, .. }
            | BarAsk::Reload { tab, .. } => *tab,
        }
    }

    fn origin(&self) -> &str {
        match self {
            BarAsk::Fill { origin, .. }
            | BarAsk::Save { origin, .. }
            | BarAsk::Busy { origin, .. }
            | BarAsk::Reload { origin, .. } => origin,
        }
    }

    fn within(&self) -> Option<&str> {
        match self {
            BarAsk::Fill { within, .. }
            | BarAsk::Save { within, .. }
            | BarAsk::Busy { within, .. }
            | BarAsk::Reload { within, .. } => within.as_deref(),
        }
    }
}

/// What Trek filled, by tab (a tab's number is never used again in a run).
type Filled = std::sync::Arc<std::sync::Mutex<HashMap<u64, Vec<Zeroizing<String>>>>>;

/// The panel's saved-password state.
#[derive(Default)]
pub(super) struct State {
    /// The desktop is asking for the keyring's password.
    unlocking: bool,
    pub(super) tabs: HashMap<u64, TabPasswords>,
    bar: Option<(BarAsk, Instant)>,
    /// The passwords Trek filled into each tab, kept until Trek quits: no agent tool's answer
    /// carries one (`password_redact`), whatever page, or tab, shows it by then.
    filled_secrets: Filled,
    /// The pages agents ran scripts in.
    scripts: Vec<Script>,
    /// The windows that can reach each other: each open tab a page opened, and the one it did it
    /// from, by the number of the first of them.
    groups: HashMap<u64, u64>,
    /// When a window of each group last closed (ms since 1970).
    closed: HashMap<u64, u64>,
    taints: Vec<Taint>,
    /// The tabs whose offers Trek is reading now, and whether to read once more after (something
    /// was said meanwhile).
    reading: HashMap<u64, bool>,
}

impl State {
    /// A Browser's own, with what was filled in the ones before it: closing the Browser and
    /// opening it again doesn't make a password the agent's.
    pub(super) fn of_this_run() -> Self {
        static FILLED: std::sync::LazyLock<Filled> = std::sync::LazyLock::new(Filled::default);
        Self {
            filled_secrets: FILLED.clone(),
            ..Self::default()
        }
    }

    fn filled(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Vec<Zeroizing<String>>>> {
        self.filled_secrets
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// An agent's script ran in tab `tab`'s page.
    fn script_ran(&mut self, tab: u64) {
        let entry = self.tabs.entry(tab).or_default();
        entry.scripted = true;
        let origin = entry.origin.clone();
        if !origin.is_empty() {
            SCRIPT_SITES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(origin.clone());
        }
        let group = self.group(tab);
        if !self
            .taints
            .iter()
            .any(|t| t.group == group && t.origin == origin)
        {
            self.taints.push(Taint {
                group,
                origin: origin.clone(),
            });
        }
        match self
            .scripts
            .iter_mut()
            .find(|s| s.tab == tab && s.until.is_none())
        {
            Some(s) => s.origin = origin,
            None => self.scripts.push(Script {
                tab,
                origin,
                until: None,
            }),
        }
        if self.scripts.len() > MAX_SCRIPTS
            && let Some(i) = self.scripts.iter().position(|s| s.until.is_some())
        {
            // The pages it could have reached that are still open keep what it meant for them:
            // the page itself, and a frame of the script's site in it.
            let gone = self.scripts.remove(i);
            for (tab, t) in &mut self.tabs {
                t.scripted |= gone.reached(*tab, t);
                if !gone.beside(*tab, t) || t.beside.iter().any(|(_, o)| *o == gone.origin) {
                    continue;
                }
                if t.beside.len() >= MAX_BESIDE {
                    t.beside.clear();
                    t.beside.push((gone.tab, String::new()));
                } else {
                    t.beside.push((gone.tab, gone.origin.clone()));
                }
            }
        }
    }

    fn group(&self, tab: u64) -> u64 {
        self.groups.get(&tab).copied().unwrap_or(tab)
    }

    /// A page in tab `opener` opened tab `tab`.
    fn opened(&mut self, opener: u64, tab: u64) {
        let group = self.group(opener);
        self.groups.insert(opener, group);
        self.groups.insert(tab, group);
    }

    /// Tab `tab` closed.
    fn tab_closed(&mut self, tab: u64, now: u64) {
        let group = self.group(tab);
        self.groups.remove(&tab);
        if self.groups.values().any(|g| *g == group) {
            self.closed.insert(group, now);
        } else {
            self.closed.remove(&group);
            self.taints.retain(|t| t.group != group);
        }
    }

    /// Whether the other windows of tab `tab`'s group have to close before Trek fills it: its
    /// page, or the frame at `frame` in it.
    fn shares_a_script(&self, tab: u64, frame: Option<&str>) -> bool {
        !self.windows_beside(tab).is_empty()
            && self.tabs.get(&tab).is_some_and(|t| {
                self.tainted(tab, t) || frame.is_some_and(|o| self.tainted_at(tab, t, o))
            })
    }

    /// The other open windows of tab `tab`'s group.
    fn windows_beside(&self, tab: u64) -> Vec<u64> {
        let group = self.group(tab);
        let mut out: Vec<u64> = self
            .groups
            .iter()
            .filter(|(t, g)| **g == group && **t != tab)
            .map(|(t, _)| *t)
            .collect();
        out.sort_unstable();
        out
    }

    /// Whether a script that ran in one of tab `tab`'s group could be in its page now.
    fn tainted(&self, tab: u64, t: &TabPasswords) -> bool {
        self.tainted_at(tab, t, &t.origin)
    }

    /// Whether a script that ran at `origin`'s site in one of tab `tab`'s group could be in page
    /// `t` now: in the page itself (`origin` the page's), or in a frame of that site in it. A
    /// window of the group at that site reaches into such a frame as into a page of its own.
    fn tainted_at(&self, tab: u64, t: &TabPasswords, origin: &str) -> bool {
        let group = self.group(tab);
        self.taints
            .iter()
            .any(|s| s.group == group && (s.origin.is_empty() || same_site(&s.origin, origin)))
            && (!self.windows_beside(tab).is_empty() || self.opened_beside(group, t))
    }

    /// Whether page `t` was there while another window of `group` was open: it began before the
    /// last of them closed.
    fn opened_beside(&self, group: u64, t: &TabPasswords) -> bool {
        self.closed.get(&group).is_some_and(|at| t.born <= *at)
    }

    /// Whether a script an agent ran could reach a frame at `origin` in tab `tab`'s page: one at
    /// that site in another tab while the page was there, or in a window of the page's group.
    fn frame_reached(&self, tab: u64, origin: &str) -> bool {
        !self.scripted_beside_frame(tab, origin).is_empty()
            || self
                .tabs
                .get(&tab)
                .is_some_and(|t| self.tainted_at(tab, t, origin))
    }

    /// Tab `tab`'s page said its first word. Alone in its group, with no script in it and begun
    /// after the last of the others closed, it starts the group afresh; a page that was there
    /// with them keeps what they may have left in its frames.
    fn page_began(&mut self, tab: u64) {
        let group = self.group(tab);
        let Some(t) = self.tabs.get(&tab) else {
            return;
        };
        if self.windows_beside(tab).is_empty()
            && !self.opened_beside(group, t)
            && !self.reached_by_script(tab)
        {
            self.taints.retain(|t| t.group != group);
        }
    }

    /// Tab `tab`'s page is going.
    fn page_went(&mut self, tab: u64, now: u64) {
        self.tabs.remove(&tab);
        for s in &mut self.scripts {
            if s.tab == tab && s.until.is_none() {
                s.until = Some(now);
            }
        }
    }

    /// Whether a script an agent ran could be in tab `tab`'s page: one that ran in it, or in a
    /// page of the same site in another tab while this one was there. Two windows of a site that
    /// one of them opened can reach into each other, so either could hold a listener.
    fn reached_by_script(&self, tab: u64) -> bool {
        let Some(t) = self.tabs.get(&tab) else {
            return false;
        };
        t.scripted || self.tainted(tab, t) || self.scripts.iter().any(|s| s.reached(tab, t))
    }

    /// The other tabs where an agent ran a script at the site of `origin` while tab `tab`'s page
    /// was there: what `reached_by_script` says of a page, for a frame of that site in it. A
    /// sign-in box framed by a shop is the same sign-in site a script next door could reach.
    fn scripted_beside_frame(&self, tab: u64, origin: &str) -> Vec<u64> {
        let Some(t) = self.tabs.get(&tab) else {
            return vec![];
        };
        let reaches = |o: &str| o.is_empty() || same_site(o, origin);
        let live = self.scripts.iter().filter(|s| s.beside(tab, t));
        let mut out: Vec<u64> = live
            .map(|s| (s.tab, s.origin.as_str()))
            // And those whose records went while this page stayed.
            .chain(t.beside.iter().map(|(tab, o)| (*tab, o.as_str())))
            .filter(|(_, o)| reaches(o))
            .map(|(tab, _)| tab)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The other tabs whose open page at the site of `origin` had an agent's script run in it:
    /// those to reload, with tab `tab`, before Trek fills a frame of that site in `tab`'s page.
    fn scripted_open_at(&self, tab: u64, origin: &str) -> Vec<u64> {
        let mut out: Vec<u64> = self
            .scripts
            .iter()
            .filter(|s| {
                s.tab != tab
                    && s.until.is_none()
                    && (s.origin.is_empty() || same_site(&s.origin, origin))
            })
            .map(|s| s.tab)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The other tabs whose open page could reach into tab `tab`'s.
    fn scripted_beside(&self, tab: u64) -> Vec<u64> {
        let Some(t) = self.tabs.get(&tab) else {
            return vec![];
        };
        let mut out: Vec<u64> = self
            .scripts
            .iter()
            .filter(|s| {
                s.tab != tab
                    && s.until.is_none()
                    && (s.origin.is_empty() || same_site(&s.origin, &t.origin))
            })
            .map(|s| s.tab)
            .collect();
        out.dedup();
        out
    }

    /// Whether a tab other than `tab`, whose page is at `origin` (empty: one that has none of its
    /// own, such as a blank popup with its opener's), holds something Trek filled and is of the
    /// same site: the page itself, or a frame in it that Trek filled (a sign-in box from
    /// `origin`'s site framed by a shop is as much within that site's reach as its own page).
    fn filled_within_reach(&self, tab: u64, origin: &str) -> bool {
        self.tabs.iter().any(|(id, t)| {
            *id != tab
                && t.filled
                && (origin.is_empty()
                    || t.origin.is_empty()
                    || same_site(&t.origin, origin)
                    || t.filled_frames.iter().any(|f| same_site(f, origin)))
        })
    }

    /// Trek filled a sign-in into a frame at `origin` in tab `tab`'s page.
    fn filled_in_frame(&mut self, tab: u64, origin: &str) {
        if let Some(t) = self.tabs.get_mut(&tab)
            && !t.filled_frames.iter().any(|f| f == origin)
        {
            t.filled = true;
            t.filled_frames.push(origin.to_string());
        }
    }

    /// Keep `value` to take it out of every agent tool's answer (`password_redact`).
    fn keep_out(&mut self, tab: u64, value: Zeroizing<String>) {
        let mut all = self.filled();
        let kept = all.entry(tab).or_default();
        if !kept.iter().any(|k| k.as_str() == value.as_str()) {
            kept.push(value);
        }
    }
}

/// What the toolbar's key offers on page `t`: a sign-in Trek keeps a password for, the first with
/// a password field of the page's own and its frames' (the newest frame first), else the first
/// with a user-name field alone. Frames only on a site's own page. A frame's offers are what
/// `vault::fills` gives the frame's own origin.
fn offered(t: &TabPasswords) -> Option<Offered> {
    let within = Some(t.origin.clone())
        .filter(|o| trek_passkeys::text::web_origin(o).as_deref() == Some(o.as_str()));
    let page = (!t.offers.is_empty() && (t.password_field || t.username_field)).then(|| {
        let page = Offered {
            origin: t.origin.clone(),
            frame: None,
            offers: t.offers.clone(),
        };
        (t.password_field, page)
    });
    let frames = t
        .frames
        .iter()
        .rev()
        .filter(|f| !f.offers.is_empty() && (f.password_field || f.username_field))
        .filter_map(|f| {
            let frame = Offered {
                origin: f.origin.clone(),
                frame: Some((f.key.clone(), within.clone()?)),
                offers: f.offers.clone(),
            };
            Some((f.password_field, frame))
        });
    let mut all: Vec<(bool, Offered)> = page.into_iter().chain(frames).collect();
    let at = all.iter().position(|(password, _)| *password).unwrap_or(0);
    (at < all.len()).then(|| all.swap_remove(at).1)
}

/// Whether a frame at `origin` sits in the page at `page` ("": not known yet) with no other
/// site's frame between: `ancestors` is its `location.ancestorOrigins`, its parent's first and the
/// page's last. Those between are the page's site or the frame's own; an opaque one ("null") is
/// neither.
fn framed_directly(ancestors: &Value, origin: &str, page: &str) -> bool {
    let Some(list) = ancestors.as_array() else {
        return false;
    };
    // Each a site's own origin as browsers write one: not "null", nor anything else.
    let web = |a: &str| trek_passkeys::text::web_origin(a).as_deref() == Some(a);
    let list: Vec<&str> = list.iter().filter_map(Value::as_str).collect();
    if list.len() != ancestors.as_array().map_or(0, Vec::len) || !list.iter().all(|a| web(*a)) {
        return false;
    }
    let Some((top, between)) = list.split_last() else {
        return false;
    };
    let page = if page.is_empty() { *top } else { page };
    same_site(top, page)
        && between
            .iter()
            .all(|a| same_site(a, origin) || same_site(a, page))
}

/// Whether an offer to save what the user sent at `origin` in tab `tab` (`framed`: in a frame)
/// takes the bar from what it shows. A page's own sign-in does; a frame's doesn't take it from
/// another sign-in's question, nor from Touch ID under way, only from one about its own.
fn takes_the_bar(bar: Option<&BarAsk>, tab: u64, origin: &str, framed: bool) -> bool {
    match bar {
        None => true,
        Some(_) if !framed => true,
        Some(BarAsk::Busy { .. }) => false,
        Some(a) => a.tab() == tab && a.origin() == origin,
    }
}

/// A site as the bar names it: the origin without `https://`.
fn shown(origin: &str) -> &str {
    origin.strip_prefix("https://").unwrap_or(origin)
}

/// An account's name as the bar shows it: the site wrote it (or an import, in earlier versions), so it is one short
/// line with nothing invisible in it (`trek_passkeys::store::named`).
fn account(name: &str) -> String {
    trek_passkeys::store::named(name, "").unwrap_or_else(|| t!("passwords-no-user-name"))
}

/// What the bar says: headline, note, its no and its yes buttons.
pub(super) struct BarWords {
    pub headline: String,
    pub note: String,
    pub no: Option<String>,
    pub yes: Vec<String>,
}

/// Where a sign-in is, as the bar names it: the site, and for a frame the page it sits on.
fn place(origin: &str, within: Option<&str>) -> String {
    match within {
        Some(page) => t!(
            "browser-password-framed-site",
            site = shown(origin),
            page = shown(page)
        ),
        None => shown(origin).to_string(),
    }
}

fn words(ask: &BarAsk) -> BarWords {
    let at = place(ask.origin(), ask.within());
    // What a frame's sign-in is, said first in each note: the headline may be cut short.
    let framed = |note: String| match ask.within() {
        Some(page) => format!(
            "{} {note}",
            t!(
                "browser-password-framed-note",
                site = shown(ask.origin()),
                page = shown(page)
            )
        ),
        None => note,
    };
    match ask {
        BarAsk::Fill { offers, within, .. } => BarWords {
            headline: match offers.as_slice() {
                [(e, Fill::SameSite)] => t!(
                    "browser-password-fill-saved-for",
                    site = at,
                    account = account(&e.username),
                    saved = e.site()
                ),
                [(e, _)] => t!(
                    "browser-password-fill-account",
                    site = at,
                    account = account(&e.username)
                ),
                _ => t!("browser-password-fill-which", site = at),
            },
            note: {
                // The sites the passwords were saved for: the sign-in's own, or another part of
                // its site.
                let mut kept: Vec<&str> = vec![];
                for (e, _) in offers {
                    if !kept.contains(&e.site()) {
                        kept.push(e.site());
                    }
                }
                let kept = kept
                    .into_iter()
                    .map(str::to_string)
                    .reduce(|first, last| t!("managers-or", first = first, last = last))
                    .unwrap_or_default();
                let other = offers.iter().any(|(_, f)| *f == Fill::SameSite);
                match (within, other) {
                    (Some(_), _) => framed(t!(
                        "browser-password-fill-frame-note",
                        sites = kept,
                        confirms = confirms()
                    )),
                    (None, true) => t!(
                        "browser-password-fill-other-note",
                        sites = kept,
                        confirms = confirms()
                    ),
                    (None, false) => confirms(),
                }
            },
            no: Some(t!("browser-not-now")),
            yes: if offers.len() == 1 {
                vec![t!("browser-password-fill")]
            } else {
                offers
                    .iter()
                    .map(|(e, f)| match f {
                        Fill::Exact => account(&e.username),
                        Fill::SameSite => format!("{} ({})", account(&e.username), e.site()),
                    })
                    .collect()
            },
        },
        BarAsk::Save {
            username,
            update,
            within,
            ..
        } => BarWords {
            headline: if *update {
                t!(
                    "browser-password-update-account",
                    site = at,
                    account = account(username)
                )
            } else {
                t!(
                    "browser-password-save-account",
                    site = at,
                    account = account(username)
                )
            },
            note: match within {
                Some(_) => framed(t!(
                    "browser-password-save-frame-note",
                    site = shown(ask.origin())
                )),
                None => t!("browser-password-save-note"),
            },
            no: Some(t!("browser-not-now")),
            yes: vec![if *update {
                t!("browser-password-update")
            } else {
                t!("connections-save")
            }],
        },
        BarAsk::Reload { windows: true, .. } => BarWords {
            headline: t!("browser-password-windows", site = at),
            note: framed(t!("browser-password-windows-note")),
            no: Some(t!("settings-shortcuts-refused-ok")),
            yes: vec![],
        },
        BarAsk::Reload { within, .. } => BarWords {
            headline: t!("browser-password-reload", site = at),
            note: match within {
                Some(_) => framed(t!(
                    "browser-password-reload-frame-note",
                    site = shown(ask.origin())
                )),
                None => t!("browser-password-reload-note"),
            },
            no: Some(t!("browser-not-now")),
            yes: vec![t!("plugins-reload")],
        },
        BarAsk::Busy { .. } => BarWords {
            headline: t!("browser-password-confirm", site = at),
            note: framed(if !cfg!(target_os = "linux") {
                t!("browser-system-prompt")
            } else if asks_an_administrator() {
                t!("browser-password-confirm-admin")
            } else {
                t!("browser-password-confirm-desktop")
            }),
            no: None,
            yes: vec![],
        },
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
impl BrowserPanel {
    /// The thread whose agent drives the Browser now, if one does: what a page asks for then is
    /// the agent's doing, not the user's.
    pub(super) fn passkey_agent(&self, cx: &App) -> Option<String> {
        let workspace = self.workspace.read(cx);
        self.agent
            .passkey_thread(|thread| workspace.browser_turn_running(thread))
    }

    /// A message from tab `tab`'s page (its top frame, at `origin` by WebKit's account), or from
    /// a frame in it (`frame`: its document's key; `origin` the frame's, by WebKit's account).
    pub(super) fn password_message(
        &mut self,
        tab: u64,
        origin: String,
        frame: Option<String>,
        body: Zeroizing<String>,
        cx: &mut Context<Self>,
    ) {
        let Ok(msg) = serde_json::from_str::<Value>(&body) else {
            return;
        };
        if let Some(key) = frame {
            return self.password_frame_message(tab, origin, key, &msg, cx);
        }
        let text = |k: &str| msg[k].as_str().unwrap_or_default().to_string();
        match msg["kind"].as_str() {
            Some("fields") => {
                let entry = self.passwords.tabs.entry(tab).or_default();
                let mut changed = false;
                if entry.origin != origin {
                    // An agent's script marked before the page's first word still counts, and
                    // so does one that ran beside it by then, and the frames that spoke first
                    // (and those Trek filled).
                    let early = entry.origin.is_empty();
                    let scripted = entry.scripted && early;
                    let (beside, frames, filled_frames) = match early {
                        true => (
                            std::mem::take(&mut entry.beside),
                            std::mem::take(&mut entry.frames),
                            std::mem::take(&mut entry.filled_frames),
                        ),
                        false => (vec![], vec![], vec![]),
                    };
                    *entry = TabPasswords {
                        origin: origin.clone(),
                        scripted,
                        beside,
                        filled: !filled_frames.is_empty(),
                        filled_frames,
                        frames,
                        ..TabPasswords::default()
                    };
                    changed = true;
                }
                let fields = (
                    msg["password"].as_bool() == Some(true),
                    msg["username"].as_bool() == Some(true),
                );
                let born = msg["born"].as_u64().unwrap_or(0);
                changed |=
                    fields != (entry.password_field, entry.username_field) || born != entry.born;
                (entry.password_field, entry.username_field) = fields;
                // What the page's script world remembers of this document (one the back/forward
                // cache brought back has both still).
                entry.filled |= msg["filled"].as_bool() == Some(true);
                entry.born = born;
                // A frame that began before this document did was the page before's.
                entry.frames.retain(|f| f.born >= born);
                if entry.scripted || msg["scripted"].as_bool() == Some(true) {
                    self.passwords.script_ran(tab);
                }
                self.passwords.page_began(tab);
                // The same word again reads nothing again.
                if changed {
                    self.password_offers_refresh(tab, cx);
                }
            }
            // Off since the page opened: nothing of what the user sends is kept.
            _ if !ENABLED.load(Ordering::Relaxed) => {}
            Some("username") => self.password_first_step(tab, origin, &text("username")),
            Some("submitted") => {
                self.password_sent(tab, origin, None, &text("username"), text("password"), cx)
            }
            _ => {}
        }
    }

    /// A message from a frame's sign-in: its fields, its first step, what the user sent there, or
    /// that its document went. Its passwords are the frame's own origin's.
    fn password_frame_message(
        &mut self,
        tab: u64,
        origin: String,
        key: String,
        msg: &Value,
        cx: &mut Context<Self>,
    ) {
        let info = native::take_frame(tab, &key);
        // Only a site's own page is one (not one with an origin all its own, a file or a
        // browser's page).
        if trek_passkeys::text::web_origin(&origin).as_deref() != Some(origin.as_str()) {
            return;
        }
        if msg["kind"].as_str() == Some("gone") {
            return self.password_frame_gone(tab, &key, cx);
        }
        // Only a frame with no other site's frame between it and the page: the bar names the
        // frame's site and the page's, and no third. One that isn't is as one with no sign-in.
        let page = self.password_page_origin(tab).unwrap_or_default();
        if !framed_directly(&msg["ancestors"], &origin, &page) {
            return self.password_frame_gone(tab, &key, cx);
        }
        let born = msg["born"].as_u64().unwrap_or(0);
        // What the frame's script world remembers: Trek filled it (the back/forward cache brought
        // it back with the page). Said with the setting off too, for an agent's fill there; a
        // frame of the page before doesn't count.
        if msg["kind"].as_str() == Some("fields") && msg["filled"].as_bool() == Some(true) {
            let entry = self.passwords.tabs.entry(tab).or_default();
            if born >= entry.born {
                self.passwords.filled_in_frame(tab, &origin);
            }
        }
        // Nothing else from a frame with the setting off.
        if !ENABLED.load(Ordering::Relaxed) {
            return;
        }
        let text = |k: &str| msg[k].as_str().unwrap_or_default().to_string();
        match msg["kind"].as_str() {
            Some("fields") => {
                let fields = (
                    msg["password"].as_bool() == Some(true),
                    msg["username"].as_bool() == Some(true),
                );
                let entry = self.passwords.tabs.entry(tab).or_default();
                if entry.frame_said(&key, origin, info, fields, born) {
                    self.password_offers_refresh(tab, cx);
                }
            }
            // Only from a frame of this page that told Trek of its sign-in (not one of the page
            // before, nor one Trek let go).
            _ if !self
                .passwords
                .tabs
                .get(&tab)
                .is_some_and(|t| t.knows_frame(&key, &origin)) => {}
            Some("username") => self.password_first_step(tab, origin, &text("username")),
            Some("submitted") => {
                // The page it sits on, named on the bar: only a site's own page.
                let Some(within) = self.password_page_origin(tab) else {
                    return;
                };
                self.password_sent(
                    tab,
                    origin,
                    Some(within),
                    &text("username"),
                    text("password"),
                    cx,
                )
            }
            _ => {}
        }
    }

    /// Tab `tab`'s frame `key` went (its document, or it took no fill): nothing is offered there
    /// again, and an offer to fill it goes.
    fn password_frame_gone(&mut self, tab: u64, key: &str, cx: &mut Context<Self>) {
        let mut went = false;
        if let Some(t) = self.passwords.tabs.get_mut(&tab) {
            let before = t.frames.len();
            t.frames.retain(|f| f.key != key);
            went = t.frames.len() != before;
        }
        if self.passwords.bar.as_ref().is_some_and(|(a, _)| {
            matches!(a, BarAsk::Fill { tab: t, frame: Some(k), .. } if *t == tab && k == key)
        }) {
            self.passwords.bar = None;
            went = true;
        }
        // A frame Trek didn't know changes nothing on screen.
        if went {
            cx.notify();
        }
    }

    /// The origin of tab `tab`'s page, WebKit's word for it, when it is a site's own page.
    fn password_page_origin(&self, tab: u64) -> Option<String> {
        self.passwords
            .tabs
            .get(&tab)
            .map(|t| t.origin.clone())
            .filter(|o| trek_passkeys::text::web_origin(o).as_deref() == Some(o.as_str()))
    }

    /// A sign-in's first step at `origin` (the page, or a frame in it) sent the account alone:
    /// kept for that origin's second step, whatever the page's other frames send.
    fn password_first_step(&mut self, tab: u64, origin: String, username: &str) {
        let name = trek_passkeys::text::one_line(username);
        if let Some(t) = self.passwords.tabs.get_mut(&tab)
            && !name.is_empty()
        {
            t.usernames.retain(|(o, ..)| *o != origin);
            t.usernames.push((origin, name, Instant::now()));
            if t.usernames.len() > MAX_FRAMES + 1 {
                t.usernames.remove(0);
            }
        }
    }

    /// The user sent `password` (for `username`) at `origin`: the page's own sign-in, or a frame's
    /// on the page at `within`. The bar offers to save it, or to update the one Trek keeps.
    fn password_sent(
        &mut self,
        tab: u64,
        origin: String,
        within: Option<String>,
        username: &str,
        password: String,
        cx: &mut Context<Self>,
    ) {
        let password = Zeroizing::new(password);
        if self.passkey_agent(cx).is_some() || self.agent.acting() {
            return;
        }
        if password.is_empty() || password.len() > trek_passkeys::text::MAX_VALUE {
            return;
        }
        // The page wrote it: one line, nothing invisible in it.
        let mut username = trek_passkeys::text::one_line(username);
        if username.is_empty()
            && let Some((_, name, at)) = self
                .passwords
                .tabs
                .get(&tab)
                .and_then(|t| t.usernames.iter().find(|(o, ..)| *o == origin).cloned())
            && at.elapsed() < USERNAME_KEPT
        {
            username = name;
        }
        if trek_passkeys::text::web_origin(&origin).as_deref() != Some(origin.as_str()) {
            return;
        }
        let (o, u, p) = (origin.clone(), username.clone(), password.clone());
        cx.spawn(async move |this, cx| {
            let saved = cx
                .background_spawn(async move {
                    // Nowhere to keep it: nothing to offer.
                    match why_off() {
                        Some(_) => Ok(Some(true)),
                        // Saving, on the user's yes, unlocks it and sees what's there.
                        None if is_shut() => Ok(None),
                        None => Vault::default().same_as_saved(&o, &u, &p),
                    }
                })
                .await;
            let update = match saved {
                Ok(None) => false,
                Ok(Some(false)) => true,
                // The same password, or a list that can't be read: nothing to offer.
                Ok(Some(true)) | Err(_) => return,
            };
            let _ = this.update(cx, |p, cx| {
                let bar = p.passwords.bar.as_ref().map(|(a, _)| a);
                if !takes_the_bar(bar, tab, &origin, within.is_some()) {
                    return;
                }
                p.passwords.bar = Some((
                    BarAsk::Save {
                        tab,
                        origin,
                        within,
                        username,
                        password,
                        update,
                    },
                    Instant::now(),
                ));
                cx.notify();
            });
        })
        .detach();
    }

    /// Read again what tab `tab`'s page and the sign-ins in its frames may be offered, off the
    /// main thread, in one reading: each the passwords kept for its own origin (or its https
    /// site), a frame's never the page's around it.
    fn password_offers_refresh(&mut self, tab: u64, cx: &mut Context<Self>) {
        // One reading at a time for a tab: whatever is said meanwhile is read once, after it.
        if let Some(again) = self.passwords.reading.get_mut(&tab) {
            *again = true;
            return;
        }
        let Some(t) = self.passwords.tabs.get_mut(&tab) else {
            return;
        };
        let (page, frames) = t.wants_offers(ENABLED.load(Ordering::Relaxed));
        cx.notify();
        if page.is_none() && frames.is_empty() {
            return;
        }
        let origins: Vec<String> = page
            .iter()
            .cloned()
            .chain(frames.iter().map(|(_, o)| o.clone()))
            .collect();
        self.passwords.reading.insert(tab, false);
        cx.spawn(async move |this, cx| {
            let (shut, found) = cx
                .background_spawn(async move {
                    if why_off().is_some() {
                        return (false, vec![]);
                    }
                    if is_shut() {
                        return (true, vec![]);
                    }
                    let pages: Vec<&str> = origins.iter().map(String::as_str).collect();
                    (
                        false,
                        Vault::default().for_pages(&pages).unwrap_or_default(),
                    )
                })
                .await;
            let _ = this.update(cx, |p, cx| {
                let again = p.passwords.reading.remove(&tab) == Some(true);
                if let Some(t) = p.passwords.tabs.get_mut(&tab) {
                    t.shut = shut;
                    t.take_offers(page, frames, found);
                    cx.notify();
                }
                if again {
                    p.password_offers_refresh(tab, cx);
                }
            });
        })
        .detach();
    }

    /// Tab `tab`'s page is going: what Trek knew of it goes, and an offer to fill it. An offer
    /// to save what the user just sent stays (a sign-in moves on to the next page), unless the
    /// tab itself `closed`.
    pub(super) fn passwords_gone(&mut self, tab: u64, closed: bool, cx: &mut Context<Self>) {
        self.passwords.page_went(tab, now_ms());
        if closed {
            self.passwords.tab_closed(tab, now_ms());
        }
        if self
            .passwords
            .bar
            .as_ref()
            .is_some_and(|(a, _)| a.tab() == tab && (closed || matches!(a, BarAsk::Fill { .. })))
        {
            self.passwords.bar = None;
        }
        cx.notify();
    }

    /// A page in tab `opener` opened tab `tab`: each can reach into the other.
    pub(super) fn password_popup(&mut self, opener: u64, tab: u64) {
        self.passwords.opened(opener, tab);
    }

    /// Whether a password Trek filled is in tab `tab`'s page.
    pub(super) fn password_filled(&self, tab: u64) -> bool {
        self.passwords.tabs.get(&tab).is_some_and(|t| t.filled)
    }

    /// Whether another tab holds a password Trek filled that a script in tab `tab`'s page could
    /// reach: two windows of a site that one of them opened can read each other.
    pub(super) fn password_filled_beside(&self, tab: u64) -> bool {
        let here = self
            .passwords
            .tabs
            .get(&tab)
            .map(|t| t.origin.clone())
            .filter(|o| !o.is_empty())
            .or_else(|| {
                let t = self.tabs.iter().find(|t| t.id == tab)?;
                trek_passkeys::text::web_origin(&t.page.url)
            })
            .unwrap_or_default();
        self.passwords.filled_within_reach(tab, &here)
    }

    /// Whether `url` has a password Trek filled in it, or tab `tab` has had one: its address and
    /// its history aren't kept on disk then.
    pub(super) fn password_in_address(&self, url: &str) -> bool {
        // As a form (`+` for a space) or a script writes it, whatever it left alone.
        let read = |url: &str| crate::note_images::percent_decode(url);
        let (plain, form) = (read(url), read(&url.replace('+', " ")));
        self.passwords
            .filled()
            .values()
            .flatten()
            .filter(|s| !trek_core::secrets::too_short_to_scrub(s))
            .any(|s| {
                plain.contains(s.as_str())
                    || form.contains(s.as_str())
                    || trek_core::secrets::encodings(s)
                        .iter()
                        .any(|form| url.contains(form.as_str()))
            })
    }

    pub(super) fn password_was_filled_in(&self, tab: u64) -> bool {
        self.passwords.filled().contains_key(&tab)
    }

    /// An agent is about to run a script in tab `tab`'s page: Trek won't fill that page until
    /// it reloads (the script could leave a listener for the password, or point the form
    /// elsewhere).
    /// What its page says to that: `filled` when it holds something Trek filled in.
    pub(super) fn password_agent_script(
        &mut self,
        tab: u64,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<String>> {
        self.passwords.script_ran(tab);
        let t = self.tabs.iter().find(|t| t.id == tab)?;
        Some(mark_scripted(t.view.read(cx).raw()))
    }

    /// Ask tab `tab`'s page whether it holds something Trek filled in (`holds`).
    pub(super) fn password_held(
        &self,
        tab: u64,
        cx: &mut Context<Self>,
    ) -> Option<async_channel::Receiver<String>> {
        let t = self.tabs.iter().find(|t| t.id == tab)?;
        Some(holds(t.view.read(cx).raw()))
    }

    /// What tab `tab` needs before Trek fills it, said to an agent, when a script could be in it.
    pub(super) fn password_script_refusal(&self, tab: u64, what: &str) -> Option<String> {
        if !self.passwords.reached_by_script(tab) {
            return None;
        }
        // The windows one of which opened the others first: those have to close.
        if self.passwords.shares_a_script(tab, None) {
            let windows = self.passwords.windows_beside(tab);
            return Some(format!(
                "An agent ran a script in this page or a window it shares with another (tab {}), and each can reach into the other, so Trek won't fill {what} here yet. Close the other, then reload this one (browser_reload) and ask again.",
                windows
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", tab ")
            ));
        }
        let beside = self.passwords.scripted_beside(tab);
        Some(if beside.is_empty() {
            format!(
                "An agent ran a script in this page, so Trek won't fill {what} into it until it reloads. Reload it (browser_reload), then ask again."
            )
        } else {
            format!(
                "An agent ran a script in another tab of this site (tab {}), which could reach into this one, so Trek won't fill {what} here yet. Close that tab or reload it, then reload this one (browser_reload) and ask again.",
                beside
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(", tab ")
            )
        })
    }

    /// The front tab, its page's origin (WebKit's word) and which document it is, for an agent's
    /// fill.
    pub(super) fn agent_fill_page(&self) -> Result<(u64, String, u64), String> {
        let tab = self.active;
        let origin = self
            .passwords
            .tabs
            .get(&tab)
            .map(|t| t.origin.clone())
            .filter(|o| trek_passkeys::text::web_origin(o).as_deref() == Some(o.as_str()))
            .ok_or("This page isn't a site Trek can fill a sign-in on (or it's still loading).")?;
        Ok((tab, origin, self.document_of(tab).unwrap_or_default()))
    }

    /// Whether an agent ran a script at `origin`'s site since Trek opened.
    pub(super) fn script_ran_at(&self, origin: &str) -> bool {
        script_ran_at(origin)
    }

    /// Whether Trek could fill field `r` of `page` (tab, origin and document) (`value` none), or
    /// fill it with `value`, its form sent nowhere else than the user was told. The page is checked
    /// again each time, and once more by the script in it.
    pub(super) fn agent_fill(
        &mut self,
        into: &FillAt,
        r: &str,
        field: &str,
        value: Option<(&Zeroizing<String>, &str)>,
        cx: &mut Context<Self>,
    ) -> Result<async_channel::Receiver<String>, String> {
        let page = &into.page;
        let (tab, origin) = (page.0, page.1.as_str());
        if let Some(why) = self.password_script_refusal(tab, "a sign-in") {
            return Err(why);
        }
        if self.active != tab || self.agent_fill_page()? != *page {
            return Err(format!(
                "The page in front isn't the one at {origin} any more, so nothing was filled."
            ));
        }
        // A frame from another site: a script an agent ran at that site in another tab counts
        // against it as it would against a page of that site.
        if let Some(frame) = &into.frame {
            let beside = self.passwords.scripted_beside_frame(tab, &frame.origin);
            if !beside.is_empty() {
                return Err(format!(
                    "An agent ran a script in another tab at the frame's site (tab {}), which could reach into this frame, so Trek won't fill a sign-in there yet. Close that tab, then reload this page (browser_reload) and ask again.",
                    beside
                        .iter()
                        .map(u64::to_string)
                        .collect::<Vec<_>>()
                        .join(", tab ")
                ));
            }
            // One at the frame's site in a window this page shares with another, or did while
            // it was there.
            if self.passwords.frame_reached(tab, &frame.origin) {
                let windows = self.passwords.windows_beside(tab);
                return Err(if windows.is_empty() {
                    "An agent ran a script at the frame's site in a window this page shared with another, which could reach into this frame, so Trek won't fill a sign-in there until the page reloads. Reload it (browser_reload), then ask again.".into()
                } else {
                    format!(
                        "An agent ran a script at the frame's site in a window this page shares with another (tab {}), and each can reach into the other, so Trek won't fill a sign-in there yet. Close the other, then reload this one (browser_reload) and ask again.",
                        windows
                            .iter()
                            .map(u64::to_string)
                            .collect::<Vec<_>>()
                            .join(", tab ")
                    )
                });
            }
        }
        let Some(t) = self.tabs.iter().find(|t| t.id == tab) else {
            return Err("The tab was closed, so nothing was filled.".into());
        };
        if let Some((value, _)) = value {
            // Before it goes in: whatever the page does with it, no answer carries it.
            if field != "username" {
                self.passwords.keep_out(tab, value.clone());
            }
            if let Some(t) = self.passwords.tabs.get_mut(&tab) {
                t.filled = true;
                if field == "username" {
                    t.names.push(value.clone());
                }
            }
        }
        // In a frame: the frame's own origin, and the document it had when the user was asked.
        let document = match &into.frame {
            Some(_) => into.born.clone(),
            None => page.2.to_string(),
        };
        Ok(fill_ref(
            t.view.read(cx).raw(),
            into.frame.as_ref(),
            into.origin(),
            r,
            field,
            value.map(|(v, sends)| (v.as_str(), sends)),
            &document,
        ))
    }

    /// Trek filled a field in a frame at `origin` of tab `tab`'s page, for an agent or the user.
    /// The frame's site is kept:
    /// a script in another tab at that site could reach into the frame. And the page's own
    /// script world is told too, as after a purchase, since it's the page that says it holds a
    /// fill when the panel has forgotten (the back/forward cache brought it back, a load began
    /// and never came).
    pub(super) fn agent_filled_in_frame(&mut self, tab: u64, origin: &str, cx: &mut Context<Self>) {
        self.passwords.filled_in_frame(tab, origin);
        if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
            let _ = native::in_world(
                t.view.read(cx).raw(),
                None,
                "return globalThis.__trekMarkFilled ? globalThis.__trekMarkFilled() : 'none';",
                &[],
            );
        }
    }

    /// The page said no before anything went in: `page`'s tab counts as filled only if it already
    /// did (`before`). The value stays out of every answer all the same.
    pub(super) fn agent_fill_refused(&mut self, page: &(u64, String, u64), before: bool) {
        if let Some(t) = self.passwords.tabs.get_mut(&page.0)
            && t.born == page.2
        {
            t.filled = before;
        }
    }

    /// Field `r` of tab `tab` holds what `reference` names, as a snapshot then says.
    pub(super) fn agent_filled(&mut self, tab: u64, r: &str, reference: &str) {
        if let Some(t) = self.passwords.tabs.get_mut(&tab) {
            t.agent_fields.retain(|(had, _)| had != r);
            t.agent_fields.push((r.to_string(), reference.to_string()));
        }
    }

    /// The fields of the front tab's page Trek filled for an agent: each ref and its reference.
    pub(super) fn agent_filled_fields(&self) -> Vec<(String, String)> {
        self.passwords
            .tabs
            .get(&self.active)
            .map(|t| t.agent_fields.clone())
            .unwrap_or_default()
    }

    /// A purchase Trek filled into tab `tab` (`payments`): the page counts as filled, as after a
    /// password, and `values` are taken out of every agent tool's answer from now on.
    /// The page's own script world remembers it too, for a page the back/forward cache brings back.
    pub(super) fn password_payment_filled(
        &mut self,
        tab: u64,
        values: Vec<Zeroizing<String>>,
        cx: &mut Context<Self>,
    ) {
        let t = self.passwords.tabs.entry(tab).or_default();
        t.filled = true;
        for v in values {
            self.passwords.keep_out(tab, v);
        }
        if let Some(t) = self.tabs.iter().find(|t| t.id == tab) {
            let _ = native::in_world(
                t.view.read(cx).raw(),
                None,
                "return globalThis.__trekMarkFilled ? globalThis.__trekMarkFilled() : 'none';",
                &[],
            );
        }
    }

    /// When tab `tab`'s document began: which page it is.
    pub(super) fn document_of(&self, tab: u64) -> Option<u64> {
        self.passwords.tabs.get(&tab).map(|t| t.born)
    }

    /// The card went into the page tab `tab` had then (`document`): placing that order is the
    /// purchase the user approved.
    pub(super) fn purchase_filled(&mut self, tab: u64, document: Option<u64>) {
        if let Some(t) = self.passwords.tabs.get_mut(&tab)
            && Some(t.born) == document
        {
            t.paid = true;
        }
    }

    /// Take every password Trek filled in (in any tab) out of an agent tool's answer, in the forms
    /// a page or an address carries one (percent-encoded, base64, escaped in JSON).
    pub(super) fn password_redact(&self, result: &mut Result<Value, String>) {
        let mut forms: Vec<Zeroizing<String>> = self
            .passwords
            .filled()
            .values()
            .chain(self.passwords.tabs.values().map(|t| &t.names))
            .flatten()
            .filter(|s| s.chars().count() >= 4)
            .flat_map(|s| trek_core::secrets::encodings(s))
            .map(Zeroizing::new)
            .collect();
        if forms.is_empty() {
            return;
        }
        // The longest first: a form inside another would leave the rest of it.
        forms.sort_by_key(|f| std::cmp::Reverse(f.len()));
        let secrets: Vec<&str> = forms.iter().map(|f| f.as_str()).collect();
        match result {
            Ok(v) => redact_value(v, &secrets),
            Err(e) => redact_text(e, &secrets),
        }
    }

    /// What the toolbar's key offers in tab `tab`: the page's own sign-in when Trek keeps a
    /// password for it, else the newest frame's that Trek keeps one for (on a site's own page).
    pub(super) fn password_offered(&self, tab: u64) -> Option<Offered> {
        offered(self.passwords.tabs.get(&tab)?)
    }

    /// The site the toolbar's key offers passwords for, when the front tab has some: the page's,
    /// or a frame's with the page it sits on.
    pub(super) fn password_offer(&self) -> Option<String> {
        if self.passwords.bar.is_some() {
            return None;
        }
        let o = self.password_offered(self.active)?;
        Some(place(
            &o.origin,
            o.frame.as_ref().map(|(_, page)| page.as_str()),
        ))
    }

    /// Whether a script an agent ran could reach a sign-in at `origin` in tab `tab`: the page's
    /// own (`within` none), or a frame's on it, which a script at the frame's site in another
    /// tab could reach too.
    fn password_reached(&self, tab: u64, origin: &str, within: Option<&str>) -> bool {
        self.passwords.reached_by_script(tab)
            || within.is_some() && self.passwords.frame_reached(tab, origin)
    }

    /// The toolbar's key was pressed (or "Use a saved password" on the passkey bar): the front
    /// tab's accounts open on the bar.
    pub(super) fn password_open_offer(&mut self, tab: u64, cx: &mut Context<Self>) -> bool {
        let Some(Offered {
            origin,
            frame,
            offers,
        }) = self.password_offered(tab)
        else {
            return false;
        };
        let (frame, within) = frame.unzip();
        let ask = if self.password_reached(tab, &origin, within.as_deref()) {
            let windows = self
                .passwords
                .shares_a_script(tab, within.is_some().then_some(origin.as_str()));
            BarAsk::Reload {
                tab,
                origin,
                within,
                windows,
            }
        } else {
            BarAsk::Fill {
                tab,
                origin,
                within,
                frame,
                offers,
            }
        };
        self.passwords.bar = Some((ask, Instant::now()));
        cx.notify();
        true
    }

    /// Whether tab `tab` has passwords Trek could fill on its page now.
    pub(super) fn password_fillable(&self, tab: u64) -> bool {
        self.passwords
            .tabs
            .get(&tab)
            .is_some_and(|t| !t.offers.is_empty() && t.password_field)
    }

    fn password_unsettled(&self) -> bool {
        self.passwords
            .bar
            .as_ref()
            .is_some_and(|(_, since)| since.elapsed() < BAR_SETTLES)
            || !self
                .password_drawn()
                .is_some_and(|bar| self.above.takes_click(&bar, Instant::now()))
    }

    /// The front tab's password bar, for the wait it shares with the other questions
    /// (`questions_drawn`).
    pub(super) fn password_drawn(&self) -> Option<Above> {
        let (ask, since) = self.passwords.bar.as_ref()?;
        (ask.tab() == self.active && !self.passkey_asks())
            .then(|| Above::Keys(*since, words(ask).yes.len()))
    }

    pub(super) fn password_no(&mut self, cx: &mut Context<Self>) {
        if self
            .passwords
            .bar
            .as_ref()
            .is_some_and(|(a, _)| !matches!(a, BarAsk::Busy { .. }))
        {
            self.passwords.bar = None;
            cx.notify();
        }
    }

    /// The bar's yes: button `choice` (the account, for a fill with several).
    pub(super) fn password_yes(&mut self, choice: usize, cx: &mut Context<Self>) {
        let Some((ask, _)) = self.passwords.bar.take() else {
            return;
        };
        let (tab, origin) = (ask.tab(), ask.origin().to_string());
        let within = ask.within().map(str::to_string);
        match ask {
            BarAsk::Busy { .. } => {
                self.passwords.bar = Some((ask, Instant::now()));
            }
            BarAsk::Reload { .. } => {
                // Another tab's script goes first: it could reach into this page as it loads.
                // For a frame's sign-in, an open tab at the frame's site could reach into it.
                let mut tabs = self.passwords.scripted_beside(tab);
                if within.is_some() {
                    tabs.extend(self.passwords.scripted_open_at(tab, &origin));
                }
                tabs.sort_unstable();
                tabs.dedup();
                tabs.retain(|t| *t != tab);
                tabs.push(tab);
                for id in tabs {
                    if let Some(t) = self.tabs.iter().find(|t| t.id == id) {
                        let _ = t.view.read(cx).raw().reload();
                    }
                }
                cx.notify();
            }
            BarAsk::Save {
                username, password, ..
            } => {
                let o = origin.clone();
                cx.spawn(async move |this, cx| {
                    let saved = waits(move || {
                        Vault::default().save(&o, &username, &password, trek_passkeys::now())
                    });
                    let Ok(saved) = saved.recv().await else {
                        return;
                    };
                    if matches!(saved, Ok(Saved::Added | Saved::Updated)) {
                        // Settings' list, if it's open, reads again.
                        crate::settings_view::passwords::list_changed();
                    }
                    let _ = this.update(cx, |p, cx| {
                        let message = match saved {
                            Ok(Saved::Added) => t!("browser-password-saved"),
                            Ok(Saved::Updated) => t!("browser-password-updated"),
                            Ok(Saved::Unchanged) => return,
                            Err(e) => e.said().shown().into_owned(),
                        };
                        p.workspace.update(cx, |_, cx| {
                            cx.emit(crate::workspace::WorkspaceEvent::Toast {
                                message,
                                undo: None,
                            })
                        });
                        p.password_offers_refresh(tab, cx);
                    });
                })
                .detach();
                cx.notify();
            }
            BarAsk::Fill { offers, frame, .. } => {
                let Some((entry, how)) = offers.get(choice).cloned() else {
                    return;
                };
                self.passwords.bar = Some((
                    BarAsk::Busy {
                        tab,
                        origin: origin.clone(),
                        within: within.clone(),
                    },
                    Instant::now(),
                ));
                cx.notify();
                // The site it was saved for, when that's another part of the sign-in's site.
                let (account, site) = (account(&entry.username), place(&origin, within.as_deref()));
                let reason = match how {
                    Fill::SameSite => t!(
                        "browser-password-reason-saved-for",
                        account = account,
                        saved = entry.site(),
                        site = site
                    ),
                    Fill::Exact => {
                        t!("browser-password-reason", account = account, site = site)
                    }
                };
                let id = entry.id.clone();
                // Touch ID is waited for on a thread of its own. The password is read only if
                // it is still one for this origin by `vault::fills`, as the list is now.
                let (tx, rx) = async_channel::bounded(1);
                let to = origin.clone();
                std::thread::spawn(move || {
                    let fits =
                        |saved: &str, _: &str| trek_passkeys::vault::fills(saved, &to).is_some();
                    let got = match confirm_fill(&reason) {
                        Ok(()) => Vault::default()
                            .password_if(&id, fits)
                            .map_err(|e| Some(e.said())),
                        Err(trek_passkeys::KeyError::Failed(why)) => {
                            Err(Some(said!("passwords-not-confirmed", why = why)))
                        }
                        Err(trek_passkeys::KeyError::Cancelled) => Err(None),
                    };
                    let _ = tx.send_blocking(got);
                });
                cx.spawn(async move |this, cx| {
                    let password = match rx.recv().await {
                        Ok(Ok(password)) => password,
                        // A Mac's prompt says itself what's wrong.
                        Ok(Err(Some(why))) if cfg!(target_os = "linux") => {
                            let _ = this.update(cx, |p, cx| {
                                p.toast(why.shown().into_owned(), cx);
                                // It may be off by what was just found out.
                                p.password_offers_refresh(tab, cx);
                            });
                            None
                        }
                        _ => None,
                    };
                    let answer = this.update(cx, |p, cx| {
                        p.passwords.bar = None;
                        cx.notify();
                        let password = password?;
                        // The page must still be the one the user picked the account for, and
                        // a frame's sign-in still the document in that frame.
                        let tab_now = p.tabs.iter().find(|t| t.id == tab)?;
                        let page = p.passwords.tabs.get(&tab)?;
                        let at = match (&frame, &within) {
                            (None, None) if page.origin == origin => None,
                            (Some(key), Some(around)) if page.origin == *around => {
                                let f = page
                                    .frames
                                    .iter()
                                    .find(|f| f.key == *key && f.origin == origin)?;
                                Some((f.info.clone()?, key.clone()))
                            }
                            _ => return None,
                        };
                        // An agent ran a script that could reach it while Touch ID was up.
                        if p.password_reached(tab, &origin, within.as_deref()) {
                            p.passwords.bar = Some((
                                BarAsk::Reload {
                                    tab,
                                    origin: origin.clone(),
                                    within: within.clone(),
                                    windows: p.passwords.shares_a_script(
                                        tab,
                                        within.is_some().then_some(origin.as_str()),
                                    ),
                                },
                                Instant::now(),
                            ));
                            return None;
                        }
                        p.passwords.keep_out(tab, password.clone());
                        Some(fill(
                            tab_now.view.read(cx).raw(),
                            at.as_ref().map(|(info, key)| (info, key.as_str())),
                            &origin,
                            &entry.username,
                            &password,
                        ))
                    });
                    let Ok(Some(rx)) = answer else { return };
                    let said = rx.recv().await.unwrap_or_default();
                    // A frame that's gone, or holds another document now, is offered no more.
                    if let Some(key) = frame.as_deref()
                        && matches!(said.as_str(), "" | "moved")
                    {
                        let _ = this.update(cx, |p, cx| p.password_frame_gone(tab, key, cx));
                    }
                    if matches!(said.as_str(), "filled" | "username") {
                        let id = entry.id.clone();
                        let framed = within.is_some();
                        let _ = this.update(cx, |p, cx| {
                            match (framed, said.as_str()) {
                                // The page around a frame Trek filled holds a fill too, by its
                                // own account as well (the back/forward cache), and the frame's
                                // site is kept: a page of it in another tab can reach the frame.
                                (true, "filled") => p.agent_filled_in_frame(tab, &origin, cx),
                                (false, "filled") => {
                                    if let Some(t) = p.passwords.tabs.get_mut(&tab) {
                                        t.filled = true;
                                    }
                                }
                                _ => {}
                            }
                        });
                        cx.background_spawn(async move {
                            let _ = Vault::default().used(&id, trek_passkeys::now());
                        })
                        .detach();
                    }
                })
                .detach();
            }
        }
    }

    /// Whether the front tab has a sign-in, and the passwords Trek keeps are behind a locked
    /// keyring.
    fn password_shut(&self) -> bool {
        self.passwords.bar.is_none()
            && self
                .passwords
                .tabs
                .get(&self.active)
                .is_some_and(|t| t.shut && t.password_field)
    }

    /// The user wants the kept passwords: the desktop asks for the keyring's password, and then
    /// the pages waiting for it are read again and the front one's offer opens.
    fn password_unlock(&mut self, cx: &mut Context<Self>) {
        let tab = self.active;
        if self.passwords.unlocking {
            return;
        }
        self.passwords.unlocking = true;
        cx.spawn(async move |this, cx| {
            let opened = waits(|| {
                #[cfg(feature = "shots")]
                SHUT.store(false, Ordering::Relaxed);
                let opened = Vault::default().list();
                (opened, is_shut())
            });
            let opened = opened.recv().await;
            let _ = this.update(cx, |p, cx| {
                p.passwords.unlocking = false;
                match opened {
                    Ok((Ok(_), false)) => {
                        crate::settings_view::passwords::list_changed();
                        let waiting = p.passwords.tabs.iter().filter(|(_, t)| t.shut);
                        let waiting: Vec<u64> = waiting.map(|(id, _)| *id).collect();
                        for id in waiting {
                            p.password_offers_refresh(id, cx);
                        }
                    }
                    Ok((Err(e), _)) if p.active == tab => {
                        p.toast(e.said().shown().into_owned(), cx)
                    }
                    _ => {}
                }
            });
        })
        .detach();
    }

    /// The toolbar's key, when the front tab's page, or a frame in it, could take a password
    /// Trek keeps.
    pub(super) fn password_offer_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.password_shut() {
            return Some(
                super::tool_button(
                    "browser-password-unlock",
                    Lucide::KeyRound,
                    t!("browser-password-unlock"),
                )
                .on_click(cx.listener(|this, _, _, cx| this.password_unlock(cx)))
                .into_any_element(),
            );
        }
        let site = self.password_offer()?;
        Some(
            super::tool_button(
                "browser-password-offer",
                Lucide::KeyRound,
                t!("browser-password-offer", site = site),
            )
            .on_click(cx.listener(|this, _, _, cx| {
                let tab = this.active;
                this.password_open_offer(tab, cx);
            }))
            .into_any_element(),
        )
    }

    /// Whether a passkey question is on the bar (Trek has those on a Mac).
    fn passkey_asks(&self) -> bool {
        #[cfg(target_os = "macos")]
        return self.passkey_front().is_some();
        #[cfg(not(target_os = "macos"))]
        false
    }

    /// The bar for the front tab's password question, if it has one (and no passkey question,
    /// which goes first).
    pub(super) fn password_bar(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (ask, _) = self.passwords.bar.as_ref()?;
        if ask.tab() != self.active || self.passkey_asks() {
            return None;
        }
        let words = words(ask);
        let theme = cx.theme().clone();
        let several = words.yes.len() > 1;
        let yes = |ix: usize, label: &str, cx: &mut Context<Self>| {
            let button = Button::new(("browser-password-yes", ix))
                .small()
                .label(label.to_string())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.password_unsettled() {
                        this.password_yes(ix, cx)
                    }
                }));
            if several {
                button.outline().icon(Lucide::KeyRound)
            } else {
                button.primary()
            }
        };
        let no = words.no.map(|label| {
            Button::new("browser-password-no")
                .small()
                .ghost()
                .label(label)
                .on_click(cx.listener(|this, _, _, cx| {
                    if !this.password_unsettled() {
                        this.password_no(cx)
                    }
                }))
        });
        let beside = (!several)
            .then(|| words.yes.first().map(|label| yes(0, label, cx)))
            .flatten();
        let accounts = several.then(|| {
            h_flex().gap(px(8.)).flex_wrap().children(
                words
                    .yes
                    .iter()
                    .enumerate()
                    .map(|(ix, label)| yes(ix, label, cx))
                    .collect::<Vec<_>>(),
            )
        });
        Some(
            bar::bar("browser-password", cx)
                .flex_col()
                .h(to_rems(BAR_HEIGHT))
                // Two lines of headline and three of note fit.
                .line_height(to_rems(16.))
                .overflow_hidden()
                .py(px(8.))
                .gap(px(4.))
                .child(
                    h_flex()
                        .flex_none()
                        .min_h(to_rems(24.))
                        .gap(px(8.))
                        .child(bar::mark(Lucide::KeyRound, cx))
                        .child(
                            div()
                                .id("browser-password-headline")
                                .flex_1()
                                .min_w_0()
                                // Two lines before it's cut: it names the site and the account.
                                .whitespace_normal()
                                .line_clamp(2)
                                .text_ellipsis()
                                .font_weight(FontWeight::MEDIUM)
                                .child(words.headline.clone()),
                        )
                        .child(
                            h_flex()
                                .flex_none()
                                .gap(px(8.))
                                .children(no)
                                .children(beside),
                        ),
                )
                .child(
                    v_flex()
                        .id("browser-password-note")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .pl(px(20.)) // scale: ok, under the words, past the mark
                        .gap(px(4.))
                        .children(accounts)
                        .child(
                            div()
                                .whitespace_normal()
                                .text_color(theme.muted_foreground)
                                .child(words.note),
                        ),
                )
                .into_any_element(),
        )
    }

    /// What the Browser knows of passwords, for the capture harness's `state`: never a
    /// password.
    #[cfg(feature = "shots")]
    pub(super) fn passwords_state(&self) -> Value {
        use trek_core::keychain::{Stays, stays};
        let kept = stays(Stays::Driver, || Vault::default().list()).ok();
        json!({
            "tabs": self.passwords.tabs.iter().map(|(id, t)| json!({
                "tab": id,
                "origin": t.origin,
                "password_field": t.password_field,
                "username_field": t.username_field,
                "shut": t.shut,
                "offers": t.offers.iter().map(|(e, f)| json!({
                    "username": e.username,
                    "site": e.site(),
                    "fill": format!("{f:?}"),
                })).collect::<Vec<_>>(),
                "filled": t.filled,
                // The frames with a sign-in, each by its own origin (never its key).
                "frames": t.frames.iter().map(|f| json!({
                    "origin": f.origin,
                    "password_field": f.password_field,
                    "username_field": f.username_field,
                    "offers": f.offers.iter().map(|(e, fill)| json!({
                        "username": e.username,
                        "site": e.site(),
                        "fill": format!("{fill:?}"),
                    })).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
                // What the toolbar's key offers for this tab: the sign-in's origin, and the
                // page around it for a frame's.
                "offered": self.password_offered(*id).map(|o| json!({
                    "origin": o.origin,
                    "within": o.frame.map(|(_, page)| page),
                    "accounts": o.offers.iter().map(|(e, _)| e.username.clone()).collect::<Vec<_>>(),
                })),
            })).collect::<Vec<_>>(),
            "bar": self.passwords.bar.as_ref().map(|(a, _)| {
                let w = words(a);
                json!({
                    "tab": a.tab(),
                    "origin": a.origin(),
                    "within": a.within(),
                    "kind": match a { BarAsk::Fill { .. } => "fill", BarAsk::Save { .. } => "save", BarAsk::Busy { .. } => "busy", BarAsk::Reload { .. } => "reload" },
                    "headline": w.headline,
                    "note": w.note,
                    "no": w.no,
                    "yes": w.yes,
                })
            }),
            "kept": kept.as_ref().map(|l| l.len()),
            "list": kept.unwrap_or_default().iter().take(50).map(|e| json!({
                "site": e.site(),
                "origin": e.origin,
                "username": e.username,
                "source": e.source,
                "used": e.last_used.is_some(),
            })).collect::<Vec<_>>(),
        })
    }

    /// The capture harness's `password yes [n]|no|offer`.
    #[cfg(feature = "shots")]
    pub(super) fn password_shots(
        &mut self,
        arg: &str,
        cx: &mut Context<Self>,
    ) -> anyhow::Result<()> {
        match arg.split_once(' ').unwrap_or((arg, "")) {
            ("offer", _) => {
                let tab = self.active;
                anyhow::ensure!(
                    self.password_offer().is_some() && self.password_open_offer(tab, cx),
                    "browser password offer: the toolbar offers no password"
                );
            }
            ("no", _) => {
                anyhow::ensure!(self.passwords.bar.is_some(), "browser password: no bar");
                self.password_no(cx)
            }
            ("yes", n) => {
                anyhow::ensure!(self.passwords.bar.is_some(), "browser password: no bar");
                self.password_yes(n.trim().parse().unwrap_or(0), cx)
            }
            // The keyring is locked, until `unlock` (the toolbar's key then).
            ("shut", _) => SHUT.store(true, Ordering::Relaxed),
            ("unlock", _) => {
                anyhow::ensure!(
                    self.password_shut(),
                    "browser password unlock: nothing is locked"
                );
                self.password_unlock(cx)
            }
            // The few minutes a confirmed fill holds for are over.
            ("ask-again", _) => {
                confirmations().take();
            }
            // This computer has nowhere safe for passwords, or no way to ask (`why`; none: it has).
            ("nowhere", why) => {
                *NOWHERE
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                    (!why.is_empty()).then(|| Said::from(why));
                crate::settings_view::passwords::list_changed();
            }
            _ => anyhow::bail!(
                "browser password offer|yes [n]|no|ask-again|shut|unlock|nowhere [why]"
            ),
        }
        Ok(())
    }
}

const DOTS: &str = "••••••••";

/// `text` with each of `secrets` in it put as dots, and the start of one that a cut (`…`) left at
/// the end of what's before it: the page's side cuts long names and texts before they come here.
fn redact_text(text: &mut String, secrets: &[&str]) {
    for s in secrets {
        if text.contains(s) {
            *text = text.replace(s, DOTS);
        }
    }
    if !text.contains('…') {
        return;
    }
    let parts: Vec<&str> = text.split('…').collect();
    let last = parts.len() - 1;
    let mut out = String::with_capacity(text.len());
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            out.push('…');
        }
        let end = part.trim_end();
        let cut = (i < last)
            .then(|| secrets.iter().filter_map(|s| start_at_end(end, s)).max())
            .flatten();
        match cut {
            Some(n) => {
                out.push_str(&end[..end.len() - n]);
                out.push_str(DOTS);
            }
            None => out.push_str(part),
        }
    }
    *text = out;
}

/// The shortest start of a secret Trek takes out of the end of a cut text: shorter ones are in half
/// of all words.
const MIN_START: usize = 3;

/// How many bytes at the end of `text` are the start of `secret` (the most there are).
fn start_at_end(text: &str, secret: &str) -> Option<usize> {
    secret
        .char_indices()
        .map(|(i, _)| i)
        .skip(MIN_START)
        .filter(|i| text.ends_with(&secret[..*i]))
        .last()
}

fn redact_value(v: &mut Value, secrets: &[&str]) {
    match v {
        Value::String(t) => redact_text(t, secrets),
        Value::Array(a) => a.iter_mut().for_each(|v| redact_value(v, secrets)),
        Value::Object(o) => o.values_mut().for_each(|v| redact_value(v, secrets)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    // Named one by one: the panel's glob of GPUI brings its own `test` attribute with it.
    use super::{
        BarAsk, CONFIRMED_FOR, Entry, Fill, FrameSignIn, JS, State, TabPasswords, Value, Zeroizing,
        frame_key, framed_directly, holds_still, offered, pages_around, redact_text, redact_value,
        tab_is_at, takes_the_bar, words,
    };

    /// The user's own password holds for the next few fills and no longer: by the computer's clock
    /// too, which goes on while it sleeps, and not at all once that was set back.
    #[test]
    fn a_confirmation_holds_for_a_few_minutes() {
        let at = (std::time::Instant::now(), std::time::SystemTime::now());
        let second = std::time::Duration::from_secs(1);
        let later = |by| (at.0 + by, at.1 + by);
        assert!(holds_still(at, at) && holds_still(at, later(CONFIRMED_FOR - second)));
        assert!(!holds_still(at, later(CONFIRMED_FOR)));
        assert!(!holds_still(at, (at.0 + second, at.1 + CONFIRMED_FOR)));
        assert!(!holds_still(at, (at.0 + second, at.1 - second)));
    }

    #[test]
    fn a_frame_could_be_in_any_page_at_that_site_or_at_none() {
        let shop = "https://shop.test/pay";
        let login = "https://login.test/";
        for (pages, could) in [
            (&[shop][..], &[0][..]),
            (&[login, shop], &[1]),
            (&[login], &[]),
            (&[], &[]),
            // Two at that site, or one that may have it from its maker.
            (&[shop, shop], &[0, 1]),
            (&[shop, "about:blank"], &[0, 1]),
            (&["", login, shop], &[0, 2]),
            (&["blob:https://shop.test/1", shop], &[0, 1]),
        ] {
            assert_eq!(pages_around("https://shop.test", pages), could, "{pages:?}");
        }
        assert_eq!(pages_around("null", &[shop]), Vec::<usize>::new());
    }

    #[test]
    fn a_page_is_at_its_own_origin_alone() {
        assert!(tab_is_at(
            "https://a.test/sign-in?next=/#top",
            "https://a.test"
        ));
        for (address, origin) in [
            ("https://a.test/", "https://b.test"),
            ("https://a.test/", "http://a.test"),
            ("https://a.test:8443/", "https://a.test"),
            ("https://a.test.b.test/", "https://a.test"),
            ("about:blank", "null"),
            ("trek://start", "trek://start"),
            ("", ""),
        ] {
            assert!(!tab_is_at(address, origin), "{address} {origin}");
        }
    }

    /// WebKitGTK says neither which page a message is from nor where that is: the page's own
    /// script says both, and answers to its own key alone. A frame's says where it is too.
    #[test]
    fn a_page_says_where_it_is_and_which_document() {
        let steps = "const m = sent.find((m) => m.kind === 'fields'); [m.at, /^[0-9a-f]{32}$/.test(m.document), __trekIs(m.document), __trekIs('0'.repeat(32)), __trekIs(''), 'frame' in m]";
        let Some(v) = in_a_sign_in(JS, &format!("{SITE}/in"), sign_in("/session", &[]), steps)
        else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(v, serde_json::json!([SITE, true, "yes", "no", "no", false]));
        let steps = "const m = sent.find((m) => m.kind === 'fields'); [m.at, 'document' in m, /^[0-9a-f]{32}$/.test(m.frame)]";
        let framed = format!("{SITE}/in#in-a-frame");
        let v = in_a_sign_in(JS, &framed, sign_in("/session", &[]), steps);
        assert_eq!(v, Some(serde_json::json!([SITE, false, true])));
    }

    #[test]
    fn a_filled_password_never_reaches_an_agent() {
        // Made at run time: no test holds anything shaped like a real secret.
        let pw = format!(
            "pw{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .subsec_nanos()
        );
        let text = format!("Typed: {pw}");
        let mut inner = serde_json::Map::new();
        inner.insert("value".into(), Value::String(pw.clone()));
        let mut outer = serde_json::Map::new();
        outer.insert("text".into(), Value::String(text));
        outer.insert("list".into(), Value::Array(vec![Value::Object(inner)]));
        let mut v = Value::Object(outer);
        redact_value(&mut v, &[pw.as_str()]);
        assert!(!v.to_string().contains(&pw), "{v}");
        assert_eq!(v["text"], "Typed: ••••••••");
        let mut e = format!("failed near {pw}");
        redact_text(&mut e, &[pw.as_str()]);
        assert!(!e.contains(&pw));
    }

    fn entry(user: &str, origin: &str) -> Entry {
        Entry {
            id: "id".into(),
            origin: origin.into(),
            username: user.into(),
            title: String::new(),
            has_note: false,
            created: 0,
            updated: 0,
            last_used: None,
            source: String::new(),
        }
    }

    #[test]
    fn the_bar_names_the_site_and_each_account() {
        let one = BarAsk::Fill {
            tab: 1,
            origin: "https://example.com".into(),
            within: None,
            frame: None,
            offers: vec![(entry("alice", "https://example.com"), Fill::Exact)],
        };
        let w = words(&one);
        assert_eq!(w.headline, "On example.com: fill “alice”?");
        assert_eq!(w.yes, vec!["Fill"]);
        let two = BarAsk::Fill {
            tab: 1,
            origin: "https://login.example.com".into(),
            within: None,
            frame: None,
            offers: vec![
                (entry("alice", "https://login.example.com"), Fill::Exact),
                (
                    entry("bob\u{202e}x\n", "https://example.com"),
                    Fill::SameSite,
                ),
            ],
        };
        let w = words(&two);
        assert_eq!(w.yes, vec!["alice", "bobx (example.com)"]);
        let save = BarAsk::Save {
            tab: 1,
            origin: "http://localhost:3000".into(),
            within: None,
            username: String::new(),
            password: Zeroizing::new("x".into()),
            update: true,
        };
        let w = words(&save);
        assert_eq!(
            w.headline,
            "On http://localhost:3000: update “no user name”?"
        );
        assert_eq!(w.yes, vec!["Update"]);
    }

    /// A sign-in in a frame is named by the frame's own site and the page it sits on, on every
    /// question the bar asks, and its note says so first, in case the headline is cut short.
    #[test]
    fn the_bar_names_a_frames_site_and_the_page_it_sits_on() {
        let (id, page) = (
            "https://idmsa.apple.example",
            "https://appstoreconnect.apple.example",
        );
        let asks = [
            BarAsk::Fill {
                tab: 1,
                origin: id.into(),
                within: Some(page.into()),
                frame: Some("k".into()),
                offers: vec![(entry("ada", id), Fill::Exact)],
            },
            BarAsk::Save {
                tab: 1,
                origin: id.into(),
                within: Some(page.into()),
                username: "ada".into(),
                password: Zeroizing::new("x".into()),
                update: false,
            },
            BarAsk::Busy {
                tab: 1,
                origin: id.into(),
                within: Some(page.into()),
            },
            BarAsk::Reload {
                tab: 1,
                origin: id.into(),
                within: Some(page.into()),
                windows: false,
            },
        ];
        let at = "idmsa.apple.example in a frame on appstoreconnect.apple.example";
        for ask in &asks {
            let w = words(ask);
            assert!(
                w.headline.starts_with(&format!("On {at}: ")),
                "{}",
                w.headline
            );
            assert!(
                w.note.starts_with(
                    "This sign-in is a frame from idmsa.apple.example on the page at appstoreconnect.apple.example. "
                ),
                "{}",
                w.note
            );
        }
        assert_eq!(words(&asks[0]).headline, format!("On {at}: fill “ada”?"));
        assert_eq!(words(&asks[1]).headline, format!("On {at}: save “ada”?"));
        assert!(
            words(&asks[1])
                .note
                .contains("keeps it for idmsa.apple.example")
        );
        // A password saved for another part of the site is named by the site it was saved for,
        // in a frame and on a page.
        let saved = "https://apple.example";
        for within in [Some(page.to_string()), None] {
            let w = words(&BarAsk::Fill {
                tab: 1,
                origin: id.into(),
                within: within.clone(),
                frame: within.as_ref().map(|_| "k".into()),
                offers: vec![(entry("ada", saved), Fill::SameSite)],
            });
            assert!(
                w.headline
                    .ends_with(": fill “ada”, saved for apple.example?"),
                "{}",
                w.headline
            );
            assert!(w.note.contains("saved for apple.example."), "{}", w.note);
            assert!(!w.note.contains("for idmsa"), "{}", w.note);
        }
        let both = words(&BarAsk::Fill {
            tab: 1,
            origin: id.into(),
            within: Some(page.into()),
            frame: Some("k".into()),
            offers: vec![
                (entry("ada", id), Fill::Exact),
                (entry("bo", saved), Fill::SameSite),
            ],
        });
        assert!(
            both.note
                .contains("saved for idmsa.apple.example or apple.example."),
            "{}",
            both.note
        );
        assert_eq!(both.yes, ["ada", "bo (apple.example)"]);
    }

    fn frame(key: &str, origin: &str, saved: &[(&str, &str)]) -> FrameSignIn {
        FrameSignIn {
            key: key.into(),
            origin: origin.into(),
            info: None,
            password_field: true,
            username_field: true,
            born: 1,
            offers: kept_for(origin, saved),
        }
    }

    /// What the vault offers at `origin`, as `Vault::for_page` reads it: `vault::fills`.
    fn kept_for(origin: &str, saved: &[(&str, &str)]) -> Vec<(Entry, Fill)> {
        let saved: Vec<Entry> = saved.iter().map(|(user, at)| entry(user, at)).collect();
        trek_passkeys::vault::offered(&saved, origin)
    }

    /// The key offers a frame's sign-in only what is kept for the frame's own origin: a frame
    /// from another site that dresses up as the page's sign-in is offered none of the page's
    /// passwords, and the page's own sign-in comes first.
    #[test]
    fn a_frame_is_offered_its_own_origins_passwords_never_the_pages() {
        let (bank, evil) = ("https://bank.example", "https://evil.example");
        let saved = [("ada", bank), ("ada", "https://login.bank.example")];
        // The bank's page holds no sign-in of its own; a frame from another site pretends to be it.
        let page = TabPasswords {
            origin: bank.into(),
            frames: vec![frame("a", evil, &saved)],
            ..Default::default()
        };
        assert!(page.frames[0].offers.is_empty());
        assert!(offered(&page).is_none(), "nothing for the look-alike");
        // A frame of the bank's own site, on a shop's page, is the bank's sign-in.
        let shop = TabPasswords {
            origin: "https://shop.example".into(),
            frames: vec![
                frame("a", evil, &saved),
                frame("b", "https://login.bank.example", &saved),
            ],
            ..Default::default()
        };
        let o = offered(&shop).unwrap();
        assert_eq!(o.origin, "https://login.bank.example");
        assert_eq!(
            o.frame,
            Some(("b".to_string(), "https://shop.example".to_string()))
        );
        assert_eq!(o.offers.len(), 2, "its own origin's, and its https site's");
        // A port, http, or another site's frame: nothing across.
        for other in [
            "https://login.bank.example:8443",
            "http://login.bank.example",
            "https://bank.example.evil.example",
        ] {
            assert!(kept_for(other, &saved).is_empty(), "{other}");
        }
        // The page's own sign-in, when Trek keeps one for it, comes before any frame's.
        let both = TabPasswords {
            origin: bank.into(),
            password_field: true,
            offers: kept_for(bank, &saved),
            frames: vec![frame("b", "https://login.bank.example", &saved)],
            ..Default::default()
        };
        let o = offered(&both).unwrap();
        assert_eq!((o.origin.as_str(), o.frame), (bank, None));
        // But a page's email box alone (a newsletter's) doesn't hide a frame's sign-in with a
        // password field; with none, the email box is what there is.
        let mut boxed = TabPasswords {
            origin: bank.into(),
            username_field: true,
            offers: kept_for(bank, &saved),
            frames: vec![frame("b", "https://login.bank.example", &saved)],
            ..Default::default()
        };
        let o = offered(&boxed).unwrap();
        assert_eq!(o.origin, "https://login.bank.example");
        boxed.frames[0].password_field = false;
        let o = offered(&boxed).unwrap();
        assert_eq!((o.origin.as_str(), o.frame), (bank, None));
        // A frame on a page that isn't a site's own (a file, a browser's page) is offered nothing.
        let local = TabPasswords {
            origin: "file://".into(),
            frames: vec![frame("b", "https://login.bank.example", &saved)],
            ..Default::default()
        };
        assert!(offered(&local).is_none());
    }

    /// What a page keeps of its frames: a frame of the page before isn't heard, nor a word from
    /// a frame that never said it had a sign-in; past eight, an email box alone goes before a
    /// sign-in; and what Trek reads for the page and its frames goes back to the one it was read
    /// for, or nowhere if that one went meanwhile.
    #[test]
    fn a_pages_frames_are_kept_heard_and_offered_each_their_own() {
        let (shop, bank, news) = (
            "https://shop.example",
            "https://login.bank.example",
            "https://news.example",
        );
        let mut t = TabPasswords {
            origin: shop.into(),
            born: 100,
            ..Default::default()
        };
        assert!(!t.frame_said("old", bank.into(), None, (true, true), 99));
        assert!(t.frames.is_empty(), "a frame of the page before");
        assert!(t.frame_said("b", bank.into(), None, (true, true), 100));
        assert!(t.knows_frame("b", bank));
        assert!(!t.knows_frame("b", news), "its key, from another origin");
        assert!(
            !t.knows_frame("old", bank),
            "a key that never said it had a sign-in"
        );
        // The same word again is no news (Trek reads nothing again for it).
        assert!(!t.frame_said("b", bank.into(), None, (true, true), 100));
        // Its fields change: the same frame, not another.
        assert!(t.frame_said("b", bank.into(), None, (false, true), 100));
        assert_eq!((t.frames.len(), t.frames[0].password_field), (1, false));
        t.frame_said("b", bank.into(), None, (true, true), 100);
        t.frame_said("box", news.into(), None, (false, true), 101);
        for n in 0..6 {
            t.frame_said(&format!("s{n}"), bank.into(), None, (true, true), 102);
        }
        t.frame_said("late", bank.into(), None, (true, true), 103);
        assert_eq!(t.frames.len(), 8);
        assert!(!t.knows_frame("box", news), "the email box went first");
        assert!(t.knows_frame("b", bank) && t.knows_frame("late", bank));

        let saved = [("p", shop), ("b", bank), ("n", news)];
        let mut t = TabPasswords {
            origin: shop.into(),
            password_field: true,
            ..Default::default()
        };
        t.frame_said("n", news.into(), None, (false, true), 0);
        t.frame_said("e", "https://evil.example".into(), None, (false, false), 0);
        t.frame_said("b", bank.into(), None, (true, false), 0);
        let (page, frames) = t.wants_offers(true);
        assert_eq!(page.as_deref(), Some(shop));
        assert_eq!(
            frames,
            vec![
                ("n".to_string(), news.to_string()),
                ("b".to_string(), bank.to_string())
            ],
            "only frames with a sign-in's field"
        );
        // Frame "n" went while the vault was read.
        t.frames.retain(|f| f.key != "n");
        let found = page
            .iter()
            .chain(frames.iter().map(|(_, o)| o))
            .map(|o| kept_for(o, &saved))
            .collect();
        t.take_offers(page, frames, found);
        let users = |o: &[(Entry, Fill)]| -> Vec<String> {
            o.iter().map(|(e, _)| e.username.clone()).collect()
        };
        assert_eq!(users(&t.offers), ["p"]);
        let each: Vec<(&str, Vec<String>)> = t
            .frames
            .iter()
            .map(|f| (f.key.as_str(), users(&f.offers)))
            .collect();
        assert_eq!(each, vec![("e", vec![]), ("b", vec!["b".to_string()])]);
        // Switched off: nothing is read, and what was on offer goes.
        let (page, frames) = t.wants_offers(false);
        assert!(page.is_none() && frames.is_empty());
        assert!(t.offers.is_empty() && t.frames.iter().all(|f| f.offers.is_empty()));
    }

    #[test]
    fn a_frames_key_is_the_scripts_shape_or_nothing() {
        let key = "0123456789abcdef0123456789ABCDEF";
        assert_eq!(
            frame_key(&format!(r#"{{"kind":"fields","frame":"{key}"}}"#)).as_deref(),
            Some(key)
        );
        for bad in [
            r#"{"kind":"fields"}"#,
            r#"{"frame":"0123"}"#,
            r#"{"frame":"0123456789abcdef0123456789abcdeg"}"#,
            r#"{"frame":"'); alert(1); ('0123456789abcdef01"}"#,
            "not json",
        ] {
            assert_eq!(frame_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_script_is_whole() {
        assert!(JS.contains("__trekFill") && JS.contains("isTrusted"));
        assert!(!JS.contains("eval("));
    }

    #[test]
    fn a_page_a_script_reached_waits_for_a_reload_however_many_came_since() {
        let mut s = State::default();
        let site = |s: &mut State, tab: u64, origin: &str| {
            let t = s.tabs.entry(tab).or_default();
            t.origin = origin.into();
            t.born = 1;
        };
        site(&mut s, 1, "https://a.example");
        site(&mut s, 2, "https://other.example");
        site(&mut s, 3, "https://a.example");
        s.script_ran(3);
        s.page_went(3, 5);
        assert!(s.reached_by_script(1) && !s.reached_by_script(2));
        for tab in 10..(10 + super::MAX_SCRIPTS as u64 + 5) {
            site(&mut s, tab, "https://elsewhere.example");
            s.script_ran(tab);
            s.page_went(tab, 6);
        }
        assert!(!s.scripts.iter().any(|r| r.tab == 3), "its record is gone");
        assert!(s.reached_by_script(1) && !s.reached_by_script(2));
    }

    /// A sign-in box framed by another site's page is the same sign-in site a script in another
    /// tab could reach: a fill into the frame waits for a reload, however many scripts ran
    /// since, and a page that came after the script's went is clear of it.
    #[test]
    fn a_frame_a_script_could_reach_waits_for_a_reload_however_many_came_since() {
        let mut s = State::default();
        let site = |s: &mut State, tab: u64, origin: &str, born: u64| {
            let t = s.tabs.entry(tab).or_default();
            t.origin = origin.into();
            t.born = born;
        };
        // A shop's page frames the sign-in box of idbox.example; an agent ran a script at
        // that site in tab 3 while the shop's page was there.
        let (shop, id, pay) = (
            "https://frameshop.example",
            "https://idbox.example",
            "https://paybox.example",
        );
        site(&mut s, 1, shop, 1);
        site(&mut s, 3, "https://login.idbox.example", 1);
        s.script_ran(3);
        assert_eq!(s.scripted_beside_frame(1, id), [3]);
        assert!(s.scripted_beside_frame(1, pay).is_empty());
        assert!(
            !s.reached_by_script(1),
            "the shop's own page isn't that site"
        );
        s.page_went(3, 5);
        assert_eq!(s.scripted_beside_frame(1, id), [3]);
        for tab in 10..(10 + super::MAX_SCRIPTS as u64 + 5) {
            site(&mut s, tab, "https://elsewhere-frames.example", 1);
            s.script_ran(tab);
            s.page_went(tab, 6);
        }
        assert!(!s.scripts.iter().any(|r| r.tab == 3), "its record is gone");
        assert_eq!(s.scripted_beside_frame(1, id), [3]);
        assert!(s.scripted_beside_frame(1, pay).is_empty());
        assert!(!s.reached_by_script(1));
        // The page reloaded since: what the script left in the frame went with it.
        s.page_went(1, 7);
        site(&mut s, 1, shop, 20);
        assert!(s.scripted_beside_frame(1, id).is_empty());
        // Scripts at more sites than a page keeps count of, forgotten while it stayed: then a
        // frame of any site waits.
        site(&mut s, 2, shop, 1);
        for n in 0..(super::MAX_SCRIPTS + super::MAX_BESIDE + 2) as u64 {
            site(&mut s, 1000 + n, &format!("https://s{n}.beside.example"), 1);
            s.script_ran(1000 + n);
            s.page_went(1000 + n, 9);
        }
        assert!(!s.scripted_beside_frame(2, pay).is_empty());
        assert!(
            s.scripted_beside_frame(1, pay).is_empty(),
            "begun after they went"
        );
    }

    #[test]
    fn another_tab_of_the_site_can_reach_what_trek_filled() {
        let mut s = State::default();
        let tab = |origin: &str, filled: bool| TabPasswords {
            origin: origin.into(),
            filled,
            ..Default::default()
        };
        s.tabs.insert(1, tab("https://login.example.com", true));
        s.tabs.insert(2, tab("https://login.example.com", false));
        // The same site, and a blank popup, which has its opener's origin; not another site's.
        assert!(s.filled_within_reach(2, "https://login.example.com"));
        assert!(s.filled_within_reach(2, "https://www.example.com"));
        assert!(s.filled_within_reach(3, ""));
        assert!(!s.filled_within_reach(3, "https://example.net"));
        // The tab itself is asked about as such, and a page with nothing in it isn't.
        assert!(!s.filled_within_reach(1, "https://login.example.com"));
        s.tabs.get_mut(&1).unwrap().filled = false;
        assert!(!s.filled_within_reach(2, "https://login.example.com"));
    }

    /// A sign-in box Trek filled in a frame is within reach of its own site's pages in other
    /// tabs (a popup of that site reads `opener[0].document`), whatever site the page around
    /// the frame is: a script there is asked about as one beside a filled page.
    #[test]
    fn another_tab_of_a_filled_frames_site_can_reach_what_trek_filled() {
        let mut s = State::default();
        let tab = |origin: &str| TabPasswords {
            origin: origin.into(),
            ..Default::default()
        };
        s.tabs.insert(1, tab("https://shop.example.net"));
        let id = "https://id.example.com";
        assert!(!s.filled_within_reach(2, id));
        s.filled_in_frame(1, id);
        assert!(s.tabs[&1].filled, "the page around it holds a fill");
        assert!(s.filled_within_reach(2, id));
        assert!(s.filled_within_reach(2, "https://login.example.com"));
        assert!(
            s.filled_within_reach(2, "https://www.example.net"),
            "and the shop's own"
        );
        assert!(!s.filled_within_reach(2, "https://example.org"));
        assert!(
            !s.filled_within_reach(1, id),
            "the tab itself is asked about as such"
        );
        // The page went: so did the frame, and what was in it.
        s.page_went(1, 5);
        assert!(!s.filled_within_reach(2, id));
    }
    /// Run `script` in a page at `address` (`fixtures/fill_page.js`); `None` without node.
    fn in_a_sign_in(script: &str, address: &str, markup: Value, steps: &str) -> Option<Value> {
        use std::io::Write as _;
        let mut child = std::process::Command::new("node")
            .args(["-e", include_str!("fixtures/fill_page.js")])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let input = serde_json::json!([script, address, markup, steps]).to_string();
        // Only a missing node is a reason to skip.
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        Some(serde_json::from_slice(&output.stdout).unwrap())
    }

    const SITE: &str = "https://login.example.com";

    /// Which document it is, as the page told Trek.
    const HERE: &str = "const here = String((sent.find((m) => m.kind === 'fields') || {}).born);";

    /// A sign-in whose form goes to `action`, with `more` in it.
    fn sign_in(action: &str, more: &[Value]) -> Value {
        let mut out = vec![
            serde_json::json!(["form", { "id": "f", "action": action }, null]),
            serde_json::json!(["input", { "id": "user", "type": "email", "data-trek-ref": "e1" }, "f"]),
            serde_json::json!(["input", { "id": "pw", "type": "password", "data-trek-ref": "e2" }, "f"]),
        ];
        out.extend(more.iter().cloned());
        Value::Array(out)
    }

    /// In a frame the script tells Trek nothing, and fills only when Trek means that frame: for
    /// the frame's own origin, in the document it had when the user was asked. The page's own
    /// frame doesn't take a fill meant for a frame, nor a frame one meant for the page.
    #[test]
    fn a_frame_fills_only_when_trek_means_that_frame() {
        let fill = format!(
            "const fill = (v, born, framed, at) => __trekFillRef(at || '{SITE}', 'e2', 'password', v, '', born, framed); "
        );
        let Some(v) = in_a_sign_in(
            JS,
            &format!("{SITE}/box#in-a-frame"),
            sign_in("/session", &[]),
            &format!(
                "{fill} const ok = fill(null, '', 'yes'); const born = ok.slice(3); [/^ok#\\d+$/.test(ok), fill(null, '', 'no'), fill('made-up', born, 'no'), fill('made-up', 'x', 'yes'), fill('made-up', born, 'yes', 'https://shop.example'), el('pw').value, fill('made-up', born, 'yes'), el('pw').value, sent.some((m) => JSON.stringify(m).includes('made-up'))]"
            ),
        ) else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(
            v,
            serde_json::json!([
                true, "moved", "moved", "moved", "moved", "", "filled", "made-up", false
            ])
        );
        let v = in_a_sign_in(
            JS,
            &format!("{SITE}/signin"),
            sign_in("/session", &[]),
            &format!(
                "{fill} {HERE} [fill(null, '', 'yes'), fill('made-up', here, 'yes'), el('pw').value, fill(null, '', 'no')]"
            ),
        )
        .unwrap();
        assert_eq!(v, serde_json::json!(["moved", "moved", "", "ok"]));
    }

    /// A sign-in with a Sign In button, for a click of the user's.
    fn with_button() -> Value {
        sign_in(
            "/session",
            &[serde_json::json!(["button", { "id": "go" }, "f"])],
        )
    }

    /// On Linux a frame is filled by the reply to a message of its own: once for each, not by one that
    /// comes too late, and it says that it was filled.
    #[test]
    fn a_frame_fills_from_the_reply_to_its_own_message() {
        let steps = format!(
            "const k = sent[0].frame; const turn = () => new Promise((r) => setImmediate(r)); \
             const fill = (until, key) => ({{ o: '{SITE}', u: 'ada', p: 'made-up', k: key, until }}); \
             const tell = async (what) => {{ line.reply(JSON.stringify(what)); await turn(); return line.said.at(-1).answer; }}; \
             (async () => {{ \
               const first = [line.said.length, line.said[0].frame === k, line.said[0].answer]; \
               const again = await tell({{ again: true }}); \
               const late = await tell(fill(Date.now() - 1, k)); \
               const other = await tell(fill(Date.now() + 5000, 'f'.repeat(32))); \
               const untouched = el('pw').value; \
               const before = sent.length; \
               const did = await tell(fill(Date.now() + 5000, k)); \
               return [first, again, late, other, untouched, did, el('pw').value, sent.slice(before).map((m) => [m.kind, m.filled]), line.said.length, JSON.stringify(sent).includes('made-up')]; \
             }})()"
        );
        let framed = format!("{SITE}/box#in-a-frame+with-a-line");
        let Some(v) = in_a_sign_in(JS, &framed, with_button(), &steps) else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(
            v,
            serde_json::json!([
                [1, true, ""],
                "",
                "moved",
                "moved",
                "",
                "filled",
                "made-up",
                [["fields", true]],
                5,
                false
            ])
        );
        // The page itself is filled by Trek's call, and opens none.
        let page = format!("{SITE}/in#with-a-line");
        let v = in_a_sign_in(JS, &page, with_button(), "line.said.length");
        assert_eq!(v, Some(serde_json::json!(0)));
    }

    /// A frame's sign-in (Apple's inside App Store Connect) says its fields and what the user sent
    /// there, each under a key of its own document's that names no other; it fills only when Trek
    /// names that key, at the frame's own origin, and never with the page's.
    #[test]
    fn a_frames_sign_in_speaks_under_its_own_key_and_fills_only_when_named() {
        let steps = format!(
            "const k = (sent[0] || {{}}).frame; \
             el('user').value = 'ada'; fire('keydown', 'pw'); el('pw').value = 'typed-in-the-frame'; fire('input', 'pw'); fire('click', 'go'); \
             const said = sent.map((m) => [m.kind, m.frame === k, m.ancestors]); \
             const sub = sent.find((m) => m.kind === 'submitted') || {{}}; \
             const fill = (o, key) => __trekFill(o, 'ada', 'made-up', key); \
             const tries = [fill('{SITE}', ''), fill('{SITE}', 'f'.repeat(32)), fill('https://shop.example', k)]; \
             const untouched = el('pw').value; \
             const did = fill('{SITE}', k); \
             const before = sent.length; fire('click', 'go'); \
             [/^[0-9a-f]{{32}}$/.test(k), said, [sub.username, sub.password], tries, untouched, did, el('pw').value, sent.length - before]"
        );
        let Some(v) = in_a_sign_in(JS, &format!("{SITE}/box#in-a-frame"), with_button(), &steps)
        else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(
            v,
            serde_json::json!([
                true,
                [
                    ["fields", true, ["https://page.example"]],
                    ["submitted", true, ["https://page.example"]]
                ],
                ["ada", "typed-in-the-frame"],
                ["moved", "moved", "moved"],
                "typed-in-the-frame",
                "filled",
                "made-up",
                0
            ])
        );
        // The page itself takes no frame's key.
        let page = in_a_sign_in(
            JS,
            &format!("{SITE}/signin"),
            with_button(),
            &format!("[sent[0].frame === undefined, __trekFill('{SITE}', 'ada', 'made-up', 'f'.repeat(32)), el('pw').value]"),
        )
        .unwrap();
        assert_eq!(page, serde_json::json!([true, "moved", ""]));
    }

    /// A frame sends what the user typed there, never what its own script put in its fields: a
    /// form it filled itself, changed after the user typed, or typed into with no key of the
    /// user's on that field (`execCommand`'s input is the engine's, so trusted), waits for one
    /// click in vain. The page's own sign-in is as before.
    #[test]
    fn a_frame_sends_only_what_the_user_typed_there() {
        let count = "sent.filter((m) => m.kind === 'submitted').length";
        let steps = format!(
            "el('user').value = 'ada'; el('pw').value = 'set-by-the-frame'; fire('click', 'go'); \
             const filled = {count}; \
             fire('keydown', 'pw'); el('pw').value = 'typ'; fire('input', 'pw'); el('pw').value = 'changed-after'; fire('click', 'go'); \
             const changed = {count}; \
             el('pw').value = 'no-key-of-the-users'; fire('input', 'pw'); fire('click', 'go'); \
             const keyless = {count}; \
             fire('keydown', 'user'); el('pw').value = 'key-on-another-field'; fire('input', 'pw'); fire('click', 'go'); \
             const elsewhere = {count}; \
             fire('keydown', 'pw'); el('pw').value = 'typed-at-last'; fire('input', 'pw'); fire('click', 'go'); \
             const sub = sent.filter((m) => m.kind === 'submitted'); \
             [filled, changed, keyless, elsewhere, sub.map((m) => m.password)]"
        );
        let Some(v) = in_a_sign_in(JS, &format!("{SITE}/box#in-a-frame"), with_button(), &steps)
        else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(v, serde_json::json!([0, 0, 0, 0, ["typed-at-last"]]));
        let page = in_a_sign_in(
            JS,
            &format!("{SITE}/signin"),
            with_button(),
            "el('user').value = 'ada'; el('pw').value = 'set-by-the-page'; fire('click', 'go'); \
             sent.filter((m) => m.kind === 'submitted').map((m) => [m.password, 'ancestors' in m])",
        )
        .unwrap();
        assert_eq!(page, serde_json::json!([["set-by-the-page", false]]));
    }

    /// With saving off a frame says nothing, until Trek fills it for an agent: then it says so
    /// (no value), as it does again when the back/forward cache brings it back.
    #[test]
    fn a_frame_trek_filled_says_so_with_saving_off() {
        let steps = format!(
            "const quiet = sent.length; \
             const ok = __trekFillRef('{SITE}', 'e2', 'password', null, '', '', 'yes'); \
             const did = __trekFillRef('{SITE}', 'e2', 'password', 'made-up', '', ok.slice(3), 'yes'); \
             [quiet, did, sent.map((m) => [m.kind, m.filled]), JSON.stringify(sent).includes('made-up')]"
        );
        let off = format!("globalThis.__trekKeep = false;{JS}");
        let address = format!("{SITE}/box#in-a-frame");
        let Some(v) = in_a_sign_in(&off, &address, sign_in("/session", &[]), &steps) else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(
            v,
            serde_json::json!([0, "filled", [["fields", true]], false])
        );
    }

    /// A frame is heard only with no other site's frame between it and the page: frames of the
    /// page's site or of its own between are fine; an advert's, an opaque one's, or a list that
    /// isn't the page's isn't.
    #[test]
    fn a_frame_inside_another_sites_frame_is_not_heard() {
        let (shop, id, ad) = (
            "https://shop.example",
            "https://login.bank.example",
            "https://ads.example",
        );
        let ok = |list: Value, page: &str| framed_directly(&list, id, page);
        assert!(ok(serde_json::json!([shop]), shop));
        assert!(
            ok(serde_json::json!([shop]), ""),
            "the page not heard from yet"
        );
        assert!(ok(serde_json::json!(["https://bank.example", shop]), shop));
        assert!(ok(
            serde_json::json!(["https://www.shop.example", shop]),
            shop
        ));
        for (list, page) in [
            (serde_json::json!([ad, shop]), shop),
            (serde_json::json!([id, ad, shop]), shop),
            (serde_json::json!(["null", shop]), shop),
            (serde_json::json!([ad]), shop),
            (serde_json::json!([shop]), "https://other.example"),
            (serde_json::json!([]), shop),
            (serde_json::json!([1, shop]), shop),
            (serde_json::json!(null), shop),
            (serde_json::json!(["null"]), ""),
        ] {
            assert!(!ok(list.clone(), page), "{list} on {page}");
        }
    }

    /// What the user sent in a frame doesn't take the bar from another sign-in's question, nor
    /// from Touch ID under way; a page's own sign-in does, and a frame's takes it from a question
    /// about that frame's own site.
    #[test]
    fn a_frames_save_offer_waits_behind_another_question() {
        let (shop, id) = ("https://shop.example", "https://login.bank.example");
        let save = |tab: u64, origin: &str| BarAsk::Save {
            tab,
            origin: origin.into(),
            within: None,
            username: "ada".into(),
            password: Zeroizing::new("x".into()),
            update: false,
        };
        let busy = BarAsk::Busy {
            tab: 1,
            origin: id.into(),
            within: Some(shop.into()),
        };
        assert!(takes_the_bar(None, 1, id, true));
        assert!(!takes_the_bar(Some(&save(1, shop)), 1, id, true));
        assert!(!takes_the_bar(Some(&save(2, id)), 1, id, true));
        assert!(!takes_the_bar(Some(&busy), 1, id, true));
        assert!(takes_the_bar(Some(&save(1, id)), 1, id, true));
        assert!(takes_the_bar(Some(&save(1, id)), 1, shop, false));
    }

    /// A frame too small to hold a sign-in, or a document with an origin all its own (a sandboxed
    /// frame), says nothing, sends nothing, and takes no fill; nor does a frame made small after
    /// it spoke, nor any frame with saving turned off.
    #[test]
    fn a_tiny_or_sandboxed_frame_says_and_takes_nothing() {
        let steps = format!(
            "el('user').value = 'ada'; el('pw').value = 'typed'; fire('click', 'go'); \
             [sent.length, __trekFill('{SITE}', 'ada', 'made-up', (sent[0] || {{}}).frame || 'x'), el('pw').value]"
        );
        for at in ["#in-a-frame+tiny", "#in-a-frame+sandboxed"] {
            let Some(v) = in_a_sign_in(JS, &format!("{SITE}/box{at}"), with_button(), &steps)
            else {
                return;
            };
            assert_eq!(v, serde_json::json!([0, "moved", "typed"]), "{at}");
        }
        // It spoke at a size to see, under its key; then the page around it shrank it to a dot.
        let shrunk = format!(
            "el('pw').value = 'typed'; const k = sent[0].frame; innerWidth = 1; innerHeight = 1; \
             [/^[0-9a-f]{{32}}$/.test(k), __trekFill('{SITE}', 'ada', 'made-up', k), el('pw').value]"
        );
        let address = format!("{SITE}/box#in-a-frame");
        let Some(v) = in_a_sign_in(JS, &address, with_button(), &shrunk) else {
            return;
        };
        assert_eq!(v, serde_json::json!([true, "moved", "typed"]));
        let off = format!("globalThis.__trekKeep = false;{JS}");
        let Some(v) = in_a_sign_in(&off, &address, with_button(), &steps) else {
            return;
        };
        assert_eq!(v, serde_json::json!([0, "moved", "typed"]), "turned off");
    }

    /// A sign-in built of web components keeps its fields in open shadow roots (Reddit's): Trek
    /// sees them, hears the user's click on a button in one and their Enter in a field, fills
    /// them, and takes no click the page made up.
    #[test]
    fn a_sign_in_in_shadow_roots_is_seen_saved_and_filled() {
        let markup = serde_json::json!([
            ["form", { "id": "f" }, null],
            ["faceplate-text-input", { "id": "uhost", "name": "username" }, "f"],
            ["input", { "id": "user", "type": "text", "name": "username" }, "shadow:uhost"],
            ["faceplate-text-input", { "id": "phost", "type": "password" }, "f"],
            ["input", { "id": "pw", "type": "password", "name": "password" }, "shadow:phost"],
            ["faceplate-button", { "id": "bhost" }, "f"],
            ["button", { "id": "go" }, "shadow:bhost"],
        ]);
        let steps = format!(
            "const first = [sent[0].kind, sent[0].password, sent[0].username]; \
             el('user').value = 'ada'; el('pw').value = 'typed-in-a-shadow-root'; \
             fire('click', 'go', {{ isTrusted: false }}); const madeUp = sent.length; \
             fire('click', 'go'); \
             el('pw').value = 'typed-again'; fire('keydown', 'pw', {{ key: 'Enter' }}); \
             const got = sent.slice(1).map((m) => [m.kind, m.username, m.password]); \
             [first, madeUp, got, __trekFill('{SITE}', 'grace', 'made-up', ''), el('user').value, el('pw').value]"
        );
        let Some(v) = in_a_sign_in(JS, &format!("{SITE}/login"), markup, &steps) else {
            return;
        };
        assert_eq!(
            v,
            serde_json::json!([
                ["fields", true, true],
                1,
                [
                    ["submitted", "ada", "typed-in-a-shadow-root"],
                    ["submitted", "ada", "typed-again"]
                ],
                "filled",
                "grace",
                "made-up"
            ])
        );
    }

    #[test]
    fn a_fill_goes_into_the_sites_own_page_and_the_field_it_was_allowed_for() {
        let fill = format!(
            "{HERE} const fill = (ref, kind, v, sends) => __trekFillRef('{SITE}', ref, kind, v, sends, here); "
        );
        let run = |address: &str, markup: Value, steps: &str| {
            in_a_sign_in(JS, address, markup, &format!("{fill}{steps}"))
        };
        let at = format!("{SITE}/signin");
        let Some(v) = run(
            &at,
            sign_in("/session", &[]),
            "[fill('e2', 'password', null), fill('e2', 'password', 'made-up', ''), el('pw').value, __trekHolds()]",
        ) else {
            return; // no node here (CI on Windows)
        };
        assert_eq!(v, serde_json::json!(["ok", "filled", "made-up", "filled"]));
        let refused = |address: &str, markup: Value, before: &str, r: &str, kind: &str| {
            run(
                address,
                markup,
                &format!(
                    "{before} const said = [fill('{r}', '{kind}', null), fill('{r}', '{kind}', 'made-up', '')]; [...said, [el('pw').value, el('user').value].join('')]"
                ),
            )
            .unwrap()
        };
        let no = |why: &str| serde_json::json!([why, why, ""]);
        // A page a script made has its site's origin, and whatever the script wrote in it.
        let made = format!("blob:{SITE}/0d1e2f30-1111-4222-8333-444455556666");
        assert_eq!(
            refused(&made, sign_in("", &[]), "", "e2", "password"),
            no("moved")
        );
        let offered = run(&made, sign_in("", &[]), "sent").unwrap();
        assert!(
            offered
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["password"] == false),
            "nor is the user's own fill offered there: {offered}"
        );
        let own = run(
            &made,
            sign_in("", &[]),
            &format!("[__trekFill('{SITE}', 'ada', 'made-up'), el('pw').value]"),
        );
        assert_eq!(own.unwrap(), serde_json::json!(["moved", ""]));
        // Another origin, look-alike or not.
        for other in [
            "https://login.examp1e.com/signin",
            "http://login.example.com/signin",
        ] {
            assert_eq!(
                refused(other, sign_in("", &[]), "", "e2", "password"),
                no("moved")
            );
        }
        // A page in a frame, one an agent's script was in, and a ref the page copied.
        let top = "globalThis.top = {}; window.top = {};";
        assert_eq!(
            refused(&at, sign_in("", &[]), top, "e2", "password"),
            no("moved")
        );
        assert_eq!(
            refused(&at, sign_in("", &[]), "__trekScripted();", "e2", "password"),
            no("scripted")
        );
        let copy =
            serde_json::json!(["input", { "type": "password", "data-trek-ref": "e2" }, null]);
        assert_eq!(
            refused(&at, sign_in("", &[copy]), "", "e2", "password"),
            no("copied")
        );
        // A field that shows what's in it, and one that can't be seen.
        assert_eq!(
            refused(&at, sign_in("", &[]), "", "e1", "password"),
            no("kind")
        );
        let hide = "el('pw').attrs.gone = 1;";
        assert_eq!(
            refused(&at, sign_in("", &[]), hide, "e2", "password"),
            no("hidden")
        );
        // One the page empties as it's filled.
        let cleared = run(
            &at,
            sign_in("", &[]),
            "el('pw').addEventListener('input', () => { el('pw').value = ''; }); fill('e2', 'password', 'made-up', '')",
        );
        assert_eq!(cleared.unwrap(), "cleared");
    }

    #[test]
    fn a_form_that_goes_to_another_site_is_named_and_filled_only_as_it_was_asked() {
        let ask = format!("const ask = __trekFillRef('{SITE}', 'e2', 'password', null); ");
        let run = |markup: Value, steps: &str| {
            in_a_sign_in(
                JS,
                &format!("{SITE}/signin"),
                markup,
                &format!("{ask}{steps}"),
            )
        };
        let Some(own) = run(sign_in("/session", &[]), "ask") else {
            return;
        };
        assert_eq!(own, "ok");
        let away = "https://collect.example.net";
        assert_eq!(
            run(sign_in(&format!("{away}/x"), &[]), "ask").unwrap(),
            format!("ok {away}")
        );
        // A field called `action` hides the form's own property, not its address.
        let hides = serde_json::json!(["input", { "name": "action" }, "f"]);
        assert_eq!(
            run(sign_in(&format!("{away}/x"), &[hides]), "ask").unwrap(),
            format!("ok {away}")
        );
        // A button's own address, in the form or outside it.
        for button in [
            serde_json::json!(["button", { "formaction": "//collect.example.net/y" }, "f"]),
            serde_json::json!(["button", { "form": "f", "formaction": format!("{away}/y") }, null]),
        ] {
            assert_eq!(
                run(sign_in("", &[button]), "ask").unwrap(),
                format!("ok {away}")
            );
        }
        // One that submits nothing sends it nowhere.
        let idle = serde_json::json!(["button", { "type": "button", "formaction": format!("{away}/y") }, "f"]);
        assert_eq!(run(sign_in("/session", &[idle]), "ask").unwrap(), "ok");
        // Moved while the user was asked.
        let moved = format!(
            "{HERE} el('f').attrs.action = '{away}/x'; [__trekFillRef('{SITE}', 'e2', 'password', 'made-up', '', here), el('pw').value, __trekFillRef('{SITE}', 'e2', 'password', 'made-up', '{away}', here)]"
        );
        assert_eq!(
            run(sign_in("/session", &[]), &moved).unwrap(),
            serde_json::json!(["sends", "", "filled"])
        );
        // Moved by the page as the field got the focus, before anything was in it.
        let on_focus = format!(
            "{HERE} el('pw').addEventListener('focus', () => {{ el('f').attrs.action = '{away}/x'; }}); [__trekFillRef('{SITE}', 'e2', 'password', 'made-up', '', here), el('pw').value]"
        );
        assert_eq!(
            run(sign_in("/session", &[]), &on_focus).unwrap(),
            serde_json::json!(["sends", ""])
        );
        // Another page of the same site than the one the user was asked about.
        let another = format!(
            "[__trekFillRef('{SITE}', 'e2', 'password', 'made-up', '', '1'), __trekFillRef('{SITE}', 'e2', 'password', 'made-up', ''), el('pw').value]"
        );
        assert_eq!(
            run(sign_in("/session", &[]), &another).unwrap(),
            serde_json::json!(["moved", "moved", ""])
        );
    }

    #[test]
    fn a_card_goes_into_no_page_a_script_made() {
        let markup = serde_json::json!([["input", { "id": "n", "autocomplete": "cc-number", "data-trek-ref": "e1" }, null]]);
        let steps = "[__trekPayFill(true, { number: 'e1' }, { number: 'made-up' }), el('n').value]";
        let pay = include_str!("payments.js");
        let blob = format!("blob:{SITE}/0d1e2f30-1111-4222-8333-444455556666");
        let Some(v) = in_a_sign_in(pay, &blob, markup.clone(), steps) else {
            return;
        };
        assert_eq!(v, serde_json::json!(["[]", ""]));
    }

    #[test]
    fn a_window_a_page_opened_can_bring_its_script_back() {
        let site = |s: &mut State, tab: u64, origin: &str, born: u64| {
            s.tabs.insert(
                tab,
                TabPasswords {
                    origin: origin.into(),
                    born,
                    ..Default::default()
                },
            );
            s.page_began(tab);
        };
        let a = "https://login.example.com";
        let mut s = State::default();
        site(&mut s, 1, a, 10);
        s.opened(1, 2);
        site(&mut s, 2, "", 11);
        s.script_ran(1);
        // Reloaded, with the window it opened still there: the script may be in that one.
        s.page_went(1, 20);
        site(&mut s, 1, a, 21);
        assert!(s.reached_by_script(1) && s.shares_a_script(1, None));
        // That one opens a third, and the first closes.
        s.opened(2, 3);
        site(&mut s, 3, a, 22);
        s.page_went(1, 30);
        s.tab_closed(1, 30);
        assert!(s.reached_by_script(3));
        // Another site's window isn't in reach, and neither is a tab of the user's own.
        site(&mut s, 4, a, 40);
        assert!(!s.reached_by_script(4));
        s.opened(2, 5);
        site(&mut s, 5, "https://accounts.example.org", 41);
        assert!(!s.reached_by_script(5));
        // Left alone it's still the page that was there with them, until it loads again.
        for tab in [2, 5] {
            s.page_went(tab, 50);
            s.tab_closed(tab, 50);
        }
        assert!(s.reached_by_script(3) && !s.shares_a_script(3, None));
        s.page_went(3, 60);
        site(&mut s, 3, a, 61);
        assert!(!s.reached_by_script(3));
        // And a window it opens from then on starts clean.
        s.opened(3, 6);
        site(&mut s, 6, a, 70);
        assert!(!s.reached_by_script(3) && !s.reached_by_script(6));
    }

    /// A window a page opened reaches a frame of its own site in the page that opened it, as it
    /// would that site's page: the page goes elsewhere with a sign-in frame of the first site.
    #[test]
    fn a_window_a_page_opened_can_reach_a_frame_of_its_site() {
        let site = |s: &mut State, tab: u64, origin: &str, born: u64| {
            s.tabs.insert(
                tab,
                TabPasswords {
                    origin: origin.into(),
                    born,
                    ..Default::default()
                },
            );
            s.page_began(tab);
        };
        let (id, shop, pay) = (
            "https://login.example.com",
            "https://shop.example.org",
            "https://pay.example.net",
        );
        let mut s = State::default();
        site(&mut s, 1, id, 10);
        s.opened(1, 2);
        site(&mut s, 2, id, 11);
        s.script_ran(1);
        s.page_went(1, 20);
        site(&mut s, 1, shop, 21);
        // The shop's page itself is out of reach; a frame of the first site in it isn't.
        assert!(!s.reached_by_script(1) && !s.shares_a_script(1, None));
        assert!(s.frame_reached(1, id) && s.shares_a_script(1, Some(id)));
        assert!(!s.frame_reached(1, pay) && !s.shares_a_script(1, Some(pay)));
        // The window closes: the page that was there with it still counts, also when it speaks
        // again, but no window has to close first now.
        s.page_went(2, 30);
        s.tab_closed(2, 30);
        s.page_began(1);
        assert!(s.frame_reached(1, id) && !s.shares_a_script(1, Some(id)));
        // Loaded again, it starts afresh.
        s.page_went(1, 40);
        site(&mut s, 1, shop, 41);
        assert!(!s.frame_reached(1, id));
    }

    #[test]
    fn the_start_of_a_password_a_cut_left_goes_too() {
        let pw = format!("made-up-{}", std::process::id());
        let cut = |text: &str| {
            let mut t = text.to_string();
            redact_text(&mut t, &[pw.as_str()]);
            t
        };
        for n in 3..pw.len() {
            let said = cut(&format!("Copied {}… and more", &pw[..n]));
            assert_eq!(said, "Copied ••••••••… and more", "{n}");
        }
        assert_eq!(cut("A long name…"), "A long name…");
        assert_eq!(cut("one… two …"), "one… two …");
        assert_eq!(
            cut(&format!("{} alone", &pw[..4])),
            format!("{} alone", &pw[..4])
        );
    }

    #[test]
    fn a_site_an_agents_script_was_at_is_remembered() {
        let mut s = State::default();
        s.tabs.insert(
            1,
            TabPasswords {
                origin: "https://www.script-was-here.example".into(),
                ..Default::default()
            },
        );
        s.script_ran(1);
        s.page_went(1, 5);
        assert!(super::script_ran_at(
            "https://login.script-was-here.example"
        ));
        assert!(!super::script_ran_at("https://never-was.example"));
    }
}
