import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { sep } from 'node:path';
import test from 'node:test';

const site = new URL('../../../site/', import.meta.url);
const home = readFileSync(new URL('index.html', site), 'utf8');

test('one switch controls the sponsor link in every footer', () => {
  const { sponsorsEnabled } = JSON.parse(readFileSync(new URL('../script/site/ask/data.json', site), 'utf8'));
  assert.equal(typeof sponsorsEnabled, 'boolean');
  const pages = readdirSync(site, { recursive: true })
    .filter(path => path.endsWith('.html'))
    .map(path => path.split(sep).join('/'));
  assert.ok(pages.includes('index.html'));
  for (const path of pages) {
    const page = readFileSync(new URL(path, site), 'utf8');
    // The web remote has no marketing footer on any platform.
    if (sponsorsEnabled && !path.startsWith('remote/')) {
      assert.match(page, /<footer[^>]*>.*href="https:\/\/github\.com\/sponsors\/dokyit".*<\/footer>/s, path);
      // The footer is the one place: no page has a block of its own asking for it.
      assert.equal(page.match(/github\.com\/sponsors\/dokyit/g).length, 1, path);
      continue;
    }
    assert.doesNotMatch(page, /github\.com\/sponsors\/dokyit|Sponsor Trek/i, path);
  }
});

test('the phone app is one link away on every page, and a phone gets it on the first screen', () => {
  const store = 'https://apps.apple.com/us/app/trek-coding-agent-inbox/id6844135022';
  // On a phone the first screen offers to send the page to a computer, and the App Store link beside it.
  const pane = home.match(/<div class="pane pane-phone">.*?<\/div>/s)[0];
  assert.match(pane, /<button type="button" class="get" data-share>/);
  assert.ok(pane.includes('href="' + store + '"'));
  for (const path of ['index.html', 'features/index.html', 'compare/index.html', 'docs/index.html', 'support/index.html']) {
    const page = readFileSync(new URL(path, site), 'utf8');
    assert.match(page, new RegExp('<footer[^>]*>.*href="' + store.replaceAll('.', '\\.') + '".*</footer>', 's'), path);
  }
  const phone = readFileSync(new URL('docs/phone/index.html', site), 'utf8');
  assert.ok(phone.includes('href="' + store + '"'));
  assert.match(phone, /href="\/remote\/"/);
  // The guides still use both the thread list and the approval.
  const shown = ['guides/approve-coding-agent-from-phone/index.html', 'guides/conductor-alternatives/index.html']
    .map(path => readFileSync(new URL(path, site), 'utf8')).join('');
  for (const view of ['list', 'approval']) {
    for (const theme of ['light', 'dark']) {
      const name = 'assets/img/home/iphone-' + view + '-' + theme + '.webp';
      assert.ok(shown.includes('/' + name), name);
      assert.ok(readFileSync(new URL(name, site)).length > 10000, name);
    }
  }
});

test('the home page pairs a landscape iPad thread with a different iPhone approval in both themes', () => {
  const devices = home.match(/<div class="handsets">(.*?)<\/div>/s)[1];
  assert.equal(devices.match(/<picture/g).length, 2);
  for (const theme of ['light', 'dark']) {
    for (const name of ['ipad-login', 'iphone-approval']) {
      const path = `assets/img/home/${name}-${theme}.webp`;
      assert.ok(devices.includes('/' + path), path);
      assert.ok(readFileSync(new URL(path, site)).length > 10000, path);
    }
  }
  const [, width, height] = devices.match(/<img [^>]*ipad-login-light[^>]*width="(\d+)" height="(\d+)"/);
  assert.ok(Number(width) > Number(height));
});

test('the site links to companion details without quoting prices', () => {
  const support = readFileSync(new URL('support/index.html', site), 'utf8');
  assert.ok(support.includes('id="trek-plus"'));
  for (const file of ['index.html', 'llms.txt', 'llms-full.txt', 'support/index.html']) {
    assert.doesNotMatch(readFileSync(new URL(file, site), 'utf8'), /\$\d+\.\d\d|"price":/, file);
  }
});

test('the home page’s questions are folded, and its search data says the same words', () => {
  const words = html => html.replace(/<[^>]+>/g, '').replace(/&amp;/g, '&').replace(/&#x27;|&#39;/g, "'").replace(/&quot;/g, '"').trim();
  const shown = [...home.matchAll(/<details><summary><h3>(.*?)<\/h3>.*?<\/summary><p>(.*?)<\/p><\/details>/gs)].map(m => [words(m[1]), words(m[2])]);
  assert.ok(shown.length >= 4, 'the questions are on the page');
  assert.doesNotMatch(home, /<details open/, 'no answer is open before it is asked for');
  const data = [...home.matchAll(/<script type="application\/ld\+json">(.*?)<\/script>/gs)].map(m => JSON.parse(m[1])).find(d => d['@type'] === 'FAQPage');
  assert.ok(data, 'the page has FAQPage data');
  assert.deepEqual(data.mainEntity.map(q => [q.name, q.acceptedAnswer.text]), shown);
  // The home page names no price; Support, Privacy and Terms do.
  assert.doesNotMatch(home, /Trek Plus|\$\s?\d|€\s?\d/);
});

test('the home page names the agents Trek runs, each with a mark', () => {
  const names = [...home.matchAll(/<li><span class="tile t-[a-z-]+">(<svg class="mk"|<img class="mk mk-png").*?<span>(.*?)<\/span><\/li>/gs)].map(m => m[2]);
  for (const name of ['Claude Code', 'Codex', 'OpenCode', 'Grok Build', 'GitHub Copilot']) assert.ok(names.includes(name), name);
  assert.ok(!names.includes('Cursor'), 'Cursor is Grok Build now');
  assert.equal(new Set(names).size, names.length);
});
