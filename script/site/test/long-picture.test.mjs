// A long picture in the web remote: its top where a thread or a note shows it, all of it, scrolling,
// when it's opened; and from a computer that doesn't send the part asked for (Trek 0.4.81 and
// before), the same requests and the same drawing as there were. The rule in Node, the rest in
// headless Chrome against the demo computer; without Chrome that part is left out.
//
//   node --test script/site/test/long-picture.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT, serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';
import { state } from '../../../site/remote/js/model.js';
import { asking, isLong, longOne } from '../../../site/remote/js/long-picture.js';
import { sent } from '../../../site/remote/js/demo/media.js';

test('a page’s full-length screenshot is long; a phone’s screen isn’t, nor a sliver', () => {
  assert.ok(isLong(1440, 8686));
  assert.ok(isLong(390, 11716));
  assert.ok(!isLong(1179, 2556));
  // A folded phone's cover screen, the tallest there is.
  assert.ok(!isLong(904, 2316));
  assert.ok(!isLong(100, 4000));
  assert.ok(!isLong(8686, 1440));
});

test('the part is asked for only where the computer sends it', (t) => {
  t.after(() => (state.features = new Set()));
  const msg = { type: 'media', thread_id: 't', path: 'a.png' };
  state.features = new Set(['media', 'attachment', 'note_images']);
  assert.deepEqual(asking(msg, 1024, 'top'), { ...msg, max_px: 1024 });
  assert.ok(!longOne({ width: 340, height: 2048 }), 'one fitted by an older Trek is drawn as before');
  state.features.add('long_pictures');
  assert.deepEqual(asking(msg, 1024, 'top'), { ...msg, max_px: 1024, long: 'top' });
  assert.ok(longOne({ width: 1024, height: 1024, cut: true }));
  assert.ok(longOne({ width: 1410, height: 8506 }));
  assert.ok(!longOne({ width: 1024, height: 1024 }));
});

test('the demo computer sends a long one as Trek does', () => {
  assert.deepEqual(sent(1440, 8686, { max_px: 1024 }), [170, 1024, null]);
  assert.deepEqual(sent(1440, 8686, { max_px: 1024, long: 'top' }), [1024, 1024, 6177]);
  const [w, h, tall] = sent(1440, 8686, { max_px: 2048, long: 'whole' });
  assert.ok(w > 1400 && w * h <= 12.01e6 && tall === null, `${w}×${h}`);
  assert.deepEqual(sent(1600, 1000, { max_px: 1024, long: 'top' }), [1024, 640, null]);
});

// Set up in the page: the demo with a thread and a note that show a full page (and a chart beside
// it), what it's asked kept in `asked`.
const SET_UP = (older) => `(async () => {
  const until = async (f, what) => { for (let i = 0; i < 400; i++) { const got = f(); if (got) return got; await new Promise((r) => setTimeout(r, 25)); } throw new Error('never: ' + what); };
  window.until = until;
  const app = window.app = await import('/remote/js/model.js');
  await until(() => app.state.route.screen === 'welcome', 'the page');
  await app.startDemo();
  await until(() => app.state.haveSnapshot, 'the demo');
  const { DemoClient } = await import('/remote/js/demo.js');
  if (${older}) app.state.features.delete('long_pictures');
  window.asked = [];
  const ask = DemoClient.prototype.ask;
  DemoClient.prototype.ask = function (msg) {
    asked.push(msg);
    if (msg.type === 'subscribe' && msg.thread_id === 't-done') this.transcripts['t-done'][1].text = 'The whole page:\\n\\n![The page](shots/full-page.png)\\n\\n![Hit rate](docs/hit-rate.png)';
    return ask.call(this, msg);
  };
  // A note with the same page, which is a photo added to it.
  const page = document.createElement('canvas');
  page.width = 600; page.height = 4000;
  const g = page.getContext('2d');
  g.fillStyle = '#fff'; g.fillRect(0, 0, 600, 4000); g.fillStyle = '#c00'; g.fillRect(0, 0, 600, 80);
  const { note } = await app.ask({ type: 'create_note', body: 'Pages' });
  const added = await app.ask({ type: 'add_note_image', note_id: note.id, data: page.toDataURL('image/jpeg').split(',')[1] });
  await app.ask({ type: 'save_note', note_id: note.id, body: 'Pages\\n\\n![The page](' + added.path + ')' });
  window.noteId = note.id;
  // Whether each long picture opened had the keyboard by the time it was in the page, before it was
  // painted: a key pressed as soon as it shows is its own.
  window.ready = [];
  new MutationObserver((seen) => {
    for (const el of seen.flatMap((m) => [...m.addedNodes])) {
      const page = el.matches?.('.long-page') ? el : el.querySelector?.('.long-page');
      if (page) ready.push(document.activeElement === page);
    }
  }).observe(document.body, { childList: true, subtree: true });
  asked.length = 0;
})()`;

const box = (selector) => `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`;

test('a long picture shows its top and opens to scroll; an older computer’s is as it was', { timeout: 240_000 }, async (t) => {
  if (process.env.SITE_TEST_NO_BROWSER) return t.skip('SITE_TEST_NO_BROWSER is set');
  const path = findChrome();
  if (!path || typeof WebSocket !== 'function') return t.skip('no Chrome to draw in');
  const shots = process.env.SITE_TEST_SHOTS;
  if (shots) mkdirSync(shots, { recursive: true });
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(path);
    const { run, send } = browser;
    const shoot = async (name, width) => shots && writeFileSync(join(shots, `${name}.png`), await browser.shoot({ width, height: 900 }));
    const key = async (name, code) => {
      for (const type of ['rawKeyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key: name, code: name, windowsVirtualKeyCode: code });
    };
    const finger = async (points) => {
      await send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [points[0]] });
      for (const p of points.slice(1)) {
        await send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [p] });
        await new Promise((r) => setTimeout(r, 30));
      }
      await send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    };
    const drag = (x0, y0, x1, y1) => finger(Array.from({ length: 11 }, (_, i) => ({ x: x0 + ((x1 - x0) * i) / 10, y: y0 + ((y1 - y0) * i) / 10 })));
    const scrolled = () => run(`document.querySelector('.long-page').scrollTop`);
    const open = async (width, scheme, older) => {
      // From a blank page, as every visit has the same address (the remote drops `?demo` from its own).
      await browser.go('about:blank', width, scheme, 2);
      await browser.go(`http://127.0.0.1:${server.address().port}/remote/`, width, scheme, 2);
      await send('Emulation.setTouchEmulationEnabled', { enabled: width < 700 });
      await run(SET_UP(older));
    };
    const thread = () => run(`(app.go({ screen: 'thread', threadId: 't-done' }), until(() => document.querySelectorAll('.md-pic img[src]').length === 2 && [...document.querySelectorAll('.md-pic img')].every((i) => i.naturalWidth), 'the pictures')).then(() => document.querySelector('.md-pic').scrollIntoView({ block: 'center' }))`);

    for (const [width, scheme] of [[390, 'dark'], [390, 'light'], [1280, 'dark'], [1280, 'light']]) {
      await open(width, scheme, false);
      await thread();
      const at = `${width} px, ${scheme}`;
      assert.ok(await run(`asked.filter((m) => m.type === 'media').every((m) => m.long === 'top' && m.max_px === 1024)`), at);
      const shown = await run(box('.md-pic.long'));
      const img = await run(box('.md-pic.long img'));
      const column = await run(`document.querySelector('.md-pic.long').parentElement.clientWidth`);
      assert.ok(Math.abs(shown.w - Math.min(column, 1024)) < 2, `${at}: ${shown.w} of ${column} wide`);
      assert.ok(shown.h > 250 && shown.h <= 363, `${at}: ${shown.h} high`);
      assert.ok(Math.abs(shown.w - 2 - img.w) < 1 && Math.abs(shown.h - 2 - img.h) < 1, `${at}: the border is the picture's`);
      assert.equal(await run(`document.querySelectorAll('.md-pic.long').length`), 1, 'the chart stays whole');
      assert.equal(await run(`document.querySelectorAll('.md-pic .see-all').length`), 1);
      assert.match(await run(`document.querySelector('.md-pic.long').getAttribute('aria-label')`), /^The page, long picture\. Only its top shows here/);
      await shoot(`answer-${width}-${scheme}`, width);

      // Opened: all of it, from its top, as wide as the screen, with the keyboard.
      await run(`document.querySelector('.md-pic.long').click()`);
      await run(`until(() => document.querySelector('.viewer .long-page img')?.naturalWidth, 'the whole page')`);
      assert.ok(await run(`asked.some((m) => m.long === 'whole' && m.max_px === 2048)`));
      const full = await run(box('.long-page img'));
      const across = await run(`document.querySelector('.long-page').clientWidth`);
      assert.ok(Math.abs(full.w - across) < 1 && full.h > full.w * 5.9, `${at}: ${full.w}×${full.h} in ${across}`);
      assert.equal(await scrolled(), 0);
      assert.ok(full.y >= 60, 'its first lines are clear of the buttons');
      await shoot(`opened-${width}-${scheme}`, width);
      await key('End', 35);
      await run(`until(() => { const e = document.querySelector('.long-page'); return e.scrollTop + e.clientHeight >= e.scrollHeight - 2; }, 'its end')`);
      await shoot(`opened-end-${width}-${scheme}`, width);
      // Chrome drops a key pressed as the last one's scroll is ending, whatever the page: pressed
      // again until it's there. Only here: a first key that's missed is the viewer's fault.
      for (let i = 0; i < 40 && (await scrolled()) !== 0; i++) {
        await key('Home', 36);
        await new Promise((r) => setTimeout(r, 250));
      }
      assert.equal(await scrolled(), 0, `${at}: Home goes back to its top`);

      if (width < 700) {
        // A finger up scrolls, then a pull down goes back through it rather than closing.
        await drag(200, 700, 200, 300);
        await run(`until(() => document.querySelector('.long-page').scrollTop > 200, 'a scroll')`);
        await drag(200, 300, 200, 450);
        assert.ok(await run(`!!document.querySelector('.viewer')`), 'part-way down, a pull only scrolls');
        // Sideways, the next picture: a chart, whole.
        await drag(330, 500, 80, 500);
        await run(`until(() => document.querySelector('.viewer-img:not(.blurred)'), 'the chart')`);
        assert.equal(await run(`document.querySelector('.viewer .long-page')`), null);
        await drag(80, 500, 330, 500);
        await run(`until(() => document.querySelector('.long-page img')?.naturalWidth, 'back')`);
        // Two taps zoom where they were, two more go back.
        for (const _ of [0, 1]) await finger([{ x: 300, y: 500 }]);
        await run(`until(() => document.querySelector('.long-page.zoomed'), 'the zoom')`);
        assert.ok((await run(box('.long-page img'))).w > 900);
        await new Promise((r) => setTimeout(r, 400));
        for (const _ of [0, 1]) await finger([{ x: 300, y: 500 }]);
        await run(`until(() => !document.querySelector('.long-page.zoomed'), 'zoomed out')`);
        await run(`document.querySelector('.long-page').scrollTo(0, 0)`);
        // From its top, a pull closes it.
        await drag(200, 300, 200, 560);
      } else {
        await send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 600, y: 500, deltaX: 0, deltaY: 600 });
        await run(`until(() => document.querySelector('.long-page').scrollTop > 300, 'the wheel')`);
        const before = await scrolled();
        await send('Input.dispatchMouseEvent', { type: 'mousePressed', x: 600, y: 600, button: 'left', clickCount: 1 });
        await send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 600, y: 400, button: 'left' });
        await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x: 600, y: 400, button: 'left', clickCount: 1 });
        assert.ok((await scrolled()) > before + 150, 'a drag scrolls it');
        await key('Escape', 27);
      }
      await run(`until(() => !document.querySelector('.viewer') && !history.state?.viewer, 'closed')`);

      // A note's, the same way.
      await run(`(app.go({ screen: 'note', noteId }), until(() => document.querySelector('.note-img.long img')?.naturalWidth, 'the note'))`);
      const kept = await run(box('.note-img.long'));
      assert.ok(kept.w > Math.min(width - 60, 590) && kept.h <= 323, `${at}: a note's is ${kept.w}×${kept.h}`);
      await shoot(`note-${width}-${scheme}`, width);
      await run(`document.querySelector('.note-img.long').click()`);
      await run(`until(() => document.querySelector('.note-viewer .long-page img')?.naturalWidth, 'the note’s opened')`);
      await key('End', 35);
      await run(`until(() => document.querySelector('.long-page').scrollTop > 400, 'the note’s end')`);
      await key('Escape', 27);
      await run(`until(() => !document.querySelector('.note-viewer'), 'the note’s closed')`);
      assert.deepEqual(await run(`[...new Set(ready)]`), [true], `${at}: each had the keyboard as it showed`);
      assert.ok(await run(`ready.length >= 2`), `${at}: the thread's and the note's were both seen`);
    }

    // One attached and not sent yet opens to scroll too.
    await open(390, 'dark', false);
    await run(`(app.go({ screen: 'thread', threadId: 't-done' }), until(() => document.querySelector('textarea'), 'the composer'))`);
    await run(`(async () => {
      const page = new OffscreenCanvas(900, 5000);
      page.getContext('2d').fillRect(0, 0, 900, 5000);
      const files = new DataTransfer();
      files.items.add(new File([await page.convertToBlob({ type: 'image/png' })], 'page.png', { type: 'image/png' }));
      const input = [...document.querySelectorAll('input[type=file]')].find((i) => /image/.test(i.accept)) || document.querySelector('input[type=file]');
      input.files = files.files;
      input.dispatchEvent(new Event('change', { bubbles: true }));
      (await until(() => document.querySelector('button.media-tile.photo'), 'the photo')).click();
      await until(() => document.querySelector('.viewer .long-page img')?.naturalWidth, 'the photo opened');
    })()`);
    await key('Escape', 27);

    // A computer from before: asked as it was, drawn as it was, opened as it was.
    await open(390, 'dark', true);
    await thread();
    await run(`document.querySelector('.md-pic').click()`);
    await run(`until(() => document.querySelector('.viewer-img:not(.blurred)'), 'opened')`);
    assert.equal(await run(`document.querySelectorAll('.md-pic.long, .see-all, .long-page, .viewer.long').length`), 0);
    const strip = await run(box('.viewer-img:not(.blurred)'));
    assert.ok(strip.h <= 900 && strip.w < 160, `fitted whole: ${strip.w}×${strip.h}`);
    await key('Escape', 27);
    await run(`until(() => !document.querySelector('.viewer') && !history.state?.viewer, 'closed')`);
    await run(`(app.go({ screen: 'note', noteId }), until(() => document.querySelector('.note-img img')?.naturalWidth, 'the note'))`);
    await run(`document.querySelector('.note-img').click()`);
    await run(`until(() => document.querySelector('.note-viewer-pic img'), 'the note’s opened')`);
    assert.ok(await run(`asked.filter((m) => m.max_px).length >= 4 && asked.every((m) => !('long' in m))`), 'nothing new is asked of it');
  } catch (err) {
    // What it looked like when it went wrong.
    if (shots && browser) writeFileSync(join(shots, 'failed.png'), await browser.shoot({ width: 390, height: 900 }));
    throw err;
  } finally {
    await browser?.close();
    server.close();
  }
});
