// A sign-in page as Trek's fill script (`passwords.js`) sees it, small enough to hold in a test.
// stdin: [the script, the page's address, its markup as [tag, attributes, parent's id], steps].
// A parent written `shadow:<id>` puts the element at the top of that element's open shadow root.
// stdout: what `steps` evaluated to, JSON. `sent` is what the script told Trek; `fire(type, id,
// extra)` sends a trusted event of the user's to the element with that id, as the document hears it.
// The address's fragment says where the page is: `#in-a-frame` (the page around it is another
// window), `#tiny` (a frame too small for a sign-in), `#sandboxed` (an origin all its own); join
// them with `+`.
const vm = require('vm');
const [script, address, markup, steps] = JSON.parse(require('fs').readFileSync(0, 'utf8'));
const all = [];
const url = new URL(address);
const flags = url.hash.slice(1).split('+');
// A document, or an open shadow root: what `querySelectorAll` on it reaches.
class Root {
  constructor(host) { this.host = host; this.handlers = []; this.nodeType = host ? 11 : 9; }
  getRootNode() { return this; }
  querySelectorAll(sel) { return find(sel).filter((e) => e.root === this); }
  querySelector(sel) { return this.querySelectorAll(sel)[0] || null; }
  addEventListener(kind, f) { this.handlers.push([kind, f]); }
}
const page = new Root(null);
class Element {
  constructor(tag, attrs, parent, root) {
    this.tagName = tag.toUpperCase(); this.attrs = attrs; this.parentElement = parent; this.root = root;
    this.shadowRoot = null; this.isConnected = true; this.handlers = []; this.nodeType = 1;
    all.push(this);
  }
  getAttribute(n) { return n in this.attrs ? String(this.attrs[n]) : null; }
  get id() { return this.attrs.id || ''; }
  get name() { return this.attrs.name || ''; }
  get placeholder() { return this.attrs.placeholder || ''; }
  get autocomplete() { return this.attrs.autocomplete || ''; }
  // A form owner is in the element's own tree: a field in a shadow root has none outside it.
  get form() {
    if (this.attrs.form) return all.find((e) => e.id === this.attrs.form && e.root === this.root) || null;
    for (let p = this.parentElement; p; p = p.parentElement) if (p.tagName === 'FORM') return p;
    return null;
  }
  getBoundingClientRect() { return this.attrs.gone ? { width: 0, height: 0 } : { width: 200, height: 30 }; }
  querySelectorAll(sel) { return find(sel).filter((e) => { if (e.root !== this.root) return false; for (let p = e.parentElement; p; p = p.parentElement) if (p === this) return true; return false; }); }
  matches(sel) { return find(sel).includes(this); }
  getRootNode() { return this.root; }
  contains(el) { for (let p = el; p; p = p.parentElement) if (p === this) return true; return false; }
  // In one tree, the markup's order is the page's: 4 when `other` comes after.
  compareDocumentPosition(other) { return all.indexOf(other) > all.indexOf(this) ? 4 : 2; }
  focus() { this.dispatchEvent({ type: 'focus' }); }
  addEventListener(kind, f) { this.handlers.push([kind, f]); }
  dispatchEvent(e) { for (const [kind, f] of this.handlers) if (kind === e.type) f.call(this, e); }
}
class HTMLInputElement extends Element {
  constructor(...a) { super(...a); this.held = ''; }
  get value() { return this.held; }
  set value(v) { this.held = String(v); }
  get type() { const t = (this.attrs.type || 'text').toLowerCase(); return ['password', 'email', 'tel', 'number', 'text', 'submit', 'image', 'hidden'].includes(t) ? t : 'text'; }
}
class HTMLButtonElement extends Element {
  get type() { const t = (this.attrs.type || '').toLowerCase(); return ['button', 'reset'].includes(t) ? t : 'submit'; }
}
class HTMLFormElement extends Element {
  // The controls by the form itself; a control called `action` hides the property, as in a page.
  get elements() { return all.filter((e) => e.form === this && e.type !== 'image'); }
  get action() { return this.elements.find((e) => e.name === 'action') || new URL(this.attrs.action || '', address).href; }
}
const find = (sel) => {
  if (sel === '*') return all.slice();
  return all.filter((e) => sel.split(/\s*,\s*/).some((one) => {
    const m = /^([a-z]*)(?:\[([a-z-]+)=([a-z]+)\])?$/.exec(one);
    return m && (!m[1] || e.tagName === m[1].toUpperCase()) && (!m[2] || (e[m[2]] ?? e.attrs[m[2]]) === m[3]);
  }));
};
for (const [tag, attrs, parent] of markup) {
  const Kind = tag === 'input' ? HTMLInputElement : tag === 'button' ? HTMLButtonElement : tag === 'form' ? HTMLFormElement : Element;
  const shadow = typeof parent === 'string' && parent.startsWith('shadow:');
  const up = parent ? all.find((e) => e.id === (shadow ? parent.slice(7) : parent)) : null;
  if (shadow && !up.shadowRoot) up.shadowRoot = new Root(up);
  new Kind(tag, attrs, shadow ? null : up, shadow ? up.shadowRoot : up ? up.root : page);
}
const sent = [];
// The path an event takes up from `el`, out of each shadow root by its host, as `composedPath`.
const pathOf = (el) => {
  const out = [];
  for (let at = el; at;) {
    out.push(at);
    at = at.parentElement || (at.root.host || null);
  }
  return out;
};
// The user's own event at `id`, as the document's listeners hear it: its target is the outermost
// shadow root's host, and its path goes inside.
const fire = (type, id, extra = {}) => {
  const el = all.find((e) => e.id === id);
  const path = pathOf(el);
  const target = path.filter((e) => e.root === page)[0] || el;
  const e = { type, isTrusted: true, target, composedPath: () => path, ...extra };
  for (const [kind, f] of page.handlers) if (kind === type) f.call(page, e);
  return e;
};
const document = Object.assign(page, {
  baseURI: address, readyState: 'complete', documentElement: null,
});
const sandbox = {
  Element, HTMLInputElement, HTMLFormElement, HTMLTextAreaElement: class {}, URL, JSON, Date, Set, WeakSet, sent, console,
  location: {
    href: url.href, protocol: url.protocol, origin: url.origin,
    // A frame's: the page around it, at another origin.
    ancestorOrigins: flags.includes('in-a-frame') ? ['https://page.example'] : [],
  },
  origin: flags.includes('sandboxed') ? 'null' : url.origin,
  innerWidth: flags.includes('tiny') ? 90 : 800, innerHeight: flags.includes('tiny') ? 40 : 600,
  crypto: require('crypto').webcrypto,
  document,
  Event: class { constructor(type, o) { this.type = type; Object.assign(this, o); } },
  InputEvent: class { constructor(type, o) { this.type = type; Object.assign(this, o); } },
  MutationObserver: class { observe() {} disconnect() {} },
  getComputedStyle: () => ({ visibility: 'visible', display: 'block', opacity: '1' }),
  addEventListener() {}, setTimeout() {}, clearTimeout() {}, navigator: {},
  webkit: { messageHandlers: {
    trekPasswords: { postMessage: (m) => sent.push(JSON.parse(m)) },
    trekPayments: { postMessage: (m) => sent.push(JSON.parse(m)) },
  } },
  el: (id) => all.find((e) => e.id === id),
  fire,
  setImmediate,
};
// Linux's line from a frame: what the script said down it, and Trek's reply to the last.
if (flags.includes('with-a-line')) {
  const line = { said: [], reply: null };
  sandbox.line = line;
  sandbox.webkit.messageHandlers.trekPasswordsLine = {
    postMessage: (m) => { line.said.push(JSON.parse(m)); return new Promise((ok) => { line.reply = ok; }); },
  };
}
sandbox.window = sandbox; sandbox.self = sandbox;
sandbox.top = flags.includes('in-a-frame') ? {} : sandbox;
const ctx = vm.createContext(sandbox);
vm.runInContext(script, ctx);
const out = vm.runInContext(steps, ctx);
Promise.resolve(out).then((v) => process.stdout.write(JSON.stringify(v === undefined ? null : v)));
