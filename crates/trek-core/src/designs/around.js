// Where a part of the page is, and everything that's neither in it nor round it.
(() => {
  const part = document.querySelector(/*PART*/null);
  if (!part || !document.body) return 'null';
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const at = (r) => [r.left + scrollX, r.top + scrollY, r.width, r.height];
  const p = part.getBoundingClientRect(), spill = [];
  for (const e of part.querySelectorAll('*')) {
    const r = e.getBoundingClientRect(), css = getComputedStyle(e);
    // Words in a line are as tall as their font, whatever the line is: that's no running out.
    const tall = 1 + (css.display === 'inline' ? parseFloat(css.fontSize) * 0.4 || 0 : 0);
    if (spill.length < 3 && r.width > 1 && r.height > 1 && (r.right > p.right + 1 || r.bottom > p.bottom + tall || r.left < p.left - 1 || r.top < p.top - tall))
      spill.push(clean(e.textContent).slice(0, 80) || e.tagName.toLowerCase());
  }
  // Where its letters are drawn: large ones in tight lines stand out over its own edge.
  let [l, t, r, b] = [p.left, p.top, p.right, p.bottom];
  const texts = document.createTreeWalker(part, NodeFilter.SHOW_TEXT), range = document.createRange();
  // What's cut off isn't drawn, however long the words are.
  const cut = (e) => getComputedStyle(e).overflow !== 'visible' || (e !== part && cut(e.parentElement));
  while (texts.nextNode()) {
    const words = clean(texts.currentNode.data).slice(0, 80), of = texts.currentNode.parentElement;
    if (!words || cut(of)) continue;
    const tall = 1 + (parseFloat(getComputedStyle(of).fontSize) * 0.4 || 0);
    range.selectNodeContents(texts.currentNode);
    for (const i of range.getClientRects()) {
      if (i.width < 1 || i.height < 1) continue;
      if (i.right > p.right + 1 || i.left < p.left - 1 || i.bottom > p.bottom + tall || i.top < p.top - tall) {
        if (spill.length < 3 && !spill.includes(words)) spill.push(words);
        continue;
      }
      [l, t, r, b] = [Math.min(l, i.left), Math.min(t, i.top), Math.max(r, i.right), Math.max(b, i.bottom)];
    }
  }
  const own = (e) => [...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim());
  const others = [];
  for (const e of document.body.querySelectorAll('*')) {
    if (part.contains(e) || e.contains(part) || /^(SCRIPT|STYLE|TEMPLATE|NOSCRIPT|LINK|META)$/.test(e.tagName)) continue;
    const says = own(e);
    others.push({ at: at(e.getBoundingClientRect()), words: says ? clean(e.textContent).slice(0, 80) : '', seen: says || e.matches('img, svg, video, canvas, input, select, textarea') });
  }
  return JSON.stringify({ part: at(p), ink: [l + scrollX, t + scrollY, r - l, b - t], spill, others });
})()
