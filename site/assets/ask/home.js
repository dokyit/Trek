/* The home page's two windows play their pictures in turn. The page works without this file: each
   window shows its first picture. site.js does the rest (the system, the downloads, the copy buttons). */
(() => {
  const root = document.documentElement;
  const all = (s, el = document) => [...el.querySelectorAll(s)];
  const query = new URLSearchParams(location.search);

  // The windows: 2.8 s a picture, 4.4 s on the last, for ever. ?frame=N holds one picture for stills.
  const still = query.has("frame") ? Math.max(0, parseInt(query.get("frame"), 10) || 0) : null;
  const calm = matchMedia("(prefers-reduced-motion: reduce)");
  const narrow = matchMedia("(max-width: 860px)");
  for (const loop of all("[data-loop]")) {
    const frames = all(".frame", loop), says = all(".say", loop), marks = all(".mark-btn", loop);
    let at = 0, timer = 0, cover = 0, inView = false, hover = false, focus = false;
    const gone = new Set();   // pictures that never arrived; the loop passes over them
    const after = () => { for (let i = 1; i <= frames.length; i++) { const n = (at + i) % frames.length; if (!gone.has(n)) return n; } return at; };
    // Every picture but the first waits without an address. It gets one when it is next, and never
    // before the page has loaded, so a picture nobody sees yet can't keep the page loading. Only the
    // pictures this width shows are asked for: the window, or its cards on a phone.
    const held = (n) => all("img", frames[n]).filter((i) => i.offsetParent && (i.dataset.src || i.dataset.was));
    const ready = (n) => {
      for (const img of held(n)) {
        if (!img.dataset.src) continue;
        for (const el of [...all("source", img.parentElement), img]) {
          if (el.dataset.srcset) { el.srcset = el.dataset.srcset; el.dataset.wasSet = el.dataset.srcset; el.removeAttribute("data-srcset"); }
        }
        img.src = img.dataset.src; img.dataset.was = img.dataset.src; img.removeAttribute("data-src");
      }
    };
    // A picture that hasn't arrived in ten seconds is given up: its request is closed and the loop
    // passes over it (a click on its mark asks again). No request of this page stays open for good.
    const giveUp = (n) => {
      for (const img of held(n)) {
        if (img.complete && img.naturalWidth) { img.removeAttribute("data-was"); continue; }
        if (!img.dataset.was) continue;
        for (const el of [...all("source", img.parentElement), img]) {
          if (el.dataset.wasSet) { el.dataset.srcset = el.dataset.wasSet; el.removeAttribute("srcset"); el.removeAttribute("data-was-set"); }
        }
        img.dataset.src = img.dataset.was; img.removeAttribute("src"); img.removeAttribute("data-was");
      }
    };
    const show = (n) => {
      ready(n);
      frames.forEach((f, i) => {
        f.classList.toggle("was-on", i === at && i !== n);
        f.classList.toggle("is-on", i === n);
        if (i === n) f.removeAttribute("aria-hidden"); else f.setAttribute("aria-hidden", "true");
      });
      says.forEach((s, i) => {
        s.classList.toggle("is-on", i === n);
        if (i === n) s.removeAttribute("aria-hidden"); else s.setAttribute("aria-hidden", "true");
      });
      marks.forEach((m, i) => { if (i === n) m.setAttribute("aria-current", "true"); else m.removeAttribute("aria-current"); });
      const before = at;
      at = n;
      // Once the new picture covers it, the old one goes, so it can fade in again next time. A
      // picture asked for by its mark may still be on its way: the old one stays under it until then,
      // and comes back if the new one never arrives.
      clearTimeout(cover);
      const imgs = all("img", frames[n]).filter((i) => i.offsetParent);
      const here = () => imgs.every((i) => i.complete && i.naturalWidth);
      const until = Date.now() + 10000;
      const uncover = () => {
        if (here() || before === n || still !== null) { frames.forEach((f) => f.classList.remove("was-on")); return; }
        if (Date.now() < until) { cover = setTimeout(uncover, 200); return; }
        giveUp(n); gone.add(n); if (!gone.has(before)) show(before); plan();
      };
      cover = setTimeout(uncover, 300);
    };
    const plan = () => {
      clearTimeout(timer);
      if (document.readyState !== "complete") return;
      if (inView && !document.hidden && still === null) ready(after());
      if (still !== null || calm.matches || !inView || hover || focus || document.hidden) return;
      timer = setTimeout(async () => {
        const next = after();
        if (next === at) return;
        ready(next);
        const imgs = all("img", frames[next]).filter((i) => i.offsetParent);
        const late = new Promise((r) => setTimeout(r, 10000, "late"));
        let got;
        try { got = await Promise.race([Promise.all(imgs.map((i) => i.decode())), late]); } catch (_) { got = "late"; }
        if (got === "late" && imgs.some((i) => !(i.complete && i.naturalWidth))) { giveUp(next); gone.add(next); plan(); return; }
        if (hover || focus || !inView) return;
        show(next); plan();
      }, after() < at ? 4400 : 2800);
    };
    marks.forEach((m, i) => m.addEventListener("click", () => { gone.delete(i); show(i); plan(); }));
    const stage = loop.querySelector(".window");
    stage.addEventListener("pointerenter", (e) => { if (e.pointerType === "mouse") { hover = true; plan(); } });
    stage.addEventListener("pointerleave", () => { hover = false; plan(); });
    loop.addEventListener("focusin", (e) => { focus = e.target.matches(":focus-visible"); plan(); });
    loop.addEventListener("focusout", () => { focus = false; plan(); });
    document.addEventListener("visibilitychange", plan);
    if (document.readyState !== "complete") addEventListener("load", () => setTimeout(plan, 0), { once: true });
    calm.addEventListener("change", plan);
    // The window and its cards on a phone are different pictures: at another width, ask for the one shown.
    narrow.addEventListener("change", () => { if (document.readyState === "complete") ready(at); plan(); });
    new IntersectionObserver(([e]) => { inView = e.isIntersecting; plan(); }, { threshold: 0.15 }).observe(stage);
    if (still !== null) { root.classList.add("still"); show(still % frames.length); }
  }
})();
