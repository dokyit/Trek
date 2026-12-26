//! The Browser's extensions on macOS: WebKit's own (`WKWebExtension`, macOS 15.4 and later), which
//! runs Chrome and Firefox extensions from their folders: background service workers, content
//! scripts, declarativeNetRequest rules, storage, popups and options pages. One controller serves
//! every Browser view (each is made with it in its configuration: `configuration`); Trek tells it
//! which tabs there are and which is in front (`sync_tabs`), shows an extension's popup under its
//! toolbar button and its pages in a window of their own, and asks the user before an extension
//! gets more than it was installed with (`prompts`, answered in the Browser).
//!
//! What's installed is Trek's list (`registry`); WebKit keeps each extension's storage, under the
//! extension's id. Everything here is the main thread's: WebKit calls the delegate there, and the
//! state is a thread local that no WebKit call is made while borrowing (a call can come back in).

use super::{
    Extension, bridge, catalog, channel, compat, extensions_dir, manifest, registry, updates,
};
use crate::panels::browser::owed::Owed;
use block2::{DynBlock, RcBlock};
use objc2::rc::{Retained, Weak};
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
};
use objc2_app_kit::{NSBackingStoreType, NSView, NSWindow, NSWindowDelegate, NSWindowStyleMask};
use objc2_foundation::{
    NSArray, NSData, NSDate, NSError, NSNotification, NSPoint, NSRect, NSRectEdge, NSSet, NSSize,
    NSString, NSURL, NSURLRequest, NSURLResponse, NSUUID,
};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKURLSchemeHandler, WKURLSchemeTask, WKUserScript,
    WKUserScriptInjectionTime, WKWebExtension, WKWebExtensionAction, WKWebExtensionContext,
    WKWebExtensionContextPermissionStatus, WKWebExtensionController,
    WKWebExtensionControllerConfiguration, WKWebExtensionControllerDelegate,
    WKWebExtensionDataRecord, WKWebExtensionMatchPattern, WKWebExtensionMessagePort,
    WKWebExtensionPermission, WKWebExtensionTab, WKWebExtensionTabChangedProperties,
    WKWebExtensionTabConfiguration, WKWebExtensionWindow, WKWebExtensionWindowConfiguration,
    WKWebExtensionWindowState, WKWebExtensionWindowType, WKWebView, WKWebViewConfiguration,
    WKWebsiteDataStore,
};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};
use trek_i18n::{Said, said, t};

use crate::panels::browser::{shown, shown_url};

/// Whether this macOS has WebKit's extensions (15.4 and later).
pub fn supported() -> bool {
    objc2::available!(macos = 15.4)
}

/// The permission that lets an extension read other extensions' pages (see `attach`).
const SCRIPTING: &str = "scripting";

struct State {
    controller: Retained<WKWebExtensionController>,
    delegate: Retained<Delegate>,
    /// Loaded extensions, by id.
    contexts: HashMap<String, Retained<WKWebExtensionContext>>,
    /// Why an extension didn't load, by id.
    failed: HashMap<String, Said>,
    /// Each loaded extension's toolbar icon, from its manifest (read once, not as it draws).
    icons: HashMap<String, Option<PathBuf>>,
    /// Each loaded extension's place in the installed list (its toolbar button's).
    rank: HashMap<String, usize>,
    /// One per Browser panel, by its key, and one per extension page opened as a tab
    /// (`open_page_tab`, from `PAGE_KEYS` on).
    windows: Vec<Retained<ExtWindow>>,
    focused: Option<u64>,
    /// Opens an address in a new Browser tab (the last Browser synced).
    open_tab: Option<Rc<dyn Fn(String)>>,
    /// Where the next popup shows: under the toolbar button just clicked.
    anchor: Option<(Retained<NSView>, NSRect)>,
    /// Extension pages (options) open in windows of their own.
    pages: Vec<Retained<NSWindow>>,
    /// How many of them were opened as tabs.
    page_tabs: u64,
    prompts: Vec<Pending>,
    /// The popup last shown: whose it is, its action, and its page (for the shots driver to read).
    popup: Option<Popup>,
    /// Unseen pages of extensions' own, for the shots driver to ask their APIs from.
    probes: HashMap<String, Retained<WKWebView>>,
    /// Extensions unloaded just now, whose web process is still to end (`end_unloaded`).
    unloading: Vec<Unloading>,
    /// From when each extension unloaded since Trek started may load again, those waiting to
    /// (`load_when_free`), and how often each has failed to start since (`check_started`).
    free_at: HashMap<String, Instant>,
    reloads: Vec<registry::Installed>,
    failed_starts: HashMap<String, u8>,
    /// Extensions taken out, until what their pages kept is gone (`clear_removed`).
    clearing: Vec<Clearing>,
    /// Extensions loaded again, until their background is known to run (`check_started`).
    starting: HashMap<String, Starting>,
    /// The load under way for each extension (WebKit reads its files first), by number: one that
    /// was unloaded or loaded again meanwhile isn't the one to run.
    loading: HashMap<String, u64>,
    loads: u64,
    /// The toolbar button clicked last, while its extension starts (`perform_action`).
    click: Option<Click>,
    next_prompt: u64,
    /// `tabs.create` calls waiting for the Browser's new tab, oldest first.
    new_tabs: Vec<(NewTab, Instant)>,
    /// Extensions' DevTools windows (`open_devtools`), for the shots driver.
    devtools: HashMap<String, Retained<WKWebView>>,
    /// Extensions whose background isn't let go to sleep any more (`stay_awake`).
    awake: BTreeSet<String>,
    /// When WebKit was last told the extensions are in use (`in_use`).
    in_use: Instant,
}

/// An extension WebKit has unloaded, until its web process has ended too.
struct Unloading {
    ext: String,
    /// Its process, and when that started (never another given the same number since).
    process: Option<(i32, i64)>,
    since: Instant,
    /// How long it then has to stay away before it may load again.
    settle: Duration,
    /// Tabs asked for its frames that haven't answered, and whether any had one.
    asked: Rc<Cell<usize>>,
    framed: Rc<Cell<bool>>,
}

/// An extension taken out, whose pages' own data (IndexedDB, caches) is still to go.
struct Clearing {
    ext: String,
    /// The page that clears it, and since when, once the extension's own process has ended.
    page: Option<(Retained<WKWebView>, Instant)>,
    /// Its storage areas are gone (`remove_data`).
    areas: Rc<Cell<bool>>,
}

/// An extension loaded again, whose background is still to show that it runs.
struct Starting {
    entry: registry::Installed,
    context: Retained<WKWebExtensionContext>,
    since: Instant,
    /// WebKit says it runs, and it says so itself (`background_up`), where it can.
    loaded: bool,
    up: bool,
}

/// A click on an extension's toolbar button, waiting for its background.
struct Click {
    ext: String,
    context: Retained<WKWebExtensionContext>,
    tab: Option<Retained<ExtTab>>,
    /// The site that tab showed: the click gives the extension that one, and no other.
    site: Option<String>,
    since: Instant,
}

struct Popup {
    ext: String,
    action: Retained<WKWebExtensionAction>,
    page: Option<Retained<WKWebView>>,
}

/// A `tabs.create` waiting for its tab: let go of first (Trek exiting), it gets none.
type NewTab = Owed<NewTabFn>;
type NewTabFn = dyn Fn(*mut ProtocolObject<dyn WKWebExtensionTab>, *mut NSError);

fn no_tab(done: &DynBlock<NewTabFn>) {
    done.call((std::ptr::null_mut(), std::ptr::null_mut()));
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// Bumped on every change the Browser shows (an extension loaded, an action's badge, a prompt).
    static GENERATION: Cell<u64> = const { Cell::new(0) };
    static WAKER: RefCell<Option<async_channel::Sender<()>>> = const { RefCell::new(None) };
}

/// `f` on the state, once there is one (`ensure`); never call WebKit inside.
fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with_borrow_mut(|s| s.as_mut().map(f))
}

/// Something the Browser shows changed: draw again.
pub(super) fn changed() {
    GENERATION.set(GENERATION.get() + 1);
    WAKER.with_borrow(|w| {
        if let Some(w) = w {
            let _ = w.try_send(());
        }
    });
}

pub fn generation() -> u64 {
    GENERATION.get()
}

/// Wake `tx` on each change (`generation`): the app redraws.
pub fn set_waker(tx: async_channel::Sender<()>) {
    WAKER.set(Some(tx));
}

pub fn has_waker() -> bool {
    WAKER.with_borrow(|w| w.is_some())
}

/// Make the controller, the first time, and load what's installed and on. False where WebKit
/// has no extensions.
pub fn ensure() -> bool {
    if !supported() {
        return false;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let fresh = STATE.with_borrow_mut(|s| {
        if s.is_some() {
            return false;
        }
        // SAFETY: main thread; plain object creation and a delegate WebKit holds weakly (kept in
        // the state for as long as the controller).
        unsafe {
            // `ws` and `wss` are not registered with WebKit as schemes for match patterns
            // (`registerCustomURLScheme`), although Chrome's patterns take them (`ws://*/*`):
            // WebKit treats a registered scheme as an extension's own, which no page's
            // Content-Security-Policy applies to. Registered, every page in every web view of
            // the app (a site in the Browser, a plugin's page, an agent's artifact) could open a
            // WebSocket to any host whatever its `connect-src` said. A pattern with those
            // schemes is one WebKit doesn't take. Chrome's own scheme for extensions is one, and
            // the only one: see `bridge::SCHEME`.
            WKWebExtensionMatchPattern::registerCustomURLScheme(
                &NSString::from_str(bridge::SCHEME),
                mtm,
            );
            let config = if trek_core::paths::isolated() {
                // A test profile keeps its extensions' storage apart from the user's.
                let id = NSUUID::from_bytes(uuid_bytes(&trek_core::paths::data_dir()));
                WKWebExtensionControllerConfiguration::configurationWithIdentifier(&id, mtm)
            } else {
                WKWebExtensionControllerConfiguration::defaultConfiguration(mtm)
            };
            // Extensions' own pages and backgrounds name a browser (WebKit's bare agent names
            // none, and Bitwarden stopped at `this.device`): Chrome, whose packages these are.
            // Named Safari, an extension takes its Safari paths, which talk to the native code
            // its own Safari app carries (Bitwarden's background waited on its Swift handler
            // forever and its popup never opened). The Browser's tabs still say Safari.
            let pages = config.webViewConfiguration();
            pages.setApplicationNameForUserAgent(Some(&NSString::from_str(
                &extension_application_name(),
            )));
            // (WebKit's copies of it for each extension share the scripts.)
            guard(&pages, mtm);
            config.setWebViewConfiguration(Some(&pages));
            let controller = WKWebExtensionController::initWithConfiguration(
                WKWebExtensionController::alloc(mtm),
                &config,
            );
            let delegate: Retained<Delegate> = msg_send![Delegate::alloc(mtm), init];
            controller.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
            *s = Some(State {
                controller,
                delegate,
                contexts: HashMap::new(),
                failed: HashMap::new(),
                icons: HashMap::new(),
                rank: HashMap::new(),
                windows: vec![],
                focused: None,
                open_tab: None,
                anchor: None,
                pages: vec![],
                page_tabs: 0,
                prompts: vec![],
                popup: None,
                probes: HashMap::new(),
                unloading: vec![],
                free_at: HashMap::new(),
                reloads: vec![],
                clearing: vec![],
                failed_starts: HashMap::new(),
                starting: HashMap::new(),
                loading: HashMap::new(),
                loads: 0,
                click: None,
                next_prompt: 1,
                new_tabs: vec![],
                devtools: HashMap::new(),
                awake: BTreeSet::new(),
                in_use: Instant::now(),
            });
        }
        true
    });
    if fresh {
        for id in registry::clearing(&extensions_dir()) {
            clear(&id);
        }
        for entry in registry::load(&extensions_dir()) {
            if entry.enabled {
                load_when_free(entry);
            }
        }
    }
    true
}

/// What extensions' own pages add to WebKit's agent: a Chrome of the same age as this WebKit
/// (`Chrome/<n>`), so Chrome packages take their Chrome paths.
pub fn extension_application_name() -> String {
    format!("Chrome/{}.0.0.0 Safari/605.1.15", super::CHROME_MAJOR)
}

fn uuid_bytes(path: &std::path::Path) -> [u8; 16] {
    use sha2::Digest as _;
    let hash = sha2::Sha256::digest(path.to_string_lossy().as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes
}

/// Have every page and frame of a view with `config` start with Trek's guard (`compat::GUARD`),
/// in the page's own world: it does nothing where there are no extension APIs.
fn guard(config: &WKWebViewConfiguration, mtm: MainThreadMarker) {
    // SAFETY: main thread, a live configuration; WebKit keeps the script.
    unsafe {
        config.userContentController().addUserScript(
            &WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(mtm),
                &NSString::from_str(compat::GUARD),
                WKUserScriptInjectionTime::AtDocumentStart,
                false,
                &WKContentWorld::pageWorld(mtm),
            ),
        );
    }
}

/// A configuration for a new Browser view, with the extensions' controller in it (`None` where
/// WebKit has none). A fresh one per view: wry registers each view's own handlers on it.
pub fn configuration() -> Option<Retained<WKWebViewConfiguration>> {
    if !ensure() {
        return None;
    }
    all_in_use();
    let mtm = MainThreadMarker::new()?;
    let controller = with(|s| s.controller.clone())?;
    // SAFETY: main thread; the configuration is new and the controller live.
    unsafe {
        let config = WKWebViewConfiguration::new(mtm);
        config.setWebExtensionController(Some(&controller));
        // For an extension's own frames in its pages.
        guard(&config, mtm);
        Some(config)
    }
}

/// Put the extensions' controller in `config` (one WebKit made for a page's popup) unless it
/// already has one: WebKit copies the opener's configuration, so it normally does.
pub fn attach_controller(config: &WKWebViewConfiguration) {
    if !ensure() {
        return;
    }
    let Some(controller) = with(|s| s.controller.clone()) else {
        return;
    };
    // SAFETY: main thread (the popup's view is made there); the view isn't made yet.
    unsafe {
        if config.webExtensionController().is_none() {
            config.setWebExtensionController(Some(&controller));
        }
    }
}

/// Where the copy of a folder of the user's runs from, as extension `id`.
fn running_copy(id: &str) -> PathBuf {
    extensions_dir().join(".running").join(id)
}

/// Load installed extension `entry` (WebKit reads its folder, then it runs).
fn load(entry: registry::Installed) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(number) = with(|s| {
        s.loads += 1;
        s.loading.insert(entry.id.clone(), s.loads);
        s.loads
    }) else {
        return;
    };
    let folder = entry.folder_in(&extensions_dir());
    if let Err(why) = compat::allowed(&folder) {
        with(|s| {
            s.loading.remove(&entry.id);
            s.failed.insert(entry.id.clone(), why.into());
        });
        changed();
        return;
    }
    // A folder of the user's stays as it is: a copy of it runs.
    let folder = match entry.folder {
        Some(_) => {
            let copy = running_copy(&entry.id);
            if let Err(e) = compat::copy(&folder, &copy) {
                with(|s| {
                    s.loading.remove(&entry.id);
                    let why = said!("browser-extension-folder-unreadable", error = e.to_string());
                    s.failed.insert(entry.id.clone(), why);
                });
                changed();
                return;
            }
            if let Err(why) = compat::forget_added(&copy) {
                with(|s| {
                    s.loading.remove(&entry.id);
                    s.failed.insert(entry.id.clone(), why.into());
                });
                changed();
                return;
            }
            copy
        }
        None => folder,
    };
    // The Chrome APIs WebKit lacks that can be made from what it has, before its background. One
    // that can't have them doesn't run: they come with Trek's guard.
    if let Err(e) = compat::patch(&folder) {
        tracing::warn!("browser extensions: {}: no compat shim: {e}", entry.id);
        with(|s| {
            s.loading.remove(&entry.id);
            s.failed.insert(entry.id.clone(), e.into());
        });
        changed();
        return;
    }
    // WebKit takes an absolute file URL (and stops the app on any other).
    let Ok(folder) = folder.canonicalize() else {
        with(|s| {
            s.failed
                .insert(entry.id.clone(), said!("browser-extension-folder-gone"))
        });
        changed();
        return;
    };
    let url =
        NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&folder.to_string_lossy()), true);
    let done = RcBlock::new(move |ext: *mut WKWebExtension, error: *mut NSError| {
        // Turned off, removed or installed again since.
        let current = with(|s| {
            let current = s.loading.get(&entry.id) == Some(&number);
            if current {
                s.loading.remove(&entry.id);
            }
            current
        });
        if current != Some(true) {
            return;
        }
        // SAFETY: WebKit hands a valid extension or nil, on the main thread.
        match unsafe { Retained::retain(ext) } {
            Some(ext) => attach(&entry, &ext),
            None => {
                let why = unsafe { error.as_ref() }
                    .map(|e| Said::from(e.localizedDescription().to_string()))
                    .unwrap_or_else(|| said!("browser-extension-unreadable"));
                with(|s| s.failed.insert(entry.id.clone(), why));
                changed();
            }
        }
    });
    // SAFETY: main thread; WebKit copies the block.
    unsafe { WKWebExtension::extensionWithResourceBaseURL_completionHandler(&url, &done, mtm) };
}

/// Run `ext` as installed extension `entry`: with the permissions it was installed with (the user
/// agreed to them then) and those allowed since.
fn attach(entry: &registry::Installed, ext: &WKWebExtension) {
    // The manifest as WebKit has it, looked at like the one in the folder (`compat::allowed`).
    // SAFETY: main thread, a live extension; it was read from JSON.
    let manifest = unsafe { ext.manifest() };
    let manifest = channel::to_json(&manifest);
    if let Err(why) = match manifest.is_object() {
        true => compat::fits(&manifest),
        false => Err(said!("browser-extension-manifest-unreadable")),
    } {
        with(|s| s.failed.insert(entry.id.clone(), why.into()));
        changed();
        return;
    }
    let Some(controller) = with(|s| s.controller.clone()) else {
        return;
    };
    let granted = WKWebExtensionContextPermissionStatus::GrantedExplicitly;
    let denied = WKWebExtensionContextPermissionStatus::DeniedExplicitly;
    // Reading other extensions' pages needs the `scripting` permission, so an extension that
    // isn't a starter from its store asks the user first. WebKit enforces the permission itself:
    // it's refused here (no `chrome.scripting` at all) unless `may_script` — a starter from its
    // store, or one the user allowed (`script_ok`). The guard in JavaScript (`bridge`) stays as a
    // second layer.
    let may_script = may_script(entry);
    // SAFETY: main thread; a new context for a live extension.
    let ctx = unsafe {
        let ctx = WKWebExtensionContext::contextForExtension(ext);
        // Its id keeps its storage and its pages' address from one run to the next.
        ctx.setUniqueIdentifier(&NSString::from_str(&entry.id));
        if let Some(base) = NSURL::URLWithString(&NSString::from_str(&bridge::origin(&entry.id))) {
            ctx.setBaseURL(&base);
        }
        ctx.setInspectable(true);
        // `scripting` is granted only when `may_script`, and always from here (not from `allowed`),
        // whether the extension lists it among its permissions or its optional ones. WebKit holds
        // to this itself, so an extension the user hasn't allowed has no chrome.scripting at all.
        let wants_scripting = ext
            .requestedPermissions()
            .iter()
            .chain(ext.optionalPermissions().iter())
            .any(|p| &*p.to_string() == SCRIPTING);
        for p in ext.requestedPermissions().iter() {
            if &*p.to_string() != SCRIPTING {
                ctx.setPermissionStatus_forPermission(granted, &p);
            }
        }
        if wants_scripting {
            let status = if may_script { granted } else { denied };
            ctx.setPermissionStatus_forPermission(status, &NSString::from_str(SCRIPTING));
        }
        for p in &entry.allowed {
            // `scripting` lives in `script_ok` now, never in `allowed`.
            if p != SCRIPTING {
                ctx.setPermissionStatus_forPermission(granted, &NSString::from_str(p));
            }
        }
        // (`keep_apart` has the rest: an extension's address is no site.)
        for m in ext.allRequestedMatchPatterns().iter() {
            if !of_an_extension(m.scheme()) {
                ctx.setPermissionStatus_forMatchPattern(granted, &m);
            }
        }
        for site in &entry.allowed_sites {
            if bridge::of_an_extension(site) {
                continue;
            }
            let site = NSString::from_str(site);
            let mtm = MainThreadMarker::new_unchecked();
            if let Some(m) = WKWebExtensionMatchPattern::matchPatternWithString(&site, mtm) {
                ctx.setPermissionStatus_forMatchPattern(granted, &m);
            }
        }
        ctx
    };
    let installed = registry::load(&extensions_dir());
    let others = installed.iter().map(|e| e.id.as_str());
    keep_apart(&ctx, others.filter(|id| *id != entry.id));
    let icon = manifest::read(&entry.folder_in(&extensions_dir()))
        .ok()
        .and_then(|m| m.icon);
    let rank = installed
        .iter()
        .position(|e| e.id == entry.id)
        .unwrap_or(usize::MAX);
    in_use(&entry.id);
    // Those that run already may not know of it yet.
    let running = with(|s| {
        let others = s.contexts.iter().filter(|(id, _)| **id != entry.id);
        others.map(|(_, c)| c.clone()).collect::<Vec<_>>()
    });
    for other in running.unwrap_or_default() {
        keep_apart(&other, [entry.id.as_str()].into_iter());
    }
    // SAFETY: main thread, no state borrowed (loading calls the delegate).
    let loaded = unsafe { controller.loadExtensionContext_error(&ctx) };
    with(|s| match loaded {
        Ok(()) => {
            s.failed.remove(&entry.id);
            s.icons.insert(entry.id.clone(), icon);
            s.rank.insert(entry.id.clone(), rank);
            s.contexts.insert(entry.id.clone(), ctx);
        }
        Err(e) => {
            s.failed.insert(
                entry.id.clone(),
                e.localizedDescription().to_string().into(),
            );
        }
    });
    check_started(entry);
    changed();
}

/// Whether extension `entry` may hold the `scripting` permission (see where it's granted). True
/// when the user allowed it (`script_ok`, set on the Install card or the Extensions page's row),
/// and for a starter from its store. A copy installed by hand is never a starter: only Trek marks
/// an extension as a store's, as it downloads it.
pub(super) fn may_script(entry: &registry::Installed) -> bool {
    entry.script_ok
        || (entry.folder.is_none()
            && catalog::by_id(&entry.id).is_some()
            && updates::from_a_store(&entry.folder_in(&extensions_dir())))
}

/// `may_script` for the installed extension with this id (false if it isn't installed).
pub(super) fn may_script_id(id: &str) -> bool {
    registry::load(&extensions_dir())
        .iter()
        .find(|e| e.id == id)
        .is_some_and(may_script)
}

/// Refuse extension `ctx` the other extensions' addresses, whatever sites it has: "all sites" is
/// sites, in a tab and in a frame in a site's page alike. Its own pages are its own regardless.
/// `others` are denied by name as well as all together.
fn keep_apart<'a>(ctx: &WKWebExtensionContext, others: impl Iterator<Item = &'a str>) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for host in std::iter::once("*").chain(others) {
        let pages = NSString::from_str(&format!("{}*", bridge::origin(host)));
        // SAFETY: main thread, a live context; the scheme is one WebKit knows (`ensure`).
        unsafe {
            match WKWebExtensionMatchPattern::matchPatternWithString(&pages, mtm) {
                Some(pages) => ctx.setPermissionStatus_forMatchPattern(
                    WKWebExtensionContextPermissionStatus::DeniedExplicitly,
                    &pages,
                ),
                None => tracing::warn!("browser extensions: extensions aren't kept apart"),
            }
        }
    }
}

/// Whether `entry`, loaded again after an unload, has its background running. WebKit may have
/// started it where the extension's APIs aren't (`end_unloaded`) and say so, say nothing at all,
/// or even say that it runs: so a background with Trek's shim says it itself (`background_up`).
/// One that doesn't run in time is unloaded and loaded again, after the time WebKit takes to let
/// go of everything by itself.
fn check_started(entry: &registry::Installed) {
    let runs_from = match entry.folder {
        Some(_) => running_copy(&entry.id),
        None => entry.folder_in(&extensions_dir()),
    };
    let up = !compat::says_it_runs(&runs_from);
    let Some(ctx) = with(|s| {
        if !s.failed_starts.contains_key(&entry.id) {
            return None;
        }
        let context = s.contexts.get(&entry.id)?.clone();
        // SAFETY: main thread, a live context.
        if !unsafe { context.webExtension().hasBackgroundContent() } {
            s.failed_starts.remove(&entry.id);
            return None;
        }
        s.starting.insert(
            entry.id.clone(),
            Starting {
                entry: entry.clone(),
                context: context.clone(),
                since: Instant::now(),
                loaded: false,
                up,
            },
        );
        Some(context)
    })
    .flatten() else {
        return;
    };
    let (id, context) = (entry.id.clone(), ctx.clone());
    let done = RcBlock::new(move |error: *mut NSError| {
        // SAFETY: WebKit hands a valid error or nil, on the main thread.
        let failed = unsafe { error.as_ref() }.is_some_and(|e| e.code() == BACKGROUND_FAILED);
        if failed {
            start_again(|s| s.context == context);
        } else {
            starts(&id, &context, |s| s.loaded = true);
        }
    });
    // SAFETY: main thread, no state borrowed; WebKit copies the block.
    unsafe { ctx.loadBackgroundContentWithCompletionHandler(&done) };
    wake_after(STARTS_WITHIN);
}

/// Extension `ctx`'s background says that it runs (Trek's shim in it, before anything else).
pub(super) fn background_up(ctx: &WKWebExtensionContext) {
    // SAFETY: main thread, a live context.
    let id = unsafe { ctx.uniqueIdentifier() }.to_string();
    starts(&id, ctx, |s| s.up = true);
}

/// Note `what` of extension `id`'s start as `context`: once all is well, it has started.
fn starts(id: &str, context: &WKWebExtensionContext, what: impl FnOnce(&mut Starting)) {
    with(|s| {
        let Some(start) = s.starting.get_mut(id).filter(|s| *s.context == *context) else {
            return;
        };
        what(start);
        if start.loaded && start.up {
            s.starting.remove(id);
            s.failed_starts.remove(id);
        }
    });
}

/// Unload the extensions of `which` starts, and load them again (`START_TRIES` times at most).
fn start_again(which: impl Fn(&Starting) -> bool) {
    let failed = with(|s| {
        let State {
            starting,
            failed_starts,
            ..
        } = s;
        let failed: Vec<_> = starting
            .extract_if(|_, start| which(start))
            .map(|(id, start)| {
                let tries = failed_starts.entry(id).or_insert(0);
                *tries += 1;
                (start, *tries)
            })
            .collect();
        failed_starts.retain(|_, tries| *tries < START_TRIES);
        failed
    })
    .unwrap_or_default();
    for (start, tries) in failed {
        let again = tries < START_TRIES;
        tracing::info!(
            "browser extensions: {} didn't start (WebKit: {}, itself: {}){}",
            start.entry.id,
            start.loaded,
            start.up,
            if again { ": once more" } else { "" }
        );
        if again {
            unload_for(&start.entry.id, LETS_GO_AFTER);
            load_when_free(start.entry);
        }
    }
}

/// How long a background loaded again gets to run (its shim is the first thing in it), and how
/// often an extension is loaded for it.
const STARTS_WITHIN: Duration = Duration::from_secs(10);
const START_TRIES: u8 = 4;

/// How often WebKit hears again that the extensions are in use (`in_use`): well inside the days
/// it remembers a visit for.
const IN_USE_AGAIN: Duration = Duration::from_secs(24 * 60 * 60);

/// Tell WebKit the user uses extension `id` (they installed it and it's on). To WebKit's tracking
/// prevention an extension's address is a site like any other, and it deletes what a site keeps
/// when the user hasn't clicked in it for a while: a few seconds after Trek starts, and again as
/// they browse. For an extension that is its running background (a service worker), which stops
/// there without a word and doesn't start again: its popup waits forever, and its scripts in
/// pages get no answer. A site the user has used keeps its data, so an extension counts as one.
fn in_use(id: &str) {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some(url) = NSURL::URLWithString(&NSString::from_str(&bridge::origin(id))) else {
        return;
    };
    let done = RcBlock::new(|| {});
    // SAFETY: main thread; the store is live, the call is made only where WebKit has it, and it
    // copies the block.
    unsafe {
        let store = WKWebsiteDataStore::defaultDataStore(mtm);
        let call = objc2::sel!(_logUserInteraction:completionHandler:);
        if store.respondsToSelector(call) {
            let _: () = msg_send![&*store, _logUserInteraction: &*url, completionHandler: &*done];
        } else {
            tracing::warn!("browser extensions: WebKit can't be told {id} is in use");
        }
    }
}

/// `in_use` for every extension that runs, once a day (Trek can stay open for weeks).
fn all_in_use() {
    let due = with(|s| {
        if s.in_use.elapsed() < IN_USE_AGAIN {
            return vec![];
        }
        s.in_use = Instant::now();
        s.contexts.keys().cloned().collect()
    })
    .unwrap_or_default();
    for id in due {
        in_use(&id);
    }
}

/// Have WebKit's tracking prevention go through its sites now, as it does by itself (the shots
/// driver's `ext-tidy`): an extension's background must run on through it.
pub fn tidy() -> async_channel::Receiver<()> {
    let (tx, rx) = async_channel::bounded(1);
    let Some(mtm) = MainThreadMarker::new() else {
        return rx;
    };
    let done = RcBlock::new(move || {
        let _ = tx.try_send(());
    });
    // SAFETY: as in `in_use`.
    unsafe {
        let store = WKWebsiteDataStore::defaultDataStore(mtm);
        if store.respondsToSelector(objc2::sel!(_processStatisticsAndDataRecords:)) {
            let _: () = msg_send![&*store, _processStatisticsAndDataRecords: &*done];
        }
    }
    rx
}

/// The windows open on extension `id`'s own pages, each with its page.
fn own_pages(id: &str) -> Vec<(Retained<NSWindow>, Retained<WKWebView>)> {
    let base = bridge::origin(id);
    with(|s| s.pages.clone())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|window| {
            let page = window.contentView()?.downcast::<WKWebView>().ok()?;
            // SAFETY: main thread, a live view.
            let url = unsafe { page.URL() }?.absoluteString()?.to_string();
            bridge::is_own_page(&url, &base).then_some((window, page))
        })
        .collect()
}

/// The view WebKit runs extension `ctx`'s background in, while it runs.
fn background_view(ctx: &WKWebExtensionContext) -> Option<Retained<WKWebView>> {
    // SAFETY: main thread, a live context; asked only where WebKit has it.
    unsafe {
        ctx.respondsToSelector(objc2::sel!(_backgroundWebView))
            .then(|| msg_send![ctx, _backgroundWebView])
            .flatten()
    }
}

/// The web process extension `id` runs in (with when that started), when it runs in one of its
/// own: its background's, or while that sleeps the one its open pages are in.
fn own_process(id: &str, ctx: &WKWebExtensionContext) -> Option<(i32, i64)> {
    let page = background_view(ctx).or_else(|| Some(own_pages(id).pop()?.1))?;
    process_of(id, &page)
}

/// The web process `page` of extension `id` runs in, and when that started. Never one a page of
/// the Browser's runs in, or another extension (WebKit keeps them apart).
fn process_of(id: &str, page: &WKWebView) -> Option<(i32, i64)> {
    let pid_of = |view: &WKWebView| -> Option<i32> {
        // SAFETY: main thread, a live view; asked only where WebKit has it.
        unsafe {
            view.respondsToSelector(objc2::sel!(_webProcessIdentifier))
                .then(|| msg_send![view, _webProcessIdentifier])
        }
    };
    let pid = pid_of(page).filter(|pid| *pid > 1)?;
    let own = bridge::origin(id);
    let windows = with(|s| s.pages.clone())?;
    let pages = windows
        .iter()
        .filter_map(|w| w.contentView()?.downcast::<WKWebView>().ok())
        // SAFETY: main thread, a live view.
        .filter(|page| {
            unsafe { page.URL() }
                .and_then(|url| Some(url.absoluteString()?.to_string()))
                .is_none_or(|url| !bridge::is_own_page(&url, &own))
        });
    let (others, tabs) = with(|s| {
        let others = s.contexts.iter().filter(|(other, _)| *other != id);
        let tabs = s.windows.iter().filter(|w| !w.is_page());
        (
            others.map(|(_, c)| c.clone()).collect::<Vec<_>>(),
            tabs.flat_map(|w| w.ivars().tabs.borrow().clone())
                .collect::<Vec<_>>(),
        )
    })?;
    let shared = others
        .iter()
        .filter_map(|c| background_view(c))
        .chain(pages)
        .any(|view| pid_of(&view) == Some(pid))
        || tabs.iter().any(|t| pid_of(&t.ivars().view) == Some(pid));
    if shared {
        return None;
    }
    Some((pid, trek_core::procs::started_at(pid.try_into().ok()?)?))
}

/// Close extension `id`'s popup, if it's the one shown.
pub(super) fn close_popup(id: &str) {
    let shown = with(|s| {
        s.popup
            .as_ref()
            .is_some_and(|p| p.ext == id)
            .then(|| s.popup.take())
            .flatten()
    });
    if let Some(popup) = shown.flatten() {
        // SAFETY: main thread, no state borrowed, a live action.
        unsafe { popup.action.closePopup() };
    }
}

fn unload(id: &str) {
    with(|s| s.failed_starts.remove(id));
    unload_for(id, RELOAD_AFTER);
}

/// Unload extension `id`, which may load again `settle` after its web process has ended.
fn unload_for(id: &str, settle: Duration) {
    close_popup(id);
    // Nor is a click carried out, or a load still to come.
    let _click = with(|s| s.click.take_if(|c| c.ext == id));
    let Some((controller, ctx)) = with(|s| {
        s.loading.remove(id);
        s.starting.remove(id);
        // Loaded again, it's looked at afresh.
        s.awake.remove(id);
        s.reloads.retain(|e| e.id != id);
        Some((s.controller.clone(), s.contexts.remove(id)?))
    })
    .flatten() else {
        return;
    };
    let process = own_process(id, &ctx);
    // SAFETY: main thread, a live context.
    let asleep = process.is_none() && unsafe { ctx.webExtension().hasBackgroundContent() };
    tracing::info!("browser extensions: {id} unloaded (process {process:?})");
    // SAFETY: main thread, no state borrowed.
    let _ = unsafe { controller.unloadExtensionContext_error(&ctx) };
    // (Pages are let go of outside: what WebKit then says would find the state taken.)
    let _pages = with(|s| (s.probes.remove(id), s.devtools.remove(id)));
    with(|s| {
        s.unloading.retain(|u| u.ext != id);
        s.unloading.push(Unloading {
            ext: id.to_string(),
            process,
            since: Instant::now(),
            settle: if asleep { LETS_GO_AFTER } else { settle },
            asked: Rc::default(),
            framed: Rc::default(),
        });
    });
    // Its own pages' windows (its options, a setup page): nothing is left to run them.
    for (window, _) in own_pages(id) {
        window.close();
    }
    // What it asked the user is answered with no: there's no one to hear a yes.
    let asked = with(|s| {
        let its = s.prompts.iter().filter(|p| p.ext == id);
        its.map(|p| p.prompt.id).collect::<Vec<_>>()
    });
    for prompt in asked.unwrap_or_default() {
        answer(prompt, false);
    }
    channel::unloaded(id);
    clear_frames(id);
    wake_after(END_EVERY);
    changed();
}

/// How often `end_unloaded` looks again, how long an extension's pages get at least to be gone
/// from WebKit's books, and at most.
const END_EVERY: Duration = Duration::from_millis(500);
const END_AFTER: Duration = Duration::from_secs(1);
const END_AT_LAST: Duration = Duration::from_secs(8);

/// End the web process of each extension unloaded just now, once none of its frames is left in a
/// page. WebKit leaves the process for a while, and an extension loaded again meanwhile (turned
/// off and on, updated) has its background started in there, without `chrome`: it fails, and
/// isn't tried again before Trek restarts. Ended while a page of the extension is still open, or
/// in the moment it closes, WebKit starts another process for the page's sake at once, which has
/// no `chrome` either.
fn end_unloaded() {
    let (due, left) = with(|s| {
        let (due, wait): (Vec<_>, Vec<_>) =
            std::mem::take(&mut s.unloading).into_iter().partition(|u| {
                let since = u.since.elapsed();
                let clear = u.asked.get() == 0 && !u.framed.get();
                (clear && since >= END_AFTER) || since >= END_AT_LAST
            });
        let left: Vec<(String, bool)> = wait
            .iter()
            .map(|u| (u.ext.clone(), u.asked.get() == 0 && u.framed.get()))
            .collect();
        s.unloading = wait;
        for u in &due {
            s.free_at.insert(u.ext.clone(), Instant::now() + u.settle);
        }
        (due, left)
    })
    .unwrap_or_default();
    for u in &due {
        if let Some((pid, started)) = u.process
            && u32::try_from(pid)
                .ok()
                .and_then(trek_core::procs::started_at)
                == Some(started)
        {
            // SAFETY: a plain system call; WebKit's process for this extension alone
            // (`own_process`), and still that one.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
        wake_after(u.settle);
    }
    for (ext, framed) in &left {
        // It had some: look whether they're gone.
        if *framed {
            clear_frames(ext);
        }
    }
    if !left.is_empty() {
        wake_after(END_EVERY);
    }
}

/// Empty extension `id`'s frames in the Browser's pages (wherever they are: Bitwarden's are out
/// of a page script's reach), let go of the pages kept for going back, and note in its
/// `Unloading` whether there were any frames.
fn clear_frames(id: &str) {
    let Some((views, asked, framed)) = with(|s| {
        let u = s.unloading.iter().find(|u| u.ext == id)?;
        let views: Vec<_> = s
            .windows
            .iter()
            .filter(|w| !w.is_page())
            .flat_map(|w| w.ivars().tabs.borrow().clone())
            .map(|t| t.ivars().view.clone())
            .collect();
        Some((views, u.asked.clone(), u.framed.clone()))
    })
    .flatten() else {
        return;
    };
    framed.set(false);
    let id: Rc<str> = id.into();
    for view in views {
        // SAFETY: main thread, a live view; asked only where WebKit has it.
        unsafe {
            // A page the tab has left waits in its back and forward cache with the frame in it:
            // let go of too (going back loads it again).
            if view.respondsToSelector(objc2::sel!(_clearBackForwardCache)) {
                let _: () = msg_send![&*view, _clearBackForwardCache];
            }
            if !view.respondsToSelector(objc2::sel!(_frames:)) {
                continue;
            }
            // A page behind others may sleep, and answers once something runs in it.
            view.evaluateJavaScript_completionHandler(&NSString::from_str("0"), None);
            asked.set(asked.get() + 1);
            let (asked, framed, id, page) =
                (asked.clone(), framed.clone(), id.clone(), view.clone());
            let done = RcBlock::new(move |tree: *mut NSObject| {
                asked.set(asked.get().saturating_sub(1));
                if let Some(tree) = tree.as_ref()
                    && empty_frames(&page, tree, &id)
                {
                    framed.set(true);
                }
            });
            let _: () = msg_send![&*view, _frames: &*done];
        }
    }
}

/// Empty extension `id`'s frames under `node` (WebKit's `_WKFrameTreeNode`) of `page`: whether
/// there was one.
///
/// # Safety
/// On the main thread, with a live node of `page`'s.
unsafe fn empty_frames(page: &WKWebView, node: &NSObject, id: &str) -> bool {
    // SAFETY: the node's two properties, as WebKit declares them.
    let (info, children): (Retained<WKFrameInfo>, Retained<NSArray<NSObject>>) =
        unsafe { (msg_send![node, info], msg_send![node, childFrames]) };
    let mut found = false;
    for child in children.iter() {
        // SAFETY: as this call's.
        found |= unsafe { empty_frames(page, &child, id) };
    }
    // SAFETY: main thread, live objects.
    unsafe {
        let origin = info.securityOrigin();
        if !info.isMainFrame()
            && origin.protocol().to_string() == bridge::SCHEME
            && origin.host().to_string().eq_ignore_ascii_case(id)
        {
            found = true;
            // The one address a page whose policy names its frames lets any of them go to. It is
            // the page's own then, with nothing of the extension's in it.
            page.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
                &NSString::from_str("location.replace('about:blank')"),
                Some(&info),
                &WKContentWorld::defaultClientWorld(page.mtm()),
                None,
            );
        }
    }
    found
}

/// Have AppKit call `trekLoadWaiting` (`end_unloaded`, `clear_removed`, `load_waiting`,
/// `start_again`, `click_now`) in `time`.
fn wake_after(time: Duration) {
    let Some(delegate) = with(|s| s.delegate.clone()) else {
        return;
    };
    // SAFETY: main thread; the delegate answers `trekLoadWaiting` (below).
    let _: () = unsafe {
        msg_send![&*delegate, performSelector: objc2::sel!(trekLoadWaiting), withObject: std::ptr::null::<NSObject>(), afterDelay: time.as_secs_f64()]
    };
}

/// Loaded extension `id`'s context.
pub(super) fn context(id: &str) -> Option<Retained<WKWebExtensionContext>> {
    with(|s| s.contexts.get(id).cloned()).flatten()
}

/// The permissions extension `id` asked for itself: its manifest's (without what Trek added for
/// its channel) and those the user allowed when it asked later.
pub(super) fn own_permissions(id: &str) -> Vec<String> {
    let Some(entry) = registry::load(&extensions_dir())
        .into_iter()
        .find(|e| e.id == id)
    else {
        return vec![];
    };
    let manifest =
        std::fs::read_to_string(entry.folder_in(&extensions_dir()).join("manifest.json"))
            .ok()
            .and_then(|t| {
                serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()
            })
            .unwrap_or_default();
    super::bridge::own_permissions(&manifest, &entry.allowed)
}

/// Whether the user let extension `id` start native host `host`.
pub(super) fn host_allowed(id: &str, host: &str) -> bool {
    registry::load(&extensions_dir())
        .iter()
        .any(|e| e.id == id && e.allowed_hosts.iter().any(|h| h == host))
}

/// Ask the user whether extension `ctx` may start native host `host` (`line`, in words); `done`
/// hears the answer, and a yes is kept.
pub(super) fn ask_host(
    ctx: &WKWebExtensionContext,
    host: String,
    line: String,
    done: Box<dyn FnOnce(bool)>,
) {
    ask(
        ctx,
        vec![line],
        vec![],
        Reply::Host(host, std::cell::Cell::new(Some(done))),
    );
}

/// Something to tell the user (in the log: there's no window to toast here).
pub(super) fn say(text: String) {
    tracing::info!("browser extensions: {text}");
}

/// How often `stay_awake` looks. WebKit puts a background to sleep 30 seconds after its last event.
pub const STAY_AWAKE_EVERY: Duration = Duration::from_secs(20);
/// How often one of an extension's databases may be left open before its background stays awake.
const LEFT_OPEN: usize = 20;

/// Whether any extension runs.
pub fn any_loaded() -> bool {
    with(|s| !s.contexts.is_empty()) == Some(true)
}

/// Keep the background running of each extension that leaves files open as it wakes. (`files`:
/// what this process has open.)
///
/// WebKit never closes the database of an extension's registered content scripts, nor the one of
/// its dynamic blocking rules, once its background has gone to sleep: one that writes to them
/// as it starts leaves three files open each time it wakes, which can be every minute (measured on
/// macOS 27.3). Nothing outside WebKit can close them, and a background that never sleeps opens
/// each once. So one that wakes seldom sleeps as it always did, and one that has left
/// [`LEFT_OPEN`] behind stays up until it's unloaded (turned off, removed, updated). Loaded again,
/// it stays up from the first look on while what it left is still open. One that is still to show
/// that it started (`check_started`) is left alone: that asks for its background itself.
pub fn stay_awake(files: &[PathBuf]) {
    let contexts = with(|s| {
        let found = leaves_open(s.contexts.keys(), files);
        for id in found {
            if s.awake.insert(id.clone()) {
                tracing::info!(
                    "browser extensions: {id}: its background stays awake (WebKit leaves files open each time it wakes)"
                );
            }
        }
        (s.awake.iter())
            .filter(|id| !s.starting.contains_key(*id))
            .filter_map(|id| s.contexts.get(id).cloned())
            .collect::<Vec<_>>()
    });
    for ctx in contexts.unwrap_or_default() {
        let done = RcBlock::new(|_: *mut NSError| {});
        // SAFETY: main thread, no state borrowed; WebKit copies the block. A background that runs
        // already is only given its 30 seconds again.
        unsafe { ctx.loadBackgroundContentWithCompletionHandler(&done) };
    }
}

/// Which of the extensions `ids` have one of their databases open [`LEFT_OPEN`] times or more:
/// WebKit keeps each extension's in a folder named by its id.
fn leaves_open<'a>(ids: impl Iterator<Item = &'a String>, files: &[PathBuf]) -> Vec<String> {
    let mut open = BTreeMap::<(&Path, &std::ffi::OsStr), usize>::new();
    for file in files {
        if let (Some(folder), Some(name)) = (file.parent(), file.file_name()) {
            *open.entry((folder, name)).or_default() += 1;
        }
    }
    let left: BTreeSet<_> = (open.into_iter())
        .filter(|(_, n)| *n >= LEFT_OPEN)
        .filter_map(|((folder, _), _)| folder.file_name())
        .collect();
    ids.filter(|id| left.contains(std::ffi::OsStr::new(id.as_str())))
        .cloned()
        .collect()
}

/// How long WebKit takes to let go of an unloaded extension: one loaded again sooner (turned
/// off and on, installed again) finds its background's address still taken, and its background
/// never answers (measured: at once fails, four seconds works).
const RELOAD_AFTER: Duration = Duration::from_secs(2);

/// The same where Trek didn't find the web process to end (the background sleeps), and after a
/// start that failed all the same (`check_started`): WebKit ends a site's workers and their
/// process by itself ten seconds after the site's last page.
const LETS_GO_AFTER: Duration = Duration::from_secs(12);

/// `WKWebExtensionContextErrorBackgroundContentFailedToLoad`.
const BACKGROUND_FAILED: isize = 6;

/// Load `entry`, or wait until WebKit has let go of it when it was unloaded just now.
fn load_when_free(entry: registry::Installed) {
    // What an extension with its id left is cleared first (`change`), also where that failed.
    let dir = extensions_dir();
    if registry::clearing(&dir).iter().any(|e| *e == entry.id) {
        clear(&entry.id);
    }
    let now = with(|s| {
        let free = !s.unloading.iter().any(|u| u.ext == entry.id)
            && !s.clearing.iter().any(|c| c.ext == entry.id)
            && s.free_at
                .get(&entry.id)
                .is_none_or(|at| *at <= Instant::now());
        if !free {
            // `end_unloaded` has it looked at again.
            s.reloads.push(entry.clone());
        } else if s.free_at.contains_key(&entry.id) {
            s.failed_starts.entry(entry.id.clone()).or_insert(0);
        }
        free
    });
    if now != Some(false) {
        load(entry);
    }
}

/// Load the extensions waiting for WebKit (`load_when_free`) whose time has come.
fn load_waiting() {
    let due = with(|s| {
        let State {
            reloads,
            unloading,
            clearing,
            free_at,
            failed_starts,
            ..
        } = s;
        let (due, wait): (Vec<_>, Vec<_>) = std::mem::take(reloads).into_iter().partition(|e| {
            !unloading.iter().any(|u| u.ext == e.id)
                && !clearing.iter().any(|c| c.ext == e.id)
                && free_at.get(&e.id).is_none_or(|at| *at <= Instant::now())
        });
        *reloads = wait;
        for e in &due {
            failed_starts.entry(e.id.clone()).or_insert(0);
        }
        due
    })
    .unwrap_or_default();
    for entry in due {
        // Still on (it may have been turned off again meanwhile).
        let on = registry::load(&extensions_dir())
            .iter()
            .any(|e| e.id == entry.id && e.enabled);
        if on && with(|s| s.contexts.contains_key(&entry.id)) == Some(false) {
            load(entry);
        }
    }
}

/// Ask the store for newer versions of what Trek installed from it (when a day has passed, or
/// now: `force`), and put each in place; a summary of what came of it.
pub fn check_updates(force: bool) -> async_channel::Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let dir = extensions_dir();
    let mut state = updates::load(&dir);
    let now = updates::now();
    if !force && !updates::due(&state, now) {
        let _ = tx.try_send("Not due.".to_string());
        return rx;
    }
    state.checked = now;
    updates::save(&dir, &state);
    // Only what Trek installed from the Chrome Web Store (a file or folder of the user's is
    // theirs to update, whatever its id).
    let installed: Vec<(String, String, PathBuf)> = registry::load(&dir)
        .into_iter()
        .filter(|e| e.folder.is_none() && updates::from_store(&e.folder_in(&dir)))
        .filter_map(|e| {
            let folder = e.folder_in(&dir);
            let version = manifest::read(&folder).ok()?.version;
            Some((e.id, version, folder))
        })
        .collect();
    let incoming = dir.join(".incoming");
    trek_core::runtime().spawn(async move {
        let (ready, waiting) = updates::check(installed, incoming).await;
        channel::on_main(Box::new(move || {
            let dir = extensions_dir();
            let mut state = updates::load(&dir);
            state
                .waiting
                .retain(|w| !waiting.iter().any(|n| n.id == w.id));
            state
                .waiting
                .retain(|w| !ready.iter().any(|r| r.id == w.id));
            state.waiting.extend(waiting.clone());
            updates::save(&dir, &state);
            let mut said = vec![];
            for r in ready {
                match apply_update(&r) {
                    Ok(()) => said.push(format!("{} updated to {}", r.id, r.version)),
                    Err(e) => said.push(format!("{} not updated: {e}", r.id)),
                }
            }
            for w in &waiting {
                said.push(format!("{} {} waits: it asks for more", w.id, w.version));
            }
            let line = if said.is_empty() {
                "Everything is up to date.".to_string()
            } else {
                said.join("; ")
            };
            tracing::info!("browser extensions: updates: {line}");
            changed();
            let _ = tx.try_send(line);
        }));
    });
    rx
}

/// Put update `r` in place of the installed extension (what it stored stays: WebKit keeps that
/// under its id), and run it again if it was on.
fn apply_update(r: &updates::Ready) -> Result<(), String> {
    let dir = extensions_dir();
    let entry = registry::load(&dir)
        .into_iter()
        .find(|e| e.id == r.id)
        .ok_or("It was removed meanwhile.")?;
    unload(&r.id);
    registry::replace_dir(&r.folder, &dir.join(&r.id))?;
    if entry.enabled {
        load_when_free(entry);
    }
    Ok(())
}

/// What's installed, for the Extensions page.
pub fn list() -> Vec<Extension> {
    ensure();
    let dir = extensions_dir();
    registry::load(&dir)
        .into_iter()
        .map(|entry| {
            let m = manifest::read(&entry.folder_in(&dir)).unwrap_or_default();
            let (ctx, failed) = with(|s| {
                (
                    s.contexts.get(&entry.id).cloned(),
                    s.failed.get(&entry.id).cloned(),
                )
            })
            .unwrap_or_default();
            // It didn't load, or its background stopped (else an error is a page's or a
            // script's, and the rest of it runs).
            let mut broken = failed.is_some();
            let mut problems: Vec<Said> = failed.into_iter().collect();
            if let Some(ctx) = ctx {
                // SAFETY: main thread, a live context.
                for e in unsafe { ctx.errors() }.iter() {
                    // WKWebExtensionContextErrorBackgroundContentFailedToLoad.
                    if e.code() == 6 && e.domain().to_string().contains("WebExtensionContext") {
                        broken = true;
                    }
                    let e = Said::from(e.localizedDescription().to_string());
                    if !problems.contains(&e) {
                        problems.push(e);
                    }
                }
            }
            if let Some(w) = updates::load(&dir)
                .waiting
                .iter()
                .find(|w| w.id == entry.id)
            {
                let asks = (w.asks.iter().cloned())
                    .reduce(|all, more| all.and(", ", more))
                    .unwrap_or_default();
                problems.push(said!(
                    "browser-extension-update-waits",
                    version = &w.version,
                    asks = asks
                ));
            }
            // The extension can read other extensions' pages only with `scripting`, which it may
            // ask for up front or as an optional permission; either way the user's answer holds.
            let wants_scripting = m
                .permissions
                .iter()
                .chain(m.optional_permissions.iter())
                .any(|p| p == SCRIPTING);
            let allowed = may_script(&entry);
            Extension {
                name: if m.name.is_empty() {
                    entry.id.clone()
                } else {
                    m.name.clone()
                },
                enabled: entry.enabled,
                version: m.version.clone(),
                icon: m.icon.clone(),
                has_options: m.has_options,
                permissions: manifest::describe(&m),
                problems,
                broken,
                scripting_withheld: wants_scripting && !allowed,
                // The user let it read other extensions, and can take that back (not for a starter,
                // which has it from its store: `script_ok` is what the user themself set).
                scripting_revocable: entry.script_ok,
                id: entry.id,
            }
        })
        .collect()
}

/// Install the unpacked extension in `folder` as `id` (its files stay where they are), on.
pub fn add(folder: &std::path::Path, id: &str, allow_scripting: bool) -> Result<Extension, String> {
    if !ensure() {
        return Err(unsupported());
    }
    let dir = extensions_dir();
    let m = manifest::read(folder)?;
    unload(id);
    let own = folder.starts_with(&dir);
    let entry = registry::Installed {
        id: id.to_string(),
        folder: (!own).then(|| folder.to_path_buf()),
        enabled: true,
        // The user's answer on the Install card: whether it may read other extensions (`may_script`).
        script_ok: allow_scripting,
        ..Default::default()
    };
    registry::update(&dir, |all| {
        registry::put(all, entry.clone());
        // The card's answer is the one that holds: set it even over an earlier install's, and clear
        // a `scripting` yes from the ordinary permission question of before this answer was asked.
        if let Some(e) = all.iter_mut().find(|e| e.id == id) {
            e.script_ok = allow_scripting;
            e.allowed.retain(|p| p != SCRIPTING);
        }
    });
    let entry = registry::load(&dir)
        .into_iter()
        .find(|e| e.id == id)
        .unwrap_or(entry);
    with(|s| s.failed.remove(id));
    load_when_free(entry);
    Ok(Extension {
        id: id.to_string(),
        name: m.name,
        enabled: true,
        ..Default::default()
    })
}

pub fn unsupported() -> String {
    t!("browser-extensions-need-macos")
}

/// Let extension `id` read other extensions, or take that back (`allow`): set `script_ok` and load
/// it again, so WebKit grants or refuses `scripting` to match (`may_script`). From the Extensions
/// page's row.
fn set_scripting(id: &str, allow: bool) -> Result<(), String> {
    if !ensure() {
        return Err(unsupported());
    }
    let dir = extensions_dir();
    registry::update(&dir, |all| {
        if let Some(e) = all.iter_mut().find(|e| e.id == id) {
            e.script_ok = allow;
            e.allowed.retain(|p| p != SCRIPTING);
        }
    });
    let Some(entry) = registry::load(&dir).into_iter().find(|e| e.id == id) else {
        return Err(t!("browser-extension-gone"));
    };
    unload(id);
    with(|s| s.failed.remove(id));
    load_when_free(entry);
    changed();
    Ok(())
}

/// Let extension `id` read other extensions. From the Extensions page's withheld row.
pub fn permit_scripting(id: &str) -> Result<(), String> {
    set_scripting(id, true)
}

/// Take back extension `id`'s leave to read other extensions. From the Extensions page's row.
pub fn forbid_scripting(id: &str) -> Result<(), String> {
    set_scripting(id, false)
}

/// Turn extension `id` on or off (`Some`), or remove it (`None`): its files too, when Trek
/// unpacked them, and what it stored.
pub fn change(id: &str, enable: Option<bool>) -> Result<(), String> {
    if !ensure() {
        return Err(unsupported());
    }
    let dir = extensions_dir();
    let Some(entry) = registry::load(&dir).into_iter().find(|e| e.id == id) else {
        return Err(t!("browser-extension-gone"));
    };
    match enable {
        Some(on) => {
            registry::update(&dir, |all| {
                if let Some(e) = all.iter_mut().find(|e| e.id == id) {
                    e.enabled = on;
                }
            });
            unload(id);
            if on {
                load_when_free(registry::Installed {
                    enabled: true,
                    ..entry
                });
            }
        }
        None => {
            unload(id);
            registry::note_clearing(&dir, id, true);
            clear(id);
            registry::update(&dir, |all| all.retain(|e| e.id != id));
            let _ = std::fs::remove_dir_all(match entry.folder {
                Some(_) => running_copy(id),
                None => dir.join(id),
            });
            with(|s| s.failed.remove(id));
        }
    }
    changed();
    Ok(())
}

/// Drop extension `id`'s storage areas (`clear_removed` has the rest), then set `done`.
fn remove_data(id: &str, done: Rc<Cell<bool>>) {
    let (Some(controller), Some(mtm)) = (with(|s| s.controller.clone()), MainThreadMarker::new())
    else {
        return;
    };
    // SAFETY: main thread; WebKit copies the blocks, and hands them valid records there.
    unsafe {
        let types = WKWebExtensionController::allExtensionDataTypes(mtm);
        let (from, all, ext) = (controller.clone(), types.clone(), id.to_string());
        let found = RcBlock::new(move |records: NonNull<NSArray<WKWebExtensionDataRecord>>| {
            let its: Vec<_> = records
                .as_ref()
                .iter()
                .filter(|r| r.uniqueIdentifier().to_string() == ext)
                .collect();
            let done = done.clone();
            from.removeDataOfTypes_fromDataRecords_completionHandler(
                &all,
                &NSArray::from_retained_slice(&its),
                &RcBlock::new(move || done.set(true)),
            );
        });
        controller.fetchDataRecordsOfTypes_completionHandler(&types, &found);
    }
}

/// How long the page that clears a removed extension's data gets at most.
const CLEARS_WITHIN: Duration = Duration::from_secs(10);

/// What an extension's pages keep as any site's do (`localStorage`, IndexedDB, caches, files):
/// WebKit's list of sites' data leaves extensions out, so a page of Trek's at the extension's
/// address clears it, once the extension is gone. Its title says when it's done.
const CLEARS: &str = r#"<!doctype html><script type="module">
const all = async (names, drop) => { for (const name of await names()) await drop(name); };
const each = [
  () => { localStorage.clear(); },
  () => all(async () => (await indexedDB.databases()).map((d) => d.name), (name) => new Promise((done) => {
    const gone = indexedDB.deleteDatabase(name);
    gone.onsuccess = gone.onerror = done;
  })),
  () => all(() => caches.keys(), (name) => caches.delete(name)),
  () => all(() => navigator.serviceWorker.getRegistrations(), (worker) => worker.unregister()),
  async () => {
    const files = await navigator.storage.getDirectory();
    await all(async () => { const names = []; for await (const name of files.keys()) names.push(name); return names; },
      (name) => files.removeEntry(name, { recursive: true }));
  },
];
await Promise.allSettled(each.map(async (clear) => clear()));
document.title = 'cleared';
</script>"#;

/// Have what extension `id`'s pages kept cleared (`clear_removed`), before it loads again.
fn clear(id: &str) {
    with(|s| {
        if !s.clearing.iter().any(|c| c.ext == id) {
            s.clearing.push(Clearing {
                ext: id.to_string(),
                page: None,
                areas: Rc::default(),
            });
        }
    });
    wake_after(END_EVERY);
}

/// Clear what the pages of extensions taken out kept (`CLEARS`), each once its own process has
/// ended, and end the clearing page's process like an extension's: one installed again waits.
fn clear_removed() {
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let started: Vec<String> = with(|s| {
        let State {
            clearing,
            unloading,
            free_at,
            ..
        } = s;
        clearing
            .iter()
            .filter(|c| c.page.is_none() && !unloading.iter().any(|u| u.ext == c.ext))
            .filter(|c| free_at.get(&c.ext).is_none_or(|at| *at <= Instant::now()))
            .map(|c| c.ext.clone())
            .collect()
    })
    .unwrap_or_default();
    for ext in started {
        let areas = with(|s| {
            let its = s.clearing.iter().find(|c| c.ext == ext);
            its.map(|c| c.areas.clone())
        });
        if let Some(areas) = areas.flatten() {
            remove_data(&ext, areas);
        }
        // SAFETY: main thread; a scheme WebKit doesn't take itself, and a new view.
        let page = unsafe {
            let config = WKWebViewConfiguration::new(mtm);
            let blank: Retained<Blank> = msg_send![Blank::alloc(mtm), init];
            config.setURLSchemeHandler_forURLScheme(
                Some(ProtocolObject::from_ref(&*blank)),
                &NSString::from_str(bridge::SCHEME),
            );
            let page = WKWebView::initWithFrame_configuration(
                WKWebView::alloc(mtm),
                NSRect::ZERO,
                &config,
            );
            let url = NSURL::URLWithString(&NSString::from_str(&bridge::origin(&ext)));
            if let Some(url) = url {
                page.loadRequest(&NSURLRequest::requestWithURL(&url));
            }
            page
        };
        with(|s| {
            if let Some(c) = s.clearing.iter_mut().find(|c| c.ext == ext) {
                c.page = Some((page, Instant::now()));
            }
        });
    }
    let cleared = |page: &WKWebView| {
        // SAFETY: main thread, a live view.
        unsafe { page.title() }.is_some_and(|t| t.to_string() == "cleared")
    };
    let done: Vec<(String, Retained<WKWebView>, bool)> = with(|s| {
        let done = |c: &Clearing| {
            c.page.as_ref().is_some_and(|(page, since)| {
                (cleared(page) && c.areas.get()) || since.elapsed() >= CLEARS_WITHIN
            })
        };
        let (done, wait) = std::mem::take(&mut s.clearing)
            .into_iter()
            .partition::<Vec<_>, _>(done);
        s.clearing = wait;
        done.into_iter()
            .filter_map(|c| Some((c.ext, c.page?.0, c.areas.get())))
            .collect()
    })
    .unwrap_or_default();
    let dir = extensions_dir();
    for (ext, page, areas) in done {
        // Not done in time, it's tried again as Trek starts or it's turned on. Until then none
        // with its id runs: it may be another's, and would have what this one left.
        // (With the note still there, what it stores from now on would go the next time.)
        if !(cleared(&page) && areas && registry::note_clearing(&dir, &ext, false)) {
            tracing::warn!("browser extensions: {ext}: what it kept isn't cleared yet");
            with(|s| {
                let waiting = s.reloads.len();
                s.reloads.retain(|e| e.id != ext);
                if s.reloads.len() != waiting {
                    s.failed
                        .insert(ext.clone(), said!("browser-extension-not-cleared"));
                }
            });
            changed();
        }
        let process = process_of(&ext, &page);
        with(|s| {
            s.unloading.push(Unloading {
                ext,
                process,
                since: Instant::now(),
                settle: RELOAD_AFTER,
                asked: Rc::default(),
                framed: Rc::default(),
            })
        });
    }
    if with(|s| s.clearing.is_empty() && s.unloading.is_empty()) == Some(false) {
        wake_after(END_EVERY);
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class adds no ivars.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekWebExtensionBlank"]
    struct Blank;

    unsafe impl NSObjectProtocol for Blank {}

    /// Answers every address of an extension's with `CLEARS`, in `clear_removed`'s page alone.
    unsafe impl WKURLSchemeHandler for Blank {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _view: &WKWebView, task: &ProtocolObject<dyn WKURLSchemeTask>) {
            // SAFETY: main thread, a task just started, answered whole.
            unsafe {
                let Some(url) = task.request().URL() else {
                    return;
                };
                let response =
                    NSURLResponse::initWithURL_MIMEType_expectedContentLength_textEncodingName(
                        NSURLResponse::alloc(),
                        &url,
                        Some(&NSString::from_str("text/html")),
                        CLEARS.len() as isize,
                        Some(&NSString::from_str("utf-8")),
                    );
                task.didReceiveResponse(&response);
                task.didReceiveData(&NSData::with_bytes(CLEARS.as_bytes()));
                task.didFinish();
            }
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _view: &WKWebView, _task: &ProtocolObject<dyn WKURLSchemeTask>) {}
    }
);

/// Running extensions whose manifest names a DevTools page (id, name), in install order.
pub fn devtools_extensions() -> Vec<(String, String)> {
    let running: Vec<String> = with(|s| s.contexts.keys().cloned().collect()).unwrap_or_default();
    registry::load(&extensions_dir())
        .into_iter()
        .filter(|e| e.enabled && running.contains(&e.id))
        .filter_map(|e| {
            let folder = e.folder_in(&extensions_dir());
            let text = std::fs::read_to_string(folder.join("manifest.json")).ok()?;
            let json: serde_json::Value = serde_json::from_str(&text).ok()?;
            json["devtools_page"].as_str()?;
            // Trek's page for them is in a folder Trek unpacked (a folder of the user's isn't changed).
            folder.join(compat::DEVTOOLS_FILE).is_file().then_some(())?;
            let name = manifest::read(&folder).map(|m| m.name).unwrap_or_default();
            Some((e.id, name))
        })
        .collect()
}

/// Open extension `id`'s DevTools panels for the tab in front, in a window of their own.
pub fn open_devtools(id: &str) -> Result<(), String> {
    let ctx = context(id).ok_or("It isn't running.")?;
    // SAFETY: main thread, a live context.
    let url = unsafe {
        NSURL::URLWithString_relativeToURL(
            &NSString::from_str(compat::DEVTOOLS_FILE),
            Some(&ctx.baseURL()),
        )
    }
    .ok_or("No address for its panels.")?;
    let view = open_page(&ctx, &url).ok_or("No window for its panels.")?;
    with(|s| s.devtools.insert(id.to_string(), view));
    Ok(())
}

/// Run `js` in extension `id`'s DevTools window (the shots driver's `ext-devtools-eval`).
pub fn devtools_eval(id: &str, js: &str) -> async_channel::Receiver<Result<String, String>> {
    let Some(page) = with(|s| s.devtools.get(id).cloned()).flatten() else {
        let (tx, rx) = async_channel::bounded(1);
        let _ = tx.try_send(Err("Its DevTools panels aren't open.".to_string()));
        return rx;
    };
    eval_in(&page, js)
}

/// Show extension `id`'s options page, in a window of its own.
pub fn open_options(id: &str) {
    let Some(ctx) = with(|s| s.contexts.get(id).cloned()).flatten() else {
        return;
    };
    // SAFETY: main thread, a live context.
    if let Some(url) = unsafe { ctx.optionsPageURL() } {
        open_page_tab(&ctx, &url);
    }
}

/// `open_page`, with the page a tab to extensions, as in Chrome: `tabs.create` answers it,
/// `tabs.query` finds it again (1Password opened another setup page at each click), and it can be
/// brought forward and closed. Only its own extension hears of it: a page of one extension's is
/// nothing another may find, read or steer.
fn open_page_tab(ctx: &WKWebExtensionContext, url: &NSURL) -> Option<Retained<ExtTab>> {
    let mtm = MainThreadMarker::new()?;
    let view = open_page(ctx, url)?;
    // SAFETY: main thread, a live context.
    let owner = unsafe { ctx.uniqueIdentifier() }.to_string();
    let (window, tab) = with(|s| {
        let key = PAGE_KEYS + s.page_tabs;
        s.page_tabs += 1;
        let window = ExtWindow::new(mtm, key, Some(owner));
        let tab = ExtTab::new(mtm, key, view, &window);
        window.ivars().tabs.borrow_mut().push(tab.clone());
        window.ivars().active.set(Some(key));
        s.windows.push(window.clone());
        (window, tab)
    })?;
    // SAFETY: main thread, no state borrowed (each call may ask the delegate back).
    unsafe {
        ctx.didOpenWindow(ProtocolObject::from_ref(&*window));
        ctx.didOpenTab(ProtocolObject::from_ref(&*tab));
        ctx.didActivateTab_previousActiveTab(ProtocolObject::from_ref(&*tab), None);
    }
    Some(tab)
}

/// The window of an extension's page is closing: its page ends, and it hears its tab closed.
fn page_closed(closing: &NSWindow) {
    let Some((ctx, window, page)) = with(|s| {
        let page = s.pages.iter().position(|w| std::ptr::eq(&**w, closing));
        let window = s
            .windows
            .iter()
            .position(|w| w.is_page() && w.ns_window().is_some_and(|n| std::ptr::eq(&*n, closing)));
        let window = window.map(|i| s.windows.remove(i));
        let owner = window.as_ref().and_then(|w| w.ivars().owner.as_ref());
        (
            // None once it's unloaded: nobody is left to hear.
            owner.and_then(|id| s.contexts.get(id).cloned()),
            window,
            page.map(|i| s.pages.remove(i)),
        )
    }) else {
        return;
    };
    if let (Some(window), Some(ctx)) = (window, ctx) {
        let tab = window.ivars().tabs.borrow().first().cloned();
        // SAFETY: main thread, no state borrowed (each call may ask the delegate back).
        unsafe {
            if let Some(tab) = &tab {
                ctx.didCloseTab_windowIsClosing(ProtocolObject::from_ref(&**tab), true);
            }
            ctx.didCloseWindow(ProtocolObject::from_ref(&*window));
        }
    }
    closing.setContentView(None);
    if let Some(page) = page {
        // AppKit is still closing it: let go of once it's done.
        let _ = Retained::autorelease_ptr(page);
    }
}

/// Open extension page `url` (options, or one it opens as a tab) in a window of its own: such a
/// page needs its extension's own web view configuration, which a Browser tab hasn't.
pub(super) fn open_page(ctx: &WKWebExtensionContext, url: &NSURL) -> Option<Retained<WKWebView>> {
    let mtm = MainThreadMarker::new()?;
    // SAFETY: main thread; a new window and view, kept in the state while open.
    unsafe {
        let config = ctx.webViewConfiguration()?;
        let name = ctx
            .webExtension()
            .displayName()
            .map(|n| n.to_string())
            .unwrap_or_default();
        let rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(780., 620.));
        let window = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect,
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Resizable
                | NSWindowStyleMask::Miniaturizable,
            NSBackingStoreType::Buffered,
            false,
        );
        window.setReleasedWhenClosed(false);
        window.setTitle(&NSString::from_str(&name));
        let view = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config);
        view.loadRequest(&NSURLRequest::requestWithURL(url));
        window.setContentView(Some(&view));
        window.center();
        let delegate = with(|s| s.delegate.clone())?;
        window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        window.makeKeyAndOrderFront(None);
        with(|s| s.pages.push(window));
        Some(view)
    }
}

/// An extension's toolbar button.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    pub id: String,
    pub label: String,
    pub badge: String,
    pub icon: Option<PathBuf>,
    pub enabled: bool,
}

/// The toolbar buttons of the extensions that have one, for the tab in front.
pub fn actions() -> Vec<Action> {
    type Loaded = (String, Retained<WKWebExtensionContext>, Option<PathBuf>);
    let Some((contexts, tab)) = with(|s| {
        let mut contexts: Vec<Loaded> = s
            .contexts
            .iter()
            .map(|(k, v)| (k.clone(), v.clone(), s.icons.get(k).cloned().flatten()))
            .collect();
        // In the order they were installed.
        contexts.sort_by_key(|c| (s.rank.get(&c.0).copied().unwrap_or(usize::MAX), c.0.clone()));
        (contexts, focused_tab(s))
    }) else {
        return vec![];
    };
    contexts
        .into_iter()
        .filter_map(|(id, ctx, icon)| {
            let tab = tab.as_deref().map(|t| ProtocolObject::from_ref(t));
            // SAFETY: main thread, a live context.
            let action = unsafe { ctx.actionForTab(tab) }?;
            // SAFETY: main thread, a live action.
            unsafe {
                Some(Action {
                    label: action.label().to_string(),
                    badge: action.badgeText().to_string(),
                    enabled: action.isEnabled(),
                    icon,
                    id,
                })
            }
        })
        .collect()
}

fn focused_tab(s: &State) -> Option<Retained<ExtTab>> {
    let window = s
        .windows
        .iter()
        .find(|w| Some(w.ivars().key) == s.focused)?;
    window.active_tab()
}

/// Click extension `id`'s toolbar button: its popup shows under `anchor` (a rectangle in `view`,
/// from the top left), or the extension hears the click.
pub fn perform_action(id: &str, view: Retained<NSView>, anchor: NSRect) {
    let Some(ctx) = context(id) else {
        return;
    };
    // AppKit's views count up from the bottom unless flipped.
    let rect = if view.isFlipped() {
        anchor
    } else {
        let height = view.bounds().size.height;
        NSRect::new(
            NSPoint::new(
                anchor.origin.x,
                height - anchor.origin.y - anchor.size.height,
            ),
            anchor.size,
        )
    };
    // One click is enough while the extension starts.
    let waiting = with(|s| {
        s.anchor = Some((view, rect));
        let waiting = s.click.as_ref().is_some_and(|c| c.ext == id);
        if !waiting {
            let tab = focused_tab(s);
            s.click = Some(Click {
                ext: id.to_string(),
                context: ctx.clone(),
                site: tab.as_ref().and_then(|t| t.site()),
                tab,
                since: Instant::now(),
            });
        }
        waiting
    });
    if waiting != Some(false) {
        return;
    }
    // Once its background runs (at once when it does): a popup that opens while the background
    // is still starting finds nobody to talk to, and an extension whose popup asks it for
    // everything (Bitwarden) stays blank. One without a background, or whose background fails,
    // answers with an error, and its popup opens all the same; so it does where WebKit never
    // answers (`CLICK_WAITS`).
    let ext = id.to_string();
    let run = RcBlock::new(move |_: *mut NSError| click_now(|c| c.ext == ext));
    // SAFETY: main thread, no state borrowed; WebKit copies the block and calls it on this thread.
    unsafe { ctx.loadBackgroundContentWithCompletionHandler(&run) };
    wake_after(CLICK_WAITS);
}

/// How long a click on a toolbar button waits for the extension's background, at most.
const CLICK_WAITS: Duration = Duration::from_secs(5);

/// Carry out the click that waits (`perform_action`), if it's one `which` means.
fn click_now(which: impl Fn(&Click) -> bool) {
    let Some(click) = with(|s| s.click.take_if(|c| which(c))).flatten() else {
        return;
    };
    // The page went to another site meanwhile, which nobody clicked for.
    if click.tab.as_ref().and_then(|t| t.site()) != click.site {
        return;
    }
    let tab = click.tab.as_deref().map(|t| ProtocolObject::from_ref(t));
    // SAFETY: main thread, no state borrowed (the popup comes back through the delegate).
    unsafe { click.context.performActionForTab(tab) };
}

/// Show `action`'s popup under the button that asked for it (or the top right of the page).
fn present_popup(ctx: &WKWebExtensionContext, action: &WKWebExtensionAction) -> Result<(), String> {
    // SAFETY: main thread, a live action.
    let popover = unsafe { action.popupPopover() }.ok_or("The extension has no popup.")?;
    let anchor = with(|s| {
        s.anchor.take().or_else(|| {
            let view = focused_tab(s)?.ivars().view.clone();
            let bounds = view.bounds();
            let at = NSRect::new(
                NSPoint::new(
                    bounds.size.width - 40.,
                    if view.isFlipped() {
                        0.
                    } else {
                        bounds.size.height - 1.
                    },
                ),
                NSSize::new(24., 1.),
            );
            Some((Retained::into_super(view), at))
        })
    })
    .flatten();
    let (view, rect) = anchor.ok_or("There's no Browser to show it in.")?;
    let edge = if view.isFlipped() {
        NSRectEdge::MaxY
    } else {
        NSRectEdge::MinY
    };
    // In Trek's scheme, not the system's (Trek's theme may differ).
    {
        use objc2_app_kit::NSAppearanceCustomization as _;
        popover.setAppearance(Some(&view.effectiveAppearance()));
    }
    popover.showRelativeToRect_ofView_preferredEdge(rect, &view, edge);
    // SAFETY: main thread, a live action.
    let (ext, page) = unsafe { (ctx.uniqueIdentifier().to_string(), action.popupWebView()) };
    with(|s| {
        s.popup = Some(Popup {
            ext,
            action: action.retain(),
            page,
        })
    });
    Ok(())
}

/// Run `js` in the popup last shown (the shots driver's `ext-popup`): its answer, as text.
pub fn popup_eval(js: &str) -> async_channel::Receiver<Result<String, String>> {
    let Some(page) = with(|s| s.popup.as_ref()?.page.clone()).flatten() else {
        let (tx, rx) = async_channel::bounded(1);
        let _ = tx.try_send(Err("No popup has been shown.".to_string()));
        return rx;
    };
    eval_in(&page, js)
}

/// A page of extension `id`'s own, unseen, for the shots driver to ask its APIs from
/// (`ext-eval`): its options page, else its popup, else its manifest. Made once; whether it has
/// loaded.
pub fn probe(id: &str) -> Result<bool, String> {
    if let Some(view) = with(|s| s.probes.get(id).cloned()).flatten() {
        // SAFETY: main thread, a live view.
        return Ok(!unsafe { view.isLoading() });
    }
    let mtm = MainThreadMarker::new().ok_or("Not on the main thread.")?;
    let ctx = with(|s| s.contexts.get(id).cloned())
        .flatten()
        .ok_or_else(|| format!("{id} isn't running."))?;
    // SAFETY: main thread, a live context; a new view kept in the state.
    unsafe {
        let config = ctx
            .webViewConfiguration()
            .ok_or("It has no pages of its own.")?;
        let popup = registry::load(&extensions_dir())
            .into_iter()
            .find(|e| e.id == id)
            .and_then(|e| {
                std::fs::read_to_string(e.folder_in(&extensions_dir()).join("manifest.json")).ok()
            })
            .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
            .and_then(|m| {
                let action = if m["action"].is_object() {
                    &m["action"]
                } else {
                    &m["browser_action"]
                };
                action["default_popup"]
                    .as_str()
                    .map(|p| p.trim_start_matches('/').to_string())
            })
            .unwrap_or_else(|| "manifest.json".to_string());
        let url = ctx
            .optionsPageURL()
            .or_else(|| {
                NSURL::URLWithString_relativeToURL(
                    &NSString::from_str(&popup),
                    Some(&ctx.baseURL()),
                )
            })
            .unwrap_or_else(|| ctx.baseURL());
        let rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(400., 300.));
        let view = WKWebView::initWithFrame_configuration(WKWebView::alloc(mtm), rect, &config);
        view.loadRequest(&NSURLRequest::requestWithURL(&url));
        with(|s| s.probes.insert(id.to_string(), view));
    }
    Ok(false)
}

/// Run `js` in extension `id`'s unseen page (`probe`, loaded): its answer, as text.
pub fn probe_eval(id: &str, js: &str) -> async_channel::Receiver<Result<String, String>> {
    let Some(page) = with(|s| s.probes.get(id).cloned()).flatten() else {
        let (tx, rx) = async_channel::bounded(1);
        let _ = tx.try_send(Err("No page of it is open.".to_string()));
        return rx;
    };
    eval_in(&page, js)
}

fn eval_in(page: &WKWebView, js: &str) -> async_channel::Receiver<Result<String, String>> {
    let (tx, rx) = async_channel::bounded(1);
    let done = RcBlock::new(
        move |value: *mut objc2::runtime::AnyObject, error: *mut NSError| {
            // SAFETY: WebKit hands a valid value or nil, and an error or nil, on the main thread.
            let answer = match unsafe { (value.as_ref(), error.as_ref()) } {
                (_, Some(e)) => Err(e.localizedDescription().to_string()),
                (Some(v), None) => {
                    let text: Retained<NSString> = unsafe { msg_send![v, description] };
                    Ok(text.to_string())
                }
                (None, None) => Ok(String::new()),
            };
            let _ = tx.try_send(answer);
        },
    );
    // SAFETY: main thread, a live view; WebKit copies the block.
    unsafe { page.evaluateJavaScript_completionHandler(&NSString::from_str(js), Some(&done)) };
    rx
}

/// What an extension asks for, waiting for the user's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub id: u64,
    pub extension: String,
    pub name: String,
    /// What it asks for, in words.
    pub asks: Vec<Said>,
}

/// WebKit's handler for a permission prompt: let go of unanswered (Trek exiting), it allows
/// nothing (`none_allowed`).
type Answer<T> = Owed<dyn Fn(NonNull<NSSet<T>>, *mut NSDate)>;

fn none_allowed<T: objc2::Message>(done: &DynBlock<dyn Fn(NonNull<NSSet<T>>, *mut NSDate)>) {
    let none = NSSet::<T>::new();
    done.call((NonNull::from(&*none), std::ptr::null_mut()));
}

enum Reply {
    Permissions(
        Answer<WKWebExtensionPermission>,
        Retained<NSSet<WKWebExtensionPermission>>,
    ),
    Urls(Answer<NSURL>, Retained<NSSet<NSURL>>),
    Patterns(
        Answer<WKWebExtensionMatchPattern>,
        Retained<NSSet<WKWebExtensionMatchPattern>>,
    ),
    /// A native messaging host to start: its name, and who waits for the answer.
    Host(String, std::cell::Cell<Option<Box<dyn FnOnce(bool)>>>),
}

struct Pending {
    prompt: Prompt,
    ext: String,
    reply: Reply,
}

pub fn prompts() -> Vec<Prompt> {
    with(|s| s.prompts.iter().map(|p| p.prompt.clone()).collect()).unwrap_or_default()
}

/// Queue `reply` for the user: extension `ctx` asks for `permissions` and `hosts`.
fn ask(ctx: &WKWebExtensionContext, permissions: Vec<String>, hosts: Vec<String>, reply: Reply) {
    // SAFETY: main thread, a live context.
    let (ext, name) = unsafe {
        (
            ctx.uniqueIdentifier().to_string(),
            ctx.webExtension()
                .displayName()
                .map(|n| n.to_string())
                .unwrap_or_default(),
        )
    };
    let mut asks = if matches!(reply, Reply::Host(..)) {
        vec![]
    } else {
        manifest::describe(&manifest::Manifest {
            permissions: permissions.clone(),
            hosts,
            ..Default::default()
        })
    };
    if asks.is_empty() {
        asks = permissions.into_iter().map(Said::from).collect();
    }
    with(|s| {
        let id = s.next_prompt;
        s.next_prompt += 1;
        s.prompts.push(Pending {
            prompt: Prompt {
                id,
                extension: ext.clone(),
                name,
                asks,
            },
            ext,
            reply,
        });
    });
    changed();
}

/// Answer prompt `id`: everything it asked for (`allow`), or nothing. What's allowed is kept for
/// its next run.
pub fn answer(id: u64, allow: bool) {
    let Some(pending) = with(|s| {
        let at = s.prompts.iter().position(|p| p.prompt.id == id)?;
        Some(s.prompts.remove(at))
    })
    .flatten() else {
        return;
    };
    let Pending { ext, reply, .. } = pending;
    let mut allowed: Vec<String> = vec![];
    let mut sites: Vec<String> = vec![];
    match reply {
        Reply::Host(host, done) => {
            if let Some(done) = done.take() {
                // Kept first: what it starts may ask WebKit for this extension again.
                if allow {
                    registry::update(&extensions_dir(), |all| {
                        if let Some(e) = all.iter_mut().find(|e| e.id == ext)
                            && !e.allowed_hosts.contains(&host)
                        {
                            e.allowed_hosts.push(host.clone());
                        }
                    });
                }
                done(allow);
            }
        }
        Reply::Permissions(done, asked) => {
            let given = if allow { asked } else { NSSet::new() };
            // `scripting` is kept in `script_ok`, never in `allowed` (see `may_script`).
            allowed.extend(
                given
                    .iter()
                    .map(|p| p.to_string())
                    .filter(|p| p != SCRIPTING),
            );
            done.pay()
                .call((NonNull::from(&*given), std::ptr::null_mut()));
        }
        Reply::Urls(done, asked) => {
            let given = if allow { asked } else { NSSet::new() };
            for url in given.iter() {
                if let (Some(scheme), Some(host)) = (url.scheme(), url.host()) {
                    sites.push(format!("{scheme}://{host}/*"));
                }
            }
            done.pay()
                .call((NonNull::from(&*given), std::ptr::null_mut()));
        }
        Reply::Patterns(done, asked) => {
            let given = if allow { asked } else { NSSet::new() };
            // SAFETY: main thread, live patterns.
            sites.extend(given.iter().map(|m| unsafe { m.string() }.to_string()));
            done.pay()
                .call((NonNull::from(&*given), std::ptr::null_mut()));
        }
    }
    if !allowed.is_empty() || !sites.is_empty() {
        registry::update(&extensions_dir(), |all| {
            if let Some(e) = all.iter_mut().find(|e| e.id == ext) {
                for p in allowed {
                    if !e.allowed.contains(&p) {
                        e.allowed.push(p);
                    }
                }
                for site in sites {
                    if !e.allowed_sites.contains(&site) {
                        e.allowed_sites.push(site);
                    }
                }
            }
        });
    }
    // A yes to "all sites" isn't one to the other extensions' pages.
    if let Some(ctx) = context(&ext) {
        let installed = registry::load(&extensions_dir());
        let others = installed.iter().map(|e| e.id.as_str());
        keep_apart(&ctx, others.filter(|id| *id != ext));
    }
    changed();
}

/// Tell WebKit about Browser `key`'s tabs (`tabs`, the one in front `active`): new ones opened,
/// gone ones closed, a new one in front. `open_tab` opens an address in a new tab of it.
pub fn sync_tabs(
    key: u64,
    tabs: Vec<(u64, Retained<WKWebView>)>,
    active: u64,
    open_tab: Rc<dyn Fn(String)>,
) {
    if !ensure() {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Some((controller, window, new_window, focus)) = with(|s| {
        s.open_tab = Some(open_tab);
        let found = s.windows.iter().find(|w| w.ivars().key == key).cloned();
        let new_window = found.is_none();
        let window = found.unwrap_or_else(|| {
            let w = ExtWindow::new(mtm, key, None);
            s.windows.push(w.clone());
            w
        });
        let focus = s.focused.replace(key) != Some(key);
        (s.controller.clone(), window, new_window, focus)
    }) else {
        return;
    };
    let old: Vec<Retained<ExtTab>> = window.ivars().tabs.borrow().clone();
    let mut next = vec![];
    let mut opened = vec![];
    for (id, view) in tabs {
        match old
            .iter()
            .find(|t| t.ivars().id == id && t.ivars().view == view)
        {
            Some(t) => next.push(t.clone()),
            None => {
                let t = ExtTab::new(mtm, id, view, &window);
                opened.push(t.clone());
                next.push(t);
            }
        }
    }
    let closed: Vec<Retained<ExtTab>> = old
        .into_iter()
        .filter(|t| {
            !next
                .iter()
                .any(|n| Retained::as_ptr(n) == Retained::as_ptr(t))
        })
        .collect();
    *window.ivars().tabs.borrow_mut() = next;
    let was = window.ivars().active.replace(Some(active));
    let switched = was != Some(active);
    // The tab in front before, unless it just closed.
    let previous = was.filter(|_| switched).and_then(|p| window.tab(p));
    // SAFETY: main thread, no state borrowed (each call may ask the delegate back).
    unsafe {
        if new_window {
            controller.didOpenWindow(ProtocolObject::from_ref(&*window));
        }
        for t in &opened {
            controller.didOpenTab(ProtocolObject::from_ref(&**t));
        }
        for t in &closed {
            controller.didCloseTab_windowIsClosing(ProtocolObject::from_ref(&**t), false);
        }
        if switched && let Some(t) = window.tab(active) {
            controller.didActivateTab_previousActiveTab(
                ProtocolObject::from_ref(&*t),
                previous.as_deref().map(|p| ProtocolObject::from_ref(p)),
            );
        }
        if focus {
            controller.didFocusWindow(Some(ProtocolObject::from_ref(&*window)));
        }
    }
    // Hand each new tab to the `tabs.create` that asked for one; one asked for long ago gets none.
    let (late, waiting) = with(|s| {
        let (late, fresh): (Vec<_>, Vec<_>) = std::mem::take(&mut s.new_tabs)
            .into_iter()
            .partition(|(_, at)| at.elapsed() >= Duration::from_secs(10));
        s.new_tabs = fresh;
        let n = opened.len().min(s.new_tabs.len());
        let waiting: Vec<_> = s.new_tabs.drain(..n).map(|(done, _)| done).collect();
        (late, waiting)
    })
    .unwrap_or_default();
    for (done, _) in late {
        no_tab(&done.pay());
    }
    for (done, tab) in waiting.into_iter().zip(&opened) {
        let tab: &ProtocolObject<dyn WKWebExtensionTab> = ProtocolObject::from_ref(&**tab);
        done.pay().call((
            (tab as *const ProtocolObject<dyn WKWebExtensionTab>).cast_mut(),
            std::ptr::null_mut(),
        ));
    }
}

/// The Browser's tab `id` shows a new page: told now, while it loads.
pub fn page_came(id: u64) {
    let Some((controller, contexts, tabs)) = with(|s| {
        let tabs: Vec<Retained<ExtTab>> = s
            .windows
            .iter()
            .filter_map(|w| w.tab(id))
            .filter(|t| t.ivars().owner.is_none())
            .collect();
        (s.controller.clone(), s.contexts.clone(), tabs)
    }) else {
        return;
    };
    for t in tabs {
        t.ivars().came.set(true);
        tell_changes(&controller, &contexts, &t);
    }
}

/// Tell WebKit which tabs' address, title or loading changed since last asked (it tells the
/// extensions: `tabs.onUpdated`). Called as the Browser draws.
pub fn sync_tab_properties() {
    let Some((controller, contexts, tabs)) = with(|s| {
        let tabs: Vec<Retained<ExtTab>> = s
            .windows
            .iter()
            .flat_map(|w| w.ivars().tabs.borrow().clone())
            .collect();
        (s.controller.clone(), s.contexts.clone(), tabs)
    }) else {
        return;
    };
    for t in tabs {
        tell_changes(&controller, &contexts, &t);
    }
}

/// Tell WebKit what changed in tab `t` since last asked, if anything did.
fn tell_changes(
    controller: &WKWebExtensionController,
    contexts: &HashMap<String, Retained<WKWebExtensionContext>>,
    t: &ExtTab,
) {
    let changed = t.changed_properties();
    if changed.is_empty() {
        return;
    }
    let tab = ProtocolObject::from_ref(t);
    // SAFETY: main thread, no state borrowed.
    unsafe {
        match &t.ivars().owner {
            None => controller.didChangeTabProperties_forTab(changed, tab),
            Some(owner) => {
                if let Some(ctx) = contexts.get(owner) {
                    ctx.didChangeTabProperties_forTab(changed, tab);
                }
            }
        }
    }
}

fn error(text: &str) -> Retained<NSError> {
    let _ = text;
    NSError::new(1, &NSString::from_str("Trek"))
}

/// The keys of the windows that hold an extension's page, not a Browser panel's tabs (those are
/// the panels' own ids, which don't reach this far).
const PAGE_KEYS: u64 = 1 << 63;

/// Whether extension `ctx` may know of a window or tab of `owner`'s (`None`: the Browser's own,
/// which every extension may).
fn may_see(owner: &Option<String>, ctx: &WKWebExtensionContext) -> bool {
    // SAFETY: main thread, a live context.
    owner
        .as_ref()
        .is_none_or(|id| unsafe { ctx.uniqueIdentifier() }.to_string() == *id)
}

/// Answer `done` with an error unless `ok`: whether it was.
fn or_refuse(ok: bool, done: &DynBlock<dyn Fn(*mut NSError)>) -> bool {
    if !ok {
        done.call((Retained::as_ptr(&error("not its own page")).cast_mut(),));
    }
    ok
}

struct WindowIvars {
    key: u64,
    /// The extension whose page it holds (`open_page_tab`).
    owner: Option<String>,
    tabs: RefCell<Vec<Retained<ExtTab>>>,
    active: Cell<Option<u64>>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivars drop themselves.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekWebExtensionWindow"]
    #[ivars = WindowIvars]
    struct ExtWindow;

    unsafe impl NSObjectProtocol for ExtWindow {}

    unsafe impl WKWebExtensionWindow for ExtWindow {
        #[unsafe(method_id(tabsForWebExtensionContext:))]
        fn tabs_for(
            &self,
            context: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionTab>>> {
            let seen = may_see(&self.ivars().owner, context);
            let tabs: Vec<Retained<ProtocolObject<dyn WKWebExtensionTab>>> = self
                .ivars()
                .tabs
                .borrow()
                .iter()
                .filter(|_| seen)
                .map(|t| ProtocolObject::from_retained(t.clone()))
                .collect();
            NSArray::from_retained_slice(&tabs)
        }

        #[unsafe(method_id(activeTabForWebExtensionContext:))]
        fn active_tab_for(
            &self,
            context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionTab>>> {
            may_see(&self.ivars().owner, context)
                .then(|| self.active_tab())
                .flatten()
                .map(ProtocolObject::from_retained)
        }

        #[unsafe(method(windowTypeForWebExtensionContext:))]
        fn kind(&self, _context: &WKWebExtensionContext) -> WKWebExtensionWindowType {
            WKWebExtensionWindowType::Normal
        }

        #[unsafe(method(windowStateForWebExtensionContext:))]
        fn state(&self, _context: &WKWebExtensionContext) -> WKWebExtensionWindowState {
            WKWebExtensionWindowState::Normal
        }

        #[unsafe(method(isPrivateForWebExtensionContext:))]
        fn is_private(&self, _context: &WKWebExtensionContext) -> bool {
            false
        }

        #[unsafe(method(frameForWebExtensionContext:))]
        fn frame(&self, _context: &WKWebExtensionContext) -> NSRect {
            self.ns_window().map(|w| w.frame()).unwrap_or(NSRect::ZERO)
        }

        #[unsafe(method(focusForWebExtensionContext:completionHandler:))]
        fn focus(&self, context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if or_refuse(may_see(&self.ivars().owner, context), done) {
                self.show_page();
                done.call((std::ptr::null_mut(),));
            }
        }

        #[unsafe(method(closeForWebExtensionContext:completionHandler:))]
        fn close(&self, context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if or_refuse(may_see(&self.ivars().owner, context), done) {
                self.close_page(done);
            }
        }
    }
);

impl ExtWindow {
    fn new(mtm: MainThreadMarker, key: u64, owner: Option<String>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(WindowIvars {
            key,
            owner,
            tabs: RefCell::new(vec![]),
            active: Cell::new(None),
        });
        // SAFETY: NSObject's init.
        unsafe { msg_send![super(this), init] }
    }

    fn tab(&self, id: u64) -> Option<Retained<ExtTab>> {
        self.ivars()
            .tabs
            .borrow()
            .iter()
            .find(|t| t.ivars().id == id)
            .cloned()
    }

    fn active_tab(&self) -> Option<Retained<ExtTab>> {
        self.tab(self.ivars().active.get()?)
    }

    /// Whether it holds an extension's page (`open_page_tab`), not a Browser panel's tabs.
    fn is_page(&self) -> bool {
        self.ivars().key >= PAGE_KEYS
    }

    /// Bring the window of an extension's page to the front.
    fn show_page(&self) {
        if let Some(window) = self.ns_window().filter(|_| self.is_page()) {
            window.makeKeyAndOrderFront(None);
        }
    }

    /// Close the window of an extension's page; a Browser panel isn't an extension's to close.
    fn close_page(&self, done: &DynBlock<dyn Fn(*mut NSError)>) {
        match self.ns_window().filter(|_| self.is_page()) {
            Some(window) => {
                window.close();
                done.call((std::ptr::null_mut(),));
            }
            None => done.call((Retained::as_ptr(&error("not its own page")).cast_mut(),)),
        }
    }

    fn ns_window(&self) -> Option<Retained<NSWindow>> {
        self.ivars().tabs.borrow().first()?.ivars().view.window()
    }
}

struct TabIvars {
    id: u64,
    /// Its window's `owner`.
    owner: Option<String>,
    view: Retained<WKWebView>,
    window: Weak<ExtWindow>,
    /// The address, title and loading last told WebKit (`changed_properties`).
    last: RefCell<(String, String, bool)>,
    /// A new page came since (`page_came`), rather than an address the page gave itself.
    came: Cell<bool>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the ivars drop themselves.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekWebExtensionTab"]
    #[ivars = TabIvars]
    struct ExtTab;

    unsafe impl NSObjectProtocol for ExtTab {}

    unsafe impl WKWebExtensionTab for ExtTab {
        #[unsafe(method_id(windowForWebExtensionContext:))]
        fn window_for(
            &self,
            context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            self.ivars()
                .window
                .load()
                .filter(|w| may_see(&w.ivars().owner, context))
                .map(ProtocolObject::from_retained)
        }

        #[unsafe(method(indexInWindowForWebExtensionContext:))]
        fn index(&self, _context: &WKWebExtensionContext) -> usize {
            self.ivars()
                .window
                .load()
                .and_then(|w| {
                    w.ivars()
                        .tabs
                        .borrow()
                        .iter()
                        .position(|t| t.ivars().id == self.ivars().id)
                })
                .unwrap_or(0)
        }

        #[unsafe(method_id(webViewForWebExtensionContext:))]
        fn web_view(&self, context: &WKWebExtensionContext) -> Option<Retained<WKWebView>> {
            self.seen_by(context).cloned()
        }

        #[unsafe(method_id(titleForWebExtensionContext:))]
        fn title(&self, context: &WKWebExtensionContext) -> Option<Retained<NSString>> {
            // SAFETY: main thread, a live view.
            self.seen_by(context).and_then(|v| unsafe { v.title() })
        }

        #[unsafe(method_id(urlForWebExtensionContext:))]
        fn url(&self, context: &WKWebExtensionContext) -> Option<Retained<NSURL>> {
            self.seen_by(context).and_then(|v| shown_url(v))
        }

        #[unsafe(method(isLoadingCompleteForWebExtensionContext:))]
        fn loaded(&self, _context: &WKWebExtensionContext) -> bool {
            // SAFETY: main thread, a live view.
            !unsafe { self.ivars().view.isLoading() }
        }

        #[unsafe(method(isSelectedForWebExtensionContext:))]
        fn selected(&self, _context: &WKWebExtensionContext) -> bool {
            self.ivars()
                .window
                .load()
                .is_some_and(|w| w.ivars().active.get() == Some(self.ivars().id))
        }

        #[unsafe(method(activateForWebExtensionContext:completionHandler:))]
        fn activate(&self, context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if !or_refuse(self.seen_by(context).is_some(), done) {
                return;
            }
            match self.ivars().window.load().filter(|w| w.is_page()) {
                Some(window) => {
                    window.show_page();
                    done.call((std::ptr::null_mut(),));
                }
                None => done.call((Retained::as_ptr(&error("not its own page")).cast_mut(),)),
            }
        }

        #[unsafe(method(closeForWebExtensionContext:completionHandler:))]
        fn close(&self, context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if !or_refuse(self.seen_by(context).is_some(), done) {
                return;
            }
            match self.ivars().window.load() {
                Some(window) => window.close_page(done),
                None => done.call((Retained::as_ptr(&error("already closed")).cast_mut(),)),
            }
        }

        #[unsafe(method(loadURL:forWebExtensionContext:completionHandler:))]
        fn load_url(
            &self,
            url: &NSURL,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            let ok = self.seen_by(context).is_some() && may_open(url, context);
            if !or_refuse(ok, done) {
                return;
            }
            // SAFETY: main thread, a live view.
            unsafe {
                self.ivars()
                    .view
                    .loadRequest(&NSURLRequest::requestWithURL(url))
            };
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(reloadFromOrigin:forWebExtensionContext:completionHandler:))]
        fn reload(
            &self,
            from_origin: bool,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            if !or_refuse(self.seen_by(context).is_some(), done) {
                return;
            }
            // SAFETY: main thread, a live view.
            unsafe {
                if from_origin {
                    self.ivars().view.reloadFromOrigin();
                } else {
                    self.ivars().view.reload();
                }
            }
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(goBackForWebExtensionContext:completionHandler:))]
        fn back(&self, context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if !or_refuse(self.seen_by(context).is_some(), done) {
                return;
            }
            // SAFETY: main thread, a live view.
            unsafe { self.ivars().view.goBack() };
            done.call((std::ptr::null_mut(),));
        }

        #[unsafe(method(goForwardForWebExtensionContext:completionHandler:))]
        fn forward(&self, context: &WKWebExtensionContext, done: &DynBlock<dyn Fn(*mut NSError)>) {
            if !or_refuse(self.seen_by(context).is_some(), done) {
                return;
            }
            // SAFETY: main thread, a live view.
            unsafe { self.ivars().view.goForward() };
            done.call((std::ptr::null_mut(),));
        }
    }
);

impl ExtTab {
    fn new(
        mtm: MainThreadMarker,
        id: u64,
        view: Retained<WKWebView>,
        window: &Retained<ExtWindow>,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(TabIvars {
            id,
            owner: window.ivars().owner.clone(),
            view,
            window: Weak::from_retained(window),
            last: RefCell::default(),
            came: Cell::default(),
        });
        // SAFETY: NSObject's init.
        let this: Retained<Self> = unsafe { msg_send![super(this), init] };
        this.changed_properties();
        this
    }

    /// The site it shows (scheme, host and port).
    fn site(&self) -> Option<String> {
        bridge::site_of(&shown(&self.ivars().view)?)
    }

    /// Its view, for an extension that may know of it.
    fn seen_by(&self, ctx: &WKWebExtensionContext) -> Option<&Retained<WKWebView>> {
        may_see(&self.ivars().owner, ctx).then_some(&self.ivars().view)
    }

    /// What changed in the view since last asked: its address (of the page it shows), title,
    /// loading.
    fn changed_properties(&self) -> WKWebExtensionTabChangedProperties {
        let view = &self.ivars().view;
        // SAFETY: main thread, a live view.
        let now = unsafe {
            (
                shown(view).unwrap_or_default(),
                view.title().map(|t| t.to_string()).unwrap_or_default(),
                view.isLoading(),
            )
        };
        let last = self.ivars().last.replace(now.clone());
        let mut changed = WKWebExtensionTabChangedProperties::empty();
        if last.0 != now.0 {
            changed |= WKWebExtensionTabChangedProperties::URL;
        }
        if last.1 != now.1 {
            changed |= WKWebExtensionTabChangedProperties::Title;
        }
        // A new page's address comes with its load, as in Chrome.
        let came = self.ivars().came.take();
        if last.2 != now.2 || (came && last.0 != now.0) {
            changed |= WKWebExtensionTabChangedProperties::Loading;
        }
        changed
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and the class adds no ivars.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "TrekWebExtensionDelegate"]
    struct Delegate;

    impl Delegate {
        /// AppKit's timer for `end_unloaded`, `clear_removed`, `load_when_free`, `check_started` and
        /// `perform_action`.
        #[unsafe(method(trekLoadWaiting))]
        fn load_waiting_now(&self) {
            end_unloaded();
            clear_removed();
            load_waiting();
            start_again(|s| s.since.elapsed() >= STARTS_WITHIN);
            click_now(|c| c.since.elapsed() >= CLICK_WAITS);
        }
    }

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl NSWindowDelegate for Delegate {
        #[unsafe(method(windowWillClose:))]
        fn will_close(&self, note: &NSNotification) {
            if let Some(window) = note.object().and_then(|o| o.downcast::<NSWindow>().ok()) {
                page_closed(&window);
            }
        }
    }

    unsafe impl WKWebExtensionControllerDelegate for Delegate {
        #[unsafe(method_id(webExtensionController:openWindowsForExtensionContext:))]
        fn open_windows(
            &self,
            _controller: &WKWebExtensionController,
            context: &WKWebExtensionContext,
        ) -> Retained<NSArray<ProtocolObject<dyn WKWebExtensionWindow>>> {
            let windows: Vec<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> = with(|s| {
                // The focused one first: extensions take the first as the current window.
                let mut all = s.windows.clone();
                all.retain(|w| may_see(&w.ivars().owner, context));
                all.sort_by_key(|w| Some(w.ivars().key) != s.focused);
                all.into_iter().map(ProtocolObject::from_retained).collect()
            })
            .unwrap_or_default();
            NSArray::from_retained_slice(&windows)
        }

        #[unsafe(method_id(webExtensionController:focusedWindowForExtensionContext:))]
        fn focused_window(
            &self,
            _controller: &WKWebExtensionController,
            _context: &WKWebExtensionContext,
        ) -> Option<Retained<ProtocolObject<dyn WKWebExtensionWindow>>> {
            with(|s| {
                s.windows
                    .iter()
                    .find(|w| Some(w.ivars().key) == s.focused)
                    .cloned()
            })
            .flatten()
            .map(ProtocolObject::from_retained)
        }

        #[unsafe(method(webExtensionController:openNewTabUsingConfiguration:forExtensionContext:completionHandler:))]
        fn open_new_tab(
            &self,
            controller: &WKWebExtensionController,
            configuration: &WKWebExtensionTabConfiguration,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut ProtocolObject<dyn WKWebExtensionTab>, *mut NSError)>,
        ) {
            // SAFETY: main thread, a live configuration.
            let url = unsafe { configuration.url() };
            if url.as_deref().is_some_and(|url| !may_open(url, context)) {
                let e = error("not a page it may open");
                done.call((std::ptr::null_mut(), Retained::as_ptr(&e).cast_mut()));
                return;
            }
            // An extension's own page isn't one of the Browser's tabs (nor when it can't open).
            // SAFETY: main thread, a live controller.
            let own = url.as_deref().is_some_and(|url| {
                unsafe { controller.extensionContextForURL(url) }.is_some()
            });
            let page = open_url(controller, url.as_deref());
            let tab = url.is_some() && !own && with(|s| s.open_tab.is_some()).unwrap_or(false);
            if let Some(page) = page {
                let page: &ProtocolObject<dyn WKWebExtensionTab> = ProtocolObject::from_ref(&*page);
                done.call((
                    (page as *const ProtocolObject<dyn WKWebExtensionTab>).cast_mut(),
                    std::ptr::null_mut(),
                ));
            } else if tab {
                // The tab, once the Browser has made it (`sync_tabs`): an extension that opens a
                // sign-in page waits for that tab's updates by its id.
                let done = Owed::new(done.copy(), no_tab);
                with(|s| s.new_tabs.push((done, Instant::now())));
            } else {
                done.call((std::ptr::null_mut(), std::ptr::null_mut()));
            }
        }

        #[unsafe(method(webExtensionController:openNewWindowUsingConfiguration:forExtensionContext:completionHandler:))]
        fn open_new_window(
            &self,
            controller: &WKWebExtensionController,
            configuration: &WKWebExtensionWindowConfiguration,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut ProtocolObject<dyn WKWebExtensionWindow>, *mut NSError)>,
        ) {
            // Trek has one Browser per window: a window's pages open as its tabs. The extension's
            // own page has a window, which is its answer.
            let mut window = None;
            // SAFETY: main thread, a live configuration.
            for url in unsafe { configuration.tabURLs() }.iter() {
                if !may_open(&url, context) {
                    continue;
                }
                let page = open_url(controller, Some(&url));
                window = window.or_else(|| page?.ivars().window.load());
            }
            let window = window.map(|w| ProtocolObject::from_retained(w));
            let window: Option<&ProtocolObject<dyn WKWebExtensionWindow>> = window.as_deref();
            done.call((
                window.map_or(std::ptr::null_mut(), |w| std::ptr::from_ref(w).cast_mut()),
                std::ptr::null_mut(),
            ));
        }

        #[unsafe(method(webExtensionController:openOptionsPageForExtensionContext:completionHandler:))]
        fn open_options_page(
            &self,
            _controller: &WKWebExtensionController,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            // SAFETY: main thread, a live context.
            match unsafe { context.optionsPageURL() } {
                Some(url) => {
                    open_page_tab(context, &url);
                    done.call((std::ptr::null_mut(),));
                }
                None => done.call((Retained::as_ptr(&error("no options page")).cast_mut(),)),
            }
        }

        #[unsafe(method(webExtensionController:promptForPermissions:inTab:forExtensionContext:completionHandler:))]
        fn prompt_permissions(
            &self,
            _controller: &WKWebExtensionController,
            permissions: &NSSet<WKWebExtensionPermission>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionPermission>>, *mut NSDate)>,
        ) {
            // `scripting` lets it read other extensions' pages, so the ordinary question isn't the
            // way to it: an extension that isn't allowed is refused that one here (the Extensions
            // page's row is where it's allowed), whether it asked up front or as an optional
            // permission. Nothing else in the request is held up.
            // SAFETY: main thread, a live context.
            let id = unsafe { context.uniqueIdentifier() }.to_string();
            let kept: Vec<Retained<WKWebExtensionPermission>> = permissions
                .to_vec()
                .into_iter()
                .filter(|p| &*p.to_string() != SCRIPTING || may_script_id(&id))
                .collect();
            if kept.is_empty() {
                none_allowed(done);
                return;
            }
            let kept = NSSet::from_retained_slice(&kept);
            let asked: Vec<String> = kept.iter().map(|p| p.to_string()).collect();
            ask(
                context,
                asked,
                vec![],
                Reply::Permissions(Owed::new(done.copy(), none_allowed), kept),
            );
        }

        #[unsafe(method(webExtensionController:promptForPermissionToAccessURLs:inTab:forExtensionContext:completionHandler:))]
        fn prompt_urls(
            &self,
            _controller: &WKWebExtensionController,
            urls: &NSSet<NSURL>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(NonNull<NSSet<NSURL>>, *mut NSDate)>,
        ) {
            // Another extension's pages aren't the user's to give (`keep_apart`).
            if urls.iter().any(|u| of_an_extension(u.scheme())) {
                none_allowed(done);
                return;
            }
            let hosts: Vec<String> = urls
                .iter()
                .filter_map(|u| Some(format!("{}://{}/*", u.scheme()?, u.host()?)))
                .collect();
            ask(
                context,
                vec![],
                hosts,
                Reply::Urls(
                    Owed::new(done.copy(), none_allowed),
                    NSSet::from_retained_slice(&urls.to_vec()),
                ),
            );
        }

        #[unsafe(method(webExtensionController:promptForPermissionMatchPatterns:inTab:forExtensionContext:completionHandler:))]
        fn prompt_patterns(
            &self,
            _controller: &WKWebExtensionController,
            patterns: &NSSet<WKWebExtensionMatchPattern>,
            _tab: Option<&ProtocolObject<dyn WKWebExtensionTab>>,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(NonNull<NSSet<WKWebExtensionMatchPattern>>, *mut NSDate)>,
        ) {
            // SAFETY: main thread, live patterns.
            if patterns.iter().any(|m| of_an_extension(unsafe { m.scheme() })) {
                none_allowed(done);
                return;
            }
            // SAFETY: main thread, live patterns.
            let hosts: Vec<String> = patterns
                .iter()
                .map(|m| unsafe { m.string() }.to_string())
                .collect();
            ask(
                context,
                vec![],
                hosts,
                Reply::Patterns(
                    Owed::new(done.copy(), none_allowed),
                    NSSet::from_retained_slice(&patterns.to_vec()),
                ),
            );
        }

        #[unsafe(method(webExtensionController:didUpdateAction:forExtensionContext:))]
        fn did_update_action(
            &self,
            _controller: &WKWebExtensionController,
            _action: &WKWebExtensionAction,
            _context: &WKWebExtensionContext,
        ) {
            changed();
        }

        #[unsafe(method(webExtensionController:sendMessage:toApplicationWithIdentifier:forExtensionContext:replyHandler:))]
        fn send_native_message(
            &self,
            _controller: &WKWebExtensionController,
            message: &objc2::runtime::AnyObject,
            application: Option<&NSString>,
            context: &WKWebExtensionContext,
            reply: &DynBlock<dyn Fn(*mut objc2::runtime::AnyObject, *mut NSError)>,
        ) {
            channel::send(context, message, application, reply);
        }

        #[unsafe(method(webExtensionController:connectUsingMessagePort:forExtensionContext:completionHandler:))]
        fn connect_native(
            &self,
            _controller: &WKWebExtensionController,
            port: &WKWebExtensionMessagePort,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            channel::connect(context, port, done);
        }

        #[unsafe(method(webExtensionController:presentPopupForAction:forExtensionContext:completionHandler:))]
        fn present_popup_for(
            &self,
            _controller: &WKWebExtensionController,
            action: &WKWebExtensionAction,
            context: &WKWebExtensionContext,
            done: &DynBlock<dyn Fn(*mut NSError)>,
        ) {
            match present_popup(context, action) {
                Ok(()) => done.call((std::ptr::null_mut(),)),
                Err(e) => {
                    tracing::warn!("browser extensions: no popup: {e}");
                    done.call((Retained::as_ptr(&error(&e)).cast_mut(),));
                }
            }
        }
    }
);

/// Whether an address or pattern with `scheme` is an extension's.
fn of_an_extension(scheme: Option<Retained<NSString>>) -> bool {
    scheme.is_some_and(|s| bridge::of_an_extension(&s.to_string()))
}

/// Whether extension `ctx` may send a tab to `url` (`bridge::may_open`).
fn may_open(url: &NSURL, ctx: &WKWebExtensionContext) -> bool {
    // SAFETY: main thread, a live context.
    let id = unsafe { ctx.uniqueIdentifier() }.to_string();
    let ok = url
        .absoluteString()
        .is_some_and(|url| bridge::may_open(&url.to_string(), &id));
    if !ok {
        tracing::info!("browser extensions: {id} was kept from an address that isn't its to open");
    }
    ok
}

/// Open `url` for an extension (one `may_open` allows): its own page in a window of its own (its tab), any other in a
/// Browser tab (which `sync_tabs` makes later).
fn open_url(
    controller: &WKWebExtensionController,
    url: Option<&NSURL>,
) -> Option<Retained<ExtTab>> {
    let url = url?;
    // SAFETY: main thread, a live controller.
    if let Some(ctx) = unsafe { controller.extensionContextForURL(url) } {
        return open_page_tab(&ctx, url);
    }
    let address = url.absoluteString()?.to_string();
    if let Some(open) = with(|s| s.open_tab.clone()).flatten() {
        open(address);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One database open over and over is what WebKit leaves behind; one open once is in use.
    #[test]
    fn an_extension_that_leaves_its_databases_open_is_found() {
        let at = |id: &str, name: &str| {
            PathBuf::from(format!(
                "/Users/me/Library/WebKit/app/WebExtensions/x/{id}/{name}"
            ))
        };
        let ids = ["blocker".to_string(), "notes".to_string()];
        let mut files = vec![at("notes", "LocalStorage.db"), PathBuf::from("/dev/null")];
        files.extend((1..LEFT_OPEN).map(|_| at("blocker", "RegisteredContentScripts.db")));
        assert!(leaves_open(ids.iter(), &files).is_empty(), "not yet");
        files.push(at("blocker", "RegisteredContentScripts.db"));
        assert_eq!(leaves_open(ids.iter(), &files), ["blocker"]);
        // Many files of one's, each open once, aren't left behind.
        files.extend((0..50).map(|n| at("notes", &format!("{n}.db"))));
        assert_eq!(leaves_open(ids.iter(), &files), ["blocker"]);
    }

    /// `ws` and `wss` were once registered with WebKit as schemes for extensions' match patterns.
    /// WebKit takes a scheme registered that way for an extension's own and holds no page's
    /// Content-Security-Policy to it, anywhere in the app: a page an agent wrote, served with
    /// `connect-src` naming a handful of hosts, opened a WebSocket to any host as soon as the
    /// Browser tool had been used once. Only Chrome's scheme for extensions may be registered
    /// (nothing but an installed extension answers there), and nothing else ever again.
    #[test]
    fn only_chromes_extension_scheme_is_registered_as_an_extensions_own() {
        let call = ["::registerCustomURL", "Scheme("].concat();
        let after: Vec<&str> = include_str!("webkit.rs").split(&call).skip(1).collect();
        assert_eq!(
            after.len(),
            1,
            "a scheme registered for match patterns escapes every page's policy"
        );
        assert!(
            after[0]
                .trim_start()
                .starts_with("&NSString::from_str(bridge::SCHEME)")
        );
        assert_eq!(super::bridge::SCHEME, "chrome-extension");
    }

    /// A hand-installed copy keeps its own folder, so it's never read as a starter from a store,
    /// even when it claims a starter's id (the store mark would have to be in the app's own
    /// extensions folder, where only Trek writes). `script_ok` is what the user set themself.
    #[test]
    fn a_folder_install_is_not_a_starter_from_a_store() {
        use super::registry::Installed;
        let starter = super::catalog::STARTERS[0].id;
        let hand = Installed {
            id: starter.to_string(),
            folder: Some(std::path::PathBuf::from("/somewhere/of/the/users")),
            script_ok: false,
            ..Default::default()
        };
        assert!(!super::may_script(&hand), "a folder install must ask first");
        let allowed = Installed {
            script_ok: true,
            ..hand
        };
        assert!(
            super::may_script(&allowed),
            "the user's own yes still holds"
        );
    }
}
