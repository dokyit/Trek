// Saved passwords in Trek's Browser (macOS): this script runs in a content world of Trek's own
// (`TrekPasswords`), in the top frame only, so the page's scripts can't see it, call it, or
// replace what it uses. The page's DOM is shared; nothing else is.
//
// It tells Trek three things, as text, through the one handler that exists in this world
// (`trekPasswords`; WebKit says which frame and origin each message came from, so nothing here
// is believed about where it runs):
//   {kind: "fields", password, username}  the page has a password field (or a user-name field
//                                          of a sign-in) the user can see: Trek may offer to fill
//   {kind: "username", username}           a sign-in's first step, the account without the
//                                          password (it is remembered for the next step)
//   {kind: "submitted", username, password} the user sent a password: Trek may offer to save it
// A submission counts only from the user's own input (a trusted click or Enter, or a submit while
// the page has the user's activation), never from an event the page's script made up: WebKit
// marks the submit a script's `button.click()` or `requestSubmit()` causes as trusted, so a submit
// needs the user's activation too.
//
// It fills only when Trek calls `__trekFill` in this world, after the user picked an account on
// Trek's own bar and Touch ID confirmed it: never by itself, and only while the page is still at
// the origin Trek offered the password for.
(() => {
  if (globalThis.__trekPasswords) return;
  globalThis.__trekPasswords = true;
  const handler = globalThis.webkit && webkit.messageHandlers && webkit.messageHandlers.trekPasswords;
  if (!handler) return;
  const post = (m) => { try { handler.postMessage(JSON.stringify(m)); } catch (_) {} };
  // Taken now, from this world's own prototypes: the page can't swap them in this world.
  const valueSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
  const USER_HINT = /user|login|email|e-mail|account|identifier|phone/i;

  function visible(el) {
    if (!el || el.disabled || el.readOnly) return false;
    const r = el.getBoundingClientRect();
    if (r.width < 4 || r.height < 4) return false;
    const s = getComputedStyle(el);
    return s.visibility !== 'hidden' && s.display !== 'none' && Number(s.opacity) > 0.05;
  }
  const passwordFields = () =>
    [...document.querySelectorAll('input[type=password]')].filter(visible);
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
  // its form (or the document, for a page without forms).
  function userFieldFor(pw) {
    const scope = (pw && pw.form) || document;
    const inputs = [...scope.querySelectorAll('input')].filter(visible);
    const at = pw ? inputs.indexOf(pw) : inputs.length;
    const before = inputs.slice(0, at < 0 ? inputs.length : at).reverse();
    return before.find(isUserField) || before.find((el) =>
      ['text', 'email', 'tel'].includes((el.type || 'text').toLowerCase())) || null;
  }
  function loneUserField() {
    return [...document.querySelectorAll('input')].filter(visible).find(isUserField) || null;
  }

  // What this document has been through, kept in this world (so a page the back/forward cache
  // brings back still has it): an agent ran a script in it (Trek fills such a page only after a
  // reload), and Trek filled a password into it.
  let scripted = false;
  let filledHere = false;
  globalThis.__trekScripted = () => { scripted = true; said = ''; report(); return 'ok'; };
  let said = '';
  function report() {
    const pw = passwordFields();
    const user = pw.length ? userFieldFor(pw[0]) : loneUserField();
    const now = JSON.stringify({ kind: 'fields', password: pw.length > 0, username: !!user, scripted, filled: filledHere });
    if (now !== said) { said = now; post(JSON.parse(now)); }
  }
  let timer = 0;
  const soon = () => { clearTimeout(timer); timer = setTimeout(report, 250); };
  new MutationObserver(soon).observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['type', 'style', 'class', 'hidden'] });
  addEventListener('DOMContentLoaded', report);
  addEventListener('load', report);
  addEventListener('pageshow', () => { said = ''; report(); });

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
    if (!e.isTrusted) return;
    if (e.type === 'submit' && !activated()) return;
    const pw = passwordFields().find((f) => f.value);
    if (pw) {
      if (pw.value.length > 4096) return;
      const user = userFieldFor(pw);
      const key = `${user ? user.value : ''}\u0000${pw.value}`;
      if (key === sent) return;
      sent = key;
      // A new-password form (sign-up, change) names the new one: the last filled password field.
      const filled = passwordFields().filter((f) => f.value);
      const chosen = filled.length > 1 ? filled[filled.length - 1] : pw;
      post({ kind: 'submitted', username: user ? user.value.slice(0, 4096) : '', password: chosen.value });
      return;
    }
    const user = loneUserField();
    if (user && user.value) post({ kind: 'username', username: user.value.slice(0, 4096) });
  }
  document.addEventListener('submit', capture, true);
  document.addEventListener('click', (e) => {
    const b = e.target instanceof Element && e.target.closest('button, input[type=submit], input[type=image], [role=button]');
    if (b && !(b.type && ['button', 'reset'].includes(b.type) && b.tagName === 'INPUT')) capture(e);
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && e.target instanceof HTMLInputElement) capture(e);
  }, true);

  function put(el, value) {
    el.focus();
    valueSetter.call(el, value);
    el.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: 'insertReplacementText', data: value }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }
  // Fill the account Trek's user picked: `expected` is the origin Trek offered it for.
  globalThis.__trekFill = (expected, username, password) => {
    if (location.origin !== expected || window.top !== window) return 'moved';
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
  report();
})();
