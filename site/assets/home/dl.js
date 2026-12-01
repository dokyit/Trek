/* Download. Each [data-dlset] is a block of tabs (macOS, Windows, Linux, Command line) over one
   card; the visitor's own system is chosen when the page opens, and every block on the page shows
   the same tab. [data-build] links point at their own files once GitHub's API has answered the
   latest release (the version and sizes come from there too, never from the page); [data-dl] links
   (the bar's Download) go straight to the visitor's build. The only request elsewhere is to GitHub. */
(() => {
  "use strict";
  const all = (s, root = document) => Array.from(root.querySelectorAll(s));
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
  // Each pattern is anchored at both ends, so symbols (.dSYM.zip, .pdb.zip, .debug.tar.gz),
  // tarballs and signatures (.minisig) never match, nor does one architecture's file another's.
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
    const ua = navigator.userAgent || "";
    const data = navigator.userAgentData;
    const platform = (data && data.platform) || navigator.platform || "";
    const touchMac = /Mac/i.test(platform) && navigator.maxTouchPoints > 1;
    if ((data && data.mobile) || /iPhone|iPad|iPod|Android/i.test(ua) || touchMac) return { os: "mobile", tab: "mac", build: null };
    if (/Win/i.test(platform) || /Windows/i.test(ua)) return { os: "windows", tab: "win", build: "win-setup" };
    if (/Mac/i.test(platform) || /Macintosh/i.test(ua)) {
      let build = null;
      if (data && data.getHighEntropyValues) {
        try {
          const { architecture } = await data.getHighEntropyValues(["architecture"]);
          if (architecture === "arm") build = "mac-arm"; else if (architecture === "x86") build = "mac-intel";
        } catch (_) { /* refused */ }
      }
      if (!build) build = chipFromGpu();
      return { os: "mac", tab: "mac", build: build || "mac-arm" };
    }
    if (/Linux|X11|CrOS/i.test(`${platform} ${ua}`)) {
      const arm = /aarch64|arm64|armv8/i.test(`${platform} ${ua}`);
      return { os: "linux", tab: "linux", build: arm ? "linux-arm" : "linux-appimage" };
    }
    return { os: "other", tab: "mac", build: null };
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
      return { version: String(rel.tag_name || "").replace(/^v/, ""), assets };
    } catch (_) { return null; } finally { clearTimeout(timer); }
  }

  // An Intel Mac or an Arm Linux visitor gets their own build as the panel's main download; the
  // build it replaces takes the place of theirs under "Other".
  function swapFor(build) {
    for (const panel of all(".dl-panel")) {
      const main = panel.querySelector("[data-primary]");
      const alt = panel.querySelector("[data-alt]");
      const chip = panel.querySelector("[data-chip]");
      if (!main || !alt || !chip || alt.dataset.build !== build) continue;
      alt.dataset.build = main.dataset.build;
      main.dataset.build = build;
      chip.textContent = chip.dataset.b;
      alt.querySelector("[data-alt-label]").textContent = alt.dataset.labelB;
    }
  }

  function paint(who, rel) {
    const assets = (rel && rel.assets) || {};
    const href = (k) => (assets[k] && assets[k].url) || FALLBACK[k] || LATEST;
    for (const a of all("[data-build]")) {
      const k = a.dataset.build;
      a.href = href(k);
      const s = a.querySelector("[data-size]");
      if (s) s.textContent = assets[k] && assets[k].size ? mb(assets[k].size) : "";
      if (a.hasAttribute("data-optional")) a.hidden = !assets[k];
    }
    if (rel && rel.version) {
      for (const panel of all(".dl-panel")) {
        const v = panel.querySelector("[data-ver]");
        const main = panel.querySelector("[data-primary]");
        if (!v || !main) continue;
        const a = assets[main.dataset.build];
        v.textContent = `Version ${rel.version}${a && a.size ? ` · ${mb(a.size)}` : ""}`;
      }
    }
    for (const a of all("[data-dl]")) a.href = who.build ? href(who.build) : "#download";
  }

  // Tabs: one selected at a time, arrows and Home/End move along them (and choose as they go),
  // and every block on the page follows. Panels share one grid cell, so the card's height is
  // the tallest panel's and never changes as the tab does.
  const sets = all("[data-dlset]");
  function choose(os, focusIn) {
    for (const set of sets) {
      for (const t of all('[role="tab"]', set)) {
        const on = t.dataset.os === os;
        t.setAttribute("aria-selected", String(on));
        t.tabIndex = on ? 0 : -1;
        if (on && set === focusIn) t.focus();
      }
      for (const p of all('[role="tabpanel"]', set)) p.classList.toggle("is-on", p.dataset.os === os);
    }
  }
  for (const set of sets) {
    set.classList.add("is-live");
    const tabs = all('[role="tab"]', set);
    set.addEventListener("click", (e) => {
      const t = e.target.closest('[role="tab"]');
      if (t) choose(t.dataset.os, null);
    });
    set.querySelector('[role="tablist"]').addEventListener("keydown", (e) => {
      const i = tabs.indexOf(document.activeElement);
      if (i < 0) return;
      const n = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 }[e.key];
      if (n === undefined) return;
      e.preventDefault();
      choose(tabs[(n + tabs.length) % tabs.length].dataset.os, set);
    });
    // Copy: the text in data-copy, said once in words for a screen reader, and a tick for a moment.
    const said = set.querySelector("[data-copied]");
    set.addEventListener("click", async (e) => {
      const b = e.target.closest(".copy");
      if (!b) return;
      try {
        await navigator.clipboard.writeText(b.dataset.copy);
        b.classList.add("is-done");
        if (said) said.textContent = "Copied";
        setTimeout(() => { b.classList.remove("is-done"); if (said) said.textContent = ""; }, 1600);
      } catch (_) {
        if (said) said.textContent = "Couldn’t copy. Select the text instead.";
      }
    });
  }

  detect().then((who) => {
    if (who.build === "mac-intel" || who.build === "linux-arm") swapFor(who.build);
    if (who.tab !== "mac") choose(who.tab, null);
    paint(who, null);
    latest().then((rel) => { if (rel) paint(who, rel); });
  });
})();
