//! What Trek does to a real page for its picture: it comes to rest, and shows no scrollbars. Each is
//! a script whose value is its answer, but for `CALM_JS`.

/// Before the page's own scripts: it's told that less motion is wanted.
pub const CALM_JS: &str = include_str!("calm.js");
/// Before its window grows: what it reckons from the window's height stays what it is.
pub const KEEP_JS: &str = include_str!("keep.js");
/// One look at whether it rests, and what moves brought to its end: `{ moves }`.
pub const STILL_JS: &str = include_str!("still.js");

/// What moves in the view and has an end is there.
pub const FINISH_JS: &str = "(() => { for (const a of document.getAnimations()) \
      if (a.playState === 'running' && a.timeline === document.timeline) { try { a.finish(); } catch { } } \
    return JSON.stringify({ ok: true }); })()";

/// The page without scrollbars of its own, where they take room or are drawn over it; answers how
/// far it was scrolled. In a sheet of Trek's, which no policy of the page's keeps out.
pub const BARE_JS: &str = "(() => { const was = { x: scrollX, y: scrollY }; \
    try { if (!globalThis.__trekBare) { const s = new CSSStyleSheet(); \
      s.replaceSync('html, body { scrollbar-width: none !important; } \
        html::-webkit-scrollbar, body::-webkit-scrollbar { display: none !important; }'); \
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; globalThis.__trekBare = s; } } catch { } \
    return JSON.stringify(was); })()";

/// They're back.
pub const UNBARE_JS: &str = "(() => { const s = globalThis.__trekBare; delete globalThis.__trekBare; \
    if (s) document.adoptedStyleSheets = [...document.adoptedStyleSheets].filter((o) => o !== s); \
    return JSON.stringify({ ok: true }); })()";
