//! Saved passwords in the Browser, Linux's part: how `passwords.js` gets into a page, how what it
//! says comes out, and how Trek runs a line in it. WebKitGTK's script worlds, by name.
//!
//! WebKitGTK gives a message its text and nothing else, and a page shares its message handler with
//! the popups it opened. So Trek's script says where it is and which document it is in, which only
//! that script can say (the handler is in Trek's world alone). A page alone on its handler has its
//! messages; of several, the one whose view is there and that has that document.
//!
//! A frame's script says where it is too, and which pages are around it. WebKitGTK runs nothing in
//! a frame Trek names, so a frame with a sign-in keeps a line open: a message whose reply Trek
//! holds. What Trek fills goes as that reply, which reaches the very document that asked, or, with
//! that document gone, nobody.

use super::super::{Msg, frames, webkitgtk};
use super::{HANDLER, WORLD, document_key, pages_around, tab_is_at};
use async_channel::{Receiver, Sender};
use gtk::glib;
use gtk::glib::translate::ToGlibPtr as _;
use gtk::prelude::{ObjectExt as _, ToValue as _};
use javascriptcore::ValueExt as _;
use serde_json::Value;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use webkit2gtk::{
    UserContentInjectedFrames, UserContentManager, UserContentManagerExt as _, UserScript,
    UserScriptInjectionTime, WebView, WebViewExt as _,
};
use wry::WebViewExtUnix as _;
use zeroize::Zeroizing;

/// The handler a frame's script keeps its line open on.
const LINE: &str = "trekPasswordsLine";

/// How long a frame has to fill (one that hears of it later fills nothing), and to say what came
/// of it.
const FILLS_IN: Duration = Duration::from_secs(8);
const ANSWERS_IN: Duration = Duration::from_secs(10);

/// A frame of a page, to fill in: its document's key, by which its line is found.
#[derive(Clone)]
pub struct Frame(String);

pub fn take_frame(_tab: u64, key: &str) -> Option<Frame> {
    LINES
        .with_borrow(|l| l.iter().any(|line| line.key == key))
        .then(|| Frame(key.to_string()))
}

/// WebKitGTK's reply to one message, sent once; dropped unsent, the script hears an error.
struct Reply(*mut webkit2gtk::ffi::WebKitScriptMessageReply);

impl Reply {
    /// The reply in a signal's argument.
    fn of(value: &glib::Value) -> Option<Self> {
        // SAFETY: the argument is a boxed `WebKitScriptMessageReply` (checked), alive while the
        // signal runs; the reference taken here is given back in `drop`.
        unsafe {
            let its_type = webkit2gtk::ffi::webkit_script_message_reply_get_type();
            if value.type_() != glib::translate::from_glib::<_, glib::Type>(its_type) {
                return None;
            }
            let at = glib::gobject_ffi::g_value_get_boxed(value.to_glib_none().0);
            (!at.is_null())
                .then(|| Self(webkit2gtk::ffi::webkit_script_message_reply_ref(at.cast())))
        }
    }

    fn send(self, value: &javascriptcore::Value) {
        // SAFETY: both are alive, and WebKitGTK copies the value. A reply takes one answer: with
        // this one sent, `drop` must not send its own, so the reference goes back here.
        unsafe {
            webkit2gtk::ffi::webkit_script_message_reply_return_value(
                self.0,
                value.to_glib_none().0,
            );
            webkit2gtk::ffi::webkit_script_message_reply_unref(self.0);
        }
        std::mem::forget(self);
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        // SAFETY: the reference `of` took, of a reply not sent yet.
        unsafe {
            webkit2gtk::ffi::webkit_script_message_reply_return_error_message(
                self.0,
                c"closed".as_ptr(),
            );
            webkit2gtk::ffi::webkit_script_message_reply_unref(self.0);
        }
    }
}

/// A frame's open line.
struct Line {
    key: String,
    /// The handler it is on, which its page has for as long as it's there.
    on: glib::WeakRef<UserContentManager>,
    /// What Trek sends down it, until it has; the frame opens it again with its answer.
    reply: Option<Reply>,
    context: javascriptcore::Context,
    /// Who waits for that answer.
    asked: Option<Sender<String>>,
}

/// The most documents remembered with their tab (`WHOSE`), and lines kept for a page and its popups
/// (`LINES`).
const REMEMBERED: usize = 64;

thread_local! {
    /// The frames with a sign-in, the newest last. Not dropped as Trek quits: a reply is WebKit's,
    /// which may have gone first.
    static LINES: RefCell<ManuallyDrop<VecDeque<Line>>> =
        const { RefCell::new(ManuallyDrop::new(VecDeque::new())) };
    /// Which tab a document is in, where several pages share a handler; the newest last.
    static WHOSE: RefCell<VecDeque<(String, u64)>> = const { RefCell::new(VecDeque::new()) };
}

/// Run `sources` in every document of view `wv` and of the popups its pages open, in Trek's world,
/// and hand what they say to the panel of the tab it's from.
pub fn install(wv: &wry::WebView, _tab: u64, sources: [&str; 2], _tx: Sender<Msg>) {
    let Some(manager) = wv.webview().user_content_manager() else {
        return;
    };
    // There already: a popup's page has its opener's.
    if !manager.register_script_message_handler_in_world(HANDLER, WORLD) {
        return;
    }
    manager.connect_script_message_received(Some(HANDLER), |manager, message| {
        if let Some(body) = message.js_value() {
            heard(manager, Zeroizing::new(body.to_string()));
        }
    });
    if manager.register_script_message_handler_with_reply(LINE, WORLD) {
        manager.connect_local(
            &format!("script-message-with-reply-received::{LINE}"),
            false,
            |given| {
                let manager = given
                    .first()
                    .and_then(|v| v.get::<UserContentManager>().ok());
                let body = given
                    .get(1)
                    .and_then(|v| v.get::<javascriptcore::Value>().ok());
                let reply = given.get(2).and_then(Reply::of);
                if let (Some(manager), Some(body), Some(reply)) = (manager, body, reply) {
                    opened(&manager, &body, reply);
                }
                Some(true.to_value())
            },
        );
    }
    for source in sources {
        manager.add_script(&UserScript::for_world(
            source,
            UserContentInjectedFrames::AllFrames,
            UserScriptInjectionTime::Start,
            WORLD,
            &[],
            &[],
        ));
    }
}

/// A page that may have sent a message.
struct Page {
    tab: u64,
    view: WebView,
    tx: Sender<Msg>,
}

fn heard(manager: &UserContentManager, body: Zeroizing<String>) {
    if body.len() > 64 * 1024 {
        return;
    }
    let Ok(said) = serde_json::from_str::<Value>(&body) else {
        return;
    };
    let pages = webkitgtk::pages_on(manager);
    if let (Some(at), Some(frame)) = (said["at"].as_str(), document_key(&said["frame"])) {
        return frame_heard(&pages, &said, at, frame, &body);
    }
    let (Some(at), Some(document)) = (said["at"].as_str(), document_key(&said["document"])) else {
        return;
    };
    let alone = pages.len() == 1;
    // The pages that are where the script says it is, by WebKitGTK's own account.
    let there: Vec<Page> = pages
        .into_iter()
        .filter(|(.., page, _)| super::tab_is_at(page, at))
        .map(|(tab, view, _, tx)| Page { tab, view, tx })
        .collect();
    let origin = at.to_string();
    let known = WHOSE.with_borrow(|w| w.iter().find(|(d, _)| *d == document).map(|(_, t)| *t));
    if alone || known.is_some() {
        let its = there.iter().find(|p| alone || Some(p.tab) == known);
        return its
            .into_iter()
            .for_each(|p| hand_over(p, origin.clone(), body.clone()));
    }
    // One of several, which needn't be there itself (a `blob:` page has its maker's origin): the
    // one whose document it is says so.
    for page in there {
        let (origin, body, document) = (origin.clone(), body.clone(), document.clone());
        let args = [("d", document.as_str())];
        let answer = run(
            &page.view,
            "return globalThis.__trekIs ? globalThis.__trekIs(d) : 'no';",
            &args,
        );
        glib::MainContext::default().spawn_local(async move {
            if answer.recv().await.as_deref() != Ok("yes") {
                return;
            }
            WHOSE.with_borrow_mut(|w| {
                w.retain(|(d, _)| *d != document);
                if w.len() >= REMEMBERED {
                    w.pop_front();
                }
                w.push_back((document, page.tab));
            });
            // It may have gone on to another site meanwhile.
            if super::tab_is_at(&webkitgtk::address(page.tab), &origin) {
                hand_over(&page, origin, body);
            }
        });
    }
}

/// A frame at `origin` said `said`: told to the page it is in, if only one could be.
fn frame_heard(
    pages: &[(u64, WebView, String, Sender<Msg>)],
    said: &Value,
    origin: &str,
    frame: String,
    body: &Zeroizing<String>,
) {
    if said["kind"].as_str() == Some("gone") {
        LINES.with_borrow_mut(|l| l.retain(|line| line.key != frame));
    }
    let Some(around) = said["ancestors"]
        .as_array()
        .and_then(|a| a.last()?.as_str())
    else {
        return;
    };
    let tell = |tab: u64, tx: &Sender<Msg>, body: Zeroizing<String>| {
        let _ = tx.try_send(Msg::Password {
            tab,
            origin: origin.to_string(),
            frame: Some(frame.clone()),
            body,
        });
    };
    // A popup's first, blank page has the origin of whatever opened it: not known here.
    let addresses: Vec<&str> = pages
        .iter()
        .map(|(tab, _, at, _)| match webkitgtk::has_loaded(*tab) {
            true => at.as_str(),
            false => "",
        })
        .collect();
    let could = pages_around(around, &addresses);
    if let [i] = could[..] {
        if tab_is_at(addresses[i], around) {
            tell(pages[i].0, &pages[i].3, body.clone());
        }
        return;
    }
    if said["kind"].as_str() != Some("fields") || could.is_empty() {
        return;
    }
    // One of several. What Trek filled there counts in each; the rest is asked for again, until
    // the others have gone.
    if said["filled"].as_bool() == Some(true) {
        let mut said = said.clone();
        said["password"] = false.into();
        said["username"] = false.into();
        for i in could {
            tell(pages[i].0, &pages[i].3, Zeroizing::new(said.to_string()));
        }
    }
    let _ = send_down(&frame, &serde_json::json!({ "again": true }), None);
}

/// A frame's script opened its line, with what came of the last fill sent down it.
fn opened(manager: &UserContentManager, body: &javascriptcore::Value, reply: Reply) {
    let said: Value = serde_json::from_str(&body.to_string()).unwrap_or_default();
    let (Some(key), Some(context)) = (document_key(&said["frame"]), body.context()) else {
        return;
    };
    LINES.with_borrow_mut(|lines| {
        let before = lines.iter().position(|l| l.key == key);
        if let Some(asked) = before.and_then(|i| lines.remove(i)).and_then(|l| l.asked) {
            let _ = asked.try_send(said["answer"].as_str().unwrap_or_default().to_string());
        }
        // Closed pages' go, and a page with too many loses its own, but for one being filled.
        lines.retain(|l| {
            l.on.upgrade()
                .is_some_and(|m| !webkitgtk::pages_on(&m).is_empty())
        });
        let its = |l: &Line| l.on.upgrade().as_ref() == Some(manager);
        if lines.iter().filter(|l| its(l)).count() >= REMEMBERED
            && let Some(i) = lines.iter().position(|l| its(l) && l.asked.is_none())
        {
            lines.remove(i);
        }
        lines.push_back(Line {
            key,
            on: glib::object::ObjectExt::downgrade(manager),
            reply: Some(reply),
            context,
            asked: None,
        });
    });
}

/// Send `args` down `frame`'s line, for its script to fill with; its answer ("" when the frame has
/// gone, or says nothing).
fn down_the_line(frame: &Frame, args: &[(&str, &str)]) -> Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let mut fill: serde_json::Map<String, Value> = args
        .iter()
        .map(|(name, value)| (name.to_string(), Value::from(*value)))
        .collect();
    let until = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        + FILLS_IN;
    fill.insert("until".into(), (until.as_millis() as u64).into());
    if send_down(&frame.0, &Value::Object(fill), Some(tx.clone())) {
        // After the answer this says nothing: the one who asked has it.
        glib::timeout_add_local_once(ANSWERS_IN, move || {
            let _ = tx.try_send(String::new());
        });
    } else {
        let _ = tx.try_send(String::new());
    }
    rx
}

/// Send `what` down the line of the frame whose document's key is `key`, for `asked` to hear its
/// answer. Whether there was a line open.
fn send_down(key: &str, what: &Value, asked: Option<Sender<String>>) -> bool {
    let line = LINES.with_borrow_mut(|lines| {
        let line = lines.iter_mut().find(|l| l.key == key)?;
        let reply = line.reply.take()?;
        line.asked = asked;
        Some((reply, line.context.clone()))
    });
    let Some((reply, context)) = line else {
        return false;
    };
    let text = Zeroizing::new(what.to_string());
    reply.send(&javascriptcore::Value::new_string(&context, Some(&text)));
    true
}

fn hand_over(page: &Page, origin: String, body: Zeroizing<String>) {
    let _ = page.tx.try_send(Msg::Password {
        tab: page.tab,
        origin,
        frame: None,
        body,
    });
}

/// Run `script` (with `args` as its named arguments) in Trek's passwords world of the page's own
/// document; its answer as text ("" when there was none). A frame is only ever filled: it gets the
/// arguments, and its own script fills with them (`passwords.js`).
pub fn in_world(
    wv: &wry::WebView,
    frame: Option<&Frame>,
    script: &str,
    args: &[(&str, &str)],
) -> Receiver<String> {
    match frame {
        Some(frame) => down_the_line(frame, args),
        None => run(&wv.webview(), script, args),
    }
}

fn run(view: &WebView, script: &str, args: &[(&str, &str)]) -> Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let named = glib::VariantDict::new(None);
    for (name, value) in args {
        named.insert(name, value);
    }
    view.call_async_javascript_function(
        script,
        Some(&named.end()),
        Some(WORLD),
        None,
        None::<&gtk::gio::Cancellable>,
        move |answer| {
            let text = answer.ok().filter(|v| v.is_string());
            let _ = tx.try_send(text.map(|v| v.to_str().to_string()).unwrap_or_default());
        },
    );
    rx
}

pub fn in_agents_frame(
    _wv: &wry::WebView,
    _frame: &frames::Frame,
    _script: &str,
    _args: &[(&str, &str)],
) -> Receiver<String> {
    let (tx, rx) = async_channel::bounded(1);
    let _ = tx.try_send(String::new());
    rx
}
