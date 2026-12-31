// holdup.mjs PLAYWRIGHT_DIR URL [WAIT_MS]  -- in the Safari engine: does the load event fire, and what is
// still being asked for afterwards? Used with stall.py, which leaves chosen requests unanswered.
import {createRequire} from 'node:module'; import path from 'node:path'; import {pathToFileURL} from 'node:url';
const [pwDir, url, waitMs = '8000'] = process.argv.slice(2);
const require = createRequire(path.join(path.resolve(pwDir), 'x.js'));
const pw = await import(pathToFileURL(require.resolve('playwright-webkit')).href); const webkit = pw.webkit || pw.default.webkit;
const b = await webkit.launch();
for (const [w, h] of [[1440, 900], [390, 844]]) {
  const c = await b.newContext({viewport: {width: w, height: h}, deviceScaleFactor: 2});
  const p = await c.newPage();
  const open = new Set(), asked = [];
  p.on('request', (r) => { open.add(r.url()); asked.push(r.url()); });
  p.on('requestfinished', (r) => open.delete(r.url()));
  p.on('requestfailed', (r) => open.delete(r.url()));
  const t0 = Date.now(); let loaded = null, before = 0;
  p.once('load', () => { loaded = Date.now() - t0; before = asked.length; });
  await p.goto(url, {waitUntil: 'commit'});
  await p.waitForTimeout(+waitMs);
  const name = (u) => u.split('/').pop();
  console.log(`${w}: load event ${loaded === null ? 'NOT fired in ' + waitMs + ' ms' : 'after ' + loaded + ' ms'} | asked before load: ${before} | asked after: ${asked.length - before} | still open: ${[...open].map(name).join(', ') || 'none'}`);
  if (loaded !== null) console.log('   before load: ' + asked.slice(0, before).map(name).join(' '));
  await c.close();
}
await b.close();
