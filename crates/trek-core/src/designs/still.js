// A real page brought to rest for its picture: one look at it, asked for again until nothing moves.
// Its answer is `{ moves }`: whether anything did since the look before.
(() => {
  const at = globalThis.__trekStill ||= { sheets: -1, styles: null };
  // In a window as tall as the page: what grew with it goes back to the height it had.
  for (const [e, tall] of globalThis.__trekTall || []) if (tall && e.offsetHeight > tall + 1) {
    e.style.setProperty('box-sizing', 'border-box', 'important');
    e.style.setProperty('min-height', '0', 'important');
    e.style.setProperty('height', tall + 'px', 'important');
  }
  delete globalThis.__trekTall;
  for (const [e, wide] of globalThis.__trekWide || []) if (wide && Math.abs(e.offsetWidth - wide) > 1) {
    e.style.setProperty('box-sizing', 'border-box', 'important');
    e.style.setProperty('min-width', '0', 'important');
    e.style.setProperty('max-width', 'none', 'important');
    e.style.setProperty('width', wide + 'px', 'important');
  }
  delete globalThis.__trekWide;
  // Its rules for people who want less motion hold, as `calm.js` has it for its scripts.
  const calm = (rules) => {
    for (const r of rules) {
      try {
        if (r.media && /prefers-reduced-motion/i.test(r.media.mediaText)) {
          r.media.mediaText = r.media.mediaText
            .replace(/\(\s*prefers-reduced-motion\s*:\s*no-preference\s*\)/gi, '(max-width: 0px)')
            .replace(/\(\s*prefers-reduced-motion\s*(:\s*reduce\s*)?\)/gi, '(min-width: 0px)');
        }
        calm(r.styleSheet ? r.styleSheet.cssRules : r.cssRules || []);
      } catch { /* a sheet of another server's: what moves by it is brought to its end below */ }
    }
  };
  if (at.sheets !== document.styleSheets.length) {
    at.sheets = document.styleSheets.length;
    for (const s of document.styleSheets) { try { calm(s.cssRules); } catch { } }
  }
  let moves = false;
  for (const a of document.getAnimations()) {
    // What goes by how far the page is scrolled is where it belongs.
    if (a.playState !== 'running' || (a.timeline && a.timeline !== document.timeline)) continue;
    // One without an end can't be finished: it stands still where it is.
    try { a.finish(); moves = true; } catch { try { a.pause(); } catch { } }
  }
  // What a script moves by itself, frame after frame, it moves in the elements' own styles.
  let styles = 0, n = 0;
  for (const e of document.querySelectorAll('body [style]')) {
    if (++n > 4000) break;
    for (const c of e.getAttribute('style').slice(0, 300)) styles = (styles * 31 + c.codePointAt(0)) | 0;
  }
  if (at.styles !== styles) moves = true;
  at.styles = styles;
  globalThis.__trekDrawn = 0;
  requestAnimationFrame(() => requestAnimationFrame(() => { globalThis.__trekDrawn = 1; }));
  return JSON.stringify({ moves });
})()
