// make_og.mjs [SITE_DIR] [OUT.png]
// The share picture (1200 x 630) drawn from the home page itself, in headless Chrome: the first
// screen's painting by day, the mark, the headline large enough to read on a small link card, and
// Trek's window rising from the foot. Nothing appears on screen. Then:
//   sips -s format jpeg -s formatOptions 88 OUT.png --out site/assets/img/og.jpg
// The words beside it for screen readers are OG_ALT in ask/build.py: keep them true to the picture.
import { writeFileSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { serve } from "./serve.mjs";
import { findChrome, openChrome } from "./test/browser.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const site = resolve(process.argv[2] || join(here, "../../site"));
const out = resolve(process.argv[3] || "og.png");
const card = { width: 1200, height: 630 };

const server = await serve(0, site);
let chrome;
try {
  chrome = await openChrome(findChrome());
  await chrome.send("Page.setBypassCSP", { enabled: true });   // for the styles added below
  await chrome.go(`http://127.0.0.1:${server.address().port}/`, card.width, "light");
  await chrome.run(`(async () => {
    const pick = (q) => document.querySelector(q);
    const style = document.createElement("style");
    style.textContent = \`
      body > :not(.og) { display: none !important; }
      .og { position: relative; width: 1200px; height: 630px; overflow: hidden; text-align: center; color: var(--ink); background: var(--bg); }
      .og .art { position: absolute; inset: 0; margin: 0; border-radius: 0; }
      .og .art img { width: 100%; height: 100%; object-fit: cover; object-position: 50% 4%; }
      .og > :not(.art) { position: relative; }
      .og .lockup { display: inline-flex; margin-top: 42px; font-size: 34px; gap: 11px; text-decoration: none; }
      .og .lockup .mark { width: 36px; height: 36px; }
      .og h1 { margin: 22px 0 0; font: 600 88px/1.04 var(--text); letter-spacing: -0.034em; }
      .og .og-window { position: absolute; inset: 356px 150px auto; border-radius: 12px; overflow: hidden; background: var(--win);
        box-shadow: 0 0 0 1px rgb(23 27 36 / .16), 0 30px 70px -20px rgb(23 27 36 / .5); }
      .og .og-window img { display: block; width: 100%; height: auto; }\`;
    document.head.append(style);
    const og = document.createElement("div");
    og.className = "og";
    og.innerHTML = '<div class="og-window"></div>';
    og.prepend(pick(".hero .art"), pick(".head .lockup"), pick(".hero h1"));
    og.lastChild.append(pick("[data-loop] .frame picture"));
    document.body.append(og);
    scrollTo(0, 0);
    await Promise.all([...og.querySelectorAll("img")].map((img) => { img.loading = "eager"; return img.decode(); }));
    await document.fonts.ready;
  })()`);
  writeFileSync(out, await chrome.shoot(card));
  console.log("wrote", out);
} finally {
  await chrome?.close();
  server.close();
}
