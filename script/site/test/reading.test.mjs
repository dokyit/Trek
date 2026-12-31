// Guides, docs and comparisons share native section links.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { ROOT, serve } from '../serve.mjs';
import { findChrome, openChrome } from './browser.mjs';

const read = file => readFileSync(join(ROOT, file), 'utf8');

test('the main menu leads with Features and the pictures on the first screen only need their four marks', () => {
  const home = read('index.html');
  const menu = home.match(/<nav id="site-nav".*?<\/nav>/s)[0];
  assert.deepEqual([...menu.matchAll(/href="([^"]+)"/g)].map(m => m[1]),
    ['/features/', '/compare/', '/docs/', '/support/']);
  assert.match(home, /<a class="head-get" href="#download">Download<\/a>/);
  assert.match(read('features/browser/index.html'), /href="\/features\/" aria-current="page"/);
  // Four pictures of the app that change by themselves; a mark for each is the only control.
  const loop = home.slice(home.indexOf('<div class="loop'), home.indexOf('</section>', home.indexOf('<div class="loop')));
  assert.equal(loop.match(/data-frame="\d"/g).length, 4);
  assert.equal(loop.match(/<button /g).length, 4);
  assert.deepEqual([...loop.matchAll(/data-go="(\d+)"/g)].map(m => m[1]), ['0', '1', '2', '3']);
  assert.doesNotMatch(loop, /data-do=|<a /);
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
  assert.equal(paths.length, 17);
  for (const [, path] of paths) {
    const page = read(path + 'index.html');
    const comparison = /\/(best-apps-to-run-coding-agents|t3-code-alternatives|conductor-alternatives|herdr-alternatives)\//.test(path);
    assert.equal(rankings.includes(path), comparison, path);
    assert.equal(menu.includes(path), !comparison, path);
    assert.equal(results.includes(path), !comparison, path);
    assert.ok(page.includes('href="' + (comparison ? '/compare/' : path) + '" aria-current="page"'), path);
  }
  assert.match(read('support/index.html'), /href="\/support\/" aria-current="page"/);
});

const chrome = findChrome();
test('the pictures on the first screen change by themselves, load only when they are next, and a mark shows its own', {
  skip: !chrome || !!process.env.SITE_TEST_NO_BROWSER,
}, async () => {
  // In the page as written, only the first picture of a window has an address.
  const home = read('index.html');
  const written = home.slice(home.indexOf('<div class="loop'), home.indexOf('</section>', home.indexOf('<div class="loop')));
  const frames = written.split(/<div class="frame[^"]*" data-frame="\d"/).slice(1);
  assert.equal(frames.length, 4);
  frames.forEach((frame, i) => assert.equal(/<img src=/.test(frame), i === 0, `picture ${i + 1}`));
  const server = await serve(0, ROOT);
  let browser;
  try {
    browser = await openChrome(chrome);
    await browser.go('http://127.0.0.1:' + server.address().port + '/', 1280, 'light');
    await browser.send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'no-preference' }],
    });
    const result = await browser.run(`new Promise(resolve => {
      const loop = document.querySelector('[data-loop]');
      const on = () => loop.querySelector('.frame.is-on');
      const seen = [on().dataset.frame];
      const wait = setInterval(() => {
        const frame = on();
        if (seen.at(-1) !== frame.dataset.frame) {
          seen.push(frame.dataset.frame);
          const img = [...frame.querySelectorAll('img')].find(i => i.offsetParent);
          if (!(img.complete && img.naturalWidth)) seen.push('shown before it had arrived');
        }
        if (seen.length < 3) return;
        clearInterval(wait);
        loop.querySelector('[data-go="3"]').click();
        resolve([seen, document.activeElement.tagName, on().dataset.frame,
          loop.querySelector('[aria-current]').dataset.go,
          [...on().querySelectorAll('img[data-src]')].filter(i => i.offsetParent).length]);
      }, 50);
    })`, 45000);
    assert.deepEqual(result, [['0', '1', '2'], 'BODY', '3', '3', 0]);
    // The window and its cards on a phone are different pictures: at a phone's width, the one now on
    // show is asked for, also when the loop doesn't move by itself.
    await browser.send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-reduced-motion', value: 'reduce' }],
    });
    await browser.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 900, deviceScaleFactor: 1, mobile: true });
    const narrow = await browser.run(`new Promise(resolve => {
      const from = Date.now();
      const wait = setInterval(() => {
        const imgs = [...document.querySelectorAll('[data-loop] .frame.is-on img')].filter(i => i.offsetParent);
        const here = imgs.length > 0 && imgs.every(i => i.complete && i.naturalWidth);
        if (!here && Date.now() - from < 8000) return;
        clearInterval(wait);
        resolve(here);
      }, 50);
    })`, 15000);
    assert.equal(narrow, true, 'the picture on show at a phone\u2019s width');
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
