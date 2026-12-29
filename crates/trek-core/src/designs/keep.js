// The page as it is in a window of the usual height, before it's given one as tall as itself: what
// its own rules reckon from the window's height comes to the same there. Asked in the usual one, once
// its scrollbars are gone (`BARE_JS`): the tall one has none, and what's as wide as the page would
// grow there.
(() => {
  const high = innerHeight, wide = innerWidth;
  const of = { h: high, b: high, min: Math.min(wide, high), max: Math.max(wide, high) };
  // `100svh`, but not in a string, an address or a name.
  const SIZE = /("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|url\([^)]*\))|(^|[^\w.#-])([+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?)[sld]?v(h|b|min|max)\b/gi;
  const SOME = /v(?:h|b|min|max)\b/i;
  const fixed = (text) => text.replace(SIZE, (all, kept, before, n, by) =>
    kept ? all : `${before}${+(n * of[by.toLowerCase()] / 100).toFixed(4)}px`);
  const sizes = (style) => {
    if (!SOME.test(style.cssText)) return;
    for (const p of [...style]) {
      const is = style.getPropertyValue(p), to = fixed(is);
      if (is !== to) style.setProperty(p, to, style.getPropertyPriority(p));
    }
    // What's written short, with a variable in it, has no value of its own to change.
    const all = style.cssText, to = fixed(all);
    if (all !== to) style.cssText = to;
  };
  // What it asks of the window's height is answered now, once and for all.
  const asked = (media) => media.replace(/\((?:[^()]|\([^()]*\))*\)/g, (part) =>
    /height|aspect-ratio|orientation/i.test(part) ? (matchMedia(part).matches ? '(min-width: 0px)' : '(max-width: 0px)') : part);
  const medium = (list) => { const to = asked(list.mediaText); if (to !== list.mediaText) list.mediaText = to; };
  let unread = false;
  const sheet = (s) => {
    try { if (s.media) medium(s.media); rules(s.cssRules); } catch { unread = true; }
  };
  const rules = (list) => {
    for (const r of list) {
      try { if (r.media) medium(r.media); if (r.style) sizes(r.style); } catch { /* as it was */ }
      if (r.styleSheet) sheet(r.styleSheet);
      else if (r.cssRules) rules(r.cssRules);
    }
  };
  const roots = [document];
  for (const root of roots) {
    for (const s of [...root.styleSheets, ...(root.adoptedStyleSheets || [])]) sheet(s);
    for (const e of root.querySelectorAll('*')) {
      if (e.shadowRoot) roots.push(e.shadowRoot);
      if (e.style && e.hasAttribute('style')) sizes(e.style);
      if (e.localName === 'source' && e.media) { const to = asked(e.media); if (to !== e.media) e.media = to; }
    }
  }
  // How tall everything is, for what grows all the same: as tall as what it's in, or by a script.
  const all = [...document.querySelectorAll('body, body *')];
  globalThis.__trekTall = new Map(all.map((e) => [e, e.offsetHeight]));
  // And how wide, where a sheet of another server's can't be read. Not what's still to load, and
  // not words, which may be others by then.
  globalThis.__trekWide = new Map();
  if (unread) {
    const loads = new Set();
    for (const i of document.images) if (!i.complete) for (let e = i; e; e = e.parentElement) loads.add(e);
    for (const e of all) if (!loads.has(e) && (e.childElementCount || !e.textContent.trim())) globalThis.__trekWide.set(e, e.offsetWidth);
  }
  return '1';
})()
