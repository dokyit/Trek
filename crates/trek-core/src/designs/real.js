// What a real page says and shows, for a design that starts from it (`real::Real`, as JSON): its
// words in the order they're read, its pictures, its logo, its fonts and where it leads. The page
// is someone else's, so every list and every word taken from it has a length here, and again where
// it's read.
(() => {
  const cut = (s, n) => { const w = String(s || '').trim().replace(/\s+/g, ' '); return [...w].length > n ? [...w].slice(0, n).join('') + '…' : w; };
  const own = location.protocol + '//' + location.host;
  // A picture's address. One that came with a page from a file is its name there.
  const at = (u) => {
    try {
      const a = new URL(u, document.baseURI);
      if (/^https?:$/.test(a.protocol) && !location.host.startsWith('trek-artifact.')) return a.href.length < 4096 ? a.href : '';
      if (a.protocol + '//' + a.host === own) return 'own:' + decodeURIComponent(a.pathname.replace(/^\//, ''));
      return /^https?:$/.test(a.protocol) && a.href.length < 4096 ? a.href : '';
    } catch { return ''; }
  };
  const styles = new Map();
  const css = (e) => { let s = styles.get(e); if (!s) styles.set(e, s = getComputedStyle(e)); return s; };
  const shown = (e) => {
    if (e.checkVisibility && !e.checkVisibility({ opacityProperty: true, visibilityProperty: true })) return false;
    const r = e.getBoundingClientRect();
    return r.width > 1 && r.height > 1 && r.right > 0 && r.bottom + scrollY > 0;
  };
  const box = (e) => { const r = e.getBoundingClientRect(); return { x: Math.round(r.left + scrollX), y: Math.round(r.top + scrollY), w: Math.round(r.width), h: Math.round(r.height) }; };

  // The words, block by block.
  const words = [], blocks = new Map();
  const blockOf = (e) => {
    if (blocks.has(e)) return blocks.get(e);
    let b = e;
    while (b.parentElement && b !== document.body && b.tagName !== 'BUTTON' && css(b).display.startsWith('inline') && css(b).display !== 'inline-block') b = b.parentElement;
    blocks.set(e, b);
    return b;
  };
  const kind = (b) => {
    const h = b.closest('h1, h2, h3, h4, h5, h6');
    if (h) return h.tagName.toLowerCase();
    if (b.closest('button, [role=button]')) return 'button';
    if (b.closest('nav, [role=navigation]')) return 'nav';
    if (b.closest('footer')) return 'foot';
    if (b.closest('blockquote, q')) return 'quote';
    if (b.closest('pre, code')) return 'code';
    if (b.closest('li')) return 'item';
    if (b.closest('a')) return 'link';
    return 'text';
  };
  let block = null, line = '', count = 0;
  const flush = () => {
    const said = cut(line, 600);
    line = '';
    if (!block || !said || words.length >= 700) return;
    const a = block.closest('a[href]') || (block.querySelectorAll('a[href]').length === 1 ? block.querySelector('a[href]') : null);
    let to = '';
    try { to = a ? new URL(a.getAttribute('href'), document.baseURI).pathname.slice(0, 200) : ''; } catch { /* no address */ }
    words.push({ is: kind(block), words: said, to });
  };
  if (document.body) {
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n; (n = walk.nextNode()) && ++count < 40000;) {
      const e = n.parentElement;
      if (!e || !n.data.trim() || e.closest('script, style, noscript, template, svg, textarea, select')) { if (block && n.data) line += ' '; continue; }
      if (!shown(e)) continue;
      const b = blockOf(e);
      if (b !== block) { flush(); block = b; }
      line += n.data;
    }
    flush();
  }

  // The pictures, the largest first; the logo before them.
  const pictures = [], known = new Set();
  const isLogo = (e) => {
    const b = box(e);
    if (b.y > 400 || b.w > 420) return false;
    const said = [e.id, e.getAttribute('class'), e.getAttribute('alt'), e.getAttribute('src'), e.getAttribute('aria-label')].join(' ');
    const home = e.closest('a[href]');
    let leads = false;
    try { leads = !!home && new URL(home.href).pathname === '/' && new URL(home.href).host === location.host; } catch { /* no address */ }
    return /logo|wordmark|brand/i.test(said + ' ' + (home ? home.className + ' ' + (home.getAttribute('aria-label') || '') : '')) || (leads && !!e.closest('header, nav, [role=banner]'));
  };
  const add = (src, e, what, more) => {
    const from = at(src);
    if (!from || known.has(from) || pictures.length >= 160) return;
    known.add(from);
    pictures.push({ from, what: isLogo(e) ? 'logo' : what, alt: cut(e.getAttribute('alt') || e.getAttribute('aria-label') || '', 160), ...box(e), ...more });
  };
  for (const e of [...document.images].slice(0, 800)) {
    if (shown(e)) add(e.currentSrc || e.src, e, 'picture', { wide: e.naturalWidth, tall: e.naturalHeight });
  }
  for (const e of [...document.querySelectorAll('video[poster]')].slice(0, 20)) if (shown(e)) add(e.poster, e, 'film', {});
  let looked = 0;
  for (const e of document.querySelectorAll('body, body *')) {
    if (++looked > 12000) break;
    const bg = css(e).backgroundImage;
    if (!bg || !bg.includes('url(') || !shown(e)) continue;
    for (const m of bg.matchAll(/url\((["']?)(.*?)\1\)/g)) if (!m[2].startsWith('data:')) add(m[2], e, 'ground', {});
  }
  // Drawings in the page itself: the logo, and those large enough to be one. A small one is often
  // somebody's sign, and is called what the words beside it say.
  const drawings = [];
  // What it's called, and how near that stands: a word in a headline is no name.
  const beside = (e) => {
    const own = e.getAttribute('aria-label') || (e.querySelector(':scope > title') || {}).textContent;
    if (own) return [cut(own, 60), 0];
    for (let p = e.parentElement, n = 1; p && n < 5; p = p.parentElement, n++) {
      const said = cut(p.innerText, 60);
      if (said) return said.length > 40 ? ['', 9] : [said, p.closest('h1, h2, h3') ? 8 : n];
    }
    return ['', 9];
  };
  const drawn = new Map();
  for (const e of [...document.querySelectorAll('svg')].slice(0, 400)) {
    if (e.parentElement && e.parentElement.closest('svg') || !shown(e)) continue;
    const b = box(e), logo = isLogo(e);
    if (!logo && (b.w < 24 || b.h < 24) || drawings.length >= 48) continue;
    const c = e.cloneNode(true);
    c.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
    if (!c.getAttribute('viewBox')) c.setAttribute('viewBox', `0 0 ${b.w} ${b.h}`);
    c.setAttribute('width', b.w); c.setAttribute('height', b.h);
    // What it takes from the page round it goes with it.
    const now = css(e);
    c.setAttribute('style', `color:${now.color};fill:${now.fill};stroke:${now.stroke}`);
    // A shape it borrows from elsewhere on the page is put in; one from a file is fetched later.
    const borrows = [];
    for (const u of [...c.querySelectorAll('use')].slice(0, 20)) {
      const of = (u.getAttribute('href') || u.getAttribute('xlink:href') || '');
      const there = of.startsWith('#') && document.getElementById(of.slice(1));
      if (!there) {
        const [file, id] = of.split('#'), from = file && id && at(file);
        if (from) { borrows.push(from); u.removeAttribute('xlink:href'); u.setAttribute('href', from + '#' + id); } else u.remove();
        continue;
      }
      const g = document.createElementNS('http://www.w3.org/2000/svg', 'g');
      if (there.getAttribute('viewBox') && !e.getAttribute('viewBox')) c.setAttribute('viewBox', there.getAttribute('viewBox'));
      for (const a of u.attributes) if (!/href$|^(id|x|y|width|height)$/.test(a.name)) g.setAttribute(a.name, a.value);
      // A symbol lends what's in it, a shape itself.
      if (/^(symbol|svg)$/i.test(there.tagName)) for (const k of there.childNodes) g.append(document.importNode(k, true));
      else g.append(document.importNode(there, true));
      u.replaceWith(g);
    }
    c.querySelectorAll('script, foreignObject').forEach((x) => x.remove());
    const code = new XMLSerializer().serializeToString(c);
    const [alt, far] = beside(e), same = drawn.get(c.innerHTML);
    if (same) { if (far < same.far) { same.far = far; same.of.alt = alt; } continue; }
    if (code.length > 60000) continue;
    const of = { code, logo, alt, borrows, ...b };
    drawn.set(c.innerHTML, { of, far });
    drawings.push(of);
  }

  // The fonts it's drawn with, and where they come from.
  const faces = [], sheets = [], used = new Set();
  const plain = (f) => String(f).replace(/^["']|["']$/g, '').trim();
  document.fonts.forEach((f) => { if (f.status === 'loaded') used.add(plain(f.family)); });
  const read = (rules, base, deep) => {
    for (const r of rules) {
      if (faces.length > 300) return;
      if (r.type === 5) {
        const s = r.style, family = plain(s.getPropertyValue('font-family'));
        if (!used.has(family)) continue;
        const src = [...s.getPropertyValue('src').matchAll(/url\((["']?)(.*?)\1\)/g)].map((m) => { try { return at(new URL(m[2], base).href); } catch { return ''; } }).filter(Boolean).slice(0, 4);
        if (src.length) faces.push({ family, weight: cut(s.getPropertyValue('font-weight'), 20), style: cut(s.getPropertyValue('font-style'), 20), range: cut(s.getPropertyValue('unicode-range'), 200), src });
      } else if (r.cssRules && deep < 4) read(r.cssRules, base, deep + 1);
      else if (r.styleSheet && deep < 4) { try { read(r.styleSheet.cssRules, r.styleSheet.href || base, deep + 1); } catch { if (r.styleSheet.href) sheets.push(at(r.styleSheet.href)); } }
    }
  };
  for (const s of [...document.styleSheets].slice(0, 60)) {
    try { read(s.cssRules, s.href || document.baseURI, 0); } catch { if (s.href) sheets.push(at(s.href)); }
  }

  // Where it leads: its own menu first, then the rest.
  const leads = [], paths = new Set([location.pathname.replace(/\/$/, '')]);
  const links = [...document.querySelectorAll('header a[href], nav a[href], [role=navigation] a[href]'), ...document.querySelectorAll('footer a[href]')];
  for (const a of links.slice(0, 400)) {
    let u;
    try { u = new URL(a.getAttribute('href'), document.baseURI); } catch { continue; }
    const path = u.pathname.replace(/\/$/, ''), name = cut(a.textContent || a.getAttribute('aria-label'), 40);
    if (u.host !== location.host || !/^https?:$/.test(u.protocol) || !name || paths.has(path) || leads.length >= 40) continue;
    paths.add(path);
    leads.push({ name, to: u.origin + u.pathname, foot: !!a.closest('footer') });
  }
  const nav = performance.getEntriesByType('navigation')[0];
  const signs = [...document.querySelectorAll('input[type=password]')].some(shown);
  return JSON.stringify({ title: cut(document.title, 200), about: cut((document.querySelector('meta[name=description]') || {}).content, 400), signs, status: nav && nav.responseStatus || 0, words, pictures, drawings, families: [...used].slice(0, 20), faces, sheets: sheets.filter(Boolean).slice(0, 12), leads });
})()
