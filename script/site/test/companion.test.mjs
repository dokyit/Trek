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
  // The guides show the phone with the same captures as the app's own docs.
  const shown = ['guides/approve-coding-agent-from-phone/index.html', 'guides/conductor-alternatives/index.html']
    .map(path => readFileSync(new URL(path, site), 'utf8')).join('');
  for (const view of ['threads', 'approval']) {
    for (const theme of ['light', 'dark']) {
      const name = view + '-' + theme + '.png';
      assert.ok(shown.includes('iphone-' + name), name);
      assert.deepEqual(readFileSync(new URL('assets/img/ask/iphone-' + name, site)),
        readFileSync(new URL('../docs/assets/screenshots/iphone/' + name, site)));
    }
  }
});

test('the site links to companion details without quoting prices', () => {
  const support = readFileSync(new URL('support/index.html', site), 'utf8');
  assert.ok(support.includes('id="trek-plus"'));
  for (const file of ['index.html', 'llms.txt', 'llms-full.txt', 'support/index.html']) {
    assert.doesNotMatch(readFileSync(new URL(file, site), 'utf8'), /\$\d+\.\d\d|"price":/, file);
  }
});
