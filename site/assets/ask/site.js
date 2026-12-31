/* trekdesktop.com, on every page. All of it is extra: without this file every page reads the same,
   the system switcher and the menu are CSS and HTML, and every download link goes to the latest
   release. This picks the visitor's system, copies commands, and names the visitor's system on
   the last button. Once the page has loaded, and never before, it asks GitHub for the latest
   release and points each link at its file. That request gives up after six seconds, so nothing
   this file starts can keep a page loading or stay open. */
(() => {
  "use strict";
  const root = document.documentElement;
  root.classList.add("js");
  const all = (s, el = document) => [...el.querySelectorAll(s)];
  const query = new URLSearchParams(location.search);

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
  const NAMES = { mac: "macOS", win: "Windows", linux: "Linux" };

  /* ---- the visitor's system, or ?os=mac|win|linux|cli ---- */
  const asked = (query.get("os") || "").toLowerCase();
  const data = navigator.userAgentData;
  const ua = navigator.userAgent || "";
  const platform = (data && data.platform) || navigator.platform || "";
  const touchMac = /Mac/i.test(platform) && navigator.maxTouchPoints > 1;
  // A phone or a tablet, where nothing here can be installed.
  const mobile = !asked && Boolean((data && data.mobile) || /iPhone|iPad|iPod|Android/i.test(ua) || touchMac);
  const system = asked.startsWith("win") ? "win" : asked === "linux" ? "linux" : asked === "cli" ? "cli" : asked.startsWith("mac") ? "mac"
    : mobile ? "mac" : /Win/i.test(`${platform} ${ua}`) ? "win" : /Mac/i.test(`${platform} ${ua}`) ? "mac" : /Linux|X11|CrOS/i.test(`${platform} ${ua}`) ? "linux" : "mac";

  const group = document.querySelector(".group");
  const picked = () => { const on = document.querySelector(".switch input:checked"); return on ? on.value : null; };
  if (group) {
    if (mobile) {
      // The main step is the one a phone can take; each system's files are a tap away in the switcher.
      for (const i of all(".switch input")) i.checked = false;
      group.classList.add("is-phone");
    } else {
      const choice = document.querySelector(`.switch input[value="${system}"]`);
      if (choice) choice.checked = true;
    }
  }

  /* ---- the button at the end of the page downloads what the first one does ---- */
  const last = document.querySelector("[data-get]");
  const home = last ? last.getAttribute("href") : "";
  function same() {
    if (!last) return;
    const key = group ? picked() : mobile ? null : system;
    const first = group && key ? document.querySelector(`.pane-${key} .get`) : null;
    if (first) { last.textContent = first.textContent; last.href = first.href; return; }
    // A page without the switcher names the visitor's system itself.
    if (!group && NAMES[key]) {
      last.textContent = `Download for ${NAMES[key]}`;
      if (!last.dataset.build) last.dataset.build = key === "win" ? "win-setup" : key === "linux" ? "linux-appimage" : "mac-arm";
      return;
    }
    last.textContent = "Download Trek";
    last.setAttribute("href", home);
  }
  same();
  for (const i of all(".switch input")) i.addEventListener("change", same);

  /* ---- an Intel Mac or an Arm Linux visitor gets their own build on the main button ---- */
  function swapFor(build) {
    for (const pane of all(".pane")) {
      const main = pane.querySelector("[data-primary]"), alt = pane.querySelector("[data-alt]"), chip = pane.querySelector("[data-chip]");
      if (!main || !alt || !chip || alt.dataset.build !== build) continue;
      alt.dataset.build = main.dataset.build;
      main.dataset.build = build;
      chip.textContent = chip.dataset.b;
      alt.textContent = alt.dataset.labelB;
      const size = pane.querySelector("[data-size]");   // the size in the page was the other file's
      if (size) size.textContent = "";
    }
    if (last && !group && last.dataset.build) last.dataset.build = build;
  }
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
  async function chip() {
    if (mobile || asked) return null;
    if (system === "linux") return /aarch64|arm64|armv8/i.test(`${platform} ${ua}`) ? "linux-arm" : null;
    if (system !== "mac") return null;
    if (data && data.getHighEntropyValues) {
      try {
        const { architecture } = await data.getHighEntropyValues(["architecture"]);
        if (architecture === "arm") return null;
        if (architecture === "x86") return "mac-intel";
      } catch (_) { /* refused */ }
    }
    return chipFromGpu() === "mac-intel" ? "mac-intel" : null;
  }

  /* ---- the latest release's files ---- */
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
  function paint(rel) {
    const assets = (rel && rel.assets) || {};
    for (const a of all("[data-build]")) {
      const k = a.dataset.build;
      // Without GitHub's answer: the file by its lasting name where it has one, else the release's page;
      // on a page without the switcher, the home page's downloads.
      a.href = (assets[k] && assets[k].url) || FALLBACK[k] || (a === last && !group ? home : LATEST);
      if (a.hasAttribute("data-primary") && assets[k] && assets[k].size) {
        const s = a.closest(".pane").querySelector("[data-size]");
        if (s) s.textContent = ` · ${Math.round(assets[k].size / 1e6)} MB`;
      }
      if (a.hasAttribute("data-optional")) a.hidden = !assets[k];
    }
    if (group) same();
  }
  const lookup = async () => {
    const build = await chip();
    if (build) swapFor(build);
    paint(null);
    paint(await latest());
  };
  // Never before the page has loaded: a slow answer from GitHub can't hold the page's load up.
  if (document.readyState === "complete") setTimeout(lookup, 0);
  else addEventListener("load", () => setTimeout(lookup, 0), { once: true });

  /* ---- copy buttons: where the browser refuses the clipboard, the command is left selected ---- */
  const said = document.querySelector("[data-copied]");
  const say = (words) => { if (said) said.textContent = words; };
  for (const b of all(".cmds .copy")) {
    b.addEventListener("click", async () => {
      let done = false;
      try { await navigator.clipboard.writeText(b.dataset.copy); done = true; } catch (_) {
        getSelection().selectAllChildren(b.parentElement.querySelector("code"));
        try { done = document.execCommand("copy"); } catch (_) { /* refused */ }
      }
      b.textContent = done ? "Copied" : "Selected";
      say(done ? "Copied" : "Couldn’t copy. The command is selected.");
      clearTimeout(b.timer);
      b.timer = setTimeout(() => { b.textContent = "Copy"; say(""); }, 2000);
    });
  }

  /* ---- on a phone: send the page to a computer. The share sheet where the browser has one; where it
     has none or refuses, the link is copied; where that is refused too, a message to yourself opens. ---- */
  for (const b of all("[data-share]")) {
    const words = b.textContent;
    b.addEventListener("click", async () => {
      const url = location.origin + location.pathname;
      if (navigator.share) {
        try { await navigator.share({ title: document.title, url }); return; }
        catch (e) { if (e && e.name === "AbortError") return; /* closed without sharing */ }
      }
      try {
        await navigator.clipboard.writeText(url);
        b.textContent = "Link copied"; say("Link copied");
        setTimeout(() => { b.textContent = words; say(""); }, 2600);
      } catch (_) {
        const mail = document.createElement("a");
        mail.href = "mailto:?subject=" + encodeURIComponent(document.title) + "&body=" + encodeURIComponent(url);
        document.body.append(mail); mail.click(); mail.remove();
      }
    });
  }
})();
