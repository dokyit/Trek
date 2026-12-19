/* trekdesktop.com: everything the page does with script. All of it is extra: without this file the
   page reads the same, the download keys still switch (they are radio buttons), and every link
   still goes to the latest release.

   1. The download card: picks the visitor's system, keeps every card on the page on the same key,
      slides the thumb, copies commands, points each file at the latest release once GitHub's API
      answers (version and sizes come from there, never from the page), and on a phone offers to
      send the page to a computer.
   2. Explore native desktop captures and their controls.
   3. Optional transitions respect reduced motion. */
(() => {
  "use strict";
  const root = document.documentElement;
  const all = (s, el = document) => Array.from(el.querySelectorAll(s));
  const calm = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const dark = matchMedia("(prefers-color-scheme: dark)");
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

  // Keep all commands readable without script. With script the opening shows
  // one at a time, in the space occupied by the native installer.
  const commands = document.querySelector("#get .get-cmds");
  if (commands) {
    const methods = ["Homebrew", "npm", "Shell", "PowerShell"];
    const rows = all("li", commands);
    const menu = document.createElement("select");
    menu.setAttribute("aria-label", "Install method");
    methods.forEach((name, index) => menu.add(new Option(name, String(index))));
    const display = () => rows.forEach((row, i) => { row.hidden = i !== menu.selectedIndex; });
    menu.onchange = display;
    const platform = navigator.userAgentData?.platform || navigator.platform || "";
    menu.selectedIndex = /Win/i.test(platform) ? 3 : /Linux|X11/i.test(platform) ? 2 : 0;
    commands.before(menu);
    display();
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
    for (const el of all("[data-wait]")) el.textContent = "Ready to install";
    for (const el of all(".ask-card")) el.classList.add("is-done");
    for (const el of all("[data-inbox-n]")) el.textContent = "0";
  }

  for (const set of sets) {
    void set.offsetWidth; // Draws the first pane before the card is live, so only a later pick fades in.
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

  // Call attention to the control once, as it becomes visible. Never
  // replace keyboard focus or leave a highlight on a selected thread.
  const invited = new WeakSet();
  const hints = !calm && "IntersectionObserver" in window && new IntersectionObserver(entries => {
    for (const e of entries) {
      if (!e.isIntersecting) continue;
      const button = e.target;
      hints.unobserve(button);
      const panel = button.closest(".stage, .explorer");
      if (invited.has(panel)) continue;
      invited.add(panel);
      button.classList.add("invite");
      button.onanimationend = () => button.classList.remove("invite");
    }
  }, {threshold: 0.6});
  function invite(button) {
    if (hints) hints.observe(button);
  }
  for (const button of all(".stage .detail:first-of-type button:first-of-type")) invite(button);

  const opening = document.querySelector(".summit");
  if (opening) {
    const motion = matchMedia("(prefers-reduced-motion: no-preference)");
    const canvas = document.createElement("canvas");
    canvas.className = "dot-trail";
    canvas.setAttribute("aria-hidden", "true");
    const ctx = canvas.getContext("2d");
    opening.prepend(canvas);

    // Only dots reached by a pointer or wave need to be drawn. Each has its
    // own expiry so a quick sweep leaves a continuous, gently fading trail.
    const dots = new Map();
    const step = 16, fade = 1050;
    let frame, pending, touch, width, height, color, intro;
    // Keep the dots subdued behind the actual lines of text, including
    // wrapped copy on phones. Measure once per gesture, never per frame.
    let lines;
    function measureText() {
      const rect = opening.getBoundingClientRect();
      const range = document.createRange();
      lines = [];
      for (const el of all(".intro h1, .intro > p, .get-meta, .get-os, .mobile-download, .views", opening)) {
        range.selectNodeContents(el);
        for (const box of range.getClientRects()) {
          lines.push({ left: box.left - rect.left, right: box.right - rect.left,
            top: box.top - rect.top, bottom: box.bottom - rect.top });
        }
      }
    }
    function light(cx, cy, wave = false) {
      if (!motion.matches) return;
      const w = opening.clientWidth, h = opening.clientHeight;
      if (w !== width || h !== height) {
        dots.clear();
        lines = null;
        width = w;
        height = h;
        const scale = Math.min(devicePixelRatio, 2);
        canvas.width = Math.round(w * scale);
        canvas.height = Math.round(h * scale);
        ctx.scale(scale, scale);
      }
      if (!lines) measureText();
      const now = performance.now();
      const radius = wave ? Math.min(800, width * .8) : Math.min(270, width * .44);
      const left = width / 2 + step * Math.ceil((Math.max(0, cx-radius) - width / 2) / step);
      for (let y = 6 + step * Math.max(0, Math.ceil((cy-radius-6)/step)); y < Math.min(height, cy+radius); y += step) {
        for (let x = left; x < Math.min(width, cx+radius); x += step) {
          const distance = Math.hypot(x-cx, y-cy) / radius;
          if (distance >= 1) continue;
          const key = y * width + x;
          let dot = dots.get(key);
          if (!dot) {
            const behindText = lines.some(box => x >= box.left && x <= box.right && y >= box.top && y <= box.bottom);
            dot = { x, y, until: 0, crest: 0, opacity: behindText ? .22 : .68 };
            dots.set(key, dot);
          }
          if (wave) {
            dot.crest = now + 100 + distance * 850;
            dot.amplitude = .85 * (1 - distance ** 2);
          } else {
            dot.until = Math.max(dot.until, now + fade * (1 - distance ** 2));
          }
        }
      }
    }
    function draw(now) {
      if (pending) {
        const rect = opening.getBoundingClientRect();
        light(pending.clientX - rect.left, pending.clientY - rect.top);
        pending = null;
      }
      ctx.fillStyle = color;
      for (const [key, dot] of dots) {
        const { x, y, until, crest } = dot;
        ctx.clearRect(x-4, y-4, 8, 8);
        const age = now - crest;
        const ripple = crest ? dot.amplitude * Math.max(0, 1 - Math.abs(age) / (age < 0 ? 130 : 530)) : 0;
        const power = Math.min(1, Math.max(ripple, (until-now)/fade, 0));
        if (power === 0) {
          if (age >= 0) dots.delete(key);
          continue;
        }
        ctx.globalAlpha = dot.opacity * power;
        ctx.beginPath();
        ctx.arc(x, y, 1 + 1.75 * power, 0, Math.PI * 2);
        ctx.fill();
      }
      if (!dots.size) lines = null;
      frame = dots.size ? requestAnimationFrame(draw) : null;
    }
    function schedule() {
      if (frame || !motion.matches) return;
      color = getComputedStyle(opening).getPropertyValue("--work");
      frame = requestAnimationFrame(draw);
    }
    function follow(point) {
      if (!motion.matches) return;
      pending = point;
      schedule();
    }
    const passive = { passive: true };
    opening.addEventListener("pointerdown", e => {
      if (!motion.matches || !e.isPrimary) return;
      if (e.pointerType === "touch") touch = e;
      follow(e);
    }, passive);
    opening.addEventListener("pointermove", e => {
      if (e.isPrimary) follow(e);
    }, passive);
    // Native scrolling cancels pointer events. Keep tracking the finger
    // without capturing it, changing touch-action or delaying the scroll.
    opening.addEventListener("touchmove", e => {
      if (e.touches.length === 1) follow(e.touches[0]);
    }, passive);
    opening.addEventListener("pointercancel", () => { touch = null; }, passive);
    opening.addEventListener("pointerup", e => {
      if (!touch || e.pointerId !== touch.pointerId) return;
      if (Math.hypot(e.clientX-touch.clientX, e.clientY-touch.clientY) < 12 && e.timeStamp-touch.timeStamp < 500) {
        const rect = opening.getBoundingClientRect();
        light(e.clientX-rect.left, e.clientY-rect.top, true);
        schedule();
      }
      touch = null;
    }, passive);
    if (motion.matches) {
      intro = setTimeout(() => {
        if (opening.getBoundingClientRect().top < 0 || document.hidden) return;
        light(opening.clientWidth * .32, 125, true);
        schedule();
      }, 450);
    }
    motion.addEventListener("change", () => {
      clearTimeout(intro);
      cancelAnimationFrame(frame);
      frame = pending = touch = lines = null;
      dots.clear();
      if (width) ctx.clearRect(0, 0, width, height);
    });
  }

  for (const summary of all(".workspace summary")) {
    summary.onclick = e => {
      if (summary.parentElement.open) e.preventDefault();
    };
  }
  // The preview may be a phone crop. Always open the full, stamped window.
  const windowTheme = matchMedia("(prefers-color-scheme: dark)");
  for (const link of all(".workspace [data-full-night]")) {
    const paper = link.href;
    const syncLink = () => { link.href = windowTheme.matches ? link.dataset.fullNight : paper; };
    syncLink();
    windowTheme.addEventListener("change", syncLink);
  }
  for (const app of all(".explorer")) {
    const screen = app.querySelector(".screen");
    const viewport = app.querySelector(".viewport");
    const views = all("[data-view]", app);
    const theme = app.querySelector(".theme");
    const narrow = matchMedia("(max-width:640px)");
    function syncTheme(night) {
      theme.setAttribute("aria-pressed", night);
      for (const source of all("[data-night]", screen)) source.media = night ? "all" : "not all";
      for (const source of all("[data-phone-night]", screen)) source.media = night ? "(max-width: 640px)" : "not all";
    }
    theme.onclick = () => syncTheme(theme.getAttribute("aria-pressed") !== "true");
    dark.addEventListener("change", () => syncTheme(dark.matches));
    syncTheme(dark.matches);
    function nameView() { views[0].textContent = narrow.matches ? "Chat" : "Split view"; }
    narrow.addEventListener("change", nameView);
    nameView();
    // The two projects have different sets of tabs. Coordinates are in app points.
    const rows = all("picture[data-shot]", screen).filter(p => p.dataset.shot !== "applied");
    const tabs = {tour:[277,189], changes:[469,176], split:[648,206]};
    const billing = {migrate:[277,181], working:[461,187]};
    const offsets = {split:0, tour:365, changes:365, working:365, migrate:895, applied:365};
    function frame(name) {
      viewport.scrollLeft = !narrow.matches && viewport.clientWidth < 800 ? offsets[name] : 0;
      viewport.scrollTop = 0;
    }
    function spot(name, x, y, width, height, label) {
      const button = document.createElement("button");
      button.type = "button";
      button.setAttribute("aria-label", label);
      const unit = (n, size) => narrow.matches ? 100 * n / size + "%" : n + "px";
      Object.assign(button.style, {
        left: unit(x, 359), top: unit(y, 487), width: unit(width, 359), height: unit(height, 487)
      });
      button.onclick = () => select(name, button.matches(":focus-visible"));
      screen.append(button);
      return button;
    }
    function select(name, keyboard = false) {
      app.dataset.current = name;
      for (const shot of all("picture", screen)) shot.setAttribute("aria-hidden", shot.dataset.shot !== name);
      for (const key of views) key.setAttribute("aria-pressed", key.dataset.view === (name === "applied" ? "migrate" : name));
      for (const b of all("button", screen)) {
        if (hints) hints.unobserve(b);
        b.remove();
      }
      const waiting = name === "migrate";
      if (narrow.matches) {
        if (name === "split") invite(spot("changes", 29, 274, 285, 28, "Show the two edited files"));
        if (waiting) spot("applied", 241, 357, 86, 21, "Allow migration");
      } else {
        desktopControls(name, waiting);
      }
      frame(name);
      if (keyboard) views.find(b => b.dataset.view === (name === "applied" ? "migrate" : name))?.focus({preventScroll:true});
    }
    function desktopControls(name, waiting) {
      const label = key => screen.querySelector('[data-shot="'+key+'"] img').alt;
      for (const picture of rows) {
        const key = picture.dataset.shot;
        const [x, y, width, height] = picture.dataset.row.split(",").map(Number);
        if (name === key) continue;
        const row = spot(key, x, waiting ? (key === "working" ? 351 : y+66) : y, width, height, label(key));
        if (key === "changes" && name === "split") {
          invite(row);
        }
      }
      for (const [key, [x,w]] of Object.entries(name in billing || name === "applied" ? billing : tabs)) {
        if (key !== name) spot(key, x, 37, w, 32, label(key));
      }
      if (waiting) spot("applied",1151,315,85,28,"Allow migration");
      if (name === "split") {
        spot("changes",300,291,248,32,"Show the two edited files");
        spot("changes",279,74,210,28,"Open Add a verbose flag");
      }
    }
    narrow.addEventListener("change", () => select(app.dataset.current));
    for (const [index, key] of views.entries()) {
      key.onclick = () => select(key.dataset.view);
      key.onkeydown = event => {
        const step = {ArrowLeft:-1, ArrowRight:1}[event.key];
        if (!step) return;
        event.preventDefault();
        select(views[(index + step + views.length) % views.length].dataset.view, true);
      };
    }
    select("split");
    new ResizeObserver(() => frame(app.dataset.current)).observe(viewport);
  }

  for (const stage of all(".stage")) {
    const states = all(".detail", stage);
    states.forEach((state, i) => {
      for (const button of all("button", state)) {
        if (button.dataset.rect) {
          const [x, y, w, h] = button.dataset.rect.split(",").map(Number);
          const image = state.querySelector("img");
          const horizontal = n => `calc(var(--full-w, 100%) * ${n / Number(image.getAttribute("width"))})`;
          const vertical = n => `calc(var(--full-h, 100%) * ${n / Number(image.getAttribute("height"))})`;
          Object.assign(button.style, {left:horizontal(x), top:vertical(y), width:horizontal(w), height:vertical(h)});
        }
        button.onclick = () => {
          const keyboard = button.matches(":focus-visible");
          const index = Number(button.dataset.next ?? (i === 0 ? 1 : 0));
          const next = states[index];
          state.hidden = true;
          next.hidden = false;
          stage.dataset.state = index;
          stage.querySelector("[role=status]").textContent = next.querySelector("img").alt;
          if (keyboard) next.querySelector(i === 2 ? ".send-request" : "button").focus({preventScroll:true});
        };
      }
    });
  }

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
