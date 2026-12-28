//! The Browser's extensions, and the Extensions page that finds, installs and manages them. The
//! page is the same everywhere (and tested on a Mac); `backend` is each system's own:
//!
//! - Windows: WebView2 runs unpacked Chromium extensions, loaded into the browser's profile,
//!   where they stay from one run to the next (`AddBrowserExtension`, then each one listed,
//!   turned on or off, or removed). It shows no toolbar for an extension's own button or popup;
//!   what runs is what works without them (content scripts: ad blockers, dark modes).
//! - macOS 15.4 and later: WebKit's own Web Extensions (`webkit`), which run the same Chrome
//!   packages: background service workers, content scripts, declarativeNetRequest rules, an
//!   extension's toolbar button and popup, its options page. Trek keeps what's installed
//!   (`registry`) and asks before an extension gets more than it was installed with.
//!
//! Extensions come from a Chrome Web Store (or Edge Add-ons) link or id, whose CRX the store
//! sends and Trek unpacks; a `.zip` or `.crx` file; or an unpacked folder, run where it is. The
//! page's starter list (`catalog`) says which well-known ones work here. Nothing ships with Trek.
//! Before anything installs, the page shows what it may do (`manifest`), and waits for Install.

#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Only WebKit's extensions use it.
pub mod bridge;
pub mod catalog;
#[cfg(target_os = "macos")]
pub mod channel;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Only WebKit's extensions need it.
pub mod compat;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // Only the Mac's updates check it.
pub mod crx;
pub mod manifest;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // WebView2 keeps its own list.
pub mod registry;
#[cfg_attr(not(target_os = "macos"), allow(dead_code))] // WebView2 updates its own.
pub mod updates;
#[cfg(target_os = "macos")]
pub mod webkit;

use super::browser::BrowserPanel;
#[cfg(target_os = "macos")]
use super::browser::bar;
use crate::fluent;
use crate::scale::{radius, text, to_rems};
use crate::ui;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Selectable as _, Sizable as _,
    StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use gpui_wry::WebView;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use trek_i18n::{Said, said, t};

/// The Chrome release extensions are told they run in, and the store's update service is asked
/// as (one current when this was written).
pub const CHROME_MAJOR: u32 = 142;

/// The Extensions page's address: the Browser opens the page for it (Settings links here).
pub const PAGE_URL: &str = "trek://extensions";

/// A store an extension can be installed from, by its link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Store {
    Chrome,
    Edge,
}

/// An installed extension, as the backend lists it (WebView2 tells only its id, name and state).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub version: String,
    pub icon: Option<PathBuf>,
    pub has_options: bool,
    /// What it may do, in words (`manifest::describe`).
    pub permissions: Vec<Said>,
    /// What went wrong running it (WebKit's errors: an API it lacks stops a background).
    pub problems: Vec<Said>,
    /// It doesn't run: it didn't load, or its background stopped at an error.
    pub broken: bool,
    /// It asked to register content scripts, and Trek withheld that until the user allows it to
    /// read other extensions (macOS; `webkit::may_script`). The row offers to allow it.
    pub scripting_withheld: bool,
    /// The user let it read other extensions and can take that back (macOS; a starter from its
    /// store can't, since that leave isn't the user's own). The row offers the way back.
    pub scripting_revocable: bool,
}

/// A store's extension ids: 32 letters a–p (a key's hash, in Chromium's own alphabet).
fn is_extension_id(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| (b'a'..=b'p').contains(&b))
}

/// The store and extension id in what was typed: a Chrome Web Store or Edge Add-ons link
/// (`…/detail/<name>/<id>`), or a bare id (taken as Chrome's).
pub fn store_id(input: &str) -> Option<(Store, String)> {
    let input = input.trim();
    if is_extension_id(input) {
        return Some((Store::Chrome, input.to_string()));
    }
    let rest = input
        .strip_prefix("https://")
        .or_else(|| input.strip_prefix("http://"))
        .unwrap_or(input);
    let (host, path) = rest.split_once('/')?;
    let store = match host.to_ascii_lowercase().as_str() {
        "chromewebstore.google.com" | "chrome.google.com" => Store::Chrome,
        "microsoftedge.microsoft.com" => Store::Edge,
        _ => return None,
    };
    let path = path.split(['?', '#']).next().unwrap_or("");
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    parts.position(|p| p == "detail")?;
    parts
        .find(|p| is_extension_id(p))
        .map(|id| (store, id.to_string()))
}

/// Where the store sends the extension's package (a CRX), following its redirect.
pub fn crx_url(store: Store, id: &str) -> String {
    match store {
        // `prodversion`: the browser asking, which must be new enough for the extension.
        Store::Chrome => format!(
            "https://clients2.google.com/service/update2/crx?response=redirect&prodversion=140.0.0.0\
             &acceptformat=crx2,crx3&x=id%3D{id}%26uc"
        ),
        Store::Edge => format!(
            "https://edge.microsoft.com/extensionwebstorebase/v1/crx?response=redirect\
             &x=id%3D{id}%26installsource%3Dondemand%26uc"
        ),
    }
}

/// The zip archive in a CRX: after its header (`Cr24`, the version, then for CRX3 the header's
/// length, for CRX2 its key's and signature's). A plain zip is taken as it is.
pub fn crx_zip(bytes: &[u8]) -> Result<&[u8], String> {
    if bytes.starts_with(b"PK\x03\x04") {
        return Ok(bytes);
    }
    let word = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or_else(|| t!("browser-download-cut"))
    };
    if !bytes.starts_with(b"Cr24") {
        return Err(t!("browser-download-not-package"));
    }
    let start = match word(4)? {
        3 => 12 + word(8)?,
        2 => 16 + word(8)? + word(12)?,
        v => return Err(t!("browser-download-version", version = v)),
    };
    bytes
        .get(start..)
        .filter(|zip| zip.starts_with(b"PK\x03\x04"))
        .ok_or_else(|| t!("browser-download-damaged"))
}

/// Where extensions from a store are unpacked: one folder each, by id, beside WebView2's data.
/// WebView2 runs them from there, so they stay.
#[cfg(windows)]
pub fn extensions_dir() -> PathBuf {
    super::browser::webview_data_dir().with_file_name("WebView2-extensions")
}

/// Where extensions are unpacked (one folder each, by id) and listed (`registry`): Trek's data.
#[cfg(not(windows))]
pub fn extensions_dir() -> PathBuf {
    trek_core::paths::data_dir().join("browser-extensions")
}

/// Where a download or a package waits, unpacked, for the user to install it.
fn incoming_dir() -> PathBuf {
    extensions_dir().join(".incoming")
}

/// Unpack the CRX `bytes` into `dest` (replacing what was there). Chromium refuses to load a
/// folder with a `_metadata` folder (the store's signatures, which are only checked for packed
/// extensions), so it goes.
pub fn unpack_crx(bytes: &[u8], dest: &Path) -> Result<(), String> {
    let zip = crx_zip(bytes)?;
    let staging = dest.with_extension("partial");
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
    let archive = staging.with_extension("zip");
    let unpacked = std::fs::write(&archive, zip)
        .map_err(|e| e.to_string())
        .and_then(|()| {
            trek_core::registry::unpack_zip(&archive, &staging)
                .map_err(|e| Said::of(e.as_ref()).shown().into_owned())
        });
    let _ = std::fs::remove_file(&archive);
    if let Err(e) = unpacked {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(staging.join("_metadata"));
    // What only Trek writes: a package's own would say it's from the store, or keep a permission
    // from the user.
    let _ = std::fs::remove_file(staging.join(updates::STORE_MARK));
    if !staging.join("manifest.json").is_file() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(t!("browser-download-no-manifest"));
    }
    // Before the user is asked about it, or it goes in place of an earlier version.
    if let Err(e) = compat::allowed(&staging).and_then(|()| compat::forget_added(&staging)) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e.shown().into_owned());
    }
    let _ = std::fs::remove_dir_all(dest);
    std::fs::rename(&staging, dest).map_err(|e| e.to_string())
}

/// Download extension `id` from `store` and unpack it to wait for the user (`incoming_dir`), on
/// Trek's runtime; the folder.
fn download(store: Store, id: String) -> async_channel::Receiver<Result<PathBuf, String>> {
    const MAX_BYTES: usize = 64 << 20;
    let (tx, rx) = async_channel::bounded(1);
    trek_core::runtime().spawn(async move {
        let result = async {
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()
                .map_err(|e| e.to_string())?;
            let response = client
                .get(crx_url(store, &id))
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|e| t!("browser-store-not-sent", error = e.to_string()))?;
            let bytes = updates::read_capped(response, MAX_BYTES)
                .await
                .map_err(|e| t!("browser-store-not-downloaded", error = e))?;
            // The store's package for this id, signed as Chrome checks it (by the extension's
            // own key, and from the Chrome Web Store by the store's too).
            let zip = crx::verified(&bytes, &id, store == Store::Chrome)
                .map_err(|e| t!("browser-store-refused", error = e))?;
            let dest = incoming_dir().join(&id);
            unpack_crx(zip, &dest)?;
            // From the Chrome Web Store: Trek keeps it up to date.
            updates::mark(&dest, store == Store::Chrome);
            Ok(dest)
        }
        .await;
        let _ = tx.send(result).await;
    });
    rx
}

/// Unpack the `.zip` or `.crx` at `path` to wait for the user (`incoming_dir`), under the id its
/// manifest's key gives it (else one from its bytes); the folder.
fn unpack_file(path: PathBuf) -> async_channel::Receiver<Result<PathBuf, String>> {
    let (tx, rx) = async_channel::bounded(1);
    trek_core::runtime().spawn(async move {
        let result = (|| {
            let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
            let staging = incoming_dir().join(format!("file-{}", std::process::id()));
            unpack_crx(&bytes, &staging)?;
            let m = manifest::read(&staging)?;
            let id = m.key_id.clone().unwrap_or_else(|| {
                use sha2::Digest as _;
                let hash = sha2::Sha256::digest(&bytes);
                hash[..16]
                    .iter()
                    .flat_map(|b| [b >> 4, b & 0xf])
                    .map(|n| (b'a' + n) as char)
                    .collect()
            });
            let dest = incoming_dir().join(&id);
            registry::replace_dir(&staging, &dest)?;
            Ok(dest)
        })();
        let _ = tx.send(result).await;
    });
    rx
}

/// WebView2's extension calls, on the profile of the view given. Each answers once WebView2 has
/// (on this thread's message loop): COM's objects stay on this thread, so one call that needs
/// another (turning an extension on finds it first) makes it in the first one's handler.
#[cfg(windows)]
mod native {
    use super::Extension;
    use trek_i18n::t;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2_13, ICoreWebView2BrowserExtension,
        ICoreWebView2BrowserExtensionList, ICoreWebView2Profile7,
    };
    use webview2_com::{
        BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
        ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
    };
    use windows_61::core::{BOOL, HSTRING, Interface as _, PWSTR};
    use wry::WebViewExtWindows as _;

    pub type Reply<T> = async_channel::Receiver<Result<T, String>>;

    fn profile(wv: &ICoreWebView2) -> Result<ICoreWebView2Profile7, String> {
        let old = || t!("browser-extensions-old-webview2");
        let wv13 = wv.cast::<ICoreWebView2_13>().map_err(|_| old())?;
        unsafe { wv13.Profile() }
            .map_err(|e| e.message())?
            .cast::<ICoreWebView2Profile7>()
            .map_err(|_| old())
    }

    fn text(read: impl FnOnce(*mut PWSTR) -> windows_61::core::Result<()>) -> String {
        let mut s = PWSTR::null();
        match read(&mut s) {
            Ok(()) => webview2_com::take_pwstr(s),
            Err(_) => String::new(),
        }
    }

    fn describe(ext: &ICoreWebView2BrowserExtension) -> Extension {
        let mut enabled = BOOL::default();
        let _ = unsafe { ext.IsEnabled(&mut enabled) };
        Extension {
            id: text(|p| unsafe { ext.Id(p) }),
            name: text(|p| unsafe { ext.Name(p) }),
            enabled: enabled.as_bool(),
            ..Default::default()
        }
    }

    fn entries(
        list: Option<ICoreWebView2BrowserExtensionList>,
    ) -> Result<Vec<ICoreWebView2BrowserExtension>, String> {
        let list = list.ok_or_else(|| t!("browser-extensions-not-listed"))?;
        let mut count = 0u32;
        unsafe { list.Count(&mut count) }.map_err(|e| e.message())?;
        (0..count)
            .map(|i| unsafe { list.GetValueAtIndex(i) }.map_err(|e| e.message()))
            .collect()
    }

    /// Ask for every extension; `then` gets them, in WebView2's handler.
    fn with_all(
        wv: &ICoreWebView2,
        then: impl FnOnce(Result<Vec<ICoreWebView2BrowserExtension>, String>) + 'static,
    ) {
        let then = std::rc::Rc::new(std::cell::RefCell::new(Some(then)));
        let later = then.clone();
        let handler =
            ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| {
                if let Some(then) = later.borrow_mut().take() {
                    then(result.map_err(|e| e.message()).and_then(|()| entries(list)));
                }
                Ok(())
            }));
        let started = profile(wv)
            .and_then(|p| unsafe { p.GetBrowserExtensions(&handler) }.map_err(|e| e.message()));
        if let Err(e) = started
            && let Some(then) = then.borrow_mut().take()
        {
            then(Err(e));
        }
    }

    pub fn list(wv: &wry::WebView) -> Reply<Vec<Extension>> {
        let (tx, rx) = async_channel::bounded(1);
        with_all(&wv.webview(), move |all| {
            let _ = tx.try_send(all.map(|all| all.iter().map(describe).collect()));
        });
        rx
    }

    pub fn add(wv: &wry::WebView, folder: &std::path::Path) -> Reply<Extension> {
        let (tx, rx) = async_channel::bounded(1);
        let done = tx.clone();
        let handler =
            ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, ext| {
                let added = result.map_err(|e| e.message()).and_then(|()| {
                    ext.map(|e| describe(&e))
                        .ok_or_else(|| t!("browser-extension-not-added"))
                });
                let _ = done.try_send(added);
                Ok(())
            }));
        let path = HSTRING::from(folder);
        let started = profile(&wv.webview()).and_then(|p| {
            unsafe { p.AddBrowserExtension(&path, &handler) }.map_err(|e| e.message())
        });
        if let Err(e) = started {
            let _ = tx.try_send(Err(e));
        }
        rx
    }

    /// Turn extension `id` on or off (`Some`), or remove it (`None`).
    pub fn change(wv: &wry::WebView, id: String, enable: Option<bool>) -> Reply<()> {
        let (tx, rx) = async_channel::bounded(1);
        with_all(&wv.webview(), move |all| {
            let ext = match all {
                Ok(all) => all.into_iter().find(|e| describe(e).id == id),
                Err(e) => {
                    let _ = tx.try_send(Err(e));
                    return;
                }
            };
            let Some(ext) = ext else {
                let _ = tx.try_send(Err(t!("browser-extension-gone")));
                return;
            };
            let done = tx.clone();
            let started = match enable {
                Some(on) => {
                    let handler =
                        BrowserExtensionEnableCompletedHandler::create(Box::new(move |result| {
                            let _ = done.try_send(result.map_err(|e| e.message()));
                            Ok(())
                        }));
                    unsafe { ext.Enable(on, &handler) }
                }
                None => {
                    let handler =
                        BrowserExtensionRemoveCompletedHandler::create(Box::new(move |result| {
                            let _ = done.try_send(result.map_err(|e| e.message()));
                            Ok(())
                        }));
                    unsafe { ext.Remove(&handler) }
                }
            };
            if let Err(e) = started {
                let _ = tx.try_send(Err(e.message()));
            }
        });
        rx
    }
}

/// Each system's extension calls, answered on a channel (WebView2's once it has, WebKit's at once).
/// WebView2's are on a Browser view's profile, so they need one; WebKit's are the app's.
mod backend {
    use super::Extension;
    use std::path::Path;
    #[cfg(not(target_os = "macos"))]
    use trek_i18n::t;

    pub type Reply<T> = async_channel::Receiver<Result<T, String>>;

    #[cfg_attr(windows, allow(dead_code))]
    fn now<T>(answer: Result<T, String>) -> Reply<T> {
        let (tx, rx) = async_channel::bounded(1);
        let _ = tx.try_send(answer);
        rx
    }

    #[cfg(windows)]
    fn no_view<T>() -> Reply<T> {
        now(Err(t!("browser-extensions-no-view")))
    }

    #[cfg(windows)]
    pub fn list(wv: Option<&wry::WebView>) -> Reply<Vec<Extension>> {
        wv.map(super::native::list).unwrap_or_else(no_view)
    }
    #[cfg(windows)]
    pub fn add(
        wv: Option<&wry::WebView>,
        folder: &Path,
        _id: &str,
        _allow_scripting: bool,
    ) -> Reply<Extension> {
        wv.map(|wv| super::native::add(wv, folder))
            .unwrap_or_else(no_view)
    }
    #[cfg(windows)]
    pub fn change(wv: Option<&wry::WebView>, id: String, enable: Option<bool>) -> Reply<()> {
        wv.map(|wv| super::native::change(wv, id, enable))
            .unwrap_or_else(no_view)
    }
    #[cfg(windows)]
    pub fn permit_scripting(_: Option<&wry::WebView>, _: String) -> Reply<()> {
        now(Ok(()))
    }
    #[cfg(windows)]
    pub fn forbid_scripting(_: Option<&wry::WebView>, _: String) -> Reply<()> {
        now(Ok(()))
    }

    #[cfg(target_os = "macos")]
    pub fn list(_: Option<&wry::WebView>) -> Reply<Vec<Extension>> {
        now(if super::webkit::ensure() {
            Ok(super::webkit::list())
        } else {
            Err(super::webkit::unsupported())
        })
    }
    #[cfg(target_os = "macos")]
    pub fn add(
        _: Option<&wry::WebView>,
        folder: &Path,
        id: &str,
        allow_scripting: bool,
    ) -> Reply<Extension> {
        now(super::webkit::add(folder, id, allow_scripting))
    }
    #[cfg(target_os = "macos")]
    pub fn change(_: Option<&wry::WebView>, id: String, enable: Option<bool>) -> Reply<()> {
        now(super::webkit::change(&id, enable))
    }
    #[cfg(target_os = "macos")]
    pub fn permit_scripting(_: Option<&wry::WebView>, id: String) -> Reply<()> {
        now(super::webkit::permit_scripting(&id))
    }
    #[cfg(target_os = "macos")]
    pub fn forbid_scripting(_: Option<&wry::WebView>, id: String) -> Reply<()> {
        now(super::webkit::forbid_scripting(&id))
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn list(_: Option<&wry::WebView>) -> Reply<Vec<Extension>> {
        now(Err(t!("browser-extensions-none-here")))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn add(
        _: Option<&wry::WebView>,
        _: &Path,
        _: &str,
        _allow_scripting: bool,
    ) -> Reply<Extension> {
        now(Err(t!("browser-extensions-none-here")))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn change(_: Option<&wry::WebView>, _: String, _: Option<bool>) -> Reply<()> {
        now(Err(t!("browser-extensions-none-here")))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn permit_scripting(_: Option<&wry::WebView>, _: String) -> Reply<()> {
        now(Err(t!("browser-extensions-none-here")))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    pub fn forbid_scripting(_: Option<&wry::WebView>, _: String) -> Reply<()> {
        now(Err(t!("browser-extensions-none-here")))
    }
}

/// Install the unpacked extension in `folder` into `wv`'s profile (Windows; the imported ad
/// blocker, `browser_adblock`).
#[cfg(windows)]
pub fn install(
    wv: &wry::WebView,
    folder: &Path,
) -> async_channel::Receiver<Result<Extension, String>> {
    native::add(wv, folder)
}

/// Whether this Browser can run extensions (and offers the page): WebView2's can, and WebKit's
/// (the page says so where macOS is older than 15.4).
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "macos"));

/// Settings › Browser's line on extensions: where they come from, and (macOS) what's installed.
pub fn settings_summary() -> String {
    let what = t!("browser-extensions-summary");
    #[cfg(target_os = "macos")]
    {
        if !webkit::supported() {
            return format!("{what} {}", webkit::unsupported());
        }
        let all = registry::load(&extensions_dir());
        let on = all.iter().filter(|e| e.enabled).count();
        match all.len() {
            0 => what,
            n => format!(
                "{what} {}",
                t!("browser-extensions-count", count = n, on = on)
            ),
        }
    }
    #[cfg(not(target_os = "macos"))]
    what
}

/// Whether the Browser's menu should offer to block ads (macOS: no ad blocker installed and on;
/// WebView2 lists its extensions only from a view, so there the Extensions page offers it).
pub fn offers_ad_blocking() -> bool {
    #[cfg(target_os = "macos")]
    {
        webkit::supported()
            && catalog::ad_offer(
                registry::load(&extensions_dir())
                    .iter()
                    .map(|e| (e.id.as_str(), e.enabled)),
            ) != catalog::AdOffer::Blocking
    }
    #[cfg(not(target_os = "macos"))]
    false
}

/// Whether extensions run here now: WebKit's need macOS 15.4.
fn supported() -> bool {
    #[cfg(target_os = "macos")]
    return webkit::supported();
    #[cfg(not(target_os = "macos"))]
    return AVAILABLE;
}

/// A new Browser view's WebKit configuration, with the extensions in it (macOS 15.4 and later).
#[cfg(target_os = "macos")]
pub fn webview_configuration() -> Option<objc2::rc::Retained<objc2_web_kit::WKWebViewConfiguration>>
{
    webkit::configuration()
}

/// A popup's configuration (WebKit's, from its opener) with the extensions in it too.
#[cfg(target_os = "macos")]
pub fn with_extensions(
    config: objc2::rc::Retained<objc2_web_kit::WKWebViewConfiguration>,
) -> objc2::rc::Retained<objc2_web_kit::WKWebViewConfiguration> {
    if supported() {
        webkit::attach_controller(&config);
    }
    config
}

/// Tell the extensions about Browser `key`'s tabs and which is in front (macOS: `tabs.query`,
/// `tabs.onActivated` and the like). `open_tab` opens an address in a new tab of it.
#[cfg(target_os = "macos")]
pub fn sync_tabs<'a>(
    key: u64,
    tabs: impl Iterator<Item = (u64, &'a wry::WebView)>,
    active: u64,
    open_tab: impl Fn(String) + 'static,
) {
    use wry::WebViewExtMacOS as _;
    if !webkit::supported() {
        return;
    }
    let tabs = tabs
        .map(|(id, wv)| (id, objc2::rc::Retained::into_super(wv.webview())))
        .collect();
    webkit::sync_tabs(key, tabs, active, std::rc::Rc::new(open_tab));
}

/// Redraw the app when an extension changes something the Browser shows (macOS: WebKit tells
/// Trek outside GPUI). Once.
#[cfg(target_os = "macos")]
fn wake_on_change(cx: &mut App) {
    if webkit::has_waker() {
        return;
    }
    let (tx, rx) = async_channel::unbounded();
    channel::set_wake(tx.clone());
    webkit::set_waker(tx);
    // Once a day, the store's newer versions of what Trek installed from it.
    drop(webkit::check_updates(false));
    cx.spawn(async move |cx| {
        loop {
            (cx.background_executor())
                .timer(webkit::STAY_AWAKE_EVERY)
                .await;
            if !webkit::any_loaded() {
                continue;
            }
            let look = async { trek_core::open_files::held().unwrap_or_default() };
            let open = cx.background_executor().spawn(look).await;
            webkit::stay_awake(&open.files);
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        while rx.recv().await.is_ok() {
            while rx.try_recv().is_ok() {}
            cx.update(|cx| {
                channel::run_jobs();
                post_banners(cx);
                cx.refresh_windows()
            });
        }
    })
    .detach();
}

/// Post (or take down) the banners extensions asked for (`chrome.notifications`), as Trek's own.
#[cfg(target_os = "macos")]
fn post_banners(cx: &mut App) {
    for banner in channel::take_banners() {
        match banner {
            channel::Banner::Show(notice) => {
                // An isolated run posts none (the driver reads `ext-notifications` instead).
                if trek_core::paths::isolated() {
                    continue;
                }
                cx.show_system_notification(SystemNotification {
                    tag: notice.tag().into(),
                    title: notice.headline().into(),
                    body: notice.message.clone().into(),
                    actions: notice
                        .buttons
                        .iter()
                        .enumerate()
                        .map(|(i, label)| SystemNotificationAction {
                            id: bridge::button_id(i).into(),
                            label: label.clone().into(),
                        })
                        .collect(),
                });
            }
            channel::Banner::Hide(tag) => cx.dismiss_system_notification(&tag),
        }
    }
}

/// Running extensions with DevTools panels of their own (id, name), for the Browser's menu.
pub fn devtools_extensions() -> Vec<(String, String)> {
    #[cfg(target_os = "macos")]
    {
        webkit::devtools_extensions()
    }
    #[cfg(not(target_os = "macos"))]
    {
        vec![]
    }
}

/// Open extension `id`'s DevTools panels for the page in front (macOS: a window of Trek's,
/// `compat::DEVTOOLS_FILE`).
pub fn open_devtools(id: &str) {
    #[cfg(target_os = "macos")]
    if let Err(e) = webkit::open_devtools(id) {
        tracing::warn!("browser extensions: {id}: no DevTools panels: {e}");
    }
    #[cfg(not(target_os = "macos"))]
    let _ = id;
}

/// A click on one of Trek's banners: whether it was an extension's (then the extension hears of
/// it: `notifications.onClicked` / `onButtonClicked`).
pub fn banner_clicked(tag: &str, action: Option<&str>) -> bool {
    #[cfg(target_os = "macos")]
    {
        channel::clicked(tag, action)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (tag, action);
        false
    }
}

/// The toolbar's room for extensions' buttons: past it the address field gets too narrow in a
/// panel beside the chat, so the rest are behind one button (`more`: the Extensions page, where
/// each one's icon opens its popup too).
#[cfg(target_os = "macos")] // the toolbar buttons are WebKit's; WebView2 draws none
const TOOLBAR_BUTTONS: usize = 2;

/// The extensions' own toolbar buttons, for the Browser's toolbar (macOS): each opens its popup
/// under it, as WebKit presents it, or tells the extension it was clicked. `more` opens the
/// Extensions page, for the buttons that don't fit.
pub fn toolbar(
    window: &mut Window,
    cx: &mut App,
    more: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Vec<AnyElement> {
    #[cfg(target_os = "macos")]
    {
        if !webkit::supported() {
            return vec![];
        }
        wake_on_change(cx);
        webkit::sync_tab_properties();
        let theme = cx.theme().clone();
        let _ = window;
        let actions = webkit::actions();
        let hidden = actions.len().saturating_sub(TOOLBAR_BUTTONS);
        let overflow = (hidden > 0).then(|| {
            div()
                .id("browser-extensions-more")
                .test_support()
                .child(
                    Button::new("browser-extensions-more-button")
                        .ghost()
                        .small()
                        .w(px(28.))
                        .h(px(28.))
                        .icon(Icon::new(crate::icons::Mark::Extensions))
                        .tooltip(t!("browser-extensions-hidden", count = hidden))
                        .on_click(more),
                )
                .into_any_element()
        });
        actions
            .into_iter()
            .take(TOOLBAR_BUTTONS)
            .enumerate()
            .map(|(ix, action)| {
                let id = action.id.clone();
                let icon: AnyElement = match &action.icon {
                    Some(path) => img(path.clone()).size(px(16.)).into_any_element(),
                    None => Icon::new(crate::icons::Mark::Extensions)
                        .small()
                        .into_any_element(),
                };
                let badge = (!action.badge.is_empty()).then(|| {
                    div()
                        .absolute()
                        .bottom(px(1.))
                        .right(px(0.))
                        .px(px(4.))
                        .rounded(px(radius::TAG))
                        .bg(crate::palette::accent(cx))
                        .text_color(crate::palette::on_accent(cx))
                        .text_size(px(text::META))
                        .line_height(px(11.))
                        .child(action.badge.clone())
                });
                div()
                    .id(("browser-extension-action", ix))
                    .test_support()
                    .relative()
                    .child(
                        Button::new(("browser-extension-action-button", ix))
                            .ghost()
                            .small()
                            .w(px(28.))
                            .h(px(28.))
                            .tooltip(if action.label.is_empty() {
                                id.clone()
                            } else {
                                action.label.clone()
                            })
                            .disabled(!action.enabled)
                            .child(icon)
                            .on_click(move |event, window, _| {
                                let at = event.position();
                                click_action(&id, at, window);
                            }),
                    )
                    .children(badge)
                    .text_color(theme.foreground)
                    .into_any_element()
            })
            .chain(overflow)
            .collect()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (window, cx, more);
        vec![]
    }
}

/// Click extension `id`'s toolbar button, pressed at `at` (window points): its popup shows under
/// the button.
#[cfg(target_os = "macos")]
fn click_action(id: &str, at: Point<Pixels>, window: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = HasWindowHandle::window_handle(window) else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: `ns_view` is the live NSView GPUI made for this window, on the main thread.
    let Some(view) = (unsafe {
        objc2::rc::Retained::retain(appkit.ns_view.as_ptr().cast::<objc2_app_kit::NSView>())
    }) else {
        return;
    };
    // The button's square, from where it was pressed: 28 points, centred on the toolbar's row.
    let rect = objc2_foundation::NSRect::new(
        objc2_foundation::NSPoint::new(
            f64::from(f32::from(at.x)) - 14.,
            f64::from(f32::from(at.y)) - 14.,
        ),
        objc2_foundation::NSSize::new(28., 28.),
    );
    webkit::perform_action(id, view, rect);
}

/// The numbers of the requests [`prompt_strips`] shows.
#[cfg(any(test, feature = "shots"))]
pub fn prompt_ids() -> Vec<u64> {
    #[cfg(target_os = "macos")]
    if webkit::supported() {
        return webkit::prompts().into_iter().map(|p| p.id).collect();
    }
    vec![]
}

/// Extensions' requests for more than they were installed with, as strips above the page: what
/// it asks, Don't allow and Allow (macOS; WebKit waits for the answer). Each with its request's id.
pub fn prompt_strips(cx: &mut Context<BrowserPanel>) -> Vec<(u64, AnyElement)> {
    #[cfg(target_os = "macos")]
    {
        if !webkit::supported() {
            return vec![];
        }
        webkit::prompts()
            .into_iter()
            .map(|p| {
                let id = p.id;
                let strip = bar::bar(("browser-extension-prompt", p.id), cx)
                    .flex_col()
                    .py(px(8.))
                    .gap(px(4.))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(bar::mark(crate::assets::Lucide::ShieldCheck, cx))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .font_medium()
                                    .child(t!("browser-extension-wants", name = &p.name)),
                            )
                            .child(
                                Button::new(("browser-extension-deny", p.id))
                                    .small()
                                    .ghost()
                                    .label(t!("browser-extension-deny"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.answer_extension(id, false, cx)
                                    })),
                            )
                            .child(
                                Button::new(("browser-extension-allow", p.id))
                                    .small()
                                    .primary()
                                    .label(t!("rules-allow"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.answer_extension(id, true, cx)
                                    })),
                            ),
                    )
                    .children(p.asks.iter().map(|a| {
                        div()
                            .pl(px(20.)) // scale: ok, under the words, past the mark
                            .child(format!("• {}", a.shown()))
                    }))
                    .into_any_element();
                (id, strip)
            })
            .collect()
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = cx;
        vec![]
    }
}

/// A new page is on show in the Browser's tab `id`: its address is told with its load.
#[cfg(target_os = "macos")]
pub fn page_came(id: u64) {
    webkit::page_came(id);
}

/// The user's answer to request `id`.
#[cfg(target_os = "macos")]
pub fn answer(id: u64, allow: bool) {
    webkit::answer(id, allow);
}

/// Answer the first waiting prompt (the shots driver's `ext-allow` / `ext-deny`).
pub fn answer_prompt(allow: bool) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let p = webkit::prompts()
            .into_iter()
            .next()
            .ok_or("No extension is asking.")?;
        webkit::answer(p.id, allow);
        Ok(p.name)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = allow;
        Err("Extensions ask nothing here.".into())
    }
}

/// Install from what the shots driver names: a folder, a `.zip`/`.crx` file, or a store link or
/// id (downloaded). No prompt: the driver stands in for the user's Install. The extension's name.
pub async fn install_for_driver(
    spec: String,
    allow_scripting: bool,
    view: Option<Entity<WebView>>,
    cx: &mut AsyncApp,
) -> Result<String, String> {
    let path = PathBuf::from(&spec);
    let folder = if path.is_dir() {
        path
    } else if path.is_file() {
        unpack_file(path)
            .recv()
            .await
            .map_err(|e| e.to_string())??
    } else {
        let (store, id) = store_id(&spec).ok_or("Not a folder, a package or a store id.")?;
        download(store, id)
            .recv()
            .await
            .map_err(|e| e.to_string())??
    };
    let m = manifest::read(&folder)?;
    let (folder, id) = settle(&folder, &m)?;
    let reply = cx.update(|cx| {
        backend::add(
            view.as_ref().map(|v| v.read(cx).raw()),
            &folder,
            &id,
            allow_scripting,
        )
    });
    let ext = reply.recv().await.map_err(|e| e.to_string())??;
    Ok(if ext.name.is_empty() {
        m.name
    } else {
        ext.name
    })
}

/// The installed list as JSON lines for the shots driver's `ext-list`, its texts in English.
pub async fn list_for_driver(
    view: Option<Entity<WebView>>,
    cx: &mut AsyncApp,
) -> Result<serde_json::Value, String> {
    let reply = cx.update(|cx| backend::list(view.as_ref().map(|v| v.read(cx).raw())));
    let items = reply.recv().await.map_err(|e| e.to_string())??;
    #[cfg(target_os = "macos")]
    let actions = webkit::actions();
    let words = |all: &[Said]| {
        all.iter()
            .map(|w| w.as_str().to_string())
            .collect::<Vec<_>>()
    };
    Ok(serde_json::Value::Array(
        items
            .into_iter()
            .map(|e| {
                #[cfg(target_os = "macos")]
                let action = actions.iter().find(|a| a.id == e.id).map(|a| {
                    serde_json::json!({ "label": a.label, "badge": a.badge, "enabled": a.enabled })
                });
                #[cfg(not(target_os = "macos"))]
                let action: Option<serde_json::Value> = None;
                serde_json::json!({
                    "id": e.id,
                    "name": e.name,
                    "version": e.version,
                    "enabled": e.enabled,
                    "has_options": e.has_options,
                    "permissions": words(&e.permissions),
                    "problems": words(&e.problems), "broken": e.broken,
                    "scripting_withheld": e.scripting_withheld,
                    "scripting_revocable": e.scripting_revocable,
                    "action": action,
                })
            })
            .collect(),
    ))
}

/// Turn extension `id` (or the first whose name has it) on or off, or remove it, for the driver.
pub async fn change_for_driver(
    spec: String,
    enable: Option<bool>,
    view: Option<Entity<WebView>>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let reply = cx.update(|cx| backend::list(view.as_ref().map(|v| v.read(cx).raw())));
    let items = reply.recv().await.map_err(|e| e.to_string())??;
    let needle = spec.to_lowercase();
    let ext = items
        .iter()
        .find(|e| e.id == spec)
        .or_else(|| {
            items
                .iter()
                .find(|e| e.name.to_lowercase().contains(&needle))
        })
        .ok_or_else(|| format!("No extension {spec:?} is installed."))?;
    let id = ext.id.clone();
    let reply =
        cx.update(|cx| backend::change(view.as_ref().map(|v| v.read(cx).raw()), id, enable));
    reply.recv().await.map_err(|e| e.to_string())??;
    #[cfg(windows)]
    cx.update(|cx| tell_ad_blocker(ext, enable, cx));
    Ok(())
}

/// Extension `ext` was turned on or off, or removed: when it's the uBlock Origin the user
/// imported, Trek's own blocker follows (`AdBlocker::own_changed`).
#[cfg(windows)]
fn tell_ad_blocker(ext: &Extension, enable: Option<bool>, cx: &mut App) {
    super::browser_adblock::AdBlocker::get(cx).update(cx, |a, cx| {
        if a.is_own(ext) {
            a.own_changed(enable == Some(true), cx);
        }
    });
}

/// Whether the uBlock Origin the user imported is installed and on (Windows), turned off first
/// with `turn_off`.
#[cfg(windows)]
pub async fn imported_ad_blocker(
    view: Entity<WebView>,
    turn_off: bool,
    cx: &mut AsyncApp,
) -> Result<bool, String> {
    let silent = |_| t!("browser-webview2-silent");
    let reply = cx.update(|cx| native::list(view.read(cx).raw()));
    let items = reply.recv().await.map_err(silent)??;
    let own = cx.update(|cx| {
        let blocker = super::browser_adblock::AdBlocker::get(cx);
        let blocker = blocker.read(cx);
        items.into_iter().find(|e| blocker.is_own(e))
    });
    let Some(own) = own.filter(|e| e.enabled) else {
        return Ok(false);
    };
    if turn_off {
        let reply = cx.update(|cx| native::change(view.read(cx).raw(), own.id, Some(false)));
        reply.recv().await.map_err(silent)??;
    }
    Ok(!turn_off)
}

/// Let extension `spec` read other extensions, or take that back (`allow`), for the driver: the
/// Extensions page's row (not the ordinary permission prompt, which `ext-allow`/`ext-deny` answer).
pub async fn scripting_for_driver(
    spec: String,
    allow: bool,
    view: Option<Entity<WebView>>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let reply = cx.update(|cx| backend::list(view.as_ref().map(|v| v.read(cx).raw())));
    let items = reply.recv().await.map_err(|e| e.to_string())??;
    let needle = spec.to_lowercase();
    let id = items
        .iter()
        .find(|e| e.id == spec)
        .or_else(|| {
            items
                .iter()
                .find(|e| e.name.to_lowercase().contains(&needle))
        })
        .ok_or_else(|| format!("No extension {spec:?} is installed."))?
        .id
        .clone();
    let reply = cx.update(|cx| {
        let raw = view.as_ref().map(|v| v.read(cx).raw());
        if allow {
            backend::permit_scripting(raw, id)
        } else {
            backend::forbid_scripting(raw, id)
        }
    });
    reply.recv().await.map_err(|e| e.to_string())?
}

/// The id of installed extension `spec` (its id, or the first whose name has it), for the driver.
#[cfg(target_os = "macos")]
pub fn id_for_driver(spec: &str) -> Result<String, String> {
    let needle = spec.to_lowercase();
    let list = webkit::list();
    list.iter()
        .find(|e| e.id == spec)
        .or_else(|| {
            list.iter()
                .find(|e| e.name.to_lowercase().contains(&needle))
        })
        .map(|e| e.id.clone())
        .ok_or_else(|| format!("No extension {spec:?} is installed."))
}

/// Open the extension pages of extension `spec` (its options), for the driver.
#[cfg(target_os = "macos")]
pub fn options_for_driver(spec: &str) -> Result<(), String> {
    let needle = spec.to_lowercase();
    let list = webkit::list();
    let ext = list
        .iter()
        .find(|e| e.id == spec)
        .or_else(|| {
            list.iter()
                .find(|e| e.name.to_lowercase().contains(&needle))
        })
        .ok_or_else(|| format!("No extension {spec:?} is installed."))?;
    webkit::open_options(&ext.id);
    Ok(())
}

/// Where the unpacked extension in `folder` installs, and its id: a download or package waiting
/// in `incoming_dir` moves to its own folder by id; a folder of the user's stays where it is
/// (Chromium's id for it, from its path or its key).
fn settle(folder: &Path, m: &manifest::Manifest) -> Result<(PathBuf, String), String> {
    let incoming = folder.starts_with(incoming_dir());
    let id = match folder.file_name().filter(|_| incoming) {
        Some(name) => name.to_string_lossy().into_owned(),
        None => manifest::folder_id(folder, m),
    };
    let dest = extensions_dir().join(&id);
    // Anyone can give a package another's id (its `key` is public), and with it what that one
    // stored: only a store, whose packages are checked for who signed them, puts one in place
    // of a store's.
    if updates::from_a_store(&dest) && !(incoming && updates::from_a_store(folder)) {
        return Err(t!(
            "browser-extension-from-store",
            name = manifest::read(&dest).map(|m| m.name).unwrap_or(id)
        ));
    }
    if incoming {
        registry::replace_dir(folder, &dest)?;
        Ok((dest, id))
    } else {
        Ok((folder.to_path_buf(), id))
    }
}

pub enum ExtensionsEvent {
    Close,
    /// Open an address in a Browser tab (the store's search).
    Open(String),
}

/// An extension unpacked and read, waiting for the user's Install.
struct Pending {
    folder: PathBuf,
    manifest: manifest::Manifest,
    /// The starter list's word on it, when it's there.
    fit: Option<catalog::Fit>,
    /// It asks to register content scripts and isn't a starter from its store, so the Install card
    /// warns and the user chooses whether to let it read other extensions (`allow_scripting`).
    scripting_warn: bool,
    /// The user's answer to that warning (default no).
    allow_scripting: bool,
}

/// The Extensions page, in the Browser's page area while it's open.
pub struct ExtensionsPage {
    /// A view of the Browser's (WebView2: they share one profile, and so its extensions).
    view: Option<Entity<WebView>>,
    search: Entity<InputState>,
    query: String,
    items: Vec<Extension>,
    loaded: bool,
    /// The backend's changes seen (macOS: `webkit::generation`), to list again after one.
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    // read where WebKit reports changes
    seen: u64,
    /// What's under way ("Downloading…"), while something is.
    busy: Option<Said>,
    error: Option<String>,
    pending: Option<Pending>,
    /// The Install card, as drawn: its buttons wait a moment before they take a click.
    asked: super::browser::Settling<PathBuf>,
    /// The installed extension whose permissions are shown.
    expanded: Option<String>,
    /// Block ads (`block_ads`) once the installed list is in.
    ads_when_listed: bool,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ExtensionsEvent> for ExtensionsPage {}

impl ExtensionsPage {
    /// `view`: a Browser view (WebView2 needs one); `address`: the page in front, whose store
    /// link (an extension's page on the Chrome Web Store) fills the search.
    pub fn new(
        view: Option<Entity<WebView>>,
        address: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx));
        if let Some(address) = address.filter(|a| store_id(a).is_some()) {
            search.update(cx, |s, cx| s.set_value(address, window, cx));
        }
        let subscriptions = vec![cx.subscribe_in(
            &search,
            window,
            |this: &mut Self, _, event: &InputEvent, window, cx| match event {
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                InputEvent::Change => {
                    this.query = this.search.read(cx).value().to_string();
                    cx.notify();
                }
                _ => {}
            },
        )];
        let query = search.read(cx).value().to_string();
        let mut this = Self {
            view,
            search,
            query,
            items: vec![],
            loaded: false,
            seen: 0,
            busy: None,
            error: None,
            pending: None,
            asked: Default::default(),
            expanded: None,
            ads_when_listed: false,
            _tasks: vec![],
            _subscriptions: subscriptions,
        };
        if supported() {
            this.refresh(cx);
        }
        this
    }

    fn raw<'a>(&self, cx: &'a App) -> Option<&'a wry::WebView> {
        self.view.as_ref().map(|v| v.read(cx).raw())
    }

    /// Wait for `reply`, saying `what` meanwhile; then `done` with its answer, or the error shown.
    fn run<T: 'static>(
        &mut self,
        what: Said,
        reply: async_channel::Receiver<Result<T, String>>,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.busy = Some(what.clone());
        self.error = None;
        let task = cx.spawn(async move |this, cx| {
            let answer = reply
                .recv()
                .await
                .unwrap_or_else(|_| Err(t!("browser-extensions-silent")));
            let _ = this.update(cx, |this, cx| {
                this.busy = None;
                match answer {
                    Ok(value) => done(this, value, cx),
                    Err(e) => {
                        tracing::warn!("browser extensions: {what} failed: {e}");
                        this.error = Some(e)
                    }
                }
                cx.notify();
            });
        });
        self._tasks.retain(|t| !t.is_ready());
        self._tasks.push(task);
        cx.notify();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        #[cfg(target_os = "macos")]
        {
            self.seen = webkit::generation();
        }
        let reply = backend::list(self.raw(cx));
        self.run(
            said!("browser-extensions-loading"),
            reply,
            cx,
            |this, items, cx| {
                this.items = items;
                this.loaded = true;
                if std::mem::take(&mut this.ads_when_listed) {
                    this.block_ads(cx);
                }
            },
        );
    }

    /// Enter in the search: a store link or id installs; a name only filters the list.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.search.read(cx).value().to_string();
        if let Some((store, id)) = store_id(&typed) {
            self.search.update(cx, |s, cx| s.set_value("", window, cx));
            self.query.clear();
            self.install_from_store(store, id, cx);
        } else if let [only] = catalog::search(&typed)[..]
            && !typed.trim().is_empty()
        {
            self.install_from_store(Store::Chrome, only.id.to_string(), cx);
        }
    }

    /// Block ads: the ad blocker installed already but off goes on; else uBlock Origin Lite is
    /// downloaded and waits behind its Install card (the one confirmation).
    pub fn block_ads(&mut self, cx: &mut Context<Self>) {
        match self.ad_offer() {
            Some(catalog::AdOffer::TurnOn(id)) => self.change(id, Some(true), cx),
            Some(catalog::AdOffer::Blocking) => {}
            Some(catalog::AdOffer::Install) => {
                self.install_from_store(Store::Chrome, catalog::AD_BLOCKER.to_string(), cx)
            }
            // Once the page has listed what's installed.
            None => self.ads_when_listed = true,
        }
    }

    /// What the page offers about ads, once it has listed what's installed.
    fn ad_offer(&self) -> Option<catalog::AdOffer> {
        // Trek's own blocker is on: ads are blocked already.
        #[cfg(any(target_os = "macos", windows))]
        if super::browser_adblock::page::ready() {
            return self.loaded.then_some(catalog::AdOffer::Blocking);
        }
        self.loaded
            .then(|| catalog::ad_offer(self.items.iter().map(|e| (e.id.as_str(), e.enabled))))
    }

    /// The page's first suggestion while no ad blocker is on: one click to block ads.
    fn ad_card(&self, offer: &catalog::AdOffer, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let (title, body, label) = match offer {
            catalog::AdOffer::Blocking => return None,
            catalog::AdOffer::Install => (
                t!("browser-extensions-block-ads"),
                t!("browser-extensions-block-ads-note"),
                t!("browser-extensions-block-ads-button"),
            ),
            catalog::AdOffer::TurnOn(_) => (
                t!("browser-extensions-ads-off"),
                t!("browser-extensions-ads-off-note"),
                t!("browser-extensions-ads-turn-on"),
            ),
        };
        let busy = self.busy.is_some();
        Some(
            h_flex()
                .id("browser-extensions-ads")
                .p(px(12.))
                .gap(px(8.))
                .rounded(px(fluent::surface(radius::CARD)))
                .border_1()
                .border_color(theme.border)
                .child(
                    Icon::new(crate::assets::Lucide::Shield)
                        .small()
                        .text_color(crate::palette::emerald(cx)),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(to_rems(text::TITLE))
                                .font_semibold()
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(to_rems(text::BODY))
                                .text_color(theme.muted_foreground)
                                .child(body),
                        ),
                )
                .child(
                    div()
                        .id("browser-extensions-block-ads")
                        .test_support()
                        .child(
                            Button::new("browser-extensions-block-ads-button")
                                .small()
                                .primary()
                                .label(label)
                                .disabled(busy)
                                .on_click(cx.listener(|this, _, _, cx| this.block_ads(cx))),
                        ),
                )
                .into_any_element(),
        )
    }

    fn install_from_store(&mut self, store: Store, id: String, cx: &mut Context<Self>) {
        self.pending = None;
        let fit = catalog::by_id(&id).map(catalog::fit);
        self.run(
            said!("connections-downloading"),
            download(store, id),
            cx,
            move |this, folder, cx| this.review(folder, fit, cx),
        );
    }

    fn pick(&mut self, folders: bool, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: !folders,
            directories: folders,
            multiple: false,
            prompt: Some(t!("asc-choose").into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            if let Some(path) = paths.into_iter().next() {
                let _ = this.update(cx, |this, cx| {
                    if folders {
                        this.review(path, None, cx);
                    } else {
                        this.run(
                            said!("browser-extensions-unpacking"),
                            unpack_file(path),
                            cx,
                            |this, folder, cx| this.review(folder, None, cx),
                        );
                    }
                });
            }
        })
        .detach();
    }

    /// Populate the Install card for `folder`, for the shots driver's `ext-review`.
    #[cfg(feature = "shots")]
    pub fn review_for_driver(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.review(folder, None, cx);
    }

    /// Show what the extension in `folder` may do, and wait for Install.
    fn review(&mut self, folder: PathBuf, fit: Option<catalog::Fit>, cx: &mut Context<Self>) {
        match manifest::read(&folder) {
            Ok(manifest) => {
                // A starter installed from its store keeps `scripting` without a prompt; anything
                // else that asks for it is warned about on the card (`webkit::may_script`).
                let starter_from_store = updates::from_a_store(&folder)
                    && folder
                        .file_name()
                        .and_then(|n| n.to_str())
                        .and_then(catalog::by_id)
                        .is_some();
                // Up front or as an optional permission, `scripting` is the one that reads other
                // extensions, so the card warns about it either way.
                // WebKit-only: on Windows (Chromium) the permission is enforced natively already.
                let wants_scripting = manifest
                    .permissions
                    .iter()
                    .chain(manifest.optional_permissions.iter())
                    .any(|p| p == "scripting");
                let scripting_warn =
                    cfg!(target_os = "macos") && wants_scripting && !starter_from_store;
                self.pending = Some(Pending {
                    folder,
                    manifest,
                    fit,
                    scripting_warn,
                    allow_scripting: false,
                });
                // Another card, even for the folder the last one was about.
                self.asked.restart();
            }
            Err(e) => {
                self.discard(&folder);
                self.error = Some(e);
            }
        }
        cx.notify();
    }

    /// Drop a download or package that waited (never a folder of the user's).
    fn discard(&self, folder: &Path) {
        if folder.starts_with(incoming_dir()) {
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    /// The page moved, or was out of sight: the Install card's wait starts again.
    pub(super) fn moved(&mut self) {
        self.asked.restart();
    }

    /// Whether the Install card has been where it is long enough to take a click.
    fn takes_click(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| self.asked.takes_click(&p.folder, Instant::now()))
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(p) = self.pending.take() {
            self.discard(&p.folder);
        }
        cx.notify();
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.pending.take() else {
            return;
        };
        let (folder, id) = match settle(&p.folder, &p.manifest) {
            Ok(settled) => settled,
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                return;
            }
        };
        let reply = backend::add(self.raw(cx), &folder, &id, p.allow_scripting);
        self.run(said!("connections-installing"), reply, cx, |this, _, cx| {
            this.refresh(cx)
        });
    }

    /// Let extension `id` read other extensions (grant it `scripting`) and load it again.
    fn allow_scripting(&mut self, id: String, cx: &mut Context<Self>) {
        let reply = backend::permit_scripting(self.raw(cx), id);
        self.run(said!("connections-saving"), reply, cx, |this, (), cx| {
            this.refresh(cx)
        });
    }

    /// Take back extension `id`'s leave to read other extensions and load it again.
    fn forbid_scripting(&mut self, id: String, cx: &mut Context<Self>) {
        let reply = backend::forbid_scripting(self.raw(cx), id);
        self.run(said!("connections-saving"), reply, cx, |this, (), cx| {
            this.refresh(cx)
        });
    }

    /// Turn extension `id` on or off (`Some`), or remove it (`None`).
    fn change(&mut self, id: String, enable: Option<bool>, cx: &mut Context<Self>) {
        let reply = backend::change(self.raw(cx), id.clone(), enable);
        let what = if enable.is_some() {
            said!("connections-saving")
        } else {
            said!("settings-keys-removing")
        };
        #[cfg(windows)]
        let ext = self.items.iter().find(|e| e.id == id).cloned();
        self.run(what, reply, cx, move |this, (), cx| {
            #[cfg(windows)]
            if let Some(ext) = &ext {
                tell_ad_blocker(ext, enable, cx);
            }
            this.refresh(cx)
        });
    }

    fn icon(path: Option<&PathBuf>, name: &str, cx: &App) -> AnyElement {
        let theme = cx.theme();
        match path {
            Some(path) => img(path.clone())
                .size(px(24.))
                .flex_none()
                .into_any_element(),
            None => div()
                .size(px(24.))
                .flex_none()
                .rounded(px(fluent::control(radius::CONTROL)))
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_center()
                .text_size(to_rems(text::META))
                .font_semibold()
                .text_color(theme.muted_foreground)
                .child(
                    name.chars()
                        .find(|c| c.is_alphanumeric())
                        .unwrap_or('?')
                        .to_uppercase()
                        .to_string(),
                )
                .into_any_element(),
        }
    }

    fn fit_label(fit: catalog::Fit, cx: &App) -> (Hsla, String, Option<String>) {
        match fit {
            catalog::Fit::Works => (
                crate::palette::emerald(cx),
                t!("browser-extension-works"),
                None,
            ),
            catalog::Fit::Limited(why) => (
                crate::palette::caution(cx),
                t!("browser-extension-partly"),
                Some(why()),
            ),
            catalog::Fit::Broken(why) => (
                crate::palette::red(cx),
                t!("browser-extension-fails"),
                Some(why()),
            ),
        }
    }

    fn installed_row(&self, ext: &Extension, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (on_id, off_id, perm_id) = (ext.id.clone(), ext.id.clone(), ext.id.clone());
        let allow_id = ext.id.clone();
        let revoke_id = ext.id.clone();
        let expanded = self.expanded.as_deref() == Some(&ext.id);
        let busy = self.busy.is_some();
        // A broken one says why (the error, not WebKit's "failed to load" after it); a page's
        // script errors wait under Permissions.
        let why = ext
            .problems
            .iter()
            .find(|p| !p.contains("failed to load"))
            .or(ext.problems.first());
        let detail = match why {
            Some(problem) if ext.enabled && ext.broken => div()
                .text_size(to_rems(text::META))
                .text_color(theme.red)
                .truncate()
                .child(t!("browser-extension-problem", problem = problem.shown())),
            _ => div()
                .text_size(to_rems(text::META))
                .text_color(theme.muted_foreground)
                .truncate()
                .child(if ext.version.is_empty() {
                    ext.id.clone()
                } else {
                    format!("{} · {}", ext.version, ext.id)
                }),
        };
        #[cfg(target_os = "macos")]
        let options = (ext.has_options && ext.enabled).then(|| {
            let id = ext.id.clone();
            ui::icon_button(
                ("browser-extension-options", ix),
                IconName::Settings2,
                t!("updater-options"),
            )
            .on_click(move |_, _, _| webkit::open_options(&id))
        });
        #[cfg(not(target_os = "macos"))]
        let options: Option<Button> = None;
        // Its icon is its toolbar button too (macOS): the toolbar shows only a few.
        let icon = Self::icon(ext.icon.as_ref(), &ext.name, cx);
        #[cfg(target_os = "macos")]
        let icon = if ext.enabled {
            let id = ext.id.clone();
            div()
                .id(("browser-extension-row-action", ix))
                .test_support()
                .cursor_pointer()
                .child(icon)
                .on_click(move |event, window, _| click_action(&id, event.position(), window))
                .into_any_element()
        } else {
            icon
        };
        v_flex()
            .child(
                h_flex()
                    .id(("browser-extension", ix))
                    .py(px(8.))
                    .gap(px(8.))
                    .child(icon)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(to_rems(text::BODY))
                                    .font_medium()
                                    .truncate()
                                    .child(if ext.name.is_empty() {
                                        ext.id.clone()
                                    } else {
                                        ext.name.clone()
                                    }),
                            )
                            .child(detail),
                    )
                    .child(h_flex().flex_none().gap(px(2.)).children(options).when(
                        !ext.permissions.is_empty() || !ext.problems.is_empty(),
                        |el| {
                            el.child(
                                ui::icon_button(
                                    ("browser-extension-permissions", ix),
                                    Icon::new(crate::assets::Lucide::ShieldCheck),
                                    t!("settings-page-permissions"),
                                )
                                .selected(expanded)
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.expanded =
                                            if this.expanded.as_deref() == Some(&perm_id) {
                                                None
                                            } else {
                                                Some(perm_id.clone())
                                            };
                                        cx.notify();
                                    },
                                )),
                            )
                        },
                    ))
                    .child(
                        Switch::new(("browser-extension-on", ix))
                            .checked(ext.enabled)
                            .small()
                            .disabled(busy)
                            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                                this.change(on_id.clone(), Some(*on), cx)
                            })),
                    )
                    .child(
                        ui::icon_button(
                            ("browser-extension-remove", ix),
                            Icon::new(crate::assets::Lucide::Trash),
                            t!("settings-remove"),
                        )
                        .disabled(busy)
                        .on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.change(off_id.clone(), None, cx)
                            }),
                        ),
                    ),
            )
            .when(expanded, |el| {
                el.child(
                    v_flex()
                        .pl(px(32.))
                        .pb(px(12.))
                        .gap(px(2.))
                        .text_size(to_rems(text::BODY))
                        .text_color(theme.muted_foreground)
                        .when(!ext.permissions.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_color(theme.foreground)
                                    .child(t!("browser-extension-can")),
                            )
                            .children(
                                ext.permissions
                                    .iter()
                                    .map(|p| div().child(format!("• {}", p.shown()))),
                            )
                        })
                        .when(!ext.problems.is_empty(), |el| {
                            el.child(
                                div()
                                    .pt(px(4.))
                                    .text_color(theme.foreground)
                                    .child(t!("browser-extension-problems")),
                            )
                            .children(ext.problems.iter().take(6).map(|p| {
                                div()
                                    .text_color(theme.red)
                                    .child(format!("• {}", p.shown()))
                            }))
                        })
                        .when(ext.scripting_withheld, |el| {
                            el.child(div().pt(px(4.)).child(t!("browser-extension-apart")))
                                .child(
                                    h_flex().pt(px(4.)).child(
                                        Button::new(("browser-extension-allow-scripting", ix))
                                            .small()
                                            .outline()
                                            .label(t!("browser-extension-let-read"))
                                            .disabled(busy)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.allow_scripting(allow_id.clone(), cx)
                                            })),
                                    ),
                                )
                        })
                        .when(ext.scripting_revocable, |el| {
                            el.child(div().pt(px(4.)).child(t!("browser-extension-reads-others")))
                                .child(
                                    h_flex().pt(px(4.)).child(
                                        Button::new(("browser-extension-forbid-scripting", ix))
                                            .small()
                                            .outline()
                                            .label(t!("browser-extension-stop-reading"))
                                            .disabled(busy)
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.forbid_scripting(revoke_id.clone(), cx)
                                            })),
                                    ),
                                )
                        }),
                )
            })
            .into_any_element()
    }

    fn starter_row(
        &self,
        e: &'static catalog::Entry,
        ix: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme().clone();
        let installed = self.items.iter().any(|i| i.id == e.id);
        let (color, verdict, why) = Self::fit_label(catalog::fit(e), cx);
        h_flex()
            .id(("browser-extension-starter", ix))
            .py(px(8.))
            .gap(px(8.))
            .child(Self::icon(None, e.name, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(
                                div()
                                    .text_size(to_rems(text::BODY))
                                    .font_medium()
                                    .child(e.name),
                            )
                            .child(
                                h_flex()
                                    .gap(px(6.))
                                    .text_size(to_rems(text::META))
                                    .text_color(theme.muted_foreground)
                                    .child(div().size(px(6.)).rounded_full().bg(color))
                                    .child(verdict),
                            ),
                    )
                    .child(
                        div()
                            .text_size(to_rems(text::BODY))
                            .text_color(theme.muted_foreground)
                            .child(match why {
                                Some(why) => {
                                    t!("browser-starter-row", blurb = (e.blurb)(), why = why)
                                }
                                None => (e.blurb)(),
                            }),
                    ),
            )
            .child(
                Button::new(("browser-extension-get", ix))
                    .small()
                    .when(!installed, |b| b.outline())
                    .when(installed, |b| b.ghost())
                    .label(if installed {
                        t!("browser-extension-installed")
                    } else {
                        t!("connections-install")
                    })
                    .disabled(installed || self.busy.is_some())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.install_from_store(Store::Chrome, e.id.to_string(), cx)
                    })),
            )
            .into_any_element()
    }

    fn review_card(&self, p: &Pending, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let m = &p.manifest;
        let asks = manifest::describe(m);
        let fit = p.fit.map(|f| Self::fit_label(f, cx));
        let ad_blocker = p
            .folder
            .file_name()
            .is_some_and(|n| n == catalog::AD_BLOCKER);
        v_flex()
            .id("browser-extension-review")
            .p(px(12.))
            .gap(px(8.))
            .rounded(px(fluent::surface(radius::CARD)))
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(Self::icon(m.icon.as_ref(), &m.name, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(to_rems(text::TITLE))
                                    .font_semibold()
                                    .child(t!("browser-extension-install-ask", name = &m.name)),
                            )
                            .child(
                                div()
                                    .text_size(to_rems(text::BODY))
                                    .text_color(theme.muted_foreground)
                                    .truncate()
                                    .child(if m.version.is_empty() {
                                        m.description.clone()
                                    } else {
                                        format!("{} · {}", m.version, m.description)
                                    }),
                            ),
                    ),
            )
            .child(
                v_flex()
                    .gap(px(2.))
                    .text_size(to_rems(text::BODY))
                    .child(div().child(if asks.is_empty() {
                        t!("browser-extension-asks-nothing")
                    } else {
                        t!("browser-extension-will")
                    }))
                    .children(asks.iter().map(|a| {
                        div()
                            .text_color(theme.muted_foreground)
                            .child(format!("• {}", a.shown()))
                    })),
            )
            .when(ad_blocker, |el| {
                el.child(
                    div()
                        .text_size(to_rems(text::BODY))
                        .text_color(theme.muted_foreground)
                        .child(t!("browser-extension-ads-note")),
                )
            })
            .when_some(
                fit.and_then(|(c, v, why)| why.map(|w| (c, v, w))),
                |el, (color, verdict, why)| {
                    el.child(
                        div()
                            .text_size(to_rems(text::BODY))
                            .text_color(color)
                            .child(t!("browser-starter-verdict", verdict = verdict, why = why)),
                    )
                },
            )
            .when(p.scripting_warn, |el| {
                el.child(
                    h_flex()
                        .gap(px(8.))
                        .items_start()
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_size(to_rems(text::BODY))
                                        .font_medium()
                                        .child(t!("browser-extension-let-read-ask")),
                                )
                                .child(
                                    div()
                                        .text_size(to_rems(text::BODY))
                                        .text_color(crate::palette::caution(cx))
                                        .child(t!("browser-extension-let-read-note")),
                                ),
                        )
                        .child(
                            Switch::new("browser-extension-allow-scripting")
                                .checked(p.allow_scripting)
                                .small()
                                .on_click(cx.listener(|this, on: &bool, _, cx| {
                                    if this.takes_click()
                                        && let Some(p) = this.pending.as_mut()
                                    {
                                        p.allow_scripting = *on;
                                    }
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                h_flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        Button::new("browser-extension-cancel")
                            .small()
                            .ghost()
                            .label(t!("connections-cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.takes_click() {
                                    this.cancel(cx)
                                }
                            })),
                    )
                    .child(
                        Button::new("browser-extension-install")
                            .small()
                            .primary()
                            .label(t!("connections-install"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.takes_click() {
                                    this.install(cx)
                                }
                            })),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ExtensionsPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::ui::keep_placeholder(&self.search, t!("browser-extensions-search"), window, cx);
        // WebKit changed something (an extension loaded or failed): list again.
        #[cfg(target_os = "macos")]
        if self.loaded && self.busy.is_none() && webkit::generation() != self.seen {
            self.seen = webkit::generation();
            self.items = webkit::list();
        }
        let theme = cx.theme().clone();
        let busy = self.busy.is_some();
        let installed: Vec<AnyElement> = self
            .items
            .clone()
            .iter()
            .enumerate()
            .map(|(ix, ext)| self.installed_row(ext, ix, cx))
            .collect();
        let starters: Vec<AnyElement> = catalog::search(&self.query)
            .into_iter()
            .enumerate()
            .map(|(ix, e)| self.starter_row(e, ix, cx))
            .collect();
        self.asked.draw(
            self.pending.iter().map(|p| p.folder.clone()).collect(),
            Instant::now(),
        );
        let review = self
            .pending
            .as_ref()
            .map(|p| {
                (
                    p.folder.clone(),
                    p.manifest.clone(),
                    p.fit,
                    p.scripting_warn,
                    p.allow_scripting,
                )
            })
            .map(|(folder, manifest, fit, scripting_warn, allow_scripting)| {
                self.review_card(
                    &Pending {
                        folder,
                        manifest,
                        fit,
                        scripting_warn,
                        allow_scripting,
                    },
                    cx,
                )
            });
        // Blocking ads first, while none is on and its own Install card isn't up.
        let ads = self
            .ad_offer()
            .filter(|_| supported() && self.pending.is_none())
            .and_then(|offer| self.ad_card(&offer, cx));
        let query = self.query.trim().to_string();
        let searching_name = !query.is_empty() && store_id(&query).is_none();
        let heading = |text: String| {
            div()
                .pt(px(12.))
                .text_size(to_rems(text::TITLE))
                .font_semibold()
                .child(text)
        };

        v_flex()
            .id("browser-extensions")
            .size_full()
            .p(px(16.))
            .gap(px(12.))
            .overflow_y_scroll()
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(Icon::new(crate::icons::Mark::Extensions).small())
                    .child(
                        div()
                            .flex_1()
                            .text_size(to_rems(text::DISPLAY_S))
                            .font_semibold()
                            .child(t!("settings-extensions")),
                    )
                    .child(
                        div().id("browser-extensions-close").test_support().child(
                            ui::icon_button(
                                "browser-extensions-close-button",
                                IconName::Close,
                                t!("palette-close"),
                            )
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ExtensionsEvent::Close))),
                        ),
                    ),
            )
            .child(
                div()
                    .text_size(to_rems(text::BODY))
                    .text_color(theme.muted_foreground)
                    .child(t!("browser-extensions-about")),
            )
            .when(!supported(), |el| {
                #[cfg(target_os = "macos")]
                let why = webkit::unsupported();
                #[cfg(not(target_os = "macos"))]
                let why = String::new();
                el.child(
                    div()
                        .text_size(to_rems(text::BODY))
                        .text_color(theme.red)
                        .child(why),
                )
            })
            .children(ads)
            .when(supported(), |el| {
                el.child(
                    h_flex()
                        .gap(px(8.))
                        .child(div().flex_1().child(Input::new(&self.search).small()))
                        .child(
                            Button::new("browser-extensions-folder")
                                .small()
                                .outline()
                                .label(t!("browser-extensions-folder"))
                                .disabled(busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.pick(true, window, cx)),
                                ),
                        )
                        .child(
                            Button::new("browser-extensions-file")
                                .small()
                                .outline()
                                .label(t!("browser-extensions-file"))
                                .disabled(busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.pick(false, window, cx)),
                                ),
                        ),
                )
                .when_some(self.busy.as_ref(), |el, what| {
                    el.child(
                        h_flex()
                            .gap(px(8.))
                            .text_size(to_rems(text::BODY))
                            .text_color(theme.muted_foreground)
                            .child(Spinner::new().small())
                            .child(what.shown().into_owned()),
                    )
                })
                .when_some(self.error.clone(), |el, e| {
                    el.child(
                        div()
                            .text_size(to_rems(text::BODY))
                            .text_color(theme.red)
                            .child(e),
                    )
                })
                .children(review)
                .child(heading(t!("browser-extensions-installed")))
                .child(
                    v_flex()
                        .when(installed.is_empty(), |el| {
                            el.child(
                                div()
                                    .text_size(to_rems(text::BODY))
                                    .text_color(theme.muted_foreground)
                                    .child(if self.loaded {
                                        t!("browser-extensions-empty")
                                    } else {
                                        t!("browser-extensions-loading")
                                    }),
                            )
                        })
                        .when(!installed.is_empty(), |el| {
                            el.child(ui::group(installed, cx))
                        }),
                )
                .child(heading(t!("browser-extensions-from-store")))
                .child(
                    v_flex()
                        .when(!starters.is_empty(), |el| el.child(ui::group(starters, cx)))
                        .when(searching_name, |el| {
                            let url = catalog::store_search_url(&query);
                            el.child(
                                h_flex()
                                    .id("browser-extensions-store-search")
                                    .py(px(8.))
                                    .gap(px(8.))
                                    .text_size(to_rems(text::BODY))
                                    .text_color(crate::palette::link(cx))
                                    .cursor_pointer()
                                    .child(Icon::new(crate::assets::Lucide::Search).xsmall())
                                    .child(t!("browser-extensions-search-store", query = &query))
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.emit(ExtensionsEvent::Open(url.clone()))
                                    })),
                            )
                        }),
                )
            })
    }
}

/// Ad and tracker networks the built-in blocker (macOS; see `blocker`) stops pages loading from:
/// the big ad exchanges and analytics beacons, by their own domains. A short list on purpose:
/// what's here is never a site's own content, so blocking it breaks nothing a page needs.
const TRACKERS: &[&str] = &[
    "doubleclick.net",
    "googlesyndication.com",
    "googleadservices.com",
    "google-analytics.com",
    "googletagmanager.com",
    "googletagservices.com",
    "adservice.google.com",
    "pagead2.googlesyndication.com",
    "amazon-adsystem.com",
    "adsrvr.org",
    "adnxs.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
    "rubiconproject.com",
    "pubmatic.com",
    "openx.net",
    "casalemedia.com",
    "smartadserver.com",
    "moatads.com",
    "scorecardresearch.com",
    "quantserve.com",
    "quantcount.com",
    "hotjar.com",
    "mouseflow.com",
    "fullstory.com",
    "mixpanel.com",
    "segment.io",
    "segment.com",
    "amplitude.com",
    "branch.io",
    "adjust.com",
    "appsflyer.com",
    "connect.facebook.net",
    "ads-twitter.com",
    "analytics.twitter.com",
    "ads.linkedin.com",
    "px.ads.linkedin.com",
    "bat.bing.com",
    "clarity.ms",
    "yandex.ru/metrika",
    "mc.yandex.ru",
    "advertising.com",
    "media.net",
    "zedo.com",
    "yieldmo.com",
    "sharethrough.com",
    "teads.tv",
    "3lift.com",
    "bidswitch.net",
    "contextweb.com",
    "lijit.com",
    "sovrn.com",
    "indexww.com",
    "chartbeat.com",
    "newrelic.com/nr-",
    "nr-data.net",
    "adform.net",
    "serving-sys.com",
    "everesttech.net",
    "demdex.net",
    "omtrdc.net",
    "krxd.net",
    "bluekai.com",
    "exelator.com",
    "agkn.com",
    "rlcdn.com",
    "tapad.com",
    "crwdcntrl.net",
];

/// The tracker list as WebKit's content rules: one block rule per entry, for loads from it on
/// another site's page (third-party), so the networks' own sites still open.
#[cfg_attr(windows, allow(dead_code))] // Only WebKit takes it; tested everywhere.
fn content_rules() -> String {
    let rules: Vec<serde_json::Value> = TRACKERS
        .iter()
        .map(|entry| {
            let (host, path) = entry.split_once('/').unwrap_or((entry, ""));
            let mut filter = format!("^https?://([^/]+\\.)?{}[:/]", regex_escape(host));
            if !path.is_empty() {
                filter.push_str(&regex_escape(path));
            }
            serde_json::json!({
                "trigger": { "url-filter": filter, "load-type": ["third-party"] },
                "action": { "type": "block" },
            })
        })
        .collect();
    serde_json::Value::Array(rules).to_string()
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn regex_escape(s: &str) -> String {
    s.chars()
        .flat_map(|c| {
            let special = matches!(
                c,
                '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '^' | '$' | '\\'
            );
            special
                .then_some('\\')
                .into_iter()
                .chain(std::iter::once(c))
        })
        .collect()
}

/// The built-in ad and tracker blocker on Linux: the same rules, as one of WebKitGTK's content
/// filters (`browser_adblock::webkit`), compiled once. They apply from the next load on.
#[cfg(target_os = "linux")]
pub mod blocker {
    use crate::panels::browser_adblock::Rules;
    use crate::panels::browser_adblock::webkit::{self, List};
    use gtk::glib;
    use gtk::glib::prelude::ObjectExt as _;
    use std::cell::RefCell;

    /// The compiled list once WebKit has it, and the views (with on/off) waiting for it.
    #[derive(Default)]
    struct State {
        list: Option<List>,
        compiling: bool,
        waiting: Vec<(glib::WeakRef<webkit2gtk::WebView>, bool)>,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::default();
    }

    fn apply(view: &webkit2gtk::WebView, list: &List, on: bool) {
        let list = std::slice::from_ref(list);
        webkit::apply_to(view, list, if on { list } else { &[] });
    }

    /// Block trackers in `wv`'s pages from its next load (`on`), or stop.
    pub fn set(wv: &wry::WebView, on: bool) {
        use wry::WebViewExtUnix as _;
        let view = wv.webview();
        if let Some(list) = STATE.with_borrow(|s| s.list.clone()) {
            apply(&view, &list, on);
            return;
        }
        let compile = STATE.with_borrow_mut(|s| {
            s.waiting
                .retain(|(v, _)| v.upgrade().is_some_and(|v| v != view));
            s.waiting.push((view.downgrade(), on));
            !std::mem::replace(&mut s.compiling, true)
        });
        if !compile {
            return;
        }
        let rules = vec![(
            "trek-trackers-1".to_string(),
            Rules::Text(super::content_rules()),
        )];
        let loading = webkit::load_in(rules, "trek-trackers-");
        glib::MainContext::default().spawn_local(async move {
            let list = match loading.recv().await {
                Ok(Ok(loaded)) => loaded.lists.into_iter().next(),
                Ok(Err(e)) => {
                    tracing::warn!("browser: the tracker list didn't compile: {e}");
                    None
                }
                Err(_) => None,
            };
            let waiting = STATE.with_borrow_mut(|s| {
                s.compiling = false;
                s.list = list.clone();
                std::mem::take(&mut s.waiting)
            });
            let Some(list) = list else { return };
            for (view, on) in waiting {
                if let Some(view) = view.upgrade() {
                    apply(&view, &list, on);
                }
            }
        });
    }
}

/// The built-in ad and tracker blocker (macOS): WKWebView runs no extensions, but takes content
/// rules (Safari's own content-blocker format), compiled once and added to each view's
/// controller. They apply from the next load on.
#[cfg(target_os = "macos")]
pub mod blocker {
    use objc2::rc::Retained;
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};
    use std::cell::RefCell;

    /// The compiled list once WebKit has it, and the views (with on/off) waiting for it.
    #[derive(Default)]
    struct State {
        list: Option<Retained<WKContentRuleList>>,
        compiling: bool,
        waiting: Vec<(Retained<WKWebView>, bool)>,
    }

    thread_local! {
        static STATE: RefCell<State> = RefCell::default();
    }

    fn apply(view: &WKWebView, list: &WKContentRuleList, on: bool) {
        // SAFETY: main thread (the views live there), a live view and list.
        unsafe {
            let controller = view.configuration().userContentController();
            controller.removeContentRuleList(list);
            if on {
                controller.addContentRuleList(list);
            }
        }
    }

    /// Block trackers in `wv`'s pages from its next load (`on`), or stop.
    pub fn set(wv: &wry::WebView, on: bool) {
        use wry::WebViewExtMacOS as _;
        let view: Retained<WKWebView> = Retained::into_super(wv.webview());
        let Some(mtm) = objc2::MainThreadMarker::new() else {
            return;
        };
        let compile = STATE.with_borrow_mut(|state| {
            if let Some(list) = &state.list {
                apply(&view, list, on);
                return false;
            }
            state.waiting.retain(|(v, _)| *v != view);
            state.waiting.push((view, on));
            !std::mem::replace(&mut state.compiling, true)
        });
        if !compile {
            return;
        }
        let done = block2::RcBlock::new(|list: *mut WKContentRuleList, error: *mut NSError| {
            // SAFETY: WebKit hands a valid list or nil, on the main thread.
            let list = unsafe { Retained::retain(list) };
            if list.is_none() {
                let why = unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
                tracing::warn!("browser: the tracker list didn't compile: {why:?}");
            }
            STATE.with_borrow_mut(|state| {
                state.compiling = false;
                let waiting = std::mem::take(&mut state.waiting);
                if let Some(list) = list {
                    for (view, on) in waiting {
                        apply(&view, &list, on);
                    }
                    state.list = Some(list);
                }
            });
        });
        // SAFETY: main thread; WebKit copies the block.
        unsafe {
            if let Some(store) = WKContentRuleListStore::defaultStore(mtm) {
                store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                    Some(&NSString::from_str("trek-trackers-1")),
                    Some(&NSString::from_str(&super::content_rules())),
                    Some(&done),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Store, TRACKERS, content_rules, crx_url, crx_zip, store_id, unpack_crx};
    use std::io::Write as _;

    const UBOL: &str = "ddkjiahejlhfcafbddmgiahcphecmpfh";

    #[test]
    fn store_links_name_their_extension() {
        for link in [
            "https://chromewebstore.google.com/detail/ublock-origin-lite/ddkjiahejlhfcafbddmgiahcphecmpfh",
            "https://chromewebstore.google.com/detail/ddkjiahejlhfcafbddmgiahcphecmpfh?hl=en",
            "chromewebstore.google.com/detail/ublock-origin-lite/ddkjiahejlhfcafbddmgiahcphecmpfh/reviews",
            "https://chrome.google.com/webstore/detail/ublock-origin-lite/ddkjiahejlhfcafbddmgiahcphecmpfh",
            "  ddkjiahejlhfcafbddmgiahcphecmpfh  ",
        ] {
            assert_eq!(store_id(link), Some((Store::Chrome, UBOL.into())), "{link}");
        }
        assert_eq!(
            store_id(
                "https://microsoftedge.microsoft.com/addons/detail/ublock-origin-lite/cimighlppcgcoapaliogpjjdehbnofhn"
            ),
            Some((Store::Edge, "cimighlppcgcoapaliogpjjdehbnofhn".into()))
        );
        for not in [
            "https://example.com/detail/x/ddkjiahejlhfcafbddmgiahcphecmpfh",
            "https://chromewebstore.google.com/category/extensions",
            // Not the store's alphabet (a–p), or not 32 letters.
            "https://chromewebstore.google.com/detail/x/zzkjiahejlhfcafbddmgiahcphecmpfh",
            "ddkjiahejlhfcafbddmgiahcphecmpf",
            "",
        ] {
            assert_eq!(store_id(not), None, "{not}");
        }
    }

    #[test]
    fn the_store_sends_the_package_for_the_id() {
        assert!(crx_url(Store::Chrome, UBOL).contains(&format!("x=id%3D{UBOL}%26uc")));
        assert!(crx_url(Store::Chrome, UBOL).starts_with("https://clients2.google.com/"));
        assert!(crx_url(Store::Edge, UBOL).starts_with("https://edge.microsoft.com/"));
    }

    fn zip_of(files: &[(&str, &str)]) -> Vec<u8> {
        let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in files {
            out.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            out.write_all(body.as_bytes()).unwrap();
        }
        out.finish().unwrap().into_inner()
    }

    fn crx3(zip: &[u8]) -> Vec<u8> {
        let header = [7u8; 20];
        let mut crx = b"Cr24".to_vec();
        crx.extend(3u32.to_le_bytes());
        crx.extend((header.len() as u32).to_le_bytes());
        crx.extend(header);
        crx.extend(zip);
        crx
    }

    #[test]
    fn a_package_is_its_zip_after_the_header() {
        let zip = zip_of(&[("manifest.json", "{}")]);
        assert_eq!(crx_zip(&crx3(&zip)).unwrap(), &zip[..]);
        let mut crx2 = b"Cr24".to_vec();
        crx2.extend(2u32.to_le_bytes());
        crx2.extend(3u32.to_le_bytes()); // key
        crx2.extend(2u32.to_le_bytes()); // signature
        crx2.extend([1, 2, 3, 4, 5]);
        crx2.extend(&zip);
        assert_eq!(crx_zip(&crx2).unwrap(), &zip[..]);
        assert_eq!(crx_zip(&zip).unwrap(), &zip[..]);
        assert!(crx_zip(b"<html>not found</html>").is_err());
        assert!(crx_zip(b"Cr24\x03\0\0\0\xff\xff\0\0").is_err());
        assert!(crx_zip(b"Cr24\x09\0\0\0\0\0\0\0").is_err());
    }

    #[test]
    fn a_package_unpacks_without_the_stores_signatures() {
        let dir = std::env::temp_dir().join(format!("trek-ext-test-{}", std::process::id()));
        let dest = dir.join(UBOL);
        let zip = zip_of(&[
            ("manifest.json", r#"{"name":"x","manifest_version":3}"#),
            ("js/content.js", "1"),
            ("_metadata/verified_contents.json", "[]"),
            // The store's mark is Trek's alone to write: a package's own goes as it's unpacked.
            (super::updates::STORE_MARK, ""),
        ]);
        unpack_crx(&crx3(&zip), &dest).unwrap();
        assert!(dest.join("manifest.json").is_file());
        assert!(dest.join("js/content.js").is_file());
        assert!(!dest.join("_metadata").exists());
        assert!(!super::updates::from_a_store(&dest));
        // Again, over the last one: it's replaced.
        unpack_crx(&crx3(&zip_of(&[("manifest.json", "{}")])), &dest).unwrap();
        assert!(!dest.join("js").exists());
        // No manifest: refused, and what was there stays.
        assert!(unpack_crx(&crx3(&zip_of(&[("a.js", "1")])), &dest).is_err());
        assert!(dest.join("manifest.json").is_file());
        // A name reaching out of the folder: refused.
        assert!(unpack_crx(&crx3(&zip_of(&[("../evil.js", "1")])), &dest).is_err());
        assert!(!dir.join("evil.js").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_tracker_list_is_one_third_party_block_rule_each() {
        let rules: Vec<serde_json::Value> = serde_json::from_str(&content_rules()).unwrap();
        assert_eq!(rules.len(), TRACKERS.len());
        let first = &rules[0];
        assert_eq!(first["action"]["type"], "block");
        assert_eq!(first["trigger"]["load-type"][0], "third-party");
        assert_eq!(
            first["trigger"]["url-filter"],
            "^https?://([^/]+\\.)?doubleclick\\.net[:/]"
        );
        // A path narrows the rule to it.
        let metrika = rules
            .iter()
            .find(|r| {
                r["trigger"]["url-filter"]
                    .as_str()
                    .unwrap()
                    .contains("yandex\\.ru")
            })
            .unwrap();
        assert!(
            metrika["trigger"]["url-filter"]
                .as_str()
                .unwrap()
                .ends_with("[:/]metrika")
        );
    }
}
