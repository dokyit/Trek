//! Elements: an app window's accessibility tree read for an outline (`crate::outline`), and its
//! elements' own actions. All of it goes through Accessibility's public calls to the window's
//! process alone: nothing is activated or raised, and no pointer or key event is made. (The one
//! window ever raised from here is the user's own, put back in front of one that an app the
//! agent opened brought forward: `Raised`.)
//!
//! - **Which window**: the app's `AXWindows` entry whose window number (`_AXUIElementGetWindow`,
//!   as `spaces` uses it) is the window's; without that call, the one with its frame.
//! - **Reading** is bounded in elements, depth and time. An element costs one round trip for its
//!   attributes (`AXUIElementCopyMultipleAttributeValues`) and, for one that could be a control,
//!   one for its actions. A table gives the rows that show, not the thousands it may hold.
//! - **Chromium and Electron** build their tree only for a client that asks:
//!   `AXManualAccessibility` on the app element (Electron's own switch, which Chrome takes too),
//!   else `AXEnhancedUserInterface` for an app with a Chromium renderer helper in its bundle. It's
//!   set once per app, the first time that app's elements are asked for, and for no other app.
//! - **The same object**: an element that can be acted on is kept under a number, its
//!   `identity`; any later reading of an equal object (`CFEqual`) gets the same number. `computer`
//!   acts on a ref only after the element at its place in the tree is that very object.
//! - **Listening**: an app says when something in it changes (`AXObserver`). `listen` asks for
//!   that, `heard` says how long ago the app last said so: a reply is written once an app that
//!   answered an input has gone quiet, not after a set time (`computer`, `Computer::quieten`).
//! - **The menu bar** is read from the app's `AXMenuBar` without opening anything: its menus and
//!   their items. The Apple menu is left out (it's the system's, not the app's), and a menu's
//!   title can't be pressed (that would open the menu on the user's screen); its items can.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::rc::Rc;
use std::time::{Duration, Instant};

use core_foundation::array::{CFArray, CFArrayRef};
use core_foundation::base::{CFHash, CFType, CFTypeID, CFTypeRef, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::number::CFNumber;
use core_foundation::runloop::{
    CFRunLoop, CFRunLoopRunInMode, CFRunLoopSource, CFRunLoopSourceRef, kCFRunLoopRunHandledSource,
};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::geometry::{CGPoint, CGSize};

use super::{Elements, Performed, Reading, WindowInfo};
use crate::outline::{Action, Checked, Frame, Node, UNSEEN};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> CFTypeRef;
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFStringRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementCopyMultipleAttributeValues(
        element: CFTypeRef,
        attributes: CFArrayRef,
        options: u32,
        values: *mut CFArrayRef,
    ) -> i32;
    fn AXUIElementGetAttributeValueCount(
        element: CFTypeRef,
        attribute: CFStringRef,
        count: *mut isize,
    ) -> i32;
    fn AXUIElementCopyActionNames(element: CFTypeRef, names: *mut CFArrayRef) -> i32;
    fn AXUIElementPerformAction(element: CFTypeRef, action: CFStringRef) -> i32;
    fn AXUIElementSetAttributeValue(
        element: CFTypeRef,
        attribute: CFStringRef,
        value: CFTypeRef,
    ) -> i32;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXValueGetTypeID() -> CFTypeID;
    fn AXValueGetType(value: CFTypeRef) -> u32;
    fn AXValueGetValue(value: CFTypeRef, kind: u32, out: *mut c_void) -> u8;
    fn AXObserverCreate(pid: i32, heard: Heard, observer: *mut CFTypeRef) -> i32;
    fn AXObserverAddNotification(
        observer: CFTypeRef,
        element: CFTypeRef,
        notification: CFStringRef,
        told: *mut c_void,
    ) -> i32;
    fn AXObserverRemoveNotification(
        observer: CFTypeRef,
        element: CFTypeRef,
        notification: CFStringRef,
    ) -> i32;
    fn AXObserverGetRunLoopSource(observer: CFTypeRef) -> CFRunLoopSourceRef;
}

/// What an `AXObserver` calls: the observer, the element, the notification, and `told`.
type Heard = unsafe extern "C" fn(CFTypeRef, CFTypeRef, CFStringRef, *mut c_void);

/// What an app is listened to for: whatever changes what an outline of its window says.
const CHANGES: [&str; 13] = [
    "AXValueChanged",
    "AXTitleChanged",
    "AXCreated",
    "AXUIElementDestroyed",
    "AXLayoutChanged",
    "AXFocusedUIElementChanged",
    "AXFocusedWindowChanged",
    "AXWindowCreated",
    "AXSelectedRowsChanged",
    "AXSelectedChildrenChanged",
    "AXRowCountChanged",
    "AXMenuOpened",
    "AXMenuClosed",
];
/// The run loop mode notifications come in: this module's own, run only by `heard`.
const LISTENING: &str = "dev.trek.computer.listening";

/// One app listened to.
struct Listener {
    pid: i32,
    /// When the app last said something changed, since `Ax::listen` was last asked.
    last: Rc<Cell<Option<Instant>>>,
    source: CFRunLoopSource,
    /// Held for as long as it's listened with: `told` in its callback points into `last`.
    observer: CFType,
    app: CFType,
}

impl Listener {
    fn of(app: &CFType, pid: i32) -> Option<Self> {
        unsafe extern "C" fn heard(_: CFTypeRef, _: CFTypeRef, _: CFStringRef, told: *mut c_void) {
            // SAFETY: `told` is the `Cell` that `Listener::last` keeps alive; the callback runs
            // only inside `Ax::heard`, on the thread that made it.
            unsafe { &*told.cast::<Cell<Option<Instant>>>() }.set(Some(Instant::now()));
        }
        let mut observer: CFTypeRef = std::ptr::null();
        // SAFETY: on success `observer` is a +1 object, released by the wrapper.
        let observer = unsafe {
            if AXObserverCreate(pid, heard, &mut observer) != 0 || observer.is_null() {
                return None;
            }
            CFType::wrap_under_create_rule(observer)
        };
        let last = Rc::new(Cell::new(None));
        let mut any = false;
        for name in CHANGES {
            let name = CFString::from_static_string(name);
            // SAFETY: a live observer, element and name; `last` outlives the observer.
            let added = unsafe {
                AXObserverAddNotification(
                    observer.as_CFTypeRef(),
                    app.as_CFTypeRef(),
                    name.as_concrete_TypeRef(),
                    Rc::as_ptr(&last).cast_mut().cast(),
                )
            };
            // An app that doesn't answer now would keep each of the others waiting as long.
            if added == CANNOT_COMPLETE {
                return None;
            }
            any |= added == 0;
        }
        if !any {
            return None;
        }
        // SAFETY: the observer's own source, which it keeps; the wrapper takes a reference.
        let source = unsafe {
            CFRunLoopSource::wrap_under_get_rule(AXObserverGetRunLoopSource(
                observer.as_CFTypeRef(),
            ))
        };
        let mode = CFString::from_static_string(LISTENING);
        CFRunLoop::get_current().add_source(&source, mode.as_concrete_TypeRef());
        Some(Self {
            pid,
            last,
            source,
            observer,
            app: app.clone(),
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let mode = CFString::from_static_string(LISTENING);
        CFRunLoop::get_current().remove_source(&self.source, mode.as_concrete_TypeRef());
        // Told one by one: an app whose listener only goes away works on as if it still had one.
        // SAFETY: live elements and names, here and below.
        unsafe { AXUIElementSetMessagingTimeout(self.app.as_CFTypeRef(), HURRIED) };
        for name in CHANGES {
            let name = CFString::from_static_string(name);
            let removed = unsafe {
                AXObserverRemoveNotification(
                    self.observer.as_CFTypeRef(),
                    self.app.as_CFTypeRef(),
                    name.as_concrete_TypeRef(),
                )
            };
            // It doesn't answer: the rest would take as long each.
            if removed == CANNOT_COMPLETE {
                break;
            }
        }
    }
}

/// `AXError`s told apart here.
const CANNOT_COMPLETE: i32 = -25204;
const INVALID_ELEMENT: i32 = -25202;
const ATTRIBUTE_UNSUPPORTED: i32 = -25205;
const ACTION_UNSUPPORTED: i32 = -25206;
const API_DISABLED: i32 = -25211;

/// `AXValueType`s.
const POINT: u32 = 1;
const SIZE: u32 = 2;
const AX_ERROR: u32 = 5;

/// How long an app has to answer one request, and while the user's window may have to be put back
/// at any moment (`Ax::hurry`).
const TIMEOUT: f32 = 2.0;
const HURRIED: f32 = 0.06;
/// How many objects are kept by identity before they're all let go (their refs then need a
/// fresh reading).
const KEPT_MAX: usize = 20_000;
/// The most of a text value that's read, in characters.
const VALUE_MAX: usize = 20_000;
/// A Chromium app just asked for its tree: how long it gets to build a page's, and how often
/// it's looked at meanwhile.
const WAKING: Duration = Duration::from_millis(2500);
const WAKING_POLL: Duration = Duration::from_millis(250);

/// What one round trip reads of an element, in this order.
const ATTRIBUTES: [&str; 16] = [
    "AXRole",
    "AXSubrole",
    "AXTitle",
    "AXDescription",
    "AXValue",
    "AXEnabled",
    "AXFocused",
    "AXSelected",
    "AXExpanded",
    "AXPosition",
    "AXSize",
    "AXChildren",
    "AXRoleDescription",
    "AXMenuItemMarkChar",
    "AXTitleUIElement",
    "AXIndex",
];

/// An element as one round trip read it.
struct Raw {
    role: String,
    subrole: String,
    title: String,
    description: String,
    role_description: String,
    mark: String,
    /// The element that labels it (a field's "Save As:" beside it), when it has no title itself.
    label: Option<CFType>,
    /// A row's number among all its list's.
    index: Option<usize>,
    value: Option<CFType>,
    enabled: Option<bool>,
    focused: Option<bool>,
    selected: Option<bool>,
    expanded: Option<bool>,
    position: Option<(f64, f64)>,
    size: Option<(f64, f64)>,
    children: Vec<CFType>,
}

#[derive(Default)]
struct State {
    next: u64,
    kept: HashMap<u64, CFType>,
    by_hash: HashMap<usize, Vec<u64>>,
    /// Apps already asked for their tree, by pid: whether one is Chromium's.
    asked: HashSet<i32>,
    timeout_set: bool,
    hurried: bool,
}

#[derive(Default)]
pub struct Ax {
    listener: RefCell<Option<Listener>>,
    state: RefCell<State>,
}

fn string(v: &CFType) -> Option<String> {
    v.downcast::<CFString>().map(|s| s.to_string())
}

fn number(v: &CFType) -> Option<f64> {
    if let Some(n) = v.downcast::<CFNumber>() {
        return n.to_f64();
    }
    v.downcast::<CFBoolean>()
        .map(|b| if bool::from(b) { 1.0 } else { 0.0 })
}

fn boolean(v: &CFType) -> Option<bool> {
    v.downcast::<CFBoolean>().map(bool::from)
}

fn ax_value_kind(v: &CFType) -> Option<u32> {
    // SAFETY: a live CF object; its kind is asked only once it's known to be an AXValue.
    unsafe { (v.type_of() == AXValueGetTypeID()).then(|| AXValueGetType(v.as_CFTypeRef())) }
}

fn point(v: &CFType) -> Option<(f64, f64)> {
    if ax_value_kind(v) != Some(POINT) {
        return None;
    }
    let mut p = CGPoint::new(0.0, 0.0);
    // SAFETY: an AXValue holding a CGPoint, copied into one.
    let ok = unsafe { AXValueGetValue(v.as_CFTypeRef(), POINT, (&mut p as *mut CGPoint).cast()) };
    (ok != 0).then_some((p.x, p.y))
}

fn size(v: &CFType) -> Option<(f64, f64)> {
    if ax_value_kind(v) != Some(SIZE) {
        return None;
    }
    let mut s = CGSize::new(0.0, 0.0);
    // SAFETY: an AXValue holding a CGSize, copied into one.
    let ok = unsafe { AXValueGetValue(v.as_CFTypeRef(), SIZE, (&mut s as *mut CGSize).cast()) };
    (ok != 0).then_some((s.width, s.height))
}

/// The elements in an attribute's array value.
fn elements_in(v: &CFType) -> Vec<CFType> {
    let Some(items) = v.downcast::<CFArray>() else {
        return vec![];
    };
    items
        .iter()
        .map(|item| *item as CFTypeRef)
        .filter(|item| !item.is_null())
        // SAFETY: a live CF object the array holds; the wrapper takes its own reference.
        .map(|item| unsafe { CFType::wrap_under_get_rule(item) })
        .collect()
}

/// How many elements an attribute's array holds, without reading them.
fn count(el: &CFType, name: &str) -> Option<usize> {
    let name = CFString::new(name);
    let mut n: isize = 0;
    // SAFETY: a live element, an attribute's name, and a number to fill in.
    let err = unsafe {
        AXUIElementGetAttributeValueCount(el.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut n)
    };
    unanswered(err);
    (err == 0).then(|| usize::try_from(n).ok()).flatten()
}

/// One attribute of an element, and the error when it has none.
fn attribute(el: &CFType, name: &str) -> Result<CFType, i32> {
    let mut value: CFTypeRef = std::ptr::null();
    let name = CFString::new(name);
    // SAFETY: a live element; on success `value` holds a +1 reference, released by the wrapper.
    let err = unsafe {
        AXUIElementCopyAttributeValue(el.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut value)
    };
    if err == 0 && !value.is_null() {
        Ok(unsafe { CFType::wrap_under_create_rule(value) })
    } else {
        unanswered(err);
        Err(err)
    }
}

thread_local! {
    /// An app was asked something it didn't answer in time, since `Ax::hurry` was last called.
    static UNANSWERED: Cell<bool> = const { Cell::new(false) };
}

fn unanswered(err: i32) {
    if err == CANNOT_COMPLETE {
        UNANSWERED.with(|ran_out| ran_out.set(true));
    }
}

/// How long any app has to answer a request, in seconds.
fn answer_within(seconds: f32) {
    // SAFETY: the system-wide element, +1 and released by the wrapper: its timeout is this
    // process's default for every element.
    unsafe {
        let all = AXUIElementCreateSystemWide();
        if !all.is_null() {
            let all = CFType::wrap_under_create_rule(all);
            AXUIElementSetMessagingTimeout(all.as_CFTypeRef(), seconds);
        }
    }
}

fn set_flag(el: &CFType, name: &str, on: bool) -> i32 {
    let name = CFString::new(name);
    let value = if on {
        CFBoolean::true_value()
    } else {
        CFBoolean::false_value()
    };
    // SAFETY: a live element, an attribute name and a boolean.
    unsafe {
        AXUIElementSetAttributeValue(
            el.as_CFTypeRef(),
            name.as_concrete_TypeRef(),
            value.as_CFTypeRef(),
        )
    }
}

/// An element's attributes; the `AXError` when it gives none (`CANNOT_COMPLETE`: its app didn't
/// answer in time; anything else: there's no such element any more).
fn read(el: &CFType) -> Result<Raw, i32> {
    thread_local! {
        static NAMES: CFArray<CFString> = CFArray::from_CFTypes(
            &ATTRIBUTES.map(CFString::from_static_string),
        );
    }
    let mut values: CFArrayRef = std::ptr::null();
    // SAFETY: a live element and an array of attribute names; on success `values` is a +1
    // array, one entry per name (an AXValue holding an error where the element has none).
    let err = NAMES.with(|names| unsafe {
        AXUIElementCopyMultipleAttributeValues(
            el.as_CFTypeRef(),
            names.as_concrete_TypeRef(),
            0,
            &mut values,
        )
    });
    if err != 0 || values.is_null() {
        unanswered(err);
        return Err(if err == 0 { INVALID_ELEMENT } else { err });
    }
    let values: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(values) };
    let get = |i: usize| {
        values
            .get(i as isize)
            .map(|v| v.clone())
            .filter(|v| ax_value_kind(v) != Some(AX_ERROR))
    };
    let text = |i: usize| get(i).and_then(|v| string(&v)).unwrap_or_default();
    let flag = |i: usize| get(i).and_then(|v| boolean(&v));
    Ok(Raw {
        role: text(0),
        subrole: text(1),
        title: text(2),
        description: text(3),
        value: get(4),
        enabled: flag(5),
        focused: flag(6),
        selected: flag(7),
        expanded: flag(8),
        position: get(9).and_then(|v| point(&v)),
        size: get(10).and_then(|v| size(&v)),
        children: get(11).map(|v| elements_in(&v)).unwrap_or_default(),
        role_description: text(12),
        mark: text(13),
        label: get(14),
        index: get(15).and_then(|v| number(&v)).map(|n| n as usize),
    })
}

/// How long the rows that don't show are searched, and how many that match are given.
const SEARCH: Duration = Duration::from_secs(2);
const FOUND_MAX: usize = 20;

/// The child of `el` numbered `i` in a place.
fn child_at(el: &CFType, raw: Raw, i: usize) -> Option<CFType> {
    match i.checked_sub(UNSEEN) {
        Some(row) => elements_in(&attribute(el, "AXRows").ok()?)
            .into_iter()
            .nth(row),
        None => children_of(el, raw).into_iter().nth(i),
    }
}

/// The children an element is read through: a table's or outline's rows that show (and its
/// header), not every row and then each column's cells again; anything else's own.
fn children_of(el: &CFType, raw: Raw) -> Vec<CFType> {
    if !matches!(raw.role.as_str(), "AXTable" | "AXOutline") {
        return raw.children;
    }
    let rows = attribute(el, "AXVisibleRows")
        .or_else(|_| attribute(el, "AXRows"))
        .map(|v| elements_in(&v));
    match rows {
        Ok(rows) => attribute(el, "AXHeader").into_iter().chain(rows).collect(),
        Err(_) => raw.children,
    }
}

/// What an element can be asked to do, of the few things `press` offers.
fn actions(el: &CFType) -> Vec<Action> {
    let mut names: CFArrayRef = std::ptr::null();
    // SAFETY: a live element; on success `names` is a +1 array of strings.
    let err = unsafe { AXUIElementCopyActionNames(el.as_CFTypeRef(), &mut names) };
    if err != 0 || names.is_null() {
        unanswered(err);
        return vec![];
    }
    let names: CFArray<CFType> = unsafe { CFArray::wrap_under_create_rule(names) };
    let names: Vec<String> = names.iter().filter_map(|n| string(&n)).collect();
    Action::ALL
        .into_iter()
        .filter(|a| names.iter().any(|n| n == action_name(*a)))
        .collect()
}

fn action_name(a: Action) -> &'static str {
    match a {
        Action::Press => "AXPress",
        Action::ShowMenu => "AXShowMenu",
        Action::Increment => "AXIncrement",
        Action::Decrement => "AXDecrement",
        Action::Confirm => "AXConfirm",
        Action::Cancel => "AXCancel",
    }
}

/// An accessibility role in plain words: `AXTextField` is a `text field`.
fn role_words(role: &str, subrole: &str) -> String {
    let known = match (role, subrole) {
        (_, "AXSearchField") => "search field",
        (_, "AXSecureTextField") => "text field",
        (_, "AXSwitch") | (_, "AXToggle") => "switch",
        (_, "AXTabButton") => "tab",
        ("AXStaticText", _) => "text",
        ("AXCheckBox", _) => "checkbox",
        ("AXPopUpButton", _) => "pop-up button",
        ("AXComboBox", _) => "combo box",
        ("AXIncrementor", _) => "stepper",
        ("AXMenuBarItem", _) => "menu",
        // A web page's own.
        ("AXGroup", "AXApplicationDialog") => "dialog",
        ("AXGroup", "AXApplicationAlertDialog") => "alert dialog",
        // A menu is only what holds its items.
        ("AXMenu", _)
        | ("AXGroup", _)
        | ("AXSplitGroup", _)
        | ("AXLayoutArea", _)
        | ("AXLayoutItem", _) => "group",
        ("AXGenericElement", _) => "generic",
        ("AXUnknown", _) | ("", _) => "unknown",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_string();
    }
    let mut words = String::new();
    let bare = role.strip_prefix("AX").unwrap_or(role);
    let mut after_lower = false;
    for c in bare.chars() {
        if c.is_uppercase() && after_lower {
            words.push(' ');
        }
        after_lower = c.is_lowercase();
        words.extend(c.to_lowercase());
    }
    words
}

/// A number as an outline shows it: `0.25`, `3`.
fn plain_number(n: f64) -> String {
    crate::util::fmt_num(n)
}

impl Ax {
    /// The number this object is known by: the one it had if an equal object was read before.
    fn identity(&self, el: &CFType) -> u64 {
        let mut state = self.state.borrow_mut();
        // SAFETY: a live CF object.
        let hash = unsafe { CFHash(el.as_CFTypeRef()) };
        if let Some(ids) = state.by_hash.get(&hash)
            && let Some(id) = ids.iter().find(|id| state.kept.get(id) == Some(el))
        {
            return *id;
        }
        if state.kept.len() >= KEPT_MAX {
            state.kept.clear();
            state.by_hash.clear();
        }
        state.next += 1;
        let id = state.next;
        state.kept.insert(id, el.clone());
        state.by_hash.entry(hash).or_default().push(id);
        id
    }

    fn kept(&self, identity: u64) -> Result<CFType, String> {
        self.state.borrow().kept.get(&identity).cloned().ok_or_else(|| {
            "That element isn't kept any more. Read the elements again and use the ref it has now."
                .to_string()
        })
    }

    /// `el` as an outline's node, without its children. `origin`: the window's corner on screen,
    /// for a frame in the window's own coordinates; `None` for the menu bar, whose items have no
    /// place to point at. `exact`: its actions are asked for whatever it is (the one element
    /// about to be acted on); reading a whole tree, a plain button is taken to be pressable
    /// without asking, which halves what a window of controls costs to read.
    fn node(
        &self,
        el: &CFType,
        raw: &Raw,
        origin: Option<(f64, f64)>,
        place: &[usize],
        exact: bool,
    ) -> Node {
        let role = role_words(&raw.role, &raw.subrole);
        let secure = raw.subrole == "AXSecureTextField";
        let text = raw.value.as_ref().and_then(string);
        let amount = raw.value.as_ref().and_then(number);
        let mut name = if raw.title.is_empty() {
            raw.description.clone()
        } else {
            raw.title.clone()
        };
        // A field with no title of its own goes by the text that labels it.
        if name.is_empty()
            && role != "text"
            && let Some(label) = &raw.label
        {
            name = ["AXValue", "AXTitle"]
                .iter()
                .find_map(|a| attribute(label, a).ok().and_then(|v| string(&v)))
                .unwrap_or_default();
        }
        let mut value = None;
        let mut checked = None;
        let mut selected = raw.selected == Some(true);
        let mut expanded = raw.expanded;
        match role.as_str() {
            "text" => {
                if name.is_empty() {
                    name = text.unwrap_or_default();
                }
            }
            "checkbox" | "radio button" | "switch" => {
                checked = amount.map(|n| match n as i64 {
                    0 => Checked::No,
                    1 => Checked::Yes,
                    _ => Checked::Mixed,
                });
            }
            "tab" => selected |= amount == Some(1.0),
            "disclosure triangle" => expanded = expanded.or(amount.map(|n| n != 0.0)),
            // A heading's number is its level.
            "heading" => value = text,
            "scroll bar" => {
                value = amount.map(|n| format!("{}%", (n * 100.0).round() as i64));
            }
            _ if secure => {}
            _ => {
                value = text
                    .map(|t| t.chars().take(VALUE_MAX).collect())
                    .or(amount.map(plain_number));
            }
        }
        // A window's own buttons have no title: "close button" names one.
        if name.is_empty() && raw.role == "AXButton" && !raw.subrole.is_empty() {
            name = raw
                .role_description
                .trim_end_matches("button")
                .trim()
                .to_string();
        }
        let menu_item = raw.role == "AXMenuItem";
        if menu_item && !raw.mark.is_empty() {
            checked = Some(Checked::Yes);
        }
        let entry = matches!(
            raw.role.as_str(),
            "AXTextField" | "AXTextArea" | "AXComboBox"
        );
        let may_act = !matches!(
            raw.role.as_str(),
            "AXStaticText"
                | "AXWindow"
                | "AXSheet"
                | "AXScrollArea"
                | "AXScrollBar"
                | "AXWebArea"
                | "AXToolbar"
                | "AXMenuBar"
                | "AXMenuBarItem"
                | "AXMenu"
                | "AXSplitGroup"
                | "AXTable"
                | "AXOutline"
                | "AXColumn"
                | "AXList"
                | "AXRuler"
                | "AXApplication"
        );
        let mut actions = if menu_item {
            // An item that opens a submenu isn't pressed: its own items are. One that does
            // something is pressed, and has nothing else to offer (its cancel would close the
            // menu). Every item has those two, so they aren't asked for: menus are slow to read.
            if raw.children.is_empty() {
                vec![Action::Press]
            } else {
                vec![]
            }
        } else if !exact
            && matches!(
                raw.role.as_str(),
                "AXButton"
                    | "AXCheckBox"
                    | "AXRadioButton"
                    | "AXPopUpButton"
                    | "AXMenuButton"
                    | "AXLink"
                    | "AXDisclosureTriangle"
            )
        {
            vec![Action::Press]
        } else if may_act {
            actions(el)
        } else {
            vec![]
        };
        // A row is selected when it's asked to be pressed (`perform`).
        if raw.role == "AXRow" && !actions.contains(&Action::Press) {
            actions.push(Action::Press);
        }
        // "Not expanded" is said by much that never expands (every element of a Chromium page,
        // every menu item): only a control that opens and closes is said to be collapsed.
        if expanded == Some(false)
            && !matches!(
                raw.role.as_str(),
                "AXComboBox" | "AXPopUpButton" | "AXMenuButton" | "AXDisclosureTriangle"
            )
        {
            expanded = None;
        }
        let acts = entry || raw.role == "AXRow" || actions.iter().any(|a| *a != Action::ShowMenu);
        if !acts {
            actions.clear();
        }
        let frame = match (origin, raw.position, raw.size) {
            (Some((ox, oy)), Some((x, y)), Some((w, h))) if w > 0.0 || h > 0.0 => Some(Frame {
                x: x - ox,
                y: y - oy,
                w,
                h,
            }),
            _ => None,
        };
        // Which way a scroll bar scrolls is in its shape.
        if raw.role == "AXScrollBar"
            && name.is_empty()
            && let Some(f) = frame
        {
            name = if f.h >= f.w { "vertical" } else { "horizontal" }.into();
        }
        Node {
            role,
            name,
            value,
            secure,
            disabled: raw.enabled == Some(false),
            // What has the keyboard is a control: a window says it's focused when it's its
            // app's key window, and every cell of a list that has the focus says so too.
            focused: raw.focused == Some(true) && acts,
            selected,
            checked,
            expanded,
            frame,
            acts,
            actions,
            // One asked about by its place is told from another there, whatever it can do.
            identity: (acts || exact).then(|| self.identity(el)),
            place: place.to_vec(),
            hint: None,
            nth: raw.index,
            children: vec![],
        }
    }

    /// The app element of `w`'s process, answering within `TIMEOUT`.
    fn app(&self, w: &WindowInfo) -> Result<CFType, String> {
        let pid = i32::try_from(w.pid)
            .ok()
            .filter(|p| *p > 0)
            .ok_or_else(|| format!("{} has no process to ask.", w.owner))?;
        let mut state = self.state.borrow_mut();
        if !state.timeout_set {
            state.timeout_set = true;
            answer_within(TIMEOUT);
        }
        let timeout = if state.hurried { HURRIED } else { TIMEOUT };
        // SAFETY: a +1 AX element for the process, released by the wrapper; null when there's none.
        let app = unsafe { AXUIElementCreateApplication(pid) };
        if app.is_null() {
            return Err(format!("{} has no accessibility to read.", w.owner));
        }
        let app = unsafe { CFType::wrap_under_create_rule(app) };
        // SAFETY: a live AX element.
        unsafe { AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), timeout) };
        Ok(app)
    }

    /// Give apps `HURRIED` to answer (`on`), or `TIMEOUT` again: whether one ran out of the short
    /// time meanwhile.
    pub fn hurry(&self, on: bool) -> bool {
        let mut state = self.state.borrow_mut();
        state.hurried = on;
        state.timeout_set = true;
        answer_within(if on { HURRIED } else { TIMEOUT });
        UNANSWERED.with(|ran_out| ran_out.replace(false))
    }

    /// Ask `w`'s app to build its accessibility tree, the first time its elements are wanted.
    /// Whether it was just asked and is Chromium's kind, whose page comes a moment later.
    fn wake(&self, app: &CFType, w: &WindowInfo) -> bool {
        let pid = w.pid as i32;
        if !self.state.borrow_mut().asked.insert(pid) {
            return false;
        }
        let chromium = has_chromium_renderer(pid);
        // Electron's switch, and Chrome's: an app that has it turns its tree on; any other says
        // it has no such attribute, and nothing changes.
        let manual = set_flag(app, "AXManualAccessibility", true) == 0;
        if !manual && chromium {
            // What VoiceOver sets. Only for an app known to be Chromium: AppKit takes it too,
            // and changes how its own windows behave.
            set_flag(app, "AXEnhancedUserInterface", true);
        }
        eprintln!(
            "trek-mcp computer: asked {} (pid {pid}) for its accessibility tree (AXManualAccessibility {}; Chromium: {chromium})",
            w.owner,
            if manual { "taken" } else { "not taken" },
        );
        manual || chromium
    }

    /// `w`'s own element: the one of its app's windows (those it lists, its main and its focused
    /// one) with its number, else with its frame; else the one made from its token
    /// (`window_by_token`).
    fn window(&self, app: &CFType, w: &WindowInfo) -> Result<CFType, String> {
        let windows = attribute(app, "AXWindows").map_err(|err| match err {
            API_DISABLED => {
                "Accessibility permission is missing, so trek-mcp can't read the window's elements. Allow it in System Settings ▸ Privacy & Security ▸ Accessibility and try again.".to_string()
            }
            _ => format!(
                "{} didn't answer when asked for its elements (it may be busy, or have no accessibility). Work from a screenshot, with x and y.",
                w.owner
            ),
        })?;
        // `AXWindows` lists only the windows on the Space that's showing; the app's main and
        // focused windows are named wherever they are.
        let mut windows = elements_in(&windows);
        windows.extend(attribute(app, "AXMainWindow"));
        windows.extend(attribute(app, "AXFocusedWindow"));
        let wid = u32::try_from(w.id).ok().filter(|id| *id > 0);
        let is_it = |el: &CFType| {
            wid.is_some() && super::spaces::ax_window_number(el.as_CFTypeRef()) == wid
        };
        let by_frame = || {
            // Not one whose number says it's another.
            let others = |el: &CFType| {
                wid.is_some() && super::spaces::ax_window_number(el.as_CFTypeRef()).is_some()
            };
            windows.iter().filter(|el| !others(el)).find(|el| {
                let at = attribute(el, "AXPosition").ok().and_then(|v| point(&v));
                let is = attribute(el, "AXSize").ok().and_then(|v| size(&v));
                matches!((at, is), (Some((x, y)), Some((ww, wh)))
                    if (x - w.x).abs() < 2.0 && (y - w.y).abs() < 2.0
                        && (ww - w.w).abs() < 2.0 && (wh - w.h).abs() < 2.0)
            })
        };
        windows
            .iter()
            .find(|el| is_it(el))
            .or_else(by_frame)
            .cloned()
            .or_else(|| wid.and_then(|wid| window_by_token(w.pid as i32, wid)))
            .ok_or_else(|| {
                format!(
                    "{}'s window has no elements to read where it is now (it may be on another Space and not its app's main window, or a kind of window that has none). Work from a screenshot, with x and y.",
                    w.owner
                )
            })
    }

    pub fn elements(
        &self,
        w: &WindowInfo,
        reading: &Reading,
        between: &mut dyn FnMut(),
    ) -> Result<Elements, String> {
        let app = self.app(w)?;
        let waking = self.wake(&app, w);
        let window = self.window(&app, w)?;
        let started = Instant::now();
        loop {
            let mut scan = Scan {
                ax: self,
                origin: Some((w.x, w.y)),
                left: reading.max_nodes,
                deadline: Instant::now() + reading.within,
                max_depth: reading.max_depth,
                cut: None,
                stopped: false,
                find: reading.find.as_deref().map(|f| f.trim().to_lowercase()),
                between: &mut *between,
                called: Instant::now(),
                rows: true,
            };
            let mut roots = vec![];
            roots.extend(scan.walk(&window, &mut vec![0]));
            // A page Chromium hasn't built yet is a web area with nothing in it.
            if waking && started.elapsed() < WAKING && !has_page(&roots) {
                let until = Instant::now() + WAKING_POLL;
                while Instant::now() < until {
                    between();
                    std::thread::sleep(BETWEEN);
                }
                continue;
            }
            if roots.is_empty() {
                return Err(format!(
                    "{}'s window didn't answer when asked for its elements. Work from a screenshot, with x and y.",
                    w.owner
                ));
            }
            if reading.menu_bar && !scan.stopped {
                // Menus are slow to read (an app fills each in when asked): they get as long
                // again as the window had.
                scan.origin = None;
                scan.deadline = Instant::now() + reading.within;
                roots.extend(self.menu_bar(&app, &mut scan));
            }
            return Ok(Elements {
                roots,
                cut: scan.cut,
            });
        }
    }

    /// The app's menu bar: its menus (not the Apple menu) and their items.
    fn menu_bar(&self, app: &CFType, scan: &mut Scan) -> Option<Node> {
        let bar = attribute(app, "AXMenuBar").ok()?;
        let raw = read(&bar).ok()?;
        let mut node = self.node(&bar, &raw, None, &[1], false);
        for (i, menu) in raw.children.iter().enumerate() {
            if i == 0 || scan.stopped {
                continue;
            }
            node.children.extend(scan.walk(menu, &mut vec![1, i]));
        }
        Some(node)
    }

    pub fn element_at(&self, w: &WindowInfo, place: &[usize]) -> Result<Option<Node>, String> {
        let found = self.at(w, place)?;
        Ok(found.map(|(el, raw, origin)| self.node(&el, &raw, origin, place, true)))
    }

    /// The element at `place` with what's in it: the rows of lists in it only where `lists`.
    pub fn whole_at(
        &self,
        w: &WindowInfo,
        place: &[usize],
        lists: bool,
    ) -> Result<Option<Node>, String> {
        let Some((el, _, origin)) = self.at(w, place)? else {
            return Ok(None);
        };
        let reading = Reading::default();
        let mut scan = Scan {
            ax: self,
            origin,
            left: reading.max_nodes,
            deadline: Instant::now() + reading.within,
            max_depth: reading.max_depth,
            cut: None,
            stopped: false,
            find: None,
            between: &mut || {},
            called: Instant::now(),
            rows: lists,
        };
        let whole = scan.walk(&el, &mut place.to_vec());
        if scan.stopped {
            return Err(slow(w));
        }
        Ok(whole)
    }

    /// What the scroll areas on the way to `place` have room for, in one walk down.
    pub fn shown_in(&self, w: &WindowInfo, place: &[usize]) -> Result<Option<Frame>, String> {
        let mut within = None;
        self.at_through(w, place, &mut |raw| {
            if raw.role == "AXScrollArea" {
                let area = Node {
                    role: role_words(&raw.role, &raw.subrole),
                    frame: raw.position.zip(raw.size).map(|((x, y), (ww, h))| Frame {
                        x: x - w.x,
                        y: y - w.y,
                        w: ww,
                        h,
                    }),
                    ..Node::default()
                };
                within = crate::outline::inside(&area, within);
            }
        })?;
        Ok(within)
    }

    /// The element at `place`, what it says of itself, and where its frame is measured from.
    #[allow(clippy::type_complexity)]
    fn at(
        &self,
        w: &WindowInfo,
        place: &[usize],
    ) -> Result<Option<(CFType, Raw, Option<(f64, f64)>)>, String> {
        self.at_through(w, place, &mut |_| {})
    }

    /// `at`, telling `through` what each element on the way there says of itself.
    #[allow(clippy::type_complexity)]
    fn at_through(
        &self,
        w: &WindowInfo,
        place: &[usize],
        through: &mut dyn FnMut(&Raw),
    ) -> Result<Option<(CFType, Raw, Option<(f64, f64)>)>, String> {
        let Some((root, rest)) = place.split_first() else {
            return Ok(None);
        };
        let app = self.app(w)?;
        let (mut el, origin) = match root {
            0 => (self.window(&app, w)?, Some((w.x, w.y))),
            // Never the Apple menu.
            1 if rest.first() != Some(&0) => match attribute(&app, "AXMenuBar") {
                Ok(bar) => (bar, None),
                Err(_) => return Ok(None),
            },
            _ => return Ok(None),
        };
        // An app that takes its time over each of them hasn't answered in a moment either.
        let hurried = self.state.borrow().hurried;
        let began = Instant::now();
        for i in rest {
            if hurried && began.elapsed().as_secs_f32() > 2.0 * HURRIED {
                unanswered(CANNOT_COMPLETE);
                return Err(slow(w));
            }
            let raw = match read(&el) {
                Ok(raw) => raw,
                Err(CANNOT_COMPLETE) => return Err(slow(w)),
                Err(_) => return Ok(None),
            };
            through(&raw);
            let Some(child) = child_at(&el, raw, *i) else {
                return Ok(None);
            };
            el = child;
        }
        match read(&el) {
            Ok(raw) => Ok(Some((el, raw, origin))),
            Err(CANNOT_COMPLETE) => Err(slow(w)),
            Err(_) => Ok(None),
        }
    }

    /// Listen from now on for what changes in `w`'s app: whether it can be.
    pub fn listen(&self, w: &WindowInfo) -> bool {
        let Ok(pid) = i32::try_from(w.pid) else {
            return false;
        };
        let mut listener = self.listener.borrow_mut();
        if listener.as_ref().is_none_or(|l| l.pid != pid) {
            *listener = None;
            *listener = self.app(w).ok().and_then(|app| Listener::of(&app, pid));
        }
        drop(listener);
        // What it had said before now is over.
        self.heard();
        match self.listener.borrow().as_ref() {
            Some(l) => {
                l.last.set(None);
                true
            }
            None => false,
        }
    }

    /// Listen no more. An app that changes thousands of times a second has work to do for each it
    /// says, heard or not, and what isn't heard waits to be taken for new.
    pub fn stop_listening(&self) {
        *self.listener.borrow_mut() = None;
    }

    /// How long ago the app listened to last said something changed, since `listen`.
    pub fn heard(&self) -> Option<Duration> {
        let mode = CFString::from_static_string(LISTENING);
        for _ in 0..200 {
            // SAFETY: runs this thread's own loop in this module's mode for no time: what has
            // arrived is handed over, one source at a time.
            let ran = unsafe { CFRunLoopRunInMode(mode.as_concrete_TypeRef(), 0.0, 1) };
            if ran != kCFRunLoopRunHandledSource {
                break;
            }
        }
        let listener = self.listener.borrow();
        listener.as_ref()?.last.get().map(|at| at.elapsed())
    }

    /// Scroll the element into view, without the pointer: asked for (a web page's element can be),
    /// else by the scroll bar of the area it's in (AppKit's lists and pages). Whether it was.
    pub fn reveal(&self, identity: u64) -> Result<bool, String> {
        let el = self.kept(identity)?;
        let ask = CFString::from_static_string("AXScrollToVisible");
        // SAFETY: a live element and an action's name.
        let asked =
            unsafe { AXUIElementPerformAction(el.as_CFTypeRef(), ask.as_concrete_TypeRef()) };
        match asked {
            0 => return Ok(true),
            CANNOT_COMPLETE => return Err(MAY_HAVE_SCROLLED.into()),
            _ => {}
        }
        let place = |el: &CFType| {
            let (x, y) = attribute(el, "AXPosition").ok().and_then(|v| point(&v))?;
            let (w, h) = attribute(el, "AXSize").ok().and_then(|v| size(&v))?;
            Some(Frame { x, y, w, h })
        };
        let role = |el: &CFType| {
            attribute(el, "AXRole")
                .ok()
                .and_then(|v| string(&v))
                .unwrap_or_default()
        };
        // Up to the scroll area, keeping what's right inside it: the whole of what scrolls.
        let (mut inside, mut area) = (el.clone(), None);
        for _ in 0..12 {
            let Ok(up) = attribute(&inside, "AXParent") else {
                break;
            };
            if role(&up) == "AXScrollArea" {
                area = Some(up);
                break;
            }
            inside = up;
        }
        let Some(area) = area else {
            return Ok(false);
        };
        let (Some(it), Some(all), Some(shown)) = (place(&el), place(&inside), place(&area)) else {
            return Ok(false);
        };
        let mut scrolled = false;
        for (bar, at, start, long, short) in [
            (
                "AXVerticalScrollBar",
                it.y + it.h / 2.0,
                all.y,
                all.h,
                shown.h,
            ),
            (
                "AXHorizontalScrollBar",
                it.x + it.w / 2.0,
                all.x,
                all.w,
                shown.w,
            ),
        ] {
            let Ok(bar) = attribute(&area, bar) else {
                continue;
            };
            if long <= short {
                continue;
            }
            // Its middle in the middle of what shows, as far as that goes.
            let to = ((at - start - short / 2.0) / (long - short)).clamp(0.0, 1.0);
            let (name, to) = (CFString::from_static_string("AXValue"), CFNumber::from(to));
            // SAFETY: a live element, an attribute's name and a number.
            let set = unsafe {
                AXUIElementSetAttributeValue(
                    bar.as_CFTypeRef(),
                    name.as_concrete_TypeRef(),
                    to.as_CFTypeRef(),
                )
            };
            if set == CANNOT_COMPLETE {
                return Err(MAY_HAVE_SCROLLED.into());
            }
            scrolled |= set == 0;
        }
        Ok(scrolled)
    }

    pub fn perform(&self, identity: u64, action: Action) -> Result<Performed, String> {
        let el = self.kept(identity)?;
        // A menu's title would open the menu on the user's screen.
        if attribute(&el, "AXRole")
            .ok()
            .and_then(|v| string(&v))
            .as_deref()
            == Some("AXMenuBarItem")
        {
            return Err("A menu's title isn't pressed (the menu would open on the user's screen): press one of its items.".into());
        }
        let name = CFString::from_static_string(action_name(action));
        // SAFETY: a live element and an action's name.
        let err =
            unsafe { AXUIElementPerformAction(el.as_CFTypeRef(), name.as_concrete_TypeRef()) };
        // A list's row has nothing to press: it's selected, as a click on it would.
        let selected = (action == Action::Press
            && matches!(err, ACTION_UNSUPPORTED | ATTRIBUTE_UNSUPPORTED)
            && attribute(&el, "AXRole")
                .ok()
                .and_then(|v| string(&v))
                .as_deref()
                == Some("AXRow"))
        .then(|| set_flag(&el, "AXSelected", true));
        performed(action, err, selected)
    }

    pub fn focus(&self, identity: u64) -> Result<bool, String> {
        let el = self.kept(identity)?;
        let err = set_flag(&el, "AXFocused", true);
        if err == INVALID_ELEMENT {
            return Err("It's gone from its window.".into());
        }
        // An app that takes the request says so at once or a moment later (a web page's field).
        for wait in [0u64, 60, 120, 200] {
            std::thread::sleep(Duration::from_millis(wait));
            if attribute(&el, "AXFocused").ok().and_then(|v| boolean(&v)) == Some(true) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// How long the user's app has to answer when its window is looked for, and when it's raised.
/// Short: at that moment another app's window may be sitting over theirs.
const RAISE_TIMEOUT: f32 = 0.3;

/// The user's own window, found through its app's accessibility ahead of need, to be raised
/// over a window that an app the agent opened brought forward. The one thing in this file that
/// reorders windows, and only ever to put the user's front window back where it was.
pub struct Raised(CFType);

impl Raised {
    /// `w`'s element: the one of its app's windows (those it lists, its main and its focused
    /// one) with its number. `None` when its app has no accessibility, doesn't answer in time,
    /// or names no such window.
    pub fn of(w: &WindowInfo) -> Option<Self> {
        let pid = i32::try_from(w.pid).ok().filter(|p| *p > 0)?;
        let wid = u32::try_from(w.id).ok().filter(|id| *id > 0)?;
        // SAFETY: a +1 AX element for the process, released by the wrapper; null when there's none.
        let app = unsafe { AXUIElementCreateApplication(pid) };
        if app.is_null() {
            return None;
        }
        let app = unsafe { CFType::wrap_under_create_rule(app) };
        // SAFETY: a live AX element.
        unsafe { AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), RAISE_TIMEOUT) };
        let mut windows = attribute(&app, "AXWindows")
            .map(|v| elements_in(&v))
            .unwrap_or_default();
        windows.extend(attribute(&app, "AXMainWindow"));
        windows.extend(attribute(&app, "AXFocusedWindow"));
        let window = windows
            .into_iter()
            .find(|el| super::spaces::ax_window_number(el.as_CFTypeRef()) == Some(wid))?;
        // SAFETY: as above.
        unsafe { AXUIElementSetMessagingTimeout(window.as_CFTypeRef(), RAISE_TIMEOUT) };
        Some(Self(window))
    }

    /// Ask the window's app to raise it (`AXRaise`). An app raises a window over another
    /// app's only while it's the active one, so its app is made active first
    /// (`skylight::Theirs::activate`); raised before that, it stays under (measured on macOS 27).
    pub fn raise(&self) -> Result<(), String> {
        let name = CFString::from_static_string("AXRaise");
        // SAFETY: a live element and an action's name.
        let err =
            unsafe { AXUIElementPerformAction(self.0.as_CFTypeRef(), name.as_concrete_TypeRef()) };
        match err {
            0 => Ok(()),
            CANNOT_COMPLETE => Err("its app didn't answer in time".into()),
            INVALID_ELEMENT => Err("the window is gone".into()),
            API_DISABLED => Err("Accessibility permission is missing".into()),
            other => Err(format!("accessibility refused to raise it (error {other})")),
        }
    }
}

/// Where the Dock's icons are on screen: the frame (x, y, width, height) of the list that its
/// app (`pid`) holds, as accessibility gives it. A hidden Dock's is just past the screen's edge,
/// and comes on screen with it. Reading only.
pub fn dock_icons(pid: i32) -> Option<(f64, f64, f64, f64)> {
    // SAFETY: a +1 AX element for the process, released by the wrapper; null when there's none.
    let app = unsafe { AXUIElementCreateApplication(pid) };
    if app.is_null() {
        return None;
    }
    let app = unsafe { CFType::wrap_under_create_rule(app) };
    // SAFETY: a live AX element.
    unsafe { AXUIElementSetMessagingTimeout(app.as_CFTypeRef(), RAISE_TIMEOUT) };
    let children = attribute(&app, "AXChildren").ok()?;
    elements_in(&children).into_iter().find_map(|el| {
        let role = attribute(&el, "AXRole").ok().and_then(|v| string(&v))?;
        if role != "AXList" {
            return None;
        }
        let (x, y) = attribute(&el, "AXPosition").ok().and_then(|v| point(&v))?;
        let (w, h) = attribute(&el, "AXSize").ok().and_then(|v| size(&v))?;
        Some((x, y, w, h))
    })
}

/// The AX element of window `wid` of process `pid` when its app names it nowhere: a window on a
/// Space that isn't showing, which isn't its app's main window either. Accessibility has no
/// public way to it, so its element is made from what an AppKit element's token holds (the pid,
/// the `coco` mark and the element's own number, counted up from 0) until one is that window, as
/// window switchers do (AltTab, MIT, found the layout). Bounded in numbers tried and in time; it
/// reads only.
fn window_by_token(pid: i32, wid: u32) -> Option<CFType> {
    use core_foundation::data::{CFData, CFDataRef};
    type FromToken = unsafe extern "C" fn(CFDataRef) -> CFTypeRef;
    const TRIED: u64 = 3000;
    const WITHIN: Duration = Duration::from_millis(600);
    // SAFETY: a private but long-standing ApplicationServices symbol, looked up so a macOS
    // without it costs nothing.
    let from_token: FromToken = unsafe {
        let sym = libc::dlsym(
            libc::RTLD_DEFAULT,
            c"_AXUIElementCreateWithRemoteToken".as_ptr(),
        );
        if sym.is_null() {
            return None;
        }
        std::mem::transmute::<*mut c_void, FromToken>(sym)
    };
    let started = Instant::now();
    let mut token = [0u8; 20];
    token[..4].copy_from_slice(&pid.to_le_bytes());
    token[8..12].copy_from_slice(&0x636f_636fu32.to_le_bytes());
    for n in 0..TRIED {
        if started.elapsed() > WITHIN {
            break;
        }
        token[12..].copy_from_slice(&n.to_le_bytes());
        let data = CFData::from_buffer(&token);
        // SAFETY: a 20-byte token; the answer is a +1 element (or null), released by the wrapper.
        let el = unsafe { from_token(data.as_concrete_TypeRef()) };
        if el.is_null() {
            continue;
        }
        let el = unsafe { CFType::wrap_under_create_rule(el) };
        // SAFETY: a live AX element.
        unsafe { AXUIElementSetMessagingTimeout(el.as_CFTypeRef(), 0.2) };
        if super::spaces::ax_window_number(el.as_CFTypeRef()) == Some(wid)
            && attribute(&el, "AXRole")
                .ok()
                .and_then(|v| string(&v))
                .as_deref()
                == Some("AXWindow")
        {
            // SAFETY: as above.
            unsafe { AXUIElementSetMessagingTimeout(el.as_CFTypeRef(), TIMEOUT) };
            return Some(el);
        }
    }
    None
}

/// What an element's answer to `action` comes to, and for a list's row with no such action the
/// answer to being selected instead.
fn performed(action: Action, err: i32, selected: Option<i32>) -> Result<Performed, String> {
    // "Can't be selected" leaves the first answer: it has no such action.
    let err = selected
        .filter(|e| *e != ATTRIBUTE_UNSUPPORTED)
        .unwrap_or(err);
    match err {
        0 => Ok(Performed::Done),
        CANNOT_COMPLETE => Ok(Performed::Unknown("its app didn't answer in time".into())),
        ACTION_UNSUPPORTED | ATTRIBUTE_UNSUPPORTED => {
            Err(format!("It has no {} action of its own.", action.name()))
        }
        INVALID_ELEMENT => Err("It's gone from its window.".into()),
        API_DISABLED => Err("Accessibility permission is missing.".into()),
        other => Err(format!("Accessibility refused it (error {other}).")),
    }
}

/// Why `reveal` doesn't know what came of it.
const MAY_HAVE_SCROLLED: &str =
    "its app didn't answer in time, so it may have scrolled or may yet.";

/// How often a reading calls `Scan::between`.
const BETWEEN: Duration = Duration::from_millis(6);

/// An app that doesn't answer in time has said nothing about what's there: that's no proof the
/// element changed.
fn slow(w: &WindowInfo) -> String {
    format!(
        "{} didn't answer in time when asked about that element, so nothing was done. Try again in a moment.",
        w.owner
    )
}

/// Whether a reading holds no web area that's still empty.
fn has_page(roots: &[Node]) -> bool {
    fn empty_page(n: &Node) -> bool {
        (n.role == "web area" && n.children.is_empty()) || n.children.iter().any(empty_page)
    }
    !roots.is_empty() && !roots.iter().any(empty_page)
}

/// One bounded reading of a tree.
struct Scan<'a> {
    ax: &'a Ax,
    origin: Option<(f64, f64)>,
    left: usize,
    deadline: Instant,
    max_depth: usize,
    /// Why some of the tree wasn't read.
    cut: Option<&'static str>,
    /// Nothing more is read (out of elements or time).
    stopped: bool,
    /// Words to look for in the rows of lists that don't show (`Reading::find`).
    find: Option<String>,
    /// Called every `BETWEEN` or so while it reads, and when.
    between: &'a mut dyn FnMut(),
    called: Instant,
    /// Lists' rows are read too.
    rows: bool,
}

impl Scan<'_> {
    fn walk(&mut self, el: &CFType, place: &mut Vec<usize>) -> Option<Node> {
        if self.called.elapsed() >= BETWEEN {
            (self.between)();
            self.called = Instant::now();
        }
        if self.left == 0 {
            self.cut
                .get_or_insert("it has more elements than are read at once");
            self.stopped = true;
        } else if Instant::now() >= self.deadline {
            self.cut.get_or_insert("its app was slow to answer");
            self.stopped = true;
        }
        if self.stopped {
            return None;
        }
        self.left -= 1;
        let raw = match read(el) {
            Ok(raw) => raw,
            // Each further element could take as long: what's read so far is what there is.
            Err(CANNOT_COMPLETE) => {
                self.cut.get_or_insert("its app stopped answering");
                self.stopped = true;
                return None;
            }
            Err(_) => return None,
        };
        // A scroll bar with nothing to scroll says nothing; a ruler's marks are no controls; a
        // menu item with no title is a separator.
        if matches!(raw.role.as_str(), "AXScrollBar" if raw.enabled == Some(false))
            || raw.role == "AXRulerMarker"
            || (raw.role == "AXMenuItem" && raw.title.is_empty())
            || (raw.role == "AXRow" && !self.rows)
        {
            return None;
        }
        let mut node = self.ax.node(el, &raw, self.origin, place, false);
        // A scroll bar is said in one line; its arrows and thumb aren't read.
        if raw.role == "AXScrollBar" {
            return Some(node);
        }
        if place.len() > self.max_depth {
            self.cut.get_or_insert("it nests deeper than is read");
            return Some(node);
        }
        let list = matches!(raw.role.as_str(), "AXTable" | "AXOutline");
        for (i, child) in children_of(el, raw).iter().enumerate() {
            if self.stopped {
                break;
            }
            place.push(i);
            node.children.extend(self.walk(child, place));
            place.pop();
        }
        if list && self.rows {
            self.unseen_rows(el, &mut node, place);
        }
        Some(node)
    }

    /// Of a list that holds more rows than show: how many, as a hint, and the ones that don't
    /// show whose words contain what's looked for.
    fn unseen_rows(&mut self, el: &CFType, node: &mut Node, place: &mut Vec<usize>) {
        let shown = node.children.iter().filter(|n| n.role == "row").count();
        let Some(all) = count(el, "AXRows").filter(|all| *all > shown) else {
            return;
        };
        node.hint = Some(format!(
            "{shown} of {all} rows show; filter finds the others"
        ));
        let Some(wanted) = self.find.take().filter(|_| !self.stopped) else {
            return;
        };
        // Rows are searched on a bound of their own: running out of it says nothing about the
        // rest of the window.
        let (left, deadline) = (self.left, self.deadline);
        let began = Instant::now();
        self.deadline = began + SEARCH;
        self.left = usize::MAX;
        let showing: HashSet<u64> = node.children.iter().filter_map(|n| n.identity).collect();
        let rows = attribute(el, "AXRows")
            .map(|v| elements_in(&v))
            .unwrap_or_default();
        let mut found = 0;
        for (i, row) in rows.iter().enumerate() {
            if self.stopped {
                break;
            }
            place.push(UNSEEN + i);
            let read = self.walk(row, place);
            place.pop();
            let read = read.filter(|n| {
                n.identity.is_none_or(|id| !showing.contains(&id))
                    && crate::outline::has_text(std::slice::from_ref(n), &wanted)
            });
            if read.is_some() && found == FOUND_MAX {
                self.cut = Some(
                    "more of a list's rows match than are looked up out of view; a longer filter finds fewer",
                );
                break;
            }
            found += usize::from(read.is_some());
            node.children.extend(read);
        }
        if self.stopped {
            self.cut = Some("a list was too long to search to its end");
            self.stopped = false;
        }
        (self.left, self.deadline) = (left, deadline + began.elapsed());
        self.find = Some(wanted);
    }
}

/// Whether process `pid` is an app with a Chromium renderer helper in its bundle (Chrome, Edge,
/// Brave, an Electron app): `… Helper (Renderer).app` in `Contents/Frameworks`, or in a
/// framework's `Helpers` there.
fn has_chromium_renderer(pid: i32) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    let mut buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is writable for the length passed.
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    let Ok(n) = usize::try_from(n) else {
        return false;
    };
    let exe = std::path::Path::new(std::ffi::OsStr::from_bytes(&buf[..n]));
    let Some(contents) = exe
        .ancestors()
        .find(|p| p.file_name().is_some_and(|f| f == "Contents"))
    else {
        return false;
    };
    let renderer = |dir: &std::path::Path| {
        std::fs::read_dir(dir).is_ok_and(|entries| {
            entries.flatten().any(|e| {
                e.file_name()
                    .to_string_lossy()
                    .ends_with("Helper (Renderer).app")
            })
        })
    };
    let frameworks = contents.join("Frameworks");
    renderer(&frameworks)
        || std::fs::read_dir(&frameworks).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|e| renderer(&e.path().join("Helpers")))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_that_didnt_answer_when_selected_may_have_been() {
        let row = |selected| performed(Action::Press, ACTION_UNSUPPORTED, Some(selected));
        assert_eq!(row(0), Ok(Performed::Done));
        assert_eq!(
            row(CANNOT_COMPLETE),
            Ok(Performed::Unknown("its app didn't answer in time".into()))
        );
        assert_eq!(
            row(ATTRIBUTE_UNSUPPORTED),
            Err("It has no press action of its own.".into())
        );
        assert_eq!(
            row(INVALID_ELEMENT),
            Err("It's gone from its window.".into())
        );
        assert!(matches!(
            performed(Action::Press, CANNOT_COMPLETE, None),
            Ok(Performed::Unknown(_))
        ));
    }

    #[test]
    fn roles_read_in_plain_words() {
        for (role, subrole, words) in [
            ("AXButton", "", "button"),
            ("AXButton", "AXCloseButton", "button"),
            ("AXTextField", "", "text field"),
            ("AXTextField", "AXSecureTextField", "text field"),
            ("AXTextField", "AXSearchField", "search field"),
            ("AXTextArea", "", "text area"),
            ("AXStaticText", "", "text"),
            ("AXCheckBox", "", "checkbox"),
            ("AXCheckBox", "AXSwitch", "switch"),
            ("AXRadioButton", "AXTabButton", "tab"),
            ("AXRadioButton", "", "radio button"),
            ("AXPopUpButton", "", "pop-up button"),
            ("AXMenuBarItem", "", "menu"),
            ("AXMenuItem", "", "menu item"),
            ("AXMenu", "", "group"),
            ("AXGroup", "AXLandmarkMain", "group"),
            ("AXGroup", "AXApplicationDialog", "dialog"),
            ("AXWebArea", "", "web area"),
            ("AXScrollArea", "", "scroll area"),
            ("AXDisclosureTriangle", "", "disclosure triangle"),
            ("AXUnknown", "", "unknown"),
            ("", "", "unknown"),
            ("Custom", "", "custom"),
        ] {
            assert_eq!(role_words(role, subrole), words, "{role} {subrole}");
        }
    }

    #[test]
    fn a_chromium_app_is_known_by_its_renderer_helper() {
        // This test's own process is no app at all.
        assert!(!has_chromium_renderer(std::process::id() as i32));
        assert!(!has_chromium_renderer(-1));
    }

    /// Read-only, on a real window: that its element can be made from its token alone, as for a
    /// window on another Space that its app lists nowhere. Run by hand with a window of your own
    /// (`TREK_AX_WINDOW=<pid>:<window id> cargo test -p trek-mcp by_its_token -- --ignored
    /// --nocapture`); it needs Accessibility.
    #[test]
    #[ignore]
    fn a_real_window_is_found_by_its_token() {
        let given = std::env::var("TREK_AX_WINDOW").expect("TREK_AX_WINDOW=<pid>:<window id>");
        let (pid, wid) = given.split_once(':').expect("<pid>:<window id>");
        let (pid, wid): (i32, u32) = (pid.parse().unwrap(), wid.parse().unwrap());
        let started = Instant::now();
        let el = window_by_token(pid, wid).expect("no element with that window's number");
        println!("found in {:?}", started.elapsed());
        assert_eq!(
            super::super::spaces::ax_window_number(el.as_CFTypeRef()),
            Some(wid)
        );
        let raw = read(&el).expect("the window's attributes");
        println!(
            "{} {:?}, {} children",
            raw.role,
            raw.title,
            raw.children.len()
        );
        assert_eq!(raw.role, "AXWindow");
        assert!(!raw.children.is_empty());
    }

    #[test]
    fn an_unbuilt_page_is_an_empty_web_area() {
        let web = |children: Vec<Node>| Node {
            role: "web area".into(),
            children,
            ..Node::default()
        };
        let window = |children: Vec<Node>| Node {
            role: "window".into(),
            children,
            ..Node::default()
        };
        assert!(!has_page(&[]));
        assert!(!has_page(&[window(vec![web(vec![])])]));
        assert!(has_page(&[window(vec![web(vec![Node::default()])])]));
        // A window with no web view at all has nothing to wait for.
        assert!(has_page(&[window(vec![])]));
    }
}
