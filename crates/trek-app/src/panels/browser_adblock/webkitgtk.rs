//! WebKit's side on Linux: WebKitGTK's store of compiled content filters
//! (`WebKitUserContentFilterStore`, since 2.24) in Trek's data folder. It reads the same rules as
//! the Mac's `WKContentRuleListStore` (the parent's `webkit`), and this gives the same calls:
//! lists found in it by identifier or compiled into it, and put on views.
//!
//! The `webkit2gtk` crate leaves the store and its filters out, so the few calls Trek makes are
//! here, each answer handed to a Rust closure (`Then`). GTK's main thread only.

use super::{LIST_PREFIX, Rules, build};
use gtk::gio::ffi as gio;
use gtk::glib;
use gtk::glib::gobject_ffi::GObject;
use gtk::glib::translate::{ToGlibPtr as _, from_glib_full};
use std::cell::{OnceCell, RefCell};
use std::ffi::CString;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::{Duration, Instant};
use trek_i18n::t;
use webkit2gtk::WebViewExt as _;
use webkit2gtk::ffi;

/// A compiled list, held by reference count.
#[derive(Debug)]
pub struct List(NonNull<ffi::WebKitUserContentFilter>);

impl Clone for List {
    fn clone(&self) -> Self {
        // SAFETY: a live filter; the reference made is this clone's, given back in `drop`.
        unsafe { ffi::webkit_user_content_filter_ref(self.0.as_ptr()) };
        List(self.0)
    }
}

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: the one reference this holds.
        unsafe { ffi::webkit_user_content_filter_unref(self.0.as_ptr()) };
    }
}

/// Whether `a` and `b` are the same compiled list.
pub fn same(a: &List, b: &List) -> bool {
    a.0 == b.0
}

pub struct Loaded {
    pub lists: Vec<List>,
    /// How many had to be compiled (the rest were in the store).
    pub compiled: usize,
    pub took: Duration,
}

/// What a call's answer is handed to.
type Then<T> = Box<dyn FnOnce(T)>;

/// `then` as a call's `user_data`; its callback takes it back, once (`taken`).
fn given<T>(then: Then<T>) -> glib::ffi::gpointer {
    Box::into_raw(Box::new(then)).cast()
}

/// # Safety
/// `data` is what `given` made for a callback of the same `T`, which runs once.
unsafe fn taken<T>(data: glib::ffi::gpointer) -> Then<T> {
    // SAFETY: the caller's.
    *unsafe { Box::from_raw(data.cast::<Then<T>>()) }
}

/// A `_finish` call's filter, or why there's none.
///
/// # Safety
/// Both are the call's own: a filter (its reference is taken) or null, and an error or null.
unsafe fn answer(
    filter: *mut ffi::WebKitUserContentFilter,
    error: *mut glib::ffi::GError,
) -> Result<List, String> {
    let error = (!error.is_null())
        // SAFETY: the caller's; the error is taken.
        .then(|| unsafe { from_glib_full::<_, glib::Error>(error) }.to_string());
    NonNull::new(filter)
        .map(List)
        .ok_or_else(|| error.unwrap_or_else(|| t!("browser-adblock-not-compiled")))
}

unsafe extern "C" fn on_load(
    store: *mut GObject,
    result: *mut gio::GAsyncResult,
    data: glib::ffi::gpointer,
) {
    let mut error = std::ptr::null_mut();
    // SAFETY: WebKit hands the store and its result back, with the data given to `load`.
    unsafe {
        let filter =
            ffi::webkit_user_content_filter_store_load_finish(store.cast(), result, &mut error);
        taken::<Result<List, String>>(data)(answer(filter, error));
    }
}

unsafe extern "C" fn on_save(
    store: *mut GObject,
    result: *mut gio::GAsyncResult,
    data: glib::ffi::gpointer,
) {
    let mut error = std::ptr::null_mut();
    // SAFETY: as `on_load`, for `save`.
    unsafe {
        let filter =
            ffi::webkit_user_content_filter_store_save_finish(store.cast(), result, &mut error);
        taken::<Result<List, String>>(data)(answer(filter, error));
    }
}

unsafe extern "C" fn on_identifiers(
    store: *mut GObject,
    result: *mut gio::GAsyncResult,
    data: glib::ffi::gpointer,
) {
    // SAFETY: as `on_load`, for `identifiers`; the array and its strings are the caller's to free.
    unsafe {
        let ids =
            ffi::webkit_user_content_filter_store_fetch_identifiers_finish(store.cast(), result);
        let ids: Vec<String> = if ids.is_null() {
            vec![]
        } else {
            glib::collections::StrV::from_glib_full(ids)
                .iter()
                .map(|s| s.to_string())
                .collect()
        };
        taken::<Vec<String>>(data)(ids);
    }
}

/// The store, held by reference count.
#[derive(Clone)]
struct Store(glib::Object);

thread_local! {
    static STORE: OnceCell<Store> = const { OnceCell::new() };
}

impl Store {
    /// The store in Trek's data folder, opened once.
    fn get() -> Option<Store> {
        STORE.with(|s| {
            if let Some(store) = s.get() {
                return Some(store.clone());
            }
            use std::os::unix::ffi::OsStrExt as _;
            let dir = super::dir().join("compiled");
            std::fs::create_dir_all(&dir).ok()?;
            let path = CString::new(dir.as_os_str().as_bytes()).ok()?;
            // SAFETY: a path; the new object's one reference is taken.
            let store = unsafe {
                let raw = ffi::webkit_user_content_filter_store_new(path.as_ptr());
                if raw.is_null() {
                    return None;
                }
                Store(from_glib_full(raw.cast::<GObject>()))
            };
            Some(s.get_or_init(|| store).clone())
        })
    }

    fn raw(&self) -> *mut ffi::WebKitUserContentFilterStore {
        let object: *mut GObject = self.0.to_glib_none().0;
        object.cast()
    }

    fn load(&self, id: &str, then: Then<Result<List, String>>) {
        // SAFETY: a live store; WebKit copies the identifier and calls back once.
        unsafe {
            ffi::webkit_user_content_filter_store_load(
                self.raw(),
                id.to_glib_none().0,
                std::ptr::null_mut(),
                Some(on_load),
                given(then),
            );
        }
    }

    fn save(&self, id: &str, bytes: glib::Bytes, then: Then<Result<List, String>>) {
        // SAFETY: as `load`; WebKit takes its own reference to the bytes.
        unsafe {
            ffi::webkit_user_content_filter_store_save(
                self.raw(),
                id.to_glib_none().0,
                bytes.to_glib_none().0,
                std::ptr::null_mut(),
                Some(on_save),
                given(then),
            );
        }
    }

    fn identifiers(&self, then: Then<Vec<String>>) {
        // SAFETY: as `load`.
        unsafe {
            ffi::webkit_user_content_filter_store_fetch_identifiers(
                self.raw(),
                std::ptr::null_mut(),
                Some(on_identifiers),
                given(then),
            );
        }
    }

    fn remove(&self, id: &str) {
        // SAFETY: as `load`; nobody waits for the answer.
        unsafe {
            ffi::webkit_user_content_filter_store_remove(
                self.raw(),
                id.to_glib_none().0,
                std::ptr::null_mut(),
                None,
                std::ptr::null_mut(),
            );
        }
    }
}

/// `rules` as WebKit takes them; a file's are the file itself, mapped until WebKit is done.
fn bytes(rules: Rules) -> Result<glib::Bytes, String> {
    match rules {
        Rules::Text(json) => Ok(glib::Bytes::from_owned(json.into_bytes())),
        Rules::File(path) => build::map(&path)
            .map(glib::Bytes::from_owned)
            .map_err(|e| format!("{}: {e}", path.display())),
    }
}

struct Waiting {
    got: Vec<Option<List>>,
    left: usize,
    compiled: usize,
    error: Option<String>,
    started: Instant,
    tx: async_channel::Sender<Result<Loaded, String>>,
    keep: Vec<String>,
    prefix: &'static str,
}

fn arrived(waiting: &Rc<RefCell<Waiting>>, ix: usize, list: Result<List, String>) {
    let mut w = waiting.borrow_mut();
    match list {
        Ok(list) => w.got[ix] = Some(list),
        Err(e) => w.error = Some(e),
    }
    w.left -= 1;
    if w.left > 0 {
        return;
    }
    let answer = match w.error.take() {
        Some(e) => Err(e),
        None => Ok(Loaded {
            lists: w.got.drain(..).flatten().collect(),
            compiled: w.compiled,
            took: w.started.elapsed(),
        }),
    };
    let keep = std::mem::take(&mut w.keep);
    let prefix = w.prefix;
    let _ = w.tx.try_send(answer);
    drop(w);
    prune_in(keep, prefix);
}

/// Find each of `lists` (identifier, rules) in the store, or compile it there (WebKit works off
/// the main thread and answers on it); then drop the store's other lists.
pub fn load(lists: Vec<(String, Rules)>) -> async_channel::Receiver<Result<Loaded, String>> {
    load_in(lists, LIST_PREFIX)
}

/// `load`, for lists whose identifiers start with `prefix` (only those of the store's lists are
/// dropped).
pub fn load_in(
    lists: Vec<(String, Rules)>,
    prefix: &'static str,
) -> async_channel::Receiver<Result<Loaded, String>> {
    let (tx, rx) = async_channel::bounded(1);
    let Some(store) = Store::get() else {
        let _ = tx.try_send(Err(t!("browser-adblock-no-store")));
        return rx;
    };
    if lists.is_empty() {
        let _ = tx.try_send(Ok(Loaded {
            lists: vec![],
            compiled: 0,
            took: Duration::ZERO,
        }));
        prune_in(vec![], prefix);
        return rx;
    }
    let waiting = Rc::new(RefCell::new(Waiting {
        got: vec![None; lists.len()],
        left: lists.len(),
        compiled: 0,
        error: None,
        started: Instant::now(),
        tx,
        keep: lists.iter().map(|(id, _)| id.clone()).collect(),
        prefix,
    }));
    for (ix, (id, rules)) in lists.into_iter().enumerate() {
        let (waiting, compile_in, name) = (waiting.clone(), store.clone(), id.clone());
        store.load(
            &id,
            Box::new(move |found| {
                // Not in the store, or compiled by a WebKit of another version: compiled now.
                let Ok(list) = found else {
                    let bytes = match bytes(rules) {
                        Ok(bytes) => bytes,
                        Err(e) => {
                            arrived(&waiting, ix, Err(e));
                            return;
                        }
                    };
                    waiting.borrow_mut().compiled += 1;
                    compile_in.save(
                        &name,
                        bytes,
                        Box::new(move |list| arrived(&waiting, ix, list)),
                    );
                    return;
                };
                arrived(&waiting, ix, Ok(list));
            }),
        );
    }
    rx
}

/// Remove the store's lists other than `keep` (old imports, sites allowed before).
pub fn prune(keep: Vec<String>) {
    prune_in(keep, LIST_PREFIX)
}

/// `prune`, for lists whose identifiers start with `prefix`.
pub fn prune_in(keep: Vec<String>, prefix: &'static str) {
    // Without GTK there are no views, and nothing has been compiled.
    if !crate::linux_gtk::is_ready() {
        return;
    }
    let Some(store) = Store::get() else {
        return;
    };
    let remover = store.clone();
    store.identifiers(Box::new(move |ids| {
        for id in ids {
            if id.starts_with(prefix) && !keep.contains(&id) {
                remover.remove(&id);
            }
        }
    }));
}

/// Take `remove` off `wv`'s pages and put `add` on, from its next load.
pub fn apply(wv: &wry::WebView, remove: &[List], add: &[List]) {
    use wry::WebViewExtUnix as _;
    apply_to(&wv.webview(), remove, add);
}

/// `apply`, on WebKitGTK's own view.
pub fn apply_to(view: &webkit2gtk::WebView, remove: &[List], add: &[List]) {
    if let Some(manager) = view.user_content_manager() {
        apply_on(&manager, remove, add);
    }
}

/// `apply`, on the content manager one or more views have.
pub fn apply_on(manager: &webkit2gtk::UserContentManager, remove: &[List], add: &[List]) {
    let raw: *mut ffi::WebKitUserContentManager = manager.to_glib_none().0;
    // SAFETY: a live manager, and live lists; WebKit takes references of its own.
    unsafe {
        for list in remove {
            ffi::webkit_user_content_manager_remove_filter(raw, list.0.as_ptr());
        }
        for list in add {
            ffi::webkit_user_content_manager_add_filter(raw, list.0.as_ptr());
        }
    }
}
