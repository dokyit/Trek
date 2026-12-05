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
      the first exchange plays once (on a first visit, as a live thread). Motion uses the Web Animations API and CSS; none of it runs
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
  // Something that travels and should be followed by eye: a gentle start, a long settle, no bounce.
  const GLIDE = "cubic-bezier(0.3, 0, 0, 1)";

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
      // On a phone the frame scrolls inside itself: the ring sits in what it scrolls.
      ring.style.setProperty("--rx", `${e.clientX - r.left + frame.scrollLeft}px`);
      ring.style.setProperty("--ry", `${e.clientY - r.top + frame.scrollTop}px`);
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
      // The new theme's picture is ready before the frame changes with it, and replaces the old
      // one outright (no crossfade through a mix of both). While the opening plays the window is
      // faint, and a faint old picture on the new page reads as a grey slab, so for those few
      // frames it stays out of sight.
      const faint = root.classList.contains("op");
      if (faint) el.classList.add("is-swapping");
      const ready = image(now, th);
      try { await ready.decode(); } catch (_) { /* shown when it arrives */ }
      theme = th;
      el.dataset.shot = th;
      if (themeBtn) label();
      el.classList.add("is-swap");
      await show(now, { force: true, quiet: true });
      requestAnimationFrame(() => requestAnimationFrame(() => el.classList.remove("is-swap", "is-swapping")));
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
    // On a computer, the other theme's first picture too, once the page is idle, so a change of
    // system theme swaps it at once.
    if (matchMedia("(min-width: 721px)").matches) {
      addEventListener("load", () => (window.requestIdleCallback || setTimeout)(() => {
        const other = image(first, theme === "night" ? "paper" : "night");
        if (other.decode) other.decode().catch(() => {});
      }), { once: true });
    }
  }
  for (const el of all("[data-tw]")) windowOf(el);

  /* ---- 3. the page ---- */
  // A change of system theme repaints at once: nothing fades through a mix of both. Turning
  // transitions off also cuts short any that the change has already started.
  let retheme = 0;
  dark.addEventListener("change", () => {
    root.classList.add("is-retheme");
    clearTimeout(retheme);
    retheme = setTimeout(() => root.classList.remove("is-retheme"), 200);
  });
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

  // The first exchange. Usually the question and its answer are there from the first paint and
  // the one thing that moves is the thing that waits: the card rises and its Inbox row rings.
  const hero = document.querySelector(".hero");
  const heroCard = hero && hero.querySelector(".ask-card");
  if (hero) hero.classList.add("is-ready");
  if (root.classList.contains("op")) opening();
  else if (hero && heroCard && !calm && heroCard.animate) {
    const q = hero.querySelector(".q-first");
    if (q) q.animate([{ transform: "scale(0.94)" }, { transform: "none" }], { duration: 560, easing: SPRING });
    heroCard.animate([{ opacity: 0, transform: "translateY(24px)" }, { opacity: 1, transform: "none" }], { duration: 820, delay: 140, easing: SPRING, fill: "backwards" });
    const need = document.querySelector(".side-need");
    if (need) setTimeout(() => { need.classList.add("is-ping"); setTimeout(() => need.classList.remove("is-ping"), 2000); }, 760);
  }

  /* The opening, on a first visit (pre.js decides): the page plays as a live Trek thread. The
     composer types the question and sends it, the agent works, the answer streams in, the
     download arrives as the thing waiting on you, then "Show me." brings the window up. Every
     box is in place from the first paint; only opacity and transform move. Any click, key,
     scroll or touch goes straight to the end, and so does anything that would leave it wrong
     (a resize, a hidden tab, script that came too late). It never scrolls the page. */
  function opening() {
    const comp = hero && hero.querySelector(".op-comp");
    const look = document.querySelector(".look");
    const q2 = look && look.querySelector(".q");
    const win = look && look.querySelector(".tw");
    const parts = comp && {
      text: comp.querySelector(".op-text"), line: comp.querySelector(".op-line"), send: comp.querySelector(".op-send"),
      work: hero.querySelector(".op-work"), q1: hero.querySelector(".q-first"), answer: hero.querySelector(".answer"),
      lede: hero.querySelector(".lede"),
    };
    root.classList.add("op-run");
    const anims = [];
    const timers = new Set();
    const touched = new Set();
    let done = false;
    const STOP = ["pointerdown", "keydown", "wheel", "touchstart", "scroll", "resize"];
    function finish() {
      if (done) return;
      done = true;
      for (const t of timers) clearTimeout(t);
      for (const ev of STOP) removeEventListener(ev, finish, true);
      document.removeEventListener("visibilitychange", hidden);
      root.classList.add("op-end");
      root.classList.remove("op");
      for (const a of anims) a.cancel();
      for (const el of touched) { el.style.opacity = ""; el.style.position = ""; el.style.zIndex = ""; }
      // The words go back to plain text inside the same elements, so nothing on the page is
      // new (new elements would be painted again, as if they had just arrived).
      if (parts) for (const el of [parts.answer, parts.lede]) {
        for (const sp of el.querySelectorAll("span.op-t")) sp.replaceWith(sp.textContent);
        el.normalize();
      }
      requestAnimationFrame(() => requestAnimationFrame(() => root.classList.remove("op-end", "op-run", "op-asked")));
    }
    function hidden() { if (document.hidden) finish(); }
    if (!parts || !heroCard || !heroCard.animate || performance.now() > 2600 || scrollY > 40) { finish(); return; }
    for (const ev of STOP) addEventListener(ev, finish, { capture: true, passive: true });
    document.addEventListener("visibilitychange", hidden);

    const wait = (ms) => new Promise((res) => { const t = setTimeout(() => { timers.delete(t); if (!done) res(); }, ms); timers.add(t); });
    const play = (el, kf, o) => { const a = el.animate(kf, { fill: "both", easing: OUT, ...o }); anims.push(a); return a; };
    const show = (el) => { touched.add(el); el.style.opacity = "1"; };
    const jitter = (base, spread) => base + (Math.random() - 0.5) * spread;
    // Words as spans, so they can arrive one by one; they go back to text at the end.
    function words(el, cls) {
      const out = [];
      const walk = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
      const nodes = [];
      while (walk.nextNode()) nodes.push(walk.currentNode);
      for (const n of nodes) {
        const frag = document.createDocumentFragment();
        for (const bit of n.textContent.split(/(\s+)/)) {
          if (!bit) continue;
          if (/^\s+$/.test(bit)) { frag.append(bit); continue; }
          const sp = document.createElement("span");
          if (cls) sp.className = cls;
          sp.textContent = bit;
          frag.append(sp);
          out.push(sp);
        }
        n.replaceWith(frag);
      }
      return out;
    }
    async function type(str, pace) {
      const { text } = parts;
      comp.classList.add("is-typing");
      for (let i = 1; i <= str.length; i++) {
        text.textContent = str.slice(0, i);
        if (i === 1) comp.classList.add("has-text");
        const ch = str[i - 1];
        await wait(Math.max(12, jitter(pace, pace * 0.9) + (ch === " " ? pace * 0.5 : 0) + (/[,.?]/.test(ch) ? pace * 2 : 0)));
      }
      comp.classList.remove("is-typing");
    }
    // Send: the words leave the composer and settle as the bubble, where it sits on the page.
    // When the words take more than one line (a narrow screen) they may break differently, so they
    // don't fly: the composer goes first and the bubble settles in its place.
    function send(bubble) {
      play(parts.send, [{ transform: "scale(1)" }, { transform: "scale(0.86)" }, { transform: "scale(1)" }], { duration: 260, easing: "ease-out", fill: "none" });
      const from = parts.line.getBoundingClientRect();
      const fs = getComputedStyle(parts.line);
      const to = bubble.getBoundingClientRect();
      const bs = getComputedStyle(bubble);
      const lh = parseFloat(fs.lineHeight) || 26;
      const lines = (h, st) => Math.round((h - parseFloat(st.paddingTop) - parseFloat(st.paddingBottom)) / lh);
      // Only one line each side is sure to break the same way.
      const fly = lines(from.height, fs) === 1 && lines(to.height, bs) === 1;
      show(bubble);
      bubble.style.position = "relative";
      bubble.style.zIndex = "3";
      // The composer stays blank (no placeholder, no caret) until it has landed or gone.
      comp.classList.add("is-quiet");
      if (!fly) return { fly, done: play(bubble, [{ opacity: 0, transform: "translateY(6px) scale(0.94)" }, { opacity: 1, transform: "none" }], { duration: 300, delay: 100 }).finished };
      const dx = from.left + parseFloat(fs.paddingLeft) - (to.left + parseFloat(bs.paddingLeft));
      const dy = from.top + parseFloat(fs.paddingTop) - (to.top + parseFloat(bs.paddingTop));
      parts.text.textContent = "";
      comp.classList.remove("has-text");
      return { fly, done: play(bubble, [{ transform: `translate(${dx}px, ${dy}px)`, opacity: 0.55 }, { opacity: 1, offset: 0.2 }, { transform: "none", opacity: 1 }], { duration: 540, easing: GLIDE }).finished };
    }

    const phone = matchMedia("(max-width: 720px)").matches;
    // The rest of the story plays only where it can be seen without scrolling.
    const room = !phone && q2 && win && q2.getBoundingClientRect().bottom + 140 < innerHeight;
    // Script that arrives late (a slow connection) plays it quicker, so the answer still lands
    // near the two-second mark; later than 2.6s it doesn't play at all (above).
    const late = performance.now() > 900;
    const k = (phone ? 0.78 : 1) * (late ? 0.6 : 1);
    const answerWords = words(parts.answer, "op-t");
    const ledeWords = words(parts.lede, "op-t op-lw");
    for (const w of answerWords) play(w, [{ opacity: 0 }, { opacity: 0 }], { duration: 1 });
    for (const w of ledeWords) play(w, [{ opacity: 0 }, { opacity: 0 }], { duration: 1 });
    for (const w of parts.answer.querySelectorAll(".w")) show(w);
    show(parts.lede);
    const needs = all(".side-need, .side-h [data-inbox-n]");

    (async () => {
      await wait(late ? 40 : phone ? 100 : 110);
      await type(parts.q1.textContent.trim(), late ? 7 : phone ? 16 : 19);
      await wait(100 * k);
      const sent = send(parts.q1);
      const settled = sent.done;
      root.classList.add("op-asked");
      // The composer goes down to where the next question will be, once the words have left
      // it, or away.
      const c = comp.getBoundingClientRect();
      let down = "none";
      if (room && sent.fly) {
        const t = q2.getBoundingClientRect();
        down = `translateY(${Math.round(t.top + t.height / 2 - (c.top + c.height / 2))}px)`;
        play(comp, [{ transform: "none" }, { transform: down }], { duration: 560, delay: 80, easing: GLIDE }).finished.then(() => comp.classList.remove("is-quiet"), () => {});
      } else {
        play(comp, [{ opacity: 1 }, { opacity: 0, transform: "translateY(6px)" }], { duration: 110, easing: "ease-in" });
      }
      // The agent at work: Trek's trail word, one sweep of its shimmer, once the composer has
      // cleared its row (or, where the bubble settles in place, once it has).
      if (!sent.fly) await settled;
      await wait((room && sent.fly ? 220 : sent.fly ? 120 : 40) * k);
      parts.work.classList.add("is-on");
      const work = play(parts.work, [{ opacity: 0 }, { opacity: 1 }], { duration: 140 });
      await wait(400 * k);
      work.cancel();
      await play(parts.work, [{ opacity: 1 }, { opacity: 0 }], { duration: 100, easing: "ease-in" }).finished;
      // The answer streams in as an agent's reply does, word by word: "Yes.", then the line,
      // then the words under it.
      play(answerWords[0], [{ opacity: 0 }, { opacity: 1 }], { duration: 240 });
      await wait(150 * k);
      answerWords.slice(1).forEach((w, i) => play(w, [{ opacity: 0 }, { opacity: 1 }], { duration: 220, delay: Math.max(0, i * 38 * k + jitter(0, 14)) }));
      await wait((answerWords.length - 1) * 38 * k + 100);
      ledeWords.forEach((w, i) => play(w, [{ opacity: 0 }, { opacity: 1 }], { duration: 260, delay: i * 19 * k }));
      await wait(ledeWords.length * 19 * k * 0.6);
      // The download arrives as the thing waiting on you, here and in the Inbox.
      heroCard.classList.add("is-here");
      play(heroCard, [{ opacity: 0, transform: "translateY(16px)" }, { opacity: 1, transform: "none" }], { duration: 620 });
      for (const el of needs) play(el, [{ opacity: 0 }, { opacity: 1 }], { duration: 360, delay: 140 });
      const need = document.querySelector(".side-need");
      if (need) { need.classList.add("is-ping"); setTimeout(() => need.classList.remove("is-ping"), 2000); }
      await settled;
      if (!room) {
        // A phone ends on the card's own action: send the page to a computer.
        await wait(760);
        const share = heroCard.querySelector(".get-share:not([hidden])");
        if (share) share.classList.add("is-nudge");
        await wait(500);
        finish();
        return;
      }
      await wait(780);
      await type(q2.textContent.trim(), 58);
      await wait(150);
      const asked = send(q2);
      play(comp, [{ opacity: 1, transform: down }, { opacity: 0, transform: `${down} translateY(8px)` }], { duration: 240, delay: asked.fly ? 60 : 0, easing: "ease-in" });
      await wait(450);
      // The window, which waited faint below (the page's style says how faint, per theme), comes
      // up to full once the bubble has landed; from here the page is the visitor's.
      const EASE = "cubic-bezier(0.3, 0, 0.2, 1)";
      await Promise.all([asked.done,
        play(win, [{ opacity: 1 }], { duration: 620, easing: EASE }).finished,
        play(win, [{ transform: "none" }], { duration: 900, easing: EASE }).finished]);
      finish();
    })().catch(finish);
    // Whatever happens, the page is never left half played.
    const t = setTimeout(finish, 9000);
    timers.add(t);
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
