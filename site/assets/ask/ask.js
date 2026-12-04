/* trekdesktop.com: everything the page does with script. All of it is extra: without this file the
   page reads the same, the download keys still switch (they are radio buttons), and every link
   still goes to the latest release.

   1. The download card: picks the visitor's system, keeps every card on the page on the same key,
      slides the thumb, copies commands, points each file at the latest release once GitHub's API
      answers (version and sizes come from there, never from the page), and on a phone offers to
      send the page to a computer. Saying yes to it clears the Inbox: "You said yes".
   2. The explorable Trek window: one real capture per state, and the places in it that answer a
      click. It opens in Night when the system is dark.
   3. The page: things rise as they are scrolled to, the sidebar marks the question on screen, and
      the first exchange plays once. Motion uses the Web Animations API and CSS; none of it runs
      with reduced motion. */
(() => {
  "use strict";
  const root = document.documentElement;
  const all = (s, el = document) => Array.from(el.querySelectorAll(s));
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const dark = matchMedia("(prefers-color-scheme: dark)");
  const SPRING = CSS.supports("transition-timing-function", "linear(0, 1)")
    ? "linear(0, 0.36 9%, 0.74 18%, 0.98 27%, 1.08 36%, 1.09 44%, 1.04 56%, 1 70%, 0.995 84%, 1)"
    : "cubic-bezier(0.16, 1, 0.3, 1)";
  const OUT = "cubic-bezier(0.16, 1, 0.3, 1)";

  /* ---- 1. the download card ---- */
  const REPO = "dokyit/Trek";
  const LATEST = `https://github.com/${REPO}/releases/latest`;
  const API = `https://api.github.com/repos/${REPO}/releases/latest`;
  const DOWNLOADS = `https://github.com/${REPO}/releases/download/`;
  const BUILDS = {
    "mac-arm": /^Trek-[\w.+-]+-darwin-aarch64\.dmg$/,
    "mac-intel": /^Trek-[\w.+-]+-darwin-x86_64\.dmg$/,
    "win-setup": /^Trek-Setup-x86_64\.exe$/,
    "win-zip": /^Trek-[\w.+-]+-windows-x86_64\.zip$/,
    "linux-appimage": /^Trek-[\w.+-]+-linux-x86_64\.AppImage$/,
    "linux-arm": /^Trek-[\w.+-]+-linux-aarch64\.AppImage$/,
    "linux-deb": /^trek_[\w.+~-]+_amd64\.deb$/,
    "linux-deb-arm": /^trek_[\w.+~-]+_arm64\.deb$/,
    "linux-rpm": /^trek-[\w.+~-]+\.x86_64\.rpm$/i,
  };
  const FALLBACK = { "win-setup": `${LATEST}/download/Trek-Setup-x86_64.exe` };
  const mb = (b) => `${Math.round(b / 1e6)} MB`;

  function chipFromGpu() {
    try {
      const gl = document.createElement("canvas").getContext("webgl");
      if (!gl) return null;
      const info = gl.getExtension("WEBGL_debug_renderer_info");
      const name = String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER) || "");
      if (/Apple M\d/i.test(name)) return "mac-arm";
      if (/Intel|AMD|Radeon|NVIDIA|GeForce/i.test(name)) return "mac-intel";
    } catch (_) { /* undecided */ }
    return null;
  }

  async function detect() {
    const forced = (new URLSearchParams(location.search).get("os") || "").toLowerCase();
    if (forced.startsWith("win")) return { key: "win", build: "win-setup" };
    if (forced === "linux") return { key: "linux", build: "linux-appimage" };
    if (forced.startsWith("mac")) return { key: "mac", build: "mac-arm" };
    if (forced === "cli") return { key: "cli", build: null };
    const ua = navigator.userAgent || "";
    const data = navigator.userAgentData;
    const platform = (data && data.platform) || navigator.platform || "";
    const touchMac = /Mac/i.test(platform) && navigator.maxTouchPoints > 1;
    if ((data && data.mobile) || /iPhone|iPad|iPod|Android/i.test(ua) || touchMac) return { key: "mac", build: null, mobile: true };
    if (/Win/i.test(platform) || /Windows/i.test(ua)) return { key: "win", build: "win-setup" };
    if (/Mac/i.test(platform) || /Macintosh/i.test(ua)) {
      let build = null;
      if (data && data.getHighEntropyValues) {
        try {
          const { architecture } = await data.getHighEntropyValues(["architecture"]);
          if (architecture === "arm") build = "mac-arm"; else if (architecture === "x86") build = "mac-intel";
        } catch (_) { /* refused */ }
      }
      return { key: "mac", build: build || chipFromGpu() || "mac-arm" };
    }
    if (/Linux|X11|CrOS/i.test(`${platform} ${ua}`)) {
      const arm = /aarch64|arm64|armv8/i.test(`${platform} ${ua}`);
      return { key: "linux", build: arm ? "linux-arm" : "linux-appimage" };
    }
    return { key: "mac", build: null };
  }

  async function latest() {
    const stop = new AbortController();
    const timer = setTimeout(() => stop.abort(), 6000);
    try {
      const r = await fetch(API, { headers: { Accept: "application/vnd.github+json" }, signal: stop.signal });
      if (!r.ok) return null;
      const rel = await r.json();
      if (!rel || rel.draft || rel.prerelease || !Array.isArray(rel.assets)) return null;
      const assets = {};
      for (const a of rel.assets) {
        const url = String(a.browser_download_url || "");
        if (!url.startsWith(DOWNLOADS)) continue;
        for (const [k, re] of Object.entries(BUILDS)) if (re.test(String(a.name))) assets[k] = { url, size: Number(a.size) || 0 };
      }
      return { assets };
    } catch (_) { return null; } finally { clearTimeout(timer); }
  }

  // An Intel Mac or an Arm Linux visitor gets their own build on the main button.
  function swapFor(build) {
    for (const pane of all(".get-pane")) {
      const main = pane.querySelector("[data-primary]");
      const alt = pane.querySelector("[data-alt]");
      const chip = pane.querySelector("[data-chip]");
      if (!main || !alt || !chip || alt.dataset.build !== build) continue;
      alt.dataset.build = main.dataset.build;
      main.dataset.build = build;
      chip.textContent = chip.dataset.b;
      alt.querySelector("[data-alt-label]").textContent = alt.dataset.labelB;
    }
  }

  function paint(rel) {
    const assets = (rel && rel.assets) || {};
    const href = (k) => (assets[k] && assets[k].url) || FALLBACK[k] || LATEST;
    for (const a of all("[data-build]")) {
      const k = a.dataset.build;
      a.href = href(k);
      if (a.hasAttribute("data-primary")) {
        const s = a.closest(".get-pane").querySelector("[data-size]");
        if (s) s.textContent = assets[k] && assets[k].size ? `· ${mb(assets[k].size)}` : "";
      }
      if (a.hasAttribute("data-optional")) a.hidden = !assets[k];
    }
  }

  const sets = all("[data-get]");
  function thumb(set) {
    const strip = set.querySelector(".get-os");
    const on = strip && strip.querySelector("input:checked");
    if (!on) return;
    const key = on.closest(".os-k");
    strip.style.setProperty("--tx", `${key.offsetLeft}px`);
    strip.style.setProperty("--tw", `${key.offsetWidth}px`);
  }
  function choose(key) {
    for (const set of sets) {
      const r = set.querySelector(`.get-os input[value="${key}"]`);
      if (r && !r.checked) r.checked = true;
      thumb(set);
    }
    root.dataset.os = key;
  }

  // Saying yes: a download, a copied command or a sent link clears the one thing that waited.
  function yes() {
    for (const el of all("[data-wait]")) el.textContent = "You said yes";
    for (const el of all(".ask-card, .side-need")) el.classList.add("is-done");
    for (const el of all("[data-inbox-n]")) el.textContent = "0";
  }

  for (const set of sets) {
    set.classList.add("is-live");
    set.addEventListener("change", (e) => { if (e.target.matches(".get-os input")) choose(e.target.value); });
    const said = set.querySelector("[data-copied]");
    set.addEventListener("click", async (e) => {
      if (e.target.closest("a[data-build]")) { yes(); return; }
      const b = e.target.closest(".copy");
      if (!b) return;
      try {
        await navigator.clipboard.writeText(b.dataset.copy);
        b.classList.add("is-done");
        if (said) said.textContent = "Copied";
        yes();
        setTimeout(() => { b.classList.remove("is-done"); if (said) said.textContent = ""; }, 1600);
      } catch (_) {
        if (said) said.textContent = "Couldn’t copy. Select the text instead.";
      }
    });
    thumb(set);
  }
  // On a phone nothing here can be installed: the main action sends the page to where it can.
  function phone() {
    for (const set of sets) {
      const b = set.querySelector("[data-share]");
      if (!b) continue;
      set.classList.add("is-phone");
      b.hidden = false;
      const said = set.querySelector("[data-copied]");
      b.addEventListener("click", async () => {
        const url = location.origin + location.pathname;
        try {
          if (navigator.share) { await navigator.share({ title: document.title, url }); yes(); }
          else { await navigator.clipboard.writeText(url); b.querySelector("span").textContent = "Link copied"; if (said) said.textContent = "Link copied"; yes(); }
        } catch (_) { /* closed without sharing */ }
      });
    }
  }
  addEventListener("resize", () => sets.forEach(thumb));
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(() => sets.forEach(thumb));

  detect().then((who) => {
    if (who.build === "mac-intel" || who.build === "linux-arm") swapFor(who.build);
    choose(who.key);
    for (const set of sets) set.classList.add("is-set");
    if (who.mobile) phone();
    paint(null);
    latest().then((rel) => { if (rel) paint(rel); });
  });

  /* ---- 2. the explorable window ---- */
  function windowOf(el) {
    const states = JSON.parse(el.querySelector("[data-tw-states]").textContent);
    const frame = el.querySelector(".tw-frame");
    const spots = el.querySelector("[data-tw-spots]");
    const say = el.querySelector("[data-tw-say]");
    const sayBox = el.querySelector(".tw-say");
    const hint = el.querySelector("[data-tw-hint]");
    const ring = el.querySelector(".tw-ring");
    const themeBtn = el.querySelector("[data-tw-theme]");
    const themeSay = el.querySelector("[data-tw-theme-say]");
    const resetBtn = el.querySelector("[data-tw-reset]");
    const first = el.dataset.first;
    const sys = () => (dark.matches ? "night" : "paper");
    let theme = sys();
    let now = first;
    const imgs = new Map();
    const src = (id, th, half) => `/assets/img/ask/${states[id].img}-${th}${half ? "@1x" : ""}.webp`;

    // The first capture came as a <picture> that follows the system. From here this script picks
    // the theme, so it becomes a plain picture of the theme it already shows (the same file).
    const firstImg = el.querySelector(".tw-img");
    const pictureEl = firstImg.closest("picture");
    if (pictureEl) {
      firstImg.srcset = `${src(first, theme, true)} 1360w, ${src(first, theme, false)} 2720w`;
      firstImg.src = src(first, theme, false);
      pictureEl.replaceWith(firstImg);
    }
    imgs.set(`${first}|${theme}`, firstImg);
    el.dataset.shot = theme;

    // On a phone the frame scrolls sideways inside a wrapper, at a readable size.
    const wrap = document.createElement("div");
    wrap.className = "tw-scroll";
    frame.before(wrap);
    wrap.append(frame);

    function image(id, th) {
      const k = `${id}|${th}`;
      if (imgs.has(k)) return imgs.get(k);
      const im = new Image(1360, 850);
      im.className = "tw-img";
      im.dataset.state = id;
      im.alt = states[id].alt;
      im.decoding = "async";
      im.sizes = firstImg.sizes;
      im.srcset = `${src(id, th, true)} 1360w, ${src(id, th, false)} 2720w`;
      im.src = src(id, th, false);
      frame.prepend(im);
      imgs.set(k, im);
      return im;
    }
    function warm(id) { for (const s of states[id].spots) if (states[s.to]) image(s.to, theme); }

    // On a phone the rows in the capture are too small to tap: the same places as named buttons under it.
    const list = document.createElement("div");
    list.className = "tw-list";
    list.setAttribute("role", "group");
    list.setAttribute("aria-label", "Open in the window");
    el.querySelector(".tw-cap").before(list);
    list.addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (!b) return;
      el.classList.remove("is-fresh");
      show(b.dataset.to, { by: b.dataset.key || "row" });
    });
    function draw(id) {
      spots.textContent = "";
      list.textContent = "";
      for (const s of states[id].spots) {
        if (!states[s.to]) continue;
        const b = document.createElement("button");
        b.type = "button";
        b.className = "tw-spot";
        b.setAttribute("aria-label", s.label);
        b.dataset.to = s.to;
        if (s.key) b.dataset.key = s.key;
        if (s.to === "migrate" || s.key === "allow") b.dataset.nudge = "";
        for (const k of ["x", "y", "w", "h"]) b.style.setProperty(`--${k}`, s[k]);
        spots.append(b);
        const c = document.createElement("button");
        c.type = "button";
        c.className = "tw-chip";
        c.dataset.to = s.to;
        if (s.key) { c.dataset.key = s.key; c.classList.add("is-allow"); }
        c.textContent = s.label.replace(/^Open /, "").split(",")[0];
        if (s.key) list.prepend(c); else list.append(c);
      }
    }

    async function show(id, opts = {}) {
      if (!states[id] || (id === now && !opts.force)) return;
      const next = image(id, theme);
      try { await next.decode(); } catch (_) { /* shown when it arrives */ }
      for (const im of imgs.values()) { im.classList.toggle("is-under", im.classList.contains("is-on") && im !== next); im.classList.remove("is-on"); }
      next.classList.add("is-on");
      setTimeout(() => { for (const im of imgs.values()) im.classList.remove("is-under"); }, 320);
      now = id;
      draw(id);
      if (!opts.quiet) {
        say.textContent = states[id].say;
        if (hint) hint.hidden = true;
        sayBox.classList.remove("is-new");
        if (!calm) { void sayBox.offsetWidth; sayBox.classList.add("is-new"); }
      }
      if (resetBtn) resetBtn.hidden = !states[id].after;
      el.classList.toggle("is-after", Boolean(states[id].after));
      warm(id);
    }

    function press(e) {
      const r = frame.getBoundingClientRect();
      ring.style.setProperty("--rx", `${e.clientX - r.left}px`);
      ring.style.setProperty("--ry", `${e.clientY - r.top}px`);
      ring.classList.remove("is-go");
      if (!calm) { void ring.offsetWidth; ring.classList.add("is-go"); }
    }
    spots.addEventListener("click", (e) => {
      const b = e.target.closest(".tw-spot");
      if (!b) return;
      if (e.clientX || e.clientY) press(e);
      el.classList.remove("is-fresh");
      show(b.dataset.to, { by: b.dataset.key || "row" });
    });

    const label = () => { themeSay.textContent = theme === "night" ? "Paper" : "Night"; themeBtn.setAttribute("aria-pressed", String(theme !== sys())); };
    async function setTheme(th) {
      if (th === theme) return;
      theme = th;
      el.dataset.shot = th;
      if (themeBtn) label();
      await show(now, { force: true, quiet: true });
    }
    if (themeBtn) {
      label();
      themeBtn.addEventListener("click", () => setTheme(theme === "night" ? "paper" : "night"));
    }
    // The system turning dark or light takes the window with it.
    dark.addEventListener("change", () => setTheme(sys()));
    if (resetBtn) resetBtn.addEventListener("click", () => show(first, { by: "reset" }));

    el.classList.add("is-live", "is-fresh");
    draw(first);
    // Fetch the neighbours once the window is near the screen, not before.
    new IntersectionObserver((es, io) => { if (es.some((x) => x.isIntersecting)) { warm(first); io.disconnect(); } }, { rootMargin: "400px" }).observe(el);
  }
  for (const el of all("[data-tw]")) windowOf(el);

  /* ---- 3. the page ---- */
  // Rise on scroll. Brothers arrive one after the other.
  if (!calm && "IntersectionObserver" in window) {
    const seen = new Map();
    for (const el of all("[data-rise]")) {
      const p = el.parentElement;
      const i = seen.get(p) || 0;
      el.style.setProperty("--i", String(Math.min(i, 5)));
      seen.set(p, i + 1);
    }
    const io = new IntersectionObserver((es) => {
      for (const e of es) if (e.isIntersecting) { e.target.classList.add("is-in"); io.unobserve(e.target); }
    }, { rootMargin: "0px 0px -8% 0px", threshold: 0.08 });
    for (const ul of all("[data-names]")) all("li", ul).forEach((li, n) => li.style.setProperty("--n", String(n)));
    root.classList.add("is-armed");
    for (const el of all("[data-rise], .q")) io.observe(el);
  }

  // A wide capture on a phone opens on its subject, not on its left edge.
  for (const c of all(".crop-wide")) {
    const im = c.querySelector("img");
    const go = () => { if (c.scrollWidth > c.clientWidth) c.scrollLeft = Math.round(im.offsetWidth * 0.262); };
    if (im.complete) go(); else im.addEventListener("load", go);
  }

  // The sidebar of questions: the plate slides to the one on screen.
  const qs = document.querySelector("[data-qs]");
  if (qs) {
    const links = all("a[data-spy]", qs);
    const targets = links.map((a) => document.getElementById(a.dataset.spy)).filter(Boolean);
    const mark = (a) => {
      for (const l of links) l.classList.toggle("is-on", l === a);
      if (!a) return;
      qs.style.setProperty("--ty", `${a.offsetTop}px`);
      qs.style.setProperty("--th", `${a.offsetHeight}px`);
      qs.classList.add("is-live");
    };
    if (targets.length) {
      const pick = () => {
        let on = targets[0];
        for (const t of targets) if (t.getBoundingClientRect().top < innerHeight * 0.42) on = t;
        // At the foot of the page the last question is the one on screen, however short its answer.
        if (innerHeight + scrollY >= document.documentElement.scrollHeight - 4) on = targets[targets.length - 1];
        mark(links.find((l) => l.dataset.spy === on.id));
      };
      addEventListener("scroll", pick, { passive: true });
      addEventListener("resize", pick);
      if (document.fonts && document.fonts.ready) document.fonts.ready.then(pick);
      pick();
    }
  }

  // The first exchange. The question and its answer are there from the first paint; the one thing
  // that moves is the thing that waits: the card rises into place and its row in the Inbox rings.
  const hero = document.querySelector(".hero");
  const heroCard = hero && hero.querySelector(".ask-card");
  if (hero) hero.classList.add("is-ready");
  if (hero && heroCard && !calm && heroCard.animate) {
    const q = hero.querySelector(".q-first");
    if (q) q.animate([{ transform: "scale(0.94)" }, { transform: "none" }], { duration: 560, easing: SPRING });
    heroCard.animate([{ opacity: 0, transform: "translateY(24px)" }, { opacity: 1, transform: "none" }], { duration: 820, delay: 140, easing: SPRING, fill: "backwards" });
    const need = document.querySelector(".side-need");
    if (need) setTimeout(() => { need.classList.add("is-ping"); setTimeout(() => need.classList.remove("is-ping"), 2000); }, 760);
  }

  // The closing answer arrives word by word when it is reached.
  const last = document.querySelector(".close-h");
  if (last && !calm && last.animate && "IntersectionObserver" in window) {
    // Its lines are already spans; each rises in turn.
    const ws = all(".w", last);
    for (const w of ws) w.style.opacity = "0";
    new IntersectionObserver((es, io) => {
      if (!es.some((e) => e.isIntersecting)) return;
      io.disconnect();
      ws.forEach((w, i) => {
        w.animate([{ opacity: 0, transform: "translateY(0.3em)", filter: "blur(8px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }],
          { duration: 900, delay: i * 110, easing: OUT, fill: "backwards" }).finished.then(() => { w.style.opacity = ""; }, () => { w.style.opacity = ""; });
        w.style.opacity = "";
      });
    }, { threshold: 0.4 }).observe(last);
  }
})();
