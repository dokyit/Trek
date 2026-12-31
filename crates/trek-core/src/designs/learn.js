// What a page looks like, measured from it as it's drawn, not read out of its CSS: what's used
// most comes first. Its answer is `style::Measured`, as JSON. The page is someone else's, so every
// list and every word taken from it has a length here, and again where it's read.
(() => {
  const dot = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const known = new Map();
  // '#rrggbb', '#rrggbb at 40 %', or null for one that isn't seen. Any notation: it's drawn.
  const hex = (c) => {
    if (known.has(c)) return known.get(c);
    let v;
    const plain = /^rgba?\(([\d.]+), ([\d.]+), ([\d.]+)(?:, ([\d.]+))?\)$/.exec(c);
    if (plain) v = [+plain[1], +plain[2], +plain[3], plain[4] === undefined ? 1 : +plain[4]];
    else if (dot) {
      dot.clearRect(0, 0, 1, 1); dot.fillStyle = '#000'; dot.fillStyle = c; dot.fillRect(0, 0, 1, 1);
      const d = dot.getImageData(0, 0, 1, 1).data; v = [d[0], d[1], d[2], d[3] / 255];
    } else v = [0, 0, 0, 0];
    const h = '#' + v.slice(0, 3).map((n) => Math.round(n).toString(16).padStart(2, '0')).join('').toUpperCase();
    const said = v[3] < 0.02 ? null : v[3] < 0.98 ? h + ' at ' + Math.round(v[3] * 100) + ' %' : h;
    known.set(c, said);
    return said;
  };
  const cut = (s, n) => { const w = String(s).trim().replace(/\s+/g, ' '); return [...w].length > n ? [...w].slice(0, n).join('') : w; };
  const add = (o, k, n, eg, more) => {
    if (!k) return;
    let at = o.get(k);
    if (!at) { if (o.size > 400) return; o.set(k, at = { n: 0, eg: [], ...more }); }
    at.n += n;
    if (eg && at.eg.length < 3 && !at.eg.includes(eg)) at.eg.push(eg);
  };
  const [ground, ink, line, type, gaps, pads, round, shade, controls, edges] = Array.from({ length: 10 }, () => new Map());
  const say = (e) => cut(e.textContent.slice(0, 400) || e.getAttribute('aria-label') || e.getAttribute('placeholder') || e.tagName.toLowerCase(), 28);
  const px = (v) => Math.round(parseFloat(v) * 10) / 10 || 0;
  // As wide as what's laid out on it: `innerWidth` counts a scrollbar beside it, too.
  const wide = Math.max(1, (document.scrollingElement || document.documentElement).clientWidth), long = Math.max(1, document.documentElement.scrollHeight);
  // From the page's own folder: what it was served from is Trek's, and new each time.
  const own = (u) => { try { const a = new URL(u, document.baseURI); return a.protocol === location.protocol && a.host === location.host ? decodeURIComponent(a.pathname.replace(/^\//, '')) : ''; } catch { return ''; } };
  let image = null, count = 0;
  // Where one is, lit up in a menu, looks like a button and isn't one: the others beside it are
  // as tall and have no ground.
  const lit = (e) => {
    const menu = e.closest('nav, aside, ul, [role=navigation]'), tall = e.offsetHeight;
    return e.matches('[aria-current]') || (menu && [...menu.querySelectorAll('a, button')].slice(0, 60)
      .filter((o) => o !== e && Math.abs(o.offsetHeight - tall) < 2 && !hex(getComputedStyle(o).backgroundColor)).length > 1);
  };
  // Every text as it stands, whole: what a sentence has inside it is part of it.
  // What the page lies on. Its own colour comes first; then that of a gradient in its place, the one
  // it has most of; then that of what covers all of it; then what the engine paints where nothing
  // else is, light or dark as the page has it.
  const ground0 = (() => {
    const flat = (e) => hex(getComputedStyle(e).backgroundColor), body = document.body, html = document.documentElement;
    const blend = (e) => {
      const n = new Map();
      for (const c of getComputedStyle(e).backgroundImage.slice(0, 4000).match(/\b(?:rgba?|hsla?|color|lab|lch|oklab|oklch)\([^()]*\)/g) || []) {
        const h = hex(c); if (h && h.length === 7) n.set(h, (n.get(h) || 0) + 1);
      }
      return [...n].reduce((a, b) => (a && a[1] > b[1] ? a : b), null)?.[0];
    };
    const own = flat(body) || flat(html) || blend(body) || blend(html);
    if (own) return own;
    // All of it is what's between the margins: those of the first and last thing on it stand outside
    // everything, and whether a `min-height` holds the last one in is up to the engine. A first
    // section as tall as the window isn't all of a longer page.
    const at = body.getBoundingClientRect(), under = Math.max(0, html.getBoundingClientRect().bottom - at.bottom);
    const all = Math.max(html.clientHeight, long - Math.max(0, at.top + scrollY) - under);
    for (let e = body, deep = 0; e && deep < 6; deep++) {
      e = [...e.children].find((c) => { const r = c.getBoundingClientRect(); return r.width >= wide * 0.98 && r.height >= all * 0.9; });
      const of = e && (flat(e) || blend(e));
      if (of && of.length === 7) return of;
    }
    const none = document.createElement('i');
    none.style.display = 'none'; none.style.backgroundColor = 'Canvas';
    html.append(none);
    const said = flat(none);
    none.remove();
    return said || '#FFFFFF';
  })();
  const leaves = [], within = new Set(), made = [];
  for (const e of document.querySelectorAll('body, body *')) {
    if (++count > 20000) break;
    const s = getComputedStyle(e), r = e.getBoundingClientRect();
    if (r.width <= 1 || r.height <= 1 || s.visibility === 'hidden' || +s.opacity <= 0.05 || e.closest('svg svg, svg *')) continue;
    // Off the page's edge (a link for the keyboard alone): not seen either.
    if (r.right <= 0 || r.bottom + scrollY <= 0 || r.left >= wide) continue;
    const area = Math.min(r.width * r.height, wide * long), bg = hex(s.backgroundColor);
    if (e === document.body) add(ground, ground0, wide * long, '');
    else if (bg) add(ground, bg, area, say(e));
    let words = cut([...e.childNodes].filter((n) => n.nodeType === 3 && n.data.trim()).map((n) => n.data).join(' '), 180);
    // With what stands inside its lines, a link or a word in another weight.
    if (words && e.childElementCount && [...e.children].every((c) => getComputedStyle(c).display === 'inline')) words = cut(e.textContent.slice(0, 1000), 180);
    if (words) {
      const color = hex(s.color), size = px(s.fontSize) || 1;
      add(ink, color, words.length, cut(words, 28));
      const look = {
        family: s.fontFamily.slice(0, 200), size, weight: Math.round(+s.fontWeight) || 400, italic: s.fontStyle !== 'normal',
        line: s.lineHeight === 'normal' ? 0 : Math.round(parseFloat(s.lineHeight) / size * 100) / 100,
        track: s.letterSpacing === 'normal' ? 0 : Math.round(parseFloat(s.letterSpacing) / size * 1000) / 1000,
        caps: s.textTransform === 'uppercase', upright: s.writingMode !== 'horizontal-tb', ink: color || '',
      };
      const key = JSON.stringify([look.family, size, look.weight, look.italic, look.line, look.track, look.caps]);
      add(type, key, words.length, words, look);
      if (within.has(e.parentElement)) within.add(e);
      else if (leaves.length < 2000 && !/^(OPTION|SCRIPT|STYLE)$/.test(e.tagName)) {
        const own = [...e.childNodes].filter((n) => n.nodeType === 3 && n.data.trim()), at = document.createRange(); at.selectNodeContents(e);
        // Words beside a block of their own aren't one text with it.
        if ([...e.children].every((c) => getComputedStyle(c).display === 'inline')) { if (e.childElementCount) within.add(e); }
        else { at.setStartBefore(own[0]); at.setEndAfter(own.at(-1)); }
        const b = at.getBoundingClientRect();
        leaves.push({ e, words, whole: words.length < 180, key: key + color, look, l: b.left, t: b.top, w: b.width, h: b.height, rows: Math.max(1, Math.round(b.height / (parseFloat(s.lineHeight) || size * 1.25))) });
      }
    } else if (within.has(e.parentElement)) within.add(e);
    for (const [side, along] of [['Top', r.width], ['Right', r.height], ['Bottom', r.width], ['Left', r.height]]) {
      const w = parseFloat(s['border' + side + 'Width']), c = w && s['border' + side + 'Style'] !== 'none' && hex(s['border' + side + 'Color']);
      if (c) add(line, px(w) + ' px ' + c, along);
      const pad = Math.round(parseFloat(s['padding' + side]));
      if (pad > 0) add(pads, pad, 1);
    }
    if (/flex|grid/.test(s.display)) for (const g of [s.rowGap, s.columnGap]) { const v = Math.round(parseFloat(g)); if (v > 0) add(gaps, v, 1); }
    for (const side of ['Top', 'Bottom']) { const v = Math.round(parseFloat(s['margin' + side])); if (v > 0) add(gaps, v, 1); }
    const lined = parseFloat(s.borderTopWidth) && s.borderTopStyle !== 'none', q = parseFloat(s.borderTopLeftRadius) || 0;
    const full = s.borderTopLeftRadius.endsWith('%') ? q >= 50 : q > r.height / 2 - 1;
    if ((bg && e !== document.body && r.width < wide) || lined || s.boxShadow !== 'none') add(round, full ? 'round' : String(px(q)), 1, say(e));
    if (s.boxShadow !== 'none') add(shade, s.boxShadow.slice(0, 300), 1, say(e));
    // An outline drawn as an inner shadow is a line all the same.
    const drawn = lined ? [px(s.borderTopWidth), hex(s.borderTopColor)] : (() => {
      const m = /^(rgba?\([^)]*\)) 0px 0px 0px ([\d.]+)px inset$/.exec(s.boxShadow); return m ? [px(m[2]), hex(m[1])] : [0, null]; })();
    const said = say(e);
    if (r.height >= 20 && r.height <= 90 && r.width <= 420 && (bg || drawn[1])
      && (e.matches('button, input:not([type=hidden]), select, [role=button]') || e.tagName === 'A') && !lit(e)) {
      const hint = e.placeholder && !e.value ? hex(getComputedStyle(e, '::placeholder').color) : null;
      const look = { tag: /^(INPUT|SELECT)$/.test(e.tagName) ? 'field' : 'button', tall: Math.round(r.height), side: Math.round(parseFloat(s.paddingLeft)) || 0,
        ground: bg || '', ink: hint || hex(s.color) || '', family: s.fontFamily.slice(0, 200), size: px(s.fontSize), weight: Math.round(+s.fontWeight) || 400,
        track: s.letterSpacing === 'normal' ? 0 : Math.round(parseFloat(s.letterSpacing) / (parseFloat(s.fontSize) || 1) * 1000) / 1000,
        corner: full ? 999 : px(q), line: drawn[0], line_ink: drawn[1] || '' };
      add(controls, JSON.stringify(look), 1, said, look);
      if (made.length < 200) made.push({ e, r, look, words: cut(look.tag === 'button' ? e.textContent.slice(0, 200) : e.placeholder || (e.tagName === 'SELECT' ? e.selectedOptions[0]?.textContent || '' : e.value || ''), 40) });
    }
    if (e.tagName === 'IMG' && e.complete && e.naturalWidth > 80 && r.width > 80 && r.height > 80 && r.width < wide * 0.95) {
      const file = own(e.currentSrc || e.src);
      if (!image || area > image.w * image.h) image = { file: file.slice(0, 300), x: Math.round(r.left + scrollX), y: Math.round(r.top + scrollY), w: Math.round(r.width), h: Math.round(r.height), corner: px(q), shadow: s.boxShadow === 'none' ? '' : s.boxShadow.slice(0, 300) };
    }
    if (words || e.tagName === 'IMG') add(edges, Math.round(r.left), 1);
  }
  const faces = [];
  const rules = (sheet, base) => {
    let list; try { list = sheet.cssRules; } catch { return; }
    for (const r of list) {
      if (r.styleSheet) rules(r.styleSheet, r.styleSheet.href || base);
      else if (r.cssRules && !r.selectorText) rules(r, base);
      else if (r.constructor.name === 'CSSFontFaceRule' && faces.length < 24) {
        const v = (p) => r.style.getPropertyValue(p).slice(0, 200);
        const src = /url\(\s*["']?([^"')]+)["']?\s*\)/.exec(r.style.getPropertyValue('src').slice(0, 2000));
        let file = ''; try { file = src && !src[1].startsWith('data:') ? own(new URL(src[1], base).href) : ''; } catch { }
        faces.push({ family: v('font-family').replace(/["']/g, ''), file: file.slice(0, 300), weight: v('font-weight'), style: v('font-style'), stretch: v('font-stretch'), range: v('unicode-range') });
      }
    }
  };
  for (const s of document.styleSheets) rules(s, s.href || document.baseURI);
  // Things that stand together on the page, to show the style with: each text where it is among
  // the others. A made-up mixture would say what the page doesn't.
  const said = (o, x, y) => ({ ...o.look, words: o.words, x: Math.round(o.l - x), y: Math.round(o.t - y), w: Math.ceil(o.w), rows: o.rows });
  const latin = (w) => /\p{L}{3}/u.test(w), biggest = Math.max(0, ...leaves.filter((o) => !o.look.upright).map((o) => o.look.size));
  const lead = leaves.filter((o) => o.whole && !o.look.upright && latin(o.words) && (o.e.closest('h1') || o.look.size >= biggest * 0.55) && o.look.size >= 18).sort((a, b) => !!b.e.closest('h1') - !!a.e.closest('h1') || b.look.size - a.look.size)[0];
  const title = [];
  if (lead) {
    title.push(said(lead, lead.l, lead.t));
    const next = leaves.filter((o) => o !== lead && o.whole && !o.look.upright && o.key !== lead.key && Math.abs(o.l - lead.l) < 24 && o.t > lead.t + lead.h * 0.6 && o.t < lead.t + lead.h + Math.max(24, lead.look.size * 0.6) && o.words.length < 80).sort((a, b) => a.t - b.t)[0];
    if (next) title.push(said(next, lead.l, lead.t));
  }
  const groups = [], tried = new Set(), taken = new Set(title.length ? [lead.key] : []);
  for (const o of leaves) for (let e = o.e.parentElement, up = 0; e && e !== document.body && up < 5; e = e.parentElement, up++) {
    if (tried.has(e)) continue;
    tried.add(e);
    const r = e.getBoundingClientRect(), s = getComputedStyle(e);
    if (r.width < 90 || r.width > 640 || r.height < 36 || r.height > 320 || e.closest('nav, thead, tr, footer, button, a, label, select') || e.querySelector('button, input, select, textarea, img, video, canvas, svg, table') || made.some((m) => e.contains(m.e))) continue;
    const of = leaves.filter((x) => e.contains(x.e));
    if (of.length < 2 || of.length > 5 || of.includes(lead) || of.some((x) => !x.whole || x.look.upright)) continue;
    const looks = new Set(of.map((x) => x.key)), ground = hex(s.backgroundColor), line = ['Bottom', 'Left', 'Top'].map((v) => [px(s['border' + v + 'Width']), s['border' + v + 'Style'] !== 'none' && hex(s['border' + v + 'Color'])]).find(([w, c]) => w > 0 && w <= 2 && c);
    if (looks.size < 2) continue;
    const sizes = of.map((x) => x.look.size), painted = ground && ground !== ground0;
    const l = Math.min(...of.map((x) => x.l)), t = Math.min(...of.map((x) => x.t)), b = Math.max(...of.map((x) => x.t + x.h)), right = Math.max(...of.map((x) => x.l + x.w));
    groups.push({ e, looks, score: looks.size * 2 + (of.some((x) => x.words.length >= 45) ? 3 : 0) + Math.min(3, Math.max(...sizes) / Math.min(...sizes)) + (painted ? 1.5 : 0) - of.length * 0.3 - (right - l) * (b - t) / 90000,
      ground: painted ? ground : '', line: painted && line ? line[0] : 0, line_ink: painted && line ? line[1] : '', corner: px(s.borderTopLeftRadius), shadow: s.boxShadow === 'none' ? '' : s.boxShadow.slice(0, 300),
      pad: painted ? Math.min(32, Math.max(8, Math.round(l - r.left))) : 0, w: Math.ceil(right - l), h: Math.ceil(b - t), said: of.map((x) => said(x, l, t)) });
  }
  // The one that shows most, then one that shows what it didn't.
  const shown = [];
  while (shown.length < 2) {
    const next = groups.filter((g) => !shown.some((o) => o.e.contains(g.e) || g.e.contains(o.e))).map((g) => ({ g, fresh: [...g.looks].filter((k) => !taken.has(k)).length })).filter((n) => n.fresh >= (shown.length ? 2 : 1)).sort((a, b) => b.g.score + b.fresh - a.g.score - a.fresh)[0];
    if (!next) break;
    shown.push(next.g); next.g.looks.forEach((k) => taken.add(k));
  }
  // The buttons that stand side by side, and a field with its own label or words of its own.
  const rows = [], buttons = made.filter((m) => m.look.tag === 'button' && m.words.length > 1);
  for (const m of buttons) {
    let e = m.e.parentElement;
    for (let up = 0; e && up < 3 && buttons.filter((o) => e.contains(o.e)).length < 2; up++) e = e.parentElement;
    const of = e ? buttons.filter((o) => e.contains(o.e)) : [], row = of.length > 1 && of.length < 5 && of.every((o) => Math.abs(o.r.top - m.r.top) < 8) ? of : [m];
    if (rows.length < 12) rows.push(row.map((o) => ({ ...o.look, eg: [o.words] })));
  }
  const fields = made.filter((m) => m.look.tag === 'field' && m.words).map((m) => {
    const by = leaves.find((o) => [...(m.e.labels || [])].some((l) => l.contains(o.e)) && o.words !== m.words);
    return { ...m.look, eg: [m.words], label: by ? { ...by.look, words: by.words } : null, own: !!m.e.placeholder, w: Math.round(m.r.width) };
  }).filter((f) => f.label || f.own).sort((a, b) => !!b.label - !!a.label);
  const top = (o, n) => [...o].sort((a, b) => b[1].n - a[1].n).slice(0, n).map(([is, v]) => ({ is: String(is).slice(0, 300), ...v, n: Math.round(v.n) }));
  const looks = (o, n) => top(o, n).map(({ is, ...v }) => v);
  // The largest type counts however few words it says.
  const kinds = looks(type, 400), big = [...kinds].sort((a, b) => b.size - a.size).slice(0, 5);
  return JSON.stringify({
    width: wide, height: long, ground: top(ground, 12), ink: top(ink, 8), line: top(line, 6),
    type: [...new Set([...kinds.slice(0, 16), ...big])], gaps: top(gaps, 12), pads: top(pads, 12), round: top(round, 6),
    shade: top(shade, 4), controls: looks(controls, 10), edges: top(edges, 8), faces, image,
    title, rows, field: fields[0] || null, groups: shown.map(({ e, looks, score, ...g }) => g),
  });
})()
