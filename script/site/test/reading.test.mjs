// Guides, docs and comparisons share native section links.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { ROOT, serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';

const read = file => readFileSync(join(ROOT, file), 'utf8');

test('the main menu leads with Features and the demo only needs its four step controls', () => {
  const home = read('index.html');
  const menu = home.match(/<nav id="site-nav".*?<\/nav>/s)[0];
  assert.deepEqual([...menu.matchAll(/href="([^"]+)"/g)].map(m => m[1]),
    ['/features/', '/compare/', '/docs/', '/support/']);
  assert.match(read('features/browser/index.html'), /href="\/features\/" aria-current="page"/);
  const rail = home.match(/<div class="first-rail">.*?<\/div>/s)[0];
  assert.equal(rail.match(/<button /g).length, 4);
  assert.deepEqual([...rail.matchAll(/data-go="(\d+)"/g)].map(m => m[1]), ['0', '1', '2', '3']);
  assert.doesNotMatch(rail, /data-do=|first-do|Replay|Open it|Next|Answer/);
  assert.match(read('llms-full.txt'), /# Run your coding agents side by side\./);
});

test('former lists and blog posts redirect directly to live pages', () => {
  const redirects = read('_redirects').split('\n').map(line => line.trim().split(/\s+/));
  for (const [old, target] of [['/blog', '/docs/'], ['/guides', '/docs/'],
    ['/blog/claude-code-phone-notifications', '/guides/claude-code-phone-notifications/']]) {
    for (const suffix of ['', '/', '/index.html']) {
      assert.deepEqual(redirects.find(([path]) => path === old + suffix), [old + suffix, target, '301']);
    }
    assert.match(read(target + 'index.html'), /<h1/);
  }
  for (const path of ['sitemap.xml', 'llms.txt', 'llms-full.txt', 'index.html']) {
    assert.doesNotMatch(read(path), /(?:trekdesktop\.com|href=")\/(?:blog\/|guides\/(?=["<)]))/);
  }
});

test('every guide appears in Docs or Compare at its original address', () => {
  const docs = read('docs/index.html');
  const menu = docs.match(/<nav id="pages".*?<\/nav>/s)[0];
  const results = docs.match(/<nav aria-label="Search results".*?<\/nav>/s)[0];
  const rankings = read('compare/index.html').match(/<section class="vs" id="rankings".*?<\/section>/s)[0];
  const paths = [...read('sitemap.xml').matchAll(/<loc>https:\/\/trekdesktop\.com(\/guides\/[^<]+)<\/loc>/g)];
  assert.equal(paths.length, 12);
  for (const [, path] of paths) {
    const page = read(path + 'index.html');
    const comparison = /\/(best-apps-to-run-coding-agents|t3-code-alternatives|conductor-alternatives)\//.test(path);
    assert.equal(rankings.includes(path), comparison, path);
    assert.equal(menu.includes(path), !comparison, path);
    assert.equal(results.includes(path), !comparison, path);
    assert.ok(page.includes('href="' + (comparison ? '/compare/' : path) + '" aria-current="page"'), path);
  }
  assert.match(read('support/index.html'), /href="\/support\/" aria-current="page"/);
});

const chrome = findChrome();
test('the sample Inbox opens either thread and clears only after both decisions', {
  skip: !chrome || !!process.env.SITE_TEST_NO_BROWSER,
}, async () => {
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(chrome);
    const url = 'http://127.0.0.1:' + server.address().port + '/';
    for (const [width, scheme, choice, command] of [
      [320, 'dark', 'Repeat', 'Denied'], [1280, 'light', 'Stop', 'Allowed'],
    ]) {
      await browser.go(url, width, scheme);
      const click = selector => browser.run(`document.querySelector(${JSON.stringify(selector)}).click()`);
      await click('.intro a[href="#inbox"]');
      const snapshot = () => browser.run(`(() => {
        const inbox = document.querySelector('#inbox');
        return [inbox.querySelector('.waiting').textContent,
          inbox.querySelectorAll('.working').length, inbox.offsetHeight,
          document.activeElement.getAttribute('aria-controls') || document.activeElement.textContent.trim()];
      })()`);
      const height = await browser.run('document.querySelector("#inbox").offsetHeight');
      await click('[aria-controls="player-thread"]');
      assert.equal(await browser.run('document.querySelector("#player-thread").checkValidity()'), false);
      await click('#player-thread [type=button]');
      assert.deepEqual(await snapshot(), ['2', 2, height, 'player-thread']);
      const question = async () => {
        await click('[aria-controls="player-thread"]');
        await click(`#player-thread [value="${choice}"]`);
        await click('#player-thread [type=submit]');
      };
      const approval = async () => {
        await click('[aria-controls="store-thread"]');
        await click(`#store-thread [value="${command}"]`);
      };
      const playerFirst = choice === 'Repeat';
      await (playerFirst ? question : approval)();
      assert.deepEqual(await snapshot(), ['1', 2, height, playerFirst ? 'store-thread' : 'player-thread']);
      await (playerFirst ? approval : question)();
      assert.deepEqual(await snapshot(), ['0', 2, height, 'You’re caught up.']);
      assert.deepEqual(await browser.run(`[...document.querySelectorAll('.desks .resolved')].map(el => el.textContent)`),
        [choice, command]);
      assert.equal(await browser.run('location.hash'), '#inbox');
    }
  } finally {
    await browser?.close();
    server.close();
  }
});

test('the visible computer and Inbox loop without taking focus or announcing example answers', {
  skip: !chrome || !!process.env.SITE_TEST_NO_BROWSER,
}, async () => {
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(chrome);
    await browser.go('http://127.0.0.1:' + server.address().port + '/', 1000, 'dark');
    await browser.send('Emulation.setDeviceMetricsOverride', { width: 1000, height: 1500, deviceScaleFactor: 1, mobile: false });
    await browser.run(`scrollBy(0, document.querySelector('#inbox').getBoundingClientRect().top - 600)`);
    await browser.send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
    });
    const result = await browser.run(`new Promise(resolve => {
      const bench = document.querySelector('.bench');
      const count = document.querySelector('.waiting');
      const counts = [count.textContent];
      let completed = false, restarted = false;
      const observer = new MutationObserver(() => {
        if (bench.classList.contains('complete')) completed = true;
        if (completed && bench.classList.contains('running')) restarted = true;
        if (counts.at(-1) !== count.textContent) counts.push(count.textContent);
        if (counts.length < 4 || !restarted) return;
        observer.disconnect();
        resolve([counts, document.activeElement.tagName,
          document.querySelector('#inbox [role=status]').textContent]);
      });
      observer.observe(bench, { attributes: true });
      observer.observe(count, { childList: true });
    })`, 45000);
    assert.deepEqual(result, [['2', '1', '0', '2'], 'BODY', '']);
  } finally {
    await browser?.close();
    server.close();
  }
});

test('the review loop plays under a resting pointer, and a click pauses and plays it', {
  skip: !chrome || !!process.env.SITE_TEST_NO_BROWSER,
}, async () => {
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(chrome);
    await browser.go('http://127.0.0.1:' + server.address().port + '/', 1000, 'dark');
    await browser.send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
    });
    const [x, y] = await browser.run(`(() => {
      document.documentElement.style.scrollBehavior = 'auto';
      const relay = document.querySelector('.relay');
      relay.scrollIntoView({ block: 'center' });
      window.steps = [];
      new MutationObserver(() => steps.push(relay.dataset.step)).observe(relay, { attributeFilter: ['data-step'] });
      const tile = relay.querySelector('.agent-tile').getBoundingClientRect();
      return [tile.x + tile.width / 2, tile.y + tile.height / 2];
    })()`);
    const mouse = type => browser.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
    const click = async () => { await mouse('mousePressed'); await mouse('mouseReleased'); };
    const seen = count => browser.run(`new Promise(resolve => {
      const wait = setInterval(() => { if (steps.length >= ${count}) { clearInterval(wait); resolve(steps.join('')); } }, 50);
    })`, 45000);
    await browser.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y });
    await seen(1);
    await browser.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: x + 1, y });
    assert.match(await seen(7), /123123/);
    await click();
    const paused = await browser.run(`steps.length`);
    await browser.run(`new Promise(resolve => setTimeout(resolve, 3500))`, 10000);
    assert.equal(await browser.run(`steps.length`), paused);
    await click();
    await seen(paused + 1);
  } finally {
    await browser?.close();
    server.close();
  }
});

test('the illustrated examples switch branches, change the mascot and show the finished test', {
  skip: !chrome || !!process.env.SITE_TEST_NO_BROWSER,
}, async () => {
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(chrome);
    await browser.go('http://127.0.0.1:' + server.address().port + '/', 390, 'dark');
    const states = await browser.run(`(() => {
      const one = q => document.querySelector(q);
      const visible = q => getComputedStyle(one(q)).visibility === 'visible';
      const vinyl = visible('.pressing') && !visible('.cassette');
      one('.music [value="tape"]').click();
      const tape = visible('.cassette') && !visible('.pressing');
      one('.mascot').click();
      const shades = one('.mascot').getAttribute('aria-pressed');
      one('.mascot').click();
      return [vinyl, tape, shades, one('.mascot').getAttribute('aria-pressed'), visible('.receipt'),
        document.documentElement.scrollWidth <= innerWidth];
    })()`);
    assert.deepEqual(states, [true, true, 'true', 'false', true, true]);
    assert.equal(await browser.run(`[...document.querySelectorAll('.example')].every(section =>
      section.querySelector('a').getBoundingClientRect().top >=
      section.querySelector('.music, .cat-page').getBoundingClientRect().bottom)`), true);
    const names = await browser.run(`[...document.querySelectorAll('.roster li')].map(el => el.textContent.trim())`);
    assert.deepEqual(names.filter(name => name.startsWith('Grok')), ['Grok Build']);
    assert.ok(names.includes('Droid'));
    for (const width of [820, 859, 860, 861, 1000]) {
      await browser.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: false });
      const crop = await browser.run(`(async () => {
        const img = document.querySelector('.first picture[data-step="1"] img');
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        await img.decode();
        const screen = document.querySelector('.first .screen').getBoundingClientRect();
        const spot = document.querySelector('.first [data-at="1"]').getBoundingClientRect();
        return [img.currentSrc.includes('side-job-waiting'), screen.width < screen.height, spot.width > 240];
      })()`);
      assert.deepEqual(crop, Array(3).fill(width <= 860), 'demo, screen and hotspot at ' + width);
    }
    await browser.run('document.querySelector(".first-steps [aria-current]").focus()');
    for (const [key, step] of [['ArrowLeft', '0'], ['ArrowLeft', '3'], ['ArrowRight', '0']]) {
      await browser.send('Input.dispatchKeyEvent', { type: 'keyDown', key });
      await browser.send('Input.dispatchKeyEvent', { type: 'keyUp', key });
      assert.deepEqual(await browser.run(`[document.activeElement.dataset.go,
        document.querySelector('.first-steps [aria-current]').dataset.go, document.querySelector('.first').dataset.step]`),
        [step, step, step]);
    }
  } finally {
    await browser?.close();
    server.close();
  }
});

test('the outline follows links and scrolling, including the last headings of short docs', {
  skip: !chrome || !!process.env.SITE_TEST_NO_BROWSER,
}, async () => {
  const server = await serve(0, ROOT);
  const base = 'http://127.0.0.1:' + server.address().port;
  let browser;
  try {
    browser = await openChrome(chrome);
    for (const [path, width] of [['/docs/bots/', 1280], ['/guides/best-apps-to-run-coding-agents/', 390], ['/compare/claude-code/', 1280]]) {
      await browser.go(base + path, width, 'light');
      const errors = await browser.run(`(async () => {
        const nav = document.querySelector('nav[aria-label="On this page"]');
        const button = nav.querySelector('button');
        const links = [...nav.querySelectorAll('a')];
        const settle = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        const errors = [];
        for (const a of links) {
          if (button.offsetWidth) button.click();
          a.click();
          await settle();
          if (location.hash !== a.hash || a.getAttribute('aria-current') !== 'location') errors.push(a.hash);
        }
        scrollTo(0, 0);
        await settle();
        if (!links[0].hasAttribute('aria-current')) errors.push('top');
        scrollTo(0, document.body.scrollHeight);
        await settle();
        if (!links.at(-1).hasAttribute('aria-current')) errors.push('bottom');
        return errors;
      })()`);
      assert.deepEqual(errors, [], path);
    }
  } finally {
    await browser?.close();
    server.close();
  }
});
