// The web remote is for Android phones (and a computer's browser) until Trek is on Google Play; an
// iPhone or iPad gets "Get Trek for iPhone" (`site/remote/iphone/`) instead. Twice: the site's
// worker (`site/_worker.js`) by the User-Agent, and the page (`site/remote/js/platform.js`),
// which also knows an iPad's Safari saying it's a Mac by its touch screen. In Node, then in
// headless Chrome as each device (skipped where there's no Chrome).
//
//   node script/site/test/run.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ROOT, headersFor, parseHeaders, routed, serve } from '../serve.mjs';
import { APP_STORE, IPHONE_PAGE, appleMobile } from '../../../site/remote/js/platform.js';
import worker from '../../../site/_worker.js';

const UA = {
  iphoneSafari: 'Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1',
  iphoneChrome: 'Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/142.0.7444.77 Mobile/15E148 Safari/604.1',
  iphoneFirefox: 'Mozilla/5.0 (iPhone; CPU iPhone OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) FxiOS/145.0 Mobile/15E148 Safari/605.1.15',
  ipadMobile: 'Mozilla/5.0 (iPad; CPU OS 26_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Mobile/15E148 Safari/604.1',
  ipod: 'Mozilla/5.0 (iPod touch; CPU iPhone OS 18_7 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.7 Mobile/15E148 Safari/604.1',
  // An iPad's Safari asking for desktop sites (its default), word for word a Mac's.
  ipadDesktop: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15',
  androidChrome: 'Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Mobile Safari/537.36',
  samsung: 'Mozilla/5.0 (Linux; Android 15; SM-S931B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/28.0 Chrome/130.0.0.0 Mobile Safari/537.36',
  // Android's Firefox asking for desktop sites says it's a Mac, with a touch screen.
  androidFirefoxDesktop: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:145.0) Gecko/20100101 Firefox/145.0',
  macChrome: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36',
  macSafari: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15',
  windowsEdge: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36 Edg/142.0.0.0',
  linuxHeadless: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/142.0.0.0 Safari/537.36',
};

// [user agent, touch points, an iPhone or iPad?, would the worker know it from the User-Agent alone?]
const CASES = [
  ['iphoneSafari', 5, true, true],
  ['iphoneChrome', 5, true, true],
  ['iphoneFirefox', 5, true, true],
  ['ipadMobile', 5, true, true],
  ['ipod', 5, true, true],
  ['ipadDesktop', 5, true, false],
  ['androidChrome', 5, false, false],
  ['samsung', 5, false, false],
  ['androidFirefoxDesktop', 5, false, false],
  ['macChrome', 0, false, false],
  ['macSafari', 0, false, false],
  ['windowsEdge', 10, false, false],
  ['linuxHeadless', 0, false, false],
];

const PAGE = readFileSync(join(ROOT, 'remote/iphone/index.html'), 'utf8');
const REMOTE = readFileSync(join(ROOT, 'remote/index.html'), 'utf8');

/** Pages' `env.ASSETS`, standing in: the remote's page and the iPhone one, and what it was asked. */
function assets() {
  const asked = [];
  return {
    asked,
    async fetch(input) {
      const request = input instanceof Request ? input : new Request(input);
      asked.push(request);
      const path = new URL(request.url).pathname;
      if (path === '/remote/index.html') return new Response(null, { status: 308, headers: { Location: '/remote/' } });
      if (request.headers.get('If-None-Match') === '"remote"') return new Response(null, { status: 304, headers: { ETag: '"remote"' } });
      const body = { '/remote/': REMOTE, '/remote/iphone/': PAGE }[path];
      return body ? new Response(body, { headers: { 'Content-Type': 'text/html; charset=utf-8', ETag: '"remote"' } }) : new Response('Not found', { status: 404 });
    },
  };
}

const visit = (path, ua, init = {}) => {
  const ASSETS = assets();
  return worker.fetch(new Request(`https://trekdesktop.com${path}`, { ...init, headers: { 'User-Agent': ua, ...(init.headers || {}) } }), { ASSETS }).then(async (res) => ({ res, text: res.body ? await res.text() : '', asked: ASSETS.asked }));
};

test('the page knows an iPhone, an iPad (a Mac with a touch screen) and an iPod, and nothing else', () => {
  for (const [name, touch, apple] of CASES) assert.equal(appleMobile(UA[name], touch), apple, name);
  assert.equal(appleMobile('', 0), false);
  assert.equal(appleMobile(undefined, undefined), false);
});

test('the worker sends an iPhone or iPad "Get Trek for iPhone" at the remote’s address, and leaves the rest the remote', async () => {
  for (const [name, , , byAgent] of CASES) {
    const { res, text } = await visit('/remote/', UA[name]);
    assert.equal(res.status, 200, name);
    assert.equal(text.includes('<title>Get Trek for iPhone</title>'), byAgent, `${name}: the iPhone page`);
    assert.equal(text.includes('<title>Trek Remote</title>'), !byAgent, `${name}: the remote`);
    assert.equal(res.headers.get('Vary'), 'User-Agent', `${name}: one address, two answers, kept apart`);
  }
  // A pairing link opens the same page: what's after `#` never reaches the site.
  assert.match((await visit('/remote/?demo', UA.iphoneSafari)).text, /Get Trek for iPhone/);
  // A HEAD asks the same, without the page.
  const head = await visit('/remote/', UA.iphoneSafari, { method: 'HEAD' });
  assert.equal(head.res.status, 200);
  assert.equal(new URL(head.asked[0].url).pathname, IPHONE_PAGE);
});

test('the worker gives both pages the remote’s headers, as _headers has them, which Pages doesn’t add for it', async () => {
  const want = headersFor(parseHeaders(readFileSync(join(ROOT, '_headers'), 'utf8')), '/remote/');
  for (const ua of [UA.iphoneSafari, UA.androidChrome]) {
    const { res } = await visit('/remote/', ua);
    for (const [name, value] of Object.entries(want)) assert.equal(res.headers.get(name), value, `${name} for ${ua.slice(13, 40)}`);
  }
});

test('the worker keeps the remote’s validators from an iPhone, and passes a redirect and other addresses as they are', async () => {
  // An iPhone that kept the remote asks again with its ETag: it gets the iPhone page, not a 304.
  const kept = await visit('/remote/', UA.iphoneSafari, { headers: { 'If-None-Match': '"remote"' } });
  assert.equal(kept.res.status, 200);
  assert.match(kept.text, /Get Trek for iPhone/);
  assert.equal(kept.asked[0].headers.get('If-None-Match'), null);
  // Android's does get its 304.
  assert.equal((await visit('/remote/', UA.androidChrome, { headers: { 'If-None-Match': '"remote"' } })).res.status, 304);
  const redirect = await visit('/remote/index.html', UA.androidChrome);
  assert.equal(redirect.res.status, 308);
  const other = await visit('/remote/js/main.js', UA.iphoneSafari);
  assert.equal(other.res.status, 404, 'passed to the files, untouched');
  assert.equal(other.res.headers.get('Vary'), null);
});

test('_routes.json runs the worker for the remote’s page alone', () => {
  const routes = JSON.parse(readFileSync(join(ROOT, '_routes.json'), 'utf8'));
  assert.equal(routes.version, 1);
  for (const path of ['/remote/', '/remote/index.html']) assert.ok(routed(routes, path), path);
  for (const path of ['/', '/privacy/', IPHONE_PAGE, '/remote/js/main.js', '/remote/sw.js', '/remote/remote.css', '/assets/home/home.css']) assert.ok(!routed(routes, path), path);
});

test('"Get Trek for iPhone" sends to the App Store, runs no script of the remote, and opens offline', async () => {
  assert.equal(APP_STORE, 'https://apps.apple.com/app/trek-coding-agent-inbox/id6844135022');
  assert.match(PAGE, /<h1>Get Trek for iPhone<\/h1>/);
  assert.ok(PAGE.includes(`id="get-trek-iphone" href="${APP_STORE}"`), 'its one button is the App Store link');
  assert.deepEqual([...PAGE.matchAll(/<script\b[^>]*src="([^"]+)"/g)].map((m) => m[1]), ['/remote/js/boot.js'], 'Night or Paper, and nothing else');
  assert.doesNotMatch(PAGE, /rel="manifest"/, 'not the remote to add to the Home Screen');
  const { listed } = await import('../remote-shell.mjs');
  assert.ok(listed().includes(IPHONE_PAGE), 'kept by the service worker, as the remote is');
  assert.ok(listed().includes('/remote/css/iphone.css'));
});

test('the remote sends an iPhone or iPad on before it reads a pairing link', () => {
  const main = readFileSync(join(ROOT, 'remote/js/main.js'), 'utf8');
  const start = main.indexOf('async function start()');
  const gate = main.indexOf('if (isAppleMobile())', start);
  assert.ok(gate > start && gate < main.indexOf('parsePairing(hash)', start), 'the first thing start() does');
  assert.match(main.slice(gate, gate + 120), /location\.replace\(IPHONE_PAGE\);\s*return;/);
});

// ---------------------------------------------------------------------------------------------
// In a browser: each device as Chrome can play it (its User-Agent, and a touch screen or none)

const chromePath = [
  process.env.TREK_TEST_BROWSER,
  process.env.CHROME_PATH,
  'C:/Program Files/Google/Chrome/Application/chrome.exe',
  'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
  '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge',
  '/usr/bin/google-chrome',
  '/usr/bin/chromium',
].find((p) => p && existsSync(p));

async function chrome() {
  const profile = mkdtempSync(join(tmpdir(), 'trek-iphone-test-'));
  const child = spawn(chromePath, ['--headless=new', `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-gpu', '--no-sandbox', '--remote-debugging-port=0', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
  const quit = () => {
    child.kill();
    setTimeout(() => rmSync(profile, { recursive: true, force: true, maxRetries: 3 }), 300).unref();
  };
  const address = await new Promise((ok, fail) => {
    let err = '';
    const timer = setTimeout(() => fail(new Error('Chrome did not start in 30 s')), 30000);
    child.stderr.on('data', (d) => {
      err += d;
      const m = /DevTools listening on (ws:\/\/\S+)/.exec(err);
      if (m) {
        clearTimeout(timer);
        ok(m[1]);
      }
    });
    child.on('error', fail);
  }).catch((e) => {
    quit();
    throw e;
  });
  const ws = new WebSocket(address);
  await new Promise((ok, fail) => {
    ws.onopen = ok;
    ws.onerror = () => fail(new Error("Chrome's DevTools socket did not open"));
  });
  let id = 0;
  const waiting = new Map();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    const w = m.id && waiting.get(m.id);
    if (!w) return;
    waiting.delete(m.id);
    if (m.error) w[1](new Error(m.error.message));
    else w[0](m.result);
  };
  const send = (method, params = {}, sessionId) =>
    new Promise((ok, fail) => {
      const i = ++id;
      waiting.set(i, [ok, fail]);
      ws.send(JSON.stringify({ id: i, method, params, sessionId }));
    });
  return {
    /** The page `url` leaves this device on, with its first heading, once it has settled. */
    async visit(url, userAgent, maxTouchPoints) {
      const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
      const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
      await send('Emulation.setUserAgentOverride', { userAgent }, sessionId);
      await send('Emulation.setTouchEmulationEnabled', { enabled: maxTouchPoints > 0, maxTouchPoints: Math.max(1, maxTouchPoints) }, sessionId);
      await send('Page.navigate', { url }, sessionId);
      const read = `JSON.stringify({ path: location.pathname, h1: document.querySelector('h1')?.textContent || '', ua: navigator.userAgent, touch: navigator.maxTouchPoints })`;
      let seen = null;
      for (let i = 0; i < 200; i++) {
        await new Promise((r) => setTimeout(r, 50));
        const got = await send('Runtime.evaluate', { expression: read, returnByValue: true }, sessionId).catch(() => null);
        const now = got?.result?.value && JSON.parse(got.result.value);
        if (now?.h1 && seen?.h1 === now.h1 && seen.path === now.path) break;
        seen = now;
      }
      await send('Target.closeTarget', { targetId });
      return seen;
    },
    close() {
      ws.close();
      quit();
    },
  };
}

test('in Chrome as each device: iPhones and iPads get Trek for iPhone, Android phones and computers the remote', { skip: (!chromePath || typeof WebSocket !== 'function') && 'no Chrome or Edge here', timeout: 120000 }, async () => {
  const site = await serve(0);
  const browser = await chrome();
  try {
    const url = `http://127.0.0.1:${site.address().port}/remote/#p=not-a-real-code`;
    for (const [name, touch, apple] of [CASES[0], CASES[3], CASES[5], CASES[6], CASES[9], CASES[11]]) {
      const got = await browser.visit(url, UA[name], touch);
      assert.equal(got.ua, UA[name], `${name}: played as asked`);
      if (apple) {
        assert.equal(got.h1, 'Get Trek for iPhone', name);
      } else {
        assert.equal(got.path, '/remote/', name);
        assert.notEqual(got.h1, 'Get Trek for iPhone', name);
      }
    }
    // An iPad saying it's a Mac is sent on by the page itself (the worker can't tell).
    assert.equal((await browser.visit(url, UA.ipadDesktop, 5)).path, IPHONE_PAGE);
  } finally {
    browser.close();
    site.close();
  }
});
