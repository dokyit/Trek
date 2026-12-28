// What can be measured to be wrong with a page as it's drawn: words too faint to read on what's
// behind them, words that run into other words, and blocks of strong colour with how much of the
// page each takes. Its answer is `faults::Faults`, as JSON. The page is someone else's: every list and word has a length here.
(() => {
  const dot = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const known = new Map();
  // [red, green, blue, alpha], whatever way the colour is written: it's drawn.
  const rgba = (c) => {
    if (known.has(c)) return known.get(c);
    let v = [0, 0, 0, 0];
    const plain = /^rgba?\(([\d.]+), ([\d.]+), ([\d.]+)(?:, ([\d.]+))?\)$/.exec(c);
    if (plain) v = [+plain[1], +plain[2], +plain[3], plain[4] === undefined ? 1 : +plain[4]];
    else if (dot) {
      dot.clearRect(0, 0, 1, 1); dot.fillStyle = '#000'; dot.fillStyle = c; dot.fillRect(0, 0, 1, 1);
      const d = dot.getImageData(0, 0, 1, 1).data; v = [d[0], d[1], d[2], d[3] / 255];
    }
    known.set(c, v);
    return v;
  };
  const hex = (v) => '#' + v.slice(0, 3).map((n) => Math.round(n).toString(16).padStart(2, '0')).join('').toUpperCase();
  const over = (top, under, a = top[3]) => [0, 1, 2].map((i) => top[i] * a + under[i] * (1 - a)).concat(1);
  const light = (v) => { const f = (n) => ((n /= 255) <= 0.03928 ? n / 12.92 : ((n + 0.055) / 1.055) ** 2.4); return 0.2126 * f(v[0]) + 0.7152 * f(v[1]) + 0.0722 * f(v[2]); };
  const ratio = (a, b) => { const x = light(a), y = light(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const cut = (s, n) => [...String(s).trim().replace(/\s+/g, ' ')].slice(0, n).join('');
  const root = document.documentElement, wide = Math.max(1, innerWidth), long = Math.max(1, root.scrollHeight);
  // How each element is drawn, its parents counted in: how much shows through it, and what's
  // behind its words. No `ground`: a picture or a gradient is there, which can't be judged so.
  const seen = new Map();
  const look = (e) => {
    if (!e) return { ground: [255, 255, 255, 1], shows: 1 };
    let at = seen.get(e);
    if (at) return at;
    const up = look(e.parentElement), s = getComputedStyle(e), bg = rgba(s.backgroundColor), shows = up.shows * (+s.opacity);
    at = { s, shows, bg, up, ground: s.backgroundImage !== 'none' ? null : bg[3] > 0.98 ? bg : bg[3] < 0.01 ? up.ground : up.ground && over(bg, up.ground) };
    // What's laid over the page by itself has something else behind it than its parent.
    if (bg[3] < 0.98 && /absolute|fixed|sticky/.test(s.position)) at.ground = null;
    seen.set(e, at);
    return at;
  };
  const faint = new Map(), loud = [], lines = [];
  // What's left to see of an element in the lists and boxes it can be scrolled out of.
  const clips = new Map();
  const clip = (e) => {
    if (!e || e === root || e === document.body) return [-1e6, -1e6, 1e6, 1e6];
    let c = clips.get(e);
    if (c) return c;
    c = clip(e.parentElement);
    if (getComputedStyle(e).overflow !== 'visible') { const r = e.getBoundingClientRect(); c = [Math.max(c[0], r.left), Math.max(c[1], r.top), Math.min(c[2], r.right), Math.min(c[3], r.bottom)]; }
    clips.set(e, c);
    return c;
  };
  // Where a text's letters are, line by line: a line's box is taller than what's drawn in it.
  const drawn = (e, s, words) => {
    let block = e;
    const [cl, ct, cr, cb] = clip(e);
    while (block.parentElement && getComputedStyle(block).display === 'inline') block = block.parentElement;
    for (const n of e.childNodes) {
      if (n.nodeType !== 3 || !n.data.trim() || lines.length > 3000) continue;
      const range = document.createRange(); range.selectNodeContents(n);
      let m = null;
      if (dot && s.writingMode === 'horizontal-tb') { dot.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`; m = dot.measureText(n.data.trim().slice(0, 200)); }
      for (const r of [...range.getClientRects()].slice(0, 200)) {
        const base = m && r.top + m.fontBoundingBoxAscent * r.height / (m.fontBoundingBoxAscent + m.fontBoundingBoxDescent);
        // Set downwards, a line is as wide as its letters, in the middle of its box.
        const slim = s.writingMode === 'horizontal-tb' ? 0 : Math.max(0, (r.width - parseFloat(s.fontSize)) / 2);
        const at = { e, block, words, l: Math.max(cl, r.left + slim), r: Math.min(cr, r.right - slim), t: Math.max(ct, m ? base - m.actualBoundingBoxAscent : r.top), b: Math.min(cb, m ? base + m.actualBoundingBoxDescent : r.bottom) };
        if (at.r > at.l && at.b > at.t) lines.push(at);
      }
    }
  };
  let count = 0;
  for (const e of document.querySelectorAll('body, body *')) {
    if (++count > 20000) break;
    // In something folded shut, too.
    if (e.closest('svg') || (e.checkVisibility && !e.checkVisibility())) continue;
    const r = e.getBoundingClientRect(), at = look(e), s = at.s;
    if (r.width <= 1 || r.height <= 1 || s.visibility === 'hidden' || at.shows <= 0.05 || r.right <= 0 || r.bottom + scrollY <= 0 || r.left >= wide) continue;
    const [hi, lo] = [Math.max(at.bg[0], at.bg[1], at.bg[2]), Math.min(at.bg[0], at.bg[1], at.bg[2])];
    if (at.bg[3] > 0.6 && hi - lo > 110) {
      const w = Math.min(r.right, wide) - Math.max(r.left, 0), share = w * r.height / (wide * long);
      // Inside another of the same colour it takes nothing more.
      if (share > 0.01 && !(at.up.bg && hex(at.up.bg) === hex(at.bg))) loud.push({ words: cut(e.textContent.slice(0, 300), 40), hex: hex(at.bg), w: Math.round(w), h: Math.round(r.height), share: Math.round(share * 1000) / 1000 });
    }
    const words = cut([...e.childNodes].filter((n) => n.nodeType === 3 && n.data.trim()).map((n) => n.data).join(' '), 40);
    if (words && !/^(OPTION|SCRIPT|STYLE)$/.test(e.tagName) && !e.closest('[aria-hidden=true]')) drawn(e, s, words);
    // Switched off, it's meant to be faint.
    if (!words || !at.ground || /^(OPTION|SCRIPT|STYLE)$/.test(e.tagName) || e.closest(':disabled, [aria-disabled=true], [aria-hidden=true]')) continue;
    const size = parseFloat(s.fontSize), ink = rgba(s.color), needs = size >= 24 || (size >= 18.66 && +s.fontWeight >= 700) ? 3 : 4.5;
    const has = ratio(over(ink, at.ground, ink[3] * at.shows), at.ground);
    if (has >= needs - 0.05) continue;
    const k = hex(ink) + ' ' + hex(at.ground) + ' ' + needs, was = faint.get(k);
    if (was) { was.n += 1; if (was.eg.length < 4 && !was.eg.includes(words)) was.eg.push(words); }
    else if (faint.size < 200) faint.set(k, { ink: hex(ink), ground: hex(at.ground), has: Math.round(has * 10) / 10, needs, size, n: 1, eg: [words] });
  }
  // One text over another, unless something solid lies between the two.
  const between = (a, b, x, y) => {
    const all = document.elementsFromPoint(x, y), at = [all.indexOf(a), all.indexOf(b)];
    if (at.includes(-1)) return false;
    const under = Math.max(...at), low = all[under];
    return all.slice(0, under).some((e) => !e.contains(low) && (/^(IMG|VIDEO|CANVAS)$/.test(e.tagName) || look(e).bg?.[3] > 0.9 || look(e).s?.backgroundImage !== 'none'));
  };
  const run = [];
  lines.sort((a, b) => a.t - b.t);
  for (let i = 0; i < lines.length && run.length < 12; i++) for (let j = i + 1; j < lines.length && lines[j].t < lines[i].b; j++) {
    const [a, b] = [lines[i], lines[j]], w = Math.min(a.r, b.r) - Math.max(a.l, b.l), h = Math.min(a.b, b.b) - Math.max(a.t, b.t);
    if (w < 3 || h < 3 || a.block === b.block || run.some((o) => o.a === a.words && o.b === b.words)) continue;
    if (between(a.e, b.e, Math.max(a.l, b.l) + w / 2, Math.max(a.t, b.t) + h / 2)) continue;
    run.push({ a: a.words, b: b.words, w: Math.round(w), h: Math.round(h) });
    if (run.length >= 12) break;
  }
  // What a careful look would stop at. No fault by itself: whoever made the page is shown it.
  const near = (e) => { for (let p = e; p && p !== document.body; p = p.parentElement) { const w = cut(p.textContent.slice(0, 200), 40); if (w) return w; } return ''; };
  // Short words that take two lines, and words that don't fit where they stand.
  const tight = [], squeezed = (words, how) => { if (words && tight.length < 12 && !tight.some((t) => t.words === words)) tight.push({ words, how }); };
  const rows = new Map();
  for (const l of lines) { const at = rows.get(l.e) || []; at.push(l); rows.set(l.e, at); }
  for (const [e, at] of rows) {
    const s = look(e).s, words = cut(e.textContent.slice(0, 200), 60);
    // A word or two inside a sentence goes where the sentence does.
    const inside = at[0].block !== e && [...at[0].block.childNodes].some((n) => n.nodeType === 3 && n.data.trim());
    if (words.length > 28 || inside || parseFloat(s.fontSize) >= 26 || s.writingMode !== 'horizontal-tb' || e.querySelector('br') || [...e.children].some((c) => getComputedStyle(c).display !== 'inline')) continue;
    let deep = 0, low = -Infinity;
    for (const l of [...at].sort((a, b) => a.t - b.t)) { if (l.t >= low - 1) { deep += 1; low = l.b; } else low = Math.max(low, l.b); }
    if (deep > 1) squeezed(words, 'wrapped');
  }
  for (const e of document.querySelectorAll('input:not([type=hidden]):not([type=checkbox]):not([type=radio]):not([type=range]), select')) {
    const s = getComputedStyle(e), words = e.tagName === 'SELECT' ? e.selectedOptions[0]?.textContent.trim() : e.value || e.placeholder;
    if (!dot || !words || !e.clientWidth || (e.checkVisibility && !e.checkVisibility())) continue;
    dot.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
    const mark = e.tagName === 'SELECT' ? 14 : 0;
    if (dot.measureText(words).width + mark > e.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) + 1) squeezed(cut(words, 40), 'cut off');
  }
  for (const [e, at] of seen) if (at.s && /hidden|clip/.test(at.s.overflowX) && e.clientWidth > 1 && e.scrollWidth > e.clientWidth + 1 && [...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim())) squeezed(cut(e.textContent.slice(0, 200), 40), 'cut off');
  // Shapes with no words in them, by colour.
  const mute = new Map(), filled = [];
  for (const [e, at] of seen) {
    if (!at.s || !at.bg || at.bg[3] < 0.3 || at.shows < 0.1 || e.textContent.trim() || e.querySelector('img, svg, canvas, video, input, select, button') || /^(INPUT|SELECT|TEXTAREA|BUTTON|IMG|VIDEO|CANVAS|HR)$/.test(e.tagName)) continue;
    const r = e.getBoundingClientRect(), under = at.up?.ground;
    if (Math.min(r.width, r.height) < 8 || r.width * r.height < 900 || (under && ratio(over(at.bg, under), under) < 1.3)) continue;
    filled.push(r);
    const k = hex(at.bg), was = mute.get(k), size = { w: Math.round(r.width), h: Math.round(r.height), by: near(e) };
    if (!was) { if (mute.size < 12) mute.set(k, { hex: k, n: 1, ...size }); } else { was.n += 1; if (size.w * size.h > was.w * was.h) Object.assign(was, size); }
  }
  // The largest parts of the page with nothing in them, on a grid.
  const step = Math.max(16, Math.ceil(long / 400)), nx = Math.ceil(wide / step), ny = Math.ceil(long / step), full = new Uint8Array(nx * ny);
  const mark = (l, t, r, b) => { for (let y = Math.max(0, Math.floor(t / step)); y < Math.min(ny, Math.ceil(b / step)); y++) for (let x = Math.max(0, Math.floor(l / step)); x < Math.min(nx, Math.ceil(r / step)); x++) full[y * nx + x] = 1; };
  const box = (r) => mark(r.left + scrollX, r.top + scrollY, r.right + scrollX, r.bottom + scrollY);
  for (const l of lines) box({ left: l.l, right: l.r, top: l.t, bottom: l.b });
  filled.forEach(box);
  for (const e of document.querySelectorAll('img, svg, canvas, video, input, select, textarea, button')) if (!e.checkVisibility || e.checkVisibility()) box(e.getBoundingClientRect());
  for (const [e, at] of seen) if (at.s && at.s.backgroundImage !== 'none' && e !== document.body && e !== root) box(e.getBoundingClientRect());
  const empty = [];
  while (empty.length < 4) {
    let best = [0]; const high = new Int32Array(nx + 1);
    for (let y = 0; y < ny; y++) {
      const open = [];
      for (let x = 0; x <= nx; x++) {
        const h = x < nx && !full[y * nx + x] ? ++high[x] : (high[x] = 0); let from = x;
        while (open.length && open.at(-1)[1] >= h) { const [l, t] = open.pop(), w = x - l; if (w * t > best[0] && w * step >= 200 && t * step >= 160) best = [w * t, l, y - t + 1, w, t]; from = l; }
        if (h) open.push([from, h]);
      }
    }
    const share = best[0] * step * step / (wide * long);
    if (share < 0.05) break;
    const [, x, y, w, h] = best;
    empty.push({ x: x * step, y: y * step, w: w * step, h: h * step, share: Math.round(share * 1000) / 1000 });
    mark(x * step, y * step, (x + w) * step, (y + h) * step);
  }
  return JSON.stringify({
    empty, tight, mute: [...mute.values()].sort((a, b) => b.w * b.h * b.n - a.w * a.h * a.n).slice(0, 6),
    run,
    faint: [...faint.values()].sort((a, b) => b.n - a.n).slice(0, 24),
    loud: loud.sort((a, b) => b.share - a.share).slice(0, 8),
  });
})()
