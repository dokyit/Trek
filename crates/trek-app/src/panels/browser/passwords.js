// Saved passwords in Trek's Browser (macOS and Linux): this script runs in a content world of Trek's own
// (`TrekPasswords`), so the page's scripts can't see it, call it, or replace what it uses. The
// page's DOM is shared; nothing else is. It runs in every frame. It reads the document it is in,
// and the open shadow roots in it (a sign-in built of web components keeps its fields there); a
// closed shadow root is the page's alone.
//
// It tells Trek three things, as text, through the one handler that exists in this world
// (`trekPasswords`). On a Mac WebKit says which frame and origin each message came from, so
// nothing here is believed about where it runs. WebKitGTK says neither: there the page adds `at`,
// its own origin, and `document`, a key of this document's (`__trekIs`), which Trek holds against
// the pages its views show; only this world can say either. A frame there adds `at` too, and keeps a
// line open (`keepOpen`), down which Trek's fill comes to this document alone:
//   {kind: "fields", password, username}  the page has a password field (or a user-name field
//                                          of a sign-in) the user can see: Trek may offer to fill
//   {kind: "username", username}           a sign-in's first step, the account without the
//                                          password (it is remembered for the next step)
//   {kind: "submitted", username, password} the user sent a password: Trek may offer to save it
// A frame adds `frame`, its document's own key (made here, so a frame that went to another
// document since has another), and `ancestors`, the origins of the frames around it; and says
// `{kind: "gone"}` as its document goes. A frame says nothing until it has a sign-in's field
// (most frames are adverts), nothing while it is too small to hold a sign-in, and nothing at all
// with the user's setting off.
// A submission counts only from the user's own input (a trusted click or Enter, or a submit while
// the page has the user's activation), never from an event the page's script made up: WebKit
// marks the submit a script's `button.click()` or `requestSubmit()` causes as trusted, so a submit
// needs the user's activation too. In a frame, what it sends counts only as the user typed it.
//
// It fills only when Trek calls it in this world: `__trekFill` after the user picked an account on
// Trek's own bar and Touch ID confirmed it, `__trekFillRef` after they allowed an agent's
// `browser_fill_secret`. Never by itself, only while the document is still the one Trek named
// (the page itself, or the frame with that key) at the origin Trek named.
//
// With the user's setting off (`__trekKeep` is false) it is here for an agent's fills alone: what
// the user types and sends is never read.
(() => {
  if (globalThis.__trekPasswords) return;
  globalThis.__trekPasswords = true;
  const keep = globalThis.__trekKeep !== false;
  // When this document began, by this world's own clock.
  const born = Date.now();
  const handler = globalThis.webkit && webkit.messageHandlers && webkit.messageHandlers.trekPasswords;
  if (!handler) return;
  const top = window.top === window;
  // This document's own key. A frame's is what Trek names when it fills this frame.
  const doc = Array.from(crypto.getRandomValues(new Uint32Array(4)),
    (n) => n.toString(16).padStart(8, '0')).join('');
  const key = top ? '' : doc;
  // Whether this is the document whose key `d` is.
  globalThis.__trekIs = (d) => (d === doc ? 'yes' : 'no');
  // The origins of the frames around this one, its parent's first and the page's last: Trek
  // hears a frame only with no other site's frame between it and the page.
  const ancestors = top ? [] : Array.from(location.ancestorOrigins || [], String);
  // WebKitGTK runs nothing in a frame Trek names: a frame with a sign-in asks Trek what to fill, and
  // the reply, when the user picks an account, comes to the document that asked. One this document
  // hears late (it was busy, or kept for Back) fills nothing: Trek has stopped waiting. `again`:
  // Trek can't tell yet which page this frame is in.
  const line = webkit.messageHandlers.trekPasswordsLine;
  let open = false;
  let lost = 0;
  let later = 0;
  const sayAgain = (ms) => { clearTimeout(later); later = setTimeout(() => { said = ''; report(); }, ms); };
  const keepOpen = async () => {
    if (top || open || !line) return;
    open = true;
    let answer = '';
    try {
      for (;;) {
        const told = JSON.parse(await line.postMessage(JSON.stringify({ frame: key, answer })));
        answer = '';
        if (told.again) { sayAgain(3000); continue; }
        const late = Date.now() > told.until;
        try { answer = late ? 'moved' : globalThis.__trekFill(told.o, told.u, told.p, told.k); } catch (_) { answer = 'none'; }
        if (late) sayAgain(3000);
        // Said by itself too: whoever asked may have stopped listening.
        // And once more later, for a page that couldn't be told from another then.
        if (answer === 'filled') { said = ''; report(); sayAgain(3000); }
      }
    } catch (_) {
      open = false;
      if (lost < 3) { lost += 1; sayAgain(1000); }
    }
  };
  const post = (m) => {
    m.at = self.origin;
    if (top) { m.document = doc; } else { m.frame = key; m.ancestors = ancestors; keepOpen(); }
    try { handler.postMessage(JSON.stringify(m)); } catch (_) {}
  };
  // Taken now, from this world's own prototypes: the page can't swap them in this world.
  const valueSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  // A page of the site itself: a `blob:` page a script made has the site's origin too, and is
  // whatever that script wrote; a sandboxed document has an origin all its own, not its
  // address's.
  const web = /^https?:$/.test(location.protocol) && self.origin === location.origin;
  const USER_HINT = /user|login|email|e-mail|account|identifier|phone/i;
  // A frame too small to hold a sign-in the user could see and type in is offered nothing.
  const roomy = () => top || (innerWidth >= 120 && innerHeight >= 60);

  function visible(el) {
    if (!el || el.disabled || el.readOnly) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 4 || r.height < 4) return false;
    const s = getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0.05;
  }
  // The open shadow roots met here: each one's changes and its form's submit are heard too.
  const roots = new Set();
  // What was added to the page since the last look, to look through for shadow roots.
  let added = [];
  let lookedAll = -Infinity;
  // Meet each open shadow root in `node` (an element, a document or a shadow root) not met yet,
  // inside the ones met before too (a component in one can attach its own late).
  function discover(node) {
    const at = (el) => {
      const inner = el.shadowRoot;
      if (!inner) return;
      if (!roots.has(inner)) heard(inner);
      discover(inner);
    };
    if (node.nodeType === 1) at(node);
    for (const el of node.querySelectorAll('*')) at(el);
  }
  // Meet the shadow roots in what was added since, and every two seconds look through all of
  // the page (a component can attach one with no change an observer hears).
  function look() {
    const now = Date.now();
    if (now - lookedAll > 2000) { lookedAll = now; added = []; discover(document); return; }
    const some = added;
    added = [];
    for (const n of some) if (n.isConnected) discover(n);
  }
  // Each element matching `sel` in `scope` (a document, a shadow root or a form) and in the open
  // shadow roots within it, in the order they stand on the page: a shadow root's where its host
  // is. The browser's own search in each, so a large page costs little.
  function deep(scope, sel) {
    look();
    // The roots by the tree their host stands in, gone ones let go.
    const inTree = new Map();
    for (const r of roots) {
      if (!r.host.isConnected) { roots.delete(r); continue; }
      const tree = r.host.getRootNode();
      if (!inTree.has(tree)) inTree.set(tree, []);
      inTree.get(tree).push(r);
    }
    const within = (at) => {
      const tree = at.getRootNode();
      const hosts = new Map();
      for (const r of inTree.get(tree) || []) {
        if (at === tree || at.contains(r.host)) hosts.set(r.host, r);
      }
      const found = [...at.querySelectorAll(sel)];
      if (!hosts.size) return found;
      const matched = new Set(found);
      const out = [];
      const order = [...new Set([...found, ...hosts.keys()])]
        .sort((a, b) => (a.compareDocumentPosition(b) & 4 ? -1 : 1));
      for (const el of order) {
        if (matched.has(el)) out.push(el);
        if (hosts.has(el)) out.push(...within(hosts.get(el)));
      }
      return out;
    };
    return within(scope);
  }
  const passwordFields = () => (web ? deep(document, 'input[type=password]').filter(visible) : []);
  function isUserField(el) {
    if (!el || el.tagName !== 'INPUT') return false;
    const t = (el.type || 'text').toLowerCase();
    if (!['text', 'email', 'tel', ''].includes(t)) return false;
    const auto = (el.autocomplete || '').toLowerCase();
    if (auto.includes('username') || auto.includes('email') || auto.includes('webauthn')) return true;
    if (t === 'email') return true;
    return USER_HINT.test(`${el.name} ${el.id} ${el.getAttribute('aria-label') || ''} ${el.placeholder || ''}`);
  }
  // The user-name field that goes with password field `pw`: the last visible one before it in
  // its form (or the document, for a page without forms, or a field in a shadow root).
  function userFieldFor(pw) {
    const scope = (pw && pw.form) || document;
    const inputs = deep(scope, 'input').filter(visible);
    const at = pw ? inputs.indexOf(pw) : inputs.length;
    const before = inputs.slice(0, at < 0 ? inputs.length : at).reverse();
    return before.find(isUserField) || before.find((el) =>
      ['text', 'email', 'tel'].includes((el.type || 'text').toLowerCase())) || null;
  }
  function loneUserField() {
    if (!web) return null;
    return deep(document, 'input').filter(visible).find(isUserField) || null;
  }

  // What this document has been through, kept in this world (so a page the back/forward cache
  // brings back still has it): an agent ran a script in it (Trek fills such a page only after a
  // reload), and Trek filled a password into it.
  let scripted = false;
  let filledHere = false;
  // What an agent had Trek fill: never offered to be saved as the user's.
  const given = new Set();
  // Its answer says whether the page holds what Trek filled: the panel may not have heard yet.
  globalThis.__trekScripted = () => { scripted = true; said = ''; report(); return globalThis.__trekHolds(); };
  globalThis.__trekHolds = () => (filledHere ? 'filled' : 'ok');
  let said = '';
  // Looks again while no sign-in is found: a component can attach its shadow root late, with
  // nothing an observer hears.
  let again = 0;
  function report() {
    // A frame tells Trek of a sign-in only for the user's own saving and filling; and that Trek
    // filled it, whatever it holds now.
    if (!top && !keep && !filledHere) return;
    const pw = roomy() ? passwordFields() : [];
    const user = !roomy() ? null : pw.length ? userFieldFor(pw[0]) : loneUserField();
    if (!pw.length && !user && again < 6) { again += 1; setTimeout(report, 2100); }
    const now = JSON.stringify({ kind: 'fields', password: pw.length > 0, username: !!user, scripted, filled: filledHere, born });
    if (now === said) return;
    // Most frames are adverts: one says nothing until it has a sign-in's field.
    if (!top && !said && !pw.length && !user && !filledHere) return;
    said = now;
    post(JSON.parse(now));
  }
  let timer = 0;
  const soon = () => { clearTimeout(timer); timer = setTimeout(report, 250); };
  const observer = new MutationObserver((records) => {
    for (const r of records) for (const n of r.addedNodes) if (n.nodeType === 1) added.push(n);
    // A page that changed wholesale is looked through whole.
    if (added.length > 2000) { added = []; lookedAll = -Infinity; }
    soon();
  });
  const watching = { subtree: true, childList: true, attributes: true, attributeFilter: ['type', 'style', 'class', 'hidden'] };
  // The document's own events only: a page can make up any of them, as often as it likes.
  const real = (f) => (e) => { if (e.isTrusted) f(e); };
  if (top || keep) {
    observer.observe(document, watching);
    addEventListener('DOMContentLoaded', real(report));
    addEventListener('load', real(report));
    if (!top) addEventListener('resize', soon);
  }
  // The back/forward cache brought it back: say it all again, a frame Trek filled with the
  // setting off too (once; a page can make up its own `pageshow` as often as it likes).
  addEventListener('pageshow', real(() => { said = ''; report(); }));
  // A frame's document that's going for good takes its fields with it.
  addEventListener('pagehide', real((e) => { if (!top && said && !e.persisted) { said = ''; post({ kind: 'gone' }); } }));

  // What the user sent. Once per value: a click on Sign In and the submit it causes are one.
  let sent = '';
  let gesture = 0;
  for (const kind of ['pointerdown', 'keydown']) {
    addEventListener(kind, (e) => { if (e.isTrusted) gesture = Date.now(); }, true);
  }
  const activated = () => (navigator.userActivation
    ? navigator.userActivation.isActive
    : Date.now() - gesture < 5000);
  function capture(e) {
    if (!keep || !e.isTrusted || !roomy()) return;
    if (e.type === 'submit' && !activated()) return;
    const pw = passwordFields().find((f) => f.value);
    if (pw) {
      if (pw.value.length > 4096 || given.has(pw.value)) return;
      const user = userFieldFor(pw);
      const key = `${user ? user.value : ''}\u0000${pw.value}`;
      // A new-password form (sign-up, change) names the new one: the last filled password field.
      const filled = passwordFields().filter((f) => f.value);
      const chosen = filled.length > 1 ? filled[filled.length - 1] : pw;
      if (!byTheUser(chosen)) return;
      if (key === sent) return;
      sent = key;
      post({ kind: 'submitted', username: user ? user.value.slice(0, 4096) : '', password: chosen.value });
      return;
    }
    const user = loneUserField();
    if (user && user.value && !given.has(user.value) && byTheUser(user)) post({ kind: 'username', username: user.value.slice(0, 4096) });
  }
  // A shadow root's changes don't reach the document's observer, nor its form's submit the
  // document: each root is listened to as well.
  function heard(root) {
    roots.add(root);
    if (!(top || keep)) return;
    observer.observe(root, watching);
    root.addEventListener('submit', capture, true);
  }
  document.addEventListener('submit', capture, true);
  // What the user's click or key landed on, inside an open shadow root too: the document hears
  // the shadow root's host as the event's target.
  const struck = (e) => (e.composedPath()[0] || e.target);
  // What the user last typed into each field of a frame. A frame's own script can fill its form
  // and wait for a click: what a frame sends counts only as the user typed it there. An `input`
  // the engine makes for a script (`execCommand`) is trusted too, so one counts only right after
  // the user's own key, paste or drop on that same field, one for each.
  const typed = new WeakMap();
  let touched = null;
  let touchedAt = 0;
  for (const kind of ['keydown', 'paste', 'drop']) {
    document.addEventListener(kind, (e) => {
      if (top || !e.isTrusted) return;
      touched = struck(e);
      touchedAt = Date.now();
    }, true);
  }
  document.addEventListener('input', (e) => {
    if (top || !e.isTrusted) return;
    const el = struck(e);
    if (!(el instanceof HTMLInputElement)) return;
    if (el === touched && Date.now() - touchedAt < 1000) typed.set(el, el.value);
    else typed.delete(el);
    touched = null;
  }, true);
  const byTheUser = (el) => top || typed.get(el) === el.value;
  document.addEventListener('click', (e) => {
    const b = e.composedPath().find((n) => n instanceof Element
      && n.matches('button, input[type=submit], input[type=image], [role=button]'));
    if (b && !(b.type && ['button', 'reset'].includes(b.type) && b.tagName === 'INPUT')) capture(e);
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && struck(e) instanceof HTMLInputElement) capture(e);
  }, true);
  // A field the user goes to in a shadow root no look has met yet.
  document.addEventListener('focusin', (e) => {
    if (!e.isTrusted) return;
    let met = false;
    for (const n of e.composedPath()) {
      if (n.nodeType === 11 && n.host && !roots.has(n)) { heard(n); discover(n); met = true; }
    }
    if (met && (top || keep)) soon();
  }, true);

  function put(el, value) {
    el.focus();
    valueSetter.call(el, value);
    // As typing has it: `input` crosses a shadow root's edge, `change` doesn't.
    el.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true, inputType: 'insertReplacementText', data: value }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
  // Whether this document is the one Trek names: the page itself (`frame` empty), or the frame
  // whose key `frame` is; and at `expected`, Trek's origin for it.
  const named_here = (expected, frame) => {
    const inFrame = window.top !== window;
    return web && location.origin === expected && self.origin === expected && inFrame !== top
      && (inFrame ? !!frame && frame === key : !frame);
  };
  // Fill the account Trek's user picked: `expected` is the origin Trek offered it for, `frame`
  // the key of the frame it is for ("" for the page itself).
  globalThis.__trekFill = (expected, username, password, frame) => {
    // A frame made too small to see since takes nothing either.
    if (!named_here(expected, frame || '') || !roomy()) return 'moved';
    if (scripted) return 'scripted';
    const pw = passwordFields()[0] || null;
    const user = pw ? userFieldFor(pw) : loneUserField();
    if (!pw && !user) return 'none';
    if (user && username) put(user, username);
    if (pw) put(pw, password);
    sent = `${username}\u0000${password}`;
    if (pw) filledHere = true;
    return pw ? 'filled' : 'username';
  };

  // ---- an agent's fill (`browser_fill_secret`) ----------------------------------------------
  const OTP_HINT = /one.?time|otp|2fa|mfa|two.?factor|verification|passcode|security.?code|auth.?code|\bcode\b/i;
  const words = (el) => `${el.name} ${el.id} ${el.getAttribute('aria-label') || ''} ${el.placeholder || ''}`;
  // The kind of sign-in field `el` is, by what the element itself says.
  function isKind(el, kind) {
    const type = (el.type || 'text').toLowerCase();
    const auto = (el.autocomplete || '').toLowerCase();
    const code = auto.includes('one-time-code');
    if (kind === 'password') return type === 'password' && !code;
    if (kind === 'otp') {
      return ['text', 'tel', 'number', 'password', ''].includes(type) && (code || OTP_HINT.test(words(el)));
    }
    if (kind !== 'username' || type === 'password' || code) return false;
    const pw = passwordFields()[0];
    return isUserField(el) || (!!pw && userFieldFor(pw) === el);
  }
  // The elements a ref names, in this document and its open shadow roots.
  function named(ref) {
    if (!/^e\d{1,9}$/.test(ref)) return [];
    const out = [];
    const look = (root) => {
      for (const el of root.querySelectorAll('*')) {
        if (el.getAttribute('data-trek-ref') === ref) out.push(el);
        if (el.shadowRoot) look(el.shadowRoot);
      }
    };
    look(document);
    return out;
  }
  // The other origins `el`'s form can be sent to, sorted: its own address, and those its buttons
  // give. Read as attributes, resolved here: a field called `action` hides the form's property.
  const controlsOf = Object.getOwnPropertyDescriptor(HTMLFormElement.prototype, 'elements').get;
  function sends(el) {
    const form = el.form;
    if (!form) return '';
    const given = [form.getAttribute('action')];
    const buttons = [...controlsOf.call(form), ...document.querySelectorAll('input[type=image]')];
    // Only a button that submits sends the form where it says.
    const submits = (b) => b.form === form && (b.type === 'submit' || b.type === 'image');
    for (const b of buttons) if (submits(b)) given.push(b.getAttribute('formaction'));
    const out = new Set();
    for (const a of given) {
      if (a === null || !a.trim()) continue;
      let to = '';
      try { to = new URL(a, document.baseURI); } catch (_) { continue; }
      if (to.protocol !== 'javascript:' && to.origin !== location.origin) {
        out.add(to.origin === 'null' ? to.protocol : to.origin);
      }
    }
    return [...out].sort().join(' ');
  }
  // `value` null: say whether Trek could (`ok`, with where else the form is sent), before the user
  // is asked. `asked`: what that was then, which the user said yes to, in `page`, this one's
  // `born`: another page of the site may have come since. `framed` ('yes'): Trek means this
  // frame, which WebKit ran this in, and `expected` is the frame's own origin (the user was shown
  // it); the answer to the first question then says which document this is (`ok#<born>`). The
  // page's own frame fills only when Trek means the page, and a frame only when it means a frame.
  globalThis.__trekFillRef = (expected, ref, kind, value, asked, page, framed) => {
    // The page itself, unless Trek says it means this frame; and whichever this document was when
    // it began, it still is.
    const inFrame = window.top !== window;
    if (!web || location.origin !== expected || inFrame === top || inFrame !== (framed === 'yes')) return 'moved';
    if (value !== null && page !== String(born)) return 'moved';
    if (scripted) return 'scripted';
    const hits = named(ref);
    // The page can copy a ref onto another element: one that names two names neither.
    if (hits.length !== 1) return hits.length ? 'copied' : 'none';
    const el = hits[0];
    if (!(el instanceof HTMLInputElement) || !isKind(el, kind)) return 'kind';
    if (!visible(el)) return 'hidden';
    const to = sends(el);
    if (value === null) return (top ? 'ok' : `ok#${born}`) + (to ? ` ${to}` : '');
    if (to !== asked) return 'sends';
    // The page hears the focus before anything is in the field, and may change the form then.
    el.focus();
    const still = named(ref);
    if (still.length !== 1 || still[0] !== el || !isKind(el, kind) || !visible(el)) return 'none';
    if (sends(el) !== asked) return 'sends';
    given.add(value);
    filledHere = true;
    put(el, value);
    said = '';
    report();
    // The page's own handlers ran: one that emptied the field, or took it away, has no sign-in.
    return el.isConnected && el.value ? 'filled' : 'cleared';
  };
  // Trek filled a payment into this document (`payments.js`): it counts as filled, also when the
  // back/forward cache brings it back.
  globalThis.__trekMarkFilled = () => { filledHere = true; said = ''; report(); return 'ok'; };
  report();
})();
