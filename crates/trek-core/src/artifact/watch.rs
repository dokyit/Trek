//! Whether a page is getting anywhere, so its card never stays blank without a word.
//!
//! A page can fail quietly: its script throws, the library it asks for isn't there, or nothing
//! ever shows. `WATCH_JS` runs in the page before its own scripts and reports what happened
//! (`Report`); `Health` is what the card makes of it: one short line in Trek's own words
//! (`Health::line`), and the page's, kept behind "Details" (`Health::details`). A page that's only
//! slow is never called broken: it's said to be still loading, and the line goes once it shows
//! something. The phone has the same script and the same words
//! (`ios/Trek/Views/LivePageHealth.swift`, held to these by `the_phone_says_the_same`).

use trek_i18n::{Said, said};

/// The longest piece of the page's own words kept, in characters.
pub const MAX_TEXT_CHARS: usize = 300;
/// The most things that went wrong a card lists.
pub const MAX_TROUBLES: usize = 8;
/// A page that has said nothing at all after this long (its script never lets go) gets a word too.
pub const SILENT_AFTER: std::time::Duration = std::time::Duration::from_secs(10);

/// How often a page whose process ended is run again by itself, until the user runs it again: one
/// that crashes as it starts mustn't go round for ever. Then the card says it stopped.
pub const RUNS_AGAIN: u8 = 3;

/// What a card says under its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    StillLoading,
    NothingYet,
    NotAnswering,
    Stopped,
    /// `Stopped`, for a video's card.
    VideoStopped,
    PartNotLoaded,
    NotLoaded,
    PartNotRun,
    NotRun,
}

impl Line {
    pub fn said(self) -> Said {
        match self {
            Line::StillLoading => said!("artifact-still-loading"),
            Line::NothingYet => said!("artifact-nothing-yet"),
            Line::NotAnswering => said!("artifact-not-answering"),
            Line::Stopped => said!("artifact-stopped"),
            Line::VideoStopped => said!("artifact-video-stopped"),
            Line::PartNotLoaded => said!("artifact-part-not-loaded"),
            Line::NotLoaded => said!("artifact-not-loaded"),
            Line::PartNotRun => said!("artifact-part-not-run"),
            Line::NotRun => said!("artifact-not-run"),
        }
    }
}

/// Watches a page for its card, as a function of `post` (how a message reaches Trek). Both
/// platforms run this same text before the page's own scripts: the Mac inside its bootstrap, the
/// phone in a world of its own. It reports a load the policy stopped (`blocked`, so the card can
/// ask about its host), a script that failed or a library that didn't load (`trouble`), and
/// whether anything shows (`state`: `slow`, `blank` or `shown`). It reads the page and changes
/// nothing in it. What it can't judge counts as showing.
pub const WATCH_JS: &str = r#"((post) => {
  const now = Date.now.bind(Date), wait = window.setTimeout, style = window.getComputedStyle;
  const bare = Object.create;
  // A load the policy stopped, as the engine reports it (a report the page makes up isn't
  // trusted): the card asks the user about its host. Each site once, a few dozen sites a page.
  let reports = 0;
  const reported = bare(null);
  document.addEventListener('securitypolicyviolation', (e) => {
    if (!e.isTrusted || reports >= 40) return;
    const u = e.blockedURI;
    if (typeof u !== 'string' || u.length > 2048 || !/^(https|wss):\/\/[^\/?#]/.test(u)) return;
    const site = /^[a-z]+:\/\/[^\/?#]*/.exec(u)[0];
    if (reported[site]) return;
    reported[site] = true;
    reports++;
    post({ t: 'blocked', u });
  }, true);
  // What went wrong, each thing once: `script` (the page's own code failed) or `load` (a script
  // or stylesheet didn't arrive).
  let troubles = 0;
  const told = bare(null);
  const tell = (k, what) => {
    let m = '';
    try { m = String(what).replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]+/g, ' ').trim().slice(0, 300).replace(/[\ud800-\udbff]$/, ''); } catch (_) {}
    if (troubles >= 8 || told[k + m]) return;
    told[k + m] = true;
    troubles++;
    post({ t: 'trouble', k, m });
  };
  window.addEventListener('error', (e) => {
    if (!e.isTrusted) return;
    const el = e.target;
    if (el && el !== window && el.nodeType === 1) {
      const tag = String(el.nodeName).toUpperCase();
      // Trek's own file (a study card's formulas): the page reads without it, where there's none.
      const own = el.getAttribute && (el.getAttribute('src') || el.getAttribute('href'));
      if (own && own.indexOf('/_trek/') === 0) return;
      if (tag === 'SCRIPT') tell('load', el.src || '');
      else if (tag === 'LINK' && /\bstylesheet\b/i.test(el.rel)) tell('load', el.href || '');
      return;
    }
    // The browser's own note that a layout took two goes; nothing failed.
    if (/ResizeObserver loop/.test(e.message)) return;
    // An error the page dealt with itself isn't one.
    wait(() => { if (!e.defaultPrevented) tell('script', (e.message || '') + (e.lineno > 0 && e.message ? ' (line ' + e.lineno + ')' : '')); }, 0);
  }, true);
  window.addEventListener('unhandledrejection', (e) => {
    if (!e.isTrusted) return;
    wait(() => {
      if (e.defaultPrevented) return;
      let name = '', m = '';
      try { const r = e.reason; name = r && r.name; m = r && r.message ? (name ? name + ': ' : '') + r.message : r == null ? '' : r; } catch (_) {}
      // Something called off, or a sound that waits for a click.
      if (name === 'AbortError' || name === 'NotAllowedError') return;
      tell('script', m);
    }, 0);
  }, true);
  // Whether the page has anything to see: words, a picture, a control, a drawing, a box with a
  // look of its own. One empty panel isn't something; what sits in it would have been.
  const NEVER = /^(SCRIPT|STYLE|TEMPLATE|NOSCRIPT|LINK|META|TITLE|HEAD|BR|WBR)$/;
  const ALONE = /^(CANVAS|VIDEO|AUDIO|IFRAME|INPUT|BUTTON|TEXTAREA|SELECT|PROGRESS|METER|HR|OBJECT|EMBED|MATH)$/;
  const DRAWN = /^(PATH|RECT|CIRCLE|ELLIPSE|LINE|POLYLINE|POLYGON|TEXT|IMAGE|USE)$/;
  const clear = (c) => !c || c === 'transparent' || /[,\/]\s*0(\.0+)?%?\s*\)$/.test(c);
  const shows = () => {
    let left = 4000, boxes = 0;
    const seen = (r) => r.width > 0 && r.height > 0 && r.right > 0 && r.bottom + (window.scrollY || 0) > 0;
    const walk = (e) => {
      if (--left < 0) return true;
      const name = String(e.nodeName).toUpperCase();
      if (NEVER.test(name)) return false;
      const s = style(e);
      if (s.display === 'none' || s.opacity === '0') return false;
      const r = e.getBoundingClientRect(), open = s.visibility === 'visible', on = open && seen(r);
      if (on && ALONE.test(name)) return true;
      if (on && name === 'IMG') return e.naturalWidth > 0 || (e.complete && !!e.alt);
      if (open && DRAWN.test(name) && e.namespaceURI === 'http://www.w3.org/2000/svg' && (r.width > 0 || r.height > 0)) return true;
      let inside = 0;
      for (let n = e.firstChild; n; n = n.nextSibling) {
        if (n.nodeType === 1) {
          inside++;
          if (walk(n)) return true;
        } else if (n.nodeType === 3 && open && /\S/.test(n.nodeValue)) {
          const range = document.createRange();
          range.selectNodeContents(n);
          if (seen(range.getBoundingClientRect())) return true;
        }
      }
      if (e.shadowRoot) {
        for (const c of e.shadowRoot.children) if (walk(c)) return true;
        return false;
      }
      if (!on || inside || e === document.body) return false;
      if (name.indexOf('-') > 0) return true;
      if (s.backgroundImage !== 'none' || s.animationName !== 'none') return true;
      for (const p of ['::before', '::after']) {
        const c = style(e, p).content;
        if (c && c !== 'none' && c !== 'normal') return true;
      }
      const edge = ['Top', 'Right', 'Bottom', 'Left'].some((d) => parseFloat(s['border' + d + 'Width']) > 0 && !clear(s['border' + d + 'Color']));
      return (edge || s.boxShadow !== 'none' || !clear(s.backgroundColor)) && ++boxes > 1;
    };
    return !!document.body && walk(document.body);
  };
  const born = now();
  let loaded = null, state = '';
  const look = () => {
    const at = now();
    let on = true;
    // A view with no width yet has laid nothing out.
    if (window.innerWidth <= 1) on = false;
    else {
      try { on = shows(); } catch (_) {}
      const is = on ? 'shown' : loaded !== null ? (at - loaded >= 4000 ? 'blank' : '') : at - born >= 5000 ? 'slow' : '';
      if (is && is !== state) { state = is; post({ t: 'state', v: is }); }
    }
    if (!on && at - born < 600000) wait(look, at - born < 15000 ? 400 : 2000);
  };
  window.addEventListener('load', () => { loaded = now(); });
  wait(look, 200);
})"#;

/// What `WATCH_JS` says about the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Report {
    /// Something shows.
    Shown,
    /// It's still loading, and nothing shows yet.
    Slow,
    /// It has loaded, and still nothing shows.
    Blank,
    /// A script or stylesheet didn't arrive: its address, if it had one.
    Load(String),
    /// The page's own code failed: what the engine said, if it said.
    Script(String),
}

/// `value`, a message of the page's with its secret checked, as a report.
pub(super) fn report(value: &serde_json::Map<String, serde_json::Value>) -> Option<Report> {
    match value.get("t")?.as_str()? {
        "state" => match value.get("v")?.as_str()? {
            "shown" => Some(Report::Shown),
            "slow" => Some(Report::Slow),
            "blank" => Some(Report::Blank),
            _ => None,
        },
        "trouble" => {
            let text = plain(value.get("m")?.as_str()?);
            match value.get("k")?.as_str()? {
                "load" => Some(Report::Load(text)),
                "script" => Some(Report::Script(text)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The page's own words as one short line of plain text.
fn plain(text: &str) -> String {
    let words: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TEXT_CHARS)
        .collect();
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// How a card's page is doing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Health {
    /// `Shown`, `Slow` or `Blank`, once it has said.
    state: Option<Report>,
    /// `Load` and `Script`, as they came.
    troubles: Vec<Report>,
    /// Nothing heard since it was started (`SILENT_AFTER`).
    silent: bool,
    /// The process it ran in ended, for good.
    stopped: bool,
    /// Times that process ended and the page was run again by itself.
    crashes: u8,
    /// What's said is about the page's last run: a view made again (scrolled away and back) keeps
    /// its line until the new one has something to say, so the answer doesn't jump.
    old: bool,
}

impl Health {
    /// The page runs again by itself (its view was made anew).
    pub fn restarted(&mut self) {
        self.old = true;
        self.silent = false;
        self.stopped = false;
        self.crashes = 0;
    }

    /// The page reported something. Whether the card changes.
    pub fn heard(&mut self, report: Report) -> bool {
        let before = (self.line(), self.troubles.len());
        if std::mem::take(&mut self.old) {
            *self = Self {
                crashes: self.crashes,
                ..Self::default()
            };
        }
        self.silent = false;
        match report {
            Report::Load(_) | Report::Script(_) => {
                if self.troubles.len() < MAX_TROUBLES && !self.troubles.contains(&report) {
                    self.troubles.push(report);
                }
            }
            state => self.state = Some(state),
        }
        before != (self.line(), self.troubles.len())
    }

    /// Any other word from the page: it's answering. Whether the card changes.
    pub fn answered(&mut self) -> bool {
        std::mem::take(&mut self.silent)
    }

    /// `SILENT_AFTER` went by without a word. Whether the card changes.
    pub fn unanswered(&mut self) -> bool {
        !std::mem::replace(&mut self.silent, true)
    }

    /// The process the page ran in ended. Whether the page is to be run again by itself: it
    /// starts over, with nothing said of it yet. After `RUNS_AGAIN` times it has stopped.
    pub fn ended(&mut self) -> bool {
        if self.crashes >= RUNS_AGAIN {
            self.stopped = true;
            return false;
        }
        *self = Self {
            crashes: self.crashes + 1,
            ..Self::default()
        };
        true
    }

    /// What the card says under the page: nothing for a page that's fine.
    pub fn line(&self) -> Option<Line> {
        let shown = self.state == Some(Report::Shown);
        if self.stopped {
            return Some(Line::Stopped);
        }
        // What didn't load explains the script that then failed for want of it.
        if self.troubles.iter().any(|t| matches!(t, Report::Load(_))) {
            return Some(if shown {
                Line::PartNotLoaded
            } else {
                Line::NotLoaded
            });
        }
        if !self.troubles.is_empty() {
            return Some(if shown {
                Line::PartNotRun
            } else {
                Line::NotRun
            });
        }
        match self.state {
            Some(Report::Slow) => Some(Line::StillLoading),
            Some(Report::Blank) => Some(Line::NothingYet),
            _ if self.silent => Some(Line::NotAnswering),
            _ => None,
        }
    }

    /// What's behind "Details", a line each: the page's own words, as plain text.
    pub fn details(&self) -> Vec<Said> {
        self.troubles
            .iter()
            .filter_map(|t| match t {
                Report::Load(url) if url.is_empty() => None,
                Report::Load(url) => Some(said!("artifact-load-failed", url = url)),
                // All the engine says of a script from elsewhere: no more than the line does.
                Report::Script(m) if m.is_empty() || m.starts_with("Script error.") => None,
                Report::Script(m) => Some(m.into()),
                _ => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Message, parse_message};
    use super::*;

    fn heard(body: &str) -> Option<Report> {
        match parse_message(body, "n1") {
            Some(Message::Health(r)) => Some(r),
            _ => None,
        }
    }

    #[test]
    fn reports_are_heard_only_with_the_secret_and_within_bounds() {
        assert_eq!(
            heard(r#"{"n":"n1","t":"state","v":"blank"}"#),
            Some(Report::Blank)
        );
        assert_eq!(heard(r#"{"n":"n2","t":"state","v":"blank"}"#), None);
        assert_eq!(heard(r#"{"n":"n1","t":"state","v":"fine"}"#), None);
        assert_eq!(heard(r#"{"n":"n1","t":"trouble","k":"else","m":""}"#), None);
        assert_eq!(heard(r#"{"n":"n1","t":"trouble","k":"load","m":7}"#), None);
        assert_eq!(
            heard(r#"{"n":"n1","t":"trouble","k":"script","m":"a\u0000b\n  c"}"#),
            Some(Report::Script("a b c".into()))
        );
        let long = format!(
            r#"{{"n":"n1","t":"trouble","k":"script","m":"{}"}}"#,
            "é".repeat(900)
        );
        assert_eq!(heard(&long), Some(Report::Script("é".repeat(300))));
    }

    #[test]
    fn a_page_that_is_fine_or_only_slow_is_not_called_broken() {
        let mut h = Health::default();
        assert_eq!(h.line(), None);
        assert!(h.heard(Report::Slow));
        assert_eq!(h.line(), Some(Line::StillLoading));
        assert!(h.heard(Report::Shown));
        assert_eq!(h.line(), None);
        assert!(!h.heard(Report::Shown), "nothing new");

        // Slow to start: a word after a while, gone with the page's first.
        assert!(h.unanswered() && !h.unanswered());
        assert_eq!(h.line(), Some(Line::NotAnswering));
        assert!(h.answered());
        assert_eq!(h.line(), None);
    }

    #[test]
    fn what_went_wrong_is_one_line_with_the_page_s_words_behind_it() {
        let mut h = Health::default();
        h.heard(Report::Script("ReferenceError: THREE".into()));
        assert_eq!(h.line(), Some(Line::NotRun));
        h.heard(Report::Shown);
        assert_eq!(h.line(), Some(Line::PartNotRun));
        h.heard(Report::Load("https://cdnjs.cloudflare.com/x.js".into()));
        assert_eq!(
            h.line(),
            Some(Line::PartNotLoaded),
            "the cause, not its effect"
        );
        assert!(!h.heard(Report::Load("https://cdnjs.cloudflare.com/x.js".into())));
        assert_eq!(
            h.details(),
            [
                "ReferenceError: THREE",
                "Didn’t load: https://cdnjs.cloudflare.com/x.js"
            ]
        );
        for i in 0..50 {
            h.heard(Report::Script(format!("{i}")));
        }
        assert_eq!(h.details().len(), MAX_TROUBLES);
    }

    /// A page is run again by itself a few times and no more, until the user runs it again.
    #[test]
    fn a_page_that_keeps_crashing_stops_going_round() {
        let mut h = Health::default();
        for _ in 0..RUNS_AGAIN {
            h.heard(Report::Shown);
            h.heard(Report::Script("boom".into()));
            assert!(h.ended(), "run again");
            assert_eq!(h.line(), None, "what its last run said goes with it");
        }
        h.heard(Report::Shown);
        assert!(!h.ended());
        assert_eq!(h.line(), Some(Line::Stopped));
        assert!(!h.ended(), "and it stays so");
        // Run again by the user, or its view made anew: it may crash as often again.
        let mut again = h.clone();
        again.restarted();
        assert!(again.ended());
        assert!(Health::default().ended());
        // A report from before its view was made anew doesn't forget what happened since.
        let mut h = Health::default();
        h.restarted();
        for _ in 0..RUNS_AGAIN {
            assert!(h.ended());
        }
        h.heard(Report::Slow);
        assert!(!h.ended());
    }

    #[test]
    fn a_view_made_again_keeps_its_line_until_the_page_speaks() {
        let mut h = Health::default();
        h.heard(Report::Load(String::new()));
        h.restarted();
        assert_eq!(h.line(), Some(Line::NotLoaded));
        assert!(h.details().is_empty(), "nothing more to say of it");
        assert!(h.heard(Report::Shown));
        assert_eq!(h.line(), None, "it worked this time");
        h.heard(Report::Script("Script error.".into()));
        assert_eq!(h.line(), Some(Line::PartNotRun));
        assert!(h.details().is_empty(), "all the engine would say");
    }

    /// `WATCH_JS` over a made-up page (`script` builds it and lets time pass), and the reports it
    /// sent. `None` where there's no node; the iPhone's tests run it in real web views too
    /// (`LivePageHealthTests`).
    fn watched(script: &str) -> Option<Vec<String>> {
        use std::io::Write as _;
        let driver = r#"
const vm = require('vm');
const [watch, script] = JSON.parse(require('fs').readFileSync(0, 'utf8'));
let clock = 0, timers = [];
const heard = {}, sent = [];
const listen = (type, fn) => (heard[type] = heard[type] || []).push(fn);
const plain = { display: 'block', opacity: '1', visibility: 'visible', backgroundImage: 'none', animationName: 'none', boxShadow: 'none', backgroundColor: 'rgba(0, 0, 0, 0)', content: 'none' };
const el = (nodeName, o = {}, ...kids) => {
  const e = { nodeType: 1, nodeName, style: { ...plain, ...o.style }, box: o.box || { width: 100, height: 20, right: 100, bottom: 20 }, ...o.is };
  e.getBoundingClientRect = () => e.box;
  kids = kids.map((k) => (typeof k === 'string' ? { nodeType: 3, nodeValue: k } : k));
  kids.forEach((k, i) => { k.nextSibling = kids[i + 1] || null; });
  e.firstChild = kids[0] || null;
  return e;
};
const sandbox = {
  el, innerWidth: 600, scrollY: 0,
  document: { body: null, addEventListener: listen, createRange: () => ({ selectNodeContents() {}, getBoundingClientRect: () => ({ width: 9, height: 9, right: 9, bottom: 9 }) }) },
  addEventListener: listen,
  getComputedStyle: (e, pseudo) => (pseudo ? plain : e.style),
  setTimeout: (fn, ms) => { timers.push({ at: clock + ms, fn }); },
  fire: (type, e = {}) => (heard[type] || []).forEach((fn) => fn({ isTrusted: true, ...e })),
  pass: (ms) => {
    const end = clock + ms;
    for (;;) {
      timers.sort((a, b) => a.at - b.at);
      if (!timers.length || timers[0].at > end) break;
      const t = timers.shift();
      clock = t.at;
      t.fn();
    }
    clock = end;
  },
};
sandbox.window = sandbox;
sandbox.__now = () => clock;
const ctx = vm.createContext(sandbox);
vm.runInContext('Date.now = () => __now();', ctx);
vm.runInContext(watch, ctx)((m) => sent.push([m.t, m.v || m.k || m.u, m.m].filter((x) => x !== undefined).join(' ')));
vm.runInContext(script, ctx);
process.stdout.write(JSON.stringify(sent));
"#;
        let mut child = std::process::Command::new("node")
            .args(["-e", driver])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .ok()?;
        let input = serde_json::json!([WATCH_JS, script]).to_string();
        child.stdin.take()?.write_all(input.as_bytes()).ok()?;
        let output = child.wait_with_output().ok()?;
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).ok()
    }

    #[test]
    fn a_page_is_slow_then_blank_then_shown_as_it_goes() {
        let script = "document.body = el('BODY', {}, el('DIV')); pass(4900);";
        let Some(sent) = watched(script) else { return };
        assert!(sent.is_empty(), "too soon to say: {sent:?}");
        let at = |rest: &str| watched(&format!("{script}{rest}")).unwrap();
        assert_eq!(at("pass(1000)"), ["state slow"]);
        assert_eq!(
            at("pass(5000); fire('load'); pass(3000)"),
            ["state slow"],
            "loaded, and given a moment"
        );
        assert_eq!(
            at("pass(5000); fire('load'); pass(5000)"),
            ["state slow", "state blank"]
        );
        assert_eq!(
            at("pass(5000); document.body = el('BODY', {}, 'Words'); pass(1000)"),
            ["state slow", "state shown"]
        );
        // A view that isn't laid out yet is neither.
        assert!(
            watched("innerWidth = 1; fire('load'); pass(60000)")
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn what_counts_as_something_to_see() {
        let shows = |body: &str| {
            let sent = watched(&format!(
                "document.body = el('BODY', {{ style: {{ backgroundColor: 'rgb(9, 9, 9)' }} }}, {body}); fire('load'); pass(9000)"
            ))?;
            Some(sent == ["state shown"])
        };
        if shows("''").is_none() {
            return;
        }
        for something in [
            "'Words'",
            "el('CANVAS')",
            "el('DIV', {}, el('P', {}, 'Words'))",
            "el('IMG', { is: { naturalWidth: 10 } })",
            "el('svg', {}, el('path', { is: { namespaceURI: 'http://www.w3.org/2000/svg' }, box: { width: 9, height: 0 } }))",
            "el('DIV', { style: { backgroundColor: 'red' } }), el('DIV', { style: { backgroundColor: 'red' } })",
            "el('DIV', { style: { backgroundImage: 'linear-gradient(red, blue)' } })",
            "el('MODEL-VIEWER')",
        ] {
            assert_eq!(shows(something), Some(true), "{something}");
        }
        for nothing in [
            "'  '",
            "el('SCRIPT', {}, 'draw()')",
            "el('DIV', { style: { display: 'none' } }, 'Words')",
            "el('DIV', { style: { opacity: '0' } }, 'Words')",
            "el('IMG', { is: { naturalWidth: 0, complete: true } })",
            "el('svg', {}, el('g'))",
            // An empty panel, which its script was to fill.
            "el('DIV', { style: { backgroundColor: 'rgb(20, 20, 20)' } }, el('DIV'))",
            "el('DIV', { style: { backgroundColor: 'rgb(20, 20, 20)' } })",
        ] {
            assert_eq!(shows(nothing), Some(false), "{nothing}");
        }
    }

    #[test]
    fn what_failed_is_reported_once_and_a_page_s_own_affairs_are_not() {
        let after = "const script = el('SCRIPT', { is: { src: 'https://cdnjs.cloudflare.com/x.js' } }); \
            fire('error', { target: script }); fire('error', { target: script }); \
            fire('error', { target: el('LINK', { is: { rel: 'stylesheet', href: 'https://a.b/c.css' } }) }); \
            fire('error', { target: el('LINK', { is: { rel: 'icon', href: 'https://a.b/i.png' } }) }); \
            fire('error', { target: el('IMG') }); \
            fire('error', { target: window, message: 'ReferenceError: THREE', lineno: 12 }); \
            fire('error', { target: window, message: 'handled', defaultPrevented: true }); \
            fire('error', { target: window, message: 'made up', isTrusted: false }); \
            fire('error', { target: window, message: 'ResizeObserver loop completed' }); \
            fire('unhandledrejection', { reason: new TypeError('Load failed') }); \
            fire('unhandledrejection', { reason: { name: 'AbortError', message: 'x' } }); \
            fire('unhandledrejection', {}); pass(10)";
        let Some(sent) = watched(after) else { return };
        assert_eq!(
            sent,
            [
                "trouble load https://cdnjs.cloudflare.com/x.js",
                "trouble load https://a.b/c.css",
                "trouble script ReferenceError: THREE (line 12)",
                "trouble script TypeError: Load failed",
                "trouble script ",
            ]
        );
        let sent = watched(
            "for (let i = 0; i < 99; i++) fire('error', { target: window, message: 'e' + i }); pass(10)",
        )
        .unwrap();
        assert_eq!(sent.len(), MAX_TROUBLES, "a page can't report without end");
    }

    #[test]
    fn the_phone_says_the_same() {
        let swift = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../ios/Trek/Views/LivePageHealth.swift"
        ))
        .expect("LivePageHealth.swift");
        let theirs: Vec<&str> = swift.lines().map(str::trim).collect();
        let ours: Vec<&str> = WATCH_JS.lines().map(str::trim).collect();
        assert!(
            theirs.windows(ours.len()).any(|w| w == ours),
            "LivePageHealth.swift's `watch` should hold `WATCH_JS` line for line"
        );
        assert!(swift.contains(&format!("static let runsAgain = {RUNS_AGAIN}\n")));
        for line in [
            Line::StillLoading,
            Line::NothingYet,
            Line::NotAnswering,
            Line::Stopped,
            Line::PartNotLoaded,
            Line::NotLoaded,
            Line::PartNotRun,
            Line::NotRun,
        ] {
            let line = line.said();
            assert!(swift.contains(&format!("\"{line}\"")), "{line}");
        }
    }
}
