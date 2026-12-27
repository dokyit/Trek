// make_og.mjs [SITE_DIR] [OUT.png]
// The share picture (1200 x 630) drawn from the home page itself, in headless Chrome: Paper, the
// mark, the first screen's headline with its three agents, large enough to read on a small link
// card, and Trek's window rising from the foot. Nothing appears on screen. Then:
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
      .og { position: relative; width: 1200px; height: 630px; overflow: hidden; text-align: center; color: var(--ink);
        background: radial-gradient(circle, color-mix(in srgb, var(--bd-2) 60%, transparent) 1px, transparent 1.3px) center top / 18px 18px, linear-gradient(var(--win), var(--surface)); }
      .og::before { content: ""; position: absolute; inset: 0; background: radial-gradient(ellipse 640px 330px at 50% 200px, var(--win) 55%, transparent); }
      .og > * { position: relative; }
      .og .lockup { margin-top: 44px; font-size: 40px; gap: 12px; }
      .og .lockup .mark { width: 42px; height: 42px; }
      .og h1 { margin: 26px 0 0; font: 600 104px/1.1 var(--display); letter-spacing: -.034em; }
      .og > .first { position: absolute; inset: 382px 60px auto; display: block; margin: 0; padding: 0; }
      .og .viewport { width: 100%; }\`;
    document.head.append(style);
    const og = document.createElement("div");
    og.className = "og";
    // The page's own styles for the headline and the window hang on these two.
    og.innerHTML = '<div class="intro"></div><div class="first"></div>';
    og.firstChild.append(pick(".mast .lockup"), pick(".intro h1"));
    og.lastChild.append(pick(".first .viewport"));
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
