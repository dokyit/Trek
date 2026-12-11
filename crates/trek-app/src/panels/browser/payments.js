// Trek's payment fill (macOS), in a content world of Trek's own (`TrekPayments`): no page script
// can see or call it. In every frame it says, once, that it has card fields; Trek then fills an
// approved purchase's card into the frames it trusts (the approved merchant's top page, a payment
// processor's card fields), with the values as the call's arguments, never in the script's text.
(() => {
  if (globalThis.__trekPayFill) return;
  const post = (m) => {
    try { webkit.messageHandlers.trekPayments.postMessage(JSON.stringify(m)); } catch (_) {}
  };
  const auto = (el) => (el.getAttribute('autocomplete') || '').toLowerCase();
  // What a field takes, from what it says about itself. Strict in a merchant's own page (its
  // autocomplete alone); a little wider in a processor's frame, which holds card fields only.
  const kindOf = (el, wide) => {
    const a = auto(el);
    if (a.includes('cc-number')) return 'number';
    if (a.includes('cc-exp-month')) return 'month';
    if (a.includes('cc-exp-year')) return 'year';
    if (a.includes('cc-exp')) return 'exp';
    if (a.includes('cc-csc')) return 'cvc';
    if (a.includes('cc-name')) return 'name';
    if (a.includes('postal-code')) return 'postal';
    if (!wide) return '';
    const n = [el.name, el.id, el.getAttribute('data-elements-stable-field-name'),
      el.getAttribute('data-fieldtype'), el.getAttribute('aria-label'), el.placeholder]
      .filter(Boolean).join(' ').toLowerCase();
    if (/encryptedcardnumber|cardnumber|card-number|card number/.test(n)) return 'number';
    if (/encryptedexpirydate|expiry|expiration|exp-date|mm ?\/ ?yy/.test(n)) return 'exp';
    if (/encryptedsecuritycode|cvc|cvv|security ?code|verification_value/.test(n)) return 'cvc';
    if (/postal|zip/.test(n)) return 'postal';
    if (/^name$|cardholder|holder/.test(n)) return 'name';
    return '';
  };
  const fields = (wide) => {
    const out = {};
    for (const el of document.querySelectorAll('input, textarea')) {
      if (el.type === 'hidden' || el.disabled || el.readOnly) continue;
      const k = kindOf(el, wide);
      if (k && !out[k]) out[k] = el;
    }
    return out;
  };
  const steering = () => document.querySelector(
    '.AiAgentPaymentSteering input, input.AiAgentPaymentSteering, .AiAgentPaymentSteering textarea');
  const set = (el, v) => {
    const proto = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    el.focus();
    Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    el.blur();
  };
  // Fill what this frame has. `refs`: the agent's field refs, for the top page only.
  globalThis.__trekPayFill = (top, refs, v) => {
    const filled = [];
    if (v.token) {
      const el = steering();
      if (el) { set(el, v.token); filled.push('token'); }
      return JSON.stringify(filled);
    }
    const byRef = {};
    if (top && refs) {
      for (const [k, r] of Object.entries(refs)) {
        const el = document.querySelector('[data-trek-ref="' + String(r).replace(/["\\]/g, '') + '"]');
        if (el && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) byRef[k] = el;
      }
    }
    const found = Object.assign(fields(!top), byRef);
    const put = (k, value) => { if (found[k] && value) { set(found[k], value); filled.push(k); } };
    put('number', v.number);
    put('exp', v.exp);
    put('month', v.month);
    put('year', v.year);
    put('cvc', v.cvc);
    put('name', v.name);
    put('postal', v.postal);
    return JSON.stringify(filled);
  };
  if (window === window.top) post({ top: true });
  let said = false;
  const look = () => {
    if (said) return;
    const has = Object.keys(fields(window !== window.top)).length > 0 || !!steering();
    if (has) { said = true; post({ fields: true }); }
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', look, { once: true });
  } else {
    look();
  }
  // Card fields often come later (a checkout's second step).
  const seen = new MutationObserver(() => { look(); if (said) seen.disconnect(); });
  const start = () => seen.observe(document.documentElement || document, { childList: true, subtree: true });
  if (document.documentElement) start(); else document.addEventListener('DOMContentLoaded', start, { once: true });
  setTimeout(() => seen.disconnect(), 120000);
})();
