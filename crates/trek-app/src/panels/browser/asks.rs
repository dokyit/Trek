//! What a page asks of the user and how the Browser words it, with no web view: the bar above a
//! page (a JavaScript `alert`/`confirm`/`prompt`, camera, microphone and location, a link only
//! another app opens), what Trek answers for an agent at work, which addresses the view loads
//! itself and which go to the system, what a failed load says, and how big a popup's sheet is.
//! `webkit.rs` feeds these from WebKit's delegates (macOS), `webview2.rs` from WebView2's events
//! (Windows), `webkitgtk.rs` from WebKitGTK's signals (Linux); the panel shows them.

// Elsewhere nothing constructs these.
#![cfg_attr(
    not(any(target_os = "macos", target_os = "linux", windows)),
    allow(dead_code)
)]

use trek_i18n::{Said, said, t};

/// Something a page waits on the user for, shown in a bar above it until answered.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// WebKit's handler waiting for the answer (`webkit::answer`); 0 for asks only Trek acts on.
    pub id: u64,
    pub tab: u64,
    /// The site asking (its host), as the bar names it: a frame's, when one asks.
    pub site: String,
    /// The site its tab showed as it asked, which says when the question ends (`ends_on`).
    pub shown: String,
    pub kind: AskKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AskKind {
    Alert(String),
    Confirm(String),
    Prompt {
        message: String,
        default: String,
    },
    Camera,
    Microphone,
    CameraAndMicrophone,
    Location,
    /// Open `url` in the app that takes its scheme (`app`: that app's name; `None`: no app on this
    /// computer does).
    OpenApp {
        url: String,
        app: Option<String>,
    },
    /// Show `url`, a file of this computer's the page tried to go to (`file_gate.rs`): Trek
    /// stopped it, and loads it only on the user's yes.
    OpenFile {
        url: String,
    },
}

/// The bar's height, whatever it says. The page's view is laid out under the bar, so a page
/// can measure how tall it is: one height for every request means the measurement says only
/// that a request is on the bar, which the page that made it knows already, and never whether
/// Trek keeps a passkey for it.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub(super) const BAR_HEIGHT: f32 = 104.;

/// How long a question's buttons ignore clicks after what's asked there changes.
pub(super) const BAR_SETTLES: std::time::Duration = std::time::Duration::from_millis(400);

/// What stands above the page, top to bottom: each thing moves the buttons under it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Above {
    /// A strip that asks nothing (the picker's hint, an agent at work).
    Strip(&'static str),
    /// An extension's request (`browser_extensions::prompt_strips`).
    Extension(u64),
    Ask(Ask),
    /// The passkey or password bar: since when it asks what it does, and its buttons.
    #[cfg_attr(windows, allow(dead_code))]
    Keys(std::time::Instant, usize),
}

/// The questions in one place, top to bottom, as last drawn, and since when each has been where it
/// is. One takes a click once it has been there for `BAR_SETTLES`, so one that has just come, or
/// taken another's place, isn't answered by a click meant for what was there.
#[derive(Debug)]
pub(crate) struct Settling<T>(Vec<(T, std::time::Instant)>);

impl<T> Default for Settling<T> {
    fn default() -> Self {
        Self(vec![])
    }
}

impl<T: PartialEq> Settling<T> {
    /// `questions` are drawn at `now`: the wait starts again from the first that isn't what was
    /// there before (what's above it hasn't moved). Whether any did.
    pub(crate) fn draw(&mut self, questions: Vec<T>, now: std::time::Instant) -> bool {
        let same = self
            .0
            .iter()
            .zip(&questions)
            .take_while(|((was, _), is)| was == *is)
            .count();
        let changed = same != self.0.len() || same != questions.len();
        self.0.truncate(same);
        self.0
            .extend(questions.into_iter().skip(same).map(|q| (q, now)));
        changed
    }

    /// One was answered, or they were out of sight: the wait starts as they're next drawn.
    pub(crate) fn restart(&mut self) {
        self.0.clear();
    }

    /// Whether a click at `now` answers `question`: it's drawn, and has been there long enough.
    pub(crate) fn takes_click(&self, question: &T, now: std::time::Instant) -> bool {
        self.0.iter().any(|(drawn, since)| {
            drawn == question && now.saturating_duration_since(*since) >= BAR_SETTLES
        })
    }
}

impl AskKind {
    /// An address the page wanted opened elsewhere: Trek stopped it, and the page waits for nothing.
    pub fn is_link(&self) -> bool {
        matches!(self, Self::OpenApp { .. } | Self::OpenFile { .. })
    }
}

/// The user's answer: the bar's main button (OK, Allow, Open), the other one (Cancel, Don't
/// Allow, or the bar dismissed), or a `prompt`'s text.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    Yes,
    No,
    Text(String),
}

impl Ask {
    /// Whether the question is over once its tab shows another page, on `site`. An address
    /// handed elsewhere stays the user's to answer while the tab is on the site it was on then (a
    /// page often goes on by itself behind that question, or behind its frame's).
    pub fn ends_on(&self, site: &str) -> bool {
        // `app.example.com` and `example.com` are one site here.
        let within = |a: &str, b: &str| a.strip_suffix(b).is_some_and(|sub| sub.ends_with('.'));
        let same = self.shown == site || within(&self.shown, site) || within(site, &self.shown);
        !self.kind.is_link() || site.is_empty() || self.shown.is_empty() || !same
    }

    /// The bar's line.
    pub fn headline(&self) -> String {
        let site = if self.site.is_empty() {
            t!("browser-ask-this-page")
        } else {
            self.site.clone()
        };
        match &self.kind {
            AskKind::Alert(_) | AskKind::Confirm(_) | AskKind::Prompt { .. } => {
                t!("browser-ask-says", site = site)
            }
            AskKind::Camera => t!("browser-ask-camera", site = site),
            AskKind::Microphone => t!("browser-ask-microphone", site = site),
            AskKind::CameraAndMicrophone => t!("browser-ask-camera-microphone", site = site),
            AskKind::Location => t!("browser-ask-location", site = site),
            AskKind::OpenApp { app: Some(app), .. } => {
                t!("browser-ask-app", site = site, app = app)
            }
            AskKind::OpenApp { url, app: None } => t!(
                "browser-ask-no-app",
                site = site,
                scheme = scheme_of(url).unwrap_or("custom")
            ),
            AskKind::OpenFile { url } => t!(
                "browser-ask-file",
                site = site,
                file = super::file_gate::shown(url)
            ),
        }
    }

    /// The page's own words, under the headline (dialogs only).
    pub fn message(&self) -> Option<&str> {
        match &self.kind {
            AskKind::Alert(m) | AskKind::Confirm(m) | AskKind::Prompt { message: m, .. } => {
                Some(m.as_str())
            }
            _ => None,
        }
    }

    /// The bar's buttons: the one that says no (if any), and the one that says yes.
    pub fn buttons(&self) -> (Option<String>, String) {
        let ok = || t!("settings-shortcuts-refused-ok");
        let cancel = || Some(t!("connections-cancel"));
        match &self.kind {
            AskKind::Alert(_) | AskKind::OpenApp { app: None, .. } => (None, ok()),
            AskKind::Confirm(_) | AskKind::Prompt { .. } => (cancel(), ok()),
            AskKind::OpenApp { .. } | AskKind::OpenFile { .. } => (cancel(), t!("palette-open")),
            _ => (Some(t!("browser-ask-deny")), t!("rules-allow")),
        }
    }

    /// Whether the page's script is stopped until it's answered (a dialog is; a permission
    /// request or a link isn't).
    pub fn blocks_page(&self) -> bool {
        matches!(
            self.kind,
            AskKind::Alert(_) | AskKind::Confirm(_) | AskKind::Prompt { .. }
        )
    }

    /// What Trek answers while an agent drives the Browser, which can't answer a page's dialog
    /// itself (the page runs nothing, the agent's own scripts included, until it's answered): OK
    /// to an `alert`, Cancel to a `confirm` or `prompt`, as browser drivers do, and what the agent
    /// is told of it. `None` for what doesn't hold the page (a permission, a link): that waits on
    /// the bar for the user.
    pub fn for_agent(&self) -> Option<(Reply, String)> {
        if !self.blocks_page() {
            return None;
        }
        let alert = matches!(self.kind, AskKind::Alert(_));
        let told = format!(
            "The page showed a dialog (\"{}\"), which Trek {}: agents can't answer page dialogs.",
            self.message().unwrap_or_default(),
            if alert { "closed" } else { "cancelled" }
        );
        Some((if alert { Reply::Yes } else { Reply::No }, told))
    }
}

impl AskKind {
    /// Two of a site's asks the bar puts as one: camera and microphone together. WebKit asks for
    /// both at once; WebView2 asks for each, one right after the other.
    #[cfg_attr(not(windows), allow(dead_code))] // WebKit's come joined already.
    pub fn joined(&self, other: &AskKind) -> Option<AskKind> {
        match (self, other) {
            (AskKind::Camera, AskKind::Microphone) | (AskKind::Microphone, AskKind::Camera) => {
                Some(AskKind::CameraAndMicrophone)
            }
            _ => None,
        }
    }
}

/// The site a page at `url` is on, as the bar names it: its host, with its port when that isn't
/// its scheme's own, or its scheme where it has no host (`file`, `data`). What WebKit's security
/// origins give the Mac's bar, from the address WebView2 hands over.
#[cfg_attr(not(windows), allow(dead_code))] // WebKit hands over origins.
pub fn site_of_url(url: &str) -> String {
    let Some(scheme) = scheme_of(url) else {
        return String::new();
    };
    let rest = &url[scheme.len() + 1..];
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest
        .strip_prefix("//")
        .and_then(|r| r.split(['/', '?', '#']).next())
        .unwrap_or("");
    let authority = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    // The port: digits after the last colon, outside an IPv6 address's brackets.
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port))
            if port.bytes().all(|b| b.is_ascii_digit())
                && (!host.contains(':') || host.ends_with(']')) =>
        {
            (host, port)
        }
        _ => (authority, ""),
    };
    if host.is_empty() {
        return scheme;
    }
    let own = match scheme.as_str() {
        "http" | "ws" => "80",
        "https" | "wss" => "443",
        _ => "",
    };
    let host = host.to_ascii_lowercase();
    if port.is_empty() || port == own {
        host
    } else {
        format!("{host}:{port}")
    }
}

/// Where an address goes when a page navigates to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// The view loads it (the web, Trek's own pages, what WebKit shows itself).
    View,
    /// Another app takes it (`mailto:`, `zoommtg:`, `x-apple…`, a `trek://` link to the app).
    App,
}

/// The scheme of `url`, lowercase-insensitive as typed (`None` for an address without one).
pub fn scheme_of(url: &str) -> Option<&str> {
    let (scheme, _) = url.split_once(':')?;
    let ok = !scheme.is_empty()
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    ok.then_some(scheme)
}

/// Whether the view loads `url` or hands it to the system, by its scheme. Unknown schemes go to
/// the system: WebKit can't show them (`webkit.rs` asks WebKit too, for one it handles that this
/// list doesn't name). `trek://newtab/…` is the Browser's own page; any other `trek://` address
/// is a link into Trek itself, which the system routes to the app.
pub fn link_kind(url: &str) -> LinkKind {
    let Some(scheme) = scheme_of(url) else {
        return LinkKind::View;
    };
    let scheme = scheme.to_ascii_lowercase();
    if scheme == "trek" {
        let rest = &url["trek:".len()..];
        let host = rest
            .trim_start_matches('/')
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("");
        return if host.eq_ignore_ascii_case("newtab") {
            LinkKind::View
        } else {
            LinkKind::App
        };
    }
    const VIEW: [&str; 11] = [
        "http",
        "https",
        "about",
        "data",
        "blob",
        "file",
        "javascript",
        "ws",
        "wss",
        "applewebdata",
        // An extension's own pages, and its frames in a site's page (Bitwarden's list of logins).
        "chrome-extension",
    ];
    if VIEW.contains(&scheme.as_str())
        || scheme.starts_with("webkit-")
        || scheme.starts_with("x-apple-ql-")
    {
        LinkKind::View
    } else {
        LinkKind::App
    }
}

/// Failures Trek itself stops a load for (`webkit.rs`), in `load_failure`'s terms.
pub const TREK_DOMAIN: &str = "TrekBrowser";
/// The tab's view holds more scripts and style sheets than WebKit can send a new web process
/// (`webkit::content_ports`).
pub const TOO_MUCH_CONTENT: i64 = 1;

/// The heading of the page shown when a load fails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heading {
    Reach,
    Open,
    Secure,
    /// The page's process ended (it crashed, or used too much memory), more than once.
    Crashed,
}

impl Heading {
    pub fn title(self) -> String {
        match self {
            Heading::Reach => t!("browser-error-reach"),
            Heading::Open => t!("browser-error-open"),
            Heading::Secure => t!("browser-error-secure"),
            Heading::Crashed => t!("browser-error-crashed"),
        }
    }

    /// The heading made short, for the page's tab.
    pub fn tab(self) -> Said {
        match self {
            Heading::Reach => said!("browser-error-reach-tab"),
            Heading::Open => said!("browser-error-open-tab"),
            Heading::Secure => said!("browser-error-secure"),
            Heading::Crashed => said!("browser-error-crashed"),
        }
    }
}

/// What the error page says when a load fails, in Trek's words: a heading and why. `None` for
/// the failures that aren't (a load the user stopped or another one replaced, one that became a
/// download or went to another app).
pub fn load_failure(domain: &str, code: i64, url: &str) -> Option<(Heading, String)> {
    let host = super::host_of(url).unwrap_or_else(|| url.to_string());
    // A port browsers keep pages off stops the load before it starts: WebKit says "restricted
    // port" (103), and WebView2 shows its own page with a status it calls unknown. Said as that,
    // not as a server that isn't running: one could be, and the browser still wouldn't go.
    if let Some(port) = restricted_port(url)
        && matches!(
            (domain, code),
            ("WebKitErrorDomain", 103) | (WEBVIEW2, UNEXPLAINED)
        )
    {
        return Some((
            Heading::Open,
            t!("browser-error-port", port = port.to_string()),
        ));
    }
    let words = match (domain, code) {
        // Cancelled (a newer load, Stop), and WebKit's "frame load interrupted" (a download, a
        // link handed to another app, a policy that said no).
        ("NSURLErrorDomain", -999) | ("WebKitErrorDomain", 102) => return None,
        // A plug-in took over the load: the page is showing.
        ("WebKitErrorDomain", 204) => return None,
        // WebView2's COREWEBVIEW2_WEB_ERROR_STATUS (Windows, `WEBVIEW2`). Cancelled (a newer
        // load, Stop, a download, a link handed to an app) isn't a failure; nor is "unknown",
        // which is what a page the server answered with a 4xx or 5xx gets: that page shows.
        (WEBVIEW2, 14) | (WEBVIEW2, 0) => return None,
        (WEBVIEW2, 13) | ("NSURLErrorDomain", -1003) => {
            (Heading::Reach, t!("browser-error-not-found", host = host))
        }
        (WEBVIEW2, 12) | (WEBVIEW2, 6) | ("NSURLErrorDomain", -1004) => {
            (Heading::Reach, t!("browser-error-refused", host = host))
        }
        (WEBVIEW2, UNEXPLAINED) => (Heading::Reach, t!("browser-error-unreached", host = host)),
        (WEBVIEW2, 7) | ("NSURLErrorDomain", -1001) => {
            (Heading::Reach, t!("browser-error-slow", host = host))
        }
        (WEBVIEW2, 9) | (WEBVIEW2, 10) | ("NSURLErrorDomain", -1005) => {
            (Heading::Reach, t!("browser-error-lost"))
        }
        (WEBVIEW2, 11) | ("NSURLErrorDomain", -1009) | ("NSURLErrorDomain", -1020) => {
            (Heading::Reach, t!("browser-error-offline"))
        }
        (WEBVIEW2, 1) | (WEBVIEW2, 4) | (WEBVIEW2, 5) => (
            Heading::Secure,
            t!("browser-error-certificate", host = host, browser = "Edge"),
        ),
        ("NSURLErrorDomain", -1202) | ("NSURLErrorDomain", -1203) | ("NSURLErrorDomain", -1204) => {
            (
                Heading::Secure,
                t!("browser-error-certificate", host = host, browser = "Safari"),
            )
        }
        (WEBVIEW2, 2) | ("NSURLErrorDomain", -1201) => (
            Heading::Secure,
            t!("browser-error-certificate-date", host = host),
        ),
        (WEBVIEW2, 3) => (Heading::Secure, t!("browser-error-no-tls", host = host)),
        ("NSURLErrorDomain", c) if (-1206..=-1200).contains(&c) || c == -9806 || c == -9802 => {
            (Heading::Secure, t!("browser-error-no-tls", host = host))
        }
        (WEBVIEW2, 8) | ("NSURLErrorDomain", -1011) | ("NSURLErrorDomain", -1017) => {
            (Heading::Reach, t!("browser-error-unreadable", host = host))
        }
        (WEBVIEW2, 15) | ("NSURLErrorDomain", -1007) => {
            (Heading::Open, t!("browser-error-redirects", host = host))
        }
        (WEBVIEW2, 17) | (WEBVIEW2, 18) => {
            (Heading::Open, t!("browser-error-sign-in", host = host))
        }
        ("NSURLErrorDomain", -1022) => (Heading::Open, t!("browser-error-plain", host = host)),
        ("NSURLErrorDomain", -1100) => (Heading::Open, t!("browser-error-no-file")),
        ("NSURLErrorDomain", -1002) | ("WebKitErrorDomain", 101) => (
            Heading::Open,
            match scheme_of(url) {
                Some(scheme) => t!("browser-error-scheme", scheme = scheme),
                None => t!("browser-error-forbidden"),
            },
        ),
        ("WebKitErrorDomain", 100) => (Heading::Open, t!("browser-error-kind")),
        // WebKit's "restricted port" for an address it won't go to otherwise (a redirect to a
        // data: or about: address, an address it keeps pages off).
        ("WebKitErrorDomain", 103) => (Heading::Open, t!("browser-error-forbidden")),
        (TREK_DOMAIN, TOO_MUCH_CONTENT) => (Heading::Open, t!("browser-error-scripts")),
        ("WebKitErrorDomain", 104) => (Heading::Open, t!("browser-error-blocked")),
        _ => (
            Heading::Reach,
            t!("browser-error-other", error = format!("{domain} {code}")),
        ),
    };
    Some(words)
}

/// The error domain `load_failure` reads WebView2's failures under (Windows): its
/// `COREWEBVIEW2_WEB_ERROR_STATUS` is the code.
pub const WEBVIEW2: &str = "WebView2";

/// WebView2 put up its own error page and called the failure "unknown" (it does for a refused
/// connection). Not one of its codes: Trek's, so the page can say what it can.
pub const UNEXPLAINED: i64 = -1;

/// The ports browsers keep pages off, from the Fetch standard's list (with 0), which WebView2
/// keeps as it is (Chromium's `kRestrictedPorts`) and WebKit with `WEBKIT_ALSO` (WTF's
/// `portAllowed`). Sorted, for the search.
const RESTRICTED_PORTS: [u16; 81] = [
    0, 1, 7, 9, 11, 13, 15, 17, 19, 20, 21, 22, 23, 25, 37, 42, 43, 53, 69, 77, 79, 87, 95, 101,
    102, 103, 104, 109, 110, 111, 113, 115, 117, 119, 123, 135, 137, 139, 143, 161, 179, 389, 427,
    465, 512, 513, 514, 515, 526, 530, 531, 532, 540, 548, 554, 556, 563, 587, 601, 636, 989, 990,
    993, 995, 1719, 1720, 1723, 2049, 3659, 4045, 5060, 5061, 6000, 6566, 6665, 6666, 6667, 6668,
    6669, 6697, 10080,
];

/// Two more WebKit keeps pages off (ManageSieve, IRC over TLS): Apple's additions.
const WEBKIT_ALSO: [u16; 2] = [4190, 6679];

/// The port `url` names when it's one this platform's browser keeps pages off
/// (`RESTRICTED_PORTS`): a load there stops before it starts. Web addresses only: a file's port
/// means nothing, and another scheme is another app's.
pub fn restricted_port(url: &str) -> Option<u16> {
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    // An IPv6 address's colons are inside its brackets.
    let after = match host.strip_prefix('[') {
        Some(v6) => v6.split_once(']')?.1,
        None => host.find(':').map_or("", |at| &host[at..]),
    };
    let port: u16 = after.strip_prefix(':')?.parse().ok()?;
    let restricted = RESTRICTED_PORTS.binary_search(&port).is_ok()
        || cfg!(target_os = "macos") && WEBKIT_ALSO.contains(&port);
    restricted.then_some(port)
}

/// The page area a popup's sheet takes: the size the page asked for (`window.open`'s `width`
/// and `height`), never past the panel's area less a margin, and never too small to use.
pub fn sheet_size(asked: (f64, f64), area: (f64, f64)) -> (f64, f64) {
    const MARGIN: f64 = 24.;
    const HEADER: f64 = 36.;
    let max_w = (area.0 - 2. * MARGIN).max(1.);
    let max_h = (area.1 - 2. * MARGIN - HEADER).max(1.);
    let fit = |want: f64, max: f64, min: f64| {
        let want = if want.is_finite() && want > 0. {
            want
        } else {
            max
        };
        want.max(min.min(max)).min(max)
    };
    (fit(asked.0, max_w, 320.), fit(asked.1, max_h, 240.))
}

/// The file name of a download, as Trek names it in a toast.
pub fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_takes_a_click_once_it_has_been_there_a_moment() {
        use super::{Above, BAR_SETTLES, Settling};
        use std::time::{Duration, Instant};
        let ask = |id, kind| {
            let (tab, site) = (1, "a.dev".to_string());
            Above::Ask(Ask {
                id,
                tab,
                shown: site.clone(),
                site,
                kind,
            })
        };
        let (place, camera) = (ask(1, AskKind::Location), ask(2, AskKind::Camera));
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let moment = BAR_SETTLES.as_millis() as u64;
        let mut above = Settling::default();
        // Not drawn yet.
        assert!(!above.takes_click(&place, at(0)));
        above.draw(vec![place.clone()], at(0));
        assert!(!above.takes_click(&place, at(moment - 1)));
        // Drawn again as it was: the wait goes on.
        above.draw(vec![place.clone()], at(moment - 1));
        assert!(above.takes_click(&place, at(moment)));
        assert!(!above.takes_click(&camera, at(moment)));
        // Answered: the next click of a double-click does nothing, before the next question is
        // drawn and after.
        above.restart();
        assert!(!above.takes_click(&place, at(moment + 1)));
        above.draw(vec![camera.clone()], at(moment + 20));
        assert!(!above.takes_click(&camera, at(moment + 150)));
        assert!(above.takes_click(&camera, at(2 * moment + 20)));
        // One that takes another's place waits, whatever kinds they are, and so does one that a
        // strip above it moved.
        let mut now = 10 * moment;
        for drawn in [
            vec![Above::Extension(1), Above::Extension(2)],
            vec![Above::Extension(2)],
            vec![Above::Extension(2), place.clone()],
            vec![place.clone()],
            vec![Above::Strip("agent"), place.clone()],
            vec![Above::Keys(at(0), 1)],
            vec![Above::Keys(at(5), 1)],
            vec![Above::Keys(at(5), 2)],
        ] {
            let last = drawn.last().unwrap().clone();
            above.draw(drawn, at(now));
            assert!(!above.takes_click(&last, at(now + moment - 1)), "{last:?}");
            assert!(above.takes_click(&last, at(now + moment)), "{last:?}");
            now += 2 * moment;
        }
        // What comes and goes under one leaves its buttons where they are: it goes on settling.
        above.draw(vec![place.clone()], at(now));
        for step in 1..8 {
            let mut drawn = vec![place.clone()];
            drawn.extend((step % 2 == 0).then_some(Above::Keys(at(step), 1)));
            above.draw(drawn, at(now + step * moment / 4));
        }
        assert!(above.takes_click(&place, at(now + moment)));
    }

    #[test]
    fn web_addresses_load_in_the_view_and_others_go_to_their_app() {
        for url in [
            "https://accounts.google.com/gsi/transform",
            "http://localhost:3000",
            "about:blank",
            "about:srcdoc",
            "data:text/html,hi",
            "blob:https://x.dev/1-2",
            "file:///tmp/a.html",
            "javascript:void(0)",
            "trek://newtab/",
            "TREK://NewTab/error#x",
            "webkit-pdfjs-viewer://x",
            "x-apple-ql-id://abc/x.pdf",
            "chrome-extension://abcdef/overlay/menu.html",
            "",
            "example.com",
        ] {
            assert_eq!(link_kind(url), LinkKind::View, "{url}");
        }
        for url in [
            "mailto:a@b.c",
            "tel:+15555550100",
            "zoommtg://zoom.us/join?confno=1",
            "x-apple-reminderkit://x",
            "itms-apps://apps.apple.com/app/id1",
            "trek://thread/42",
            "slack://open",
            "vscode://file/tmp/a.rs",
        ] {
            assert_eq!(link_kind(url), LinkKind::App, "{url}");
        }
    }

    #[test]
    fn a_question_ends_with_the_page_that_asked() {
        let asked = |kind| Ask {
            id: 1,
            tab: 1,
            site: "example.com".into(),
            shown: "example.com".into(),
            kind,
        };
        let page = asked(AskKind::Microphone);
        assert!(page.ends_on("example.org") && page.ends_on("example.com"));
        // The page goes on behind an app's question; another site ends it.
        let mut app = asked(AskKind::OpenApp {
            url: "zoommtg://x".into(),
            app: None,
        });
        assert!(!app.ends_on("example.com") && !app.ends_on("www2.example.com"));
        assert!(app.ends_on("notexample.com"));
        assert!(app.ends_on("example.org") && app.ends_on(""));
        // A frame's question names the frame's site, and ends with the page's.
        app.site = "frame.example.org".into();
        assert!(!app.ends_on("example.com"));
        assert!(app.ends_on("frame.example.org") && app.ends_on("example.org"));
        app.shown.clear();
        assert!(app.ends_on(""), "a page without a site is any page");
    }

    #[test]
    fn schemes_are_read_only_when_they_are_schemes() {
        assert_eq!(scheme_of("mailto:x"), Some("mailto"));
        assert_eq!(
            scheme_of("x-apple.systempreferences:"),
            Some("x-apple.systempreferences")
        );
        assert_eq!(scheme_of("localhost:3000/x"), Some("localhost"));
        assert_eq!(scheme_of("1http:x"), None);
        assert_eq!(scheme_of("no scheme"), None);
        assert_eq!(scheme_of(":x"), None);
    }

    /// WebView2's failures read as WebKit's do: the same headings and sentences for the same
    /// trouble, and no error page over a page that did load (a server's own 404) or a load that
    /// was only replaced. Pure code: the Mac's CI checks the Windows words too.
    #[test]
    fn a_failed_load_on_windows_says_why_in_trek_words() {
        let fail = |code| load_failure(WEBVIEW2, code, "https://nope.invalid/a");
        let (title, why) = fail(13).unwrap();
        assert_eq!(title, Heading::Reach);
        assert!(
            why.contains("can’t find the server at nope.invalid"),
            "{why}"
        );
        let (_, why) = load_failure(WEBVIEW2, 12, "http://localhost:5173/").unwrap();
        assert!(
            why.contains("localhost:5173") && why.contains("running"),
            "{why}"
        );
        for code in [1, 2, 3, 4, 5] {
            assert_eq!(fail(code).unwrap().0, Heading::Secure, "{code}");
        }
        assert!(fail(2).unwrap().1.contains("date and time"));
        assert!(
            fail(11)
                .unwrap()
                .1
                .contains("isn’t connected to the internet")
        );
        assert!(fail(11).unwrap().1.starts_with(char::is_uppercase));
        assert!(fail(7).unwrap().1.contains("too long"));
        assert!(fail(15).unwrap().1.contains("redirected too many times"));
        // Cancelled, and "unknown" (a server's error page, which shows): no page of Trek's.
        assert_eq!(fail(14), None);
        assert_eq!(fail(0), None);
        // "Unknown" with WebView2's own error page up still says something.
        let (title, why) = load_failure(WEBVIEW2, UNEXPLAINED, "http://127.0.0.1:39999/").unwrap();
        assert_eq!(title, Heading::Reach);
        assert!(
            why.contains("127.0.0.1:39999") && why.contains("running"),
            "{why}"
        );
        // Anything else still says something, with the code to look up.
        assert_eq!(
            fail(99).unwrap().1,
            "The load stopped with an error (WebView2 99)."
        );
        // The crash page points to a menu item both platforms have.
        let crashed = t!("browser-error-process");
        assert!(crashed.contains("default browser") && !crashed.contains("Safari"));
    }

    /// A port browsers keep pages off (9, discard) is said as that on both platforms, not as a
    /// server that isn't running: WebKit's "restricted port" and WebView2's unknown status with
    /// its own page up. Other ports, other schemes and addresses without one aren't.
    #[test]
    fn a_port_browsers_keep_pages_off_is_said_as_that() {
        for (url, port) in [
            ("http://127.0.0.1:9/", Some(9)),
            ("HTTPS://example.com:22/login", Some(22)),
            ("http://[::1]:25/", Some(25)),
            ("http://user:secret@localhost:0", Some(0)),
            ("http://localhost:09/", Some(9)),
            ("http://localhost:3000/", None),
            ("http://[::1]:8080/", None),
            ("http://[::1]/", None),
            ("http://localhost/", None),
            ("http://localhost:/", None),
            ("http://localhost:99999/", None),
            ("ftp://example.com:21/", None),
            ("file:///Users/me/a.html", None),
            ("trek://newtab", None),
        ] {
            assert_eq!(restricted_port(url), port, "{url}");
        }
        // WebKit keeps two more off; WebView2 opens them.
        assert_eq!(
            restricted_port("https://irc.example.com:6679/"),
            cfg!(target_os = "macos").then_some(6679)
        );
        for (domain, code) in [("WebKitErrorDomain", 103), (WEBVIEW2, UNEXPLAINED)] {
            let (title, why) = load_failure(domain, code, "http://127.0.0.1:9/").unwrap();
            assert_eq!(title, Heading::Open, "{domain} {code}");
            assert!(
                why.starts_with("Port 9 is kept") && why.contains("another port"),
                "{why}"
            );
        }
        // A refused connection on such a port can't happen: the words stay WebKit's own.
        let (_, why) = load_failure("NSURLErrorDomain", -1004, "http://127.0.0.1:9/").unwrap();
        assert!(why.contains("refused"), "{why}");
        // WebKit's 103 for an address it won't go to otherwise, and its content blocker's 104.
        let (_, why) = load_failure("WebKitErrorDomain", 103, "data:text/html,hi").unwrap();
        assert!(why.contains("doesn’t allow this address"), "{why}");
        let (_, why) = load_failure("WebKitErrorDomain", 104, "https://ads.example/").unwrap();
        assert!(why.contains("tracker blocker"), "{why}");
        // Trek's own stop, for a tab whose scripts WebKit can no longer hand to a new page.
        let (title, why) = load_failure(
            TREK_DOMAIN,
            TOO_MUCH_CONTENT,
            "https://accounts.google.com/",
        )
        .unwrap();
        assert_eq!(title, Heading::Open);
        assert!(why.contains("new one"), "{why}");
    }

    #[test]
    fn a_failed_load_says_why_in_trek_words() {
        let (title, why) =
            load_failure("NSURLErrorDomain", -1003, "https://nope.invalid/a").unwrap();
        assert_eq!(title, Heading::Reach);
        assert!(why.contains("nope.invalid"), "{why}");
        let (_, why) = load_failure("NSURLErrorDomain", -1004, "http://localhost:5173/").unwrap();
        assert!(
            why.contains("localhost:5173") && why.contains("running"),
            "{why}"
        );
        let (title, _) =
            load_failure("NSURLErrorDomain", -1202, "https://self-signed.badssl.com").unwrap();
        assert_eq!(title, Heading::Secure);
        let (_, why) = load_failure("WebKitErrorDomain", 101, "foo:bar").unwrap();
        assert!(why.contains("foo:"), "{why}");
        // Not failures: a load replaced or stopped, a download, a link handed to an app.
        assert_eq!(
            load_failure("NSURLErrorDomain", -999, "https://x.dev"),
            None
        );
        assert_eq!(
            load_failure("WebKitErrorDomain", 102, "https://x.dev/file.zip"),
            None
        );
        // Anything else still says something, with the code to look up.
        let (_, why) = load_failure("NSPOSIXErrorDomain", 54, "https://x.dev").unwrap();
        assert!(why.contains("NSPOSIXErrorDomain 54"), "{why}");
    }

    #[test]
    fn a_sheet_takes_the_size_asked_for_within_the_panel() {
        // Google's sign-in popup asks for 500×600; a roomy panel gives it that.
        assert_eq!(sheet_size((500., 600.), (900., 900.)), (500., 600.));
        // A narrow panel: as wide as fits, with its margins.
        assert_eq!(sheet_size((500., 600.), (400., 900.)), (352., 600.));
        // Too short: as tall as fits under the sheet's header.
        assert_eq!(sheet_size((500., 900.), (900., 500.)), (500., 416.));
        // Tiny or nonsense sizes are made usable.
        assert_eq!(sheet_size((10., 10.), (900., 900.)), (320., 240.));
        assert_eq!(sheet_size((f64::NAN, -1.), (900., 900.)), (852., 816.));
        // A panel smaller than the minimum: the panel wins.
        assert_eq!(sheet_size((500., 600.), (300., 250.)), (252., 166.));
    }

    #[test]
    fn the_bar_names_the_site_and_its_buttons() {
        let ask = |kind| Ask {
            id: 1,
            tab: 1,
            site: "meet.example".into(),
            shown: "meet.example".into(),
            kind,
        };
        let buttons = |no: Option<&str>, yes: &str| (no.map(String::from), yes.to_string());
        assert_eq!(
            ask(AskKind::CameraAndMicrophone).headline(),
            "meet.example wants to use your camera and microphone"
        );
        assert_eq!(
            ask(AskKind::Camera).buttons(),
            buttons(Some("Don’t allow"), "Allow")
        );
        assert_eq!(
            ask(AskKind::Alert("Hi".into())).buttons(),
            buttons(None, "OK")
        );
        assert_eq!(ask(AskKind::Alert("Hi".into())).message(), Some("Hi"));
        assert!(ask(AskKind::Confirm("Leave?".into())).blocks_page());
        assert!(!ask(AskKind::Location).blocks_page());
        let zoom = ask(AskKind::OpenApp {
            url: "zoommtg://zoom.us/join".into(),
            app: Some("zoom.us".into()),
        });
        assert_eq!(zoom.headline(), "meet.example wants to open zoom.us");
        assert_eq!(zoom.buttons(), buttons(Some("Cancel"), "Open"));
        let none = ask(AskKind::OpenApp {
            url: "nothing-opens-this:x".into(),
            app: None,
        });
        assert!(none.headline().contains("nothing-opens-this: link"));
        assert_eq!(none.buttons(), buttons(None, "OK"));
        // A page sending its tab to a file: the bar names the file, decoded, and waits for Open.
        let file = Ask {
            site: String::new(),
            ..ask(AskKind::OpenFile {
                url: "file:///Users/me/My%20Docs/notes.txt".into(),
            })
        };
        let path = if cfg!(windows) {
            "/users/me/my docs/notes.txt"
        } else {
            "/Users/me/My Docs/notes.txt"
        };
        assert!(
            file.headline()
                .starts_with(&format!("This page wants to open {path}, a file on ")),
            "{}",
            file.headline()
        );
        assert_eq!(file.buttons(), buttons(Some("Cancel"), "Open"));
        assert!(!file.blocks_page());
        let blank = Ask {
            site: String::new(),
            ..ask(AskKind::Location)
        };
        assert_eq!(blank.headline(), "This page wants to know your location");
    }

    #[test]
    fn an_agent_at_work_gets_dialogs_answered_and_is_told_how() {
        let ask = |kind| Ask {
            id: 7,
            tab: 1,
            site: "shop.example".into(),
            shown: "shop.example".into(),
            kind,
        };
        // OK to an alert (the page goes on as if read), Cancel to the rest: the safe answer.
        let (reply, told) = ask(AskKind::Alert("Saved".into())).for_agent().unwrap();
        assert_eq!(reply, Reply::Yes);
        assert_eq!(
            told,
            "The page showed a dialog (\"Saved\"), which Trek closed: agents can't answer page dialogs."
        );
        let (reply, told) = ask(AskKind::Confirm("Delete everything?".into()))
            .for_agent()
            .unwrap();
        assert_eq!(reply, Reply::No);
        assert!(told.contains("\"Delete everything?\"") && told.contains("cancelled"));
        let prompt = ask(AskKind::Prompt {
            message: "Your name?".into(),
            default: "Ada".into(),
        });
        assert_eq!(prompt.for_agent().map(|(r, _)| r), Some(Reply::No));
        // What doesn't hold the page waits for the user, agent or not.
        for kind in [
            AskKind::Camera,
            AskKind::Microphone,
            AskKind::CameraAndMicrophone,
            AskKind::Location,
            AskKind::OpenApp {
                url: "mailto:a@b.c".into(),
                app: Some("Mail".into()),
            },
        ] {
            assert_eq!(ask(kind.clone()).for_agent(), None, "{kind:?}");
        }
    }

    #[test]
    fn camera_and_microphone_asked_one_after_the_other_are_one_ask() {
        assert_eq!(
            AskKind::Camera.joined(&AskKind::Microphone),
            Some(AskKind::CameraAndMicrophone)
        );
        assert_eq!(
            AskKind::Microphone.joined(&AskKind::Camera),
            Some(AskKind::CameraAndMicrophone)
        );
        assert_eq!(AskKind::Camera.joined(&AskKind::Camera), None);
        assert_eq!(AskKind::Camera.joined(&AskKind::Location), None);
        assert_eq!(
            AskKind::CameraAndMicrophone.joined(&AskKind::Microphone),
            None
        );
        assert_eq!(
            AskKind::Alert("x".into()).joined(&AskKind::Alert("x".into())),
            None
        );
    }

    #[test]
    fn the_site_is_named_by_its_host_and_its_own_port() {
        for (url, site) in [
            ("https://meet.example/room?x=1", "meet.example"),
            ("https://www.google.com/", "www.google.com"),
            ("http://localhost:5173/app", "localhost:5173"),
            ("http://127.0.0.1:47615/", "127.0.0.1:47615"),
            // A scheme's own port is no part of the name, written or not.
            ("https://Example.COM:443/a", "example.com"),
            ("http://x.dev:80", "x.dev"),
            ("https://x.dev:80/", "x.dev:80"),
            ("https://user:secret@x.dev:8443/a", "x.dev:8443"),
            ("http://[::1]:3000/", "[::1]:3000"),
            ("http://[::1]/", "[::1]"),
            ("wss://chat.example:443/socket", "chat.example"),
            // No host: the scheme, as WebKit's origin gives it.
            ("file:///C:/Users/a/page.html", "file"),
            ("data:text/html,<p>hi", "data"),
            ("about:blank", "about"),
            ("", ""),
            ("no scheme", ""),
        ] {
            assert_eq!(site_of_url(url), site, "{url}");
        }
    }
}
