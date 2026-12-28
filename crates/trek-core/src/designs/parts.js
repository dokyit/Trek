// The parts of a page that can be pointed at: what a person would call one thing. A button, a
// picture, a paragraph, or a few short lines that belong together. None is inside another. Each
// is one that the page's text has (`part::number`): what the page's own script made stands for
// the nearest one round it that is.
(() => {
  const TEXT = 90, LINES = 3, MOST = 400, NUMBER = 'data-trek-n';
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const box = (e) => e.getBoundingClientRect();
  const seen = (e) => {
    const r = box(e), s = getComputedStyle(e);
    return r.width >= 4 && r.height >= 4 && r.right > 0 && r.bottom + scrollY > 0 && s.visibility !== 'hidden'
      && +s.opacity > 0.05 && (!e.checkVisibility || e.checkVisibility());
  };
  const PICTURE = 'img, svg, video, canvas, picture', FIELD = 'input, select, textarea';
  const PRESS = 'button, a, [role=button], summary, label', HEADING = 'h1, h2, h3, h4, h5, h6';
  const own = (e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim());
  const kind = (e) => {
    if (e.matches(FIELD)) return 'Field';
    if (e.matches(PICTURE)) return 'Picture';
    const s = getComputedStyle(e);
    if (e.matches(PRESS)) {
      const filled = s.backgroundColor !== 'rgba(0, 0, 0, 0)' || parseFloat(s.borderTopWidth) > 0;
      return e.matches('button, [role=button], summary') || filled ? 'Button' : 'Link';
    }
    if (e.matches(HEADING)) return 'Heading';
    return s.backgroundImage !== 'none' && !clean(e.innerText) ? 'Picture' : 'Text';
  };
  // A few short lines with nothing to press and nothing to look at among them: one thing.
  const together = (e) => {
    const kids = [...e.children].filter(seen);
    return kids.length > 1 && kids.length <= LINES && clean(e.innerText).length <= TEXT
      && !e.querySelector([PICTURE, FIELD, PRESS, 'h1, h2'].join())
      && !e.matches('body, main, section, header, footer, nav, tr, ul, ol, table')
      && kids.every((k) => own(k) || k.children.length === 0);
  };
  // How far large letters in tight lines stand out over the part's top and its foot.
  const pen = document.createElement('canvas').getContext('2d');
  const over = (e) => {
    const p = box(e), range = document.createRange(), texts = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
    let up = 0, down = 0;
    while (pen && texts.nextNode()) {
      const words = clean(texts.currentNode.data), s = getComputedStyle(texts.currentNode.parentElement), size = parseFloat(s.fontSize);
      if (!words || !(size >= 32)) continue;
      pen.font = `${s.fontStyle} ${s.fontWeight} ${s.fontSize} ${s.fontFamily}`;
      const m = pen.measureText(words);
      range.selectNodeContents(texts.currentNode);
      for (const r of range.getClientRects()) {
        const base = (r.top + r.bottom + m.fontBoundingBoxAscent - m.fontBoundingBoxDescent) / 2;
        up = Math.max(up, Math.min(p.top - base + m.actualBoundingBoxAscent, size * 0.4));
        down = Math.max(down, Math.min(base + m.actualBoundingBoxDescent - p.bottom, size * 0.4));
      }
    }
    return [up, down];
  };
  const inText = (e) => {
    for (; e && e !== document.body; e = e.parentElement) {
      const n = e.getAttribute(NUMBER);
      if (n !== null && document.querySelectorAll(`[${NUMBER}="${CSS.escape(n)}"]`).length === 1) return e;
    }
    return null;
  };
  const out = new Map();
  const walk = (e) => {
    if (out.size >= MOST || /^(SCRIPT|STYLE|TEMPLATE|NOSCRIPT|LINK|META)$/.test(e.tagName)) return;
    if (e.checkVisibility && !e.checkVisibility()) return;
    const whole = e !== document.body && seen(e)
      && (e.matches([PICTURE, FIELD, PRESS, HEADING, 'p, blockquote, figcaption'].join()) || own(e) || together(e)
        || (!e.children.length && getComputedStyle(e).backgroundImage !== 'none'));
    // A link round a whole card holds things of its own.
    const card = whole && e.matches('a, label') && e.querySelector('img, h1, h2, h3, h4, p, button');
    if (!whole || card) return [...e.children].forEach(walk);
    const of = inText(e);
    if (!of || out.has(of)) return;
    const r = box(of), field = of.matches(FIELD);
    const words = clean(field ? of.placeholder || of.value : of.innerText) || clean(of.getAttribute('aria-label') || of.alt || of.title);
    out.set(of, { n: +of.getAttribute(NUMBER), kind: kind(of), words: words.slice(0, 200), x: r.left + scrollX, y: r.top + scrollY, w: r.width, h: r.height, over: over(of) });
  };
  walk(document.body);
  // One that stands for what a script made may hold others: those are the smaller, clearer ones.
  const all = [...out.keys()];
  return JSON.stringify([...out].filter(([e]) => !all.some((o) => o !== e && e.contains(o))).map(([, p]) => p));
})()
