import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { sep } from 'node:path';
import test from 'node:test';

const site = new URL('../../../site/', import.meta.url);
const home = readFileSync(new URL('index.html', site), 'utf8');

test('one switch controls the sponsorship block and every footer', () => {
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
      assert.equal(page.includes('class="sponsorship"'), path === 'index.html', path);
      continue;
    }
    assert.doesNotMatch(page, /github\.com\/sponsors\/dokyit|class="sponsorship"|Sponsor Trek/i, path);
  }
});

test('the companion uses one App Store badge, a direct download link and the browser remote', () => {
  const store = 'https://apps.apple.com/us/app/trek-coding-agent-inbox/id6844135022';
  assert.ok(home.includes('class="mobile-download" href="' + store + '"'));
  assert.ok(home.includes('class="store-badge" href="' + store + '"'));
  assert.equal(home.match(/alt="Download on the App Store"/g)?.length, 1);
  const section = home.match(/<section class="companion".*?<\/section>/s)[0];
  assert.match(section, /href="\/remote\/"/);
  assert.match(section, /href="\/support\/#trek-plus"/);
  for (const view of ['threads', 'approval']) {
    for (const theme of ['light', 'dark']) {
      const name = view + '-' + theme + '.png';
      assert.ok(section.includes('iphone-' + name));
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
