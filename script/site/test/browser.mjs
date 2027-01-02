// A browser for the tests that look at pages as they're drawn: the machine's own Chrome, headless.

import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { quit } from './quit.mjs';

/** Where Chrome is on this machine, or null. */
export function findChrome() {
  const named = [process.env.CHROME_PATH, '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium',
    join(process.env.PROGRAMFILES || 'C:\\Program Files', 'Google\\Chrome\\Application\\chrome.exe'),
    join(process.env['PROGRAMFILES(X86)'] || 'C:\\Program Files (x86)', 'Google\\Chrome\\Application\\chrome.exe')];
  for (const dir of (process.env.PATH || '').split(delimiter)) for (const name of ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser']) named.push(join(dir, name));
  return named.find((p) => p && existsSync(p)) || null;
}

// How long Chrome may take over one command. macOS can leave a page's process without the processor
// for over half a minute when every core is busy (up to 61 s measured with this limit, on an 8 GB
// Mac under heavy load); it then goes on as if nothing had happened. A page that hangs for good still fails, and says what Chrome was doing.
const LIMIT = 90000;

/** Chrome started with a profile of its own: its process, the profile's folder and the address of its
 * DevTools socket. On a busy machine it may quit as it starts, so it's started up to three times. */
export async function start(path) {
  for (let tries = 1; ; tries++) {
    const profile = mkdtempSync(join(tmpdir(), 'trek-site-test-'));
    const child = spawn(path, ['--headless=new', `--user-data-dir=${profile}`, '--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-gpu',
      '--no-sandbox', '--hide-scrollbars', '--remote-debugging-port=0', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
    let err = '';
    let timer;
    try {
      const address = await new Promise((ok, fail) => {
        timer = setTimeout(() => fail(new Error('Chrome did not start in 30 s')), 30000);
        child.stderr.on('data', (d) => {
          err += d;
          const m = /DevTools listening on (ws:\/\/\S+)/.exec(err);
          if (m) ok(m[1]);
        });
        child.on('error', fail);
        // Once it has nothing more to say, or soon after: what it started may keep that open.
        child.on('exit', (code, signal) => {
          const left = () => fail(new Error(`Chrome left before it could be reached (${signal || code})`));
          child.stderr.once('close', left);
          setTimeout(left, 500).unref();
        });
      });
      return { child, profile, address, said: () => err.trim().slice(-2000) || 'nothing' };
    } catch (e) {
      await quit(child, profile);
      if (tries === 3) throw new Error(`${e.message}, the third time too. Its last words: ${err.trim().slice(-2000) || 'none'}`);
    } finally {
      clearTimeout(timer);
    }
  }
}

/** Headless Chrome over its DevTools socket, for one page at a time: `go` there, `run` an expression
 * in it, `shoot` a picture of it, `close`. Nothing appears on screen. */
export async function openChrome(path) {
  const { child, profile, address, said } = await start(path);
  try {
    const ws = new WebSocket(address);
    await new Promise((ok, fail) => { ws.onopen = ok; ws.onerror = () => fail(new Error("Chrome's DevTools socket did not open")); });
    let id = 0;
    let page = 'about:blank';
    let gone = null;
    const waiting = new Map();
    // Nothing answers any more: every command fails at once, and says why.
    const lost = (why) => {
      gone ??= Object.assign(new Error(`${why} at ${page}. Chrome's last words: ${said()}`), { lost: true });
      for (const [, fail] of waiting.values()) fail(gone);
      waiting.clear();
    };
    ws.onclose = () => lost('Chrome closed its DevTools socket');
    ws.onmessage = (e) => {
      const m = JSON.parse(e.data);
      if (m.method === 'Inspector.targetCrashed') lost("The page's process crashed");
      if (!m.id || !waiting.has(m.id)) return;
      const [ok, fail] = waiting.get(m.id);
      waiting.delete(m.id);
      if (m.error) fail(new Error(m.error.message));
      else ok(m.result);
    };
    const ask = (method, params, sessionId) => new Promise((ok, fail) => {
      if (gone) return fail(gone);
      const i = ++id;
      waiting.set(i, [ok, fail]);
      ws.send(JSON.stringify({ id: i, method, params, sessionId }));
    });
    const answers = (method, params, sessionId) => Promise.race([ask(method, params, sessionId).then(() => 'answers', () => 'answers with an error'), new Promise((r) => setTimeout(r, 3000, 'is silent'))]);
    const send = async (method, params = {}, sessionId, limit = LIMIT) => {
      let timer;
      const late = new Promise((r) => { timer = setTimeout(r, limit, 'late'); });
      const got = await Promise.race([ask(method, params, sessionId), late]).finally(() => clearTimeout(timer));
      if (got !== 'late') return got;
      const [browser, tab] = await Promise.all([answers('Browser.getVersion'), answers('Runtime.evaluate', { expression: '1' }, sessionId)]);
      throw Object.assign(new Error(`${method} took over ${limit / 1000} s at ${page}; Chrome itself ${browser}, the page ${tab}. Chrome's last words: ${said()}`), { lost: true });
    };
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
    const run = async (expression, limit) => {
      const { result, exceptionDetails: thrown } = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }, sessionId, limit);
      if (thrown) throw new Error(thrown.exception?.description || thrown.text);
      return result.value;
    };
    return {
      run,
      /** A DevTools command for the page: a key pressed, a finger moved. */
      send: (method, params) => send(method, params, sessionId),
      async shoot({ width, height }) {
        return Buffer.from((await send('Page.captureScreenshot', { format: 'png', clip: { x: 0, y: 0, width, height, scale: 1 }, captureBeyondViewport: true }, sessionId)).data, 'base64');
      },
      async go(url, width, scheme, scale = 1) {
        page = url;
        await send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: scale, mobile: width < 700 }, sessionId);
        await send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }, { name: 'prefers-reduced-motion', value: 'reduce' }] }, sessionId);
        await send('Page.navigate', { url }, sessionId);
        // The page asked for, loaded: asked of the page itself, so an earlier page's load can't answer.
        const there = `location.href.split('#')[0] === ${JSON.stringify(url)} && document.readyState === 'complete'`;
        // An error is the page changing under the question, unless Chrome or the page is lost.
        const until = Date.now() + LIMIT;
        while (!(await run(there).catch((e) => { if (e.lost) throw e; return false; }))) {
          if (Date.now() > until) throw new Error(`${url} did not load in ${LIMIT / 1000} s`);
          await new Promise((r) => setTimeout(r, 50));
        }
      },
      async close() { try { ws.close(); } catch { /* already gone */ } await quit(child, profile); },
    };
  } catch (e) {
    await quit(child, profile);
    throw e;
  }
}
