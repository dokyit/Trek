// Trek's Browser (macOS): this runs as each document begins, in every frame, in the script world
// browser use runs in (`trek-agent`), which the page's scripts can't see or call. It tells Trek
// that the frame is there, so an agent's tools can read and act in a frame from another site (a
// sign-in box, a payment form): WebKit hands Trek the frame itself with the message, and says
// which origin it has, so nothing here is believed about where it runs.
//
// The key is this document's own, made here: Trek names it with every command it runs in the
// frame, and a frame that has gone to another document since (which has another key) does nothing.
(() => {
  if (globalThis.__trekFrameKey) return;
  const key = Array.from(crypto.getRandomValues(new Uint32Array(4)), (n) => n.toString(16).padStart(8, '0')).join('');
  Object.defineProperty(globalThis, '__trekFrameKey', { value: key });
  // An extension's own, at some depth: WebKit names no origin for one shown without its rights.
  const within = Array.from(location.ancestorOrigins || []).some((o) => /-extension:/i.test(o));
  const post = (what) => { try { webkit.messageHandlers.trekFrames.postMessage(what); } catch (_) {} };
  const say = () => post(within ? '+' + key : key);
  const framed = window.top !== window;
  say();
  // A frame's document that's going for good (not into the back/forward cache) says so: a page
  // of adverts goes through hundreds of frames, and Trek keeps count of the ones that are there.
  addEventListener('pagehide', (e) => { if (framed && !e.persisted) post('-' + key); });
  // A page the back/forward cache brings back runs no script again: it says so itself. WebKit
  // tells a page's frames before the page, and Trek forgets a tab's frames when its page says
  // it's another one: a frame speaks after its page has, and once more should that have crossed.
  addEventListener('pageshow', (e) => {
    if (!e.persisted) return;
    if (window.top === window) return say();
    setTimeout(say, 0);
    setTimeout(say, 400);
  });
})();
